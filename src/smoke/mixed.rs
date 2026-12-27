//! Situations that come together: the scenarios with a twist, a death in every combination of
//! circumstances, and whole evenings that are made up at random.

use super::*;
use crate::alerts::Rule;
use crate::changes::{Changes, Setting, Trouble};

/// Seconds that the longest recording of a rule takes.
pub fn length(alert: &Alert, rule: &Rule) -> f64 {
    let start = format!("{}_", rule.name);
    let mut longest = 0.0;
    for folder in ["alerts", "addons"] {
        for path in alerts::entries(format!("{folder}/{}/narrator", alert.id).as_ref()) {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with(&start) && name.ends_with(".wav") {
                let mut head = [0; 32];
                let mut file = std::fs::File::open(&path).unwrap();
                std::io::Read::read_exact(&mut file, &mut head).unwrap();
                let a_second = u32::from_le_bytes([head[28], head[29], head[30], head[31]]);
                longest = f64::max(longest, file.metadata().unwrap().len() as f64 / f64::from(a_second));
            }
        }
    }
    if longest > 0.0 {
        longest
    } else {
        LINE
    }
}

/// Does all of these on several threads, and gathers what went wrong.
fn all_of<T: Sync>(cases: &[T], check: impl Fn(&T) -> Option<String> + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let Some(case) = cases.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    wrong.lock().unwrap().extend(check(case));
                }
            });
        }
    });
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort();
    let shown = wrong.iter().take(12).cloned().collect::<Vec<_>>().join("\n");
    assert!(wrong.is_empty(), "\n{} of {} went wrong:\n{shown}\n", wrong.len(), cases.len());
}

#[test]
fn each_scenario_stands_a_twist() {
    let twists = [
        ("hurt", Twist { hurt: true, no_report: true, ..Twist::default() }),
        ("real lengths", Twist { real_lengths: true, no_report: true, ..Twist::default() }),
        ("hiccups", Twist { hiccups: true, no_report: true, ..Twist::default() }),
        ("all of it", Twist { hurt: true, real_lengths: true, hiccups: true, no_report: true }),
    ];
    let cases: Vec<_> = twists.iter().flat_map(|twist| SCENARIOS.iter().map(move |s| (twist, s))).collect();
    all_of(&cases, |((twist_name, twist), (name, scenario, expected))| {
        TWIST.with(|current| current.set(*twist));
        let heard = scenario().heard();
        (heard != *expected)
            .then(|| format!("{name}, with {twist_name}:\n  expected {expected:?}\n  heard    {heard:?}"))
    });
}

/// What is going on when somebody drops dead.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Busy {
    Quiet,
    ArrivalBegins,
    ArrivalEnds,
    Hungry,
}

#[derive(Clone, Debug)]
struct Death {
    health: f64,
    hangar: bool,
    busy: Busy,
    reported: &'static [&'static str],
    late: bool,
    unknown: &'static [&'static str],
    dead_for: f64,
}

impl Death {
    fn happen(&self) -> Option<String> {
        const HERE: &str = "Stanton > Crusader > Orison";
        TWIST.with(|twist| twist.set(Twist { real_lengths: true, no_report: true, ..Twist::default() }));
        let mut world = World::on_foot();
        world.set(&[("health", is(self.health))]);
        world.run(3.0);
        match self.busy {
            Busy::ArrivalBegins => begin_arrival(&mut world),
            Busy::ArrivalEnds => {
                begin_arrival(&mut world);
                world.run(world.speaking.map_or(0.0, |(ends, _)| ends - world.now) - 1.0);
            }
            Busy::Hungry => {
                world.set(&[("food", is(9.0))]);
                world.run(12.0);
            }
            Busy::Quiet => {}
        }
        world.set(&[("armistice", yes(!self.hangar))]);
        world.forget(self.unknown);
        world.run(2.0);
        let before = world.heard();
        world.set(&[("health", is(0.0))]);
        if self.late {
            world.run(1.0);
        }
        self.reported.iter().for_each(|event| world.event(event));
        world.run(self.dead_for - if self.late { 1.0 } else { 0.0 });
        let dead = world.heard();
        world.wake_up("Stanton", HERE);
        world.run(8.0);
        let awake = world.heard();
        let right = (self.busy == Busy::Quiet) == before.is_empty()
            && dead == ["out-of-the-blue/gone"]
            && awake == ["out-of-the-blue/back"];
        (!right).then(|| format!("{self:?}:\n  before {before:?}, dead {dead:?}, awake {awake:?}"))
    }
}

