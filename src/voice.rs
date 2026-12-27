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
const WINDOWS: &str = "Windows voice"; // instead of a file
const SCRIPT: &str = "script.txt"; // next to the recordings: what they say

/// What can be heard.
pub struct Heard {
    pub file: String,          // as the log shows it, or that it is the Windows voice
    pub words: Option<String>, // what the recording says, if its script tells
}

struct Sound {
    path: PathBuf,
    alert: String,
    voice: Option<String>, // None for sounds that go with every voice
    heard: bool,           // whether it goes with the chosen voice
    kinds: Vec<String>,    // what it can be used for
    length: Duration,
}

impl Sound {
    fn told(&self) -> Told {
        Told { number: number(&stem(&self.path)), ours: self.voice.is_some() }
    }

    /// The file, as the log shows it: "suffocation/narrator-german/helmet_off_1.wav", or
    /// "my-alerts/suffocation/boom.wav" for the player's own.
    fn file(&self, own: &Path) -> String {
        let start = if self.path.starts_with(own) { "my-alerts/" } else { "" };
        let part = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
        let folder = match self.voice {
            Some(_) => part(self.path.parent().and_then(Path::file_name)) + "/",
            None => String::new(),
        };
        format!("{start}{}/{folder}{}", self.alert, part(self.path.file_name()))
    }

    fn heard(&self, own: &Path) -> Heard {
        let script = std::fs::read_to_string(self.path.with_file_name(SCRIPT)).unwrap_or_default();
        Heard { file: self.file(own), words: words(&script, &stem(&self.path)) }
    }

    /// For the filter: "suffocation/narrator/helmet_off_1".
    fn name(&self) -> String {
        let voice = self.voice.as_ref().map_or(String::new(), |voice| format!("{voice}/"));
        format!("{}/{voice}{}", self.alert, stem(&self.path))
    }
}

/// Which one of its kind a sound is. Our own and those of the player are numbered separately, but
/// all languages have the same numbers.
#[derive(Clone, PartialEq)]
struct Told {
    number: Option<String>, // "3" for "gone_3"
    ours: bool,
}

/// Plays the sounds in random order, each once before any comes again.
pub struct Voice {
    own: PathBuf, // the folder of the player's own alerts
    sounds: Vec<Sound>,
    chosen: String,                    // the name of a voice
    filter: String,                    // only sounds with this in their name play; empty for all
    left: HashMap<String, Vec<usize>>, // sounds still to play, of each kind
    previous: Option<usize>,
    told: HashMap<(String, String), Told>, // what an alert and rule played last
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
            told: HashMap::new(),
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
        // It may be the name that players see, such as "german".
        if let Some(voice) = self.voices().into_iter().find(|voice| plain(&title(voice)) == self.chosen) {
            self.chosen = voice;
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
        self.chosen = self.following()?;
        self.start_over();
        Some(&self.chosen)
    }

    /// The voice after the chosen one.
    fn following(&self) -> Option<String> {
        let voices = self.voices();
        let next = voices.iter().position(|voice| *voice == self.chosen).map_or(0, |at| at + 1);
        voices.get(next).or(voices.first()).filter(|voice| **voice != self.chosen).cloned()
    }

