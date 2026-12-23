#!/usr/bin/env python3
r"""Test mail server for the `email` QEMU scenario (P6-TUF-97): IMAP on 127.0.0.1:18453 and SMTP on 127.0.0.1:18454,
both TLS 1.3 from the first byte (as ports 993 / 465), certificate for test.cyber.local (tls/tests/data); the guest
reaches them as 10.0.2.2. `--plain` = the same without TLS (host tests of user/src/mail.rs).

The account is invented for the test: user `proba@cyber.local`, password `parola-de-proba` (any other password gets
`NO` / 535). The mailbox starts with 3 messages (plain text; UTF-8 with an HTML alternative; a PNG attachment with a
UTF-8 file name + a Latin-2 text). Only what /bin/email sends is understood (LOGIN, EXAMINE / SELECT, FETCH with
RFC822.SIZE + BODY.PEEK[HEADER.FIELDS (DATE FROM SUBJECT)] or BODY.PEEK[], LOGOUT); anything else gets BAD.
P6-TUF-99: LIST "" "*" (INBOX, `Arhivă` as `Arhiv&AQM-` with \Archive and 2 messages, an empty `Trimise` with \Sent,
`[Cyber]` with \Noselect, `Proiect 01` ... `Proiect 14` empty, `Incuiat` which cannot be opened) and SEARCH [CHARSET UTF-8] TEXT <string> (a quoted string or a literal), which looks
for the text in the decoded headers and texts, without regard to case.
APPEND <folder> (\Seen) <literal> (the copy of a sent message, P6-TUF-100): the message gets the same checks as SMTP
and goes at the end of the folder.
P6-TUF-102: CAPABILITY (MOVE), SELECT, UID MOVE; FETCH may ask the UID too; `--cos` adds the trash `Coș` (\Trash).
P6-520: after SELECT, a FETCH answer also holds the flags of the last message, which nobody asked for.
P6-TUF-104: `--toti` adds a 4th message to several people (reply to all).
P6-TUF-103: FETCH may ask the FLAGS too (\Seen: message 1 of INBOX and the archive at the start, what APPEND puts); UID
STORE <uid> +FLAGS.SILENT / -FLAGS.SILENT (\Seen) after SELECT. P6-524: for the even messages the FLAGS come after the
headers (RFC 3501 lets a server answer the items in any order).
P6-TUF-109: the star, \Flagged: none at the start; FETCH FLAGS says it, UID STORE +/-FLAGS.SILENT (\Flagged) changes it.
P6-TUF-115: the list FETCH may ask CONTENT-TYPE among the header fields (the paperclip of a message with attachments).
P6-TUF-110: SEARCH ALL / UNSEEN / FLAGGED, alone or before TEXT (the window's filter).
P6-TUF-101: EXAMINE also says UIDNEXT; SEARCH UID <a>:<b> (the new mail). P6-517: a message sent with "Stearsa" at the
start of its subject takes a UID but is gone at once, as one deleted from the phone before the next look.
P6-538 (`--refuz`, scenario `email-alese-refuz`): no trash, UID MOVE of message 1 of INBOX is refused, and the archive
opened with SELECT has another UIDVALIDITY than with EXAMINE (as if it had been made again between the two).
SMTP checks what a real server would: AUTH PLAIN first, the envelope, then the message itself with Python's email
parser (Date, From, To, Subject, Message-ID, MIME-Version present, no defects, lines <= 998 octets, CRLF only, the
attachments decodable). A good message is put at the end of the mailbox, so IMAP shows it next; a bad one gets 554 and
the reason. Each event is printed as one `[email-server]` line."""
import base64, email, email.policy, hashlib, socket, ssl, sys, threading
from email.message import EmailMessage
from email.mime.base import MIMEBase
from email.mime.multipart import MIMEMultipart
from email.mime.text import MIMEText
from email.header import Header
from email import encoders

USER, PASSWORD = "proba@cyber.local", "parola-de-proba"
PLAIN = "--plain" in sys.argv
REFUSE = "--refuz" in sys.argv
DELAY = int(sys.argv[sys.argv.index("--intarzie") + 1]) if "--intarzie" in sys.argv else 0
D = sys.path[0] + "/../tls/tests/data"


def log(*a):
    print("[email-server]", *a, flush=True)


