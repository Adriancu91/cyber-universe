#!/usr/bin/env bash
# P6-TUF-89 (D-018): builds the programs that use Rust's real std on Cyber Universe OS.
# 1. build/std-cyber/library-<nightly>-<patch hash> = the `library/` of the pinned nightly (std-cyber/NIGHTLY, its rust-src component)
#    with std-cyber/std.patch applied (our layer `sys/*/cyber` + the lines where std picks the OS). Made once per
#    patch and nightly.
# 2. cargo -Zbuild-std builds std from that copy (cargo's __CARGO_TESTS_ONLY_SRC_ROOT points it there) and the
#    programs in std-cyber/<name>/; the binaries end in build/std-cyber/bin/.
#   tools/std-cyber.sh                 every program
#   tools/std-cyber.sh hello-std ...   only these (tools/build.sh: P6-505)
set -euo pipefail
export LC_ALL=C.UTF-8
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/build/std-cyber"
NIGHTLY="$(cat "$ROOT/std-cyber/NIGHTLY")"
PROGRAMS=("$@")
[[ $# -gt 0 ]] || PROGRAMS=(hello-std kgb-std calc-std pdf-std office-std)

rustup toolchain list | grep -q "^$NIGHTLY" || rustup toolchain install "$NIGHTLY" --profile minimal -c rust-src
SRC="$(rustc +"$NIGHTLY" --print sysroot)/lib/rustlib/src/rust/library"
[[ -d "$SRC/std" ]] || rustup component add rust-src --toolchain "$NIGHTLY"

# One copy per (nightly, patch): a new patch gets a new folder (and its own cargo target, so no std built from the old
# copy is reused); old folders stay until build/ is cleaned.
key="$NIGHTLY-$(sha256sum "$ROOT/std-cyber/std.patch" | cut -c1-12)"
LIB="$OUT/library-$key"
TGT="$OUT/target-$key"
if [[ ! -f "$LIB/.gata" ]]; then
    mkdir -p "$LIB"
    cp -r "$SRC/." "$LIB/"
    (cd "$LIB" && patch -s -p1 --no-backup-if-mismatch < "$ROOT/std-cyber/std.patch")
    touch "$LIB/.gata"
fi

mkdir -p "$OUT/bin"
for p in "${PROGRAMS[@]}"; do
    ( cd "$ROOT/std-cyber/$p" && __CARGO_TESTS_ONLY_SRC_ROOT="$LIB" \
        cargo +"$NIGHTLY" build --release --target-dir "$TGT" )
    cp "$TGT/x86_64-cyber/release/$p" "$OUT/bin/$p"
done
