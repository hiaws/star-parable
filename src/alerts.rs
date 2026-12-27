//! Reads the alerts: one folder each, with an alert.ini and sounds.
//! docs/making-alerts.md describes the files.

use crate::changes::{self, Setting};
use crate::condition::{Condition, Lookup};
use crate::facts::{self, Facts, Kind, Value};
use crate::telemetry::EVENTS;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

pub const FILE: &str = "alert.ini";
pub const OWN: &str = "my-alerts"; // the folder for the player's

pub struct Alert {
    pub id: String, // the name of its folder
    pub title: String,
    pub about: String,
    pub on: bool,
    pub show: Vec<(String, String)>, // facts to print when they change: name and full name
    pub rules: Vec<Rule>,
    pub remembered: Vec<Remembered>,
    pub places: Vec<Place>,
    pub folders: Vec<PathBuf>, // where its sounds are: ours, then the player's own
    pub own: bool,             // its alert.ini is one of the player's own
    pub settings: Arc<Vec<Setting>>, // what the player can change in it. See changes.rs
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low,
    Normal,
    High,
}

impl Priority {
    pub fn name(self) -> &'static str {
        match self {
            Priority::Low => "low",
            Priority::Normal => "normal",
            Priority::High => "high",
        }
    }
}

/// When to speak, and what to say. Times are in seconds.
pub struct Rule {
    pub name: String,
    pub title: String, // the same for people, and what it is about. Only the editor shows these
    pub about: String,
    pub notes: Vec<(String, String)>, // what a setting is for, by its key. See changes.rs
    pub when: Option<Condition>,
    pub on: Vec<Trigger>,       // moments. Without any, it speaks while `when` holds
    pub follows: Vec<usize>,    // speaks once after one of these has spoken, when `when` holds
    pub within: Option<f64>,    // how long after the other one is over. None: as long as its `ends`
    pub cancel: Vec<Trigger>,   // moments after which it no longer follows
    pub anew: Vec<usize>,       // once one of these has spoken, this one counts as over
    pub say: Option<String>,    // for the Windows voice, if there is no recording
    pub sounds: Vec<String>,    // how the names of fitting sounds start, best first
    pub again: Vec<String>,     // the same for repeats
    pub fed_up: Vec<String>,    // and when it has happened too often
    pub answers: Option<usize>, // plays the sound with the same number as this rule did
    pub patience: u32,          // how often is too often
    pub after: f64,             // it must last this long before we speak
    pub repeat: Vec<f64>,       // pauses before repeating; the last one stays. Empty: never repeat
    pub ends: f64,              // it must be gone this long before it counts as over
    pub priority: Priority,
    pub silent: bool,  // says nothing, and is only there for rules that follow it
    pub behavior: u32, // goes up when what a player may have changed means something else now
}

/// A fact that an alert makes itself from things that happen.
pub struct Remembered {
    pub fact: String,
    values: Vec<(Value, Trigger)>,
}

/// A place that the fact `arrived` can name: `[place levski]` with `match = Nyx > Levski`.
pub struct Place {
    pub name: String,
    pub matches: Vec<Vec<Part>>, // any of them. Each part must fit a deeper level than the one before
}

/// What one level of the location must be: the whole of it, or whole words in it.
#[derive(Debug, PartialEq)]
pub struct Part {
    pub text: String, // lower case
    pub whole: bool,  // `=Hurston`: the level is "Hurston", and not "Hurston Dynamics"
}

impl Part {
    /// Whether this level, by its internal name or the one shown, is what we look for.
    pub fn fits(&self, level: &str) -> bool {
        let lower = level.to_lowercase();
        if self.whole {
            return lower == self.text;
        }
        // Words end where letters and digits end, and in `NyxSolarSystem` before each capital.
        let camel = lower.len() == level.len();
        let edge = |at: usize| {
            let around = |text: &str| (text[..at].chars().next_back(), text[at..].chars().next());
            match around(&lower) {
                (Some(before), Some(after)) if before.is_alphanumeric() && after.is_alphanumeric() => {
                    camel
                        && level.is_char_boundary(at)
                        && matches!(around(level), (Some(before), Some(after)) if !before.is_uppercase() && after.is_uppercase())
                }
                _ => true,
            }
        };
        lower.match_indices(&self.text).any(|(at, found)| edge(at) && edge(at + found.len()))
    }
}

