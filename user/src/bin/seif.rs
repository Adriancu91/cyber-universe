//! Seif (P6-TUF-28, coada #26): the vault for passwords and keys, from the terminal.
//!   seif stare                      no vault / closed / open (and the names inside when open)
//!   seif creeaza [--test]           a new vault, asking for the password twice (--test: 1 MiB, only for the QEMU test)
//!   seif deschide                   asks for the password and opens it (the key stays in the kernel)
//!   seif inchide                    wipes the key and the values from memory
//!   seif importa                    moves the plain secret files (github.token, claude.key, ...) into the vault: each
//!                                   is put in, read back through the vault, then overwritten with zeros and deleted
//!   seif lista                      the names inside (never the values)
//!   seif schimba-parola             a new password (new salt, the same secrets)
//!   seif inchide-dupa <minute>     the vault closes by itself after that many minutes without use (0 = never);
//!                                   saved in the settings (`seif_inchide_dupa`) and applied at every opening
//!   seif fereastra                  the password window (started by the desktop at boot): only when a closed vault
//!                                   exists; the typed letters show as `*` (Tab or the eye button shows them), Enter
//!                                   opens, Esc = later. A wrong password clears the field and asks again.
//! `--parola-din <fisier>` reads the password from a file instead of the keyboard (tests only: a test password, never
//! a real one). The values never pass through this program except while importing a file it already reads.
//! A forgotten password means a lost vault: tokens and keys can be made again on GitHub or at Anthropic.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::{error_text, println, rights, seif, settings};

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

/// The secret files the OS knows (kernel `proc::rights::SECRET_*`).
const SECRETS: [&str; 4] = ["github.token", "claude.key", "claude.cheie", "remote.cheie"];
const DIRS: [&str; 3] = ["/usb", "/disk", "/etc"];

fn read_all(path: &str) -> Option<Vec<u8>> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    cyber_user::close(fd);
    buf.fill(0);
    Some(out)
}

fn password(args: &[&str], prompt: &str) -> Option<Vec<u8>> {
    if let Some(i) = args.iter().position(|a| *a == "--parola-din") {
        let mut p = read_all(args.get(i + 1)?)?;
        while p.last().is_some_and(|c| *c == b'\n' || *c == b'\r') {
            p.pop();
        }
        return Some(p);
    }
    println!("{}", prompt);
    let mut buf = [0u8; 256];
    let n = cyber_user::read_line(&mut buf);
    if n <= 0 {
        return None;
    }
    let p = buf[..n as usize].to_vec();
    buf.fill(0);
    Some(p)
}

fn import() -> i64 {
    let mut moved = 0;
    for dir in DIRS {
        for name in SECRETS {
            let path = alloc::format!("{}/{}", dir, name);
            if rights::ask_secret(&path) != 0 || cyber_user::stat(&path) < 0 {
                continue;
            }
            let Some(mut value) = read_all(&path) else { continue };
            let r = seif::put(&path, &value);
            if r < 0 {
                println!("seif: {}: nu a intrat in seif ({}); fisierul ramane", path, error_text(r));
                value.fill(0);
                continue;
            }
            // Overwrite the plain file with zeros, delete it, then read the secret back through the vault.
            let fd = cyber_user::open(&path);
            if fd >= 0 {
                let zeros = alloc::vec![0u8; value.len()];
                cyber_user::write(fd as u64, &zeros);
                cyber_user::close(fd);
            }
            let removed = cyber_user::remove(&path);
            let back = read_all(&path);
            let same = back.as_deref() == Some(&value[..]);
            value.fill(0);
            if removed < 0 || !same {
                println!("seif: {}: ATENTIE: verificarea a esuat (sters {}, citit inapoi {})", path, removed >= 0, same);
                return 1;
            }
            println!("seif: {} mutat in seif (fisierul text sters, citirea din seif verificata)", path);
            moved += 1;
        }
    }
    println!("seif: {} secrete mutate", moved);
    0
}

fn list() -> i64 {
    let mut buf = [0u8; 4096];
    let n = seif::list(&mut buf);
    if n < 0 {
        println!("seif: {}", error_text(n));
        return 1;
    }
    let text = String::from_utf8_lossy(&buf[..n as usize]).into_owned();
    if text.is_empty() {
        println!("seif: gol");
    }
    for l in text.lines() {
        println!("seif:   {}", l);
    }
    0
}

