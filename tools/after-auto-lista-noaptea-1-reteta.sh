#!/usr/bin/env bash
# After scenario `auto-lista-noaptea-1-reteta` (P6-754, RO88-1): the night-1 list whose night rows read the package without
# `--faza-bucati` (recipe 0) while `antrenare verifica-pachet` has no `--reteta 0` (recipe 1): the check is refused before the
# agreement, the two night rows did not run, no agreement was written, the checkpoint is untouched, the list is renamed.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-lista-noaptea-1-reteta]"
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
grep -qF "antrenare verifica-pachet: REFUZAT (RO88-1)" <<<"$text" || { echo "$t EȘUAT: refuzul RO88-1 lipsește din raport"; exit 1; }
grep -qF "/disk/antrenare/pachet: BUN" <<<"$text" && { echo "$t EȘUAT: verificarea a rulat (BUN)"; exit 1; }
[[ "$(grep -c "NU A RULAT: pachetul noptii REFUZAT de \`antrenare verifica-pachet\`" <<<"$text")" -ge 2 ]] || { echo "$t EȘUAT: rândurile nopții nu spun NU A RULAT"; exit 1; }
grep -q "lant: toti pasii" <<<"$text" && { echo "$t EȘUAT: un rând al plăcii a rulat"; exit 1; }
# P6-705 (RO73-2): a row refused for the package never says first that it started.
grep -qF "in lucru (inceput)" <<<"$text" && { echo "$t EȘUAT: un rând refuzat spune \"in lucru (inceput)\" (RO73-2)"; exit 1; }
grep -qF "REZULTAT: 5 rulate, 3 refuzate" <<<"$text" || { echo "$t EȘUAT: rezumatul lipsește"; exit 1; }
echo "$t ok: rețeta verificării nepotrivită cu rândurile REFUZATĂ (RO88-1), cele două rânduri ale nopții NU A RULAT, niciun acord, punctul neatins ($SHA), lista redenumită"
