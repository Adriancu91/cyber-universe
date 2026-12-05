//! Sound player (P6-TUF-24 step 2, coada #22 of the TUF lab): plays WAV files through the sound card (`SYS_AUDIO`).
//! Window: space = play / pause, Left / Right = 5 s back / forward, + / - = volume, n / p = next / previous sound file of
//! the same folder (it also goes on by itself at the end), Esc = quit. From the terminal or the agent:
//! `player info <fisier>`, `player canta <fisier>` (plays to the end, no window) and `player pcm <fisier> <out.raw>` (the
//! decoded samples, for checks against other decoders). Formats: WAV, FLAC and Ogg Vorbis.
//! Inspiration (ideas only): the simple players of desktop systems. Formats from their public descriptions (`wav.rs`).
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../wav.rs"]
mod wav;
#[path = "../flac.rs"]
mod flac;
#[path = "../vorbis.rs"]
mod vorbis;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_LEFT, KEY_RIGHT, Window};
use cyber_user::{AUDIO_RATE, audio_drain, audio_info, audio_pending, audio_stop, audio_volume, audio_write, close, error_text, open, println, read};
use wav::Pcm;

cyber_user::entry!(main);
// Whole sound files (and their decoded samples) are big blocks: regions of their own from the kernel.
cyber_user::heap_mare!(2 * 1024 * 1024);

const W: usize = 560;
const H: usize = 230;
const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BAR: u32 = 0x00_D0_D8_E0;
const FILL: u32 = 0x00_20_70_C0;
const MAX_FILE: usize = 512 * 1024 * 1024;
/// Keep about this much sound in the card's ring (in output frames: 0.3 s).
const AHEAD: usize = AUDIO_RATE as usize * 3 / 10;
/// One write: 0.1 s.
const CHUNK: usize = AUDIO_RATE as usize / 10;

static mut PIXELS: [u32; W * H] = [0; W * H];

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

fn is_sound(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".wav") || l.ends_with(".flac") || l.ends_with(".ogg") || l.ends_with(".oga")
}

fn load(path: &str) -> Result<Pcm, String> {
    let data = read_file(path)?;
    let r = match data.get(0..4) {
        Some(b"fLaC") => flac::parse(&data),
        Some(m) if &m[..3] == b"ID3" => flac::parse(&data),
        Some(b"RIFF") => wav::parse(&data),
        Some(b"OggS") => vorbis::parse(&data),
        _ if path.to_ascii_lowercase().ends_with(".flac") => flac::parse(&data),
        _ if path.to_ascii_lowercase().ends_with(".wav") => wav::parse(&data),
        _ => return Err(format!("{}: nu stiu formatul (stiu WAV, FLAC si Ogg Vorbis)", path)),
    };
    r.map_err(|e| format!("{}: {}", path, e))
}

