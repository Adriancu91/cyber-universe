//! Temporal: a few results worked out by hand, and a sweep of every method with extreme arguments
//! (the tests run with overflow checks, so an arithmetic slip would panic here).

use cyber_js::{Engine, Host, Limits};

#[derive(Default)]
struct Out(String);
impl Host for Out {
    fn print(&mut self, t: &str) {
        self.0.push_str(t);
        self.0.push('\n');
    }
    fn now_ms(&mut self) -> f64 {
        1_765_786_000_123.0
    }
    fn local_tz_offset_ms(&mut self, _utc_ms: f64) -> f64 {
        7_200_000.0
    }
}

fn run(src: &str) -> String {
    let mut e = Engine::new(Out::default(), Limits { max_steps: 1_000_000_000, ..Limits::default() });
    if let Err(err) = e.eval_script(src, "t.js") {
        return format!("ERR {err:?}");
    }
    e.host().0.trim_end().to_string()
}

#[test]
fn dates_and_durations() {
    assert_eq!(run("print(Temporal.PlainDate.from('2024-01-31').add({months: 1}), Temporal.PlainDate.from('2026-12-15').dayOfWeek, new Temporal.PlainDate(2021, 1, 3).weekOfYear)"), "2024-02-29 2 53");
    assert_eq!(run("print(Temporal.PlainDate.from('2026-12-15').until('2028-03-01', {largestUnit: 'year'}))"), "P1Y2M15D");
    assert_eq!(run("print(Temporal.Duration.from({hours: 25, minutes: 90}).round({largestUnit: 'day'}), Temporal.Duration.from('PT1.5H').total('minute'))"), "P1DT2H30M 90");
    assert_eq!(run("print(Temporal.PlainTime.from('23:30').add('PT45M'), Temporal.PlainDateTime.from('2026-12-15T09:17').round('hour'))"), "00:15:00 2026-12-15T09:00:00");
    assert_eq!(run("print(Temporal.PlainYearMonth.from('2026-02').daysInMonth, Temporal.PlainMonthDay.from('02-29').toPlainDate({year: 2025}))"), "28 2025-02-28");
}

#[test]
fn instants_and_zones() {
    assert_eq!(run("print(Temporal.Instant.from('2026-12-15T09:17+02:00'), Temporal.ZonedDateTime.from('2026-12-15T09:17[+02:00]').epochMilliseconds)"), "2026-12-15T07:17:00Z 1797319020000");
    assert_eq!(run("print(Temporal.Now.timeZoneId(), Temporal.Now.instant(), Temporal.Now.plainDateTimeISO())"), "+02:00 2025-12-15T08:06:40.123Z 2025-12-15T10:06:40.123");
}

#[test]
fn extreme_arguments_never_panic() {
    let src = r#"
var T = Temporal, M = 8640000000000000000000n;
var big = [0, 1, -1, 12, 1e9, 4294967295, -4294967295, 4294967296, 9007199254740991, 1e15, 1e19, 1e25, 1e300, -1e300, NaN, Infinity];
var durs = [];
for (var v of big) for (var u of ['years', 'months', 'weeks', 'days', 'hours', 'seconds', 'nanoseconds']) {
    try { durs.push(T.Duration.from({[u]: v})) } catch (e) { if (!(e instanceof RangeError)) print(u, v, e) }
}
durs.push(T.Duration.from({years: 4294967295, months: 4294967295, weeks: 4294967295, days: 1e11}), T.Duration.from({years: -1, hours: -5}), T.Duration.from('PT0.000000001S'));
var things = [
    new T.PlainDate(-271821, 4, 19), new T.PlainDate(275760, 9, 13), new T.PlainDate(2000, 2, 29),
    new T.PlainDateTime(-271821, 4, 19, 0, 0, 0, 0, 0, 1), new T.PlainDateTime(275760, 9, 13, 23, 59, 59, 999, 999, 999),
    new T.PlainYearMonth(-271821, 4), new T.PlainYearMonth(275760, 9), new T.PlainMonthDay(2, 29),
    new T.PlainTime(23, 59, 59, 999, 999, 999), new T.PlainTime(),
    new T.Instant(M), new T.Instant(-M), new T.ZonedDateTime(M, '+23:59'), new T.ZonedDateTime(-M, '-23:59'), new T.ZonedDateTime(0n, 'UTC'),
];
var opts = [undefined];
for (var largestUnit of ['auto', 'year', 'month', 'week', 'day', 'hour', 'nanosecond'])
    for (var smallestUnit of ['year', 'week', 'day', 'minute', 'nanosecond'])
        for (var roundingIncrement of [1, 2, 1000000000])
            for (var roundingMode of ['expand', 'halfEven'])
                opts.push({largestUnit, smallestUnit, roundingIncrement, roundingMode});
var n = 0, bad = 0;
function t(f) { n++; try { f() } catch (e) { if (!(e instanceof RangeError) && !(e instanceof TypeError)) { bad++; print(e) } } }
for (let x of things) {
    for (let k of Object.getOwnPropertyNames(Object.getPrototypeOf(x))) t(() => x[k]);
    t(() => x.toString({smallestUnit: 'minute', roundingMode: 'ceil'}));
    for (let d of durs) { t(() => x.add(d)); t(() => x.subtract(d, {overflow: 'reject'})) }
    for (let v of big) {
        t(() => x.with({year: v, month: v, day: v, hour: v, nanosecond: v}));
        t(() => x.constructor.from({year: v, month: 2, day: 30, hour: v, timeZone: 'UTC'}));
        t(() => new x.constructor(v, v, v, v)); t(() => new x.constructor(v, 2, 30));
    }
    for (let o of opts) {
        if (o) t(() => x.round({smallestUnit: o.smallestUnit, roundingIncrement: o.roundingIncrement, roundingMode: o.roundingMode}));
        for (let y of things) if (x.constructor === y.constructor) { t(() => x.until(y, o)); t(() => x.since(y, o)) }
    }
}
for (let d of durs) {
    t(() => d.toString({fractionalSecondDigits: 0, roundingMode: 'expand'})); t(() => d.abs().negated());
    for (let i = 0; i < opts.length; i += 5) for (let relativeTo of [undefined, things[0], things[1], things[2], things[12], things[13], things[14]]) {
        t(() => d.round({...opts[i], relativeTo}));
        t(() => d.total({unit: opts[i] && opts[i].smallestUnit, relativeTo}));
        t(() => T.Duration.compare(d, durs[i % durs.length], {relativeTo}));
    }
}
for (let s of ['', '-', 'P', 'PT', 'P1', '+', '[', '2020-01-01[', '2020-01-01[u-ca=', '2020-01-01T', '--', '-000000-01-01', 'T', '24:00', '\u{1F600}', 'PT' + '9'.repeat(400) + 'S', '+275760-09-14', 'é2020-01-01', '-999999-01-01T00Z'])
    for (let c of [T.Duration, T.PlainDate, T.PlainTime, T.PlainDateTime, T.PlainYearMonth, T.PlainMonthDay, T.Instant, T.ZonedDateTime]) t(() => c.from(s));
print(n > 10000, bad);
"#;
    assert_eq!(run(src), "true 0");
}

