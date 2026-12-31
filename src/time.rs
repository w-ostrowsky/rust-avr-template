//! Software clock and timers, driven by a periodic hardware tick.

/// Tick rate that every board must provide.
pub const TICK_HZ: u32 = 100;
pub const TICK_MS: u32 = 1_000 / TICK_HZ;

const _: () = assert!(
    TICK_MS * TICK_HZ == 1_000,
    "a tick must be whole milliseconds"
);

/// Counts the ticks reported by the board.
#[derive(Default)]
pub struct Clock {
    now: Instant,
}

impl Clock {
    pub const fn new() -> Self {
        Self { now: Instant(0) }
    }

    /// Advance the clock by the ticks elapsed since the previous call.
    pub fn advance(&mut self, ticks: u8) {
        self.now.0 = self.now.0.wrapping_add(u32::from(ticks));
    }

    pub fn now(&self) -> Instant {
        self.now
    }
}

/// A point in time. Durations up to 2^32 ticks (497 days) can be measured,
/// also across the wrap-around of the counter.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Instant(u32);

impl Instant {
    /// Ticks elapsed from `self` to `now`.
    fn ticks_until(self, now: Instant) -> u32 {
        now.0.wrapping_sub(self.0)
    }
}

/// Added to the duration of one-shot timers. The current tick is already
/// partly over when a timer starts, so it does not count.
const STARTED_TICK: u8 = 1;

/// One-shot timer. It lasts at least the given duration, and up to two ticks
/// longer.
#[derive(Default)]
pub struct Timeout {
    /// Start time and duration in ticks; `None` when stopped.
    running: Option<(Instant, u32)>,
}

impl Timeout {
    /// Create a stopped timer.
    pub const fn new() -> Self {
        Self { running: None }
    }

    /// Start or restart the timer.
    pub fn start(&mut self, now: Instant, duration_ms: u32) {
        let ticks = duration_ms.div_ceil(TICK_MS) + u32::from(STARTED_TICK);
        self.running = Some((now, ticks));
    }

    pub fn stop(&mut self) {
        self.running = None;
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Return true once when the duration has elapsed, then stop.
    pub fn poll(&mut self, now: Instant) -> bool {
        match self.running {
            Some((start, duration)) if start.ticks_until(now) >= duration => {
                self.stop();
                true
            }
            _ => false,
        }
    }
}

/// One-shot timer for up to 255 ms. It uses only 8-bit arithmetic and 3 bytes
/// of memory, for things that exist many times, such as inputs.
///
/// Poll it regularly: it only sees the low byte of the clock, which wraps
/// around after 256 ticks.
#[derive(Default)]
pub struct ShortTimeout {
    /// Low byte of the start time, and the duration in ticks; `None` when
    /// stopped.
    running: Option<(u8, u8)>,
}

impl ShortTimeout {
    /// Create a stopped timer.
    pub const fn new() -> Self {
        Self { running: None }
    }

    /// Start or restart the timer.
    pub fn start(&mut self, now: Instant, duration_ms: u8) {
        const TICK: u8 = TICK_MS as u8;
        let ticks = duration_ms.div_ceil(TICK) + STARTED_TICK;
        self.running = Some((now.0 as u8, ticks));
    }

    pub fn stop(&mut self) {
        self.running = None;
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Return true once when the duration has elapsed, then stop.
    pub fn poll(&mut self, now: Instant) -> bool {
        match self.running {
            Some((start, duration)) if (now.0 as u8).wrapping_sub(start) >= duration => {
                self.stop();
                true
            }
            _ => false,
        }
    }
}

/// Periodic timer for periods up to 65 seconds. Late polling does not shift
/// the following periods.
///
/// Poll it regularly: it only sees the low 16 bits of the clock, which wrap
/// around after 2^16 ticks (about 11 minutes).
pub struct Interval {
    /// Low 16 bits of the start of the current period.
    last: u16,
    /// Period in ticks.
    period: u16,
}

impl Interval {
    pub const fn new(now: Instant, period_ms: u16) -> Self {
        assert!(period_ms > 0);

        Self {
            last: now.0 as u16,
            period: period_ms.div_ceil(TICK_MS as u16),
        }
    }

