//! Wiring on the Arduino Mega 2560.
//!
//! | Signal       | Group     | Pin  | Port | Interrupt  |
//! |--------------|-----------|------|------|------------|
//! | Power button | Interrupt | D10  | PB4  | PCINT4     |
//! | Blink button | Polled    | D11  | PB5  |            |
//! | Level        | Analog    | A0   | PF0  | ADC        |
//! | Limit        | Analog    | A1   | PF1  | ADC        |
//! | LED          | Output    | D13  | PB7  |            |
//! | Dimmer       | Output    | D6   | PH3  | Timer4     |
//! | Serial RX    |           | D0   | PE0  | USART0_RX  |
//! | Serial TX    |           | D1   | PE1  | USART0_TX  |
//!
//! The digital inputs use the internal pull-ups and are active when low.

use super::Io;
use crate::hardware::hal::pac::{EXINT, PORTB, TC4};
use crate::hardware::hal::port::{PB4, PB5, PB7, PH3};
use crate::hardware::hal::simple_pwm::Timer4Pwm;
use crate::hardware::hal::Pins;
use crate::hardware::interrupt_inputs;
use crate::hardware::pwm::{self, PwmOutput};

pub type PowerButton = PB4;
pub type BlinkButton = PB5;
pub type Led = PB7;
pub type Dimmer = PwmOutput<Timer4Pwm, PH3>;

pub fn configure_pins(pins: Pins, pwm_timer: TC4) -> Io {
    let pwm_timer = Timer4Pwm::new(pwm_timer, pwm::PRESCALER);

    // Keep the receiver quiet while nothing is connected.
    pins.pe0.into_pull_up_input();

    Io {
        power_button: pins.pb4.into_pull_up_input(),
        blink_button: pins.pb5.into_pull_up_input(),
        led: pins.pb7.into_output(),
        dimmer: PwmOutput::new(pins.ph3.into_output(), &pwm_timer),
    }
}

/// ADC channel of each analog input.
pub const ANALOG_CHANNELS: [u8; 2] = [0, 1];
/// Disables the digital input buffers of the analog inputs, to save power.
pub const DIDR0: u8 = 1 << 0 | 1 << 1;

/// States of the interrupt group; bit `n` is set if input `n` is active.
/// Called from the interrupt handler, so it reads the port directly.
pub fn active_interrupt_inputs() -> u8 {
    // Reading a port has no side effects.
    let pins = unsafe { (*PORTB::ptr()).pinb().read().bits() };

    // Bit 0: power button on PB4, active low.
    !pins >> 4 & 1
}

pub fn enable_input_interrupts(exint: &EXINT) {
    const GROUP: u8 = 1 << 0;

    exint.pcmsk0().write(|w| w.pcint().set(1 << 4));
    // Pending flags are cleared by writing 1.
    exint.pcifr().write(|w| w.pcif().set(GROUP));
    exint.pcicr().write(|w| w.pcie().set(GROUP));
}

#[avr_device::interrupt(atmega2560)]
fn PCINT0() {
    interrupt_inputs::on_change();
}
