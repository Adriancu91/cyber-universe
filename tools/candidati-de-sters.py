#!/usr/bin/env python3
"""P6-412 (C191-3, SG-3): which TUF candidates (`cand-NNNx` prereleases) `tools/candidat.sh --publica` may delete.

Rule (hub `sedinta/2026-12-08/PLAN.md` §3: "the version of a probe still waiting is never deleted"):
  kept = the newest N candidates (default 3)
       + every `cand-` listed in docs/RELEASES_PASTRATE.md (first column, as the `os-` tags of C-17)
       + every candidate built from the commit of an open `CERERE DE PROBĂ: <commit>` in the hub's stare/cyber-universe.md
       + (P6-TUF-120) with --coada: the candidate the board last started (`Q-N · PORNIT … · cand-x` in placa/coada-os-stare.md),
         the candidate of the newest row of placa/coada-os.md, and the candidate of every row there not yet GATA / ESUAT
  everything else may go.
On 23 Dec `cand-801d` was deleted while the board still ran on it: the probe rows were in the board queue, not in a
`CERERE DE PROBĂ`, and the next row's `actualizeaza` got 404.
If the hub state cannot be read, nothing is deleted (a candidate too many costs nothing; a lost probe costs a board slot).

Use:
  ... | tools/candidati-de-sters.py --stare STARE.md [--pastrate RELEASES_PASTRATE.md] [--pastreaza 3]
                                    [--coada COADA-OS.md --coada-stare COADA-OS-STARE.md]
      stdin: one candidate per line, `<tag> <commit sha>`, newest first (as GitHub lists releases)
      stdout: the tags that may be deleted, one per line
  ... | tools/candidati-de-sters.py --nume 708
      stdin: any text with the names used so far (the releases, the hub's teste-os.md); stdout: the next free name, the
      letter after the last one ever used (P6-485: a deleted candidate's name is never given again)
  tools/candidati-de-sters.py --proba     the built-in cases (CI runs it)
Exit code: 0 = answer printed (maybe empty), 2 = usage, 3 = the hub state is missing: delete nothing.
"""
import re
import sys

TAG = re.compile(r"^cand-[0-9]{1,6}[a-z]$")
# P6-485: words between the two colons are fine too (`CERERE DE PROBĂ (1.5, reluată): 9f9280c`); only the first commit counts.
REQUEST = re.compile(r"CERERE DE PROB[AĂ][^:\n]*:[\s*`]*([0-9a-f]{7,40})\b")
KEPT_ROW = re.compile(r"^\|\s*(cand-[0-9]{1,6}[a-z])\s*\|", re.M)
# P6-TUF-120: the board queue (hub placa/coada-os.md) and its state (placa/coada-os-stare.md).
QUEUE_ROW = re.compile(r"^- (Q-[0-9]+) · (cand-[0-9]{1,6}[a-z])\b", re.M)
QUEUE_STATE = re.compile(r"^(Q-[0-9]+) · ([A-Z]+)\b[^\n]*", re.M)
STARTED_TAG = re.compile(r"\b(cand-[0-9]{1,6}[a-z])\b")


def board_kept(queue_text, queue_state_text):
    """The candidates the board needs: the one it last started, the newest queue row's, every unfinished row's."""
    keep = set()
    rows = QUEUE_ROW.findall(queue_text)
    finished = set()
    last_started = None
    for m in QUEUE_STATE.finditer(queue_state_text):
        q, word = m.group(1), m.group(2)
        if word in ("GATA", "ESUAT"):
            finished.add(q)
        elif word == "PORNIT":
            t = STARTED_TAG.search(m.group(0))
            if t:
                last_started = t.group(1)
    if last_started:
        keep.add(last_started)
    if rows:
        keep.add(rows[-1][1])
    for q, tag in rows:
        if q not in finished:
            keep.add(tag)
    return keep


def to_delete(candidates, state_text, kept_text="", keep_newest=3, board=frozenset()):
    """candidates: [(tag, sha)] newest first -> the tags that may be deleted, in the same order."""
    open_commits = REQUEST.findall(state_text)
    listed = set(KEPT_ROW.findall(kept_text)) | set(board)
    out = []
    seen = 0
    for tag, sha in candidates:
        if not TAG.match(tag):
            continue  # never touch anything that is not a candidate
        seen += 1
        if seen <= keep_newest or tag in listed:
            continue
        s = sha.lower()
        if len(s) >= 7 and any(s.startswith(c) or c.startswith(s) for c in open_commits):
            continue
        out.append(tag)
    return out


def next_name(last, text):
    """The name after every `cand-<last>x` in the text, or None after `z`."""
    used = re.findall(r"\bcand-%s([a-z])\b" % re.escape(last), text)
    letter = chr(ord(max(used)) + 1) if used else "a"
    return "cand-%s%s" % (last, letter) if letter <= "z" else None


