//! Text encodings, after the WHATWG "Encoding" standard: reading (whole or in pieces) and writing, and how a page says
//! which one it is in (HTML 13.2.3.2).

use crate::encoding_cjk::{BIG5, EUC_KR, GB18030, GB18030_RANGES, JIS0208, JIS0212};
use crate::encoding_tables::TABLES;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

const LABELS: &[(&str, &str)] = &[
    ("UTF-8", "unicode-1-1-utf-8 unicode11utf8 unicode20utf8 utf-8 utf8 x-unicode20utf8"),
    ("IBM866", "866 cp866 csibm866 ibm866"),
    ("ISO-8859-2", "csisolatin2 iso-8859-2 iso-ir-101 iso8859-2 iso88592 iso_8859-2 iso_8859-2:1987 l2 latin2"),
    ("ISO-8859-3", "csisolatin3 iso-8859-3 iso-ir-109 iso8859-3 iso88593 iso_8859-3 iso_8859-3:1988 l3 latin3"),
    ("ISO-8859-4", "csisolatin4 iso-8859-4 iso-ir-110 iso8859-4 iso88594 iso_8859-4 iso_8859-4:1988 l4 latin4"),
    ("ISO-8859-5", "csisolatincyrillic cyrillic iso-8859-5 iso-ir-144 iso8859-5 iso88595 iso_8859-5 iso_8859-5:1988"),
    ("ISO-8859-6", "arabic asmo-708 csiso88596e csiso88596i csisolatinarabic ecma-114 iso-8859-6 iso-8859-6-e iso-8859-6-i iso-ir-127 iso8859-6 iso88596 iso_8859-6 iso_8859-6:1987"),
    ("ISO-8859-7", "csisolatingreek ecma-118 elot_928 greek greek8 iso-8859-7 iso-ir-126 iso8859-7 iso88597 iso_8859-7 iso_8859-7:1987 sun_eu_greek"),
    ("ISO-8859-8", "csiso88598e csisolatinhebrew hebrew iso-8859-8 iso-8859-8-e iso-ir-138 iso8859-8 iso88598 iso_8859-8 iso_8859-8:1988 visual"),
    ("ISO-8859-8-I", "csiso88598i iso-8859-8-i logical"),
    ("ISO-8859-10", "csisolatin6 iso-8859-10 iso-ir-157 iso8859-10 iso885910 l6 latin6"),
    ("ISO-8859-13", "iso-8859-13 iso8859-13 iso885913"),
    ("ISO-8859-14", "iso-8859-14 iso8859-14 iso885914"),
    ("ISO-8859-15", "csisolatin9 iso-8859-15 iso8859-15 iso885915 iso_8859-15 l9"),
    ("ISO-8859-16", "iso-8859-16"),
    ("KOI8-R", "cskoi8r koi koi8 koi8-r koi8_r"),
    ("KOI8-U", "koi8-ru koi8-u"),
    ("macintosh", "csmacintosh mac macintosh x-mac-roman"),
    ("windows-874", "dos-874 iso-8859-11 iso8859-11 iso885911 tis-620 windows-874"),
    ("windows-1250", "cp1250 windows-1250 x-cp1250"),
    ("windows-1251", "cp1251 windows-1251 x-cp1251"),
    (
        "windows-1252",
        "ansi_x3.4-1968 ascii cp1252 cp819 csisolatin1 ibm819 iso-8859-1 iso-ir-100 iso8859-1 iso88591 iso_8859-1 iso_8859-1:1987 l1 latin1 us-ascii windows-1252 x-cp1252",
    ),
    ("windows-1253", "cp1253 windows-1253 x-cp1253"),
    ("windows-1254", "cp1254 csisolatin5 iso-8859-9 iso-ir-148 iso8859-9 iso88599 iso_8859-9 iso_8859-9:1989 l5 latin5 windows-1254 x-cp1254"),
    ("windows-1255", "cp1255 windows-1255 x-cp1255"),
    ("windows-1256", "cp1256 windows-1256 x-cp1256"),
    ("windows-1257", "cp1257 windows-1257 x-cp1257"),
    ("windows-1258", "cp1258 windows-1258 x-cp1258"),
    ("x-mac-cyrillic", "x-mac-cyrillic x-mac-ukrainian"),
    ("GBK", "chinese csgb2312 csiso58gb231280 gb2312 gb_2312 gb_2312-80 gbk iso-ir-58 x-gbk"),
    ("gb18030", "gb18030"),
    ("Big5", "big5 big5-hkscs cn-big5 csbig5 x-x-big5"),
    ("EUC-JP", "cseucpkdfmtjapanese euc-jp x-euc-jp"),
    ("ISO-2022-JP", "csiso2022jp iso-2022-jp"),
    ("Shift_JIS", "csshiftjis ms932 ms_kanji shift-jis shift_jis sjis windows-31j x-sjis"),
    ("EUC-KR", "cseuckr csksc56011987 euc-kr iso-ir-149 korean ks_c_5601-1987 ks_c_5601-1989 ksc5601 ksc_5601 windows-949"),
    ("replacement", "csiso2022kr hz-gb-2312 iso-2022-cn iso-2022-cn-ext iso-2022-kr replacement"),
    ("UTF-16BE", "unicodefffe utf-16be"),
    ("x-user-defined", "x-user-defined"),
    ("UTF-16LE", "csunicode iso-10646-ucs-2 ucs-2 unicode unicodefeff utf-16 utf-16le"),
];

