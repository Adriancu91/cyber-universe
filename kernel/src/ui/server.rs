//! Window server: a list of windows (bottom to top), each with its own pixel buffer, composed into one
//! screen-sized back buffer only where something changed, plus the mouse cursor. The left button raises
//! and focuses a window, drags it by its title bar and closes it with the button in the title bar;
//! key presses go to the focused (topmost) window. Clicks inside a window's contents and key presses are
//! queued as events for the window's program.

use crate::drivers::keyboard::{self, Key};
use crate::gfx::canvas::{Canvas, Rect};
use crate::input::{self, MouseEvent};
use alloc::{collections::VecDeque, string::String, vec::Vec};

pub const TITLE_H: usize = 22;
pub const BORDER: usize = 1;
const CLOSE: usize = 16;
/// P6-688 (C-215 (A) item 5): the corner of a resizable window that is dragged to change its size, and the height of
/// the desktop's bar, left free under a maximized window.
const GRIP: usize = 14;
const DESKTOP_BAR: usize = 32;
/// RO70-2 (hub `e25-revizie-os` T70): while the corner is dragged, the contents get a new size only once the cursor is
/// this many pixels away from it (in either direction); the exact size comes when the button is let go. Before, every
/// 1-pixel move made a new canvas as big as the window in the kernel (up to ~8 MiB) and a full redraw in the program.
const SIZE_STEP: usize = 8;
/// RO70-2: canvases made for a new size of a window's contents since the start (for the self-tests).
static RESIZED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// RO70-2: how many times the contents of a window got a new canvas because their size changed.
pub fn resized_total() -> usize {
    RESIZED.load(core::sync::atomic::Ordering::Relaxed)
}
const MAX_BG: u32 = 0x0024_3A6A;

pub const DESKTOP: u32 = 0x0006_0B1A; // P6-660: the proposal's navy
const FRAME: u32 = 0x001B_2B52;
pub const TITLE_FOCUSED: u32 = 0x0014_264D;
pub const TITLE_IDLE: u32 = 0x000A_1329;
const TITLE_TEXT: u32 = 0x00FF_FFFF;
const CLOSE_BG: u32 = 0x00C0_3838;
/// P6-451: the title bar of an overlay (a notice of the kernel), whatever the theme.
const TITLE_OVERLAY: u32 = 0x00E0_A020;
const TITLE_OVERLAY_TEXT: u32 = 0x0010_1010;
pub const CLIENT_BG: u32 = 0x00F0_F0F0;

/// P6-TUF-48 (coada #46): the light theme's frame (the dark one = the constants above, the default).
const LIGHT_DESKTOP: u32 = 0x00D4_DCE4;
const LIGHT_FRAME: u32 = 0x0090_A0B0;
const LIGHT_TITLE_IDLE: u32 = 0x00B8_C4D0;
const LIGHT_TITLE_IDLE_TEXT: u32 = 0x0020_3040;
static LIGHT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The theme of the frames and the desktop: light = true.
pub fn set_light(on: bool) {
    LIGHT.store(on, core::sync::atomic::Ordering::Relaxed);
}

pub fn light() -> bool {
    LIGHT.load(core::sync::atomic::Ordering::Relaxed)
}

/// (desktop, frame, idle title, idle title text) of the theme now.
fn look() -> (u32, u32, u32, u32) {
    if light() {
        (LIGHT_DESKTOP, LIGHT_FRAME, LIGHT_TITLE_IDLE, LIGHT_TITLE_IDLE_TEXT)
    } else {
        (DESKTOP, FRAME, TITLE_IDLE, TITLE_TEXT)
    }
}

/// Arrow cursor: '#' = black outline, '.' = white inside, ' ' = transparent.
#[rustfmt::skip]
const CURSOR: [&str; 16] = [
    "#          ", "##         ", "#.#        ", "#..#       ", "#...#      ", "#....#     ", "#.....#    ", "#......#   ",
    "#.......#  ", "#........# ", "#.....#####", "#..#..#    ", "#.# #..#   ", "##  #..#   ", "#    #..#  ", "     ###   ",
];
const CURSOR_W: usize = 11;
const CURSOR_H: usize = 16;

pub type WindowId = u32;

/// A window with a frame, and where its frame is on the screen.
pub type Place = (WindowId, Rect);

/// The windows as the screen shows them (bottom to top): written when the back buffer is copied to the screen and read when
/// the screen is captured, both under the console's lock, so they always belong to the picture. For the remote screen: a
/// window that only moved is told as a move (hub `telecomanda/PROTOCOL.md` §3).
static SHOWN: crate::sched::Mutex<Vec<Place>> = crate::sched::Mutex::new(Vec::new());

/// The screen's picture (width, height, pixels) and where the windows are in it. `None` = no screen.
pub fn capture() -> Option<(usize, usize, Vec<u32>, Vec<Place>)> {
    crate::gfx::console::capture_rgb_with(|| SHOWN.lock().clone())
}

/// Something that happened to a window, for the program that owns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Key(Key),
    /// A button pressed inside the window's contents, at (x, y) from their top-left corner.
    Click { x: usize, y: usize, buttons: u8 },
    /// P6-688: the contents of a resizable window are `w` x `h` now (maximized, restored or dragged by the corner);
    /// the program draws again at that size. Only the newest one waits in the queue.
    Resize { w: usize, h: usize },
    /// P6-706 (C-215 (A), the wheel): the mouse wheel turned `notches` (+ = away from the user, the page goes up) with the
    /// cursor at (x, y) of the window's contents. It goes to the window under the cursor, focused or not.
    Wheel { x: usize, y: usize, notches: i8 },
}

