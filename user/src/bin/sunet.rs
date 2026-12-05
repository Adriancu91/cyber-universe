//! Sound (P6-TUF-24 step 1): the command-line side of the HD Audio driver, for the terminal and the agent.
//! `sunet` = what the card is and where it plays; `sunet porneste` = start the card (on real hardware it stays off until
//! this command; refused while the stick holds a board test); `sunet ton <Hz> <ms> [amplitudine%]` = a pure tone;
//! `sunet volum <0..100>`; `sunet opreste`.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec::Vec;
use cyber_user::{AUDIO_RATE, audio_drain, audio_info, audio_start, audio_stop, audio_volume, audio_write, error_text, println};

cyber_user::entry!(main);
cyber_user::heap!(256 * 1024);

fn text(b: &[u8]) -> &str {
    core::str::from_utf8(b).unwrap_or("?").trim_end()
}

/// sin(x) for any x: reduced to [-pi, pi], then an odd polynomial (Taylor to x^15; error far below one 16-bit step).
fn sin(x: f64) -> f64 {
    const PI: f64 = core::f64::consts::PI;
    let k = ((x / (2.0 * PI)) + if x >= 0.0 { 0.5 } else { -0.5 }) as i64;
    let x = x - k as f64 * 2.0 * PI;
    let x2 = x * x;
    let mut term = x;
    let mut sum = x;
    for n in 1..8 {
        term *= -x2 / ((2 * n) as f64 * (2 * n + 1) as f64);
        sum += term;
    }
    sum
}

/// Plays a tone of `hz` for `ms` at `amp` percent of full scale, with 2 ms soft edges (no clicks).
fn tone(hz: u32, ms: u32, amp: u32) -> Result<usize, i64> {
    let frames = (AUDIO_RATE as u64 * ms as u64 / 1000) as usize;
    let edge = (AUDIO_RATE / 500) as usize;
    let peak = 32767.0 * amp as f64 / 100.0;
    let step = 2.0 * core::f64::consts::PI * hz as f64 / AUDIO_RATE as f64;
    let mut done = 0;
    let mut chunk: Vec<u8> = Vec::with_capacity(4800 * 4);
    let mut i = 0;
    while i < frames {
        chunk.clear();
        let end = (i + 4800).min(frames);
        for n in i..end {
            let ramp = (n.min(frames - 1 - n) as f64 / edge as f64).min(1.0);
            let v = (peak * ramp * sin(step * n as f64)) as i16;
            let b = v.to_le_bytes();
            chunk.extend_from_slice(&[b[0], b[1], b[0], b[1]]);
        }
        done += audio_write(&chunk)?;
        i = end;
    }
    audio_drain()?;
    Ok(done)
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    let mut buf = [0u8; 4096];
    match args.as_slice() {
        [] | ["info"] => {
            let n = audio_info(&mut buf);
            println!("{}", text(&buf[..n]));
            0
        }
        ["porneste"] => match audio_start(&mut buf) {
            Ok(n) => {
                println!("{}", text(&buf[..n]));
                0
            }
            Err((_, n)) => {
                println!("sunet: {}", text(&buf[..n]));
                1
            }
        },
        ["ton", hz, ms, rest @ ..] => {
            let (Ok(hz), Ok(ms)) = (hz.parse::<u32>(), ms.parse::<u32>()) else {
                println!("sunet: scrie tonul asa: sunet ton 440 1000 [50]");
                return 1;
            };
            let amp = rest.first().and_then(|a| a.trim_end_matches('%').parse::<u32>().ok()).unwrap_or(50).min(100);
            if !(20..=20_000).contains(&hz) || ms == 0 || ms > 60_000 {
                println!("sunet: tonul merge intre 20 si 20000 Hz, pana la 60000 ms");
                return 1;
            }
            match tone(hz, ms, amp) {
                Ok(n) => {
                    println!("sunet: ton {} Hz, {} ms, amplitudine {}%: {} octeti cantati", hz, ms, amp, n);
                    0
                }
                Err(e) => {
                    println!("sunet: nu pot canta ({}); placa e pornita? (sunet porneste)", error_text(e));
                    1
                }
            }
        }
        ["volum", v] => match v.trim_end_matches('%').parse::<u8>() {
            Ok(v) if v <= 100 => match audio_volume(v) {
                Ok(()) => {
                    println!("sunet: volum {}%", v);
                    0
                }
                Err(e) => {
                    println!("sunet: {}", error_text(e));
                    1
                }
            },
            _ => {
                println!("sunet: volumul e intre 0 si 100");
                1
            }
        },
        ["opreste"] => {
            let _ = audio_stop();
            println!("sunet: oprit");
            0
        }
        _ => {
            println!("folosire: sunet [info] | sunet porneste | sunet ton <Hz> <ms> [amplitudine%] | sunet volum <0..100> | sunet opreste");
            1
        }
    }
}
