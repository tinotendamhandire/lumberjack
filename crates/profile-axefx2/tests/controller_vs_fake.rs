//! The real controller core against the fake Axe, with optional DIN-speed delivery.

use ctl_core::device::Link;
use ctl_core::fb::Frame;
use ctl_core::hw::*;
use ctl_core::settings::{Key, Settings};
use ctl_core::{Controller, Sink};
use profile_axefx2::fake::FakeAxe;
use profile_axefx2::AxeFx2;

struct Wire {
    to_axe: Vec<(u32, Vec<u8>)>,
    now: u32,
    din: bool,
    busy_until: u32,
    pub tx_bytes: usize,
    /// 0x3C load-preset requests sent.
    loads: u32,
}
impl Sink for Wire {
    fn send(&mut self, b: &[u8]) {
        // 5-pin DIN: 31250 baud = 0.32 ms per byte.
        let start = if self.din { self.busy_until.max(self.now) } else { self.now };
        let done = if self.din { start + (b.len() as u32 * 32 + 99) / 100 } else { self.now + 1 };
        self.busy_until = done;
        self.tx_bytes += b.len();
        if b.len() > 5 && b[0] == 0xF0 && b[5] == 0x3C { self.loads += 1; }
        self.to_axe.push((done, b.to_vec()));
    }
}

struct Rig {
    c: Controller<AxeFx2>,
    axe: FakeAxe,
    w: Wire,
    now: u32,
    from_axe: Vec<(u32, Vec<u8>)>,
    axe_busy: u32,
    /// Added to the controller's clock only (the fake Axe and the wire keep `now`), to test the u32 wrap.
    clock_off: u32,
}

impl Rig {
    fn new(din: bool) -> Self {
        let mut c = Controller::new(AxeFx2::default(), Settings::default());
        c.set_name_fetch(false);
        Rig { c, axe: FakeAxe::new(None), w: Wire { to_axe: vec![], now: 0, din, busy_until: 0, tx_bytes: 0, loads: 0 }, now: 0, from_axe: vec![], axe_busy: 0, clock_off: 0 }
    }
    fn step(&mut self, ms: u32) {
        for _ in 0..ms {
            self.now += 1;
            let now = self.now;
            self.w.now = now;
            let due: Vec<_> = self.w.to_axe.iter().filter(|(t, _)| *t <= now).cloned().collect();
            self.w.to_axe.retain(|(t, _)| *t > now);
            for (_, b) in due { self.axe.receive(now, &b); }
            let din = self.w.din;
            let mut busy = self.axe_busy;
            let mut out = vec![];
            self.axe.poll(now, &mut |b| {
                let start = if din { busy.max(now) } else { now };
                let done = if din { start + (b.len() as u32 * 32 + 99) / 100 } else { now + 1 };
                busy = done;
                out.push((done, b.to_vec()));
            });
            self.axe_busy = busy;
            self.from_axe.extend(out);
            let rx: Vec<_> = self.from_axe.iter().filter(|(t, _)| *t <= now).cloned().collect();
            self.from_axe.retain(|(t, _)| *t > now);
            let cnow = now.wrapping_add(self.clock_off);
            for (_, b) in rx { self.c.midi_in(cnow, &b, &mut self.w); }
            self.c.tick(cnow, &mut self.w);
        }
    }
    fn press(&mut self, id: u8, hold_ms: u32) {
        let now = self.now.wrapping_add(self.clock_off);
        self.c.switch(now, id, true, &mut self.w);
        self.step(hold_ms);
        let now = self.now.wrapping_add(self.clock_off);
        self.c.switch(now, id, false, &mut self.w);
    }
    fn until(&mut self, max_ms: u32, f: impl Fn(&Controller<AxeFx2>) -> bool) -> Option<u32> {
        let t0 = self.now;
        while self.now - t0 < max_ms {
            if f(&self.c) { return Some(self.now - t0); }
            self.step(1);
        }
        None
    }
    fn up(&mut self) {
        let t = self.until(3000, |c| c.dev.link == Link::Up && c.dev.blocks.is_some() && c.dev.bpm.is_some());
        assert!(t.is_some(), "link never came up");
    }
}

