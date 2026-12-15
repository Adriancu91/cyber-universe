#!/usr/bin/env bash
# P6-TUF-62: the native test of user/src/git.rs on TUF, against the real `git` (run by hand; needs git, python3, rustc).
# Builds git.rs (+ sha1, png, arhiva, diff) for Linux with a std file system, then:
#  1. a repository with 4 commits, a branch, `git gc --aggressive` (OFS deltas) and a loose commit: log / show /
#     ramuri / a short id / status / diff equal to git's; our `adauga .` + `commit` pass `git fsck --strict` and leave
#     `git status` clean; the same history repacked with REF deltas;
#  2. 40 random repositories (random edits, deletions, new folders, some packed): status equal to git's, the diff
#     names the same files, applies backwards with `git apply -R`, is never longer than git's; add + commit accepted
#     by `git fsck` and a clean `git status`.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
U="$ROOT/user/src"
W="$(mktemp -d)"
trap 'rm -rf "$W"' EXIT
source "$HOME/.cargo/env" 2>/dev/null || true
cd "$W"
cat > stub.rs <<'RS'
pub struct DateTime { pub year: u16, pub month: u8, pub day: u8, pub hour: u8, pub minute: u8, pub second: u8 }
pub fn time() -> Option<DateTime> { None }
RS
cat > main.rs <<RS
extern crate alloc;
#[path = "$U/png.rs"] #[allow(dead_code)] mod png;
#[path = "$U/arhiva.rs"] #[allow(dead_code)] mod arhiva;
#[path = "$U/diff.rs"] #[allow(dead_code)] mod diff;
#[path = "$U/sha1.rs"] mod sha1;
#[path = "$U/git.rs"] mod git;
use std::fs;

struct StdFs;
impl git::Fs for StdFs {
    fn read(&self, p: &str) -> Option<Vec<u8>> { let m = fs::metadata(p).ok()?; if m.is_dir() { return None; } fs::read(p).ok() }
    fn write(&mut self, p: &str, d: &[u8]) -> Result<(), String> {
        let t = format!("{}.nou", p); fs::write(&t, d).map_err(|e| e.to_string())?; fs::rename(&t, p).map_err(|e| e.to_string()) }
    fn list(&self, p: &str) -> Option<Vec<(String, bool)>> {
        let mut v = Vec::new();
        for e in fs::read_dir(p).ok()? { let e = e.ok()?; v.push((e.file_name().to_string_lossy().into_owned(), e.file_type().ok()?.is_dir())); }
        Some(v) }
    fn mkdir(&mut self, p: &str) -> Result<(), String> { fs::create_dir_all(p).map_err(|e| e.to_string()) }
    fn remove(&mut self, p: &str) -> Result<(), String> { fs::remove_file(p).map_err(|e| e.to_string()) }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().map(|s| s.as_str()) == Some("--sha1") {
        let d = fs::read(&a[1]).unwrap();
        println!("{}", git::Id(sha1::sha1(&d)).hex()); return;
    }
    let dir = a[0].clone();
    let args: Vec<&str> = a[1..].iter().map(|s| s.as_str()).collect();
    let cx = git::Context { now: Some((1796500000, 120)), author: Some("Test <test@example.invalid>") };
    let (code, out) = git::command(StdFs, &dir, &args, &cx);
    print!("{}", out);
    std::process::exit(code);
}
RS
rustc --edition 2021 --crate-type rlib --crate-name cyber_user -O stub.rs -o libcyber_user.rlib
rustc --edition 2021 -O -A dead_code --extern cyber_user=libcyber_user.rlib -L . main.rs -o gitnat
cat > t1.sh <<'SH'
#!/bin/bash
# Compares the native build of git.rs with the real git on test repositories.
set -u
B=$PWD; N=$PWD/gitnat
R=$PWD/r1
rm -rf $R; mkdir -p $R; cd $R
export GIT_AUTHOR_NAME=T GIT_AUTHOR_EMAIL=t@example.invalid GIT_COMMITTER_NAME=T GIT_COMMITTER_EMAIL=t@example.invalid
git init -q -b main .
python3 -c "
import random; random.seed(1)
open('mare.txt','w').write(''.join('rand %d %s\n'%(i,'x'*random.randint(1,60)) for i in range(3000)))"
mkdir -p src/adanc; echo 'fn main() {}' > src/main.rs; printf 'fara linie noua' > src/adanc/f.txt; echo 'ș' > 'nume-ă.txt'
git add -A; GIT_COMMITTER_DATE='1700000000 +0200' GIT_AUTHOR_DATE='1700000000 +0200' git commit -qm "primul"
sed -i 's/^rand 5 .*/rand 5 SCHIMBAT/' mare.txt; echo b >> src/main.rs
git add -A; GIT_COMMITTER_DATE='1700000100 +0200' GIT_AUTHOR_DATE='1700000100 +0200' git commit -qm "al doilea
cu corp"
git checkout -qb os/proba; sed -i 's/^rand 9 .*/rand 9 RAMURA/' mare.txt; git commit -qam "pe ramura" --date='1700000200 +0200'
git checkout -q main
git gc -q --aggressive
sed -i 's/^rand 100 .*/rand 100 dupa gc/' mare.txt; git rm -q nume-ă.txt
GIT_COMMITTER_DATE='1700000300 +0200' git commit -qm "dupa gc (liber)"
fail=0
cmp_out() { if diff -u <(eval "$2") <(eval "$3") > $B/d.txt; then echo "OK   $1"; else echo "PICA $1"; head -30 $B/d.txt; fail=1; fi; }
ls .git/objects/pack/ | head -3 | sed 's/^/  pachet: /'
cmp_out "log --scurt" "git log --format='%H %s'" "$N $R log --scurt"
cmp_out "log ramura" "git log --format='%H %s' os/proba" "$N $R log --scurt os/proba"
cmp_out "log -n 2" "git log -n 2 --format='%H %s'" "$N $R log -n 2 --scurt"
for c in $(git rev-list --all); do
  cmp_out "show $c" "git -c core.quotePath=true show --no-renames --name-status --format= $c" "$N $R show $c | sed -n '/^\$/,\$p' | sed '1,/^\$/d' | sed '/^\$/d' | sed -n '/\t/p'"
