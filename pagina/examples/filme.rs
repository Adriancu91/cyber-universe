//! Plays films in `<video>` with a page engine that knows no film (so we play them ourselves, `src/filme.rs`) and prints
//! what a page sees: the length and size, then at each moment asked the picture drawn with `drawImage` (a hash of its
//! RGB bytes) and the timestamp of `new VideoFrame(video)`; at the end it plays the film from 0 and says how much sound was
//! given to be heard. `cargo run --release --example filme -- <film.webm> <seconds>...`; `tools/proba_filme.py` checks it
//! against ffmpeg.

use cyber_pagina::arbore::Arbore;
use cyber_pagina::{Limits, Page};

thread_local!(static CLOCK: std::cell::Cell<f64> = const { std::cell::Cell::new(1e6) });

const PAGE: &str = r#"<!doctype html><body><script>
window.onerror = (e) => console.log('greșeală ' + e);
const b = Uint8Array.from(atob(FILE), (c) => c.charCodeAt(0));
const v = document.createElement('video');
document.body.append(v);
const hash = (d) => { let h = 2166136261 >>> 0; for (let i = 0; i < d.length; i++) { if ((i & 3) === 3) continue; h ^= d[i]; h = Math.imul(h, 16777619) >>> 0; } return h.toString(16); };
const once = (what) => new Promise((ok) => v.addEventListener(what, ok, { once: true }));
v.onerror = () => console.log('eroare ' + v.error.code);
v.src = URL.createObjectURL(new Blob([b], { type: 'video/webm' }));
v.onloadedmetadata = async () => {
  console.log('durata ' + v.duration.toFixed(3) + ' ' + v.videoWidth + 'x' + v.videoHeight);
  await (v.readyState >= 2 ? null : once('loadeddata'));
  for (const t of TIMES) {
    v.currentTime = t;
    await once('seeked');
    let line = 'la ' + t;
    if (v.videoWidth > 0) {
      const c = document.createElement('canvas');
      c.width = v.videoWidth; c.height = v.videoHeight;
      const x = c.getContext('2d');
      x.drawImage(v, 0, 0);
      line += ' poza ' + hash(x.getImageData(0, 0, c.width, c.height).data);
      const f = new VideoFrame(v);
      line += ' cadru ' + f.timestamp + ' ' + f.codedWidth + 'x' + f.codedHeight;
      f.close();
    }
    console.log(line);
  }
  v.currentTime = 0;
  await once('seeked');
  v.play();
  await once('ended');
  console.log('gata ' + v.currentTime.toFixed(3));
};
</script>"#;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1) else { return eprintln!("folosire: filme <film.webm> <secunde>...") };
    let file = std::fs::read(path).expect("the film");
    let times: Vec<String> = args[2..].to_vec();
    let b64 = base64(&file);
    let html = PAGE.replace("FILE", &format!("'{b64}'")).replace("TIMES", &format!("[{}]", times.join(",")));
    let work = move || {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/film.html".into();
        tree.world.no_films = true;
        tree.world.all = true;
        tree.world.now_ms = Some(|| CLOCK.get());
        tree.open(&html);
        let mut p = Page::new(tree, Limits { max_steps: 20_000_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        let mut pictures = 0;
        for _ in 0..200_000 {
            let Some(ms) = p.next_timer() else { break };
            CLOCK.set(CLOCK.get() + ms.max(1.0));
            p.run_timer();
            // As the page engine would, at each frame: the pictures that changed.
            for el in p.films_changed() {
                if p.film_picture(el).is_some() {
                    pictures += 1;
                }
            }
        }
        for l in p.page_mut().world.lines.drain(..) {
            println!("{l}");
        }
        for (k, (rate, ch, stops)) in &p.page().world.played {
            let n = ch.first().map_or(0, Vec::len);
            let sum: f64 = ch.iter().flatten().map(|x| (*x as f64) * (*x as f64)).sum();
            println!("sunet {:x} {} canale {} eșantioane la {} Hz ({:.3} s), oprit de {} ori, energie {:.3}", k, ch.len(), n, rate, n as f64 / rate, stops, sum);
        }
        println!("poze date gazdei {pictures}");
    };
    std::thread::Builder::new().stack_size(64 << 20).spawn(work).unwrap().join().unwrap();
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}
