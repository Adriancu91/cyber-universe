#!/usr/bin/env bash
# After scenario `arhive` (P6-TUF-16): the archives made BY THE OS on the test disk are read by another program
# (Python's zipfile and tarfile): every entry is there, the checksums hold, and the files are identical to the sources.
set -uo pipefail
IMG="$1"
export MTOOLS_SKIP_CHECK=1
fail() { echo "[after-arhive] EȘUAT: $*"; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for f in nou.zip nou.tar.gz; do
    mcopy -i "$IMG@@1M" "::/arhive/$f" "$tmp/$f" 2>/dev/null || fail "$f lipsește de pe disc"
done
src="$(dirname "$0")/../tests/disk/arhive/arhive/sursa"
python3 - "$tmp" "$src" <<'PY' || fail "Python nu citește arhivele făcute de OS"
import sys, zipfile, tarfile, os
tmp, src = sys.argv[1], sys.argv[2]
want = {}
for root, dirs, files in os.walk(src):
    for f in files:
        p = os.path.join(root, f)
        want['sursa/' + os.path.relpath(p, src)] = open(p, 'rb').read()
z = zipfile.ZipFile(os.path.join(tmp, 'nou.zip'))
assert z.testzip() is None, 'CRC gresit in zip'
got = {i.filename: z.read(i) for i in z.infolist() if not i.is_dir()}
assert got == want, ('zip', sorted(got), sorted(want))
t = tarfile.open(os.path.join(tmp, 'nou.tar.gz'))
got = {m.name: t.extractfile(m).read() for m in t.getmembers() if m.isfile()}
assert got == want, ('tgz', sorted(got), sorted(want))
print('[after-arhive] ok: nou.zip si nou.tar.gz citite de Python, %d fisiere identice cu sursele' % len(want))
PY
