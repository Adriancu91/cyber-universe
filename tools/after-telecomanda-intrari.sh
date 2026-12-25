#!/usr/bin/env bash
# After the scenario `telecomanda-intrari`: the page's side saw every check pass and the key never reached the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
log="$ROOT/build/telecomanda-intrari.log"
grep -E '^(OK|ESUAT|CLIENT)' "$log" 2>/dev/null | sed 's/^/[telecomanda-intrari] /'
grep -q "CLIENT: TOATE VERIFICARILE AU TRECUT" "$log" || { echo "[telecomanda-intrari] ESUAT: clientul nu a vazut tot ce trebuia"; tail -5 "$log"; exit 1; }
if grep -qF -- "$(cat "$ROOT/build/telecomanda-intrari.cheie")" "$ROOT/build/serial-telecomanda-intrari.log"; then
    echo "[telecomanda-intrari] ESUAT: cheia apare pe portul serial"; exit 1
fi
