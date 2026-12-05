//! Disks (P6-TUF-29, coada #27 of the TUF lab = idei #9): the disks the OS saw, read only. For each disk (NVMe, SATA,
//! USB stick): model and size, its partitions as a strip and one row each (table, kind, format, size, where it is
//! mounted, `cyber.rw`), how full each mounted one is, and the health the disk reports itself (NVMe health log or SATA
//! SMART): a verdict (bun / atentie / rau) and the values behind it. Nothing is ever written to a disk.
//! Window: Up/Down or a click chooses the disk, `r` asks the disk about its health again, Esc closes.
//! For the agent: `discuri lista` (the list as text) and `discuri sanatate <n>` (the health of disk n).
//! Inspiration (ideas only): the disk tools of desktop systems (a partition strip per disk, a health summary).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::{disk_health, disks_list, error_text, fs_space, println};

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

const W: usize = 780;
const H: usize = 500;
const LEFT_W: usize = 210;
const X0: usize = LEFT_W + 14;
const RIGHT_W: usize = W - X0 - 12;
const DISK_ROW_H: usize = 44;
const STRIP_Y: usize = 56;
const STRIP_H: usize = 28;
const PARTS_Y: usize = 96;
const PART_ROW_H: usize = 30;

const BG: u32 = 0x00_F4_F6_F8;
const SIDE: u32 = 0x00_E6_EA_EF;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const TRACK: u32 = 0x00_DD_E3_EA;
const PICK: u32 = 0x00_C8_DC_F0;
const USED: u32 = 0x00_20_70_C0;
const GOOD: u32 = 0x00_2E_9E_4F;
const WARN: u32 = 0x00_E0_8A_2E;
const BAD: u32 = 0x00_C8_3C_3C;
const UNKNOWN: u32 = 0x00_90_98_A0;
const PALETTE: [u32; 6] = [0x00_2A_7F_D4, 0x00_E0_8A_2E, 0x00_3C_A5_5C, 0x00_8E_5C_C8, 0x00_2A_A8_A8, 0x00_B8_A0_30];

static mut PIXELS: [u32; W * H] = [0; W * H];

struct Part {
    number: usize,
    table: String,
    kind: String,
    start: u64,
    sectors: u64,
    content: String,
    writable: String,
    mounted: String,
    /// (total, free) bytes of the mounted volume.
    space: Option<(u64, u64)>,
}

struct Disk {
    index: usize,
    name: String,
    model: String,
    sectors: u64,
    parts: Vec<Part>,
    /// The verdict ("bun", "atentie", "rau", "necunoscut"), why, and the rows; None until asked.
    health: Option<(String, String, Vec<(String, String)>)>,
}

/// "12.3 GiB", "512 KiB", ...
fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{} B", bytes)
    } else if v < 10.0 {
        format!("{}.{} {}", v as u64, ((v * 10.0) as u64) % 10, UNITS[u])
    } else {
        format!("{} {}", v as u64, UNITS[u])
    }
}

fn kind_name(name: &str) -> &'static str {
    match name {
        "nvme" => "SSD NVMe",
        "sata" => "disc SATA",
        "usb" => "stick USB",
        _ => "disc",
    }
}

/// Reads the disk list from the OS (and how full every mounted partition is).
fn load() -> Vec<Disk> {
    let mut buf = alloc::vec![0u8; 32 * 1024];
    let n = disks_list(&mut buf);
    let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
    let mut disks: Vec<Disk> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["disc", index, name, model, sectors] => disks.push(Disk {
                index: index.parse().unwrap_or(0),
                name: name.to_string(),
                model: model.to_string(),
                sectors: sectors.parse().unwrap_or(0),
                parts: Vec::new(),
                health: None,
            }),
            ["parte", index, number, table, kind, start, sectors, content, writable, mounted] => {
                let index: usize = index.parse().unwrap_or(usize::MAX);
                let mounted = if *mounted == "-" { String::new() } else { mounted.to_string() };
                let space = if mounted.is_empty() { None } else { fs_space(&mounted).ok() };
                if let Some(d) = disks.iter_mut().find(|d| d.index == index) {
                    d.parts.push(Part {
                        number: number.parse().unwrap_or(0),
                        table: table.to_string(),
                        kind: kind.to_string(),
                        start: start.parse().unwrap_or(0),
                        sectors: sectors.parse().unwrap_or(0),
                        content: content.to_string(),
                        writable: writable.to_string(),
                        mounted,
                        space,
                    });
                }
            }
            _ => {}
        }
    }
    disks
}

