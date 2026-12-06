//! Mine (P6-TUF-77, coada #76 of the TUF lab): find the mines on a hidden board. A click (or Space / Enter on the
//! square chosen with the arrows) uncovers a square: a number says how many mines touch it, an empty one uncovers its
//! neighbours by itself. F (or a click while the "Steag" button is on) puts or takes a flag (the window server sends
//! programs only the left button). The first square uncovered never has a mine. The
//! game is won when every square without a mine is uncovered. N = a new game; 1 / 2 = small (9 x 9, 10 mines) or
//! large (16 x 16, 40 mines); Esc closes.
//!   mine                          the window          mine --samanta <n>   the same mines every time (tests)
//!   mine --verifica               checks the counting and the uncovering on a fixed board and ends (0 = good)
//! Inspiration (ideas only): the mine-finding puzzle that came with desktop systems; the rules are common knowledge.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../noroc.rs"]
mod noroc;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{error_text, println};
use noroc::Rng;

cyber_user::entry!(main);
cyber_user::heap!(64 * 1024);

const W: usize = 16 * 30 + 32;
const H: usize = 16 * 30 + 110;
const TOP: usize = 56;
const LEFT: usize = 16;
/// (side, mines) of the two sizes.
const SIZES: [(usize, usize); 2] = [(9, 10), (16, 40)];
/// The button that makes clicks put flags.
const FLAG_BTN: (usize, usize, usize, usize) = (W - 16 - 96, 10, 96, 34);

const BG: u32 = 0x00_E4_E8_EC;
const HIDDEN: u32 = 0x00_9A_AC_BE;
const HIDDEN_EDGE: u32 = 0x00_7A_8C_9E;
const OPEN: u32 = 0x00_F6_F8_FA;
const PICK: u32 = 0x00_20_70_C0;
const TEXT: u32 = 0x00_10_18_20;
const MINE: u32 = 0x00_20_20_20;
const BOOM: u32 = 0x00_E0_40_40;
const FLAG: u32 = 0x00_D0_30_30;
/// The colours of the numbers 1..8.
const NUMBERS: [u32; 8] = [0x00_20_50_D0, 0x00_20_80_30, 0x00_C0_30_30, 0x00_20_20_80, 0x00_80_20_20, 0x00_20_80_80, 0x00_20_20_20, 0x00_70_70_70];

static mut PIXELS: [u32; W * H] = [0; W * H];

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// No square uncovered yet (the mines are not placed).
    Fresh,
    Playing,
    Won,
    Lost,
}

struct Game {
    side: usize,
    mines: usize,
    mine: Vec<bool>,
    open: Vec<bool>,
    flag: Vec<bool>,
    cursor: (usize, usize),
    state: State,
    /// The mine that was hit.
    boom: Option<usize>,
    moves: u32,
    /// Clicks put flags instead of uncovering.
    flag_mode: bool,
    rng: Rng,
}

impl Game {
    fn new(size: usize, rng: Rng) -> Game {
        let (side, mines) = SIZES[size];
        let n = side * side;
        Game { side, mines, mine: vec![false; n], open: vec![false; n], flag: vec![false; n], cursor: (side / 2, side / 2), state: State::Fresh, boom: None, moves: 0, flag_mode: false, rng }
    }

    /// The side of a square: the board is always 480 pixels wide.
    fn cell(&self) -> usize {
        16 * 30 / self.side
    }

    fn neighbours(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let (r, c) = ((i / self.side) as isize, (i % self.side) as isize);
        let side = self.side as isize;
        (-1..=1).flat_map(move |dr| (-1..=1).map(move |dc| (r + dr, c + dc))).filter(move |&(rr, cc)| (rr, cc) != (r, c) && rr >= 0 && cc >= 0 && rr < side && cc < side).map(move |(rr, cc)| (rr * side + cc) as usize)
    }

    fn count(&self, i: usize) -> usize {
        self.neighbours(i).filter(|&j| self.mine[j]).count()
    }

    /// The mines, away from `first` and its neighbours (so that the first square opens a little area).
    fn place(&mut self, first: usize) {
        let keep: Vec<usize> = core::iter::once(first).chain(self.neighbours(first)).collect();
        let mut placed = 0;
        while placed < self.mines {
            let i = self.rng.below(self.side * self.side);
            if !self.mine[i] && !keep.contains(&i) {
                self.mine[i] = true;
                placed += 1;
            }
        }
    }

