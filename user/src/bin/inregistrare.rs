//! Sound recording (P6-TUF-61, coada #59 of the TUF lab = O2): the card's input (microphone, else line in) saved as a
//! WAV file (PCM, 16 bits, stereo, 48 kHz) in `inregistrari/inregistrare-NNN.wav` on the stick (/usb, else /disk).
//! While recording the sound goes to a hidden temporary file in the same folder (our files have no seek, so the WAV
//! header with the final sizes is written at the end, then the sound is copied after it and the temporary file goes).
//! Window: Space / Enter or a click = start / stop, Esc = close (a running recording is saved first). A level bar shows
//! the loudest sample of the last tenth of a second. At most 10 minutes, then it stops and saves by itself.
//! Terminal: `inregistrare <secunde> [fisier.wav]` records that long (1..600 s) and saves.
//! Only system programs may record (the kernel refuses installed modules). Tested in QEMU only for now.
//! Inspiration (ideas only): the voice recorders of desktop and phone systems; the WAV layout from the RIFF format.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::{close, create, error_text, open, println, read, write};

cyber_user::entry!(main);
cyber_user::heap!(1024 * 1024);

const RATE: u32 = 48_000;
const FRAME: usize = 4;
const MAX_SECONDS: u64 = 600;
const CHUNK: usize = 64 * 1024;

const W: usize = 460;
const H: usize = 230;
const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const BUTTON: u32 = 0x00_20_70_C0;
const STOP: u32 = 0x00_C0_30_30;
const BAR_BG: u32 = 0x00_D8_DE_E4;
const BAR_ON: u32 = 0x00_2E_9E_4A;
const BAR_HIGH: u32 = 0x00_D0_8A_10;
const WHITE: u32 = 0x00_FF_FF_FF;

static mut PIXELS: [u32; W * H] = [0; W * H];
static mut BUF: [u8; CHUNK] = [0; CHUNK];

fn now_ms() -> u64 {
    cyber_user::mem_info().map_or(0, |m| m.uptime_ms)
}

/// The loudest sample in 16-bit PCM, as a percent of full scale.
fn peak(pcm: &[u8]) -> u32 {
    let m = pcm.chunks_exact(2).map(|b| (i16::from_le_bytes([b[0], b[1]]) as i32).unsigned_abs()).max().unwrap_or(0);
    (m * 100 / 32768).min(100)
}

fn wav_header(data: u32) -> [u8; 44] {
    let mut h = [0u8; 44];
    let put = |h: &mut [u8; 44], at: usize, b: &[u8]| h[at..at + b.len()].copy_from_slice(b);
    put(&mut h, 0, b"RIFF");
    put(&mut h, 4, &(36 + data).to_le_bytes());
    put(&mut h, 8, b"WAVEfmt ");
    put(&mut h, 16, &16u32.to_le_bytes());
    put(&mut h, 20, &1u16.to_le_bytes()); // PCM
    put(&mut h, 22, &2u16.to_le_bytes()); // stereo
    put(&mut h, 24, &RATE.to_le_bytes());
    put(&mut h, 28, &(RATE * FRAME as u32).to_le_bytes());
    put(&mut h, 32, &(FRAME as u16).to_le_bytes());
    put(&mut h, 34, &16u16.to_le_bytes());
    put(&mut h, 36, b"data");
    put(&mut h, 40, &data.to_le_bytes());
    h
}

fn new_file(path: &str) -> Result<i64, String> {
    let r = create(path, false);
    if r < 0 {
        return Err(format!("{}: {}", path, error_text(r)));
    }
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    Ok(fd)
}

fn write_all(fd: i64, mut data: &[u8], path: &str) -> Result<(), String> {
    while !data.is_empty() {
        let n = write(fd as u64, data);
        if n <= 0 {
            return Err(format!("{}: scrierea s-a oprit ({})", path, error_text(n)));
        }
        data = &data[n as usize..];
    }
    Ok(())
}

