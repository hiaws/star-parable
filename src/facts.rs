//! What we know about the game right now, such as "oxygen" = 98.

use crate::telemetry;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    YesNo(bool),
    Number(f64),
    Text(String),
}

/// What a fact can be.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    YesNo,
    Number,
    Words(Vec<String>), // one of these
    Text,
}

#[derive(Default)]
pub struct Facts {
    values: HashMap<String, Value>,
    rising: HashMap<String, bool>,              // which way a number last went
    most: HashMap<(String, &'static str), f64>, // countermeasures that each ship had at best
}

/// Countermeasures, and the facts that say how many are missing.
const MISSING: [(&str, &str, &str); 2] = [
    ("decoys", "decoys_missing", "How many fewer than the most this ship had since the program was started"),
    ("noise", "noise_missing", "The same for noise charges"),
];

impl Facts {
    /// None for unknown.
    pub fn set(&mut self, name: &str, value: Option<Value>) {
        let value = value.filter(|value| !matches!(value, Value::Number(number) if !number.is_finite()));
        match (self.values.get(name), &value) {
            (Some(Value::Number(old)), Some(Value::Number(new))) if old != new => {
                self.rising.insert(name.into(), new > old);
            }
            (_, None) => {
                self.rising.remove(name);
            }
            _ => {}
        }
        match value {
            Some(value) => self.values.insert(name.into(), value),
            None => self.values.remove(name),
        };
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }

    /// Which way a number went when it last changed. None if it has not changed yet.
    pub fn rising(&self, name: &str) -> Option<bool> {
        self.rising.get(name).copied()
    }

    /// Works out how many countermeasures are missing. The game does not say how many fit in.
    pub fn count_missing(&mut self) {
        let ship = self.text("vehicle");
        for (name, missing, _) in MISSING {
            let left = match self.get(name) {
                Some(Value::Number(left)) => Some(*left),
                _ => None,
            };
            let value = left.map(|left| {
                let most = self.most.entry((ship.clone(), name)).or_insert(left);
                *most = most.max(left);
                Value::Number(*most - left)
            });
            self.set(missing, value);
        }
    }

    /// For people: "98", "yes", "unknown".
    pub fn text(&self, name: &str) -> String {
        match self.get(name) {
            None => "unknown".into(),
            Some(Value::YesNo(true)) => "yes".into(),
            Some(Value::YesNo(false)) => "no".into(),
            Some(Value::Number(number)) if number.abs() >= 10.0 => format!("{number:.0}"),
            Some(Value::Number(number)) => format!("{}", (number * 10.0).round() / 10.0 + 0.0),
            Some(Value::Text(text)) => text.clone(),
        }
    }
}

/// Facts that every alert can use: name, kind, and what it means.
pub fn built_in() -> Vec<(&'static str, Kind, &'static str)> {
    let mut all = telemetry::facts();
    all.extend(MISSING.map(|(_, name, about)| (name, Kind::Number, about)));
    let words = ["on", "off"].map(String::from).to_vec();
    all.push(("helmet", Kind::Words(words), "Your helmet. Comes from `Game.log`, not from telemetry"));
    let places = crate::contracts::PLACES.map(String::from).to_vec();
    let about = "Whether the contract you accepted last is one of your three favorites: those you took most \
                 often in the last 30 days, and at least 5 times. Comes from `Game.log` and needs the game in English";
    all.push(("contract_favorite", Kind::Words(places), about));
    let ways = crate::visits::WAYS.map(String::from).to_vec();
    let about =
        "How you got into the game: for the first time since the program was started or in 4 hours, again, \
                 or after a crash, which comes from `Game.log`. Unknown while you are not in the game";
    all.push(("entered", Kind::Words(ways), about));
    let about = "The place you just arrived at, as a `[place]` of an alert calls it. Each place comes once a \
                 session, half a minute after you got there, not in a fight, and only after a quantum jump or a jump \
                 tunnel. It stays for a minute. Unknown otherwise";
    all.push(("arrived", Kind::Text, about));
    let about =
        "In a jump tunnel: the system it leads to, as soon as the game knows, such as `nyx`. It stays \
                 for a minute. Comes from telemetry and `Game.log`. Unknown otherwise";
    all.push(("jump_to", Kind::Text, about));
    let about =
        "Whether you are in an armistice zone, or still at a place where you were in one or woke up. That \
                 includes the hangar of a station, which is no armistice zone itself";
    all.push(("safe_place", Kind::YesNo, about));
    all
}

/// The table in docs/facts.md.
pub fn table() -> String {
    let mut table = String::from("| Fact | Values | Meaning |\n|---|---|---|\n");
    for (name, kind, about) in built_in() {
        let values = match kind {
            Kind::YesNo => "yes, no".into(),
            Kind::Number => "number".into(),
            Kind::Words(words) => words.join(", "),
            Kind::Text => "text".into(),
        };
        table += &format!("| `{name}` | {values} | {about} |\n");
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_the_direction() {
        let mut facts = Facts::default();
        let mut set = |value: Option<f64>| {
            facts.set("fuel", value.map(Value::Number));
            facts.rising("fuel")
        };
        assert_eq!(set(Some(5.0)), None);
        assert_eq!(set(Some(5.0)), None);
        assert_eq!(set(Some(6.0)), Some(true));
        assert_eq!(set(Some(6.0)), Some(true));
        assert_eq!(set(Some(4.0)), Some(false));
        assert_eq!(set(Some(f64::NAN)), None);
        assert_eq!(facts.get("fuel"), None);
    }

    #[test]
    fn counts_what_is_missing() {
        let mut facts = Facts::default();
        let mut missing = |ship: &str, noise: Option<f64>| {
            facts.set("vehicle", Some(Value::Text(ship.into())));
            facts.set("noise", noise.map(Value::Number));
            facts.count_missing();
            assert_eq!(facts.get("decoys_missing"), None);
            facts.get("noise_missing").cloned()
        };
        let number = |number| Some(Value::Number(number));
        assert_eq!(missing("Redeemer", Some(0.0)), number(0.0)); // nothing better is known yet
        assert_eq!(missing("Redeemer", Some(10.0)), number(0.0));
        assert_eq!(missing("Redeemer", Some(9.0)), number(1.0));
        assert_eq!(missing("Arrow", Some(5.0)), number(0.0)); // another ship holds fewer
        assert_eq!(missing("Arrow", None), None);
        assert_eq!(missing("Redeemer", Some(8.0)), number(2.0));
        assert_eq!(missing("Redeemer", Some(10.0)), number(0.0));
    }

    #[test]
    fn reads_well() {
        let mut facts = Facts::default();
        for (value, text) in [(98.6, "99"), (7.25, "7.3"), (3.0, "3"), (-0.04, "0")] {
            facts.set("x", Some(Value::Number(value)));
            assert_eq!(facts.text("x"), text);
        }
        facts.set("x", Some(Value::YesNo(false)));
        assert_eq!((facts.text("x"), facts.text("y")), ("no".into(), "unknown".into()));
    }

    #[test]
    fn the_documentation_is_up_to_date() {
        let page = std::fs::read_to_string("docs/facts.md").unwrap().replace("\r\n", "\n");
        assert!(page.contains(&table()), "update the table in docs/facts.md from: StarParable.exe --facts");
    }
}
