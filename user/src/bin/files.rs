//! File manager: browse folders, open (folders, programs; other files in the editor), copy, paste and
//! delete files and whole folders, make a folder, rename. Made for the stick (P6-61, C-84 item 7): the
//! "Stick" button goes to /usb, every change on the stick is written out at once (so it can be pulled
//! out), sizes are shown next to the files.
//! Mouse: click selects; the buttons at the top act on the selection. Keys: Enter = open,
//! Backspace = up one folder, j / k = next / previous, c = copy, v = paste, s = delete (moves it to the
//! recycle bin of that disk, P6-TUF-04), n = new folder, r = rename (type the name, Enter; Esc gives up),
//! u = the stick, b = the recycle bin, q = quit. P6-TUF-10: l (or a click on the path) = type an address, Enter goes
//! there (a file: its folder, with it selected); z = sort by name / size / type; the right side previews the selected
//! file (the first lines of a text, or what kind of file it is); Enter opens by type: programs start, text goes to the
//! editor, other files are not opened in the editor (it would show them garbled). In the bin: i = put back where it was, s = delete for good
//! (press s a second time), g = empty the bin (press g a second time). Where there is no bin (a disk that
//! cannot rename), s deletes for good after a second s.
//! The first argument is the folder to start in (default: /usb if there is a stick, otherwise `/`).
//! Writing goes through the kernel's rules: only disks marked `cyber.rw` (never the computer's own disks).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::{close, create, error_text, open, println, read, rename, spawn, stat, sync, write};

#[path = "../cos.rs"]
mod cos;

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

const W: usize = 1080;
/// The list on the left (the buttons and the rows keep their places); the preview on the right.
const LIST_W: usize = 800;
const PREVIEW_X: usize = LIST_W + 12;
const H: usize = 360;
const BAR_H: usize = 28;
const LIST_Y: usize = 48;
const ROW_H: usize = 20;
const ROWS: usize = (H - LIST_Y - 18) / ROW_H;
/// Folders deeper than this are not copied or deleted (a loop guard; the stick's folders are shallow).
const MAX_DEPTH: usize = 8;
const STICK: &str = "/usb";

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BUTTON: u32 = 0x00_20_70_C0;
const WHITE: u32 = 0x00_FF_FF_FF;
const SELECTED: u32 = 0x00_C8_DC_F0;
const FOLDER: u32 = 0x00_C0_80_10;
const INPUT: u32 = 0x00_FF_F4_C0;

/// Toolbar: (label, key it stands for).
const BUTTONS: [(&str, char); 10] = [
    ("Sus", '\u{8}'),
    ("Deschide", '\n'),
    ("Copiaza", 'c'),
    ("Lipeste", 'v'),
    ("Sterge", 's'),
    ("Nou", 'n'),
    ("Nume", 'r'),
    ("Stick", 'u'),
    ("Cos", 'b'),
    ("Repune", 'i'),
];

static mut PIXELS: [u32; W * H] = [0; W * H];

struct Entry {
    name: String,
    dir: bool,
    /// Bytes (files only).
    size: u64,
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') { format!("{}{}", dir, name) } else { format!("{}/{}", dir, name) }
}

fn parent(p: &str) -> String {
    match p.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(i) => p[..i].to_string(),
    }
}

fn file_name(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or("")
}

/// The names in `dir` without the hidden ones (the recycle bin): (name, is a folder), or a negative error.
fn list_dir(dir: &str) -> Result<Vec<(String, bool)>, i64> {
    cos::list_dir(dir).map(|mut v| {
        v.retain(|(n, _)| !cos::hidden(n));
        v
    })
}

fn is_dir(p: &str) -> bool {
    stat(p) == cyber_user::E_IS_DIR
}

/// "12 B", "3 KB", "4.2 MB".
fn human(n: u64) -> String {
    if n < 1024 {
        format!("{} B", n)
    } else if n < 1024 * 1024 {
        format!("{} KB", n.div_ceil(1024))
    } else {
        let t = n * 10 / (1024 * 1024);
        format!("{}.{} MB", t / 10, t % 10)
    }
}

