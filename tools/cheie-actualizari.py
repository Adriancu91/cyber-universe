#!/usr/bin/env python3
"""The project's signing key for OS releases (P6-TUF-25; decisions of 5 Dec 11:49 and 12:26). No agent ever makes it:
Adrian runs this himself, on TUF, in a terminal:
  tools/cheie-actualizari.py nou          -> a new key: the PEM goes straight into the GitHub secret
                                             CHEIE_SEMNARE_ACTUALIZARI (`gh secret set`, through a pipe, never a file);
                                             the 64 characters for PAPER are shown once on the screen; the public key is
                                             written to boot/initrd/etc/cheie-actualizari.pub (the only part for the repo)
  tools/cheie-actualizari.py din-hartie   -> asks for the 64 characters from paper and puts the same key in the secret
                                             again (and the same public key in the repo)
Nothing private is written to a file or a log."""
import subprocess, sys
from pathlib import Path
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import ec

ROOT = Path(__file__).resolve().parent.parent
PUB = ROOT / "boot/initrd/etc/cheie-actualizari.pub"
REPO = "Adriancu91/cyber-universe"
SECRET = "CHEIE_SEMNARE_ACTUALIZARI"


def store(key, show_paper):
    pem = key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption())
    r = subprocess.run(["gh", "secret", "set", SECRET, "--repo", REPO], input=pem, stdout=subprocess.DEVNULL)
    if r.returncode != 0:
        sys.exit(f"gh secret set a esuat (cod {r.returncode}): nimic schimbat in repo; ruleaza `gh auth login` si incearca din nou")
    print(f"secretul {SECRET} e pus in GitHub ({REPO})")
    pub = key.public_key().public_bytes(serialization.Encoding.X962, serialization.PublicFormat.UncompressedPoint).hex()
    PUB.write_text(pub + "\n")
    print(f"cheia publica scrisa in {PUB.relative_to(ROOT)}: pune-o in repo cu un commit")
    if show_paper:
        d = key.private_numbers().private_value.to_bytes(32, "big").hex()
        print("\nPENTRU HARTIE - copiaza de mana acum; nu se mai arata si nu e scrisa nicaieri:")
        print("  " + " ".join(d[i:i + 4] for i in range(0, 64, 4)))
        input("\napasa Enter dupa ce ai copiat (ecranul se curata)")
        print("\033[2J\033[3J\033[H", end="", flush=True)


if len(sys.argv) == 2 and sys.argv[1] == "nou":
    store(ec.generate_private_key(ec.SECP256R1()), True)
elif len(sys.argv) == 2 and sys.argv[1] == "din-hartie":
    hexd = "".join(c for c in input("cele 64 de caractere: ") if c in "0123456789abcdefABCDEF")
    if len(hexd) != 64:
        sys.exit(f"am citit {len(hexd)} caractere, trebuie 64")
    store(ec.derive_private_key(int(hexd, 16), ec.SECP256R1()), False)
else:
    sys.exit(__doc__)