/// Something that just happened.
pub enum Moment {
    Event(u64),     // from telemetry
    Log(String),    // a line in Game.log
    Notice(String), // a notice on the HUD, from Game.log
}

pub enum Trigger {
    Event(u64),
    Log(Pattern),
    Notice(Pattern),
}

/// A text in which * stands for anything.
pub struct Pattern(Vec<String>);

impl Pattern {
    /// What each * stands for. The text may go on after the pattern.
    fn matches(&self, text: &str, from_start: bool) -> Option<Vec<String>> {
        let (first, others) = self.0.split_first()?;
        let start = if from_start {
            text.starts_with(first.as_str()).then_some(0)?
        } else {
            text.find(first.as_str())?
        };
        let mut rest = &text[start + first.len()..];
        let mut found = Vec::new();
        for (number, part) in others.iter().enumerate() {
            let last = number + 1 == others.len();
            let at = if last && part.is_empty() { rest.len() } else { rest.find(part.as_str())? };
            found.push(rest[..at].trim().to_string());
            rest = &rest[at + part.len()..];
        }
        Some(found)
    }
}

impl Trigger {
    fn parse(text: &str) -> Result<Trigger, String> {
        let (kind, rest) = text.split_once(' ').unwrap_or((text, ""));
        let rest = rest.trim();
        if kind == "event" {
            let event = EVENTS.iter().find(|(_, name)| *name == rest);
            return event.map(|(number, _)| Trigger::Event(*number)).ok_or_else(|| {
                let names: Vec<_> = EVENTS.iter().map(|(_, name)| *name).collect();
                format!("there is no event \"{rest}\", only {}", names.join(", "))
            });
        }
        if kind != "log" && kind != "notice" {
            return Err(format!("expected event, notice or log instead of \"{kind}\""));
        }
        if rest.trim_matches('*').len() < 3 {
            return Err(format!("expected at least 3 characters to look for after \"{kind}\""));
        }
        let pattern = Pattern(rest.split('*').map(String::from).collect());
        Ok(if kind == "log" { Trigger::Log(pattern) } else { Trigger::Notice(pattern) })
    }

    /// As in the file.
    pub fn text(&self) -> String {
        match self {
            Trigger::Event(event) => {
                let known = EVENTS.iter().find(|(number, _)| number == event);
                format!("event {}", known.map_or("", |(_, name)| name))
            }
            Trigger::Log(pattern) => format!("log {}", pattern.0.join("*")),
            Trigger::Notice(pattern) => format!("notice {}", pattern.0.join("*")),
        }
    }

    /// What each * in the pattern stands for, if this is the moment.
    pub fn matches(&self, moment: &Moment) -> Option<Vec<String>> {
        match (self, moment) {
            (Trigger::Event(wanted), Moment::Event(event)) => (wanted == event).then(Vec::new),
            (Trigger::Log(pattern), Moment::Log(line)) => pattern.matches(line, false),
            (Trigger::Notice(pattern), Moment::Notice(text)) => pattern.matches(text, true),
            _ => None,
        }
    }
}

/// Everything that any alert waits for.
pub fn triggers(alerts: &[Alert]) -> impl Iterator<Item = &Trigger> {
    let rules = alerts.iter().flat_map(|alert| &alert.rules);
    let own = alerts.iter().flat_map(|alert| &alert.remembered);
    let rules = rules.flat_map(|rule| rule.on.iter().chain(&rule.cancel));
    rules.chain(own.flat_map(|own| own.values.iter().map(|(_, trigger)| trigger)))
}

