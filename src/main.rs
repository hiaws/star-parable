//! Speaks up when something happens in Star Citizen. What, when and how is up to the
//! alerts: folders with an alert.ini and sounds. See docs/making-alerts.md.
//!
//! It only speaks. CIG's developer terms do not allow telemetry to trigger a
//! gameplay action, so nothing in here can press a key or send the game a command.
//!
//! Where to look:
//!   main.rs       finds the game, follows it, handles keys and options
//!   alerts.rs     reads the alert files
//!   condition.rs  conditions in them, such as: helmet is on and oxygen < 90
//!   engine.rs     decides when which alert speaks
//!   voice.rs      which sound to play
//!   wav.rs        checks .wav files and changes their volume
//!   facts.rs      what we know about the game right now
//!   telemetry.rs  the facts from the game's telemetry
//!   gamelog.rs    what happens in Game.log, and whether the helmet is on
//!   contracts.rs  which contracts the player takes most often
//!   visits.rs     how the player got into the game, and whether it crashed
//!   arrivals.rs   which place the pilot arrived at, and where a jump tunnel leads
//!   screen.rs     tells the window what there is to show, or shows it in a console
//!   window.rs     the window: the story, the alerts and the console
//!   controls.rs   what the window is made of: buttons, lists and text of Windows
//!   settings.rs   what the program remembers
//!   journal.rs    the log that tells why an alert spoke or stayed quiet
//!   report.rs     a report of what went wrong, and what the alerts say to it now
//!   profile.rs    the passphrase, from the game's own settings
//!   update.rs     whether there is a new release, and its download
//!   install.rs    puts a new version in the place of this one
//!   patch.rs      downloads only what is new in a version or package
//!   store.rs      packages: more languages and add-ons, from GitHub
//!   sha256.rs     checks that a package arrived whole
//!   smoke.rs      tests that make every rule of every alert speak
//!   http2.rs      the connection to the game, only ever to 127.0.0.1
//!   hpack.rs      a part of HTTP/2
//!   win.rs        every other call to Windows
//!
//! Only controls.rs and win.rs have `unsafe` code.

#![deny(unsafe_code)]
#![allow(non_snake_case)] // the program is called StarParable
#![cfg_attr(not(test), windows_subsystem = "windows")] // no console, unless somebody wants one

mod alerts;
mod arrivals;
mod changes;
mod condition;
mod contracts;
mod controls;
mod engine;
mod facts;
mod gamelog;
mod hpack;
mod http2;
mod install;
mod journal;
mod patch;
mod profile;
mod report;
mod screen;
mod settings;
mod sha256;
#[cfg(test)]
mod smoke;
mod store;
mod telemetry;
mod update;
mod visits;
mod voice;
mod wav;
mod win;
mod window;

use alerts::{Alert, File, Moment};
use arrivals::Arrivals;
use changes::Changes;
use contracts::Contracts;
use engine::{Engine, Name};
use facts::Facts;
use gamelog::{EventLog, HelmetLog, News};
use http2::{Status, Stream};
use report::Report;
use screen::{log, Known, Order, Panel, Row, RuleRow, Style, Told, Trigger};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use store::Store;
use update::Updater;
use visits::Visits;
use voice::{Heard, Voice};

const MENU: &str = "Options > Comms, FOIP, VR & Head Tracking, at the end of the list";
const RETRY: Duration = Duration::from_secs(5);
const SILENCE: Duration = Duration::from_secs(5); // the game normally sends about 20 messages a second
const READ_LOG: f64 = 0.5; // seconds between looks at Game.log
const READ_ALERTS: f64 = 2.0; // and at the files of the alerts
const VOLUME_STEP: u8 = 5;
const DEFAULT_VOICE: &str = "narrator";

const NO_LOG: &str = "Game.log was not found, so your helmet and everything else in it is unknown: you will \
                      hear warnings in bad air even with the helmet on. Use --log to say where the file is.";

const EDIT: &str =
    "Alerts are edited in the window, so start the program without --console. What you change there is \
                    in %LOCALAPPDATA%\\StarParable\\changes.txt.";

/// Where a report of a problem goes, if the player wants to send it.
const ISSUE: &str = "https://github.com/hiaws/star-parable/issues/new?template=bug.yml";
const LOG_BEFORE: u64 = 100_000; // bytes of the log that go into a report: about the last half hour

/// The name with the version, which a bug report needs.
const NAME: &str = concat!("The Star Parable ", env!("CARGO_PKG_VERSION"));

const HELP: &str = "\
Spoken alerts for Star Citizen. Unofficial fan project.

  StarParable.exe [options]

  --volume 0-100   volume for this run (default: the last one you set, or 50)
  --language NAME  language for this run, such as german (default: the last one you chose)
  --debug          record a report from the start, for a problem that begins right away
  --replay FILE    show what the alerts say to a report, then and now, and exit
  --updates on/off look for a new release every 15 minutes, or never again (default: on)
  --test           play every sound once and exit
  --filter TEXT    with --test: only the sounds with this in their name
  --check          check the files of all alerts and exit
  --facts          list everything an alert can use and exit
  --console        use a console instead of the window. If its output goes to a file, that gets the log
  --port NUMBER    telemetry port (default: found by itself)
  --log FILE       path to Game.log (default: found by itself)
  --help           show this

In its window, press the left Alt key to see the key of each button, such as Alt+B. In a console, use the keys
below. It remembers what you change:

  + and -   change the volume
  A         switch groups of alerts on or off
  V         change the language, if there is more than one
  T         play a random sound
  B         block the last alert: it stays off until you switch it on again
  U         switch all blocked alerts on again
  I         show everything known right now
  L         open the log, which tells why an alert spoke or stayed quiet
  R         record a report of a problem: once to begin, and once more when it has happened again
  N         open the download page, if there is a new release
  P         packages: more languages and add-ons, to install or remove
  W         watch for updates every 15 minutes, or stop

Put your own sounds and alerts in the my-alerts folder. The guides are in the docs folder.";

#[derive(Default)]
struct Options {
    console: bool,
    test: bool,
    check: bool,
    facts: bool,
    debug: bool,
    replay: Option<PathBuf>,
    volume: Option<u8>,
    voice: Option<String>,
    filter: Option<String>,
    port: Option<u16>,
    log: Option<PathBuf>,
    updates: Option<bool>,
    game_exe: String,
}

