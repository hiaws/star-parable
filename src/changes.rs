//! What the player changed in the alerts: only that, in a file of its own (see settings.rs), and on
//! top of whatever the alert files say. So a new version can improve everything else.
//!
//! A change stays until the player takes it back. It is only removed if it no longer means the same:
//! if its rule or the limit is gone, or if the rule has a higher `behavior` than back then. A new
//! default value is no reason, and neither is an alert that is missing or broken right now, a mistake
//! that the player made in the file, or an older version of the program that does not know a rule yet.

use crate::alerts::{self, Alert, Rule};
use crate::engine::Name;
use std::collections::BTreeMap;
use std::sync::Arc;

const ABOUT: &str = "\
# What you changed in the alerts, and nothing else. It goes on top of the alerts that come with the program, also
# after an update. A line only disappears if you set it back to the default, or if its alert works differently now.
";
const VERSION: &str = "# Written by version ";
const NEVER: &str = "never";
const LONGEST: f64 = 86_400.0; // seconds
const LARGEST: f64 = 1e9; // limit

/// Something in a rule that the player can change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub rule: String,
    pub key: String,   // as in the alert file, or a limit such as "fuel <"
    pub label: String, // the same for people
    pub value: String,
    pub default: String,
}

#[derive(Debug, Default, PartialEq)]
struct Change {
    behavior: Option<u32>, // of the rule that it was made for. None: the player wrote it by hand
    values: BTreeMap<String, String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    rules: BTreeMap<Name, Change>,
    newest: Version, // of the program that wrote it
}

type Version = [u32; 3];

fn version(text: &str) -> Version {
    let mut parts = text.trim().split('.').map(|part| part.parse().unwrap_or(0));
    [(); 3].map(|_| parts.next().unwrap_or(0))
}

/// What did not work out when changes met the alerts, for the player to read.
#[derive(Debug, Default, PartialEq)]
pub struct Trouble {
    pub removed: Vec<String>, // they are gone for good
    pub wrong: Vec<String>,   // they stay in the file, for the player to correct
}

