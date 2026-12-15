//! Aniimo Outings: an aLogs plug-in (github.com/AniiLogs/aLogs, docs/plugin-makers.md) that records what Aniimo bring
//! back from their Outings and sends it to AniiLogs, for charts of what each RV Park and trip gives.
//!
//! aLogs starts it while the game runs and its switch is on, as
//!
//! ```text
//! aniimo-outings.exe --parent <aLogs' process id> --data <its data folder>
//! ```
//!
//! It looks at the game's picture from aLogs' shared capture about once a second, a thin band where the Trip Rewards
//! screen has its two buttons. When they're there it reads the whole picture: the screen's rows and cards (screen.rs),
//! its words and numbers (ocr.rs), and, once two looks agree, sends that with a picture of the screen alone (record.rs,
//! send.rs), as soon as the game has saved its own numbers for the trip. The same screen is sent once, however long it
//! stays up. A notice over the game says when a trip was read, and when it was sent
//! or couldn't be (notice.rs).
//!
//! Also: `aniimo-outings.exe --read <picture.png>` prints what it reads of a saved screen (for testing), and
//! `--send <picture.png>` sends it as if the game showed it.

mod digits;
mod notice;
mod ocr;
mod record;
mod saved;
mod screen;
mod send;

use alogs_capture::SharedCapture;
use alogs_pil::{Image, Mode};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const VERSION: &str = "0.1.4"; // plugin.json's
/// The longest a read trip waits for the game's own numbers before it is sent without them changing.
const HOLD_MOST: Duration = Duration::from_secs(8);

