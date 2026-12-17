#!/usr/bin/env bash
# Started by tools/test.sh before the `email-dosare` scenario (P6-TUF-99): the same test mail server as the `email`
# scenario (tools/email-test-server.py: INBOX, `Arhivă`, `Trimise`; an invented account, no real server).
exec python3 "$(dirname "$0")/email-test-server.py"