/// Asks disk `index` about its health (read-only commands).
fn health(index: usize) -> (String, String, Vec<(String, String)>) {
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = match disk_health(index, &mut buf) {
        Ok(n) => n,
        Err(e) => return (String::from("necunoscut"), format!("nu pot intreba discul ({})", error_text(e)), Vec::new()),
    };
    let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
    let (mut verdict, mut why, mut rows) = (String::from("necunoscut"), String::new(), Vec::new());
    for line in text.lines() {
        let mut f = line.splitn(3, '\t');
        match (f.next(), f.next(), f.next()) {
            (Some("verdict"), Some(v), w) => {
                verdict = v.to_string();
                why = w.unwrap_or("").to_string();
            }
            (Some(k), Some(v), _) => rows.push((k.to_string(), v.to_string())),
            _ => {}
        }
    }
    (verdict, why, rows)
}

fn verdict_text(v: &str) -> (&'static str, u32) {
    match v {
        "bun" => ("Sanatate: buna", GOOD),
        "atentie" => ("Sanatate: atentie", WARN),
        "rau" => ("Sanatate: rea - copiaza datele de pe el", BAD),
        _ => ("Sanatate: necunoscuta", UNKNOWN),
    }
}

fn part_line(p: &Part) -> String {
    if p.number == 0 {
        return format!("tot discul (fara tabela de partitii): {}, {}", p.content, human(p.sectors * 512));
    }
    format!("partitia {} ({}, {}): {}, {}", p.number, p.table, p.kind, p.content, human(p.sectors * 512))
}

fn part_where(p: &Part) -> String {
    let rw = match p.writable.as_str() {
        "da" => ", are cyber.rw (OS-ul poate scrie)",
        "nu" => ", fara cyber.rw (doar citire)",
        _ => "",
    };
    if p.mounted.is_empty() {
        format!("nemontata{}", rw)
    } else {
        format!("montata la {}{}", p.mounted, rw)
    }
}

/// Prints the list (for `discuri lista` and the agent).
fn print_list(disks: &[Disk]) {
    if disks.is_empty() {
        println!("discuri: niciun disc vazut de OS");
    }
    for d in disks {
        println!("discuri: discul {}: {} {} ({})", d.index, kind_name(&d.name), d.model, human(d.sectors * 512));
        if d.parts.is_empty() {
            println!("discuri:   nicio partitie inteleasa");
        }
        for p in &d.parts {
            println!("discuri:   {}; {}", part_line(p), part_where(p));
            if let Some((total, free)) = p.space {
                println!("discuri:     ocupat {} din {}, liber {}", human(total.saturating_sub(free)), human(total), human(free));
            }
        }
    }
}

struct App {
    disks: Vec<Disk>,
    pick: usize,
}

impl App {
    fn ask_health(&mut self) {
        if let Some(d) = self.disks.get_mut(self.pick) {
            d.health = Some(health(d.index));
        }
    }

