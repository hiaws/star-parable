//! A report for finding out what went wrong: everything the alerts knew at each step, in a text file
//! that the player can read, and attach to an issue. The program sends it nowhere.
//!
//! `--replay` plays it back through the alerts we have now, and says what is different. So we can see
//! a conflict here that happened to somebody else, and whether it is gone after a change.
//!
//! Each line starts with what it is:
//!
//!   # text                         for people: the console, and why rules spoke or not
//!   alert ID, then | text          an alert.ini
//!   @ 12.250                       a step, that many seconds after the start. What follows belongs to it
//!   on ID, off ID                  an alert
//!   change ID/RULE KEY = VALUE     what the player set differently: see changes.rs
//!   blocked ID/RULE, unblocked ... a rule
//!   memory NUMBERS ID/RULE         what the engine remembered at the start: see engine.rs
//!   fact NAME = VALUE              what changed: a number, yes, no, "text" or unknown
//!   event, log or notice           what happened, as in an alert.ini. Never the line of Game.log itself:
//!                                  it may name other players, so * stays unknown
//!   speaking SECONDS PRIORITY WHO  something could be heard that no alert below has said
//!   said SECONDS MOOD ID/RULE      what an alert said, and how long it took
//!   restart                        a new connection to the game

use crate::alerts::{self, Alert, Moment, Priority};
use crate::changes::{self, Setting};
use crate::engine::{Engine, Name, Speaking};
use crate::facts::{Facts, Value};
use crate::{journal, telemetry};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;

const TITLE: &str = ": a report from ";
const FULL: usize = 20_000_000; // bytes. GitHub takes files of up to 25 MB
const USUAL: f64 = 4.0; // seconds of a line that nobody has heard yet
const PRIORITIES: [(&str, Priority); 3] =
    [("low", Priority::Low), ("normal", Priority::Normal), ("high", Priority::High)];

const ABOUT: &str = "\
This file is for finding out why The Star Parable said something wrong, or nothing at all. It is all text, so
read through it before you give it to somebody. It has what the game told about you and your ship, such as your
health and location, your alerts, and what the narrator said. It does not have your balance, or lines of Game.log.";

pub struct Report {
    file: Box<dyn Write>,
    size: usize,
    start: Option<f64>, // the first step
    names: Vec<String>, // of the facts
    facts: HashMap<String, Value>,
    on: HashMap<String, bool>,
    changed: HashMap<String, String>, // settings of rules
    blocked: HashSet<Name>,
    private: Vec<(String, &'static str)>, // what to write instead of what
    tried: bool,                          // a sound that the player tries out can be heard
}

impl Report {
    /// `date` is for people.
    pub fn new(file: Box<dyn Write>, name: &str, date: &str) -> Report {
        let mut report = Report {
            file,
            size: 0,
            start: None,
            names: Vec::new(),
            facts: HashMap::new(),
            on: HashMap::new(),
            changed: HashMap::new(),
            blocked: HashSet::new(),
            private: Vec::new(),
            tried: false,
        };
        report.line(&format!("{name}{TITLE}{date}"));
        report.comment(ABOUT);
        report
    }

    /// Never writes this down, but something else.
    pub fn hide(&mut self, text: &str, instead: &'static str) {
        if !text.is_empty() && !self.private.iter().any(|(known, _)| known == text) {
            self.private.push((text.into(), instead));
        }
    }

    /// Whether it is as large as it may get, or cannot be written.
    pub fn is_full(&self) -> bool {
        self.size >= FULL
    }

    fn line(&mut self, line: &str) {
        if !self.is_full() {
            self.size += line.len() + 1;
            if self.file.write_all(format!("{line}\n").as_bytes()).is_err() {
                self.size = FULL;
            }
        }
    }

    fn clean(&self, text: &str) -> String {
        self.private.iter().fold(text.to_string(), |text, (name, instead)| without(&text, name, instead))
    }

    pub fn comment(&mut self, text: &str) {
        let text = self.clean(text);
        text.lines().for_each(|line| self.line(format!("# {line}").trim_end()));
    }

    /// The alert.ini of an alert. Those of players may wait for their own name.
    pub fn alert(&mut self, id: &str, text: &str) {
        let text = self.clean(text);
        self.line(&format!("alert {id}"));
        text.lines().for_each(|line| self.line(format!("| {line}").trim_end()));
    }

