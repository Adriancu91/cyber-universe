#!/usr/bin/env bash
# Started by tools/test.sh before the `email-deschide` scenario (P6-TUF-113): the test mail server; an invented account,
# no real server.
exec python3 "$(dirname "$0")/email-test-server.py"
