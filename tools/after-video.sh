#!/usr/bin/env bash
# After scenario `video` (P6-TUF-24 step 4): (1) the frames the OS decoded from the sample films (`video cadru`, PNG on
# the test disk) against PIL (libjpeg) on the same JPEG frames: at most 4 apart, 0.5 on average (as P6-TUF-15). Frames
# without Huffman tables get, for PIL, the tables of a fresh PIL JPEG: an oracle independent of the OS's own copy.
# (2) the film's sound in build/video.wav (written by QEMU): 523 Hz, 2.0 s +-2% (or one QEMU 8 KiB buffer short), peak 40%.
set -euo pipefail
export MTOOLS_SKIP_CHECK=1
IMG="$1"
here="$(cd "$(dirname "$0")/.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
for f in a-0 a-1 a-23 b-4; do
    mcopy -i "$IMG@@1M" "::/video/$f.png" "$tmp/$f.png" 2>/dev/null || { echo "[after-video] EȘUAT: $f.png lipsește de pe disc"; exit 1; }
done
python3 - "$tmp" "$here/tests/disk/video/video" <<'PY' || { echo "[after-video] EȘUAT: cadrele OS-ului nu se potrivesc cu PIL"; exit 1; }
import io, struct, sys
from PIL import Image
tmp, src = sys.argv[1], sys.argv[2]
def frames(path):
    d = open(path, 'rb').read()
    out = []
    def walk(s, e):
        while s + 8 <= e:
            cid, n = d[s:s + 4], struct.unpack('<I', d[s + 4:s + 8])[0]
            if cid in (b'RIFF', b'LIST'):
                walk(s + 12, s + 8 + n)
            elif cid == b'00dc':
                out.append(d[s + 8:s + 8 + n])
            s += 8 + n + (n & 1)
    walk(0, len(d))
    return out
b = io.BytesIO(); Image.new('RGB', (8, 8)).save(b, 'JPEG'); fresh = b.getvalue()
dht = b''.join(fresh[i:i + 2 + (fresh[i + 2] << 8 | fresh[i + 3])] for i in range(len(fresh) - 1) if fresh[i] == 0xFF and fresh[i + 1] == 0xC4)
for name, film, n in [('a-0', 'a-film-320x240.avi', 0), ('a-1', 'a-film-320x240.avi', 1), ('a-23', 'a-film-320x240.avi', 23), ('b-4', 'b-film-fara-sunet.avi', 4)]:
    j = frames(src + '/' + film)[n]
    has = b'\xff\xc4' in j[:j.find(b'\xff\xda')]
    ref = Image.open(io.BytesIO(j if has else j[:2] + dht + j[2:])).convert('RGB')
    got = Image.open(tmp + '/' + name + '.png').convert('RGB')
    assert ref.size == got.size, (name, ref.size, got.size)
    a, b2 = ref.tobytes(), got.tobytes()
    diffs = [abs(x - y) for x, y in zip(a, b2)]
    worst, mean = max(diffs), sum(diffs) / len(diffs)
    print('[after-video] %s (cadrul %d din %s%s): %dx%d, diferenta maxima %d, medie %.2f' % (name, n, film, '' if has else ', fara tabele Huffman', ref.size[0], ref.size[1], worst, mean))
    assert worst <= 4 and mean <= 0.5, (name, worst, mean)
PY
WAV="$here/build/video.wav"
[[ -s "$WAV" ]] || { echo "[after-video] EȘUAT: QEMU nu a scris $WAV"; exit 1; }
python3 - "$WAV" <<'PY' || { echo "[after-video] EȘUAT: sunetul filmului nu e cel din fisier"; exit 1; }
import sys, wave, struct
w = wave.open(sys.argv[1]); rate, n = w.getframerate(), w.getnframes()
s = struct.unpack('<%dh' % (n * 2), w.readframes(n)); L = s[0::2]
loud = [i for i, v in enumerate(L) if abs(v) > 300]
assert loud, 'liniste'
a, b = loud[0], loud[-1]
x = L[a:b + 1]; mid = x[len(x) // 10: len(x) * 9 // 10]
ups = [i + p / (p - q) for i, (p, q) in enumerate(zip(mid, mid[1:])) if p < 0 <= q]
hz = (len(ups) - 1) / ((ups[-1] - ups[0]) / rate)
d, peak = (b - a + 1) / rate, max(abs(v) for v in mid)
print('[after-video] sunetul filmului: %.3f s, %.1f Hz, varf %d' % (d, hz, peak))
# QEMU's hda-output (timer mode) drops its whole 8 KiB buffer (2048 frames) when the host is too slow to take it; seen
# on loaded CI machines (CI 612, CI 678: 1.957 s both times, 523.2 Hz). That loss is in the emulator, not in our driver:
# accept exactly one such buffer, say so, and keep frequency and level strict.
lost = 2048 / rate
if abs(d - (2.0 - lost)) <= 0.002:
    print('[after-video] nota: QEMU a pierdut o bucata de 8 KiB (masina incarcata); sunetul e acelasi')
    d += lost
assert abs(d - 2.0) <= 0.04 and abs(hz - 523) <= 2.6 and abs(peak - 0.4 * 32767) <= 0.05 * 0.4 * 32767
PY
echo "[after-video] OK"
