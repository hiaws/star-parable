//! Where the pilot arrives: a place, once per session, and the system at the end of a jump tunnel.
//!
//! A place is told a while after the pilot got there, never during a fight, and only after a quantum
//! jump or a jump tunnel: the game can take minutes to name the place where the pilot spawned.
//! The places come from `[place ...]` in the alerts.
//!
//! It also knows whether the place is a safe one, see `safe_place`.

use crate::alerts::{Part, Place};
use crate::facts::{Facts, Value};
use std::collections::{HashMap, HashSet};

const STAY: f64 = 30.0; // the pilot must be at a place this long before it is told
const CALM: f64 = 90.0; // and this long after the last sign of a fight
const GAP: f64 = 240.0; // between two arrivals, the jump tunnel included
const HOLD: f64 = 60.0; // how long the facts stay, so that a line can wait for another one to end
const GRACE: f64 = 45.0; // after a spawn: nothing counts as travel
const BACK: f64 = 120.0; // after a death: whoever turns up in another system by then woke up there
const SAME_JUMP: f64 = 300.0; // signs of a jump to the same system within this time are one jump

/// The game writes this when the pilot gets near a gateway station, also in the jump tunnel, at the
/// moment the tunnel passes to the other system: `Location[RR_JP_NyxCastra]` is in Nyx.
const GATEWAY: &str = "Location[RR_JP_";

#[derive(Default)]
pub struct Arrivals {
    playing: bool,
    told: HashSet<String>,      // places told, or where the pilot spawned, this session
    here: HashMap<String, f64>, // places the pilot is at, and since when
    grace: Option<f64>,         // until when nothing counts as travel
    traveled: bool,             // since the last spawn; until then, places count as told
    looked: f64,                // the last time we looked at the facts
    fight: Option<f64>,         // the last sign of a fight
    last: Option<f64>,          // when we last told of an arrival or a jump
    arrived: Option<(String, f64)>, // the fact `arrived`, and since when
    jump: Option<(String, f64)>, // the fact `jump_to`, and since when
    last_jump: Option<(String, f64)>, // where the last jump went, and when
    system: Option<String>,     // where telemetry last said the pilot is: "nyx"
    health: Option<f64>,        // the last one known: the character is gone for a moment before waking up
    hull: Option<f64>,
    down: Option<f64>,     // the last sign of being dead or knocked out
    gone: bool,            // whether telemetry has no character right now
    safe: Option<String>,  // the place that has an armistice zone, or where the pilot woke up
    woke: bool,            // the place where the pilot woke up is not known yet
    is_safe: Option<bool>, // the fact `safe_place`
}

