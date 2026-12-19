//! Reads from Game.log whether the helmet is on. Telemetry has no field for it.
//!
//! CIG does not document the log: a patch can break this, and it can miss moves.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

pub struct HelmetLog {
    path: Option<PathBuf>,
    offset: u64,
    partial: Vec<u8>,
    item: Option<String>,
    /// None while unknown.
    pub worn: Option<bool>,
}

impl HelmetLog {
    pub fn new(path: Option<PathBuf>) -> HelmetLog {
        HelmetLog { path, offset: 0, partial: Vec::new(), item: None, worn: None }
    }

    /// Reads what was added to the log since last time.
    pub fn update(&mut self, player: &str) {
        if !player.is_empty() {
            let _ = self.read(player); // if it cannot be read now, try again next time
        }
    }

    fn read(&mut self, player: &str) -> std::io::Result<()> {
        let mut file = match &self.path {
            Some(path) => File::open(path)?,
            None => return Ok(()),
        };
        if file.metadata()?.len() < self.offset {
            *self = HelmetLog::new(self.path.take()); // the game restarted and began a new log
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
                self.line(&String::from_utf8_lossy(line), player);
            }
        }
    }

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
        let path = std::env::temp_dir().join(format!("helmet-alert-test-{}.log", std::process::id()));
        let mut file = File::create(&path).unwrap();
        let mut log = HelmetLog::new(Some(path.clone()));
        let mut step = |text: &str| {
            file.write_all(text.as_bytes()).unwrap();
            log.update("Me");
            log.worn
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
        log.update("Me");
        assert_eq!(log.worn, None);
        std::fs::remove_file(&path).unwrap();
        log.update("Me");
        assert_eq!(log.worn, None);
    }
}
