//! Date objects (ECMA-262 21.4, annex B.2.3): time values, local time through the host's time zone offset,
//! the Date Time String Format, and the Date constructor and prototype.

use crate::math::FloatExt;
use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::format;
use alloc::string::String;

fn arg(args: &[Value], i: usize) -> Value {
    args.get(i).cloned().unwrap_or(Value::Undefined)
}

const MS_PER_DAY: f64 = 86_400_000.0;
const MS_PER_HOUR: f64 = 3_600_000.0;
const MS_PER_MINUTE: f64 = 60_000.0;
const MS_PER_SECOND: f64 = 1000.0;

fn floor(x: f64) -> f64 {
    FloatExt::floor(x)
}

fn modulo(a: f64, b: f64) -> f64 {
    let r = a - b * floor(a / b);
    if r == 0.0 { 0.0 } else { r }
}

fn day(t: f64) -> f64 {
    floor(t / MS_PER_DAY)
}

fn time_within_day(t: f64) -> f64 {
    modulo(t, MS_PER_DAY)
}

fn day_from_year(y: f64) -> f64 {
    365.0 * (y - 1970.0) + floor((y - 1969.0) / 4.0) - floor((y - 1901.0) / 100.0) + floor((y - 1601.0) / 400.0)
}

fn time_from_year(y: f64) -> f64 {
    MS_PER_DAY * day_from_year(y)
}

fn year_from_time(t: f64) -> f64 {
    let mut y = floor(t / (MS_PER_DAY * 365.2425)) + 1970.0;
    while time_from_year(y) > t {
        y -= 1.0;
    }
    while time_from_year(y + 1.0) <= t {
        y += 1.0;
    }
    y
}

fn is_leap(y: f64) -> bool {
    modulo(y, 400.0) == 0.0 || (modulo(y, 100.0) != 0.0 && modulo(y, 4.0) == 0.0)
}

fn day_within_year(t: f64) -> f64 {
    day(t) - day_from_year(year_from_time(t))
}

/// Cumulative days before each month (non-leap).
const CUM: [f64; 13] = [0.0, 31.0, 59.0, 90.0, 120.0, 151.0, 181.0, 212.0, 243.0, 273.0, 304.0, 334.0, 365.0];

fn month_start(m: usize, leap: bool) -> f64 {
    CUM[m] + if leap && m >= 2 { 1.0 } else { 0.0 }
}

fn month_from_time(t: f64) -> f64 {
    let leap = is_leap(year_from_time(t));
    let d = day_within_year(t);
    for m in 1..12 {
        if d < month_start(m, leap) {
            return (m - 1) as f64;
        }
    }
    11.0
}

fn date_from_time(t: f64) -> f64 {
    let leap = is_leap(year_from_time(t));
    let m = month_from_time(t) as usize;
    day_within_year(t) - month_start(m, leap) + 1.0
}

fn week_day(t: f64) -> f64 {
    modulo(day(t) + 4.0, 7.0)
}

fn hour_from_time(t: f64) -> f64 {
    modulo(floor(t / MS_PER_HOUR), 24.0)
}
fn min_from_time(t: f64) -> f64 {
    modulo(floor(t / MS_PER_MINUTE), 60.0)
}
fn sec_from_time(t: f64) -> f64 {
    modulo(floor(t / MS_PER_SECOND), 60.0)
}
fn ms_from_time(t: f64) -> f64 {
    modulo(t, MS_PER_SECOND)
}

fn to_int(x: f64) -> f64 {
    let t = FloatExt::trunc(x);
    if t == 0.0 { 0.0 } else { t }
}

pub fn make_time(h: f64, m: f64, s: f64, ms: f64) -> f64 {
    if !(h.is_finite() && m.is_finite() && s.is_finite() && ms.is_finite()) {
        return f64::NAN;
    }
    to_int(h) * MS_PER_HOUR + to_int(m) * MS_PER_MINUTE + to_int(s) * MS_PER_SECOND + to_int(ms)
}

pub fn make_day(year: f64, month: f64, date: f64) -> f64 {
    if !(year.is_finite() && month.is_finite() && date.is_finite()) {
        return f64::NAN;
    }
    let (y, m, dt) = (to_int(year), to_int(month), to_int(date));
    let ym = y + floor(m / 12.0);
    if !ym.is_finite() || ym.abs() > 400_000.0 {
        return f64::NAN;
    }
    let mn = modulo(m, 12.0) as usize;
    let days = day_from_year(ym) + month_start(mn, is_leap(ym));
    days + dt - 1.0
}

pub fn make_date(day: f64, time: f64) -> f64 {
    if !(day.is_finite() && time.is_finite()) {
        return f64::NAN;
    }
    let tv = day * MS_PER_DAY + time;
    if !tv.is_finite() {
        return f64::NAN;
    }
    tv
}

