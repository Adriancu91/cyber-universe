#!/usr/bin/env bash
# Started by tools/test.sh before the `email-fereastra` scenario (P6-TUF-98): the same test mail server as the `email`
# scenario (tools/email-test-server.py, an invented account; no real server is ever used).
exec python3 "$(dirname "$0")/email-test-server.py"
