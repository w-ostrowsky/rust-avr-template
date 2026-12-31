//! EEPROM access.

use demo::storage::Memory;

use super::hal::{self, pac::EEPROM};
use super::sleep::wake_main_loop;

pub struct Eeprom(hal::Eeprom);

impl Eeprom {
    pub fn new(eeprom: EEPROM) -> Self {
        Self(hal::Eeprom::new(eeprom))
    }
}

/// Handle the EEPROM-ready interrupt. It repeats for as long as the EEPROM is
/// ready, so it must be disabled again.
pub fn on_ready() {
    registers().eecr().modify(|_, w| w.eerie().clear_bit());
    wake_main_loop();
}

/// The HAL driver owns the peripheral but offers no access to these bits.
/// They are only changed while the driver is not accessing the EEPROM.
fn registers() -> &'static hal::pac::eeprom::RegisterBlock {
    unsafe { &*EEPROM::ptr() }
}

/// Addresses beyond the capacity panic.
impl Memory for Eeprom {
    /// False during a write, which takes about 3.4 ms. The main loop is woken
    /// up when it is complete.
    fn is_ready(&self) -> bool {
        registers().eecr().read().eepe().bit_is_clear()
    }

    /// If a write is still in progress, the HAL waits for its end. This only
    /// happens after a reset during a write.
    fn read(&self, address: u16) -> u8 {
        self.0.read_byte(address)
    }

    fn write(&mut self, address: u16, value: u8) {
        if self.read(address) == value {
            return;
        }

        // The write must start within four cycles of being enabled. The HAL
        // does not protect this: an interrupt in between would silently
        // discard the write.
        avr_device::interrupt::free(|_| {
            self.0.write_byte(address, value);
            registers().eecr().modify(|_, w| w.eerie().set_bit());
        });
    }
}
