#!/usr/bin/env bash
# Started by tools/test.sh before the `email` scenario (P6-TUF-97): the test mail server, IMAP on 127.0.0.1:18453 and
# SMTP on 127.0.0.1:18454 (TLS 1.3, certificate for test.cyber.local from tls/tests/data), reached by the guest as
# 10.0.2.2. An invented account; no real server is ever used.
exec python3 "$(dirname "$0")/email-test-server.py"
