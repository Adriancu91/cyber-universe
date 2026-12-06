#!/usr/bin/env bash
# After scenario `antrenare-kronos-sim` (P6-379, C-183 O1): the three files of the run, read from Linux — model.kgr a
# whole KGR1 F32 file (the small model's 28 tensors, the `kronos.*` keys, `sursa` of the trained model), its SHA-256 the
# one in rezultat.json, progres.csv with its rows, no `.nou` / `.vechi` left by the safe writes; fsck.fat clean.
set -uo pipefail
IMG="${1:?disk image}"
fail() { echo "[after-antrenare-kronos-sim] EȘUAT: $*"; exit 1; }
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
for f in model.kgr progres.csv rezultat.json; do
    MTOOLS_SKIP_CHECK=1 mcopy -i "$IMG@@1M" "::/kronos-sim/$f" "$TMP/$f" 2>/dev/null || fail "lipseste /kronos-sim/$f"
done
left="$(MTOOLS_SKIP_CHECK=1 mdir -b -i "$IMG@@1M" ::/kronos-sim 2>/dev/null | grep -E '\.(nou|vechi)$')"
[[ -z "$left" ]] || fail "au ramas resturi: $left"
python3 -I - "$TMP" <<'PY' || exit 1
import hashlib, json, struct, sys
d = sys.argv[1]
b = open(d + "/model.kgr", "rb").read()
r = json.load(open(d + "/rezultat.json"))
assert r["model_sha256"] == hashlib.sha256(b).hexdigest(), "SHA-256 din rezultat.json"
assert (r["pasi"], r["pasi_bucati"], r["pasi_simboluri"], r["oprit"]) == (24, 10, 14, "bugetul (normal)"), r
at = 0
def take(n):
    global at; v = b[at:at + n]; at += n; return v
def u32(): return struct.unpack("<I", take(4))[0]
def u64(): return struct.unpack("<Q", take(8))[0]
def text(): return take(u64()).decode()
assert take(4) == b"KGR1" and u32() == 1, "antetul"
nk, nt = u64(), u64()
keys = {}
for _ in range(nk):
    k = text(); kind = u32()
    keys[k] = u64() if kind in (1, 2) else text()
assert keys["fel"] == "f32" and keys["arhitectura"] == "kronos_gpt", keys
assert keys["sursa"] == "antrenat in OS (kronos-sim, 24 pasi)", keys["sursa"]
assert all(k in keys for k in ("kronos.setari", "kronos.vocabular", "kronos.ordine")), "cheile kronos.*"
total, end = 0, 0
for _ in range(nt):
    text(); dims = u32(); shape = [u64() for _ in range(dims)]; assert u32() == 0, "felul F32"
    off = u64(); n = 4
    for s in shape: n *= s
    end = off + n + (32 - n % 32) % 32; total += n // 4
data = at + (32 - at % 32) % 32
assert nt == 28 and data + end == len(b), (nt, data + end, len(b))
rows = open(d + "/progres.csv").read().splitlines()
assert rows[0].startswith("secunde,faza,pasi") and len(rows) == 9, len(rows)
assert rows[-1].split(",")[:3] == ["2280", "simboluri", "24"], rows[-1]
print(f"[after-antrenare-kronos-sim] ok: KGR1 F32, {nt} tensori, {total} valori, SHA-256 = rezultat.json, progres.csv {len(rows) - 1} randuri, fara resturi")
PY
export PATH="$PATH:/usr/sbin:/sbin"
dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partitia"
if ! out="$(fsck.fat -n "$TMP/part.img" 2>&1)"; then
    echo "$out"; fail "fsck.fat a gasit erori"
fi
echo "[after-antrenare-kronos-sim] fsck.fat: fara erori"