/// P6-688 (C-215 (A) item 5): a window whose program asked to be resizable (and redraws on `Event::Resize`).
#[derive(Clone, Copy, Debug)]
pub struct Sizing {
    /// The smallest contents the corner can make (2/3 of the size it opened with).
    pub min: (usize, usize),
    /// While maximized: where it was and how big, for the second press of the button.
    pub normal: Option<(usize, usize, usize, usize)>,
}

pub struct Window {
    pub id: WindowId,
    /// Top-left corner of the frame on the screen.
    x: usize,
    y: usize,
    pub title: String,
    /// The window's contents (without frame and title bar); programs draw here.
    pub client: Canvas,
    events: VecDeque<Event>,
    /// Thread of the program that opened the window (0 = the kernel).
    pub owner: u64,
    /// The desktop: covers the screen, no frame, always below the other windows.
    pub background: bool,
    /// P6-TUF-57: covers the whole screen without frame or title bar, stacked like any window (a slideshow).
    pub full: bool,
    /// P6-451: always above the other windows, never focused (no keys, no clicks), no close button (the kernel's notices:
    /// the remote control's one-time password). Left out of screenshots.
    pub overlay: bool,
    /// P6-688: `Some` = resizable (a maximize button in the title bar, a corner to drag).
    pub sizing: Option<Sizing>,
}

impl Window {
    /// Frame, title bar and contents together, on the screen.
    pub fn outer(&self) -> Rect {
        if self.background || self.full {
            return Rect::new(self.x, self.y, self.client.width, self.client.height);
        }
        Rect::new(self.x, self.y, self.client.width + 2 * BORDER, self.client.height + TITLE_H + BORDER)
    }

    pub fn client_origin(&self) -> (usize, usize) {
        if self.background || self.full { (self.x, self.y) } else { (self.x + BORDER, self.y + TITLE_H) }
    }

    fn title_bar(&self) -> Rect {
        Rect::new(self.x, self.y, if self.background || self.full { 0 } else { self.outer().w }, TITLE_H)
    }

    fn close_button(&self) -> Rect {
        if self.background || self.full || self.overlay {
            return Rect::new(0, 0, 0, 0);
        }
        let o = self.outer();
        Rect::new(o.x + o.w - CLOSE - 3, o.y + (TITLE_H - CLOSE) / 2, CLOSE, CLOSE)
    }

    /// P6-688: the maximize / restore button, left of the close button (resizable windows only).
    pub fn maximize_button(&self) -> Rect {
        if self.sizing.is_none() || self.background || self.full || self.overlay {
            return Rect::new(0, 0, 0, 0);
        }
        let c = self.close_button();
        Rect::new(c.x - CLOSE - 4, c.y, CLOSE, CLOSE)
    }

    /// P6-688: the bottom-right corner that changes the size when dragged (not while maximized).
    pub fn grip(&self) -> Rect {
        match self.sizing {
            Some(Sizing { normal: None, .. }) if !(self.background || self.full || self.overlay) => {
                let o = self.outer();
                Rect::new(o.x + o.w - GRIP, o.y + o.h - GRIP, GRIP, GRIP)
            }
            _ => Rect::new(0, 0, 0, 0),
        }
    }

    pub fn maximized(&self) -> bool {
        self.sizing.is_some_and(|s| s.normal.is_some())
    }
}

pub struct Server {
    screen: Canvas,
    /// Bottom to top; the last one has the focus.
    windows: Vec<Window>,
    next_id: WindowId,
    cursor: (usize, usize),
    buttons: u8,
    /// Window being dragged, and where in its frame it was grabbed.
    drag: Option<(WindowId, usize, usize)>,
    /// P6-688: window being resized by its corner: where the cursor was pressed and the size of its contents then.
    sizing: Option<(WindowId, usize, usize, usize, usize)>,
    /// Screen area to compose again.
    damage: Option<Rect>,
    /// P6-TUF-50: F1 was pressed with this program's window in front (taken by `take_help`).
    help_for: Option<u64>,
    /// P6-TUF-56: the lock screen, while the screen is locked.
    lock: Option<Lock>,
    /// The desktop's open menu: this part of the desktop's window is drawn above the other windows and has the keys.
    menu: Option<Rect>,
}

/// P6-TUF-56 (coada #54): the lock screen. While it is up no window is drawn or gets input; the vault's password
/// (typed here, checked by the kernel) opens it. Inspired by the lock screens of desktop systems; no code from them.
pub struct Lock {
    /// The password typed so far (wiped when it is checked or the lock ends).
    typed: Vec<u8>,
    message: String,
    /// The typed password waits for `ui::input_thread` to check it (Argon2id takes about a second).
    pub pending: Option<Vec<u8>>,
    fails: u32,
    /// No typing before this tick (after 3 wrong passwords).
    wait_until: u64,
    /// Hours added to the computer's clock for the time shown (the setting `fus_orar`).
    zone: i32,
}

impl Drop for Lock {
    fn drop(&mut self) {
        self.typed.fill(0);
    }
}

fn wipe(v: &mut Vec<u8>) {
    v.fill(0);
    v.clear();
}