    /// Return true once per elapsed period.
    pub fn poll(&mut self, now: Instant) -> bool {
        if (now.0 as u16).wrapping_sub(self.last) < self.period {
            return false;
        }

        self.last = self.last.wrapping_add(self.period);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_fires_once() {
        let mut timeout = Timeout::new();
        assert!(!timeout.poll(Instant(1000)));

        timeout.start(Instant(0), 11); // Rounded up to 2 ticks, plus 1.
        assert!(!timeout.poll(Instant(2)));
        assert!(timeout.poll(Instant(3)));
        assert!(!timeout.is_running());
        assert!(!timeout.poll(Instant(4)));
    }

    #[test]
    fn short_timeout_fires_once_across_wrap_around() {
        for start in [0, 250, 255, u32::MAX - 1] {
            let after = |ticks| Instant(start.wrapping_add(ticks));
            let mut timeout = ShortTimeout::new();

            timeout.start(Instant(start), 255); // Rounded up to 26 ticks, plus 1.
            assert!(!timeout.poll(after(26)));
            assert!(timeout.poll(after(27)));
            assert!(!timeout.is_running());
            assert!(!timeout.poll(after(28)));
        }
    }

    /// A timer can be started just before the next tick. That tick must not
    /// count as a full one, or the timer fires too early.
    #[test]
    fn timeouts_last_at_least_their_duration() {
        for ms in 1..=255_u8 {
            let mut timeout = Timeout::new();
            let mut short = ShortTimeout::new();
            timeout.start(Instant(0), ms.into());
            short.start(Instant(0), ms);

            // The first tick can follow immediately, so at tick `n` only
            // `n - 1` whole ticks have certainly passed.
            let fires_at = |poll: &mut dyn FnMut(Instant) -> bool| {
                (1..).find(|&tick| poll(Instant(tick))).unwrap()
            };
            let shortest = |ticks: u32| (ticks - 1) * TICK_MS;

            let ticks = fires_at(&mut |now| timeout.poll(now));
            assert!(shortest(ticks) >= ms.into(), "Timeout of {ms} ms");
            let ticks = fires_at(&mut |now| short.poll(now));
            assert!(shortest(ticks) >= ms.into(), "ShortTimeout of {ms} ms");
        }
    }

    #[test]
    fn stopped_timeout_does_not_fire() {
        let mut timeout = Timeout::new();
        timeout.start(Instant(0), 10);
        timeout.stop();
        assert!(!timeout.poll(Instant(100)));
    }

    #[test]
    fn interval_does_not_drift() {
        let mut interval = Interval::new(Instant(0), 100);
        assert!(!interval.poll(Instant(9)));
        assert!(interval.poll(Instant(13)));
        assert!(!interval.poll(Instant(19)));
        assert!(interval.poll(Instant(20)));
    }

    #[test]
    fn longest_interval_keeps_its_period_across_wrap_around() {
        let mut interval = Interval::new(Instant(0), u16::MAX); // 6554 ticks.
        let fired: Vec<u32> = (0..100_000)
            .filter(|&tick| interval.poll(Instant(tick)))
            .collect();
        const PERIOD_IN_10MS: u32 = 6554;
        let expected: Vec<u32> = (1..=15).map(|n| n * PERIOD_IN_10MS).collect();
        assert_eq!(fired, expected);
    }

    #[test]
    fn timers_survive_wrap_around() {
        let start = Instant(u32::MAX - 4);
        let mut timeout = Timeout::new();
        timeout.start(start, 100);
        let mut interval = Interval::new(start, 100);

        assert!(!interval.poll(Instant(4)));
        assert!(interval.poll(Instant(5)));
        assert!(!timeout.poll(Instant(5)));
        assert!(timeout.poll(Instant(6)));
    }

    #[test]
    fn clock_adds_the_elapsed_ticks() {
        let mut clock = Clock::new();
        assert_eq!(clock.now(), Instant(0));

        clock.advance(0);
        assert_eq!(clock.now(), Instant(0));
        clock.advance(1);
        clock.advance(255);
        assert_eq!(clock.now(), Instant(256));
    }

    #[test]
    fn clock_wraps_around() {
        let mut clock = Clock {
            now: Instant(u32::MAX - 1),
        };
        clock.advance(1);
        assert_eq!(clock.now(), Instant(u32::MAX));
        clock.advance(3);
        assert_eq!(clock.now(), Instant(2));
    }

    #[test]
    fn timeouts_of_zero_end_at_the_next_tick() {
        let mut timeout = Timeout::new();
        timeout.start(Instant(5), 0);
        assert!(!timeout.poll(Instant(5)));
        assert!(timeout.poll(Instant(6)));

        let mut short = ShortTimeout::new();
        short.start(Instant(5), 0);
        assert!(!short.poll(Instant(5)));
        assert!(short.poll(Instant(6)));
    }

    #[test]
    fn longest_timeout_lasts_49_days() {
        const TICKS: u32 = 429_496_731; // u32::MAX ms, rounded up, plus 1.

        let mut timeout = Timeout::new();
        timeout.start(Instant(0), u32::MAX);
        assert!(!timeout.poll(Instant(TICKS - 1)));
        assert!(timeout.poll(Instant(TICKS)));
    }

    #[test]
    fn late_polls_do_not_miss_a_timeout() {
        let mut timeout = Timeout::new();
        timeout.start(Instant(0), 10);
        assert!(timeout.poll(Instant(1_000_000)));

        // 255 ticks is the latest that `ShortTimeout` can recognise.
        let mut short = ShortTimeout::new();
        short.start(Instant(0), 10);
        assert!(short.poll(Instant(255)));
    }

    #[test]
    fn starting_again_restarts_the_timeout() {
        let mut timeout = Timeout::new();
        timeout.start(Instant(0), 100);
        timeout.start(Instant(8), 100);
        assert!(!timeout.poll(Instant(18)));
        assert!(timeout.poll(Instant(19)));

        let mut short = ShortTimeout::new();
        short.start(Instant(0), 100);
        short.start(Instant(8), 100);
        assert!(!short.poll(Instant(18)));
        assert!(short.poll(Instant(19)));
    }

    #[test]
    fn shortest_interval_fires_every_tick() {
        let mut interval = Interval::new(Instant(7), 1);
        assert!(!interval.poll(Instant(7)));
        assert!(interval.poll(Instant(8)));
        assert!(!interval.poll(Instant(8)));
        assert!(interval.poll(Instant(9)));
    }

    #[test]
    fn interval_catches_up_on_missed_periods() {
        let mut interval = Interval::new(Instant(0), 100);

        // Three periods have passed: true once for each of them.
        assert!(interval.poll(Instant(35)));
        assert!(interval.poll(Instant(35)));
        assert!(interval.poll(Instant(35)));
        assert!(!interval.poll(Instant(35)));
        assert!(!interval.poll(Instant(39)));
        assert!(interval.poll(Instant(40)));
    }

    #[test]
    #[should_panic]
    fn interval_of_zero_is_not_allowed() {
        Interval::new(Instant(0), 0);
    }
}
