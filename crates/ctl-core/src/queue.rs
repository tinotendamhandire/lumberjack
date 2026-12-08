//! Request queue: at most one request waiting for an answer, user actions first, duplicates merged.

use crate::cmd::Cmd;

const CAP: usize = 48;

#[derive(Clone, Copy, Debug)]
pub struct Outstanding {
    pub cmd: Cmd,
    pub sent: u32,
    pub tries: u8,
}

pub struct Queue {
    buf: [Cmd; CAP],
    len: usize,
    pub out: Option<Outstanding>,
    /// Earliest time the next request may go out.
    pub next_at: u32,
    /// Consecutive requests that got no answer.
    pub misses: u8,
    /// When the last answer arrived.
    pub last_reply_at: u32,
}

impl Default for Queue {
    fn default() -> Self { Queue { buf: [Cmd::Hello; CAP], len: 0, out: None, next_at: 0, misses: 0, last_reply_at: 0 } }
}

impl Queue {
    pub fn len(&self) -> usize { self.len }
    pub fn is_idle(&self) -> bool { self.len == 0 && self.out.is_none() }
    pub fn items(&self) -> &[Cmd] { &self.buf[..self.len] }

    pub fn contains(&self, c: Cmd) -> bool {
        self.items().contains(&c) || self.out.map_or(false, |o| o.cmd == c)
    }

    pub fn clear(&mut self) { self.len = 0; self.out = None; }

    fn insert(&mut self, at: usize, c: Cmd) {
        if self.len == CAP {
            // Full: drop the last background read to make room for a user action, else drop this one.
            if !c.is_user_action() { return; }
            match self.buf[..self.len].iter().rposition(|x| !x.is_user_action()) {
                Some(i) => { self.buf.copy_within(i + 1..self.len, i); self.len -= 1; }
                None => return,
            }
        }
        let at = at.min(self.len);
        self.buf.copy_within(at..self.len, at + 1);
        self.buf[at] = c;
        self.len += 1;
    }

    /// Queue `c`. Same request already waiting: dropped. Parameter writes and pedal moves to the same
    /// target replace the waiting one (so fast knob turns send the latest value, not every step), and so
    /// do preset and scene changes (stamping through presets loads only the last one pressed).
    pub fn push(&mut self, c: Cmd) {
        let n = self.len;
        for x in self.buf[..n].iter_mut() {
            match (*x, c) {
                (Cmd::SetParam { block: b1, param: p1, .. }, Cmd::SetParam { block: b2, param: p2, .. }) if b1 == b2 && p1 == p2 => { *x = c; return; }
                (Cmd::Exp { id: a, .. }, Cmd::Exp { id: b, .. }) if a == b => { *x = c; return; }
                (Cmd::SelectPreset(_), Cmd::SelectPreset(_)) | (Cmd::SelectScene(_), Cmd::SelectScene(_)) => { *x = c; return; }
                _ => {}
            }
        }
        if self.items().contains(&c) { return; }
        if c.is_user_action() {
            let at = self.buf[..n].iter().position(|x| !x.is_user_action()).unwrap_or(n);
            self.insert(at, c);
        } else {
            self.insert(n, c);
        }
    }

    pub fn push_front(&mut self, c: Cmd) {
        if let Some(i) = self.items().iter().position(|&x| x == c) {
            self.buf.copy_within(i + 1..self.len, i);
            self.len -= 1;
        }
        self.insert(0, c);
    }

    pub fn pop(&mut self) -> Option<Cmd> {
        if self.len == 0 { return None; }
        let c = self.buf[0];
        self.buf.copy_within(1..self.len, 0);
        self.len -= 1;
        Some(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_actions_go_first_and_duplicates_merge() {
        let mut q = Queue::default();
        q.push(Cmd::ReadName);
        q.push(Cmd::ReadBlocks);
        q.push(Cmd::ReadName);
        q.push(Cmd::SelectScene(2));
        assert_eq!(q.items(), &[Cmd::SelectScene(2), Cmd::ReadName, Cmd::ReadBlocks]);
        q.push(Cmd::SetParam { block: 106, param: 1, value: 10 });
        q.push(Cmd::SetParam { block: 106, param: 1, value: 20 });
        assert_eq!(q.items()[1], Cmd::SetParam { block: 106, param: 1, value: 20 });
        assert_eq!(q.len(), 4);
    }

    #[test]
    fn latest_preset_and_scene_win() {
        let mut q = Queue::default();
        q.push(Cmd::ReadName);
        q.push(Cmd::SelectPreset(5));
        q.push(Cmd::SelectScene(1));
        q.push(Cmd::SelectPreset(6));
        q.push(Cmd::SelectScene(3));
        assert_eq!(q.items(), &[Cmd::SelectPreset(6), Cmd::SelectScene(3), Cmd::ReadName]);
    }

    #[test]
    fn full_queue_keeps_user_actions() {
        let mut q = Queue::default();
        for i in 0..60 { q.push(Cmd::ReadNameAt(i)); }
        assert_eq!(q.len(), CAP);
        q.push(Cmd::SelectPreset(5));
        assert_eq!(q.items()[0], Cmd::SelectPreset(5));
    }
}
