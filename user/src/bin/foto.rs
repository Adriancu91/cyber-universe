//! The image editor (P6-TUF-59, coada #57 of the TUF lab = O2): crop, turn, mirror, resize, brightness and gray on a
//! PNG / JPEG / BMP picture, saved as a new PNG next to it (`<name>-editat.png`; the original is never written over).
//! `foto <picture>` opens the window (without one: the first picture of /usb/poze, /usb, /disk/poze, /disk); `foto <picture> -o <out.png> <step>...` does the same steps without a window
//! (for the terminal and the agent): `dreapta`, `stanga`, `oglinda`, `rastoarna`, `gri`, `lumina N`,
//! `decupeaza X Y L I`, `marime L I` or `marime N%`.
//! Window keys: r / l = a quarter right / left, h = mirror, v = upside down, c = crop (arrows move a corner, Tab or a
//! click picks the other one, Enter cuts), z = size (Up / Down 10 %, Left / Right 1 %, Enter), + / - = brightness,
//! g = gray, u or Ctrl+Z = undo, s or Ctrl+S = save, Esc = close (twice when something is not saved).
//! Inspiration (ideas only): the basic photo editors of desktop systems; resizing by area average (smaller) and
//! bilinear interpolation (larger), textbook methods. Our own code.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
mod png;
#[path = "../jpeg.rs"]
mod jpeg;
#[path = "../bmp.rs"]
mod bmp;
#[path = "../poze.rs"]
#[allow(dead_code)]
mod poze;
#[path = "../arhiva.rs"]
#[allow(dead_code)]
mod arhiva;
#[path = "../png_fa.rs"]
mod png_fa;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP, Window};
use cyber_user::{close, create, error_text, open, println, write};
use png::Picture;

cyber_user::entry!(main);

// A picture and its undo copies are blocks of 1 MiB and more: kernel regions of their own.
cyber_user::heap_mare!(8 * 1024 * 1024);

const W: usize = 800;
const H: usize = 600;
const BAR_H: usize = 62;
const VIEW_H: usize = H - BAR_H;
/// The largest side a resize may make.
const MAX_SIDE: usize = 4096;
/// Undo copies kept.
const UNDO: usize = 4;
const LIGHT_STEP: i32 = 16;

const BG: u32 = 0x00_20_22_26;
const BAR: u32 = 0x00_E2_E7_EC;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_50_5C_68;
const BUTTON: u32 = 0x00_20_70_C0;
const WHITE: u32 = 0x00_FF_FF_FF;
const FRAME: u32 = 0x00_F5_B9_42;

/// Bottom bar buttons: (x, w, label, key).
const BUTTONS: [(usize, usize, &str, char); 9] = [
    (4, 56, "Roteste", 'r'),
    (64, 64, "Decupeaza", 'c'),
    (132, 50, "Marime", 'z'),
    (186, 50, "Lumina+", '+'),
    (240, 50, "Lumina-", '-'),
    (294, 32, "Gri", 'g'),
    (330, 56, "Oglinda", 'h'),
    (390, 62, "Anuleaza", 'u'),
    (456, 62, "Salveaza", 's'),
];

static mut PIXELS: [u32; W * H] = [0; W * H];

// ---- the picture operations (also used without a window) ----

fn same_kind(p: &Picture, width: usize, height: usize, pixels: Vec<u32>) -> Picture {
    Picture { width, height, pixels, kind: p.kind.clone() }
}

fn rotate_right(p: &Picture) -> Picture {
    let (w, h) = (p.width, p.height);
    let mut out = alloc::vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            // A quarter clockwise: (x, y) goes to (h - 1 - y, x) in a picture h wide.
            out[x * h + (h - 1 - y)] = p.pixels[y * w + x];
        }
    }
    same_kind(p, h, w, out)
}

fn rotate_left(p: &Picture) -> Picture {
    let (w, h) = (p.width, p.height);
    let mut out = alloc::vec![0u32; w * h];
    for y in 0..h {
        for x in 0..w {
            // A quarter counter-clockwise: (x, y) goes to (y, w - 1 - x).
            out[(w - 1 - x) * h + y] = p.pixels[y * w + x];
        }
    }
    same_kind(p, h, w, out)
}