def png_bytes():
    """The attachment of message 3; tools/after-email.sh makes the same bytes to compare."""
    return bytes((i * 7 + 3) % 256 for i in range(3000))


def mailbox():
    m1 = EmailMessage()
    m1["From"] = "Ana Pop <ana@exemplu.ro>"
    m1["To"] = USER
    m1["Subject"] = "Salut simplu"
    m1["Date"] = "Wed, 16 Dec 2026 10:00:00 +0200"
    m1["Message-ID"] = "<1@exemplu.ro>"
    m1.set_content("Buna ziua.\nAcesta e un rand.\n.Rand care incepe cu punct.\n")
    m2 = EmailMessage()
    m2["From"] = Header("Ștefan Țăran", "utf-8").encode() + " <stefan@exemplu.ro>"
    m2["To"] = USER
    m2["Subject"] = "Întâlnire mâine — ședință"
    m2["Date"] = "Wed, 16 Dec 2026 11:00:00 +0200"
    m2["Message-ID"] = "<2@exemplu.ro>"
    m2.set_content("Bună! Ședința e mâine la ora 10, în sala „Mare”.\n", cte="quoted-printable")
    m2.add_alternative("<html><body><p>Bun&#259;! <b>Ședința</b> e mâine.</p></body></html>", subtype="html")
    m3 = MIMEMultipart()
    m3["From"] = "birou@exemplu.ro"
    m3["To"] = USER
    m3["Subject"] = Header("Factură", "iso-8859-2").encode()
    m3["Date"] = "Wed, 16 Dec 2026 12:00:00 +0200"
    m3["Message-ID"] = "<3@exemplu.ro>"
    m3.attach(MIMEText("Factura în ataşament. Mulţumim.", "plain", "iso-8859-2"))
    p = MIMEBase("image", "png")
    p.set_payload(png_bytes())
    encoders.encode_base64(p)
    p.add_header("Content-Disposition", "attachment", filename=("utf-8", "", "poză factură.png"))
    m3.attach(p)
    out = []
    for m in (m1, m2, m3):
        b = m.as_bytes() if isinstance(m, MIMEMultipart) else bytes(m)
        out.append(b.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n"))
    return out


BOX = mailbox()
if "--toti" in sys.argv:
    # P6-TUF-104: a 4th message to several people (a name with a comma, a double in Cc with other capitals, my own
    # address), for "reply to all"; only in the scenario `email-redirectionare`.
    m4 = EmailMessage()
    m4["From"] = Header("Ștefan Țăran", "utf-8").encode() + " <stefan@exemplu.ro>"
    m4["To"] = f'{USER}, "Pop, Ion" <ion@exemplu.ro>'
    # P6-526: the last name in Cc decodes to `Dan, <altul@exemplu.ro>`: the reply must take only dan@exemplu.ro.
    hidden = "=?utf-8?B?" + base64.b64encode("Dan, <altul@exemplu.ro>".encode()).decode() + "?="
    m4["Cc"] = "Ana Pop <ana@exemplu.ro>, STEFAN@exemplu.ro"
    m4["Subject"] = "Proiectul comun"
    m4["Date"] = "Wed, 16 Dec 2026 13:00:00 +0200"
    m4["Message-ID"] = "<4@exemplu.ro>"
    m4.set_content("Salut tuturor, ne vedem joi.\n")
    raw4 = bytes(m4).replace(b", STEFAN@exemplu.ro", b", STEFAN@exemplu.ro,\n " + hidden.encode() + b" <dan@exemplu.ro>")
    BOX.append(raw4.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n"))
if "--agrafe" in sys.argv:
    # P6-547, scenario `email-agrafa`: 4 = a scanner's letter, the PDF is the whole message, with a subject as long as the
    # row; 5 = multipart/mixed in capitals, on the next line of the header; 6 = one text in two forms, whose boundary only
    # looks like multipart/mixed; 7 = a text with a name (the reader shows it as a file).
    def raw(n, subject, ctype, body):
        head = (f"From: scaner@exemplu.ro\nTo: {USER}\nSubject: {subject}\nDate: Wed, 16 Dec 2026 {10 + n}:00:00 +0200\n"
                f"Message-ID: <{n}@exemplu.ro>\nMIME-Version: 1.0\nContent-Type: {ctype}\n\n")
        return (head + body).replace("\n", "\r\n").encode()
    BOX.append(raw(4, "Scanare cu un subiect foarte lung, cat tot randul listei, ca sa se vada ca nu intra sub agrafa",
                   'application/pdf; name="scan.pdf"', "%PDF-1.4 proba\n"))
    BOX.append(raw(5, "Antet pe doua randuri", '\n\tMultipart/MIXED;\n\tboundary="b5"',
                   '--b5\nContent-Type: text/plain\n\nCu fisier.\n--b5\nContent-Type: application/zip; name="a.zip"\n\nPK\n--b5--\n'))
    BOX.append(raw(6, "Doua forme", 'multipart/alternative; boundary="multipart/mixed"',
                   "--multipart/mixed\nContent-Type: text/plain\n\nText.\n--multipart/mixed\nContent-Type: text/html\n\n<p>Text.</p>\n--multipart/mixed--\n"))
    BOX.append(raw(7, "Text cu nume", 'text/plain; charset=utf-8; name="lista.txt"', "unu\ndoi\n"))
UIDS = list(range(1, len(BOX) + 1))  # of BOX; the other folders: UID = position
NEXT_UID = [len(BOX) + 1]
LOCK = threading.Lock()
# P6-TUF-103: the messages read (\Seen), by the identity of their bytes (the same object goes along when moved).
# At the start message 1 of INBOX and the archive are read; messages 2 and 3 and all that SMTP brings are not.
SEEN = {id(BOX[0])}
# P6-TUF-109: the messages with a star (\Flagged), the same way; none at the start.
FLAGGED = set()


def archive():
    a1 = EmailMessage()
    a1["From"] = "Contabilitate <contabil@exemplu.ro>"
    a1["To"] = USER
    a1["Subject"] = "Contract vechi"
    a1["Date"] = "Mon, 14 Dec 2026 09:00:00 +0200"
    a1["Message-ID"] = "<a1@exemplu.ro>"
    a1.set_content("Contractul din 2025, pentru arhivă.\n")
    a2 = EmailMessage()
    a2["From"] = "birou@exemplu.ro"
    a2["To"] = USER
    a2["Subject"] = "Plata facturii"
    a2["Date"] = "Tue, 15 Dec 2026 09:00:00 +0200"
    a2["Message-ID"] = "<a2@exemplu.ro>"
    a2.set_content("Am primit plata pentru FACTURĂ nr. 7. Mulțumim!\n")
    return [bytes(m).replace(b"\r\n", b"\n").replace(b"\n", b"\r\n") for m in (a1, a2)]


# Name on the wire (modified UTF-7) -> (flags, messages). INBOX is BOX itself (SMTP adds to it).
ARCHIVE = archive()
SEEN.update(id(m) for m in ARCHIVE)
FOLDERS = {"INBOX": ("\\HasNoChildren", None), "Arhiv&AQM-": ("\\HasNoChildren \\Archive", ARCHIVE),
           "Trimise": ("\\HasNoChildren \\Sent", []), "[Cyber]": ("\\Noselect \\HasChildren", None)}
# P6-514: more folders than the window shows at once; the last one is listed, but the server refuses to open it.
FOLDERS.update({f"Proiect {i:02}": ("\\HasNoChildren", []) for i in range(1, 15)})
FOLDERS["Incuiat"] = ("\\HasNoChildren", None)
# P6-TUF-102 (`--cos`, scenario `email-mutare`): a trash, `Coș` as `Co&Ahk-`, marked \Trash.
if "--cos" in sys.argv:
    FOLDERS["Co&Ahk-"] = ("\\HasNoChildren \\Trash", [])
FUIDS = {}  # the folders other than INBOX: name -> [their UIDs, UIDNEXT]; at the start UID = position


def folder_box(name):
    if name.upper() == "INBOX":
        with LOCK:
            return list(BOX)
    f = FOLDERS.get(name)
    return None if f is None or "Noselect" in f[0] else f[1]


def folder_uids(name):
    """(the UIDs of the folder's messages, its UIDNEXT)"""
    if name.upper() == "INBOX":
        with LOCK:
            return list(UIDS), NEXT_UID[0]
    box = folder_box(name)
    with LOCK:
        st = FUIDS.setdefault(name, [list(range(1, len(box) + 1)), len(box) + 1])
        while len(st[0]) < len(box):  # added by APPEND or MOVE
            st[0].append(st[1])
            st[1] += 1
        return list(st[0]), st[1]


def move_out(src, uid, dest):
    """Takes the message with `uid` out of `src` and puts it at the end of `dest` (UID MOVE); False if there is none."""
    uids = folder_uids(src)[0]
    if uid not in uids:
        return False
    i = uids.index(uid)
    with LOCK:
        if src.upper() == "INBOX":
            m = BOX.pop(i)
            UIDS.pop(i)
        else:
            m = FOLDERS[src][1].pop(i)
            FUIDS[src][0].pop(i)
        if dest.upper() == "INBOX":
            BOX.append(m)
            UIDS.append(NEXT_UID[0])
            NEXT_UID[0] += 1
        else:
            FOLDERS[dest][1].append(m)
    return True


def searchable(raw):
    """The decoded headers and texts of a message, casefolded, for SEARCH TEXT."""
    m = email.message_from_bytes(raw, policy=email.policy.default)
    parts = [str(m.get(h, "")) for h in ("From", "To", "Cc", "Subject")]
    for p in m.walk():
        if p.get_content_maintype() == "text":
            try:
                parts.append(p.get_content())
            except Exception:
                pass
    return "\n".join(parts).casefold()


class Conn:
    def __init__(self, s):
        self.s, self.buf = s, b""

    def line(self):
        while b"\r\n" not in self.buf:
            d = self.s.recv(65536)
            if not d:
                raise EOFError
            self.buf += d
        l, _, self.buf = self.buf.partition(b"\r\n")
        return l

    def exact(self, n):
        while len(self.buf) < n:
            d = self.s.recv(65536)
            if not d:
                raise EOFError
            self.buf += d
        v, self.buf = self.buf[:n], self.buf[n:]
        return v

    def send(self, b):
        self.s.sendall(b if isinstance(b, bytes) else b.encode())


def imap_args(c, rest):
    """The arguments of a command: atoms, quoted strings, literals (asks for them with '+')."""
    out = []
    while True:
        rest = rest.lstrip(b" ")
        if not rest:
            return out
        if rest.startswith(b'"'):
            i, s = 1, b""
            while i < len(rest) and rest[i:i + 1] != b'"':
                if rest[i:i + 1] == b"\\":
                    i += 1
                s += rest[i:i + 1]
                i += 1
            out.append(s)
            rest = rest[i + 1:]
        elif rest.endswith(b"}") and rest.startswith(b"{"):
            n = int(rest[1:-1].rstrip(b"+"))
            c.send("+ da\r\n")
            out.append(c.exact(n))
            rest = c.line()
        else:
            w, _, rest = rest.partition(b" ")
            if w.startswith(b"{") and w.endswith(b"}"):
                n = int(w[1:-1].rstrip(b"+"))
                c.send("+ da\r\n")
                out.append(c.exact(n))
                rest = c.line()
            else:
                out.append(w)
            if rest is None:
                return out


def imap_name(rest):
    """The folder name at the start of the arguments: a quoted string or an atom."""
    return (rest.split(b'"')[1] if rest.startswith(b'"') else rest.split(b" ")[0]).decode()


def seqset(s, n):
    """A sequence set: `a`, `a:b`, `*`, and several of them joined by commas (P6-TUF-111)."""
    out = set()
    for part in s.split(","):
        a, _, b = part.partition(":")
        a = n if a == "*" else int(a)
        b = a if not b else (n if b == "*" else int(b))
        out.update(range(min(a, b), max(a, b) + 1))
    return out


def imap(c):
    c.send("* OK [CAPABILITY IMAP4rev1 IMAP4rev2] serverul de proba Cyber\r\n")
    auth = sel = writable = False
    while True:
        l = c.line()
        tag, _, rest = l.partition(b" ")
        cmd, _, rest = rest.partition(b" ")
        cmd = cmd.upper().decode()
        t = tag.decode()
        if cmd == "LOGIN":
            a = imap_args(c, rest)
            if len(a) == 2 and a[0].decode() == USER and a[1].decode() == PASSWORD:
                auth = True
                log("IMAP LOGIN bun")
                c.send(f"{t} OK LOGIN gata\r\n")
            else:
                log("IMAP LOGIN refuzat")
                c.send(f"{t} NO [AUTHENTICATIONFAILED] utilizator sau parola gresita\r\n")
        elif cmd in ("SELECT", "EXAMINE") and auth:
            a = imap_args(c, rest)
            name = a[0].decode() if a else ""
            box = folder_box(name) if a else None
            if box is not None:
                sel, writable = name, cmd == "SELECT"
                n = len(box)
                validity = 8 if REFUSE and writable and name.startswith("Arhiv") else 7
                c.send(f"* {n} EXISTS\r\n* 0 RECENT\r\n* FLAGS (\\Seen \\Flagged)\r\n* OK [UIDVALIDITY {validity}] ok\r\n* OK [UIDNEXT {folder_uids(name)[1]}] ok\r\n")
                # P6-536: `Proiect 01` keeps no star (a real server may say so); the others keep both flags.
                c.send(f"* OK [PERMANENTFLAGS (\\Seen{'' if name == 'Proiect 01' else ' \\Flagged'})] ok\r\n")
                c.send(f"{t} OK [{'READ-ONLY' if cmd == 'EXAMINE' else 'READ-WRITE'}] {cmd} gata\r\n")
                log(f"IMAP {cmd} {name} ({n} scrisori)")
            else:
                log(f"IMAP {cmd} {name}: nu exista")
                c.send(f"{t} NO nu exista dosarul\r\n")
        elif cmd == "LIST" and auth:
            a = imap_args(c, rest)
            if a != [b"", b"*"]:
                c.send(f"{t} BAD LIST: doar \"\" \"*\"\r\n")
                continue
            for name, (flags, _) in FOLDERS.items():
                c.send(f'* LIST ({flags}) "/" "{name}"\r\n')
            c.send(f"{t} OK LIST gata\r\n")
            log(f"IMAP LIST ({len(FOLDERS)} dosare)")
        elif cmd == "APPEND" and auth:
            # P6-516: as real servers do, a missing folder is refused before the literal is asked for (nothing more is
            # read), and an untagged line may come before the "+".
            if not rest.endswith(b"}"):
                c.send(f"{t} BAD APPEND: fara scrisoare\r\n")
                continue
            f = FOLDERS.get(imap_name(rest))
            if f is None or f[1] is None or "Noselect" in f[0]:
                log(f"IMAP APPEND {imap_name(rest)}: nu exista")
                c.send(f"{t} NO [TRYCREATE] nu exista dosarul\r\n")
                continue
            c.send("* OK inca putin\r\n")
            a = imap_args(c, rest)
            name = a[0].decode() if a else ""
            if len(a) != 3 or a[1] != b"(\\Seen)":
                c.send(f"{t} BAD APPEND: doar <dosar> (\\Seen) <scrisoare>\r\n")
            else:
                err = check_message(a[2])
                if err:
                    log("IMAP APPEND refuzat: " + err)
                    c.send(f"{t} NO scrisoare gresita: {err}\r\n")
                    continue
                with LOCK:
                    f[1].append(a[2])
                    SEEN.add(id(a[2]))
                log(f"IMAP APPEND {name}: {len(a[2])} octeti, sha {hashlib.sha256(a[2]).hexdigest()[:16]} ({len(f[1])} scrisori)")
                c.send(f"{t} OK APPEND gata\r\n")
        elif cmd == "SEARCH" and sel:
            a = imap_args(c, rest)
            if len(a) == 2 and a[0].upper() == b"UID":
                # As RFC 3501 6.4.8 / 9: `*` is the largest UID there is, so `n:*` always holds the last message.
                uids = folder_uids(sel)[0]
                wanted = seqset(a[1].decode(), max(uids, default=0))
                found = [i + 1 for i, u in enumerate(uids) if u in wanted]
                c.send(f"* SEARCH{''.join(' ' + str(i) for i in found)}\r\n{t} OK SEARCH gata\r\n")
                log(f"IMAP SEARCH UID {a[1].decode()} in {sel}: {found}")
                continue
            # P6-TUF-110: [CHARSET UTF-8] [UNSEEN | FLAGGED] [TEXT <text>], or ALL alone; the keys must all hold.
            utf8 = len(a) >= 2 and a[0].upper() == b"CHARSET" and a[1].upper() == b"UTF-8"
            if utf8:
                a = a[2:]
            want = None
            if a and a[0].upper() in (b"UNSEEN", b"FLAGGED", b"ALL"):
                want, a = a[0].upper().decode(), a[1:]
            if len(a) == 2 and a[0].upper() == b"TEXT":
                text = a[1].decode("utf-8" if utf8 else "ascii")
            elif not a and want:
                text = ""
            else:
                c.send(f"{t} BAD SEARCH: doar [CHARSET UTF-8] [UNSEEN | FLAGGED] TEXT <text>, sau ALL / UNSEEN / FLAGGED\r\n")
                continue
            box = folder_box(sel)
            with LOCK:
                ok = {"UNSEEN": lambda m: id(m) not in SEEN, "FLAGGED": lambda m: id(m) in FLAGGED}.get(want, lambda m: True)
                found = [i + 1 for i, m in enumerate(box) if ok(m) and text.casefold() in searchable(m)]
            c.send(f"* SEARCH{''.join(' ' + str(i) for i in found)}\r\n{t} OK SEARCH gata\r\n")
            log(f"IMAP SEARCH {want or ''} {text!r} in {sel}: {found}".replace("  ", " "))
        elif cmd == "FETCH" and sel:
            s, _, items = rest.decode().partition(" ")
            box = folder_box(sel)
            nums = sorted({i for part in s.split(",") for i in seqset(part, len(box)) if 1 <= i <= len(box)})
            # P6-TUF-115: the list may ask the Content-Type too (multipart/mixed = with attachments).
            with_type = items.endswith("(DATE FROM SUBJECT CONTENT-TYPE)])")
            items = items.replace(" CONTENT-TYPE)])", ")])")
            fields = (b"date", b"from", b"subject", b"content-type") if with_type else (b"date", b"from", b"subject")
            with_uid = items in ("(UID RFC822.SIZE BODY.PEEK[HEADER.FIELDS (DATE FROM SUBJECT)])", "(UID FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS (DATE FROM SUBJECT)])")
            with_flags = "FLAGS" in items
            if with_uid or items == "(RFC822.SIZE BODY.PEEK[HEADER.FIELDS (DATE FROM SUBJECT)])":
                uids = folder_uids(sel)[0]
                for i in nums:
                    m = box[i - 1]
                    head = m.split(b"\r\n\r\n", 1)[0].split(b"\r\n")
                    keep, on = [], False
                    for h in head:
                        if h[:1] in (b" ", b"\t"):
                            if on:
                                keep.append(h)
                            continue
                        on = h.split(b":")[0].strip().lower() in fields
                        if on:
                            keep.append(h)
                    hb = b"\r\n".join(keep) + b"\r\n\r\n"
                    u = f"UID {uids[i - 1]} " if with_uid else ""
                    names = [f for f, on in (("\\Seen", id(m) in SEEN), ("\\Flagged", id(m) in FLAGGED)) if on]
                    flags = f"FLAGS ({' '.join(names)})" if with_flags else ""
                    late = " " + flags if flags and i % 2 == 0 else ""
                    if flags and not late:
                        u += flags + " "
                    c.send(f"* {i} FETCH ({u}RFC822.SIZE {len(m)} BODY[HEADER.FIELDS (DATE FROM SUBJECT{' CONTENT-TYPE' if with_type else ''})] {{{len(hb)}}}\r\n".encode() + hb + late.encode() + b")\r\n")
                if writable and box:  # P6-520: a server may speak of another message at any time (RFC 3501 7)
                    c.send(f"* {len(box)} FETCH (UID {uids[-1]} FLAGS (\\Seen))\r\n")
                c.send(f"{t} OK FETCH gata\r\n")
                log(f"IMAP FETCH antete {s}")
            elif items == "BODY.PEEK[]":
                for i in nums:
                    m = box[i - 1]
                    c.send(f"* {i} FETCH (BODY[] {{{len(m)}}}\r\n".encode() + m + b")\r\n")
                c.send(f"{t} OK FETCH gata\r\n")
                log(f"IMAP FETCH scrisoarea {s}")
            else:
                c.send(f"{t} BAD FETCH necunoscut: {items}\r\n")
        elif cmd == "CAPABILITY":
            c.send(f"* CAPABILITY IMAP4rev1 IMAP4rev2 MOVE UIDPLUS\r\n{t} OK CAPABILITY gata\r\n")
        elif cmd == "UID" and sel and rest.upper().startswith(b"STORE "):
            # P6-TUF-103: UID STORE <uid> +FLAGS.SILENT (\Seen) / -FLAGS.SILENT (\Seen), one message, after SELECT.
            uid_s, _, how = rest[6:].decode().partition(" ")
            uids = folder_uids(sel)[0]
            if not writable:
                c.send(f"{t} NO [READ-ONLY] dosarul e deschis doar pentru citire (EXAMINE)\r\n")
            elif how not in ("+FLAGS.SILENT (\\Seen)", "-FLAGS.SILENT (\\Seen)", "+FLAGS.SILENT (\\Flagged)", "-FLAGS.SILENT (\\Flagged)"):
                c.send(f"{t} BAD STORE: doar +FLAGS.SILENT / -FLAGS.SILENT (\\Seen) sau (\\Flagged)\r\n")
            elif not uid_s.isdigit() or int(uid_s) not in uids:
                c.send(f"{t} OK nicio scrisoare cu acest UID\r\n")  # as RFC 3501: a set with no message is no error
            else:
                m = folder_box(sel)[uids.index(int(uid_s))]
                star = "Flagged" in how
                kind = FLAGGED if star else SEEN
                with LOCK:
                    (kind.add if how[0] == "+" else kind.discard)(id(m))
                c.send(f"{t} OK STORE gata\r\n")
                what = ("cu stea" if how[0] == "+" else "fara stea") if star else ("citita" if how[0] == "+" else "necitita")
                log(f"IMAP UID STORE {uid_s} in {sel}: {what}")
        elif cmd == "UID" and sel and rest.upper().startswith(b"MOVE "):
            # P6-TUF-102: UID MOVE <uid> <folder> (RFC 6851), one message at a time, only after SELECT.
            uid_s, _, r3 = rest[5:].partition(b" ")
            a = imap_args(c, r3)
            dest = a[0].decode() if a else ""
            d = FOLDERS.get(dest) if dest.upper() != "INBOX" else ("", [])
            if not writable:
                c.send(f"{t} NO [READ-ONLY] dosarul e deschis doar pentru citire (EXAMINE)\r\n")
            elif d is None or d[1] is None or "Noselect" in d[0]:
                c.send(f"{t} NO [TRYCREATE] nu exista dosarul\r\n")
            elif REFUSE and sel.upper() == "INBOX" and uid_s == b"1":
                c.send(f"{t} NO [CANNOT] scrisoarea e pastrata de server\r\n")
            elif not uid_s.isdigit() or not move_out(sel, int(uid_s), dest):
                c.send(f"{t} NO nu exista scrisoarea\r\n")
            else:
                c.send(f"* OK [COPYUID 7 {uid_s.decode()} {folder_uids(dest)[1] - 1}] mutata\r\n{t} OK MOVE gata\r\n")
                log(f"IMAP UID MOVE {uid_s.decode()} din {sel} in {dest} ({len(folder_box(sel))} raman, {len(folder_box(dest))} acolo)")
        elif cmd == "LOGOUT":
            c.send(f"* BYE la revedere\r\n{t} OK LOGOUT gata\r\n")
            return
        elif cmd == "NOOP":
            c.send(f"{t} OK\r\n")
        else:
            c.send(f"{t} BAD comanda necunoscuta sau nepermisa: {cmd}\r\n")


def check_message(data):
    if b"\n" in data.replace(b"\r\n", b""):
        return "LF fara CR"
    if any(len(l) > 998 for l in data.split(b"\r\n")):
        return "rand mai lung de 998"
    m = email.message_from_bytes(data, policy=email.policy.default)
    for h in ("Date", "From", "To", "Subject", "Message-ID", "MIME-Version"):
        if m[h] is None:
            return "lipseste " + h
    if email.utils.parsedate_to_datetime(m["Date"]) is None:
        return "Date gresit"
    for part in m.walk():
        if part.defects:
            return f"defecte MIME: {part.defects}"
    body = m.get_body(("plain",))
    if body is None:
        return "fara text"
    atts = []
    for a in m.iter_attachments():
        d = a.get_payload(decode=True)
        if d is None:
            return "atasament de nedecodat"
        atts.append(f"{a.get_filename()}:{len(d)}:{hashlib.sha256(d).hexdigest()[:16]}")
    log(f"SMTP scrisoare buna: subiect={m['Subject']!s} text={len(body.get_content())} caractere atasamente={atts}")
    return None


def smtp(c):
    c.send("220 proba.cyber.local ESMTP serverul de proba Cyber\r\n")
    auth, mail_from, rcpt = False, None, []
    while True:
        l = c.line().decode("utf-8", "replace")
        u = l.upper()
        if u.startswith("EHLO "):
            c.send("250-proba.cyber.local salut\r\n250-SIZE 10485760\r\n250-8BITMIME\r\n250 AUTH PLAIN\r\n")
        elif u.startswith("AUTH PLAIN "):
            try:
                _, user, pw = base64.b64decode(l[11:].strip(), validate=True).split(b"\0")
                ok = user.decode() == USER and pw.decode() == PASSWORD
            except Exception:
                ok = False
            auth = ok
            log("SMTP AUTH " + ("bun" if ok else "refuzat"))
            c.send("235 2.7.0 autentificat\r\n" if ok else "535 5.7.8 utilizator sau parola gresita\r\n")
        elif u.startswith("MAIL FROM:<"):
            if not auth:
                c.send("530 5.7.0 intai autentificarea\r\n")
                continue
            mail_from, rcpt = l[11:l.index(">")], []
            if mail_from != USER:
                c.send("553 5.7.1 expeditorul trebuie sa fie contul\r\n")
                mail_from = None
                continue
            c.send("250 2.1.0 ok\r\n")
        elif u.startswith("RCPT TO:<") and mail_from:
            rcpt.append(l[9:l.index(">")])
            c.send("250 2.1.5 ok\r\n")
        elif u == "DATA" and mail_from and rcpt:
            c.send("354 trimite; termina cu <CRLF>.<CRLF>\r\n")
            lines = []
            while True:
                x = c.line()
                if x == b".":
                    break
                lines.append(x[1:] if x.startswith(b".") else x)
            data = b"\r\n".join(lines) + b"\r\n"
            err = check_message(data)
            if err:
                log("SMTP scrisoare refuzata: " + err)
                c.send(f"554 5.6.0 scrisoare gresita: {err}\r\n")
            else:
                subject = str(email.message_from_bytes(data, policy=email.policy.default)["Subject"])

                def deliver(data=data, subject=subject):
                    with LOCK:
                        if not subject.startswith("Stearsa"):
                            BOX.append(data)
                            UIDS.append(NEXT_UID[0])
                        NEXT_UID[0] += 1
                    if DELAY:
                        log(f"SMTP livrat in INBOX dupa {DELAY} s")

                # P6-585: `--intarzie N` = the letter reaches INBOX N seconds later, as on a real server.
                if DELAY:
                    threading.Timer(DELAY, deliver).start()
                else:
                    deliver()
                log(f"SMTP primit de la {mail_from} pentru {','.join(rcpt)} ({len(data)} octeti, sha {hashlib.sha256(data).hexdigest()[:16]})")
                c.send(f"250 2.0.0 primit ca {len(BOX)}\r\n")
            mail_from, rcpt = None, []
        elif u == "QUIT":
            c.send("221 2.0.0 la revedere\r\n")
            return
        elif u in ("RSET", "NOOP"):
            mail_from, rcpt = None, []
            c.send("250 ok\r\n")
        else:
            c.send("503 5.5.1 comanda in afara ordinii sau necunoscuta\r\n")


def serve(port, handler):
    ctx = None
    if not PLAIN:
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.minimum_version = ssl.TLSVersion.TLSv1_3
        ctx.load_cert_chain(D + "/ec.pem", D + "/ec.key")
    srv = socket.socket()
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", port))
    srv.listen(8)
    while True:
        s, _ = srv.accept()

        def run(s=s):
            try:
                if ctx:
                    s.settimeout(30)
                    s = ctx.wrap_socket(s, server_side=True)
                handler(Conn(s))
            except Exception as e:
                log(f"legatura inchisa: {type(e).__name__} {e}")
            finally:
                try:
                    s.close()
                except Exception:
                    pass

        threading.Thread(target=run, daemon=True).start()


if __name__ == "__main__":
    threading.Thread(target=serve, args=(18453, imap), daemon=True).start()
    log("IMAP 18453 si SMTP 18454" + (" fara TLS" if PLAIN else " cu TLS 1.3"))
    serve(18454, smtp)
