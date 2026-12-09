//! P6-151 (C-161 point 5, second piece): the training engine's checkpoint, our own format, written with the safe rewrite
//! of the own disk (`fs::bucati::write_safe`: a power cut at any moment leaves a whole version). Kronos saves its line's
//! state at the end of every hour, atomically (`.part` then rename — hub `FISA_ANTRENARE.md` §4); this is the same promise
//! in the OS. The format (little-endian):
//!
//! ```text
//! "CYBKCK01"                        8 bytes
//! u32 meta count, then per entry:   u32 len + key (UTF-8), u32 len + value (UTF-8)
//! u32 tensor count, then per tensor: u32 len + name, u64 elements, elements × f32
//! SHA-256 of everything above        32 bytes
//! ```
//!
//! Reading checks the magic, every length against the file, and the SHA-256; any difference = refused.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const MAGIC: &[u8; 8] = b"CYBKCK01";

/// A checkpoint: key/value notes (recipe, steps, data fingerprint, …) and named F32 tensors.
#[derive(Clone, Debug, PartialEq)]
pub struct Checkpoint {
    pub meta: Vec<(String, String)>,
    pub tensors: Vec<(String, Vec<f32>)>,
}

pub(super) fn sha256(b: &[u8]) -> [u8; 32] {
    use cyber_crypto::{sha2::Sha256, Digest};
    let mut h = Sha256::new();
    h.update(b);
    let mut out = [0u8; 32];
    h.finish_into(&mut out);
    out
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

/// P6-419: the size `encode` gives, without encoding (decides one file or chunks before anything is written).
pub fn encoded_len(c: &Checkpoint) -> u64 {
    let meta: u64 = c.meta.iter().map(|(k, v)| 8 + k.len() as u64 + v.len() as u64).sum();
    let tens: u64 = c.tensors.iter().map(|(n, t)| 4 + n.len() as u64 + 8 + 4 * t.len() as u64).sum();
    8 + 4 + meta + 4 + tens + 32
}

/// P6-419: the encoder "on a stream": hands the bytes of `encode(c)` to `out` in pieces of exactly `piece` bytes (the
/// last one shorter), so a big model is never copied whole in RAM a second time. Returns the SHA-256 of all the bytes
/// handed out (the whole file, trailer included).
pub fn encode_stream(c: &Checkpoint, piece: usize, out: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<[u8; 32], String> {
    use cyber_crypto::{sha2::Sha256, Digest};
    struct Sink<'a> {
        buf: Vec<u8>,
        piece: usize,
        body: Sha256,
        out: &'a mut dyn FnMut(&[u8]) -> Result<(), String>,
    }
    impl Sink<'_> {
        fn put(&mut self, b: &[u8]) -> Result<(), String> {
            self.body.update(b);
            self.raw(b)
        }
        fn raw(&mut self, b: &[u8]) -> Result<(), String> {
            self.buf.extend_from_slice(b);
            if self.buf.len() >= self.piece {
                let whole = self.buf.len() - self.buf.len() % self.piece;
                for p in self.buf[..whole].chunks(self.piece) {
                    (self.out)(p)?;
                }
                self.buf.drain(..whole);
            }
            Ok(())
        }
        fn put_str(&mut self, s: &str) -> Result<(), String> {
            self.put(&(s.len() as u32).to_le_bytes())?;
            self.put(s.as_bytes())
        }
    }
    let piece = piece.max(1);
    let mut full = Sha256::new();
    let mut tee = |b: &[u8]| -> Result<(), String> {
        full.update(b);
        out(b)
    };
    let mut k = Sink { buf: Vec::with_capacity(piece + 4096), piece, body: Sha256::new(), out: &mut tee };
    k.put(MAGIC)?;
    k.put(&(c.meta.len() as u32).to_le_bytes())?;
    for (key, v) in &c.meta {
        k.put_str(key)?;
        k.put_str(v)?;
    }
    k.put(&(c.tensors.len() as u32).to_le_bytes())?;
    let mut tmp: Vec<u8> = Vec::with_capacity(4 * 16384);
    for (name, t) in &c.tensors {
        k.put_str(name)?;
        k.put(&(t.len() as u64).to_le_bytes())?;
        for part in t.chunks(16384) {
            tmp.clear();
            for x in part {
                tmp.extend_from_slice(&x.to_le_bytes());
            }
            k.put(&tmp)?;
        }
    }
    let mut h = [0u8; 32];
    let body = core::mem::replace(&mut k.body, Sha256::new());
    body.finish_into(&mut h);
    k.raw(&h)?;
    if !k.buf.is_empty() {
        let rest = core::mem::take(&mut k.buf);
        (k.out)(&rest)?;
    }
    drop(k);
    let mut sum = [0u8; 32];
    full.finish_into(&mut sum);
    Ok(sum)
}

