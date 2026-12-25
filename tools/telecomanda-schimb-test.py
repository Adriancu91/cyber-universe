#!/usr/bin/env python3
"""The page's side of the scenario `telecomanda-schimb` (C-211, T4): copied text and files both ways (hub
`telecomanda/PROTOCOL.md` §10), through QEMU's port forward (127.0.0.1:12324 -> guest 2324). Written from the protocol,
apart from the OS's side; the OS's part of the test is `test_telecomanda_schimb` in kernel/src/main.rs.
  telecomanda-schimb-test.py <key file> <log file> <serial log>
"""
import base64
import hashlib
import importlib.util
import os
import random
import struct
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("telecomanda_cec3", os.path.join(HERE, "telecomanda-cec3-test.py"))
c3 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(c3)
tc = c3.tc
try:
    # The same cipher from a library, when there is one: a file through the plain Python one takes minutes.
    from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
    tc.rc.aead_seal = lambda key, nonce, aad, plain: ChaCha20Poly1305(key).encrypt(nonce, bytes(plain), aad)
    tc.rc.aead_open = lambda key, nonce, aad, data: ChaCha20Poly1305(key).decrypt(nonce, bytes(data), aad)
except ImportError:
    pass

NAME = "notițe ăîșț.bin"
TEXT = "Din pagină: ăîșțâ\n\tal doilea rând"
FROM_OS = "Din OS: ăîșțâ\nrândul 2"


