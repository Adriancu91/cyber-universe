#!/usr/bin/env bash
# After the `punte-opreste` scenario (P6-578): the harness relay saw every check pass, and the key did not reach the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
serial="$ROOT/build/serial-punte-opreste.log"
sed 's/^/[punte-opreste] /' "$ROOT/build/punte-opreste.log" 2>/dev/null | head -20
grep -q "PUNTE-FAPTA: TOATE VERIFICARILE AU TRECUT" "$ROOT/build/punte-opreste.log" || { echo "[punte-opreste] ESUAT: releul de proba nu a vazut tot ce trebuia"; exit 1; }
key="$(tr -d '[:space:]' < "$ROOT/build/punte-opreste.cheie")"
[[ -n "$key" ]] && grep -qF -- "$key" "$serial" && { echo "[punte-opreste] ESUAT: cheia apare pe portul serial"; exit 1; }
grep -qa "nu s-a oprit" "$serial" && { echo "[punte-opreste] ESUAT: calculatorul nu s-a oprit"; exit 1; }
echo "[punte-opreste] gata"