impl Server {
    /// Takes over the screen (text output goes only to the serial port from now on).
    pub fn new() -> Option<Server> {
        let (w, h) = crate::gfx::console::with_console(|slot| slot.as_mut().map(|c| (c.framebuffer().width, c.framebuffer().height)))?;
        crate::gfx::console::set_text_on_screen(false);
        Some(Server {
            screen: Canvas::new(w, h, DESKTOP),
            windows: Vec::new(),
            next_id: 1,
            cursor: (w / 2, h / 2),
            buttons: 0,
            drag: None,
            sizing: None,
            help_for: None,
            lock: None,
            menu: None,
            damage: Some(Rect::new(0, 0, w, h)),
        })
    }

    #[allow(dead_code)] // used by the self-tests now, by the desktop (P4-06)
    pub fn cursor(&self) -> (usize, usize) {
        self.cursor
    }

    /// P6-TUF-48: everything drawn again (the theme changed).
    pub fn repaint(&mut self) {
        let (w, h) = self.size();
        self.add_damage(Rect::new(0, 0, w, h));
        self.present();
    }

    fn add_damage(&mut self, r: Rect) {
        self.damage = Some(self.damage.map_or(r, |d| d.union(r)));
    }

    pub fn size(&self) -> (usize, usize) {
        (self.screen.width, self.screen.height)
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    pub fn windows(&self) -> impl Iterator<Item = &Window> {
        self.windows.iter()
    }

    /// Opens a window on top of the others (it gets the focus). `w` x `h` is the size of its contents.
    #[allow(dead_code)] // used by the self-tests now, by the desktop (P4-06)
    pub fn create(&mut self, title: &str, x: usize, y: usize, w: usize, h: usize) -> WindowId {
        self.create_for(0, title, x, y, w, h)
    }

    /// Like `create`, for the program on thread `owner`.
    pub fn create_for(&mut self, owner: u64, title: &str, x: usize, y: usize, w: usize, h: usize) -> WindowId {
        let id = self.next_id;
        self.next_id += 1;
        if let Some(top) = self.focus_index().map(|i| &self.windows[i]) {
            self.add_damage(top.title_bar()); // loses the focus color
        }
        let win = Window {
            id,
            x,
            y,
            title: String::from(title),
            client: Canvas::new(w, h, CLIENT_BG),
            events: VecDeque::new(),
            owner,
            background: false,
            full: false,
            overlay: false,
            sizing: None,
        };
        self.add_damage(win.outer());
        // P6-451: a new window goes on top of the ordinary ones, still below the overlays.
        let at = self.overlay_start();
        self.windows.insert(at, win);
        id
    }

    /// P6-451: a window above all the others that never takes the focus (see `Window::overlay`).
    pub fn create_overlay(&mut self, owner: u64, title: &str, x: usize, y: usize, w: usize, h: usize) -> WindowId {
        let id = self.next_id;
        self.next_id += 1;
        let win = Window {
            id,
            x,
            y,
            title: String::from(title),
            client: Canvas::new(w, h, CLIENT_BG),
            events: VecDeque::new(),
            owner,
            background: false,
            full: false,
            overlay: true,
            sizing: None,
        };
        self.add_damage(win.outer());
        self.windows.push(win);
        id
    }

    /// Index of the first overlay (= where the ordinary windows end).
    fn overlay_start(&self) -> usize {
        self.windows.iter().position(|w| w.overlay).unwrap_or(self.windows.len())
    }

    /// Index of the window with the focus: the topmost one that is not an overlay.
    fn focus_index(&self) -> Option<usize> {
        self.windows.iter().rposition(|w| !w.overlay)
    }

    /// P6-TUF-57: a window over the whole screen, without frame, on top of the others (it gets the focus).
    pub fn create_full(&mut self, owner: u64, title: &str) -> WindowId {
        let (w, h) = (self.screen.width, self.screen.height);
        let id = self.create_for(owner, title, 0, 0, w, h);
        if let Some(win) = self.window_mut(id) {
            win.full = true;
            win.client = Canvas::new(w, h, 0);
        }
        self.add_damage(Rect::new(0, 0, w, h));
        id
    }

    /// Opens the desktop window for the program on thread `owner`: the whole screen, below every other
    /// window. `None` if there is one already.
    pub fn create_background(&mut self, owner: u64) -> Option<WindowId> {
        if self.windows.iter().any(|w| w.background) {
            return None;
        }
        let id = self.next_id;
        self.next_id += 1;
        let (w, h) = (self.screen.width, self.screen.height);
        let win = Window {
            id,
            x: 0,
            y: 0,
            title: String::new(),
            client: Canvas::new(w, h, DESKTOP),
            events: VecDeque::new(),
            owner,
            background: true,
            full: false,
            overlay: false,
            sizing: None,
        };
        self.add_damage(win.outer());
        self.windows.insert(0, win);
        Some(id)
    }

    pub fn close(&mut self, id: WindowId) {
        if let Some(i) = self.index(id) {
            let win = self.windows.remove(i);
            self.add_damage(win.outer());
            if win.background {
                self.menu = None;
            }
            if let Some(top) = self.focus_index().map(|i| &self.windows[i]) {
                self.add_damage(top.title_bar()); // gains the focus color
            }
            if self.drag.is_some_and(|(d, _, _)| d == id) {
                self.drag = None;
            }
            if self.sizing.is_some_and(|(d, ..)| d == id) {
                self.sizing = None;
            }
        }
    }

    /// The desktop's menu opened over the other windows at `area` of its window, or closed (`None`). False = `owner` has no
    /// desktop.
    pub fn set_menu(&mut self, owner: u64, area: Option<Rect>) -> bool {
        if !self.windows.iter().any(|w| w.background && w.owner == owner) {
            return false;
        }
        for r in [self.menu, area].into_iter().flatten() {
            self.add_damage(r);
        }
        self.menu = area;
        true
    }

    fn index(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|w| w.id == id)
    }

