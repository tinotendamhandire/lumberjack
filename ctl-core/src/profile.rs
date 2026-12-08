//! The device-profile layer: everything device-specific lives behind this trait.

use axe_proto::midi::Event;

use crate::cmd::Cmd;
use crate::device::{DevEvent, Device};
use crate::settings::Settings;

/// Bytes a profile wants sent for one command (may hold several MIDI messages).
pub struct MidiOut {
    pub buf: [u8; 96],
    pub len: usize,
}

impl Default for MidiOut {
    fn default() -> Self { MidiOut { buf: [0; 96], len: 0 } }
}

impl MidiOut {
    pub fn push(&mut self, b: &[u8]) {
        let n = b.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&b[..n]);
        self.len += n;
    }
    pub fn bytes(&self) -> &[u8] { &self.buf[..self.len] }
}

pub trait Profile {
    fn name(&self) -> &'static str;

    /// Bytes to send for `cmd`.
    fn encode(&self, cmd: Cmd, cfg: &Settings, out: &mut MidiOut);
    /// true if the device answers `cmd`; the queue then waits for `completes` (or a timeout) before sending more.
    fn waits(&self, cmd: Cmd, cfg: &Settings) -> bool;
    fn timeout_ms(&self, cmd: Cmd) -> u32;
    /// Pause after the answer to `cmd` before the next request.
    fn gap_ms(&self, _cmd: Cmd) -> u32 { crate::controller::GAP_MS }
    /// Turn one framed MIDI message from the device into an event.
    fn decode(&mut self, ev: &Event) -> Option<DevEvent>;
    /// Is `ev` the answer to `cmd`?
    fn completes(&self, cmd: Cmd, ev: &DevEvent) -> bool;

    /// Commands to read the whole current state once the device has answered Hello.
    fn link_up(&self, plan: &mut dyn FnMut(Cmd));
    /// Follow-up reads after the device answered one of our commands.
    fn after_reply(&self, cmd: Cmd, ev: &DevEvent, dev: &Device, plan: &mut dyn FnMut(Cmd));
    /// Follow-up reads after something the device pushed on its own.
    fn after_push(&self, ev: &DevEvent, dev: &Device, plan: &mut dyn FnMut(Cmd));
    /// Without any message for this long, the link is considered lost.
    fn silence_timeout_ms(&self, beat_ms: u32) -> u32 { (beat_ms * 3).max(2500) }

    fn presets(&self) -> u16;
    fn scenes(&self) -> u8;
    /// Blocks on the 7 FX switches, left to right.
    fn fx_slots(&self) -> [u16; 7];
    /// Where the edit knobs go by default.
    fn amp_block(&self) -> u16;
    /// 3-letter code for chips and toasts, e.g. "DRV".
    fn block_short(&self, id: u16) -> &'static str;
    fn block_long(&self, id: u16) -> &'static str;
    /// Known parameter names; None shows the parameter number.
    fn param_label(&self, _block: u16, _param: u16) -> Option<&'static str> { None }
    /// Parameters that the edit knobs skip (e.g. the type selector, bypass).
    fn param_editable(&self, _block: u16, param: u16) -> bool { param != 0 }
}
