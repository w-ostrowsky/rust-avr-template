//! State machine of the device.
//!
//! Each state holds the parts that work only in that state. Every event has
//! its own method, which decides what the event means in the current state.

use super::blinker::Blinker;
use super::{AnalogGroup, Outputs, Settings};
use crate::time::Instant;

pub enum State {
    /// All outputs are off. Only the power button does something.
    Off,
    On {
        blinker: Blinker,
    },
}

impl State {
    /// The device is on, and starts from the beginning.
    pub fn on(now: Instant) -> Self {
        Self::On {
            blinker: Blinker::new(now),
        }
    }

    pub fn is_on(&self) -> bool {
        matches!(self, Self::On { .. })
    }

    /// The firmware hung before: show it by starting with the LED on.
    pub fn on_watchdog_reset(&mut self) {
        match self {
            Self::On { blinker } => blinker.turn_on(),
            Self::Off => {}
        }
    }

    pub fn on_power_pressed(&mut self, now: Instant) {
        *self = match self {
            Self::Off => Self::on(now),
            Self::On { .. } => Self::Off,
        };
    }

    pub fn on_blink_pressed(&mut self, settings: &mut Settings) {
        match self {
            Self::On { .. } => settings.blinking = !settings.blinking,
            Self::Off => {}
        }
    }

    /// Do the work of the current state. Call in every main loop iteration.
    pub fn update(&mut self, now: Instant, settings: &Settings) {
        match self {
            Self::On { blinker } => blinker.update(now, settings.blinking),
            Self::Off => {}
        }
    }

    pub fn outputs(&self, analog: AnalogGroup) -> Outputs {
        match self {
            Self::Off => Outputs::default(),
            Self::On { blinker } => Outputs {
                led: blinker.is_on(),
                // From 10 to 8 bits.
                dimmer: (analog.level / 4) as u8,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Clock;

    const DARK: AnalogGroup = AnalogGroup { level: 0, limit: 0 };

    #[test]
    fn power_button_switches_between_off_and_on() {
        let now = Clock::new().now();
        let mut state = State::on(now);
        assert!(state.is_on());

        state.on_power_pressed(now);
        assert!(!state.is_on());
        state.on_power_pressed(now);
        assert!(state.is_on());
    }

    #[test]
    fn outputs_are_off_in_the_off_state() {
        let now = Clock::new().now();
        let mut state = State::on(now);
        state.on_watchdog_reset();
        assert!(state.outputs(DARK).led);

        state.on_power_pressed(now);
        assert_eq!(state.outputs(DARK), Outputs::default());
        state.on_watchdog_reset();
        assert_eq!(state.outputs(DARK), Outputs::default());
    }

    #[test]
    fn dimmer_follows_the_level_while_on() {
        let now = Clock::new().now();
        let mut state = State::on(now);
        let dimmer = |state: &State, level| state.outputs(AnalogGroup { level, limit: 0 }).dimmer;

        for (level, expected) in [(0, 0), (3, 0), (4, 1), (512, 128), (1023, 255)] {
            assert_eq!(dimmer(&state, level), expected, "level {level}");
        }

        state.on_power_pressed(now);
        assert_eq!(dimmer(&state, 1023), 0);
    }

    #[test]
    fn switching_on_starts_from_the_beginning() {
        let mut clock = Clock::new();
        let settings = Settings::default();
        let mut state = State::on(clock.now());

        clock.advance(60);
        state.update(clock.now(), &settings);
        state.on_power_pressed(clock.now());
        state.on_power_pressed(clock.now());

        // A full interval, although 60 ticks had already passed.
        clock.advance(99);
        state.update(clock.now(), &settings);
        assert!(!state.outputs(DARK).led);
        clock.advance(1);
        state.update(clock.now(), &settings);
        assert!(state.outputs(DARK).led);
    }

    #[test]
    fn blink_button_works_only_while_on() {
        let now = Clock::new().now();
        let mut settings = Settings { blinking: true };
        let mut state = State::on(now);

        state.on_blink_pressed(&mut settings);
        assert!(!settings.blinking);

        state.on_power_pressed(now);
        state.on_blink_pressed(&mut settings);
        assert!(!settings.blinking);
    }
}
