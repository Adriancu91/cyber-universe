#!/usr/bin/env python3
"""The harness side of the `telecomanda-releu` scenario (P6-491, PLAN-OS 2.3 c): plays the relay on the lab laptop and
Adrian's phone. Started by tools/before-telecomanda-releu.sh; tools/after-telecomanda-releu.sh checks the log.
  telecomanda-releu-test.py <key file> <log file> <png file>
The relay: TLS 1.3 with the test certificate (tls/tests/data) on 127.0.0.1:18448 (the guest's 10.0.2.2:18448), the
form of docs/plans/P6-455.md section 2.3: GET /os/<sign> (P6-567) + Upgrade -> 101, then ASTEPT / ping / PERECHE, then only bytes.
The phone: tools/telecomanda-client.py on 127.0.0.1:12325, passed through to the OS once it is paired.
What the OS meets, one call after another: 409; a link cut while it waits; a phone with a wrong key; a whole session
(with a second viewer on the OS's own port, 12324 -> 2324, refused meanwhile); a relay that goes silent; a good link.
"""
import importlib.util
import os
import socket
import ssl
import sys
import threading
import time

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("telecomanda_client", os.path.join(HERE, "telecomanda-client.py"))
tc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tc)

DATA = os.path.join(HERE, "..", "tls", "tests", "data")
RELAY, PHONE, LOCAL = 18448, 12325, 12324
REQUEST = b"GET /os/semn-de-proba-0123456789 HTTP/1.1\r\nHost: test.cyber.local\r\nUpgrade: cyber-releu/1\r\nConnection: Upgrade\r\n\r\n"
OK = b"HTTP/1.1 101 Switching Protocols\r\nconnection: Upgrade\r\nupgrade: cyber-releu/1\r\n\r\n"


def listen(port):
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("127.0.0.1", port))
    s.listen(4)
    return s


