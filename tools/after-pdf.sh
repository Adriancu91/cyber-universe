#!/usr/bin/env bash
# After scenario `pdf` (P6-TUF-23): the text the OS took out of each sample PDF (written on the test disk with
# `pdf text ... --in`) must have the same words, in the same order, as `pdftotext` (poppler) on the host.
set -euo pipefail
export MTOOLS_SKIP_CHECK=1
IMG="$1"
here="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fail() { echo "[after-pdf] EȘUAT: $*"; exit 1; }
command -v pdftotext >/dev/null || fail "lipsește pdftotext (poppler-utils) pe calculatorul gazdă"
for f in simplu comprimat gs reparat; do
    mcopy -i "$IMG@@1M" "::/pdf/$f.txt" "$tmp/$f.os.txt" 2>/dev/null || fail "$f.txt lipsește de pe disc"
    pdftotext -enc UTF-8 "$here/tests/disk/pdf/pdf/$f.pdf" "$tmp/$f.ref.txt"
    python3 - "$tmp/$f.os.txt" "$tmp/$f.ref.txt" "$f" <<'PY' || fail "textul din $f.pdf nu se potrivește cu pdftotext"
import sys
os_lines = [l for l in open(sys.argv[1], encoding='utf-8').read().splitlines() if not l.startswith('--- pagina ')]
a = ' '.join(os_lines).split()
# poppler gives /tcommaaccent and /scommaaccent as the old cedilla letters (U+0163, U+015F); the OS gives the
# Romanian comma letters (U+021B, U+0219), as the glyph names say: the same word for this check.
b = open(sys.argv[2], encoding='utf-8').read().replace('\f', ' ').translate(str.maketrans('ţŢşŞ', 'țȚșȘ')).split()
if a != b:
    import difflib
    for d in difflib.unified_diff(b, a, 'pdftotext', 'OS', lineterm='', n=2):
        print('   ', d)
    sys.exit(1)
print('[after-pdf] %s.pdf: %d cuvinte, aceleasi ca pdftotext' % (sys.argv[3], len(a)))
PY
done
echo "[after-pdf] OK"
