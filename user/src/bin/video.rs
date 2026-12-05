//! Film player (P6-TUF-24 step 4, coada #22 of the TUF lab): AVI with Motion JPEG pictures and PCM sound (`avi.rs`,
//! frames through `jpeg.rs`, sound through the card like `player`). The sound is the clock: the frame shown is the one of
//! the moment the listener hears; a film without sound follows the system clock. Frames the processor cannot decode in
//! time are skipped, never shown late.
//! Window: space = play / pause, Left / Right = 5 s, Esc = quit. From the terminal or the agent: `video info <fisier>`
//! and `video cadru <fisier> <N> <iesire.png>` (frame N, from 0, saved as PNG: for checks against other decoders).
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../png.rs"]
#[allow(dead_code)]
mod png;
#[path = "../jpeg.rs"]
mod jpeg;
#[path = "../arhiva.rs"]
#[allow(dead_code)]
mod arhiva;
#[path = "../png_fa.rs"]
mod png_fa;
#[path = "../wav.rs"]
#[allow(dead_code)]
mod wav;
#[path = "../avi.rs"]
#[allow(dead_code)]
mod avi;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use avi::Avi;
use cyber_user::gfx::{Canvas, Event, KEY_LEFT, KEY_RIGHT, Window};
use cyber_user::{AUDIO_RATE, audio_pending, audio_stop, audio_write, close, create, error_text, open, println, read, write};
use png::Picture;

cyber_user::entry!(main);
cyber_user::heap_mare!(4 * 1024 * 1024);

const MAX_FILE: usize = 1024 * 1024 * 1024;
const MAX_W: usize = 960;
const MAX_H: usize = 600;
const BAR_H: usize = 24;
const BAR: u32 = 0x00_20_24_2A;
const TEXT: u32 = 0x00_E8_EC_F0;
const FILL: u32 = 0x00_20_70_C0;
const AHEAD: usize = AUDIO_RATE as usize * 3 / 10;
const CHUNK: usize = AUDIO_RATE as usize / 10;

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

fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    let tmp = format!("{}.nou", path);
    let _ = cyber_user::remove(&tmp);
    let r = create(&tmp, false);
    let fd = if r < 0 { r } else { open(&tmp) };
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut at = 0;
    while at < data.len() {
        let n = write(fd as u64, &data[at..(at + 60 * 1024).min(data.len())]);
        if n <= 0 {
            close(fd);
            return Err(format!("{}: scrierea nu a mers", path));
        }
        at += n as usize;
    }
    close(fd);
    let _ = cyber_user::remove(path);
    if cyber_user::rename(&tmp, path) < 0 {
        return Err(format!("{}: nu pot redenumi", path));
    }
    let _ = cyber_user::sync(path);
    Ok(())
}

fn describe(path: &str, a: &Avi) -> String {
    let sound = match &a.sound {
        Some(s) => format!("sunet {}, {} canale, {} Hz", s.kind, s.channels, s.rate),
        None => String::from("fara sunet"),
    };
    format!("{}: AVI MJPEG {}x{}, {:.2} cadre/s, {} cadre, {:.2} s; {}", path, a.width, a.height, a.fps(), a.frames.len(), a.seconds(), sound)
}

fn frame(data: &[u8], a: &Avi, i: usize) -> Result<Picture, String> {
    let (at, len) = *a.frames.get(i).ok_or_else(|| format!("nu exista cadrul {} (sunt {})", i, a.frames.len()))?;
    jpeg::decode(&avi::frame_jpeg(data, at, len)).map_err(|e| format!("cadrul {}: {}", i, e))
}

fn cli(args: &[&str]) -> i64 {
    let load = |path: &str| -> Result<(Vec<u8>, Avi), String> {
        let d = read_file(path)?;
        let a = avi::parse(&d).map_err(|e| format!("{}: {}", path, e))?;
        Ok((d, a))
    };
    let r = match args {
        ["info", path] => load(path).map(|(_, a)| describe(path, &a)),
        ["cadru", path, n, to] => match n.parse::<usize>() {
            Ok(n) => load(path).and_then(|(d, a)| {
                let p = frame(&d, &a, n)?;
                write_new(to, &png_fa::encode(p.width, p.height, &p.pixels))?;
                Ok(format!("cadrul {} din {} ({}x{}, {}) scris in {}", n, path, p.width, p.height, p.kind, to))
            }),
            Err(_) => Err(String::from("scrie numarul cadrului, de la 0")),
        },
        _ => Err(String::from("folosire: video <fisier.avi> | video info <fisier> | video cadru <fisier> <N> <iesire.png>")),
    };
    match r {
        Ok(s) => {
            println!("video: {}", s);
            0
        }
        Err(e) => {
            println!("video: {}", e);
            1
        }
    }
}

fn uptime_ms() -> u64 {
    cyber_user::mem_info().map_or(0, |m| m.uptime_ms)
}

struct Film {
    data: Vec<u8>,
    avi: Avi,
    /// Sound: output frames (48 kHz) handed to the card.
    pos: u64,
    playing: bool,
    /// Without sound: the film time (ms) at `since`, the clock time it was taken.
    film_ms: u64,
    since: u64,
    shown: Option<usize>,
    scale: usize,
    status: String,
}

impl Film {
    fn total_ms(&self) -> u64 {
        (self.avi.seconds() * 1000.0) as u64
    }

    /// Where the film is, in ms.
    fn now_ms(&self) -> u64 {
        match &self.avi.sound {
            Some(_) => {
                let ring = if self.playing { audio_pending().unwrap_or(0) as u64 / 4 } else { 0 };
                self.pos.saturating_sub(ring) * 1000 / AUDIO_RATE as u64
            }
            None => {
                let t = if self.playing { self.film_ms + uptime_ms().saturating_sub(self.since) } else { self.film_ms };
                t.min(self.total_ms())
            }
        }
    }

