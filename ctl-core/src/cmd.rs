//! Device-neutral commands the controller asks a profile to send.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoopBtn { Rec, Play, Dub, Undo, Once, Reverse, Half }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    /// Wake the device up / turn its push stream on (Axe: 0x08).
    Hello,
    ReadPreset,
    ReadName,
    /// One preset's name from the device's list.
    ReadNameAt(u16),
    ReadBlocks,
    ReadScene,
    ReadTempo,
    ReadEdited,
    /// All parameters of one block.
    ReadParams(u16),
    SelectPreset(u16),
    SelectScene(u8),
    SetBypass { block: u16, engaged: bool },
    SetXY { block: u16, y: bool },
    SetParam { block: u16, param: u16, value: u16 },
    Tap,
    Tuner(bool),
    Looper(LoopBtn),
    LooperNotify(bool),
    Exp { id: u8, value: u8 },
}

impl Cmd {
    /// User actions jump ahead of background reads.
    pub fn is_user_action(&self) -> bool {
        matches!(self, Cmd::SelectPreset(_) | Cmd::SelectScene(_) | Cmd::SetBypass { .. } | Cmd::SetXY { .. }
            | Cmd::SetParam { .. } | Cmd::Tap | Cmd::Tuner(_) | Cmd::Looper(_) | Cmd::Exp { .. })
    }
}
