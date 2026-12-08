//! Axe-Fx II SysEx: building requests and decoding what the Axe sends back.
//!
//! Layouts follow the Fractal Audio wiki "MIDI SysEx" page, Axe-Fx II section:
//! header `F0 00 01 74 <model> <function>`, then data, then (for most messages) a checksum,
//! then `F7`. The checksum is the XOR of every byte from F0 up to the byte before it, AND 0x7F.
//! Tuner (0x0D), tempo beat (0x10) and block list (0x0E) responses carry no checksum.

use core::fmt;

pub const MANUFACTURER_ID: [u8; 3] = [0x00, 0x01, 0x74];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Model {
    AxeFxII = 0x03,
    AxeFxIIXL = 0x06,
    AxeFxIIXLPlus = 0x07,
}

pub fn model_name(id: u8) -> &'static str {
    match id {
        0x03 => "Axe-Fx II",
        0x06 => "Axe-Fx II XL",
        0x07 => "Axe-Fx II XL+",
        0x08 => "AX8",
        _ => "unknown model",
    }
}

/// Function IDs used by this crate.
pub mod func {
    pub const FIRMWARE_VERSION: u8 = 0x08;
    pub const TUNER_INFO: u8 = 0x0D;
    pub const PRESET_BLOCKS: u8 = 0x0E;
    pub const PRESET_NAME: u8 = 0x0F;
    pub const TEMPO_BEAT: u8 = 0x10;
    pub const PRESET_NUMBER: u8 = 0x14;
    pub const FRONT_PANEL_CHANGE: u8 = 0x21;
    pub const LOOPER_STATUS: u8 = 0x23;
    pub const SCENE: u8 = 0x29;
    pub const DISCONNECT: u8 = 0x42;
    pub const MULTIPURPOSE_RESPONSE: u8 = 0x64;
}

/// Functions whose messages from the Axe carry no checksum byte.
fn has_checksum(function: u8) -> bool {
    !matches!(function, func::TUNER_INFO | func::TEMPO_BEAT | func::PRESET_BLOCKS)
}

pub fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, b| acc ^ b) & 0x7F
}

/// Largest request `build` can produce.
pub const REQUEST_MAX: usize = 32;

/// Build a request: `F0 00 01 74 <model> <function> <data..> <checksum> F7`.
/// `data` may be at most `REQUEST_MAX - 8` bytes.
pub fn build(model: Model, function: u8, data: &[u8], out: &mut [u8; REQUEST_MAX]) -> usize {
    assert!(data.len() <= REQUEST_MAX - 8, "request data too long");
    out[0] = 0xF0;
    out[1..4].copy_from_slice(&MANUFACTURER_ID);
    out[4] = model as u8;
    out[5] = function;
    out[6..6 + data.len()].copy_from_slice(data);
    let n = 6 + data.len();
    out[n] = checksum(&out[..n]);
    out[n + 1] = 0xF7;
    n + 2
}

/// One effect block from a 0x0E block list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockInfo {
    pub id: u8,
    pub engaged: bool,
    /// true = X, false = Y.
    pub x: bool,
    pub bypass_cc: Option<u8>,
    pub xy_cc: Option<u8>,
}

fn cc(v: u32) -> Option<u8> {
    let c = (v & 0xFF) as u8;
    if c == 0 || c > 127 { None } else { Some(c) }
}

impl BlockInfo {
    /// Decode one 5-byte block entry.
    pub fn from_bytes(b: &[u8; 5]) -> Self {
        let v = (b[0] as u32 & 0x7F)
            | ((b[1] as u32 & 0x7F) << 7)
            | ((b[2] as u32 & 0x7F) << 14)
            | ((b[3] as u32 & 0x7F) << 21)
            | ((b[4] as u32 & 0x7F) << 28);
        BlockInfo {
            engaged: v & 1 != 0,
            x: v & 2 != 0,
            bypass_cc: cc(v >> 8),
            xy_cc: cc(v >> 16),
            id: ((v >> 24) & 0xFF) as u8,
        }
    }

    pub fn name(&self) -> Option<&'static str> {
        block_name(self.id)
    }
}