def fnv(data):
    s = 0xCBF29CE484222325
    for b in data:
        s = (s ^ b) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return s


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
    seen = {"CEC3": 0, "COP ": 0}

    def send(row):
        ch.sendall(row.encode() + b"\n")

    def take(*want, wait=30.0):
        """The next message that starts with one of `want`; frames go to the copy and are confirmed. None = none came."""
        end = time.time() + wait
        while time.time() < end:
            try:
                m = tc.read_msg(ch, max(0.05, min(1.0, end - time.time())))
            except tc.socket.timeout:
                continue
            kind = m[:4].decode("latin1")
            if kind in seen:
                seen[kind] += 1
            if kind == "CEC3":
                scr.apply(m)
                send(f"primit {scr.number}")
            if m.startswith(tuple(w.encode() for w in want)):
                return m
        return None

    def says(m):
        return "nimic" if m is None else m.decode()

    def put(n, what, data, upto=None, total=None):
        """`pune` and the pieces, at most 16 not confirmed. `upto` = stops there, without `capat`."""
        send(f"pune {n} {what}")
        sure, at, end = -1, 0, len(data) if upto is None else upto
        while sure < end:
            while at < end and at - max(sure, 0) < 16 * 3000:
                piece = data[at:min(at + 3000, end)]
                send(f"b {n} {at} {base64.b64encode(piece).decode()}")
                at += len(piece)
            m = take(f"PRI {n} ", f"NUA {n} ")
            if m is None or m[:3] == b"NUA":
                return says(m)
            sure = int(m.split()[2])
        if upto is not None:
            return "la jumatate"
        send(f"capat {n} {fnv(data) if total is None else total:016x}")
        return says(take(f"GTA {n}", f"NUA {n} "))

    def get(n, what):
        """`ia`: (the bytes, or why not)."""
        send(f"ia {n} {what}")
        m = take(f"INC {n} ", f"NUA {n} ")
        if m is None or m[:3] == b"NUA":
            return says(m)
        size, data = int(m.split()[2]), b""
        while True:
            send(f"pana {n} {min(size, len(data) + 65536)}")
            room = min(size, len(data) + 65536)
            while len(data) < room:
                m = take("BUC ", f"NUA {n} ")
                if m is None or m[:3] == b"NUA":
                    return says(m)
                number, at = struct.unpack_from("<II", m, 4)
                if (number, at) != (n, len(data)) or len(m) > 12 + 4080 or at + len(m) - 12 > room:
                    return f"bucata gresita: {number} {at} {len(m)}"
                data += m[12:]
            if len(data) == size:
                m = take("SUM ")
                return data if says(m) == f"SUM {n} {fnv(data):016x}" else says(m)

    def control(time_):
        send("control")
        code = said("test: telecomanda: parola de test ", time_)[:8]
        send("parola " + code)
        check(take("MOD control") is not None, f"controlul, a {time_}-a oara")

    send("salut 1 cec3")
    check(take("SAL ") == c3.SAL, "raspunsul la salut")
    for row in ("lista", "ia 1 text", "pune 1 text 3"):
        send(row)
        check(says(take("TXT ")).startswith("TXT CONTROL REFUZAT"), f"fara control: `{row}` refuzat")
    control(1)

    # The folder: the file begun before the "power cut" is gone, the one that looks like a secret is not told or given.
    send("lista")
    check(take("LIS ") == b"LIS ", "dosarul: nici fisierul inceput, nici cel cu nume de cheie")
    check(get(1, "fisier parola-veche.txt") == "NUA 1 nu exista", "un nume care arata a cheie nu pleaca")
    # Copied text.
    check(put(2, f"text {len(TEXT.encode())}", TEXT.encode()) == "GTA 2", "un text pus in memoria de copiere")
    said("textul paginii e in memoria de copiere")
    check(seen["COP "] == 0, "niciun `COP ` pentru textul paginii")
    check(take("COP ", wait=20) == b"COP ", "`COP ` cand copiaza OS-ul")
    check(get(3, "text") == FROM_OS.encode(), "textul copiat in OS, la pagina")
    check(put(4, "text 65537", b"") == "NUA 4 prea mare, cel mult 65536", "un text peste 64 KiB: refuzat inainte sa plece")
    longest = ("ș" * 32768).encode()
    check(put(5, f"text {len(longest)}", longest) == "GTA 5", "un text de exact 64 KiB")
    check(get(6, "text") == longest, "textul de 64 KiB, inapoi intreg")
    # Files.
    data = random.Random(4).randbytes(600_000)
    frames, t0 = seen["CEC3"], time.time()
    m = put(7, f"fisier {len(data)} {NAME}", data)
    check(m == "GTA 7 " + NAME, f"un fisier de 600 000 de octeti: {m}")
    check(seen["CEC3"] > frames, f"cat vine fisierul ecranul merge mai departe ({seen['CEC3'] - frames} cadre in {time.time() - t0:.1f} s)")
    m = put(8, f"fisier 5 {NAME}", b"salut")
    second = "notițe ăîșț (2).bin"
    check(m == "GTA 8 " + second, f"acelasi nume: pus alaturi ({m})")
    send("lista")
    m = take("LIS ")
    check(m is not None and sorted(m[4:].decode().splitlines()) == sorted([f"600000 {NAME}", f"5 {second}"]), "dosarul: cele doua, cu marimile lor")
    frames, t0 = seen["CEC3"], time.time()
    back = get(9, "fisier " + NAME)
    same = isinstance(back, bytes) and hashlib.sha256(back).digest() == hashlib.sha256(data).digest()
    check(same, "luat inapoi: aceeasi suma SHA-256" if same else f"luat inapoi: {back[:80]!r}")
    check(seen["CEC3"] > frames, f"cat pleaca fisierul ecranul merge mai departe ({seen['CEC3'] - frames} cadre in {time.time() - t0:.1f} s)")
    check(get(10, "fisier " + second) == b"salut", "al doilea are continutul lui")
    # What must be refused.
    m = put(11, "fisier 5 stricat.txt", b"salut", total=1)
    check(m == "NUA 11 nu a ajuns intreg", f"o suma gresita: {m}")
    for n, name in ((12, "telefon.cheie"), (13, "../boot/x"), (14, ".ascuns")):
        m = put(n, f"fisier 5 {name}", b"salut")
        check(m.startswith(f"NUA {n} num"), f"`{name}`: {m}")
    send("pune 14 fisier 5 x.txt")
    check(says(take("TXT ")) == "TXT REFUZAT: rand gresit", "un numar care nu creste")
    # Half a file, then back to view only; and the same with the link broken.
    check(put(15, f"fisier {len(data)} jumatate.bin", data, upto=400_000) == "la jumatate", "un fisier la jumatate, apoi `vedere`")
    send("vedere")
    check(take("MOD vedere") is not None, "`vedere`")
    want = f"notițe ăîșț (2).bin | {NAME} | parola-veche.txt"
    m = said("telecomanda-schimb: in dosar: ", 1)
    check(m == want, f"dupa `vedere` nu ramane nimic inceput: {m}")
    control(2)
    check(put(16, f"fisier {len(data)} jumatate.bin", data, upto=400_000) == "la jumatate", "un fisier la jumatate, apoi legatura rupta")
    ch.close()
    m = said("telecomanda-schimb: in dosar: ", 2)
    check(m == want, f"dupa ruperea legaturii nu ramane nimic inceput: {m}")
    log.write("CLIENT: TOATE VERIFICARILE AU TRECUT\n" if not bad else f"CLIENT: {len(bad)} VERIFICARI ESUATE\n")


main()
