//! Log viewer (P6-TUF-05): the system log (the kernel's, the same lines as the shell's `log`) and the reports
//! on the disks (`/usb/raport`, `/disk/raport`: the test reports, the board's live GPU journals that survive a
//! panic or a hang), with filters.
//! Buttons / keys: "Sistem" (1) = the system log; "Rapoarte" (2) = the list of report files (click or Enter opens
//! one, Backspace goes back); "Nivel" (l) = all lines / warnings and errors / errors only; "Modul" (m) = one
//! module of the system log at a time (net, gpu, usb...); "Cauta" (/) = type a word, Enter keeps it, Esc clears it;
//! "Reia" (f) = read again. j / k or the arrows = one line, J / K = one page, Home / End, left / right = sideways,
//! q = quit. Times in the system log are shown as the clock time (with the time zone from the settings).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_END, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{close, error_text, open, println, read};

cyber_user::entry!(main);
cyber_user::heap!(2 * 1024 * 1024);

const W: usize = 800;
const H: usize = 460;
const BAR_H: usize = 28;
const LIST_Y: usize = 48;
const ROW_H: usize = 12;
const ROWS: usize = (H - LIST_Y - 18) / ROW_H;
/// Characters that fit on one row at scale 1.
const COLS: usize = (W - 12) / 6;
/// The largest report file read (the GPU journals can be long; the newest part is kept).
const MAX_FILE: usize = 512 * 1024;
const REPORT_DIRS: [&str; 2] = ["/usb/raport", "/disk/raport"];

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BUTTON: u32 = 0x00_20_70_C0;
const ON: u32 = 0x00_C0_80_10;
const WHITE: u32 = 0x00_FF_FF_FF;
const SELECTED: u32 = 0x00_C8_DC_F0;
const WARN: u32 = 0x00_A0_60_00;
const ERR: u32 = 0x00_C0_20_20;
const INPUT: u32 = 0x00_FF_F4_C0;

const BUTTONS: [(&str, char); 6] = [("Sistem", '1'), ("Rapoarte", '2'), ("Nivel", 'l'), ("Modul", 'm'), ("Cauta", '/'), ("Reia", 'f')];
const LEVELS: [&str; 3] = ["toate", "avertismente si erori", "doar erori"];

static mut PIXELS: [u32; W * H] = [0; W * H];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Info,
    Warn,
    Err,
}

/// Level and module of a system log line (`[  12.345] WARN  net: ...` -> (Warn, "net")). Other lines (the
/// report files) get a level from words in them and no module.
fn fields(line: &str) -> (Level, Option<&str>) {
    if let Some((_, rest)) = line.split_once("] ") {
        if let Some((level, rest)) = rest.trim_start().split_once(' ') {
            let level = match level {
                "ERR" => Some(Level::Err),
                "WARN" => Some(Level::Warn),
                "INFO" | "DEBUG" => Some(Level::Info),
                _ => None,
            };
            if let Some(level) = level {
                let module = rest.trim_start().split_once(':').map(|(m, _)| m).filter(|m| !m.is_empty() && !m.contains(' '));
                return (level, module);
            }
        }
    }
    let upper = line.to_ascii_uppercase();
    let level = if ["ERR", "EROARE", "PICAT", "ESUAT", "PANIC"].iter().any(|w| upper.contains(w)) {
        Level::Err
    } else if ["WARN", "AVERTISMENT"].iter().any(|w| upper.contains(w)) {
        Level::Warn
    } else {
        Level::Info
    };
    (level, None)
}

/// Seconds since boot written at the start of a system log line (`[  12.345]`).
fn uptime_of(line: &str) -> Option<u64> {
    let inner = line.strip_prefix('[')?.split_once(']')?.0.trim();
    let (s, ms) = inner.split_once('.')?;
    Some(s.parse::<u64>().ok()? * 1000 + ms.parse::<u64>().ok()?)
}

enum View {
    System,
    Reports,
    File(String),
}

struct Viewer {
    view: View,
    /// The lines of the system log or of the open file.
    lines: Vec<String>,
    /// Indexes into `lines` that pass the filters.
    shown: Vec<usize>,
    /// Report files: (path, size).
    reports: Vec<(String, u64)>,
    selected: usize,
    top: usize,
    left: usize,
    level: usize,
    modules: Vec<String>,
    /// Index into `modules` + 1 (0 = every module).
    module: usize,
    search: String,
    typing: bool,
    status: String,
    /// (clock seconds of the day, ms since boot) when the log was read, to turn boot times into clock times.
    clock: Option<(u64, u64)>,
}

