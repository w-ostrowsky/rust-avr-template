//! Hardware-independent part of the firmware.
//!
//! Nothing in this library may depend on a specific microcontroller, so it
//! can be unit-tested on the development machine. Chip and board specifics
//! live in the binary's `boards`, `hardware` and `wiring` modules.

#![cfg_attr(not(test), no_std)]

pub mod app;
pub mod input;
pub mod io;
pub mod queue;
pub mod reset;
pub mod storage;
pub mod time;
