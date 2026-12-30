#!/usr/bin/env bash
# After scenario `auto-lista-ordine` (P6-705, RO73-3 of e25-revizie-os T73): `antrenare punct-nou` placed before the list's
# `antrenare verifica-pachet` is refused: no agreement on the disk, the checkpoint untouched, the list renamed and ESUAT.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-lista-ordine]"
SHA=b1c288c4d0c51aa041fb8b9244ab0f9ab9aab9d3dc2054d516fa0dbc3345d8ce
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
m mcopy -n -i "$IMG@@1M" ::/antrenare/punct-513/punct.ck "$tmp/punct.ck" </dev/null || { echo "$t EȘUAT: punct.ck lipsește"; exit 1; }
[[ "$(sha256sum < "$tmp/punct.ck" | cut -d' ' -f1)" == "$SHA" ]] || { echo "$t EȘUAT: punct.ck s-a schimbat"; exit 1; }
m mdir -b -i "$IMG@@1M" ::/antrenare/punct-513 2>/dev/null | grep -q 'acord-punct-nou' && { echo "$t EȘUAT: s-a scris un acord"; exit 1; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "$t EȘUAT: teste.txt a rămas"; exit 1; }
echo "$files" | grep -qE '/teste-facut-[0-9]{8}-[0-9]{4}\.txt$' || { echo "$t EȘUAT: lista nu e redenumită"; exit 1; }
rap="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
text="$(m mtype -i "$IMG@@1M" "::${rap#::}" 2>/dev/null)"
for k in 1 2 3 4; do
    [[ "$(grep -c "^== \[$k/4\]" <<<"$text")" == 1 ]] || { echo "$t EȘUAT: rândul $k nu apare o dată"; exit 1; }
done
grep -qF "antrenare punct-nou: REFUZAT (RO73-3)" <<<"$text" || { echo "$t EȘUAT: punct-nou nu e refuzat în raport"; exit 1; }
grep -qF "ACORD scris" <<<"$text" && { echo "$t EȘUAT: raportul spune ACORD scris"; exit 1; }
grep -qF ": BUN: pachetul se poate folosi pentru noapte" <<<"$text" || { echo "$t EȘUAT: verifica-pachet nu a spus BUN"; exit 1; }
grep -qF "REZULTAT: 3 rulate, 1 refuzate" <<<"$text" || { echo "$t EȘUAT: rezumatul lipsește"; exit 1; }
echo "$t ok: punct-nou înaintea lui verifica-pachet REFUZAT, niciun acord, punctul neatins ($SHA), lista redenumită"
