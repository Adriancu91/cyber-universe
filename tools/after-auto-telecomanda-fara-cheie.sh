#!/usr/bin/env bash
# After scenario `auto-telecomanda-fara-cheie` (P6-404): without telecomanda.cheie the OS did not stay on; the reason is
# in the report and the list was closed as usual.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "[after-auto-telecomanda-fara-cheie] EȘUAT: teste.txt nu a fost redenumit"; exit 1; }
echo "$files" | grep -q 'in-lucru.txt$' && { echo "[after-auto-telecomanda-fara-cheie] EȘUAT: marcajul a rămas"; exit 1; }
rep="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
text="$(m mtype -i "$IMG@@1M" "::${rep#::}" 2>/dev/null)"
grep -qF "telecomanda NU a pornit (telecomanda: lipseste cheia" <<<"$text" || { echo "[after-auto-telecomanda-fara-cheie] EȘUAT: motivul lipsește din raport"; echo "$text" | tail -20; exit 1; }
echo "[after-auto-telecomanda-fara-cheie] ok: fără cheie, repornirea obișnuită, motivul în raport"
