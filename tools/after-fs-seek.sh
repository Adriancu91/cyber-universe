#!/usr/bin/env bash
# P6-TUF-86: checks the disk the `fs-seek` scenario wrote to (argument: the disk image): fsck.fat clean after the
# kernel shortened files (freed clusters, the free count in FSInfo), and the files read the same in Linux.
set -uo pipefail
IMG="$1"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-fs-seek] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
[[ "$(mtype -i "$IMG@@1M" ::/seek/jurnal.bin)" == "din nou" ]] || fail "jurnal.bin are alt conținut"
mcopy -i "$IMG@@1M" ::/seek/scurtat.bin "$TMP/s.bin" || fail "scurtat.bin lipsește"
mcopy -i "$IMG@@1M" ::/seek/mare.bin "$TMP/m.bin" || fail "mare.bin lipsește"
python3 - "$TMP/s.bin" "$TMP/m.bin" <<'PY' || fail "conținutul fișierelor scurtate"
import sys
s = open(sys.argv[1], "rb").read()
m = open(sys.argv[2], "rb").read()
ok = s == bytes(((i * 31) ^ (i >> 9)) & 0xFF for i in range(1000)) and m == bytes(i % 251 for i in range(300))
sys.exit(0 if ok else 1)
PY
echo "[after-fs-seek] fsck.fat curat după scurtări, fișierele se citesc corect în Linux"
