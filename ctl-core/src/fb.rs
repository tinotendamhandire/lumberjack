//! 240×64 one-bit framebuffer: what the LCD shows. The firmware pushes it to the panel; the simulator paints it.

use crate::font;

pub const W: i32 = 240;
pub const H: i32 = 64;
const BYTES: usize = (W * H / 8) as usize;

#[derive(Clone)]
pub struct Frame {
    /// Row-major, 1 bit per pixel, bit (y*W + x). 1 = dark (lit segment).
    pub bits: [u8; BYTES],
}

impl Default for Frame {
    fn default() -> Self { Frame { bits: [0; BYTES] } }
}

impl Frame {
    pub fn clear(&mut self) { self.bits = [0; BYTES]; }

    pub fn get(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x >= W || y >= H { return false; }
        let i = (y * W + x) as usize;
        self.bits[i / 8] & (1 << (i % 8)) != 0
    }

    pub fn set(&mut self, x: i32, y: i32, on: bool) {
        if x < 0 || y < 0 || x >= W || y >= H { return; }
        let i = (y * W + x) as usize;
        if on { self.bits[i / 8] |= 1 << (i % 8) } else { self.bits[i / 8] &= !(1 << (i % 8)) }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, on: bool) {
        for j in y.max(0)..(y + h).min(H) {
            for i in x.max(0)..(x + w).min(W) { self.set(i, j, on); }
        }
    }

    pub fn outline(&mut self, x: i32, y: i32, w: i32, h: i32, on: bool) {
        self.rect(x, y, w, 1, on);
        self.rect(x, y + h - 1, w, 1, on);
        self.rect(x, y, 1, h, on);
        self.rect(x + w - 1, y, 1, h, on);
    }

    /// Width in pixels of `s` at `scale` (no trailing gap).
    pub fn text_w(s: &[u8], scale: i32) -> i32 {
        if s.is_empty() { 0 } else { s.len() as i32 * font::CELL_W * scale - scale }
    }

    /// Draws `s` with its top-left corner at (x, y). Returns the x after the last character.
    pub fn text(&mut self, x: i32, y: i32, s: &[u8], scale: i32, on: bool) -> i32 {
        let mut cx = x;
        for &c in s {
            if cx >= W { break; }
            if cx + font::CELL_W * scale > 0 {
                let g = font::glyph(c);
                for (col, bits) in g.iter().enumerate() {
                    for row in 0..font::GLYPH_H {
                        if bits & (1 << row) != 0 {
                            self.rect(cx + col as i32 * scale, y + row * scale, scale, scale, on);
                        }
                    }
                }
            }
            cx += font::CELL_W * scale;
        }
        cx
    }

    /// Right-aligned text ending at `right` (exclusive).
    pub fn text_r(&mut self, right: i32, y: i32, s: &[u8], scale: i32, on: bool) {
        let w = Self::text_w(s, scale);
        self.text(right - w, y, s, scale, on);
    }

    pub fn text_c(&mut self, y: i32, s: &[u8], scale: i32, on: bool) {
        let w = Self::text_w(s, scale);
        self.text((W - w) / 2, y, s, scale, on);
    }

    pub fn lit_count(&self) -> u32 { self.bits.iter().map(|b| b.count_ones()).sum() }
}
