#!/usr/bin/env bash
# After scenario `antrenare-model-pe-stick-taiat` (P6-765, RO92-1): the two renames cut by tools/stick-<scenario>.sh are
# healed: models 4 and 6 byte for byte as on the disk, both `.sha256` in the `sha256sum -c` form, no `.part` left, four
# files in kgr-din-os, fsck.fat clean (no more shared clusters).
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fail() { echo "[after-antrenare-model-pe-stick-taiat] EȘUAT: $*"; exit 1; }
[[ -n "${STICK_IMG:-}" ]] || fail "lipseste stick-ul"
SRC="$ROOT/tests/disk/model-pe-stick/antrenare/punct-513"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
get() { MTOOLS_SKIP_CHECK=1 mcopy -o -i "$STICK_IMG@@1M" "::/kgr-din-os/$1" "$TMP/x" 2>/dev/null || fail "lipseste $1"; }
for m in model_513_pas_4.kgr model_513_pas_6.kgr; do
    get "$m"; cmp -s "$TMP/x" "$SRC/$m" || fail "$m de pe stick difera"
    get "$m.sha256"; [[ "$(cat "$TMP/x")" == "$(cd "$SRC" && sha256sum "$m")" ]] || fail "suma lui $m nu e cea buna: $(cat "$TMP/x")"
done
if MTOOLS_SKIP_CHECK=1 mdir -b -i "$STICK_IMG@@1M" ::/kgr-din-os | grep -qi '\.part$'; then fail "a ramas un .part pe stick"; fi
n="$(MTOOLS_SKIP_CHECK=1 mdir -b -i "$STICK_IMG@@1M" ::/kgr-din-os | grep -c .)"
[[ "$n" == 4 ]] || fail "pe stick sunt $n fisiere in kgr-din-os, nu 4"
export PATH="$PATH:/usr/sbin:/sbin"
dd if="$STICK_IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partitia"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then echo "$out"; fail "fsck.fat a gasit erori pe stick"; fi
echo "[after-antrenare-model-pe-stick-taiat] stick-ul: cele doua redenumiri taiate refacute (modelele si sumele bune, niciun .part); fsck.fat fara erori"
