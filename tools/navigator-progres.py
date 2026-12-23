#!/usr/bin/env python3
"""#98: the browser's measured progress bar ("how close are we to a complete browser"), from passed tests only.

The list of groups, their weights and the per-feature checklist below are FIXED (set once, 7 Dec 2026). If they ever
change, the reason goes into laborator-tuf/navigator-progres.md in the hub. Rules (from the request):
- a group's percentage comes from public test suites where they exist (html5lib for the parser, test262 for
  JavaScript, web-platform-tests by folder for CSS and the DOM / web APIs);
- where there are none, a checklist of features: a feature counts only if an automated test of ours proves it
  (its name is checked here: a QEMU scenario of tests/scenarios.txt or a cargo test file);
- an untested group counts 0 %; the bar grows only from passed tests, never from code written.

Usage: python3 tools/navigator-progres.py <wpt checkout> [<test262 checkout>]
  <wpt checkout>: a sparse clone of web-platform-tests at WPT_COMMIT;
  <test262 checkout>: tc39/test262 at TEST262_COMMIT (C-199: the JavaScript group = the cyber_js engine in js/,
  measured by js/examples/test262.rs, ~11 min on 2 cores). Without it the JavaScript group counts 0 % (not run).
Prints the report in Markdown (the bar line first)."""
import os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WEB = os.path.join(ROOT, "web")
JS = os.path.join(ROOT, "js")
# web-platform-tests is used at this commit (BSD 3-clause; not copied into the repo, only run).
WPT_COMMIT = "77889c948cfaee768a59a901275acebc3f0ff3fe"
# test262 at the commit fixed by the centre for the Navigator agent (navigator/CLAUDE.md §5 in the hub; BSD; only run).
TEST262_COMMIT = "e4a5a93b463b02653ce963c58c9fabbfaec528d3"

# The groups and their weights (sum 100).
GROUPS = [
    ("HTML (parserul)", 8),
    ("CSS: așezare, flex / grid, animații", 22),
    ("JavaScript (ECMAScript)", 22),
    ("DOM / API-uri web: fetch, stocare, cookie-uri, WebSocket, workers", 12),
    ("Media: imagini, audio, video", 6),
    ("SVG / canvas", 6),
    ("Rețea / TLS / HTTP", 7),
    ("Securitate: izolare, same-origin, CSP", 8),
    ("Interfață: file, istoric, descărcări, căutare, zoom, imprimare", 6),
    ("Accesibilitate, extensii / adblock, unelte de dezvoltator", 3),
]

# CSS: three parts of fixed weight inside the group, each a fixed set of WPT folders (reftests + testharness tests).
CSS_PARTS = [
    ("așezare (CSS 2 și modulele de bază)", 60, ["css/CSS2", "css/css-display", "css/css-position", "css/css-box",
        "css/css-sizing", "css/css-overflow", "css/css-tables", "css/css-lists", "css/css-inline", "css/css-text",
        "css/css-fonts", "css/css-backgrounds", "css/css-color", "css/css-values", "css/css-cascade",
        "css/css-variables", "css/selectors", "css/mediaqueries"]),
    ("flex / grid", 25, ["css/css-flexbox", "css/css-grid"]),
    ("animații, tranziții, transformări", 15, ["css/css-animations", "css/css-transitions", "css/css-transforms"]),
]
DOM_DIRS = ["dom", "fetch", "webstorage", "websockets", "workers", "cookies"]

