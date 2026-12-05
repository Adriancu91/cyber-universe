//! Privacy (P6-TUF-30, coada #28 of the TUF lab = idei #15), display only: who may do what, and what traces the OS keeps.
//! Five pages:
//! - Programe: every running program with its permissions (P6-23 promises, visible paths, secrets asked for); one that
//!   set no limits "poate tot".
//! - Secrete: the secret files present (names only, never their content) and which program uses each now; the files
//!   only the kernel reads.
//! - Module: the installed modules. Until per-app permissions (plan P6-TUF-27) they have no limits of their own.
//! - Urme: temporary files, web pages, the bin, the terminal history, Kronos conversations, reports (count and size;
//!   `f` opens the place in Files).
//! - Refuzuri: the latest permission refusals from the kernel log.
//! Nothing is changed or deleted here. Keys: Tab or 1-5 = page, Up/Down = row, f = open in Files, r = read again, Esc.
//! For the agent: `confidentialitate text`. Inspiration (ideas only): the privacy pages of phone and desktop systems.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

const W: usize = 780;
const H: usize = 500;
const TAB_Y: usize = 40;
const LIST_Y: usize = 80;
const ROW_H: usize = 40;
const ROWS: usize = (H - LIST_Y - 24) / ROW_H;

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const TAB: u32 = 0x00_DD_E3_EA;
const TAB_ON: u32 = 0x00_20_70_C0;
const PICK: u32 = 0x00_C8_DC_F0;
const FREE: u32 = 0x00_C8_3C_3C;
const LIMITED: u32 = 0x00_2E_9E_4F;

const PAGES: [&str; 5] = ["Programe", "Secrete", "Module", "Urme", "Refuzuri"];

/// The traces the OS keeps: (what, path, note).
const TRACES: [(&str, &str, &str); 11] = [
    ("Fisiere temporare", "/tmp", "in memorie; dispar la oprire"),
    ("Pagini web citite", "/tmp/web", "ultima pagina, legaturile, formularele"),
    ("Cosul (stick)", "/usb/.cos", "ce ai sters de pe stick; se poate repune"),
    ("Cosul (disc)", "/disk/.cos", "ce ai sters de pe disc; se poate repune"),
    ("Istoricul terminalului (stick)", "/usb/config/istoric-terminal.txt", "ultimele 500 de comenzi"),
    ("Istoricul terminalului (disc)", "/disk/config/istoric-terminal.txt", "ultimele 500 de comenzi"),
    ("Conversatii Kronos (stick)", "/usb/kronos/conversatie.txt", "intrebarile si raspunsurile"),
    ("Conversatii Kronos (disc)", "/disk/kronos/conversatie.txt", "intrebarile si raspunsurile"),
    ("Rapoarte si jurnale (stick)", "/usb/raport", "rapoarte de test, caderi, jurnale"),
    ("Rapoarte si jurnale (disc)", "/disk/raport", "rapoarte de test, caderi, jurnale"),
    ("Setari si date (stick)", "/usb/config", "setari, alarme, istoric"),
];

static mut PIXELS: [u32; W * H] = [0; W * H];

/// One row of a page: a title, a detail line, a colour for the marker, and a place to open in Files.
struct Row {
    title: String,
    detail: String,
    mark: u32,
    open: Option<String>,
}

/// Promise groups (kernel `proc::rights::P_*`) in words.
const GROUPS: [(u64, &str); 7] = [
    (1 << 1, "citeste fisiere"),
    (1 << 2, "scrie fisiere"),
    (1 << 3, "internet"),
    (1 << 4, "porneste programe"),
    (1 << 5, "ferestre si sunet"),
    (1 << 6, "module"),
    (1 << 7, "sunet"),
];
const ALL: u64 = (1 << 8) - 1;

fn human(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{} KiB", bytes / 1024)
    } else {
        format!("{}.{} MiB", bytes >> 20, ((bytes & 0xF_FFFF) * 10) >> 20)
    }
}

