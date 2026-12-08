//! Axe-Fx II profile for `ctl-core`. Message formats come from MEASUREMENTS.md and PROTOCOL-NOTES.md
//! (all checked against a real Axe-Fx II Mark II, firmware 29.04, on 19 Nov 2026 unless marked otherwise).

#![no_std]

pub mod fake;

use axe_proto::axe::{self, func, Model, Msg, REQUEST_MAX};
use axe_proto::midi::Event;
use ctl_core::cmd::{Cmd, LoopBtn};
use ctl_core::device::{Block, BlockList, DevEvent, Device, LooperState, Param};
use ctl_core::profile::{MidiOut, Profile};
use ctl_core::settings::{Key, Settings};
use ctl_core::text::{Name, Short};

/// Functions not in axe-proto's list.
pub mod fx {
    pub const PARAMS_ALL: u8 = 0x01;
    pub const PARAM: u8 = 0x02;
    pub const XY: u8 = 0x11;
    pub const CPU: u8 = 0x13;
    pub const NAME_AT: u8 = 0x15;
    pub const EDITED: u8 = 0x2A;
    pub const TEMPO: u8 = 0x2F;
    pub const BULK_START: u8 = 0x32;
    pub const BULK_END: u8 = 0x33;
    pub const TUNER_MODE: u8 = 0x38;
    pub const LOAD_PRESET: u8 = 0x3C;
    pub const BYPASS_PARAM: u16 = 255;
}

pub const AMP1: u16 = 106;
/// Most common blocks in this Axe's presets (block scan, 19 Nov): CMP 178, DLY 231, DRV 113, CHO 106, PIT 90, WAH 75 presets.
pub const FX_SLOTS: [u16; 7] = [100, 133, 116, 112, 110, 124, 130];

pub struct AxeFx2 {
    pub model: Model,
}

impl Default for AxeFx2 {
    fn default() -> Self { AxeFx2 { model: Model::AxeFxII } }
}

fn lo_hi(v: u16) -> [u8; 2] { [(v & 0x7F) as u8, ((v >> 7) & 0x7F) as u8] }
fn hi_lo(v: u16) -> [u8; 2] { [((v >> 7) & 0x7F) as u8, (v & 0x7F) as u8] }

impl AxeFx2 {
    fn sx(&self, out: &mut MidiOut, function: u8, data: &[u8]) {
        let mut b = [0u8; REQUEST_MAX];
        let n = axe::build(self.model, function, data, &mut b);
        out.push(&b[..n]);
    }
    fn cc(out: &mut MidiOut, cfg: &Settings, cc: u8, v: u8) {
        out.push(&[0xB0 | cfg.channel(), cc & 0x7F, v & 0x7F]);
    }
    fn uses_pc(cfg: &Settings) -> bool { cfg.get(Key::PresetMethod) == 1 }
}

impl Profile for AxeFx2 {
    fn name(&self) -> &'static str { "AXE-FX II" }

