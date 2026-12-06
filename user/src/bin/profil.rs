//! Profil (P6-TUF-74, coada #73 of the TUF lab): the user's profile — name, picture, colour and two preferences
//! (greeting on the desktop; name and colour shown in the live panel). Kept in the settings file; the picture is cut to
//! a square, made 96 x 96 and saved as `profil.bmp` next to the settings. The desktop shows it by the greeting.
//!   profil                       the window: Up/Down choose a row, typing changes the name, Enter changes the others,
//!                                Ctrl+S or the button saves, Esc closes
//!   profil arata                 the profile
//!   profil nume <text...>        profil poza <cale>|initiale     profil culoare <albastru|verde|...>
//!   profil salut da|nu           profil panou da|nu              (each saves at once)
//! Inspiration (ideas only): the account picture and name of desktop systems.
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
mod poze;
#[path = "../profil.rs"]
mod profil;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};
use cyber_user::{error_text, println};
use profil::{COLOURS, Profile, SIDE};

cyber_user::entry!(main);
cyber_user::heap_mare!(8 * 1024 * 1024);

const W: usize = 640;
const H: usize = 400;
const AV: usize = 128;
const RX: usize = 190;
const ROW_Y: usize = 64;
const ROW_H: usize = 46;
const ROWS: usize = 5;
const SAVE: (usize, usize, usize, usize) = (W - 170, H - 56, 150, 34);

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const PICK: u32 = 0x00_C8_DC_F0;
const BUTTON: u32 = 0x00_20_70_C0;
const WHITE: u32 = 0x00_FF_FF_FF;

static mut PIXELS: [u32; W * H] = [0; W * H];

/// The pictures that can be chosen: the photo folders first, then the stick and the disk themselves.
fn pictures() -> Vec<String> {
    let mut out = Vec::new();
    for d in ["/usb/poze", "/disk/poze", "/usb", "/disk"] {
        for n in poze::pictures_in(d) {
            out.push(format!("{}/{}", d, n));
        }
    }
    out
}

/// The 96 x 96 square of a picture file.
fn square_of(path: &str) -> Result<Vec<u32>, String> {
    let data = poze::read_file(path)?;
    let pic = poze::decode(&data)?;
    Ok(profil::square(pic.width, pic.height, &pic.pixels))
}

/// Saves the profile and its picture (or removes the picture for the initials); the text for the status line.
fn save(p: &Profile, pic: Option<&[u32]>) -> Result<String, String> {
    let path = p.save().map_err(|e| format!("nu pot salva setarile: {}", error_text(e)))?;
    match pic {
        Some(px) => {
            let at = profil::save_picture(path, px).map_err(|e| format!("nu pot salva poza: {}", error_text(e)))?;
            Ok(format!("salvat in {} (poza {})", path, at))
        }
        None => {
            profil::remove_picture();
            Ok(format!("salvat in {} (initialele)", path))
        }
    }
}

fn yes_no(v: bool) -> &'static str {
    if v { "da" } else { "nu" }
}

fn show(p: &Profile) {
    println!("profil: nume \"{}\" (initiale {})", p.name, profil::initials(&p.name));
    println!("profil: poza {}", if p.picture.is_empty() { "initialele" } else { &p.picture });
    println!("profil: culoare {}; salut pe desktop {}; nume in panou {}", COLOURS[p.colour].0, yes_no(p.greet), yes_no(p.panel));
}

fn command(args: &[&str]) -> i64 {
    let mut p = Profile::read();
    let mut pic = profil::load_picture();
    match args {
        ["arata"] => {
            show(&p);
            return 0;
        }
        ["nume", words @ ..] if !words.is_empty() => p.name = words.join(" "),
        ["poza", "initiale"] => {
            p.picture.clear();
            pic = None;
        }
        ["poza", path] => match square_of(path) {
            Ok(px) => {
                p.picture = String::from(*path);
                pic = Some(px);
            }
            Err(e) => {
                println!("profil: {}", e);
                return 1;
            }
        },
        ["culoare", c] => match COLOURS.iter().position(|(n, _)| n == c) {
            Some(i) => p.colour = i,
            None => {
                println!("profil: culori: {}", COLOURS.iter().map(|c| c.0).collect::<Vec<_>>().join(", "));
                return 2;
            }
        },
        ["salut", v @ ("da" | "nu")] => p.greet = *v == "da",
        ["panou", v @ ("da" | "nu")] => p.panel = *v == "da",
        _ => {
            println!("folosire: profil | profil arata | profil nume <text> | profil poza <cale>|initiale | profil culoare <nume> | profil salut da|nu | profil panou da|nu");
            return 2;
        }
    }
    match save(&p, pic.as_deref()) {
        Ok(t) => {
            println!("profil: {}", t);
            show(&p);
            0
        }
        Err(e) => {
            println!("profil: {}", e);
            1
        }
    }
}

struct View {
    p: Profile,
    pic: Option<Vec<u32>>,
    row: usize,
    choices: Vec<String>,
    status: String,
}