fn parse_options(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options = Options { game_exe: "StarCitizen.exe".into(), ..Options::default() };
    while let Some(arg) = args.next() {
        let (name, attached) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (arg.as_str(), None),
        };
        let mut value = || attached.clone().or_else(|| args.next()).ok_or(format!("{name} needs a value."));
        match name {
            "--help" | "-h" | "/?" => return Ok(None),
            "--console" => options.console = true,
            "--test" => options.test = true,
            "--check" => options.check = true,
            "--facts" => options.facts = true,
            "--debug" => options.debug = true,
            "--replay" => options.replay = Some(value()?.into()),
            "--volume" => {
                let volume = settings::parse_volume(&value()?);
                options.volume = Some(volume.ok_or("--volume needs a number from 0 to 100.")?);
            }
            "--language" | "--voice" => options.voice = Some(value()?),
            "--filter" => options.filter = Some(value()?),
            "--port" => {
                let port = value()?.parse().ok().filter(|port| *port > 0);
                options.port = Some(port.ok_or("--port needs a number from 1 to 65535.")?);
            }
            "--log" => options.log = Some(value()?.into()),
            "--updates" => {
                options.updates = Some(match value()?.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err("--updates needs on or off.".into()),
                });
            }
            "--game-exe" => options.game_exe = value()?, // for tests
            _ => return Err(format!("Unknown option: {arg}")),
        }
    }
    Ok(Some(options))
}

/// Where the game is.
struct Place {
    pid: Option<u32>,
    port: u16,
    log: Option<PathBuf>,
    /// The one with Game.log and the game's settings in it, such as ...\StarCitizen\LIVE.
    folder: Option<PathBuf>,
}

impl Place {
    fn new(game: Option<win::Game>, port: u16, chosen_log: Option<PathBuf>) -> Place {
        let (pid, own_log) = game.map_or((None, None), |game| (Some(game.pid), game.log));
        let folder = own_log.as_ref().or(chosen_log.as_ref()).and_then(|log| log.parent());
        Place { pid, port, folder: folder.map(PathBuf::from), log: chosen_log.or(own_log) }
    }
}

/// What the player is typing.
enum Typing {
    Alert,
    Package,
}

impl Typing {
    fn question(&self) -> &'static str {
        match self {
            Typing::Alert => "Number of a group to switch on or off (just Enter for none): ",
            Typing::Package => "Number of a package to install, update or remove (just Enter for none): ",
        }
    }
}

struct App {
    options: Options,
    home: PathBuf, // the folder of the program
    files: Vec<File>,
    changes: Changes, // what the player changed in the alerts
    changes_file: Option<File>,
    unsaved: bool, // they could not be written yet
    alerts: Vec<Alert>,
    engine: Engine, // remembers the whole session, also when the game restarts
    facts: Facts,
    moments: Vec<Moment>, // what happened since the last step
    voice: Voice,
    volume: u8,
    source: Option<(Option<u32>, Option<PathBuf>)>, // the game whose log we read
    events: EventLog,
    helmet: HelmetLog,
    contracts: Contracts,
    visits: Visits,
    arrivals: Arrivals,
    crashed: bool, // whether the log that we follow says so
    player: String,
    start: Instant,
    next_log_check: f64,
    next_file_check: f64,
    shown: Vec<String>, // the facts of each alert that we printed last
    said: String,
    seen: bool,                                   // we were connected before
    lost: bool,                                   // we were connected to the game that still runs
    connected: bool,                              // we are right now
    typing: Option<(Typing, String)>,             // what the player has typed so far
    triggers: HashMap<String, (String, Trigger)>, // when each group last spoke, and which rule it was
    updater: Updater,
    store: Store,
    broken: Option<String>,   // an alert that does not work
    no_log: bool,             // Game.log is not where it should be
    question: Option<String>, // why we need a passphrase, if we do
    answer: Option<String>,   // the one that the player typed into the window
    next_facts: f64,
    watcher: journal::Watcher,
    report: Option<(Report, PathBuf)>, // while the player records what goes wrong
}

impl App {
    fn new(options: Options, home: PathBuf) -> App {
        let chosen = options.voice.clone().or_else(settings::voice).unwrap_or(DEFAULT_VOICE.into());
        let updater =
            Updater::new(home.clone(), options.updates.unwrap_or_else(settings::updates), !options.test);
        let mut app = App {
            voice: Voice::new(home.join("my-alerts"), &chosen),
            volume: options.volume.unwrap_or_else(settings::volume),
            options,
            store: Store::new(home.clone(), false, settings::seen_packages()),
            home,
            files: Vec::new(),
            changes: Changes::default(),
            changes_file: None,
            unsaved: false,
            alerts: Vec::new(),
            engine: Engine::default(),
            facts: Facts::default(),
            moments: Vec::new(),
            source: None,
            events: EventLog::new(None),
            helmet: HelmetLog::new(None),
            contracts: Contracts::default(),
            visits: Visits::default(),
            arrivals: Arrivals::default(),
            crashed: false,
            player: String::new(),
            start: Instant::now(),
            next_log_check: 0.0,
            next_file_check: 0.0,
            shown: Vec::new(),
            said: String::new(),
            seen: false,
            lost: false,
            connected: false,
            typing: None,
            triggers: HashMap::new(),
            updater,
            broken: None,
            no_log: false,
            question: None,
            answer: None,
            next_facts: 0.0,
            watcher: journal::Watcher::default(),
            report: None,
        };
        app.load_alerts();
        app
    }

    /// Reads the alerts and their sounds, if any file was added, changed or removed.
    /// True if so.
    fn load_alerts(&mut self) -> bool {
        let roots = store::roots(&self.home);
        let files = alerts::files(&roots);
        if files == self.files {
            if self.changes_file != settings::changes_file().and_then(alerts::file) {
                self.load_changes(); // the player edited it
            } else if self.unsaved && self.write_changes().is_ok() {
                log(Style::Plain, "Your changes to alerts are saved now.");
            }
            return false;
        }
        self.files = files;
        let (alerts, problems) = alerts::load(&roots);
        self.alerts = alerts;
        let switched = settings::switched();
        for alert in &mut self.alerts {
            alert.on = switched.get(&alert.id).copied().unwrap_or(alert.on);
        }
        for (id, rule) in switched.iter().filter(|(_, on)| !**on).filter_map(|(name, _)| name.split_once('/'))
        {
            self.engine.block(&(id.into(), rule.into()));
        }
        let problems = problems.iter().map(|problem| format!("This alert does not work. {problem}"));
        let problems: Vec<String> = problems.collect();
        problems.iter().for_each(|problem| log(Style::Warn, problem));
        self.broken = problems.into_iter().next();
        self.load_changes();
        self.voice.load(&self.alerts);
        self.watcher.restart(&self.alerts);
        self.shown.clear();
        true
    }

