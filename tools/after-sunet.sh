#!/usr/bin/env bash
# After scenario `sunet` (P6-TUF-24): QEMU wrote what the OS played through the HD Audio card into build/sunet.wav
# (`-audiodev wav`). Python checks it against what `sunet ton 440 1000 50` must sound like: 48 kHz 16-bit stereo, a
# 440 Hz tone (zero crossings, +-0.5 Hz), 1.00 s long (+-2%), peak and RMS of a 50% sine (+-5%), both channels equal.
set -euo pipefail
WAV="$(cd "$(dirname "$0")/.." && pwd)/build/sunet.wav"
[[ -s "$WAV" ]] || { echo "[after-sunet] EȘUAT: QEMU nu a scris $WAV"; exit 1; }
python3 - "$WAV" <<'PY' || { echo "[after-sunet] EȘUAT: sunetul scris de QEMU nu e tonul cerut"; exit 1; }
import sys, wave, struct, math
w = wave.open(sys.argv[1])
rate, ch, width, n = w.getframerate(), w.getnchannels(), w.getsampwidth(), w.getnframes()
raw = w.readframes(n)
assert (rate, ch, width) == (48000, 2, 2), ('format', rate, ch, width)
s = struct.unpack('<%dh' % (n * 2), raw)
left, right = s[0::2], s[1::2]
assert left == right, 'canalele stang si drept difera'
loud = [i for i, v in enumerate(left) if abs(v) > 300]
assert loud, 'numai liniste in fisier'
start, end = loud[0], loud[-1]
dur = (end - start + 1) / rate
tone = left[start:end + 1]
mid = tone[len(tone) // 10: len(tone) * 9 // 10]
# Upward zero crossings, placed between samples; the frequency is (crossings - 1) over the time from first to last.
ups = [i + a / (a - b) for i, (a, b) in enumerate(zip(mid, mid[1:])) if a < 0 <= b]
hz = (len(ups) - 1) / ((ups[-1] - ups[0]) / rate)
peak = max(abs(v) for v in mid)
rms = math.sqrt(sum(v * v for v in mid) / len(mid))
want_peak = 32767 * 0.5
print('[after-sunet] %d cadre la %d Hz; tonul: %.3f s, %.1f Hz, varf %d, RMS %.0f (asteptat %.0f si %.0f)' % (n, rate, dur, hz, peak, rms, want_peak, want_peak / math.sqrt(2)))
assert abs(dur - 1.0) <= 0.02, ('durata', dur)
assert abs(hz - 440) <= 0.5, ('frecventa', hz)
assert abs(peak - want_peak) <= 0.05 * want_peak, ('varf', peak)
assert abs(rms - want_peak / math.sqrt(2)) <= 0.05 * want_peak / math.sqrt(2), ('RMS', rms)
# No gap inside the tone: no run of 5 ms with every sample small.
quiet, worst = 0, 0
for v in tone:
    quiet = quiet + 1 if abs(v) < 50 else 0
    worst = max(worst, quiet)
assert worst < rate // 200, ('gol in ton (esantioane)', worst)
PY
echo "[after-sunet] OK"
