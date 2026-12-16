#!/usr/bin/env bash
# Started by tools/test.sh before the `telecomanda-releu` scenario (P6-491): a fresh random key on the test disk as
# /telecomanda.cheie (never in the repository), then tools/telecomanda-releu-test.py plays the relay and the phone.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
key="$ROOT/build/telecomanda-releu.cheie"
rm -f "$ROOT/build/telecomanda-releu.log" "$ROOT/build/telecomanda-releu.png"
python3 -c "import secrets; print(secrets.token_urlsafe(32))" > "$key"
MTOOLS_SKIP_CHECK=1 mcopy -o -i "$DISK_IMG@@1M" "$key" ::/telecomanda.cheie
exec python3 "$ROOT/tools/telecomanda-releu-test.py" "$key" "$ROOT/build/telecomanda-releu.log" "$ROOT/build/telecomanda-releu.png"