    /// Uncovers `i` and, for an empty square, everything around it; the squares uncovered.
    fn uncover(&mut self, i: usize) -> usize {
        let mut todo = vec![i];
        let mut n = 0;
        while let Some(j) = todo.pop() {
            if self.open[j] || self.flag[j] {
                continue;
            }
            self.open[j] = true;
            n += 1;
            if !self.mine[j] && self.count(j) == 0 {
                todo.extend(self.neighbours(j).filter(|&k| !self.open[k]));
            }
        }
        n
    }

    fn reveal(&mut self, i: usize) {
        if matches!(self.state, State::Won | State::Lost) || self.flag[i] || self.open[i] {
            return;
        }
        if self.state == State::Fresh {
            self.place(i);
            self.state = State::Playing;
        }
        self.moves += 1;
        let (r, c) = (i / self.side, i % self.side);
        if self.mine[i] {
            self.open[i] = true;
            self.boom = Some(i);
            self.state = State::Lost;
            println!("mine: PIERDUT la {},{} dupa {} mutari", r + 1, c + 1, self.moves);
            return;
        }
        let n = self.uncover(i);
        let left = self.open.iter().zip(&self.mine).filter(|(o, m)| !**o && !**m).count();
        println!("mine: descopar {},{}: {} patrate, mai sunt {}", r + 1, c + 1, n, left);
        if left == 0 {
            self.state = State::Won;
            println!("mine: CASTIGAT in {} mutari ({} mine)", self.moves, self.mines);
        }
    }

    fn toggle_flag(&mut self, i: usize) {
        if self.state == State::Playing && !self.open[i] {
            self.flag[i] = !self.flag[i];
            println!("mine: steag {},{} {}", i / self.side + 1, i % self.side + 1, if self.flag[i] { "pus" } else { "scos" });
        }
    }

    /// The square under (x, y) of the window.
    fn at(&self, x: usize, y: usize) -> Option<usize> {
        let s = self.cell();
        if x < LEFT || y < TOP || x >= LEFT + self.side * s || y >= TOP + self.side * s {
            return None;
        }
        Some((y - TOP) / s * self.side + (x - LEFT) / s)
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        let s = self.cell();
        c.fill(0, 0, W, H, BG);
        let flags = self.flag.iter().filter(|&&f| f).count();
        c.text(LEFT, 12, "Mine", TEXT, 3);
        c.text(LEFT + 110, 20, &format!("{} mine, {} steaguri", self.mines, flags), TEXT, 1);
        let (bx, by, bw, bh) = FLAG_BTN;
        c.fill(bx, by, bw, bh, if self.flag_mode { FLAG } else { HIDDEN_EDGE });
        c.text(bx + 12, by + 10, if self.flag_mode { "Steag: DA" } else { "Steag: nu" }, 0x00_FF_FF_FF, 1);
        for i in 0..self.side * self.side {
            let (r, col) = (i / self.side, i % self.side);
            let (x, y) = (LEFT + col * s, TOP + r * s);
            if self.open[i] {
                c.fill(x, y, s, s, if self.boom == Some(i) { BOOM } else { HIDDEN_EDGE });
                c.fill(x + 1, y + 1, s - 2, s - 2, if self.boom == Some(i) { BOOM } else { OPEN });
                if self.mine[i] {
                    c.fill(x + s / 3, y + s / 3, s - 2 * (s / 3), s - 2 * (s / 3), MINE);
                } else {
                    let n = self.count(i);
                    if n > 0 {
                        let scale = if s >= 40 { 3 } else { 2 };
                        c.text(x + (s - 5 * scale) / 2, y + (s - 7 * scale) / 2, &format!("{}", n), NUMBERS[n - 1], scale);
                    }
                }
            } else {
                c.fill(x, y, s, s, HIDDEN_EDGE);
                c.fill(x + 1, y + 1, s - 3, s - 3, HIDDEN);
                if self.flag[i] {
                    c.fill(x + s / 3, y + s / 5, 3, s - 2 * (s / 5), TEXT);
                    c.fill(x + s / 3 + 3, y + s / 5, s / 3, s / 4, FLAG);
                } else if self.state == State::Lost && self.mine[i] {
                    c.fill(x + s / 3, y + s / 3, s - 2 * (s / 3), s - 2 * (s / 3), MINE);
                }
            }
            if (r, col) == self.cursor {
                for (fx, fy, fw, fh) in [(x, y, s, 2), (x, y + s - 2, s, 2), (x, y, 2, s), (x + s - 2, y, 2, s)] {
                    c.fill(fx, fy, fw, fh, PICK);
                }
            }
        }
        let status: String = match self.state {
            State::Fresh => String::from("Clic = descopera; F sau butonul Steag = steaguri; 1/2 = marime, N = joc nou"),
            State::Playing => String::from("Sagetile + Spatiu descopera, F = steag; Esc inchide"),
            State::Won => format!("Ai gasit toate minele in {} mutari! N = joc nou", self.moves),
            State::Lost => String::from("Bum! Ai calcat pe o mina. N = joc nou"),
        };
        c.text(LEFT, TOP + self.side * s + 16, &status, TEXT, 1);
        win.present_all(c);
    }
}

