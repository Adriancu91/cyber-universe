//! The "Cyber Universe" desktop: the background with the name, a bar at the bottom with the Start
//! button and the clock. Start opens a menu with the programs in /bin; a click on one starts it.
//! Escape closes the desktop (the screen goes back to the text console).
//! P6-568 (Adrian, 21 Dec 08:30): the menu has the categories on the left (Birou, Internet, ..., `programe.rs`) and the
//! programs of the picked one on the right, each with its sign and its Romanian name. By keys: Up opens it, the arrows
//! choose, Enter starts, Escape closes the menu (only then the desktop). A program that only writes text opens in a
//! terminal. Inspiration (ideas only): the start menus with categories of desktop systems.
//! P6-TUF-12: the "Cauta" button next to Start, or a letter typed on the desktop, opens the launcher with search
//! (`/bin/lansator`, the letter already typed).
//! P6-TUF-34: `desktop pornire` (the kernel's start) opens the first-start steps when there are no settings yet; the
//! name given there is shown under the logo.
//! P6-TUF-28: when a closed vault exists, the desktop starts its password window (`seif fereastra`) once.
//! P6-TUF-74: the profile (`profil`): its picture (or initials on its colour) next to the greeting; no greeting when
//! the profile says `salut = "nu"`.
//! P6-696 (C-215 (B)): every open window has a label on the bar, after Cauta, in the order they were opened (the one in
//! front in the buttons' colour, with a gold line); a click on a label brings that window in front. The list comes from the
//! kernel (`cyber_user::taskbar`), looked at every second. The bar's notices move to after the labels.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../profil.rs"]
#[allow(dead_code)] // the desktop only reads the profile
mod profil;

#[path = "../programe.rs"]
#[allow(dead_code)] // the search words are the launcher's
mod programe;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, GLYPH_H, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{println, spawn, time};

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

// P6-TUF-48: the other colours come from the theme (`cyber_user::tema`); the dark one is the original look.
const NOTICE: u32 = 0x00_F5_B9_42;
/// P6-TUF-11: the "a program crashed" notice.
const CRASH: u32 = 0x00_E0_50_50;
/// P6-TUF-64: the colour of a reminder of the scheduled tasks.
const REMINDER: u32 = 0x00_5C_B8_E8;

const BAR_H: usize = 32;
/// P6-696: a program label on the bar: at most / at least this wide (with the 4 px gap after it).
const LABEL_MAX: usize = 180;
const LABEL_MIN: usize = 64;
const MAX_W: usize = 2560;
const START_X: usize = 4;
/// The biggest menu (big text): its pixels are kept for that size.
const MENU_W_MAX: usize = 860;
const MENU_H_MAX: usize = 24 * 32 + 8;

static mut BAR_PIXELS: [u32; MAX_W * BAR_H] = [0; MAX_W * BAR_H];
static mut MENU_PIXELS: [u32; MENU_W_MAX * MENU_H_MAX] = [0; MENU_W_MAX * MENU_H_MAX];
static mut LOGO_PIXELS: [u32; 320 * 40] = [0; 320 * 40];
/// P6-660 (C-215 (B) step 2): the mark bottom-right (hourglass, "CYBER UNIVERSE", the status card) and the big clock.
const MARK_W: usize = 300;
const MARK_H: usize = 120;
static mut MARK_PIXELS: [u32; MARK_W * MARK_H] = [0; MARK_W * MARK_H];
const CLOCK_SCALE: usize = 5;
const CLOCK_W: usize = 5 * 6 * CLOCK_SCALE;
const CLOCK_H: usize = 10 * CLOCK_SCALE;
static mut CLOCK_PIXELS: [u32; CLOCK_W * CLOCK_H] = [0; CLOCK_W * CLOCK_H];
/// The background grid's step (the proposal: a fine 40 px grid) and the hourglass colours.
const GRID: usize = 40;
const CYAN: u32 = 0x00_22_D3_EE;
const GOLD: u32 = 0x00_F5_B9_42;
/// P6-TUF-74: the profile's picture by the greeting.
const AVATAR: usize = 56;
static mut AVATAR_PIXELS: [u32; AVATAR * AVATAR] = [0; AVATAR * AVATAR];

