#!/usr/bin/env bash
# Started by tools/test.sh before the `email-alese-refuz` scenario (P6-538): the test mail server without a trash, which
# refuses some of what is asked (`--refuz`); an invented account, no real server.
exec python3 "$(dirname "$0")/email-test-server.py" --refuz
