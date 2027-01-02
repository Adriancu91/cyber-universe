#!/usr/bin/env python3
"""The harness side of the `punte` scenario (P6-560, C-202 step b): plays the relay on the lab laptop and claude.ai.
Started by tools/before-punte.sh; tools/after-punte.sh checks the log.   punte-test.py <key file> <log file> [--tine <s>]
With --tine (P6-562, the `punte-tine` scenario): one good link only, held for <s> seconds with read calls every two seconds,
one write and one copy, as the lab's relay and claude.ai would; then the OS must close by itself.
With --fapta <tool> (P6-578, the `punte-reporneste` / `punte-opreste` scenarios): the refusals of `reporneste` and
`opreste-calculatorul`, then one good request of <tool>; the OS must answer, close the link and restart / switch off.
TLS 1.3 with the test certificate (tls/tests/data) on 127.0.0.1:18449 (the guest's 10.0.2.2:18449); the link's form is the one in
punte/src/legatura.rs, written here a second time from its description.
What the OS meets, one call after another: 409; a relay with another key; a relay that refuses the OS's proof; a whole good link
(every tool, every refusal, a request too large at the end); a good link that goes silent; three relays with another key, after
which the OS must not call again by itself.
"""
import hashlib
import hmac
import json
import os
import secrets
import socket
import ssl
import sys
import time

DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tls", "tests", "data")
PORT = 18449
REQUEST = b"GET /punte HTTP/1.1\r\nHost: test.cyber.local\r\nUpgrade: cyber-punte/1\r\nConnection: Upgrade\r\n\r\n"
OK = b"HTTP/1.1 101 Switching Protocols\r\nconnection: Upgrade\r\nupgrade: cyber-punte/1\r\n\r\n"
NEW, OLD = "2026-07-28", "2025-11-25"
TOOLS = ["stare", "placa", "listeaza", "citeste", "scrie", "copiaza", "lista-verifica", "reporneste", "opreste-calculatorul", "lista-porneste", "coada-opreste", "opreste-urgent", "actualizeaza", "coada-porneste"]


