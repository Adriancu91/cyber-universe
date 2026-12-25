#!/usr/bin/env bash
# After the scenario `telecomanda-schimb`: the page's side saw every check pass and the key never reached the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
log="$ROOT/build/telecomanda-schimb.log"
grep -E '^(OK|ESUAT|CLIENT)' "$log" 2>/dev/null | sed 's/^/[telecomanda-schimb] /'
grep -q "CLIENT: TOATE VERIFICARILE AU TRECUT" "$log" || { echo "[telecomanda-schimb] ESUAT: clientul nu a vazut tot ce trebuia"; tail -5 "$log"; exit 1; }
if grep -qF -- "$(cat "$ROOT/build/telecomanda-schimb.cheie")" "$ROOT/build/serial-telecomanda-schimb.log"; then
    echo "[telecomanda-schimb] ESUAT: cheia apare pe portul serial"; exit 1
fi
