#!/usr/bin/env python3
"""P6-739: two test packages for `antrenare verifica-pachet --reteta 0` (the night row without the patch phase, with
`--adunare-fara-acc`), made from tests/disk/verifica-pachet/pachete/bun (recipe 1, K 4). Deterministic.

  reteta0      recipe 0, faze.k_bucata 1, setari_model.k_bucata 1, ferestre.bin head K 1   -> BUN with --reteta 0,
                                                                                            REFUZAT without it (default 1)
  reteta0-k4   the same, but ferestre.bin's head keeps K 4 (the Kronos case of 1 Jan)     -> REFUZAT with --reteta 0

    python3 tools/gen-test-verifica-reteta0.py
"""
import hashlib, json, pathlib, shutil, struct

ROOT = pathlib.Path(__file__).resolve().parent.parent
BASE = ROOT / "tests/disk/verifica-pachet/pachete"
SRC = BASE / "bun"


def sha(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def make(name: str, head_k: int) -> None:
    out = BASE / name
    if out.exists():
        shutil.rmtree(out)
    out.mkdir()
    for f in ("FORMAT.md", "index.json", "start_f32.kgr"):
        shutil.copyfile(SRC / f, out / f)
    fe = bytearray((SRC / "ferestre.bin").read_bytes())
    assert fe[:4] == b"KFE1", "ferestre.bin is not KFE1"
    fe[28:32] = struct.pack("<I", head_k)  # FORMAT_KFE1.md: offset 28 = K (uint32)
    (out / "ferestre.bin").write_bytes(bytes(fe))
    r = json.loads((SRC / "reteta.json").read_text(encoding="utf-8"))
    r["argumente"]["reteta"] = 0
    assert "--reteta 1 " in r["comanda_windows"]
    r["comanda_windows"] = r["comanda_windows"].replace("--reteta 1 ", "--reteta 0 ", 1)
    r["setari_model"]["k_bucata"] = 1
    r["setari_model"]["minute_bucati"] = 0.0
    r["faze"]["k_bucata"] = 1
    r["faze"]["lungime_fereastra_bucati"] = r["argumente"]["context"] + 1
    r["sha256"]["ferestre.bin"] = sha(bytes(fe))
    rj = (json.dumps(r, indent=1, ensure_ascii=False) + "\n").encode("utf-8")
    (out / "reteta.json").write_bytes(rj)
    names = sorted(p.name for p in out.iterdir())
    sums = "".join(f"{sha((out / n).read_bytes())}  {n}\n" for n in names)
    (out / "SHA256SUMS").write_text(sums, encoding="utf-8")
    print(f"{out.relative_to(ROOT)}: rețeta 0, antet K {head_k}, ferestre.bin {sha(bytes(fe))[:12]}…")


make("reteta0", 1)
make("reteta0-k4", 4)
