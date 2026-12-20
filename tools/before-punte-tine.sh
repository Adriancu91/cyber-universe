#!/usr/bin/env bash
# Started by tools/test.sh before the `punte-tine` scenario (P6-562, C-202): puts the relay's address, the key and the time on the
# test disk; the kernel only starts the bridge and holds it.
#   For the joint probe on TUF (the lab's relay, TLS and client), before `tools/test.sh punte-tine`:
#     PUNTE_RELEU='<nume>[:port] [ip]'   the line of telecomanda.releu (e.g. `test.cyber.local:18449 10.0.2.2` for a relay on the host
#                                        behind the test certificate of tls/tests/data, or the relay's tailnet name)
#     PUNTE_CHEIE=<file>                 the probe key the relay was started with (never a real key, never in a repository)
#     PUNTE_SECUNDE=180                  how long the bridge stays up (10 ... 3600; the scenario's timeout must cover it)
#   Without PUNTE_RELEU (CI): a fresh key, tools/punte-test.py --tine plays the relay and claude.ai for 30 s.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
put() { MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$1" "::/$2"; }
rm -f "$ROOT/build/punte-tine.log" "$ROOT/build/punte-tine.mod"
if [[ -n "${PUNTE_RELEU:-}" ]]; then
    [[ -s "${PUNTE_CHEIE:-}" ]] || { echo "[punte-tine] PUNTE_CHEIE nu arata spre un fisier cu cheia de proba"; exit 1; }
    printf '# releul laboratorului (proba impreuna)\n%s\n' "$PUNTE_RELEU" > "$ROOT/build/punte-tine.releu"
    echo "${PUNTE_SECUNDE:-180}" > "$ROOT/build/punte-tine.secunde"
    put "$ROOT/build/punte-tine.releu" telecomanda.releu
    put "$PUNTE_CHEIE" punte.cheie
    put "$ROOT/build/punte-tine.secunde" punte-secunde.txt
    rm -f "$ROOT/build/punte-tine.releu"
    echo laborator > "$ROOT/build/punte-tine.mod"
    exit 0
fi
key="$ROOT/build/punte.cheie"
python3 -c "import secrets; print(secrets.token_hex(32))" > "$key"
printf '# releul de proba\ntest.cyber.local:18449 10.0.2.2\n' > "$ROOT/build/punte-tine.releu"
echo 30 > "$ROOT/build/punte-tine.secunde"
put "$ROOT/build/punte-tine.releu" telecomanda.releu
put "$key" punte.cheie
put "$ROOT/build/punte-tine.secunde" punte-secunde.txt
echo ci > "$ROOT/build/punte-tine.mod"
exec python3 "$ROOT/tools/punte-test.py" "$key" "$ROOT/build/punte-tine.log" --tine 30
