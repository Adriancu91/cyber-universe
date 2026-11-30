#!/usr/bin/env bash
# After scenario `gpu-tur` (P6-42, C-55): the live journals on the written test disk.
#   001 = `gpu tur --sim`: no write at all.
#   002 = `gpu lant --sim`: Bus Master on before the first GSP write, back after the last one, every write inside the
#         GSP window 0x110000..0x113FFF or (P6-56, I7 only) the SEC2 window 0x840000..0x843FFF, the step lines in
#         chain order, I7 passed (SEC2 mailbox 0 = the GspFwWprMeta address), I8 passed with only the GSP doorbell, golden + I9
#         passed, I10 (P6-56 step 3) passed with only the VRAM window, the TLB invalidate and one work-channel doorbell
#         (0xBB0090) per I10 step, I11 + I12 + I13 + I14 (P6-62, C-83) the same, the tour after.
#   003 = `gpu lant --sim --eroare`: the same shape, I6 failed, Bus Master still back, the tour still after it.
#   004 = `gpu lant --sim --doar-citire`: no write at all, the chain stopped before Bus Master, the tour still ran.
set -uo pipefail
IMG="${1:?disk image}"
dump() { MTOOLS_SKIP_CHECK=1 mtype -i "$IMG@@1M" "::/raport/$1" 2>/dev/null; }
for f in gpu-jurnal-001.txt gpu-jurnal-002.txt gpu-jurnal-003.txt gpu-jurnal-004.txt; do
    [[ -n "$(dump "$f")" ]] || { echo "[after-gpu-tur] EȘUAT: lipsește /raport/$f"; exit 1; }
done
python3 - "$(dump gpu-jurnal-001.txt)" "$(dump gpu-jurnal-002.txt)" "$(dump gpu-jurnal-003.txt)" "$(dump gpu-jurnal-004.txt)" <<'PY'
import re, sys

def parse(text):
    lines = text.splitlines()
    assert lines[0].startswith("# jurnal gpu"), lines[0]
    out, t_prev = [], -1.0
    for l in lines[1:]:
        m = re.match(r"\[\s*(\d+)\.(\d{6})\] gpu: (.*)$", l)
        assert m, "rand fara ora: " + l
        t = int(m.group(1)) + int(m.group(2)) / 1e6
        assert t >= t_prev, "ora merge inapoi: " + l
        t_prev = t
        out.append(m.group(3))
    return out

def writes(ev):
    return [i for i, b in enumerate(ev) if b.startswith("cfg  w ") or b.startswith("bar0 w ")]

def step(ev, name):
    return [i for i, b in enumerate(ev) if b.startswith(f"pas {name}:")]

tour, ok, err, ro = (parse(t) for t in sys.argv[1:])
# P6-91 (C-125): without `--i9` the chain sends what os-302 sent and writes no `i9` report rows.
assert not [b for b in ok if b.startswith("valoare i9 ")], "lantul implicit a scris randuri i9 (C-125 trebuia oprit)"
assert not writes(tour), "turul a scris"
assert any(b.startswith("bar0 r 0x1fa828") for b in tour), "turul nu a citit WPR2"
print(f"[after-gpu-tur] ok: tur: {len(tour)} randuri, 0 scrieri")

