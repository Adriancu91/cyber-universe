#!/usr/bin/env bash
# After scenario `desface-parquet`: the files unpacked from the invented parquet files (argument: the disk image) have the
# sums of those made by Kronos's own `construieste.py` (tests/desface-parquet/SUME.txt), the refusals left nothing, and no
# text of a document was printed.
set -uo pipefail
IMG="$1"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-desface-parquet] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
fsck.fat -n "$TMP/part.img" > "$TMP/fsck.txt" 2>&1 || { cat "$TMP/fsck.txt"; fail "fsck.fat găsește erori"; }
mcopy -n -s -i "$IMG@@1M" ::/dp/gata ::/dp/rele "$TMP/" || fail "lipsesc fișierele desfăcute"
( cd "$TMP/gata" && sha256sum --quiet -c "$ROOT/tests/desface-parquet/SUME.txt" ) || fail "alte fișiere decât cele ale lui Python"
[[ "$(find "$TMP/gata" -type f | wc -l)" == 6 ]] || fail "alte fișiere în plus: $(find "$TMP/gata" -type f)"
[[ -z "$(find "$TMP/rele" -type f)" ]] || fail "refuzurile au lăsat fișiere"
if grep -a 'desface: ' "$ROOT/build/serial-desface-parquet.log" | grep -aq 'umplutura'; then fail "un text a ajuns pe ecran"; fi
echo "[after-desface-parquet] OK: 6 fișiere = Python, refuzurile n-au lăsat nimic"
