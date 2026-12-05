#!/usr/bin/env python3
"""The live panel of Cyber Universe OS (P6-TUF-01, C-179 "panou"), served from the TUF laptop.

Step 2 (read-only, v0): every ~60 s the server reads what the OS already puts in the Cyber Hub
  - `live/os-agent.md` (main)        the on-board agent's raw state + Claude's summary,
  - `placa/COADA.md` (main)          the board queue and the newest lines of the board journal,
  - `live/<newest s-…>/puls.json`    the live channel's heartbeat (branch os/live, only while a session runs),
  - `live/telefon/stare.md`          the phone summary (branch os/live, when the OS made one),
with conditional requests (ETag: an unchanged file costs nothing against the GitHub limit), turns them into fields
and gives them to the page as `/stare.json`. Every field carries its age; IP and MAC addresses are hidden before
anything is shown.

The server listens only on the TUF's Tailscale address (found at start with `tailscale ip -4`, never written in code),
or on the address given with --adresa (tests: 127.0.0.1). It never binds to every interface.
The GitHub token is the one `gh` already keeps on TUF (`gh auth token`), held in memory only.

Python 3 standard library only; our own code (no frameworks). Ideas: status pages of hardware test farms
(cards, data age, red on silence) — see README.md.
"""
import argparse, collections, hmac, json, os, re, subprocess, sys, threading, time, urllib.error, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HUB = "Adriancu91/Cyber-hub"
API = "https://api.github.com"
POLL_S = 60
# A source that has not changed for this long is shown as silent ("OS-ul nu mai trimite").
STALE_S = 5 * 60
MAX_FILE = 512 * 1024
# The sources written by the OS itself (the others are written by the command centre).
OS_SOURCES = ("agent", "puls", "os")
# Step 3: the states the OS sends itself (docs/plans/P6-TUF-01.md, kernel/src/shell/panou.rs).
FORM_OS = "cyber-panou-1"
MAX_STATE = 64 * 1024
KEPT_STATES = 200
MAX_STREAMS = 8
DEFAULT_KEY = os.path.expanduser("~/.config/cyber-panou/panou.cheie")
# The QEMU test (scenario `panou`): the same bytes as in kernel/src/shell/panou.rs::self_test (a test key, public).
TEST_KEY = b"cheie-de-test-panou-cyber-universe-0123456789"
TEST_PORT = 18460
TEST_ACCEPT = 7
HERE = os.path.dirname(os.path.abspath(__file__))

IPV4 = re.compile(r"\b(?:\d{1,3}\.){3}\d{1,3}\b")
MAC = re.compile(r"\b[0-9A-Fa-f]{2}(?::[0-9A-Fa-f]{2}){5}\b")
IPV6 = re.compile(r"(?<![\w:])(?:[0-9A-Fa-f]{0,4}:){2,7}[0-9A-Fa-f]{0,4}(?![\w:])")
STAMP = re.compile(r"(\d{4}-\d{2}-\d{2}) (\d{2}):(\d{2})(?::(\d{2}))?")


def redact(text):
    """Hides IPv4, IPv6 and MAC addresses (a screenshot of the panel must not leak any)."""
    if not isinstance(text, str):
        return text
    text = MAC.sub("…", text)
    text = IPV4.sub("…", text)
    # An IPv6 address has "::" or all 8 groups; times like 12:34:56 have neither and stay.
    return IPV6.sub(lambda m: "…" if "::" in m[0] or m[0].count(":") == 7 else m[0], text)


def redact_all(v):
    if isinstance(v, str):
        return redact(v)
    if isinstance(v, list):
        return [redact_all(x) for x in v]
    if isinstance(v, dict):
        return {k: redact_all(x) for k, x in v.items()}
    return v


def parse_stamp(text):
    """'2026-12-05 02:46[:ss]' (the OS clock, local time) -> epoch seconds, or None."""
    m = STAMP.search(text or "")
    if not m:
        return None
    try:
        return time.mktime(time.strptime(f"{m[1]} {m[2]}:{m[3]}:{m[4] or '00'}", "%Y-%m-%d %H:%M:%S"))
    except (ValueError, OverflowError):
        return None


def sections(md):
    """Markdown -> {heading text: body text} for '## ' headings (body without the heading line)."""
    out, name, body = {}, "", []
    for line in md.splitlines():
        if line.startswith("## "):
            out[name] = "\n".join(body).strip("\n")
            name, body = line[3:].strip(), []
        else:
            body.append(line)
    out[name] = "\n".join(body).strip("\n")
    return out


