//! Plays the sounds of the alerts, ours and the player's own, at the volume the player chose.

use crate::alerts::{entries, Alert, Priority, Rule};
use crate::engine::{Call, Speaking};
use crate::screen::{log, Style};
use crate::wav::Wav;
use crate::win::Speaker;
use std::collections::hash_map::{HashMap, RandomState};
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ANY: &str = ""; // for trying them out

struct Sound {
    path: PathBuf,
    alert: String,
    voice: Option<String>, // None for sounds that go with every voice
    heard: bool,           // whether it goes with the chosen voice
    kinds: Vec<String>,    // what it can be used for
    length: Duration,
}

impl Sound {
    /// For people, and for the filter: "suffocation/narrator/helmet_off_1".
    fn name(&self) -> String {
        let voice = self.voice.as_ref().map_or(String::new(), |voice| format!("{voice}/"));
        format!("{}/{voice}{}", self.alert, stem(&self.path))
    }
}

/// Plays the sounds in random order, each once before any comes again.
pub struct Voice {
    own: PathBuf, // the folder of the player's own alerts
    sounds: Vec<Sound>,
    chosen: String,                    // the name of a voice
    filter: String,                    // only sounds with this in their name play; empty for all
    left: HashMap<String, Vec<usize>>, // sounds still to play, of each kind
    previous: Option<usize>,
    playing: Option<(Option<(String, String)>, Priority)>, // of which alert and rule. None for a sample
    ends: Instant,
    speaker: Speaker,
}

impl Voice {
    pub fn new(own: PathBuf, chosen: &str, filter: &str) -> Voice {
        Voice {
            own,
            sounds: Vec::new(),
            chosen: plain(chosen),
            filter: filter.trim().into(),
            left: HashMap::new(),
            previous: None,
            playing: None,
            ends: Instant::now(),
            speaker: Speaker::new(),
        }
    }

    /// Finds the sounds of these alerts.
    pub fn load(&mut self, alerts: &[Alert]) {
        self.sounds.clear();
        for alert in alerts {
            for folder in &alert.folders {
                for path in entries(folder) {
                    if path.is_dir() {
                        let voice = path.file_name().unwrap_or_default().to_string_lossy();
                        let voice = plain(&voice);
                        entries(&path)
                            .into_iter()
                            .for_each(|path| self.add(alert, Some(voice.clone()), path));
                    } else {
                        self.add(alert, None, path);
                    }
                }
            }
        }
        self.start_over();
    }

    fn add(&mut self, alert: &Alert, voice: Option<String>, path: PathBuf) {
        let extension = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        match extension.as_str() {
            "wav" => match std::fs::read(&path).ok().as_deref().and_then(Wav::parse) {
                Some(wav) => {
                    let (length, kinds) = (wav.length(), kinds_of(&path, alert));
                    self.sounds.push(Sound {
                        path,
                        alert: alert.id.clone(),
                        voice,
                        heard: true,
                        kinds,
                        length,
                    });
                }
                None => log(Style::Plain, &format!("Skipped, not a usable .wav file: {}", path.display())),
            },
            "mp3" | "ogg" | "opus" | "flac" | "m4a" | "aac" | "wma" => {
                log(Style::Plain, &format!("Skipped, only .wav files work: {}", path.display()));
            }
            _ => {}
        }
    }

    /// Works out which sounds go with the chosen voice. Also forgets what has played:
    /// the numbers of the sounds may have changed.
    fn start_over(&mut self) {
        self.left.clear();
        self.previous = None;
        let mut voices: HashMap<String, String> = HashMap::new(); // of each alert
        for sound in &self.sounds {
            if let Some(voice) = &sound.voice {
                // An alert without the chosen voice uses its first one.
                let best = voices.entry(sound.alert.clone()).or_insert_with(|| voice.clone());
                if *best != self.chosen && (*voice == self.chosen || voice < best) {
                    *best = voice.clone();
                }
            }
        }
        for sound in &mut self.sounds {
            sound.heard = sound.voice.is_none() || sound.voice.as_ref() == voices.get(&sound.alert);
        }
    }

    pub fn set_filter(&mut self, filter: &str) {
        self.filter = filter.trim().to_string();
        self.start_over();
    }

