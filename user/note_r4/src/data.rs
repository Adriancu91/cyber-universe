//! Datele calendaristice de care are nevoie `scurgeri.py`: `date(an, luna, zi)` (anii 1–9999), `date.fromisoformat`
//! (formele lui Python 3.12: AAAA-LL-ZZ, AAAALLZZ, AAAA-Www[-Z], AAAAWww[Z]) și `isoformat()`. Calendarul gregorian
//! proleptic, ca modulul `datetime`.

use alloc::format;
use alloc::string::String;

use crate::Eroare;

const VAL: Eroare = Eroare::Python("ValueError");

/// O dată (an, lună, zi); ordinea câmpurilor e ordinea calendarului.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Data {
    pub an: i32,
    pub luna: u32,
    pub zi: u32,
}

fn bisect(an: i32) -> bool {
    an % 4 == 0 && (an % 100 != 0 || an % 400 == 0)
}

fn zile_luna(an: i32, luna: u32) -> u32 {
    match luna {
        2 if bisect(an) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Numărul zilei de la 1 ianuarie anul 1 (= 1), ca `date.toordinal()`.
pub fn ordinal(d: Data) -> i64 {
    let y = (d.an - 1) as i64;
    let mut n = y * 365 + y / 4 - y / 100 + y / 400;
    for l in 1..d.luna {
        n += zile_luna(d.an, l) as i64;
    }
    n + d.zi as i64
}

fn din_ordinal(mut n: i64) -> Data {
    // Căutare simplă pe ani (anii ajung până la 9999).
    let mut an = ((n - 1) / 366 + 1) as i32;
    while ordinal(Data { an: an + 1, luna: 1, zi: 1 }) <= n {
        an += 1;
    }
    n -= ordinal(Data { an, luna: 1, zi: 1 }) - 1;
    let mut luna = 1;
    while n > zile_luna(an, luna) as i64 {
        n -= zile_luna(an, luna) as i64;
        luna += 1;
    }
    Data { an, luna, zi: n as u32 }
}

/// `date(an, luna, zi)`: `ValueError` în afara calendarului.
pub fn data(an: i128, luna: u32, zi: u32) -> Result<Data, Eroare> {
    if !(1..=9999).contains(&an) || !(1..=12).contains(&luna) {
        return Err(VAL);
    }
    let an = an as i32;
    if zi < 1 || zi > zile_luna(an, luna) {
        return Err(VAL);
    }
    Ok(Data { an, luna, zi })
}

fn cifre(b: &[u8]) -> Option<u32> {
    if b.is_empty() || !b.iter().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(b.iter().fold(0, |n, &c| n * 10 + (c - b'0') as u32))
}

/// `date.fromisoformat(s)`.
pub fn din_iso(s: &str) -> Result<Data, Eroare> {
    let b = s.as_bytes();
    if !matches!(b.len(), 7 | 8 | 10) {
        return Err(VAL);
    }
    let an = cifre(&b[..4]).ok_or(VAL)?;
    let sep = b[4] == b'-';
    let mut p = 4 + sep as usize;
    if b.get(p) == Some(&b'W') {
        p += 1;
        let sapt = cifre(b.get(p..p + 2).ok_or(VAL)?).ok_or(VAL)?;
        p += 2;
        let mut zi = 1;
        if p < b.len() {
            if sep {
                if b[p] != b'-' {
                    return Err(VAL);
                }
                p += 1;
            }
            zi = cifre(b.get(p..p + 1).ok_or(VAL)?).ok_or(VAL)?;
            p += 1;
        }
        if p != b.len() || !(1..=7).contains(&zi) || an == 0 {
            return Err(VAL);
        }
        let ian1 = ordinal(Data { an: an as i32, luna: 1, zi: 1 });
        let zi_sapt1 = ian1 % 7; // 1 = luni … 0 = duminică (ordinalul 1 e o luni)
        if sapt == 0 || sapt > 53 {
            return Err(VAL);
        }
        if sapt == 53 && !(zi_sapt1 == 4 || (zi_sapt1 == 3 && bisect(an as i32))) {
            return Err(VAL);
        }
        // Luni din prima săptămână: săptămâna care are joia (4 ianuarie e mereu în ea).
        let ian4 = ian1 + 3;
        let luni1 = ian4 - ((ian4 + 6) % 7);
        let o = luni1 + (sapt as i64 - 1) * 7 + (zi as i64 - 1);
        if o < 1 || o > ordinal(Data { an: 9999, luna: 12, zi: 31 }) {
            return Err(VAL);
        }
        return Ok(din_ordinal(o));
    }
    let luna = cifre(b.get(p..p + 2).ok_or(VAL)?).ok_or(VAL)?;
    p += 2;
    if sep {
        if b.get(p) != Some(&b'-') {
            return Err(VAL);
        }
        p += 1;
    }
    let zi = cifre(b.get(p..p + 2).ok_or(VAL)?).ok_or(VAL)?;
    p += 2;
    if p != b.len() {
        return Err(VAL);
    }
    data(an as i128, luna, zi)
}

/// `d.isoformat()`.
pub fn iso(d: Data) -> String {
    format!("{:04}-{:02}-{:02}", d.an, d.luna, d.zi)
}

#[cfg(test)]
mod teste {
    use super::*;

    #[test]
    fn saptamanile_iso() {
        assert_eq!(iso(din_iso("2024-W18-2").unwrap()), "2024-04-30");
        assert_eq!(iso(din_iso("2024W18").unwrap()), "2024-04-29");
        assert_eq!(iso(din_iso("2020-W53-7").unwrap()), "2021-01-03");
        assert_eq!(iso(din_iso("0001-W01-1").unwrap()), "0001-01-01");
        assert!(din_iso("2024-W53").is_err());
        assert!(din_iso("2024-0430").is_err());
        assert!(din_iso("2023-02-29").is_err());
        assert_eq!(ordinal(Data { an: 1, luna: 1, zi: 1 }), 1);
    }
}
