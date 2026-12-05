#!/usr/bin/env python3
"""Makes the sample sound files of scenario `player` (P6-TUF-24) in tests/disk/player/muzica/: three tones in three
different WAV layouts (what tools/after-player.sh expects to hear, in this order), a broken file and an ADPCM one."""
import math, os, struct, sys

out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), '..', 'tests', 'disk', 'player', 'muzica')
os.makedirs(out, exist_ok=True)

def wav(path, rate, channels, bits, frames, fmt=1, extensible=False):
    """frames: list of tuples of floats in -1..1."""
    if bits == 8:
        data = b''.join(bytes(int(round(v * 127)) + 128 for v in f) for f in frames)
    elif bits == 16:
        data = b''.join(struct.pack('<%dh' % channels, *(int(round(v * 32767)) for v in f)) for f in frames)
    elif bits == 24:
        data = b''.join(b''.join(struct.pack('<i', int(round(v * 8388607)))[:3] for v in f) for f in frames)
    else:
        raise ValueError(bits)
    block = channels * bits // 8
    if extensible:
        guid = struct.pack('<H', fmt) + b'\x00\x00\x00\x00\x10\x00\x80\x00\x00\xaa\x00\x38\x9b\x71'
        body = struct.pack('<HHIIHHHHI', 0xFFFE, channels, rate, rate * block, block, bits, 22, bits, 3) + guid
    else:
        body = struct.pack('<HHIIHH', fmt, channels, rate, rate * block, block, bits)
    chunks = b'fmt ' + struct.pack('<I', len(body)) + body
    chunks += b'LIST' + struct.pack('<I', 5) + b'INFO\x00\x00'  # an odd-sized chunk the reader must skip (with its pad byte)
    chunks += b'data' + struct.pack('<I', len(data)) + data + (b'\x00' if len(data) & 1 else b'')
    open(path, 'wb').write(b'RIFF' + struct.pack('<I', 4 + len(chunks)) + b'WAVE' + chunks)

def tone(rate, seconds, hz, amp):
    n = int(rate * seconds)
    edge = rate // 500
    return [amp * min(1.0, min(i, n - 1 - i) / edge) * math.sin(2 * math.pi * hz * i / rate) for i in range(n)]

l, r = tone(48000, 1.0, 440, 0.5), tone(48000, 1.0, 880, 0.5)
wav(os.path.join(out, 'a-stereo-48k-16.wav'), 48000, 2, 16, list(zip(l, r)))
wav(os.path.join(out, 'b-mono-44k-8.wav'), 44100, 1, 8, [(v,) for v in tone(44100, 0.5, 1000, 0.5)])
wav(os.path.join(out, 'c-mono-22k-24.wav'), 22050, 1, 24, [(v,) for v in tone(22050, 0.8, 300, 0.25)], extensible=True)
open(os.path.join(out, 'z-stricat.wav'), 'wb').write(b'RIFX' + bytes(200))
adpcm = struct.pack('<HHIIHH', 2, 1, 8000, 4000, 256, 4)
open(os.path.join(out, 'z-adpcm.wav'), 'wb').write(b'RIFF' + struct.pack('<I', 4 + 8 + len(adpcm) + 8 + 256) + b'WAVE' + b'fmt ' + struct.pack('<I', len(adpcm)) + adpcm + b'data' + struct.pack('<I', 256) + bytes(256))
print('probe de sunet in', out, ':', sorted(os.listdir(out)))
