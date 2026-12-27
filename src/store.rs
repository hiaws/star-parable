//! Packages: more languages and add-ons, which not everybody wants, so that the download of the
//! program stays small. GitHub keeps them in the release "packages", which never counts as the
//! latest one, with a list of them in packages.txt. Nothing is downloaded unless the player asks.
//!
//! Each package is a folder in `packages`, with alerts in it as in `alerts`: see `roots`. A file
//! in it says which version it is. A package is unpacked next to the old one first, and the two
//! change places only once it is complete.

use crate::install::{self, patiently, remove};
use crate::patch::{self, megabytes, Patch, Progress};
use crate::screen::{log, way, Style};
use crate::sha256::Sha256;
use crate::update::{self, in_words, numbers};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const FOLDER: &str = "packages";
const LIST: &str = "packages.txt";
const STAMP: &str = "version.txt"; // in the folder of a package: its version, its title and its language, a line each
const WORKPLACE: &str = "package-in-progress.tmp";
const LONGEST: u32 = 1 << 20; // for the list
const AGAIN: Duration = Duration::from_secs(10 * 60); // before it asks GitHub for the list again

/// A package that GitHub has.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub name: String, // also its folder
    pub title: String,
    pub about: String,
    pub language: String,     // which one it speaks: packages are in groups by that
    pub version: String,      // changes with what is in it
    pub size: u64,            // of the .zip
    pub sha256: String,       // of the .zip
    pub list: Option<String>, // the SHA-256 of the list of files in the .zip: see patch.rs
    pub needs: Vec<String>,   // other packages
    pub program: [u32; 3],    // the oldest version of the program that it works with
}

/// What the panel shows about one package.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    pub title: String,
    pub about: String,
    pub language: String,
    pub installed: bool,
    pub state: String, // in a few words
    pub update: bool,  // whether a newer version is there
    pub can_get: bool, // whether this program can install it
    pub busy: bool,    // on its way, or waiting for its turn
}

/// Where alerts are: ours, then the packages, then the player's own, which win over all others.
pub fn roots(home: &Path) -> Vec<PathBuf> {
    let mut roots = vec![home.join("alerts")];
    let packages = crate::alerts::entries(&home.join(FOLDER)).into_iter().filter(|path| path.is_dir());
    roots.extend(packages);
    roots.push(home.join(crate::alerts::OWN));
    roots
}

/// The packages in this folder, and their versions.
pub fn installed(home: &Path) -> BTreeMap<String, String> {
    let folders = crate::alerts::entries(&home.join(FOLDER)).into_iter().filter(|path| path.is_dir());
    let version = |folder: &Path| stamp(folder).version;
    folders.map(|folder| (name_of(&folder), version(&folder))).collect()
}

/// What the package in this folder says about itself. Older ones only have a version, or no language.
#[derive(Default)]
struct Stamp {
    version: String,
    title: Option<String>,
    language: String,
}

fn stamp(folder: &Path) -> Stamp {
    let text = fs::read_to_string(folder.join(STAMP)).unwrap_or_default();
    let mut lines = text.lines().map(|line| line.trim().to_string());
    let mut next = || lines.next().unwrap_or_default();
    Stamp { version: next(), title: Some(next()).filter(|title| !title.is_empty()), language: next() }
}

