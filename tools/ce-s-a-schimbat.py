#!/usr/bin/env python3
"""What changed since the last official release (P6-550), on one line, for `schimbari` in ACTUALIZARE.toml: the titles of the
commits that went through CI (those without `[skip ci]`), newest first, cut to fit. Asks GitHub (`gh`, GH_REPO, GH_TOKEN),
because the CI's checkout has no history. On any problem it prints nothing and says why on stderr: the release does not
depend on it.
  tools/ce-s-a-schimbat.py          the line
  tools/ce-s-a-schimbat.py --proba  the test of the cutting rules"""
import json, os, re, subprocess, sys

MAX = 1500  # the manifest is read up to 4096 bytes; a Romanian letter may take 2


def line(messages, limit=MAX):
    """`messages`: oldest first, as GitHub's compare gives them."""
    titles = []
    for m in reversed(messages):
        first = (m.splitlines() or [""])[0]
        if "[skip ci]" in first or not first.strip() or first.startswith("Merge remote-tracking"):
            continue
        first = re.sub(r"\s*\[candidat\]", "", first)
        # One line inside "…" of the manifest: no quotes, no backslash, no control characters; `=` stays (split once).
        first = "".join(c for c in first if c.isprintable() and c not in '"\\').strip()
        titles.append(first if len(first) <= 160 else first[:159].rstrip() + "…")
    out, left = "", len(titles)
    for t in titles:
        more = (out + "; " if out else "") + t
        if len(more) > limit - 20:
            return f"{out}; … +{left}"
        out, left = more, left - 1
    return out


def ask(path):
    return json.loads(subprocess.run(["gh", "api", path], check=True, capture_output=True, text=True, timeout=60).stdout)


def proba():
    assert line([]) == ""
    assert line(["P6-1: a\n\ncorp", "STATE [skip ci]", "P6-2: \"b\\ [candidat]"]) == "P6-2: b; P6-1: a"
    long = line([f"P6-{i}: {'x' * 300}" for i in range(50)])
    assert len(long) <= MAX and long.startswith("P6-49: ") and re.search(r"; … \+\d+$", long), long
    assert '"' not in long and "\n" not in long
    print("ce-s-a-schimbat: proba OK")


if __name__ == "__main__":
    if sys.argv[1:] == ["--proba"]:
        proba()
        sys.exit(0)
    try:
        repo = os.environ.get("GH_REPO", "Adriancu91/cyber-universe")
        root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
        head = subprocess.run(["git", "-C", root, "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
        last = ask(f"repos/{repo}/releases/latest")["target_commitish"]
        print(line([c["commit"]["message"] for c in ask(f"repos/{repo}/compare/{last}...{head}?per_page=100")["commits"]]))
    except Exception as e:  # noqa: BLE001 - never stops a release
        print(f"ce-s-a-schimbat: {e}", file=sys.stderr)
