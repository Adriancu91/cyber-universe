//! Films and sounds: pages that check themselves (`tests/media/`), files whose length is read, and broken files.

use cyber_pagina::arbore::Arbore;
use cyber_pagina::media::{self, Feed, Piece};
use cyber_pagina::{Limits, Page};

thread_local!(static CLOCK: std::cell::Cell<f64> = const { std::cell::Cell::new(1e6) });

fn run(html: &str) -> Vec<String> {
    let html = html.to_string();
    let work = move || {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/film.html".into();
        tree.world.all = true;
        tree.world.now_ms = Some(|| CLOCK.get());
        tree.open(&html);
        let mut p = Page::new(tree, Limits { max_steps: 2_000_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        for _ in 0..3000 {
            let Some(ms) = p.next_timer() else { break };
            CLOCK.set(CLOCK.get() + ms);
            p.run_timer();
        }
        p.page_mut().world.lines.drain(..).collect()
    };
    std::thread::Builder::new().stack_size(16 << 20).spawn(work).unwrap().join().unwrap()
}

#[test]
fn jpeg_and_the_site_folder() {
    assert_eq!(run(include_str!("media/fisiere.html")), ["ok 19"]);
}

#[test]
fn recording_a_canvas() {
    assert_eq!(run(include_str!("media/inregistrare.html")), ["ok 15"]);
}

#[test]
fn recording_with_sound() {
    assert_eq!(run(include_str!("media/inregistrare-sunet.html")), ["ok 10"]);
}

#[test]
fn decoding_opus() {
    // An Ogg Opus file made by our encoder: one second of 440 Hz in the left channel, 880 Hz in the right.
    let mut enc = cyber_media::opus::Encoder::new(2, 96_000).unwrap();
    let mut packets = Vec::new();
    for f in 0..51 {
        let pcm: Vec<f32> = (0..960 * 2)
            .map(|i| {
                let t = (f * 960 + i / 2) as f32 / 48_000.0;
                let hz = if i % 2 == 0 { 440.0 } else { 880.0 };
                if f < 50 { 0.4 * (2.0 * std::f32::consts::PI * hz * t).sin() } else { 0.0 }
            })
            .collect();
        packets.push(enc.encode(&pcm));
    }
    let file = cyber_media::opus::ogg_file(2, &packets, 960 - 120);
    let s = cyber_media::decode(&file, cyber_media::Limit::default()).expect("our own Opus is read");
    assert_eq!((s.rate, s.channels(), s.frames()), (48_000, 2, 48_000));
    let b64: String = {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        file.chunks(3)
            .flat_map(|c| {
                let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
                (0..4).map(move |k| if k <= c.len() { A[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' })
            })
            .collect()
    };
    let page = format!(
        "<!doctype html><script>(async () => {{ let ok = 0; try {{ const b = Uint8Array.fromBase64('{b64}'); \
         const s = await new OfflineAudioContext(2, 48000, 48000).decodeAudioData(b.buffer); \
         const hz = (d) => {{ let n = 0; for (let i = 1; i < d.length; i++) if (d[i - 1] < 0 && d[i] >= 0) n++; return n / s.duration; }}; \
         if (s.length === 48000 && s.numberOfChannels === 2) ok++; else console.log('FAILED: ' + s.length); \
         if (Math.abs(hz(s.getChannelData(0)) - 440) < 5 && Math.abs(hz(s.getChannelData(1)) - 880) < 5) ok++; else console.log('FAILED: ' + hz(s.getChannelData(0))); \
         }} catch (e) {{ console.log('FAILED with ' + e); }} console.log('ok ' + ok); }})();</script>"
    );
    assert_eq!(run(&page), ["ok 2"]);
}

#[test]
fn films_and_subtitles() {
    assert_eq!(run(include_str!("media/film.html")), ["ok 16"]);
}

#[test]
fn sounds_made_by_scripts() {
    assert_eq!(run(include_str!("media/sunet.html")), ["ok 9"]);
}

fn head(id: &[u8], body: Vec<u8>) -> Vec<u8> {
    let mut v = id.to_vec();
    v.push(0x40 | (body.len() >> 8) as u8);
    v.push(body.len() as u8);
    v.extend(body);
    v
}
/// A WebM with one picture track: 4 clusters of 5 frames, 40 ms apart.
fn webm() -> Vec<u8> {
    let mut track = head(&[0xD7], vec![1]);
    track.extend(head(&[0x83], vec![1]));
    track.extend(head(&[0x86], b"V_VP9".to_vec()));
    track.extend(head(&[0xE0], [head(&[0xB0], vec![64]), head(&[0xBA], vec![48])].concat()));
    let mut inside = head(&[0x15, 0x49, 0xA9, 0x66], head(&[0x44, 0x89], 800f64.to_be_bytes().to_vec()));
    inside.extend(head(&[0x16, 0x54, 0xAE, 0x6B], head(&[0xAE], track)));
    for c in 0..4u32 {
        let mut cluster = head(&[0xE7], vec![(c * 200 >> 8) as u8, (c * 200) as u8]);
        for f in 0..5u8 {
            cluster.extend(head(&[0xA3], vec![0x81, 0, f * 40, if f == 0 { 0x80 } else { 0 }, 7, 7, 7]));
        }
        inside.extend(head(&[0x1F, 0x43, 0xB6, 0x75], cluster));
    }
    [head(&[0x1A, 0x45, 0xDF, 0xA3], vec![]), head(&[0x18, 0x53, 0x80, 0x67], inside)].concat()
}

#[test]
fn lengths_and_pieces() {
    let b = webm();
    let m = media::read(&b).expect("a film");
    assert_eq!((m.duration, m.width, m.height, m.video, m.audio), (0.8, 64, 48, true, false));
    // However it is cut, the same frames come out.
    for cut in [1, 3, 50, b.len()] {
        let mut f = Feed::new("video/webm").unwrap();
        let mut all = Vec::new();
        for x in b.chunks(cut) {
            let (l, ok) = f.push(x);
            assert!(ok);
            all.extend(l);
        }
        let frames: Vec<_> = all.iter().flat_map(|p| if let Piece::Frames(1, l) = p { l.clone() } else { vec![] }).collect();
        assert_eq!(frames.len(), 20);
        assert_eq!((frames[19].pts, frames[15].key, frames[19].key), (0.76, true, false));
    }
    assert_eq!((media::known("video/mp4; codecs=\"avc1.4d400d, mp4a.40.2\""), media::known("audio/mpeg"), media::known("video/mp4; codecs=\"altceva\""), media::known("text/html")), (2, 1, 0, 0));
}

/// Broken files are refused or read in part; nothing falls.
#[test]
fn broken_files() {
    let mut seed = 0x9E37_79B9u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let good = [webm(), [b"OggS\0\x02".to_vec(), vec![0; 20], vec![1, 30], b"\x01vorbis".to_vec(), vec![1; 40]].concat(), b"RIFF\x20\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x10\0\0\0aaaaaaaaaaaaaaaa".to_vec(), [&b"fLaC\0\0\0\x22"[..], &[9; 40]].concat(), [0xFF, 0xFB, 0x90, 0x64].repeat(400)];
    let (mut whole, mut parts) = (0, 0);
    for round in 0..40_000 {
        let mut b = good[round % good.len()].clone();
        for _ in 0..1 + next() % 6 {
            let i = next() as usize % b.len();
            b[i] = if next() % 3 == 0 { 0xFF } else { next() as u8 };
        }
        b.truncate(1 + next() as usize % (b.len() * 2));
        whole += media::read(&b).is_some() as u32;
        for kind in ["video/webm", "video/mp4", "audio/mpeg"] {
            let mut f = Feed::new(kind).unwrap();
            for x in b.chunks(1 + next() as usize % 200) {
                let (l, ok) = f.push(x);
                parts += l.len();
                if !ok {
                    break;
                }
            }
        }
    }
    assert!(whole > 5_000 && parts > 10_000, "{whole} {parts}");
}

/// The controls that the page engine draws, and the keys for music, do what the user sees on them.
#[test]
fn the_buttons_of_a_film() {
    let work = || {
        let hex: String = webm().iter().map(|b| format!("{b:02x}")).collect();
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/film.html".into();
        tree.world.all = true;
        tree.world.now_ms = Some(|| CLOCK.get());
        tree.open(&format!(
            "<video id=v controls muted></video><script>for (const t of ['play', 'pause', 'seeked', 'volumechange', 'ratechange']) v['on' + t] = () => console.log(t, v.paused, v.currentTime, v.volume, v.muted, v.playbackRate);\
             v.onloadeddata = () => console.log('gata', v.duration); v.src = URL.createObjectURL(new Blob([Uint8Array.fromHex('{hex}')], {{ type: 'video/webm' }}))</script>"
        ));
        let mut p = Page::new(tree, Limits { max_steps: 2_000_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        let v = (1..200).find(|n| cyber_pagina::tree::attr(p.page(), *n, "id") == Some("v")).unwrap();
        let mut out = Vec::new();
        let mut go = |p: &mut Page<Arbore>, f: &dyn Fn(&mut Page<Arbore>)| {
            f(p);
            for _ in 0..40 {
                let Some(ms) = p.next_timer().filter(|ms| *ms < 60.0) else { break };
                CLOCK.set(CLOCK.get() + ms);
                p.run_timer();
            }
            out.extend(p.page_mut().world.lines.drain(..));
        };
        go(&mut p, &|_| {});
        go(&mut p, &|p| p.film(v, "rate", 0.0625));
        go(&mut p, &|p| p.film(v, "volume", 0.5));
        go(&mut p, &|p| p.film(v, "seek", 0.4));
        go(&mut p, &|p| assert!(p.music_key("seekbackward", 0.3)));
        out
    };
    let out = std::thread::Builder::new().stack_size(16 << 20).spawn(work).unwrap().join().unwrap();
    assert_eq!(out, ["gata 0.8", "ratechange true 0 1 true 0.0625", "volumechange true 0 0.5 false 0.0625", "volumechange true 0 0.5 false 0.0625", "seeked true 0.4 0.5 false 0.0625", "seeked true 0.10000000000000003 0.5 false 0.0625"]);
}

/// What our decoder shows at frames 0, 3 and 9 of `mic.webm`, at pixel (5, 7).
fn mic_pixels(file: &[u8]) -> Vec<[u8; 3]> {
    let film = cyber_media::webm_dec::read(file).expect("WebM");
    let v = film.first(cyber_media::webm_dec::Kind::Video).expect("a picture track");
    let mut d = cyber_media::vp8_dec::Decoder::new();
    let mut out = Vec::new();
    for (i, f) in film.of(v).enumerate() {
        let fr = d.decode(&file[f.start..f.start + f.len]).expect("decoded");
        if [0, 3, 9].contains(&i) {
            let px = cyber_pagina::filme::rgba(fr.width as u32, fr.height as u32, &fr.y, &fr.u, &fr.v);
            let p = px[7 * fr.width + 5];
            out.push([p[0], p[1], p[2]]);
        }
    }
    out
}

#[test]
fn films_we_play_ourselves() {
    let file = include_bytes!("media/mic.webm");
    let b64 = {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in file.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                s.push(if i <= c.len() { T[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
            }
        }
        s
    };
    let px = mic_pixels(file);
    let html = include_str!("media/film-noi.html").replace("atob(FILE)", &format!("atob('{b64}')")).replace("PIXELS[", &format!("{px:?}["));
    let work = move || {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/film.html".into();
        tree.world.all = true;
        tree.world.no_films = true;
        tree.world.now_ms = Some(|| CLOCK.get());
        tree.open(&html);
        let mut p = Page::new(tree, Limits { max_steps: 2_000_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        let mut shown = 0;
        for _ in 0..5000 {
            let Some(ms) = p.next_timer() else { break };
            CLOCK.set(CLOCK.get() + ms);
            p.run_timer();
            for el in p.films_changed() {
                shown += p.film_picture(el).is_some() as usize;
            }
        }
        let lines: Vec<String> = p.page_mut().world.lines.drain(..).collect();
        // The sound went to the page engine: from 0.05 s (where it was) to the end, at 48 kHz.
        let sound = p.page().world.played.values().map(|s| s.1.first().map_or(0, Vec::len)).max().unwrap_or(0);
        (lines, shown, sound)
    };
    let (lines, shown, sound) = std::thread::Builder::new().stack_size(16 << 20).spawn(work).unwrap().join().unwrap();
    assert_eq!(lines, ["ok 10"]);
    assert!(shown >= 5, "pictures given to the page engine: {shown}");
    assert!((45_500..=46_500).contains(&sound), "samples heard: {sound}");
}

#[test]
fn audio_data() {
    assert_eq!(run(include_str!("media/date-sunet.html")), ["ok 8"]);
}

#[test]
fn audio_decoder() {
    assert_eq!(run(include_str!("media/decodor-sunet.html")), ["ok 4"]);
}

#[test]
fn an_element_heard_by_web_audio() {
    assert_eq!(run(include_str!("media/element-auzit.html")), ["ok 3"]);
}

#[test]
fn sound_from_another_context() {
    assert_eq!(run(include_str!("media/doua-contexte.html")), ["ok 3"]);
}

#[test]
fn an_element_with_a_stream_heard_by_web_audio() {
    assert_eq!(run(include_str!("media/element-flux.html")), ["ok 7"]);
}

#[test]
fn audio_encoder() {
    assert_eq!(run(include_str!("media/codor-sunet.html")), ["ok 6"]);
}

#[test]
fn many_worklets_one_after_another() {
    assert_eq!(run(include_str!("media/worklete-multe.html")), ["ok 4"]);
}

#[test]
fn offline_worklets_go_after_rendering() {
    assert_eq!(run(include_str!("media/worklete-offline.html")), ["ok 4"]);
}

#[test]
fn the_sound_captured_from_an_element() {
    assert_eq!(run(include_str!("media/captura-sunet.html")), ["ok 12"]);
}

/// `mic.webm` as base64 (to put in a page).
fn mic_b64() -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in include_bytes!("media/mic.webm").chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

#[test]
fn recording_what_is_captured_from_a_video() {
    let html = include_str!("media/inregistrare-element.html").replace("atob(FILE)", &format!("atob('{}')", mic_b64()));
    let work = move || {
        let mut tree = Arbore::new(true);
        tree.world.url = "https://exemplu.ro/film.html".into();
        tree.world.all = true;
        tree.world.no_films = true;
        tree.world.now_ms = Some(|| CLOCK.get());
        tree.open(&html);
        let mut p = Page::new(tree, Limits { max_steps: 2_000_000_000, ..Limits::default() }).expect("the prelude runs");
        p.load();
        for _ in 0..5000 {
            let Some(ms) = p.next_timer() else { break };
            CLOCK.set(CLOCK.get() + ms);
            p.run_timer();
        }
        p.page_mut().world.lines.drain(..).collect::<Vec<String>>()
    };
    let lines = std::thread::Builder::new().stack_size(16 << 20).spawn(work).unwrap().join().unwrap();
    assert_eq!(lines, ["ok 5"]);
}

#[test]
fn captured_tracks_follow_the_element() {
    assert_eq!(run(include_str!("media/captura-capat.html")), ["ok 5"]);
}

#[test]
fn recording_the_sound_captured_from_an_element() {
    assert_eq!(run(include_str!("media/inregistrare-captura.html")), ["ok 3"]);
}

#[test]
fn what_is_captured_heard_through_another_element() {
    assert_eq!(run(include_str!("media/captura-auzita.html")), ["ok 3"]);
}