/// What a copy of a folder did.
#[derive(Default)]
struct Count {
    files: u64,
    dirs: u64,
    bytes: u64,
}

struct Files {
    cwd: String,
    entries: Vec<Entry>,
    selected: usize,
    top: usize,
    clipboard: Option<(String, bool)>,
    status: String,
    /// Rename in progress: the text typed so far.
    input: Option<String>,
    /// The item waiting for a second `s` (a delete for good).
    confirm_delete: Option<String>,
    /// The bin waits for a second `g`.
    confirm_empty: bool,
    /// In a bin: (name, where it came from).
    origins: Vec<(String, String)>,
    /// The address being typed (`l`).
    address: Option<String>,
    /// 0 = by name, 1 = by size (largest first), 2 = by type (extension).
    sort: usize,
    /// The window's width: `W`, or `LIST_W` (no preview) on a screen narrower than `W`.
    width: usize,
}

const SORTS: [&str; 3] = ["nume", "marime", "tip"];

/// What a file is, from its first bytes.
#[derive(PartialEq, Eq)]
enum FileKind {
    Program,
    Text,
    Binary,
}

fn extension(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// The first `max` bytes of a file.
fn head(path: &str, max: usize) -> Vec<u8> {
    let fd = open(path);
    if fd < 0 {
        return Vec::new();
    }
    let mut buf = alloc::vec![0u8; max];
    let n = read(fd, &mut buf).max(0) as usize;
    close(fd);
    buf.truncate(n);
    buf
}

/// Programs are in /bin or start with the ELF mark; text is UTF-8 without NUL bytes (a character cut at the end of
/// the sample is fine); everything else is binary.
fn kind_of(path: &str, sample: &[u8]) -> FileKind {
    if path.starts_with("/bin/") || sample.starts_with(b"\x7fELF") {
        return FileKind::Program;
    }
    let text = match core::str::from_utf8(sample) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none(),
    };
    if text && !sample.contains(&0) { FileKind::Text } else { FileKind::Binary }
}

impl Files {
    fn load(&mut self) {
        self.entries.clear();
        if self.cwd != "/" {
            self.entries.push(Entry { name: "..".to_string(), dir: true, size: 0 });
        }
        let names = match list_dir(&self.cwd) {
            Ok(n) => n,
            Err(e) => {
                self.status = format!("nu pot citi directorul: {}", error_text(e));
                return;
            }
        };
        let first = self.entries.len();
        self.origins = if self.at_bin_top() { cos::origins(&self.cwd) } else { Vec::new() };
        for (name, dir) in names {
            let size = if dir { 0 } else { stat(&join(&self.cwd, &name)).max(0) as u64 };
            self.entries.push(Entry { name, dir, size });
        }
        // Folders first, then files, by the chosen order, then by name without regard to case (".." stays first).
        let sort = self.sort;
        self.entries[first..].sort_by(|a, b| {
            let key = |e: &Entry| match sort {
                1 => (!e.dir, u64::MAX - e.size, String::new(), e.name.to_ascii_lowercase()),
                2 => (!e.dir, 0, extension(&e.name), e.name.to_ascii_lowercase()),
                _ => (!e.dir, 0, String::new(), e.name.to_ascii_lowercase()),
            };
            key(a).cmp(&key(b))
        });
        self.selected = self.selected.min(self.entries.len().saturating_sub(1));
        self.top = 0;
        println!("files: {} ({} intrari)", self.cwd, self.entries.len() - first);
    }

    /// The current folder is a bin itself (not a folder inside an item of it).
    fn at_bin_top(&self) -> bool {
        file_name(&self.cwd) == cos::BIN
    }

    fn go(&mut self, dir: String) {
        self.cwd = dir;
        self.selected = 0;
        self.load();
    }

    /// One folder up, with the folder we were in selected.
    fn up(&mut self) {
        let from = file_name(&self.cwd).to_string();
        self.go(parent(&self.cwd));
        if let Some(i) = self.entries.iter().position(|e| e.dir && e.name == from) {
            self.selected = i;
            self.top = i.saturating_sub(ROWS - 1);
        }
    }