def code_blocks(text):
    return re.findall(r"```[^\n]*\n(.*?)```", text, re.S)


def find_section(secs, prefix):
    for k, v in secs.items():
        if k.lower().startswith(prefix.lower()):
            return k, v
    return None, ""


def parse_agent(md):
    """`live/os-agent.md` -> fields. Missing parts are simply absent (the file's form may grow)."""
    secs = sections(md)
    out = {}
    m = re.search(r"\*\*Actualizat:\*\*\s*([^\n]*)", md)
    if m:
        out["actualizat"] = m[1].strip()
        out["ora_s"] = parse_stamp(m[1])
    _, summary = find_section(secs, "Rezumatul")
    rez = {}
    for line in summary.splitlines():
        m = re.match(r"\*\*([^*:]+):\*\*\s*(.*)", line.strip())
        if m:
            rez[m[1].strip()] = m[2].strip()
    if rez:
        out["rezumat"] = rez
    _, dev = find_section(secs, "Abateri")
    ab = [l.strip()[2:].strip() for l in dev.splitlines() if l.strip().startswith("- ")]
    out["abateri"] = [a for a in ab if a.lower() != "niciuna"]
    _, raw = find_section(secs, "Cifrele brute")
    blocks = code_blocks(raw)
    if blocks:
        cmds, cur = {}, None
        for line in blocks[0].splitlines():
            if line.startswith("$ "):
                cur = line[2:].strip()
                cmds[cur] = []
            elif cur is not None:
                cmds[cur].append(line)
        out["cifre"] = {k: "\n".join(v).strip() for k, v in cmds.items() if k != "net"}
    _, log = find_section(secs, "Ultimele randuri")
    blocks = code_blocks(log)
    if blocks:
        out["jurnal"] = [l for l in blocks[0].splitlines() if l.strip()][-20:]
    return out


def parse_table(text):
    rows, head = [], None
    for line in text.splitlines():
        s = line.strip()
        if not (s.startswith("|") and s.endswith("|")):
            if head is not None and rows:
                break
            continue
        cells = [c.strip() for c in s[1:-1].split("|")]
        if all(re.fullmatch(r":?-+:?", c) for c in cells if c):
            continue
        if head is None:
            head = cells
        else:
            rows.append(dict(zip(head, cells)))
    return rows


def parse_queue(md):
    """`placa/COADA.md` -> the queue table (first row = running now) + the 5 newest board-journal lines."""
    secs = sections(md)
    _, q = find_section(secs, "Coada")
    _, j = find_section(secs, "Jurnalul")
    lines = [l.strip()[2:] for l in j.splitlines() if l.strip().startswith("- ")]
    return {"coada": parse_table(q)[:10], "jurnal": lines[:5]}


def parse_puls(text):
    v = json.loads(text)
    if not isinstance(v, dict) or v.get("forma") != "cyber-live-1":
        raise ValueError("puls.json: forma necunoscuta")
    keep = ("sesiune", "puls", "ora", "stare", "astept_nr", "rulate", "refuzate", "paza", "sistem")
    out = {k: v[k] for k in keep if k in v}
    out["ora_s"] = parse_stamp(str(v.get("ora", "")))
    return out


def parse_phone(md):
    out = {"text": md[:8000]}
    m = STAMP.search(md)
    if m:
        out["ora_s"] = parse_stamp(m[0])
    return out


class Hub:
    """Reads hub files: from GitHub (ETag cache) or, for tests, from a local folder (`<dir>/main/…`, `<dir>/os-live/…`)."""

    def __init__(self, folder=None, token=None):
        self.folder, self.token, self.etags = folder, token, {}

    def _local(self, path, ref):
        p = os.path.join(self.folder, "os-live" if ref == "os/live" else "main", path)
        if os.path.isdir(p):
            return "dir", sorted(os.listdir(p))
        if not os.path.isfile(p):
            return "lipsa", None
        with open(p, "rb") as f:
            return "nou", f.read(MAX_FILE).decode("utf-8", "replace")

    def get(self, path, ref="main"):
        """-> ("nou", text) | ("neschimbat", None) | ("lipsa", None) | ("dir", [names]); errors raise."""
        if self.folder:
            return self._local(path, ref)
        if not self.token:
            # At boot without a login the keyring that keeps gh's token is locked: try again at every poll.
            self.token = gh_token()
            if not self.token:
                raise RuntimeError("fara token GitHub (`gh auth token`; dupa pornire, pana la logare)")
        url = f"{API}/repos/{HUB}/contents/{path}?ref={ref}"
        req = urllib.request.Request(url, headers={
            "Accept": "application/vnd.github.raw", "User-Agent": "cyber-panou",
            "Authorization": f"Bearer {self.token}", "X-GitHub-Api-Version": "2022-11-28"})
        tag = self.etags.get(url)
        if tag:
            req.add_header("If-None-Match", tag)
        try:
            with urllib.request.urlopen(req, timeout=20) as r:
                body = r.read(MAX_FILE + 1)
                if r.headers.get("ETag"):
                    self.etags[url] = r.headers["ETag"]
                text = body[:MAX_FILE].decode("utf-8", "replace")
                if text.lstrip().startswith("[") and "application/json" in r.headers.get("Content-Type", ""):
                    return "dir", sorted(e["name"] for e in json.loads(text))
                return "nou", text
        except urllib.error.HTTPError as e:
            if e.code == 304:
                return "neschimbat", None
            if e.code == 404:
                return "lipsa", None
            raise