/// Someone at 98 of 100 health was the one who found out that this needs to be tested.
#[test]
fn he_is_surprised_in_every_combination() {
    let mut cases = Vec::new();
    for health in [98.0, 30.0] {
        for hangar in [false, true] {
            for busy in [Busy::Quiet, Busy::ArrivalBegins, Busy::ArrivalEnds, Busy::Hungry] {
                for (reported, late) in
                    [(&[][..], false), (&["downed"], false), (&["dead"], true), (&["downed", "dead"], false)]
                {
                    for unknown in [&[][..], &["helmet", "body_temperature", "breathable"]] {
                        for dead_for in [3.0, 19.0] {
                            cases.push(Death { health, hangar, busy, reported, late, unknown, dead_for });
                        }
                    }
                }
            }
        }
    }
    all_of(&cases, Death::happen);
}

/// The same numbers each time, so that what goes wrong can be repeated.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % sides
    }

    fn between(&mut self, low: usize, high: usize) -> f64 {
        (low + self.roll(high - low)) as f64
    }
}

/// An evening, with all that was said and what has to be true about it.
struct Evening {
    world: World,
    dice: Dice,
    stations: Vec<String>, // in Stanton
    diary: Vec<String>,
    wrong: Vec<String>,
    told: BTreeSet<String>,
    dead: bool,
    aboard: bool,
    last_death: f64,
    last_joke: f64,
}

impl Evening {
    fn new(seed: u64) -> Evening {
        TWIST.with(|twist| {
            twist.set(Twist {
                real_lengths: true,
                hiccups: seed % 2 == 1,
                hurt: seed % 3 == 1,
                no_report: true,
            })
        });
        let stations = places().into_iter().filter_map(|(_, levels)| match &levels[..] {
            [place] => Some(place.clone()),
            [system, place @ ..] if system == "Stanton" => Some(place.join(" > ")),
            _ => None,
        });
        Evening {
            world: World::on_foot(),
            dice: Dice(seed * 7919 + 1),
            stations: stations.collect(),
            diary: Vec::new(),
            wrong: Vec::new(),
            told: BTreeSet::new(),
            dead: false,
            aboard: false,
            last_death: -1000.0,
            last_joke: -1000.0,
        }
    }

    fn note(&mut self, text: String) {
        self.diary.push(format!("{:7.2} {text}", self.world.now));
    }

    fn demand(&mut self, right: bool, what: &str) {
        if !right {
            self.wrong.push(what.into());
            self.note(format!("WRONG: {what}"));
        }
    }

    /// Lets time pass, and looks at each remark. All of them are returned.
    fn run(&mut self, seconds: f64) -> Vec<String> {
        let mut all = Vec::new();
        let end = self.world.now + seconds;
        while self.world.now < end {
            self.world.run(TICK);
            for said in self.world.heard() {
                self.note(format!("  \"{said}\""));
                let alert = said.split('/').next().unwrap();
                let now = self.world.now;
                if self.dead {
                    let fits = ["last-words", "out-of-the-blue"].contains(&alert) && !said.ends_with("/back");
                    self.demand(fits, "only a death is worth a word while dead");
                } else {
                    self.demand(alert != "last-words" && !said.ends_with("/gone"), "nobody is dead");
                }
                if alert == "arrivals" {
                    self.demand(now - self.last_death >= 90.0, "no travel story so soon after a death");
                    let first = self.told.insert(said.clone());
                    self.demand(first, "each place only once");
                }
                let ship = ["fuel", "landing-gear", "ship-damage", "take-off", "falling", "quantum-travel"];
                self.demand(self.aboard || !ship.contains(&alert), "about a ship, but on foot");
                if said == "out-of-the-blue/gone" {
                    self.last_joke = now;
                }
                all.push(said);
            }
        }
        all
    }