impl View {
    fn value(&self, row: usize) -> String {
        match row {
            0 => format!("{}{}", self.p.name, if self.row == 0 { "_" } else { "" }),
            1 => String::from(if self.p.picture.is_empty() { "initialele" } else { self.p.picture.as_str() }),
            2 => String::from(COLOURS[self.p.colour].0),
            3 => String::from(yes_no(self.p.greet)),
            _ => String::from(yes_no(self.p.panel)),
        }
    }

    fn draw(&self, c: &mut Canvas, win: &Window) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 12, "Profilul tau", TEXT, 2);
        c.text(16, 38, "Numele si poza apar pe desktop; numele si culoarea, in panoul live (daca vrei).", DIM, 1);
        profil::draw(c, 30, ROW_Y + 10, AV, &self.p, self.pic.as_deref(), BG);
        const LABELS: [&str; ROWS] = ["Nume", "Poza", "Culoare", "Salut pe desktop", "Nume in panou"];
        const HINTS: [&str; ROWS] = ["scrie; Backspace sterge", "Enter: urmatoarea poza din poze/", "Enter: alta culoare", "Enter: da / nu", "Enter: da / nu"];
        for (i, label) in LABELS.iter().enumerate() {
            let y = ROW_Y + i * ROW_H;
            if i == self.row {
                c.fill(RX - 8, y - 4, W - RX - 8, ROW_H - 6, PICK);
            }
            c.text(RX, y, label, DIM, 1);
            let mut v = self.value(i);
            if v.len() > 34 {
                v = format!("...{}", &v[v.len() - 31..]);
            }
            c.text(RX, y + 14, &v, TEXT, 2);
            c.text(W - 16 - HINTS[i].len() * 6, y, HINTS[i], DIM, 1);
        }
        let (x, y, w, h) = SAVE;
        c.fill(x, y, w, h, BUTTON);
        c.text(x + 22, y + 9, "Salveaza", WHITE, 2);
        c.text(16, H - 18, &self.status, DIM, 1);
        win.present_all(c);
    }

    /// Enter on the current row.
    fn act(&mut self) {
        match self.row {
            1 => {
                if self.choices.is_empty() {
                    self.status = String::from("nicio poza in /usb/poze, /disk/poze, /usb sau /disk");
                    return;
                }
                // initials -> the first picture -> ... -> the last -> initials.
                let next = match self.choices.iter().position(|c| *c == self.p.picture) {
                    None if self.p.picture.is_empty() => Some(0),
                    None => Some(0),
                    Some(i) if i + 1 < self.choices.len() => Some(i + 1),
                    Some(_) => None,
                };
                match next {
                    Some(i) => match square_of(&self.choices[i]) {
                        Ok(px) => {
                            self.p.picture = self.choices[i].clone();
                            self.pic = Some(px);
                            self.status = format!("poza {} (nesalvata)", self.p.picture);
                        }
                        Err(e) => {
                            self.p.picture = self.choices[i].clone();
                            self.status = format!("nu pot citi poza: {}", e);
                        }
                    },
                    None => {
                        self.p.picture.clear();
                        self.pic = None;
                        self.status = String::from("initialele (nesalvat)");
                    }
                }
            }
            2 => self.p.colour = (self.p.colour + 1) % COLOURS.len(),
            3 => self.p.greet = !self.p.greet,
            4 => self.p.panel = !self.p.panel,
            _ => self.row = 1,
        }
    }

    fn save(&mut self) {
        let pic = if self.p.picture.is_empty() { None } else { self.pic.as_deref() };
        self.status = match save(&self.p, pic) {
            Ok(t) => {
                println!("profil: {}", t);
                t
            }
            Err(e) => e,
        };
    }
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if !args.is_empty() {
        return command(&args);
    }
    let win = match Window::open("Profil", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("profil: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let p = Profile::read();
    let pic = if p.picture.is_empty() { None } else { profil::load_picture() };
    let mut v = View { p, pic, row: 0, choices: pictures(), status: String::from("Sus/Jos: randul   Enter: schimba   Ctrl+S: salveaza   Esc: inchide") };
    println!("profil: fereastra, {} poze de ales", v.choices.len());
    v.draw(&mut c, &win);
    while let Some(e) = win.wait_event() {
        match e {
            Event::Key('\u{1b}') => break,
            Event::Ctrl('s') => v.save(),
            Event::Key(KEY_UP) => v.row = v.row.saturating_sub(1),
            Event::Key(KEY_DOWN) => v.row = (v.row + 1).min(ROWS - 1),
            Event::Key('\n') => v.act(),
            Event::Key('\u{8}') if v.row == 0 => {
                v.p.name.pop();
            }
            Event::Key(k) if v.row == 0 && !k.is_control() && (k as u32) < 0xF700 && v.p.name.chars().count() < 32 => v.p.name.push(k),
            Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                let (bx, by, bw, bh) = SAVE;
                if x >= bx && x < bx + bw && y >= by && y < by + bh {
                    v.save();
                } else if x >= RX - 8 && y + 4 >= ROW_Y && (y + 4 - ROW_Y) / ROW_H < ROWS {
                    let r = (y + 4 - ROW_Y) / ROW_H;
                    if r == v.row {
                        v.act();
                    }
                    v.row = r;
                }
            }
            _ => {}
        }
        v.draw(&mut c, &win);
    }
    let _ = SIDE;
    0
}