fn mirror(p: &Picture) -> Picture {
    let mut out = p.pixels.clone();
    for row in out.chunks_mut(p.width.max(1)) {
        row.reverse();
    }
    same_kind(p, p.width, p.height, out)
}

fn upside_down(p: &Picture) -> Picture {
    let mut out = Vec::with_capacity(p.pixels.len());
    for row in p.pixels.chunks(p.width.max(1)).rev() {
        out.extend_from_slice(row);
    }
    same_kind(p, p.width, p.height, out)
}

fn crop(p: &Picture, x: usize, y: usize, w: usize, h: usize) -> Result<Picture, String> {
    if w == 0 || h == 0 || x + w > p.width || y + h > p.height {
        return Err(format!("decupare in afara pozei ({}x{}): {} {} {} {}", p.width, p.height, x, y, w, h));
    }
    let mut out = Vec::with_capacity(w * h);
    for row in y..y + h {
        out.extend_from_slice(&p.pixels[row * p.width + x..row * p.width + x + w]);
    }
    Ok(same_kind(p, w, h, out))
}

fn channels(px: u32) -> [u32; 3] {
    [(px >> 16) & 0xFF, (px >> 8) & 0xFF, px & 0xFF]
}

fn pack(c: [u32; 3]) -> u32 {
    (c[0].min(255) << 16) | (c[1].min(255) << 8) | c[2].min(255)
}

