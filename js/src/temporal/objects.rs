//! The Temporal namespace, its constructors, prototypes and `Temporal.Now`.

use super::core::*;
use super::*;
use crate::bigint::BigInt;
use alloc::rc::Rc;
use alloc::string::String;

/// Declares native functions without repeating their signature.
macro_rules! natives {
    ($($(#[$m:meta])* fn $name:ident($vm:ident, $t:ident, $a:ident) $body:block)*) => {
        $($(#[$m])* fn $name($vm: &mut Vm, $t: Value, $a: &[Value], _nt: Option<ObjId>) -> Res<Value> $body)*
    };
}

/// Declares the functions that read one kind of slot out of `this`.
macro_rules! this_slot {
    ($($name:ident: $variant:ident($($f:ident),*) -> $ty:ty = $out:expr;)*) => {
        $(fn $name(vm: &mut Vm, t: &Value) -> Res<$ty> {
            match slot(vm, t) {
                Some(Slot::$variant($($f),*)) => Ok($out),
                _ => vm.type_error(concat!("expected a Temporal object of another kind: ", stringify!($variant))),
            }
        })*
    };
}

this_slot! {
    this_duration: Duration(f) -> Fields = f;
    this_date: Date(d) -> Date = d;
    this_time: Time(t) -> Time = t;
    this_datetime: DateTime(d) -> DateTime = d;
    this_ym: YearMonth(d) -> Date = d;
    this_md: MonthDay(d) -> Date = d;
    this_instant: Instant(n) -> i128 = n;
    this_zoned: Zoned(n, tz) -> (i128, Tz) = (n, tz);
}

fn new(vm: &mut Vm, s: Slot) -> Res<Value> {
    create(vm, s, None)
}

fn string(s: String) -> Res<Value> {
    Ok(Value::str(&s))
}

fn bigint(n: i128) -> Value {
    let mut mag = alloc::vec::Vec::new();
    let mut m = n.unsigned_abs();
    while m > 0 {
        mag.push(m as u32);
        m >>= 32;
    }
    Value::BigInt(Rc::new(BigInt { neg: n < 0, mag }))
}

/// A BigInt as epoch nanoseconds, when it is in range.
fn epoch_arg(vm: &mut Vm, v: &Value) -> Res<i128> {
    let b = crate::builtins::to_bigint(vm, v)?;
    if b.mag.len() > 3 {
        return range_error(vm, "instant out of range");
    }
    let m = b.mag.iter().rev().fold(0i128, |a, d| (a << 32) | *d as i128);
    let n = if b.neg { -m } else { m };
    if valid_instant(n) { Ok(n) } else { range_error(vm, "instant out of range") }
}

fn need_new(vm: &mut Vm, nt: Option<ObjId>) -> Res<ObjId> {
    match nt {
        Some(n) => Ok(n),
        None => vm.type_error("Temporal constructors require 'new'"),
    }
}

fn negated(f: Fields) -> Fields {
    f.map(|v| 0.0 - v)
}

/// The duration object of a rounded difference (negated for `since`).
fn duration_result(vm: &mut Vm, d: Dur, largest: Unit, since: bool) -> Res<Value> {
    let f = from_internal(d, largest);
    let f = ok(vm, f)?;
    new(vm, Slot::Duration(if since { negated(f) } else { f }))
}

// ---------------------------------------------------------------------- constructors

/// Constructor arguments i.. as integers (missing ones 0).
fn time_args(vm: &mut Vm, a: &[Value], from: usize) -> Res<[i64; 6]> {
    let mut f = [0; 6];
    for (i, slot) in f.iter_mut().enumerate() {
        let v = arg(a, from + i);
        if !v.is_undefined() {
            *slot = to_int_trunc(vm, &v)?;
        }
    }
    Ok(f)
}

fn int_args<const N: usize>(vm: &mut Vm, a: &[Value]) -> Res<[i64; N]> {
    let mut f = [0; N];
    for (i, slot) in f.iter_mut().enumerate() {
        *slot = to_int_trunc(vm, &arg(a, i))?;
    }
    Ok(f)
}

fn checked_date(vm: &mut Vm, y: i64, m: i64, d: i64) -> Res<Date> {
    let r = regulate_date(y, m, d, true);
    ok(vm, r)
}

fn construct_duration(vm: &mut Vm, _t: Value, a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let nt = need_new(vm, nt)?;
    let mut f = [0.0; 10];
    for (i, slot) in f.iter_mut().enumerate() {
        let v = arg(a, i);
        if !v.is_undefined() {
            *slot = to_integral(vm, &v)?;
        }
    }
    create(vm, Slot::Duration(f), Some(nt))
}

fn construct_date(vm: &mut Vm, _t: Value, a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let nt = need_new(vm, nt)?;
    let [y, m, d] = int_args(vm, a)?;
    ctor_calendar(vm, &arg(a, 3))?;
    let d = checked_date(vm, y, m, d)?;
    create(vm, Slot::Date(d), Some(nt))
}

fn construct_time(vm: &mut Vm, _t: Value, a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let nt = need_new(vm, nt)?;
    let f = time_args(vm, a, 0)?;
    let t = regulate_time(f, true);
    let t = ok(vm, t)?;
    create(vm, Slot::Time(t), Some(nt))
}

fn construct_datetime(vm: &mut Vm, _t: Value, a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let nt = need_new(vm, nt)?;
    let [y, m, d] = int_args(vm, a)?;
    let f = time_args(vm, a, 3)?;
    ctor_calendar(vm, &arg(a, 9))?;
    let d = checked_date(vm, y, m, d)?;
    let t = regulate_time(f, true);
    let t = ok(vm, t)?;
    create(vm, Slot::DateTime(d.at(t)), Some(nt))
}

/// The optional reference day / year argument.
fn reference(vm: &mut Vm, v: &Value, default: i64) -> Res<i64> {
    if v.is_undefined() { Ok(default) } else { to_int_trunc(vm, v) }
}

fn construct_ym(vm: &mut Vm, _t: Value, a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let nt = need_new(vm, nt)?;
    let [y, m] = int_args(vm, a)?;
    ctor_calendar(vm, &arg(a, 2))?;
    let r = reference(vm, &arg(a, 3), 1)?;
    let d = checked_date(vm, y, m, r)?;
    create(vm, Slot::YearMonth(d), Some(nt))
}

fn construct_md(vm: &mut Vm, _t: Value, a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let nt = need_new(vm, nt)?;
    let [m, d] = int_args(vm, a)?;
    ctor_calendar(vm, &arg(a, 2))?;
    let r = reference(vm, &arg(a, 3), 1972)?;
    let d = checked_date(vm, r, m, d)?;
    create(vm, Slot::MonthDay(d), Some(nt))
}

fn construct_instant(vm: &mut Vm, _t: Value, a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let nt = need_new(vm, nt)?;
    let n = epoch_arg(vm, &arg(a, 0))?;
    create(vm, Slot::Instant(n), Some(nt))
}

fn construct_zoned(vm: &mut Vm, _t: Value, a: &[Value], nt: Option<ObjId>) -> Res<Value> {
    let nt = need_new(vm, nt)?;
    let n = epoch_arg(vm, &arg(a, 0))?;
    let s = require_string(vm, &arg(a, 1), "time zone")?;
    let tz = zone_by_name(vm, &s)?;
    ctor_calendar(vm, &arg(a, 2))?;
    create(vm, Slot::Zoned(n, tz), Some(nt))
}

// ---------------------------------------------------------------------- getters

/// The date fields, then the time fields, then what only ZonedDateTime has.
const GETTERS: [&str; 28] = [
    "calendarId", "era", "eraYear", "year", "month", "monthCode", "day", "dayOfWeek", "dayOfYear", "weekOfYear", "yearOfWeek", "daysInWeek",
    "daysInMonth", "daysInYear", "monthsInYear", "inLeapYear", "hour", "minute", "second", "millisecond", "microsecond", "nanosecond", "timeZoneId",
    "epochMilliseconds", "epochNanoseconds", "hoursInDay", "offsetNanoseconds", "offset",
];
const DURATION_GETTERS: [&str; 12] = ["years", "months", "weeks", "days", "hours", "minutes", "seconds", "milliseconds", "microseconds", "nanoseconds", "sign", "blank"];

fn native_data(vm: &Vm) -> usize {
    match vm.current_native.map(|f| &vm.obj(f).kind) {
        Some(Kind::Native { data: Value::Num(n), .. }) => *n as usize,
        _ => 0,
    }
}

/// Every getter but Duration's: the function's data = class * 32 + index in GETTERS.
fn get_field(vm: &mut Vm, t: Value, _a: &[Value], _nt: Option<ObjId>) -> Res<Value> {
    let data = native_data(vm);
    let (class, k) = (data / 32, data % 32);
    let s = match slot(vm, &t) {
        Some(s) if s.class() == class => s,
        _ => return vm.type_error(&alloc::format!("this is not a Temporal.{}", NAMES.get(class).unwrap_or(&""))),
    };
    let dt = match s {
        Slot::Date(d) | Slot::YearMonth(d) | Slot::MonthDay(d) => d.at(MIDNIGHT),
        Slot::Time(t) => Date::new(1970, 1, 1).at(t),
        Slot::DateTime(d) => d,
        Slot::Zoned(n, tz) => tz.local(n),
        Slot::Duration(_) | Slot::Instant(_) => DateTime::from_ns(0),
    };
    let (ns, tz) = match s {
        Slot::Instant(n) => (n, Tz::Utc),
        Slot::Zoned(n, tz) => (n, tz),
        _ => (0, Tz::Utc),
    };
    let (d, t) = (dt.date, dt.time);
    let n = match k {
        0 => return Ok(Value::str("iso8601")),
        1 | 2 => return Ok(Value::Undefined),
        3 => d.y,
        4 => d.m,
        5 => return string(alloc::format!("M{:02}", d.m)),
        6 => d.d,
        7 => d.day_of_week(),
        8 => d.day_of_year(),
        9 => d.week().0,
        10 => d.week().1,
        11 => 7,
        12 => days_in_month(d.y, d.m),
        13 => 365 + is_leap(d.y) as i64,
        14 => 12,
        15 => return Ok(Value::Bool(is_leap(d.y))),
        16 => t.h,
        17 => t.mi,
        18 => t.s,
        19 => t.ms,
        20 => t.us,
        21 => t.ns,
        22 => return string(format::zone(tz)),
        23 => ns.div_euclid(1_000_000) as i64,
        24 => return Ok(bigint(ns)),
        25 => {
            let len = day_bounds(tz, d).map(|(a, b)| b - a);
            return Ok(Value::Num(ratio_to_f64(ok(vm, len)?, NS_HOUR)));
        }
        26 => tz.offset(ns) as i64,
        _ => return string(format::exact_offset(tz.offset(ns))),
    };
    Ok(Value::Num(n as f64))
}

fn get_duration_field(vm: &mut Vm, t: Value, _a: &[Value], _nt: Option<ObjId>) -> Res<Value> {
    let k = native_data(vm);
    let f = this_duration(vm, &t)?;
    Ok(match k {
        10 => Value::Num(fields_sign(&f) as f64),
        11 => Value::Bool(fields_sign(&f) == 0),
        _ => Value::Num(f[k.min(9)]),
    })
}

/// The first instants of a day and of the next one.
fn day_bounds(tz: Tz, d: Date) -> R<(i128, i128)> {
    Ok((tz.start_of_day(d)?, tz.start_of_day(d.plus_days(1))?))
}

// ---------------------------------------------------------------------- shared by the calendar types

/// The calendarName option: 0 auto, 1 always, 2 never, 3 critical.
fn calendar_name(vm: &mut Vm, o: Opts) -> Res<usize> {
    Ok(string_option(vm, o, "calendarName", &["auto", "always", "never", "critical"])?.unwrap_or(0))
}

fn calendar_suffix(show: usize) -> &'static str {
    ["", "[u-ca=iso8601]", "", "[!u-ca=iso8601]"][show & 3]
}

fn locale_options(_: &[Value]) -> [Value; 1] {
    [Value::Undefined]
}

/// Equality of two slots of the same kind.
fn bool_result(b: bool) -> Res<Value> {
    Ok(Value::Bool(b))
}

fn compare_result<T: Ord>(a: T, b: T) -> Res<Value> {
    Ok(Value::Num(a.cmp(&b) as i32 as f64))
}

/// The duration argument of add / subtract, negated for subtract.
fn signed_duration(vm: &mut Vm, v: &Value, subtract: bool) -> Res<Fields> {
    let f = to_duration(vm, v)?;
    Ok(if subtract { negated(f) } else { f })
}

/// Reads {smallestUnit, roundingIncrement, roundingMode} of a `round` method on a point in time.
fn round_options(vm: &mut Vm, v: &Value, day: bool) -> Res<(Unit, i128, Mode)> {
    let o = options_or_string(vm, v, "smallestUnit")?;
    let inc = rounding_increment(vm, o)?;
    let mode = rounding_mode(vm, o, Mode::HalfExpand)?;
    let u = unit_option(vm, o, "smallestUnit")?;
    if day && u == UnitOption::Is(Unit::Day) {
        check_increment(vm, inc, 1, true)?;
        return Ok((Unit::Day, 1, mode));
    }
    match check_unit(vm, u, Group::Time, false)? {
        Some(u) => Ok((u, inc, mode)),
        None => range_error(vm, "smallestUnit is required"),
    }
}

fn check_unit_increment(vm: &mut Vm, u: Unit, inc: i128) -> Res<()> {
    match u.max_increment() {
        Some(m) => check_increment(vm, inc, m, false),
        None => Ok(()),
    }
}

/// RoundISODateTime.
fn round_datetime(d: DateTime, inc: i128, unit: Unit, mode: Mode) -> DateTime {
    let (days, time) = Time::balance(round_to(d.time.ns(), unit.ns() * inc, mode));
    d.date.plus_days(days).at(time)
}

natives! {
    fn value_of(vm, _t, _a) {
        vm.type_error("Temporal objects have no primitive value; use compare() or equals()")
    }

    // ------------------------------------------------------------------ Duration

    fn duration_from(vm, _t, a) {
        let f = to_duration(vm, &arg(a, 0))?;
        new(vm, Slot::Duration(f))
    }

    fn duration_compare(vm, _t, a) {
        let one = to_duration(vm, &arg(a, 0))?;
        let two = to_duration(vm, &arg(a, 1))?;
        let o = options_object(vm, &arg(a, 2))?;
        let rel = relative_to(vm, o)?;
        if one == two {
            return Ok(Value::Num(0.0));
        }
        let (l1, l2) = (largest_unit(&one), largest_unit(&two));
        let (d1, d2) = (internal(&one), internal(&two));
        if let Relative::Zoned(ns, tz) = rel {
            if l1.is_date() || l2.is_date() {
                let x = add_zoned(ns, tz, d1, false);
                let x = ok(vm, x)?;
                let y = add_zoned(ns, tz, d2, false);
                return compare_result(x, ok(vm, y)?);
            }
        }
        let mut t = [0; 2];
        for (d, t) in [d1, d2].into_iter().zip(&mut t) {
            let days = match rel {
                Relative::Plain(p) if l1.is_calendar() || l2.is_calendar() => {
                    // DateDurationDays
                    let ymw = DateDur { d: 0, ..d.date };
                    if ymw.sign() == 0 {
                        d.date.d
                    } else {
                        let later = date_add(p, ymw, false);
                        epoch_days(ok(vm, later)?) - epoch_days(p) + d.date.d
                    }
                }
                _ if l1.is_calendar() || l2.is_calendar() => return range_error(vm, "relativeTo is required to compare years, months or weeks"),
                _ => d.date.d,
            };
            let x = add_days(d.time, days);
            *t = ok(vm, x)?;
        }
        compare_result(t[0], t[1])
    }

    fn duration_with(vm, t, a) {
        let f = this_duration(vm, &t)?;
        let v = arg(a, 0);
        let Value::Obj(o) = v else { return vm.type_error("expected an object") };
        let f = duration_bag(vm, o, f)?;
        new(vm, Slot::Duration(f))
    }

    fn duration_negated(vm, t, _a) {
        let f = this_duration(vm, &t)?;
        new(vm, Slot::Duration(negated(f)))
    }

    fn duration_abs(vm, t, _a) {
        let f = this_duration(vm, &t)?;
        new(vm, Slot::Duration(f.map(f64::abs)))
    }

    fn duration_add(vm, t, a) {
        duration_sum(vm, &t, a, false)
    }

    fn duration_subtract(vm, t, a) {
        duration_sum(vm, &t, a, true)
    }

    fn duration_round(vm, t, a) {
        let f = this_duration(vm, &t)?;
        let o = options_or_string(vm, &arg(a, 0), "smallestUnit")?;
        let largest = unit_option(vm, o, "largestUnit")?;
        let rel = relative_to(vm, o)?;
        let inc = rounding_increment(vm, o)?;
        let mode = rounding_mode(vm, o, Mode::HalfExpand)?;
        let smallest = unit_option(vm, o, "smallestUnit")?;
        let small = check_unit(vm, smallest, Group::DateTime, false)?;
        if small.is_none() && largest == UnitOption::Unset {
            return range_error(vm, "largestUnit or smallestUnit is required");
        }
        let smallest = small.unwrap_or(Unit::Nano);
        let existing = largest_unit(&f);
        let largest = check_unit(vm, largest, Group::DateTime, true)?.unwrap_or(existing.larger(smallest));
        if largest > smallest {
            return range_error(vm, "smallestUnit is larger than largestUnit");
        }
        check_unit_increment(vm, smallest, inc)?;
        if inc > 1 && largest != smallest && smallest.is_date() {
            return range_error(vm, "roundingIncrement must be 1 when balancing days or larger units");
        }
        let r = Rounding { largest, smallest, inc, mode };
        match rel {
            Relative::Zoned(ns, tz) => {
                let d = add_zoned(ns, tz, internal(&f), false).and_then(|end| diff_zoned_rounded(ns, end, tz, &r));
                let d = ok(vm, d)?;
                duration_result(vm, d, if largest.is_date() { Unit::Hour } else { largest }, false)
            }
            Relative::Plain(p) => {
                let d = plain_target(&f, p).and_then(|end| diff_plain_rounded(p.at(MIDNIGHT), end, &r));
                let d = ok(vm, d)?;
                duration_result(vm, d, largest, false)
            }
            Relative::None => {
                if existing.is_calendar() || largest.is_calendar() {
                    return range_error(vm, "relativeTo is required for years, months or weeks");
                }
                let time = internal_24h(&f).time;
                let d = if smallest == Unit::Day {
                    let days = round_to(time, NS_DAY * inc, mode) / NS_DAY;
                    Dur { date: DateDur { d: days as i64, ..DateDur::default() }, time: 0 }
                } else {
                    let time = round_time(time, inc, smallest, mode);
                    Dur { date: DateDur::default(), time: ok(vm, time)? }
                };
                duration_result(vm, d, largest, false)
            }
        }
    }

    fn duration_total(vm, t, a) {
        let f = this_duration(vm, &t)?;
        let o = options_or_string(vm, &arg(a, 0), "unit")?;
        let rel = relative_to(vm, o)?;
        let unit = unit_option(vm, o, "unit")?;
        let Some(unit) = check_unit(vm, unit, Group::DateTime, false)? else { return range_error(vm, "unit is required") };
        let total = match rel {
            Relative::Zoned(ns, tz) => add_zoned(ns, tz, internal(&f), false).and_then(|end| diff_zoned_total(ns, end, tz, unit)),
            Relative::Plain(p) => plain_target(&f, p).and_then(|end| diff_plain_total(p.at(MIDNIGHT), end, unit)),
            Relative::None => {
                if largest_unit(&f).is_calendar() || unit.is_calendar() {
                    return range_error(vm, "relativeTo is required for years, months or weeks");
                }
                Ok(ratio_to_f64(internal_24h(&f).time, unit.ns()))
            }
        };
        Ok(Value::Num(ok(vm, total)?))
    }

    fn duration_to_string(vm, t, a) {
        let f = this_duration(vm, &t)?;
        let o = options_object(vm, &arg(a, 0))?;
        let digits = fractional_digits(vm, o)?;
        let mode = rounding_mode(vm, o, Mode::Trunc)?;
        let smallest = unit_option(vm, o, "smallestUnit")?;
        let r = time_format(vm, smallest, digits, mode)?;
        if r.precision == Precision::Minute {
            return range_error(vm, "smallestUnit must be second or smaller");
        }
        if r.unit == Unit::Nano && r.inc == 1 {
            return string(format::duration(&f, r.precision));
        }
        let d = internal(&f);
        let rounded = round_time(d.time, r.inc, r.unit, r.mode).and_then(|time| from_internal(Dur { date: d.date, time }, largest_unit(&f).larger(Unit::Second)));
        string(format::duration(&ok(vm, rounded)?, r.precision))
    }

    fn duration_to_json(vm, t, _a) {
        let f = this_duration(vm, &t)?;
        string(format::duration(&f, Precision::Auto))
    }

    // ------------------------------------------------------------------ PlainDate

    fn date_from(vm, _t, a) {
        let d = to_date(vm, &arg(a, 0), &arg(a, 1))?;
        new(vm, Slot::Date(d))
    }

    fn date_compare(vm, _t, a) {
        let x = to_date(vm, &arg(a, 0), &Value::Undefined)?;
        compare_result(x, to_date(vm, &arg(a, 1), &Value::Undefined)?)
    }

    fn date_equals(vm, t, a) {
        let d = this_date(vm, &t)?;
        bool_result(d == to_date(vm, &arg(a, 0), &Value::Undefined)?)
    }

    fn date_add_m(vm, t, a) {
        date_sum(vm, &t, a, false)
    }

    fn date_subtract(vm, t, a) {
        date_sum(vm, &t, a, true)
    }

    fn date_until_m(vm, t, a) {
        date_difference(vm, &t, a, false)
    }

    fn date_since(vm, t, a) {
        date_difference(vm, &t, a, true)
    }

    fn date_with(vm, t, a) {
        let d = this_date(vm, &t)?;
        let o = require_partial(vm, &arg(a, 0))?;
        let b = Bag::from_date(d).merge(prepare(vm, o, YEAR | MONTH | DAY, true)?);
        let reject = read_overflow(vm, &arg(a, 1))?;
        let d = date_from_fields(vm, &b, reject)?;
        new(vm, Slot::Date(d))
    }

    fn date_with_calendar(vm, t, a) {
        let d = this_date(vm, &t)?;
        to_calendar(vm, &arg(a, 0))?;
        new(vm, Slot::Date(d))
    }

    fn date_to_datetime(vm, t, a) {
        let d = this_date(vm, &t)?;
        let time = time_or_midnight(vm, &arg(a, 0))?;
        new(vm, Slot::DateTime(d.at(time)))
    }

    fn date_to_ym(vm, t, _a) {
        let d = this_date(vm, &t)?;
        new(vm, Slot::YearMonth(Date { d: 1, ..d }))
    }

    fn date_to_md(vm, t, _a) {
        let d = this_date(vm, &t)?;
        new(vm, Slot::MonthDay(Date { y: 1972, ..d }))
    }

    fn date_to_zoned(vm, t, a) {
        let d = this_date(vm, &t)?;
        let item = arg(a, 0);
        let mut time = Value::Undefined;
        let tz = match &item {
            Value::Obj(o) => {
                let z = vm.get(*o, &vm.key("timeZone"))?;
                if z.is_undefined() {
                    to_time_zone(vm, &item)?
                } else {
                    let tz = to_time_zone(vm, &z)?;
                    time = vm.get(*o, &vm.key("plainTime"))?;
                    tz
                }
            }
            _ => to_time_zone(vm, &item)?,
        };
        let ns = if time.is_undefined() {
            tz.start_of_day(d)
        } else {
            let dt = d.at(to_time(vm, &time, &Value::Undefined)?);
            if !dt.in_limits() {
                return range_error(vm, "date-time out of range");
            }
            tz.epoch_ns(dt)
        };
        let ns = ok(vm, ns)?;
        new(vm, Slot::Zoned(ns, tz))
    }

    fn date_to_string(vm, t, a) {
        let d = this_date(vm, &t)?;
        let o = options_object(vm, &arg(a, 0))?;
        let show = calendar_name(vm, o)?;
        string(format::date(d) + calendar_suffix(show))
    }

    fn date_to_json(vm, t, a) {
        date_to_string(vm, t, &locale_options(a), None)
    }

    // ------------------------------------------------------------------ PlainTime

    fn time_from(vm, _t, a) {
        let x = to_time(vm, &arg(a, 0), &arg(a, 1))?;
        new(vm, Slot::Time(x))
    }

    fn time_compare(vm, _t, a) {
        let x = to_time(vm, &arg(a, 0), &Value::Undefined)?;
        compare_result(x, to_time(vm, &arg(a, 1), &Value::Undefined)?)
    }

    fn time_equals(vm, t, a) {
        let x = this_time(vm, &t)?;
        bool_result(x == to_time(vm, &arg(a, 0), &Value::Undefined)?)
    }

    fn time_add(vm, t, a) {
        time_sum(vm, &t, a, false)
    }

    fn time_subtract(vm, t, a) {
        time_sum(vm, &t, a, true)
    }

    fn time_until(vm, t, a) {
        time_difference(vm, &t, a, false)
    }

    fn time_since(vm, t, a) {
        time_difference(vm, &t, a, true)
    }

    fn time_with(vm, t, a) {
        let x = this_time(vm, &t)?;
        let o = require_partial(vm, &arg(a, 0))?;
        let b = Bag::from_datetime(Date::new(1970, 1, 1).at(x)).merge(prepare(vm, o, TIME, true)?);
        let reject = read_overflow(vm, &arg(a, 1))?;
        let x = b.regulated_time(reject);
        let x = ok(vm, x)?;
        new(vm, Slot::Time(x))
    }

    fn time_round(vm, t, a) {
        let x = this_time(vm, &t)?;
        let (unit, inc, mode) = round_options(vm, &arg(a, 0), false)?;
        check_unit_increment(vm, unit, inc)?;
        let x = round_datetime(Date::new(1970, 1, 1).at(x), inc, unit, mode).time;
        new(vm, Slot::Time(x))
    }

    fn time_to_string(vm, t, a) {
        let x = this_time(vm, &t)?;
        let o = options_object(vm, &arg(a, 0))?;
        let digits = fractional_digits(vm, o)?;
        let mode = rounding_mode(vm, o, Mode::Trunc)?;
        let smallest = unit_option(vm, o, "smallestUnit")?;
        let r = time_format(vm, smallest, digits, mode)?;
        let x = round_datetime(Date::new(1970, 1, 1).at(x), r.inc, r.unit, r.mode).time;
        string(format::time(x, r.precision))
    }

    fn time_to_json(vm, t, a) {
        time_to_string(vm, t, &locale_options(a), None)
    }

    // ------------------------------------------------------------------ PlainDateTime

    fn datetime_from(vm, _t, a) {
        let d = to_datetime(vm, &arg(a, 0), &arg(a, 1))?;
        new(vm, Slot::DateTime(d))
    }

    fn datetime_compare(vm, _t, a) {
        let x = to_datetime(vm, &arg(a, 0), &Value::Undefined)?;
        compare_result(x, to_datetime(vm, &arg(a, 1), &Value::Undefined)?)
    }

    fn datetime_equals(vm, t, a) {
        let d = this_datetime(vm, &t)?;
        bool_result(d == to_datetime(vm, &arg(a, 0), &Value::Undefined)?)
    }

    fn datetime_add(vm, t, a) {
        datetime_sum(vm, &t, a, false)
    }

    fn datetime_subtract(vm, t, a) {
        datetime_sum(vm, &t, a, true)
    }

    fn datetime_until(vm, t, a) {
        datetime_difference(vm, &t, a, false)
    }

    fn datetime_since(vm, t, a) {
        datetime_difference(vm, &t, a, true)
    }

    fn datetime_with(vm, t, a) {
        let d = this_datetime(vm, &t)?;
        let o = require_partial(vm, &arg(a, 0))?;
        let b = Bag::from_datetime(d).merge(prepare(vm, o, YEAR | MONTH | DAY | TIME, true)?);
        let reject = read_overflow(vm, &arg(a, 1))?;
        let d = datetime_from_fields(vm, &b, reject)?;
        new(vm, Slot::DateTime(d))
    }

    fn datetime_with_time(vm, t, a) {
        let d = this_datetime(vm, &t)?;
        let time = time_or_midnight(vm, &arg(a, 0))?;
        new(vm, Slot::DateTime(d.date.at(time)))
    }

    fn datetime_with_calendar(vm, t, a) {
        let d = this_datetime(vm, &t)?;
        to_calendar(vm, &arg(a, 0))?;
        new(vm, Slot::DateTime(d))
    }

    fn datetime_round(vm, t, a) {
        let d = this_datetime(vm, &t)?;
        let (unit, inc, mode) = round_options(vm, &arg(a, 0), true)?;
        check_unit_increment(vm, unit, inc)?;
        new(vm, Slot::DateTime(round_datetime(d, inc, unit, mode)))
    }

    fn datetime_to_date(vm, t, _a) {
        let d = this_datetime(vm, &t)?;
        new(vm, Slot::Date(d.date))
    }

    fn datetime_to_time(vm, t, _a) {
        let d = this_datetime(vm, &t)?;
        new(vm, Slot::Time(d.time))
    }

    fn datetime_to_zoned(vm, t, a) {
        let d = this_datetime(vm, &t)?;
        let tz = to_time_zone(vm, &arg(a, 0))?;
        let o = options_object(vm, &arg(a, 1))?;
        let dis = disambiguation_option(vm, o)?;
        let ns = tz.epoch_with(d, dis);
        let ns = ok(vm, ns)?;
        new(vm, Slot::Zoned(ns, tz))
    }

    fn datetime_to_string(vm, t, a) {
        let d = this_datetime(vm, &t)?;
        let o = options_object(vm, &arg(a, 0))?;
        let show = calendar_name(vm, o)?;
        let digits = fractional_digits(vm, o)?;
        let mode = rounding_mode(vm, o, Mode::Trunc)?;
        let smallest = unit_option(vm, o, "smallestUnit")?;
        let r = time_format(vm, smallest, digits, mode)?;
        let d = round_datetime(d, r.inc, r.unit, r.mode);
        if !d.in_limits() {
            return range_error(vm, "date-time out of range");
        }
        string(format::datetime(d, r.precision) + calendar_suffix(show))
    }

    fn datetime_to_json(vm, t, a) {
        datetime_to_string(vm, t, &locale_options(a), None)
    }

    // ------------------------------------------------------------------ PlainYearMonth

    fn ym_from(vm, _t, a) {
        let d = to_year_month(vm, &arg(a, 0), &arg(a, 1))?;
        new(vm, Slot::YearMonth(d))
    }

    fn ym_compare(vm, _t, a) {
        let x = to_year_month(vm, &arg(a, 0), &Value::Undefined)?;
        compare_result(x, to_year_month(vm, &arg(a, 1), &Value::Undefined)?)
    }

    fn ym_equals(vm, t, a) {
        let d = this_ym(vm, &t)?;
        bool_result(d == to_year_month(vm, &arg(a, 0), &Value::Undefined)?)
    }

    fn ym_add(vm, t, a) {
        ym_sum(vm, &t, a, false)
    }

    fn ym_subtract(vm, t, a) {
        ym_sum(vm, &t, a, true)
    }

    fn ym_until(vm, t, a) {
        ym_difference(vm, &t, a, false)
    }

    fn ym_since(vm, t, a) {
        ym_difference(vm, &t, a, true)
    }

    fn ym_with(vm, t, a) {
        let d = this_ym(vm, &t)?;
        let o = require_partial(vm, &arg(a, 0))?;
        let b = Bag::from_date(d).merge(prepare(vm, o, YEAR | MONTH, true)?);
        let reject = read_overflow(vm, &arg(a, 1))?;
        let d = year_month_from_fields(vm, &b, reject)?;
        new(vm, Slot::YearMonth(d))
    }

    fn ym_to_date(vm, t, a) {
        let d = this_ym(vm, &t)?;
        let v = arg(a, 0);
        let Value::Obj(o) = v else { return vm.type_error("expected an object") };
        let b = Bag { day: None, ..Bag::from_date(d) }.merge(prepare(vm, o, DAY, false)?);
        let d = date_from_fields(vm, &b, false)?;
        new(vm, Slot::Date(d))
    }

    fn ym_to_string(vm, t, a) {
        let d = this_ym(vm, &t)?;
        let o = options_object(vm, &arg(a, 0))?;
        let show = calendar_name(vm, o)?;
        // The reference day is shown only next to the calendar.
        let s = if show & 1 == 1 { format::date(d) } else { alloc::format!("{}-{:02}", format::year(d.y), d.m) };
        string(s + calendar_suffix(show))
    }

    fn ym_to_json(vm, t, a) {
        ym_to_string(vm, t, &locale_options(a), None)
    }

    // ------------------------------------------------------------------ PlainMonthDay

    fn md_from(vm, _t, a) {
        let d = to_month_day(vm, &arg(a, 0), &arg(a, 1))?;
        new(vm, Slot::MonthDay(d))
    }

    fn md_equals(vm, t, a) {
        let d = this_md(vm, &t)?;
        bool_result(d == to_month_day(vm, &arg(a, 0), &Value::Undefined)?)
    }

    fn md_with(vm, t, a) {
        let d = this_md(vm, &t)?;
        let o = require_partial(vm, &arg(a, 0))?;
        let b = Bag { year: None, ..Bag::from_date(d) }.merge(prepare(vm, o, YEAR | MONTH | DAY, true)?);
        let reject = read_overflow(vm, &arg(a, 1))?;
        let d = month_day_from_fields(vm, &b, reject)?;
        new(vm, Slot::MonthDay(d))
    }

    fn md_to_date(vm, t, a) {
        let d = this_md(vm, &t)?;
        let v = arg(a, 0);
        let Value::Obj(o) = v else { return vm.type_error("expected an object") };
        let b = Bag { year: None, ..Bag::from_date(d) }.merge(prepare(vm, o, YEAR, false)?);
        let d = date_from_fields(vm, &b, false)?;
        new(vm, Slot::Date(d))
    }

    fn md_to_string(vm, t, a) {
        let d = this_md(vm, &t)?;
        let o = options_object(vm, &arg(a, 0))?;
        let show = calendar_name(vm, o)?;
        let s = if show & 1 == 1 { format::date(d) } else { alloc::format!("{:02}-{:02}", d.m, d.d) };
        string(s + calendar_suffix(show))
    }

    fn md_to_json(vm, t, a) {
        md_to_string(vm, t, &locale_options(a), None)
    }

    // ------------------------------------------------------------------ Instant

    fn instant_from(vm, _t, a) {
        let n = to_instant(vm, &arg(a, 0))?;
        new(vm, Slot::Instant(n))
    }

    fn instant_from_ms(vm, _t, a) {
        let n = vm.to_number(&arg(a, 0))?;
        ms_to_instant(vm, n)
    }

    fn instant_from_ns(vm, _t, a) {
        let n = epoch_arg(vm, &arg(a, 0))?;
        new(vm, Slot::Instant(n))
    }

    fn instant_compare(vm, _t, a) {
        let x = to_instant(vm, &arg(a, 0))?;
        compare_result(x, to_instant(vm, &arg(a, 1))?)
    }

    fn instant_equals(vm, t, a) {
        let n = this_instant(vm, &t)?;
        bool_result(n == to_instant(vm, &arg(a, 0))?)
    }

    fn instant_add(vm, t, a) {
        instant_sum(vm, &t, a, false)
    }

    fn instant_subtract(vm, t, a) {
        instant_sum(vm, &t, a, true)
    }

    fn instant_until(vm, t, a) {
        instant_difference(vm, &t, a, false)
    }

    fn instant_since(vm, t, a) {
        instant_difference(vm, &t, a, true)
    }

    fn instant_round(vm, t, a) {
        let n = this_instant(vm, &t)?;
        let (unit, inc, mode) = round_options(vm, &arg(a, 0), false)?;
        check_increment(vm, inc, NS_DAY / unit.ns(), true)?;
        new(vm, Slot::Instant(round_as_if_positive(n, unit.ns() * inc, mode)))
    }

    fn instant_to_zoned(vm, t, a) {
        let n = this_instant(vm, &t)?;
        let tz = to_time_zone(vm, &arg(a, 0))?;
        new(vm, Slot::Zoned(n, tz))
    }

    fn instant_to_string(vm, t, a) {
        let n = this_instant(vm, &t)?;
        let o = options_object(vm, &arg(a, 0))?;
        let digits = fractional_digits(vm, o)?;
        let mode = rounding_mode(vm, o, Mode::Trunc)?;
        let smallest = unit_option(vm, o, "smallestUnit")?;
        let zone = option(vm, o, "timeZone")?;
        let r = time_format(vm, smallest, digits, mode)?;
        let tz = if zone.is_undefined() { None } else { Some(to_time_zone(vm, &zone)?) };
        let n = round_as_if_positive(n, r.unit.ns() * r.inc, r.mode);
        let s = format::datetime(tz.unwrap_or(Tz::Utc).local(n), r.precision);
        string(match tz {
            None => s + "Z",
            Some(tz) => s + &format::offset(tz.offset(n)),
        })
    }

    fn instant_to_json(vm, t, a) {
        instant_to_string(vm, t, &locale_options(a), None)
    }

    // ------------------------------------------------------------------ ZonedDateTime

    fn zoned_from(vm, _t, a) {
        let (n, tz) = to_zoned(vm, &arg(a, 0), &arg(a, 1))?;
        new(vm, Slot::Zoned(n, tz))
    }

    fn zoned_compare(vm, _t, a) {
        let x = to_zoned(vm, &arg(a, 0), &Value::Undefined)?.0;
        compare_result(x, to_zoned(vm, &arg(a, 1), &Value::Undefined)?.0)
    }

    fn zoned_equals(vm, t, a) {
        let x = this_zoned(vm, &t)?;
        bool_result(x == to_zoned(vm, &arg(a, 0), &Value::Undefined)?)
    }

    fn zoned_add(vm, t, a) {
        zoned_sum(vm, &t, a, false)
    }

    fn zoned_subtract(vm, t, a) {
        zoned_sum(vm, &t, a, true)
    }

    fn zoned_until(vm, t, a) {
        zoned_difference(vm, &t, a, false)
    }

    fn zoned_since(vm, t, a) {
        zoned_difference(vm, &t, a, true)
    }

    fn zoned_with(vm, t, a) {
        let (n, tz) = this_zoned(vm, &t)?;
        let o = require_partial(vm, &arg(a, 0))?;
        let mut b = Bag::from_datetime(tz.local(n));
        b.offset = Some(Offset { ns: tz.offset(n), seconds: false });
        let b = b.merge(prepare(vm, o, YEAR | MONTH | DAY | TIME | OFFSET, true)?);
        let o = options_object(vm, &arg(a, 1))?;
        let dis = disambiguation_option(vm, o)?;
        let opt = offset_option(vm, o, OffsetOption::Prefer)?;
        let reject = overflow_option(vm, o)?;
        let dt = datetime_from_fields(vm, &b, reject)?;
        let n = interpret_offset(dt.date, Some(dt.time), bag_offset(&b), tz, dis, opt);
        let n = ok(vm, n)?;
        new(vm, Slot::Zoned(n, tz))
    }

    fn zoned_with_time(vm, t, a) {
        let (n, tz) = this_zoned(vm, &t)?;
        let d = tz.local(n).date;
        let v = arg(a, 0);
        let n = if v.is_undefined() { tz.start_of_day(d) } else { tz.epoch_ns(d.at(to_time(vm, &v, &Value::Undefined)?)) };
        let n = ok(vm, n)?;
        new(vm, Slot::Zoned(n, tz))
    }

    fn zoned_with_zone(vm, t, a) {
        let (n, _) = this_zoned(vm, &t)?;
        let tz = to_time_zone(vm, &arg(a, 0))?;
        new(vm, Slot::Zoned(n, tz))
    }

    fn zoned_with_calendar(vm, t, a) {
        let (n, tz) = this_zoned(vm, &t)?;
        to_calendar(vm, &arg(a, 0))?;
        new(vm, Slot::Zoned(n, tz))
    }

    fn zoned_round(vm, t, a) {
        let (n, tz) = this_zoned(vm, &t)?;
        let (unit, inc, mode) = round_options(vm, &arg(a, 0), true)?;
        check_unit_increment(vm, unit, inc)?;
        if unit == Unit::Nano && inc == 1 {
            return new(vm, Slot::Zoned(n, tz));
        }
        let dt = tz.local(n);
        let r = if unit == Unit::Day {
            // When the clocks go back over midnight, part of the day comes after the next one's first start: it counts
            // as the very end of the day.
            day_bounds(tz, dt.date).map(|(a, b)| a + round_to((n - a).min(b - a - 1), b - a, mode))
        } else {
            let r = round_datetime(dt, inc, unit, mode);
            interpret_offset(r.date, Some(r.time), OffsetSource::Given(tz.offset(n), false), tz, Disambiguation::Compatible, OffsetOption::Prefer)
        };
        let n = ok(vm, r)?;
        new(vm, Slot::Zoned(n, tz))
    }

    fn zoned_start_of_day(vm, t, _a) {
        let (n, tz) = this_zoned(vm, &t)?;
        let n = tz.start_of_day(tz.local(n).date);
        let n = ok(vm, n)?;
        new(vm, Slot::Zoned(n, tz))
    }

    fn zoned_transition(vm, t, a) {
        let (n, tz) = this_zoned(vm, &t)?;
        let o = options_or_string(vm, &arg(a, 0), "direction")?;
        match string_option(vm, o, "direction", &["next", "previous"])? {
            Some(i) => match tz.transition(n, i == 0) {
                Some(at) => new(vm, Slot::Zoned(at, tz)),
                None => Ok(Value::Null),
            },
            None => range_error(vm, "direction is required"),
        }
    }

    fn zoned_to_instant(vm, t, _a) {
        let (n, _) = this_zoned(vm, &t)?;
        new(vm, Slot::Instant(n))
    }

    fn zoned_to_date(vm, t, _a) {
        let (n, tz) = this_zoned(vm, &t)?;
        new(vm, Slot::Date(tz.local(n).date))
    }

    fn zoned_to_time(vm, t, _a) {
        let (n, tz) = this_zoned(vm, &t)?;
        new(vm, Slot::Time(tz.local(n).time))
    }

    fn zoned_to_datetime(vm, t, _a) {
        let (n, tz) = this_zoned(vm, &t)?;
        new(vm, Slot::DateTime(tz.local(n)))
    }

    fn zoned_to_string(vm, t, a) {
        let (n, tz) = this_zoned(vm, &t)?;
        let o = options_object(vm, &arg(a, 0))?;
        let show = calendar_name(vm, o)?;
        let digits = fractional_digits(vm, o)?;
        let hide_offset = string_option(vm, o, "offset", &["auto", "never"])? == Some(1);
        let mode = rounding_mode(vm, o, Mode::Trunc)?;
        let smallest = unit_option(vm, o, "smallestUnit")?;
        let show_zone = string_option(vm, o, "timeZoneName", &["auto", "never", "critical"])?;
        let r = time_format(vm, smallest, digits, mode)?;
        let n = round_as_if_positive(n, r.unit.ns() * r.inc, r.mode);
        let mut s = format::datetime(tz.local(n), r.precision);
        if !hide_offset {
            s.push_str(&format::offset(tz.offset(n)));
        }
        match show_zone {
            Some(1) => {}
            k => s.push_str(&alloc::format!("[{}{}]", if k == Some(2) { "!" } else { "" }, format::zone(tz))),
        }
        string(s + calendar_suffix(show))
    }

    fn zoned_to_json(vm, t, a) {
        zoned_to_string(vm, t, &locale_options(a), None)
    }

    // ------------------------------------------------------------------ Now

    fn now_zone_id(vm, _t, _a) {
        string(format::zone(system_time_zone(vm)))
    }

    fn now_instant(vm, _t, _a) {
        let n = system_now(vm);
        new(vm, Slot::Instant(n))
    }

    fn now_date(vm, _t, a) {
        let (n, tz) = now_in(vm, a)?;
        new(vm, Slot::Date(tz.local(n).date))
    }

    fn now_time(vm, _t, a) {
        let (n, tz) = now_in(vm, a)?;
        new(vm, Slot::Time(tz.local(n).time))
    }

    fn now_datetime(vm, _t, a) {
        let (n, tz) = now_in(vm, a)?;
        new(vm, Slot::DateTime(tz.local(n)))
    }

    fn now_zoned(vm, _t, a) {
        let (n, tz) = now_in(vm, a)?;
        new(vm, Slot::Zoned(n, tz))
    }
}

fn now_in(vm: &mut Vm, a: &[Value]) -> Res<(i128, Tz)> {
    let v = arg(a, 0);
    let tz = if v.is_undefined() { system_time_zone(vm) } else { to_time_zone(vm, &v)? };
    Ok((system_now(vm), tz))
}

// ---------------------------------------------------------------------- add / subtract

fn duration_sum(vm: &mut Vm, t: &Value, a: &[Value], subtract: bool) -> Res<Value> {
    let f = this_duration(vm, t)?;
    let g = signed_duration(vm, &arg(a, 0), subtract)?;
    let largest = largest_unit(&f).larger(largest_unit(&g));
    if largest.is_calendar() {
        return range_error(vm, "years, months and weeks cannot be added without a starting point");
    }
    let time = check_time(internal_24h(&f).time + internal_24h(&g).time);
    let time = ok(vm, time)?;
    duration_result(vm, Dur { date: DateDur::default(), time }, largest, false)
}

fn date_sum(vm: &mut Vm, t: &Value, a: &[Value], subtract: bool) -> Res<Value> {
    let d = this_date(vm, t)?;
    let f = signed_duration(vm, &arg(a, 0), subtract)?;
    let reject = read_overflow(vm, &arg(a, 1))?;
    let d = date_add(d, date_only(&f), reject);
    let d = ok(vm, d)?;
    new(vm, Slot::Date(d))
}

fn time_sum(vm: &mut Vm, t: &Value, a: &[Value], subtract: bool) -> Res<Value> {
    let x = this_time(vm, t)?;
    let f = signed_duration(vm, &arg(a, 0), subtract)?;
    new(vm, Slot::Time(Time::balance(x.ns() + internal(&f).time).1))
}

/// A wall-clock time plus a duration (days of 24 hours).
fn datetime_plus(d: DateTime, f: &Fields, reject: bool) -> R<DateTime> {
    let i = internal_24h(f);
    let (days, time) = Time::balance(d.time.ns() + i.time);
    Ok(date_add(d.date, DateDur { d: days, ..i.date }, reject)?.at(time))
}

/// Where a duration relative to a plain date ends.
fn plain_target(f: &Fields, p: Date) -> R<DateTime> {
    datetime_plus(p.at(MIDNIGHT), f, false)
}

fn datetime_sum(vm: &mut Vm, t: &Value, a: &[Value], subtract: bool) -> Res<Value> {
    let d = this_datetime(vm, t)?;
    let f = signed_duration(vm, &arg(a, 0), subtract)?;
    let reject = read_overflow(vm, &arg(a, 1))?;
    let d = datetime_plus(d, &f, reject);
    let d = ok(vm, d)?;
    new(vm, Slot::DateTime(d))
}

fn ym_sum(vm: &mut Vm, t: &Value, a: &[Value], subtract: bool) -> Res<Value> {
    let d = this_ym(vm, t)?;
    let f = signed_duration(vm, &arg(a, 0), subtract)?;
    let reject = read_overflow(vm, &arg(a, 1))?;
    if f[2..].iter().any(|v| *v != 0.0) {
        return range_error(vm, "only years and months can be added to a PlainYearMonth");
    }
    let first = Date { d: 1, ..d };
    if !first.in_limits() {
        return range_error(vm, "year-month out of range");
    }
    let d = date_add(first, date_only(&f), reject);
    let d = ok(vm, d)?;
    new(vm, Slot::YearMonth(d))
}

fn instant_sum(vm: &mut Vm, t: &Value, a: &[Value], subtract: bool) -> Res<Value> {
    let n = this_instant(vm, t)?;
    let f = signed_duration(vm, &arg(a, 0), subtract)?;
    if largest_unit(&f).is_date() {
        return range_error(vm, "days and larger units cannot be added to an Instant");
    }
    let n = add_instant(n, internal(&f).time);
    let n = ok(vm, n)?;
    new(vm, Slot::Instant(n))
}

fn zoned_sum(vm: &mut Vm, t: &Value, a: &[Value], subtract: bool) -> Res<Value> {
    let (n, tz) = this_zoned(vm, t)?;
    let f = signed_duration(vm, &arg(a, 0), subtract)?;
    let reject = read_overflow(vm, &arg(a, 1))?;
    let n = add_zoned(n, tz, internal(&f), reject);
    let n = ok(vm, n)?;
    new(vm, Slot::Zoned(n, tz))
}

// ---------------------------------------------------------------------- until / since

fn date_difference(vm: &mut Vm, t: &Value, a: &[Value], since: bool) -> Res<Value> {
    let d = this_date(vm, t)?;
    let e = to_date(vm, &arg(a, 0), &Value::Undefined)?;
    let o = options_object(vm, &arg(a, 1))?;
    let r = difference_settings(vm, since, o, Group::Date, &[], Unit::Day, Unit::Day)?;
    calendar_difference(vm, d, e, r, since)
}

/// The rounded difference of two dates in calendar units and days.
fn calendar_difference(vm: &mut Vm, d: Date, e: Date, r: Rounding, since: bool) -> Res<Value> {
    if d == e {
        return new(vm, Slot::Duration([0.0; 10]));
    }
    let mut x = Dur { date: date_until(d, e, r.largest), time: 0 };
    if r.smallest != Unit::Day || r.inc != 1 {
        let (dt, end) = (d.at(MIDNIGHT), e.at(MIDNIGHT).ns());
        let y = round_relative(x, end, &Origin { dt, ns: dt.ns(), tz: None }, &r);
        x = ok(vm, y)?;
    }
    duration_result(vm, x, Unit::Day, since)
}

fn ym_difference(vm: &mut Vm, t: &Value, a: &[Value], since: bool) -> Res<Value> {
    let d = this_ym(vm, t)?;
    let e = to_year_month(vm, &arg(a, 0), &Value::Undefined)?;
    let o = options_object(vm, &arg(a, 1))?;
    let r = difference_settings(vm, since, o, Group::Date, &[Unit::Week, Unit::Day], Unit::Month, Unit::Year)?;
    if d == e {
        return new(vm, Slot::Duration([0.0; 10]));
    }
    let (d, e) = (Date { d: 1, ..d }, Date { d: 1, ..e });
    if !d.in_limits() || !e.in_limits() {
        return range_error(vm, "year-month out of range");
    }
    if r.smallest == Unit::Month && r.inc == 1 {
        let x = Dur { date: date_until(d, e, r.largest), time: 0 };
        return duration_result(vm, x, Unit::Day, since);
    }
    calendar_difference(vm, d, e, r, since)
}

fn time_difference(vm: &mut Vm, t: &Value, a: &[Value], since: bool) -> Res<Value> {
    let x = this_time(vm, t)?;
    let y = to_time(vm, &arg(a, 0), &Value::Undefined)?;
    let o = options_object(vm, &arg(a, 1))?;
    let r = difference_settings(vm, since, o, Group::Time, &[], Unit::Nano, Unit::Hour)?;
    exact_difference(vm, y.ns() - x.ns(), r, since)
}

/// A rounded difference made only of time.
fn exact_difference(vm: &mut Vm, ns: i128, r: Rounding, since: bool) -> Res<Value> {
    let time = round_time(ns, r.inc, r.smallest, r.mode);
    let time = ok(vm, time)?;
    duration_result(vm, Dur { date: DateDur::default(), time }, r.largest, since)
}

fn datetime_difference(vm: &mut Vm, t: &Value, a: &[Value], since: bool) -> Res<Value> {
    let d = this_datetime(vm, t)?;
    let e = to_datetime(vm, &arg(a, 0), &Value::Undefined)?;
    let o = options_object(vm, &arg(a, 1))?;
    let r = difference_settings(vm, since, o, Group::DateTime, &[], Unit::Nano, Unit::Day)?;
    let x = diff_plain_rounded(d, e, &r);
    let x = ok(vm, x)?;
    duration_result(vm, x, r.largest, since)
}

fn instant_difference(vm: &mut Vm, t: &Value, a: &[Value], since: bool) -> Res<Value> {
    let x = this_instant(vm, t)?;
    let y = to_instant(vm, &arg(a, 0))?;
    let o = options_object(vm, &arg(a, 1))?;
    let r = difference_settings(vm, since, o, Group::Time, &[], Unit::Nano, Unit::Second)?;
    exact_difference(vm, y - x, r, since)
}

fn zoned_difference(vm: &mut Vm, t: &Value, a: &[Value], since: bool) -> Res<Value> {
    let (x, tz) = this_zoned(vm, t)?;
    let (y, tz2) = to_zoned(vm, &arg(a, 0), &Value::Undefined)?;
    let o = options_object(vm, &arg(a, 1))?;
    let r = difference_settings(vm, since, o, Group::DateTime, &[], Unit::Nano, Unit::Hour)?;
    if !r.largest.is_date() {
        return exact_difference(vm, y - x, r, since);
    }
    if tz != tz2 {
        return range_error(vm, "the time zones differ");
    }
    if x == y {
        return new(vm, Slot::Duration([0.0; 10]));
    }
    let d = diff_zoned_rounded(x, y, tz, &r);
    let d = ok(vm, d)?;
    duration_result(vm, d, Unit::Hour, since)
}

/// An Instant from a whole number of milliseconds.
fn ms_to_instant(vm: &mut Vm, n: f64) -> Res<Value> {
    if !n.is_finite() || n != crate::math::FloatExt::trunc(n) || n.abs() > 8.64e15 {
        return range_error(vm, "invalid epoch milliseconds");
    }
    new(vm, Slot::Instant(n as i128 * 1_000_000))
}

/// Date.prototype.toTemporalInstant.
pub fn date_to_instant(vm: &mut Vm, t: Value, _a: &[Value], _nt: Option<ObjId>) -> Res<Value> {
    if let Value::Obj(o) = t {
        if let Kind::Date(v) = vm.obj(o).kind {
            return ms_to_instant(vm, v);
        }
    }
    vm.type_error("this is not a Date object.")
}

// ---------------------------------------------------------------------- setup

fn define(vm: &mut Vm, o: ObjId, k: PropKey, p: Prop) {
    if let Some(obj) = vm.obj_mut(o) {
        obj.props.insert(k, p);
    }
}

fn tag(vm: &mut Vm, o: ObjId, s: &str) {
    let k = vm.wk.to_string_tag;
    define(vm, o, PropKey::Sym(k), Prop::data(Value::str(s), false, false, true));
}

fn getter(vm: &mut Vm, proto: ObjId, name: &str, f: NativeFn, data: usize) {
    let g = vm.make_native(&alloc::format!("get {name}"), 0, f, false);
    if let Some(Object { kind: Kind::Native { data: d, .. }, .. }) = vm.obj_mut(g) {
        *d = Value::Num(data as f64);
    }
    let k = vm.atom_key(name);
    define(vm, proto, k, Prop { slot: crate::object::Slot::Accessor { get: Some(g), set: None }, writable: false, enumerable: false, configurable: true });
}

type Methods<'a> = &'a [(&'static str, u32, NativeFn)];

/// One Temporal class: constructor, prototype, statics, methods (the getters come from GETTERS).
fn class(vm: &mut Vm, ns: ObjId, k: usize, len: u32, f: NativeFn, statics: Methods, methods: Methods, getters: &[usize]) {
    use crate::builtins::method;
    let op = vm.intr.object_proto;
    let p = vm.new_object(op);
    vm.intr.temporal_protos.push(Some(p));
    let c = vm.make_native(NAMES[k], len, f, true);
    define(vm, c, PropKey::from_str("prototype"), Prop::data(Value::Obj(p), false, false, false));
    define(vm, p, PropKey::from_str("constructor"), Prop::data(Value::Obj(c), true, false, true));
    tag(vm, p, &alloc::format!("Temporal.{}", NAMES[k]));
    for i in getters {
        getter(vm, p, GETTERS[*i], get_field, k * 32 + i);
    }
    for (n, l, f) in statics {
        method(vm, c, n, *l, *f);
    }
    for (n, l, f) in methods {
        method(vm, p, n, *l, *f);
    }
    method(vm, p, "valueOf", 0, value_of);
    define(vm, ns, PropKey::from_str(NAMES[k]), Prop::data(Value::Obj(c), true, false, true));
}

pub fn setup(vm: &mut Vm) {
    use crate::builtins::method;
    let op = vm.intr.object_proto;
    let ns = vm.new_object(op);
    tag(vm, ns, "Temporal");
    let g = vm.global;
    define(vm, g, PropKey::from_str("Temporal"), Prop::data(Value::Obj(ns), true, false, true));
    vm.intr.temporal_protos.clear();
    let range = |a: usize, b: usize| (a..b).collect::<alloc::vec::Vec<_>>();

    class(vm, ns, 0, 0, construct_duration, &[("from", 1, duration_from), ("compare", 2, duration_compare)], &[
        ("with", 1, duration_with), ("negated", 0, duration_negated), ("abs", 0, duration_abs), ("add", 1, duration_add),
        ("subtract", 1, duration_subtract), ("round", 1, duration_round), ("total", 1, duration_total), ("toString", 0, duration_to_string),
        ("toJSON", 0, duration_to_json), ("toLocaleString", 0, duration_to_json),
    ], &[]);
    if let Some(Some(p)) = vm.intr.temporal_protos.first().copied() {
        for (i, n) in DURATION_GETTERS.iter().enumerate() {
            getter(vm, p, n, get_duration_field, i);
        }
    }
    class(vm, ns, 1, 3, construct_date, &[("from", 1, date_from), ("compare", 2, date_compare)], &[
        ("toPlainYearMonth", 0, date_to_ym), ("toPlainMonthDay", 0, date_to_md), ("add", 1, date_add_m), ("subtract", 1, date_subtract),
        ("with", 1, date_with), ("withCalendar", 1, date_with_calendar), ("until", 1, date_until_m), ("since", 1, date_since),
        ("equals", 1, date_equals), ("toPlainDateTime", 0, date_to_datetime), ("toZonedDateTime", 1, date_to_zoned), ("toString", 0, date_to_string),
        ("toLocaleString", 0, date_to_json), ("toJSON", 0, date_to_json),
    ], &range(0, 16));
    class(vm, ns, 2, 0, construct_time, &[("from", 1, time_from), ("compare", 2, time_compare)], &[
        ("add", 1, time_add), ("subtract", 1, time_subtract), ("with", 1, time_with), ("until", 1, time_until), ("since", 1, time_since),
        ("round", 1, time_round), ("equals", 1, time_equals), ("toString", 0, time_to_string), ("toLocaleString", 0, time_to_json),
        ("toJSON", 0, time_to_json),
    ], &range(16, 22));
    class(vm, ns, 3, 3, construct_datetime, &[("from", 1, datetime_from), ("compare", 2, datetime_compare)], &[
        ("with", 1, datetime_with), ("withPlainTime", 0, datetime_with_time), ("withCalendar", 1, datetime_with_calendar), ("add", 1, datetime_add),
        ("subtract", 1, datetime_subtract), ("until", 1, datetime_until), ("since", 1, datetime_since), ("round", 1, datetime_round),
        ("equals", 1, datetime_equals), ("toString", 0, datetime_to_string), ("toLocaleString", 0, datetime_to_json), ("toJSON", 0, datetime_to_json),
        ("toZonedDateTime", 1, datetime_to_zoned), ("toPlainDate", 0, datetime_to_date), ("toPlainTime", 0, datetime_to_time),
    ], &range(0, 22));
    class(vm, ns, 4, 2, construct_ym, &[("from", 1, ym_from), ("compare", 2, ym_compare)], &[
        ("with", 1, ym_with), ("add", 1, ym_add), ("subtract", 1, ym_subtract), ("until", 1, ym_until), ("since", 1, ym_since),
        ("equals", 1, ym_equals), ("toString", 0, ym_to_string), ("toLocaleString", 0, ym_to_json), ("toJSON", 0, ym_to_json),
        ("toPlainDate", 1, ym_to_date),
    ], &[0, 1, 2, 3, 4, 5, 12, 13, 14, 15]);
    class(vm, ns, 5, 2, construct_md, &[("from", 1, md_from)], &[
        ("with", 1, md_with), ("equals", 1, md_equals), ("toString", 0, md_to_string), ("toLocaleString", 0, md_to_json),
        ("toJSON", 0, md_to_json), ("toPlainDate", 1, md_to_date),
    ], &[0, 5, 6]);
    class(vm, ns, 6, 1, construct_instant, &[
        ("from", 1, instant_from), ("fromEpochMilliseconds", 1, instant_from_ms), ("fromEpochNanoseconds", 1, instant_from_ns), ("compare", 2, instant_compare),
    ], &[
        ("add", 1, instant_add), ("subtract", 1, instant_subtract), ("until", 1, instant_until), ("since", 1, instant_since), ("round", 1, instant_round),
        ("equals", 1, instant_equals), ("toString", 0, instant_to_string), ("toLocaleString", 0, instant_to_json), ("toJSON", 0, instant_to_json),
        ("toZonedDateTimeISO", 1, instant_to_zoned),
    ], &[23, 24]);
    class(vm, ns, 7, 2, construct_zoned, &[("from", 1, zoned_from), ("compare", 2, zoned_compare)], &[
        ("with", 1, zoned_with), ("withPlainTime", 0, zoned_with_time), ("withTimeZone", 1, zoned_with_zone), ("withCalendar", 1, zoned_with_calendar),
        ("add", 1, zoned_add), ("subtract", 1, zoned_subtract), ("until", 1, zoned_until), ("since", 1, zoned_since), ("round", 1, zoned_round),
        ("equals", 1, zoned_equals), ("toString", 0, zoned_to_string), ("toLocaleString", 0, zoned_to_json), ("toJSON", 0, zoned_to_json),
        ("startOfDay", 0, zoned_start_of_day), ("getTimeZoneTransition", 1, zoned_transition), ("toInstant", 0, zoned_to_instant),
        ("toPlainDate", 0, zoned_to_date), ("toPlainTime", 0, zoned_to_time), ("toPlainDateTime", 0, zoned_to_datetime),
    ], &range(0, 28));

    let now = vm.new_object(op);
    tag(vm, now, "Temporal.Now");
    for (n, f) in [
        ("timeZoneId", now_zone_id as NativeFn), ("instant", now_instant), ("plainDateTimeISO", now_datetime), ("zonedDateTimeISO", now_zoned),
        ("plainDateISO", now_date), ("plainTimeISO", now_time),
    ] {
        method(vm, now, n, 0, f);
    }
    define(vm, ns, PropKey::from_str("Now"), Prop::data(Value::Obj(now), true, false, true));
}