fn make_full_year(y: f64) -> f64 {
    if !y.is_finite() {
        return f64::NAN;
    }
    let t = to_int(y);
    if (0.0..=99.0).contains(&t) { 1900.0 + t } else { t }
}

pub fn time_clip(t: f64) -> f64 {
    if !t.is_finite() || t.abs() > 8.64e15 {
        return f64::NAN;
    }
    to_int(t)
}

fn offset(vm: &mut Vm, utc: f64) -> f64 {
    if let Some(o) = crate::temporal::local_offset_ms(vm, utc) {
        return o;
    }
    let o = vm.host.local_tz_offset_ms(utc);
    if o.is_finite() { FloatExt::trunc(o) } else { 0.0 }
}

fn local_time(vm: &mut Vm, t: f64) -> f64 {
    t + offset(vm, t)
}

fn utc(vm: &mut Vm, t: f64) -> f64 {
    if !t.is_finite() {
        return f64::NAN;
    }
    if let Some(u) = crate::temporal::local_to_utc_ms(vm, t) {
        return u;
    }
    let guess = offset(vm, t);
    t - offset(vm, t - guess)
}

// ---------------------------------------------------------------------- strings

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn pad(n: f64, w: usize) -> String {
    format!("{:0w$}", n as i64, w = w)
}

fn year_str(y: f64) -> String {
    if y >= 0.0 { pad(y, 4) } else { format!("-{}", pad(-y, 4)) }
}

fn date_string(t: f64) -> String {
    format!("{} {} {} {}", DAYS[week_day(t) as usize % 7], MONTHS[month_from_time(t) as usize % 12], pad(date_from_time(t), 2), year_str(year_from_time(t)))
}

fn time_string(t: f64) -> String {
    format!("{}:{}:{} GMT", pad(hour_from_time(t), 2), pad(min_from_time(t), 2), pad(sec_from_time(t), 2))
}

fn tz_string(vm: &mut Vm, tv: f64) -> String {
    let o = offset(vm, tv);
    let (sign, a) = if o >= 0.0 { ("+", o) } else { ("-", -o) };
    format!("{}{}{}", sign, pad(hour_from_time(a), 2), pad(min_from_time(a), 2))
}

fn to_date_string(vm: &mut Vm, tv: f64) -> String {
    if tv.is_nan() {
        return "Invalid Date".into();
    }
    let lt = local_time(vm, tv);
    format!("{} {}{}", date_string(lt), time_string(lt), tz_string(vm, tv))
}

fn utc_string(tv: f64) -> String {
    format!(
        "{}, {} {} {} {}",
        DAYS[week_day(tv) as usize % 7],
        pad(date_from_time(tv), 2),
        MONTHS[month_from_time(tv) as usize % 12],
        year_str(year_from_time(tv)),
        time_string(tv)
    )
}

fn iso_string(tv: f64) -> String {
    let y = year_from_time(tv);
    let ys = if (0.0..=9999.0).contains(&y) {
        pad(y, 4)
    } else if y < 0.0 {
        format!("-{}", pad(-y, 6))
    } else {
        format!("+{}", pad(y, 6))
    };
    format!(
        "{}-{}-{}T{}:{}:{}.{}Z",
        ys,
        pad(month_from_time(tv) + 1.0, 2),
        pad(date_from_time(tv), 2),
        pad(hour_from_time(tv), 2),
        pad(min_from_time(tv), 2),
        pad(sec_from_time(tv), 2),
        pad(ms_from_time(tv), 3)
    )
}

// ---------------------------------------------------------------------- parsing (21.4.3.2)

struct P<'a> {
    s: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn digits(&mut self, n: usize) -> Option<f64> {
        let mut v = 0.0;
        for _ in 0..n {
            let c = self.peek()?;
            if !c.is_ascii_digit() {
                return None;
            }
            v = v * 10.0 + (c - b'0') as f64;
            self.i += 1;
        }
        Some(v)
    }
    fn word(&mut self) -> &[u8] {
        let st = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        &self.s[st..self.i]
    }
    fn number(&mut self) -> Option<f64> {
        let st = self.i;
        let mut v = 0.0;
        while let Some(c) = self.peek() {
            if !c.is_ascii_digit() {
                break;
            }
            v = v * 10.0 + (c - b'0') as f64;
            self.i += 1;
        }
        if self.i == st { None } else { Some(v) }
    }
}

fn days_in_month(y: f64, m: usize) -> f64 {
    month_start(m + 1, is_leap(y)) - month_start(m, is_leap(y))
}

