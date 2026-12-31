//! Reset flags.

use demo::reset::ResetReason;

use super::hal::pac::cpu::MCUSR;

/// Read the reason of the last reset and clear the flags, so that they do not
/// show up again after the next reset.
pub fn take_reason(mcusr: &MCUSR) -> ResetReason {
    let flags = mcusr.read().bits();
    mcusr.write(|w| unsafe { w.bits(0) });
    ResetReason::from_flags(flags)
}
