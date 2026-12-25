#!/usr/bin/env bash
# After the scenario `telecomanda-cec3`: the page's side saw every check pass and the key never reached the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
log="$ROOT/build/telecomanda-cec3.log"
grep -E '^(OK|ESUAT|CLIENT)' "$log" 2>/dev/null | sed 's/^/[telecomanda-cec3] /'
grep -q "CLIENT: TOATE VERIFICARILE AU TRECUT" "$log" || { echo "[telecomanda-cec3] ESUAT: clientul nu a vazut tot ce trebuia"; tail -5 "$log"; exit 1; }
if grep -qF -- "$(cat "$ROOT/build/telecomanda-cec3.cheie")" "$ROOT/build/serial-telecomanda-cec3.log"; then
    echo "[telecomanda-cec3] ESUAT: cheia apare pe portul serial"; exit 1
fi
