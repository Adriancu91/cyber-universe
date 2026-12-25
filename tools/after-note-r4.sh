#!/usr/bin/env bash
# After scenario `note-r4` (argument: the disk image): for every case of tests/disk/note-r4/nr4/cazuri.txt, the file written
# by /bin/note-r4 is byte for byte the one Python wrote (tests/note-r4/asteptat.json; the training paths in `antrenare` are
# relative there, under /disk/nr4/<case>/ here), a refused case wrote nothing (no `.part` either), and what the program
# printed is what Python printed (its clock `N s` read as `# s`), refusals and exception names included.
set -uo pipefail
IMG="$1"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-note-r4] EȘUAT: $*"; exit 1; }
dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
fsck.fat -n "$TMP/part.img" > "$TMP/fsck.txt" 2>&1 || { cat "$TMP/fsck.txt"; fail "fsck.fat găsește erori"; }
mcopy -n -s -i "$IMG@@1M" ::/nr4 "$TMP/" || fail "lipsește /nr4"
python3 -I - "$TMP/nr4" "$ROOT/tests/note-r4/asteptat.json" "$ROOT/build/serial-note-r4.log" <<'PY' || fail "vezi mai sus"
import json, os, re, sys
d, want, log = sys.argv[1], json.load(open(sys.argv[2], encoding="utf-8")), open(sys.argv[3], "rb").read().decode("utf-8", "replace")
log = log.replace("\r\n", "\n")
bad = 0
for case, w in sorted(want.items()):
    m = re.search(r"note-r4 caz " + re.escape(case) + r": incepe\n(.*?)(?:^|\n)[^\n]*note-r4 caz " + re.escape(case) + r": cod (-?\d+)", log, re.S)
    if not m:
        print("lipseste din jurnal:", case); bad += 1; continue
    printed, code = m.group(1), int(m.group(2))
    # the kernel's own lines (`[  10.140] INFO  proces: ...`) are not the program's
    keep = [l for l in printed.split("\n") if not re.match(r"\[ *\d+\.\d+\] [A-Z]+ ", l)]
    printed = "\n".join(keep)
    printed = printed if printed.endswith("\n") or not printed else printed + "\n"
    expect = w["ecran"] + ("" if w["mesaj"] is None else w["mesaj"] + "\n")
    got = re.sub(r"(miliarde de caractere, )\d+( s)$", r"\1#\2", printed, flags=re.M)
    if got != expect:
        print("ecran diferit:", case, repr(got[:300]), "astept", repr(expect[:300])); bad += 1
    if code != w["cod"]:
        print("cod diferit:", case, code, w["cod"]); bad += 1
    out = os.path.join(d, case, w["iesire"])
    parts = [f for f in os.listdir(os.path.dirname(out) or d) if f.endswith(".part")] if os.path.isdir(os.path.dirname(out)) else []
    if parts:
        print(".part ramas:", case, parts); bad += 1
    if w["fisier"] is None:
        if os.path.exists(out):
            print("refuzat, dar a scris:", case); bad += 1
        continue
    if not os.path.exists(out):
        print("lipseste fisierul:", case); bad += 1; continue
    t = open(out, "rb").read().decode("utf-8").replace('"/disk/nr4/%s/' % case, '"')
    if t != w["fisier"]:
        print("fisier diferit:", case); bad += 1
print("cazuri:", len(want), "diferite:", bad)
sys.exit(1 if bad else 0)
PY
echo "[after-note-r4] OK: fișierele, ecranul și codurile = Python"
