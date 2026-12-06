#!/usr/bin/env python3
"""The live panel of Cyber Universe OS (P6-TUF-01, C-179 "panou"), served from the TUF laptop.

Step 2 (read-only, v0): every ~60 s the server reads what the OS already puts in the Cyber Hub
  - `live/os-agent.md` (os/live, else main) the on-board agent's raw state + Claude's summary (P6-389: every tour on
                                     branch os/live, on main only every ~30 min / at an alert),
  - `placa/COADA.md` (main)          the board queue and the newest lines of the board journal,
  - `placa/record.json` (main)       the official record (the centre, since 5 Dec 13:35) and the best with an option,
  - `live/<newest s-…>/puls.json`    the live channel's heartbeat (branch os/live, only while a session runs),
  - `live/telefon/stare.md`          the phone summary (branch os/live, when the OS made one),
with conditional requests (ETag: an unchanged file costs nothing against the GitHub limit), turns them into fields
and gives them to the page as `/stare.json`. Every field carries its age; IP and MAC addresses are hidden before
anything is shown.

The server listens only on the TUF's Tailscale address (found at start with `tailscale ip -4`, never written in code),
or on the address given with --adresa (tests: 127.0.0.1). It never binds to every interface.
The GitHub token is the one `gh` already keeps on TUF (`gh auth token`), held in memory only.

P6-TUF-03 (SARCINA-03, approved by the centre 5 Dec 12:38): the buttons. The page posts a command (`/panou/comanda`,
`/panou/kronos`; header `X-Cyber-Panou: 1`); red ones are refused here, yellow ones wait for "Da" (`/panou/confirma`,
a one-time token, 60 s); the OS takes them itself (`POST /os/comenzi`, after each state) in the live channel's form
`cyber-live-1`, signed with the separate key `panou-comenzi.cheie`, and posts the answer (`POST /os/raspuns`). The
kernel checks every level again. Every command goes to `~/.local/share/cyber-panou/jurnal-comenzi.txt`.

Python 3 standard library only; our own code (no frameworks). Ideas: status pages of hardware test farms
(cards, data age, red on silence) — see README.md.
"""
import argparse, collections, hmac, json, os, re, subprocess, sys, threading, time, urllib.error, urllib.parse, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import sinc  # P6-TUF-35: the file sync, TUF's half
import copii  # P6-TUF-41: the backups, TUF's half
import sanatate  # P6-TUF-47: the health report at boot
import telefon  # P6-TUF-83: files between the phone and the OS (through the sync)

HUB = "Adriancu91/Cyber-hub"
# The Kronos executor's queue (read only, as the command centre allowed on 5 Dec 09:00): its newest task lines.
KRONOS_REPO = "Adriancu91/cyberspace"
KRONOS_QUEUE = "plan/coada.md"
API = "https://api.github.com"
POLL_S = 60
# A source that has not changed for this long is shown as silent ("OS-ul nu mai trimite").
STALE_S = 5 * 60
# While a test row boots the OS is quiet; the panel says "pornește" (yellow) for this long before "nu mai trimite" (red).
BOOT_QUIET_S = 15 * 60
MAX_FILE = 4 * 1024 * 1024  # the Kronos queue alone is ~1 MiB
# The sources written by the OS itself (the others are written by the command centre).
OS_SOURCES = ("agent", "puls", "os")  # the WORKSTATION's OS (hub + the home network); never the one in QEMU
# Centre 5 Dec 18:53: the OS in QEMU on the TUF (its states come from 127.0.0.1) is its own source, shown apart and never
# used for the band or the pill about the workstation.
QEMU_SOURCE = "os_qemu"
# The Kronos executor's live state (S162: `live/kronos.json` on the hub's `kronos/live` branch, ~every 60 s, only while
# a training runs); older than this = not running.
KRONOS_LIVE_S = 5 * 60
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
TEST_SYNC_PORT = 18461  # P6-TUF-35: the QEMU scenario `sinc` (the guest: 10.0.2.2:18461)
TEST_SYNC_MAX_FILE = 64 * 1024
HERE = os.path.dirname(os.path.abspath(__file__))
# P6-TUF-03: the commands.
FORM_LIVE = "cyber-live-1"
SESSION = "panou"
DEFAULT_COMMAND_KEY = os.path.expanduser("~/.config/cyber-panou/panou-comenzi.cheie")
DEFAULT_JOURNAL = os.path.expanduser("~/.local/share/cyber-panou/jurnal-comenzi.txt")
DEFAULT_KRONOS_HISTORY = os.path.expanduser("~/.local/share/cyber-panou/kronos-istoric.jsonl")  # P6-TUF-39
DEFAULT_NOTICES = os.path.expanduser("~/.local/share/cyber-panou/notificari.json")  # P6-TUF-38
DEFAULT_OS_LOG = os.path.expanduser("~/.local/share/cyber-panou/jurnal-os.txt")  # P6-TUF-37: the OS log history
OS_LOG_KEPT = 5000         # lines kept in memory (and in the file, after it is trimmed)
OS_LOG_FILE_MAX = 2 << 20  # the file is cut back to OS_LOG_KEPT lines when it grows past this
LOG_VIEW_MAX = 2000        # lines in one /jurnal.json answer
LOG_LINE = re.compile(r"^\[\s*[\d.\-]+\]\s+(DEBUG|INFO|WARN|ERR)\s+([\w.\-]+):")
CONFIRM_S = 60      # a yellow command's "Sigur?" token lives this long
WAIT_TAKE_S = 60    # a queued command the OS has not taken in this long gets "fara raspuns"
WAIT_ANSWER_S = 150  # a command taken (Kronos on the processor may need ~2 min) without an answer in this long, too
MAX_ASK = 4 * 1024
MAX_ANSWER = 256 * 1024
KEPT_COMMANDS = 40
KRONOS_MAX = 300    # characters of one chat message
KRONOS_TOKENS = 48
TEST_COMMAND_KEY = b"cheie-de-test-comenzi-panou-cyber-universe-987654321"
# P6-TUF-43: the pictures of `arata <aplicatie>` (POST /os/captura), the newest one per app.
MAX_PICTURE = 4 * 1024 * 1024
DEFAULT_PICTURES = os.path.expanduser("~/.local/share/cyber-panou/capturi")
# P6-TUF-67 (queue #64): the weekly tools report written by unelte.py (cyber-unelte.timer)
DEFAULT_TOOLS = os.path.expanduser("~/.local/share/cyber-panou/unelte.json")
# P6-TUF-79 (queue #78): the speed history (the best symbols/s of every `rezultate/<date>-…/REZULTAT.md`), kept on disk
# so that a restart does not read the ~200 folders again; read again only every SPEEDS_S, and only the new folders
# and those of the last SPEEDS_RECENT_DAYS days (a result may get a later section).
DEFAULT_SPEEDS = os.path.expanduser("~/.local/share/cyber-panou/viteze.json")
SPEEDS_S = 30 * 60
SPEEDS_RECENT_DAYS = 2
SPEED_DIR = re.compile(r"^(\d{4}-\d{2}-\d{2})-[\w.-]+$")
SPEED_HEADS = ("simb/s", "simboluri/s")
SPEED_NUMBER = re.compile(r"^\s*([\d][\d \u00a0\u202f.]*)")
TEST_APPS_PORT = 18462
TEST_HEALTH_PORT = 18464  # P6-TUF-47: the QEMU scenario `sanatate` (the guest: 10.0.2.2:18464)
TEST_COPIES_PORT = 18463  # P6-TUF-41: the QEMU scenario `copii-tuf` (the guest: 10.0.2.2:18463)  # the QEMU scenario `aplicatii` (the guest: 10.0.2.2:18462)
APP_NAME = re.compile(r"^[a-z0-9-]{1,32}$")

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


MONTHS = {"ian": 1, "feb": 2, "mar": 3, "apr": 4, "mai": 5, "iun": 6, "iul": 7, "aug": 8, "sep": 9, "oct": 10,
          "noi": 11, "nov": 11, "dec": 12}
CENTRE_LINE = re.compile(r"^- (\d{1,2}):(\d{2}), (\d{1,2}) ([a-zăî]{3})[a-zăî]*\.? \(([^)]+)\): (.+)$")
RECORD = re.compile(r"record (\d{1,3}(?:[ \u00a0.]\d{3})*)\s*\((\d+(?:,\d+)?) ?%\)")
CENTRE_KEPT = 8


def line_time(day, month, hour, minute, now=None):
    """'D mon HH:MM' (no year: this year, or last year when that would be in the future) -> epoch seconds."""
    now = now or time.time()
    year = time.localtime(now).tm_year
    for y in (year, year - 1):
        try:
            t = time.mktime((y, month, day, hour, minute, 0, 0, 0, -1))
        except (OverflowError, ValueError):
            return None
        if t <= now + 86400:
            return t
    return None


def parse_queue(md, now=None):
    """`placa/COADA.md` -> the centre's newest lines (they are added at the END: `- HH:MM, D dec (centru): …`), newest
    first; the newest record (`record N (P %)`); the old table and the old board journal, kept small."""
    secs = sections(md)
    _, q = find_section(secs, "Coada")
    _, j = find_section(secs, "Jurnalul")
    lines = []
    for raw in md.splitlines():
        m = CENTRE_LINE.match(raw.strip())
        if m and m[4][:3] in MONTHS:
            lines.append({"ora_s": line_time(int(m[3]), MONTHS[m[4][:3]], int(m[1]), int(m[2]), now),
                          "cand": f"{m[1]}:{m[2]}, {m[3]} {m[4]}", "cine": m[5], "text": m[6]})
    rec = None
    for m in RECORD.finditer(md):
        rec = {"simboluri_s": m[1].replace("\u00a0", " "), "procent": m[2]}
    old = [l.strip()[2:] for l in j.splitlines() if l.strip().startswith("- ")]
    return {"randuri": lines[-CENTRE_KEPT:][::-1], "record": rec, "coada": parse_table(q)[:10], "jurnal": old[:3]}


def _thousands(n):
    return f"{int(n):,}".replace(",", " ")


def _percent(p):
    return f"{float(p):.1f}".replace(".", ",")


LAB_STAMP = re.compile(r"\*\*Actualizat: (\d{4}-\d{2}-\d{2} \d{2}:\d{2})")
LAB_QUIET_S = 3 * 3600  # P6-TUF-38: the TUF lab writes its report after every task; 3 h without one = stopped


def parse_lab(text):
    """`laborator-tuf/raport.md`: when the TUF lab last wrote its report (its own "Actualizat" line, Romanian time)."""
    m = LAB_STAMP.search(text)
    ora = time.mktime(time.strptime(m[1], "%Y-%m-%d %H:%M")) if m else None
    first = next((l[len("## Acum — "):].strip() for l in text.splitlines() if l.startswith("## Acum — ")), "")
    return {"ora_s": ora, "acum": first[:160]}


