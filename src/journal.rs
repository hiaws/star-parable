//! The log for finding out why an alert spoke, or why it did not: %LOCALAPPDATA%\StarParable\log.txt.
//!
//! It gets each line of the console, what changes in the game, and when the condition of a rule
//! begins or stops to hold. When something happens that a rule waits for, it also says whether
//! that rule could speak. It never leaves this PC, and has neither the player's name, balance nor
//! lines of Game.log in it. It does have what the narrator said, such as what a contract paid.

use crate::alerts::{Alert, Moment};
use crate::facts::{self, Facts, Value};
use crate::{settings, telemetry, win};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const FULL: u64 = 5_000_000; // bytes. Then it becomes the older one, and a new one begins

/// Never written down.
const PRIVATE: &[&str] = &["money"];
/// Changes all the time, and tells nothing.
const RESTLESS: &[&str] = &["boosting", "menu_open"];
/// Numbers whose changes count, and by how much. All others are only in the full lists.
const STEPS: &[(&str, f64)] =
    &[("health", 10.0), ("oxygen", 10.0), ("hull", 10.0), ("intoxication", 0.5), ("crime_stat", 1.0)];

thread_local! {
    // Only the thread that runs the alerts has one, and no test does.
    static JOURNAL: RefCell<Option<Journal>> = RefCell::new(None);
    // The same lines for a report, while there is one: see report.rs.
    static COPY: RefCell<Option<Vec<String>>> = RefCell::new(None);
}

struct Journal {
    path: PathBuf,
    file: Option<File>,
    size: u64,
}

impl Journal {
    fn open(path: PathBuf) -> std::io::Result<Journal> {
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let size = file.metadata()?.len();
        Ok(Journal { path, file: Some(file), size })
    }

    fn write(&mut self, line: &str) {
        if self.size >= FULL {
            self.file = None; // Windows does not rename it while it is open
            let _ = fs::rename(&self.path, older(&self.path));
            match Journal::open(self.path.clone()) {
                Ok(new) => *self = new,
                Err(_) => return,
            }
            if self.size >= FULL {
                return self.file = None; // it could not be moved away, so it must not grow
            }
        }
        if let Some(file) = &mut self.file {
            if file.write_all(line.as_bytes()).is_ok() {
                self.size += line.len() as u64;
            }
        }
    }
}

fn older(path: &Path) -> PathBuf {
    path.with_file_name("log-older.txt")
}

/// Starts to write, if Windows lets us. It is not worth a message if not.
pub fn open() {
    if let Some(journal) = settings::log_file().and_then(|path| Journal::open(path).ok()) {
        JOURNAL.with(|slot| *slot.borrow_mut() = Some(journal));
        note(&format!("======== {} {}", crate::NAME, win::date()));
    }
}

/// Keeps a copy of each new line for `copied`, or no longer.
pub fn copy(on: bool) {
    COPY.with(|copy| *copy.borrow_mut() = on.then(Vec::new));
}

/// The lines since the last time.
pub fn copied() -> Vec<String> {
    COPY.with(|copy| copy.borrow_mut().as_mut().map(std::mem::take).unwrap_or_default())
}

/// The last lines of the log, of about this many bytes.
pub fn end(bytes: u64) -> String {
    let read = || {
        let mut file = File::open(settings::log_file()?).ok()?;
        let from = file.metadata().ok()?.len().saturating_sub(bytes);
        file.seek(SeekFrom::Start(from)).ok()?;
        let mut data = Vec::new();
        file.read_to_end(&mut data).ok()?;
        let text = String::from_utf8_lossy(&data).into_owned();
        Some(if from > 0 { text.split_once('\n')?.1.to_string() } else { text })
    };
    read().unwrap_or_default()
}

/// Adds a line, with the time.
pub fn note(text: &str) {
    COPY.with(|copy| {
        if let Some(copy) = copy.borrow_mut().as_mut() {
            copy.push(format!("{} {}", win::clock(), text.trim_matches('\n')));
        }
    });
    JOURNAL.with(|slot| {
        if let Some(journal) = slot.borrow_mut().as_mut() {
            let text = text.trim_matches('\n').replace('\n', "\r\n         ");
            journal.write(&format!("{} {text}\r\n", win::clock()));
        }
    });
}

/// Everything known right now, in one line.
pub fn all(alerts: &[Alert], facts: &Facts) -> String {
    let known = names(alerts).into_iter().filter(|name| facts.get(name).is_some());
    known.map(|name| format!("{name}={}", facts.text(&name))).collect::<Vec<_>>().join(", ")
}

/// Every fact that may be written down.
pub fn names(alerts: &[Alert]) -> Vec<String> {
    let built_in = facts::built_in().into_iter().map(|(name, ..)| name.to_string());
    let own = alerts.iter().flat_map(|alert| alert.remembered.iter().map(|own| own.fact.clone()));
    built_in.chain(own).filter(|name| !PRIVATE.contains(&name.as_str())).collect()
}

/// Notices what is worth a line.
#[derive(Default)]
pub struct Watcher {
    names: Vec<String>,
    facts: HashMap<String, Value>, // as they were last written down
    holds: HashMap<(String, String), bool>,
}

impl Watcher {
    /// After the alerts were loaded.
    pub fn restart(&mut self, alerts: &[Alert]) {
        self.names = names(alerts);
        self.names.retain(|name| !RESTLESS.contains(&name.as_str()));
        self.holds.clear();
    }

