#!/usr/bin/env bash
# Started by tools/test.sh before the `email-proba` scenario (P6-585): the test mail server, which puts a letter sent to it
# in INBOX only 8 s later (`--intarzie 8`), as a real server takes a moment. An invented account; no real server.
exec python3 "$(dirname "$0")/email-test-server.py" --intarzie 8
