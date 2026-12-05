#!/usr/bin/env bash
# After the `sinc` scenario (P6-TUF-35): TUF's folder holds what the OS sent, and nothing was overwritten or deleted.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
T="$ROOT/build/sinc-tuf"
fail() { echo "[after-sinc] $1"; exit 1; }
[[ "$(cat "$T/din-os.txt")" == "salut de pe OS" ]] || fail "din-os.txt nu a ajuns pe TUF"
[[ "$(cat "$T/dosar/adanc.txt")" == "un fisier intr-un dosar" ]] || fail "dosar/adanc.txt nu a ajuns pe TUF"
[[ "$(cat "$T/ambele.txt")" == "versiunea TUF" ]] || fail "conflictul a suprascris ambele.txt pe TUF"
[[ "$(cat "$T/sters.txt")" == "x" ]] || fail "sters.txt a fost sters fara clic"
[[ ! -e "$T/mare.bin" ]] || fail "mare.bin (prea mare) a ajuns pe TUF"
[[ "$(stat -c %s "$T/schimbat.bin")" == "64512" ]] || fail "schimbat.bin nu are versiunea din runda 3"
ls "$T/.sinc-cos"/*/schimbat.bin >/dev/null 2>&1 || fail "versiunea veche a schimbat.bin nu e in cos"
echo "[after-sinc] dosarul de pe TUF e cum trebuie (trimise, conflict neatins, stergere in asteptare, cel mare sarit, cos)"
