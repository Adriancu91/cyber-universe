#!/usr/bin/env bash
# Started by tools/test.sh before the scenario `telecomanda-reporneste` (P6-496): a fresh random key on the test disk
# (never in the repository), then the phone's side (tools/telecomanda-reporneste-test.py).
# asteapta: 20  (tools/test.sh lets the client finish after QEMU ended, P6-509)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
key="$ROOT/build/telecomanda-reporneste.cheie"
python3 -c "import secrets; print(secrets.token_urlsafe(32))" > "$key"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$key" ::/telecomanda.cheie
exec python3 "$ROOT/tools/telecomanda-reporneste-test.py" "$key" "$ROOT/build/telecomanda-reporneste.log" "$ROOT/build/serial-telecomanda-reporneste.log.live"
