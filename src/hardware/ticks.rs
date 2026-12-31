//! Tick counter shared between the timer interrupt and the main loop.

use core::cell::Cell;

use avr_device::interrupt::Mutex;

use super::sleep::wake_main_loop;

static PENDING: Mutex<Cell<u8>> = Mutex::new(Cell::new(0));

/// Count one tick. Call from the board's timer interrupt.
pub fn on_tick() {
    avr_device::interrupt::free(|cs| {
        let pending = PENDING.borrow(cs);
        // Saturate if the main loop falls behind.
        pending.set(pending.get().saturating_add(1));
    });
    wake_main_loop();
}

/// Return the ticks counted since the previous call.
pub fn take() -> u8 {
    avr_device::interrupt::free(|cs| PENDING.borrow(cs).replace(0))
}
