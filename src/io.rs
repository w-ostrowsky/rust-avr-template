//! Connection between the application and its inputs and outputs.
//!
//! `Io` in `wiring` implements these traits for the pins. In unit tests, a
//! simple struct takes its place.

pub trait ReadInputs<Inputs> {
    /// Read all inputs. This also clears the counted pulses, so call it only
    /// once per main loop iteration.
    fn read_inputs(&self) -> Inputs;
}

pub trait WriteOutputs<Outputs> {
    fn write_outputs(&mut self, outputs: Outputs);
}
