//! The "Cyber Universe" desktop: the background with the name, a bar at the bottom with the Start
//! button and the clock. Start opens a menu with the programs in /bin; a click on one starts it.
//! Escape closes the desktop (the screen goes back to the text console).
//! P6-TUF-12: the "Cauta" button next to Start, or a letter typed on the desktop, opens the launcher with search
//! (`/bin/lansator`, the letter already typed).
//! P6-TUF-34: `desktop pornire` (the kernel's start) opens the first-start steps when there are no settings yet; the
//! name given there is shown under the logo.
//! P6-TUF-28: when a closed vault exists, the desktop starts its password window (`seif fereastra`) once.
//! P6-TUF-74: the profile (`profil`): its picture (or initials on its colour) next to the greeting; no greeting when
//! the profile says `salut = "nu"`.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../profil.rs"]
#[allow(dead_code)] // the desktop only reads the profile
mod profil;

use cyber_user::gfx::{Canvas, Event, GLYPH_H, Window};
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
const MAX_W: usize = 2560;
const START_X: usize = 4;
const MAX_ITEMS: usize = 28;
/// The biggest menu (big text): its pixels are kept for that size.
const MENU_W_MAX: usize = 330;
const MENU_H_MAX: usize = MAX_ITEMS * 32 + 8;

static mut BAR_PIXELS: [u32; MAX_W * BAR_H] = [0; MAX_W * BAR_H];
static mut MENU_PIXELS: [u32; MENU_W_MAX * MENU_H_MAX] = [0; MENU_W_MAX * MENU_H_MAX];
static mut LOGO_PIXELS: [u32; 320 * 40] = [0; 320 * 40];
/// P6-TUF-74: the profile's picture by the greeting.
const AVATAR: usize = 56;
static mut AVATAR_PIXELS: [u32; AVATAR * AVATAR] = [0; AVATAR * AVATAR];

/// The programs in /bin (without the desktop itself), sorted by the file system.
struct Apps {
    names: [[u8; 32]; MAX_ITEMS],
    lens: [usize; MAX_ITEMS],
    count: usize,
}

impl Apps {
    fn read() -> Apps {
        let mut apps = Apps { names: [[0; 32]; MAX_ITEMS], lens: [0; MAX_ITEMS], count: 0 };
        let mut buf = [0u8; 1024];
        let n = cyber_user::list("/bin", &mut buf);
        if n <= 0 {
            return apps;
        }
        for line in buf[..n as usize].split(|&b| b == b'\n') {
            if line.is_empty() || line.ends_with(b"/") || line == b"desktop" || line.len() > 32 || apps.count == MAX_ITEMS {
                continue;
            }
            apps.names[apps.count][..line.len()].copy_from_slice(line);
            apps.lens[apps.count] = line.len();
            apps.count += 1;
        }
        apps
    }

    fn name(&self, i: usize) -> &str {
        core::str::from_utf8(&self.names[i][..self.lens[i]]).unwrap_or("?")
    }
}

struct Desktop {
    win: Window,
    apps: Apps,
    menu_open: bool,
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
}

/// P6-TUF-48: the bar and menu sizes for normal or big text.
struct Layout {
    scale: usize,
    start_w: usize,
    search_x: usize,
    search_w: usize,
    /// Where the bar's notices start (after Start and Cauta).
    notice_x: usize,
    item_h: usize,
    menu_w: usize,
}

