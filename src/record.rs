//! What is sent for one Trip Rewards screen: the words and numbers read, each card's colour and art fingerprint, each
//! Aniimo's portrait fingerprint, and the picture of the screen with everything that isn't the screen's own left out
//! (no name tags, no world behind it). Nothing about the player: no name, no UID, no account.
//!
//! The site names the items, Aniimo, place and trip from these (its reference is made from the game's own data and
//! icons), so a better reference later names old records too.

use crate::digits::Digits;
use crate::ocr::Ocr;
use crate::screen::{self, Layout};
use alogs_pil::Image;
use serde_json::{Value, json};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// "5 3 1 5" -> [5, 3, 1, 5] when it has as many numbers as there are cards; otherwise None for each (the site keeps
/// the text). OCR's usual slips with these digits are put right first: l, I, | read for 1; O for 0; S for 5.
pub fn counts(text: &str, n: usize) -> Vec<Option<u32>> {
    let fixed: String = text
        .chars()
        .map(|c| match c {
            'l' | 'I' | '|' | 'i' | '!' => '1',
            'O' | 'o' => '0',
            'S' | 's' => '5',
            'B' => '8',
            'Z' | 'z' => '2',
            c => c,
        })
        .collect();
    let nums: Vec<u32> = fixed.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
    if nums.len() == n { nums.into_iter().map(Some).collect() } else { vec![None; n] }
}

/// The cards' counts in a row. Windows OCR finds a short line of digits at some sizes and not others, so the line is read
/// at several text heights: the first two readings with a number per card that agree win (one reading alone when no
/// other has as many numbers). Returns the texts read and the counts.
pub fn read_counts(o: &Ocr, img: &Image, boxes: &[(usize, usize, usize, usize)]) -> (String, Vec<Option<u32>>) {
    let n = boxes.len();
    let mut texts = Vec::new();
    let mut full: Vec<Vec<Option<u32>>> = Vec::new();
    for height in [60.0, 40.0, 100.0, 50.0, 80.0, 70.0, 120.0] {
        let t = o.read_line(img, boxes, height);
        if t.is_empty() {
            continue;
        }
        let c = counts(&t, n);
        texts.push(t);
        if c.iter().all(Option::is_some) {
            if full.contains(&c) {
                return (texts.join(" | "), c);
            }
            full.push(c);
        }
    }
    if let Some(first) = full.into_iter().next() {
        return (texts.join(" | "), first);
    }
    // no reading of the whole row: each card alone, its count twice ("5+5"), a line OCR finds more often than one digit
    let mut each = Vec::with_capacity(n);
    for b in boxes {
        let mut got = None;
        for height in [60.0, 40.0, 100.0, 80.0] {
            let t = o.read_line(img, &[*b, *b], height);
            if let [Some(a), Some(c)] = counts(&t, 2)[..]
                && a == c
            {
                texts.push(t);
                got = Some(a);
                break;
            }
        }
        each.push(got);
    }
    (texts.join(" | "), each)
}

/// Is this the title "Trip Rewards" (letters only, case and spaces ignored)?
pub fn is_title(text: &str) -> bool {
    let t: String = text.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect();
    t.contains("tripreward")
}

/// Is this a place's line, whole ("RV Park: Sunset Shoals")?
pub fn is_place(text: &str) -> bool {
    let name = |t: &str| t.chars().filter(|c| c.is_alphabetic()).count() >= 5;
    !text.contains(" / ") && text.split_once(':').is_some_and(|(a, b)| a.to_lowercase().contains("park") && name(b))
}

/// Is this the trip's line ("Camping: 20h 0m")?
pub fn is_trip(text: &str) -> bool {
    text.split_once(':').is_some_and(|(a, b)| a.chars().filter(|c| c.is_alphabetic()).count() >= 4 && !b.trim().is_empty() && b.split_whitespace().all(|w| w.starts_with(|c: char| c.is_ascii_digit())))
}

pub struct Read {
    pub title: String,
    pub record: Value,
    pub picture: Image,
}

