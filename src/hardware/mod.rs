//! Drivers for the peripherals of the chip, shared by all boards.
//!
//! Specifics such as the CPU frequency and the pins come from `boards` and
//! `wiring`.

#[cfg(feature = "atmega")]
pub use atmega_hal as hal;
#[cfg(feature = "attiny")]
pub use attiny_hal as hal;

pub mod adc;
pub mod brown_out;
pub mod eeprom;
pub mod interrupt_inputs;
pub mod pwm;
pub mod reset;
pub mod sleep;
pub mod ticks;
#[cfg(feature = "atmega")]
pub mod timer1;
#[cfg(feature = "uart")]
pub mod uart;
pub mod watchdog;
