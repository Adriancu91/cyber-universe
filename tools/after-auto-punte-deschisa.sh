#!/usr/bin/env bash
# After scenario `auto-punte-deschisa` (P6-772, RO97-1): the restart asked while the list was still open was refused, and the
# list closed with its REZULTAT; the key never reached the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
serial="$ROOT/build/serial-auto-punte-deschisa.log"
sed 's/^/[auto-punte-deschisa] /' "$ROOT/build/auto-punte-deschisa.log" 2>/dev/null | head -20
grep -q "PUNTE-DESCHISA: TOATE VERIFICARILE AU TRECUT" "$ROOT/build/auto-punte-deschisa.log" || { echo "[auto-punte-deschisa] EȘUAT: releul de proba nu a vazut refuzul cat lista era deschisa"; exit 1; }
grep -q "repornesc in Cyber Universe" "$serial" && { echo "[auto-punte-deschisa] EȘUAT: repornirea ceruta prin punte a fost primita"; exit 1; }
key="$(tr -d '[:space:]' < "$ROOT/build/auto-punte-deschisa.cheie")"
[[ -n "$key" ]] && grep -qF -- "$key" "$serial" && { echo "[auto-punte-deschisa] EȘUAT: cheia apare pe portul serial"; exit 1; }
echo "[auto-punte-deschisa] ok: cat lista era deschisa dupa ultimul rand, reporneste si opreste-calculatorul refuzate; lista inchisa cu REZULTAT"
