#!/usr/bin/env bash
# After scenario `git` (P6-TUF-62): the repositories the OS wrote on the test disk are checked by the real `git` on
# TUF: `git fsck --strict` finds nothing, `git status` is clean (the index, the objects and the branch are right),
# and the newest commit is the one made in the OS, with the author from the settings.
set -uo pipefail
IMG="$1"
export MTOOLS_SKIP_CHECK=1 GIT_CONFIG_NOSYSTEM=1
fail() { echo "[after-git] EȘUAT: $*"; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export HOME="$tmp"
for r in depozit nou; do
    mcopy -s -i "$IMG@@1M" "::/git/$r" "$tmp/" 2>/dev/null || fail "$r lipsește de pe disc"
    cd "$tmp/$r" || fail "$r"
    [ -d .git ] || fail "$r: lipsește .git"
    out=$(git fsck --strict --no-dangling 2>&1) || fail "$r: git fsck: $out"
    [ -z "$out" ] || fail "$r: git fsck spune: $out"
    st=$(git status --porcelain 2>&1) || fail "$r: git status: $st"
    [ -z "$st" ] || fail "$r: git status nu e curat: $st"
    ls .git/index.nou .git/refs/heads/main.nou 2>/dev/null && fail "$r: au rămas fișiere .nou"
done
cd "$tmp/depozit"
[ "$(git log -1 --format='%s|%an <%ae>|%P')" = "Facut in OS|Test OS <test@example.invalid>|52e29a01ce0bd26e3d28b1b280b2956a4438bf48" ] \
    || fail "ultimul commit: $(git log -1 --format='%s|%an <%ae>|%P')"
[ "$(git show --name-status --format= HEAD | sort | tr '\t\n' ' ')" = "A nou.txt A poze/a.txt D vechi.txt M notite.txt M pregatit.txt " ] \
    || fail "commit-ul OS a schimbat altceva: $(git show --name-status --format= HEAD | tr '\t\n' ' ')"
[ "$(git rev-parse os/proba)" = "94ee7f62bb6528c0f03b6926d8fe072175c20281" ] || fail "ramura os/proba s-a schimbat"
git check-ignore -q jurnal.log || fail "jurnal.log nu mai e ignorat"
git ls-files --error-unmatch jurnal.log >/dev/null 2>&1 && fail "jurnal.log a intrat in commit"
cd "$tmp/nou"
[ "$(git log --format='%s' | tr '\n' '|')" = "Primul din OS|" ] || fail "depozitul nou: $(git log --format=%s)"
[ "$(git show HEAD:salut.txt)" = "salut din OS" ] || fail "depozitul nou: salut.txt"
[ "$(git symbolic-ref HEAD)" = "refs/heads/main" ] || fail "depozitul nou: HEAD"
echo "[after-git] ok: git fsck --strict și git status curate pe ambele depozite scrise de OS"