/// The encoding's name for a label already in lower case and trimmed.
pub fn name(label: &str) -> Option<&'static str> {
    LABELS.iter().find(|(_, l)| l.split(' ').any(|x| x == label)).map(|x| x.0)
}

/// The same name, as ours.
pub fn known(name: &str) -> Option<&'static str> {
    LABELS.iter().find(|l| l.0 == name).map(|l| l.0)
}

const fn digit(c: u8) -> u32 {
    (if c >= b'a' { c - b'a' + 10 } else { c - b'0' }) as u32
}

/// An index written as hexadecimal digits, four for each entry.
pub const fn unpack<const N: usize, const M: usize>(digits: &[u8; M]) -> [u16; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = (digit(digits[i * 4]) << 12 | digit(digits[i * 4 + 1]) << 8 | digit(digits[i * 4 + 2]) << 4 | digit(digits[i * 4 + 3])) as u16;
        i += 1;
    }
    out
}

/// The same with five digits.
pub const fn unpack5<const N: usize, const M: usize>(digits: &[u8; M]) -> [u32; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        let mut k = 0;
        while k < 5 {
            out[i] = out[i] << 4 | digit(digits[i * 5 + k]);
            k += 1;
        }
        i += 1;
    }
    out
}

// (In memory once, not at every use.)
static JIS0208_AT: &[u16] = &JIS0208;
static JIS0212_AT: &[u16] = &JIS0212;
static EUC_KR_AT: &[u16] = &EUC_KR;
static GB18030_AT: &[u16] = &GB18030;
static BIG5_AT: &[u32] = &BIG5;

fn at(index: &[u16], pointer: usize) -> Option<char> {
    index.get(pointer).filter(|c| **c != 0).and_then(|c| char::from_u32(*c as u32))
}

fn single(name: &str) -> Option<&'static [u16; 128]> {
    let name = if name == "ISO-8859-8-I" { "ISO-8859-8" } else { name };
    TABLES.iter().find(|t| t.0 == name).map(|t| &t.1)
}

/// What one look at the bytes gave.
enum Step {
    /// A character made of so many bytes.
    Char(char, usize),
    /// Wrong: U+FFFD for so many bytes.
    Bad(usize),
    /// Nothing to show for so many bytes.
    Skip(usize),
    /// The character may go on in what has not come yet.
    More,
}
use Step::*;

/// A wrong sequence of two bytes: an ASCII second one counts by itself.
fn wrong_pair(second: u8) -> Step {
    Bad(if second < 0x80 { 1 } else { 2 })
}

fn pair(c: Option<char>, second: u8) -> Step {
    c.map_or_else(|| wrong_pair(second), |c| Char(c, 2))
}

fn big5(b: &[u8]) -> Step {
    let (lead, Some(&t)) = (b[0], b.get(1)) else { return if matches!(b[0], 0x81..=0xFE) { More } else { Bad(1) } };
    if !matches!(lead, 0x81..=0xFE) {
        return Bad(1);
    }
    let offset = match t {
        0x40..=0x7E => 0x40,
        0xA1..=0xFE => 0x62,
        _ => return wrong_pair(t),
    };
    let pointer = (lead as usize - 0x81) * 157 + (t - offset) as usize;
    pair(BIG5_AT.get(pointer).filter(|c| **c != 0).and_then(|c| char::from_u32(*c)), t)
}

/// The pointers of Big5 that stand for two characters each.
fn big5_double(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x88, 0x62, ..] => Some("\u{ca}\u{304}"),
        [0x88, 0x64, ..] => Some("\u{ca}\u{30c}"),
        [0x88, 0xA3, ..] => Some("\u{ea}\u{304}"),
        [0x88, 0xA5, ..] => Some("\u{ea}\u{30c}"),
        _ => None,
    }
}

