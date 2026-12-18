#!/usr/bin/env bash
# P6-547: the rows of the `email-agrafa` list that end in [atasamente] are exactly the letters the reader finds files in
# (3, 4, 5, 7). The scenario's texts can only say what must be there; this also says what must not (6, 2, 1).
set -uo pipefail
LOG="$(dirname "$0")/../build/serial-email-agrafa.log"
got="$(tr -d '\r' < "$LOG" | sed -nE 's/^\*? +([0-9]+)  .*  \[atasamente\]$/\1/p' | sort -n | tr '\n' ' ')"
[[ "$got" == "3 4 5 7 " ]] || { echo "[after-email-agrafa] EȘUAT: agrafa e la scrisorile: ${got:-niciuna}(asteptat 3 4 5 7)"; exit 1; }
echo "[after-email-agrafa] agrafa e exact la scrisorile cu fisiere: $got"
