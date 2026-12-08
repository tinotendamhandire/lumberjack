//! Fixed-capacity ASCII strings (no allocation).

use core::fmt;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Str<const N: usize> {
    len: u8,
    b: [u8; N],
}

impl<const N: usize> Default for Str<N> {
    fn default() -> Self { Str { len: 0, b: [b' '; N] } }
}

impl<const N: usize> Str<N> {
    pub fn new() -> Self { Self::default() }

    /// From device bytes: stops at NUL, maps non-printables to '?', trims trailing spaces.
    pub fn from_device(bytes: &[u8]) -> Self {
        let mut s = Self::default();
        for &c in bytes {
            if c == 0 { break; }
            s.push(if (0x20..0x7F).contains(&c) { c } else { b'?' });
        }
        while s.len > 0 && s.b[s.len as usize - 1] == b' ' { s.len -= 1; }
        s
    }

    pub fn from_str(t: &str) -> Self { let mut s = Self::default(); s.push_str(t); s }
    pub fn push(&mut self, c: u8) { if (self.len as usize) < N { self.b[self.len as usize] = c; self.len += 1; } }
    pub fn push_str(&mut self, t: &str) { for c in t.bytes() { self.push(c); } }
    pub fn as_bytes(&self) -> &[u8] { &self.b[..self.len as usize] }
    pub fn len(&self) -> usize { self.len as usize }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    pub fn clear(&mut self) { self.len = 0; }
}

impl<const N: usize> fmt::Write for Str<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result { self.push_str(s); Ok(()) }
}

impl<const N: usize> fmt::Debug for Str<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"")?;
        for &c in self.as_bytes() { write!(f, "{}", c as char)?; }
        write!(f, "\"")
    }
}

/// `format!` into a fixed string.
#[macro_export]
macro_rules! sfmt {
    ($n:literal, $($arg:tt)*) => {{
        let mut s = $crate::text::Str::<$n>::new();
        let _ = core::fmt::Write::write_fmt(&mut s, format_args!($($arg)*));
        s
    }};
}

pub type Name = Str<32>;
pub type Line = Str<40>;
pub type Short = Str<16>;
