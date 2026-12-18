#!/usr/bin/env bash
# Started by tools/test.sh before the `email-agrafa` scenario (P6-547): the test mail server with four more letters, some
# with files (an invented account, no real server).
exec python3 "$(dirname "$0")/email-test-server.py" --agrafe
