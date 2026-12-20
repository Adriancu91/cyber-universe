#!/usr/bin/env bash
# After the `telecomanda` scenario (P6-399): the harness's client saw every check pass, its two PNG copies of the
# screen exist and differ (the new lines), and the key never reached the serial log.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
log="$ROOT/build/telecomanda-client.log"
sed 's/^/[telecomanda] /' "$log" 2>/dev/null | head -40
grep -q "CLIENT: TOATE VERIFICARILE AU TRECUT" "$log" || { echo "[telecomanda] ESUAT: clientul nu a vazut tot ce trebuia"; exit 1; }
for i in 1 2; do
    [[ -s "$ROOT/build/telecomanda-ecran-$i.png" ]] || { echo "[telecomanda] ESUAT: lipseste copia $i a ecranului"; exit 1; }
done
if cmp -s "$ROOT/build/telecomanda-ecran-1.png" "$ROOT/build/telecomanda-ecran-2.png"; then
    echo "[telecomanda] ESUAT: copiile ecranului sunt identice (randurile noi nu au ajuns)"; exit 1
fi
if grep -qF -- "$(cat "$ROOT/build/telecomanda-test.cheie")" "$ROOT/build/serial-telecomanda.log"; then
    echo "[telecomanda] ESUAT: cheia apare pe portul serial"; exit 1
fi
# P6-399 step 4: the one-time password is shown only on the screen (`print!`), never on the serial port / the log.
if grep -q "parola unica: " "$ROOT/build/serial-telecomanda.log"; then
    echo "[telecomanda] ESUAT: parola unica de control apare pe portul serial"; exit 1
fi
echo "[telecomanda] clientul: toate verificarile au trecut; doua copii PNG ale ecranului; cheia nu apare pe serial"
