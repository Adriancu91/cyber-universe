//! The Temporal objects (TC39 Temporal, as test262 measures it), iso8601 calendar only; time zones: UTC,
//! fixed offsets and the IANA names (`zones`, with the generated tables of `tzdata`). `core` = arithmetic, `parse` = the string grammar, this file = slots, conversions
//! from JavaScript values and options, `objects` = the constructors and prototypes.

mod core;
mod format;
mod objects;
mod parse;
mod tzdata;
mod zones;

pub use objects::{date_to_instant, setup};
pub use tzdata::VERSION as TZDATA_VERSION;

use crate::object::*;
use crate::value::*;
use crate::vm::{Res, Vm};
use alloc::boxed::Box;
use core::*;
pub use core::Tz;
use parse::{Goal, Offset, Parsed};

/// The internal slots of a Temporal object.
#[derive(Clone, Copy, Debug)]
pub enum Slot {
    Duration(Fields),
    Date(Date),
    Time(Time),
    DateTime(DateTime),
    YearMonth(Date),
    MonthDay(Date),
    Instant(i128),
    Zoned(i128, Tz),
}

impl Slot {
    /// The class's index in `Intrinsics::temporal_protos` and in `NAMES`.
    fn class(&self) -> usize {
        match self {
            Slot::Duration(_) => 0,
            Slot::Date(_) => 1,
            Slot::Time(_) => 2,
            Slot::DateTime(_) => 3,
            Slot::YearMonth(_) => 4,
            Slot::MonthDay(_) => 5,
            Slot::Instant(_) => 6,
            Slot::Zoned(..) => 7,
        }
    }
    fn has_calendar(&self) -> bool {
        !matches!(self, Slot::Duration(_) | Slot::Time(_) | Slot::Instant(_))
    }
}

const NAMES: [&str; 8] = ["Duration", "PlainDate", "PlainTime", "PlainDateTime", "PlainYearMonth", "PlainMonthDay", "Instant", "ZonedDateTime"];

/// A RangeError out of a failed computation.
fn ok<T>(vm: &mut Vm, r: R<T>) -> Res<T> {
    match r {
        Ok(v) => Ok(v),
        Err(Range(m)) => vm.throw("RangeError", m),
    }
}

fn range_error<T>(vm: &mut Vm, m: &str) -> Res<T> {
    vm.throw("RangeError", m)
}

fn arg(a: &[Value], i: usize) -> Value {
    a.get(i).cloned().unwrap_or(Value::Undefined)
}

fn slot(vm: &Vm, v: &Value) -> Option<Slot> {
    match v {
        Value::Obj(o) => match &vm.obj(*o).kind {
            Kind::Temporal(s) => Some(**s),
            _ => None,
        },
        _ => None,
    }
}

/// CreateTemporalX: checks the range, then makes the object (`nt` = NewTarget of a constructor call).
fn create(vm: &mut Vm, s: Slot, nt: Option<ObjId>) -> Res<Value> {
    let fits = match &s {
        Slot::Duration(f) => valid_fields(f),
        Slot::Date(d) | Slot::MonthDay(d) => d.in_limits(),
        Slot::Time(_) => true,
        Slot::DateTime(d) => d.in_limits(),
        Slot::YearMonth(d) => year_month_in_limits(d.y, d.m),
        Slot::Instant(n) | Slot::Zoned(n, _) => valid_instant(*n),
    };
    if !fits {
        return range_error(vm, "Temporal value out of range");
    }
    let default = vm.intr.temporal_protos.get(s.class()).copied().flatten();
    let proto = match nt {
        Some(nt) => vm.proto_from_ctor(nt, default)?,
        None => default,
    };
    Ok(Value::Obj(vm.alloc(Object::new(proto, Kind::Temporal(Box::new(s))))))
}

// ---------------------------------------------------------------------- numbers and strings

/// ToIntegerWithTruncation.
fn to_int_trunc(vm: &mut Vm, v: &Value) -> Res<i64> {
    let n = vm.to_number(v)?;
    if !n.is_finite() {
        return range_error(vm, "expected a finite number");
    }
    Ok(clamp_int(n))
}

/// ToPositiveIntegerWithTruncation.
fn to_positive_int(vm: &mut Vm, v: &Value) -> Res<i64> {
    let n = to_int_trunc(vm, v)?;
    if n <= 0 { range_error(vm, "expected a positive integer") } else { Ok(n) }
}

/// ToIntegerIfIntegral.
fn to_integral(vm: &mut Vm, v: &Value) -> Res<f64> {
    let n = vm.to_number(v)?;
    if !n.is_finite() || n != crate::math::FloatExt::trunc(n) {
        return range_error(vm, "duration fields must be integers");
    }
    Ok(n + 0.0)
}

/// A string, without converting other primitives.
fn require_string(vm: &mut Vm, v: &Value, what: &str) -> Res<alloc::string::String> {
    match v {
        // A lone surrogate turns into U+FFFD, which no grammar accepts.
        Value::Str(s) => Ok(s.to_rust()),
        _ => vm.type_error(&alloc::format!("{what} must be a string")),
    }
}