    /// Reads what the player changed in the alerts, and puts it on top of them.
    fn load_changes(&mut self) {
        self.changes_file = settings::changes_file().and_then(alerts::file);
        match settings::changes() {
            Ok(text) => {
                self.changes = Changes::parse(&text);
                self.unsaved = false; // what is in the file counts
            }
            Err(problem) => log(Style::Warn, &format!("Your changes to alerts cannot be read. {problem}")),
        }
        self.apply_changes();
    }

    fn apply_changes(&mut self) {
        let trouble = self.changes.apply(&mut self.alerts);
        for removed in &trouble.removed {
            let why = "This alert works differently now, so your change no longer fits and is gone";
            log(Style::Notice, &format!("{why}. {removed}."));
        }
        for wrong in &trouble.wrong {
            log(Style::Warn, &format!("One of your changes to alerts does not work. {wrong}"));
        }
        if !trouble.removed.is_empty() {
            self.save_changes();
        }
        if let Some((report, _)) = &mut self.report {
            report.changes(&self.alerts);
        }
    }

    fn save_changes(&mut self) {
        saved(self.write_changes());
    }

    fn write_changes(&mut self) -> Result<(), String> {
        // What cannot be read must not be written over.
        let done = settings::changes().and_then(|_| settings::save_changes(&self.changes.text()));
        self.unsaved = done.is_err();
        self.changes_file = settings::changes_file().and_then(alerts::file); // no reason to read it again
        done
    }

    /// Changes something in a rule, or puts it back to the default. It counts at once.
    fn edit(&mut self, (id, rule): &Name, key: &str, value: Option<&str>) {
        self.refresh_changes();
        let find = |app: &App| {
            let alert = app.alerts.iter().find(|alert| alert.id == *id)?;
            let setting = alert.settings.iter().find(|s| s.rule == *rule && s.key == key)?;
            Some((alert.title.clone(), setting.clone()))
        };
        let alert = self.alerts.iter().find(|alert| alert.id == *id);
        let done = alert.map(|alert| self.changes.set(alert, rule, key, value));
        if let Some(Err(problem)) = done {
            return log(Style::Warn, &format!("Not changed. {problem}"));
        }
        self.apply_changes();
        self.save_changes();
        if let Some((title, changes::Setting { label, value, default, .. })) = find(self) {
            let (value, default) = (changes::shown(key, &value), changes::shown(key, &default));
            let instead = if value == default { " again".into() } else { format!(" instead of {default}") };
            log(Style::Plain, &format!("{title} [{rule}], {label}: {value}{instead}."));
        }
    }

    /// Puts everything in an alert back to the default.
    fn defaults(&mut self, id: &str) {
        self.refresh_changes();
        self.changes.forget(id);
        self.apply_changes();
        self.save_changes();
        let off: Vec<Name> = self.engine.blocked().iter().filter(|(alert, _)| alert == id).cloned().collect();
        off.iter().for_each(|name| self.switch_rule(name, true));
        log(Style::Plain, &format!("{} is as it came again.", self.title(id)));
    }

    /// The player may have edited the file a moment ago: that must not get lost.
    fn refresh_changes(&mut self) {
        if self.changes_file != settings::changes_file().and_then(alerts::file) {
            self.load_changes();
        }
    }

    fn describe_alerts(&self) -> String {
        let on: Vec<&str> = self.alerts.iter().filter(|alert| alert.on).map(|a| a.title.as_str()).collect();
        let on = if on.is_empty() { "none".into() } else { on.join(", ") };
        format!("Groups of alerts: {on} ({} in all, press A to change).", self.alerts.len())
    }

    /// Says which alerts and sounds there are. The alerts are also in the panel.
    fn describe(&self) {
        if !screen::has_panel() {
            println!("{}", self.describe_alerts());
        }
        log(Style::Plain, &self.voice.describe());
    }

    /// Brings the panel below the log up to date.
    fn show_panel(&mut self) {
        if !screen::has_panel() {
            return;
        }
        let now = self.start.elapsed().as_secs_f64();
        if screen::has_window() && now >= self.next_facts {
            self.next_facts = now + READ_LOG;
            screen::show_facts(self.known());
        }
        let speaking = self.voice.speaking(&self.alerts).and_then(|speaking| speaking.rule);
        let row = |(number, alert): (usize, &Alert)| {
            let rules = alert.rules.iter().filter(|rule| !rule.silent).map(|rule| RuleRow {
                name: rule.name.clone(),
                title: rule.title.clone(),
                on: !self.engine.is_blocked(alert, rule),
            });
            Row {
                id: alert.id.clone(),
                title: alert.title.clone(),
                about: alert.about.clone(),
                on: alert.on,
                rules: rules.collect(),
                last: self.triggers.get(&alert.id).map(|(_, last)| last.clone()),
                settings: alert.settings.clone(),
                speaking: speaking.map_or(false, |(alert, _)| alert == number),
            }
        };
        screen::show(&Panel {
            rows: self.alerts.iter().enumerate().map(row).collect(),
            connected: self.connected,
            recording: self.report.is_some(),
            volume: self.volume,
            choice: self.voice.choice(),
            voices: self.voice.titles(),
            voice: self.voice.chosen(),
            updates: self.updater.watches(),
            new_version: self.updater.version().map(String::from),
            update: self.updater.notice(),
            packages: self.store.rows(),
            unseen: self.store.unseen(),
            store: self.store.note(),
            problem: self.broken.clone().or_else(|| self.no_log.then(|| NO_LOG.into())),
            passphrase: self.question.clone(),
            typing: self.typing.as_ref().map(|(what, text)| format!("{}{text}", what.question())),
        });
    }

    /// Says how things are, unless that was also the last message.
    fn tell(&mut self, message: &str) {
        if message != self.said {
            screen::stage(message);
            self.said = message.to_string();
        }
    }

    /// Does what the player wants, by key or in the window.
    fn handle_orders(&mut self) {
        while let Some(order) = screen::order() {
            match order {
                Order::Key(key) => match self.typing.take() {
                    Some((what, text)) => self.type_key(what, text, key),
                    None => self.handle_key(key),
                },
                Order::Instead => self.updater.instead(),
                Order::Install(file) => self.updater.take(file),
                Order::Package(name, true) => self.store.install(&name),
                Order::Package(name, false) => self.store.remove(&name),
                Order::UpdatePackages => self.store.update_all(),
                Order::SeenPackages => saved(settings::save_seen_packages(&self.store.see())),
                Order::Volume(volume) => self.set_volume(volume),
                Order::Language(title) => {
                    let voice = self.voice.change_to(&title).map(String::from);
                    self.changed_voice(voice);
                }
                Order::Switch(id, on) => self.switch(&id, on),
                Order::Edit(name, key, value) => self.edit(&name, &key, value.as_deref()),
                Order::Defaults(id) => self.defaults(&id),
                Order::SwitchRule(name, on) => {
                    self.switch_rule(&name, on);
                    let state = if on { "on" } else { "off" };
                    log(Style::Plain, &format!("{} is now {state}.", self.full_title(&name)));
                }
                Order::Again(file, text) => self.voice.again(&file, &text, self.volume),
                Order::Passphrase(value) => self.answer = Some(value),
            }
        }
        self.show_panel();
    }

