#!/usr/bin/env bash
# Before scenario `antrenare-model-pe-stick-taiat` (P6-765, RO92-1), run by tools/test.sh on the fresh stick: two renames
# `.part` -> name cut by a power loss. Model 4: cut at stage 1 (`model_513_pas_4.kgr` = the chain of the whole `.part`,
# size 0). Sum of model 6: cut at stage 2 (`model_513_pas_6.kgr.sha256` and `.sha256.part` = one file, both sized).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IMG="$1"
SRC="$ROOT/tests/disk/model-pe-stick/antrenare/punct-513"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
m mmd -i "$IMG@@1M" ::/kgr-din-os
cp "$SRC/model_513_pas_4.kgr" "$TMP/model_513_pas_4.kgr.part"
cp "$SRC/model_513_pas_6.kgr" "$TMP/model_513_pas_6.kgr"
(cd "$SRC" && sha256sum model_513_pas_6.kgr) > "$TMP/model_513_pas_6.kgr.sha256.part"
: > "$TMP/model_513_pas_4.kgr"; : > "$TMP/model_513_pas_6.kgr.sha256"
for f in model_513_pas_4.kgr.part model_513_pas_4.kgr model_513_pas_6.kgr model_513_pas_6.kgr.sha256.part model_513_pas_6.kgr.sha256; do
    m mcopy -i "$IMG@@1M" "$TMP/$f" "::/kgr-din-os/$f"
done
python3 "$ROOT/tools/fat32-taie-redenumirea.py" "$IMG" 1048576 kgr-din-os model_513_pas_4.kgr 1
python3 "$ROOT/tools/fat32-taie-redenumirea.py" "$IMG" 1048576 kgr-din-os model_513_pas_6.kgr.sha256 2
