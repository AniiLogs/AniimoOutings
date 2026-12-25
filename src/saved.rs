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
use std::time::Duration;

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

/// How long the numbers must stay as they are after a change before they count as all written. The game puts its saved
/// values away one after another, not all at once, and aLogs looks every 2 s and writes its file only when something
/// changed: two of its looks and a little more without a change. (Up to 0.1.4 the first change was taken for all of them, so
/// a look in the middle sent some of this trip's totals and some of an earlier trip's.)
pub const QUIET: Duration = Duration::from_millis(4500);
/// With no change at all by then, there won't be one: every total is the same as before (or the game saved none).
pub const NO_CHANGE: Duration = Duration::from_secs(10);
/// The longest a read trip waits, whatever the numbers do.
pub const MOST: Duration = Duration::from_secs(20);

/// The game's numbers while a read trip waits for them: from how they were before the screen to when they have all come.
/// Times are since any fixed moment (the caller's clock), so the tests need no waiting.
pub struct Wait {
    since: Duration,
    before: Option<Rewards>,
    now: Option<Rewards>,
    changed_at: Option<Duration>,
}

impl Wait {
    pub fn new(since: Duration, before: Option<Rewards>) -> Wait {
        Wait { since, now: before.clone(), before, changed_at: None }
    }

    /// The numbers as they are now (None: aLogs shares none).
    pub fn see(&mut self, at: Duration, now: Option<Rewards>) {
        if now != self.now {
            // the first numbers after there were none to compare with aren't a change
            if self.now.is_some() && now.is_some() {
                self.changed_at = Some(at);
            }
            self.now = now;
        }
    }

    /// Have all of this trip's numbers come: some changed, and nothing has since for QUIET?
    pub fn settled(&self, at: Duration) -> bool {
        self.now.is_some() && self.now != self.before && self.changed_at.is_some_and(|t| at.saturating_sub(t) >= QUIET)
    }

    /// Is there nothing more to wait for?
    pub fn over(&self, at: Duration) -> bool {
        let waited = at.saturating_sub(self.since);
        self.now.is_none() || self.settled(at) || waited >= MOST || (self.changed_at.is_none() && waited >= NO_CHANGE)
    }

    /// What goes with the record (None without numbers), and the numbers as they are, the next trip's "before".
    pub fn done(self, at: Duration) -> (Option<Value>, Option<Rewards>) {
        let settled = self.settled(at);
        let v = self.now.as_ref().map(|now| for_record(self.before.as_ref(), now, settled));
        (v, self.now)
    }
}

/// What goes with the record: every reward's number after the screen, which changed since before it (this trip's), and
/// whether they had all come (`settled`: only then does a number that didn't change say anything about this trip).
fn for_record(before: Option<&Rewards>, after: &Rewards, settled: bool) -> Value {
    let items: Map<String, Value> = after.iter().map(|(id, n)| (id.to_string(), json!(n))).collect();
    let changed: Vec<u64> = match before {
        Some(b) => after.iter().filter(|(id, n)| b.get(id) != Some(n)).map(|(id, _)| *id).collect(),
        None => Vec::new(),
    };
    json!({"items": items, "changed": changed, "before": before.is_some(), "settled": settled})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_compares() {
        let before = parse(r#"{"time": 1, "values": {"CampCarDispatchRewardItemIds_5": 3, "CampCarDispatchRewardItemIds_6": 1, "Other_7": 2}}"#).unwrap();
        assert_eq!(before, Rewards::from([(5, 3), (6, 1)]));
        let after = Rewards::from([(5, 9), (6, 1), (8, 2)]);
        let v = for_record(Some(&before), &after, true);
        assert_eq!(v["changed"], json!([5, 8]));
        assert_eq!(v["items"]["8"], json!(2));
        assert_eq!(for_record(None, &after, false)["changed"], json!([]));
        assert!(parse("{}").is_none());
        assert!(parse(r#"{"time": 1, "values": {}}"#).is_none(), "before login");
    }

    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// The game saves one total after another: aLogs' look in the middle has only some of them.
    #[test]
    fn waits_for_all_the_numbers() {
        let before = Rewards::from([(1, 11), (2, 6), (3, 18)]);
        let half = Rewards::from([(1, 14), (2, 6), (3, 18)]);
        let all = Rewards::from([(1, 14), (2, 9), (3, 19)]);
        let mut w = Wait::new(at(1000), Some(before.clone()));
        w.see(at(1000), Some(before.clone()));
        assert!(!w.over(at(1000)));
        w.see(at(4000), Some(half));
        assert!(!w.over(at(4000)), "the first change isn't all of them (0.1.4 sent here)");
        w.see(at(6000), Some(all.clone()));
        assert!(!w.over(at(10_400)), "4.4 s after the last change");
        assert!(w.over(at(10_500)));
        let (v, now) = w.done(at(10_500));
        let v = v.unwrap();
        assert_eq!(v["items"], json!({"1": 14, "2": 9, "3": 19}));
        assert_eq!(v["changed"], json!([1, 2, 3]));
        assert_eq!(v["settled"], json!(true));
        assert_eq!(now, Some(all));
    }

    #[test]
    fn never_waits_for_ever() {
        // nothing shared: at once
        let w = Wait::new(at(0), None);
        assert!(w.over(at(0)));
        assert_eq!(w.done(at(0)), (None, None));
        // the same totals as before: no change comes
        let same = Rewards::from([(1, 11)]);
        let w = Wait::new(at(0), Some(same.clone()));
        assert!(!w.over(at(9_999)));
        assert!(w.over(at(10_000)));
        let v = w.done(at(10_000)).0.unwrap();
        assert_eq!((&v["changed"], &v["settled"]), (&json!([]), &json!(false)));
        // still changing after MOST
        let mut w = Wait::new(at(0), Some(same));
        for i in 1..=10u64 {
            w.see(at(i * 2000), Some(Rewards::from([(1, 11 + i as i64)])));
        }
        assert!(w.over(at(20_000)));
        assert_eq!(w.done(at(20_000)).0.unwrap()["settled"], json!(false));
        // aLogs stops sharing them meanwhile
        let mut w = Wait::new(at(0), Some(Rewards::from([(1, 11)])));
        w.see(at(1000), None);
        assert!(w.over(at(1000)));
    }

    /// The numbers were first there after the screen came up: nothing says which are this trip's.
    #[test]
    fn no_before() {
        let mut w = Wait::new(at(0), None);
        w.see(at(500), Some(Rewards::from([(1, 11)])));
        assert!(!w.over(at(500)));
        assert!(w.over(at(10_000)));
        let v = w.done(at(10_000)).0.unwrap();
        assert_eq!((&v["before"], &v["changed"], &v["settled"]), (&json!(false), &json!([]), &json!(false)));
    }
}