    fn set_volume(&mut self, volume: u8) {
        self.volume = volume.min(100);
        if !screen::has_panel() {
            println!("Volume {}%{}", self.volume, if self.volume == 0 { " (silent)" } else { "" });
        }
        saved(settings::save_volume(self.volume));
    }

    fn changed_voice(&mut self, voice: Option<String>) {
        match voice {
            Some(voice) => {
                log(Style::Plain, &self.voice.describe());
                saved(settings::save_voice(&voice));
            }
            None => log(Style::Plain, "There is no other language or voice."),
        }
    }

    /// The title of an alert.
    fn title(&self, id: &str) -> String {
        self.alerts.iter().find(|alert| alert.id == id).map_or(id, |alert| &alert.title).into()
    }

    /// The title of a rule, with the one of its alert in front.
    fn full_title(&self, (id, rule): &Name) -> String {
        let alert = self.alerts.iter().find(|alert| alert.id == *id);
        let known = alert.and_then(|alert| alert.rules.iter().find(|known| known.name == *rule));
        format!("{}: {}", self.title(id), known.map_or(rule.as_str(), |rule| rule.title.as_str()))
    }

    /// Switches a rule on or off, and remembers that.
    fn switch_rule(&mut self, name: &Name, on: bool) {
        match on {
            true => {
                self.engine.unblock(name);
            }
            false => {
                self.engine.block(name);
                self.voice.stop(name);
                if self.triggers.get(&name.0).map_or(false, |(rule, _)| *rule == name.1) {
                    self.triggers.remove(&name.0); // so that its group says that it is off
                }
            }
        }
        let (mut switched, key) = (settings::switched(), format!("{}/{}", name.0, name.1));
        match on {
            true => switched.remove(&key),
            false => switched.insert(key, false),
        };
        saved(settings::save_switched(&switched));
    }

    fn handle_key(&mut self, key: char) {
        match key.to_ascii_lowercase() {
            '+' | '=' => self.set_volume(self.volume + VOLUME_STEP),
            '-' | '_' => self.set_volume(self.volume.saturating_sub(VOLUME_STEP)),
            't' => {
                if let Some(Heard { file, words }) = self.voice.sample(self.volume) {
                    let words = words.unwrap_or_else(|| file.clone());
                    screen::tell(Told { time: win::clock(), words, style: Style::Dim, file, by: None });
                }
            }
            'a' => {
                log(Style::Plain, "");
                for (number, alert) in self.alerts.iter().enumerate() {
                    let on = if alert.on { "on " } else { "off" };
                    log(Style::Plain, &format!("{:3}  {on}  {}: {}", number + 1, alert.title, alert.about));
                    for rule in alert.rules.iter().filter(|rule| self.engine.is_blocked(alert, rule)) {
                        log(
                            Style::Plain,
                            &format!("          {} is off. Press U to switch it on again.", rule.title),
                        );
                    }
                }
                self.ask(Typing::Alert);
            }
            'v' => {
                let voice = self.voice.next_voice().map(String::from);
                self.changed_voice(voice);
            }
            'b' => match self.engine.block_last() {
                Some(name) => {
                    self.switch_rule(&name, false);
                    let how = screen::way("Switch it on again under Edit alerts", "Press U to undo");
                    screen::stage(&format!("{} is off from now on. {how}.", self.full_title(&name)));
                }
                None => screen::stage("There is nothing to block: no alert has spoken since."),
            },
            'u' => {
                let off: Vec<Name> = self.engine.blocked().iter().cloned().collect();
                off.iter().for_each(|name| self.switch_rule(name, true));
                log(
                    Style::Plain,
                    if off.is_empty() { "Nothing is blocked." } else { "All blocked alerts are on again." },
                );
            }
            'i' => self.show_facts(),
            'e' => log(Style::Plain, EDIT), // the window has an editor
            'l' => match settings::log_file().filter(|path| path.exists()) {
                Some(path) if win::open_page(&path.to_string_lossy()) => {}
                _ => log(Style::Warn, "The log cannot be opened."),
            },
            'r' => match self.report.is_some() {
                true => self.finish_report(true),
                false => self.record(),
            },
            'n' => self.updater.press(),
            'p' => {
                self.store.look();
                if !screen::has_window() {
                    self.list_packages();
                }
            }
            'w' => {
                let on = self.updater.switch();
                saved(settings::save_updates(on));
                let text = match on {
                    true => {
                        "Watching for updates: it asks GitHub for the latest version now, and every 15 minutes."
                    }
                    false => {
                        "No longer watching for updates. A new version can still be dropped on the window."
                    }
                };
                log(Style::Plain, text);
            }
            '\u{3}' => win::quit(), // Ctrl+C
            _ => {}
        }
    }

    /// Begins a report of what goes wrong. See report.rs.
    fn record(&mut self) {
        let name = format!("report-{}-{}.txt", win::date(), win::clock().replace(':', ""));
        let path = match settings::reports() {
            Some(folder) => folder.join(name),
            None => return log(Style::Warn, "Windows does not say where to keep reports."),
        };
        let file = std::fs::create_dir_all(path.parent().unwrap_or(&self.home))
            .and_then(|_| std::fs::File::create(&path));
        let file = match file {
            Ok(file) => file,
            Err(e) => return log(Style::Warn, &format!("The report cannot be written. {e}")),
        };
        let file = Box::new(std::io::BufWriter::new(file));
        let mut report = Report::new(file, NAME, &format!("{} {}", win::date(), win::clock()));
        report.hide(&self.player, "(player)");
        if let Some(home) = std::env::var_os("USERPROFILE") {
            report.hide(&home.to_string_lossy(), "%USERPROFILE%");
        }
        report.comment(&format!("\nvoice {}, volume {}%", self.voice.chosen(), self.volume));
        report.comment(&format!("\nThe end of the log before it began:\n\n{}", journal::end(LOG_BEFORE)));
        for alert in &self.alerts {
            let file =
                alert.folders.iter().rev().map(|folder| folder.join(alerts::FILE)).find(|f| f.is_file());
            let text = file.and_then(|file| std::fs::read(file).ok()).unwrap_or_default();
            report.alert(&alert.id, String::from_utf8_lossy(&text).trim_start_matches('\u{feff}'));
        }
        report.changes(&self.alerts);
        self.report = Some((report, path));
        journal::copy(true);
        let how = screen::way("click Finish recording", "press R once more");
        let text = "Recording a problem. Let it happen again, then";
        log(Style::Notice, &format!("{text} {how}. The recording stays on this PC."));
    }

