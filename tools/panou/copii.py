"""P6-TUF-41 step 3 (coada #39 of the TUF lab): the backups' TUF half. The OS sends each new copy (already encrypted
with the copies' key, never with the vault in it) to the panel's OS listener in pieces of 1 MiB:

    POST /os/copii/bucata   body = the bytes at X-Cyber-Pozitie of the copy X-Cyber-Copie (X-Cyber-Total bytes),
                            X-Cyber-Semnatura = HMAC(transport key, "cyber-copii-1 bucata <name> <pos> <total>\\n" + body)
    POST /os/copii/gata     {"nume", "total", "sha256"}, signed over "cyber-copii-1 gata\\n" + body;
                            the panel checks the whole copy and answers 200 with its SHA-256

The transport key is HMAC-SHA-256(copii.cheie, "cyber-copii-1 transport"). Pieces come in order (each at the size the
file has so far; position 0 starts again). The check at "gata" opens the copy (ChaCha20-Poly1305 per piece, the format
of kernel/src/shell/copii.rs), reads the tar in it: CUPRINS.txt first with its own sum, every file against its SHA-256,
GATA.txt last; the vault and the black list (firmware/, *.cheie, github.token, cyber.rw) refused. Only then the copy
gets its name in ~/CyberCopii/. Kept like on the stick: the newest 7 and one a week for 4 weeks; the rest goes to
~/CyberCopii/.cos/. Once a week the newest copy is checked again (the "probe"); a failure is announced in the page.
"""
import datetime, hashlib, hmac, io, json, os, re, shutil, tarfile, threading, time

MAGIC, HEADER, TAG = b"CYBCOPI1", 32, 16
PIECE = 256 * 1024
UPLOAD_PIECE = 1024 * 1024
MAX_COPY = 4 * 1024 * 1024 * 1024
DEFAULT_KEY = os.path.expanduser("~/.config/cyber-panou/copii.cheie")
DEFAULT_DIR = os.path.expanduser("~/CyberCopii")
NAME = re.compile(r"^copie-(\d{8})-(\d{6})(-\d+)?\.cc$")
PROBE_S = 7 * 24 * 3600
TEST_KEY = b"cheie-de-test-copii-cyber-universe-0123456789"


def transport_key(master):
    return hmac.new(master, b"cyber-copii-1 transport", "sha256").digest()


def piece_signature(tkey, name, pos, total, body):
    return hmac.new(tkey, f"cyber-copii-1 bucata {name} {pos} {total}\n".encode() + body, "sha256").hexdigest()


def done_signature(tkey, body):
    return hmac.new(tkey, b"cyber-copii-1 gata\n" + body, "sha256").hexdigest()


def excluded(rel):
    """The black list of kernel/src/shell/copii.rs (`excluded`), plus the vault: never on TUF."""
    low = rel.lower()
    name = low.rsplit("/", 1)[-1]
    parts = low.split("/")
    return ("firmware" in parts or name.startswith("claude.cheie") or name in ("github.token", "cyber.rw")
            or name.endswith(".cheie") or parts[0] in ("copii", ".cos") or low == "seif.cus")


def seal_copy(master, plain, salt=None):
    """Encrypts a plain tar the way the OS does (for the tests and for tools)."""
    from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
    header = MAGIC + (1).to_bytes(4, "big") + PIECE.to_bytes(4, "big") + (salt or os.urandom(16))
    aead = ChaCha20Poly1305(hmac.new(master, b"cyber-copii-1 cheie" + header[16:32], "sha256").digest())
    pieces = [plain[i:i + PIECE] for i in range(0, len(plain), PIECE)] or [b""]
    out = [header]
    for n, p in enumerate(pieces):
        out.append(aead.encrypt(bytes(4) + n.to_bytes(8, "big"), p, header + bytes([n == len(pieces) - 1])))
    return b"".join(out)


def open_copy(path, master, out):
    """Decrypts the copy at `path` into the file object `out`; ValueError when a piece does not check."""
    from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305
    size = os.path.getsize(path)
    with open(path, "rb") as f:
        header = f.read(HEADER)
        if len(header) != HEADER or header[:8] != MAGIC or int.from_bytes(header[8:12], "big") != 1 \
                or int.from_bytes(header[12:16], "big") != PIECE:
            raise ValueError("nu e o copie Cyber (antet gresit)")
        aead = ChaCha20Poly1305(hmac.new(master, b"cyber-copii-1 cheie" + header[16:32], "sha256").digest())
        at, n = HEADER, 0
        while at < size:
            chunk = f.read(min(PIECE + TAG, size - at))
            if len(chunk) < TAG:
                raise ValueError(f"bucata {n} trunchiata")
            last = at + len(chunk) == size
            try:
                out.write(aead.decrypt(bytes(4) + n.to_bytes(8, "big"), chunk, header + bytes([1 if last else 0])))
            except Exception:
                raise ValueError(f"bucata {n} nu se verifica (cheie gresita sau copie stricata)")
            at += len(chunk)
            n += 1