impl Arrivals {
    /// The two facts: `arrived` and `jump_to`.
    pub fn facts(&self) -> [(&'static str, Option<Value>); 2] {
        let text = |fact: &Option<(String, f64)>| fact.as_ref().map(|(name, _)| Value::Text(name.clone()));
        [("arrived", text(&self.arrived)), ("jump_to", text(&self.jump))]
    }

    /// Whether the pilot is in an armistice zone, or at a place that has one. The hangar of a
    /// station has none, and nothing says that it is a hangar. But whoever flies in passes the zone
    /// around the station, and the game calls all of it the same place.
    pub fn safe_place(&self) -> Option<Value> {
        self.is_safe.map(Value::YesNo)
    }

    fn look_for_safety(&mut self, facts: &Facts) {
        let armistice = match facts.get("armistice") {
            Some(Value::YesNo(yes)) => *yes,
            _ => return self.is_safe = None,
        };
        let place = match facts.get("location_id") {
            Some(Value::Text(place)) => place,
            _ => return self.is_safe = Some(armistice),
        };
        // Whoever logs in or wakes up does so in a bed: at a station, or in a ship far from anywhere.
        let bed = std::mem::take(&mut self.woke) && place.split('>').count() >= 3;
        if armistice || bed {
            self.safe = Some(place.clone());
        } else if self.safe.as_ref() != Some(place) {
            self.safe = None;
        }
        self.is_safe = Some(self.safe.is_some());
    }

    /// How the player got into the game, from `visits`: None while not in it.
    pub fn entered(&mut self, way: Option<&str>, now: f64) {
        let playing = way.is_some();
        if playing && !self.playing {
            if way == Some("first") {
                self.told.clear(); // a new session
            }
            self.spawned(now);
        }
        if !playing {
            self.here.clear();
            self.system = None;
            self.health = None;
            self.hull = None;
            self.down = None;
            self.arrived = None;
            self.jump = None;
            self.safe = None;
            self.is_safe = None;
        }
        self.playing = playing;
    }

    /// A moment from telemetry, by its name.
    pub fn event(&mut self, event: &str, now: f64) {
        match event {
            "spawn" | "respawn" => self.spawned(now),
            "downed" | "dead" => {
                self.fight = Some(now);
                self.down = Some(now);
            }
            _ => {}
        }
    }

    /// A line that was added to Game.log.
    pub fn line(&mut self, line: &str, now: f64) {
        if !line.contains("<RequestLocationInventory>") {
            return;
        }
        let rest = match line.split_once(GATEWAY) {
            Some((_, rest)) => rest,
            None => return,
        };
        // The system is the first word: "NyxCastra" is in Nyx.
        let mut chars = rest.char_indices();
        let first = chars.next().map_or(0, |(_, c)| c.len_utf8());
        let end = chars.find(|(_, c)| !c.is_ascii_lowercase()).map_or(rest.len(), |(at, _)| at.max(first));
        let system = rest[..end].to_lowercase();
        if !system.is_empty() && self.system.as_ref().map_or(false, |here| *here != system) {
            self.jumped(system, now);
        }
    }

    /// Looks at the facts from telemetry. `places` are those of the alerts that are on.
    pub fn update(&mut self, facts: &Facts, places: &[&Place], now: f64) {
        for fact in [&mut self.arrived, &mut self.jump] {
            if fact.as_ref().map_or(false, |(_, since)| now - since >= HOLD) {
                *fact = None;
            }
        }
        let passed = now - std::mem::replace(&mut self.looked, now);
        if !self.playing {
            return;
        }

        // Signs of a fight.
        let warned = ["warning.hit", "warning.missile"].iter().any(|name| {
            let level = facts.text(name);
            level == "minor" || level == "major"
        });
        let number = |name| match facts.get(name) {
            Some(Value::Number(number)) => Some(*number),
            _ => None,
        };
        let (health, hull) = (number("health"), number("hull"));
        let fell = |old: Option<f64>, new: Option<f64>| matches!((old, new), (Some(old), Some(new)) if new < old - 0.5);
        if warned || fell(self.health, health) || fell(self.hull, hull) {
            self.fight = Some(now);
        }
        // Dead, or gone since: not the way anybody travels.
        if health.map_or(self.down.is_some(), |health| health <= 0.0) {
            self.down = Some(now);
        } else if self.down.map_or(false, |down| now - down >= BACK) {
            self.down = None; // somebody helped
        }
        // Coming back to life is a spawn, which the game does not always report.
        let alive = health.map_or(false, |health| health > 0.0);
        let was_dead = self.health.map_or(false, |health| health <= 0.0);
        if alive && (was_dead || self.gone && self.down.is_some()) {
            self.spawned(now);
        }
        self.gone = health.is_none();
        self.health = health.or(self.health);
        self.hull = hull;
        self.look_for_safety(facts);

        let levels = levels(facts);
        if levels.is_empty() {
            // While the places are not known, the time does not count. It must not start anew either:
            // telemetry can forget the pilot for a moment, again and again.
            if self.in_grace(now) {
                self.grace = self.grace.map(|until| until + passed);
            }
            return;
        }
        let system = system_of(&levels[0]);
        if self.system.as_ref().map_or(false, |here| *here != system) {
            self.jumped(system.clone(), now);
        }
        self.system = Some(system);

        // Where the pilot is: name, how deep in the location, and the order in the file.
        let mut found: Vec<(&str, usize, usize)> = Vec::new();
        for (order, place) in places.iter().enumerate() {
            if let Some(depth) = place.matches.iter().filter_map(|parts| depth(parts, &levels)).max() {
                found.push((&place.name, depth, order));
            }
        }
        self.here.retain(|name, _| found.iter().any(|(here, ..)| here == name));
        for (name, ..) in &found {
            self.here.entry(name.to_string()).or_insert(now);
            if !self.traveled {
                self.told.insert(name.to_string());
            }
        }

        // After the places: this one is where the jump starts.
        let traveling = facts.text("quantum") == "traveling";
        self.traveled |= traveling && !self.in_grace(now);

        let calm = self.fight.map_or(true, |fight| now - fight >= CALM);
        let quiet = self.last.map_or(true, |last| now - last >= GAP);
        if !calm || !quiet || traveling || self.arrived.is_some() || self.jump.is_some() {
            return;
        }
        let due = found.iter().filter(|(name, ..)| {
            !self.told.contains(*name) && self.here.get(*name).map_or(false, |since| now - since >= STAY)
        });
        // The deepest place first: the station before the planet it is on.
        if let Some((name, ..)) = due.max_by_key(|(_, depth, order)| (*depth, std::cmp::Reverse(*order))) {
            // The planet around the station, too: minutes later, it would be no arrival any more.
            self.told.extend(found.iter().map(|(name, ..)| name.to_string()));
            self.arrived = Some((name.to_string(), now));
            self.last = Some(now);
        }
    }

    fn spawned(&mut self, now: f64) {
        self.grace = Some(now + GRACE);
        self.traveled = false;
        self.arrived = None;
        self.down = None;
        self.woke = true;
    }

    fn in_grace(&self, now: f64) -> bool {
        self.grace.map_or(false, |until| now < until)
    }

    fn jumped(&mut self, system: String, now: f64) {
        if self.in_grace(now) {
            return;
        }
        if self.down.map_or(false, |down| now - down < BACK) {
            return self.spawned(now); // woke up in a bed over there
        }
        if let Some((known, at)) = &self.last_jump {
            if *known == system && now - at < SAME_JUMP {
                return;
            }
        }
        self.traveled = true;
        self.last_jump = Some((system.clone(), now));
        self.jump = Some((system, now));
        self.arrived = None;
        self.last = Some(now);
        self.here.clear();
    }
}

/// Each level of the location, outermost first: its internal name and the one shown.
fn levels(facts: &Facts) -> Vec<Vec<String>> {
    let split = |name| match facts.get(name) {
        Some(Value::Text(text)) => text.split(" > ").map(String::from).collect(),
        _ => Vec::new(),
    };
    let (ids, names): (Vec<String>, Vec<String>) = (split("location_id"), split("location"));
    (0..ids.len().max(names.len()))
        .map(|level| ids.get(level).into_iter().chain(names.get(level)).cloned().collect())
        .collect()
}

/// "nyx" for `NyxSolarSystem` or "Nyx System".
fn system_of(level: &[String]) -> String {
    let id = level.iter().find_map(|name| name.strip_suffix("SolarSystem"));
    let name = id.or_else(|| level.last().and_then(|name| name.split_whitespace().next()));
    name.unwrap_or_default().to_lowercase()
}

/// How deep the last part fits, if each part fits a deeper level than the one before.
fn depth(parts: &[Part], levels: &[Vec<String>]) -> Option<usize> {
    let mut parts = parts.iter().peekable();
    for (depth, level) in levels.iter().enumerate() {
        if let Some(part) = parts.peek() {
            if level.iter().any(|name| part.fits(name)) {
                parts.next();
                if parts.peek().is_none() {
                    return Some(depth);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::{self, Alert};

    fn alert() -> Alert {
        alerts::from_text(
            "arrivals",
            "[place delamar]\nmatch = Nyx > =Delamar\n\
             [place levski]\nmatch = Nyx > Levski\n\
             [place keeger_belt]\nmatch = Keeger\n\
             [place hurston]\nmatch = =Hurston\n\
             [place lorville]\nmatch = Lorville\n\
             [place stanton_gateway]\nmatch = Pyro > Stanton Gateway\nmatch = RR_JP_PyroStanton\n\
             [levski]\nwhen = arrived is levski\n",
        )
    }

    struct Pilot {
        arrivals: Arrivals,
        facts: Facts,
        alert: Alert,
        time: f64,
        known: [Option<Value>; 2], // the facts as the last step left them
    }

    impl Pilot {
        /// Enters the game here.
        fn new(ids: &str, names: &str) -> Pilot {
            let mut pilot = Pilot {
                arrivals: Arrivals::default(),
                facts: Facts::default(),
                alert: alert(),
                time: 0.0,
                known: [None, None],
            };
            pilot.facts.set("health", Some(Value::Number(100.0)));
            pilot.go(ids, names);
            pilot.arrivals.entered(Some("first"), 0.0);
            pilot
        }

        fn go(&mut self, ids: &str, names: &str) {
            self.facts.set("location_id", Some(Value::Text(ids.into())));
            self.facts.set("location", Some(Value::Text(names.into())));
        }

        /// The same with a quantum jump, which takes no time here.
        fn fly(&mut self, ids: &str, names: &str) {
            for quantum in ["traveling", "idle"] {
                self.set("quantum", Value::Text(quantum.into()));
                self.arrivals.update(&self.facts, &[], self.time);
            }
            self.go(ids, names);
        }

        fn set(&mut self, name: &str, value: Value) {
            self.facts.set(name, Some(value));
        }

        /// Each arrival or jump in these seconds, with its time.
        fn wait(&mut self, seconds: f64) -> Vec<(f64, String)> {
            let mut told = Vec::new();
            let end = self.time + seconds;
            while self.time < end {
                self.time += 0.5;
                let places: Vec<&Place> = self.alert.places.iter().collect();
                self.arrivals.update(&self.facts, &places, self.time);
                for ((name, value), known) in self.arrivals.facts().into_iter().zip(&mut self.known) {
                    if let (Some(Value::Text(text)), None) = (&value, &known) {
                        told.push((self.time, format!("{name} {text}")));
                    }
                    *known = value;
                }
            }
            told
        }
    }

    const KEEGER: (&str, &str) = (
        "NyxSolarSystem > NyxStar > AsteroidClusterBase_Nyx_Social_Keeger_001",
        "Nyx System > Nyx > People's Service Station Alpha",
    );
    const LEVSKI: (&str, &str) =
        ("NyxSolarSystem > NyxStar > Delamar > Levski", "Nyx System > Nyx > Delamar > Levski");

    #[test]
    fn parts_fit_whole_words() {
        let part = |text: &str| Part {
            text: text.trim_start_matches('=').to_lowercase(),
            whole: text.starts_with('='),
        };
        assert!(part("Pyro I").fits("Pyro I"));
        assert!(!part("Pyro I").fits("Pyro IV"));
        assert!(part("Keeger").fits("AsteroidClusterBase_Nyx_Social_Keeger_001"));
        assert!(part("Rat's Nest").fits("Rat's Nest"));
        assert!(!part("=ArcCorp").fits("ArcCorp Mining Area 045"));
        assert!(part("=arccorp").fits("ArcCorp"));
        assert!(part("GrimHEX").fits("Grimhex"));
        assert!(part("Nyx").fits("NyxSolarSystem"));
        assert!(part("Pyro").fits("RR_JP_StantonPyro"));
        assert!(!part("Stan").fits("RR_JP_StantonPyro"));
        assert!(part("Ruin Station").fits("Ruin Station"));
    }

    #[test]
    fn the_spawn_point_is_never_told() {
        let mut pilot = Pilot::new(KEEGER.0, KEEGER.1);
        assert_eq!(pilot.wait(600.0), []);
    }

    /// The program was started while the pilot was in Lorville, and told of Lorville and then of Hurston:
    /// the game can take its time to name a place, or name only a part of it.
    #[test]
    fn a_place_that_the_game_names_late_is_no_arrival() {
        let system = "Stanton System";
        let hurston = "Stanton System > Stanton > Hurston";
        let lorville = "Stanton System > Stanton > Hurston > Lorville";
        let lorville_alone = "Stanton System > Stanton > Lorville";
        for way in [
            [system, lorville, lorville], // he told of Lorville, and four minutes later of Hurston
            [system, hurston, lorville],
            [hurston, hurston, lorville],
            [lorville_alone, hurston, lorville],
            [lorville, system, lorville],
        ] {
            let mut pilot = Pilot::new(way[0], way[0]);
            for place in way {
                pilot.go(place, place);
                assert_eq!(pilot.wait(600.0), [], "{way:?}");
            }
            // The next journey counts again, but not back to where it began.
            pilot.fly("NyxSolarSystem > NyxStar > Levski", "Nyx System > Nyx > Levski");
            assert_eq!(pilot.wait(600.0).len(), 2, "{way:?}"); // the other system, and Levski
            pilot.fly(lorville, lorville);
            assert_eq!(pilot.wait(600.0).len(), 1, "{way:?}"); // only the system
        }
    }

    #[test]
    fn the_station_is_told_and_the_planet_with_it_is_not() {
        let mut pilot = Pilot::new(KEEGER.0, KEEGER.1);
        pilot.wait(100.0);
        pilot.fly(LEVSKI.0, LEVSKI.1);
        let told = pilot.wait(600.0);
        assert_eq!(told, [(130.5, "arrived levski".into())]);
        // Once a session.
        pilot.fly(KEEGER.0, KEEGER.1);
        pilot.wait(600.0);
        pilot.fly(LEVSKI.0, LEVSKI.1);
        assert_eq!(pilot.wait(600.0), []);
    }

    #[test]
    fn a_short_visit_is_not_told() {
        let mut pilot = Pilot::new(KEEGER.0, KEEGER.1);
        pilot.wait(100.0);
        pilot.fly(LEVSKI.0, LEVSKI.1);
        assert_eq!(pilot.wait(25.0), []);
        pilot.fly(KEEGER.0, KEEGER.1);
        assert_eq!(pilot.wait(300.0), []);
    }

    #[test]
    fn a_fight_comes_first() {
        let mut pilot = Pilot::new(KEEGER.0, KEEGER.1);
        pilot.wait(100.0);
        pilot.fly(LEVSKI.0, LEVSKI.1);
        pilot.wait(30.0);
        pilot.set("warning.hit", Value::Text("major".into()));
        pilot.wait(20.0);
        pilot.set("warning.hit", Value::Text("ok".into()));
        assert_eq!(pilot.wait(200.0), [(240.0, "arrived levski".into())]);
    }

    #[test]
    fn waking_up_somewhere_else_is_no_arrival() {
        let mut pilot = Pilot::new(LEVSKI.0, LEVSKI.1);
        pilot.wait(100.0);
        pilot.set("health", Value::Number(0.0));
        pilot.wait(10.0);
        pilot.go(KEEGER.0, KEEGER.1);
        pilot.wait(5.0);
        pilot.set("health", Value::Number(100.0));
        assert_eq!(pilot.wait(600.0), []);
    }

    #[test]
    fn the_tunnel_tells_where_it_leads() {
        let mut pilot = Pilot::new(KEEGER.0, KEEGER.1);
        pilot.wait(100.0);
        // A visit to a gateway of this system.
        let gateway = "<2026-08-26T21:33:32.000Z> [Notice] <RequestLocationInventory> Player[x] requested \
                       inventory for Location[RR_JP_NyxCastra] [Team_CoreGameplayFeatures][Inventory]";
        pilot.arrivals.line(gateway, pilot.time);
        assert_eq!(pilot.wait(1.0), []);
        // In the tunnel, at the moment it passes to Pyro.
        pilot.arrivals.line(&gateway.replace("NyxCastra", "PyroNyx"), pilot.time);
        assert_eq!(pilot.wait(1.0), [(101.5, "jump_to pyro".into())]);
        // Telemetry follows, and it is still the same jump.
        pilot.go("PyroSolarSystem > Pyro > RR_JP_PyroStanton", "Pyro System > Pyro > Stanton Gateway");
        let told = pilot.wait(600.0);
        // The gateway waits for the tunnel line to be some minutes old.
        assert_eq!(told, [(341.0, "arrived stanton_gateway".into())]);
    }

    #[test]
    fn telemetry_alone_notices_a_jump() {
        let mut pilot = Pilot::new(KEEGER.0, KEEGER.1);
        pilot.wait(100.0);
        pilot.go("PyroSolarSystem > Pyro", "Pyro System > Pyro");
        assert_eq!(pilot.wait(10.0), [(100.5, "jump_to pyro".into())]);
    }

    /// As in a recording: health falls to 0, the character is gone for a moment, and is then back
    /// in full health at home, without any event for that. Neither the system nor the place counts.
    #[test]
    fn dying_in_one_system_and_waking_up_in_another() {
        let grimhex = ("StantonSolarSystem > Yela > GrimHEX", "Stanton System > Yela > GrimHEX");
        let cases = [("dead", 0.0), ("downed", 0.0), ("downed", 100.0)];
        let ways = [(grimhex, KEEGER), (grimhex, LEVSKI), (KEEGER, LEVSKI)];
        for ((event, health), (from, to)) in cases.iter().flat_map(|&case| ways.map(|way| (case, way))) {
            let mut pilot = Pilot::new(from.0, from.1);
            pilot.wait(100.0);
            pilot.set("health", Value::Number(health));
            pilot.arrivals.event(event, pilot.time);
            assert_eq!(pilot.wait(20.0), []);
            for name in ["health", "location", "location_id"] {
                pilot.facts.set(name, None);
            }
            assert_eq!(pilot.wait(2.0), []);
            pilot.set("health", Value::Number(100.0));
            pilot.go(to.0, to.1);
            assert_eq!(pilot.wait(600.0), [], "{event} {health} {}", to.1);
            // Later jumps count again.
            pilot.go("PyroSolarSystem > Pyro", "Pyro System > Pyro");
            assert_eq!(pilot.wait(10.0).len(), 1);
        }
    }

    #[test]
    fn a_new_session_starts_over() {
        let mut pilot = Pilot::new(KEEGER.0, KEEGER.1);
        pilot.wait(100.0);
        pilot.fly(LEVSKI.0, LEVSKI.1);
        assert_eq!(pilot.wait(600.0).len(), 1);
        for (way, heard) in [("again", 0), ("first", 1)] {
            pilot.arrivals.entered(None, pilot.time);
            pilot.go(KEEGER.0, KEEGER.1);
            pilot.arrivals.entered(Some(way), pilot.time);
            pilot.wait(100.0);
            pilot.fly(LEVSKI.0, LEVSKI.1);
            assert_eq!(pilot.wait(600.0).len(), heard, "{way}");
        }
    }

    /// As the log had it on December 23 and 24, 2026.
    #[test]
    fn a_hangar_is_as_safe_as_its_station() {
        const STATION: &str = "NyxSolarSystem > NyxStar > AsteroidClusterBase_Nyx_Social_Keeger_001";
        let mut arrivals = Arrivals::default();
        let mut facts = Facts::default();
        let mut now = 0.0;
        let mut at = |arrivals: &mut Arrivals, place: Option<&str>, armistice: Option<bool>| {
            facts.set("location_id", place.map(|place| Value::Text(place.into())));
            facts.set("armistice", armistice.map(Value::YesNo));
            facts.set("health", armistice.map(|_| Value::Number(100.0)));
            now += 1.0;
            arrivals.update(&facts, &[], now);
            arrivals.safe_place()
        };
        let (yes, no) = (Some(Value::YesNo(true)), Some(Value::YesNo(false)));
        assert_eq!(at(&mut arrivals, Some(STATION), Some(true)), None); // not in the game
        arrivals.entered(Some("first"), 0.0);
        assert_eq!(at(&mut arrivals, Some(STATION), Some(false)), yes); // logged in in the hangar
        assert_eq!(at(&mut arrivals, Some("NyxSolarSystem"), Some(false)), no); // off into space
        assert_eq!(at(&mut arrivals, Some(STATION), Some(false)), no); // near it, but not yet there
        assert_eq!(at(&mut arrivals, Some(STATION), Some(true)), yes); // flying in
        assert_eq!(at(&mut arrivals, Some(STATION), Some(false)), yes); // in the hangar
        assert_eq!(at(&mut arrivals, None, None), None); // dead, and between two lives
        assert_eq!(at(&mut arrivals, Some(STATION), Some(false)), yes);
        assert_eq!(at(&mut arrivals, Some("NyxSolarSystem > NyxStar > Nyx1"), Some(false)), no);
        arrivals.entered(None, 0.0);
        assert_eq!(at(&mut arrivals, Some(STATION), Some(true)), None);
        arrivals.entered(Some("again"), 0.0);
        assert_eq!(at(&mut arrivals, Some("NyxSolarSystem"), Some(false)), no); // in a ship's bed
    }
}
