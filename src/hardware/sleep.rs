//! CPU sleep.
//!
//! The main loop sleeps in one place, at its end. An interrupt handler that
//! leaves work for the main loop calls [`wake_main_loop`].

use core::arch::asm;
use core::cell::Cell;

use avr_device::interrupt::Mutex;

use super::hal::pac::CPU;

/// Sleep modes, with their SM bits. The values are the same on all supported
/// chips.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Mode {
    /// The CPU stops, timers keep running.
    Idle = 0b00,
    /// Everything stops; only pin changes and the watchdog can wake the CPU.
    PowerDown = 0b10,
}

/// True if there is work for the main loop.
static WORK: Mutex<Cell<bool>> = Mutex::new(Cell::new(false));

/// End the current or the next sleep. Call from interrupt handlers.
pub fn wake_main_loop() {
    avr_device::interrupt::free(|cs| WORK.borrow(cs).set(true));
}

/// Sleep until an interrupt handler calls [`wake_main_loop`]. Returns
/// immediately if that happened since the previous sleep.
///
/// With the `no-sleep` feature, this waits without sleeping.
pub fn sleep(cpu: &CPU, mode: Mode) {
    set_mode(cpu, mode);

    loop {
        // An interrupt after the check must end the sleep instead of being
        // missed, so interrupts stay disabled until SLEEP.
        avr_device::interrupt::disable();
        if avr_device::interrupt::free(|cs| WORK.borrow(cs).replace(false)) {
            break;
        }

        // The instruction after SEI always executes before a pending
        // interrupt, so none can slip in between SEI and SLEEP. A single asm
        // block keeps the compiler from moving code between them.
        #[cfg(not(feature = "no-sleep"))]
        unsafe {
            asm!("sei", "sleep", options(nostack))
        };
        #[cfg(feature = "no-sleep")]
        unsafe {
            asm!("sei", "nop", options(nostack))
        };
    }

    unsafe { avr_device::interrupt::enable() };
}

/// Select the sleep mode and allow the CPU to sleep.
fn set_mode(cpu: &CPU, mode: Mode) {
    // ATtinys keep these bits in MCUCR.
    #[cfg(feature = "atmega")]
    cpu.smcr()
        .modify(|_, w| w.sm().set(mode as u8).se().set_bit());
    #[cfg(feature = "attiny")]
    cpu.mcucr()
        .modify(|_, w| w.sm().set(mode as u8).se().set_bit());
}
