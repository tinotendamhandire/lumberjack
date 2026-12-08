//! MIDI byte-stream parsing and Axe-Fx II SysEx encoding/decoding.
//!
//! `no_std`, no allocation, so the same code runs on the ESP32 and in host tests.
//! Message layouts follow the Fractal Audio wiki "MIDI SysEx" page (Axe-Fx II section).

#![cfg_attr(not(test), no_std)]

pub mod axe;
pub mod midi;