/// Reads the screen whose `layout` was found. `plugin_version`: plugin.json's.
pub fn read(img: &Image, l: &Layout, ocr: Option<&Ocr>, digits: &mut Digits, plugin_version: &str) -> Read {
    let text = |b, right: fn(&str) -> bool| ocr.map(|o| o.read_light(img, b, right)).unwrap_or_default();
    // the words are looked for in English only: with another OCR language or game language the first reading stays
    let title = text(screen::title_box(img), is_title);
    let place = text(screen::place_box(img), is_place);
    let trip = text(screen::trip_box(img), is_trip);
    // the counts: OCR first; what it read teaches the digits' look, which then reads what it didn't
    let boxes: Vec<Vec<_>> = l.rows.iter().map(|r| r.cards.iter().map(|c| screen::count_box(img, c)).collect()).collect();
    let mut read: Vec<(String, Vec<Option<u32>>)> =
        boxes.iter().map(|b| ocr.map(|o| read_counts(o, img, b)).unwrap_or_else(|| (String::new(), vec![None; b.len()]))).collect();
    for (b, (_, n)) in boxes.iter().zip(&read) {
        for (bb, c) in b.iter().zip(n) {
            if let Some(c) = c {
                digits.learn(img, *bb, *c);
            }
        }
    }
    for (b, (line, n)) in boxes.iter().zip(read.iter_mut()) {
        for (bb, c) in b.iter().zip(n.iter_mut()) {
            if c.is_none() {
                *c = digits.read(img, *bb);
                if c.is_some() {
                    line.push_str(" (by look)");
                }
            }
        }
    }
    digits.save();
    let rows: Vec<Value> = l
        .rows
        .iter()
        .zip(read)
        .map(|(r, (line, n))| {
            json!({
                "portrait": hex(&r.portrait_fp),
                "badges": r.badges,
                "counts_text": line,
                "cards": r.cards.iter().zip(n).map(|(c, n)| json!({
                    "count": n,
                    "colour": c.colour,
                    "rgb": c.rgb,
                    "art": hex(&c.fp),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let record = json!({
        "v": 1,
        "plugin": plugin_version,
        "screen": [img.width, img.height],
        "ocr": ocr.map(|o| o.language.clone()),
        "title": title,
        "place": place,
        "trip": trip,
        "size": screen::SIZE,
        "rows": rows,
    });
    let picture = screen::masked(img, &screen::own_parts(img, l));
    Read { title, record, picture }
}

/// What makes two reads the same screen: the place, the trip, and each card's colour and count. Made into a key so a
/// screen open for a while is sent once.
pub fn same_key(record: &Value) -> String {
    let mut k = format!("{}|{}", record["place"].as_str().unwrap_or(""), record["trip"].as_str().unwrap_or(""));
    for r in record["rows"].as_array().into_iter().flatten() {
        k.push('|');
        for c in r["cards"].as_array().into_iter().flatten() {
            k.push_str(&format!("{}{},", c["colour"].as_str().unwrap_or("?"), c["count"]));
        }
    }
    k
}

/// What stays the same from one look at a screen to the next even when a count is read differently: the place and
/// trip's name as letters only, and each row's card colours. Two reads with the same shape during one visit of the screen
/// are the same trip, sent once (a count read as 3 in one look and as unknown in the next made two sends).
pub fn shape_key(record: &Value) -> String {
    let letters = |v: &Value| v.as_str().unwrap_or("").chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect::<String>();
    // the trip by its name only ("Camping"), as the site matches it: its time ("20h 0m") is where OCR slips
    let trip = record["trip"].as_str().unwrap_or("").split(':').next().unwrap_or("").to_string();
    let mut k = format!("{}|{}", letters(&record["place"]), letters(&Value::String(trip)));
    for r in record["rows"].as_array().into_iter().flatten() {
        k.push('|');
        for c in r["cards"].as_array().into_iter().flatten() {
            k.push_str(c["colour"].as_str().unwrap_or("?"));
            k.push(',');
        }
    }
    k
}

#[cfg(test)]
mod tests {
    #[test]
    fn shape_ignores_counts() {
        let a = serde_json::json!({"place": "RV Park: X", "trip": "Camping: 20h 0m",
            "rows": [{"cards": [{"colour": "blue", "count": 3}, {"colour": "purple", "count": 1}]}]});
        let mut b = a.clone();
        b["rows"][0]["cards"][0]["count"] = serde_json::Value::Null;
        b["trip"] = "Camping: 20h Om".into();
        assert_eq!(shape_key(&a), shape_key(&b));
        assert_ne!(same_key(&a), same_key(&b));
        let mut c = a.clone();
        c["rows"][0]["cards"][1]["colour"] = "orange".into();
        assert_ne!(shape_key(&a), shape_key(&c));
    }

    use super::*;

    #[test]
    fn counts_read() {
        assert_eq!(counts("5 3 1 5", 4), vec![Some(5), Some(3), Some(1), Some(5)]);
        assert_eq!(counts("5 3 l 5", 4), vec![Some(5), Some(3), Some(1), Some(5)]);
        assert_eq!(counts("5 3", 4), vec![None; 4]);
        assert_eq!(counts("12 S", 2), vec![Some(12), Some(5)]);
    }

    #[test]
    fn title() {
        assert!(is_title("Trip Rewards"));
        assert!(is_title("Trip  Rewards "));
        assert!(!is_title("Rewards"));
    }

    #[test]
    fn place_and_trip() {
        assert!(is_place("RV Park: Sunset Shoals"));
        assert!(!is_place("Par / oldf-") && !is_place("") && !is_place("RV Park: S"));
        assert!(is_trip("Hiking: 6h 0m") && !is_trip("Hiking") && !is_trip("Camping: 20h Ono"));
    }
}
