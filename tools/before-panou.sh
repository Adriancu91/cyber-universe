#!/usr/bin/env bash
# Started by tools/test.sh before the `panou` scenario (P6-TUF-01 step 3): the live panel in its test mode, taking the
# OS's states on 127.0.0.1:18460 (the guest: 10.0.2.2:18460) with the public test key; 7 taken, then 410.
exec python3 "$(dirname "$0")/panou/panou.py" --test-os
