//! Example application; replace it with your own.
//!
//! The LED blinks. The blink button switches blinking on or off, and the
//! choice is kept in the settings. The power button switches the device on or
//! off. The brightness of the dimmer follows the analog input `level`. See `commands` for the commands on the serial port.
//!
//! [`App`] turns the inputs into events and passes them to the parts that do
//! the work:
//!
//! - `state`: what the device does in each state
//! - `blinker`: when the LED is on
//! - `commands`: the serial port
//! - `settings`: what is kept without power

mod blinker;
mod commands;
mod settings;
mod state;

use ufmt::uWrite;

use crate::input::{
    ActivationFilter, Debounce, DebouncedInput, Edge, PinChangeIntInput, DEBOUNCE_MS,
};
use crate::io::{ReadInputs, WriteOutputs};
use crate::reset::ResetReason;
use crate::time::Instant;

use commands::Command;
use state::State;

pub use settings::Settings;

const POWER_BUTTON_DEBOUNCE: Debounce = Debounce::Ms(DEBOUNCE_MS);

/// All inputs, in three groups.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    pub polled: PolledGroup,
    pub interrupt: PinInterruptGroup,
    pub analog: AnalogGroup,
}

/// Inputs that are read once per main loop iteration; `true` means active.
///
/// Suitable for buttons and contacts used while the device is on. They can
/// use any pin.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct PolledGroup {
    pub blink_button: bool,
}

/// Inputs with a pin-change interrupt.
///
/// Suitable for waking the device when it is off and for short pulses.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct PinInterruptGroup {
    pub power_button: PinChangeIntInput,
}

/// Analog inputs, measured once per tick: 0 (0 V) to 1023 (supply voltage).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct AnalogGroup {
    pub level: u16,
    pub limit: u16,
}

/// Logical output states; `true` means on.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Outputs {
    pub led: bool,
    /// Brightness from 0 (off) to 255 (fully on).
    pub dimmer: u8,
}

/// `Io` gives access to the inputs and outputs: the pins, or a stand-in in the
/// unit tests.
pub struct App<Io> {
    io: Io,
    power_button: ActivationFilter,
    blink_button: DebouncedInput,
    analog: AnalogGroup,
    state: State,
    settings: Settings,
    reset_reason: ResetReason,
}

impl<Io: ReadInputs<Inputs> + WriteOutputs<Outputs>> App<Io> {
    /// Inputs that are active at startup do not count as changes.
    pub fn new(now: Instant, io: Io, settings: Settings) -> Self {
        let inputs = io.read_inputs();

        Self {
            io,
            power_button: ActivationFilter::new(
                inputs.interrupt.power_button.active,
                POWER_BUTTON_DEBOUNCE,
            ),
            blink_button: DebouncedInput::new(inputs.polled.blink_button),
            analog: inputs.analog,
            state: State::on(now),
            settings,
            reset_reason: ResetReason::Unknown,
        }
    }

    /// Handle the reason of the last reset. Called once, before the first
    /// [`Self::update`].
    pub fn on_reset(&mut self, reason: ResetReason) {
        self.reset_reason = reason;

        match reason {
            ResetReason::Watchdog => self.state.on_watchdog_reset(),
            // The supply is weak. A product could wait here before it switches
            // on a large load again.
            ResetReason::BrownOut => {}
            // Normal starts.
            ResetReason::PowerOn | ResetReason::External | ResetReason::Unknown => {}
        }
    }

    /// Run one iteration of the application.
    pub fn update(&mut self, now: Instant) {
        let inputs = self.io.read_inputs();
        self.handle_inputs(now, inputs);
        self.state.update(now, &self.settings);
        self.io.write_outputs(self.state.outputs(self.analog));
    }

    /// Pass the events of the inputs to the state machine.
    ///
    /// Every input must be updated in every iteration, also while the device
    /// is off, to keep the debouncing going.
    fn handle_inputs(&mut self, now: Instant, inputs: Inputs) {
        let power_presses = self.power_button.update(now, inputs.interrupt.power_button);
        if power_presses > 0 {
            self.state.on_power_pressed(now);
        }

        let blink = self.blink_button.update(now, inputs.polled.blink_button);
        if blink == Some(Edge::Activated) {
            self.state.on_blink_pressed(&mut self.settings);
        }

        self.analog = inputs.analog;
    }

