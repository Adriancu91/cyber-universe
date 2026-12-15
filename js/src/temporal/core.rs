//! Temporal's arithmetic, without any JavaScript objects: ISO 8601 calendar days, wall-clock times, exact
//! durations in nanoseconds (i128), rounding, differences and relative rounding of durations.

use crate::math::FloatExt;
use super::zones;
use alloc::vec::Vec;
use core::cmp::Ordering;

pub const NS_DAY: i128 = 86_400_000_000_000;
pub const NS_HOUR: i128 = 3_600_000_000_000;
pub const NS_MINUTE: i128 = 60_000_000_000;
pub const NS_SECOND: i128 = 1_000_000_000;
/// The last representable instant: 10^8 days after the epoch.
pub const NS_MAX_INSTANT: i128 = 100_000_000 * NS_DAY;
/// The largest time duration: 2^53 seconds - 1 ns.
pub const MAX_TIME_DURATION: i128 = 9_007_199_254_740_992 * NS_SECOND - 1;

/// A range problem; becomes a RangeError with this message.
pub struct Range(pub &'static str);
pub type R<T> = Result<T, Range>;

pub fn range<T>(m: &'static str) -> R<T> {
    Err(Range(m))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Unit {
    Year,
    Month,
    Week,
    Day,
    Hour,
    Minute,
    Second,
    Milli,
    Micro,
    Nano,
}

pub const UNITS: [Unit; 10] = [Unit::Year, Unit::Month, Unit::Week, Unit::Day, Unit::Hour, Unit::Minute, Unit::Second, Unit::Milli, Unit::Micro, Unit::Nano];

impl Unit {
    pub fn is_calendar(self) -> bool {
        self <= Unit::Week
    }
    pub fn is_date(self) -> bool {
        self <= Unit::Day
    }
    pub fn ns(self) -> i128 {
        match self {
            Unit::Hour => NS_HOUR,
            Unit::Minute => NS_MINUTE,
            Unit::Second => NS_SECOND,
            Unit::Milli => 1_000_000,
            Unit::Micro => 1000,
            Unit::Nano => 1,
            _ => NS_DAY,
        }
    }
    /// MaximumTemporalDurationRoundingIncrement (None = unset).
    pub fn max_increment(self) -> Option<i128> {
        match self {
            Unit::Hour => Some(24),
            Unit::Minute | Unit::Second => Some(60),
            Unit::Milli | Unit::Micro | Unit::Nano => Some(1000),
            _ => None,
        }
    }
    pub fn larger(self, o: Unit) -> Unit {
        self.min(o)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Ceil,
    Floor,
    Expand,
    Trunc,
    HalfCeil,
    HalfFloor,
    HalfExpand,
    HalfTrunc,
    HalfEven,
}

impl Mode {
    /// NegateRoundingMode.
    pub fn negate(self) -> Mode {
        match self {
            Mode::Ceil => Mode::Floor,
            Mode::Floor => Mode::Ceil,
            Mode::HalfCeil => Mode::HalfFloor,
            Mode::HalfFloor => Mode::HalfCeil,
            m => m,
        }
    }
}

/// Picks between the magnitudes r1 (false) and r2 (true) of a value lying between them: `twice_vs_len` compares
/// the double of its distance from r1 with r2 - r1, `exact` = it is r1, `even` = r1 has the even cardinality.
pub fn rounds_up(mode: Mode, neg: bool, exact: bool, twice_vs_len: Ordering, even: bool) -> bool {
    if exact {
        return false;
    }
    let half = |tie: bool| match twice_vs_len {
        Ordering::Less => false,
        Ordering::Greater => true,
        Ordering::Equal => tie,
    };
    match mode {
        Mode::Ceil => !neg,
        Mode::Floor => neg,
        Mode::Expand => true,
        Mode::Trunc => false,
        Mode::HalfCeil => half(!neg),
        Mode::HalfFloor => half(neg),
        Mode::HalfExpand => half(true),
        Mode::HalfTrunc => half(false),
        Mode::HalfEven => half(!even),
    }
}

/// RoundNumberToIncrement on exact integers.
pub fn round_to(x: i128, inc: i128, mode: Mode) -> i128 {
    let neg = x < 0;
    let a = x.abs();
    let (q, r) = (a / inc, a % inc);
    let up = rounds_up(mode, neg, r == 0, (2 * r).cmp(&inc), q % 2 == 0);
    let v = (q + up as i128) * inc;
    if neg { -v } else { v }
}

/// RoundNumberToIncrementAsIfPositive (for points in time: "trunc" means towards the Big Bang).
pub fn round_as_if_positive(x: i128, inc: i128, mode: Mode) -> i128 {
    let (q, r) = (x.div_euclid(inc), x.rem_euclid(inc));
    (q + rounds_up(mode, false, r == 0, (2 * r).cmp(&inc), q.rem_euclid(2) == 0) as i128) * inc
}

/// num / den as the nearest Number (den > 0).
pub fn ratio_to_f64(num: i128, den: i128) -> f64 {
    if num == 0 || den <= 0 {
        return 0.0;
    }
    let (neg, n, d) = (num < 0, num.unsigned_abs(), den as u128);
    // Scale so that the quotient keeps at least 60 significant bits, plus a sticky bit.
    let want = (128 - d.leading_zeros()) + 61;
    let have = 128 - n.leading_zeros();
    let s = want.saturating_sub(have).min(n.leading_zeros());
    let n = n << s;
    let q = (n / d) | (n % d != 0) as u128;
    let mut v = q as f64;
    let mut k = s;
    while k > 0 {
        let step = k.min(60);
        v /= (1u64 << step) as f64;
        k -= step;
    }
    if neg { -v } else { v }
}

// ---------------------------------------------------------------------- dates and times

/// An ISO 8601 calendar day. Years may be far out of range during a computation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Date {
    pub y: i64,
    pub m: i64,
    pub d: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Time {
    pub h: i64,
    pub mi: i64,
    pub s: i64,
    pub ms: i64,
    pub us: i64,
    pub ns: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct DateTime {
    pub date: Date,
    pub time: Time,
}

pub const MIDNIGHT: Time = Time { h: 0, mi: 0, s: 0, ms: 0, us: 0, ns: 0 };
pub const NOON: Time = Time { h: 12, ..MIDNIGHT };

pub fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

pub fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 => 28 + is_leap(y) as i64,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days from 0000-03-01 based eras: the proleptic Gregorian day number relative to 1970-01-01.
pub fn epoch_days(d: Date) -> i64 {
    // Months counted from March, so the leap day ends the year.
    let (y, m) = if d.m <= 2 { (d.y - 1, d.m + 9) } else { (d.y, d.m - 3) };
    let before_month = (153 * m + 2) / 5;
    365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + before_month + d.d - 1 - 719_468
}

pub fn date_from_days(days: i64) -> Date {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    Date { y: yoe + era * 400 + (m <= 2) as i64, m, d }
}

impl Date {
    pub fn new(y: i64, m: i64, d: i64) -> Date {
        Date { y, m, d }
    }
    pub fn valid(self) -> bool {
        (1..=12).contains(&self.m) && self.d >= 1 && self.d <= days_in_month(self.y, self.m)
    }
    /// BalanceISODate with a day offset (AddDaysToISODate).
    pub fn plus_days(self, n: i64) -> Date {
        date_from_days(epoch_days(self) + n)
    }
    /// ISODateWithinLimits: noon of the day is representable.
    pub fn in_limits(self) -> bool {
        DateTime { date: self, time: NOON }.in_limits()
    }
    pub fn at(self, time: Time) -> DateTime {
        DateTime { date: self, time }
    }
    pub fn day_of_week(self) -> i64 {
        (epoch_days(self) + 3).rem_euclid(7) + 1
    }
    pub fn day_of_year(self) -> i64 {
        epoch_days(self) - epoch_days(Date::new(self.y, 1, 1)) + 1
    }
    /// ISO week number and its year.
    pub fn week(self) -> (i64, i64) {
        // The week belongs to the year of its Thursday.
        let thursday = self.plus_days(4 - self.day_of_week());
        ((thursday.day_of_year() - 1) / 7 + 1, thursday.y)
    }
}

/// ISOYearMonthWithinLimits.
pub fn year_month_in_limits(y: i64, m: i64) -> bool {
    (y, m) >= (-271_821, 4) && (y, m) <= (275_760, 9)
}

impl Time {
    pub fn ns(self) -> i128 {
        ((self.h * 3600 + self.mi * 60 + self.s) * 1_000_000_000 + self.ms * 1_000_000 + self.us * 1000 + self.ns) as i128
    }
    /// The time `ns` nanoseconds after midnight, and the days over.
    pub fn balance(ns: i128) -> (i64, Time) {
        let days = ns.div_euclid(NS_DAY) as i64;
        let r = ns.rem_euclid(NS_DAY) as i64;
        let s = r / 1_000_000_000;
        (days, Time { h: s / 3600, mi: s / 60 % 60, s: s % 60, ms: r / 1_000_000 % 1000, us: r / 1000 % 1000, ns: r % 1000 })
    }
}

impl DateTime {
    /// GetUTCEpochNanoseconds.
    pub fn ns(self) -> i128 {
        epoch_days(self.date) as i128 * NS_DAY + self.time.ns()
    }
    pub fn from_ns(ns: i128) -> DateTime {
        let (days, time) = Time::balance(ns);
        DateTime { date: date_from_days(days), time }
    }
    /// ISODateTimeWithinLimits.
    pub fn in_limits(self) -> bool {
        self.date.y.abs() <= 300_000 && self.ns().abs() < NS_MAX_INSTANT + NS_DAY
    }
}

pub fn valid_instant(ns: i128) -> bool {
    ns.abs() <= NS_MAX_INSTANT
}

/// RegulateISODate.
pub fn regulate_date(y: i64, m: i64, d: i64, reject: bool) -> R<Date> {
    let x = Date::new(y, m, d);
    if reject {
        return if x.valid() { Ok(x) } else { range("date component out of range") };
    }
    let m = m.clamp(1, 12);
    Ok(Date::new(y, m, d.clamp(1, days_in_month(y, m))))
}

/// RegulateTime; fields in the order h, mi, s, ms, us, ns.
pub fn regulate_time(f: [i64; 6], reject: bool) -> R<Time> {
    const MAX: [i64; 6] = [23, 59, 59, 999, 999, 999];
    let mut o = f;
    for i in 0..6 {
        o[i] = f[i].clamp(0, MAX[i]);
    }
    if reject && o != f {
        return range("time component out of range");
    }
    Ok(Time { h: o[0], mi: o[1], s: o[2], ms: o[3], us: o[4], ns: o[5] })
}

// ---------------------------------------------------------------------- durations

/// A Temporal.Duration's ten fields, years to nanoseconds (integral Numbers).
pub type Fields = [f64; 10];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DateDur {
    pub y: i64,
    pub m: i64,
    pub w: i64,
    pub d: i64,
}

/// An Internal Duration Record: a date part and an exact time part.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Dur {
    pub date: DateDur,
    pub time: i128,
}

impl DateDur {
    pub fn sign(self) -> i128 {
        for v in [self.y, self.m, self.w, self.d] {
            if v != 0 {
                return v.signum() as i128;
            }
        }
        0
    }
}

impl Dur {
    pub fn sign(self) -> i128 {
        let s = self.date.sign();
        if s != 0 { s } else { self.time.signum() }
    }
}

pub fn fields_sign(f: &Fields) -> i32 {
    for v in f {
        if *v != 0.0 {
            return if *v < 0.0 { -1 } else { 1 };
        }
    }
    0
}

/// TimeDurationFromComponents over days..nanoseconds (or a tail of them); only for valid fields.
fn time_part(f: &Fields, from: usize) -> i128 {
    (from..10).map(|i| f[i] as i128 * UNITS[i].ns()).sum()
}

/// IsValidDuration.
pub fn valid_fields(f: &Fields) -> bool {
    let sign = fields_sign(f);
    for (i, v) in f.iter().enumerate() {
        if !v.is_finite() || (*v < 0.0 && sign > 0) || (*v > 0.0 && sign < 0) {
            return false;
        }
        let a = v.abs();
        // The second test also keeps the exact sum below far from overflow.
        if (i < 3 && a >= 4_294_967_296.0) || (i >= 3 && a * UNITS[i].ns() as f64 > 1e25) {
            return false;
        }
    }
    time_part(f, 3).abs() <= MAX_TIME_DURATION
}

pub fn largest_unit(f: &Fields) -> Unit {
    for i in 0..9 {
        if f[i] != 0.0 {
            return UNITS[i];
        }
    }
    Unit::Nano
}

/// ToInternalDurationRecord.
pub fn internal(f: &Fields) -> Dur {
    Dur { date: DateDur { y: f[0] as i64, m: f[1] as i64, w: f[2] as i64, d: f[3] as i64 }, time: time_part(f, 4) }
}

/// ToInternalDurationRecordWith24HourDays.
pub fn internal_24h(f: &Fields) -> Dur {
    Dur { date: DateDur { y: f[0] as i64, m: f[1] as i64, w: f[2] as i64, d: 0 }, time: time_part(f, 3) }
}

/// ToDateDurationRecordWithoutTime.
pub fn date_only(f: &Fields) -> DateDur {
    let i = internal_24h(f);
    DateDur { d: (i.time / NS_DAY) as i64, ..i.date }
}

pub fn check_time(t: i128) -> R<i128> {
    if t.abs() > MAX_TIME_DURATION { range("duration out of range") } else { Ok(t) }
}

/// Add24HourDaysToTimeDuration.
pub fn add_days(t: i128, days: i64) -> R<i128> {
    check_time(t + days as i128 * NS_DAY)
}

/// TemporalDurationFromInternal.
pub fn from_internal(d: Dur, largest: Unit) -> R<Fields> {
    let mut f = [0.0; 10];
    let sign = if d.time < 0 { -1.0 } else { 1.0 };
    let mut rest = d.time.abs();
    let first = largest.max(Unit::Day);
    for i in 3..10 {
        if UNITS[i] < first {
            continue;
        }
        let u = UNITS[i].ns();
        let q = rest / u;
        rest %= u;
        // `+ 0.0` turns -0 into 0.
        f[i] = q as f64 * sign + 0.0;
    }
    f[0] = d.date.y as f64;
    f[1] = d.date.m as f64;
    f[2] = d.date.w as f64;
    f[3] += d.date.d as f64;
    if valid_fields(&f) { Ok(f) } else { range("duration out of range") }
}

pub fn round_time(t: i128, inc: i128, unit: Unit, mode: Mode) -> R<i128> {
    check_time(round_to(t, unit.ns() * inc, mode))
}

// ---------------------------------------------------------------------- calendar arithmetic (iso8601)

fn balance_year_month(y: i64, m: i64) -> (i64, i64) {
    (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1)
}

/// CalendarDateAdd.
pub fn date_add(date: Date, dur: DateDur, reject: bool) -> R<Date> {
    let (y, m) = balance_year_month(date.y + dur.y, date.m + dur.m);
    let r = regulate_date(y, m, date.d, reject)?;
    if r.y.abs() > 10_000_000_000 {
        return range("date out of range");
    }
    let r = r.plus_days(dur.d.saturating_add(7 * dur.w));
    if r.in_limits() { Ok(r) } else { range("date out of range") }
}

/// CalendarDateUntil.
pub fn date_until(one: Date, two: Date, largest: Unit) -> DateDur {
    let sign = match one.cmp(&two) {
        Ordering::Equal => return DateDur::default(),
        Ordering::Less => 1,
        Ordering::Greater => -1,
    };
    let mut out = DateDur::default();
    let mut start = one;
    if largest <= Unit::Month {
        // Whole months that do not go past `two`, comparing with the day of `one` as it is.
        let mut months = (two.y - one.y) * 12 + two.m - one.m;
        if (one.d - two.d).signum() * sign > 0 && months != 0 {
            months -= sign;
        }
        let (y, m) = balance_year_month(one.y, one.m + months);
        start = Date::new(y, m, one.d.min(days_in_month(y, m)));
        if largest == Unit::Year {
            out.y = months / 12;
            out.m = months % 12;
        } else {
            out.m = months;
        }
    }
    let days = epoch_days(two) - epoch_days(start);
    if largest == Unit::Week {
        out.w = days / 7;
        out.d = days % 7;
    } else {
        out.d = days;
    }
    out
}

/// DifferenceISODateTime.
pub fn diff_datetime(a: DateTime, b: DateTime, largest: Unit) -> R<Dur> {
    let mut time = b.time.ns() - a.time.ns();
    let ts = time.signum();
    let ds = a.date.cmp(&b.date) as i128;
    let mut adj = b.date;
    if ts != 0 && ts == ds {
        adj = adj.plus_days(ts as i64);
        time -= ts * NS_DAY;
    }
    let mut date = date_until(a.date, adj, largest.larger(Unit::Day));
    if !largest.is_date() {
        time = add_days(time, date.d)?;
        date.d = 0;
    }
    Ok(Dur { date, time })
}

// ---------------------------------------------------------------------- time zones

/// A time zone: UTC, a fixed offset in minutes, or a named one (a place in the list of names).
#[derive(Clone, Copy, Debug)]
pub enum Tz {
    Utc,
    Offset(i32),
    Named(u16),
}

/// TimeZoneEquals.
impl PartialEq for Tz {
    fn eq(&self, other: &Tz) -> bool {
        match (*self, *other) {
            (Tz::Utc, Tz::Utc) => true,
            (Tz::Offset(a), Tz::Offset(b)) => a == b,
            (Tz::Named(a), Tz::Named(b)) => zones::same(a, b),
            (Tz::Utc, Tz::Named(a)) | (Tz::Named(a), Tz::Utc) => zones::name(zones::primary(a)) == "UTC",
            _ => false,
        }
    }
}

/// Which moment a wall-clock time means when the clocks show it twice, or never.
#[derive(Clone, Copy, PartialEq)]
pub enum Disambiguation {
    Compatible,
    Earlier,
    Later,
    Reject,
}

impl Tz {
    /// The zone with this name, whatever its case.
    pub fn by_name(name: &str) -> Option<Tz> {
        if name.eq_ignore_ascii_case("UTC") { Some(Tz::Utc) } else { zones::find(name).map(Tz::Named) }
    }
    /// GetOffsetNanosecondsFor.
    pub fn offset(self, ns: i128) -> i128 {
        match self {
            Tz::Utc => 0,
            Tz::Offset(m) => m as i128 * NS_MINUTE,
            Tz::Named(z) => zones::offset_at(z, ns.div_euclid(NS_SECOND) as i64) as i128 * NS_SECOND,
        }
    }
    /// GetISODateTimeFor.
    pub fn local(self, ns: i128) -> DateTime {
        DateTime::from_ns(ns + self.offset(ns))
    }
    /// GetPossibleEpochNanoseconds: the moments when the clocks show `dt`, in order.
    pub fn possible(self, dt: DateTime) -> R<Vec<i128>> {
        let wall = dt.ns();
        let mut out: Vec<i128> = Vec::new();
        // The offsets in force around that time.
        let mut offsets = alloc::vec![self.offset(wall - NS_DAY), self.offset(wall + NS_DAY)];
        if let Tz::Named(z) = self {
            let mut t = (wall - NS_DAY).div_euclid(NS_SECOND) as i64;
            let end = (wall + NS_DAY).div_euclid(NS_SECOND) as i64;
            while let Some(next) = zones::transition(z, t, true).filter(|n| *n <= end) {
                offsets.push(self.offset(next as i128 * NS_SECOND));
                t = next;
            }
        }
        for o in offsets {
            let ns = wall - o;
            if self.offset(ns) == o && !out.contains(&ns) {
                out.push(ns);
            }
        }
        out.sort_unstable();
        if out.iter().all(|ns| valid_instant(*ns)) { Ok(out) } else { range("date-time out of range") }
    }
    /// GetEpochNanosecondsFor, "compatible".
    pub fn epoch_ns(self, dt: DateTime) -> R<i128> {
        self.epoch_with(dt, Disambiguation::Compatible)
    }
    /// GetEpochNanosecondsFor (DisambiguatePossibleEpochNanoseconds).
    pub fn epoch_with(self, dt: DateTime, how: Disambiguation) -> R<i128> {
        use Disambiguation::*;
        let found = self.possible(dt)?;
        match (found.as_slice(), how) {
            ([one], _) => return Ok(*one),
            ([first, ..], Compatible | Earlier) => return Ok(*first),
            ([.., last], Later) => return Ok(*last),
            (_, Reject) => return range("the time zone has no such time, or has it twice"),
            _ => {}
        }
        // The clocks jump over this time: move it by the length of the jump.
        let wall = dt.ns();
        if !valid_instant(wall - NS_DAY) || !valid_instant(wall + NS_DAY) {
            return range("date-time out of range");
        }
        let jump = self.offset(wall + NS_DAY) - self.offset(wall - NS_DAY);
        let moved = self.possible(DateTime::from_ns(if how == Earlier { wall - jump } else { wall + jump }))?;
        match if how == Earlier { moved.first() } else { moved.last() } {
            Some(ns) => Ok(*ns),
            None => range("the time zone has no such time"),
        }
    }
    /// GetNamedTimeZoneNextTransition / PreviousTransition: the next change of the offset after a moment, or the
    /// last one before it.
    pub fn transition(self, ns: i128, after: bool) -> Option<i128> {
        let Tz::Named(z) = self else { return None };
        let secs = if after { ns.div_euclid(NS_SECOND) } else { -(-ns).div_euclid(NS_SECOND) };
        let at = zones::transition(z, secs as i64, after)? as i128 * NS_SECOND;
        valid_instant(at).then_some(at)
    }
    /// GetStartOfDay: midnight, or the first moment after it when the clocks jump over it.
    pub fn start_of_day(self, d: Date) -> R<i128> {
        let dt = d.at(MIDNIGHT);
        if let Some(ns) = self.possible(dt)?.first() {
            return Ok(*ns);
        }
        let Tz::Named(z) = self else { return self.epoch_ns(dt) };
        let before = (dt.ns() - NS_DAY).div_euclid(NS_SECOND) as i64;
        match zones::transition(z, before, true) {
            Some(t) if valid_instant(t as i128 * NS_SECOND) => Ok(t as i128 * NS_SECOND),
            _ => range("date-time out of range"),
        }
    }
}

/// CheckISODaysRange.
pub fn check_days(d: Date) -> R<()> {
    if d.y.abs() > 300_000 || epoch_days(d).abs() > 100_000_000 { range("date out of range") } else { Ok(()) }
}

pub fn add_instant(ns: i128, t: i128) -> R<i128> {
    let r = ns + t;
    if valid_instant(r) { Ok(r) } else { range("instant out of range") }
}

/// AddZonedDateTime.
pub fn add_zoned(ns: i128, tz: Tz, d: Dur, reject: bool) -> R<i128> {
    if d.date.sign() == 0 {
        return add_instant(ns, d.time);
    }
    let dt = tz.local(ns);
    let moved = date_add(dt.date, d.date, reject)?.at(dt.time);
    if !moved.in_limits() {
        return range("date-time out of range");
    }
    add_instant(tz.epoch_ns(moved)?, d.time)
}

/// DifferenceZonedDateTime.
pub fn diff_zoned(ns1: i128, ns2: i128, tz: Tz, largest: Unit) -> R<Dur> {
    if ns1 == ns2 {
        return Ok(Dur::default());
    }
    let (a, b) = (tz.local(ns1), tz.local(ns2));
    if a.date == b.date {
        return Ok(Dur { date: DateDur::default(), time: ns2 - ns1 });
    }
    let sign: i128 = if ns2 < ns1 { -1 } else { 1 };
    let max = if sign == 1 { 2 } else { 1 };
    let mut corr = (b.time.ns() - a.time.ns()).signum() == -sign;
    let mut k = corr as i64;
    loop {
        let mid = b.date.plus_days(-k * sign as i64).at(a.time);
        let time = ns2 - tz.epoch_ns(mid)?;
        corr = time.signum() == -sign;
        if !corr || k >= max {
            return Ok(Dur { date: date_until(a.date, mid.date, largest.larger(Unit::Day)), time });
        }
        k += 1;
    }
}

// ---------------------------------------------------------------------- relative rounding

/// The starting point of a relative duration: wall-clock time, its exact time, and the time zone if any.
#[derive(Clone, Copy)]
pub struct Origin {
    pub dt: DateTime,
    pub ns: i128,
    pub tz: Option<Tz>,
}

impl Origin {
    fn at(&self, d: Date) -> R<i128> {
        let dt = d.at(self.dt.time);
        match self.tz {
            None => Ok(dt.ns()),
            Some(tz) => tz.epoch_ns(dt),
        }
    }
    /// The exact time `dur` after the origin.
    fn plus(&self, dur: DateDur) -> R<i128> {
        if dur.sign() == 0 {
            return Ok(self.ns);
        }
        self.at(date_add(self.dt.date, dur, false)?)
    }
}

pub struct Rounding {
    pub largest: Unit,
    pub smallest: Unit,
    pub inc: i128,
    pub mode: Mode,
}

struct Nudge {
    dur: Dur,
    ns: i128,
    expanded: bool,
}

struct Window {
    r1: i64,
    start: DateDur,
    end: DateDur,
    ns1: i128,
    ns2: i128,
}

/// ComputeNudgeWindow: the multiples of the increment around the duration, and their exact times.
fn nudge_window(sign: i128, d: &Dur, o: &Origin, inc: i128, unit: Unit, shift: bool) -> R<Window> {
    let trunc = |v: i64| round_to(v as i128, inc, Mode::Trunc) as i64;
    let step = (inc * sign) as i64;
    let date = d.date;
    let (base, make): (i64, fn(DateDur, i64) -> DateDur) = match unit {
        Unit::Year => (trunc(date.y), |_, v| DateDur { y: v, ..DateDur::default() }),
        Unit::Month => (trunc(date.m), |b, v| DateDur { y: b.y, m: v, w: 0, d: 0 }),
        Unit::Week => {
            let start = date_add(o.dt.date, DateDur { w: 0, d: 0, ..date }, false)?;
            let extra = date_until(start, start.plus_days(date.d), Unit::Week).w;
            (trunc(date.w + extra), |b, v| DateDur { w: v, d: 0, ..b })
        }
        _ => (trunc(date.d), |b, v| DateDur { d: v, ..b }),
    };
    let r1 = if shift { base + step } else { base };
    let (start, end) = (make(date, r1), make(date, r1 + step));
    Ok(Window { r1, start, end, ns1: o.plus(start)?, ns2: o.plus(end)? })
}

/// NudgeToCalendarUnit; also gives the exact total as a Number.
fn nudge_calendar(sign: i128, d: &Dur, dest: i128, o: &Origin, inc: i128, unit: Unit, mode: Mode) -> R<(Nudge, f64)> {
    let mut expanded = false;
    let mut w = nudge_window(sign, d, o, inc, unit, false)?;
    let inside = |w: &Window| if sign > 0 { w.ns1 <= dest && dest <= w.ns2 } else { w.ns2 <= dest && dest <= w.ns1 };
    if !inside(&w) {
        w = nudge_window(sign, d, o, inc, unit, true)?;
        expanded = true;
    }
    let len = (w.ns2 - w.ns1).abs();
    if len == 0 || !inside(&w) {
        return range("duration out of range");
    }
    let done = (dest - w.ns1).abs();
    let total = ratio_to_f64(w.r1 as i128 * len + done * inc * sign, len);
    let even = (w.r1 as i128 / inc) % 2 == 0;
    let up = done == len || rounds_up(mode, sign < 0, done == 0, (2 * done).cmp(&len), even);
    let (date, ns) = if up { (w.end, w.ns2) } else { (w.start, w.ns1) };
    Ok((Nudge { dur: Dur { date, time: 0 }, ns, expanded: expanded || up }, total))
}

/// NudgeToZonedTime.
fn nudge_zoned_time(sign: i128, d: &Dur, o: &Origin, tz: Tz, r: &Rounding) -> R<Nudge> {
    let start = date_add(o.dt.date, d.date, false)?;
    let ns1 = tz.epoch_ns(start.at(o.dt.time))?;
    let ns2 = tz.epoch_ns(start.plus_days(sign as i64).at(o.dt.time))?;
    let span = ns2 - ns1;
    let unit = r.smallest.ns() * r.inc;
    let mut time = round_to(d.time, unit, r.mode);
    let beyond = time - span;
    let expanded = beyond.signum() != -sign;
    let mut date = d.date;
    let ns = if expanded {
        date.d += sign as i64;
        time = round_to(beyond, unit, r.mode);
        ns2 + time
    } else {
        ns1 + time
    };
    Ok(Nudge { dur: Dur { date, time }, ns, expanded })
}

/// NudgeToDayOrTime.
fn nudge_day_or_time(d: &Dur, dest: i128, r: &Rounding) -> R<Nudge> {
    let time = add_days(d.time, d.date.d)?;
    let rounded = round_time(time, r.inc, r.smallest, r.mode)?;
    let (whole, rwhole) = (time / NS_DAY, rounded / NS_DAY);
    let expanded = (rwhole - whole).signum() == time.signum();
    let (days, rest) = if r.largest.is_date() { (rwhole, rounded - rwhole * NS_DAY) } else { (0, rounded) };
    Ok(Nudge { dur: Dur { date: DateDur { d: days as i64, ..d.date }, time: rest }, ns: dest + rounded - time, expanded })
}

/// BubbleRelativeDuration: carries a rounded-up unit into the larger ones.
fn bubble(sign: i128, mut d: Dur, ns: i128, o: &Origin, largest: Unit, smallest: Unit) -> R<Dur> {
    let s = sign as i64;
    for i in (largest as usize..smallest as usize).rev() {
        let unit = UNITS[i];
        if unit == Unit::Week && largest != Unit::Week {
            continue;
        }
        let b = d.date;
        let end = match unit {
            Unit::Year => DateDur { y: b.y + s, ..DateDur::default() },
            Unit::Month => DateDur { y: b.y, m: b.m + s, w: 0, d: 0 },
            Unit::Week => DateDur { w: b.w + s, d: 0, ..b },
            _ => break,
        };
        let end_ns = o.at(date_add(o.dt.date, end, false)?)?;
        if (ns - end_ns).signum() == -sign {
            break;
        }
        d = Dur { date: end, time: 0 };
    }
    Ok(d)
}

/// RoundRelativeDuration.
pub fn round_relative(d: Dur, dest: i128, o: &Origin, r: &Rounding) -> R<Dur> {
    let sign = if d.sign() < 0 { -1 } else { 1 };
    let n = if r.smallest.is_calendar() || (o.tz.is_some() && r.smallest == Unit::Day) {
        nudge_calendar(sign, &d, dest, o, r.inc, r.smallest, r.mode)?.0
    } else if let Some(tz) = o.tz {
        nudge_zoned_time(sign, &d, o, tz, r)?
    } else {
        nudge_day_or_time(&d, dest, r)?
    };
    if n.expanded && r.smallest != Unit::Week {
        return bubble(sign, n.dur, n.ns, o, r.largest, r.smallest.larger(Unit::Day));
    }
    Ok(n.dur)
}

/// TotalRelativeDuration.
pub fn total_relative(d: Dur, dest: i128, o: &Origin, unit: Unit) -> R<f64> {
    if unit.is_calendar() || (o.tz.is_some() && unit == Unit::Day) {
        let sign = if d.sign() < 0 { -1 } else { 1 };
        return Ok(nudge_calendar(sign, &d, dest, o, 1, unit, Mode::Trunc)?.1);
    }
    Ok(ratio_to_f64(add_days(d.time, d.date.d)?, unit.ns()))
}

fn plain_origin(a: DateTime) -> Origin {
    Origin { dt: a, ns: a.ns(), tz: None }
}

/// DifferencePlainDateTimeWithRounding.
pub fn diff_plain_rounded(a: DateTime, b: DateTime, r: &Rounding) -> R<Dur> {
    if a == b {
        return Ok(Dur::default());
    }
    if !a.in_limits() || !b.in_limits() {
        return range("date-time out of range");
    }
    let d = diff_datetime(a, b, r.largest)?;
    if r.smallest == Unit::Nano && r.inc == 1 {
        return Ok(d);
    }
    round_relative(d, b.ns(), &plain_origin(a), r)
}

/// DifferencePlainDateTimeWithTotal.
pub fn diff_plain_total(a: DateTime, b: DateTime, unit: Unit) -> R<f64> {
    if a == b {
        return Ok(0.0);
    }
    if !a.in_limits() || !b.in_limits() {
        return range("date-time out of range");
    }
    let d = diff_datetime(a, b, unit)?;
    if unit == Unit::Nano {
        return Ok(d.time as f64);
    }
    total_relative(d, b.ns(), &plain_origin(a), unit)
}

/// DifferenceZonedDateTimeWithRounding.
pub fn diff_zoned_rounded(ns1: i128, ns2: i128, tz: Tz, r: &Rounding) -> R<Dur> {
    if !r.largest.is_date() {
        return Ok(Dur { date: DateDur::default(), time: round_time(ns2 - ns1, r.inc, r.smallest, r.mode)? });
    }
    let d = diff_zoned(ns1, ns2, tz, r.largest)?;
    if r.smallest == Unit::Nano && r.inc == 1 {
        return Ok(d);
    }
    round_relative(d, ns2, &Origin { dt: tz.local(ns1), ns: ns1, tz: Some(tz) }, r)
}

/// DifferenceZonedDateTimeWithTotal.
pub fn diff_zoned_total(ns1: i128, ns2: i128, tz: Tz, unit: Unit) -> R<f64> {
    if !unit.is_date() {
        return Ok(ratio_to_f64(ns2 - ns1, unit.ns()));
    }
    let d = diff_zoned(ns1, ns2, tz, unit)?;
    total_relative(d, ns2, &Origin { dt: tz.local(ns1), ns: ns1, tz: Some(tz) }, unit)
}

/// The closest integer to `n` towards zero, kept inside what later range checks can take.
pub fn clamp_int(n: f64) -> i64 {
    FloatExt::trunc(n).clamp(-9e18, 9e18) as i64
}
