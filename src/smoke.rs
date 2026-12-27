//! Smoke tests: every rule of every alert we supply has to speak, with all of them switched on
//! together, in a game that is put together like the real one in main.rs. A new rule needs a scenario
//! here, or `every_rule_has_spoken` fails.
//!
//! A scenario lists all that is said, in order. So it also fails if another alert interferes.

use crate::alerts::{self, Alert, Moment};
use crate::arrivals::Arrivals;
use crate::contracts::Contracts;
use crate::engine::{Engine, Speaking};
use crate::facts::{Facts, Value};
use crate::report::{self, tests::Paper, Report};
use crate::visits::Visits;
use crate::{gamelog, telemetry};
use std::collections::BTreeSet;
use std::rc::Rc;

const TICK: f64 = 0.25;
const LINE: f64 = 4.0; // how long each remark takes, unless a twist says otherwise

const CRASH: &str = "<2026-11-25T08:30:18.004Z> [Notice] <FatalCollision> Fatal Collision occured for vehicle \
     CRUS_Starfighter_Inferno_948731411748 [Part: body, Pos: x: 1.0, y: 2.0, z: 3.0, Zone: pyro4, PlayerPilot: 1] \
     after hitting entity: UNKNOWN [Zone: UNKNOWN State: ]. [Team_CGP4][Vehicle]";
const BLOWN_UP: &str = "<2026-11-25T08:30:18.304Z> [Notice] <[ActorState] Dead> [ACTOR STATE]\
     [CSCActorControlStateDead::PrePhysicsUpdate] Actor 'Me' [1] ejected from zone \
     'CRUS_Starfighter_Inferno_948731411748' [2] to zone 'pyro4' [3] due to previous zone being in a \
     destroyed vehicle with detached interior. [Team_ActorFeatures][Actor]";
const GAME_CRASH: &str = "Cloud Imperium Games public crash handler taking over...";

mod mixed;

/// What makes a scenario more like real life.
#[derive(Clone, Copy, Default)]
struct Twist {
    hurt: bool,         // never quite healthy
    real_lengths: bool, // each remark takes as long as its longest recording
    hiccups: bool,      // telemetry forgets the pilot for a moment, again and again
    no_report: bool,    // which takes most of the time
}

thread_local! {
    /// The twist for each world that is made from now on.
    static TWIST: std::cell::Cell<Twist> = std::cell::Cell::new(Twist::default());
    /// The same alerts for all worlds.
    static SUPPLIED: Rc<Vec<Alert>> = Rc::new(supplied());
}

struct World {
    twist: Twist,
    alerts: Rc<Vec<Alert>>,
    engine: Engine,
    facts: Facts,
    moments: Vec<Moment>,
    arrivals: Arrivals,
    visits: Visits,
    contracts: Contracts,
    mission: u32,
    now: f64,
    speaking: Option<(f64, Speaking)>,
    said: Vec<String>,
    report: Option<Report>,
    paper: Paper,
}

fn yes(yes: bool) -> Value {
    Value::YesNo(yes)
}

fn is(number: f64) -> Value {
    Value::Number(number)
}

fn word(text: &str) -> Value {
    Value::Text(text.into())
}

/// What the program and the package Arrivals bring, all switched on.
fn supplied() -> Vec<Alert> {
    let (mut alerts, problems) = alerts::load(&["alerts".into(), "addons".into()]);
    assert_eq!(problems, Vec::<String>::new());
    alerts.iter_mut().for_each(|alert| alert.on = true);
    alerts
}

impl World {
    /// Somebody who has just entered the game here, on foot and well, and was welcomed.
    fn new(system: &str, place: &str) -> World {
        let mut world = World {
            twist: TWIST.with(|twist| twist.get()),
            alerts: SUPPLIED.with(Rc::clone),
            engine: Engine::default(),
            facts: Facts::default(),
            moments: Vec::new(),
            arrivals: Arrivals::default(),
            visits: Visits::default(),
            contracts: Contracts::default(),
            mission: 0,
            now: 0.0,
            speaking: None,
            said: Vec::new(),
            report: None,
            paper: Paper::default(),
        };
        world.appear(system, place);
        world.run(60.0);
        assert_eq!(world.heard(), ["comings-and-goings/hello"]);
        if !world.twist.no_report {
            world.report = Some(Report::new(Box::new(world.paper.clone()), "Smoke", "today"));
        }
        world
    }

