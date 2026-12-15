#!/usr/bin/env bash
# After scenario `auto-ramai` (P6-459, C-198 3.2): `ramai` = no restart after the list; `antrenare roteste --pastreaza 2`
# with Adrian's key deletes the two oldest model steps (with their .ref) and nothing else.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-ramai]"
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "$t EȘUAT: teste.txt a rămas"; exit 1; }
echo "$files" | grep -q 'in-lucru.txt$' && { echo "$t EȘUAT: marcajul a rămas"; exit 1; }
models="$(m mdir -b -i "$IMG@@1M" ::/antrenare/punct-513 2>/dev/null)"
for gone in model_513_pas_100.kgr model_513_pas_100.ref model_513_pas_200.kgr; do
    echo "$models" | grep -q "/$gone\$" && { echo "$t EȘUAT: $gone a rămas"; exit 1; }
done
for kept in model_513_pas_300.kgr model_513_pas_400.kgr; do
    echo "$models" | grep -q "/$kept\$" || { echo "$t EȘUAT: $kept a fost șters"; echo "$models"; exit 1; }
done
rep="$(echo "$files" | grep '/raport-' | head -1)"
text="$(m mtype -i "$IMG@@1M" "::${rep#::}" 2>/dev/null)"
grep -qF "OS-ul ramane pornit (ramai), fara repornire" <<<"$text" || { echo "$t EȘUAT: raportul nu spune că rămâne pornit"; echo "$text"; exit 1; }
echo "$t ok: OS-ul a rămas pornit după listă; rotirea a șters pașii 100 și 200, a păstrat 300 și 400"