pub fn encode(c: &Checkpoint) -> Vec<u8> {
    let mut out = Vec::with_capacity(encoded_len(c) as usize);
    let _ = encode_stream(c, 1 << 20, &mut |b| {
        out.extend_from_slice(b);
        Ok(())
    });
    out
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.b.len()).ok_or("fisierul se termina prea devreme")?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap_or([0; 4])))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap_or([0; 8])))
    }
    fn string(&mut self) -> Result<String, String> {
        let n = self.u32()? as usize;
        let s = self.take(n)?;
        core::str::from_utf8(s).map(String::from).map_err(|_| String::from("nume care nu e UTF-8"))
    }
}

pub fn decode(b: &[u8]) -> Result<Checkpoint, String> {
    if b.len() < MAGIC.len() + 8 + 32 || &b[..8] != MAGIC {
        return Err(String::from("nu e un punct de control CYBKCK01"));
    }
    let (body, sum) = b.split_at(b.len() - 32);
    if sha256(body)[..] != sum[..] {
        return Err(String::from("SHA-256 diferit (fisier stricat sau taiat)"));
    }
    let mut r = Reader { b: body, at: 8 };
    let mut meta = Vec::new();
    for _ in 0..r.u32()? {
        let k = r.string()?;
        let v = r.string()?;
        meta.push((k, v));
    }
    let mut tensors = Vec::new();
    for _ in 0..r.u32()? {
        let name = r.string()?;
        let n = r.u64()?;
        let bytes = r.take(usize::try_from(n).ok().and_then(|n| n.checked_mul(4)).ok_or("tensor prea mare")?)?;
        tensors.push((name, bytes.chunks_exact(4).map(|w| f32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect()));
    }
    if r.at != body.len() {
        return Err(format!("{} octeti in plus dupa ultimul tensor", body.len() - r.at));
    }
    Ok(Checkpoint { meta, tensors })
}

/// Bit-for-bit equality (a NaN equals the same NaN; `==` on f32 would not say so).
pub fn same_bits(a: &Checkpoint, b: &Checkpoint) -> bool {
    a.meta == b.meta
        && a.tensors.len() == b.tensors.len()
        && a.tensors.iter().zip(&b.tensors).all(|((na, ta), (nb, tb))| {
            na == nb && ta.len() == tb.len() && ta.iter().zip(tb).all(|(x, y)| x.to_bits() == y.to_bits())
        })
}

/// Writes `c` to `path` with the safe rewrite, reads it back and checks it bit for bit. Returns (bytes, SHA-256 hex).
/// A checkpoint bigger than one FAT32 file goes in chunks (P6-419, `save_with`).
pub fn save(path: &str, c: &Checkpoint) -> Result<(usize, String), String> {
    let s = save_with(path, c, crate::fs::bucati::CHUNK_MAX)?;
    Ok((s.bytes as usize, s.sha))
}

/// What `save_with` wrote.
#[derive(Clone, Debug)]
pub struct Saved {
    /// The size of the `CYBKCK01` stream (the same whether in one file or in chunks).
    pub bytes: u64,
    /// The SHA-256 of the stream, hex (the same whether in one file or in chunks).
    pub sha: String,
    /// 0 = one file; otherwise the chunks of the generation written.
    pub chunks: usize,
    /// The chunk generation (0 = one file).
    pub generation: u32,
}

/// P6-419: the index that stands at `path` when the checkpoint lives in chunks (little-endian):
///
/// ```text
/// "CYBKIX01"            8 bytes
/// u32 generation        the chunks are `path.g<generation>.000`, `.001`, …
/// u32 chunk count
/// u64 chunk size
/// u64 stream size       the CYBKCK01 bytes, all chunks together
/// SHA-256 of the stream 32 bytes
/// SHA-256 of the above  32 bytes
/// ```
///
/// Writing: the new generation's chunks → flush → the index with the safe rewrite (the one "commit") → the old
/// generation's chunks removed. A power cut before the index leaves the old checkpoint whole; after it, the new one.
const INDEX_MAGIC: &[u8; 8] = b"CYBKIX01";
const INDEX_LEN: usize = 8 + 4 + 4 + 8 + 8 + 32 + 32;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Index {
    generation: u32,
    count: u32,
    chunk: u64,
    total: u64,
    sha: [u8; 32],
}

fn index_bytes(i: &Index) -> Vec<u8> {
    let mut out = Vec::with_capacity(INDEX_LEN);
    out.extend_from_slice(INDEX_MAGIC);
    out.extend_from_slice(&i.generation.to_le_bytes());
    out.extend_from_slice(&i.count.to_le_bytes());
    out.extend_from_slice(&i.chunk.to_le_bytes());
    out.extend_from_slice(&i.total.to_le_bytes());
    out.extend_from_slice(&i.sha);
    let h = sha256(&out);
    out.extend_from_slice(&h);
    out
}

/// `None` = not an index (a plain `CYBKCK01` file, or something else); `Some(Err)` = an index that is damaged.
fn parse_index(b: &[u8]) -> Option<Result<Index, String>> {
    if b.len() < 8 || &b[..8] != INDEX_MAGIC {
        return None;
    }
    if b.len() != INDEX_LEN {
        return Some(Err(format!("index CYBKIX01 de {} octeti (astept {})", b.len(), INDEX_LEN)));
    }
    if sha256(&b[..INDEX_LEN - 32])[..] != b[INDEX_LEN - 32..] {
        return Some(Err(String::from("index CYBKIX01: SHA-256 diferit (stricat)")));
    }
    let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let u64_at = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap_or([0; 8]));
    let mut sha = [0u8; 32];
    sha.copy_from_slice(&b[32..64]);
    Some(Ok(Index { generation: u32_at(8), count: u32_at(12), chunk: u64_at(16), total: u64_at(24), sha }))
}

