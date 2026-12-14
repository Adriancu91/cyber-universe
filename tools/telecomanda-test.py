#!/usr/bin/env python3
"""The harness side of the `telecomanda` scenario (P6-399, C-189 step 2): talks to the OS through QEMU's port forward
(127.0.0.1:12324 -> guest 2324) with tools/telecomanda-client.py and writes what it saw to a log (+ two PNG copies of
the screen). Started by tools/before-telecomanda.sh; tools/after-telecomanda.sh checks the log.
  telecomanda-test.py <key file> <log file> <png prefix> <serial log>
Step 4b: while the password is on the OS's screen no frame comes (`TXT ASCUNS`), `verifica` too is refused.
Step 4 (control): `control`, the one-time password (the test build also writes it on the serial port, which this
script reads; the real build shows it only on the OS's screen), keys, text and the mouse, then control taken away
while the board is busy.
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
    key_file, log_file, png, serial = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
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
        def txt(want, wait=30):
            """The next `TXT ` answer (frames meanwhile go to the copy of the screen)."""
            end = time.time() + wait
            while time.time() < end:
                try:
                    m = tc.read_msg(ch, 2)
                except tc.socket.timeout:
                    continue
                if m[:3] == b"CEC":
                    scr.apply(m)
                    frames_seen[0] += 1
                elif m.startswith(b"TXT "):
                    t = m[4:].decode("utf-8", "replace")
                    log.write(f"TXT {t}\n")
                    if want in t:
                        return t
            return ""

        frames_seen = [0]

        def send(line):
            ch.sendall(line.encode("utf-8") + b"\n")

        send("tasta Enter")
        check(txt("CONTROL REFUZAT") != "", "fara control tastele sunt refuzate")
        send("parola 12345678")
        check(txt("intai `control`") != "", "parola fara `control` refuzata")
        send("control")
        check(txt("parola unica e pe ecranul") != "", "`control` cere parola de pe ecran")
        # Step 4b: the password is on the OS's screen, so no frame may come now (it would carry the password).
        check(txt("ASCUNS: ecranul nu se trimite") != "", "ecranul ascuns cat parola e pe ecran")
        frames_seen[0] = 0
        send("verifica")
        check(txt("ASCUNS: verificarea") != "", "`verifica` refuzat cat parola e pe ecran")
        code = ""
        end = time.time() + 20
        while time.time() < end and not code:
            try:
                with open(serial, "r", errors="replace") as f:
                    for row in f:
                        if "test: telecomanda: parola de test " in row:
                            code = row.split("parola de test ", 1)[1].strip()[:8]
            except FileNotFoundError:
                pass
            time.sleep(0.3)
        check(len(code) == 8 and code.isdigit(), f"parola unica de 8 cifre ({code!r})")
        wrong = "".join(str((int(d) + 1) % 10) for d in code) if code else "00000000"
        send("parola " + wrong)
        check("2 incercari ramase" in txt("parola gresita"), "parola gresita refuzata (2 incercari ramase)")
        send("parola " + code[:4] + " " + code[4:])
        check(txt("CONTROL OK") != "", "parola buna: control pornit")
        check(frames_seen[0] == 0, f"niciun cadru cat parola era pe ecran ({frames_seen[0]})")
        check(txt("VAZUT") != "", "dupa parola ecranul se trimite din nou")
        # P6-460 (PLAN-OS 2.7): a file to the OS and back, checked byte for byte; keys and other folders refused.
        import base64, hashlib
        root = "/disk"
        blob = os.urandom(30000) + "text românesc ăîșțâ\n".encode("utf-8")
        sha = hashlib.sha256(blob).hexdigest()
        send(f"primeste proba-telefon.bin {len(blob)} {sha}")
        check(txt("ASTEPT") != "", "`primeste` asteapta bucatile")
        for i in range(0, len(blob), 9000):
            send("bucata " + base64.b64encode(blob[i:i + 9000]).decode())
        got = txt("PRIMIT", 60)
        check("SHA-256 verificat" in got, f"fisierul a ajuns pe OS, SHA-256 verificat ({got!r})")
        send(f"primeste stricat.bin 4 {'0' * 64}")
        txt("ASTEPT")
        send("bucata " + base64.b64encode(b"abcd").decode())
        check(txt("SHA-256 diferit") != "", "un fisier stricat pe drum nu se scrie")
        send(f"primeste telecomanda.cheie 4 {'0' * 64}")
        check(txt("arata a cheie") != "", "o cheie nu se primeste")
        send(f"trimite {root}/telecomanda.cheie")
        check(txt("se trimit doar fisiere din") != "", "cheia de pe disc nu pleaca")
        send(f"trimite {root}/primite/proba-telefon.bin")
        head, parts, done = None, {}, ""
        end = time.time() + 60
        while time.time() < end and not done:
            try:
                m = tc.read_msg(ch, 2)
            except tc.socket.timeout:
                continue
            if m[:3] == b"CEC":
                scr.apply(m)
            elif m.startswith(b"FIS "):
                size, = tc.struct.unpack("<Q", m[4:12])
                head = (size, m[12:44], m[44:].decode())
            elif m.startswith(b"FIB "):
                off, = tc.struct.unpack("<Q", m[4:12])
                parts[off] = m[12:]
            elif m.startswith(b"TXT "):
                t = m[4:].decode("utf-8", "replace")
                log.write(f"TXT {t}\n")
                if "TRIMIS" in t or "REFUZAT" in t:
                    done = t
        back = b"".join(parts[k] for k in sorted(parts))
        check(head is not None and head[0] == len(blob) and head[1] == hashlib.sha256(blob).digest() and back == blob,
              f"fisierul s-a intors identic ({len(back)} octeti, {done!r})")
        send("tasta Necunoscuta")
        check(txt("tasta necunoscuta") != "", "tasta necunoscuta refuzata")
        send("clic 10 10")
        check(txt("desktopul nu ruleaza") != "", "clicul fara desktop refuzat cu motivul")
        send("text salut de pe telefon ăîșțâ")
        send("tasta Enter")
        send("mouse 5 -3 1")
        check(txt("CONTROL OPRIT", 60) != "", "controlul oprit cand placa e ocupata")
        send("control")
        check("placa video" in txt("CONTROL REFUZAT"), "`control` refuzat cat placa e ocupata")
        time.sleep(5)
        verify("verificarea 3")
        ch.sendall(b"gata\n")
        ch.close()
    log.write("CLIENT: TOATE VERIFICARILE AU TRECUT\n" if not problems else f"CLIENT: {len(problems)} verificari esuate\n")
    log.close()


if __name__ == "__main__":
    main()
