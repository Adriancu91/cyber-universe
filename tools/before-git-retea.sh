#!/usr/bin/env bash
# Started by tools/test.sh before the `git-retea` scenario (PLAN-OS 4.1, P6-468): a bare repository made by the real
# git (history, a branch os/vechi, deltas from gc --aggressive, a loose commit after it) in build/git-retea-srv, then
# the HTTPS Git server on 127.0.0.1:18452 (tools/git-test-server.py) in front of it.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
S="$ROOT/build/git-retea-srv"
rm -rf "$S"; mkdir -p "$S/Adriancu91" "$S/src"
export GIT_AUTHOR_NAME=T GIT_AUTHOR_EMAIL=t@example.invalid GIT_COMMITTER_NAME=T GIT_COMMITTER_EMAIL=t@example.invalid
export GIT_CONFIG_NOSYSTEM=1 HOME="$S"
cd "$S/src"; git init -q -b main .
python3 -c "
import random; random.seed(7)
open('mare.txt','w').write(''.join('rand %d %s\n'%(i,'x'*random.randint(1,60)) for i in range(4000)))"
mkdir -p docs/adanc; echo 'salut' > docs/adanc/a.txt; echo 'ș ț' > 'nume-ă.txt'
git add -A; git commit -qm "primul"
for k in 1 2 3; do sed -i "s/^rand $((k*7)) .*/rand $((k*7)) schimbat $k/" mare.txt; git commit -qam "pasul $k"; done
git checkout -qb os/vechi; echo vechi > vechi.txt; git add vechi.txt; git commit -qm "pe os/vechi"; git checkout -q main
git gc -q --aggressive
echo dupa > dupa-gc.txt; git add dupa-gc.txt; git commit -qm "dupa gc (liber)"
git clone -q --bare . "$S/Adriancu91/proba.git"
git -C "$S/Adriancu91/proba.git" config http.receivepack true
git -C "$S/Adriancu91/proba.git" rev-parse main > "$S/main-la-clone"
exec python3 "$ROOT/tools/git-test-server.py" "$S"
