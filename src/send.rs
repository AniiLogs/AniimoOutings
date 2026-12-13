//! Sending a read screen to AniiLogs: `POST https://aniilogs.app/api/outings` (multipart: `record`, the JSON read, and
//! `picture`, a JPEG of the screen alone). No sign-in and nothing about the player goes with it.
//!
//! Each screen is first kept in `pending\` in the plug-in's data folder, then sent from there by a thread of its own, so
//! a screen read while offline (or while the site is busy) goes later. One the site refuses as wrong is dropped with a
//! log line; at most 200 wait, the oldest going first.
//! `ALOGS_OUTINGS_URL` points it elsewhere (a local copy of the site's API, for testing).

use crate::{Log, notice};
use alogs_pil::{Image, Mode};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const URL: &str = "https://aniilogs.app/api/outings";
const MOST_WAITING: usize = 200;

#[derive(Default)]
struct State {
    sent: u64,
    last_answer: Option<Value>,
    last_error: Option<String>,
}

pub struct Sender {
    dir: PathBuf,
    log: Log,
    state: Arc<Mutex<State>>,
    wake: std::sync::mpsc::Sender<()>,
}

fn url() -> String {
    std::env::var("ALOGS_OUTINGS_URL").ok().filter(|u| u.starts_with("http")).unwrap_or_else(|| URL.to_string())
}

fn jpeg(img: &Image) -> Vec<u8> {
    let rgb = img.convert(Mode::Rgb);
    let mut out = Vec::new();
    let enc = jpeg_encoder::Encoder::new(&mut out, 85);
    let _ = enc.encode(&rgb.data, rgb.width as u16, rgb.height as u16, jpeg_encoder::ColorType::Rgb);
    out
}

/// One outing, sent: Ok(the site's answer), or Err(why, and whether to try again later).
fn post(record: &str, picture: &[u8]) -> Result<Value, (String, bool)> {
    let boundary = format!("aniimo-outings-{}", crate::now_ms());
    let mut body = Vec::with_capacity(picture.len() + record.len() + 512);
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"record\"\r\nContent-Type: application/json\r\n\r\n").as_bytes());
    body.extend_from_slice(record.as_bytes());
    body.extend_from_slice(format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"picture\"; filename=\"outing.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n").as_bytes());
    body.extend_from_slice(picture);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let answer = ureq::post(&url())
        .timeout(Duration::from_secs(30))
        .set("content-type", &format!("multipart/form-data; boundary={boundary}"))
        .set("user-agent", concat!("aLogs-plugin-aniimo-outings/", env!("CARGO_PKG_VERSION")))
        .send_bytes(&body);
    match answer {
        Ok(r) => {
            let text = r.into_string().map_err(|e| (e.to_string(), true))?;
            serde_json::from_str(&text).map_err(|e| (format!("the answer wasn't JSON: {e}"), true))
        }
        Err(ureq::Error::Status(code, r)) => {
            let text = r.into_string().unwrap_or_default();
            // a refusal of the record itself won't change by trying again; too many, busy, down or not there yet will
            let again = code == 404 || code == 429 || code >= 500;
            Err((format!("HTTP {code}: {}", text.chars().take(200).collect::<String>()), again))
        }
        Err(e) => Err((e.to_string(), true)),
    }
}

