//! "Dispozitive" (device manager, P6-TUF-54, coada #52 of the TUF lab): the PCI functions, the USB devices and the
//! drivers, each with the driver that runs it and whether it started. Read only: nothing here changes a device.
//! The facts come from the kernel (`cyber_user::devices`, sysinfo kind 8); the names from the kernel's own tables.
//! Keys: Tab / Left / Right or 1 2 3 = PCI / USB / Drivere; Up / Down = row; s = save a report in `raport/`;
//! f = read again; q / Esc = quit. Inspired by the device managers of desktop systems (a list grouped by kind, the
//! driver of each); no code from them.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP};
use cyber_user::tema;
use cyber_user::{close, create, error_text, open, println, remove, write};

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

const W: usize = 900;
const H: usize = 560;
const BAR_H: usize = 30;
const HEAD_Y: usize = BAR_H + 8;
const LIST_Y: usize = HEAD_Y + 18;
const ROW_H: usize = 15;
const DETAIL_H: usize = 64;
const ROWS: usize = (H - LIST_Y - DETAIL_H - 8) / ROW_H;
const SAVE_TO: [(&str, &str); 2] = [("/usb/raport", "/usb/raport/dispozitive.txt"), ("/disk/raport", "/disk/raport/dispozitive.txt")];
const TABS: [&str; 3] = ["PCI", "USB", "Drivere"];
const BUTTONS: [(&str, char); 2] = [("Salveaza", 's'), ("Reia", 'f')];

/// Column starts (in characters of 6 px) and titles for each tab.
const PCI_COLS: [(usize, &str); 6] = [(0, "Adresa"), (9, "Id"), (20, "Nume"), (56, "Clasa"), (84, "Driver"), (97, "Stare")];
const USB_COLS: [(usize, &str); 7] = [(0, "Port"), (8, "Id"), (19, "Furnizor"), (40, "Ce este"), (64, "Viteza"), (81, "Driver"), (94, "Stare")];
const DRV_COLS: [(usize, &str); 4] = [(0, "Driver"), (14, "Ce face"), (56, "Dispozitive"), (90, "Stare")];

static mut PIXELS: [u32; W * H] = [0; W * H];

/// What a driver is for, in plain words.
fn driver_purpose(name: &str) -> &'static str {
    match name {
        "ahci" => "discuri SATA",
        "nvme" => "discuri NVMe (SSD)",
        "xhci" => "controlerul USB",
        "hda" => "placa de sunet (HD Audio)",
        "e1000" => "placa de retea Intel",
        "rtl8168" => "placa de retea Realtek",
        "usb-hid" => "tastaturi si mouse-uri USB",
        "usb-stocare" => "stick-uri si discuri USB",
        _ => "",
    }
}

struct Devices {
    pci: Vec<Vec<String>>,
    usb: Vec<Vec<String>>,
    /// (driver, what it does, devices, state).
    drivers: Vec<Vec<String>>,
    tab: usize,
    pick: [usize; 3],
    top: [usize; 3],
    status: String,
    light: bool,
}

impl Devices {
    fn load(&mut self) {
        let mut buf = alloc::vec![0u8; 64 * 1024];
        let n = cyber_user::devices(&mut buf);
        self.pci.clear();
        self.usb.clear();
        self.drivers.clear();
        if n < 0 {
            self.status = format!("nu pot citi lista: {}", error_text(n));
            return;
        }
        let text = String::from_utf8_lossy(&buf[..n as usize]).into_owned();
        let mut kernel = Vec::new();
        for l in text.lines() {
            let f: Vec<String> = l.split('\t').map(String::from).collect();
            match f.first().map(String::as_str) {
                Some("pci") if f.len() == 7 => self.pci.push(f[1..].to_vec()),
                Some("usb") if f.len() == 8 => self.usb.push(f[1..].to_vec()),
                Some("nucleu") if f.len() == 3 => kernel.push(f[1..].to_vec()),
                _ => {}
            }
        }
        // One row per driver of ours that has a device here (started or not), then the ones always in the kernel.
        let mut names: Vec<(String, Vec<String>, bool)> = Vec::new();
        let rows = self.pci.iter().map(|r| (&r[4], &r[5], &r[0])).chain(self.usb.iter().map(|r| (&r[5], &r[6], &r[0])));
        for (drv, state, at) in rows {
            if drv == "-" {
                continue;
            }
            let on = state != "nepornit";
            match names.iter_mut().find(|n| &n.0 == drv) {
                Some(n) => {
                    n.1.push(at.clone());
                    n.2 |= on;
                }
                None => names.push((drv.clone(), alloc::vec![at.clone()], on)),
            }
        }
        for (drv, at, on) in names {
            let state = if on { "pornit" } else { "exista, nepornit" };
            self.drivers.push(alloc::vec![drv.clone(), driver_purpose(&drv).to_string(), at.join(", "), state.to_string()]);
        }
        for k in kernel {
            self.drivers.push(alloc::vec![k[0].clone(), k[1].clone(), String::from("-"), String::from("mereu in nucleu")]);
        }
        let started = self.drivers.iter().filter(|d| d[3] != "exista, nepornit").count();
        self.status = format!("{} PCI, {} USB, {} drivere ({} pornite); doar citire", self.pci.len(), self.usb.len(), self.drivers.len(), started);
        println!("dispozitive: {}", self.status);
        for r in &self.pci {
            println!("dispozitive: pci {} {} {} [{}] {}", r[0], r[1], r[3], r[4], r[5]);
        }
        for r in &self.usb {
            println!("dispozitive: usb {} {} {} [{}] {}", r[0], r[1], r[3], r[5], r[6]);
        }
        for r in &self.drivers {
            println!("dispozitive: driver {}: {}", r[0], r[3]);
        }
        for t in 0..3 {
            let n = self.rows(t).len();
            self.pick[t] = self.pick[t].min(n.saturating_sub(1));
        }
    }

