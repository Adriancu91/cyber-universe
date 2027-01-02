#!/usr/bin/env bash
# Before scenario `auto-punte` (P6-770, C-221 (C)): the relay's address and a fresh probe key on the test disk; then
# tools/punte-test.py --lista plays the relay and claude.ai while the automatic list runs.
# asteapta: 30
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
put() { MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$1" "::/$2"; }
rm -f "$ROOT/build/auto-punte.log"
key="$ROOT/build/auto-punte.cheie"
python3 -c "import secrets; print(secrets.token_hex(32))" > "$key"
printf '# releul de proba\ntest.cyber.local:18449 10.0.2.2\n' > "$ROOT/build/auto-punte.releu"
put "$ROOT/build/auto-punte.releu" telecomanda.releu
put "$key" punte.cheie
exec python3 "$ROOT/tools/punte-test.py" "$key" "$ROOT/build/auto-punte.log" --lista
