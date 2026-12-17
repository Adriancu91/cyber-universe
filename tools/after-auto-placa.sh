#!/usr/bin/env bash
# After scenario `auto-placa` (P6-139, C-158 point 5): four board tests in one power-on (pretend chain), each with its own
# report; the first "recovers", the next ones "reset"; the fourth fails and the fifth is refused.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
files="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null)"
echo "$files" | grep -q '/teste.txt$' && { echo "[after-auto-placa] EȘUAT: teste.txt nu a fost redenumit"; exit 1; }
mapfile -t reps < <(echo "$files" | grep -E '/ciclu-auto-[0-9]{8}-[0-9]{4}(-[0-9]+)?\.txt$' | sort)
(( ${#reps[@]} == 4 )) || { echo "[after-auto-placa] EȘUAT: trebuiau 4 rapoarte ciclu-auto, sunt ${#reps[@]}"; echo "$files"; exit 1; }
all=""
for r in "${reps[@]}"; do all+="$(m mtype -i "$IMG@@1M" "::${r#::}" 2>/dev/null)"$'\n'; done
for n in 1 2 3 4; do
    grep -qF "testul pe placa nr. $n in aceasta pornire, cel mult 4" <<<"$all" || { echo "[after-auto-placa] EȘUAT: lipsește raportul testului nr. $n"; exit 1; }
done
grep -qF -- "-- gpu recupereaza (SIMULARE)" <<<"$all" || { echo "[after-auto-placa] EȘUAT: primul test fără gpu recupereaza"; exit 1; }
(( $(grep -c "gpu recupereaza SARIT" <<<"$all") == 3 )) || { echo "[after-auto-placa] EȘUAT: testele 2-4 trebuiau cu resetul din interior"; exit 1; }
# P6-413 (C191-4): test 3 (`--sim-e10`) stops at i7-citit with E10 recognized; the row runs exactly once more and passes.
(( $(grep -c -- "-- E10 la i7-citit (P6-413): o singura reincercare a randului" <<<"$all") == 1 )) || { echo "[after-auto-placa] EȘUAT: reincercarea E10 trebuia o data"; exit 1; }
grep -qF -- "REZULTAT TEST PLACA: testul pe placa nr. 3 in aceasta pornire (cu resetul din interior): rezultat lant: toti pasii au trecut (SIMULARE) (E10 la prima incercare, reincercat o data: rezultat lant: oprit la i7-citit (SIMULARE); E10 recunoscut" <<<"$all" || { echo "[after-auto-placa] EȘUAT: rezultatul testului 3 dupa E10"; grep -F "nr. 3" <<<"$all"; exit 1; }
rep="$(echo "$files" | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
text="$(m mtype -i "$IMG@@1M" "::${rep#::}" 2>/dev/null)"
for want in "== [2/7] test-placa-sim --gresit ==" "REFUZAT: forma corecta" "== [6/7] test-placa-sim ==" "REFUZAT: placa nu a revenit" \
            "REZULTAT TEST PLACA: testul pe placa nr. 4 in aceasta pornire (cu resetul din interior): rezultat lant: oprit la resetul din interior" \
            "== REZULTAT: 4 rulate, 3 refuzate" "teste pe placa pornite: 4" \
            "in lucru (inceput): test-placa-sim" "test-placa nr. 1: testul s-a intors (rezultat lant: toti pasii au trecut (SIMULARE)); scriu copia raportului (P6-444)"; do
    grep -qF -- "$want" <<<"$text" || { echo "[after-auto-placa] EȘUAT: raportul listei nu are: $want"; echo "$text" | head -80; exit 1; }
done
# P6-236: each refused board line has its own `ciclu-auto-…-refuzat.txt` (it goes to the hub with the others), with why.
mapfile -t refs < <(echo "$files" | grep -E '/ciclu-auto-[0-9]{8}-[0-9]{4}-refuzat(-[0-9]+)?\.txt$' | sort)
(( ${#refs[@]} == 3 )) || { echo "[after-auto-placa] EȘUAT: trebuiau 3 rapoarte ciclu-auto-…-refuzat, sunt ${#refs[@]}"; echo "$files"; exit 1; }
rtext=""
for r in "${refs[@]}"; do rtext+="$(m mtype -i "$IMG@@1M" "::${r#::}" 2>/dev/null)"$'\n'; done
for want in "randul [2/7]: test-placa-sim --gresit" "de ce: \`--gresit\` nu e o optiune cunoscuta" "randul [6/7]: test-placa-sim" "REFUZAT: placa nu a revenit" "randul [7/7]: test-placa-sim --baza" "\`--faza-bucati\` (P6-519) cere \"da\" separat al lui Adrian" "nimic nu s-a scris in placa; restul listei a continuat."; do
    grep -qF -- "$want" <<<"$rtext" || { echo "[after-auto-placa] EȘUAT: rapoartele refuzurilor nu au: $want"; echo "$rtext"; exit 1; }
done
grep -qF -- "REFUZAT, de ce: \`--gresit\` nu e o optiune cunoscuta" <<<"$text" || { echo "[after-auto-placa] EȘUAT: raportul listei fără motivul refuzului"; exit 1; }
echo "[after-auto-placa] ok: 4 teste pe placa intr-o pornire, ${#reps[@]} rapoarte, E10 reincercat o data, al cincilea refuzat, faza pe bucati refuzata (P6-519)"