fn euc_jp(b: &[u8]) -> Step {
    let lead = b[0];
    if !matches!(lead, 0x8E | 0x8F | 0xA1..=0xFE) {
        return Bad(1);
    }
    let Some(&t) = b.get(1) else { return More };
    match (lead, t) {
        (0x8E, 0xA1..=0xDF) => Char(half_kana(t - 0xA1), 2),
        (0x8F, 0xA1..=0xFE) => {
            let Some(&u) = b.get(2) else { return More };
            let c = if u >= 0xA1 && u != 0xFF { at(JIS0212_AT, (t as usize - 0xA1) * 94 + u as usize - 0xA1) } else { None };
            c.map_or(Bad(if u < 0x80 { 2 } else { 3 }), |c| Char(c, 3))
        }
        (0xA1..=0xFE, 0xA1..=0xFE) => pair(at(JIS0208_AT, (lead as usize - 0xA1) * 94 + t as usize - 0xA1), t),
        _ => wrong_pair(t),
    }
}

fn half_kana(n: u8) -> char {
    char::from_u32(0xFF61 + n as u32).unwrap_or('\u{fffd}')
}

fn shift_jis(b: &[u8]) -> Step {
    let lead = b[0];
    match lead {
        0x80 => return Char('\u{80}', 1),
        0xA1..=0xDF => return Char(half_kana(lead - 0xA1), 1),
        0x81..=0x9F | 0xE0..=0xFC => {}
        _ => return Bad(1),
    }
    let Some(&t) = b.get(1) else { return More };
    if !matches!(t, 0x40..=0x7E | 0x80..=0xFC) {
        return wrong_pair(t);
    }
    let pointer = (lead as usize - if lead < 0xA0 { 0x81 } else { 0xC1 }) * 188 + t as usize - if t < 0x7F { 0x40 } else { 0x41 };
    if (8836..=10715).contains(&pointer) {
        return pair(char::from_u32((0xE000 - 8836 + pointer) as u32), t);
    }
    pair(at(JIS0208_AT, pointer), t)
}

fn euc_kr(b: &[u8]) -> Step {
    if !matches!(b[0], 0x81..=0xFE) {
        return Bad(1);
    }
    let Some(&t) = b.get(1) else { return More };
    pair(if matches!(t, 0x41..=0xFE) { at(EUC_KR_AT, (b[0] as usize - 0x81) * 190 + t as usize - 0x41) } else { None }, t)
}

fn gb18030(b: &[u8]) -> Step {
    match b[0] {
        0x80 => return Char('\u{20ac}', 1),
        0x81..=0xFE => {}
        _ => return Bad(1),
    }
    let Some(&t) = b.get(1) else { return More };
    if !t.is_ascii_digit() {
        let offset = match t {
            0x40..=0x7E => 0x40,
            0x80..=0xFE => 0x41,
            _ => return wrong_pair(t),
        };
        return pair(at(GB18030_AT, (b[0] as usize - 0x81) * 190 + (t - offset) as usize), t);
    }
    let Some(&u) = b.get(2) else { return More };
    if !matches!(u, 0x81..=0xFE) {
        return Bad(1);
    }
    let Some(&v) = b.get(3) else { return More };
    if !v.is_ascii_digit() {
        return Bad(1);
    }
    let pointer = (b[0] as u32 - 0x81) * 12600 + (t as u32 - 0x30) * 1260 + (u as u32 - 0x81) * 10 + v as u32 - 0x30;
    let c = match pointer {
        39420..189000 | 1237576.. => None,
        7457 => Some('\u{e7c7}'),
        _ => GB18030_RANGES.iter().rev().find(|r| r.0 <= pointer).and_then(|r| char::from_u32(r.1 + pointer - r.0)),
    };
    c.map_or(Bad(4), |c| Char(c, 4))
}

/// The states of ISO-2022-JP, with a mark for "an escape has just been read".
const ROMAN: u32 = 1;
const KATAKANA: u32 = 2;
const DOUBLE: u32 = 3;
const ESCAPED: u32 = 4;

fn iso_2022_jp(b: &[u8], mode: &mut u32) -> Step {
    let (c, state) = (b[0], *mode & 3);
    if c == 0x1B {
        let next = match (b.get(1), b.get(2)) {
            (None, _) | (Some(0x24 | 0x28), None) => return More,
            (Some(0x28), Some(0x42)) => 0,
            (Some(0x28), Some(0x4A)) => ROMAN,
            (Some(0x28), Some(0x49)) => KATAKANA,
            (Some(0x24), Some(0x40 | 0x42)) => DOUBLE,
            _ => {
                *mode = state;
                return Bad(1);
            }
        };
        let twice = *mode & ESCAPED != 0;
        *mode = next | ESCAPED;
        return if twice { Bad(3) } else { Skip(3) };
    }
    *mode = state;
    match (state, c) {
        (KATAKANA, 0x21..=0x5F) => Char(half_kana(c - 0x21), 1),
        (DOUBLE, 0x21..=0x7E) => match b.get(1) {
            None => More,
            Some(0x1B) => Bad(1),
            Some(&t @ 0x21..=0x7E) => at(JIS0208_AT, (c as usize - 0x21) * 94 + t as usize - 0x21).map_or(Bad(2), |c| Char(c, 2)),
            Some(_) => Bad(2),
        },
        (ROMAN, 0x5C) => Char('\u{a5}', 1),
        (ROMAN, 0x7E) => Char('\u{203e}', 1),
        (0 | ROMAN, 0..=0x7F) if c != 0x0E && c != 0x0F => Char(c as char, 1),
        _ => Bad(1),
    }
}

