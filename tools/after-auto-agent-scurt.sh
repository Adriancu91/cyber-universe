#!/usr/bin/env bash
# After scenario `auto-agent-scurt` (P6-742): the checks of `auto-agent` (tours on the disk, the final tour in the report,
# no secret), and here the agent started before the FIRST row (a list with `ore-max`, no board test, no long job).
set -uo pipefail
IMG="${1:?disk image}"
"$(dirname "$0")/after-auto-agent.sh" "$IMG" || exit 1
m() { MTOOLS_SKIP_CHECK=1 "$@"; }
rep="$(m mdir -b -i "$IMG@@1M" ::/auto 2>/dev/null | grep -E '/raport-[0-9]{8}-[0-9]{4}\.txt$' | head -1)"
rtext="$(m mtype -i "$IMG@@1M" "::${rep#::}" 2>/dev/null)"
a=$(grep -n -F 'auto: agent veghe pornit in fundal' <<<"$rtext" | head -1 | cut -d: -f1)
b=$(grep -n -F '== [1/3] uptime ==' <<<"$rtext" | head -1 | cut -d: -f1)
[[ -n "$a" && -n "$b" ]] && (( a > b )) || { echo "[after-auto-agent-scurt] EȘUAT: agentul trebuia pornit la randul 1 (rand $a, randul 1 la $b)"; echo "$rtext" | head -30; exit 1; }
echo "[after-auto-agent-scurt] ok: agent veghe pornit la randul 1 al unei liste cu ore-max, fara test pe placa"