    fn selected_path(&self) -> Option<(String, bool)> {
        let e = self.entries.get(self.selected)?;
        if e.name == ".." {
            return None;
        }
        Some((join(&self.cwd, &e.name), e.dir))
    }

    /// After a change under `path`: on the stick, write out the cache now (it can be pulled out).
    fn written(&mut self, path: &str) {
        if path == STICK || path.starts_with("/usb/") {
            let r = sync(path);
            if r < 0 {
                self.status.push_str(&format!(" (scrierea pe stick: {})", error_text(r)));
            } else {
                self.status.push_str(" - scris pe stick");
            }
        }
    }

    fn key(&mut self, k: char) -> bool {
        if self.input.is_some() {
            self.typing(k);
            return true;
        }
        if self.address.is_some() {
            self.address_typing(k);
            return true;
        }
        if k != 's' {
            self.confirm_delete = None;
        }
        if k != 'g' {
            self.confirm_empty = false;
        }
        match k {
            'q' | '\u{1b}' => return false,
            '\u{8}' => self.up(),
            '\n' => self.open_selected(),
            'j' => self.selected = (self.selected + 1).min(self.entries.len().saturating_sub(1)),
            'k' => self.selected = self.selected.saturating_sub(1),
            'c' => match self.selected_path() {
                Some((p, dir)) => {
                    self.status = format!("copiat{}: {}", if dir { " (dosar)" } else { "" }, p);
                    self.clipboard = Some((p, dir));
                }
                None => self.status = "alege un fisier sau un dosar".to_string(),
            },
            'v' => self.paste(),
            's' => self.delete(),
            'n' => self.new_folder(),
            'r' => match self.selected_path() {
                Some((p, _)) => {
                    self.input = Some(file_name(&p).to_string());
                    self.status = "numele nou, apoi Enter (Esc = renunt)".to_string();
                }
                None => self.status = "alege ce redenumesti".to_string(),
            },
            'b' => {
                let bin = cos::bin_of(&self.cwd);
                if is_dir(&bin) {
                    self.go(bin);
                    self.status = "cosul: i = repune, s = sterge definitiv, g = goleste".to_string();
                } else {
                    self.status = format!("cosul e gol ({})", cos::volume(&self.cwd));
                }
            }
            'i' => self.restore(),
            'l' => {
                self.address = Some(self.cwd.clone());
                self.status = "scrie adresa, apoi Enter (Esc = renunt)".to_string();
            }
            'z' => {
                self.sort = (self.sort + 1) % SORTS.len();
                let keep = self.entries.get(self.selected).map(|e| e.name.clone());
                self.load();
                if let Some(i) = keep.and_then(|n| self.entries.iter().position(|e| e.name == n)) {
                    self.selected = i;
                }
                let names: Vec<&str> = self.entries.iter().filter(|e| e.name != "..").map(|e| e.name.as_str()).collect();
                println!("files: sortare dupa {}: {}", SORTS[self.sort], names.join(", "));
                self.status = format!("sortare dupa {} (z = urmatoarea)", SORTS[self.sort]);
            }
            'g' => self.empty_bin(),
            'u' => {
                if is_dir(STICK) {
                    self.go(STICK.to_string());
                } else {
                    self.status = "niciun stick la /usb".to_string();
                }
            }
            _ => {}
        }
        if self.selected < self.top {
            self.top = self.selected;
        } else if self.selected >= self.top + ROWS {
            self.top = self.selected + 1 - ROWS;
        }
        true
    }

    /// A key while the new name is typed.
    fn typing(&mut self, k: char) {
        let Some(text) = self.input.as_mut() else { return };
        match k {
            '\u{1b}' => {
                self.input = None;
                self.status = "redenumire anulata".to_string();
            }
            '\u{8}' => {
                text.pop();
            }
            '\n' => {
                let name = self.input.take().unwrap_or_default();
                self.rename_to(name.trim());
            }
            c if cyber_user::text::typed(c) && c != '/' && text.len() < 64 => text.push(c),
            _ => {}
        }
    }

