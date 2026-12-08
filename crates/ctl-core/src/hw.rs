//! The physical controls, as laid out on the plate (see the Axe Control simulator).
//!
//! Main grid, 7 columns × 3 rows, left to right, top to bottom:
//!   row 1: FX 1-7 (tap: on/off, hold: X/Y)
//!   row 2: SCN 1-6 (SCN 5/6 hold: scene 7/8), TAP (hold: tuner)
//!   row 3: preset 1-5, BANK -, BANK + (hold: settings)
//! Beside the LCD: looper REC, PLAY/STOP, DUB, UNDO.
//! Knob strip: 4 endless encoders with push. Two expression pedal jacks.

pub const SW_FX0: u8 = 0;
pub const N_FX: u8 = 7;
pub const SW_SCN0: u8 = 7;
pub const N_SCN: u8 = 6;
pub const SW_TAP: u8 = 13;
pub const SW_P0: u8 = 14;
pub const N_PRESET_SW: u8 = 5;
pub const SW_BANK_DN: u8 = 19;
pub const SW_BANK_UP: u8 = 20;
pub const SW_LOOP0: u8 = 21; // REC, PLAY, DUB, UNDO
pub const N_SWITCHES: usize = 25;
pub const N_ENCODERS: usize = 4;
pub const N_EXP: usize = 2;
pub const BANK_SIZE: u16 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sw { Fx(u8), Scene(u8), Tap, Preset(u8), BankDn, BankUp, Loop(u8) }

pub fn classify(id: u8) -> Option<Sw> {
    Some(match id {
        0..=6 => Sw::Fx(id),
        7..=12 => Sw::Scene(id - SW_SCN0),
        13 => Sw::Tap,
        14..=18 => Sw::Preset(id - SW_P0),
        19 => Sw::BankDn,
        20 => Sw::BankUp,
        21..=24 => Sw::Loop(id - SW_LOOP0),
        _ => return None,
    })
}

/// Switches with a hold function fire their tap action on release; the rest fire on press (lower latency).
/// TAP is special: it taps on press, and holding it also opens the tuner.
pub fn has_hold(id: u8) -> bool {
    matches!(classify(id), Some(Sw::Fx(_)) | Some(Sw::Scene(4)) | Some(Sw::Scene(5)) | Some(Sw::BankUp))
}

pub fn label(id: u8) -> (&'static str, &'static str) {
    const SCN: [&str; 6] = ["SCN 1", "SCN 2", "SCN 3", "SCN 4", "SCN 5", "SCN 6"];
    const P: [&str; 5] = ["1", "2", "3", "4", "5"];
    const L: [(&str, &str); 4] = [("REC", ""), ("PLAY", "STOP"), ("DUB", ""), ("UNDO", "")];
    match classify(id) {
        Some(Sw::Fx(_)) => ("FX", "HOLD X/Y"),
        Some(Sw::Scene(k)) => (SCN[k as usize], match k { 4 => "HOLD SCN 7", 5 => "HOLD SCN 8", _ => "" }),
        Some(Sw::Tap) => ("TAP", "HOLD TUNER"),
        Some(Sw::Preset(k)) => (P[k as usize], ""),
        Some(Sw::BankDn) => ("BANK -", ""),
        Some(Sw::BankUp) => ("BANK +", "HOLD MENU"),
        Some(Sw::Loop(k)) => L[k as usize],
        None => ("?", ""),
    }
}
