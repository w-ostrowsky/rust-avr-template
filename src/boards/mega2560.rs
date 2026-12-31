//! Arduino Mega 2560 (ATmega2560, 16 MHz).

use crate::hardware::hal::pac::TC1;
#[cfg(feature = "uart")]
use crate::hardware::uart;
use crate::hardware::{adc, eeprom, ticks, timer1};

pub const CPU_HZ: u32 = 16_000_000;

/// Address of the fuse byte with BODLEVEL: the extended fuse byte.
pub const BROWN_OUT_FUSE: u16 = 0x0002;

pub fn start_tick_timer(tc1: TC1) {
    timer1::start(tc1);
}

#[avr_device::interrupt(atmega2560)]
fn TIMER1_COMPA() {
    ticks::on_tick();
}

#[avr_device::interrupt(atmega2560)]
fn EE_READY() {
    eeprom::on_ready();
}

#[avr_device::interrupt(atmega2560)]
fn ADC() {
    adc::on_complete();
}

#[cfg(feature = "uart")]
#[avr_device::interrupt(atmega2560)]
fn USART0_RX() {
    uart::on_receive();
}

#[cfg(feature = "uart")]
#[avr_device::interrupt(atmega2560)]
fn USART0_UDRE() {
    uart::on_data_register_empty();
}

#[cfg(feature = "uart")]
#[avr_device::interrupt(atmega2560)]
fn USART0_TX() {
    uart::on_transmit_complete();
}