impl Viewer {
    fn source(&self) -> String {
        match &self.view {
            View::System => "sistem".to_string(),
            View::Reports => "rapoarte".to_string(),
            View::File(p) => p.clone(),
        }
    }

    fn load_system(&mut self) {
        self.view = View::System;
        let mut buf = alloc::vec![0u8; 96 * 1024];
        let n = cyber_user::kernel_log(&mut buf);
        if n < 0 {
            self.lines.clear();
            self.status = format!("nu pot citi jurnalul: {}", error_text(n));
        } else {
            let text = String::from_utf8_lossy(&buf[..n as usize]);
            self.lines = text.lines().map(String::from).collect();
            self.status.clear();
        }
        let mut modules: Vec<String> = self.lines.iter().filter_map(|l| fields(l).1).map(String::from).collect();
        modules.sort();
        modules.dedup();
        let keep = self.module.checked_sub(1).and_then(|i| self.modules.get(i)).cloned();
        self.modules = modules;
        self.module = keep.and_then(|m| self.modules.iter().position(|x| *x == m)).map_or(0, |i| i + 1);
        self.clock = clock_now();
        self.filter(true);
    }

    fn load_reports(&mut self) {
        self.view = View::Reports;
        self.reports.clear();
        for dir in REPORT_DIRS {
            let mut buf = alloc::vec![0u8; 16 * 1024];
            let n = cyber_user::list(dir, &mut buf);
            if n < 0 {
                continue;
            }
            for name in buf[..n as usize].split(|&b| b == b'\n').filter_map(|l| core::str::from_utf8(l).ok()) {
                if name.is_empty() || name.ends_with('/') {
                    continue;
                }
                let path = format!("{}/{}", dir, name);
                let size = cyber_user::stat(&path).max(0) as u64;
                self.reports.push((path, size));
            }
        }
        // Newest first: the names end in a number or a date that grows.
        self.reports.sort_by(|a, b| b.0.cmp(&a.0));
        self.selected = 0;
        self.top = 0;
        println!("jurnale: rapoarte: {} fisiere", self.reports.len());
        self.status = if self.reports.is_empty() {
            "niciun raport in /usb/raport sau /disk/raport".to_string()
        } else {
            "Enter sau clic = deschide; Backspace = inapoi".to_string()
        };
    }

    fn open_report(&mut self, i: usize) {
        let Some((path, size)) = self.reports.get(i).cloned() else { return };
        let fd = open(&path);
        if fd < 0 {
            self.status = format!("nu pot deschide {}: {}", path, error_text(fd));
            return;
        }
        let mut data = Vec::new();
        let mut chunk = alloc::vec![0u8; 16 * 1024];
        loop {
            let n = read(fd, &mut chunk);
            if n <= 0 {
                break;
            }
            data.extend_from_slice(&chunk[..n as usize]);
            if data.len() > MAX_FILE {
                // Keep the newest part (the end of a journal is what matters after a hang).
                let cut = data.len() - MAX_FILE / 2;
                data.drain(..cut);
            }
        }
        close(fd);
        let text = String::from_utf8_lossy(&data);
        self.lines = text.lines().map(String::from).collect();
        self.view = View::File(path.clone());
        println!("jurnale: deschis {} ({} randuri, {} octeti)", path, self.lines.len(), size);
        self.status = "Backspace = inapoi la rapoarte".to_string();
        self.filter(true);
    }

    /// Recomputes `shown`; `to_end` scrolls to the newest lines.
    fn filter(&mut self, to_end: bool) {
        let module = self.module.checked_sub(1).and_then(|i| self.modules.get(i)).cloned();
        let min = [Level::Info, Level::Warn, Level::Err][self.level];
        let word = self.search.to_ascii_lowercase();
        let is_system = matches!(self.view, View::System);
        self.shown = (0..self.lines.len())
            .filter(|&i| {
                let l = &self.lines[i];
                let (level, m) = fields(l);
                level >= min
                    && (!is_system || module.as_deref().is_none_or(|want| m == Some(want)))
                    && (word.is_empty() || l.to_ascii_lowercase().contains(&word))
            })
            .collect();
        if to_end {
            self.top = self.shown.len().saturating_sub(ROWS);
        } else {
            self.top = self.top.min(self.shown.len().saturating_sub(ROWS));
        }
        println!(
            "jurnale: {} {} din {} randuri (nivel {}, modul {}, cauta \"{}\")",
            self.source(),
            self.shown.len(),
            self.lines.len(),
            LEVELS[self.level],
            if is_system { module.as_deref().unwrap_or("toate") } else { "-" },
            self.search
        );
    }

