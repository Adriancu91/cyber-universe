//! Films and sounds that we play ourselves, when the page engine does not know their file (`Pagina::open_media` gives
//! `None`): WebM with VP8 pictures (and Opus or Vorbis sound, or none), and the sounds `cyber_media` reads (WAV, FLAC,
//! Ogg Vorbis / Opus / FLAC, WebM Opus / Vorbis). The picture shown at a moment is the newest frame whose time is not after
//! it, decoded from the key frame before it; the sound goes to the page engine through `Pagina::play_sound`, as Web Audio's.

use alloc::vec::Vec;
use cyber_media::webm_dec::{self, Kind};

/// How many frames we decode at most for one picture (going far ahead decodes from the nearest key frame instead).
const MOST_STEPS: usize = 1 << 16;

/// One film or sound of an element.
pub struct Film {
    file: Vec<u8>,
    /// The VP8 frames: (time in seconds, key frame, start, length), in the order of the file.
    frames: Vec<(f64, bool, usize, usize)>,
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    decoder: cyber_media::vp8_dec::Decoder,
    /// The next frame the decoder takes; `None` = it must begin at a key frame.
    next: Option<usize>,
    /// The frame whose picture is in `rgba`.
    pub shown: Option<usize>,
    pub rgba: Vec<[u8; 4]>,
    /// The picture size of `rgba`.
    pub size: (u32, u32),
    /// The sound, one list per channel, and its rate.
    sound: Option<(Vec<Vec<f32>>, f64)>,
    /// Where it is: as last told (playing, at, rate, volume) and when (ms of `now_ms`).
    pub state: Option<(crate::media::Playing, f64)>,
    /// Up to where (seconds of the film) the sound has been given to the page engine.
    sent: Option<f64>,
    /// The frame last given to the page engine (`Page::film_picture`).
    pub told: Option<usize>,
}

/// Which types we play ourselves: 0, 1 ("maybe") or 2 ("probably").
pub fn can_play(mime: &str) -> u8 {
    let (ty, params) = mime.split_once(';').unwrap_or((mime, ""));
    let ty = ty.trim().to_ascii_lowercase();
    let codecs = params.split(';').find_map(|p| {
        let (k, v) = p.split_once('=')?;
        k.trim().eq_ignore_ascii_case("codecs").then(|| v.trim().trim_matches('"').to_ascii_lowercase())
    });
    let ours = |list: &[&str]| match &codecs {
        None => 1,
        Some(c) => {
            let all = c.split(',').map(str::trim).all(|x| !x.is_empty() && list.contains(&x));
            if all { 2 } else { 0 }
        }
    };
    match ty.as_str() {
        "video/webm" => ours(&["vp8", "vp8.0", "opus", "vorbis"]),
        "audio/webm" => ours(&["opus", "vorbis"]),
        "audio/ogg" | "application/ogg" => ours(&["opus", "vorbis", "flac"]),
        "audio/wav" | "audio/wave" | "audio/x-wav" => ours(&["1", "3"]),
        "audio/flac" | "audio/x-flac" => ours(&["flac"]),
        _ => 0,
    }
}

impl Film {
    /// The file, if we play it: `None` = not one of ours (another picture than VP8, a sound we do not read, broken).
    pub fn open(file: &[u8]) -> Option<Film> {
        let limit = cyber_media::Limit::default();
        let mut f = Film { file: Vec::new(), frames: Vec::new(), width: 0, height: 0, duration: 0.0, decoder: cyber_media::vp8_dec::Decoder::new(), next: None, shown: None, rgba: Vec::new(), size: (0, 0), sound: None, state: None, sent: None, told: None };
        if webm_dec::is_webm(file) {
            let film = webm_dec::read(file)?;
            if let Some(v) = film.first(Kind::Video) {
                let t = &film.tracks[v];
                if t.codec != "V_VP8" {
                    return None;
                }
                f.width = t.width;
                f.height = t.height;
                f.frames = film.of(v).map(|x| (x.time_ns as f64 / 1e9, x.key, x.start, x.len)).collect();
            }
            if film.first(Kind::Audio).is_some() {
                let s = webm_dec::sound(&film, file, limit);
                // A sound we cannot read: the pictures still play (silent); a file of only such a sound is not ours.
                if s.is_none() && f.frames.is_empty() {
                    return None;
                }
                f.sound = s.map(|s| (s.to_f32(), s.rate as f64));
            }
            if f.frames.is_empty() && f.sound.is_none() {
                return None;
            }
            f.duration = film.seconds();
        } else {
            let s = cyber_media::decode(file, limit)?;
            if s.rate == 0 || s.frames() == 0 {
                return None;
            }
            f.duration = s.frames() as f64 / s.rate as f64;
            f.sound = Some((s.to_f32(), s.rate as f64));
        }
        if !f.duration.is_finite() || f.duration < 0.0 {
            return None;
        }
        // (The sound may be longer than the film says.)
        if let Some((ch, rate)) = &f.sound {
            let len = ch.first().map_or(0, Vec::len) as f64 / rate;
            if f.frames.is_empty() || f.duration == 0.0 {
                f.duration = f.duration.max(len);
            }
        }
        f.file = file.to_vec();
        Some(f)
    }

