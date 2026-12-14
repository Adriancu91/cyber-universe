#!/usr/bin/env bash
# After scenario `auto-lista-noua` (P6-470, C-197 note of 14 Dec 18:25): a marker left by a cut-off run of ANOTHER list
# (a reset by hand, then a new list put on the stick) no longer stops the new list: the old report gets INTRERUPT,
# the new list runs once, gets its own report and is renamed; no marker is left.
set -uo pipefail
IMG="${1:?disk image}"
t="[after-auto-lista-noua]"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "$t EȘUAT: teste.txt a rămas"; exit 1; }
echo "$files" | grep -q 'in-lucru.txt$' && { echo "$t EȘUAT: marcajul a rămas"; exit 1; }
echo "$files" | grep -qE '/teste-facut-[0-9]{8}-[0-9]{4}\.txt$' || { echo "$t EȘUAT: lista nu e redenumită"; exit 1; }
old="$(m mtype -i "$IMG@@1M" ::/auto/raport-vechi.txt 2>/dev/null)"
grep -qF "== INTRERUPT ==" <<<"$old" || { echo "$t EȘUAT: raportul vechi nu are INTRERUPT"; echo "$old"; exit 1; }
grep -qF "era deja alta lista" <<<"$old" || { echo "$t EȘUAT: raportul vechi nu spune că lista e alta"; echo "$old"; exit 1; }
rep="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
[[ -n "$rep" ]] || { echo "$t EȘUAT: lista nouă nu are raport (nu a rulat?)"; echo "$files"; exit 1; }
new="$(m mtype -i "$IMG@@1M" "::${rep#::}" 2>/dev/null)"
for want in "== bucla automata: raport Cyber Universe OS ==" "era al altei liste" "== [1/1] uptime ==" "REZULTAT: 1 rulate, 0 refuzate"; do
    grep -qF "$want" <<<"$new" || { echo "$t EȘUAT: raportul nou nu are: $want"; echo "$new" | head -40; exit 1; }
done
echo "$t ok: rularea veche notată INTRERUPT, lista nouă rulată o dată și redenumită"