class Notices:
    """P6-TUF-38: what the page announces (only in the page, no e-mail): a new record, a board test finished, the OS
    stopped / started sending, the TUF lab silent. Each check compares a key with the one seen before; the first look
    only remembers it (no flood when the panel starts). Kept in a small file, so a restart of the panel still
    announces what changed while it was off."""

    KEPT = 50

    def __init__(self, path=None, clock=time.time):
        self.path, self.clock, self.lock = path, clock, threading.Lock()
        self.keys, self.items, self.next_id = {}, collections.deque(maxlen=self.KEPT), 1
        if path:
            try:
                with open(path, encoding="utf-8") as f:
                    v = json.load(f)
                self.keys = dict(v.get("chei", {}))
                self.items.extend(v.get("lista", []))
                self.next_id = int(v.get("id", 1))
            except (OSError, ValueError, TypeError, AttributeError):
                pass

    def _see(self, name, key, kind, text):
        """Remembers `key`; announces `text` when a key was seen before and this one differs. None = no data."""
        if key is None:
            return False
        old = self.keys.get(name)
        self.keys[name] = key
        if old is None or old == key or text is None:
            return False
        self.items.append({"id": self.next_id, "ora_s": self.clock(), "fel": kind, "text": redact(text)[:300]})
        self.next_id += 1
        return True

    def check(self, src, os_quiet, now=None):
        now = now or self.clock()
        new = False
        with self.lock:
            rec = (src.get("record") or {}).get("date")
            if rec:
                new |= self._see("record", f"{rec.get('simboluri_s')}|{rec.get('procent')}", "record",
                                 f"Record nou: {rec.get('simboluri_s')} simb/s · {rec.get('procent')} % din Windows"
                                 + (f" ({rec.get('piesa')})" if rec.get("piesa") else ""))
            last = ((src.get("rezultate") or {}).get("date") or {}).get("ultimul")
            if last and last.get("gata_ms") is not None:
                res = last.get("rezultat") or "fara rand REZULTAT"
                new |= self._see("test", last.get("nume"), "test", f"Test terminat: {last.get('nume')} — {res[:200]}")
            if os_quiet is not None:
                new |= self._see("os", "tacut" if os_quiet else "trimite", "oprit" if os_quiet else "pornit",
                                 "OS-ul de pe workstation nu mai trimite (înapoi în Windows sau rețeaua a căzut)" if os_quiet
                                 else "OS-ul de pe workstation trimite din nou")
            lab = (src.get("laborator") or {}).get("date")
            if lab and lab.get("ora_s"):
                quiet = now - lab["ora_s"] > LAB_QUIET_S
                new |= self._see("laborator", "tacut" if quiet else "scrie", "oprit" if quiet else "pornit",
                                 "Laboratorul TUF nu a mai scris în raport de peste 3 ore" if quiet
                                 else "Laboratorul TUF scrie din nou în raport")
            if new and self.path:
                self._save()
        return new

    def announce(self, kind, text):
        """P6-TUF-41: an event that is not a change of a key (a failed backup probe, a refused copy)."""
        with self.lock:
            self.items.append({"id": self.next_id, "ora_s": self.clock(), "fel": kind, "text": redact(text)[:300]})
            self.next_id += 1
            if self.path:
                self._save()

    def _save(self):
        try:
            os.makedirs(os.path.dirname(self.path), exist_ok=True)
            with open(self.path + ".nou", "w", encoding="utf-8") as f:
                json.dump({"chei": self.keys, "lista": list(self.items), "id": self.next_id}, f, ensure_ascii=False)
            os.replace(self.path + ".nou", self.path)
        except OSError:
            pass

    def snapshot(self):
        with self.lock:
            return list(self.items)[-20:][::-1]

    def all(self):
        """P6-TUF-58: every kept notice, oldest first (for the text export)."""
        with self.lock:
            return list(self.items)


def parse_record(text):
    """`placa/record.json` (the official record, kept by the centre since 5 Dec 13:35): the record and, smaller, the best
    with an option still being confirmed."""
    d = json.loads(text)
    out = {"simboluri_s": _thousands(d["simboluri_s"]), "procent": _percent(d["procent_windows"]),
           "versiune": str(d.get("versiune", ""))[:40], "piesa": str(d.get("piesa", ""))[:80],
           "data": str(d.get("data", ""))[:20], "dovada": str(d.get("dovada", ""))[:160],
           "simboluri_s_nr": int(d["simboluri_s"]), "reper_windows": int(d.get("reper_windows_simboluri_s") or 0)}
    opt = d.get("cel_mai_bun_cu_optiune")
    if isinstance(opt, dict) and "simboluri_s" in opt:
        out["optiune"] = {"simboluri_s": _thousands(opt["simboluri_s"]), "procent": _percent(opt.get("procent_windows", 0)),
                          "piesa": str(opt.get("piesa", ""))[:80], "dovada": str(opt.get("dovada", ""))[:160]}
    return out


def parse_speeds(text):
    """P6-TUF-79: the speeds of one REZULTAT.md: every row of a Markdown table that has a `simb/s` (or `simboluri/s`)
    column and a column about the step ("pas"); -> [(symbols/s, the row's first cell)]. Other tables (inference ms,
    CPU products) are left out: the record is the training step's speed."""
    out, lines = [], text.split("\n")
    for i, line in enumerate(lines[:-1]):
        if not line.startswith("|") or not re.match(r"^\|\s*:?-", lines[i + 1]):
            continue
        head = [c.strip().lower() for c in line.strip().strip("|").split("|")]
        cols = [k for k, h in enumerate(head) if h in SPEED_HEADS]
        if not cols or not any("pas" in h for h in head):
            continue
        k = cols[0]
        for row in lines[i + 2:]:
            if not row.startswith("|"):
                break
            cells = [c.strip() for c in row.strip().strip("|").split("|")]
            if k >= len(cells):
                continue
            m = SPEED_NUMBER.match(cells[k].replace("*", ""))
            digits = re.sub(r"[ \u00a0\u202f.]", "", m[1]) if m else ""
            if digits.isdigit() and 0 < int(digits) < 10_000_000:
                label = re.sub(r"[*`]", "", cells[0]).strip()
                out.append((int(digits), redact(label)[:80]))
    return out


class Speeds:
    """P6-TUF-79: the best speed of every result folder, by date (cached in a file)."""

    def __init__(self, path=None, clock=time.time):
        self.path, self.clock, self.items, self.last = path, clock, {}, None
        if path and os.path.isfile(path):
            try:
                with open(path, encoding="utf-8") as f:
                    self.items = {k: v for k, v in json.load(f).items() if SPEED_DIR.match(k)}
            except (OSError, ValueError):
                self.items = {}

    def due(self):
        return self.last is None or self.clock() - self.last >= SPEEDS_S

    def refresh(self, hub):
        """Reads the new folders (and the recent ones again); a folder without speeds is remembered as empty."""
        kind, names = hub.get("rezultate", "main")
        self.last = self.clock()
        if kind != "dir":
            return False
        recent = time.strftime("%Y-%m-%d", time.localtime(self.clock() - SPEEDS_RECENT_DAYS * 86400))
        changed = False
        for name in names:
            m = SPEED_DIR.match(name)
            if not m or (name in self.items and m[1] < recent):
                continue
            k, text = hub.get(f"rezultate/{name}/REZULTAT.md", "main")
            if k == "neschimbat":
                continue
            rows = parse_speeds(text) if k == "nou" else []
            best = max(rows) if rows else None
            item = {"data": m[1], "simboluri_s": best[0] if best else None, "rand": best[1] if best else ""}
            if self.items.get(name) != item:
                self.items[name] = item
                changed = True
        if changed:
            self._save()
        return changed

    def _save(self):
        if not self.path:
            return
        os.makedirs(os.path.dirname(self.path), exist_ok=True)
        tmp = self.path + ".nou"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(self.items, f, ensure_ascii=False)
        os.replace(tmp, self.path)

    def points(self):
        """The folders with a speed, oldest first (by date, then the OS build number in the name)."""
        def order(name):
            n = re.search(r"-os-?(\d+)", name)
            return (self.items[name]["data"], int(n[1]) if n else 0, name)
        return [{"nume": n, **self.items[n]} for n in sorted(self.items, key=order) if self.items[n].get("simboluri_s")]


CYCLE_NAME = re.compile(r"ciclu-auto-(\d{8})-(\d{4})\.txt$")
# P6-TUF-70 (queue #70): the rows `test-unelte` (P6-TUF-69) writes in the list's report on real hardware.
HW_TOOL = re.compile(r"^unelte: ([a-z0-9_-]+): (OK|PICA)\b\s*(.*)$")
GPU_LOG = re.compile(r"gpu-jurnal-(\d+)\.txt$")


def parse_cycle(name, text):
    """One `ciclu-auto-AAAALLZZ-HHMM.txt` report of the OS (one row of a board test from the automatic list): when it
    ended (the name's time) and started, what ran, the result, the speed lines (no end line = cut short)."""
    m = CYCLE_NAME.search(name)
    start = None
    if m:
        try:
            start = time.mktime(time.strptime(m[1] + m[2], "%Y%m%d%H%M"))
        except ValueError:
            pass
    out = {"nume": name, "inceput_s": start, "sfarsit_s": None, "in_lucru": None, "rezultat": None, "gata_ms": None, "viteza": [],
           "unelte": {}}
    for line in text.splitlines():
        t = HW_TOOL.match(line.strip())
        if t:
            out["unelte"][t[1]] = {"ok": t[2] == "OK", "text": t[3][:160]}
            continue
        if line.startswith("in lucru:") and out["in_lucru"] is None:
            out["in_lucru"] = line[len("in lucru:"):].strip()[:300]
        elif line.startswith("REZULTAT"):
            out["rezultat"] = line[:400]
        elif line.startswith("-- gata in "):
            g = re.match(r"-- gata in (\d+) ms", line)
            out["gata_ms"] = int(g[1]) if g else None
        elif "simboluri/s" in line or "simb/s" in line:
            out["viteza"].append(line.strip()[:200])
    out["viteza"] = out["viteza"][-3:]
    # The OS names the report when it writes it, at the END of the row: the start is that time minus the duration.
    out["ora_s"] = out["sfarsit_s"] = start if out["gata_ms"] is not None else None
    if start is not None and out["gata_ms"] is not None:
        out["inceput_s"] = start - out["gata_ms"] / 1000
    return out


