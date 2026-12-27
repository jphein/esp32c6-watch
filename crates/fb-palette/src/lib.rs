#![no_std]

pub const SLOTS: usize = 16;

pub const fn packed_len(pixels: usize) -> usize {
    pixels.div_ceil(2)
}

pub struct Palette {
    entries: [u16; SLOTS],
    used: u8,
    last: (u16, u8),
}

impl Palette {
    pub const fn new(initial: u16) -> Self {
        let mut entries = [0u16; SLOTS];
        entries[0] = initial;
        Self { entries, used: 1, last: (initial, 0) }
    }

    pub fn reset_to(&mut self, raw: u16) {
        *self = Self::new(raw);
    }

    pub fn entries(&self) -> &[u16; SLOTS] {
        &self.entries
    }

    pub fn index_of(&mut self, raw: u16) -> u8 {
        if self.last.0 == raw {
            return self.last.1;
        }
        let used = self.used as usize;
        let idx = match self.entries[..used].iter().position(|&e| e == raw) {
            Some(i) => i as u8,
            None if used < SLOTS => {
                self.entries[used] = raw;
                self.used += 1;
                used as u8
            }
            None => nearest(&self.entries, raw),
        };
        self.last = (raw, idx);
        idx
    }
}

fn nearest(entries: &[u16; SLOTS], raw: u16) -> u8 {
    let mut best = 0u8;
    let mut best_d = u32::MAX;
    for (i, &e) in entries.iter().enumerate() {
        let d = distance(e, raw);
        if d < best_d {
            best_d = d;
            best = i as u8;
        }
    }
    best
}

fn distance(a: u16, b: u16) -> u32 {
    let channel = |v: u16, shift: u16, mask: u16, scale: i32| ((v >> shift) & mask) as i32 * scale;
    let dr = channel(a, 11, 0x1f, 2) - channel(b, 11, 0x1f, 2);
    let dg = channel(a, 5, 0x3f, 1) - channel(b, 5, 0x3f, 1);
    let db = channel(a, 0, 0x1f, 2) - channel(b, 0, 0x1f, 2);
    (dr * dr + dg * dg + db * db) as u32
}

pub fn get(buf: &[u8], i: usize) -> u8 {
    let byte = buf[i >> 1];
    if i & 1 == 0 { byte & 0x0f } else { byte >> 4 }
}

pub fn put(buf: &mut [u8], i: usize, idx: u8) {
    let byte = &mut buf[i >> 1];
    *byte = if i & 1 == 0 {
        (*byte & 0xf0) | (idx & 0x0f)
    } else {
        (*byte & 0x0f) | (idx << 4)
    };
}

pub fn fill(buf: &mut [u8], start: usize, end: usize, idx: u8) {
    let mut i = start;
    if i < end && i & 1 == 1 {
        put(buf, i, idx);
        i += 1;
    }
    let whole_end = i + (end.saturating_sub(i) & !1);
    buf[i >> 1..whole_end >> 1].fill((idx & 0x0f) * 0x11);
    if whole_end < end {
        put(buf, whole_end, idx);
    }
}
