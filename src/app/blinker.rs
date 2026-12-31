//! Blinks the LED.

use crate::time::{Instant, Interval};

const INTERVAL_MS: u16 = 1000;

/// Decides when the LED is on.
pub struct Blinker {
    led: bool,
    interval: Interval,
}

impl Blinker {
    /// Start with the LED off.
    pub fn new(now: Instant) -> Self {
        Self {
            led: false,
            interval: Interval::new(now, INTERVAL_MS),
        }
    }

    pub fn turn_on(&mut self) {
        self.led = true;
    }

    /// Toggle the LED at every interval. While not `blinking`, it keeps its
    /// state.
    pub fn update(&mut self, now: Instant, blinking: bool) {
        if self.interval.poll(now) && blinking {
            self.led = !self.led;
        }
    }

    pub fn is_on(&self) -> bool {
        self.led
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Clock;

    /// Run for a number of ticks and return whether the LED is on.
    fn run(blinker: &mut Blinker, clock: &mut Clock, blinking: bool, ticks: u8) -> bool {
        for _ in 0..ticks {
            clock.advance(1);
            blinker.update(clock.now(), blinking);
        }
        blinker.is_on()
    }

    #[test]
    fn toggles_every_interval() {
        let mut clock = Clock::new();
        let mut blinker = Blinker::new(clock.now());

        assert!(!run(&mut blinker, &mut clock, true, 99));
        assert!(run(&mut blinker, &mut clock, true, 1));
        assert!(run(&mut blinker, &mut clock, true, 99));
        assert!(!run(&mut blinker, &mut clock, true, 1));
    }

    #[test]
    fn keeps_its_state_while_not_blinking() {
        let mut clock = Clock::new();
        let mut blinker = Blinker::new(clock.now());

        assert!(!run(&mut blinker, &mut clock, false, 250));
        blinker.turn_on();
        assert!(run(&mut blinker, &mut clock, false, 250));
    }
}
