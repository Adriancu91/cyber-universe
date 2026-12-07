#!/usr/bin/env bash
# After scenario `auto-panica` (P6-391): a panic in the middle of the automatic list restarted the machine by itself (no
# more halting forever with nobody at the screen). The report stops at the command that panicked; the list and the marker
# stay, so the next boot from the stick ends it as INTRERUPT.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q 'in-lucru.txt$' || { echo "[after-auto-panica] EȘUAT: lipsește marcajul in-lucru.txt"; exit 1; }
echo "$files" | grep -q '/teste.txt$' || { echo "[after-auto-panica] EȘUAT: lista nu mai e (trebuia să rămână pentru INTRERUPT)"; exit 1; }
rep="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
[[ -n "$rep" ]] || { echo "[after-auto-panica] EȘUAT: lipsește raportul"; exit 1; }
text="$(m mtype -i "$IMG@@1M" "::${rep#::}" 2>/dev/null)"
for want in "== [1/3] uptime ==" "== heap inainte:" "-- gata in" "in lucru: test-panica"; do
    grep -qF -- "$want" <<<"$text" || { echo "[after-auto-panica] EȘUAT: raportul nu are: $want"; echo "$text"; exit 1; }
done
grep -qF "REZULTAT" <<<"$text" && { echo "[after-auto-panica] EȘUAT: lista cu panică nu trebuia să ajungă la REZULTAT"; exit 1; }
echo "[after-auto-panica] ok: panica din listă a repornit mașina; raportul se oprește la „in lucru: test-panica”, marcajul a rămas"
