#!/usr/bin/env bash
# After the `punte-tine` scenario (P6-562): in CI the harness relay saw everything pass; in both modes neither the key nor the
# relay's address reached the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
serial="$ROOT/build/serial-punte-tine.log"
mode="$(cat "$ROOT/build/punte-tine.mod" 2>/dev/null)"
if [[ "$mode" == laborator ]]; then
    key="$(tr -d '[:space:]' < "$PUNTE_CHEIE")"
    host="${PUNTE_RELEU%% *}"; host="${host%%:*}"
else
    key="$(tr -d '[:space:]' < "$ROOT/build/punte.cheie")"
    host="test.cyber.local"
    sed 's/^/[punte-tine] /' "$ROOT/build/punte-tine.log" 2>/dev/null | head -40
    grep -q "PUNTE-TINE: TOATE VERIFICARILE AU TRECUT" "$ROOT/build/punte-tine.log" || { echo "[punte-tine] ESUAT: releul de proba nu a vazut tot ce trebuia"; exit 1; }
fi
[[ -n "$key" ]] || { echo "[punte-tine] ESUAT: lipseste cheia de proba"; exit 1; }
grep -qF -- "$key" "$serial" && { echo "[punte-tine] ESUAT: cheia apare pe portul serial"; exit 1; }
[[ -n "$host" ]] && grep -qF -- "$host" "$serial" && { echo "[punte-tine] ESUAT: adresa releului apare pe portul serial"; exit 1; }
grep -a "test: punte-tine:" "$serial" | sed 's/^/[punte-tine] /' | tail -12
echo "[punte-tine] gata ($mode); cheia si adresa nu apar pe serial"