    /// Only a sound, decoded elsewhere (by the page engine): for a `MediaElementAudioSourceNode` that hears an element the
    /// page engine plays.
    pub fn of_sound(ch: Vec<Vec<f32>>, rate: f64) -> Option<Film> {
        let len = ch.first().map_or(0, Vec::len);
        if !(rate > 0.0 && rate.is_finite()) || len == 0 || ch.len() > 32 || ch.iter().any(|c| c.len() != len) {
            return None;
        }
        let duration = len as f64 / rate;
        Some(Film { file: Vec::new(), frames: Vec::new(), width: 0, height: 0, duration, decoder: cyber_media::vp8_dec::Decoder::new(), next: None, shown: None, rgba: Vec::new(), size: (0, 0), sound: Some((ch, rate)), state: None, sent: None, told: None })
    }

    pub fn has_sound(&self) -> bool {
        self.sound.is_some()
    }
    pub fn has_picture(&self) -> bool {
        !self.frames.is_empty()
    }

    /// The frame shown at `at` seconds (the newest whose time is not after it; the first before its time).
    pub fn frame_at(&self, at: f64) -> Option<usize> {
        if self.frames.is_empty() {
            return None;
        }
        let at = if at.is_nan() { 0.0 } else { at };
        // (Frames are in the order of the file, which is the order of their times for VP8.)
        let n = self.frames.partition_point(|f| f.0 <= at + 1e-9);
        Some(n.saturating_sub(1))
    }
    /// The time of a frame, in seconds.
    pub fn frame_time(&self, i: usize) -> f64 {
        self.frames.get(i).map_or(0.0, |f| f.0.max(0.0))
    }

    /// Decodes up to frame `want`, so that `rgba` is what it shows. `false` = broken there (the last good picture stays).
    pub fn show(&mut self, want: usize) -> bool {
        if self.shown == Some(want) {
            return true;
        }
        let want = want.min(self.frames.len().saturating_sub(1));
        // Begin again at the key frame before it, when going back or far ahead.
        let key = (0..=want).rev().find(|&i| self.frames[i].1).unwrap_or(0);
        let from = match self.next {
            Some(n) if n <= want && n > key => n,
            _ => key,
        };
        let mut good = true;
        let mut last_shown = None;
        let mut steps = 0;
        for i in from..=want {
            steps += 1;
            if steps > MOST_STEPS {
                break;
            }
            let (_, _, s, l) = self.frames[i];
            let Some(data) = self.file.get(s..s + l) else { break };
            match self.decoder.decode(data) {
                Ok(fr) => {
                    self.next = Some(i + 1);
                    if fr.show {
                        last_shown = Some((i, fr));
                    }
                }
                Err(_) => {
                    self.next = None;
                    good = false;
                    break;
                }
            }
        }
        let none_shown = last_shown.is_none();
        if let Some((i, fr)) = last_shown {
            self.rgba = rgba(fr.width as u32, fr.height as u32, &fr.y, &fr.u, &fr.v);
            self.size = (fr.width as u32, fr.height as u32);
            self.shown = Some(i);
        }
        // (A frame that does not show keeps the picture before it.)
        if good && none_shown && self.shown.is_some() {
            self.shown = Some(want);
        }
        good
    }

    /// Where it is now, in seconds, by the state last told.
    pub fn now(&self, now_ms: f64) -> f64 {
        match &self.state {
            Some((p, since)) if p.playing => (p.at + (now_ms - since).max(0.0) / 1000.0 * p.rate).clamp(0.0, self.duration.max(0.0)),
            Some((p, _)) => p.at,
            None => 0.0,
        }
    }

