#!/usr/bin/env bash
# After the `copii-tuf` scenario (P6-TUF-41 step 3): TUF keeps 2 copies (the test keeps 2), the oldest in its trash;
# each opens with the key and has no vault, no keys, no firmware.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
T="$ROOT/build/copii-tuf"
fail() { echo "[after-copii-tuf] $1"; exit 1; }
mapfile -t got < <(cd "$T" && ls copie-*.cc 2>/dev/null)
(( ${#got[@]} == 2 )) || fail "pe TUF sunt ${#got[@]} copii, astept 2"
ls "$T"/.cos/*/copie-*.cc >/dev/null 2>&1 || fail "cea mai veche copie nu e in cosul de pe TUF"
ls "$T"/*.nou >/dev/null 2>&1 && fail "a ramas o copie pe jumatate"
printf 'cheie-de-test-copii-cyber-universe-0123456789' > "$T/.cheie"
for c in "${got[@]}"; do
    python3 "$ROOT/tools/copii-deschide.py" "$T/$c" "$T/.cheie" "$T/.x.tar" >/dev/null || fail "$c nu se deschide"
    list="$(tar -tf "$T/.x.tar")"
    grep -qE '^seif\.cus$|\.cheie$|firmware' <<<"$list" && fail "$c are seiful sau o cheie"
    grep -q '^documente/mare.bin$' <<<"$list" || fail "$c nu are documente/mare.bin"
done
rm -f "$T/.cheie" "$T/.x.tar"
echo "[after-copii-tuf] pe TUF: ${got[*]} (deschise cu cheia, fara seif / chei), cea veche in cos"
