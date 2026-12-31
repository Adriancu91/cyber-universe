//! The screen comes back to the byte, whatever the hints and the budget; broken frames are refused, never a panic.

#[path = "../examples/ecrane/mod.rs"]
mod ecrane;

use cyber_telecomanda::{Encoder, Error, Move, Screen, screen_hash};
use ecrane::{Desktop, Rng, photo};

struct Pair {
    enc: Encoder,
    out: Screen,
    buf: Vec<u8>,
    w: usize,
    h: usize,
}

impl Pair {
    fn new(w: usize, h: usize) -> Pair {
        Pair { enc: Encoder::new(w, h).unwrap(), out: Screen::new(), buf: Vec::new(), w, h }
    }
    fn step(&mut self, px: &[u32], hints: &[Move]) {
        if self.enc.frame(px, self.w, hints, 7, 0, &mut self.buf).unwrap().is_some() {
            assert_eq!(self.out.apply(&self.buf).unwrap().input, 7);
        }
        assert!(self.out.pixels == px, "ecranul refacut difera");
        assert_eq!(self.out.hash(), screen_hash(px, self.w, self.h));
    }
}

#[test]
fn a_day_on_the_desktop() {
    for (w, h) in [(1280, 720), (1920, 1080), (1366, 768)] {
        let mut d = Desktop::new(w, h);
        let mut p = Pair::new(w, h);
        p.step(&d.show(), &[]);
        for i in 0..60 {
            let mut hints = vec![];
            match i % 4 {
                0 => d.scroll(1 + i % 3),
                1 => hints.push(d.drag(i % 3, 17, -9)),
                2 => d.pointer = (d.rng.below(w), d.rng.below(h)),
                _ => {
                    let pic = photo(200, 150, &mut d.rng);
                    let at = d.windows[1].pic.w * 40 + 10;
                    for r in 0..150 {
                        let w1 = d.windows[1].pic.w;
                        d.windows[1].pic.px[at + r * w1..][..200].copy_from_slice(&pic.px[r * 200..][..200]);
                    }
                }
            }
            p.step(&d.show(), &hints);
        }
    }
}

/// Scrolled text goes as a move, with letters drawn once and twice as large, up and down.
#[test]
fn scrolled_text_is_found() {
    let (w, h) = (1280, 720);
    let mut d = Desktop::new(w, h);
    let (before, _) = (d.show(), d.scroll(2));
    let after = d.show();
    for (a, b) in [(&before, &after), (&after, &before)] {
        let mut p = Pair::new(w, h);
        p.step(a, &[]);
        let s = p.enc.frame(b, w, &[], 0, 0, &mut p.buf).unwrap().unwrap();
        p.out.apply(&p.buf).unwrap();
        assert!(p.out.pixels == *b);
        assert!(s.moves > 0 && s.bytes < 12_000, "derularea nu e gasita: {s:?}");
    }
}

#[test]
fn random_pictures_and_lying_hints() {
    let mut r = Rng(99);
    for _ in 0..200 {
        let (w, h) = (1 + r.below(300), 1 + r.below(200));
        let mut p = Pair::new(w, h);
        let colors = 1 + r.below(40);
        let mut px = vec![0u32; w * h];
        for _ in 0..6 {
            for _ in 0..r.below(8) {
                let (x, y) = (r.below(w), r.below(h));
                let (bw, bh, noise) = (1 + r.below(w - x), 1 + r.below(h - y), r.below(3) == 0);
                let c = (r.below(colors) as u32).wrapping_mul(0x31415);
                for yy in y..y + bh {
                    for xx in x..x + bw {
                        px[yy * w + xx] = if noise { r.next() as u32 & 0xFF_FFFF } else { c & 0xFF_FFFF };
                    }
                }
            }
            let hints: Vec<Move> = (0..r.below(20)).map(|_| Move {
                sx: r.below(320) as u16, sy: r.below(220) as u16, dx: r.below(320) as u16, dy: r.below(220) as u16,
                w: r.below(200) as u16, h: r.below(150) as u16,
            }).collect();
            p.step(&px, &hints);
        }
    }
}