/// The Date Time String Format (21.4.1.32); None if the string does not conform.
fn parse_iso(vm: &mut Vm, s: &str) -> Option<f64> {
    let mut p = P { s: s.as_bytes(), i: 0 };
    let year = match p.peek()? {
        b'+' | b'-' => {
            let neg = p.peek() == Some(b'-');
            p.i += 1;
            let y = p.digits(6)?;
            if neg && y == 0.0 {
                return None;
            }
            if neg { -y } else { y }
        }
        _ => p.digits(4)?,
    };
    let (mut month, mut dayn) = (1.0, 1.0);
    if p.eat(b'-') {
        month = p.digits(2)?;
        if p.eat(b'-') {
            dayn = p.digits(2)?;
        }
    }
    if !(1.0..=12.0).contains(&month) || dayn < 1.0 || dayn > days_in_month(year, month as usize - 1) {
        return None;
    }
    let (mut h, mut mi, mut sec, mut ms) = (0.0, 0.0, 0.0, 0.0);
    let mut has_time = false;
    let mut off: Option<f64> = None;
    if p.eat(b'T') {
        has_time = true;
        h = p.digits(2)?;
        if !p.eat(b':') {
            return None;
        }
        mi = p.digits(2)?;
        if p.eat(b':') {
            sec = p.digits(2)?;
            if p.eat(b'.') {
                let st = p.i;
                let mut frac = 0.0;
                let mut scale = 100.0;
                while let Some(c) = p.peek() {
                    if !c.is_ascii_digit() {
                        break;
                    }
                    frac += (c - b'0') as f64 * scale;
                    scale /= 10.0;
                    p.i += 1;
                }
                if p.i == st {
                    return None;
                }
                ms = floor(frac);
            }
        }
        if h > 24.0 || mi > 59.0 || sec > 59.0 || (h == 24.0 && (mi > 0.0 || sec > 0.0 || ms > 0.0)) {
            return None;
        }
        if p.eat(b'Z') {
            off = Some(0.0);
        } else if matches!(p.peek(), Some(b'+') | Some(b'-')) {
            let neg = p.peek() == Some(b'-');
            p.i += 1;
            let oh = p.digits(2)?;
            if !p.eat(b':') {
                return None;
            }
            let om = p.digits(2)?;
            if oh > 23.0 || om > 59.0 {
                return None;
            }
            let o = (oh * 60.0 + om) * MS_PER_MINUTE;
            off = Some(if neg { -o } else { o });
        }
    }
    if p.i != p.s.len() {
        return None;
    }
    let t = make_date(make_day(year, month - 1.0, dayn), make_time(h, mi, sec, ms));
    let t = match off {
        Some(o) => t - o,
        None if has_time => utc(vm, t),
        None => t,
    };
    Some(time_clip(t))
}

/// What `toString` and `toUTCString` write, exactly (21.4.3.2 asks that it is read back): `Mon Dec 14 2026 10:00:00
/// GMT+0200 (EET)`, its first half alone, or `Mon, 14 Dec 2026 10:00:00 GMT`.
fn parse_written(vm: &mut Vm, s: &str) -> Option<f64> {
    let mut p = P { s: s.as_bytes(), i: 0 };
    let named = |list: &[&str], w: &[u8]| list.iter().position(|m| m.as_bytes() == w);
    named(&DAYS, p.word())?;
    let utc_form = p.eat(b',');
    p.eat(b' ').then_some(())?;
    let mut dayn = 0.0;
    if utc_form {
        dayn = p.digits(2)?;
        p.eat(b' ').then_some(())?;
    }
    let month = named(&MONTHS, p.word())?;
    p.eat(b' ').then_some(())?;
    if !utc_form {
        dayn = p.digits(2)?;
        p.eat(b' ').then_some(())?;
    }
    let neg = p.eat(b'-');
    let st = p.i;
    let mut year = p.number()?;
    if p.i - st < 4 {
        return None;
    }
    if neg {
        year = -year;
    }
    let (mut time, mut off) = (0.0, None);
    if p.eat(b' ') {
        let h = p.digits(2)?;
        p.eat(b':').then_some(())?;
        let mi = p.digits(2)?;
        p.eat(b':').then_some(())?;
        let sec = p.digits(2)?;
        if h > 23.0 || mi > 59.0 || sec > 59.0 || !p.eat(b' ') || p.word() != b"GMT" {
            return None;
        }
        time = make_time(h, mi, sec, 0.0);
        off = Some(0.0);
        if !utc_form {
            let neg = p.peek() == Some(b'-');
            (p.eat(b'-') || p.eat(b'+')).then_some(())?;
            let o = (p.digits(2)? * 60.0 + p.digits(2)?) * MS_PER_MINUTE;
            off = Some(if neg { -o } else { o });
            if p.eat(b' ') && !(p.eat(b'(') && s.ends_with(')')) {
                return None;
            }
            p.i = if s.ends_with(')') { s.len() } else { p.i };
        }
    }
    if p.i != s.len() || !(1.0..=31.0).contains(&dayn) {
        return None;
    }
    let t = make_date(make_day(year, month as f64, dayn), time);
    Some(time_clip(match off {
        Some(o) => t - o,
        None => utc(vm, t),
    }))
}