    /// A key while the address is typed: Enter goes to a folder, or to a file's folder with the file selected.
    fn address_typing(&mut self, k: char) {
        let Some(text) = self.address.as_mut() else { return };
        match k {
            '\u{1b}' => {
                self.address = None;
                self.status.clear();
            }
            '\u{8}' => {
                text.pop();
            }
            '\n' => {
                let mut to = self.address.take().unwrap_or_default().trim().to_string();
                if !to.starts_with('/') {
                    to = join(&self.cwd, &to);
                }
                while to.len() > 1 && to.ends_with('/') {
                    to.pop();
                }
                let r = stat(&to);
                if r == cyber_user::E_IS_DIR {
                    println!("files: adresa {}", to);
                    self.go(to);
                } else if r >= 0 {
                    let name = file_name(&to).to_string();
                    println!("files: adresa {} (fisier)", to);
                    self.go(parent(&to));
                    if let Some(i) = self.entries.iter().position(|e| e.name == name) {
                        self.selected = i;
                        self.top = i.saturating_sub(ROWS - 1);
                    }
                } else {
                    self.status = format!("{}: {}", to, error_text(r));
                }
            }
            c if (c as u32) >= 0x20 && (c as u32) < 0xF000 && text.len() < 120 => text.push(c),
            _ => {}
        }
    }

    fn rename_to(&mut self, name: &str) {
        let Some((from, _)) = self.selected_path() else { return };
        if name.is_empty() || name == file_name(&from) {
            self.status = "numele nu s-a schimbat".to_string();
            return;
        }
        let to = join(&self.cwd, name);
        let r = rename(&from, &to);
        if r < 0 {
            self.status = format!("nu pot redenumi: {}", error_text(r));
            return;
        }
        println!("files: redenumit {} -> {}", from, to);
        self.load();
        if let Some(i) = self.entries.iter().position(|e| e.name == name) {
            self.selected = i;
        }
        self.status = format!("redenumit: {}", name);
        self.written(&to);
    }

    fn new_folder(&mut self) {
        let mut name = "dosar-nou".to_string();
        let mut i = 2;
        while stat(&join(&self.cwd, &name)) != cyber_user::E_NOT_FOUND {
            name = format!("dosar-nou-{}", i);
            i += 1;
            if i > 99 {
                self.status = "prea multe dosare noi".to_string();
                return;
            }
        }
        let p = join(&self.cwd, &name);
        let r = create(&p, true);
        if r < 0 {
            self.status = format!("nu pot face dosarul: {}", error_text(r));
            return;
        }
        println!("files: dosar nou {}", p);
        self.load();
        if let Some(i) = self.entries.iter().position(|e| e.name == name) {
            self.selected = i;
        }
        self.status = format!("dosar nou: {} (r = alt nume)", name);
        self.written(&p);
    }

    fn open_selected(&mut self) {
        let Some(e) = self.entries.get(self.selected) else { return };
        let (name, dir) = (e.name.clone(), e.dir);
        if name == ".." {
            self.up();
        } else if dir {
            let d = join(&self.cwd, &name);
            self.go(d);
        } else {
            let p = join(&self.cwd, &name);
            let app = cyber_user::opener::app_for(&p);
            match kind_of(&p, &head(&p, 1024)) {
                FileKind::Program => {
                    let r = spawn(&p);
                    self.status = if r < 0 { format!("nu porneste: {}", error_text(r)) } else { format!("pornit: {}", p) };
                }
                // P6-TUF-32: pictures, PDFs, sound, films, archives in their program.
                _ if app != "/bin/editor" => {
                    let r = cyber_user::spawn_with(app, &p);
                    self.status = if r < 0 { format!("{} nu porneste: {}", app, error_text(r)) } else { format!("deschis cu {}: {}", app, p) };
                }
                FileKind::Text => {
                    let r = cyber_user::spawn_with("/bin/editor", &p);
                    self.status =
                        if r < 0 { format!("editorul nu porneste: {}", error_text(r)) } else { format!("deschis in editor: {}", p) };
                }
                FileKind::Binary => {
                    println!("files: {} e un fisier binar, nu il deschid in editor", p);
                    self.status = format!("{}: fisier binar ({}), niciun program pentru el inca", name, human(stat(&p).max(0) as u64));
                }
            }
        }
    }