/// The sent notice's line: "RV Park: Sunset Shoals · Camping · 13 rewards", from the site's answer (its names), else
/// from what was read.
fn sent_detail(record: &str, answer: &Value) -> String {
    let read: Value = serde_json::from_str(record).unwrap_or(Value::Null);
    let text = |a: &Value, r: &Value| a.as_str().filter(|s| !s.is_empty()).or(r.as_str()).unwrap_or("").to_string();
    let place = text(&answer["place"], &read["place"]);
    let trip = text(&answer["trip"], &read["trip"]);
    let cards = answer["cards"].as_u64().unwrap_or_else(|| {
        read["rows"].as_array().map_or(0, |rows| rows.iter().map(|r| r["cards"].as_array().map_or(0, Vec::len) as u64).sum())
    });
    [place, trip, format!("{cards} rewards")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// A problem, short enough for a notice: the HTTP status and the site's own words when it gave them.
fn short(why: &str) -> String {
    let words = why
        .split_once(": ")
        .and_then(|(head, rest)| serde_json::from_str::<Value>(rest).ok().and_then(|v| v["error"].as_str().map(|e| format!("{head}: {e}"))))
        .unwrap_or_else(|| why.to_string());
    words.chars().take(110).collect()
}

#[cfg(test)]
#[test]
fn notice_lines() {
    let record = r#"{"place":"RV Park: A","trip":"Camping: 20h 0m","rows":[{"cards":[{},{}]},{"cards":[{}]}]}"#;
    let answer = json!({"ok": true, "place": "RV Park: A", "trip": "Camping", "cards": 3});
    assert_eq!(sent_detail(record, &answer), "RV Park: A · Camping · 3 rewards");
    assert_eq!(sent_detail(record, &json!({"ok": true})), "RV Park: A · Camping: 20h 0m · 3 rewards");
    assert_eq!(short(r#"HTTP 400: {"error":"The picture is required."}"#), "HTTP 400: The picture is required.");
    assert_eq!(short("Network Error: timed out"), "Network Error: timed out");
}

fn waiting(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    files
}

impl Sender {
    pub fn new(data: &Path, log: Log) -> Sender {
        let dir = data.join("pending");
        let _ = fs::create_dir_all(&dir);
        let state = Arc::new(Mutex::new(State::default()));
        let (wake, woken) = std::sync::mpsc::channel::<()>();
        let (d, s, l, data) = (dir.clone(), state.clone(), log.clone(), data.to_path_buf());
        std::thread::spawn(move || {
            let mut wait = Duration::from_secs(5);
            // the waiting screens already told about ("not sent yet"), so that's said once each
            let mut told: Vec<PathBuf> = Vec::new();
            loop {
                let _ = woken.recv_timeout(wait);
                let mut held = false;
                for json_file in waiting(&d) {
                    let jpg = json_file.with_extension("jpg");
                    let (Ok(record), Ok(picture)) = (fs::read_to_string(&json_file), fs::read(&jpg)) else {
                        let _ = fs::remove_file(&json_file);
                        let _ = fs::remove_file(&jpg);
                        continue;
                    };
                    match post(&record, &picture) {
                        Ok(answer) => {
                            l.line(&format!("sent: {answer}"));
                            told.retain(|f| f != &json_file);
                            // the site already had it (sent before): nothing new to tell
                            if answer.get("duplicate").and_then(Value::as_bool) != Some(true) {
                                notice::show(&data, "Outing sent to AniiLogs", &sent_detail(&record, &answer), notice::GREEN);
                            }
                            let mut st = s.lock().unwrap();
                            st.sent += 1;
                            st.last_answer = Some(answer);
                            st.last_error = None;
                            drop(st);
                            let _ = fs::remove_file(&json_file);
                            let _ = fs::remove_file(&jpg);
                        }
                        Err((why, again)) => {
                            l.line(&format!("not sent{}: {why}", if again { " (will try again)" } else { ", dropped" }));
                            if again {
                                if !told.contains(&json_file) {
                                    told.push(json_file.clone());
                                    notice::show(&data, "Outing not sent yet", &format!("{}: trying again later", short(&why)), notice::AMBER);
                                }
                                s.lock().unwrap().last_error = Some(why);
                                held = true;
                                break;
                            }
                            notice::show(&data, "Outing not sent", &short(&why), notice::RED);
                            told.retain(|f| f != &json_file);
                            s.lock().unwrap().last_error = Some(why);
                            let _ = fs::remove_file(&json_file);
                            let _ = fs::remove_file(&jpg);
                        }
                    }
                }
                // after a failure, wait longer each time (up to 10 minutes); otherwise just look now and then
                wait = if held { (wait * 2).clamp(Duration::from_secs(30), Duration::from_secs(600)) } else { Duration::from_secs(60) };
            }
        });
        Sender { dir, log, state, wake }
    }

    /// Keeps the outing to be sent and wakes the sending thread.
    pub fn send(&self, record: Value, picture: &Image) {
        let stem = self.dir.join(format!("{}", crate::now_ms()));
        let jpg = jpeg(picture);
        if fs::write(stem.with_extension("jpg"), &jpg).is_err() || crate::write_whole(&stem.with_extension("json"), record.to_string().as_bytes()).is_err() {
            self.log.line("couldn't keep the outing to send");
            return;
        }
        let all = waiting(&self.dir);
        for old in all.iter().take(all.len().saturating_sub(MOST_WAITING)) {
            let _ = fs::remove_file(old);
            let _ = fs::remove_file(old.with_extension("jpg"));
        }
        let _ = self.wake.send(());
    }

    /// Sends at once, here (`--send`).
    pub fn send_now(&self, record: &Value, picture: &Image) -> Result<Value, String> {
        post(&record.to_string(), &jpeg(picture)).map_err(|(why, _)| why)
    }

    /// For the page: how many went, how many wait, the last answer or problem.
    pub fn state(&self) -> Value {
        let st = self.state.lock().unwrap();
        json!({
            "sent": st.sent,
            "waiting": waiting(&self.dir).len(),
            "last_answer": st.last_answer,
            "last_error": st.last_error,
            "to": url(),
        })
    }
}
