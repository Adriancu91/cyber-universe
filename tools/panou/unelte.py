#!/usr/bin/env python3
"""P6-TUF-67 (coada #64 of the TUF lab): the weekly report of the tools — what exists, which tests pass, what is missing.

For every row of the hub's `laborator-tuf/COADA-UNELTE.md` it finds, from the OS repository:
  - the plan `docs/plans/P6-TUF-NN.md` that names it ("coada #N" in the title; the first plans by their known numbers),
  - the plan's own branch (of the `wip/tuf-*` branches that have the newest commit naming the plan, "P6-TUF-NN: ...",
    the one with the fewest commits after it: the branches are chained, each made from the one before) and its tip,
  - whether that tip is already in `main`,
  - the QEMU scenarios of the row: the ones its plan's "## Test" section names and the ones the plan's own commits
    added to `tests/scenarios.txt` (only names that exist at that tip); "teste-panou" for the panel's own tests,
  - with `--ruleaza`: the result of those scenarios, run on that tip in a separate worktree (never in the lab's own
    checkout); without it the previous results are kept while the tip is the same.
A row with neither plan nor branch is "lipseste"; a plan-only row ("plan" in the queue, or a plan without code) is
"plan". The result is `unelte.json` (read by the panel's "Unelte" tab) and a short text (`--text`).

Run weekly by the user timer `cyber-unelte.timer` (Sunday 03:00); by hand: `python3 unelte.py --ruleaza`.
Idea: a "tool inventory" of a project — rows of a plan matched to branches and test results; our own code.
"""
import argparse, json, os, re, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_REPO = os.path.dirname(os.path.dirname(HERE))
DEFAULT_OUT = os.path.expanduser("~/.local/share/cyber-panou/unelte.json")
DEFAULT_WORK = os.path.expanduser("~/.cache/cyber-unelte/lucru")
FORM = "cyber-unelte-1"
# The first plans do not say "coada #N" in their title: their queue rows, known from the lab's report.
EARLY = {1: "1", 2: "1b", 3: "1", 4: "2", 5: "3", 6: "4", 7: "5", 8: "6", 9: "7", 10: "8"}
SCENARIO_TIMEOUT_S = 40 * 60  # all the scenarios of one branch, build included


def git(repo, *args, check=False):
    r = subprocess.run(["git", "-C", repo, *args], capture_output=True, text=True)
    if check and r.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)}: {r.stderr.strip()[:300]}")
    return r.stdout if r.returncode == 0 else ""


def queue_rows(md):
    """The rows of the queue's tables: [{"nr", "titlu", "din", "stare"}], in the file's order."""
    rows = []
    for line in md.splitlines():
        m = re.match(r"^\|\s*(\d+[a-z]?)\s*\|(.*)\|\s*([^|]*?)\s*\|\s*([^|]*?)\s*\|\s*$", line)
        if not m:
            continue
        title = re.sub(r"\*\*", "", m[2]).strip()
        rows.append({"nr": m[1], "titlu": title, "din": m[3], "stare": m[4]})
    return rows


def plan_queue(name, title):
    """The queue row a plan belongs to ("39"), or None."""
    m = re.search(r"coada #(\d+[a-z]?)", title)
    if m:
        return m[1]
    n = int(re.search(r"P6-TUF-(\d+)", name)[1])
    return EARLY.get(n)


def test_scenarios(plan_text, known):
    """The scenario names in the plan's "## Test" section (in backticks) that exist in `known`, in order."""
    m = re.search(r"^## Test\s*$(.*?)(?=^## |\Z)", plan_text, re.M | re.S)
    if not m:
        return []
    out = []
    for w in re.findall(r"`([a-z0-9][a-z0-9-]*)`", m[1]):
        if w in known and w not in out:
            out.append(w)
    return out


def scenario_names(text):
    return {l.split("|")[0].strip() for l in text.splitlines() if "|" in l and not l.lstrip().startswith("#")}


