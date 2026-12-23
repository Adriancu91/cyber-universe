#!/usr/bin/env bash
# Started by tools/test.sh before the `navigator-retea` scenario (P6-TUF-125): the test site, with its `/retea...` pages — HTTPS on 127.0.0.1:18447
# and plain HTTP on 127.0.0.1:18448, reached by the guest as 10.0.2.2.
exec python3 "$(dirname "$0")/web-test-server.py"
