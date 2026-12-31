//! Brown-out detector (BOD).
//!
//! The BOD holds the MCU in reset while the supply voltage is too low. This
//! protects the EEPROM from corruption at power-down. It is configured by
//! fuses, which can only be changed with a programmer, not by the firmware.

use core::arch::asm;

use crate::boards::selected::BROWN_OUT_FUSE;

/// Supply voltage below which the MCU is held in reset (typical values).
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum BrownOutLevel {
    Disabled,
    V1_8,
    V2_7,
    V4_3,
    /// Reserved fuse value.
    Unknown,
}

/// Read the configured level from the fuses.
///
/// Must not be called while an EEPROM write is in progress.
pub fn level() -> BrownOutLevel {
    // BODLEVEL is in bits 2..0 on all supported chips.
    match read_fuse(BROWN_OUT_FUSE) & 0b111 {
        0b111 => BrownOutLevel::Disabled,
        0b110 => BrownOutLevel::V1_8,
        0b101 => BrownOutLevel::V2_7,
        0b100 => BrownOutLevel::V4_3,
        _ => BrownOutLevel::Unknown,
    }
}

fn read_fuse(address: u16) -> u8 {
    /// I/O address of SPMCSR, the same on all supported chips.
    const SPMCSR: u8 = 0x37;
    /// BLBSET (RFLB on ATtinys) and SPMEN: the next LPM reads a fuse.
    const READ_FUSE: u8 = 1 << 3 | 1 << 0;

    // LPM must follow within three cycles, so interrupts are disabled.
    avr_device::interrupt::free(|_| {
        let value: u8;
        unsafe {
            asm!(
                "out {spmcsr}, {command}",
                "lpm {value}, Z",
                spmcsr = const SPMCSR,
                command = in(reg) READ_FUSE,
                value = out(reg) value,
                in("Z") address,
                options(nostack, preserves_flags),
            );
        }
        value
    })
}