    fn encode(&self, cmd: Cmd, cfg: &Settings, out: &mut MidiOut) {
        match cmd {
            Cmd::Hello => self.sx(out, func::FIRMWARE_VERSION, &[]),
            Cmd::ReadPreset => self.sx(out, func::PRESET_NUMBER, &[]),
            Cmd::ReadName => self.sx(out, func::PRESET_NAME, &[]),
            Cmd::ReadNameAt(i) => self.sx(out, fx::NAME_AT, &hi_lo(i)),
            Cmd::ReadBlocks => self.sx(out, func::PRESET_BLOCKS, &[]),
            Cmd::ReadScene => self.sx(out, func::SCENE, &[0x7F]),
            Cmd::ReadTempo => self.sx(out, fx::TEMPO, &[]),
            Cmd::ReadEdited => self.sx(out, fx::EDITED, &[]),
            Cmd::ReadParams(b) => self.sx(out, fx::PARAMS_ALL, &lo_hi(b)),
            Cmd::SelectPreset(n) => {
                if Self::uses_pc(cfg) {
                    // Program change: this Axe maps bank*128 + PC + 1 (off by one), set by PC OFFSET.
                    let v = n.saturating_sub(cfg.get(Key::PcOffset) as u16);
                    out.push(&[0xB0 | cfg.channel(), 0x00, (v >> 7) as u8 & 0x7F]);
                    out.push(&[0xC0 | cfg.channel(), (v & 0x7F) as u8]);
                } else {
                    self.sx(out, fx::LOAD_PRESET, &hi_lo(n));
                }
            }
            Cmd::SelectScene(s) => self.sx(out, func::SCENE, &[s & 7]),
            Cmd::SetBypass { block, engaged } => {
                // Param 255 is bypass: 0 = engaged, 1 = bypassed (confirmed 19 Nov with a block read after each).
                let [b0, b1] = lo_hi(block);
                self.sx(out, fx::PARAM, &[b0, b1, 0x7F, 0x01, if engaged { 0 } else { 1 }, 0, 0, 1]);
            }
            Cmd::SetXY { block, y } => {
                let [b0, b1] = lo_hi(block);
                self.sx(out, fx::XY, &[b0, b1, y as u8]);
            }
            Cmd::SetParam { block, param, value } => {
                let [b0, b1] = lo_hi(block);
                let [p0, p1] = lo_hi(param);
                let v = value as u32;
                self.sx(out, fx::PARAM, &[b0, b1, p0, p1, (v & 0x7F) as u8, ((v >> 7) & 0x7F) as u8, ((v >> 14) & 0x03) as u8, 1]);
            }
            Cmd::Tap => Self::cc(out, cfg, cfg.get(Key::TapCc), 127),
            Cmd::Tuner(on) => {
                Self::cc(out, cfg, cfg.get(Key::TunerCc), if on { 127 } else { 0 });
                if on { self.sx(out, fx::TUNER_MODE, &[0]); }
            }
            Cmd::Looper(b) => {
                let key = match b {
                    LoopBtn::Rec => Key::LoopRecCc,
                    LoopBtn::Play => Key::LoopPlayCc,
                    LoopBtn::Dub => Key::LoopDubCc,
                    LoopBtn::Undo => Key::LoopUndoCc,
                    LoopBtn::Once => Key::LoopOnceCc,
                    LoopBtn::Reverse => Key::LoopRevCc,
                    LoopBtn::Half => Key::LoopHalfCc,
                };
                // A press: 127 then 0 (reverse/half follow the value: >= 64 on).
                let cc = cfg.get(key);
                Self::cc(out, cfg, cc, 127);
                if !matches!(b, LoopBtn::Reverse | LoopBtn::Half) { Self::cc(out, cfg, cc, 0); }
            }
            Cmd::LooperNotify(on) => self.sx(out, func::LOOPER_STATUS, &[on as u8]),
            Cmd::Exp { id, value } => Self::cc(out, cfg, cfg.get(if id == 0 { Key::Exp1Cc } else { Key::Exp2Cc }), value),
        }
    }

    fn waits(&self, cmd: Cmd, cfg: &Settings) -> bool {
        match cmd {
            Cmd::Tap | Cmd::Tuner(_) | Cmd::Looper(_) | Cmd::Exp { .. } => false,
            Cmd::SelectPreset(_) => !Self::uses_pc(cfg),
            _ => true,
        }
    }

    fn timeout_ms(&self, cmd: Cmd) -> u32 {
        match cmd {
            // Preset load takes 115-150 ms before the ack.
            Cmd::SelectPreset(_) => 800,
            // ~100+ parameters for an amp: ~0.3 s over USB, ~1 s over DIN.
            Cmd::ReadParams(_) => 2500,
            _ => 400,
        }
    }

    fn gap_ms(&self, cmd: Cmd) -> u32 {
        match cmd {
            // Background name download: Axe-Edit's pace (~30 ms). On 19 Nov the Axe stopped accepting any
            // USB MIDI input after ~32 name requests sent 8 ms apart (it kept sending beats); cause not proven.
            Cmd::ReadNameAt(_) => 30,
            _ => ctl_core::controller::GAP_MS,
        }
    }

