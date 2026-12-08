#!/usr/bin/env bash
# Started by tools/test.sh before the `telecomanda` scenario (P6-399): a fresh random key goes on the test disk as
# /telecomanda.cheie (never in the repository), then tools/telecomanda-test.py watches the OS's screen through QEMU's
# port forward 127.0.0.1:12324 -> 2324. tools/after-telecomanda.sh checks build/telecomanda-client.log.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
key="$ROOT/build/telecomanda-test.cheie"
python3 -c "import secrets; print(secrets.token_urlsafe(32))" > "$key"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$key" ::/telecomanda.cheie
exec python3 "$ROOT/tools/telecomanda-test.py" "$key" "$ROOT/build/telecomanda-client.log" "$ROOT/build/telecomanda-ecran" "$ROOT/build/serial-telecomanda.log.live"