fn main() {
    let (parent, data, tool) = args();
    if let Some((what, file)) = tool {
        std::process::exit(run_tool(&what, &file, &data));
    }
    let hosted = data.join("hosted");
    let _ = fs::create_dir_all(&hosted);
    let log = Log::new(&data);
    log.line(&format!("started {VERSION}"));
    let ocr = ocr::Ocr::new();
    if ocr.is_none() {
        log.line("Windows OCR isn't available: places, trips and counts won't be read");
    }
    let sender = send::Sender::new(&data, log.clone());
    let mut digits = digits::Digits::load(Some(&data));

    let started = now_ms();
    let mut probe = SharedCapture::new(0);
    let mut whole = SharedCapture::new(1);
    let mut status = Status::default();
    let mut last_status = Instant::now() - Duration::from_secs(5);
    let mut last_look = Instant::now() - Duration::from_secs(5);
    let mut candidate: Option<(String, Instant)> = None; // a read waiting for its second, matching look
    // the shapes sent during this visit of the screen (record::shape_key): not again while it stays up, even when a
    // count reads differently in a later look
    let mut sent_shapes: Vec<String> = Vec::new();
    let mut gone_since: Option<Instant> = None;
    // the game's outing rewards (saved.rs) as they were before the screen came up, and the screens read but held until
    // it closes, so the game's own numbers for that trip can go with them
    let mut saved_before: Option<saved::Rewards> = saved::rewards();
    let mut last_saved = Instant::now();
    let mut held: Vec<(Value, alogs_pil::Image, Instant)> = Vec::new();

    loop {
        let quit = parent.is_some_and(|pid| !process_alive(pid))
            || take_commands(&hosted).iter().any(|c| c.get("command").and_then(Value::as_str) == Some("quit"));
        // send what's held as soon as the game has written its numbers for the trip (aLogs' copy changes about 2-4 s
        // after the screen comes up; owner, 15 Dec 2026: "make it send right away. i shouldn't have to close
        // anything"), at once when there are no numbers to wait for, after HOLD_MOST at most, or now when quitting.
        // The screen may stay up the whole time.
        let after = if held.is_empty() { None } else { saved::rewards() };
        let numbers_in = match (&after, &saved_before) {
            (None, _) => true,
            (Some(a), Some(b)) => a != b,
            (Some(_), None) => false,
        };
        let closed = gone_since.is_some_and(|t| t.elapsed() > Duration::from_secs(3));
        if !held.is_empty() && (quit || numbers_in || closed || held.iter().any(|(_, _, t)| t.elapsed() > HOLD_MOST)) {
            for (mut record, picture, _) in held.drain(..) {
                if let Some(after) = &after {
                    record["game_saved"] = saved::for_record(saved_before.as_ref(), after);
                }
                sender.send(record, &picture);
            }
            if after.is_some() {
                saved_before = after;
            }
        }
        if quit {
            break;
        }
        // keep "before" fresh while no screen is up or waiting
        if held.is_empty() && gone_since.is_some() && last_saved.elapsed() > Duration::from_secs(5) {
            last_saved = Instant::now();
            if let Some(now) = saved::rewards() {
                saved_before = Some(now);
            }
        }

        if last_look.elapsed() >= Duration::from_millis(if candidate.is_some() { 350 } else { 1000 }) {
            last_look = Instant::now();
            match look(&mut probe, &mut whole) {
                Look::NoPicture(why) => status.capture = why,
                Look::Nothing => {
                    status.capture = "watching".into();
                    candidate = None;
                    let since = *gone_since.get_or_insert_with(Instant::now);
                    // the screen has been closed a while: the next one is new even if it looks the same
                    if since.elapsed() > Duration::from_secs(20) {
                        sent_shapes.clear();
                    }
                }
                Look::Screen(img) => {
                    gone_since = None;
                    status.capture = "Trip Rewards on screen".into();
                    if let Some(l) = screen::layout(&img) {
                        let read = record::read(&img, &l, ocr.as_ref(), &mut digits, VERSION);
                        let english = ocr.as_ref().is_some_and(|o| o.language.starts_with("en"));
                        // with English OCR, the title must say so (the buttons and cards alone could be another screen)
                        if !english || record::is_title(&read.title) {
                            let key = record::same_key(&read.record);
                            let shape = record::shape_key(&read.record);
                            let steady = candidate.as_ref().is_some_and(|(k, t)| *k == key && t.elapsed() < Duration::from_secs(5));
                            if sent_shapes.contains(&shape) {
                                candidate = None;
                            } else if !steady {
                                candidate = Some((key, Instant::now()));
                            } else {
                                candidate = None;
                                sent_shapes.push(shape);
                                status.screens += 1;
                                let rows = read.record["rows"].as_array().cloned().unwrap_or_default();
                                let cards: usize = rows.iter().map(|r| r["cards"].as_array().map_or(0, Vec::len)).sum();
                                status.last = Some(json!({
                                    "time": now_ms(),
                                    "place": read.record["place"],
                                    "trip": read.record["trip"],
                                    "aniimo": rows.len(),
                                    "cards": cards,
                                }));
                                log.line(&format!(
                                    "Trip Rewards read: {} | {} | {} Aniimo, {cards} cards",
                                    read.record["place"].as_str().unwrap_or(""),
                                    read.record["trip"].as_str().unwrap_or(""),
                                    rows.len()
                                ));
                                // said at once, so the player knows it was seen (owner, 15 Dec 2026); "sent" follows
                                notice::show(
                                    &data,
                                    "Outing read",
                                    &format!(
                                        "{} · {} · {cards} rewards: sending…",
                                        read.record["place"].as_str().unwrap_or("?"),
                                        read.record["trip"].as_str().unwrap_or("?")
                                    ),
                                    notice::GREEN,
                                );
                                held.push((read.record, read.picture, Instant::now()));
                            }
                        }
                    }
                }
            }
        }

        if last_status.elapsed() >= Duration::from_secs(1) {
            last_status = Instant::now();
            let s = json!({
                "time": now_ms(),
                "started": started,
                "version": VERSION,
                "capture": status.capture,
                "ocr": ocr.as_ref().map(|o| o.language.clone()),
                "screens": status.screens,
                "last": status.last,
                "sending": sender.state(),
            });
            let _ = write_whole(&hosted.join("status.json"), s.to_string().as_bytes());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    log.line("stopped");
    let _ = fs::remove_file(hosted.join("status.json"));
}

#[derive(Default)]
struct Status {
    capture: String,
    screens: u64,
    last: Option<Value>,
}

enum Look {
    NoPicture(String),
    Nothing,
    Screen(Image),
}

/// The game window aLogs captures (the shared capture's header), or None.
fn captured_window() -> Option<usize> {
    let v = alogs_capture::shared::View::open(alogs_capture::shared::NAME, 0)?;
    (v.u32(0) == u32::from_le_bytes(*b"ALCP")).then(|| v.u64(40) as usize).filter(|&h| h != 0)
}

/// One look: the buttons' band (half size), and the whole picture when they're there.
fn look(probe: &mut SharedCapture, whole: &mut SharedCapture) -> Look {
    let Some(hwnd) = captured_window() else { return Look::NoPicture("no game picture from aLogs".into()) };
    if probe.switched_off() {
        return Look::NoPicture("screen capture is switched off in aLogs".into());
    }
    let Some(band) = probe.read_area(hwnd, (0.0, screen::PROBE.0, 1.0, screen::PROBE.1), 2) else {
        return Look::NoPicture(if probe.why.is_empty() { "waiting for a picture".into() } else { probe.why.clone() });
    };
    if !screen::buttons_show(&band, screen::PROBE.0) {
        return Look::Nothing;
    }
    // on Windows 10 the game alone, not what may be over it (aLogs' own windows)
    probe.set_game_only_until(now_ms() + 3000);
    for _ in 0..20 {
        if let Some(img) = whole.read(hwnd, None) {
            return Look::Screen(img.convert(Mode::Rgb));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Look::NoPicture(format!("the whole picture didn't come: {}", whole.why))
}

/// `--read <png>` / `--send <png>`.
fn run_tool(what: &str, file: &Path, data: &Path) -> i32 {
    let Some(img) = Image::open_png(file).map(|i| i.convert(Mode::Rgb)) else {
        eprintln!("can't open {}", file.display());
        return 2;
    };
    let Some(l) = screen::layout(&img) else {
        eprintln!("no Trip Rewards rows in {}", file.display());
        return 1;
    };
    let ocr = ocr::Ocr::new();
    let read = record::read(&img, &l, ocr.as_ref(), &mut digits::Digits::load(None), VERSION);
    println!("{}", serde_json::to_string_pretty(&read.record).unwrap());
    if what == "--send" {
        let sender = send::Sender::new(data, Log::new(data));
        match sender.send_now(&read.record, &read.picture) {
            Ok(answer) => println!("sent: {answer}"),
            Err(e) => {
                eprintln!("not sent: {e}");
                return 1;
            }
        }
    }
    0
}

/// `--parent <pid>`, `--data <folder>` (also ALOGS_PLUGIN_DATA), and `--read/--send <png>`.
fn args() -> (Option<u32>, PathBuf, Option<(String, PathBuf)>) {
    let mut parent = None;
    let mut data = std::env::var_os("ALOGS_PLUGIN_DATA").map(PathBuf::from);
    let mut tool = None;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--parent" => parent = it.next().and_then(|p| p.parse().ok()),
            "--data" => data = it.next().map(PathBuf::from),
            "--read" | "--send" => tool = it.next().map(|f| (a.clone(), PathBuf::from(f))),
            _ => {}
        }
    }
    (parent, data.unwrap_or_else(|| PathBuf::from("data")), tool)
}

/// Each `cmd-*.json` in `hosted`, read and deleted, in name order.
fn take_commands(hosted: &Path) -> Vec<Value> {
    let Ok(dir) = fs::read_dir(hosted) else { return Vec::new() };
    let mut files: Vec<PathBuf> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name.starts_with("cmd-") && name.ends_with(".json")
        })
        .collect();
    files.sort();
    let mut out = Vec::new();
    for p in files {
        let cmd = fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let _ = fs::remove_file(&p);
        out.extend(cmd);
    }
    out
}

/// `outings.log` in the data folder: what it saw and sent (places, trips, counts; never a name). Kept under 256 KB.
#[derive(Clone)]
pub struct Log(PathBuf);

impl Log {
    fn new(data: &Path) -> Log {
        let _ = fs::create_dir_all(data);
        Log(data.join("outings.log"))
    }
    pub fn line(&self, text: &str) {
        use std::io::Write;
        if fs::metadata(&self.0).is_ok_and(|m| m.len() > 256 * 1024) {
            let _ = fs::rename(&self.0, self.0.with_extension("log.old"));
        }
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&self.0) {
            let _ = writeln!(f, "{} {text}", now_ms() / 1000);
        }
    }
}

/// Writes a file whole: to `<file>.tmp`, then renamed over it.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return false;
        }
        let alive = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        CloseHandle(h);
        alive
    }
}

#[cfg(not(windows))]
fn process_alive(_: u32) -> bool {
    true
}
