//! Modules: the installed modules (start, stop, remove) and the packages in /disk/pachete (install).
//! Click a line, then a button at the top. `q` or Escape closes the window.
//! P6-TUF-27: installing asks first. `modules <cale.cum>` (what Files starts for a package) and the Instaleaza button
//! show the package's name, version and the rights it asks for in plain words, with "Permite" (Enter) and "Anuleaza"
//! (Esc). Permite installs and approves exactly those rights; Anuleaza installs nothing.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../catalog.rs"]
#[allow(dead_code)]
mod catalog;

use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::modules;
use cyber_user::text::Line;
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

const W: usize = 520;
const H: usize = 360;
const BAR_H: usize = 28;
const INSTALLED_Y: usize = 48;
const PACKAGES_Y: usize = 190;
const ROW_H: usize = 20;
const ROWS: usize = 6;
const PACKAGES: &str = "/disk/pachete";

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BUTTON: u32 = 0x00_20_70_C0;
const WHITE: u32 = 0x00_FF_FF_FF;
const SELECTED: u32 = 0x00_C8_DC_F0;
const RUNNING: u32 = 0x00_20_A0_50;
const OFF: u32 = 0x00_DD_E3_EA;
/// The confirm view's buttons (x, y, w, h).
const ALLOW_R: (usize, usize, usize, usize) = (W - 16 - 140, H - 52, 140, 36);
const CANCEL_R: (usize, usize, usize, usize) = (W - 16 - 140 - 12 - 140, H - 52, 140, 36);

/// A package waiting for Adrian's "Permite" (P6-TUF-27).
struct Ask {
    path: String,
    name: String,
    version: String,
    description: String,
    rights: Vec<String>,
}

fn read_exact(fd: i64, buf: &mut [u8]) -> bool {
    let mut got = 0;
    while got < buf.len() {
        let n = cyber_user::read(fd, &mut buf[got..]);
        if n <= 0 {
            return false;
        }
        got += n as usize;
    }
    true
}

/// `module.toml` of the package at `path` (ustar), read entry by entry without loading the whole package.
fn package_manifest(path: &str) -> Option<String> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut h = [0u8; 512];
    let mut skip = [0u8; 512];
    let mut out = None;
    while read_exact(fd, &mut h) && h.iter().any(|&b| b != 0) {
        let name_end = h[..100].iter().position(|&b| b == 0).unwrap_or(100);
        let size_text = core::str::from_utf8(&h[124..136]).unwrap_or("").trim_matches(|c: char| c == '\0' || c == ' ');
        let Ok(size) = usize::from_str_radix(size_text, 8) else { break };
        let blocks = size.div_ceil(512);
        if &h[..name_end] == b"module.toml" || &h[..name_end] == b"./module.toml" {
            if size > 16 * 1024 {
                break;
            }
            let mut data = alloc::vec![0u8; blocks * 512];
            if read_exact(fd, &mut data) {
                out = Some(String::from_utf8_lossy(&data[..size]).into_owned());
            }
            break;
        }
        if (0..blocks).any(|_| !read_exact(fd, &mut skip)) {
            break;
        }
    }
    cyber_user::close(fd);
    out
}

impl Ask {
    fn read(path: &str) -> Result<Ask, &'static str> {
        let m = package_manifest(path).ok_or("pachetul nu se poate citi (nu are module.toml)")?;
        let name = catalog::manifest_value(&m, "name").filter(|n| catalog::valid_name(n)).ok_or("pachetul nu are un nume bun")?;
        Ok(Ask {
            path: path.into(),
            name,
            version: catalog::manifest_value(&m, "version").unwrap_or_default(),
            description: catalog::manifest_value(&m, "description").unwrap_or_default(),
            rights: catalog::manifest_list(&m, "drepturi"),
        })
    }

    fn draw(&self, c: &mut Canvas, win: &Window, status: &str) {
        c.fill(0, 0, W, H, BG);
        let mut l = Line::new();
        l.push("Instalezi ").push(&self.name).push(" ").push(&self.version).push("?");
        c.text(16, 12, l.as_str(), TEXT, 2);
        c.text(16, 40, &self.description, DIM, 1);
        c.text(16, 64, "Va putea:", TEXT, 1);
        let mut y = 82;
        c.text(28, y, "- sa-si tina datele in dosarul lui (mereu)", TEXT, 1);
        for r in self.rights.iter().take(10) {
            y += 16;
            let mut l = Line::new();
            l.push("- ").push(&catalog::right_words(r));
            c.text(28, y, l.as_str(), TEXT, 1);
        }
        y += 24;
        c.text(16, y, "Nimic altceva: restul fisierelor, secretele si celelalte programe raman ascunse.", DIM, 1);
        c.text(16, y + 16, "Drepturile se pot retrage oricand din Setari > Aplicatii si drepturi.", DIM, 1);
        c.text(16, H - 74, status, DIM, 1);
        let (x, y, w, h) = CANCEL_R;
        c.fill(x, y, w, h, OFF);
        c.text(x + 16, y + 10, "Anuleaza", TEXT, 2);
        let (x, y, w, h) = ALLOW_R;
        c.fill(x, y, w, h, BUTTON);
        c.text(x + 22, y + 10, "Permite", WHITE, 2);
        win.present_all(c);
    }

    /// Installs the package and approves the rights shown. Returns the line for the status bar.
    fn allow(&self) -> Line {
        let mut msg = Line::new();
        let r = modules::install(&self.path);
        if r < 0 {
            msg.push("eroare: ").push(error_text(r));
        } else {
            let a = if self.rights.is_empty() { 0 } else { modules::approve(&self.name) };
            msg.push("instalat ").push(&self.name).push(" ").push(&self.version);
            if a < 0 {
                msg.push("; drepturile NU sunt aprobate: ").push(error_text(a));
            } else if !self.rights.is_empty() {
                msg.push("; drepturile aratate sunt aprobate");
            }
        }
        println!("module: {}", msg.as_str());
        msg
    }
}