    /// Ends the report, and shows where it is, unless that would come out of nowhere.
    fn finish_report(&mut self, show: bool) {
        self.write_copies();
        journal::copy(false);
        if let Some((report, path)) = self.report.take() {
            drop(report); // so that all of it is in the file
                          // Not in the log, because the path has the name of the Windows user in it.
            screen::log_here(
                Style::Notice,
                &format!(
                    "{} It is {}. Read through it, then attach it to an issue at {ISSUE} and say \
                     what you expected to hear.",
                    if show { "The report is finished." } else { "The report is full, so it ends here." },
                    path.display()
                ),
            );
            if !show {
                return;
            }
            let folder = path.parent().map_or(false, |folder| win::open_page(&folder.to_string_lossy()));
            if !folder || !win::open_page(ISSUE) {
                log(Style::Warn, "Windows could not open the folder and that page.");
            }
        }
    }

    /// What the log got since the last time.
    fn write_copies(&mut self) {
        if let Some((report, _)) = &mut self.report {
            report.hide(&self.player, "(player)");
            journal::copied().iter().for_each(|line| report.comment(line));
        }
    }

    fn ask(&mut self, what: Typing) {
        screen::echo(what.question());
        self.typing = Some((what, String::new()));
    }

    /// One more key of an answer. It must not wait for the next one: alerts go on.
    fn type_key(&mut self, what: Typing, mut text: String, key: char) {
        match key {
            '\r' | '\n' => {
                screen::echo("\n");
                return match what {
                    Typing::Alert => self.switch_number(text.trim()),
                    Typing::Package => self.package_number(text.trim()),
                };
            }
            // Esc
            '\u{1b}' => {
                screen::echo("\n");
                return log(Style::Plain, "Not changed.");
            }
            '\u{3}' => win::quit(), // Ctrl+C
            '\u{8}' => {
                if text.pop().is_some() {
                    screen::echo("\u{8} \u{8}");
                }
            }
            key if !key.is_control() => {
                text.push(key);
                screen::echo(&key.to_string());
            }
            _ => {}
        }
        self.typing = Some((what, text));
    }

    fn switch_number(&mut self, number: &str) {
        if number.is_empty() {
            return log(Style::Plain, "Not changed.");
        }
        let index = number.parse::<usize>().ok().and_then(|number| number.checked_sub(1));
        match index.and_then(|index| self.alerts.get(index)).map(|alert| (alert.id.clone(), !alert.on)) {
            Some((id, on)) => self.switch(&id, on),
            None => log(Style::Plain, "There is no group with this number."),
        }
    }

    /// In a console: the packages, to choose one by its number.
    fn list_packages(&mut self) {
        log(Style::Plain, "");
        let rows = self.store.rows();
        for (number, row) in rows.iter().enumerate() {
            log(Style::Plain, &format!("{:3}  {} ({}): {}", number + 1, row.title, row.state, row.about));
        }
        log(Style::Plain, &self.store.note());
        if !rows.is_empty() {
            self.ask(Typing::Package);
        }
    }

    /// Installs the package with this number, or its update, or removes it.
    fn package_number(&mut self, number: &str) {
        if number.is_empty() {
            return log(Style::Plain, "Not changed.");
        }
        let rows = self.store.rows();
        let index = number.parse::<usize>().ok().and_then(|number| number.checked_sub(1));
        match index.and_then(|index| rows.get(index)) {
            Some(row) if row.installed && !row.update => self.store.remove(&row.name),
            Some(row) => self.store.install(&row.name),
            None => log(Style::Plain, "There is no package with this number."),
        }
    }

    /// Switches an alert on or off, and remembers that.
    fn switch(&mut self, id: &str, on: bool) {
        if let Some(alert) = self.alerts.iter_mut().find(|alert| alert.id == id && alert.on != on) {
            alert.on = on;
            log(Style::Plain, &format!("{} is now {}.", alert.title, if on { "on" } else { "off" }));
            let mut switched = settings::switched();
            switched.insert(alert.id.clone(), on);
            saved(settings::save_switched(&switched));
        }
    }

    /// Everything that alerts can use, and what it is right now.
    fn known(&self) -> Vec<Known> {
        let built_in = facts::built_in().into_iter().map(|(name, _, about)| (name.into(), about.into()));
        let own = self.alerts.iter().flat_map(|alert| {
            let about = format!("From the alert \"{}\"", alert.title);
            alert.remembered.iter().map(move |own| (own.fact.clone(), about.clone()))
        });
        let known = |(name, about): (String, String)| {
            let value = self.facts.get(&name).is_some().then(|| self.facts.text(&name));
            Known { name, value, about }
        };
        built_in.chain(own).map(known).collect()
    }

    fn show_facts(&self) {
        // Not for the file, which has its own lists without the balance.
        screen::log_here(Style::Plain, "\nKnown right now:");
        let mut unknown = Vec::new();
        for Known { name, value, .. } in self.known() {
            match value {
                Some(value) => screen::log_here(Style::Plain, &format!("  {name:20} {value}")),
                None => unknown.push(name),
            }
        }
        screen::log_here(Style::Plain, &format!("Unknown: {}", unknown.join(", ")));
    }

    /// Looks at the log and the files if it is time, and lets the alerts speak.
    fn step(&mut self) {
        self.updater.step(self.voice.speaking(&self.alerts).is_none());
        self.store.step();
        let now = self.start.elapsed().as_secs_f64();
        if now >= self.next_file_check {
            self.next_file_check = now + READ_ALERTS;
            if self.load_alerts() {
                self.describe();
            }
        }
        self.check_log();
        let speaking = self.voice.speaking(&self.alerts);
        let moments = std::mem::take(&mut self.moments);
        self.watcher.look(&self.alerts, &self.facts, &moments).iter().for_each(|line| journal::note(line));
        self.write_copies();
        if self.report.as_ref().map_or(false, |(report, _)| report.is_full()) {
            self.finish_report(false);
        }
        if let Some((report, _)) = &mut self.report {
            let left = speaking.map(|speaking| (speaking, self.voice.left()));
            report.step(now, &self.alerts, &self.facts, &moments, &self.engine, left);
        }
        let call = self.engine.tick(&self.alerts, &self.facts, &moments, now, speaking);
        for (alert, rule) in self.engine.let_go() {
            journal::note(&format!("  rule {alert}/{rule} stays quiet: too soon after the last time"));
        }
        if let Some(call) = call {
            let alert = &self.alerts[call.alert];
            let rule = &alert.rules[call.rule];
            let text = rule.say.as_ref().map(|say| alerts::fill_in(say, &self.facts, &call.found));
            let known = journal::all(&self.alerts, &self.facts);
            journal::note(&format!("  rule {}/{} speaks. Known: {known}", alert.id, rule.name));
            let heard = self.voice.speak(alert, rule, &call, text.as_deref(), self.volume);
            if let Some((report, _)) = &mut self.report {
                let length = heard.as_ref().map_or(0.0, |_| self.voice.left());
                report.said(&format!("{}/{}", alert.id, rule.name), call.again, call.fed_up, length);
            }
            if let Some(heard) = heard {
                let Heard { file, words } = heard;
                let text = text.unwrap_or_else(|| in_words(&rule.name));
                let (time, style) = (win::clock(), style_of(alert, rule));
                screen::log_with(style, &format!("{time}  ! {text}"), &file);
                let name = (alert.id.clone(), rule.name.clone());
                let by = Some((name.clone(), format!("{}: {}", alert.title, rule.title)));
                let words = words.unwrap_or_else(|| text.clone());
                screen::tell(Told { time: time.clone(), words, style, file, by });
                self.triggers.insert(name.0, (name.1, Trigger { time, text, style }));
            }
        }
    }