def plans(repo):
    """{plan file: {"refs": [...], "titlu", "coada"}} over every `origin/wip/tuf-*` branch."""
    refs = git(repo, "for-each-ref", "--format=%(refname:short)", "refs/remotes/origin/wip/tuf-*").split()
    found = {}
    for r in refs:
        for f in git(repo, "ls-tree", "--name-only", r, "docs/plans/").split():
            if re.search(r"P6-TUF-\d+\.md$", f):
                found.setdefault(f, []).append(r)
    out = {}
    for f, rs in found.items():
        text = git(repo, "show", f"{rs[0]}:{f}")
        title = text.splitlines()[0] if text else f
        out[f] = {"refs": rs, "titlu": title.lstrip("# ").strip(), "coada": plan_queue(f, title)}
    return out


def plan_grep(path):
    """The commit-message pattern of a plan ("P6-TUF-24: ..." and also "P6-TUF-23/24: ...")."""
    n = re.search(r"P6-TUF-(\d+)\.md$", path)[1]
    return f"^P6-TUF-([0-9]+/)*{n}([^0-9]|$)"


def anchor(repo, path, refs):
    """The newest commit that names the plan in its message, else the one that added the plan
    (merges included: some plans came in with a merge)."""
    c = git(repo, "log", "--format=%H", "-1", "-E", f"--grep={plan_grep(path)}", *refs).strip()
    if not c:
        c = git(repo, "log", "--format=%H", "-1", "-m", "--diff-filter=A", *refs, "--", path).strip().split("\n")[0]
    return c or None


def own_branch(repo, path, refs):
    """(branch, tip, anchor): the branch with the fewest commits after the plan's newest commit."""
    added = anchor(repo, path, refs)
    if not added:
        return None, None, None
    best = None
    for r in refs:
        if subprocess.run(["git", "-C", repo, "merge-base", "--is-ancestor", added, r]).returncode != 0:
            continue
        n = int(git(repo, "rev-list", "--count", f"{added}..{r}").strip() or 0)
        if best is None or n < best[0]:
            best = (n, r)
    if best is None:
        return None, None, added
    tip = git(repo, "rev-parse", best[1]).strip()
    return best[1].removeprefix("origin/"), tip, added


def commit_programs(repo, tip, path):
    """The OS programs (user/src/bin/<name>.rs) of the row: the ones the plan's own commits added; for a row that
    improved existing programs (no new one), the ones they changed, if at most 3 (a change to every program, like F1,
    names no tool)."""
    def names(flt):
        out = []
        text = git(repo, "log", "--format=", "--name-only", f"--diff-filter={flt}", "-E", f"--grep={plan_grep(path)}", tip, "--", "user/src/bin/")
        for f in text.split():
            m = re.match(r"user/src/bin/([A-Za-z0-9_-]+)\.rs$", f)
            if m and m[1] not in out:
                out.append(m[1])
        return sorted(out)
    added = names("A")
    if added:
        return added
    changed = names("M")
    return changed if len(changed) <= 3 else []


def commit_scenarios(repo, tip, path, known):
    """Scenario lines added to tests/scenarios.txt by the plan's own commits."""
    out = []
    diff = git(repo, "log", "-p", "--format=", "-E", f"--grep={plan_grep(path)}", tip, "--", "tests/scenarios.txt")
    for line in diff.splitlines():
        if line.startswith("+") and not line.startswith("+++") and "|" in line:
            name = line[1:].split("|")[0].strip()
            if name in known and name not in out:
                out.append(name)
    return out


def in_main(repo, commit):
    return bool(commit) and subprocess.run(["git", "-C", repo, "merge-base", "--is-ancestor", commit, "origin/main"]).returncode == 0


def parse_test_output(text):
    """`tools/test.sh` output -> {scenario: "trecut" | "picat"}."""
    out, cur = {}, None
    for line in text.splitlines():
        m = re.match(r"== scenariu: (\S+)", line)
        if m:
            cur = m[1]
            continue
        if cur and "[test] TRECUT" in line:
            out[cur], cur = "trecut", None
        elif cur and ("[test] ESUAT" in line or "build eșuat" in line or "build esuat" in line):
            out[cur], cur = "picat", None
    return out


PANEL_TESTS = "teste-panou"   # not a QEMU scenario: python3 tools/panou/test_panou.py on that tip


def panel_tests(plan_text, tip_files):
    """True if the plan names the panel's own tests and the tip has them."""
    return "test_panou.py" in plan_text and "tools/panou/test_panou.py" in tip_files


