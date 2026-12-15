//! Temporal's string grammar (ISO 8601 / RFC 9557): date-times with offsets and bracketed annotations, time
//! zone identifiers, UTC offsets, month codes and durations. Works on ASCII bytes; None = does not match.

use super::core::*;
use alloc::string::String;

/// A UTC offset as written.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Offset {
    pub ns: i128,
    /// Written with seconds (so it must match exactly).
    pub seconds: bool,
}

/// What a string spelled out.
#[derive(Clone, Debug, Default)]
pub struct Parsed {
    pub year: Option<i64>,
    pub month: i64,
    pub day: i64,
    /// None = no time in the string (start-of-day).
    pub time: Option<(i64, i64, i64, i64)>,
    pub z: bool,
    pub offset: Option<(String, Offset)>,
    /// The time zone annotation's text.
    pub tz: Option<String>,
    pub calendar: Option<String>,
}

impl Parsed {
    pub fn date(&self) -> Date {
        Date::new(self.year.unwrap_or(1972), self.month, self.day)
    }
    pub fn time_or_midnight(&self) -> Time {
        self.time.map(to_time).unwrap_or(MIDNIGHT)
    }
}

fn to_time((h, mi, s, frac): (i64, i64, i64, i64)) -> Time {
    // A leap second reads as the last normal one.
    Time { h, mi, s: s.min(59), ms: frac / 1_000_000, us: frac / 1000 % 1000, ns: frac % 1000 }
}

struct P<'a> {
    s: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn eat(&mut self, set: &[u8]) -> bool {
        let hit = self.peek().is_some_and(|c| set.contains(&c));
        self.i += hit as usize;
        hit
    }
    fn end(&self) -> bool {
        self.i >= self.s.len()
    }
    fn num(&mut self, n: usize) -> Option<i64> {
        let mut v = 0;
        for k in 0..n {
            let c = *self.s.get(self.i + k)?;
            if !c.is_ascii_digit() {
                return None;
            }
            v = v * 10 + (c - b'0') as i64;
        }
        self.i += n;
        Some(v)
    }
    fn num_in(&mut self, lo: i64, hi: i64) -> Option<i64> {
        self.num(2).filter(|v| (lo..=hi).contains(v))
    }
    /// 1-9 digits after a decimal separator, as nanoseconds.
    fn fraction(&mut self) -> Option<i64> {
        let mut v = 0;
        let mut n = 0;
        while let Some(c) = self.peek().filter(u8::is_ascii_digit) {
            if n == 9 {
                return None;
            }
            v = v * 10 + (c - b'0') as i64;
            n += 1;
            self.i += 1;
        }
        if n == 0 {
            return None;
        }
        Some(v * 10i64.pow(9 - n))
    }
    fn year(&mut self) -> Option<i64> {
        if let Some(c @ (b'+' | b'-')) = self.peek() {
            self.i += 1;
            let y = self.num(6)?;
            return if c == b'-' { (y != 0).then_some(-y) } else { Some(y) };
        }
        self.num(4)
    }
    /// Hours [minutes [seconds [fraction]]], with or without ':' throughout; seconds up to `max_s`.
    /// Returns the fields and how many of them (1-4) were written.
    fn clock(&mut self, max_s: i64) -> Option<((i64, i64, i64, i64), u8)> {
        let h = self.num_in(0, 23)?;
        let ext = self.eat(b":");
        if !ext && !self.peek().is_some_and(|c| c.is_ascii_digit()) {
            return Some(((h, 0, 0, 0), 1));
        }
        let mi = self.num_in(0, 59)?;
        let more = if ext { self.eat(b":") } else { self.peek().is_some_and(|c| c.is_ascii_digit()) };
        if !more {
            return Some(((h, mi, 0, 0), 2));
        }
        let s = self.num_in(0, max_s)?;
        if !self.eat(b".,") {
            return Some(((h, mi, s, 0), 3));
        }
        Some(((h, mi, s, self.fraction()?), 4))
    }
    fn offset(&mut self) -> Option<(String, Offset)> {
        let st = self.i;
        let neg = self.peek()? == b'-';
        if !self.eat(b"+-") {
            return None;
        }
        let ((h, mi, s, f), n) = self.clock(59)?;
        let ns = ((h * 3600 + mi * 60 + s) * 1_000_000_000 + f) as i128;
        let text = String::from_utf8_lossy(&self.s[st..self.i]).into_owned();
        Some((text, Offset { ns: if neg { -ns } else { ns }, seconds: n > 2 }))
    }
    /// The bracketed annotations: a time zone first, then key=value pairs.
    fn annotations(&mut self, out: &mut Parsed) -> Option<()> {
        let mut first = true;
        let mut calendars = 0;
        let mut critical_calendar = false;
        while self.eat(b"[") {
            let critical = self.eat(b"!");
            let st = self.i;
            while self.peek().is_some_and(|c| c != b']') {
                self.i += 1;
            }
            let body = &self.s[st..self.i];
            if !self.eat(b"]") {
                return None;
            }
            match body.iter().position(|c| *c == b'=') {
                None => {
                    if !first || !is_tz_identifier(body) {
                        return None;
                    }
                    out.tz = Some(String::from_utf8_lossy(body).into_owned());
                }
                Some(k) => {
                    let (key, value) = (&body[..k], &body[k + 1..]);
                    let lead = |c: u8| c.is_ascii_lowercase() || c == b'_';
                    if !key.first().is_some_and(|c| lead(*c)) || !key.iter().all(|c| lead(*c) || c.is_ascii_digit() || *c == b'-') || !is_annotation_value(value) {
                        return None;
                    }
                    if key == b"u-ca" {
                        calendars += 1;
                        critical_calendar |= critical;
                        if out.calendar.is_none() {
                            out.calendar = Some(String::from_utf8_lossy(value).into_owned());
                        }
                    } else if critical {
                        return None;
                    }
                }
            }
            first = false;
        }
        (calendars < 2 || !critical_calendar).then_some(())
    }
    /// Time [offset] after the 'T'.
    fn time_and_offset(&mut self, out: &mut Parsed) -> Option<()> {
        out.time = Some(self.clock(60)?.0);
        if self.eat(b"Zz") {
            out.z = true;
        } else if matches!(self.peek(), Some(b'+' | b'-')) {
            out.offset = Some(self.offset()?);
        }
        Some(())
    }
}

