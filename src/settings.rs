//! What the program remembers, in %LOCALAPPDATA%\StarParable: the passphrase, encrypted
//! for this Windows account, the volume, the voice, the filter for sounds, which alerts
//! the player switched on or off, whether to look for new releases, and how the window looked.

use crate::win;
use std::collections::BTreeMap;
use std::path::PathBuf;

const DEFAULT_VOLUME: u8 = 50;
const FOLDER: &str = "StarParable";
const OLDER_FOLDER: &str = "HelmetAlert"; // what the program was called up to version 2

fn file(folder: &str, name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(folder).join(name))
}

/// The log for finding out why an alert spoke or not. See journal.rs.
pub fn log_file() -> Option<PathBuf> {
    file(FOLDER, "log.txt")
}

/// Where reports for bug hunting go. See report.rs.
pub fn reports() -> Option<PathBuf> {
    file(FOLDER, "reports")
}

/// Also looks where the program kept them under its earlier name.
fn read(name: &str) -> Option<Vec<u8>> {
    [FOLDER, OLDER_FOLDER].into_iter().find_map(|folder| std::fs::read(file(folder, name)?).ok())
}

fn read_text(name: &str) -> Option<String> {
    String::from_utf8(read(name)?).ok()
}

fn save(name: &str, data: &[u8]) -> Result<(), String> {
    let path = file(FOLDER, name).ok_or("Windows does not say where to keep settings.")?;
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&path, data))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// The one that the player typed in. None if there is none, or if another account or PC saved it.
pub fn passphrase() -> Option<String> {
    let data = win::decrypt(&read("passphrase.dpapi")?)?;
    String::from_utf8(data).ok().filter(|value| check(value).is_ok())
}

pub fn save_passphrase(value: &str) -> Result<(), String> {
    check(value)?;
    save("passphrase.dpapi", &win::encrypt(value.as_bytes()).ok_or("Windows could not encrypt it.")?)
}

/// Whether the game could have such a passphrase.
pub fn check(value: &str) -> Result<(), String> {
    // The game's own limits: up to 128 printable ASCII characters.
    if value.is_empty() {
        return Err("Nothing was entered.".into());
    }
    if value.len() > 128 || !value.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
        return Err("That isn't a valid passphrase (up to 128 printable ASCII characters). \
                    Click it in the game again to copy it."
            .into());
    }
    Ok(())
}

pub fn volume() -> u8 {
    read_text("volume.txt").and_then(|text| parse_volume(&text)).unwrap_or(DEFAULT_VOLUME)
}

pub fn save_volume(volume: u8) -> Result<(), String> {
    save("volume.txt", volume.to_string().as_bytes())
}

/// What a sound must have in its name to play. Empty for all.
pub fn filter() -> String {
    read_text("filter.txt").unwrap_or_default()
}

pub fn save_filter(filter: &str) -> Result<(), String> {
    save("filter.txt", filter.as_bytes())
}

pub fn voice() -> Option<String> {
    read_text("voice.txt")
}

pub fn save_voice(voice: &str) -> Result<(), String> {
    save("voice.txt", voice.as_bytes())
}

/// Whether to look for new releases.
pub fn updates() -> bool {
    read_text("updates.txt").map_or(true, |text| text.trim() != "off")
}

pub fn save_updates(on: bool) -> Result<(), String> {
    save("updates.txt", if on { b"on" } else { b"off" })
}

/// Where the window was and how it looked, as window.rs wrote it.
pub fn window() -> Option<String> {
    read_text("window.txt")
}

pub fn save_window(place: &str) -> Result<(), String> {
    save("window.txt", place.as_bytes())
}

/// The alerts that the player switched on or off.
pub fn switched() -> BTreeMap<String, bool> {
    parse_switched(&read_text("alerts.txt").unwrap_or_default())
}

pub fn save_switched(switched: &BTreeMap<String, bool>) -> Result<(), String> {
    let line = |(id, on): (&String, &bool)| format!("{id}={}\r\n", if *on { "on" } else { "off" });
    save("alerts.txt", switched.iter().map(line).collect::<String>().as_bytes())
}

fn parse_switched(text: &str) -> BTreeMap<String, bool> {
    let lines = text.lines().filter_map(|line| line.rsplit_once('='));
    lines.map(|(id, on)| (id.to_string(), on.trim() == "on")).collect()
}

/// A volume from 0 to 100. A percent sign is fine.
pub fn parse_volume(text: &str) -> Option<u8> {
    text.trim().trim_end_matches('%').parse().ok().filter(|volume| *volume <= 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes() {
        assert_eq!(parse_volume("75"), Some(75));
        assert_eq!(parse_volume(" 0%\r\n"), Some(0));
        for bad in ["", "101", "-5", "loud", "7.5"] {
            assert_eq!(parse_volume(bad), None, "{bad}");
        }
    }

    #[test]
    fn switches() {
        let switched = parse_switched("fuel=on\r\na=b=off\r\nnonsense\r\n");
        assert_eq!(switched.into_iter().collect::<Vec<_>>(), [("a=b".into(), false), ("fuel".into(), true)]);
    }

    #[test]
    fn passphrases() {
        assert!(check("My Secret~123").is_ok());
        assert!(check(&"x".repeat(128)).is_ok());
        for bad in ["", "\u{16}", "caf\u{e9}", "a\r\nb", &"x".repeat(129)] {
            assert!(check(bad).is_err(), "{bad:?}");
        }
    }
}