/// A moment that fits what an alert file says, such as "event dead" or "log killed by *". Each * is
/// something that nobody knows.
pub fn example(trigger: &str) -> Option<Moment> {
    let text = |pattern: Pattern| pattern.0.join("...");
    Some(match Trigger::parse(trigger).ok()? {
        Trigger::Event(event) => Moment::Event(event),
        Trigger::Log(pattern) => Moment::Log(text(pattern)),
        Trigger::Notice(pattern) => Moment::Notice(text(pattern)),
    })
}

/// Updates the facts that alerts make themselves.
pub fn remember(alerts: &[Alert], moment: &Moment, facts: &mut Facts) {
    for Remembered { fact, values } in alerts.iter().flat_map(|alert| &alert.remembered) {
        for (value, trigger) in values {
            if trigger.matches(moment).is_some() {
                facts.set(fact, Some(value.clone()));
            }
        }
    }
}

/// All alerts in these folders, and what is wrong with the others. Folders with the
/// same name belong together; the last alert.ini counts.
pub fn load(roots: &[PathBuf]) -> (Vec<Alert>, Vec<String>) {
    let mut folders: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for root in roots {
        for path in entries(root).into_iter().filter(|path| path.is_dir()) {
            let id = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            folders.entry(id).or_default().push(path);
        }
    }
    let mut alerts = Vec::new();
    let mut problems = Vec::new();
    for (id, folders) in folders {
        let file = match folders.iter().rev().map(|folder| folder.join(FILE)).find(|file| file.is_file()) {
            Some(file) => file,
            None => {
                problems.push(format!("{}: there is no {FILE} in it", folders[0].display()));
                continue;
            }
        };
        let text = std::fs::read(&file).map_err(|e| format!(": {e}"));
        match text.and_then(|text| parse(&id, &String::from_utf8_lossy(&text))) {
            Ok(alert) => {
                let root = file.ancestors().nth(2).and_then(Path::file_name);
                let own = root.map_or(false, |root| root == OWN);
                alerts.push(Alert { folders, own, ..alert });
            }
            Err(problem) => problems.push(format!("{}{problem}", file.display())),
        }
    }
    (alerts, problems)
}

pub fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten();
    let mut entries: Vec<PathBuf> = entries.filter_map(|entry| Some(entry.ok()?.path())).collect();
    entries.sort();
    entries
}

/// A file in one of the folders. If any of this differs, we load everything again.
#[derive(PartialEq)]
pub struct File {
    path: PathBuf,
    size: u64,
    changed: Option<SystemTime>,
}

pub fn file(path: PathBuf) -> Option<File> {
    let data = std::fs::metadata(&path).ok()?;
    Some(File { path, size: data.len(), changed: data.modified().ok() })
}

/// Every file that belongs to an alert: root\alert\file or root\alert\voice\file.
pub fn files(roots: &[PathBuf]) -> Vec<File> {
    let mut files = Vec::new();
    let mut folders = roots.to_vec();
    for _ in 0..3 {
        let paths: Vec<PathBuf> = folders.iter().flat_map(|folder| entries(folder)).collect();
        folders.clear();
        for path in paths {
            match std::fs::metadata(&path) {
                Ok(data) if data.is_dir() => folders.push(path),
                _ => files.extend(file(path)),
            }
        }
    }
    files
}

/// One `[section]`: its first line, its name, and its keys with their lines.
struct Section<'a> {
    line: usize,
    name: &'a str,
    keys: Vec<(usize, &'a str, &'a str)>,
}

