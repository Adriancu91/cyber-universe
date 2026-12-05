#!/usr/bin/env python3
"""Makes the sample sound files of scenario `player` (P6-TUF-24) in tests/disk/player/muzica/: three tones in three
different WAV layouts (what tools/after-player.sh expects to hear, in this order), a broken file and an ADPCM one."""
import math, os, struct, sys

out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), '..', 'tests', 'disk', 'player', 'muzica')
os.makedirs(out, exist_ok=True)

def wav(path, rate, channels, bits, frames, fmt=1, extensible=False, odd_chunk=True):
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
    if odd_chunk:  # an odd-sized chunk the reader must skip (with its pad byte); oggenc does not skip the pad
        chunks += b'LIST' + struct.pack('<I', 5) + b'INFO\x00\x00'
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
# FLAC samples (P6-TUF-24 step 3), encoded by the reference `flac` tool with different settings so the decoder meets
# every subframe kind: fixed predictors (-0), LPC up to order 32, stereo decorrelation, wasted bits, Rice escapes, 8/16/24 bits.
import random, shutil, subprocess, tempfile
random.seed(24)
def noisy(rate, seconds, parts, noise):
    n = int(rate * seconds)
    edge = rate // 500
    return [min(1.0, min(i, n - 1 - i) / edge) * sum(a * math.sin(2 * math.pi * hz * i / rate) for hz, a in parts) + random.uniform(-noise, noise) for i in range(n)]
def flac(name, rate, channels, bits, frames, *opts, quantum=None):
    with tempfile.TemporaryDirectory() as t:
        src = os.path.join(t, 'x.wav')
        if quantum:  # wasted bits: every sample a multiple of `quantum`
            frames = [tuple(round(v * 8388607 / quantum) * quantum / 8388607 for v in f) for f in frames]
        wav(src, rate, channels, bits, frames)
        subprocess.run(['flac', '-s', '-f', *opts, '-o', os.path.join(out, name), src], check=True)
if shutil.which('flac'):
    l = noisy(44100, 1.2, [(440, 0.3), (660, 0.2)], 0.01)
    r = noisy(44100, 1.2, [(440, 0.25), (550, 0.2)], 0.01)
    flac('d-flac-16-stereo-44k.flac', 44100, 2, 16, list(zip(l, r)), '-8')
    flac('e-flac-24-mono-96k.flac', 96000, 1, 24, [(v,) for v in noisy(96000, 0.6, [(660, 0.4)], 0.02)], '-5')
    v = noisy(22050, 0.7, [(330, 0.5)], 0.005)
    flac('f-flac-0-fix.flac', 22050, 2, 16, [(a, a * 0.9) for a in v], '-0')
    flac('g-flac-pierduti-24.flac', 48000, 2, 24, list(zip(noisy(48000, 0.5, [(500, 0.4)], 0.0), noisy(48000, 0.5, [(750, 0.3)], 0.0))), '-5', quantum=256)
    flac('h-flac-lpc32.flac', 48000, 1, 16, [(v,) for v in noisy(48000, 0.5, [(1200, 0.3), (2500, 0.1)], 0.3)], '--lax', '-l', '32', '-b', '4096', '-r', '0,15', '-e')
    flac('i-flac-8-biti.flac', 16000, 1, 8, [(v,) for v in noisy(16000, 0.5, [(400, 0.6)], 0.02)], '-5')
    bad = bytearray(open(os.path.join(out, 'd-flac-16-stereo-44k.flac'), 'rb').read())
    bad[len(bad) // 2] ^= 0x5A
    open(os.path.join(out, 'z-flac-stricat.flac'), 'wb').write(bytes(bad))
else:
    print('lipseste `flac` (sudo apt install flac): probele FLAC nu au fost refacute')

# Ogg / Vorbis samples (step 3b), encoded by `oggenc` (vorbis-tools) at different qualities, rates and channel counts:
# coupled stereo, mono, a low quality (short blocks, few codebooks) and a high one.
def ogg(name, rate, channels, frames, *opts):
    with tempfile.TemporaryDirectory() as t:
        src = os.path.join(t, 'x.wav')
        wav(src, rate, channels, 16, frames, odd_chunk=False)
        subprocess.run(['oggenc', '-Q', *opts, '-o', os.path.join(out, name), src], check=True)
if shutil.which('oggenc'):
    random.seed(25)
    l = noisy(44100, 1.5, [(440, 0.3), (660, 0.15), (1320, 0.05)], 0.005)
    r = noisy(44100, 1.5, [(440, 0.25), (554, 0.15)], 0.005)
    ogg('j-vorbis-stereo-44k-q3.ogg', 44100, 2, list(zip(l, r)), '-q', '3')
    ogg('k-vorbis-mono-22k-q0.ogg', 22050, 1, [(v,) for v in noisy(22050, 1.0, [(300, 0.5)], 0.0)], '-q', '0')
    # A tone that starts and stops abruptly, with a click: short and long blocks alternate.
    n = 48000
    clicks = [(0.6 * math.sin(2 * math.pi * 500 * i / 48000) if (i // 6000) % 2 == 0 else 0.0) + (0.35 if i % 9000 == 0 else 0.0) for i in range(n)]
    ogg('l-vorbis-48k-q8-tranz.ogg', 48000, 2, [(v, -v * 0.5) for v in clicks], '-q', '8')
    ogg('m-vorbis-8k-qm1.ogg', 8000, 1, [(v,) for v in noisy(8000, 0.8, [(250, 0.5)], 0.01)], '-q', '-1')
    good = open(os.path.join(out, 'k-vorbis-mono-22k-q0.ogg'), 'rb').read()
    bad = bytearray(good)
    bad[len(bad) * 2 // 3] ^= 0x33
    open(os.path.join(out, 'z-vorbis-stricat.ogg'), 'wb').write(bytes(bad))
else:
    print('lipseste `oggenc` (sudo apt install vorbis-tools): probele Vorbis nu au fost refacute')
print('probe de sunet in', out, ':', sorted(os.listdir(out)))
