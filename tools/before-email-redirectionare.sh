#!/usr/bin/env bash
# Started by tools/test.sh before the `email-redirectionare` scenario (P6-TUF-104): the test mail server of the `email`
# scenario with a 4th message to several people (`--toti`); an invented account, no real server.
exec python3 "$(dirname "$0")/email-test-server.py" --toti