/// The setting `seif_inchide_dupa` (minutes without use before the vault closes by itself; 0 or missing = never).
fn idle_setting() -> u64 {
    let mut buf = [0u8; 1024];
    settings::value(settings::read(&mut buf), "seif_inchide_dupa").and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// Hands the setting to the kernel (before every opening, so a restarted OS keeps it).
fn apply_idle() {
    seif::close_after(idle_setting());
}

fn close_after(arg: Option<&str>) -> i64 {
    let Some(m) = arg.and_then(|a| a.parse::<u64>().ok()).filter(|m| *m <= 7 * 24 * 60) else {
        println!("folosire: seif inchide-dupa <minute> (0 = niciodata; acum {})", idle_setting());
        return 2;
    };
    let mut old = [0u8; 1024];
    let text = settings::read(&mut old);
    let base = if text.is_empty() { "# Setarile Cyber Universe\n" } else { text };
    let mut out = [0u8; 1100];
    let value = alloc::format!("{}", m);
    let Some(n) = settings::with(base, "seif_inchide_dupa", &value, &mut out) else {
        println!("seif: setarile sunt prea mari");
        return 1;
    };
    match settings::save(&out[..n]) {
        Ok(path) => {
            seif::close_after(m);
            if m == 0 {
                println!("seif: ramane deschis pana la `seif inchide` sau oprire (salvat in {})", path);
            } else {
                println!("seif: se inchide singur dupa {} minute fara folosire (salvat in {})", m, path);
            }
            0
        }
        Err(e) => {
            println!("seif: nu pot salva setarea: {}", error_text(e));
            1
        }
    }
}

const W: usize = 560;
const H: usize = 236;
const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const FIELD: u32 = 0x00_FF_FF_FF;
const EDGE: u32 = 0x00_20_70_C0;
const BAD: u32 = 0x00_C0_30_30;
const BTN: u32 = 0x00_20_70_C0;
const OFF: u32 = 0x00_DD_E3_EA;
const WHITE: u32 = 0x00_FF_FF_FF;
/// The field and the buttons (x, y, w, h).
const FIELD_R: (usize, usize, usize, usize) = (16, 84, W - 32 - 96, 40);
const SHOW_R: (usize, usize, usize, usize) = (W - 16 - 88, 84, 88, 40);
const OPEN_R: (usize, usize, usize, usize) = (W - 16 - 150, H - 56, 150, 40);
const LATER_R: (usize, usize, usize, usize) = (W - 16 - 150 - 12 - 150, H - 56, 150, 40);
const MAX_PW: usize = 128;

static mut PIXELS: [u32; W * H] = [0; W * H];

fn inside(r: (usize, usize, usize, usize), x: usize, y: usize) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

struct Form {
    pw: [u8; MAX_PW],
    len: usize,
    show: bool,
    status: String,
    bad: bool,
}

impl Form {
    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 14, "Seiful este inchis", TEXT, 2);
        c.text(16, 44, "Scrie parola seifului ca programele sa-si primeasca tokenurile si cheile.", DIM, 1);
        c.text(16, 60, "Parola nu iese din calculator; cheia sta doar in memoria nucleului.", DIM, 1);
        let (x, y, w, h) = FIELD_R;
        c.fill(x, y, w, h, EDGE);
        c.fill(x + 2, y + 2, w - 4, h - 4, FIELD);
        let mut shown = String::new();
        let fits = (w - 24) / 16;
        let from = self.len.saturating_sub(fits);
        for &b in &self.pw[from..self.len] {
            shown.push(if self.show { b as char } else { '*' });
        }
        shown.push('_');
        c.text(x + 10, y + 12, &shown, TEXT, 2);
        let (x, y, w, h) = SHOW_R;
        c.fill(x, y, w, h, if self.show { BTN } else { OFF });
        c.text(x + 10, y + 14, if self.show { "Ascunde" } else { "Arata" }, if self.show { WHITE } else { TEXT }, 1);
        c.text(16, 136, &self.status, if self.bad { BAD } else { DIM }, 1);
        c.text(16, 152, "Enter: deschide   Tab: arata/ascunde   Esc: mai tarziu", DIM, 1);
        let (x, y, w, h) = LATER_R;
        c.fill(x, y, w, h, OFF);
        c.text(x + 20, y + 12, "Mai tarziu", TEXT, 2);
        let (x, y, w, h) = OPEN_R;
        c.fill(x, y, w, h, BTN);
        c.text(x + 28, y + 12, "Deschide", WHITE, 2);
        win.present_all(c);
    }

    fn clear(&mut self) {
        self.pw.fill(0);
        self.len = 0;
    }
}