fn name_of(folder: &Path) -> String {
    folder.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The list as packages.txt has it: a section for each package, such as
///
/// ```text
/// [german]
/// title = German
/// about = The narrator in German, for all alerts.
/// language = German
/// version = 1f0c3a9e2b7d
/// size = 83412345
/// sha256 = 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08
/// needs = arrivals
/// program = 4.4.0
/// ```
///
/// A package that lacks something, or has a name that is no good for a folder, is left out.
pub fn parse(text: &str) -> Vec<Offer> {
    let mut sections: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            sections.push((name.trim().to_string(), BTreeMap::new()));
        } else if let (Some((key, value)), Some((_, section))) = (line.split_once('='), sections.last_mut()) {
            section.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    let good_name = |name: &str| {
        !name.is_empty()
            && name
                .chars()
                .all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-')
    };
    let offer = |(name, mut fields): (String, BTreeMap<String, String>)| {
        let mut take = |key: &str| fields.remove(key).filter(|value| !value.is_empty());
        let needs = take("needs").unwrap_or_default();
        Some(Offer {
            title: take("title")?,
            about: take("about").unwrap_or_default(),
            language: take("language").unwrap_or_default(),
            version: take("version")?,
            size: take("size")?.parse().ok()?,
            sha256: take("sha256").filter(|hash| hash.len() == 64)?.to_ascii_lowercase(),
            list: take("list").map(|hash| hash.to_ascii_lowercase()),
            needs: needs.split(',').map(str::trim).filter(|need| good_name(need)).map(String::from).collect(),
            program: numbers(&take("program")?)?,
            name,
        })
    };
    sections.into_iter().filter(|(name, _)| good_name(name)).filter_map(offer).collect()
}

/// What happened to a package on its way.
enum Step {
    Doing(String),
    Done(Result<(), String>),
}

/// The package on its way.
struct Job {
    name: String,
    steps: Receiver<Step>,
    stop: Arc<AtomicBool>,
    doing: String,
}

/// All packages, those that GitHub has and those that are here.
pub struct Store {
    home: PathBuf,
    offers: Option<Vec<Offer>>,                           // once GitHub told us
    asking: Option<Receiver<Result<Vec<Offer>, String>>>, // for the list
    asked: Option<Instant>,
    problem: Option<String>, // why there is no list
    queue: Vec<String>,      // what to install after the job
    job: Option<Job>,
    update_all: bool,        // once the list is there: the program was just updated
    told: HashSet<String>,   // of new versions, "name version"
    seen: BTreeSet<String>,  // what the player has seen in the window: "name", or "name version" of an update
    fresh: BTreeSet<String>, // what they saw for the first time since the program started
}

impl Store {
    /// `update_all` is whether the player just updated the program: then the packages too.
    /// `seen` is what `see` returned the last time.
    pub fn new(home: PathBuf, update_all: bool, seen: Vec<String>) -> Store {
        let _ = patiently(|| remove(&home.join(WORKPLACE))); // from a program that was closed
        Store {
            home,
            offers: None,
            asking: None,
            asked: None,
            problem: None,
            queue: Vec::new(),
            job: None,
            update_all,
            told: HashSet::new(),
            seen: seen.into_iter().collect(),
            fresh: BTreeSet::new(),
        }
    }

    /// Asks GitHub what there is, unless it did that a moment ago.
    pub fn look(&mut self) {
        let recent = self.asked.map_or(false, |asked| asked.elapsed() < AGAIN) && self.problem.is_none();
        if self.asking.is_some() || recent {
            return;
        }
        self.asked = Some(Instant::now());
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let fetched = update::download_package(LIST, |bytes, size| match size > LONGEST {
                true => Err("The list of packages is far too long.".into()),
                false => Ok(text.extend_from_slice(bytes)),
            });
            let fetched = fetched.map_err(|problem| match problem.starts_with("GitHub does not offer") {
                true => "GitHub has no packages right now, or you are offline.".into(),
                false => problem,
            });
            let _ = sender.send(fetched.map(|_| parse(&String::from_utf8_lossy(&text))));
        });
        self.asking = Some(receiver);
    }

    /// The program was just updated: once the list is there, the packages are updated too.
    pub fn after_update(&mut self) {
        self.update_all = true;
        self.look();
    }

    /// A line above the list: what it is doing, or why there is no list.
    pub fn note(&self) -> String {
        if let Some(job) = &self.job {
            return format!("{}: {}", self.title(&job.name), job.doing);
        }
        match (&self.offers, &self.problem) {
            (_, Some(problem)) => format!("{problem} {} to try again.", way("Click Packages", "Press P")),
            (None, None) if self.asking.is_some() => "Asking GitHub what there is.".into(),
            (None, None) => format!("{} to see what there is.", way("Click Packages", "Press P")),
            (Some(_), None) => {
                way("Switch a package on to install it, and off to remove it. Right-click for more.", "")
                    .into()
            }
        }
    }

    fn offer(&self, name: &str) -> Option<&Offer> {
        self.offers.as_ref()?.iter().find(|offer| offer.name == name)
    }

    fn title(&self, name: &str) -> String {
        self.offer(name).map_or_else(|| name.to_string(), |offer| offer.title.clone())
    }

    /// What the player could notice about this package: that it is there, or that it has an update.
    fn novelty(&self, offer: &Offer, installed: &BTreeMap<String, String>) -> Option<String> {
        match installed.get(&offer.name) {
            None => Some(offer.name.clone()),
            Some(version) if *version != offer.version => Some(format!("{} {}", offer.name, offer.version)),
            Some(_) => None,
        }
    }

    fn novelties(&self) -> Vec<String> {
        let installed = installed(&self.home);
        self.offers.iter().flatten().filter_map(|offer| self.novelty(offer, &installed)).collect()
    }

    /// Whether there is something that the player has not seen in the window yet.
    pub fn unseen(&self) -> bool {
        self.novelties().iter().any(|novelty| !self.seen.contains(novelty))
    }

    /// The player sees all of them now. Returns what to remember.
    pub fn see(&mut self) -> Vec<String> {
        for novelty in self.novelties() {
            if self.seen.insert(novelty.clone()) {
                self.fresh.insert(novelty);
            }
        }
        self.seen.iter().cloned().collect()
    }

    /// The packages, as the panel shows them, in groups by their language: English first, and last those
    /// that do not say which one they speak.
    pub fn rows(&self) -> Vec<Row> {
        let installed = installed(&self.home);
        let mine = numbers(env!("CARGO_PKG_VERSION")).unwrap_or_default();
        let mut rows = Vec::new();
        for offer in self.offers.iter().flatten() {
            let here = installed.get(&offer.name);
            let update = here.map_or(false, |version| *version != offer.version);
            let can_get = offer.program <= mine;
            let megabytes = format!("{} MB", (offer.size + 500_000) / 1_000_000);
            let busy = self.state(&offer.name).is_some();
            let state = match self.state(&offer.name) {
                Some(state) => state,
                None if update && !can_get => {
                    format!("installed, update needs version {}", in_words(offer.program))
                }
                None if update => format!("installed, update ready: {megabytes}"),
                None if here.is_some() => "installed".into(),
                None if !can_get => format!("needs version {}", in_words(offer.program)),
                None if !self.seen.contains(&offer.name) || self.fresh.contains(&offer.name) => {
                    format!("new, {megabytes}")
                }
                None => megabytes,
            };
            let Offer { name, title, about, language, .. } = offer.clone();
            let installed = here.is_some();
            rows.push(Row { name, title, about, language, installed, state, update, can_get, busy });
        }
        for name in installed.keys().filter(|name| self.offer(name).is_none()) {
            let busy = self.state(name).is_some();
            let state = self.state(name).unwrap_or_else(|| "installed".into());
            let about = match self.offers {
                Some(_) => "GitHub no longer has it. You can remove it.".into(),
                None => String::new(),
            };
            let Stamp { title, language, .. } = stamp(&self.home.join(FOLDER).join(name));
            rows.push(Row {
                name: name.clone(),
                title: title.unwrap_or_else(|| name.clone()),
                language,
                about,
                installed: true,
                state,
                busy,
                ..Row::default()
            });
        }
        rows.sort_by_key(|row| (row.language.is_empty(), row.language != "English", row.language.clone()));
        rows
    }

    /// What is going on with this package right now, if anything.
    fn state(&self, name: &str) -> Option<String> {
        match &self.job {
            Some(job) if job.name == name => Some(job.doing.clone()),
            _ => self.queue.iter().any(|queued| queued == name).then(|| "waiting".into()),
        }
    }

    /// Installs a package, and what it needs first. Also an update of one that is here.
    pub fn install(&mut self, name: &str) {
        let offer = match self.offer(name).cloned() {
            Some(offer) => offer,
            None => return log(Style::Plain, "GitHub does not have this package right now."),
        };
        let mine = numbers(env!("CARGO_PKG_VERSION")).unwrap_or_default();
        if offer.program > mine {
            let text = format!(
                "{} needs version {} of the program. Update it first.",
                offer.title,
                in_words(offer.program)
            );
            return log(Style::Plain, &text);
        }
        let installed = installed(&self.home);
        for need in &offer.needs {
            let missing =
                self.offer(need).map_or(false, |needed| installed.get(need) != Some(&needed.version));
            if missing {
                self.install(need);
            }
        }
        if !self.queue.iter().any(|queued| queued == name)
            && self.job.as_ref().map_or(true, |job| job.name != name)
        {
            self.queue.push(name.into());
        }
    }

    /// Installs the new versions of all packages that are here.
    pub fn update_all(&mut self) {
        for row in self.rows().into_iter().filter(|row| row.update && row.can_get) {
            self.install(&row.name);
        }
    }

    /// Removes a package, and those that need it. One on its way stops.
    /// One that is on its way or waiting only stops, with those that need it: what is here stays.
    pub fn remove(&mut self, name: &str) {
        if self.state(name).is_some() {
            return self.cancel(name);
        }
        let installed = installed(&self.home);
        let needing: Vec<String> = self
            .offers
            .iter()
            .flatten()
            .filter(|offer| {
                offer.needs.iter().any(|need| need == name) && installed.contains_key(&offer.name)
            })
            .map(|offer| offer.name.clone())
            .collect();
        needing.iter().for_each(|other| self.remove(other));
        self.queue.retain(|queued| queued != name);
        if let Some(job) = self.job.as_ref().filter(|job| job.name == name) {
            job.stop.store(true, Ordering::Relaxed);
        }
        let folder = self.home.join(FOLDER).join(name);
        if !folder.exists() {
            return;
        }
        match patiently(|| remove(&folder)) {
            Ok(()) => log(Style::Plain, &format!("{} is removed.", self.title(name))),
            Err(e) => log(Style::Warn, &format!("{} cannot be removed: {e}", self.title(name))),
        }
    }

    fn cancel(&mut self, name: &str) {
        let needing: Vec<String> = self
            .offers
            .iter()
            .flatten()
            .filter(|offer| offer.needs.iter().any(|need| need == name) && self.state(&offer.name).is_some())
            .map(|offer| offer.name.clone())
            .collect();
        needing.iter().for_each(|other| self.cancel(other));
        self.queue.retain(|queued| queued != name);
        if let Some(job) = self.job.as_mut().filter(|job| job.name == name) {
            job.stop.store(true, Ordering::Relaxed);
            job.doing = "cancelling".into(); // until it has cleaned up
        }
        log(Style::Plain, &format!("{} is cancelled. Nothing has changed.", self.title(name)));
    }

    /// Goes on with whatever is on its way.
    pub fn step(&mut self) {
        match self.asking.as_ref().map(Receiver::try_recv) {
            Some(Ok(Ok(offers))) => {
                self.offers = Some(offers);
                self.problem = None;
                self.asking = None;
                self.tell_news();
            }
            Some(Ok(Err(problem))) => {
                self.problem = Some(format!("The list of packages cannot be read. {problem}"));
                self.asking = None;
            }
            Some(Err(TryRecvError::Disconnected)) => self.asking = None,
            _ => {}
        }
        let mut ended = None;
        if let Some(job) = &mut self.job {
            loop {
                match job.steps.try_recv() {
                    Ok(Step::Doing(_)) if job.stop.load(Ordering::Relaxed) => {}
                    Ok(Step::Doing(doing)) => job.doing = doing,
                    Ok(Step::Done(result)) => break ended = Some(result),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => break ended = Some(Err("It stopped.".into())),
                }
            }
        }
        // Only then: the job must stay while it runs, or it would go on unseen.
        if let Some((result, job)) = ended.and_then(|result| Some((result, self.job.take()?))) {
            let title = self.title(&job.name);
            match result {
                Ok(()) => log(Style::Plain, &format!("{title} is installed.")),
                Err(_) if job.stop.load(Ordering::Relaxed) => {}
                Err(problem) => log(Style::Warn, &format!("{title} is not installed. {problem}")),
            }
        }
        if self.job.is_none() && !self.queue.is_empty() {
            let name = self.queue.remove(0);
            if let Some(offer) = self.offer(&name).cloned() {
                self.job = Some(start(&self.home, offer));
            }
        }
    }

    /// Once the list is there: updates the packages if the program was just updated, or says
    /// that there are new versions, once for each.
    fn tell_news(&mut self) {
        if std::mem::take(&mut self.update_all) {
            self.update_all();
            let titles: Vec<String> = self.queue.iter().map(|name| self.title(name)).collect();
            if !titles.is_empty() {
                log(Style::Plain, &format!("Updating your packages too: {}.", titles.join(", ")));
            }
            return;
        }
        let news: Vec<Row> = self.rows().into_iter().filter(|row| row.update && row.can_get).collect();
        let news: Vec<Row> =
            news.into_iter().filter(|row| self.told.insert(format!("{} {}", row.name, row.state))).collect();
        if !news.is_empty() {
            let titles: Vec<&str> = news.iter().map(|row| row.title.as_str()).collect();
            let text = format!(
                "A new version of {} is out. {} to see the packages.",
                titles.join(", "),
                way("Click Packages", "Press P")
            );
            log(Style::Notice, &text);
        }
    }
}

