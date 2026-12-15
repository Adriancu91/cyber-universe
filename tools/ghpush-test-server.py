#!/usr/bin/env python3
"""Imitation of the GitHub "contents" API for the `ghpush` QEMU scenario (P6-09): HTTPS (TLS 1.3, certificate for
test.cyber.local from tls/tests/data) on 127.0.0.1:18447 (guest: 10.0.2.2:18447). Files live in memory; one is there
from the start (note/vechi.txt). GET answers like GitHub (sha = git blob sha, content in base64 split into lines of 60);
PUT checks the request like GitHub would (token, JSON, base64, message, and the sha of the current version when the
file exists — a wrong or missing one gets 409/422) and stores the file. Token "tok-gh" is the good one.

P6-109 (the live channel, docs/LIVE.md): every GET 200 carries an ETag; `If-None-Match` with the same one gets 304.
When the OS opens `live/<s>/sesiune.json` on `os/live`, the command centre's side is played here: c-0001..c-0004 at once
(a good one, a bad signature, a wrong number, a repeated one), c-0005..c-0009 after the first 304 on that folder (board
without the key, `stare`, a nested `live`, a program that does not exist, `gata`), signed with LIVE_KEY."""
import base64, hashlib, hmac, json, socket, ssl, sys, urllib.parse

D = sys.path[0] + "/../tls/tests/data"
REPO = "Adriancu91/note-test"
TOKEN = "tok-gh"
FILES = {"note/vechi.txt": b"versiunea veche\n",
         # P6-61 (C-84 item 2): a small Cyber Hub for `gh-ia --hub` (same repository, `hub =` in the guest's github.conf).
         "COMENZI.md": "# Comenzi\n\n## Active\n\n### C-1 · kronos · Ceva pentru Kronos\n- stare: nou\n\n"
                       "### C-2 · cyber-universe · Rapoartele pleaca singure\n- ce: ...\n- stare: preluat (P6-61)\n\n"
                       "### C-3 · cyber-gpu + cyber-universe · Pasi dupa I10\n- stare: nou\n- stare (cyber-universe): preluat\n\n"
                       "## Arhiva\n- stare: nu se arata\n".encode(),
         "stare/cyber-universe.md": "# Stare: Cyber Universe OS\nTotul merge in QEMU (proba).\n".encode(),
         # P6-475 (C-198 4.6): `hub stari` (the template is skipped) and `hub acum`.
         "stare/_SABLON.md": "# Sablon\n**Actualizat:** niciodata\n".encode(),
         "stare/kronos.md": ("# Stare: Kronos\n\n**Actualizat:** 2026-12-15 02:17 · **de:** supraveghetor\n\n## Acum\n"
                             "- S191 gata (proba stari)\n  - un rand de sub, nu se arata\n- al doilea rand\n- al treilea rand\n"
                             "- al patrulea, nu se arata\n\n## Urmeaza\n- nici asta\n").encode(),
         "ACUM.md": "# Acum\n\n- kronos: nimic de la Adrian (proba ACUM)\n".encode(),
         "DECIZII.md": "".join(f"- decizia {i}\n" for i in range(1, 51)).encode(),
         # P6-64 (C-87 item 2): Adrian's commands for the OS: one to run, one refused (writes to the card), one done by hand.
         # P6-222 (C-166 step 6): the agent's command channel: one done before, two to run, two refused by the OS.
         # P6-223: two signed board commands (`semn: …`): one with a wrong signature, one good.
         "live/os-agent-comenzi.md": ("# Comenzi pentru agentul de bord\n\nO linie = o comanda.\n\n"
                                      "- 1 · gata · uptime · 2026-11-26 00:00 · rezultat: vechi\n- 2 · nou · mem\n"
                                      "- 3 · nou · test-placa --bariera\n- 4 · nou · rm /etc/agent.setari\n"
                                      "- 5 · nou · repara setare live_minute 7\n"
                                      # P6-223 (part 2): a wrong signature (refused by the kernel) and a good one (passes
                                      # the kernel's gate; board_test then refuses: no permite-test-placa in QEMU).
                                      "- 6 · nou · test-placa --bariera · semn: " + "0" * 64 + "\n"
                                      "- 7 · nou · test-placa --bariera · semn: "
                                      + hmac.new(b"cheie-de-proba-a-canalului-viu-P6-109-qemu", b"cyber-agent-1\n7\ntest-placa --bariera", "sha256").hexdigest()
                                      + "\n").encode(),
         # P6-463 (C-200): the emergency stop (scenario `urgenta`): an old done line, a wrong level, a level-1 request.
         "live/urgenta.md": ("# Oprire de urgenta (C-200)\n\nScrie aici DOAR centrul.\n"
                             "Format: `- <nr> · nou · opreste|opreste-acum|reporneste · <motiv scurt>`\n\n"
                             "- 1 · gata · opreste · veche · 2026-12-14 08:00 · rezultat: ok\n"
                             "- 2 · nou · opreste-tot · nivel gresit\n- 3 · nou · opreste · proba nivel 1\n").encode(),
         "integrare/cyber-universe/os-comenzi.md": "# Comenzi pentru OS\n\n- [ ] K-1: uptime\n- [ ] K-2: `gpu lant`\n"
                                                   "- [x] K-3: hw\n- [ ] K-4: mem\n".encode()}
