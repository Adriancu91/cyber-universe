#!/usr/bin/env bash
# After the `telecomanda-releu` scenario (P6-491): the relay and the phone of the harness saw every check pass, and
# neither the key nor the relay's name ever reached the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
log="$ROOT/build/telecomanda-releu.log"
serial="$ROOT/build/serial-telecomanda-releu.log"
sed 's/^/[releu] /' "$log" 2>/dev/null | head -40
grep -q "RELEU: TOATE VERIFICARILE AU TRECUT" "$log" || { echo "[releu] ESUAT: releul de proba nu a vazut tot ce trebuia"; exit 1; }
[[ -s "$ROOT/build/telecomanda-releu.png" ]] || { echo "[releu] ESUAT: lipseste copia ecranului"; exit 1; }
if grep -qF -- "$(cat "$ROOT/build/telecomanda-releu.cheie")" "$serial"; then
    echo "[releu] ESUAT: cheia apare pe portul serial"; exit 1
fi
if grep -qE "cyber\.local|:18448|semn-de-proba" "$serial"; then
    echo "[releu] ESUAT: adresa releului apare pe portul serial"; exit 1
fi
if grep -q "parola unica: " "$serial"; then
    echo "[releu] ESUAT: parola unica de control apare pe portul serial"; exit 1
fi
echo "[releu] toate verificarile au trecut; cheia, parola si adresa releului nu apar pe serial"