/// Every other way of writing a date that pages count on ("Dec 14, 2026", "12/14/2026, 11:05 PM", "2026-12-14 10:00:00").
/// The standard leaves them to the engine; these are the rules that the big browsers share, found by asking one of them
/// about many dates: up to three numbers and maybe the name of a month, a time with colons, AM / PM, a zone.
fn parse_loose(vm: &mut Vm, s: &str) -> f64 {
    const ZONES: [(&str, f64); 11] = [("UT", 0.0), ("UTC", 0.0), ("GMT", 0.0), ("Z", 0.0), ("EST", -5.0), ("EDT", -4.0), ("CST", -6.0), ("CDT", -5.0), ("MST", -7.0), ("MDT", -6.0), ("PST", -8.0)];
    let c: alloc::vec::Vec<char> = s.chars().collect();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let (mut i, mut seen_number) = (0, false);
    let (mut days, mut month): (alloc::vec::Vec<f64>, Option<usize>) = (alloc::vec::Vec::new(), None);
    // (Hours, minutes, seconds; `open`: a colon or a dot has promised one more.)
    let (mut time, mut open): (alloc::vec::Vec<f64>, bool) = (alloc::vec::Vec::new(), false);
    let (mut half, mut zone, mut sign, mut away): (Option<f64>, Option<f64>, f64, Option<f64>) = (None, None, 0.0, None);
    // The day written as in the standard, and nothing else yet: only then may a `T` follow.
    let mut dash = c.len() >= 11 && c[..10].iter().enumerate().all(|(k, x)| if k == 4 || k == 7 { *x == '-' } else { x.is_ascii_digit() }) && matches!(c[10], 'T' | 't');
    // After it only what the standard has, with a zone that may lack its colon.
    let mut strict = false;
    while i < c.len() {
        let x = c[i];
        if x.is_ascii_digit() {
            let st = i;
            let mut n = 0.0_f64;
            while at(i).is_ascii_digit() {
                n = (n * 10.0 + (c[i] as u32 - 48) as f64).min(1e9);
                i += 1;
            }
            let len = i - st;
            seen_number = true;
            if sign != 0.0 && away.is_none() && (len > 4 || (strict && len < 2)) {
                return f64::NAN;
            }
            if sign != 0.0 && away.is_none() {
                // An offset: +2, +02, +0200, +02:30.
                if at(i) == ':' {
                    i += 1;
                    let st = i;
                    let mut m = 0.0_f64;
                    while at(i).is_ascii_digit() {
                        m = (m * 10.0 + (c[i] as u32 - 48) as f64).min(1e9);
                        i += 1;
                    }
                    if i == st {
                        return f64::NAN;
                    }
                    away = Some(n * 60.0 + m);
                } else {
                    away = Some(if len > 2 { floor(n / 100.0) * 60.0 + modulo(n, 100.0) } else { n * 60.0 });
                }
                continue;
            }
            if at(i) == ':' && time.len() < 3 && (time.is_empty() || open) {
                i += 1;
                time.push(n);
                open = true;
            } else if at(i) == '.' && open && time.len() == 2 {
                // Seconds, then their thousandths.
                i += 1;
                time.push(n);
                open = false;
                let (mut ms, mut scale) = (0.0, 100.0);
                if !at(i).is_ascii_digit() {
                    return f64::NAN;
                }
                while at(i).is_ascii_digit() {
                    ms += floor(scale) * (c[i] as u32 - 48) as f64;
                    scale /= 10.0;
                    i += 1;
                }
                time.push(ms);
            } else if open && n < if time.len() == 3 { 1000.0 } else { 60.0 } {
                time.push(n);
                open = false;
            } else {
                open = false;
                if days.len() == 3 {
                    return f64::NAN;
                }
                days.push(n);
                if matches!(at(i), '-' | '/' | '.') {
                    i += 1;
                }
            }
        } else if x.is_alphabetic() {
            let st = i;
            while at(i).is_alphabetic() {
                i += 1;
            }
            let w: String = c[st..i].iter().flat_map(|c| c.to_uppercase()).collect();
            if dash && w == "T" && days.len() == 3 && time.is_empty() {
                (dash, strict) = (false, true);
                if !(at(i).is_ascii_digit() && at(i + 1).is_ascii_digit() && at(i + 2) == ':') {
                    return f64::NAN;
                }
            } else if strict && w != "Z" {
                return f64::NAN;
            } else if (w == "AM" || w == "PM") && !time.is_empty() {
                half = Some(if w == "PM" { 12.0 } else { 0.0 });
            } else if let Some(m) = MONTHS.iter().position(|m| w.len() >= 3 && w.is_char_boundary(3) && m.eq_ignore_ascii_case(&w[..3])) {
                month = Some(m);
                if at(i) == '-' {
                    i += 1;
                }
            } else if let Some(z) = ZONES.iter().find(|z| z.0 == w).map(|z| z.1).or((w == "PDT").then_some(-7.0)).filter(|_| seen_number) {
                zone = Some(z * 60.0);
            } else if seen_number {
                return f64::NAN;
            }
        } else if matches!(x, '+' | '-') && (zone == Some(0.0) || !time.is_empty()) {
            i += 1;
            if !at(i).is_ascii_digit() {
                return f64::NAN;
            }
            sign = if x == '-' { -1.0 } else { 1.0 };
            away = None;
        } else if x == '(' {
            let mut deep = 0;
            while i < c.len() {
                deep += match c[i] { '(' => 1, ')' => -1, _ => 0 };
                i += 1;
                if deep == 0 {
                    break;
                }
            }
        } else if seen_number && (matches!(x, '+' | '-' | ')') || (!x.is_ascii() && !x.is_whitespace()) || (strict && x == ' ')) {
            return f64::NAN;
        } else {
            i += 1;
        }
    }
    if sign != 0.0 {
        zone = Some(zone.unwrap_or(0.0) + sign * away.unwrap_or(0.0));
    }
    // Which number is which.
    if days.is_empty() {
        return f64::NAN;
    }
    let is_day = |n: f64| (1.0..=31.0).contains(&n);
    let first = days.len();
    while days.len() < 3 {
        days.push(1.0);
    }
    let (year, m, dayn) = match month {
        Some(m) => {
            let (d, y) = (days[0], days[1]);
            if first == 1 && !is_day(d) { (d, m as f64 + 1.0, 1.0) } else if is_day(d) { (y, m as f64 + 1.0, d) } else { (d, m as f64 + 1.0, y) }
        }
        None if !is_day(days[0]) => (days[0], days[1], days[2]),
        None => (days[2], days[0], days[1]),
    };
    if !(1.0..=12.0).contains(&m) || !is_day(dayn) {
        return f64::NAN;
    }
    let year = if year < 50.0 { year + 2000.0 } else if year < 100.0 { year + 1900.0 } else { year };
    while time.len() < 4 {
        time.push(0.0);
    }
    if let Some(h) = half {
        if time[0] > 12.0 {
            return f64::NAN;
        }
        time[0] = modulo(time[0], 12.0) + h;
    }
    if time[1] > 59.0 || time[2] > 59.0 || time[0] > 24.0 || (time[0] == 24.0 && time[1] + time[2] + time[3] > 0.0) {
        return f64::NAN;
    }
    let t = make_date(make_day(year, m - 1.0, dayn), make_time(time[0], time[1], time[2], time[3]));
    time_clip(match zone {
        Some(z) => t - z * MS_PER_MINUTE,
        None => utc(vm, t),
    })
}

