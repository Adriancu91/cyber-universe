#!/usr/bin/env bash
# P6-TUF-96: checks the disk the `diapozitive` scenario wrote to (argument: the disk image): fsck.fat clean, and the
# five slides of tests/disk/diapozitive/prezentari/proba.pptx (tools/pptx-proba.py), drawn by /bin/diapozitive into
# /diapozitive/d1..d5.png, read back from Linux: 1280 x 720 each, and the colours at known places (backgrounds from
# the layout / the slide, the master's bar only where the layout shows it, the shapes, the theme colour with lumMod,
# the group drawn twice as large, the PNG's four quarters, the line, the table's header and banded rows).
set -uo pipefail
IMG="$1"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-diapozitive] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
for n in 1 2 3 4 5; do
    mcopy -n -i "$IMG@@1M" "::/diapozitive/d$n.png" "$TMP/d$n.png" || fail "lipsește /diapozitive/d$n.png"
done
python3 -I - "$TMP" <<'PY' || fail "pozele diapozitivelor nu au culorile așteptate"
import colorsys, struct, sys, zlib

def png(path):
    d = open(path, "rb").read()
    assert d[:8] == b"\x89PNG\r\n\x1a\n", path
    at, idat, w = 8, b"", 0
    while at < len(d):
        n, t = struct.unpack(">I4s", d[at:at + 8])
        body = d[at + 8:at + 8 + n]
        assert zlib.crc32(t + body) & 0xFFFFFFFF == struct.unpack(">I", d[at + 8 + n:at + 12 + n])[0], "CRC " + path
        if t == b"IHDR":
            w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and ctype in (2, 6), (depth, ctype)
            bpp = 3 if ctype == 2 else 4
        elif t == b"IDAT":
            idat += body
        at += 12 + n
    raw, rows, prev, i = zlib.decompress(idat), [], bytearray(w * bpp), 0
    for _ in range(h):
        f, line = raw[i], bytearray(raw[i + 1:i + 1 + w * bpp]); i += 1 + w * bpp
        for x in range(len(line)):
            a = line[x - bpp] if x >= bpp else 0
            b, c = prev[x], (prev[x - bpp] if x >= bpp else 0)
            if f == 1: line[x] = (line[x] + a) & 255
            elif f == 2: line[x] = (line[x] + b) & 255
            elif f == 3: line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c; pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line); prev = line
    return w, h, lambda x, y: tuple(rows[y][x * bpp:x * bpp + 3])

def hexc(v): return ((v >> 16) & 255, (v >> 8) & 255, v & 255)
def near(a, b, tol=3): return all(abs(p - q) <= tol for p, q in zip(a, b))
def lummod(v, m):
    r, g, b = [c / 255 for c in hexc(v)]
    hh, l, s = colorsys.rgb_to_hls(r, g, b)
    return tuple(round(c * 255) for c in colorsys.hls_to_rgb(hh, l * m, s))
def tint(v, keep): return tuple(round(255 - (255 - c) * keep) for c in hexc(v))

d = sys.argv[1]
want = {
    1: [((20, 20), hexc(0x1F3864), "fundalul din aspectul de titlu"), ((640, 700), hexc(0x1F3864), "fara bara masterului")],
    2: [((20, 20), hexc(0xFFFFFF), "fundalul masterului"), ((640, 700), hexc(0xC55A11), "bara masterului (accent 2)")],
    3: [((192, 168), hexc(0xFF0000), "dreptunghiul rosu"), ((97, 150), (0, 0, 0), "conturul negru"),
        ((480, 168), lummod(0x2E75B6, 0.75), "elipsa (accent 1, lumMod 75%)"), ((386, 98), hexc(0xFFFFFF), "coltul elipsei e gol"),
        ((120, 330), hexc(0x548235), "dreptunghiul rotunjit (stilul formei)"), ((150, 570), hexc(0x00B050), "grupul: verde"),
        ((400, 570), hexc(0xFFFF00), "grupul: galben (de doua ori mai mare)"), ((850, 80), (255, 0, 0), "PNG: sfertul rosu"),
        ((1070, 80), (0, 176, 80), "PNG: sfertul verde"), ((850, 240), (0, 112, 192), "PNG: sfertul albastru"),
        ((1070, 240), (255, 192, 0), "PNG: sfertul galben"), ((720, 288), hexc(0x7030A0), "linia violet")],
    4: [((20, 400), hexc(0xF2F2F2), "fundalul diapozitivei"), ((300, 215), hexc(0x2E75B6), "capul tabelului"),
        ((300, 268), tint(0x2E75B6, 0.4), "randul 1 (banda)"), ((300, 320), tint(0x2E75B6, 0.2), "randul 2")],
    5: [((640, 700), hexc(0xC55A11), "diapozitiva ascunsa, desenata la cerere")],
}
bad = 0
for n, checks in want.items():
    w, h, px = png(f"{d}/d{n}.png")
    assert (w, h) == (1280, 720), (n, w, h)
    for (x, y), c, what in checks:
        got = px(x, y)
        if not near(got, c):
            print(f"  d{n} ({x},{y}) {what}: {got} in loc de {c}"); bad += 1
# The JPEG is there (neither empty nor the grey of a picture that did not decode).
w, h, px = png(f"{d}/d3.png")
jpeg = {px(x, y) for x in range(830, 1100, 15) for y in range(350, 520, 15)}
if len(jpeg) < 5 or (208, 208, 208) in jpeg:
    print("  d3: poza JPEG lipseste"); bad += 1
# Text was drawn: the title area of slide 2 has the title colour (tx2 = 1F3864).
w, h, px = png(f"{d}/d2.png")
if not any(near(px(x, y), hexc(0x1F3864), 8) for x in range(96, 600) for y in range(90, 125)):
    print("  d2: titlul lipseste"); bad += 1
sys.exit(1 if bad else 0)
PY
echo "[after-diapozitive] fsck.fat curat, cele 5 diapozitive desenate în OS au culorile așteptate (fundaluri, forme, grup, poze, linie, tabel)"
