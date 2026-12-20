#!/usr/bin/env bash
# Started by tools/test.sh before the `punte` scenario (P6-560): a fresh random key on the test disk (never in the repository),
# which the kernel's test puts in its place, then tools/punte-test.py plays the relay and claude.ai.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
key="$ROOT/build/punte.cheie"
rm -f "$ROOT/build/punte.log"
python3 -c "import secrets; print(secrets.token_hex(32))" > "$key"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$key" ::/cheia-puntii.txt
exec python3 "$ROOT/tools/punte-test.py" "$key" "$ROOT/build/punte.log"
