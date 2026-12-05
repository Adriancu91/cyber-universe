#!/usr/bin/env bash
# After scenario `player` (P6-TUF-24 step 2): QEMU wrote what the OS played into build/player.wav. The first three
# sounds must be the three sample files (tools/fa-sunet-proba.py), converted to 48 kHz stereo by the player:
#   1. 1.00 s, left 440 Hz and right 880 Hz, peaks 50%   (WAV 16-bit stereo 48 kHz)
#   2. 0.50 s, 1000 Hz on both, peak 50%                  (WAV 8-bit mono 44.1 kHz)
#   3. 0.80 s, 300 Hz on both, peak 25%                   (WAV 24-bit mono 22.05 kHz, WAVE_FORMAT_EXTENSIBLE)
# Frequencies +-0.5%, durations +-2%, peaks +-5%. The sounds are told apart by silences of 100 ms or more.
set -euo pipefail
WAV="$(cd "$(dirname "$0")/.." && pwd)/build/player.wav"
[[ -s "$WAV" ]] || { echo "[after-player] EȘUAT: QEMU nu a scris $WAV"; exit 1; }
python3 - "$WAV" <<'PY' || { echo "[after-player] EȘUAT: sunetele cantate nu sunt fisierele de proba"; exit 1; }
import sys, wave, struct
w = wave.open(sys.argv[1])
rate, n = w.getframerate(), w.getnframes()
assert (rate, w.getnchannels(), w.getsampwidth()) == (48000, 2, 2)
s = struct.unpack('<%dh' % (n * 2), w.readframes(n))
L, R = s[0::2], s[1::2]
# Sounds: runs of loud samples, split by >= 100 ms of quiet.
segs, start, last = [], None, None
for i in range(n):
    if abs(L[i]) > 300 or abs(R[i]) > 300:
        if start is None:
            start = i
        elif i - last > rate // 10:
            segs.append((start, last)); start = i
        last = i
if start is not None:
    segs.append((start, last))
def hz(x):
    mid = x[len(x) // 10: len(x) * 9 // 10]
    ups = [i + a / (a - b) for i, (a, b) in enumerate(zip(mid, mid[1:])) if a < 0 <= b]
    return (len(ups) - 1) / ((ups[-1] - ups[0]) / rate)
def peak(x):
    return max(abs(v) for v in x[len(x) // 10: len(x) * 9 // 10])
want = [(1.0, 440, 880, 0.5), (0.5, 1000, 1000, 0.5), (0.8, 300, 300, 0.25)]
print('[after-player] %d sunete gasite' % len(segs))
assert len(segs) >= 3, segs
for k, ((a, b), (dur, fl, fr, amp)) in enumerate(zip(segs, want), 1):
    l, r = L[a:b + 1], R[a:b + 1]
    d, hl, hr, pl, pr = (b - a + 1) / rate, hz(l), hz(r), peak(l), peak(r)
    print('[after-player] sunetul %d: %.3f s, stanga %.1f Hz varf %d, dreapta %.1f Hz varf %d' % (k, d, hl, pl, hr, pr))
    assert abs(d - dur) <= 0.02 * dur, ('durata', k, d)
    assert abs(hl - fl) <= 0.005 * fl and abs(hr - fr) <= 0.005 * fr, ('frecventa', k, hl, hr)
    for p in (pl, pr):
        assert abs(p - 32767 * amp) <= 0.05 * 32767 * amp, ('varf', k, p)
PY
echo "[after-player] OK"