    fn paste(&mut self) {
        let Some((src, dir)) = self.clipboard.clone() else {
            self.status = "nimic copiat".to_string();
            return;
        };
        let dst = join(&self.cwd, file_name(&src));
        if dst == src {
            self.status = "e deja aici (alege alt dosar)".to_string();
            return;
        }
        if dir {
            if self.cwd == src || self.cwd.starts_with(&format!("{}/", src)) {
                self.status = "nu pot copia un dosar in el insusi".to_string();
                return;
            }
            let mut n = Count::default();
            let r = copy_tree(&src, &dst, 0, &mut n);
            println!("files: copiat dosarul {} -> {} ({} fisiere, {} dosare, {} octeti)", src, dst, n.files, n.dirs, n.bytes);
            self.load();
            self.status = match r {
                Ok(()) => format!("lipit dosarul: {} ({} fisiere, {})", dst, n.files, human(n.bytes)),
                Err(e) => format!("copiere oprita dupa {} fisiere: {}", n.files, error_text(e)),
            };
        } else {
            match copy(&src, &dst) {
                Ok(n) => {
                    println!("files: copiat {} -> {} ({} octeti)", src, dst, n);
                    self.load();
                    self.status = format!("lipit: {}", dst);
                }
                Err(e) => {
                    self.status = format!("nu pot lipi: {}", error_text(e));
                    return;
                }
            }
        }
        self.written(&dst);
    }

    /// `s`: outside the bin, moves the selection to the bin; inside it (or where there is no bin), deletes
    /// for good after a second `s`.
    fn delete(&mut self) {
        let Some((p, dir)) = self.selected_path() else { return };
        if !cos::in_bin(&p) && self.confirm_delete.as_deref() != Some(p.as_str()) {
            match cos::move_to_bin(&p) {
                Ok(to) => {
                    println!("files: in cos {} -> {}", p, to);
                    self.load();
                    self.status = format!("mutat in cos: {} (b = cosul, i = repune)", file_name(&p));
                    let cwd = self.cwd.clone();
                    self.written(&cwd);
                }
                Err(e) => {
                    self.status = format!("fara cos aici ({}): apasa s inca o data ca sa stergi definitiv", error_text(e));
                    self.confirm_delete = Some(p);
                }
            }
            return;
        }
        if self.confirm_delete.as_deref() != Some(p.as_str()) {
            self.status = format!("sterg definitiv {}? apasa s inca o data", file_name(&p));
            self.confirm_delete = Some(p);
            return;
        }
        self.confirm_delete = None;
        let mut n = cos::Count::default();
        let r = cos::delete_item(&p, &mut n);
        if r < 0 {
            self.status = format!("nu pot sterge: {}", error_text(r));
            return;
        }
        if dir {
            println!("files: sters definitiv dosarul {} ({} fisiere, {} dosare)", p, n.files, n.dirs);
        } else {
            println!("files: sters definitiv {}", p);
        }
        self.load();
        self.status = format!("sters definitiv: {}", p);
        let cwd = self.cwd.clone();
        self.written(&cwd);
    }

    /// `i` in the bin: puts the selection back where it was.
    fn restore(&mut self) {
        let Some((p, _)) = self.selected_path() else { return };
        if !self.at_bin_top() {
            self.status = "repune merge doar in cos (b)".to_string();
            return;
        }
        match cos::restore(&p) {
            Ok(to) => {
                println!("files: repus {} -> {}", p, to);
                self.load();
                self.status = format!("repus: {}", to);
                self.written(&to);
            }
            Err(e) => self.status = format!("nu pot repune: {}", error_text(e)),
        }
    }

