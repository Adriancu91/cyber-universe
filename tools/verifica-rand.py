#!/usr/bin/env python3
"""P6-256: checks `test-placa ...` rows on the host with the very code of the automatic list (kernel/src/shell/ciclu.rs).

Why: on 27 Nov 13:28 the command centre put a row in `auto\\teste.txt` that the OS refused (`--mm-tc-v5` needs
`--mm-tc-v4` before it); a board slot was lost. This tool answers before the row reaches the stick.

How: the parser of the list (`board_command`, `board_command_form`, `board_refusal_hint`, the option constants and the
I9 names of `gpu_golden::i9_option`) is copied out of the kernel sources into a small host program, built with rustc
and run on the rows. Nothing is rewritten by hand, so the answer is the kernel's answer; if the kernel's code changes
shape so that the copy fails, the tool stops with an error (CI shows it) instead of guessing.

Use:
  tools/verifica-rand.py "test-placa --tablou-viteza --mm-tc ..."   one or more rows
  tools/verifica-rand.py "test-placa --baza --date-reale --lot-513 6"   P6-412: `--baza` = the base chain (31 options)
  tools/verifica-rand.py "test-unelte"                              P6-TUF-69: also checked (the automatic list's allow-list)
  tools/verifica-rand.py "test-pc"                                  P6-TUF-80: the check-up of the computer (read only)
  tools/verifica-rand.py --din docs/STATE.md                        every `test-placa ...` row between backticks
  tools/verifica-rand.py --din docs/STATE.md --ultima-sesiune        only the newest session entry of STATE.md
Exit code: 0 = every row accepted, 1 = at least one row refused, 2 = the tool itself could not run.
"""
import glob
import os
import re
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CICLU = os.path.join(ROOT, "kernel/src/shell/ciclu.rs")
GOLDEN = os.path.join(ROOT, "kernel/src/drivers/gpu_golden.rs")
AUTO = os.path.join(ROOT, "kernel/src/shell/auto.rs")
ARATA = os.path.join(ROOT, "kernel/src/shell/arata.rs")
PE_STICK = os.path.join(ROOT, "kernel/src/shell/antrenare_pe_stick.rs")
COADA_LISTA = os.path.join(ROOT, "kernel/src/shell/coada_lista.rs")
PACHET = os.path.join(ROOT, "kernel/src/shell/antrenare_copiaza_pachet.rs")
# P6-TUF-69 (centre, 5 Dec 19:52): rows other than `test-placa` that the tool checks too, with the allow-list of the
# automatic mode (`auto.rs::allowed`, copied the same way).
# P6-423: and the copy of Kronos's data to the own disk (`antrenare copiaza-date`, C191-7).
OTHER_ROWS = ("test-unelte", "test-pc", "antrenare copiaza-date", "antrenare copiaza-pachet", "antrenare model-pe-stick", "antrenare verifica-pachet", "instaleaza-os")


def die(msg):
    print("verifica-rand: EROARE: " + msg, file=sys.stderr)
    sys.exit(2)


def top_fn(lines, name):
    """The top-level function `name` (from its `fn` line to the first `}` in column 0)."""
    pat = re.compile(r"^(pub )?fn " + re.escape(name) + r"[(<]")
    for i, l in enumerate(lines):
        if pat.match(l):
            for j in range(i, len(lines)):
                if lines[j] == "}":
                    return "\n".join(lines[i : j + 1])
            die("functia %s nu se termina" % name)
    die("functia %s nu e in ciclu.rs (s-a schimbat codul? actualizeaza tools/verifica-rand.py)" % name)


def nefinit_mod():
    """P6-610: `board_command_form` / `board_refusal_hint` ask `nvidia_ga104::nefinit::probe_scale` (`--scara-513 S`,
    P6-608). The function is copied from the Cyber-GPU library at the commit pinned in kernel/Cargo.toml (fetched
    with `cargo fetch` if it is not there yet), with its two constants, into `mod nvidia_ga104::nefinit`."""
    with open(os.path.join(ROOT, "kernel/Cargo.toml"), encoding="utf-8") as f:
        rev = re.search(r'^nvidia-ga104 = \{ git = "[^"]+", rev = "([0-9a-f]+)" \}$', f.read(), re.M)
    if not rev:
        die("nvidia-ga104 (rev) nu se gaseste in kernel/Cargo.toml")
    home = os.environ.get("CARGO_HOME", os.path.expanduser("~/.cargo"))
    pat = os.path.join(home, "git", "checkouts", "cyber-gpu-*", rev.group(1), "crates", "nvidia-ga104", "src")
    found = glob.glob(pat)
    if not found:
        subprocess.run(["cargo", "fetch", "-q", "--manifest-path", os.path.join(ROOT, "kernel/Cargo.toml")],
                       capture_output=True, text=True)
        found = glob.glob(pat)
    if not found:
        die("biblioteca nvidia-ga104 @%s nu se gaseste (cargo fetch a picat?)" % rev.group(1))
    with open(os.path.join(found[0], "nefinit.rs"), encoding="utf-8") as f:
        nl = f.read().split("\n")
    with open(os.path.join(found[0], "train_step.rs"), encoding="utf-8") as f:
        tl = f.read().split("\n")
    s_min = [l for l in nl if re.match(r"^pub const S_MIN: f32 = [\d_.]+;$", l)]
    top = [l for l in tl if re.match(r"^pub const LOSS_SCALE_513: f32 = [\d_.]+;$", l)]
    if len(s_min) != 1 or len(top) != 1:
        die("S_MIN / LOSS_SCALE_513 nu se gasesc in nvidia-ga104")
    body = top_fn(nl, "probe_scale").replace("crate::train_step::", "")
    return "\n".join([
        "mod nvidia_ga104 {\npub mod nefinit {",
        "type GpuResult<T> = Result<T, &'static str>;",
        "fn bad(why: &'static str) -> &'static str { why }",
        s_min[0],
        top[0],
        body,
        "}\n}",
    ])


