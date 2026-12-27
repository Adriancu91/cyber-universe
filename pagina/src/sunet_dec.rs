//! The sound decoders of WebCodecs (`AudioDecoder`, 87-decodor-sunet.js), on those of `cyber_media`: Opus (the CELT
//! layer; one stream or several, RFC 7845 5.1.1), Vorbis, FLAC, and linear / G.711 PCM. Each packet gives its samples, one
//! list per channel.

use alloc::vec::Vec;

enum Kind {
    /// The streams: (decoder, channels it gives) and for each output channel (stream, channel in it), or none (silent).
    Opus { streams: Vec<cyber_media::opus_dec::Decoder>, map: Vec<Option<(usize, usize)>>, coupled: usize, pre: usize },
    /// The decoder, its channels, and its two headers (to begin again).
    Vorbis(cyber_media::vorbis::Decoder, usize, Vec<u8>, Vec<u8>),
    Flac(Vec<u8>),
    Pcm(&'static str),
}

pub struct Decoder {
    kind: Kind,
    pub channels: usize,
    pub rate: f64,
    /// Samples at the start still to be left out (Opus pre-skip, asked for).
    skip: usize,
    /// Vorbis: half the short block, which the first packet never gives out (seconds).
    half: f64,
}

/// Can we decode this codec (and so many channels)?
pub fn supported(codec: &str, channels: u32) -> bool {
    match codec {
        "opus" => (1..=255).contains(&channels),
        "vorbis" | "flac" => (1..=8).contains(&channels),
        "pcm-u8" | "pcm-s16" | "pcm-s24" | "pcm-s32" | "pcm-f32" | "ulaw" | "alaw" => (1..=32).contains(&channels),
        _ => false,
    }
}

/// The length of a frame in a self-delimited or code 2 / 3 packet (RFC 6716 3.2.1): (length, bytes it took).
fn length(b: &[u8], at: usize) -> Option<(usize, usize)> {
    let x = *b.get(at)? as usize;
    if x < 252 { Some((x, 1)) } else { Some((x + 4 * *b.get(at + 1)? as usize, 2)) }
}

/// One self-delimited Opus packet at the start of `b` (RFC 6716 appendix B) made a plain one: (the packet, bytes used).
fn undelimit(b: &[u8]) -> Option<(Vec<u8>, usize)> {
    let toc = *b.first()?;
    let mut out = alloc::vec![toc];
    match toc & 3 {
        0 | 1 => {
            let (n, l) = length(b, 1)?;
            let total = if toc & 3 == 0 { n } else { 2 * n };
            out.extend_from_slice(b.get(1 + l..1 + l + total)?);
            Some((out, 1 + l + total))
        }
        2 => {
            let (n1, l1) = length(b, 1)?;
            let (n2, l2) = length(b, 1 + l1)?;
            out.extend_from_slice(b.get(1..1 + l1)?);
            let at = 1 + l1 + l2;
            out.extend_from_slice(b.get(at..at + n1 + n2)?);
            Some((out, at + n1 + n2))
        }
        _ => {
            let c = *b.get(1)?;
            let (count, vbr, padded) = ((c & 63) as usize, c & 128 != 0, c & 64 != 0);
            if count == 0 {
                return None;
            }
            out.push(c & !64);
            let mut at = 2;
            let mut pad = 0usize;
            if padded {
                loop {
                    let x = *b.get(at)? as usize;
                    at += 1;
                    pad += if x == 255 { 254 } else { x };
                    if x != 255 {
                        break;
                    }
                }
            }
            let mut sizes = Vec::new();
            if vbr {
                for _ in 0..count - 1 {
                    let (n, l) = length(b, at)?;
                    out.extend_from_slice(b.get(at..at + l)?);
                    sizes.push(n);
                    at += l;
                }
                let (n, l) = length(b, at)?;
                sizes.push(n);
                at += l;
            } else {
                let (n, l) = length(b, at)?;
                at += l;
                sizes.resize(count, n);
            }
            let total: usize = sizes.iter().sum();
            out.extend_from_slice(b.get(at..at + total)?);
            Some((out, at + total + pad))
        }
    }
}

impl Decoder {
    /// A decoder for this configuration; `None` = the description does not fit (or is missing where it is needed).
    pub fn new(codec: &str, rate: f64, channels: u32, description: Option<&[u8]>) -> Option<Decoder> {
        let ch = channels as usize;
        let mut half = 0.0;
        let (kind, rate, channels) = match codec {
            "opus" => {
                // An OpusHead (RFC 7845 5.1); without one, mono or stereo in one stream.
                let (ch, pre, streams, coupled, map) = match description {
                    Some(d) if !d.is_empty() => {
                        if d.len() < 19 || !d.starts_with(b"OpusHead") {
                            return None;
                        }
                        let ch = d[9] as usize;
                        let pre = u16::from_le_bytes([d[10], d[11]]) as usize;
                        match d[18] {
                            0 if (1..=2).contains(&ch) => (ch, pre, 1, ch - 1, (0..ch).map(|c| Some((0, c))).collect::<Vec<_>>()),
                            1 | 255 if d.len() >= 21 + ch => {
                                let (n, m) = (d[19] as usize, d[20] as usize);
                                if n == 0 || m > n || n + m > 255 {
                                    return None;
                                }
                                let map: Vec<Option<(usize, usize)>> = d[21..21 + ch]
                                    .iter()
                                    .map(|&k| {
                                        let k = k as usize;
                                        if k == 255 {
                                            None
                                        } else if k < 2 * m {
                                            Some((k / 2, k % 2))
                                        } else {
                                            (k - m < n).then_some((k - m, 0))
                                        }
                                    })
                                    .collect();
                                (ch, pre, n, m, map)
                            }
                            _ => return None,
                        }
                    }
                    _ if (1..=2).contains(&ch) => (ch, 0, 1, ch - 1, (0..ch).map(|c| Some((0, c))).collect()),
                    _ => return None,
                };
                let decoders = (0..streams).map(|s| cyber_media::opus_dec::Decoder::new(if s < coupled { 2 } else { 1 })).collect();
                (Kind::Opus { streams: decoders, map, coupled, pre }, 48_000.0, ch)
            }
            "vorbis" => {
                // Xiph lacing of the three headers (as in WebM's CodecPrivate).
                let d = description?;
                if d.first() != Some(&2) {
                    return None;
                }
                let mut at = 1;
                let mut sizes = [0usize; 2];
                for s in &mut sizes {
                    loop {
                        let x = *d.get(at)? as usize;
                        at += 1;
                        *s += x;
                        if x != 255 {
                            break;
                        }
                    }
                }
                let id = d.get(at..at + sizes[0])?;
                let setup = d.get(at + sizes[0] + sizes[1]..)?;
                let dec = cyber_media::vorbis::Decoder::new(id, setup)?;
                let ch = *id.get(11)? as usize;
                let r = u32::from_le_bytes(id.get(12..16)?.try_into().ok()?) as f64;
                if ch == 0 || r <= 0.0 {
                    return None;
                }
                half = (1u32 << (id.get(28).map_or(8, |b| b & 15).clamp(6, 13))) as f64 / 2.0 / r;
                (Kind::Vorbis(dec, ch, id.to_vec(), setup.to_vec()), r, ch)
            }
            "flac" => {
                // "fLaC" and the metadata blocks; only STREAMINFO (the first, 34 bytes) is needed: it is kept alone, marked last.
                let d = description?;
                if d.get(..4)? != b"fLaC" || d.get(4)? & 0x7F != 0 {
                    return None;
                }
                let mut head = b"fLaC".to_vec();
                head.extend_from_slice(&[0x80, 0, 0, 34]);
                head.extend_from_slice(d.get(8..42)?);
                let (info, _) = cyber_media::flac::info(&head)?;
                (Kind::Flac(head), info.rate as f64, info.channels as usize)
            }
            "pcm-u8" | "pcm-s16" | "pcm-s24" | "pcm-s32" | "pcm-f32" | "ulaw" | "alaw" => {
                let k = ["pcm-u8", "pcm-s16", "pcm-s24", "pcm-s32", "pcm-f32", "ulaw", "alaw"].into_iter().find(|k| *k == codec)?;
                (Kind::Pcm(k), rate, ch)
            }
            _ => return None,
        };
        if channels == 0 {
            return None;
        }
        Some(Decoder { kind, channels, rate, skip: 0, half })
    }

