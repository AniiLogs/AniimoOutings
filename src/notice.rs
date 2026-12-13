//! A notice over the game when a trip was sent (or couldn't be), shown by aLogs in the player's chosen place, queued
//! with every other plug-in's (aLogs docs/plugin-makers.md, "Notices over the game").
//!
//! A notice is a JSON file in `%LOCALAPPDATA%\aLogs\meter\notices\`, written whole then renamed, named so the names
//! sort by time. It's written only while `%LOCALAPPDATA%\aLogs\meter\status.json` says `"notices": true` and is under
//! 5 s old (otherwise nobody shows it), and only while the player's "notices" setting (settings.json in the data
//! folder, on when missing) is on.

use crate::{now_ms, write_whole};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// The notice kind in plugin.json's "notices".
pub const KIND: &str = "aniimo-outings";
pub const GREEN: &str = "#3ecf8e";
pub const AMBER: &str = "#f0b44c";
pub const RED: &str = "#ef6461";

fn meter_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("aLogs").join("meter"))
}

/// Whether aLogs takes notices now.
fn allowed() -> bool {
    let Some(status) = meter_dir()
        .and_then(|d| fs::read_to_string(d.join("status.json")).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return false;
    };
    if status.get("notices").and_then(Value::as_bool) != Some(true) {
        return false;
    }
    // "time" is the meter's clock in seconds since 1970 (with a fraction); take milliseconds too
    let Some(t) = status.get("time").and_then(Value::as_f64) else { return false };
    let t_ms = if t < 1e11 { t * 1000.0 } else { t };
    (now_ms() as f64 - t_ms).abs() < 5000.0
}

/// The player's setting: settings.json's "notices", on when missing.
pub fn wanted(data: &Path) -> bool {
    fs::read_to_string(data.join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|s| s.get("notices").and_then(Value::as_bool))
        .unwrap_or(true)
}

/// One notice, if the player wants them and aLogs takes them now. `head` and `detail` are cut to 120 characters by
/// aLogs.
pub fn show(data: &Path, head: &str, detail: &str, accent: &str) {
    if !wanted(data) || !allowed() {
        return;
    }
    let Some(dir) = meter_dir().map(|d| d.join("notices")) else { return };
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let body = json!({"head": head, "detail": detail, "accent": accent, "screen": null, "from": KIND});
    let name = format!("{}-{}-{}.json", now_ms(), KIND, std::process::id());
    let _ = write_whole(&dir.join(name), body.to_string().as_bytes());
}
