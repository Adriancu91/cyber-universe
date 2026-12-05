#!/usr/bin/env python3
"""P6-TUF-35: the file sync between the OS (`/usb/sincron/`) and TUF (`~/CyberSync/`), TUF's half.

The OS always starts a round; nothing connects into the OS. Every request and answer is sealed with
ChaCha20-Poly1305 under the sync key (its own key: not the panel's state key, not the command key):

    body      = nonce (12 bytes) || ciphertext || tag (16 bytes)
    plaintext = header (JSON, one line) "\\n" payload (file bytes, may be empty)
    aad       = "cyber-sinc-1 <path>" for a request, "cyber-sinc-1 raspuns <path> <hex of the request's nonce>"
                for an answer (P6-358: an answer fits only the request it answers, so an old one sent again is refused)
    aead key  = HMAC-SHA-256(<bytes of sinc.cheie>, "cyber-sinc-1 cheie")

A round: `lista` (the OS's files with SHA-256; the answer says what to send, what to take, what to delete on the OS
and gives a round token), then `trimite` / `ia` in pieces of at most 256 KiB, then `gata` (the base is updated with
what both sides now hold). Requests of a round carry the token and a number that must grow, so an old request sent
again is refused; a `lista` sent again only gets a fresh plan, sealed.

The three-way compare (OS, TUF, base = the sums at the last round) moves one-sided changes; a change on both sides is
a conflict (nothing overwritten); a deletion is never copied by itself: it waits for a click in the panel.
Nothing is lost: what is replaced or deleted goes to `<dosar>/.sinc-cos/<ora>/` first.

Ideas from the public documentation of sync tools (three-way compare against a base, as Unison and Syncthing do);
the code is ours.
"""
import hashlib, hmac, json, os, secrets, shutil, stat, threading, time

FORM = "cyber-sinc-1"
CHUNK = 256 * 1024
MAX_FILE = 64 << 20
MAX_FILES = 2000
MAX_ROUND = 1 << 30
MAX_LIST = 1 << 20          # the `lista` request
MAX_REQUEST = CHUNK + 4096  # a `trimite` piece with its header
ROUND_S = 15 * 60           # a round token lives this long
CHOICES = ("os", "tuf", "amandoua", "sterge", "pune", "anuleaza")
YELLOW = ("os", "tuf", "sterge")  # these overwrite or delete: the page asks "Sigur?" first

DEFAULT_DIR = os.path.expanduser("~/CyberSync")
DEFAULT_KEY = os.path.expanduser("~/.config/cyber-panou/sinc.cheie")
DEFAULT_STATE = os.path.expanduser("~/.local/share/cyber-panou/sinc")
TEST_KEY = b"cheie-de-test-sincronizare-cyber-universe-0123456789"


class Refused(Exception):
    """A request refused; the text goes back to the OS (no secrets in it)."""

    def __init__(self, code, why):
        super().__init__(why)
        self.code, self.why = code, why


def aead_key(raw):
    return hmac.new(raw, (FORM + " cheie").encode(), hashlib.sha256).digest()


def seal(key, aad, header, payload=b""):
    from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
    nonce = secrets.token_bytes(12)
    plain = json.dumps(header, ensure_ascii=False, separators=(",", ":")).encode() + b"\n" + payload
    return nonce + ChaCha20Poly1305(key).encrypt(nonce, plain, aad.encode())


def answer_aad(path, request):
    """The aad of the answer to `request` (P6-358): bound to the request's nonce, so an answer recorded from an
    earlier request (an old plan, an old piece of a file) cannot be passed off as the answer to a new one."""
    return f"{FORM} raspuns {path} {request[:12].hex()}"


def unseal(key, aad, body):
    """(header dict, payload bytes); Refused(403) when the seal is wrong."""
    from cryptography.exceptions import InvalidTag
    from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
    if len(body) < 12 + 16:
        raise Refused(403, "pecete gresita")
    try:
        plain = ChaCha20Poly1305(key).decrypt(body[:12], body[12:], aad.encode())
    except InvalidTag:
        raise Refused(403, "pecete gresita")
    head, _, payload = plain.partition(b"\n")
    try:
        h = json.loads(head.decode("utf-8"))
    except (ValueError, UnicodeDecodeError):
        raise Refused(400, "antet gresit")
    if not isinstance(h, dict):
        raise Refused(400, "antet gresit")
    return h, payload


