#!/usr/bin/env bash
# Started by tools/test.sh before the `email-alese` scenario (P6-TUF-111): the test mail server with a trash
# (`--cos`); an invented account, no real server.
exec python3 "$(dirname "$0")/email-test-server.py" --cos