/// Reads as many whole characters as there are and adds them to `out`; with `last`, everything. The answer: how many
/// bytes were read (the others have to come again, before what follows), or `None` at the first wrong byte, with
/// `fatal`. `mode` is 0 at the beginning of a text, then what the piece before left.
pub fn decode_part(name: &str, b: &[u8], fatal: bool, last: bool, mode: &mut u32, out: &mut String) -> Option<usize> {
    if name.eq_ignore_ascii_case("utf-8") {
        // The last bytes may begin a character.
        let mut end = b.len();
        if !last {
            for k in 1..=b.len().min(3) {
                if b[b.len() - k] >= 0xC0 {
                    if core::str::from_utf8(&b[b.len() - k..]).is_err_and(|e| e.valid_up_to() == 0 && e.error_len().is_none()) {
                        end -= k;
                    }
                    break;
                }
            }
        }
        if fatal {
            out.push_str(core::str::from_utf8(&b[..end]).ok()?);
        } else {
            out.push_str(&String::from_utf8_lossy(&b[..end]));
        }
        return Some(end);
    }
    if let Some(order) = name.strip_prefix("UTF-16") {
        let unit = |i: usize| b.get(i..i + 2).map(|p| if order == "BE" { u16::from_be_bytes([p[0], p[1]]) } else { u16::from_le_bytes([p[0], p[1]]) });
        let mut i = 0;
        while i < b.len() {
            let (c, n) = match (unit(i), unit(i + 2)) {
                (Some(h @ 0xD800..=0xDBFF), Some(l @ 0xDC00..=0xDFFF)) => (char::from_u32(0x10000 + ((h as u32 & 0x3FF) << 10) + (l as u32 & 0x3FF)), 4),
                (None | Some(0xD800..=0xDBFF), None) if !last => break,
                (None | Some(0xD800..=0xDBFF), None) => (None, b.len() - i),
                (Some(u), _) => (char::from_u32(u as u32), 2),
                (None, Some(_)) => (None, 1),
            };
            match c {
                None if fatal => return None,
                c => out.push(c.unwrap_or('\u{fffd}')),
            }
            i += n;
        }
        return Some(b.len().min(i));
    }
    if name == "replacement" {
        // Everything together is one mistake.
        if *mode == 0 && !b.is_empty() {
            if fatal {
                return None;
            }
            out.push('\u{fffd}');
            *mode = 1;
        }
        return Some(b.len());
    }
    if let Some(table) = single(name) {
        out.reserve(b.len());
        for &c in b {
            match if c < 0x80 { c as u16 } else { table[(c - 0x80) as usize] } {
                0 if c != 0 && fatal => return None,
                0 if c != 0 => out.push('\u{fffd}'),
                c => out.push(char::from_u32(c as u32).unwrap_or('\u{fffd}')),
            }
        }
        return Some(b.len());
    }
    let one: fn(&[u8]) -> Step = match name {
        "Big5" => big5,
        "EUC-JP" => euc_jp,
        "Shift_JIS" => shift_jis,
        "EUC-KR" => euc_kr,
        "GBK" | "gb18030" => gb18030,
        "x-user-defined" => |b| Char(char::from_u32(0xF700 + b[0] as u32).unwrap_or('\u{fffd}'), 1),
        _ => |b| Char(b[0] as char, 1),
    };
    let states = name == "ISO-2022-JP";
    let mut i = 0;
    while i < b.len() {
        if b[i] < 0x80 && !states {
            out.push(b[i] as char);
            i += 1;
            continue;
        }
        match if states { iso_2022_jp(&b[i..], mode) } else { one(&b[i..]) } {
            Char(c, n) => {
                out.push(c);
                i += n;
            }
            Skip(n) => i += n,
            Bad(n) => {
                if let Some(t) = big5_double(&b[i..]).filter(|_| name == "Big5") {
                    out.push_str(t);
                    i += 2;
                    continue;
                }
                if fatal {
                    return None;
                }
                out.push('\u{fffd}');
                i += n;
            }
            More if !last => break,
            More => {
                if fatal {
                    return None;
                }
                out.push('\u{fffd}');
                // An escape that never ended is one mistake, and what followed it is read; any other unfinished
                // character is one mistake with all its bytes.
                i = if states && b[i] == 0x1B { i + 1 } else { b.len() };
                *mode &= 3;
            }
        }
    }
    Some(i)
}