    fn scroll(&mut self, by: isize) {
        let max = self.shown.len().saturating_sub(ROWS) as isize;
        self.top = (self.top as isize + by).clamp(0, max) as usize;
    }

    fn key(&mut self, k: char) -> bool {
        if self.typing {
            match k {
                '\n' => self.typing = false,
                '\u{1b}' => {
                    self.typing = false;
                    self.search.clear();
                    self.refilter();
                }
                '\u{8}' => {
                    self.search.pop();
                    self.refilter();
                }
                c if (c as u32) >= 0x20 && (c as u32) < 0xF000 && self.search.len() < 40 => {
                    self.search.push(c);
                    self.refilter();
                }
                _ => {}
            }
            return true;
        }
        let in_list = matches!(self.view, View::Reports);
        match k {
            'q' | '\u{1b}' => return false,
            '1' => self.load_system(),
            '2' => self.load_reports(),
            'f' => match &self.view {
                View::System => self.load_system(),
                View::Reports => self.load_reports(),
                View::File(_) => {
                    let i = self.selected;
                    self.open_report(i);
                }
            },
            'l' => {
                self.level = (self.level + 1) % LEVELS.len();
                self.refilter();
            }
            'm' => {
                if matches!(self.view, View::System) && !self.modules.is_empty() {
                    self.module = (self.module + 1) % (self.modules.len() + 1);
                    self.refilter();
                } else {
                    self.status = "modulele sunt doar in jurnalul sistemului (1)".to_string();
                }
            }
            '/' => {
                self.typing = true;
                self.status = "scrie cuvantul cautat; Enter = gata, Esc = sterge cautarea".to_string();
            }
            '\n' if in_list => {
                let i = self.selected;
                self.open_report(i);
            }
            '\u{8}' => {
                if matches!(self.view, View::File(_)) {
                    let keep = self.selected;
                    self.load_reports();
                    self.selected = keep.min(self.reports.len().saturating_sub(1));
                }
            }
            'j' | KEY_DOWN if in_list => self.selected = (self.selected + 1).min(self.reports.len().saturating_sub(1)),
            'k' | KEY_UP if in_list => self.selected = self.selected.saturating_sub(1),
            'j' | KEY_DOWN => self.scroll(1),
            'k' | KEY_UP => self.scroll(-1),
            'J' => self.scroll(ROWS as isize),
            'K' => self.scroll(-(ROWS as isize)),
            KEY_HOME => self.top = 0,
            KEY_END => self.scroll(isize::MAX / 2),
            KEY_RIGHT => self.left += 20,
            KEY_LEFT => self.left = self.left.saturating_sub(20),
            _ => {}
        }
        if in_list && matches!(self.view, View::Reports) {
            if self.selected < self.top {
                self.top = self.selected;
            } else if self.selected >= self.top + ROWS {
                self.top = self.selected + 1 - ROWS;
            }
        }
        true
    }

    /// After a filter change: keep the place, unless the list now ends above it.
    fn refilter(&mut self) {
        if !matches!(self.view, View::Reports) {
            let at_end = self.top + ROWS >= self.shown.len();
            self.filter(at_end);
        }
    }

    fn click(&mut self, x: usize, y: usize) -> bool {
        if y < BAR_H {
            let mut bx = 4;
            for (label, k) in BUTTONS {
                let w = label.len() * 12 + 12;
                if (bx..bx + w).contains(&x) {
                    return self.key(k);
                }
                bx += w + 4;
            }
        } else if y >= LIST_Y && matches!(self.view, View::Reports) {
            let i = self.top + (y - LIST_Y) / ROW_H;
            if i < self.reports.len() && (y - LIST_Y) / ROW_H < ROWS {
                self.selected = i;
                self.open_report(i);
            }
        }
        true
    }