const BLOCK_NAMES: [&str; 71] = [
    "Compressor 1", "Compressor 2", "Graphic EQ 1", "Graphic EQ 2", "Parametric EQ 1",
    "Parametric EQ 2", "Amp 1", "Amp 2", "Cab 1", "Cab 2",
    "Reverb 1", "Reverb 2", "Delay 1", "Delay 2", "Multi Delay 1",
    "Multi Delay 2", "Chorus 1", "Chorus 2", "Flanger 1", "Flanger 2",
    "Rotary Speaker 1", "Rotary Speaker 2", "Phaser 1", "Phaser 2", "Wah 1",
    "Wah 2", "Formant", "Volume/Pan 1", "Tremolo/Panner 1", "Tremolo/Panner 2",
    "Pitch 1", "Filter 1", "Filter 2", "Drive 1", "Drive 2",
    "Enhancer", "FX Loop", "Mixer", "Mixer 2", "Input Noise Gate",
    "Output", "Controllers", "Feedback Send", "Feedback Return", "Synth 1",
    "Synth 2", "Vocoder", "Megatap Delay", "Crossover 1", "Crossover 2",
    "Gate Expander", "Gate Expander 2", "Ring Modulator", "Pitch 2", "Multiband Compressor 1",
    "Multiband Compressor 2", "Quad Chorus 1", "Quad Chorus 2", "Resonator 1", "Resonator 2",
    "Graphic EQ 3", "Graphic EQ 4", "Parametric EQ 3", "Parametric EQ 4", "Filter 3",
    "Filter 4", "Volume/Pan 2", "Volume/Pan 3", "Volume/Pan 4", "Looper",
    "Tone Match",
];

/// Block names for IDs 100-170 (Axe-Fx II table on the Fractal wiki).
pub fn block_name(id: u8) -> Option<&'static str> {
    if (100..=170).contains(&id) { Some(BLOCK_NAMES[(id - 100) as usize]) } else { None }
}

/// Looper position in percent, or None when the Axe sends 0x7F (or anything above 99).
pub fn looper_position(raw: u8) -> Option<u8> {
    if raw <= 99 { Some(raw) } else { None }
}

