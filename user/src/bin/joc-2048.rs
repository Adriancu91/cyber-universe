//! 2048 (P6-TUF-77, coada #76 of the TUF lab): a 4 x 4 board of numbers; the arrows (or the buttons under the board)
//! slide every tile that way, two equal tiles that meet become one with their sum, and after each move a new 2 (or,
//! rarely, 4) appears in a free square. The goal is a 2048 tile; the game ends when no move changes the board.
//! N or the "Joc nou" button starts again; Esc closes. The best score of the session stays in the window's title line.
//!   joc-2048                       the window          joc-2048 --samanta <n>   the same game every time (tests)
//!   joc-2048 --verifica            checks the sliding rules and ends (0 = good)
//! Inspiration (ideas only): the sliding-number puzzle games of phones; the rules are common knowledge. Our own code.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../noroc.rs"]
mod noroc;

use alloc::format;
use alloc::string::String;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{error_text, println};
use noroc::Rng;

cyber_user::entry!(main);
cyber_user::heap!(64 * 1024);

const W: usize = 440;
const H: usize = 600;
const CELL: usize = 96;
const GAP: usize = 8;
const BOARD_X: usize = 16;
const BOARD_Y: usize = 76;
const BOARD: usize = 4 * CELL + 5 * GAP;
/// The buttons under the board: (x, y, w, h, label, what it does).
const BTN_Y: usize = BOARD_Y + BOARD + 14;
const BUTTONS: [(usize, usize, usize, usize, &str, Dir); 4] = [
    (BOARD_X, BTN_Y, 70, 40, "<", Dir::Left),
    (BOARD_X + 78, BTN_Y, 70, 40, "^", Dir::Up),
    (BOARD_X + 156, BTN_Y, 70, 40, "v", Dir::Down),
    (BOARD_X + 234, BTN_Y, 70, 40, ">", Dir::Right),
];
const NEW: (usize, usize, usize, usize) = (BOARD_X + 312, BTN_Y, 96, 40);

const BG: u32 = 0x00_FA_F6_EE;
const FRAME: u32 = 0x00_9C_8E_80;
const EMPTY: u32 = 0x00_C8_BC_AE;
const DARK_TEXT: u32 = 0x00_5C_50_44;
const LIGHT_TEXT: u32 = 0x00_FF_FF_FF;
const BUTTON: u32 = 0x00_20_70_C0;

static mut PIXELS: [u32; W * H] = [0; W * H];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    fn name(self) -> &'static str {
        match self {
            Dir::Left => "stanga",
            Dir::Right => "dreapta",
            Dir::Up => "sus",
            Dir::Down => "jos",
        }
    }
}

/// One line slid towards its start: the tiles packed, equal neighbours merged once each. (new line, points won).
fn slide(line: [u32; 4]) -> ([u32; 4], u32) {
    let mut out = [0u32; 4];
    let (mut n, mut points) = (0, 0);
    let mut last_merged = false;
    for v in line.into_iter().filter(|&v| v != 0) {
        if n > 0 && out[n - 1] == v && !last_merged {
            out[n - 1] *= 2;
            points += out[n - 1];
            last_merged = true;
        } else {
            out[n] = v;
            n += 1;
            last_merged = false;
        }
    }
    (out, points)
}

struct Game {
    cells: [[u32; 4]; 4],
    score: u32,
    best: u32,
    moves: u32,
    won: bool,
    over: bool,
    rng: Rng,
}

impl Game {
    fn new(rng: Rng, best: u32) -> Game {
        let mut g = Game { cells: [[0; 4]; 4], score: 0, best, moves: 0, won: false, over: false, rng };
        g.add_tile();
        g.add_tile();
        g
    }

    fn free(&self) -> usize {
        self.cells.iter().flatten().filter(|&&v| v == 0).count()
    }

    fn largest(&self) -> u32 {
        self.cells.iter().flatten().copied().max().unwrap_or(0)
    }

