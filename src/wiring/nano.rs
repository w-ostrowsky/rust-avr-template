//! Wiring on the Arduino Nano.
//!
//! | Signal       | Group     | Pin  | Port | Interrupt |
//! |--------------|-----------|------|------|-----------|
//! | Power button | Interrupt | D4   | PD4  | PCINT20   |
//! | Blink button | Polled    | D5   | PD5  |           |
//! | Level        | Analog    | A0   | PC0  | ADC       |
//! | Limit        | Analog    | A1   | PC1  | ADC       |
//! | LED          | Output    | D13  | PB5  |           |
//! | Dimmer       | Output    | D3   | PD3  | Timer2    |
//! | Serial RX    |           | D0   | PD0  | USART_RX  |
//! | Serial TX    |           | D1   | PD1  | USART_TX  |
//!
//! The digital inputs use the internal pull-ups and are active when low.

use super::Io;
use crate::hardware::hal::pac::{EXINT, PORTD, TC2};
use crate::hardware::hal::port::{PB5, PD3, PD4, PD5};
use crate::hardware::hal::simple_pwm::Timer2Pwm;
use crate::hardware::hal::Pins;
use crate::hardware::interrupt_inputs;
use crate::hardware::pwm::{self, PwmOutput};

pub type PowerButton = PD4;
pub type BlinkButton = PD5;
pub type Led = PB5;
pub type Dimmer = PwmOutput<Timer2Pwm, PD3>;

pub fn configure_pins(pins: Pins, pwm_timer: TC2) -> Io {
    let pwm_timer = Timer2Pwm::new(pwm_timer, pwm::PRESCALER);

    // Keep the receiver quiet while nothing is connected.
    pins.pd0.into_pull_up_input();

    Io {
        power_button: pins.pd4.into_pull_up_input(),
        blink_button: pins.pd5.into_pull_up_input(),
        led: pins.pb5.into_output(),
        dimmer: PwmOutput::new(pins.pd3.into_output(), &pwm_timer),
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
    let pins = unsafe { (*PORTD::ptr()).pind().read().bits() };

    // Bit 0: power button on PD4, active low.
    !pins >> 4 & 1
}

pub fn enable_input_interrupts(exint: &EXINT) {
    const GROUP: u8 = 1 << 2;

    exint.pcmsk2().write(|w| w.pcint().set(1 << 4));
    // Pending flags are cleared by writing 1.
    exint.pcifr().write(|w| w.pcif().set(GROUP));
    exint.pcicr().write(|w| w.pcie().set(GROUP));
}

#[avr_device::interrupt(atmega328p)]
fn PCINT2() {
    interrupt_inputs::on_change();
}
