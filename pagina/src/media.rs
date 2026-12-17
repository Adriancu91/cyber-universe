//! Films and sounds: what a file says about itself (how long, how wide), without decoding any picture or sound. MP4
//! (ISO 14496-12), WebM (Matroska, RFC 9559), Ogg (RFC 3533), MP3 (ISO 11172-3), AAC in ADTS, FLAC (RFC 9639), WAV.
//! Also which types of files a page engine may say it plays. The playing itself is the page engine's ([`Pagina::media_state`]).
//!
//! [`Pagina::media_state`]: crate::Pagina::media_state

use alloc::string::String;
use alloc::vec::Vec;

/// A film or a sound that can be played.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    /// Seconds.
    pub duration: f64,
    /// In CSS pixels; 0 = only sound.
    pub width: u32,
    pub height: u32,
    pub audio: bool,
    pub video: bool,
}

/// Where a film is: told to the page engine each time it changes ([`crate::Pagina::media_state`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playing {
    pub playing: bool,
    /// Seconds from the beginning.
    pub at: f64,
    /// 1 = as fast as it was made.
    pub rate: f64,
    /// 0 to 1; 0 also when the page has silenced it.
    pub volume: f64,
}

fn be(b: &[u8], at: usize, n: usize) -> Option<u64> {
    Some(b.get(at..at.checked_add(n)?)?.iter().fold(0, |a, &x| a << 8 | x as u64))
}
fn le(b: &[u8], at: usize, n: usize) -> Option<u64> {
    Some(b.get(at..at.checked_add(n)?)?.iter().rev().fold(0, |a, &x| a << 8 | x as u64))
}

/// What the file is, or `None` if it is none of those we know (or it is broken).
pub fn read(file: &[u8]) -> Option<Media> {
    let m = match file {
        [_, _, _, _, b'f', b't', b'y', b'p', ..] | [_, _, _, _, b's', b't', b'y', b'p', ..] | [_, _, _, _, b'm', b'o', b'o', b'v', ..] => mp4(file),
        [0x1A, 0x45, 0xDF, 0xA3, ..] => webm(file),
        [b'O', b'g', b'g', b'S', ..] => ogg(file),
        [b'f', b'L', b'a', b'C', ..] => flac(file),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => wav(file),
        _ => frames(file),
    }?;
    (m.duration.is_finite() && m.duration >= 0.0 && (m.audio || m.video)).then_some(m)
}

