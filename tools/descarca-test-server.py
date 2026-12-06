#!/usr/bin/env python3
"""P6-TUF-85: the HTTP server the `descarca` scenario talks to (127.0.0.1:<port>, the guest sees it as 10.0.2.2:<port>).

  /fisier.bin          3 MiB of fixed bytes, with Range (206), ETag and Last-Modified
  /fisier.bin.sha256   its SHA-256 ("<hex>  fisier.bin")
  /muta                302 -> /fisier.bin
  /taie.bin            the same bytes, but the first answer for every start offset is cut after 200 KiB, and the first
                       request for any piece that does not start at 0 gets 503 with Retry-After: 1
  /fara-range.bin      1 MiB that ignores Range (always 200, whole)
  /relua.bin           like /fisier.bin, counted apart (the resume test: the second run must not ask again)
Every request is counted; the largest number of connections open at once and the bytes sent go to <stats file> (JSON),
which tools/after-descarca.sh reads. Python standard library only.
"""
import hashlib, json, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 18471
STATS = sys.argv[2] if len(sys.argv) > 2 else "descarca-stats.json"
DATA = b"".join(hashlib.sha256(i.to_bytes(4, "little")).digest() for i in range(3 * 1024 * 1024 // 32))
SMALL = DATA[: 1 << 20]
SUM = hashlib.sha256(DATA).hexdigest()
ETAG = '"cyber-' + SUM[:16] + '"'
CUT = 200 * 1024

lock = threading.Lock()
stats = {"relua": [], "cereri": 0, "deodata": 0, "max_deodata": 0, "octeti": {}, "taiate": 0, "pauze": 0, "sha256": SUM}
seen_cut, seen_pause = set(), set()


def save():
    with open(STATS, "w") as f:
        json.dump(stats, f)


class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def _send(self, code, body, extra=()):
        self.send_response(code)
        for k, v in extra:
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        with lock:
            stats["cereri"] += 1
            stats["deodata"] += 1
            stats["max_deodata"] = max(stats["max_deodata"], stats["deodata"])
            save()
        try:
            self._get()
        finally:
            with lock:
                stats["deodata"] -= 1
                save()

    def _count(self, path, n):
        with lock:
            stats["octeti"][path] = stats["octeti"].get(path, 0) + n
            save()

    def _get(self):
        path = self.path
        if path == "/fisier.bin.sha256":
            return self._send(200, (SUM + "  fisier.bin\n").encode())
        if path == "/muta":
            return self._send(302, b"", [("Location", "/fisier.bin")])
        if path == "/fara-range.bin":
            self._count(path, len(SMALL))
            return self._send(200, SMALL)
        if path not in ("/fisier.bin", "/taie.bin", "/relua.bin"):
            return self._send(404, b"nu exista\n")
        meta = [("ETag", ETAG), ("Last-Modified", "Sat, 05 Dec 2026 12:00:00 GMT"), ("Accept-Ranges", "bytes")]
        rng = self.headers.get("Range")
        if not rng:
            self._count(path, len(DATA))
            return self._send(200, DATA, meta)
        a, b = rng.removeprefix("bytes=").split("-")
        a, b = int(a), min(int(b), len(DATA) - 1)
        if path == "/relua.bin":
            with lock:
                stats["relua"].append([a, b])
        if self.headers.get("If-Range") not in (None, ETAG, "Sat, 05 Dec 2026 12:00:00 GMT"):
            self._count(path, len(DATA))
            return self._send(200, DATA, meta)
        body = DATA[a: b + 1]
        if path == "/taie.bin" and a > 0 and b > 0:
            with lock:
                first = a not in seen_pause and (a // (len(DATA) // 8)) not in seen_pause
                if first:
                    seen_pause.add(a // (len(DATA) // 8))
                    seen_pause.add(a)
                    stats["pauze"] += 1
            if first:
                return self._send(503, b"pauza\n", [("Retry-After", "1")])
        self.send_response(206)
        for k, v in meta:
            self.send_header(k, v)
        self.send_header("Content-Range", f"bytes {a}-{b}/{len(DATA)}")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        if path == "/taie.bin" and b > 0:
            with lock:
                cut = a not in seen_cut and len(body) > CUT
                seen_cut.add(a)
                if cut:
                    stats["taiate"] += 1
            if cut:
                self.wfile.write(body[:CUT])
                self._count(path, CUT)
                self.close_connection = True
                return
        self.wfile.write(body)
        self._count(path, len(body))


if __name__ == "__main__":
    save()
    ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()
