#!/usr/bin/env python3
"""How many values of the Math functions are the right ones, to the last bit (needs mpmath).

    cargo build --release --example run; python3 tools/masoara_exact.py <path of that program> [numbers for each function]
    python3 tools/masoara_exact.py --probe > src/exact_probe.in

The right value = the double nearest to the true one. Says how many are the same, the biggest error (1 = the next double) and where.
"""
import random
import struct
import subprocess
import sys
import tempfile
from mpmath import mp, mpf
import mpmath

mp.prec = 1300
R = random.Random(20261219)
WIDE = lambda: R.choice([lambda: R.uniform(-1, 1), lambda: R.uniform(-10, 10), lambda: R.uniform(-1000, 1000), lambda: R.choice([-1, 1]) * 10 ** R.uniform(-12, 3)])()
ANGLE = lambda: R.choice([WIDE, WIDE, WIDE, lambda: R.choice([-1, 1]) * 10 ** R.uniform(3, 300), lambda: float(R.randrange(1, 2000) * mpmath.pi / 2)])()
UNIT = lambda: R.choice([lambda: R.uniform(-1, 1), lambda: R.choice([-1, 1]) * 10 ** R.uniform(-12, 0), lambda: R.choice([-1, 1]) * (1 - 10 ** R.uniform(-12, -1))])()
PLUS = lambda: R.choice([lambda: R.uniform(0, 2), lambda: R.uniform(0, 1e4), lambda: 10 ** R.uniform(-300, 300), lambda: 1 + R.choice([-1, 1]) * 10 ** R.uniform(-12, -1)])()
F = {
    "sin": (mpmath.sin, ANGLE), "cos": (mpmath.cos, ANGLE), "tan": (mpmath.tan, ANGLE), "atan": (mpmath.atan, ANGLE), "asin": (mpmath.asin, UNIT), "acos": (mpmath.acos, UNIT),
    "exp": (mpmath.exp, lambda: R.choice([WIDE, lambda: R.uniform(-745, 709)])()), "expm1": (lambda x: mpmath.expm1(x), WIDE), "log": (mpmath.log, PLUS), "log2": (lambda x: mpmath.log(x) / mpmath.log(2), PLUS), "log10": (lambda x: mpmath.log(x) / mpmath.log(10), PLUS),
    "log1p": (lambda x: mpmath.log(1 + x), lambda: abs(WIDE()) * R.choice([1, 1, -1e-3])), "sinh": (mpmath.sinh, lambda: max(-700, min(700, WIDE()))), "cosh": (mpmath.cosh, lambda: max(-700, min(700, WIDE()))), "tanh": (mpmath.tanh, WIDE),
    "asinh": (mpmath.asinh, ANGLE), "acosh": (mpmath.acosh, lambda: 1 + abs(ANGLE())), "atanh": (mpmath.atanh, UNIT), "cbrt": (lambda x: mpmath.sign(x) * mpmath.cbrt(abs(x)), lambda: PLUS() * R.choice([-1, 1])),
    "atan2": (mpmath.atan2, lambda: (WIDE(), WIDE())), "pow": (mpmath.power, lambda: R.choice([lambda: (PLUS(), R.uniform(-3, 3)), lambda: (R.uniform(0, 50), R.uniform(-30, 30)), lambda: (R.uniform(0, 1000), float(R.randrange(-40, 41))), lambda: (1 + R.uniform(-1e-3, 1e-3), R.uniform(-1e5, 1e5))])()),
}


def order(x):
    v = struct.unpack(">q", struct.pack(">d", x))[0]
    return v if v >= 0 else -(v & 0x7FFFFFFFFFFFFFFF)


def right(f, a):
    v = f(*[mpf(x) for x in a])
    try:
        # (The smallest doubles have fewer digits: rounded once, not twice.)
        if abs(v) < mpf(2) ** -1022:
            return float(mpmath.nint(v * mpf(2) ** 1074)) * 2.0 ** -1074
        return float(v)
    except OverflowError:
        return float("inf")


def arguments(draw):
    a = draw()
    return a if isinstance(a, tuple) else (a,)


if sys.argv[1] == "--probe":
    print("&[")
    for name, (f, draw) in F.items():
        if name not in ("atan2", "pow"):
            for _ in range(8):
                a = arguments(draw)
                while abs(right(f, a)) == float("inf"):
                    a = arguments(draw)
                print("    (\"%s\", %r, %r)," % (name, a[0], right(f, a)))
    print("]")
    sys.exit()
n = int(sys.argv[2]) if len(sys.argv) > 2 else 20000
for name, (f, draw) in F.items():
    args = [arguments(draw) for _ in range(n)]
    with tempfile.NamedTemporaryFile("w", suffix=".js") as js:
        js.write("const a = [%s];\nprint(a.map((x) => Math.%s(...x)).join(' '));" % (",".join(repr(list(a)) for a in args), name))
        js.flush()
        got = [float(x) for x in subprocess.run([sys.argv[1], js.name], capture_output=True, text=True, check=True).stdout.split()]
    same, worst, where = 0, 0, ""
    for a, g in zip(args, got):
        w = right(f, a)
        d = 0 if g == w else abs(order(g) - order(w)) if g == g else 1 << 62
        same += d == 0
        if d > worst:
            worst, where = d, "%r: %r, not %r" % (a, g, w)
    print("%-6s %8.3f %%   biggest error %d   %s" % (name, 100 * same / n, worst, where))