/// Tuner note names; the Axe sends 0 = A.
pub fn note_name(note: u8) -> &'static str {
    const N: [&str; 12] = ["A", "Bb", "B", "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab"];
    N[(note % 12) as usize]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg<'a> {
    /// `raw` 63 = perfectly in tune. The wiki doesn't define the scale of other values,
    /// so treat `raw - 63` as an offset in unknown units until measured.
    Tuner { note: u8, string: u8, raw: u8 },
    TempoBeat,
    /// 5 bytes per block; iterate with `blocks()`.
    Blocks(&'a [u8]),
    /// ASCII bytes up to (not including) the 0x00 terminator.
    PresetName(&'a [u8]),
    /// 0-based preset number, high 7 bits sent first.
    PresetNumber(u16),
    /// 0-7.
    Scene(u8),
    FrontPanelChange,
    Multipurpose { function: u8, code: u8 },
    Firmware { major: u8, minor: u8 },
    /// Status bits: 0 record, 1 play, 2 once, 3 overdub, 4 reverse, 5 half, 6 undo.
    /// Position 0-99 as sent; the Axe sends 0x7F when there is no position (e.g. stopped,
    /// nothing recorded). Use `looper_position` to get it as an Option.
    Looper { status: u8, position: u8 },
    Other { function: u8, payload: &'a [u8] },
}

impl<'a> Msg<'a> {
    pub fn blocks(&self) -> impl Iterator<Item = BlockInfo> + 'a {
        let data: &'a [u8] = match *self {
            Msg::Blocks(d) => d,
            _ => &[],
        };
        data.chunks_exact(5).map(|c| BlockInfo::from_bytes(&[c[0], c[1], c[2], c[3], c[4]]))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decoded<'a> {
    pub model: u8,
    pub function: u8,
    pub msg: Msg<'a>,
    /// None when this message type carries no checksum.
    pub checksum_ok: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Not a Fractal Audio SysEx message.
    NotAxe,
    /// Too short for its function.
    TooShort,
}

/// Decode a complete SysEx message (including F0 and F7).
pub fn decode(sx: &[u8]) -> Result<Decoded<'_>, DecodeError> {
    if sx.len() < 7 || sx[0] != 0xF0 || sx[1..4] != MANUFACTURER_ID || *sx.last().unwrap() != 0xF7 {
        return Err(DecodeError::NotAxe);
    }
    let model = sx[4];
    let function = sx[5];
    let body_end = sx.len() - 1; // index of F7
    let (payload, checksum_ok) = if has_checksum(function) {
        if body_end < 7 {
            return Err(DecodeError::TooShort);
        }
        let cs = sx[body_end - 1];
        (&sx[6..body_end - 1], Some(checksum(&sx[..body_end - 1]) == cs))
    } else {
        (&sx[6..body_end], None)
    };
    let need = |n: usize| if payload.len() >= n { Ok(()) } else { Err(DecodeError::TooShort) };

    let msg = match function {
        func::TUNER_INFO => {
            need(3)?;
            Msg::Tuner { note: payload[0], string: payload[1], raw: payload[2] }
        }
        func::TEMPO_BEAT => Msg::TempoBeat,
        func::PRESET_BLOCKS => Msg::Blocks(payload),
        func::PRESET_NAME => {
            let end = payload.iter().position(|&b| b == 0).unwrap_or(payload.len());
            Msg::PresetName(&payload[..end])
        }
        func::PRESET_NUMBER => {
            need(2)?;
            // High 7 bits first (confirmed on a real Axe-Fx II: preset 44 arrives as 00 2C).
            Msg::PresetNumber(((payload[0] as u16) << 7) | payload[1] as u16)
        }
        func::SCENE => {
            need(1)?;
            Msg::Scene(payload[0])
        }
        func::FRONT_PANEL_CHANGE => Msg::FrontPanelChange,
        func::MULTIPURPOSE_RESPONSE => {
            need(2)?;
            Msg::Multipurpose { function: payload[0], code: payload[1] }
        }
        func::FIRMWARE_VERSION => {
            need(2)?;
            Msg::Firmware { major: payload[0], minor: payload[1] }
        }
        func::LOOPER_STATUS => {
            need(2)?;
            Msg::Looper { status: payload[0], position: payload[1] }
        }
        _ => Msg::Other { function, payload },
    };
    Ok(Decoded { model, function, msg, checksum_ok })
}

/// Human-readable one-message description, for logging.
pub struct Describe<'a, 'b>(pub &'b Decoded<'a>);

