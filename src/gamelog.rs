//! Follows Game.log: what happens, and whether the helmet is on.
//!
//! CIG does not document the log: a patch can break this, and it can miss things.

use crate::alerts::Moment;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

const NOTICE: &str = "<SHUDEvent_OnNotification> Added notification \"";

/// Reads what is added to a file.
struct Tail {
    path: Option<PathBuf>,
    offset: u64,
    partial: Vec<u8>,
}

impl Tail {
    fn new(path: Option<PathBuf>) -> Tail {
        Tail { path, offset: 0, partial: Vec::new() }
    }

    /// Hands over every line since last time, and None where the file begins anew.
    fn read(&mut self, mut handle: impl FnMut(Option<&str>)) -> std::io::Result<()> {
        let mut file = match &self.path {
            Some(path) => File::open(path)?,
            None => return Ok(()),
        };
        if file.metadata()?.len() < self.offset {
            *self = Tail::new(self.path.take()); // the game restarted and began a new log
            handle(None);
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut buffer = vec![0; 65_536];
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                return Ok(());
            }
            self.offset += count as u64;
            self.partial.extend_from_slice(&buffer[..count]);
            if !buffer[..count].contains(&b'\n') {
                continue;
            }
            let data = std::mem::take(&mut self.partial);
            let mut lines = data.split(|&byte| byte == b'\n');
            self.partial = lines.next_back().unwrap_or_default().to_vec();
            for line in lines {
                handle(Some(String::from_utf8_lossy(line).trim_end()));
            }
        }
    }
}

/// Everything that happens, for the alerts.
pub struct EventLog {
    tail: Tail,
    caught_up: bool,
}

pub enum News {
    Restart, // the game began a new log
    Happened(Moment),
    Past(Moment), // happened before we looked for the first time
}

impl EventLog {
    pub fn new(path: Option<PathBuf>) -> EventLog {
        EventLog { tail: Tail::new(path), caught_up: false }
    }

    /// Hands over what is new since last time.
    pub fn update(&mut self, mut handle: impl FnMut(News)) {
        let live = self.caught_up;
        let done = self.tail.read(|line| {
            let line = match line {
                Some(line) => line.replace(char::is_control, " "),
                None => return handle(News::Restart),
            };
            let news = if live { News::Happened } else { News::Past };
            if let Some(text) = notice(&line) {
                handle(news(Moment::Notice(text)));
            }
            handle(news(Moment::Log(line)));
        });
        self.caught_up |= done.is_ok(); // if it cannot be read now, try again next time
    }
}

/// The text of a notice on the HUD, without its markup. A long one goes on in the next
/// line, where we do not follow it.
pub fn notice(line: &str) -> Option<String> {
    let text = line.split_once(NOTICE)?.1;
    let text = text.rsplit_once("\" [").map_or(text, |(text, _)| text);
    let mut plain = String::new();
    let mut rest = text;
    while let Some((before, tag)) = rest.split_once('<') {
        plain += before;
        rest = match tag.split_once('>') {
            Some((_, after)) => after,
            None => tag,
        };
    }
    plain += rest;
    let words: Vec<&str> = plain.split_whitespace().collect();
    Some(words.join(" ").trim_end_matches(&[':', ' '][..]).to_string())
}

/// Whether the helmet is on. Telemetry has no field for it.
pub struct HelmetLog {
    tail: Tail,
    state: Helmet,
}

#[derive(Default)]
struct Helmet {
    item: Option<String>,
    worn: Option<bool>, // None while unknown
}

impl HelmetLog {
    pub fn new(path: Option<PathBuf>) -> HelmetLog {
        HelmetLog { tail: Tail::new(path), state: Helmet::default() }
    }

    /// Reads what was added to the log since last time. None while the helmet is unknown.
    pub fn update(&mut self, player: &str) -> Option<bool> {
        let state = &mut self.state;
        if !player.is_empty() {
            // If it cannot be read now, try again next time.
            let _ = self.tail.read(|line| match line {
                Some(line) => state.line(line, player),
                None => *state = Helmet::default(),
            });
        }
        state.worn
    }
}

impl Helmet {
    fn line(&mut self, line: &str, player: &str) {
        // The log also lists other players nearby: only look at our own.
        let (item, port) = match attachment(line) {
            Some((owner, item, port)) if owner == player => (item, port),
            _ => return,
        };
        if port == "Body_ItemPort" {
            // A new character, for example after loading in: the log now lists
            // everything on it, body first. Loading in briefly uses a stand-in
            // with its own helmet, so nothing from before may carry over.
            self.item = None;
            self.worn = Some(false);
        } else if port == "Armor_Helmet" {
            self.item = Some(item.to_string());
            self.worn = Some(true);
        } else if self.item.as_deref() == Some(item) {
            self.worn = Some(false);
        }
    }
}

