#!/usr/bin/env bash
# After the scenario `telecomanda-reporneste` (P6-496): the phone got every answer, the last one before the restart.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
log="$ROOT/build/telecomanda-reporneste.log"
sed 's/^/[telecomanda-reporneste] /' "$log" 2>/dev/null
grep -q "CLIENT: TOATE VERIFICARILE AU TRECUT" "$log" || { echo "[telecomanda-reporneste] ESUAT: clientul nu a vazut tot ce trebuia"; exit 1; }
