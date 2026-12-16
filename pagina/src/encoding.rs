//! Text encodings, after the WHATWG "Encoding" standard: UTF-8, UTF-16 and the single-byte ones. The East Asian
//! multi-byte encodings are not here yet.

use crate::encoding_tables::TABLES;
use alloc::string::String;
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
    ("ISO-8859-10", "csisolatin6 iso-8859-10 iso-ir-157 iso8859-10 iso885910 l6 latin6"),
    ("ISO-8859-13", "iso-8859-13 iso8859-13 iso885913"),
    ("ISO-8859-14", "iso-8859-14 iso8859-14 iso885914"),
    ("ISO-8859-15", "csisolatin9 iso-8859-15 iso8859-15 iso885915 iso_8859-15 l9"),
    ("ISO-8859-16", "iso-8859-16"),
    ("KOI8-R", "cskoi8r koi koi8 koi8-r koi8_r"),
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
    ("replacement", "csiso2022kr hz-gb-2312 iso-2022-cn iso-2022-cn-ext iso-2022-kr replacement"),
    ("UTF-16BE", "unicodefffe utf-16be"),
    ("UTF-16LE", "csunicode iso-10646-ucs-2 ucs-2 unicode unicodefeff utf-16 utf-16le"),
];

/// The encoding's name for a label already in lower case and trimmed.
pub fn name(label: &str) -> Option<&'static str> {
    LABELS.iter().find(|(_, l)| l.split(' ').any(|x| x == label)).map(|x| x.0)
}

/// Text of `bytes` in the encoding `name`; `fatal`: `None` at the first wrong byte (else U+FFFD).
pub fn decode(name: &str, bytes: &[u8], fatal: bool) -> Option<String> {
    if name.eq_ignore_ascii_case("utf-8") {
        return if fatal { core::str::from_utf8(bytes).ok().map(String::from) } else { Some(String::from_utf8_lossy(bytes).into_owned()) };
    }
    if let Some(end) = name.strip_prefix("UTF-16") {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|p| if end == "BE" { u16::from_be_bytes(*p) } else { u16::from_le_bytes(*p) }).collect();
        if bytes.len() % 2 == 1 {
            if fatal {
                return None;
            }
            return Some(String::from_utf16_lossy(&units) + "\u{fffd}");
        }
        return if fatal { String::from_utf16(&units).ok() } else { Some(String::from_utf16_lossy(&units)) };
    }
    let (_, table) = TABLES.iter().find(|t| t.0 == name)?;
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
            continue;
        }
        match table[(b - 0x80) as usize] {
            0 if fatal => return None,
            0 => out.push('\u{fffd}'),
            c => out.push(char::from_u32(c as u32).unwrap_or('\u{fffd}')),
        }
    }
    Some(out)
}

/// The text of a file: a byte order mark wins, then the `charset` of its type, then (in HTML) what its first lines say.
/// Without any of them: UTF-8 when it is that, else windows-1252, like the old pages.
pub fn file_text(b: &[u8], charset: &str, html: bool) -> String {
    // Modules and JSON are always UTF-8 (RFC 8259, 8.1).
    if charset == "only utf-8" {
        return String::from_utf8_lossy(b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b)).into_owned();
    }
    let (mark, rest) = match b {
        [0xef, 0xbb, 0xbf, rest @ ..] => (Some("UTF-8"), rest),
        [0xfe, 0xff, rest @ ..] => (Some("UTF-16BE"), rest),
        [0xff, 0xfe, rest @ ..] => (Some("UTF-16LE"), rest),
        _ => (None, b),
    };
    let said = |b: &[u8]| {
        let head: String = b.iter().take(1024).map(|c| c.to_ascii_lowercase() as char).collect();
        let at = head.find("<meta").and_then(|m| head[m..].find("charset").map(|i| m + i + 7))?;
        let rest = head[at..].trim_start().strip_prefix('=')?.trim_start().trim_start_matches(['"', '\'']);
        let label = &rest[..rest.find(|c: char| matches!(c, '"' | '\'' | ';' | '>' | ' ' | '/')).unwrap_or(rest.len())];
        name(label).map(|n| if n.starts_with("UTF-16") { "UTF-8" } else { n })
    };
    let n = mark.or_else(|| name(charset.trim().to_ascii_lowercase().as_str())).or_else(|| html.then(|| said(b)).flatten());
    let n = n.unwrap_or(if html && core::str::from_utf8(rest).is_err() { "windows-1252" } else { "UTF-8" });
    decode(n, rest, false).unwrap_or_else(|| String::from_utf8_lossy(rest).into_owned())
}
