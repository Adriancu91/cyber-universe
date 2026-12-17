#!/usr/bin/env bash
# Started by tools/test.sh before the `email-necitite` scenario (P6-TUF-103): the test mail server of the `email`
# scenario (messages 2 and 3 of INBOX not read yet); an invented account, no real server.
exec python3 "$(dirname "$0")/email-test-server.py"