    /// What the player changed in the alerts, or back since the last time.
    pub fn changes(&mut self, alerts: &[Alert]) {
        for alert in alerts {
            for Setting { rule, key, value, default, .. } in alert.settings.iter() {
                let name = format!("{}/{rule} {key}", alert.id);
                if self.changed.get(&name).unwrap_or(default) != value {
                    self.line(&format!("change {name} = {value}"));
                    self.changed.insert(name, value.clone());
                }
            }
        }
    }

    /// The engine starts over.
    pub fn restart(&mut self) {
        if self.start.is_some() {
            self.line("restart");
        }
    }

    /// Everything that the engine is about to see. `speaking` comes with how long it still takes.
    pub fn step(
        &mut self,
        now: f64,
        alerts: &[Alert],
        facts: &Facts,
        moments: &[Moment],
        engine: &Engine,
        speaking: Option<(Speaking, f64)>,
    ) {
        let first = self.start.is_none();
        let start = *self.start.get_or_insert(now);
        if first {
            engine.save(start).iter().for_each(|line| self.line(&format!("memory {line}")));
        }
        self.line(&format!("@ {}", seconds(now - start)));
        for alert in
            alerts.iter().filter(|alert| self.on.get(&alert.id) != Some(&alert.on)).collect::<Vec<_>>()
        {
            self.on.insert(alert.id.clone(), alert.on);
            self.line(&format!("{} {}", if alert.on { "on" } else { "off" }, alert.id));
        }
        if self.blocked != *engine.blocked() {
            let old = std::mem::replace(&mut self.blocked, engine.blocked().clone());
            for (id, rule) in engine.blocked().difference(&old) {
                self.line(&format!("blocked {id}/{rule}"));
            }
            for (id, rule) in old.difference(engine.blocked()) {
                self.line(&format!("unblocked {id}/{rule}"));
            }
        }
        if self.names.is_empty() {
            self.names = journal::names(alerts);
        }
        let names = std::mem::take(&mut self.names);
        for name in &names {
            let new = facts.get(name);
            if self.facts.get(name) == new {
                continue;
            }
            let way = match facts.rising(name) {
                Some(true) if first => " rising",
                Some(false) if first => " falling",
                _ => "",
            };
            self.line(&format!("fact {name} = {}{way}", new.map_or("unknown".into(), |new| self.value(new))));
            match new {
                Some(new) => self.facts.insert(name.clone(), new.clone()),
                None => self.facts.remove(name),
            };
        }
        self.names = names;
        moments
            .iter()
            .flat_map(|moment| describe(alerts, moment))
            .for_each(|line| self.line(&self.clean(&line)));
        let tried = matches!(speaking, Some((Speaking { rule: None, .. }, _)));
        if let Some((Speaking { rule, priority }, left)) = speaking.filter(|_| first || tried && !self.tried)
        {
            let who =
                rule.map_or("-".into(), |(a, r)| format!("{}/{}", alerts[a].id, alerts[a].rules[r].name));
            let priority =
                PRIORITIES.iter().find(|(_, known)| *known == priority).map_or("", |(name, _)| name);
            self.line(&format!("speaking {} {priority} {who}", seconds(left)));
        }
        self.tried = tried;
        self.flush();
    }

    /// Right away, because the program may end at any moment.
    fn flush(&mut self) {
        if self.file.flush().is_err() {
            self.size = FULL;
        }
    }

    /// What an alert says at this step, and how long that takes. 0 if there is nothing to hear.
    pub fn said(&mut self, name: &str, again: bool, fed_up: bool, length: f64) {
        self.line(&format!("said {} {} {name}", seconds(length), mood(again, fed_up)));
        self.flush();
    }

    fn value(&self, value: &Value) -> String {
        match value {
            Value::YesNo(yes) => if *yes { "yes" } else { "no" }.into(),
            // Most come from the game in half the precision, and are much shorter that way.
            Value::Number(number) if f64::from(*number as f32) == *number => format!("{}", *number as f32),
            Value::Number(number) => format!("{number}"),
            Value::Text(text) => format!("\"{}\"", self.clean(text).replace(&['\r', '\n'][..], " ")),
        }
    }
}

fn seconds(seconds: f64) -> String {
    format!("{seconds:.3}")
}

fn mood(again: bool, fed_up: bool) -> &'static str {
    match (fed_up, again) {
        (true, _) => "fed_up",
        (_, true) => "again",
        _ => "first",
    }
}

