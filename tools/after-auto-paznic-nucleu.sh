#!/usr/bin/env bash
# After scenario `auto-paznic-nucleu` (P6-433): the probe wrote its steps to the stick before freezing processor 0,
# the watching processor restarted the machine; the marker stays (the next boot ends the list as INTRERUPT).
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q 'in-lucru.txt$' || { echo "[after-auto-paznic-nucleu] EȘUAT: lipsește marcajul in-lucru.txt"; exit 1; }
text="$(m mtype -i "$IMG@@1M" ::/auto/paznic-nucleu-proba.txt 2>/dev/null)"
for want in "pas 1: armat si hranit 25 s, nicio repornire" "pas 2: oprit, 15 s fara hranire" "pas 3: armat din nou (~10 s); nucleul 0 ingheata"; do
    grep -qF -- "$want" <<<"$text" || { echo "[after-auto-paznic-nucleu] EȘUAT: pașii probei nu au: $want"; echo "$text"; exit 1; }
done
grep -qF "NU a repornit" <<<"$text" && { echo "[after-auto-paznic-nucleu] EȘUAT: proba a scris că nu a repornit"; exit 1; }
rep="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
rtext="$(m mtype -i "$IMG@@1M" "::${rep#::}" 2>/dev/null)"
grep -qF "in lucru: paznic proba-nucleu" <<<"$rtext" || { echo "[after-auto-paznic-nucleu] EȘUAT: raportul nu are „in lucru: paznic proba-nucleu”"; echo "$rtext"; exit 1; }
echo "[after-auto-paznic-nucleu] ok: cei 3 pași pe stick, marcajul a rămas, repornirea a venit de la nucleul de pază"
