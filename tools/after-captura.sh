#!/usr/bin/env bash
# After scenario `captura` (P6-TUF-18): the PNG pictures made BY THE OS on the test disk are read by another program
# (Python + PIL): the screen has the screen's size, the window picture has the calculator's size (420 x 540 contents +
# frame and title bar) and is, pixel for pixel, the same as its place in the screen picture.
set -euo pipefail
export MTOOLS_SKIP_CHECK=1
IMG="$1"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fail() { echo "[after-captura] EȘUAT: $*"; exit 1; }
for f in ecran.png fereastra.png captura-001.png captura-002.png captura-003.png locul.txt; do
    mcopy -i "$IMG@@1M" "::/capturi/$f" "$tmp/$f" 2>/dev/null || fail "$f lipsește de pe disc"
done
python3 - "$tmp" <<'PY' || fail "Python nu citește capturile făcute de OS sau nu se potrivesc"
import sys
from PIL import Image
d = sys.argv[1]
screen = Image.open(d + '/ecran.png'); screen.load()
win = Image.open(d + '/fereastra.png'); win.load()
assert screen.mode == 'RGB' and screen.size == (1280, 800), (screen.mode, screen.size)
assert win.size == (422, 563), win.size
x, y = map(int, open(d + '/locul.txt').read().split())
crop = screen.crop((x, y, x + win.size[0], y + win.size[1]))
assert list(crop.getdata()) == list(win.getdata()), 'fereastra difera de locul ei din ecran'
assert list(Image.open(d + '/captura-001.png').convert('RGB').getdata()) == list(screen.getdata()), '001 difera de ecran.png'
assert list(Image.open(d + '/captura-002.png').convert('RGB').getdata()) == list(win.getdata()), '002 difera de fereastra.png'
last = Image.open(d + '/captura-003.png').convert('RGB')
assert list(last.getdata()) == list(screen.getdata()), '003 (facuta din fereastra capturii) difera de ecran.png: fereastra s-a vazut pe ea insasi'
colors = len(set(screen.getdata()))
print('[after-captura] ok: ecran 1280x800 (%d culori), fereastra 422x563 = locul ei din ecran, 001/002 identice, 003 fara fereastra capturii' % colors)
PY
