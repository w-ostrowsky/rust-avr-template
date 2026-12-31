//! State shared between the pin-change interrupt and the main loop.

use core::cell::RefCell;

use avr_device::interrupt::Mutex;
use demo::input::PulseCounter;

use super::sleep::wake_main_loop;
use crate::wiring::{active_interrupt_inputs, INTERRUPT_INPUTS};

static PULSES: Mutex<RefCell<PulseCounter<INTERRUPT_INPUTS>>> =
    Mutex::new(RefCell::new(PulseCounter::new()));

/// Record the input states at startup, which do not count as pulses.
pub fn init() {
    avr_device::interrupt::free(|cs| {
        PULSES
            .borrow(cs)
            .borrow_mut()
            .reset(active_interrupt_inputs());
    });
}

/// Handle a pin change. Call from the board's pin-change interrupt.
pub fn on_change() {
    avr_device::interrupt::free(|cs| {
        PULSES
            .borrow(cs)
            .borrow_mut()
            .update(active_interrupt_inputs());
    });
    wake_main_loop();
}

/// Return the pulses on one input since the previous call.
pub fn take_pulses(input: usize) -> u8 {
    avr_device::interrupt::free(|cs| PULSES.borrow(cs).borrow_mut().take(input))
}
