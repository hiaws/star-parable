//! What the program remembers, in %LOCALAPPDATA%\HelmetAlert: the passphrase,
//! encrypted for this Windows account, and the volume.

use crate::win;
use std::path::PathBuf;

pub const DEFAULT_VOLUME: u8 = 75;

fn file(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("HelmetAlert").join(name))
}

fn save(name: &str, data: &[u8]) -> Result<(), String> {
    let path = file(name).ok_or("Windows does not say where to keep settings.")?;
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&path, data))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// None if there is none yet, or if another account or PC saved it.
pub fn passphrase() -> Option<String> {
    let data = win::decrypt(&std::fs::read(file("passphrase.dpapi")?).ok()?)?;
    String::from_utf8(data).ok().filter(|value| check(value).is_ok())
}

pub fn save_passphrase(value: &str) -> Result<(), String> {
    check(value)?;
    save("passphrase.dpapi", &win::encrypt(value.as_bytes()).ok_or("Windows could not encrypt it.")?)
}

fn check(value: &str) -> Result<(), String> {
    // The game's own limits: up to 128 printable ASCII characters.
    if value.is_empty() {
        return Err("Nothing was entered.".into());
    }
    if value.len() > 128 || !value.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
        return Err("That isn't a valid passphrase (up to 128 printable ASCII characters). \
                    If you pasted with Ctrl+V, try a right-click paste."
            .into());
    }
    Ok(())
}

pub fn volume() -> u8 {
    let saved = file("volume.txt").and_then(|path| std::fs::read_to_string(path).ok());
    saved.and_then(|text| parse_volume(&text)).unwrap_or(DEFAULT_VOLUME)
}

pub fn save_volume(volume: u8) -> Result<(), String> {
    save("volume.txt", volume.to_string().as_bytes())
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
    fn passphrases() {
        assert!(check("My Secret~123").is_ok());
        assert!(check(&"x".repeat(128)).is_ok());
        for bad in ["", "\u{16}", "caf\u{e9}", "a\r\nb", &"x".repeat(129)] {
            assert!(check(bad).is_err(), "{bad:?}");
        }
    }
}