def main():
    with open(sys.argv[1], "rb") as f:
        key = f.read().strip()
    hold = int(sys.argv[4]) if len(sys.argv) > 4 and sys.argv[3] == "--tine" else None
    deed = sys.argv[4] if len(sys.argv) > 4 and sys.argv[3] == "--fapta" else None
    listed = len(sys.argv) > 3 and sys.argv[3] == "--lista"
    opened = len(sys.argv) > 3 and sys.argv[3] == "--deschisa"
    log = open(sys.argv[2], "w", buffering=1)
    problems = []

    def check(ok, what):
        log.write(("OK      " if ok else "ESUAT   ") + what + "\n")
        if not ok:
            problems.append(what)

    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.load_cert_chain(os.path.join(DATA, "ec.pem"), os.path.join(DATA, "ec.key"))
    relay = socket.socket()
    relay.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    relay.bind(("127.0.0.1", PORT))
    relay.listen(4)

    class Os:
        def __init__(self):
            raw, _ = relay.accept()
            raw.settimeout(20)
            self.conn, self.buf, self.number = ctx.wrap_socket(raw, server_side=True), b"", 0
            got = b""
            while b"\r\n\r\n" not in got:
                got += self.conn.recv(4096)
            check(got == REQUEST, f"cererea OS-ului ({len(got)} octeti)")

        def line(self, wait=20):
            self.conn.settimeout(wait)
            while b"\n" not in self.buf:
                d = self.conn.recv(65536)
                if not d:
                    return None
                self.buf += d
            out, self.buf = self.buf.split(b"\n", 1)
            return out

        def ended(self, wait):
            self.conn.settimeout(wait)
            try:
                while self.conn.recv(65536):
                    pass
                return True
            except (socket.timeout, TimeoutError):
                return False
            except OSError:
                return True

        def prove(self, relay_key, pieces=False):
            """Both proofs; True if the OS's is good for `key`."""
            mine = secrets.token_bytes(32)
            first = OK + b"ASTEPT " + mine.hex().encode() + b"\n"
            if pieces:
                for i in range(0, len(first), 37):
                    self.conn.sendall(first[i:i + 37])
                    time.sleep(0.02)
            else:
                self.conn.sendall(first)
            word, theirs, proof = self.line().split(b" ")
            theirs = bytes.fromhex(theirs.decode())
            good = hmac.new(key, b"cyber-punte/1 os\0" + mine + theirs, hashlib.sha256).hexdigest().encode()
            answer = hmac.new(relay_key, b"cyber-punte/1 releu\0" + mine + theirs, hashlib.sha256).hexdigest().encode()
            if relay_key is not None:
                self.conn.sendall(b"RELEU " + answer + b"\n")
            return word == b"OS" and proof == good

        def http(self, body, headers=(), method="POST"):
            """One request through the link -> (status, body)."""
            self.number += 1
            if not isinstance(body, bytes):
                body = json.dumps(body).encode()
            head = "".join(f"{l}\n" for l in (method, "Content-Type: application/json", *headers)).encode()
            self.conn.sendall(b"CERERE %d %d %d\n" % (self.number, len(head), len(body)) + head + body)
            words = self.line(30).split(b" ")
            while words[0] == b"ping":  # said while we were silent, before this request reached the OS
                self.conn.sendall(b"pong\n")
                words = self.line(30).split(b" ")
            assert words[0] == b"RASPUNS" and int(words[1]) == self.number, words
            n = int(words[3])
            while len(self.buf) < n:
                self.buf += self.conn.recv(65536)
            out, self.buf = self.buf[:n], self.buf[n:]
            return int(words[2]), out

        def tool(self, name, **arguments):
            """-> (is an error, the texts)."""
            status, body = self.http({"jsonrpc": "2.0", "id": self.number, "method": "tools/call", "params": {"name": name, "arguments": arguments}},
                                     [f"MCP-Protocol-Version: {OLD}"])
            r = json.loads(body)["result"]
            assert status == 200, status
            return r["isError"], [c["text"] for c in r["content"]]

    if hold is not None:
        held(Os, key, hold, check, log, problems)
        return
    if deed is not None:
        power(Os, key, deed, check, log, problems)
        return
    if listed:
        during_list(Os, key, check, log, problems)
        return
    if opened:
        list_open(Os, key, check, log, problems)
        return

    # 1. Another OS holds the place.
    link = Os()
    link.conn.sendall(b"HTTP/1.1 409 Conflict\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
    link.conn.close()

    # 2. A relay that does not know the key. Nothing it asks before the proofs is answered either (the OS closes).
    link = Os()
    check(link.prove(b"alta-cheie-" + key), "dovada OS-ului e buna")
    check(link.ended(10), "cu alta cheie la releu, OS-ul inchide")

    # 3. A relay that refuses the OS's proof.
    link = Os()
    mine = secrets.token_bytes(32)
    link.conn.sendall(OK + b"ASTEPT " + mine.hex().encode() + b"\n")
    link.line()
    link.conn.sendall(b"CHEIE\n")
    check(link.ended(10), "dupa CHEIE, OS-ul inchide")

    # 4. The good link.
    link = Os()
    check(link.prove(key, pieces=True), "dovada OS-ului e buna (raspunsul releului in bucati)")
    link.conn.sendall(b"ping\n")
    check(link.line() == b"pong", "OS-ul raspunde `pong` la `ping`")
    status, body = link.http({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": OLD, "capabilities": {}, "clientInfo": {"name": "proba", "version": "1"}}})
    check(status == 200 and json.loads(body)["result"]["protocolVersion"] == OLD, "initialize (2025-11-25)")
    status, body = link.http({"jsonrpc": "2.0", "method": "notifications/initialized"}, [f"MCP-Protocol-Version: {OLD}"])
    check((status, body) == (202, b""), "o instiintare primeste 202, fara continut")
    meta = {"io.modelcontextprotocol/protocolVersion": NEW, "io.modelcontextprotocol/clientCapabilities": {}}
    status, body = link.http({"jsonrpc": "2.0", "id": "a", "method": "tools/list", "params": {"_meta": meta}}, [f"MCP-Protocol-Version: {NEW}", "Mcp-Method: tools/list"])
    names = [t["name"] for t in json.loads(body)["result"]["tools"]]
    check(status == 200 and names == TOOLS, f"tools/list (2026-07-28): {names}")
    hints = {t["name"]: t["annotations"]["destructiveHint"] for t in json.loads(body)["result"]["tools"]}
    check([n for n, d in hints.items() if d] == ["reporneste", "opreste-calculatorul", "lista-porneste", "opreste-urgent", "actualizeaza"], f"destructiveHint: {hints}")
    status, body = link.http({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}, [f"MCP-Protocol-Version: {OLD}", "Mcp-Method: tools/list"])
    check(status == 200 and len(json.loads(body)["result"]["tools"]) == len(TOOLS), "tools/list (2025-11-25, cu Mcp-Method)")
    status, body = link.http(b"", method="GET")
    check((status, body) == (405, b""), "GET = 405")
    status, _ = link.http(b"{}", ["Origin: https://alt.exemplu"])
    check(status == 403, "o pagina straina (Origin) = 403")
    status, _ = link.http(b"{}", ["Antet gresit : x"])
    check(status == 400, "un antet gresit = 400")

    bad, t = link.tool("stare")
    check(not bad and "versiunea" in t[0] and "placa video: libera" in t[0] and "/disk:" in t[0], f"stare: {t[0]!r}")
    # P6-583 (C-206 p. 5): QEMU has no NVIDIA card: LIPSESTE, never a measured value; the processor's sensors are not seen either.
    bad, t = link.tool("placa")
    check(not bad and t[0].startswith("placa video: LIPSESTE") and "MASURAT" not in t[0] and "temperatura procesorului: necitita" in t[0], f"placa: {t[0]!r}")
    bad, t = link.tool("citeste", cale="/usb/hub/permite-punte-lista")
    check(bad and t == ["nu exista"], f"citeste o cheie a lui Adrian din /usb/hub: {t}")
    bad, t = link.tool("listeaza", cale="/disk/raport")
    check(not bad and "proba.txt" in t[0] and "punte.txt" in t[0] and "github" not in t[0], f"listeaza: raportul se vede, tokenul nu: {t[0]!r}")
    bad, t = link.tool("citeste", cale="/disk/raport/proba.txt")
    check(not bad and t[1] == "Raport de prob\u0103: totul bine.\n", f"citeste: textul intreg ({t[0]})")
    for path in ("/disk/raport/github.token", "/disk/in-afara.txt", "/disk/punte.cheie", "/disk/raport/../punte.cheie", "/disk/telecomanda.releu", "/etc/certs"):
        bad, t = link.tool("citeste", cale=path)
        check(bad and t == ["nu exista"], f"citeste {path}: {t}")
    text = "# nota de la Claude: \u0103\u0219\u021b \u2713\n" + "un rand destul de lung, scris de mai multe ori\n" * 3000
    bad, t = link.tool("scrie", cale="/disk/punte/nota.txt", text=text)
    check(not bad and json.loads(t[0])["sha256"] == hashlib.sha256(text.encode()).hexdigest(), f"scrie {len(text.encode())} octeti, SHA-256 la fel")
    bad, t = link.tool("scrie", cale="/disk/punte/nota.txt", text="altceva")
    check(bad and "exista deja" in t[0], f"a doua scriere peste acelasi fisier: {t}")
    bad, t = link.tool("scrie", cale="/disk/raport/nou.txt", text="x")
    check(bad and t == ["nu exista"], f"scrie in afara dosarului ei: {t}")
    # P6-591: `copiaza` answers at once (`in_lucru`) and copies on its own; its end shows in `stare`, then the copy reads back the same.
    raport = "Raport de prob\u0103: totul bine.\n".encode()
    bad, t = link.tool("copiaza", din="/disk/raport/proba.txt", **{"in": "/disk/punte/copie.txt"})
    check(not bad and json.loads(t[0])["octeti"] == len(raport) and "copia a inceput" in json.loads(t[0])["in_lucru"], f"copiaza raspunde imediat: {t}")
    for _ in range(40):
        bad, t = link.tool("stare")
        if "copie prin punte: nu e niciuna in lucru; ultima: copiaza" in t[0]:
            break
        time.sleep(0.25)
    last = next((l for l in t[0].splitlines() if l.startswith("copie prin punte:")), "")
    check(f"gata, {len(raport)} octeti, sha256 {hashlib.sha256(raport).hexdigest()[:16]}" in last, f"copiaza: capatul in stare: {last!r}")
    bad, t = link.tool("citeste", cale="/disk/punte/copie.txt")
    check(not bad and t[1].encode() == raport, f"copiaza: copia recitita e la fel ({t[0]})")
    bad, t = link.tool("copiaza", din="/disk/raport/proba.txt", **{"in": "/disk/punte/copie.txt"})
    check(bad and "exista deja" in t[0], f"copiaza peste o copie: {t}")
    back, at = b"", 0
    while at is not None:
        bad, t = link.tool("citeste", cale="/disk/punte/nota.txt", de_la=at)
        back += t[1].encode()
        at = json.loads(t[0])["urmatorul"]
    check(back == text.encode(), "nota citita inapoi, in bucati, e la fel")
    bad, t = link.tool("lista-verifica", text="ceas 60\nhw\nreboot\ntest-placa --baza --lot-513 6 --pasi-513 72819 --punct-513 2000\ntest-placa --nu-exista\nlive 5\n")
    rows = t[0].splitlines()
    check(not bad and [r.split()[0] for r in rows[2:]] == ["PRIMIT", "PRIMIT", "REFUZAT", "REFUZAT", "REFUZAT", "REFUZAT"] and "ore-max" in rows[5] and len(t[0]) < 3000, f"lista-verifica: {t[0]!r}")
    bad, t = link.tool("lista-verifica", text="ore-max 5\ntest-placa --baza --lot-513 6 --pasi-513 72819 --punct-513 2000")
    check(not bad and "2 primite, 0 refuzate" in t[0], f"lista-verifica cu ore-max: {t[0]!r}")
    # P6-578: what is refused before anything is asked of the machine (a good one is the `punte-reporneste` scenario).
    for args, why in [({"unde": "bios"}, "unde: os sau windows"), ({"minute": 30}, "minute merge doar cu unde=windows"),
                      ({"unde": "windows", "minute": 5}, "minute: intre 10 si 960")]:
        bad, t = link.tool("reporneste", **args)
        check(bad and t[0].endswith(why), f"reporneste {args}: {t}")
    bad, t = link.tool("reporneste", unde="windows")
    check(bad and "permite-windows-o-data" in t[0], f"reporneste in Windows fara cheia lui Adrian: {t}")
    # P6-580 (C-206 p. 3): the queue paused and let go on; a list only as it was checked, only with Adrian's key. First a new
    # minute, so these calls stay under the 30 a minute; the OS's `ping` at silence is answered meanwhile.
    until = time.time() + 61
    while (left := until - time.time()) > 0:
        try:
            if link.line(max(left, 0.1)) == b"ping":
                link.conn.sendall(b"pong\n")
        except (socket.timeout, TimeoutError):
            pass
    bad, t = link.tool("coada-opreste")
    check(not bad and t[0].startswith("coada oprita prin punte"), f"coada-opreste: {t}")
    bad, t = link.tool("stare")
    check(not bad and "coada din hub: oprita (lipseste comutatorul lui Adrian coada-pornita); si oprita prin punte" in t[0], f"stare cu coada oprita: {t[0]!r}")
    bad, t = link.tool("coada-porneste")
    check(not bad and "coada tot nu merge" in t[0], f"coada-porneste fara comutatorul lui Adrian: {t}")
    lista = "ceas 5\nramai\nhw\n"
    bad, t = link.tool("lista-verifica", text=lista)
    sha = t[0].split()[1]
    check(not bad and sha == hashlib.sha256(lista.encode()).hexdigest() and "3 primite, 0 refuzate" in t[0], f"lista-verifica: {t[0]!r}")
    bad, t = link.tool("lista-porneste", text=lista + "hw\n", sha256=sha)
    check(bad and "lista-verifica" in t[0], f"lista-porneste cu alt text decat cel verificat: {t}")
    bad, t = link.tool("lista-porneste", text="hw\nreboot\n", sha256=hashlib.sha256(b"hw\nreboot\n").hexdigest())
    check(bad and "randul `reboot` e refuzat" in t[0], f"lista-porneste cu un rand refuzat: {t}")
    bad, t = link.tool("lista-porneste", text=lista, sha256=sha)
    check(bad and "permite-punte-lista" in t[0], f"lista-porneste fara cheia lui Adrian: {t}")
    for _ in range(10):  # the kernel's test puts the key once it saw the refusal
        time.sleep(2)
        bad, t = link.tool("lista-porneste", text=lista, sha256=sha)
        if not (bad and "permite-punte-lista" in t[0]):
            break
    check(not bad and "pornita peste cateva secunde" in t[0] and "ramai" in t[0], f"lista-porneste cu cheia: {t}")
    bad, t = link.tool("lista-porneste", text=lista, sha256=sha)
    check(bad, f"a doua lista cat merge prima: {t}")
    end = time.time() + 40
    while time.time() < end and "lista automata: nu ruleaza" not in (t := link.tool("stare")[1][0]):
        time.sleep(3)
    bad, t = link.tool("listeaza", cale="/usb/auto")
    names = [e["nume"] for e in json.loads(t[0])["continut"]] if not bad else []
    check(any(n.startswith("raport-") for n in names) and any(n.startswith("teste-facut-") for n in names) and "teste.txt" not in names, f"lista a rulat si s-a inchis: {names}")
    raport = next((n for n in names if n.startswith("raport-")), "")
    bad, t = link.tool("citeste", cale=f"/usb/auto/{raport}")
    check(not bad and "hw" in t[1] and "ramai" in t[1], f"raportul listei: {t[1][:200] if len(t) > 1 else t!r}")
    # P6-584 (C-206 p. 4): the signed update through the bridge: only an official release; without the restart key refused;
    # with it (put by the kernel's test after the refusal) started, and in QEMU it stops at once (the stick is not writable).
    bad, t = link.tool("actualizeaza", versiune="cand-812a")
    check(bad and "os-<numar>" in t[0], f"actualizeaza cu un candidat: {t}")
    bad, t = link.tool("actualizeaza", versiune="os-999")
    check(bad and "coada-reporneste" in t[0], f"actualizeaza fara cheia de repornire: {t}")
    for _ in range(10):
        time.sleep(2)
        bad, t = link.tool("actualizeaza", versiune="os-999")
        if not (bad and "coada-reporneste" in t[0]):
            break
    check(not bad and t[0].startswith("actualizez la os-999 pe stick") and "punte.txt" in t[0], f"actualizeaza cu cheia: {t}")
    bad, t = link.tool("actualizeaza", versiune="os-999")
    check(bad and ("deja in curs" in t[0] or "ciclu" in t[0]), f"a doua actualizare cat merge prima: {t}")
    end = time.time() + 60
    while time.time() < end:
        time.sleep(4)
        bad, t = link.tool("citeste", cale="/disk/raport/punte.txt", de_la=0)
        if not bad and "actualizeaza os-999: CICLU OPRIT" in t[-1]:
            break
    check(not bad and "actualizeaza os-999: incepe (cerut prin punte)" in t[-1] and "actualizeaza os-999: CICLU OPRIT la actualizare" in t[-1], "capatul actualizarii in punte.txt")
    # The checks below, while the card works, need the minute's 30 requests: a new minute, the OS's `ping` answered meanwhile.
    until = time.time() + 61
    while (left := until - time.time()) > 0:
        try:
            if link.line(max(left, 0.1)) == b"ping":
                link.conn.sendall(b"pong\n")
        except (socket.timeout, TimeoutError):
            pass
    bad, t = link.tool("scrie", cale="/disk/punte/gata.txt", text="gata")
    check(not bad, "gata.txt")
    # P6-582 (C-206 p. 6): the emergency stop through the bridge; with nothing at work there is nothing to stop.
    bad, t = link.tool("opreste-urgent", motiv="proba punte")
    check(bad and "nimic nu lucreaza" in t[0], f"opreste-urgent fara lucru: {t}")
    bad, t = link.tool("opreste-urgent", nivel="tot")
    check(bad and "nivel: opreste sau opreste-acum" in t[0], f"opreste-urgent cu alt nivel: {t}")

    # The kernel's test now holds the board as a running test does.
    end = time.time() + 40
    while time.time() < end and "ocupat: ruleaza o comanda pe placa video" not in (t := link.tool("stare")[1][0]):
        time.sleep(4)
    check("ocupat" in t, "stare spune ca placa lucreaza")
    bad, t = link.tool("citeste", cale="/disk/raport/proba.txt")
    check(not bad, "cat lucreaza placa, citirea merge")
    bad, t = link.tool("placa")
    check(not bad and t[0].startswith("placa video: "), f"cat lucreaza placa, placa merge: {t}")
    # P6-580: before the write below, which lets the kernel's test give the board back.
    bad, t = link.tool("lista-porneste", text="hw\n", sha256=hashlib.sha256(b"hw\n").hexdigest())
    check(bad and "placa lucreaza" in t[0], f"cat lucreaza placa, lista-porneste nu: {t}")
    bad, t = link.tool("coada-opreste")
    check(not bad, f"cat lucreaza placa, coada-opreste merge: {t}")
    bad, t = link.tool("coada-porneste")
    check(bad and "placa lucreaza" in t[0], f"cat lucreaza placa, coada-porneste nu: {t}")
    bad, t = link.tool("scrie", cale="/disk/punte/ocupat.txt", text="x")
    check(bad and "placa lucreaza" in t[0], f"cat lucreaza placa, scrierea nu: {t}")
    for name in ("reporneste", "opreste-calculatorul"):
        bad, t = link.tool(name)
        check(bad and "placa lucreaza" in t[0], f"cat lucreaza placa, {name} nu: {t}")
    for _ in range(31):
        bad, t = link.tool("stare")
        if bad:
            break
    check(bad and "prea multe cereri" in t[0], f"limita pe minut: {t}")
    link.conn.sendall(b"CERERE 999 5 1048577\n")
    check(link.ended(10), "o cerere prea mare inchide legatura")

    # 5. Back again; the minute's count goes on over the new link; then the relay goes silent.
    link = Os()
    check(link.prove(key), "OS-ul suna din nou dupa legatura inchisa")
    bad, t = link.tool("stare")
    check(bad and "prea multe" in t[0], "o legatura noua nu sterge limita pe minut")
    check(link.line(15) == b"ping", "la tacere OS-ul trimite `ping`")
    link.conn.sendall(b"pong\n")
    check(link.line(15) == b"ping", "dupa `pong` legatura ramane; la alta tacere, alt `ping`")
    check(link.ended(15), "fara `pong` OS-ul lasa legatura")

    # 6. Three wrong keys in a row: the OS stops and does not call again.
    for i in range(3):
        link = Os()
        link.prove(b"alta-cheie-" + key)
        check(link.ended(10), f"cheia gresita {i + 1}")
    log.write("PUNTE: TOATE VERIFICARILE AU TRECUT\n" if not problems else f"PUNTE: {len(problems)} verificari esuate\n")
    # The kernel's last part starts the bridge once more and stops it at once: whatever comes is let go.
    relay.settimeout(60)
    try:
        while True:
            relay.accept()[0].close()
    except OSError:
        pass


def held(Os, key, seconds, check, log, problems):
    """--tine: the link the joint probe on TUF makes, kept until the OS lets it go."""
    link = Os()
    began = time.time()
    check(link.prove(key), "dovada OS-ului e buna")
    status, body = link.http({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": OLD, "capabilities": {}, "clientInfo": {"name": "proba", "version": "1"}}})
    check(status == 200, "initialize")
    status, body = link.http({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}, [f"MCP-Protocol-Version: {OLD}"])
    check(status == 200 and len(json.loads(body)["result"]["tools"]) == len(TOOLS), f"tools/list: {len(TOOLS)} unelte")
    bad, t = link.tool("scrie", cale="/disk/punte/tine.txt", text="tinut de proba\n")
    check(not bad, f"scrie: {t[0][:80]}")
    bad, t = link.tool("copiaza", din="/disk/punte/tine.txt", **{"in": "/disk/punte/tine-copie.txt"})
    check(not bad, f"copiaza: {t[0][:80]}")
    calls, wrong = 0, 0
    # Below 30 calls a minute (the OS's limit), with a margin; a little before the OS's end, so no call is cut in half.
    while time.time() < began + seconds - 6:
        name, args = [("stare", {}), ("listeaza", {"cale": "/disk/punte"}), ("citeste", {"cale": "/disk/punte/tine.txt"})][calls % 3]
        bad, _ = link.tool(name, **args)
        calls += 1
        wrong += bad
        time.sleep(3)
    check(calls >= 3 and wrong == 0, f"{calls} cereri de citire in timpul tinut, {wrong} cu eroare")
    # From here the relay is silent: the OS pings, we answer, until it closes at its end.
    pings, end = 0, time.time() + 90
    while time.time() < end:
        try:
            line = link.line(10)
        except (socket.timeout, TimeoutError, OSError):
            line = None
        if line is None:
            break
        if line == b"ping":
            pings += 1
            link.conn.sendall(b"pong\n")
    check(time.time() < end, f"OS-ul inchide singur la capatul timpului ({pings} ping-uri dupa ultima cerere)")
    check(time.time() - began >= seconds - 10, f"legatura a tinut {time.time() - began:.0f} s din {seconds}")
    log.write("PUNTE-TINE: TOATE VERIFICARILE AU TRECUT\n" if not problems else f"PUNTE-TINE: {len(problems)} verificari esuate\n")


def during_list(Os, key, check, log, problems):
    """--lista (P6-770, the `auto-punte` scenario): the OS calls while its automatic list runs; `stare` says so, `scrie` is
    refused (the list holds the machine), and at the list's end the OS restarts, which ends the link."""
    link = Os()
    check(link.prove(key), "dovada OS-ului e buna")
    status, _ = link.http({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": OLD, "capabilities": {}, "clientInfo": {"name": "proba", "version": "1"}}})
    check(status == 200, "initialize")
    bad, t = link.tool("stare")
    check(not bad and "lista automata: ruleaza" in t[0], f"stare in timpul listei: {t[0][-200:] if t else t}")
    bad, t = link.tool("scrie", cale="/disk/punte/lista.txt", text="nu trebuie scris\n")
    check(bad and "placa lucreaza" in t[0], f"scrie in timpul listei refuzat: {t[0][:80] if t else t}")
    bad, t = link.tool("listeaza", cale="/disk/raport")
    check(not bad, "listeaza merge in timpul listei")
    log.write("PUNTE-LISTA: TOATE VERIFICARILE AU TRECUT\n" if not problems else f"PUNTE-LISTA: {len(problems)} verificari esuate\n")
    # Answer the pings until the OS restarts at the list's end.
    end = time.time() + 120
    while time.time() < end:
        try:
            line = link.line(10)
        except (socket.timeout, TimeoutError, OSError):
            line = None
        if line is None:
            break
        if line == b"ping":
            link.conn.sendall(b"pong\n")


def list_open(Os, key, check, log, problems):
    """--deschisa (P6-772, RO97-1, the `auto-punte-deschisa` scenario): after the list's last row and before its report and
    close (the test build keeps it open 30 s there) `stare` says so and `reporneste` / `opreste-calculatorul` are refused;
    then the list closes with its REZULTAT and the OS restarts by itself."""
    link = Os()
    check(link.prove(key), "dovada OS-ului e buna")
    status, _ = link.http({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": OLD, "capabilities": {}, "clientInfo": {"name": "proba", "version": "1"}}})
    check(status == 200, "initialize")
    bad, t = link.tool("stare")
    check(not bad and "lista automata: ruleaza" in t[0], f"stare in timpul randului: {t[0][-200:] if t else t}")
    # Below the OS's 30 calls a minute: one `stare` every 3 s until the rows are over.
    seen, end = None, time.time() + 90
    while time.time() < end:
        time.sleep(3)
        bad, t = link.tool("stare")
        if bad or not t:
            break
        if "lista automata: ruleaza" not in t[0]:
            seen = t[0]
            break
    check(seen is not None and "lista automata: se deschide sau se inchide" in seen, f"stare dupa ultimul rand, lista deschisa: {seen[-200:] if seen else seen}")
    for name in ("reporneste", "opreste-calculatorul"):
        bad, t = link.tool(name)
        check(bad and "placa lucreaza" in t[0], f"cat lista e deschisa, {name} nu: {t[0][:120] if t else t}")
    log.write("PUNTE-DESCHISA: TOATE VERIFICARILE AU TRECUT\n" if not problems else f"PUNTE-DESCHISA: {len(problems)} verificari esuate\n")
    end = time.time() + 120
    while time.time() < end:
        try:
            line = link.line(10)
        except (socket.timeout, TimeoutError, OSError):
            line = None
        if line is None:
            break
        if line == b"ping":
            link.conn.sendall(b"pong\n")


def power(Os, key, deed, check, log, problems):
    """--fapta (P6-578): the refusals, then the one good request; the OS answers, closes, restarts or switches off."""
    link = Os()
    check(link.prove(key), "dovada OS-ului e buna")
    bad, t = link.tool("opreste-calculatorul", unde="os")
    check(bad and "argument necunoscut" in t[0], f"opreste-calculatorul cu un argument: {t}")
    bad, t = link.tool("reporneste", unde="windows", minute=30)
    check(bad and "permite-windows-o-data" in t[0], f"reporneste in Windows fara cheia lui Adrian: {t}")
    bad, t = link.tool("stare")
    check(not bad, "dupa refuzuri, puntea merge mai departe")
    bad, t = link.tool(deed)
    want = "opresc calculatorul" if deed == "opreste-calculatorul" else "repornesc in Cyber Universe"
    check(not bad and t[0].startswith(want), f"{deed}: {t}")
    check(link.ended(20), f"dupa {deed}, OS-ul inchide legatura")
    log.write("PUNTE-FAPTA: TOATE VERIFICARILE AU TRECUT\n" if not problems else f"PUNTE-FAPTA: {len(problems)} verificari esuate\n")


if __name__ == "__main__":
    main()
