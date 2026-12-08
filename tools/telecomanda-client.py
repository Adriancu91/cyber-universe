#!/usr/bin/env python3
"""The remote screen's client (P6-399, C-189 step 2): connects to `telecomanda` on Cyber Universe OS (port 2324),
rebuilds the screen from the changed tiles and saves it as a PNG (overwritten at every frame), so a page or an image
viewer can show it live. View only: nothing is sent to the OS's keyboard or mouse.

  python3 telecomanda-client.py <adresa> [--port 2324] [--cheie telecomanda.cheie] [--png ecran.png] [--secunde N]

The encryption is the remote console's (tools/remote-client.py: X25519 + HKDF + ChaCha20-Poly1305 in plain Python),
with the remote screen's own labels. Plain Python, nothing to install.
Exit codes: 0 = ok, 2 = wrong key, 3 = refused (pause), 4 = cannot connect.
"""
import argparse
import hashlib
import importlib.util
import os
import socket
import struct
import sys
import time
import zlib

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location("remote_client", os.path.join(HERE, "remote-client.py"))
rc = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(rc)

GREETING = b"CYBER-ECRAN 1\n"
HELLO_LEN = 48
PORT = 2324
TILE = 64
MAX_SIDE = 8192
Refused = rc.Refused


def derive(key, secret, server_hello, client_hello):
    shared = rc.x25519(secret, server_hello[:32])
    if shared == b"\x00" * 32:
        return None
    prk = rc.hkdf_extract(hashlib.sha256(b"cyber-ecran cheie\x00" + key).digest(), shared)
    th = hashlib.sha256(b"CYBER-ECRAN 1" + server_hello + client_hello).digest()
    return rc.hkdf_expand(prk, b"c2s" + th, 32), rc.hkdf_expand(prk, b"s2c" + th, 32)


def connect(host, port, key, wait=0.0, timeout=15.0):
    """Connects and logs in. Returns the record channel (tools/remote-client.py's Channel)."""
    end = time.time() + wait
    while True:
        try:
            sock = socket.create_connection((host, port), timeout=timeout)
            hello = rc.read_until(sock, b"\n", timeout)
            if hello.startswith(GREETING):
                if b"REFUZAT" in hello:
                    sock.close()
                    raise Refused(3, hello[len(GREETING):].decode("utf-8", "replace").strip())
                hello = rc.read_until_len(sock, len(GREETING) + HELLO_LEN, timeout, hello)
                break
            sock.close()
        except (OSError, socket.timeout):
            pass
        if time.time() >= end:
            raise Refused(4, f"nu ma pot conecta la {host}:{port}")
        time.sleep(0.5)
    server_hello = hello[len(GREETING):len(GREETING) + HELLO_LEN]
    secret, chello = rc.client_hello(os.urandom(48))
    keys = derive(key, secret, server_hello, chello)
    if keys is None:
        sock.close()
        raise Refused(4, "raspuns ciudat de la server")
    ch = rc.Channel(sock, keys[0], keys[1], hello[len(GREETING) + HELLO_LEN:])
    sock.sendall(chello + ch.seal(b"AUTH"))
    sock.settimeout(timeout)
    while len(ch.inbox) < 2:
        chunk = sock.recv(4096)
        if not chunk:
            break
        ch.inbox += chunk
    if ch.inbox.startswith(b"GRESIT") or len(ch.inbox) < 2:
        sock.close()
        raise Refused(2, "GRESIT" if ch.inbox.startswith(b"GRESIT") else "conexiune inchisa")
    return ch


def read_msg(ch, timeout=30.0):
    """One message: 4 bytes of length (little-endian) + body."""
    ch.settimeout(timeout)
    buf = b""
    while len(buf) < 4:
        d = ch.recv(4 - len(buf))
        if not d:
            raise ConnectionError("conexiune inchisa")
        buf += d
    n = struct.unpack("<I", buf)[0]
    # Every message starts a record of its own, so the 4 length bytes never arrive split; the body may take long.
    ch.settimeout(max(timeout, 60.0))
    if n > 256 * 1024 * 1024:
        raise ConnectionError("mesaj prea mare")
    body = bytearray()
    while len(body) < n:
        d = ch.recv(min(1 << 20, n - len(body)))
        if not d:
            raise ConnectionError("conexiune inchisa in mijlocul unui mesaj")
        body += d
    return bytes(body)