def run_scenarios(repo, work, tip, names, log):
    """Runs `names` on `tip` in the worktree `work`; -> {scenario: result}. Never touches the lab's checkout."""
    if not os.path.isdir(work):
        os.makedirs(os.path.dirname(work), exist_ok=True)
        git(repo, "worktree", "add", "--detach", work, tip, check=True)
    git(work, "checkout", "-q", "--detach", "--force", tip, check=True)
    git(work, "clean", "-q", "-fd", "tests")
    env = dict(os.environ, LC_ALL="C.UTF-8", PATH=os.path.expanduser("~/.cargo/bin") + ":" + os.environ.get("PATH", ""))
    res = {}
    if PANEL_TESTS in names:
        try:
            r = subprocess.run([sys.executable, "tools/panou/test_panou.py"], cwd=work, env=env,
                               capture_output=True, text=True, timeout=600)
            res[PANEL_TESTS] = "trecut" if r.returncode == 0 else "picat"
            log.write(f"\n### {tip[:7]} {PANEL_TESTS}\n{(r.stdout + r.stderr)[-2000:]}\n")
        except subprocess.TimeoutExpired:
            res[PANEL_TESTS] = "picat"
    qemu = [n for n in names if n != PANEL_TESTS]
    if qemu:
        try:
            r = subprocess.run(["tools/test.sh", *qemu], cwd=work, env=env, capture_output=True, text=True,
                               timeout=SCENARIO_TIMEOUT_S)
            text = r.stdout + r.stderr
        except subprocess.TimeoutExpired as e:
            text = (e.stdout or b"").decode("utf-8", "replace") if isinstance(e.stdout, bytes) else (e.stdout or "")
            text += "\n(timp depasit)\n"
        log.write(f"\n### {tip[:7]} {' '.join(qemu)}\n{text[-4000:]}\n")
        res.update(parse_test_output(text))
    log.flush()
    return {n: res.get(n, "picat") for n in names}


def build(repo, queue_md, old=None, run=False, work=DEFAULT_WORK, log=sys.stderr, now=None, only=None):
    """The report as a dict (see the module's text)."""
    now = now or time.time()
    old_rows = {r["nr"]: r for r in (old or {}).get("randuri", [])}
    found = plans(repo)
    by_queue = {}
    for f, p in sorted(found.items()):
        if p["coada"]:
            by_queue.setdefault(p["coada"], []).append((f, p))
    rows = []
    ran_tips = {}
    for q in queue_rows(queue_md):
        row = {"nr": q["nr"], "titlu": q["titlu"][:160], "din": q["din"], "coada_stare": q["stare"],
               "plan": None, "ramura": None, "varf": None, "in_main": False, "scenarii": [], "programe": [], "rezultate": {},
               "rulat_s": None}
        ps = by_queue.get(q["nr"], [])
        if ps:
            # The newest plan of the row (#39 has a plan and its steps under one number).
            f, p = ps[-1]
            row["plan"] = os.path.basename(f)
            branch, tip, added = own_branch(repo, f, p["refs"])
            row["ramura"], row["varf"] = branch, tip
            row["in_main"] = in_main(repo, tip)
            if tip:
                known = scenario_names(git(repo, "show", f"{tip}:tests/scenarios.txt"))
                row["scenarii"] = test_scenarios(git(repo, "show", f"{tip}:{f}"), known)
                for n in commit_scenarios(repo, tip, f, known):
                    if n not in row["scenarii"]:
                        row["scenarii"].insert(0, n)
                row["programe"] = commit_programs(repo, tip, f)
                plan_text = git(repo, "show", f"{tip}:{f}")
                if panel_tests(plan_text, git(repo, "ls-tree", "-r", "--name-only", tip, "tools/panou/")):
                    row["scenarii"].append(PANEL_TESTS)
            before = old_rows.get(q["nr"])
            if before and before.get("varf") == tip:
                row["rezultate"], row["rulat_s"] = before.get("rezultate", {}), before.get("rulat_s")
            if run and tip and row["scenarii"] and (not only or q["nr"] in only):
                key = (tip, tuple(row["scenarii"]))
                if key not in ran_tips:
                    log.write(f"unelte: #{q['nr']} {branch}: {' '.join(row['scenarii'])}\n")
                    ran_tips[key] = run_scenarios(repo, work, tip, row["scenarii"], log)
                row["rezultate"], row["rulat_s"] = ran_tips[key], time.time()
        plan_only = "plan" in q["stare"].lower() and not row["scenarii"]
        if not row["plan"]:
            row["stare"] = "lipseste"
        elif plan_only or (row["plan"] and not row["scenarii"] and "PLAN" in (ps[-1][1]["titlu"] if ps else "")):
            row["stare"] = "plan"
        elif row["rezultate"] and all(v == "trecut" for v in row["rezultate"].values()):
            row["stare"] = "merge"
        elif row["rezultate"]:
            row["stare"] = "pica"
        else:
            row["stare"] = "facut, netestat inca"
        rows.append(row)
    count = {}
    for r in rows:
        count[r["stare"]] = count.get(r["stare"], 0) + 1
    return {"forma": FORM, "generat_s": now, "generat": time.strftime("%Y-%m-%d %H:%M", time.localtime(now)),
            "rulat": bool(run), "randuri": rows, "numar": count,
            "in_main": sum(1 for r in rows if r["in_main"]), "doar_pe_ramura": sum(1 for r in rows if r["ramura"] and not r["in_main"])}


