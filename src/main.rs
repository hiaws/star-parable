//! Warns out loud when the air is not breathable and your helmet is off.
//!
//! It only warns. CIG's developer terms do not allow telemetry to trigger a
//! gameplay action, so you put the helmet on yourself (Alt+H).
//!
//! Where to look:
//!   main.rs       finds the game, follows it, handles keys and options
//!   alarm.rs      what to warn about, and when
//!   voice.rs      which line to play, and the volume
//!   telemetry.rs  the few values we read from the game's telemetry
//!   gamelog.rs    whether the helmet is on, from Game.log
//!   settings.rs   the saved passphrase and volume
//!   http2.rs      the connection to the game, only ever to 127.0.0.1
//!   hpack.rs      a part of HTTP/2
//!   win.rs        every call to Windows, and the only `unsafe` code

#![deny(unsafe_code)]
#![allow(non_snake_case)] // the program is called HelmetAlert

mod alarm;
mod gamelog;
mod hpack;
mod http2;
mod settings;
mod telemetry;
mod voice;
mod win;

use alarm::Alarm;
use gamelog::HelmetLog;
use http2::{Status, Stream};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use voice::Voice;

const MENU: &str = "Options > Comms, FOIP, VR & Head Tracking, at the end of the list";
const RETRY: Duration = Duration::from_secs(5);
const VOLUME_STEP: u8 = 5;

const HELP: &str = "\
Warns you out loud in Star Citizen when the air is not breathable and your helmet is off.

  HelmetAlert.exe [options]

  --volume 0-100   volume of the voice for this run (default: the last one you set, or 50)
  --test           play every line once and exit
  --port NUMBER    telemetry port (default: found by itself)
  --log FILE       path to Game.log (default: found by itself)
  --help           show this

While it runs: + and - change the volume and remember it, T plays a line to try it.";

struct Options {
    test: bool,
    volume: Option<u8>,
    port: Option<u16>,
    log: Option<PathBuf>,
    game_exe: String,
}

fn parse_options(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
    let mut options =
        Options { test: false, volume: None, port: None, log: None, game_exe: "StarCitizen.exe".into() };
    while let Some(arg) = args.next() {
        let (name, attached) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (arg.as_str(), None),
        };
        let mut value = || attached.clone().or_else(|| args.next()).ok_or(format!("{name} needs a value."));
        match name {
            "--help" | "-h" | "/?" => return Ok(None),
            "--test" => options.test = true,
            "--volume" => {
                let volume = settings::parse_volume(&value()?);
                options.volume = Some(volume.ok_or("--volume needs a number from 0 to 100.")?);
            }
            "--port" => {
                let port = value()?.parse().ok().filter(|port| *port > 0);
                options.port = Some(port.ok_or("--port needs a number from 1 to 65535.")?);
            }
            "--log" => options.log = Some(value()?.into()),
            "--game-exe" => options.game_exe = value()?, // for tests
            _ => return Err(format!("Unknown option: {arg}")),
        }
    }
    Ok(Some(options))
}

struct App {
    options: Options,
    voice: Voice,
    volume: u8,
    said: String,
}

impl App {
    /// Prints a message unless it was also the last one.
    fn tell(&mut self, message: &str) {
        if message != self.said {
            println!("{message}");
            self.said = message.to_string();
        }
    }

    fn handle_keys(&mut self) {
        while let Some(key) = win::key_pressed() {
            let volume = match key {
                '+' | '=' => (self.volume + VOLUME_STEP).min(100),
                '-' | '_' => self.volume.saturating_sub(VOLUME_STEP),
                't' | 'T' => {
                    self.voice.sample(self.volume);
                    continue;
                }
                '\u{3}' => win::quit(), // Ctrl+C
                _ => continue,
            };
            self.volume = volume;
            println!("Volume {volume}%{}", if volume == 0 { " (silent)" } else { "" });
            if let Err(problem) = settings::save_volume(volume) {
                println!("The volume was not saved. {problem}");
            }
        }
    }

