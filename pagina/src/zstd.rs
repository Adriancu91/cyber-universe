//! Zstandard (RFC 8878), in pieces: `Content-Encoding: zstd`. Only the way out: nothing here compresses.
//! A window larger than 8 MB is refused, as RFC 9659 asks of browsers.

use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;

const MOST_WINDOW: usize = 8 << 20;
const BLOCK: usize = 128 << 10;
/// How much may come out at once: a small file may hold a huge one.
const PIECE: usize = 1 << 20;

/// Something in the data is wrong.
struct Bad;
type Res<T> = Result<T, Bad>;

/// The codes of lengths: (the first value, how many more bits).
#[rustfmt::skip]
const LITERAL_LENGTHS: [(u32, u8); 36] = [
    (0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 0), (12, 0), (13, 0), (14, 0), (15, 0),
    (16, 1), (18, 1), (20, 1), (22, 1), (24, 2), (28, 2), (32, 3), (40, 3), (48, 4), (64, 6), (128, 7), (256, 8), (512, 9), (1024, 10), (2048, 11), (4096, 12),
    (8192, 13), (16384, 14), (32768, 15), (65536, 16),
];
/// From the code 32 on; before it: the code and 3.
#[rustfmt::skip]
const MATCH_LENGTHS: [(u32, u8); 21] = [
    (35, 1), (37, 1), (39, 1), (41, 1), (43, 2), (47, 2), (51, 3), (59, 3), (67, 4), (83, 4), (99, 5), (131, 7), (259, 8), (515, 9), (1027, 10), (2051, 11), (4099, 12),
    (8195, 13), (16387, 14), (32771, 15), (65539, 16),
];
/// The tables that a block may use without writing them (RFC 8878, 3.1.1.3.2.2).
const LITERAL_USUAL: [i16; 36] = [4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1];
#[rustfmt::skip]
const MATCH_USUAL: [i16; 53] = [
    1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1,
];
const OFFSET_USUAL: [i16; 29] = [1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1];