    fn decode(&mut self, ev: &Event) -> Option<DevEvent> {
        let Event::SysEx(sx) = ev else { return None };
        let d = axe::decode(sx).ok()?;
        Some(match d.msg {
            Msg::Firmware { major, minor } => DevEvent::Hello { major, minor },
            Msg::PresetNumber(n) => DevEvent::PresetNumber(n),
            Msg::PresetName(n) => DevEvent::PresetName(Name::from_device(n)),
            Msg::Blocks(_) => {
                let mut l = BlockList::default();
                for b in d.msg.blocks() {
                    l.push(Block { id: b.id as u16, engaged: b.engaged, y: !b.x });
                }
                DevEvent::Blocks(l)
            }
            Msg::Scene(s) => DevEvent::Scene(s),
            Msg::TempoBeat => DevEvent::Beat,
            // The Axe counts notes from A; ctl-core counts from C.
            Msg::Tuner { note, string, raw } => DevEvent::Tuner { note: (note + 9) % 12, string, raw },
            Msg::Looper { status, position } => DevEvent::Looper(LooperState {
                rec: status & 1 != 0, play: status & 2 != 0, once: status & 4 != 0, dub: status & 8 != 0,
                reverse: status & 16 != 0, half: status & 32 != 0, pos: axe::looper_position(position),
            }),
            Msg::FrontPanelChange => DevEvent::Changed,
            Msg::Multipurpose { function, code } => {
                if function == func::DISCONNECT { DevEvent::Bye } else { DevEvent::Ack { func: function, ok: code == 0 } }
            }
            Msg::Other { function, payload: p } => match function {
                fx::PARAM | fx::PARAMS_ALL if p.len() >= 7 => {
                    let text = if p.len() > 12 { Short::from_device(&p[12..]) } else { Short::new() };
                    DevEvent::Param(Param {
                        block: p[0] as u16 | (p[1] as u16) << 7,
                        param: p[2] as u16 | (p[3] as u16) << 7,
                        value: (p[4] as u32 | (p[5] as u32) << 7 | (p[6] as u32 & 3) << 14) as u16,
                        text,
                    })
                }
                fx::NAME_AT if p.len() >= 2 => DevEvent::NameAt { index: (p[0] as u16) << 7 | p[1] as u16, name: Name::from_device(&p[2..]) },
                fx::XY if p.len() >= 3 => DevEvent::XY { block: p[0] as u16 | (p[1] as u16) << 7, y: p[2] != 0 },
                fx::TEMPO if p.len() >= 2 => DevEvent::Tempo(p[0] as u16 | (p[1] as u16) << 7),
                fx::EDITED if !p.is_empty() => DevEvent::Edited(p[0] != 0),
                fx::CPU if !p.is_empty() => DevEvent::Cpu(p[0]),
                fx::BULK_START if p.len() >= 3 => DevEvent::BulkStart { func: p[0], count: p[1] as u16 | (p[2] as u16) << 7 },
                fx::BULK_END if !p.is_empty() => DevEvent::BulkEnd { func: p[0] },
                _ => DevEvent::Other,
            },
        })
    }

    fn completes(&self, cmd: Cmd, ev: &DevEvent) -> bool {
        match (cmd, ev) {
            (Cmd::Hello, DevEvent::Hello { .. }) => true,
            (Cmd::ReadPreset, DevEvent::PresetNumber(_)) => true,
            (Cmd::ReadName, DevEvent::PresetName(_)) => true,
            (Cmd::ReadNameAt(i), DevEvent::NameAt { index, .. }) => i == *index,
            (Cmd::ReadBlocks, DevEvent::Blocks(_)) => true,
            (Cmd::ReadScene, DevEvent::Scene(_)) => true,
            (Cmd::ReadTempo, DevEvent::Tempo(_)) => true,
            (Cmd::ReadEdited, DevEvent::Edited(_)) => true,
            (Cmd::ReadParams(_), DevEvent::BulkEnd { func }) => *func == fx::PARAMS_ALL,
            (Cmd::SelectPreset(_), DevEvent::Ack { func, .. }) => *func == fx::LOAD_PRESET,
            (Cmd::SelectScene(s), DevEvent::Scene(x)) => s == *x,
            (Cmd::SetBypass { block, .. }, DevEvent::Param(p)) => p.block == block && p.param == fx::BYPASS_PARAM,
            (Cmd::SetXY { block, .. }, DevEvent::XY { block: b, .. }) => block == *b,
            (Cmd::SetParam { block, param, .. }, DevEvent::Param(p)) => p.block == block && p.param == param,
            (Cmd::LooperNotify(_), DevEvent::Ack { func, .. }) => *func == func::LOOPER_STATUS,
            _ => false,
        }
    }

    fn link_up(&self, plan: &mut dyn FnMut(Cmd)) {
        for c in [Cmd::LooperNotify(true), Cmd::ReadPreset, Cmd::ReadName, Cmd::ReadBlocks, Cmd::ReadTempo, Cmd::ReadEdited] { plan(c); }
    }

