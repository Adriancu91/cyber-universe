#!/usr/bin/env bash
# After scenario `construieste-r4` (argument: the disk image): for every case of tests/disk/construieste-r4/cr4/cazuri.txt, the
# files written by /bin/construieste-r4 into the case's folder have the SHA-256 sums of the ones Python wrote
# (tests/construieste-r4/asteptat.json; every file but the inputs MANIFEST_R4_SURSE.json and fisiere/), no other file and no
# `.part` is left, a refused case wrote nothing at all, and what the program printed is what Python printed (refusals and
# exception names included).
set -uo pipefail
IMG="$1"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-construieste-r4] EȘUAT: $*"; exit 1; }
dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
fsck.fat -n "$TMP/part.img" > "$TMP/fsck.txt" 2>&1 || { cat "$TMP/fsck.txt"; fail "fsck.fat găsește erori"; }
mcopy -n -s -i "$IMG@@1M" ::/cr4 "$TMP/" || fail "lipsește /cr4"
python3 -I - "$TMP/cr4" "$ROOT/tests/construieste-r4/asteptat.json" "$ROOT/build/serial-construieste-r4.log" <<'PY' || fail "vezi mai sus"
import hashlib, json, os, re, sys
d, want, log = sys.argv[1], json.load(open(sys.argv[2], encoding="utf-8")), open(sys.argv[3], "rb").read().decode("utf-8", "replace")
log = log.replace("\r\n", "\n")
bad = 0
for case, w in sorted(want.items()):
    m = re.search(r"construieste-r4 caz " + re.escape(case) + r": incepe\n(.*?)(?:^|\n)[^\n]*construieste-r4 caz " + re.escape(case) + r": cod (-?\d+)", log, re.S)
    if not m:
        print("lipseste din jurnal:", case); bad += 1; continue
    printed, code = m.group(1), int(m.group(2))
    # the kernel's own lines (`[  10.140] INFO  proces: ...`) are not the program's
    # (whole lines taken out, so a blank line the program printed stays, as `print(open(SHA256SUMS).read())` prints one)
    printed = re.sub(r"^\[ *\d+\.\d+\] [A-Z]+ [^\n]*(\n|$)", "", printed, flags=re.M)
    expect = w["ecran"] + ("" if w["mesaj"] is None else w["mesaj"] + "\n")
    if printed != expect:
        print("ecran diferit:", case, repr(printed[:300]), "astept", repr(expect[:300])); bad += 1
    if code != w["cod"]:
        print("cod diferit:", case, code, w["cod"]); bad += 1
    got = {}
    base = os.path.join(d, case)
    for root, _dirs, files in os.walk(base):
        for f in files:
            rel = os.path.relpath(os.path.join(root, f), base).replace(os.sep, "/")
            if rel.startswith("fisiere/") or rel == "MANIFEST_R4_SURSE.json":
                continue
            got[rel] = hashlib.sha256(open(os.path.join(root, f), "rb").read()).hexdigest()
    if got != w["sume"]:
        extra = sorted(set(got) - set(w["sume"])); lipsa = sorted(set(w["sume"]) - set(got))
        diff = sorted(k for k in set(got) & set(w["sume"]) if got[k] != w["sume"][k])
        print("fisiere diferite:", case, "in plus", extra[:3], "lipsa", lipsa[:3], "alta suma", diff[:3]); bad += 1
print("cazuri:", len(want), "diferite:", bad)
sys.exit(1 if bad else 0)
PY
echo "[after-construieste-r4] OK: sumele fișierelor, ecranul și codurile = Python"
