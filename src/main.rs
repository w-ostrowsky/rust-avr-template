#![no_std]
#![no_main]
#![feature(abi_avr_interrupt)]
#![feature(asm_experimental_arch)]

use core::panic::PanicInfo;

use app::{App, Settings};
use boards::Board;
#[cfg(not(feature = "hardware-test"))]
use demo::app;
use demo::storage::{Saver, Store};
use demo::time::Clock;

mod boards;
mod hardware;

#[cfg(not(feature = "hardware-test"))]
mod wiring;

// The hardware tests replace the application and its wiring by their own.
#[cfg(feature = "hardware-test")]
#[path = "../tests/hardware/app.rs"]
mod app;
#[cfg(feature = "hardware-test")]
#[path = "../tests/hardware/wiring/mod.rs"]
mod wiring;

/// Wait with interrupts disabled until the watchdog resets the MCU.
#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    avr_device::interrupt::disable();

    loop {}
}

#[avr_device::entry]
fn main() -> ! {
    let (mut board, io) = Board::init();
    let mut clock = Clock::new();

    let (store, saved) = Store::<{ Settings::VERSION }, _>::open(&board.eeprom);
    let settings = saved.map_or_else(Settings::default, Settings::from_bytes);
    let mut saver = Saver::new(store, settings.to_bytes());

    let mut app = App::new(clock.now(), io, settings);
    app.on_reset(board.reset_reason());

    loop {
        clock.advance(board.take_ticks());
        app.update(clock.now());
        #[cfg(feature = "uart")]
        board.handle_serial(&mut app);
        saver.update(&mut board.eeprom, app.settings().to_bytes());

        // Feed only after the normal application work completed.
        board.feed_watchdog();

        // The only place that waits. Interrupts wake the CPU up.
        board.sleep(app.can_power_down() && !saver.is_saving());
    }
}