    /// What there is to choose: a "language", or a "voice" if they all speak the same one. None if
    /// there is only one voice. It is heard even if the chosen one is missing, so changing to it
    /// would do nothing.
    pub fn choice(&self) -> Option<&'static str> {
        let voices = self.voices();
        let languages = voices.iter().filter(|voice| is_narrator(voice)).count();
        (voices.len() > 1).then_some(if languages > 1 { "language" } else { "voice" })
    }

    /// The chosen voice, as players see it.
    pub fn chosen(&self) -> String {
        title(&self.chosen)
    }

    pub fn filter(&self) -> &str {
        &self.filter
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
        let chosen = title(&self.chosen);
        let voice = if voices.is_empty() {
            "Voice: the one of Windows.".into()
        } else if !voices.contains(&self.chosen) {
            let titles: Vec<String> = voices.iter().map(|voice| title(voice)).collect();
            format!("There is no \"{chosen}\" here, only {}.", titles.join(", "))
        } else {
            let what = if is_narrator(&self.chosen) { "Language" } else { "Voice" };
            let next =
                self.following().map_or(String::new(), |next| format!(" Press V for {}.", title(&next)));
            format!("{what}: {chosen}.{next}")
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

    /// How many seconds it can still be heard.
    pub fn left(&self) -> f64 {
        self.ends.saturating_duration_since(Instant::now()).as_secs_f64()
    }

    /// Stops this alert and rule, if it is what can be heard.
    pub fn stop(&mut self, name: &(String, String)) {
        if matches!(&self.playing, Some((Some(playing), _)) if playing == name) {
            self.speaker.silence();
            self.ends = Instant::now();
        }
    }

    /// Plays a fitting sound, and returns what it is. Without any, the Windows voice says the
    /// text. Without a text, it stays quiet and returns None.
    pub fn speak(
        &mut self,
        alert: &Alert,
        rule: &Rule,
        call: &Call,
        text: Option<&str>,
        volume: u8,
    ) -> Option<Heard> {
        let name = (alert.id.clone(), rule.name.clone());
        let playing = Some((Some(name.clone()), rule.priority));
        self.told.remove(&name);
        if let Some(sound) = self.choose(alert, rule, call) {
            if self.play(sound, volume) {
                self.playing = playing;
                self.told.insert(name, self.sounds[sound].told());
                return Some(self.sounds[sound].heard(&self.own));
            }
        }
        let text = text?;
        self.playing = playing;
        self.say(text, volume);
        Some(Heard { file: WINDOWS.into(), words: None })
    }

    /// Whether an alert can be heard right now. Nothing that is only for trying out interrupts it.
    fn is_alert(&self) -> bool {
        matches!(self.playing, Some((Some(_), _))) && Instant::now() < self.ends
    }

    /// Plays any sound that the filter leaves, to try them out, and returns what it is.
    pub fn sample(&mut self, volume: u8) -> Option<Heard> {
        if self.is_alert() {
            return None;
        }
        if self.sounds.is_empty() {
            self.playing = Some((None, Priority::Low));
            self.say("This is what alerts sound like.", volume);
            return None;
        }
        let sound = self.draw(ANY.into(), self.matching());
        if sound.is_none() {
            let filter = &self.filter;
            log(Style::Plain, &format!("No sound has \"{filter}\" in its name. Press F to change that."));
        }
        self.try_out(sound?, volume)
    }

    /// Plays once more what could be heard before. The text is for the Windows voice.
    pub fn again(&mut self, file: &str, text: &str, volume: u8) {
        if self.is_alert() {
            return log(Style::Plain, "Not now: an alert is speaking.");
        }
        if file == WINDOWS {
            self.playing = Some((None, Priority::Low));
            return self.say(text, volume);
        }
        match self.sounds.iter().position(|sound| sound.file(&self.own) == file) {
            Some(sound) => drop(self.try_out(sound, volume)),
            None => log(Style::Plain, &format!("{file} is no longer there.")),
        }
    }

    fn try_out(&mut self, sound: usize, volume: u8) -> Option<Heard> {
        self.playing = Some((None, Priority::Low));
        let heard = self.sounds[sound].heard(&self.own);
        log(Style::Plain, &format!("Playing {}", heard.file));
        if !self.play(sound, volume) {
            log(Style::Plain, "  Windows could not play this file.");
            return None;
        }
        Some(heard)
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

    /// A fitting sound. If the rule answers another one, it is the one that belongs to what was said.
    fn choose(&mut self, alert: &Alert, rule: &Rule, call: &Call) -> Option<usize> {
        let kinds = kinds(rule, call);
        let answer = rule.answers.and_then(|other| {
            let told = self.told.get(&(alert.id.clone(), alert.rules[other].name.clone()))?;
            told.number.as_ref()?;
            let fits = |sound: &Sound| {
                let is_kind = kinds.iter().any(|kind| sound.kinds.contains(kind));
                sound.heard && sound.alert == alert.id && is_kind && sound.told() == *told
            };
            self.sounds.iter().position(fits)
        });
        if answer.is_some() {
            self.previous = answer;
            return answer;
        }
        self.pick(&alert.id, kinds)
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
            log(Style::Plain, &sound.file(&self.own));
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

/// What a recording says, from the script next to it: "low_1 | [sighs] The fuel is low." without
/// what is in brackets, which only says how.
fn words(script: &str, name: &str) -> Option<String> {
    let mut lines = script.lines().filter_map(|line| line.split_once('|'));
    let (_, line) = lines.find(|(known, _)| plain(known) == plain(name))?;
    let spoken: String =
        line.split('[').map(|part| part.split_once(']').map_or(part, |(_, rest)| rest)).collect();
    let spoken = spoken.split_whitespace().collect::<Vec<_>>().join(" ");
    (!spoken.is_empty()).then_some(spoken)
}

/// The file name without .wav.
fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// "12" for "gone_12".
fn number(name: &str) -> Option<String> {
    let start = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    (start < name.len()).then(|| name[start..].into())
}

/// Whether it is our narrator, in whatever language: "narrator", "narrator_german".
fn is_narrator(voice: &str) -> bool {
    voice == "narrator" || voice.starts_with("narrator_")
}

/// What players see instead of the name of the folder: the language of our narrator, such as
/// "German" or "German legacy", or the name of any other voice.
fn title(voice: &str) -> String {
    match voice.strip_prefix("narrator_") {
        Some(language) => {
            let first = language.chars().next().into_iter().flat_map(char::to_uppercase);
            first.chain(language.chars().skip(1)).collect::<String>().replace('_', " ")
        }
        None if voice == "narrator" => "English".into(),
        None => voice.into(),
    }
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

    #[test]
    fn the_script_knows_what_is_said() {
        let script = include_str!("../alerts/fuel/narrator/script.txt");
        let line = "The fuel is running low, so please refuel before I have to bring it up again.";
        assert_eq!(words(script, "Very_Low_1").as_deref(), Some(line));
        assert_eq!(words(script, "very_low_99"), None);
        assert_eq!(words("a_1 | [sighs] Well, [dryly] no.", "a_1").as_deref(), Some("Well, no."));
        assert_eq!(words("a_1 | [sighs]", "a_1"), None);
    }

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

    /// Nobody should hear the voice of Windows in the middle of the narrator, or nothing at all.
    #[test]
    fn each_rule_has_recordings_in_both_languages() {
        let (alerts, problems) = crate::alerts::load(&["alerts".into(), "addons".into()]);
        assert_eq!(problems, Vec::<String>::new());
        let mut missing = Vec::new();
        for alert in &alerts {
            for voice in ["narrator", "narrator-german"] {
                let files: Vec<PathBuf> =
                    alert.folders.iter().flat_map(|folder| entries(&folder.join(voice))).collect();
                let kinds: Vec<String> = files
                    .iter()
                    .filter(|path| path.extension().map_or(false, |extension| extension == "wav"))
                    .flat_map(|path| kinds_of(path, alert))
                    .collect();
                for rule in alert.rules.iter().filter(|rule| !rule.silent) {
                    for sounds in [&rule.sounds, &rule.again, &rule.fed_up] {
                        let found = sounds.is_empty() || sounds.iter().any(|kind| kinds.contains(kind));
                        let read_aloud = alert.id == "contracts" && rule.say.is_some(); // it has amounts in it
                        if !found && !read_aloud {
                            missing.push(format!("{}/{voice}/{}", alert.id, sounds[0]));
                        }
                    }
                }
            }
        }
        assert_eq!(missing, Vec::<String>::new());
    }

    /// Where a line answers another one, there has to be one for each, in both languages.
    #[test]
    fn each_line_has_its_answer() {
        let (alerts, _) = crate::alerts::load(&["alerts".into(), "addons".into()]);
        let mut pairs = 0;
        for alert in &alerts {
            for rule in &alert.rules {
                let asked = match rule.answers {
                    Some(asked) => &alert.rules[asked],
                    None => continue,
                };
                for voice in ["narrator", "narrator-german"] {
                    let numbers = |kind: &String| {
                        let files = alert.folders.iter().flat_map(|folder| entries(&folder.join(voice)));
                        let files = files.filter(|path| path.extension().map_or(false, |end| end == "wav"));
                        let fitting = files.filter(|path| kinds_of(path, alert).contains(kind));
                        let mut numbers: Vec<_> = fitting.map(|path| number(&stem(&path))).collect();
                        numbers.sort();
                        numbers
                    };
                    let (lines, answers) = (numbers(&asked.sounds[0]), numbers(&rule.sounds[0]));
                    assert!(!lines.is_empty() && lines.iter().all(Option::is_some), "{}/{voice}", alert.id);
                    assert_eq!(lines, answers, "{}/{voice}/{}", alert.id, rule.name);
                    pairs += 1;
                }
            }
        }
        assert_eq!(pairs, 2);
    }

    #[test]
    fn an_answer_belongs_to_what_was_said() {
        let text = include_str!("../alerts/out-of-the-blue/alert.ini");
        let alert = from_text("out-of-the-blue", text);
        let mut voice = Voice::new("my-alerts".into(), "narrator", "");
        let mut names = vec!["gone_9".to_string(), "back_9".into(), "back_4".into()]; // the player's own
        for language in ["narrator", "narrator_german"] {
            let both = (1..9).flat_map(|n| [format!("gone_{n}"), format!("back_{n}")]);
            names.extend(both.map(|name| format!("{language}/{name}")));
        }
        for name in &names {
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
        let rule = |name: &str| alert.rules.iter().find(|rule| rule.name == name).unwrap();
        let call = Call { alert: 0, rule: 0, again: false, fed_up: false, found: Vec::new() };
        let name = (alert.id.clone(), "gone".to_string());
        for round in 0..40 {
            let gone = voice.choose(&alert, rule("gone"), &call).unwrap();
            let told = voice.sounds[gone].told();
            voice.told.insert(name.clone(), told);
            if round % 3 == 0 {
                voice.next_voice(); // he goes on in the other language
            }
            let back = voice.choose(&alert, rule("back"), &call).unwrap();
            let (gone, back) = (&voice.sounds[gone], &voice.sounds[back]);
            assert_eq!(stem(&gone.path).replace("gone", "back"), stem(&back.path));
            assert_eq!(gone.voice.is_some(), back.voice.is_some());
            assert!(back.heard);
        }
        voice.told.clear(); // then any of them has to do
        assert!(voice.choose(&alert, rule("back"), &call).is_some());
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
        assert!(voice.describe().starts_with("There is no \"robot\" here, only English, robin."));
        assert_eq!(voice.choice(), Some("voice"));
        assert_eq!(round(&mut voice), ["boom", "helmet_off_1"]); // better another voice than none
        voice.sounds.retain(|sound| sound.voice.as_deref() != Some("robin"));
        assert_eq!(voice.next_voice(), Some("narrator"));
        assert!(voice.choice().is_none());
        assert!(voice.describe().starts_with("Language: English. 2 sounds"));
        assert_eq!(voice.next_voice(), None);
        voice.chosen = "narrator_german".into(); // from a download that had it
        voice.start_over();
        assert!(voice.choice().is_none());
        assert!(voice.describe().starts_with("There is no \"German\" here, only English."));
        assert!(voice.sounds.iter().all(|sound| sound.heard));
    }

    #[test]
    fn changes_languages() {
        let (mut voice, _) = voice(&["narrator/helmet_off_1", "narrator_german/helmet_off_1"]);
        assert_eq!(voice.choice(), Some("language"));
        assert_eq!(voice.chosen(), "English");
        assert!(voice.describe().starts_with("Language: English. Press V for German. 1 sound,"));
        assert_eq!(voice.next_voice(), Some("narrator_german"));
        assert_eq!(voice.chosen(), "German");
        assert!(voice.describe().starts_with("Language: German. Press V for English. 1 sound,"));
    }

    #[test]
    fn keeps_the_legacy_voice_apart() {
        let names = ["narrator/helmet_off_1", "narrator_german/helmet_off_1"];
        let (mut voice, _) = voice(&[names[0], names[1], "narrator_german_legacy/helmet_off_1"]);
        assert_eq!(voice.choice(), Some("language"));
        assert_eq!(voice.next_voice(), Some("narrator_german"));
        assert!(voice.describe().starts_with("Language: German. Press V for German legacy. 1 sound,"));
        assert_eq!(voice.next_voice(), Some("narrator_german_legacy"));
        assert_eq!(voice.chosen(), "German legacy");
        assert!(voice.describe().starts_with("Language: German legacy. Press V for English. 1 sound,"));
    }

    #[test]
    fn names_the_file() {
        let (mut voice, _) = voice(&["narrator-german/helmet_off_1", "boom"]);
        assert_eq!(voice.sounds[0].file(&voice.own), "suffocation/narrator-german/helmet_off_1.wav");
        voice.sounds[1].path = "my-alerts/suffocation/boom.wav".into();
        assert_eq!(voice.sounds[1].file(&voice.own), "my-alerts/suffocation/boom.wav");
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
