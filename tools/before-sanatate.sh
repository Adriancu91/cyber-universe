#!/usr/bin/env bash
# Started by tools/test.sh before the `sanatate` scenario (P6-TUF-47): the live panel in its test mode on
# 127.0.0.1:18464 (the guest: 10.0.2.2:18464), keeping the health reports in build/sanatate-tuf/
# (tools/after-sanatate.sh checks them).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
T="$ROOT/build/sanatate-tuf"
rm -rf "$T"
mkdir -p "$T"
exec python3 "$ROOT/tools/panou/panou.py" --test-sanatate "$T"