/// Smaller on both sides: each new pixel is the average of the old ones it covers. Otherwise bilinear.
fn resize(p: &Picture, nw: usize, nh: usize) -> Result<Picture, String> {
    if nw == 0 || nh == 0 || nw > MAX_SIDE || nh > MAX_SIDE {
        return Err(format!("marime gresita {}x{} (1..{} pe fiecare latura)", nw, nh, MAX_SIDE));
    }
    let (w, h) = (p.width, p.height);
    let mut out = alloc::vec![0u32; nw * nh];
    if nw <= w && nh <= h {
        for dy in 0..nh {
            let (y0, y1) = (dy * h / nh, ((dy + 1) * h / nh).max(dy * h / nh + 1));
            for dx in 0..nw {
                let (x0, x1) = (dx * w / nw, ((dx + 1) * w / nw).max(dx * w / nw + 1));
                let mut sum = [0u32; 3];
                for y in y0..y1 {
                    for &px in &p.pixels[y * w + x0..y * w + x1] {
                        let c = channels(px);
                        sum[0] += c[0];
                        sum[1] += c[1];
                        sum[2] += c[2];
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                out[dy * nw + dx] = pack([(sum[0] + n / 2) / n, (sum[1] + n / 2) / n, (sum[2] + n / 2) / n]);
            }
        }
    } else {
        // The centre of a new pixel, in 1/256 of an old one: (d + 1/2) * old / new - 1/2.
        let at = |d: usize, old: usize, new: usize| -> (usize, usize, u32) {
            let s = (((2 * d + 1) * old * 256) / (2 * new)) as i64 - 128;
            let s = s.clamp(0, (old as i64 - 1) * 256);
            let i = (s >> 8) as usize;
            (i, (i + 1).min(old - 1), (s & 255) as u32)
        };
        for dy in 0..nh {
            let (y0, y1, fy) = at(dy, h, nh);
            for dx in 0..nw {
                let (x0, x1, fx) = at(dx, w, nw);
                let (a, b) = (channels(p.pixels[y0 * w + x0]), channels(p.pixels[y0 * w + x1]));
                let (c, d) = (channels(p.pixels[y1 * w + x0]), channels(p.pixels[y1 * w + x1]));
                let mut v = [0u32; 3];
                for k in 0..3 {
                    let top = a[k] * (256 - fx) + b[k] * fx;
                    let bottom = c[k] * (256 - fx) + d[k] * fx;
                    v[k] = (top * (256 - fy) + bottom * fy + 32768) >> 16;
                }
                out[dy * nw + dx] = pack(v);
            }
        }
    }
    Ok(same_kind(p, nw, nh, out))
}

fn brightness(p: &Picture, delta: i32) -> Picture {
    let out = p
        .pixels
        .iter()
        .map(|&px| {
            let c = channels(px).map(|v| (v as i32 + delta).clamp(0, 255) as u32);
            pack(c)
        })
        .collect();
    same_kind(p, p.width, p.height, out)
}

fn gray(p: &Picture) -> Picture {
    let out = p
        .pixels
        .iter()
        .map(|&px| {
            let [r, g, b] = channels(px);
            let y = (r * 77 + g * 150 + b * 29 + 128) >> 8;
            pack([y, y, y])
        })
        .collect();
    same_kind(p, p.width, p.height, out)
}

// ---- files ----

fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    if cyber_user::stat(path) != cyber_user::E_NOT_FOUND {
        return Err(format!("{}: exista deja (nu scriu peste)", path));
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

/// `<folder>/<name>-editat.png`, or `-editat-2.png`, ... : the first name not taken.
fn edited_name(source: &str) -> Result<String, String> {
    let (dir, file) = source.rsplit_once('/').unwrap_or(("", source));
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    (1..100)
        .map(|n| if n == 1 { format!("{}/{}-editat.png", dir, stem) } else { format!("{}/{}-editat-{}.png", dir, stem, n) })
        .find(|p| cyber_user::stat(p) == cyber_user::E_NOT_FOUND)
        .ok_or(format!("{}: prea multe copii editate", source))
}

fn save(p: &Picture, path: &str) -> Result<String, String> {
    let data = png_fa::encode(p.width, p.height, &p.pixels);
    write_new(path, &data)?;
    Ok(format!("salvat {} ({}x{}, {} octeti)", path, p.width, p.height, data.len()))
}

fn report(what: &str, p: &Picture) {
    println!("foto: {}: {}x{}, suma {:016x}", what, p.width, p.height, png::checksum(p));
}

// ---- without a window ----

fn number(args: &[&str], i: usize, what: &str) -> Result<i64, String> {
    args.get(i).and_then(|s| s.parse::<i64>().ok()).ok_or(format!("{}: lipseste un numar", what))
}

fn batch(mut p: Picture, out: &str, steps: &[&str]) -> Result<String, String> {
    let mut i = 0;
    while i < steps.len() {
        let step = steps[i];
        let size = |n: i64| usize::try_from(n).map_err(|_| format!("{}: numar negativ", step));
        p = match step {
            "dreapta" => rotate_right(&p),
            "stanga" => rotate_left(&p),
            "oglinda" => mirror(&p),
            "rastoarna" => upside_down(&p),
            "gri" => gray(&p),
            "lumina" => {
                i += 1;
                brightness(&p, number(steps, i, step)?.clamp(-255, 255) as i32)
            }
            "decupeaza" => {
                let v = [number(steps, i + 1, step)?, number(steps, i + 2, step)?, number(steps, i + 3, step)?, number(steps, i + 4, step)?];
                i += 4;
                crop(&p, size(v[0])?, size(v[1])?, size(v[2])?, size(v[3])?)?
            }
            "marime" => {
                let first = steps.get(i + 1).copied().unwrap_or("");
                if let Some(pct) = first.strip_suffix('%') {
                    i += 1;
                    let pct = pct.parse::<usize>().map_err(|_| String::from("marime: procent gresit"))?;
                    resize(&p, (p.width * pct / 100).max(1), (p.height * pct / 100).max(1))?
                } else {
                    let (w, h) = (number(steps, i + 1, step)?, number(steps, i + 2, step)?);
                    i += 2;
                    resize(&p, size(w)?, size(h)?)?
                }
            }
            other => return Err(format!("pas necunoscut: {} (dreapta, stanga, oglinda, rastoarna, gri, lumina N, decupeaza X Y L I, marime L I | N%)", other)),
        };
        report(step, &p);
        i += 1;
    }
    save(&p, out)
}

// ---- the window ----

enum Mode {
    Normal,
    /// The crop frame in picture pixels (x0, y0, x1, y1), x1 / y1 past the end; which corner the arrows move.
    Crop { frame: (usize, usize, usize, usize), second: bool },
    /// The new size in percent.
    Resize { pct: usize },
}

struct Editor {
    source: String,
    pic: Picture,
    undo: Vec<Picture>,
    mode: Mode,
    message: String,
    unsaved: bool,
    leaving: bool,
}

impl Editor {
    fn change(&mut self, what: &str, next: Result<Picture, String>) {
        match next {
            Ok(p) => {
                let old = core::mem::replace(&mut self.pic, p);
                self.undo.push(old);
                if self.undo.len() > UNDO {
                    self.undo.remove(0);
                }
                self.unsaved = true;
                report(what, &self.pic);
                self.message = format!("{}: {}x{}", what, self.pic.width, self.pic.height);
            }
            Err(e) => {
                println!("foto: {}: {}", what, e);
                self.message = e;
            }
        }
    }

    fn save(&mut self) {
        match edited_name(&self.source).and_then(|path| save(&self.pic, &path)) {
            Ok(line) => {
                println!("foto: {}", line);
                self.message = line;
                self.unsaved = false;
            }
            Err(e) => {
                println!("foto: nu am salvat: {}", e);
                self.message = format!("nu am salvat: {}", e);
            }
        }
    }

    /// Where the picture sits in the view: (left, top, scale in 1/256).
    fn placement(&self) -> (i64, i64, i64) {
        let p = &self.pic;
        let fit_w = W as i64 * 256 / p.width.max(1) as i64;
        let fit_h = VIEW_H as i64 * 256 / p.height.max(1) as i64;
        let scale = fit_w.min(fit_h).clamp(1, 4 * 256);
        let (sw, sh) = (p.width as i64 * scale / 256, p.height as i64 * scale / 256);
        ((W as i64 - sw) / 2, (VIEW_H as i64 - sh) / 2, scale)
    }

    /// False when the window should close.
    fn key(&mut self, k: char) -> bool {
        let (pw, ph) = (self.pic.width, self.pic.height);
        match &mut self.mode {
            Mode::Crop { frame, second } => {
                let (sx, sy) = ((pw / 20).max(1), (ph / 20).max(1));
                let (x, y) = if *second { (&mut frame.2, &mut frame.3) } else { (&mut frame.0, &mut frame.1) };
                match k {
                    KEY_LEFT => *x = x.saturating_sub(sx),
                    KEY_RIGHT => *x = (*x + sx).min(pw),
                    KEY_UP => *y = y.saturating_sub(sy),
                    KEY_DOWN => *y = (*y + sy).min(ph),
                    '\t' => *second = !*second,
                    '\n' => {
                        let (x0, x1) = (frame.0.min(frame.2), frame.0.max(frame.2));
                        let (y0, y1) = (frame.1.min(frame.3), frame.1.max(frame.3));
                        self.mode = Mode::Normal;
                        let next = crop(&self.pic, x0, y0, x1 - x0, y1 - y0);
                        self.change("decupata", next);
                    }
                    '\u{1b}' | 'c' => {
                        self.mode = Mode::Normal;
                        self.message = String::from("decupare renuntata");
                    }
                    _ => {}
                }
                return true;
            }
            Mode::Resize { pct } => {
                match k {
                    KEY_UP | '+' | '=' => *pct = (*pct + 10).min(400),
                    KEY_DOWN | '-' => *pct = pct.saturating_sub(10).max(5),
                    KEY_RIGHT => *pct = (*pct + 1).min(400),
                    KEY_LEFT => *pct = pct.saturating_sub(1).max(5),
                    '\n' => {
                        let pct = *pct;
                        self.mode = Mode::Normal;
                        let next = resize(&self.pic, (pw * pct / 100).max(1), (ph * pct / 100).max(1));
                        self.change(&format!("marime {}%", pct), next);
                    }
                    '\u{1b}' | 'z' => {
                        self.mode = Mode::Normal;
                        self.message = String::from("redimensionare renuntata");
                    }
                    _ => {}
                }
                return true;
            }
            Mode::Normal => {}
        }
        if k != '\u{1b}' && k != 'q' {
            self.leaving = false;
        }
        match k {
            '\u{1b}' | 'q' => {
                if !self.unsaved || self.leaving {
                    return false;
                }
                self.leaving = true;
                self.message = String::from("modificarile nu sunt salvate: s = salveaza, Esc inca o data = iesire fara salvare");
                println!("foto: nesalvat, Esc inca o data ca sa inchizi");
            }
            'r' => {
                let next = Ok(rotate_right(&self.pic));
                self.change("rotita la dreapta", next);
            }
            'l' => {
                let next = Ok(rotate_left(&self.pic));
                self.change("rotita la stanga", next);
            }
            'h' => {
                let next = Ok(mirror(&self.pic));
                self.change("in oglinda", next);
            }
            'v' => {
                let next = Ok(upside_down(&self.pic));
                self.change("rasturnata", next);
            }
            '+' | '=' => {
                let next = Ok(brightness(&self.pic, LIGHT_STEP));
                self.change("lumina +", next);
            }
            '-' => {
                let next = Ok(brightness(&self.pic, -LIGHT_STEP));
                self.change("lumina -", next);
            }
            'g' => {
                let next = Ok(gray(&self.pic));
                self.change("gri", next);
            }
            'c' => {
                // The frame starts a tenth inside each edge.
                let (mx, my) = (pw / 10, ph / 10);
                self.mode = Mode::Crop { frame: (mx, my, pw - mx, ph - my), second: false };
                self.message = String::from("decupare: sagetile muta coltul, Tab / clic = celalalt colt, Enter = taie, Esc = renunta");
                println!("foto: decupare");
            }
            'z' => {
                self.mode = Mode::Resize { pct: 100 };
                self.message = String::new();
                println!("foto: redimensionare");
            }
            'u' => match self.undo.pop() {
                Some(p) => {
                    self.pic = p;
                    self.unsaved = true;
                    report("anulat", &self.pic);
                    self.message = String::from("ultimul pas anulat");
                }
                None => self.message = String::from("nimic de anulat"),
            },
            's' => self.save(),
            _ => {}
        }
        true
    }

    fn click(&mut self, x: usize, y: usize) -> bool {
        if y >= VIEW_H {
            if let Some(&(_, _, _, k)) = BUTTONS.iter().find(|(bx, bw, _, _)| (*bx..bx + bw).contains(&x)) {
                return self.key(k);
            }
            return true;
        }
        let (left, top, scale) = self.placement();
        let (pw, ph) = (self.pic.width, self.pic.height);
        if let Mode::Crop { frame, second } = &mut self.mode {
            // The clicked picture pixel becomes the corner in use; the next click moves the other one.
            let px = ((x as i64 - left) * 256 / scale).clamp(0, pw as i64) as usize;
            let py = ((y as i64 - top) * 256 / scale).clamp(0, ph as i64) as usize;
            if *second {
                frame.2 = px;
                frame.3 = py;
            } else {
                frame.0 = px;
                frame.1 = py;
            }
            *second = !*second;
        }
        true
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, VIEW_H, BG);
        let p = &self.pic;
        let (left, top, scale) = self.placement();
        let (sw, sh) = ((p.width as i64 * scale / 256).max(1), (p.height as i64 * scale / 256).max(1));
        let frame = match &self.mode {
            Mode::Crop { frame, .. } => Some((frame.0.min(frame.2), frame.1.min(frame.3), frame.0.max(frame.2), frame.1.max(frame.3))),
            _ => None,
        };
        for vy in top.max(0)..(top + sh).min(VIEW_H as i64) {
            let py = (((vy - top) * 256 / scale) as usize).min(p.height - 1);
            for vx in left.max(0)..(left + sw).min(W as i64) {
                let px = (((vx - left) * 256 / scale) as usize).min(p.width - 1);
                let mut v = p.pixels[py * p.width + px];
                if let Some((x0, y0, x1, y1)) = frame {
                    if px < x0 || px >= x1 || py < y0 || py >= y1 {
                        v = (v >> 2) & 0x3F_3F_3F; // outside the frame: dark
                    }
                }
                c.pixels[vy as usize * W + vx as usize] = v;
            }
        }
        if let Some((x0, y0, x1, y1)) = frame {
            let to_view = |a: usize, at: i64| at + a as i64 * scale / 256;
            let (fx0, fy0) = (to_view(x0, left).max(0) as usize, to_view(y0, top).max(0) as usize);
            let (fx1, fy1) = ((to_view(x1, left) as usize).min(W - 1), (to_view(y1, top) as usize).min(VIEW_H - 1));
            if fx1 > fx0 && fy1 > fy0 {
                c.fill(fx0, fy0, fx1 - fx0, 2, FRAME);
                c.fill(fx0, fy1.saturating_sub(2), fx1 - fx0, 2, FRAME);
                c.fill(fx0, fy0, 2, fy1 - fy0, FRAME);
                c.fill(fx1.saturating_sub(2), fy0, 2, fy1 - fy0, FRAME);
            }
        }
        c.fill(0, VIEW_H, W, BAR_H, BAR);
        for (bx, bw, label, _) in BUTTONS {
            c.fill(bx, VIEW_H + 4, bw, 20, BUTTON);
            c.text(bx + (bw - label.len() * 6) / 2, VIEW_H + 10, label, WHITE, 1);
        }
        let name = self.source.rsplit('/').next().unwrap_or("");
        let state = match &self.mode {
            Mode::Normal => format!("{}  {}x{}{}", name, p.width, p.height, if self.unsaved { "  (nesalvat)" } else { "" }),
            Mode::Crop { frame, .. } => {
                let (w, h) = (frame.0.abs_diff(frame.2), frame.1.abs_diff(frame.3));
                format!("Decupare: {}x{} din {}x{}  (Enter = taie)", w, h, p.width, p.height)
            }
            Mode::Resize { pct } => format!(
                "Marime noua: {}% = {}x{}  (sus / jos 10%, stanga / dreapta 1%, Enter = aplica)",
                pct,
                (p.width * pct / 100).max(1),
                (p.height * pct / 100).max(1)
            ),
        };
        c.text(526, VIEW_H + 10, "Esc = inchide", DIM, 1);
        c.text(4, VIEW_H + 30, &state, TEXT, 1);
        c.text(4, VIEW_H + 44, &self.message, DIM, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    // Without a picture: the first one among /usb/poze, /usb, /disk/poze, /disk (as the slideshow looks).
    let first = ["/usb/poze", "/usb", "/disk/poze", "/disk"]
        .into_iter()
        .find_map(|d| poze::pictures_in(d).into_iter().next().map(|n| format!("{}/{}", d, n)));
    let source = match (args.first(), &first) {
        (Some(&s), _) => s,
        (None, Some(f)) => f.as_str(),
        (None, None) => {
            println!("foto: nicio poza; folosire: foto <poza> | foto <poza> -o <iesire.png> <pas>...");
            return 1;
        }
    };
    let pic = match poze::read_file(source).and_then(|d| poze::decode(&d)) {
        Ok(p) => p,
        Err(e) => {
            println!("foto: {}", e);
            return 1;
        }
    };
    report(&format!("deschis {}", source), &pic);
    if args.get(1) == Some(&"-o") {
        let Some(&out) = args.get(2) else {
            println!("foto: -o fara fisier");
            return 1;
        };
        return match batch(pic, out, &args[3..]) {
            Ok(line) => {
                println!("foto: {}", line);
                0
            }
            Err(e) => {
                println!("foto: {}", e);
                1
            }
        };
    }
    let win = match Window::open("Editor de imagini", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("foto: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut ed = Editor {
        source: source.to_string(),
        pic,
        undo: Vec::new(),
        mode: Mode::Normal,
        message: String::from("r = roteste, c = decupeaza, z = marime, + / - = lumina, g = gri, u = anuleaza, s = salveaza"),
        unsaved: false,
        leaving: false,
    };
    ed.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        let go_on = match e {
            Event::Key(k) => ed.key(k),
            Event::Ctrl('z') => ed.key('u'),
            Event::Ctrl('s') => ed.key('s'),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => ed.click(x, y),
            _ => true,
        };
        if !go_on {
            break;
        }
        ed.draw(&mut c, &win);
    }
    println!("foto: inchis");
    0
}
