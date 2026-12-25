#!/usr/bin/env bash
# Started by tools/test.sh before the scenario `telecomanda-cec3` (C-211, T1): a fresh random key on the test disk (never in
# the repository), then the page's side (tools/telecomanda-cec3-test.py).
# asteapta: 20
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
key="$ROOT/build/telecomanda-cec3.cheie"
python3 -c "import secrets; print(secrets.token_urlsafe(32))" > "$key"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$key" ::/telecomanda.cheie
exec python3 "$ROOT/tools/telecomanda-cec3-test.py" "$key" "$ROOT/build/telecomanda-cec3.log" "$ROOT/build/serial-telecomanda-cec3.log.live"