/// Bits read from the end of a piece to its beginning; what is before the beginning is zeros.
struct Back<'a> {
    data: &'a [u8],
    /// How many bits are left; below zero = more was asked than there is.
    left: i64,
}
impl<'a> Back<'a> {
    fn new(data: &'a [u8]) -> Res<Back<'a>> {
        // (The highest bit that is set only marks the end.)
        match data.last() {
            Some(b) if *b != 0 => Ok(Back { data, left: data.len() as i64 * 8 - 1 - b.leading_zeros() as i64 }),
            _ => Err(Bad),
        }
    }
    /// The next `n` bits (at most 32), without taking them.
    fn look(&self, n: u8) -> u32 {
        if n == 0 {
            return 0;
        }
        let from = self.left - n as i64;
        let (skip, short) = if from < 0 { (0, (-from) as u32) } else { (from as usize, 0) };
        let mut v = 0u64;
        for (i, b) in self.data.iter().skip(skip / 8).take(6).enumerate() {
            v |= (*b as u64) << (8 * i);
        }
        v >>= skip % 8;
        // (Of a value that begins before the data only the upper part is there.)
        let kept = (n as u32).saturating_sub(short);
        v &= (1u64 << kept) - 1;
        if short >= 32 { 0 } else { (v << short) as u32 }
    }
    fn take(&mut self, n: u8) -> u32 {
        let v = self.look(n);
        self.left -= n as i64;
        v
    }
}

/// A table of finite state entropy: for each state the symbol, how many bits the next state takes, and from where it counts.
struct Fse {
    log: u8,
    cells: Vec<(u8, u8, u16)>,
}
impl Fse {
    fn one(symbol: u8) -> Fse {
        Fse { log: 0, cells: vec![(symbol, 0, 0)] }
    }
    fn new(counts: &[i16], log: u8) -> Res<Fse> {
        let size = 1usize << log;
        let mut cells = vec![(0u8, 0u8, 0u16); size];
        let mut next = vec![0u32; counts.len()];
        let mut high = size;
        for (s, c) in counts.iter().enumerate() {
            if *c == -1 {
                high = high.checked_sub(1).ok_or(Bad)?;
                cells[high].0 = s as u8;
                next[s] = 1;
            }
        }
        let (step, mask) = ((size >> 1) + (size >> 3) + 3, size - 1);
        let mut at = 0;
        for (s, c) in counts.iter().enumerate() {
            if *c <= 0 {
                continue;
            }
            next[s] = *c as u32;
            for _ in 0..*c {
                if at >= high {
                    return Err(Bad);
                }
                cells[at].0 = s as u8;
                // (The cells at the end are taken.)
                loop {
                    at = (at + step) & mask;
                    if at < high || at == 0 {
                        break;
                    }
                }
            }
        }
        if at != 0 {
            return Err(Bad);
        }
        for c in cells.iter_mut() {
            let n = next.get_mut(c.0 as usize).ok_or(Bad)?;
            if *n == 0 {
                return Err(Bad);
            }
            let bits = log as u32 - (31 - n.leading_zeros()).min(log as u32);
            c.1 = bits as u8;
            c.2 = ((*n << bits) as usize).checked_sub(size).ok_or(Bad)? as u16;
            *n += 1;
        }
        Ok(Fse { log, cells })
    }
    /// Reads how often each symbol comes; gives also how many bytes that took.
    fn read(data: &[u8], most_log: u8, most_symbol: usize) -> Res<(Fse, usize)> {
        let mut at = 0usize;
        let bits = |at: usize, n: usize| -> u32 {
            let mut v = 0u64;
            for i in 0..5 {
                v |= (data.get(at / 8 + i).copied().unwrap_or(0) as u64) << (8 * i);
            }
            ((v >> (at % 8)) & ((1u64 << n) - 1)) as u32
        };
        let log = bits(0, 4) as u8 + 5;
        at += 4;
        if log > most_log {
            return Err(Bad);
        }
        let mut left = 1i32 << log;
        let mut counts: Vec<i16> = Vec::new();
        while left > 0 {
            if counts.len() > most_symbol || at > data.len() * 8 {
                return Err(Bad);
            }
            let n = 32 - (left as u32 + 1).leading_zeros() as usize;
            let mut v = bits(at, n);
            let low = (1u32 << (n - 1)) - 1;
            let edge = (1u32 << n) - 1 - (left as u32 + 1);
            if v & low < edge {
                v &= low;
                at += n - 1;
            } else {
                if v > low {
                    v -= edge;
                }
                at += n;
            }
            let count = v as i32 - 1;
            left -= count.abs();
            counts.push(count as i16);
            if count == 0 {
                loop {
                    let more = bits(at, 2) as usize;
                    at += 2;
                    counts.resize(counts.len() + more, 0);
                    if more != 3 || counts.len() > most_symbol {
                        break;
                    }
                }
            }
        }
        if left != 0 || counts.len() > most_symbol + 1 || at.div_ceil(8) > data.len() {
            return Err(Bad);
        }
        Ok((Fse::new(&counts, log)?, at.div_ceil(8)))
    }
    fn cell(&self, state: usize) -> Res<(u8, u8, u16)> {
        self.cells.get(state).copied().ok_or(Bad)
    }
}

/// The letters of the literals: for each value of `bits` bits the letter and how many of them it takes.
struct Huffman {
    bits: u8,
    cells: Vec<(u8, u8)>,
}
impl Huffman {
    /// The description of a tree, and how many bytes it took.
    fn read(data: &[u8]) -> Res<(Huffman, usize)> {
        let head = *data.first().ok_or(Bad)? as usize;
        let mut weights: Vec<u8> = Vec::new();
        let used;
        if head >= 128 {
            let n = head - 127;
            used = 1 + n.div_ceil(2);
            for i in 0..n {
                let b = *data.get(1 + i / 2).ok_or(Bad)?;
                weights.push(if i % 2 == 0 { b >> 4 } else { b & 15 });
            }
        } else {
            used = 1 + head;
            let part = data.get(1..used).ok_or(Bad)?;
            let (table, n) = Fse::read(part, 6, 255)?;
            let mut b = Back::new(part.get(n..).ok_or(Bad)?)?;
            // Two states take turns.
            let mut states = [b.take(table.log) as usize, b.take(table.log) as usize];
            if b.left < 0 {
                return Err(Bad);
            }
            'all: loop {
                for k in 0..2 {
                    let (symbol, n, base) = table.cell(states[k])?;
                    weights.push(symbol);
                    states[k] = base as usize + b.take(n) as usize;
                    if b.left < 0 {
                        weights.push(table.cell(states[1 - k])?.0);
                        break 'all;
                    }
                    if weights.len() > 254 {
                        return Err(Bad);
                    }
                }
            }
        }
        let mut sum = 0u32;
        for w in &weights {
            if *w > 11 {
                return Err(Bad);
            }
            sum += (1u32 << *w) >> 1;
        }
        if sum == 0 {
            return Err(Bad);
        }
        // The weight of the last letter is not written: it fills the table.
        let bits = 32 - sum.leading_zeros();
        let rest = (1u32 << bits) - sum;
        if bits > 11 || !rest.is_power_of_two() || weights.len() > 255 {
            return Err(Bad);
        }
        weights.push(rest.trailing_zeros() as u8 + 1);
        let mut cells = Vec::with_capacity(1 << bits);
        for w in 1..=bits as u8 {
            for (s, _) in weights.iter().enumerate().filter(|x| *x.1 == w) {
                cells.resize(cells.len() + (1usize << (w - 1)), (s as u8, bits as u8 + 1 - w));
            }
        }
        if cells.len() != 1 << bits {
            return Err(Bad);
        }
        Ok((Huffman { bits: bits as u8, cells }, used))
    }
    /// One stream of letters.
    fn letters(&self, data: &[u8], n: usize, out: &mut Vec<u8>) -> Res<()> {
        let mut b = Back::new(data)?;
        for _ in 0..n {
            let (s, took) = *self.cells.get(b.look(self.bits) as usize).ok_or(Bad)?;
            b.left -= took as i64;
            out.push(s);
        }
        if b.left == 0 { Ok(()) } else { Err(Bad) }
    }
}