#[test]
fn links_up_and_reads_everything() {
    let mut r = Rig::new(false);
    r.up();
    let d = &r.c.dev;
    assert_eq!(d.preset, Some(273));
    assert!(d.name.is_some());
    assert_eq!(d.scene, Some(0));
    assert_eq!(d.bpm, Some(r.axe.bpm));
    assert_eq!(d.fw, Some((29, 4)));
    assert!(r.axe.stream, "0x08 must turn the stream on");
    assert!(r.axe.looper_notify);
}

#[test]
fn preset_switch_usb_and_din() {
    for din in [false, true] {
        let mut r = Rig::new(din);
        r.up();
        r.c.ui.view_bank = 2; // presets 10-14
        r.press(SW_P0 + 3, 20); // preset 13
        let t = r.until(2000, |c| c.dev.preset == Some(13) && c.dev.name.is_some() && c.dev.blocks.is_some() && c.dev.scene.is_some()).expect("preset 13 never loaded");
        assert_eq!(r.axe.preset, 13);
        let name = r.axe.name_of(13);
        assert_eq!(r.c.dev.name.unwrap().as_bytes(), core::str::from_utf8(&name).unwrap().trim_end().as_bytes());
        // Load takes 140 ms in the fake (like the real Axe); reads after it are a few ms (USB) or ~30 ms (DIN).
        println!("preset switch, din={din}: everything known after {t} ms");
        assert!(t < if din { 260 } else { 200 }, "too slow: {t} ms");
    }
}

#[test]
fn fx_toggle_and_xy_hold() {
    let mut r = Rig::new(false);
    r.up();
    // Find an FX slot whose block is in the preset.
    let slot = (0..7u8).find(|&k| r.c.block_state(k).is_some()).expect("no fx block in preset");
    let id = profile_axefx2::FX_SLOTS[slot as usize];
    let before = r.axe.engaged(id).unwrap();
    r.press(SW_FX0 + slot, 30);
    r.step(50);
    assert_eq!(r.axe.engaged(id), Some(!before));
    assert_eq!(r.c.block_state(slot).unwrap().engaged, !before);
    // Hold: X/Y.
    let hold = r.c.cfg.hold_ms();
    r.press(SW_FX0 + slot, hold + 50);
    r.step(80);
    assert_eq!(r.axe.is_y(id), Some(true));
    assert_eq!(r.c.block_state(slot).unwrap().y, true);
    assert_eq!(r.axe.engaged(id), Some(!before), "a hold must not also toggle bypass");
}

#[test]
fn scene_switch_and_hold_for_7_and_8() {
    let mut r = Rig::new(false);
    r.up();
    r.press(SW_SCN0 + 2, 20);
    r.until(300, |c| c.dev.scene == Some(2)).expect("scene 3");
    assert_eq!(r.axe.scene, 2);
    let hold = r.c.cfg.hold_ms();
    r.press(SW_SCN0 + 5, hold + 20);
    r.until(300, |c| c.dev.scene == Some(7)).expect("scene 8");
    assert_eq!(r.axe.scene, 7);
    // The block list must match the fake's per-scene states.
    r.step(100);
    for b in r.c.dev.blocks.unwrap().as_slice() { assert_eq!(Some(b.engaged), r.axe.engaged(b.id), "block {}", b.id); }
}

#[test]
fn follows_front_panel_changes() {
    let mut r = Rig::new(false);
    r.up();
    let now = r.now;
    r.axe.external_preset(now, 42);
    r.until(1500, |c| c.dev.preset == Some(42) && c.dev.name.is_some() && c.dev.blocks.is_some()).expect("follow external preset");
    let now = r.now;
    r.axe.external_scene(now, 4);
    r.until(1500, |c| c.dev.scene == Some(4)).expect("follow 0x21 scene change");
}

#[test]
fn recovers_when_axe_edit_quits() {
    let mut r = Rig::new(false);
    r.up();
    r.axe.external_disconnect(); // Axe-Edit sent 0x42: no more beats
    r.until(5000, |c| c.dev.link == Link::Down).expect("notices silence");
    r.until(3000, |c| c.dev.link == Link::Up).expect("re-links with 0x08");
    assert!(r.axe.stream);
}