/// (player, item number, where it went) from a line such as
/// `<AttachmentReceived> Player[Me] Attachment[helmet_01, 123] ... Port[Armor_Helmet]`.
fn attachment(line: &str) -> Option<(&str, &str, &str)> {
    let (_, rest) = line.split_once("<AttachmentReceived> Player[")?;
    let (player, rest) = rest.split_once(']')?;
    let (attachment, rest) = rest.strip_prefix(" Attachment[")?.split_once(']')?;
    let (_, item) = attachment.rsplit_once(", ")?;
    if item.is_empty() || !item.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (port, _) = rest.split_once(" Port[")?.1.split_once(']')?;
    Some((player, item, port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn entry(player: &str, item: u32, port: &str) -> String {
        format!(
            "<2026> [Notice] <AttachmentReceived> Player[{player}] Attachment[a_{item}, class, {item}] \
             Status[persistent] Port[{port}] Elapsed[1.0]\r\n"
        )
    }

    #[test]
    fn parses_a_line() {
        assert_eq!(attachment(&entry("Me", 12, "Armor_Helmet")), Some(("Me", "12", "Armor_Helmet")));
        for bad in [
            "",
            "Player[Me]",
            "<AttachmentReceived> Player[Me] Attachment[a, b] Port[c]",
            "<AttachmentReceived> Player[Me] Attachment[a, 1] Port[c",
        ] {
            assert_eq!(attachment(bad), None, "{bad}");
        }
    }

    #[test]
    fn follows_the_helmet() {
        let path = std::env::temp_dir().join(format!("star-parable-helmet-{}.log", std::process::id()));
        let mut file = File::create(&path).unwrap();
        let mut log = HelmetLog::new(Some(path.clone()));
        let mut step = |text: &str| {
            file.write_all(text.as_bytes()).unwrap();
            log.update("Me")
        };
        assert_eq!(step("nothing yet\r\n"), None);
        assert_eq!(step(&entry("Other", 5, "Armor_Helmet")), None);
        assert_eq!(step(&entry("Me", 7, "Armor_Helmet")), Some(true));
        assert_eq!(step(&entry("Me", 1, "Body_ItemPort")), Some(false));
        assert_eq!(step(&entry("Me", 7, "Armor_Helmet")), Some(true));
        assert_eq!(step(&entry("Other", 7, "hand")), Some(true));
        assert_eq!(step(&entry("Me", 8, "hand")), Some(true));
        let off = entry("Me", 7, "hand");
        assert_eq!(step(&off[..60]), Some(true)); // half a line so far
        assert_eq!(step(&off[60..]), Some(false));
        assert_eq!(step(&"x".repeat(200_000)), Some(false));
        assert_eq!(step(&format!("\n{}", entry("Me", 7, "Armor_Helmet"))), Some(true));

        std::fs::write(&path, "a new log\n").unwrap();
        assert_eq!(log.update("Me"), None);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(log.update("Me"), None);
    }

    #[test]
    fn reads_notices() {
        let line =
            |text: &str| format!("<2026> [Notice] {NOTICE}{text}\" [5] to queue. New queue size: 1, X: [a]");
        for (text, expected) in [
            ("Awarded 1,500 aUEC: ", "Awarded 1,500 aUEC"),
            ("Contract Accepted:  Help <EM4>[BP]</EM4>: ", "Contract Accepted: Help [BP]"),
            ("Say \"hi\" [x", "Say \"hi\" [x"),
            ("3 < 5", "3 5"),
        ] {
            assert_eq!(notice(&line(text)).as_deref(), Some(expected));
        }
        assert_eq!(notice(&format!("{NOTICE}Party")).as_deref(), Some("Party")); // goes on in the next line
        assert_eq!(notice("Awarded 1,500 aUEC"), None);
    }

    #[test]
    fn only_new_lines_are_news() {
        let path = std::env::temp_dir().join(format!("star-parable-events-{}.log", std::process::id()));
        let mut log = EventLog::new(Some(path.clone()));
        let mut step = || {
            let mut news = Vec::new();
            log.update(|what| {
                news.push(match what {
                    News::Restart => "restart".to_string(),
                    News::Happened(Moment::Log(line)) => line,
                    News::Past(Moment::Log(line)) => format!("({line})"),
                    News::Happened(Moment::Notice(text)) => format!("notice {text}"),
                    _ => "?".into(),
                })
            });
            news
        };
        assert_eq!(step(), Vec::<String>::new());
        std::fs::write(&path, "one\r\ntwo\r\nthr").unwrap();
        assert_eq!(step(), ["(one)", "(two)"]);
        std::fs::write(&path, "one\r\ntwo\r\nthree\u{1b}\r\n").unwrap();
        assert_eq!(step(), ["three "]);
        std::fs::write(&path, format!("one\r\ntwo\r\nthree\u{1b}\r\n{NOTICE}Hi\" [1]\n")).unwrap();
        assert_eq!(step()[0], "notice Hi");
        std::fs::write(&path, "new\n").unwrap();
        assert_eq!(step(), ["restart", "new"]);
        std::fs::remove_file(&path).unwrap();
    }
}