    pub fn window(&self, id: WindowId) -> Option<&Window> {
        self.windows.iter().find(|w| w.id == id)
    }

    pub fn window_mut(&mut self, id: WindowId) -> Option<&mut Window> {
        self.windows.iter_mut().find(|w| w.id == id)
    }

    pub fn focused(&self) -> Option<WindowId> {
        self.focus_index().map(|i| self.windows[i].id)
    }

    /// Next event for this window (key press or click).
    pub fn next_event(&mut self, id: WindowId) -> Option<Event> {
        self.window_mut(id)?.events.pop_front()
    }

    fn cursor_rect(&self) -> Rect {
        Rect::new(self.cursor.0, self.cursor.1, CURSOR_W, CURSOR_H)
    }

    /// P6-TUF-56: puts the lock screen up (the windows stay, hidden, their programs keep running).
    pub fn lock(&mut self, zone: i32) {
        if self.lock.is_none() {
            self.lock = Some(Lock { typed: Vec::new(), message: String::new(), pending: None, fails: 0, wait_until: 0, zone });
            self.drag = None;
            self.repaint();
        }
    }

    pub fn locked(&self) -> bool {
        self.lock.is_some()
    }

    /// The password typed on the lock screen, once, for checking.
    pub fn take_password(&mut self) -> Option<Vec<u8>> {
        self.lock.as_mut().and_then(|l| l.pending.take())
    }

    /// The check's answer: the right password takes the lock screen away.
    pub fn password_checked(&mut self, ok: bool, why: &str) {
        let Some(l) = self.lock.as_mut() else { return };
        if ok {
            self.lock = None;
        } else {
            l.fails += 1;
            l.message = String::from(why);
            if l.fails >= 3 {
                let secs = 30u64 << (l.fails - 3).min(4);
                l.wait_until = crate::arch::x86_64::apic::ticks() + secs * crate::arch::x86_64::apic::HZ;
                l.message = alloc::format!("{}; prea multe incercari, asteapta {} s", why, secs);
            }
        }
        self.repaint();
    }

    fn lock_key(&mut self, k: Key) {
        let Some(l) = self.lock.as_mut() else { return };
        if l.pending.is_some() {
            return; // being checked
        }
        let now = crate::arch::x86_64::apic::ticks();
        if now < l.wait_until {
            return;
        }
        match k {
            Key::Char(c) if l.typed.len() < 128 => {
                let mut b = [0u8; 4];
                l.typed.extend_from_slice(c.encode_utf8(&mut b).as_bytes());
                l.message.clear();
            }
            Key::Backspace => {
                // A whole UTF-8 character.
                while let Some(b) = l.typed.pop() {
                    if b & 0xC0 != 0x80 {
                        break;
                    }
                }
            }
            Key::Escape => wipe(&mut l.typed),
            Key::Enter if !l.typed.is_empty() => {
                l.pending = Some(core::mem::take(&mut l.typed));
                l.message = String::from("verific parola...");
            }
            _ => {}
        }
        self.repaint();
    }

    /// Draws the lock screen over the whole of `area`.
    fn draw_lock(&self, s: &mut Canvas, area: Rect) {
        let Some(l) = self.lock.as_ref() else { return };
        let (w, h) = (s.width, s.height);
        s.fill(area, 0x0010_1820);
        // Characters are 6 px wide at scale 1.
        let mid = |text_w: usize| w.saturating_sub(text_w) / 2;
        let title = "Cyber Universe OS";
        s.text(mid(title.len() * 18), h / 2 - 120, title, 0x0040_D0FF, 3);
        if let Some(t) = crate::drivers::rtc::now() {
            let clock = alloc::format!("{:02}:{:02}", (t.hour as i32 + l.zone).rem_euclid(24), t.minute);
            s.text(mid(clock.len() * 18), h / 2 - 76, &clock, 0x00FF_FFFF, 3);
        }
        let line = "Ecran blocat. Scrie parola seifului si apasa Enter.";
        s.text(mid(line.len() * 6), h / 2 - 30, line, 0x00C0_CCD8, 1);
        let bw = 320;
        let bx = mid(bw);
        s.fill(Rect::new(bx, h / 2 - 10, bw, 28), 0x0060_7080);
        s.fill(Rect::new(bx + 1, h / 2 - 9, bw - 2, 26), 0x0024_303C);
        let chars = core::str::from_utf8(&l.typed).map_or(l.typed.len(), |t| t.chars().count());
        let dots: String = core::iter::repeat_n('*', chars.min(24)).chain(core::iter::once('_')).collect();
        s.text(bx + 10, h / 2 - 5, &dots, 0x00FF_FFFF, 2);
        let color = if l.message.starts_with("verific") { 0x00C0_CCD8 } else { 0x00FF_7070 };
        s.text(mid(l.message.len() * 6), h / 2 + 30, &l.message, color, 1);
        let hint = "Esc sterge ce ai scris. Programele deschise merg mai departe.";
        s.text(mid(hint.len() * 6), h - 40, hint, 0x0080_90A0, 1);
    }