TASK_HEAD = re.compile(r"^### (S\d+) — (.+)$")


def parse_kronos_queue(md):
    """The executor's `plan/coada.md` -> the newest tasks (id, title, state): the ones in work first, then the last 3."""
    tasks, cur = [], None
    for line in md.splitlines():
        m = TASK_HEAD.match(line.strip())
        if m:
            cur = {"id": m[1], "titlu": m[2].strip()[:200], "stare": None}
            tasks.append(cur)
        elif cur and cur["stare"] is None and line.startswith("- stare:"):
            cur["stare"] = line[len("- stare:"):].strip().replace("**", "")[:300]
    # The file is not always in number order (an archive part may follow): the newest = the highest numbers.
    tasks.sort(key=lambda t: int(t["id"][1:]))
    work = [t for t in tasks if t["stare"] and re.match(r"(in_lucru|în lucru)", t["stare"], re.I)]
    return {"in_lucru": work[-3:][::-1], "ultimele": tasks[-3:][::-1]}


def parse_kronos(md):
    """`stare/kronos.md` (the Kronos supervisor's state) -> its time and the 'Acum' / 'Urmează' points."""
    secs = sections(md)
    out = {}
    m = re.search(r"\*\*Actualizat:\*\*\s*([^\n·]*)", md)
    if m:
        out["actualizat"] = m[1].strip()
        out["ora_s"] = parse_stamp(m[1])
    for key, prefix in (("acum", "Acum"), ("urmeaza", "Urmează")):
        _, body = find_section(secs, prefix)
        out[key] = [l.strip()[2:].strip()[:400] for l in body.splitlines() if l.strip().startswith("- ")][:6]
    return out


KRONOS_ON_BOARD = re.compile(r"\b(S\d{3})\b[^.;]*\b(pe plac[ăa]|in_lucru|în lucru|ruleaz[ăa]|pornit)", re.I)
STARTED = re.compile(r"\bpornit|\bpornesc|porneste-test", re.I)
# A board test of the centre has 3 rows (GHID_OPUS: martor / proba / martor); each row leaves one ciclu-auto report.
ROWS_PER_TEST = 3
OS_TAG = re.compile(r"\bos-(\d{3,4})\b")


BAND_TEST, BAND_KRONOS, BAND_OS, BAND_FREE = "TEST OS PE PLACĂ", "WINDOWS · KRONOS", "OS PORNIT PE WORKSTATION", "WINDOWS · LIBER"


def board_band(src, now):
    """The big state band of the WORKSTATION, DEDUCED from the sources (always with the line it came from), never from
    the OS in QEMU on the TUF (centre, 5 Dec 18:53): the centre's newest line that started an os-N (younger than 3 h)
    with fewer than 3 row reports since = TEST OS PE PLACĂ (row k of 3); else Kronos training on Windows (the
    executor's `live/kronos.json` fresh with ANTRENARE, or the centre's newest line younger than 3 h that puts Kronos on
    the board) = WINDOWS · KRONOS; else the workstation's OS sending = OS PORNIT PE WORKSTATION; else WINDOWS · LIBER."""
    cyc = (src.get("rezultate") or {}).get("date") or {}
    lines = ((src.get("placa") or {}).get("date") or {}).get("randuri") or []
    tag = None
    for l in lines:
        m = OS_TAG.search(l["text"])
        if m:
            tag = "os-" + m[1]
            break
    # A test of several rows (one report per row): the centre's newest line that started an os-N, and the reports since.
    for l in lines:
        m = OS_TAG.search(l["text"])
        if m and STARTED.search(l["text"]) and l.get("ora_s") and now - l["ora_s"] < 3 * 3600:
            done = [t for t in cyc.get("inceputuri_s") or [] if t >= l["ora_s"]]  # report times = row ends
            if len(done) < ROWS_PER_TEST:
                # Each row restarts the OS (Windows -> OS): it is quiet until it boots, from the start line or the
                # previous row's report.
                return {"stare": BAND_TEST, "ce": f"os-{m[1]} · rândul {len(done) + 1} din {ROWS_PER_TEST} (după rapoartele de azi)",
                        "de_la_s": l["ora_s"], "rand_de_la_s": max([l["ora_s"]] + done),
                        "din": "rândul centrului " + l["cand"] + ": " + l["text"][:160]}
            break
        if m:
            break
    kl = (src.get("kronos_live") or {}).get("date") or {}
    if kl.get("ora_s") and now - kl["ora_s"] <= KRONOS_LIVE_S and str(kl.get("stare", "")).upper().startswith("ANTREN"):
        bits = [str(kl[k]) for k in ("sarcina", "rulare") if kl.get(k)]
        if kl.get("minut") is not None:
            bits.append(f"minutul {kl['minut']}" + (f" din {kl['minute_total']}" if kl.get("minute_total") else ""))
        if kl.get("pas") is not None:
            bits.append(f"pasul {kl['pas']}")
        return {"stare": BAND_KRONOS, "ce": " · ".join(bits) or "antrenare", "de_la_s": None,
                "din": "executantul Kronos (live/kronos.json, actualizat " + str(kl.get("actualizat", "?")) + ")"}
    for l in lines:
        if l.get("ora_s") and now - l["ora_s"] < 3 * 3600:
            k = KRONOS_ON_BOARD.search(l["text"])
            if k and "gata" not in l["text"][k.start():k.end() + 12].lower():
                return {"stare": BAND_KRONOS, "ce": k[1], "de_la_s": l["ora_s"],
                        "din": "rândul centrului " + l["cand"] + ": " + l["text"][:160]}
            break
    os_fresh = [k for k in OS_SOURCES if k in src and src[k].get("ora_s") and now - src[k]["ora_s"] <= STALE_S]
    if os_fresh:
        return {"stare": BAND_OS, "ce": "fără test de placă în curs", "de_la_s": None,
                "din": "OS-ul de pe workstation trimite (" + ", ".join(os_fresh) + ")"}
    return {"stare": BAND_FREE, "ce": "nimic în curs pe workstation, după sursele citite", "de_la_s": None,
            "din": "niciun test în curs, Kronos nu antrenează, OS-ul de pe workstation nu trimite"}


def parse_kronos_live(text):
    """`live/kronos.json` of the Kronos executor (S162) -> its fields; the time from `actualizat`."""
    v = json.loads(text)
    if not isinstance(v, dict):
        raise ValueError("kronos.json: nu e un obiect")
    keep = ("sarcina", "rulare", "stare", "minut", "minute_total", "pas", "pierdere", "memorie_mb", "temperatura_c",
            "sfarsit_estimat", "actualizat")
    out = {k: v[k] for k in keep if k in v}
    out["ora_s"] = parse_stamp(str(v.get("actualizat", "")).replace("T", " "))
    return out


def parse_puls(text):
    v = json.loads(text)
    if not isinstance(v, dict) or v.get("forma") != "cyber-live-1":
        raise ValueError("puls.json: forma necunoscuta")
    keep = ("sesiune", "puls", "ora", "stare", "astept_nr", "rulate", "refuzate", "paza", "sistem")
    out = {k: v[k] for k in keep if k in v}
    out["ora_s"] = parse_stamp(str(v.get("ora", "")))
    # P6-TUF-74 (coada #73): the user's profile from the OS (name and colour only; null when the profile says no).
    p = v.get("profil")
    if isinstance(p, dict) and isinstance(p.get("nume"), str) and p["nume"].strip():
        colour = p.get("culoare") if p.get("culoare") in PROFILE_COLOURS else "albastru"
        out["profil"] = {"nume": p["nume"].strip()[:32], "culoare": colour}
    return out


# The profile colours of the OS (user/src/profil.rs), by name.
PROFILE_COLOURS = {"albastru": "#2070c0", "verde": "#2e8b57", "portocaliu": "#d07020", "mov": "#7a4cc0",
                   "rosu": "#c03a3a", "gri": "#5a6672"}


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

    def _local(self, path, ref, repo=HUB):
        top = "kronos" if repo == KRONOS_REPO else "os-live" if ref == "os/live" else "kronos-live" if ref == "kronos/live" else "main"
        p = os.path.join(self.folder, top, path)
        if os.path.isdir(p):
            return "dir", sorted(os.listdir(p))
        if not os.path.isfile(p):
            return "lipsa", None
        with open(p, "rb") as f:
            return "nou", f.read(MAX_FILE).decode("utf-8", "replace")

    def forget(self, path, ref="main", repo=HUB):
        """P6-389: drop the ETag of one file, so the next `get` reads it whole again."""
        self.etags.pop(f"{API}/repos/{repo}/contents/{path}?ref={ref}", None)

    def get(self, path, ref="main", repo=HUB):
        """-> ("nou", text) | ("neschimbat", None) | ("lipsa", None) | ("dir", [names]); errors raise."""
        if self.folder:
            return self._local(path, ref, repo)
        if not self.token:
            # At boot without a login the keyring that keeps gh's token is locked: try again at every poll.
            self.token = gh_token()
            if not self.token:
                raise RuntimeError("fara token GitHub (`gh auth token`; dupa pornire, pana la logare)")
        url = f"{API}/repos/{repo}/contents/{path}?ref={ref}"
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

    def signed(self, body, signature):
        good = hmac.new(self.key, FORM_OS.encode() + b"\n" + body, "sha256").hexdigest()
        return hmac.compare_digest(good, (signature or "").strip().lower())

    def take(self, body, signature, origin="workstation"):
        """-> (HTTP code, short text). `origin`: "qemu" (127.0.0.1) or "workstation"."""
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
        self.panel.put_os(v, origin)
        return 200, f"primit nr {nr}"


# P6-TUF-03: the yellow commands of v2 (the same list as `yellow` in kernel/src/shell/panou.rs); the catalog's other
# yellow ones stay grey until Adrian asks for them.
YELLOW_V2_ROWS = ("ora", "tastatura", "ping", "host", "lucrare", "hub opreste", "trimite")


def yellow_v2(text):
    w = text.split()
    return (w in (["ora"], ["hub", "opreste"], ["trimite"])
            or (len(w) == 2 and w[0] == "ora")
            or (len(w) == 2 and w[0] == "tastatura" and w[1] in ("ro", "us"))
            or (len(w) == 2 and w[0] in ("ping", "host"))
            or (len(w) == 3 and w[0] == "lucrare" and w[1] in ("opreste", "reia")))