/// Downloads a package and puts it in its place, in the background.
fn start(home: &Path, offer: Offer) -> Job {
    let (sender, steps) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let (home, name, halt) = (home.to_path_buf(), offer.name.clone(), stop.clone());
    std::thread::spawn(move || {
        let say = |text: String| {
            let _ = sender.send(Step::Doing(text));
        };
        let result = fetch(&home, &offer, &say, &halt);
        let _ = patiently(|| remove(&home.join(WORKPLACE)));
        let _ = sender.send(Step::Done(result));
    });
    Job { name, steps, stop, doing: "starting".into() }
}

fn fetch(home: &Path, offer: &Offer, say: &dyn Fn(String), stop: &AtomicBool) -> Result<(), String> {
    let work = home.join(WORKPLACE);
    let cannot = |e: std::io::Error| format!("Nothing can be changed in the folder of the program: {e}");
    patiently(|| remove(&work)).and_then(|_| fs::create_dir(&work)).map_err(cannot)?;
    if patch(home, offer, say, stop).is_ok() {
        return change_places(home, offer, stop);
    }
    if stop.load(Ordering::Relaxed) {
        return Err("Cancelled.".into());
    }
    patch::clear(&work, &offer.name);
    let zip = work.join(format!("{}.zip", offer.name));
    let mut file = File::create(&zip).map_err(|e| format!("The download cannot be saved: {e}"))?;
    let (mut sha, mut done, mut shown) = (Sha256::new(), 0u64, u64::MAX);
    let all = (offer.size + 500_000) / 1_000_000;
    update::download_package(&format!("{}.zip", offer.name), |bytes, _| {
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled.".into());
        }
        file.write_all(bytes).map_err(|e| format!("The download cannot be saved: {e}"))?;
        sha.add(bytes);
        done += bytes.len() as u64;
        if done / 1_000_000 != shown {
            shown = done / 1_000_000;
            let percent = (done * 100).checked_div(offer.size).unwrap_or(0).min(100);
            say(format!("downloading: {shown} of {all} MB, {percent}%"));
        }
        Ok(())
    })?;
    drop(file);
    if done != offer.size || sha.hex() != offer.sha256 {
        return Err(
            "The download does not match the list. GitHub may be changing it right now: try again later."
                .into(),
        );
    }
    put_in_place(home, offer, &zip, say, stop)
}

