#!/usr/bin/env bash
# After scenario `auto-paznic-nucleu-citit` (P6-433): at the boot after the probe's restart the old report gets the
# probe's steps and the verdict; the notes file is renamed (never deleted), the list is not run again.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/paznic-nucleu-proba.txt$' && { echo "[after-auto-paznic-nucleu-citit] EȘUAT: fișierul probei nu e redenumit"; exit 1; }
echo "$files" | grep -qE '/paznic-nucleu-proba-citit-[0-9]{8}-[0-9]{4}\.txt$' || { echo "[after-auto-paznic-nucleu-citit] EȘUAT: lipsește paznic-nucleu-proba-citit-*"; echo "$files"; exit 1; }
text="$(m mtype -i "$IMG@@1M" ::/auto/raport-vechi.txt 2>/dev/null)"
for want in "== INTRERUPT ==" "pasii probei \`paznic proba-nucleu\`" "pas 3: armat din nou" "PAZNICUL PE NUCLEU MERGE pe aceasta placa"; do
    grep -qF -- "$want" <<<"$text" || { echo "[after-auto-paznic-nucleu-citit] EȘUAT: raportul vechi nu are: $want"; echo "$text"; exit 1; }
done
[[ "$(echo "$files" | grep -c '/raport-')" == 1 ]] || { echo "[after-auto-paznic-nucleu-citit] EȘUAT: s-a scris un raport nou"; exit 1; }
echo "[after-auto-paznic-nucleu-citit] ok: raportul vechi are pașii și verdictul „PAZNICUL PE NUCLEU MERGE”"