def build_source():
    with open(CICLU, encoding="utf-8") as f:
        lines = f.read().split("\n")
    with open(GOLDEN, encoding="utf-8") as f:
        golden = f.read()
    with open(AUTO, encoding="utf-8") as f:
        auto_lines = f.read().split("\n")
    # P6-372: `allowed` uses `super::arata::APPS` (P6-TUF-43); the list is copied the same way, into `mod arata`.
    with open(ARATA, encoding="utf-8") as f:
        a = re.search(r"^pub const APPS: &\[&str\] = &\[.*?\];$", f.read(), re.M | re.S)
    if not a:
        die("lista APPS nu se gaseste in arata.rs")
    arata = "mod arata {\n%s\n}" % a.group(0)
    # P6-542: `allowed` also asks `super::antrenare_pe_stick::steps` (P6-537); copied the same way.
    with open(PE_STICK, encoding="utf-8") as f:
        pe_lines = f.read().split("\n")
    # P6-752 (CI red on 807e2da, `stick`): P6-737 made `allowed` ask `antrenare_pe_stick::is_last` too, which reads
    # `super::coada_lista::LAST_MODEL`; both copied the same way.
    with open(COADA_LISTA, encoding="utf-8") as f:
        lm = re.search(r'^pub const LAST_MODEL: &str = ".*";$', f.read(), re.M)
    if not lm:
        die("LAST_MODEL nu se gaseste in coada_lista.rs")
    pe_stick = "mod antrenare_pe_stick {\n%s\n\n%s\n}\n\nmod coada_lista {\n%s\n}" % (
        top_fn(pe_lines, "steps"), top_fn(pe_lines, "is_last"), lm.group(0))
    # P6-554: and `super::antrenare_copiaza_pachet::is_name` (a package by its name).
    with open(PACHET, encoding="utf-8") as f:
        pachet = "mod antrenare_copiaza_pachet {\n%s\n}" % top_fn(f.read().split("\n"), "is_name")
    consts = [l for l in lines if re.match(r'^pub const [A-Z0-9_]+: &str = ".*";$', l)]
    # P6-426: and the checkpoint's limits (`--punct-513 M`); digits may be grouped with `_`.
    consts += [l for l in lines if re.match(r"^pub const TRAIN_513_(BATCH_MAX|STEPS_MIN|STEPS_MAX|STEPS_NO_CKPT_MAX|CKPT_MIN): usize = [\d_]+;$", l)]
    # P6-635 (R39-1, e25-revizie-os): and the ranges of the numbered words (`--garda-creste N` P6-633,
    # `--din-deoparte N` P6-634): every `pub const NAME: core::ops::RangeInclusive<u32|usize> = a..=b;`.
    consts += [l for l in lines if re.match(r"^pub const [A-Z0-9_]+: core::ops::RangeInclusive<(u32|usize)> = [\d_]+\.\.=[\d_]+;$", l)]
    options = [l for l in lines if l.startswith("const BOARD_OPTIONS: &[&str] = &[")]
    # P6-412 (C191-3): `--baza` = the base chain (`BASE_CHAIN`), spelled out by `expand_base`.
    base = [l for l in lines if l.startswith("const BASE_CHAIN: &[&str] = &[")]
    if len(options) != 1 or len(base) != 1 or not consts:
        die("lista optiunilor (BOARD_OPTIONS / BASE_CHAIN) sau constantele nu se gasesc in ciclu.rs")
    nefinit = nefinit_mod()
    m = re.search(r"pub fn i9_option\(v: &str\)[^{]*\{(.*?)\n\}", golden, re.S)
    names = re.findall(r'"([a-z0-9]+)" => Some', m.group(1)) if m else []
    if not names:
        die("numele I9 (gpu_golden::i9_option) nu se gasesc")
    parts = [
        "#![allow(dead_code)]",
        "extern crate alloc;",
        "use alloc::{format, string::String, vec::Vec};",
        "\n".join(consts),
        options[0],
        base[0],
        "fn i9_ok(x: &str) -> bool { [%s].contains(&x) }" % ", ".join('"%s"' % n for n in names),
        top_fn(lines, "board_command"),
        top_fn(lines, "board_command_form"),
        top_fn(lines, "expand_base"),
        top_fn(lines, "expand_defaults"),
        top_fn(lines, "board_refusal_hint"),
        arata,
        pe_stick,
        pachet,
        nefinit,
        re.sub(r"\bsuper::(arata|antrenare_pe_stick|antrenare_copiaza_pachet)::", r"\1::", top_fn(auto_lines, "allowed")),
        MAIN,
    ]
    return "\n\n".join(parts)


