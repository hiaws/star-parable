//! Decides when which alert speaks.

use crate::alerts::{Alert, Moment, Priority, Rule};
use crate::facts::Facts;
use std::collections::{HashMap, HashSet};

const KEEP_SECONDS: f64 = 10.0; // news older than this is not worth telling any more
const FLICKER_SECONDS: f64 = 1.0; // the longest break while something begins

/// What to say now.
#[derive(Debug, PartialEq)]
pub struct Call {
    pub alert: usize,
    pub rule: usize,
    pub again: bool,        // said before, and it has not ended since
    pub fed_up: bool,       // it has happened too often
    pub found: Vec<String>, // what each * in the pattern stands for
}

/// What can be heard at the moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Speaking {
    pub rule: Option<(usize, usize)>, // alert and rule. None for a sound that the player tries out
    pub priority: Priority,
}

/// What we remember about one rule. Times are in seconds.
#[derive(Default)]
struct Memory {
    since: Option<f64>, // it began then, and is not over yet
    seen: f64,
    last: Option<f64>,                   // when we last spoke
    count: u32,                          // how often we spoke since it began
    answer: Option<f64>, // a rule that follows may answer: when what we spoke about was last true
    times: u32,          // how many times it happened this session
    waiting: Option<(f64, Vec<String>)>, // a moment that we have not told yet
}

#[derive(Default)]
pub struct Engine {
    memories: HashMap<Name, Memory>,
    last: Option<Name>, // who spoke last
    blocked: HashSet<Name>,
    let_go: Vec<Name>, // what stayed quiet because it was too soon, for the log
}

/// An alert and a rule, so that what we know about them outlives a reload.
pub type Name = (String, String);

impl Engine {
    /// Starts over, for example after the game crashed, but remembers how often each
    /// thing happened.
    pub fn restart(&mut self) {
        for memory in self.memories.values_mut() {
            *memory = Memory { times: memory.times, ..Memory::default() };
        }
    }

    /// What it remembers, for a report: a line for each rule, with times counted from `now`.
    pub fn save(&self, now: f64) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for ((id, rule), memory) in &self.memories {
            let time = |time: Option<f64>| time.map_or("-".into(), |time| format!("{:.3}", time - now));
            let times = [memory.since, Some(memory.seen), memory.last, memory.answer];
            let times = times.map(time).join(",");
            let waiting = time(memory.waiting.as_ref().map(|(then, _)| *then));
            lines.push(format!("{times},{waiting},{},{} {id}/{rule}", memory.count, memory.times));
        }
        lines.sort();
        lines
    }

    /// Takes over a line of `save`. None if it is not one.
    pub fn recall(&mut self, line: &str) -> Option<()> {
        let (numbers, name) = line.split_once(' ')?;
        let (id, rule) = name.split_once('/')?;
        let numbers: Vec<&str> = numbers.split(',').collect();
        let time = |at: usize| match *numbers.get(at)? {
            "-" => Some(None),
            time => time.parse::<f64>().ok().map(Some),
        };
        let memory = Memory {
            since: time(0)?,
            seen: time(1)??,
            last: time(2)?,
            answer: time(3)?,
            waiting: time(4)?.map(|then| (then, Vec::new())),
            count: numbers.get(5)?.parse().ok()?,
            times: numbers.get(6)?.parse().ok()?,
        };
        self.memories.insert((id.into(), rule.into()), memory);
        Some(())
    }

    /// Keeps the rule that spoke last quiet from now on, and says which one it is. None if
    /// nothing has spoken yet, or if it is blocked already.
    pub fn block_last(&mut self) -> Option<Name> {
        let name = self.last.clone()?;
        self.block(&name).then_some(name)
    }

    /// Keeps this rule quiet from now on. False if it is blocked already.
    pub fn block(&mut self, name: &Name) -> bool {
        if !self.blocked.insert(name.clone()) {
            return false;
        }
        if let Some(memory) = self.memories.get_mut(name) {
            *memory = Memory { times: memory.times, ..Memory::default() }; // nothing answers it any more
        }
        true
    }

    /// Lets this rule speak again. False if it was not blocked.
    pub fn unblock_one(&mut self, name: &Name) -> bool {
        self.blocked.remove(name)
    }

    /// Lets everything speak again. False if nothing was blocked.
    pub fn unblock(&mut self) -> bool {
        !std::mem::take(&mut self.blocked).is_empty()
    }

    /// The rules that had something to say since the last call, but too soon after the last time.
    pub fn let_go(&mut self) -> Vec<Name> {
        std::mem::take(&mut self.let_go)
    }

    pub fn blocked(&self) -> &HashSet<Name> {
        &self.blocked
    }

    pub fn is_blocked(&self, alert: &Alert, rule: &Rule) -> bool {
        self.blocked.contains(&(alert.id.clone(), rule.name.clone()))
    }

    /// What to say now, if anything. `speaking` must be None when it is quiet.
    pub fn tick(
        &mut self,
        alerts: &[Alert],
        facts: &Facts,
        moments: &[Moment],
        now: f64,
        speaking: Option<Speaking>,
    ) -> Option<Call> {
        let mut best: Option<(Priority, Call)> = None;
        for (a, alert) in alerts.iter().enumerate().filter(|(_, alert)| alert.on) {
            for (r, rule) in alert.rules.iter().enumerate() {
                if self.is_blocked(alert, rule) {
                    continue;
                }
                // What says nothing need not wait until it is quiet.
                let speaking = speaking.filter(|_| !rule.silent);
                let holds = rule.when.as_ref().map_or(Some(true), |when| when.holds(facts)) == Some(true);
                let answers = !rule.follows.is_empty();
                let found = if answers {
                    let mut cancelled =
                        moments.iter().flat_map(|m| rule.cancel.iter().map(move |cancel| cancel.matches(m)));
                    if cancelled.any(|found| found.is_some()) {
                        self.answered(alert, rule);
                    }
                    if rule.follows.iter().all(|&f| self.is_blocked(alert, &alert.rules[f])) {
                        self.memory(alert, rule).since = None; // also if it was about to speak
                        continue;
                    }
                    let asked = rule.follows.iter().any(|&f| self.asks(alert, &alert.rules[f], rule, now));
                    let mut due = self.memory(alert, rule).answer(rule, asked, holds, now);
                    if due && !self.memory(alert, rule).has_paused(rule, now) {
                        self.answered(alert, rule); // too soon after the last time: this one is let go
                        self.let_go.push((alert.id.clone(), rule.name.clone()));
                        due = false;
                    }
                    // It may cut off what it answers, but no other warning.
                    let free = speaking.map_or(true, |speaking| {
                        let answered =
                            speaking.rule.map_or(false, |(b, f)| b == a && rule.follows.contains(&f));
                        answered || speaking.priority < rule.priority
                    });
                    (due && free).then(Vec::new)
                } else if !rule.on.is_empty() {
                    self.memory(alert, rule).moment(rule, holds, moments, now, speaking)
                } else {
                    self.memory(alert, rule).state(rule, holds, now, speaking).then(Vec::new)
                };
                if rule.silent {
                    if found.is_some() {
                        self.spoke(alert, rule, now);
                    }
                    continue;
                }
                // The highest priority wins, then an answer, then the order of the files.
                let better = best.as_ref().map_or(true, |(priority, call)| {
                    rule.priority > *priority || rule.priority == *priority && answers && call.alert == a
                });
                if let (Some(found), true) = (found, better) {
                    best =
                        Some((rule.priority, Call { alert: a, rule: r, again: false, fed_up: false, found }));
                }
            }
        }
        let (_, mut call) = best?;
        let alert = &alerts[call.alert];
        let rule = &alert.rules[call.rule];
        self.last = Some((alert.id.clone(), rule.name.clone()));
        let (again, fed_up) = self.spoke(alert, rule, now);
        call.again = again;
        call.fed_up = fed_up;
        Some(call)
    }

    /// Remembers that this rule speaks now. Whether it is a repeat, and once too often.
    fn spoke(&mut self, alert: &Alert, rule: &Rule, now: f64) -> (bool, bool) {
        self.answered(alert, rule);
        let goes_on = goes_on(rule);
        let memory = self.memory(alert, rule);
        let again = goes_on && memory.count > 0;
        if !again {
            memory.times += 1;
        }
        let too_many = memory.times - 1 + if goes_on { memory.count } else { 0 };
        memory.count += 1;
        memory.last = Some(now);
        memory.answer = Some(now);
        memory.waiting = None;
        self.renew(alert, rule);
        (again, !rule.fed_up.is_empty() && too_many >= rule.patience)
    }

    /// What this rule makes speak anew counts as over.
    fn renew(&mut self, alert: &Alert, rule: &Rule) {
        for other in alert.rules.iter().filter(|o| o.anew.iter().any(|&a| alert.rules[a].name == rule.name)) {
            let memory = self.memory(alert, other);
            *memory = Memory { times: memory.times, ..Memory::default() };
        }
    }

    /// Nothing that follows the same rules as this one may speak any more.
    fn answered(&mut self, alert: &Alert, rule: &Rule) {
        for &followed in &rule.follows {
            self.memory(alert, &alert.rules[followed]).answer = None;
            for other in alert.rules.iter().filter(|other| other.follows.contains(&followed)) {
                self.memory(alert, other).since = None;
            }
        }
    }

    /// Whether `followed` has spoken, and `rule` may still answer it.
    fn asks(&mut self, alert: &Alert, followed: &Rule, rule: &Rule, now: f64) -> bool {
        let limit = rule.within.or_else(|| goes_on(followed).then_some(followed.ends));
        let answer = self.memory(alert, followed).answer;
        answer.map_or(false, |then| limit.map_or(true, |limit| now - then < limit))
    }

    fn memory(&mut self, alert: &Alert, rule: &Rule) -> &mut Memory {
        self.memories.entry((alert.id.clone(), rule.name.clone())).or_default()
    }
}

