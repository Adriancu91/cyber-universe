#!/usr/bin/env bash
# After scenario `auto-reluare` (P6-459, C-198 3.2): a list cut during a #513 training row with checkpoints goes on
# from that row (not from the start), in the same report, once; then the list ends as usual.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-reluare]"
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "$t EȘUAT: teste.txt a rămas"; exit 1; }
echo "$files" | grep -q 'in-lucru.txt$' && { echo "$t EȘUAT: marcajul a rămas"; exit 1; }
echo "$files" | grep -qE '/teste-facut-[0-9]{8}-[0-9]{4}\.txt$' || { echo "$t EȘUAT: lista nu e redenumită"; exit 1; }
[[ "$(echo "$files" | grep -c '/raport-')" == 1 ]] || { echo "$t EȘUAT: s-a scris un raport nou (reluarea trebuia în același raport)"; exit 1; }
text="$(m mtype -i "$IMG@@1M" ::/auto/raport-vechi.txt 2>/dev/null)"
grep -qF "== RELUARE 1 din 2: " <<<"$text" || { echo "$t EȘUAT: raportul nu are RELUARE"; echo "$text"; exit 1; }
grep -qF "pasul 200 din 400" <<<"$text" || { echo "$t EȘUAT: pasul punctului lipsește"; exit 1; }
grep -qF "== INTRERUPT ==" <<<"$text" && { echo "$t EȘUAT: raportul are INTRERUPT"; exit 1; }
[[ "$(grep -c '^== \[1/3\]' <<<"$text")" == 1 ]] || { echo "$t EȘUAT: rândul 1 s-a rulat din nou"; exit 1; }
[[ "$(grep -c '^== \[2/3\]' <<<"$text")" == 2 ]] || { echo "$t EȘUAT: rândul antrenării nu s-a reluat o dată"; exit 1; }
[[ "$(grep -c '^== \[3/3\]' <<<"$text")" == 1 ]] || { echo "$t EȘUAT: rândul 3 nu s-a rulat"; exit 1; }
grep -qF "REZULTAT: 2 rulate, 0 refuzate" <<<"$text" || { echo "$t EȘUAT: rezumatul lipsește"; exit 1; }
echo "$t ok: lista tăiată a continuat de la rândul antrenării (pasul 200 din 400), în același raport, o dată"