fn clock(frames: u64) -> String {
    let s = frames / AUDIO_RATE as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The card's volume, read from its text ("volum N%").
fn card_volume() -> Option<u8> {
    let mut buf = [0u8; 2048];
    let n = audio_info(&mut buf);
    let t = core::str::from_utf8(&buf[..n]).ok()?;
    let at = t.find("volum ")? + 6;
    t[at..].split('%').next()?.trim().parse().ok()
}

fn describe(path: &str, p: &Pcm) -> String {
    format!("{}: {}, {} canale, {} Hz, {:.2} s ({} cadre)", path, p.kind, p.channels, p.rate, p.seconds(), p.frames())
}

/// Plays `pcm` from output frame `pos` to the end (no window); returns the frames written.
fn play_all(pcm: &Pcm) -> Result<u64, i64> {
    let total = pcm.out_frames(AUDIO_RATE);
    let mut pos = 0u64;
    let mut buf = Vec::with_capacity(CHUNK * 4);
    while pos < total {
        buf.clear();
        pcm.render(AUDIO_RATE, pos, CHUNK, &mut buf);
        audio_write(&buf)?;
        pos += (buf.len() / 4) as u64;
    }
    audio_drain()?;
    Ok(pos)
}

fn cli(args: &[&str]) -> i64 {
    match args {
        ["info", path] => match load(path) {
            Ok(p) => {
                println!("player: {}", describe(path, &p));
                0
            }
            Err(e) => {
                println!("player: {}", e);
                1
            }
        },
        ["canta", path] => {
            let p = match load(path) {
                Ok(p) => p,
                Err(e) => {
                    println!("player: {}", e);
                    return 1;
                }
            };
            println!("player: canta {}", describe(path, &p));
            match play_all(&p) {
                Ok(n) => {
                    println!("player: gata {} ({} cadre la 48000 Hz)", path, n);
                    0
                }
                Err(e) => {
                    println!("player: nu pot canta ({}); placa de sunet e pornita? (sunet porneste)", error_text(e));
                    1
                }
            }
        }
        ["pcm", path, to] => {
            // The decoded samples as they are (signed, little-endian, whole bytes per sample, interleaved): for checks
            // against other decoders.
            let p = match load(path) {
                Ok(p) => p,
                Err(e) => {
                    println!("player: {}", e);
                    return 1;
                }
            };
            let width = (p.bits as usize).div_ceil(8);
            let mut raw = Vec::with_capacity(p.samples.len() * width);
            for &v in &p.samples {
                raw.extend_from_slice(&v.to_le_bytes()[..width]);
            }
            let tmp = format!("{}.nou", to);
            let _ = cyber_user::remove(&tmp);
            let r = cyber_user::create(&tmp, false);
            let fd = if r < 0 { r } else { open(&tmp) };
            if fd < 0 {
                println!("player: {}: {}", to, error_text(fd));
                return 1;
            }
            let mut at = 0;
            while at < raw.len() {
                let n = cyber_user::write(fd as u64, &raw[at..(at + 60 * 1024).min(raw.len())]);
                if n <= 0 {
                    close(fd);
                    println!("player: {}: scrierea a esuat", to);
                    return 1;
                }
                at += n as usize;
            }
            close(fd);
            let _ = cyber_user::remove(to);
            if cyber_user::rename(&tmp, to) < 0 {
                println!("player: {}: nu pot redenumi", to);
                return 1;
            }
            let _ = cyber_user::sync(to);
            println!("player: {} decodat in {} ({} esantioane de {} biti)", path, to, p.samples.len(), p.bits);
            0
        }
        _ => {
            println!("folosire: player <fisier> | player info <fisier> | player canta <fisier> | player pcm <fisier> <iesire.raw>");
            1
        }
    }
}

struct Player {
    dir: String,
    files: Vec<String>,
    index: usize,
    pcm: Option<Pcm>,
    /// Output frames (48 kHz) already handed to the card.
    pos: u64,
    playing: bool,
    volume: u8,
    status: String,
}

impl Player {
    fn path(&self) -> String {
        format!("{}/{}", self.dir, self.files.get(self.index).map(|s| s.as_str()).unwrap_or(""))
    }

    fn total(&self) -> u64 {
        self.pcm.as_ref().map_or(0, |p| p.out_frames(AUDIO_RATE))
    }

    /// Where the listener is: what was handed over minus what still waits in the ring.
    fn heard(&self) -> u64 {
        let ring = if self.playing { audio_pending().unwrap_or(0) as u64 / 4 } else { 0 };
        self.pos.saturating_sub(ring)
    }

    fn open_index(&mut self, i: usize) {
        let _ = audio_stop();
        self.index = i;
        self.pos = 0;
        let path = self.path();
        match load(&path) {
            Ok(p) => {
                println!("player: deschis {}", describe(&path, &p));
                self.pcm = Some(p);
                self.playing = true;
                self.status.clear();
            }
            Err(e) => {
                println!("player: {}", e);
                self.pcm = None;
                self.playing = false;
                self.status = e;
            }
        }
    }

    /// Stops the card and puts the position where the listener is.
    fn halt(&mut self) {
        self.pos = self.heard();
        let _ = audio_stop();
    }

    fn key(&mut self, k: char) -> bool {
        match k {
            '\u{1b}' | 'q' => {
                let _ = audio_stop();
                return false;
            }
            ' ' => {
                if self.playing {
                    self.halt();
                    self.playing = false;
                } else if self.pcm.is_some() {
                    if self.pos >= self.total() {
                        self.pos = 0;
                    }
                    self.playing = true;
                }
            }
            KEY_LEFT | KEY_RIGHT => {
                self.halt();
                let step = 5 * AUDIO_RATE as u64;
                self.pos = if k == KEY_LEFT { self.pos.saturating_sub(step) } else { (self.pos + step).min(self.total()) };
            }
            '+' | '=' | '-' => {
                let v = if k == '-' { self.volume.saturating_sub(10) } else { (self.volume + 10).min(100) };
                match audio_volume(v) {
                    Ok(()) => self.volume = v,
                    Err(e) => self.status = format!("volumul nu se schimba: {}", error_text(e)),
                }
                println!("player: volum {}%", self.volume);
            }
            'n' | 'p' if !self.files.is_empty() => {
                let n = self.files.len();
                let i = if k == 'n' { (self.index + 1) % n } else { (self.index + n - 1) % n };
                self.open_index(i);
            }
            _ => {}
        }
        true
    }

    /// Keeps the card's ring about 0.3 s ahead; at the end, the next file of the folder (if any).
    fn feed(&mut self) {
        if !self.playing {
            return;
        }
        let Some(pcm) = &self.pcm else { return };
        let total = pcm.out_frames(AUDIO_RATE);
        let mut buf = Vec::with_capacity(CHUNK * 4);
        while self.pos < total && audio_pending().unwrap_or(usize::MAX) / 4 < AHEAD {
            buf.clear();
            pcm.render(AUDIO_RATE, self.pos, CHUNK, &mut buf);
            match audio_write(&buf) {
                Ok(n) => self.pos += (n / 4) as u64,
                Err(e) => {
                    self.status = format!("nu pot canta ({}); placa e pornita? (sunet porneste)", error_text(e));
                    self.playing = false;
                    return;
                }
            }
        }
        if self.pos >= total && audio_pending().unwrap_or(0) == 0 {
            println!("player: gata {}", self.path());
            self.playing = false;
            if self.index + 1 < self.files.len() {
                self.open_index(self.index + 1);
            }
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        let name = self.files.get(self.index).cloned().unwrap_or_default();
        c.text(20, 18, &name.chars().take(44).collect::<String>(), TEXT, 2);
        if let Some(p) = &self.pcm {
            c.text(20, 50, &format!("{}, {} canale, {} Hz", p.kind, p.channels, p.rate), DIM, 1);
        }
        let (heard, total) = (self.heard(), self.total());
        c.fill(20, 80, W - 40, 12, BAR);
        if total > 0 {
            c.fill(20, 80, ((W - 40) as u64 * heard.min(total) / total) as usize, 12, FILL);
        }
        c.text(20, 100, &format!("{} / {}", clock(heard), clock(total)), TEXT, 2);
        let state = if self.playing { "Canta" } else if self.pcm.is_some() && heard >= total { "Gata" } else { "Pauza" };
        c.text(20, 136, &format!("{}    volum {}%", state, self.volume), TEXT, 2);
        if self.files.len() > 1 {
            c.text(20, 168, &format!("fisierul {} din {} din dosar", self.index + 1, self.files.len()), DIM, 1);
        }
        if !self.status.is_empty() {
            c.text(20, 184, &self.status.chars().take(88).collect::<String>(), 0x00_B0_30_30, 1);
        }
        c.fill(0, H - 22, W, 22, BAR);
        c.text(10, H - 16, "spatiu canta/pauza   <- -> 5 s   +/- volum   n/p fisierul   Esc", TEXT, 1);
        win.present_all(c);
    }
}

/// The sound files of `dir`, sorted.
fn sound_files(dir: &str) -> Vec<String> {
    let mut buf = alloc::vec![0u8; 64 * 1024];
    let n = cyber_user::list(dir, &mut buf);
    if n <= 0 {
        return Vec::new();
    }
    let mut v: Vec<String> = core::str::from_utf8(&buf[..n as usize])
        .unwrap_or("")
        .lines()
        .filter(|l| !l.ends_with('/') && is_sound(l))
        .map(|l| l.to_string())
        .collect();
    v.sort();
    v
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if args.len() != 1 {
        return cli(&args);
    }
    let path = args[0];
    let (dir, name) = match path.rfind('/') {
        Some(i) => (&path[..i], &path[i + 1..]),
        None => ("", path),
    };
    let mut files = sound_files(if dir.is_empty() { "/" } else { dir });
    let index = match files.iter().position(|f| f == name) {
        Some(i) => i,
        None => {
            files.insert(0, name.to_string());
            0
        }
    };
    let win = match Window::open("Player", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("player: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut p = Player { dir: dir.to_string(), files, index, pcm: None, pos: 0, playing: false, volume: card_volume().unwrap_or(100), status: String::new() };
    p.open_index(index);
    loop {
        p.feed();
        p.draw(&mut c, &win);
        match win.wait_event_for(if p.playing { 50 } else { 250 }) {
            Err(()) => break,
            Ok(Some(Event::Key(k))) => {
                if !p.key(k) {
                    break;
                }
            }
            _ => {}
        }
    }
    let _ = audio_stop();
    0
}