impl Changes {
    pub fn parse(text: &str) -> Changes {
        let mut changes = Changes::default();
        let mut name: Option<Name> = None;
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if let Some(newest) = line.strip_prefix(VERSION) {
                changes.newest = version(newest);
            } else if let Some(section) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
                name = section.rsplit_once('/').map(|(id, rule)| (id.trim().into(), rule.trim().into()));
            } else if let (Some(name), Some((key, value)), false) =
                (&name, line.rsplit_once('='), line.starts_with('#'))
            {
                let change = changes.rules.entry(name.clone()).or_default();
                match (key.trim(), value.trim()) {
                    ("behavior", value) => change.behavior = value.parse().ok(),
                    (key, value) => {
                        change.values.insert(key.into(), value.into());
                    }
                }
            }
        }
        changes.tidy();
        changes
    }

    pub fn text(&self) -> String {
        let [major, minor, patch] = self.newest.max(version(env!("CARGO_PKG_VERSION")));
        let mut text = format!("{ABOUT}{VERSION}{major}.{minor}.{patch}\n");
        for ((id, rule), change) in &self.rules {
            text += &format!("\n[{id}/{rule}]\n");
            text += &change.behavior.map_or(String::new(), |behavior| format!("behavior = {behavior}\n"));
            change.values.iter().for_each(|(key, value)| text += &format!("{key} = {value}\n"));
        }
        text.replace('\n', "\r\n")
    }

    /// Remembers a value, or only that there is none if it is the default.
    pub fn set(&mut self, alert: &Alert, rule: &str, key: &str, value: Option<&str>) -> Result<(), String> {
        let name = (alert.id.clone(), rule.to_string());
        let (rule, setting) = alert
            .rules
            .iter()
            .find(|known| known.name == rule)
            .zip(alert.settings.iter().find(|setting| setting.rule == rule && setting.key == key))
            .ok_or("There is no such setting.")?;
        let value = value.map(|value| check(key, value)).transpose()?;
        let change = self.rules.entry(name).or_default();
        change.behavior = Some(rule.behavior);
        // All that does not fit this version is gone since `apply`. The rest are typos.
        self.newest = self.newest.max(version(env!("CARGO_PKG_VERSION")));
        match value.filter(|value| *value != setting.default) {
            Some(value) => change.values.insert(key.into(), value),
            None => change.values.remove(key),
        };
        self.tidy();
        Ok(())
    }

    /// Forgets everything about this alert.
    pub fn forget(&mut self, id: &str) {
        self.rules.retain(|(alert, _), _| alert != id);
    }

    fn tidy(&mut self) {
        self.rules.retain(|_, change| !change.values.is_empty());
    }

    /// Puts all alerts back to their defaults, and then the changes on top.
    pub fn apply(&mut self, alerts: &mut [Alert]) -> Trouble {
        let mut trouble = Trouble::default();
        let this = version(env!("CARGO_PKG_VERSION"));
        let (older, unchanged) = (self.newest > this, self.newest == this);
        for alert in alerts.iter_mut() {
            for setting in alert.settings.iter() {
                if let Some(rule) = alert.rules.iter_mut().find(|rule| rule.name == setting.rule) {
                    let _ = put(rule, &setting.key, &setting.default);
                }
            }
        }
        for ((id, name), change) in &mut self.rules {
            let alert = match alerts.iter_mut().find(|alert| alert.id == *id) {
                Some(alert) => alert,
                None => continue, // its package may come back
            };
            let known = alert.settings.clone();
            let (title, own) = (alert.title.clone(), alert.own);
            let mut rule = alert.rules.iter_mut().find(|rule| rule.name == *name);
            let now = rule.as_ref().map(|rule| rule.behavior);
            let by_hand = change.behavior.is_none();
            let same = by_hand || change.behavior == now;
            // Nothing can have changed since this version wrote the file, so what is not there is a typo.
            let typo = by_hand || unchanged && (same || now.is_none());
            // An alert file of the player's own is no new version of ours.
            let keep = own || older || change.behavior.is_some() && now.is_some() && change.behavior > now;
            change.values.retain(|key, value| {
                let setting = known.iter().find(|setting| setting.rule == *name && setting.key == *key);
                let (setting, rule) = match (setting, rule.as_deref_mut()) {
                    (Some(setting), Some(rule)) if same => (setting, rule),
                    _ if typo && !own => {
                        trouble.wrong.push(format!("{title} [{name}] has no \"{key}\" to change"));
                        return true;
                    }
                    _ if keep => return true,
                    _ => {
                        trouble.removed.push(format!("{title} [{name}]: {key} {value}"));
                        return false;
                    }
                };
                if let Err(problem) = check(key, value).and_then(|value| put(rule, key, &value)) {
                    trouble.wrong.push(format!("{title} [{name}], {}: {problem}", setting.label));
                }
                true
            });
        }
        self.tidy();
        for alert in alerts {
            let defaults = std::mem::take(&mut alert.settings);
            let mut new = settings(&alert.rules);
            for setting in &mut new {
                let same = |old: &&Setting| old.rule == setting.rule && old.key == setting.key;
                if let Some(old) = defaults.iter().find(same) {
                    setting.default = old.default.clone();
                }
            }
            alert.settings = Arc::new(new);
        }
        trouble
    }
}

/// Everything in these rules that the player can change and that makes a difference, as it is now.
pub fn settings(rules: &[Rule]) -> Vec<Setting> {
    let mut all = Vec::new();
    for rule in rules {
        let mut add = |key: &str, label: String, value: String| {
            let default = value.clone();
            all.push(Setting { rule: rule.name.clone(), key: key.into(), label, value, default });
        };
        let mut when = rule.when.clone();
        for (key, limit) in when.iter_mut().flat_map(|when| when.limits()) {
            add(&key, label(&key), limit.to_string());
        }
        // See docs/making-alerts.md for what counts together with what.
        let (moment, answer) = (!rule.on.is_empty(), !rule.follows.is_empty());
        if !moment {
            add("after", "Waits, in seconds".into(), rule.after.to_string());
        }
        if !rule.silent {
            let what =
                if moment || answer { "At most once in, seconds" } else { "Repeats after, in seconds" };
            add("repeat", what.into(), pauses(&rule.repeat));
        }
        if !moment && !answer {
            add("ends", "Must be gone for, in seconds".into(), rule.ends.to_string());
        }
        if let Some(within) = rule.within {
            add("within", "No later than, in seconds".into(), within.to_string());
        }
        if !rule.fed_up.is_empty() {
            add("patience", "Fed up after, times".into(), rule.patience.to_string());
        }
        if !rule.silent {
            add("priority", "Priority".into(), rule.priority.name().into());
        }
    }
    all
}