# The checklists: (feature, evidence) — evidence = "scenariu:<name>" (tests/scenarios.txt) or "cargo:<file>" (a test
# file), None = not done / not proven. Fixed list; only the evidence column may change (a feature gets its test).
CHECKLISTS = {
    "Media: imagini, audio, video": [
        ("PNG (și întrețesut Adam7)", "cargo:tools/imagini-host/tests/png.rs"),
        ("JPEG secvențial", "cargo:tools/imagini-host/tests/jpeg.rs"),
        ("JPEG progresiv", "cargo:tools/imagini-host/tests/jpeg.rs"),
        ("GIF (primul cadru, transparență)", "cargo:tools/imagini-host/tests/gif.rs"),
        ("GIF animat (toate cadrele)", None),
        ("WebP fără pierderi", "cargo:tools/imagini-host/tests/webp.rs"),
        ("WebP cu pierderi", "cargo:tools/imagini-host/tests/webp.rs"),
        ("WebP animat", None),
        ("AVIF", None),
        ("BMP", "scenariu:imagini"),
        ("ICO (iconițele site-urilor)", None),
        ("imaginile la locul lor în pagină", "scenariu:navigator-n1"),
        ("<picture> / srcset", None),
        ("<audio>", None),
        ("<video>", None),
    ],
    "SVG / canvas": [
        ("SVG în pagină", None),
        ("SVG ca imagine", None),
        ("canvas 2D", None),
        ("WebGL", None),
    ],
    "Rețea / TLS / HTTP": [
        ("HTTP/1.1 (GET)", "scenariu:web"),
        ("redirecționări", "scenariu:web"),
        ("HTTPS cu TLS 1.3", "scenariu:https-real"),
        ("certificatul verificat (refuzat altfel)", "scenariu:navigator"),
        ("TLS 1.2 (site-uri mai vechi)", "scenariu:navigator-retea"),
        ("HTTP/2", "scenariu:navigator-retea"),
        ("HTTP/3", None),
        ("compresie (gzip / br)", "scenariu:navigator-retea"),
        ("cookie-uri", None),
        ("cache HTTP", "scenariu:navigator-retea"),
        ("IPv6", None),
    ],
    "Securitate: izolare, same-origin, CSP": [
        ("doar HTTPS verificat, fără „continuă oricum”", "scenariu:navigator"),
        ("descărcările marcate „de pe internet”, nepornite", "scenariu:navigator"),
        ("fiecare filă în procesul ei", None),
        ("same-origin", None),
        ("CSP", None),
        ("HSTS", None),
        ("blocarea conținutului mixt", None),
        ("iframe sandbox", None),
    ],
    "Interfață: file, istoric, descărcări, căutare, zoom, imprimare": [
        ("bara de adrese", "scenariu:navigator"),
        ("legături (clic, tastatură)", "scenariu:navigator-n1"),
        ("înapoi / înainte", "scenariu:navigator"),
        ("file", "scenariu:navigator-public"),
        ("semne de carte", "scenariu:navigator"),
        ("descărcări", "scenariu:navigator"),
        ("formulare GET", "scenariu:navigator"),
        ("formulare POST", "scenariu:web"),
        ("istoric (lista paginilor vizitate)", None),
        ("căutare în pagină", None),
        ("zoom", None),
        ("imprimare", None),
    ],
    "Accesibilitate, extensii / adblock, unelte de dezvoltator": [
        ("cititor de ecran / arborele de accesibilitate", None),
        ("blocarea reclamelor / urmăririi", None),
        ("extensii", None),
        ("unelte de dezvoltator", None),
    ],
}


def run(cmd, cwd):
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    return p.stdout + p.stderr


def html5lib():
    out = run(["cargo", "test", "--release", "--test", "tokenizer", "--test", "tree", "--", "--nocapture"], WEB)
    t = re.search(r"tokenizator html5lib: (\d+) trec, (\d+) pica, (\d+) sarite", out)
    a = re.search(r"arbore html5lib: (\d+) trec, (\d+) pica", out)
    if not t or not a:
        sys.exit("html5lib: nu gasesc rezultatele in iesirea testelor")
    passed = int(t[1]) + int(a[1])
    total = passed + int(t[2]) + int(t[3]) + int(a[2])  # skipped tests count as failed
    return passed, total, f"html5lib: tokenizator {t[1]} / {int(t[1]) + int(t[2]) + int(t[3])}, arbore {a[1]} / {int(a[1]) + int(a[2])}"


def wpt(wpt_dir, dirs):
    exe = os.path.join(WEB, "target", "release", "examples", "wpt")
    run(["cargo", "build", "--release", "--example", "wpt"], WEB)
    results = os.path.join(WEB, "target", "wpt-rezultate.txt")
    out = run([exe, wpt_dir, results] + dirs, WEB)
    per = {}
    for m in re.finditer(r"^WPT (\S+) (\d+) (\d+) (\d+) (\d+) (\d+)$", out, re.M):
        per[m[1]] = (int(m[2]), int(m[3]))
    if set(per) != set(dirs):
        sys.exit(f"wpt: lipsesc dosare: {sorted(set(dirs) - set(per))}\n{out[-2000:]}")
    return per


