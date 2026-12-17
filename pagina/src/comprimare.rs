//! DEFLATE (RFC 1951) with its wrappings, zlib (RFC 1950) and gzip (RFC 1952), in pieces: `CompressionStream` and
//! `DecompressionStream`.

use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Raw,
    Zlib,
    Gzip,
}
impl Form {
    pub fn of(name: &str) -> Option<Form> {
        Some(match name {
            "deflate-raw" => Form::Raw,
            "deflate" => Form::Zlib,
            "gzip" => Form::Gzip,
            _ => return None,
        })
    }
}

/// The check sums of both wrappings: CRC-32 (bit by bit for a table made once), Adler-32.
struct Sums {
    table: [u32; 256],
    crc: u32,
    a: u32,
    b: u32,
    size: u32,
}
impl Sums {
    fn new() -> Sums {
        let table = core::array::from_fn(|i| (0..8).fold(i as u32, |c, _| if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 }));
        Sums { table, crc: !0, a: 1, b: 0, size: 0 }
    }
    fn add(&mut self, data: &[u8]) {
        for x in data {
            self.crc = self.table[((self.crc ^ *x as u32) & 255) as usize] ^ (self.crc >> 8);
        }
        for part in data.chunks(5552) {
            for x in part {
                self.a += *x as u32;
                self.b += self.a;
            }
            self.a %= 65521;
            self.b %= 65521;
        }
        self.size = self.size.wrapping_add(data.len() as u32);
    }
}

const LENGTHS: [(u16, u8); 29] = {
    let mut t = [(0, 0); 29];
    let (mut i, mut base) = (0, 3);
    while i < 28 {
        let extra = if i < 8 { 0 } else { (i / 4 - 1) as u8 };
        t[i] = (base, extra);
        base += 1 << extra;
        i += 1;
    }
    t[28] = (258, 0);
    t
};
const DISTANCES: [(u16, u8); 30] = {
    let mut t = [(0, 0); 30];
    let (mut i, mut base) = (0, 1u32);
    while i < 30 {
        let extra = if i < 4 { 0 } else { (i / 2 - 1) as u8 };
        t[i] = (base as u16, extra);
        base += 1 << extra;
        i += 1;
    }
    t
};
/// The order in which the lengths of the code of lengths are written.
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// A canonical Huffman code: how many symbols of each length, and the symbols in order.
#[derive(Clone)]
struct Code {
    counts: [u16; 16],
    symbols: Vec<u16>,
}
impl Code {
    /// `None` = the lengths do not make a code (one that is not full is good only with one symbol).
    fn new(lengths: &[u8]) -> Option<Code> {
        let mut counts = [0u16; 16];
        lengths.iter().for_each(|l| counts[*l as usize] += 1);
        counts[0] = 0;
        let mut left = 1i32;
        for c in &counts[1..] {
            left = left * 2 - *c as i32;
            if left < 0 {
                return None;
            }
        }
        let used: u16 = counts.iter().sum();
        if left > 0 && used > 1 {
            return None;
        }
        let mut at = [0u16; 17];
        for i in 1..16 {
            at[i + 1] = at[i] + counts[i];
        }
        let mut symbols = vec![0; used as usize];
        for (s, l) in lengths.iter().enumerate().filter(|x| *x.1 > 0) {
            symbols[at[*l as usize] as usize] = s as u16;
            at[*l as usize] += 1;
        }
        Some(Code { counts, symbols })
    }
    fn fixed() -> (Code, Code) {
        let l: Vec<u8> = (0..288).map(|i| if i < 144 { 8 } else if i < 256 { 9 } else if i < 280 { 7 } else { 8 }).collect();
        // (30 and 31 never come, but they have their codes.)
        (Code::new(&l).expect("the code of the standard"), Code::new(&[5; 32]).expect("the code of the standard"))
    }
}

enum State {
    Header,
    Block,
    Stored(usize),
    Codes(Code, Code),
    Trailer,
    Done,
}
enum Stop {
    /// More input is needed.
    More,
    /// Enough has come out for now.
    Full,
    Bad,
}