pub fn parse_date(vm: &mut Vm, s: &str) -> f64 {
    let s = s.trim();
    match parse_iso(vm, s).or_else(|| parse_written(vm, s)) {
        Some(t) => t,
        None => parse_loose(vm, s),
    }
}

// ---------------------------------------------------------------------- the constructor and prototype

fn this_time(vm: &mut Vm, t: &Value) -> Res<f64> {
    if let Value::Obj(o) = t {
        if let Kind::Date(v) = vm.obj(*o).kind {
            return Ok(v);
        }
    }
    vm.type_error("this is not a Date object.")
}

fn set_time(vm: &mut Vm, t: &Value, v: f64) -> Value {
    if let Value::Obj(o) = t {
        if let Some(obj) = vm.obj_mut(*o) {
            obj.kind = Kind::Date(v);
        }
    }
    Value::Num(v)
}

pub fn date_construct(vm: &mut Vm, _t: Value, args: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let Some(nt) = nt else {
        let now = vm.host.now_ms();
        let s = to_date_string(vm, time_clip(now));
        return Ok(Value::str(&s));
    };
    let dv = match args.len() {
        0 => time_clip(vm.host.now_ms()),
        1 => {
            let v = &args[0];
            let date_val = match v {
                Value::Obj(o) => match vm.obj(*o).kind {
                    Kind::Date(d) => Some(d),
                    _ => None,
                },
                _ => None,
            };
            match date_val {
                Some(d) => time_clip(d),
                None => {
                    let p = vm.to_primitive(v, "default")?;
                    if let Value::Str(s) = &p {
                        parse_date(vm, &s.to_rust())
                    } else {
                        let n = vm.to_number(&p)?;
                        time_clip(n)
                    }
                }
            }
        }
        _ => {
            let mut n = [f64::NAN, f64::NAN, 1.0, 0.0, 0.0, 0.0, 0.0];
            for (i, slot) in n.iter_mut().enumerate().take(args.len().min(7)) {
                *slot = vm.to_number(&args[i])?;
            }
            let y = make_full_year(n[0]);
            let fd = make_date(make_day(y, n[1], n[2]), make_time(n[3], n[4], n[5], n[6]));
            time_clip(utc(vm, fd))
        }
    };
    let default = vm.intr.date_proto;
    let proto = vm.proto_from_ctor(nt, default)?;
    Ok(Value::Obj(vm.alloc(Object::new(proto, Kind::Date(dv)))))
}

