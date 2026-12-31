//! The remote screen's mouse, key and text rows (`m`, `k`, `t`, `sus`; hub `telecomanda/PROTOCOL.md` §4), for a page that greeted with
//! `salut 1 cec3`. The reader of the rows: `telecomanda/intrari`; here its events go to the desktop.
//!
//! Who may send them is decided before, in `telecomanda.rs` (`Control::line`), by the rule of the old rows (`tasta`, `clic`);
//! this file never looks at it. The wheel (`r`) goes to the window under the page's mouse, like the wheel of the OS's own mouse
//! (P6-706); that one turns only up and down, so `dx` moves nothing. A key the OS does not have (Page Up, F2, Alt + a
//! letter...) is told to the page (`NUT `), so nothing is lost without a word.

use alloc::{format, string::String, vec::Vec};
use crate::drivers::keyboard::{Key, push_key};
use cyber_telecomanda_intrari::{ALT, ALT_GR, CTRL, Event, Input, META, SHIFT, WHEEL_STEP, us_character};

/// What `SAL ` says this OS can do.
pub const KNOWS: &str = "mouse,rotita,taste,text,copiere,fisiere";

/// What one session's page holds down, and where its mouse is.
pub struct Hand {
    input: Input,
    at: (usize, usize),
    buttons: u8,
    /// The part of a wheel's step not turned yet (a touchpad sends less than a step at a time).
    turned: i32,
}

impl Hand {
    pub fn new() -> Hand {
        let (w, h) = crate::ui::screen_size().unwrap_or((1, 1));
        let side = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
        Hand { input: Input::new(side(w), side(h)), at: (0, 0), buttons: 0, turned: 0 }
    }

    /// The number of the last row done (it goes in the frames) and where the page's mouse is.
    pub fn last(&self) -> (u32, (usize, usize)) {
        (self.input.last(), self.at)
    }

    /// Does one row of the page. `NUT <row> <code> <modifiers>` = the answer for a key this OS does not have.
    pub fn row(&mut self, line: &str) -> Result<Option<String>, String> {
        let mut events = Vec::new();
        self.input.row(line, &mut events).map_err(|_| String::from("rand gresit"))?;
        for e in events {
            match e {
                Event::Text(t) => t.chars().try_for_each(|c| write(Key::Char(c)))?,
                Event::Move { x, y } => {
                    self.at = (x.into(), y.into());
                    crate::ui::pointer(Some(self.at), self.buttons);
                }
                // The bits are the same as in the OS's mouse events: 1 left, 2 right, 4 middle.
                Event::Button { button, down } => {
                    self.buttons = if down { self.buttons | button } else { self.buttons & !button };
                    if !crate::ui::pointer(Some(self.at), self.buttons) && down {
                        return Err(String::from("desktopul nu ruleaza: mouse-ul are nevoie de cursor"));
                    }
                }
                // Down in the page = towards the user = less in the OS. The next row's `pointer` lets the desktop take the
                // turn before it moves the mouse, so the turn stays with the window it was meant for.
                Event::Wheel { dy, .. } => {
                    if dy * self.turned < 0 {
                        self.turned = 0; // turned back: the rest of the other way would eat its first step
                    }
                    self.turned += dy;
                    let steps = self.turned / WHEEL_STEP;
                    self.turned %= WHEEL_STEP;
                    if !crate::ui::pointer(Some(self.at), self.buttons) {
                        return Err(String::from("desktopul nu ruleaza: rotita are nevoie de cursor"));
                    }
                    crate::input::push_wheel(-steps);
                }
                // The OS knows only presses. `Shift`, `Ctrl`... come as `modifiers` of the others.
                Event::Key { code, down: true, again, modifiers } if !is_modifier(&code) => match key(&code, modifiers) {
                    Some(k) => write(k)?,
                    None if again => {}
                    None => return Ok(Some(format!("NUT {} {} {}", self.input.last(), code, modifiers))),
                },
                Event::Key { .. } => {}
            }
        }
        Ok(None)
    }

    /// Lets go of what the page holds, where the cursor is now: the control stopped, or the session ended.
    pub fn release(&mut self) {
        self.input.release(&mut Vec::new());
        if self.buttons != 0 {
            self.buttons = 0;
            crate::ui::pointer(None, 0);
        }
    }
}

impl Drop for Hand {
    fn drop(&mut self) {
        self.release();
    }
}

/// Into the queue of the keyboards, which waits a moment when it is full.
fn write(k: Key) -> Result<(), String> {
    if !super::telecomanda::room_for_keys(1) {
        return Err(String::from("coada tastaturii e plina"));
    }
    push_key(k);
    Ok(())
}

fn is_modifier(code: &str) -> bool {
    ["Shift", "Control", "Alt", "Meta"].iter().any(|m| code.strip_prefix(m).is_some_and(|side| matches!(side, "Left" | "Right")))
}

/// The OS's key for a place on the US keyboard (the W3C "UI Events code" names), as its own keyboards give it.
fn key(code: &str, modifiers: u8) -> Option<Key> {
    if modifiers & (ALT | META | ALT_GR) != 0 {
        return None;
    }
    Some(match code {
        "Enter" | "NumpadEnter" => Key::Enter,
        "Backspace" => Key::Backspace,
        "Tab" => Key::Tab,
        "Escape" => Key::Escape,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        "Delete" => Key::Delete,
        "F1" => Key::F1,
        _ if modifiers & CTRL != 0 => Key::Ctrl(us_character(code, false).filter(char::is_ascii_lowercase)?),
        _ => Key::Char(us_character(code, modifiers & SHIFT != 0)?),
    })
}
