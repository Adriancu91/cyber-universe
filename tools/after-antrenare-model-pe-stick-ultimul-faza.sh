#!/usr/bin/env bash
# After scenario `antrenare-model-pe-stick-ultimul-faza` (P6-751, RO87-1): the checkpoint stopped at the end of the patch
# phase is not a finished run, so `ultimul` refused and wrote nothing on the stick, although the model of that step
# (with the checkpoint's `sursa`) is next to it; fsck.fat clean on the stick.
set -uo pipefail
fail() { echo "[after-antrenare-model-pe-stick-ultimul-faza] EȘUAT: $*"; exit 1; }
[[ -n "${STICK_IMG:-}" ]] || fail "lipseste stick-ul"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
n="$(MTOOLS_SKIP_CHECK=1 mdir -b -i "$STICK_IMG@@1M" ::/kgr-din-os 2>/dev/null | grep -c .)"
[[ "$n" == 0 ]] || fail "pe stick sunt $n fisiere in kgr-din-os, nu 0"
export PATH="$PATH:/usr/sbin:/sbin"
dd if="$STICK_IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partitia"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then echo "$out"; fail "fsck.fat a gasit erori pe stick"; fi
echo "[after-antrenare-model-pe-stick-ultimul-faza] capatul fazei pe bucati: REFUZAT, nimic pe stick; fsck.fat fara erori"
