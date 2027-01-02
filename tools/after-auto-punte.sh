#!/usr/bin/env bash
# After scenario `auto-punte` (P6-770): the harness relay was answered while the list ran; the key never reached the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
serial="$ROOT/build/serial-auto-punte.log"
sed 's/^/[auto-punte] /' "$ROOT/build/auto-punte.log" 2>/dev/null | head -20
grep -q "PUNTE-LISTA: TOATE VERIFICARILE AU TRECUT" "$ROOT/build/auto-punte.log" || { echo "[auto-punte] EȘUAT: releul de proba nu a vazut puntea in timpul listei"; exit 1; }
key="$(tr -d '[:space:]' < "$ROOT/build/auto-punte.cheie")"
[[ -n "$key" ]] && grep -qF -- "$key" "$serial" && { echo "[auto-punte] EȘUAT: cheia apare pe portul serial"; exit 1; }
echo "[auto-punte] ok: puntea a raspuns in timpul listei automate (stare: lista ruleaza; scrie refuzat)"
