#!/usr/bin/env python3
"""Compares what our WebM reader finds (examples/webm_citit) with ffprobe: for each file, the frames of each stream
(time in ms, key frame, size) in order. Usage: proba_webm.py <program webm_citit> <file.webm>..."""
import subprocess, sys, json

def ours(prog, path):
    out = subprocess.run([prog, path], capture_output=True, text=True).stdout.split('\n')
    frames = {}
    for line in out:
        p = line.split()
        if p and p[0] == 'cadru':
            frames.setdefault(int(p[1]), []).append((round(float(p[2])), int(p[3]), int(p[4])))
    return frames

def theirs(path):
    j = json.loads(subprocess.run(['ffprobe', '-v', 'error', '-show_packets', '-show_streams', '-of', 'json', path], capture_output=True, text=True).stdout or '{}')
    frames = {}
    for k in j.get('packets', []):
        n = int(k['stream_index']) + 1
        frames.setdefault(n, []).append((round(float(k.get('pts_time', k.get('dts_time', 0))) * 1000), 1 if 'K' in k.get('flags', '') else 0, int(k['size'])))
    return frames

bad = 0
for path in sys.argv[2:]:
    a, b = ours(sys.argv[1], path), theirs(path)
    # (ffprobe takes the decoder's delay, Opus `CodecDelay`, from the times of a track: the same for all its frames.)
    for k in a:
        if b.get(k) and a[k] and b[k][0][0] != a[k][0][0]:
            d = b[k][0][0] - a[k][0][0]
            a[k] = [(t + d, x, n) for t, x, n in a[k]]
    same = a.keys() == b.keys() and all(len(a[k]) == len(b[k]) and all(x[0] == y[0] and x[2] == y[2] and (x[1] == y[1] or k != 1) for x, y in zip(a[k], b[k])) for k in a)
    if not same:
        bad += 1
        for k in sorted(set(a) | set(b)):
            l1, l2 = a.get(k, []), b.get(k, [])
            diff = next((i for i, (x, y) in enumerate(zip(l1, l2)) if x != y), None)
            print(f'  {path} pista {k}: noi {len(l1)}, ffprobe {len(l2)}, prima diferență {diff}: {l1[diff] if diff is not None else ""} / {l2[diff] if diff is not None else ""}')
    print(('la fel' if same else 'DIFERIT'), path, {k: len(v) for k, v in a.items()})
print(f'{len(sys.argv) - 2 - bad} / {len(sys.argv) - 2} la fel')