/// "ground_distance < #2" becomes "ground distance below (2)".
fn label(key: &str) -> String {
    let mut parts = key.split(' ');
    let fact = parts.next().unwrap_or_default().replace(&['_', '.'][..], " ");
    let sign = match parts.next() {
        Some("<") => "below",
        Some("<=") => "at most",
        Some(">") => "above",
        _ => "at least",
    };
    let which = parts.next().map_or(String::new(), |which| format!(" ({})", which.trim_start_matches('#')));
    let mut letters = fact.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string()).unwrap_or_default();
    format!("{first}{} {sign}{which}", letters.as_str())
}

fn pauses(pauses: &[f64]) -> String {
    match pauses {
        [] => NEVER.into(),
        pauses => pauses.iter().map(f64::to_string).collect::<Vec<_>>().join(", "),
    }
}

/// A value as we keep it, or why this setting cannot have it.
pub fn check(key: &str, value: &str) -> Result<String, String> {
    let number = |text: &str, least: f64, most: f64| {
        let text = text.trim().trim_end_matches(&['%', 's'][..]).trim_end();
        text.parse().ok().filter(|number: &f64| (least..=most).contains(number))
    };
    let decimal = value.replace(',', "."); // as many countries write it
    match key {
        "after" | "ends" | "within" => number(&decimal, 0.0, LONGEST)
            .map(|number| number.to_string())
            .ok_or_else(|| "Type a number of seconds from 0 to 86400.".into()),
        "repeat" => {
            let parts: Vec<&str> = value.split(',').map(str::trim).filter(|part| !part.is_empty()).collect();
            if parts.is_empty() || parts.len() == 1 && parts[0].eq_ignore_ascii_case(NEVER) {
                return Ok(NEVER.into());
            }
            let all: Option<Vec<f64>> = parts.into_iter().map(|part| number(part, 1.0, LONGEST)).collect();
            all.map(|all| pauses(&all)).ok_or_else(|| {
                "Type seconds from 1 to 86400, such as 30, or 10, 60 for a longer pause from the second \
                 time on, or never."
                    .into()
            })
        }
        "patience" => match value.trim().parse::<u32>() {
            Ok(times) if times > 0 => Ok(times.to_string()),
            _ => Err("Type a whole number from 1 on.".into()),
        },
        "priority" => match value.trim().to_lowercase().as_str() {
            known @ ("low" | "normal" | "high") => Ok(known.into()),
            _ => Err("Type low, normal or high.".into()),
        },
        _ => number(&decimal, -LARGEST, LARGEST)
            .map(|number| number.to_string())
            .ok_or_else(|| "Type a number, such as 20 or 0.5.".into()),
    }
}

