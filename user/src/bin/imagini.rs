//! The image viewer (P6-TUF-15, coada #13 of the TUF lab = O2): PNG, JPEG and BMP pictures, decoded from scratch
//! (`png.rs`, `jpeg.rs`, `bmp.rs`). `imagini <file>` opens a picture; the other pictures of its folder follow with
//! n / p (or the buttons). The picture fits the window at first; + and - zoom (nearest pixel), 0 fits again, 1 = 100%,
//! the arrows move a zoomed picture, r turns it a quarter clockwise, Esc closes. Without a file: the first picture on
//! the stick (/usb, else /disk).
//! Inspiration (ideas only): the simple photo viewers of desktop systems (one picture, next / previous, zoom, rotate).
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
mod png;
#[path = "../jpeg.rs"]
mod jpeg;
#[path = "../bmp.rs"]
mod bmp;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{close, error_text, open, println, read};
use png::Picture;

cyber_user::entry!(main);

/// Small allocations come from an 8 MiB heap in the program; pictures, files and sample planes (1 MiB and more) get
/// regions of their own from the kernel (`mem_map`), freed when dropped, so the program image stays small and a
/// 2048 x 2048 picture fits next to its rotated copy.
struct Memory {
    small: cyber_user::heap::Heap<{ 8 * 1024 * 1024 }>,
}

const BIG: usize = 1024 * 1024;

// SAFETY: `small` is a correct allocator; big blocks are whole `mem_map` regions (2 MiB aligned, zero-filled), given
// back with `mem_unmap` with the same length; the program has one thread, so `mem_unmap` is never refused.
unsafe impl core::alloc::GlobalAlloc for Memory {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        if layout.size() >= BIG {
            cyber_user::mem_map(layout.size()).unwrap_or(core::ptr::null_mut())
        } else {
            // SAFETY: forwarded unchanged.
            unsafe { self.small.alloc(layout) }
        }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: core::alloc::Layout) {
        if layout.size() >= BIG {
            cyber_user::mem_unmap(ptr, layout.size());
        } else {
            // SAFETY: forwarded unchanged.
            unsafe { self.small.dealloc(ptr, layout) }
        }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: core::alloc::Layout, new_size: usize) -> *mut u8 {
        if layout.size() < BIG && new_size < BIG {
            // SAFETY: forwarded unchanged.
            return unsafe { self.small.realloc(ptr, layout, new_size) };
        }
        // SAFETY: a valid layout of the same alignment; the old block is valid for `layout.size()` bytes.
        unsafe {
            let new = self.alloc(core::alloc::Layout::from_size_align_unchecked(new_size, layout.align()));
            if !new.is_null() {
                core::ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size));
                self.dealloc(ptr, layout);
            }
            new
        }
    }
}

#[global_allocator]
static MEMORY: Memory = Memory { small: cyber_user::heap::Heap::new() };

const W: usize = 800;
const H: usize = 600;
const BAR_H: usize = 30;
const VIEW_H: usize = H - BAR_H;
/// The largest file read (bytes).
const MAX_FILE: usize = 32 * 1024 * 1024;

const BG: u32 = 0x00_20_22_26;
const BAR: u32 = 0x00_E2_E7_EC;
const TEXT: u32 = 0x00_10_18_20;
const BUTTON: u32 = 0x00_20_70_C0;
const WHITE: u32 = 0x00_FF_FF_FF;

/// Bottom bar buttons: (x, w, label, key).
const BUTTONS: [(usize, usize, &str, char); 6] =
    [(4, 36, "<", 'p'), (44, 36, ">", 'n'), (88, 36, "-", '-'), (128, 36, "+", '+'), (168, 60, "Fit", '0'), (232, 36, "R", 'r')];

static mut PIXELS: [u32; W * H] = [0; W * H];

/// Whether the name looks like a picture this viewer opens.
fn is_picture_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".bmp"].iter().any(|e| lower.ends_with(e))
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(format!("{}: {}", path, error_text(size)));
    }
    if size as usize > MAX_FILE {
        return Err(format!("{}: fisier prea mare ({} octeti)", path, size));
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
    data.truncate(at);
    Ok(data)
}

