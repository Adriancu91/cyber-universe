//! The calculator (P6-TUF-17, coada #15 of the TUF lab = O2): normal and scientific in one window, with unit
//! conversions ("5 km in mi", "100 c in f", "1 gib in mb"). The maths is `mate.rs` (functions without a maths library,
//! an expression reader). Type with the keyboard or press the buttons; Enter or "=" computes; the last results stay
//! above (and `ans` is the last one); "deg/rad" switches the angle unit; Esc clears, a second Esc closes.
//! `calculator <expresie>` from the terminal prints the result and ends (for scripts and the agent).
//! Inspiration (ideas only): the desktop calculators with a scientific mode and the "convert" lines of search boxes.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../mate.rs"]
mod mate;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::{error_text, println};
use mate::Angle;

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

const W: usize = 420;
const H: usize = 540;
const DISPLAY_H: usize = 150;
const COLS: usize = 5;
const BTN_W: usize = 76;
const BTN_H: usize = 48;
const GAP: usize = 6;
const PAD: usize = 12;

const BG: u32 = 0x00_1C_22_2A;
const SCREEN: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_70_80_90;
const KEY: u32 = 0x00_34_3E_4A;
const FUNC: u32 = 0x00_24_4A_6E;
const EQUALS: u32 = 0x00_20_70_C0;
const CLEAR: u32 = 0x00_A0_3C_3C;
const WHITE: u32 = 0x00_FF_FF_FF;

/// Buttons, row by row: (label, what it types; "" = a command named by the label).
const BUTTONS: [(&str, &str); 35] = [
    ("sin", "sin("),
    ("cos", "cos("),
    ("tan", "tan("),
    ("ln", "ln("),
    ("log", "log("),
    ("sqrt", "sqrt("),
    ("x^y", "^"),
    ("(", "("),
    (")", ")"),
    ("n!", "!"),
    ("7", "7"),
    ("8", "8"),
    ("9", "9"),
    ("/", "/"),
    ("C", ""),
    ("4", "4"),
    ("5", "5"),
    ("6", "6"),
    ("*", "*"),
    ("<-", ""),
    ("1", "1"),
    ("2", "2"),
    ("3", "3"),
    ("-", "-"),
    ("pi", "pi"),
    ("0", "0"),
    (".", "."),
    ("%", "%"),
    ("+", "+"),
    ("=", ""),
    ("deg", ""),
    ("e", "e"),
    ("ans", "ans"),
    ("mod", " mod "),
    ("in", " in "),
];

static mut PIXELS: [u32; W * H] = [0; W * H];

struct Calc {
    input: String,
    result: String,
    history: Vec<String>,
    ans: f64,
    angle: Angle,
}

