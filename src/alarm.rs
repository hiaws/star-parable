//! Decides what to warn about, and when.

const LOW_OXYGEN: f64 = 0.9; // blood oxygen, as a share of the maximum
const SETTLE_SECONDS: f64 = 0.5; // a problem must last this long before the first warning
const CLEAR_SECONDS: f64 = 1.0; // and be gone this long before it counts as over
const REPEAT_SECONDS: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    HelmetOff,
    CheckHelmet,
    OxygenLow,
}

impl Warning {
    /// What it means. The Windows voice says this if there is no recording.
    pub fn text(self) -> &'static str {
        match self {
            Warning::HelmetOff => "Helmet off. No air.",
            Warning::CheckHelmet => "No air. Check helmet.",
            Warning::OxygenLow => "Oxygen low.",
        }
    }
}

/// `worn` is None while the helmet is unknown. `recovering` means oxygen is rising.
pub fn warning(breathable: bool, oxygen: f64, worn: Option<bool>, recovering: bool) -> Option<Warning> {
    // The helmet comes first: without one, oxygen is low within about a second,
    // and "helmet off" is the warning that says what to do.
    match (breathable, worn) {
        (false, None) => Some(Warning::CheckHelmet),
        (false, Some(false)) => Some(Warning::HelmetOff),
        // Back in good air: oxygen lags behind, but the danger is over.
        (true, None | Some(false)) => None,
        (_, Some(true)) => (oxygen < LOW_OXYGEN && !recovering).then_some(Warning::OxygenLow),
    }
}

/// Speaks after SETTLE_SECONDS, then every REPEAT_SECONDS. Times are in seconds.
#[derive(Default)]
pub struct Alarm {
    current: Option<Warning>,
    since: f64,
    seen: f64,
    last: Option<f64>,
}

impl Alarm {
    /// The warning to say now, if any.
    pub fn due(&mut self, found: Option<Warning>, now: f64, busy: bool) -> Option<Warning> {
        if found.is_none() {
            // The air reading can flicker: a short good spell does not reset the alarm.
            if now - self.seen >= CLEAR_SECONDS {
                self.current = None;
            }
            return None;
        }
        self.seen = now;
        if found != self.current {
            // A new problem does not wait for the previous one's repeat time.
            *self = Alarm { current: found, since: now, seen: now, last: None };
        }
        let too_soon = self.last.map_or(false, |last| now - last < REPEAT_SECONDS);
        if busy || too_soon || now - self.since < SETTLE_SECONDS {
            return None;
        }
        self.last = Some(now);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::Warning::*;
    use super::*;

    #[test]
    fn what_to_warn_about() {
        assert_eq!(warning(false, 1.0, Some(false), false), Some(HelmetOff));
        assert_eq!(warning(false, 0.1, Some(false), false), Some(HelmetOff));
        assert_eq!(warning(false, 1.0, None, false), Some(CheckHelmet));
        assert_eq!(warning(false, 1.0, Some(true), false), None);
        assert_eq!(warning(false, 0.8, Some(true), false), Some(OxygenLow));
        assert_eq!(warning(true, 0.8, Some(true), false), Some(OxygenLow));
        assert_eq!(warning(true, 0.8, Some(true), true), None);
        assert_eq!(warning(true, 0.1, Some(false), false), None);
        assert_eq!(warning(true, 0.1, None, false), None);
    }

    #[test]
    fn when_to_speak() {
        let mut alarm = Alarm::default();
        let off = Some(HelmetOff);
        let low = Some(OxygenLow);
        assert_eq!(alarm.due(off, 100.0, false), None);
        assert_eq!(alarm.due(off, 100.25, false), None);
        assert_eq!(alarm.due(off, 100.5, true), None);
        assert_eq!(alarm.due(off, 100.75, false), off);
        assert_eq!(alarm.due(off, 110.5, false), None);
        assert_eq!(alarm.due(None, 110.625, false), None); // a flicker
        assert_eq!(alarm.due(off, 110.75, false), off);
        assert_eq!(alarm.due(low, 111.0, false), None);
        assert_eq!(alarm.due(low, 111.5, false), low);
        assert_eq!(alarm.due(None, 112.5, false), None); // over
        assert_eq!(alarm.due(low, 112.75, false), None);
        assert_eq!(alarm.due(low, 113.25, false), low);
    }
}
