#!/usr/bin/env bash
# Started by tools/test.sh before the `punte-opreste` scenario (P6-578, C-206 p. 2): the relay's address and a fresh key on the
# test disk (never in a repository); tools/punte-test.py --fapta opreste-calculatorul plays the relay and claude.ai.
# asteapta: 10  (tools/test.sh lets the harness write its last line after QEMU ended, P6-509)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
put() { MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$1" "::/$2"; }
rm -f "$ROOT/build/punte-opreste.log"
key="$ROOT/build/punte-opreste.cheie"
python3 -c "import secrets; print(secrets.token_hex(32))" > "$key"
printf '# releul de proba\ntest.cyber.local:18449 10.0.2.2\n' > "$ROOT/build/punte-opreste.releu"
put "$ROOT/build/punte-opreste.releu" telecomanda.releu
put "$key" punte.cheie
exec python3 "$ROOT/tools/punte-test.py" "$key" "$ROOT/build/punte-opreste.log" --fapta opreste-calculatorul
