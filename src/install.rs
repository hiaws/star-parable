//! Puts another version of the program in the place of this one, from the .zip of a release.
//! Only if the player wants it: with a click on "Update now", or by dropping a .zip on the window.
//!
//! Everything happens in the folder of the program. The new version is unpacked next to the old
//! one and looked at first. Then both change places, and the old one stays in `old-version`.
//! If anything goes wrong, everything goes back to where it was. The player's own alerts stay
//! where they are.

use crate::patch::{self, megabytes, Patch, Progress};
use crate::update::{self, in_words, numbers};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PACKAGE: &str = "StarParable"; // the folder in the .zip
const PROGRAM: &str = "StarParable.exe";
const OWN: &str = "my-alerts"; // what belongs to the player
const PACKAGES: &str = crate::store::FOLDER; // only those in the new version are replaced
const OLD: &str = "old-version";
const WORKPLACE: &str = "update-in-progress.tmp";
const TITLE: &str = "THE STAR PARABLE "; // starts README.txt, and the version follows
const ZIP: &str = "StarParable.zip"; // in each release
const GERMAN: &str = "narrator-german";
const BEFORE: &str = "STAR_PARABLE_BEFORE"; // tells the new program which version the old one was
const NO_WINDOW: u32 = 0x0800_0000; // CREATE_NO_WINDOW
const PATIENCE: Duration = Duration::from_secs(3); // with files that a virus scanner still looks at
const TRIAL: Duration = Duration::from_secs(20); // for the new program to say that it runs

/// Where the new version comes from.
pub enum Source {
    Release(String), // the version that we know of, or a newer one if there is one by now
    Zip(PathBuf),
}

pub enum Step {
    Doing(String),
    Newer(String),                  // the version it gets instead of the one it was asked for
    Ready(Package, Option<String>), // and a question, if the player may not have meant this one
    Failed(String),
}

/// A new version on its way. The last step is `Ready` or `Failed`.
pub struct Preparation {
    steps: Receiver<Step>,
    stop: Arc<AtomicBool>,
}

impl Preparation {
    pub fn step(&self) -> Option<Step> {
        self.steps.try_recv().ok()
    }

    /// Ends it soon, with `Failed`. If it is too late for that, with `Ready`.
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Gets a new version ready in the background, for the program in this folder.
pub fn prepare(source: Source, home: &Path) -> Preparation {
    let stop = Arc::new(AtomicBool::new(false));
    let (sender, steps) = channel();
    let worker = Worker { home: home.to_path_buf(), steps: sender, stop: stop.clone() };
    std::thread::spawn(move || {
        let ready = worker.prepare(source).and_then(|step| worker.check().map(|_| step));
        let last = ready.unwrap_or_else(|problem| {
            let _ = patiently(|| remove(&worker.home.join(WORKPLACE)));
            Step::Failed(problem)
        });
        let _ = worker.steps.send(last);
    });
    Preparation { steps, stop }
}

struct Worker {
    home: PathBuf,
    steps: Sender<Step>,
    stop: Arc<AtomicBool>,
}

impl Worker {
    fn prepare(&self, source: Source) -> Result<Step, String> {
        let workplace = self.home.join(WORKPLACE);
        let cannot = |e| format!("Nothing can be changed in the folder of the program: {e}");
        remove(&workplace).and_then(|_| fs::create_dir(&workplace)).map_err(cannot)?;
        match source {
            Source::Zip(zip) => self.unpack(&zip, &workplace)?,
            Source::Release(known) => {
                self.say("Looking for the newest version.");
                let version = match update::newer_than(&known) {
                    Some(newer) => {
                        let _ = self.steps.send(Step::Newer(newer.clone()));
                        newer
                    }
                    None => known,
                };
                self.check()?;
                self.say(&format!("Looking at what is new in {version}."));
                if self.patch(&version, &workplace).is_err() {
                    self.check()?;
                    patch::clear(&workplace, PACKAGE);
                    let zip = self.download(&version, &workplace)?; // then all of it
                    self.unpack(&zip, &workplace)?;
                    let _ = fs::remove_file(&zip); // it is in the workplace, which goes away anyway
                }
            }
        }
        let package = Package::new(workplace.join(PACKAGE))?;
        let mine = numbers(env!("CARGO_PKG_VERSION")).unwrap_or_default();
        let question = package.question(mine, has_german(&self.home))?;
        Ok(Step::Ready(package, question))
    }