/// The boxes of an MP4 file inside `b`: (name, content).
fn boxes(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut at = 0usize;
    core::iter::from_fn(move || {
        let (size, name) = (be(b, at, 4)?, b.get(at + 4..at + 8)?);
        let (head, size) = match size {
            0 => (8, b.len() - at),
            1 => (16, usize::try_from(be(b, at + 8, 8)?).ok()?),
            n => (8, n as usize),
        };
        if size < head {
            return None;
        }
        let end = at.checked_add(size)?.min(b.len());
        let inside = b.get(at + head..end)?;
        at = end;
        Some((name, inside))
    })
}
fn mp4(b: &[u8]) -> Option<Media> {
    let mut m = Media::default();
    let (mut whole, mut scale) = (0.0f64, 0.0f64);
    // For films cut in pieces: each track's scale and usual sample length.
    let mut tracks: Vec<(u64, f64, u64)> = Vec::new();
    let mut usual: Vec<(u64, u64)> = Vec::new();
    let mut pieces = 0.0f64;
    let wide = |b: &[u8], short: usize, long: usize| if b.first() == Some(&1) { be(b, long, 8) } else { be(b, short, 4) };
    for (name, x) in boxes(b) {
        match name {
            b"moov" => {
                for (name, x) in boxes(x) {
                    match name {
                        b"mvhd" => {
                            scale = be(x, if x.first() == Some(&1) { 20 } else { 12 }, 4)? as f64;
                            let d = wide(x, 16, 24)?;
                            whole = if d == u32::MAX as u64 || d == u64::MAX { 0.0 } else { d as f64 };
                        }
                        b"trak" => {
                            let (mut id, mut w, mut h, mut kind, mut ticks) = (0, 0, 0, [0u8; 4], 0.0);
                            for (name, x) in boxes(x) {
                                match name {
                                    b"tkhd" => {
                                        let long = x.first() == Some(&1);
                                        id = be(x, if long { 20 } else { 12 }, 4).unwrap_or(0);
                                        let at = if long { 88 } else { 76 };
                                        // A film made standing up: its matrix turns it by a quarter.
                                        let turned = be(x, at - 36, 4) == Some(0) && be(x, at - 32, 4) != Some(0);
                                        (w, h) = (be(x, at, 4).unwrap_or(0) >> 16, be(x, at + 4, 4).unwrap_or(0) >> 16);
                                        if turned {
                                            (w, h) = (h, w);
                                        }
                                    }
                                    b"mdia" => {
                                        for (name, x) in boxes(x) {
                                            match name {
                                                b"hdlr" => kind.copy_from_slice(x.get(8..12)?),
                                                b"mdhd" => ticks = be(x, if x.first() == Some(&1) { 20 } else { 12 }, 4).unwrap_or(0) as f64,
                                                _ => {}
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            match &kind {
                                b"vide" => {
                                    m.video = true;
                                    (m.width, m.height) = (w as u32, h as u32);
                                }
                                b"soun" => m.audio = true,
                                _ => {}
                            }
                            tracks.push((id, ticks, 0));
                        }
                        b"mvex" => {
                            for (name, x) in boxes(x) {
                                match name {
                                    b"mehd" => whole = wide(x, 4, 4).unwrap_or(0) as f64,
                                    b"trex" => usual.push((be(x, 4, 4).unwrap_or(0), be(x, 12, 4).unwrap_or(0))),
                                    _ => {}
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            b"moof" => {
                for (_, x) in boxes(x).filter(|x| x.0 == b"traf") {
                    let (mut id, mut each, mut at) = (0, 0, None);
                    for (name, x) in boxes(x) {
                        let flags = be(x, 1, 3).unwrap_or(0);
                        match name {
                            b"tfhd" => {
                                id = be(x, 4, 4).unwrap_or(0);
                                each = usual.iter().find(|u| u.0 == id).map_or(0, |u| u.1);
                                let skip = 8 + if flags & 1 != 0 { 8 } else { 0 } + if flags & 2 != 0 { 4 } else { 0 };
                                if flags & 8 != 0 {
                                    each = be(x, skip, 4).unwrap_or(0);
                                }
                            }
                            b"tfdt" => at = wide(x, 4, 4),
                            b"trun" => {
                                let n = be(x, 4, 4).unwrap_or(0);
                                let step: usize = [0x100, 0x200, 0x400, 0x800].iter().filter(|&&f| flags & f != 0).count() * 4;
                                let first = 8 + if flags & 1 != 0 { 4 } else { 0 } + if flags & 4 != 0 { 4 } else { 0 };
                                let mut long = 0u64;
                                if flags & 0x100 != 0 {
                                    for i in 0..n as usize {
                                        let Some(d) = i.checked_mul(step).and_then(|i| be(x, first + i, 4)) else { break };
                                        long = long.saturating_add(d);
                                    }
                                } else {
                                    long = n.saturating_mul(each);
                                }
                                if let Some(t) = tracks.iter_mut().find(|t| t.0 == id) {
                                    t.2 = at.unwrap_or(t.2).saturating_add(long);
                                    at = Some(t.2);
                                    if t.1 > 0.0 {
                                        pieces = pieces.max(t.2 as f64 / t.1);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
    m.duration = if whole > 0.0 && scale > 0.0 { whole / scale } else { pieces };
    Some(m)
}

/// The elements of a Matroska file inside `b`: (number, content). A size "not known" reaches to the end.
fn elements(b: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut at = 0usize;
    core::iter::from_fn(move || {
        let first = *b.get(at)?;
        let n = first.leading_zeros() as usize + 1;
        if n > 4 {
            return None;
        }
        let id = be(b, at, n)? as u32;
        at += n;
        let first = *b.get(at)?;
        let n = first.leading_zeros() as usize + 1;
        if n > 8 {
            return None;
        }
        let mask = (1u64 << (7 * n)) - 1;
        let size = be(b, at, n)? & mask;
        at += n;
        let end = if size == mask { b.len() } else { at.saturating_add(usize::try_from(size).unwrap_or(usize::MAX)).min(b.len()) };
        let inside = &b[at..end];
        at = end;
        Some((id, inside))
    })
}
fn webm(b: &[u8]) -> Option<Media> {
    let (mut m, mut scale, mut whole, mut last) = (Media::default(), 1e6, None, 0.0f64);
    let number = |x: &[u8]| be(x, 0, x.len().min(8)).unwrap_or(0);
    for (_, segment) in elements(b).filter(|e| e.0 == 0x1853_8067) {
        for (id, x) in elements(segment) {
            match id {
                0x1549_A966 => {
                    for (id, x) in elements(x) {
                        match id {
                            0x2A_D7B1 => scale = number(x) as f64,
                            0x4489 => {
                                whole = match x.len() {
                                    4 => Some(f32::from_bits(number(x) as u32) as f64),
                                    8 => Some(f64::from_bits(number(x))),
                                    _ => None,
                                }
                            }
                            _ => {}
                        }
                    }
                }
                0x1654_AE6B => {
                    for (_, track) in elements(x).filter(|e| e.0 == 0xAE) {
                        for (id, x) in elements(track) {
                            match id {
                                0x83 => {
                                    m.video |= number(x) == 1;
                                    m.audio |= number(x) == 2;
                                }
                                0xE0 => {
                                    let (mut pixels, mut shown) = ((0, 0), (0, 0));
                                    for (id, x) in elements(x) {
                                        match id {
                                            0xB0 => pixels.0 = number(x),
                                            0xBA => pixels.1 = number(x),
                                            0x54B0 => shown.0 = number(x),
                                            0x54BA => shown.1 = number(x),
                                            _ => {}
                                        }
                                    }
                                    (m.width, m.height) = (if shown.0 > 0 { shown.0 } else { pixels.0 } as u32, if shown.1 > 0 { shown.1 } else { pixels.1 } as u32);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                // A film that does not say how long it is: the moment of its last picture.
                0x1F43_B675 if whole.is_none() => {
                    let mut t = 0.0;
                    for (id, x) in elements(x) {
                        match id {
                            0xE7 => t = number(x) as f64,
                            0xA3 => last = last.max(t + be(x, 1, 2).unwrap_or(0) as u16 as i16 as f64),
                            // A cluster without a size: the next one is inside.
                            0x1F43_B675 => {
                                if let Some((0xE7, x)) = elements(x).next() {
                                    t = number(x) as f64;
                                    last = last.max(t);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }
    m.duration = whole.unwrap_or(last) * scale / 1e9;
    Some(m)
}

fn ogg(b: &[u8]) -> Option<Media> {
    let (mut at, mut rate, mut skip, mut end) = (0usize, 0.0, 0.0, 0u64);
    let mut serial = None;
    while b.get(at..at + 4) == Some(b"OggS") {
        let n = *b.get(at + 26)? as usize;
        let size: usize = b.get(at + 27..at + 27 + n)?.iter().map(|&x| x as usize).sum();
        let inside = b.get(at + 27 + n..).unwrap_or(&[]);
        let (who, moment) = (le(b, at + 14, 4)?, le(b, at + 6, 8)?);
        if serial.is_none() {
            if inside.starts_with(b"\x01vorbis") {
                (serial, rate) = (Some(who), le(inside, 12, 4)? as f64);
            } else if inside.starts_with(b"OpusHead") {
                (serial, rate, skip) = (Some(who), 48000.0, le(inside, 10, 2)? as f64);
            } else if inside.starts_with(b"\x7FFLAC") {
                (serial, rate) = (Some(who), (be(inside, 13 + 4 + 10, 3)? >> 4) as f64);
            }
        }
        if serial == Some(who) && moment != u64::MAX {
            end = end.max(moment);
        }
        at = at + 27 + n + size;
    }
    (rate > 0.0).then(|| Media { duration: (end as f64 - skip).max(0.0) / rate, audio: true, ..Media::default() })
}

fn flac(b: &[u8]) -> Option<Media> {
    // The first block (after "fLaC" and its 4-byte head) is STREAMINFO: 20 bits of rate, …, 36 bits of samples.
    let x = be(b, 18, 8)?;
    let (rate, samples) = (x >> 44, x & 0xF_FFFF_FFFF);
    (rate > 0).then(|| Media { duration: samples as f64 / rate as f64, audio: true, ..Media::default() })
}

fn wav(b: &[u8]) -> Option<Media> {
    let (mut at, mut each) = (12usize, 0u64);
    while let (Some(name), Some(size)) = (b.get(at..at + 4), le(b, at + 4, 4)) {
        if name == b"fmt " {
            each = le(b, at + 16, 4)?;
        } else if name == b"data" && each > 0 {
            let size = size.min((b.len() - at - 8) as u64);
            return Some(Media { duration: size as f64 / each as f64, audio: true, ..Media::default() });
        }
        at = at.checked_add(8 + size as usize + (size as usize & 1))?;
    }
    None
}

/// MP3 and AAC: frames one after another, each saying how long it is.
fn frames(b: &[u8]) -> Option<Media> {
    let mut at = after_id3(b)?;
    let (mut seconds, mut n) = (0.0f64, 0u32);
    while let Some((size, long)) = b.get(at..).and_then(frame) {
        seconds += long;
        at += size;
        n += 1;
    }
    (n >= 2).then(|| Media { duration: seconds, audio: true, ..Media::default() })
}
/// What programs write before the sound: its name, its singer …
fn after_id3(b: &[u8]) -> Option<usize> {
    if !b.starts_with(b"ID3") {
        return Some(0);
    }
    Some(10 + b.get(6..10)?.iter().fold(0usize, |a, &x| a << 7 | (x & 127) as usize))
}
/// The head of an MP3 or ADTS frame: its bytes, its seconds.
fn frame(b: &[u8]) -> Option<(usize, f64)> {
    let &[h0, h1, h2, h3, h4, h5] = <&[u8; 6]>::try_from(b.get(..6)?).ok()?;
    if h0 != 0xFF || h1 & 0xE0 != 0xE0 {
        return None;
    }
    let (size, long) = if h1 & 0xF6 == 0xF0 {
        let rate = *[96000u32, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350].get((h2 >> 2 & 15) as usize)?;
        (((h3 & 3) as usize) << 11 | (h4 as usize) << 3 | (h5 as usize) >> 5, 1024.0 / rate as f64)
    } else {
        let (version, layer, bits) = (h1 >> 3 & 3, h1 >> 1 & 3, (h2 >> 4) as usize);
        let shift = match version {
            3 => 0,
            2 => 1,
            0 => 2,
            _ => return None,
        };
        let rate = *[44100u32, 48000, 32000].get((h2 >> 2 & 3) as usize)? >> shift;
        let first = version == 3;
        let table: &[u32; 15] = match (first, layer) {
            (true, 3) => &[0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
            (true, 2) => &[0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
            (true, 1) => &[0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
            (false, 3) => &[0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
            (false, 1 | 2) => &[0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
            _ => return None,
        };
        let (speed, pad) = (*table.get(bits)? * 1000, (h2 >> 1 & 1) as u32);
        let samples = match (first, layer) {
            (_, 3) => 384,
            (_, 2) | (true, _) => 1152,
            _ => 576,
        };
        let size = if layer == 3 { (12 * speed / rate + pad) * 4 } else { samples / 8 * speed / rate + pad };
        (size as usize, samples as f64 / rate as f64)
    };
    (size >= 7).then_some((size, long))
}

/// "canPlayType" for the files that [`read`] knows: 0 = no, 1 = "maybe" (the type, without its codecs), 2 = "probably".
pub fn known(mime: &str) -> u8 {
    let mut parts = mime.split(';');
    let kind = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let rest: String = parts.collect::<Vec<_>>().join(";");
    let codecs = rest.to_ascii_lowercase().find("codecs=").map(|i| {
        let x = rest[i + 7..].trim();
        x.strip_prefix('"').map_or_else(|| x.split(';').next(), |x| x.split('"').next()).unwrap_or("").trim()
    }).filter(|x| !x.is_empty());
    let fits: &[&str] = match kind.as_str() {
        "video/mp4" | "audio/mp4" | "audio/x-m4a" | "video/x-m4v" => &["avc1.", "avc3.", "mp4a.40.", "mp4a.67", "mp4a.69", "mp4a.6b", "hvc1.", "hev1.", "vp09.", "av01.", "opus", "flac", "vp9"],
        "video/webm" | "audio/webm" => &["vp8", "vp8.0", "vp9", "vp9.0", "vp09.", "av01.", "vorbis", "opus"],
        "audio/ogg" | "application/ogg" => &["vorbis", "opus", "flac"],
        "audio/mpeg" | "audio/mp3" => &["mp3", "mp4a.69", "mp4a.6b"],
        "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => &["1"],
        "audio/aac" | "audio/aacp" | "audio/flac" | "audio/x-flac" => &[],
        _ => return 0,
    };
    match codecs {
        None => 1,
        Some(c) => {
            let ok = c.split(',').all(|c| {
                let c = c.trim();
                fits.iter().any(|f| if f.ends_with('.') { c.len() > f.len() && c.starts_with(f) } else { c.eq_ignore_ascii_case(f) })
            });
            if ok { 2 } else { 0 }
        }
    }
}

// ---- films brought piece by piece (Media Source Extensions): the frames of each piece, without decoding them

/// One frame of a track; the moments are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// When it is shown, when it is decoded.
    pub pts: f64,
    pub dts: f64,
    pub dur: f64,
    /// Can decoding begin with it?
    pub key: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub id: u64,
    /// `b'v'`, `b'a'`, `b't'`; 0 = something else.
    pub kind: u8,
    /// `avc1`, `mp4a`, `vp9`, `opus` …
    pub codec: String,
    pub lang: String,
    pub width: u32,
    pub height: u32,
    ticks: f64,
    /// Where the file's "edit list" moves its beginning.
    shift: f64,
    usual: [u64; 3],
    last: Option<f64>,
}
/// What a piece held.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// A new beginning: how long the film is (0 = not said), its tracks.
    Init(f64, Vec<Track>),
    Frames(u64, Vec<Frame>),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Mp4,
    Webm,
    Raw,
}
/// Reads a film that comes in pieces cut anywhere.
#[derive(Debug)]
pub struct Feed {
    shape: Shape,
    rest: Vec<u8>,
    tracks: Vec<Track>,
    /// MP4: the frames told by a `moof`, until their bytes come.
    told: Vec<Piece>,
    /// WebM: nanoseconds in a tick; the moment of this cluster; its bytes still to come (`None` = we are not in one).
    scale: f64,
    cluster: f64,
    left: Option<u64>,
    /// How long the whole film says it is.
    long: f64,
    begun: bool,
}
impl Feed {
    /// `None` = not a kind that can come in pieces.
    pub fn new(mime: &str) -> Option<Feed> {
        let kind = mime.split(';').next()?.trim().to_ascii_lowercase();
        let shape = match kind.as_str() {
            "video/mp4" | "audio/mp4" => Shape::Mp4,
            "video/webm" | "audio/webm" => Shape::Webm,
            "audio/mpeg" | "audio/aac" => Shape::Raw,
            _ => return None,
        };
        Some(Feed { shape, rest: Vec::new(), tracks: Vec::new(), told: Vec::new(), scale: 1e6, cluster: 0.0, left: None, long: 0.0, begun: false })
    }
    /// Forget a piece that came only in part.
    pub fn reset(&mut self) {
        self.rest.clear();
        self.told.clear();
        self.left = None;
    }
    /// Is a part of the film half here?
    pub fn inside(&self) -> bool {
        !self.told.is_empty() || self.left.is_some() || !(self.rest.is_empty() || self.shape == Shape::Raw && self.rest.starts_with(b"ID3"))
    }
    /// Are its moments only counted from the beginning (a bare MP3 or AAC)?
    pub fn counts(&self) -> bool {
        self.shape == Shape::Raw
    }
    /// The next bytes; `Err` = this is no such film (what was read before it is in the list).
    pub fn push(&mut self, bytes: &[u8]) -> (Vec<Piece>, bool) {
        self.rest.extend_from_slice(bytes);
        let mut out = Vec::new();
        let rest = core::mem::take(&mut self.rest);
        let used = match self.shape {
            Shape::Mp4 => self.mp4(&rest, &mut out),
            Shape::Webm => self.webm(&rest, &mut out),
            Shape::Raw => self.raw(&rest, &mut out),
        };
        if let Some(n) = used {
            self.rest = rest;
            self.rest.drain(..n.min(self.rest.len()));
        }
        // Frames of one track that came one by one go together.
        let mut joined: Vec<Piece> = Vec::new();
        for p in out {
            if let Piece::Frames(id, l) = &p {
                let same = joined.iter_mut().rev().take_while(|x| matches!(x, Piece::Frames(..))).find_map(|x| match x {
                    Piece::Frames(i, old) if i == id => Some(old),
                    _ => None,
                });
                if let Some(old) = same {
                    old.extend_from_slice(l);
                    continue;
                }
            }
            joined.push(p);
        }
        if self.shape == Shape::Webm {
            self.lengths(&mut joined);
        }
        (joined, used.is_some())
    }

    fn mp4(&mut self, b: &[u8], out: &mut Vec<Piece>) -> Option<usize> {
        let mut at = 0usize;
        while let (Some(size), Some(name)) = (be(b, at, 4), b.get(at + 4..at + 8)) {
            if !matches!(name, b"ftyp" | b"styp" | b"moov" | b"moof" | b"mdat" | b"sidx" | b"free" | b"skip" | b"emsg" | b"prft" | b"mfra" | b"meta" | b"udta" | b"uuid" | b"pssh" | b"ssix" | b"pdin" | b"wide") {
                return None;
            }
            let (head, size) = match size {
                1 => match be(b, at + 8, 8) {
                    Some(n) => (16, usize::try_from(n).ok()?),
                    None => break,
                },
                n => (8, n as usize),
            };
            if size < head {
                return None;
            }
            let Some(x) = at.checked_add(size).and_then(|end| b.get(at + head..end)) else { break };
            match name {
                b"moov" => {
                    let long = self.moov(x)?;
                    out.push(Piece::Init(long, self.tracks.clone()));
                    self.begun = true;
                }
                b"moof" => {
                    if !self.begun {
                        return None;
                    }
                    self.told = self.moof(x)?;
                }
                b"mdat" => out.append(&mut self.told),
                _ => {}
            }
            at += size;
        }
        Some(at)
    }
    fn moov(&mut self, x: &[u8]) -> Option<f64> {
        let long = |x: &[u8]| x.first() == Some(&1);
        let (mut whole, mut scale) = (0u64, 1.0f64);
        let mut usual = Vec::new();
        self.tracks.clear();
        for (name, x) in boxes(x) {
            match name {
                b"mvhd" => {
                    scale = (be(x, if long(x) { 20 } else { 12 }, 4)? as f64).max(1.0);
                    whole = if long(x) { be(x, 24, 8)? } else { be(x, 16, 4)? };
                }
                b"trak" => {
                    let mut t = Track { ticks: 1.0, usual: [0, 0, 0], ..Track::default() };
                    let (mut empty, mut from) = (0.0, 0.0);
                    for (name, x) in boxes(x) {
                        match name {
                            b"tkhd" => {
                                t.id = be(x, if long(x) { 20 } else { 12 }, 4)?;
                                let at = if long(x) { 88 } else { 76 };
                                (t.width, t.height) = ((be(x, at, 4)? >> 16) as u32, (be(x, at + 4, 4)? >> 16) as u32);
                            }
                            b"edts" => {
                                for (_, x) in boxes(x).filter(|x| x.0 == b"elst") {
                                    let wide = long(x);
                                    let (mut at, step) = (8usize, if wide { 20 } else { 12 });
                                    for _ in 0..be(x, 4, 4)?.min(16) {
                                        let (d, start) = if wide { (be(x, at, 8)?, be(x, at + 8, 8)? as i64) } else { (be(x, at, 4)?, be(x, at + 4, 4)? as u32 as i32 as i64) };
                                        at += step;
                                        if start < 0 {
                                            empty += d as f64 / scale;
                                        } else {
                                            from = start as f64;
                                            break;
                                        }
                                    }
                                }
                            }
                            b"mdia" => {
                                for (name, x) in boxes(x) {
                                    match name {
                                        b"hdlr" => {
                                            t.kind = match x.get(8..12)? {
                                                b"vide" => b'v',
                                                b"soun" => b'a',
                                                b"text" | b"subt" => b't',
                                                _ => 0,
                                            }
                                        }
                                        b"mdhd" => {
                                            t.ticks = (be(x, if long(x) { 20 } else { 12 }, 4)? as f64).max(1.0);
                                            let l = be(x, if long(x) { 32 } else { 20 }, 2)?;
                                            t.lang = [10, 5, 0].iter().map(|s| ((l >> s & 31) as u8 + 0x60) as char).collect();
                                        }
                                        b"minf" => {
                                            for (_, x) in boxes(x).filter(|x| x.0 == b"stbl") {
                                                for (_, x) in boxes(x).filter(|x| x.0 == b"stsd") {
                                                    t.codec = x.get(12..16)?.iter().map(|&c| c as char).collect();
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    t.shift = empty - from / t.ticks;
                    self.tracks.push(t);
                }
                b"mvex" => {
                    for (name, x) in boxes(x) {
                        match name {
                            b"mehd" => whole = if long(x) { be(x, 4, 8)? } else { be(x, 4, 4)? },
                            b"trex" => {
                                usual.push((be(x, 4, 4)?, [be(x, 12, 4)?, be(x, 16, 4)?, be(x, 20, 4)?]));
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        for t in &mut self.tracks {
            t.usual = usual.iter().find(|u| u.0 == t.id).map_or([0; 3], |u| u.1);
        }
        Some(if whole >= u32::MAX as u64 { 0.0 } else { whole as f64 / scale })
    }
    fn moof(&mut self, x: &[u8]) -> Option<Vec<Piece>> {
        let mut out = Vec::new();
        for (_, x) in boxes(x).filter(|x| x.0 == b"traf") {
            let (mut t, mut usual, mut at) = (usize::MAX, [0u64; 3], None);
            let mut l = Vec::new();
            for (name, x) in boxes(x) {
                let flags = be(x, 1, 3)?;
                match name {
                    b"tfhd" => {
                        let id = be(x, 4, 4)?;
                        t = self.tracks.iter().position(|t| t.id == id)?;
                        usual = self.tracks[t].usual;
                        let mut p = 8 + if flags & 1 != 0 { 8 } else { 0 } + if flags & 2 != 0 { 4 } else { 0 };
                        for (i, bit) in [8, 16, 32].iter().enumerate() {
                            if flags & bit != 0 {
                                usual[i] = be(x, p, 4)?;
                                p += 4;
                            }
                        }
                    }
                    b"tfdt" => at = Some(if x.first() == Some(&1) { be(x, 4, 8)? } else { be(x, 4, 4)? } as f64),
                    b"trun" => {
                        let track = self.tracks.get(t)?;
                        let mut now = at.or(track.last)?;
                        let mut p = 8 + if flags & 1 != 0 { 4 } else { 0 };
                        let mut first = None;
                        if flags & 4 != 0 {
                            first = Some(be(x, p, 4)?);
                            p += 4;
                        }
                        for _ in 0..be(x, 4, 4)? {
                            let mut v = [usual[0], usual[1], first.take().unwrap_or(usual[2]), 0];
                            for (i, bit) in [0x100, 0x200, 0x400, 0x800].iter().enumerate() {
                                if flags & bit != 0 {
                                    v[i] = be(x, p, 4)?;
                                    p += 4;
                                }
                            }
                            // (A frame without any bit of its own or of the piece: no end of them, in a broken file.)
                            if l.len() > 1_000_000 {
                                return None;
                            }
                            let late = v[3] as u32 as i32 as f64;
                            l.push(Frame { pts: (now + late) / track.ticks + track.shift, dts: now / track.ticks + track.shift, dur: v[0] as f64 / track.ticks, key: v[2] & 0x1_0000 == 0 });
                            now += v[0] as f64;
                        }
                        at = Some(now);
                    }
                    _ => {}
                }
            }
            let track = self.tracks.get_mut(t)?;
            track.last = at;
            out.push(Piece::Frames(track.id, l));
        }
        Some(out)
    }

    fn webm(&mut self, b: &[u8], out: &mut Vec<Piece>) -> Option<usize> {
        let mut at = 0usize;
        loop {
            if self.left == Some(0) {
                self.left = None;
            }
            let begin = at;
            let Some(&first) = b.get(at) else { break };
            let n = first.leading_zeros() as usize + 1;
            if n > 4 {
                return None;
            }
            let Some(id) = be(b, at, n) else { break };
            let Some(&first) = b.get(at + n) else { break };
            let m = first.leading_zeros() as usize + 1;
            if m > 8 {
                return None;
            }
            let Some(size) = be(b, at + n, m) else { break };
            let mask = (1u64 << (7 * m)) - 1;
            let size = size & mask;
            let body = at + n + m;
            match id as u32 {
                // Looked into, not waited for.
                0x1853_8067 => {
                    at = body;
                    continue;
                }
                0x1F43_B675 => {
                    if !self.begun {
                        return None;
                    }
                    self.left = Some(if size == mask { u64::MAX } else { size });
                    self.cluster = 0.0;
                    at = body;
                    continue;
                }
                0x1A45_DFA3 | 0x1549_A966 | 0x1654_AE6B | 0x1C53_BB6B | 0x114D_9B74 | 0x1254_C367 | 0x1043_A770 | 0x1941_A469 => self.left = None,
                0xEC | 0xBF => {}
                0xE7 | 0xA3 | 0xA0 | 0xA7 | 0xAB | 0x5854 if self.left.is_some() => {}
                _ => return None,
            }
            let Some(x) = usize::try_from(size).ok().and_then(|s| body.checked_add(s)).and_then(|end| b.get(body..end)) else { break };
            at = body + x.len();
            if let Some(l) = &mut self.left {
                if *l != u64::MAX {
                    *l = l.saturating_sub((at - begin) as u64);
                }
            }
            let number = |x: &[u8]| be(x, 0, x.len().min(8)).unwrap_or(0);
            match id as u32 {
                0x1A45_DFA3 => {
                    self.scale = 1e6;
                    self.long = 0.0;
                }
                0x1549_A966 => {
                    for (id, x) in elements(x) {
                        match (id, x.len()) {
                            (0x2A_D7B1, _) => self.scale = number(x) as f64,
                            (0x4489, 4) => self.long = f32::from_bits(number(x) as u32) as f64,
                            (0x4489, 8) => self.long = f64::from_bits(number(x)),
                            _ => {}
                        }
                    }
                    self.long *= self.scale / 1e9;
                }
                0x1654_AE6B => {
                    self.tracks.clear();
                    for (_, x) in elements(x).filter(|e| e.0 == 0xAE) {
                        let mut t = Track { lang: "eng".into(), ..Track::default() };
                        for (id, x) in elements(x) {
                            match id {
                                0xD7 => t.id = number(x),
                                0x83 => {
                                    t.kind = match number(x) {
                                        1 => b'v',
                                        2 => b'a',
                                        17 => b't',
                                        _ => 0,
                                    }
                                }
                                0x86 => t.codec = x.iter().map(|&c| c as char).collect::<String>().trim_matches('\0').split_once('_').map_or("", |x| x.1).to_ascii_lowercase(),
                                0x22_B59C => t.lang = x.iter().map(|&c| c as char).collect::<String>().trim_matches('\0').into(),
                                0x23_E383 => t.ticks = number(x) as f64 / 1e9,
                                0xE0 => {
                                    for (id, x) in elements(x) {
                                        match id {
                                            0xB0 => t.width = number(x) as u32,
                                            0xBA => t.height = number(x) as u32,
                                            _ => {}
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        self.tracks.push(t);
                    }
                    self.begun = true;
                    out.push(Piece::Init(self.long, self.tracks.clone()));
                }
                0xE7 => self.cluster = number(x) as f64,
                0xA3 => self.block(x, None, out)?,
                0xA0 => {
                    let (mut d, mut key, mut block) = (None, true, None);
                    for (id, x) in elements(x) {
                        match id {
                            0x9B => d = Some(number(x) as f64 * self.scale / 1e9),
                            0xFB => key = false,
                            0xA1 => block = Some(x),
                            _ => {}
                        }
                    }
                    if let Some(x) = block {
                        self.block(x, Some((d, key)), out)?;
                    }
                }
                _ => {}
            }
        }
        Some(at)
    }
    fn block(&self, x: &[u8], group: Option<(Option<f64>, bool)>, out: &mut Vec<Piece>) -> Option<()> {
        let &first = x.first()?;
        let n = first.leading_zeros() as usize + 1;
        let (id, t, &flags) = (be(x, 0, n.min(8))?, be(x, n, 2)?, x.get(n + 2)?);
        let id = id & ((1u64 << (7 * n.min(8))) - 1);
        self.tracks.iter().find(|t| t.id == id)?;
        let at = (self.cluster + t as u16 as i16 as f64) * self.scale / 1e9;
        let (dur, key) = group.unwrap_or((None, flags & 0x80 != 0));
        out.push(Piece::Frames(id, alloc::vec![Frame { pts: at, dts: at, dur: dur.unwrap_or(-1.0), key }]));
        Some(())
    }
    /// WebM does not say how long most frames are: until the next one; the last, as long as the one before.
    fn lengths(&self, l: &mut [Piece]) {
        for p in l {
            let Piece::Frames(id, l) = p else { continue };
            let usual = self.tracks.iter().find(|t| t.id == *id).map_or(0.0, |t| t.ticks);
            for i in 0..l.len() {
                if l[i].dur >= 0.0 {
                    continue;
                }
                let next = l.get(i + 1).map(|n| n.pts - l[i].pts).filter(|d| *d > 0.0 && *d < 2.0);
                l[i].dur = next.unwrap_or(if usual > 0.0 { usual } else if i > 0 { l[i - 1].dur } else { 0.023 });
            }
        }
    }

    fn raw(&mut self, b: &[u8], out: &mut Vec<Piece>) -> Option<usize> {
        let (mut at, mut l, mut now) = (0usize, Vec::new(), 0.0);
        while b.len() - at >= 10 {
            let x = &b[at..];
            // What is no sound: the name of the song before it or after it, what a radio says first.
            let skip = if x.starts_with(b"ID3") {
                after_id3(x)?
            } else if x.starts_with(b"TAG") {
                128
            } else if x.starts_with(b"ICY ") {
                match x.windows(4).position(|w| w == b"\r\n\r\n") {
                    Some(n) => n + 4,
                    None => break,
                }
            } else {
                0
            };
            if skip > 0 {
                if skip > x.len() {
                    break;
                }
                at += skip;
                continue;
            }
            let (size, dur) = frame(x)?;
            if size > x.len() {
                break;
            }
            l.push(Frame { pts: now, dts: now, dur, key: true });
            now += dur;
            at += size;
        }
        if !self.begun && !l.is_empty() {
            self.begun = true;
            out.push(Piece::Init(0.0, alloc::vec![Track { id: 1, kind: b'a', lang: "und".into(), ..Track::default() }]));
        }
        if !l.is_empty() {
            out.push(Piece::Frames(1, l));
        }
        Some(at)
    }
}
