#!/usr/bin/env python3
"""The harness side of the `telecomanda` scenario (P6-399, C-189 step 2): talks to the OS through QEMU's port forward
(127.0.0.1:12324 -> guest 2324) with tools/telecomanda-client.py and writes what it saw to a log (+ two PNG copies of
the screen). Started by tools/before-telecomanda.sh; tools/after-telecomanda.sh checks the log.
  telecomanda-test.py <key file> <log file> <png prefix>
"""
import importlib.util
import os
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("telecomanda_client", os.path.join(HERE, "telecomanda-client.py"))
tc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tc)

HOST, PORT = "127.0.0.1", 12324


def main():
    key_file, log_file, png = sys.argv[1], sys.argv[2], sys.argv[3]
    with open(key_file, "rb") as f:
        key = f.read().strip()
    log = open(log_file, "w", buffering=1)
    problems = []

    def check(ok, what):
        log.write(("OK      " if ok else "ESUAT   ") + what + "\n")
        if not ok:
            problems.append(what)

    def attempt(k, wait=0.0):
        try:
            return 0, tc.connect(HOST, PORT, k, wait), ""
        except tc.Refused as e:
            return e.code, None, str(e)

    for i in range(3):
        code, _, text = attempt(b"cheie-gresita-" + str(i).encode() * 8, wait=90 if i == 0 else 5)
        check(code == 2, f"cheie gresita {i + 1} refuzata (cod {code}: {text})")
    code, _, text = attempt(key, wait=5)
    check(code == 3 and "prea multe chei gresite" in text, f"pauza dupa 3 chei gresite (cod {code}: {text})")
    time.sleep(3.5)
    code, ch, text = attempt(key, wait=5)
    check(code == 0, f"cheia buna acceptata (cod {code}: {text})")
    if code == 0:
        scr = tc.Screen()
        hello = tc.read_msg(ch)
        check(hello.startswith(b"TXT OK") and b"doar vedere" in hello, f"salutul: {hello[:80]!r}")
        first = tc.read_msg(ch, 60)
        number, tiles = scr.apply(first)
        full = -(-scr.w // tc.TILE) * -(-scr.h // tc.TILE)
        log.write(f"primul cadru: {number}, {tiles} placi, ecran {scr.w}x{scr.h}, {len(first)} octeti "
                  f"(fara comprimare ar fi {scr.w * scr.h * 4} octeti)\n")
        check(tiles == full and scr.w >= 640 and scr.h >= 400, f"primul cadru are tot ecranul ({tiles} din {full} placi)")
        check(len(first) * 4 < scr.w * scr.h * 4, "primul cadru e comprimat (sub un sfert)")

        def verify(tag):
            ch.sendall(b"verifica\n")
            end = time.time() + 30
            while time.time() < end:
                m = tc.read_msg(ch, 30)
                if m[:3] == b"CEC":
                    scr.apply(m)
                elif m.startswith(b"HSH "):
                    num, h = tc.struct.unpack("<IQ", m[4:16])
                    mine = scr.hash()
                    check(mine == h, f"{tag}: copia = ecranul OS-ului la cadrul {num} ({mine:016x} / {h:016x})")
                    return
            check(False, f"{tag}: nu a venit raspunsul la verifica")

        verify("verificarea 1")
        with open(png + "-1.png", "wb") as f:
            f.write(scr.png())
        # The OS writes 5 lines on its screen ~1.5 s after the session opened: only the changed tiles must come.
        partial = []
        end = time.time() + 15
        while time.time() < end and not partial:
            try:
                m = tc.read_msg(ch, 2)
            except tc.socket.timeout:
                continue
            if m[:3] == b"CEC":
                number, tiles = scr.apply(m)
                log.write(f"cadrul {number}: {tiles} placi, {len(m)} octeti\n")
                if 0 < tiles < full:
                    partial.append(tiles)
        check(bool(partial), f"dupa randurile noi au venit doar placile schimbate ({partial} din {full})")
        time.sleep(1.0)
        verify("verificarea 2")
        with open(png + "-2.png", "wb") as f:
            f.write(scr.png())
        ch.sendall(b"gata\n")
        ch.close()
    log.write("CLIENT: TOATE VERIFICARILE AU TRECUT\n" if not problems else f"CLIENT: {len(problems)} verificari esuate\n")
    log.close()


if __name__ == "__main__":
    main()
