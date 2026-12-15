#!/usr/bin/env python3
"""Compiles the IANA time zone database (public domain, https://www.iana.org/time-zones) to src/temporal/tzdata.rs.

Usage: gen_tzdata.py <directory of the unpacked tzdata*.tar.gz> > src/temporal/tzdata.rs

Written from the description of the source format (the zic(8) manual page and the comments of the data files).
The primary name of a link follows zone.tab: a name listed there for a country stands for itself, others stand
for what they link to (the `#=` notes of `backward` and the links of `backzone` first); every name of UTC stands for "UTC".
For each zone: the offset before the first transition, the transitions (UTC seconds, new offset in seconds)
up to the last irregular one, and, when yearly rules go on for ever, the two rules of every later year.
Link names point to the same zone.
"""
import calendar
import datetime
import os
import sys

FILES = ["africa", "antarctica", "asia", "australasia", "europe", "northamerica", "southamerica", "etcetera", "backward"]
MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]
DAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]  # 0 = Monday, as in datetime
LAST_YEAR = 2100
FOREVER = 9999


def month(s):
    return next(i for i, m in enumerate(MONTHS) if m.startswith(s.lower()[:3])) + 1


def weekday(s):
    return next(i for i, d in enumerate(DAYS) if d.startswith(s.lower()[:3]))


def seconds(s):
    """[-]h[:mm[:ss]] -> seconds."""
    if s == "-":
        return 0
    sign = -1 if s.startswith("-") else 1
    parts = [int(x) for x in s.lstrip("-").split(":")]
    parts += [0] * (3 - len(parts))
    return sign * (parts[0] * 3600 + parts[1] * 60 + parts[2])


def clock(s):
    """A time with its kind: w wall clock, s standard time, u universal time."""
    kind = "w"
    if s[-1] in "wsugz":
        kind = {"w": "w", "s": "s"}.get(s[-1], "u")
        s = s[:-1]
    return seconds(s), kind


def days_from_civil(y, m, d):
    return (datetime.date(y, m, 1).toordinal() - 719163) + d - 1


def day_of(y, m, spec):
    """The day number (since 1970-01-01) of a day field: `5`, `lastSun`, `Sun>=8`, `Sat<=30`."""
    if spec.isdigit():
        return days_from_civil(y, m, int(spec))
    if spec.startswith("last"):
        wd, d = weekday(spec[4:]), days_from_civil(y, m, calendar.monthrange(y, m)[1])
        return d - ((d + 3) % 7 - wd) % 7
    if ">=" in spec:
        name, n = spec.split(">=")
        d = days_from_civil(y, m, int(n))
        return d + (weekday(name) - (d + 3) % 7) % 7
    name, n = spec.split("<=")
    d = days_from_civil(y, m, int(n))
    return d - ((d + 3) % 7 - weekday(name)) % 7


def read(directory):
    rules, zones, links, better = {}, {}, {}, {}
    current = None
    for name in FILES:
        with open(os.path.join(directory, name), encoding="utf-8") as f:
            for line in f:
                line, _, note = line.partition("#")
                line = line.rstrip()
                if not line.strip():
                    continue
                w = line.split()
                if w[0] == "Rule":
                    _, rule, first, last, _, mon, day, at, save = w[:9]
                    first = int(first)
                    last = first if last.startswith("o") else FOREVER if last.startswith("ma") else int(last)
                    rules.setdefault(rule, []).append((first, last, month(mon), day, clock(at), seconds(save.rstrip("sd"))))
                    continue
                if w[0] == "Link":
                    links[w[2]] = w[1]
                    if note.startswith("="):
                        better[w[2]] = note[1:].split()[0]
                    continue
                if w[0] == "Zone":
                    current = zones.setdefault(w[1], [])
                    w = w[2:]
                until = None
                if len(w) > 3:
                    u = w[3:] + ["jan", "1", "0"][len(w) - 4:]
                    at, kind = clock(u[3])
                    until = (day_of(int(u[0]), month(u[1]), u[2]) * 86400 + at, kind)
                current.append((seconds(w[0]), w[1], until))
    with open(os.path.join(directory, "zone.tab"), encoding="utf-8") as f:
        own = {line.split("\t")[2].strip() for line in f if not line.startswith("#")}
    with open(os.path.join(directory, "backzone"), encoding="utf-8") as f:
        for line in f:
            w = line.split()
            if w[:3] == ["#PACKRATLIST", "zone.tab", "Link"]:
                better[w[4]] = w[3]
            elif w[:1] == ["Link"] and w[1] in own:
                better.setdefault(w[2], w[1])
    # Its country (SJ) has one zone in zone.tab.
    better["Atlantic/Jan_Mayen"] = "Arctic/Longyearbyen"

    def primary(name):
        if name in ("Etc/UTC", "Etc/GMT", "GMT", "UTC"):
            return "UTC"
        if name in own or name not in links:
            return name
        return primary(better.get(name, links[name]))

    return rules, zones, links, primary


def to_utc(local, kind, std, save):
    return local - (0 if kind == "u" else std if kind == "s" else std + save)