def safe_rel(rel):
    """A relative path inside the sync folder, or Refused(400): no absolute path, no `..`, no `\\`, no `.sinc*`,
    no `*.sinc-nou` (P6-358: the OS's name for a file being taken)."""
    if not isinstance(rel, str) or not 0 < len(rel.encode()) <= 255 or "\\" in rel or "\0" in rel or rel.startswith("/"):
        raise Refused(400, "cale gresita")
    parts = rel.split("/")
    for p in parts:
        if p in ("", ".", "..") or p.startswith(".sinc") or p == ".cos" or p.endswith(".sinc-nou"):
            raise Refused(400, "cale gresita")
    return rel


def sha_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def plan(os_files, tuf_files, base, choices):
    """The three-way compare. `os_files` / `tuf_files`: path -> sha; `base`: path -> sha at the last round; `choices`:
    path -> the click in the panel. Returns a dict of lists: trimite (OS -> TUF), ia (TUF -> OS), sterge_os,
    sterge_tuf, amandoua (keep TUF's copy as "name (TUF).ext", then send), conflicte, sters_pe_os, sters_pe_tuf,
    la_fel (both hold the same: only the base moves)."""
    out = {k: [] for k in ("trimite", "ia", "sterge_os", "sterge_tuf", "amandoua", "conflicte", "sters_pe_os",
                           "sters_pe_tuf", "la_fel")}
    for p in sorted(set(os_files) | set(tuf_files) | set(base)):
        o, t, b, c = os_files.get(p), tuf_files.get(p), base.get(p), choices.get(p)
        if o == t:
            out["la_fel"].append(p)
        elif b == t:  # only the OS changed
            if o is not None:
                out["trimite"].append(p)
            elif c == "sterge":
                out["sterge_tuf"].append(p)
            elif c == "pune":
                out["ia"].append(p)
            else:
                out["sters_pe_os"].append(p)
        elif b == o:  # only TUF changed
            if t is not None:
                out["ia"].append(p)
            elif c == "sterge":
                out["sterge_os"].append(p)
            elif c == "pune":
                out["trimite"].append(p)
            else:
                out["sters_pe_tuf"].append(p)
        elif c == "os":
            out["trimite" if o is not None else "sterge_tuf"].append(p)
        elif c == "tuf":
            out["ia" if t is not None else "sterge_os"].append(p)
        elif c == "amandoua" and o is not None and t is not None:
            out["amandoua"].append(p)
        else:
            out["conflicte"].append(p)
    return out


def tuf_copy_name(rel):
    """"a/b.txt" -> "a/b (TUF).txt"."""
    head, _, name = rel.rpartition("/")
    stem, dot, ext = name.rpartition(".")
    new = f"{stem} (TUF).{ext}" if dot and stem else f"{name} (TUF)"
    return f"{head}/{new}" if head else new