class KronosHistory:
    """P6-TUF-39: the chat with Kronos kept on TUF (one JSON line per answered question, only on this laptop), so a
    restart of the panel keeps the conversation. `clear` deletes it (the page asks "Sigur?" first)."""

    KEPT = 200

    def __init__(self, path=None, clock=time.time):
        self.path, self.clock, self.lock = path, clock, threading.Lock()
        self.items = collections.deque(maxlen=self.KEPT)
        if path:
            try:
                with open(path, encoding="utf-8") as f:
                    for raw in f:
                        try:
                            v = json.loads(raw)
                        except ValueError:
                            continue
                        if isinstance(v, dict) and isinstance(v.get("intrebare"), str):
                            self.items.append(v)
            except OSError:
                pass

    def add(self, question, answer, ms):
        v = {"ora_s": self.clock(), "intrebare": question[:KRONOS_MAX], "raspuns": str(answer)[:4000], "durata_ms": ms}
        with self.lock:
            self.items.append(v)
            if self.path:
                try:
                    os.makedirs(os.path.dirname(self.path), exist_ok=True)
                    with open(self.path, "a", encoding="utf-8") as f:
                        f.write(json.dumps(v, ensure_ascii=False) + "\n")
                    if len(self.items) == self.KEPT and os.path.getsize(self.path) > 1 << 20:
                        with open(self.path + ".nou", "w", encoding="utf-8") as f:
                            f.writelines(json.dumps(x, ensure_ascii=False) + "\n" for x in self.items)
                        os.replace(self.path + ".nou", self.path)
                except OSError:
                    pass

    def clear(self):
        """Deletes the whole conversation; returns how many exchanges were deleted."""
        with self.lock:
            n = len(self.items)
            self.items.clear()
            if self.path:
                try:
                    os.remove(self.path)
                except FileNotFoundError:
                    pass
            return n

    def snapshot(self, n=50):
        with self.lock:
            return redact_all(list(self.items)[-n:])


class Commands:
    """P6-TUF-03: the buttons' queue. The level comes from the catalog (the longest command whose words start the
    text); the kernel checks it again on its own."""

    def __init__(self, key, catalog, journal=None, clock=time.time, history=None):
        self.key, self.journal, self.clock = key, journal, clock
        self.history = history if history is not None else KronosHistory(clock=clock)  # P6-TUF-39
        self.levels = {c["cmd"]: c["nivel"] for c in catalog.get("comenzi", [])}
        self.lock = threading.Lock()
        self.items = collections.OrderedDict()  # id -> item (dict), the newest last
        self.pending = {}  # yellow token -> (id, until)
        self.next_id = 1
        self.last_ask = None  # {"ora_s", "astept", "ocupat", "de_la"}
        self.on_change = None

    def level(self, text):
        words = text.split()
        best, lvl = 0, None
        for cmd, n in self.levels.items():
            w = cmd.split()
            if len(w) > best and words[:len(w)] == w:
                best, lvl = len(w), n
        return lvl

    def _log(self, item, what):
        if not self.journal:
            return
        os.makedirs(os.path.dirname(self.journal), exist_ok=True)
        stamp = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(self.clock()))
        line = f"{stamp}\t{item['id']}\tnr={item.get('nr') or '-'}\t{item['nivel']}\t{item['text']}\t{what}\n"
        with open(self.journal, "a", encoding="utf-8") as f:
            f.write(line)

    def _changed(self):
        if self.on_change:
            self.on_change()

    def _new(self, text, lvl, fel):
        item = {"id": self.next_id, "text": text, "nivel": lvl, "fel": fel, "stare": "in coada", "ora_s": self.clock(),
                "nr": None, "iesire": "", "motiv": "", "cod": None, "durata_ms": None}
        self.next_id += 1
        self.items[item["id"]] = item
        while len(self.items) > KEPT_COMMANDS:
            self.items.popitem(last=False)
        return item

    def submit(self, text, fel="comanda"):
        """-> (HTTP code, answer dict)."""
        text = " ".join(str(text).split())
        if not text or len(text) > 1000:
            return 400, {"stare": "REFUZAT", "motiv": "comanda goala sau prea lunga"}
        lvl = "verde" if fel == "kronos" else self.level(text)
        with self.lock:
            if lvl != "verde" and lvl != "galben":
                item = self._new(text, lvl or "necunoscut", fel)
                item["stare"], item["motiv"] = "REFUZAT", ("rosu: blocat in v2 (placa, testele, repornirea raman la centru si la paznic)"
                                                         if lvl == "rosu" else "comanda nu e in catalog")
                self._log(item, "REFUZAT de panou: " + item["motiv"])
                self._changed()
                return 403, dict(item)
            if lvl == "galben" and not yellow_v2(text):
                item = self._new(text, lvl, fel)
                item["stare"], item["motiv"] = "REFUZAT", "galben neaprobat inca in v2 (doar ora, tastatura, ping, host, lucrare opreste/reia, hub opreste, trimite)"
                self._log(item, "REFUZAT de panou: " + item["motiv"])
                self._changed()
                return 403, dict(item)
            item = self._new(text, lvl, fel)
            if lvl == "galben":
                token = hmac.new(os.urandom(32), str(item["id"]).encode(), "sha256").hexdigest()[:24]
                self.pending[token] = (item["id"], self.clock() + CONFIRM_S)
                item["stare"] = "asteapta Da"
                self._log(item, "cere confirmarea")
                self._changed()
                return 200, dict(item, jeton=token)
            self._log(item, "in coada")
            self._changed()
            return 200, dict(item)

    def confirm(self, token, yes):
        with self.lock:
            got = self.pending.pop(str(token), None)
            if got and got[1] < self.clock() and self.items.get(got[0], {}).get("stare") == "asteapta Da":
                item = self.items[got[0]]
                item["stare"], item["motiv"] = "anulat", "fara Da in 60 s"
                self._log(item, "anulat: fara Da in 60 s")
            if not got or got[1] < self.clock() or got[0] not in self.items:
                return 410, {"stare": "REFUZAT", "motiv": "confirmarea a expirat sau nu exista (60 s)"}
            item = self.items[got[0]]
            if yes:
                item["stare"] = "in coada"
                item["ora_s"] = self.clock()
                self._log(item, "confirmat: Da")
            else:
                item["stare"], item["motiv"] = "anulat", "Adrian a spus Nu"
                self._log(item, "anulat: Nu")
            self._changed()
            return 200, dict(item)

    def expire(self):
        now = self.clock()
        with self.lock:
            for token, (iid, until) in list(self.pending.items()):
                if until < now:
                    self.pending.pop(token)
                    item = self.items.get(iid)
                    if item and item["stare"] == "asteapta Da":
                        item["stare"], item["motiv"] = "anulat", "fara Da in 60 s"
                        self._log(item, "anulat: fara Da in 60 s")
            for item in self.items.values():
                if item["stare"] == "in coada" and now - item["ora_s"] > WAIT_TAKE_S:
                    item["stare"], item["motiv"] = "fara raspuns", "OS-ul nu a cerut comenzi in 60 s (oprit sau ocupat)"
                    self._log(item, "fara raspuns: neluata")
                elif item["stare"] == "trimisa" and now - item["ora_s"] > WAIT_ANSWER_S:
                    item["stare"], item["motiv"] = "fara raspuns", "OS-ul a luat comanda, dar nu a raspuns in 150 s"
                    self._log(item, "fara raspuns: luata")

    def sign(self, nr, fel, text):
        canon = f"{FORM_LIVE}\n{SESSION}\n{nr}\n{fel}\n{text}".encode()
        return hmac.new(self.key, canon, "sha256").hexdigest()

    def for_os(self, wait_nr, occupied, who):
        """The OS asks (it waits for `wait_nr`): the next queued command, signed, or None."""
        self.expire()
        with self.lock:
            self.last_ask = {"ora_s": self.clock(), "astept": wait_nr, "ocupat": occupied, "de_la": who}
            queued = [i for i in self.items.values() if i["stare"] == "in coada"]
            if not queued:
                return None
            if occupied:
                for item in queued:
                    item["stare"], item["motiv"] = "ocupat", f"OS-ul e ocupat: {occupied}; incearca dupa"
                    self._log(item, "ocupat: " + occupied)
                self._changed()
                return None
            item = queued[0]
            fel = "comanda"
            text = item["text"] if item["fel"] != "kronos" else kronos_line(item["text"])
            item.update(stare="trimisa", nr=wait_nr, ora_s=self.clock(), de_la=who)
            self._log(item, f"trimisa la {who}")
            self._changed()
            return json.dumps({"nr": wait_nr, "sesiune": SESSION, "fel": fel, "text": text,
                               "semnatura": self.sign(wait_nr, fel, text)}, ensure_ascii=False)

    def answer(self, v):
        """The OS's answer `r-N` (already checked as signed by the OS)."""
        with self.lock:
            nr = v.get("nr")
            item = next((i for i in reversed(self.items.values()) if i["nr"] == nr and i["stare"] == "trimisa"), None)
            if item is None:
                return 409, "nicio comanda trimisa cu acest numar"
            if v.get("stare") == "ok":
                item.update(stare="gata", cod=v.get("cod"), durata_ms=v.get("durata_ms"), iesire=str(v.get("iesire", ""))[-16384:])
                if item["fel"] == "kronos":
                    item["iesire"] = kronos_reply(item["iesire"])
                    self.history.add(item["text"], item["iesire"], item.get("durata_ms"))
                self._log(item, f"gata: cod {item['cod']}, {item['durata_ms']} ms")
            else:
                item.update(stare="REFUZAT", motiv=str(v.get("motiv", "?")))
                self._log(item, "REFUZAT de OS: " + item["motiv"])
            self._changed()
            return 200, "primit"

    def clear_kronos(self):
        """P6-TUF-39: "Sterge conversatia": the history on TUF and the finished Kronos questions of this run."""
        with self.lock:
            n = self.history.clear()
            for k in [k for k, i in self.items.items() if i["fel"] == "kronos" and i["stare"] not in ("in coada", "trimisa")]:
                del self.items[k]
        self._changed()
        return 200, {"stare": "STERS", "mesaj": f"conversatia stearsa ({n} schimburi)"}

    def snapshot(self):
        self.expire()
        with self.lock:
            return {"lista": [dict(i) for i in reversed(self.items.values())], "ultima_cerere": self.last_ask,
                    "kronos_istoric": self.history.snapshot()}


