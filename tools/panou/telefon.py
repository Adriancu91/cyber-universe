#!/usr/bin/env python3
"""P6-TUF-83 (coada #82 of the TUF lab = A1 "telefon <-> OS"): files between the phone and the OS, through the panel.

The phone opens the panel (over Tailscale, as for everything else) and:
  - sends a picture or a file: `POST /panou/telefon/trimite` (the bytes as the body, the name in `X-Cyber-Nume`,
    URL-encoded, plus `X-Cyber-Panou: 1`). It lands ONLY in `~/CyberSync/primite/`, never anywhere else; the existing
    sync (P6-TUF-35, sealed, started by the OS) carries it to `/usb/sincron/primite/` on the stick;
  - takes what the OS left in `/usb/sincron/trimise/` (synced to `~/CyberSync/trimise/`): `GET /telefon/fisier/<name>`.

Rules (the queue's): only into `primite/`; at most `MAX_FILE` a file and `MAX_TOTAL` in the folder; the name is cut to
its last part and cleaned (no paths, no hidden names, no control characters); a name already there gets " (2)", " (3)"
… (nothing is overwritten); the file is written whole first (a hidden `.sinc-…` name the sync skips) and only then gets
its name; never an executable bit; nothing runs it, on TUF or in the OS (the OS's sync only stores files).
Every received file goes into the panel's journal.

Python 3 standard library only; our own code. Idea: the "send to device" buttons of file-sharing apps.
"""
import os, re, secrets, stat, threading, time, unicodedata

MAX_FILE = 25 << 20
MAX_TOTAL = 500 << 20
MAX_NAME = 100
IN_DIR = "primite"
OUT_DIR = "trimise"
# Names a phone might send that only mean "run me" on some system: kept, but the list marks them.
PROGRAM_EXT = (".exe", ".bat", ".cmd", ".com", ".msi", ".ps1", ".sh", ".apk", ".elf", ".jar", ".vbs", ".scr")


class Refused(Exception):
    def __init__(self, code, why):
        super().__init__(why)
        self.code, self.why = code, why


def clean_name(raw):
    """The last part of `raw`, cleaned; Refused(400) when nothing usable is left."""
    if not isinstance(raw, str):
        raise Refused(400, "numele lipseste")
    name = unicodedata.normalize("NFC", raw.replace("\\", "/").split("/")[-1])
    name = "".join(c for c in name if unicodedata.category(c)[0] != "C")  # no control or invisible format characters
    name = re.sub(r"\s+", " ", name).strip().lstrip(".").strip()
    if len(name) > MAX_NAME:
        stem, dot, ext = name.rpartition(".")
        name = (stem[: MAX_NAME - len(ext) - 1] + "." + ext) if dot and len(ext) <= 10 else name[:MAX_NAME]
    if not name or name in (".", ".."):
        raise Refused(400, "nume gresit")
    return name


class Phone:
    def __init__(self, root, max_file=MAX_FILE, max_total=MAX_TOTAL, journal=None, clock=time.time):
        self.root = root
        self.max_file, self.max_total = max_file, max_total
        self.journal = journal  # a function(text) or None
        self.clock = clock
        self.lock = threading.Lock()

    def _dir(self, which):
        d = os.path.join(self.root, which)
        os.makedirs(d, mode=0o755, exist_ok=True)
        if os.path.islink(d):
            raise Refused(500, "dosarul e o legatura: refuzat")
        return d

    @staticmethod
    def _files(d):
        out = []
        try:
            names = sorted(os.listdir(d))
        except OSError:
            return out
        for n in names:
            if n.startswith("."):
                continue
            full = os.path.join(d, n)
            try:
                st = os.lstat(full)
            except OSError:
                continue
            if stat.S_ISREG(st.st_mode):
                out.append({"nume": n, "marime": st.st_size, "ora": int(st.st_mtime),
                            "program": n.lower().endswith(PROGRAM_EXT)})
        return out

    def receive(self, raw_name, data):
        """Stores `data` as a new file in `primite/`; returns its name. Refused(...) otherwise."""
        name = clean_name(raw_name)
        if len(data) == 0:
            raise Refused(400, "fisier gol")
        if len(data) > self.max_file:
            raise Refused(413, f"prea mare: cel mult {self.max_file >> 20} MB")
        with self.lock:
            d = self._dir(IN_DIR)
            used = sum(f["marime"] for f in self._files(d))
            if used + len(data) > self.max_total:
                raise Refused(507, f"dosarul primite/ e plin ({self.max_total >> 20} MB): muta sau sterge ce ai primit")
            stem, dot, ext = name.rpartition(".")
            if not dot or not stem:
                stem, ext = name, ""
            final, k = name, 2
            while os.path.lexists(os.path.join(d, final)):
                final = f"{stem} ({k}){'.' + ext if ext else ''}"
                k += 1
            tmp = os.path.join(d, ".sinc-telefon-" + secrets.token_hex(6))
            fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0), 0o644)
            try:
                with os.fdopen(fd, "wb") as f:
                    f.write(data)
                    f.flush()
                    os.fsync(f.fileno())
                os.chmod(tmp, 0o644)  # never executable, whatever the umask
                os.rename(tmp, os.path.join(d, final))
            except BaseException:
                try:
                    os.unlink(tmp)
                except OSError:
                    pass
                raise
        if self.journal:
            self.journal(f"telefon: primit {final} ({len(data)} octeti) in {IN_DIR}/"
                         + (" - atentie: pare un program; nu se ruleaza" if final.lower().endswith(PROGRAM_EXT) else ""))
        return final

    def snapshot(self):
        return {"primite": self._files(os.path.join(self.root, IN_DIR)),
                "trimise": self._files(os.path.join(self.root, OUT_DIR)),
                "max_mb": self.max_file >> 20, "total_mb": self.max_total >> 20}

    def read_out(self, raw_name):
        """The bytes of `trimise/<name>` for the phone, or None (no paths, no hidden or linked files)."""
        try:
            name = clean_name(raw_name)
        except Refused:
            return None
        if name != raw_name:
            return None
        d = os.path.join(self.root, OUT_DIR)
        full = os.path.join(d, name)
        try:
            fd = os.open(full, os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0))
        except OSError:
            return None
        with os.fdopen(fd, "rb") as f:
            st = os.fstat(f.fileno())
            if not stat.S_ISREG(st.st_mode) or st.st_size > 64 << 20:
                return None
            return f.read()
