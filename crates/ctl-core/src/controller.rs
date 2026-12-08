//! The controller state machine. Pure: time comes in with every call, MIDI goes out through a `Sink`.

use axe_proto::midi::{Event, Parser};

use crate::cmd::{Cmd, LoopBtn};
use crate::device::{Block, DevEvent, Device, Link, Param};
use crate::hw::{self, Sw, BANK_SIZE, N_SWITCHES};
use crate::profile::{MidiOut, Profile};
use crate::settings::{Key, Settings, MENU};
use crate::text::Line;

/// Gap after an answer before the next request (Axe-Edit waits ~30 ms; the Axe copes with less).
pub const GAP_MS: u32 = 8;
/// Gap after a fire-and-forget message (CCs).
pub const GAP_FF_MS: u32 = 2;
pub const HELLO_EVERY_MS: u32 = 1000;
pub const TOAST_MS: u32 = 900;

/// True once `now` has reached `t`. Times are u32 milliseconds that wrap after 49.7 days, so compare by
/// difference rather than with `>=` (which would stall every timer for 49 days after the wrap).
#[inline]
pub fn reached(now: u32, t: u32) -> bool { (now.wrapping_sub(t) as i32) >= 0 }

pub trait Sink {
    fn send(&mut self, bytes: &[u8]);
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Menu {
    pub open: bool,
    pub cat: u8,
    /// 0 = categories, 1 = items of `cat`.
    pub depth: u8,
    pub item: u8,
    pub editing: bool,
    saved: u8,
}

#[derive(Default)]
pub struct Ui {
    /// Bank shown by the preset switches.
    pub view_bank: u16,
    /// BANK +/- moved the view away from the loaded preset (WAIT mode).
    pub bank_pending: bool,
    pub tuner: bool,
    pub menu: Menu,
    /// Block the edit knobs are on (None = the amp).
    pub focus: Option<u16>,
    /// Which group of 4 parameters the knobs edit.
    pub knob_page: u8,
    pub toast: Option<(Line, u32)>,
    /// Bottom bar: label, 0..=127 level, until.
    pub overlay: Option<(Line, u8, u32)>,
    pub preset_requested: Option<(u16, u32)>,
    pub scene_requested: Option<u8>,
    pub tap_flash_until: u32,
    pub loop_flash_until: u32,
    tempo_read_at: Option<u32>,
    pub exp: [u8; 2],
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    pub tx: u32,
    pub rx: u32,
    pub timeouts: u32,
    pub link_drops: u32,
}

pub struct Controller<P: Profile> {
    pub profile: P,
    pub cfg: Settings,
    pub dev: Device,
    pub q: crate::queue::Queue,
    pub ui: Ui,
    pub now: u32,
    pub stats: Stats,
    /// Set when the user changed a setting; the firmware saves to flash and clears it.
    pub settings_dirty: bool,
    /// Block on each FX switch (starts as the profile's choice).
    pub fx_slots: [u16; 7],
    parser: Parser,
    sw_down: [Option<u32>; N_SWITCHES],
    sw_long: [bool; N_SWITCHES],
    next_hello: u32,
    names_enabled: bool,
    retry: Option<(Cmd, u8)>,
    /// False until the first input brings the clock.
    clock_set: bool,
}

impl<P: Profile> Controller<P> {
    pub fn new(profile: P, cfg: Settings) -> Self {
        Controller {
            fx_slots: profile.fx_slots(), profile, cfg, dev: Device::default(), q: Default::default(), ui: Ui::default(), now: 0,
            stats: Stats::default(), settings_dirty: false, parser: Parser::new(),
            sw_down: [None; N_SWITCHES], sw_long: [false; N_SWITCHES], next_hello: 0, names_enabled: true, retry: None,
            clock_set: false,
        }
    }

    /// Turn the background preset-name download on or off (on by default).
    pub fn set_name_fetch(&mut self, on: bool) { self.names_enabled = on; }