enum Step {
    /// The beginning of a frame.
    Frame,
    Block,
    /// Something that is not for us: how much of it is left.
    Skip(usize),
    Sum,
}

/// Takes the pieces of something compressed, gives what was in it.
pub struct Unzstd {
    input: Vec<u8>,
    step: Step,
    window: usize,
    /// A sum of what came out stands at the end of the frame.
    checked: bool,
    sum: Sum,
    /// How much the frame says that it holds, and how much has come of it.
    says: Option<u64>,
    came: u64,
    huffman: Option<Rc<Huffman>>,
    tables: [Option<Rc<Fse>>; 3],
    repeats: [usize; 3],
    out: Vec<u8>,
    /// Where this frame begins in `out` (nothing before it can be asked for).
    begin: usize,
    given: usize,
    frames: usize,
    /// There is more to come out without anything new: ask again with nothing.
    pub more: bool,
}
impl Default for Unzstd {
    fn default() -> Self {
        Self::new()
    }
}
impl Unzstd {
    pub fn new() -> Unzstd {
        Unzstd { input: Vec::new(), step: Step::Frame, window: 0, checked: false, sum: Sum::new(), says: None, came: 0, huffman: None, tables: [None, None, None], repeats: [1, 4, 8], out: Vec::new(), begin: 0, given: 0, frames: 0, more: false }
    }
    /// What the piece brings (about 1 MB at once: then `more` says that the same has to be asked again, with nothing new),
    /// and: is the whole thing good so far?
    pub fn add(&mut self, data: &[u8]) -> (Vec<u8>, bool) {
        self.more = false;
        self.input.extend_from_slice(data);
        let (mut at, mut good) = (0, true);
        loop {
            if self.out.len() - self.given >= PIECE {
                self.more = true;
                break;
            }
            match self.go(at) {
                Ok(Some(n)) => at += n,
                Ok(None) => break,
                Err(Bad) => {
                    good = false;
                    break;
                }
            }
        }
        self.input.drain(..at.min(self.input.len()));
        let fresh = self.out[self.given..].to_vec();
        // Only the window can be asked for again.
        if self.out.len() > 2 * self.window + PIECE {
            let old = self.out.len() - self.window;
            self.out.drain(..old);
            self.begin = self.begin.saturating_sub(old);
        }
        self.given = self.out.len();
        (fresh, good)
    }
    /// Is this a good place to end?
    pub fn ended(&self) -> bool {
        self.frames > 0 && matches!(self.step, Step::Frame) && self.input.is_empty()
    }
    /// One step, from this place of the input: how much it took; `None` = it is not all here yet.
    fn go(&mut self, at: usize) -> Res<Option<usize>> {
        let d = self.input.get(at..).unwrap_or_default();
        let number = |from: usize, n: usize| -> Option<u64> { d.get(from..from + n).map(|b| b.iter().rev().fold(0, |a, x| a << 8 | *x as u64)) };
        match self.step {
            Step::Skip(0) => {
                self.step = Step::Frame;
                Ok(Some(0))
            }
            Step::Skip(left) => {
                let n = left.min(d.len());
                self.step = Step::Skip(left - n);
                Ok(if n == 0 { None } else { Some(n) })
            }
            Step::Frame => {
                let Some(magic) = number(0, 4) else { return Ok(None) };
                if magic & 0xFFFF_FFF0 == 0x184D_2A50 {
                    let Some(n) = number(4, 4) else { return Ok(None) };
                    self.step = Step::Skip(n as usize);
                    self.frames += 1;
                    return Ok(Some(8));
                }
                if magic != 0xFD2F_B528 {
                    return Err(Bad);
                }
                let Some(head) = number(4, 1) else { return Ok(None) };
                let mut i = 5;
                let single = head & 32 != 0;
                if head & 8 != 0 {
                    return Err(Bad);
                }
                let mut window = 0;
                if !single {
                    let Some(w) = number(i, 1) else { return Ok(None) };
                    let base = 1u64 << (10 + (w >> 3));
                    window = base + base / 8 * (w & 7);
                    i += 1;
                }
                let id = [0, 1, 2, 4][(head & 3) as usize];
                match number(i, id) {
                    // (No dictionary is known here.)
                    Some(0) => {}
                    Some(_) => return Err(Bad),
                    None => return Ok(None),
                }
                i += id;
                let size = match head >> 6 {
                    0 => single as usize,
                    k => 1 << k,
                };
                let Some(says) = number(i, size) else { return Ok(None) };
                let says = if size == 2 { says + 256 } else { says };
                self.says = (size > 0).then_some(says);
                if single {
                    window = says;
                }
                if window > MOST_WINDOW as u64 {
                    return Err(Bad);
                }
                self.window = (window as usize).max(1024);
                self.checked = head & 4 != 0;
                (self.sum, self.came, self.huffman, self.tables, self.repeats) = (Sum::new(), 0, None, [None, None, None], [1, 4, 8]);
                self.begin = self.out.len();
                self.step = Step::Block;
                Ok(Some(i + size))
            }
            Step::Block => {
                let Some(head) = number(0, 3) else { return Ok(None) };
                let (last, kind, size) = (head & 1 != 0, head >> 1 & 3, (head >> 3) as usize);
                let most = self.window.min(BLOCK);
                if size > most {
                    return Err(Bad);
                }
                let here = if kind == 1 { 1 } else { size };
                let Some(b) = d.get(3..3 + here) else { return Ok(None) };
                let was = self.out.len();
                match kind {
                    0 => self.out.extend_from_slice(b),
                    1 => self.out.resize(was + size, b[0]),
                    2 => {
                        let b = b.to_vec();
                        self.block(&b, most)?;
                    }
                    _ => return Err(Bad),
                }
                self.came += (self.out.len() - was) as u64;
                if self.checked {
                    self.sum.add(&self.out[was..]);
                }
                if last {
                    if self.says.is_some_and(|n| n != self.came) {
                        return Err(Bad);
                    }
                    self.step = if self.checked { Step::Sum } else { Step::Frame };
                    self.frames += !self.checked as usize;
                }
                Ok(Some(3 + here))
            }
            Step::Sum => {
                let Some(sum) = number(0, 4) else { return Ok(None) };
                if sum as u32 != self.sum.end() as u32 {
                    return Err(Bad);
                }
                self.step = Step::Frame;
                self.frames += 1;
                Ok(Some(4))
            }
        }
    }