    /// Handle a command from the serial port and write the reply to `serial`.
    pub fn on_byte_received<W: uWrite>(&mut self, byte: u8, serial: &mut W) {
        match Command::from_byte(byte) {
            Some(Command::ShowState) => self.reply_state(serial),
            Some(Command::SwitchBlinking) if self.state.is_on() => {
                self.state.on_blink_pressed(&mut self.settings);
                self.reply_state(serial);
            }
            Some(Command::ShowResetReason) => {
                commands::reply_reset_reason(serial, self.reset_reason);
            }
            Some(Command::SwitchBlinking) | None => {}
        }
    }

    fn reply_state<W: uWrite>(&self, serial: &mut W) {
        commands::reply_state(serial, self.state.is_on(), self.settings, self.analog);
    }

    /// Returns true when the device is off and only an interrupt input can
    /// change that. The clock may then be stopped, and with it all PWM outputs,
    /// so they must be 0.
    pub fn can_power_down(&self) -> bool {
        !self.state.is_on() && self.power_button.is_settled()
    }

    /// The current settings, to be saved when they change.
    pub fn settings(&self) -> Settings {
        self.settings
    }
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use super::*;
    use crate::time::Clock;

    const IDLE: Inputs = inputs(false, false);
    const BLINK: Inputs = inputs(false, true);
    const POWER: Inputs = inputs(true, false);

    const fn inputs(power_button: bool, blink_button: bool) -> Inputs {
        Inputs {
            polled: PolledGroup { blink_button },
            interrupt: PinInterruptGroup {
                power_button: PinChangeIntInput {
                    active: power_button,
                    pulses: 0,
                },
            },
            analog: AnalogGroup {
                level: 512,
                limit: 700,
            },
        }
    }

    /// Stands in for the board.
    struct Pins {
        inputs: Inputs,
        outputs: Outputs,
        reads: Cell<u32>,
    }

    impl ReadInputs<Inputs> for Pins {
        fn read_inputs(&self) -> Inputs {
            self.reads.set(self.reads.get() + 1);
            self.inputs
        }
    }

    impl WriteOutputs<Outputs> for Pins {
        fn write_outputs(&mut self, outputs: Outputs) {
            self.outputs = outputs;
        }
    }

    struct Bench {
        clock: Clock,
        app: App<Pins>,
    }

    impl Bench {
        fn new(inputs: Inputs) -> Self {
            Self::with_clock(Clock::new(), inputs)
        }

        fn with_clock(clock: Clock, inputs: Inputs) -> Self {
            let pins = Pins {
                inputs,
                outputs: Outputs::default(),
                reads: Cell::new(0),
            };
            let app = App::new(clock.now(), pins, Settings::default());
            Self { clock, app }
        }

        /// Run for a number of ticks and return the last outputs.
        fn run(&mut self, inputs: Inputs, ticks: u32) -> Outputs {
            self.app.io.inputs = inputs;
            for _ in 0..ticks {
                self.clock.advance(1);
                self.app.update(self.clock.now());
            }
            self.app.io.outputs
        }
    }

    /// A bench whose clock has already counted a number of ticks.
    fn bench_after(ticks: u32) -> Bench {
        let mut clock = Clock::new();
        for _ in 0..ticks / 255 {
            clock.advance(255);
        }
        clock.advance((ticks % 255) as u8);
        Bench::with_clock(clock, IDLE)
    }

    #[test]
    fn keeps_working_when_counters_overflow() {
        const AFTER_49_DAYS: u32 = u32::MAX / 10; // 2^32 ms, as on an Arduino.
        const AFTER_497_DAYS: u32 = u32::MAX; // 2^32 ticks: our clock.

        for overflow in [AFTER_49_DAYS, AFTER_497_DAYS] {
            // Let the overflow happen at every moment of a blink period, and
            // of a button press.
            for ticks_before in 0..=120 {
                let mut bench = bench_after(overflow - ticks_before);
                assert!(!bench.run(IDLE, 99).led);
                assert!(bench.run(IDLE, 1).led);
                assert!(!bench.run(IDLE, 100).led);

                let mut bench = bench_after(overflow - ticks_before % 10);
                bench.run(BLINK, 3); // Too short.
                bench.run(IDLE, 1);
                assert!(bench.app.settings().blinking);
                bench.run(BLINK, 5);
                assert!(!bench.app.settings().blinking);

                let mut bench = bench_after(overflow - ticks_before % 10);
                bench.run(POWER, 5);
                assert!(bench.app.can_power_down());
            }
        }
    }