/// The base name of a generation's chunks: `path.g<gen>` (the chunks add `.000`, `.001`, …).
pub fn chunk_base(path: &str, generation: u32) -> String {
    format!("{}.g{}", path, generation)
}

/// The chunk generation the index at `path` names (`None`: no index there).
pub fn index_generation(path: &str) -> Option<u32> {
    let b = crate::fs::read_all(path).ok()?;
    match parse_index(&b) {
        Some(Ok(i)) => Some(i.generation),
        _ => None,
    }
}

/// P6-419: a simulated power cut inside `save_with` (only the proof uses it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    /// After this many whole chunks of the new generation.
    Chunks(usize),
    /// All the new chunks written and flushed, the index not yet.
    BeforeIndex,
    /// The index written, the old generation's chunks not yet removed.
    AfterIndex,
}

/// The error text of a simulated cut.
pub const CUT_TEXT: &str = "pana de curent simulata";

/// Writes `c` at `path`: in one file (safe rewrite) when the stream is smaller than `chunk`, otherwise in chunks of
/// `chunk` bytes with an index (P6-419). `chunk` = `fs::bucati::CHUNK_MAX` on the real disk; the tests use small ones.
pub fn save_with(path: &str, c: &Checkpoint, chunk: u64) -> Result<Saved, String> {
    save_inner(path, c, chunk, None)
}

/// `save_with` with a simulated power cut at `cut` (returns `Err(CUT_TEXT …)` there, leaving the disk as a cut would).
pub fn save_cut(path: &str, c: &Checkpoint, chunk: u64, cut: Cut) -> Result<Saved, String> {
    save_inner(path, c, chunk, Some(cut))
}

