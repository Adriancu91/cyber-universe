#!/usr/bin/env python3
"""The proof of the VP8 decoder: makes films with libvpx (through ffmpeg) — of key frames only, then (with `--inter`)
with frames predicted from others —, decodes them with our decoder (`examples/vp8_dec`) and with ffmpeg's, and
compares every shown frame byte by byte.

Usage: python3 tools/proba_vp8_dec.py [--inter] <work folder> [more films (.ivf) ...]
Needs ffmpeg with libvpx. Nothing of this goes into the hub: the films are made again each time.
"""
import collections
import os
import subprocess
import sys

args = sys.argv[1:]
inter = args[0] == "--inter"
if inter:
    args = args[1:]
work = args[0]
ours = args[1:]
os.makedirs(work, exist_ok=True)
here = os.path.dirname(os.path.abspath(__file__))
dec = os.path.join(here, "..", "target", "release", "examples", "vp8_dec")

SOURCES = {
    "test": "testsrc=size={s}:rate=10",
    "mandel": "mandelbrot=size={s}:rate=10",
    "bars": "smptebars=size={s}:rate=10",
    "noise": "nullsrc=size={s}:rate=10,geq=lum='random(1)*255':cb='random(2)*255':cr='random(3)*255'",
    "life": "life=size={s}:rate=10:mold=10:ratio=0.1",
    "rgb": "rgbtestsrc=size={s}:rate=10",
}
# (name, source, size, frames, libvpx options)
CASES = []
for size in ["1x1", "2x2", "15x9", "16x16", "17x33", "33x17", "64x48", "176x144", "352x288"]:
    CASES.append(("test", size, 4, ["-b:v", "400k"]))
for src in ["mandel", "bars", "noise", "life", "rgb"]:
    CASES.append((src, "176x144", 4, ["-b:v", "300k"]))
for q in [0, 4, 20, 40, 63]:
    CASES.append(("mandel", "160x120", 3, ["-qmin", str(q), "-qmax", str(q), "-crf", str(q), "-b:v", "0"]))
for parts in [2, 4, 8]:
    CASES.append(("test", "320x240", 3, ["-b:v", "500k", "-slices", str(parts)]))
for sharp in [0, 3, 7]:
    CASES.append(("noise", "96x64", 3, ["-b:v", "200k", "-sharpness", str(sharp)]))
for profile in [1, 2, 3]:
    CASES.append(("test", "176x144", 3, ["-b:v", "300k", "-profile:v", str(profile)]))
CASES.append(("noise", "176x144", 3, ["-b:v", "50k"]))
CASES.append(("noise", "176x144", 3, ["-b:v", "20M", "-qmin", "0", "-qmax", "0", "-crf", "0"]))
CASES.append(("test", "176x144", 3, ["-b:v", "300k", "-deadline", "realtime", "-cpu-used", "8"]))
CASES.append(("bars", "176x144", 3, ["-b:v", "300k", "-error-resilient", "partitions", "-slices", "4"]))
CASES.append(("mandel", "176x144", 3, ["-b:v", "300k", "-static-thresh", "1000"]))
CASES.append(("life", "176x144", 3, ["-crf", "10", "-b:v", "1M"]))

# Films that move, with frames predicted from the last one, the golden one and the altref one (hidden frames).
MOVING = "mandelbrot=size=640x480:rate=25,crop={w}:{h}:'t*37':'t*23'"
INTER = []
for size in ["15x9", "33x17", "176x144", "352x288"]:
    INTER.append(("test2", size, 20, ["-b:v", "300k"]))
for rate in ["30k", "100k", "400k", "3M"]:
    INTER.append(("moving", "176x144", 25, ["-b:v", rate]))
INTER.append(("moving", "176x144", 30, ["-b:v", "200k", "-auto-alt-ref", "1", "-lag-in-frames", "16", "-arnr-maxframes", "5", "-arnr-strength", "3"]))
INTER.append(("test2", "160x120", 30, ["-b:v", "150k", "-auto-alt-ref", "1", "-lag-in-frames", "25"]))
INTER.append(("life", "176x144", 25, ["-b:v", "200k"]))
INTER.append(("noise", "96x64", 12, ["-b:v", "300k"]))
INTER.append(("mandel", "176x144", 25, ["-b:v", "100k", "-g", "8"]))
INTER.append(("moving", "176x144", 25, ["-b:v", "150k", "-deadline", "realtime", "-cpu-used", "8"]))
INTER.append(("moving", "176x144", 25, ["-b:v", "150k", "-error-resilient", "1"]))
INTER.append(("moving", "176x144", 20, ["-b:v", "150k", "-sharpness", "5"]))
INTER.append(("moving", "320x240", 20, ["-b:v", "400k", "-slices", "4"]))
for profile in [1, 2, 3]:
    INTER.append(("moving", "176x144", 20, ["-b:v", "120k", "-profile:v", str(profile)]))