    /// The samples to give to the page engine now, at its rate: from where the sound was last given (or from `now`, after a
    /// jump) to a little ahead of `now`. `None` = nothing to give; `Some(true, …)` = what was given before must be forgotten.
    /// `whole` = without the element's volume (what `captureStream()` hears); `volume()` gives it, to put it on after.
    pub fn sound_now(&mut self, now_ms: f64, out_rate: f64, ahead: f64, whole: bool) -> Option<(bool, Vec<Vec<f32>>)> {
        let (ch, rate) = self.sound.as_ref()?;
        let (p, _) = self.state.as_ref()?;
        if !p.playing || p.rate <= 0.0 || !p.rate.is_finite() || !(out_rate > 0.0) {
            self.sent = None;
            return None;
        }
        let at = self.now(now_ms);
        let (from, jumped) = match self.sent {
            Some(s) if (s - at).abs() < 0.5 && s >= at - 0.05 => (s, false),
            // (From a whole sample of the file, as a player begins.)
            _ => (cyber_js::numbers::floor(at * rate + 0.5) / rate, self.sent.is_some()),
        };
        let to = (at + ahead * p.rate).min(self.duration);
        if to <= from {
            return None;
        }
        // Output samples for the stretch of film from..to, played at `p.rate`.
        // (Rounding in the seconds must not lose the last sample.)
        let n = (((to - from) / p.rate) * out_rate + 1e-6) as usize;
        if n == 0 {
            return None;
        }
        let len = ch.first().map_or(0, Vec::len);
        let step = rate * p.rate / out_rate;
        let gain = if whole { 1.0 } else { p.volume.clamp(0.0, 1.0) as f32 };
        let out: Vec<Vec<f32>> = ch
            .iter()
            .map(|c| {
                (0..n)
                    .map(|k| {
                        let x = from * rate + k as f64 * step;
                        // (Whole samples stay whole: what the seconds lose in rounding is not a sample more.)
                        let r = cyber_js::numbers::floor(x + 0.5);
                        let x = if (x - r).abs() < 1e-6 { r } else { x };
                        let i = x as usize;
                        let t = (x - i as f64) as f32;
                        let a = if i < len { c[i] } else { 0.0 };
                        let b = if i + 1 < len { c[i + 1] } else { a };
                        (a + (b - a) * t) * gain
                    })
                    .collect()
            })
            .collect();
        self.sent = Some(from + n as f64 / out_rate * p.rate);
        Some((jumped, out))
    }
    /// The volume last told (0 … 1).
    pub fn volume(&self) -> f32 {
        self.state.as_ref().map_or(1.0, |(p, _)| p.volume.clamp(0.0, 1.0) as f32)
    }
    /// The state changed (played, paused, moved …).
    pub fn told(&mut self, p: Option<crate::media::Playing>, now_ms: f64) -> bool {
        let jumped = match (&self.state, &p) {
            (Some((old, since)), Some(new)) => {
                let expected = if old.playing { old.at + (now_ms - since) / 1000.0 * old.rate } else { old.at };
                !new.playing || (new.at - expected).abs() > 0.05 || new.rate != old.rate
            }
            _ => true,
        };
        self.state = p.map(|p| (p, now_ms));
        if jumped {
            self.sent = None;
        }
        jumped
    }
}

/// Y′CbCr (BT.601, limited range, as VP8 is) to RGBA; the colour planes at half size, rounded up.
pub fn rgba(w: u32, h: u32, y: &[u8], u: &[u8], v: &[u8]) -> Vec<[u8; 4]> {
    let (w, h) = (w as usize, h as usize);
    let cw = w.div_ceil(2);
    let mut out = Vec::with_capacity(w * h);
    for r in 0..h {
        for c in 0..w {
            let yy = y.get(r * w + c).copied().unwrap_or(16) as i32 - 16;
            let ci = (r / 2) * cw + c / 2;
            let d = u.get(ci).copied().unwrap_or(128) as i32 - 128;
            let e = v.get(ci).copied().unwrap_or(128) as i32 - 128;
            let k = |x: i32| ((x + 128) >> 8).clamp(0, 255) as u8;
            out.push([k(298 * yy + 409 * e), k(298 * yy - 100 * d - 208 * e), k(298 * yy + 516 * d), 255]);
        }
    }
    out
}
