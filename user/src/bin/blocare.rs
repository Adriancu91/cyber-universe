//! `blocare` (P6-TUF-56, coada #54 of the TUF lab): locks the screen now. The vault closes too; typing its password
//! on the lock screen opens both again. `blocare dupa <minute>` locks by itself after that many idle minutes
//! (0 = never; saved as `blocare_dupa` in the settings, applied at once). Without a vault there is nothing that
//! could unlock the screen, so it refuses and says how to make one (in a small window when run from the menu).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use cyber_user::gfx::{Canvas, Window};
use cyber_user::{error_text, println, settings};

cyber_user::entry!(main);
cyber_user::heap!(128 * 1024);

const W: usize = 460;
const H: usize = 90;
static mut PIXELS: [u32; W * H] = [0; W * H];

/// Shows `text` in a small window until Esc, a click or 8 seconds.
fn notice(text: &str) {
    let Ok(win) = Window::open("Blocare", W, H) else { return };
    // SAFETY: one thread; the only reference to PIXELS.
    let mut c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
    c.fill(0, 0, W, H, 0x00_F4_F6_F8);
    for (i, line) in text.lines().enumerate() {
        c.text(12, 14 + i * 16, line, 0x00_10_18_20, 1);
    }
    c.text(12, H - 18, "Esc = inchide", 0x00_60_70_80, 1);
    win.present_all(&mut c);
    for _ in 0..8 {
        match win.wait_event_for(1000) {
            Ok(None) => continue,
            _ => break,
        }
    }
}

fn after(arg: Option<&str>) -> i64 {
    let Some(m) = arg.and_then(|a| a.parse::<u64>().ok()).filter(|m| *m <= 24 * 60) else {
        println!("folosire: blocare dupa <minute> (0 = niciodata; acum {})", cyber_user::lock::idle_minutes());
        return 2;
    };
    let mut old = [0u8; 2048];
    let text = settings::read(&mut old);
    let base = if text.is_empty() { "# Setarile Cyber Universe\n" } else { text };
    let mut out = [0u8; 2200];
    let value = format!("{}", m);
    let Some(n) = settings::with(base, "blocare_dupa", &value, &mut out) else {
        println!("blocare: setarile sunt prea mari");
        return 1;
    };
    cyber_user::lock::set_idle_minutes(m);
    match settings::save(&out[..n]) {
        Ok(path) if m == 0 => println!("blocare: automata oprita (salvat in {})", path),
        Ok(path) => println!("blocare: ecranul se blocheaza singur dupa {} min fara folosire (salvat in {})", m, path),
        Err(e) => println!("blocare: aplicat acum, dar nu s-a salvat: {}", error_text(e)),
    }
    0
}

fn main() -> i64 {
    let mut args = cyber_user::args().skip(1);
    match args.next() {
        Some("dupa") => return after(args.next()),
        Some(other) => {
            println!("blocare: necunoscut: {} (blocare | blocare dupa <minute>)", other);
            return 2;
        }
        None => {}
    }
    match cyber_user::lock::now() {
        0 => {
            println!("blocare: ecran blocat (seiful s-a inchis; parola seifului le deschide pe amandoua)");
            0
        }
        cyber_user::E_NOT_FOUND => {
            println!("blocare: nu exista seif; parola lui deblocheaza ecranul (fa unul cu: seif fereastra)");
            notice("Ecranul se deblocheaza cu parola seifului, dar nu ai inca un seif.\nDeschide \"Seif\" din lansator ca sa-ti faci unul, apoi incearca din nou.");
            1
        }
        e => {
            println!("blocare: nu pot bloca: {}", error_text(e));
            1
        }
    }
}
