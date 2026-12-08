//! A fake Axe-Fx II: answers the requests the profile sends, the way the real one did on 19 Nov
//! (load delay ~140 ms, stream only after 0x08, unrequested SCENE after 0x0E, 0x21 after scene changes).
//! Used by the tests and by the simulator's demo mode. No allocation.

use axe_proto::axe::{self, func, Model, REQUEST_MAX};
use axe_proto::midi::{Event, Parser};

use crate::fx;

const OUTBOX: usize = 96;
const MSG: usize = 220;
const MAX_FAKE_BLOCKS: usize = 12;

#[derive(Clone, Copy)]
struct Pending {
    due: u32,
    len: u8,
    buf: [u8; MSG],
}

#[derive(Clone, Copy, Default)]
struct FBlock {
    id: u16,
    engaged: bool,
    y: bool,
}

pub struct FakeAxe {
    pub preset: u16,
    pub scene: u8,
    pub stream: bool,
    pub bpm: u16,
    pub edited: bool,
    pub tuner: bool,
    pub looper_notify: bool,
    names: Option<&'static [&'static str]>,
    blocks: [FBlock; MAX_FAKE_BLOCKS],
    n_blocks: usize,
    params: [[u16; 24]; MAX_FAKE_BLOCKS],
    out: [Pending; OUTBOX],
    n_out: usize,
    parser: Parser,
    next_beat: u32,
    next_tuner: u32,
    next_looper: u32,
    taps: [u32; 2],
    pub load_ms: u32,
    /// Every request the fake has received (function bytes), for tests.
    pub seen: [u8; 64],
    pub n_seen: usize,
}

fn hash(a: u32) -> u32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^ (x >> 12)
}