    /// The literals of a block, and how many bytes they took.
    fn literals(&mut self, b: &[u8], most: usize) -> Res<(Vec<u8>, usize)> {
        let head = *b.first().ok_or(Bad)?;
        let form = head >> 2 & 3;
        let number = |n: usize| -> Res<u64> { Ok(b.get(..n).ok_or(Bad)?.iter().rev().fold(0, |a, x| a << 8 | *x as u64)) };
        if head & 3 < 2 {
            let (size, at) = match form {
                0 | 2 => (head as u64 >> 3, 1),
                1 => (number(2)? >> 4, 2),
                _ => (number(3)? >> 4, 3),
            };
            let size = size as usize;
            if size > most {
                return Err(Bad);
            }
            if head & 3 == 1 {
                return Ok((vec![*b.get(at).ok_or(Bad)?; size], at + 1));
            }
            return Ok((b.get(at..at + size).ok_or(Bad)?.to_vec(), at + size));
        }
        let (at, bits) = [(3, 10), (3, 10), (4, 14), (5, 18)][form as usize];
        let v = number(at)? >> 4;
        let (size, packed) = ((v & ((1 << bits) - 1)) as usize, (v >> bits & ((1 << bits) - 1)) as usize);
        let mut part = b.get(at..at + packed).ok_or(Bad)?;
        if size > most {
            return Err(Bad);
        }
        if head & 3 == 2 {
            let (tree, n) = Huffman::read(part)?;
            self.huffman = Some(Rc::new(tree));
            part = part.get(n..).ok_or(Bad)?;
        }
        let tree = self.huffman.clone().ok_or(Bad)?;
        let mut out = Vec::with_capacity(size);
        if form == 0 {
            tree.letters(part, size, &mut out)?;
        } else {
            let one = size.div_ceil(4);
            let mut from = 6;
            for k in 0..4 {
                let n = if k < 3 { *part.get(2 * k).ok_or(Bad)? as usize | (*part.get(2 * k + 1).ok_or(Bad)? as usize) << 8 } else { part.len().checked_sub(from).ok_or(Bad)? };
                let count = if k < 3 { one } else { size.checked_sub(3 * one).ok_or(Bad)? };
                tree.letters(part.get(from..from + n).ok_or(Bad)?, count, &mut out)?;
                from += n;
            }
        }
        Ok((out, at + packed))
    }

