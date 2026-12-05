//! AVI films (P6-TUF-24 step 4), from Microsoft's public AVI RIFF and OpenDML descriptions: the main header, the stream
//! headers and formats, the `movi` list (with `rec ` lists and AVIX extension parts). Video: Motion JPEG (`MJPG`, each
//! frame a JPEG picture; frames without Huffman tables get the standard ones of ITU-T T.81 Annex K.3, as MJPEG cameras
//! expect). Sound: PCM (8 or 16 bits), handed to the player as a `wav::Pcm`.

use crate::wav::Pcm;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub struct Avi {
    pub width: usize,
    pub height: usize,
    /// Frames per second as rate / scale (from the video stream header).
    pub rate: u32,
    pub scale: u32,
    pub codec: [u8; 4],
    /// (offset, length) of each video frame in the file.
    pub frames: Vec<(usize, usize)>,
    pub sound: Option<Pcm>,
}

impl Avi {
    pub fn fps(&self) -> f64 {
        self.rate as f64 / self.scale.max(1) as f64
    }
    pub fn seconds(&self) -> f64 {
        self.frames.len() as f64 / self.fps().max(0.001)
    }
}

fn u16le(d: &[u8], at: usize) -> u32 {
    d.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as u32)
}
fn u32le(d: &[u8], at: usize) -> u32 {
    d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

struct Stream {
    kind: [u8; 4],
    handler: [u8; 4],
    scale: u32,
    rate: u32,
    format: Vec<u8>,
}

/// Walks the chunks of `d[from..to]`, calling `f(id, list type or [0; 4], body start, body end)`.
fn chunks(d: &[u8], from: usize, to: usize, f: &mut dyn FnMut(&[u8], [u8; 4], usize, usize)) {
    let mut at = from;
    while at + 8 <= to {
        let id = &d[at..at + 4];
        let len = u32le(d, at + 4) as usize;
        let end = (at + 8).saturating_add(len).min(to);
        if id == b"LIST" || id == b"RIFF" {
            let kind: [u8; 4] = d.get(at + 8..at + 12).map_or([0; 4], |k| [k[0], k[1], k[2], k[3]]);
            f(id, kind, (at + 12).min(end), end);
        } else {
            f(id, [0; 4], at + 8, end);
        }
        at = (at + 8).saturating_add(len).saturating_add(len & 1);
    }
}

pub fn parse(d: &[u8]) -> Result<Avi, String> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"AVI " {
        return Err(String::from("nu e un film AVI (lipseste RIFF / AVI)"));
    }
    let mut streams: Vec<Stream> = Vec::new();
    let mut main = (0usize, 0usize);
    let mut movi: Vec<(usize, usize)> = Vec::new();
    // Top level: RIFF AVI and any RIFF AVIX parts after it.
    chunks(d, 0, d.len(), &mut |id, kind, s, e| {
        if id != b"RIFF" || !(kind == *b"AVI " || kind == *b"AVIX") {
            return;
        }
        chunks(d, s, e, &mut |id, kind, s, e| {
            if id == b"LIST" && kind == *b"hdrl" {
                chunks(d, s, e, &mut |id, kind, s, e| {
                    if id == b"avih" {
                        main = (u32le(d, s + 32) as usize, u32le(d, s + 36) as usize);
                    } else if id == b"LIST" && kind == *b"strl" {
                        let mut st = Stream { kind: [0; 4], handler: [0; 4], scale: 1, rate: 0, format: Vec::new() };
                        chunks(d, s, e, &mut |id, _, s, e| {
                            if id == b"strh" && e >= s + 28 {
                                st.kind.copy_from_slice(&d[s..s + 4]);
                                st.handler.copy_from_slice(&d[s + 4..s + 8]);
                                st.scale = u32le(d, s + 20);
                                st.rate = u32le(d, s + 24);
                            } else if id == b"strf" {
                                st.format = d[s..e].to_vec();
                            }
                        });
                        streams.push(st);
                    }
                });
            } else if id == b"LIST" && kind == *b"movi" {
                movi.push((s, e));
            }
        });
    });
    let video = streams.iter().position(|s| &s.kind == b"vids").ok_or("filmul AVI nu are imagine (niciun flux vids)")?;
    let v = &streams[video];
    // The codec: the format's biCompression, else the stream handler.
    let mut codec = [0u8; 4];
    if v.format.len() >= 20 {
        codec.copy_from_slice(&v.format[16..20]);
    } else {
        codec = v.handler;
    }
    let up = |c: [u8; 4]| c.map(|b| b.to_ascii_uppercase());
    if up(codec) != *b"MJPG" && up(v.handler) != *b"MJPG" {
        let name: String = codec.iter().map(|&b| if b.is_ascii_graphic() { b as char } else { '?' }).collect();
        return Err(format!("film comprimat cu {}: stiu doar Motion JPEG (MJPG)", name));
    }
    let (mut width, mut height) = main;
    if v.format.len() >= 12 {
        width = u32le(&v.format, 4) as usize;
        height = (u32le(&v.format, 8) as i32).unsigned_abs() as usize;
    }
    let audio = streams.iter().position(|s| &s.kind == b"auds");
    let mut frames = Vec::new();
    let mut sound_bytes: Vec<u8> = Vec::new();
    let tag = |n: usize| -> [u8; 2] {
        let hex = b"0123456789abcdef";
        [hex[(n >> 4) & 15], hex[n & 15]]
    };
    let (vt, at) = (tag(video), audio.map(tag));
    for &(s, e) in &movi {
        collect(d, s, e, vt, at, &mut frames, &mut sound_bytes);
    }
    if frames.is_empty() {
        return Err(String::from("filmul AVI nu are cadre"));
    }
    let sound = match audio.map(|i| &streams[i]) {
        Some(a) if a.format.len() >= 16 && u16le(&a.format, 0) == 1 && !sound_bytes.is_empty() => {
            let (channels, rate, bits) = (u16le(&a.format, 2) as u16, u32le(&a.format, 4), u16le(&a.format, 14) as u16);
            if channels == 0 || rate == 0 || !(bits == 8 || bits == 16) {
                None
            } else {
                let w = bits as usize / 8;
                let n = sound_bytes.len() / w / channels as usize * channels as usize;
                let samples = (0..n)
                    .map(|i| {
                        let s = &sound_bytes[i * w..i * w + w];
                        if bits == 8 { s[0] as i32 - 128 } else { i16::from_le_bytes([s[0], s[1]]) as i32 }
                    })
                    .collect();
                Some(Pcm { rate, channels, bits, kind: format!("PCM {} biti", bits), samples })
            }
        }
        _ => None,
    };
    Ok(Avi { width, height, rate: v.rate.max(1), scale: v.scale.max(1), codec, frames, sound })
}