    fn on_foot() -> World {
        World::new("Stanton", "Nowhere")
    }

    /// In the pilot's seat of a ship that lacks nothing and stands on a pad, for a while.
    fn landed() -> World {
        let mut world = World::on_foot();
        world.sit_down(true);
        world.run(200.0);
        assert_eq!(world.heard(), [""; 0]);
        world
    }

    /// The same, in space.
    fn flying() -> World {
        let mut world = World::on_foot();
        world.sit_down(false);
        world.set(&[("armistice", yes(false))]);
        world.run(30.0);
        assert_eq!(world.heard(), [""; 0]);
        world
    }

    fn set(&mut self, facts: &[(&str, Value)]) {
        let all = telemetry::facts();
        for (name, value) in facts {
            let known = all.iter().any(|(known, ..)| known == name) || *name == "helmet";
            assert!(known, "the game does not say {name}");
            self.facts.set(name, Some(value.clone()));
        }
    }

    fn forget(&mut self, names: &[&str]) {
        names.iter().for_each(|name| self.facts.set(name, None));
    }

    fn appear(&mut self, system: &str, place: &str) {
        self.set(&[
            ("game_state", word("playing")),
            ("health", is(if self.twist.hurt { 98.0 } else { 100.0 })),
            ("oxygen", is(100.0)),
            ("food", is(80.0)),
            ("water", is(80.0)),
            ("body_temperature", is(36.5)),
            ("intoxication", is(0.0)),
            ("movement", word("on_foot")),
            ("breathable", yes(true)),
            ("armistice", yes(true)),
            ("helmet", word("on")),
        ]);
        self.go(system, place);
    }

    fn go(&mut self, system: &str, place: &str) {
        let place = format!("{system} System > {place}");
        self.set(&[("location", word(&place)), ("location_id", word(&place))]);
    }

    /// The same with a quantum jump, which takes no time here.
    fn fly(&mut self, system: &str, place: &str) {
        let before = self.facts.get("quantum").cloned();
        self.set(&[("quantum", word("traveling"))]);
        self.run(TICK);
        self.facts.set("quantum", before);
        self.go(system, place);
    }

    /// The character is gone for a moment, and then in bed. The game reports no spawn for that.
    fn wake_up(&mut self, system: &str, place: &str) {
        self.forget(&["health", "oxygen", "movement", "breathable", "armistice", "location", "location_id"]);
        self.run(1.0);
        self.appear(system, place);
    }

    fn sit_down(&mut self, landed: bool) {
        self.event("enter_seat");
        self.set(&[
            ("in_vehicle", yes(true)),
            ("vehicle", word("Test Ship")),
            ("vehicle_type", word("ship")),
            ("movement", word("seated")),
            ("role", word("pilot")),
            ("hull", is(100.0)),
            ("shields", is(100.0)),
            ("fuel", is(90.0)),
            ("quantum_fuel", is(90.0)),
            ("decoys", is(24.0)),
            ("noise", is(4.0)),
            ("power.engines", yes(true)),
            ("power.shields", yes(true)),
            ("warning.thrusters", word("ok")),
            ("warning.missile", word("off")),
            ("warning.hit", word("ok")),
            ("doors", word("closed")),
            ("master_mode", word("scm")),
            ("quantum", word("idle")),
            ("climb", is(0.0)),
            ("landed", yes(landed)),
            ("gear", word(if landed { "deployed" } else { "retracted" })),
            ("speed", is(if landed { 0.0 } else { 100.0 })),
        ]);
    }

    /// Up and away, with the gear in.
    fn take_off(&mut self) {
        self.set(&[
            ("landed", yes(false)),
            ("armistice", yes(false)),
            ("gear", word("retracted")),
            ("speed", is(100.0)),
        ]);
    }

    fn land(&mut self) {
        self.set(&[
            ("landed", yes(true)),
            ("armistice", yes(true)),
            ("gear", word("deployed")),
            ("speed", is(0.0)),
        ]);
    }

    fn event(&mut self, name: &str) {
        let (event, _) = *telemetry::EVENTS.iter().find(|(_, known)| *known == name).unwrap();
        self.arrivals.event(name, self.now);
        self.happens(Moment::Event(event));
    }

