#!/usr/bin/env bash
# After scenario `test-unelte` (P6-TUF-69): `--capturi` wrote one PNG per tool that opened a window in
# /disk/auto/unelte-<data>/; another program (Python's Pillow) reads every one, and none is empty (at least 4 colours).
# The report of the list holds the `unelte:` rows.
set -uo pipefail
IMG="$1"
export MTOOLS_SKIP_CHECK=1
fail() { echo "[after-test-unelte] EȘUAT: $*"; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
dir=$(mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null | grep -o 'unelte-[0-9-]*/\?$' | tr -d / | head -1)
[[ -n "$dir" ]] || fail "dosarul auto/unelte-<data> lipsește"
mcopy -s -i "$IMG@@1M" "::/auto/$dir" "$tmp/" 2>/dev/null || fail "nu pot copia $dir"
rep=$(mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null | grep -o 'raport-[0-9-]*\.txt$' | head -1)
[[ -n "$rep" ]] || fail "raportul listei lipsește"
mcopy -i "$IMG@@1M" "::/auto/$rep" "$tmp/raport.txt" || fail "nu pot copia raportul"
python3 - "$tmp/$dir" "$tmp/raport.txt" <<'PY' || fail "capturile sau raportul nu sunt cum trebuie"
import sys, os, re
from PIL import Image
d, rep = sys.argv[1], sys.argv[2]
ok = re.findall(r"^unelte: ([a-z-]+): OK", open(rep, encoding="utf-8", errors="replace").read(), re.M)
files = sorted(f[:-4] for f in os.listdir(d) if f.endswith(".png"))
missing = [n for n in ok if n not in files]
if missing:
    sys.exit("fara captura: " + " ".join(missing))
for f in files:
    im = Image.open(os.path.join(d, f + ".png")).convert("RGB")
    n = len(im.getcolors(1 << 20) or [])
    if n < 4:
        sys.exit(f"{f}.png goala ({n} culori)")
print(f"[after-test-unelte] ok: {len(files)} capturi citite de Pillow, {len(ok)} unelte OK in raport")
PY
echo "[after-test-unelte] OK"
