#!/usr/bin/env bash
# After scenario `aduna-pachet` (team 25, e25-integrator): the package put together on the test disk (argument: the disk
# image) is byte for byte the whole package of night "B" (tests/aduna-pachet/SUME.txt = what `aduna_pachet` of e25-pachete
# writes on Linux from the same two folders), nothing was left half-copied, and every refusal wrote nothing.
set -uo pipefail
IMG="$1"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-aduna-pachet] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
fsck.fat -n "$TMP/part.img" > "$TMP/fsck.txt" 2>&1 || { cat "$TMP/fsck.txt"; fail "fsck.fat găsește erori"; }
mcopy -n -s -i "$IMG@@1M" ::/iesire "$TMP/" || fail "lipsește /iesire"
( cd "$TMP/iesire" && sha256sum --quiet -c "$ROOT/tests/aduna-pachet/SUME.txt" ) || fail "/iesire nu e pachetul întreg așteptat"
[[ "$(find "$TMP/iesire" -type f | wc -l)" == 6 ]] || fail "alte fișiere în /iesire: $(find "$TMP/iesire" -type f)"
for d in i-forma i2 i3 i4 i5 i6 aduna/vechi/iesire antrenare; do
    mdir -i "$IMG@@1M" "::/$d" >/dev/null 2>&1 && fail "un refuz a scris /$d"
done
mcopy -n -s -i "$IMG@@1M" ::/aduna "$TMP/" || fail "lipsește /aduna"
[[ "$(find "$TMP/aduna/plin" -type f | wc -l)" == 1 ]] || fail "s-a scris în /aduna/plin"
( cd "$ROOT/tests/disk/aduna-pachet/aduna" && find . -type f -exec sha256sum {} + ) > "$TMP/intrari.txt"
( cd "$TMP/aduna" && sha256sum --quiet -c "$TMP/intrari.txt" ) || fail "dosarele de intrare s-au schimbat"
[[ "$(find "$TMP/aduna" -type f | wc -l)" == "$(wc -l < "$TMP/intrari.txt")" ]] || fail "fișiere noi în dosarele de intrare"
echo "[after-aduna-pachet] OK: /iesire = pachetul întreg al lui B (6 fișiere, la octet), refuzurile n-au scris nimic, intrările neatinse"
