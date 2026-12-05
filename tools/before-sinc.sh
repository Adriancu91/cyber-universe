#!/usr/bin/env bash
# Started by tools/test.sh before the `sinc` scenario (P6-TUF-35): TUF's half of the sync in its test mode on
# 127.0.0.1:18461 (the guest: 10.0.2.2:18461) with the public test key, over a fresh folder build/sinc-tuf/ and a
# base as if one round had already run (see sinc::self_test for the OS's half; tools/after-sinc.sh checks the end).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
T="$ROOT/build/sinc-tuf"
rm -rf "$T" "$T-stare"
mkdir -p "$T" "$T-stare"
printf 'salut de pe TUF' > "$T/din-tuf.txt"
printf 'versiunea TUF' > "$T/ambele.txt"
printf 'nou de pe TUF' > "$T/schimbat-tuf.txt"
printf 'x' > "$T/sters.txt"
sha() { printf '%s' "$1" | sha256sum | cut -d' ' -f1; }
printf '{"ambele.txt": "%s", "schimbat-tuf.txt": "%s", "sters.txt": "%s"}\n' \
    "$(sha 'versiunea veche')" "$(sha 'vechi')" "$(sha 'x')" > "$T-stare/baza.json"
exec python3 "$ROOT/tools/panou/panou.py" --test-sinc "$T"
