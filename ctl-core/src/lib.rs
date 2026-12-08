//! Punk Axe controller core.
//!
//! A pure state machine: no hardware, no clock reads, no allocation. The ESP32-S3 firmware and the Mac
//! simulator both feed it inputs (`tick`, `switch`, `encoder`, `exp`, `midi_in`) with the current time,
//! send the MIDI it emits, and draw its LCD (`render`) and LEDs (`leds`).
//! Everything device-specific is behind [`profile::Profile`]; the Axe-Fx II is the first profile.

#![cfg_attr(not(test), no_std)]

#[macro_use]
pub mod text;
pub mod cmd;
pub mod controller;
pub mod device;
pub mod fb;
pub mod font;
pub mod hw;
pub mod leds;
pub mod profile;
pub mod queue;
pub mod render;
pub mod settings;

pub use controller::{Controller, Sink};
