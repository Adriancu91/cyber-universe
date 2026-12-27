//! Sounds and films decoded from their bytes into samples and frames, written from the public standards (see
//! `PROVENIENTA.md`). Only computing: putting the result on a screen or a sound card is the host's.
//!
//! Never panics, whatever the bytes are; every decoder takes a [`Limit`] so that a small file cannot ask for
//! an unbounded amount of memory.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;

mod bits;
pub mod flac;
pub mod jpeg;
mod num;
pub mod ogg;
pub mod opus;
pub mod opus_dec;
mod opus_tables;
pub mod vorbis;
pub mod vp8;
pub mod vp8_dec;
mod vp8_tables;
pub mod wav;
pub mod webm;
pub mod webm_dec;

/// How much a decoder may produce.
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    /// Samples, all channels counted.
    pub samples: usize,
}

impl Default for Limit {
    fn default() -> Limit {
        // 2^27 samples = 512 MiB of f32: about 12 minutes of 5.1 at 48 kHz.
        Limit { samples: 1 << 27 }
    }
}

/// The samples of a sound, one list per channel.
#[derive(Clone, Debug, PartialEq)]
pub enum Samples {
    /// Whole numbers of `bits` bits (signed: `-2^(bits-1) ..= 2^(bits-1)-1`).
    Int { bits: u32, ch: Vec<Vec<i32>> },
    /// Floating point, as stored (normally -1 to 1).
    Float(Vec<Vec<f32>>),
    /// Floating point, 64 bits.
    Double(Vec<Vec<f64>>),
}

/// A decoded sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    /// Frames per second.
    pub rate: u32,
    pub samples: Samples,
}

impl Sound {
    pub fn channels(&self) -> usize {
        match &self.samples {
            Samples::Int { ch, .. } => ch.len(),
            Samples::Float(ch) => ch.len(),
            Samples::Double(ch) => ch.len(),
        }
    }
    /// Frames (samples per channel).
    pub fn frames(&self) -> usize {
        match &self.samples {
            Samples::Int { ch, .. } => ch.first().map_or(0, |c| c.len()),
            Samples::Float(ch) => ch.first().map_or(0, |c| c.len()),
            Samples::Double(ch) => ch.first().map_or(0, |c| c.len()),
        }
    }
    /// Every channel as floating point between -1 and 1 (whole numbers divided by `2^(bits-1)`).
    pub fn to_f32(&self) -> Vec<Vec<f32>> {
        match &self.samples {
            Samples::Int { bits, ch } => {
                let k = 1.0 / (1u64 << bits.saturating_sub(1).min(62)) as f64;
                ch.iter().map(|c| c.iter().map(|&v| (v as f64 * k) as f32).collect()).collect()
            }
            Samples::Float(ch) => ch.clone(),
            Samples::Double(ch) => ch.iter().map(|c| c.iter().map(|&v| v as f32).collect()).collect(),
        }
    }
}

/// What kind of file this is, by its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Flac,
    Wav,
    /// Vorbis in Ogg.
    Vorbis,
    /// FLAC in Ogg.
    OggFlac,
    /// Opus in Ogg (CELT packets only are read here).
    OggOpus,
    /// Opus in WebM.
    WebmOpus,
    /// Vorbis in WebM.
    WebmVorbis,
}

pub fn sniff(b: &[u8]) -> Option<Kind> {
    if wav::is_wav(b) {
        Some(Kind::Wav)
    } else if flac::is_flac(b) {
        Some(Kind::Flac)
    } else if vorbis::is_vorbis(b) {
        Some(Kind::Vorbis)
    } else if flac::is_ogg_flac(b) {
        Some(Kind::OggFlac)
    } else if opus_dec::is_ogg_opus(b) {
        Some(Kind::OggOpus)
    } else if opus_dec::is_webm_opus(b) {
        Some(Kind::WebmOpus)
    } else if webm_dec::is_webm(b) && b.windows(8).take(1 << 16).any(|w| w == b"A_VORBIS") {
        Some(Kind::WebmVorbis)
    } else {
        None
    }
}

/// Decodes a whole sound file of any kind known here. `None` = not known, or broken before the first sample.
pub fn decode(b: &[u8], limit: Limit) -> Option<Sound> {
    match sniff(b)? {
        Kind::Wav => wav::decode(b, limit),
        Kind::Flac => flac::decode(b, limit),
        Kind::Vorbis => vorbis::decode(b, limit),
        Kind::OggFlac => flac::decode_ogg(b, limit),
        Kind::OggOpus => opus_dec::decode_ogg(b, limit),
        Kind::WebmOpus => opus_dec::decode_webm(b, limit),
        Kind::WebmVorbis => webm_dec::sound(&webm_dec::read(b)?, b, limit),
    }
}