impl FakeAxe {
    pub fn new(names: Option<&'static [&'static str]>) -> Self {
        let mut f = FakeAxe {
            preset: 273, scene: 0, stream: false, bpm: 120, edited: false, tuner: false, looper_notify: false,
            names, blocks: [FBlock::default(); MAX_FAKE_BLOCKS], n_blocks: 0, params: [[0; 24]; MAX_FAKE_BLOCKS],
            out: [Pending { due: 0, len: 0, buf: [0; MSG] }; OUTBOX], n_out: 0, parser: Parser::new(),
            next_beat: 0, next_tuner: 0, next_looper: 0, taps: [0; 2], load_ms: 140, seen: [0; 64], n_seen: 0,
        };
        f.load(273);
        f
    }

    fn load(&mut self, n: u16) {
        self.preset = n;
        self.scene = 0;
        self.edited = false;
        self.bpm = 90 + (hash(n as u32) % 90) as u16;
        self.n_blocks = 0;
        let add = |f: &mut Self, id: u16| {
            if f.n_blocks < MAX_FAKE_BLOCKS {
                let i = f.n_blocks;
                f.blocks[i] = FBlock { id, engaged: true, y: false };
                for (k, p) in f.params[i].iter_mut().enumerate() { *p = (hash(id as u32 * 31 + k as u32 + n as u32) % 65536) as u16; }
                f.n_blocks += 1;
            }
        };
        add(self, crate::AMP1);
        add(self, 108); // Cab 1
        for (k, &id) in crate::FX_SLOTS.iter().enumerate() {
            if hash(n as u32 * 7 + k as u32) % 100 < 55 { add(self, id); }
        }
        if n == 21 { add(self, 169); } // the Looper preset
        self.apply_scene();
    }

    fn apply_scene(&mut self) {
        for i in 0..self.n_blocks {
            let id = self.blocks[i].id;
            self.blocks[i].engaged = id == crate::AMP1 || id == 108 || hash(id as u32 * 13 + self.scene as u32 * 101 + self.preset as u32) % 100 < 60;
        }
    }

    pub fn name_of(&self, n: u16) -> [u8; 32] {
        let mut b = [b' '; 32];
        match self.names.and_then(|t| t.get(n as usize)) {
            Some(s) => for (i, c) in s.bytes().take(32).enumerate() { b[i] = c },
            None => {
                const W: [&str; 12] = ["PLEXI", "CLEAN", "RHYTHM", "LEAD", "FUZZ", "AMBIENT", "CRUNCH", "DOOM", "PUNK", "SURF", "VERB", "OCTAVE"];
                let a = W[(hash(n as u32) % 12) as usize];
                let c = W[(hash(n as u32 + 999) % 12) as usize];
                let mut i = 0;
                for ch in a.bytes().chain(*b" ").chain(c.bytes()) { b[i] = ch; i += 1; }
            }
        }
        b
    }

    fn queue(&mut self, due: u32, bytes: &[u8]) {
        if self.n_out == OUTBOX || bytes.len() > MSG { return; }
        let mut p = Pending { due, len: bytes.len() as u8, buf: [0; MSG] };
        p.buf[..bytes.len()].copy_from_slice(bytes);
        self.out[self.n_out] = p;
        self.n_out += 1;
    }

    fn reply(&mut self, due: u32, function: u8, data: &[u8]) {
        let mut b = [0u8; REQUEST_MAX + 64];
        // axe::build caps at REQUEST_MAX; long replies are built by hand.
        b[0] = 0xF0;
        b[1..4].copy_from_slice(&axe::MANUFACTURER_ID);
        b[4] = Model::AxeFxII as u8;
        b[5] = function;
        b[6..6 + data.len()].copy_from_slice(data);
        let n = 6 + data.len();
        b[n] = axe::checksum(&b[..n]);
        b[n + 1] = 0xF7;
        self.queue(due, &b[..n + 2]);
    }

    /// Messages without a checksum (0x0E, 0x10, 0x0D).
    fn reply_nocs(&mut self, due: u32, function: u8, data: &[u8]) {
        let mut b = [0u8; MSG];
        b[0] = 0xF0;
        b[1..4].copy_from_slice(&axe::MANUFACTURER_ID);
        b[4] = Model::AxeFxII as u8;
        b[5] = function;
        b[6..6 + data.len()].copy_from_slice(data);
        b[6 + data.len()] = 0xF7;
        self.queue(due, &b[..7 + data.len()]);
    }

    fn ack(&mut self, due: u32, function: u8) { self.reply(due, func::MULTIPURPOSE_RESPONSE, &[function, 0]); }

    fn blocks_msg(&mut self, due: u32) {
        let mut d = [0u8; MAX_FAKE_BLOCKS * 5];
        for i in 0..self.n_blocks {
            let b = self.blocks[i];
            let cc = 37 + (b.id as u32 - 100) as u32 % 60;
            let v: u32 = (b.engaged as u32) | ((!b.y) as u32) << 1 | cc << 8 | 0 << 16 | (b.id as u32) << 24;
            for k in 0..5 { d[i * 5 + k] = ((v >> (7 * k)) & 0x7F) as u8; }
        }
        let n = self.n_blocks * 5;
        self.reply_nocs(due, func::PRESET_BLOCKS, &d[..n]);
        self.reply(due, func::SCENE, &[self.scene]);
    }

    fn param_msg(&mut self, due: u32, function: u8, bi: usize, param: u16) {
        let id = self.blocks[bi].id;
        let v: u16 = if param == fx::BYPASS_PARAM { (!self.blocks[bi].engaged) as u16 } else { self.params[bi][param as usize % 24] };
        let mut d = [0u8; 32];
        d[0] = (id & 0x7F) as u8;
        d[1] = (id >> 7) as u8;
        d[2] = (param & 0x7F) as u8;
        d[3] = (param >> 7) as u8;
        d[4] = (v & 0x7F) as u8;
        d[5] = ((v >> 7) & 0x7F) as u8;
        d[6] = (v >> 14) as u8;
        let mut n = 12;
        if param != fx::BYPASS_PARAM {
            let milli = v as u32 * 10_000 / 65535; // 0..10.000 like a knob, two decimals
            let txt = [b'0' + (milli / 1000 % 10) as u8, b'.', b'0' + (milli / 100 % 10) as u8, b'0' + (milli / 10 % 10) as u8];
            if milli >= 10_000 { d[n..n + 5].copy_from_slice(b"10.00"); n += 5; } else { d[n..n + 4].copy_from_slice(&txt); n += 4; }
            d[n] = 0;
            n += 1;
        } else {
            n = 13;
        }
        self.reply(due, function, &d[..n]);
    }

    fn find(&self, id: u16) -> Option<usize> { (0..self.n_blocks).find(|&i| self.blocks[i].id == id) }

    /// Bytes from the controller.
    pub fn receive(&mut self, now: u32, bytes: &[u8]) {
        for &b in bytes {
            let mut msg = [0u8; 64];
            let mut len = 0;
            let mut chan: Option<(u8, u8, u8)> = None;
            match self.parser.feed(b) {
                Some(Event::SysEx(sx)) => { len = sx.len().min(64); msg[..len].copy_from_slice(&sx[..len]); }
                Some(Event::Channel { status, data1, data2 }) => chan = Some((status, data1, data2)),
                _ => {}
            }
            if len > 7 { self.request(now, &msg[..len]); }
            if let Some((st, d1, d2)) = chan { self.channel(now, st, d1, d2); }
        }
    }

    fn channel(&mut self, now: u32, st: u8, d1: u8, d2: u8) {
        match (st & 0xF0, d1) {
            (0xB0, 14) if d2 >= 64 => {
                let gap = now.wrapping_sub(self.taps[1]);
                self.taps = [self.taps[1], now];
                if (200..2000).contains(&gap) {
                    self.bpm = (60_000 / gap) as u16;
                    self.edited = true;
                    if self.stream { self.reply(now + 30, func::FRONT_PANEL_CHANGE, &[]); }
                }
            }
            (0xB0, 15) => self.tuner = d2 >= 64,
            _ => {}
        }
    }

    fn request(&mut self, now: u32, sx: &[u8]) {
        let f = sx[5];
        if self.n_seen < self.seen.len() { self.seen[self.n_seen] = f; self.n_seen += 1; }
        let data = &sx[6..sx.len() - 2];
        let t = now + 3;
        match f {
            func::FIRMWARE_VERSION => {
                self.stream = true;
                self.reply(t, f, &[0x1D, 0x04, 1, 1, 1, 0]);
            }
            func::DISCONNECT => { self.stream = false; self.ack(t, f); }
            func::PRESET_NUMBER => { let p = self.preset; self.reply(t, f, &[(p >> 7) as u8, (p & 0x7F) as u8]); }
            func::PRESET_NAME => {
                let mut d = [0u8; 33];
                d[..32].copy_from_slice(&self.name_of(self.preset));
                self.reply(t, f, &d);
            }
            fx::NAME_AT if data.len() >= 2 => {
                let i = (data[0] as u16) << 7 | data[1] as u16;
                let mut d = [0u8; 34];
                d[0] = data[0];
                d[1] = data[1];
                d[2..].copy_from_slice(&self.name_of(i));
                self.reply(t, f, &d);
            }
            func::PRESET_BLOCKS => self.blocks_msg(t),
            func::SCENE if !data.is_empty() => {
                if data[0] != 0x7F {
                    self.scene = data[0] & 7;
                    self.apply_scene();
                    if self.stream { self.reply(t + 400, func::FRONT_PANEL_CHANGE, &[]); }
                }
                let s = self.scene;
                self.reply(t, func::SCENE, &[s]);
            }
            fx::TEMPO => { let b = self.bpm; self.reply(t, f, &[(b & 0x7F) as u8, (b >> 7) as u8]); }
            fx::EDITED => { let e = self.edited as u8; self.reply(t, f, &[e]); }
            fx::LOAD_PRESET if data.len() >= 2 => {
                let n = (data[0] as u16) << 7 | data[1] as u16;
                self.load(n.min(383));
                let due = now + self.load_ms;
                self.ack(due, f);
                if self.stream {
                    let p = self.preset;
                    self.reply(due + 200, func::PRESET_NUMBER, &[(p >> 7) as u8, (p & 0x7F) as u8]);
                }
            }
            fx::PARAM if data.len() >= 8 => {
                let id = data[0] as u16 | (data[1] as u16) << 7;
                let param = data[2] as u16 | (data[3] as u16) << 7;
                let v = data[4] as u16 | (data[5] as u16) << 7 | (data[6] as u16 & 3) << 14;
                if let Some(bi) = self.find(id) {
                    if data[7] == 1 {
                        if param == fx::BYPASS_PARAM { self.blocks[bi].engaged = v == 0 } else { self.params[bi][param as usize % 24] = v }
                        self.edited = true;
                    }
                    self.param_msg(t, f, bi, param);
                }
            }
            fx::PARAMS_ALL if data.len() >= 2 => {
                let id = data[0] as u16 | (data[1] as u16) << 7;
                if let Some(bi) = self.find(id) {
                    let n: u16 = if id == crate::AMP1 { 20 } else { 10 };
                    self.reply(t, fx::BULK_START, &[fx::PARAMS_ALL, n as u8, 0]);
                    for p in 0..n { self.param_msg(t, fx::PARAMS_ALL, bi, p); }
                    self.reply(t, fx::BULK_END, &[fx::PARAMS_ALL]);
                }
            }
            fx::XY if data.len() >= 3 => {
                let id = data[0] as u16 | (data[1] as u16) << 7;
                if let Some(bi) = self.find(id) { self.blocks[bi].y = data[2] != 0; }
                self.reply(t, f, &data[..3]);
            }
            func::LOOPER_STATUS if !data.is_empty() => { self.looper_notify = data[0] != 0; self.ack(t, f); }
            fx::TUNER_MODE => {}
            _ => {}
        }
    }

    /// Things that happen without a request: tempo beats, tuner readings, looper status.
    /// Then hands every message that is due to `out`.
    pub fn poll(&mut self, now: u32, out: &mut dyn FnMut(&[u8])) {
        if self.stream {
            if now >= self.next_beat {
                self.reply_nocs(now, func::TEMPO_BEAT, &[]);
                self.next_beat = now + 60_000 / self.bpm.max(30) as u32;
            }
            if self.tuner && now >= self.next_tuner {
                let r = hash(now / 300);
                self.reply_nocs(now, func::TUNER_INFO, &[(r % 12) as u8, ((r >> 4) % 6) as u8, 55 + ((r >> 8) % 17) as u8]);
                self.next_tuner = now + 45;
            }
            if self.looper_notify && now >= self.next_looper {
                self.reply(now, func::LOOPER_STATUS, &[0, 0x7F]);
                self.next_looper = now + 500;
            }
        }
        let mut i = 0;
        while i < self.n_out {
            if self.out[i].due <= now {
                let p = self.out[i];
                out(&p.buf[..p.len as usize]);
                self.out.copy_within(i + 1..self.n_out, i);
                self.n_out -= 1;
            } else {
                i += 1;
            }
        }
    }

    /// Someone turns the Axe's own knob to another preset (front panel / Axe-Edit).
    pub fn external_preset(&mut self, now: u32, n: u16) {
        self.load(n);
        if self.stream { let p = self.preset; self.reply(now + 300, func::PRESET_NUMBER, &[(p >> 7) as u8, (p & 0x7F) as u8]); }
    }

    /// Someone changes scene on the front panel: only 0x21 is sent.
    pub fn external_scene(&mut self, now: u32, s: u8) {
        self.scene = s & 7;
        self.apply_scene();
        if self.stream { self.reply(now + 400, func::FRONT_PANEL_CHANGE, &[]); }
    }

    /// Axe-Edit quit: the stream stops.
    pub fn external_disconnect(&mut self) { self.stream = false; }

    pub fn engaged(&self, id: u16) -> Option<bool> { self.find(id).map(|i| self.blocks[i].engaged) }
    pub fn is_y(&self, id: u16) -> Option<bool> { self.find(id).map(|i| self.blocks[i].y) }
    pub fn param_value(&self, id: u16, param: u16) -> Option<u16> { self.find(id).map(|i| self.params[i][param as usize % 24]) }
}