/// Gives a rule a value that `check` or `settings` made.
pub fn put(rule: &mut Rule, key: &str, value: &str) -> Result<(), String> {
    match key {
        "after" | "ends" | "within" | "patience" | "priority" => {
            alerts::set(rule, key, value, &[], &|_| None)
        }
        "repeat" => alerts::set(rule, key, if value == NEVER { "" } else { value }, &[], &|_| None),
        _ => {
            let limits = rule.when.iter_mut().flat_map(|when| when.limits());
            let limit = limits.into_iter().find(|(known, _)| known == key).map(|(_, limit)| limit);
            *limit.ok_or("There is no such limit.")? = value.parse().map_err(|_| "expected a number")?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::from_text;

    const FUEL: &str = "title = Fuel\n[low]\nwhen = fuel < 25 and (fuel < 90 or health >= 1)\nafter = 5\n";

    fn value(alerts: &[Alert], key: &str) -> (String, String) {
        let found = alerts[0].settings.iter().find(|setting| setting.key == key).unwrap();
        (found.value.clone(), found.default.clone())
    }

    fn pair(value: &str, default: &str) -> (String, String) {
        (value.into(), default.into())
    }

    /// With a limit of 40 instead of 25, and a wait of 9 seconds instead of 5. An old version wrote it.
    fn changed() -> Changes {
        let alert = from_text("fuel", FUEL);
        let mut changes = Changes::default();
        changes.set(&alert, "low", "fuel <", Some(" 40 %")).unwrap();
        changes.set(&alert, "low", "after", Some("9")).unwrap();
        changes.newest = [4, 0, 0];
        changes
    }

    #[test]
    fn only_differences_are_kept() {
        let mut alerts = vec![from_text("fuel", FUEL)];
        let mut changes = changed();
        assert!(changes.text().ends_with("\r\n[fuel/low]\r\nbehavior = 1\r\nafter = 9\r\nfuel < = 40\r\n"));
        assert_eq!(Changes::parse(&changes.text()).rules, changes.rules);
        assert_eq!(changes.apply(&mut alerts), Trouble::default());
        assert_eq!(value(&alerts, "fuel <"), pair("40", "25"));
        assert_eq!(value(&alerts, "fuel < #2"), pair("90", "90"));
        assert_eq!(alerts[0].rules[0].after, 9.0);
        // The default is no change, whether typed or asked for.
        changes.set(&alerts[0], "low", "after", Some("5.0")).unwrap();
        changes.apply(&mut alerts);
        assert_eq!((alerts[0].rules[0].after, value(&alerts, "fuel <").0), (5.0, "40".into()));
        changes.set(&alerts[0], "low", "fuel <", None).unwrap();
        changes.apply(&mut alerts);
        assert_eq!(value(&alerts, "fuel <"), pair("25", "25"));
        assert_eq!(changes.rules, Changes::default().rules);
        assert!(changes.set(&alerts[0], "low", "oxygen <", Some("3")).is_err());
        assert!(changes.set(&alerts[0], "low", "after", Some("soon")).is_err());
        assert_eq!(changes.rules, Changes::default().rules);
    }

    /// A new version may change everything around it.
    #[test]
    fn updates_keep_changes() {
        for text in [
            FUEL.replace("25", "30").replace("after = 5", "after = 1"),
            FUEL.replace("when = ", "when = oxygen > 0 and ").replace(">= 1", "> 5"),
            format!("[new]\nwhen = fuel < 3\n{}", FUEL.replace("title = Fuel", "")),
        ] {
            let mut alerts = vec![from_text("fuel", &text)];
            let mut changes = changed();
            assert_eq!(changes.apply(&mut alerts), Trouble::default(), "{text}");
            assert_eq!(changes, changed());
            let rule = alerts[0].rules.iter().find(|rule| rule.name == "low").unwrap();
            assert_eq!(rule.after, 9.0);
        }
        // Not there, broken, or its package removed for now.
        let mut changes = changed();
        assert_eq!(changes.apply(&mut [from_text("other", FUEL)]), Trouble::default());
        assert_eq!(changes, changed());
    }

    #[test]
    fn only_what_works_differently_is_removed() {
        let gone = |text: &str| {
            let mut alerts = vec![from_text("fuel", text)];
            let mut changes = changed();
            let trouble = changes.apply(&mut alerts);
            assert_eq!(trouble.wrong, Vec::<String>::new());
            (trouble.removed.len(), changes.rules.values().map(|change| change.values.len()).sum::<usize>())
        };
        assert_eq!(gone(&FUEL.replace("fuel <", "quantum_fuel <")), (1, 1)); // only the limit
        assert_eq!(gone(&FUEL.replace("[low]", "[empty]")), (2, 0));
        assert_eq!(gone(&FUEL.replace("after", "behavior = 2\nafter")), (2, 0));
        // Not by an older version than the one that wrote it, which says so again.
        let later = changed().text().replace(env!("CARGO_PKG_VERSION"), "99.0.1");
        let mut changes = Changes::parse(&later);
        assert_eq!(
            changes.apply(&mut [from_text("fuel", &FUEL.replace("[low]", "[empty]"))]),
            Trouble::default()
        );
        assert_eq!(changes.text(), later);
        // Nor something mistyped in a file that this version wrote, but what works differently.
        let mine = changed().text().replace("fuel <", "fule <");
        let (mut changes, mut alerts) = (Changes::parse(&mine), vec![from_text("fuel", FUEL)]);
        let trouble = changes.apply(&mut alerts);
        assert_eq!((trouble.removed.len(), trouble.wrong.len(), changes.text()), (0, 1, mine.clone()));
        let trouble = changes.apply(&mut [from_text("fuel", &FUEL.replace("after", "behavior = 2\nafter"))]);
        assert_eq!((trouble.removed.len(), trouble.wrong.len()), (2, 0));
        // Neither what belongs to the player nor what a newer version left behind.
        let mut own = from_text("fuel", &FUEL.replace("[low]", "[empty]"));
        own.own = true;
        let mut changes = changed();
        assert_eq!(changes.apply(&mut [own]), Trouble::default());
        assert_eq!(changes, changed());
        let newer = changed().text().replace("behavior = 1", "behavior = 2");
        let (mut changes, mut alerts) = (Changes::parse(&newer), vec![from_text("fuel", FUEL)]);
        assert_eq!(changes.apply(&mut alerts), Trouble::default());
        assert_eq!((changes, value(&alerts, "fuel <").0), (Changes::parse(&newer), "25".into()));
    }

    #[test]
    fn mistakes_by_hand_do_no_harm() {
        let text = "\u{feff}nonsense\n[fuel/low]\n# fuel < = 1\nfuel < = much\nafter = 7\n[x]\na = b\n\
                    [fuel/lowe]\nafter = 3\n[fule/low]\nafter = 3\n[fuel/low]\nfule < = 1\n";
        let (mut changes, mut alerts) = (Changes::parse(text), vec![from_text("fuel", FUEL)]);
        let trouble = changes.apply(&mut alerts);
        assert_eq!((trouble.removed.len(), trouble.wrong.len()), (0, 3));
        assert_eq!((value(&alerts, "fuel <").0, alerts[0].rules[0].after), ("25".into(), 7.0));
        changes.set(&alerts[0], "low", "after", Some("8")).unwrap();
        assert_eq!(changes.apply(&mut alerts).removed.len(), 0);
        for kept in ["fuel < = much", "fule < = 1", "[fuel/lowe]\r\nafter = 3", "[fule/low]\r\nafter = 3"] {
            assert!(changes.text().contains(kept), "{kept}");
        }
    }

    #[test]
    fn values() {
        for (key, value, expected) in [
            ("after", "0,5 s", "0.5"),
            ("fuel <", "-3", "-3"),
            ("repeat", "10,60", "10, 60"),
            ("repeat", "", "never"),
            ("repeat", "Never", "never"),
            ("priority", "High", "high"),
            ("patience", "2", "2"),
        ] {
            assert_eq!(check(key, value).as_deref(), Ok(expected), "{key} {value}");
        }
        for (key, value) in [
            ("after", "-1"),
            ("after", "99999"),
            ("repeat", "0"),
            ("repeat", "5, x"),
            ("patience", "0"),
            ("priority", "top"),
            ("fuel <", "inf"),
            ("fuel <", "NaN"),
            ("fuel <", ""),
        ] {
            assert!(check(key, value).is_err(), "{key} {value}");
        }
        assert_eq!(label("ground_distance >= #2"), "Ground distance at least (2)");
    }

    /// Every default is a value that the player could type, so that all of them can be put back.
    #[test]
    fn everything_we_supply_can_be_changed() {
        let (mut alerts, _) = alerts::load(&["alerts".into(), "addons".into()]);
        for alert in &mut alerts {
            for Setting { rule, key, default, .. } in alert.settings.clone().iter() {
                assert_eq!(check(key, default).as_ref(), Ok(default), "{}/{rule} {key}", alert.id);
                let rule = alert.rules.iter_mut().find(|known| known.name == *rule).unwrap();
                put(rule, key, default).unwrap();
            }
            assert_eq!(settings(&alert.rules), *alert.settings, "{}", alert.id);
        }
    }
}