def proba():
    cands = [("cand-631d", "d" * 40), ("cand-631c", "c" * 40), ("cand-631b", "b" * 40),
             ("cand-631a", "fcd0e80" + "a" * 33), ("cand-630b", "1234567" + "0" * 33), ("cand-630a", "e" * 40)]
    state = "## Stare\nCERERE DE PROBĂ: fcd0e80 — pachetul F7; **înlocuiește cererea `f42bb9e`**\n"
    kept = "| Tag | Commit |\n|---|---|\n| cand-630b | 1234567 | proba paznicului |\n| os-187 | 972fa21 | stabil |\n"
    # the board finished Q-7 on cand-631a, started Q-8 on cand-630a (still running); the newest row is Q-8
    queue = "- Q-7 · cand-631a · lista\n  - ceva\n- Q-8 · cand-630a · lista\n"
    queue_state = ("Q-7 · PORNIT 01:00 · cand-631a; citit de OS\nQ-7 · GATA 02:00 · NOTE\n"
                   "Q-8 · PORNIT 03:00 · cand-630a; citit de OS\nQ-8 · ESUAT 03:00 · CICLU OPRIT\n")
    cases = [
        # (what, got, expected)
        ("ultimii 3 + cererea deschisa + lista pastrata", to_delete(cands, state, kept), ["cand-630a"]),
        ("fara cerere si fara lista: doar ultimii 3 raman", to_delete(cands, "", ""), ["cand-631a", "cand-630b", "cand-630a"]),
        ("cererea veche (inlocuita) nu mai tine candidatul", to_delete(cands[:3] + [("cand-1a", "f42bb9e" + "0" * 33)], state, ""), ["cand-1a"]),
        ("cererea fara diacritice, sha scurt in lista", to_delete(cands, "CERERE DE PROBA: 1234567", "", 3), ["cand-631a", "cand-630a"]),
        ("--pastreaza 1", to_delete(cands, state, kept, 1), ["cand-631c", "cand-631b", "cand-630a"]),
        ("un sha scurt (sub 7) nu tine candidatul", to_delete(cands[:3] + [("cand-2a", "f")], state, ""), ["cand-2a"]),
        ("os- si nume ciudate nu se ating niciodata", to_delete([("os-631", "a" * 40), ("cand-1", "b" * 40), ("x", "c")], "", "", 0), []),
        ("cererea cu un titlu intre paranteze tine candidatul (P6-485)",
         to_delete(cands, "CERERE DE PROBĂ (C-201 p.3, **1.6 K1**): fcd0e80 [candidat]\nCERERE DE PROBĂ **B (1.5)**: `1234567` = x\n", ""), ["cand-630a"]),
        ("coada placii: pornitul de acum ramane, chiar daca nu e in nicio cerere; un rand terminat nu tine (P6-TUF-120)",
         to_delete(cands, "", "", 3, board_kept(queue, queue_state)), ["cand-631a", "cand-630b"]),
        ("coada placii: un rand inca neterminat tine candidatul lui",
         sorted(board_kept(queue + "- Q-9 · cand-630b · lista\n", queue_state)), ["cand-630a", "cand-630b"]),
        ("coada placii goala: nimic in plus", board_kept("", ""), set()),
        ("numele urmator: dupa cea mai mare litera, si cand `a` a fost sters", next_name("708", "cand-708d x\ncand-708c y\ncand-691f"), "cand-708e"),
        ("numele urmator: primul", next_name("709", "cand-708d"), "cand-709a"),
        ("numele urmator: dupa z nu mai e niciunul", next_name("7", "cand-7z"), None),
    ]
    bad = 0
    for what, got, want in cases:
        ok = got == want
        bad += not ok
        print(("TRECE  " if ok else "PICA   ") + what + ("" if ok else "  (iese %s, trebuia %s)" % (got, want)))
    print("candidati-de-sters: %d / %d cazuri trec" % (len(cases) - bad, len(cases)))
    return 1 if bad else 0


def main(argv):
    if argv == ["--proba"]:
        return proba()
    if len(argv) == 2 and argv[0] == "--nume" and argv[1].isdigit():
        name = next_name(argv[1], sys.stdin.read())
        if name is None:
            print("candidati-de-sters: literele pentru cand-%s s-au terminat" % argv[1], file=sys.stderr)
            return 3
        print(name)
        return 0
    state = kept = queue = queue_state = None
    keep = 3
    i = 0
    while i < len(argv):
        a = argv[i]
        if a in ("--stare", "--pastrate", "--pastreaza", "--coada", "--coada-stare") and i + 1 < len(argv):
            if a == "--coada":
                queue = argv[i + 1]
            elif a == "--coada-stare":
                queue_state = argv[i + 1]
            elif a == "--stare":
                state = argv[i + 1]
            elif a == "--pastrate":
                kept = argv[i + 1]
            elif argv[i + 1].isdigit():
                keep = int(argv[i + 1])
            else:
                print(__doc__, file=sys.stderr)
                return 2
            i += 2
        else:
            print(__doc__, file=sys.stderr)
            return 2
    try:
        with open(state or "", encoding="utf-8") as f:
            state_text = f.read()
    except OSError:
        print("candidati-de-sters: starea din hub lipseste: nu sterg nimic", file=sys.stderr)
        return 3
    if not state_text.strip():
        print("candidati-de-sters: starea din hub e goala: nu sterg nimic", file=sys.stderr)
        return 3
    kept_text = ""
    if kept:
        try:
            with open(kept, encoding="utf-8") as f:
                kept_text = f.read()
        except OSError:
            print("candidati-de-sters: %s lipseste: nu sterg nimic" % kept, file=sys.stderr)
            return 3
    board = set()
    if (queue is None) != (queue_state is None):
        print(__doc__, file=sys.stderr)
        return 2
    if queue is not None:
        try:
            with open(queue, encoding="utf-8") as f:
                queue_text = f.read()
            with open(queue_state, encoding="utf-8") as f:
                queue_state_text = f.read()
        except OSError:
            print("candidati-de-sters: coada placii lipseste: nu sterg nimic", file=sys.stderr)
            return 3
        board = board_kept(queue_text, queue_state_text)
    cands = []
    for line in sys.stdin:
        w = line.split()
        if w:
            cands.append((w[0], w[1] if len(w) > 1 else ""))
    for tag in to_delete(cands, state_text, kept_text, keep, board):
        print(tag)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
