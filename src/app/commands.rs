//! Commands on the serial port, on boards that have one.
//!
//! A command is one byte. The replies must fit the send queue of 64 bytes.

use ufmt::{uWrite, uwrite};

use super::{AnalogGroup, Settings};
use crate::reset::ResetReason;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// `s`: show the state and the analog inputs.
    ShowState,
    /// `b`: switch blinking on or off, like the blink button.
    SwitchBlinking,
    /// `r`: show the reason of the last reset.
    ShowResetReason,
}

impl Command {
    pub fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            b's' => Some(Self::ShowState),
            b'b' => Some(Self::SwitchBlinking),
            b'r' => Some(Self::ShowResetReason),
            _ => None,
        }
    }
}

// A lost reply is not worth handling, so the replies ignore errors.

pub fn reply_state<W: uWrite>(
    serial: &mut W,
    powered: bool,
    settings: Settings,
    analog: AnalogGroup,
) {
    let _ = uwrite!(
        serial,
        "powered: {}, blinking: {}, level: {}, limit: {}\r\n",
        powered,
        settings.blinking,
        analog.level,
        analog.limit
    );
}

pub fn reply_reset_reason<W: uWrite>(serial: &mut W, reason: ResetReason) {
    let _ = uwrite!(serial, "reset: {}\r\n", reason.name());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_bytes_are_commands() {
        for byte in 0..=u8::MAX {
            let expected = match byte {
                b's' => Some(Command::ShowState),
                b'b' => Some(Command::SwitchBlinking),
                b'r' => Some(Command::ShowResetReason),
                _ => None,
            };
            assert_eq!(Command::from_byte(byte), expected);
        }
    }
}
