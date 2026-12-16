#!/usr/bin/env bash
# P6-TUF-95: checks the disk the `office-std` scenario wrote to (argument: the disk image): fsck.fat clean, and the four
# files Adrian's K.G.B. document modules wrote in the OS (`office-std pastreaza`), read on Linux with other tools:
#   /office/factura.xlsx   the invoice template: a valid workbook whose cells hold formulas (5.2);
#   /office/model.docx     a built-in .docx model filled in: a valid archive, the typed text with diacritics (5.1);
#   /office/oferta.pdf     the offer model made into a PDF by typst: the text, the Romanian letters (5.1);
#   /office/stampilat.pdf  a K.G.B. test PDF with a stamp annotation on each of its 4 pages (5.3).
set -uo pipefail
IMG="$1"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-office-std] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
for f in factura.xlsx model.docx oferta.pdf stampilat.pdf; do
    mcopy -n -i "$IMG@@1M" "::/office/$f" "$TMP/$f" || fail "/office/$f lipsește"
done

python3 -I - "$TMP" <<'EOF' || fail "fișierele Office"
import re, sys, zipfile
d = sys.argv[1]
for name in ("factura.xlsx", "model.docx"):
    z = zipfile.ZipFile(f"{d}/{name}")
    bad = z.testzip()
    assert bad is None, f"{name}: CRC greșit în {bad}"
x = zipfile.ZipFile(f"{d}/factura.xlsx")
sheets = [n for n in x.namelist() if re.match(r"xl/worksheets/sheet\d+\.xml$", n)]
assert sheets, "factura.xlsx: nicio foaie"
formulas = sum(len(re.findall(r"<f[ >]", x.read(n).decode())) for n in sheets)
assert formulas >= 10, f"factura.xlsx: doar {formulas} formule"
shared = x.read("xl/sharedStrings.xml").decode() if "xl/sharedStrings.xml" in x.namelist() else ""
text = shared + "".join(x.read(n).decode() for n in sheets)
assert "Factur" in text, "factura.xlsx: titlul lipsește"
doc = zipfile.ZipFile(f"{d}/model.docx").read("word/document.xml").decode()
assert "Țesătoria Șerban din Câmpina, înființată" in doc, "model.docx: textul scris lipsește"
print(f"[after-office-std] factura.xlsx: {formulas} formule; model.docx: textul cu diacritice")
EOF

info="$(pdfinfo "$TMP/oferta.pdf" 2>&1)" || { echo "$info"; fail "pdfinfo nu deschide oferta.pdf"; }
pdftotext -layout "$TMP/oferta.pdf" "$TMP/oferta.txt" 2>"$TMP/err" || { cat "$TMP/err"; fail "pdftotext oferta.pdf"; }
[[ -s "$TMP/err" ]] && { cat "$TMP/err"; fail "pdftotext a avut avertismente"; }
flat="$(tr -s ' \n' ' ' < "$TMP/oferta.txt")"
for t in "OFERTĂ COMERCIALĂ" "Kronos Global Business SRL" "RO12345678" "Școala Gimnazială „Ion Creangă” Iași" "1.673,14 lei"; do
    grep -qF -- "$t" <<<"$flat" || { cat "$TMP/oferta.txt"; fail "textul lipsește din oferta.pdf: $t"; }
done

info="$(pdfinfo "$TMP/stampilat.pdf" 2>&1)" || { echo "$info"; fail "pdfinfo nu deschide stampilat.pdf"; }
grep -q "^Pages: *4$" <<<"$info" || { echo "$info"; fail "stampilat.pdf nu are 4 pagini"; }
python3 -I - "$TMP/stampilat.pdf" <<'EOF' || fail "ștampila din stampilat.pdf"
import re, sys, zlib
raw = open(sys.argv[1], "rb").read()
# The annotations may sit in compressed object streams: look in the plain bytes and in every inflated stream.
parts = [raw]
for m in re.finditer(rb"stream\r?\n", raw):
    try:
        parts.append(zlib.decompressobj().decompress(raw[m.end():m.end() + 4_000_000]))
    except zlib.error:
        pass
n = sum(len(re.findall(rb"/Subtype\s*/Stamp", p)) for p in parts)
assert n >= 4, f"doar {n} adnotări de ștampilă"
print(f"[after-office-std] stampilat.pdf: {n} adnotări de ștampilă")
EOF
echo "[after-office-std] fsck.fat curat; foaia cu formule, .docx-ul, PDF-ul ofertei și PDF-ul ștampilat, scrise în OS, se citesc din Linux"
