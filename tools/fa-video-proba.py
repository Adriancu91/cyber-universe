#!/usr/bin/env python3
"""Makes the sample films of scenario `video` (P6-TUF-24 step 4) in tests/disk/video/video/: AVI files with Motion JPEG
frames (made by PIL) and PCM sound, written by this script from Microsoft's public AVI layout. Half the frames of the first
film have their Huffman tables taken out, as MJPEG cameras do (the reader must use the standard tables of T.81 Annex K)."""
import io, math, os, struct, sys
from PIL import Image, ImageDraw

out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), '..', 'tests', 'disk', 'video', 'video')
os.makedirs(out, exist_ok=True)

def chunk(id, data):
    return id + struct.pack('<I', len(data)) + data + (b'\x00' if len(data) & 1 else b'')

def lst(kind, data):
    return chunk(b'LIST', kind + data)

def strip_dht(j):
    """The JPEG without its DHT segments."""
    out, i = bytearray(j[:2]), 2
    while i < len(j) and j[i] == 0xFF and j[i + 1] != 0xDA:
        n = 2 + (j[i + 2] << 8 | j[i + 3])
        if j[i + 1] != 0xC4:
            out += j[i:i + n]
        i += n
    return bytes(out + j[i:])

def picture(w, h, i, n):
    im = Image.new('RGB', (w, h), (20, 24, 32))
    d = ImageDraw.Draw(im)
    for k, c in enumerate([(220, 40, 40), (40, 200, 60), (40, 90, 220), (230, 200, 40)]):
        x = (k * w // 4 + i * w // n) % w
        d.rectangle([x, h // 4, x + w // 6, h * 3 // 4], fill=c)
    d.ellipse([w // 2 - h // 6, h // 12, w // 2 + h // 6, h // 12 + h // 3], fill=(240, 240, 240))
    d.text((8, h - 20), 'cadrul %d' % i, fill=(255, 255, 255))
    return im

def avi(name, w, h, fps, frames, sound=None, codec=b'MJPG', strip_odd=False, subsampling=2):
    jpegs = []
    for i in range(frames):
        b = io.BytesIO()
        picture(w, h, i, frames).save(b, 'JPEG', quality=85, subsampling=subsampling)
        j = b.getvalue()
        jpegs.append(strip_dht(j) if strip_odd and i % 2 == 1 else j)
    avih = struct.pack('<IIIIIIIIII', 1000000 // fps, 0, 0, 0x10, frames, 0, 2 if sound else 1, 0, w, h) + bytes(16)
    strh_v = b'vids' + codec + struct.pack('<IHHIIIIIIIIhhhh', 0, 0, 0, 0, 1, fps, 0, frames, 0, 0xFFFFFFFF, 0, 0, 0, w, h)
    strf_v = struct.pack('<IiiHH4sIiiII', 40, w, h, 1, 24, codec, w * h * 3, 0, 0, 0, 0)
    hdrl = chunk(b'avih', avih) + lst(b'strl', chunk(b'strh', strh_v) + chunk(b'strf', strf_v))
    movi = b''
    if sound:
        rate, ch, samples = sound
        block = ch * 2
        strh_a = b'auds' + bytes(4) + struct.pack('<IHHIIIIIIIIhhhh', 0, 0, 0, 0, block, rate * block, 0, len(samples) // ch, 0, 0xFFFFFFFF, block, 0, 0, 0, 0)
        strf_a = struct.pack('<HHIIHH', 1, ch, rate, rate * block, block, 16)
        hdrl += lst(b'strl', chunk(b'strh', strh_a) + chunk(b'strf', strf_a))
        pcm = struct.pack('<%dh' % len(samples), *samples)
        per = len(pcm) // frames // block * block
    for i, j in enumerate(jpegs):
        rec = chunk(b'00dc', j)
        if sound:
            part = pcm[i * per:(i + 1) * per] if i < frames - 1 else pcm[i * per:]
            rec += chunk(b'01wb', part)
        movi += lst(b'rec ', rec) if i % 5 == 4 else rec  # some in `rec ` lists
    body = b'AVI ' + lst(b'hdrl', hdrl) + lst(b'movi', movi)
    open(os.path.join(out, name), 'wb').write(b'RIFF' + struct.pack('<I', len(body)) + body)
    return jpegs

def tone(rate, ch, seconds, hz, amp):
    n = int(rate * seconds)
    edge = rate // 500
    s = []
    for i in range(n):
        v = int(round(32767 * amp * min(1.0, min(i, n - 1 - i) / edge) * math.sin(2 * math.pi * hz * i / rate)))
        s += [v] * ch
    return s

avi('a-film-320x240.avi', 320, 240, 12, 24, sound=(44100, 2, tone(44100, 2, 2.0, 523, 0.4)), strip_odd=True)
avi('b-film-fara-sunet.avi', 176, 144, 5, 10, subsampling=1)
avi('z-xvid.avi', 64, 48, 10, 3, codec=b'XVID')
open(os.path.join(out, 'z-stricat.avi'), 'wb').write(b'RIFF\x10\x00\x00\x00AVI LIST' + bytes(64))
print('probe video in', out, ':', sorted(os.listdir(out)))