impl fmt::Display for Describe<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let d = self.0;
        match d.msg {
            Msg::Tuner { note, string, raw } => {
                let off = raw as i16 - 63;
                write!(f, "TUNER {:<2} string {} raw {} ({}{})", note_name(note), string + 1, raw,
                       if off > 0 { "+" } else { "" }, off)?;
                if off == 0 { write!(f, " IN TUNE")?; }
            }
            Msg::TempoBeat => write!(f, "TEMPO beat")?,
            Msg::Blocks(data) => {
                write!(f, "BLOCKS {} in preset", data.len() / 5)?;
                if data.len() % 5 != 0 {
                    write!(f, " ({} stray bytes)", data.len() % 5)?;
                }
                for b in d.msg.blocks() {
                    write!(f, "\n    [{}] {:<22} id {:3}  {}", if b.engaged { "ON " } else { "off" },
                           b.name().unwrap_or("?"), b.id, if b.x { "X" } else { "Y" })?;
                    match b.bypass_cc { Some(c) => write!(f, "  bypass CC {:3}", c)?, None => write!(f, "  bypass CC  - ")? }
                    match b.xy_cc { Some(c) => write!(f, "  X/Y CC {:3}", c)?, None => write!(f, "  X/Y CC  - ")? }
                }
            }
            Msg::PresetName(name) => {
                write!(f, "PRESET NAME \"")?;
                let trimmed = name.iter().rposition(|&c| c != b' ').map_or(&name[..0], |i| &name[..=i]);
                for &c in trimmed {
                    let ch = if (0x20..0x7F).contains(&c) { c as char } else { '?' };
                    write!(f, "{}", ch)?;
                }
                write!(f, "\" ({} chars)", trimmed.len())?;
            }
            Msg::PresetNumber(n) => write!(f, "PRESET NUMBER {}", n)?,
            Msg::Scene(s) => write!(f, "SCENE {} (raw {})", s as u16 + 1, s)?,
            Msg::FrontPanelChange => write!(f, "FRONT PANEL CHANGE")?,
            Msg::Multipurpose { function, code } => {
                write!(f, "RESPONSE to 0x{:02X}: code {}{}", function, code, if code == 0 { " (OK)" } else { "" })?
            }
            Msg::Firmware { major, minor } => write!(f, "FIRMWARE {}.{:02}", major, minor)?,
            Msg::Looper { status, position } => {
                write!(f, "LOOPER")?;
                const FLAGS: [&str; 7] = ["REC", "PLAY", "ONCE", "DUB", "REV", "HALF", "UNDO"];
                let mut any = false;
                for (i, name) in FLAGS.iter().enumerate() {
                    if status & (1 << i) != 0 { write!(f, " {}", name)?; any = true; }
                }
                if !any { write!(f, " stopped")?; }
                match looper_position(position) {
                    Some(p) => write!(f, " pos {}%", p)?,
                    None => write!(f, " pos -")?,
                }
            }
            Msg::Other { function, payload } => {
                write!(f, "OTHER function 0x{:02X}, {} data bytes:", function, payload.len())?;
                for b in payload.iter().take(24) { write!(f, " {:02X}", b)?; }
                if payload.len() > 24 { write!(f, " ...")?; }
            }
        }
        if d.checksum_ok == Some(false) {
            write!(f, "  [BAD CHECKSUM]")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(model: Model, function: u8, data: &[u8]) -> Vec<u8> {
        let mut out = [0u8; REQUEST_MAX];
        let n = build(model, function, data, &mut out);
        out[..n].to_vec()
    }

    #[test]
    fn checksum_matches_wiki_example() {
        assert_eq!(checksum(&[0xF0, 0x00, 0x01, 0x74, 0x03, 0x0F]), 0x09);
    }

    #[test]
    fn requests_match_known_good_bytes() {
        // Byte strings used by working Arduino controllers on the Fractal forum.
        assert_eq!(req(Model::AxeFxII, func::PRESET_NAME, &[]), vec![0xF0, 0, 1, 0x74, 3, 0x0F, 0x09, 0xF7]);
        assert_eq!(req(Model::AxeFxII, func::PRESET_NUMBER, &[]), vec![0xF0, 0, 1, 0x74, 3, 0x14, 0x12, 0xF7]);
        assert_eq!(req(Model::AxeFxII, func::PRESET_BLOCKS, &[]), vec![0xF0, 0, 1, 0x74, 3, 0x0E, 0x08, 0xF7]);
        let get_scene = req(Model::AxeFxII, func::SCENE, &[0x7F]);
        assert_eq!(get_scene[6], 0x7F);
        assert_eq!(get_scene[7], checksum(&get_scene[..7]));
    }

    fn pack_block(id: u8, engaged: bool, x: bool, bypass_cc: u8, xy_cc: u8) -> [u8; 5] {
        let v: u32 = (engaged as u32) | ((x as u32) << 1) | ((bypass_cc as u32) << 8)
            | ((xy_cc as u32) << 16) | ((id as u32) << 24);
        [(v & 0x7F) as u8, ((v >> 7) & 0x7F) as u8, ((v >> 14) & 0x7F) as u8, ((v >> 21) & 0x7F) as u8, ((v >> 28) & 0x7F) as u8]
    }

    #[test]
    fn decodes_block_list() {
        let mut sx = vec![0xF0, 0, 1, 0x74, 3, 0x0E];
        sx.extend(pack_block(112, true, true, 47, 0));
        sx.extend(pack_block(106, false, false, 37, 100));
        sx.push(0xF7);
        let d = decode(&sx).unwrap();
        assert_eq!(d.checksum_ok, None);
        let blocks: Vec<_> = d.msg.blocks().collect();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0], BlockInfo { id: 112, engaged: true, x: true, bypass_cc: Some(47), xy_cc: None });
        assert_eq!(blocks[0].name(), Some("Delay 1"));
        assert_eq!(blocks[1], BlockInfo { id: 106, engaged: false, x: false, bypass_cc: Some(37), xy_cc: Some(100) });
        assert_eq!(blocks[1].name(), Some("Amp 1"));
    }

    #[test]
    fn decodes_preset_number_name_and_scene() {
        let mut sx = vec![0xF0, 0, 1, 0x74, 3, 0x14, 0x01, 0x0D];
        sx.push(checksum(&sx));
        sx.push(0xF7);
        let d = decode(&sx).unwrap();
        assert_eq!(d.msg, Msg::PresetNumber(141));
        assert_eq!(d.checksum_ok, Some(true));

        // From a real capture: Prince Tone is preset 44, sent as 00 2C.
        let mut sx = vec![0xF0, 0, 1, 0x74, 3, 0x14, 0x00, 0x2C];
        sx.push(checksum(&sx));
        sx.push(0xF7);
        assert_eq!(decode(&sx).unwrap().msg, Msg::PresetNumber(44));

        let mut sx = vec![0xF0, 0, 1, 0x74, 3, 0x0F];
        sx.extend(b"PLEXI CRUNCH    ");
        sx.push(0);
        sx.push(checksum(&sx));
        sx.push(0xF7);
        let d = decode(&sx).unwrap();
        assert_eq!(format!("{}", Describe(&d)), "PRESET NAME \"PLEXI CRUNCH\" (12 chars)");

        let mut sx = vec![0xF0, 0, 1, 0x74, 3, 0x29, 0x02];
        sx.push(checksum(&sx));
        sx.push(0xF7);
        assert_eq!(decode(&sx).unwrap().msg, Msg::Scene(2));
    }

    #[test]
    fn decodes_tuner_without_checksum() {
        let sx = [0xF0, 0, 1, 0x74, 3, 0x0D, 5, 2, 59, 0xF7];
        let d = decode(&sx).unwrap();
        assert_eq!(d.msg, Msg::Tuner { note: 5, string: 2, raw: 59 });
        assert_eq!(format!("{}", Describe(&d)), "TUNER D  string 3 raw 59 (-4)");
    }

    #[test]
    fn flags_bad_checksum_and_rejects_other_makers() {
        let sx = [0xF0, 0, 1, 0x74, 3, 0x14, 0x0D, 0x01, 0x00, 0xF7];
        let d = decode(&sx).unwrap();
        assert_eq!(d.checksum_ok, Some(false));
        assert!(format!("{}", Describe(&d)).ends_with("[BAD CHECKSUM]"));
        assert_eq!(decode(&[0xF0, 0x41, 0x10, 0x42, 0x12, 0x00, 0xF7]), Err(DecodeError::NotAxe));
    }

    #[test]
    fn looper_and_tempo() {
        let mut sx = vec![0xF0, 0, 1, 0x74, 3, 0x23, 0b0000_1010, 42];
        sx.push(checksum(&sx));
        sx.push(0xF7);
        let d = decode(&sx).unwrap();
        assert_eq!(format!("{}", Describe(&d)), "LOOPER PLAY DUB pos 42%");
        // Real capture: stopped looper sends position 0x7F, meaning "no position".
        let mut sx = vec![0xF0, 0, 1, 0x74, 3, 0x23, 0x00, 0x7F];
        sx.push(checksum(&sx));
        sx.push(0xF7);
        assert_eq!(format!("{}", Describe(&decode(&sx).unwrap())), "LOOPER stopped pos -");
        assert_eq!(looper_position(0x7F), None);
        assert_eq!(decode(&[0xF0, 0, 1, 0x74, 3, 0x10, 0xF7]).unwrap().msg, Msg::TempoBeat);
    }
}