    pub fn toast(&mut self, l: Line) { self.ui.toast = Some((l, self.now.wrapping_add(TOAST_MS))); }

    /// Every input brings the time. The first one also starts the deadlines from it (the clock needn't
    /// start at 0: the simulator's doesn't, and the firmware's may not after a soft reset).
    fn set_now(&mut self, now: u32) {
        if !self.clock_set {
            self.clock_set = true;
            self.next_hello = now;
            self.q.next_at = now;
            self.q.last_reply_at = now.wrapping_sub(1000);
            self.ui.tap_flash_until = now;
            self.ui.loop_flash_until = now;
        }
        self.now = now;
    }

    /// `reached` compares by signed difference, so a deadline must never fall more than 24.8 days behind
    /// `now`. Clear finished ones and pull passed ones up to `now`; then a controller left on for months
    /// never sees an old deadline as a future one. No deadline is ever set more than a few seconds ahead,
    /// so one over a minute away is stale too (e.g. the zeros from `new` when the clock starts high).
    fn expire_timers(&mut self) {
        let now = self.now;
        let pin = |t: &mut u32| if reached(now, *t) || t.wrapping_sub(now) > 60_000 { *t = now };
        pin(&mut self.ui.tap_flash_until);
        pin(&mut self.ui.loop_flash_until);
        pin(&mut self.next_hello);
        pin(&mut self.q.next_at);
        // A past time, used as "the last answer came at least GAP_MS ago": keep it within 1 s of now.
        if now.wrapping_sub(self.q.last_reply_at) > 1000 { self.q.last_reply_at = now.wrapping_sub(1000); }
        let gone = |t: u32| reached(now, t) || t.wrapping_sub(now) > 60_000;
        if self.ui.toast.map_or(false, |(_, t)| gone(t)) { self.ui.toast = None; }
        if self.ui.overlay.map_or(false, |(_, _, t)| gone(t)) { self.ui.overlay = None; }
        if self.ui.tempo_read_at.map_or(false, |t| t.wrapping_sub(now) > 60_000) { self.ui.tempo_read_at = Some(now); }
    }

    // ------------------------------------------------------------------ inputs

    /// Call every 1–10 ms.
    pub fn tick(&mut self, now: u32, sink: &mut dyn Sink) {
        self.set_now(now);
        for id in 0..N_SWITCHES {
            if let Some(t) = self.sw_down[id] {
                let tap_hold = hw::classify(id as u8) == Some(Sw::Tap);
                if (hw::has_hold(id as u8) || tap_hold) && !self.sw_long[id] && now.wrapping_sub(t) >= self.cfg.hold_ms() {
                    self.sw_long[id] = true;
                    self.action(id as u8, true);
                }
            }
        }
        if let Some(t) = self.ui.tempo_read_at {
            if reached(now, t) { self.ui.tempo_read_at = None; self.q.push(Cmd::ReadTempo); }
        }
        if let Some((_, t)) = self.ui.preset_requested {
            if now.wrapping_sub(t) > 2000 { self.ui.preset_requested = None; }
        }
        self.expire_timers();
        self.supervise();
        self.pump(sink);
    }

    pub fn switch(&mut self, now: u32, id: u8, down: bool, sink: &mut dyn Sink) {
        self.set_now(now);
        let i = id as usize;
        if i >= N_SWITCHES { return; }
        if down {
            if self.sw_down[i].is_some() { return; }
            self.sw_down[i] = Some(now);
            self.sw_long[i] = false;
            let tap = hw::classify(id) == Some(Sw::Tap);
            if self.ui.menu.open || !hw::has_hold(id) || tap { self.action(id, false); }
        } else {
            let was = self.sw_down[i].take();
            if was.is_some() && hw::has_hold(id) && !self.sw_long[i] && !self.ui.menu.open { self.action(id, false); }
        }
        self.pump(sink);
    }