fn layout(big: bool) -> Layout {
    let scale = cyber_user::tema::scale(big);
    let start_w = 5 * 6 * scale + 24;
    let search_x = START_X + start_w + 6;
    Layout { scale, start_w, search_x, search_w: start_w, notice_x: search_x + start_w + 24, item_h: 8 * scale + 8, menu_w: if big { MENU_W_MAX } else { 200 } }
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

impl Desktop {
    fn bar_y(&self) -> usize {
        self.win.height - BAR_H
    }

    fn lay(&self) -> Layout {
        layout(self.look.1)
    }

    /// The programs that fit in the menu above the bar.
    fn menu_items(&self) -> usize {
        self.apps.count.min(self.bar_y().saturating_sub(8) / self.lay().item_h)
    }

    fn menu_rect(&self) -> (usize, usize, usize, usize) {
        let l = self.lay();
        let h = self.menu_items() * l.item_h + 8;
        (START_X, self.bar_y() - h, l.menu_w, h)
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
        self.win.fill(0, 0, self.win.width, self.win.height, self.pal.background);
        self.draw_logo();
        if self.menu_open {
            self.draw_menu();
        }
        self.draw_bar();
    }

    fn draw_logo(&self) {
        // SAFETY: one thread; the only reference to LOGO_PIXELS.
        let mut c = Canvas::new(320, 40, unsafe { &mut *core::ptr::addr_of_mut!(LOGO_PIXELS) });
        c.fill(0, 0, 320, 40, self.pal.background);
        let w = c.text(0, 0, "Cyber Universe", self.pal.highlight, 3);
        let (x, y) = ((self.win.width.saturating_sub(w)) / 2, self.win.height / 3);
        self.win.draw(&c, x, y);
        // P6-TUF-34: the name given at the first start, under the logo. P6-TUF-74: with the profile's picture.
        let p = profil::Profile::read();
        let name = p.name.as_str();
        if p.greet && !name.is_empty() && name.len() <= 32 {
            c.fill(0, 0, 320, 40, self.pal.background);
            let mut line = cyber_user::text::Line::new();
            line.push("Salut, ").push(name).push("!");
            let w = c.text(0, 0, line.as_str(), self.pal.text, 2);
            let x = (self.win.width.saturating_sub(w + AVATAR + 12)) / 2;
            self.win.draw(&c, x + AVATAR + 12, y + 48 + (AVATAR - GLYPH_H * 2) / 2);
            // SAFETY: one thread; the only reference to AVATAR_PIXELS.
            let mut a = Canvas::new(AVATAR, AVATAR, unsafe { &mut *core::ptr::addr_of_mut!(AVATAR_PIXELS) });
            let pic = if p.picture.is_empty() { None } else { profil::load_picture() };
            profil::draw(&mut a, 0, 0, AVATAR, &p, pic.as_deref(), self.pal.background);
            self.win.draw(&a, x, y + 48);
        }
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
        if !line.as_str().is_empty() {
            let x = l.notice_x;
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

    fn draw_menu(&self) {
        let (x, y, w, h) = self.menu_rect();
        // SAFETY: one thread; the only reference to MENU_PIXELS.
        let pixels = unsafe { &mut (&mut *core::ptr::addr_of_mut!(MENU_PIXELS))[..w * h] };
        let mut c = Canvas::new(w, h, pixels);
        let (p, l) = (self.pal, self.lay());
        c.fill(0, 0, w, h, p.surface);
        c.fill(0, 0, w, 1, p.accent);
        for i in 0..self.menu_items() {
            c.text(12, 4 + i * l.item_h + (l.item_h - l.scale * GLYPH_H) / 2 + 1, self.apps.name(i), p.text, l.scale);
        }
        self.win.draw(&c, x, y);
    }

    fn set_menu(&mut self, open: bool) {
        self.menu_open = open;
        if open {
            self.draw_menu();
            println!("desktop: meniu deschis ({} programe)", self.menu_items());
        } else {
            let (x, y, w, h) = self.menu_rect();
            self.win.fill(x, y, w, h, self.pal.background);
        }
        self.draw_bar();
    }

    fn click(&mut self, x: usize, y: usize) {
        let (mx, my, mw, mh) = self.menu_rect();
        let l = self.lay();
        if y >= self.bar_y() + 4 && y < self.bar_y() + BAR_H - 4 && (START_X..START_X + l.start_w).contains(&x) {
            self.set_menu(!self.menu_open);
        } else if y >= self.bar_y() + 4 && y < self.bar_y() + BAR_H - 4 && (l.search_x..l.search_x + l.search_w).contains(&x) {
            self.set_menu(false);
            launcher("");
        } else if y >= self.bar_y() && x >= l.notice_x - 8 && self.crashes > self.crashes_seen {
            self.crashes_seen = self.crashes;
            println!("desktop: anuntul de cadere ascuns");
            self.draw_bar();
        } else if y >= self.bar_y() && x >= l.notice_x - 8 && x < l.notice_x + 600 && self.reminder && self.refusal.is_none() {
            for path in REMINDERS {
                let _ = cyber_user::remove(path);
            }
            println!("desktop: amintirea ascunsa");
            self.draw_bar();
        } else if y >= self.bar_y() && x >= l.notice_x - 8 && x < l.notice_x + 600 && self.mail && !self.reminder && self.refusal.is_none() {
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
        } else if y >= self.bar_y() && x >= l.notice_x - 8 && x < l.notice_x + 600 && self.refusal.is_some() {
            self.refusal = None;
            let r = cyber_user::spawn_with("/bin/settings", "drepturi");
            println!("desktop: anuntul de refuz -> Setari > Aplicatii si drepturi{}", if r < 0 { " (nu porneste)" } else { "" });
            self.draw_bar();
        } else if y >= self.bar_y() && x >= l.notice_x - 8 && x < l.notice_x + 400 && self.announced && !self.restart {
            let r = cyber_user::spawn_with("/bin/settings", "versiune noua");
            println!("desktop: anuntul de versiune noua -> Setari{}", if r < 0 { " (nu porneste)" } else { "" });
        } else if self.menu_open && (mx..mx + mw).contains(&x) && (my + 4..my + mh - 4).contains(&y) {
            let i = ((y - my - 4) / l.item_h).min(self.menu_items().saturating_sub(1));
            let mut path = [0u8; 40];
            path[..5].copy_from_slice(b"/bin/");
            path[5..5 + self.apps.lens[i]].copy_from_slice(&self.apps.names[i][..self.apps.lens[i]]);
            let path = core::str::from_utf8(&path[..5 + self.apps.lens[i]]).unwrap_or("");
            println!("desktop: pornesc {}", path);
            let r = spawn(path);
            if r < 0 {
                println!("desktop: {}: {}", path, cyber_user::error_text(r));
            }
            self.set_menu(false);
        } else if self.menu_open {
            self.set_menu(false);
        }
    }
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
    let mut d = Desktop { win, apps: Apps::read(), menu_open: false, clock: None, restart: false, announced: false, crashes: 0, crashes_seen: 0, power: "", bridge: 0, refusals_seen: 0, notified: [[0; 32]; 16], notified_n: 0, refusal: None, look: (false, false), pal: cyber_user::tema::DARK, reminder: false, mail: false };
    // P6-TUF-48: the theme of the settings, before the first drawing.
    d.look = cyber_user::tema::current();
    d.pal = cyber_user::tema::palette(d.look.0);
    if d.look != (false, false) {
        d.win.fill(0, 0, d.win.width, d.win.height, d.pal.background);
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
            Ok(Some(Event::Key('\u{1b}'))) => break,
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
                if local_time() != d.clock || new_crash || new_announced || new_refusal || cyber_user::claude_bridge() != d.bridge || (ticks % 5 == 0 && cyber_user::restart_needed(&mut buf).is_some() != d.restart) {
                    d.draw_bar();
                }
            }
        }
    }
    println!("desktop: inchis");
    0
}
