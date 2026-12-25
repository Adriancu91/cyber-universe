//! Screens made by a program, for the tests and the measurement: a desktop with windows, text and a pointer. The letters
//! are not a font: shapes of 5 x 7 points drawn from each letter's number, as dense as real ones.
#![allow(dead_code)]

use cyber_telecomanda::Move;

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

impl Picture {
    pub fn new(w: usize, h: usize, c: u32) -> Picture {
        Picture { w, h, px: vec![c; w * h] }
    }
    pub fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: u32) {
        for r in y..(y + h).min(self.h) {
            self.px[r * self.w + x.min(self.w)..r * self.w + (x + w).min(self.w)].fill(c);
        }
    }
    pub fn text(&mut self, x: usize, y: usize, s: &str, c: u32, k: usize) {
        for (i, ch) in s.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let shape = (ch as u64 + 7).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5bd1_e995_1234_5678;
            for p in 0..35 {
                if shape >> p & 1 != 0 && shape >> (p + 13) & 3 != 0 {
                    self.fill(x + i * 6 * k + p % 5 * k, y + p / 5 * k, k, k, c);
                }
            }
        }
    }
    fn draw(&mut self, x: usize, y: usize, from: &Picture) {
        for r in 0..from.h.min(self.h.saturating_sub(y)) {
            let n = from.w.min(self.w.saturating_sub(x));
            self.px[(y + r) * self.w + x..][..n].copy_from_slice(&from.px[r * from.w..][..n]);
        }
    }
}

pub struct Window {
    pub x: usize,
    pub y: usize,
    pub pic: Picture,
}

pub struct Desktop {
    pub w: usize,
    pub h: usize,
    pub windows: Vec<Window>,
    pub pointer: (usize, usize),
    pub rng: Rng,
}

const WORDS: [&str; 16] =
    ["cargo", "build", "ecran", "placa", "pasul", "0x00ff", "gata", "test:", "OK", "nucleu", "memorie", "12.345", "retea", "fereastra", "->", "stare"];
pub const LINE: usize = 22;

pub fn words(rng: &mut Rng, letters: usize) -> String {
    let mut s = String::new();
    while s.len() < letters {
        s.push_str(WORDS[rng.below(16)]);
        s.push(' ');
    }
    s.truncate(letters);
    s
}

fn window(w: usize, h: usize, bg: u32, title: &str) -> Picture {
    let mut p = Picture::new(w, h, bg);
    p.fill(0, 0, w, 22, 0x2070C0);
    p.text(8, 7, title, 0xFFFFFF, 1);
    p.fill(w - 19, 3, 16, 16, 0xC03838);
    p
}

/// A photo-like picture: smooth colors with a little noise.
pub fn photo(w: usize, h: usize, rng: &mut Rng) -> Picture {
    let (a, b) = (rng.below(200) + 40, rng.below(200) + 40);
    let mut p = Picture::new(w, h, 0);
    for y in 0..h {
        for x in 0..w {
            let n = rng.below(7);
            let v = |k: usize| ((x * a / w + y * b / h + k + n) % 256) as u32;
            p.px[y * w + x] = v(0) << 16 | v(40) << 8 | v(90);
        }
    }
    p
}

impl Desktop {
    /// Windows 0 = terminal, 1 = editor, 2 = files.
    pub fn new(w: usize, h: usize) -> Desktop {
        let mut rng = Rng(0x1234_5678_9abc_def1);
        let mut term = window(w / 2, h * 6 / 10, 0x101418, "Terminal");
        for l in 0..(term.h - 30) / LINE {
            let n = 20 + rng.below(term.w / 12 - 24);
            term.text(8, 28 + l * LINE, &words(&mut rng, n), 0xC8D0D8, 2);
        }
        let mut edit = window(w * 4 / 10, h / 2, 0xF0F0F0, "Editor");
        for l in 0..(edit.h - 60) / 12 {
            let n = 10 + rng.below(edit.w / 6 - 14);
            edit.text(8, 28 + l * 12, &words(&mut rng, n), 0x202020, 1);
        }
        let mut files = window(w * 3 / 10, h * 4 / 10, 0xF0F0F0, "Fisiere");
        for l in 0..(files.h - 30) / 24 {
            files.fill(8, 28 + l * 24, 18, 18, 0x404040 + rng.below(0xA0A0A0) as u32);
            files.text(34, 34 + l * 24, &words(&mut rng, 24), 0x202020, 1);
        }
        let windows = vec![
            Window { x: w / 30, y: h / 20, pic: term },
            Window { x: w * 55 / 100, y: h / 12, pic: edit },
            Window { x: w * 6 / 10, y: h * 55 / 100, pic: files },
        ];
        Desktop { w, h, windows, pointer: (w / 2, h / 2), rng }
    }

