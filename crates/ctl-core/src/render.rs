//! Draws the 240×64 LCD from the controller's state. Same code on the pedal and in the simulator.

use crate::controller::Controller;
use crate::device::Link;
use crate::fb::{Frame, H, W};
use crate::hw::BANK_SIZE;
use crate::profile::Profile;
use crate::settings::{Key, Kind, Settings, MENU};
use crate::text::Line;

const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

impl<P: Profile> Controller<P> {
    pub fn render(&self, fb: &mut Frame) {
        fb.clear();
        if self.ui.menu.open {
            self.draw_menu(fb);
            return;
        }
        if self.ui.tuner {
            self.draw_tuner(fb);
        } else {
            self.draw_main(fb);
        }
        self.draw_overlays(fb);
    }

    fn draw_main(&self, fb: &mut Frame) {
        let now = self.now;
        let d = &self.dev;
        let blink = (now / 300) % 2 == 0;

        // Header: bank + preset number, edited mark, tempo / link state.
        let shown = self.ui.preset_requested.map(|(p, _)| p).or(d.preset);
        let hdr = match shown {
            Some(p) => sfmt!(40, "BANK {:03} P{:03}{}", p / BANK_SIZE + 1, p, if d.edited == Some(true) { "*" } else { "" }),
            None => Line::from_str("BANK --- P---"),
        };
        fb.text(0, 0, hdr.as_bytes(), 1, true);
        let right = match d.link {
            // Beats still arriving but no answers: the Axe is sending but not listening (seen 19 Nov).
            Link::Down if d.last_beat.map_or(false, |t| now.wrapping_sub(t) < 2000) => if blink { Line::from_str("AXE NOT ANSWERING") } else { Line::new() },
            Link::Down => if blink { Line::from_str("NO AXE LINK") } else { Line::new() },
            Link::Syncing => Line::from_str("SYNCING"),
            Link::Up => match d.bpm { Some(b) => sfmt!(40, "{} BPM", b), None => Line::from_str("--- BPM") },
        };
        fb.text_r(W, 0, right.as_bytes(), 1, true);
        if d.link == Link::Up && self.beat_on() { fb.rect(W - Frame::text_w(right.as_bytes(), 1) - 6, 2, 3, 3, true); }
        fb.rect(0, 9, W, 1, true);

        // Preset name: big if it fits, else small, else scrolling.
        let name = match (self.ui.preset_requested, d.name) {
            (Some((p, _)), _) => d.names.get(p as usize).copied().flatten().unwrap_or_default(),
            (None, Some(n)) => n,
            (None, None) => crate::text::Name::from_str(if d.link == Link::Down { "WAITING FOR AXE" } else { "..." }),
        };
        let nb = name.as_bytes();
        let size = self.cfg.get(Key::NameSize);
        let big_fits = Frame::text_w(nb, 2) <= W;
        let scale = match size { 1 => 2, 2 => 1, _ => if big_fits { 2 } else { 1 } };
        let y = if scale == 2 { 13 } else { 17 };
        let w = Frame::text_w(nb, scale);
        if w <= W {
            fb.text(0, y, nb, scale, true);
        } else {
            let span = w + 40;
            let off = ((now / 25) as i32) % span;
            fb.text(-off, y, nb, scale, true);
            fb.text(-off + span, y, nb, scale, true);
        }

        // Scene line, with looper state or the pending bank on the right.
        let scene = match (self.ui.scene_requested, d.scene) {
            (Some(s), _) | (None, Some(s)) => sfmt!(40, "SCENE {}", s + 1),
            _ => Line::from_str("SCENE -"),
        };
        fb.text(0, 31, scene.as_bytes(), 1, true);
        let l = d.looper;
        if d.looper_seen && (l.rec || l.play || l.dub) {
            let lbl = if l.rec { "REC" } else if l.dub { "DUB" } else { "PLAY" };
            let bx = W - 56;
            fb.text_r(bx - 4, 31, lbl.as_bytes(), 1, true);
            fb.outline(bx, 30, 56, 9, true);
            if let Some(p) = l.pos { fb.rect(bx + 2, 32, (52 * p as i32) / 100, 5, true); }
        }

        if self.ui.bank_pending {
            self.draw_bank_list(fb);
            return;
        }

        // FX chips: filled = on, outline = off, missing = not in this preset. A tick on top = Y.
        let slot = W / 7;
        for k in 0..7u8 {
            let id = self.fx_slots[k as usize];
            let Some(b) = self.block_state(k) else { continue };
            let s = self.profile.block_short(id).as_bytes();
            let cw = Frame::text_w(s, 1) + 6;
            let x = k as i32 * slot + (slot - cw) / 2;
            let yy = 42;
            if b.engaged {
                fb.rect(x, yy, cw, 11, true);
                fb.text(x + 3, yy + 2, s, 1, false);
            } else {
                fb.outline(x, yy, cw, 11, true);
                fb.text(x + 3, yy + 2, s, 1, true);
            }
            if b.y { fb.rect(x + cw - 4, yy - 3, 4, 2, true); }
        }

        // Status line: what the knobs edit, names download.
        let kb = self.knob_block();
        let left = sfmt!(40, "KNOBS:{} {}", self.profile.block_short(kb), self.ui.knob_page + 1);
        fb.text(0, 57, left.as_bytes(), 1, true);
        let pr = self.profile.presets();
        let st = if d.link == Link::Up && d.names_known < pr {
            sfmt!(40, "NAMES {}/{}", d.names_known, pr)
        } else if let Some((maj, min)) = d.fw {
            sfmt!(40, "{} FW {}.{:02}", self.profile.name(), maj, min)
        } else {
            Line::from_str(self.profile.name())
        };
        fb.text_r(W, 57, st.as_bytes(), 1, true);
    }