class OsReceiver:
    """Takes the states the OS posts (step 3): checks the signature, the form and that the number grows (a smaller
    `pornit_s` = the OS restarted, numbers start again). `accept_limit` (tests): after so many, answer 410."""

    def __init__(self, key, panel, accept_limit=None):
        self.key, self.panel, self.accept_limit = key, panel, accept_limit
        self.lock = threading.Lock()
        self.last = None  # (pornit_s, nr) of the last state taken
        self.states = collections.deque(maxlen=KEPT_STATES)
        self.taken = 0

    def take(self, body, signature):
        """-> (HTTP code, short text)."""
        if self.accept_limit is not None and self.taken >= self.accept_limit:
            return 410, "panoul nu mai vrea stari"
        good = hmac.new(self.key, FORM_OS.encode() + b"\n" + body, "sha256").hexdigest()
        if not hmac.compare_digest(good, (signature or "").strip().lower()):
            return 403, "semnatura gresita"
        try:
            v = json.loads(body.decode("utf-8"))
            if not isinstance(v, dict) or v.get("forma") != FORM_OS:
                raise ValueError("forma")
            nr, up = int(v["nr"]), int(v["pornit_s"])
        except (ValueError, KeyError, TypeError, UnicodeDecodeError):
            return 400, "forma gresita"
        with self.lock:
            if self.last and up >= self.last[0] and nr <= self.last[1]:
                return 409, f"numar vechi: astept peste {self.last[1]}"
            self.last = (up, nr)
            self.taken += 1
            self.states.append(v)
        self.panel.put_os(v)
        return 200, f"primit nr {nr}"


class Panel:
    """The panel's state: one entry per source, each with its fields, time of the data and time last seen changed."""

    def __init__(self, hub):
        self.hub, self.lock = hub, threading.Lock()
        self.src = {}  # name -> {"date": …, "ora_s": …, "schimbat_s": …, "eroare": …}
        self.last_poll = None
        self.sessions = []  # the live sessions on os/live, as last listed (a 304 keeps them)
        self.changed = threading.Condition()  # woken at every state from the OS (the live streams wait on it)
        self.version = 0

    def put_os(self, state):
        """A state sent by the OS (step 3): its age counts from when it arrived (the OS clock may be off)."""
        with self.lock:
            self._put("os", state, time.time())
        with self.changed:
            self.version += 1
            self.changed.notify_all()

    def _put(self, name, data, ora_s):
        old = self.src.get(name, {})
        changed = old.get("date") != data
        self.src[name] = {"date": data, "ora_s": ora_s,
                          "schimbat_s": time.time() if changed or "schimbat_s" not in old else old["schimbat_s"],
                          "eroare": None}

    def _one(self, name, path, ref, parse):
        try:
            kind, text = self.hub.get(path, ref)
            if kind == "nou":
                data = parse(text)
                with self.lock:
                    self._put(name, data, data.get("ora_s"))
            elif kind == "lipsa":
                with self.lock:
                    self.src.pop(name, None)
            return kind
        except Exception as e:  # a broken file or a network error never stops the panel
            with self.lock:
                self.src.setdefault(name, {})["eroare"] = f"{type(e).__name__}: {e}"[:300]
            return "eroare"

    def poll(self):
        self._one("agent", "live/os-agent.md", "main", parse_agent)
        self._one("placa", "placa/COADA.md", "main", parse_queue)
        self._one("telefon", "live/telefon/stare.md", "os/live", parse_phone)
        try:
            kind, names = self.hub.get("live", "os/live")
            if kind == "dir":
                self.sessions = sorted(n for n in names if re.fullmatch(r"s-\d{8}-\d{4}(-\d+)?", n))
            elif kind == "lipsa":
                self.sessions = []
            if self.sessions:
                self._one("puls", f"live/{self.sessions[-1]}/puls.json", "os/live", parse_puls)
        except Exception as e:
            with self.lock:
                self.src.setdefault("puls", {})["eroare"] = f"{type(e).__name__}: {e}"[:300]
        self.last_poll = time.time()

    def snapshot(self, now=None):
        now = now or time.time()
        with self.lock:
            out = {"forma": "cyber-panou-pagina-1", "acum": now, "ultima_citire": self.last_poll,
                   "surse": {}}
            for name, s in self.src.items():
                # Sources written by the OS carry their own time and go silent; the board queue (written by the
                # command centre) has none: its age is the time since the server last saw it change.
                own = s.get("ora_s")
                ref = own or s.get("schimbat_s")
                out["surse"][name] = {
                    "date": s.get("date"), "ora_s": own, "eroare": s.get("eroare"),
                    "varsta_s": None if ref is None else max(0, int(now - ref)),
                    "ora_proprie": own is not None,
                    "tacut": name in OS_SOURCES and (own is None or now - own > STALE_S),
                }
            os_live = [out["surse"][k] for k in OS_SOURCES if k in out["surse"]]
            out["os_tacut"] = all(s["tacut"] for s in os_live) if os_live else True
        return redact_all(out)