fn rights_words(r: &str) -> String {
    let mut out = String::new();
    for (bit, word) in [('r', "citire"), ('w', "scriere"), ('c', "creare")] {
        if r.contains(bit) {
            if !out.is_empty() {
                out.push('+');
            }
            out.push_str(word);
        }
    }
    if out.is_empty() { String::from("nimic") } else { out }
}

/// (programs, secrets present, kernel-only files present) from the kernel.
fn facts() -> (Vec<(String, u64, String, String)>, Vec<String>, Vec<String>) {
    let mut buf = alloc::vec![0u8; 64 * 1024];
    let n = cyber_user::privacy(&mut buf);
    let text = if n > 0 { core::str::from_utf8(&buf[..n as usize]).unwrap_or("") } else { "" };
    let (mut progs, mut secrets, mut kernel) = (Vec::new(), Vec::new(), Vec::new());
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["prog", id, name, promises, paths, secret] => {
                progs.push((format!("{} ({})", name, id), promises.parse().unwrap_or(ALL), paths.to_string(), secret.to_string()))
            }
            ["secret", path] => secrets.push(path.to_string()),
            ["nucleu", path] => kernel.push(path.to_string()),
            _ => {}
        }
    }
    (progs, secrets, kernel)
}

fn programs_page() -> Vec<Row> {
    let (progs, _, _) = facts();
    progs
        .into_iter()
        .map(|(name, promises, paths, secrets)| {
            let free = promises & ALL == ALL && paths == "-";
            let mut detail = if promises & ALL == ALL {
                String::from("toate grupele de apeluri")
            } else {
                let words: Vec<&str> = GROUPS.iter().filter(|(b, _)| promises & b != 0).map(|(_, w)| *w).collect();
                if words.is_empty() { String::from("doar calcul, fara fisiere sau retea") } else { words.join(", ") }
            };
            if paths != "-" {
                let list: Vec<String> = paths
                    .trim_end_matches('!')
                    .split(',')
                    .filter(|p| !p.is_empty())
                    .map(|p| match p.rsplit_once(':') {
                        Some((path, r)) => format!("{} ({})", path, rights_words(r)),
                        None => p.to_string(),
                    })
                    .collect();
                detail += &format!("; vede doar: {}", if list.is_empty() { String::from("nimic") } else { list.join(", ") });
            }
            let s = secrets.trim_end_matches('!');
            if s != "-" && !s.is_empty() {
                detail += &format!("; secrete: {}", s.replace(',', ", "));
            }
            let title = if free { format!("{}: poate tot (nu si-a pus limite)", name) } else { format!("{}: limitat", name) };
            Row { title, detail, mark: if free { FREE } else { LIMITED }, open: None }
        })
        .collect()
}

fn secrets_page() -> Vec<Row> {
    let (progs, secrets, kernel) = facts();
    let mut rows: Vec<Row> = secrets
        .iter()
        .map(|path| {
            let users: Vec<&str> = progs
                .iter()
                .filter(|(_, _, _, s)| s.trim_end_matches('!').split(',').any(|x| x.eq_ignore_ascii_case(path)))
                .map(|(n, _, _, _)| n.as_str())
                .collect();
            let detail = if users.is_empty() {
                String::from("niciun program nu il foloseste acum; ascuns de toate programele care nu il cer")
            } else {
                format!("folosit acum de: {}", users.join(", "))
            };
            Row { title: path.clone(), detail, mark: if users.is_empty() { LIMITED } else { TAB_ON }, open: None }
        })
        .collect();
    rows.extend(kernel.iter().map(|path| Row {
        title: path.clone(),
        detail: String::from("il citeste doar nucleul; niciun program nu il poate cere"),
        mark: LIMITED,
        open: None,
    }));
    if rows.is_empty() {
        rows.push(Row { title: String::from("Niciun fisier secret pe stick sau pe disc"), detail: String::new(), mark: LIMITED, open: None });
    }
    rows
}