fn save_inner(path: &str, c: &Checkpoint, chunk: u64, cut: Option<Cut>) -> Result<Saved, String> {
    use crate::fs::bucati;
    if chunk == 0 || chunk > bucati::CHUNK_MAX {
        return Err(format!("bucata de {} octeti: in afara limitelor (1 … {})", chunk, bucati::CHUNK_MAX));
    }
    let fe = |what: &str, e: crate::fs::FsError| format!("{} {}: {}", what, path, e.message());
    let _ = bucati::recover(path);
    // The generation in place now (0 = none / one file).
    let old = match crate::fs::read_all(path) {
        Ok(b) => match parse_index(&b) {
            Some(Ok(i)) => i.generation,
            _ => 0,
        },
        Err(_) => 0,
    };
    let total = encoded_len(c);
    let hex = |h: &[u8; 32]| -> String { h.iter().map(|b| format!("{:02x}", b)).collect() };
    if total < chunk {
        // One file, as before P6-419.
        let bytes = encode(c);
        bucati::write_safe(path, &bytes).map_err(|e| fe("scrierea", e))?;
        let back = load(path)?;
        if !same_bits(c, &back) {
            return Err(format!("{}: recitit, dar diferit de ce s-a scris", path));
        }
        // Leftovers of the chunked form (the old generation, and a cut write of the next one).
        if old != 0 {
            let _ = bucati::remove_chunked(&chunk_base(path, old));
            let _ = bucati::remove_chunked(&chunk_base(path, old + 1));
            let _ = crate::fs::flush(path);
        }
        return Ok(Saved { bytes: total, sha: hex(&sha256(&bytes)), chunks: 0, generation: 0 });
    }
    let new_gen = old.wrapping_add(1).max(1);
    let base = chunk_base(path, new_gen);
    // A cut write of this generation, and a generation a cut left behind after its index was replaced.
    let _ = bucati::remove_chunked(&base);
    if old > 1 {
        let _ = bucati::remove_chunked(&chunk_base(path, old - 1));
    }
    let mut at = 0u64;
    let piece = core::cmp::min(chunk, 1 << 20) as usize;
    let sha = encode_stream(c, piece, &mut |b: &[u8]| {
        if let Some(Cut::Chunks(k)) = cut {
            if at / chunk >= k as u64 {
                return Err(format!("{} dupa {} bucati", CUT_TEXT, at / chunk));
            }
        }
        bucati::write_chunked(&base, at, b, chunk).map_err(|e| fe("scrierea bucatilor", e))?;
        at += b.len() as u64;
        Ok(())
    })?;
    if at != total {
        return Err(format!("{}: {} octeti scrisi, astept {}", path, at, total));
    }
    let count = total.div_ceil(chunk) as u32;
    if let Some(Cut::Chunks(_)) = cut {
        return Err(format!("{} dupa toate cele {} bucati, inainte de golire", CUT_TEXT, count));
    }
    crate::fs::flush(path).map_err(|e| fe("golirea", e))?;
    // Read back before the commit: the chunks give the same SHA-256, piece by piece (no second copy in RAM).
    let on_disk = bucati::chunks(&base);
    if on_disk.len() != count as usize {
        return Err(format!("{}: {} bucati pe disc, astept {}", base, on_disk.len(), count));
    }
    {
        use cyber_crypto::{sha2::Sha256, Digest};
        let mut h = Sha256::new();
        let mut buf = alloc::vec![0u8; piece];
        let mut off = 0u64;
        while off < total {
            let n = bucati::read_chunked(&base, off, &mut buf).map_err(|e| fe("recitirea bucatilor", e))?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            off += n as u64;
        }
        let mut back = [0u8; 32];
        h.finish_into(&mut back);
        if off != total || back != sha {
            return Err(format!("{}: bucatile recitite difera de ce s-a scris", base));
        }
    }
    if cut == Some(Cut::BeforeIndex) {
        return Err(format!("{} inainte de index", CUT_TEXT));
    }
    let idx = Index { generation: new_gen, count, chunk, total, sha };
    bucati::write_safe(path, &index_bytes(&idx)).map_err(|e| fe("scrierea indexului", e))?;
    if cut == Some(Cut::AfterIndex) {
        return Err(format!("{} dupa index, inainte de stergerea generatiei {}", CUT_TEXT, old));
    }
    if old != 0 {
        bucati::remove_chunked(&chunk_base(path, old)).map_err(|e| fe("stergerea generatiei vechi", e))?;
        crate::fs::flush(path).map_err(|e| fe("golirea", e))?;
    }
    Ok(Saved { bytes: total, sha: hex(&sha), chunks: count as usize, generation: new_gen })
}