class Sync:
    """TUF's half: the folder, the base, the clicks, the round in progress and what the panel shows."""

    def __init__(self, raw_key, root=DEFAULT_DIR, state_dir=DEFAULT_STATE, max_file=MAX_FILE, clock=time.time):
        if len(raw_key) < 32:
            raise ValueError("cheia sincronizarii e prea scurta (cel putin 32 de octeti)")
        self.key, self.root, self.state_dir = aead_key(raw_key), os.path.realpath(root), state_dir
        self.max_file, self.clock, self.lock = max_file, clock, threading.RLock()
        os.makedirs(self.root, exist_ok=True)
        os.makedirs(self.state_dir, exist_ok=True)
        self.base = self._load("baza.json")
        self.choices = self._load("alegeri.json")
        self.sums = {}  # path -> (size, mtime_ns, sha): no new sum for an unchanged file
        self.round = None
        self.view = {"ultima_runda": None, "conflicte": [], "sters_pe_os": [], "sters_pe_tuf": [], "sarite": [],
                     "alegeri": dict(self.choices)}
        self.on_change = None

    # ---------- small files of the state ----------
    def _load(self, name):
        try:
            with open(os.path.join(self.state_dir, name), encoding="utf-8") as f:
                v = json.load(f)
            return {k: x for k, x in v.items() if isinstance(k, str) and isinstance(x, str)} if isinstance(v, dict) else {}
        except (OSError, ValueError):
            return {}

    def _save(self, name, v):
        path = os.path.join(self.state_dir, name)
        with open(path + ".nou", "w", encoding="utf-8") as f:
            json.dump(v, f, ensure_ascii=False, indent=0, sort_keys=True)
        os.replace(path + ".nou", path)

    # ---------- the folder on TUF ----------
    def _abs(self, rel):
        """The real path of `rel`, refusing a symlink anywhere on the way and anything outside the folder."""
        safe_rel(rel)
        cur = self.root
        for part in rel.split("/"):
            cur = os.path.join(cur, part)
            try:
                if stat.S_ISLNK(os.lstat(cur).st_mode):
                    raise Refused(400, "legatura simbolica")
            except FileNotFoundError:
                break
        full = os.path.join(self.root, *rel.split("/"))
        if os.path.commonpath([self.root, os.path.realpath(os.path.dirname(full))]) != self.root:
            raise Refused(400, "cale in afara dosarului")
        return full

    def tuf_files(self):
        """path -> (size, sha) of every regular file in the folder (no symlinks, no `.sinc*`)."""
        out, seen = {}, set()
        for d, dirs, files in os.walk(self.root, followlinks=False):
            dirs[:] = [x for x in dirs if not x.startswith(".sinc") and not os.path.islink(os.path.join(d, x))]
            for name in files:
                full = os.path.join(d, name)
                rel = os.path.relpath(full, self.root).replace(os.sep, "/")
                try:
                    safe_rel(rel)
                    st = os.lstat(full)
                except (Refused, OSError):
                    continue
                if not stat.S_ISREG(st.st_mode):
                    continue
                seen.add(rel)
                old = self.sums.get(rel)
                if old and old[0] == st.st_size and old[1] == st.st_mtime_ns:
                    out[rel] = (st.st_size, old[2])
                    continue
                try:
                    sha = sha_file(full)
                except OSError:
                    continue
                self.sums[rel] = (st.st_size, st.st_mtime_ns, sha)
                out[rel] = (st.st_size, sha)
        for gone in set(self.sums) - seen:
            del self.sums[gone]
        return out

    def _trash(self, rel):
        """Moves the TUF file `rel` into `.sinc-cos/<time>/rel` (nothing is lost)."""
        src = self._abs(rel)
        if not os.path.lexists(src):
            return
        stamp = time.strftime("%Y%m%d-%H%M%S", time.localtime(self.clock()))
        dst = os.path.join(self.root, ".sinc-cos", stamp, *rel.split("/"))
        n, free = 1, dst
        while os.path.lexists(free):  # two versions of one file in the same second: both kept
            free, n = f"{dst}.{n}", n + 1
        os.makedirs(os.path.dirname(free), exist_ok=True)
        os.replace(src, free)
        self.sums.pop(rel, None)

    # ---------- the panel ----------
    def choose(self, rel, choice):
        """A click in the panel: (code, answer)."""
        if choice not in CHOICES:
            return 400, {"stare": "REFUZAT", "motiv": "alegere necunoscuta"}
        with self.lock:
            waiting = set(self.view["conflicte_cai"] if "conflicte_cai" in self.view else ())
            waiting |= {x["cale"] for x in self.view["sters_pe_os"]} | {x["cale"] for x in self.view["sters_pe_tuf"]}
            if rel not in waiting and rel not in self.choices:
                return 404, {"stare": "REFUZAT", "motiv": "fisierul nu asteapta nicio alegere"}
            if choice == "anuleaza":
                self.choices.pop(rel, None)
            else:
                self.choices[rel] = choice
            self._save("alegeri.json", self.choices)
            self.view["alegeri"] = dict(self.choices)
        self._changed()
        return 200, {"stare": "ALES", "cale": rel, "alege": choice, "mesaj": "se aplica la runda urmatoare"}

    def snapshot(self):
        with self.lock:
            v = {k: x for k, x in self.view.items() if k != "conflicte_cai"}
            v["dosar"] = "~/" + os.path.relpath(self.root, os.path.expanduser("~")) if self.root.startswith(os.path.expanduser("~")) else self.root
            v["in_lucru"] = self.round is not None and self.clock() - self.round["de_la"] < ROUND_S
            return v

    def _changed(self):
        if self.on_change:
            self.on_change()

    # ---------- the requests from the OS ----------
    def handle(self, path, body):
        """One sealed request -> (code, body). Errors before the seal is checked are plain text."""
        op = path.rsplit("/", 1)[-1]
        if op not in ("lista", "trimite", "ia", "gata"):
            return 404, b"nu exista\n"
        try:
            h, payload = unseal(self.key, f"{FORM} {path}", body)
            if h.get("forma") != FORM or h.get("op") != op:
                raise Refused(400, "forma gresita")
            with self.lock:
                out, data = getattr(self, "_" + op)(h, payload)
            self._changed()
            return 200, seal(self.key, answer_aad(path, body), out, data)
        except Refused as e:
            return e.code, (e.why + "\n").encode()

    def _check_round(self, h):
        r = self.round
        if r is None or h.get("runda") != r["runda"] or self.clock() - r["de_la"] > ROUND_S:
            raise Refused(409, "runda necunoscuta sau expirata")
        nr = h.get("nr")
        if not isinstance(nr, int) or nr <= r["nr"]:
            raise Refused(409, "cerere repetata")
        r["nr"] = nr
        return r

    def _lista(self, h, _):
        if h.get("ocupat"):
            raise Refused(423, "placa e ocupata: nicio runda acum")
        files = h.get("fisiere")
        if not isinstance(files, list) or len(files) > MAX_FILES:
            raise Refused(400, "lista gresita")
        os_files, os_size, skipped = {}, {}, []
        for f in files:
            if not (isinstance(f, list) and len(f) == 3 and isinstance(f[1], int) and isinstance(f[2], str)):
                raise Refused(400, "lista gresita")
            rel = safe_rel(f[0])
            if f[1] > self.max_file:
                skipped.append({"cale": rel, "motiv": "prea mare pe OS"})
                continue
            os_files[rel], os_size[rel] = f[2], f[1]
        tuf = self.tuf_files()
        tuf_files = {}
        for rel, (size, sha) in tuf.items():
            if size > self.max_file:
                skipped.append({"cale": rel, "motiv": "prea mare pe TUF"})
            else:
                tuf_files[rel] = sha
        for s in skipped:  # a skipped file is neither sent nor taken nor counted as deleted
            os_files.pop(s["cale"], None)
            tuf_files.pop(s["cale"], None)
        base = {k: v for k, v in self.base.items() if k not in {s["cale"] for s in skipped}}
        p = plan(os_files, tuf_files, base, self.choices)
        now = self.clock()

        # What TUF does at once: the deletions clicked "Sterge si pe TUF", the "Amandoua" copies.
        for rel in p["sterge_tuf"]:
            self._trash(rel)
            self.base.pop(rel, None)
            self.choices.pop(rel, None)
        for rel in p["amandoua"]:
            src, dst = self._abs(rel), self._abs(tuf_copy_name(rel))
            if not os.path.exists(dst):
                shutil.copy2(src, dst)
            self.choices.pop(rel, None)
            p["trimite"].append(rel)
        for rel in p["la_fel"]:
            if os_files.get(rel) is None:
                self.base.pop(rel, None)
            else:
                self.base[rel] = os_files[rel]
            self.choices.pop(rel, None)
        self._save("baza.json", self.base)
        self._save("alegeri.json", self.choices)

        budget, send, take = MAX_ROUND, [], []
        for rel in p["trimite"]:
            if budget >= os_size[rel]:
                budget -= os_size[rel]
                send.append(rel)
            else:
                skipped.append({"cale": rel, "motiv": "peste 1 GiB in runda asta (urmeaza runda viitoare)"})
        for rel in p["ia"]:
            size = tuf[rel][0]
            if budget >= size:
                budget -= size
                take.append([rel, size, tuf_files[rel]])
            else:
                skipped.append({"cale": rel, "motiv": "peste 1 GiB in runda asta (urmeaza runda viitoare)"})
        token = secrets.token_hex(16)
        self.round = {"runda": token, "nr": 0, "de_la": now,
                      "trimite": {rel: {"sha": os_files[rel], "peste": tuf_files.get(rel), "marime": os_size[rel]} for rel in send},
                      "ia": {t[0]: t[2] for t in take}, "sterge_os": {rel: self.base.get(rel) for rel in p["sterge_os"]},
                      "mutate_tuf": 0, "erori": []}
        brief = lambda rel: {"cale": rel, "os": (os_files.get(rel) or "")[:8], "tuf": (tuf_files.get(rel) or "")[:8]}
        self.view.update({
            "conflicte": [brief(r) for r in p["conflicte"]], "conflicte_cai": list(p["conflicte"]),
            "sters_pe_os": [{"cale": r} for r in p["sters_pe_os"]], "sters_pe_tuf": [{"cale": r} for r in p["sters_pe_tuf"]],
            "sarite": skipped, "alegeri": dict(self.choices),
            "runda_curenta": {"ora_s": now, "trimite": len(send), "ia": len(take), "sterge_os": len(p["sterge_os"]),
                              "sterse_tuf": len(p["sterge_tuf"])}})
        out = {"runda": token, "trimite": send, "ia": take, "sterge": p["sterge_os"], "conflicte": len(p["conflicte"]),
               "asteapta": len(p["sters_pe_os"]) + len(p["sters_pe_tuf"]), "sarite": len(skipped), "bucata": CHUNK}
        return out, b""

    def _trimite(self, h, payload):
        r = self._check_round(h)
        rel = h.get("cale")
        want = r["trimite"].get(rel)
        if want is None:
            raise Refused(400, "fisierul nu e de trimis in runda asta")
        at, size = h.get("de_la"), want["marime"]
        tmp = os.path.join(self.root, ".sinc-nou", hashlib.sha256(rel.encode()).hexdigest()[:24])
        if not isinstance(at, int) or at < 0 or len(payload) > CHUNK or at + len(payload) > size:
            raise Refused(400, "bucata gresita")
        os.makedirs(os.path.dirname(tmp), exist_ok=True)
        have = os.path.getsize(tmp) if os.path.exists(tmp) else 0
        if at == 0:
            have = 0
            open(tmp, "wb").close()
        if at != have:
            raise Refused(409, f"bucata la {at}, astept {have}")
        with open(tmp, "ab") as f:
            f.write(payload)
        if at + len(payload) < size:
            return {"ok": True, "gata": False}, b""
        if sha_file(tmp) != want["sha"]:
            os.remove(tmp)
            r["erori"].append([rel, "suma gresita"])
            raise Refused(422, "suma SHA-256 nu se potriveste")
        dst = self._abs(rel)
        now = self.tuf_files().get(rel)
        if (now[1] if now else None) != want["peste"]:
            os.remove(tmp)
            r["erori"].append([rel, "schimbat pe TUF in timpul rundei"])
            raise Refused(409, "fisierul s-a schimbat pe TUF in timpul rundei")
        if want["peste"] is not None:
            self._trash(rel)
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        os.replace(tmp, dst)
        self.base[rel] = want["sha"]
        self._save("baza.json", self.base)
        self.choices.pop(rel, None)
        del r["trimite"][rel]
        r["mutate_tuf"] += 1
        return {"ok": True, "gata": True}, b""

    def _ia(self, h, _):
        r = self._check_round(h)
        rel = h.get("cale")
        sha = r["ia"].get(rel)
        at = h.get("de_la")
        if sha is None or not isinstance(at, int) or at < 0:
            raise Refused(400, "fisierul nu e de luat in runda asta")
        path = self._abs(rel)
        try:
            size = os.path.getsize(path)
            with open(path, "rb") as f:
                f.seek(at)
                data = f.read(CHUNK)
        except OSError:
            raise Refused(410, "fisierul nu mai e pe TUF")
        return {"marime": size, "sha": sha, "de_la": at}, data

    def _gata(self, h, _):
        r = self._check_round(h)
        took, gone, errors = h.get("luate") or [], h.get("sterse") or [], h.get("erori") or []
        n_took = n_gone = 0
        for item in took:
            if isinstance(item, list) and len(item) == 2 and r["ia"].get(item[0]) == item[1]:
                self.base[item[0]] = item[1]
                self.choices.pop(item[0], None)
                n_took += 1
        for rel in gone:
            if isinstance(rel, str) and rel in r["sterge_os"]:
                self.base.pop(rel, None)
                self.choices.pop(rel, None)
                n_gone += 1
        self._save("baza.json", self.base)
        self._save("alegeri.json", self.choices)
        errs = [e for e in errors if isinstance(e, list) and len(e) == 2][:50] + r["erori"]
        last = {"ora_s": self.clock(), "spre_tuf": r["mutate_tuf"], "spre_os": n_took, "sterse_pe_os": n_gone,
                "sterse_pe_tuf": self.view.get("runda_curenta", {}).get("sterse_tuf", 0),
                "neterminate": len(r["trimite"]), "erori": [{"cale": str(e[0]), "motiv": str(e[1])} for e in errs]}
        self.view["ultima_runda"] = last
        self.view["alegeri"] = dict(self.choices)
        self.round = None
        text = (f"{last['spre_tuf']} spre TUF, {n_took} spre OS, {n_gone} sterse pe OS, "
                f"{len(self.view['conflicte'])} conflicte, {len(self.view['sters_pe_os']) + len(self.view['sters_pe_tuf'])} asteapta")
        return {"ok": True, "rezumat": text}, b""
