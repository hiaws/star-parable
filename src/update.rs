//! Whether there is a newer release, asked after every start and then every 15 minutes while
//! the player wants to know, and its download, but only once the player wants it. Before that,
//! it asks once more.
//!
//! GitHub answers the first address with the one of the latest release, which ends with its
//! version. Nothing else is read. What happens to the download is in install.rs.

use crate::install::{self, Package, Preparation, Source, Step};
use crate::patch::Take;
use crate::screen::{self, log, Notice, Style};
use crate::win;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const HOST: &str = "github.com";
const PATH: &str = "/hiaws/star-parable/releases/latest";
const RELEASE: &str = "https://github.com/hiaws/star-parable/releases/tag/v";
const FILES: &str = "/hiaws/star-parable/releases/download/v";
const PACKAGES: &str = "/hiaws/star-parable/releases/download/packages/";
const STORE: &str = ".githubusercontent.com"; // where GitHub keeps the files of releases

const PAGE: &str = "Open download page";
const AGAIN: Duration = Duration::from_secs(15 * 60); // between two questions to GitHub

/// Everything about new versions that the player sees, from the news to the new program.
pub struct Updater {
    home: PathBuf,                     // the folder of the program
    watch: bool,                       // whether to look for new releases
    next: Option<Instant>,             // when to ask GitHub again, if it watches
    release: Option<Receiver<String>>, // the answer to the question on its way
    version: Option<String>,           // a newer one that is out
    state: State,
}

/// The last part of each is whether it is about a .zip of the player.
enum State {
    Idle,
    Preparing(Preparation, String, bool), // what it is doing
    Asking(Package, String, bool),
    Ready(Package, bool),
    Failed(String, bool),
}

impl Updater {
    /// `watch` is the setting, and `look_now` whether to ask GitHub now.
    pub fn new(home: PathBuf, watch: bool, look_now: bool) -> Updater {
        let next = (watch && look_now).then(Instant::now);
        Updater { home, watch, next, release: None, version: None, state: State::Idle }
    }

    /// Whether it looks for new releases.
    pub fn watches(&self) -> bool {
        self.watch
    }

    /// Switches looking for new releases on or off, and returns which it is now. Switched on,
    /// it asks right away, and then every 15 minutes. Switched off, it forgets the news, but
    /// not an update that is on its way.
    pub fn switch(&mut self) -> bool {
        self.watch = !self.watch;
        self.release = None;
        self.next = self.watch.then(Instant::now);
        if !self.watch && matches!(self.state, State::Idle) {
            self.version = None;
        }
        self.watch
    }

    /// The version that is out, if it is newer than this one.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// What the window shows, and the names of up to two buttons: for `press` and `instead`.
    pub fn notice(&self) -> Option<Notice> {
        let notice = |text: &str, press, instead| Some(Notice { text: text.into(), press, instead });
        match &self.state {
            State::Idle => {
                let text = format!("The Star Parable {} is out.", self.version.as_ref()?);
                notice(&text, Some("Update now (N)"), Some(PAGE))
            }
            State::Preparing(_, doing, _) => notice(doing, None, Some("Cancel")),
            State::Asking(_, question, _) => notice(question, Some("Install (N)"), Some("Cancel")),
            State::Ready(..) => notice("Installing it. The program starts again in a moment.", None, None),
            State::Failed(problem, true) => notice(problem, None, Some("Close")),
            State::Failed(problem, false) => notice(problem, Some("Try again (N)"), Some(PAGE)),
        }
    }

