//! Reading WebM / Matroska files: the tracks and the frames of each track with their times, without decoding them.
//! Written from the public Matroska specification (IETF RFC 9559, with EBML from RFC 8794): `Segment`, `Info`
//! (`TimestampScale`, `Duration`), `Tracks` / `TrackEntry`, `Cluster` with `SimpleBlock` and `BlockGroup` / `Block`, the
//! three kinds of lacing, and elements of unknown size (live recordings). Everything else is skipped.
//!
//! Never panics; a file cut anywhere gives what came before the cut.

use alloc::string::String;
use alloc::vec::Vec;

use crate::{Limit, Samples, Sound};

/// What a track carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Audio,
    Other,
}

/// One track of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// As the blocks name it.
    pub number: u64,
    pub kind: Kind,
    /// "V_VP8", "A_OPUS", "A_VORBIS" …
    pub codec: String,
    /// The decoder's setup (`CodecPrivate`): where it lies in the file.
    pub private: Option<(usize, usize)>,
    /// Nanoseconds the decoder adds at the start (`CodecDelay`).
    pub delay_ns: u64,
    /// Nanoseconds a frame lasts, when the file says it (`DefaultDuration`).
    pub frame_ns: Option<u64>,
    /// Pixels (video).
    pub width: u32,
    pub height: u32,
    /// Samples a second and channels (audio).
    pub rate: f64,
    pub channels: u32,
}

/// One frame of one track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Index into [`Film::tracks`].
    pub track: usize,
    /// Nanoseconds from the start of the film (may be below 0 in strange files).
    pub time_ns: i64,
    pub key: bool,
    /// Where its bytes lie in the file.
    pub start: usize,
    pub len: usize,
}

/// What a file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Film {
    pub tracks: Vec<Track>,
    /// All frames, in the order of the file.
    pub frames: Vec<Frame>,
    /// Nanoseconds, from `Info`; else from the last frame.
    pub duration_ns: Option<u64>,
}

impl Film {
    /// The first track of this kind.
    pub fn first(&self, kind: Kind) -> Option<usize> {
        self.tracks.iter().position(|t| t.kind == kind)
    }
    /// The frames of one track, in the order of the file.
    pub fn of(&self, track: usize) -> impl Iterator<Item = &Frame> {
        self.frames.iter().filter(move |f| f.track == track)
    }
    /// Seconds: as `Info` says, else up to the end of the last frame.
    pub fn seconds(&self) -> f64 {
        if let Some(d) = self.duration_ns.filter(|d| *d > 0) {
            return d as f64 / 1e9;
        }
        let mut end = 0i64;
        for f in &self.frames {
            let t = &self.tracks[f.track];
            let last = t.frame_ns.map_or(0, |d| d as i64);
            end = end.max(f.time_ns.saturating_add(last));
        }
        end.max(0) as f64 / 1e9
    }
}

const EBML: u64 = 0x1A45_DFA3;
const SEGMENT: u64 = 0x1853_8067;
const INFO: u64 = 0x1549_A966;
const TRACKS: u64 = 0x1654_AE6B;
const TRACK_ENTRY: u64 = 0xAE;
const VIDEO: u64 = 0xE0;
const AUDIO: u64 = 0xE1;
const CLUSTER: u64 = 0x1F43_B675;
const BLOCK_GROUP: u64 = 0xA0;

/// Is this the start of a Matroska / WebM file?
pub fn is_webm(b: &[u8]) -> bool {
    b.starts_with(&[0x1A, 0x45, 0xDF, 0xA3])
}

/// A variable-size number at `at`: (value, its length). With `id`, the marker bit stays (element IDs); a size of all ones
/// is `u64::MAX` (unknown).
fn vint(b: &[u8], at: usize, id: bool) -> Option<(u64, usize)> {
    let first = *b.get(at)?;
    if first == 0 {
        return None;
    }
    let len = first.leading_zeros() as usize + 1;
    if id && len > 4 {
        return None;
    }
    let mut v = if id { first as u64 } else { (first as u64) & (0xFF >> len) };
    let mut ones = v == (0xFF >> len) as u64;
    for i in 1..len {
        let x = *b.get(at + i)?;
        ones &= x == 0xFF;
        v = v << 8 | x as u64;
    }
    if !id && ones {
        v = u64::MAX;
    }
    Some((v, len))
}

fn uint(d: &[u8]) -> u64 {
    d.iter().take(8).fold(0u64, |a, &x| a << 8 | x as u64)
}

