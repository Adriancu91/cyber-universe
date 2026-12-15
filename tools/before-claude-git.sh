#!/usr/bin/env bash
# Started by tools/test.sh before the `claude-git` scenario (PLAN-OS 4.4, P6-469): the imitation of the Claude API
# (127.0.0.1:18444) and the test Git server with its repository (127.0.0.1:18452, tools/before-git-retea.sh), both
# stopped together when test.sh stops this script.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
python3 "$ROOT/tools/claude-test-server.py" & a=$!
"$ROOT/tools/before-git-retea.sh" & b=$!
trap 'kill $a $b 2>/dev/null; pkill -P $b 2>/dev/null; exit 0' TERM INT
wait
