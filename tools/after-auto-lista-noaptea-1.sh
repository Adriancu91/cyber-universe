#!/usr/bin/env bash
# After scenario `auto-lista-noaptea-1` (P6-699, C-216 note of 30 Dec 15:28): the night-1 list (variant A) in one power-on:
# the copy aside is the checkpoint byte for byte, the agreement names step 117064, the checkpoint is untouched, every row ran
# once in order, the list is renamed. P6-703 (RO72-1): the list starts with `antrenare verifica-pachet` (here BUN).
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-lista-noaptea-1]"
SHA=b1c288c4d0c51aa041fb8b9244ab0f9ab9aab9d3dc2054d516fa0dbc3345d8ce
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
m mcopy -n -i "$IMG@@1M" ::/antrenare/punct-513/punct.ck "$tmp/punct.ck" </dev/null || { echo "$t EȘUAT: punct.ck lipsește"; exit 1; }
m mcopy -n -i "$IMG@@1M" ::/antrenare/deoparte/punct-513-pas117064.ck "$tmp/deoparte.ck" </dev/null || { echo "$t EȘUAT: copia deoparte lipsește"; exit 1; }
[[ "$(sha256sum < "$tmp/punct.ck" | cut -d' ' -f1)" == "$SHA" ]] || { echo "$t EȘUAT: punct.ck s-a schimbat"; exit 1; }
[[ "$(sha256sum < "$tmp/deoparte.ck" | cut -d' ' -f1)" == "$SHA" ]] || { echo "$t EȘUAT: copia deoparte nu e la octet"; exit 1; }
acord="$(m mtype -i "$IMG@@1M" ::/antrenare/punct-513/acord-punct-nou.txt 2>/dev/null)"
[[ "$acord" == "pas 117064; semnatura vocabular 16384 E 768 capete 12 straturi 12 "* ]] || { echo "$t EȘUAT: acordul: '$acord'"; exit 1; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "$t EȘUAT: teste.txt a rămas"; exit 1; }
echo "$files" | grep -qE '/teste-facut-[0-9]{8}-[0-9]{4}\.txt$' || { echo "$t EȘUAT: lista nu e redenumită"; exit 1; }
rap="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
text="$(m mtype -i "$IMG@@1M" "::${rap#::}" 2>/dev/null)"
for k in 1 2 3 4 5 6 7 8; do
    [[ "$(grep -c "^== \[$k/8\]" <<<"$text")" == 1 ]] || { echo "$t EȘUAT: rândul $k nu a rulat o dată"; exit 1; }
done
grep -qF "antrenare verifica-pachet: /disk/antrenare/pachet: BUN" <<<"$text" || { echo "$t EȘUAT: verifica-pachet nu a spus BUN"; exit 1; }
grep -qF "REZULTAT: 8 rulate, 0 refuzate" <<<"$text" || { echo "$t EȘUAT: rezumatul lipsește"; exit 1; }
echo "$t ok: copia deoparte = punct.ck la octet ($SHA), acordul pentru pasul 117064, punctul neatins, pachetul BUN, 8 / 8 rânduri o dată, lista redenumită"
