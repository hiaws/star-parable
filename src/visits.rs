//! How the player got into the game: for the first time, again, or after it crashed.

use crate::facts::Value;

/// What the fact can be.
pub const WAYS: [&str; 3] = ["first", "again", "after_crash"];
const BREAK: f64 = 4.0 * 3600.0; // seconds after which it counts as the first time again

/// The game writes this to Game.log when it crashes, but not when it is closed.
const CRASH: &str = "public crash handler taking over";

#[derive(Default)]
pub struct Visits {
    way: Option<&'static str>, // None while the player is not in the game
    left: Option<f64>,
    crashed: bool,
}

impl Visits {
    /// Looks at a line that was added to the log. True if the game crashed.
    pub fn line(&mut self, line: &str) -> bool {
        let crashed = line.contains(CRASH);
        self.crashed |= crashed;
        crashed
    }

    /// How the player got in, or None while not in the game. `now` is in seconds.
    pub fn update(&mut self, playing: bool, now: f64) -> Option<Value> {
        if !playing {
            if self.way.take().is_some() {
                self.left = Some(now);
            }
            return None;
        }
        if self.way.is_none() {
            let recently = self.left.map_or(false, |left| now - left < BREAK);
            let [first, again, after_crash] = WAYS;
            self.way = Some(match (std::mem::take(&mut self.crashed), recently) {
                (true, _) => after_crash,
                (_, true) => again,
                _ => first,
            });
        }
        self.way.map(|way| Value::Text(way.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_how_the_player_got_in() {
        let mut visits = Visits::default();
        let mut at = |playing, now| match visits.update(playing, now) {
            Some(Value::Text(way)) => way,
            _ => "-".into(),
        };
        assert_eq!([at(false, 0.0), at(true, 60.0), at(true, 9000.0)], ["-", "first", "first"]);
        assert_eq!([at(false, 9001.0), at(true, 9002.0)], ["-", "again"]);
        assert_eq!([at(false, 10_000.0), at(false, 20_000.0), at(true, 24_401.0)], ["-", "-", "first"]);

        assert!(!visits.line("<2026-12-20T08:00:00.000Z> [Notice] <SystemQuit> CSystem::Quit invoked"));
        assert!(visits.line("Cloud Imperium Games public crash handler taking over..."));
        let mut at = |playing, now| visits.update(playing, now) == Some(Value::Text("after_crash".into()));
        // The last messages can still arrive after the crash.
        assert_eq!([at(true, 24_500.0), at(false, 24_501.0), at(true, 24_600.0)], [false, false, true]);
        assert_eq!([at(false, 24_700.0), at(true, 24_701.0)], [false, false]);
    }
}