    pub fn encoder(&mut self, now: u32, id: u8, delta: i8, sink: &mut dyn Sink) {
        self.set_now(now);
        if self.ui.menu.open {
            if id == 0 { self.menu_key(if delta < 0 { 0 } else { 1 }); }
            return self.pump(sink);
        }
        self.knob_turn(id, delta);
        self.pump(sink);
    }

    pub fn encoder_push(&mut self, now: u32, id: u8, sink: &mut dyn Sink) {
        self.set_now(now);
        if self.ui.menu.open {
            if id == 0 { self.menu_key(2) } else { self.menu_key(3) }
            return self.pump(sink);
        }
        let amp = self.profile.amp_block();
        if self.ui.focus.map_or(false, |b| b != amp) {
            self.ui.focus = None;
            self.ui.knob_page = 0;
            self.toast(sfmt!(40, "EDIT: {}", self.profile.block_long(amp)));
        } else {
            let pages = (self.editable_params(amp).1 as u8 + 3) / 4;
            self.ui.knob_page = if pages == 0 { 0 } else { (self.ui.knob_page + 1) % pages };
            self.toast(sfmt!(40, "KNOBS: PAGE {}/{}", self.ui.knob_page + 1, pages.max(1)));
        }
        self.pump(sink);
    }

    /// Expression pedal, already calibrated to 0..=127.
    pub fn exp(&mut self, now: u32, id: u8, value: u8, sink: &mut dyn Sink) {
        self.set_now(now);
        let id = id.min(1);
        if self.ui.exp[id as usize] == value { return; }
        self.ui.exp[id as usize] = value;
        self.q.push(Cmd::Exp { id, value });
        let cc = self.cfg.get(if id == 0 { Key::Exp1Cc } else { Key::Exp2Cc });
        self.ui.overlay = Some((sfmt!(40, "EXP{} CC{}", id + 1, cc), value, now.wrapping_add(1200)));
        self.pump(sink);
    }

    pub fn midi_in(&mut self, now: u32, bytes: &[u8], sink: &mut dyn Sink) {
        self.set_now(now);
        for &b in bytes {
            let ev = match self.parser.feed(b) {
                Some(e @ Event::SysEx(_)) | Some(e @ Event::Channel { .. }) => self.profile.decode(&e),
                _ => None,
            };
            if let Some(ev) = ev { self.event(ev); }
        }
        self.pump(sink);
    }

    // ------------------------------------------------------------------ link + queue

    fn link_down(&mut self) {
        if self.dev.link != Link::Down { self.stats.link_drops += 1; }
        self.dev.link = Link::Down;
        self.dev.tuner = None;
        self.q.clear();
        self.q.misses = 0;
        self.next_hello = self.now;
    }

    fn supervise(&mut self) {
        let now = self.now;
        match self.dev.link {
            Link::Down => {
                if self.q.out.is_none() && reached(now, self.next_hello) {
                    self.q.clear();
                    self.q.push_front(Cmd::Hello);
                    self.next_hello = now.wrapping_add(HELLO_EVERY_MS);
                }
            }
            Link::Syncing => {
                if self.q.is_idle() { self.dev.link = Link::Up; }
            }
            Link::Up => {
                let last = self.dev.last_beat.or(self.dev.last_rx).unwrap_or(now);
                if now.wrapping_sub(last) > self.profile.silence_timeout_ms(self.dev.beat_ms) {
                    self.link_down();
                    self.toast(Line::from_str("LINK LOST"));
                    return;
                }
            }
        }
        if let Some(o) = self.q.out {
            if now.wrapping_sub(o.sent) > self.profile.timeout_ms(o.cmd) {
                self.stats.timeouts += 1;
                self.q.out = None;
                if o.tries < 2 && o.cmd != Cmd::Hello {
                    self.retry = Some((o.cmd, o.tries + 1));
                    self.q.push_front(o.cmd);
                } else {
                    if let Cmd::ReadNameAt(i) = o.cmd {
                        // Skip names the device won't give us.
                        self.dev.set_name(i, crate::text::Name::from_str("?"));
                    }
                    if self.dev.link != Link::Down {
                        self.q.misses += 1;
                        if self.q.misses >= 3 { self.link_down(); }
                    }
                }
                self.q.next_at = now;
            }
        }
    }

