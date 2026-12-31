//! Wiring of the hardware tests. The pins must match `BOARDS` in `firmware.c`.
//! See `src/wiring/mod.rs` for what each file provides.

use demo::input::PinChangeIntInput;
use demo::io::{ReadInputs, WriteOutputs};

use crate::app::{Inputs, Outputs};
use crate::hardware::hal::port::mode::{Input, Output, PullUp};
use crate::hardware::hal::port::Pin;
use crate::hardware::{adc, interrupt_inputs};

pub use selected::*;

#[cfg_attr(feature = "nano", path = "nano.rs")]
#[cfg_attr(feature = "mega2560", path = "mega2560.rs")]
#[cfg_attr(feature = "trinket", path = "trinket.rs")]
#[cfg_attr(feature = "no-analog", allow(dead_code))]
mod selected;

/// Number of inputs in the interrupt group.
pub const INTERRUPT_INPUTS: usize = 1;
/// Number of analog inputs.
pub const ANALOG_INPUTS: usize = ANALOG_CHANNELS.len();

// These replace the ones of the board.
#[cfg(feature = "no-analog")]
pub const ANALOG_CHANNELS: [u8; 0] = [];
#[cfg(feature = "no-analog")]
pub const DIDR0: u8 = 0;

pub struct Io {
    pub power_button: Pin<Input<PullUp>, PowerButton>,
    pub blink_button: Pin<Input<PullUp>, BlinkButton>,
    pub led: Pin<Output, Led>,
    pub dimmer: Dimmer,
}

/// The value of an analog input, or 0 if there is no such input.
fn analog(input: usize) -> u16 {
    ANALOG_CHANNELS.get(input).map_or(0, |_| adc::value(input))
}

impl ReadInputs<Inputs> for Io {
    fn read_inputs(&self) -> Inputs {
        Inputs {
            power_button: PinChangeIntInput {
                active: self.power_button.is_low(),
                pulses: interrupt_inputs::take_pulses(0),
            },
            blink_button: self.blink_button.is_low(),
            level: analog(0),
            limit: analog(1),
        }
    }
}

impl WriteOutputs<Outputs> for Io {
    fn write_outputs(&mut self, outputs: Outputs) {
        if outputs.led {
            self.led.set_high();
        } else {
            self.led.set_low();
        }
        self.dimmer.set(outputs.dimmer);
    }
}
