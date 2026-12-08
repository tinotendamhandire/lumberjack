//! Runs the controller core on its own 1 ms thread, like the firmware's main loop, and connects it to
//! the real Axe over USB (midir) or to the fake Axe. Optional DIN timing delays every byte by 0.32 ms.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ctl_core::device::Link;
use ctl_core::settings::Settings;
use ctl_core::{Controller, Sink};
use midir::{MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use profile_axefx2::fake::FakeAxe;
use profile_axefx2::AxeFx2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode { Off, RealAxe, Demo }

pub struct Outbox(pub Vec<Vec<u8>>);
impl Sink for Outbox {
    fn send(&mut self, b: &[u8]) { self.0.push(b.to_vec()); }
}

pub struct LogLine { pub ms: u32, pub dir: char, pub text: String }

pub struct Engine {
    pub ctl: Controller<AxeFx2>,
    pub mode: Mode,
    pub din: bool,
    pub status: String,
    pub log: VecDeque<LogLine>,
    pub log_beats: bool,
    pub last_switch_ms: Option<(u16, u32)>,
    pub fx_slots: [u16; 7],
    t0: Instant,
    out_conn: Option<MidiOutputConnection>,
    in_conn: Option<MidiInputConnection<()>>,
    rx: Arc<Mutex<Vec<Vec<u8>>>>,
    fake: Option<FakeAxe>,
    to_dev: VecDeque<(u32, Vec<u8>)>,
    from_dev: VecDeque<(u32, Vec<u8>)>,
    tx_busy: u32,
    rx_busy: u32,
    preset_t0: Option<(u16, u32)>,
    pub settings_path: std::path::PathBuf,
    /// --log FILE: every message, both directions, beats included.
    pub file_log: Option<std::fs::File>,
}

fn din_ms(len: usize) -> u32 { (len as u32 * 32 + 99) / 100 }

/// Split a byte run into single MIDI messages. CoreMIDI requires a SysEx to have a packet to itself,
/// and the profile can return a CC and a SysEx together (tuner on), so every message is sent on its own.
pub fn split_messages(b: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = vec![];
    let mut cur: Vec<u8> = vec![];
    let mut in_sysex = false;
    for &x in b {
        if x == 0xF0 { if !cur.is_empty() { out.push(std::mem::take(&mut cur)); } in_sysex = true; cur.push(x); continue; }
        if in_sysex { cur.push(x); if x == 0xF7 { out.push(std::mem::take(&mut cur)); in_sysex = false; } continue; }
        if x >= 0x80 && !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
        cur.push(x);
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

fn describe(b: &[u8]) -> String {
    let hex: String = b.iter().take(24).map(|x| format!(" {x:02X}")).collect();
    let more = if b.len() > 24 { format!(" … ({} bytes)", b.len()) } else { String::new() };
    let what = if b.len() > 5 && b[0] == 0xF0 && b[1..4] == axe_proto::axe::MANUFACTURER_ID {
        match axe_proto::axe::decode(b) {
            Ok(d) => format!("{}", axe_proto::axe::Describe(&d)).lines().next().unwrap_or("").to_string(),
            Err(_) => format!("fn 0x{:02X}", b[5]),
        }
    } else if !b.is_empty() && b[0] & 0xF0 == 0xB0 {
        format!("CC{} = {}", b.get(1).unwrap_or(&0), b.get(2).unwrap_or(&0))
    } else if !b.is_empty() && b[0] & 0xF0 == 0xC0 {
        format!("PC {}", b.get(1).unwrap_or(&0))
    } else { String::new() };
    format!("{what:<34}{hex}{more}")
}

impl Engine {
    pub fn new(settings_path: std::path::PathBuf) -> Self {
        let cfg = std::fs::read(&settings_path).map(|b| Settings::from_bytes(&b)).unwrap_or_default();
        let ctl = Controller::new(AxeFx2::default(), cfg);
        let fx_slots = ctl.fx_slots;
        Engine {
            ctl, mode: Mode::Off, din: false, status: "Not connected".into(), log: VecDeque::new(), log_beats: false,
            last_switch_ms: None, fx_slots, t0: Instant::now(), out_conn: None, in_conn: None,
            rx: Arc::new(Mutex::new(Vec::new())), fake: None, to_dev: VecDeque::new(), from_dev: VecDeque::new(),
            tx_busy: 0, rx_busy: 0, preset_t0: None, settings_path, file_log: None,
        }
    }

    pub fn now(&self) -> u32 { self.t0.elapsed().as_millis() as u32 }

    fn fresh_controller(&mut self) {
        let cfg = self.ctl.cfg;
        self.ctl = Controller::new(AxeFx2::default(), cfg);
        self.ctl.fx_slots = self.fx_slots;
        self.to_dev.clear();
        self.from_dev.clear();
        self.rx.lock().unwrap().clear();
    }

    pub fn disconnect(&mut self) {
        self.in_conn = None;
        self.out_conn = None;
        self.fake = None;
        self.mode = Mode::Off;
        self.status = "Not connected".into();
        self.fresh_controller();
    }

    pub fn connect_demo(&mut self, names: Option<&'static [&'static str]>) {
        self.disconnect();
        self.fake = Some(FakeAxe::new(names));
        self.mode = Mode::Demo;
        self.status = "Demo: fake Axe-Fx II (no hardware)".into();
    }

    pub fn connect_real(&mut self, needle: &str) -> Result<(), String> {
        self.disconnect();
        let n = needle.to_lowercase();
        let mo = MidiOutput::new("punk-axe-sim").map_err(|e| e.to_string())?;
        let op = mo.ports().into_iter().find(|p| mo.port_name(p).map_or(false, |x| x.to_lowercase().contains(&n)))
            .ok_or_else(|| format!("No MIDI output containing \"{needle}\". Is the Axe on and plugged in by USB?"))?;
        let oname = mo.port_name(&op).unwrap_or_default();
        let out = mo.connect(&op, "punk-axe-sim-out").map_err(|e| e.to_string())?;
        let mut mi = MidiInput::new("punk-axe-sim").map_err(|e| e.to_string())?;
        mi.ignore(midir::Ignore::None);
        let ip = mi.ports().into_iter().find(|p| mi.port_name(p).map_or(false, |x| x.to_lowercase().contains(&n)))
            .ok_or_else(|| format!("No MIDI input containing \"{needle}\"."))?;
        let iname = mi.port_name(&ip).unwrap_or_default();
        let rx = Arc::clone(&self.rx);
        let inc = mi.connect(&ip, "punk-axe-sim-in", move |_, b, _| rx.lock().unwrap().push(b.to_vec()), ())
            .map_err(|e| e.to_string())?;
        self.out_conn = Some(out);
        self.in_conn = Some(inc);
        self.mode = Mode::RealAxe;
        self.status = format!("Real Axe: out \"{oname}\", in \"{iname}\"");
        Ok(())
    }

    fn log(&mut self, now: u32, dir: char, b: &[u8]) {
        if let Some(f) = self.file_log.as_mut() {
            use std::io::Write;
            let hex: String = b.iter().map(|x| format!(" {x:02X}")).collect();
            let _ = writeln!(f, "{:>8.3} {} {:<34}{}", now as f32 / 1000.0, dir, describe(b).split("  ").next().unwrap_or(""), hex);
        }
        let beat = b.len() == 7 && b.get(5) == Some(&0x10);
        let looper = b.get(5) == Some(&0x23) && b.len() == 10;
        if (beat || looper) && !self.log_beats { return; }
        self.log.push_back(LogLine { ms: now, dir, text: describe(b) });
        while self.log.len() > 400 { self.log.pop_front(); }
    }

    /// One pass of the main loop. Called every ~1 ms by the engine thread.
    pub fn step(&mut self) {
        let now = self.now();
        if self.mode == Mode::Off { self.ctl.now = now; return; }

        // Device -> controller.
        let incoming: Vec<Vec<u8>> = std::mem::take(&mut *self.rx.lock().unwrap());
        for b in incoming { self.arrive(now, b); }
        if let Some(f) = self.fake.as_mut() {
            let mut got = vec![];
            f.poll(now, &mut |b| got.push(b.to_vec()));
            for b in got { self.arrive(now, b); }
        }
        while self.from_dev.front().map_or(false, |(t, _)| *t <= now) {
            let (_, b) = self.from_dev.pop_front().unwrap();
            self.log(now, '<', &b);
            let mut ob = Outbox(vec![]);
            self.ctl.midi_in(now, &b, &mut ob);
            self.depart(now, ob.0);
        }

        let mut ob = Outbox(vec![]);
        self.ctl.tick(now, &mut ob);
        self.depart(now, ob.0);

        // Controller -> device.
        while self.to_dev.front().map_or(false, |(t, _)| *t <= now) {
            let (_, b) = self.to_dev.pop_front().unwrap();
            if let Some(c) = self.out_conn.as_mut() { let _ = c.send(&b); }
            if let Some(f) = self.fake.as_mut() { f.receive(now, &b); }
        }

        // Preset-switch timer: press -> number, name, blocks and scene all known.
        if let Some((p, t)) = self.preset_t0 {
            let d = &self.ctl.dev;
            if d.preset == Some(p) && d.name.is_some() && d.blocks.is_some() && d.scene.is_some() && self.ctl.ui.preset_requested.is_none() {
                self.last_switch_ms = Some((p, now - t));
                self.preset_t0 = None;
            } else if now - t > 3000 { self.preset_t0 = None; }
        }

        if self.ctl.settings_dirty {
            self.ctl.settings_dirty = false;
            let _ = std::fs::write(&self.settings_path, self.ctl.cfg.to_bytes());
        }
    }

    fn arrive(&mut self, now: u32, b: Vec<u8>) {
        let due = if self.din { let s = self.rx_busy.max(now); self.rx_busy = s + din_ms(b.len()); self.rx_busy } else { now };
        self.from_dev.push_back((due, b));
    }

    fn depart(&mut self, now: u32, msgs: Vec<Vec<u8>>) {
        for b in msgs.iter().flat_map(|m| split_messages(m)) {
            self.log(now, '>', &b);
            let due = if self.din { let s = self.tx_busy.max(now); self.tx_busy = s + din_ms(b.len()); self.tx_busy } else { now };
            self.to_dev.push_back((due, b));
        }
    }

    // Inputs from the UI.
    pub fn switch(&mut self, id: u8, down: bool) {
        let now = self.now();
        let before = self.ctl.ui.preset_requested;
        let mut ob = Outbox(vec![]);
        self.ctl.switch(now, id, down, &mut ob);
        self.depart(now, ob.0);
        if let Some((p, _)) = self.ctl.ui.preset_requested { if before.map(|x| x.0) != Some(p) { self.preset_t0 = Some((p, now)); } }
    }
    pub fn encoder(&mut self, id: u8, delta: i8) {
        let now = self.now();
        let mut ob = Outbox(vec![]);
        self.ctl.encoder(now, id, delta, &mut ob);
        self.depart(now, ob.0);
    }
    pub fn encoder_push(&mut self, id: u8) {
        let now = self.now();
        let mut ob = Outbox(vec![]);
        self.ctl.encoder_push(now, id, &mut ob);
        self.depart(now, ob.0);
    }
    pub fn exp(&mut self, id: u8, v: u8) {
        let now = self.now();
        let mut ob = Outbox(vec![]);
        self.ctl.exp(now, id, v, &mut ob);
        self.depart(now, ob.0);
    }
    pub fn set_slots(&mut self, s: [u16; 7]) { self.fx_slots = s; self.ctl.fx_slots = s; }

    pub fn link_text(&self) -> &'static str {
        match self.ctl.dev.link { Link::Down => "DOWN (saying hello)", Link::Syncing => "SYNCING", Link::Up => "UP" }
    }

    // Demo-only: pretend someone used the Axe's front panel.
    pub fn demo_front_panel_preset(&mut self, n: u16) { let now = self.now(); if let Some(f) = self.fake.as_mut() { f.external_preset(now, n); } }
    pub fn demo_front_panel_scene(&mut self, s: u8) { let now = self.now(); if let Some(f) = self.fake.as_mut() { f.external_scene(now, s); } }
    pub fn demo_axe_edit_quit(&mut self) { if let Some(f) = self.fake.as_mut() { f.external_disconnect(); } }
}

pub fn spawn(engine: Arc<Mutex<Engine>>) {
    std::thread::spawn(move || loop {
        engine.lock().unwrap().step();
        std::thread::sleep(Duration::from_micros(800));
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn splits_cc_and_sysex() {
        let m = super::split_messages(&[0xB0, 15, 127, 0xF0, 0, 1, 0x74, 3, 0x38, 0, 0x3E, 0xF7, 0xB0, 0x79, 0x7F, 0xB0, 0x79, 0]);
        assert_eq!(m, vec![vec![0xB0, 15, 127], vec![0xF0, 0, 1, 0x74, 3, 0x38, 0, 0x3E, 0xF7], vec![0xB0, 0x79, 0x7F], vec![0xB0, 0x79, 0]]);
    }
}
