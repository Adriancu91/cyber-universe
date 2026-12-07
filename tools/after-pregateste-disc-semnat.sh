#!/usr/bin/env bash
# P6-400 (C-188): like after-pregateste-disc-sata, checks with Linux tools the partition formatted from afar in scenario pregateste-disc-semnat
# (partition 2 of build/disc-sata-kingston.img, at sector 34816, see build.sh): mtools reads it as FAT32 with the label
# CYBERDATE and `cyber.rw`, a file written and read back by mtools. Then the image is deleted (build.sh makes it again, RAW).
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMG="$ROOT/build/disc-sata-kingston.img"
OFF=$((34816 * 512))
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-pregateste-disc-semnat] EȘUAT: $*"; rm -f "$IMG"; exit 1; }

info="$(minfo -i "$IMG@@$OFF" :: 2>&1)" || { echo "$info"; fail "minfo nu citește partiția"; }
echo "$info" | grep -q "cluster size: 64 sectors" || fail "nu are clustere de 32 KiB"
mdir -i "$IMG@@$OFF" :: 2>&1 | grep -q "CYBERDATE" || fail "eticheta CYBERDATE lipsește"
[[ "$(mtype -i "$IMG@@$OFF" ::/cyber.rw)" == "scriere permisa (pregateste-disc, C-184)" ]] || fail "cyber.rw lipsește sau are alt conținut"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
head -c 200000 /dev/urandom > "$TMP/proba.bin"
mcopy -i "$IMG@@$OFF" "$TMP/proba.bin" ::/proba.bin || fail "mtools nu poate scrie un fișier"
mcopy -i "$IMG@@$OFF" ::/proba.bin "$TMP/inapoi.bin" || fail "mtools nu poate citi fișierul scris"
cmp -s "$TMP/proba.bin" "$TMP/inapoi.bin" || fail "fișierul citit diferă"
rm -f "$IMG"
echo "[after-pregateste-disc-semnat] partiția 2 (223,5 GiB) citită de mtools (CYBERDATE, cyber.rw, clustere de 32 KiB), un fișier scris + citit de mtools"
