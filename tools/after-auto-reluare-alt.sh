#!/usr/bin/env bash
# After scenario `auto-reluare-alt` (P6-525): a row cut before its first checkpoint, with another row's on the disk, is
# not resumed: INTRERUPT with the reason, no RELUARE, the checkpoint on the disk untouched.
set -uo pipefail
IMG="${1:?disk image}"
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
t="[after-auto-reluare-alt]"
"$(dirname "$0")/after-auto-intrerupt.sh" "$IMG" || exit 1
text="$(m mtype -i "$IMG@@1M" ::/auto/raport-vechi.txt 2>/dev/null)"
grep -qF "e al altui rand (proba-reluare)" <<<"$text" || { echo "$t EȘUAT: raportul nu spune de ce nu s-a reluat"; echo "$text"; exit 1; }
grep -qF "== RELUARE" <<<"$text" && { echo "$t EȘUAT: raportul are RELUARE"; exit 1; }
m mtype -i "$IMG@@1M" ::/antrenare/punct-513/punct-proba.ck 2>/dev/null | cmp -s - "$(dirname "$0")/../tests/disk/auto-reluare-alt/antrenare/punct-513/punct-proba.ck" || { echo "$t EȘUAT: punctul de pe disc s-a schimbat"; exit 1; }
echo "$t ok: punctul altui rând nu se ia drept al rândului tăiat; INTRERUPT cu motivul"