fn inside(r: (usize, usize, usize, usize), x: usize, y: usize) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

/// The confirm view: Some(true) = Permite, Some(false) = Anuleaza, None = the window closed.
fn confirm(ask: &Ask, c: &mut Canvas, win: &Window) -> Option<bool> {
    println!("module: intreb inainte de instalare: {} {} (drepturi: {})", ask.name, ask.version, if ask.rights.is_empty() { String::from("doar datele lui") } else { ask.rights.join(", ") });
    ask.draw(c, win, "Enter: Permite   Esc: Anuleaza");
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key('\n') => return Some(true),
            Event::Key('\u{1b}') => return Some(false),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                if inside(ALLOW_R, x, y) {
                    return Some(true);
                }
                if inside(CANCEL_R, x, y) {
                    return Some(false);
                }
            }
            _ => {}
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Install,
    Start,
    Stop,
    Remove,
}

const BUTTONS: [(&str, Action); 4] = [("Instaleaza", Action::Install), ("Porneste", Action::Start), ("Opreste", Action::Stop), ("Sterge", Action::Remove)];

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    None,
    Installed(usize),
    Package(usize),
}

static mut PIXELS: [u32; W * H] = [0; W * H];

/// Up to `ROWS` short texts.
struct Rows {
    text: [[u8; 80]; ROWS],
    len: [usize; ROWS],
    count: usize,
}

impl Rows {
    fn new() -> Rows {
        Rows { text: [[0; 80]; ROWS], len: [0; ROWS], count: 0 }
    }
    fn push(&mut self, s: &[u8]) {
        if self.count < ROWS {
            let n = s.len().min(80);
            self.text[self.count][..n].copy_from_slice(&s[..n]);
            self.len[self.count] = n;
            self.count += 1;
        }
    }
    /// Inserts in byte order, so the list does not depend on the order of the directory entries on the disk
    /// (which is whatever order the tool that wrote the disk listed the files in). Past `ROWS`, the last is dropped.
    fn insert_sorted(&mut self, s: &[u8]) {
        let s = &s[..s.len().min(80)];
        let at = (0..self.count).find(|&i| s < &self.text[i][..self.len[i]]).unwrap_or(self.count);
        if at >= ROWS {
            return;
        }
        let last = self.count.min(ROWS - 1);
        for i in (at..last).rev() {
            self.text[i + 1] = self.text[i];
            self.len[i + 1] = self.len[i];
        }
        self.text[at] = [0; 80];
        self.text[at][..s.len()].copy_from_slice(s);
        self.len[at] = s.len();
        self.count = (self.count + 1).min(ROWS);
    }
    fn get(&self, i: usize) -> &str {
        core::str::from_utf8(&self.text[i][..self.len[i]]).unwrap_or("?")
    }
    /// First word (the module name).
    fn name(&self, i: usize) -> &str {
        self.get(i).split(' ').next().unwrap_or("")
    }
}

struct App {
    installed: Rows,
    packages: Rows,
    selected: Selection,
    status: Line,
    /// A package to ask about before installing (the Instaleaza button).
    pending: Option<Ask>,
}

