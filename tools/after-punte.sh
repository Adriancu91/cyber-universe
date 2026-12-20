#!/usr/bin/env bash
# After the `punte` scenario (P6-560): the relay of the harness saw every check pass, and neither the key, the relay's name nor
# the content of a file ever reached the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
log="$ROOT/build/punte.log"
serial="$ROOT/build/serial-punte.log"
sed 's/^/[punte] /' "$log" 2>/dev/null | head -80
grep -q "PUNTE: TOATE VERIFICARILE AU TRECUT" "$log" || { echo "[punte] ESUAT: releul de proba nu a vazut tot ce trebuia"; exit 1; }
[[ -s "$ROOT/build/punte.cheie" ]] || { echo "[punte] ESUAT: lipseste cheia de proba"; exit 1; }
if grep -qF -- "$(cat "$ROOT/build/punte.cheie")" "$serial"; then
    echo "[punte] ESUAT: cheia apare pe portul serial"; exit 1
fi
if grep -qE "cyber\.local|:18449|SECRET-DE-PROBA|Raport de prob" "$serial"; then
    echo "[punte] ESUAT: adresa releului sau continutul unui fisier apare pe portul serial"; exit 1
fi
echo "[punte] toate verificarile au trecut; cheia, adresa si continutul fisierelor nu apar pe serial"