    fn voices(&self) -> Vec<String> {
        let mut voices: Vec<String> = self.sounds.iter().filter_map(|sound| sound.voice.clone()).collect();
        voices.sort();
        voices.dedup();
        voices
    }

    /// Changes to the next voice. None if there is no other.
    pub fn next_voice(&mut self) -> Option<&str> {
        let voices = self.voices();
        let next = voices.iter().position(|voice| *voice == self.chosen).map_or(0, |at| at + 1);
        let next = voices.get(next).or(voices.first()).filter(|voice| **voice != self.chosen)?;
        self.chosen = next.clone();
        self.start_over();
        Some(&self.chosen)
    }

    /// Whether there is a choice. The only voice is heard even if the chosen one is missing,
    /// so changing to it would do nothing.
    pub fn other_voice(&self) -> bool {
        self.voices().len() > 1
    }

    /// The chosen voice, if there is a choice, and the filter, in short.
    pub fn settings(&self) -> String {
        let voice = if self.other_voice() { format!("  voice {}", self.chosen) } else { String::new() };
        match self.filter.as_str() {
            "" => voice,
            filter => format!("{voice}  filter \"{filter}\""),
        }
    }

    /// How many sounds there are, and what the filter leaves.
    pub fn describe(&self) -> String {
        let heard = || self.sounds.iter().filter(|sound| sound.heard);
        let own = heard().filter(|sound| sound.path.starts_with(&self.own)).count();
        let sounds = match heard().count() {
            1 => "1 sound".to_string(),
            count => format!("{count} sounds"),
        };
        let voices = self.voices();
        let others: Vec<&str> = voices.iter().filter(|v| **v != self.chosen).map(String::as_str).collect();
        let voice = match voices.contains(&self.chosen) {
            true if others.is_empty() => format!("Voice: {}.", self.chosen),
            true => format!("Voice: {} (there is also {}).", self.chosen, others.join(", ")),
            false if others.is_empty() => "Voice: the one of Windows.".into(),
            false => format!("There is no voice \"{}\", only {}.", self.chosen, others.join(", ")),
        };
        let all = format!("{voice} {sounds}, {own} of them your own.");
        let filter = &self.filter;
        match self.matching().len() {
            _ if filter.is_empty() => all,
            0 => format!("{all} None has \"{filter}\" in its name, so alerts still use all of them."),
            count => format!(
                "{all} Playing only those with \"{filter}\" in the name: {count}. \
                 An alert that none of them fits uses the others."
            ),
        }
    }

    /// The sounds that the filter leaves.
    fn matching(&self) -> Vec<usize> {
        let filter = plain(&self.filter);
        let fits = |sound: &Sound| sound.heard && plain(&sound.name()).contains(&filter);
        (0..self.sounds.len()).filter(|&sound| fits(&self.sounds[sound])).collect()
    }

    /// What can be heard right now. None if it is quiet.
    pub fn speaking(&self, alerts: &[Alert]) -> Option<Speaking> {
        let (name, priority) = self.playing.as_ref().filter(|_| Instant::now() < self.ends)?;
        let rule = name.as_ref().and_then(|(id, rule)| {
            let alert = alerts.iter().position(|alert| alert.id == *id)?;
            Some((alert, alerts[alert].rules.iter().position(|known| known.name == *rule)?))
        });
        Some(Speaking { rule, priority: *priority })
    }

    /// Stops this alert and rule, if it is what can be heard.
    pub fn stop(&mut self, name: &(String, String)) {
        if matches!(&self.playing, Some((Some(playing), _)) if playing == name) {
            self.speaker.silence();
            self.ends = Instant::now();
        }
    }

    /// Plays a fitting sound. Without any, the Windows voice says the text. Without a
    /// text, it stays quiet and returns false.
    pub fn speak(&mut self, alert: &Alert, rule: &Rule, call: &Call, text: Option<&str>, volume: u8) -> bool {
        let playing = Some((Some((alert.id.clone(), rule.name.clone())), rule.priority));
        if let Some(sound) = self.pick(&alert.id, kinds(rule, call)) {
            if self.play(sound, volume) {
                self.playing = playing;
                return true;
            }
        }
        if let Some(text) = text {
            self.playing = playing;
            self.say(text, volume);
        }
        text.is_some()
    }