MAIN = r"""
fn main() {
    use std::io::BufRead;
    let mut refused = 0;
    for row in std::io::stdin().lock().lines() {
        let row = row.unwrap();
        if !row.starts_with("test-placa") {
            match allowed(&row) {
                Ok(()) => println!("PRIMIT\t{}\tlista alba a modului automat", row),
                Err(why) => {
                    refused += 1;
                    println!("REFUZAT\t{}\t{}", row, why);
                }
            }
            continue;
        }
        match board_command(&row) {
            Some(Ok(i9)) => println!("PRIMIT\t{}\t{}", row, i9),
            Some(Err(_)) => {
                refused += 1;
                let why = board_refusal_hint(&row).unwrap_or_else(|| String::from("forma gresita"));
                println!("REFUZAT\t{}\t{}", row, why);
            }
            None => {
                refused += 1;
                println!("REFUZAT\t{}\tnu incepe cu `test-placa`", row);
            }
        }
    }
    std::process::exit(if refused == 0 { 0 } else { 1 });
}
"""


def rows_from(path, newest_only):
    with open(path, encoding="utf-8") as f:
        text = f.read()
    if newest_only:
        # STATE.md: the newest session is the first `- ` item under `## Ultima sesiune`, up to the next one.
        h = text.find("\n## Ultima sesiune")
        start = text.find("\n- ", h) if h >= 0 else -1
        if start < 0:
            die("nu gasesc `## Ultima sesiune` in %s" % path)
        nxt = re.search(r"^(- |## )", text[start + 3 :], re.M)
        text = text[start : start + 3 + nxt.start()] if nxt else text[start:]
    rows = []
    for r in re.findall(r"`((?:test-placa|%s)[^`]*)`" % "|".join(OTHER_ROWS), text):
        # Abbreviated rows (`test-placa … --x`) are notes for people, not rows for the stick.
        if any(c in r for c in ("…", "...", "<", "[", "*")):
            continue
        r = " ".join(r.split())
        if r not in rows:
            rows.append(r)
    return rows


def main(argv):
    rows = []
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--din":
            if i + 1 >= len(argv):
                die("`--din` cere un fisier")
            newest = "--ultima-sesiune" in argv[i + 2 : i + 3]
            rows += rows_from(argv[i + 1], newest)
            i += 3 if newest else 2
        elif a in ("-h", "--help"):
            print(__doc__)
            return 0
        else:
            rows.append(" ".join(a.split()))
            i += 1
    rustc = os.environ.get("RUSTC", "rustc")
    with tempfile.TemporaryDirectory(prefix="verifica-rand-") as d:
        src = os.path.join(d, "rand.rs")
        exe = os.path.join(d, "rand")
        with open(src, "w", encoding="utf-8") as f:
            f.write(build_source())
        b = subprocess.run([rustc, "--edition", "2021", "-O", "-o", exe, src], capture_output=True, text=True)
        if b.returncode != 0:
            die("codul copiat din ciclu.rs nu se compileaza pe gazda:\n" + b.stderr[-3000:])
        # P6-542: only after the copy has built, so that a candidate without rows still shows a copy that no longer builds
        # (P6-537 broke it and only the CI of the next push would have said so).
        if not rows:
            print("verifica-rand: niciun rand `test-placa` / `test-unelte` de verificat")
            return 0
        r = subprocess.run([exe], input="\n".join(rows) + "\n", capture_output=True, text=True)
    if r.returncode not in (0, 1):
        die("programul de verificare a cazut:\n" + r.stderr[-2000:])
    for line in r.stdout.splitlines():
        verdict, row, detail = line.split("\t", 2)
        if verdict == "PRIMIT":
            print("PRIMIT   " + row)
        else:
            print("REFUZAT  " + row)
            print("         motiv: " + detail)
    ok = r.stdout.count("PRIMIT\t")
    print("verifica-rand: %d primite, %d refuzate (codul lui ciclu.rs)" % (ok, len(rows) - ok))
    return r.returncode


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
