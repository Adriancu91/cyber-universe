#!/usr/bin/env bash
# Started by tools/test.sh before the `ceas` scenario (P6-TUF-22): the same SNTP test server as `ora`, 127.0.0.1:18123.
exec python3 "$(dirname "$0")/ora-test-server.py"
