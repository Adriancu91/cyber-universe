"""P6-TUF-47 (coada #45 of the TUF lab): the OS's health report at boot, received by the live panel.

    POST /os/sanatate   {"forma": "cyber-sanatate-1", "ora", "pornit_s", "versiune",
                         "verificari": [{"nume", "nivel": "bun"|"atentie"|"rau", "detaliu"}, ...]}
                        X-Cyber-Semnatura = HMAC-SHA-256(panou.cheie, "cyber-sanatate-1\\n" + body)

The OS sends it once per boot, after its first state was taken (kernel/src/shell/sanatate.rs). The panel keeps the
newest report and a short history (one line per boot) in ~/.local/share/cyber-panou/sanatate.json, shows them in the
page and announces a boot with a "rau" row. Reads only: the panel never answers with anything but a status.
"""
import hmac, json, os, threading, time

FORM = "cyber-sanatate-1"
LEVELS = ("bun", "atentie", "rau")
MAX_BODY = 16 * 1024
MAX_CHECKS = 40
KEPT = 30
DEFAULT_PATH = os.path.expanduser("~/.local/share/cyber-panou/sanatate.json")


def signature(key, body):
    return hmac.new(key, FORM.encode() + b"\n" + body, "sha256").hexdigest()


def parse(body):
    """The report, checked; ValueError when the form is wrong."""
    v = json.loads(body.decode("utf-8"))
    if not isinstance(v, dict) or v.get("forma") != FORM:
        raise ValueError("forma")
    rows = v.get("verificari")
    if not isinstance(rows, list) or not 0 < len(rows) <= MAX_CHECKS:
        raise ValueError("verificari")
    out = []
    for r in rows:
        if not isinstance(r, dict) or r.get("nivel") not in LEVELS or not isinstance(r.get("nume"), str):
            raise ValueError("rand")
        out.append({"nume": r["nume"][:40], "nivel": r["nivel"], "detaliu": str(r.get("detaliu", ""))[:300]})
    return {"ora": str(v.get("ora", ""))[:40], "pornit_s": int(v.get("pornit_s", 0)), "versiune": str(v.get("versiune", ""))[:80],
            "verificari": out}


class Health:
    def __init__(self, path=None, clock=time.time):
        self.path, self.clock, self.lock = path, clock, threading.Lock()
        self.last, self.history = None, []
        self.on_change = None
        self.announce = None
        if path:
            try:
                with open(path, encoding="utf-8") as f:
                    v = json.load(f)
                self.last, self.history = v.get("ultimul"), list(v.get("istoric", []))[-KEPT:]
            except (OSError, ValueError, TypeError, AttributeError):
                pass

    def take(self, key, body, sig):
        """-> (HTTP code, short text)."""
        if not hmac.compare_digest(signature(key, body), (sig or "").strip().lower()):
            return 403, "semnatura gresita"
        try:
            r = parse(body)
        except (ValueError, TypeError, UnicodeDecodeError):
            return 400, "forma gresita"
        r["primit_s"] = self.clock()
        count = {lvl: sum(1 for x in r["verificari"] if x["nivel"] == lvl) for lvl in LEVELS}
        bad = [x for x in r["verificari"] if x["nivel"] == "rau"]
        with self.lock:
            self.last = r
            self.history.append({"primit_s": r["primit_s"], "ora": r["ora"], "versiune": r["versiune"],
                                 "bune": count["bun"], "atentie": count["atentie"], "rele": count["rau"],
                                 "rele_nume": [x["nume"] for x in bad]})
            self.history = self.history[-KEPT:]
            self._save()
        if bad and self.announce:
            self.announce("sanatate", "Pornirea OS-ului are probleme: " + "; ".join(f"{x['nume']}: {x['detaliu']}" for x in bad)[:280])
        if self.on_change:
            self.on_change()
        return 200, f"primit: {len(r['verificari'])} verificari, {count['rau']} rele, {count['atentie']} atentie"

    def _save(self):
        if not self.path:
            return
        try:
            os.makedirs(os.path.dirname(self.path), exist_ok=True)
            with open(self.path + ".nou", "w", encoding="utf-8") as f:
                json.dump({"ultimul": self.last, "istoric": self.history}, f, ensure_ascii=False)
            os.replace(self.path + ".nou", self.path)
        except OSError:
            pass

    def snapshot(self):
        with self.lock:
            return {"ultimul": self.last, "istoric": self.history[-10:][::-1]}
