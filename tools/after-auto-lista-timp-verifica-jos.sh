#!/usr/bin/env bash
# After scenario `auto-lista-timp-verifica-jos` (P6-757, RO89-1 of e25-revizie-os T89): the night-1 list with `timp` in front of
# `antrenare verifica-pachet`: the row is refused (the list's guards would not see it behind `timp`), so there is no verdict:
# the two night rows did not run, no agreement was written, the checkpoint is untouched, the list is renamed.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-lista-timp-verifica-jos]"
SHA=b1c288c4d0c51aa041fb8b9244ab0f9ab9aab9d3dc2054d516fa0dbc3345d8ce
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
m mcopy -n -i "$IMG@@1M" ::/antrenare/punct-513/punct.ck "$tmp/punct.ck" </dev/null || { echo "$t EȘUAT: punct.ck lipsește"; exit 1; }
[[ "$(sha256sum < "$tmp/punct.ck" | cut -d' ' -f1)" == "$SHA" ]] || { echo "$t EȘUAT: punct.ck s-a schimbat"; exit 1; }
m mdir -b -i "$IMG@@1M" ::/antrenare/punct-513 2>/dev/null | grep -q 'acord-punct-nou.txt' && { echo "$t EȘUAT: s-a scris un acord"; exit 1; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "$t EȘUAT: teste.txt a rămas"; exit 1; }
echo "$files" | grep -qE '/teste-facut-[0-9]{8}-[0-9]{4}\.txt$' || { echo "$t EȘUAT: lista nu e redenumită"; exit 1; }
rap="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
text="$(m mtype -i "$IMG@@1M" "::${rap#::}" 2>/dev/null)"
for k in 1 2 3 4 5 6 7 8; do
    [[ "$(grep -c "^== \[$k/8\]" <<<"$text")" == 1 ]] || { echo "$t EȘUAT: rândul $k nu apare o dată"; exit 1; }
done
grep -qF "REFUZAT: timp nu se pune in fata randurilor care pazesc pachetul si acordul (RO89-1)" <<<"$text" || { echo "$t EȘUAT: refuzul RO89-1 lipsește din raport"; exit 1; }
grep -qF "verificarea pachetului NU a rulat (RO89-1)" <<<"$text" || { echo "$t EȘUAT: rândul RO89-1 al verificării lipsește"; exit 1; }
grep -qF "ACORD scris" <<<"$text" && { echo "$t EȘUAT: acordul a fost scris"; exit 1; }
grep -qF "/disk/antrenare/pachet: BUN" <<<"$text" && { echo "$t EȘUAT: verificarea a rulat (BUN)"; exit 1; }
[[ "$(grep -c "NU A RULAT: pachetul noptii REFUZAT de \`antrenare verifica-pachet\`" <<<"$text")" -ge 2 ]] || { echo "$t EȘUAT: rândurile nopții nu spun NU A RULAT"; exit 1; }
grep -q "lant: toti pasii" <<<"$text" && { echo "$t EȘUAT: un rând al plăcii a rulat"; exit 1; }
# P6-705 (RO73-2): a row refused for the package never says first that it started.
grep -qF "in lucru (inceput)" <<<"$text" && { echo "$t EȘUAT: un rând refuzat spune \"in lucru (inceput)\" (RO73-2)"; exit 1; }
grep -qF "antrenare punct-nou: REFUZAT (RO73-3)" <<<"$text" || { echo "$t EȘUAT: refuzul RO73-3 al lui punct-nou lipsește (RO90-1)"; exit 1; }
grep -qF "REZULTAT: 4 rulate, 4 refuzate" <<<"$text" || { echo "$t EȘUAT: rezumatul lipsește"; exit 1; }
echo "$t ok: punct-nou REFUZAT (RO73-3) înaintea lui timp antrenare verifica-pachet (RO90-1), acesta REFUZAT (RO89-1), cele două rânduri ale nopții NU A RULAT, niciun acord, punctul neatins ($SHA), lista redenumită"
