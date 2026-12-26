#!/usr/bin/env python3
"""Checks our Opus decoder against libopus (the system's libopus.so.0, only as a test tool).

Usage: python3 tools/proba_opus_dec.py <dir> [<dir> …]
Every <name>.opus of the dirs (Ogg Opus) is cut into raw packets (<name>.pkt); every <name>.pkt (also those
made by examples/opus.rs) is decoded by libopus packet by packet; then `cargo run --release --example opus_dec`
decodes the same packets, and for each packet the final ranges and the samples are compared.
"""
import ctypes
import glob
import os
import struct
import subprocess
import sys

import numpy as np

lib = ctypes.CDLL("libopus.so.0")
lib.opus_decoder_create.restype = ctypes.c_void_p
lib.opus_decode_float.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int32, ctypes.POINTER(ctypes.c_float), ctypes.c_int, ctypes.c_int]


def ogg_packets(b):
    out, part, at = [], b"", 0
    while True:
        j = b.find(b"OggS", at)
        if j < 0:
            break
        ns = b[j + 26]
        lac = b[j + 27:j + 27 + ns]
        p = j + 27 + ns
        for l in lac:
            part += b[p:p + l]
            p += l
            if l < 255:
                out.append(part)
                part = b""
        at = p
    return out


items = []
for d in sys.argv[1:]:
    for f in sorted(glob.glob(d + "/*.opus")):
        base = f[:-5]
        if os.path.exists(base + ".f32"):
            continue  # made by examples/opus.rs: its .pkt is already there
        pk = ogg_packets(open(f, "rb").read())
        ch = pk[0][9]
        with open(base + ".pkt", "wb") as o:
            for p in pk[2:]:
                o.write(struct.pack("<IH", 0, len(p)) + p)
        items.append((base, ch))
    for f in sorted(glob.glob(d + "/*.pkt")):
        base = f[:-4]
        if any(b == base for b, _ in items):
            continue
        # channels from the TOC of the first packet when the encoder's list is not there
        raw = open(f, "rb").read()
        ch = 2 if raw[6] & 4 else 1
        items.append((base, ch))
lst = "/tmp/opus_dec_list.txt"
open(lst, "w").write("".join("%s %d\n" % it for it in items))
here = os.path.dirname(os.path.abspath(__file__)) + "/.."
r = subprocess.run(["cargo", "run", "--release", "-q", "--example", "opus_dec", "--", lst], cwd=here, capture_output=True, text=True)
print(r.stdout + r.stderr, end="")
good = bad = 0
worst_all = 0.0
for base, ch in items:
    raw = open(base + ".pkt", "rb").read()
    err = ctypes.c_int()
    dec = lib.opus_decoder_create(48000, ch, ctypes.byref(err))
    buf = (ctypes.c_float * (5760 * ch))()
    ref, rngs = [], []
    at = 0
    while at + 6 <= len(raw):
        ln = struct.unpack_from("<H", raw, at + 4)[0]
        p = raw[at + 6:at + 6 + ln]
        at += 6 + ln
        n = lib.opus_decode_float(ctypes.c_void_p(dec), p, ln, buf, 5760, 0)
        fr = ctypes.c_uint32()
        lib.opus_decoder_ctl(ctypes.c_void_p(dec), 4031, ctypes.byref(fr))
        rngs.append(fr.value)
        ref.append(np.frombuffer(bytes(buf), dtype=np.float32)[: max(n, 0) * ch].copy())
    ours_r = np.frombuffer(open(base + ".rng", "rb").read(), dtype=np.uint32)
    ours = np.fromfile(base + ".dec", dtype=np.float32)
    ref = np.concatenate(ref) if ref else np.zeros(0, np.float32)
    mism = int(np.sum(ours_r != np.array(rngs, dtype=np.uint32))) if len(ours_r) == len(rngs) else -1
    same_len = len(ours) == len(ref)
    worst = float(np.max(np.abs(ours - ref))) if same_len and len(ref) else float("inf")
    ok = mism == 0 and same_len and worst <= 1e-3
    good += ok
    bad += not ok
    worst_all = max(worst_all, worst if ok else 0)
    if not ok or "-v" in os.environ.get("OPUS_VERBOSE", ""):
        print("%-40s pachete %4d  intervalul diferit la %4d  eșantioane %s  cel mai mult %.2e" % (base.split("/")[-1], len(rngs), mism, "la fel de multe" if same_len else "%d / %d" % (len(ours), len(ref)), worst))
print("bune: %d, greșite: %d, cea mai mare diferență la cele bune: %.2e" % (good, bad, worst_all))