    /// A stream that begins before time 0: leave out the decoder's delay (Opus pre-skip); how many seconds later its first
    /// samples are (for Vorbis, the half block that its first packet does not give out).
    pub fn skip_start(&mut self) -> f64 {
        if let Kind::Opus { pre, .. } = &self.kind {
            self.skip = *pre;
            return *pre as f64 / 48_000.0;
        }
        self.half
    }

    /// After a flush the decoder begins again (a Vorbis stream needs its first packet again).
    pub fn flush(&mut self) {
        match &mut self.kind {
            Kind::Vorbis(d, _, id, setup) => {
                if let Some(n) = cyber_media::vorbis::Decoder::new(id, setup) {
                    *d = n;
                }
            }
            Kind::Opus { streams, coupled, .. } => {
                for (i, d) in streams.iter_mut().enumerate() {
                    *d = cyber_media::opus_dec::Decoder::new(if i < *coupled { 2 } else { 1 });
                }
            }
            _ => {}
        }
        self.skip = 0;
    }

    /// One packet → its samples (each channel as many), possibly none; `None` = broken.
    pub fn packet(&mut self, p: &[u8]) -> Option<Vec<Vec<f32>>> {
        let ch = self.channels;
        let mut out: Vec<Vec<f32>> = alloc::vec![Vec::new(); ch];
        match &mut self.kind {
            Kind::Opus { streams, map, coupled, .. } => {
                let mut got: Vec<Vec<Vec<f32>>> = Vec::with_capacity(streams.len());
                let mut at = 0;
                let n = streams.len();
                for (i, d) in streams.iter_mut().enumerate() {
                    let rest = p.get(at..)?;
                    let packet = if i + 1 < n {
                        let (q, used) = undelimit(rest)?;
                        at += used;
                        q
                    } else {
                        rest.to_vec()
                    };
                    let mut pcm = alloc::vec![Vec::new(); if i < *coupled { 2 } else { 1 }];
                    if !d.packet(&packet, &mut pcm) {
                        return None;
                    }
                    got.push(pcm);
                }
                let len = got.first().and_then(|g| g.first()).map_or(0, Vec::len);
                for (c, m) in map.iter().enumerate() {
                    out[c] = match m {
                        Some((s, k)) => got.get(*s).and_then(|g| g.get(*k)).cloned().unwrap_or_else(|| alloc::vec![0.0; len]),
                        None => alloc::vec![0.0; len],
                    };
                    out[c].resize(len, 0.0);
                }
            }
            Kind::Vorbis(d, n, _, _) => {
                let mut pcm = alloc::vec![Vec::new(); *n];
                d.packet(p, &mut pcm);
                let order = cyber_media::vorbis::wave_order(*n);
                for (c, o) in out.iter_mut().enumerate() {
                    let from = if order.len() == *n { order[c] } else { c };
                    *o = pcm.get(from).cloned().unwrap_or_default();
                }
            }
            Kind::Flac(head) => {
                // FLAC frames stand alone: the stream's head and this frame make a file of one frame.
                let mut file = head.clone();
                file.extend_from_slice(p);
                let s = cyber_media::flac::decode(&file, cyber_media::Limit::default())?;
                for (o, c) in out.iter_mut().zip(s.to_f32()) {
                    *o = c;
                }
            }
            Kind::Pcm(k) => {
                let size = match *k {
                    "pcm-s16" => 2,
                    "pcm-s24" => 3,
                    "pcm-s32" | "pcm-f32" => 4,
                    _ => 1,
                };
                for (i, s) in p.chunks_exact(size).enumerate() {
                    let v = match *k {
                        "pcm-u8" => (s[0] as f32 - 128.0) / 128.0,
                        "pcm-s16" => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                        "pcm-s24" => ((i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f64 / 8_388_608.0) as f32,
                        "pcm-s32" => (i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f64 / 2_147_483_648.0) as f32,
                        "pcm-f32" => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                        "ulaw" => ulaw(s[0]),
                        _ => alaw(s[0]),
                    };
                    out[i % ch].push(v);
                }
                let frames = out.iter().map(Vec::len).min().unwrap_or(0);
                for o in &mut out {
                    o.truncate(frames);
                }
            }
        }
        if self.skip > 0 {
            let cut = self.skip.min(out.first().map_or(0, Vec::len));
            for o in &mut out {
                o.drain(..cut);
            }
            self.skip -= cut;
        }
        Some(out)
    }
}

/// G.711 µ-law (ITU-T G.711), to −1 … 1.
fn ulaw(b: u8) -> f32 {
    let b = !b;
    let t = ((((b & 0x0F) as i32) << 3) + 0x84) << ((b & 0x70) >> 4);
    let v = if b & 0x80 != 0 { 0x84 - t } else { t - 0x84 };
    v as f32 / 32768.0
}

/// G.711 A-law, to −1 … 1.
fn alaw(b: u8) -> f32 {
    let b = b ^ 0x55;
    let seg = ((b & 0x70) >> 4) as i32;
    let mut t = ((b & 0x0F) as i32) << 4;
    t = match seg {
        0 => t + 8,
        1 => t + 0x108,
        _ => (t + 0x108) << (seg - 1),
    };
    let v = if b & 0x80 != 0 { t } else { -t };
    v as f32 / 32768.0
}

// ---------------------------------------------------------------------------------------------------------
// The Opus encoder of WebCodecs (`AudioEncoder`, 87-codor-sunet.js), on the CELT encoder of `cyber_media`.

/// One stream of Opus for `AudioEncoder`: the sound brought to 48 kHz, cut in 20 ms frames, so many frames to a packet.
pub struct Encoder {
    enc: cyber_media::opus::Encoder,
    /// The rate of what comes in.
    pub rate: f64,
    pub channels: usize,
    /// Samples at `rate` not used yet, one list per channel, and where we are between the first two.
    inbuf: Vec<Vec<f32>>,
    pos: f64,
    /// At 48 kHz, interleaved, waiting for a whole frame.
    pend: Vec<f32>,
    /// Frames to a packet.
    group: usize,
    /// Frames made, waiting for their packet.
    held: Vec<Vec<u8>>,
    held_silent: bool,
    /// Discontinuous transmission: a packet of only silence is not given out.
    dtx: bool,
    /// Something was given since the last flush (which then covers the decoder's delay too).
    fresh: bool,
}

impl Encoder {
    /// Frames of 120 << `lm` samples (2.5 … 20 ms), `group` of them to a packet (at most 120 ms).
    pub fn new(rate: f64, channels: usize, bitrate: u32, lm: u8, group: usize, dtx: bool, vbr: bool) -> Option<Encoder> {
        if !(rate >= 3000.0 && rate <= 384_000.0) || !(1..=2).contains(&channels) || lm > 3 || group == 0 || (group * 120) << lm > 5760 {
            return None;
        }
        let mut enc = cyber_media::opus::Encoder::with_frame(channels as u8, bitrate, lm)?;
        enc.vbr = vbr;
        Some(Encoder { enc, rate, channels, inbuf: alloc::vec![Vec::new(); channels], pos: 0.0, pend: Vec::new(), group, held: Vec::new(), held_silent: true, dtx, fresh: false })
    }