    fn seek(&mut self, ms: u64) {
        let _ = audio_stop();
        let ms = ms.min(self.total_ms());
        self.pos = ms * AUDIO_RATE as u64 / 1000;
        self.film_ms = ms;
        self.since = uptime_ms();
    }

    fn feed(&mut self) {
        if !self.playing {
            return;
        }
        let Some(pcm) = &self.avi.sound else { return };
        let total = pcm.out_frames(AUDIO_RATE);
        let mut buf = Vec::with_capacity(CHUNK * 4);
        while self.pos < total && audio_pending().unwrap_or(usize::MAX) / 4 < AHEAD {
            buf.clear();
            pcm.render(AUDIO_RATE, self.pos, CHUNK, &mut buf);
            match audio_write(&buf) {
                Ok(n) => self.pos += (n / 4) as u64,
                Err(e) => {
                    self.status = format!("fara sunet: {}", error_text(e));
                    self.clock_from_here();
                    return;
                }
            }
        }
        if self.pos >= total && audio_pending().unwrap_or(0) == 0 && self.now_ms() < self.total_ms() {
            self.clock_from_here(); // the sound ended before the pictures: the system clock goes on
        }
    }

    /// From now on the film follows the system clock, from where the sound was.
    fn clock_from_here(&mut self) {
        self.film_ms = self.pos * 1000 / AUDIO_RATE as u64;
        self.since = uptime_ms();
        self.avi.sound = None;
    }

    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' | 'q' => return false,
            ' ' => {
                let t = self.now_ms();
                if self.playing {
                    self.seek(t);
                    self.playing = false;
                } else {
                    self.seek(if t >= self.total_ms() { 0 } else { t });
                    self.playing = true;
                }
            }
            KEY_LEFT => {
                let t = self.now_ms().saturating_sub(5000);
                self.seek(t);
            }
            KEY_RIGHT => {
                let t = self.now_ms() + 5000;
                self.seek(t);
            }
            _ => {}
        }
        true
    }

    /// Draws the frame of this moment (decoded only when it changes) and the bar.
    fn draw(&mut self, c: &mut Canvas, win: &Window, w: usize, h: usize) {
        let t = self.now_ms();
        let i = ((t as f64 / 1000.0 * self.avi.fps()) as usize).min(self.avi.frames.len() - 1);
        if self.shown != Some(i) {
            match frame(&self.data, &self.avi, i) {
                Ok(p) => {
                    // Whole-factor scaling down, centred.
                    let s = self.scale;
                    let (pw, ph) = (p.width / s, p.height / s);
                    let (ox, oy) = ((w.saturating_sub(pw)) / 2, (h.saturating_sub(ph)) / 2);
                    c.fill(0, 0, w, h, 0);
                    for y in 0..ph.min(h) {
                        for x in 0..pw.min(w) {
                            c.pixels[(oy + y) * w + ox + x] = p.pixels[y * s * p.width + x * s];
                        }
                    }
                    self.shown = Some(i);
                    if i == 0 || i % 25 == 0 {
                        println!("video: cadrul {} la {} ms", i, t);
                    }
                }
                Err(e) => self.status = e,
            }
        }
        c.fill(0, h, w, BAR_H, BAR);
        let total = self.total_ms().max(1);
        let bar_w = w.saturating_sub(200);
        c.fill(8, h + 9, bar_w, 6, 0x00_50_58_60);
        c.fill(8, h + 9, (bar_w as u64 * t.min(total) / total) as usize, 6, FILL);
        let label = if !self.status.is_empty() {
            self.status.chars().take(28).collect::<String>()
        } else {
            format!("{} {}:{:02} / {}:{:02}", if self.playing { ">" } else { "||" }, t / 60000, t / 1000 % 60, total / 60000, total / 1000 % 60)
        };
        c.text(bar_w + 16, h + 7, &label, TEXT, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if args.len() != 1 {
        return cli(&args);
    }
    let path = args[0];
    let data = match read_file(path) {
        Ok(d) => d,
        Err(e) => {
            println!("video: {}", e);
            return 1;
        }
    };
    let film = match avi::parse(&data) {
        Ok(a) => a,
        Err(e) => {
            println!("video: {}: {}", path, e);
            return 1;
        }
    };
    println!("video: deschis {}", describe(path, &film));
    let mut scale = 1;
    while film.width / scale > MAX_W || film.height / scale > MAX_H {
        scale += 1;
    }
    let (w, h) = ((film.width / scale).max(160), (film.height / scale).max(90));
    let title = path.rsplit('/').next().unwrap_or(path).to_string();
    let win = match Window::open(&title, w, h + BAR_H) {
        Ok(w) => w,
        Err(e) => {
            println!("video: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    let mut pixels = alloc::vec![0u32; w * (h + BAR_H)];
    let mut c = Canvas::new(w, h + BAR_H, &mut pixels);
    let mut f = Film { data, avi: film, pos: 0, playing: true, film_ms: 0, since: uptime_ms(), shown: None, scale, status: String::new() };
    loop {
        f.feed();
        f.draw(&mut c, &win, w, h);
        if f.playing && f.now_ms() >= f.total_ms() && audio_pending().unwrap_or(0) == 0 {
            println!("video: gata ({} cadre)", f.avi.frames.len());
            f.playing = false;
        }
        match win.wait_event_for(if f.playing { 15 } else { 250 }) {
            Err(()) => break,
            Ok(Some(Event::Key(k))) => {
                if !f.key(k) {
                    break;
                }
            }
            _ => {}
        }
    }
    let _ = audio_stop();
    0
}