fn modules_page() -> Vec<Row> {
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = cyber_user::modules::list(&mut buf);
    let text = if n > 0 { core::str::from_utf8(&buf[..n as usize]).unwrap_or("") } else { "" };
    let mut rows: Vec<Row> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut f = l.splitn(4, ' ');
            let (name, version, state) = (f.next().unwrap_or("?"), f.next().unwrap_or("?"), f.next().unwrap_or("?"));
            let state = if state == "running" { "pornit" } else { "oprit" };
            Row {
                title: format!("{} {} ({}): fara limite proprii", name, version, state),
                detail: String::from("poate tot ce poate un program; permisiunile pe aplicatii vin cu planul P6-TUF-27"),
                mark: FREE,
                open: Some(format!("/disk/modules/{}", name)),
            }
        })
        .collect();
    if rows.is_empty() {
        rows.push(Row { title: String::from("Niciun modul instalat"), detail: String::new(), mark: LIMITED, open: None });
    }
    rows
}

/// (files, bytes) under `path` (a file counts as one), walking at most `budget` entries.
fn measure(path: &str, depth: usize, budget: &mut usize) -> Option<(u64, u64)> {
    let size = cyber_user::stat(path);
    let mut buf = alloc::vec![0u8; 8 * 1024];
    let n = cyber_user::list(path, &mut buf);
    if n < 0 {
        return (size >= 0).then_some((1, size.max(0) as u64));
    }
    let text = String::from(core::str::from_utf8(&buf[..n as usize]).unwrap_or(""));
    let (mut files, mut bytes) = (0, 0);
    for name in text.lines().filter(|l| !l.is_empty()) {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let child = format!("{}/{}", path.trim_end_matches('/'), name.trim_end_matches('/'));
        if name.ends_with('/') {
            if depth < 8
                && let Some((f, b)) = measure(&child, depth + 1, budget)
            {
                files += f;
                bytes += b;
            }
        } else {
            files += 1;
            bytes += cyber_user::stat(&child).max(0) as u64;
        }
    }
    Some((files, bytes))
}

fn traces_page() -> Vec<Row> {
    let mut rows = Vec::new();
    for (what, path, note) in TRACES {
        let mut budget = 5000;
        let Some((files, bytes)) = measure(path, 0, &mut budget) else {
            continue;
        };
        let dir = cyber_user::stat(path) == cyber_user::E_IS_DIR;
        let size = if dir { format!("{} fisiere, {}", files, human(bytes)) } else { human(bytes) };
        let open = if dir { path.to_string() } else { path.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default() };
        rows.push(Row {
            title: format!("{}: {}", what, size),
            detail: format!("{} - {}", path, note),
            mark: if bytes == 0 { LIMITED } else { TAB_ON },
            open: Some(open),
        });
    }
    if rows.is_empty() {
        rows.push(Row { title: String::from("Nicio urma gasita"), detail: String::new(), mark: LIMITED, open: None });
    }
    rows
}

fn refusals_page() -> Vec<Row> {
    let mut buf = alloc::vec![0u8; 64 * 1024];
    let n = cyber_user::kernel_log(&mut buf);
    let text = if n > 0 { core::str::from_utf8(&buf[..n as usize]).unwrap_or("") } else { "" };
    let mut rows: Vec<Row> = text
        .lines()
        .filter(|l| l.contains("drepturi:") && l.contains("refuzat"))
        .map(|l| {
            let at = l.find("drepturi:").unwrap_or(0);
            let time = l.split(']').next().unwrap_or("").trim_start_matches('[').trim();
            Row { title: l[at + 9..].trim().to_string(), detail: format!("la {} s de la pornire", time), mark: FREE, open: None }
        })
        .collect();
    rows.reverse(); // newest first
    rows.truncate(50);
    if rows.is_empty() {
        rows.push(Row { title: String::from("Niciun refuz de la pornire"), detail: String::new(), mark: LIMITED, open: None });
    }
    rows
}

fn page(i: usize) -> Vec<Row> {
    match i {
        0 => programs_page(),
        1 => secrets_page(),
        2 => modules_page(),
        3 => traces_page(),
        _ => refusals_page(),
    }
}

struct App {
    tab: usize,
    rows: Vec<Row>,
    pick: usize,
    status: String,
}

impl App {
    fn show(&mut self, tab: usize) {
        self.tab = tab % PAGES.len();
        self.rows = page(self.tab);
        self.pick = 0;
        self.status = String::new();
    }

