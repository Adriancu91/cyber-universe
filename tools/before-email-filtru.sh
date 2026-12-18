#!/usr/bin/env bash
# Started by tools/test.sh before the `email-filtru` scenario (P6-TUF-110): the test mail server of the `email`
# scenario (an invented account, no real server).
exec python3 "$(dirname "$0")/email-test-server.py"
