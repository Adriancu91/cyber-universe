#!/usr/bin/env bash
# After scenario `claude-git` (PLAN-OS 4.4, P6-469): on the test Git server, the branch os/claude pushed from the OS
# after Adrian's "Da" holds Claude's commit (its message, the file it wrote, main's commit at clone time as parent),
# passes `git fsck --strict`; no other branch was made.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
S="$ROOT/build/git-retea-srv/Adriancu91/proba.git"
export GIT_CONFIG_NOSYSTEM=1 HOME="$(mktemp -d)"
fail() { echo "[after-claude-git] EȘUAT: $*"; exit 1; }
out=$(git -C "$S" fsck --strict --no-dangling 2>&1) && [ -z "$out" ] || fail "serverul: git fsck: $out"
[ "$(git -C "$S" log -1 --format='%s|%an' os/claude 2>&1)" = "Facut de Claude din OS|Test OS" ] || fail "os/claude: $(git -C "$S" log -1 --format='%s|%an' os/claude 2>&1)"
[ "$(git -C "$S" rev-parse os/claude^)" = "$(cat "$ROOT/build/git-retea-srv/main-la-clone")" ] || fail "parintele lui os/claude nu e main de la clone"
[ "$(git -C "$S" show os/claude:de-la-claude.txt)" = "scris de Claude in OS" ] || fail "de-la-claude.txt"
[ "$(git -C "$S" for-each-ref --format='%(refname)' | sort | tr '\n' ' ')" = "refs/heads/main refs/heads/os/claude refs/heads/os/vechi " ] \
    || fail "ramurile de pe server: $(git -C "$S" for-each-ref --format='%(refname)')"
echo "[after-claude-git] ok: os/claude pe server = commit-ul lui Claude, dupa Da; git fsck curat"