/// Errors start with the line, such as ":12: ...".
pub fn parse(id: &str, text: &str) -> Result<Alert, String> {
    let mut sections = vec![Section { line: 1, name: "", keys: Vec::new() }];
    for (number, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let (number, line) = (number + 1, line.trim());
        if line.is_empty() || line.starts_with(&['#', ';'][..]) {
            continue;
        }
        if let Some(name) = line.strip_prefix('[') {
            let name = name.strip_suffix(']').ok_or(format!(":{number}: a \"]\" is missing"))?.trim();
            if sections.iter().any(|section| section.name == name) {
                return Err(format!(":{number}: [{name}] is there twice"));
            }
            sections.push(Section { line: number, name, keys: Vec::new() });
        } else {
            let (key, value) = line.split_once('=').ok_or(format!(":{number}: expected \"name = value\""))?;
            let section = sections.last_mut().expect("there is always one");
            section.keys.push((number, key.trim(), value.trim()));
        }
    }
    let head = sections.remove(0);
    let (remembered, rules): (Vec<_>, Vec<_>) =
        sections.into_iter().partition(|section| section.name.starts_with("fact "));
    let (places, rules): (Vec<_>, Vec<_>) =
        rules.into_iter().partition(|section| section.name.starts_with("place "));
    let places: Vec<Place> = places.iter().map(parse_place).collect::<Result<_, _>>()?;

    let mut own: Vec<(String, Kind)> = Vec::new();
    let remembered: Result<Vec<_>, String> =
        remembered.iter().map(|section| parse_fact(id, section, &mut own)).collect();
    let built_in = facts::built_in();
    let lookup = |name: &str| {
        if let Some((_, kind)) = own.iter().find(|fact| fact.0 == name) {
            return Some((format!("{id}/{name}"), kind.clone()));
        }
        built_in.iter().find(|fact| fact.0 == name).map(|fact| (name.to_string(), fact.1.clone()))
    };

    let mut alert = Alert {
        id: id.into(),
        title: id.into(),
        about: String::new(),
        on: true,
        show: Vec::new(),
        rules: Vec::new(),
        remembered: remembered?,
        places,
        folders: Vec::new(),
        own: false,
        settings: Arc::default(),
    };
    let mut notes = Vec::new();
    for (line, key, value) in head.keys {
        match key {
            "title" => alert.title = value.into(),
            "about" => alert.about = value.into(),
            "note" => notes.push(note(value).map_err(|e| format!(":{line}: {e}"))?),
            "enabled" => alert.on = yes_no(value).ok_or(format!(":{line}: expected yes or no"))?,
            "show" => {
                for name in list(value) {
                    let found =
                        lookup(&name).ok_or(format!(":{line}: there is no fact called \"{name}\""))?;
                    alert.show.push((name, found.0));
                }
            }
            _ => return Err(format!(":{line}: \"{key}\" does not belong here, before the first [rule]")),
        }
    }
    let names: Vec<&str> = rules.iter().map(|section| section.name).collect();
    for section in &rules {
        let mut rule = parse_rule(section, &names, &lookup)?;
        rule.notes.extend(notes.iter().cloned()); // the first one for a setting counts
        alert.rules.push(rule);
    }
    if alert.rules.is_empty() {
        return Err(": there is no [rule] in it".into());
    }
    alert.settings = Arc::new(changes::settings(&alert.rules));
    Ok(alert)
}

fn parse_fact(id: &str, section: &Section, own: &mut Vec<(String, Kind)>) -> Result<Remembered, String> {
    let name = check_name(section, section.name.trim_start_matches("fact ").trim())?;
    let mut words: Vec<String> = Vec::new();
    let mut triggers = Vec::new();
    for (line, word, trigger) in &section.keys {
        if !is_name(word) {
            return Err(format!(":{line}: a value can only have a-z, 0-9 and _"));
        }
        if !words.iter().any(|known| known == word) {
            words.push(word.to_string());
        }
        triggers.push((word.to_string(), Trigger::parse(trigger).map_err(|e| format!(":{line}: {e}"))?));
    }
    if words.is_empty() {
        return Err(format!(":{}: the fact has no values", section.line));
    }
    let only_yes_no = words.iter().all(|word| yes_no(word).is_some());
    let value = |word: String| if only_yes_no { Value::YesNo(word == "yes") } else { Value::Text(word) };
    let values = triggers.into_iter().map(|(word, trigger)| (value(word), trigger)).collect();
    own.push((name.into(), if only_yes_no { Kind::YesNo } else { Kind::Words(words) }));
    Ok(Remembered { fact: format!("{id}/{name}"), values })
}