pub fn date_now(vm: &mut Vm, _t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Num(time_clip(vm.host.now_ms())))
}

pub fn date_parse(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let s = vm.to_string(&arg(args, 0))?.to_rust();
    Ok(Value::Num(parse_date(vm, &s)))
}

pub fn date_utc(vm: &mut Vm, _t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let mut n = [f64::NAN, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    for (i, slot) in n.iter_mut().enumerate() {
        if i < args.len() {
            *slot = vm.to_number(&args[i])?;
        }
    }
    let y = make_full_year(n[0]);
    Ok(Value::Num(time_clip(make_date(make_day(y, n[1], n[2]), make_time(n[3], n[4], n[5], n[6])))))
}

/// The getters: which field, local (true) or UTC.
fn get_field(vm: &mut Vm, t: Value, field: u8, local: bool) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    if tv.is_nan() {
        return Ok(Value::Num(f64::NAN));
    }
    let x = if local { local_time(vm, tv) } else { tv };
    Ok(Value::Num(match field {
        0 => date_from_time(x),
        1 => week_day(x),
        2 => year_from_time(x),
        3 => hour_from_time(x),
        4 => ms_from_time(x),
        5 => min_from_time(x),
        6 => month_from_time(x),
        7 => sec_from_time(x),
        _ => f64::NAN,
    }))
}

macro_rules! getter {
    ($name:ident, $field:expr, $local:expr) => {
        pub fn $name(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
            get_field(vm, t, $field, $local)
        }
    };
}

getter!(get_date, 0, true);
getter!(get_day, 1, true);
getter!(get_full_year, 2, true);
getter!(get_hours, 3, true);
getter!(get_milliseconds, 4, true);
getter!(get_minutes, 5, true);
getter!(get_month, 6, true);
getter!(get_seconds, 7, true);
getter!(get_utc_date, 0, false);
getter!(get_utc_day, 1, false);
getter!(get_utc_full_year, 2, false);
getter!(get_utc_hours, 3, false);
getter!(get_utc_milliseconds, 4, false);
getter!(get_utc_minutes, 5, false);
getter!(get_utc_month, 6, false);
getter!(get_utc_seconds, 7, false);

pub fn get_time(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Num(this_time(vm, &t)?))
}

pub fn get_timezone_offset(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    if tv.is_nan() {
        return Ok(Value::Num(f64::NAN));
    }
    Ok(Value::Num((tv - local_time(vm, tv)) / MS_PER_MINUTE))
}

/// Reads up to `n` numeric arguments; missing ones are None.
fn nums(vm: &mut Vm, args: &[Value], n: usize) -> Res<[Option<f64>; 4]> {
    let mut out = [None; 4];
    for (i, slot) in out.iter_mut().enumerate().take(n) {
        if i == 0 || i < args.len() {
            *slot = Some(vm.to_number(&arg(args, i))?);
        }
    }
    Ok(out)
}

/// setHours / setMinutes / setSeconds / setMilliseconds (local or UTC): `first` = index of the first field
/// set (0 hours, 1 minutes, 2 seconds, 3 ms).
fn set_time_fields(vm: &mut Vm, t: Value, args: &[Value], first: usize, local: bool) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    let a = nums(vm, args, 4 - first)?;
    if tv.is_nan() {
        return Ok(Value::Num(f64::NAN));
    }
    let x = if local { local_time(vm, tv) } else { tv };
    let mut f = [hour_from_time(x), min_from_time(x), sec_from_time(x), ms_from_time(x)];
    for (i, v) in a.iter().enumerate() {
        if let Some(v) = v {
            if first + i < 4 {
                f[first + i] = *v;
            }
        }
    }
    let d = make_date(day(x), make_time(f[0], f[1], f[2], f[3]));
    let u = if local { time_clip(utc(vm, d)) } else { time_clip(d) };
    Ok(set_time(vm, &t, u))
}

macro_rules! time_setter {
    ($name:ident, $first:expr, $local:expr) => {
        pub fn $name(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
            set_time_fields(vm, t, args, $first, $local)
        }
    };
}

time_setter!(set_hours, 0, true);
time_setter!(set_minutes, 1, true);
time_setter!(set_seconds, 2, true);
time_setter!(set_milliseconds, 3, true);
time_setter!(set_utc_hours, 0, false);
time_setter!(set_utc_minutes, 1, false);
time_setter!(set_utc_seconds, 2, false);
time_setter!(set_utc_milliseconds, 3, false);