/// The decoder chosen by the file's first bytes (not its name).
fn decode(data: &[u8]) -> Result<Picture, String> {
    if png::is_png(data) {
        png::decode(data)
    } else if jpeg::is_jpeg(data) {
        jpeg::decode(data)
    } else if bmp::is_bmp(data) {
        bmp::decode(data)
    } else {
        Err(String::from("nu e o imagine PNG, JPEG sau BMP"))
    }
}

/// The pictures in `dir`, by name.
fn pictures_in(dir: &str) -> Vec<String> {
    let mut buf = alloc::vec![0u8; 32 * 1024];
    let n = cyber_user::list(dir, &mut buf);
    if n <= 0 {
        return Vec::new();
    }
    let mut names: Vec<String> =
        String::from_utf8_lossy(&buf[..n as usize]).lines().filter(|l| !l.ends_with('/') && is_picture_name(l)).map(|l| l.to_string()).collect();
    names.sort();
    names
}

fn rotate(p: &Picture) -> Picture {
    let (w, h) = (p.width, p.height);
    let mut pixels = alloc::vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            // A quarter clockwise: (x, y) goes to (h - 1 - y, x) in a picture h wide.
            pixels[x * h + (h - 1 - y)] = p.pixels[y * w + x];
        }
    }
    Picture { width: h, height: w, pixels, kind: p.kind.clone() }
}

struct Viewer {
    dir: String,
    names: Vec<String>,
    index: usize,
    picture: Option<Picture>,
    error: String,
    /// Zoom in 1/256 (256 = 100%); None = fit the window.
    zoom: Option<u32>,
    pan: (i64, i64),
    turns: u32,
}

impl Viewer {
    fn path(&self) -> String {
        match self.names.get(self.index) {
            Some(n) => format!("{}/{}", self.dir.trim_end_matches('/'), n),
            None => self.dir.clone(),
        }
    }

    fn load(&mut self) {
        let path = self.path();
        self.zoom = None;
        self.pan = (0, 0);
        self.turns = 0;
        match read_file(&path).and_then(|d| decode(&d)) {
            Ok(p) => {
                println!("imagini: {}: {}x{}, {}, suma {:016x}", path, p.width, p.height, p.kind, png::checksum(&p));
                self.picture = Some(p);
                self.error.clear();
            }
            Err(e) => {
                println!("imagini: {}: {}", path, e);
                self.picture = None;
                self.error = e;
            }
        }
    }

    /// The zoom in use (1/256): the chosen one, or the one that fits the picture in the window (at most 4x).
    fn scale(&self) -> u32 {
        match (&self.picture, self.zoom) {
            (_, Some(z)) => z,
            (Some(p), None) => {
                let fit_w = (W as u64 * 256 / p.width.max(1) as u64) as u32;
                let fit_h = (VIEW_H as u64 * 256 / p.height.max(1) as u64) as u32;
                fit_w.min(fit_h).clamp(1, 4 * 256)
            }
            (None, None) => 256,
        }
    }

    fn step(&mut self, forward: bool) {
        if self.names.len() > 1 {
            self.index = if forward { (self.index + 1) % self.names.len() } else { (self.index + self.names.len() - 1) % self.names.len() };
            self.load();
        }
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        let s = self.scale();
        match k {
            '\u{1b}' | 'q' => return false,
            'n' | ' ' => self.step(true),
            'p' | '\u{8}' => self.step(false),
            '+' | '=' => self.zoom = Some((s * 2).min(32 * 256)),
            '-' => self.zoom = Some((s / 2).max(8)),
            '0' => {
                self.zoom = None;
                self.pan = (0, 0);
            }
            '1' => self.zoom = Some(256),
            'r' => {
                if let Some(p) = &self.picture {
                    self.picture = Some(rotate(p));
                    self.turns = (self.turns + 1) % 4;
                    self.pan = (0, 0);
                    let p = self.picture.as_ref().map(|p| (p.width, p.height, png::checksum(p))).unwrap_or_default();
                    println!("imagini: rotita la {} grade: {}x{}, suma {:016x}", self.turns * 90, p.0, p.1, p.2);
                }
            }
            KEY_LEFT => self.pan.0 -= 64,
            KEY_RIGHT => self.pan.0 += 64,
            KEY_UP => self.pan.1 -= 64,
            KEY_DOWN => self.pan.1 += 64,
            _ => {}
        }
        true
    }

