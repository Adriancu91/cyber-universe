#!/usr/bin/env bash
# Started by tools/test.sh before the `aplicatii` scenario (P6-TUF-43): the live panel in its test mode on
# 127.0.0.1:18462 (the guest: 10.0.2.2:18462): it gives `arata settings`, then `arata putere` (the kernel must refuse
# it), and keeps the pictures in build/aplicatii-tuf/ (tools/after-aplicatii.sh checks them).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
T="$ROOT/build/aplicatii-tuf"
rm -rf "$T"
mkdir -p "$T"
exec python3 "$ROOT/tools/panou/panou.py" --test-aplicatii "$T"
