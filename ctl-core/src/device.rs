//! Device-neutral model of the effects unit, and the events a profile decodes into.

use crate::text::{Name, Short};

pub const MAX_BLOCKS: usize = 40;
pub const MAX_PARAMS: usize = 128;
pub const MAX_PRESETS: usize = 768;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Block {
    pub id: u16,
    pub engaged: bool,
    /// true = Y, false = X.
    pub y: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BlockList {
    pub n: u8,
    pub items: [Block; MAX_BLOCKS],
}

impl Default for BlockList {
    fn default() -> Self { BlockList { n: 0, items: [Block::default(); MAX_BLOCKS] } }
}

impl BlockList {
    pub fn push(&mut self, b: Block) { if (self.n as usize) < MAX_BLOCKS { self.items[self.n as usize] = b; self.n += 1; } }
    pub fn as_slice(&self) -> &[Block] { &self.items[..self.n as usize] }
    pub fn find(&self, id: u16) -> Option<&Block> { self.as_slice().iter().find(|b| b.id == id) }
    pub fn find_mut(&mut self, id: u16) -> Option<&mut Block> { let n = self.n as usize; self.items[..n].iter_mut().find(|b| b.id == id) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Param {
    pub block: u16,
    pub param: u16,
    /// 0..=65535, full scale.
    pub value: u16,
    /// The device's own display text for the value ("4.13", "100.0 %", "T808 OD").
    pub text: Short,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LooperState {
    pub rec: bool,
    pub play: bool,
    pub dub: bool,
    pub once: bool,
    pub reverse: bool,
    pub half: bool,
    /// 0-99 % through the loop, None when there's no loop position.
    pub pos: Option<u8>,
}

/// Something the device told us. Profiles decode raw MIDI into these.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DevEvent {
    Hello { major: u8, minor: u8 },
    PresetNumber(u16),
    PresetName(Name),
    NameAt { index: u16, name: Name },
    Blocks(BlockList),
    Scene(u8),
    Beat,
    Tempo(u16),
    /// `raw` 0..=127, 63 = in tune.
    Tuner { note: u8, string: u8, raw: u8 },
    Looper(LooperState),
    /// The device acknowledged a request (`func` is profile-specific).
    Ack { func: u8, ok: bool },
    /// "Something changed that I didn't send a specific message for."
    Changed,
    Edited(bool),
    Param(Param),
    XY { block: u16, y: bool },
    BulkStart { func: u8, count: u16 },
    BulkEnd { func: u8 },
    Cpu(u8),
    /// The device said goodbye / stream off.
    Bye,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    /// No answer yet; the controller keeps saying hello.
    Down,
    /// Hello answered; reading the current state.
    Syncing,
    Up,
}

/// What the controller knows about the device. `None` = not read yet (the LCD shows "-").
pub struct Device {
    pub link: Link,
    pub fw: Option<(u8, u8)>,
    pub preset: Option<u16>,
    pub name: Option<Name>,
    pub scene: Option<u8>,
    pub blocks: Option<BlockList>,
    pub bpm: Option<u16>,
    pub last_beat: Option<u32>,
    /// Average time between the last beats, ms.
    pub beat_ms: u32,
    pub tuner: Option<(u8, u8, u8, u32)>,
    pub looper: LooperState,
    pub looper_seen: bool,
    pub edited: Option<bool>,
    pub cpu: Option<u8>,
    pub names: [Option<Name>; MAX_PRESETS],
    pub names_known: u16,
    /// Parameters of one block (the one the edit knobs are on).
    pub params_block: Option<u16>,
    pub params_complete: bool,
    pub params: [Param; MAX_PARAMS],
    pub n_params: u8,
    pub last_rx: Option<u32>,
}

impl Default for Device {
    fn default() -> Self {
        Device {
            link: Link::Down, fw: None, preset: None, name: None, scene: None, blocks: None, bpm: None,
            last_beat: None, beat_ms: 500, tuner: None, looper: LooperState::default(), looper_seen: false,
            edited: None, cpu: None, names: [None; MAX_PRESETS], names_known: 0, params_block: None,
            params_complete: false, params: [Param::default(); MAX_PARAMS], n_params: 0, last_rx: None,
        }
    }
}

impl Device {
    pub fn param(&self, block: u16, param: u16) -> Option<&Param> {
        if self.params_block != Some(block) { return None; }
        self.params[..self.n_params as usize].iter().find(|p| p.param == param)
    }

    pub fn store_param(&mut self, p: Param) {
        if self.params_block != Some(p.block) {
            if !self.params_complete || self.params_block.is_none() {
                self.params_block = Some(p.block);
                self.n_params = 0;
                self.params_complete = false;
            } else {
                return;
            }
        }
        let n = self.n_params as usize;
        if let Some(e) = self.params[..n].iter_mut().find(|e| e.param == p.param) { *e = p; return; }
        if n < MAX_PARAMS { self.params[n] = p; self.n_params += 1; }
    }

    pub fn set_name(&mut self, index: u16, name: Name) {
        if let Some(slot) = self.names.get_mut(index as usize) {
            if slot.is_none() { self.names_known += 1; }
            *slot = Some(name);
        }
    }

    /// Forget everything that's about the current preset (after a preset change).
    pub fn forget_preset(&mut self) {
        self.name = None;
        self.blocks = None;
        self.scene = None;
        self.params_block = None;
        self.n_params = 0;
        self.params_complete = false;
        self.edited = None;
    }
}