def make_handler(panel, page, receiver=None, os_only=False):
    """`os_only`: the listener on the home network (or QEMU's), which only takes `POST /os/stare`; the page and the
    state are served only on the Tailscale listener."""
    streams = threading.BoundedSemaphore(MAX_STREAMS)

    class H(BaseHTTPRequestHandler):
        server_version = "cyber-panou"
        sys_version = ""

        def _send(self, code, body, ctype):
            self.send_response(code)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Content-Security-Policy", "default-src 'self'; style-src 'self' 'unsafe-inline'; "
                             "script-src 'self' 'unsafe-inline'; frame-ancestors 'none'")
            self.end_headers()
            self.wfile.write(body)

        def do_POST(self):
            path = self.path.split("?")[0]
            if path != "/os/stare" or receiver is None:
                return self._send(404, b"nu exista\n", "text/plain; charset=utf-8")
            try:
                n = int(self.headers.get("Content-Length", ""))
            except ValueError:
                return self._send(411, b"lipseste lungimea\n", "text/plain; charset=utf-8")
            if not 0 < n <= MAX_STATE:
                return self._send(413, b"prea mare\n", "text/plain; charset=utf-8")
            body = self.rfile.read(n)
            code, text = receiver.take(body, self.headers.get("X-Cyber-Semnatura"))
            self._send(code, (text + "\n").encode(), "text/plain; charset=utf-8")

        def _stream(self):
            """`/evenimente` (text/event-stream): the whole state at once, then again at every state from the OS
            (a comment every 25 s keeps the connection open). The page falls back to asking every 30 s."""
            if not streams.acquire(blocking=False):
                return self._send(503, b"prea multe ferestre deschise\n", "text/plain; charset=utf-8")
            try:
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream; charset=utf-8")
                self.send_header("Cache-Control", "no-store")
                self.end_headers()
                seen = -1
                while True:
                    with panel.changed:
                        if panel.version == seen:
                            panel.changed.wait(25)
                        ver = panel.version
                    if ver != seen:
                        seen = ver
                        data = json.dumps(panel.snapshot(), ensure_ascii=False)
                        self.wfile.write(f"data: {data}\n\n".encode())
                    else:
                        self.wfile.write(b": viu\n\n")
                    self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError, OSError):
                pass
            finally:
                streams.release()

        def do_GET(self):
            path = self.path.split("?")[0]
            if os_only:
                self._send(404, b"nu exista\n", "text/plain; charset=utf-8")
            elif path == "/evenimente":
                self._stream()
            elif path in ("/", "/index.html"):
                self._send(200, page, "text/html; charset=utf-8")
            elif path == "/stare.json":
                self._send(200, json.dumps(panel.snapshot(), ensure_ascii=False).encode(), "application/json")
            else:
                self._send(404, b"nu exista\n", "text/plain; charset=utf-8")

        def log_message(self, fmt, *args):  # no client addresses in the TUF log
            pass
    return H


def tailscale_address():
    try:
        out = subprocess.run(["tailscale", "ip", "-4"], capture_output=True, text=True, timeout=10).stdout.split()
        return out[0] if out else None
    except (OSError, subprocess.SubprocessError):
        return None


