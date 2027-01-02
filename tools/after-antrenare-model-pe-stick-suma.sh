#!/usr/bin/env bash
# After scenario `antrenare-model-pe-stick-suma` (P6-762, RO79-3 / R79-2): model 4 copied byte for byte while the wrong
# `.sha256` already next to its name stayed as it was (never written over); the old identical copy of model 6 compared
# whole once and got its `.sha256` in the `sha256sum -c` form; the 10-byte `.sha256.part` of model 6 left by a cut is gone (RO91-1); nothing else on the stick; fsck.fat clean.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fail() { echo "[after-antrenare-model-pe-stick-suma] EȘUAT: $*"; exit 1; }
[[ -n "${STICK_IMG:-}" ]] || fail "lipseste stick-ul"
SRC="$ROOT/tests/disk/model-pe-stick/antrenare/punct-513"
OLD="$ROOT/tests/disk/model-pe-stick-suma-stick/kgr-din-os"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
get() { MTOOLS_SKIP_CHECK=1 mcopy -o -i "$STICK_IMG@@1M" "::/kgr-din-os/$1" "$TMP/x" 2>/dev/null || fail "lipseste $1"; }
for m in model_513_pas_4.kgr model_513_pas_6.kgr; do get "$m"; cmp -s "$TMP/x" "$SRC/$m" || fail "$m de pe stick difera"; done
get model_513_pas_4.kgr.sha256; cmp -s "$TMP/x" "$OLD/model_513_pas_4.kgr.sha256" || fail "suma gresita de langa modelul 4 a fost scrisa peste"
get model_513_pas_6.kgr.sha256
[[ "$(cat "$TMP/x")" == "$(cd "$SRC" && sha256sum model_513_pas_6.kgr)" ]] || fail "suma modelului 6 nu e cea buna: $(cat "$TMP/x")"
# RO91-1: the sum goes through `<name>.sha256.part`; the 10-byte `.part` of model 6 left by a cut is removed, none stays.
if MTOOLS_SKIP_CHECK=1 mdir -b -i "$STICK_IMG@@1M" ::/kgr-din-os | grep -qi '\.part$'; then fail "a ramas un .part pe stick"; fi
n="$(MTOOLS_SKIP_CHECK=1 mdir -b -i "$STICK_IMG@@1M" ::/kgr-din-os | grep -c .)"
[[ "$n" == 4 ]] || fail "pe stick sunt $n fisiere in kgr-din-os, nu 4"
export PATH="$PATH:/usr/sbin:/sbin"
dd if="$STICK_IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partitia"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then echo "$out"; fail "fsck.fat a gasit erori pe stick"; fi
echo "[after-antrenare-model-pe-stick-suma] stick-ul: modelele identice cu cele de pe disc, suma straina neatinsa, suma modelului vechi scrisa o data (prin .part, niciun .part ramas); fsck.fat fara erori"
