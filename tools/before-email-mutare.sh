#!/usr/bin/env bash
# Started by tools/test.sh before the `email-mutare` scenario (P6-TUF-102): the test mail server of the `email`
# scenario with a trash (`--cos`: `Coș`, \Trash); an invented account, no real server.
exec python3 "$(dirname "$0")/email-test-server.py" --cos
