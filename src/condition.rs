//! Conditions in alert files, such as: helmet is on and oxygen < 90

use crate::facts::{Facts, Kind, Value};

#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
    Is(String, Value),
    Compare(String, Comparison, f64),
    Contains(String, String),
    Unknown(String),
    Rising(String, bool), // false: falling
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comparison {
    Less,
    LessOrEqual,
    More,
    MoreOrEqual,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Quoted(String),
    Sign(&'static str),
}

/// Finds a fact by the name in the file: its full name and kind.
pub type Lookup<'a> = &'a dyn Fn(&str) -> Option<(String, Kind)>;

impl Condition {
    pub fn parse(text: &str, lookup: Lookup) -> Result<Condition, String> {
        let mut parser = Parser { tokens: tokens(text)?, at: 0, depth: 0, lookup };
        let condition = parser.any()?;
        match parser.next() {
            None => Ok(condition),
            Some(token) => Err(format!("expected \"and\" or \"or\" before {}", show(&token))),
        }
    }

    /// Every number that a fact is compared with, by a name such as "fuel <". If a condition has the
    /// same comparison again, that one is "fuel < #2".
    pub fn limits(&mut self) -> Vec<(String, &mut f64)> {
        let mut found = Vec::new();
        self.collect(&mut found);
        let names: Vec<String> = found.iter().map(|(name, _)| name.clone()).collect();
        for (number, (name, _)) in found.iter_mut().enumerate() {
            let before = names[..number].iter().filter(|known| *known == name).count();
            if before > 0 {
                *name += &format!(" #{}", before + 1);
            }
        }
        found
    }

    fn collect<'a>(&'a mut self, found: &mut Vec<(String, &'a mut f64)>) {
        match self {
            Condition::All(parts) | Condition::Any(parts) => {
                parts.iter_mut().for_each(|part| part.collect(found));
            }
            Condition::Not(part) => part.collect(found),
            Condition::Compare(name, comparison, limit) => {
                let sign = match comparison {
                    Comparison::Less => "<",
                    Comparison::LessOrEqual => "<=",
                    Comparison::More => ">",
                    Comparison::MoreOrEqual => ">=",
                };
                found.push((format!("{name} {sign}"), limit));
            }
            _ => {}
        }
    }

    /// None if it depends on something unknown.
    pub fn holds(&self, facts: &Facts) -> Option<bool> {
        match self {
            Condition::All(parts) => every(parts.iter().map(|part| part.holds(facts))),
            Condition::Any(parts) => {
                let none = every(parts.iter().map(|part| part.holds(facts).map(|yes| !yes)));
                none.map(|none| !none)
            }
            Condition::Not(part) => part.holds(facts).map(|yes| !yes),
            Condition::Unknown(name) => Some(facts.get(name).is_none()),
            Condition::Rising(name, up) => {
                facts.get(name)?;
                Some(facts.rising(name) == Some(*up))
            }
            Condition::Is(name, expected) => Some(match (facts.get(name)?, expected) {
                (Value::Text(text), Value::Text(expected)) => text.to_lowercase() == expected.to_lowercase(),
                (value, expected) => value == expected,
            }),
            Condition::Contains(name, part) => match facts.get(name)? {
                Value::Text(text) => Some(text.to_lowercase().contains(&part.to_lowercase())),
                _ => None,
            },
            Condition::Compare(name, comparison, limit) => match facts.get(name)? {
                Value::Number(number) => Some(match comparison {
                    Comparison::Less => number < limit,
                    Comparison::LessOrEqual => number <= limit,
                    Comparison::More => number > limit,
                    Comparison::MoreOrEqual => number >= limit,
                }),
                _ => None,
            },
        }
    }
}

/// False if any is false, even if others are unknown.
fn every(parts: impl Iterator<Item = Option<bool>>) -> Option<bool> {
    let mut all = Some(true);
    for part in parts {
        match part {
            Some(false) => return Some(false),
            None => all = None,
            Some(true) => {}
        }
    }
    all
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    const SIGNS: [&str; 8] = ["<=", ">=", "!=", "<", ">", "=", "(", ")"];
    let mut tokens = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        if let Some(sign) = SIGNS.iter().find(|sign| rest.starts_with(**sign)) {
            tokens.push(Token::Sign(sign));
            rest = &rest[sign.len()..];
        } else if first == '"' {
            let (quoted, after) = rest[1..].split_once('"').ok_or("a quote (\") is not closed")?;
            tokens.push(Token::Quoted(quoted.into()));
            rest = after;
        } else {
            let belongs = |c: char| c.is_alphanumeric() || "_.-".contains(c);
            let end = rest.find(|c| !belongs(c)).unwrap_or(rest.len());
            if end == 0 {
                return Err(format!("unexpected \"{first}\""));
            }
            tokens.push(Token::Word(rest[..end].into()));
            rest = rest[end..].trim_start_matches('%'); // "20%" is the same as "20"
        }
        rest = rest.trim_start();
    }
    Ok(tokens)
}

