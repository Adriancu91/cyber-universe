#!/usr/bin/env bash
# After scenario `instaleaza-os` (P6-552): the disk starts by itself (no stick, no CD) with the version, the settings and
# the keys and the data in place; no `.nou` left behind; fsck.fat clean.
set -uo pipefail
IMG="${1:?disk image}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-instaleaza-os] EȘUAT: $*"; exit 1; }
all="$(mdir -b -/ -i "$IMG@@17M" ::/)" || fail "partitia nu se citeste"
grep -qi '\.nou$' <<< "$all" && fail "a ramas un fisier .nou"
# P6-555: the token and the permissions are on the disk too (Adrian, 19 Dec); the one-use key and a cycle's state never.
grep -qi '/github.token$' <<< "$all" && grep -qi '/hub/permite-test-placa$' <<< "$all" || fail "cheile nu au ajuns pe disc"
grep -qi 'permite-disc\|ciclu.txt\|coada-lista' <<< "$all" && fail "pe disc a ajuns ceva ce trebuia sa ramana pe stick"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
dd if="$IMG" of="$TMP/part.img" bs=1M skip=17 count=400 status=none || fail "nu pot extrage partitia"
out="$(fsck.fat -n "$TMP/part.img" 2>&1)" || { echo "$out"; fail "fsck.fat a gasit erori"; }
"$ROOT/tools/porneste-de-pe-disc.sh" "$IMG" --sata --secunde 240 --nu PANIC \
    --astept "fs: /usb: OS-ul e pornit de pe discul propriu" --astept "versiune: pornit cu os-551 proba" \
    --astept "test: instalare: pornit de pe discul instalat, cu versiunea, setarile, cheile si datele la loc OK" || fail "discul instalat nu porneste cum trebuie"
echo "[after-instaleaza-os] discul porneste singur, cu versiunea, setarile, cheile si datele; fara resturi; fsck.fat fara erori"