/// setDate (first 2) / setMonth (first 1), local or UTC.
fn set_date_fields(vm: &mut Vm, t: Value, args: &[Value], first: usize, local: bool) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    let a = nums(vm, args, 3 - first)?;
    if tv.is_nan() {
        return Ok(Value::Num(f64::NAN));
    }
    let x = if local { local_time(vm, tv) } else { tv };
    let mut f = [year_from_time(x), month_from_time(x), date_from_time(x)];
    for (i, v) in a.iter().enumerate() {
        if let Some(v) = v {
            if first + i < 3 {
                f[first + i] = *v;
            }
        }
    }
    let d = make_date(make_day(f[0], f[1], f[2]), time_within_day(x));
    let u = if local { time_clip(utc(vm, d)) } else { time_clip(d) };
    Ok(set_time(vm, &t, u))
}

pub fn set_date(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    set_date_fields(vm, t, &args[..args.len().min(1)], 2, true)
}
pub fn set_month(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    set_date_fields(vm, t, args, 1, true)
}
pub fn set_utc_date(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    set_date_fields(vm, t, &args[..args.len().min(1)], 2, false)
}
pub fn set_utc_month(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    set_date_fields(vm, t, args, 1, false)
}

fn set_full_year_impl(vm: &mut Vm, t: Value, args: &[Value], local: bool) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    let y = vm.to_number(&arg(args, 0))?;
    let x = if tv.is_nan() { 0.0 } else if local { local_time(vm, tv) } else { tv };
    let m = if args.len() > 1 { vm.to_number(&args[1])? } else { month_from_time(x) };
    let dt = if args.len() > 2 { vm.to_number(&args[2])? } else { date_from_time(x) };
    let d = make_date(make_day(y, m, dt), time_within_day(x));
    let u = if local { time_clip(utc(vm, d)) } else { time_clip(d) };
    Ok(set_time(vm, &t, u))
}

pub fn set_full_year(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    set_full_year_impl(vm, t, args, true)
}
pub fn set_utc_full_year(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    set_full_year_impl(vm, t, args, false)
}

pub fn set_time_m(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    this_time(vm, &t)?;
    let n = vm.to_number(&arg(args, 0))?;
    Ok(set_time(vm, &t, time_clip(n)))
}

pub fn to_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    let s = to_date_string(vm, tv);
    Ok(Value::str(&s))
}

pub fn to_date_string_m(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    if tv.is_nan() {
        return Ok(Value::str("Invalid Date"));
    }
    let lt = local_time(vm, tv);
    Ok(Value::str(&date_string(lt)))
}

pub fn to_time_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    if tv.is_nan() {
        return Ok(Value::str("Invalid Date"));
    }
    let lt = local_time(vm, tv);
    let s = format!("{}{}", time_string(lt), tz_string(vm, tv));
    Ok(Value::str(&s))
}

pub fn to_utc_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    if tv.is_nan() {
        return Ok(Value::str("Invalid Date"));
    }
    Ok(Value::str(&utc_string(tv)))
}

pub fn to_iso_string(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    if !tv.is_finite() {
        return vm.throw("RangeError", "Invalid time value");
    }
    Ok(Value::str(&iso_string(tv)))
}

pub fn to_json(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let o = vm.to_object(&t)?;
    let tv = vm.to_primitive(&Value::Obj(o), "number")?;
    if let Value::Num(n) = tv {
        if !n.is_finite() {
            return Ok(Value::Null);
        }
    }
    let f = vm.get(o, &vm.key("toISOString"))?;
    if !vm.is_callable(&f) {
        return vm.type_error("toISOString is not a function");
    }
    vm.call(&f, Value::Obj(o), &[])
}

pub fn value_of(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    Ok(Value::Num(this_time(vm, &t)?))
}

/// Date.prototype[@@toPrimitive] (21.4.4.45).
pub fn to_primitive(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let Value::Obj(o) = t else { return vm.type_error("Date.prototype[Symbol.toPrimitive] called on non-object") };
    let number = match arg(args, 0) {
        Value::Str(s) if s.eq_str("number") => true,
        Value::Str(s) if s.eq_str("string") || s.eq_str("default") => false,
        _ => return vm.type_error("Invalid hint"),
    };
    let order = if number { ["valueOf", "toString"] } else { ["toString", "valueOf"] };
    for m in order {
        let f = vm.get(o, &PropKey::from_str(m))?;
        if vm.is_callable(&f) {
            let r = vm.call(&f, Value::Obj(o), &[])?;
            if !matches!(r, Value::Obj(_)) {
                return Ok(r);
            }
        }
    }
    vm.type_error("Cannot convert object to primitive value")
}

// Annex B.2.3

