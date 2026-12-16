#!/usr/bin/env bash
# P6-TUF-89 step 6: checks the disk the `calc-std` scenario wrote to (argument: the disk image): fsck.fat clean, and
# /calc-std.xlsx (written in the OS by rust_xlsxwriter) opens from Linux: every CRC right, the two sheets, the values.
set -uo pipefail
IMG="$1"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-calc-std] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
mcopy -n -i "$IMG@@1M" ::/calc-std.xlsx "$TMP/scris.xlsx" || fail "foaia /calc-std.xlsx lipsește"
python3 -I -c '
import sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
assert z.testzip() is None, "CRC gresit"
wb = z.read("xl/workbook.xml").decode("utf-8")
assert "name=\"Facturi\"" in wb and "name=\"Note\"" in wb, "foile lipsesc"
ss = z.read("xl/sharedStrings.xml").decode("utf-8")
for t in ("Client", "Sumă", "Plătit", "Data", "Țesătoria Șerban", "Ăla și ăla"):
    assert t in ss, "textul lipseste: " + t
s1 = z.read("xl/worksheets/sheet1.xml").decode("utf-8")
for t in ("<v>1234.5</v>", "<v>46000</v>", "<f>B2*2</f>", "<v>2469</v>"):
    assert t in s1, "valoarea lipseste: " + t
assert "<v>42</v>" in z.read("xl/worksheets/sheet2.xml").decode("utf-8"), "a doua foaie"
' "$TMP/scris.xlsx" || fail "foaia .xlsx scrisă în OS nu se deschide corect din Linux"
echo "[after-calc-std] fsck.fat curat, foaia .xlsx scrisă în OS trece verificarea zip din Linux (două foi, valorile la locul lor)"
