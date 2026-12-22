#!/usr/bin/env python3
"""Writes the tables of `src/exact.rs` (`src/exact_tables.rs`): constants and values of elementary functions in two parts.

    pip install mpmath; python3 tools/gen_exact.py > src/exact_tables.rs

Each value v is kept as (a, b): a = the double nearest to v, b = the double nearest to v - a.
"""
import struct
from mpmath import mp, mpf, log, pi, sin, cos, atan, floor

mp.prec = 1600


def bits(x):
    return "0x%016x" % struct.unpack(">Q", struct.pack(">d", float(x)))[0]


def two(v):
    a = mpf(float(v))
    return "(b(%s), b(%s))" % (bits(a), bits(mpf(float(v - a))))


def cut(v, n):
    """v with only its first n bits."""
    e = int(floor(log(abs(v), 2)))
    s = mpf(2) ** (n - 1 - e)
    return floor(v * s) / s


def table(name, what, l):
    print("/// %s" % what)
    print("pub const %s: [D; %d] = [" % (name, len(l)))
    for i in range(0, len(l), 2):
        print("    %s," % ", ".join(two(v) for v in l[i:i + 2]))
    print("];")


print("//! Made by `tools/gen_exact.py`; not to be changed by hand.\n")
print("pub type D = (f64, f64);\nconst fn b(x: u64) -> f64 {\n    f64::from_bits(x)\n}")
for name, v in [("LN2", log(2)), ("INV_LN2", 1 / log(2)), ("INV_LN10", 1 / log(10)), ("PI", pi), ("HALF_PI", pi / 2), ("THIRD", mpf(1) / 3)]:
    print("pub const %s: D = %s;" % (name, two(v)))
h = cut(log(2) / 32, 32)
print("/// ln 2 / 32: the first 32 bits, and the rest.\npub const LN2_32_A: f64 = b(%s);\npub const LN2_32_B: D = %s;" % (bits(h), two(log(2) / 32 - h)))
h = cut(log(2), 40)
print("/// ln 2: the first 40 bits, and the rest.\npub const LN2_A: f64 = b(%s);\npub const LN2_B: D = %s;" % (bits(h), two(log(2) - h)))
rest, parts = pi / 2, []
for _ in range(5):
    p = cut(rest, 33)
    parts.append(p)
    rest -= p
print("/// pi / 2 in pieces of 33 bits.\npub const HALF_PI_PARTS: [f64; 6] = [%s];" % ", ".join("b(%s)" % bits(p) for p in parts + [rest]))
x, words = 2 / pi, []
for _ in range(21):
    x *= mpf(2) ** 64
    w = int(floor(x))
    words.append(w)
    x -= w
print("/// The bits of 2 / pi after the point.\npub const TWO_OVER_PI: [u64; 21] = [%s];" % ", ".join("0x%016x" % w for w in words))
table("EXP", "2^(i/32)", [mpf(2) ** (mpf(i) / 32) for i in range(32)])
inv = []
for i in range(128):
    # (The middle of the piece [1 + i/128, 1 + (i+1)/128), halved from sqrt 2 on.)
    c = 1 + (mpf(i) + mpf(1) / 2) / 128
    if i >= 53:
        c /= 2
    inv.append(mpf(1) if i in (0, 127) else mpf(int(floor(512 / c + mpf(1) / 2))) / 512)
print("/// About 1 / (1 + i/128), with few bits (twice that from i = 53 on).\npub const INV: [f64; 128] = [%s];" % ", ".join(bits(v).join(["b(", ")"]) for v in inv))
table("LOG", "-ln of those", [-log(v) for v in inv])
table("SIN", "sin(i/32)", [sin(mpf(i) / 32) for i in range(27)])
table("COS", "cos(i/32)", [cos(mpf(i) / 32) for i in range(27)])
table("ATAN", "atan(i/32)", [atan(mpf(i) / 32) for i in range(33)])
