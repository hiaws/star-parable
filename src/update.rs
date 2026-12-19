//! Whether there is a newer release, asked once after every start.
//!
//! GitHub answers this address with the one of the latest release, which ends with its
//! version. Nothing else is read and nothing is downloaded: that is up to the player.

use crate::win;
use std::sync::mpsc::{channel, Receiver};

const HOST: &str = "github.com";
const PATH: &str = "/hiaws/star-parable/releases/latest";
const RELEASE: &str = "https://github.com/hiaws/star-parable/releases/tag/v";

/// Looks in the background. The version arrives if it is newer than this one. If there is
/// none, or no internet, nothing ever arrives.
pub fn look() -> Receiver<String> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let answer = win::redirect(HOST, PATH);
        if let Some(version) = answer.and_then(|to| newer(&to, env!("CARGO_PKG_VERSION"))) {
            let _ = sender.send(version);
        }
    });
    receiver
}

/// Opens the download page in the browser. The address is always ours, never from the answer.
pub fn open_page() -> bool {
    win::open_page(&format!("https://{HOST}{PATH}"))
}

/// The version in the address of a release, if it is newer than `mine`.
fn newer(address: &str, mine: &str) -> Option<String> {
    let version = numbers(address.strip_prefix(RELEASE)?)?;
    let [major, minor, patch] = version;
    (version > numbers(mine)?).then(|| format!("{major}.{minor}.{patch}"))
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    parts?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_versions_count() {
        for (latest, expected) in [
            ("3.1.1", Some("3.1.1")),
            ("3.10.0", Some("3.10.0")), // not a smaller number than 3.2
            ("4.0.0", Some("4.0.0")),
            ("3.1.0", None),
            ("3.0.9", None),
            ("2.9.9", None),
            ("3.2", None),
            ("3.2.0-beta", None),
            ("3.2.0/../../evil", None),
            ("99999999999.0.0", None),
            ("", None),
        ] {
            assert_eq!(newer(&format!("{RELEASE}{latest}"), "3.1.0").as_deref(), expected, "{latest}");
        }
        assert_eq!(newer("https://example.com/releases/tag/v9.0.0", "3.1.0"), None);
        assert_eq!(newer("https://github.com/hiaws/star-parable/releases", "3.1.0"), None);
        assert!(numbers(env!("CARGO_PKG_VERSION")).is_some());
    }
}