    /// What to write down now, before the alerts speak.
    pub fn look(&mut self, alerts: &[Alert], facts: &Facts, moments: &[Moment]) -> Vec<String> {
        let mut lines = Vec::new();
        let mut changes = Vec::new();
        for name in &self.names {
            let (old, new) = (self.facts.get(name), facts.get(name));
            if changed(name, old, new) {
                changes.push(format!("{name}={}", facts.text(name)));
                match new {
                    Some(value) => self.facts.insert(name.clone(), value.clone()),
                    None => self.facts.remove(name),
                };
            }
        }
        if !changes.is_empty() {
            lines.push(format!("  now {}", changes.join(", ")));
        }
        for moment in moments {
            let event = match moment {
                Moment::Event(event) => telemetry::EVENTS.iter().find(|(number, _)| number == event),
                _ => None,
            };
            if let Some((_, name)) = event {
                lines.push(format!("  event {name}. Known: {}", all(alerts, facts)));
            }
            for (alert, rule) in rules(alerts) {
                if rule.on.iter().any(|on| on.matches(moment).is_some()) {
                    let answer = match rule.when.as_ref().map_or(Some(true), |when| when.holds(facts)) {
                        Some(true) => "it happened, and the condition holds",
                        Some(false) => "it happened, but the condition does not hold",
                        None => "it happened, but the condition needs something unknown",
                    };
                    lines.push(format!("  rule {}/{}: {answer}", alert.id, rule.name));
                }
            }
        }
        for (alert, rule) in rules(alerts).filter(|(_, rule)| rule.on.is_empty()) {
            let holds = rule.when.as_ref().map_or(false, |when| when.holds(facts) == Some(true));
            let known = self.holds.insert((alert.id.clone(), rule.name.clone()), holds).unwrap_or(false);
            if holds != known {
                let what = if holds { "the condition holds" } else { "the condition no longer holds" };
                lines.push(format!("  rule {}/{}: {what}", alert.id, rule.name));
            }
        }
        lines
    }
}

/// Every rule of the alerts that are on.
fn rules(alerts: &[Alert]) -> impl Iterator<Item = (&Alert, &crate::alerts::Rule)> {
    let on = alerts.iter().filter(|alert| alert.on);
    on.flat_map(|alert| alert.rules.iter().map(move |rule| (alert, rule)))
}

fn changed(name: &str, old: Option<&Value>, new: Option<&Value>) -> bool {
    match (old, new) {
        (Some(Value::Number(old)), Some(Value::Number(new))) => {
            let step = STEPS.iter().find(|(known, _)| *known == name);
            // Dead or alive is never a small step.
            step.map_or(false, |(_, step)| (new - old).abs() >= *step || (*old < 1.0) != (*new < 1.0))
        }
        // Numbers come and go with the seat: only those that count are worth it.
        (Some(Value::Number(_)), None) | (None, Some(Value::Number(_))) => {
            STEPS.iter().any(|(known, _)| *known == name)
        }
        (old, new) => old != new,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::from_text;

    fn number(value: f64) -> Option<Value> {
        Some(Value::Number(value))
    }

    #[test]
    fn says_why_a_rule_stayed_quiet() {
        let text = include_str!("../alerts/last-words/alert.ini");
        let mut alerts = vec![from_text("last-words", text)];
        let mut facts = Facts::default();
        let mut watcher = Watcher::default();
        watcher.restart(&alerts);
        facts.set("breathable", Some(Value::YesNo(true)));
        facts.set("body_temperature", number(36.5));
        facts.set("health", number(100.0));
        facts.set("money", number(1234.0));
        assert_eq!(watcher.look(&alerts, &facts, &[]), ["  now health=100, breathable=yes"]);
        assert_eq!(watcher.look(&alerts, &facts, &[]), [""; 0]);

        let downed = [Moment::Event(6)];
        let lines = watcher.look(&alerts, &facts, &downed);
        assert!(lines[0].starts_with("  event downed. Known: health=100"), "{lines:?}");
        assert!(lines.iter().all(|line| !line.contains("money") && !line.contains("1234")));
        let quiet = "  rule last-words/suffocated: it happened, but the condition does not hold";
        assert!(lines.iter().any(|line| line == quiet), "{lines:?}");

        alerts[0].on = false;
        assert_eq!(watcher.look(&alerts, &facts, &downed).len(), 1); // only the event
    }

    #[test]
    fn small_steps_are_not_worth_a_line() {
        let alerts = vec![from_text("test", "[hurt]\nwhen = health < 50\n")];
        let mut facts = Facts::default();
        let mut watcher = Watcher::default();
        watcher.restart(&alerts);
        let mut at = |health| {
            facts.set("health", health);
            watcher.look(&alerts, &facts, &[]).join("|")
        };
        assert_eq!(at(number(100.0)), "  now health=100");
        assert_eq!(at(number(95.0)), "");
        assert_eq!(at(number(49.0)), "  now health=49|  rule test/hurt: the condition holds");
        assert_eq!(at(number(1.5)), "  now health=1.5");
        assert_eq!(at(number(0.0)), "  now health=0");
        assert_eq!(at(None), "  now health=unknown|  rule test/hurt: the condition no longer holds");
    }

    #[test]
    fn a_full_log_makes_room() {
        let folder = std::env::temp_dir().join(format!("star-parable-log-{}", std::process::id()));
        let path = folder.join("log.txt");
        let mut journal = Journal::open(path.clone()).unwrap();
        journal.write("one\r\n");
        journal.size = FULL;
        journal.write("two\r\n");
        assert_eq!(fs::read_to_string(older(&path)).unwrap(), "one\r\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), "two\r\n");
        drop(journal);
        fs::remove_dir_all(&folder).unwrap();
    }
}
