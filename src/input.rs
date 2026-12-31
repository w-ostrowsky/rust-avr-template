//! Input processing: debouncing and pulse counting.

use crate::time::{Instant, ShortTimeout};

/// Default time an input must be stable before a change is accepted.
pub const DEBOUNCE_MS: u8 = 30;

/// A change of an input's state.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Edge {
    Activated,
    Deactivated,
}

/// Filters contact bounce and reports changes.
pub struct DebouncedInput {
    active: bool,
    debounce_ms: u8,
    settling: ShortTimeout,
}

impl DebouncedInput {
    /// `active` is the state at startup; it does not count as a change.
    pub const fn new(active: bool) -> Self {
        Self::with_time(active, DEBOUNCE_MS)
    }

    /// Like [`Self::new`], with a custom debounce time.
    pub const fn with_time(active: bool, debounce_ms: u8) -> Self {
        Self {
            active,
            debounce_ms,
            settling: ShortTimeout::new(),
        }
    }

    /// The debounced state.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Returns true if no change is being debounced.
    pub fn is_settled(&self) -> bool {
        !self.settling.is_running()
    }

    /// Process the current raw state and return the debounced change, if any.
    pub fn update(&mut self, now: Instant, raw: bool) -> Option<Edge> {
        if raw == self.active {
            self.settling.stop();
            return None;
        }

        if !self.settling.is_running() {
            self.settling.start(now, self.debounce_ms);
        }

        if !self.settling.poll(now) {
            return None;
        }

        self.active = raw;
        Some(if raw {
            Edge::Activated
        } else {
            Edge::Deactivated
        })
    }
}

/// One input of the pin-change interrupt group: its state and its pulse count.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct PinChangeIntInput {
    /// Current state; `true` means active.
    pub active: bool,
    /// Activations since the previous iteration, including contact bounce.
    /// Use an [`ActivationFilter`] to choose whether to debounce them.
    pub pulses: u8,
}

/// Debouncing of an input in the pin-change interrupt group.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Debounce {
    /// Report every pulse. For clean signals, such as sensor outputs.
    Off,
    /// Report a press once it was stable for this time. For mechanical
    /// contacts. Shorter pulses are ignored.
    Ms(u8),
}

/// Reports the activations of an input in the pin-change interrupt group,
/// with optional debouncing.
pub struct ActivationFilter {
    /// `None` when debouncing is off.
    debounced: Option<DebouncedInput>,
}

impl ActivationFilter {
    /// `active` is the state at startup; it does not count as an activation.
    pub const fn new(active: bool, debounce: Debounce) -> Self {
        Self {
            debounced: match debounce {
                Debounce::Off => None,
                Debounce::Ms(ms) => Some(DebouncedInput::with_time(active, ms)),
            },
        }
    }

    /// Process the input and return the number of activations since the
    /// previous call.
    pub fn update(&mut self, now: Instant, input: PinChangeIntInput) -> u8 {
        match &mut self.debounced {
            None => input.pulses,
            Some(debounced) => (debounced.update(now, input.active) == Some(Edge::Activated)) as u8,
        }
    }

    /// Returns true if no change is being debounced.
    pub fn is_settled(&self) -> bool {
        self.debounced
            .as_ref()
            .is_none_or(DebouncedInput::is_settled)
    }
}

/// Counts activations of `N` (up to 8) inputs. There is no debouncing, so
/// mechanical contacts can count several times.
pub struct PulseCounter<const N: usize> {
    active: u8,
    counts: [u8; N],
}

impl<const N: usize> PulseCounter<N> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        assert!(N <= 8);

        Self {
            active: 0,
            counts: [0; N],
        }
    }

    /// Set the states without counting. Bit `n` of `active` is input `n`.
    pub fn reset(&mut self, active: u8) {
        self.active = active;
        self.counts = [0; N];
    }

    /// Process the current states and count the inputs that became active.
    pub fn update(&mut self, active: u8) {
        let mut activated = active & !self.active;
        self.active = active;

        for count in &mut self.counts {
            *count = count.saturating_add(activated & 1);
            activated >>= 1;
        }
    }

    /// Return the count of one input and restart it from zero.
    pub fn take(&mut self, input: usize) -> u8 {
        core::mem::take(&mut self.counts[input])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::{Clock, TICK_MS};

    fn input(active: bool, pulses: u8) -> PinChangeIntInput {
        PinChangeIntInput { active, pulses }
    }

    /// Feed one raw state per tick and collect the reported changes.
    fn run(input: &mut DebouncedInput, clock: &mut Clock, raw: bool, ms: u32) -> Vec<Edge> {
        (0..ms / TICK_MS)
            .filter_map(|_| {
                let edge = input.update(clock.now(), raw);
                clock.advance(1);
                edge
            })
            .collect()
    }

    #[test]
    fn reports_each_stable_change_once() {
        let (mut input, mut clock) = (DebouncedInput::new(false), Clock::new());

        assert_eq!(run(&mut input, &mut clock, true, 200), [Edge::Activated]);
        assert!(input.is_active());
        assert_eq!(run(&mut input, &mut clock, false, 200), [Edge::Deactivated]);
        assert!(!input.is_active());
    }

    #[test]
    fn debounce_time_is_adjustable() {
        let (mut input, mut clock) = (DebouncedInput::with_time(false, 100), Clock::new());

        assert_eq!(run(&mut input, &mut clock, true, 110), []);
        assert_eq!(run(&mut input, &mut clock, true, 10), [Edge::Activated]);
    }

    #[test]
    fn filter_without_debouncing_reports_every_pulse() {
        let mut filter = ActivationFilter::new(false, Debounce::Off);
        let now = Clock::new().now();

        assert_eq!(filter.update(now, input(false, 3)), 3);
        assert_eq!(filter.update(now, input(true, 1)), 1);
        assert_eq!(filter.update(now, input(true, 0)), 0);
        assert!(filter.is_settled());
    }

    #[test]
    fn filter_with_debouncing_reports_a_bouncing_press_once() {
        let mut filter = ActivationFilter::new(false, Debounce::Ms(30));
        let mut clock = Clock::new();
        let mut activations = 0;

        for (active, pulses) in [(true, 4), (false, 2), (true, 3)] {
            activations += filter.update(clock.now(), input(active, pulses));
            assert_eq!(filter.is_settled(), !active);
            clock.advance(1);
        }
        assert_eq!(activations, 0);

        for _ in 0..10 {
            activations += filter.update(clock.now(), input(true, 0));
            clock.advance(1);
        }
        assert_eq!(activations, 1);
        assert!(filter.is_settled());
    }

    #[test]
    fn counts_pulses_per_input() {
        let mut pulses = PulseCounter::<2>::new();
        pulses.reset(0b01); // Active at startup: not a pulse.

        for active in [0b01, 0b00, 0b01, 0b11, 0b01, 0b11] {
            pulses.update(active);
        }

        assert_eq!((pulses.take(0), pulses.take(1)), (1, 2));
        assert_eq!((pulses.take(0), pulses.take(1)), (0, 0));
    }

    #[test]
    fn pulse_count_saturates() {
        let mut pulses = PulseCounter::<1>::new();
        for _ in 0..300 {
            pulses.update(1);
            pulses.update(0);
        }
        assert_eq!(pulses.take(0), 255);
    }

    #[test]
    fn ignores_bounce() {
        let (mut input, mut clock) = (DebouncedInput::new(false), Clock::new());

        for _ in 0..10 {
            assert_eq!(run(&mut input, &mut clock, true, 20), []);
            assert_eq!(run(&mut input, &mut clock, false, 10), []);
        }
    }
}