    /// The player wants it: the first button, or N. A console has no buttons, and only opens
    /// the download page.
    pub fn press(&mut self) {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle | State::Failed(_, false) => match self.version.clone() {
                Some(version) if screen::has_window() => self.prepare(Source::Release(version)),
                Some(_) => open_page(),
                None => {}
            },
            State::Asking(package, _, own) => self.state = State::Ready(package, own),
            state => self.state = state,
        }
    }

    /// The other button.
    pub fn instead(&mut self) {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle if self.version.is_some() => open_page(),
            State::Preparing(preparation, _, own) => {
                preparation.cancel(); // which may take a moment
                self.state = State::Preparing(preparation, "Cancelling the update.".into(), own);
            }
            State::Asking(package, ..) => package.forget(),
            State::Failed(problem, false) => {
                open_page();
                self.state = State::Failed(problem, false);
            }
            State::Idle | State::Failed(_, true) => {}
            state => self.state = state, // too late
        }
    }

    /// The player dropped a file on the window.
    pub fn take(&mut self, file: PathBuf) {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Asking(package, ..) => package.forget(),
            State::Idle | State::Failed(..) => {}
            busy => {
                log(Style::Plain, "Another update is already on its way.");
                self.state = busy;
                return;
            }
        }
        let is_zip = file.extension().map_or(false, |end| end.eq_ignore_ascii_case("zip"));
        match is_zip {
            true => self.prepare(Source::Zip(file)),
            false => self.fail("Only the .zip of another version can be dropped here.".into(), true),
        }
    }

    fn prepare(&mut self, source: Source) {
        let (text, own) = match &source {
            Source::Release(version) => (format!("Downloading The Star Parable {version}."), false),
            Source::Zip(file) => {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                (format!("Looking at {name}."), true)
            }
        };
        log(Style::Plain, &text);
        self.state = State::Preparing(install::prepare(source, &self.home), text, own);
    }

    fn fail(&mut self, problem: String, own: bool) {
        log(Style::Warn, &format!("No update. {problem}"));
        self.state = State::Failed(problem, own);
    }

    /// Goes on with whatever is on its way. `quiet` is whether nobody speaks right now: the
    /// program may only start again then.
    pub fn step(&mut self, quiet: bool) {
        match self.release.as_ref().map(|release| release.try_recv()) {
            Some(Ok(version)) => {
                // Told once for each version, however often it is asked.
                if self.version.as_ref() != Some(&version) {
                    let what = if screen::has_window() { "update" } else { "open the download page" };
                    let mine = env!("CARGO_PKG_VERSION");
                    log(
                        Style::Notice,
                        &format!("Version {version} is out, and this is {mine}. Press N to {what}."),
                    );
                    self.version = Some(version);
                }
                self.release = None;
            }
            Some(Err(TryRecvError::Disconnected)) => self.release = None, // nothing newer, or offline
            _ => {}
        }
        // Not while an update is on its way, which could then change under the player's hands.
        let idle = matches!(self.state, State::Idle | State::Failed(..));
        if idle && self.release.is_none() && self.next.map_or(false, |next| Instant::now() >= next) {
            self.release = Some(look());
            self.next = Some(Instant::now() + AGAIN);
        }
        if quiet && matches!(self.state, State::Ready(..)) {
            if let State::Ready(package, own) = std::mem::replace(&mut self.state, State::Idle) {
                screen::save_window();
                match package.install(&self.home) {
                    Ok(()) => win::quit(),
                    Err(problem) => self.fail(problem, own),
                }
            }
        }
        while let State::Preparing(preparation, doing, own) = &mut self.state {
            let own = *own;
            match preparation.step() {
                None => break,
                Some(Step::Doing(_)) if preparation.is_cancelled() => {}
                Some(Step::Doing(text)) => *doing = text,
                Some(Step::Newer(version)) => {
                    log(Style::Plain, &format!("Version {version} is out by now, so it is that one."));
                    self.version = Some(version);
                }
                Some(last) if preparation.is_cancelled() => {
                    if let Step::Ready(package, _) = last {
                        package.forget();
                    }
                    log(Style::Plain, "The update is cancelled. Nothing has changed.");
                    self.state = State::Idle;
                }
                Some(Step::Failed(problem)) => self.fail(problem, own),
                // The question says what is going on, and the log does not have to.
                Some(Step::Ready(package, question)) => {
                    self.state = match question {
                        Some(question) => State::Asking(package, question, own),
                        None => State::Ready(package, own),
                    }
                }
            }
        }
    }
}

/// Looks in the background. The version arrives if it is newer than this one. If there is
/// none, or no internet, nothing ever arrives.
fn look() -> Receiver<String> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        if let Some(version) = newer_than(env!("CARGO_PKG_VERSION")) {
            let _ = sender.send(version);
        }
    });
    receiver
}

/// Asks GitHub for the version of the latest release. None if it is not newer than this one, or
/// without an answer.
pub fn newer_than(version: &str) -> Option<String> {
    newer(&win::redirect(HOST, PATH)?, version)
}

/// Opens the download page in the browser. The address is always ours, never from the answer.
fn open_page() {
    if !win::open_page(&format!("https://{HOST}{PATH}")) {
        log(Style::Warn, "Windows could not open the download page in a browser.");
    }
}

/// Downloads a file of this release, piece by piece: see `win::download`. Only from GitHub.
pub fn download(
    version: &str,
    file: &str,
    take: impl FnMut(&[u8], u32) -> Result<(), String>,
) -> Result<(), String> {
    fetch(&format!("{FILES}{version}/{file}"), take)
}

/// The same for a file of the release "packages", which never counts as the latest one.
pub fn download_package(
    file: &str,
    take: impl FnMut(&[u8], u32) -> Result<(), String>,
) -> Result<(), String> {
    fetch(&format!("{PACKAGES}{file}"), take)
}