pub fn is_annotation_value(v: &[u8]) -> bool {
    v.split(|c| *c == b'-').all(|part| !part.is_empty() && part.iter().all(u8::is_ascii_alphanumeric))
}

/// TimeZoneIANAName or a UTC offset without seconds.
fn is_tz_identifier(v: &[u8]) -> bool {
    if matches!(v.first(), Some(b'+' | b'-')) {
        return offset_minutes(v).is_some();
    }
    let lead = |c: u8| c.is_ascii_alphabetic() || c == b'.' || c == b'_';
    v.split(|c| *c == b'/').all(|part| part.first().is_some_and(|c| lead(*c)) && part.iter().all(|c| lead(*c) || c.is_ascii_digit() || *c == b'+' || *c == b'-'))
}

fn offset_minutes(v: &[u8]) -> Option<i32> {
    let mut p = P { s: v, i: 0 };
    let (_, o) = p.offset()?;
    (p.end() && !o.seconds).then_some((o.ns / NS_MINUTE) as i32)
}

/// ParseTimeZoneIdentifier + the lookup of available names (only "UTC"); Err = well-formed but unknown.
pub fn time_zone(s: &str) -> Option<Result<Tz, ()>> {
    let b = s.as_bytes();
    if !is_tz_identifier(b) {
        return None;
    }
    Some(match offset_minutes(b) {
        Some(m) => Ok(Tz::Offset(m)),
        None if s.eq_ignore_ascii_case("UTC") => Ok(Tz::Utc),
        None => Err(()),
    })
}

/// ParseDateTimeUTCOffset.
pub fn utc_offset(s: &str) -> Option<Offset> {
    let mut p = P { s: s.as_bytes(), i: 0 };
    let (_, o) = p.offset()?;
    p.end().then_some(o)
}

/// The grammar's goals for ParseISODateTime.
#[derive(Clone, Copy, PartialEq)]
pub enum Goal {
    /// TemporalDateTimeString[~Zoned].
    DateTime,
    /// TemporalDateTimeString[+Zoned]: the annotation is required, "Z" allowed.
    Zoned,
    Instant,
    Time,
    YearMonth,
    MonthDay,
}

/// ParseISODateTime for one goal.
pub fn iso(s: &str, goal: Goal) -> Option<Parsed> {
    let b = s.as_bytes();
    let full = || {
        date_time(b).filter(|p| match goal {
            Goal::Zoned => p.tz.is_some(),
            Goal::Instant => p.time.is_some() && (p.z || p.offset.is_some()),
            Goal::Time => p.time.is_some() && !p.z,
            _ => !p.z,
        })
    };
    let iso_calendar = |p: &Parsed| p.calendar.as_ref().is_none_or(|c| c.eq_ignore_ascii_case("iso8601"));
    match goal {
        Goal::DateTime | Goal::Zoned | Goal::Instant => full(),
        Goal::Time => full().or_else(|| time_only(b)),
        Goal::YearMonth => full().or_else(|| year_month(b).filter(iso_calendar)),
        Goal::MonthDay => full().or_else(|| month_day(b).filter(iso_calendar)),
    }
}

fn finish(mut p: P, mut out: Parsed) -> Option<Parsed> {
    p.annotations(&mut out)?;
    (p.end() && out.date().valid()).then_some(out)
}

