#!/usr/bin/env bash
# After scenario `kronos-note-ec1`: the three reports and the 20 answers written on the test disk (argument: the disk image)
# against what Kronos's own tool wrote for the same model and texts (tests/note-ec1/, see CITESTE.md there).
set -uo pipefail
IMG="$1"
REF="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/tests/note-ec1"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
export MTOOLS_SKIP_CHECK=1 PATH="$PATH:/usr/sbin:/sbin"
fail() { echo "[after-kronos-note-ec1] EȘUAT: $*"; exit 1; }

dd if="$IMG" of="$TMP/part.img" bs=1M skip=1 count=38 status=none || fail "nu pot extrage partiția"
fsck.fat -n "$TMP/part.img" > "$TMP/fsck.txt" 2>&1 || { cat "$TMP/fsck.txt"; fail "fsck.fat găsește erori"; }
mcopy -n -i "$IMG@@1M" ::/ec1/docs/conversatie/ec1/note_mic_q8_0.json "$TMP/a.json" || fail "lipsește raportul"
mcopy -n -i "$IMG@@1M" ::/ec1/note_zero.json "$TMP/b.json" || fail "lipsește raportul fără cache"
mcopy -n -i "$IMG@@1M" ::/ec1/note_taiata.json "$TMP/c.json" || fail "lipsește raportul rulării oprite și reluate"
grep -q '; reluata: [1-9][0-9]* rezultate' "$TMP/c.json" || fail "raportul rulării reluate nu spune că e reluată"
grep -q 'reluata' "$TMP/a.json" "$TMP/b.json" && fail "un raport neîntrerupt spune că e reluat"
mdir -b -/ -i "$IMG@@1M" ::/ec1 | grep -qE '\.part(ial)?$' && fail "a rămas un jurnal .partial sau un raport .part"
mcopy -n -i "$IMG@@1M" ::/ec1/docs/conversatie/ec1/20_raspunsuri_mic_q8_0.md "$TMP/20.md" || fail "lipsesc cele 20 de răspunsuri"
cmp "$TMP/20.md" "$REF/referinta_20.md" || fail "cele 20 de răspunsuri diferă de ale uneltei Kronos"
python3 - "$REF/referinta.json" "$TMP/a.json" "$TMP/b.json" "$TMP/c.json" <<'PY' || fail "raportul diferă de al uneltei Kronos"
import json, sys
ref, *ours = [json.load(open(p, encoding="utf-8")) for p in sys.argv[1:]]
# These say where it ran, not what the notes are (the tool read the model as model.pt).
WHERE = ("fisier_model", "sha256_model_inainte", "sha256_model_dupa", "dispozitiv", "secunde")
LIMIT = 1e-5  # N1: float32 sums in the tool, f64 here; every other note must be identical
bad = 0
for name, r in zip(("cu cache", "fara cache", "oprita de doua ori"), ours):
    if list(r) != list(ref):
        print(f"{name}: alte chei: {list(r)}"); bad += 1
    if r["sha256_model_inainte"] != r["sha256_model_dupa"]:
        print(f"{name}: suma modelului s-a schimbat"); bad += 1
    a, b = r["N1"], ref["N1"]
    worst = max(abs(x - y) for x, y in [(a["conv_bpb"], b["conv_bpb"])] + [(a["pe_fel"][f]["conv_bpb"], b["pe_fel"][f]["conv_bpb"]) for f in b["pe_fel"]])
    same = [a["octeti"], a["inregistrari"], [(f, v["octeti"]) for f, v in a["pe_fel"].items()]] == [b["octeti"], b["inregistrari"], [(f, v["octeti"]) for f, v in b["pe_fel"].items()]]
    if worst > LIMIT or not same:
        print(f"{name}: N1 diferit (abaterea maxima {worst:.2e})"); bad += 1
    for k in ref:
        if k not in WHERE + ("N1",) and json.dumps(r[k], ensure_ascii=False) != json.dumps(ref[k], ensure_ascii=False):
            print(f"{name}: `{k}` diferit"); bad += 1
    print(f"[after-kronos-note-ec1] {name}: N2-N5 si raspunsurile = unealta Kronos; N1 abatere maxima {worst:.2e} biti pe octet")
sys.exit(bad != 0)
PY
echo "[after-kronos-note-ec1] OK"