/// Unpacks the .zip of a package, which is in the workplace, and puts it in the place of the old one.
fn put_in_place(
    home: &Path,
    offer: &Offer,
    zip: &Path,
    say: &dyn Fn(String),
    stop: &AtomicBool,
) -> Result<(), String> {
    say("unpacking".into());
    let unfit = "The package has files in the wrong place.";
    let fits = |list: &str| install::all_inside(list, &offer.name);
    install::unpack(zip, &home.join(WORKPLACE), fits, unfit, stop)?;
    change_places(home, offer, stop)
}

/// Puts the new version together from the one that is here and what is new, if both are known.
fn patch(home: &Path, offer: &Offer, say: &dyn Fn(String), stop: &AtomicBool) -> Result<(), String> {
    let here = home.join(FOLDER).join(&offer.name);
    let list = offer.list.as_deref().filter(|_| here.is_dir()).ok_or("There is nothing to compare.")?;
    say("looking at what is new".into());
    let source = update::parts_of_package(&format!("{}.zip", offer.name))?;
    let patch = Patch {
        source: &source,
        top: &offer.name,
        here: &here,
        work: &home.join(WORKPLACE),
        fits: &|_| true,
        list: Some(list),
        stop,
    };
    let shown = std::cell::Cell::new(u64::MAX);
    patch.fetch(&|Progress { done, new, .. }| {
        if shown.replace(done / 100_000) != done / 100_000 {
            say(format!("downloading: {} of {} MB", megabytes(done), megabytes(new)));
        }
    })
}