/// Takes the pieces of something compressed, gives what was in it.
pub struct Inflate {
    form: Form,
    input: Vec<u8>,
    /// The next bit to read.
    at: usize,
    state: State,
    last: bool,
    out: Vec<u8>,
    sums: Sums,
    given: usize,
    pub more: bool,
}
/// How much may come out at once: a small file may hold a huge one.
const PIECE: usize = 1 << 20;
impl Inflate {
    pub fn new(form: Form) -> Inflate {
        Inflate { form, input: Vec::new(), at: 0, state: if form == Form::Raw { State::Block } else { State::Header }, last: false, out: Vec::new(), sums: Sums::new(), given: 0, more: false }
    }
    fn bits(&mut self, n: usize) -> Result<usize, Stop> {
        if self.at + n > self.input.len() * 8 {
            return Err(Stop::More);
        }
        let mut v = 0;
        for i in 0..n {
            let p = self.at + i;
            v |= ((self.input[p / 8] >> (p % 8) & 1) as usize) << i;
        }
        self.at += n;
        Ok(v)
    }
    fn bytes(&mut self, n: usize) -> Result<u32, Stop> {
        let mut v = 0;
        for i in 0..n {
            v |= (self.bits(8)? as u32) << (8 * i);
        }
        Ok(v)
    }
    fn symbol(&mut self, c: &Code) -> Result<usize, Stop> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for n in &c.counts[1..] {
            let p = self.at;
            let Some(byte) = self.input.get(p / 8) else { return Err(Stop::More) };
            code |= (byte >> (p % 8) & 1) as i32;
            self.at += 1;
            let n = *n as i32;
            if code - first < n {
                return Ok(c.symbols[(index + code - first) as usize] as usize);
            }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        Err(Stop::Bad)
    }
    fn header(&mut self) -> Result<(), Stop> {
        if self.form == Form::Zlib {
            let (a, b) = (self.bits(8)?, self.bits(8)?);
            return if a & 15 != 8 || a >> 4 > 7 || (a * 256 + b) % 31 != 0 || b & 32 != 0 { Err(Stop::Bad) } else { Ok(()) };
        }
        // (What is already wrong is said before more is asked for.)
        for want in [31, 139, 8] {
            if self.bits(8)? != want {
                return Err(Stop::Bad);
            }
        }
        let flags = self.bits(8)?;
        if flags & 0xe0 != 0 {
            return Err(Stop::Bad);
        }
        self.bytes(4)?;
        self.bytes(2)?;
        if flags & 4 != 0 {
            let n = self.bytes(2)?;
            for _ in 0..n {
                self.bits(8)?;
            }
        }
        for f in [8, 16] {
            if flags & f != 0 {
                while self.bits(8)? != 0 {}
            }
        }
        if flags & 2 != 0 {
            self.bytes(2)?;
        }
        Ok(())
    }
    fn codes(&mut self) -> Result<(Code, Code), Stop> {
        let (lit, dist, n) = (self.bits(5)? + 257, self.bits(5)? + 1, self.bits(4)? + 4);
        let mut l = [0u8; 19];
        for k in &ORDER[..n] {
            l[*k] = self.bits(3)? as u8;
        }
        if lit > 286 || dist > 30 {
            return Err(Stop::Bad);
        }
        let c = Code::new(&l).ok_or(Stop::Bad)?;
        let mut all: Vec<u8> = Vec::new();
        while all.len() < lit + dist {
            match self.symbol(&c)? {
                s @ 0..=15 => all.push(s as u8),
                16 => {
                    let (Some(p), n) = (all.last().copied(), self.bits(2)? + 3) else { return Err(Stop::Bad) };
                    all.resize(all.len() + n, p);
                }
                17 => {
                    let n = self.bits(3)? + 3;
                    all.resize(all.len() + n, 0);
                }
                _ => {
                    let n = self.bits(7)? + 11;
                    all.resize(all.len() + n, 0);
                }
            }
        }
        if all.len() > lit + dist || all[256] == 0 {
            return Err(Stop::Bad);
        }
        Ok((Code::new(&all[..lit]).ok_or(Stop::Bad)?, Code::new(&all[lit..]).ok_or(Stop::Bad)?))
    }
    /// One step; on `More` nothing has happened.
    fn step(&mut self) -> Result<(), Stop> {
        match core::mem::replace(&mut self.state, State::Done) {
            State::Header => {
                self.state = State::Header;
                self.header()?;
                self.state = State::Block;
            }
            State::Block => {
                self.state = State::Block;
                if self.last {
                    self.at = self.at.next_multiple_of(8);
                    self.state = if self.form == Form::Raw { State::Done } else { State::Trailer };
                    return Ok(());
                }
                let last = self.bits(1)? == 1;
                let next = match self.bits(2)? {
                    0 => {
                        self.at = self.at.next_multiple_of(8);
                        let (n, m) = (self.bytes(2)?, self.bytes(2)?);
                        if n ^ m != 0xffff {
                            return Err(Stop::Bad);
                        }
                        State::Stored(n as usize)
                    }
                    1 => {
                        let (a, b) = Code::fixed();
                        State::Codes(a, b)
                    }
                    2 => {
                        let (a, b) = self.codes()?;
                        State::Codes(a, b)
                    }
                    _ => return Err(Stop::Bad),
                };
                self.last = last;
                self.state = next;
            }
            State::Stored(n) => {
                let (p, have) = (self.at / 8, self.input.len() - self.at / 8);
                let k = n.min(have);
                self.out.extend_from_slice(&self.input[p..p + k]);
                self.at += 8 * k;
                self.state = if k == n { State::Block } else { State::Stored(n - k) };
                if k < n {
                    return Err(Stop::More);
                }
            }
            State::Codes(lit, dist) => {
                let r = self.run(&lit, &dist);
                self.state = if r.is_ok() { State::Block } else { State::Codes(lit, dist) };
                r?;
            }
            State::Trailer => {
                self.state = State::Trailer;
                self.settle();
                let good = if self.form == Form::Zlib {
                    self.bytes(4)?.swap_bytes() == self.sums.b << 16 | self.sums.a
                } else {
                    self.bytes(4)? == !self.sums.crc && self.bytes(4)? == self.sums.size
                };
                if !good {
                    return Err(Stop::Bad);
                }
                self.state = State::Done;
            }
            State::Done => {}
        }
        Ok(())
    }
    /// The symbols of a block, until its end; what was read whole stays read.
    fn run(&mut self, lit: &Code, dist: &Code) -> Result<(), Stop> {
        loop {
            let back = self.at;
            if self.out.len() - self.given > PIECE {
                return Err(Stop::Full);
            }
            match self.one(lit, dist) {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(e) => {
                    self.at = back;
                    return Err(e);
                }
            }
        }
    }
    fn one(&mut self, lit: &Code, dist: &Code) -> Result<bool, Stop> {
        let s = self.symbol(lit)?;
        if s < 256 {
            self.out.push(s as u8);
            return Ok(false);
        }
        if s == 256 {
            return Ok(true);
        }
        let (base, extra) = *LENGTHS.get(s - 257).ok_or(Stop::Bad)?;
        let n = base as usize + self.bits(extra as usize)?;
        let (base, extra) = *DISTANCES.get(self.symbol(dist)?).ok_or(Stop::Bad)?;
        let d = base as usize + self.bits(extra as usize)?;
        if d > self.out.len() {
            return Err(Stop::Bad);
        }
        let from = self.out.len() - d;
        for i in 0..n {
            self.out.push(self.out[from + i]);
        }
        Ok(false)
    }
    /// Counts what was not counted yet.
    fn settle(&mut self) {
        let Inflate { sums, out, given, .. } = self;
        sums.add(&out[*given..]);
        *given = out.len();
    }
    /// What the piece brings (at most about 1 MB at once: then `more` says that the same has to be asked again, with
    /// nothing new), and: is the whole thing good so far?
    pub fn add(&mut self, data: &[u8]) -> (Vec<u8>, bool) {
        self.more = false;
        let begin = self.given;
        let ended = matches!(self.state, State::Done);
        self.input.extend_from_slice(data);
        let mut good = true;
        loop {
            if matches!(self.state, State::Done) {
                break;
            }
            let back = self.at;
            match self.step() {
                Ok(()) => {}
                Err(Stop::More) => {
                    // (A block of codes and a stored one keep what they have read.)
                    if !matches!(self.state, State::Codes(..) | State::Stored(_)) {
                        self.at = back;
                    }
                    break;
                }
                Err(Stop::Full) => {
                    self.more = true;
                    break;
                }
                Err(Stop::Bad) => {
                    good = false;
                    break;
                }
            }
        }
        // Nothing may come after the end.
        if matches!(self.state, State::Done) && (self.at.div_ceil(8) < self.input.len() || (ended && !data.is_empty())) {
            good = false;
        }
        let used = self.at / 8;
        self.input.drain(..used.min(self.input.len()));
        self.at -= used * 8;
        self.settle();
        let fresh = self.out[begin..].to_vec();
        // Only the last 32 KB can be asked for again.
        if self.out.len() > 1 << 17 {
            let cut = self.out.len() - (1 << 15);
            self.out.drain(..cut);
            self.given = self.out.len();
        }
        (fresh, good)
    }
    pub fn ended(&self) -> bool {
        matches!(self.state, State::Done)
    }
}

