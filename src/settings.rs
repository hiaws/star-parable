//! What the program remembers, in %LOCALAPPDATA%\StarParable: the passphrase, encrypted
//! for this Windows account, the volume, the voice, which alerts the player switched
//! on or off, what they changed in them, which packages they have seen, whether to look for new releases, and how
//! the window looked.

use crate::win;
use std::collections::BTreeMap;
use std::path::PathBuf;

const DEFAULT_VOLUME: u8 = 50;
const FOLDER: &str = "StarParable";
const CHANGES: &str = "changes.txt";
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

/// What the player switched on or off: a group of alerts by its id, and one alert in it as "id/rule".
pub fn switched() -> BTreeMap<String, bool> {
    parse_switched(&read_text("alerts.txt").unwrap_or_default())
}

pub fn save_switched(switched: &BTreeMap<String, bool>) -> Result<(), String> {
    let line = |(id, on): (&String, &bool)| format!("{id}={}\r\n", if *on { "on" } else { "off" });
    save("alerts.txt", switched.iter().map(line).collect::<String>().as_bytes())
}

/// Where the player's changes to alerts are. See changes.rs.
pub fn changes_file() -> Option<PathBuf> {
    file(FOLDER, CHANGES)
}

/// Empty if there are none. An error means that there may be some, so nothing may be written over them.
pub fn changes() -> Result<String, String> {
    let path = changes_file().ok_or("Windows does not say where to keep settings.")?;
    match std::fs::read(&path) {
        Ok(data) => Ok(String::from_utf8_lossy(&data).into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{CHANGES}: {e}")),
    }
}

/// First next to it, so that a crash cannot leave half of it.
pub fn save_changes(text: &str) -> Result<(), String> {
    let path = changes_file().ok_or("Windows does not say where to keep settings.")?;
    let new = format!("{CHANGES}.new");
    save(&new, text.as_bytes())?;
    let new = path.with_file_name(new);
    let mut tries = 0;
    loop {
        match std::fs::rename(&new, &path) {
            // Windows refuses while another program reads it, which a virus scanner does right after a change.
            Err(_) if tries < 10 => std::thread::sleep(std::time::Duration::from_millis(20)),
            done => return done.map_err(|e| format!("{CHANGES}: {e}")),
        }
        tries += 1;
    }
}

/// The last release, such as "4.6", of which the player has seen what is new.
pub fn seen() -> Option<String> {
    read_text("seen.txt")
}

pub fn save_seen(release: &str) -> Result<(), String> {
    save("seen.txt", release.as_bytes())
}

/// The packages that the player has seen in the window. See store.rs.
pub fn seen_packages() -> Vec<String> {
    read_text("packages.txt").unwrap_or_default().lines().map(String::from).collect()
}

pub fn save_seen_packages(seen: &[String]) -> Result<(), String> {
    save("packages.txt", seen.join("\r\n").as_bytes())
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
        let switched = parse_switched("fuel=on\r\na=b=off\r\nnonsense\r\nfuel/low=off\r\n");
        let expected = [("a=b".into(), false), ("fuel".into(), true), ("fuel/low".into(), false)];
        assert_eq!(switched.into_iter().collect::<Vec<_>>(), expected);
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