    fn station(&mut self) -> String {
        let number = self.dice.roll(self.stations.len());
        self.stations[number].clone()
    }

    /// Dead for a while, and up again at some station.
    fn wake_up(&mut self, joked: bool) {
        let station = self.station();
        self.note(format!("wakes up at {station}"));
        self.dead = false;
        self.aboard = false;
        self.world.forget(&["role", "landed", "vehicle", "in_vehicle", "speed", "gear"]);
        self.world.wake_up("Stanton", &station);
        let heard = self.run(40.0);
        let back = heard.iter().filter(|said| *said == "out-of-the-blue/back").count();
        self.demand(back == usize::from(joked), "every joke has its end, and no other death has one");
    }

    fn drop_dead(&mut self) {
        let due = self.world.now - self.last_joke > 300.0;
        let let_go = self.world.now - self.last_joke < 290.0;
        self.note("drops dead".into());
        self.dead = true;
        self.last_death = self.world.now;
        self.world.set(&[("health", is(0.0))]);
        match self.dice.roll(4) {
            0 => {}
            1 => self.world.event("downed"),
            2 => self.world.event("dead"),
            _ => ["downed", "dead"].iter().for_each(|event| self.world.event(event)),
        }
        let mut heard = self.run(3.0);
        self.demand(!due || heard == ["out-of-the-blue/gone"], "he is surprised, and at once");
        let more = self.dice.between(0, 60);
        heard.extend(self.run(more));
        self.demand(!let_go || heard.is_empty(), "not again so soon");
        self.demand(heard.len() <= 1, "one word about it is enough");
        self.wake_up(!heard.is_empty());
    }

    fn crash(&mut self) {
        self.note("crashes".into());
        self.dead = true;
        self.last_death = self.world.now;
        self.world.line(CRASH);
        self.world.line(BLOWN_UP);
        self.world.die();
        let pause = self.dice.between(5, 40);
        let heard = self.run(pause);
        let words = heard.len() == 1 && heard[0].starts_with("last-words/crashed");
        self.demand(words, "a crash gets its last words, and nothing else");
        self.wake_up(false);
    }

    fn next(&mut self) {
        let pause = self.dice.between(5, 200);
        match (self.aboard, self.dice.roll(6)) {
            (false, 0 | 1) => self.drop_dead(),
            (false, 2) => {
                let health = self.dice.between(26, 100);
                self.note(format!("is hurt: {health}"));
                self.world.set(&[("health", is(health))]);
                self.run(pause);
            }
            (false, 3 | 4) => {
                self.note("takes off".into());
                self.aboard = true;
                self.world.sit_down(true);
                self.run(100.0);
                self.world.take_off();
                self.run(pause);
            }
            (true, 0) => self.crash(),
            (true, 1 | 2) => {
                let station = self.station();
                self.note(format!("flies to {station}"));
                self.world.set(&[("quantum", word("traveling")), ("speed", is(200_000.0))]);
                self.run(80.0);
                self.world.set(&[("quantum", word("idle")), ("speed", is(100.0))]);
                self.world.go("Stanton", &station);
                self.run(pause);
            }
            (true, 3 | 4) => {
                self.note("lands in a hangar".into());
                self.world.set(&[("armistice", yes(true)), ("gear", word("deployed")), ("speed", is(20.0))]);
                self.run(20.0);
                self.world.land();
                self.world.set(&[("armistice", yes(false))]);
                self.run(10.0);
                self.world.event("leave_seat");
                self.world.forget(&["role", "landed", "vehicle", "speed", "gear", "hull", "shields"]);
                self.world.set(&[("in_vehicle", yes(false)), ("movement", word("on_foot"))]);
                self.aboard = false;
                self.run(pause);
            }
            _ => {
                self.run(pause);
            }
        }
    }
}

