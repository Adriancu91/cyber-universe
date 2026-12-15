#!/usr/bin/env bash
# After scenario `antrenare-copiaza-pachet` (P6-445, C-197 note 13 Dec 08:25): the own disk holds the start package
# copied from the stick byte for byte (the 4 files + SHA256SUMS of /usb/antrenare/pachet, written there by
# `antrenare pachet --proba`), no `.tmp` left; the stick's broken fixtures unchanged; fsck.fat clean on the disk.
set -uo pipefail
IMG="${1:?disk image}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fail() { echo "[after-antrenare-copiaza-pachet] EȘUAT: $*"; exit 1; }
[[ -n "${STICK_IMG:-}" ]] || fail "lipseste stick-ul"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
for f in SHA256SUMS FORMAT.md ferestre.bin reteta.json start_f32.kgr; do
    MTOOLS_SKIP_CHECK=1 mcopy -i "$IMG@@1M" "::/antrenare/pachet/$f" "$TMP/d-$f" 2>/dev/null || fail "lipseste /antrenare/pachet/$f pe disc"
    MTOOLS_SKIP_CHECK=1 mcopy -i "$STICK_IMG@@1M" "::/antrenare/pachet/$f" "$TMP/s-$f" 2>/dev/null || fail "lipseste /antrenare/pachet/$f pe stick"
    cmp -s "$TMP/d-$f" "$TMP/s-$f" || fail "$f de pe disc difera de cel de pe stick"
done
(cd "$TMP" && for f in FORMAT.md ferestre.bin reteta.json start_f32.kgr; do cp "d-$f" "$f"; done && sha256sum -c --quiet d-SHA256SUMS) || fail "sumele de pe disc nu se potrivesc"
left="$(MTOOLS_SKIP_CHECK=1 mdir -b -i "$IMG@@1M" ::/antrenare/pachet 2>/dev/null | grep -E '\.tmp$')"
[[ -z "$left" ]] || fail "au ramas resturi: $left"
for d in stricat lipsa; do
    for f in SHA256SUMS FORMAT.md ferestre.bin reteta.json start_f32.kgr; do
        MTOOLS_SKIP_CHECK=1 mcopy -o -i "$STICK_IMG@@1M" "::/antrenare/$d/$f" "$TMP/x" 2>/dev/null || fail "lipseste de pe stick $d/$f"
        cmp -s "$TMP/x" "$ROOT/tests/disk/copiaza-pachet-stick/antrenare/$d/$f" || fail "stick: $d/$f s-a schimbat"
    done
done
export PATH="$PATH:/usr/sbin:/sbin"
dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partitia"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a gasit erori"
fi
echo "[after-antrenare-copiaza-pachet] discul: pachetul (4 fisiere + SHA256SUMS) identic cu cel de pe stick, sumele bune, fara resturi; stick-ul neschimbat; fsck.fat fara erori"