def check_copy(path, master):
    """Opens and checks a copy: -> {"fisiere", "octeti"}; ValueError with the reason."""
    folder = os.path.dirname(path)
    tmp = os.path.join(folder, "." + os.path.basename(path) + ".tar")
    try:
        with open(tmp, "wb") as t:
            open_copy(path, master, t)
        with tarfile.open(tmp, "r:") as tar:
            members = [m for m in tar.getmembers() if m.isfile()]
            if not members or members[0].name != "CUPRINS.txt":
                raise ValueError("primul fisier nu e CUPRINS.txt")
            if members[-1].name != "GATA.txt":
                raise ValueError("copie neterminata (fara GATA.txt)")
            text = tar.extractfile(members[0]).read().decode("utf-8")
            at = text.rfind("# suma: ")
            if at < 0 or text[at + 8:].strip() != hashlib.sha256(text[:at].encode()).hexdigest():
                raise ValueError("CUPRINS.txt: suma lui nu se potriveste")
            want = []
            for line in text[:at].splitlines():
                if line.startswith("#"):
                    continue
                s, size, rel = line.split(" ", 2)
                want.append((s, int(size), rel))
            files = members[1:-1]
            if [(m.name, m.size) for m in files] != [(w[2], w[1]) for w in want]:
                raise ValueError("fisierele nu se potrivesc cu cuprinsul")
            total = 0
            for m, (s, size, rel) in zip(files, want):
                if excluded(rel) or rel.startswith("/") or ".." in rel.split("/"):
                    raise ValueError(f"{rel} nu are ce cauta pe TUF")
                h = hashlib.sha256()
                src = tar.extractfile(m)
                for block in iter(lambda: src.read(1 << 20), b""):
                    h.update(block)
                if h.hexdigest() != s:
                    raise ValueError(f"{rel}: suma SHA-256 nu se potriveste")
                total += size
            return {"fisiere": len(files), "octeti": total}
    except (tarfile.TarError, UnicodeDecodeError) as e:
        raise ValueError(f"arhiva nu se citeste: {e}")
    finally:
        if os.path.exists(tmp):
            os.remove(tmp)


def day_of(name):
    m = NAME.match(name)
    if not m:
        return None
    d = m.group(1)
    return datetime.date(int(d[:4]), int(d[4:6]), int(d[6:8])).toordinal()


def to_drop(names, keep, weeks, today):
    """The same rule as `to_drop` in kernel/src/shell/copii.rs (`today`: date.toordinal())."""
    kept = list(reversed(names))[:keep]
    week = lambda d: (d - 1) // 7  # ordinal 1 = Monday 1 Jan of year 1
    this = week(today)
    for w in range(this - weeks, this):
        if any(day_of(n) is not None and week(day_of(n)) == w for n in kept):
            continue
        for n in reversed(names):
            if day_of(n) is not None and week(day_of(n)) == w:
                kept.append(n)
                break
    return [n for n in names if n not in kept]


