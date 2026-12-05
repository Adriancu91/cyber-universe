#!/usr/bin/env bash
# Started by tools/test.sh before the `copii-tuf` scenario (P6-TUF-41 step 3): the panel takes the copies on
# 127.0.0.1:18463 (the guest: 10.0.2.2:18463) with the public test key, keeps 2 in build/copii-tuf/.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
T="$ROOT/build/copii-tuf"
rm -rf "$T"; mkdir -p "$T"
exec python3 "$ROOT/tools/panou/panou.py" --test-copii "$T"