    fn open(&mut self) {
        let Some(target) = self.rows.get(self.pick).and_then(|r| r.open.clone()) else {
            self.status = String::from("randul ales nu are un loc de deschis");
            return;
        };
        let r = cyber_user::spawn_with("/bin/files", &target);
        self.status = if r < 0 { format!("Fisiere: {}", error_text(r)) } else { format!("deschis in Fisiere: {}", target) };
        println!("confidentialitate: {}", self.status);
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.text(12, 8, "Confidentialitate", TEXT, 2);
        let note = "doar afisare: nimic nu se schimba";
        c.text(W - 12 - note.len() * 6, 14, note, DIM, 1);
        let mut x = 12;
        for (i, p) in PAGES.iter().enumerate() {
            let w = p.len() * 12 + 34;
            c.fill(x, TAB_Y, w, 28, if i == self.tab { TAB_ON } else { TAB });
            c.text(x + 8, TAB_Y + 6, &format!("{} {}", i + 1, p), if i == self.tab { 0x00_FF_FF_FF } else { TEXT }, 2);
            x += w + 6;
        }
        let first = self.pick.saturating_sub(ROWS - 1);
        for (i, r) in self.rows.iter().enumerate().skip(first).take(ROWS) {
            let y = LIST_Y + (i - first) * ROW_H;
            if i == self.pick {
                c.fill(4, y - 4, W - 8, ROW_H - 2, PICK);
            }
            c.fill(12, y + 4, 10, 10, r.mark);
            let mut t = r.title.clone();
            t.truncate((W - 50) / 12);
            c.text(30, y, &t, TEXT, 2);
            let mut d = r.detail.clone();
            d.truncate((W - 40) / 6);
            c.text(30, y + 20, &d, DIM, 1);
        }
        let help = "Tab/1-5: pagina   Sus/Jos: rand   f: deschide in Fisiere   r: citeste din nou   Esc";
        c.text(12, H - 16, if self.status.is_empty() { help } else { &self.status }, DIM, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let args: Vec<String> = cyber_user::args().skip(1).map(|s| s.to_string()).collect();
    match args.first().map(|s| s.as_str()) {
        Some("text") => {
            for (i, name) in PAGES.iter().enumerate() {
                println!("confidentialitate: == {}", name);
                for r in page(i) {
                    println!("confidentialitate:   {}", r.title);
                    if !r.detail.is_empty() {
                        println!("confidentialitate:     {}", r.detail);
                    }
                }
            }
            return 0;
        }
        Some(_) => {
            println!("folosire: confidentialitate | confidentialitate text   (doar afisare)");
            return 2;
        }
        None => {}
    }
    let win = match Window::open("Confidentialitate", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("confidentialitate: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App { tab: 0, rows: Vec::new(), pick: 0, status: String::new() };
    app.show(0);
    app.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key('\u{1b}') => break,
            Event::Key('\t') | Event::Key(KEY_RIGHT) => app.show(app.tab + 1),
            Event::Key(KEY_LEFT) => app.show(app.tab + PAGES.len() - 1),
            Event::Key(k @ '1'..='5') => app.show(k as usize - '1' as usize),
            Event::Key(KEY_UP) => app.pick = app.pick.saturating_sub(1),
            Event::Key(KEY_DOWN) => app.pick = (app.pick + 1).min(app.rows.len().saturating_sub(1)),
            Event::Key('f') | Event::Key('\n') => app.open(),
            Event::Key('r') => {
                let t = app.tab;
                app.show(t);
            }
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                if (TAB_Y..TAB_Y + 28).contains(&y) {
                    let mut left = 12;
                    for (i, p) in PAGES.iter().enumerate() {
                        let w = p.len() * 12 + 34;
                        if (left..left + w).contains(&x) {
                            app.show(i);
                        }
                        left += w + 6;
                    }
                } else if y >= LIST_Y {
                    let row = app.pick.saturating_sub(ROWS - 1) + (y - LIST_Y) / ROW_H;
                    if row < app.rows.len() {
                        app.pick = row;
                    }
                }
            }
            _ => {}
        }
        app.draw(&mut c, &win);
    }
    0
}
