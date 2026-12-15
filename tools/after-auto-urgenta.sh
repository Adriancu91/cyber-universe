#!/usr/bin/env bash
# After scenario `auto-urgenta` (P6-464, C-200): `ore-max` crossed in the middle of the list = the level-1 emergency stop
# by itself: the list renamed (never runs again), the marker removed, the report says why and that row 3 did not run.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-urgenta]"
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "$t EȘUAT: teste.txt a rămas"; exit 1; }
echo "$files" | grep -q 'in-lucru.txt$' && { echo "$t EȘUAT: marcajul a rămas"; exit 1; }
echo "$files" | grep -q '/teste-facut-' || { echo "$t EȘUAT: lista nu a fost redenumită"; echo "$files"; exit 1; }
rep="$(echo "$files" | grep '/raport-' | head -1)"
text="$(m mtype -i "$IMG@@1M" "::${rep#::}" 2>/dev/null)"
grep -qF "ore-max: 2 s" <<<"$text" || { echo "$t EȘUAT: raportul nu are rândul cu ore-max"; echo "$text"; exit 1; }
grep -qF "OPRIRE DE URGENTA (C-200, limita automata a listei): ore-max 2 s depasit" <<<"$text" || { echo "$t EȘUAT: raportul nu spune de ce s-a oprit"; echo "$text"; exit 1; }
grep -qF "randurile 3..3 nu se mai ruleaza" <<<"$text" || { echo "$t EȘUAT: raportul nu spune că rândul 3 nu a rulat"; echo "$text"; exit 1; }
grep -qF "[3/3]" <<<"$text" && { echo "$t EȘUAT: rândul 3 a rulat"; echo "$text"; exit 1; }
echo "$t ok: ore-max depășit -> lista oprită după rândul în lucru, închisă, motivul în raport"