    fn choose(&mut self, i: usize) {
        if i < self.disks.len() {
            self.pick = i;
            if self.disks[i].health.is_none() {
                self.ask_health();
            }
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.fill(0, 0, LEFT_W, H, SIDE);
        c.text(12, 10, "Discuri", TEXT, 2);
        for (i, d) in self.disks.iter().enumerate() {
            let y = 40 + i * DISK_ROW_H;
            if i == self.pick {
                c.fill(4, y - 4, LEFT_W - 8, DISK_ROW_H - 4, PICK);
            }
            let dot = d.health.as_ref().map(|h| verdict_text(&h.0).1).unwrap_or(UNKNOWN);
            c.fill(12, y + 4, 10, 10, dot);
            c.text(28, y, kind_name(&d.name), TEXT, 2);
            let mut model = d.model.clone();
            model.truncate(28);
            c.text(28, y + 20, &format!("{}  {}", human(d.sectors * 512), model), DIM, 1);
        }
        c.text(12, H - 30, "Doar citire: nimic nu", DIM, 1);
        c.text(12, H - 18, "se scrie pe discuri.", DIM, 1);
        let Some(d) = self.disks.get(self.pick) else {
            c.text(X0, 12, "Niciun disc vazut de OS", TEXT, 2);
            win.present_all(c);
            return;
        };
        c.text(X0, 10, &format!("{} {}", kind_name(&d.name), d.model), TEXT, 2);
        c.text(X0, 32, &format!("{} ({} sectoare de 512 octeti)", human(d.sectors * 512), d.sectors), DIM, 1);
        // The strip: the whole disk, one coloured part per partition where it lies.
        c.fill(X0, STRIP_Y, RIGHT_W, STRIP_H, TRACK);
        let total = d.sectors.max(1);
        for (i, p) in d.parts.iter().enumerate() {
            let x = (X0 + ((p.start as u128 * RIGHT_W as u128) / total as u128) as usize).min(X0 + RIGHT_W - 2);
            let w = (((p.sectors as u128 * RIGHT_W as u128) / total as u128) as usize).max(2).min(X0 + RIGHT_W - x);
            c.fill(x, STRIP_Y, w, STRIP_H, PALETTE[i % PALETTE.len()]);
            if w > 1 {
                c.fill(x + w - 1, STRIP_Y, 1, STRIP_H, BG);
            }
        }
        // The partitions.
        let mut y = PARTS_Y;
        if d.parts.is_empty() {
            c.text(X0, y, "nicio tabela de partitii inteleasa", DIM, 2);
            y += PART_ROW_H;
        }
        for (i, p) in d.parts.iter().enumerate().take(5) {
            c.fill(X0, y + 3, 12, 12, PALETTE[i % PALETTE.len()]);
            c.text(X0 + 20, y, &part_line(p), TEXT, 1);
            c.text(X0 + 20, y + 12, &part_where(p), DIM, 1);
            if let Some((total, free)) = p.space.filter(|s| s.0 > 0) {
                let used = total.saturating_sub(free);
                let bx = X0 + RIGHT_W - 170;
                c.fill(bx, y + 14, 170, 8, TRACK);
                c.fill(bx, y + 14, ((used as u128 * 170) / total as u128) as usize, 8, USED);
                c.text(bx, y + 2, &format!("liber {} din {}", human(free), human(total)), DIM, 1);
            }
            y += PART_ROW_H;
        }
        // The health.
        y += 8;
        c.fill(X0, y, RIGHT_W, 1, TRACK);
        y += 10;
        match &d.health {
            None => {
                c.text(X0, y, "Sanatate: intreb discul...", DIM, 2);
            }
            Some((verdict, why, rows)) => {
                let (label, colour) = verdict_text(verdict);
                c.fill(X0, y + 2, 14, 14, colour);
                c.text(X0 + 22, y, label, colour, 2);
                y += 22;
                if !why.is_empty() {
                    let mut w = why.clone();
                    w.truncate(RIGHT_W / 6);
                    c.text(X0, y, &w, TEXT, 1);
                    y += 14;
                }
                y += 4;
                for (k, v) in rows.iter() {
                    if y + 12 > H - 22 {
                        break;
                    }
                    let mut v = v.clone();
                    v.truncate((RIGHT_W - 230) / 6);
                    c.text(X0, y, k, DIM, 1);
                    c.text(X0 + 230, y, &v, TEXT, 1);
                    y += 13;
                }
            }
        }
        c.text(X0, H - 16, "Sus/Jos: alt disc   r: intreaba din nou discul   Esc: inchide", DIM, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let args: Vec<String> = cyber_user::args().skip(1).map(|s| s.to_string()).collect();
    let args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    match args.as_slice() {
        ["lista"] => {
            print_list(&load());
            return 0;
        }
        ["sanatate", n] => {
            let Ok(n) = n.parse::<usize>() else {
                println!("discuri: numarul discului e gresit: {}", n);
                return 2;
            };
            let disks = load();
            let Some(d) = disks.iter().find(|d| d.index == n) else {
                println!("discuri: nu exista discul {}", n);
                return 1;
            };
            let (verdict, why, rows) = health(n);
            println!("discuri: discul {} ({} {}): sanatate {}{}{}", n, kind_name(&d.name), d.model, verdict, if why.is_empty() { "" } else { ": " }, why);
            for (k, v) in rows {
                println!("discuri:   {}: {}", k, v);
            }
            return if verdict == "rau" { 3 } else { 0 };
        }
        [] => {}
        _ => {
            println!("folosire: discuri | discuri lista | discuri sanatate <n>   (doar citire)");
            return 2;
        }
    }
    let win = match Window::open("Discuri", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("discuri: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App { disks: load(), pick: 0 };
    app.choose(0);
    println!("discuri: {} discuri in fereastra", app.disks.len());
    app.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key('\u{1b}') => break,
            Event::Key(KEY_UP) => app.choose(app.pick.saturating_sub(1)),
            Event::Key(KEY_DOWN) => app.choose(app.pick + 1),
            Event::Key('r') => app.ask_health(),
            Event::Click { x, y, buttons } if buttons & 1 != 0 && x < LEFT_W && y >= 36 => app.choose((y - 36) / DISK_ROW_H),
            _ => {}
        }
        app.draw(&mut c, &win);
    }
    0
}