/// The video frames and the sound of a `movi` list (and of the `rec ` lists inside it).
fn collect(d: &[u8], s: usize, e: usize, vt: [u8; 2], at: Option<[u8; 2]>, frames: &mut Vec<(usize, usize)>, sound: &mut Vec<u8>) {
    chunks(d, s, e, &mut |id, kind, s, e| {
        if id == b"LIST" && kind == *b"rec " {
            collect(d, s, e, vt, at, frames, sound);
        } else if id[0..2] == vt && (&id[2..4] == b"dc" || &id[2..4] == b"db") {
            if e > s {
                frames.push((s, e - s));
            }
        } else if Some([id[0], id[1]]) == at && &id[2..4] == b"wb" {
            sound.extend_from_slice(&d[s..e]);
        }
    });
}

/// The standard Huffman tables (T.81 Annex K.3: luminance and chrominance, DC and AC) as one DHT segment.
const STANDARD_DHT: &[u8] = &[
    0xFF, 0xC4, 0x01, 0xA2, // marker, length 418
    0x00, 0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
    0x01, 0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
    0x10, 0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7D,
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32,
    0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16,
    0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45,
    0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94,
    0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6,
    0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8,
    0xD9, 0xDA, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
    0x11, 0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77,
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81,
    0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33, 0x52, 0xF0, 0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34,
    0xE1, 0x25, 0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44,
    0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92,
    0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4,
    0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6,
    0xD7, 0xD8, 0xD9, 0xDA, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];

/// A frame as a complete JPEG: the standard Huffman tables put in when the frame has none (before its first scan).
pub fn frame_jpeg(d: &[u8], at: usize, len: usize) -> Vec<u8> {
    let f = &d[at..(at + len).min(d.len())];
    let mut i = 2;
    let mut has_dht = false;
    // Walk the marker segments up to the first scan.
    while i + 4 <= f.len() && f[i] == 0xFF {
        let m = f[i + 1];
        if m == 0xC4 {
            has_dht = true;
        }
        if m == 0xDA {
            break;
        }
        i += 2 + ((f[i + 2] as usize) << 8 | f[i + 3] as usize);
    }
    if has_dht || f.len() < 2 {
        return f.to_vec();
    }
    let mut out = Vec::with_capacity(f.len() + STANDARD_DHT.len());
    out.extend_from_slice(&f[..2]);
    out.extend_from_slice(STANDARD_DHT);
    out.extend_from_slice(&f[2..]);
    out
}
