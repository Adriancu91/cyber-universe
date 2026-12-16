#!/usr/bin/env bash
# P6-TUF-89 step 5: the disk of the `kgb-std` scenario gets the checks of `kgb` (tools/after-kgb.sh), with the names
# kgb-std uses: the store /kgb2, the document /kgb-std.docx, the tests folder /kgb-std-teste.
exec "$(dirname "${BASH_SOURCE[0]}")/after-kgb.sh" "$1" kgb2 kgb-std.docx kgb-std-teste
