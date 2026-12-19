#!/usr/bin/env bash
# P6-553: builds the OS's own starter for its own disk (pornitor/) -> build/pornitor.efi; with --test also the tests of its
# decision, on this computer. `core` is built from source (rust-src), so no other Rust target has to be installed.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
T="$ROOT/build/target-pornitor"
cd "$ROOT/pornitor"
if [[ "${1:-}" == "--test" ]]; then cargo test --lib --target-dir "$T"; fi
cargo build --release --target x86_64-unknown-uefi -Zbuild-std=core -Zbuild-std-features=compiler-builtins-mem --target-dir "$T"
cp "$T/x86_64-unknown-uefi/release/pornitor.efi" "$ROOT/build/pornitor.efi"