class TestCommands:
    """The QEMU scenario `panou` (P6-TUF-03): the commands the OS gets, in order, whatever it says (the kernel must
    refuse the bad ones by itself): a green one, a red one signed right, one signed with the STATE key, the first
    one again, a yellow one, one while the OS says it is busy; then nothing."""

    def __init__(self, key):
        self.key, self.sent, self.answers, self.first = key, 0, [], None
        self.snapshot = lambda: None

    def _cmd(self, nr, text, key=None):
        canon = f"{FORM_LIVE}\n{SESSION}\n{nr}\ncomanda\n{text}".encode()
        sig = hmac.new(key or self.key, canon, "sha256").hexdigest()
        return json.dumps({"nr": nr, "sesiune": SESSION, "fel": "comanda", "text": text, "semnatura": sig})

    def for_os(self, wait_nr, occupied, who):
        self.sent += 1
        step = self.sent
        if step == 1:
            self.first = self._cmd(wait_nr, "uptime")
            raw = self.first
        elif step == 2:
            raw = self._cmd(wait_nr, "reboot")
        elif step == 3:
            raw = self._cmd(wait_nr, "mem", key=TEST_KEY)
        elif step == 4:
            raw = self.first
        elif step == 5:
            raw = self._cmd(wait_nr, "tastatura us")
        elif step == 6:
            raw = self._cmd(wait_nr, "mem")
        else:
            return None
        print(f"panou --test-os: comanda {step} trimisa (astept {wait_nr}, ocupat: {occupied or 'nu'})", flush=True)
        return raw

    def answer(self, v):
        self.answers.append(v)
        echo_ok = v.get("ecou", "").startswith("{")
        print(f"panou --test-os: raspunsul nr {v.get('nr')}: {v.get('stare')} {v.get('motiv', '')} (ecou {'da' if echo_ok else 'NU'})", flush=True)
        return 200, "primit"


def picture_signature(key, app, png):
    """P6-TUF-43: HMAC-SHA-256 over `cyber-panou-1 captura <app>\n<png>` (the same as `sign_picture` in panou.rs)."""
    return hmac.new(key, f"{FORM_OS} captura {app}\n".encode() + png, "sha256").hexdigest()


def png_size(data):
    """(width, height) of a PNG, or None when it is not one."""
    if len(data) < 33 or data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        return None
    w, h = int.from_bytes(data[16:20], "big"), int.from_bytes(data[20:24], "big")
    return (w, h) if 0 < w <= 8192 and 0 < h <= 8192 else None


class Pictures:
    """P6-TUF-43: the newest picture of each app the OS showed (`arata`), kept in `folder` (one PNG per app and
    `capturi.json` with when and how big). `apps`: the names allowed (the catalog's `arata` list)."""

    def __init__(self, folder, apps, clock=time.time):
        self.folder, self.apps, self.clock = folder, set(apps), clock
        self.lock = threading.Lock()
        self.meta = {}
        try:
            with open(os.path.join(folder, "capturi.json"), encoding="utf-8") as f:
                v = json.load(f)
            self.meta = {k: m for k, m in v.items() if k in self.apps and isinstance(m, dict)}
        except (OSError, ValueError, AttributeError):
            pass
        self.on_change = None

    def take(self, key, app, body, signature):
        """-> (HTTP code, short text)."""
        app = (app or "").strip()
        if not APP_NAME.match(app) or app not in self.apps:
            return 400, "aplicatie necunoscuta"
        if not hmac.compare_digest(picture_signature(key, app, body), (signature or "").strip().lower()):
            return 403, "semnatura gresita"
        size = png_size(body)
        if size is None:
            return 400, "nu e PNG"
        with self.lock:
            os.makedirs(self.folder, exist_ok=True)
            path = os.path.join(self.folder, app + ".png")
            with open(path + ".nou", "wb") as f:
                f.write(body)
            os.replace(path + ".nou", path)
            self.meta[app] = {"ora_s": self.clock(), "octeti": len(body), "latime": size[0], "inaltime": size[1]}
            with open(os.path.join(self.folder, "capturi.json.nou"), "w", encoding="utf-8") as f:
                json.dump(self.meta, f)
            os.replace(os.path.join(self.folder, "capturi.json.nou"), os.path.join(self.folder, "capturi.json"))
        if self.on_change:
            self.on_change()
        return 200, f"captura {app}: {size[0]}x{size[1]}, {len(body)} octeti"

    def get(self, app):
        """The PNG of `app`, or None."""
        if app not in self.apps or app not in self.meta:
            return None
        try:
            with open(os.path.join(self.folder, app + ".png"), "rb") as f:
                return f.read()
        except OSError:
            return None

    def snapshot(self):
        with self.lock:
            return {k: dict(v) for k, v in self.meta.items()}


class TestApps:
    """The QEMU scenario `aplicatii` (P6-TUF-43): `arata settings`, then `arata putere` (not on the list: the kernel
    refuses it), then nothing."""

    def __init__(self, key):
        self.key, self.sent = key, 0
        self.snapshot = lambda: None

    def for_os(self, wait_nr, occupied, who):
        self.sent += 1
        text = {1: "arata settings", 2: "arata putere"}.get(self.sent)
        if text is None:
            return None
        canon = f"{FORM_LIVE}\n{SESSION}\n{wait_nr}\ncomanda\n{text}".encode()
        sig = hmac.new(self.key, canon, "sha256").hexdigest()
        print(f"panou --test-aplicatii: comanda {self.sent} trimisa: {text}", flush=True)
        return json.dumps({"nr": wait_nr, "sesiune": SESSION, "fel": "comanda", "text": text, "semnatura": sig})

    def answer(self, v):
        print(f"panou --test-aplicatii: raspunsul nr {v.get('nr')}: {v.get('stare')} {v.get('motiv', '')}", flush=True)
        return 200, "primit"


def kronos_line(question):
    """The shell line for one chat message (Kronos on the processor; never --gpu)."""
    q = " ".join(question.replace('"', "'").split())[:KRONOS_MAX]
    return f"run kronos --n {KRONOS_TOKENS} --fara-ecran --intreaba {q}"


def kronos_reply(output):
    """Only Kronos's answer from the program's output (its `Raspuns:` line), else the output's end."""
    for line in reversed(output.splitlines()):
        s = line.strip()
        for tag in ("Kronos:", "kronos: raspuns:", "Raspuns:"):
            if s.startswith(tag):
                return s[len(tag):].strip()
    return output.strip()[-2000:]


class OsLog:
    """P6-TUF-37: the history of the OS system log. Every state carries only its newest lines, so a state's lines
    overlap the ones already kept: only the lines after the longest overlap are new. Kept in memory and appended to a
    file (`ora<TAB>line`), so a restart of the panel keeps the history."""

    def __init__(self, path=None, clock=time.time):
        self.path, self.clock, self.lock = path, clock, threading.Lock()
        self.lines = collections.deque(maxlen=OS_LOG_KEPT)  # (ora text, line)
        if path:
            try:
                with open(path, encoding="utf-8") as f:
                    for raw in f:
                        ora, _, line = raw.rstrip("\n").partition("\t")
                        if line:
                            self.lines.append((ora, line))
            except OSError:
                pass

    def add(self, new):
        """Adds the lines of one state; returns how many were new."""
        if not isinstance(new, list):
            return 0
        new = [x for x in new if isinstance(x, str)]
        with self.lock:
            kept = [l for _, l in list(self.lines)[-len(new):]] if new else []
            skip = 0
            for k in range(min(len(kept), len(new)), 0, -1):
                if kept[-k:] == new[:k]:
                    skip = k
                    break
            fresh = new[skip:]
            ora = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(self.clock()))
            for l in fresh:
                self.lines.append((ora, l))
            if fresh and self.path:
                self._write(fresh, ora)
            return len(fresh)

    def _write(self, fresh, ora):
        try:
            os.makedirs(os.path.dirname(self.path), exist_ok=True)
            with open(self.path, "a", encoding="utf-8") as f:
                f.writelines(f"{ora}\t{l}\n" for l in fresh)
            if os.path.getsize(self.path) > OS_LOG_FILE_MAX:
                tmp = self.path + ".nou"
                with open(tmp, "w", encoding="utf-8") as f:
                    f.writelines(f"{o}\t{l}\n" for o, l in self.lines)
                os.replace(tmp, self.path)
        except OSError:
            pass

    def entries(self):
        with self.lock:
            return list(self.lines)


def log_level(line):
    """The level and module of one OS log line ("INFO", "net"); ("", "") for a line without them."""
    m = LOG_LINE.match(line)
    return (m[1], m[2]) if m else ("", "")


def command_entries(path):
    """The button journal (`ora<TAB>id<TAB>nr<TAB>nivel<TAB>text<TAB>what`) as (ora, line) pairs."""
    out = []
    try:
        with open(path, encoding="utf-8") as f:
            for raw in collections.deque(f, maxlen=OS_LOG_KEPT):
                ora, _, rest = raw.rstrip("\n").partition("\t")
                out.append((ora, rest.replace("\t", "  ")))
    except (OSError, TypeError):
        pass
    return out


EXPORT_WHAT = {"toate": "comenzile si notificarile", "comenzi": "jurnalul de comenzi", "notificari": "notificarile"}


def export_text(what, commands, notices, now=None):
    """P6-TUF-58: the button journal and / or the kept notices as one plain text file, oldest first, addresses hidden.
    `commands`: (ora, line) pairs as `command_entries` gives them; `notices`: `Notices.all()`."""
    now = time.time() if now is None else now
    stamp = lambda t: time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(t))
    out = [f"Panoul Cyber Universe OS - export: {EXPORT_WHAT[what]}", f"Facut: {stamp(now)} (ora TUF)", ""]
    if what in ("toate", "comenzi"):
        out += [f"== Jurnalul de comenzi ({len(commands)} randuri) ==",
                "ora  id  numar  nivel  comanda  rezultat"]
        out += [f"{ora}  {redact(line)}" for ora, line in commands] or ["(nicio comanda trimisa)"]
        out.append("")
    if what in ("toate", "notificari"):
        out.append(f"== Notificari ({len(notices)}) ==")
        out += [f"{stamp(n.get('ora_s') or 0)}  [{n.get('fel', '')}]  {redact(str(n.get('text', '')))}"
                for n in notices] or ["(nicio notificare)"]
        out.append("")
    return "\n".join(out)


def log_view(entries, source, level="toate", module="", search="", n=500):
    """The lines of one journal after the filters, newest last. `level`: toate / avertismente (warnings and errors) /
    erori. For the button journal a refusal or a command without an answer counts as an error."""
    rows, modules = [], set()
    words = [w for w in search.lower().split() if w]
    for ora, line in entries:
        if source == "os":
            lvl, mod = log_level(line)
        else:
            bad = "REFUZAT" in line or "fara raspuns" in line
            lvl, mod = ("ERR" if bad else "INFO"), ""
        if mod:
            modules.add(mod)
        if level == "erori" and lvl != "ERR":
            continue
        if level == "avertismente" and lvl not in ("WARN", "ERR"):
            continue
        if module and mod != module:
            continue
        if words and not all(w in line.lower() for w in words):
            continue
        rows.append({"ora": ora, "rand": redact(line), "nivel": lvl, "modul": mod})
    total = len(rows)
    n = max(1, min(n, LOG_VIEW_MAX))
    return {"sursa": source, "total": total, "randuri": rows[-n:], "module": sorted(modules)}