/// To try more evenings than usual: set EVENINGS=300 before `cargo test evenings`.
#[test]
fn whole_evenings_make_sense() {
    let number = std::env::var("EVENINGS").ok().and_then(|number| number.parse().ok());
    let seeds: Vec<u64> = (0..number.unwrap_or(18)).collect();
    all_of(&seeds, |&seed| {
        let mut evening = Evening::new(seed);
        for _ in 0..40 {
            evening.next();
            if !evening.wrong.is_empty() {
                let from = evening.diary.len().saturating_sub(14);
                return Some(format!("evening {seed}:\n{}", evening.diary[from..].join("\n")));
            }
        }
        None
    });
}

/// Some value that a player could type for this setting.
fn some_value(dice: &mut Dice, setting: &Setting) -> String {
    let one_of = |dice: &mut Dice, values: &[&str]| values[dice.roll(values.len())].to_string();
    match setting.key.as_str() {
        "after" | "ends" | "within" => one_of(dice, &["0", "0.5", "3", "40", "900"]),
        "repeat" => one_of(dice, &["never", "1", "5, 60", "3, 2, 1", "300"]),
        "patience" => one_of(dice, &["1", "2", "7"]),
        "priority" => one_of(dice, &["low", "normal", "high"]),
        _ => {
            let limit: f64 = setting.default.parse().unwrap();
            (limit * dice.between(0, 30) / 10.0 + dice.between(0, 5)).to_string()
        }
    }
}

/// The player edits alerts all the time while they speak. Whatever comes of that, nothing breaks, a
/// report of it says the same again, and all defaults can be put back.
#[test]
fn evenings_with_edits_play_back() {
    let number = std::env::var("EVENINGS").ok().and_then(|number| number.parse().ok());
    let seeds: Vec<u64> = (0..number.unwrap_or(6)).collect();
    all_of(&seeds, |&seed| {
        let mut evening = Evening::new(seed);
        let mut dice = Dice(seed + 77);
        let mut changes = Changes::default();
        evening.world.alerts = Rc::new(supplied());
        evening.world.report = Some(Report::new(Box::new(evening.world.paper.clone()), "Smoke", "today"));
        for _ in 0..12 {
            for _ in 0..dice.roll(12) {
                let alerts = Rc::get_mut(&mut evening.world.alerts).unwrap();
                let alert = &alerts[dice.roll(alerts.len())];
                let Setting { rule, key, .. } = &alert.settings[dice.roll(alert.settings.len())].clone();
                let setting = alert.settings.iter().find(|s| s.rule == *rule && s.key == *key).unwrap();
                let value = some_value(&mut dice, setting);
                changes.set(alert, rule, key, (dice.roll(5) > 0).then_some(&value)).unwrap();
                assert_eq!(changes.apply(alerts), Trouble::default());
                evening.world.report.iter_mut().for_each(|report| report.changes(alerts));
                evening.world.run(1.0);
            }
            evening.next();
        }
        let text = evening.world.paper.text();
        let (then, now) = (report::then(&text).unwrap(), report::now(&text, supplied()).unwrap());
        let alerts = Rc::get_mut(&mut evening.world.alerts).unwrap();
        changes = Changes::default();
        changes.apply(alerts);
        let same = alerts.iter().zip(supplied()).all(|(a, b)| *a.settings == *b.settings);
        if then != now || !same || then.is_empty() {
            let at = then.iter().zip(&now).position(|(a, b)| a != b);
            return Some(format!("evening {seed}: {} and {} said, first at {at:?}", then.len(), now.len()));
        }
        None
    });
}
