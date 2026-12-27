#!/usr/bin/env python3
"""Checks the Opus encoder's test set (made by `cargo run --release --example opus -- <dir>`).

For every packet, the reference decoder libopus (the system's libopus.so.0, only as a test tool) must end in the
same range-coder state as our encoder (OPUS_GET_FINAL_RANGE); then the decoded sound is compared with the
original (level and signal-to-noise ratio), and ffmpeg must read the .opus and .webm files without an error.
Usage: python3 tools/proba_opus.py <dir>
"""
import ctypes
import math
import struct
import subprocess
import sys

import numpy as np

lib = ctypes.CDLL("libopus.so.0")
lib.opus_decoder_create.restype = ctypes.c_void_p
lib.opus_decode_float.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int32, ctypes.POINTER(ctypes.c_float), ctypes.c_int, ctypes.c_int]
GET_FINAL_RANGE = 4031

d = sys.argv[1]
ok = bad = 0
fails = []
for line in open(d + "/lista.txt"):
    parts = line.split()
    base, ch, npk = parts[:3]
    fr = int(parts[3]) if len(parts) > 3 else 960
    ch = int(ch)
    raw = open(base + ".pkt", "rb").read()
    err = ctypes.c_int()
    dec = lib.opus_decoder_create(48000, ch, ctypes.byref(err))
    buf = (ctypes.c_float * (960 * ch))()
    out = []
    pos = 0
    mism = 0
    n = 0
    while pos < len(raw):
        rng, ln = struct.unpack_from("<IH", raw, pos)
        pos += 6
        pkt = raw[pos:pos + ln]
        pos += ln
        got = lib.opus_decode_float(ctypes.c_void_p(dec), pkt, ln, buf, 960, 0)
        fr_ = ctypes.c_uint32()
        lib.opus_decoder_ctl(ctypes.c_void_p(dec), GET_FINAL_RANGE, ctypes.byref(fr_))
        if got != fr or fr_.value != rng:
            mism += 1
        out.append(np.frombuffer(bytes(buf), dtype=np.float32)[: max(got, 0) * ch].copy())
        n += 1
    y = np.concatenate(out).reshape(-1, ch)[120:]
    x = np.fromfile(base + ".f32", dtype=np.float32).reshape(-1, ch)
    y = y[: len(x)]
    ex = float(np.sum(x.astype(np.float64) ** 2))
    if not math.isfinite(ex) or not np.all(np.isfinite(x)) or float(np.max(np.abs(x))) > 2:
        snr, lvl = float("nan"), float("nan")  # the original is not a sound (NaN, infinities): only the stream is checked
    elif ex > 0:
        en = float(np.sum((x - y).astype(np.float64) ** 2))
        snr = 10 * math.log10(ex / max(en, 1e-30))
        lvl = 10 * math.log10(float(np.sum(y.astype(np.float64) ** 2)) / ex + 1e-30)
    else:
        snr = float("inf")
        lvl = 0.0 if float(np.max(np.abs(y))) < 1e-4 else 99.0
    ff = []
    for ext in ("opus", "webm"):
        r = subprocess.run(["ffmpeg", "-v", "error", "-xerror", "-i", base + "." + ext, "-f", "null", "-"], capture_output=True, text=True)
        ff.append("ok" if r.returncode == 0 and not r.stderr.strip() else "EROARE " + r.stderr.strip()[:80])
    good = mism == 0 and ff == ["ok", "ok"]
    ok += good
    bad += not good
    name = base.split("/")[-1]
    print("%-28s pachete %4d  intervalul diferit la %3d  tăria %+6.2f dB  S/Z %6.1f dB  ffmpeg %s %s" % (name, n, mism, lvl, snr, ff[0], ff[1]))
print("bune: %d, greșite: %d" % (ok, bad))
