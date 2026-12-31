//! Settings of the application.

/// Settings kept in non-volatile memory.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub blinking: bool,
}

impl Settings {
    /// Increase when the byte layout changes. Must not be 0.
    pub const VERSION: u8 = 1;
    pub const SIZE: usize = 1;

    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        [self.blinking as u8]
    }

    pub fn from_bytes(bytes: [u8; Self::SIZE]) -> Self {
        Self {
            blinking: bytes[0] != 0,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self { blinking: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_conversion() {
        for blinking in [false, true] {
            let settings = Settings { blinking };
            assert_eq!(Settings::from_bytes(settings.to_bytes()), settings);
        }
    }
}
