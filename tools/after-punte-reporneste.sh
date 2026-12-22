#!/usr/bin/env bash
# After the `punte-reporneste` scenario (P6-578): the harness relay saw every check pass, and the key did not reach the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
serial="$ROOT/build/serial-punte-reporneste.log"
sed 's/^/[punte-reporneste] /' "$ROOT/build/punte-reporneste.log" 2>/dev/null | head -20
grep -q "PUNTE-FAPTA: TOATE VERIFICARILE AU TRECUT" "$ROOT/build/punte-reporneste.log" || { echo "[punte-reporneste] ESUAT: releul de proba nu a vazut tot ce trebuia"; exit 1; }
key="$(tr -d '[:space:]' < "$ROOT/build/punte-reporneste.cheie")"
[[ -n "$key" ]] && grep -qF -- "$key" "$serial" && { echo "[punte-reporneste] ESUAT: cheia apare pe portul serial"; exit 1; }
grep -qa "nu s-a oprit" "$serial" && { echo "[punte-reporneste] ESUAT: calculatorul nu s-a oprit"; exit 1; }
echo "[punte-reporneste] gata"