def text(report):
    """The short text of the report (for the hub or a terminal)."""
    c = report["numar"]
    out = [f"Raportul uneltelor, {report['generat']}: {len(report['randuri'])} randuri in coada; "
           f"merg {c.get('merge', 0)}, pica {c.get('pica', 0)}, netestate {c.get('facut, netestat inca', 0)}, "
           f"doar plan {c.get('plan', 0)}, lipsesc {c.get('lipseste', 0)}; in main {report['in_main']}, "
           f"doar pe ramura {report['doar_pe_ramura']}."]
    for r in report["randuri"]:
        res = ", ".join(f"{k} {v}" for k, v in r["rezultate"].items()) or (
            "(nerulate) " + " ".join(r["scenarii"]) if r["scenarii"] else "-")
        out.append(f"#{r['nr']:<4} {r['stare']:<22} {r['titlu'][:60]:<60} {r['ramura'] or '-'} · teste: {res}")
    return "\n".join(out) + "\n"


def main():
    ap = argparse.ArgumentParser(description="Raportul saptamanal al uneltelor (coada #64)")
    ap.add_argument("--depozit", default=DEFAULT_REPO, help="depozitul OS-ului (doar citit; testele ruleaza in --lucru)")
    ap.add_argument("--coada", default=os.path.expanduser("~/proiecte/cyber-hub/laborator-tuf/COADA-UNELTE.md"))
    ap.add_argument("--iesire", default=DEFAULT_OUT, help="unelte.json (il citeste panoul)")
    ap.add_argument("--lucru", default=DEFAULT_WORK, help="worktree-ul separat in care ruleaza testele")
    ap.add_argument("--ruleaza", action="store_true", help="ruleaza si scenariile QEMU (ore intregi; noaptea)")
    ap.add_argument("--text", action="store_true", help="scrie si textul raportului")
    ap.add_argument("--doar", default="", help="cu --ruleaza: doar aceste randuri, ex. 15,56")
    a = ap.parse_args()
    git(a.depozit, "fetch", "-q", "origin")
    old = None
    if os.path.exists(a.iesire):
        try:
            old = json.load(open(a.iesire, encoding="utf-8"))
        except ValueError:
            old = None
    queue = open(a.coada, encoding="utf-8").read()
    report = build(a.depozit, queue, old, a.ruleaza, a.lucru, only=set(x.strip() for x in a.doar.split(",") if x.strip()))
    a.iesire = os.path.abspath(a.iesire)
    os.makedirs(os.path.dirname(a.iesire), exist_ok=True)
    tmp = a.iesire + ".nou"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=1)
    os.replace(tmp, a.iesire)
    if a.text:
        sys.stdout.write(text(report))
    else:
        print(text(report).splitlines()[0])


if __name__ == "__main__":
    main()
