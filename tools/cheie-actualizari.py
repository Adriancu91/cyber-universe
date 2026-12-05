#!/usr/bin/env python3
"""The project's signing key for OS releases (P6-TUF-25, decision of 5 Dec: a GitHub secret in CI + a paper copy kept
by Adrian, never on the stick). Run on a trusted computer, by Adrian or the centre, never by CI:
  tools/cheie-actualizari.py nou          -> a new key: prints the 64 hex characters for PAPER and the PEM for the
                                             GitHub secret CHEIE_SEMNARE_ACTUALIZARI; writes the public key to
                                             boot/initrd/etc/cheie-actualizari.pub (the only part that goes in the repo)
  tools/cheie-actualizari.py din-hartie   -> asks for the 64 characters from paper and prints the same PEM and public key
Nothing private is written to disk."""
import sys
from pathlib import Path
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import ec

PUB = Path(__file__).resolve().parent.parent / "boot/initrd/etc/cheie-actualizari.pub"


def show(key):
    d = key.private_numbers().private_value.to_bytes(32, "big").hex()
    pem = key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()).decode()
    pub = key.public_key().public_bytes(serialization.Encoding.X962, serialization.PublicFormat.UncompressedPoint).hex()
    print("PENTRU HARTIE (de copiat de mana, in grupe de 4):")
    print("  " + " ".join(d[i:i + 4] for i in range(0, 64, 4)))
    print("\nPENTRU SECRETUL GITHUB CHEIE_SEMNARE_ACTUALIZARI (gh secret set CHEIE_SEMNARE_ACTUALIZARI):")
    print(pem)
    PUB.write_text(pub + "\n")
    print(f"cheia publica scrisa in {PUB.relative_to(PUB.parents[3])} (ea se pune in repo; restul NU)")


if len(sys.argv) == 2 and sys.argv[1] == "nou":
    show(ec.generate_private_key(ec.SECP256R1()))
elif len(sys.argv) == 2 and sys.argv[1] == "din-hartie":
    hexd = "".join(c for c in input("cele 64 de caractere: ") if c in "0123456789abcdefABCDEF")
    if len(hexd) != 64:
        sys.exit(f"am citit {len(hexd)} caractere, trebuie 64")
    show(ec.derive_private_key(int(hexd, 16), ec.SECP256R1()))
else:
    sys.exit(__doc__)
