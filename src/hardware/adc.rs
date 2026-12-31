//! Analog inputs, measured by the ADC.
//!
//! The main loop starts one scan of all inputs per tick. The ADC interrupt
//! stores each result and starts the next conversion, so nothing waits for
//! the ADC. The reference voltage is the supply voltage.

use core::cell::Cell;

use avr_device::interrupt::Mutex;

use super::hal::pac::{adc::RegisterBlock, ADC};
use crate::boards::selected::CPU_HZ;
use crate::wiring::{ANALOG_CHANNELS, ANALOG_INPUTS, DIDR0};

/// The full 10-bit resolution needs an ADC clock of 50 to 200 kHz.
const MAX_ADC_HZ: u32 = 200_000;
/// ADPS bits: the CPU clock is divided by 2^ADPS.
const ADPS: u8 = {
    let mut adps = 1;
    while CPU_HZ >> adps > MAX_ADC_HZ {
        adps += 1;
    }
    assert!(adps <= 7 && CPU_HZ >> adps >= 50_000);
    adps
};

/// The latest results.
static VALUES: Mutex<[Cell<u16>; ANALOG_INPUTS]> =
    Mutex::new([const { Cell::new(0) }; ANALOG_INPUTS]);
/// The input being measured, or `ANALOG_INPUTS` when no scan is running.
static CURRENT: Mutex<Cell<usize>> = Mutex::new(Cell::new(ANALOG_INPUTS));

/// Set up the ADC and start the first scan. The values are 0 until it is done,
/// before the first tick.
pub fn init() {
    registers().didr0().write(|w| unsafe { w.bits(DIDR0) });
    enable();
    start_scan();
}

/// Without analog inputs, the ADC stays off.
pub fn enable() {
    if ANALOG_INPUTS == 0 {
        return;
    }

    registers()
        .adcsra()
        .write(|w| unsafe { w.adps().bits(ADPS).adie().set_bit().aden().set_bit() });
}

/// Switch the ADC off, because it uses power also while the CPU sleeps. A
/// running scan is aborted.
pub fn disable() {
    avr_device::interrupt::free(|cs| {
        registers().adcsra().reset();
        CURRENT.borrow(cs).set(ANALOG_INPUTS);
    });
}

/// Measure all inputs, unless a scan is still running.
pub fn start_scan() {
    if ANALOG_INPUTS == 0 {
        return;
    }

    avr_device::interrupt::free(|cs| {
        let current = CURRENT.borrow(cs);
        if current.get() == ANALOG_INPUTS {
            current.set(0);
            start_conversion(0);
        }
    });
}

/// The latest result of one input: 0 (0 V) to 1023 (supply voltage).
pub fn value(input: usize) -> u16 {
    avr_device::interrupt::free(|cs| VALUES.borrow(cs)[input].get())
}

/// Handle a finished conversion. Call from the board's ADC interrupt.
pub fn on_complete() {
    avr_device::interrupt::free(|cs| {
        let current = CURRENT.borrow(cs);
        let input = current.get();
        // No scan is running if it was aborted just before the interrupt.
        let Some(value) = VALUES.borrow(cs).get(input) else {
            return;
        };

        value.set(registers().adc().read().bits());
        let next = input + 1;
        current.set(next);
        if next != ANALOG_INPUTS {
            start_conversion(next);
        }
    });
}

fn start_conversion(input: usize) {
    registers().admux().write(|w| {
        #[cfg(feature = "atmega")]
        w.refs().avcc();
        #[cfg(feature = "attiny")]
        w.refs().vcc();
        unsafe { w.mux().bits(ANALOG_CHANNELS[input]) }
    });
    registers().adcsra().modify(|_, w| w.adsc().set_bit());
}

/// Only this module uses the ADC, always with interrupts disabled or while
/// no scan is running.
fn registers() -> &'static RegisterBlock {
    unsafe { &*ADC::ptr() }
}