// ---------------------------------------------------------------------- calendars and time zones

/// CanonicalizeCalendar: only iso8601 exists.
fn canonicalize_calendar(vm: &mut Vm, id: &str) -> Res<()> {
    if id.eq_ignore_ascii_case("iso8601") { Ok(()) } else { range_error(vm, "unknown calendar") }
}

/// The calendar argument of a constructor.
fn ctor_calendar(vm: &mut Vm, v: &Value) -> Res<()> {
    if v.is_undefined() {
        return Ok(());
    }
    let s = require_string(vm, v, "calendar")?;
    canonicalize_calendar(vm, &s)
}

/// ToTemporalCalendarIdentifier.
fn to_calendar(vm: &mut Vm, v: &Value) -> Res<()> {
    if slot(vm, v).is_some_and(|s| s.has_calendar()) {
        return Ok(());
    }
    let s = require_string(vm, v, "calendar")?;
    const GOALS: [Goal; 6] = [Goal::DateTime, Goal::Zoned, Goal::Instant, Goal::Time, Goal::MonthDay, Goal::YearMonth];
    match GOALS.iter().find_map(|g| parse::iso(&s, *g)) {
        Some(p) => string_calendar(vm, &p),
        None => canonicalize_calendar(vm, &s),
    }
}

/// The calendar annotation of a parsed string.
fn string_calendar(vm: &mut Vm, p: &Parsed) -> Res<()> {
    match &p.calendar {
        Some(c) => canonicalize_calendar(vm, c),
        None => Ok(()),
    }
}

/// GetTemporalCalendarIdentifierWithISODefault.
fn item_calendar(vm: &mut Vm, o: ObjId) -> Res<()> {
    if slot(vm, &Value::Obj(o)).is_some_and(|s| s.has_calendar()) {
        return Ok(());
    }
    let c = vm.get(o, &vm.key("calendar"))?;
    if c.is_undefined() { Ok(()) } else { to_calendar(vm, &c) }
}

fn zone_by_name(vm: &mut Vm, s: &str) -> Res<Tz> {
    match parse::time_zone(s) {
        Some(Ok(tz)) => Ok(tz),
        _ => range_error(vm, "unknown time zone"),
    }
}

/// ToTemporalTimeZoneIdentifier.
fn to_time_zone(vm: &mut Vm, v: &Value) -> Res<Tz> {
    if let Some(Slot::Zoned(_, tz)) = slot(vm, v) {
        return Ok(tz);
    }
    let s = require_string(vm, v, "time zone")?;
    if parse::time_zone(&s).is_some() {
        return zone_by_name(vm, &s);
    }
    const GOALS: [Goal; 6] = [Goal::Zoned, Goal::Instant, Goal::DateTime, Goal::Time, Goal::MonthDay, Goal::YearMonth];
    match GOALS.iter().find_map(|g| parse::iso(&s, *g)) {
        Some(Parsed { tz: Some(a), .. }) => zone_by_name(vm, &a),
        Some(Parsed { z: true, .. }) => Ok(Tz::Utc),
        Some(Parsed { offset: Some((text, _)), .. }) => zone_by_name(vm, &text),
        _ => range_error(vm, "invalid time zone"),
    }
}

/// SystemTimeZoneIdentifier: the host's zone by name, else its current offset.
fn system_time_zone(vm: &mut Vm) -> Tz {
    if let Some(tz) = named_local(vm) {
        return tz;
    }
    let now = vm.host.now_ms();
    let m = (vm.host.local_tz_offset_ms(now) / 60_000.0).clamp(-1439.0, 1439.0);
    if (m as i32) == 0 { Tz::Utc } else { Tz::Offset(m as i32) }
}

/// The host's time zone when it has a name (`Host::time_zone`), looked up once.
fn named_local(vm: &mut Vm) -> Option<Tz> {
    if vm.local_zone.is_none() {
        let tz = vm.host.time_zone().and_then(|n| Tz::by_name(&n));
        vm.local_zone = Some(tz);
    }
    vm.local_zone.flatten()
}

/// The offset of local time (ms) at a UTC time, for `Date`.
pub fn local_offset_ms(vm: &mut Vm, utc: f64) -> Option<f64> {
    let tz = named_local(vm)?;
    utc.is_finite().then(|| (tz.offset(utc as i128 * 1_000_000) / 1_000_000) as f64)
}

/// The UTC time (ms) of a local time, for `Date`: the first of two, and across a jump the offset before it.
pub fn local_to_utc_ms(vm: &mut Vm, local: f64) -> Option<f64> {
    let tz = named_local(vm)?;
    let whole = local as i64;
    if whole.unsigned_abs() > 8_640_000_000_000_000 {
        return None;
    }
    let ns = tz.epoch_ns(DateTime::from_ns(whole as i128 * 1_000_000)).ok()?;
    Some(ns.div_euclid(1_000_000) as f64)
}