    fn after_reply(&self, cmd: Cmd, _ev: &DevEvent, _dev: &Device, plan: &mut dyn FnMut(Cmd)) {
        match cmd {
            // The ack only comes once the preset has loaded, so these read the new preset. The scene comes free after 0x0E.
            Cmd::SelectPreset(_) => for c in [Cmd::ReadPreset, Cmd::ReadName, Cmd::ReadBlocks, Cmd::ReadTempo, Cmd::ReadEdited] { plan(c) },
            // Bypass states differ per scene; X/Y changes the block's parameters.
            Cmd::SelectScene(_) | Cmd::SetXY { .. } => { plan(Cmd::ReadBlocks); plan(Cmd::ReadEdited) }
            Cmd::SetBypass { .. } | Cmd::SetParam { .. } => plan(Cmd::ReadEdited),
            _ => {}
        }
    }

    fn after_push(&self, ev: &DevEvent, dev: &Device, plan: &mut dyn FnMut(Cmd)) {
        match ev {
            // Someone else changed the preset (front panel, Axe-Edit, a PC). 0x14 also arrives after our own 0x3C,
            // when we already have the name, so only read what's missing.
            DevEvent::PresetNumber(_) if dev.name.is_none() || dev.blocks.is_none() => {
                for c in [Cmd::ReadName, Cmd::ReadBlocks, Cmd::ReadTempo, Cmd::ReadEdited] { plan(c) }
            }
            // The same preset again: a reload from the front panel throws away edits, so bypass states and the
            // edited flag may have changed even though the number and name haven't. Two short reads.
            DevEvent::PresetNumber(_) => { plan(Cmd::ReadBlocks); plan(Cmd::ReadEdited) }
            // 0x21: a scene change, tap tempo or another change with no message of its own.
            DevEvent::Changed => for c in [Cmd::ReadScene, Cmd::ReadBlocks, Cmd::ReadTempo, Cmd::ReadEdited] { plan(c) },
            _ => {}
        }
    }

    fn presets(&self) -> u16 { if self.model == Model::AxeFxII { 384 } else { 768 } }
    fn scenes(&self) -> u8 { 8 }
    fn fx_slots(&self) -> [u16; 7] { FX_SLOTS }
    fn amp_block(&self) -> u16 { AMP1 }

    fn block_short(&self, id: u16) -> &'static str {
        const S: [&str; 71] = [
            "CMP", "CP2", "GEQ", "GQ2", "PEQ", "PQ2", "AMP", "AM2", "CAB", "CB2",
            "REV", "RV2", "DLY", "DL2", "MLT", "ML2", "CHO", "CH2", "FLG", "FL2",
            "ROT", "RT2", "PHA", "PH2", "WAH", "WH2", "FRM", "VOL", "TRM", "TR2",
            "PIT", "FIL", "FL2", "DRV", "DR2", "ENH", "LOP", "MIX", "MX2", "GTE",
            "OUT", "CTL", "SND", "RTN", "SYN", "SY2", "VOC", "MTD", "XO1", "XO2",
            "GEX", "GX2", "RNG", "PT2", "MBC", "MB2", "QCH", "QC2", "RES", "RS2",
            "GQ3", "GQ4", "PQ3", "PQ4", "FL3", "FL4", "VL2", "VL3", "VL4", "LPR",
            "TMA",
        ];
        if (100..=170).contains(&id) { S[(id - 100) as usize] } else { "???" }
    }

    fn block_long(&self, id: u16) -> &'static str {
        if id <= 255 { axe::block_name(id as u8).unwrap_or("BLOCK") } else { "BLOCK" }
    }

    fn param_label(&self, block: u16, param: u16) -> Option<&'static str> {
        // Drive 1/2: read back as T808 OD / 4.13 / 10.00 / 3.23 / 100 % (19 Nov). Labels inferred from that order.
        match (block, param) {
            (133 | 134, 0) => Some("TYPE"),
            (133 | 134, 1) => Some("DRIVE"),
            (133 | 134, 2) => Some("TONE"),
            (133 | 134, 3) => Some("LEVEL"),
            (133 | 134, 4) => Some("MIX"),
            (106 | 107, 0) => Some("TYPE"),
            (_, 255) => Some("BYPASS"),
            _ => None,
        }
    }

    fn param_editable(&self, _block: u16, param: u16) -> bool { param != 0 && param != fx::BYPASS_PARAM }
}