class Panel:
    """The panel's state: one entry per source, each with its fields, time of the data and time last seen changed."""

    def __init__(self, hub):
        self.hub, self.lock = hub, threading.Lock()
        self.src = {}  # name -> {"date": …, "ora_s": …, "schimbat_s": …, "eroare": …}
        self.last_poll = None
        self.sessions = []  # the live sessions on os/live, as last listed (a 304 keeps them)
        self.days = {}  # report folder -> names, as last listed (a 304 keeps them)
        self.cycle_cache = {}
        self.hw_tools = None  # P6-TUF-70: the newest `test-unelte` rows of a board test
        self.changed = threading.Condition()  # woken at every state from the OS (the live streams wait on it)
        self.version = 0
        self.commands = None  # P6-TUF-03: a Commands when the command key is there
        self.oslog = OsLog()  # P6-TUF-37: main() gives it its file
        self.sync = None  # P6-TUF-35: a sinc.Sync when the sync key is there
        self.phone = None  # P6-TUF-83: a telefon.Phone when the sync is on (it carries the files)
        self.notices = Notices()  # P6-TUF-38: main() gives it its file
        self.command_journal = None  # P6-TUF-58: the button journal's file, exported even while the buttons are off
        self.pictures = None  # P6-TUF-43: a Pictures when the buttons are on
        self.copies = None  # P6-TUF-41: a copii.Copies when the copies' key is there
        self.health = None  # P6-TUF-47: a sanatate.Health when the OS listener is on
        self.health_from = None  # which computer sent the last health report (centre 5 Dec 18:53)
        self.speeds = Speeds()  # P6-TUF-79: main() gives it its file

    def wake(self):
        with self.changed:
            self.version += 1
            self.changed.notify_all()

    def put_os(self, state, origin="workstation"):
        """A state sent by the OS (step 3): its age counts from when it arrived (the OS clock may be off). `origin`
        "qemu" = the OS in QEMU on the TUF (from 127.0.0.1): its own source, never the workstation's."""
        with self.lock:
            self._put(QEMU_SOURCE if origin == "qemu" else "os", state, time.time())
        if isinstance(state, dict):
            self.oslog.add(state.get("jurnal"))
        with self.changed:
            self.version += 1
            self.changed.notify_all()

    def _put(self, name, data, ora_s):
        old = self.src.get(name, {})
        changed = old.get("date") != data
        self.src[name] = {"date": data, "ora_s": ora_s,
                          "schimbat_s": time.time() if changed or "schimbat_s" not in old else old["schimbat_s"],
                          "eroare": None}

    def _one(self, name, path, ref, parse, repo=HUB):
        try:
            kind, text = self.hub.get(path, ref, repo)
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

    def poll(self, now=None):
        # P6-389: the agent's page from os/live (every tour); before the OS has put it there, from main.
        if self._one("agent", "live/os-agent.md", "os/live", parse_agent) == "lipsa":
            self.hub.forget("live/os-agent.md", "main")
            self._one("agent", "live/os-agent.md", "main", parse_agent)
        self._one("placa", "placa/COADA.md", "main", parse_queue)
        self._one("record", "placa/record.json", "main", parse_record)
        self._one("telefon", "live/telefon/stare.md", "os/live", parse_phone)
        self._one("kronos", "stare/kronos.md", "main", parse_kronos)
        self._one("laborator", "laborator-tuf/raport.md", "main", parse_lab)
        self._one("kronos_coada", KRONOS_QUEUE, "main", parse_kronos_queue, KRONOS_REPO)
        self._one("kronos_live", "live/kronos.json", "kronos/live", parse_kronos_live)
        self._results(now)
        self._speeds()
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
        self.check_notices(now)

    def _speeds(self):
        """P6-TUF-79: the speed history, every SPEEDS_S (the page gets it as the source `viteze`)."""
        if not self.speeds.due():
            return
        try:
            self.speeds.refresh(self.hub)
            pts = self.speeds.points()
            with self.lock:
                self._put("viteze", {"puncte": pts}, None)
        except Exception as e:
            with self.lock:
                self.src.setdefault("viteze", {})["eroare"] = f"{type(e).__name__}: {e}"[:300]

    def check_notices(self, now=None):
        """P6-TUF-38: the announcements; the page gets them with the next state."""
        now = now or time.time()
        with self.lock:
            src = {k: dict(v) for k, v in self.src.items()}
        quiet = None
        live = [src[k] for k in OS_SOURCES if k in src and src[k].get("ora_s")]
        if live:
            quiet = all(now - s["ora_s"] > STALE_S for s in live)
        if self.notices.check(src, quiet, now):
            self.wake()

    def _results(self, now=None):
        """The newest OS reports of today (`rezultate/os-automat/<azi>/`; before the first one of the day, yesterday's)."""
        try:
            for back in (0, 1):
                day = time.strftime("%Y-%m-%d", time.localtime((now or time.time()) - back * 86400))
                folder = f"rezultate/os-automat/{day}"
                kind, names = self.hub.get(folder, "main")
                if kind == "neschimbat":
                    names = self.days.get(folder)
                if kind == "lipsa" or not names:
                    continue
                self.days[folder] = names
                cycles = sorted(n for n in names if CYCLE_NAME.search(n))
                logs = sorted((int(GPU_LOG.search(n)[1]), n) for n in names if GPU_LOG.search(n))
                starts = []
                for n in cycles:
                    m = CYCLE_NAME.search(n)
                    try:
                        starts.append(time.mktime(time.strptime(m[1] + m[2], "%Y%m%d%H%M")))
                    except ValueError:
                        pass
                data = {"zi": day, "rapoarte": len(names), "gpu_jurnal": logs[-1][1] if logs else None,
                        "ultimul": None, "inceputuri_s": starts}
                # The last board test's rows (3): the newest one, and the newest with `test-unelte` rows (#70).
                for n in cycles[-ROWS_PER_TEST:]:
                    k, text = self.hub.get(f"{folder}/{n}", "main")
                    if k == "nou":
                        self.cycle_cache[n] = parse_cycle(n, text)
                if cycles:
                    data["ultimul"] = self.cycle_cache.get(cycles[-1])
                for n in reversed(cycles[-ROWS_PER_TEST:]):
                    c = self.cycle_cache.get(n)
                    if c and c.get("unelte"):
                        self.hw_tools = {"raport": n, "ora_s": c.get("ora_s") or c.get("inceput_s"), "unelte": c["unelte"]}
                        break
                data["unelte_hw"] = self.hw_tools
                with self.lock:
                    self._put("rezultate", data, (data["ultimul"] or {}).get("ora_s"))
                return
        except Exception as e:
            with self.lock:
                self.src.setdefault("rezultate", {})["eroare"] = f"{type(e).__name__}: {e}"[:300]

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
                    "tacut": (name in OS_SOURCES or name == QEMU_SOURCE) and (own is None or now - own > STALE_S),
                }
            os_live = [out["surse"][k] for k in OS_SOURCES if k in out["surse"]]
            out["os_tacut"] = all(s["tacut"] for s in os_live) if os_live else True
            out["banda"] = board_band(self.src, now)
            # Centre 09:15: a quiet OS is normal while a test row boots (Windows -> OS); red only after BOOT_QUIET_S.
            row_from = out["banda"].get("rand_de_la_s")
            out["os_porneste"] = bool(out["os_tacut"] and row_from and now - row_from < BOOT_QUIET_S)
        out["comenzi"] = self.commands.snapshot() if self.commands else None
        out["sinc"] = redact_all(self.sync.snapshot()) if self.sync else None
        out["telefon"] = self.phone.snapshot() if self.phone else None
        out["notificari"] = self.notices.snapshot()
        out["capturi"] = self.pictures.snapshot() if self.pictures else None
        out["copii"] = self.copies.snapshot() if self.copies else None
        out["sanatate"] = self.health.snapshot() if self.health else None
        out["sanatate_de_la"] = self.health_from
        return redact_all(out)


