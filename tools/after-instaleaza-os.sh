#!/usr/bin/env bash
# After scenario `instaleaza-os` (P6-552): the disk starts by itself (no stick, no CD) with the version, the settings and
# the data in place; no `.nou` left behind; no key on it; fsck.fat clean.
set -uo pipefail
IMG="${1:?disk image}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-instaleaza-os] EȘUAT: $*"; exit 1; }
all="$(mdir -b -/ -i "$IMG@@17M" ::/)" || fail "partitia nu se citeste"
grep -qi '\.nou$' <<< "$all" && fail "a ramas un fisier .nou"
grep -qi 'github.token\|permite-disc' <<< "$all" && fail "o cheie a ajuns pe disc"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
dd if="$IMG" of="$TMP/part.img" bs=1M skip=17 count=400 status=none || fail "nu pot extrage partitia"
out="$(fsck.fat -n "$TMP/part.img" 2>&1)" || { echo "$out"; fail "fsck.fat a gasit erori"; }
"$ROOT/tools/porneste-de-pe-disc.sh" "$IMG" --sata --secunde 240 --nu PANIC \
    --astept "fs: /usb: OS-ul e pornit de pe discul propriu" --astept "versiune: pornit cu os-551 proba" \
    --astept "test: instalare: pornit de pe discul instalat, cu versiunea, setarile si datele la loc OK" || fail "discul instalat nu porneste cum trebuie"
echo "[after-instaleaza-os] discul porneste singur, cu versiunea, setarile si datele; fara chei, fara resturi; fsck.fat fara erori"
