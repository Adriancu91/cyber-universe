#!/usr/bin/env bash
# P6-TUF-62: makes the test repository of scenario `git` with the real `git` on TUF (as test data, like
# fa-pdf-proba.py): tests/disk/git/git/depozit/ with its `.git` stored as `dotgit` (a folder named .git cannot be
# committed inside our repository; the test renames it). Fixed names and dates, so the ids are always the same.
# History: 3 commits and a branch os/proba, packed by `git gc` (with deltas), then a 4th loose commit; then the work
# tree is changed (a staged file, a changed file, a deleted one, new ones, an ignored one).
# Prints the outputs the scenario expects. Run again only if the test repository must change.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/tests/disk/git/git/depozit"
rm -rf "$DEST"; mkdir -p "$DEST"; cd "$DEST"
export GIT_AUTHOR_NAME=Proba GIT_AUTHOR_EMAIL=proba@example.invalid GIT_COMMITTER_NAME=Proba GIT_COMMITTER_EMAIL=proba@example.invalid
export GIT_CONFIG_NOSYSTEM=1 HOME="$(mktemp -d)" TZ=UTC
at() { export GIT_AUTHOR_DATE="$1 +0200" GIT_COMMITTER_DATE="$1 +0200"; }
git init -q -b main .
git config core.filemode false
python3 - <<'PY'
lines = ["Rand %d: %s\n" % (i, "lista de cumparaturi si alte notite " * (1 + i % 3)) for i in range(400)]
open("notite.txt", "w").write("".join(lines))
PY
mkdir -p src; printf 'fn main() {\n    println!("salut");\n}\n' > src/main.rs
printf 'de sters\n' > vechi.txt; printf 'unu\n' > pregatit.txt; printf '*.log\n' > .gitignore
git add -A; at 1764000000; git commit -qm "Primul commit"
sed -i 's/^Rand 10: .*/Rand 10: schimbat in al doilea/' notite.txt; printf '    // doi\n' >> src/main.rs
git add -A; at 1764000600; git commit -qm "Al doilea" -m "cu un corp de mesaj"
git checkout -qb os/proba; sed -i 's/^Rand 20: .*/Rand 20: pe ramura/' notite.txt; at 1764001200; git commit -qam "Pe ramura os/proba"
git checkout -q main
git gc -q --aggressive
sed -i 's/^Rand 30: .*/Rand 30: dupa impachetare/' notite.txt; at 1764001800; git commit -qam "Dupa gc (obiecte libere)"
# The work tree the OS finds:
printf 'doi\n' >> pregatit.txt; git add pregatit.txt
sed -i 's/^Rand 200: .*/Rand 200: schimbat, nepus in index/' notite.txt
rm vechi.txt; printf 'nou\n' > nou.txt; mkdir -p poze; printf 'p\n' > poze/a.txt; printf 'jurnal\n' > jurnal.log
rm -f .git/hooks/*.sample .git/description .git/COMMIT_EDITMSG; rm -rf .git/logs .git/hooks
mv .git dotgit
cd "$DEST"; mv dotgit .git
echo "== log --scurt"; git log --format='%H %s'
echo "== status --scurt"; git -c status.renames=false status --porcelain
echo "== diff"; git diff
echo "== obiecte"; git count-objects -v | grep -E '^(count|in-pack)'
mv .git dotgit