#[test]
fn the_budget_cuts_and_everything_still_arrives() {
    let (w, h) = (1280, 720);
    let mut d = Desktop::new(w, h);
    let mut p = Pair::new(w, h);
    let mut frames = 0;
    for turn in 0..5 {
        d.scroll(2);
        d.pointer = (100 * turn, 50 * turn);
        let mut px = d.show();
        // A new picture in the middle: far past the budget, whatever moved.
        let pic = photo(300, 200, &mut d.rng);
        for r in 0..200 {
            px[(r + 200) * w + 400..][..300].copy_from_slice(&pic.px[r * 300..][..300]);
        }
        while let Some(s) = p.enc.frame(&px, w, &[], 0, 8 << 10, &mut p.buf).unwrap() {
            // At most one tile past the budget.
            assert!(s.bytes < (8 << 10) + 64 * 64 * 3 + 7);
            assert_eq!(p.out.apply(&p.buf).unwrap().more, s.more);
            assert_eq!(p.enc.sent(), (p.enc.number(), p.out.hash()));
            frames += 1;
            if !s.more {
                break;
            }
        }
        assert!(p.out.pixels == px);
    }
    assert!(frames > 10);
}

#[test]
fn a_picture_that_never_rests_starves_no_tile() {
    let (w, h) = (640, 384);
    let mut r = Rng(5);
    let mut p = Pair::new(w, h);
    let mut seen = vec![false; w * h];
    for _ in 0..40 {
        let px: Vec<u32> = (0..w * h).map(|_| r.next() as u32 & 0xFF_FFFF | 1).collect();
        p.enc.frame(&px, w, &[], 0, 32 << 10, &mut p.buf).unwrap().unwrap();
        p.out.apply(&p.buf).unwrap();
        p.out.pixels.iter().zip(&mut seen).for_each(|(c, s)| *s |= *c != 0);
    }
    assert!(seen.iter().all(|s| *s), "o placa n-a mai ajuns la rand");
}

/// T4: with a small budget, what is around the place looked at comes in the first frame; and even when everything changes
/// all the time and the user looks at the same place all the time, no other tile starves.
#[test]
fn the_place_looked_at_comes_first_and_starves_nobody() {
    let (w, h) = (1280, 720);
    let mut rng = Rng(5);
    let mut noise = |px: &mut [u32], from: usize| px[from..].iter_mut().for_each(|p| *p = rng.next() as u32 & 0xFF_FFFF);
    let mut p = Pair::new(w, h);
    let mut px = vec![0x182838u32; w * h];
    p.step(&px, &[]);
    for (x, y) in [(0, 0), (700, 400), (1279, 719), (5, 700)] {
        noise(&mut px, 0);
        p.enc.look_at(x, y);
        p.enc.frame(&px, w, &[], 0, 8192, &mut p.buf).unwrap();
        p.out.apply(&p.buf).unwrap();
        let (tx, ty) = (x / 64 * 64, y / 64 * 64);
        assert!((ty..h.min(ty + 64)).all(|r| p.out.pixels[r * w + tx..][..64.min(w - tx)] == px[r * w + tx..][..64.min(w - tx)]));
        p.enc.frame(&px, w, &[], 0, 0, &mut p.buf).unwrap();
        p.out.apply(&p.buf).unwrap();
    }
    let before = p.out.pixels.clone();
    for _ in 0..2 * 20 * 12 + 2 {
        noise(&mut px, 0);
        p.enc.look_at(700, 400);
        p.enc.frame(&px, w, &[], 0, 1, &mut p.buf).unwrap();
        p.out.apply(&p.buf).unwrap();
    }
    for ty in (0..h).step_by(64) {
        for tx in (0..w).step_by(64) {
            assert!(before[ty * w + tx..][..8] != p.out.pixels[ty * w + tx..][..8], "placa {tx} {ty} a ramas in urma");
        }
    }
}