INTER.append(("moving", "176x144", 20, ["-b:v", "150k", "-noise-sensitivity", "2", "-static-thresh", "200"]))
INTER.append(("bars", "176x144", 15, ["-b:v", "100k"]))
# Two passes: only then does libvpx make altref frames that are not shown.
INTER.append(("moving", "176x144", 40, ["2pass", "-b:v", "200k", "-auto-alt-ref", "1", "-lag-in-frames", "16"]))
INTER.append(("moving", "99x67", 50, ["2pass", "-b:v", "80k", "-auto-alt-ref", "1", "-lag-in-frames", "25", "-arnr-maxframes", "7", "-arnr-strength", "5"]))
INTER.append(("test2", "176x144", 50, ["2pass", "-b:v", "150k", "-auto-alt-ref", "1", "-lag-in-frames", "20", "-g", "60"]))
SOURCES["test2"] = "testsrc2=size={s}:rate=25"

films = []
if inter:
    CASES = []
    for i, (src, size, frames, opts) in enumerate(INTER):
        name = os.path.join(work, "i%02d-%s-%s.ivf" % (i, src, size))
        w, h = size.split("x")
        source = MOVING.format(w=w, h=h) if src == "moving" else SOURCES[src].format(s=size)
        run = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", source, "-t", "%.2f" % (frames / 25), "-c:v", "libvpx"]
        if opts[0] == "2pass":
            log = os.path.join(work, "pass%02d" % i)
            subprocess.run(run + opts[1:] + ["-pass", "1", "-passlogfile", log, "-f", "ivf", "/dev/null"], check=True)
            opts = opts[1:] + ["-pass", "2", "-passlogfile", log]
        subprocess.run(run + opts + [name], check=True)
        films.append(name)
for i, (src, size, frames, opts) in enumerate(CASES):
    name = os.path.join(work, "k%02d-%s-%s.ivf" % (i, src, size))
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", SOURCES[src].format(s=size),
                    "-frames:v", str(frames), "-c:v", "libvpx", "-g", "1", "-keyint_min", "1", "-auto-alt-ref", "0"] + opts + [name], check=True)
    films.append(name)
films += ours

same = frames_total = 0
seen = collections.Counter()
bad = []
for f in films:
    mine, ref = f + ".ours.yuv", f + ".ref.yuv"
    out = subprocess.run([dec, f, mine], capture_output=True, text=True).stdout.splitlines()
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-i", f, "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "yuv420p", ref], check=True)
    seen["hidden frames"] += sum("hidden" in l for l in out)
    for l in out:
        if l.startswith("kinds "):
            for name, k in zip(["mb intra", "mb intra B_PRED", "mb NEAREST", "mb NEAR", "mb ZERO", "mb NEW", "mb SPLIT", "mb golden/altref"], l.split()[1:]):
                seen[name] += int(k)
    out = [l for l in out if not l.startswith("kinds ")]
    out = [l for l in out if "hidden" not in l]
    keys = [l for l in out if "filter" in l]
    for l in keys:
        w = l.split()
        seen["filter " + w[3] + (" level>0" if w[4] != "0" else " level 0")] += 1
        seen["sharpness " + w[5]] += 1
        seen["partitions " + w[7]] += 1
        seen["segments " + w[9]] += 1
    frames_total += len(out)
    a, b = open(mine, "rb").read(), open(ref, "rb").read()
    if a == b and len(keys) == len(out):
        same += 1
    else:
        bad.append((f, len(a), len(b), [l for l in out if "filter" not in l][:3]))
print("films identical: %d / %d (frames shown: %d)" % (same, len(films), frames_total))
for k in sorted(seen):
    print("  %-24s %d" % (k, seen[k]))
for b in bad:
    print("DIFFERENT", b)