def make_handler(panel, page, receiver=None, os_only=False, tools_path=DEFAULT_TOOLS):
    """`os_only`: the listener on the home network (or QEMU's), which only takes `POST /os/stare`; the page and the
    state are served only on the Tailscale listener."""
    streams = threading.BoundedSemaphore(MAX_STREAMS)
    rate, rate_lock = [0.0], threading.Lock()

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

        def _body(self, limit):
            try:
                n = int(self.headers.get("Content-Length", ""))
            except ValueError:
                self._send(411, b"lipseste lungimea\n", "text/plain; charset=utf-8")
                return None
            if not 0 < n <= limit:
                self._send(413, b"prea mare\n", "text/plain; charset=utf-8")
                return None
            return self.rfile.read(n)

        def _json(self, code, v):
            self._send(code, json.dumps(v, ensure_ascii=False).encode(), "application/json")

        def do_POST(self):
            path = self.path.split("?")[0]
            cmds = panel.commands
            if os_only and receiver is not None and path in ("/os/comenzi", "/os/raspuns") and cmds is not None:
                return self._from_os(path, cmds)
            if os_only and receiver is not None and path == "/os/captura" and panel.pictures is not None:
                body = self._body(MAX_PICTURE)
                if body is None:
                    return
                code, text = panel.pictures.take(receiver.key, self.headers.get("X-Cyber-Aplicatie"), body,
                                                 self.headers.get("X-Cyber-Semnatura"))
                if os.environ.get("CYBER_PANOU_TEST"):
                    print(f"panou --test-aplicatii: /os/captura: {code} {text}", flush=True)
                return self._send(code, (text + "\n").encode(), "text/plain; charset=utf-8")
            if os_only and receiver is not None and path == "/os/sanatate" and panel.health is not None:
                body = self._body(sanatate.MAX_BODY)
                if body is None:
                    return
                code, text = panel.health.take(receiver.key, body, self.headers.get("X-Cyber-Semnatura"))
                if code == 200:
                    panel.health_from = self._computer()
                if os.environ.get("CYBER_PANOU_TEST"):
                    print(f"panou --test-sanatate: /os/sanatate: {code} {text}", flush=True)
                return self._send(code, (text + "\n").encode(), "text/plain; charset=utf-8")
            if os_only and path in ("/os/copii/bucata", "/os/copii/gata") and panel.copies is not None:
                body = self._body(copii.UPLOAD_PIECE if path.endswith("bucata") else MAX_ASK)
                if body is None:
                    return
                h = self.headers
                if path.endswith("bucata"):
                    code, text = panel.copies.piece(h.get("X-Cyber-Copie"), h.get("X-Cyber-Pozitie"), h.get("X-Cyber-Total"),
                                                    body, h.get("X-Cyber-Semnatura"))
                else:
                    code, text = panel.copies.done(body, h.get("X-Cyber-Semnatura"))
                    if os.environ.get("CYBER_PANOU_TEST"):
                        print(f"panou --test-copii: /os/copii/gata: {code} {text}", flush=True)
                return self._send(code, (text + "\n").encode(), "text/plain; charset=utf-8")
            if os_only and path.startswith("/os/sinc/") and panel.sync is not None:
                body = self._body(sinc.MAX_LIST if path == "/os/sinc/lista" else sinc.MAX_REQUEST)
                if body is None:
                    return
                code, out = panel.sync.handle(path, body)
                return self._send(code, out, "application/octet-stream" if code == 200 else "text/plain; charset=utf-8")
            if not os_only and path.startswith("/panou/"):
                return self._from_page(path, cmds)
            if path != "/os/stare" or receiver is None:
                return self._send(404, b"nu exista\n", "text/plain; charset=utf-8")
            body = self._body(MAX_STATE)
            if body is None:
                return
            code, text = receiver.take(body, self.headers.get("X-Cyber-Semnatura"),
                                       "qemu" if self.client_address[0] == "127.0.0.1" else "workstation")
            self._send(code, (text + "\n").encode(), "text/plain; charset=utf-8")

        def _computer(self):
            """Who sent it: QEMU on the TUF reaches the listener from 127.0.0.1; the workstation, over the home network."""
            return "OS-ul din QEMU de pe TUF" if self.client_address[0] == "127.0.0.1" else "OS-ul de pe workstation"

        def _from_os(self, path, cmds):
            """P6-TUF-03: the OS asks for a command / brings an answer; both signed with the state key."""
            body = self._body(MAX_ASK if path == "/os/comenzi" else MAX_ANSWER)
            if body is None:
                return
            if not receiver.signed(body, self.headers.get("X-Cyber-Semnatura")):
                return self._send(403, b"semnatura gresita\n", "text/plain; charset=utf-8")
            try:
                v = json.loads(body.decode("utf-8"))
                if not isinstance(v, dict):
                    raise ValueError
            except (ValueError, UnicodeDecodeError):
                return self._send(400, b"forma gresita\n", "text/plain; charset=utf-8")
            if path == "/os/comenzi":
                if v.get("forma") != FORM_OS or not isinstance(v.get("astept"), int):
                    return self._send(400, b"forma gresita\n", "text/plain; charset=utf-8")
                who = self._computer()
                raw = cmds.for_os(v["astept"], v.get("ocupat"), who)
                if raw is None:
                    return self._send(204, b"", "text/plain; charset=utf-8")
                return self._send(200, raw.encode(), "application/json")
            if v.get("forma") != FORM_LIVE or v.get("sesiune") != SESSION:
                return self._send(400, b"forma gresita\n", "text/plain; charset=utf-8")
            code, text = cmds.answer(v)
            self._send(code, (text + "\n").encode(), "text/plain; charset=utf-8")

        def _from_page(self, path, cmds):
            """P6-TUF-03: a button. Only with `X-Cyber-Panou: 1` (a form of another site cannot set it)."""
            if self.headers.get("X-Cyber-Panou") != "1":
                return self._send(403, b"lipseste antetul X-Cyber-Panou\n", "text/plain; charset=utf-8")
            if path == "/panou/sinc":
                return self._sync_choice()
            if path == "/panou/telefon/trimite":
                return self._phone_receive()
            if cmds is None:
                return self._json(503, {"stare": "REFUZAT", "motiv": "comenzile nu sunt pornite pe acest panou (lipseste cheia panou-comenzi.cheie)"})
            body = self._body(MAX_ASK)
            if body is None:
                return
            try:
                v = json.loads(body.decode("utf-8"))
                if not isinstance(v, dict):
                    raise ValueError
            except (ValueError, UnicodeDecodeError):
                return self._json(400, {"stare": "REFUZAT", "motiv": "forma gresita"})
            with rate_lock:
                now = time.monotonic()
                if now - rate[0] < 1.0:
                    return self._json(429, {"stare": "REFUZAT", "motiv": "cel mult o comanda pe secunda"})
                rate[0] = now
            if path == "/panou/comanda":
                code, out = cmds.submit(v.get("text", ""))
            elif path == "/panou/kronos/sterge":
                if v.get("da") is not True:
                    return self._json(400, {"stare": "REFUZAT", "motiv": "lipseste confirmarea"})
                code, out = cmds.clear_kronos()
            elif path == "/panou/kronos":
                code, out = cmds.submit(v.get("text", ""), fel="kronos")
            elif path == "/panou/confirma":
                code, out = cmds.confirm(v.get("jeton", ""), v.get("da") is True)
            else:
                return self._json(404, {"stare": "REFUZAT", "motiv": "nu exista"})
            self._json(code, redact_all(out))

        def _phone_receive(self):
            """P6-TUF-83: a file from the phone -> `~/CyberSync/primite/` only (the sync takes it to the OS)."""
            if panel.phone is None:
                return self._json(503, {"stare": "REFUZAT", "motiv": "sincronizarea nu e pornita (lipseste sinc.cheie): fisierele n-ar ajunge in OS"})
            body = self._body(panel.phone.max_file)
            if body is None:
                return
            try:
                name = panel.phone.receive(urllib.parse.unquote(self.headers.get("X-Cyber-Nume", "")), body)
            except telefon.Refused as e:
                return self._json(e.code, {"stare": "REFUZAT", "motiv": e.why})
            except OSError:
                return self._json(500, {"stare": "REFUZAT", "motiv": "nu s-a putut scrie pe TUF"})
            panel.wake()
            self._json(200, {"stare": "PRIMIT", "nume": name, "unde": "primite/ (ajunge in OS la urmatoarea sincronizare)"})

        def _sync_choice(self):
            """P6-TUF-35: a click on a conflict or a waiting deletion (`{"cale": …, "alege": …}`)."""
            if panel.sync is None:
                return self._json(503, {"stare": "REFUZAT", "motiv": "sincronizarea nu e pornita (lipseste sinc.cheie)"})
            body = self._body(MAX_ASK)
            if body is None:
                return
            try:
                v = json.loads(body.decode("utf-8"))
                rel = sinc.safe_rel(v.get("cale"))
            except (ValueError, UnicodeDecodeError, AttributeError, sinc.Refused):
                return self._json(400, {"stare": "REFUZAT", "motiv": "forma gresita"})
            code, out = panel.sync.choose(rel, v.get("alege"))
            self._json(code, out)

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

        def _journal(self, path):
            """P6-TUF-37: `?sursa=os|comenzi&nivel=toate|avertismente|erori&modul=&cauta=&n=`; `.txt` downloads."""
            q = urllib.parse.parse_qs(self.path.partition("?")[2])
            arg = lambda k, d="": (q.get(k) or [d])[0][:200]
            source = arg("sursa", "os")
            if source not in ("os", "comenzi") or arg("nivel", "toate") not in ("toate", "avertismente", "erori"):
                return self._send(400, b"filtru gresit\n", "text/plain; charset=utf-8")
            try:
                n = int(arg("n", "500"))
            except ValueError:
                n = 500
            if source == "os":
                entries = panel.oslog.entries()
            else:
                entries = command_entries(panel.commands.journal if panel.commands else None)
            v = log_view(entries, source, arg("nivel", "toate"), arg("modul"), arg("cauta"),
                         n if path.endswith(".json") else LOG_VIEW_MAX * 10)
            if path.endswith(".json"):
                return self._json(200, v)
            body = "".join(f"{r['ora']}  {r['rand']}\n" for r in v["randuri"]).encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            name = f"jurnal-{source}-{time.strftime('%Y%m%d-%H%M')}.txt"
            self.send_header("Content-Disposition", f'attachment; filename="{name}"')
            self.end_headers()
            self.wfile.write(body)

        def _export(self):
            """P6-TUF-58: `/export.txt?ce=toate|comenzi|notificari`, a text file to keep."""
            q = urllib.parse.parse_qs(self.path.partition("?")[2])
            what = (q.get("ce") or ["toate"])[0]
            if what not in EXPORT_WHAT:
                return self._send(400, b"ce=toate, comenzi sau notificari\n", "text/plain; charset=utf-8")
            journal = panel.commands.journal if panel.commands else panel.command_journal
            body = export_text(what, command_entries(journal),
                               panel.notices.all()).encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            name = f"panou-{what}-{time.strftime('%Y%m%d-%H%M')}.txt"
            self.send_header("Content-Disposition", f'attachment; filename="{name}"')
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            path = self.path.split("?")[0]
            if os_only:
                self._send(404, b"nu exista\n", "text/plain; charset=utf-8")
            elif path == "/evenimente":
                self._stream()
            elif path in ("/", "/index.html"):
                self._send(200, page, "text/html; charset=utf-8")
            elif path == "/catalog.json":
                try:
                    with open(os.path.join(HERE, "catalog.json"), "rb") as f:
                        self._send(200, f.read(), "application/json")
                except OSError:
                    self._send(404, b"fara catalog\n", "text/plain; charset=utf-8")
            elif path in ("/jurnal.json", "/jurnal.txt"):
                self._journal(path)
            elif path == "/export.txt":
                self._export()
            elif path.startswith("/telefon/fisier/"):
                data = panel.phone.read_out(urllib.parse.unquote(path[len("/telefon/fisier/"):])) if panel.phone else None
                if data is None:
                    self._send(404, b"nu exista\n", "text/plain; charset=utf-8")
                else:
                    # Always a download, never shown inline (a page from the OS cannot run in the panel's origin).
                    self.send_response(200)
                    self.send_header("Content-Type", "application/octet-stream")
                    self.send_header("Content-Disposition", "attachment; filename*=UTF-8''" + urllib.parse.quote(urllib.parse.unquote(path.rsplit("/", 1)[1])))
                    self.send_header("Content-Length", str(len(data)))
                    self.send_header("Cache-Control", "no-store")
                    self.send_header("X-Content-Type-Options", "nosniff")
                    self.end_headers()
                    self.wfile.write(data)
            elif path.startswith("/captura/") and path.endswith(".png"):
                png = panel.pictures.get(path[len("/captura/"):-4]) if panel.pictures else None
                if png is None:
                    self._send(404, b"nicio captura\n", "text/plain; charset=utf-8")
                else:
                    self._send(200, png, "image/png")
            elif path == "/stare.json":
                self._send(200, json.dumps(panel.snapshot(), ensure_ascii=False).encode(), "application/json")
            elif path == "/unelte.json":
                try:
                    with open(tools_path, "rb") as f:
                        self._send(200, f.read(), "application/json")
                except OSError:
                    self._send(404, b"raportul uneltelor nu s-a facut inca\n", "text/plain; charset=utf-8")
            else:
                self._send(404, b"nu exista\n", "text/plain; charset=utf-8")

        def log_message(self, fmt, *args):  # no client addresses in the TUF log
            pass
    return H