/// Text of `bytes` in the encoding `name`; `fatal`: `None` at the first wrong byte (else U+FFFD).
pub fn decode(name: &str, bytes: &[u8], fatal: bool) -> Option<String> {
    let mut out = String::new();
    decode_part(name, bytes, fatal, true, &mut 0, &mut out).map(|_| out)
}

// ---- writing

/// The encoding in which the answers to a page in `name` are written ("get an output encoding").
pub fn output(name: &str) -> &str {
    if name == "replacement" || name.starts_with("UTF-16") { "UTF-8" } else { name }
}

/// A piece of an encoded text.
pub enum Piece<'a> {
    Bytes(&'a [u8]),
    /// This character does not exist in the encoding.
    Missing(char),
}

fn pointer(index: &[u16], c: char) -> Option<usize> {
    let c = u16::try_from(c as u32).ok()?;
    index.iter().position(|x| *x == c)
}

/// Bytes of one character that is not ASCII, in an encoding without states.
fn encode_char(name: &str, c: char) -> Option<([u8; 4], usize)> {
    let two = |a: usize, b: usize| Some(([a as u8, b as u8, 0, 0], 2));
    let one = |a: u32| Some(([a as u8, 0, 0, 0], 1));
    let n = c as u32;
    if let Some(table) = single(name) {
        return u16::try_from(n).ok().and_then(|n| table.iter().position(|x| *x == n)).and_then(|i| one(0x80 + i as u32));
    }
    match name {
        "x-user-defined" => (0xF780..=0xF7FF).contains(&n).then(|| one(n - 0xF700)).flatten(),
        "Big5" => {
            let first = (0xA1 - 0x81) * 157;
            let of = |x: &u32| *x == n;
            let p = first + if matches!(n, 0x2550 | 0x255E | 0x2561 | 0x256A | 0x5341 | 0x5345) { BIG5_AT[first..].iter().rposition(of) } else { BIG5_AT[first..].iter().position(of) }?;
            two(p / 157 + 0x81, p % 157 + if p % 157 < 0x3F { 0x40 } else { 0x62 })
        }
        "EUC-KR" => pointer(EUC_KR_AT, c).and_then(|p| two(p / 190 + 0x81, p % 190 + 0x41)),
        "EUC-JP" | "Shift_JIS" => {
            let sjis = name == "Shift_JIS";
            match n {
                0x80 if sjis => return one(0x80),
                0xA5 => return one(0x5C),
                0x203E => return one(0x7E),
                0xFF61..=0xFF9F if sjis => return one(n - 0xFF61 + 0xA1),
                0xFF61..=0xFF9F => return two(0x8E, (n - 0xFF61 + 0xA1) as usize),
                _ => {}
            }
            let c = if n == 0x2212 { '\u{ff0d}' } else { c };
            if !sjis {
                return pointer(&JIS0208_AT[..8836], c).and_then(|p| two(p / 94 + 0xA1, p % 94 + 0xA1));
            }
            // (Not the place where NEC's characters are for the second time.)
            let p = pointer(&JIS0208_AT[..8272], c).or_else(|| pointer(&JIS0208_AT[8836..], c).map(|p| p + 8836))?;
            two(p / 188 + if p / 188 < 0x1F { 0x81 } else { 0xC1 }, p % 188 + if p % 188 < 0x3F { 0x40 } else { 0x41 })
        }
        "GBK" | "gb18030" => {
            if n == 0xE5E5 {
                return None;
            }
            if n == 0x20AC && name == "GBK" {
                return one(0x80);
            }
            const OLD: [(u32, usize, usize); 18] = [
                (0xE78D, 0xA6, 0xD9), (0xE78E, 0xA6, 0xDA), (0xE78F, 0xA6, 0xDB), (0xE790, 0xA6, 0xDC), (0xE791, 0xA6, 0xDD), (0xE792, 0xA6, 0xDE), (0xE793, 0xA6, 0xDF), (0xE794, 0xA6, 0xEC), (0xE795, 0xA6, 0xED),
                (0xE796, 0xA6, 0xF3), (0xE81E, 0xFE, 0x59), (0xE826, 0xFE, 0x61), (0xE82B, 0xFE, 0x66), (0xE82C, 0xFE, 0x67), (0xE832, 0xFE, 0x6D), (0xE843, 0xFE, 0x7E), (0xE854, 0xFE, 0x90), (0xE864, 0xFE, 0xA0),
            ];
            if let Some(x) = OLD.iter().find(|x| x.0 == n) {
                return two(x.1, x.2);
            }
            if let Some(p) = pointer(GB18030_AT, c) {
                return two(p / 190 + 0x81, p % 190 + if p % 190 < 0x3F { 0x40 } else { 0x41 });
            }
            if name == "GBK" {
                return None;
            }
            let p = if n == 0xE7C7 { 7457 } else { GB18030_RANGES.iter().rev().find(|r| r.1 <= n).map(|r| r.0 + n - r.1)? };
            Some(([(p / 12600) as u8 + 0x81, (p / 1260 % 10) as u8 + 0x30, (p / 10 % 126) as u8 + 0x81, (p % 10) as u8 + 0x30], 4))
        }
        _ => None,
    }
}