/// The password window. 0 = opened, 1 = closed by the user (or no window), 0 without a window when there is nothing
/// to open (no vault, or already open).
fn window() -> i64 {
    if seif::status() != 1 {
        println!("seif: fereastra nu e necesara (seiful nu exista sau e deja deschis)");
        return 0;
    }
    let win = match Window::open("Seif", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("seif: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut f = Form { pw: [0; MAX_PW], len: 0, show: false, status: String::from("Seiful e inchis."), bad: false };
    println!("seif: fereastra de parola deschisa");
    f.draw(&mut c, &win);
    let mut code = 1;
    while let Some(e) = win.wait_event() {
        let submit = match e {
            Event::Key('\u{1b}') => break,
            Event::Key('\n') => true,
            Event::Key('\t') => {
                f.show = !f.show;
                false
            }
            Event::Key('\u{8}') => {
                if f.len > 0 {
                    f.len -= 1;
                    f.pw[f.len] = 0;
                }
                false
            }
            Event::Key(k) if (' '..='~').contains(&k) => {
                if f.len < MAX_PW {
                    f.pw[f.len] = k as u8;
                    f.len += 1;
                }
                false
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                if inside(SHOW_R, x, y) {
                    f.show = !f.show;
                } else if inside(LATER_R, x, y) {
                    break;
                }
                inside(OPEN_R, x, y)
            }
            _ => false,
        };
        if submit && f.len > 0 {
            f.status = String::from("Se deschide... (cateva secunde)");
            f.bad = false;
            f.draw(&mut c, &win);
            apply_idle();
            let r = seif::open(&f.pw[..f.len]);
            f.clear();
            if r >= 0 {
                println!("seif: deschis din fereastra ({} secrete)", r);
                code = 0;
                break;
            }
            println!("seif: fereastra: {}", error_text(r));
            f.status = alloc::format!("{}. Mai incearca.", error_text(r));
            f.bad = true;
        }
        f.draw(&mut c, &win);
    }
    f.clear();
    win.close();
    code
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    let check = |r: i64, ok: &str| -> i64 {
        if r < 0 {
            println!("seif: {}", error_text(r));
            1
        } else {
            println!("seif: {}", ok);
            0
        }
    };
    match args.first().copied() {
        None | Some("stare") => {
            let s = seif::status();
            println!("seif: {}", ["nu exista niciun seif", "inchis", "deschis"].get(s.max(0) as usize).unwrap_or(&"?"));
            if s == 2 { list() } else { 0 }
        }
        Some("creeaza") => {
            println!("seif: ATENTIE: o parola uitata inseamna seif pierdut (tokenurile se pot face din nou)");
            let Some(mut p) = password(&args, "Parola noua:") else { return 1 };
            if args.iter().all(|a| *a != "--parola-din") {
                let Some(mut again) = password(&args, "Inca o data:") else { return 1 };
                let same = again == p;
                again.fill(0);
                if !same {
                    p.fill(0);
                    println!("seif: parolele nu sunt la fel");
                    return 1;
                }
            }
            if p.len() < 8 {
                p.fill(0);
                println!("seif: parola are nevoie de cel putin 8 caractere");
                return 1;
            }
            let m = if args.contains(&"--test") { 1024 } else { 0 };
            apply_idle();
            let r = seif::create(&p, m);
            p.fill(0);
            check(r, "creat si deschis")
        }
        Some("deschide") => {
            let Some(mut p) = password(&args, "Parola seifului:") else { return 1 };
            apply_idle();
            let r = seif::open(&p);
            p.fill(0);
            check(r, &alloc::format!("deschis ({} secrete)", r.max(0)))
        }
        Some("inchide") => check(seif::close(), "inchis (cheia stearsa din memorie)"),
        Some("importa") => import(),
        Some("fereastra") => window(),
        Some("inchide-dupa") => close_after(args.get(1).copied()),
        Some("lista") => list(),
        Some("schimba-parola") => {
            let Some(mut p) = password(&args, "Parola noua:") else { return 1 };
            let r = seif::change_password(&p);
            p.fill(0);
            check(r, "parola schimbata")
        }
        _ => {
            println!("folosire: seif [stare] | creeaza | deschide | inchide | importa | lista | schimba-parola | inchide-dupa <minute> | fereastra");
            2
        }
    }
}