def gh_token():
    try:
        return subprocess.run(["gh", "auth", "token"], capture_output=True, text=True, timeout=10).stdout.strip() or None
    except (OSError, subprocess.SubprocessError):
        return None


def main(argv=None):
    ap = argparse.ArgumentParser(description="Panoul live al Cyber Universe OS (P6-TUF-01)")
    ap.add_argument("--adresa", help="adresa pe care asculta (implicit: adresa Tailscale a TUF)")
    ap.add_argument("--port", type=int, default=8765)
    ap.add_argument("--dosar", help="citeste fisierele hub-ului dintr-un dosar local (teste), nu din GitHub")
    ap.add_argument("--o-data", action="store_true", help="o singura citire, tipareste /stare.json si iese")
    ap.add_argument("--adresa-os", help="pasul 3: adresa pe care primeste starile OS-ului (reteaua de acasa; QEMU: 127.0.0.1)")
    ap.add_argument("--port-os", type=int, default=8766)
    ap.add_argument("--cheie", default=DEFAULT_KEY, help="cheia panoului (aceiasi octeti ca /usb/hub/panou.cheie)")
    ap.add_argument("--fara-local", action="store_true",
                    help="nu asculta si pe 127.0.0.1 (implicit: pagina si pe TUF insusi, http://127.0.0.1:<port>/)")
    ap.add_argument("--test-os", action="store_true", help="testul QEMU `panou`: doar primirea, cheia de test, 127.0.0.1:18460")
    a = ap.parse_args(argv)

    if a.test_os:
        panel = Panel(Hub(a.dosar or os.path.join(HERE, "test-date")))
        receiver = OsReceiver(TEST_KEY, panel, accept_limit=TEST_ACCEPT)
        srv = ThreadingHTTPServer(("127.0.0.1", TEST_PORT), make_handler(panel, b"", receiver, os_only=True))
        print(f"panou --test-os: primesc starile pe 127.0.0.1:{TEST_PORT}, {TEST_ACCEPT} apoi 410", flush=True)
        srv.serve_forever()
        return 0

    token = None if a.dosar else gh_token()  # None: asked again at every poll (Hub.get)
    panel = Panel(Hub(a.dosar, token))
    panel.poll()
    if a.o_data:
        print(json.dumps(panel.snapshot(), ensure_ascii=False, indent=1))
        return 0

    addr = a.adresa or tailscale_address()
    if not addr:
        sys.exit("panou: nu gasesc adresa Tailscale (tailscale ip -4); dati --adresa")
    if addr in ("0.0.0.0", "::", ""):
        sys.exit("panou: refuz sa ascult pe toate interfetele")
    with open(os.path.join(HERE, "pagina", "index.html"), "rb") as f:
        page = f.read()

    def loop():
        while True:
            time.sleep(POLL_S)
            panel.poll()
    threading.Thread(target=loop, daemon=True).start()
    receiver = None
    if a.adresa_os:
        if a.adresa_os in ("0.0.0.0", "::", ""):
            sys.exit("panou: refuz sa primesc starile pe toate interfetele")
        try:
            with open(a.cheie, "rb") as f:
                key = f.read()
        except OSError:
            sys.exit(f"panou: cheia {a.cheie} lipseste (aceiasi octeti ca /usb/hub/panou.cheie)")
        if len(key) < 32:
            sys.exit("panou: cheia e prea scurta (cel putin 32 de octeti)")
        receiver = OsReceiver(key, panel)
        os_srv = ThreadingHTTPServer((a.adresa_os, a.port_os), make_handler(panel, page, receiver, os_only=True))
        threading.Thread(target=os_srv.serve_forever, daemon=True).start()
        print(f"panou: primesc starile OS-ului pe portul {a.port_os}", flush=True)
    srv = ThreadingHTTPServer((addr, a.port), make_handler(panel, page))
    # The laptop itself: its own name ("tuf") resolves to 127.0.1.1 and a browser with its own VPN / DNS does not ask
    # Tailscale, so the page is also on the loopback address (only programs on TUF reach it).
    if not a.fara_local and addr != "127.0.0.1":
        local = ThreadingHTTPServer(("127.0.0.1", a.port), make_handler(panel, page))
        threading.Thread(target=local.serve_forever, daemon=True).start()
        print(f"panou: si pe http://127.0.0.1:{a.port}/ (doar de pe TUF)", flush=True)
    print(f"panou: ascult pe portul {srv.server_address[1]} (interfata Tailscale)", flush=True)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