fn fetch(path: &str, take: impl FnMut(&[u8], u32) -> Result<(), String>) -> Result<(), String> {
    let (host, path) = find(path)?;
    win::download(&host, &path, take)
}

/// Where GitHub keeps this file: the host and the path.
fn find(path: &str) -> Result<(String, String), String> {
    let address = win::redirect(HOST, path);
    let address = address.ok_or("GitHub does not offer the download. Are you online?")?;
    let (host, path) = in_store(&address).ok_or("GitHub sends us to an unknown place.")?;
    Ok((host.into(), path.into()))
}

/// A file of this release, for downloading only parts of it: see patch.rs.
pub fn parts(version: &str, file: &str) -> Result<impl Fn(u64, u64, Take) -> Result<u64, String>, String> {
    parts_of(&format!("{FILES}{version}/{file}"))
}

/// The same for a file of the release "packages".
pub fn parts_of_package(file: &str) -> Result<impl Fn(u64, u64, Take) -> Result<u64, String>, String> {
    parts_of(&format!("{PACKAGES}{file}"))
}

fn parts_of(path: &str) -> Result<impl Fn(u64, u64, Take) -> Result<u64, String>, String> {
    let (host, path) = find(path)?; // once, so that all parts are from the same file
    Ok(move |from, to, take: Take| win::download_part(&host, &path, (from, to), take))
}

/// The host and the path of a file in GitHub's store.
fn in_store(address: &str) -> Option<(&str, &str)> {
    let address = address.strip_prefix("https://")?;
    let (host, path) = address.split_at(address.find('/')?);
    let plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
    host.strip_suffix(STORE)?.chars().all(plain).then_some((host, path))
}

/// The version in the address of a release, if it is newer than `known`.
fn newer(address: &str, known: &str) -> Option<String> {
    let version = numbers(address.strip_prefix(RELEASE)?)?;
    (version > numbers(known)?).then(|| in_words(version))
}

pub fn in_words([major, minor, patch]: [u32; 3]) -> String {
    format!("{major}.{minor}.{patch}")
}

/// The numbers of a version, which can be compared.
pub fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    parts?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switched_on_it_asks_now_and_every_15_minutes() {
        let mut updater = Updater::new(PathBuf::new(), false, true);
        assert!(updater.next.is_none(), "off, it never asks");
        assert!(updater.switch() && updater.next.map_or(false, |next| next <= Instant::now()));
        updater.next = None; // no question to GitHub in a test
        for answer in ["9.0.0", "9.0.0", "9.1.0"] {
            let (send, receive) = channel();
            send.send(answer.to_string()).unwrap();
            updater.release = Some(receive);
            updater.step(false);
            assert_eq!((updater.version(), updater.release.is_none()), (Some(answer), true));
        }
        let (send, receive) = channel::<String>();
        drop(send); // nothing newer, or offline
        updater.release = Some(receive);
        updater.step(false);
        assert!(updater.release.is_none() && updater.version() == Some("9.1.0"), "it may ask again");
        assert_eq!(AGAIN, Duration::from_secs(900));
    }

    /// Whoever is out of date gets the newest version, also if it came out after the news.
    #[test]
    fn a_newer_one_replaces_the_one_we_know_of() {
        for (known, latest, expected) in [
            ("4.5.3", "4.5.4", Some("4.5.4")),
            ("4.5.4", "4.5.4", None),
            ("4.5.4", "4.5.3", None), // taken back: never an older one than announced
        ] {
            assert_eq!(newer(&format!("{RELEASE}{latest}"), known).as_deref(), expected, "{known} {latest}");
        }
    }

    #[test]
    fn switched_off_it_forgets_the_news() {
        let mut updater = Updater::new(PathBuf::new(), true, false);
        assert!(updater.watches() && updater.release.is_none(), "it only looks when told to");
        updater.version = Some("9.0.0".into());
        assert!(!updater.switch());
        assert!(!updater.watches() && updater.version().is_none() && updater.notice().is_none());
    }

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

    #[test]
    fn downloads_only_come_from_github() {
        let fine = "https://release-assets.githubusercontent.com/a/b?c=d";
        assert_eq!(in_store(fine), Some(("release-assets.githubusercontent.com", "/a/b?c=d")));
        for bad in [
            "http://release-assets.githubusercontent.com/a",
            "https://example.com/a",
            "https://example.com/.githubusercontent.com/a",
            "https://example.com#.githubusercontent.com/a",
            "https://someone@example.com:1.githubusercontent.com/a",
            "https://release-assets.githubusercontent.com",
            "https://githubusercontent.com.example.com/a",
            "",
        ] {
            assert_eq!(in_store(bad), None, "{bad}");
        }
    }
}
