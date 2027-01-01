#!/usr/bin/env bash
# After scenario `auto-lista-timp-deoparte` (P6-757, RO89-1 of e25-revizie-os T89): the night-1 list with `timp` in front of
# `antrenare punct-deoparte`: the row is refused, so no copy was made and it counts as a NU: no agreement (T54-1), the two
# night rows did not run (RO84-2), the checkpoint is untouched, nothing was written aside.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-lista-timp-deoparte]"
SHA=b1c288c4d0c51aa041fb8b9244ab0f9ab9aab9d3dc2054d516fa0dbc3345d8ce
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
m mcopy -n -i "$IMG@@1M" ::/antrenare/punct-513/punct.ck "$tmp/punct.ck" </dev/null || { echo "$t EȘUAT: punct.ck lipsește"; exit 1; }
[[ "$(sha256sum < "$tmp/punct.ck" | cut -d' ' -f1)" == "$SHA" ]] || { echo "$t EȘUAT: punct.ck s-a schimbat"; exit 1; }
files="$(m mdir -/ -b -i "$IMG@@1M" ::/antrenare 2>/dev/null)"
echo "$files" | grep -q 'acord-punct-nou.txt' && { echo "$t EȘUAT: un acord s-a scris"; exit 1; }
echo "$files" | grep -q 'deoparte/punct-513-pas' && { echo "$t EȘUAT: o copie deoparte s-a scris"; exit 1; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
rap="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
text="$(m mtype -i "$IMG@@1M" "::${rap#::}" 2>/dev/null)"
grep -qF "REFUZAT: timp nu se pune in fata randurilor care pazesc pachetul si acordul (RO89-1)" <<<"$text" || { echo "$t EȘUAT: refuzul RO89-1 lipsește din raport"; exit 1; }
grep -qF "antrenare punct-nou: REFUZAT (T54-1)" <<<"$text" || { echo "$t EȘUAT: punct-nou nu spune REFUZAT (T54-1)"; exit 1; }
grep -qF "ACORD scris" <<<"$text" && { echo "$t EȘUAT: acordul a fost scris"; exit 1; }
[[ "$(grep -c "NU A RULAT: \`antrenare punct-deoparte\` de mai sus a spus NU" <<<"$text")" -ge 2 ]] || { echo "$t EȘUAT: rândurile nopții nu spun NU A RULAT (RO84-2)"; exit 1; }
grep -q "lant: toti pasii" <<<"$text" && { echo "$t EȘUAT: un rând al plăcii a rulat"; exit 1; }
grep -qF "REZULTAT: 5 rulate, 3 refuzate" <<<"$text" || { echo "$t EȘUAT: rezumatul lipsește"; exit 1; }
echo "$t ok: timp antrenare punct-deoparte REFUZAT (RO89-1) = NU, punct-nou REFUZAT (T54-1), rândurile nopții NU A RULAT (RO84-2), punctul neatins ($SHA), nicio copie, niciun acord"
