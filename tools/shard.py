#!/usr/bin/env python3
"""Split the QEMU scenarios into N CI parts of about the same duration (P6-156), by CI tier (P6-414).

  tools/shard.py K/N [scenarios.txt] [durations.txt]   -> the scenario names of part K, one per line
  tools/shard.py --table N [scenarios.txt] [durations.txt] -> the estimated minutes of every part
  tools/shard.py --nume                                 -> the scenario names of the tier, one per line
  tools/shard.py --matrice                              -> the GitHub matrix (JSON) of the tier, for ci.yml
  tools/shard.py --verifica                             -> check tests/istoric.txt (exit 1 on a bad name)
  tools/shard.py --proba                                -> self-test on small made-up lists (exit 1 on a failure)
Any of the above takes `--treapta oficiala|istoric|toate` (default: toate = every scenario, as before P6-414):
  oficiala = every scenario except those in tests/istoric.txt (the push check and the nightly / on-demand Release);
  istoric  = only those in tests/istoric.txt (the weekly run).

Durations come from tests/durate-ci.txt (seconds per scenario, measured from a CI run with tools/durate-ci.py).
A scenario without a measured duration counts as the median of the known ones. Assignment: longest first, each
to the part with the smallest total so far (ties: lowest part number) - deterministic, so every CI part computes
the same split independently.
"""
import json
import math
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TIERS = ("oficiala", "istoric", "toate")
# The official tier keeps the 40 QEMU parts of P6-325 (each part survives a machine ~2x slower than the table).
OFFICIAL_PARTS = 40
# The history tier: as many parts as needed so none is planned above this, or above its longest scenario.
HISTORY_TARGET_S = 35 * 60


def scenario_names(path):
    names = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            name = line.split("|", 1)[0].strip()
            if name and not name.startswith("#"):
                names.append(name)
    return names


def list_names(path):
    """Names of a plain list file (tests/istoric.txt, tests/set-placa.txt): one per line, `#` starts a comment."""
    names = []
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            for line in f:
                name = line.split("#", 1)[0].strip()
                if name:
                    names.append(name)
    return names


def durations(path):
    known = {}
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            for line in f:
                line = line.split("#", 1)[0].strip()
                if not line:
                    continue
                name, secs = line.split()
                known[name] = float(secs)
    return known


def tier_names(names, history, tier):
    """The scenarios of a tier, in file order."""
    hist = set(history)
    if tier == "istoric":
        return [x for x in names if x in hist]
    if tier == "oficiala":
        return [x for x in names if x not in hist]
    return list(names)


