//! Board support: the chip and the clock of each board.
//!
//! Exactly one board is selected by a Cargo feature. A board file provides
//! everything that does not depend on the application:
//!
//! - `CPU_HZ`: the CPU frequency, set by the oscillator and fuses
//! - `BROWN_OUT_FUSE`: the address of the fuse byte with the brown-out level
//! - `start_tick_timer()`: call `ticks::on_tick()` at `TICK_HZ`. It takes the
//!   timer, not a reference, so that nothing else such as PWM can use it too
//! - an EEPROM-ready interrupt handler that calls `eeprom::on_ready()`
//! - an ADC interrupt handler that calls `adc::on_complete()`
//! - with the `uart` feature, the interrupt handlers of `uart`
//!
//! The pins are in `wiring`. See the README for how to add a board.

use demo::reset::ResetReason;

#[cfg(feature = "uart")]
use crate::app::App;
use crate::hardware::brown_out::{self, BrownOutLevel};
use crate::hardware::eeprom::Eeprom;
use crate::hardware::hal::{self, pac::CPU};
use crate::hardware::reset;
use crate::hardware::sleep::{self, Mode};
#[cfg(feature = "uart")]
use crate::hardware::uart::Uart;
use crate::hardware::watchdog::Watchdog;
use crate::hardware::{adc, interrupt_inputs, ticks};
use crate::wiring::{self, Io};

#[cfg_attr(feature = "nano", path = "nano.rs")]
#[cfg_attr(feature = "mega2560", path = "mega2560.rs")]
#[cfg_attr(feature = "trinket", path = "trinket.rs")]
pub mod selected;

pub struct Board {
    cpu: CPU,
    watchdog: Watchdog,
    reset_reason: ResetReason,
    brown_out_level: BrownOutLevel,
    pub eeprom: Eeprom,
    #[cfg(feature = "uart")]
    uart: Uart,
}

impl Board {
    /// Initialise the hardware and enable interrupts. Call once.
    ///
    /// The inputs and outputs are separate, because they belong to the
    /// application.
    pub fn init() -> (Self, Io) {
        let dp = hal::Peripherals::take().unwrap();

        // Must come before the watchdog, which cannot be stopped while its reset
        // flag is set.
        let reset_reason = reset::take_reason(dp.CPU.mcusr());

        // The PWM timer; `wiring` chooses the pins.
        #[cfg(feature = "nano")]
        let pwm_timer = dp.TC2;
        #[cfg(feature = "mega2560")]
        let pwm_timer = dp.TC4;
        #[cfg(feature = "trinket")]
        let pwm_timer = dp.TC1;
        let io = wiring::configure_pins(hal::pins!(dp), pwm_timer);
        wiring::enable_input_interrupts(&dp.EXINT);
        interrupt_inputs::init();
        #[cfg(feature = "atmega")]
        selected::start_tick_timer(dp.TC1);
        #[cfg(feature = "attiny")]
        selected::start_tick_timer(dp.TC0);

        let mut watchdog = Watchdog::new(dp.WDT);
        watchdog.start();

        // All peripherals and shared state are initialised.
        unsafe { avr_device::interrupt::enable() };
        adc::init();

        let board = Self {
            cpu: dp.CPU,
            watchdog,
            reset_reason,
            brown_out_level: brown_out::level(),
            eeprom: Eeprom::new(dp.EEPROM),
            #[cfg(feature = "uart")]
            uart: Uart::new(dp.USART0),
        };
        (board, io)
    }

    pub fn reset_reason(&self) -> ResetReason {
        self.reset_reason
    }

    /// The brown-out level set by the fuses. Without brown-out detection, the
    /// EEPROM can be corrupted at power-down.
    #[allow(dead_code)] // For use by applications.
    pub fn brown_out_level(&self) -> BrownOutLevel {
        self.brown_out_level
    }

    /// Return the ticks elapsed since the previous call. Also starts to
    /// measure the analog inputs, once per tick.
    pub fn take_ticks(&mut self) -> u8 {
        let ticks = ticks::take();
        if ticks > 0 {
            adc::start_scan();
        }
        ticks
    }

    pub fn feed_watchdog(&mut self) {
        self.watchdog.feed();
    }

    /// Pass the received bytes to the application.
    ///
    /// The next byte is handled after the last reply was sent, so that there is
    /// always room for a reply.
    #[cfg(feature = "uart")]
    pub fn handle_serial(&mut self, app: &mut App<Io>) {
        while !self.uart.is_sending() {
            let Some(byte) = self.uart.read() else {
                break;
            };
            app.on_byte_received(byte, &mut self.uart);
        }
    }

    /// Returns true until everything has been sent on the serial port.
    fn is_sending(&self) -> bool {
        #[cfg(feature = "uart")]
        return self.uart.is_sending();
        #[cfg(not(feature = "uart"))]
        false
    }

    /// Sleep until there is work: a tick, a change of an interrupt input, a
    /// received byte, or the end of sending or of an EEPROM write. Returns
    /// immediately if there was some since the previous sleep.
    ///
    /// With `may_power_down`, only a change of an interrupt input counts as
    /// work, and everything else stops as soon as the last reply was sent.
    pub fn sleep(&mut self, may_power_down: bool) {
        if may_power_down && !self.is_sending() {
            self.power_down();
        } else {
            sleep::sleep(&self.cpu, Mode::Idle);
        }
    }

    /// Stop everything, including the tick, the watchdog, the ADC and the
    /// serial port, until an interrupt input changes. Outputs keep their state.
    fn power_down(&mut self) {
        adc::disable();
        self.watchdog.stop();

        sleep::sleep(&self.cpu, Mode::PowerDown);

        self.watchdog.start();
        adc::enable();
    }
}