done
cmp_out "ramuri" "git branch" "$N $R ramuri"
cmp_out "show prefix" "echo $(git rev-parse HEAD~1)" "$N $R show $(git rev-parse --short=6 HEAD~1) | head -1 | cut -d' ' -f2"
# status
echo nou > nou.txt; mkdir -p dosar/sub; echo x > dosar/sub/a.txt; echo '*.log' > .gitignore; echo z > ignorat.log
echo schimbat >> src/main.rs; rm src/adanc/f.txt; echo pregatit > pregatit.txt; git add pregatit.txt .gitignore
sed -i 's/^rand 2000 .*/rand 2000 in index/' mare.txt; git add mare.txt; sed -i 's/^rand 2001 .*/rand 2001 si in lucru/' mare.txt
cmp_out "status" "git -c status.renames=false status --porcelain" "$N $R status --scurt"
cmp_out "diff" "git diff" "$N $R diff"
cmp_out "diff fisier" "git diff -- mare.txt" "$N $R diff mare.txt"
# our add + commit, then the real git checks it
$N $R adauga . > /dev/null && $N $R commit -m "facut de OS" > /dev/null || { echo "PICA commit"; fail=1; }
git fsck --strict --no-dangling 2>&1 | sed 's/^/  fsck: /'
cmp_out "status curat dupa commit" "true" "git status --porcelain"
cmp_out "log dupa commit" "git log -n1 --format='%s|%an <%ae>|%at %ai'" "echo 'facut de OS|Test <test@example.invalid>|1796500000 2026-12-05 21:46:40 +0200'"
cmp_out "status nostru curat" "true" "$N $R status --scurt"
git status --porcelain --ignored | grep '!!' | sed 's/^/  git: /'
exit $fail
SH
cat > t2.sh <<'SH'
#!/bin/bash
# REF deltas, then random edits: status, diff, add + commit checked by the real git.
set -u
N=$PWD/gitnat; B=$PWD
export GIT_AUTHOR_NAME=T GIT_AUTHOR_EMAIL=t@example.invalid GIT_COMMITTER_NAME=T GIT_COMMITTER_EMAIL=t@example.invalid
rm -rf r2; cp -r r1 r2; cd r2
git -c repack.useDeltaBaseOffset=false repack -q -adf --depth=50 --window=50
refd=$(git verify-pack -v .git/objects/pack/*.idx | awk 'NF>=7 && ($2=="blob"||$2=="tree")' | wc -l)
if diff <(git log --all --format='%H %s' | sort) <(for b in main os/proba; do $N $PWD log --scurt $b; done | sort -u) >/dev/null; then echo "OK   REF delta ($refd obiecte cu delta)"; else echo "PICA REF delta"; fi
cd $B
pass=0; fails=0; same=0
for seed in $(seq 1 40); do
  R=$B/rr; rm -rf $R; mkdir $R; cd $R; git init -q -b main .
  python3 - $seed <<'PY'
import random, sys, os
r = random.Random(int(sys.argv[1]))
words = ["alfa", "beta", "if (x) {", "}", "", "fn f()", "  return 1;", "gama delta", "# titlu", "x = 3"]
def text(n): return "".join(r.choice(words) + "\n" for _ in range(n)) + (r.choice(["", "fara final"]) )
for i in range(r.randint(3, 8)):
    d = r.choice(["", "a/", "a/b/", "c/"])
    os.makedirs(d or ".", exist_ok=True)
    open(f"{d}f{i}.txt", "w").write(text(r.randint(0, 40)))
PY
  git add -A; git commit -qm "baza $seed"
  [ $((seed % 3)) = 0 ] && git gc -q
  python3 - $seed <<'PY'
import random, sys, os, glob
r = random.Random(int(sys.argv[1]) * 7)
words = ["alfa", "beta", "if (x) {", "}", "", "fn f()", "  return 1;", "gama delta", "# titlu", "x = 3", "nou"]
files = sorted(glob.glob("**/*.txt", recursive=True))
for f in files:
    k = r.random()
    if k < 0.15: os.remove(f)
    elif k < 0.6:
        lines = open(f).read().split("\n")
        for _ in range(r.randint(1, 4)):
            j = r.randint(0, len(lines))
            op = r.random()
            if op < 0.4 and lines: lines.pop(min(j, len(lines)-1))
            elif op < 0.7: lines.insert(j, r.choice(words))
            elif lines: lines[min(j, len(lines)-1)] = r.choice(words)
        open(f, "w").write("\n".join(lines))
if r.random() < 0.5: os.makedirs("nou/sub", exist_ok=True); open("nou/sub/n.txt", "w").write("n\n")
if r.random() < 0.5: open("radacina-noua.txt", "w").write("r\n")
PY
  ok=1
  diff <(git -c status.renames=false status --porcelain) <($N $R status --scurt) > $B/s.txt || { ok=0; echo "seed $seed: status"; head -5 $B/s.txt; }
  if diff <(git -c diff.indentHeuristic=false diff) <($N $R diff) > $B/d.txt; then same=$((same+1)); fi
  gl=$(git diff | grep -c '^[-+][^-+]\|^[-+]$'); ol=$($N $R diff | grep -c '^[-+][^-+]\|^[-+]$')
  [ "$ol" -le "$gl" ] || { ok=0; echo "seed $seed: diff mai lung ($ol fata de $gl)"; }
  diff <(git diff --name-only) <($N $R diff | sed -n 's|^diff --git a/\(.*\) b/.*|\1|p') >/dev/null || { ok=0; echo "seed $seed: alte fisiere in diff"; }
  $N $R diff > $B/p.diff; [ -s $B/p.diff ] && { git apply -R --check $B/p.diff 2>$B/a.txt || { ok=0; echo "seed $seed: diff-ul nostru nu se aplica"; head -3 $B/a.txt; }; }
  $N $R adauga . >/dev/null; $N $R commit -m "os $seed" >/dev/null
  [ -z "$(git status --porcelain)" ] || { ok=0; echo "seed $seed: dupa commit git vede:"; git status --porcelain | head -3; }
  git fsck --strict --no-dangling 2>&1 | grep -q . && { ok=0; echo "seed $seed: fsck"; git fsck --strict 2>&1 | head -3; }
  [ $ok = 1 ] && pass=$((pass+1)) || fails=$((fails+1))
  cd $B
done
echo "aleatoare: $pass trec, $fails pica; diff identic octet cu octet cu git: $same din 40 (restul: alta aliniere la fel de scurta, verificata cu git apply -R)"
SH
bash t1.sh && bash t2.sh
