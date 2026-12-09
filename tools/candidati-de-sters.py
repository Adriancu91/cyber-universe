#!/usr/bin/env python3
"""P6-412 (C191-3, SG-3): which TUF candidates (`cand-NNNx` prereleases) `tools/candidat.sh --publica` may delete.

Rule (hub `sedinta/2026-12-08/PLAN.md` §3: "the version of a probe still waiting is never deleted"):
  kept = the newest N candidates (default 3)
       + every `cand-` listed in docs/RELEASES_PASTRATE.md (first column, as the `os-` tags of C-17)
       + every candidate built from the commit of an open `CERERE DE PROBĂ: <commit>` in the hub's stare/cyber-universe.md
  everything else may go.
If the hub state cannot be read, nothing is deleted (a candidate too many costs nothing; a lost probe costs a board slot).

Use:
  ... | tools/candidati-de-sters.py --stare STARE.md [--pastrate RELEASES_PASTRATE.md] [--pastreaza 3]
      stdin: one candidate per line, `<tag> <commit sha>`, newest first (as GitHub lists releases)
      stdout: the tags that may be deleted, one per line
  tools/candidati-de-sters.py --proba     the built-in cases (CI runs it)
Exit code: 0 = answer printed (maybe empty), 2 = usage, 3 = the hub state is missing: delete nothing.
"""
import re
import sys

TAG = re.compile(r"^cand-[0-9]{1,6}[a-z]$")
REQUEST = re.compile(r"CERERE DE PROB[AĂ]:\s*`?([0-9a-f]{7,40})\b")
KEPT_ROW = re.compile(r"^\|\s*(cand-[0-9]{1,6}[a-z])\s*\|", re.M)


def to_delete(candidates, state_text, kept_text="", keep_newest=3):
    """candidates: [(tag, sha)] newest first -> the tags that may be deleted, in the same order."""
    open_commits = REQUEST.findall(state_text)
    listed = set(KEPT_ROW.findall(kept_text))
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


def proba():
    cands = [("cand-631d", "d" * 40), ("cand-631c", "c" * 40), ("cand-631b", "b" * 40),
             ("cand-631a", "fcd0e80" + "a" * 33), ("cand-630b", "1234567" + "0" * 33), ("cand-630a", "e" * 40)]
    state = "## Stare\nCERERE DE PROBĂ: fcd0e80 — pachetul F7; **înlocuiește cererea `f42bb9e`**\n"
    kept = "| Tag | Commit |\n|---|---|\n| cand-630b | 1234567 | proba paznicului |\n| os-187 | 972fa21 | stabil |\n"
    cases = [
        # (what, got, expected)
        ("ultimii 3 + cererea deschisa + lista pastrata", to_delete(cands, state, kept), ["cand-630a"]),
        ("fara cerere si fara lista: doar ultimii 3 raman", to_delete(cands, "", ""), ["cand-631a", "cand-630b", "cand-630a"]),
        ("cererea veche (inlocuita) nu mai tine candidatul", to_delete(cands[:3] + [("cand-1a", "f42bb9e" + "0" * 33)], state, ""), ["cand-1a"]),
        ("cererea fara diacritice, sha scurt in lista", to_delete(cands, "CERERE DE PROBA: 1234567", "", 3), ["cand-631a", "cand-630a"]),
        ("--pastreaza 1", to_delete(cands, state, kept, 1), ["cand-631c", "cand-631b", "cand-630a"]),
        ("un sha scurt (sub 7) nu tine candidatul", to_delete(cands[:3] + [("cand-2a", "f")], state, ""), ["cand-2a"]),
        ("os- si nume ciudate nu se ating niciodata", to_delete([("os-631", "a" * 40), ("cand-1", "b" * 40), ("x", "c")], "", "", 0), []),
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
    state = kept = None
    keep = 3
    i = 0
    while i < len(argv):
        a = argv[i]
        if a in ("--stare", "--pastrate", "--pastreaza") and i + 1 < len(argv):
            if a == "--stare":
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
    cands = []
    for line in sys.stdin:
        w = line.split()
        if w:
            cands.append((w[0], w[1] if len(w) > 1 else ""))
    for tag in to_delete(cands, state_text, kept_text, keep):
        print(tag)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
