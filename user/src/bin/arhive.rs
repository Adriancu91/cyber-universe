//! Archives (P6-TUF-16, coada #14 of the TUF lab = O2): open and make .zip, .tar and .tar.gz files (`arhiva.rs`).
//! From the terminal (or the agent):
//!   arhive lista <arhiva>                   what is inside
//!   arhive scoate <arhiva> [dosar]          unpacks into a new folder (by default next to it, named after it)
//!   arhive fa <arhiva.zip|.tar|.tar.gz|.tgz> <cale>...   packs files and folders (never over an existing file)
//! `arhive <arhiva>` alone opens a window with the list and an "Scoate tot" button.
//! Unpacking never writes outside the new folder (names with "..", absolute paths and drive letters are skipped) and
//! never over an existing folder (a free name is chosen: x, x-2, x-3...).
//! Inspiration (ideas only): the archive managers of desktop systems (open = list, extract all, make from a selection).
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../arhiva.rs"]
mod arhiva;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::{close, create, error_text, open, println, read, write};

cyber_user::entry!(main);
cyber_user::heap_mare!(8 * 1024 * 1024);

/// The largest archive or file read (bytes).
const MAX_FILE: usize = 256 * 1024 * 1024;

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(format!("{}: {}", path, error_text(size)));
    }
    if size as usize > MAX_FILE {
        return Err(format!("{}: prea mare ({} octeti)", path, size));
    }
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut data = alloc::vec![0u8; size as usize];
    let mut at = 0;
    while at < data.len() {
        let n = read(fd, &mut data[at..]);
        if n <= 0 {
            break;
        }
        at += n as usize;
    }
    close(fd);
    if at != data.len() {
        return Err(format!("{}: citit doar {} din {} octeti", path, at, data.len()));
    }
    Ok(data)
}

/// Writes a new file (refused if it exists).
fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    if cyber_user::stat(path) != cyber_user::E_NOT_FOUND {
        return Err(format!("{}: exista deja", path));
    }
    let r = create(path, false);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut at = 0;
    while at < data.len() {
        let n = write(fd as u64, &data[at..(at + 1024 * 1024).min(data.len())]);
        if n <= 0 {
            close(fd);
            return Err(format!("{}: scrierea s-a oprit la {} octeti ({})", path, at, error_text(n)));
        }
        at += n as usize;
    }
    close(fd);
    let _ = cyber_user::sync(path);
    Ok(())
}

fn is_dir(path: &str) -> bool {
    cyber_user::stat(path) == cyber_user::E_IS_DIR
}

/// The folder an archive is unpacked into by default: its path without the extension, made unique.
fn default_target(archive: &str) -> String {
    let lower = archive.to_ascii_lowercase();
    let cut = [".tar.gz", ".tgz", ".zip", ".tar"].iter().find(|e| lower.ends_with(*e)).map_or(0, |e| e.len());
    let base = if cut > 0 && archive.len() > cut { &archive[..archive.len() - cut] } else { archive };
    let base = if cut == 0 { format!("{}-continut", base) } else { base.to_string() };
    free_name(&base)
}

fn free_name(base: &str) -> String {
    if cyber_user::stat(base) == cyber_user::E_NOT_FOUND {
        return base.to_string();
    }
    (2..1000).map(|i| format!("{}-{}", base, i)).find(|p| cyber_user::stat(p) == cyber_user::E_NOT_FOUND).unwrap_or_else(|| format!("{}-nou", base))
}

/// Creates `dir` and its missing parents.
fn make_dirs(dir: &str) -> Result<(), String> {
    let mut at = String::new();
    for part in dir.split('/').filter(|p| !p.is_empty()) {
        at.push('/');
        at.push_str(part);
        if !is_dir(&at) {
            let r = create(&at, true);
            if r < 0 && !is_dir(&at) {
                return Err(format!("{}: {}", at, error_text(r)));
            }
        }
    }
    Ok(())
}

fn human(b: u64) -> String {
    if b < 1024 {
        format!("{} octeti", b)
    } else if b < 1024 * 1024 {
        format!("{}.{} KiB", b / 1024, b % 1024 * 10 / 1024)
    } else {
        format!("{}.{} MiB", b / (1024 * 1024), b % (1024 * 1024) * 10 / (1024 * 1024))
    }
}