    /// As the game reports it: "downed" and "dead" come together, right after the health.
    fn die(&mut self) {
        self.set(&[("health", is(0.0))]);
        self.event("downed");
        self.run(TICK);
        self.event("dead");
    }

    /// A line in Game.log.
    fn line(&mut self, line: &str) {
        if let Some(text) = gamelog::notice(line) {
            self.happens(Moment::Notice(text));
        }
        if let Some(place) = self.contracts.line(line) {
            self.facts.set("contract_favorite", Some(place));
        }
        self.visits.line(line);
        self.arrivals.line(line, self.now);
        self.happens(Moment::Log(line.into()));
    }

    /// A notice on the HUD, for a new mission each time.
    fn notice(&mut self, text: &str) {
        self.mission += 1;
        let line = notice(text, self.mission);
        self.line(&line);
    }

    /// As after every new connection.
    fn restart(&mut self) {
        self.engine.restart();
        self.report.iter_mut().for_each(|report| report.restart());
    }

    fn happens(&mut self, moment: Moment) {
        alerts::remember(&self.alerts, &moment, &mut self.facts);
        self.moments.push(moment);
    }

    fn run(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while self.now < end {
            self.now += TICK;
            if self.twist.hiccups && self.now % 5.0 == 0.0 {
                self.hiccup();
            } else {
                self.tick();
            }
        }
    }

    /// For one tick, nothing is known about the pilot.
    fn hiccup(&mut self) {
        let names = ["health", "oxygen", "movement", "breathable", "armistice", "location", "location_id"];
        let known = names.map(|name| (name, self.facts.get(name).cloned()));
        self.forget(&names);
        self.tick();
        for (name, value) in known {
            self.facts.set(name, value);
        }
    }

    /// The same order as in main.rs.
    fn tick(&mut self) {
        let now = self.now;
        self.facts.count_missing();
        let entered = self.visits.update(self.facts.text("game_state") == "playing", now);
        let way = entered.as_ref().map(|_| match &entered {
            Some(Value::Text(way)) => way.as_str(),
            _ => "",
        });
        self.arrivals.entered(way, now);
        self.facts.set("entered", entered.clone());
        let places: Vec<_> = self.alerts.iter().flat_map(|alert| &alert.places).collect();
        self.arrivals.update(&self.facts, &places, now);
        for (name, value) in self.arrivals.facts() {
            self.facts.set(name, value);
        }
        self.facts.set("safe_place", self.arrivals.safe_place());
        self.speaking = self.speaking.filter(|(ends, _)| now < *ends);
        let left = self.speaking.map(|(ends, speaking)| (speaking, ends - now));
        let speaking = self.speaking.map(|(_, speaking)| speaking);
        let moments = std::mem::take(&mut self.moments);
        if let Some(report) = &mut self.report {
            report.step(now, &self.alerts, &self.facts, &moments, &self.engine, left);
        }
        if let Some(call) = self.engine.tick(&self.alerts, &self.facts, &moments, now, speaking) {
            let alert = &self.alerts[call.alert];
            let rule = &alert.rules[call.rule];
            let mood = if call.fed_up { " (fed up)" } else { "" };
            let name = format!("{}/{}", alert.id, rule.name);
            let length = if self.twist.real_lengths { mixed::length(alert, rule) } else { LINE };
            if let Some(report) = &mut self.report {
                report.said(&name, call.again, call.fed_up, length);
            }
            self.said.push(name + mood);
            let speaking = Speaking { rule: Some((call.alert, call.rule)), priority: rule.priority };
            self.speaking = Some((now + length, speaking));
        }
    }

    /// All that was said since the last time.
    fn heard(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }
}

fn notice(text: &str, mission: u32) -> String {
    format!(
        "<2026-12-22T20:19:02.042Z> [Notice] <SHUDEvent_OnNotification> Added notification \"{text}: \" [23] to \
         queue. New queue size: 1, MissionId: [{mission}], ObjectiveId: [] [Team_CoreGameplayFeatures][Missions]"
    )
}

