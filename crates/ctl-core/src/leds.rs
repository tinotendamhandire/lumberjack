//! LED colours per switch. RGB here; `to_bicolour` maps them for a red/green LED build.

use crate::controller::Controller;
use crate::device::Link;
use crate::hw::{self, Sw, BANK_SIZE, N_SWITCHES};
use crate::profile::Profile;
use crate::settings::Key;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const OFF: Rgb = Rgb(0, 0, 0);
    pub fn scale(self, num: u32, den: u32) -> Rgb {
        Rgb((self.0 as u32 * num / den) as u8, (self.1 as u32 * num / den) as u8, (self.2 as u32 * num / den) as u8)
    }
}

/// FX switch colours, left to right (CMP, DRV, CHO, DLY, REV, WAH, PIT).
pub const FX_COLORS: [Rgb; 7] = [
    Rgb(54, 197, 240), Rgb(255, 122, 26), Rgb(180, 92, 255), Rgb(54, 224, 122), Rgb(61, 123, 255), Rgb(255, 210, 26), Rgb(255, 61, 154),
];
const RED: Rgb = Rgb(255, 42, 26);
const GREEN: Rgb = Rgb(54, 224, 122);
const AMBER: Rgb = Rgb(255, 170, 30);
const WARM: Rgb = Rgb(255, 236, 200);
const WHITE: Rgb = Rgb(255, 255, 255);

/// Map an RGB colour to what a red/green bicolour LED can show (red, green, or both = amber).
pub fn to_bicolour(c: Rgb) -> Rgb {
    if c == Rgb::OFF { return c; }
    let lvl = c.0.max(c.1).max(c.2) as u32;
    let r = c.0 as u32 + c.2 as u32 / 2;
    let g = c.1 as u32 + c.2 as u32 / 3;
    let (rr, gg) = if r > g * 2 { (lvl, 0) } else if g > r * 2 { (0, lvl) } else { (lvl, lvl * 2 / 3) };
    Rgb(rr as u8, gg as u8, 0)
}

impl<P: Profile> Controller<P> {
    /// Colour of every switch LED right now (brightness setting applied; "off" = dim tint where it helps).
    pub fn leds(&self) -> [Rgb; N_SWITCHES] {
        let now = self.now;
        let mut out = [Rgb::OFF; N_SWITCHES];
        let lvl = [35u32, 50, 68, 84, 100][self.cfg.get(Key::LedBright).min(4) as usize];
        let on = |c: Rgb| c.scale(lvl, 100);
        let dim = |c: Rgb| c.scale(lvl * 18, 10_000);
        let blink = (now / 250) % 2 == 0;

        if self.ui.menu.open {
            for id in 0..N_SWITCHES as u8 {
                if matches!(hw::classify(id), Some(Sw::Preset(k)) if k < 4) || hw::classify(id) == Some(Sw::BankDn) {
                    out[id as usize] = on(WHITE);
                }
            }
            return out;
        }
        if self.dev.link == Link::Down {
            out[hw::SW_TAP as usize] = if (now / 600) % 2 == 0 { dim(RED) } else { Rgb::OFF };
            return out;
        }

        let needle = self.ui.tuner && self.cfg.get(Key::LedTunerNeedle) == 0;
        for id in 0..N_SWITCHES as u8 {
            let c = match hw::classify(id) {
                Some(Sw::Fx(k)) if needle => match self.dev.tuner {
                    Some((_, _, raw, _)) => {
                        let off = raw as i32 - 63;
                        if off.abs() <= 1 { on(GREEN) } else {
                            let pos = ((off.clamp(-21, 21) + 21) * 6 / 42) as u8;
                            if pos == k { on(if k == 3 { GREEN } else { RED }) } else { Rgb::OFF }
                        }
                    }
                    None => Rgb::OFF,
                },
                Some(Sw::Fx(k)) => match self.block_state(k) {
                    Some(b) => {
                        let base = if b.y { FX_COLORS[k as usize] } else { FX_COLORS[k as usize] };
                        let base = if b.y { Rgb(base.0.saturating_add(90), base.1.saturating_add(90), base.2.saturating_add(90)) } else { base };
                        if b.engaged { on(base) } else { dim(base) }
                    }
                    None => Rgb::OFF,
                },
                Some(Sw::Scene(k)) => {
                    let cur = self.ui.scene_requested.or(self.dev.scene);
                    let lit = cur == Some(k) || (k == 4 && cur == Some(6)) || (k == 5 && cur == Some(7));
                    if lit { on(WARM) } else { Rgb::OFF }
                }
                Some(Sw::Tap) => if self.ui.tuner { on(WHITE) } else if self.beat_on() { on(RED) } else { Rgb::OFF },
                Some(Sw::Preset(k)) => {
                    let n = self.ui.view_bank * BANK_SIZE + k as u16;
                    let cur = self.ui.preset_requested.map(|(p, _)| p).or(self.dev.preset);
                    if self.ui.bank_pending { if blink { dim(GREEN) } else { Rgb::OFF } }
                    else if cur == Some(n) { on(GREEN) } else { Rgb::OFF }
                }
                Some(Sw::BankDn) | Some(Sw::BankUp) => if self.held(id) { on(RED) } else { Rgb::OFF },
                Some(Sw::Loop(k)) => {
                    let l = self.dev.looper;
                    match k {
                        0 => if l.rec { if blink { on(RED) } else { Rgb::OFF } } else if l.dub { on(RED) } else { Rgb::OFF },
                        1 => if l.play || l.dub { on(GREEN) } else { Rgb::OFF },
                        2 => if l.dub { on(AMBER) } else { Rgb::OFF },
                        _ => if !crate::controller::reached(now, self.ui.loop_flash_until) || l.reverse { on(WHITE) } else { Rgb::OFF },
                    }
                }
                None => Rgb::OFF,
            };
            out[id as usize] = c;
        }
        out
    }
}
