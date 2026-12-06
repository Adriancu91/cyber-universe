#!/usr/bin/env python3
"""Tests of unelte.py (P6-TUF-67): queue parsing, plan matching, branch choice and the report, on a small git repo."""
import json, os, subprocess, sys, tempfile, unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import unelte

QUEUE = """# Coada

| # | Unealta | Din | Stare |
|---|---|---|---|
| 1 | Panoul live | centru | gata |
| 1b | **Panoul v1** | centru | gata |
| 15 | Calculator | centru | gata |
| 21 | Vizualizator PDF | centru | doar plan |
| 30 | Ceva nou | centru | nou |
"""

PLAN15 = """# P6-TUF-17 — Calculator (coada #15 a laboratorului TUF)

## Scop
calculator

## Test
- Scenariul QEMU `calculator` si `nu-exista`; trec `lansator`.

## Riscuri
nimic `ajutor`
"""

PLAN21 = "# P6-TUF-23 — Vizualizator PDF (coada #21) — PLAN\n\n## Test\n- nimic inca\n"

SCEN = """# nume | ...
calculator | test-calc | ok | a | - |
lansator | test-lans | ok | b | - |
ajutor | test-ajutor | ok | c | - |
"""


def sh(cwd, *args):
    subprocess.run(args, cwd=cwd, check=True, capture_output=True)


class Pure(unittest.TestCase):
    def test_queue_rows(self):
        rows = unelte.queue_rows(QUEUE)
        self.assertEqual([r["nr"] for r in rows], ["1", "1b", "15", "21", "30"])
        self.assertEqual(rows[1]["titlu"], "Panoul v1")
        self.assertEqual(rows[3]["stare"], "doar plan")

    def test_plan_queue(self):
        self.assertEqual(unelte.plan_queue("docs/plans/P6-TUF-17.md", "P6-TUF-17 — x (coada #15 a lab)"), "15")
        self.assertEqual(unelte.plan_queue("docs/plans/P6-TUF-02.md", "P6-TUF-02 — Panoul v1"), "1b")
        self.assertIsNone(unelte.plan_queue("docs/plans/P6-TUF-99.md", "P6-TUF-99 — fara coada"))

    def test_test_scenarios_only_test_section_and_known(self):
        known = unelte.scenario_names(SCEN)
        self.assertEqual(known, {"calculator", "lansator", "ajutor"})
        self.assertEqual(unelte.test_scenarios(PLAN15, known), ["calculator", "lansator"])
        self.assertEqual(unelte.test_scenarios("# fara test\n", known), [])

    def test_plan_grep(self):
        import re
        g = unelte.plan_grep("docs/plans/P6-TUF-24.md")
        self.assertTrue(re.search(g, "P6-TUF-24: player"))
        self.assertTrue(re.search(g, "P6-TUF-23/24: planurile"))
        self.assertFalse(re.search(g, "P6-TUF-241: altceva"))
        self.assertFalse(re.search(g, "P6-TUF-2: altceva"))

    def test_parse_test_output(self):
        out = "== scenariu: a\n[test] TRECUT (3 verificari)\n== scenariu: b\n[test] ESUAT: lipseste x\n== scenariu: c\n"
        self.assertEqual(unelte.parse_test_output(out), {"a": "trecut", "b": "picat"})

    def test_text(self):
        rep = {"generat": "2026-12-06 03:00", "randuri": [
            {"nr": "15", "stare": "merge", "titlu": "Calculator", "ramura": "wip/tuf-calc", "rezultate": {"calculator": "trecut"}, "scenarii": ["calculator"]},
            {"nr": "30", "stare": "lipseste", "titlu": "Ceva", "ramura": None, "rezultate": {}, "scenarii": []}],
            "numar": {"merge": 1, "lipseste": 1}, "in_main": 0, "doar_pe_ramura": 1}
        t = unelte.text(rep)
        self.assertIn("merg 1", t)
        self.assertIn("calculator trecut", t)
        self.assertIn("#30", t)