/// Reads a checkpoint (after putting a cut rewrite back in order): one `CYBKCK01` file, or (P6-419) a `CYBKIX01`
/// index and its generation's chunks.
pub fn load(path: &str) -> Result<Checkpoint, String> {
    let _ = crate::fs::bucati::recover(path);
    let b = crate::fs::read_all(path).map_err(|e| format!("nu pot citi {}: {}", path, e.message()))?;
    let idx = match parse_index(&b) {
        None => return decode(&b).map_err(|e| format!("{}: {}", path, e)),
        Some(r) => r.map_err(|e| format!("{}: {}", path, e))?,
    };
    let base = chunk_base(path, idx.generation);
    let on_disk = crate::fs::bucati::chunks(&base);
    if on_disk.len() != idx.count as usize {
        return Err(format!("{}: {} bucati pe disc, indexul cere {}", base, on_disk.len(), idx.count));
    }
    if on_disk.iter().take(on_disk.len().saturating_sub(1)).any(|(_, n)| *n != idx.chunk) {
        return Err(format!("{}: o bucata (afara de ultima) nu e plina", base));
    }
    let data = crate::fs::bucati::read_all_chunked(&base).map_err(|e| format!("nu pot citi {}: {}", base, e.message()))?;
    if data.len() as u64 != idx.total {
        return Err(format!("{}: {} octeti in bucati, indexul cere {}", base, data.len(), idx.total));
    }
    if sha256(&data) != idx.sha {
        return Err(format!("{}: SHA-256 al bucatilor diferit de index (bucata stricata)", base));
    }
    decode(&data).map_err(|e| format!("{}: {}", base, e))
}

/// Checks without a disk: a round trip, a flipped bit, a cut file, a NaN kept bit for bit.
pub fn self_test() {
    let c = Checkpoint {
        meta: alloc::vec![(String::from("reteta"), String::from("sgd")), (String::from("pasi"), String::from("10"))],
        tensors: alloc::vec![(String::from("a"), alloc::vec![1.0, -2.5, f32::from_bits(0x7fc0_1234)]), (String::from("b"), Vec::new())],
    };
    let mut b = encode(&c);
    assert!(decode(&b).is_ok_and(|d| same_bits(&c, &d)), "test: punct de control: dus-intors");
    b[20] ^= 1;
    assert!(decode(&b).is_err(), "test: punct de control: un bit schimbat");
    let b = encode(&c);
    assert!(decode(&b[..b.len() - 5]).is_err(), "test: punct de control: taiat");
    // P6-419: the stream gives the same bytes in any piece size, and `encoded_len` knows the size beforehand.
    let whole = encode(&c);
    assert!(encoded_len(&c) as usize == whole.len(), "test: punct de control: marimea dinainte");
    for piece in [1usize, 7, 64, 4096] {
        let mut got = Vec::new();
        let mut sizes_ok = true;
        let sum = encode_stream(&c, piece, &mut |b: &[u8]| {
            sizes_ok &= b.len() <= piece;
            got.extend_from_slice(b);
            Ok(())
        });
        assert!(got == whole && sizes_ok && sum.is_ok_and(|h| h == sha256(&whole)), "test: punct de control: fluxul");
    }
    let i = Index { generation: 7, count: 3, chunk: 4096, total: 9000, sha: sha256(&whole) };
    let mut ib = index_bytes(&i);
    assert!(matches!(parse_index(&ib), Some(Ok(j)) if j == i), "test: punct de control: indexul dus-intors");
    ib[13] ^= 1;
    assert!(matches!(parse_index(&ib), Some(Err(_))), "test: punct de control: indexul stricat");
    assert!(parse_index(&whole).is_none(), "test: punct de control: CYBKCK01 nu e index");
    crate::info!("test: punct de control: formatul CYBKCK01 OK (si fluxul, indexul CYBKIX01)");
}