impl App {
    fn load(&mut self) {
        self.installed = Rows::new();
        let mut buf = [0u8; 1024];
        let n = modules::list(&mut buf);
        if n > 0 {
            for line in buf[..n as usize].split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
                self.installed.push(line);
            }
        }
        self.packages = Rows::new();
        let n = cyber_user::list(PACKAGES, &mut buf);
        if n > 0 {
            for line in buf[..n as usize].split(|&b| b == b'\n').filter(|l| l.ends_with(b".cum")) {
                self.packages.insert_sorted(line);
            }
        }
    }

    fn act(&mut self, action: Action) {
        let mut path = Line::new();
        let (r, what) = match (action, self.selected) {
            (Action::Install, Selection::Package(i)) => {
                path.push(PACKAGES).push("/").push(self.packages.get(i));
                match Ask::read(path.as_str()) {
                    Ok(a) => self.pending = Some(a),
                    Err(e) => self.say(e),
                }
                return;
            }
            (Action::Start, Selection::Installed(i)) => (modules::start(self.installed.name(i)), "pornit"),
            (Action::Stop, Selection::Installed(i)) => (modules::stop(self.installed.name(i)), "oprit"),
            (Action::Remove, Selection::Installed(i)) => (modules::remove(self.installed.name(i)), "sters"),
            (Action::Install, _) => return self.say("alege un pachet din lista de jos"),
            _ => return self.say("alege un modul instalat"),
        };
        let target = match self.selected {
            Selection::Installed(i) => self.installed.name(i),
            _ => path.as_str(),
        };
        let mut msg = Line::new();
        if r < 0 {
            msg.push("eroare: ").push(error_text(r));
        } else {
            msg.push(what).push(" ").push(target);
        }
        println!("module: {}", msg.as_str());
        self.status = msg;
        let keep = self.selected;
        self.load();
        self.selected = match keep {
            Selection::Installed(i) if i < self.installed.count => keep,
            Selection::Package(i) if i < self.packages.count => keep,
            _ => Selection::None,
        };
    }

    fn say(&mut self, s: &str) {
        self.status = Line::new();
        self.status.push(s);
    }

    fn click(&mut self, x: usize, y: usize) {
        if y < BAR_H {
            let mut bx = 4;
            for (label, action) in BUTTONS {
                let w = label.len() * 12 + 12;
                if (bx..bx + w).contains(&x) {
                    self.act(action);
                    return;
                }
                bx += w + 4;
            }
        } else if (INSTALLED_Y..INSTALLED_Y + ROWS * ROW_H).contains(&y) && (y - INSTALLED_Y) / ROW_H < self.installed.count {
            self.selected = Selection::Installed((y - INSTALLED_Y) / ROW_H);
        } else if (PACKAGES_Y..PACKAGES_Y + ROWS * ROW_H).contains(&y) && (y - PACKAGES_Y) / ROW_H < self.packages.count {
            self.selected = Selection::Package((y - PACKAGES_Y) / ROW_H);
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        let mut bx = 4;
        for (label, _) in BUTTONS {
            let w = label.len() * 12 + 12;
            c.fill(bx, 4, w, BAR_H - 6, BUTTON);
            c.text(bx + 6, 6, label, WHITE, 2);
            bx += w + 4;
        }
        c.text(8, 34, "Module instalate:", DIM, 1);
        for i in 0..self.installed.count {
            let y = INSTALLED_Y + i * ROW_H;
            if self.selected == Selection::Installed(i) {
                c.fill(0, y, W, ROW_H, SELECTED);
            }
            let line = self.installed.get(i);
            let running = line.split(' ').nth(2) == Some("running");
            c.fill(10, y + 6, 8, 8, if running { RUNNING } else { DIM });
            let mut shown = Line::new();
            let mut parts = line.splitn(4, ' ');
            let (name, version, _, desc) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next(), parts.next().unwrap_or(""));
            shown.push(name).push(" ").push(version).push(if running { "  (merge)  " } else { "  " }).push(desc);
            c.text(26, y + 6, shown.as_str(), TEXT, 1);
        }
        if self.installed.count == 0 {
            c.text(26, INSTALLED_Y + 6, "(niciunul)", DIM, 1);
        }
        c.text(8, PACKAGES_Y - 14, "Pachete in /disk/pachete:", DIM, 1);
        for i in 0..self.packages.count {
            let y = PACKAGES_Y + i * ROW_H;
            if self.selected == Selection::Package(i) {
                c.fill(0, y, W, ROW_H, SELECTED);
            }
            c.text(26, y + 6, self.packages.get(i), TEXT, 1);
        }
        c.text(8, H - 14, self.status.as_str(), DIM, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let win = match Window::open("Module", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("module: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App { installed: Rows::new(), packages: Rows::new(), selected: Selection::None, status: Line::new(), pending: None };
    // Opened on a package (from Files): ask first; Anuleaza (or closing) ends the program without installing.
    if let Some(path) = cyber_user::args().nth(1) {
        let ask = match Ask::read(path) {
            Ok(a) => a,
            Err(e) => {
                println!("module: {}: {}", path, e);
                return 1;
            }
        };
        match confirm(&ask, &mut c, &win) {
            Some(true) => app.status = ask.allow(),
            _ => {
                println!("module: anulat, {} nu e instalat", ask.name);
                return 1;
            }
        }
    }
    app.load();
    println!("module: {} pachete, {} instalate", app.packages.count, app.installed.count);
    app.draw(&mut c, &win);
    loop {
        match win.wait_event_for(1000) {
            Err(()) => break,
            Ok(Some(Event::Key('q' | '\u{1b}'))) => break,
            Ok(Some(Event::Click { x, y, buttons })) if buttons & 1 != 0 => app.click(x, y),
            Ok(None) => app.load(), // a module program may have ended
            _ => {}
        }
        if let Some(ask) = app.pending.take() {
            match confirm(&ask, &mut c, &win) {
                Some(true) => app.status = ask.allow(),
                Some(false) => {
                    println!("module: anulat, {} nu e instalat", ask.name);
                    app.say("anulat: nimic instalat");
                }
                None => break,
            }
            app.load();
        }
        app.draw(&mut c, &win);
    }
    0
}
