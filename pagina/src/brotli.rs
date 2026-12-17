//! Brotli (RFC 7932), in pieces: `Content-Encoding: br`, `CompressionStream('brotli')` and `DecompressionStream('brotli')`.
//! The dictionary and the list of transforms are data of the RFC (Appendix A and B), written by `tools/gen_brotli.mjs`.

use crate::comprimare::{canonical, lengths};
use alloc::vec;
use alloc::vec::Vec;

/// All words, the short ones first.
const WORDS: &[u8; 122_784] = include_bytes!("brotli_dictionar.bin");
/// How many words of each length there are (a power of two).
const WORD_BITS: [u8; 25] = [0, 0, 0, 0, 10, 10, 11, 11, 10, 10, 10, 10, 10, 9, 9, 8, 7, 7, 8, 7, 7, 6, 6, 5, 5];
enum Change {
    Same,
    First,
    All,
    SkipFirst(usize),
    SkipLast(usize),
}
use Change::*;
#[rustfmt::skip]
const CHANGES: [(&str, Change, &str); 121] = [
    ("", Same, ""), ("", Same, " "), (" ", Same, " "), ("", SkipFirst(1), ""), ("", First, " "), ("", Same, " the "), (" ", Same, ""),
    ("s ", Same, " "), ("", Same, " of "), ("", First, ""), ("", Same, " and "), ("", SkipFirst(2), ""), ("", SkipLast(1), ""), (", ", Same, " "),
    ("", Same, ", "), (" ", First, " "), ("", Same, " in "), ("", Same, " to "), ("e ", Same, " "), ("", Same, "\""), ("", Same, "."),
    ("", Same, "\">"), ("", Same, "\n"), ("", SkipLast(3), ""), ("", Same, "]"), ("", Same, " for "), ("", SkipFirst(3), ""), ("", SkipLast(2), ""),
    ("", Same, " a "), ("", Same, " that "), (" ", First, ""), ("", Same, ". "), (".", Same, ""), (" ", Same, ", "), ("", SkipFirst(4), ""),
    ("", Same, " with "), ("", Same, "'"), ("", Same, " from "), ("", Same, " by "), ("", SkipFirst(5), ""), ("", SkipFirst(6), ""),
    (" the ", Same, ""), ("", SkipLast(4), ""), ("", Same, ". The "), ("", All, ""), ("", Same, " on "), ("", Same, " as "), ("", Same, " is "),
    ("", SkipLast(7), ""), ("", SkipLast(1), "ing "), ("", Same, "\n\t"), ("", Same, ":"), (" ", Same, ". "), ("", Same, "ed "),
    ("", SkipFirst(9), ""), ("", SkipFirst(7), ""), ("", SkipLast(6), ""), ("", Same, "("), ("", First, ", "), ("", SkipLast(8), ""),
    ("", Same, " at "), ("", Same, "ly "), (" the ", Same, " of "), ("", SkipLast(5), ""), ("", SkipLast(9), ""), (" ", First, ", "),
    ("", First, "\""), (".", Same, "("), ("", All, " "), ("", First, "\">"), ("", Same, "=\""), (" ", Same, "."), (".com/", Same, ""),
    (" the ", Same, " of the "), ("", First, "'"), ("", Same, ". This "), ("", Same, ","), (".", Same, " "), ("", First, "("), ("", First, "."),
    ("", Same, " not "), (" ", Same, "=\""), ("", Same, "er "), (" ", All, " "), ("", Same, "al "), (" ", All, ""), ("", Same, "='"),
    ("", All, "\""), ("", First, ". "), (" ", Same, "("), ("", Same, "ful "), (" ", First, ". "), ("", Same, "ive "), ("", Same, "less "),
    ("", All, "'"), ("", Same, "est "), (" ", First, "."), ("", All, "\">"), (" ", Same, "='"), ("", First, ","), ("", Same, "ize "), ("", All, "."),
    ("\u{a0}", Same, ""), (" ", Same, ","), ("", First, "=\""), ("", All, "=\""), ("", Same, "ous "), ("", All, ", "), ("", First, "='"),
    (" ", First, ","), (" ", All, "=\""), (" ", All, ", "), ("", All, ","), ("", All, "("), ("", All, ". "), (" ", All, "."), ("", All, "='"),
    (" ", All, ". "), (" ", First, "=\""), (" ", All, "='"), (" ", First, "='"),
];

