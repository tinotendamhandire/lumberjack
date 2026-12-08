//! A small MIDI 1.0 byte-stream parser.
//!
//! Feed it bytes one at a time as they arrive from the UART. It handles running status,
//! real-time bytes interleaved anywhere (even inside SysEx), and buffers SysEx messages
//! up to `SYSEX_MAX` bytes.

/// Largest SysEx message kept, including F0 and F7. Axe-Fx II block lists are the longest
/// common message (5 bytes per block), comfortably under this.
pub const SYSEX_MAX: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event<'a> {
    /// A channel voice message: status (with channel), data1, data2 (0 for 1-data-byte messages).
    Channel { status: u8, data1: u8, data2: u8 },
    /// A complete SysEx message, including the leading F0 and trailing F7.
    SysEx(&'a [u8]),
    /// A SysEx message that was longer than `SYSEX_MAX` and was dropped.
    SysExOverflow,
    /// A real-time byte (F8 clock, FA start, FC stop and so on).
    RealTime(u8),
}

pub struct Parser {
    running_status: u8,
    data: [u8; 2],
    data_len: usize,
    in_sysex: bool,
    overflow: bool,
    sysex: [u8; SYSEX_MAX],
    sysex_len: usize,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

/// Number of data bytes that follow a channel status byte.
fn data_bytes(status: u8) -> usize {
    match status & 0xF0 {
        0xC0 | 0xD0 => 1,
        _ => 2,
    }
}

impl Parser {
    pub const fn new() -> Self {
        Self {
            running_status: 0,
            data: [0; 2],
            data_len: 0,
            in_sysex: false,
            overflow: false,
            sysex: [0; SYSEX_MAX],
            sysex_len: 0,
        }
    }

    /// Feed one byte. Returns an event when a message completes.
    pub fn feed(&mut self, b: u8) -> Option<Event<'_>> {
        // Real-time bytes can appear anywhere and never disturb other state.
        if b >= 0xF8 {
            return Some(Event::RealTime(b));
        }

        if b == 0xF0 {
            self.in_sysex = true;
            self.overflow = false;
            self.sysex[0] = 0xF0;
            self.sysex_len = 1;
            self.running_status = 0;
            return None;
        }

        if b == 0xF7 {
            if !self.in_sysex {
                return None;
            }
            self.in_sysex = false;
            if self.overflow {
                return Some(Event::SysExOverflow);
            }
            if self.sysex_len < SYSEX_MAX {
                self.sysex[self.sysex_len] = 0xF7;
                self.sysex_len += 1;
                return Some(Event::SysEx(&self.sysex[..self.sysex_len]));
            }
            return Some(Event::SysExOverflow);
        }

        if b & 0x80 != 0 {
            // Any other status byte ends an unterminated SysEx.
            let dropped = self.in_sysex;
            self.in_sysex = false;
            if (0x80..0xF0).contains(&b) {
                self.running_status = b;
                self.data_len = 0;
            } else {
                // System common (F1-F6): not used here; clears running status.
                self.running_status = 0;
            }
            return if dropped { Some(Event::SysExOverflow) } else { None };
        }

        // Data byte.
        if self.in_sysex {
            if self.sysex_len < SYSEX_MAX - 1 {
                self.sysex[self.sysex_len] = b;
                self.sysex_len += 1;
            } else {
                self.overflow = true;
            }
            return None;
        }

        if self.running_status == 0 {
            return None; // stray data byte
        }

        self.data[self.data_len] = b;
        self.data_len += 1;
        if self.data_len == data_bytes(self.running_status) {
            self.data_len = 0;
            return Some(Event::Channel {
                status: self.running_status,
                data1: self.data[0],
                data2: if data_bytes(self.running_status) == 2 { self.data[1] } else { 0 },
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(bytes: &[u8]) -> Vec<String> {
        let mut p = Parser::new();
        let mut out = Vec::new();
        for &b in bytes {
            if let Some(e) = p.feed(b) {
                out.push(format!("{:?}", e));
            }
        }
        out
    }

    #[test]
    fn program_change_and_running_status() {
        let ev = collect(&[0xC0, 0x05, 0x06, 0xB0, 0x22, 0x7F, 0x23, 0x00]);
        assert_eq!(
            ev,
            vec![
                "Channel { status: 192, data1: 5, data2: 0 }",
                "Channel { status: 192, data1: 6, data2: 0 }",
                "Channel { status: 176, data1: 34, data2: 127 }",
                "Channel { status: 176, data1: 35, data2: 0 }",
            ]
        );
    }

    #[test]
    fn sysex_with_realtime_inside() {
        let mut p = Parser::new();
        let mut got = None;
        for &b in &[0xF0, 0x00, 0x01, 0xF8, 0x74, 0x03, 0x10, 0xF7] {
            match p.feed(b) {
                Some(Event::SysEx(s)) => got = Some(s.to_vec()),
                Some(Event::RealTime(0xF8)) => {}
                Some(other) => panic!("unexpected {:?}", other),
                None => {}
            }
        }
        assert_eq!(got.unwrap(), vec![0xF0, 0x00, 0x01, 0x74, 0x03, 0x10, 0xF7]);
    }

    #[test]
    fn overflow_is_reported_and_parser_recovers() {
        let mut bytes = vec![0xF0];
        bytes.extend(std::iter::repeat(0x11).take(SYSEX_MAX + 10));
        bytes.push(0xF7);
        bytes.extend([0xC0, 0x01]);
        let ev = collect(&bytes);
        assert_eq!(ev, vec!["SysExOverflow", "Channel { status: 192, data1: 1, data2: 0 }"]);
    }
}
