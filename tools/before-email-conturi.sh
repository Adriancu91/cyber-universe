#!/usr/bin/env bash
# Started by tools/test.sh before the `email-conturi` scenario (P6-TUF-105): the test mail server of the `email`
# scenario; both accounts of the test use it (an invented account, no real server).
exec python3 "$(dirname "$0")/email-test-server.py"
