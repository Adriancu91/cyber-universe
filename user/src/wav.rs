//! RIFF / WAVE sound files (P6-TUF-24 step 2), written from Microsoft's public RIFF/WAVE description: PCM of 8 (unsigned),
//! 16, 24 and 32 bits, 32-bit float (format 3) and WAVE_FORMAT_EXTENSIBLE holding one of those; any number of channels
//! (the player takes the first two), any rate. Plus `Pcm`, decoded sound any decoder (FLAC later) hands to the player, and
//! the conversion to what the sound card plays: 48 kHz 16-bit stereo, by linear interpolation.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A sound in memory, ready to play: signed samples of `bits` bits (as in the file; 8-bit WAV made signed, float
/// scaled to 24 bits), frames of `channels` samples.
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    pub bits: u16,
    /// What it was in the file, for the screen: "WAV PCM 16 biti" and so on.
    pub kind: String,
    pub samples: Vec<i32>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }
    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.rate.max(1) as f64
    }
    /// Left and right of frame `i`, scaled to 24 bits (a mono sound gives the same on both).
    fn stereo(&self, i: usize) -> (i32, i32) {
        let c = self.channels as usize;
        let Some(f) = self.samples.get(i * c..i * c + c) else { return (0, 0) };
        let to24 = |v: i32| if self.bits <= 24 { v << (24 - self.bits) } else { v >> (self.bits - 24) };
        (to24(f[0]), to24(if c > 1 { f[1] } else { f[0] }))
    }
    /// How many 48 kHz frames the whole sound lasts.
    pub fn out_frames(&self, out_rate: u32) -> u64 {
        self.frames() as u64 * out_rate as u64 / self.rate.max(1) as u64
    }
    /// Output frames `from .. from + count` at `out_rate`, as 16-bit stereo little-endian bytes appended to `out`.
    /// Each output frame is the linear mix of the two source frames around its time.
    pub fn render(&self, out_rate: u32, from: u64, count: usize, out: &mut Vec<u8>) {
        let total = self.out_frames(out_rate);
        for k in from..(from + count as u64).min(total) {
            // Source position in 32.32 fixed point.
            let pos = ((k as u128) << 32) * self.rate as u128 / out_rate as u128;
            let (i, frac) = ((pos >> 32) as usize, (pos & 0xFFFF_FFFF) as i64);
            let (a, b) = (self.stereo(i), self.stereo((i + 1).min(self.frames().saturating_sub(1))));
            let mix = |x: i32, y: i32| -> i16 {
                let v = x as i64 + ((y as i64 - x as i64) * frac >> 32);
                // 24 bits -> 16 bits, rounded, kept in range.
                ((v + 128) >> 8).clamp(-32768, 32767) as i16
            };
            let (l, r) = (mix(a.0, b.0), mix(a.1, b.1));
            out.extend_from_slice(&l.to_le_bytes());
            out.extend_from_slice(&r.to_le_bytes());
        }
    }
}

fn u16le(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}
fn u32le(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

/// Reads a WAV file.
pub fn parse(d: &[u8]) -> Result<Pcm, String> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return Err(String::from("nu e un fisier WAV (lipseste RIFF / WAVE)"));
    }
    let mut at = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None; // (format, channels, rate, bits)
    let mut data: Option<&[u8]> = None;
    while at + 8 <= d.len() {
        let id = &d[at..at + 4];
        let len = u32le(d, at + 4) as usize;
        let body = &d[at + 8..(at + 8).saturating_add(len).min(d.len())];
        match id {
            b"fmt " if body.len() >= 16 => {
                let mut format = u16le(body, 0);
                if format == 0xFFFE && body.len() >= 26 {
                    format = u16le(body, 24); // the sub-format GUID starts with the plain format code
                }
                fmt = Some((format, u16le(body, 2), u32le(body, 4), u16le(body, 14)));
            }
            b"data" => data = Some(body),
            _ => {}
        }
        at = at + 8 + len + (len & 1);
    }
    let (format, channels, rate, bits) = fmt.ok_or("fisierul WAV nu are bucata fmt")?;
    let data = data.ok_or("fisierul WAV nu are bucata data")?;
    if channels == 0 || rate == 0 || rate > 384_000 {
        return Err(format!("WAV cu {} canale la {} Hz: nu are sens", channels, rate));
    }
    let kind = match (format, bits) {
        (1, 8 | 16 | 24 | 32) => format!("WAV PCM {} biti", bits),
        (3, 32) => String::from("WAV virgula mobila 32 biti"),
        (1 | 3, b) => return Err(format!("WAV cu {} biti pe esantion: nu il stiu", b)),
        (f, _) => return Err(format!("WAV comprimat (formatul {}): stiu doar PCM", f)),
    };
    let width = bits as usize / 8;
    let n = data.len() / width / channels as usize * channels as usize;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let s = &data[i * width..i * width + width];
        samples.push(match (format, bits) {
            (1, 8) => s[0] as i32 - 128,
            (1, 16) => i16::from_le_bytes([s[0], s[1]]) as i32,
            (1, 24) => i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8,
            (1, _) => i32::from_le_bytes([s[0], s[1], s[2], s[3]]),
            _ => {
                let f = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                let f = if f.is_nan() { 0.0 } else { f.clamp(-1.0, 1.0) };
                (f * 8_388_607.0) as i32
            }
        });
    }
    Ok(Pcm { rate, channels, bits: if format == 3 { 24 } else { bits }, kind, samples })
}
