//! Why the MCU was reset.

/// The cause of the last reset.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ResetReason {
    /// The supply voltage was switched on.
    PowerOn,
    /// The reset pin, for example the reset button or a programmer.
    External,
    /// The supply voltage dropped too low while running.
    BrownOut,
    /// The firmware hung or panicked.
    Watchdog,
    /// No flag was set. Some bootloaders clear the flags first.
    Unknown,
}

impl ResetReason {
    /// Evaluate the flags of the MCUSR register, which are the same on all
    /// supported chips. Several of them can be set.
    pub const fn from_flags(flags: u8) -> Self {
        const POWER_ON: u8 = 1 << 0;
        const EXTERNAL: u8 = 1 << 1;
        const BROWN_OUT: u8 = 1 << 2;
        const WATCHDOG: u8 = 1 << 3;

        // At power-on, the other flags mean nothing. Otherwise report faults
        // first.
        if flags & POWER_ON != 0 {
            Self::PowerOn
        } else if flags & WATCHDOG != 0 {
            Self::Watchdog
        } else if flags & BROWN_OUT != 0 {
            Self::BrownOut
        } else if flags & EXTERNAL != 0 {
            Self::External
        } else {
            Self::Unknown
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::PowerOn => "power-on",
            Self::External => "external",
            Self::BrownOut => "brown-out",
            Self::Watchdog => "watchdog",
            Self::Unknown => "unknown",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_flag_has_its_reason() {
        assert_eq!(ResetReason::from_flags(0b0001), ResetReason::PowerOn);
        assert_eq!(ResetReason::from_flags(0b0010), ResetReason::External);
        assert_eq!(ResetReason::from_flags(0b0100), ResetReason::BrownOut);
        assert_eq!(ResetReason::from_flags(0b1000), ResetReason::Watchdog);
    }

    #[test]
    fn no_known_flag_is_unknown() {
        assert_eq!(ResetReason::from_flags(0), ResetReason::Unknown);
        // For example the JTAG flag of the ATmega2560.
        assert_eq!(ResetReason::from_flags(0b1111_0000), ResetReason::Unknown);
    }

    /// The voltage rises slowly at power-on, which also sets the brown-out
    /// flag. The other flags mean nothing then.
    #[test]
    fn power_on_comes_first() {
        for others in 0..=0xFF {
            let reason = ResetReason::from_flags(others | 0b0001);
            assert_eq!(reason, ResetReason::PowerOn);
        }
    }

    #[test]
    fn faults_come_before_the_reset_pin() {
        assert_eq!(ResetReason::from_flags(0b1110), ResetReason::Watchdog);
        assert_eq!(ResetReason::from_flags(0b1010), ResetReason::Watchdog);
        assert_eq!(ResetReason::from_flags(0b0110), ResetReason::BrownOut);
    }

    #[test]
    fn names_differ() {
        use ResetReason::*;
        let names = [PowerOn, External, BrownOut, Watchdog, Unknown].map(ResetReason::name);
        assert_eq!(
            names,
            ["power-on", "external", "brown-out", "watchdog", "unknown"]
        );
    }
}