/// The text with something else in place of each `name`, unless that is only a part of a word.
fn without(text: &str, name: &str, instead: &str) -> String {
    let mut parts = String::new();
    let mut from = 0;
    for (at, _) in text.match_indices(name) {
        let is_part = |c: Option<char>| c.map_or(false, char::is_alphanumeric);
        let end = at + name.len();
        if !is_part(text[..at].chars().next_back()) && !is_part(text[end..].chars().next()) {
            parts += &text[from..at];
            parts += instead;
            from = end;
        }
    }
    parts + &text[from..]
}

/// What happened, as far as any alert cares.
fn describe(alerts: &[Alert], moment: &Moment) -> Vec<String> {
    if let Moment::Event(event) = moment {
        let known = telemetry::EVENTS.iter().find(|(number, _)| number == event);
        return known.map(|(_, name)| format!("event {name}")).into_iter().collect();
    }
    let mut lines: Vec<String> = Vec::new();
    for trigger in alerts::triggers(alerts).filter(|trigger| trigger.matches(moment).is_some()) {
        let line = trigger.text();
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

/// What was said, and when.
#[derive(Debug, PartialEq)]
pub struct Said {
    pub at: f64,
    pub name: String, // such as fuel/very_low, and (again) or (fed up)
}

fn told(at: f64, name: &str, mood: &str) -> Said {
    let mood = match mood {
        "fed_up" => " (fed up)",
        "again" => " (again)",
        _ => "",
    };
    Said { at, name: format!("{name}{mood}") }
}

/// Every alert in a report, as it was then.
pub fn alerts_in(text: &str) -> Result<Vec<Alert>, String> {
    let mut texts: Vec<(&str, String)> = Vec::new();
    for line in text.lines() {
        if let Some(id) = line.strip_prefix("alert ") {
            texts.push((id, String::new()));
        } else if let (Some(line), Some((_, text))) = (line.strip_prefix('|'), texts.last_mut()) {
            *text += line.strip_prefix(' ').unwrap_or(line);
            text.push('\n');
        }
    }
    texts.iter().map(|(id, text)| alerts::parse(id, text).map_err(|e| format!("The alert {id}{e}"))).collect()
}

/// What was said while it was recorded.
pub fn then(text: &str) -> Result<Vec<Said>, String> {
    let mut at = 0.0;
    let mut said = Vec::new();
    for (number, line) in text.lines().enumerate() {
        match line.split_once(' ') {
            Some(("@", time)) => at = time.parse().unwrap_or(at),
            Some(("said", rest)) => {
                let (_, mood, name) = three(rest).ok_or_else(|| wrong(number))?;
                said.push(told(at, name, mood));
            }
            _ => {}
        }
    }
    Ok(said)
}

/// What these alerts say to the same events. Those that are not in the report stay off.
pub fn now(text: &str, mut alerts: Vec<Alert>) -> Result<Vec<Said>, String> {
    if !text.lines().next().map_or(false, |line| line.contains(TITLE)) {
        return Err("This is not a report of The Star Parable.".into());
    }
    alerts.iter_mut().for_each(|alert| alert.on = false);
    let mut lengths: HashMap<&str, VecDeque<f64>> = HashMap::new();
    for line in text.lines().filter_map(|line| line.strip_prefix("said ")) {
        if let Some((length, _, name)) = three(line) {
            lengths.entry(name).or_default().push_back(length);
        }
    }
    let mut replay = Replay {
        alerts,
        lengths,
        engine: Engine::default(),
        facts: Facts::default(),
        moments: Vec::new(),
        at: None,
        speaking: None,
        said: Vec::new(),
    };
    let last = text.lines().count().saturating_sub(1);
    for (number, line) in text.lines().enumerate().skip(1) {
        if replay.line(line).is_none() {
            // If the PC crashed in the middle of a line, all before it still counts.
            if number == last && !text.ends_with('\n') {
                break;
            }
            return Err(wrong(number));
        }
    }
    replay.step();
    Ok(replay.said)
}

fn wrong(number: usize) -> String {
    format!("Line {} is not what a report has.", number + 1)
}

/// "3.500 high fuel/low": seconds, a word, and a name that may have spaces in it.
fn three(text: &str) -> Option<(f64, &str, &str)> {
    let (number, rest) = text.split_once(' ')?;
    let (word, name) = rest.split_once(' ')?;
    Some((number.parse().ok()?, word, name))
}

struct Replay<'a> {
    alerts: Vec<Alert>,
    lengths: HashMap<&'a str, VecDeque<f64>>, // of what each rule said, in this order
    engine: Engine,
    facts: Facts,
    moments: Vec<Moment>,
    at: Option<f64>, // a step that has not been done yet
    speaking: Option<(f64, Speaking)>,
    said: Vec<Said>,
}

impl Replay<'_> {
    /// None if the line makes no sense.
    fn line(&mut self, line: &str) -> Option<()> {
        let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
        match what {
            "" | "#" | "alert" | "|" | "said" => {}
            "@" => {
                self.step();
                self.at = Some(rest.parse().ok()?);
            }
            "restart" => {
                self.step();
                self.engine.restart();
            }
            "memory" => self.engine.recall(rest)?,
            "on" | "off" => {
                self.alerts.iter_mut().filter(|alert| alert.id == rest).for_each(|a| a.on = what == "on");
            }
            "change" => {
                self.step(); // it was made after that one
                let (name, value) = rest.rsplit_once(" = ")?;
                let (id, name) = name.split_once('/')?;
                let (name, key) = name.split_once(' ')?;
                let alert = self.alerts.iter_mut().find(|alert| alert.id == id);
                if let Some(rule) = alert.and_then(|a| a.rules.iter_mut().find(|rule| rule.name == name)) {
                    let _ = changes::put(rule, key, value); // the alerts here may not have it
                }
            }
            "blocked" | "unblocked" => {
                let (id, rule) = rest.split_once('/')?;
                let name = (id.to_string(), rule.to_string());
                if what == "unblocked" {
                    self.engine.unblock_one(&name);
                } else {
                    self.engine.block(&name);
                    let blocked = self.find(rest);
                    self.speaking = self.speaking.filter(|(_, speaking)| speaking.rule != blocked);
                }
            }
            "fact" => {
                let (name, value) = rest.split_once(" = ")?;
                self.fact(name, value)?;
            }
            "event" | "log" | "notice" => self.moments.push(alerts::example(line)?),
            "speaking" => {
                let (left, priority, name) = three(rest)?;
                let (_, priority) = PRIORITIES.iter().find(|(known, _)| *known == priority)?;
                let speaking = Speaking { rule: self.find(name), priority: *priority };
                self.speaking = Some((self.at? + left, speaking));
            }
            _ => return None,
        }
        Some(())
    }

    fn find(&self, name: &str) -> Option<(usize, usize)> {
        let (id, rule) = name.split_once('/')?;
        let alert = self.alerts.iter().position(|alert| alert.id == id)?;
        Some((alert, self.alerts[alert].rules.iter().position(|known| known.name == rule)?))
    }

    fn fact(&mut self, name: &str, value: &str) -> Option<()> {
        let value = match value {
            "unknown" => None,
            "yes" => Some(Value::YesNo(true)),
            "no" => Some(Value::YesNo(false)),
            text if text.starts_with('"') => {
                Some(Value::Text(text.strip_prefix('"')?.strip_suffix('"')?.to_string()))
            }
            number => {
                let (number, way) = number.split_once(' ').unwrap_or((number, ""));
                let number: f64 = number.parse().ok()?;
                match way {
                    "rising" => self.facts.set(name, Some(Value::Number(number - 1.0))),
                    "falling" => self.facts.set(name, Some(Value::Number(number + 1.0))),
                    _ => {}
                }
                Some(Value::Number(number))
            }
        };
        self.facts.set(name, value);
        Some(())
    }

    /// Lets the alerts speak, now that all that belongs to the step is known.
    fn step(&mut self) {
        let now = match self.at.take() {
            Some(now) => now,
            None => return,
        };
        let moments = std::mem::take(&mut self.moments);
        // Again, because an alert may have learned to remember something else since.
        moments.iter().for_each(|moment| alerts::remember(&self.alerts, moment, &mut self.facts));
        self.speaking = self.speaking.filter(|(ends, _)| now < ends - 1e-6);
        let speaking = self.speaking.map(|(_, speaking)| speaking);
        if let Some(call) = self.engine.tick(&self.alerts, &self.facts, &moments, now, speaking) {
            let alert = &self.alerts[call.alert];
            let rule = &alert.rules[call.rule];
            let name = format!("{}/{}", alert.id, rule.name);
            let length = match self.lengths.get_mut(name.as_str()) {
                Some(lengths) if lengths.len() > 1 => lengths.pop_front(),
                Some(lengths) => lengths.front().copied(),
                None => None,
            };
            let length = length.unwrap_or(USUAL);
            if length > 0.0 {
                let speaking = Speaking { rule: Some((call.alert, call.rule)), priority: rule.priority };
                self.speaking = Some((now + length, speaking));
            }
            self.said.push(told(now, &name, mood(call.again, call.fed_up)));
        }
    }
}