pub fn get_year(vm: &mut Vm, t: Value, _a: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    if tv.is_nan() {
        return Ok(Value::Num(f64::NAN));
    }
    let lt = local_time(vm, tv);
    Ok(Value::Num(year_from_time(lt) - 1900.0))
}

pub fn set_year(vm: &mut Vm, t: Value, args: &[Value], _n: Option<ObjId>) -> Res<Value> {
    let tv = this_time(vm, &t)?;
    let y = vm.to_number(&arg(args, 0))?;
    let x = if tv.is_nan() { 0.0 } else { local_time(vm, tv) };
    let yyyy = make_full_year(y);
    let d = make_day(yyyy, month_from_time(x), date_from_time(x));
    let date = make_date(d, time_within_day(x));
    let u = time_clip(utc(vm, date));
    Ok(set_time(vm, &t, u))
}

pub fn setup(vm: &mut Vm) {
    use crate::builtins::method;
    let object_proto = vm.intr.object_proto;
    let dp = vm.new_object(object_proto);
    vm.intr.date_proto = Some(dp);
    let dc = vm.make_native("Date", 7, date_construct, true);
    if let Some(o) = vm.obj_mut(dc) {
        o.props.insert(PropKey::from_str("prototype"), Prop::data(Value::Obj(dp), false, false, false));
    }
    if let Some(o) = vm.obj_mut(dp) {
        o.props.insert(PropKey::from_str("constructor"), Prop::data(Value::Obj(dc), true, false, true));
    }
    let g = vm.global;
    if let Some(o) = vm.obj_mut(g) {
        o.props.insert(PropKey::from_str("Date"), Prop::data(Value::Obj(dc), true, false, true));
    }
    method(vm, dc, "now", 0, date_now);
    method(vm, dc, "parse", 1, date_parse);
    method(vm, dc, "UTC", 7, date_utc);
    for (n, l, f) in [
        ("getDate", 0, get_date as NativeFn),
        ("getDay", 0, get_day),
        ("getFullYear", 0, get_full_year),
        ("getHours", 0, get_hours),
        ("getMilliseconds", 0, get_milliseconds),
        ("getMinutes", 0, get_minutes),
        ("getMonth", 0, get_month),
        ("getSeconds", 0, get_seconds),
        ("getTime", 0, get_time),
        ("getTimezoneOffset", 0, get_timezone_offset),
        ("getUTCDate", 0, get_utc_date),
        ("getUTCDay", 0, get_utc_day),
        ("getUTCFullYear", 0, get_utc_full_year),
        ("getUTCHours", 0, get_utc_hours),
        ("getUTCMilliseconds", 0, get_utc_milliseconds),
        ("getUTCMinutes", 0, get_utc_minutes),
        ("getUTCMonth", 0, get_utc_month),
        ("getUTCSeconds", 0, get_utc_seconds),
        ("setDate", 1, set_date),
        ("setFullYear", 3, set_full_year),
        ("setHours", 4, set_hours),
        ("setMilliseconds", 1, set_milliseconds),
        ("setMinutes", 3, set_minutes),
        ("setMonth", 2, set_month),
        ("setSeconds", 2, set_seconds),
        ("setTime", 1, set_time_m),
        ("setUTCDate", 1, set_utc_date),
        ("setUTCFullYear", 3, set_utc_full_year),
        ("setUTCHours", 4, set_utc_hours),
        ("setUTCMilliseconds", 1, set_utc_milliseconds),
        ("setUTCMinutes", 3, set_utc_minutes),
        ("setUTCMonth", 2, set_utc_month),
        ("setUTCSeconds", 2, set_utc_seconds),
        ("toDateString", 0, to_date_string_m),
        ("toISOString", 0, to_iso_string),
        ("toTemporalInstant", 0, crate::temporal::date_to_instant),
        ("toJSON", 1, to_json),
        ("toLocaleDateString", 0, to_date_string_m),
        ("toLocaleString", 0, to_string),
        ("toLocaleTimeString", 0, to_time_string),
        ("toString", 0, to_string),
        ("toTimeString", 0, to_time_string),
        ("valueOf", 0, value_of),
        ("getYear", 0, get_year),
        ("setYear", 1, set_year),
    ] {
        method(vm, dp, n, l, f);
    }
    let utcs = method(vm, dp, "toUTCString", 0, to_utc_string);
    if let Some(o) = vm.obj_mut(dp) {
        o.props.insert(PropKey::from_str("toGMTString"), Prop::data(Value::Obj(utcs), true, false, true));
    }
    let tp = vm.wk.to_primitive;
    let f = vm.make_native("[Symbol.toPrimitive]", 1, to_primitive, false);
    if let Some(o) = vm.obj_mut(dp) {
        o.props.insert(PropKey::Sym(tp), Prop::data(Value::Obj(f), false, false, true));
    }
}
