#!/usr/bin/env bash
# P6-365 (C-184): checks, with Linux tools, the partition `pregateste-disc` formatted in the scenario of the same name
# (partition 3 of build/disc-pregatire.img, at sector 202752, see build.sh): mtools must read it as FAT32 with the label
# CYBERDATE and `cyber.rw`, accept a new file and give it back; the boot sector, its backup, FSInfo and the first FAT
# entries must be what Microsoft's specification asks. Then the start of the partition is cleared again, so the scenario
# can run once more on the same image.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMG="$ROOT/build/disc-pregatire.img"
OFF=$((202752 * 512))
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-pregateste-disc] EȘUAT: $*"; exit 1; }

info="$(minfo -i "$IMG@@$OFF" :: 2>&1)" || { echo "$info"; fail "minfo nu citește partiția"; }
echo "$info" | grep -q "cluster size: 64 sectors" || fail "nu are clustere de 32 KiB"
mdir -i "$IMG@@$OFF" :: 2>&1 | grep -q "CYBERDATE" || fail "eticheta CYBERDATE lipsește"
[[ "$(mtype -i "$IMG@@$OFF" ::/cyber.rw)" == "scriere permisa (pregateste-disc, C-184)" ]] || fail "cyber.rw lipsește sau are alt conținut"
head -c 200000 /dev/urandom > "$TMP/proba.bin"
mcopy -i "$IMG@@$OFF" "$TMP/proba.bin" ::/proba.bin || fail "mtools nu poate scrie un fișier"
mcopy -i "$IMG@@$OFF" ::/proba.bin "$TMP/inapoi.bin" || fail "mtools nu poate citi fișierul"
cmp -s "$TMP/proba.bin" "$TMP/inapoi.bin" || fail "fișierul citit înapoi diferă"
python3 - "$IMG" <<'PY' || fail "câmpurile FAT32"
import struct, sys
start, size = 202752, 209717248
with open(sys.argv[1], "rb") as f:
    def sec(n):
        f.seek((start + n) * 512); return f.read(512)
    b = sec(0)
    assert b[510:512] == b"\x55\xaa" and b[82:90] == b"FAT32   ", "sectorul de pornire"
    assert sec(6) == b, "copia sectorului de pornire"
    assert struct.unpack_from("<I", b, 28)[0] == start, "sectoarele ascunse"
    assert struct.unpack_from("<I", b, 32)[0] == size, "numarul de sectoare"
    fz = struct.unpack_from("<I", b, 36)[0]
    assert fz == -(-(size - 32) // ((256 * 64 + 2) // 2)), "marimea FAT (formula Microsoft)"
    clusters = (size - 32 - 2 * fz) // 64
    assert (clusters + 2) * 4 <= fz * 512, "FAT prea mic"
    fs = sec(1)
    assert fs[0:4] == b"RRaA" and fs[484:488] == b"rrAa" and fs[508:512] == b"\x00\x00\x55\xaa", "FSInfo"
    for k in (0, 1):
        e = struct.unpack_from("<4I", sec(32 + k * fz), 0)
        assert e[0] == 0x0FFFFFF8 and e[1] == 0x0FFFFFFF and e[2] & 0x0FFFFFFF >= 0x0FFFFFF8, "FAT %d" % k
PY
# fsck.fat on a sparse copy of the partition (the reserved area, both FATs and the first data clusters; the rest is
# empty), so it does not read 100 GiB.
python3 - "$IMG" "$TMP/part.img" <<'PY' || fail "copia partiției"
import struct, sys
start, size = 202752, 209717248
with open(sys.argv[1], "rb") as src, open(sys.argv[2], "wb") as dst:
    src.seek(start * 512); b = src.read(512)
    fz = struct.unpack_from("<I", b, 36)[0]
    n = 32 + 2 * fz + 64 * 64
    src.seek(start * 512); dst.write(src.read(n * 512)); dst.truncate(size * 512)
PY
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
# The partition empty again (its first 16 sectors), for the next run on the same image.
dd if=/dev/zero of="$IMG" bs=512 seek=202752 count=16 conv=notrunc status=none
echo "[after-pregateste-disc] partiția 3 citită de mtools (CYBERDATE, cyber.rw, scriere + citire), câmpurile FAT32 corecte, fsck.fat fără erori"