fn parse_place(section: &Section) -> Result<Place, String> {
    let name = check_name(section, section.name.trim_start_matches("place ").trim())?;
    let mut matches = Vec::new();
    for (line, key, value) in &section.keys {
        if *key != "match" {
            return Err(format!(":{line}: a [place] can only have \"match\""));
        }
        let parts: Vec<Part> = value
            .split('>')
            .map(|part| {
                let part = part.trim();
                let whole = part.starts_with('=');
                Part { text: part.trim_start_matches('=').trim().to_lowercase(), whole }
            })
            .collect();
        if parts.iter().any(|part| part.text.is_empty()) {
            return Err(format!(":{line}: expected names with \">\" between them, such as Nyx > Levski"));
        }
        matches.push(parts);
    }
    if matches.is_empty() {
        return Err(format!(":{}: the place has no \"match\"", section.line));
    }
    Ok(Place { name: name.into(), matches })
}

fn parse_rule(section: &Section, names: &[&str], lookup: Lookup) -> Result<Rule, String> {
    let name = check_name(section, section.name)?;
    let mut rule = Rule {
        name: name.into(),
        title: changes::capital(&name.replace('_', " ")),
        about: String::new(),
        notes: Vec::new(),
        when: None,
        on: Vec::new(),
        follows: Vec::new(),
        within: None,
        cancel: Vec::new(),
        anew: Vec::new(),
        say: None,
        sounds: vec![name.into()],
        again: Vec::new(),
        fed_up: Vec::new(),
        answers: None,
        patience: 3,
        after: 0.5,
        repeat: Vec::new(),
        ends: 1.0,
        priority: Priority::Normal,
        silent: false,
        behavior: 1,
    };
    for &(line, key, value) in &section.keys {
        set(&mut rule, key, value, names, lookup).map_err(|e| format!(":{line}: {e}"))?;
    }
    let line = section.line;
    if rule.when.is_none() && rule.on.is_empty() {
        return Err(format!(":{line}: [{name}] needs \"when\" or \"on\""));
    }
    if !rule.on.is_empty() && !rule.follows.is_empty() {
        return Err(format!(":{line}: [{name}] cannot have \"on\" and \"follows\""));
    }
    for (key, there) in [("cancel", !rule.cancel.is_empty()), ("within", rule.within.is_some())] {
        if there && rule.follows.is_empty() {
            return Err(format!(":{line}: [{name}] can only have \"{key}\" together with \"follows\""));
        }
    }
    Ok(rule)
}

/// Gives a rule one of its keys.
pub fn set(rule: &mut Rule, key: &str, value: &str, names: &[&str], lookup: Lookup) -> Result<(), String> {
    match key {
        "title" => rule.title = value.into(),
        "about" => rule.about = value.into(),
        "note" => rule.notes.push(note(value)?),
        "when" => rule.when = Some(Condition::parse(value, lookup)?),
        "on" => rule.on.push(Trigger::parse(value)?),
        "cancel" => rule.cancel.push(Trigger::parse(value)?),
        "within" => rule.within = Some(seconds(value)?),
        "follows" | "anew" => {
            let rules = if key == "anew" { &mut rule.anew } else { &mut rule.follows };
            for name in list(value) {
                let found = names.iter().position(|known| *known == name && *known != rule.name);
                rules.push(found.ok_or(format!("there is no other rule [{name}]"))?);
            }
        }
        "answers" => {
            let found = names.iter().position(|known| *known == value && *known != rule.name);
            rule.answers = Some(found.ok_or(format!("there is no other rule [{value}]"))?);
        }
        "say" => rule.say = Some(check_text(value, lookup)?),
        "sounds" => rule.sounds = list(value),
        "again" => rule.again = list(value),
        "fed_up" => rule.fed_up = list(value),
        "silent" => rule.silent = yes_no(value).ok_or("expected yes or no")?,
        "patience" => rule.patience = value.parse().map_err(|_| "expected a whole number")?,
        "behavior" => rule.behavior = value.parse().map_err(|_| "expected a whole number")?,
        "after" => rule.after = seconds(value)?,
        "repeat" => rule.repeat = list(value).iter().map(|value| seconds(value)).collect::<Result<_, _>>()?,
        "ends" => rule.ends = seconds(value)?,
        "priority" => {
            rule.priority = match value {
                "low" => Priority::Low,
                "normal" => Priority::Normal,
                "high" => Priority::High,
                _ => return Err("the priority can be low, normal or high".into()),
            }
        }
        _ => return Err(format!("\"{key}\" is not something a rule can have")),
    }
    Ok(())
}