    fn click(&mut self, x: usize, y: usize) -> bool {
        if y >= VIEW_H {
            for (bx, bw, _, k) in BUTTONS {
                if (bx..bx + bw).contains(&x) {
                    return self.key(k);
                }
            }
        }
        true
    }

    fn draw(&mut self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, VIEW_H, BG);
        let scale = self.scale() as i64;
        if let Some(p) = &self.picture {
            let (sw, sh) = ((p.width as i64 * scale / 256).max(1), (p.height as i64 * scale / 256).max(1));
            // Keep the pan inside the picture; a picture smaller than the window is centred.
            let max_x = (sw - W as i64).max(0);
            let max_y = (sh - VIEW_H as i64).max(0);
            self.pan = (self.pan.0.clamp(-max_x / 2, max_x / 2), self.pan.1.clamp(-max_y / 2, max_y / 2));
            let left = (W as i64 - sw) / 2 - self.pan.0;
            let top = (VIEW_H as i64 - sh) / 2 - self.pan.1;
            let mut row = alloc::vec![0u32; W];
            for vy in 0..VIEW_H as i64 {
                let py = (vy - top) * 256 / scale;
                if vy < top || py < 0 || py >= p.height as i64 {
                    continue;
                }
                let (x0, x1) = (left.max(0), (left + sw).min(W as i64));
                if x0 >= x1 {
                    continue;
                }
                for vx in x0..x1 {
                    let px = ((vx - left) * 256 / scale).min(p.width as i64 - 1);
                    row[vx as usize] = p.pixels[py as usize * p.width + px as usize];
                }
                let at = vy as usize * W;
                c.pixels[at + x0 as usize..at + x1 as usize].copy_from_slice(&row[x0 as usize..x1 as usize]);
            }
        } else {
            c.text(20, 20, &self.error, WHITE, 2);
        }
        c.fill(0, VIEW_H, W, BAR_H, BAR);
        for (bx, bw, label, _) in BUTTONS {
            c.fill(bx, VIEW_H + 4, bw, BAR_H - 8, BUTTON);
            c.text(bx + (bw - label.len() * 12) / 2, VIEW_H + 7, label, WHITE, 2);
        }
        let name = self.names.get(self.index).cloned().unwrap_or_default();
        let info = match &self.picture {
            Some(p) => format!("{} ({}/{})  {}x{}  {}  {}%", name, self.index + 1, self.names.len(), p.width, p.height, p.kind, scale * 100 / 256),
            None => format!("{} ({}/{})", name, self.index + 1, self.names.len()),
        };
        c.text(276, VIEW_H + 11, &info, TEXT, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let (dir, file) = match cyber_user::args().nth(1) {
        Some(path) => match path.rsplit_once('/') {
            Some((d, f)) => (if d.is_empty() { "/".to_string() } else { d.to_string() }, f.to_string()),
            None => ("/".to_string(), path.to_string()),
        },
        None => {
            let dir = if cyber_user::fs_space("/usb").is_ok() { "/usb" } else { "/disk" };
            (dir.to_string(), pictures_in(dir).into_iter().next().unwrap_or_default())
        }
    };
    let mut names = pictures_in(&dir);
    if !file.is_empty() && !names.contains(&file) {
        names.insert(0, file.clone()); // opened by name even if it does not look like a picture
    }
    let index = names.iter().position(|n| *n == file).unwrap_or(0);
    let mut v = Viewer { dir, names, index, picture: None, error: String::from("nicio imagine"), zoom: None, pan: (0, 0), turns: 0 };
    let win = match Window::open("Imagini", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("imagini: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    if !v.names.is_empty() {
        v.load();
    }
    v.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => v.key(k),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => v.click(x, y),
            _ => true,
        };
        if !go_on {
            break;
        }
        v.draw(&mut c, &win);
    }
    0
}