    /// Puts window `i` on top of the ordinary windows (under the overlays) and gives it the focus; returns its new index.
    fn raise_at(&mut self, i: usize) -> usize {
        let previous = self.focus_index().map(|f| self.windows[f].title_bar());
        let win = self.windows.remove(i);
        self.add_damage(win.outer());
        let at = self.overlay_start();
        self.windows.insert(at, win);
        if let Some(r) = previous {
            self.add_damage(r);
        }
        at
    }

    /// P6-696 (C-215 (B), the labels on the desktop's bar): window `id` in front with the focus, as a click on it would do.
    /// Refused (false) for the desktop, an overlay, an unknown window and while the screen is locked.
    pub fn raise(&mut self, id: WindowId) -> bool {
        let Some(i) = self.index(id) else { return false };
        if self.lock.is_some() || self.windows[i].background || self.windows[i].overlay {
            return false;
        }
        if Some(i) != self.focus_index() {
            self.raise_at(i);
        }
        true
    }

    /// P6-696: the windows a task bar shows, in the order they were opened: (id, title, has the focus). Without the
    /// desktop and the overlays.
    pub fn task_list(&self) -> Vec<(WindowId, String, bool)> {
        let focus = self.focused();
        let mut list: Vec<(WindowId, String, bool)> =
            self.windows.iter().filter(|w| !w.background && !w.overlay).map(|w| (w.id, w.title.clone(), Some(w.id) == focus)).collect();
        list.sort_by_key(|t| t.0);
        list
    }

    /// Moves the cursor and reacts to the left button: raise and focus, close, start or end a drag.
    pub fn handle_mouse(&mut self, e: MouseEvent) {
        if self.lock.is_some() {
            return; // nothing to click on the lock screen (and nothing behind it reachable)
        }
        let old = self.cursor_rect();
        let (x, y) = (self.cursor.0 as isize + e.dx as isize, self.cursor.1 as isize + e.dy as isize);
        self.cursor = (x.clamp(0, self.screen.width as isize - 1) as usize, y.clamp(0, self.screen.height as isize - 1) as usize);
        let moved = old != self.cursor_rect();
        if moved {
            self.add_damage(old);
            self.add_damage(self.cursor_rect());
        }

        let (pressed, released) = (e.buttons & 1 != 0 && self.buttons & 1 == 0, e.buttons & 1 == 0 && self.buttons & 1 != 0);
        self.buttons = e.buttons;
        let (cx, cy) = self.cursor;
        if pressed {
            let on_menu = self.menu.is_some_and(|m| m.contains(cx, cy));
            if let Some(mut i) = self.windows.iter().rposition(|w| if on_menu { w.background || w.overlay && w.outer().contains(cx, cy) } else { w.outer().contains(cx, cy) }) {
                if self.menu.is_some() && !self.windows[i].background && !self.windows[i].overlay {
                    // A press on another window closes the menu, as Escape does.
                    if let Some(d) = self.windows.iter_mut().find(|w| w.background) {
                        d.events.push_back(Event::Key(Key::Escape));
                    }
                }
                if self.windows[i].overlay {
                    // P6-451: an overlay is never raised or focused and gets no clicks; it can only be moved.
                    let w = &self.windows[i];
                    if w.title_bar().contains(cx, cy) {
                        self.drag = Some((w.id, cx - w.x, cy - w.y));
                    }
                } else {
                    if Some(i) != self.focus_index() && !self.windows[i].background {
                        i = self.raise_at(i);
                    }
                    self.press_in(i, cx, cy, e.buttons);
                }
            }
        }
        if released {
            self.drag = None;
            // RO70-2: the exact size where the button was let go (the steps on the way are SIZE_STEP apart).
            self.size_to(cx, cy, true, true);
            self.sizing = None;
        }
        self.drag_to(cx, cy, moved);
        self.size_to(cx, cy, moved, false);
    }

    /// P6-706: the wheel turned; the window whose contents are under the cursor gets it (one event, the turns added up).
    /// Nothing on the lock screen, over a frame, an overlay or the desktop's bare background. RO74-5: the window need not
    /// have the focus, so a program that never reads its events must not collect one per turn: turns that follow a wheel
    /// event still waiting in its queue are added to that event (the place = the last one), at most one per other event.
    pub fn handle_wheel(&mut self, notches: i32) {
        if self.lock.is_some() {
            return;
        }
        let (cx, cy) = self.cursor;
        let Some(i) = self.windows.iter().rposition(|w| w.outer().contains(cx, cy)) else { return };
        let w = &mut self.windows[i];
        let (ox, oy) = w.client_origin();
        if w.overlay || !Rect::new(ox, oy, w.client.width, w.client.height).contains(cx, cy) {
            return;
        }
        let (x, y) = (cx - ox, cy - oy);
        if let Some(Event::Wheel { x: lx, y: ly, notches: n }) = w.events.back_mut() {
            let sum = (*n as i32 + notches).clamp(i8::MIN.into(), i8::MAX.into()) as i8;
            if sum == 0 {
                w.events.pop_back(); // turned back to where it was: nothing for the program
            } else {
                (*lx, *ly, *n) = (x, y, sum);
            }
            return;
        }
        let notches = notches.clamp(i8::MIN.into(), i8::MAX.into()) as i8;
        w.events.push_back(Event::Wheel { x, y, notches });
    }