class Os:
    """The OS at the relay."""

    def __init__(self, conn):
        self.conn, self.buf = conn, b""

    def line(self, wait):
        self.conn.settimeout(wait)
        while b"\n" not in self.buf:
            d = self.conn.recv(4096)
            if not d:
                return None
            self.buf += d
        out, self.buf = self.buf.split(b"\n", 1)
        return out

    def ended(self, wait):
        """True if the OS closes the link within `wait` seconds (anything it still says is dropped)."""
        self.conn.settimeout(wait)
        try:
            while self.conn.recv(4096):
                pass
            return True
        except (socket.timeout, TimeoutError):
            return False
        except OSError:
            return True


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

    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.load_cert_chain(os.path.join(DATA, "ec.pem"), os.path.join(DATA, "ec.key"))
    relay, phones = listen(RELAY), listen(PHONE)

    def next_os():
        """The OS's next call: the request read and checked. A call that ends in the TLS handshake (the wrong name of the
        scenario's first part) is only noted."""
        while True:
            raw, _ = relay.accept()
            raw.settimeout(20)
            try:
                conn = ctx.wrap_socket(raw, server_side=True)
                got = b""
                while b"\r\n\r\n" not in got:
                    d = conn.recv(4096)
                    if not d:
                        raise OSError("inchis inainte de cerere")
                    got += d
            except OSError as e:
                log.write(f"apel fara cerere: {type(e).__name__}\n")
                raw.close()
                continue
            check(got == REQUEST, f"cererea OS-ului ({got[:30]!r}, {len(got)} octeti)")
            return conn

    def waiting_os():
        conn = next_os()
        conn.sendall(OK + b"ASTEPT\n")
        return Os(conn)

    def pair(link):
        """Passes bytes between the next phone and the OS until either side closes. The phone is already knocking."""
        phone, _ = phones.accept()
        link.conn.settimeout(None)
        link.conn.sendall(b"PERECHE\n")

        def up():
            try:
                while d := phone.recv(65536):
                    link.conn.sendall(d)
            except OSError:
                pass
            try:
                link.conn.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

        t = threading.Thread(target=up, daemon=True)
        t.start()
        try:
            while d := link.conn.recv(65536):
                phone.sendall(d)
        except OSError:
            pass
        for s in (phone, link.conn):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            s.close()

    def attempt(port, k):
        try:
            return 0, tc.connect("127.0.0.1", port, k, 5), ""
        except tc.Refused as e:
            return e.code, None, str(e)

    # 1. Another OS holds the place.
    conn = next_os()
    t0 = time.monotonic()
    conn.sendall(b"HTTP/1.1 409 Conflict\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    conn.close()

    # 2. A link that works, then is cut while the OS waits. The head and the first line come in pieces.
    conn = next_os()
    after = time.monotonic() - t0
    check(4 <= after <= 12, f"dupa 409 OS-ul suna din nou dupa ~5 s ({after:.1f} s)")
    conn.sendall(OK[:40])
    time.sleep(0.3)
    conn.sendall(OK[40:] + b"AST")
    time.sleep(0.3)
    conn.sendall(b"EPT\nping\n")
    link = Os(conn)
    check(link.line(5) == b"pong", "OS-ul raspunde `pong` la `ping`")
    t0 = time.monotonic()
    conn.close()

    # 3. A phone with a wrong key.
    link = waiting_os()
    after = time.monotonic() - t0
    check(after <= 10, f"dupa o legatura taiata OS-ul e inapoi in cel mult 10 s ({after:.1f} s)")
    passer = threading.Thread(target=pair, args=(link,), daemon=True)
    passer.start()
    code, _, text = attempt(PHONE, b"cheie-gresita-prin-releu-123456")
    check(code == 2, f"cheia gresita prin releu e refuzata (cod {code}: {text})")
    passer.join(10)
    check(not passer.is_alive(), "dupa cheia gresita OS-ul inchide legatura")

    # 4. A whole session.
    link = waiting_os()
    passer = threading.Thread(target=pair, args=(link,), daemon=True)
    passer.start()
    code, ch, text = attempt(PHONE, key)
    check(code == 0, f"cheia buna acceptata prin releu (cod {code}: {text})")
    if code == 0:
        scr = tc.Screen()
        hello = tc.read_msg(ch)
        check(hello.startswith(b"TXT OK") and b"doar vedere" in hello, f"salutul: {hello[:60]!r}")
        first = tc.read_msg(ch, 60)
        number, tiles = scr.apply(first)
        full = -(-scr.w // tc.TILE) * -(-scr.h // tc.TILE)
        check(tiles == full and scr.w >= 640, f"primul cadru are tot ecranul ({tiles} din {full} placi, {scr.w}x{scr.h})")
        code, _, text = attempt(LOCAL, key)
        check(code == 3 and "o sesiune merge deja" in text, f"al doilea client, pe portul local, e refuzat (cod {code}: {text})")
        partial, end = [], time.time() + 20
        while time.time() < end and not partial:
            try:
                m = tc.read_msg(ch, 2)
            except (socket.timeout, TimeoutError):
                continue
            if m[:3] == b"CEC":
                number, tiles = scr.apply(m)
                if 0 < tiles < full:
                    partial.append(tiles)
        check(bool(partial), f"randurile noi au venit doar ca placi schimbate ({partial} din {full})")
        time.sleep(1)
        ch.sendall(b"verifica\n")
        same, end = None, time.time() + 30
        while time.time() < end and same is None:
            m = tc.read_msg(ch, 30)
            if m[:3] == b"CEC":
                scr.apply(m)
            elif m.startswith(b"HSH "):
                num, h = tc.struct.unpack("<IQ", m[4:16])
                same = scr.hash() == h
        check(bool(same), "copia prin releu = ecranul OS-ului")
        ch.sendall(b"control\n")
        end, refused = time.time() + 15, ""
        while time.time() < end and "parola unica e pe ecranul" not in refused:
            m = tc.read_msg(ch, 15)
            if m.startswith(b"TXT "):
                refused = m[4:].decode("utf-8", "replace")
        check("parola unica e pe ecranul" in refused, "controlul cere parola de pe ecran si prin releu")
        with open(png, "wb") as f:
            f.write(scr.png())
        ch.sendall(b"gata\n")
        ch.close()
    passer.join(10)
    check(not passer.is_alive(), "dupa `gata` legatura se inchide")

    # 5. The relay goes silent: the OS asks once (answered), asks again (not answered) and gives the link up.
    link = waiting_os()
    check(link.line(15) == b"ping", "la tacere OS-ul trimite `ping`")
    link.conn.sendall(b"pong\n")
    check(link.line(15) == b"ping", "dupa `pong` legatura ramane; la alta tacere, alt `ping`")
    check(link.ended(15), "fara `pong` OS-ul lasa legatura")
    link.conn.close()

    # 6. Back again, until the OS stops.
    link = waiting_os()
    log.write("RELEU: TOATE VERIFICARILE AU TRECUT\n" if not problems else f"RELEU: {len(problems)} verificari esuate\n")
    end = time.time() + 60
    while time.time() < end:
        try:
            word = link.line(30)
        except OSError:
            break
        if word is None:
            break
        if word == b"ping":
            link.conn.sendall(b"pong\n")
    log.close()


if __name__ == "__main__":
    main()