for k, ev, i6_ok in ((2, ok, True), (3, err, False)):
    cfg = [i for i, b in enumerate(ev) if b.startswith("cfg  w 0x004")]
    gsp = [i for i, b in enumerate(ev) if b.startswith("bar0 w ")]
    assert len(cfg) == 2 and gsp and cfg[0] < gsp[0] and cfg[1] > gsp[-1], f"{k}: Bus Master nu inconjoara I6"
    assert ev[cfg[0]].endswith("<- 0x00000007 => 0x00100007"), ev[cfg[0]]
    assert ev[cfg[1]].endswith("<- 0x00000003 => 0x00100003"), ev[cfg[1]]
    off = lambda i: int(ev[i].split()[2].rstrip(":"), 16)
    sec2 = [i for i in gsp if 0x840000 <= off(i) <= 0x843FFF]
    vwin = [i for i in gsp if off(i) == 0x1700]  # P6-56 step 2b: the VRAM window (golden, I9)
    tlb = [i for i in gsp if off(i) in (0xB830A0, 0xB830A4, 0xB830B0)]  # P6-56 step 3: the TLB invalidate (I10)
    wbell = [i for i in gsp if off(i) == 0xBB0090]  # P6-56 step 3: the work-channel doorbell (I10)
    assert all(0x110000 <= off(i) <= 0x113FFF or i in sec2 or i in vwin or i in tlb or i in wbell for i in gsp), f"{k}: scriere in afara GSP/SEC2/fereastra VRAM/I10"
    order = ["pregatire-i6", "bus-master-pornit", "i6-fwsec-frts", "bus-master-oprit", "tur-dupa"]
    at = [step(ev, n) for n in order]
    assert all(len(a) == 1 for a in at), f"{k}: pasi lipsa/dubli: {at}"
    assert [a[0] for a in at] == sorted(a[0] for a in at), f"{k}: pasii nu sunt in ordine"
    assert ev[at[2][0]].endswith("ok" if i6_ok else "ESEC"), ev[at[2][0]]
    if i6_ok:
        i7 = step(ev, "i7-booter-gsp")
        assert i7 and ev[i7[0]].endswith("ok"), f"{k}: I7 nu a trecut"
        assert sec2 and sec2[0] > step(ev, "i6-wpr2-citit")[0] and sec2[-1] < i7[0], f"{k}: scrieri SEC2 in afara pasului I7"
        mb0 = [i for i in sec2 if off(i) == 0x840040]
        assert mb0 and not ev[mb0[0]].split("<- ")[1].startswith("0x00000000"), f"{k}: cutia SEC2 0 fara GspFwWprMeta"
        assert ev[step(ev, "i7-citit")[0]].endswith("ok"), f"{k}: i7-citit"
        # P6-283 (E10): inside step i7-citit (before its step row), the LibOS log summary from RAM (no register access): 3 x 2 values + the
        # status queue; on success no words copied.
        e10 = [i for i, e in enumerate(ev) if "valoare e10 " in e]
        assert len(e10) == 7 and i7[0] < e10[0] and e10[-1] < step(ev, "i7-citit")[0], f"{k}: E10: {[ev[i] for i in e10]}"
        assert not [i for i in e10 if "cuvant (jos)" in ev[i]], f"{k}: E10: cuvinte copiate desi i7-citit a trecut"
        # P6-292 (C-170 U2): on success the copied words (if GSP-RM wrote any) come only after the last step of the chain,
        # never inside the GSP-RM start; each one `text e10 libos <LOG> = "<3 hex> <16 hex>"`.
        dump = [i for i, e in enumerate(ev) if "text e10 libos " in e]
        last = max(i for i, e in enumerate(ev) if e.startswith("pas "))
        assert all(i > last for i in dump), f"{k}: E10: cuvinte copiate in mijlocul lantului"
        assert all(re.search(r'= "[0-9a-f]{3} [0-9a-f]{16}"$', ev[i]) for i in dump), f"{k}: E10: forma cuvintelor"
        assert any("E10: copierea cuvintelor LibOS verificata" in e for e in ev[last:]), f"{k}: E10: proba copierii lipseste"
        print(f"{k}: E10: {len(dump)} cuvinte LibOS copiate la finalul randului")
        # P6-56 step 2: I8 passed with exactly one write, the GSP doorbell 0x110C00, then the chain stops at golden.
        r7, i8 = step(ev, "i7-citit")[0], step(ev, "i8-gsp-init")
        assert i8 and ev[i8[0]].endswith("ok"), f"{k}: I8 nu a trecut"
        bell = [i for i in gsp if r7 < i < i8[0]]
        assert len(bell) == 1 and off(bell[0]) == 0x110C00, f"{k}: I8 trebuie sa scrie doar soneria GSP: {[ev[i] for i in bell]}"
        # P6-56 step 2b: golden + I9 pass with only GSP doorbells (one per RM message) and VRAM-window moves, the
        # window put back to its first value at the end.
        gold, i9, i10 = step(ev, "i8e-golden"), step(ev, "i9-canal-lucru"), step(ev, "i10-add64")
        assert gold and ev[gold[0]].endswith("ok") and i9 and ev[i9[0]].endswith("ok"), f"{k}: golden/I9 nu au trecut"
        # P6-56 step 3: I10 passes; between I9 and each I10 step: VRAM window moves, the TLB invalidate (3 registers)
        # before the doorbell, exactly one work-channel doorbell with the token, nothing else; no doorbell before I10.
        cost = step(ev, "i10-cost-lansare")
        assert i10 and ev[i10[0]].endswith("ok") and cost and ev[cost[0]].endswith("ok"), f"{k}: I10 nu a trecut"
        assert not [i for i in wbell + tlb if i < i9[0]], f"{k}: sonerie de canal/TLB inainte de I10"
        # P6-62 (C-83): I11 and I12 pass with the same shape as I10 (no new register); I13 too, with one doorbell per
        # GPFIFO entry (the upload + one per position); I14 the same: one doorbell for the upload of the control
        # model (one piece) + one per token (29 tokens of the 3 control texts).
        i11, i12, i13, i14 = (step(ev, n) for n in ("i11-copiere", "i12-q8-matvec", "i13-strat", "i14-simbol"))
        assert i11 and ev[i11[0]].endswith("ok") and i12 and ev[i12[0]].endswith("ok"), f"{k}: I11/I12 nu au trecut"
        assert i13 and ev[i13[0]].endswith("ok"), f"{k}: I13 nu a trecut"
        assert i14 and ev[i14[0]].endswith("ok") and i14[0] > i13[0], f"{k}: I14 nu a trecut"
        seg13 = [i for i in gsp if i12[0] < i < i13[0]]
        assert all(i in vwin or i in tlb or i in wbell for i in seg13), f"{k}: I13: alte scrieri"
        assert len([i for i in seg13 if i in wbell]) == 5, f"{k}: I13: trebuie 5 sonerii (urcarea + 4 pozitii)"
        seg14 = [i for i in gsp if i13[0] < i < i14[0]]
        # P6-98 (C-148 point 3): the last thing in I14 is ONE GSP-RM read of the performance state (`ks`): GSP
        # doorbell(s) only after the last work-channel doorbell and before the `ks` row.
        ks = [i for i, b in enumerate(ev) if b.startswith("valoare ks stare de performanta la final")]
        assert len(ks) == 1 and i13[0] < ks[0] < i14[0], f"{k}: ks: un singur rand, in I14"
        last_wb = max(i for i in seg14 if i in wbell)
        rm14 = [i for i in seg14 if 0x110000 <= off(i) <= 0x113FFF]
        assert rm14 and all(last_wb < i < ks[0] for i in rm14), f"{k}: ks: scrierile GSP trebuie dupa ultima sonerie si inaintea randului ks"
        assert all(i in vwin or i in tlb or i in wbell or i in rm14 for i in seg14), f"{k}: I14: alte scrieri"
        n14 = len([i for i in seg14 if i in wbell])
        assert n14 == 32, f"{k}: I14: trebuie 32 sonerii (urcarea + 2 probe ale scarii C-139 + 29 simboluri), sunt {n14}"
        for lo, hi in ((i9[0], i10[0]), (i10[0], cost[0]), (cost[0], i11[0]), (i11[0], i12[0])):
            seg = [i for i in gsp if lo < i < hi]
            b = [i for i in seg if i in wbell]
            assert len(b) == 1, f"{k}: I10: {len(b)} sonerii de canal (trebuie 1)"
            assert all(i in vwin or i in tlb or i in wbell for i in seg), f"{k}: I10: alte scrieri: {[ev[i] for i in seg if i not in vwin + tlb + wbell]}"
            inv = [i for i in seg if i in tlb and off(i) == 0xB830B0]
            assert inv and inv[-1] < b[0], f"{k}: I10: invalidarea TLB nu e inainte de sonerie"
            assert ev[b[0] - 1].endswith("scriere fara recitire"), f"{k}: I10: soneria fara nota"
        assert not [i for i in gsp if i14[0] < i < cfg[1]], f"{k}: scriere dupa I14"
        after = [i for i in gsp if i8[0] < i < i9[0]]
        bells = [i for i in after if off(i) == 0x110C00]
        assert after and all(i in bells or i in vwin for i in after), f"{k}: golden/I9: alte scrieri decat soneria si fereastra VRAM"
        assert len(bells) >= 20, f"{k}: prea putine sonerii RM: {len(bells)}"
        assert vwin and ev[vwin[0]].split("=> ")[0] and ev[vwin[-1]].split("<- ")[1].startswith("0x00000000"), f"{k}: fereastra VRAM nu e pusa la loc"
    else:
        assert not sec2, f"{k}: SEC2 scris desi I6 a esuat"
    tour_reads = [i for i, b in enumerate(ev) if b.startswith("bar0 r 0x1fa828")]
    assert tour_reads and tour_reads[-1] > cfg[1], f"{k}: turul nu e dupa Bus Master oprit"
    assert not writes(ev[cfg[1] + 1:]), f"{k}: scriere dupa Bus Master oprit"
    print(f"[after-gpu-tur] ok: lantul {k}: Bus Master pornit/oprit in jurul a {len(gsp)} scrieri GSP/SEC2/fereastra VRAM, I6 {'ok' if i6_ok else 'ESEC'}, turul dupa")

assert not writes(ro), "lantul doar-citire a scris"
assert step(ro, "pregatire-i6") and step(ro, "tur-dupa"), "lantul doar-citire: lipseste pregatirea sau turul"
assert ro[step(ro, "bus-master-pornit")[0]].endswith("ESEC"), "lantul doar-citire nu s-a oprit la Bus Master"
assert not step(ro, "i6-fwsec-frts"), "lantul doar-citire a pornit I6"
print(f"[after-gpu-tur] ok: lantul doar-citire: 0 scrieri, oprit inainte de Bus Master, turul a rulat")
PY
