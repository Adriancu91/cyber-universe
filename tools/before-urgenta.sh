#!/usr/bin/env bash
# Started by tools/test.sh before the `urgenta` scenario (P6-463, C-200): the imitation of the GitHub contents API on
# 127.0.0.1:18447 (the same as for `ghpush`; it holds `live/urgenta.md`).
exec python3 "$(dirname "$0")/ghpush-test-server.py"
