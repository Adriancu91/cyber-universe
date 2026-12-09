#!/usr/bin/env bash
# After scenario `antrenare-copiaza-date` (P6-423, C191-7): the own disk holds Kronos's data copied from the stick,
# byte for byte (the three chunks + index.json, the same files as tests/disk/copiaza-date-stick/antrenare/date), no
# `.tmp` / `.nou` / `.vechi` left; the stick's files are unchanged; fsck.fat clean on the disk.
set -uo pipefail
IMG="${1:?disk image}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/tests/disk/copiaza-date-stick/antrenare/date"
fail() { echo "[after-antrenare-copiaza-date] EȘUAT: $*"; exit 1; }
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
for f in index.json bucata_00000.bin bucata_00001.bin bucata_00002.bin; do
    MTOOLS_SKIP_CHECK=1 mcopy -i "$IMG@@1M" "::/antrenare/date/$f" "$TMP/$f" 2>/dev/null || fail "lipseste /antrenare/date/$f pe disc"
    cmp -s "$TMP/$f" "$SRC/$f" || fail "$f difera de sursa"
done
left="$(MTOOLS_SKIP_CHECK=1 mdir -b -i "$IMG@@1M" ::/antrenare/date 2>/dev/null | grep -E '\.(tmp|nou|vechi)$')"
[[ -z "$left" ]] || fail "au ramas resturi: $left"
if [[ -n "${STICK_IMG:-}" ]]; then
    for f in index.json bucata_00000.bin bucata_00001.bin bucata_00002.bin; do
        MTOOLS_SKIP_CHECK=1 mcopy -o -i "$STICK_IMG@@1M" "::/antrenare/stricat/$f" "$TMP/s-$f" 2>/dev/null || fail "lipseste de pe stick stricat/$f"
        cmp -s "$TMP/s-$f" "$ROOT/tests/disk/copiaza-date-stick/antrenare/stricat/$f" || fail "stick: stricat/$f s-a schimbat"
    done
fi
export PATH="$PATH:/usr/sbin:/sbin"
dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partitia"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a gasit erori"
fi
echo "[after-antrenare-copiaza-date] discul: cele 3 bucati + index.json identice cu sursa, fara resturi; stick-ul neschimbat; fsck.fat fara erori"
