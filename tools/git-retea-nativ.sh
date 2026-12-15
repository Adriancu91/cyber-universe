#!/usr/bin/env bash
# PLAN-OS 4.1 (P6-468): the native test of the network part of user/src/git.rs against the real Git (needs git,
# python3, rustc). The transport is `git http-backend` run as CGI (the same server the QEMU scenario `git-retea` puts
# behind HTTPS): clone, fetch, pull (fast-forward, refused when diverged or with unsaved changes), push on an allowed
# branch (only with --da; main, another prefix, a non-fast-forward refused). Every repository written by our code
# passes `git fsck --strict` and has a clean `git status`.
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
use std::io::Write;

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

/// \`git http-backend\` as CGI: https://srv/<path> -> GIT_PROJECT_ROOT=\$SRV, PATH_INFO=/<path>/...
struct Cgi { path: String }
impl Cgi {
    fn run(&self, method: &str, info: &str, query: &str, ctype: &str, body: &[u8]) -> Result<Vec<u8>, String> {
        let mut c = std::process::Command::new("git");
        c.arg("http-backend").env("GIT_PROJECT_ROOT", std::env::var("SRV").unwrap()).env("GIT_HTTP_EXPORT_ALL", "1")
            .env("REQUEST_METHOD", method).env("PATH_INFO", format!("{}/{}", self.path, info)).env("QUERY_STRING", query)
            .env("REMOTE_USER", "test").env("REMOTE_ADDR", "127.0.0.1").env("CONTENT_TYPE", ctype)
            .env("CONTENT_LENGTH", body.len().to_string())
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        let mut ch = c.spawn().map_err(|e| e.to_string())?;
        ch.stdin.take().unwrap().write_all(body).map_err(|e| e.to_string())?;
        let out = ch.wait_with_output().map_err(|e| e.to_string())?.stdout;
        let end = out.windows(4).position(|w| w == b"\r\n\r\n").ok_or("cgi fara antet")?;
        let head = String::from_utf8_lossy(&out[..end]).to_string();
        if let Some(s) = head.lines().find(|l| l.starts_with("Status:")) { if !s.contains("200") { return Err(format!("http {}", s)); } }
        Ok(out[end + 4..].to_vec())
    }
}
impl git::Transport for Cgi {
    fn info_refs(&mut self, service: &str) -> Result<Vec<u8>, String> { self.run("GET", "info/refs", &format!("service={}", service), "", b"") }
    fn rpc(&mut self, service: &str, body: &[u8]) -> Result<Vec<u8>, String> {
        self.run("POST", service, "", &format!("application/x-{}-request", service), body) }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let dir = a[0].clone();
    let args: Vec<&str> = a[1..].iter().map(|s| s.as_str()).collect();
    let cx = git::Context { now: Some((1796500000, 120)), author: Some("Test OS <test@example.invalid>") };
    let (code, out) = match args.first().copied() {
        Some("clone" | "fetch" | "pull" | "push") => {
            let policy = git::PushPolicy { branches: vec!["os/*".into()], repos: vec!["https://srv/".into()] };
            let mut connect = |url: &str| -> Result<Cgi, String> { Ok(Cgi { path: url.trim_start_matches("https://srv").to_string() }) };
            git::net_command(StdFs, &dir, &args, &mut connect, &policy)
        }
        _ => git::command(StdFs, &dir, &args, &cx),
    };
    print!("{}", out);
    std::process::exit(code);
}
RS
rustc --edition 2021 --crate-type rlib --crate-name cyber_user -O stub.rs -o libcyber_user.rlib
rustc --edition 2021 -O -A dead_code --extern cyber_user=libcyber_user.rlib -L . main.rs -o gitnat
N="$W/gitnat"
export GIT_AUTHOR_NAME=T GIT_AUTHOR_EMAIL=t@example.invalid GIT_COMMITTER_NAME=T GIT_COMMITTER_EMAIL=t@example.invalid
export HOME="$W" GIT_CONFIG_NOSYSTEM=1 SRV="$W/srv"
fail=0
ok() { echo "  ok: $*"; }
bad() { echo "  EȘUAT: $*"; fail=1; }
expect() { # expect <code> <text in output> <cmd...>
    local want="$1" text="$2"; shift 2
    local out code=0
    out=$("$@" 2>&1) || code=$?
    if [[ "$code" != "$want" ]] || [[ "$out" != *"$text"* ]]; then bad "$* -> cod $code: $out"; else ok "$* -> $code ($(head -1 <<<"$out"))"; fi
}
clean() { # the repository written by us: fsck + clean status
    local r="$1" o
    o=$(git -C "$r" fsck --strict --no-dangling 2>&1) && [[ -z "$o" ]] || bad "$r: fsck: $o"
    o=$(git -C "$r" status --porcelain 2>&1); [[ -z "$o" ]] || bad "$r: status: $o"
}
# The server: a repository with history, a branch, deltas (gc --aggressive) and loose objects after it.
mkdir -p src "$SRV"; cd src; git init -q -b main .
python3 -c "
import random; random.seed(7)
open('mare.txt','w').write(''.join('rand %d %s\n'%(i,'x'*random.randint(1,60)) for i in range(4000)))"
mkdir -p docs/adanc; echo 'salut' > docs/adanc/a.txt; echo 'ș ț' > 'nume-ă.txt'
git add -A; git commit -qm "primul"
for k in 1 2 3; do sed -i "s/^rand $((k*7)) .*/rand $((k*7)) schimbat $k/" mare.txt; git commit -qam "pasul $k"; done
git checkout -qb os/vechi; echo vechi > vechi.txt; git add vechi.txt; git commit -qm "pe os/vechi"; git checkout -q main
git gc -q --aggressive
echo dupa > dupa-gc.txt; git add dupa-gc.txt; git commit -qm "dupa gc (liber)"
git clone -q --bare . "$SRV/proba.git"; git -C "$SRV/proba.git" config http.receivepack true
cd "$W"
echo "1. clone"
expect 0 "ramura main" "$N" x clone https://srv/proba.git "$W/c1"
clean "$W/c1"
[[ "$(git -C c1 log --format=%H main)" == "$(git -C "$SRV/proba.git" log --format=%H main)" ]] && ok "istoria main identica" || bad "istoria main"
[[ "$(git -C c1 rev-parse origin/os/vechi)" == "$(git -C "$SRV/proba.git" rev-parse os/vechi)" ]] && ok "origin/os/vechi" || bad "origin/os/vechi"
[[ "$(git -C c1 rev-parse --abbrev-ref --symbolic-full-name '@{u}')" == "origin/main" ]] && ok "main urmareste origin/main" || bad "upstream"
cmp -s c1/mare.txt src/mare.txt && cmp -s "c1/nume-ă.txt" "src/nume-ă.txt" && ok "fisierele scoase" || bad "fisierele"
expect 2 "nu e gol" "$N" x clone https://srv/proba.git "$W/c1"
echo "2. pull fast-forward"
git clone -q "$SRV/proba.git" other; cd other
sed -i 's/^rand 50 .*/rand 50 de pe alt calculator/' mare.txt; git rm -q docs/adanc/a.txt; mkdir -p nou; echo n > nou/n.txt
git add -A; git commit -qm "alt calculator 1"; echo m >> nou/n.txt; git commit -qam "alt calculator 2"; git push -q origin main; cd "$W"
expect 0 "luat de pe origin" "$N" c1 fetch
expect 0 "fast-forward" "$N" c1 pull
clean "$W/c1"
[[ "$(git -C c1 rev-parse main)" == "$(git -C other rev-parse main)" ]] && ok "main dus inainte" || bad "main dupa pull"
[[ ! -e c1/docs/adanc/a.txt && -f c1/nou/n.txt ]] && ok "fisier sters + fisier nou" || bad "fisierele dupa pull"
expect 0 "deja la zi" "$N" c1 pull
echo "3. push pe os/*"
expect 0 "ramura noua os/test" "$N" c1 ramura-noua os/test
echo "facut in OS" > c1/din-os.txt; sed -i 's/^rand 60 .*/rand 60 din OS/' c1/mare.txt
expect 0 "schimbari" "$N" c1 adauga .
expect 0 "Din OS" "$N" c1 commit -m "Din OS"
expect 1 "Repeta cu --da" "$N" c1 push
git -C "$SRV/proba.git" rev-parse -q --verify os/test >/dev/null && bad "a trimis fara --da" || ok "fara --da nimic trimis"
expect 0 "trimis os/test" "$N" c1 push --da
[[ "$(git -C "$SRV/proba.git" rev-parse os/test)" == "$(git -C c1 rev-parse os/test)" ]] && ok "os/test pe server" || bad "os/test pe server"
o=$(git -C "$SRV/proba.git" fsck --strict --no-dangling 2>&1) && [[ -z "$o" ]] && ok "fsck pe server" || bad "fsck server: $o"
[[ "$(git -C c1 rev-parse origin/os/test)" == "$(git -C c1 rev-parse os/test)" ]] && ok "origin/os/test mutat" || bad "origin/os/test"
expect 0 "nimic de trimis" "$N" c1 push --da
echo "a doua" >> c1/din-os.txt; "$N" c1 adauga . >/dev/null; "$N" c1 commit -m "A doua din OS" >/dev/null
expect 0 "1 commit-uri" "$N" c1 push --da
clean "$W/c1"
echo "4. refuzuri"
expect 1 "niciodata main" "$N" c1 push main --da
"$N" c1 ramura-noua alt/x >/dev/null
expect 1 "nu e in lista permisa" "$N" c1 push alt/x --da
expect 2 "fara force" "$N" c1 push os/test --force
git -C other fetch -q; git -C other checkout -q -b os/test origin/os/test; echo x > other/x.txt; git -C other add x.txt
git -C other commit -qm "altcineva pe os/test"; git -C other push -q origin os/test
printf 'ref: refs/heads/os/test\n' > c1/.git/HEAD
echo "local" >> c1/din-os.txt; "$N" c1 adauga . >/dev/null; "$N" c1 commit -m "Local" >/dev/null
expect 1 "REFUZAT" "$N" c1 push --da
expect 1 "s-a despartit" "$N" c1 pull
git -C other checkout -q main; echo z > other/z.txt; git -C other add z.txt; git -C other commit -qm z; git -C other push -q origin main
printf 'ref: refs/heads/main\n' > c1/.git/HEAD; "$N" c1 status >/dev/null
rm -f c1/.git/index; git -C c1 reset -q   # back to main's files (our tool has no checkout of a branch yet)
git -C c1 checkout -q -- . ; git -C c1 clean -qfd
echo murdar >> c1/mare.txt
expect 1 "nesalvate" "$N" c1 pull
git -C c1 checkout -q -- mare.txt
expect 0 "fast-forward" "$N" c1 pull
clean "$W/c1"
echo "5. depozit gol"
git init -q --bare "$SRV/gol.git"
expect 0 "depozitul e gol" "$N" x clone https://srv/gol.git "$W/c2"
o=$(git -C c2 status 2>&1) || bad "c2: $o"
if (( fail )); then echo "git-retea-nativ: EȘUAT"; exit 1; fi
echo "git-retea-nativ: OK"