# The same bytes as /etc/hub/live.cheie in the guest (kernel/src/main.rs, test_ghpush).
LIVE_KEY = b"cheie-de-proba-a-canalului-viu-P6-109-qemu"
LIVE_LATER = {}  # session -> the command files released after the first 304


def live_file(session, nr, kind, text, signed_nr=None, sig=None):
    n = signed_nr if signed_nr is not None else nr
    if sig is None:
        sig = hmac.new(LIVE_KEY, f"cyber-live-1\n{session}\n{n}\n{kind}\n{text}".encode(), "sha256").hexdigest()
    return json.dumps({"nr": n, "sesiune": session, "fel": kind, "text": text, "semnatura": sig}).encode()


LIVE_SESSIONS = []  # the sessions opened, in order


def live_open(files, session):
    d = f"live/{session}/"
    LIVE_SESSIONS.append(session)
    if len(LIVE_SESSIONS) == 6:
        # P6-132 (C-159 step 3, part 3): files through the channel — a text saved in /etc/schimb (the stick's schimb/ in
        # the tests), read back (in the hub as fisier-0002.bin), the folder listed; the live key, a save outside schimb/
        # and one with `..` refused at the gate; `gata`.
        b64 = base64.b64encode("salut din hub\nrandul 2 ăîșț\n".encode()).decode()
        for nr, kind, text in [(1, "salveaza", f"/etc/schimb/nota.txt\n{b64}"), (2, "citeste", "/etc/schimb/nota.txt"),
                               (3, "citeste", "/etc/schimb"), (4, "citeste", "/etc/hub/live.cheie"),
                               (5, "salveaza", f"/etc/hub/x.txt\n{b64}"), (6, "salveaza", f"/etc/schimb/../auto/x\n{b64}"),
                               (7, "gata", "")]:
            files[d + "c-%04d.json" % nr] = live_file(session, nr, kind, text)
        print(f"ghpush-test-server: live: sesiunea a sasea {session}: c-0001..c-0007 puse (fisiere)", flush=True)
        return
    if len(LIVE_SESSIONS) == 5:
        # P6-130 (C-159 step 3): `actualizeaza` with a wrong form (refused at the gate), then a right one (played without a
        # release server): the session ends asking for the restart; the OS resumes it (same name, nr 3) and runs the rest.
        for nr, kind, text in [(1, "actualizeaza", "os-x1"), (2, "actualizeaza", "os-999"), (3, "stare", ""), (4, "gata", "")]:
            files[d + "c-%04d.json" % nr] = live_file(session, nr, kind, text)
        print(f"ghpush-test-server: live: sesiunea a cincea {session}: c-0001..c-0004 puse (actualizeaza + reluare)", flush=True)
        return
    if len(LIVE_SESSIONS) == 4:
        # P6-127 (C-159 step 2, part 2): the desktop started from the live terminal, the mouse moved and pressed (left,
        # then right at another place), Esc sent to the desktop (it closes), a move without the desktop (code 1), `gata`.
        for nr, kind, text in [(1, "scrie", "desktop\n"), (2, "muta", "100 80"), (3, "clic", ""), (4, "clic", "200 150 dreapta"),
                               (5, "tasta", "esc"), (6, "muta", "5 5"), (7, "gata", "")]:
            files[d + "c-%04d.json" % nr] = live_file(session, nr, kind, text)
        print(f"ghpush-test-server: live: sesiunea a patra {session}: c-0001..c-0007 puse (mouse, desktop)", flush=True)
        return
    if len(LIVE_SESSIONS) == 3:
        # P6-111 (C-159 step 2, part 1): the live terminal — its screen, a typed `uptime` + Enter, a typed board command
        # (refused by the terminal's shell), `alt+tab` (refused at the gate), other keys, the screen again, a screen
        # capture (P6-127), `gata`.
        for nr, kind, text in [(1, "ecran", ""), (2, "scrie", "uptime"), (3, "tasta", "enter"), (4, "scrie", "gpu lant\n"),
                               (5, "tasta", "alt+tab"), (6, "tasta", "ctrl+c esc sus"), (7, "ecran", ""), (8, "captura", ""),
                               (9, "gata", "")]:
            files[d + "c-%04d.json" % nr] = live_file(session, nr, kind, text)
        print(f"ghpush-test-server: live: sesiunea a treia {session}: c-0001..c-0009 puse (terminalul viu, captura)", flush=True)
        return
    if len(LIVE_SESSIONS) == 2:
        # P6-118 (C-161 point 1): the second session, with /etc/hub/permite-live-placa on the test disk but without
        # permite-test-placa: a `DA` question answered at once, a wrong `test-placa` form, a correct one refused for the
        # missing key, a second correct one (P6-143: no longer refused by the session; refused for the missing key too), `gata`.
        for nr, kind, text in [(1, "comanda", "gpu lant"), (2, "comanda", "test-placa --p8 --tablou"), (3, "comanda", "test-placa --p8"),
                               (4, "comanda", "test-placa"), (5, "gata", "")]:
            files[d + "c-%04d.json" % nr] = live_file(session, nr, kind, text)
        print(f"ghpush-test-server: live: sesiunea a doua {session}: c-0001..c-0005 puse (placa)", flush=True)
        return
    c1 = live_file(session, 1, "comanda", "uptime")
    files[d + "c-0001.json"] = c1
    files[d + "c-0002.json"] = live_file(session, 2, "comanda", "mem", sig="0" * 64)
    files[d + "c-0003.json"] = live_file(session, 3, "comanda", "mem", signed_nr=4)
    files[d + "c-0004.json"] = c1
    LIVE_LATER[session] = {d + "c-0005.json": live_file(session, 5, "comanda", "gpu lant"),
                           d + "c-0006.json": live_file(session, 6, "stare", ""),
                           d + "c-0007.json": live_file(session, 7, "comanda", "live 3"),
                           d + "c-0008.json": live_file(session, 8, "comanda", "run nu-exista"),
                           d + "c-0009.json": live_file(session, 9, "gata", "")}
    print(f"ghpush-test-server: live: sesiunea {session}: c-0001..c-0004 puse", flush=True)


ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.minimum_version = ssl.TLSVersion.TLSv1_3
ctx.load_cert_chain(D + "/ec.pem", D + "/ec.key")
srv = socket.socket()
srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(("127.0.0.1", 18447))
srv.listen(4)
commits = 0
# P6-61 step 4 (F8): branches. "main" holds FILES; another branch starts as a copy of main when it is made.
BRANCHES = {"main": FILES}


