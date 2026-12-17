#!/usr/bin/env bash
# Started by tools/test.sh before the `email-noi` scenario (P6-TUF-101): the same test mail server as the `email`
# scenario (tools/email-test-server.py; an invented account, no real server).
exec python3 "$(dirname "$0")/email-test-server.py"