fn float(d: &[u8]) -> Option<f64> {
    match d.len() {
        4 => Some(f32::from_be_bytes([d[0], d[1], d[2], d[3]]) as f64),
        8 => Some(f64::from_be_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]])),
        _ => None,
    }
    .filter(|x| x.is_finite())
}

/// The frames of one block (after the track number, the time and the flags): their (start, length), relative to `body`.
fn laced(b: &[u8], body: usize, end: usize, lacing: u8) -> Option<Vec<(usize, usize)>> {
    if lacing == 0 {
        return Some(alloc::vec![(body, end.checked_sub(body)?)]);
    }
    let count = *b.get(body)? as usize + 1;
    let mut at = body + 1;
    let mut sizes: Vec<usize> = Vec::with_capacity(count);
    match lacing {
        // Xiph: each size as bytes of 255 and a last byte below it.
        1 => {
            for _ in 0..count - 1 {
                let mut n = 0usize;
                loop {
                    let x = *b.get(at)?;
                    at += 1;
                    n = n.checked_add(x as usize)?;
                    if x != 255 {
                        break;
                    }
                }
                sizes.push(n);
            }
        }
        // EBML: the first size, then signed differences.
        3 => {
            if count > 1 {
                let (first, l) = vint(b, at, false)?;
                at += l;
                let mut n = usize::try_from(first).ok()?;
                sizes.push(n);
                for _ in 1..count - 1 {
                    let (raw, l) = vint(b, at, false)?;
                    at += l;
                    let bias = (1i64 << (7 * l - 1)) - 1;
                    let diff = (raw as i64).checked_sub(bias)?;
                    n = usize::try_from((n as i64).checked_add(diff)?).ok()?;
                    sizes.push(n);
                }
            }
        }
        // Fixed: all the same.
        _ => {
            let each = end.checked_sub(at)? / count;
            sizes.resize(count - 1, each);
        }
    }
    let used: usize = sizes.iter().try_fold(0usize, |a, &n| a.checked_add(n))?;
    let last = end.checked_sub(at)?.checked_sub(used)?;
    sizes.push(last);
    let mut out = Vec::with_capacity(count);
    for n in sizes {
        out.push((at, n));
        at += n;
    }
    Some(out)
}