    /// The terminal goes up `lines` lines, new text comes at the bottom.
    pub fn scroll(&mut self, lines: usize) {
        for _ in 0..lines {
            let t = &mut self.windows[0].pic;
            let (w, h) = (t.w, t.h);
            let rows = (h - 30) / LINE;
            t.px.copy_within((28 + LINE) * w..(28 + rows * LINE) * w, 28 * w);
            t.fill(0, 28 + (rows - 1) * LINE, w, LINE, 0x101418);
            let n = 20 + self.rng.below(w / 12 - 24);
            let s = words(&mut self.rng, n);
            self.windows[0].pic.text(8, 28 + (rows - 1) * LINE, &s, 0xC8D0D8, 2);
        }
    }

    /// Drags window `i`; the hint the window server would give.
    pub fn drag(&mut self, i: usize, dx: isize, dy: isize) -> Move {
        let win = &mut self.windows[i];
        let (sx, sy) = (win.x, win.y);
        win.x = (sx as isize + dx).clamp(0, (self.w - win.pic.w) as isize) as usize;
        win.y = (sy as isize + dy).clamp(0, (self.h - win.pic.h) as isize) as usize;
        self.pointer = (win.x + 60, win.y + 10);
        Move { sx: sx as u16, sy: sy as u16, dx: win.x as u16, dy: win.y as u16, w: win.pic.w as u16, h: win.pic.h as u16 }
    }

    pub fn show(&self) -> Vec<u32> {
        let mut s = Picture::new(self.w, self.h, 0x182838);
        s.fill(0, self.h - 32, self.w, 32, 0x202830);
        s.text(12, self.h - 22, "Meniu   Terminal   Editor   Fisiere", 0xE0E8F0, 1);
        for win in &self.windows {
            s.draw(win.x, win.y, &win.pic);
        }
        for r in 0..16 {
            for c in 0..=r.min(10) {
                let (x, y) = (self.pointer.0 + c, self.pointer.1 + r);
                if x < self.w && y < self.h {
                    s.px[y * self.w + x] = if c == 0 || c == r.min(10) { 0 } else { 0xFFFFFF };
                }
            }
        }
        s.px
    }
}

/// How many bytes today's `CEC2` frame has for the change from `old` to `new` (`None` = the first frame): 20, then for each
/// changed 64 x 64 tile 17 + the smaller of 4 bytes a pixel and 4 + 6 bytes a run of one color.
pub fn cec2_bytes(old: Option<&[u32]>, new: &[u32], w: usize, h: usize) -> usize {
    let mut n = 20;
    for ty in (0..h).step_by(64) {
        for tx in (0..w).step_by(64) {
            let (tw, th) = (64.min(w - tx), 64.min(h - ty));
            let row = |p: &'_ [u32], y: usize| p[y * w + tx..y * w + tx + tw].to_vec();
            if old.is_some_and(|o| (ty..ty + th).all(|y| row(o, y) == row(new, y))) {
                continue;
            }
            let all: Vec<u32> = (ty..ty + th).flat_map(|y| row(new, y)).collect();
            let runs = 1 + all.windows(2).filter(|p| p[0] != p[1]).count();
            n += 17 + (4 * all.len()).min(4 + 6 * runs);
        }
    }
    n
}