/// Compresses pieces: each 64 KB make a block with its own codes.
pub struct Deflate {
    form: Form,
    /// What was not written yet, after the 32 KB before it.
    data: Vec<u8>,
    from: usize,
    sums: Sums,
    begun: bool,
    bits: u64,
    count: u32,
    out: Vec<u8>,
}
const BLOCK: usize = 1 << 16;
impl Deflate {
    pub fn new(form: Form) -> Deflate {
        Deflate { form, data: Vec::new(), from: 0, sums: Sums::new(), begun: false, bits: 0, count: 0, out: Vec::new() }
    }
    fn put(&mut self, v: u32, n: u32) {
        self.bits |= (v as u64) << self.count;
        self.count += n;
        while self.count >= 8 {
            self.out.push(self.bits as u8);
            self.bits >>= 8;
            self.count -= 8;
        }
    }
    pub fn add(&mut self, piece: &[u8]) -> Vec<u8> {
        if !self.begun {
            self.begun = true;
            match self.form {
                Form::Raw => {}
                Form::Zlib => self.out.extend([0x78, 0x9c]),
                Form::Gzip => self.out.extend([31, 139, 8, 0, 0, 0, 0, 0, 0, 255]),
            }
        }
        self.sums.add(piece);
        self.data.extend_from_slice(piece);
        while self.data.len() - self.from > BLOCK {
            self.block(BLOCK, false);
        }
        core::mem::take(&mut self.out)
    }
    pub fn end(&mut self) -> Vec<u8> {
        let mut out = self.add(&[]);
        self.block(self.data.len() - self.from, true);
        if self.count > 0 {
            self.put(0, 8 - self.count);
        }
        match self.form {
            Form::Raw => {}
            Form::Zlib => self.out.extend((self.sums.b << 16 | self.sums.a).to_be_bytes()),
            Form::Gzip => {
                self.out.extend((!self.sums.crc).to_le_bytes());
                self.out.extend(self.sums.size.to_le_bytes());
            }
        }
        out.append(&mut self.out);
        out
    }
    /// Repetitions found by the first three bytes (a hash and the places before with the same one).
    fn block(&mut self, n: usize, last: bool) {
        let (from, end) = (self.from, self.from + n);
        let d = &self.data[..end];
        let hash = |i: usize| ((d[i] as usize) << 10 ^ (d[i + 1] as usize) << 5 ^ d[i + 2] as usize) & 0x7fff;
        let (mut heads, mut before) = (vec![u32::MAX; 1 << 15], vec![u32::MAX; end]);
        let mut seen = 0;
        // Literals (below 256) and repetitions (length << 16 | distance, with bit 31).
        let mut items: Vec<u32> = Vec::new();
        let mut i = from;
        while i < end {
            while seen < i && seen + 2 < end {
                let h = hash(seen);
                before[seen] = heads[h];
                heads[h] = seen as u32;
                seen += 1;
            }
            let (mut best, mut far) = (2, 0);
            if i + 2 < end {
                let (mut p, most) = (heads[hash(i)], (end - i).min(258));
                for _ in 0..48 {
                    if p == u32::MAX || i - p as usize > 1 << 15 {
                        break;
                    }
                    let q = p as usize;
                    if best >= most {
                        break;
                    }
                    if d[q + best] == d[i + best] {
                        let k = (0..most).take_while(|k| d[q + k] == d[i + k]).count();
                        if k > best {
                            (best, far) = (k, i - q);
                        }
                    }
                    p = before[q];
                }
            }
            if best > 2 {
                items.push(1 << 31 | (best as u32) << 16 | (far as u32 & 0xffff));
                i += best;
            } else {
                items.push(d[i] as u32);
                i += 1;
            }
        }
        let length_code = |n: usize| LENGTHS.iter().rposition(|l| l.0 as usize <= n).unwrap_or(0);
        let distance_code = |n: usize| DISTANCES.iter().rposition(|l| l.0 as usize <= n).unwrap_or(0);
        // (32768 was written as 32768, which fits in 16 bits.)
        let (mut lits, mut dists) = (vec![0u32; 286], vec![0u32; 30]);
        for x in &items {
            if x >> 31 == 1 {
                lits[257 + length_code((x >> 16 & 0x7fff) as usize)] += 1;
                dists[distance_code((x & 0xffff) as usize)] += 1;
            } else {
                lits[*x as usize] += 1;
            }
        }
        lits[256] = 1;
        let (ll, dl) = (lengths(&lits, 15), lengths(&dists, 15));
        let (lc, dc) = (canonical(&ll), canonical(&dl));
        let nl = ll.iter().rposition(|x| *x > 0).map_or(257, |i| (i + 1).max(257));
        let nd = dl.iter().rposition(|x| *x > 0).map_or(1, |i| i + 1);
        // The lengths themselves, with their runs.
        let all: Vec<u8> = ll[..nl].iter().chain(&dl[..nd]).copied().collect();
        let mut runs: Vec<(usize, u32, u32)> = Vec::new();
        let mut i = 0;
        while i < all.len() {
            let k = all[i..].iter().take_while(|x| **x == all[i]).count();
            if all[i] == 0 && k >= 3 {
                let k = k.min(138);
                runs.push(if k < 11 { (17, k as u32 - 3, 3) } else { (18, k as u32 - 11, 7) });
                i += k;
            } else if k >= 4 {
                let k = k.min(7);
                runs.push((all[i] as usize, 0, 0));
                runs.push((16, k as u32 - 4, 2));
                i += k;
            } else {
                runs.push((all[i] as usize, 0, 0));
                i += 1;
            }
        }
        let mut freq = vec![0u32; 19];
        runs.iter().for_each(|r| freq[r.0] += 1);
        let cl = lengths(&freq, 7);
        let cc = canonical(&cl);
        let nc = ORDER.iter().rposition(|k| cl[*k] > 0).map_or(4, |i| (i + 1).max(4));
        self.put(last as u32 | 2 << 1, 3);
        self.put((nl - 257) as u32, 5);
        self.put((nd - 1) as u32, 5);
        self.put((nc - 4) as u32, 4);
        for k in &ORDER[..nc] {
            self.put(cl[*k] as u32, 3);
        }
        for (s, v, n) in runs {
            self.put(cc[s], cl[s] as u32);
            self.put(v, n);
        }
        for x in items {
            if x >> 31 == 1 {
                let (n, d) = ((x >> 16 & 0x7fff) as usize, (x & 0xffff) as usize);
                let (a, b) = (length_code(n), distance_code(d));
                self.put(lc[257 + a], ll[257 + a] as u32);
                self.put((n - LENGTHS[a].0 as usize) as u32, LENGTHS[a].1 as u32);
                self.put(dc[b], dl[b] as u32);
                self.put((d - DISTANCES[b].0 as usize) as u32, DISTANCES[b].1 as u32);
            } else {
                self.put(lc[x as usize], ll[x as usize] as u32);
            }
        }
        self.put(lc[256], ll[256] as u32);
        self.from = end;
        if self.from > 1 << 15 {
            let cut = self.from - (1 << 15);
            self.data.drain(..cut);
            self.from = 1 << 15;
        }
    }
}