def test262(t262_dir):
    """The JavaScript group: test262 language + built-ins + annexB (the measure of navigator/CLAUDE.md §5)."""
    head = run(["git", "rev-parse", "HEAD"], t262_dir).strip()
    if head != TEST262_COMMIT:
        sys.exit(f"test262: astept commit-ul {TEST262_COMMIT}, am {head}")
    out = run(["cargo", "run", "--release", "--example", "test262", "--", t262_dir], JS)
    per = {m[1]: (int(m[2]), int(m[3])) for m in re.finditer(r"^TEST262 (\S+)\s+(\d+) / (\d+)", out, re.M)}
    if not {"language", "built-ins", "annexB", "total"} <= set(per):
        sys.exit(f"test262: nu gasesc rezultatele in iesirea rulatorului\n{out[-2000:]}")
    p, t = per["total"]
    parts = ", ".join(f"{d} {per[d][0]} / {per[d][1]}" for d in ("language", "built-ins", "annexB"))
    return p, t, f"test262 {TEST262_COMMIT[:8]} (motorul `cyber_js`, js/): {parts} = {p} / {t}"


def evidence_ok(ev):
    kind, name = ev.split(":", 1)
    if kind == "scenariu":
        with open(os.path.join(ROOT, "tests", "scenarios.txt"), encoding="utf-8") as f:
            return any(line.split("|")[0].strip() == name for line in f if "|" in line and not line.startswith("#"))
    return os.path.exists(os.path.join(ROOT, name))


def bar(p):
    full = round(p / 5)
    return "█" * full + "░" * (20 - full)


def pct(x):
    return f"{x:.1f}".replace(".", ",")


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    wpt_dir = sys.argv[1]
    head = run(["git", "rev-parse", "HEAD"], wpt_dir).strip()
    if head != WPT_COMMIT:
        sys.exit(f"wpt: astept commit-ul {WPT_COMMIT}, am {head}")
    rows = []
    hp, ht, hsrc = html5lib()
    css_dirs = [d for _, _, ds in CSS_PARTS for d in ds]
    per = wpt(wpt_dir, css_dirs + DOM_DIRS)
    values = {}
    values["HTML (parserul)"] = (100 * hp / ht, hsrc + f" = {hp} / {ht}")
    css_val, css_src = 0.0, []
    for name, w, ds in CSS_PARTS:
        p, t = sum(per[d][0] for d in ds), sum(per[d][1] for d in ds)
        css_val += w * p / t
        css_src.append(f"{name} {p} / {t} (pondere {w})")
    values["CSS: așezare, flex / grid, animații"] = (css_val, "WPT: " + "; ".join(css_src))
    if len(sys.argv) == 3:
        jp, jt, jsrc = test262(sys.argv[2])
        values["JavaScript (ECMAScript)"] = (100 * jp / jt, jsrc)
    else:
        values["JavaScript (ECMAScript)"] = (0.0, "test262 nerulat (al doilea argument: copia test262 la "
                                             f"{TEST262_COMMIT[:8]}); motorul e `cyber_js` din js/")
    dp, dt = sum(per[d][0] for d in DOM_DIRS), sum(per[d][1] for d in DOM_DIRS)
    values["DOM / API-uri web: fetch, stocare, cookie-uri, WebSocket, workers"] = (100 * dp / dt, f"WPT {', '.join(DOM_DIRS)}: {dp} / {dt} (aproape toate cer JavaScript)")
    for g, items in CHECKLISTS.items():
        done = [f for f, ev in items if ev and evidence_ok(ev)]
        missing_ev = [f for f, ev in items if ev and not evidence_ok(ev)]
        if missing_ev:
            sys.exit(f"{g}: testul-dovadă lipsește pentru {missing_ev}")
        values[g] = (100 * len(done) / len(items), f"listă de funcții: {len(done)} / {len(items)} cu test automat")
    total = sum(w * values[g][0] / 100 for g, w in GROUPS)
    print(f"Navigator: [{bar(total)}] {pct(total)} %")
    print()
    print("| Grupă | Pondere | Procent | Sursa cifrei |")
    print("|---|---|---|---|")
    for g, w in GROUPS:
        v, src = values[g]
        print(f"| {g} | {w} | {pct(v)} % | {src} |")
    print()
    print(f"WPT la commit-ul {WPT_COMMIT[:12]}; testele care cer JavaScript, SVG, canvas, iframe contează ca picate.")


if __name__ == "__main__":
    main()
