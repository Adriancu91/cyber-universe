//! Writing WebM files: the Matroska subset WebM uses (EBML, `Segment`, `Info`, `Tracks`, `Cluster`,
//! `SimpleBlock`), written from the public Matroska / WebM specification (IETF RFC 8794 for EBML, the
//! Matroska element list). Made for a recorder: [`header`] once, then [`cluster`]s as frames come; the
//! segment and clusters may be cut anywhere after a cluster, as a live recording is.

use alloc::vec::Vec;

/// One track of the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    /// VP8 pictures of this size.
    Vp8 { w: u32, h: u32 },
    /// Opus sound (always decoded at 48 kHz); `pre_skip` samples at 48 kHz are dropped at the start.
    Opus { channels: u8, input_rate: u32, pre_skip: u16 },
}

/// One frame of one track, ready for a cluster.
#[derive(Clone, Copy, Debug)]
pub struct Block<'a> {
    /// 1-based, in the order of the tracks given to [`header`].
    pub track: u8,
    /// Milliseconds from the start.
    pub time_ms: u64,
    pub key: bool,
    pub data: &'a [u8],
}

fn id(out: &mut Vec<u8>, id: u32) {
    let b = id.to_be_bytes();
    let skip = b.iter().position(|&x| x != 0).unwrap_or(3);
    out.extend_from_slice(&b[skip..]);
}

fn size(out: &mut Vec<u8>, n: u64) {
    let mut len = 1;
    while len < 8 && n >= (1u64 << (7 * len)) - 1 {
        len += 1;
    }
    let v = n | (1u64 << (7 * len));
    out.extend_from_slice(&v.to_be_bytes()[8 - len..]);
}

fn element(out: &mut Vec<u8>, eid: u32, body: &[u8]) {
    id(out, eid);
    size(out, body.len() as u64);
    out.extend_from_slice(body);
}

fn uint(out: &mut Vec<u8>, eid: u32, v: u64) {
    let b = v.to_be_bytes();
    let skip = b.iter().position(|&x| x != 0).unwrap_or(7);
    element(out, eid, &b[skip..]);
}

fn float(out: &mut Vec<u8>, eid: u32, v: f64) {
    element(out, eid, &v.to_bits().to_be_bytes());
}

const UNKNOWN: [u8; 8] = [0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];

/// The start of the file: the EBML header, the segment (of unknown size), its `Info` and `Tracks`.
pub fn header(tracks: &[Track]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut ebml = Vec::new();
    uint(&mut ebml, 0x4286, 1); // EBMLVersion
    uint(&mut ebml, 0x42F7, 1); // EBMLReadVersion
    uint(&mut ebml, 0x42F2, 4); // EBMLMaxIDLength
    uint(&mut ebml, 0x42F3, 8); // EBMLMaxSizeLength
    element(&mut ebml, 0x4282, b"webm"); // DocType
    uint(&mut ebml, 0x4287, 4); // DocTypeVersion
    uint(&mut ebml, 0x4285, 2); // DocTypeReadVersion
    element(&mut out, 0x1A45DFA3, &ebml);
    id(&mut out, 0x18538067); // Segment
    out.extend_from_slice(&UNKNOWN);
    let mut info = Vec::new();
    uint(&mut info, 0x2AD7B1, 1_000_000); // TimestampScale: milliseconds
    element(&mut info, 0x4D80, b"Cyber Universe"); // MuxingApp
    element(&mut info, 0x5741, b"Cyber Universe"); // WritingApp
    element(&mut out, 0x1549A966, &info);
    let mut all = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        let n = i as u64 + 1;
        let mut e = Vec::new();
        uint(&mut e, 0xD7, n); // TrackNumber
        uint(&mut e, 0x73C5, n); // TrackUID
        match *t {
            Track::Vp8 { w, h } => {
                uint(&mut e, 0x83, 1); // TrackType: video
                element(&mut e, 0x86, b"V_VP8");
                let mut v = Vec::new();
                uint(&mut v, 0xB0, w as u64);
                uint(&mut v, 0xBA, h as u64);
                element(&mut e, 0xE0, &v);
            }
            Track::Opus { channels, input_rate, pre_skip } => {
                uint(&mut e, 0x83, 2); // TrackType: audio
                element(&mut e, 0x86, b"A_OPUS");
                uint(&mut e, 0x56AA, pre_skip as u64 * 1_000_000_000 / 48_000); // CodecDelay, ns
                uint(&mut e, 0x56BB, 80_000_000); // SeekPreRoll: 80 ms
                // OpusHead (RFC 7845, 5.1), channel mapping family 0.
                let mut head = Vec::new();
                head.extend_from_slice(b"OpusHead");
                head.push(1);
                head.push(channels);
                head.extend_from_slice(&pre_skip.to_le_bytes());
                head.extend_from_slice(&input_rate.to_le_bytes());
                head.extend_from_slice(&0i16.to_le_bytes());
                head.push(0);
                element(&mut e, 0x63A2, &head); // CodecPrivate
                let mut a = Vec::new();
                float(&mut a, 0xB5, 48_000.0);
                uint(&mut a, 0x9F, channels as u64);
                element(&mut e, 0xE1, &a);
            }
        }
        element(&mut all, 0xAE, &e); // TrackEntry
    }
    element(&mut out, 0x1654AE6B, &all);
    out
}

/// One cluster holding `blocks` (in time order). The cluster starts at the first block's time; a block more
/// than 32 seconds later must go in a new cluster ([`clusters`] does that split).
pub fn cluster(blocks: &[Block]) -> Vec<u8> {
    // (Blocks of two tracks may come a little out of order: the cluster starts at the earliest.)
    let t0 = blocks.iter().map(|b| b.time_ms).min().unwrap_or(0);
    let mut body = Vec::new();
    uint(&mut body, 0xE7, t0); // Timestamp
    for b in blocks {
        let rel = (b.time_ms - t0).min(i16::MAX as u64) as i16;
        let mut sb = Vec::with_capacity(4 + b.data.len());
        size(&mut sb, b.track as u64);
        sb.extend_from_slice(&rel.to_be_bytes());
        sb.push(if b.key { 0x80 } else { 0 });
        sb.extend_from_slice(b.data);
        element(&mut body, 0xA3, &sb); // SimpleBlock
    }
    let mut out = Vec::new();
    element(&mut out, 0x1F43B675, &body);
    out
}

/// The blocks in clusters: a new one at each video key frame at least `every_ms` after the cluster's start,
/// and always before the 16-bit relative time would overflow.
pub fn clusters(blocks: &[Block], every_ms: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..=blocks.len() {
        let split = match blocks.get(i) {
            None => true,
            Some(b) => {
                let d = b.time_ms.saturating_sub(blocks[start].time_ms);
                d > 30_000 || (b.key && d >= every_ms)
            }
        };
        if split && start < i {
            out.extend_from_slice(&cluster(&blocks[start..i]));
            start = i;
        }
    }
    out
}

/// A whole file.
pub fn file(tracks: &[Track], blocks: &[Block]) -> Vec<u8> {
    let mut out = header(tracks);
    out.extend_from_slice(&clusters(blocks, 5_000));
    out
}