/// What happens, and all that is said about it.
type Scenario = (&'static str, fn() -> World, &'static [&'static str]);

const SCENARIOS: &[Scenario] = &[
    ("nobody moves after a jump", jump, &["anyone-there/still_there", "anyone-there/moving_again"]),
    ("a long jump", long_jump, &["quantum-travel/arriving"]),
    (
        "an evening with a crash of the game",
        evening,
        &["comings-and-goings/menu", "comings-and-goings/crash", "comings-and-goings/after_crash"],
    ),
    (
        "contracts",
        contracts,
        &[
            "favorite-contracts/favorite_first",
            "favorite-contracts/favorite_second",
            "favorite-contracts/favorite_third",
            "contracts/complete",
            "contracts/paid",
            "favorite-contracts/contract_failed",
        ],
    ),
    ("a crime", crime, &["law/crime_stat"]),
    ("no thrust", no_thrust, &["falling/falling", "falling/falling_low", "falling/thrust_back"]),
    ("hunger and thirst", hunger, &["food-and-water/hungry", "food-and-water/thirsty"]),
    ("little fuel", little_fuel, &["fuel/very_low", "fuel/quantum_low", "fuel/refuelled"]),
    ("flying drunk", drunk, &["intoxicated/mild", "intoxicated/intoxicated"]),
    ("landing without the gear", no_gear, &["landing-gear/gear_up", "landing-gear/gear_down"]),
    ("leaving with the gear out", gear_out, &["landing-gear/still_out", "landing-gear/gear_in"]),
    (
        "four crashes",
        crashes,
        &["last-words/crashed", "last-words/crashed", "last-words/crashed", "last-words/crashed (fed up)"],
    ),
    ("shot to pieces", blown_up, &["last-words/blown_up"]),
    ("no air", no_air, &["suffocation/helmet_off", "last-words/suffocated"]),
    ("frozen", frozen, &["temperature/cold", "last-words/frozen"]),
    ("overheated", overheated, &["temperature/hot", "last-words/overheated"]),
    ("too cold, and warm again", warm_again, &["temperature/cold", "temperature/normal_again"]),
    (
        "dropping dead three times",
        drop_dead,
        &["out-of-the-blue/gone", "out-of-the-blue/back", "out-of-the-blue/gone", "out-of-the-blue/back"],
    ),
    (
        "a death that is only reported as downed",
        || die_with(&["downed"]),
        &["out-of-the-blue/gone", "out-of-the-blue/back"],
    ),
    (
        "a death in the hangar after flying in",
        in_the_hangar,
        &["out-of-the-blue/gone", "out-of-the-blue/back"],
    ),
    (
        "a death in the middle of an arrival, and up again soon",
        mid_sentence,
        &["arrivals/orison", "out-of-the-blue/gone", "out-of-the-blue/back"],
    ),
    ("a crash in the middle of an arrival", crash_mid_sentence, &["arrivals/orison", "last-words/crashed"]),
    ("a death that is not reported", || die_with(&[]), &["out-of-the-blue/gone", "out-of-the-blue/back"]),
    ("a missile", missile, &["ship-damage/missile", "ship-damage/missile", "ship-damage/missile_gone"]),
    (
        "a beaten ship",
        beaten,
        &[
            "ship-damage/shields_down",
            "ship-damage/hull",
            "ship-damage/shields_back",
            "ship-damage/hull_fixed",
        ],
    ),
    ("helmet off, then on", helmet, &["suffocation/helmet_off", "suffocation/helmet_on"]),
    ("helmet off, then air", air, &["suffocation/helmet_off", "suffocation/air_again"]),
    ("helmet unknown", no_helmet, &["suffocation/check_helmet", "suffocation/helmet_on"]),
    ("little oxygen", little_oxygen, &["suffocation/oxygen_low", "suffocation/oxygen_ok"]),
    ("no countermeasures", unstocked, &["take-off/left_unstocked", "take-off/restocked"]),
    ("few decoys", few_decoys, &["take-off/left_decoys"]),
    ("not refuelled", not_refuelled, &["take-off/left_fuel"]),
    ("not repaired", not_repaired, &["take-off/left_damaged"]),
    ("open doors", open_doors, &["take-off/doors_open", "take-off/doors_closed"]),
    ("a tunnel to Stanton", || tunnel("Pyro", "Stanton"), &["arrivals/tunnel_stanton"]),
    ("a tunnel to Pyro", || tunnel("Nyx", "Pyro"), &["arrivals/tunnel_pyro"]),
    ("a tunnel to Nyx", || tunnel("Stanton", "Nyx"), &["arrivals/tunnel_nyx"]),
    // Deaths that nobody should take for a journey, and that are nobody's joke.
    ("waking up in another system", far_from_home, &["out-of-the-blue/gone", "out-of-the-blue/back"]),
    ("shot on foot", shot, &[]),
    ("lying dead where nobody could live", all_at_once, &["last-words/suffocated"]),
    ("an ordinary flight", ordinary, &[]),
];

fn jump() -> World {
    let mut world = World::flying();
    world.set(&[("quantum", word("traveling")), ("speed", is(200_000.0))]);
    world.run(60.0);
    world.set(&[("quantum", word("idle")), ("speed", is(0.0))]);
    world.run(60.0);
    world.set(&[("speed", is(50.0))]);
    world.run(10.0);
    world
}

fn long_jump() -> World {
    let mut world = World::flying();
    world.set(&[("quantum", word("traveling")), ("speed", is(200_000.0))]);
    for left in (0..60).rev() {
        world.set(&[("quantum_eta", is(f64::from(left)))]);
        world.run(1.0);
    }
    world.forget(&["quantum_eta"]);
    world.set(&[("quantum", word("idle")), ("speed", is(100.0))]);
    world.run(60.0);
    world
}

fn evening() -> World {
    let mut world = World::on_foot();
    world.run(300.0);
    world.set(&[("game_state", word("menu"))]);
    world.run(30.0);
    world.line(GAME_CRASH);
    world.run(10.0);
    world.restart();
    world.forget(&["game_state"]);
    world.run(60.0);
    world.set(&[("game_state", word("playing"))]);
    world.run(30.0);
    world
}

fn contracts() -> World {
    let mut world = World::on_foot();
    // Read at the start, so nothing is said about these.
    for (title, times) in [("Boxes", 9), ("Pirates", 8), ("Repairs", 7)] {
        for time in 0..times {
            world.contracts.line(&notice(&format!("Contract Accepted: {title}"), 1000 * times + time));
        }
    }
    for text in ["Boxes", "Pirates", "Repairs", "Something new"] {
        world.notice(&format!("Contract Accepted: {text}"));
        world.run(10.0);
    }
    for text in ["Contract Complete: Boxes", "Awarded 12,000 aUEC", "Contract Failed: Pirates"] {
        world.notice(text);
        world.run(10.0);
    }
    world
}

fn crime() -> World {
    let mut world = World::on_foot();
    world.notice("CrimeStat Rating Increased");
    world.run(10.0);
    world
}

fn no_thrust() -> World {
    let mut world = World::flying();
    let fall = |world: &mut World, ground: f64, climb: f64| {
        world.set(&[("ground_distance", is(ground)), ("altitude", is(ground)), ("climb", is(climb))]);
    };
    world.set(&[("power.engines", yes(false))]);
    fall(&mut world, 8000.0, -100.0);
    world.run(10.0);
    fall(&mut world, 1500.0, -100.0);
    world.run(2.0);
    world.set(&[("power.engines", yes(true))]);
    fall(&mut world, 1200.0, 5.0);
    world.run(10.0);
    world
}

fn hunger() -> World {
    let mut world = World::on_foot();
    world.set(&[("food", is(9.0))]);
    world.run(30.0);
    world.set(&[("water", is(9.0))]);
    world.run(30.0);
    world
}

fn little_fuel() -> World {
    let mut world = World::flying();
    world.set(&[("fuel", is(16.0))]);
    world.run(10.0);
    world.set(&[("quantum_fuel", is(9.0))]);
    world.run(10.0);
    world.land();
    world.run(10.0);
    world.set(&[("fuel", is(100.0)), ("quantum_fuel", is(100.0))]);
    world.run(10.0);
    world
}

fn drunk() -> World {
    let mut world = World::flying();
    for level in [1.0, 2.0] {
        world.set(&[("intoxication", is(level))]);
        world.run(20.0);
    }
    world
}

fn no_gear() -> World {
    let mut world = World::flying();
    world.set(&[("ground_distance", is(30.0)), ("speed", is(10.0)), ("climb", is(-2.0))]);
    world.run(3.0);
    world.set(&[("gear", word("deploying"))]);
    world.run(3.0);
    world.set(&[("climb", is(0.0))]);
    world.land();
    world.run(10.0);
    world
}

fn gear_out() -> World {
    let mut world = World::landed();
    world.take_off();
    world.set(&[("gear", word("deployed")), ("climb", is(5.0)), ("speed", is(30.0))]);
    world.run(7.0);
    world.set(&[("gear", word("retracting"))]);
    world.run(10.0);
    world
}

/// Dies in a ship, and gets another one.
fn next_ship(world: &mut World) {
    world.die();
    world.run(18.0);
    world.wake_up("Stanton", "Nowhere");
    world.forget(&["role", "landed", "vehicle"]);
    world.run(60.0);
    world.sit_down(false);
    world.set(&[("armistice", yes(false))]);
    world.run(60.0);
}

fn crashes() -> World {
    let mut world = World::flying();
    for _ in 0..4 {
        world.line(CRASH);
        world.line(BLOWN_UP); // which is no second remark
        next_ship(&mut world);
    }
    world
}

fn blown_up() -> World {
    let mut world = World::flying();
    world.line(BLOWN_UP);
    next_ship(&mut world);
    world
}

fn no_air() -> World {
    let mut world = World::on_foot();
    world.set(&[("armistice", yes(false))]);
    world.run(10.0);
    world.set(&[("breathable", yes(false)), ("helmet", word("off"))]);
    world.run(1.0);
    world.set(&[("oxygen", is(10.0))]);
    world.die();
    world.run(18.0);
    world.wake_up("Stanton", "Nowhere"); // which is no recovery to remark on
    world.run(60.0);
    world
}

fn frozen() -> World {
    let mut world = World::on_foot();
    world.set(&[("armistice", yes(false)), ("body_temperature", is(33.0))]);
    world.run(20.0);
    world.die();
    world.run(18.0);
    world.wake_up("Stanton", "Nowhere"); // which is no recovery to remark on
    world.run(60.0);
    world
}

fn overheated() -> World {
    let mut world = World::on_foot();
    world.set(&[("armistice", yes(false)), ("body_temperature", is(41.0))]);
    world.run(20.0);
    world.die();
    world.run(18.0);
    world.wake_up("Stanton", "Nowhere"); // which is no recovery to remark on
    world.run(60.0);
    world
}

fn warm_again() -> World {
    let mut world = World::on_foot();
    world.set(&[("body_temperature", is(34.5))]);
    world.run(20.0);
    world.set(&[("body_temperature", is(36.5))]);
    world.run(20.0);
    world
}

/// The second time is too soon after the first, the third is not.
fn drop_dead() -> World {
    let mut world = World::on_foot();
    for pause in [60.0, 300.0, 60.0] {
        world.die();
        world.run(18.0);
        world.wake_up("Stanton", "Nowhere");
        world.run(pause);
    }
    world
}

/// The zone around the station ends at the hangar.
fn in_the_hangar() -> World {
    let mut world = World::flying();
    world.go("Stanton", "Stanton > Somewhere > Station");
    world.set(&[("armistice", yes(true))]);
    world.run(30.0);
    world.set(&[
        ("armistice", yes(false)),
        ("landed", yes(true)),
        ("gear", word("deployed")),
        ("speed", is(0.0)),
    ]);
    world.run(10.0);
    world.set(&[("in_vehicle", yes(false)), ("movement", word("on_foot"))]);
    world.event("leave_seat");
    world.run(30.0);
    world.set(&[("health", is(0.0))]);
    world.run(19.0);
    world.wake_up("Stanton", "Stanton > Somewhere > Station");
    world.run(60.0);
    world
}

/// Arrives at Orison, until he has just begun to talk about it.
fn begin_arrival(world: &mut World) {
    world.fly("Stanton", "Stanton > Crusader > Orison");
    let end = world.now + 200.0;
    while world.said.is_empty() && world.now < end {
        world.run(TICK);
    }
}

fn mid_sentence() -> World {
    let mut world = World::on_foot();
    world.run(300.0);
    begin_arrival(&mut world);
    world.set(&[("health", is(0.0))]);
    world.run(3.0);
    world.wake_up("Stanton", "Stanton > Crusader > Orison");
    world.run(60.0);
    world
}

fn crash_mid_sentence() -> World {
    let mut world = World::flying();
    world.run(300.0);
    begin_arrival(&mut world);
    world.line(CRASH);
    world.run(TICK);
    assert_eq!(world.said.last().map(String::as_str), Some("last-words/crashed"));
    world.run(30.0);
    world
}

/// The game does not always say that somebody died.
fn die_with(events: &[&str]) -> World {
    let mut world = World::on_foot();
    world.set(&[("health", is(0.0))]);
    events.iter().for_each(|event| world.event(event));
    world.run(19.0);
    world.wake_up("Stanton", "Nowhere");
    world.run(60.0);
    world
}

fn missile() -> World {
    let mut world = World::flying();
    world.set(&[("master_mode", word("nav")), ("warning.missile", word("major"))]);
    world.run(LINE + 5.0); // the pause of 3 seconds starts when it is quiet
    world.set(&[("warning.missile", word("off"))]);
    world.run(15.0);
    world
}

fn beaten() -> World {
    let mut world = World::flying();
    world.set(&[("shields", is(40.0)), ("warning.hit", word("major"))]);
    world.run(1.0);
    world.set(&[("shields", is(0.0))]);
    world.run(15.0);
    world.set(&[("hull", is(40.0))]);
    world.run(15.0);
    world.set(&[("shields", is(80.0)), ("warning.hit", word("ok"))]);
    world.run(15.0);
    world.land();
    world.set(&[("hull", is(100.0))]);
    world.run(15.0);
    world
}

fn helmet() -> World {
    let mut world = World::on_foot();
    world.set(&[("breathable", yes(false)), ("helmet", word("off"))]);
    world.run(2.0);
    world.set(&[("helmet", word("on"))]);
    world.run(10.0);
    world
}

fn air() -> World {
    let mut world = World::on_foot();
    world.set(&[("breathable", yes(false)), ("helmet", word("off"))]);
    world.run(2.0);
    world.set(&[("breathable", yes(true))]);
    world.run(10.0);
    world
}

fn no_helmet() -> World {
    let mut world = World::on_foot();
    world.set(&[("breathable", yes(false))]);
    world.forget(&["helmet"]);
    world.run(2.0);
    world.set(&[("helmet", word("on"))]);
    world.run(10.0);
    world
}

fn little_oxygen() -> World {
    let mut world = World::on_foot();
    world.set(&[("breathable", yes(false)), ("oxygen", is(85.0))]);
    world.run(3.0);
    world.set(&[("oxygen", is(99.0))]);
    world.run(10.0);
    world
}

/// Leaves with this after a while on the pad.
fn leave_with(facts: &[(&str, Value)]) -> World {
    let mut world = World::landed();
    world.set(facts);
    world.run(30.0);
    world.take_off();
    world.run(20.0);
    world
}

fn unstocked() -> World {
    let mut world = leave_with(&[("noise", is(0.0))]);
    world.land(); // comes straight back
    world.run(10.0);
    world.set(&[("noise", is(4.0))]);
    world.run(10.0);
    world
}

fn few_decoys() -> World {
    let mut world = World::on_foot();
    world.sit_down(true);
    world.set(&[("decoys", is(3.0))]); // from the start, so that none are missing
    world.run(200.0);
    world.take_off();
    world.run(20.0);
    world
}

fn not_refuelled() -> World {
    leave_with(&[("fuel", is(30.0))])
}

fn not_repaired() -> World {
    leave_with(&[("hull", is(60.0))])
}

fn open_doors() -> World {
    let mut world = leave_with(&[("doors", word("open"))]);
    world.run(20.0);
    world.set(&[("doors", word("closed"))]);
    world.run(10.0);
    world
}

/// Telemetry is in the other system from one moment to the next.
fn tunnel(from: &str, to: &str) -> World {
    let mut world = World::new(from, "Nowhere");
    world.sit_down(false);
    world.set(&[("armistice", yes(false))]);
    world.run(60.0);
    world.go(to, "Nowhere");
    world.run(300.0);
    world
}

fn far_from_home() -> World {
    let mut world = World::new("Stanton", "GrimHEX");
    world.die();
    world.run(18.0);
    world.wake_up("Nyx", "AsteroidClusterBase_Nyx_Social_Keeger_001");
    world.run(600.0);
    world
}

fn shot() -> World {
    let mut world = World::on_foot();
    world.go("Stanton", "Stanton > Somewhere > Bunker");
    world.set(&[("armistice", yes(false))]);
    world.run(60.0);
    world.die();
    world.run(18.0);
    world.wake_up("Stanton", "Nowhere");
    world.run(60.0);
    world
}

/// Whoever is dead cannot put a helmet on, eat or warm up.
fn all_at_once() -> World {
    let mut world = World::on_foot();
    world.set(&[("armistice", yes(false))]);
    world.run(60.0);
    world.set(&[("breathable", yes(false)), ("helmet", word("off")), ("oxygen", is(0.0))]);
    world.set(&[("body_temperature", is(30.0)), ("food", is(0.0)), ("water", is(0.0))]);
    world.die();
    world.run(120.0);
    world
}

fn ordinary() -> World {
    let mut world = World::landed();
    world.take_off();
    world.run(120.0);
    world.set(&[("quantum", word("aligning"))]);
    world.run(10.0);
    world.set(&[("quantum", word("traveling")), ("speed", is(200_000.0))]);
    world.run(100.0);
    world.set(&[("quantum", word("cooldown")), ("speed", is(0.0))]);
    world.run(10.0);
    world.set(&[("quantum", word("idle")), ("speed", is(150.0))]);
    world.run(120.0);
    world.set(&[("gear", word("deployed")), ("ground_distance", is(30.0)), ("speed", is(10.0))]);
    world.run(10.0);
    world.land();
    world.run(300.0);
    world
}

/// Each place of the alert Arrivals: the levels of the location that its first match looks for.
fn places() -> Vec<(String, Vec<String>)> {
    let alerts = supplied();
    let places = alerts.iter().flat_map(|alert| &alert.places);
    let levels = |place: &alerts::Place| place.matches[0].iter().map(|part| part.text.clone()).collect();
    places.map(|place| (place.name.clone(), levels(place))).collect()
}

/// Spawns elsewhere in the same system, and flies there.
fn arrive(levels: &[String]) -> Vec<String> {
    let (system, place) = match levels {
        [place] => ("Stanton", place.clone()),
        [system, place @ ..] => (system.as_str(), place.join(" > ")),
        [] => unreachable!(),
    };
    let mut world = World::new(system, "Nowhere");
    world.fly(system, &place);
    world.run(90.0);
    world.heard()
}

#[test]
fn each_scenario_is_told_as_expected() {
    let mut wrong = Vec::new();
    for (name, scenario, expected) in SCENARIOS {
        let mut world = scenario();
        let heard = world.heard();
        // What a player sends us has to show here what happened there.
        let text = world.paper.text();
        let (then, now) = (report::then(&text).unwrap(), report::now(&text, supplied()).unwrap());
        if then != now || then.len() != heard.len() {
            wrong.push(format!("{name}:\n  then    {then:?}\n  replay  {now:?}"));
        }
        if heard != *expected {
            wrong.push(format!("{name}:\n  expected {expected:?}\n  heard    {heard:?}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
}

/// Reports of players in tests/reports, with what should have been said: see the README.md there.
#[test]
fn what_players_reported_stays_fixed() {
    let mut wrong = Vec::new();
    for path in alerts::entries("tests/reports".as_ref()) {
        if path.extension().map_or(false, |extension| extension == "txt") {
            let text = std::fs::read_to_string(&path).unwrap();
            match report::compare(&text, supplied()) {
                Ok((_, true)) => {}
                Ok((shown, false)) => wrong.push(format!("{}:\n{shown}", path.display())),
                Err(problem) => wrong.push(format!("{}: {problem}", path.display())),
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
}

#[test]
fn each_place_is_told() {
    let mut wrong = Vec::new();
    for (name, levels) in places() {
        let heard = arrive(&levels);
        if heard != [format!("arrivals/{name}")] {
            wrong.push(format!("{name}, at {levels:?}: heard {heard:?}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
}

#[test]
fn every_rule_has_spoken() {
    let told = SCENARIOS.iter().flat_map(|(.., expected)| expected.iter().map(|rule| rule.to_string()));
    let places = places().into_iter().map(|(name, _)| format!("arrivals/{name}"));
    let mut covered: BTreeSet<String> = told.chain(places).collect();
    covered.insert("comings-and-goings/hello".into()); // in each world
    let alerts = supplied();
    let rules = alerts.iter().flat_map(|alert| alert.rules.iter().map(move |rule| (alert, rule)));
    let missing: Vec<String> = rules
        .filter(|(_, rule)| !rule.silent)
        .map(|(alert, rule)| format!("{}/{}", alert.id, rule.name))
        .filter(|name| !covered.contains(name))
        .collect();
    assert_eq!(missing, Vec::<String>::new(), "these rules need a scenario in smoke.rs");
}