    /// The next background read, generated only when nothing else is waiting (so it never sits in front of
    /// a user action or the reads that follow one).
    fn background(&self) -> Option<Cmd> {
        if !self.names_enabled || self.dev.link != Link::Up || self.dev.names_known >= self.profile.presets() { return None; }
        self.dev.names[..self.profile.presets() as usize].iter().position(|n| n.is_none()).map(|i| Cmd::ReadNameAt(i as u16))
    }

    fn pump(&mut self, sink: &mut dyn Sink) {
        while self.q.out.is_none() {
            // User actions only wait the short gap after the last answer; background reads wait the profile's gap.
            let ready = match self.q.items().first() {
                Some(c) if c.is_user_action() => {
                    let wait = if reached(self.q.last_reply_at, self.q.next_at) { 0 } else { self.q.next_at.wrapping_sub(self.q.last_reply_at) };
                    reached(self.now, self.q.last_reply_at.wrapping_add(GAP_MS.min(wait)))
                }
                _ => reached(self.now, self.q.next_at),
            };
            if !ready { break; }
            let cmd = match self.q.pop() {
                Some(c) => c,
                None => match self.background() { Some(c) => c, None => break },
            };
            if self.dev.link == Link::Down && cmd != Cmd::Hello { continue; }
            let mut out = MidiOut::default();
            self.profile.encode(cmd, &self.cfg, &mut out);
            if out.len > 0 {
                sink.send(out.bytes());
                self.stats.tx += 1;
            }
            if self.profile.waits(cmd, &self.cfg) {
                let tries = match self.retry.take() { Some((c, t)) if c == cmd => t, _ => 0 };
                self.q.out = Some(crate::queue::Outstanding { cmd, sent: self.now, tries });
            } else {
                self.q.next_at = self.now.wrapping_add(GAP_FF_MS);
            }
        }
    }

    // ------------------------------------------------------------------ device events

    fn event(&mut self, ev: DevEvent) {
        let now = self.now;
        self.stats.rx += 1;
        self.dev.last_rx = Some(now);
        match ev {
            DevEvent::Hello { major, minor } => {
                self.dev.fw = Some((major, minor));
                if self.dev.link == Link::Down {
                    self.dev.link = Link::Syncing;
                    self.dev.last_beat = None;
                    let q = &mut self.q;
                    self.profile.link_up(&mut |c| q.push(c));
                }
            }
            DevEvent::PresetNumber(n) => {
                if self.dev.preset != Some(n) {
                    self.dev.forget_preset();
                    self.ui.focus = None;
                    self.ui.knob_page = 0;
                }
                self.dev.preset = Some(n);
                if let Some(nm) = self.dev.names.get(n as usize).copied().flatten() { if self.dev.name.is_none() { self.dev.name = Some(nm); } }
                if self.ui.preset_requested.map_or(false, |(p, _)| p == n) { self.ui.preset_requested = None; }
                if !self.ui.bank_pending { self.ui.view_bank = n / BANK_SIZE; }
            }
            DevEvent::PresetName(name) => {
                self.dev.name = Some(name);
                if let Some(p) = self.dev.preset { self.dev.set_name(p, name); }
            }
            DevEvent::NameAt { index, name } => self.dev.set_name(index, name),
            DevEvent::Blocks(bl) => self.dev.blocks = Some(bl),
            DevEvent::Scene(s) => {
                self.dev.scene = Some(s);
                if self.ui.scene_requested == Some(s) { self.ui.scene_requested = None; }
            }
            DevEvent::Beat => {
                if let Some(prev) = self.dev.last_beat {
                    let d = now.wrapping_sub(prev);
                    if (150..3000).contains(&d) { self.dev.beat_ms = (self.dev.beat_ms + d) / 2; }
                }
                self.dev.last_beat = Some(now);
            }
            DevEvent::Tempo(b) => self.dev.bpm = Some(b),
            DevEvent::Tuner { note, string, raw } => self.dev.tuner = Some((note, string, raw, now)),
            DevEvent::Looper(l) => { self.dev.looper = l; self.dev.looper_seen = true; }
            DevEvent::Edited(e) => self.dev.edited = Some(e),
            DevEvent::Param(p) => self.dev.store_param(p),
            DevEvent::XY { block, y } => {
                if let Some(b) = self.dev.blocks.as_mut().and_then(|l| l.find_mut(block)) { b.y = y; }
            }
            DevEvent::Cpu(c) => self.dev.cpu = Some(c),
            DevEvent::Bye => { self.link_down(); return; }
            DevEvent::Ack { .. } | DevEvent::Changed | DevEvent::BulkStart { .. } | DevEvent::BulkEnd { .. } | DevEvent::Other => {}
        }

        let answered = self.q.out.filter(|o| self.profile.completes(o.cmd, &ev));
        let q = &mut self.q;
        if let Some(o) = answered {
            q.out = None;
            q.last_reply_at = now;
            q.next_at = now.wrapping_add(self.profile.gap_ms(o.cmd));
            q.misses = 0;
            match o.cmd {
                Cmd::ReadParams(_) => self.dev.params_complete = true,
                Cmd::SelectPreset(_) => {}
                _ => {}
            }
            self.profile.after_reply(o.cmd, &ev, &self.dev, &mut |c| q.push(c));
        } else {
            self.profile.after_push(&ev, &self.dev, &mut |c| q.push(c));
        }
    }