/// P6-419: `antrenare control proba-bucati <dosar>` (simulation build only; it writes on the disk): a ~2 MiB checkpoint
/// in chunks of 128 KiB read back bit for bit; a simulated power cut at 4 places of a rewrite always leaves a whole
/// checkpoint (the old one before the index, the new one after); a changed byte in a chunk and a missing chunk are
/// refused; one file ↔ chunks leaves no leftovers. Everything it wrote is removed at the end.
#[cfg(feature = "test-gpu-sim")]
pub fn proba_bucati(dir: &str) -> (Vec<String>, bool) {
    let mut rows = Vec::new();
    let pre = "antrenare control proba-bucati";
    let r = proba_bucati_inner(dir, &mut rows);
    // Clean up whatever is left, pass or fail.
    if let Ok(list) = crate::fs::list(dir) {
        for (name, _) in list {
            let _ = crate::fs::remove(&format!("{}/{}", dir, name));
        }
        let _ = crate::fs::remove(dir);
        let _ = crate::fs::flush("/disk");
    }
    match r {
        Ok(()) => {
            rows.push(format!("{}: TRECE (dosarul {} sters)", pre, dir));
            (rows, true)
        }
        Err(e) => {
            rows.push(format!("{}: ESUAT: {}", pre, e));
            (rows, false)
        }
    }
}

