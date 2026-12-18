#!/usr/bin/env bash
# Started by tools/test.sh before the `email-clic-capcane` scenario (P6-544): the test mail server; an invented account,
# no real server.
exec python3 "$(dirname "$0")/email-test-server.py" --cos