    /// BANK -/+ in WAIT mode: list the 5 presets of the bank being browsed.
    fn draw_bank_list(&self, fb: &mut Frame) {
        let blink = (self.now / 300) % 2 == 0;
        let b = self.ui.view_bank;
        let tag = sfmt!(40, "BANK {:03}?", b + 1);
        let tw = Frame::text_w(tag.as_bytes(), 1);
        if blink {
            fb.rect(W - tw - 4, 30, tw + 4, 9, true);
            fb.text(W - tw - 2, 31, tag.as_bytes(), 1, false);
        } else {
            fb.text(W - tw - 2, 31, tag.as_bytes(), 1, true);
        }
        fb.rect(0, 39, W, 1, true);
        for k in 0..BANK_SIZE {
            let n = b * BANK_SIZE + k;
            if n >= self.profile.presets() { break; }
            let (col, row) = ((k % 2) as i32, (k / 2) as i32);
            let x = col * 120;
            let y = 41 + row * 8;
            let nm = self.dev.names.get(n as usize).copied().flatten();
            let mut line = sfmt!(40, "{} ", k + 1);
            match nm { Some(nm) => for &c in nm.as_bytes().iter().take(17) { line.push(c) }, None => line.push_str("...") }
            fb.text(x, y, line.as_bytes(), 1, true);
        }
    }

    fn draw_tuner(&self, fb: &mut Frame) {
        let refa = Settings::show(&self.cfg, Key::TunerRef);
        fb.text(0, 0, sfmt!(40, "TUNER A={}", RefDisp(&refa)).as_bytes(), 1, true);
        let Some((note, string, raw, _)) = self.dev.tuner else {
            fb.text_c(24, b"PLAY A NOTE", 2, true);
            return;
        };
        let off = raw as i32 - 63;
        let n = NOTES[(note % 12) as usize];
        fb.text_c(4, n.as_bytes(), 4, true);
        fb.text_r(W, 0, sfmt!(40, "STRING {}  {}{}", string + 1, if off > 0 { "+" } else { "" }, off).as_bytes(), 1, true);
        let bar_y = H - 16;
        if off.abs() <= 1 {
            fb.rect(0, bar_y - 2, W, 16, true);
            fb.text_c(bar_y + 2, b"IN TUNE", 1, false);
            return;
        }
        for i in 0..=10 {
            let x = i * (W - 1) / 10;
            if i == 5 { fb.rect(x, bar_y - 2, 1, 14, true) } else { fb.rect(x, bar_y + 2, 1, 8, true) }
        }
        fb.rect(0, bar_y + 5, W, 1, true);
        let x = ((off.clamp(-32, 32) + 32) * (W - 6)) / 64;
        fb.rect(x, bar_y - 2, 6, 14, true);
        if off < 0 { fb.text(0, bar_y - 12, b"<< FLAT", 1, true); } else { fb.text_r(W, bar_y - 12, b"SHARP >>", 1, true) }
    }