    fn block(&mut self, b: &[u8], most: usize) -> Res<()> {
        let (literals, mut at) = self.literals(b, most)?;
        let byte = |at: usize| b.get(at).copied().ok_or(Bad);
        let first = byte(at)? as usize;
        at += 1;
        let count = match first {
            0..=127 => first,
            128..=254 => {
                at += 1;
                (first - 128) << 8 | byte(at - 1)? as usize
            }
            _ => {
                at += 2;
                (byte(at - 2)? as usize | (byte(at - 1)? as usize) << 8) + 0x7F00
            }
        };
        if count == 0 {
            self.out.extend_from_slice(&literals);
            return if at == b.len() { Ok(()) } else { Err(Bad) };
        }
        let modes = byte(at)?;
        at += 1;
        if modes & 3 != 0 {
            return Err(Bad);
        }
        // The tables of the lengths of literals, of the offsets, of the lengths of matches.
        let kinds: [(&[i16], u8, u8, usize); 3] = [(&LITERAL_USUAL, 6, 9, 35), (&OFFSET_USUAL, 5, 8, 31), (&MATCH_USUAL, 6, 9, 52)];
        for (k, (usual, log, most_log, most_symbol)) in kinds.into_iter().enumerate() {
            match modes >> (6 - 2 * k) & 3 {
                0 => self.tables[k] = Some(Rc::new(Fse::new(usual, log)?)),
                1 => {
                    let s = byte(at)?;
                    at += 1;
                    if s as usize > most_symbol {
                        return Err(Bad);
                    }
                    self.tables[k] = Some(Rc::new(Fse::one(s)));
                }
                2 => {
                    let (table, n) = Fse::read(b.get(at..).ok_or(Bad)?, most_log, most_symbol)?;
                    at += n;
                    self.tables[k] = Some(Rc::new(table));
                }
                // The one of the block before.
                _ => {}
            }
        }
        let [Some(lengths), Some(offsets), Some(matches)] = self.tables.clone() else { return Err(Bad) };
        let mut bits = Back::new(b.get(at..).ok_or(Bad)?)?;
        let (mut l, mut o, mut m) = (bits.take(lengths.log) as usize, bits.take(offsets.log) as usize, bits.take(matches.log) as usize);
        let end = self.out.len() + most;
        let mut used = 0;
        for i in 0..count {
            let (lc, ln, lb) = lengths.cell(l)?;
            let (oc, on, ob) = offsets.cell(o)?;
            let (mc, mn, mb) = matches.cell(m)?;
            let value = (1u64 << oc.min(31)) + bits.take(oc.min(31)) as u64;
            let copy = if mc < 32 { mc as u32 + 3 } else { let (base, more) = *MATCH_LENGTHS.get(mc as usize - 32).ok_or(Bad)?; base + bits.take(more) } as usize;
            let (base, more) = *LITERAL_LENGTHS.get(lc as usize).ok_or(Bad)?;
            let plain = (base + bits.take(more)) as usize;
            if i + 1 < count {
                l = lb as usize + bits.take(ln) as usize;
                m = mb as usize + bits.take(mn) as usize;
                o = ob as usize + bits.take(on) as usize;
            }
            if bits.left < 0 {
                return Err(Bad);
            }
            let r = &mut self.repeats;
            let back = if value > 3 {
                let x = value as usize - 3;
                *r = [x, r[0], r[1]];
                x
            } else {
                // One of the last three; without literals before it the next one is meant.
                match value as usize + (plain == 0) as usize {
                    1 => r[0],
                    2 => {
                        r.swap(0, 1);
                        r[0]
                    }
                    k => {
                        let x = if k == 3 { r[2] } else { r[0].checked_sub(1).ok_or(Bad)? };
                        *r = [x, r[0], r[1]];
                        x
                    }
                }
            };
            self.out.extend_from_slice(literals.get(used..used + plain).ok_or(Bad)?);
            used += plain;
            if back == 0 || back > self.out.len() - self.begin || back > self.window.max(self.came as usize) || self.out.len() + copy > end {
                return Err(Bad);
            }
            let from = self.out.len() - back;
            if back >= copy {
                self.out.extend_from_within(from..from + copy);
            } else {
                for k in from..from + copy {
                    let x = self.out[k];
                    self.out.push(x);
                }
            }
        }
        if bits.left != 0 {
            return Err(Bad);
        }
        self.out.extend_from_slice(&literals[used..]);
        if self.out.len() > end { Err(Bad) } else { Ok(()) }
    }
}

