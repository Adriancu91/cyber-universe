#!/usr/bin/env bash
# P6-480: host test of the reason line tools/qemutest.py prints when a scenario fails. A small script stands in for QEMU
# (found first on PATH), so it takes a few seconds and needs no build. Also checks that the line gets through the filter of
# the TUF note (hub, laborator-tuf/ci/nota-rosu.sh: the first 4 lines with "lipseste", "PANIC", "a iesit" or "timp").
#   tools/proba-qemutest.sh [path of another qemutest.py]
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUNNER="${1:-$ROOT/tools/qemutest.py}"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
cat > "$T/qemu-system-x86_64" <<'Q'
#!/usr/bin/env bash
echo "rand bun 1"
case "$FALS" in
    atarna)  exec sleep 30 ;;
    panica)  echo "PANIC: proba de panica"; echo "rand de dupa"; exit 35 ;;
    lipsa)   exit 33 ;;
    bine)    for k in 2 3 4 5 6; do echo "rand bun $k"; done; exit 33 ;;
esac
Q
chmod +x "$T/qemu-system-x86_64"
bad=0
# case, expected exit code of the runner, then texts that must be in the 4 lines the note keeps
check() {
    local name="$1" want="$2"; shift 2
    local out rc note
    out="$(PATH="$T:$PATH" FALS="$name" python3 "$RUNNER" --iso /dev/null --log "$T/serial.log" --timeout 2 \
        --expect "rand bun 1" --expect "rand bun 2" --expect "rand bun 3" --expect "rand bun 4" --expect "rand bun 5" --expect "rand bun 6" -- 2>&1)"; rc=$?
    note="$(grep -E 'lipseste|PANIC|ESUAT:|a iesit|timp' <<< "$out" | grep -v '^\[test\] ESUAT:$' | head -4)"
    (( rc == want )) || { echo "proba-qemutest: $name: cod $rc, asteptat $want"; echo "$out"; bad=1; }
    for t in "$@"; do
        grep -qF -- "$t" <<< "$note" || { echo "proba-qemutest: $name: in nota lipseste '$t':"; echo "$note"; bad=1; }
    done
}
check atarna 1 "MOTIV: timp depasit, oprit dupa 2s" "texte gasite 1 din 6" "ultimul rand: 'rand bun 1'" "de procesor"
check panica 1 "MOTIV: QEMU a iesit cu esec raportat de nucleu (35)" "panica: 'PANIC: proba de panica'"
check lipsa 1 "MOTIV: QEMU a iesit cum trebuia" "texte gasite 1 din 6"
check bine 0
(( bad )) && exit 1
echo "proba-qemutest: OK (4 cazuri)"