    /// The left button went down over window `i` (raised already): close, start a drag, or a click for its program.
    fn press_in(&mut self, i: usize, cx: usize, cy: usize, buttons: u8) {
        let top = &mut self.windows[i];
        let id = top.id;
        let (ox, oy) = top.client_origin();
        if top.close_button().contains(cx, cy) {
            self.close(id);
        } else if top.maximize_button().contains(cx, cy) {
            self.toggle_maximized(id);
        } else if top.grip().contains(cx, cy) {
            self.sizing = Some((id, cx, cy, top.client.width, top.client.height));
        } else if top.title_bar().contains(cx, cy) && !top.maximized() {
            // RO70-3: a maximized window stays where it is (the restore button brings it back).
            self.drag = Some((id, cx - top.x, cy - top.y));
        } else if Rect::new(ox, oy, top.client.width, top.client.height).contains(cx, cy) {
            top.events.push_back(Event::Click { x: cx - ox, y: cy - oy, buttons });
        }
    }

    /// Moves the window being dragged with the cursor.
    fn drag_to(&mut self, cx: usize, cy: usize, moved: bool) {
        if let (Some((id, ox, oy)), true) = (self.drag, moved) {
            let (max_x, max_y) = (self.screen.width.saturating_sub(40), self.screen.height.saturating_sub(TITLE_H));
            let (nx, ny) = (cx.saturating_sub(ox).min(max_x), cy.saturating_sub(oy).min(max_y));
            if let Some(i) = self.index(id) {
                let old = self.windows[i].outer();
                if (nx, ny) != (old.x, old.y) {
                    self.windows[i].x = nx;
                    self.windows[i].y = ny;
                    let new = self.windows[i].outer();
                    self.add_damage(old);
                    self.add_damage(new);
                }
            }
        }
    }

    /// P6-688: the window gets the maximize button and the corner (its frame drawn again with them).
    pub fn make_resizable(&mut self, id: WindowId, min: (usize, usize)) {
        if let Some(i) = self.index(id) {
            self.windows[i].sizing = Some(Sizing { min, normal: None });
            let r = self.windows[i].outer();
            self.add_damage(r);
        }
    }

    /// P6-688: the window being resized follows the cursor (its contents grow or shrink by as much as the cursor moved).
    /// RO70-2: on the way only in steps of SIZE_STEP pixels; `last` (the button let go) gives the exact size.
    fn size_to(&mut self, cx: usize, cy: usize, moved: bool, last: bool) {
        if let (Some((id, px, py, w0, h0)), true) = (self.sizing, moved) {
            let w = (w0 as isize + cx as isize - px as isize).max(1) as usize;
            let h = (h0 as isize + cy as isize - py as isize).max(1) as usize;
            if !last {
                let Some(i) = self.index(id) else { return };
                // RO74-1 (e25-revizie-os T74): the step is measured on the size the window can take (the room left on
                // the screen, the program's minimum): past the edge on one axis, the other axis kept making a new canvas
                // at every 1-pixel move.
                let (w, h) = self.fit_client(i, w, h);
                let now = &self.windows[i].client;
                if w.abs_diff(now.width) < SIZE_STEP && h.abs_diff(now.height) < SIZE_STEP {
                    return;
                }
            }
            self.set_client_size(id, w, h);
        }
    }

    /// P6-688: the maximize button: the window over the screen (the desktop's bar left free), or back where it was.
    pub fn toggle_maximized(&mut self, id: WindowId) {
        let (sw, sh) = self.size();
        let bar = if self.windows.iter().any(|w| w.background) { DESKTOP_BAR } else { 0 };
        let Some(i) = self.index(id) else { return };
        let Some(sizing) = self.windows[i].sizing else { return };
        let old = self.windows[i].outer();
        let win = &mut self.windows[i];
        let (x, y, w, h) = match sizing.normal {
            Some(n) => {
                win.sizing = Some(Sizing { normal: None, ..sizing });
                n
            }
            None => {
                win.sizing = Some(Sizing { normal: Some((win.x, win.y, win.client.width, win.client.height)), ..sizing });
                (0, 0, sw.saturating_sub(2 * BORDER), sh.saturating_sub(TITLE_H + BORDER + bar))
            }
        };
        win.x = x;
        win.y = y;
        self.add_damage(old);
        self.set_client_size(id, w, h);
        if let Some(i) = self.index(id) {
            let r = self.windows[i].outer();
            self.add_damage(r); // the button's picture changed even if the size did not
        }
    }

    /// P6-688: new contents of `w` x `h` for a resizable window (at least its smallest size, at most what fits on the
    /// screen from where it is): the old picture kept in the top-left corner, the rest in its last pixel's colour until
    /// the program draws again; an `Event::Resize` for the program (replacing one not taken yet).
    /// RO74-1: the size of window `i`'s contents for `w` x `h`: at most the room left on the screen, at least the
    /// program's minimum (a window that cannot be resized keeps its size).
    fn fit_client(&self, i: usize, w: usize, h: usize) -> (usize, usize) {
        let (sw, sh) = self.size();
        let win = &self.windows[i];
        let Some(sizing) = win.sizing else { return (win.client.width, win.client.height) };
        let room = (sw.saturating_sub(win.x + 2 * BORDER), sh.saturating_sub(win.y + TITLE_H + BORDER));
        (w.min(room.0).max(sizing.min.0), h.min(room.1).max(sizing.min.1))
    }

