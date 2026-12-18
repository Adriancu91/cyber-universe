#!/usr/bin/env bash
# Started by tools/test.sh before the `email-fisiere-capcane` scenario (P6-540): the test mail server; an invented account,
# no real server.
exec python3 "$(dirname "$0")/email-test-server.py"