    /// Reads the log if it is time.
    fn check_log(&mut self) {
        let now = self.start.elapsed().as_secs_f64();
        if now >= self.next_log_check {
            self.next_log_check = now + READ_LOG;
            self.read_log();
        }
    }

    fn read_log(&mut self) {
        let now = self.start.elapsed().as_secs_f64();
        let App { events, alerts, facts, moments, contracts, visits, arrivals, crashed, .. } = self;
        events.update(|news| match news {
            News::Restart => {
                *crashed = false;
                forget_own_facts(alerts, facts);
            }
            News::Past(moment) => {
                if let Moment::Log(line) = &moment {
                    contracts.line(line);
                }
                alerts::remember(alerts, &moment, facts);
            }
            News::Happened(moment) => {
                if let Moment::Log(line) = &moment {
                    if let Some(place) = contracts.line(line) {
                        facts.set("contract_favorite", Some(place));
                    }
                    *crashed |= visits.line(line);
                    arrivals.line(line, now);
                }
                alerts::remember(alerts, &moment, facts);
                moments.push(moment);
            }
        });
        let worn = self.helmet.update(&self.player);
        // Without telemetry, we don't know which character this is about.
        let worn = worn.filter(|_| !self.player.is_empty());
        let text = worn.map(|worn| facts::Value::Text(if worn { "on" } else { "off" }.into()));
        self.facts.set("helmet", text);
    }

    /// Follows this log from now on.
    fn follow_log(&mut self, pid: Option<u32>, log: Option<PathBuf>) {
        let source = Some((pid, log));
        if source != self.source {
            let log = source.as_ref().and_then(|(_, log)| log.clone());
            self.events = EventLog::new(log.clone());
            self.contracts = Contracts::new(log.as_deref());
            self.helmet = HelmetLog::new(log);
            forget_own_facts(&self.alerts, &mut self.facts);
            self.source = source;
            self.crashed = false;
        }
    }

    /// Without telemetry, nothing that it told us counts any more.
    fn forget_telemetry(&mut self) {
        self.connected = false;
        for (name, ..) in facts::built_in() {
            self.facts.set(name, None);
        }
        self.player.clear();
        let now = self.start.elapsed().as_secs_f64();
        self.visits.update(false, now);
        self.arrivals.entered(None, now);
    }

    /// Prints the facts that alerts want to show, if they changed.
    fn show_changes(&mut self) {
        self.shown.resize(self.alerts.len(), String::new());
        for (alert, shown) in self.alerts.iter().zip(&mut self.shown) {
            let facts = alert.show.iter().map(|(name, full)| format!("{name} {}", self.facts.text(full)));
            let line = facts.collect::<Vec<_>>().join(", ");
            let known = alert.show.iter().any(|(_, full)| self.facts.get(full).is_some());
            if alert.on && known && line != *shown {
                // An alert may show any fact, also the balance, so this is not for the file.
                screen::log_here(Style::Dim, &format!("{}  {line}", win::clock()));
                *shown = line;
            }
        }
    }

