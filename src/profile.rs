//! The telemetry passphrase in the game's own settings. The game makes it when the player
//! sets Game Telemetry to Yes, and keeps it in this file, next to Game.log:
//!
//!   USER\Client\0\Profiles\default\attributes.xml
//!
//! It is only read, and only the passphrase is taken from it.

use std::path::Path;
use std::time::SystemTime;

const PASSPHRASE: &str = "GameTelemetryPassphrase";

/// The passphrases in this folder of the game, such as ...\StarCitizen\LIVE. The one that
/// was saved last comes first.
pub fn passphrases(game: &Path) -> Vec<String> {
    let clients = match std::fs::read_dir(game.join(r"USER\Client")) {
        Ok(clients) => clients,
        Err(_) => return Vec::new(),
    };
    let mut found: Vec<(Option<SystemTime>, String)> = clients
        .flatten()
        .filter_map(|client| {
            let file = client.path().join(r"Profiles\default\attributes.xml");
            let text = std::fs::read(&file).ok()?;
            let value = setting(&String::from_utf8_lossy(&text), PASSPHRASE)?;
            let saved = file.metadata().and_then(|about| about.modified()).ok();
            Some((saved, value.trim().to_string()))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, value)| value).collect()
}

/// The value of a setting, from a line such as <Attr name="Volume" value="50"/>.
fn setting(xml: &str, wanted: &str) -> Option<String> {
    xml.split("<Attr").skip(1).find_map(|row| {
        let (mut name, mut value) = (None, None);
        let mut rest = row;
        while let Some((key, after)) = rest.split_once('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|quote| matches!(quote, '"' | '\''))?;
            let (text, next) = after[1..].split_once(quote)?;
            match key.trim() {
                "name" => name = Some(text),
                "value" => value = Some(text),
                _ => {}
            }
            rest = next;
            if rest.trim_start().starts_with(['/', '>']) {
                break;
            }
        }
        if name? != wanted {
            return None;
        }
        unescape(value?)
    })
}

/// Turns &amp; and the like back into what they stand for. None if one makes no sense.
fn unescape(text: &str) -> Option<String> {
    let mut parts = text.split('&');
    let mut plain = parts.next()?.to_string();
    for part in parts {
        let (name, after) = part.split_once(';')?;
        plain.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let number = name.strip_prefix('#')?;
                let code = match number.strip_prefix('x') {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => number.parse(),
                };
                char::from_u32(code.ok()?)?
            }
        });
        plain.push_str(after);
    }
    Some(plain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn file(rows: &str) -> String {
        format!("<Attributes Version=\"35\">\r\n{rows}\r\n</Attributes>\r\n")
    }

    fn row(passphrase: &str) -> String {
        file(&format!(
            " <Attr name=\"Volume\" value=\"1\"/>\r\n <Attr name=\"{PASSPHRASE}\" value=\"{passphrase}\"/>"
        ))
    }

    #[test]
    fn finds_a_setting() {
        let read = |xml: &str| setting(xml, PASSPHRASE);
        assert_eq!(read(&row("made up words")), Some("made up words".into()));
        assert_eq!(
            read(&row("a=b &amp;&lt;&gt;&quot;&apos;&#33;&#x7E; / > c")),
            Some("a=b &<>\"'!~ / > c".into())
        );
        assert_eq!(read(&file(&format!("<Attr value = 'one' name = '{PASSPHRASE}' />"))), Some("one".into()));
        assert_eq!(read(&row("")), Some("".into()));
        for bad in [
            "".to_string(),
            file(" <Attr name=\"Volume\" value=\"1\"/>"),
            file(&format!(" <Attr name=\"Volume\" value=\"{PASSPHRASE}\"/>")),
            file(&format!(" <Attr name=\"{PASSPHRASE}\"/>\r\n <Attr name=\"Volume\" value=\"1\"/>")),
            row("a&nonsense;b"),
            row("a&b"),
            row("&#x110000;"),
        ] {
            assert_eq!(read(&bad), None, "{bad}");
        }
        let whole = row("made up words"); // the game may be writing it right now
        for end in 0..whole.len() {
            assert!(matches!(read(&whole[..end]).as_deref(), None | Some("made up words")), "{end}");
        }
    }

    #[test]
    fn the_last_one_saved_comes_first() {
        let game = std::env::temp_dir().join(format!("star-parable-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        assert!(passphrases(&game).is_empty());
        for (client, passphrase) in [("1", "older"), ("0", " newer ")] {
            let folder = game.join(r"user\client").join(client).join(r"Profiles\default");
            std::fs::create_dir_all(&folder).unwrap();
            std::thread::sleep(Duration::from_millis(30));
            std::fs::write(folder.join("attributes.xml"), row(passphrase)).unwrap();
        }
        std::fs::create_dir_all(game.join(r"USER\Client\2\Profiles\default")).unwrap();
        assert_eq!(passphrases(&game), ["newer", "older"]);
        std::fs::remove_dir_all(&game).unwrap();
    }
}