    fn say(&self, text: &str) {
        let _ = self.steps.send(Step::Doing(text.into()));
    }

    fn check(&self) -> Result<(), String> {
        match self.stop.load(Ordering::Relaxed) {
            true => Err("Cancelled.".into()),
            false => Ok(()),
        }
    }

    /// Puts the new version together from what is here and what is new.
    fn patch(&self, version: &str, workplace: &Path) -> Result<(), String> {
        let source = update::parts(version, ZIP)?;
        let patch = Patch {
            source: &source,
            top: PACKAGE,
            here: &self.home,
            work: workplace,
            fits: &is_package,
            list: None,
            stop: &self.stop,
        };
        let shown = std::cell::Cell::new(u64::MAX);
        patch.fetch(&|Progress { done, new, whole }| {
            if shown.replace(done / 100_000) != done / 100_000 {
                self.say(&format!(
                    "Downloading what is new in {version}: {} of {} MB. All of it would be {} MB.",
                    megabytes(done),
                    megabytes(new),
                    megabytes(whole)
                ));
            }
        })
    }

    fn download(&self, version: &str, workplace: &Path) -> Result<PathBuf, String> {
        let zip = workplace.join(ZIP);
        self.say(&format!("Downloading {version}."));
        let mut file = File::create(&zip).map_err(|e| format!("The download cannot be saved: {e}"))?;
        let (mut done, mut shown) = (0, 0);
        update::download(version, ZIP, |bytes, size| {
            self.check()?;
            file.write_all(bytes).map_err(|e| format!("The download cannot be saved: {e}"))?;
            done += bytes.len();
            if done / 1_000_000 > shown {
                shown = done / 1_000_000;
                self.say(&format!("Downloading {version}: {shown} of {} MB.", size / 1_000_000));
            }
            Ok(())
        })?;
        Ok(zip)
    }