/// For people: what was said then, and what these alerts say now. True if it is the same.
pub fn compare(text: &str, ours: Vec<Alert>) -> Result<(String, bool), String> {
    let theirs = alerts_in(text)?;
    let then = then(text)?;
    let same = names(&now(text, alerts_in(text)?)?) == names(&then);
    let mut alerts = ours;
    for alert in theirs {
        if !alerts.iter().any(|known| known.id == alert.id) {
            alerts.push(alert); // one that only this player has
        }
    }
    alerts.sort_by(|a, b| a.id.cmp(&b.id)); // the first one wins, as in alerts.rs
    let now = now(text, alerts)?;
    let list = |said: &[Said]| {
        let lines = said.iter().map(|said| {
            let whole = said.at as u64;
            format!("  {:3}:{:02}  {}\n", whole / 60, whole % 60, said.name)
        });
        let lines: String = lines.collect();
        if lines.is_empty() {
            "  nothing\n".into()
        } else {
            lines
        }
    };
    let note = match same {
        true => "The alerts in the report say the same again, so it shows what happened.",
        false => "Even the alerts in the report say something else now, so the program has changed since, or the report misses something.",
    };
    let equal = names(&now) == names(&then);
    let result = if equal { "The alerts here say the same." } else { "The alerts here say something else." };
    let (then, now) = (list(&then), list(&now));
    Ok((format!("Said then:\n{then}\nSaid by the alerts here:\n{now}\n{note}\n{result}\n"), equal))
}

