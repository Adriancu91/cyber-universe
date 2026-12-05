//! Power profiles (P6-TUF-31, coada #29 of the TUF lab = idei #12): only the switch and its display. The choice
//! (economic / echilibrat / performanta) is saved in the settings (`putere`), shown in the desktop bar and in Settings;
//! nothing on the machine changes yet: the effect (processor cores, heavy work, the board) waits for the centre's
//! thermal guard. Window: three big buttons with what each profile is meant to do; 1/2/3 or a click chooses and saves,
//! Esc closes. For the terminal and the agent: `putere info`, `putere economic|echilibrat|performanta`.
//! Inspiration (ideas only): the power mode switches of laptops and desktop systems.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use cyber_user::gfx::{Canvas, Event, Window};
use cyber_user::settings::{self, POWER};
use cyber_user::{error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(128 * 1024);

const W: usize = 640;
const H: usize = 380;
const BTN_Y: usize = 70;
const BTN_H: usize = 76;
const GAP: usize = 12;

const BG: u32 = 0x00_F4_F6_F8;
const TEXT: u32 = 0x00_10_18_20;
const DIM: u32 = 0x00_60_70_80;
const OFF: u32 = 0x00_DD_E3_EA;
const COLOURS: [u32; 3] = [0x00_2E_9E_4F, 0x00_20_70_C0, 0x00_C8_6A_1E];
const WHITE: u32 = 0x00_FF_FF_FF;

static mut PIXELS: [u32; W * H] = [0; W * H];

/// The profile now in the settings.
fn current() -> usize {
    let mut buf = [0u8; 1024];
    settings::power(settings::read(&mut buf))
}

/// Saves profile `i` into the settings (every other setting kept). Returns where it was saved.
fn choose(i: usize) -> Result<&'static str, i64> {
    let mut old = [0u8; 1024];
    let text = settings::read(&mut old);
    let base = if text.is_empty() { "# Setarile Cyber Universe\n" } else { text };
    let mut out = [0u8; 1100];
    let n = settings::with(base, "putere", POWER[i].0, &mut out).ok_or(-1i64)?;
    let r = settings::save(&out[..n]);
    if let Ok(path) = r {
        println!("putere: profil {} salvat in {} (doar alegerea; nimic nu se schimba inca pe calculator)", POWER[i].0, path);
    }
    r
}

fn draw(c: &mut Canvas, win: &Window, now: usize, status: &str) {
    c.fill(0, 0, W, H, BG);
    c.text(16, 12, "Profil de putere", TEXT, 2);
    c.text(16, 40, "Doar alegerea: efectul pe calculator vine dupa paza termica.", DIM, 1);
    for (i, (_, name, what)) in POWER.iter().enumerate() {
        let y = BTN_Y + i * (BTN_H + GAP);
        let on = i == now;
        c.fill(16, y, W - 32, BTN_H, if on { COLOURS[i] } else { OFF });
        c.text(32, y + 14, &format!("{} {}", i + 1, name), if on { WHITE } else { TEXT }, 3);
        c.text(32, y + 50, what, if on { WHITE } else { DIM }, 1);
        if on {
            c.text(W - 32 - 7 * 12, y + 18, "ales", WHITE, 2);
        }
    }
    c.text(16, H - 18, status, DIM, 1);
    win.present_all(c);
}

fn main() -> i64 {
    match cyber_user::args().nth(1) {
        Some("info") => {
            let now = current();
            println!("putere: profil {}{}", POWER[now].0, if now == settings::POWER_DEFAULT { " (implicit)" } else { "" });
            for (key, name, what) in POWER {
                println!("putere:   {} ({}): {}", name, key, what);
            }
            println!("putere: doar alegerea; nimic nu se schimba inca pe calculator");
            return 0;
        }
        Some(p) => {
            let Some(i) = POWER.iter().position(|x| x.0 == p) else {
                println!("folosire: putere | putere info | putere economic|echilibrat|performanta");
                return 2;
            };
            return match choose(i) {
                Ok(_) => 0,
                Err(e) => {
                    println!("putere: nu pot salva: {}", error_text(e));
                    1
                }
            };
        }
        None => {}
    }
    let win = match Window::open("Profil de putere", W, H) {
        Ok(w) => w,
        Err(e) => {
            println!("putere: nu pot deschide fereastra ({})", error_text(e));
            return 1;
        }
    };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    let mut now = current();
    let mut status = String::from("1/2/3 sau clic: alege si salveaza   Esc: inchide");
    draw(&mut c, &win, now, &status);
    while let Some(e) = win.wait_event() {
        let pick = match e {
            Event::Key('\u{1b}') => break,
            Event::Key(k @ '1'..='3') => Some(k as usize - '1' as usize),
            Event::Click { y, buttons, .. } if buttons & 1 != 0 && y >= BTN_Y => {
                Some((y - BTN_Y) / (BTN_H + GAP)).filter(|&i| i < POWER.len())
            }
            _ => None,
        };
        if let Some(i) = pick {
            status = match choose(i) {
                Ok(path) => {
                    now = i;
                    format!("salvat in {}", path)
                }
                Err(e) => format!("nu pot salva: {}", error_text(e)),
            };
        }
        draw(&mut c, &win, now, &status);
    }
    0
}
