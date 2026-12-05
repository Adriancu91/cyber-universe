#!/usr/bin/env bash
# After the `sanatate` scenario (P6-TUF-47): the panel kept exactly one report (the one with the wrong key refused),
# with the 9 rows, the missing stick as "atentie" and the crash report of hello.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
python3 - "$ROOT/build/sanatate-tuf/sanatate.json" <<'PY' || { echo "[after-sanatate] raportul de pe TUF nu e cel asteptat"; exit 1; }
import json, sys
v = json.load(open(sys.argv[1], encoding="utf-8"))
rows = {r["nume"]: r for r in v["ultimul"]["verificari"]}
assert len(v["istoric"]) == 1, v["istoric"]
assert list(rows) == ["disc", "stick", "memorie", "retea", "ceas", "temperatura", "caderi", "jurnal", "servicii"], list(rows)
assert rows["stick"]["nivel"] == "atentie" and rows["retea"]["nivel"] == "bun", rows
assert "hello (/disk" in rows["caderi"]["detaliu"], rows["caderi"]
print(f"[after-sanatate] pe TUF: {len(rows)} verificari, stick {rows['stick']['nivel']}, caderi: {rows['caderi']['detaliu']}")
PY
