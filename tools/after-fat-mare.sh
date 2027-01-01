#!/usr/bin/env bash
# P6-83 (C-113): checks the 64 GiB stick the `fat-mare` scenario wrote to (build/fat-mare.img, no partition table):
# fsck.fat without errors, and the journal the kernel wrote is the one expected, as Linux tools see it.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMG="$ROOT/build/fat-mare.img"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-fat-mare] EȘUAT: $*"; exit 1; }

if ! out="$(fsck.fat -n "$IMG" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
mcopy -i "$IMG" ::/raport/gpu-jurnal-001.txt "$TMP/j.txt" || fail "jurnalul lipsește"
python3 - "$TMP/j.txt" <<'PY' || fail "conținutul jurnalului"
import sys
want = "# jurnal de proba P6-83 (C-113)\n"
want += "".join(f"[{i:5}.000000] gpu: rand de proba {i:04} pe stick-ul FAT32 de 64 GB\n" for i in range(800))
want += "# dupa sincronizarea refuzata\n"
sys.exit(0 if open(sys.argv[1], encoding="ascii").read() == want else 1)
PY
# P6-740: the 4 MiB written with 64 KiB per WRITE(10) (and the one with 4 KiB) read the same in Linux.
for f in scriere-4k.bin scriere-64k.bin; do
    mcopy -i "$IMG" "::/raport/$f" "$TMP/$f" || fail "$f lipsește"
    python3 - "$TMP/$f" <<'PY' || fail "conținutul lui $f"
import sys
d = open(sys.argv[1], "rb").read()
want = bytes((((i * 2246822519) & 0xFFFFFFFFFFFFFFFF) >> 11) & 0xFF for i in range(4 << 20))
sys.exit(0 if d == want else 1)
PY
done
echo "[after-fat-mare] fsck.fat curat pe 64 GB, jurnalul de 800 de rânduri și fișierele de 4 MiB (4 / 64 KiB pe comandă) se citesc corect în Linux"