    /// A 2 (nine times in ten) or a 4 in a free square.
    fn add_tile(&mut self) {
        let free = self.free();
        if free == 0 {
            return;
        }
        let mut k = self.rng.below(free);
        let value = if self.rng.below(10) == 0 { 4 } else { 2 };
        for v in self.cells.iter_mut().flatten() {
            if *v == 0 {
                if k == 0 {
                    *v = value;
                    return;
                }
                k -= 1;
            }
        }
    }

    /// The board after a move (without the new tile) and the points; the board is the same when nothing moves.
    fn moved(cells: &[[u32; 4]; 4], dir: Dir) -> ([[u32; 4]; 4], u32) {
        let mut out = *cells;
        let mut points = 0;
        for i in 0..4 {
            // The line read from the side the tiles go to.
            let at = |k: usize| -> (usize, usize) {
                match dir {
                    Dir::Left => (i, k),
                    Dir::Right => (i, 3 - k),
                    Dir::Up => (k, i),
                    Dir::Down => (3 - k, i),
                }
            };
            let line = [0, 1, 2, 3].map(|k| {
                let (r, c) = at(k);
                cells[r][c]
            });
            let (new, p) = slide(line);
            points += p;
            for (k, v) in new.into_iter().enumerate() {
                let (r, c) = at(k);
                out[r][c] = v;
            }
        }
        (out, points)
    }

    fn can_move(&self) -> bool {
        [Dir::Left, Dir::Right, Dir::Up, Dir::Down].into_iter().any(|d| Game::moved(&self.cells, d).0 != self.cells)
    }

    fn play(&mut self, dir: Dir) {
        if self.over {
            return;
        }
        let (new, points) = Game::moved(&self.cells, dir);
        if new == self.cells {
            println!("2048: {}: nu se misca nimic", dir.name());
            return;
        }
        self.cells = new;
        self.score += points;
        self.best = self.best.max(self.score);
        self.moves += 1;
        self.add_tile();
        println!("2048: {}: scor {}, cea mai mare piesa {}, libere {}", dir.name(), self.score, self.largest(), self.free());
        if !self.won && self.largest() >= 2048 {
            self.won = true;
            println!("2048: ai ajuns la 2048 in {} mutari", self.moves);
        }
        if !self.can_move() {
            self.over = true;
            println!("2048: joc terminat: scor {}, cea mai mare piesa {}, {} mutari", self.score, self.largest(), self.moves);
        }
    }