/// XXH64 (seed 0), as its description gives it: the sum at the end of a frame.
struct Sum {
    lanes: [u64; 4],
    rest: Vec<u8>,
    all: u64,
}
const P: [u64; 5] = [0x9E37_79B1_85EB_CA87, 0xC2B2_AE3D_27D4_EB4F, 0x1656_67B1_9E37_79F9, 0x85EB_CA77_C2B2_AE63, 0x27D4_EB2F_1656_67C5];
fn round(a: u64, x: u64) -> u64 {
    a.wrapping_add(x.wrapping_mul(P[1])).rotate_left(31).wrapping_mul(P[0])
}
fn word(b: &[u8]) -> u64 {
    b.iter().rev().fold(0, |a, x| a << 8 | *x as u64)
}
impl Sum {
    fn new() -> Sum {
        Sum { lanes: [P[0].wrapping_add(P[1]), P[1], 0, 0u64.wrapping_sub(P[0])], rest: Vec::new(), all: 0 }
    }
    fn add(&mut self, mut data: &[u8]) {
        self.all += data.len() as u64;
        let mut stripe = |s: &[u8]| {
            for (l, w) in self.lanes.iter_mut().zip(s.chunks_exact(8)) {
                *l = round(*l, word(w));
            }
        };
        if !self.rest.is_empty() {
            let n = (32 - self.rest.len()).min(data.len());
            self.rest.extend_from_slice(&data[..n]);
            data = &data[n..];
            if self.rest.len() < 32 {
                return;
            }
            stripe(&self.rest);
            self.rest.clear();
        }
        let whole = data.chunks_exact(32);
        self.rest.extend_from_slice(whole.remainder());
        whole.for_each(&mut stripe);
    }
    fn end(&self) -> u64 {
        let l = self.lanes;
        let mut h = if self.all >= 32 {
            let mut h = l[0].rotate_left(1).wrapping_add(l[1].rotate_left(7)).wrapping_add(l[2].rotate_left(12)).wrapping_add(l[3].rotate_left(18));
            for x in l {
                h = (h ^ round(0, x)).wrapping_mul(P[0]).wrapping_add(P[3]);
            }
            h
        } else {
            P[4]
        };
        h = h.wrapping_add(self.all);
        let eights = self.rest.chunks_exact(8);
        let mut rest = eights.remainder();
        for w in eights {
            h = (h ^ round(0, word(w))).rotate_left(27).wrapping_mul(P[0]).wrapping_add(P[3]);
        }
        if rest.len() >= 4 {
            h = (h ^ word(&rest[..4]).wrapping_mul(P[0])).rotate_left(23).wrapping_mul(P[1]).wrapping_add(P[2]);
            rest = &rest[4..];
        }
        for b in rest {
            h = (h ^ (*b as u64).wrapping_mul(P[4])).rotate_left(11).wrapping_mul(P[0]);
        }
        h = (h ^ h >> 33).wrapping_mul(P[1]);
        h = (h ^ h >> 29).wrapping_mul(P[2]);
        h ^ h >> 32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    fn whole(data: &[u8], piece: usize) -> Option<Vec<u8>> {
        let (mut u, mut out) = (Unzstd::new(), Vec::new());
        for p in data.chunks(piece.max(1)) {
            let (x, mut good) = u.add(p);
            out.extend(x);
            while good && u.more {
                let (x, g) = u.add(&[]);
                out.extend(x);
                good = g;
            }
            if !good {
                return None;
            }
        }
        u.ended().then_some(out)
    }

    #[test]
    fn a_small_text() {
        let hex = "28b52ffd24d2b501001402416e6120617265206d6572652c2069617220496f6e706572652e2073697369206d060081245020a9838c9280a6c0435159d76402be6d5595";
        let data: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
        let text = "Ana are mere, iar Ion are pere. Ana are si pere, iar Ion are si mere. ".repeat(3);
        assert_eq!(whole(&data, 1).as_deref(), Some(text.as_bytes()));
        // Two frames, one after another; a sum that is not right; an end that comes too early.
        assert_eq!(whole(&[&data[..], &data[..]].concat(), 9).map(|x| x.len()), Some(420));
        assert!(whole(&[&data[..data.len() - 1], &[0]].concat(), 9).is_none() && whole(&data[..data.len() - 1], 9).is_none());
    }

    /// `ZST=<folder>` with files made by another program (`n.raw`, `n.zst`): the same bytes come out, in pieces of any size; broken ones
    /// never break us.
    #[test]
    fn like_the_others() {
        let Some(folder) = std::env::var_os("ZST") else { return };
        let (mut n, mut seed) = (0, 7u64);
        loop {
            let at = std::path::Path::new(&folder);
            let (Ok(raw), Ok(zst)) = (std::fs::read(at.join(std::format!("{n}.raw"))), std::fs::read(at.join(std::format!("{n}.zst")))) else { break };
            for piece in [usize::MAX, 1000, 7] {
                if piece == 7 && zst.len() > 20_000 {
                    continue;
                }
                assert!(whole(&zst, piece).as_deref() == Some(&raw[..]), "{n} in pieces of {piece}");
            }
            for _ in 0..40 {
                let mut bad = zst.clone();
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let k = (seed >> 33) as usize % bad.len();
                bad[k] ^= 1 << (seed >> 29 & 7);
                let _ = whole(&bad, 5000);
                bad.truncate(k);
                assert!(whole(&bad, 5000).is_none() || k == 0);
            }
            n += 1;
        }
        assert!(n > 0);
    }
}