fn system_now(vm: &mut Vm) -> i128 {
    let ms = vm.host.now_ms();
    ((ms * 1000.0) as i128 * 1000).clamp(-NS_MAX_INSTANT, NS_MAX_INSTANT)
}

// ---------------------------------------------------------------------- options

type Opts = Option<ObjId>;

/// GetOptionsObject; None = undefined.
fn options_object(vm: &mut Vm, v: &Value) -> Res<Opts> {
    match v {
        Value::Undefined => Ok(None),
        Value::Obj(o) => Ok(Some(*o)),
        _ => vm.type_error("options must be an object"),
    }
}

/// A required options argument that may also be the string shorthand for option `key`.
fn options_or_string(vm: &mut Vm, v: &Value, key: &str) -> Res<Opts> {
    match v {
        Value::Undefined => vm.type_error("missing options argument"),
        Value::Str(_) => {
            let o = vm.new_object(None);
            vm.create_data(o, PropKey::from_str(key), v.clone())?;
            Ok(Some(o))
        }
        _ => options_object(vm, v),
    }
}

fn option(vm: &mut Vm, o: Opts, name: &str) -> Res<Value> {
    match o {
        Some(o) => vm.get(o, &PropKey::from_str(name)),
        None => Ok(Value::Undefined),
    }
}

/// GetOption for strings: the index in `allowed`, None = undefined.
fn string_option(vm: &mut Vm, o: Opts, name: &str, allowed: &[&str]) -> Res<Option<usize>> {
    let v = option(vm, o, name)?;
    if v.is_undefined() {
        return Ok(None);
    }
    let s = vm.to_string(&v)?;
    match allowed.iter().position(|a| s.eq_str(a)) {
        Some(i) => Ok(Some(i)),
        None => range_error(vm, &alloc::format!("invalid value for option {name}")),
    }
}

/// GetTemporalOverflowOption: true = reject.
fn overflow_option(vm: &mut Vm, o: Opts) -> Res<bool> {
    Ok(string_option(vm, o, "overflow", &["constrain", "reject"])? == Some(1))
}

/// Options object + overflow.
fn read_overflow(vm: &mut Vm, options: &Value) -> Res<bool> {
    let o = options_object(vm, options)?;
    overflow_option(vm, o)
}

/// GetTemporalDisambiguationOption.
fn disambiguation_option(vm: &mut Vm, o: Opts) -> Res<Disambiguation> {
    use Disambiguation::*;
    let i = string_option(vm, o, "disambiguation", &["compatible", "earlier", "later", "reject"])?;
    Ok(i.map_or(Compatible, |i| [Compatible, Earlier, Later, Reject][i]))
}

#[derive(Clone, Copy, PartialEq)]
enum OffsetOption {
    Prefer,
    Use,
    Ignore,
    Reject,
}

fn offset_option(vm: &mut Vm, o: Opts, default: OffsetOption) -> Res<OffsetOption> {
    use OffsetOption::*;
    Ok(string_option(vm, o, "offset", &["prefer", "use", "ignore", "reject"])?.map_or(default, |i| [Prefer, Use, Ignore, Reject][i]))
}

fn rounding_mode(vm: &mut Vm, o: Opts, default: Mode) -> Res<Mode> {
    use Mode::*;
    const ALL: [Mode; 9] = [Ceil, Floor, Expand, Trunc, HalfCeil, HalfFloor, HalfExpand, HalfTrunc, HalfEven];
    let i = string_option(vm, o, "roundingMode", &["ceil", "floor", "expand", "trunc", "halfCeil", "halfFloor", "halfExpand", "halfTrunc", "halfEven"])?;
    Ok(i.map_or(default, |i| ALL[i]))
}

/// GetRoundingIncrementOption.
fn rounding_increment(vm: &mut Vm, o: Opts) -> Res<i128> {
    let v = option(vm, o, "roundingIncrement")?;
    if v.is_undefined() {
        return Ok(1);
    }
    let n = to_int_trunc(vm, &v)?;
    if !(1..=1_000_000_000).contains(&n) {
        return range_error(vm, "roundingIncrement out of range");
    }
    Ok(n as i128)
}

/// ValidateTemporalRoundingIncrement.
fn check_increment(vm: &mut Vm, inc: i128, dividend: i128, inclusive: bool) -> Res<()> {
    let max = if inclusive { dividend } else { (dividend - 1).max(1) };
    if inc > max || dividend % inc != 0 { range_error(vm, "invalid roundingIncrement") } else { Ok(()) }
}

#[derive(Clone, Copy, PartialEq)]
enum UnitOption {
    Unset,
    Auto,
    Is(Unit),
}