#[test]
fn edit_knob_reads_then_writes_param() {
    let mut r = Rig::new(false);
    r.up();
    let now = r.now;
    r.c.encoder(now, 0, 1, &mut r.w); // first turn: reads the amp's parameters
    r.until(1000, |c| c.dev.params_complete).expect("param dump");
    let p = r.c.knob_param(0).expect("knob 1 has a param");
    let before = r.axe.param_value(profile_axefx2::AMP1, p.param).unwrap();
    for _ in 0..3 { let now = r.now; r.c.encoder(now, 0, 1, &mut r.w); r.step(5); }
    r.step(100);
    let after = r.axe.param_value(profile_axefx2::AMP1, p.param).unwrap();
    assert_eq!(after as u32, (before as u32 + 3 * 655).min(65535));
    assert_eq!(r.c.dev.edited, Some(true));
}

#[test]
fn tuner_hold_tap() {
    let mut r = Rig::new(false);
    r.up();
    let hold = r.c.cfg.hold_ms();
    r.press(SW_TAP, hold + 20);
    assert!(r.c.ui.tuner);
    r.until(500, |c| c.dev.tuner.is_some()).expect("tuner readings");
    assert!(r.axe.tuner);
    let mut fb = Frame::default();
    r.c.render(&mut fb);
    assert!(fb.lit_count() > 100);
    r.press(SW_TAP, hold + 20);
    r.step(50);
    assert!(!r.c.ui.tuner && !r.axe.tuner);
}

#[test]
fn tap_tempo_changes_bpm() {
    let mut r = Rig::new(false);
    r.up();
    for _ in 0..4 { r.press(SW_TAP, 30); r.step(470); }
    r.until(1500, |c| c.dev.bpm == Some(120)).expect("tempo read back after taps");
}

#[test]
fn bank_browse_wait_mode() {
    let mut r = Rig::new(false);
    r.up();
    let b0 = r.c.ui.view_bank;
    r.press(SW_BANK_UP, 20);
    r.step(10);
    assert_eq!(r.c.ui.view_bank, b0 + 1);
    assert!(r.c.ui.bank_pending);
    assert_eq!(r.axe.preset, 273, "WAIT mode must not load anything yet");
    r.press(SW_P0, 20);
    r.until(1000, |c| c.dev.preset == Some((b0 + 1) * 5)).expect("load first preset of new bank");
    assert!(!r.c.ui.bank_pending);
}

#[test]
fn settings_menu_changes_hold_time() {
    let mut r = Rig::new(false);
    r.up();
    let hold = r.c.cfg.hold_ms();
    r.press(SW_BANK_UP, hold + 20);
    assert!(r.c.ui.menu.open);
    r.press(SW_P0 + 2, 10); // OK -> SWITCHES
    r.press(SW_P0 + 2, 10); // OK -> edit HOLD TIME
    r.press(SW_P0, 10);     // + : 550 -> 800
    r.press(SW_P0 + 2, 10); // OK
    assert_eq!(r.c.cfg.hold_ms(), 800);
    assert!(r.c.settings_dirty);
    r.press(SW_BANK_DN, 10); // exit
    assert!(!r.c.ui.menu.open);
    let mut fb = Frame::default();
    r.c.render(&mut fb);
}

#[test]
fn background_name_fetch_fills_the_list() {
    let mut r = Rig::new(false);
    r.c.set_name_fetch(true);
    r.up();
    r.until(20_000, |c| c.dev.names_known == 384).expect("all names");
    assert_eq!(r.c.dev.names[5].unwrap().as_bytes(), core::str::from_utf8(&r.axe.name_of(5)).unwrap().trim_end().as_bytes());
}

