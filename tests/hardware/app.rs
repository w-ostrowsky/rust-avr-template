//! Application for the hardware tests. It uses all the hardware, so that
//! `firmware.c` can check it from the outside.
//!
//! It is independent of the real application in `src/app.rs`, which can be
//! changed without changing these tests.
//!
//! - The LED blinks to show that the clock runs. It starts on after a watchdog
//!   reset.
//! - The power button (pin-change interrupt) switches the device off and on.
//! - The blink button (polled) and the command `b` switch blinking off and on,
//!   which is saved.
//! - The duty cycle of the PWM output follows the analog input `level`.
//! - The command `s` shows the state and the analog inputs, and `r` the reason
//!   of the last reset.

use demo::input::{
    ActivationFilter, Debounce, DebouncedInput, Edge, PinChangeIntInput, DEBOUNCE_MS,
};
use demo::io::{ReadInputs, WriteOutputs};
use demo::reset::ResetReason;
use demo::time::{Instant, Interval};
use ufmt::{uWrite, uwrite};

const BLINK_INTERVAL_MS: u16 = 1000;

#[derive(Copy, Clone)]
pub struct Inputs {
    pub power_button: PinChangeIntInput,
    pub blink_button: bool,
    pub level: u16,
    pub limit: u16,
}

#[derive(Copy, Clone)]
pub struct Outputs {
    pub led: bool,
    pub dimmer: u8,
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub struct Settings {
    blinking: bool,
}

impl Settings {
    pub const VERSION: u8 = 1;

    pub fn to_bytes(self) -> [u8; 1] {
        [self.blinking as u8]
    }

    pub fn from_bytes(bytes: [u8; 1]) -> Self {
        Self {
            blinking: bytes[0] != 0,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self { blinking: true }
    }
}

pub struct App<Io> {
    io: Io,
    power_button: ActivationFilter,
    blink_button: DebouncedInput,
    blink: Interval,
    settings: Settings,
    level: u16,
    limit: u16,
    powered: bool,
    led: bool,
    reset_reason: ResetReason,
}

impl<Io: ReadInputs<Inputs> + WriteOutputs<Outputs>> App<Io> {
    pub fn new(now: Instant, io: Io, settings: Settings) -> Self {
        let inputs = io.read_inputs();

        Self {
            io,
            power_button: ActivationFilter::new(
                inputs.power_button.active,
                Debounce::Ms(DEBOUNCE_MS),
            ),
            blink_button: DebouncedInput::new(inputs.blink_button),
            blink: Interval::new(now, BLINK_INTERVAL_MS),
            settings,
            level: inputs.level,
            limit: inputs.limit,
            powered: true,
            led: false,
            reset_reason: ResetReason::Unknown,
        }
    }

    pub fn on_reset(&mut self, reason: ResetReason) {
        self.reset_reason = reason;
        self.led = reason == ResetReason::Watchdog;
    }

    pub fn update(&mut self, now: Instant) {
        let inputs = self.io.read_inputs();
        self.level = inputs.level;
        self.limit = inputs.limit;

        if self.power_button.update(now, inputs.power_button) > 0 {
            self.powered = !self.powered;
            self.led = false;
            self.blink = Interval::new(now, BLINK_INTERVAL_MS);
        }

        let blink_button = self.blink_button.update(now, inputs.blink_button);
        if self.powered {
            if blink_button == Some(Edge::Activated) {
                self.settings.blinking = !self.settings.blinking;
            }
            if self.blink.poll(now) && self.settings.blinking {
                self.led = !self.led;
            }
        }

        self.io.write_outputs(Outputs {
            led: self.led,
            dimmer: if self.powered {
                (self.level / 4) as u8
            } else {
                0
            },
        });
    }

    // Not every chip has a serial port.
    #[cfg_attr(not(feature = "uart"), allow(dead_code))]
    pub fn on_byte_received<W: uWrite>(&mut self, byte: u8, serial: &mut W) {
        match byte {
            b's' => {}
            b'b' => self.settings.blinking = !self.settings.blinking,
            b'r' => {
                let _ = uwrite!(serial, "reset: {}\r\n", self.reset_reason.name());
                return;
            }
            _ => return,
        }

        let _ = uwrite!(
            serial,
            "powered: {}, blinking: {}, level: {}, limit: {}\r\n",
            self.powered,
            self.settings.blinking,
            self.level,
            self.limit
        );
    }

    pub fn can_power_down(&self) -> bool {
        !self.powered && self.power_button.is_settled()
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }
}