/// Whether a rule is about something that lasts, and not about a moment.
fn goes_on(rule: &Rule) -> bool {
    rule.on.is_empty() && rule.follows.is_empty()
}

impl Memory {
    /// Whether to speak about something that goes on for a while.
    fn state(&mut self, rule: &Rule, holds: bool, now: f64, speaking: Option<Speaking>) -> bool {
        if !holds {
            // A value can flicker: a short break does not end it. Before it has spoken, only a
            // very short one: two moments far apart are not something that lasts.
            let ends = if self.count == 0 { rule.ends.min(FLICKER_SECONDS) } else { rule.ends };
            if now - self.seen >= ends {
                *self = Memory { times: self.times, answer: self.answer, ..Memory::default() };
            }
            return false;
        }
        self.seen = now;
        if self.count > 0 && self.answer.is_some() {
            self.answer = Some(now);
        }
        let since = *self.since.get_or_insert(now);
        let busy = speaking.map_or(false, |speaking| rule.priority <= speaking.priority);
        if busy && self.last.is_some() {
            self.last = Some(now); // the pause starts when it is quiet
        }
        let rested = match self.last {
            None => true,
            Some(last) => {
                let pause = rule.repeat.get(self.count as usize - 1).or(rule.repeat.last());
                pause.map_or(false, |pause| now - last >= *pause)
            }
        };
        !busy && rested && now - since >= rule.after
    }

    /// The same for a rule that follows another, which `asked` for it. Once this has
    /// begun, it does not matter that the other one is over.
    fn answer(&mut self, rule: &Rule, asked: bool, holds: bool, now: f64) -> bool {
        if !holds {
            // Here, too, a value can flicker, and telemetry can forget the pilot for a moment.
            if now - self.seen >= FLICKER_SECONDS {
                self.since = None;
            }
            return false;
        }
        self.seen = now;
        if asked && self.since.is_none() {
            self.since = Some(now);
        }
        self.since.map_or(false, |since| now - since >= rule.after)
    }

    /// Whether the last time is long enough ago, for rules about a moment and those that follow.
    fn has_paused(&self, rule: &Rule, now: f64) -> bool {
        let pause = rule.repeat.first().copied().unwrap_or(0.0);
        self.last.map_or(true, |last| now - last >= pause)
    }