pub fn names(said: &[Said]) -> Vec<&str> {
    said.iter().map(|said| said.name.as_str()).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::alerts::from_text;
    use crate::changes::Changes;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A file in memory.
    #[derive(Clone, Default)]
    pub struct Paper(Rc<RefCell<Vec<u8>>>);

    impl Paper {
        pub fn text(&self) -> String {
            String::from_utf8(self.0.borrow().clone()).unwrap()
        }
    }

    impl Write for Paper {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().write(data)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    const RULES: &str = "[fact last]\nkilled = log killed by *\n\
         [hurt]\nwhen = health < 50 and health is falling\nsay = Ouch.\nafter = 2\nrepeat = 10\n\
         [seen]\non = notice * joined\nsay = {1} is here.\n\
     [me]\non = log Bob was *\nsay = Poor Bob.\n";

    #[test]
    fn has_nothing_private_in_it() {
        let paper = Paper::default();
        let mut report = Report::new(Box::new(paper.clone()), "The Star Parable 9", "today");
        report.hide("Bob", "PLAYER");
        report.hide("C:\\Users\\bobby", "HOME");
        let alerts = vec![from_text("test", RULES)];
        report.alert("test", RULES);
        let mut facts = Facts::default();
        facts.set("money", Some(Value::Number(123_456.0)));
        facts.set("location", Some(Value::Text("Stanton > Bob's Hangar > Bobsled".into())));
        report.comment("Skipped: C:\\Users\\bobby\\a.wav, says Bob");
        let moments = [Moment::Log("Bob was killed by Eve".into()), Moment::Notice("Mallory joined".into())];
        report.step(5.0, &alerts, &facts, &moments, &Engine::default(), None);
        let text = paper.text();
        for private in ["123456", "money", "Bob ", "Bob'", "Bob.", "bobby", "Eve", "Mallory"] {
            assert!(!text.contains(private), "{private}: {text}");
        }
        for there in
            ["\"Stanton > PLAYER's Hangar > Bobsled\"", "log killed by *", "notice * joined", "HOME\\a.wav"]
        {
            assert!(text.contains(there), "{there}: {text}");
        }
    }

    /// Hurt already when it begins, and shut up by the player later.
    fn hurt() -> String {
        let paper = Paper::default();
        let mut report = Report::new(Box::new(paper.clone()), "The Star Parable 9", "today");
        report.alert("test", RULES);
        let alerts = vec![from_text("test", RULES)];
        let (mut engine, mut facts) = (Engine::default(), Facts::default());
        facts.set("health", Some(Value::Number(60.0)));
        facts.set("health", Some(Value::Number(20.1)));
        for step in 0..200 {
            let now = 1000.0 + f64::from(step) * 0.25;
            if step == 150 {
                engine.block(&("test".into(), "hurt".into()));
            }
            if step >= 4 {
                report.step(now, &alerts, &facts, &[], &engine, None);
            }
            if let Some(call) = engine.tick(&alerts, &facts, &[], now, None) {
                report.said("test/hurt", call.again, call.fed_up, 0.0);
            }
        }
        paper.text()
    }

    #[test]
    fn goes_on_from_where_it_was() {
        let text = hurt();
        let said = then(&text).unwrap();
        assert_eq!(
            names(&said),
            ["test/hurt", "test/hurt (again)", "test/hurt (again)", "test/hurt (again)"]
        );
        assert_eq!(said[0].at, 1.0); // a second of the two was over before
        assert_eq!(now(&text, alerts_in(&text).unwrap()).unwrap(), said);
    }

    #[test]
    fn shows_what_a_change_does() {
        let text = hurt();
        let (shown, same) = compare(&text, Vec::new()).unwrap();
        assert!(
            same && shown.contains("  0:01  test/hurt\n") && shown.contains("say the same again"),
            "{shown}"
        );
        let better = from_text("test", &RULES.replace("health < 50", "health < 10"));
        let (shown, same) = compare(&text, vec![better]).unwrap();
        assert!(!same && shown.contains("Said by the alerts here:\n  nothing\n"), "{shown}");
    }

    #[test]
    fn plays_back_what_the_player_changed() {
        let text = hurt();
        let change = |value: &str| format!("change test/hurt health < = {value}\n@ ");
        let early = text.replacen("@ ", &change("10"), 1);
        assert_eq!(now(&early, alerts_in(&early).unwrap()).unwrap(), Vec::new());
        // After the first time, but before the second one.
        let late = text.replace("@ 5.000", &(change("10") + "5.000"));
        assert_eq!(names(&now(&late, alerts_in(&late).unwrap()).unwrap()), ["test/hurt"]);
        let paper = Paper::default();
        let mut report = Report::new(Box::new(paper.clone()), "The Star Parable 9", "today");
        let mut alerts = vec![from_text("test", RULES)];
        let mut changes = Changes::default();
        for value in [None, Some("10"), Some("10"), None] {
            changes.set(&alerts[0], "hurt", "health <", value).unwrap();
            changes.apply(&mut alerts);
            report.changes(&alerts);
        }
        let end = "change test/hurt health < = 10\nchange test/hurt health < = 50\n";
        assert!(paper.text().ends_with(end) && paper.text().matches("change ").count() == 2);
    }

    #[test]
    fn a_file_may_be_broken() {
        let text = hurt();
        let cut = &text[..text.rfind("@ ").unwrap() + 1]; // the PC crashed right there
        assert_eq!(now(cut, alerts_in(cut).unwrap()).unwrap(), then(&text).unwrap());
        assert!(now("Hello\n", Vec::new()).is_err());
        assert_eq!(
            now(&text.replace("@ 5.000", "@ soon"), Vec::new()).err().map(|e| e.contains("Line")),
            Some(true)
        );
        let mut report = Report::new(Box::new(Paper::default()), "The Star Parable 9", "today");
        report.size = FULL;
        report.line("more");
        assert_eq!(report.size, FULL);
    }
}