    /// The OpusHead of the stream (RFC 7845 5.1), the `description` of its decoder.
    pub fn head(&self) -> Vec<u8> {
        let mut h = Vec::with_capacity(19);
        h.extend_from_slice(b"OpusHead");
        h.push(1);
        h.push(self.channels as u8);
        h.extend_from_slice(&(cyber_media::opus::DELAY as u16).to_le_bytes());
        h.extend_from_slice(&(self.rate as u32).to_le_bytes());
        h.extend_from_slice(&0i16.to_le_bytes());
        h.push(0);
        h
    }

    /// More samples, one list per channel (all of the same length). The packets made: `None` = one left out (DTX).
    pub fn feed(&mut self, ch: &[Vec<f32>]) -> Vec<Option<Vec<u8>>> {
        let c = self.channels;
        let step = self.rate / 48_000.0;
        self.fresh |= ch.first().is_some_and(|x| !x.is_empty());
        for (b, x) in self.inbuf.iter_mut().zip(ch) {
            b.extend_from_slice(x);
        }
        let n = self.inbuf.iter().map(Vec::len).min().unwrap_or(0);
        loop {
            let i = self.pos as usize;
            if i >= n {
                break;
            }
            let f = (self.pos - i as f64) as f32;
            // (Between the last sample and one still to come: later.)
            if f != 0.0 && i + 1 >= n {
                break;
            }
            for k in 0..c {
                let b = &self.inbuf[k];
                let a = b[i];
                self.pend.push(if f == 0.0 { a } else { a + (b[i + 1] - a) * f });
            }
            self.pos += step;
        }
        let used = (self.pos as usize).min(n);
        for b in self.inbuf.iter_mut() {
            b.drain(..used.min(b.len()));
        }
        self.pos -= used as f64;
        self.frames(false)
    }

