//! Outputs with a variable duty cycle (PWM).
//!
//! A timer switches the pin, so neither the CPU nor an interrupt is involved.
//! The timer cannot be the one of the tick: that one is already taken, so the
//! code would not compile.

use super::hal::port::{mode, Pin, PinOps};
use super::hal::simple_pwm::{IntoPwmPin, Prescaler, PwmPinOps};

/// Gives 977 Hz with a CPU clock of 16 MHz, and 488 Hz with 8 MHz: too fast to
/// see, and slow enough for simple transistor circuits.
pub const PRESCALER: Prescaler = Prescaler::Prescale64;

/// An output driven by `Timer`, one of the timers in `hal::simple_pwm`. It
/// starts with duty cycle 0.
pub struct PwmOutput<Timer, PIN> {
    pin: Pin<mode::PwmOutput<Timer>, PIN>,
}

impl<Timer, PIN: PinOps + PwmPinOps<Timer>> PwmOutput<Timer, PIN> {
    /// `pin` must be low.
    pub fn new(pin: Pin<mode::Output, PIN>, timer: &Timer) -> Self {
        Self {
            pin: pin.into_pwm(timer),
        }
    }

    /// Set the duty cycle from 0 (always low) to 255 (always high).
    ///
    /// Set it to 0 before power-down. The timer stops then, and the pin would
    /// stay high or low by chance.
    pub fn set(&mut self, duty: u8) {
        if duty == 0 {
            // The timer would still give a short pulse in every period. When
            // disconnected from it, the pin is low.
            self.pin.disable();
        } else {
            self.pin.set_duty(duty);
            self.pin.enable();
        }
    }
}
