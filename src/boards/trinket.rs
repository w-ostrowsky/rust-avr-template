//! Adafruit Trinket (ATtiny85, 8 MHz).

use demo::time::TICK_HZ;

use crate::hardware::hal::pac::TC0;
use crate::hardware::{adc, eeprom, ticks};

pub const CPU_HZ: u32 = 8_000_000;

/// Address of the fuse byte with BODLEVEL: the high fuse byte.
pub const BROWN_OUT_FUSE: u16 = 0x0003;

/// The ATtiny85 has no 16-bit timer, so the 8-bit Timer0 is used.
/// Rounding makes the tick 0.16 % fast, well within the oscillator tolerance.
pub fn start_tick_timer(tc0: TC0) {
    const PRESCALER: u32 = 1024;
    const COUNTS: u32 = CPU_HZ / PRESCALER / TICK_HZ;
    const _: () = assert!(COUNTS >= 1 && COUNTS <= 1 << 8);

    // CTC mode: count from 0 to OCR0A.
    tc0.tccr0a().write(|w| w.wgm0().ctc());
    tc0.ocr0a().write(|w| w.set((COUNTS - 1) as u8));
    tc0.timsk().write(|w| w.ocie0a().set_bit());
    tc0.tccr0b().write(|w| w.cs0().prescale_1024());
}

#[avr_device::interrupt(attiny85)]
fn TIMER0_COMPA() {
    ticks::on_tick();
}

#[avr_device::interrupt(attiny85)]
fn EE_RDY() {
    eeprom::on_ready();
}

#[avr_device::interrupt(attiny85)]
fn ADC() {
    adc::on_complete();
}
