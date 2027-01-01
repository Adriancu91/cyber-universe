#!/usr/bin/env bash
# After scenario `antrenare-model-pe-stick-ultimul` (P6-737): `ultimul` copied only the model of the last finished run
# (`model_513_pas_117064-2.kgr`, whose `sursa` is the checkpoint's), byte for byte; not the other run's model of the same
# step, not the model of step 4; fsck.fat clean on the stick.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fail() { echo "[after-antrenare-model-pe-stick-ultimul] EȘUAT: $*"; exit 1; }
[[ -n "${STICK_IMG:-}" ]] || fail "lipseste stick-ul"
SRC="$ROOT/tests/disk/model-pe-stick-ultimul/antrenare/punct-513"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$STICK_IMG@@1M" ::/kgr-din-os/model_513_pas_117064-2.kgr "$TMP/x" 2>/dev/null || fail "lipseste modelul pe stick"
cmp -s "$TMP/x" "$SRC/model_513_pas_117064-2.kgr" || fail "modelul de pe stick difera"
n="$(MTOOLS_SKIP_CHECK=1 mdir -b -i "$STICK_IMG@@1M" ::/kgr-din-os | grep -c .)"
[[ "$n" == 2 ]] || fail "pe stick sunt $n fisiere in kgr-din-os, nu 2 (modelul si suma lui, P6-762)"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$STICK_IMG@@1M" ::/kgr-din-os/model_513_pas_117064-2.kgr.sha256 "$TMP/s" 2>/dev/null || fail "lipseste suma modelului pe stick"
[[ "$(cat "$TMP/s")" == "$(cd "$SRC" && sha256sum model_513_pas_117064-2.kgr)" ]] || fail "suma de pe stick nu e cea buna: $(cat "$TMP/s")"
export PATH="$PATH:/usr/sbin:/sbin"
dd if="$STICK_IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partitia"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then echo "$out"; fail "fsck.fat a gasit erori pe stick"; fi
echo "[after-antrenare-model-pe-stick-ultimul] stick-ul: doar modelul ultimei rulari, identic cu cel de pe disc; fsck.fat fara erori"
