#!/usr/bin/env python3
"""P6-573: prints the OS's public update key (hex of 04||x||y, as in boot/initrd/etc/cheie-actualizari.pub) as a PEM
public key, so openssl can check a release signature against it. Standard library only (the CI runner has no extras).
    tools/cheie-pem.py boot/initrd/etc/cheie-actualizari.pub > cheie.pem
"""
import base64
import sys

# DER prefix of a SubjectPublicKeyInfo for an uncompressed P-256 point (id-ecPublicKey, prime256v1, BIT STRING of 66 bytes).
PREFIX = bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200")


def main() -> int:
    if len(sys.argv) != 2:
        print("folosire: cheie-pem.py <fisierul cheii publice>", file=sys.stderr)
        return 2
    text = "".join(open(sys.argv[1], encoding="ascii").read().split())
    try:
        point = bytes.fromhex(text)
    except ValueError:
        print("cheie-pem: cheia nu e hex", file=sys.stderr)
        return 1
    if len(point) != 65 or point[0] != 4:
        print(f"cheie-pem: cheia trebuie sa fie 04||x||y (65 de octeti), are {len(point)}", file=sys.stderr)
        return 1
    b64 = base64.b64encode(PREFIX + point).decode()
    print("-----BEGIN PUBLIC KEY-----")
    for i in range(0, len(b64), 64):
        print(b64[i:i + 64])
    print("-----END PUBLIC KEY-----")
    return 0


if __name__ == "__main__":
    sys.exit(main())