/// Writes `text` in the encoding `name`, piece by piece.
pub fn encode(name: &str, text: &str, put: &mut dyn FnMut(Piece<'_>)) {
    let name = output(name);
    if name.eq_ignore_ascii_case("utf-8") {
        return put(Piece::Bytes(text.as_bytes()));
    }
    if name == "ISO-2022-JP" {
        let state = core::cell::Cell::new(0);
        for c in text.chars() {
            let go = |to: u32, put: &mut dyn FnMut(Piece<'_>)| {
                if state.replace(to) != to {
                    put(Piece::Bytes(if to == 0 { b"\x1b(B" } else if to == ROMAN { b"\x1b(J" } else { b"\x1b$B" }));
                }
            };
            match c {
                '\u{e}' | '\u{f}' | '\u{1b}' => {
                    if state.get() == DOUBLE {
                        go(0, put);
                    }
                    put(Piece::Missing('\u{fffd}'));
                }
                '\\' | '~' => {
                    go(0, put);
                    put(Piece::Bytes(&[c as u8]));
                }
                '\u{a5}' | '\u{203e}' => {
                    go(ROMAN, put);
                    put(Piece::Bytes(if c == '\u{a5}' { b"\\" } else { b"~" }));
                }
                '\0'..='\x7f' => {
                    // (The Roman set has the same letters.)
                    if state.get() != ROMAN {
                        go(0, put);
                    }
                    put(Piece::Bytes(&[c as u8]));
                }
                _ => {
                    let full = match c {
                        '\u{2212}' => '\u{ff0d}',
                        '\u{ff61}'..='\u{ff9f}' => FULL_KANA.chars().nth(c as usize - 0xFF61).unwrap_or(c),
                        c => c,
                    };
                    match pointer(&JIS0208_AT[..8836], full) {
                        Some(p) => {
                            go(DOUBLE, put);
                            put(Piece::Bytes(&[(p / 94) as u8 + 0x21, (p % 94) as u8 + 0x21]));
                        }
                        None => {
                            if state.get() == DOUBLE {
                                go(0, put);
                            }
                            put(Piece::Missing(c));
                        }
                    }
                }
            }
        }
        if state.get() != 0 {
            put(Piece::Bytes(b"\x1b(B"));
        }
        return;
    }
    for c in text.chars() {
        if c.is_ascii() {
            put(Piece::Bytes(&[c as u8]));
            continue;
        }
        match encode_char(name, c) {
            Some((b, n)) => put(Piece::Bytes(&b[..n])),
            None => put(Piece::Missing(c)),
        }
    }
}

/// The wide forms of U+FF61–U+FF9F (index-iso-2022-jp-katakana.txt).
const FULL_KANA: &str = "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン゛゜";

/// The whole text; what the encoding does not have is written `&#…;` (forms).
pub fn encode_html(name: &str, text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    encode(name, text, &mut |p| match p {
        Piece::Bytes(b) => out.extend(b),
        Piece::Missing(c) => out.extend(format!("&#{};", c as u32).bytes()),
    });
    out
}

/// An address whose query is written in the encoding of the page it stands in ("" = none): only the old encodings change anything, and
/// only in addresses of the usual schemes (URL 4.4, "percent-encode after encoding").
pub fn address<'a>(text: &'a str, base: &str, name: &str) -> alloc::borrow::Cow<'a, str> {
    let end = text.find('#').unwrap_or(text.len());
    let Some(q) = text[..end].find('?') else { return text.into() };
    if name.is_empty() || output(name) == "UTF-8" || text[q..end].is_ascii() && name != "ISO-2022-JP" {
        return text.into();
    }
    let scheme = |t: &str| t.trim_start().split_once(':').map(|s| s.0.to_ascii_lowercase()).filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c)));
    if !matches!(scheme(&text[..q]).or_else(|| scheme(base)).as_deref(), Some("http" | "https" | "ftp" | "file")) {
        return text.into();
    }
    let mut out = text[..=q].to_string();
    let clean: String = text[q + 1..end].chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
    let clean = if end == text.len() { clean.trim_end_matches(|c| c <= ' ') } else { &clean };
    encode(name, clean, &mut |p| match p {
        Piece::Bytes(b) => b.iter().for_each(|c| match c {
            0x21 | 0x24..=0x26 | 0x28..=0x3B | 0x3D | 0x3F..=0x7E => out.push(*c as char),
            c => out.push_str(&format!("%{c:02X}")),
        }),
        Piece::Missing(c) => out.push_str(&format!("%26%23{}%3B", c as u32)),
    });
    out.push_str(&text[end..]);
    out.into()
}

