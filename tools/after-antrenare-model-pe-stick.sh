#!/usr/bin/env bash
# After scenario `antrenare-model-pe-stick` (P6-537): the stick holds the model of step 4 byte for byte, the other file
# that already had the name of step 6 unchanged, the `.sha256` of model 4 (P6-762), nothing else (no `.part`, no `.ref`); the disk's files unchanged;
# fsck.fat clean on both.
set -uo pipefail
IMG="${1:?disk image}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fail() { echo "[after-antrenare-model-pe-stick] EȘUAT: $*"; exit 1; }
[[ -n "${STICK_IMG:-}" ]] || fail "lipseste stick-ul"
SRC="$ROOT/tests/disk/model-pe-stick/antrenare/punct-513"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
get() { MTOOLS_SKIP_CHECK=1 mcopy -o -i "$1@@1M" "::/$2" "$TMP/x" 2>/dev/null || fail "lipseste $2"; }
get "$STICK_IMG" kgr-din-os/model_513_pas_4.kgr; cmp -s "$TMP/x" "$SRC/model_513_pas_4.kgr" || fail "modelul de pe stick difera"
get "$STICK_IMG" kgr-din-os/model_513_pas_6.kgr
cmp -s "$TMP/x" "$ROOT/tests/disk/model-pe-stick-stick/kgr-din-os/model_513_pas_6.kgr" || fail "fisierul care era pe stick s-a schimbat"
n="$(MTOOLS_SKIP_CHECK=1 mdir -b -i "$STICK_IMG@@1M" ::/kgr-din-os | grep -c .)"
[[ "$n" == 3 ]] || fail "pe stick sunt $n fisiere in kgr-din-os, nu 3 (modelul 4, suma lui, fisierul strain)"
# P6-762: the sum of the copy read back, in the `sha256sum -c` form; none for the other file.
get "$STICK_IMG" kgr-din-os/model_513_pas_4.kgr.sha256
[[ "$(cat "$TMP/x")" == "$(cd "$SRC" && sha256sum model_513_pas_4.kgr)" ]] || fail "suma de langa modelul 4 nu e cea buna: $(cat "$TMP/x")"
MTOOLS_SKIP_CHECK=1 mdir -b -i "$STICK_IMG@@1M" ::/kgr-din-os | grep -q 'pas_6.kgr.sha256' && fail "suma scrisa langa fisierul strain"
for f in model_513_pas_4.kgr model_513_pas_6.kgr model_513_pas_6.ref; do
    get "$IMG" "antrenare/punct-513/$f"; cmp -s "$TMP/x" "$SRC/$f" || fail "disc: $f s-a schimbat"
done
export PATH="$PATH:/usr/sbin:/sbin"
for i in "$IMG" "$STICK_IMG"; do
    dd if="$i" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partitia"
    if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then echo "$out"; fail "fsck.fat a gasit erori in $i"; fi
done
echo "[after-antrenare-model-pe-stick] stick-ul: modelul identic cu cel de pe disc, fisierul strain neatins, fara resturi; discul neschimbat; fsck.fat fara erori pe amandoua"
