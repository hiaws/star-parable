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
    rising: HashMap<String, bool>, // which way a number last went
}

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
    let words = ["on", "off"].map(String::from).to_vec();
    all.push(("helmet", Kind::Words(words), "Your helmet. Comes from `Game.log`, not from telemetry"));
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