def split(names, known, n):
    vals = sorted(known[x] for x in names if x in known)
    default = vals[len(vals) // 2] if vals else 60.0
    order = sorted(range(len(names)), key=lambda i: (-known.get(names[i], default), i))
    parts = [[] for _ in range(n)]
    totals = [0.0] * n
    for i in order:
        k = min(range(n), key=lambda p: (totals[p], p))
        parts[k].append(i)
        totals[k] += known.get(names[i], default)
    # keep the file order inside each part (same order as before, only fewer scenarios)
    return [[names[i] for i in sorted(p)] for p in parts], totals


def history_parts(names, known):
    """Fewest parts so that no part is planned above max(HISTORY_TARGET_S, the longest scenario)."""
    if not names:
        return 0
    vals = sorted(known[x] for x in names if x in known)
    default = vals[len(vals) // 2] if vals else 60.0
    longest = max(known.get(x, default) for x in names)
    limit = max(HISTORY_TARGET_S, longest)
    n = max(1, math.ceil(sum(known.get(x, default) for x in names) / limit))
    while n < len(names) and max(split(names, known, n)[1]) > limit:
        n += 1
    return n


def matrix(tier, names, known):
    """The `strategy.matrix` of ci.yml: {"include": [{"parte": ..., "shard": "K/N"}, ...]}; `stick` = host tests + images."""
    if tier == "istoric":
        n = history_parts(names, known)
        return {"include": [{"parte": f"istoric-{k}", "shard": f"{k}/{n}"} for k in range(1, n + 1)]}
    n = OFFICIAL_PARTS
    return {"include": [{"parte": f"teste-{k}", "shard": f"{k}/{n}"} for k in range(1, n + 1)] + [{"parte": "stick", "shard": ""}]}


def check_history(all_names, history, board_set):
    """Errors in tests/istoric.txt: unknown names, duplicates, names of the board's safety set."""
    errors = []
    known = set(all_names)
    seen = set()
    for x in history:
        if x not in known:
            errors.append(f"{x}: nu e in tests/scenarios.txt")
        if x in seen:
            errors.append(f"{x}: scris de doua ori")
        seen.add(x)
        if x in board_set:
            errors.append(f"{x}: e in setul de siguranta al placii (tests/set-placa.txt), nu poate fi in istoric")
    return errors


def self_test():
    names = ["a", "b", "c", "d", "e"]
    known = {"a": 100.0, "b": 2000.0, "c": 50.0, "d": 1900.0, "e": 10.0}
    hist = ["b", "d"]
    ok = True

    def expect(cond, what):
        nonlocal ok
        if not cond:
            ok = False
            print(f"shard.py --proba: GRESIT: {what}", file=sys.stderr)

    expect(tier_names(names, hist, "oficiala") == ["a", "c", "e"], "oficiala = fara istoric, in ordinea fisierului")
    expect(tier_names(names, hist, "istoric") == ["b", "d"], "istoric = doar lista")
    expect(tier_names(names, hist, "toate") == names, "toate = ca inainte")
    off = tier_names(names, hist, "oficiala")
    parts, _ = split(off, known, 2)
    expect(sorted(sum(parts, [])) == sorted(off), "impartirea oficiala acopera exact treapta")
    # history: 2000 + 1900 s, the longest is 2000 s > 35 min -> parts of at most 2000 s -> 2 parts
    hn = history_parts(["b", "d"], known)
    expect(hn == 2, f"istoric: 2 parti (primit {hn})")
    m = matrix("istoric", ["b", "d"], known)
    expect([x["shard"] for x in m["include"]] == ["1/2", "2/2"], "matricea istoric")
    m = matrix("oficiala", off, known)
    expect(len(m["include"]) == OFFICIAL_PARTS + 1 and m["include"][-1] == {"parte": "stick", "shard": ""}, "matricea oficiala = 40 + stick")
    expect(matrix("istoric", [], known) == {"include": []}, "istoric gol = matrice goala")
    errs = check_history(names, ["b", "x", "b", "a"], {"a"})
    expect(len(errs) == 3, f"verificarea istoricului: 3 erori (primit {errs})")
    expect(check_history(names, hist, {"a"}) == [], "verificarea istoricului: lista buna trece")
    print("shard.py --proba: " + ("OK" if ok else "GRESIT"))
    return 0 if ok else 1


def main(argv):
    args = argv[1:]
    tier = "toate"
    if "--treapta" in args:
        i = args.index("--treapta")
        tier = args[i + 1] if i + 1 < len(args) else ""
        del args[i:i + 2]
    if tier not in TIERS:
        print(f"shard.py: --treapta cere una din {', '.join(TIERS)}", file=sys.stderr)
        return 2
    if not args:
        print(__doc__, file=sys.stderr)
        return 2
    if args[0] == "--proba":
        return self_test()
    mode = args[0]
    single = mode in ("--nume", "--matrice", "--verifica")
    table = mode == "--table"
    rest = args[1:]
    spec = None
    if table:
        spec = rest.pop(0) if rest else None
    elif not single:
        spec = mode
    scen = rest[0] if len(rest) > 0 else os.path.join(ROOT, "tests", "scenarios.txt")
    dur = rest[1] if len(rest) > 1 else os.path.join(ROOT, "tests", "durate-ci.txt")
    tests_dir = os.path.dirname(os.path.abspath(scen))
    history = list_names(os.path.join(tests_dir, "istoric.txt"))
    all_names = scenario_names(scen)
    if mode == "--verifica":
        errors = check_history(all_names, history, set(list_names(os.path.join(tests_dir, "set-placa.txt"))))
        for e in errors:
            print(f"tests/istoric.txt: {e}", file=sys.stderr)
        print(f"tests/istoric.txt: {len(history)} scenarii, " + ("OK" if not errors else f"{len(errors)} greseli"))
        return 1 if errors else 0
    names = tier_names(all_names, history, tier)
    known = durations(dur)
    if mode == "--nume":
        print("\n".join(names))
        return 0
    if mode == "--matrice":
        print(json.dumps(matrix(tier, names, known), separators=(",", ":")))
        return 0
    try:
        if table:
            k, n = 0, int(spec)
        else:
            k, n = (int(x) for x in spec.split("/"))
        if n < 1 or (not table and not 1 <= k <= n):
            raise ValueError
    except (ValueError, AttributeError, TypeError):
        print("shard.py: cere K/N cu 1 <= K <= N sau --table N", file=sys.stderr)
        return 2
    parts, totals = split(names, known, n)
    if table:
        for p in range(n):
            print(f"partea {p + 1}/{n}: {len(parts[p])} scenarii, ~{totals[p] / 60:.1f} min")
    else:
        print("\n".join(parts[k - 1]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