    /// A system log line as shown: the boot time becomes the clock time when the clock is known.
    fn display<'a>(&self, line: &'a str) -> (String, &'a str) {
        if let (View::System, Some((clock, up)), Some(t)) = (&self.view, self.clock, uptime_of(line)) {
            if let Some((_, rest)) = line.split_once("] ") {
                let s = (clock + 86_400 * 2 - (up.saturating_sub(t) / 1000) % 86_400) % 86_400;
                return (format!("{:02}:{:02}:{:02} ", s / 3600, s / 60 % 60, s % 60), rest);
            }
        }
        (String::new(), line)
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        let mut bx = 4;
        for (label, k) in BUTTONS {
            let w = label.len() * 12 + 12;
            let active = match k {
                '1' => matches!(self.view, View::System),
                '2' => !matches!(self.view, View::System),
                'l' => self.level > 0,
                'm' => self.module > 0,
                '/' => self.typing || !self.search.is_empty(),
                _ => false,
            };
            c.fill(bx, 4, w, BAR_H - 6, if active { ON } else { BUTTON });
            c.text(bx + 6, 6, label, WHITE, 2);
            bx += w + 4;
        }
        let module = self.module.checked_sub(1).and_then(|i| self.modules.get(i)).map_or("toate", |m| m.as_str());
        let head = match &self.view {
            View::Reports => format!("Rapoarte ({} fisiere)", self.reports.len()),
            v => format!(
                "{} - {} din {} randuri - nivel: {} - modul: {} - cauta: ",
                if let View::File(p) = v { p.as_str() } else { "Jurnalul sistemului" },
                self.shown.len(),
                self.lines.len(),
                LEVELS[self.level],
                if matches!(v, View::System) { module } else { "-" },
            ),
        };
        let end = 6 + c.text(6, 34, &head, DIM, 1);
        if !matches!(self.view, View::Reports) {
            if self.typing {
                c.fill(end, 32, 6 * 41, 11, INPUT);
            }
            let e = end + c.text(end + 1, 34, &self.search, TEXT, 1);
            if self.typing {
                c.fill(e + 2, 33, 2, 9, TEXT);
            }
        }
        match self.view {
            View::Reports => {
                for (row, i) in (self.top..self.reports.len()).take(ROWS).enumerate() {
                    let y = LIST_Y + row * ROW_H;
                    if i == self.selected {
                        c.fill(0, y, W, ROW_H, SELECTED);
                    }
                    let (p, size) = &self.reports[i];
                    c.text(8, y + 2, p, TEXT, 1);
                    let s = format!("{} octeti", size);
                    c.text(W - 8 - s.len() * 6, y + 2, &s, DIM, 1);
                }
            }
            _ => {
                for (row, &i) in self.shown[self.top..].iter().take(ROWS).enumerate() {
                    let y = LIST_Y + row * ROW_H;
                    let line = &self.lines[i];
                    let color = match fields(line).0 {
                        Level::Err => ERR,
                        Level::Warn => WARN,
                        Level::Info => TEXT,
                    };
                    let (time, rest) = self.display(line);
                    let full: String = time.chars().chain(rest.chars()).skip(self.left).take(COLS).collect();
                    c.text(6, y + 2, &full, color, 1);
                }
            }
        }
        c.text(6, H - 14, &self.status, DIM, 1);
        win.present_all(c);
    }
}

/// (seconds of the day on the clock, with the time zone; ms since boot), if the computer has a clock.
fn clock_now() -> Option<(u64, u64)> {
    let t = cyber_user::time()?;
    let up = cyber_user::mem_info()?.uptime_ms;
    let mut buf = [0u8; 512];
    let zone = cyber_user::settings::display_zone(cyber_user::settings::read(&mut buf)) as i64;
    let s = (t.hour as i64 + zone) * 3600 + t.minute as i64 * 60 + t.second as i64;
    Some((s.rem_euclid(86_400) as u64, up))
}

fn main() -> i64 {
    let win = match Window::open("Jurnale", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("jurnale: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut v = Viewer {
        view: View::System,
        lines: Vec::new(),
        shown: Vec::new(),
        reports: Vec::new(),
        selected: 0,
        top: 0,
        left: 0,
        level: 0,
        modules: Vec::new(),
        module: 0,
        search: String::new(),
        typing: false,
        status: String::new(),
        clock: None,
    };
    match cyber_user::args().nth(1) {
        Some("rapoarte") => v.load_reports(),
        _ => v.load_system(),
    }
    v.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => v.key(k),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => v.click(x, y),
            Event::Click { .. } | Event::Ctrl(_) | Event::Resize { .. } | Event::Wheel { .. } => true,
        };
        if !go_on {
            break;
        }
        v.draw(&mut c, &win);
    }
    0
}
