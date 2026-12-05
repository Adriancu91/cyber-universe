#!/usr/bin/env bash
# P6-TUF-81: the guest mode wrote nothing anywhere: the test disk and the stick are byte for byte as before the run.
set -uo pipefail
BUILD="$(cd "$(dirname "$0")/.." && pwd)/build"
if sha256sum --quiet -c "$BUILD/musafir-inainte.sha256"; then
    echo "[after-musafir] discul si stick-ul sunt identice pe octet cu cele de dinainte (nimic scris)"
else
    echo "[after-musafir] EȘUAT: o imagine s-a schimbat in modul musafir"; exit 1
fi
