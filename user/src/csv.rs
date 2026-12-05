//! P6-TUF-52 (coada #50): reading and writing CSV tables, written for Cyber Universe from RFC 4180 (fields separated
//! by a character, fields in double quotes may hold the separator, line breaks and "" for a quote). Also what
//! Romanian spreadsheets write: `;` as separator (the comma is the decimal mark), text in Windows-1250 instead of
//! UTF-8, a UTF-8 BOM at the start. Included with `#[path]`; it only needs `alloc`.

use alloc::string::String;
use alloc::vec::Vec;

/// A table: the first line as the header, then the rows (every row has as many cells as the widest line).
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub separator: char,
    /// The bytes were not UTF-8 and were read as Windows-1250.
    pub cp1250: bool,
}

/// The text of `bytes`: UTF-8 (without a BOM), else Windows-1250 (true).
pub fn decode(bytes: &[u8]) -> (String, bool) {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    if let Ok(s) = core::str::from_utf8(bytes) {
        return (String::from(s), false);
    }
    (bytes.iter().map(|&b| cp1250(b)).collect(), true)
}

/// One Windows-1250 byte: ASCII as is, the Romanian letters (and the common Central European ones) by the code page
/// Microsoft publishes, the rest as '?'.
fn cp1250(b: u8) -> char {
    match b {
        0x00..=0x7F => b as char,
        0x80 => '€',
        0x84 => '„',
        0x94 => '”',
        0x93 => '“',
        0x96 => '–',
        0x97 => '—',
        0xA0 => ' ',
        0xAA => 'Ş',
        0xBA => 'ş',
        0xDE => 'Ţ',
        0xFE => 'ţ',
        0xC3 => 'Ă',
        0xE3 => 'ă',
        0xC2 => 'Â',
        0xE2 => 'â',
        0xCE => 'Î',
        0xEE => 'î',
        0xC1 => 'Á',
        0xE1 => 'á',
        0xC9 => 'É',
        0xE9 => 'é',
        0xCD => 'Í',
        0xED => 'í',
        0xD3 => 'Ó',
        0xF3 => 'ó',
        0xD6 => 'Ö',
        0xF6 => 'ö',
        0xDA => 'Ú',
        0xFA => 'ú',
        0xDC => 'Ü',
        0xFC => 'ü',
        0xC4 => 'Ä',
        0xE4 => 'ä',
        0xDF => 'ß',
        _ => '?',
    }
}

/// The separator of `text`: the one of `;`, `,`, tab that appears most often outside quotes in the first line.
pub fn guess_separator(text: &str) -> char {
    let mut counts = [0usize; 3];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' if !quoted => break,
            ';' if !quoted => counts[0] += 1,
            ',' if !quoted => counts[1] += 1,
            '\t' if !quoted => counts[2] += 1,
            _ => {}
        }
    }
    let best = (0..3).max_by_key(|&i| (counts[i], 3 - i)).unwrap_or(0);
    if counts[best] == 0 { ',' } else { [';', ',', '\t'][best] }
}

/// The lines of `text` cut into fields; at most `max_rows` lines.
pub fn parse_records(text: &str, sep: char, max_rows: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => {
                quoted = true;
                any = true;
            }
            c if c == sep => {
                row.push(core::mem::take(&mut field));
                any = true;
            }
            '\r' => {}
            '\n' => {
                if any || !field.is_empty() {
                    row.push(core::mem::take(&mut field));
                    out.push(core::mem::take(&mut row));
                    if out.len() >= max_rows {
                        return out;
                    }
                }
                any = false;
            }
            c => {
                field.push(c);
                any = true;
            }
        }
    }
    if any || !field.is_empty() {
        row.push(field);
        out.push(row);
    }
    out
}

/// The table in `bytes`; the first line is the header (empty names become "Coloana N").
pub fn read(bytes: &[u8], max_rows: usize) -> Table {
    let (text, cp1250) = decode(bytes);
    let separator = guess_separator(&text);
    let mut records = parse_records(&text, separator, max_rows.saturating_add(1));
    let width = records.iter().map(|r| r.len()).max().unwrap_or(0);
    for r in records.iter_mut() {
        r.resize(width, String::new());
    }
    let mut header = if records.is_empty() { Vec::new() } else { records.remove(0) };
    for (i, h) in header.iter_mut().enumerate() {
        if h.trim().is_empty() {
            *h = alloc::format!("Coloana {}", i + 1);
        }
    }
    Table { header, rows: records, separator, cp1250 }
}

/// One field written for CSV: in quotes when it holds the separator, a quote or a line break.
pub fn field(s: &str, sep: char, out: &mut String) {
    if s.contains(sep) || s.contains('"') || s.contains('\n') || s.contains('\r') {
        out.push('"');
        for c in s.chars() {
            if c == '"' {
                out.push('"');
            }
            out.push(c);
        }
        out.push('"');
    } else {
        out.push_str(s);
    }
}

/// A line of fields, ending with CRLF (RFC 4180).
pub fn line(cells: &[String], sep: char, out: &mut String) {
    for (i, c) in cells.iter().enumerate() {
        if i > 0 {
            out.push(sep);
        }
        field(c, sep, out);
    }
    out.push_str("\r\n");
}

/// The value of a cell as a number, if it is one: digits with `.` or `,` as the decimal mark, spaces or dots between
/// thousands ("1 234,5", "1.234,5", "1234.5"), a sign, a `%` or a currency word after it are allowed.
pub fn number(s: &str) -> Option<f64> {
    let t = s.trim().trim_end_matches(|c: char| c == '%' || c.is_alphabetic() || c == ' ' || c == '€' || c == '$');
    if t.is_empty() || !t.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    if !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+' | ' ')) {
        return None;
    }
    let t: String = t.chars().filter(|&c| c != ' ').collect();
    // With both marks the last one is the decimal mark; a single dot is one unless exactly 3 digits follow it
    // ("1.234" = one thousand two hundred thirty-four, as Romanian tables write it).
    let (last_dot, last_comma) = (t.rfind('.'), t.rfind(','));
    let decimal = match (last_dot, last_comma) {
        (Some(d), Some(c)) => Some(if d > c { '.' } else { ',' }),
        (Some(d), None) => (t.matches('.').count() == 1 && t.len() - d - 1 != 3).then_some('.'),
        // A single comma is the Romanian decimal mark ("1,5", "2,500"); several separate thousands.
        (None, Some(_)) => (t.matches(',').count() == 1).then_some(','),
        (None, None) => None,
    };
    let mut clean = String::new();
    for c in t.chars() {
        match c {
            '.' | ',' if Some(c) == decimal => clean.push('.'),
            '.' | ',' => {}
            c => clean.push(c),
        }
    }
    parse_f64(&clean)
}

/// A decimal number with an optional sign and fraction (no exponent): enough for table cells.
fn parse_f64(s: &str) -> Option<f64> {
    let (neg, digits) = match s.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    if int.is_empty() && frac.is_empty() || !int.chars().chain(frac.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut v = 0f64;
    for c in int.chars() {
        v = v * 10.0 + (c as u8 - b'0') as f64;
    }
    let mut scale = 0.1;
    for c in frac.chars() {
        v += (c as u8 - b'0') as f64 * scale;
        scale /= 10.0;
    }
    Some(if neg { -v } else { v })
}