    /// Reading clears the counted pulses, so a second read would lose some.
    #[test]
    fn reads_the_inputs_once_per_call() {
        let mut bench = Bench::new(IDLE);
        assert_eq!(bench.app.io.reads.get(), 1);

        bench.run(IDLE, 1);
        assert_eq!(bench.app.io.reads.get(), 2);
    }

    #[test]
    fn led_toggles_every_interval() {
        let mut bench = Bench::new(IDLE);

        assert!(!bench.run(IDLE, 99).led);
        assert!(bench.run(IDLE, 1).led);
        assert!(!bench.run(IDLE, 100).led);
    }

    #[test]
    fn blink_button_toggles_blinking() {
        let mut bench = Bench::new(IDLE);

        bench.run(BLINK, 10);
        assert!(!bench.app.settings().blinking);
        assert!(!bench.run(IDLE, 200).led);

        bench.run(BLINK, 10);
        assert!(bench.app.settings().blinking);
    }

    #[test]
    fn input_active_at_startup_is_not_a_change() {
        let mut bench = Bench::new(BLINK);

        bench.run(BLINK, 50);
        assert!(bench.app.settings().blinking);
    }

    #[test]
    fn led_starts_on_only_after_a_watchdog_reset() {
        use ResetReason::*;

        for reason in [PowerOn, External, BrownOut, Watchdog, Unknown] {
            let mut bench = Bench::new(IDLE);
            bench.app.on_reset(reason);
            assert_eq!(bench.run(IDLE, 1).led, reason == Watchdog, "{reason:?}");
        }
    }

    #[test]
    fn serial_command_shows_the_reset_reason() {
        let mut bench = Bench::new(IDLE);
        bench.app.on_reset(ResetReason::BrownOut);
        assert_eq!(send(&mut bench.app, b'r'), "reset: brown-out\r\n");
    }

    #[test]
    fn power_button_switches_off_and_on() {
        let mut bench = Bench::new(IDLE);
        assert!(bench.run(IDLE, 100).led);

        assert!(!bench.run(POWER, 10).led);
        assert!(bench.app.can_power_down());
        bench.run(IDLE, 10);
        assert!(!bench.run(IDLE, 200).led);

        bench.run(POWER, 10);
        assert!(!bench.app.can_power_down());
        assert!(bench.run(IDLE, 100).led);
    }

    #[test]
    fn stays_awake_while_debouncing_the_power_button() {
        let mut bench = Bench::new(IDLE);
        bench.run(POWER, 10);
        bench.run(IDLE, 10);
        assert!(bench.app.can_power_down());

        bench.run(POWER, 1);
        assert!(!bench.app.can_power_down());
        // Only a glitch: go back to sleep.
        bench.run(IDLE, 1);
        assert!(bench.app.can_power_down());
    }

    #[test]
    fn blink_button_is_ignored_while_off() {
        let mut bench = Bench::new(IDLE);
        bench.run(POWER, 10);
        bench.run(BLINK, 10);
        assert!(bench.app.settings().blinking);
    }

    fn send(app: &mut App<Pins>, byte: u8) -> String {
        struct Serial(String);
        impl uWrite for Serial {
            type Error = core::convert::Infallible;
            fn write_str(&mut self, text: &str) -> Result<(), Self::Error> {
                self.0.push_str(text);
                Ok(())
            }
        }

        let mut serial = Serial(String::new());
        app.on_byte_received(byte, &mut serial);
        serial.0
    }

    #[test]
    fn serial_commands_show_the_state_and_switch_blinking() {
        let mut bench = Bench::new(IDLE);

        assert_eq!(
            send(&mut bench.app, b's'),
            "powered: true, blinking: true, level: 512, limit: 700\r\n"
        );
        assert_eq!(
            send(&mut bench.app, b'b'),
            "powered: true, blinking: false, level: 512, limit: 700\r\n"
        );
        assert!(!bench.app.settings().blinking);
        assert_eq!(send(&mut bench.app, b'x'), "");
    }

    #[test]
    fn longest_reply_fits_the_send_queue() {
        let mut inputs = IDLE;
        inputs.analog = AnalogGroup {
            level: 1023,
            limit: 1023,
        };
        let mut bench = Bench::new(inputs);
        bench.app.state = State::Off;
        bench.app.settings.blinking = false;

        assert!(send(&mut bench.app, b's').len() <= 64);
    }
}