/// `--verifica`: a fixed 9 x 9 board with mines in two corners.
fn check() -> i64 {
    let mut g = Game::new(0, Rng::new(Some(1)));
    g.mine[0] = true;
    g.mine[80] = true;
    g.state = State::Playing;
    let counts = (g.count(1), g.count(10), g.count(40), g.count(79));
    if counts != (1, 1, 0, 1) {
        println!("mine: verificare: numaratoare gresita {:?}", counts);
        return 1;
    }
    g.reveal(40);
    let open = g.open.iter().filter(|&&o| o).count();
    if open != 79 || g.state != State::Won {
        println!("mine: verificare: descoperite {} (trebuia 79), castigat {}", open, g.state == State::Won);
        return 1;
    }
    let mut g = Game::new(1, Rng::new(Some(7)));
    g.reveal(0);
    let placed = g.mine.iter().filter(|&&m| m).count();
    if placed != 40 || g.mine[0] || g.mine[1] || g.mine[16] || g.mine[17] {
        println!("mine: verificare: {} mine puse, sau una langa primul patrat", placed);
        return 1;
    }
    println!("mine: verificare OK (numaratoare, descoperire, primul patrat ferit)");
    0
}

fn main() -> i64 {
    if cyber_user::args().nth(1) == Some("--verifica") {
        return check();
    }
    let win = match Window::open("Mine", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("mine: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut size = 0;
    let mut g = Game::new(size, Rng::new(noroc::seed_arg()));
    println!("mine: joc nou {}x{}, {} mine", g.side, g.side, g.mines);
    g.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let here = g.cursor.0 * g.side + g.cursor.1;
        match e {
            Event::Key('\u{1b}') => break,
            Event::Key(KEY_LEFT) => g.cursor.1 = g.cursor.1.saturating_sub(1),
            Event::Key(KEY_RIGHT) => g.cursor.1 = (g.cursor.1 + 1).min(g.side - 1),
            Event::Key(KEY_UP) => g.cursor.0 = g.cursor.0.saturating_sub(1),
            Event::Key(KEY_DOWN) => g.cursor.0 = (g.cursor.0 + 1).min(g.side - 1),
            Event::Key(' ') | Event::Key('\n') => g.reveal(here),
            Event::Key('f') | Event::Key('F') => g.toggle_flag(here),
            Event::Key(k @ ('n' | 'N' | '1' | '2')) => {
                if k == '1' || k == '2' {
                    size = if k == '1' { 0 } else { 1 };
                }
                let rng = Rng::new(Some(g.rng.next()));
                let flag_mode = g.flag_mode;
                g = Game::new(size, rng);
                g.flag_mode = flag_mode;
                println!("mine: joc nou {}x{}, {} mine", g.side, g.side, g.mines);
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                let (bx, by, bw, bh) = FLAG_BTN;
                if x >= bx && x < bx + bw && y >= by && y < by + bh {
                    g.flag_mode = !g.flag_mode;
                } else if let Some(i) = g.at(x, y) {
                    g.cursor = (i / g.side, i % g.side);
                    if g.flag_mode {
                        g.toggle_flag(i);
                    } else {
                        g.reveal(i);
                    }
                }
            }
            _ => {}
        }
        g.draw(&mut c, &win);
    }
    0
}