    fn rows(&self, tab: usize) -> &Vec<Vec<String>> {
        match tab {
            0 => &self.pci,
            1 => &self.usb,
            _ => &self.drivers,
        }
    }

    fn cols(tab: usize) -> &'static [(usize, &'static str)] {
        match tab {
            0 => &PCI_COLS,
            1 => &USB_COLS,
            _ => &DRV_COLS,
        }
    }

    /// The report: every tab as plain text, the same rows as on screen.
    fn report(&self) -> String {
        let mut s = String::from("Dispozitive (Cyber Universe OS)\n");
        for t in 0..3 {
            s.push_str(&format!("\n== {} ({}) ==\n", TABS[t], self.rows(t).len()));
            let titles: Vec<&str> = Self::cols(t).iter().map(|c| c.1).collect();
            s.push_str(&titles.join(" | "));
            s.push('\n');
            for r in self.rows(t) {
                s.push_str(&r.join(" | "));
                s.push('\n');
            }
        }
        s
    }

    fn save(&mut self) {
        let text = self.report();
        let mut last = cyber_user::E_NOT_FOUND;
        for (dir, path) in SAVE_TO {
            let _ = create(dir, true); // may exist; fails when nothing is mounted there
            let r = remove(path);
            let r = if r < 0 && r != cyber_user::E_NOT_FOUND { r } else { create(path, false) };
            let fd = if r < 0 { r } else { open(path) };
            if fd < 0 {
                last = fd;
                continue;
            }
            let n = write(fd as u64, text.as_bytes());
            close(fd);
            if n == text.len() as i64 {
                let _ = cyber_user::sync(path);
                println!("dispozitive: salvat {} ({} octeti)", path, n);
                self.status = format!("salvat in {}", path);
                return;
            }
            last = if n < 0 { n } else { -10 };
        }
        self.status = format!("nu pot salva: {}", error_text(last));
        println!("dispozitive: {}", self.status);
    }

    fn set_tab(&mut self, t: usize) {
        self.tab = t;
        println!("dispozitive: fila {} ({} randuri)", TABS[t], self.rows(t).len());
    }

    fn key(&mut self, k: char) -> bool {
        let n = self.rows(self.tab).len();
        let t = self.tab;
        match k {
            'q' | '\u{1b}' => return false,
            '\t' | KEY_RIGHT => self.set_tab((t + 1) % 3),
            KEY_LEFT => self.set_tab((t + 2) % 3),
            '1' | '2' | '3' => self.set_tab(k as usize - '1' as usize),
            KEY_DOWN if self.pick[t] + 1 < n => self.pick[t] += 1,
            KEY_UP if self.pick[t] > 0 => self.pick[t] -= 1,
            's' => self.save(),
            'f' => self.load(),
            _ => {}
        }
        let p = self.pick[t];
        if p < self.top[t] {
            self.top[t] = p;
        } else if p >= self.top[t] + ROWS {
            self.top[t] = p + 1 - ROWS;
        }
        true
    }

    fn click(&mut self, x: usize, y: usize) -> bool {
        if y < BAR_H {
            let mut bx = 4;
            for t in 0..3 {
                let w = self.tab_label(t).len() * 12 + 12;
                if (bx..bx + w).contains(&x) {
                    self.set_tab(t);
                    return true;
                }
                bx += w + 4;
            }
            let mut bx = W - 4;
            for (label, k) in BUTTONS.iter().rev() {
                let w = label.len() * 12 + 12;
                bx -= w;
                if (bx..bx + w).contains(&x) {
                    return self.key(*k);
                }
                bx -= 4;
            }
        } else if y >= LIST_Y && y < LIST_Y + ROWS * ROW_H {
            let i = self.top[self.tab] + (y - LIST_Y) / ROW_H;
            if i < self.rows(self.tab).len() {
                self.pick[self.tab] = i;
            }
        }
        true
    }

    fn tab_label(&self, t: usize) -> String {
        format!("{} ({})", TABS[t], self.rows(t).len())
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        let p = tema::palette(self.light);
        c.fill(0, 0, W, H, p.background);
        let mut bx = 4;
        for t in 0..3 {
            let label = self.tab_label(t);
            let w = label.len() * 12 + 12;
            let (bg, fg) = if t == self.tab { (p.accent, p.on_accent) } else { (p.surface, p.text) };
            c.fill(bx, 4, w, BAR_H - 6, bg);
            c.text(bx + 6, 7, &label, fg, 2);
            bx += w + 4;
        }
        let mut bx = W - 4;
        for (label, _) in BUTTONS.iter().rev() {
            let w = label.len() * 12 + 12;
            bx -= w;
            c.fill(bx, 4, w, BAR_H - 6, p.surface);
            c.text(bx + 6, 7, label, p.text, 2);
            bx -= 4;
        }
        let cols = Self::cols(self.tab);
        let cell = |c: &mut Canvas, row: &[String], y: usize, color: u32| {
            for (i, &(at, _)) in cols.iter().enumerate() {
                let end = cols.get(i + 1).map_or((W - 16) / 6, |n| n.0);
                let room = end.saturating_sub(at + 1).max(1);
                let s: String = row.get(i).map_or("", String::as_str).chars().take(room).collect();
                c.text(8 + at * 6, y, &s, color, 1);
            }
        };
        let titles: Vec<String> = cols.iter().map(|c| c.1.to_string()).collect();
        cell(c, &titles, HEAD_Y, p.dim);
        let rows = self.rows(self.tab);
        if rows.is_empty() {
            let none = if self.tab == 1 { "niciun dispozitiv USB (sau niciun controler USB pornit)" } else { "nimic" };
            c.text(8, LIST_Y + 2, none, p.dim, 1);
        }
        for (i, r) in rows.iter().enumerate().skip(self.top[self.tab]).take(ROWS) {
            let y = LIST_Y + (i - self.top[self.tab]) * ROW_H;
            let picked = i == self.pick[self.tab];
            if picked {
                c.fill(4, y - 2, W - 8, ROW_H, p.accent);
            }
            cell(c, r, y + 1, if picked { p.on_accent } else { p.text });
        }
        // The picked row in full, wrapped.
        let dy = H - DETAIL_H - 4;
        c.fill(4, dy, W - 8, DETAIL_H - 18, p.surface);
        if let Some(r) = rows.get(self.pick[self.tab]) {
            let line: Vec<String> = cols.iter().zip(r).map(|(c, v)| format!("{}: {}", c.1, v)).collect();
            let chars: Vec<char> = line.join("   ").chars().collect();
            for (k, part) in chars.chunks((W - 24) / 6).take(3).enumerate() {
                let s: String = part.iter().collect();
                c.text(10, dy + 4 + k * 13, &s, p.text, 1);
            }
        }
        c.text(6, H - 14, &self.status, p.dim, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let win = match Window::open("Dispozitive", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("dispozitive: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut d = Devices {
        pci: Vec::new(),
        usb: Vec::new(),
        drivers: Vec::new(),
        tab: 0,
        pick: [0; 3],
        top: [0; 3],
        status: String::new(),
        light: tema::current().0,
    };
    d.load();
    match cyber_user::args().nth(1) {
        Some("usb") => d.set_tab(1),
        Some("drivere") => d.set_tab(2),
        _ => {}
    }
    d.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => d.key(k),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => d.click(x, y),
            Event::Click { .. } | Event::Ctrl(_) | Event::Resize { .. } | Event::Wheel { .. } => true,
        };
        if !go_on {
            break;
        }
        d.draw(&mut c, &win);
    }
    println!("dispozitive: inchis");
    0
}