/// Replaces each {name} by the full name of the fact. {1} stands for the first *.
fn check_text(text: &str, lookup: Lookup) -> Result<String, String> {
    let mut parts = text.split('{');
    let mut checked = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (name, after) = part.split_once('}').ok_or("a \"{\" is not closed")?;
        let full = match name.parse::<usize>() {
            Ok(_) => name.to_string(),
            Err(_) => lookup(name).ok_or(format!("there is no fact called \"{name}\""))?.0,
        };
        checked += &format!("{{{full}}}{after}");
    }
    Ok(checked)
}

/// The text to speak, with everything filled in.
pub fn fill_in(text: &str, facts: &Facts, found: &[String]) -> String {
    let mut parts = text.split('{');
    let mut filled = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (name, after) = part.split_once('}').unwrap_or((part, ""));
        filled += &match name.parse::<usize>() {
            Ok(number) => found.get(number.wrapping_sub(1)).cloned().unwrap_or_default(),
            Err(_) => facts.text(name),
        };
        filled += after;
    }
    filled
}

/// "food <: What this limit is for."
fn note(value: &str) -> Result<(String, String), String> {
    let (key, text) =
        value.split_once(':').ok_or("expected a setting and what it is for, such as food <: ...")?;
    Ok((key.trim().into(), text.trim().into()))
}

fn list(value: &str) -> Vec<String> {
    value.split(',').map(|part| part.trim().to_string()).filter(|part| !part.is_empty()).collect()
}

fn seconds(value: &str) -> Result<f64, String> {
    let number = value.trim_end_matches('s').trim().parse().ok();
    let number = number.filter(|seconds: &f64| (0.0..=86_400.0).contains(seconds));
    number.ok_or(format!("expected seconds, such as 0.5, instead of \"{value}\""))
}

fn yes_no(value: &str) -> Option<bool> {
    match value {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

fn is_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn check_name<'a>(section: &Section, name: &'a str) -> Result<&'a str, String> {
    let problem = format!(":{}: a name can only have a-z, 0-9 and _", section.line);
    is_name(name).then_some(name).ok_or(problem)
}