fn date_time(b: &[u8]) -> Option<Parsed> {
    let mut p = P { s: b, i: 0 };
    let mut out = Parsed { year: Some(p.year()?), ..Parsed::default() };
    let ext = p.eat(b"-");
    out.month = p.num_in(1, 12)?;
    if p.eat(b"-") != ext {
        return None;
    }
    out.day = p.num_in(1, 31)?;
    if p.eat(b"Tt ") {
        p.time_and_offset(&mut out)?;
    }
    finish(p, out)
}

fn time_only(b: &[u8]) -> Option<Parsed> {
    let mut p = P { s: b, i: 0 };
    let mut out = Parsed { month: 1, day: 1, ..Parsed::default() };
    let designator = p.eat(b"Tt");
    p.time_and_offset(&mut out)?;
    if out.z {
        return None;
    }
    if !designator {
        // "1214", "12-14", "202112", "2021-12": could be a month-day or a year-month.
        let text = &b[..p.i];
        let whole = |r: Option<(Parsed, usize)>| r.is_some_and(|(d, n)| n == text.len() && d.date().valid());
        if whole(month_day_spec(text)) || whole(year_month_spec(text)) {
            return None;
        }
    }
    finish(p, out)
}

fn year_month_spec(b: &[u8]) -> Option<(Parsed, usize)> {
    let mut p = P { s: b, i: 0 };
    let year = p.year()?;
    p.eat(b"-");
    let month = p.num_in(1, 12)?;
    Some((Parsed { year: Some(year), month, day: 1, ..Parsed::default() }, p.i))
}

fn month_day_spec(b: &[u8]) -> Option<(Parsed, usize)> {
    let mut p = P { s: b, i: 0 };
    if p.eat(b"-") && !p.eat(b"-") {
        return None;
    }
    let month = p.num_in(1, 12)?;
    p.eat(b"-");
    let day = p.num_in(1, 31)?;
    Some((Parsed { year: None, month, day, ..Parsed::default() }, p.i))
}

fn year_month(b: &[u8]) -> Option<Parsed> {
    let (out, i) = year_month_spec(b)?;
    finish(P { s: b, i }, out)
}

fn month_day(b: &[u8]) -> Option<Parsed> {
    let (out, i) = month_day_spec(b)?;
    finish(P { s: b, i }, out)
}

/// ParseMonthCode: (number, leap).
pub fn month_code(s: &str) -> Option<(i64, bool)> {
    let b = s.as_bytes();
    if !(b.len() == 3 || (b.len() == 4 && b[3] == b'L')) || b[0] != b'M' || !b[1].is_ascii_digit() || !b[2].is_ascii_digit() {
        return None;
    }
    let n = ((b[1] - b'0') * 10 + b[2] - b'0') as i64;
    let leap = b.len() == 4;
    (n != 0 || leap).then_some((n, leap))
}

/// ParseTemporalDurationString; the fields may still be out of range.
pub fn duration(s: &str) -> Option<Fields> {
    let mut p = P { s: s.as_bytes(), i: 0 };
    let sign = if p.peek() == Some(b'-') { -1.0 } else { 1.0 };
    p.eat(b"+-");
    if !p.eat(b"Pp") {
        return None;
    }
    let mut f = [0.0f64; 10];
    let mut any = false;
    let mut next = 0;
    let mut limit = 4;
    let designators: [&[u8]; 7] = [b"Yy", b"Mm", b"Ww", b"Dd", b"Hh", b"Mm", b"Ss"];
    let mut frac: Option<(usize, i64)> = None;
    loop {
        if limit == 4 && p.eat(b"Tt") {
            (next, limit, any) = (4, 7, false);
        }
        if p.end() {
            break;
        }
        // Nothing may follow a fraction.
        if frac.is_some() {
            return None;
        }
        let st = p.i;
        while p.peek().is_some_and(|c| c.is_ascii_digit()) {
            p.i += 1;
        }
        let value = core::str::from_utf8(&p.s[st..p.i]).ok()?.parse::<f64>().ok()?;
        let fraction = if p.eat(b".,") { Some(p.fraction()?) } else { None };
        let k = (next..limit).find(|k| p.peek().is_some_and(|c| designators[*k].contains(&c)))?;
        p.i += 1;
        f[k] = value;
        if let Some(x) = fraction {
            if k < 4 {
                return None;
            }
            frac = Some((k, x));
        }
        next = k + 1;
        any = true;
    }
    if !any {
        return None;
    }
    if let Some((k, x)) = frac {
        // x billionths of the unit, spread over the smaller ones; exact, since each unit is whole seconds.
        let mut ns = x * (UNITS[k].ns() / NS_SECOND) as i64;
        for i in k + 1..10 {
            let u = UNITS[i].ns() as i64;
            f[i] = (ns / u) as f64;
            ns %= u;
        }
    }
    for v in &mut f {
        *v = *v * sign + 0.0;
    }
    Some(f)
}