def compile_zone(eras, rules):
    """(first offset, [(utc, offset)], the rules going on for ever with their standard offset)."""
    first, out, tail, start = None, [], None, None
    for std, rule, until in eras:
        save, begin, changes = 0, None, []
        if rule in rules:
            occurrences = []
            for lo, hi, mon, day, (at, kind), s in rules[rule]:
                for y in range(lo, min(hi, LAST_YEAR) + 1):
                    occurrences.append((day_of(y, mon, day) * 86400 + at, kind, s))
            for local, kind, s in sorted(occurrences, key=lambda o: o[0]):
                utc = to_utc(local, kind, std, save)
                if start is not None and utc <= start:
                    save = s  # in force before this part of the zone's history begins
                    continue
                if until is not None and utc >= to_utc(until[0], until[1], std, save):
                    break
                if begin is None:
                    begin = save
                changes.append((utc, std + s))
                save = s
        else:
            save = seconds(rule)
        if begin is None:
            begin = save
        if first is None:
            first = std + begin
        else:
            out.append((start, std + begin))
        out += changes
        if until is not None:
            start = to_utc(until[0], until[1], std, save)
        else:
            live = [r for r in rules.get(rule, []) if r[1] == FOREVER]
            if live:
                since = 1970 + (start or 0) // 31556952
                tail = (std, live, max([since] + [r[0] for r in live]) + 1)
    # Only the real changes of the offset.
    clean = []
    for t, o in sorted(out, key=lambda c: c[0]):
        if clean and clean[-1][0] == t:
            clean.pop()
        # A change that the clocks on the wall reach no later than the one before it replaces that one (this is
        # what the database's own compiler, zic, does where two parts of a zone's history meet).
        while clean and t + clean[-1][1] <= clean[-1][0] + (clean[-2][1] if len(clean) > 1 else first):
            t = clean.pop()[0]
        if o != (clean[-1][1] if clean else first):
            clean.append((t, o))
    return first, clean, tail


def tail_rules(tail):
    """The two yearly rules as (month, weekday (0 = Monday) or 7, day or 0 = last, seconds after local midnight in
    UTC terms, offset after)."""
    std, live, _ = tail
    assert len(live) == 2, live
    out = []
    live = sorted(live, key=lambda r: r[2])
    for i, (_, _, mon, day, (at, kind), s) in enumerate(live):
        before = live[1 - i][5]
        utc = to_utc(at, kind, std, before)
        if day.isdigit():
            wd, n = 7, int(day)
        elif day.startswith("last"):
            wd, n = weekday(day[4:]), 0
        elif "<=" in day:
            wd, n = weekday(day.split("<=")[0]), 100 + int(day.split("<=")[1])
        else:
            wd, n = weekday(day.split(">=")[0]), int(day.split(">=")[1])
        out.append((mon, wd, n, utc, std + s))
    return tuple(out)


def tail_at(rule, y):
    mon, wd, n, utc, _ = rule
    if wd == 7:
        spec = str(n)
    elif n == 0:
        spec = "last" + DAYS[wd]
    else:
        spec = DAYS[wd] + (f"<={n - 100}" if n > 100 else f">={n}")
    return day_of(y, mon, spec) * 86400 + utc


def main():
    directory = sys.argv[1]
    with open(os.path.join(directory, "version"), encoding="ascii") as f:
        version = f.read().strip()
    rules, zones, links, primary = read(directory)
    names = sorted(zones)
    index, times, offsets, tails, rows = {}, [], [], [], []
    for z in names:
        first, changes, tail = compile_zone(zones[z], rules)
        ref = 255
        if tail:
            t = tail_rules(tail)
            if t[0][4] != t[1][4]:
                # What the yearly rules give anyway does not have to be written down.
                yearly = {(tail_at(r, y), r[4]) for r in t for y in range(tail[2] + 1, LAST_YEAR + 1)}
                while changes and changes[-1] in yearly:
                    changes.pop()
                if t not in tails:
                    tails.append(t)
                ref = tails.index(t)
        index[z] = len(rows)
        rows.append((z, first, len(times), len(times) + len(changes), ref))
        times += [c[0] for c in changes]
        offsets += [c[1] for c in changes]
    for a in links:
        target = a
        while target in links:
            target = links[target]
        index[a] = index[target]
    p = print
    p("//! Generated by tools/gen_tzdata.py from the IANA time zone database; do not edit.")
    p(f"//! Version {version} (public domain, https://www.iana.org/time-zones).")
    p("")
    p(f'pub const VERSION: &str = "{version}";')
    p("")
    ordered = sorted(index, key=str.lower)
    p("/// Every name, sorted without regard to case, with its zone and the place of its primary name in this list.")
    p(f"pub static NAMES: [(&str, u16, u16); {len(index)}] = [")
    for n in ordered:
        p(f'    ("{n}", {index[n]}, {ordered.index(primary(n))}),')
    p("];")
    p("")
    p("/// (primary name, first offset, its transitions from / to, its yearly rules or 255)")
    p(f"pub static ZONES: [(&str, i32, u32, u32, u8); {len(rows)}] = [")
    for r in rows:
        p(f'    ("{r[0]}", {r[1]}, {r[2]}, {r[3]}, {r[4]}),')
    p("];")
    p("")
    p("/// The two rules of every year: month, weekday (0 = Monday, 7 = the day itself), day (0 = the last such weekday,")
    p("/// else the first on or after it; 100 + n = the last on or before n), the UTC time in seconds from that midnight, the offset after it.")
    p(f"pub static TAILS: [[(u8, u8, u8, i32, i32); 2]; {len(tails)}] = [")
    for t in tails:
        p(f"    [{t[0]}, {t[1]}],")
    p("];")
    for name, ty, what, vals in (("TIMES", "i64", "The transitions, in UTC seconds since 1970.", times), ("OFFSETS", "i32", "The offset after each transition, in seconds.", offsets)):
        p("")
        p(f"/// {what}")
        p("#[rustfmt::skip]")
        p(f"pub static {name}: [{ty}; {len(vals)}] = [")
        for i in range(0, len(vals), 12):
            p("    " + " ".join(f"{v}," for v in vals[i:i + 12]))
        p("];")


if __name__ == "__main__":
    main()