    // ------------------------------------------------------------------ switch actions

    fn require_link(&mut self) -> bool {
        if self.dev.link == Link::Down { self.toast(Line::from_str("NO AXE LINK")); false } else { true }
    }

    fn action(&mut self, id: u8, long: bool) {
        if self.ui.menu.open {
            match hw::classify(id) {
                Some(Sw::Preset(k)) if k < 4 => self.menu_key(k),
                Some(Sw::BankDn) => { self.ui.menu.open = false; self.ui.menu.editing = false; }
                _ => {}
            }
            return;
        }
        let now = self.now;
        match hw::classify(id) {
            Some(Sw::Fx(k)) => {
                let block = self.fx_slots[k as usize];
                let short = self.profile.block_short(block);
                if !self.require_link() { return; }
                let Some(cur) = self.dev.blocks.and_then(|l| l.find(block).copied()) else {
                    self.toast(if self.dev.blocks.is_none() { Line::from_str("READING...") } else { sfmt!(40, "NO {} HERE", short) });
                    return;
                };
                if long {
                    self.q.push(Cmd::SetXY { block, y: !cur.y });
                    self.toast(sfmt!(40, "{} > {}", short, if cur.y { "X" } else { "Y" }));
                } else {
                    self.q.push(Cmd::SetBypass { block, engaged: !cur.engaged });
                    if let Some(b) = self.dev.blocks.as_mut().and_then(|l| l.find_mut(block)) { b.engaged = !cur.engaged; }
                    self.toast(sfmt!(40, "{} {}", self.profile.block_long(block), if cur.engaged { "OFF" } else { "ON" }));
                }
                if self.cfg.get(Key::KnobFocus) == 0 && self.ui.focus != Some(block) {
                    self.ui.focus = Some(block);
                    self.ui.knob_page = 0;
                }
            }
            Some(Sw::Scene(k)) => {
                let s = match (k, long) { (4, true) => 6, (5, true) => 7, _ => k };
                if s >= self.profile.scenes() || !self.require_link() { return; }
                self.q.push(Cmd::SelectScene(s));
                self.ui.scene_requested = Some(s);
                self.toast(sfmt!(40, "SCENE {}", s + 1));
            }
            Some(Sw::Tap) => {
                if long {
                    self.ui.tuner = !self.ui.tuner;
                    self.ui.toast = None;
                    if self.require_link() { self.q.push(Cmd::Tuner(self.ui.tuner)); }
                    if !self.ui.tuner { self.dev.tuner = None; }
                } else {
                    self.ui.tap_flash_until = now.wrapping_add(80);
                    if self.dev.link != Link::Down { self.q.push(Cmd::Tap); }
                    self.ui.tempo_read_at = Some(now.wrapping_add(700));
                }
            }
            Some(Sw::Preset(k)) => {
                let n = self.ui.view_bank * BANK_SIZE + k as u16;
                if n >= self.profile.presets() || !self.require_link() { return; }
                self.select_preset(n);
            }
            Some(Sw::BankDn) => self.move_bank(-1),
            Some(Sw::BankUp) => {
                if long {
                    self.ui.menu = Menu { open: true, ..Default::default() };
                    self.ui.tuner = false;
                } else {
                    self.move_bank(1);
                }
            }
            Some(Sw::Loop(k)) => {
                if !self.require_link() { return; }
                let b = [LoopBtn::Rec, LoopBtn::Play, LoopBtn::Dub, LoopBtn::Undo][k as usize];
                self.q.push(Cmd::Looper(b));
                self.ui.loop_flash_until = now.wrapping_add(250);
                if !self.dev.looper_seen { self.toast(Line::from_str("LOOPER: NO STATUS YET")); }
            }
            None => {}
        }
    }

