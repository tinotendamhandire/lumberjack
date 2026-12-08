//! User settings: everything the on-device SETTINGS menu can change. Stored as one byte per key.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Choice(&'static [&'static str]),
    /// Shown as value + `show_offset` (MIDI channel 0..15 shows as 1..16).
    Range { min: u8, max: u8, show_offset: u8 },
}

pub struct KeyDef {
    pub label: &'static str,
    pub kind: Kind,
    pub default: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Key {
    HoldTime, BankMode,
    LedBright, LedTunerNeedle,
    Exp1Cc, Exp2Cc,
    KnobFocus, KnobStep,
    MidiChannel, PresetMethod, PcOffset, TapCc, TunerCc,
    LoopRecCc, LoopPlayCc, LoopDubCc, LoopUndoCc, LoopOnceCc, LoopRevCc, LoopHalfCc,
    Backlight, NameSize,
    TunerRef,
}

pub const N_KEYS: usize = 23;

const CC: Kind = Kind::Range { min: 0, max: 127, show_offset: 0 };

pub static KEYS: [KeyDef; N_KEYS] = [
    KeyDef { label: "HOLD TIME", kind: Kind::Choice(&["300MS", "550MS", "800MS"]), default: 1 },
    KeyDef { label: "BANK MODE", kind: Kind::Choice(&["WAIT", "INSTANT"]), default: 0 },
    KeyDef { label: "BRIGHTNESS", kind: Kind::Choice(&["1", "2", "3", "4", "5"]), default: 3 },
    KeyDef { label: "TUNER NEEDLE", kind: Kind::Choice(&["ON", "OFF"]), default: 0 },
    KeyDef { label: "EXP1 CC", kind: CC, default: 16 },
    KeyDef { label: "EXP2 CC", kind: CC, default: 17 },
    KeyDef { label: "FOCUS", kind: Kind::Choice(&["LAST FX", "AMP ONLY"]), default: 0 },
    KeyDef { label: "KNOB STEP", kind: Kind::Choice(&["FINE", "NORMAL", "FAST"]), default: 1 },
    KeyDef { label: "CHANNEL", kind: Kind::Range { min: 0, max: 15, show_offset: 1 }, default: 0 },
    KeyDef { label: "PRESET CHANGE", kind: Kind::Choice(&["SYSEX", "PROG CHG"]), default: 0 },
    KeyDef { label: "PC OFFSET", kind: Kind::Choice(&["0", "-1"]), default: 1 },
    KeyDef { label: "TAP CC", kind: CC, default: 14 },
    KeyDef { label: "TUNER CC", kind: CC, default: 15 },
    KeyDef { label: "LOOP REC CC", kind: CC, default: 28 },
    KeyDef { label: "LOOP PLAY CC", kind: CC, default: 29 },
    KeyDef { label: "LOOP DUB CC", kind: CC, default: 31 },
    KeyDef { label: "LOOP UNDO CC", kind: CC, default: 121 },
    KeyDef { label: "LOOP ONCE CC", kind: CC, default: 30 },
    KeyDef { label: "LOOP REV CC", kind: CC, default: 32 },
    KeyDef { label: "LOOP HALF CC", kind: CC, default: 120 },
    KeyDef { label: "BACKLIGHT", kind: Kind::Choice(&["LOW", "MED", "HIGH"]), default: 2 },
    KeyDef { label: "NAME SIZE", kind: Kind::Choice(&["AUTO", "BIG", "SMALL"]), default: 0 },
    KeyDef { label: "TUNER REF A", kind: Kind::Choice(&["437", "438", "439", "440", "441", "442", "443"]), default: 3 },
];

pub struct Category {
    pub label: &'static str,
    pub keys: &'static [Key],
}

pub static MENU: [Category; 8] = [
    Category { label: "SWITCHES", keys: &[Key::HoldTime, Key::BankMode] },
    Category { label: "LEDS", keys: &[Key::LedBright, Key::LedTunerNeedle] },
    Category { label: "EXPRESSION", keys: &[Key::Exp1Cc, Key::Exp2Cc] },
    Category { label: "KNOBS", keys: &[Key::KnobFocus, Key::KnobStep] },
    Category { label: "MIDI", keys: &[Key::MidiChannel, Key::PresetMethod, Key::PcOffset, Key::TapCc, Key::TunerCc] },
    Category { label: "LOOPER CCS", keys: &[Key::LoopRecCc, Key::LoopPlayCc, Key::LoopDubCc, Key::LoopUndoCc, Key::LoopOnceCc, Key::LoopRevCc, Key::LoopHalfCc] },
    Category { label: "DISPLAY", keys: &[Key::Backlight, Key::NameSize, Key::TunerRef] },
    Category { label: "ABOUT", keys: &[] },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub v: [u8; N_KEYS],
}

impl Default for Settings {
    fn default() -> Self {
        let mut v = [0; N_KEYS];
        for (i, k) in KEYS.iter().enumerate() { v[i] = k.default; }
        Settings { v }
    }
}

impl Settings {
    pub fn get(&self, k: Key) -> u8 { self.v[k as usize] }
    pub fn set(&mut self, k: Key, val: u8) { self.v[k as usize] = val; }
    pub fn def(k: Key) -> &'static KeyDef { &KEYS[k as usize] }

