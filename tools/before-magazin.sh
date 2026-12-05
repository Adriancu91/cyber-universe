#!/usr/bin/env bash
# Started by tools/test.sh before the `magazin` scenario (P6-TUF-26): the imitation of the store catalog host (HTTPS on
# 127.0.0.1:18447, reached by the guest as 10.0.2.2).
exec python3 "$(dirname "$0")/magazin-test-server.py"
