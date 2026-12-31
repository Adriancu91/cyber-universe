//! The measurement of step T0-c: bytes and milliseconds a frame, `CEC3` beside today's `CEC2` (bytes only).
//! `cargo run --release --example masura`

mod ecrane;

use cyber_telecomanda::{Encoder, Move, Screen};
use ecrane::{Desktop, cec2_bytes, photo};
use std::time::Instant;

/// Bytes of `CEC3`, bytes of `CEC2`, encoder ms, decoder ms.
type Row = (usize, usize, f64, f64);

struct Scene {
    enc: Encoder,
    out: Screen,
    old: Vec<u32>,
    rows: Vec<Row>,
}

impl Scene {
    fn new(d: &Desktop) -> Scene {
        let mut s = Scene { enc: Encoder::new(d.w, d.h).unwrap(), out: Screen::new(), old: vec![], rows: vec![] };
        s.step(d.w, d.h, d.show(), &[]);
        s
    }
    fn step(&mut self, w: usize, h: usize, px: Vec<u32>, hints: &[Move]) {
        let mut buf = Vec::new();
        let t = Instant::now();
        let sent = self.enc.frame(&px, w, hints, 0, 0, &mut buf).unwrap();
        let enc = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        if sent.is_some() {
            self.out.apply(&buf).unwrap();
        }
        let dec = t.elapsed().as_secs_f64() * 1e3;
        assert!(self.out.pixels == px, "DIFERA");
        let old = (!self.old.is_empty()).then_some(&self.old[..]);
        self.rows.push((buf.len(), cec2_bytes(old, &px, w, h), enc, dec));
        self.old = px;
    }
    /// Without the first frame, unless `first`.
    fn print(self, name: &str, first: bool) {
        let rows = if first { &self.rows[..1] } else { &self.rows[1..] };
        let n = rows.len();
        let mean = |f: &dyn Fn(&Row) -> f64| rows.iter().map(f).sum::<f64>() / n as f64;
        let mut enc: Vec<f64> = rows.iter().map(|r| r.2).collect();
        enc.sort_by(f64::total_cmp);
        let (a, b) = (mean(&|r| r.0 as f64), mean(&|r| r.1 as f64));
        println!(
            "| {name} | {n} | {a:.0} | {} | {b:.0} | {:.1} | {:.2} | {:.2} | {:.2} |",
            rows.iter().map(|r| r.0).max().unwrap(), b / a, enc[n / 2], enc[n - 1], mean(&|r| r.3)
        );
    }
}

fn main() {
    for (w, h) in [(1280, 720), (1920, 1080)] {
        println!("\n### {w} x {h}\n");
        println!("| Scena | cadre | octeti CEC3 (media) | cel mai mare | octeti CEC2 (media) | de cate ori mai mic | codor ms (median) | codor ms (max) | decodor ms (media) |");
        println!("|---|---|---|---|---|---|---|---|---|");
        for _ in 0..3 { drop(Scene::new(&Desktop::new(w, h))); } // warm
        Scene::new(&Desktop::new(w, h)).print("primul cadru", true);

        let mut d = Desktop::new(w, h);
        let mut s = Scene::new(&d);
        for i in 0..120 {
            d.pointer = (w / 10 + i * w / 160, h / 5 + i * h / 300 + d.rng.below(6));
            s.step(w, h, d.show(), &[]);
        }
        s.print("mouse", false);

        let mut d = Desktop::new(w, h);
        let mut s = Scene::new(&d);
        for i in 0..100 {
            let (x, y) = (8 + i % 60 * 6, d.windows[1].pic.h - 40 + i / 60 * 12);
            let c = char::from(b'a' + (i % 26) as u8).to_string();
            d.windows[1].pic.text(x, y, &c, 0x202020, 1);
            s.step(w, h, d.show(), &[]);
        }
        s.print("o litera scrisa", false);

        let mut d = Desktop::new(w, h);
        let mut s = Scene::new(&d);
        for i in 0..60 {
            d.scroll(1 + i % 3);
            s.step(w, h, d.show(), &[]);
        }
        s.print("text derulat", false);

        for hinted in [true, false] {
            let mut d = Desktop::new(w, h);
            let mut s = Scene::new(&d);
            for i in 0..60 {
                let m = d.drag(2, if i < 30 { -11 } else { 9 }, if i % 20 < 10 { -6 } else { 7 });
                s.step(w, h, d.show(), if hinted { std::slice::from_ref(&m) } else { &[] });
            }
            s.print(if hinted { "fereastra trasa, cu indiciu" } else { "fereastra trasa, fara indiciu" }, false);
        }

        // RO80-1: the editor dragged (with its hint) while the terminal scrolls, in the same frames.
        let mut d = Desktop::new(w, h);
        let mut s = Scene::new(&d);
        for i in 0..60 {
            d.scroll(1 + i % 2);
            let m = d.drag(1, if i % 20 < 10 { 9 } else { -9 }, if i % 10 < 5 { -5 } else { 5 });
            s.step(w, h, d.show(), std::slice::from_ref(&m));
        }
        s.print("fereastra trasa langa text derulat", false);

        let mut d = Desktop::new(w, h);
        let mut s = Scene::new(&d);
        for i in 0..20 {
            let mut px = d.show();
            if i % 2 == 0 {
                let mut m = ecrane::Picture::new(260, 340, 0x283038);
                (0..14).for_each(|l| m.text(16, 12 + l * 23, &ecrane::words(&mut d.rng, 24), 0xE0E8F0, 1));
                for r in 0..340 { px[(h - 372 + r) * w + 4..][..260].copy_from_slice(&m.px[r * 260..][..260]); }
            }
            s.step(w, h, px, &[]);
        }
        s.print("meniu deschis / inchis", false);

        let mut d = Desktop::new(w, h);
        let mut s = Scene::new(&d);
        for _ in 0..10 {
            let p = photo(640, 480, &mut d.rng);
            let mut px = d.show();
            for r in 0..480 { px[(r + 100) * w + 300..][..640].copy_from_slice(&p.px[r * 640..][..640]); }
            s.step(w, h, px, &[]);
        }
        s.print("poza noua, 640 x 480", false);

        let mut d = Desktop::new(w, h);
        let mut s = Scene::new(&d);
        for _ in 0..10 {
            let px = (0..w * h).map(|_| d.rng.next() as u32 & 0xFF_FFFF).collect();
            s.step(w, h, px, &[]);
        }
        s.print("tot ecranul zgomot (cel mai rau)", false);
    }
}