/// `inregistrari/inregistrare-NNN.wav` on the stick (or the disk), the first number free.
fn next_name() -> Result<String, String> {
    let root = if cyber_user::fs_space("/usb").is_ok() { "/usb" } else { "/disk" };
    let dir = format!("{}/inregistrari", root);
    if cyber_user::stat(&dir) == cyber_user::E_NOT_FOUND {
        let r = create(&dir, true);
        if r < 0 {
            return Err(format!("{}: {}", dir, error_text(r)));
        }
    }
    (1..1000)
        .map(|n| format!("{}/inregistrare-{:03}.wav", dir, n))
        .find(|p| cyber_user::stat(p) == cyber_user::E_NOT_FOUND)
        .ok_or(format!("{}: plin (999 inregistrari)", dir))
}

struct Recording {
    out: String,
    tmp: String,
    fd: i64,
    bytes: u64,
    /// Where the sound ends (`inregistrare <secunde>`): nothing after it is written (P6-509).
    limit: u64,
    started: u64,
    level: u32,
    loudest: u32,
}

impl Recording {
    fn start(out: Option<&str>) -> Result<Recording, String> {
        let out = match out {
            Some(p) => p.to_string(),
            None => next_name()?,
        };
        if cyber_user::stat(&out) != cyber_user::E_NOT_FOUND {
            return Err(format!("{}: exista deja (nu scriu peste)", out));
        }
        let tmp = match out.rsplit_once('/') {
            Some((d, f)) => format!("{}/.{}.tmp", d, f),
            None => format!(".{}.tmp", out),
        };
        let _ = cyber_user::remove(&tmp);
        let fd = new_file(&tmp)?;
        if let Err(e) = cyber_user::audio_record_start() {
            close(fd);
            let _ = cyber_user::remove(&tmp);
            return Err(match e {
                cyber_user::E_NOT_FOUND => String::from("placa de sunet nu are microfon sau intrare de linie (sau e oprita)"),
                cyber_user::E_DENIED => String::from("inregistrarea e doar pentru programele sistemului"),
                e => format!("nu pot porni inregistrarea ({})", error_text(e)),
            });
        }
        println!("inregistrare: pornita, in {}", out);
        Ok(Recording { out, tmp, fd, bytes: 0, limit: u64::MAX, started: now_ms(), level: 0, loudest: 0 })
    }

    /// Takes what the card captured and adds it to the temporary file.
    fn pump(&mut self) -> Result<(), String> {
        // SAFETY: one thread; the only reference to BUF.
        let buf = unsafe { &mut *core::ptr::addr_of_mut!(BUF) };
        loop {
            let room = (self.limit - self.bytes).min(CHUNK as u64) as usize;
            if room == 0 {
                return Ok(());
            }
            let buf = &mut buf[..room];
            let n = cyber_user::audio_record_read(buf).map_err(|e| format!("citirea sunetului: {}", error_text(e)))?;
            if n == 0 {
                return Ok(());
            }
            self.level = peak(&buf[..n]);
            self.loudest = self.loudest.max(self.level);
            write_all(self.fd, &buf[..n], &self.tmp)?;
            self.bytes += n as u64;
            if n < buf.len() {
                return Ok(());
            }
        }
    }

    fn seconds(&self) -> u64 {
        self.bytes / (RATE as u64 * FRAME as u64)
    }

    /// Stops, writes the WAV (header, then the sound copied from the temporary file) and removes the temporary file.
    fn finish(mut self) -> Result<String, String> {
        let last = self.pump();
        let _ = cyber_user::audio_record_stop();
        close(self.fd);
        last?;
        let data = self.bytes.min(u32::MAX as u64 - 36) as u32;
        let fd = new_file(&self.out)?;
        let copy = (|| {
            write_all(fd, &wav_header(data), &self.out)?;
            let src = open(&self.tmp);
            if src < 0 {
                return Err(format!("{}: {}", self.tmp, error_text(src)));
            }
            // SAFETY: one thread; the only reference to BUF.
            let buf = unsafe { &mut *core::ptr::addr_of_mut!(BUF) };
            let mut left = data as usize;
            while left > 0 {
                let n = read(src, &mut buf[..left.min(CHUNK)]);
                if n <= 0 {
                    break;
                }
                write_all(fd, &buf[..n as usize], &self.out)?;
                left -= n as usize;
            }
            close(src);
            Ok(())
        })();
        close(fd);
        let _ = cyber_user::remove(&self.tmp);
        copy?;
        let _ = cyber_user::sync(&self.out);
        let frames = data as u64 / FRAME as u64;
        let ms = frames * 1000 / RATE as u64;
        Ok(format!("salvat {} ({} cadre, {}.{:02} s, nivel maxim {}%)", self.out, frames, ms / 1000, ms % 1000 / 10, self.loudest))
    }
}

