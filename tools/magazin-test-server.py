#!/usr/bin/env python3
"""Imitation of the store's catalog host for the `magazin` QEMU scenario (P6-TUF-26): HTTPS (TLS 1.3, certificate for
test.cyber.local from tls/tests/data) on 127.0.0.1:18447, reached by the guest as 10.0.2.2:18447.
The catalog is signed with the TEST key of tools/update-test-server.py (derived from a fixed text, not a secret).
  /bun/       catalog.toml + catalog.sig: salut 1.0, cere-salut 0.1 (needs salut), `stricat` (its sum does not match
              the package) and `alt-nume` (the package inside is salut)
  /nou/       the same apps signed, with salut 1.1 (salut-1.1.cum: for `magazin actualizari` / `actualizeaza`)
  /strain/    the good catalog signed with another key
  /nesemnat/  the good catalog without catalog.sig
  /pachete/<f>.cum  the module packages built by tools/build.sh (newest build/disk-*/pachete)."""
import glob, hashlib, importlib.util, os, socket, ssl, sys, threading

HERE = sys.path[0]
def load(name, file):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, file))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m

mk = load("mk", "mkcatalog.py")
# The same derivation as tools/update-test-server.py (the OS of the test trusts that key).
from cryptography.hazmat.primitives.asymmetric import ec
def test_key(seed):
    n = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
    d = int.from_bytes(hashlib.sha256(seed.encode()).digest(), "big") % (n - 1) + 1
    return ec.derive_private_key(d, ec.SECP256R1())
KEY = test_key("cyber-universe: cheia de TEST pentru actualizari")
FOREIGN = test_key("altcineva: cheie straina")

BUILD = os.path.join(HERE, "..", "build")
folder = max(glob.glob(os.path.join(BUILD, "disk-*", "pachete")), key=lambda d: os.path.getmtime(os.path.join(d, "salut.cum")))
PACKAGES = {f: open(os.path.join(folder, f), "rb").read() for f in ("salut.cum", "cere-salut.cum")}
BASE = "https://test.cyber.local:18447/pachete/"


def with_version(package, version):
    """The same package with another version in module.toml (step 3: an update to put in place)."""
    import io, tarfile
    src, out = tarfile.open(fileobj=io.BytesIO(package)), io.BytesIO()
    with tarfile.open(fileobj=out, mode="w", format=tarfile.USTAR_FORMAT) as dst:
        for m in src.getmembers():
            data = src.extractfile(m).read() if m.isfile() else None
            if m.name == "module.toml":
                data = data.replace(b'version = "1.0"', f'version = "{version}"'.encode())
                m.size = len(data)
            dst.addfile(m, io.BytesIO(data) if data is not None else None)
    return out.getvalue()


PACKAGES["salut-1.1.cum"] = with_version(PACKAGES["salut.cum"], "1.1")


def catalog(salut_version):
    s, c = PACKAGES["salut.cum"], PACKAGES["cere-salut.cum"]
    bad = hashlib.sha256(s + b"x").hexdigest()
    return mk.catalog(7 if salut_version == "1.0" else 8, [
        mk.entry("salut", salut_version, s if salut_version == "1.0" else PACKAGES["salut-1.1.cum"],
                 BASE + ("salut.cum" if salut_version == "1.0" else "salut-1.1.cum"), "Unelte", "Modul de proba: spune salut", ["fisiere-proprii"]),
        mk.entry("cere-salut", "0.1", c, BASE + "cere-salut.cum", "Dezvoltare", "Modul de proba care are nevoie de salut", [], ["salut"]),
        mk.entry("stricat", "1.0", s, BASE + "salut.cum", "Jocuri", "Pachet cu suma gresita", sha=bad),
        mk.entry("alt-nume", "1.0", s, BASE + "salut.cum", "Jocuri", "Pachet cu alt nume inauntru"),
    ])


GOOD, NEW = catalog("1.0"), catalog("1.1")
FILES = {
    "/bun/catalog.toml": GOOD, "/bun/catalog.sig": mk.sign(GOOD, KEY),
    "/nou/catalog.toml": NEW, "/nou/catalog.sig": mk.sign(NEW, KEY),
    "/strain/catalog.toml": GOOD, "/strain/catalog.sig": mk.sign(GOOD, FOREIGN),
    "/nesemnat/catalog.toml": GOOD,
}
FILES.update({"/pachete/" + f: d for f, d in PACKAGES.items()})

ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.minimum_version = ssl.TLSVersion.TLSv1_3
ctx.load_cert_chain(os.path.join(HERE, "..", "tls/tests/data/ec.pem"), os.path.join(HERE, "..", "tls/tests/data/ec.key"))


def handle(conn):
    data = b""
    while b"\r\n\r\n" not in data:
        d = conn.recv(4096)
        if not d:
            break
        data += d
    line = data.split(b"\r\n")[0].decode("latin-1")
    parts = line.split(" ")
    path = parts[1] if len(parts) == 3 and parts[0] == "GET" else ""
    body = FILES.get(path)
    if body is None:
        conn.sendall(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnu exista")
        return "404 " + path
    conn.sendall(f"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode() + body)
    return f"200 {path} ({len(body)} octeti)"


srv = socket.socket()
srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(("127.0.0.1", 18447))
srv.listen(4)
print("magazin-test-server: pachete din", folder, flush=True)
while True:
    raw, _ = srv.accept()
    raw.settimeout(20)
    try:
        conn = ctx.wrap_socket(raw, server_side=True)
        print("magazin-test-server:", handle(conn), flush=True)
        conn.unwrap()
    except Exception as e:
        print("magazin-test-server:", type(e).__name__, e, file=sys.stderr, flush=True)
    finally:
        raw.close()