fn list(archive: &str) -> Result<Vec<arhiva::Listed>, String> {
    let data = read_file(archive)?;
    let (items, skipped) = arhiva::read(&data, false)?;
    let items: Vec<arhiva::Listed> = items.into_iter().map(|(l, _)| l).collect();
    let files = items.iter().filter(|l| !l.dir).count();
    let total: u64 = items.iter().map(|l| l.size).sum();
    println!("arhive: {}: {} intrari ({} fisiere, {} dosare), {} despachetat", archive, items.len(), files, items.len() - files, human(total));
    if skipped > 0 {
        println!("arhive: {} legaturi sau dispozitive sarite", skipped);
    }
    Ok(items)
}

/// Unpacks `archive` into the new folder `target`; returns a one-line summary.
fn unpack(archive: &str, target: &str) -> Result<String, String> {
    if cyber_user::stat(target) != cyber_user::E_NOT_FOUND {
        return Err(format!("{}: exista deja (scot doar intr-un dosar nou)", target));
    }
    let data = read_file(archive)?;
    let (items, skipped) = arhiva::read(&data, true)?;
    drop(data);
    make_dirs(target)?;
    let (mut files, mut dirs, mut bytes, mut unsafe_names) = (0usize, 0usize, 0u64, 0usize);
    for (l, content) in &items {
        if l.name.trim_matches(|c| c == '.' || c == '/').is_empty() {
            continue; // "./" of a TAR made from the current folder
        }
        let Some(name) = arhiva::safe_name(&l.name) else {
            println!("arhive: sarit {}: cale nesigura (iese din dosar)", l.name);
            unsafe_names += 1;
            continue;
        };
        let path = format!("{}/{}", target, name);
        if l.dir {
            make_dirs(&path)?;
            dirs += 1;
        } else {
            if let Some((parent, _)) = path.rsplit_once('/') {
                make_dirs(parent)?;
            }
            write_new(&path, content.as_deref().unwrap_or(&[]))?;
            files += 1;
            bytes += l.size;
        }
    }
    let mut line = format!("scos {} fisiere, {} dosare in {} ({})", files, dirs, target, human(bytes));
    if unsafe_names + skipped > 0 {
        line.push_str(&format!("; sarite: {} nesigure, {} legaturi", unsafe_names, skipped));
    }
    Ok(line)
}

/// Adds `path` (a file, or a folder with everything under it) as `name` to `items`.
fn collect(path: &str, name: &str, items: &mut Vec<arhiva::Item>) -> Result<(), String> {
    if is_dir(path) {
        items.push(arhiva::Item { name: name.to_string(), data: None });
        let mut buf = alloc::vec![0u8; 64 * 1024];
        let n = cyber_user::list(path, &mut buf);
        if n < 0 {
            return Err(format!("{}: {}", path, error_text(n)));
        }
        let mut names: Vec<String> = String::from_utf8_lossy(&buf[..n as usize]).lines().filter(|l| !l.is_empty()).map(|l| l.trim_end_matches('/').to_string()).collect();
        names.sort();
        for child in names {
            collect(&format!("{}/{}", path, child), &format!("{}/{}", name, child), items)?;
        }
    } else {
        items.push(arhiva::Item { name: name.to_string(), data: Some(read_file(path)?) });
    }
    Ok(())
}

fn pack(archive: &str, paths: &[&str]) -> Result<String, String> {
    let lower = archive.to_ascii_lowercase();
    let mut items = Vec::new();
    for p in paths {
        let p = p.trim_end_matches('/');
        let name = p.rsplit('/').next().unwrap_or(p);
        collect(p, name, &mut items)?;
    }
    let raw: u64 = items.iter().map(|i| i.data.as_ref().map_or(0, |d| d.len() as u64)).sum();
    let out = if lower.ends_with(".zip") {
        arhiva::zip_make(&items)?
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        arhiva::gzip(&arhiva::tar_make(&items))
    } else if lower.ends_with(".tar") {
        arhiva::tar_make(&items)
    } else {
        return Err(String::from("numele arhivei trebuie sa se termine cu .zip, .tar, .tar.gz sau .tgz"));
    };
    write_new(archive, &out)?;
    let files = items.iter().filter(|i| i.data.is_some()).count();
    Ok(format!("facut {}: {} fisiere, {} dosare, {} -> {}", archive, files, items.len() - files, human(raw), human(out.len() as u64)))
}