    /// `g` in the bin: empties it after a second `g`.
    fn empty_bin(&mut self) {
        if !self.at_bin_top() {
            self.status = "golirea merge doar in cos (b)".to_string();
            return;
        }
        let items = self.entries.iter().filter(|e| e.name != "..").count();
        if items == 0 {
            self.status = "cosul e deja gol".to_string();
            return;
        }
        if !self.confirm_empty {
            self.status = format!("golesc cosul ({} intrari, definitiv)? apasa g inca o data", items);
            self.confirm_empty = true;
            return;
        }
        self.confirm_empty = false;
        let mut n = cos::Count::default();
        let bin = self.cwd.clone();
        let r = cos::empty(&bin, &mut n);
        println!("files: cos golit {} ({} intrari)", bin, items);
        self.load();
        self.status = if r < 0 { format!("golire oprita: {}", error_text(r)) } else { "cos golit".to_string() };
        self.written(&bin);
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
        } else if (30..LIST_Y).contains(&y) && x < LIST_W && self.input.is_none() && self.address.is_none() {
            return self.key('l');
        } else if y >= LIST_Y && x < LIST_W && self.input.is_none() {
            let i = self.top + (y - LIST_Y) / ROW_H;
            if i < self.entries.len() && (y - LIST_Y) / ROW_H < ROWS {
                if i != self.selected {
                    self.confirm_delete = None;
                    self.confirm_empty = false;
                }
                self.selected = i;
            }
        }
        true
    }

    /// The right side: what the selected entry is; for a text, its first lines.
    fn draw_preview(&self, c: &mut Canvas) {
        if self.width < W {
            return; // a small screen: the list only
        }
        c.fill(LIST_W + 2, 30, 1, H - 50, DIM);
        let Some(e) = self.entries.get(self.selected).filter(|e| e.name != "..") else { return };
        let p = join(&self.cwd, &e.name);
        c.text(PREVIEW_X, 34, &e.name, TEXT, 1);
        let cols = (W - PREVIEW_X - 8) / 6;
        let mut y = LIST_Y + 4;
        if e.dir {
            let n = list_dir(&p).map(|v| v.len()).unwrap_or(0);
            c.text(PREVIEW_X, y, &format!("dosar, {} intrari (Enter = deschide)", n), DIM, 1);
            return;
        }
        let sample = head(&p, 2048);
        match kind_of(&p, &sample) {
            FileKind::Program => {
                c.text(PREVIEW_X, y, &format!("program, {} (Enter = porneste)", human(e.size)), DIM, 1);
            }
            FileKind::Binary => {
                c.text(PREVIEW_X, y, &format!("fisier binar, {}", human(e.size)), DIM, 1);
            }
            FileKind::Text => {
                c.text(PREVIEW_X, y, &format!("text, {} (Enter = editorul)", human(e.size)), DIM, 1);
                y += 16;
                let text = String::from_utf8_lossy(&sample);
                for line in text.lines() {
                    if y + 12 > H - 18 {
                        break;
                    }
                    let shown: String = line.chars().take(cols).collect();
                    c.text(PREVIEW_X, y, &shown, TEXT, 1);
                    y += 12;
                }
            }
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, self.width, H, BG);
        let mut bx = 4;
        for (label, _) in BUTTONS {
            let w = label.len() * 12 + 12;
            c.fill(bx, 4, w, BAR_H - 6, BUTTON);
            c.text(bx + 6, 6, label, WHITE, 2);
            bx += w + 4;
        }
        if let Some(text) = &self.address {
            c.fill(4, 31, LIST_W - 8, 14, INPUT);
            let end = 6 + c.text(6, 34, text, TEXT, 1);
            c.fill(end + 1, 33, 2, 10, TEXT);
        } else if self.at_bin_top() {
            let t = format!("Cos de gunoi ({}) - i = repune, s = sterge definitiv, g = goleste", cos::volume(&self.cwd));
            c.text(6, 34, &t, FOLDER, 1);
        } else {
            c.text(6, 34, &self.cwd, DIM, 1);
        }
        let s = format!("sortare: {} (z)", SORTS[self.sort]);
        c.text(LIST_W - 8 - s.len() * 6, 34, &s, DIM, 1);
        self.draw_preview(c);
        for (row, i) in (self.top..self.entries.len()).take(ROWS).enumerate() {
            let e = &self.entries[i];
            let y = LIST_Y + row * ROW_H;
            if i == self.selected {
                c.fill(0, y, LIST_W, ROW_H, SELECTED);
            }
            if e.dir {
                c.fill(8, y + 5, 12, 10, FOLDER);
            }
            match (&self.input, i == self.selected) {
                (Some(text), true) => {
                    c.fill(26, y + 2, W - 120, ROW_H - 4, INPUT);
                    let end = 28 + c.text(28, y + 4, text, TEXT, 1);
                    c.fill(end + 1, y + 4, 2, 12, TEXT);
                }
                _ => {
                    let end = 28 + c.text(28, y + 4, &e.name, TEXT, 1);
                    if e.dir && e.name != ".." {
                        c.text(end, y + 4, "/", TEXT, 1);
                    }
                }
            }
            if let Some((_, from)) = self.origins.iter().find(|(n, _)| *n == e.name) {
                let s = format!("din {}", parent(from));
                c.text(LIST_W - 8 - s.len() * 6, y + 4, &s, DIM, 1);
            } else if !e.dir {
                let s = human(e.size);
                c.text(LIST_W - 8 - s.len() * 6, y + 4, &s, DIM, 1);
            }
        }
        c.text(6, H - 14, &self.status, DIM, 1);
        win.present_all(c);
    }
}

