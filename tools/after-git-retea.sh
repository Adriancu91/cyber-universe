#!/usr/bin/env bash
# After scenario `git-retea` (PLAN-OS 4.1, P6-468): the clone the OS wrote on the test disk and the server's bare
# repository, checked by the real git: both pass `git fsck --strict`, the clone's `git status` is clean, its main is
# the server's main (with the two commits of the "other computer", taken by pull), and the branch os/din-os on the
# server is the OS's commit, with the file written in the OS and main as its parent; main was not touched by the OS.
set -uo pipefail
IMG="$1"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
S="$ROOT/build/git-retea-srv/Adriancu91/proba.git"
export MTOOLS_SKIP_CHECK=1 GIT_CONFIG_NOSYSTEM=1
fail() { echo "[after-git-retea] EȘUAT: $*"; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export HOME="$tmp"
mcopy -s -i "$IMG@@1M" "::/proiecte/proba" "$tmp/" 2>/dev/null || fail "proiecte/proba lipsește de pe disc"
C="$tmp/proba"
out=$(git -C "$C" fsck --strict --no-dangling 2>&1) && [ -z "$out" ] || fail "clona: git fsck: $out"
st=$(git -C "$C" status --porcelain 2>&1); [ -z "$st" ] || fail "clona: git status nu e curat: $st"
out=$(git -C "$S" fsck --strict --no-dangling 2>&1) && [ -z "$out" ] || fail "serverul: git fsck: $out"
[ "$(git -C "$C" rev-parse main)" = "$(git -C "$S" rev-parse main)" ] || fail "main din clona nu e main de pe server"
[ "$(git -C "$S" log --format=%s -2 main | tr '\n' '|')" = "alt calculator 2|alt calculator 1|" ] || fail "main pe server: $(git -C "$S" log --format=%s -2 main)"
[ "$(git -C "$S" rev-parse os/din-os)" = "$(git -C "$C" rev-parse os/din-os)" ] || fail "os/din-os pe server"
[ "$(git -C "$S" log -1 --format='%s|%P' os/din-os)" = "Din OS prin retea|$(git -C "$S" rev-parse main)" ] || fail "commit-ul OS: $(git -C "$S" log -1 --format='%s|%P' os/din-os)"
[ "$(git -C "$S" show os/din-os:din-os.txt)" = "scris in Cyber Universe OS: ăîșț" ] || fail "din-os.txt pe server"
[ "$(git -C "$C" rev-parse origin/os/din-os)" = "$(git -C "$S" rev-parse os/din-os)" ] || fail "origin/os/din-os in clona"
[ "$(git -C "$S" for-each-ref --format='%(refname)' | sort | tr '\n' ' ')" = "refs/heads/main refs/heads/os/din-os refs/heads/os/vechi " ] \
    || fail "ramurile de pe server: $(git -C "$S" for-each-ref --format='%(refname)')"
echo "[after-git-retea] ok: clona și serverul trec git fsck --strict; pull a luat main, push a pus doar os/din-os"