    fn select_preset(&mut self, n: u16) {
        self.q.push(Cmd::SelectPreset(n));
        self.ui.preset_requested = Some((n, self.now));
        self.ui.bank_pending = false;
        self.ui.view_bank = n / BANK_SIZE;
    }

    fn move_bank(&mut self, d: i32) {
        let nb = ((self.profile.presets() + BANK_SIZE - 1) / BANK_SIZE) as i32;
        self.ui.view_bank = (self.ui.view_bank as i32 + d).rem_euclid(nb) as u16;
        if self.cfg.get(Key::BankMode) == 1 {
            if self.require_link() { self.select_preset(self.ui.view_bank * BANK_SIZE); }
        } else {
            self.ui.bank_pending = self.dev.preset.map_or(true, |p| p / BANK_SIZE != self.ui.view_bank);
        }
        let a = self.ui.view_bank * BANK_SIZE;
        self.toast(sfmt!(40, "BANK {:03} P{:03}-{:03}", self.ui.view_bank + 1, a, (a + 4).min(self.profile.presets() - 1)));
    }

    // ------------------------------------------------------------------ edit knobs

    /// (index of first editable param in dev.params, number of editable params) for `block`.
    fn editable_params(&self, block: u16) -> (usize, usize) {
        if self.dev.params_block != Some(block) { return (0, 0); }
        let n = self.dev.n_params as usize;
        let cnt = self.dev.params[..n].iter().filter(|p| self.profile.param_editable(block, p.param)).count();
        (0, cnt)
    }

    fn nth_editable(&self, block: u16, i: usize) -> Option<Param> {
        let n = self.dev.n_params as usize;
        self.dev.params[..n].iter().filter(|p| self.profile.param_editable(block, p.param)).nth(i).copied()
    }

    pub fn knob_block(&self) -> u16 {
        if self.cfg.get(Key::KnobFocus) == 1 { self.profile.amp_block() } else { self.ui.focus.unwrap_or(self.profile.amp_block()) }
    }

    /// The parameter knob `id` edits right now, if known.
    pub fn knob_param(&self, id: u8) -> Option<Param> {
        let b = self.knob_block();
        if self.dev.params_block != Some(b) { return None; }
        self.nth_editable(b, self.ui.knob_page as usize * 4 + id as usize)
    }

