#!/usr/bin/env bash
# P6-TUF-81: before the `musafir` scenario starts QEMU (test.sh made the stick, `stick=` in the scenario)
# writes down the SHA-256 of both images; tools/after-musafir.sh compares them after the run.
set -uo pipefail
BUILD="$(cd "$(dirname "$0")/.." && pwd)/build"
STICK="$STICK_IMG"
export MTOOLS_SKIP_CHECK=1
sha256sum "$DISK_IMG" "$STICK" > "$BUILD/musafir-inainte.sha256"
exec sleep 3600   # stays until test.sh stops it