/// The programs in /bin that the menu shows: (file name, title, sign), by category.
struct Apps {
    groups: [Vec<(String, String, &'static programe::Sign)>; programe::CATEGORIES.len()],
}

impl Apps {
    fn read() -> Apps {
        let mut apps = Apps { groups: Default::default() };
        let mut buf = alloc::vec![0u8; 4096];
        let n = cyber_user::list("/bin", &mut buf);
        if n <= 0 {
            return apps;
        }
        let text = String::from_utf8_lossy(&buf[..n as usize]);
        let mut names: Vec<&str> = text.lines().filter(|l| !l.is_empty() && !l.ends_with('/') && !programe::HIDDEN.contains(l)).collect();
        names.sort_by(|a, b| programe::rank(a).cmp(&programe::rank(b)).then(a.cmp(b)));
        for name in names {
            let known = programe::find(name);
            let category = known.map_or(programe::Category::Console, |p| p.category);
            let at = programe::CATEGORIES.iter().position(|c| c.0 == category).unwrap_or(0);
            let (title, sign) = known.map_or((name, programe::CATEGORIES[at].2), |p| (p.title, p.sign));
            apps.groups[at].push((name.to_string(), title.to_string(), sign));
        }
        apps
    }

    fn count(&self) -> usize {
        self.groups.iter().map(Vec::len).sum()
    }

    /// The rows of the menu: its longest column.
    fn rows(&self) -> usize {
        self.groups.iter().map(Vec::len).max().unwrap_or(0).max(self.groups.len())
    }
}

struct Desktop {
    win: Window,
    apps: Apps,
    menu_open: bool,
    /// P6-568: the picked category, the picked program in it, and whether the arrows are in the programs' column.
    group: usize,
    item: usize,
    in_items: bool,
    clock: Option<(u8, u8)>,
    /// P6-TUF-07: a new OS version waits on the stick for a restart (the notice is on the bar).
    restart: bool,
    /// P6-TUF-25 step 3: a release announced by the daily check is on the bar (a click opens Setari at it).
    announced: bool,
    /// P6-TUF-11: crashes since boot, and how many the user has already seen (a click on the notice hides it).
    crashes: u32,
    crashes_seen: u32,
    /// P6-TUF-31: the power profile shown in the bar ("" before the first drawing).
    power: &'static str,
    /// P6-560: the Claude bridge as the bar shows it (0 = off, nothing shown).
    bridge: u8,
    /// P6-TUF-27: refusals of installed apps already looked at, the apps already shown this session (the notice comes
    /// only at an app's first refusal), and the notice now on the bar (app, what it tried; a click opens Setari).
    refusals_seen: u64,
    notified: [[u8; 32]; 16],
    notified_n: usize,
    refusal: Option<([u8; 32], usize, [u8; 64], usize)>,
    /// P6-TUF-48: the look from the settings (light theme, big text) and its colours.
    look: (bool, bool),
    pal: cyber_user::tema::Palette,
    /// P6-TUF-64: a reminder of the scheduled tasks is on the bar (a click hides it).
    reminder: bool,
    /// P6-TUF-101: the notice of new mail (`email noi` / `email veghe`) is on the bar (a click opens the e-mail).
    mail: bool,
    /// P6-696: the kernel's list of open windows as last drawn, the labels on the bar (window id, from x, to x) and where
    /// the notices start (after the labels).
    tasks: String,
    labels: Vec<(u32, usize, usize)>,
    notice_at: usize,
}

/// P6-TUF-48: the bar and menu sizes for normal or big text.
struct Layout {
    scale: usize,
    start_w: usize,
    search_x: usize,
    search_w: usize,
    /// Where the bar's notices start (after Start and Cauta).
    notice_x: usize,
}

/// P6-568: the menu's sizes: letter scale, row height, the width of the categories' column and of the whole menu.
struct MenuLayout {
    scale: usize,
    item_h: usize,
    left_w: usize,
    w: usize,
}

fn layout(big: bool) -> Layout {
    let scale = cyber_user::tema::scale(big);
    let start_w = 5 * 6 * scale + 24;
    let search_x = START_X + start_w + 6;
    Layout { scale, start_w, search_x, search_w: start_w, notice_x: search_x + start_w + 24 }
}

/// The number of refusals since boot and the text of the newest ones (`module<TAB>what<TAB>seconds` lines).
fn refusals(buf: &mut [u8]) -> (u64, &str) {
    let n = cyber_user::modules::refusals(buf);
    if n <= 0 {
        return (0, "");
    }
    let text = core::str::from_utf8(&buf[..n as usize]).unwrap_or("");
    let (count, rest) = text.split_once('\n').unwrap_or((text, ""));
    (count.trim().parse().unwrap_or(0), rest)
}

/// P6-660: the grid's colour on a background (a shade off it, so it stays faint in both themes).
fn grid_colour(bg: u32) -> u32 {
    let shade = |c: u32| -> u32 { if bg & 0xFF > 0x80 { c.saturating_sub(0x10) } else { (c + 0x0C).min(0xFF) } };
    let (r, g, b) = ((bg >> 16) & 0xFF, (bg >> 8) & 0xFF, bg & 0xFF);
    (shade(r) << 16) | (shade(g) << 8) | shade(b)
}

/// P6-660: the background with its grid on a canvas that sits at (`ox`, `oy`) of the screen.
fn grid_on(c: &mut Canvas, ox: usize, oy: usize, w: usize, h: usize, bg: u32) {
    c.fill(0, 0, w, h, bg);
    let line = grid_colour(bg);
    for x in (0..w).filter(|x| (ox + x) % GRID == 0) {
        c.fill(x, 0, 1, h, line);
    }
    for y in (0..h).filter(|y| (oy + y) % GRID == 0) {
        c.fill(0, y, w, 1, line);
    }
}

/// P6-660: the hourglass mark, `w` x `h`: cyan above, gold below, a bar at each end.
fn hourglass(c: &mut Canvas, x: usize, y: usize, w: usize, h: usize, bars: u32) {
    let half = h / 2;
    c.fill(x, y, w, 2, bars);
    c.fill(x, y + h - 2, w, 2, bars);
    for r in 2..half {
        let width = (w * (half - r) / half).max(2);
        c.fill(x + (w - width) / 2, y + r, width, 1, CYAN);
    }
    for r in half..h - 2 {
        let width = (w * (r - half + 1) / half).max(2);
        c.fill(x + (w - width) / 2, y + r, width, 1, GOLD);
    }
}

impl Desktop {
    /// P6-660: the background (with its grid) of a part of the screen above the bar.
    fn paint_bg(&self, x: usize, y: usize, w: usize, h: usize) {
        self.win.fill(x, y, w, h, self.pal.background);
        let line = grid_colour(self.pal.background);
        let bottom = (y + h).min(self.bar_y());
        for gx in (x..x + w).filter(|gx| gx % GRID == 0) {
            if bottom > y {
                self.win.fill(gx, y, 1, bottom - y, line);
            }
        }
        for gy in (y..bottom).filter(|gy| gy % GRID == 0) {
            self.win.fill(x, gy, w, 1, line);
        }
    }

    /// P6-660: the big clock, top right.
    fn draw_clock(&self) {
        // SAFETY: one thread; the only reference to CLOCK_PIXELS.
        let mut c = Canvas::new(CLOCK_W, CLOCK_H, unsafe { &mut *core::ptr::addr_of_mut!(CLOCK_PIXELS) });
        let (x, y) = (self.win.width.saturating_sub(CLOCK_W + 24), 24);
        grid_on(&mut c, x, y, CLOCK_W, CLOCK_H, self.pal.background);
        let mut s = [b'-', b'-', b':', b'-', b'-'];
        if let Some((h, m)) = self.clock {
            s = [b'0' + h / 10, b'0' + h % 10, b':', b'0' + m / 10, b'0' + m % 10];
        }
        c.text(0, 0, core::str::from_utf8(&s).unwrap_or("--:--"), self.pal.text, CLOCK_SCALE);
        self.win.draw(&c, x, y);
    }

    fn bar_y(&self) -> usize {
        self.win.height - BAR_H
    }

    fn lay(&self) -> Layout {
        layout(self.look.1)
    }

    /// The menu in the biggest letters that fit on the screen: big text falls back to the normal size, then to the small one.
    fn menu_lay(&self) -> MenuLayout {
        let sizes = [
            MenuLayout { scale: 3, item_h: 32, left_w: 340, w: MENU_W_MAX },
            MenuLayout { scale: 2, item_h: 24, left_w: 236, w: 600 },
            MenuLayout { scale: 1, item_h: 18, left_w: 136, w: 330 },
        ];
        let (rows, room) = (self.apps.rows(), self.bar_y().min(MENU_H_MAX));
        let fits = |m: &MenuLayout| rows * m.item_h + 8 <= room && m.w + START_X <= self.win.width;
        let first = if self.look.1 { 0 } else { 1 };
        let [big, normal, small] = sizes;
        if first == 0 && fits(&big) {
            big
        } else if fits(&normal) {
            normal
        } else {
            small
        }
    }

    fn menu_rect(&self) -> (usize, usize, usize, usize) {
        let l = self.menu_lay();
        let h = (self.apps.rows() * l.item_h + 8).min(self.bar_y()).min(MENU_H_MAX);
        (START_X, self.bar_y() - h, l.w.min(self.win.width - START_X), h)
    }

    /// P6-TUF-48: reads the look again; on a change the whole desktop is drawn in the new colours.
    fn check_look(&mut self) {
        let look = cyber_user::tema::current();
        if look == self.look {
            return;
        }
        self.look = look;
        self.pal = cyber_user::tema::palette(look.0);
        println!("desktop: tema {}, text {}", if look.0 { "luminoasa" } else { "intunecata" }, if look.1 { "mare" } else { "normal" });
        self.paint_bg(0, 0, self.win.width, self.win.height);
        self.draw_logo();
        if self.menu_open {
            self.draw_menu();
            self.menu_on_top();
        }
        self.draw_bar();
    }

    fn draw_logo(&self) {
        // SAFETY: one thread; the only reference to LOGO_PIXELS.
        let mut c = Canvas::new(320, 40, unsafe { &mut *core::ptr::addr_of_mut!(LOGO_PIXELS) });
        let y = self.win.height / 3;
        // P6-660 (C-215 (B)): the name moved to the mark bottom-right, with the hourglass and the status card.
        self.draw_mark();
        // P6-TUF-34: the name given at the first start, under the logo. P6-TUF-74: with the profile's picture.
        let p = profil::Profile::read();
        let name = p.name.as_str();
        if p.greet && !name.is_empty() && name.len() <= 32 {
            let mut line = cyber_user::text::Line::new();
            line.push("Salut, ").push(name).push("!");
            let w = line.as_str().chars().count() * 12;
            let x = (self.win.width.saturating_sub(w + AVATAR + 12)) / 2;
            grid_on(&mut c, x + AVATAR + 12, y + 48 + (AVATAR - GLYPH_H * 2) / 2, 320, 40, self.pal.background);
            c.text(0, 0, line.as_str(), self.pal.text, 2);
            self.win.draw(&c, x + AVATAR + 12, y + 48 + (AVATAR - GLYPH_H * 2) / 2);
            // SAFETY: one thread; the only reference to AVATAR_PIXELS.
            let mut a = Canvas::new(AVATAR, AVATAR, unsafe { &mut *core::ptr::addr_of_mut!(AVATAR_PIXELS) });
            let pic = if p.picture.is_empty() { None } else { profil::load_picture() };
            profil::draw(&mut a, 0, 0, AVATAR, &p, pic.as_deref(), self.pal.background);
            self.win.draw(&a, x, y + 48);
        }
    }

    /// P6-660 (C-215 (B) step 2): bottom right, the hourglass, "CYBER UNIVERSE" spaced and a status card (Kronos's model
    /// on the stick, the stick itself); only files looked at, nothing started.
    fn draw_mark(&self) {
        // SAFETY: one thread; the only reference to MARK_PIXELS.
        let mut c = Canvas::new(MARK_W, MARK_H, unsafe { &mut *core::ptr::addr_of_mut!(MARK_PIXELS) });
        let (x, y) = (self.win.width.saturating_sub(MARK_W + 24), self.bar_y().saturating_sub(MARK_H + 24));
        let p = self.pal;
        grid_on(&mut c, x, y, MARK_W, MARK_H, p.background);
        hourglass(&mut c, 0, 0, 20, 30, p.dim);
        let mut at = 32;
        for ch in "CYBER UNIVERSE".chars() {
            let mut b = [0u8; 4];
            at += c.text(at, 8, ch.encode_utf8(&mut b), p.text, 2) + 3;
        }
        // The card.
        let (cy, ch) = (44, MARK_H - 44);
        c.fill(0, cy, MARK_W, ch, p.surface);
        for (fx, fy, fw, fh) in [(0, cy, MARK_W, 1), (0, cy + ch - 1, MARK_W, 1), (0, cy, 1, ch), (MARK_W - 1, cy, 1, ch)] {
            c.fill(fx, fy, fw, fh, grid_colour(p.surface));
        }
        c.fill(0, cy, 3, ch, GOLD);
        let model = cyber_user::stat("/usb/kronos/kronos_513_q8_0.kgr") >= 0;
        let stick = cyber_user::stat("/usb") >= 0;
        let rows: [(&str, &str, bool); 3] = [
            ("Kronos", if model { "modelul e pe stick" } else { "fara model pe stick" }, model),
            ("Stick", if stick { "/usb citit" } else { "lipseste" }, stick),
            ("Placa video", "doar teste si antrenare", true),
        ];
        for (i, (k, v, ok)) in rows.iter().enumerate() {
            let ry = cy + 12 + i * 22;
            c.fill(14, ry + 2, 6, 6, if *ok { CYAN } else { GOLD });
            c.text(28, ry, k, p.text, 1);
            c.text(28 + 80, ry, v, p.dim, 1);
        }
        self.win.draw(&c, x, y);
    }

    fn draw_bar(&mut self) {
        let w = self.win.width.min(MAX_W);
        // SAFETY: one thread; the only reference to BAR_PIXELS.
        let pixels = unsafe { &mut (&mut *core::ptr::addr_of_mut!(BAR_PIXELS))[..w * BAR_H] };
        let mut c = Canvas::new(w, BAR_H, pixels);
        let (p, l) = (self.pal, self.lay());
        let ty = (BAR_H - l.scale * GLYPH_H) / 2 + 1;
        c.fill(0, 0, w, BAR_H, p.bar);
        c.fill(START_X, 4, l.start_w, BAR_H - 8, if self.menu_open { p.highlight } else { p.accent });
        c.text(START_X + 12, ty, "Start", p.on_accent, l.scale);
        c.fill(l.search_x, 4, l.search_w, BAR_H - 8, p.surface);
        c.text(l.search_x + 12, ty, "Cauta", p.text, l.scale);
        self.clock = local_time();
        self.draw_clock();
        let mut s = [b'-', b'-', b':', b'-', b'-'];
        if let Some((h, m)) = self.clock {
            s = [b'0' + h / 10, b'0' + h % 10, b':', b'0' + m / 10, b'0' + m % 10];
        }
        let text = core::str::from_utf8(&s).unwrap_or("--:--");
        let clock_w = 5 * 6 * l.scale;
        c.text(w - clock_w - 12, ty, text, p.text, l.scale);
        // P6-TUF-31: the power profile, small, before the clock (only the choice; no effect yet).
        let power = power_profile();
        let power_w = power.len() * 6 + 16;
        c.fill(w - clock_w - 24 - power_w, 8, power_w, BAR_H - 16, p.surface);
        c.text(w - clock_w - 16 - power_w, (BAR_H - GLYPH_H) / 2, power, p.text, 1);
        if power != self.power {
            println!("desktop: profil de putere {}", power);
            self.power = power;
        }
        // P6-560 (C-202): while the Claude bridge runs, its sign is always on the bar, beside the notices and never under them.
        let bridge = cyber_user::claude_bridge();
        let mut bridge_w = 0;
        if bridge != 0 {
            let name = if bridge == 2 { "PUNTE CLAUDE" } else { "PUNTE (suna)" };
            bridge_w = name.len() * 6 + 24;
            let x = w.saturating_sub(clock_w + 24 + power_w + bridge_w);
            c.fill(x, 8, bridge_w - 8, BAR_H - 16, NOTICE);
            c.text(x + 8, (BAR_H - GLYPH_H) / 2, name, p.on_notice, 1);
        }
        if bridge != self.bridge {
            println!("desktop: puntea Claude pe bara: {}", ["nu", "suna", "legata"].get(bridge as usize).unwrap_or(&"?"));
            self.bridge = bridge;
        }
        let mut buf = [0u8; 160];
        let restart = cyber_user::restart_needed(&mut buf);
        let mut crash_buf = [0u8; 1024];
        let (crashes, last) = cyber_user::last_crash(&mut crash_buf);
        let crash = last.filter(|_| crashes > self.crashes_seen);
        if crashes != self.crashes {
            if let Some((program, cause)) = last {
                println!("desktop: program cazut: {} ({}), {} de la pornire", program, cause, crashes);
            }
            self.crashes = crashes;
        }
        // P6-TUF-27 step 5: an installed app refused something for the first time this session.
        let mut ref_buf = [0u8; 2048];
        let (count, recent) = refusals(&mut ref_buf);
        if count > self.refusals_seen {
            let fresh = (count - self.refusals_seen) as usize;
            for l in recent.lines().take(fresh) {
                let mut parts = l.split('\t');
                let (module, what) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                let known = self.notified[..self.notified_n].iter().any(|n| n.starts_with(module.as_bytes()) && n.get(module.len()) == Some(&0));
                if module.is_empty() || module.len() >= 32 || known {
                    continue;
                }
                if self.notified_n < self.notified.len() {
                    self.notified[self.notified_n][..module.len()].copy_from_slice(module.as_bytes());
                    self.notified_n += 1;
                }
                let (mut m, mut w) = ([0u8; 32], [0u8; 64]);
                m[..module.len()].copy_from_slice(module.as_bytes());
                let wl = what.len().min(64);
                w[..wl].copy_from_slice(&what.as_bytes()[..wl]);
                self.refusal = Some((m, module.len(), w, wl));
                println!("desktop: {} a fost oprit: {} (primul refuz in sesiune)", module, what);
            }
            self.refusals_seen = count;
        }
        let mut line = cyber_user::text::Line::new();
        let mut colour = NOTICE;
        let refusal = self.refusal.as_ref().map(|(m, ml, w, wl)| (core::str::from_utf8(&m[..*ml]).unwrap_or("?"), core::str::from_utf8(&w[..*wl]).unwrap_or("?")));
        if let (None, Some((module, what))) = (crash, refusal) {
            line.push(module).push(" a fost oprit: ").push(what).push(" - clic = Setari > Aplicatii si drepturi");
            colour = CRASH;
        } else if let Some((program, cause)) = crash {
            // A crash is shown before the restart notice; a click on it hides it until the next one.
            line.push(program.rsplit('/').next().unwrap_or(program)).push(" a cazut: ").push(cause).push(" - raport in Jurnale, clic = ascunde");
            colour = CRASH;
        }
        // P6-TUF-64: a reminder of the scheduled tasks, after the crash and refusal notices.
        let mut rem_buf = [0u8; 256];
        let reminder = if line.as_str().is_empty() { reminder(&mut rem_buf) } else { None };
        // P6-TUF-101: new mail, after a reminder.
        let mut mail_buf = [0u8; 256];
        let mail = if line.as_str().is_empty() && reminder.is_none() { mail_notice(&mut mail_buf) } else { None };
        if let Some((text, when)) = reminder {
            line.push("Amintire (").push(when.get(11..).unwrap_or(when)).push("): ").push(text).push(" - clic = ascunde");
            colour = REMINDER;
        } else if let Some((text, when)) = mail {
            line.push("E-mail (").push(when.get(11..).unwrap_or(when)).push("): ").push(text).push(" - clic = deschide");
            colour = REMINDER;
        } else if let (true, Some((running, new))) = (line.as_str().is_empty(), restart) {
            line.push("Repornire necesara: pe stick e ").push(new).push(" (merge ").push(running).push(")");
        }
        if reminder.is_some() != self.reminder {
            if let Some((text, _)) = reminder {
                println!("desktop: amintire pe bara: {}", text);
            }
            self.reminder = reminder.is_some();
        }
        if mail.is_some() != self.mail {
            if mail.is_some() {
                // P6-517: not the text: this line may land in a report that goes to the hub.
                println!("desktop: e-mail nou pe bara");
            }
            self.mail = mail.is_some();
        }
        // P6-TUF-25 step 3: after the crash and the restart notices, a release waiting for Adrian's click.
        let mut ann_buf = [0u8; 512];
        let announced = cyber_user::settings::announced(&mut ann_buf);
        if let (true, Some((tag, kind, _))) = (line.as_str().is_empty(), announced) {
            line.push("Versiune noua ").push(tag).push(" (").push(kind).push("): clic = Setari > Actualizari");
        }
        if announced.is_some() != self.announced {
            match announced {
                Some((tag, kind, _)) => println!("desktop: versiune noua anuntata: {} ({})", tag, kind),
                None => println!("desktop: anuntul de versiune noua a disparut"),
            }
            self.announced = announced.is_some();
        }
        // P6-696: the program labels, then the notice after them (with a notice, the labels keep at most 2/5 of the room).
        let right = w.saturating_sub(clock_w + 40 + power_w + bridge_w + 12);
        self.notice_at = self.draw_labels(&mut c, right, !line.as_str().is_empty());
        if !line.as_str().is_empty() {
            let x = self.notice_at;
            let room = w.saturating_sub(x + clock_w + 40 + power_w + bridge_w + 12);
            let n = line.as_str().chars().count();
            // Big letters when they fit before the clock, small ones otherwise.
            let scale = if n * 12 <= room { 2 } else { 1 };
            let width = (n * 6 * scale + 16).min(room + 16);
            c.fill(x - 8, 4, width, BAR_H - 8, colour);
            c.text(x, (BAR_H - scale * GLYPH_H) / 2 + 1, line.as_str(), p.on_notice, scale);
        }
        if let Some((running, new)) = restart {
            if !self.restart {
                println!("desktop: repornire necesara (merge {}, pe stick e {})", running, new);
            }
        }
        self.restart = restart.is_some();
        let y = self.bar_y();
        self.win.draw(&c, 0, y);
    }

    /// P6-696: draws the labels of the open windows from after Cauta up to `right`; returns where a notice's text starts.
    fn draw_labels(&mut self, c: &mut Canvas, right: usize, notice: bool) -> usize {
        let (p, l) = (self.pal, self.lay());
        let text = task_text();
        let changed = text != self.tasks;
        self.tasks = text;
        let tasks = parse_tasks(&self.tasks);
        self.labels.clear();
        if changed {
            let front = tasks.iter().position(|t| t.2);
            println!("desktop: bara: {} etichete (in fata: {})", tasks.len(), front.map_or("niciuna".to_string(), |i| format!("a {}-a", i + 1)));
        }
        if tasks.is_empty() {
            return l.notice_x;
        }
        let start = l.notice_x - 8;
        let avail = right.saturating_sub(start);
        let room = if notice { avail * 2 / 5 } else { avail };
        let n = tasks.len();
        let (lw, shown) = match room / n {
            fit if fit >= LABEL_MIN => (fit.min(LABEL_MAX), n),
            // Too many: as many as fit at the smallest width, the last place says how many more.
            _ => (LABEL_MIN, (room / LABEL_MIN).saturating_sub(1).min(n)),
        };
        let ty = (BAR_H - GLYPH_H) / 2;
        let mut x = start;
        for (id, title, focus) in tasks.iter().take(shown) {
            let (back, ink) = if *focus { (p.accent, p.on_accent) } else { (p.surface, p.text) };
            c.fill(x, 4, lw - 4, BAR_H - 8, back);
            if *focus {
                c.fill(x, BAR_H - 6, lw - 4, 2, GOLD);
            }
            let title = if title.is_empty() { "(fara nume)" } else { title };
            let room_chars = (lw - 4 - 12) / 6;
            let cut: String = if title.chars().count() > room_chars {
                title.chars().take(room_chars.saturating_sub(1)).chain(core::iter::once('~')).collect()
            } else {
                title.to_string()
            };
            c.text(x + 6, ty, &cut, ink, 1);
            self.labels.push((*id, x, x + lw - 4));
            x += lw;
        }
        // RO72-3 (hub e25-revizie-os T72): the "+n" box only where it fits (with less than one small label of room it
        // used to be drawn past `right`, towards the clock).
        if shown < n && x + LABEL_MIN <= start + room {
            let more = format!("+{}", n - shown);
            c.fill(x, 4, LABEL_MIN - 4, BAR_H - 8, p.surface);
            c.text(x + 6, ty, &more, p.dim, 1);
            x += LABEL_MIN;
        }
        x + 12
    }

    fn draw_menu(&self) {
        let (x, y, w, h) = self.menu_rect();
        // SAFETY: one thread; the only reference to MENU_PIXELS.
        let pixels = unsafe { &mut (&mut *core::ptr::addr_of_mut!(MENU_PIXELS))[..w * h] };
        let mut c = Canvas::new(w, h, pixels);
        let (p, l) = (self.pal, self.menu_lay());
        c.fill(0, 0, w, h, p.surface);
        c.fill(0, 0, w, 1, p.accent);
        c.fill(l.left_w, 8, 1, h - 16, p.dim);
        // The picked row of the column the keys are in is a button; the open category keeps the desktop's colour.
        let mut row = |x: usize, w: usize, i: usize, sign: &programe::Sign, text: &str, pick: Option<bool>| {
            let y = 4 + i * l.item_h;
            let (back, ink, mark) = match pick {
                Some(true) => (p.accent, p.on_accent, p.on_accent),
                Some(false) => (p.background, p.text, p.highlight),
                None => (p.surface, p.text, p.highlight),
            };
            c.fill(x, y, w, l.item_h, back);
            let dot = if l.scale == 3 { 2 } else { 1 };
            let (sx, sy) = (x + 8, y + (l.item_h - 12 * dot) / 2);
            for (r, line) in sign.iter().enumerate() {
                for (col, _) in line.bytes().enumerate().filter(|(_, b)| *b == b'#') {
                    c.fill(sx + col * dot, sy + r * dot, dot, dot, mark);
                }
            }
            c.text(sx + 12 * dot + 8, y + (l.item_h - l.scale * GLYPH_H) / 2 + 1, text, ink, l.scale);
        };
        for (i, (_, name, sign)) in programe::CATEGORIES.iter().enumerate() {
            row(4, l.left_w - 8, i, sign, name, (i == self.group).then_some(!self.in_items));
        }
        for (i, (_, title, sign)) in self.apps.groups[self.group].iter().enumerate() {
            row(l.left_w + 5, w - l.left_w - 9, i, sign, title, (self.in_items && i == self.item).then_some(true));
        }
        // P6-660: the open category has a gold bar at its left.
        c.fill(4, 4 + self.group * l.item_h, 3, l.item_h, GOLD);
        self.win.draw(&c, x, y);
    }

    /// The open menu above the windows, with the keys.
    fn menu_on_top(&self) {
        let (x, y, w, h) = self.menu_rect();
        cyber_user::taskbar::menu(x, y, w, h);
    }

    fn set_menu(&mut self, open: bool) {
        let was = self.menu_open;
        self.menu_open = open;
        if open {
            (self.item, self.in_items) = (0, false);
            self.draw_menu();
            self.menu_on_top();
            println!("desktop: meniu deschis ({} categorii, {} programe): {}", programe::CATEGORIES.len(), self.apps.count(), programe::CATEGORIES[self.group].1);
        } else if was {
            let (x, y, w, h) = self.menu_rect();
            cyber_user::taskbar::menu(0, 0, 0, 0);
            self.paint_bg(x, y, w, h);
            self.draw_logo(); // the menu is wide enough to cover a part of it
        }
        self.draw_bar();
    }

    /// Shows category `i`.
    fn show_group(&mut self, i: usize) {
        self.group = i.min(programe::CATEGORIES.len() - 1);
        (self.item, self.in_items) = (0, false);
        println!("desktop: meniu: {} ({} programe)", programe::CATEGORIES[self.group].1, self.apps.groups[self.group].len());
        self.draw_menu();
    }

    /// Starts program `i` of the open category and closes the menu.
    fn start_item(&mut self, i: usize) {
        let Some((name, ..)) = self.apps.groups[self.group].get(i) else { return };
        let path = format!("/bin/{}", name);
        let r = if programe::in_terminal(name) {
            println!("desktop: pornesc {} in terminal", path);
            cyber_user::spawn_with("/bin/terminal", &format!("run {}", name))
        } else {
            println!("desktop: pornesc {}", path);
            spawn(&path)
        };
        if r < 0 {
            println!("desktop: {}: {}", path, cyber_user::error_text(r));
        }
        self.set_menu(false);
    }

    /// A key while the menu is open; false = not one of the menu's keys.
    fn menu_key(&mut self, k: char) -> bool {
        let items = self.apps.groups[self.group].len();
        match k {
            KEY_UP | KEY_DOWN if self.in_items => {
                self.item = if k == KEY_DOWN { self.item + 1 } else { self.item + items - 1 } % items.max(1);
                self.draw_menu();
            }
            KEY_UP | KEY_DOWN => {
                let n = programe::CATEGORIES.len();
                self.show_group(if k == KEY_DOWN { self.group + 1 } else { self.group + n - 1 } % n);
            }
            KEY_RIGHT | '\n' if !self.in_items => {
                (self.item, self.in_items) = (0, items > 0);
                self.draw_menu();
            }
            KEY_LEFT => {
                self.in_items = false;
                self.draw_menu();
            }
            '\n' => self.start_item(self.item),
            '\u{1b}' => self.set_menu(false),
            _ => return false,
        }
        true
    }

    fn click(&mut self, x: usize, y: usize) {
        let (mx, my, mw, mh) = self.menu_rect();
        let l = self.lay();
        let label = self.labels.iter().find(|(_, from, to)| (*from..*to).contains(&x)).map(|t| t.0);
        if let (true, Some(id)) = (y >= self.bar_y() + 4, label) {
            // P6-696: the label's window comes in front (the menu closes first).
            if self.menu_open {
                self.set_menu(false);
            }
            let r = cyber_user::taskbar::raise(id);
            println!("desktop: eticheta -> fereastra in fata{}", if r < 0 { " (refuzat)" } else { "" });
            self.draw_bar();
        } else if y >= self.bar_y() + 4 && (START_X..START_X + l.start_w).contains(&x) {
            self.set_menu(!self.menu_open);
        } else if y >= self.bar_y() + 4 && (l.search_x..l.search_x + l.search_w).contains(&x) {
            self.set_menu(false);
            launcher("");
        } else if y >= self.bar_y() && x >= self.notice_at - 8 && self.crashes > self.crashes_seen {
            self.crashes_seen = self.crashes;
            println!("desktop: anuntul de cadere ascuns");
            self.draw_bar();
        } else if y >= self.bar_y() && x >= self.notice_at - 8 && x < self.notice_at + 600 && self.reminder && self.refusal.is_none() {
            for path in REMINDERS {
                let _ = cyber_user::remove(path);
            }
            println!("desktop: amintirea ascunsa");
            self.draw_bar();
        } else if y >= self.bar_y() && x >= self.notice_at - 8 && x < self.notice_at + 600 && self.mail && !self.reminder && self.refusal.is_none() {
            // The window shows INBOX, which takes the notice away (`email.rs`, seen_now); removed here too, so that it
            // goes even when the window cannot reach the server.
            // P6-528: the window opens on the account the text speaks of; when other accounts wait in the notice too, it
            // stays for them (`email.rs` rewrites it).
            let mut buf = [0u8; 512];
            let mut words = cyber_user::text::Line::new();
            let others = mail_accounts(&mut buf, &mut words);
            if !others {
                for path in MAIL_NOTICES {
                    let _ = cyber_user::remove(path);
                }
            }
            let r = if words.as_str().is_empty() { spawn("/bin/email") } else { cyber_user::spawn_with("/bin/email", words.as_str()) };
            println!("desktop: vestea e-mailului -> email{}", if r < 0 { " (nu porneste)" } else { "" });
            self.draw_bar();
        } else if y >= self.bar_y() && x >= self.notice_at - 8 && x < self.notice_at + 600 && self.refusal.is_some() {
            self.refusal = None;
            let r = cyber_user::spawn_with("/bin/settings", "drepturi");
            println!("desktop: anuntul de refuz -> Setari > Aplicatii si drepturi{}", if r < 0 { " (nu porneste)" } else { "" });
            self.draw_bar();
        } else if y >= self.bar_y() && x >= self.notice_at - 8 && x < self.notice_at + 400 && self.announced && !self.restart {
            let r = cyber_user::spawn_with("/bin/settings", "versiune noua");
            println!("desktop: anuntul de versiune noua -> Setari{}", if r < 0 { " (nu porneste)" } else { "" });
        } else if self.menu_open && (mx..mx + mw).contains(&x) && (my + 4..my + mh - 4).contains(&y) {
            // P6-568: a category on the left opens on the right; a program on the right starts; the empty part does nothing.
            let m = self.menu_lay();
            let i = (y - my - 4) / m.item_h;
            if x < mx + m.left_w {
                if i < programe::CATEGORIES.len() {
                    self.show_group(i);
                }
            } else {
                self.start_item(i);
            }
        } else if self.menu_open {
            self.set_menu(false);
        }
    }
}

/// P6-696: the kernel's list of open windows (`id<TAB>1|0<TAB>title` lines); empty when it cannot be read.
fn task_text() -> String {
    let mut buf = alloc::vec![0u8; 4096];
    let n = cyber_user::taskbar::list(&mut buf);
    if n <= 0 {
        return String::new();
    }
    let n = (n as usize).min(buf.len());
    // A cut list loses only its last (partial) line.
    let text = String::from_utf8_lossy(&buf[..n]);
    match text.rfind('\n') {
        Some(end) => text[..=end].to_string(),
        None => String::new(),
    }
}

/// P6-696: (window id, title, has the focus) from `task_text`.
fn parse_tasks(text: &str) -> Vec<(u32, &str, bool)> {
    text.lines()
        .filter_map(|l| {
            let mut parts = l.splitn(3, '\t');
            let id = parts.next()?.parse().ok()?;
            let focus = parts.next()? == "1";
            Some((id, parts.next().unwrap_or(""), focus))
        })
        .collect()
}

/// P6-TUF-12: opens the launcher, with `typed` already in its search box.
fn launcher(typed: &str) {
    let r = if typed.is_empty() { spawn("/bin/lansator") } else { cyber_user::spawn_with("/bin/lansator", typed) };
    if r < 0 {
        println!("desktop: /bin/lansator: {}", cyber_user::error_text(r));
    } else {
        println!("desktop: lansatorul deschis");
    }
}

/// P6-TUF-31: the name of the power profile chosen in the settings.
fn power_profile() -> &'static str {
    let mut buf = [0u8; 512];
    cyber_user::settings::POWER[cyber_user::settings::power(cyber_user::settings::read(&mut buf))].1
}

/// P6-TUF-64: where the scheduled tasks put a reminder (text, date, task; `kernel/src/planificate.rs`).
const REMINDERS: [&str; 2] = ["/usb/amintire.txt", "/disk/amintire.txt"];

/// The reminder waiting on the bar: (text, "AAAA-LL-ZZ HH:MM").
fn reminder(buf: &mut [u8]) -> Option<(&str, &str)> {
    for path in REMINDERS {
        let fd = cyber_user::open(path);
        if fd < 0 {
            continue;
        }
        let n = cyber_user::read(fd, buf).max(0) as usize;
        cyber_user::close(fd);
        let mut lines = core::str::from_utf8(&buf[..n]).ok()?.lines();
        let text = lines.next().filter(|t| !t.is_empty())?;
        return Some((text, lines.next().unwrap_or("")));
    }
    None
}

/// P6-TUF-101: where `email noi` / `email veghe` put the notice of new mail (text, date; `user/src/bin/email.rs`).
const MAIL_NOTICES: [&str; 2] = ["/usb/email/veste.txt", "/disk/email/veste.txt"];

/// The notice of new mail: (text, "AAAA-LL-ZZ HH:MM").
fn mail_notice(buf: &mut [u8]) -> Option<(&str, &str)> {
    for path in MAIL_NOTICES {
        let fd = cyber_user::open(path);
        if fd < 0 {
            continue;
        }
        let n = cyber_user::read(fd, buf).max(0) as usize;
        cyber_user::close(fd);
        let mut lines = core::str::from_utf8(&buf[..n]).ok()?.lines();
        let text = lines.next().filter(|t| !t.is_empty())?;
        return Some((text, lines.next().unwrap_or("")));
    }
    None
}

/// P6-528: the notice's 4th line, `-:1 birou:2` (`-` = the main account; the last one is the one its text speaks of).
/// Puts `contul <nume>` in `words` when that is not the main account; returns whether more accounts than one are in it.
fn mail_accounts(buf: &mut [u8], words: &mut cyber_user::text::Line) -> bool {
    for path in MAIL_NOTICES {
        let fd = cyber_user::open(path);
        if fd < 0 {
            continue;
        }
        let n = cyber_user::read(fd, buf).max(0) as usize;
        cyber_user::close(fd);
        let line = core::str::from_utf8(&buf[..n]).unwrap_or("").lines().nth(3).unwrap_or("");
        if let Some((name, _)) = line.split_ascii_whitespace().last().and_then(|w| w.split_once(':')).filter(|(n, _)| *n != "-") {
            words.push("contul ").push(name);
        }
        return line.split_ascii_whitespace().count() > 1;
    }
    false
}

/// Whether there is an e-mail account: `email.conf` or (P6-528) only `email-<nume>.conf`, on the stick or in /etc.
fn has_mail_account() -> bool {
    let mut buf = [0u8; 8192];
    ["/usb", "/etc"].iter().any(|dir| {
        let n = cyber_user::list(dir, &mut buf).max(0) as usize;
        core::str::from_utf8(&buf[..n]).unwrap_or("").lines().any(|f| f == "email.conf" || f.starts_with("email-") && f.ends_with(".conf"))
    }) || ["/usb/email.conf", "/etc/email.conf"].iter().any(|p| cyber_user::stat(p) != cyber_user::E_NOT_FOUND)
}

/// Hour and minute of the computer's clock moved by the time zone from the settings (`settings` app).
fn local_time() -> Option<(u8, u8)> {
    let mut buf = [0u8; 512];
    let zone = cyber_user::settings::display_zone(cyber_user::settings::read(&mut buf));
    time().map(|t| ((t.hour as i32 + zone).rem_euclid(24) as u8, t.minute))
}

fn main() -> i64 {
    let win = match Window::open_desktop() {
        Ok(w) => w,
        Err(e) => {
            println!("desktop: nu pot deschide desktopul ({})", cyber_user::error_text(e));
            return 1;
        }
    };
    println!("desktop: pornit ({}x{})", win.width, win.height);
    let mut d = Desktop { win, apps: Apps::read(), menu_open: false, group: 0, item: 0, in_items: false, clock: None, restart: false, announced: false, crashes: 0, crashes_seen: 0, power: "", bridge: 0, refusals_seen: 0, notified: [[0; 32]; 16], notified_n: 0, refusal: None, look: (false, false), pal: cyber_user::tema::DARK, reminder: false, mail: false, tasks: String::new(), labels: Vec::new(), notice_at: 0 };
    d.notice_at = d.lay().notice_x;
    // P6-TUF-48: the theme of the settings, before the first drawing.
    d.look = cyber_user::tema::current();
    d.pal = cyber_user::tema::palette(d.look.0);
    // P6-660: the background is always painted (its grid), not only for another theme.
    d.paint_bg(0, 0, d.win.width, d.win.height);
    if d.look != (false, false) {
        println!("desktop: tema {}, text {}", if d.look.0 { "luminoasa" } else { "intunecata" }, if d.look.1 { "mare" } else { "normal" });
    }
    let mut ticks = 0u32;
    d.draw_logo();
    d.draw_bar();
    match d.clock {
        Some((h, m)) => println!("desktop: ceas {:02}:{:02}", h, m),
        None => println!("desktop: fara ceas"),
    }
    // P6-TUF-34: at a real start (`desktop pornire`, from the kernel) with no settings yet: the first-start steps.
    let mut set_buf = [0u8; 2048];
    if cyber_user::args().nth(1) == Some("pornire") && cyber_user::settings::read(&mut set_buf).is_empty() {
        // P6-415: print before the spawn, so this line always comes before the child's first line on the serial
        // (printed after the spawn, the child could win the race and the ordered check of the test failed, CI 639).
        println!("desktop: fara setari: prima pornire");
        let r = spawn("/bin/prima-pornire");
        if r < 0 {
            println!("desktop: prima-pornire nu porneste ({})", cyber_user::error_text(r));
        }
    }
    // P6-TUF-28 step 3: a closed vault asks for its password once, at the start of the desktop.
    // P6-TUF-40: unless turned off in Setari > Pornire.
    if cyber_user::seif::status() == 1 && cyber_user::settings::service_on(cyber_user::settings::read(&mut set_buf), "seif") {
        let r = cyber_user::spawn_with("/bin/seif", "fereastra");
        if r < 0 {
            println!("desktop: nu pot porni fereastra seifului ({})", cyber_user::error_text(r));
        }
    }
    // P6-TUF-101: at a real start, with an e-mail account: the look for new mail (`verifica = N` in the account;
    // without it `email veghe` ends at once).
    if cyber_user::args().nth(1) == Some("pornire") && has_mail_account() {
        let r = cyber_user::spawn_with("/bin/email", "veghe");
        if r < 0 {
            println!("desktop: nu pot porni veghea e-mailului ({})", cyber_user::error_text(r));
        }
    }
    loop {
        match d.win.wait_event_for(1000) {
            Err(()) => break,
            Ok(Some(Event::Key(k))) if d.menu_open && d.menu_key(k) => {}
            Ok(Some(Event::Key('\u{1b}'))) => break,
            Ok(Some(Event::Key(KEY_UP))) => d.set_menu(true),
            Ok(Some(Event::Key(k))) if k.is_alphanumeric() => {
                d.set_menu(false);
                let mut b = [0u8; 4];
                launcher(k.encode_utf8(&mut b));
            }
            Ok(Some(Event::Click { x, y, buttons })) if buttons & 1 != 0 => d.click(x, y),
            Ok(_) => {
                ticks += 1;
                // P6-TUF-28: asking the vault's status lets the kernel close it after the idle limit (wipes the key).
                if ticks % 30 == 0 {
                    cyber_user::seif::status();
                }
                // The clock every second; a new version on the stick (P6-TUF-07) and a crash (P6-TUF-11) every 5 seconds.
                let mut buf = [0u8; 160];
                let mut crash_buf = [0u8; 1024];
                let new_crash = ticks % 5 == 0 && cyber_user::last_crash(&mut crash_buf).0 != d.crashes;
                let mut ann_buf = [0u8; 512];
                let new_announced = ticks % 5 == 0 && cyber_user::settings::announced(&mut ann_buf).is_some() != d.announced;
                let mut ref_buf = [0u8; 32];
                let new_refusal = ticks % 5 == 0 && refusals(&mut ref_buf).0 != d.refusals_seen;
                if ticks % 2 == 0 {
                    d.check_look();
                }
                // P6-696: a window opened, closed or brought in front since the last drawing.
                let new_tasks = task_text() != d.tasks;
                if new_tasks || local_time() != d.clock || new_crash || new_announced || new_refusal || cyber_user::claude_bridge() != d.bridge || (ticks % 5 == 0 && cyber_user::restart_needed(&mut buf).is_some() != d.restart) {
                    d.draw_bar();
                }
            }
        }
    }
    println!("desktop: inchis");
    0
}
