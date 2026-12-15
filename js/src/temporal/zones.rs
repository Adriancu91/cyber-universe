//! The named time zones (IANA database, `tzdata.rs`): offsets, transitions, names. Times are whole UTC seconds
//! since 1970.

use super::core::{Date, date_from_days, epoch_days};
use super::tzdata::{NAMES, OFFSETS, TAILS, TIMES, ZONES};
use core::cmp::Ordering;

const DAY: i64 = 86_400;

/// The place in the list of names of `name`, whatever its case.
pub fn find(name: &str) -> Option<u16> {
    let by = |other: &str| other.bytes().map(|b| b.to_ascii_lowercase()).cmp(name.bytes().map(|b| b.to_ascii_lowercase()));
    NAMES.binary_search_by(|(n, _, _)| by(n)).ok().map(|i| i as u16)
}

/// The name as the database writes it.
pub fn name(id: u16) -> &'static str {
    NAMES.get(id as usize).map_or("UTC", |n| n.0)
}

/// The place of the primary name; all the names of one zone of one country have the same.
pub fn primary(id: u16) -> u16 {
    NAMES.get(id as usize).map_or(id, |n| n.2)
}

struct Zone {
    first: i32,
    times: &'static [i64],
    offsets: &'static [i32],
    tail: Option<&'static [(u8, u8, u8, i32, i32); 2]>,
}

fn zone(id: u16) -> Zone {
    let row = NAMES.get(id as usize).and_then(|n| ZONES.get(n.1 as usize));
    let Some(&(_, first, from, to, tail)) = row else { return Zone { first: 0, times: &[], offsets: &[], tail: None } };
    let span = from as usize..to as usize;
    Zone { first, times: TIMES.get(span.clone()).unwrap_or(&[]), offsets: OFFSETS.get(span).unwrap_or(&[]), tail: TAILS.get(tail as usize) }
}

fn year_of(secs: i64) -> i64 {
    date_from_days(secs.div_euclid(DAY)).y
}

/// When a yearly rule takes effect in year `y`.
fn rule_time(rule: &(u8, u8, u8, i32, i32), y: i64) -> i64 {
    let (month, weekday, n, secs, _) = *rule;
    let at = |m: i64, d: i64| epoch_days(Date::new(y, m, d));
    let m = month as i64;
    // 1970-01-01 was a Thursday; Monday = 0.
    let weekday_of = |d: i64| (d + 3).rem_euclid(7);
    let back = |d: i64| d - (weekday_of(d) - weekday as i64).rem_euclid(7);
    let day = match (weekday, n) {
        (7, n) => at(m, n as i64),
        (_, 0) => back(at(m, 1) + super::core::days_in_month(y, m) - 1),
        (_, n) if n > 100 => back(at(m, n as i64 - 100)),
        (w, n) => {
            let d = at(m, n as i64);
            d + (w as i64 - weekday_of(d)).rem_euclid(7)
        }
    };
    day * DAY + secs as i64
}

impl Zone {
    /// The yearly transitions of the years around `secs`, in order (the listed ones end before them).
    fn yearly(&self, secs: i64) -> impl DoubleEndedIterator<Item = (i64, i32)> {
        let y = year_of(secs);
        let last = self.times.last().copied().unwrap_or(i64::MIN);
        let tail = self.tail;
        (y - 1..=y + 1).flat_map(move |y| (0..2usize).filter_map(move |i| tail.map(|t| (rule_time(&t[i], y), t[i].4)))).filter(move |(t, _)| *t > last)
    }
}

/// The offset from UTC, in seconds, at a moment.
pub fn offset_at(id: u16, secs: i64) -> i64 {
    let z = zone(id);
    let i = z.times.partition_point(|t| *t <= secs);
    let mut offset = if i == 0 { z.first } else { z.offsets.get(i - 1).copied().unwrap_or(z.first) };
    if i == z.times.len() {
        if let Some((_, o)) = z.yearly(secs).rev().find(|(t, _)| *t <= secs) {
            offset = o;
        }
    }
    offset as i64
}

/// The first change of the offset after a moment, or the last one before it.
pub fn transition(id: u16, secs: i64, after: bool) -> Option<i64> {
    let z = zone(id);
    if after {
        let i = z.times.partition_point(|t| *t <= secs);
        // From long before the first yearly rule, look where the listed transitions end.
        let from = secs.max(z.times.last().copied().unwrap_or(secs));
        return z.times.get(i).copied().or_else(|| z.yearly(from).map(|(t, _)| t).find(|t| *t > secs));
    }
    if let Some((t, _)) = z.yearly(secs).rev().find(|(t, _)| *t < secs) {
        return Some(t);
    }
    let i = z.times.partition_point(|t| *t < secs);
    i.checked_sub(1).and_then(|i| z.times.get(i).copied())
}

/// Do two names stand for the same zone?
pub fn same(a: u16, b: u16) -> bool {
    primary(a).cmp(&primary(b)) == Ordering::Equal
}