    /// The same for something that just happened. While something else plays, it waits.
    fn moment(
        &mut self,
        rule: &Rule,
        holds: bool,
        moments: &[Moment],
        now: f64,
        speaking: Option<Speaking>,
    ) -> Option<Vec<String>> {
        let found = moments.iter().find_map(|moment| rule.on.iter().find_map(|on| on.matches(moment)));
        let rested = self.has_paused(rule, now);
        if let (Some(found), true) = (found, holds && rested) {
            self.waiting = Some((now, found));
        }
        if self.waiting.as_ref().map_or(false, |(then, _)| now - then > KEEP_SECONDS) {
            self.waiting = None;
        }
        let busy = speaking.map_or(false, |speaking| rule.priority <= speaking.priority);
        self.waiting.as_ref().filter(|_| !busy).map(|(_, found)| found.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::{from_text, load};
    use crate::facts::Value;

    /// Runs alerts against a made-up game, four ticks a second.
    struct Game {
        alerts: Vec<Alert>,
        engine: Engine,
        facts: Facts,
        now: f64,
        line: f64, // how long each line takes to say
        speaking: Option<(f64, Speaking)>,
    }

    impl Game {
        fn new(alerts: Vec<Alert>) -> Game {
            let (engine, facts) = (Engine::default(), Facts::default());
            Game { alerts, engine, facts, now: 0.0, line: 0.0, speaking: None }
        }

        fn number(&mut self, name: &str, value: f64) {
            self.facts.set(name, Some(Value::Number(value)));
            self.facts.count_missing();
        }

        fn word(&mut self, name: &str, value: &str) {
            self.facts.set(name, Some(Value::Text(value.into())));
        }

        fn breathable(&mut self, yes: bool) {
            self.facts.set("breathable", Some(Value::YesNo(yes)));
        }

        fn helmet(&mut self, state: Option<&str>) {
            self.facts.set("helmet", state.map(|state| Value::Text(state.into())));
        }

        fn tick(&mut self, moments: &[Moment]) -> Option<String> {
            self.now += 0.25;
            self.speaking = self.speaking.filter(|(ends, _)| self.now < *ends);
            let speaking = self.speaking.map(|(_, speaking)| speaking);
            let call = self.engine.tick(&self.alerts, &self.facts, moments, self.now, speaking)?;
            let rule = &self.alerts[call.alert].rules[call.rule];
            let speaking = Speaking { rule: Some((call.alert, call.rule)), priority: rule.priority };
            self.speaking = Some((self.now + self.line, speaking));
            let mood = match (call.again, call.fed_up) {
                (_, true) => " fed up",
                (true, _) => " again",
                _ => "",
            };
            Some(format!("{}{mood}{}", rule.name, call.found.join("+")))
        }

        /// What is said in the next seconds, with the time since now.
        fn run(&mut self, seconds: f64) -> Vec<(f64, String)> {
            let start = self.now;
            let mut said = Vec::new();
            while self.now < start + seconds {
                said.extend(self.tick(&[]).map(|what| (self.now - start, what)));
            }
            said
        }
    }

    fn said(expected: &[(f64, &str)]) -> Vec<(f64, String)> {
        expected.iter().map(|(at, what)| (*at, what.to_string())).collect()
    }

    /// A quantum jump to Orison with Arrivals on: the pilot walks away once it is over.
    /// `early`: how many seconds before the end of the jump the game already says Orison.
    fn jump_to_orison(early: f64) -> Vec<(f64, String)> {
        let anyone = from_text("anyone-there", include_str!("../alerts/anyone-there/alert.ini"));
        let arrivals = from_text("arrivals", include_str!("../addons/arrivals/alert.ini"));
        let mut game = Game::new(vec![anyone, arrivals]);
        game.line = 16.0; // the longest arrival
        let mut places = crate::arrivals::Arrivals::default();
        places.entered(Some("first"), 0.0);
        let mut said = Vec::new();
        let seraphim = ("Stanton > Crusader > Seraphim", "Stanton System > Crusader > Seraphim Station");
        let orison = ("Stanton > Crusader > Orison", "Stanton System > Crusader > Orison");
        let mut step = |game: &mut Game, seconds: f64, quantum: &str, speed: f64, at: (&str, &str)| {
            game.word("quantum", quantum);
            game.number("speed", speed);
            game.word("location_id", at.0);
            game.word("location", at.1);
            let end = game.now + seconds;
            while game.now < end {
                let found: Vec<&crate::alerts::Place> =
                    game.alerts.iter().flat_map(|alert| &alert.places).collect();
                places.update(&game.facts, &found, game.now);
                for (name, value) in places.facts() {
                    game.facts.set(name, value);
                }
                if let Some(what) = game.tick(&[]) {
                    said.push((game.now, what));
                }
            }
        };
        game.word("role", "pilot");
        game.facts.set("landed", Some(Value::YesNo(false)));
        game.number("health", 100.0);
        step(&mut game, 120.0, "idle", 0.0, seraphim); // spawned there, so never told
        step(&mut game, 15.0, "aligning", 0.0, seraphim);
        step(&mut game, 90.0 - early, "traveling", 200_000.0, seraphim);
        step(&mut game, early, "traveling", 200_000.0, orison);
        let over = game.now;
        step(&mut game, 300.0, "idle", 0.0, orison);
        said.into_iter().map(|(at, what)| (at - over, what)).collect()
    }

    /// Arrivals must not keep "Anyone there?" quiet: both speak, one after the other.
    #[test]
    fn anyone_there_with_arrivals() {
        // Orison is told half a minute after the game says it, and the question waits for the end.
        let both = |orison: f64| said(&[(orison, "orison"), (orison + 16.0, "still_there")]);
        assert_eq!(jump_to_orison(0.25), both(30.0));
        assert_eq!(jump_to_orison(10.0), both(20.25));
        // The game said Orison long before the end: Orison right away, then the question.
        assert_eq!(jump_to_orison(70.0), said(&[(0.25, "orison"), (30.25, "still_there")]));
    }

    /// The supplied alert, in good air and without a helmet.
    fn suffocation() -> Game {
        let text = include_str!("../alerts/suffocation/alert.ini");
        let mut game = Game::new(vec![from_text("suffocation", text)]);
        game.number("oxygen", 100.0);
        game.breathable(true);
        game.helmet(Some("off"));
        game
    }

    #[test]
    fn suffocation_warns_quickly_then_slower() {
        let mut game = suffocation();
        assert_eq!(game.run(5.0), []);
        game.breathable(false);
        let expected = [
            (0.75, "helmet_off"),
            (2.75, "helmet_off again"),
            (4.75, "helmet_off again"),
            (6.75, "helmet_off fed up"),
            (12.75, "helmet_off fed up"),
        ];
        assert_eq!(game.run(18.0), said(&expected));
        // With lines of 3 seconds, two warnings start within the 10 seconds without air.
        let mut game = suffocation();
        game.line = 3.0;
        game.breathable(false);
        assert_eq!(game.run(10.0).len(), 2);
    }

    #[test]
    fn suffocation_stays_fed_up_all_session() {
        let mut game = suffocation();
        let forget = |game: &mut Game| {
            game.breathable(false);
            let calls: Vec<String> = game.run(5.0).into_iter().map(|(_, what)| what).collect();
            game.breathable(true);
            assert_eq!(game.run(2.0), said(&[(1.25, "air_again")]));
            calls
        };
        let (fresh, again, fed_up) = ("helmet_off", "helmet_off again", "helmet_off fed up");
        assert_eq!(forget(&mut game), [fresh, again, again]);
        assert_eq!(forget(&mut game), [fresh, again, fed_up]);
        game.engine.restart(); // the game crashed
        assert_eq!(forget(&mut game), [fresh, fed_up, fed_up]);
        assert_eq!(forget(&mut game), [fed_up, fed_up, fed_up]);
    }

    /// The supplied alerts for a ship that has no problems.
    fn ship() -> Game {
        let supplied = |id: &str, text: &str| {
            let mut alert = from_text(id, text);
            alert.on = true;
            alert
        };
        let mut game = Game::new(vec![
            supplied("fuel", include_str!("../alerts/fuel/alert.ini")),
            supplied("ship-damage", include_str!("../alerts/ship-damage/alert.ini")),
            supplied("landing-gear", include_str!("../alerts/landing-gear/alert.ini")),
            supplied("take-off", include_str!("../alerts/take-off/alert.ini")),
            supplied("intoxicated", include_str!("../alerts/intoxicated/alert.ini")),
            supplied("falling", include_str!("../alerts/falling/alert.ini")),
            supplied("temperature", include_str!("../alerts/temperature/alert.ini")),
        ]);
        for name in ["fuel", "shields", "hull"] {
            game.number(name, 100.0);
        }
        for (name, yes) in [("power.shields", true), ("power.engines", true), ("landed", false)] {
            game.facts.set(name, Some(Value::YesNo(yes)));
        }
        game.word("warning.missile", "ok");
        game.word("master_mode", "scm");
        game.word("vehicle_type", "ship");
        game
    }

    #[test]
    fn relief_comes_once_after_a_warning() {
        let mut game = ship();
        assert_eq!(game.run(60.0), []);
        for (name, bad, better, good, warning, relief) in [
            ("shields", 0.0, 30.0, 80.0, "shields_down", "shields_back"),
            ("hull", 40.0, 70.0, 100.0, "hull", "hull_fixed"),
            ("fuel", 5.0, 30.0, 90.0, "very_low", "refuelled"),
        ] {
            game.number(name, bad);
            let calls = game.run(12.0);
            assert!(calls.len() == 1 && calls[0].1 == warning, "{calls:?}");
            game.number(name, better); // a little better is not enough yet
            assert_eq!(game.run(100.0), [], "{name}");
            game.number(name, good);
            let calls: Vec<String> = game.run(100.0).into_iter().map(|(_, what)| what).collect();
            assert_eq!(calls, [relief]);
        }
        game.word("master_mode", "nav");
        game.word("warning.missile", "major");
        assert_eq!(game.run(1.0), said(&[(0.25, "missile")]));
        game.word("warning.missile", "ok");
        assert_eq!(game.run(1.0), []);
        game.word("warning.missile", "major"); // the next one
        assert_eq!(game.run(2.5).len(), 1);
        game.word("warning.missile", "ok");
        assert_eq!(game.run(60.0), said(&[(3.25, "missile_gone")]));
    }

    #[test]
    fn relief_for_the_landing_gear_is_quick() {
        let mut game = ship();
        for (name, value) in [("ground_distance", 20.0), ("speed", 10.0), ("climb", -2.0)] {
            game.number(name, value);
        }
        game.word("gear", "retracted");
        game.line = 3.0;
        assert_eq!(game.run(8.0), said(&[(3.25, "gear_up")])); // he does not nag
        game.engine.restart();
        assert_eq!(game.run(3.5), said(&[(3.25, "gear_up")]));
        game.word("gear", "deploying");
        assert_eq!(game.run(1.0), said(&[(0.5, "gear_down")])); // it cuts the warning off
        game.word("gear", "deployed");
        assert_eq!(game.run(60.0), []);
    }

    #[test]
    fn the_landing_gear_is_mentioned_twice_per_landing() {
        let mut game = ship();
        for (name, value) in [("ground_distance", 20.0), ("speed", 10.0), ("climb", -2.0)] {
            game.number(name, value);
        }
        game.line = 4.0;
        game.word("gear", "retracted");
        assert_eq!(game.run(2.5), []); // about to do it anyway
        game.word("gear", "deployed");
        game.run(5.0);
        game.word("gear", "retracted");
        assert_eq!(game.run(300.0), said(&[(3.25, "gear_up"), (22.0, "gear_up again")]));
        for _ in 0..5 {
            game.number("climb", 0.0); // hovers over the pad
            assert_eq!(game.run(20.0), []);
            game.number("climb", -2.0);
            assert_eq!(game.run(20.0), []);
        }
        game.number("ground_distance", 500.0); // off to somewhere else
        assert_eq!(game.run(90.0), []);
        game.number("ground_distance", 20.0);
        assert_eq!(game.run(10.0), said(&[(3.25, "gear_up")]));
    }

    #[test]
    fn hoverbikes_have_no_use_for_landing_gear() {
        for (vehicle, calls) in [("gravlev", 0), ("ground", 0), ("ship", 1)] {
            let mut game = ship();
            game.word("vehicle_type", vehicle);
            for (name, value) in [("ground_distance", 2.0), ("speed", 20.0), ("climb", -2.0)] {
                game.number(name, value);
            }
            game.word("gear", "retracted");
            assert_eq!(game.run(5.0).len(), calls, "{vehicle}");
            game.word("gear", "deployed");
            game.run(1.0);
            game.number("speed", 30.0);
            game.number("climb", 5.0);
            assert_eq!(game.run(15.0).len(), calls, "{vehicle}");
        }
    }

    /// The landing gear holds the ship at about 30 m/s.
    #[test]
    fn climbing_with_the_landing_gear_out_is_mocked_once() {
        let mut game = ship();
        game.word("gear", "deployed");
        let fly = |game: &mut Game, speed: f64, climb: f64, seconds: f64| {
            game.number("speed", speed);
            game.number("climb", climb);
            game.run(seconds)
        };
        // A hop as in a recording of the game, a slow climb, level flight, landing, and no limit.
        for (speed, climb, seconds) in
            [(22.0, 22.0, 2.0), (30.0, 30.0, 4.0), (10.0, 10.0, 60.0), (30.0, 0.0, 60.0), (30.0, -30.0, 60.0)]
        {
            assert_eq!(fly(&mut game, speed, climb, seconds), [], "{speed} {climb}");
        }
        assert_eq!(fly(&mut game, 120.0, 80.0, 60.0), []);
        assert_eq!(fly(&mut game, 29.8, 20.0, 60.0), said(&[(5.25, "still_out")]));
        assert_eq!(fly(&mut game, 0.0, 0.0, 10.0), []); // a short stop is the same climb
        assert_eq!(fly(&mut game, 29.8, 20.0, 10.0), []);
        game.word("gear", "retracting");
        assert_eq!(game.run(1.0), said(&[(0.5, "gear_in")]));
        game.word("gear", "retracted");
        assert_eq!(fly(&mut game, 30.0, 20.0, 60.0), []);
        game.word("gear", "deployed"); // the next take-off
        assert_eq!(game.run(10.0), said(&[(5.25, "still_out")]));
        game.number("speed", 0.0);
        game.run(60.0);
        game.word("gear", "retracting"); // too late to be about the climb
        assert_eq!(game.run(5.0), []);
    }

    /// Stands on the ground for a while, and then flies for this long.
    fn depart(game: &mut Game, seconds: f64) -> Vec<(f64, String)> {
        game.word("role", "pilot");
        game.facts.set("landed", Some(Value::YesNo(true)));
        assert_eq!(game.run(10.0), []);
        game.facts.set("landed", Some(Value::YesNo(false)));
        game.run(seconds)
    }

    #[test]
    fn leaving_unprepared_is_mocked_once() {
        let mut game = ship();
        assert_eq!(depart(&mut game, 60.0), []); // a ship without decoy launchers or quantum drive
        game.number("decoys", 24.0);
        game.number("quantum_fuel", 100.0);
        assert_eq!(depart(&mut game, 60.0), []);
        for (name, low, remark) in [
            ("fuel", 30.0, "left_fuel"),
            ("quantum_fuel", 20.0, "left_fuel"),
            ("decoys", 0.0, "left_decoys"),
            ("hull", 60.0, "left_damaged"),
        ] {
            game.number(name, low);
            assert_eq!(depart(&mut game, 20.0), said(&[(8.25, remark)]), "{name}");
            assert_eq!(depart(&mut game, 900.0), [], "{name}"); // a second stop on the same trip
            game.number(name, 100.0);
            assert_eq!(depart(&mut game, 900.0), [], "{name}"); // too late to be about the first one
        }
        // It only counts what was missing at the start.
        assert_eq!(depart(&mut game, 30.0), []);
        game.number("decoys", 0.0);
        game.number("fuel", 30.0);
        assert_eq!(game.run(60.0), []);
    }

    #[test]
    fn turning_back_to_restock_is_mocked_too() {
        let mut game = ship();
        game.number("decoys", 24.0);
        game.number("fuel", 30.0);
        assert_eq!(depart(&mut game, 50.0), said(&[(8.25, "left_fuel")]));
        game.facts.set("landed", Some(Value::YesNo(true)));
        assert_eq!(game.run(20.0), []);
        // Switching the ship off and on is not refuelling.
        game.number("fuel", 0.0);
        assert_eq!(game.run(5.0), []);
        game.number("fuel", 30.0);
        assert_eq!(game.run(5.0), []);
        // The player walks to a terminal, and back to the ship.
        game.facts.set("landed", None);
        game.facts.set("fuel", None);
        game.facts.set("decoys", None);
        assert_eq!(game.run(60.0), []);
        game.facts.set("landed", Some(Value::YesNo(true)));
        game.number("decoys", 24.0);
        game.number("fuel", 100.0);
        assert_eq!(game.run(10.0), said(&[(2.25, "restocked")]));
        assert_eq!(depart(&mut game, 1000.0), []);
        // Back much later, that is simply the next stop.
        game.number("fuel", 30.0);
        assert_eq!(depart(&mut game, 100.0), said(&[(8.25, "left_fuel")]));
        game.facts.set("landed", Some(Value::YesNo(true)));
        assert_eq!(game.run(5.0), []);
        game.number("fuel", 100.0);
        assert_eq!(game.run(60.0), []);
    }

    #[test]
    fn used_countermeasures_should_be_replaced() {
        let mut game = ship();
        let load = |game: &mut Game, decoys: f64, noise: f64| {
            game.number("decoys", decoys);
            game.number("noise", noise);
        };
        load(&mut game, 25.0, 0.0); // started with no noise at all, as seen in the game
        assert_eq!(depart(&mut game, 20.0), said(&[(8.25, "left_unstocked")]));
        game.facts.set("landed", Some(Value::YesNo(true)));
        assert_eq!(game.run(10.0), []);
        load(&mut game, 25.0, 10.0);
        assert_eq!(game.run(10.0), said(&[(2.25, "restocked")]));
        assert_eq!(depart(&mut game, 1000.0), []);
        load(&mut game, 22.0, 9.0); // not worth a word
        assert_eq!(depart(&mut game, 1000.0), []);
        load(&mut game, 25.0, 8.0);
        assert_eq!(depart(&mut game, 1000.0), said(&[(8.25, "left_unstocked")]));
        load(&mut game, 20.0, 10.0);
        assert_eq!(depart(&mut game, 1000.0), said(&[(8.25, "left_unstocked")]));
        load(&mut game, 4.0, 0.0); // one remark, about what matters more
        assert_eq!(depart(&mut game, 1000.0), said(&[(8.25, "left_decoys")]));
        load(&mut game, 25.0, 10.0);
        assert_eq!(depart(&mut game, 20.0), []);
        load(&mut game, 10.0, 0.0); // used in flight
        assert_eq!(game.run(100.0), []);
    }

    #[test]
    fn what_is_used_up_after_lift_off_was_there() {
        for (name, low) in [("noise", 0.0), ("decoys", 0.0), ("decoys", 15.0), ("fuel", 30.0), ("hull", 60.0)]
        {
            let mut game = ship();
            game.number("decoys", 25.0);
            game.number("noise", 10.0);
            assert_eq!(depart(&mut game, 4.0), []);
            game.number(name, low); // hovering over the pad
            assert_eq!(game.run(60.0), [], "{name}");
        }
    }

    #[test]
    fn a_restock_makes_him_look_again() {
        let mut game = ship();
        let load = |game: &mut Game, decoys: f64, noise: f64| {
            game.number("decoys", decoys);
            game.number("noise", noise);
        };
        load(&mut game, 25.0, 10.0);
        assert_eq!(depart(&mut game, 30.0), []);
        load(&mut game, 25.0, 0.0);
        assert_eq!(depart(&mut game, 100.0), said(&[(8.25, "left_unstocked")]));
        assert_eq!(depart(&mut game, 30.0), []); // the same thing is still missing
        load(&mut game, 25.0, 10.0);
        assert_eq!(depart(&mut game, 30.0), []);
        load(&mut game, 0.0, 0.0);
        assert_eq!(depart(&mut game, 100.0), said(&[(8.25, "left_decoys")]));
        assert_eq!(depart(&mut game, 30.0), []);
        // The same with fuel, in a ship without launchers.
        let mut game = ship();
        for _ in 0..2 {
            game.number("fuel", 30.0);
            assert_eq!(depart(&mut game, 100.0), said(&[(8.25, "left_fuel")]));
            assert_eq!(depart(&mut game, 30.0), []);
            game.number("fuel", 100.0);
            assert_eq!(depart(&mut game, 30.0), []);
        }
    }

    #[test]
    fn a_stay_in_armistice_makes_him_look_again() {
        let mut game = ship();
        let armistice = |game: &mut Game, yes| game.facts.set("armistice", Some(Value::YesNo(yes)));
        armistice(&mut game, true);
        game.number("decoys", 0.0);
        assert_eq!(depart(&mut game, 100.0), said(&[(8.25, "left_decoys")]));
        assert_eq!(depart(&mut game, 20.0), []); // 2 minutes after the remark
        armistice(&mut game, false);
        game.run(10.0);
        armistice(&mut game, true);
        assert_eq!(depart(&mut game, 120.0), []); // a new stay, and it was too short
        game.facts.set("landed", None); // on foot
        assert_eq!(game.run(60.0), []);
        assert_eq!(depart(&mut game, 100.0), said(&[(8.25, "left_decoys")]));
        // Flying around in it is no reason to speak before the next take-off.
        assert_eq!(game.run(300.0), []);
        armistice(&mut game, false);
        assert_eq!(depart(&mut game, 30.0), said(&[(8.25, "left_decoys")]));
        assert_eq!(game.run(300.0), []); // without armistice, nothing changes
        assert_eq!(depart(&mut game, 30.0), []);
    }

    #[test]
    fn open_doors_are_one_remark() {
        let mut game = ship();
        game.word("doors", "open");
        assert_eq!(depart(&mut game, 40.0), said(&[(30.25, "doors_open")]));
        game.word("doors", "closed");
        assert_eq!(game.run(60.0), said(&[(0.75, "doors_closed")]));
        game.word("doors", "open"); // in flight, it is on purpose
        assert_eq!(game.run(60.0), []);
        // Little fuel is another mistake, and he does not wait with that.
        let mut game = ship();
        game.word("doors", "open");
        game.number("fuel", 30.0);
        assert_eq!(depart(&mut game, 40.0), said(&[(8.25, "left_fuel"), (30.25, "doors_open")]));
        // They were still closing.
        let mut game = ship();
        game.word("doors", "open");
        assert_eq!(depart(&mut game, 29.0), []);
        game.word("doors", "closed");
        assert_eq!(game.run(60.0), []);
    }

    #[test]
    fn only_intoxicated_pilots_are_mocked() {
        let mut game = ship();
        game.number("intoxication", 2.0);
        game.word("role", "gunner");
        assert_eq!(game.run(60.0), []);
        game.number("intoxication", 0.0);
        assert_eq!(depart(&mut game, 60.0), []);
        game.number("intoxication", 1.0);
        assert_eq!(depart(&mut game, 60.0), said(&[(3.25, "mild")]));
        game.number("intoxication", 2.0); // one more
        assert_eq!(depart(&mut game, 60.0), said(&[(3.25, "intoxicated")]));
        game.number("intoxication", 1.0); // sobering up
        assert_eq!(depart(&mut game, 700.0), []);
        game.number("intoxication", 0.0);
        assert_eq!(game.run(60.0), []);
        game.number("intoxication", 3.0); // knocked out
        assert_eq!(game.run(60.0), []);
    }

    #[test]
    fn falling_without_thrust_gets_urgent_near_the_ground() {
        let mut game = ship();
        let names = |calls: Vec<(f64, String)>| calls.into_iter().map(|(_, what)| what).collect::<Vec<_>>();
        game.word("warning.thrusters", "ok");
        game.number("altitude", 30000.0);
        game.number("climb", -300.0);
        assert_eq!(game.run(30.0), []); // a steep descent with working engines
        game.facts.set("power.engines", Some(Value::YesNo(false)));
        assert_eq!(game.run(30.0), said(&[(1.25, "falling")])); // the ground is still too far away to measure
        game.number("ground_distance", 6000.0);
        assert_eq!(game.run(5.0), []);
        game.number("ground_distance", 4000.0); // 13 seconds left
        assert_eq!(
            game.run(8.0),
            said(&[(0.75, "falling_low"), (3.75, "falling_low again"), (6.75, "falling_low again")])
        );
        game.facts.set("power.engines", Some(Value::YesNo(true)));
        assert_eq!(game.run(3.0), []); // still sinking
        game.number("climb", 0.0);
        assert_eq!(game.run(60.0), said(&[(1.25, "thrust_back")]));
        // Broken thrusters, and slower.
        game.word("warning.thrusters", "major");
        game.number("climb", -100.0);
        assert_eq!(game.run(20.0), said(&[(1.25, "falling")]));
        game.number("ground_distance", 1900.0);
        assert_eq!(names(game.run(3.0)), ["falling_low"]);
        game.facts.set("landed", Some(Value::YesNo(true))); // more or less
        game.number("climb", 0.0);
        game.word("warning.thrusters", "ok");
        assert_eq!(game.run(100.0), []);
        // Switching off in space or a little above the ground.
        game.facts.set("landed", Some(Value::YesNo(false)));
        game.facts.set("power.engines", Some(Value::YesNo(false)));
        game.number("climb", -10.0);
        assert_eq!(game.run(60.0), []);
        game.facts.set("ground_distance", None);
        game.facts.set("altitude", None);
        game.number("climb", -500.0);
        assert_eq!(game.run(60.0), []);
    }

    #[test]
    fn temperature_is_a_quiet_notice() {
        let mut game = ship();
        for normal in [0.0, 36.5, 35.5, 38.0] {
            game.number("body_temperature", normal);
            assert_eq!(game.run(60.0), [], "{normal}");
        }
        for (value, notice) in [(34.5, "cold"), (39.0, "hot")] {
            game.number("body_temperature", value);
            assert_eq!(game.run(600.0), said(&[(10.25, notice)]));
            game.number("body_temperature", 36.5);
            assert_eq!(game.run(600.0), said(&[(5.25, "normal_again")]));
        }
    }

    #[test]
    fn relief_never_cuts_off_another_warning() {
        let mut game = ship();
        game.number("shields", 0.0);
        assert_eq!(game.run(12.0).len(), 1);
        game.line = 5.0;
        game.word("master_mode", "nav");
        game.word("warning.missile", "major");
        assert_eq!(game.run(1.0), said(&[(0.25, "missile")]));
        game.number("shields", 100.0);
        game.word("warning.missile", "ok");
        assert_eq!(game.run(2.0), []); // the missile is still being told
        assert!(game.run(30.0).iter().any(|(_, what)| what == "shields_back"));
    }

    /// As in a recording of the game: ships report 0 for things that are only switched off.
    #[test]
    fn taking_off_is_no_emergency() {
        let mut game = ship();
        let power = |game: &mut Game, on: bool| {
            for name in ["power.shields", "power.engines"] {
                game.facts.set(name, Some(Value::YesNo(on)));
            }
        };
        for name in ["shields", "fuel", "quantum_fuel", "hull"] {
            game.facts.set(name, None);
        }
        power(&mut game, false);
        game.facts.set("landed", Some(Value::YesNo(true)));
        for name in ["shields", "fuel", "quantum_fuel"] {
            game.number(name, 0.0);
        }
        assert_eq!(game.run(60.0), []);
        game.number("fuel", 100.0);
        game.number("quantum_fuel", 100.0);
        power(&mut game, true);
        assert_eq!(game.run(5.0), []);
        game.facts.set("landed", Some(Value::YesNo(false)));
        assert_eq!(game.run(10.0), []);
        game.number("shields", 100.0);
        game.facts.set("power.shields", Some(Value::YesNo(false))); // NAV mode
        game.number("shields", 0.0);
        assert_eq!(game.run(60.0), []);
        game.facts.set("power.shields", Some(Value::YesNo(true))); // SCM mode again
        assert_eq!(game.run(0.25), []);
        game.number("shields", 3.0);
        assert_eq!(game.run(60.0), []);
        // To NAV and back within seconds: both changes look like a hit for a moment.
        game.number("shields", 2.0);
        assert_eq!(game.run(0.25), []);
        game.facts.set("power.shields", Some(Value::YesNo(false)));
        game.number("shields", 0.0);
        assert_eq!(game.run(10.0), []);
        game.facts.set("power.shields", Some(Value::YesNo(true)));
        assert_eq!(game.run(0.25), []);
        game.number("shields", 50.0);
        assert_eq!(game.run(5.0), []);
        game.number("shields", 0.0); // now somebody shot them down
        assert_eq!(game.run(60.0), said(&[(10.75, "shields_down")])); // once is enough
    }

    /// The game itself says that a missile is coming and that the shields are down.
    #[test]
    fn the_game_is_not_repeated() {
        let mut game = ship();
        game.word("warning.missile", "major");
        assert_eq!(game.run(20.0), []);
        game.word("master_mode", "nav"); // no decoys in this mode
        assert_eq!(game.run(1.0), said(&[(0.25, "missile")]));
        game.word("master_mode", "scm");
        assert_eq!(game.run(20.0), []);
        game.word("warning.missile", "ok");
        game.run(60.0);
        game.number("shields", 0.0);
        assert_eq!(game.run(8.0), []);
        game.number("shields", 10.0); // the pilot got away
        assert_eq!(game.run(8.0), []);
        game.number("shields", 0.0); // and came back
        assert_eq!(game.run(8.0), []);
        assert_eq!(game.run(30.0), said(&[(2.25, "shields_down")]));
    }

    #[test]
    fn fuel_speaks_once_between_the_warnings_of_the_game() {
        let mut game = ship();
        for fuel in [75.0, 50.0, 25.0, 17.0] {
            game.number("fuel", fuel);
            assert_eq!(game.run(60.0), [], "{fuel}");
        }
        game.number("fuel", 16.9);
        assert_eq!(game.run(600.0), said(&[(0.75, "very_low")]));
        game.number("fuel", 0.0);
        assert_eq!(game.run(600.0), []);
    }

    #[test]
    fn a_silent_rule_is_not_the_last_one() {
        let text = "[a]\nwhen = fuel < 5\n[b]\nwhen = hull < 5\nsilent = yes\n\
                    [c]\nfollows = b\nwhen = hull < 5\nafter = 2";
        let mut game = Game::new(vec![from_text("x", text)]);
        game.number("fuel", 0.0);
        assert_eq!(game.run(1.0).len(), 1);
        game.number("hull", 0.0);
        assert_eq!(game.run(1.0), []);
        assert_eq!(game.engine.block_last(), Some(("x".into(), "a".into())));
        assert_eq!(game.run(5.0), said(&[(1.75, "c")]));
    }

    #[test]
    fn another_ship_is_not_a_repaired_one() {
        let mut game = ship();
        game.number("hull", 20.0);
        game.number("fuel", 5.0);
        assert_eq!(game.run(5.0).len(), 2);
        game.tick(&[Moment::Event(4)]); // left the seat
        game.number("hull", 100.0);
        game.number("fuel", 100.0);
        assert_eq!(game.run(60.0), []);
    }

    #[test]
    fn oxygen_is_fine_again() {
        let mut game = suffocation();
        game.helmet(Some("on"));
        game.number("oxygen", 50.0);
        assert_eq!(game.run(1.0), said(&[(0.75, "oxygen_low")]));
        game.number("oxygen", 80.0);
        assert_eq!(game.run(20.0), []);
        game.number("oxygen", 99.0);
        assert_eq!(game.run(20.0), said(&[(1.25, "oxygen_ok")]));
    }

    #[test]
    fn a_wild_alert_can_be_blocked() {
        let mut game = ship();
        assert_eq!(game.engine.block_last(), None); // nothing has spoken
        game.word("master_mode", "nav");
        game.word("warning.missile", "major");
        assert!(game.run(20.0).len() > 3);
        assert_eq!(game.engine.block_last(), Some(("ship-damage".into(), "missile".into())));
        assert_eq!(game.engine.block_last(), None); // only once
        assert_eq!(game.run(20.0), []);
        game.engine.restart(); // the game crashed
        assert_eq!(game.run(20.0), []);
        game.word("warning.missile", "ok"); // no relief without a warning
        assert_eq!(game.run(20.0), []);
        assert!(game.engine.unblock());
        game.word("warning.missile", "major");
        assert_eq!(game.run(1.0).len(), 1);
        game.word("warning.missile", "ok");
        assert_eq!(game.run(1.0), []); // the relief is about to come
        assert!(game.engine.block_last().is_some());
        assert_eq!(game.run(20.0), []);
        game.number("shields", 0.0); // the rest of the alert still works
        assert_eq!(game.run(12.0), said(&[(10.75, "shields_down")]));
        assert!(game.engine.unblock());
        assert!(!game.engine.unblock());
        game.word("warning.missile", "major");
        assert_eq!(game.run(1.0), said(&[(0.25, "missile")]));
    }

    #[test]
    fn a_missile_does_not_wait_for_other_warnings() {
        let mut game = ship();
        game.line = 6.0;
        game.number("fuel", 5.0);
        assert_eq!(game.run(1.0), said(&[(0.75, "very_low")]));
        game.number("shields", 0.0);
        game.facts.set("power.shields", Some(Value::YesNo(true)));
        assert_eq!(game.run(12.0), said(&[(10.75, "shields_down")]));
        game.word("master_mode", "nav");
        game.facts.set("warning.missile", Some(Value::Text("major".into())));
        assert_eq!(game.run(1.0), said(&[(0.25, "missile")]));
    }

    #[test]
    fn suffocation_tells_the_cases_apart() {
        let mut game = suffocation();
        game.breathable(false);
        game.number("oxygen", 10.0);
        assert_eq!(game.run(1.0), said(&[(0.75, "helmet_off")])); // the helmet says what to do
        game.helmet(None);
        assert_eq!(game.run(1.0), said(&[(0.75, "check_helmet")]));
        game.helmet(Some("on"));
        assert_eq!(game.run(2.0), said(&[(0.25, "helmet_on"), (0.75, "oxygen_low")]));
        game.number("oxygen", 20.0); // rising: no need to worry
        assert_eq!(game.run(20.0), []);
        game.number("oxygen", 15.0);
        assert_eq!(game.run(1.0), said(&[(0.75, "oxygen_low")]));
        game.breathable(true);
        game.helmet(Some("off")); // good air again: oxygen lags behind, but the danger is over
        assert_eq!(game.run(10.0), []);
    }

    #[test]
    fn putting_the_helmet_on_gets_one_answer() {
        let mut game = suffocation();
        game.line = 5.0;
        game.helmet(Some("on"));
        game.breathable(false);
        assert_eq!(game.run(5.0), []); // nobody had to ask
        game.helmet(Some("off"));
        assert_eq!(game.run(1.0).len(), 1);
        game.helmet(Some("on"));
        assert_eq!(game.run(30.0), said(&[(0.25, "helmet_on")])); // it cuts the warning off
        game.helmet(Some("off"));
        assert_eq!(game.run(1.0).len(), 1);
        game.breathable(true);
        game.run(2.0);
        game.helmet(Some("on")); // later, in good air
        assert_eq!(game.run(5.0), []);
    }

    #[test]
    fn reaching_air_without_the_helmet_gets_one_answer() {
        let mut game = suffocation();
        game.line = 3.0;
        let warn = |game: &mut Game| {
            game.breathable(false);
            assert_eq!(game.run(1.0).len(), 1);
            game.breathable(true);
        };
        warn(&mut game);
        assert_eq!(game.run(20.0), said(&[(1.25, "air_again")])); // it cuts the warning off
        game.helmet(Some("on"));
        assert_eq!(game.run(5.0), []);
        // The helmet goes on just after reaching the air: only one of the two speaks.
        game.helmet(Some("off"));
        warn(&mut game);
        assert_eq!(game.run(0.5), []);
        game.helmet(Some("on"));
        assert_eq!(game.run(20.0), said(&[(0.25, "helmet_on")]));
        // Nobody was warned, or we cannot tell whether the helmet is off.
        game.helmet(Some("off"));
        game.breathable(false);
        game.run(0.25);
        game.breathable(true);
        assert_eq!(game.run(5.0), []);
        warn(&mut game);
        game.helmet(None);
        assert_eq!(game.run(5.0), []);
    }

    #[test]
    fn waking_up_in_a_hospital_is_not_reaching_air() {
        for event in [1, 2, 5] {
            for early in [true, false] {
                let mut game = suffocation();
                game.breathable(false);
                game.run(5.0);
                if early {
                    game.tick(&[Moment::Event(event)]);
                }
                game.breathable(true);
                game.run(0.5);
                if !early {
                    game.tick(&[Moment::Event(event)]);
                }
                assert_eq!(game.run(10.0), [], "event {event}, early: {early}");
            }
        }
    }

    #[test]
    fn a_flicker_is_not_a_new_warning() {
        let mut game = suffocation();
        game.breathable(false);
        game.run(0.75);
        game.breathable(true);
        game.run(0.5);
        game.breathable(false);
        assert_eq!(game.run(2.0), said(&[(1.5, "helmet_off again")]));
    }

    #[test]
    fn a_higher_priority_cuts_in() {
        let mut game = Game::new(vec![
            from_text("a", "[fuel]\nwhen = fuel < 20\nrepeat = 2\n[chat]\nwhen = fuel < 20\npriority = low"),
            from_text("b", "[shields]\nwhen = shields < 20\npriority = high"),
        ]);
        game.line = 4.0;
        game.number("fuel", 10.0);
        assert_eq!(game.run(2.0), said(&[(0.75, "fuel")]));
        game.number("shields", 10.0);
        // "shields" speaks once, because it has no "repeat". The others wait for the end.
        let expected = [(0.75, "shields"), (4.75, "chat"), (6.5, "fuel again")];
        assert_eq!(game.run(12.0), said(&expected));
    }

    #[test]
    fn tells_about_moments_once() {
        let text = "[done]\non = notice Done: *\nwhen = fuel > 5\n[downed]\non = event downed\nrepeat = 60";
        let mut game = Game::new(vec![from_text("a", text)]);
        let done = |what: &str| [Moment::Notice(format!("Done: {what}"))];
        let downed = [Moment::Event(6)];
        assert_eq!(game.tick(&done("x")), None); // fuel is unknown
        game.number("fuel", 10.0);
        assert_eq!(game.tick(&[]), None);
        assert_eq!(game.tick(&done("x")).unwrap(), "donex");
        assert_eq!(game.run(5.0), []);
        assert_eq!(game.tick(&done("y")).unwrap(), "doney");
        assert_eq!(game.tick(&downed).unwrap(), "downed");
        assert_eq!(game.tick(&downed), None); // too soon
        for (line, expected) in [(5.0, 1), (15.0, 0)] {
            game.run(60.0);
            game.line = line;
            assert!(game.tick(&done("x")).is_some());
            assert_eq!(game.tick(&downed), None); // it waits, but not for long
            assert_eq!(game.run(20.0).len(), expected);
        }
    }

    /// Somebody who feels fine and stands in an armistice zone, with the supplied alert.
    fn bystander() -> Game {
        let text = include_str!("../alerts/out-of-the-blue/alert.ini");
        let mut game = Game::new(vec![from_text("out-of-the-blue", text)]);
        game.word("game_state", "playing");
        game.breathable(true);
        game.number("body_temperature", 36.5);
        game.number("health", 100.0);
        game.word("movement", "on_foot");
        game.facts.set("armistice", Some(Value::YesNo(true)));
        assert_eq!(game.run(30.0), []);
        game
    }

    fn happens(game: &mut Game, event: u64) {
        crate::alerts::remember(&game.alerts, &Moment::Event(event), &mut game.facts);
        assert_eq!(game.tick(&[Moment::Event(event)]), None);
    }

    /// As in a recording of the game: health is 0 at once, and "dead" comes a moment later.
    fn drop_dead(game: &mut Game) -> Vec<(f64, String)> {
        game.number("health", 0.0);
        happens(game, 2);
        let mut calls = game.run(18.0);
        for name in ["health", "movement", "armistice"] {
            game.facts.set(name, None);
        }
        calls.extend(game.run(1.5));
        game.number("health", 100.0);
        game.word("movement", "on_foot");
        game.facts.set("armistice", Some(Value::YesNo(true)));
        calls.extend(game.run(60.0));
        calls
    }

    #[test]
    fn dropping_dead_in_safety_surprises_him_every_five_minutes() {
        let mut game = bystander();
        let both = said(&[(2.0, "gone"), (2.25, "back")]);
        assert_eq!(drop_dead(&mut game), both);
        for _ in 0..2 {
            game.engine.let_go();
            assert_eq!(drop_dead(&mut game), []); // too soon to be funny again
            assert_eq!(game.engine.let_go(), [("out-of-the-blue".into(), "gone".into())]);
            // the log says so
        }
        assert_eq!(game.run(150.0), []);
        assert_eq!(drop_dead(&mut game), both); // the pause counts from the last remark
        assert_eq!(drop_dead(&mut game), []);
    }

    #[test]
    fn a_gap_in_telemetry_does_not_swallow_the_answer() {
        let mut game = bystander();
        game.number("health", 0.0);
        assert_eq!(game.run(1.0), []);
        game.facts.set("health", None);
        assert_eq!(game.run(0.25), []);
        game.number("health", 0.0);
        assert_eq!(game.run(1.0), said(&[(1.0, "gone")]));
        let mut game = bystander();
        game.number("health", 0.0);
        assert_eq!(game.run(1.0), []);
        game.number("health", 60.0); // that is no gap: somebody helped
        assert_eq!(game.run(5.0), []);
    }

    #[test]
    fn a_scratch_or_an_unknown_value_does_not_keep_him_quiet() {
        let both = said(&[(2.0, "gone"), (2.25, "back")]);
        let mut game = bystander();
        game.number("health", 30.0);
        game.run(5.0);
        assert_eq!(drop_dead(&mut game), both);
        let mut game = bystander();
        for name in ["body_temperature", "breathable", "helmet", "oxygen"] {
            game.facts.set(name, None);
        }
        game.run(5.0);
        assert_eq!(drop_dead(&mut game), both);
    }

    #[test]
    fn other_deaths_are_no_surprise() {
        let mut game = bystander();
        game.facts.set("armistice", Some(Value::YesNo(false))); // maybe somebody shot you
        game.run(5.0);
        assert_eq!(drop_dead(&mut game), []);
        let mut game = bystander();
        game.number("health", 20.0); // dying slowly
        game.run(5.0);
        assert_eq!(drop_dead(&mut game), []);
        let mut game = bystander();
        game.word("movement", "seated");
        game.run(5.0);
        assert_eq!(drop_dead(&mut game), []);
        let mut game = bystander();
        game.breathable(false); // no air is no riddle
        game.word("helmet", "off");
        assert_eq!(drop_dead(&mut game), []);
        let mut game = bystander();
        game.number("health", 0.0); // down first, and dead two minutes later: that is one surprise
        happens(&mut game, 6);
        assert_eq!(game.run(120.0), said(&[(2.0, "gone")]));
        assert_eq!(drop_dead(&mut game), said(&[(2.25, "back")]));
        let mut game = bystander();
        game.word("game_state", "menu"); // leaving the game is no death
        game.number("health", 0.0);
        assert_eq!(game.run(60.0), []);
    }

    /// Somebody in good health and good air, with the supplied alert.
    fn mortal() -> Game {
        let text = include_str!("../alerts/last-words/alert.ini");
        let mut game = Game::new(vec![from_text("last-words", text)]);
        game.number("health", 100.0);
        game.number("oxygen", 100.0);
        game.number("body_temperature", 36.5);
        game.breathable(true);
        game.helmet(Some("on"));
        assert_eq!(game.run(5.0), []);
        game
    }

    /// Lines as the game wrote them in November 2026, shortened.
    const CRASH: &str = "<2026-11-25T08:30:18.004Z> [Notice] <FatalCollision> Fatal Collision occured for vehicle \
         CRUS_Starfighter_Inferno_948731411748 [Part: body, Pos: x: 1.0, y: 2.0, z: 3.0, Zone: pyro4, PlayerPilot: 1] \
         after hitting entity: UNKNOWN [Zone: UNKNOWN State: ]. [Team_CGP4][Vehicle]";
    const DEAD_IN_SHIP: &str = "<2026-11-25T08:30:18.304Z> [Notice] <[ActorState] Dead> [ACTOR STATE]\
         [CSCActorControlStateDead::PrePhysicsUpdate] Actor 'Me' [1] ejected from zone \
         'CRUS_Starfighter_Inferno_948731411748' [2] to zone 'pyro4' [3] due to previous zone being in a \
         destroyed vehicle with detached interior. [Team_ActorFeatures][Actor]";

    fn logs(game: &mut Game, line: &str) -> Option<String> {
        let moment = Moment::Log(line.into());
        crate::alerts::remember(&game.alerts, &moment, &mut game.facts);
        game.tick(&[moment])
    }

    fn dies(game: &mut Game, event: u64) -> Option<String> {
        crate::alerts::remember(&game.alerts, &Moment::Event(event), &mut game.facts);
        let said = game.tick(&[Moment::Event(event)]);
        said.or_else(|| game.run(11.0).pop().map(|(_, what)| what))
    }

    #[test]
    fn a_crash_is_one_remark() {
        let mut game = mortal();
        happens(&mut game, 3); // into the pilot's seat
        assert_eq!(logs(&mut game, CRASH).as_deref(), Some("crashed"));
        assert_eq!(logs(&mut game, DEAD_IN_SHIP), None); // that was the crash, not a second death
        assert_eq!(dies(&mut game, 2), None);
        assert_eq!(game.run(60.0), []);
        happens(&mut game, 3); // the next ship is shot to pieces
        assert_eq!(logs(&mut game, DEAD_IN_SHIP).as_deref(), Some("blown_up"));
        game.breathable(false); // thrown out into space, and the helmet was in the locker
        game.helmet(Some("off"));
        assert_eq!(dies(&mut game, 2), None);
        assert_eq!(game.run(60.0), []);
        happens(&mut game, 5); // alive again, and outside without a helmet
        assert_eq!(dies(&mut game, 6).as_deref(), Some("suffocated"));
    }

    #[test]
    fn crashing_again_and_again_wears_him_out() {
        let mut game = mortal();
        let mut said = Vec::new();
        for _ in 0..5 {
            happens(&mut game, 3);
            said.extend(logs(&mut game, CRASH));
            game.run(60.0);
        }
        assert_eq!(said, ["crashed", "crashed", "crashed", "crashed fed up", "crashed fed up"]);
    }

    #[test]
    fn dying_without_air_is_told_once() {
        let mut game = mortal();
        game.breathable(false);
        game.helmet(Some("off"));
        game.number("oxygen", 20.0);
        game.number("body_temperature", 30.0); // a cold vacuum: the air is what mattered
        assert_eq!(dies(&mut game, 6).as_deref(), Some("suffocated"));
        assert_eq!(dies(&mut game, 2), None); // lying there until the end changes nothing
        let mut game = mortal();
        game.breathable(false); // with the helmet on, only an empty tank counts
        assert_eq!(dies(&mut game, 2), None);
        game.helmet(None);
        assert_eq!(dies(&mut game, 2).as_deref(), Some("suffocated"));
    }

    #[test]
    fn cold_and_heat_are_told_apart() {
        let mut game = mortal();
        game.number("body_temperature", 31.0);
        assert_eq!(dies(&mut game, 2).as_deref(), Some("frozen"));
        let mut game = mortal();
        game.number("body_temperature", 42.0);
        assert_eq!(dies(&mut game, 6).as_deref(), Some("overheated"));
    }

    #[test]
    fn an_ordinary_death_gets_no_remark() {
        let mut game = mortal();
        game.number("health", 0.0);
        assert_eq!(dies(&mut game, 6), None);
        assert_eq!(dies(&mut game, 2), None);
        game.word("movement", "seated");
        assert_eq!(dies(&mut game, 2), None);
    }

    /// The pilot of a ship in space, with the supplied alert.
    fn traveler() -> Game {
        let text = include_str!("../alerts/anyone-there/alert.ini");
        let mut game = Game::new(vec![from_text("anyone-there", text)]);
        game.word("role", "pilot");
        game.facts.set("landed", Some(Value::YesNo(false)));
        game.word("quantum", "idle");
        game.number("speed", 0.0);
        game
    }

    fn jump(game: &mut Game, seconds: f64, then: &str) {
        game.word("quantum", "traveling");
        game.number("speed", 100_000_000.0);
        assert_eq!(game.run(seconds), []);
        game.word("quantum", then);
        game.number("speed", 0.0);
    }

    #[test]
    fn nobody_moves_after_a_jump() {
        for then in ["off", "idle", "cooldown"] {
            let mut game = traveler();
            assert_eq!(game.run(100.0), []); // standing still is fine without a jump
            jump(&mut game, 60.0, then);
            let calls = game.run(600.0);
            assert!(calls.len() == 1 && calls[0].1 == "still_there", "{calls:?}");
            assert!((30.0..31.0).contains(&calls[0].0), "{calls:?}");
            game.number("speed", 50.0);
            assert_eq!(game.run(60.0), said(&[(1.25, "moving_again")]));
            jump(&mut game, 60.0, then); // much later: a new journey
            assert_eq!(game.run(40.0).len(), 1);
            game.facts.set("role", None); // leaves the seat, which is an answer, too
            game.tick(&[Moment::Event(4)]);
            game.word("role", "pilot");
            game.number("speed", 50.0);
            assert_eq!(game.run(60.0), []);
        }
    }

    #[test]
    fn who_goes_on_after_a_jump_is_awake() {
        let mut game = traveler();
        jump(&mut game, 60.0, "idle");
        assert_eq!(game.run(10.0), []);
        game.number("speed", 100.0); // flies on, and stops somewhere else
        assert_eq!(game.run(30.0), []);
        game.number("speed", 0.0);
        assert_eq!(game.run(300.0), []);
        let mut game = traveler();
        jump(&mut game, 60.0, "cooldown");
        assert_eq!(game.run(10.0), []);
        game.word("quantum", "aligning"); // lines up the next jump
        assert_eq!(game.run(30.0), []);
        jump(&mut game, 60.0, "cooldown");
        assert_eq!(game.run(60.0).len(), 1);
        jump_away(&mut game);
        assert_eq!(game.run(300.0), []); // one remark for each journey
        let mut game = traveler();
        game.word("role", "gunner");
        jump(&mut game, 60.0, "idle");
        assert_eq!(game.run(60.0), []);
    }

    #[test]
    fn comings_and_goings_are_noticed_once() {
        let text = include_str!("../alerts/comings-and-goings/alert.ini");
        let mut game = Game::new(vec![from_text("comings-and-goings", text)]);
        let state = |game: &mut Game, state: &str, entered: Option<&str>| {
            game.word("game_state", state);
            game.facts.set("entered", entered.map(|way| Value::Text(way.into())));
        };
        state(&mut game, "menu", None);
        assert_eq!(game.run(600.0), []);
        state(&mut game, "loading", None);
        assert_eq!(game.run(60.0), []);
        state(&mut game, "playing", Some("first"));
        assert_eq!(game.run(60.0), said(&[(5.25, "hello")]));
        state(&mut game, "menu", None); // after a minute, that is not worth a word
        assert_eq!(game.run(60.0), []);
        state(&mut game, "playing", Some("again"));
        assert_eq!(game.run(600.0), []);
        state(&mut game, "loading", None);
        assert_eq!(game.run(20.0), []);
        state(&mut game, "menu", None);
        assert_eq!(game.run(600.0), said(&[(3.25, "menu")]));
        state(&mut game, "playing", Some("again"));
        assert_eq!(game.run(600.0), []);
        let crash = Moment::Log("Cloud Imperium Games public crash handler taking over...".into());
        game.facts.set("game_state", None);
        game.facts.set("entered", None);
        assert_eq!(game.tick(&[crash]).as_deref(), Some("crash"));
        assert_eq!(game.run(60.0), []);
        game.engine.restart();
        state(&mut game, "menu", None); // not back from playing, but from the crash
        assert_eq!(game.run(60.0), []);
        state(&mut game, "playing", Some("after_crash"));
        assert_eq!(game.run(600.0), said(&[(5.25, "after_crash")]));
        let quit = Moment::Log("<SystemQuit> CSystem::Quit invoked with - cause=30016".into());
        assert_eq!(game.tick(&[quit]), None);
    }

    /// What is said during a jump that takes this many seconds.
    fn arrivals(game: &mut Game, seconds: u32) -> Vec<f64> {
        let mut calls = Vec::new();
        game.word("quantum", "traveling");
        for left in (0..seconds).rev() {
            game.number("quantum_eta", f64::from(left) + 0.5);
            for (time, rule) in game.run(1.0) {
                assert_eq!(rule, "arriving");
                calls.push(f64::from(seconds - left - 1) + time);
            }
        }
        game.word("quantum", "cooldown");
        game.facts.set("quantum_eta", None);
        assert_eq!(game.run(5.0), []);
        calls
    }

    #[test]
    fn only_long_jumps_are_announced() {
        let text = include_str!("../alerts/quantum-travel/alert.ini");
        let mut game = Game::new(vec![from_text("quantum-travel", text)]);
        assert!(!game.alerts[0].on); // only for those who want it
        game.alerts[0].on = true;
        for seconds in [5, 14, 20, 29, 60, 25, 32, 300, 10] {
            let calls = arrivals(&mut game, seconds);
            if seconds < 30 {
                assert_eq!(calls, [], "{seconds} seconds");
            } else {
                let left = f64::from(seconds) - calls[0];
                assert!(calls.len() == 1 && (13.0..=15.0).contains(&left), "{seconds}: {calls:?}");
            }
        }
    }

    /// The next jump of the same journey, after a remark.
    fn jump_away(game: &mut Game) {
        game.word("quantum", "traveling");
        game.number("speed", 100_000_000.0);
        assert_eq!(game.run(60.0), said(&[(1.25, "moving_again")]));
        game.word("quantum", "idle");
        game.number("speed", 0.0);
    }

    #[test]
    fn each_favorite_contract_is_mocked_once() {
        let text = include_str!("../alerts/favorite-contracts/alert.ini");
        let mut game = Game::new(vec![from_text("favorite-contracts", text)]);
        let accepted = [Moment::Notice("Contract Accepted: Boxes".into())];
        assert_eq!(game.tick(&accepted), None); // unknown
        for (place, expected) in
            [("no", None), ("first", Some("favorite_firstBoxes")), ("second", Some("favorite_secondBoxes"))]
        {
            game.word("contract_favorite", place);
            assert_eq!(game.run(60.0), []); // only when one is accepted
            assert_eq!(game.tick(&accepted).as_deref(), expected);
            game.run(600.0);
            assert_eq!(game.tick(&accepted), None);
        }
        game.run(14_400.0);
        assert_eq!(game.tick(&accepted).as_deref(), Some("favorite_secondBoxes"));
        let failed = [Moment::Notice("Contract Failed: Boxes".into())];
        assert_eq!(game.tick(&failed).as_deref(), Some("contract_failedBoxes"));
    }

    #[test]
    fn an_alert_can_be_off() {
        let mut game = suffocation();
        game.alerts[0].on = false;
        game.breathable(false);
        assert_eq!(game.run(5.0), []);
    }

    #[test]
    fn the_supplied_alerts_are_fine() {
        let (alerts, problems) = load(&["alerts".into()]);
        assert_eq!(problems, Vec::<String>::new());
        assert!(alerts.iter().any(|alert| alert.id == "suffocation" && alert.on));
        assert!(alerts.iter().all(|alert| !alert.about.is_empty() && alert.title != alert.id));
    }

    #[test]
    fn arrivals_wait_for_quiet() {
        let text = include_str!("../addons/arrivals/alert.ini");
        let mut game = Game::new(vec![from_text("arrivals", text)]);
        game.line = 10.0;
        game.word("arrived", "levski");
        assert_eq!(game.run(5.0), said(&[(0.25, "levski")]));
        game.facts.set("arrived", None);
        game.word("jump_to", "pyro");
        assert_eq!(game.run(60.0), said(&[(5.25, "tunnel_pyro")]));
        game.facts.set("jump_to", None);
        game.word("arrived", "pyro_i");
        assert_eq!(game.run(60.0), said(&[(0.25, "pyro_i")]));
    }
}
