//! The game's own record of outing rewards, as aLogs shares it: a second look at each trip, to check what the screen
//! read.
//!
//! The game keeps, per account, each outing reward's total from the last trip that brought it (its PlayerPrefs
//! "CampCarDispatchRewardItemIds_<item id>", used for the "?" on rewards never brought back). aLogs reads the game's
//! saved data for the signed-in account (an Account settings option) and writes it, without the UID, to
//! `%LOCALAPPDATA%\aLogs\meter\game-saved.json`: `{"time": ms, "values": {"CampCarDispatchRewardItemIds_100123": 9}}`.
//! This plug-in reads only that file, never the registry. With no file (an older aLogs, or the option off) there is
//! nothing to check and the screen is sent as read.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

const KEY: &str = "CampCarDispatchRewardItemIds_";

/// Item id -> its total in the last trip that brought it.
pub type Rewards = BTreeMap<u64, i64>;

fn file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("aLogs").join("meter").join("game-saved.json"))
}

/// The outing rewards in aLogs' copy of the game's saved data, or None when there is none. Empty counts as none:
/// aLogs writes "values": {} before the game has logged in (its UID isn't known yet), and a "before" taken then would
/// make every reward look changed.
pub fn rewards() -> Option<Rewards> {
    let text = std::fs::read_to_string(file()?).ok()?;
    parse(&text)
}

fn parse(text: &str) -> Option<Rewards> {
    let v: Value = serde_json::from_str(text).ok()?;
    let values = v.get("values")?.as_object()?;
    let rewards: Rewards = values
        .iter()
        .filter_map(|(k, n)| Some((k.strip_prefix(KEY)?.parse::<u64>().ok()?, n.as_i64()?)))
        .collect();
    (!rewards.is_empty()).then_some(rewards)
}

/// What goes with the record: every reward's number after the screen, and which changed since before it (this trip's,
/// when the game wrote them while the screen was up).
pub fn for_record(before: Option<&Rewards>, after: &Rewards) -> Value {
    let items: Map<String, Value> = after.iter().map(|(id, n)| (id.to_string(), json!(n))).collect();
    let changed: Vec<u64> = match before {
        Some(b) => after.iter().filter(|(id, n)| b.get(id) != Some(n)).map(|(id, _)| *id).collect(),
        None => Vec::new(),
    };
    json!({"items": items, "changed": changed, "before": before.is_some()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_compares() {
        let before = parse(r#"{"time": 1, "values": {"CampCarDispatchRewardItemIds_5": 3, "CampCarDispatchRewardItemIds_6": 1, "Other_7": 2}}"#).unwrap();
        assert_eq!(before, Rewards::from([(5, 3), (6, 1)]));
        let after = Rewards::from([(5, 9), (6, 1), (8, 2)]);
        let v = for_record(Some(&before), &after);
        assert_eq!(v["changed"], json!([5, 8]));
        assert_eq!(v["items"]["8"], json!(2));
        assert_eq!(for_record(None, &after)["changed"], json!([]));
        assert!(parse("{}").is_none());
        assert!(parse(r#"{"time": 1, "values": {}}"#).is_none(), "before login");
    }
}
