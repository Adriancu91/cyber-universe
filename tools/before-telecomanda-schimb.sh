#!/usr/bin/env bash
# Started by tools/test.sh before the scenario `telecomanda-schimb` (C-211, T4): a fresh random key on the test disk (never in
# the repository), then the page's side (tools/telecomanda-schimb-test.py).
# asteapta: 20
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
key="$ROOT/build/telecomanda-schimb.cheie"
python3 -c "import secrets; print(secrets.token_urlsafe(32))" > "$key"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$key" ::/telecomanda.cheie
exec python3 "$ROOT/tools/telecomanda-schimb-test.py" "$key" "$ROOT/build/telecomanda-schimb.log" "$ROOT/build/serial-telecomanda-schimb.log.live"