    /// Plays any sound that the filter leaves, to try them out. Never interrupts an alert.
    pub fn sample(&mut self, volume: u8) {
        if matches!(self.playing, Some((Some(_), _))) && Instant::now() < self.ends {
            return;
        }
        self.playing = Some((None, Priority::Low));
        if self.sounds.is_empty() {
            return self.say("This is what alerts sound like.", volume);
        }
        match self.draw(ANY.into(), self.matching()) {
            Some(sound) => {
                log(Style::Plain, &format!("Playing {}", self.sounds[sound].name()));
                if !self.play(sound, volume) {
                    log(Style::Plain, "  Windows could not play this file.");
                }
            }
            None => log(
                Style::Plain,
                &format!("No sound has \"{}\" in its name. Press F to change that.", self.filter),
            ),
        }
    }

    fn say(&mut self, text: &str, volume: u8) {
        self.speaker.say(text, volume);
        // Windows does not tell us when it is done. It speaks about 15 characters a second.
        self.ends = Instant::now() + Duration::from_secs_f64(1.5 + text.chars().count() as f64 / 15.0);
    }

    fn play(&mut self, sound: usize, volume: u8) -> bool {
        let Sound { path, length, .. } = &self.sounds[sound];
        let wav = std::fs::read(path).ok().as_deref().and_then(Wav::parse).map(|wav| wav.at(volume));
        let plays = wav.map_or(false, |wav| self.speaker.play(wav, false));
        if plays {
            self.ends = Instant::now() + *length;
        }
        plays
    }

    /// A sound of the first of these kinds that has any. The filter must not silence an
    /// alert: if it leaves none, the others play.
    fn pick(&mut self, alert: &str, kinds: &[String]) -> Option<usize> {
        let find = |sounds: Vec<usize>| {
            kinds.iter().find_map(|kind| {
                let fits = |sound: &Sound| sound.heard && sound.alert == alert && sound.kinds.contains(kind);
                let fitting = sounds.iter().copied().filter(|&sound| fits(&self.sounds[sound]));
                let fitting: Vec<usize> = fitting.collect();
                (!fitting.is_empty()).then(|| (format!("{alert}/{kind}"), fitting))
            })
        };
        let all = || find((0..self.sounds.len()).collect());
        let (kind, fitting) = find(self.matching()).or_else(all)?;
        self.draw(kind, fitting)
    }

    /// One of these sounds, at random, but each once before any comes again.
    fn draw(&mut self, kind: String, sounds: Vec<usize>) -> Option<usize> {
        let left = self.left.entry(kind).or_default();
        if left.iter().all(|sound| Some(*sound) == self.previous) {
            *left = sounds;
            shuffle(left);
        }
        if left.len() > 1 && left.last().copied() == self.previous {
            let last = left.len() - 1;
            left.swap(0, last); // never the same sound twice in a row
        }
        let sound = left.pop()?;
        self.previous = Some(sound);
        Some(sound)
    }

    /// Plays every sound that the filter leaves once, and waits for each.
    pub fn play_all(&mut self, volume: u8) {
        log(Style::Plain, &self.describe());
        for sound in self.matching() {
            let sound = &self.sounds[sound];
            log(Style::Plain, &sound.name());
            if let Some(wav) = std::fs::read(&sound.path).ok().as_deref().and_then(Wav::parse) {
                if !self.speaker.play(wav.at(volume), true) {
                    log(Style::Plain, "  Windows could not play this file.");
                }
            }
        }
    }
}

/// The kinds of sounds for this, best first.
fn kinds<'a>(rule: &'a Rule, call: &Call) -> &'a [String] {
    if call.fed_up {
        &rule.fed_up
    } else if call.again && !rule.again.is_empty() {
        &rule.again
    } else {
        &rule.sounds
    }
}