    fn draw_menu(&self, fb: &mut Frame) {
        let m = self.ui.menu;
        let cat = &MENU[m.cat as usize];
        let (crumb, cnt) = if m.depth == 0 {
            (Line::from_str("SETTINGS"), sfmt!(40, "{}/{}", m.cat + 1, MENU.len()))
        } else {
            (sfmt!(40, "SETTINGS>{}", cat.label), sfmt!(40, "{}/{}", if cat.keys.is_empty() { 0 } else { m.item + 1 }, cat.keys.len()))
        };
        fb.rect(0, 0, W, 10, true);
        fb.text(2, 1, crumb.as_bytes(), 1, false);
        fb.text_r(W - 2, 1, cnt.as_bytes(), 1, false);

        let row = |fb: &mut Frame, r: i32, label: &[u8], val: &[u8], sel: bool, editing: bool| {
            let y = 13 + r * 10;
            if sel {
                fb.rect(0, y - 1, W, 9, true);
                fb.text(6, y, label, 1, false);
                if editing {
                    let w = Frame::text_w(val, 1) + 12;
                    fb.rect(W - w - 2, y - 1, w, 9, false);
                    fb.text_r(W - 4, y, b">", 1, true);
                    fb.text_r(W - 10, y, val, 1, true);
                    fb.text(W - w + 1, y, b"<", 1, true);
                } else {
                    fb.text_r(W - 2, y, val, 1, false);
                }
            } else {
                fb.text(6, y, label, 1, true);
                fb.text_r(W - 2, y, val, 1, true);
            }
        };

        if m.depth == 0 {
            let start = (m.cat as i32 - 3).max(0).min(MENU.len() as i32 - 4);
            for r in 0..4 {
                let i = (start + r) as usize;
                row(fb, r, MENU[i].label.as_bytes(), b">", i == m.cat as usize, false);
            }
        } else if cat.keys.is_empty() {
            // ABOUT
            let d = &self.dev;
            let fw = match d.fw { Some((a, b)) => sfmt!(40, "{}.{:02}", a, b), None => Line::from_str("-") };
            let link = match d.link { Link::Down => "DOWN", Link::Syncing => "SYNCING", Link::Up => "OK" };
            row(fb, 0, b"FIRMWARE", b"0.2 DRAFT", false, false);
            row(fb, 1, b"DEVICE", self.profile.name().as_bytes(), false, false);
            row(fb, 2, b"DEVICE FW", fw.as_bytes(), false, false);
            row(fb, 3, b"LINK", sfmt!(40, "{} T/O {}", link, self.stats.timeouts).as_bytes(), false, false);
        } else {
            let n = cat.keys.len() as i32;
            let start = (m.item as i32 - 3).max(0).min((n - 4).max(0));
            for r in 0..4.min(n) {
                let i = (start + r) as usize;
                let k = cat.keys[i];
                let def = Settings::def(k);
                let mut val = self.cfg.show(k);
                if let Kind::Range { .. } = def.kind { if def.label.ends_with("CC") { val = sfmt!(16, "CC {}", RefDisp(&val)); } }
                row(fb, r, def.label.as_bytes(), val.as_bytes(), i == m.item as usize, m.editing && i == m.item as usize);
            }
        }
        let help: &[u8] = if m.editing { b"1:+  2:-  3:OK  4:CANCEL" } else { b"1:UP 2:DN 3:OK 4:BACK B-:EXIT" };
        fb.text(0, H - 8, help, 1, true);
    }

    fn draw_overlays(&self, fb: &mut Frame) {
        let now = self.now;
        if let Some((label, v, until)) = self.ui.overlay {
            if !crate::controller::reached(now, until) {
                let y = H - 13;
                fb.rect(0, y - 2, W, 15, false);
                fb.rect(0, y - 2, W, 1, true);
                let x = fb.text(0, y + 1, label.as_bytes(), 1, true) + 2;
                let bw = (W - x - 1).max(20);
                fb.outline(x, y, bw, 10, true);
                fb.rect(x + 2, y + 2, ((bw - 4) * v as i32) / 127, 6, true);
            }
        }
        if let Some((t, until)) = self.ui.toast {
            if !crate::controller::reached(now, until) {
                let s = t.as_bytes();
                let scale = if Frame::text_w(s, 2) + 16 <= W { 2 } else { 1 };
                let w = Frame::text_w(s, scale) + 12;
                let h = 7 * scale + 10;
                let x = (W - w) / 2;
                let y = (H - h) / 2;
                fb.rect(x - 2, y - 2, w + 4, h + 4, false);
                fb.rect(x, y, w, h, true);
                fb.text(x + 6, y + 5, s, scale, false);
            }
        }
    }
}

struct RefDisp<'a>(&'a crate::text::Short);
impl core::fmt::Display for RefDisp<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for &c in self.0.as_bytes() { core::fmt::Write::write_char(f, c as char)?; }
        Ok(())
    }
}