def blob_sha(data):
    return hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()


def handle(method, path, h, body):
    global commits
    if h.get("host") != "test.cyber.local" or not h.get("user-agent") or h.get("accept") != "application/vnd.github+json":
        return 400, {"message": "antete gresite"}
    if h.get("authorization") != "Bearer " + TOKEN:
        return 401, {"message": "Bad credentials"}
    path, _, query = path.partition("?")
    ref = urllib.parse.unquote(urllib.parse.parse_qs(query).get("ref", ["main"])[0])
    refs = f"/repos/{REPO}/git/ref/heads/"
    if method == "GET" and path.startswith(refs):
        b = urllib.parse.unquote(path[len(refs):])
        if b not in BRANCHES:
            return 404, {"message": "Not Found"}
        return 200, {"ref": "refs/heads/" + b, "object": {"type": "commit", "sha": hashlib.sha1(b.encode()).hexdigest()}}
    if method == "POST" and path == f"/repos/{REPO}/git/refs":
        req = json.loads(body)
        b = req.get("ref", "").removeprefix("refs/heads/")
        if b in BRANCHES:
            return 422, {"message": "Reference already exists"}
        if req.get("sha") != hashlib.sha1(b"main").hexdigest():
            return 422, {"message": "Object does not exist"}
        BRANCHES[b] = dict(FILES)
        print(f"ghpush-test-server: ramura noua {b}", flush=True)
        return 201, {"ref": "refs/heads/" + b, "object": {"sha": req["sha"]}}
    prefix = f"/repos/{REPO}/contents"
    if not (path == prefix or path.startswith(prefix + "/")):
        return 404, {"message": "Not Found"}
    name = urllib.parse.unquote(path[len(prefix) + 1:])
    if method == "GET":
        files = BRANCHES.get(ref)
        if files is None:
            return 404, {"message": "No commit found for the ref " + ref}
        if name not in files:
            d = name + "/" if name else ""
            names = sorted({k[len(d):].split("/")[0] + ("/" if "/" in k[len(d):] else "") for k in files if k.startswith(d)})
            if not names:
                return 404, {"message": "Not Found"}
            return 200, [{"name": n.rstrip("/"), "path": d + n.rstrip("/"), "type": "dir" if n.endswith("/") else "file",
                          "size": 0 if n.endswith("/") else len(files[d + n])} for n in names]
        b64 = base64.b64encode(files[name]).decode()
        return 200, {"type": "file", "name": name.split("/")[-1], "path": name, "sha": blob_sha(files[name]), "size": len(files[name]),
                     "encoding": "base64", "content": "\n".join(b64[i:i + 60] for i in range(0, len(b64), 60)) + "\n"}
    if method != "PUT":
        return 404, {"message": "Not Found"}
    if h.get("content-type") != "application/json" or int(h.get("content-length", -1)) != len(body):
        return 400, {"message": "Content-Type sau Content-Length gresit"}
    try:
        req = json.loads(body)
        data = base64.b64decode(req["content"], validate=True)
    except Exception as e:
        return 400, {"message": "Problems parsing JSON: " + str(e)}
    if not isinstance(req.get("message"), str) or not req["message"]:
        return 422, {"message": "Invalid request: message lipseste"}
    branch = req.get("branch", "main")
    if branch == "main" and "branch" in req:
        return 403, {"message": "testul: OS-ul nu scrie niciodata pe main cu --ramura"}
    if branch not in BRANCHES:
        return 404, {"message": "Branch " + branch + " not found"}
    FILES_B = BRANCHES[branch]
    if name in FILES_B and req.get("sha") != blob_sha(FILES_B[name]):
        return 409 if "sha" in req else 422, {"message": f"{name} does not match" if "sha" in req else "\"sha\" wasn't supplied."}
    created = name not in FILES_B
    FILES_B[name] = data
    if branch == "os/live" and name.startswith("live/") and name.endswith("/sesiune.json"):
        live_open(FILES_B, name.split("/")[1])
    commits += 1
    print(f"ghpush-test-server: {'creat' if created else 'actualizat'} {name} ({len(data)} octeti, ramura {branch}): {req['message']!r}", flush=True)
    return (201 if created else 200), {"content": {"path": name, "sha": blob_sha(data), "html_url": f"https://github.com/{REPO}/blob/main/{name}"},
                                       "commit": {"sha": hashlib.sha1(b"commit %d" % commits).hexdigest(), "message": req["message"]}}


