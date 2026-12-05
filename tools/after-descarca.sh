#!/usr/bin/env bash
# P6-TUF-85: the files `descarca` left on the test disk are whole and right; the server saw at most 8 connections at once,
# cut some and asked for pauses, and the resumed download did not ask again for what it already had.
set -uo pipefail
IMG="$1"
BUILD="$(cd "$(dirname "$0")/.." && pwd)/build"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1
fail() { echo "[after-descarca] EȘUAT: $*"; exit 1; }
python3 - "$BUILD/descarca-stats.json" <<'PY' || exit 1
import json, sys
s = json.load(open(sys.argv[1]))
o = s["octeti"]
# The resume: every piece of /relua.bin (4 x 768 KiB) asked from its start once (the first run), the second run only from
# where the first one stopped (inside the pieces); never a piece asked again from its start.
piece = (3 << 20) // 4
r = [x for x in s["relua"] if x != [0, 0]]
from_start = [x for x in r if x[0] % piece == 0]
inside = [x for x in r if x[0] % piece != 0]
ok = s["max_deodata"] <= 8 and s["taiate"] >= 1 and s["pauze"] >= 1 and len(from_start) == 4 and len(inside) >= 1
print(f"[after-descarca] server: {s['cereri']} cereri, cel mult {s['max_deodata']} conexiuni deodata, {s['taiate']} taiate, "
      f"{s['pauze']} pauze 503; /relua.bin: {len(from_start)} cereri de la inceputul bucatilor, {len(inside)} reluate din mijloc")
sys.exit(0 if ok else 1)
PY
WANT="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["sha256"])' "$BUILD/descarca-stats.json")"
for f in unu taie relua; do
    mcopy -i "$IMG@@1M" "::/d/$f.bin" "$TMP/$f.bin" || fail "$f.bin lipseste"
    [[ "$(sha256sum < "$TMP/$f.bin" | cut -d' ' -f1)" == "$WANT" ]] || fail "$f.bin are alt continut"
done
mcopy -i "$IMG@@1M" "::/d/fara.bin" "$TMP/fara.bin" || fail "fara.bin lipseste"
[[ "$(head -c 1048576 "$TMP/unu.bin" | sha256sum)" == "$(sha256sum < "$TMP/fara.bin")" ]] || fail "fara.bin are alt continut"
mdir -i "$IMG@@1M" ::/d | grep -qi "descarc\|\.nou" && fail "au ramas dosare .descarc sau fisiere .nou"
echo "[after-descarca] unu, taie, relua (3 MiB) si fara (1 MiB) au sumele bune; nimic ramas pe disc"
