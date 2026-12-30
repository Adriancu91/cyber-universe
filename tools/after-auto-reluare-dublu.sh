#!/usr/bin/env bash
# After scenario `auto-reluare-dublu` (R74-1, e25-revizie-motor): a list with the same #513 row twice, cut in the second, goes on
# from the second (not from the first one with the same text), in the same report, once.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-reluare-dublu]"
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "$t EȘUAT: teste.txt a rămas"; exit 1; }
echo "$files" | grep -q 'in-lucru.txt$' && { echo "$t EȘUAT: marcajul a rămas"; exit 1; }
echo "$files" | grep -qE '/teste-facut-[0-9]{8}-[0-9]{4}\.txt$' || { echo "$t EȘUAT: lista nu e redenumită"; exit 1; }
[[ "$(echo "$files" | grep -c '/raport-')" == 1 ]] || { echo "$t EȘUAT: s-a scris un raport nou (reluarea trebuia în același raport)"; exit 1; }
text="$(m mtype -i "$IMG@@1M" ::/auto/raport-vechi.txt 2>/dev/null)"
grep -qF "== RELUARE 1 din 2: " <<<"$text" || { echo "$t EȘUAT: raportul nu are RELUARE"; echo "$text"; exit 1; }
grep -qF "pasul 200 din 400" <<<"$text" || { echo "$t EȘUAT: pasul punctului lipsește"; exit 1; }
grep -qF "== INTRERUPT ==" <<<"$text" && { echo "$t EȘUAT: raportul are INTRERUPT"; exit 1; }
[[ "$(grep -c '^== \[1/4\]' <<<"$text")" == 1 ]] || { echo "$t EȘUAT: rândul 1 s-a rulat din nou"; exit 1; }
[[ "$(grep -c '^== \[2/4\]' <<<"$text")" == 1 ]] || { echo "$t EȘUAT: primul rând de antrenare s-a rulat din nou (R74-1)"; exit 1; }
[[ "$(grep -c '^== \[3/4\]' <<<"$text")" == 2 ]] || { echo "$t EȘUAT: al doilea rând de antrenare nu s-a reluat o dată"; exit 1; }
[[ "$(grep -c '^== \[4/4\]' <<<"$text")" == 1 ]] || { echo "$t EȘUAT: rândul 4 nu s-a rulat"; exit 1; }
grep -qE "^REFUZAT|NU A RULAT" <<<"$text" && { echo "$t EȘUAT: un rând e REFUZAT"; exit 1; }
grep -qF "REZULTAT: 2 rulate, 0 refuzate" <<<"$text" || { echo "$t EȘUAT: rezumatul lipsește"; exit 1; }
echo "$t ok: lista tăiată în al doilea din două rânduri identice a continuat de la el ([3/4], pasul 200 din 400), nu de la primul"