/// For tests: an alert that is not in a file.
#[cfg(test)]
pub fn from_text(id: &str, text: &str) -> Alert {
    parse(id, text).unwrap_or_else(|problem| panic!("{id}{problem}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        let found = |pattern: &str, text: &str| {
            let is_log = pattern.starts_with("log");
            let moment = if is_log { Moment::Log(text.into()) } else { Moment::Notice(text.into()) };
            Trigger::parse(pattern).ok().unwrap().matches(&moment)
        };
        let some = |parts: &[&str]| Some(parts.iter().map(|part| part.to_string()).collect::<Vec<_>>());
        assert_eq!(found("notice Awarded * aUEC", "Awarded 1,500 aUEC for it"), some(&["1,500"]));
        assert_eq!(found("notice Awarded * aUEC", "Not Awarded 5 aUEC"), None);
        assert_eq!(found("notice Contract Complete: *", "Contract Complete: A: B"), some(&["A: B"]));
        assert_eq!(found("log <Quit>", "<2026> <Quit> now"), some(&[]));
        assert_eq!(found("log <A>*[*]*", "x <A> b[c] d"), some(&["b", "c", "d"]));
        assert_eq!(found("log <A>*[*]", "x <A> b[c"), None);
        assert_eq!(found("log *abc", "x abc"), some(&["x"]));
        assert_eq!(found("notice Über", "Über"), some(&[]));
        for bad in ["", "log", "log **", "log ab", "event", "event nap", "line abc"] {
            assert!(Trigger::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_a_file() {
        let alert = from_text(
            "test",
            "\u{feff}title = A Test\r\n# a comment\nenabled = no\nshow = oxygen, door\n\n\
             [fact door]\nopen = log door opened\nshut = log door closed\n\
             [first]\nwhen = door is open and oxygen < 5\nsay = {oxygen} {door} {1}\nrepeat = 1, 2s\n\
             [last]\nfollows = first\nwhen = door is shut\npriority = high\n",
        );
        assert_eq!((alert.title.as_str(), alert.on), ("A Test", false));
        assert_eq!(alert.show[1], ("door".into(), "test/door".into()));
        assert_eq!(alert.rules[0].repeat, [1.0, 2.0]);
        assert_eq!(alert.rules[1].follows, [0]);
        let mut facts = Facts::default();
        let say = alert.rules[0].say.clone().unwrap();
        remember(&[alert], &Moment::Log("the door opened".into()), &mut facts);
        assert_eq!(fill_in(&say, &facts, &["x".into()]), "unknown open x");
        assert_eq!(fill_in("{2}.", &facts, &["x".into()]), ".");
    }

    #[test]
    fn explains_mistakes() {
        for (text, problem) in [
            ("", ": there is no [rule]"),
            ("when = oxygen < 5", ":1: \"when\" does not belong here"),
            ("[a]\n", ":1: [a] needs"),
            ("[a]\nwhen = oxygen < 5\n[a]", ":3: [a] is there twice"),
            ("[a b]\nwhen = oxygen < 5", ":1: a name"),
            ("[a\n", ":1: a \"]\""),
            ("[a]\n\nwhen = oxigen < 5", ":3: there is no fact"),
            ("[a]\nwhen = helmet is on\nsay = {x}", ":3: there is no fact"),
            ("[a]\nwhen = helmet is on\nsay = {x", ":3: a \"{\""),
            ("[a]\nwhen = helmet is on\ncolour = red", ":3: \"colour\" is not"),
            ("[a]\nwhen = oxygen < 5\nnote = oxygen", ":3: expected a setting"),
            ("[a]\nwhen = helmet is on\nafter = soon", ":3: expected seconds"),
            ("[a]\nwhen = helmet is on\nfollows = a", ":3: there is no other rule"),
            ("[a]\nwhen = helmet is on\nanew = b", ":3: there is no other rule"),
            ("[a]\nwhen = helmet is on\ncancel = event dead", ":1: [a] can only have"),
            ("[a]\nwhen = helmet is on\nwithin = 5", ":1: [a] can only have"),
            ("[a]\non = event downed\nhello", ":3: expected \"name = value\""),
            ("[fact x]\n[a]\nwhen = x", ":1: the fact has no values"),
        ] {
            let found = parse("test", text).err().unwrap_or_default();
            assert!(found.starts_with(problem), "{text:?}: {found}");
        }
    }

    #[test]
    fn the_players_own_folder_wins() {
        let root = std::env::temp_dir().join(format!("star-parable-alerts-{}", std::process::id()));
        let roots = [root.join("alerts"), root.join("my-alerts")];
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("alerts/fuel/alert.ini", "title = Ours\n[low]\nwhen = fuel < 20");
        write("alerts/bad/alert.ini", "[low]\nwhen = fool < 20");
        write("my-alerts/Fuel/boom.wav", "");
        write("my-alerts/README.txt", "");
        let before = files(&roots);
        let (alerts, problems) = load(&roots);
        assert_eq!((alerts.len(), alerts[0].title.as_str(), alerts[0].folders.len()), (1, "Ours", 2));
        assert!(problems.len() == 1 && problems[0].contains("alert.ini:2: there is no fact"), "{problems:?}");
        write("my-alerts/Fuel/alert.ini", "title = Mine\n[low]\nwhen = fuel < 5");
        write("my-alerts/empty/x.wav", "");
        assert!(before != files(&roots));
        let (alerts, problems) = load(&roots);
        assert_eq!((alerts.len(), alerts[0].title.as_str()), (1, "Mine"));
        assert!(problems.len() == 2 && problems[1].contains("no alert.ini"), "{problems:?}");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
