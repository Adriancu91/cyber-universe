#!/usr/bin/env bash
# P6-TUF-85: the test HTTP server of the `descarca` scenario on 127.0.0.1:18471 (the guest: 10.0.2.2:18471).
BUILD="$(cd "$(dirname "$0")/.." && pwd)/build"
rm -f "$BUILD/descarca-stats.json"
exec python3 "$(dirname "$0")/descarca-test-server.py" 18471 "$BUILD/descarca-stats.json"