    pub fn set_client_size(&mut self, id: WindowId, w: usize, h: usize) {
        let Some(i) = self.index(id) else { return };
        if self.windows[i].sizing.is_none() {
            return;
        }
        let (w, h) = self.fit_client(i, w, h);
        let win = &mut self.windows[i];
        if (w, h) == (win.client.width, win.client.height) {
            return;
        }
        let old = win.outer();
        let fill = win.client.pixels().last().copied().unwrap_or(CLIENT_BG);
        let mut client = Canvas::new(w, h, fill);
        RESIZED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        client.copy(0, 0, win.client.width, win.client.height, win.client.pixels());
        win.client = client;
        win.events.retain(|e| !matches!(e, Event::Resize { .. }));
        win.events.push_back(Event::Resize { w, h });
        let new = win.outer();
        self.add_damage(old);
        self.add_damage(new);
    }

    /// Key presses go to the focused window. P6-TUF-50: F1 is kept: the program in front is noted for `take_help`.
    pub fn handle_key(&mut self, k: Key) {
        if self.lock.is_some() {
            self.lock_key(k);
            return;
        }
        if k == Key::F1 {
            self.help_for = self.focus_index().map(|i| self.windows[i].owner);
            return;
        }
        // The desktop's menu, while it is open, has the keys.
        let menu = self.menu.and_then(|_| self.windows.iter().position(|w| w.background));
        if let Some(i) = menu.or_else(|| self.focus_index()) {
            self.windows[i].events.push_back(Event::Key(k));
        }
    }

    /// P6-TUF-50: the program in front when F1 was pressed, once.
    pub fn take_help(&mut self) -> Option<u64> {
        self.help_for.take()
    }

    /// Handles every waiting mouse and keyboard event, then updates the screen. Returns whether there was any.
    pub fn pump(&mut self) -> bool {
        let any = self.take_input();
        self.present();
        any
    }

    /// The mouse at an exact place (`None` = where the cursor is) with these buttons held: the remote control's rows
    /// (hub `telecomanda/PROTOCOL.md` §4). What waits in the queues happened before and is handled first, so a text and the
    /// click after it stay in order, and the distance is counted from where the cursor really is.
    pub fn point(&mut self, to: Option<(usize, usize)>, buttons: u8) {
        self.take_input();
        let (x, y) = to.unwrap_or(self.cursor);
        let step = |to: usize, from: usize| (to as i64 - from as i64).clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        self.handle_mouse(MouseEvent { dx: step(x, self.cursor.0), dy: step(y, self.cursor.1), buttons });
        self.present();
    }

    /// Whether a mouse button or a window is held (for the self-tests).
    #[cfg(feature = "test-telecomanda-intrari")]
    pub fn holding(&self) -> bool {
        self.buttons != 0 || self.drag.is_some()
    }

    fn take_input(&mut self) -> bool {
        let mut any = false;
        while let Some(e) = input::read_mouse() {
            self.handle_mouse(e);
            any = true;
        }
        let notches = input::take_wheel();
        if notches != 0 {
            self.handle_wheel(notches);
            any = true;
        }
        while let Some(k) = keyboard::read_key() {
            self.handle_key(k);
            any = true;
        }
        any
    }

    /// Composes the changed areas (moved windows, cursor, window contents) and copies them to the screen.
    pub fn present(&mut self) {
        for i in 0..self.windows.len() {
            if let Some(r) = self.windows[i].client.take_dirty() {
                let (ox, oy) = self.windows[i].client_origin();
                self.add_damage(Rect::new(ox + r.x, oy + r.y, r.w, r.h));
            }
        }
        if let Some(d) = self.damage.take() {
            self.compose(d);
        }
        // P6-458 (PLAN-OS 2.4, Cyber-GPU's point 2): while the screen's writes are paced (a training run asked for it),
        // at most one copy to the screen every `PACED_FRAME_US` (~10 frames a second); the changes wait in the back buffer.
        if crate::gfx::framebuffer::paced() {
            let now = crate::time::since_boot_us().unwrap_or(0);
            if now.saturating_sub(LAST_OUT_US.load(core::sync::atomic::Ordering::Relaxed)) < PACED_FRAME_US {
                return;
            }
            LAST_OUT_US.store(now, core::sync::atomic::Ordering::Relaxed);
        }
        let (screen, windows) = (&mut self.screen, &self.windows);
        crate::gfx::console::with_console(|slot| {
            if let Some(c) = slot {
                screen.present(c.framebuffer(), 0, 0);
                let mut shown = SHOWN.lock();
                shown.clear();
                shown.extend(windows.iter().filter(|w| !w.background && !w.full).map(|w| (w.id, w.outer())));
            }
        });
    }

    /// Redraws `area` of the back buffer: desktop, windows from bottom to top, cursor.
    fn compose(&mut self, area: Rect) {
        if self.lock.is_some() {
            // The back buffer is taken out while drawing (draw_lock borrows the server); its size goes with it.
            let mut s = core::mem::replace(&mut self.screen, Canvas::new(0, 0, 0));
            s.set_clip(Some(area));
            self.draw_lock(&mut s, area);
            s.set_clip(None);
            self.screen = s;
            return;
        }
        let s = &mut self.screen;
        s.set_clip(Some(area));
        draw_windows(s, &self.windows, self.menu, area);
        for (row, line) in CURSOR.iter().enumerate() {
            for (col, b) in line.bytes().enumerate() {
                match b {
                    b'#' => s.put(self.cursor.0 + col, self.cursor.1 + row, 0x000000),
                    b'.' => s.put(self.cursor.0 + col, self.cursor.1 + row, 0xFFFFFF),
                    _ => {}
                }
            }
        }
        s.set_clip(None);
    }
}

/// P6-458: when the window server last copied to the screen while paced, and the shortest time between two copies then.
static LAST_OUT_US: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
const PACED_FRAME_US: u64 = 100_000;