    fn unpack(&self, zip: &Path, target: &Path) -> Result<(), String> {
        self.say("Unpacking the new version.");
        let not_ours = "This is not a version of The Star Parable. It has to be StarParable.zip from \
                        the download page.";
        unpack(zip, target, is_package, not_ours, &self.stop)
    }
}

/// Unpacks a .zip with the tool that comes with Windows, if `fits` likes the names of its files.
/// Otherwise it fails with `unfit`. It gets the file and the folder in a way that works with any
/// letters in their names. `stop` ends it early.
pub fn unpack(
    zip: &Path,
    target: &Path,
    fits: impl Fn(&str) -> bool,
    unfit: &str,
    stop: &AtomicBool,
) -> Result<(), String> {
    let tar = |what: &str| -> Result<Command, String> {
        let file = File::open(zip).map_err(|e| format!("The .zip cannot be read: {e}"))?;
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut command = Command::new(Path::new(&windows).join("System32\\tar.exe"));
        command.args([what, "-"]).current_dir(target).stdin(file).stderr(Stdio::null());
        command.creation_flags(NO_WINDOW);
        Ok(command)
    };
    let missing = |e| format!("Windows cannot unpack the .zip: {e}");
    let list = tar("-tf")?.output().map_err(missing)?;
    if !list.status.success() || !fits(&String::from_utf8_lossy(&list.stdout)) {
        return Err(unfit.into());
    }
    let mut unpacking = tar("-xf")?.stdout(Stdio::null()).spawn().map_err(missing)?;
    loop {
        if let Some(status) = unpacking.try_wait().map_err(missing)? {
            return match status.success() {
                true => Ok(()),
                false => Err("The .zip is damaged, or there is not enough space. Download it again.".into()),
            };
        }
        if stop.load(Ordering::Relaxed) {
            let _ = unpacking.kill();
            let _ = unpacking.wait();
            return Err("Cancelled.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether all files of a .zip are in this one folder, and none tries to get out of it.
pub fn all_inside(list: &str, folder: &str) -> bool {
    let names = list.lines().map(|name| name.trim_end().replace('\\', "/"));
    let inside = |name: String| {
        name.starts_with(&format!("{folder}/"))
            && !name.contains(':')
            && !name.split('/').any(|part| part == "..")
    };
    names.filter(|name| !name.is_empty()).all(inside)
}

/// Whether a .zip with these files can be one of ours, with everything in its one folder.
fn is_package(list: &str) -> bool {
    let names: Vec<String> = list.lines().map(|name| name.trim_end().replace('\\', "/")).collect();
    let has = |wanted: &str| names.iter().any(|name| name.starts_with(&format!("{PACKAGE}/{wanted}")));
    all_inside(list, PACKAGE) && has(PROGRAM) && has("README.txt") && has("alerts/")
}

/// Whether the alerts of the program in this folder also speak German, as they did before 4.4.0.
/// Since then, German is the package "german", which an update leaves alone.
fn has_german(home: &Path) -> bool {
    let alerts = fs::read_dir(home.join("alerts")).into_iter().flatten().flatten();
    let has_sounds = |folder: PathBuf| {
        let files = fs::read_dir(folder).into_iter().flatten().flatten();
        files
            .into_iter()
            .any(|file| file.path().extension().map_or(false, |end| end.eq_ignore_ascii_case("wav")))
    };
    alerts.into_iter().any(|alert| has_sounds(alert.path().join(GERMAN)))
}

/// A new version, unpacked and looked at.
pub struct Package {
    folder: PathBuf,
    version: [u32; 3],
}

impl Package {
    fn new(folder: PathBuf) -> Result<Package, String> {
        let program = fs::read(folder.join(PROGRAM)).unwrap_or_default();
        if !program.starts_with(b"MZ") || !folder.join("alerts").is_dir() {
            return Err("The .zip is incomplete. Download it again.".into());
        }
        let readme = fs::read(folder.join("README.txt")).unwrap_or_default();
        let version = version_in(&String::from_utf8_lossy(&readme));
        let version =
            version.ok_or("The .zip has a version from before 4.0.1, which is older than this one.")?;
        Ok(Package { folder, version })
    }

    /// What to ask the player before this one takes the place of `mine`. An older one can't.
    fn question(&self, mine: [u32; 3], german: bool) -> Result<Option<String>, String> {
        let version = in_words(self.version);
        if self.version < mine {
            return Err(format!(
                "The .zip has version {version}, and you have {}. To go back, unpack it yourself.",
                in_words(mine)
            ));
        }
        let what = match (self.version == mine, german && !has_german(&self.folder)) {
            (true, false) => "This is the version that you already have.",
            (true, true) => {
                "This is the version that you already have. German is a package now: get it with P."
            }
            (false, true) => {
                "German is no longer in the program itself, but a package: get it with P afterwards."
            }
            (false, false) => return Ok(None),
        };
        Ok(Some(format!("{what} Install {version}?")))
    }

    /// Puts this version in the place of the one in `home` and starts it. This program has to
    /// end then. If it fails, everything is as before.
    pub fn install(self, home: &Path) -> Result<(), String> {
        let result = self.replace(home);
        if result.is_err() {
            self.forget();
        }
        result
    }

    fn replace(&self, home: &Path) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe = exe.file_name().ok_or("The program has no name.")?;
        let moves = swap(&self.folder, home, exe)?;
        if let Err(problem) = try_out(&home.join(exe), &home.join(WORKPLACE)) {
            moves.undo()?;
            return Err(problem);
        }
        Ok(())
    }

    /// Deletes it, if the player doesn't want it.
    pub fn forget(&self) {
        if let Some(workplace) = self.folder.parent() {
            let _ = patiently(|| remove(workplace));
        }
    }
}

fn version_in(readme: &str) -> Option<[u32; 3]> {
    numbers(readme.trim_start_matches('\u{feff}').lines().next()?.strip_prefix(TITLE)?.trim())
}

/// Starts the new program with the options of this one, and waits until it runs: then it deletes
/// the workplace, see `arrived`.
fn try_out(program: &Path, workplace: &Path) -> Result<(), String> {
    let refused = |why: String| format!("The new version does not start: {why}.");
    let mut command = Command::new(program);
    command.args(std::env::args_os().skip(1)).env(BEFORE, env!("CARGO_PKG_VERSION"));
    let mut started = command.spawn().map_err(|e| refused(e.to_string()))?;
    let end = Instant::now() + TRIAL;
    while workplace.exists() {
        if let Ok(Some(status)) = started.try_wait() {
            return Err(refused(format!("it ended at once ({status})")));
        }
        if Instant::now() >= end {
            let _ = started.kill();
            let _ = started.wait();
            return Err(refused("it does not answer".into()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// What was moved from where to where.
#[derive(Default)]
struct Moves(Vec<(PathBuf, PathBuf)>);

impl Moves {
    fn go(&mut self, from: PathBuf, to: PathBuf) -> Result<(), String> {
        patiently(|| fs::rename(&from, &to)).map_err(|e| {
            let name = from.file_name().unwrap_or_default().to_string_lossy();
            format!(
                "{name} cannot be replaced. Close whatever uses it, such as an open folder or sound. ({e})"
            )
        })?;
        self.0.push((from, to));
        Ok(())
    }

    /// Moves everything back, the last one first.
    fn undo(self) -> Result<(), String> {
        let mut stuck = Vec::new();
        for (from, to) in self.0.iter().rev() {
            if patiently(|| fs::rename(to, from)).is_err() {
                stuck.push(to.display().to_string());
            }
        }
        match stuck.is_empty() {
            true => Ok(()),
            false => Err(format!(
                "The update failed halfway, and these files could not be moved back: {}. Unpack The Star \
                 Parable again over this folder. Your own alerts are still there.",
                stuck.join(", ")
            )),
        }
    }
}

/// Moves what is in `home` to `old-version`, and what is in `new` to its place. Files that are
/// not a part of the new version stay, and so do the player's own alerts. The program comes last:
/// until then, the old one could still be started.
fn swap(new: &Path, home: &Path, exe: &OsStr) -> Result<Moves, String> {
    let old = home.join(OLD);
    if old.join(OWN).exists() {
        return Err(format!(
            "There are alerts of yours in {}. Move that folder to another place.",
            old.display()
        ));
    }
    patiently(|| remove(&old))
        .and_then(|_| fs::create_dir(&old))
        .map_err(|e| format!("The folder {OLD} cannot be replaced: {e}"))?;
    let names = fs::read_dir(new).and_then(|items| items.map(|item| Ok(item?.file_name())).collect());
    let mut names: Vec<_> = names.map_err(|e| format!("The new version cannot be read: {e}"))?;
    names.sort_by_key(|name| name == PROGRAM);
    let mut moves = Moves::default();
    let mut pairs = Vec::new(); // what goes where, and the place of the old one
    for name in names {
        let place = home.join(if name == PROGRAM { exe } else { &name });
        if name == OWN && place.exists() {
            continue;
        }
        if name == PACKAGES && place.is_dir() {
            let inside = fs::read_dir(new.join(&name)).into_iter().flatten().flatten();
            for package in inside.into_iter().map(|package| package.file_name()) {
                let old = old.join(&name);
                let _ = fs::create_dir_all(&old);
                pairs.push((new.join(&name).join(&package), place.join(&package), old.join(&package)));
            }
            continue;
        }
        pairs.push((new.join(&name), place, old.join(&name)));
    }
    for (from, place, keep) in pairs {
        let mut moved = Ok(());
        if place.exists() {
            moved = moves.go(place.clone(), keep);
        }
        if let Err(problem) = moved.and_then(|_| moves.go(from, place)) {
            moves.undo()?;
            return Err(problem);
        }
    }
    Ok(moves)
}

/// Deletes a folder. Fine if there is none.
pub fn remove(folder: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Tries again for a moment: virus scanners like to look at new files.
pub fn patiently(mut action: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let end = Instant::now() + PATIENCE;
    loop {
        match action() {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

/// Called once the program runs. Returns what to say if an older one just installed it, or the
/// same again. That one waits until the workplace is gone, so this must never change. A
/// workplace is also left behind if the program was closed in the middle of an update.
pub fn arrived(home: &Path) -> Option<String> {
    let before = std::env::var(BEFORE).ok();
    std::env::remove_var(BEFORE);
    let _ = patiently(|| remove(&home.join(WORKPLACE)));
    let (before, mine) = (before?, env!("CARGO_PKG_VERSION"));
    let what = match before == mine {
        true => format!("Version {mine} is installed again."),
        false => format!("Updated from {before} to {mine}."),
    };
    Some(format!("{what} What was there before is in the folder {OLD} until the next update."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("star-parable-install-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn write(folder: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let file = folder.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
    }

    fn read(folder: &Path) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        for item in fs::read_dir(folder).unwrap().flatten() {
            let name = item.file_name().to_string_lossy().to_string();
            if item.path().is_dir() {
                found.extend(
                    read(&item.path()).into_iter().map(|(file, text)| (format!("{name}/{file}"), text)),
                );
            } else {
                found.insert(name, fs::read_to_string(item.path()).unwrap());
            }
        }
        found
    }

    const INSTALLED: [(&str, &str); 6] = [
        ("My Parable.exe", "old"), // the player gave it another name
        ("README.txt", "old"),
        ("alerts/fuel/alert.ini", "old"),
        ("alerts/gone/alert.ini", "old"),
        ("my-alerts/README.txt", "mine"),
        ("notes.txt", "mine"),
    ];
    const NEW: [(&str, &str); 5] = [
        ("StarParable.exe", "new"),
        ("README.txt", "new"),
        ("alerts/fuel/alert.ini", "new"),
        ("docs/facts.md", "new"),
        ("my-alerts/README.txt", "new"),
    ];

    #[test]
    fn both_versions_change_places() {
        let home = folder("swap");
        let new = home.join(WORKPLACE).join(PACKAGE);
        write(&home, &INSTALLED);
        write(&home, &[("old-version/README.txt", "oldest")]);
        write(&new, &NEW);
        let before = read(&home);
        let moves = swap(&new, &home, OsStr::new("My Parable.exe")).unwrap();
        let after = read(&home);
        let expected = [
            ("My Parable.exe", "new"),
            ("README.txt", "new"),
            ("alerts/fuel/alert.ini", "new"),
            ("docs/facts.md", "new"),
            ("my-alerts/README.txt", "mine"),
            ("notes.txt", "mine"),
            ("old-version/README.txt", "old"),
            ("old-version/StarParable.exe", "old"),
            ("old-version/alerts/fuel/alert.ini", "old"),
            ("old-version/alerts/gone/alert.ini", "old"),
            ("update-in-progress.tmp/StarParable/my-alerts/README.txt", "new"),
        ];
        assert_eq!(after, expected.map(|(name, text)| (name.to_string(), text.to_string())).into());
        moves.undo().unwrap();
        let mut back = read(&home);
        back.insert("old-version/README.txt".into(), "oldest".into()); // that one is gone for good
        assert_eq!(back, before);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn packages_stay_unless_the_new_version_brings_them() {
        let home = folder("packages");
        let new = home.join(WORKPLACE).join(PACKAGE);
        write(&home, &INSTALLED);
        write(&home, &[("packages/arrivals/x.wav", "mine"), ("packages/german/a.wav", "mine")]);
        write(&new, &NEW);
        write(&new, &[("packages/german/a.wav", "new")]);
        let before = read(&home);
        let moves = swap(&new, &home, OsStr::new("My Parable.exe")).unwrap();
        let after = read(&home);
        assert_eq!(after["packages/arrivals/x.wav"], "mine");
        assert_eq!(after["packages/german/a.wav"], "new");
        assert_eq!(after["old-version/packages/german/a.wav"], "mine");
        moves.undo().unwrap();
        assert_eq!(read(&home), before);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn german_needs_its_sounds() {
        let home = folder("german");
        write(&home, &[("alerts/fuel/narrator-german/README.txt", "moved")]);
        assert!(!has_german(&home));
        write(&home, &[("alerts/fuel/narrator-german/low_1.WAV", "")]);
        assert!(has_german(&home));
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_file_in_use_changes_nothing() {
        let home = folder("in-use");
        let new = home.join(WORKPLACE).join(PACKAGE);
        write(&home, &INSTALLED);
        write(&new, &NEW);
        let before = read(&home);
        let open = File::open(home.join("alerts/fuel/alert.ini")).unwrap();
        let problem = swap(&new, &home, OsStr::new("My Parable.exe")).err().unwrap();
        assert!(problem.starts_with("alerts cannot be replaced."), "{problem}");
        assert_eq!(read(&home), before);
        drop(open);
        write(&home, &[("old-version/my-alerts/mine.wav", "mine")]);
        assert!(swap(&new, &home, OsStr::new("My Parable.exe")).is_err());
        assert!(home.join("old-version/my-alerts/mine.wav").exists());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn only_our_packages() {
        let list =
            "StarParable/StarParable.exe\r\nStarParable/README.txt\r\nStarParable/alerts/a/alert.ini\r\n";
        assert!(is_package(list));
        assert!(is_package(&list.replace('/', "\\")));
        for more in [
            "StarParable/../evil.exe",
            "evil.exe",
            "/evil.exe",
            "C:/evil.exe",
            "StarParable/a:b",
            "StarParable2/a",
        ] {
            assert!(!is_package(&format!("{list}{more}\r\n")), "{more}");
        }
        for missing in ["StarParable.exe", "README.txt", "alerts/a/alert.ini"] {
            assert!(!is_package(&list.replace(&format!("StarParable/{missing}\r\n"), "")), "{missing}");
        }
        assert!(!is_package(&list.replace("StarParable/", "star-parable-main/")));
        assert!(!is_package(""));
    }

    #[test]
    fn when_to_ask() {
        let empty = folder("ask");
        let package = |version| Package { folder: empty.clone(), version };
        let ask = |version, german| package(version).question([4, 0, 0], german);
        assert_eq!(ask([4, 0, 1], false), Ok(None));
        assert_eq!(ask([4, 10, 0], false), Ok(None));
        assert!(ask([4, 0, 1], true).unwrap().unwrap().contains("German is no longer in the program"));
        assert!(ask([4, 0, 0], false).unwrap().unwrap().contains("already have"));
        assert!(ask([3, 9, 9], false).is_err());
        write(&empty, &[("alerts/fuel/narrator-german/a.wav", "")]);
        assert_eq!(ask([4, 0, 1], true), Ok(None));
        fs::remove_dir_all(&empty).unwrap();
    }

    #[test]
    fn versions_of_packages() {
        assert_eq!(version_in("THE STAR PARABLE 4.1.0\r\n======"), Some([4, 1, 0]));
        assert_eq!(version_in("THE STAR PARABLE\r\n====="), None);
        assert_eq!(version_in(""), None);
        // build.ps1 puts the version there.
        assert!(include_str!("../player-readme.txt").starts_with(TITLE.trim_end()));
    }

    /// Asks GitHub, so only on request: cargo test real_patch -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_patch() {
        let home = folder("real");
        let from = Path::new("alerts");
        for alert in crate::alerts::entries(from) {
            for file in crate::alerts::entries(&alert.join("narrator")) {
                let to = home.join(&file);
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::copy(&file, &to).unwrap();
            }
        }
        let workplace = home.join(WORKPLACE);
        fs::create_dir(&workplace).unwrap();
        let (steps, said) = channel();
        let worker = Worker { home: home.clone(), steps, stop: Arc::default() };
        let start = Instant::now();
        worker.patch("4.4.4", &workplace).unwrap();
        println!("{:.1} seconds", start.elapsed().as_secs_f64());
        said.try_iter().for_each(|step| {
            if let Step::Doing(text) = step {
                println!("{text}");
            }
        });
        let package = Package::new(workplace.join(PACKAGE)).unwrap();
        assert_eq!(package.version, [4, 4, 4]);
        assert!(package.folder.join("alerts/fuel/narrator/very_low_1.wav").is_file());
        fs::remove_dir_all(&home).unwrap();
    }
}
