#!/usr/bin/env python3
# Builds the JPEG test set for `examples/jpeg.rs` with PIL (libjpeg) and ffmpeg — tools for testing only: nothing
# they make goes into the hub. Each X.jpg gets X.rgb (the pixels as libjpeg decodes them) and X.size ("w h").
# Usage: python3 tools/set_jpeg.py <empty folder> [<WPT copy>]
import os, sys, glob, subprocess, math
from PIL import Image
out = sys.argv[1]; os.makedirs(out, exist_ok=True)
def source(w, h, seed):
    im = Image.new('RGB', (w, h))
    px = im.load()
    for y in range(h):
        for x in range(w):
            r = int(127 + 120 * math.sin(x / 7.0 + seed) * math.cos(y / 11.0))
            g = int((x * 255) // max(1, w - 1)) if (x // 9 + y // 9) % 2 else int((y * 255) // max(1, h - 1))
            b = int(127 + 127 * math.sin((x + y) / 3.0 + seed)) if x > w // 2 else (255 if (x * y) % 17 < 3 else 0)
            px[x, y] = (r & 255, g & 255, b & 255)
    return im
def ref(name):
    im = Image.open(os.path.join(out, name + '.jpg'))
    if im.mode == 'CMYK':
        im = im.convert('RGB')
    im = im.convert('RGB')
    open(os.path.join(out, name + '.rgb'), 'wb').write(im.tobytes())
    open(os.path.join(out, name + '.size'), 'w').write(f'{im.width} {im.height}')
sizes = [(1, 1), (7, 5), (16, 16), (33, 17), (64, 48), (157, 93), (320, 240)]
for i, (w, h) in enumerate(sizes):
    src = source(w, h, i)
    for sub, sname in [(0, '444'), (1, '422'), (2, '420')]:
        for q in [10, 50, 75, 95, 100]:
            for prog in [False, True]:
                n = f'pil_{w}x{h}_{sname}_q{q}{"_prog" if prog else ""}'
                try:
                    src.save(os.path.join(out, n + '.jpg'), quality=q, subsampling=sub, progressive=prog, optimize=prog)
                except OSError:  # (libjpeg refuses some tiny progressive ones)
                    if os.path.exists(os.path.join(out, n + '.jpg')): os.remove(os.path.join(out, n + '.jpg'))
                    continue
                ref(n)
    g = src.convert('L')
    for prog in [False, True]:
        n = f'pil_{w}x{h}_gray{"_prog" if prog else ""}'
        g.save(os.path.join(out, n + '.jpg'), quality=85, progressive=prog); ref(n)
    c = src.convert('CMYK')
    n = f'pil_{w}x{h}_cmyk'; c.save(os.path.join(out, n + '.jpg'), quality=90); ref(n)
# Restart intervals and other samplings, with ffmpeg (mjpeg) and cjpeg-like options of PIL.
def ff(*a): subprocess.run(['ffmpeg', '-hide_banner', '-loglevel', 'error', '-y', *a], check=True)
source(200, 120, 9).save(os.path.join(out, 'src.png'))
for pix in ['yuvj420p', 'yuvj422p', 'yuvj444p', 'gray']:
    for q in [2, 10, 31]:
        n = f'ff_{pix}_q{q}'
        ff('-i', os.path.join(out, 'src.png'), '-pix_fmt', pix, '-q:v', str(q), '-huffman', 'optimal' if q == 2 else 'default', os.path.join(out, n + '.jpg')); ref(n)
for k, opt in enumerate([{'restart_marker_blocks': 1}, {'restart_marker_blocks': 7}, {'restart_marker_rows': 1}]):
    for prog in [False, True]:
        n = f'pil_restart{k}{"_prog" if prog else ""}'
        source(150, 70, k).save(os.path.join(out, n + '.jpg'), quality=80, subsampling=2, progressive=prog, **opt); ref(n)
os.remove(os.path.join(out, 'src.png'))
if len(sys.argv) > 2:
    for f in glob.glob(os.path.join(sys.argv[2], '**', '*.jpg'), recursive=True):
        n = 'wpt_' + os.path.relpath(f, sys.argv[2]).replace('/', '_')[:-4]
        try:
            Image.open(f).convert('RGB')
        except Exception:
            continue
        open(os.path.join(out, n + '.jpg'), 'wb').write(open(f, 'rb').read()); ref(n)
print(len(glob.glob(os.path.join(out, '*.jpg'))), 'files')
