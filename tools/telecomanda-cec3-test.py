#!/usr/bin/env python3
"""The page's side of the scenario `telecomanda-cec3` (C-211, T1): the new frames of the remote screen, through QEMU's port
forward (127.0.0.1:12324 -> guest 2324). The reader of `CEC3` here is written from the protocol (hub
`telecomanda/PROTOCOL.md` §3), apart from the OS's encoder, so the two check each other.
  telecomanda-cec3-test.py <key file> <log file> <serial log>
Three sessions: an old page (no `salut`: `CEC2`, as always); a new one (`SAL`, `MOD`, whole and partial frames, `verifica`,
the brake, the budget, `cadru-intreg`, `viu`, hidden while the password is up, control); one with `doar-vedere`, which
then says nothing until the OS closes it.
"""
import importlib.util
import os
import struct
import sys
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("telecomanda_client", os.path.join(HERE, "telecomanda-client.py"))
tc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tc)

WHOLE, MORE = 1, 2
SAL = b"SAL 1 cec3 mouse,rotita,taste,text,copiere,fisiere"


class New(tc.Screen):
    """The copy of the screen kept from `CEC3` frames."""

    def __init__(self):
        super().__init__()
        self.number = None
        self.input = 0  # the last mouse / text row done before the picture

    def apply(self, b):
        """Returns (semne, mutari, placi). Raises ValueError on anything the protocol does not allow."""
        if b[:4] != b"CEC3":
            raise ValueError("nu e CEC3")
        number, self.input, w, h, marks, moves, tiles = struct.unpack_from("<IIHHBBH", b, 4)
        at = 20
        if marks & WHOLE:
            self.w, self.h, self.px = w, h, [0] * (w * h)
            if moves:
                raise ValueError("mutari intr-un cadru intreg")
        elif (w, h) != (self.w, self.h) or number != self.number + 1:
            raise ValueError(f"cadrul {number} dupa {self.number}, ecran {w}x{h}")
        self.number = number
        if moves > 16:
            raise ValueError("prea multe mutari")
        jobs = []
        for _ in range(moves):
            sx, sy, dx, dy, mw, mh = struct.unpack_from("<6H", b, at)
            at += 12
            if sx + mw > w or dx + mw > w or sy + mh > h or dy + mh > h:
                raise ValueError("mutare in afara ecranului")
            jobs.append((dx, dy, mw, [self.px[(sy + r) * w + sx:(sy + r) * w + sx + mw] for r in range(mh)]))
        for dx, dy, mw, rows in jobs:
            for r, row in enumerate(rows):
                self.px[(dy + r) * w + dx:(dy + r) * w + dx + mw] = row
        cols = -(-w // 64)
        for _ in range(tiles):
            index, kind = struct.unpack_from("<HB", b, at)
            at += 3
            x, y = index % cols * 64, index // cols * 64
            tw, th = min(64, w - x), min(64, h - y)
            if y >= h:
                raise ValueError("placa in afara ecranului")
            if kind & 0x80:
                px, py, pw, ph = b[at], b[at + 1], b[at + 2] + 1, b[at + 3] + 1
                at += 4
                if px + pw > tw or py + ph > th:
                    raise ValueError("dreptunghi in afara placii")
                x, y, tw, th = x + px, y + py, pw, ph
            pix, at = self.tile(kind & 0x7F, tw, th, b, at)
            for r in range(th):
                self.px[(y + r) * w + x:(y + r) * w + x + tw] = pix[r * tw:(r + 1) * tw]
        if at != len(b):
            raise ValueError("octeti in plus")
        return marks, moves, tiles

    @staticmethod
    def tile(kind, w, h, b, at):
        def color(i):
            return b[i] << 16 | b[i + 1] << 8 | b[i + 2]

        n = w * h
        if kind == 0:
            return [color(at)] * n, at + 3
        if kind == 3:
            return [color(at + 3 * i) for i in range(n)], at + 3 * n
        if kind == 1:
            count = b[at]
            if not 2 <= count <= 16:
                raise ValueError("paleta")
            colors = [color(at + 1 + 3 * i) for i in range(count)]
            at += 1 + 3 * count
            bits = 1 if count == 2 else 2 if count <= 4 else 4
            line = (w * bits + 7) // 8
            out = []
            for r in range(h):
                for i in range(w):
                    byte = b[at + r * line + i * bits // 8]
                    out.append(colors[byte >> (8 - bits - i * bits % 8) & (1 << bits) - 1])
            return out, at + line * h
        if kind != 2:
            raise ValueError("fel de placa necunoscut")
        out, table = [], [0] * 64
        while len(out) < n:
            t = b[at]
            at += 1
            left = out[-1] if out else 0
            if t < 0x40 or t == 0xC1:
                run = t + 1 if t < 0x40 else struct.unpack_from("<H", b, at)[0]
                at += 0 if t < 0x40 else 2
                out += [left] * run
            elif t < 0x80 or t == 0xC2:
                run = (t & 0x3F) + 1 if t < 0x80 else struct.unpack_from("<H", b, at)[0]
                at += 0 if t < 0x80 else 2
                if len(out) < w:
                    raise ValueError("copie de sus pe primul rand")
                for _ in range(run):
                    out.append(out[-w])
            elif t < 0xC0:
                out.append(table[t & 0x3F])
            elif t == 0xC0:
                c = color(at)
                at += 3
                table[(c * 0x9E3779B1 & 0xFFFFFFFF) >> 26] = c
                out.append(c)
            else:
                raise ValueError("jeton necunoscut")
        if len(out) != n:
            raise ValueError("jetoane peste marginea placii")
        return out, at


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

    def bye(ch):
        # P6-749: `gata`, then read until the OS closes the session. Closing at once left our frames unread, the host
        # answered with a reset, and the OS could see the send fail before it read `gata` ("clientul nu mai primeste",
        # CI run 53107955028, teste-19).
        ch.sendall(b"gata\n")
        t0 = time.time()
        try:
            while time.time() < t0 + 15:
                tc.read_msg(ch, 2.0)
        except (ConnectionError, OSError):
            pass
        ch.close()

    def connect(wait):
        ch = tc.connect("127.0.0.1", 12324, key, wait)
        check(tc.read_msg(ch).startswith(b"TXT OK"), "salutul OS-ului")
        return ch

    # 1. An old page: the first message is a whole CEC2, after the moment left for `salut`.
    ch = connect(90)
    m, old = tc.read_msg(ch, 60), tc.Screen()
    check(m[:4] == b"CEC2", f"pagina veche: primul mesaj {m[:4]!r}")
    old.apply(m)
    ch.sendall(b"viu 1\nverifica\n")
    refused = same = False
    while not same:
        m = tc.read_msg(ch, 30)
        if m[:4] == b"CEC2":
            old.apply(m)
        elif m.startswith(b"HSH "):
            same = struct.unpack("<Q", m[8:16])[0] == old.hash()
            break
        elif m.startswith(b"TXT REFUZAT: cerere necunoscuta"):
            refused = True
    check(refused, "pagina veche: randurile noi raman necunoscute")
    check(same, "pagina veche: copia = ecranul OS-ului")
    first_old = len(old.px)
    bye(ch)

    # 2. A new page.
    ch = connect(20)
    ch.sendall(b"salut 1 cec3\n")
    scr = New()
    state = {"greeted": False, "confirm": True, "marks": [], "bytes": []}

    def take(want, wait=30.0):
        """Messages until one that starts with `want`; frames meanwhile go to the copy and are confirmed. None = none came."""
        end = time.time() + wait
        while time.time() < end:
            try:
                m = tc.read_msg(ch, max(0.05, min(1.0, end - time.time())))
            except tc.socket.timeout:
                continue
            if m[:4] == b"CEC2" and state["greeted"]:
                check(False, "CEC2 dupa raspunsul la `salut`")
            if m[:4] == b"CEC3":
                marks, moves, tiles = scr.apply(m)
                state["marks"].append(marks)
                state["bytes"].append(len(m))
                log.write(f"cadrul {scr.number}: semne {marks}, {moves} mutari, {tiles} placi, {len(m)} octeti\n")
                if state["confirm"]:
                    ch.sendall(b"primit %d\n" % scr.number)
            if m.startswith(want):
                return m
        return None

    def same(tag):
        """The copy is the OS's one after the frame the answer names."""
        ch.sendall(b"verifica\n")
        m = take(b"HSH ")
        number, h = struct.unpack("<IQ", m[4:16]) if m else (0, 0)
        check(m is not None and number == scr.number and h == scr.hash(), f"{tag}: copia = ecranul OS-ului dupa cadrul {number}")

    # On a loaded machine `salut` may reach the OS after the second it waits for it: then one old frame comes first.
    m = take(b"SAL ")
    state["greeted"] = True
    check(m == SAL, f"raspunsul la salut: {m!r}")
    m = take(b"")
    check(m == b"MOD vedere", f"modul de la inceput: {m!r}")
    take(b"CEC3")
    check(state["marks"][:1] == [WHOLE] and len(scr.px) == first_old, f"primul CEC3 e intreg ({scr.w}x{scr.h}, {state['bytes'][:1]} octeti)")
    same("dupa primul cadru")
    # The OS writes on its screen all the time: only what changed comes.
    for _ in range(4):
        take(b"CEC3")
    check(not any(k & WHOLE for k in state["marks"][1:]) and max(state["bytes"][1:]) < state["bytes"][0], "cadrele urmatoare au doar ce s-a schimbat")
    same("dupa cadrele mici")
    # The brake: nothing confirmed = at most two frames on their way, whatever changes on the screen.
    take(b"\0", 1.0)
    state["confirm"], before = False, len(state["marks"])
    take(b"\0", 6.0)
    check(len(state["marks"]) - before == 2, f"fara `primit`: {len(state['marks']) - before} cadre in 6 s (asteptat 2)")
    state["confirm"] = True
    ch.sendall(b"primit %d\n" % scr.number)
    check(take(b"CEC3", 10) is not None, "dupa `primit` cadrele vin din nou")
    ch.sendall(b"viu 7\n")
    check(take(b"VIU ") == b"VIU 7", "semnul de viata")
    # The budget: a whole screen in pieces of about 1 KiB; the sum is right in the middle too.
    ch.sendall(b"ritm 15 1024\ncadru-intreg\n")
    state["marks"].clear(), state["bytes"].clear()
    while not (state["marks"] and state["marks"][0] & WHOLE):
        state["marks"].clear(), state["bytes"].clear()
        if take(b"CEC3") is None:
            break
    check(bool(state["marks"]) and state["marks"][0] == WHOLE | MORE, f"cadrul intreg taiat de buget: semne {state['marks'][:1]}")
    same("in mijlocul unui ecran taiat")
    check(max(state["bytes"]) <= 1024 + 12295, f"cel mult o placa peste buget ({max(state['bytes'])} octeti)")
    ch.sendall(b"ritm 15 65536\n")
    # While the one-time password is on the OS's screen nothing of the screen leaves.
    ch.sendall(b"control\n")
    check(take(b"MOD ") == b"MOD ascuns", "parola pe ecran: MOD ascuns")
    count = len(state["marks"])
    take(b"\0", 3.0)
    check(len(state["marks"]) == count, "niciun cadru cat parola e pe ecran")
    code, end = "", time.time() + 20
    while time.time() < end and not code:
        with open(serial, errors="replace") as f:
            for row in f:
                if "test: telecomanda: parola de test " in row:
                    code = row.split("parola de test ", 1)[1].strip()[:8]
        time.sleep(0.3)
    ch.sendall(b"parola " + code.encode() + b"\n")
    check(take(b"MOD ") == b"MOD control", "parola buna: MOD control")
    ch.sendall(b"vedere\n")
    check(take(b"MOD ") == b"MOD vedere", "`vedere`: MOD vedere")
    same("dupa control")
    bye(ch)

    # 3. Look only: control refused before the OS shows any password; then silence, and the OS closes the session.
    ch, scr = connect(20), New()
    state["greeted"] = False
    ch.sendall(b"salut 1 cec3 doar-vedere\n")
    check(take(b"SAL ") == SAL, "doar-vedere: raspunsul la salut")
    state["greeted"] = True
    ch.sendall(b"salut 1 cec3\ncontrol\n")
    m = take(b"TXT ")
    check(m is not None and b"doar pentru privit" in m, f"doar-vedere: control refuzat, si dupa inca un salut ({m!r})")
    state["confirm"], t0, closed = False, time.time(), False
    try:
        while time.time() < t0 + 60:
            take(b"\0", 1.0)
    except (ConnectionError, OSError):
        closed = True
    check(closed and time.time() - t0 > 20, f"tacere: OS-ul inchide sesiunea dupa {time.time() - t0:.0f} s")
    log.write("CLIENT: TOATE VERIFICARILE AU TRECUT\n" if not bad else f"CLIENT: {len(bad)} VERIFICARI ESUATE\n")


if __name__ == "__main__":
    main()