#[test]
fn user_actions_jump_the_name_download() {
    let mut r = Rig::new(true); // DIN: names take a while
    r.c.set_name_fetch(true);
    r.up();
    r.step(300);
    assert!(r.c.dev.names_known > 0 && r.c.dev.names_known < 384);
    r.press(SW_SCN0 + 1, 20);
    let t = r.until(300, |c| c.dev.scene == Some(1)).expect("scene during name download");
    assert!(t < 60, "scene change waited {t} ms behind background reads");
}

#[test]
fn render_never_panics_in_any_state() {
    let mut r = Rig::new(false);
    let mut fb = Frame::default();
    r.c.render(&mut fb); // no link yet
    r.up();
    for id in 0..N_SWITCHES as u8 { if id != SW_BANK_UP && id != SW_TAP { r.press(id, 20); r.step(30); r.c.render(&mut fb); let _ = r.c.leds(); } }
    r.c.cfg.set(Key::NameSize, 1);
    r.c.render(&mut fb);
    r.c.cfg.set(Key::NameSize, 2);
    r.c.render(&mut fb);
}

#[test]
fn pc_mode_uses_bank_select_with_offset() {
    let mut r = Rig::new(false);
    r.c.cfg.set(Key::PresetMethod, 1);
    r.up();
    let tx0 = r.w.tx_bytes;
    r.c.ui.view_bank = 54; // presets 270-274
    r.press(SW_P0 + 3, 20); // 273
    r.step(5);
    assert!(r.w.tx_bytes - tx0 >= 5, "CC0 + PC sent");
}

#[test]
fn preset_switch_during_name_download_is_not_delayed() {
    let mut r = Rig::new(false);
    r.c.set_name_fetch(true);
    r.up();
    r.step(200);
    assert!(r.c.dev.names_known > 0 && r.c.dev.names_known < 384);
    r.c.ui.view_bank = 2;
    r.press(SW_P0 + 1, 20); // preset 11
    let t = r.until(2000, |c| c.dev.preset == Some(11) && c.dev.name.is_some() && c.dev.blocks.is_some() && c.dev.scene.is_some()).unwrap();
    println!("preset switch during name download: {t} ms");
    assert!(t < 200, "{t} ms");
}

#[test]
fn keeps_working_across_the_49_day_clock_wrap() {
    // How long link-up takes against the fake (deterministic), so the wrap can be placed just after it.
    let mut probe = Rig::new(false);
    probe.up();
    let t_up = probe.now;

    // The controller's u32 millisecond clock wraps 300 ms after link-up.
    let mut r = Rig::new(false);
    r.clock_off = u32::MAX - t_up - 300 + 1;
    r.up();
    assert_eq!(r.now, t_up);
    r.step(100);
    // The scene toast (900 ms) and the request's reply deadline now straddle the wrap.
    r.press(SW_SCN0 + 2, 20);
    r.step(250);
    assert!(r.now.wrapping_add(r.clock_off) < 1000, "clock should have wrapped by now");
    assert!(r.c.ui.toast.is_some(), "the toast set before the wrap vanished at the wrap");
    r.until(1000, |c| c.dev.scene == Some(2)).expect("scene change across the wrap");
    r.c.ui.view_bank = 2;
    r.press(SW_P0 + 3, 20); // preset 13
    r.until(2000, |c| c.dev.preset == Some(13) && c.dev.blocks.is_some() && c.dev.scene.is_some()).expect("preset change after the wrap");
    r.step(3000);
    assert_eq!(r.c.dev.link, Link::Up, "silence watchdog fired across the wrap");
    assert!(r.c.ui.toast.is_none(), "toast never expired");
}

#[test]
fn stamping_through_presets_loads_only_the_last() {
    let mut r = Rig::new(false);
    r.up();
    r.c.ui.view_bank = 2;
    let before = r.w.loads;
    for k in 0..5 { r.press(SW_P0 + k, 15); } // presets 10..14 within 75 ms; one load takes 140 ms
    r.until(2000, |c| c.dev.preset == Some(14) && c.dev.blocks.is_some()).expect("preset 14 never loaded");
    assert_eq!(r.axe.preset, 14);
    let loads = r.w.loads - before;
    assert!(loads <= 2, "{loads} loads sent; the ones still waiting should merge into the last press");
}
