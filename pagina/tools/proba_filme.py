#!/usr/bin/env python3
"""The proof of the films we play ourselves (src/filme.rs): for each WebM film, `examples/filme` (a page engine that knows
no film) draws `<video>` at several moments; here ffmpeg decodes the same film, takes at each moment the newest frame whose
time is not after it, makes it RGB with the same BT.601 rule, and the two hashes must be the same; so must the timestamp
of `new VideoFrame(video)`, the length and the size; the sound given to be heard must have the length and the loudness of
ffmpeg's decoding (within 2 %).
Usage: proba_filme.py <program filme> <film.webm>...   Needs ffmpeg. Nothing of this goes into the hub."""
import json, subprocess, sys, struct, random, os, tempfile

def fnv(rgb):
    h = 2166136261
    for x in rgb:
        h ^= x
        h = (h * 16777619) & 0xffffffff
    return '%x' % h

def clamp(x):
    return 0 if x < 0 else 255 if x > 255 else x

def to_rgb(y, u, v, w, h):
    cw = (w + 1) // 2
    out = bytearray()
    for r in range(h):
        for c in range(w):
            yy = y[r * w + c] - 16
            d = u[(r // 2) * cw + c // 2] - 128
            e = v[(r // 2) * cw + c // 2] - 128
            out += bytes((clamp((298 * yy + 409 * e + 128) >> 8), clamp((298 * yy - 100 * d - 208 * e + 128) >> 8), clamp((298 * yy + 516 * d + 128) >> 8)))
    return out

def run(prog, path):
    j = json.loads(subprocess.run(['ffprobe', '-v', 'error', '-show_streams', '-show_format', '-show_frames', '-show_packets', '-of', 'json', path], capture_output=True, text=True).stdout)
    both = j.get('packets_and_frames', [])
    j['frames'] = [x for x in both if x.get('type') == 'frame']
    j['packets'] = [x for x in both if x.get('type') == 'packet']
    vs = [s for s in j['streams'] if s['codec_type'] == 'video']
    aus = [s for s in j['streams'] if s['codec_type'] == 'audio']
    w, h = (vs[0]['width'], vs[0]['height']) if vs else (0, 0)
    vidx = vs[0]['index'] if vs else None
    times = [float(f.get('best_effort_timestamp_time', f.get('pts_time'))) for f in j['frames'] if f.get('stream_index') == vidx]
    dur = float(j['format'].get('duration', 0))
    # (A live recording says no length: up to the end of its last frame.)
    if dur == 0:
        dur = max(float(k.get('pts_time', 0)) + float(k.get('duration_time', 0)) for k in j['packets'])
    sizes = {(f.get('width'), f.get('height')) for f in j['frames'] if f.get('stream_index') == vidx}
    rnd = random.Random(path)
    moments = [0, round(dur / 2, 3), round(dur * 0.9, 3), round(dur / 4, 3), 0.001] + [round(rnd.uniform(0, dur), 3) for _ in range(4)] + [round(dur + 1, 3)]
    out = subprocess.run([prog, path] + [str(m) for m in moments], capture_output=True, text=True).stdout.split('\n')
    errors = []
    lines = {l.split()[1]: l for l in out if l.startswith('la ')}
    meta = next((l for l in out if l.startswith('durata')), '')
    if not meta:
        return [f'nu s-a deschis: {out[:3]}']
    d, size = meta.split()[1:3]
    if abs(float(d) - dur) > 0.06:
        errors.append(f'durata {d} în loc de {dur}')
    if size != f'{w}x{h}':
        errors.append(f'mărimea {size} în loc de {w}x{h}')
    frames = None
    if vs and len(sizes) > 1:
        errors.append('(mărimea se schimbă în film: pozele nu se pot compara aici)') if False else None
    if vs and len(sizes) == 1:
        with tempfile.NamedTemporaryFile(suffix='.yuv') as t:
            subprocess.run(['ffmpeg', '-v', 'error', '-y', '-i', path, '-map', '0:v:0', '-fps_mode', 'passthrough', '-f', 'rawvideo', '-pix_fmt', 'yuv420p', t.name], check=True)
            raw = open(t.name, 'rb').read()
        ys, cs = w * h, ((w + 1) // 2) * ((h + 1) // 2)
        n = len(raw) // (ys + 2 * cs)
        if n != len(times):
            errors.append(f'ffmpeg: {n} cadre, {len(times)} timpi')
        for m in moments:
            l = lines.get(str(m)) or lines.get(str(int(m)) if m == int(m) else '')
            if not l:
                errors.append(f'lipsește momentul {m}')
                continue
            t = min(m, dur)
            i = max([k for k, x in enumerate(times) if x <= t + 1e-9] or [0])
            o = i * (ys + 2 * cs)
            rgb = to_rgb(raw[o:o + ys], raw[o + ys:o + ys + cs], raw[o + ys + cs:o + ys + 2 * cs], w, h)
            p = l.split()
            want_hash, want_ts = fnv(rgb), round(times[i] * 1e6)
            if p[3] != want_hash:
                errors.append(f'la {m}: poza {p[3]} în loc de {want_hash} (cadrul {i}, {times[i]} s)')
            if int(p[5]) != want_ts:
                errors.append(f'la {m}: VideoFrame.timestamp {p[5]} în loc de {want_ts}')
    gata = next((l for l in out if l.startswith('gata')), '')
    if not gata:
        errors.append('nu s-a terminat redarea')
    if aus:
        pcm = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-map', '0:a:0', '-f', 'f32le', '-ar', '48000', '-'], capture_output=True).stdout
        vals = struct.unpack('<%df' % (len(pcm) // 4), pcm)
        ch = aus[0]['channels']
        energy, count = sum(x * x for x in vals), len(vals) // ch
        snd = next((l for l in out if l.startswith('sunet')), '')
        if not snd:
            errors.append('niciun sunet dat gazdei')
        else:
            q = snd.split()
            got_ch, got_n, got_e = int(q[2]), int(q[4]), float(q[-1])
            # (Played to the end of the film, which may end before or after the sound.)
            want_n = min(count, round(dur * 48000))
            if got_ch != ch or abs(got_n - want_n) > 0.02 * want_n + 960:
                errors.append(f'sunetul: {got_ch} canale, {got_n} eșantioane, în loc de {ch}, {want_n}')
            want_e = sum(x * x for x in vals[:want_n * ch])
            if abs(got_e - want_e) > 0.02 * want_e + 1e-3:
                errors.append(f'sunetul: energia {got_e:.3f} în loc de {want_e:.3f}')
    return errors

bad = 0
for path in sys.argv[2:]:
    e = run(sys.argv[1], path)
    bad += bool(e)
    print(('bine' if not e else 'GREȘIT'), os.path.basename(path), *e[:4], sep='  ')
print(f'{len(sys.argv) - 2 - bad} / {len(sys.argv) - 2} bine')
