//! Wiring: connects the inputs and outputs of the application to pins.
//!
//! This belongs to the application in `src/app/`; change both together. The
//! digital inputs use the internal pull-ups and are active when low.
//!
//! There is one file per board, which provides:
//!
//! - `PowerButton`, `BlinkButton`, `Led`, `Dimmer` and `configure_pins()`: the
//!   pins of `Io`
//! - `ANALOG_CHANNELS` and `DIDR0`: the ADC channels of the analog inputs and
//!   the register value that disables their digital input buffers
//! - `active_interrupt_inputs()`: the states of the inputs in the interrupt group
//! - `enable_input_interrupts()` and a pin-change interrupt handler that calls
//!   `interrupt_inputs::on_change()`

use crate::app::{AnalogGroup, Inputs, Outputs, PinInterruptGroup, PolledGroup};
use demo::input::PinChangeIntInput;
use demo::io::{ReadInputs, WriteOutputs};

use crate::hardware::hal::port::mode::{Input, Output, PullUp};
use crate::hardware::hal::port::Pin;
use crate::hardware::{adc, interrupt_inputs};

pub use selected::*;

#[cfg_attr(feature = "nano", path = "nano.rs")]
#[cfg_attr(feature = "mega2560", path = "mega2560.rs")]
#[cfg_attr(feature = "trinket", path = "trinket.rs")]
mod selected;

/// Number of inputs in the interrupt group.
pub const INTERRUPT_INPUTS: usize = 1;
/// Number of analog inputs.
pub const ANALOG_INPUTS: usize = ANALOG_CHANNELS.len();

pub struct Io {
    pub power_button: Pin<Input<PullUp>, PowerButton>,
    pub blink_button: Pin<Input<PullUp>, BlinkButton>,
    pub led: Pin<Output, Led>,
    pub dimmer: Dimmer,
}

/// The value of an analog input, or 0 if the board does not have it.
fn analog(input: usize) -> u16 {
    ANALOG_CHANNELS.get(input).map_or(0, |_| adc::value(input))
}

impl ReadInputs<Inputs> for Io {
    fn read_inputs(&self) -> Inputs {
        Inputs {
            polled: PolledGroup {
                blink_button: self.blink_button.is_low(),
            },
            interrupt: PinInterruptGroup {
                power_button: PinChangeIntInput {
                    active: self.power_button.is_low(),
                    pulses: interrupt_inputs::take_pulses(0),
                },
            },
            analog: AnalogGroup {
                level: analog(0),
                limit: analog(1),
            },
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