/// Reads the tracks and the frames. `None` = not Matroska, or no track before the end.
pub fn read(b: &[u8]) -> Option<Film> {
    if !is_webm(b) {
        return None;
    }
    let mut film = Film::default();
    let mut scale: u64 = 1_000_000;
    let mut duration: Option<f64> = None;
    let mut cluster_time: i64 = 0;
    let mut entry: Option<Track> = None;
    // (A block of a group: its frames wait for the end of the group, which may say "not a key frame".)
    let mut group: Option<(Vec<Frame>, bool, usize)> = None;
    // Ends of the containers we are in (unknown size = the end of the file).
    let mut open: Vec<(u64, usize)> = Vec::new();
    let mut at = 0usize;
    let mut steps = 0usize;
    while at < b.len() {
        steps += 1;
        if steps > 1 << 26 {
            break;
        }
        // Leave the containers that end here.
        while let Some(&(id, end)) = open.last() {
            if at < end {
                break;
            }
            open.pop();
            close(id, &mut entry, &mut group, &mut film);
        }
        let Some((id, il)) = vint(b, at, true) else { break };
        let Some((size, sl)) = vint(b, at + il, false) else { break };
        let body = at + il + sl;
        let parent_end = open.last().map_or(b.len(), |o| o.1);
        let end = if size == u64::MAX { parent_end } else { usize::try_from(size).ok().and_then(|s| body.checked_add(s)).unwrap_or(usize::MAX).min(b.len()) };
        let container = matches!(id, SEGMENT | INFO | TRACKS | TRACK_ENTRY | VIDEO | AUDIO | CLUSTER | BLOCK_GROUP);
        if container {
            // A cluster of unknown size ends where the next one begins.
            if id == CLUSTER {
                while let Some(&(cid, _)) = open.last() {
                    if cid != CLUSTER && cid != BLOCK_GROUP {
                        break;
                    }
                    open.pop();
                    close(cid, &mut entry, &mut group, &mut film);
                }
                cluster_time = 0;
            }
            match id {
                TRACK_ENTRY => entry = Some(Track { number: 0, kind: Kind::Other, codec: String::new(), private: None, delay_ns: 0, frame_ns: None, width: 0, height: 0, rate: 8000.0, channels: 1 }),
                BLOCK_GROUP => group = Some((Vec::new(), true, 0)),
                _ => {}
            }
            open.push((id, end));
            at = body;
            continue;
        }
        if id == EBML && at == 0 {
            at = end;
            continue;
        }
        let data = b.get(body..end.max(body).min(b.len())).unwrap_or(&[]);
        let inside = open.last().map_or(0, |o| o.0);
        match (inside, id) {
            (INFO, 0x2A_D7B1) => scale = uint(data).clamp(1, 1 << 40),
            (INFO, 0x4489) => duration = float(data),
            (TRACK_ENTRY, 0xD7) => {
                if let Some(t) = &mut entry {
                    t.number = uint(data);
                }
            }
            (TRACK_ENTRY, 0x83) => {
                if let Some(t) = &mut entry {
                    t.kind = match uint(data) {
                        1 => Kind::Video,
                        2 => Kind::Audio,
                        _ => Kind::Other,
                    };
                }
            }
            (TRACK_ENTRY, 0x86) => {
                if let Some(t) = &mut entry {
                    t.codec = data.iter().take(64).take_while(|&&c| c != 0).map(|&c| c as char).collect();
                }
            }
            (TRACK_ENTRY, 0x63A2) => {
                if let Some(t) = &mut entry {
                    t.private = Some((body, data.len()));
                }
            }
            (TRACK_ENTRY, 0x56AA) => {
                if let Some(t) = &mut entry {
                    t.delay_ns = uint(data);
                }
            }
            (TRACK_ENTRY, 0x23_E383) => {
                if let Some(t) = &mut entry {
                    t.frame_ns = Some(uint(data)).filter(|d| *d > 0);
                }
            }
            (VIDEO, 0xB0) => {
                if let Some(t) = &mut entry {
                    t.width = uint(data).min(1 << 16) as u32;
                }
            }
            (VIDEO, 0xBA) => {
                if let Some(t) = &mut entry {
                    t.height = uint(data).min(1 << 16) as u32;
                }
            }
            (AUDIO, 0xB5) => {
                if let Some(t) = &mut entry {
                    if let Some(r) = float(data).filter(|r| *r > 0.0 && *r < 1e7) {
                        t.rate = r;
                    }
                }
            }
            (AUDIO, 0x9F) => {
                if let Some(t) = &mut entry {
                    t.channels = uint(data).clamp(1, 255) as u32;
                }
            }
            (CLUSTER, 0xE7) => cluster_time = uint(data).min(i64::MAX as u64 / 4) as i64,
            (CLUSTER, 0xA3) | (BLOCK_GROUP, 0xA1) => {
                if let Some(l) = block(b, body, end, cluster_time, scale, &film, id == 0xA3) {
                    match &mut group {
                        Some(g) if id == 0xA1 => g.0.extend(l),
                        _ => film.frames.extend(l),
                    }
                }
            }
            // A reference to another frame: not a key frame.
            (BLOCK_GROUP, 0xFB) => {
                if let Some(g) = &mut group {
                    g.1 = false;
                }
            }
            _ => {}
        }
        if end <= at {
            break;
        }
        at = end;
    }
    while let Some((id, _)) = open.pop() {
        close(id, &mut entry, &mut group, &mut film);
    }
    if film.tracks.is_empty() {
        return None;
    }
    film.duration_ns = duration.filter(|d| *d > 0.0).map(|d| (d * scale as f64).min(1e18) as u64);
    Some(film)
}

fn close(id: u64, entry: &mut Option<Track>, group: &mut Option<(Vec<Frame>, bool, usize)>, film: &mut Film) {
    match id {
        TRACK_ENTRY => {
            if let Some(t) = entry.take() {
                if t.number > 0 && !film.tracks.iter().any(|x| x.number == t.number) && film.tracks.len() < 64 {
                    film.tracks.push(t);
                }
            }
        }
        BLOCK_GROUP => {
            if let Some((mut l, key, _)) = group.take() {
                for f in &mut l {
                    f.key = key;
                }
                film.frames.extend(l);
            }
        }
        _ => {}
    }
}