/// Copies the folder `src` with everything in it to `dst` (which must not exist).
fn copy_tree(src: &str, dst: &str, depth: usize, n: &mut Count) -> Result<(), i64> {
    if depth > MAX_DEPTH {
        return Err(-1);
    }
    let r = create(dst, true);
    if r < 0 {
        return Err(r);
    }
    n.dirs += 1;
    for (name, dir) in list_dir(src)? {
        let (s, d) = (join(src, &name), join(dst, &name));
        if dir {
            copy_tree(&s, &d, depth + 1, n)?;
        } else {
            n.bytes += copy(&s, &d)?;
            n.files += 1;
        }
    }
    Ok(())
}

/// Copies a file; returns the bytes copied or a negative error.
fn copy(src: &str, dst: &str) -> Result<u64, i64> {
    let r = create(dst, false);
    if r < 0 {
        return Err(r);
    }
    let (from, to) = (open(src), open(dst));
    if from < 0 || to < 0 {
        close(from);
        close(to);
        return Err(if from < 0 { from } else { to });
    }
    let mut buf = [0u8; 4096];
    let mut total = 0u64;
    let result = loop {
        let n = read(from, &mut buf);
        if n <= 0 {
            break if n < 0 { Err(n) } else { Ok(total) };
        }
        let w = write(to as u64, &buf[..n as usize]);
        if w != n {
            break Err(if w < 0 { w } else { -10 });
        }
        total += n as u64;
    };
    close(from);
    close(to);
    result
}

fn main() -> i64 {
    let start = match cyber_user::args().nth(1) {
        Some(a) => a.to_string(),
        None if is_dir(STICK) => STICK.to_string(),
        None => "/".to_string(),
    };
    let width = match cyber_user::screen_size() {
        Some((sw, _)) if sw < W + 16 => LIST_W,
        _ => W,
    };
    let win = match Window::open("Fisiere", width, H) {
        Ok(w) => w,
        Err(e) => {
            println!("files: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(width, H, unsafe { &mut (&mut *core::ptr::addr_of_mut!(PIXELS))[..width * H] });
    let mut f = Files {
        cwd: start,
        entries: Vec::new(),
        selected: 0,
        top: 0,
        clipboard: None,
        status: String::new(),
        input: None,
        confirm_delete: None,
        confirm_empty: false,
        origins: Vec::new(),
        address: None,
        sort: 0,
        width,
    };
    f.load();
    f.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => f.key(k),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => f.click(x, y),
            Event::Click { .. } | Event::Ctrl(_) | Event::Resize { .. } | Event::Wheel { .. } => true,
        };
        if !go_on {
            break;
        }
        f.draw(&mut c, &win);
    }
    0
}