    /// The rest, made whole with silence (and enough to cover the decoder's delay); then it begins again.
    pub fn flush(&mut self) -> Vec<Option<Vec<u8>>> {
        let c = self.channels;
        // (What is left between two samples: the last one.)
        let n = self.inbuf.iter().map(Vec::len).min().unwrap_or(0);
        if self.pos < n as f64 {
            for k in 0..c {
                self.pend.push(self.inbuf[k].get(self.pos as usize).copied().unwrap_or(0.0));
            }
        }
        self.inbuf.iter_mut().for_each(Vec::clear);
        self.pos = 0.0;
        let out = self.frames(true);
        self.fresh = false;
        out
    }

    fn frames(&mut self, last: bool) -> Vec<Option<Vec<u8>>> {
        let c = self.channels;
        let step = self.enc.frame() * c;
        let packet = step * self.group;
        if last && self.fresh {
            // (Whole packets, and the decoder's delay heard too.)
            let have = self.pend.len() + self.held.len() * step;
            let want = (have + cyber_media::opus::DELAY * c).div_ceil(packet) * packet;
            self.pend.resize(want - self.held.len() * step, 0.0);
        }
        let mut out = Vec::new();
        while self.pend.len() >= step {
            let p = self.enc.encode(&self.pend[..step]);
            self.held_silent &= self.enc.was_silent;
            self.pend.drain(..step);
            self.held.push(p);
            if self.held.len() == self.group {
                let frames = core::mem::take(&mut self.held);
                let silent = core::mem::replace(&mut self.held_silent, true);
                out.push(if silent && self.dtx { None } else { Some(pack(frames)) });
            }
        }
        out
    }
}

/// Frames of one configuration (each a whole packet of code 0) as one packet: as it is, or of code 3 (RFC 6716 3.2.5),
/// with the lengths when they differ.
fn pack(mut frames: Vec<Vec<u8>>) -> Vec<u8> {
    if frames.len() == 1 {
        return frames.pop().unwrap_or_default();
    }
    let toc = frames.first().and_then(|f| f.first()).copied().unwrap_or(0xF8);
    let same = frames.iter().all(|f| f.len() == frames[0].len());
    let mut p = alloc::vec![(toc & !3) | 3, frames.len() as u8 | if same { 0 } else { 0x80 }];
    if !same {
        for f in &frames[..frames.len() - 1] {
            let n = f.len().saturating_sub(1);
            if n < 252 {
                p.push(n as u8);
            } else {
                p.push((252 + (n - 252) % 4) as u8);
                p.push(((n - 252) / 4) as u8);
            }
        }
    }
    for f in &frames {
        p.extend_from_slice(f.get(1..).unwrap_or(&[]));
    }
    p
}
