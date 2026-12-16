#!/usr/bin/env bash
# After scenario `auto-telecomanda` (P6-404, C-189 step 5): the list ran once and was closed (renamed, no marker) BEFORE
# the OS stayed on with the remote screen; the report says so; the key never reached the report.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "[after-auto-telecomanda] EȘUAT: teste.txt nu a fost redenumit"; exit 1; }
echo "$files" | grep -q 'in-lucru.txt$' && { echo "[after-auto-telecomanda] EȘUAT: marcajul in-lucru.txt a rămas (pornirea următoare ar scrie INTRERUPT)"; exit 1; }
rep="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
[[ -n "$rep" ]] || { echo "[after-auto-telecomanda] EȘUAT: lipsește raportul"; exit 1; }
text="$(m mtype -i "$IMG@@1M" "::${rep#::}" 2>/dev/null)"
for want in "dupa lista: OS-ul ramane pornit 8 s cu telecomanda" "atentie: \`telecomanda 500\`: minute intre 1 si 120" "in lucru: uptime" "== REZULTAT: 1 rulate, 0 refuzate" "auto: dupa lista: reteaua a primit adresa dupa" "auto: dupa lista: telecomanda: pornit pe" "OS-ul ramane pornit 8 s, apoi reporneste"; do
    grep -qF -- "$want" <<<"$text" || { echo "[after-auto-telecomanda] EȘUAT: raportul nu are: $want"; echo "$text" | head -40; exit 1; }
done
grep -qF "cheie-de-test-auto-telecomanda" <<<"$text" && { echo "[after-auto-telecomanda] EȘUAT: cheia apare în raport"; exit 1; }
echo "[after-auto-telecomanda] ok: lista închisă înainte, raportul spune cât rămâne pornit OS-ul, cheia nu apare"
