#!/usr/bin/env bash
# Started by tools/test.sh before the `email-fisiere` scenario (P6-TUF-112): the test mail server; an invented account,
# no real server.
exec python3 "$(dirname "$0")/email-test-server.py"