#[cfg(feature = "test-gpu-sim")]
fn proba_bucati_inner(dir: &str, rows: &mut Vec<String>) -> Result<(), String> {
    use alloc::vec;
    let pre = "antrenare control proba-bucati";
    if !dir.starts_with("/disk/") {
        return Err(format!("{}: doar sub /disk/", dir));
    }
    match crate::fs::create(dir, crate::fs::Kind::Dir) {
        Ok(()) | Err(crate::fs::FsError::AlreadyExists) => {}
        Err(e) => return Err(format!("{}: {}", dir, e.message())),
    }
    let path = format!("{}/punct.ck", dir);
    const CHUNK: u64 = 128 * 1024;
    // Two different checkpoints of ~2 MiB (xorshift values; `fel` tells them apart).
    let make = |tag: &str, seed: u32, n: usize| -> Checkpoint {
        let mut x = seed;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x as f32) / (u32::MAX as f32) - 0.5
        };
        Checkpoint {
            meta: vec![(String::from("fel"), String::from(tag)), (String::from("pas"), format!("{}", seed))],
            tensors: (0..4).map(|j| (format!("t.{}", j), (0..n).map(|_| next()).collect::<Vec<f32>>())).collect(),
        }
    };
    let a = make("A", 0x1234_5678, 131_072);
    let b = make("B", 0x9abc_def1, 131_072);
    let which = |path: &str| -> Result<&'static str, String> {
        let got = load(path)?;
        if same_bits(&got, &a) {
            Ok("A")
        } else if same_bits(&got, &b) {
            Ok("B")
        } else {
            Err(String::from("un punct care nu e nici A, nici B (jumatate?)"))
        }
    };
    // Files in the folder besides the index: they must be exactly the current generation's chunks.
    let leftovers = |want: usize| -> Result<(), String> {
        let n = crate::fs::list(dir).map_err(|e| format!("{}: {}", dir, e.message()))?.len();
        if n != want {
            return Err(format!("{} fisiere in {}, astept {} (resturi?)", n, dir, want));
        }
        Ok(())
    };
    let s = save_with(&path, &a, CHUNK)?;
    if which(&path)? != "A" || s.chunks < 4 {
        return Err(format!("A in bucati: {} bucati, recitit altceva", s.chunks));
    }
    leftovers(1 + s.chunks)?;
    rows.push(format!(
        "{}: punctul A: {} octeti in {} bucati de {} KiB (generatia {}), recitit ACEIASI BITI, SHA-256 {}",
        pre,
        s.bytes,
        s.chunks,
        CHUNK / 1024,
        s.generation,
        &s.sha[..16]
    ));
    // The same stream in one file gives the same SHA-256 (the storage changes, the format not).
    let one = encode(&a);
    let one_hex: String = sha256(&one).iter().map(|x| format!("{:02x}", x)).collect();
    if one_hex != s.sha {
        return Err(String::from("SHA-256 in bucati diferit de cel intr-un singur fisier"));
    }
    let cuts = [
        (Cut::Chunks(0), "A", "inainte de prima bucata"),
        (Cut::Chunks(s.chunks / 2), "A", "la jumatatea bucatilor"),
        (Cut::BeforeIndex, "A", "toate bucatile scrise, inainte de index"),
        (Cut::AfterIndex, "B", "dupa index, inainte de stergerea celor vechi"),
    ];
    let mut ok = 0;
    for (cut, want, label) in cuts {
        save_with(&path, &a, CHUNK)?;
        match save_cut(&path, &b, CHUNK, cut) {
            Err(e) if e.starts_with(CUT_TEXT) => {}
            other => return Err(format!("pana {:?}: astept taietura, am {:?}", cut, other.map(|x| x.chunks))),
        }
        let got = which(&path)?;
        if got != want {
            return Err(format!("pana {}: citit {}, astept {}", label, got, want));
        }
        rows.push(format!("{}: pana {}: citit punctul {} INTREG", pre, label, got));
        // The next write cleans what the cut left behind.
        let n = save_with(&path, &b, CHUNK)?.chunks;
        if which(&path)? != "B" {
            return Err(format!("dupa pana {}: rescrierea nu da B", label));
        }
        leftovers(1 + n)?;
        ok += 1;
    }
    rows.push(format!("{}: pana in {} locuri: de fiecare data un punct intreg; resturile curatate la scrierea urmatoare", pre, ok));
    // A changed byte in a chunk, then a missing chunk: refused; put back: read again.
    let cur_gen = index_generation(&path).ok_or("lipseste indexul")?;
    let c1 = format!("{}.001", chunk_base(&path, cur_gen));
    let mut byte = [0u8; 1];
    crate::fs::read(&c1, 77, &mut byte).map_err(|e| format!("{}: {}", c1, e.message()))?;
    crate::fs::write(&c1, 77, &[byte[0] ^ 0x10]).map_err(|e| format!("{}: {}", c1, e.message()))?;
    let bad = load(&path);
    crate::fs::write(&c1, 77, &byte).map_err(|e| format!("{}: {}", c1, e.message()))?;
    match bad {
        Err(e) => rows.push(format!("{}: un octet schimbat in bucata 1: REFUZAT ({})", pre, e)),
        Ok(_) => return Err(String::from("un octet schimbat intr-o bucata a trecut")),
    }
    let moved = format!("{}/mutat.tmp", dir);
    crate::fs::rename(&c1, &moved).map_err(|e| format!("{}: {}", c1, e.message()))?;
    let bad = load(&path);
    crate::fs::rename(&moved, &c1).map_err(|e| format!("{}: {}", moved, e.message()))?;
    match bad {
        Err(e) => rows.push(format!("{}: bucata 1 lipsa: REFUZAT ({})", pre, e)),
        Ok(_) => return Err(String::from("o bucata lipsa a trecut")),
    }
    if which(&path)? != "B" {
        return Err(String::from("dupa punerea la loc nu se mai citeste B"));
    }
    // Chunks → one file → chunks: no leftovers either way.
    let small = make("mic", 7, 1000);
    let s1 = save_with(&path, &small, CHUNK)?;
    if s1.chunks != 0 || !load(&path).is_ok_and(|x| same_bits(&x, &small)) {
        return Err(String::from("punctul mic nu e intr-un singur fisier"));
    }
    leftovers(1)?;
    let s2 = save_with(&path, &a, CHUNK)?;
    if which(&path)? != "A" {
        return Err(String::from("inapoi in bucati: nu se citeste A"));
    }
    leftovers(1 + s2.chunks)?;
    rows.push(format!(
        "{}: bucati -> un fisier ({} octeti) -> bucati ({}): fara resturi",
        pre, s1.bytes, s2.chunks
    ));
    Ok(())
}