def load_catalog():
    with open(os.path.join(HERE, "catalog.json"), encoding="utf-8") as f:
        return json.load(f)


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
    ap.add_argument("--cheie-comenzi", default=DEFAULT_COMMAND_KEY, help="P6-TUF-03: cheia comenzilor (aceiasi octeti ca /usb/hub/panou-comenzi.cheie)")
    ap.add_argument("--jurnal-comenzi", default=DEFAULT_JOURNAL, help="P6-TUF-03: jurnalul butoanelor")
    ap.add_argument("--jurnal-os", default=DEFAULT_OS_LOG, help="P6-TUF-37: istoricul jurnalului OS-ului")
    ap.add_argument("--sinc-cheie", default=sinc.DEFAULT_KEY, help="P6-TUF-35: cheia sincronizarii (aceiasi octeti ca /usb/hub/sinc.cheie)")
    ap.add_argument("--sinc-dosar", default=sinc.DEFAULT_DIR, help="P6-TUF-35: dosarul sincronizat pe TUF")
    ap.add_argument("--test-sinc", metavar="DOSAR", help="testul QEMU `sinc`: doar sincronizarea, cheia de test, 127.0.0.1:18461")
    ap.add_argument("--unelte", default=DEFAULT_TOOLS, help="P6-TUF-67: raportul saptamanal al uneltelor (unelte.py)")
    ap.add_argument("--capturi", default=DEFAULT_PICTURES, help="P6-TUF-43: dosarul capturilor aplicatiilor")
    ap.add_argument("--test-aplicatii", metavar="DOSAR", help="testul QEMU `aplicatii`: arata + captura, 127.0.0.1:18462")
    ap.add_argument("--copii-cheie", default=copii.DEFAULT_KEY, help="P6-TUF-41: cheia copiilor (aceiasi octeti ca /usb/hub/copii.cheie)")
    ap.add_argument("--copii-dosar", default=copii.DEFAULT_DIR, help="P6-TUF-41: unde pastreaza TUF copiile")
    ap.add_argument("--test-copii", metavar="DOSAR", help="testul QEMU `copii-tuf`: primirea copiilor, cheia de test, 127.0.0.1:18463")
    ap.add_argument("--sanatate", default=sanatate.DEFAULT_PATH, help="P6-TUF-47: unde tine panoul rapoartele de sanatate")
    ap.add_argument("--test-sanatate", metavar="DOSAR", help="testul QEMU `sanatate`: raportul de la pornire, cheia de test, 127.0.0.1:18464")
    ap.add_argument("--exporta", metavar="FISIER",
                    help="P6-TUF-58: scrie jurnalul de comenzi si notificarile intr-un fisier text si iese")
    ap.add_argument("--ce", choices=sorted(EXPORT_WHAT), default="toate", help="P6-TUF-58: ce intra in --exporta")
    ap.add_argument("--fara-local", action="store_true",
                    help="nu asculta si pe 127.0.0.1 (implicit: pagina si pe TUF insusi, http://127.0.0.1:<port>/)")
    ap.add_argument("--test-os", action="store_true", help="testul QEMU `panou`: doar primirea, cheia de test, 127.0.0.1:18460")
    a = ap.parse_args(argv)

    if a.test_sinc:
        panel = Panel(Hub(a.dosar or os.path.join(HERE, "test-date")))
        panel.sync = sinc.Sync(sinc.TEST_KEY, a.test_sinc, a.test_sinc.rstrip("/") + "-stare", max_file=TEST_SYNC_MAX_FILE)
        srv = ThreadingHTTPServer(("127.0.0.1", TEST_SYNC_PORT), make_handler(panel, b"", None, os_only=True))
        print(f"panou --test-sinc: sincronizarea pe 127.0.0.1:{TEST_SYNC_PORT}, dosarul {a.test_sinc}", flush=True)
        srv.serve_forever()
        return 0
    if a.test_copii:
        os.environ["CYBER_PANOU_TEST"] = "1"
        panel = Panel(Hub(a.dosar or os.path.join(HERE, "test-date")))
        panel.copies = copii.Copies(copii.TEST_KEY, a.test_copii, keep=2)
        srv = ThreadingHTTPServer(("127.0.0.1", TEST_COPIES_PORT), make_handler(panel, b"", None, os_only=True))
        print(f"panou --test-copii: astept copiile pe 127.0.0.1:{TEST_COPIES_PORT}, in {a.test_copii}", flush=True)
        srv.serve_forever()
        return 0
    if a.test_sanatate:
        os.environ["CYBER_PANOU_TEST"] = "1"
        panel = Panel(Hub(a.dosar or os.path.join(HERE, "test-date")))
        receiver = OsReceiver(TEST_KEY, panel)
        panel.health = sanatate.Health(os.path.join(a.test_sanatate, "sanatate.json"))
        srv = ThreadingHTTPServer(("127.0.0.1", TEST_HEALTH_PORT), make_handler(panel, b"", receiver, os_only=True))
        print(f"panou --test-sanatate: astept raportul pe 127.0.0.1:{TEST_HEALTH_PORT}, in {a.test_sanatate}", flush=True)
        srv.serve_forever()
        return 0
    if a.test_aplicatii:
        os.environ["CYBER_PANOU_TEST"] = "1"
        panel = Panel(Hub(a.dosar or os.path.join(HERE, "test-date")))
        receiver = OsReceiver(TEST_KEY, panel)
        panel.commands = TestApps(TEST_COMMAND_KEY)
        panel.pictures = Pictures(a.test_aplicatii, load_catalog().get("arata", []))
        srv = ThreadingHTTPServer(("127.0.0.1", TEST_APPS_PORT), make_handler(panel, b"", receiver, os_only=True))
        print(f"panou --test-aplicatii: astept pe 127.0.0.1:{TEST_APPS_PORT}, capturile in {a.test_aplicatii}", flush=True)
        srv.serve_forever()
        return 0
    if a.test_os:
        panel = Panel(Hub(a.dosar or os.path.join(HERE, "test-date")))
        receiver = OsReceiver(TEST_KEY, panel, accept_limit=TEST_ACCEPT)
        panel.commands = TestCommands(TEST_COMMAND_KEY)
        srv = ThreadingHTTPServer(("127.0.0.1", TEST_PORT), make_handler(panel, b"", receiver, os_only=True))
        print(f"panou --test-os: primesc starile pe 127.0.0.1:{TEST_PORT}, {TEST_ACCEPT} apoi 410", flush=True)
        srv.serve_forever()
        return 0

    if a.exporta:
        text = export_text(a.ce, command_entries(a.jurnal_comenzi), Notices(DEFAULT_NOTICES).all())
        out = os.path.expanduser(a.exporta)
        if os.path.dirname(out):
            os.makedirs(os.path.dirname(out), exist_ok=True)
        with open(out, "w", encoding="utf-8") as f:
            f.write(text)
        print(f"panou: exportul ({EXPORT_WHAT[a.ce]}) e in {out}", flush=True)
        return 0

    token = None if a.dosar else gh_token()  # None: asked again at every poll (Hub.get)
    panel = Panel(Hub(a.dosar, token))
    panel.oslog = OsLog(a.jurnal_os)
    panel.notices = Notices(DEFAULT_NOTICES)
    panel.speeds = Speeds(None if a.dosar else DEFAULT_SPEEDS)
    panel.command_journal = a.jurnal_comenzi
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
            if panel.copies:
                panel.copies.probe()  # P6-TUF-41: once a week, the newest copy checked again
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
        panel.health = sanatate.Health(a.sanatate)  # P6-TUF-47: signed with the same key as the states
        panel.health.on_change = panel.wake
        panel.health.announce = panel.notices.announce
        # P6-TUF-03: the buttons, only with the command key (made by tools/panou/os-qemu.sh pregateste).
        try:
            with open(a.cheie_comenzi, "rb") as f:
                ckey = f.read()
            if len(ckey) < 32:
                raise OSError("prea scurta")
            catalog = load_catalog()
            panel.commands = Commands(ckey, catalog, a.jurnal_comenzi, history=KronosHistory(DEFAULT_KRONOS_HISTORY))
            panel.commands.on_change = panel.wake
            panel.pictures = Pictures(a.capturi, catalog.get("arata", []))  # P6-TUF-43
            panel.pictures.on_change = panel.wake
            print("panou: butoanele sunt pornite (cheia de comenzi gasita)", flush=True)
        except (OSError, ValueError) as e:
            print(f"panou: butoanele raman oprite ({a.cheie_comenzi}: {e})", flush=True)
        # P6-TUF-41: the backups, only with their own key (the same bytes as the stick's hub/copii.cheie).
        try:
            with open(a.copii_cheie, "rb") as f:
                panel.copies = copii.Copies(f.read(), a.copii_dosar)
            panel.copies.on_change = panel.wake
            panel.copies.announce = panel.notices.announce
            print("panou: copiile de rezerva sunt pornite (cheia copii.cheie gasita)", flush=True)
        except (OSError, ValueError) as e:
            print(f"panou: copiile de rezerva raman oprite ({a.copii_cheie}: {e})", flush=True)
        # P6-TUF-35: the sync, only with its own key (made by tools/panou/os-qemu.sh pregateste).
        try:
            with open(a.sinc_cheie, "rb") as f:
                skey = f.read()
            panel.sync = sinc.Sync(skey, a.sinc_dosar)
            panel.sync.on_change = panel.wake
            print("panou: sincronizarea e pornita (cheia sinc.cheie gasita)", flush=True)
            panel.phone = telefon.Phone(a.sinc_dosar, journal=lambda t: panel.notices.announce("telefon", t))
        except (OSError, ValueError) as e:
            print(f"panou: sincronizarea ramane oprita ({a.sinc_cheie}: {e})", flush=True)
        os_srv = ThreadingHTTPServer((a.adresa_os, a.port_os), make_handler(panel, page, receiver, os_only=True))
        threading.Thread(target=os_srv.serve_forever, daemon=True).start()
        print(f"panou: primesc starile OS-ului pe portul {a.port_os}", flush=True)
    srv = ThreadingHTTPServer((addr, a.port), make_handler(panel, page, tools_path=a.unelte))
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