/// What each code of a length means: the least value and how many more bits follow.
const INSERTS: [(u32, u8); 24] = [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 1), (8, 1), (10, 2), (14, 2), (18, 3), (26, 3), (34, 4), (50, 4), (66, 5), (98, 5), (130, 6), (194, 7), (322, 8), (578, 9), (1090, 10), (2114, 12), (6210, 14), (22594, 24)];
const COPIES: [(u32, u8); 24] = [(2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 1), (12, 1), (14, 2), (18, 2), (22, 3), (30, 3), (38, 4), (54, 4), (70, 5), (102, 5), (134, 6), (198, 7), (326, 8), (582, 9), (1094, 10), (2118, 24)];
const COUNTS: [(u32, u8); 26] = [(1, 2), (5, 2), (9, 2), (13, 2), (17, 3), (25, 3), (33, 3), (41, 3), (49, 4), (65, 4), (81, 4), (97, 4), (113, 5), (145, 5), (177, 5), (209, 5), (241, 6), (305, 6), (369, 7), (497, 8), (753, 9), (1265, 10), (2289, 11), (4337, 12), (8433, 13), (16625, 24)];
/// The groups of 64 codes "insert and copy": the first code of each kind.
const CELLS: [(u8, u8); 11] = [(0, 0), (0, 8), (0, 0), (0, 8), (8, 0), (8, 8), (0, 16), (16, 0), (8, 16), (16, 8), (16, 16)];
/// The order in which the lengths of the code of lengths are written.
const ORDER: [usize; 18] = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// The context of a literal in text: from the last byte (below 128) …
#[rustfmt::skip]
const AFTER: [u8; 128] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    8, 12, 16, 12, 12, 20, 12, 16, 24, 28, 12, 12, 32, 12, 36, 12, 44, 44, 44, 44, 44, 44, 44, 44, 44, 44, 32, 32, 24, 40, 28, 12,
    12, 48, 52, 52, 52, 48, 52, 52, 52, 48, 52, 52, 52, 52, 52, 48, 52, 52, 52, 52, 52, 48, 52, 52, 52, 52, 52, 24, 12, 28, 12, 12,
    12, 56, 60, 60, 60, 56, 60, 60, 60, 56, 60, 60, 60, 60, 60, 56, 60, 60, 60, 60, 60, 56, 60, 60, 60, 60, 60, 24, 12, 28, 12, 0,
];
/// … and from the one before it.
fn before(b: u8) -> u8 {
    match b {
        0..=32 | 127..=223 => 0,
        b'0'..=b'9' | b'A'..=b'Z' | 224.. => 2,
        b'a'..=b'z' => 3,
        _ => 1,
    }
}
fn signed(b: u8) -> u8 {
    match b {
        0 => 0,
        1..=15 => 1,
        16..=63 => 2,
        64..=127 => 3,
        128..=191 => 4,
        192..=239 => 5,
        240..=254 => 6,
        255 => 7,
    }
}
fn context(mode: u8, p1: u8, p2: u8) -> usize {
    (match mode {
        0 => p1 & 63,
        1 => p1 >> 2,
        2 => before(p2) | if p1 < 128 { AFTER[p1 as usize] } else { (p1 >> 6 & 1) << 1 | p1 & 1 },
        _ => signed(p1) << 3 | signed(p2),
    }) as usize
}

enum Stop {
    /// More input is needed.
    More,
    /// Enough has come out for now.
    Full,
    Bad,
}
type Res<T> = Result<T, Stop>;

/// The input, bit by bit.
#[derive(Default)]
struct Bits {
    input: Vec<u8>,
    at: usize,
}
impl Bits {
    /// The next bits (at least 32 of them; zeros after the end).
    fn see(&self) -> u64 {
        let mut b = [0; 8];
        let rest = self.input.get(self.at / 8..).unwrap_or(&[]);
        let n = rest.len().min(8);
        b[..n].copy_from_slice(&rest[..n]);
        u64::from_le_bytes(b) >> (self.at % 8)
    }
    fn skip(&mut self, n: usize) -> Res<()> {
        if self.at + n > self.input.len() * 8 {
            return Err(Stop::More);
        }
        self.at += n;
        Ok(())
    }
    fn take(&mut self, n: usize) -> Res<u32> {
        let v = self.see() & ((1 << n) - 1);
        self.skip(n)?;
        Ok(v as u32)
    }
    /// To the next whole byte; what is skipped has to be zero.
    fn align(&mut self) -> Res<()> {
        if self.take((8 - self.at % 8) % 8)? != 0 { Err(Stop::Bad) } else { Ok(()) }
    }
}