    fn wait(&mut self, time: Duration) {
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.handle_keys();
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Finds the telemetry port and Game.log, or says what is missing. What the
    /// player chose wins over what we find.
    fn locate(&self) -> Result<(u16, Option<PathBuf>), String> {
        let games = win::games(&self.options.game_exe);
        let chosen_log = self.options.log.clone();
        if let Some(port) = self.options.port {
            return Ok((port, chosen_log.or_else(|| games.into_iter().find_map(|game| game.log))));
        }
        if games.is_empty() {
            return Err("Waiting for Star Citizen to start...".into());
        }
        for game in games {
            if let Some(port) = game.ports.into_iter().find(|&port| is_telemetry(port)) {
                return Ok((port, chosen_log.or(game.log)));
            }
        }
        Err(format!(
            "Star Citizen is running, but sends no telemetry yet. If this does not change \
             once the game has loaded, set Game Telemetry to Yes:\n  {MENU}."
        ))
    }

    /// Follows the game until the connection ends, and says why it did.
    fn watch(&mut self, port: u16, passphrase: &str, mut log: HelmetLog) -> Status {
        let start = Instant::now();
        let mut stream = match Stream::open(port, Some(passphrase)) {
            Ok(stream) => stream,
            Err(status) => return status,
        };
        let mut alarm = Alarm::default();
        let mut shown = None;
        let mut next_log_check = 0.0;
        let (mut last_oxygen, mut recovering) = (1.0, false);
        loop {
            self.handle_keys();
            let message = match stream.next(Duration::from_millis(100)) {
                Ok(Some(message)) => message,
                Ok(None) => continue,
                Err(status) => return status,
            };
            let actor = match telemetry::decode(&message) {
                Some(actor) => actor,
                None => return Status::INTERNAL,
            };
            self.tell("Connected to the game. Warnings start once your character is loaded.");
            let actor = match actor {
                Some(actor) => actor,
                None => continue,
            };
            let now = start.elapsed().as_secs_f64();
            if now >= next_log_check {
                next_log_check = now + 0.5;
                log.update(&actor.player_name);
            }
            let oxygen =
                if actor.oxygen_max == 0.0 { 1.0 } else { actor.oxygen as f64 / actor.oxygen_max as f64 };
            if oxygen != last_oxygen {
                recovering = oxygen > last_oxygen;
                last_oxygen = oxygen;
            }
            if shown != Some((actor.breathable, log.worn)) {
                shown = Some((actor.breathable, log.worn));
                let air = if actor.breathable { "ok" } else { "NOT breathable" };
                let helmet = log.worn.map_or("unknown", |worn| if worn { "on" } else { "off" });
                println!("{}  air {air}, helmet {helmet}", win::clock());
            }
            let found = alarm::warning(actor.breathable, oxygen, log.worn, recovering);
            if let Some(warning) = alarm.due(found, now, self.voice.busy(found)) {
                self.voice.warn(warning, self.volume);
            }
        }
    }

    fn run(&mut self) -> Result<(), String> {
        let mut passphrase = match settings::passphrase() {
            Some(passphrase) => passphrase,
            None => ask_passphrase()?,
        };
        println!(
            "Watching. Ctrl+C or closing this window stops it.\n\
             Volume {}%. Press + or - to change it, T to hear a line.",
            self.volume
        );
        let mut warned_about_log = false;
        loop {
            match self.locate() {
                Err(problem) => self.tell(&problem),
                Ok((port, log)) => {
                    if !warned_about_log && !log.as_ref().map_or(false, |log| log.exists()) {
                        warned_about_log = true;
                        println!(
                            "Game.log was not found, so the helmet is unknown: you will hear warnings in \
                             bad air even with it on. Use --log to say where the file is."
                        );
                    }
                    // A fresh HelmetLog each time: the game may have restarted with a new log.
                    match self.watch(port, &passphrase, HelmetLog::new(log)) {
                        Status::UNAUTHENTICATED => {
                            println!("The game refused the passphrase. It may have been regenerated.");
                            passphrase = ask_passphrase()?;
                            self.said.clear(); // so that "Connected" shows again
                            continue;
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
}

/// Whether the telemetry service answers here. Does not send the passphrase.
fn is_telemetry(port: u16) -> bool {
    let answer = Stream::open(port, None).and_then(|mut stream| stream.next(Duration::from_secs(3)));
    matches!(answer, Ok(Some(_)) | Err(Status::UNAUTHENTICATED))
}

fn ask_passphrase() -> Result<String, String> {
    if !win::has_keyboard() {
        return Err("There is no saved passphrase, and no window to type it in.".into());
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

fn main() {
    let options = match parse_options(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => return println!("{HELP}"),
        Err(problem) => {
            eprintln!("{problem}\n\n{HELP}");
            std::process::exit(2);
        }
    };
    let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("voice")));
    let mut voice = Voice::new(&folder.unwrap_or_else(|| "voice".into()));
    let volume = options.volume.unwrap_or_else(settings::volume);
    if options.test {
        return voice.play_all(volume);
    }
    win::select_with_mouse(false);
    if let Err(problem) = (App { options, voice, volume, said: String::new() }).run() {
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
    fn options() {
        let options = parse("--volume 40% --port=3000 --log C:\\Game.log").unwrap().unwrap();
        assert_eq!((options.volume, options.port, options.test), (Some(40), Some(3000), false));
        assert_eq!(options.log, Some("C:\\Game.log".into()));
        assert_eq!(parse("").unwrap().unwrap().volume, None);
        assert!(parse("--help").unwrap().is_none());
        for bad in ["--volume", "--volume 101", "--volume loud", "--port 0", "--port 70000", "--loud"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