/// The lengths of a Huffman code with none over `most` (the two rarest joined, again and again; too long = the counts
/// made more alike, and again).
pub(crate) fn lengths(freq: &[u32], most: u8) -> Vec<u8> {
    let mut freq: Vec<u32> = freq.to_vec();
    loop {
        let mut out = vec![0u8; freq.len()];
        let mut nodes: Vec<(u32, Vec<u16>)> = freq.iter().enumerate().filter(|x| *x.1 > 0).map(|(i, f)| (*f, vec![i as u16])).collect();
        if nodes.len() < 2 {
            // (A code needs two symbols to be full; some readers want it so.)
            for (_, s) in &nodes {
                out[s[0] as usize] = 1;
            }
            let other = usize::from(out[0] == 1);
            if out.len() > 1 && !nodes.is_empty() {
                out[other] = 1;
            }
            return out;
        }
        nodes.sort_by_key(|n| core::cmp::Reverse(n.0));
        while nodes.len() > 1 {
            let (Some(a), Some(b)) = (nodes.pop(), nodes.pop()) else { break };
            let mut s = a.1;
            s.extend(b.1);
            s.iter().for_each(|i| out[*i as usize] = out[*i as usize].saturating_add(1));
            let f = a.0 + b.0;
            let at = nodes.partition_point(|n| n.0 > f);
            nodes.insert(at, (f, s));
        }
        if out.iter().all(|l| *l <= most) {
            return out;
        }
        freq.iter_mut().filter(|f| **f > 0).for_each(|f| *f = *f / 2 + 1);
    }
}
/// The codes for these lengths, their bits in the order in which they are written.
pub(crate) fn canonical(lengths: &[u8]) -> Vec<u32> {
    let mut counts = [0u32; 17];
    lengths.iter().filter(|l| **l > 0).for_each(|l| counts[*l as usize] += 1);
    let mut next = [0u32; 17];
    for i in 1..16 {
        next[i + 1] = (next[i] + counts[i]) << 1;
    }
    lengths.iter().map(|l| {
        if *l == 0 {
            return 0;
        }
        let c = next[*l as usize];
        next[*l as usize] += 1;
        c.reverse_bits() >> (32 - *l as u32)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let mut x = 7u32;
        let noise: Vec<u8> = (0..150_000).map(|i| { x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345); if i % 3 == 0 { (x >> 16) as u8 } else { b'a' + (x >> 28) as u8 } }).collect();
        let text = b"acesta este un text care se repeta, se repeta, se repeta ".repeat(3000);
        for data in [&b""[..], b"a", b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &noise, &text] {
            for form in [Form::Raw, Form::Zlib, Form::Gzip] {
                let mut d = Deflate::new(form);
                let mut packed = Vec::new();
                for p in data.chunks(9_973) {
                    packed.extend(d.add(p));
                }
                packed.extend(d.end());
                for size in [1, 777, packed.len()] {
                    let mut i = Inflate::new(form);
                    let mut out = Vec::new();
                    for p in packed.chunks(size) {
                        let (o, good) = i.add(p);
                        assert!(good);
                        out.extend(o);
                    }
                    assert!(i.ended() && out == data);
                }
                assert!(!Inflate::new(form).add(&[&packed[..], b"x"].concat()).1);
            }
        }
        let mut d = Deflate::new(Form::Gzip);
        let n = d.add(&text).len() + d.end().len();
        assert!(n < 1500, "{n}");
    }
}