    pub fn hold_ms(&self) -> u32 { [300, 550, 800][self.get(Key::HoldTime).min(2) as usize] }
    pub fn channel(&self) -> u8 { self.get(Key::MidiChannel) & 0x0F }

    /// Step `k` by `dir` (+1/-1), wrapping choices and clamping ranges.
    pub fn step(&mut self, k: Key, dir: i32) {
        let cur = self.get(k) as i32;
        let new = match Self::def(k).kind {
            Kind::Choice(vals) => (cur + dir).rem_euclid(vals.len() as i32),
            Kind::Range { min, max, .. } => (cur + dir).clamp(min as i32, max as i32),
        };
        self.set(k, new as u8);
    }

    /// The value as the menu shows it.
    pub fn show(&self, k: Key) -> crate::text::Short {
        match Self::def(k).kind {
            Kind::Choice(vals) => crate::text::Short::from_str(vals[(self.get(k) as usize).min(vals.len() - 1)]),
            Kind::Range { show_offset, .. } => crate::sfmt!(16, "{}", self.get(k) as u16 + show_offset as u16),
        }
    }

    /// For flash / a settings file: a version byte then one byte per key.
    pub fn to_bytes(&self) -> [u8; N_KEYS + 1] {
        let mut b = [0; N_KEYS + 1];
        b[0] = 1;
        b[1..].copy_from_slice(&self.v);
        b
    }

    pub fn from_bytes(b: &[u8]) -> Self {
        let mut s = Settings::default();
        if b.first() == Some(&1) {
            // A value out of range (corrupt flash, or a key whose choices shrank) falls back to its default.
            for (i, &x) in b[1..].iter().take(N_KEYS).enumerate() {
                let ok = match KEYS[i].kind {
                    Kind::Choice(vals) => (x as usize) < vals.len(),
                    Kind::Range { min, max, .. } => (min..=max).contains(&x),
                };
                if ok { s.v[i] = x; }
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_round_trip_and_bad_values_fall_back() {
        let mut s = Settings::default();
        s.set(Key::MidiChannel, 9);
        s.set(Key::TunerRef, 5);
        assert_eq!(Settings::from_bytes(&s.to_bytes()), s);

        let mut b = s.to_bytes();
        b[1 + Key::MidiChannel as usize] = 200; // range 0..=15
        b[1 + Key::HoldTime as usize] = 7; // 3 choices
        let r = Settings::from_bytes(&b);
        assert_eq!(r.get(Key::MidiChannel), 0);
        assert_eq!(r.get(Key::HoldTime), KEYS[Key::HoldTime as usize].default);
        assert_eq!(r.get(Key::TunerRef), 5);
        assert_eq!(Settings::from_bytes(&[9, 1, 2]), Settings::default()); // unknown version
    }

    #[test]
    fn every_key_is_in_the_menu() {
        for i in 0..N_KEYS {
            assert!(MENU.iter().any(|c| c.keys.iter().any(|&k| k as usize == i)), "{} missing from MENU", KEYS[i].label);
        }
    }
}