    fn wait(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end && self.answer.is_none() {
            self.handle_orders();
            self.step();
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Finds the game, or says what is missing. What the player chose wins over what we find.
    fn locate(&mut self) -> Result<Place, String> {
        let games = win::games(&self.options.game_exe);
        let chosen_log = self.options.log.clone();
        if let Some(port) = self.options.port {
            return Ok(Place::new(games.into_iter().next(), port, chosen_log));
        }
        if games.is_empty() {
            return Err(self.no_game());
        }
        // Alerts that only need the log work without telemetry.
        let first = (Some(games[0].pid), chosen_log.clone().or_else(|| games[0].log.clone()));
        for game in games {
            if let Some(port) = game.ports.iter().copied().find(|&port| is_telemetry(port)) {
                return Ok(Place::new(Some(game), port, chosen_log));
            }
        }
        self.follow_log(first.0, first.1);
        if self.lost {
            return Err("Star Citizen stopped sending telemetry. Waiting for it...".into());
        }
        Err(format!(
            "Star Citizen is running, but sends no telemetry yet. If this does not change \
             once the game has loaded, set Game Telemetry to Yes:\n  {MENU}."
        ))
    }

    /// What to say while the game does not run.
    fn no_game(&mut self) -> String {
        self.lost = false;
        match self.seen {
            true => "Star Citizen is no longer running. Waiting for it to start again...",
            false => "Waiting for Star Citizen to start...",
        }
        .into()
    }

    fn game_runs(&self) -> bool {
        !win::games(&self.options.game_exe).is_empty()
    }

    /// Follows the game until the connection ends, and says why it did.
    fn watch(&mut self, port: u16, passphrase: &str) -> Status {
        let mut stream = match Stream::open(port, Some(passphrase)) {
            Ok(stream) => stream,
            Err(status) => return status,
        };
        self.engine.restart();
        self.report.iter_mut().for_each(|(report, _)| report.restart());
        let mut heard = Instant::now();
        loop {
            self.handle_orders();
            let message = match stream.next(Duration::from_millis(100)) {
                Ok(Some(message)) => message,
                Ok(None) => {
                    // A crash can leave the connection open without a word, and the game running.
                    self.check_log();
                    if self.crashed {
                        return Status::UNAVAILABLE;
                    }
                    if heard.elapsed() >= SILENCE {
                        heard = Instant::now();
                        if !self.game_runs() {
                            return Status::UNAVAILABLE;
                        }
                        self.connected = false;
                        self.tell("Star Citizen is not responding. Waiting for it...");
                    }
                    continue;
                }
                Err(status) => return status,
            };
            heard = Instant::now();
            let frame = match telemetry::decode(&message) {
                Some(frame) => frame,
                None => return Status::INTERNAL,
            };
            self.tell("Connected to the game. Alerts start once your character is loaded.");
            self.seen = true;
            self.connected = true;
            self.lost = true;
            if !frame.player.is_empty() && frame.player != self.player {
                self.player = frame.player;
                self.next_log_check = 0.0; // now we can tell whose helmet is whose
            }
            for (name, value) in frame.facts {
                self.facts.set(name, value);
            }
            self.facts.count_missing();
            let playing = self.facts.text("game_state") == "playing";
            let now = self.start.elapsed().as_secs_f64();
            let entered = self.visits.update(playing, now);
            let way = match &entered {
                Some(facts::Value::Text(way)) => Some(way.as_str()),
                _ => None,
            };
            self.arrivals.entered(way, now);
            self.facts.set("entered", entered);
            for event in frame.events {
                if let Some((_, name)) = telemetry::EVENTS.iter().find(|(number, _)| *number == event) {
                    self.arrivals.event(name, now);
                }
                let moment = Moment::Event(event);
                alerts::remember(&self.alerts, &moment, &mut self.facts);
                self.moments.push(moment);
            }
            let places: Vec<&alerts::Place> =
                self.alerts.iter().filter(|alert| alert.on).flat_map(|alert| &alert.places).collect();
            self.arrivals.update(&self.facts, &places, now);
            for (name, value) in self.arrivals.facts() {
                self.facts.set(name, value);
            }
            self.facts.set("safe_place", self.arrivals.safe_place());
            self.step();
            if frame.character {
                self.show_changes();
            }
        }
    }

    fn run(&mut self) -> Result<(), String> {
        let mut typed = settings::passphrase();
        let mut refused: Vec<String> = Vec::new();
        let mut looked_again = false;
        if let Some(on) = self.options.updates {
            saved(settings::save_updates(on));
        }
        screen::start();
        let stop = if screen::has_window() { "Closing" } else { "Ctrl+C or closing" };
        log(Style::Plain, &format!("{NAME} is watching. {stop} this window stops it."));
        let arrived = install::arrived(&self.home);
        arrived.iter().for_each(|text| log(Style::Good, text));
        if arrived.is_some() {
            self.store.after_update();
        } else if self.updater.watches() && !self.options.test {
            self.store.look();
        }
        self.describe();
        let on: Vec<&str> = self.alerts.iter().filter(|alert| alert.on).map(|a| a.id.as_str()).collect();
        journal::note(&format!("  alerts that are on: {}", on.join(", ")));
        if self.options.debug {
            self.record();
        }
        if !screen::has_panel() {
            println!("Volume {}%. Keys: {}", self.volume, screen::keys(self.voice.choice()));
        }
        self.show_panel();
        let mut warned_about_log = false;
        loop {
            match self.locate() {
                Err(problem) => self.tell(&problem),
                Ok(Place { pid, port, log, folder }) => {
                    self.no_log = !log.as_ref().map_or(false, |log| log.exists());
                    if self.no_log && !warned_about_log {
                        warned_about_log = true;
                        screen::log(Style::Warn, NO_LOG);
                    }
                    self.follow_log(pid, log);
                    let mut known = folder.as_deref().map_or(Vec::new(), profile::passphrases);
                    known.extend(typed.clone());
                    let passphrase = match next_passphrase(known, &refused) {
                        Some(passphrase) => passphrase,
                        None if !looked_again => {
                            looked_again = true; // the game may be saving its settings right now
                            self.wait(RETRY);
                            continue;
                        }
                        None => {
                            let problem = match refused.is_empty() {
                                true => "The passphrase is not in the game's settings.",
                                false => "The game refused the passphrase. It may have been regenerated.",
                            };
                            screen::log(Style::Warn, problem);
                            let passphrase = if screen::has_window() {
                                self.ask_in_window(problem, folder.as_deref(), &refused)
                            } else {
                                screen::hide();
                                Some(ask_passphrase()?)
                            };
                            self.said.clear(); // so that "Connected" shows again
                            if let Some(passphrase) = passphrase {
                                refused.retain(|other| *other != passphrase);
                                typed = Some(passphrase);
                            }
                            continue;
                        }
                    };
                    let status = self.watch(port, &passphrase);
                    self.forget_telemetry();
                    if status == Status::UNAUTHENTICATED {
                        refused.push(passphrase);
                        continue;
                    }
                    refused.clear();
                    looked_again = false;
                    match status {
                        _ if self.seen && !self.game_runs() => {
                            let message = self.no_game();
                            self.tell(&message);
                        }
                        Status::OK => self.tell("The game closed the connection."),
                        Status::UNAVAILABLE => self.tell("No connection to the game. Waiting for it..."),
                        other => self.tell(&format!("Telemetry problem: {}. Trying again...", other.name())),
                    }
                }
            }
            self.wait(RETRY);
        }
    }

    /// Waits until the player typed a passphrase into the window. None if that is no longer
    /// necessary: the game has another one, or is gone. Alerts that only need the log go on.
    fn ask_in_window(&mut self, problem: &str, folder: Option<&Path>, refused: &[String]) -> Option<String> {
        let how = format!(
            "In the game, open {MENU}. Set Game Telemetry to Yes, then click Game Telemetry Passphrase to \
             copy it. Paste it here. It is stored encrypted, on this PC only."
        );
        self.question = Some(format!("{problem} {how}"));
        let mut passphrase = None;
        while passphrase.is_none() {
            self.wait(RETRY);
            if let Some(value) = self.answer.take() {
                match settings::save_passphrase(value.trim()) {
                    Ok(()) => passphrase = Some(value.trim().to_string()),
                    Err(problem) => self.question = Some(format!("Not saved. {problem} {how}")),
                }
                continue;
            }
            let known = folder.map_or(Vec::new(), profile::passphrases);
            let gone = self.options.port.is_none() && !self.game_runs();
            if gone || next_passphrase(known, refused).is_some() {
                break;
            }
        }
        self.question = None;
        self.answer = None;
        passphrase
    }
}

/// Facts that alerts make from the log: they belong to the old one.
fn forget_own_facts(alerts: &[Alert], facts: &mut Facts) {
    for own in alerts.iter().flat_map(|alert| &alert.remembered) {
        facts.set(&own.fact, None);
    }
}

/// The name of a rule, for one that has only a recording: "air_again" becomes "Air again".
fn in_words(name: &str) -> String {
    let words = name.replace('_', " ");
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

/// The color of a rule in the log: how urgent it is, or that a danger is over.
fn style_of(alert: &Alert, rule: &alerts::Rule) -> Style {
    if rule.follows.iter().any(|&followed| !alert.rules[followed].silent) {
        return Style::Good;
    }
    match rule.priority {
        alerts::Priority::High => Style::Urgent,
        alerts::Priority::Normal => Style::Warn,
        alerts::Priority::Low => Style::Notice,
    }
}

fn saved(result: Result<(), String>) {
    if let Err(problem) = result {
        log(Style::Warn, &format!("This was not saved. {problem}"));
    }
}

/// The first passphrase that could be right. The game blocks everybody for a moment after several
/// wrong ones, so none is tried twice.
fn next_passphrase(known: Vec<String>, refused: &[String]) -> Option<String> {
    known.into_iter().find(|value| settings::check(value).is_ok() && !refused.contains(value))
}

/// Whether the telemetry service answers here. Does not send the passphrase.
fn is_telemetry(port: u16) -> bool {
    let answer = Stream::open(port, None).and_then(|mut stream| stream.next(Duration::from_secs(3)));
    matches!(answer, Ok(Some(_)) | Err(Status::UNAUTHENTICATED))
}

fn ask_passphrase() -> Result<String, String> {
    if !win::has_keyboard() {
        return Err("There is no passphrase that works, and no window to type it in.".into());
    }
    println!(
        "\nIn the game, open {MENU}.\n\
         Set Game Telemetry to Yes, then click Game Telemetry Passphrase to copy it.\n\
         Paste it here with a right-click and press Enter. It is stored encrypted on this PC only."
    );
    win::select_with_mouse(true); // right-click paste needs it
    let passphrase = loop {
        let value = read_hidden("Game Telemetry passphrase (hidden): ");
        match settings::save_passphrase(value.trim()) {
            Ok(()) => break value.trim().to_string(),
            Err(problem) => println!("Not saved. {problem}"),
        }
    };
    win::select_with_mouse(false);
    Ok(passphrase)
}

/// Reads a line and shows only asterisks.
fn read_hidden(prompt: &str) -> String {
    let mut value = String::new();
    print!("{prompt}");
    loop {
        let _ = std::io::stdout().flush();
        match win::read_key() {
            Some('\r' | '\n') => break,
            Some('\u{3}') => win::quit(), // Ctrl+C
            Some('\u{8}') => {
                if value.pop().is_some() {
                    print!("\u{8} \u{8}");
                }
            }
            Some(key) => {
                value.push(key);
                print!("*");
            }
            None => {}
        }
    }
    println!();
    value
}

/// Lists all alerts, and says whether all of them work.
fn check(roots: &[PathBuf]) -> (String, bool) {
    let (alerts, problems) = alerts::load(roots);
    let fine = alerts.iter().map(|alert| format!("ok     {}\n", alert.id));
    let wrong = problems.iter().map(|problem| format!("WRONG  {problem}\n"));
    (fine.chain(wrong).collect(), problems.is_empty())
}

/// What the alerts say to a report, and whether that is the same as then.
fn replay(file: &Path, roots: &[PathBuf]) -> Result<(String, bool), String> {
    let text = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    report::compare(&String::from_utf8_lossy(&text), alerts::load(roots).0)
}

/// Shows the answer to an option such as --help where the player asked, or in a message if
/// that was not in a console. Then it ends the program.
fn answer(text: &str, code: i32) -> ! {
    match win::find_output() {
        true => println!("{}", text.trim_end()),
        false => controls::message(NAME, text, code != 0),
    }
    std::process::exit(code)
}

fn main() {
    let options = match parse_options(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => answer(&format!("{NAME}\n{HELP}"), 0),
        Err(problem) => answer(&format!("{problem}\n\n{HELP}"), 2),
    };
    let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf()));
    let folder = folder.unwrap_or_default();
    let roots = store::roots(&folder);
    if options.facts {
        answer(&facts::table(), 0);
    }
    if options.check {
        let (text, fine) = check(&roots);
        answer(&text, if fine { 0 } else { 1 });
    }
    if let Some(file) = &options.replay {
        match replay(file, &roots) {
            Ok((text, same)) => answer(&text, if same { 0 } else { 1 }),
            Err(problem) => answer(&problem, 2),
        }
    }
    if options.test {
        win::find_output();
        let mut app = App::new(options, folder);
        let name = app.options.filter.take().unwrap_or_default();
        return app.voice.play_all(app.volume, &name);
    }
    if !options.console {
        return window::open(NAME, move |link| {
            screen::use_window(link);
            journal::open(); // what is wrong with an alert belongs in there, too
            let _ = App::new(options, folder).run(); // ends only with the window
        });
    }
    win::open_console();
    win::select_with_mouse(false);
    journal::open();
    if let Err(problem) = App::new(options, folder).run() {
        eprintln!("{problem}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Option<Options>, String> {
        parse_options(line.split_whitespace().map(String::from))
    }

    #[test]
    fn no_passphrase_is_tried_twice() {
        let known = || vec!["".into(), "caf\u{e9}".into(), "from the game".into(), "typed in".into()];
        let next = |refused: &[&str]| {
            next_passphrase(known(), &refused.iter().map(|value| value.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(next(&[]).as_deref(), Some("from the game"));
        assert_eq!(next(&["from the game"]).as_deref(), Some("typed in"));
        assert_eq!(next(&["typed in", "from the game"]), None);
    }

    #[test]
    fn rules_in_words() {
        assert_eq!(in_words("air_again"), "Air again");
        assert_eq!(in_words(""), "");
    }

    #[test]
    fn options() {
        let options = parse("--volume 40% --port=3000 --log C:\\Game.log").unwrap().unwrap();
        assert_eq!((options.volume, options.port, options.test), (Some(40), Some(3000), false));
        assert_eq!(options.log, Some("C:\\Game.log".into()));
        assert_eq!(options.updates, None);
        assert_eq!(parse("--updates off").unwrap().unwrap().updates, Some(false));
        assert!(parse("--updates maybe").is_err());
        assert_eq!(parse("--replay a.txt").unwrap().unwrap().replay, Some("a.txt".into()));
        assert!(parse("--debug").unwrap().unwrap().debug && !parse("").unwrap().unwrap().debug);
        assert_eq!(parse("--filter=sigh").unwrap().unwrap().filter, Some("sigh".into()));
        assert_eq!(parse("").unwrap().unwrap().volume, None);
        assert!(parse("--help").unwrap().is_none());
        assert!(parse("--console").unwrap().unwrap().console && !parse("").unwrap().unwrap().console);
        for bad in ["--volume", "--volume 101", "--volume loud", "--port 0", "--port 70000", "--loud"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