impl Calc {
    /// Computes the line; Some(line for the history) when it gave a value.
    fn compute(&mut self) {
        let line = self.input.trim().to_string();
        if line.is_empty() {
            return;
        }
        let outcome = match mate::convert(&line, self.angle, self.ans) {
            Some(r) => r.map(|(v, unit)| (v, format!("{} {}", mate::show(v), unit))),
            None => mate::eval(&line, self.angle, self.ans).map(|v| (v, mate::show(v))),
        };
        match outcome {
            Ok((v, shown)) => {
                println!("calculator: {} = {}", line, shown);
                self.ans = v;
                self.history.push(format!("{} = {}", line, shown));
                if self.history.len() > 4 {
                    self.history.remove(0);
                }
                self.result = shown;
                self.input.clear();
            }
            Err(e) => {
                println!("calculator: {}: eroare: {}", line, e);
                self.result = format!("eroare: {}", e);
            }
        }
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' if self.input.is_empty() => return false,
            '\u{1b}' => {
                self.input.clear();
                self.result.clear();
            }
            '\n' | '=' => self.compute(),
            '\u{8}' => {
                self.input.pop();
            }
            c if (' '..='~').contains(&c) && self.input.len() < 60 => self.input.push(c),
            _ => {}
        }
        true
    }

    fn button(&mut self, i: usize) {
        let (label, typed) = BUTTONS[i];
        match (label, typed) {
            ("C", _) => {
                self.input.clear();
                self.result.clear();
            }
            ("<-", _) => {
                self.input.pop();
            }
            ("=", _) => self.compute(),
            ("deg", _) => {
                self.angle = if self.angle == Angle::Degrees { Angle::Radians } else { Angle::Degrees };
                println!("calculator: unghiuri in {}", if self.angle == Angle::Degrees { "grade" } else { "radiani" });
            }
            (_, t) => {
                if self.input.len() + t.len() <= 60 {
                    self.input.push_str(t);
                }
            }
        }
    }

    fn button_at(x: usize, y: usize) -> Option<usize> {
        if y < DISPLAY_H + PAD || x < PAD {
            return None;
        }
        let (col, row) = ((x - PAD) / (BTN_W + GAP), (y - DISPLAY_H - PAD) / (BTN_H + GAP));
        let inside = (x - PAD) % (BTN_W + GAP) < BTN_W && (y - DISPLAY_H - PAD) % (BTN_H + GAP) < BTN_H;
        let i = row * COLS + col;
        (inside && col < COLS && i < BUTTONS.len()).then_some(i)
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.fill(PAD, PAD, W - 2 * PAD, DISPLAY_H - PAD, SCREEN);
        for (i, h) in self.history.iter().enumerate() {
            let shown: String = h.chars().take(62).collect();
            c.text(PAD + 8, PAD + 6 + i * 12, &shown, DIM, 1);
        }
        let angle = if self.angle == Angle::Degrees { "DEG" } else { "RAD" };
        c.text(W - PAD - 8 - 3 * 6, PAD + 6, angle, DIM, 1);
        let input: String = self.input.chars().rev().take(31).collect::<Vec<_>>().into_iter().rev().collect();
        c.text(PAD + 8, PAD + 60, &format!("{}_", input), TEXT, 2);
        let scale = if self.result.len() * 18 <= W - 2 * PAD - 16 { 3 } else if self.result.len() * 12 <= W - 2 * PAD - 16 { 2 } else { 1 };
        let rw = self.result.len() * 6 * scale;
        c.text(W - PAD - 8 - rw.min(W - 2 * PAD - 16), PAD + 92, &self.result, TEXT, scale);
        for (i, (label, typed)) in BUTTONS.iter().enumerate() {
            let (col, row) = (i % COLS, i / COLS);
            let (x, y) = (PAD + col * (BTN_W + GAP), DISPLAY_H + PAD + row * (BTN_H + GAP));
            let colour = match *label {
                "=" => EQUALS,
                "C" | "<-" => CLEAR,
                _ if typed.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '.') => KEY,
                _ => FUNC,
            };
            c.fill(x, y, BTN_W, BTN_H, colour);
            let shown = if *label == "deg" { if self.angle == Angle::Degrees { "deg" } else { "rad" } } else { label };
            c.text(x + (BTN_W - shown.len() * 12) / 2, y + (BTN_H - 14) / 2, shown, WHITE, 2);
        }
        win.present_all(c);
    }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if !args.is_empty() {
        // From the terminal: one line, the result, the exit code (0 = a value, 1 = an error).
        let line = args.join(" ");
        let outcome = match mate::convert(&line, Angle::Degrees, 0.0) {
            Some(r) => r.map(|(v, unit)| format!("{} {}", mate::show(v), unit)),
            None => mate::eval(&line, Angle::Degrees, 0.0).map(mate::show),
        };
        return match outcome {
            Ok(v) => {
                println!("calculator: {} = {}", line, v);
                0
            }
            Err(e) => {
                println!("calculator: {}: eroare: {}", line, e);
                1
            }
        };
    }
    let win = match Window::open("Calculator", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("calculator: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut calc = Calc { input: String::new(), result: String::new(), history: Vec::new(), ans: 0.0, angle: Angle::Degrees };
    calc.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key(k) => {
                if !calc.key(k) {
                    break;
                }
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                if let Some(i) = Calc::button_at(x, y) {
                    calc.button(i);
                }
            }
            _ => {}
        }
        calc.draw(&mut c, &win);
    }
    0
}
