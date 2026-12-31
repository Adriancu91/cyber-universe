#!/usr/bin/env python3
"""P6-717: the test package `cu_bucati` = the night-1 test package (tests/disk/auto-lista-noaptea-1/antrenare/pachet) with
its whole sequence next to it: 12 chunks (the same symbol counts as its index.json, new bytes, tokens < 64), index.json,
reteta.json (sha256.index.json, sir.sha256_tot) and SHA256SUMS rewritten so that SHA256SUMS lists EVERY file of the folder,
chunks included (the form `antrenare verifica-pachet` wants, as Kronos's linia_noua_16x768). Deterministic.

    python3 tools/gen-test-pachet-bucati.py   (writes tests/disk/auto-lista-pachet-bucati-stick/antrenare/pachete/cu_bucati)
"""
import hashlib, json, random, shutil, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "tests/disk/auto-lista-noaptea-1/antrenare/pachet"
OUT = ROOT / "tests/disk/auto-lista-pachet-bucati-stick/antrenare/pachete/cu_bucati"


def sha(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def main() -> int:
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    rnd = random.Random(717)
    ix = json.loads((SRC / "index.json").read_text(encoding="utf-8"))
    tot = hashlib.sha256()
    for b in ix["bucati"]:
        data = b"".join(rnd.randrange(64).to_bytes(2, "little") for _ in range(b["simboluri"]))
        (OUT / b["fisier"]).write_bytes(data)
        b["sha256"] = sha(data)
        tot.update(data)
    ix["sha256_tot"] = tot.hexdigest()
    ixb = (json.dumps(ix, ensure_ascii=False, indent=1) + "\n").encode()
    (OUT / "index.json").write_bytes(ixb)
    for n in ("FORMAT.md", "ferestre.bin", "start_f32.kgr"):
        shutil.copy(SRC / n, OUT / n)
    r = json.loads((SRC / "reteta.json").read_text(encoding="utf-8"))
    r["sha256"]["index.json"] = sha(ixb)
    r["sir"]["sha256_tot"] = ix["sha256_tot"]
    (OUT / "reteta.json").write_bytes((json.dumps(r, ensure_ascii=False, indent=1) + "\n").encode())
    names = sorted(p.name for p in OUT.iterdir() if p.name != "SHA256SUMS")
    (OUT / "SHA256SUMS").write_text("".join(f"{sha((OUT / n).read_bytes())}  {n}\n" for n in names))
    print(f"{OUT}: {len(names)} fisiere in SHA256SUMS ({len(ix['bucati'])} bucati)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
