#!/usr/bin/env bash
# P6-TUF-89 step 6b: checks the disk the `pdf-std` scenario wrote to (argument: the disk image): fsck.fat clean, and
# /pdf-std.pdf (made in the OS by typst from /doc/factura.typ) read on Linux: 2 A4 pages, the title, the Romanian
# letters (the Go font, embedded), the sums the document computed, the note it read from its folder.
set -uo pipefail
IMG="$1"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-pdf-std] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a găsit erori"
fi
echo "$out" | grep -qi "differ\|lost\|wrong\|free cluster summary" && { echo "$out"; fail "fsck.fat: avertismente"; }
mdir -b -i "$IMG@@1M" ::/ | grep -qi "iesire.pdf" && fail "un PDF a fost scris după o eroare"
mcopy -n -i "$IMG@@1M" ::/pdf-std.pdf "$TMP/f.pdf" || fail "/pdf-std.pdf lipsește"
info="$(pdfinfo "$TMP/f.pdf" 2>&1)" || { echo "$info"; fail "pdfinfo nu deschide PDF-ul"; }
grep -q "^Pages: *2$" <<<"$info" || { echo "$info"; fail "nu are 2 pagini"; }
grep -q "^Title: *Factura 7$" <<<"$info" || { echo "$info"; fail "titlul lipsește"; }
grep -q "^Page size: *595.276 x 841.89 pts (A4)" <<<"$info" || { echo "$info"; fail "pagina nu e A4"; }
pdffonts "$TMP/f.pdf" | grep -q "Go" || fail "fontul Go nu e în PDF"
pdftotext -layout "$TMP/f.pdf" "$TMP/f.txt" 2>"$TMP/err" || { cat "$TMP/err"; fail "pdftotext"; }
[[ -s "$TMP/err" ]] && { cat "$TMP/err"; fail "pdftotext a avut avertismente"; }
for t in "Factură nr. 7" "Țesătoria Șerban" "Ăla și ăla" "Pânză" "751.5" "120" "921.5 lei" "(3 produse)" \
         "Plata în 30 de zile, în contul știut." "Pagina a doua" "Rândul 3"; do
    grep -qF -- "$t" "$TMP/f.txt" || { cat "$TMP/f.txt"; fail "textul lipsește din PDF: $t"; }
done
grep -qE "^ *1 ?/ ?2$" "$TMP/f.txt" && grep -qE "^ *2 ?/ ?2$" "$TMP/f.txt" || fail "numerele paginilor lipsesc"
grep -qE "Data: 20[0-9]{2}-[0-9]{2}-[0-9]{2}" "$TMP/f.txt" || fail "data lipsește"
echo "[after-pdf-std] fsck.fat curat, PDF-ul făcut în OS se citește din Linux (2 pagini A4, fontul Go, diacriticele, sumele, nota)"