class Screen:
    """The copy of the OS's screen (pixels 0x00RRGGBB, row-major)."""

    def __init__(self):
        self.w = self.h = 0
        self.px = []

    def apply(self, b):
        """Applies a frame message (CEC1 raw or CEC2 packed). Returns (frame number, tiles). Raises ValueError."""
        magic = b[:4]
        if magic not in (b"CEC1", b"CEC2"):
            raise ValueError("nu e un cadru")
        packed = magic == b"CEC2"
        number, w, h, n = struct.unpack_from("<IIII", b, 4)
        if not (0 < w <= MAX_SIDE and 0 < h <= MAX_SIDE):
            raise ValueError("marime gresita")
        if (w, h) != (self.w, self.h):
            self.w, self.h, self.px = w, h, [0] * (w * h)
        at = 20
        for _ in range(n):
            x, y, tw, th = struct.unpack_from("<IIII", b, at)
            at += 16
            if not (0 < tw <= TILE and 0 < th <= TILE and x + tw <= w and y + th <= h):
                raise ValueError("placa in afara ecranului")
            count = tw * th
            kind = 0
            if packed:
                kind = b[at]
                at += 1
            if kind == 0:
                pix = list(struct.unpack_from("<%dI" % count, b, at))
                at += 4 * count
            elif kind == 1:
                runs = struct.unpack_from("<I", b, at)[0]
                at += 4
                pix = []
                for _ in range(runs):
                    k, p = struct.unpack_from("<HI", b, at)
                    at += 6
                    pix.extend([p] * k)
                if len(pix) != count:
                    raise ValueError("serii gresite")
            else:
                raise ValueError("fel de placa necunoscut")
            for r in range(th):
                row = (y + r) * w + x
                self.px[row:row + tw] = pix[r * tw:(r + 1) * tw]
        if at != len(b):
            raise ValueError("octeti in plus")
        return number, n

    def hash(self):
        """FNV-1a 64 over the size and every pixel (the OS's `cyber_ecran::screen_hash`)."""
        h = 0xcbf29ce484222325 ^ ((self.w << 32) | self.h)
        data = struct.pack("<%dI" % len(self.px), *self.px)
        for byte in data:
            h ^= byte
            h = (h * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
        return h

    def png(self):
        rows = bytearray()
        raw = struct.pack("<%dI" % len(self.px), *self.px)
        for y in range(self.h):
            rows.append(0)
            line = raw[y * self.w * 4:(y + 1) * self.w * 4]
            for i in range(0, len(line), 4):
                rows += bytes((line[i + 2], line[i + 1], line[i]))

        def chunk(t, d):
            return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
        return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", self.w, self.h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(bytes(rows), 6)) + chunk(b"IEND", b""))


def main():
    ap = argparse.ArgumentParser(description="Ecranul Cyber Universe OS la distanta (doar vedere)")
    ap.add_argument("adresa")
    ap.add_argument("--port", type=int, default=PORT)
    ap.add_argument("--cheie", default="telecomanda.cheie")
    ap.add_argument("--png", default="ecran.png")
    ap.add_argument("--secunde", type=float, default=0, help="se opreste dupa atatea secunde (0 = niciodata)")
    a = ap.parse_args()
    key = rc.read_key(a.cheie)
    try:
        ch = connect(a.adresa, a.port, key)
    except Refused as e:
        print(f"telecomanda: {e}", file=sys.stderr)
        return e.code
    scr = Screen()
    end = time.time() + a.secunde if a.secunde else None
    try:
        while end is None or time.time() < end:
            try:
                m = read_msg(ch, timeout=2.0 if end else 60.0)
            except socket.timeout:
                continue
            if m.startswith(b"TXT "):
                print(m[4:].decode("utf-8", "replace"))
            elif m[:3] == b"CEC":
                number, tiles = scr.apply(m)
                tmp = a.png + ".tmp"
                with open(tmp, "wb") as f:
                    f.write(scr.png())
                os.replace(tmp, a.png)
                print(f"cadrul {number}: {tiles} placi, ecran {scr.w}x{scr.h} -> {a.png}", flush=True)
        ch.sendall(b"gata\n")
    except (ConnectionError, OSError) as e:
        print(f"telecomanda: {e}", file=sys.stderr)
    except KeyboardInterrupt:
        try:
            ch.sendall(b"gata\n")
        except OSError:
            pass
    ch.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