/// What a file can be used for, by the start of its name. One with any other name
/// can be used whenever the first rule speaks.
fn kinds_of(path: &Path, alert: &Alert) -> Vec<String> {
    let name = plain(&stem(path));
    let is = |known: &str| {
        // "helmet_on" and "helmet_on_2", but not "helmet_only"
        name.strip_prefix(&plain(known)).map_or(false, |rest| !rest.starts_with(char::is_alphabetic))
    };
    let all = alert.rules.iter().flat_map(all_kinds);
    match all.filter(|known| is(known)).max_by_key(|known| known.len()) {
        Some(known) => vec![known.clone()],
        None => alert.rules.iter().take(1).flat_map(all_kinds).cloned().collect(),
    }
}

fn all_kinds(rule: &Rule) -> impl Iterator<Item = &String> {
    rule.sounds.iter().chain(&rule.again).chain(&rule.fed_up)
}

/// The file name without .wav.
fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// For comparing names: "Helmet Off-2" is the same as "helmet_off_2".
fn plain(name: &str) -> String {
    name.trim().to_lowercase().replace(&[' ', '-'][..], "_")
}

fn shuffle(items: &mut [usize]) {
    for last in (1..items.len()).rev() {
        // The standard library seeds every RandomState differently.
        let random = RandomState::new().build_hasher().finish();
        items.swap(last, (random % (last as u64 + 1)) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::from_text;
    use crate::wav::tests::wav;

    fn suffocation() -> Alert {
        from_text("suffocation", include_str!("../alerts/suffocation/alert.ini"))
    }

    /// A voice with these sounds, such as "narrator/helmet_off_1" or "boom".
    fn voice(names: &[&str]) -> (Voice, Alert) {
        let alert = suffocation();
        let mut voice = Voice::new("my-alerts".into(), "narrator", "");
        for name in names {
            let path = PathBuf::from(format!("{name}.wav"));
            voice.sounds.push(Sound {
                alert: alert.id.clone(),
                voice: name.split_once('/').map(|(voice, _)| voice.into()),
                heard: true,
                kinds: kinds_of(&path, &alert),
                length: Duration::ZERO,
                path,
            });
        }
        voice.start_over();
        (voice, alert)
    }

    /// The name of the sound for a rule. `mood` is "", "again" or "fed up".
    fn pick(voice: &mut Voice, alert: &Alert, rule: &str, mood: &str) -> Option<String> {
        let rule = alert.rules.iter().find(|known| known.name == rule).unwrap();
        let fed_up = mood == "fed up";
        let call = Call { alert: 0, rule: 0, again: mood == "again", fed_up, found: Vec::new() };
        let sound = voice.pick(&alert.id, kinds(rule, &call))?;
        Some(stem(&voice.sounds[sound].path))
    }

    #[test]
    fn picks_every_sound_before_repeating() {
        let (mut voice, alert) =
            voice(&["helmet_off_1", "helmet_off_2", "Helmet Off-3", "mine", "oxygen_low_1"]);
        let mut previous = None;
        for _ in 0..50 {
            let mut round: Vec<_> =
                (0..4).map(|_| pick(&mut voice, &alert, "helmet_off", "").unwrap()).collect();
            assert_ne!(previous.as_ref(), round.first());
            previous = round.last().cloned();
            round.sort();
            assert_eq!(round, ["Helmet Off-3", "helmet_off_1", "helmet_off_2", "mine"]);
        }
        assert_eq!(pick(&mut voice, &alert, "helmet_on", ""), None);
    }

    #[test]
    fn picks_the_right_kind() {
        let names = ["helmet_off", "still_off", "fed_up", "check_helmet", "oxygen_low", "helmet_on"];
        let (mut all, alert) = voice(&names);
        for (rule, mood, expected) in [
            ("helmet_off", "", "helmet_off"),
            ("helmet_off", "again", "still_off"),
            ("helmet_off", "fed up", "fed_up"),
            ("check_helmet", "again", "check_helmet"),
            ("oxygen_low", "again", "oxygen_low"),
            ("helmet_on", "", "helmet_on"),
        ] {
            assert_eq!(pick(&mut all, &alert, rule, mood).as_deref(), Some(expected), "{rule} {mood}");
        }
        // Without sounds of a kind, others that are still true take over.
        for (name, rule, mood, fits) in [
            ("still_off_1", "helmet_off", "fed up", true),
            ("mine", "helmet_off", "again", true),
            ("mine", "check_helmet", "", true),
            ("mine", "oxygen_low", "", false), // acting on it could take the helmet off
            ("helmet_off_1", "oxygen_low", "", false),
            ("helmet_on_1", "helmet_off", "", false),
            ("Oxygen Low2", "oxygen_low", "", true),
            ("helmet_only", "helmet_on", "", false),
            ("helmet_only", "helmet_off", "", true),
            ("my oxygen low", "oxygen_low", "", false),
        ] {
            let (mut voice, alert) = voice(&[name]);
            let found = pick(&mut voice, &alert, rule, mood);
            assert_eq!(found.as_deref(), fits.then_some(name), "{name} for {rule}");
        }
    }

    #[test]
    fn changes_voices() {
        let names = ["narrator/helmet_off_1", "robin/helmet_off_2", "boom"];
        let (mut voice, alert) = voice(&names);
        let round = |voice: &mut Voice| {
            let mut round: Vec<_> = (0..2).map(|_| pick(voice, &alert, "helmet_off", "").unwrap()).collect();
            round.sort();
            round
        };
        assert_eq!(round(&mut voice), ["boom", "helmet_off_1"]);
        assert_eq!(voice.next_voice(), Some("robin"));
        assert_eq!(round(&mut voice), ["boom", "helmet_off_2"]);
        assert_eq!(voice.next_voice(), Some("narrator"));
        voice.chosen = "robot".into();
        voice.start_over();
        assert!(voice.describe().starts_with("There is no voice \"robot\", only narrator, robin."));
        assert_eq!(round(&mut voice), ["boom", "helmet_off_1"]); // better another voice than none
        voice.sounds.retain(|sound| sound.voice.as_deref() != Some("robin"));
        assert_eq!(voice.next_voice(), Some("narrator"));
        assert!(!voice.other_voice() && voice.settings().is_empty());
        assert_eq!(voice.next_voice(), None);
        voice.chosen = "narrator_german".into(); // from a download that had it
        voice.start_over();
        assert!(!voice.other_voice() && voice.settings().is_empty());
        assert!(voice.sounds.iter().all(|sound| sound.heard));
    }

    #[test]
    fn the_filter_never_silences_an_alert() {
        let names = ["helmet_off_1", "Still Off-Boom", "oxygen_low_1", "helmet_on_1"];
        let (mut voice, alert) = voice(&names);
        assert_eq!(voice.matching(), [0, 1, 2, 3]);
        voice.set_filter(" off boom ");
        assert_eq!(voice.matching(), [1]);
        assert_eq!(pick(&mut voice, &alert, "helmet_off", "").as_deref(), Some("Still Off-Boom"));
        assert_eq!(pick(&mut voice, &alert, "oxygen_low", "").as_deref(), Some("oxygen_low_1"));
        assert_eq!(pick(&mut voice, &alert, "helmet_on", "").as_deref(), Some("helmet_on_1"));
        voice.set_filter("nothing like this");
        assert_eq!(voice.matching(), []);
        assert_eq!(pick(&mut voice, &alert, "helmet_off", "").as_deref(), Some("helmet_off_1"));
        voice.set_filter("suffocation/helmet");
        assert_eq!(voice.matching(), [0, 3]);
    }

    #[test]
    fn finds_the_files() {
        let folder = std::env::temp_dir().join(format!("star-parable-sounds-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("Pirate")).unwrap();
        for (name, content) in [
            ("boom.wav", wav(1, 16, &[0; 2000])),
            ("Pirate/helmet_off.WAV", wav(1, 16, &[0; 2000])),
            ("song.mp3", b"music".to_vec()),
            ("broken.wav", Vec::new()),
        ] {
            std::fs::write(folder.join(name), content).unwrap();
        }
        let alert = Alert { folders: vec!["no such folder".into(), folder.clone()], ..suffocation() };
        let mut voice = Voice::new(folder.clone(), "pirate", "");
        assert_eq!(voice.describe(), "Voice: the one of Windows. 0 sounds, 0 of them your own.");
        voice.load(&[alert]);
        assert_eq!(voice.describe(), "Voice: pirate. 2 sounds, 2 of them your own.");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