#[test]
fn a_lost_frame_asks_for_a_whole_one() {
    let (w, h) = (200, 100);
    let mut p = Pair::new(w, h);
    let mut px = vec![5; w * h];
    p.step(&px, &[]);
    px[0] = 9;
    p.enc.frame(&px, w, &[], 0, 0, &mut p.buf).unwrap(); // lost
    px[1] = 9;
    p.enc.frame(&px, w, &[], 0, 0, &mut p.buf).unwrap();
    assert_eq!(p.out.apply(&p.buf), Err(Error::Order));
    p.enc.reset();
    p.step(&px, &[]);
    assert_eq!(p.enc.frame(&px, w, &[], 0, 0, &mut p.buf), Ok(None));
}

#[test]
fn broken_frames_never_panic() {
    let (w, h) = (320, 200);
    let mut r = Rng(3);
    let d = Desktop::new(640, 400);
    let big = d.show();
    let px: Vec<u32> = (0..h).flat_map(|y| big[(y + 60) * 640 + 30..][..w].to_vec()).collect();
    let mut p = Pair::new(w, h);
    p.enc.frame(&px, w, &[], 0, 0, &mut p.buf).unwrap();
    let good = p.buf.clone();
    let mut refused = 0;
    for n in 0..good.len() {
        assert!(Screen::new().apply(&good[..n]).is_err(), "cadru taiat primit");
    }
    for _ in 0..20_000 {
        let mut b = good.clone();
        for _ in 0..1 + r.below(4) {
            // Not the size: a big one is allowed, and only makes the test slow.
            let at = r.below(b.len());
            if !(12..16).contains(&at) {
                b[at] = r.next() as u8;
            }
        }
        refused += Screen::new().apply(&b).is_err() as u32;
    }
    assert!(refused > 1000);
}

/// The examples of `PROTOCOL.md` 3.5: if this fails, the document must change too.
#[test]
fn the_examples_in_the_document() {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ");
    let (w, h) = (128, 64);
    let mut e = Encoder::new(w, h).unwrap();
    let mut out = Vec::new();
    let mut px = vec![0x182838; w * h];
    e.frame(&px, w, &[], 0, 0, &mut out).unwrap();
    let a = hex(&out);
    for x in 70..74 {
        px[10 * w + x] = 0xFFFFFF;
    }
    px[11 * w + 70] = 0xFFFFFF;
    e.frame(&px, w, &[], 41, 0, &mut out).unwrap();
    let b = hex(&out);
    let mut moved = vec![0x182838; w * h];
    for x in 20..24 {
        moved[30 * w + x] = 0xFFFFFF;
    }
    moved[31 * w + 20] = 0xFFFFFF;
    let hint = [Move { sx: 70, sy: 10, dx: 20, dy: 30, w: 4, h: 2 }];
    e.frame(&moved, w, &hint, 42, 0, &mut out).unwrap();
    let c = hex(&out);
    let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../PROTOCOL.md")).unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
    println!("A: {a}\nB: {b}\nC: {c}");
    for (name, x) in [("A", a), ("B", b), ("C", c)] {
        assert!(doc.contains(&x), "exemplul {name} nu e in PROTOCOL.md: {x}");
    }
}

/// RO80-1: a window dragged while the terminal scrolls in the same frame: the scroll is still found, after the hint.
#[test]
fn scroll_is_found_next_to_a_dragged_window() {
    for (w, h) in [(1280, 720), (1920, 1080)] {
        let mut d = Desktop::new(w, h);
        let mut p = Pair::new(w, h);
        p.step(&d.show(), &[]);
        let mut most = 0;
        for i in 0..20 {
            d.scroll(1 + i % 2);
            // The pointer goes with the window, as when a person drags it.
            let hints = [if i % 4 < 2 { d.drag(1, 17, -9) } else { d.drag(1, -15, 11) }];
            let px = d.show();
            let s = p.enc.frame(&px, w, &hints, 7, 0, &mut p.buf).unwrap().unwrap();
            p.out.apply(&p.buf).unwrap();
            assert!(p.out.pixels == px, "ecranul refacut difera");
            assert_eq!(p.enc.sent(), (p.enc.number(), p.out.hash()));
            assert!(s.moves > 1, "derularea nu e cautata dupa mutare: {s:?}");
            most = most.max(s.bytes);
        }
        assert!(most < 12_000, "{w} x {h}: cel mai mare cadru {most} octeti");
    }
}