// ---- files

/// A byte order mark: its encoding and how long it is.
pub fn mark(b: &[u8]) -> Option<(&'static str, usize)> {
    match b {
        [0xef, 0xbb, 0xbf, ..] => Some(("UTF-8", 3)),
        [0xfe, 0xff, ..] => Some(("UTF-16BE", 2)),
        [0xff, 0xfe, ..] => Some(("UTF-16LE", 2)),
        _ => None,
    }
}

/// What the first lines of an HTML file say about its encoding ("prescan a byte stream").
fn prescan(b: &[u8]) -> Option<&'static str> {
    let b = &b[..b.len().min(1024)];
    let ws = |c: u8| matches!(c, 9 | 10 | 12 | 13 | 32);
    let find = |from: usize, what: &[u8]| b.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| from + i);
    // One attribute: its name and value in lower case, and where the next one begins.
    let attribute = |mut i: usize| -> Option<(Option<(String, String)>, usize)> {
        while ws(*b.get(i)?) || b[i] == b'/' {
            i += 1;
        }
        if b[i] == b'>' {
            return Some((None, i));
        }
        let (mut name, mut value) = (String::new(), String::new());
        loop {
            match *b.get(i)? {
                b'=' if !name.is_empty() => break,
                c if ws(c) => break,
                b'/' | b'>' => return Some((Some((name, value)), i)),
                c => name.push(c.to_ascii_lowercase() as char),
            }
            i += 1;
        }
        while ws(*b.get(i)?) {
            i += 1;
        }
        if b[i] != b'=' {
            return Some((Some((name, value)), i));
        }
        i += 1;
        while ws(*b.get(i)?) {
            i += 1;
        }
        let quote = Some(b[i]).filter(|c| matches!(c, b'"' | b'\''));
        if quote.is_some() {
            i += 1;
        }
        loop {
            let c = *b.get(i)?;
            if Some(c) == quote {
                return Some((Some((name, value)), i + 1));
            }
            if quote.is_none() && (ws(c) || c == b'>') {
                return Some((Some((name, value)), i));
            }
            value.push(c.to_ascii_lowercase() as char);
            i += 1;
        }
    };
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &b[i..];
        if rest.starts_with(b"<!--") {
            i = find(i + 2, b"-->")? + 3;
        } else if rest.len() > 5 && rest[1..5].eq_ignore_ascii_case(b"meta") && (ws(rest[5]) || rest[5] == b'/') {
            i += 5;
            let (mut seen, mut pragma, mut needs, mut found): (Vec<String>, _, _, _) = (Vec::new(), false, None, None);
            while let (Some((name, value)), next) = attribute(i)? {
                i = next;
                if seen.contains(&name) {
                    continue;
                }
                match name.as_str() {
                    "http-equiv" => pragma |= value == "content-type",
                    "content" if found.is_none() => {
                        if let Some(n) = charset_in(&value) {
                            (found, needs) = (Some(n), Some(true));
                        }
                    }
                    "charset" => (found, needs) = (Some(self::name(value.trim())), Some(false)),
                    _ => {}
                }
                seen.push(name);
            }
            if let Some(Some(n)) = found.filter(|_| needs == Some(false) || pragma) {
                return Some(if n.starts_with("UTF-16") { "UTF-8" } else if n == "x-user-defined" { "windows-1252" } else { n });
            }
        } else if rest.len() > 1 && (rest[1].is_ascii_alphabetic() || rest.len() > 2 && rest[1] == b'/' && rest[2].is_ascii_alphabetic()) {
            i += b[i..].iter().position(|c| ws(*c) || *c == b'>')?;
            while let (Some(_), next) = attribute(i)? {
                i = next;
            }
        } else if rest.len() > 1 && matches!(rest[1], b'!' | b'/' | b'?') {
            i = find(i, b">")? + 1;
        } else {
            i += 1;
        }
    }
    None
}