/// A prefix code: the symbols with at most 9 bits in a table, the long ones looked for by length.
struct Code {
    /// By the next 9 bits: symbol << 4 | length; 15 = longer.
    table: Vec<u16>,
    counts: [u16; 16],
    symbols: Vec<u16>,
}
const QUICK: usize = 9;
impl Code {
    fn one(symbol: u16) -> Code {
        Code { table: vec![symbol << 4; 1 << QUICK], counts: [0; 16], symbols: Vec::new() }
    }
    /// (The lengths make a full code: checked by who calls.)
    fn new(lengths: &[u8]) -> Code {
        let mut counts = [0u16; 16];
        lengths.iter().filter(|l| **l > 0).for_each(|l| counts[(*l & 15) as usize] += 1);
        let mut at = [0usize; 17];
        for i in 1..16 {
            at[i + 1] = at[i] + counts[i] as usize;
        }
        let mut symbols = vec![0; at[16]];
        for (s, l) in lengths.iter().enumerate().filter(|x| *x.1 > 0) {
            symbols[at[*l as usize]] = s as u16;
            at[*l as usize] += 1;
        }
        let mut table = vec![15; 1 << QUICK];
        for ((s, l), c) in lengths.iter().enumerate().zip(canonical(lengths)).filter(|x| x.0.1 > &0 && *x.0.1 as usize <= QUICK) {
            table[c as usize..].iter_mut().step_by(1 << l).for_each(|t| *t = (s as u16) << 4 | *l as u16);
        }
        Code { table, counts, symbols }
    }
    fn read(&self, b: &mut Bits) -> Res<usize> {
        let see = b.see();
        let t = self.table[see as usize & ((1 << QUICK) - 1)];
        if t & 15 != 15 {
            b.skip((t & 15) as usize)?;
            return Ok((t >> 4) as usize);
        }
        let (mut code, mut first, mut index) = (0usize, 0usize, 0usize);
        for i in 1..16 {
            let n = self.counts[i] as usize;
            code |= (see >> (i - 1) & 1) as usize;
            if code < first + n {
                b.skip(i)?;
                return self.symbols.get(index + code - first).map(|s| *s as usize).ok_or(Stop::Bad);
            }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        Err(Stop::Bad)
    }
    /// Reads the description of a code (RFC, 3.4 and 3.5).
    fn parse(b: &mut Bits, size: usize) -> Res<Code> {
        let skip = b.take(2)? as usize;
        if skip == 1 {
            let n = b.take(2)? as usize + 1;
            let bits = (usize::BITS - (size - 1).leading_zeros()) as usize;
            let mut s = [0usize; 4];
            for i in 0..n {
                s[i] = b.take(bits)? as usize;
                if s[i] >= size || s[..i].contains(&s[i]) {
                    return Err(Stop::Bad);
                }
            }
            let shape: [u8; 4] = match n {
                1 => return Ok(Code::one(s[0] as u16)),
                2 => [1, 1, 0, 0],
                3 => [1, 2, 2, 0],
                _ if b.take(1)? == 0 => [2; 4],
                _ => [1, 2, 3, 3],
            };
            let mut l = vec![0u8; size];
            (0..n).for_each(|i| l[s[i]] = shape[i]);
            return Ok(Code::new(&l));
        }
        let (mut l, mut space, mut used) = ([0u8; 18], 32i32, 0);
        for k in &ORDER[skip..] {
            let (v, n) = [(0, 2), (4, 2), (3, 2), (2, 3), (0, 2), (4, 2), (3, 2), (1, 4), (0, 2), (4, 2), (3, 2), (2, 3), (0, 2), (4, 2), (3, 2), (5, 4)][b.see() as usize & 15];
            b.skip(n)?;
            l[*k] = v;
            if v > 0 {
                used += 1;
                space -= 32 >> v;
                if space <= 0 {
                    break;
                }
            }
        }
        if used == 0 || (used > 1 && space != 0) {
            return Err(Stop::Bad);
        }
        let of = if used == 1 { Code::one(l.iter().position(|x| *x > 0).unwrap_or(0) as u16) } else { Code::new(&l) };
        let (mut l, mut space, mut last) = (Vec::with_capacity(size), 32768i32, 8u8);
        // The run under way: the value repeated (0 or `last`) and how often.
        let (mut kind, mut run) = (0usize, 0usize);
        while l.len() < size && space > 0 {
            let s = of.read(b)?;
            if s < 16 {
                run = 0;
                l.push(s as u8);
                if s > 0 {
                    last = s as u8;
                    space -= 32768 >> s;
                }
                continue;
            }
            let (more, v) = if s == 16 { (2, last) } else { (3, 0) };
            if kind != s {
                run = 0;
            }
            kind = s;
            let old = run;
            run = (if run > 0 { (run - 2) << more } else { 0 }) + b.take(more)? as usize + 3;
            if l.len() + run - old > size {
                return Err(Stop::Bad);
            }
            l.extend(core::iter::repeat_n(v, run - old));
            if v > 0 {
                space = space.saturating_sub(((run - old) as i32).saturating_mul(32768 >> v));
            }
        }
        if space != 0 { Err(Stop::Bad) } else { Ok(Code::new(&l)) }
    }
}

/// The blocks of one kind (literals, commands, distances): which type is on and how many are left in it.
struct Blocks {
    types: usize,
    codes: Option<(Code, Code)>,
    now: usize,
    was: usize,
    left: u32,
}
impl Blocks {
    fn parse(b: &mut Bits) -> Res<Blocks> {
        let types = small(b)?;
        let mut k = Blocks { types, codes: None, now: 0, was: 1, left: u32::MAX };
        if types > 1 {
            let c = (Code::parse(b, types + 2)?, Code::parse(b, 26)?);
            let n = c.1.read(b)?;
            k.left = ranged(b, &COUNTS, n)?;
            k.codes = Some(c);
        }
        Ok(k)
    }
    /// Goes to the next block when this one has ended.
    fn next(&mut self, b: &mut Bits) -> Res<()> {
        if self.left > 0 {
            return Ok(());
        }
        let Some(c) = &self.codes else {
            self.left = u32::MAX;
            return Ok(());
        };
        let t = match c.0.read(b)? {
            0 => self.was,
            1 => (self.now + 1) % self.types,
            n => n - 2,
        };
        let n = c.1.read(b)?;
        self.left = ranged(b, &COUNTS, n)?;
        (self.was, self.now) = (self.now, t);
        Ok(())
    }
}
fn ranged(b: &mut Bits, table: &[(u32, u8)], code: usize) -> Res<u32> {
    let (least, n) = *table.get(code).ok_or(Stop::Bad)?;
    Ok(least + b.take(n as usize)?)
}
/// A number from 1 to 256.
fn small(b: &mut Bits) -> Res<usize> {
    if b.take(1)? == 0 {
        return Ok(1);
    }
    let n = b.take(3)? as usize;
    Ok((1 << n) + 1 + b.take(n)? as usize)
}
/// Which code each context uses: how many codes, and the map.
fn map(b: &mut Bits, size: usize) -> Res<(usize, Vec<u8>)> {
    let trees = small(b)?;
    if trees == 1 {
        return Ok((1, vec![0; size]));
    }
    let runs = if b.take(1)? == 1 { b.take(4)? as usize + 1 } else { 0 };
    let code = Code::parse(b, trees + runs)?;
    let mut m: Vec<u8> = Vec::with_capacity(size);
    while m.len() < size {
        let s = code.read(b)?;
        if s == 0 || s > runs {
            m.push(if s == 0 { 0 } else { (s - runs) as u8 });
            continue;
        }
        let n = (1 << s) + b.take(s)? as usize;
        if m.len() + n > size {
            return Err(Stop::Bad);
        }
        m.resize(m.len() + n, 0);
    }
    if b.take(1)? == 1 {
        // "Inverse move-to-front"
        let mut list: Vec<u8> = (0..=255).collect();
        for x in &mut m {
            let i = *x as usize;
            *x = list[i];
            list[..=i].rotate_right(1);
        }
    }
    Ok((trees, m))
}

/// A part of the data with its own codes ("meta-block").
struct Part {
    literals: Blocks,
    commands: Blocks,
    distances: Blocks,
    postfix: u32,
    direct: usize,
    modes: Vec<u8>,
    literal_map: Vec<u8>,
    distance_map: Vec<u8>,
    literal_codes: Vec<Code>,
    command_codes: Vec<Code>,
    distance_codes: Vec<Code>,
}
impl Part {
    fn parse(b: &mut Bits) -> Res<Part> {
        let (literals, commands, distances) = (Blocks::parse(b)?, Blocks::parse(b)?, Blocks::parse(b)?);
        let postfix = b.take(2)?;
        let direct = (b.take(4)? as usize) << postfix;
        let modes = (0..literals.types).map(|_| b.take(2).map(|m| m as u8)).collect::<Res<Vec<u8>>>()?;
        let (nl, literal_map) = map(b, 64 * literals.types)?;
        let (nd, distance_map) = map(b, 4 * distances.types)?;
        let mut codes = |n: usize, size: usize| (0..n).map(|_| Code::parse(b, size)).collect::<Res<Vec<Code>>>();
        let (literal_codes, command_codes, distance_codes) = (codes(nl, 256)?, codes(commands.types, 704)?, codes(nd, 16 + direct + (48 << postfix))?);
        Ok(Part { literals, commands, distances, postfix, direct, modes, literal_map, distance_map, literal_codes, command_codes, distance_codes })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Window,
    Header,
    /// Bytes that are given as they are.
    Stored,
    /// Bytes that mean nothing.
    Skipped(usize),
    Command,
    /// `insert` literals, then `copy` bytes from before; true = from the last distance.
    Literals { insert: u32, copy: u32, same: bool },
    Distance { copy: u32, same: bool },
    Copy { from: usize, left: u32 },
    Done,
}

/// Takes the pieces of something compressed, gives what was in it.
pub struct Unbrotli {
    bits: Bits,
    step: Step,
    last: bool,
    window: usize,
    /// How much of this part is still to come.
    left: usize,
    part: Option<Part>,
    /// The last four distances, the newest first.
    ring: [usize; 4],
    out: Vec<u8>,
    /// How much came out, up to the window.
    total: usize,
    given: usize,
    pub more: bool,
}
/// How much may come out at once: a small file may hold a huge one.
const PIECE: usize = 1 << 20;
impl Default for Unbrotli {
    fn default() -> Self {
        Self::new()
    }
}
impl Unbrotli {
    pub fn new() -> Unbrotli {
        Unbrotli { bits: Bits::default(), step: Step::Window, last: false, window: 0, left: 0, part: None, ring: [4, 11, 15, 16], out: Vec::new(), total: 0, given: 0, more: false }
    }
    fn header(&mut self) -> Res<()> {
        if self.last {
            self.bits.align()?;
            self.step = Step::Done;
            return Ok(());
        }
        let b = &mut self.bits;
        let last = b.take(1)? == 1;
        if last && b.take(1)? == 1 {
            b.align()?;
            self.step = Step::Done;
            return Ok(());
        }
        let nibbles = b.take(2)? as usize + 4;
        if nibbles == 7 {
            if b.take(1)? == 1 {
                return Err(Stop::Bad);
            }
            let n = b.take(2)? as usize;
            let size = if n == 0 { 0 } else { b.take(8 * n)? as usize + 1 };
            if n > 1 && size <= 1 << (8 * (n - 1)) {
                return Err(Stop::Bad);
            }
            b.align()?;
            (self.last, self.step) = (last, Step::Skipped(size));
            return Ok(());
        }
        let size = b.take(4 * nibbles)? as usize + 1;
        if nibbles > 4 && size <= 1 << (4 * (nibbles - 1)) {
            return Err(Stop::Bad);
        }
        if !last && b.take(1)? == 1 {
            b.align()?;
            self.step = Step::Stored;
        } else {
            self.part = Some(Part::parse(b)?);
            self.step = Step::Command;
        }
        (self.last, self.left) = (last, size);
        Ok(())
    }
    fn came(&mut self, n: usize) {
        self.left -= n;
        self.total = (self.total + n).min(1 << 30);
    }
    /// One thing: nothing is kept of it when it does not end (`Stop::More`), except what is whole.
    fn go(&mut self) -> Res<()> {
        if self.out.len() - self.given >= PIECE {
            return Err(Stop::Full);
        }
        match self.step {
            Step::Window => {
                let b = &mut self.bits;
                let n = if b.take(1)? == 0 {
                    16
                } else {
                    match b.take(3)? {
                        0 => match b.take(3)? {
                            0 => 17,
                            1 => return Err(Stop::Bad),
                            n => 8 + n,
                        },
                        n => 17 + n,
                    }
                };
                self.window = (1 << n) - 16;
                self.step = Step::Header;
            }
            Step::Header => return self.header(),
            Step::Skipped(n) => {
                let k = n.min(self.bits.input.len() - self.bits.at / 8);
                self.bits.at += 8 * k;
                self.step = if k == n { Step::Header } else { Step::Skipped(n - k) };
                if k < n {
                    return Err(Stop::More);
                }
            }
            Step::Stored => {
                let at = self.bits.at / 8;
                let k = self.left.min(self.bits.input.len() - at).min(PIECE);
                self.out.extend_from_slice(&self.bits.input[at..at + k]);
                self.bits.at += 8 * k;
                self.came(k);
                if self.left == 0 {
                    self.step = Step::Header;
                } else if k == 0 {
                    return Err(Stop::More);
                }
            }
            Step::Command => {
                if self.left == 0 {
                    self.part = None;
                    self.step = Step::Header;
                    return Ok(());
                }
                let Some(p) = &mut self.part else { return Err(Stop::Bad) };
                let b = &mut self.bits;
                if p.commands.left == 0 {
                    return p.commands.next(b);
                }
                let s = p.command_codes[p.commands.now].read(b)?;
                let (i, c) = CELLS[s >> 6];
                let insert = ranged(b, &INSERTS, i as usize + (s >> 3 & 7))?;
                let copy = ranged(b, &COPIES, c as usize + (s & 7))?;
                p.commands.left -= 1;
                if insert as usize > self.left {
                    return Err(Stop::Bad);
                }
                self.step = Step::Literals { insert, copy, same: s < 128 };
            }
            Step::Literals { mut insert, copy, same } => {
                let Some(p) = &mut self.part else { return Err(Stop::Bad) };
                let b = &mut self.bits;
                let mut k = self.out.len();
                let (mut p1, mut p2) = (if k > 0 { self.out[k - 1] } else { 0 }, if k > 1 { self.out[k - 2] } else { 0 });
                let mut r = Ok(());
                while insert > 0 && r.is_ok() {
                    let back = b.at;
                    if p.literals.left == 0 {
                        r = p.literals.next(b);
                    } else {
                        let t = p.literal_map[64 * p.literals.now + context(p.modes[p.literals.now], p1, p2)];
                        match p.literal_codes[t as usize].read(b) {
                            Ok(v) => {
                                (p2, p1) = (p1, v as u8);
                                self.out.push(v as u8);
                                p.literals.left -= 1;
                                insert -= 1;
                            }
                            Err(e) => r = Err(e),
                        }
                    }
                    if r.is_err() {
                        b.at = back;
                    }
                }
                k = self.out.len() - k;
                self.came(k);
                self.step = if insert > 0 { Step::Literals { insert, copy, same } } else if self.left == 0 { Step::Command } else { Step::Distance { copy, same } };
                return r;
            }
            Step::Distance { copy, same } => return self.distance(copy, same),
            Step::Copy { from, left } => {
                let n = (left as usize).min(PIECE);
                let k = self.out.len() - from;
                for i in k..k + n {
                    self.out.push(self.out[i]);
                }
                self.came(n);
                self.step = if n == left as usize { Step::Command } else { Step::Copy { from, left: left - n as u32 } };
            }
            Step::Done => {}
        }
        Ok(())
    }
    fn distance(&mut self, copy: u32, same: bool) -> Res<()> {
        let Some(p) = &mut self.part else { return Err(Stop::Bad) };
        let b = &mut self.bits;
        let mut s = 0;
        if !same {
            if p.distances.left == 0 {
                return p.distances.next(b);
            }
            let t = p.distance_map[4 * p.distances.now + (copy as usize - 2).min(3)];
            s = p.distance_codes[t as usize].read(b)?;
        }
        let d = match s {
            0..4 => self.ring[s],
            4..16 => {
                let (d, by) = if s < 10 { (self.ring[0], (s - 4) / 2 + 1) } else { (self.ring[1], (s - 10) / 2 + 1) };
                if s % 2 == 1 { d + by } else { d.checked_sub(by).filter(|d| *d > 0).ok_or(Stop::Bad)? }
            }
            _ if s < 16 + p.direct => s - 15,
            _ => {
                let x = s - 16 - p.direct;
                let n = 1 + (x >> (p.postfix + 1));
                let start = ((2 + (x >> p.postfix & 1)) << n) - 4;
                let more = b.take(n)? as usize;
                ((start + more) << p.postfix) + (x & ((1 << p.postfix) - 1)) + p.direct + 1
            }
        };
        if !same {
            p.distances.left -= 1;
        }
        let most = self.window.min(self.total);
        if d <= most {
            if copy as usize > self.left {
                return Err(Stop::Bad);
            }
            if s != 0 {
                self.ring = [d, self.ring[0], self.ring[1], self.ring[2]];
            }
            self.step = Step::Copy { from: d, left: copy };
            return Ok(());
        }
        // A word of the dictionary, changed.
        let (len, id) = (copy as usize, d - most - 1);
        let bits = WORD_BITS.get(len).copied().filter(|b| *b > 0).ok_or(Stop::Bad)?;
        let first: usize = WORD_BITS[..len].iter().enumerate().filter(|x| *x.1 > 0).map(|(l, b)| l << b).sum();
        let at = first + (id & ((1 << bits) - 1)) * len;
        let (head, how, tail) = CHANGES.get(id >> bits).ok_or(Stop::Bad)?;
        let word = &WORDS[at..at + len];
        let start = self.out.len();
        self.out.extend_from_slice(head.as_bytes());
        let from = self.out.len();
        self.out.extend_from_slice(match how {
            SkipFirst(n) => word.get(*n..).unwrap_or(&[]),
            SkipLast(n) => &word[..len.saturating_sub(*n)],
            _ => word,
        });
        match how {
            First => {
                upper(&mut self.out[from..]);
            }
            All => {
                let mut i = from;
                while i < self.out.len() {
                    i += upper(&mut self.out[i..]);
                }
            }
            _ => {}
        }
        self.out.extend_from_slice(tail.as_bytes());
        let n = self.out.len() - start;
        if n > self.left {
            self.out.truncate(start);
            return Err(Stop::Bad);
        }
        self.came(n);
        self.step = Step::Command;
        Ok(())
    }
    /// What the piece brings (at most about 1 MB at once: then `more` says that the same has to be asked again, with
    /// nothing new), and: is the whole thing good so far?
    pub fn add(&mut self, data: &[u8]) -> (Vec<u8>, bool) {
        self.more = false;
        let ended = self.ended();
        self.bits.input.extend_from_slice(data);
        let mut good = true;
        while self.step != Step::Done {
            let back = self.bits.at;
            match self.go() {
                Ok(()) => {}
                Err(Stop::More) => {
                    // (These keep what they have read.)
                    if !matches!(self.step, Step::Literals { .. } | Step::Stored | Step::Skipped(_)) {
                        self.bits.at = back;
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
        let used = self.bits.at / 8;
        if self.ended() && (self.bits.at.div_ceil(8) < self.bits.input.len() || (ended && !data.is_empty())) {
            good = false;
        }
        self.bits.input.drain(..used.min(self.bits.input.len()));
        self.bits.at -= used * 8;
        let fresh = self.out[self.given..].to_vec();
        // Only the window can be asked for again.
        if self.out.len() > 2 * self.window + PIECE {
            self.out.drain(..self.out.len() - self.window);
        }
        self.given = self.out.len();
        (fresh, good)
    }
    pub fn ended(&self) -> bool {
        self.step == Step::Done
    }
}
/// Makes the first letter a capital, the simple way of the RFC; how many bytes it has.
fn upper(t: &mut [u8]) -> usize {
    match t.first() {
        Some(b'a'..=b'z') => t[0] ^= 32,
        Some(0xc0..=0xdf) => {
            if let Some(b) = t.get_mut(1) {
                *b ^= 32;
            }
            return 2;
        }
        Some(0xe0..) => {
            if let Some(b) = t.get_mut(2) {
                *b ^= 5;
            }
            return 3;
        }
        _ => {}
    }
    1
}

/// Compresses pieces: each 128 KB make a part with its own codes (one code for each kind; no words of the dictionary).
#[derive(Default)]
pub struct Brotli {
    /// What was not written yet, after the 128 KB before it.
    data: Vec<u8>,
    from: usize,
    begun: bool,
    last: usize,
    bits: u64,
    count: u32,
    out: Vec<u8>,
}
const BLOCK: usize = 1 << 17;
/// Literals (how many), then a repetition (length, distance).
struct Item {
    insert: usize,
    copy: usize,
    far: usize,
}
impl Brotli {
    pub fn new() -> Brotli {
        Brotli { last: 4, ..Brotli::default() }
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
    fn align(&mut self) {
        if self.count > 0 {
            self.put(0, 8 - self.count);
        }
    }
    pub fn add(&mut self, piece: &[u8]) -> Vec<u8> {
        if !self.begun {
            self.begun = true;
            // The window: 256 KB.
            self.put(1 | 1 << 1, 4);
        }
        self.data.extend_from_slice(piece);
        while self.data.len() - self.from > BLOCK {
            self.part(BLOCK);
        }
        core::mem::take(&mut self.out)
    }
    pub fn end(&mut self) -> Vec<u8> {
        let mut out = self.add(&[]);
        if self.data.len() > self.from {
            self.part(self.data.len() - self.from);
        }
        self.put(3, 2);
        self.align();
        out.append(&mut self.out);
        out
    }
    /// Repetitions found by the first four bytes (a hash and the places before with the same one).
    fn items(&self, end: usize) -> Vec<Item> {
        let d = &self.data[..end];
        let hash = |i: usize| (u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]).wrapping_mul(0x1e35_a7bd) >> 17) as usize;
        let (mut heads, mut earlier) = (vec![u32::MAX; 1 << 15], vec![u32::MAX; end]);
        let (mut seen, mut items, mut i, mut from, mut last) = (0, Vec::new(), self.from, self.from, self.last);
        while i < end {
            while seen < i && seen + 3 < end {
                let h = hash(seen);
                earlier[seen] = heads[h];
                heads[h] = seen as u32;
                seen += 1;
            }
            let (mut best, mut far, most) = (3, 0, (end - i).min(1 << 16));
            let same = |q: usize| (0..most).take_while(|k| d[q + k] == d[i + k]).count();
            if last <= i && same(i - last) > 3 {
                (best, far) = (same(i - last), last);
            }
            if i + 3 < end {
                let mut p = heads[hash(i)];
                for _ in 0..48 {
                    if p == u32::MAX || best >= most {
                        break;
                    }
                    let q = p as usize;
                    if d[q + best] == d[i + best] {
                        let k = same(q);
                        if k > best + usize::from(far == last) {
                            (best, far) = (k, i - q);
                        }
                    }
                    p = earlier[q];
                }
            }
            if best > 3 {
                items.push(Item { insert: i - from, copy: best, far });
                i += best;
                (from, last) = (i, far);
            } else {
                i += 1;
            }
        }
        if from < end {
            items.push(Item { insert: end - from, copy: 2, far: 0 });
        }
        items
    }
    fn part(&mut self, n: usize) {
        let end = self.from + n;
        let items = self.items(end);
        let code = |t: &[(u32, u8)], n: usize| t.iter().rposition(|l| l.0 as usize <= n).unwrap_or(0);
        // The symbol of a distance and what follows it.
        let distance = |d: usize| {
            let x = d + 3;
            let bits = x.ilog2() as usize - 1;
            (16 + 2 * (bits - 1) + (x >> bits & 1), (x & ((1 << bits) - 1)) as u32, bits as u32)
        };
        let (mut lits, mut coms, mut dists) = (vec![0u32; 256], vec![0u32; 704], vec![0u32; 64]);
        let (mut at, mut last, mut codes) = (self.from, self.last, Vec::with_capacity(items.len()));
        for x in &items {
            self.data[at..at + x.insert].iter().for_each(|b| lits[*b as usize] += 1);
            at += x.insert + if x.far > 0 { x.copy } else { 0 };
            let (i, c) = (code(&INSERTS, x.insert), code(&COPIES, x.copy));
            let same = x.far == last || x.far == 0;
            let quick = same && i < 8 && c < 16;
            let cell = if quick { c >> 3 } else { [[2, 3, 6], [4, 5, 8], [7, 9, 10]][i >> 3][c >> 3] };
            let s = cell << 6 | (i & 7) << 3 | c & 7;
            coms[s] += 1;
            let d = if x.far == 0 || quick { None } else { Some(if same { (0, 0, 0) } else { distance(x.far) }) };
            if let Some(d) = d {
                dists[d.0] += 1;
            }
            if x.far > 0 {
                last = x.far;
            }
            codes.push((i, c, s, d));
        }
        let shape = |f: &[u32]| if f.iter().filter(|x| **x > 0).count() < 2 { vec![0; f.len()] } else { lengths(f, 15) };
        let (ll, cl, dl) = (shape(&lits), shape(&coms), shape(&dists));
        let cost = |f: &[u32], l: &[u8]| f.iter().zip(l).map(|(f, l)| *f as usize * *l as usize).sum::<usize>();
        let extra: usize = codes.iter().map(|c| INSERTS[c.0].1 as usize + COPIES[c.1].1 as usize + c.3.map_or(0, |d| d.2 as usize)).sum();
        let stored = (cost(&lits, &ll) + cost(&coms, &cl) + cost(&dists, &dl) + extra) / 8 >= n;
        self.put(0, 1);
        let nibbles = if n > 1 << 16 { 5 } else { 4 };
        self.put(nibbles - 4, 2);
        self.put(n as u32 - 1, 4 * nibbles);
        self.put(stored as u32, 1);
        if stored {
            self.align();
            let Brotli { out, data, from, .. } = self;
            out.extend_from_slice(&data[*from..end]);
        } else {
            // One type of blocks of each kind, no direct distances, the plainest contexts, one code for each.
            self.put(0, 3 + 6 + 2 + 2);
            self.code(&lits, &ll);
            self.code(&coms, &cl);
            self.code(&dists, &dl);
            let (lc, cc, dc) = (canonical(&ll), canonical(&cl), canonical(&dl));
            let mut at = self.from;
            for (x, (i, c, s, d)) in items.iter().zip(codes) {
                self.put(cc[s], cl[s] as u32);
                self.put(x.insert as u32 - INSERTS[i].0, INSERTS[i].1 as u32);
                self.put(x.copy as u32 - COPIES[c].0, COPIES[c].1 as u32);
                for k in at..at + x.insert {
                    let b = self.data[k] as usize;
                    self.put(lc[b], ll[b] as u32);
                }
                at += x.insert + x.copy;
                if let Some((s, v, n)) = d {
                    self.put(dc[s], dl[s] as u32);
                    self.put(v, n);
                }
            }
            self.last = last;
        }
        self.from = end;
        if self.from > BLOCK {
            let cut = self.from - BLOCK;
            self.data.drain(..cut);
            self.from = BLOCK;
        }
    }
    /// Writes the description of a code.
    fn code(&mut self, freq: &[u32], l: &[u8]) {
        let Some(end) = l.iter().rposition(|x| *x > 0) else {
            let s = freq.iter().position(|f| *f > 0).unwrap_or(0);
            self.put(1, 4);
            self.put(s as u32, usize::BITS - (l.len() - 1).leading_zeros());
            return;
        };
        let mut runs: Vec<(usize, u32, u32)> = Vec::new();
        let (mut i, mut last) = (0, 8);
        while i <= end {
            let v = l[i];
            let mut k = l[i..=end].iter().take_while(|x| **x == v).count();
            i += k;
            if v > 0 && v != last {
                runs.push((v as usize, 0, 0));
                k -= 1;
                last = v;
            }
            if k < 3 {
                runs.extend(core::iter::repeat_n((v as usize, 0, 0), k));
                continue;
            }
            // A long run: several in a row count as the digits of one number.
            let (s, bits) = if v == 0 { (17, 3) } else { (16, 2) };
            let (mut k, at) = (k - 3, runs.len());
            loop {
                runs.push((s, (k & ((1 << bits) - 1)) as u32, bits));
                k >>= bits;
                if k == 0 {
                    break;
                }
                k -= 1;
            }
            runs[at..].reverse();
        }
        let mut f = vec![0u32; 18];
        runs.iter().for_each(|r| f[r.0] += 1);
        let one = f.iter().filter(|x| **x > 0).count() == 1;
        let h = if one { f.iter().map(|x| (*x > 0) as u8).collect() } else { lengths(&f, 5) };
        let hc = canonical(&h);
        self.put(0, 2);
        let mut space = 32;
        for k in ORDER {
            let (c, n) = [(0, 2), (7, 4), (3, 3), (2, 2), (1, 2), (15, 4)][h[k] as usize];
            self.put(c, n);
            if h[k] > 0 && !one {
                space -= 32 >> h[k];
                if space == 0 {
                    break;
                }
            }
        }
        for (s, v, n) in runs {
            if !one {
                self.put(hc[s], h[s] as u32);
            }
            self.put(v, n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(packed: &[u8], size: usize) -> (Vec<u8>, bool) {
        let (mut u, mut out) = (Unbrotli::new(), Vec::new());
        for p in packed.chunks(size) {
            let (mut o, mut good) = u.add(p);
            while good && u.more {
                out.extend(o);
                (o, good) = u.add(&[]);
            }
            out.extend(o);
            if !good {
                return (out, false);
            }
        }
        (out, u.ended())
    }
    #[test]
    fn there_and_back() {
        let mut x = 7u32;
        let noise: Vec<u8> = (0..300_000).map(|i| { x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345); if i % 3 == 0 { (x >> 16) as u8 } else { b'a' + (x >> 28) as u8 } }).collect();
        let text = b"acesta este un text care se repeta, se repeta, se repeta ".repeat(3000);
        for data in [&b""[..], b"a", b"ab", b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &noise, &text, &vec![0; 3 << 20]] {
            let (mut d, mut packed) = (Brotli::new(), Vec::new());
            for p in data.chunks(99_973) {
                packed.extend(d.add(p));
            }
            packed.extend(d.end());
            for size in [1, 777, packed.len()] {
                assert!(open(&packed, size) == (data.to_vec(), true));
            }
            assert!(!open(&[&packed[..], b"x"].concat(), packed.len() + 1).1);
            assert!(!open(&packed[..packed.len() - 1], packed.len()).1);
        }
    }
    /// Packed by another program (the one in Node.js, at its best): words of the dictionary, contexts, letters of other alphabets.
    #[test]
    fn made_elsewhere() {
        let text = "Știri și vești: „prețul” aurului — 1 234,50 lei; the time of the people, că așa e „bine”, în țară și în lume. Пример текста, 中文網頁 の例. Știri și vești: „prețul” aurului — 1 234,50 lei; the time of the people, că așa e „bine”, în țară și în lume. Пример текста, 中文網頁 の例. Încă o dată: ăâîșț ĂÂÎȘȚ, (x) => { return a[0] + \"b\"; } ";
        #[rustfmt::skip]
        let packed = [27, 170, 1, 192, 28, 7, 185, 57, 244, 66, 147, 159, 54, 141, 226, 174, 251, 191, 22, 233, 188, 165, 235, 38, 233, 141, 42, 167, 249, 48, 184, 7, 26, 165, 110, 11, 185, 238, 127, 20, 76, 6, 231, 81, 69, 250, 17, 131, 209, 0, 209, 201, 169, 30, 64, 46, 114, 190, 193, 153, 19, 109, 137, 71, 152, 24, 231, 57, 44, 215, 195, 163, 176, 99, 72, 53, 210, 3, 29, 136, 231, 19, 153, 24, 233, 155, 7, 134, 23, 200, 228, 177, 245, 64, 7, 62, 14, 98, 43, 214, 225, 129, 2, 99, 152, 76, 103, 189, 249, 8, 44, 89, 223, 46, 179, 12, 253, 61, 34, 51, 224, 137, 60, 200, 240, 192, 16, 116, 71, 126, 160, 247, 48, 28, 32, 231, 3, 102, 64, 212, 177, 176, 98, 91, 30, 52, 243, 142, 127, 1, 129, 155, 161, 155, 211, 51, 196, 215, 126, 223, 253, 47, 129, 167, 196, 235, 167, 129, 96, 97, 118, 8, 198, 92, 144, 248, 136, 217, 134, 25, 110, 12, 34, 57, 48, 69, 197, 76, 149, 90, 175, 149, 181, 247, 135, 178, 22, 21, 252, 113, 116, 238, 114, 2, 183, 173, 1];
        for size in [1, 10, 1000] {
            assert!(open(&packed, size) == (text.as_bytes().to_vec(), true));
        }
        // Spoiled data gives an error, or something else; never a crash.
        for i in 0..packed.len() * 8 {
            let mut p = packed;
            p[i / 8] ^= 1 << (i % 8);
            open(&p, 1000);
        }
    }
}
