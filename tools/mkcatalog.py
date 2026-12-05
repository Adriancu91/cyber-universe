#!/usr/bin/env python3
"""P6-TUF-26 (coada #24): builds the app store's catalog (catalog.toml) from a folder of module packages (.cum) and,
with a key, signs it (catalog.sig: ECDSA P-256 over the text, DER, the same key and form as the release signature of
P6-TUF-25, so the OS checks it with /etc/cheie-actualizari.pub).
  tools/mkcatalog.py <folder with .cum> <base address of the packages> <catalog number> [--cheie key.pem] [--iesire DIR]
Each package's module.toml gives name, version, description and, if present, `categorie` and `drepturi`
(docs/specs/MODULE.md). The catalog carries each package's size and SHA-256, so one signature covers every package.
Unsigned catalogs are never published: without --cheie it only prints the text (for a look).
Inspiration (ideas only): the signed indexes of F-Droid and of Linux distributions."""
import hashlib, io, os, re, sys, tarfile

CATEGORIES = ["Birou", "Internet", "Sunet si video", "Unelte", "Jocuri", "Dezvoltare"]


def manifest(data):
    with tarfile.open(fileobj=io.BytesIO(data), format=tarfile.USTAR_FORMAT) as t:
        text = t.extractfile("module.toml").read().decode()
    out = {}
    for line in text.splitlines():
        m = re.match(r'\s*([a-z_]+)\s*=\s*(.+?)\s*$', line)
        if m and not line.lstrip().startswith("#"):
            k, v = m.groups()
            out[k] = re.findall(r'"([^"]*)"', v) if v.startswith("[") else v.strip('"')
    return out


def entry(name, version, data, url, category="Unelte", description="", rights=(), depends=(), sha=None):
    return (f'[[aplicatie]]\nnume = "{name}"\nversiune = "{version}"\ncategorie = "{category}"\n'
            f'descriere = "{description}"\nmarime = {len(data)}\nsha256 = "{sha or hashlib.sha256(data).hexdigest()}"\n'
            f'url = "{url}"\ndrepturi = [{", ".join(f"{chr(34)}{r}{chr(34)}" for r in rights)}]\n'
            f'depinde = [{", ".join(f"{chr(34)}{d}{chr(34)}" for d in depends)}]\n')


def from_package(path, base):
    data = open(path, "rb").read()
    m = manifest(data)
    cat = m.get("categorie", "Unelte")
    if cat not in CATEGORIES:
        sys.exit(f"mkcatalog: {path}: categorie necunoscuta {cat!r} (una din {CATEGORIES})")
    return entry(m["name"], m["version"], data, base.rstrip("/") + "/" + os.path.basename(path), cat,
                 m.get("description", ""), m.get("drepturi", []), m.get("depends", []))


def catalog(number, entries):
    return (f"# Catalogul magazinului Cyber Universe OS (tools/mkcatalog.py)\nversiune = {number}\n\n" + "\n".join(entries)).encode()


def sign(text, key):
    from cryptography.hazmat.primitives import hashes
    from cryptography.hazmat.primitives.asymmetric import ec
    return key.sign(text, ec.ECDSA(hashes.SHA256()))


def main():
    args = sys.argv[1:]
    opt = lambda n: args[args.index(n) + 1] if n in args else None
    key_path, out = opt("--cheie"), opt("--iesire") or "."
    pos = [a for i, a in enumerate(args) if not a.startswith("--") and (i == 0 or not args[i - 1].startswith("--"))]
    if len(pos) != 3:
        sys.exit(__doc__)
    folder, base, number = pos
    text = catalog(int(number), [from_package(os.path.join(folder, f), base) for f in sorted(os.listdir(folder)) if f.endswith(".cum")])
    if not key_path:
        sys.stdout.write(text.decode())
        return
    from cryptography.hazmat.primitives import serialization
    key = serialization.load_pem_private_key(open(key_path, "rb").read(), None)
    os.makedirs(out, exist_ok=True)
    open(os.path.join(out, "catalog.toml"), "wb").write(text)
    open(os.path.join(out, "catalog.sig"), "wb").write(sign(text, key))
    print(f"mkcatalog: {out}/catalog.toml + catalog.sig")


if __name__ == "__main__":
    main()