/// "Extracting a character encoding from a meta element": `Some(None)` = it names one that we do not know.
fn charset_in(content: &str) -> Option<Option<&'static str>> {
    let mut rest = content;
    loop {
        rest = rest[rest.find("charset")? + 7..].trim_start();
        if let Some(r) = rest.strip_prefix('=') {
            rest = r.trim_start();
            break;
        }
    }
    let label = match rest.chars().next()? {
        q @ ('"' | '\'') => rest[1..].split_once(q)?.0,
        _ => rest.split([' ', '\t', '\n', '\r', '\x0c', ';']).next()?,
    };
    Some(name(label.trim()))
}

/// The `encoding` of an XML declaration.
fn xml_says(b: &[u8]) -> Option<&'static str> {
    let head: String = b.iter().take(200).map(|c| c.to_ascii_lowercase() as char).collect();
    let d = head.strip_prefix("<?xml")?.split_once("?>")?.0.split_once("encoding")?.1.trim_start().strip_prefix('=')?.trim_start();
    let q = d.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    name(d[1..].split_once(q)?.0).map(|n| if n.starts_with("UTF-16") { "UTF-8" } else { n })
}

/// The encoding of a file and how long its byte order mark is: a mark wins, then the `charset` of its type, then what its
/// first lines say. `None`: nobody says anything. `b` = its beginning (at least 1024 bytes, or all).
pub fn find(b: &[u8], charset: &str, html: bool) -> (Option<&'static str>, usize) {
    if let Some((n, len)) = mark(b) {
        return (Some(n), len);
    }
    (name(charset.trim().to_ascii_lowercase().as_str()).or_else(|| if html { prescan(b) } else { xml_says(b) }), 0)
}

/// The text of a file and its encoding. Without anything that says it: the one of the page it belongs to (`or`, a name or
/// ""); without one, for HTML the one that its text looks like (`ghicit`; windows-1252 even if it looks like UTF-8: so says the standard) and UTF-8 for the rest.
pub fn file_text(b: &[u8], charset: &str, html: bool, or: &str) -> (String, &'static str) {
    // Modules and JSON are always UTF-8 (RFC 8259, 8.1).
    if charset == "only utf-8" {
        return (String::from_utf8_lossy(b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b)).into_owned(), "UTF-8");
    }
    let (said, skip) = find(b, charset, html);
    let rest = &b[skip..];
    let n = said.or_else(|| known(or)).unwrap_or_else(|| if html { crate::ghicit::guess(rest, "") } else { "UTF-8" });
    (decode(n, rest, false).unwrap_or_default(), n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_and_whole_agree() {
        // Every two-byte sequence, also cut after the first byte, then written back.
        for name in ["Big5", "EUC-JP", "Shift_JIS", "EUC-KR", "GBK", "gb18030"] {
            for lead in 0x80..=0xFFu8 {
                for t in 0..=0xFFu8 {
                    let b = [lead, t, b'a'];
                    let whole = decode(name, &b, false).unwrap();
                    let (mut out, mut mode, mut rest) = (String::new(), 0, Vec::new());
                    for (i, c) in b.iter().enumerate() {
                        rest.push(*c);
                        let n = decode_part(name, &rest, false, i == 2, &mut mode, &mut out).unwrap();
                        rest.drain(..n);
                    }
                    assert_eq!(whole, out, "{name} {b:x?}");
                    if let Some(text) = decode(name, &b, true) {
                        let back = encode_html(name, &text);
                        assert!(!back.is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn writes_what_it_reads() {
        let t = "日本語テキスト、漢字とカナ";
        for n in ["EUC-JP", "ISO-2022-JP", "Shift_JIS", "gb18030", "UTF-8"] {
            assert_eq!(decode(n, &encode_html(n, t), true).as_deref(), Some(t), "{n}");
        }
        assert_eq!(encode_html("windows-1252", "a€ș"), b"a\x80&#537;");
        assert_eq!(decode("gb18030", &encode_html("gb18030", "ș😀€"), true).as_deref(), Some("ș😀€"));
        assert_eq!(address("/x?q=é#ș", "http://a.ro/", "windows-1252"), "/x?q=%E9#ș");
        assert_eq!(address("/x?q=ș", "http://a.ro/", "windows-1252"), "/x?q=%26%23537%3B");
    }

    #[test]
    fn says_its_encoding() {
        let says = |t: &str| find(t.as_bytes(), "", true).0;
        assert_eq!(says("<!-- <meta charset=big5> --><meta charset = 'Shift_JIS'>"), Some("Shift_JIS"));
        assert_eq!(says("<meta content='text/html; charset=gb2312' http-equiv=Content-Type>"), Some("GBK"));
        assert_eq!(says("<meta content='text/html; charset=gb2312'><p title='<meta charset=big5>'>"), None);
        assert_eq!(says("<meta charset=utf-16>"), Some("UTF-8"));
        assert_eq!(says("<meta charset"), None);
    }
}
