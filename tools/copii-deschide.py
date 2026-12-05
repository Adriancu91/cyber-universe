#!/usr/bin/env python3
"""P6-TUF-41: opens a backup of Cyber Universe OS (`copie-*.cc`) on any computer that has its key.

    python3 tools/copii-deschide.py <copie.cc> <copii.cheie> [iesire.tar]

Checks every piece (ChaCha20-Poly1305) and writes the plain ustar archive (default: next to the copy, `.tar`), which
opens with `tar -xf` on Linux or with 7-Zip on Windows. A wrong key, a changed byte or a cut copy stops it, and the
half-written `.tar` is removed. The format is described in kernel/src/shell/copii.rs. Needs the `cryptography` package
(pip install cryptography) for ChaCha20-Poly1305.
"""
import hmac, os, sys

MAGIC, HEADER, TAG = b"CYBCOPI1", 32, 16


def open_copy(path, master, out):
    from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
    size = os.path.getsize(path)
    with open(path, "rb") as f, open(out + ".nou", "wb") as o:
        header = f.read(HEADER)
        if len(header) != HEADER or header[:8] != MAGIC or int.from_bytes(header[8:12], "big") != 1:
            raise ValueError("nu e o copie Cyber (antet gresit)")
        piece = int.from_bytes(header[12:16], "big")
        key = hmac.new(master, b"cyber-copii-1 cheie" + header[16:32], "sha256").digest()
        aead, at, n = ChaCha20Poly1305(key), HEADER, 0
        while at < size:
            chunk = f.read(min(piece + TAG, size - at))
            last = at + len(chunk) == size
            nonce = bytes(4) + n.to_bytes(8, "big")
            try:
                o.write(aead.decrypt(nonce, chunk, header + bytes([1 if last else 0])))
            except Exception:
                raise ValueError(f"bucata {n} nu se verifica (cheie gresita sau copie stricata)")
            at += len(chunk)
            n += 1
    os.replace(out + ".nou", out)
    return n


def main(argv):
    if len(argv) not in (3, 4):
        print(__doc__.strip().splitlines()[2].strip())
        return 2
    path, key_file = argv[1], argv[2]
    out = argv[3] if len(argv) == 4 else os.path.splitext(path)[0] + ".tar"
    with open(key_file, "rb") as f:
        master = f.read()
    try:
        n = open_copy(path, master, out)
    except ValueError as e:
        if os.path.exists(out + ".nou"):
            os.remove(out + ".nou")
        print(f"copii-deschide: {e}")
        return 1
    print(f"copii-deschide: {out} ({n} bucati verificate); deschide-l cu tar -xf sau 7-Zip")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