/// A host that lives in Romania.
#[derive(Default)]
struct Bucharest(String);
impl Host for Bucharest {
    fn print(&mut self, t: &str) {
        self.0.push_str(t);
        self.0.push('\n');
    }
    fn time_zone(&mut self) -> Option<String> {
        Some("Europe/Bucharest".into())
    }
}

#[test]
fn local_time_follows_the_named_zone() {
    let mut e = Engine::new(Bucharest::default(), Limits::default());
    e.eval_script(
        "print(new Date(2026, 6, 1, 12).toISOString(), new Date(2026, 0, 1, 12).toISOString());
         print(new Date(2026, 2, 29, 3, 30).toISOString(), new Date(2026, 9, 25, 3, 30).toISOString(), Temporal.Now.timeZoneId());",
        "t.js",
    )
    .unwrap();
    // Summer +3, winter +2; 29 March 03:30 does not exist (one hour later), 25 October 03:30 comes twice (the first).
    assert_eq!(e.host().0, "2026-07-01T09:00:00.000Z 2026-01-01T10:00:00.000Z\n2026-03-29T01:30:00.000Z 2026-10-25T00:30:00.000Z Europe/Bucharest\n");
}

#[test]
fn named_time_zones() {
    let z = |s: &str| run(&format!("const z = (s, o) => Temporal.ZonedDateTime.from(s, o); print({s})"));
    assert_eq!(z("z('2026-03-29[Europe/Bucharest]').hoursInDay, z('2026-10-25[europe/BUCHAREST]').hoursInDay, z('2026-01-01[europe/BUCHAREST]').timeZoneId"), "23 25 Europe/Bucharest");
    assert_eq!(z("z('2026-03-28T03:30[Europe/Bucharest]').add({days: 1}), z('2026-10-25T03:30[Europe/Bucharest]', {disambiguation: 'later'}).offset"), "2026-03-29T04:30:00+03:00[Europe/Bucharest] +02:00");
    // The transitions, also far after the last one written in the tables.
    assert_eq!(z("z('2026-12-15[America/New_York]').getTimeZoneTransition('next'), z('2150-01-01[America/New_York]').getTimeZoneTransition('previous')"), "2027-03-14T03:00:00-04:00[America/New_York] 2149-11-02T01:00:00-05:00[America/New_York]");
    // Midnight that does not exist; old local mean time; a zone without changes to come.
    assert_eq!(z("z('2018-11-04[America/Sao_Paulo]'), z('1880-01-01[Europe/Bucharest]').offset, z('2026-01-01[Asia/Tokyo]').getTimeZoneTransition('next')"), "2018-11-04T01:00:00-02:00[America/Sao_Paulo] +01:44:24 null");
    assert_eq!(z("z('2026-01-01[Asia/Calcutta]').equals(z('2026-01-01[Asia/Kolkata]')), z('2026-01-01[Europe/Oslo]').equals(z('2026-01-01[Europe/Berlin]')), z('2026-01-01[Etc/GMT]').equals(z('2026-01-01[UTC]'))"), "true false true");
    assert_eq!(run("try { Temporal.ZonedDateTime.from('2026-03-29T03:30[Europe/Bucharest]', {disambiguation: 'reject'}) } catch (e) { print(e.name) } try { Temporal.ZonedDateTime.from('2026-01-01[Europe/Nowhere]') } catch (e) { print(e.name) }"), "RangeError\nRangeError");
    // Every zone, at the ends of the representable range and around: no panic, sane offsets.
    assert_eq!(run("let bad = 0; for (const n of ['Africa/Casablanca', 'Asia/Gaza', 'Antarctica/Troll', 'Pacific/Apia', 'Asia/Manila', 'America/Juneau', 'Europe/Dublin', 'Africa/Monrovia']) for (const ns of [-864n * 10n ** 19n, 864n * 10n ** 19n, 0n, 10n ** 18n, -(10n ** 18n) * 4n]) { const d = new Temporal.ZonedDateTime(ns, n); if (Math.abs(d.offsetNanoseconds) > 16 * 3600e9) bad++; d.getTimeZoneTransition('next'); d.getTimeZoneTransition('previous'); } print(bad)"), "0");
}
