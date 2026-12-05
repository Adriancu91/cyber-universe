#!/usr/bin/env bash
# After the `aplicatii` scenario (P6-TUF-43): the panel kept one real PNG of Setari, of the whole screen, and none of
# `putere` (not on the list).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
T="$ROOT/build/aplicatii-tuf"
fail() { echo "[after-aplicatii] $1"; exit 1; }
[[ -s "$T/settings.png" ]] || fail "captura Setarilor nu a ajuns pe TUF"
[[ ! -e "$T/putere.png" ]] || fail "putere (nu e pe lista) are captura"
python3 - "$T/settings.png" <<'PY' || fail "settings.png nu e o captura PNG a ecranului"
import sys, zlib
d = open(sys.argv[1], "rb").read()
assert d[:8] == b"\x89PNG\r\n\x1a\n" and d[12:16] == b"IHDR"
w, h = int.from_bytes(d[16:20], "big"), int.from_bytes(d[20:24], "big")
assert (w, h) == (1280, 800), (w, h)
# decode the pixel data: the picture is not blank (Setari's window is on it)
i, idat = 8, b""
while i < len(d):
    n = int.from_bytes(d[i:i + 4], "big"); kind = d[i + 4:i + 8]
    if kind == b"IDAT":
        idat += d[i + 8:i + 8 + n]
    i += 12 + n
raw = zlib.decompress(idat)
assert len(set(raw[1:1 + w * 3 * 50])) > 1 or len(set(raw)) > 4, "o singura culoare"
print(f"[after-aplicatii] settings.png: {w}x{h}, {len(d)} octeti, {len(set(raw))} valori diferite")
PY
grep -q '"settings"' "$T/capturi.json" || fail "capturi.json nu are settings"
echo "[after-aplicatii] captura Setarilor e pe TUF, putere refuzata"
