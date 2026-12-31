//! Tick source for chips with a 16-bit Timer1 (most ATmegas).

use demo::time::TICK_HZ;

use super::hal::pac::TC1;
use crate::boards::selected::CPU_HZ;

const PRESCALER: u32 = 64;
const COUNTS: u32 = CPU_HZ / PRESCALER / TICK_HZ;
const _: () = assert!(COUNTS >= 1 && COUNTS <= 1 << 16);

/// Raise `TIMER1_COMPA` at `TICK_HZ`. Takes the timer, so nothing else can use it.
pub fn start(tc1: TC1) {
    // CTC mode: count from 0 to OCR1A.
    tc1.tccr1a().write(|w| w.wgm1().set(0b00));
    tc1.ocr1a().write(|w| w.set((COUNTS - 1) as u16));
    tc1.timsk1().write(|w| w.ocie1a().set_bit());
    tc1.tccr1b()
        .write(|w| w.wgm1().set(0b01).cs1().prescale_64());
}