fn show(token: &Token) -> String {
    match token {
        Token::Word(text) | Token::Quoted(text) => format!("\"{text}\""),
        Token::Sign(sign) => format!("\"{sign}\""),
    }
}

struct Parser<'a> {
    tokens: Vec<Token>,
    at: usize,
    depth: usize, // brackets and "not" around this
    lookup: Lookup<'a>,
}

impl Parser<'_> {
    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    /// Skips this word or sign if it comes next.
    fn take(&mut self, expected: &str) -> bool {
        let found = match self.tokens.get(self.at) {
            Some(Token::Word(word)) => word.eq_ignore_ascii_case(expected),
            Some(Token::Sign(sign)) => *sign == expected,
            _ => false,
        };
        self.at += found as usize;
        found
    }

    fn any(&mut self) -> Result<Condition, String> {
        let mut parts = vec![self.all()?];
        while self.take("or") {
            parts.push(self.all()?);
        }
        Ok(if parts.len() == 1 { parts.remove(0) } else { Condition::Any(parts) })
    }

    fn all(&mut self) -> Result<Condition, String> {
        let mut parts = vec![self.one()?];
        while self.take("and") {
            parts.push(self.one()?);
        }
        Ok(if parts.len() == 1 { parts.remove(0) } else { Condition::All(parts) })
    }

    fn one(&mut self) -> Result<Condition, String> {
        self.depth += 1;
        if self.depth > 50 {
            return Err("there are too many brackets inside each other".into());
        }
        let condition = self.part();
        self.depth -= 1;
        condition
    }

    fn part(&mut self) -> Result<Condition, String> {
        if self.take("not") {
            return Ok(Condition::Not(Box::new(self.one()?)));
        }
        if self.take("(") {
            let inner = self.any()?;
            return if self.take(")") { Ok(inner) } else { Err("a \"(\" is not closed".into()) };
        }
        let name = match self.next() {
            Some(Token::Word(name)) => name,
            Some(token) => return Err(format!("expected the name of a fact instead of {}", show(&token))),
            None => return Err("something is missing at the end".into()),
        };
        let found = (self.lookup)(&name);
        let (fact, kind) = found.ok_or(format!("there is no fact called \"{name}\" (see docs/facts.md)"))?;
        if self.take("is") || self.take("=") {
            let not = self.take("not");
            let is = self.value(&name, fact, &kind)?;
            return Ok(if not { Condition::Not(Box::new(is)) } else { is });
        }
        if self.take("!=") {
            return Ok(Condition::Not(Box::new(self.value(&name, fact, &kind)?)));
        }
        if self.take("contains") {
            return match (kind, self.next()) {
                (Kind::Text, Some(Token::Quoted(part) | Token::Word(part))) => {
                    Ok(Condition::Contains(fact, part))
                }
                (Kind::Text, _) => Err("expected a text in quotes after \"contains\"".into()),
                _ => Err(format!("\"{name}\" is not a text, so it cannot contain one")),
            };
        }
        for (sign, comparison) in [
            ("<=", Comparison::LessOrEqual),
            (">=", Comparison::MoreOrEqual),
            ("<", Comparison::Less),
            (">", Comparison::More),
        ] {
            if self.take(sign) {
                if kind != Kind::Number {
                    return Err(format!("\"{name}\" is not a number, so \"{sign}\" does not work with it"));
                }
                return Ok(Condition::Compare(fact, comparison, self.number()?));
            }
        }
        match kind {
            Kind::YesNo => Ok(Condition::Is(fact, Value::YesNo(true))),
            _ => Err(format!("expected \"is\", \"<\" or \">\" after \"{name}\"")),
        }
    }

    fn number(&mut self) -> Result<f64, String> {
        let number = match self.next() {
            Some(Token::Word(word)) => word.parse().ok().filter(|number: &f64| number.is_finite()),
            _ => None,
        };
        number.ok_or_else(|| "expected a number, such as 20 or 0.5".into())
    }

    /// What comes after "is".
    fn value(&mut self, name: &str, fact: String, kind: &Kind) -> Result<Condition, String> {
        if self.take("unknown") {
            return Ok(Condition::Unknown(fact));
        }
        if *kind == Kind::Number {
            for (word, up) in [("rising", true), ("falling", false)] {
                if self.take(word) {
                    return Ok(Condition::Rising(fact, up));
                }
            }
            return Ok(Condition::Is(fact, Value::Number(self.number()?)));
        }
        let text = match self.next() {
            Some(Token::Word(text) | Token::Quoted(text)) => text,
            _ => return Err(format!("a value is missing after \"{name} is\"")),
        };
        let lower = text.to_lowercase();
        match kind {
            Kind::YesNo if lower == "yes" => Ok(Condition::Is(fact, Value::YesNo(true))),
            Kind::YesNo if lower == "no" => Ok(Condition::Is(fact, Value::YesNo(false))),
            Kind::YesNo => Err(format!("\"{name}\" can be yes, no or unknown, not \"{text}\"")),
            Kind::Words(words) if !words.contains(&lower) => {
                Err(format!("\"{name}\" can be {} or unknown, not \"{text}\"", words.join(", ")))
            }
            _ => Ok(Condition::Is(fact, Value::Text(text))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(name: &str) -> Option<(String, Kind)> {
        let kind = match name {
            "oxygen" | "fuel" => Kind::Number,
            "breathable" => Kind::YesNo,
            "helmet" => Kind::Words(vec!["on".into(), "off".into()]),
            "location" => Kind::Text,
            _ => return None,
        };
        Some((name.into(), kind))
    }

    #[test]
    fn decides() {
        let mut facts = Facts::default();
        facts.set("oxygen", Some(Value::Number(80.0)));
        facts.set("oxygen", Some(Value::Number(70.0)));
        facts.set("breathable", Some(Value::YesNo(false)));
        facts.set("location", Some(Value::Text("Stanton > Hurston".into())));
        let yes = Some(true);
        let no = Some(false);
        for (text, expected) in [
            ("oxygen < 90", yes),
            ("oxygen<70%", no),
            ("oxygen <= 70 and oxygen >= 70 and oxygen is 70", yes),
            ("oxygen > 70 or oxygen != 70", no),
            ("oxygen > -5.5", yes),
            ("oxygen is falling and not oxygen is rising", yes),
            ("breathable", no),
            ("not breathable", yes),
            ("breathable is no", yes),
            ("breathable is not no", no),
            ("location contains hurston", yes),
            ("location is \"stanton > hurston\"", yes),
            // "and" binds tighter than "or"
            ("breathable and breathable or oxygen > 1", yes),
            ("breathable and (breathable or oxygen > 1)", no),
            // Unknown facts
            ("helmet is off", None),
            ("helmet is not off", None),
            ("not helmet is off", None),
            ("fuel is rising", None),
            ("helmet is unknown", yes),
            ("helmet is not unknown", no),
            ("helmet is off and breathable", no),
            ("helmet is off or not breathable", yes),
            ("helmet is off and not breathable", None),
        ] {
            assert_eq!(Condition::parse(text, &lookup).unwrap().holds(&facts), expected, "{text}");
        }
    }

    #[test]
    fn explains_mistakes() {
        for (text, problem) in [
            ("", "missing at the end"),
            ("oxygen", "expected \"is\""),
            ("oxigen < 5", "no fact called \"oxigen\""),
            ("oxygen < low", "expected a number"),
            ("oxygen < 5 breathable", "before \"breathable\""),
            ("helmet < 5", "not a number"),
            ("helmet is up", "can be on, off or unknown, not \"up\""),
            ("helmet contains o", "not a text"),
            ("helmet is rising", "not \"rising\""),
            ("breathable is maybe", "yes, no or unknown"),
            ("(breathable", "not closed"),
            ("location is \"x", "not closed"),
            ("oxygen & fuel", "unexpected \"&\""),
            ("< 5", "name of a fact"),
        ] {
            let found = Condition::parse(text, &lookup).unwrap_err();
            assert!(found.contains(problem), "{text}: {found}");
        }
        assert!(Condition::parse(&"(".repeat(100_000), &lookup).is_err());
    }
}
