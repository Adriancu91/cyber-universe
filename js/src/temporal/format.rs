//! The strings Temporal objects print.

use super::core::*;
use super::Precision;
use alloc::format;
use alloc::string::String;

pub fn year(y: i64) -> String {
    match y {
        0..=9999 => format!("{y:04}"),
        _ => format!("{}{:06}", if y < 0 { '-' } else { '+' }, y.abs()),
    }
}

pub fn date(d: Date) -> String {
    format!("{}-{:02}-{:02}", year(d.y), d.m, d.d)
}

/// FormatFractionalSeconds.
fn fraction(ns: i64, p: Precision) -> String {
    let all = format!("{ns:09}");
    let s = match p {
        Precision::Digits(n) => &all[..n.min(9)],
        _ => all.trim_end_matches('0'),
    };
    if s.is_empty() { String::new() } else { format!(".{s}") }
}

pub fn time(t: Time, p: Precision) -> String {
    let hm = format!("{:02}:{:02}", t.h, t.mi);
    if p == Precision::Minute {
        return hm;
    }
    format!("{hm}:{:02}{}", t.s, fraction(t.ms * 1_000_000 + t.us * 1000 + t.ns, p))
}

pub fn datetime(d: DateTime, p: Precision) -> String {
    format!("{}T{}", date(d.date), time(d.time, p))
}

/// FormatDateTimeUTCOffsetRounded: to the minute.
pub fn offset(ns: i128) -> String {
    let m = round_to(ns, NS_MINUTE, Mode::HalfExpand) / NS_MINUTE;
    format!("{}{:02}:{:02}", if m < 0 { '-' } else { '+' }, m.abs() / 60, m.abs() % 60)
}

/// FormatUTCOffsetNanoseconds: with seconds when there are any (old local mean times).
pub fn exact_offset(ns: i128) -> String {
    let s = ns / NS_SECOND;
    if s % 60 == 0 {
        return offset(ns);
    }
    let a = s.abs();
    format!("{}{:02}:{:02}:{:02}", if s < 0 { '-' } else { '+' }, a / 3600, a / 60 % 60, a % 60)
}

pub fn zone(tz: Tz) -> String {
    match tz {
        Tz::Utc => "UTC".into(),
        Tz::Offset(_) => offset(tz.offset(0)),
        Tz::Named(z) => super::zones::name(z).into(),
    }
}

/// TemporalDurationToString.
pub fn duration(f: &Fields, p: Precision) -> String {
    let mut s = String::new();
    if fields_sign(f) < 0 {
        s.push('-');
    }
    s.push('P');
    let int = |v: f64| v.abs() as u128;
    for (i, c) in ['Y', 'M', 'W', 'D'].into_iter().enumerate() {
        if f[i] != 0.0 {
            s.push_str(&format!("{}{c}", int(f[i])));
        }
    }
    let mut t = String::new();
    for (i, c) in [(4, 'H'), (5, 'M')] {
        if f[i] != 0.0 {
            t.push_str(&format!("{}{c}", int(f[i])));
        }
    }
    let mut secs = [0.0; 10];
    secs[6..].copy_from_slice(&f[6..]);
    let ns = internal(&secs).time.abs();
    if ns != 0 || largest_unit(f) >= Unit::Second || p != Precision::Auto {
        t.push_str(&format!("{}{}S", ns / NS_SECOND, fraction((ns % NS_SECOND) as i64, p)));
    }
    if !t.is_empty() {
        s.push('T');
        s.push_str(&t);
    }
    s
}
