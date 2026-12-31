//! Wiring on the Adafruit Trinket.
//!
//! | Signal       | Group     | Pin  | Port | Interrupt |
//! |--------------|-----------|------|------|-----------|
//! | Power button | Interrupt | D0   | PB0  | PCINT0    |
//! | Blink button | Polled    | D3   | PB3  |           |
//! | Level        | Analog    | D2   | PB2  | ADC       |
//! | LED          | Output    | D1   | PB1  |           |
//! | Dimmer       | Output    | D4   | PB4  | Timer1    |
//!
//! The digital inputs use the internal pull-ups and are active when low.
//! D3 and D4 are also the USB lines, so the blink button and the dimmer only work
//! while USB is not connected. D3 has a pull-up resistor for USB, which does not
//! disturb a button.

use super::Io;
use crate::hardware::hal::pac::{EXINT, PORTB, TC1};
use crate::hardware::hal::port::{PB0, PB1, PB3, PB4};
use crate::hardware::hal::simple_pwm::Timer1Pwm;
use crate::hardware::hal::Pins;
use crate::hardware::interrupt_inputs;
use crate::hardware::pwm::{self, PwmOutput};

pub type PowerButton = PB0;
pub type BlinkButton = PB3;
pub type Led = PB1;
pub type Dimmer = PwmOutput<Timer1Pwm, PB4>;

pub fn configure_pins(pins: Pins, pwm_timer: TC1) -> Io {
    let pwm_timer = Timer1Pwm::new(pwm_timer, pwm::PRESCALER);

    Io {
        power_button: pins.pb0.into_pull_up_input(),
        blink_button: pins.pb3.into_pull_up_input(),
        led: pins.pb1.into_output(),
        dimmer: PwmOutput::new(pins.pb4.into_output(), &pwm_timer),
    }
}

/// ADC channel of each analog input.
pub const ANALOG_CHANNELS: [u8; 1] = [1];
/// Disables the digital input buffers of the analog inputs, to save power.
pub const DIDR0: u8 = 1 << 2;

/// States of the interrupt group; bit `n` is set if input `n` is active.
/// Called from the interrupt handler, so it reads the port directly.
pub fn active_interrupt_inputs() -> u8 {
    // Reading a port has no side effects.
    let pins = unsafe { (*PORTB::ptr()).pinb().read().bits() };

    // Bit 0: power button on PB0, active low.
    !pins & 1
}

pub fn enable_input_interrupts(exint: &EXINT) {
    exint.pcmsk().write(|w| w.pcint0().set_bit());
    // Pending flags are cleared by writing 1.
    exint.gifr().write(|w| w.pcif().set_bit());
    exint.gimsk().write(|w| w.pcie().set_bit());
}

#[avr_device::interrupt(attiny85)]
fn PCINT0() {
    interrupt_inputs::on_change();
}
