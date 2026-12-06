#!/usr/bin/env python3
"""P6-TUF-71 (coada #69): docs/MANUAL.md, the user manual made from the help pages (boot/initrd/ajutor/*.txt) and
their pictures (boot/initrd/ajutor/capturi/). The help pages stay the only source: run this again after changing them
(`tools/fa-manual.py --verifica` exits 1 when the manual is out of date)."""
import os, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PAGES = os.path.join(ROOT, "boot/initrd/ajutor")
OUT = os.path.join(ROOT, "docs/MANUAL.md")


def page(path):
    title, words, program, body = "", "", "", []
    lines = open(path, encoding="utf-8").read().split("\n")
    i = 0
    while i < len(lines):
        l = lines[i]
        if l.startswith("# "):
            title = l[2:].strip()
        elif l.startswith("cuvinte:"):
            words = l[8:].strip()
        elif l.startswith("program:"):
            program = l[8:].strip()
        else:
            break
        i += 1
    body = "\n".join(lines[i:]).strip()
    return title, words, program, body


def text():
    items = []
    for name in os.listdir(PAGES):
        if name.endswith(".txt"):
            items.append((name[:-4],) + page(os.path.join(PAGES, name)))
    items.sort(key=lambda t: t[1].lower())
    out = ["# Manualul Cyber Universe OS", "",
           "Facut din paginile de ajutor ale sistemului (fereastra Ajutor, tasta F1). Nu se scrie de mana:",
           "se schimba paginile din `boot/initrd/ajutor/`, apoi se ruleaza `tools/fa-manual.py`.", "",
           "## Cuprins", ""]
    for stem, title, *_ in items:
        out.append(f"- [{title}](#{stem})")
    for stem, title, words, program, body in items:
        out += ["", f'<a id="{stem}"></a>', f"## {title}", ""]
        if program:
            out.append(f"Porneste: `{program}`  ")
        out.append(f"Cuvinte de cautare: {words}")
        # Keep the page's line breaks (two spaces at the end of a Markdown line).
        out += [""] + [l + "  " if l.strip() else l for l in body.split("\n")]
        if os.path.exists(os.path.join(PAGES, "capturi", stem + ".png")):
            out += ["", f"![{title}](../boot/initrd/ajutor/capturi/{stem}.png)"]
    return "\n".join(out) + "\n"


def main():
    new = text()
    if "--verifica" in sys.argv:
        old = open(OUT, encoding="utf-8").read() if os.path.exists(OUT) else ""
        print("manual: la zi" if old == new else "manual: vechi, ruleaza tools/fa-manual.py")
        return 0 if old == new else 1
    open(OUT, "w", encoding="utf-8").write(new)
    print(f"manual: {OUT} ({new.count(chr(10))} randuri)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
