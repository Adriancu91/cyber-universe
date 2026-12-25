#!/usr/bin/env bash
# After scenario `desface`: the unpacked files on the test disk (argument: the disk image) have the sums of those made by
# Kronos's own `construieste.py` (tests/desface/SUME.txt), the refusals left nothing, and no text of an exam was printed.
set -uo pipefail
IMG="$1"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-desface] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
fsck.fat -n "$TMP/part.img" > "$TMP/fsck.txt" 2>&1 || { cat "$TMP/fsck.txt"; fail "fsck.fat găsește erori"; }
mcopy -n -s -i "$IMG@@1M" ::/desface/gata ::/desface/rele "$TMP/" || fail "lipsesc fișierele desfăcute"
( cd "$TMP/gata" && sha256sum --quiet -c "$ROOT/tests/desface/SUME.txt" ) || fail "alte fișiere decât cele ale lui Python"
cmp "$TMP/gata/doar-c1/itemi_c1.jsonl" "$TMP/gata/context/itemi_c1.jsonl" || fail "C1 fără texte diferă"
[[ "$(find "$TMP/gata" -type f | wc -l)" == 7 ]] || fail "alte fișiere în plus: $(find "$TMP/gata" -type f)"
[[ -z "$(find "$TMP/rele" -type f)" ]] || fail "refuzurile au lăsat fișiere"
if grep -a 'desface: ' "$ROOT/build/serial-desface.log" | grep -aq 'initial conditions'; then fail "un text de examen a ajuns pe ecran"; fi
grep -aq 'desface: planificare: REFUZAT: .*deja atins' "$ROOT/build/serial-desface.log" || fail "lipsește refuzul cu citat"
echo "[after-desface] OK: 6 fișiere = Python, refuzurile n-au lăsat nimic"
