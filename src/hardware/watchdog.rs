//! Watchdog: resets the MCU unless it is fed in time.
//!
//! The HAL has a driver too, but it does not guarantee the timing of
//! [`Watchdog::write`]: the compiler can move other code into the sequence.

use core::arch::asm;

use super::hal::pac::WDT;

/// Allows a change of the other bits (WDCE).
const CHANGE_ENABLE: u8 = 1 << 4;
/// Resets the MCU on a timeout (WDE).
const ENABLE: u8 = 1 << 3;
/// WDP bits for a timeout of 1 s.
const ONE_SECOND: u8 = 0b110;

pub struct Watchdog(WDT);

impl Watchdog {
    /// Create a stopped watchdog. The watchdog reset flag must be cleared
    /// before, because it keeps the watchdog enabled.
    pub fn new(wdt: WDT) -> Self {
        let mut watchdog = Self(wdt);
        watchdog.stop();
        watchdog
    }

    /// Start with a timeout of 1 s.
    pub fn start(&mut self) {
        self.write(ENABLE | ONE_SECOND);
    }

    pub fn stop(&mut self) {
        self.write(0);
    }

    pub fn feed(&mut self) {
        avr_device::asm::wdr();
    }

    fn write(&mut self, value: u8) {
        #[cfg(feature = "atmega")]
        let register = self.0.wdtcsr().as_ptr();
        #[cfg(feature = "attiny")]
        let register = self.0.wdtcr().as_ptr();

        avr_device::interrupt::free(|_| {
            self.feed();
            // The second write must follow within four cycles. A single asm
            // block keeps the compiler from moving code in between.
            unsafe {
                asm!(
                    "st Z, {unlock}",
                    "st Z, {value}",
                    unlock = in(reg) CHANGE_ENABLE | ENABLE,
                    value = in(reg) value,
                    in("Z") register,
                    options(nostack, preserves_flags),
                );
            }
        });
    }
}