/// The frames of one block.
fn block(b: &[u8], body: usize, end: usize, cluster: i64, scale: u64, film: &Film, simple: bool) -> Option<Vec<Frame>> {
    let (n, l) = vint(b, body, false)?;
    let track = film.tracks.iter().position(|t| t.number == n)?;
    let rel = i16::from_be_bytes([*b.get(body + l)?, *b.get(body + l + 1)?]) as i64;
    let flags = *b.get(body + l + 2)?;
    let key = !simple || flags & 0x80 != 0;
    let start = (cluster + rel).saturating_mul(scale as i64);
    let parts = laced(b, body + l + 3, end, (flags >> 1) & 3)?;
    let each = film.tracks[track].frame_ns.unwrap_or(0) as i64;
    Some(parts.into_iter().enumerate().filter(|(_, (s, n))| s + n <= b.len()).map(|(i, (s, n))| Frame { track, time_ns: start.saturating_add(each.saturating_mul(i as i64)), key, start: s, len: n }).collect())
}

/// The three Vorbis headers of a `CodecPrivate` (Xiph lacing: count − 1, the sizes, the headers).
fn xiph_headers(p: &[u8]) -> Option<[&[u8]; 3]> {
    if *p.first()? != 2 {
        return None;
    }
    let parts = laced(p, 0, p.len(), 1)?;
    let get = |i: usize| parts.get(i).and_then(|&(s, n)| p.get(s..s + n));
    Some([get(0)?, get(1)?, get(2)?])
}

/// The sound of the first audio track that is Opus (CELT) or Vorbis, decoded whole; `None` = no such track, or broken
/// before its first sample. The start is where the film's time 0 is (the decoder's delay taken away).
pub fn sound(film: &Film, b: &[u8], limit: Limit) -> Option<Sound> {
    let ti = film.first(Kind::Audio)?;
    let t = &film.tracks[ti];
    let private = t.private.and_then(|(s, n)| b.get(s..s + n));
    let packets = film.of(ti).filter_map(|f| b.get(f.start..f.start + f.len));
    let first_ns = film.of(ti).next().map_or(0, |f| f.time_ns);
    match t.codec.as_str() {
        "A_OPUS" => {
            let ch = (t.channels as usize).clamp(1, 2);
            let mut d = crate::opus_dec::Decoder::new(ch);
            let mut out = alloc::vec![Vec::new(); ch];
            let most = limit.samples / ch;
            // The pre-skip: `CodecDelay`, else the one of the Opus head.
            let pre = if t.delay_ns > 0 { (t.delay_ns as u128 * 48 / 1_000_000) as usize } else { private.filter(|p| p.len() >= 12).map_or(0, |p| u16::from_le_bytes([p[10], p[11]]) as usize) };
            let mut any = false;
            for p in packets {
                if !d.packet(p, &mut out) {
                    if !any {
                        return None;
                    }
                    break;
                }
                any = true;
                if out[0].len() > most + pre {
                    break;
                }
            }
            for c in &mut out {
                let skip = pre.min(c.len());
                c.drain(..skip);
                c.truncate(most);
            }
            Some(Sound { rate: 48_000, samples: Samples::Float(pad_start(out, first_ns, 48_000.0)) })
        }
        "A_VORBIS" => {
            let [id, _, setup] = xiph_headers(private?)?;
            let mut d = crate::vorbis::Decoder::new(id, setup)?;
            let ch = id.get(11).map_or(1, |&c| c.max(1) as usize);
            let rate = id.get(12..16).map_or(0, |r| u32::from_le_bytes([r[0], r[1], r[2], r[3]]));
            if rate == 0 {
                return None;
            }
            let mut out = alloc::vec![Vec::new(); ch];
            let most = limit.samples / ch;
            for p in packets {
                // (A packet that is no audio is left out.)
                d.packet(p, &mut out);
                if out[0].len() > most {
                    break;
                }
            }
            for c in &mut out {
                c.truncate(most);
            }
            if out[0].is_empty() {
                return None;
            }
            // (Vorbis gives the channels in its own order.)
            let order = crate::vorbis::wave_order(ch);
            let out = if order.len() == ch { order.iter().map(|&i| core::mem::take(&mut out[i])).collect() } else { out };
            Some(Sound { rate, samples: Samples::Float(pad_start(out, first_ns, rate as f64)) })
        }
        _ => None,
    }
}

/// A first frame later than 0: silence before it.
fn pad_start(mut ch: Vec<Vec<f32>>, first_ns: i64, rate: f64) -> Vec<Vec<f32>> {
    let n = ((first_ns.max(0) as f64 / 1e9) * rate + 0.5) as usize;
    if n > 0 && n < 1 << 24 {
        for c in &mut ch {
            let mut v = alloc::vec![0.0; n];
            v.extend_from_slice(c);
            *c = v;
        }
    }
    ch
}