// ---- the window ----

const W: usize = 640;
const H: usize = 440;
const LIST_Y: usize = 64;
const ROW_H: usize = 18;
const ROWS: usize = (H - LIST_Y - 24) / ROW_H;
const UNPACK: (usize, usize, usize, usize) = (12, 30, 156, 26);

static mut PIXELS: [u32; W * H] = [0; W * H];

fn window(archive: &str) -> i64 {
    let win = match Window::open("Arhive", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("arhive: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let (items, mut status) = match list(archive) {
        Ok(items) => {
            let s = format!("{} intrari; Enter / butonul = scoate tot in {}", items.len(), default_target(archive));
            (items, s)
        }
        Err(e) => (Vec::new(), e),
    };
    let mut first = 0usize;
    loop {
        c.fill(0, 0, W, H, 0x00_F4_F6_F8);
        c.text(12, 8, archive, 0x00_10_18_20, 2);
        c.fill(UNPACK.0, UNPACK.1, UNPACK.2, UNPACK.3, 0x00_20_70_C0);
        c.text(UNPACK.0 + 6, UNPACK.1 + 5, "Scoate tot", 0x00_FF_FF_FF, 2);
        for (row, l) in items.iter().skip(first).take(ROWS).enumerate() {
            let y = LIST_Y + row * ROW_H;
            let name = if l.dir { format!("{}/", l.name) } else { l.name.clone() };
            c.text(12, y, &name, if l.dir { 0x00_20_50_90 } else { 0x00_10_18_20 }, 1);
            if !l.dir {
                let size = human(l.size);
                c.text(W - 12 - size.len() * 6, y, &size, 0x00_60_70_80, 1);
            }
        }
        c.text(12, H - 16, &status, 0x00_60_70_80, 1);
        win.present_all(&c);
        let Some(e) = win.wait_event() else { break };
        let go = match e {
            Event::Key('\u{1b}' | 'q') => false,
            Event::Key('\n') => true,
            Event::Key(KEY_DOWN) => {
                first = (first + 1).min(items.len().saturating_sub(ROWS));
                continue;
            }
            Event::Key(KEY_UP) => {
                first = first.saturating_sub(1);
                continue;
            }
            Event::Click { x, y, buttons }
                if buttons & 1 != 0 && (UNPACK.0..UNPACK.0 + UNPACK.2).contains(&x) && (UNPACK.1..UNPACK.1 + UNPACK.3).contains(&y) =>
            {
                true
            }
            _ => continue,
        };
        if !go {
            break;
        }
        if items.is_empty() {
            continue;
        }
        status = match unpack(archive, &default_target(archive)) {
            Ok(s) => s,
            Err(e) => format!("eroare: {}", e),
        };
        println!("arhive: {}", status);
    }
    0
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    let result = match args.as_slice() {
        ["lista", archive] => list(archive).map(|items| {
            for l in &items {
                if l.dir {
                    println!("  {}/", l.name);
                } else {
                    println!("  {}  {}", l.name, human(l.size));
                }
            }
            String::new()
        }),
        ["scoate", archive] => unpack(archive, &default_target(archive)),
        ["scoate", archive, target] => unpack(archive, target),
        ["fa", archive, paths @ ..] if !paths.is_empty() => pack(archive, paths),
        [archive] if !archive.starts_with('-') && *archive != "lista" && *archive != "scoate" && *archive != "fa" => return window(archive),
        _ => Err(String::from("folosire: arhive lista <arhiva> | arhive scoate <arhiva> [dosar] | arhive fa <arhiva.zip|.tar|.tar.gz> <cale>... | arhive <arhiva>")),
    };
    match result {
        Ok(line) => {
            if !line.is_empty() {
                println!("arhive: {}", line);
            }
            0
        }
        Err(e) => {
            println!("arhive: {}", e);
            1
        }
    }
}