while True:
    raw, _ = srv.accept()
    raw.settimeout(10)
    try:
        conn = ctx.wrap_socket(raw, server_side=True)
        data = b""
        while b"\r\n\r\n" not in data:
            d = conn.recv(4096)
            if not d:
                break
            data += d
        head, _, body = data.partition(b"\r\n\r\n")
        lines = head.decode("latin-1").split("\r\n")
        h = {}
        for l in lines[1:]:
            k, _, v = l.partition(":")
            h[k.strip().lower()] = v.strip()
        want = int(h.get("content-length", 0))
        while len(body) < want:
            d = conn.recv(65536)
            if not d:
                break
            body += d
        method, path, _ = lines[0].split(" ")
        status, answer = handle(method, path, h, body)
        payload = json.dumps(answer).encode()
        extra = b""
        if method == "GET" and status == 200:
            etag = '"%s"' % hashlib.sha1(payload).hexdigest()
            extra = b"ETag: " + etag.encode() + b"\r\n"
            if h.get("if-none-match") == etag:
                status, payload = 304, b""
                p = urllib.parse.unquote(path.partition("?")[0])
                for session, later in list(LIVE_LATER.items()):
                    if p.endswith("/contents/live/" + session):
                        BRANCHES["os/live"].update(later)
                        del LIVE_LATER[session]
                        print(f"ghpush-test-server: live: 304, apoi c-0005..c-0009 puse ({session})", flush=True)
        reason = {200: "OK", 304: "Not Modified", 201: "Created", 400: "Bad Request", 401: "Unauthorized", 403: "Forbidden", 404: "Not Found", 409: "Conflict", 422: "Unprocessable Entity"}[status]
        conn.sendall(b"HTTP/1.1 %d %s\r\nContent-Type: application/json; charset=utf-8\r\n%sContent-Length: %d\r\nConnection: close\r\n\r\n"
                     % (status, reason.encode(), extra, len(payload)) + payload)
        print("ghpush-test-server:", method, path, status, flush=True)
        conn.unwrap()
    except Exception as e:
        print("ghpush-test-server:", type(e).__name__, e, file=sys.stderr, flush=True)
    finally:
        raw.close()
