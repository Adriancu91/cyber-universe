//! The rows of mouse, wheel, keys and text (step T2), read on the OS's side. Their form: `telecomanda/PROTOCOL.md` §4.
//!
//! [`Input`] keeps what the page holds down. A row becomes [`Event`]s for the desktop, in the order in which a real mouse
//! and keyboard would give them; a row that makes no sense is refused and changes nothing. Whatever way the control ends,
//! [`Input::release`] gives the events that let go of everything.
//!
//! Whether a row may be done at all (`MOD control`) is asked before, by the session: nothing here gives control.
//!
//! `no_std` + `alloc`, no dependencies, no `unsafe`, no panic on any row.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

/// Mouse buttons, as bits.
pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
pub const MIDDLE: u8 = 4;
/// Modifiers, as bits.
pub const SHIFT: u8 = 1;
pub const CTRL: u8 = 2;
pub const ALT: u8 = 4;
pub const META: u8 = 8;
pub const ALT_GR: u8 = 16;
/// One step of the wheel.
pub const WHEEL_STEP: i32 = 120;
/// The most characters in a `t` row.
pub const MAX_TEXT: usize = 200;
/// The most keys held at once; one more is refused.
pub const MAX_KEYS: usize = 16;
/// The longest key name (W3C "UI Events code": letters and digits only).
pub const MAX_CODE: usize = 24;

/// What the desktop has to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The pointer is at (x, y), always inside the screen.
    Move { x: u16, y: u16 },
    /// One button went down or up, where the pointer is.
    Button { button: u8, down: bool },
    /// The wheel, where the pointer is; `WHEEL_STEP` = one step, `dy` > 0 = down, `dx` > 0 = to the right.
    Wheel { dx: i32, dy: i32 },
    /// A key by its place on the keyboard. `again` = it was down already: the page's own repeat.
    Key { code: String, down: bool, again: bool, modifiers: u8 },
    /// Text already made of characters: it goes to the window with the keyboard, whatever is held down.
    Text(String),
}

/// Why a row was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a row of §4.
    Kind,
    /// A field is missing, is too much, or is not a number in its limits.
    Form,
    /// The number is not larger than the one before.
    Order,
    /// Too many keys held.
    Full,
}

/// What the page holds down, and the number of its last row.
pub struct Input {
    size: (u16, u16),
    last: u32,
    at: (u16, u16),
    buttons: u8,
    keys: Vec<String>,
}

fn number<T: core::str::FromStr>(field: Option<&str>) -> Result<T, Error> {
    // `+5` is a number for `parse`, not for the protocol.
    field.filter(|f| !f.starts_with('+')).and_then(|f| f.parse().ok()).ok_or(Error::Form)
}

impl Input {
    /// For a screen of `w` x `h` pixels.
    pub fn new(w: u16, h: u16) -> Input {
        Input { size: (w.max(1), h.max(1)), last: 0, at: (0, 0), buttons: 0, keys: Vec::new() }
    }

    /// The number of the last row done: what a `CEC3` frame carries at byte 8.
    pub fn last(&self) -> u32 {
        self.last
    }

    /// The buttons held now, as bits.
    pub fn buttons(&self) -> u8 {
        self.buttons
    }

    /// The keys held now.
    pub fn keys(&self) -> &[String] {
        &self.keys
    }

