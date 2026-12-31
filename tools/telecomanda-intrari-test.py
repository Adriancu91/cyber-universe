#!/usr/bin/env python3
"""The page's side of the scenario `telecomanda-intrari` (C-211, T2): the mouse, key and text rows of the remote screen (hub
`telecomanda/PROTOCOL.md` §4) on two real windows of the OS, through QEMU's port forward (127.0.0.1:12324 -> guest 2324).
The OS's side (`test_telecomanda_intrari` in kernel/src/main.rs) checks what reached the windows; here: the answers, and the
number of the last row in the frames.
  telecomanda-intrari-test.py <key file> <log file> <serial log>
"""
import importlib.util
import os
import struct
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("telecomanda_cec3", os.path.join(HERE, "telecomanda-cec3-test.py"))
c3 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(c3)
tc = c3.tc


def main():
    key_file, log_file, serial = sys.argv[1:4]
    with open(key_file, "rb") as f:
        key = f.read().strip()
    log = open(log_file, "w", buffering=1)
    bad = []

    def check(ok, what):
        log.write(("OK      " if ok else "ESUAT   ") + what + "\n")
        if not ok:
            bad.append(what)

    def said(mark, count=1, wait=60):
        """What follows `mark` on the serial log, the `count`-th time it is there."""
        end = time.time() + wait
        while time.time() < end:
            with open(serial, errors="replace") as f:
                found = [row.split(mark, 1)[1].strip() for row in f if mark in row and row.endswith("\n")]
            if len(found) >= count:
                return found[count - 1]
            time.sleep(0.2)
        check(False, f"pe portul serial lipseste: {mark} ({count})")
        return ""

    ch = tc.connect("127.0.0.1", 12324, key, 90)
    check(tc.read_msg(ch).startswith(b"TXT OK"), "salutul OS-ului")
    scr = c3.New()
    moves = []  # how many moves each frame had

    def take(want, wait=30.0):
        """Messages until one that starts with `want` (or for which it is true); frames go to the copy and are confirmed."""
        end = time.time() + wait
        while time.time() < end:
            try:
                m = tc.read_msg(ch, max(0.05, min(1.0, end - time.time())))
            except tc.socket.timeout:
                continue
            if m[:4] == b"CEC3":
                moves.append(scr.apply(m)[1])
                ch.sendall(b"primit %d\n" % scr.number)
            if want(m) if callable(want) else m.startswith(want):
                return m
        return None

    n = 0

    def rows(*what):
        """Rows sent together, numbered: ("m", x, y, buttons), ("k", 1 or 0, code, modifiers), ("t", text), ("sus",)."""
        nonlocal n
        out = ""
        for kind, *rest in what:
            n += 1
            out += " ".join([kind, str(n), *map(str, rest)]) + "\n"
        ch.sendall(out.encode())

    def control(time_):
        ch.sendall(b"control\n")
        code = said("test: telecomanda: parola de test ", time_)[:8]
        ch.sendall(b"parola " + code.encode() + b"\n")
        check(take(b"MOD control") is not None, f"controlul, a {time_}-a oara")

    # Before `salut` the rows are unknown, as on an old OS; before the control they are refused and change nothing.
    ch.sendall(b"m 1 5 5 1\n")
    check(take(b"TXT REFUZAT: cerere necunoscuta") is not None, "fara `salut`: rand necunoscut")
    ch.sendall(b"salut 1 cec3\n")
    check(take(b"SAL ") == c3.SAL, "raspunsul la salut")
    ax, ay, bx, by = map(int, said("test: telecomanda-intrari: ferestrele ").split()[:4])
    ch.sendall(f"m 1 {ax + 50} {ay + 50} 1\nt 2 x\nk 3 1 KeyA 0\nsus 4\nr 5 {bx + 50} {by + 50} 0 120\n".encode())
    for row in ("m", "t", "k", "sus", "r"):
        check(take(b"TXT ") == "TXT CONTROL REFUZAT: intai `control` si `parola <cod>` (acum doar vedere)".encode(), f"fara control: `{row}` refuzat")
    control(1)

    # 1. Twenty moves over the whole screen, then a click on A.
    path = [("m", (i * 397) % 1280, (i * 211) % 800, 0) for i in range(20)]
    rows(*path, ("m", ax + 5, ay + 5, 1), ("m", ax + 5, ay + 5, 0))
    said("clicul a cazut pe pixelul cerut")
    want = n
    check(take(lambda m: scr.input == want) is not None, f"cadrul spune ultimul rand facut ({scr.input}, asteptat {want})")
    # Rows that must change nothing.
    for row, answer in ((f"m {n} 1 1 0", "rand gresit"), (f"m {n + 1} 1 1", "rand gresit"), (f"m {n + 1} 1 1 8", "rand gresit"),
                        (f"r {n + 1} 1 1 120", "rand gresit"), (f"r {n + 1} 1 1 0 40000", "rand gresit")):
        ch.sendall(row.encode() + b"\n")
        m = take(b"TXT ") or b""
        check(m.decode().startswith("TXT REFUZAT: " + answer), f"`{row}`: {m.decode()!r}")

    # The keys the OS has, as from its own keyboard; one it does not have is told once (`NUT `: not when it repeats, not when
    # it goes up), and nothing is written.
    k = lambda code, mod=0: [("k", 1, code, mod), ("k", 0, code, mod)]
    rows(("k", 1, "ShiftLeft", 1), *k("KeyA", 1), *k("Digit2", 1), ("k", 0, "ShiftLeft", 0), *k("KeyA"), *k("ArrowLeft"), *k("NumpadEnter"),
         ("k", 1, "ControlLeft", 2), *k("KeyC", 2), ("k", 0, "ControlLeft", 0), ("k", 1, "KeyZ", 0), ("k", 1, "KeyZ", 0), ("k", 0, "KeyZ", 0))
    for code, mod in (("PageUp", 0), ("KeyF", 4), ("Digit1", 2)):
        rows(("k", 1, code, mod), ("k", 1, code, mod), ("k", 0, code, mod))
        m = take((b"NUT ", b"TXT ")) or b""
        check(m.decode() == f"NUT {n - 2} {code} {mod}", f"`{code}` {mod}: {m.decode()!r}")
    m = take((b"NUT ", b"TXT "), 1.5)
    check(m is None, f"nimic in plus dupa cele trei taste: {m!r}")
    # The wheel: two steps up over B, which is behind; then a step down over A in three parts, as from a touchpad.
    rows(("r", bx + 295, by + 195, 0, -240), *[("r", ax + 5, ay + 5, 0, 50)] * 3)
    said("rotita a ajuns la fereastra de sub mouse")
    # 2. A text for A, a step of the wheel up over it (what is left from the other way does not count) and at once a click on B.
    rows(("t", "Bună, ăîșț  1"), ("r", ax + 5, ay + 5, 0, -120), ("m", bx + 295, by + 195, 1), ("m", bx + 295, by + 195, 0))
    said("fiecare la fereastra lui")
    # 3. B dragged by its title, left there; the mouse goes on.
    x, y = bx + 50, by - 10
    rows(("m", x, y, 1), *[("m", x + 123 * i // 15, y + 77 * i // 15, 1) for i in range(1, 16)], ("m", x + 123, y + 77, 0), ("m", x + 200, y + 200, 0), ("t", "3"))
    said("e unde a fost lasata")
    # The window went down and to the right: the frame says so, instead of drawing it again (text scrolled up or down the
    # encoder finds by itself; this it cannot).
    moves.clear()
    check(take(lambda m: any(moves)) is not None, f"fereastra trasa vine ca o mutare ({moves})")
    ch.sendall(b"verifica\n")
    m = take(b"HSH ")
    check(m is not None and struct.unpack("<IQ", m[4:16]) == (scr.number, scr.hash()), "dupa mutare: copia = ecranul OS-ului")
    # 4. The page loses its window while it holds the button.
    x, y = x + 123, y + 77
    rows(("m", x, y, 1), ("m", x + 10, y, 1), ("sus",), ("m", x + 90, y + 90, 0), ("t", "4"))
    said("`sus` a ridicat butonul")
    # 5. Back to view only while the button is held.
    x += 10
    rows(("m", x, y, 1), ("m", x + 10, y, 1))
    ch.sendall(b"vedere\n")
    check(take(b"MOD vedere") is not None, "`vedere` cu butonul tinut")
    said("vedere: nimic nu a ramas apasat")
    # 6. The link breaks while the button is held.
    control(2)
    x += 10
    rows(("m", x, y, 1), ("m", x + 10, y, 1))
    want = n
    check(take(lambda m: scr.input == want) is not None, "ultimul rand dinaintea ruperii, facut")
    ch.close()
    said("legatura rupta: nimic nu a ramas apasat")
    log.write("CLIENT: TOATE VERIFICARILE AU TRECUT\n" if not bad else f"CLIENT: {len(bad)} VERIFICARI ESUATE\n")


main()