fn terminal(seconds: &str, out: Option<&str>) -> i64 {
    let Some(secs) = seconds.parse::<u64>().ok().filter(|s| (1..=MAX_SECONDS).contains(s)) else {
        println!("inregistrare: folosire: inregistrare <secunde 1..600> [fisier.wav]");
        return 1;
    };
    let mut r = match Recording::start(out) {
        Ok(r) => r,
        Err(e) => {
            println!("inregistrare: {}", e);
            return 1;
        }
    };
    // P6-509: the length is counted in sound, not on the clock: a slow disk made the file longer than asked. A card that
    // gives less than real time gets 2 s more, then the file stays shorter.
    r.limit = secs * RATE as u64 * FRAME as u64;
    let end = r.started + secs * 1000 + 2000;
    while r.bytes < r.limit && now_ms() < end {
        cyber_user::sleep_ms(50);
        if let Err(e) = r.pump() {
            println!("inregistrare: {}", e);
            let _ = cyber_user::audio_record_stop();
            return 1;
        }
    }
    match r.finish() {
        Ok(line) => {
            println!("inregistrare: {}", line);
            0
        }
        Err(e) => {
            println!("inregistrare: {}", e);
            1
        }
    }
}

struct App {
    rec: Option<Recording>,
    message: String,
}

impl App {
    fn toggle(&mut self) {
        match self.rec.take() {
            Some(r) => {
                self.message = match r.finish() {
                    Ok(line) => line,
                    Err(e) => format!("NU am salvat: {}", e),
                };
                println!("inregistrare: {}", self.message);
            }
            None => match Recording::start(None) {
                Ok(r) => {
                    self.rec = Some(r);
                    self.message = String::new();
                }
                Err(e) => {
                    println!("inregistrare: {}", e);
                    self.message = e;
                }
            },
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        let (label, color) = if self.rec.is_some() { ("Opreste", STOP) } else { ("Inregistreaza", BUTTON) };
        c.fill(20, 20, 200, 50, color);
        c.text(20 + (200 - label.len() * 12) / 2, 38, label, WHITE, 2);
        let (secs, level) = self.rec.as_ref().map_or((0, 0), |r| (r.seconds(), r.level));
        c.text(250, 30, &format!("{:02}:{:02}", secs / 60, secs % 60), TEXT, 3);
        if self.rec.is_some() {
            c.fill(250, 62, 10, 10, STOP);
            c.text(266, 64, "inregistreaza", STOP, 1);
        }
        c.text(20, 92, "Nivel", DIM, 1);
        c.fill(20, 104, W - 40, 16, BAR_BG);
        let w = (W - 40) * level as usize / 100;
        c.fill(20, 104, w, 16, if level > 85 { BAR_HIGH } else { BAR_ON });
        c.text(20, 140, &self.message, TEXT, 1);
        c.text(20, H - 40, "Spatiu / Enter / clic = porneste sau opreste, Esc = inchide", DIM, 1);
        c.text(20, H - 24, "Fisierele: inregistrari/ pe stick (WAV, 48 kHz, stereo)", DIM, 1);
        win.present_all(c);
    }
}

fn main() -> i64 {
    let mut args = cyber_user::args().skip(1);
    if let Some(secs) = args.next() {
        return terminal(secs, args.next());
    }
    let win = match Window::open("Inregistrare", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("inregistrare: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut app = App { rec: None, message: String::from("Gata de inregistrare.") };
    app.draw(&mut c, &win);
    loop {
        let event = match win.wait_event_for(100) {
            Err(()) => break,
            Ok(e) => e,
        };
        match event {
            Some(Event::Key('\u{1b}')) => break,
            Some(Event::Key(' ' | '\n')) => app.toggle(),
            Some(Event::Click { buttons, .. }) if buttons & 1 != 0 => app.toggle(),
            _ => {}
        }
        if let Some(r) = &mut app.rec {
            if let Err(e) = r.pump() {
                app.message = e;
            }
            if r.seconds() >= MAX_SECONDS {
                app.toggle();
            }
        }
        app.draw(&mut c, &win);
    }
    if app.rec.is_some() {
        app.toggle();
    }
    println!("inregistrare: inchisa");
    0
}