/// GetTemporalUnitValuedOption.
fn unit_option(vm: &mut Vm, o: Opts, name: &str) -> Res<UnitOption> {
    const ALL: [&str; 21] = [
        "year", "month", "week", "day", "hour", "minute", "second", "millisecond", "microsecond", "nanosecond", "years", "months", "weeks", "days",
        "hours", "minutes", "seconds", "milliseconds", "microseconds", "nanoseconds", "auto",
    ];
    Ok(match string_option(vm, o, name, &ALL)? {
        None => UnitOption::Unset,
        Some(20) => UnitOption::Auto,
        Some(i) => UnitOption::Is(UNITS[i % 10]),
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Date,
    Time,
    DateTime,
}

/// ValidateTemporalUnitValue: the unit or None for unset; `auto` (largestUnit only) also gives None.
fn check_unit(vm: &mut Vm, u: UnitOption, g: Group, auto: bool) -> Res<Option<Unit>> {
    match u {
        UnitOption::Unset => Ok(None),
        UnitOption::Auto if auto => Ok(None),
        UnitOption::Is(x) if g == Group::DateTime || (g == Group::Date) == x.is_date() => Ok(Some(x)),
        _ => range_error(vm, "unit not allowed here"),
    }
}

/// How many fractional second digits to print.
#[derive(Clone, Copy, PartialEq)]
enum Precision {
    Minute,
    Auto,
    Digits(usize),
}

/// GetTemporalFractionalSecondDigitsOption.
fn fractional_digits(vm: &mut Vm, o: Opts) -> Res<Precision> {
    let v = option(vm, o, "fractionalSecondDigits")?;
    match v {
        Value::Undefined => Ok(Precision::Auto),
        Value::Num(n) => {
            let f = crate::math::FloatExt::floor(n);
            if (0.0..=9.0).contains(&f) { Ok(Precision::Digits(f as usize)) } else { range_error(vm, "fractionalSecondDigits out of range") }
        }
        v => {
            let s = vm.to_string(&v)?;
            if s.eq_str("auto") { Ok(Precision::Auto) } else { range_error(vm, "invalid fractionalSecondDigits") }
        }
    }
}

/// ToSecondsStringPrecisionRecord: precision, unit and increment (smallest below hour).
fn seconds_precision(smallest: Option<Unit>, digits: Precision) -> (Precision, Unit, i128) {
    match (smallest, digits) {
        (Some(Unit::Minute), _) => (Precision::Minute, Unit::Minute, 1),
        (Some(Unit::Second), _) => (Precision::Digits(0), Unit::Second, 1),
        (Some(Unit::Milli), _) => (Precision::Digits(3), Unit::Milli, 1),
        (Some(Unit::Micro), _) => (Precision::Digits(6), Unit::Micro, 1),
        (Some(_), _) => (Precision::Digits(9), Unit::Nano, 1),
        (None, Precision::Digits(n)) => (digits, Unit::Nano, 10i128.pow(9 - n.min(9) as u32)),
        (None, _) => (Precision::Auto, Unit::Nano, 1),
    }
}

/// The rounding options of the toString methods of time-like objects, in reading order; `between` reads the
/// options that sort between fractionalSecondDigits and roundingMode.
struct TimeFormat {
    precision: Precision,
    unit: Unit,
    inc: i128,
    mode: Mode,
}

fn time_format(vm: &mut Vm, smallest: UnitOption, digits: Precision, mode: Mode) -> Res<TimeFormat> {
    let s = check_unit(vm, smallest, Group::Time, false)?;
    if s == Some(Unit::Hour) {
        return range_error(vm, "smallestUnit must not be hour");
    }
    let (precision, unit, inc) = seconds_precision(s, digits);
    Ok(TimeFormat { precision, unit, inc, mode })
}

/// GetDifferenceSettings; for `since` the mode comes back negated.
fn difference_settings(vm: &mut Vm, since: bool, o: Opts, g: Group, disallowed: &[Unit], fallback: Unit, default_largest: Unit) -> Res<Rounding> {
    let largest = unit_option(vm, o, "largestUnit")?;
    let inc = rounding_increment(vm, o)?;
    let mode = rounding_mode(vm, o, Mode::Trunc)?;
    let smallest = unit_option(vm, o, "smallestUnit")?;
    let largest = check_unit(vm, largest, g, true)?;
    let smallest = check_unit(vm, smallest, g, false)?.unwrap_or(fallback);
    if largest.is_some_and(|u| disallowed.contains(&u)) || disallowed.contains(&smallest) {
        return range_error(vm, "unit not allowed here");
    }
    let largest = largest.unwrap_or(default_largest.larger(smallest));
    if largest > smallest {
        return range_error(vm, "smallestUnit is larger than largestUnit");
    }
    if let Some(m) = smallest.max_increment() {
        check_increment(vm, inc, m, false)?;
    }
    Ok(Rounding { largest, smallest, inc, mode: if since { mode.negate() } else { mode } })
}

// ---------------------------------------------------------------------- property bags

/// The fields read out of a property bag (or out of a Temporal object, for merging).
#[derive(Clone, Default)]
struct Bag {
    year: Option<i64>,
    month: Option<i64>,
    month_code: Option<(i64, bool)>,
    day: Option<i64>,
    /// hour, minute, second, millisecond, microsecond, nanosecond
    time: [Option<i64>; 6],
    offset: Option<Offset>,
    tz: Option<Tz>,
}

const YEAR: u8 = 1;
const MONTH: u8 = 2;
const DAY: u8 = 4;
const TIME: u8 = 8;
const OFFSET: u8 = 16;
const ZONE: u8 = 32;

/// PrepareCalendarFields: reads the wanted fields in alphabetical order. `partial`: at least one must be there.
fn prepare(vm: &mut Vm, o: ObjId, want: u8, partial: bool) -> Res<Bag> {
    const NAMES: [(&str, u8); 12] = [
        ("day", DAY), ("hour", TIME), ("microsecond", TIME), ("millisecond", TIME), ("minute", TIME), ("month", MONTH), ("monthCode", MONTH),
        ("nanosecond", TIME), ("offset", OFFSET), ("second", TIME), ("timeZone", ZONE), ("year", YEAR),
    ];
    let mut b = Bag::default();
    let mut any = false;
    for (name, flag) in NAMES {
        if want & flag == 0 {
            continue;
        }
        let v = vm.get(o, &PropKey::from_str(name))?;
        if v.is_undefined() {
            if name == "timeZone" && !partial {
                return vm.type_error("missing timeZone");
            }
            continue;
        }
        any = true;
        match name {
            "day" => b.day = Some(to_positive_int(vm, &v)?),
            "month" => b.month = Some(to_positive_int(vm, &v)?),
            "year" => b.year = Some(to_int_trunc(vm, &v)?),
            "hour" => b.time[0] = Some(to_int_trunc(vm, &v)?),
            "minute" => b.time[1] = Some(to_int_trunc(vm, &v)?),
            "second" => b.time[2] = Some(to_int_trunc(vm, &v)?),
            "millisecond" => b.time[3] = Some(to_int_trunc(vm, &v)?),
            "microsecond" => b.time[4] = Some(to_int_trunc(vm, &v)?),
            "nanosecond" => b.time[5] = Some(to_int_trunc(vm, &v)?),
            "monthCode" => {
                let p = vm.to_primitive(&v, "string")?;
                let s = require_string(vm, &p, "monthCode")?;
                b.month_code = match parse::month_code(&s) {
                    None => return range_error(vm, "invalid monthCode"),
                    c => c,
                };
            }
            "offset" => {
                let p = vm.to_primitive(&v, "string")?;
                let s = require_string(vm, &p, "offset")?;
                b.offset = match parse::utc_offset(&s) {
                    None => return range_error(vm, "invalid offset"),
                    x => x,
                };
            }
            _ => b.tz = Some(to_time_zone(vm, &v)?),
        }
    }
    if partial && !any {
        return vm.type_error("the object has none of the expected properties");
    }
    Ok(b)
}

impl Bag {
    fn from_date(d: Date) -> Bag {
        Bag { year: Some(d.y), month: Some(d.m), day: Some(d.d), ..Bag::default() }
    }
    fn from_datetime(d: DateTime) -> Bag {
        let t = d.time;
        Bag { time: [Some(t.h), Some(t.mi), Some(t.s), Some(t.ms), Some(t.us), Some(t.ns)], ..Bag::from_date(d.date) }
    }
    /// CalendarMergeFields, and the same for time and offset.
    fn merge(mut self, o: Bag) -> Bag {
        if o.month.is_some() || o.month_code.is_some() {
            self.month = o.month;
            self.month_code = o.month_code;
        }
        self.year = o.year.or(self.year);
        self.day = o.day.or(self.day);
        for i in 0..6 {
            self.time[i] = o.time[i].or(self.time[i]);
        }
        self.offset = o.offset.or(self.offset);
        self
    }
    fn regulated_time(&self, reject: bool) -> R<Time> {
        regulate_time(self.time.map(|v| v.unwrap_or(0)), reject)
    }
}

/// CalendarResolveFields for iso8601: the month, after checking what `want` requires.
fn resolve(vm: &mut Vm, b: &Bag, want: u8) -> Res<i64> {
    if want & YEAR != 0 && b.year.is_none() {
        return vm.type_error("missing year");
    }
    if want & DAY != 0 && b.day.is_none() {
        return vm.type_error("missing day");
    }
    let Some((n, leap)) = b.month_code else {
        return match b.month {
            Some(m) => Ok(m),
            None => vm.type_error("missing month"),
        };
    };
    if leap || !(1..=12).contains(&n) || b.month.is_some_and(|m| m != n) {
        return range_error(vm, "invalid monthCode");
    }
    Ok(n)
}

/// CalendarDateFromFields.
fn date_from_fields(vm: &mut Vm, b: &Bag, reject: bool) -> Res<Date> {
    let m = resolve(vm, b, YEAR | DAY)?;
    let d = regulate_date(b.year.unwrap_or(0), m, b.day.unwrap_or(1), reject);
    let d = ok(vm, d)?;
    if d.in_limits() { Ok(d) } else { range_error(vm, "date out of range") }
}

/// CalendarYearMonthFromFields.
fn year_month_from_fields(vm: &mut Vm, b: &Bag, reject: bool) -> Res<Date> {
    let m = resolve(vm, b, YEAR)?;
    let d = regulate_date(b.year.unwrap_or(0), m, 1, reject);
    ok(vm, d)
}

/// CalendarMonthDayFromFields.
fn month_day_from_fields(vm: &mut Vm, b: &Bag, reject: bool) -> Res<Date> {
    let m = resolve(vm, b, DAY)?;
    let d = regulate_date(b.year.unwrap_or(1972), m, b.day.unwrap_or(1), reject);
    let d = ok(vm, d)?;
    Ok(Date::new(1972, d.m, d.d))
}

/// IsPartialTemporalObject, as a TypeError when it is not one.
fn require_partial(vm: &mut Vm, v: &Value) -> Res<ObjId> {
    let Value::Obj(o) = v else { return vm.type_error("expected an object") };
    if slot(vm, v).is_some_and(|s| !matches!(s, Slot::Duration(_) | Slot::Instant(_))) {
        return vm.type_error("a Temporal object is not allowed here");
    }
    for k in ["calendar", "timeZone"] {
        if !vm.get(*o, &PropKey::from_str(k))?.is_undefined() {
            return vm.type_error("calendar and timeZone are not allowed here");
        }
    }
    Ok(*o)
}

// ---------------------------------------------------------------------- conversions of arguments

fn parse_or_throw(vm: &mut Vm, v: &Value, g: Goal) -> Res<Parsed> {
    let s = require_string(vm, v, "the argument")?;
    match parse::iso(&s, g) {
        Some(p) => Ok(p),
        None => range_error(vm, "invalid ISO 8601 string"),
    }
}

/// ToTemporalDuration.
fn to_duration(vm: &mut Vm, v: &Value) -> Res<Fields> {
    if let Some(Slot::Duration(f)) = slot(vm, v) {
        return Ok(f);
    }
    let f = match v {
        Value::Obj(o) => duration_bag(vm, *o, [0.0; 10])?,
        _ => {
            let s = require_string(vm, v, "duration")?;
            match parse::duration(&s) {
                Some(f) => f,
                None => return range_error(vm, "invalid duration string"),
            }
        }
    };
    if valid_fields(&f) { Ok(f) } else { range_error(vm, "invalid duration") }
}

/// ToTemporalPartialDurationRecord over the fields of `base`.
fn duration_bag(vm: &mut Vm, o: ObjId, mut base: Fields) -> Res<Fields> {
    const ORDER: [(&str, usize); 10] = [
        ("days", 3), ("hours", 4), ("microseconds", 8), ("milliseconds", 7), ("minutes", 5), ("months", 1), ("nanoseconds", 9), ("seconds", 6),
        ("weeks", 2), ("years", 0),
    ];
    let mut any = false;
    for (name, i) in ORDER {
        let v = vm.get(o, &PropKey::from_str(name))?;
        if !v.is_undefined() {
            any = true;
            base[i] = to_integral(vm, &v)?;
        }
    }
    if any { Ok(base) } else { vm.type_error("the object has no duration properties") }
}

/// ToTemporalDate.
fn to_date(vm: &mut Vm, v: &Value, options: &Value) -> Res<Date> {
    if let Value::Obj(o) = v {
        let known = match slot(vm, v) {
            Some(Slot::Date(d)) => Some(d),
            Some(Slot::DateTime(d)) => Some(d.date),
            Some(Slot::Zoned(ns, tz)) => Some(tz.local(ns).date),
            _ => None,
        };
        if let Some(d) = known {
            read_overflow(vm, options)?;
            return Ok(d);
        }
        item_calendar(vm, *o)?;
        let b = prepare(vm, *o, YEAR | MONTH | DAY, false)?;
        let reject = read_overflow(vm, options)?;
        return date_from_fields(vm, &b, reject);
    }
    let p = parse_or_throw(vm, v, Goal::DateTime)?;
    string_calendar(vm, &p)?;
    read_overflow(vm, options)?;
    let d = p.date();
    if d.in_limits() { Ok(d) } else { range_error(vm, "date out of range") }
}

/// ToTemporalTime.
fn to_time(vm: &mut Vm, v: &Value, options: &Value) -> Res<Time> {
    if let Value::Obj(o) = v {
        let known = match slot(vm, v) {
            Some(Slot::Time(t)) => Some(t),
            Some(Slot::DateTime(d)) => Some(d.time),
            Some(Slot::Zoned(ns, tz)) => Some(tz.local(ns).time),
            _ => None,
        };
        if let Some(t) = known {
            read_overflow(vm, options)?;
            return Ok(t);
        }
        let b = prepare(vm, *o, TIME, true)?;
        let reject = read_overflow(vm, options)?;
        let t = b.regulated_time(reject);
        return ok(vm, t);
    }
    let p = parse_or_throw(vm, v, Goal::Time)?;
    read_overflow(vm, options)?;
    Ok(p.time_or_midnight())
}

/// ToTimeRecordOrMidnight.
fn time_or_midnight(vm: &mut Vm, v: &Value) -> Res<Time> {
    if v.is_undefined() { Ok(MIDNIGHT) } else { to_time(vm, v, &Value::Undefined) }
}

/// InterpretTemporalDateTimeFields.
fn datetime_from_fields(vm: &mut Vm, b: &Bag, reject: bool) -> Res<DateTime> {
    let date = date_from_fields(vm, b, reject)?;
    let time = b.regulated_time(reject);
    Ok(date.at(ok(vm, time)?))
}

/// ToTemporalDateTime.
fn to_datetime(vm: &mut Vm, v: &Value, options: &Value) -> Res<DateTime> {
    let d = if let Value::Obj(o) = v {
        let known = match slot(vm, v) {
            Some(Slot::Date(d)) => Some(d.at(MIDNIGHT)),
            Some(Slot::DateTime(d)) => Some(d),
            Some(Slot::Zoned(ns, tz)) => Some(tz.local(ns)),
            _ => None,
        };
        if let Some(d) = known {
            read_overflow(vm, options)?;
            d
        } else {
            item_calendar(vm, *o)?;
            let b = prepare(vm, *o, YEAR | MONTH | DAY | TIME, false)?;
            let reject = read_overflow(vm, options)?;
            datetime_from_fields(vm, &b, reject)?
        }
    } else {
        let p = parse_or_throw(vm, v, Goal::DateTime)?;
        string_calendar(vm, &p)?;
        read_overflow(vm, options)?;
        p.date().at(p.time_or_midnight())
    };
    if d.in_limits() { Ok(d) } else { range_error(vm, "date-time out of range") }
}

/// ToTemporalYearMonth (the day of the result is the ISO reference day).
fn to_year_month(vm: &mut Vm, v: &Value, options: &Value) -> Res<Date> {
    if let Value::Obj(o) = v {
        if let Some(Slot::YearMonth(d)) = slot(vm, v) {
            read_overflow(vm, options)?;
            return Ok(d);
        }
        item_calendar(vm, *o)?;
        let b = prepare(vm, *o, YEAR | MONTH, false)?;
        let reject = read_overflow(vm, options)?;
        let d = year_month_from_fields(vm, &b, reject)?;
        return if year_month_in_limits(d.y, d.m) { Ok(d) } else { range_error(vm, "year-month out of range") };
    }
    let p = parse_or_throw(vm, v, Goal::YearMonth)?;
    string_calendar(vm, &p)?;
    read_overflow(vm, options)?;
    let d = Date::new(p.date().y, p.month, 1);
    if year_month_in_limits(d.y, d.m) { Ok(d) } else { range_error(vm, "year-month out of range") }
}

/// ToTemporalMonthDay (the year of the result is the ISO reference year).
fn to_month_day(vm: &mut Vm, v: &Value, options: &Value) -> Res<Date> {
    if let Value::Obj(o) = v {
        if let Some(Slot::MonthDay(d)) = slot(vm, v) {
            read_overflow(vm, options)?;
            return Ok(d);
        }
        item_calendar(vm, *o)?;
        let b = prepare(vm, *o, YEAR | MONTH | DAY, false)?;
        let reject = read_overflow(vm, options)?;
        return month_day_from_fields(vm, &b, reject);
    }
    let p = parse_or_throw(vm, v, Goal::MonthDay)?;
    string_calendar(vm, &p)?;
    read_overflow(vm, options)?;
    Ok(Date::new(1972, p.month, p.day))
}

/// ToTemporalInstant.
fn to_instant(vm: &mut Vm, v: &Value) -> Res<i128> {
    if let Some(Slot::Instant(ns) | Slot::Zoned(ns, _)) = slot(vm, v) {
        return Ok(ns);
    }
    let v = vm.to_primitive(v, "string")?;
    let p = parse_or_throw(vm, &v, Goal::Instant)?;
    let off = p.offset.as_ref().map_or(0, |o| o.1.ns);
    let ns = exact_ns(p.date().at(p.time_or_midnight()), off);
    ok(vm, ns)
}

/// A wall-clock time with a known offset.
fn exact_ns(dt: DateTime, off: i128) -> R<i128> {
    let ns = dt.ns() - off;
    if valid_instant(ns) { Ok(ns) } else { range("instant out of range") }
}

/// Where the offset of a date-time comes from.
#[derive(Clone, Copy)]
enum OffsetSource {
    /// None given: wall-clock time.
    Wall,
    /// "Z": the exact time is known.
    Exact,
    /// An offset to reconcile with the time zone; true = match to the minute.
    Given(i128, bool),
}

/// InterpretISODateTimeOffset (time None = start of day).
fn interpret_offset(date: Date, time: Option<Time>, src: OffsetSource, tz: Tz, dis: Disambiguation, opt: OffsetOption) -> R<i128> {
    let Some(time) = time else { return tz.start_of_day(date) };
    let dt = date.at(time);
    match src {
        OffsetSource::Wall => tz.epoch_with(dt, dis),
        OffsetSource::Exact => exact_ns(dt, 0),
        OffsetSource::Given(..) if opt == OffsetOption::Ignore => tz.epoch_with(dt, dis),
        OffsetSource::Given(off, _) if opt == OffsetOption::Use => exact_ns(dt, off),
        OffsetSource::Given(off, minutes) => {
            check_days(date)?;
            for ns in tz.possible(dt)? {
                let real = dt.ns() - ns;
                if real == off || (minutes && round_to(real, NS_MINUTE, Mode::HalfExpand) == off) {
                    return Ok(ns);
                }
            }
            if opt == OffsetOption::Reject {
                return range("offset does not match the time zone");
            }
            tz.epoch_with(dt, dis)
        }
    }
}

fn string_offset(p: &Parsed) -> OffsetSource {
    match &p.offset {
        _ if p.z => OffsetSource::Exact,
        Some((_, o)) => OffsetSource::Given(o.ns, !o.seconds),
        None => OffsetSource::Wall,
    }
}

/// ToTemporalZonedDateTime.
fn to_zoned(vm: &mut Vm, v: &Value, options: &Value) -> Res<(i128, Tz)> {
    let read = |vm: &mut Vm| -> Res<(Disambiguation, OffsetOption, bool)> {
        let o = options_object(vm, options)?;
        let dis = disambiguation_option(vm, o)?;
        let off = offset_option(vm, o, OffsetOption::Reject)?;
        Ok((dis, off, overflow_option(vm, o)?))
    };
    let (date, time, src, tz, dis, opt) = if let Value::Obj(o) = v {
        if let Some(Slot::Zoned(ns, tz)) = slot(vm, v) {
            read(vm)?;
            return Ok((ns, tz));
        }
        item_calendar(vm, *o)?;
        let b = prepare(vm, *o, YEAR | MONTH | DAY | TIME | OFFSET | ZONE, false)?;
        let (dis, opt, reject) = read(vm)?;
        let dt = datetime_from_fields(vm, &b, reject)?;
        (dt.date, Some(dt.time), bag_offset(&b), b.tz.unwrap_or(Tz::Utc), dis, opt)
    } else {
        let p = parse_or_throw(vm, v, Goal::Zoned)?;
        let tz = zone_by_name(vm, p.tz.as_deref().unwrap_or(""))?;
        string_calendar(vm, &p)?;
        let (dis, opt, _) = read(vm)?;
        (p.date(), p.time.map(|_| p.time_or_midnight()), string_offset(&p), tz, dis, opt)
    };
    let ns = interpret_offset(date, time, src, tz, dis, opt);
    Ok((ok(vm, ns)?, tz))
}

fn bag_offset(b: &Bag) -> OffsetSource {
    b.offset.map_or(OffsetSource::Wall, |o| OffsetSource::Given(o.ns, false))
}

/// The relativeTo option.
#[derive(Clone, Copy)]
enum Relative {
    None,
    Plain(Date),
    Zoned(i128, Tz),
}

/// GetTemporalRelativeToOption.
fn relative_to(vm: &mut Vm, o: Opts) -> Res<Relative> {
    let v = option(vm, o, "relativeTo")?;
    let (date, time, src, tz) = match &v {
        Value::Undefined => return Ok(Relative::None),
        Value::Obj(o) => {
            match slot(vm, &v) {
                Some(Slot::Zoned(ns, tz)) => return Ok(Relative::Zoned(ns, tz)),
                Some(Slot::Date(d)) => return Ok(Relative::Plain(d)),
                Some(Slot::DateTime(d)) => return Ok(Relative::Plain(d.date)),
                _ => {}
            }
            item_calendar(vm, *o)?;
            let b = prepare_relative(vm, *o)?;
            let dt = datetime_from_fields(vm, &b, false)?;
            (dt.date, Some(dt.time), bag_offset(&b), b.tz)
        }
        _ => {
            let s = require_string(vm, &v, "relativeTo")?;
            let Some(p) = parse::iso(&s, Goal::Zoned).or_else(|| parse::iso(&s, Goal::DateTime)) else {
                return range_error(vm, "invalid relativeTo string");
            };
            let tz = match &p.tz {
                Some(a) => Some(zone_by_name(vm, a)?),
                None => None,
            };
            string_calendar(vm, &p)?;
            (p.date(), p.time.map(|_| p.time_or_midnight()), string_offset(&p), tz)
        }
    };
    let Some(tz) = tz else {
        return if date.in_limits() { Ok(Relative::Plain(date)) } else { range_error(vm, "relativeTo out of range") };
    };
    let ns = interpret_offset(date, time, src, tz, Disambiguation::Compatible, OffsetOption::Reject);
    Ok(Relative::Zoned(ok(vm, ns)?, tz))
}

/// All the fields, none required (not even the time zone).
fn prepare_relative(vm: &mut Vm, o: ObjId) -> Res<Bag> {
    prepare(vm, o, YEAR | MONTH | DAY | TIME | OFFSET | ZONE, true)
}