    fn colour(v: u32) -> u32 {
        match v {
            0 => EMPTY,
            2 => 0x00_EE_E4_DA,
            4 => 0x00_EC_E0_C8,
            8 => 0x00_F2_B1_79,
            16 => 0x00_F5_95_63,
            32 => 0x00_F6_7C_5F,
            64 => 0x00_F6_5E_3B,
            128 => 0x00_ED_CF_72,
            256 => 0x00_ED_CC_61,
            512 => 0x00_ED_C8_50,
            1024 => 0x00_ED_C5_3F,
            2048 => 0x00_ED_C2_2E,
            _ => 0x00_3C_3A_32,
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.text(BOARD_X, 14, "2048", DARK_TEXT, 4);
        c.text(BOARD_X + 150, 16, &format!("Scor {}", self.score), DARK_TEXT, 2);
        c.text(BOARD_X + 150, 40, &format!("Cel mai bun {}", self.best), DARK_TEXT, 1);
        c.fill(BOARD_X, BOARD_Y, BOARD, BOARD, FRAME);
        for (r, row) in self.cells.iter().enumerate() {
            for (col, &v) in row.iter().enumerate() {
                let (x, y) = (BOARD_X + GAP + col * (CELL + GAP), BOARD_Y + GAP + r * (CELL + GAP));
                c.fill(x, y, CELL, CELL, Game::colour(v));
                if v != 0 {
                    let text = format!("{}", v);
                    let scale = if text.len() <= 2 { 5 } else if text.len() == 3 { 4 } else { 3 };
                    let (tw, th) = (text.len() * 6 * scale, 8 * scale);
                    c.text(x + (CELL - tw) / 2, y + (CELL - th) / 2, &text, if v <= 4 { DARK_TEXT } else { LIGHT_TEXT }, scale);
                }
            }
        }
        for (x, y, w, h, label, _) in BUTTONS {
            c.fill(x, y, w, h, BUTTON);
            c.text(x + (w - 12) / 2, y + 12, label, LIGHT_TEXT, 2);
        }
        let (x, y, w, h) = NEW;
        c.fill(x, y, w, h, FRAME);
        c.text(x + 6, y + 16, "Joc nou (N)", LIGHT_TEXT, 1);
        let status: String = if self.over {
            format!("Gata: nicio mutare. Scor {}. N = joc nou", self.score)
        } else if self.won {
            String::from("Ai ajuns la 2048! Poti continua.")
        } else {
            String::from("Sagetile sau butoanele muta piesele; Esc inchide")
        };
        c.text(BOARD_X, H - 22, &status, DARK_TEXT, 1);
        win.present_all(c);
    }
}

/// `--verifica`: the sliding rules on known lines.
fn check() -> i64 {
    let cases: [([u32; 4], [u32; 4], u32); 6] = [
        ([2, 2, 2, 2], [4, 4, 0, 0], 8),
        ([2, 2, 4, 0], [4, 4, 0, 0], 4),
        ([4, 0, 4, 4], [8, 4, 0, 0], 8),
        ([0, 0, 0, 2], [2, 0, 0, 0], 0),
        ([2, 4, 8, 16], [2, 4, 8, 16], 0),
        ([8, 8, 16, 0], [16, 16, 0, 0], 16),
    ];
    for (line, want, points) in cases {
        let got = slide(line);
        if got != (want, points) {
            println!("2048: verificare: {:?} -> {:?}, trebuia {:?} {}", line, got, want, points);
            return 1;
        }
    }
    let cells = [[2, 0, 0, 2], [0, 4, 4, 0], [0, 0, 0, 0], [2, 0, 0, 0]];
    let (up, _) = Game::moved(&cells, Dir::Up);
    if up != [[4, 4, 4, 2], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]] {
        println!("2048: verificare: sus gresit: {:?}", up);
        return 1;
    }
    println!("2048: verificare OK ({} linii, o tabla)", cases.len());
    0
}

fn main() -> i64 {
    if cyber_user::args().nth(1) == Some("--verifica") {
        return check();
    }
    let win = match Window::open("2048", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("2048: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut g = Game::new(Rng::new(noroc::seed_arg()), 0);
    println!("2048: joc nou");
    g.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let dir = match e {
            Event::Key('\u{1b}') => break,
            Event::Key(KEY_LEFT) | Event::Key('a') => Some(Dir::Left),
            Event::Key(KEY_RIGHT) | Event::Key('d') => Some(Dir::Right),
            Event::Key(KEY_UP) | Event::Key('w') => Some(Dir::Up),
            Event::Key(KEY_DOWN) | Event::Key('s') => Some(Dir::Down),
            Event::Key('n') | Event::Key('N') => {
                let rng = Rng::new(Some(g.rng.next()));
                g = Game::new(rng, g.best);
                println!("2048: joc nou");
                None
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                let (nx, ny, nw, nh) = NEW;
                if x >= nx && x < nx + nw && y >= ny && y < ny + nh {
                    let rng = Rng::new(Some(g.rng.next()));
                    g = Game::new(rng, g.best);
                    println!("2048: joc nou");
                    None
                } else {
                    BUTTONS.iter().find(|b| x >= b.0 && x < b.0 + b.2 && y >= b.1 && y < b.1 + b.3).map(|b| b.5)
                }
            }
            _ => None,
        };
        if let Some(d) = dir {
            g.play(d);
        }
        g.draw(&mut c, &win);
    }
    0
}