class Repo(unittest.TestCase):
    """A repo with main, two chained wip/tuf-* branches and a clone (origin/...), like the real one."""

    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        up = os.path.join(cls.tmp.name, "up")
        os.makedirs(os.path.join(up, "docs/plans"))
        os.makedirs(os.path.join(up, "tests"))
        g = ["git", "-c", "user.name=t", "-c", "user.email=t@t"]
        sh(up, "git", "init", "-q", "-b", "main")
        open(os.path.join(up, "tests/scenarios.txt"), "w").write("lansator | x | ok | b | - |\n")
        sh(up, "git", "add", "-A"); sh(up, *g, "commit", "-q", "-m", "inceput")
        sh(up, "git", "checkout", "-q", "-b", "wip/tuf-pdf")
        open(os.path.join(up, "docs/plans/P6-TUF-23.md"), "w").write(PLAN21)
        sh(up, "git", "add", "-A"); sh(up, *g, "commit", "-q", "-m", "P6-TUF-23: planul PDF")
        sh(up, "git", "checkout", "-q", "-b", "wip/tuf-calculator")
        open(os.path.join(up, "docs/plans/P6-TUF-17.md"), "w").write(PLAN15)
        os.makedirs(os.path.join(up, "user/src/bin"))
        open(os.path.join(up, "user/src/bin/calculator.rs"), "w").write("fn main() {}\n")
        open(os.path.join(up, "tests/scenarios.txt"), "a").write(SCEN.split("\n", 1)[1])
        sh(up, "git", "add", "-A"); sh(up, *g, "commit", "-q", "-m", "P6-TUF-17: calculator")
        open(os.path.join(up, "tests/scenarios.txt"), "a").write("calc-extra | y | ok | z | - |\n")
        sh(up, "git", "add", "-A"); sh(up, *g, "commit", "-q", "-m", "P6-TUF-17: inca un test")
        sh(up, "git", "checkout", "-q", "main")
        cls.repo = os.path.join(cls.tmp.name, "clona")
        sh(cls.tmp.name, "git", "clone", "-q", up, cls.repo)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_plans_and_branches(self):
        p = unelte.plans(self.repo)
        self.assertEqual(p["docs/plans/P6-TUF-17.md"]["coada"], "15")
        self.assertEqual(sorted(p["docs/plans/P6-TUF-23.md"]["refs"]), ["origin/wip/tuf-calculator", "origin/wip/tuf-pdf"])
        # The PDF plan is on both branches; its own is the one with fewest commits after it.
        b, tip, _ = unelte.own_branch(self.repo, "docs/plans/P6-TUF-23.md", p["docs/plans/P6-TUF-23.md"]["refs"])
        self.assertEqual(b, "wip/tuf-pdf")
        b, tip, _ = unelte.own_branch(self.repo, "docs/plans/P6-TUF-17.md", p["docs/plans/P6-TUF-17.md"]["refs"])
        self.assertEqual(b, "wip/tuf-calculator")
        self.assertFalse(unelte.in_main(self.repo, tip))

    def test_report(self):
        rep = unelte.build(self.repo, QUEUE, now=1_800_000_000)
        rows = {r["nr"]: r for r in rep["randuri"]}
        self.assertEqual(rows["15"]["stare"], "facut, netestat inca")
        # From the plan's Test section, and the scenario its own commits added.
        self.assertEqual(rows["15"]["scenarii"], ["ajutor", "calc-extra", "calculator", "lansator"])
        self.assertEqual(rows["15"]["programe"], ["calculator"])  # the program its own commits added (P6-TUF-70)
        self.assertEqual(rows["21"]["stare"], "plan")
        self.assertEqual(rows["30"]["stare"], "lipseste")
        self.assertEqual(rep["numar"]["lipseste"], 3)  # 1, 1b and 30 have no plan in this small repo
        json.dumps(rep)

    def test_old_results_kept_while_tip_same(self):
        first = unelte.build(self.repo, QUEUE)
        for r in first["randuri"]:
            if r["nr"] == "15":
                r["rezultate"] = {"calculator": "trecut", "lansator": "trecut", "calc-extra": "picat"}
        again = unelte.build(self.repo, QUEUE, old=first)
        row = [r for r in again["randuri"] if r["nr"] == "15"][0]
        self.assertEqual(row["stare"], "pica")
        first["randuri"][2]["varf"] = "altul"
        third = unelte.build(self.repo, QUEUE, old=first)
        self.assertEqual([r for r in third["randuri"] if r["nr"] == "15"][0]["rezultate"], {})


if __name__ == "__main__":
    unittest.main(verbosity=1)
