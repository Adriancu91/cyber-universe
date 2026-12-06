#!/usr/bin/env bash
# P6-TUF-86: checks the disk the `kgb` scenario wrote to (argument: the disk image): fsck.fat clean after the
# K.G.B. store's tests (many files created, replaced, truncated, removed), the test folders gone, and the kept store
# (/kgb) with its MANIFEST readable from Linux as JSON.
set -uo pipefail
IMG="$1"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-kgb] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
mdir -b -i "$IMG@@1M" ::/ | grep -qi "kgb-teste" && fail "dosarul testelor a rămas pe disc"
mtype -i "$IMG@@1M" ::/kgb/MANIFEST > "$TMP/MANIFEST" || fail "depozitul /kgb nu are MANIFEST"
python3 -c 'import json,sys; m=json.load(open(sys.argv[1])); assert m["format"] == 2 and m["segments"], m' "$TMP/MANIFEST" \
    || fail "MANIFEST nu e JSON-ul K.G.B. așteptat"
mdir -b -i "$IMG@@1M" ::/kgb/journal | grep -q "\.kjl" || fail "jurnalul depozitului lipsește"
# P6-TUF-87: the .docx written in the OS (zip + deflate) opens from Linux: every CRC right, the parts deflated, the text there.
mcopy -n -i "$IMG@@1M" ::/kgb-scris.docx "$TMP/scris.docx" || fail "documentul /kgb-scris.docx lipsește"
python3 -I -c '
import sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
assert z.testzip() is None, "CRC gresit"
assert all(i.compress_type == zipfile.ZIP_DEFLATED for i in z.infolist()), "parti necomprimate"
x = z.read("word/document.xml").decode("utf-8")
assert x.count("Contract de închiriere — Ștefan și Țuțu, 1 234,50 lei") == 40, "textul lipseste"
' "$TMP/scris.docx" || fail "documentul .docx scris în OS nu se deschide corect din Linux"
echo "[after-kgb] fsck.fat curat, depozitul K.G.B. de pe disc se citește din Linux (MANIFEST format 2), .docx-ul scris în OS trece verificarea zip din Linux"