class Copies:
    def __init__(self, master, folder=DEFAULT_DIR, keep=7, weeks=4, clock=time.time, max_copy=MAX_COPY):
        if len(master) < 32:
            raise ValueError("cheia copiilor e prea scurta (cel putin 32 de octeti)")
        self.master, self.tkey, self.folder = master, transport_key(master), folder
        self.keep, self.weeks, self.clock, self.max_copy = keep, weeks, clock, max_copy
        self.lock = threading.Lock()
        self.meta_path = os.path.join(folder, "copii.json")
        self.meta = {"copii": {}, "proba": None}
        try:
            with open(self.meta_path, encoding="utf-8") as f:
                v = json.load(f)
            self.meta.update(v if isinstance(v, dict) else {})
        except (OSError, ValueError):
            pass
        self.on_change = None
        self.announce = None  # P6-TUF-38: a failed probe or a refused copy goes to the page's notices

    def _save(self):
        os.makedirs(self.folder, exist_ok=True)
        with open(self.meta_path + ".nou", "w", encoding="utf-8") as f:
            json.dump(self.meta, f, ensure_ascii=False)
        os.replace(self.meta_path + ".nou", self.meta_path)

    def names(self):
        try:
            return sorted(n for n in os.listdir(self.folder) if NAME.match(n))
        except OSError:
            return []

    def piece(self, name, pos, total, body, signature):
        """-> (HTTP code, text)."""
        try:
            pos, total = int(pos), int(total)
        except (TypeError, ValueError):
            return 400, "pozitie sau total gresit"
        if not NAME.match(name or ""):
            return 400, "nume de copie gresit"
        if not hmac.compare_digest(piece_signature(self.tkey, name, pos, total, body), (signature or "").strip().lower()):
            return 403, "semnatura gresita"
        if not 0 < total <= self.max_copy or pos < 0 or pos + len(body) > total:
            return 413, "copie prea mare sau bucata in afara ei"
        with self.lock:
            os.makedirs(self.folder, exist_ok=True)
            part = os.path.join(self.folder, name + ".nou")
            have = os.path.getsize(part) if os.path.exists(part) else 0
            if pos != 0 and pos != have:
                return 409, f"astept pozitia {have}"
            with open(part, "wb" if pos == 0 else "ab") as f:
                f.write(body)
        return 200, f"am {pos + len(body)} din {total}"

    def done(self, body, signature):
        """-> (HTTP code, text): the whole copy checked, then kept under its name."""
        if not hmac.compare_digest(done_signature(self.tkey, body), (signature or "").strip().lower()):
            return 403, "semnatura gresita"
        try:
            v = json.loads(body.decode("utf-8"))
            name, total, want = v["nume"], int(v["total"]), str(v["sha256"]).lower()
        except (ValueError, KeyError, TypeError, UnicodeDecodeError):
            return 400, "forma gresita"
        if not NAME.match(name):
            return 400, "nume de copie gresit"
        with self.lock:
            part = os.path.join(self.folder, name + ".nou")
            if not os.path.exists(part) or os.path.getsize(part) != total:
                return 409, "copia nu a sosit intreaga"
            h = hashlib.sha256()
            with open(part, "rb") as f:
                for block in iter(lambda: f.read(1 << 20), b""):
                    h.update(block)
            got = h.hexdigest()
            if got != want:
                os.remove(part)
                return 422, "suma copiei nu se potriveste (o trimit din nou)"
            try:
                info = check_copy(part, self.master)
            except ValueError as e:
                os.remove(part)
                if self.announce:
                    self.announce("copii", f"O copie de rezervă trimisă de OS a fost refuzată pe TUF: {e}")
                return 422, f"copie refuzata: {e}"
            final = os.path.join(self.folder, name)
            if os.path.exists(final):
                self._trash(name)
            os.replace(part, final)
            self.meta["copii"][name] = {"ora_s": self.clock(), "octeti": total, "fisiere": info["fisiere"], "sha256": got}
            gone = self._rotate()
            self._save()
        if self.on_change:
            self.on_change()
        return 200, got + (f" (in cos: {', '.join(gone)})" if gone else "")

    def _trash(self, name):
        d = os.path.join(self.folder, ".cos", time.strftime("%Y%m%d-%H%M%S", time.localtime(self.clock())))
        os.makedirs(d, exist_ok=True)
        dest = os.path.join(d, name)
        k = 2
        while os.path.exists(dest):
            dest = os.path.join(d, f"{name}.{k}")
            k += 1
        shutil.move(os.path.join(self.folder, name), dest)
        self.meta["copii"].pop(name, None)

    def _rotate(self):
        today = datetime.date.fromtimestamp(self.clock()).toordinal()
        gone = to_drop(self.names(), self.keep, self.weeks, today)
        for n in gone:
            self._trash(n)
        return gone

    def probe(self, force=False):
        """The weekly probe: the newest copy opened and checked again. -> the result, or None when not due."""
        last = self.meta.get("proba") or {}
        if not force and last.get("ora_s") and self.clock() - last["ora_s"] < PROBE_S:
            return None
        names = self.names()
        if not names:
            return None
        newest = names[-1]
        try:
            info = check_copy(os.path.join(self.folder, newest), self.master)
            res = {"ora_s": self.clock(), "copie": newest, "bun": True, "text": f"{info['fisiere']} fisiere, toate sumele bune"}
        except ValueError as e:
            res = {"ora_s": self.clock(), "copie": newest, "bun": False, "text": str(e)}
            if self.announce:
                self.announce("copii", f"Proba săptămânală a copiilor de rezervă a PICAT pe {newest}: {e}")
        with self.lock:
            self.meta["proba"] = res
            self._save()
        if self.on_change:
            self.on_change()
        return res

    def snapshot(self):
        with self.lock:
            names = self.names()
            return {"dosar": self.folder.replace(os.path.expanduser("~"), "~"),
                    "copii": [dict(self.meta["copii"].get(n, {}), nume=n) for n in reversed(names)],
                    "proba": self.meta.get("proba")}