/// Draws the desktop and `windows` (bottom to top; the topmost one that is not an overlay has the focus color) into `area`
/// of `s`. P6-451: overlays have a yellow title bar. `menu`: the part of the desktop that is above every window but them.
fn draw_windows<W: core::borrow::Borrow<Window>>(s: &mut Canvas, windows: &[W], menu: Option<Rect>, area: Rect) {
    let (desktop, frame, idle, idle_text) = look();
    s.fill(area, desktop);
    let top = windows.iter().rposition(|w| !w.borrow().overlay).unwrap_or(usize::MAX);
    let mut menu = menu.and_then(|m| m.intersect(area));
    for (i, w) in windows.iter().map(|w| w.borrow()).enumerate() {
        if w.overlay {
            draw_menu(s, windows, menu.take(), area);
        }
        let o = w.outer();
        if o.intersect(area).is_none() {
            continue;
        }
        if w.background || w.full {
            s.copy(o.x, o.y, o.w, o.h, w.client.pixels());
            continue;
        }
        s.outline(o, BORDER, frame);
        let bar = w.title_bar();
        let (bar_bg, bar_text) = if w.overlay {
            (TITLE_OVERLAY, TITLE_OVERLAY_TEXT)
        } else if i == top {
            (TITLE_FOCUSED, TITLE_TEXT)
        } else {
            (idle, idle_text)
        };
        s.fill(Rect::new(bar.x + BORDER, bar.y + BORDER, bar.w - 2 * BORDER, bar.h - BORDER), bar_bg);
        s.text(bar.x + 8, bar.y + (TITLE_H - 10) / 2 + 1, &w.title, bar_text, 1);
        let c = w.close_button();
        s.fill(c, CLOSE_BG);
        for d in 4..CLOSE - 4 {
            s.put(c.x + d, c.y + d, TITLE_TEXT);
            s.put(c.x + CLOSE - 1 - d, c.y + d, TITLE_TEXT);
        }
        // P6-688: maximize (one square) / restore (two squares, one behind the other).
        let m = w.maximize_button();
        if m.w > 0 {
            s.fill(m, MAX_BG);
            if w.maximized() {
                s.outline(Rect::new(m.x + 6, m.y + 3, 7, 7), 1, TITLE_TEXT);
                s.fill(Rect::new(m.x + 3, m.y + 6, 7, 7), MAX_BG);
                s.outline(Rect::new(m.x + 3, m.y + 6, 7, 7), 1, TITLE_TEXT);
            } else {
                s.outline(Rect::new(m.x + 4, m.y + 4, 8, 8), 1, TITLE_TEXT);
                s.fill(Rect::new(m.x + 4, m.y + 5, 8, 1), TITLE_TEXT);
            }
        }
        let (cx, cy) = w.client_origin();
        s.copy(cx, cy, w.client.width, w.client.height, w.client.pixels());
        // P6-688: three short slanted lines in the corner that resizes.
        let g = w.grip();
        if g.w > 0 {
            for k in [4, 8, 12] {
                for d in 0..k {
                    s.put(g.x + GRIP - 2 - d, g.y + GRIP - 1 - k + d, frame);
                }
            }
        }
    }
    draw_menu(s, windows, menu, area);
}

/// The desktop's own pixels in `menu`, again, over what was drawn there; then the clip is `area` as before.
fn draw_menu<W: core::borrow::Borrow<Window>>(s: &mut Canvas, windows: &[W], menu: Option<Rect>, area: Rect) {
    if let (Some(m), Some(d)) = (menu, windows.iter().map(|w| w.borrow()).find(|w| w.background)) {
        s.set_clip(Some(m));
        s.copy(d.x, d.y, d.client.width, d.client.height, d.client.pixels());
        s.set_clip(Some(area));
    }
}

impl Server {
    /// A picture of the screen without the mouse cursor and without the windows `skip` names (P6-TUF-18: the screenshot
    /// program leaves itself out). `window` = only the topmost window left (frame and title bar included), not the desktop.
    /// Returns (width, height, pixels), or None when `window` is asked and there is none.
    pub fn capture(&self, skip: impl Fn(&Window) -> bool, window: bool) -> Option<(usize, usize, Vec<u32>)> {
        let (w, h) = self.size();
        // P6-TUF-56: while locked, a picture shows only the lock screen (nothing of the windows behind it).
        if self.lock.is_some() {
            if window {
                return None;
            }
            let mut s = Canvas::new(w, h, 0);
            self.draw_lock(&mut s, Rect::new(0, 0, w, h));
            return Some((w, h, s.pixels().to_vec()));
        }
        let mut s = Canvas::new(w, h, look().0);
        // P6-451: overlays (the one-time password) never go into a picture.
        let kept: Vec<&Window> = self.windows.iter().filter(|x| !x.overlay && !skip(x)).collect();
        draw_windows(&mut s, &kept, self.menu.filter(|_| !window), Rect::new(0, 0, w, h));
        let all = s.pixels();
        if !window {
            return Some((w, h, all.to_vec()));
        }
        let o = kept.iter().rev().find(|x| !x.background)?.outer().intersect(Rect::new(0, 0, w, h))?;
        let mut out = Vec::with_capacity(o.w * o.h);
        for y in o.y..o.y + o.h {
            out.extend_from_slice(&all[y * w + o.x..y * w + o.x + o.w]);
        }
        Some((o.w, o.h, out))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        crate::gfx::console::set_text_on_screen(true);
    }
}