    /// Does one row (without its `\n`): appends what the desktop has to do to `out`.
    pub fn row(&mut self, line: &str, out: &mut Vec<Event>) -> Result<(), Error> {
        let (kind, rest) = line.split_once(' ').ok_or(Error::Kind)?;
        if !matches!(kind, "m" | "r" | "k" | "t" | "sus") {
            return Err(Error::Kind);
        }
        let (n, rest) = rest.split_once(' ').map_or((rest, None), |(n, r)| (n, Some(r)));
        let n: u32 = number(Some(n))?;
        if n <= self.last {
            return Err(Error::Order);
        }
        if kind == "t" {
            let text = rest.filter(|t| !t.is_empty()).ok_or(Error::Form)?;
            if text.chars().count() > MAX_TEXT || text.chars().any(char::is_control) {
                return Err(Error::Form);
            }
            out.push(Event::Text(text.into()));
        } else {
            let mut f = rest.into_iter().flat_map(|r| r.split(' '));
            match kind {
                "m" => {
                    let (x, y, b) = (number(f.next())?, number(f.next())?, number(f.next())?);
                    end(f)?;
                    if b > LEFT | RIGHT | MIDDLE {
                        return Err(Error::Form);
                    }
                    self.go(x, y, out);
                    self.press(b, out);
                }
                "r" => {
                    let (x, y, dx, dy) = (number(f.next())?, number(f.next())?, number::<i16>(f.next())?, number::<i16>(f.next())?);
                    end(f)?;
                    self.go(x, y, out);
                    if (dx, dy) != (0, 0) {
                        out.push(Event::Wheel { dx: dx.into(), dy: dy.into() });
                    }
                }
                "k" => {
                    let down = match f.next() {
                        Some("1") => true,
                        Some("0") => false,
                        _ => return Err(Error::Form),
                    };
                    let code = f.next().unwrap_or("");
                    let modifiers = number(f.next())?;
                    end(f)?;
                    let good = (1..=MAX_CODE).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric());
                    if !good || modifiers > SHIFT | CTRL | ALT | META | ALT_GR {
                        return Err(Error::Form);
                    }
                    self.key(code, down, modifiers, out)?;
                }
                _ => {
                    end(f)?;
                    self.release(out);
                }
            }
        }
        self.last = n;
        Ok(())
    }

    fn go(&mut self, x: u16, y: u16, out: &mut Vec<Event>) {
        let at = (x.min(self.size.0 - 1), y.min(self.size.1 - 1));
        if at != self.at {
            self.at = at;
            out.push(Event::Move { x: at.0, y: at.1 });
        }
    }

    fn press(&mut self, buttons: u8, out: &mut Vec<Event>) {
        for button in [LEFT, RIGHT, MIDDLE] {
            if (buttons ^ self.buttons) & button != 0 {
                out.push(Event::Button { button, down: buttons & button != 0 });
            }
        }
        self.buttons = buttons;
    }

    fn key(&mut self, code: &str, down: bool, modifiers: u8, out: &mut Vec<Event>) -> Result<(), Error> {
        let held = self.keys.iter().position(|k| k == code);
        match (down, held) {
            (true, None) if self.keys.len() == MAX_KEYS => return Err(Error::Full),
            (true, None) => self.keys.push(code.into()),
            (false, Some(i)) => {
                self.keys.remove(i);
            }
            // Let go already (by `sus`): nothing to do.
            (false, None) => return Ok(()),
            (true, Some(_)) => {}
        }
        out.push(Event::Key { code: code.into(), down, again: down && held.is_some(), modifiers });
        Ok(())
    }

    /// Lets go of every button and key, the last pressed first. For `sus`, and for the session: at its end and whenever
    /// the control stops.
    pub fn release(&mut self, out: &mut Vec<Event>) {
        self.press(0, out);
        while let Some(code) = self.keys.pop() {
            out.push(Event::Key { code, down: false, again: false, modifiers: 0 });
        }
    }
}

fn end<'a>(mut f: impl Iterator<Item = &'a str>) -> Result<(), Error> {
    f.next().map_or(Ok(()), |_| Err(Error::Form))
}

/// The character a key gives on the US keyboard: how the OS reads the codes of the `k` rows (PROTOCOL.md §4).
pub fn us_character(code: &str, shift: bool) -> Option<char> {
    let pick = |pair: &[u8]| Some(char::from(pair[usize::from(shift)]));
    if let Some(l) = code.strip_prefix("Key") {
        let l = l.bytes().next().filter(|b| l.len() == 1 && b.is_ascii_uppercase())?;
        return pick(&[l.to_ascii_lowercase(), l]);
    }
    if let Some(d) = code.strip_prefix("Digit") {
        let d = d.bytes().next().filter(|b| d.len() == 1 && b.is_ascii_digit())?;
        return pick(&[d, b")!@#$%^&*("[usize::from(d - b'0')]]);
    }
    pick(match code {
        "Space" => b"  ",
        "Minus" => b"-_",
        "Equal" => b"=+",
        "BracketLeft" => b"[{",
        "BracketRight" => b"]}",
        "Backslash" => b"\\|",
        "Semicolon" => b";:",
        "Quote" => b"'\"",
        "Backquote" => b"`~",
        "Comma" => b",<",
        "Period" => b".>",
        "Slash" => b"/?",
        _ => return None,
    })
}