    fn knob_turn(&mut self, id: u8, delta: i8) {
        if !self.require_link() { return; }
        let block = self.knob_block();
        let present = self.dev.blocks.map_or(false, |l| l.find(block).is_some());
        if !present {
            self.toast(sfmt!(40, "NO {} HERE", self.profile.block_short(block)));
            return;
        }
        if self.dev.params_block != Some(block) || !self.dev.params_complete {
            if self.dev.params_block != Some(block) {
                self.dev.params_block = Some(block);
                self.dev.n_params = 0;
                self.dev.params_complete = false;
            }
            self.q.push(Cmd::ReadParams(block));
            self.toast(sfmt!(40, "READING {}", self.profile.block_long(block)));
            return;
        }
        let Some(p) = self.knob_param(id) else { self.toast(Line::from_str("NO PARAM ON THIS KNOB")); return };
        let step: i32 = [164, 655, 3277][self.cfg.get(Key::KnobStep).min(2) as usize]; // 0.25 %, 1 %, 5 % of full scale
        let v = (p.value as i32 + step * delta as i32).clamp(0, 65535) as u16;
        let mut np = p;
        np.value = v;
        self.dev.store_param(np);
        self.q.push(Cmd::SetParam { block, param: p.param, value: v });
        self.ui.overlay = Some((self.param_title(&np), (v >> 9) as u8, self.now.wrapping_add(1500)));
    }

    pub fn param_title(&self, p: &Param) -> Line {
        let short = self.profile.block_short(p.block);
        match self.profile.param_label(p.block, p.param) {
            Some(l) => sfmt!(40, "{} {} {}", short, l, TextDisp(&p.text)),
            None => sfmt!(40, "{} P{} {}", short, p.param, TextDisp(&p.text)),
        }
    }

    // ------------------------------------------------------------------ settings menu

    /// 0 = up/+, 1 = down/-, 2 = OK, 3 = back.
    fn menu_key(&mut self, k: u8) {
        let m = &mut self.ui.menu;
        let cat = &MENU[m.cat as usize];
        if m.editing {
            let key = cat.keys[m.item as usize];
            match k {
                0 => self.cfg.step(key, 1),
                1 => self.cfg.step(key, -1),
                2 => { m.editing = false; self.settings_dirty = true; }
                _ => { self.cfg.set(key, m.saved); m.editing = false; }
            }
            return;
        }
        match (m.depth, k) {
            (0, 0) => m.cat = (m.cat + MENU.len() as u8 - 1) % MENU.len() as u8,
            (0, 1) => m.cat = (m.cat + 1) % MENU.len() as u8,
            (0, 2) => { m.depth = 1; m.item = 0; }
            (0, _) => m.open = false,
            (_, 0) if !cat.keys.is_empty() => m.item = (m.item + cat.keys.len() as u8 - 1) % cat.keys.len() as u8,
            (_, 1) if !cat.keys.is_empty() => m.item = (m.item + 1) % cat.keys.len() as u8,
            (_, 2) if !cat.keys.is_empty() => { m.editing = true; m.saved = self.cfg.get(cat.keys[m.item as usize]); }
            (_, 3) => m.depth = 0,
            _ => {}
        }
    }

    // ------------------------------------------------------------------ helpers for render / leds

    pub fn held(&self, id: u8) -> bool { self.sw_down.get(id as usize).map_or(false, |d| d.is_some()) }

    pub fn block_state(&self, slot: u8) -> Option<Block> {
        let id = self.fx_slots[slot as usize];
        self.dev.blocks.and_then(|l| l.find(id).copied())
    }

    /// Beat flash: true for 90 ms after each tempo beat from the device (or a tap).
    pub fn beat_on(&self) -> bool {
        let b = self.dev.last_beat.map_or(false, |t| self.now.wrapping_sub(t) < 90);
        b || !reached(self.now, self.ui.tap_flash_until)
    }
}

struct TextDisp<'a>(&'a crate::text::Short);
impl core::fmt::Display for TextDisp<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for &c in self.0.as_bytes() { core::fmt::Write::write_char(f, c as char)?; }
        Ok(())
    }
}