/// Puts a package, which is unpacked in the workplace, in the place of the old one.
fn change_places(home: &Path, offer: &Offer, stop: &AtomicBool) -> Result<(), String> {
    let work = home.join(WORKPLACE);
    let new = work.join(&offer.name);
    fs::write(new.join(STAMP), format!("{}\n{}\n{}\n", offer.version, offer.title, offer.language))
        .map_err(|e| format!("The package cannot be saved: {e}"))?;
    if stop.load(Ordering::Relaxed) {
        return Err("Cancelled.".into());
    }
    let place = home.join(FOLDER).join(&offer.name);
    fs::create_dir_all(home.join(FOLDER)).map_err(|e| format!("The folder {FOLDER} cannot be made: {e}"))?;
    let old = work.join("old");
    let busy = |e: std::io::Error| {
        format!("The old version cannot be replaced. Close whatever uses it, such as an open folder. ({e})")
    };
    if place.exists() {
        patiently(|| fs::rename(&place, &old)).map_err(busy)?;
    }
    if let Err(e) = patiently(|| fs::rename(&new, &place)) {
        if old.exists() {
            let _ = patiently(|| fs::rename(&old, &place));
        }
        return Err(busy(e));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST_TEXT: &str = "# The packages\n\
        [german]\ntitle = German\nabout = The narrator in German.\nlanguage = German\nversion = a1\nsize = 2000000\n\
        sha256 = 9F86D081884C7D659A2FEAA0C55AD015A3BF4F1B2B0B822CD15D6C15B0F00A08\nprogram = 1.0.0\n\n\
        [arrivals-german]\ntitle = Arrivals in German\nlanguage = German\nversion = b2\nsize = 10\nneeds = arrivals\n\
        sha256 = 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08\nprogram = 99.0.0\n\
        [../evil]\ntitle = x\nversion = 1\nsize = 1\nsha256 = 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08\nprogram = 1.0.0\n\
        [lacking]\ntitle = no size\nversion = 1\nsha256 = 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08\nprogram = 1.0.0\n";

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("star-parable-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn reads_the_list() {
        let offers = parse(LIST_TEXT);
        assert_eq!(
            offers.iter().map(|offer| offer.name.as_str()).collect::<Vec<_>>(),
            ["german", "arrivals-german"]
        );
        assert_eq!(offers[0].sha256, "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08");
        assert_eq!((offers[0].size, offers[0].program, offers[0].needs.len()), (2_000_000, [1, 0, 0], 0));
        assert_eq!(offers[1].needs, ["arrivals"]);
    }

    #[test]
    fn packages_are_read_between_ours_and_the_players_own() {
        let home = folder("roots");
        fs::create_dir_all(home.join("packages/german")).unwrap();
        fs::create_dir_all(home.join("packages/arrivals")).unwrap();
        fs::write(home.join("packages/german/version.txt"), "a1\n").unwrap();
        fs::write(home.join("packages/readme.txt"), "").unwrap();
        let roots: Vec<String> =
            roots(&home).iter().map(|root| root.strip_prefix(&home).unwrap().display().to_string()).collect();
        assert_eq!(roots, ["alerts", "packages\\arrivals", "packages\\german", "my-alerts"]);
        let installed = installed(&home);
        assert_eq!(installed.get("german").map(String::as_str), Some("a1"));
        assert_eq!(installed.get("arrivals").map(String::as_str), Some(""));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn shows_what_is_here_and_what_is_new() {
        let home = folder("rows");
        let mut store = Store::new(home.clone(), false, Vec::new());
        fs::create_dir_all(home.join("packages/german")).unwrap();
        fs::write(home.join("packages/german/version.txt"), "old").unwrap();
        fs::create_dir_all(home.join("packages/gone")).unwrap();
        fs::write(home.join("packages/gone/version.txt"), "x\nGone for good\nGerman Legacy\n").unwrap();
        assert_eq!(store.rows().len(), 2); // nothing known from GitHub yet
        store.offers = Some(parse(LIST_TEXT));
        let rows = store.rows();
        let states: Vec<(&str, &str, bool)> =
            rows.iter().map(|row| (row.name.as_str(), row.state.as_str(), row.installed)).collect();
        assert_eq!(
            states,
            [
                ("german", "installed, update ready: 2 MB", true),
                ("arrivals-german", "needs version 99.0.0", false),
                ("gone", "installed", true),
            ]
        );
        assert_eq!(rows[2].title, "Gone for good");
        store.update_all();
        assert_eq!(store.queue, ["german"]);
        assert_eq!(store.rows()[0].state, "waiting");
        store.remove("german"); // only stops the update that waits
        assert!(store.queue.is_empty() && home.join("packages/german").exists());
        store.remove("german");
        assert!(!home.join("packages/german").exists());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn packages_are_in_groups_and_new_until_seen() {
        let home = folder("groups");
        let mut store = Store::new(home.clone(), false, Vec::new());
        assert!(!store.unseen(), "nothing is known yet");
        let package = |name: &str, language: &str, version: &str| {
            let hash = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
            format!("[{name}]\ntitle = {name}\nlanguage = {language}\nversion = {version}\nsize = 2000000\nsha256 = {hash}\nprogram = 1.0.0\n")
        };
        let old = package("legacy", "German Legacy", "1")
            + &package("german", "German", "1")
            + &package("arrivals", "English", "1");
        store.offers = Some(parse(&(old.clone() + &package("odd", "", "1"))));
        let names = |store: &Store| store.rows().into_iter().map(|row| row.name).collect::<Vec<_>>();
        assert_eq!(names(&store), ["arrivals", "german", "legacy", "odd"]);
        assert!(store.unseen() && store.rows()[0].state == "new, 2 MB");
        let seen = store.see();
        assert!(!store.unseen() && store.rows()[0].state == "new, 2 MB", "it says so until the program ends");
        // The next start, with one more package, and an update of one that is here.
        fs::create_dir_all(home.join("packages/german")).unwrap();
        fs::write(home.join("packages/german/version.txt"), "1\nGerman\nGerman\n").unwrap();
        let mut store = Store::new(home.clone(), false, seen);
        store.offers = Some(parse(&old));
        assert!(!store.unseen() && store.rows()[0].state == "2 MB");
        store.offers = Some(parse(&(old.clone() + &package("french", "French", "1"))));
        assert!(store.unseen());
        store.see();
        store.offers =
            Some(parse(&old.replace("language = German\nversion = 1", "language = German\nversion = 2")));
        assert!(store.unseen(), "an update");
        store.see();
        assert!(!store.unseen());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_package_takes_the_place_of_the_old_one() {
        let home = folder("place");
        let work = home.join(WORKPLACE);
        fs::create_dir_all(work.join("made/german/fuel/narrator-german")).unwrap();
        fs::write(work.join("made/german/fuel/narrator-german/low_1.wav"), "new").unwrap();
        fs::create_dir_all(home.join("packages/german/gone")).unwrap();
        fs::write(home.join("packages/german/gone/old.wav"), "old").unwrap();
        let windows = std::env::var_os("SystemRoot").unwrap();
        let tar = Path::new(&windows).join("System32\\tar.exe");
        let zip = work.join("german.zip");
        let made = std::process::Command::new(tar)
            .args(["-a", "-cf"])
            .arg(&zip)
            .args(["-C", &work.join("made").display().to_string(), "german"])
            .status()
            .unwrap();
        assert!(made.success());
        let mut offer = parse(LIST_TEXT).remove(0);
        offer.version = "b7".into();
        let stop = AtomicBool::new(false);
        put_in_place(&home, &offer, &zip, &|_| {}, &stop).unwrap();
        assert_eq!(
            fs::read_to_string(home.join("packages/german/fuel/narrator-german/low_1.wav")).unwrap(),
            "new"
        );
        assert!(!home.join("packages/german/gone").exists());
        assert_eq!(installed(&home)["german"], "b7");
        assert_eq!(stamp(&home.join("packages/german")).language, "German");
        // A package with files outside its folder never gets that far.
        offer.name = "arrivals".into();
        let problem = put_in_place(&home, &offer, &zip, &|_| {}, &stop).err().unwrap();
        assert_eq!(problem, "The package has files in the wrong place.");
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_download_stays_in_view_until_it_ends() {
        let home = folder("job");
        let mut store = Store::new(home.clone(), false, Vec::new());
        store.offers = Some(parse(LIST_TEXT));
        fs::create_dir_all(home.join("packages/german")).unwrap();
        fs::write(home.join("packages/german/version.txt"), "old").unwrap();
        let (sender, steps) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        store.job = Some(Job { name: "german".into(), steps, stop: stop.clone(), doing: "starting".into() });
        store.step();
        store.step();
        assert!(store.job.is_some(), "the job went away while it ran");
        sender.send(Step::Doing("downloading: 1 of 2 MB, 50%".into())).unwrap();
        store.step();
        let row = store.rows().remove(0);
        assert_eq!(
            (row.state.as_str(), row.busy, row.installed),
            ("downloading: 1 of 2 MB, 50%", true, true)
        );
        assert!(store.note().ends_with("downloading: 1 of 2 MB, 50%"));
        // Unticking it now only stops the update: the version that is here stays.
        store.remove("german");
        assert!(stop.load(Ordering::Relaxed) && home.join("packages/german").exists());
        assert_eq!(store.rows()[0].state, "cancelling");
        sender.send(Step::Done(Err("Cancelled.".into()))).unwrap();
        store.step();
        assert!(store.job.is_none() && !store.rows()[0].busy);
        fs::remove_dir_all(&home).unwrap();
    }

    /// Downloads from GitHub, so only on request: cargo test real_download -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_download() {
        let home = folder("real");
        let mut store = Store::new(home.clone(), false, Vec::new());
        store.look();
        let start = Instant::now();
        while store.offers.is_none() && start.elapsed() < Duration::from_secs(30) {
            store.step();
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(store.offers.is_some(), "{:?}", store.problem);
        store.install("arrivals-german"); // needs arrivals, which comes first
        let mut seen: Vec<(String, String, bool)> = Vec::new();
        while (store.job.is_some() || !store.queue.is_empty()) && start.elapsed() < Duration::from_secs(600) {
            store.step();
            for row in store.rows().into_iter().filter(|row| row.name.starts_with("arrivals")) {
                let now = (row.name.clone(), row.state.clone(), row.busy);
                if seen.iter().rev().find(|(name, ..)| *name == row.name) != Some(&now) {
                    println!(
                        "{:7.2}s  {:16} {:32} busy {}",
                        start.elapsed().as_secs_f64(),
                        now.0,
                        now.1,
                        now.2
                    );
                    seen.push(now);
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let rows = store.rows();
        assert!(rows
            .iter()
            .filter(|row| row.name.starts_with("arrivals"))
            .all(|row| row.installed && !row.busy));
        assert!(seen
            .iter()
            .any(|(name, state, busy)| name == "arrivals" && state.starts_with("downloading") && *busy));
        assert!(crate::alerts::load(&roots(&home)).1.is_empty());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn files_must_stay_in_their_folder() {
        assert!(install::all_inside("german/\ngerman/fuel/narrator-german/a.wav\n", "german"));
        assert!(!install::all_inside("german/a.wav\nother/b.wav\n", "german"));
        assert!(!install::all_inside("german/../../evil.exe\n", "german"));
        assert!(!install::all_inside("german/C:/evil.exe\n", "german"));
    }
}
