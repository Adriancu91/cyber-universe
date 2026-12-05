#!/usr/bin/env python3
"""Tests of the backups' TUF half (P6-TUF-41 step 3): tools/panou/copii.py and its endpoints in panou.py."""
import datetime, hashlib, io, json, os, shutil, sys, tarfile, tempfile, threading, unittest, urllib.error, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import copii  # noqa: E402
import panou  # noqa: E402

KEY = copii.TEST_KEY


def make_tar(files, toc_ok=True, gata=True, extra_first=None):
    """A plain copy as the OS makes it: CUPRINS.txt, the files, GATA.txt."""
    body = "# cyber-copii-1 cuprins\n# copie: test\n"
    for rel, data in files:
        body += f"{hashlib.sha256(data).hexdigest()} {len(data)} {rel}\n"
    body += f"# suma: {hashlib.sha256(body.encode()).hexdigest() if toc_ok else '0' * 64}\n"
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w", format=tarfile.USTAR_FORMAT) as t:
        def add(n, d):
            i = tarfile.TarInfo(n)
            i.size = len(d)
            t.addfile(i, io.BytesIO(d))
        if extra_first:
            add(*extra_first)
        add("CUPRINS.txt", body.encode())
        for rel, data in files:
            add(rel, data)
        if gata:
            add("GATA.txt", b"gata")
    return out.getvalue()


FILES = [("documente/a.txt", b"varianta buna"), ("documente/nume cu spatii ăîș.txt", "ăîșțâ".encode()),
         ("documente/mare.bin", os.urandom(700 * 1024)), ("config/settings.toml", b"fus_orar = \"+2\"\n")]


class Format(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.d)

    def put(self, name, data):
        p = os.path.join(self.d, name)
        with open(p, "wb") as f:
            f.write(data)
        return p

    def test_good_copy(self):
        p = self.put("c.cc", copii.seal_copy(KEY, make_tar(FILES)))
        self.assertEqual(copii.check_copy(p, KEY), {"fisiere": 4, "octeti": sum(len(d) for _, d in FILES)})
        self.assertFalse([n for n in os.listdir(self.d) if n.endswith(".tar")], "a ramas tar-ul temporar")

    def test_refused(self):
        good = copii.seal_copy(KEY, make_tar(FILES))
        cases = {
            "cheie gresita": (good, b"alta" * 10),
            "octet schimbat": (good[:5000] + bytes([good[5000] ^ 1]) + good[5001:], KEY),
            "taiata": (good[:-100], KEY),
            "fara GATA": (copii.seal_copy(KEY, make_tar(FILES, gata=False)), KEY),
            "cuprins gresit": (copii.seal_copy(KEY, make_tar(FILES, toc_ok=False)), KEY),
            "seiful": (copii.seal_copy(KEY, make_tar(FILES + [("seif.cus", b"x")])), KEY),
            "cheie": (copii.seal_copy(KEY, make_tar(FILES + [("hub/sinc.cheie", b"x")])), KEY),
            "firmware": (copii.seal_copy(KEY, make_tar(FILES + [("documente/firmware/nv.bin", b"x")])), KEY),
            "primul altul": (copii.seal_copy(KEY, make_tar(FILES, extra_first=("x.txt", b"x"))), KEY),
        }
        for why, (data, key) in cases.items():
            with self.assertRaises(ValueError, msg=why):
                copii.check_copy(self.put("c.cc", data), key)

    def test_same_as_kernel_header(self):
        # The header the kernel writes: CYBCOPI1, version 1, piece 256 KiB, 16 random bytes.
        data = copii.seal_copy(KEY, b"x" * 10, salt=bytes(16))
        self.assertEqual(data[:32], b"CYBCOPI1" + bytes([0, 0, 0, 1, 0, 4, 0, 0]) + bytes(16))
        self.assertEqual(len(data), 32 + 10 + 16)

    def test_rotation_matches_kernel(self):
        # The case of kernel/src/main.rs test_copies (5 Dec 2026, a Saturday).
        names = ["copie-20261020-100000.cc", "copie-20261105-100000.cc", "copie-20261106-100000.cc", "copie-20261112-100000.cc",
                 "copie-20261125-100000.cc", "copie-20261130-090000.cc", "copie-20261130-100000.cc", "copie-20261201-100000.cc",
                 "copie-20261202-100000.cc", "copie-20261203-100000.cc", "copie-20261203-110000.cc", "copie-20261204-100000.cc",
                 "copie-20261205-100000.cc", "copie-20261205-110000.cc"]
        gone = copii.to_drop(names, 7, 4, datetime.date(2026, 12, 5).toordinal())
        self.assertEqual(gone, ["copie-20261020-100000.cc", "copie-20261105-100000.cc", "copie-20261130-090000.cc", "copie-20261130-100000.cc"])

    def test_black_list(self):
        for bad in ("seif.cus", "documente/firmware/x", "a/claude.cheie.vechi", "github.token", "cyber.rw", "hub/X.CHEIE"):
            self.assertTrue(copii.excluded(bad), bad)
        self.assertFalse(copii.excluded("documente/firmware-notite.txt"))


class Upload(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.now = [datetime.datetime(2026, 12, 5, 12).timestamp()]
        self.p = panou.Panel(panou.Hub(os.path.join(HERE, "test-date")))
        self.p.copies = copii.Copies(KEY, self.d, keep=2, clock=lambda: self.now[0])
        self.notes = []
        self.p.copies.announce = lambda k, t: self.notes.append(t)
        self.srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(self.p, b"", None, os_only=True))
        threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        self.base = f"http://127.0.0.1:{self.srv.server_address[1]}"
        self.tk = copii.transport_key(KEY)

    def tearDown(self):
        self.srv.shutdown()
        shutil.rmtree(self.d)

    def post(self, path, body, headers):
        req = urllib.request.Request(self.base + path, data=body, headers=headers)
        try:
            with urllib.request.urlopen(req) as r:
                return r.status, r.read().decode()
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode()

    def send(self, name, data, sig_key=None, sum_=None):
        tk = sig_key or self.tk
        for pos in range(0, len(data), copii.UPLOAD_PIECE):
            part = data[pos:pos + copii.UPLOAD_PIECE]
            code, text = self.post("/os/copii/bucata", part, {"X-Cyber-Copie": name, "X-Cyber-Pozitie": str(pos), "X-Cyber-Total": str(len(data)),
                                                              "X-Cyber-Semnatura": copii.piece_signature(tk, name, pos, len(data), part)})
            if code != 200:
                return code, text
        body = json.dumps({"nume": name, "total": len(data), "sha256": sum_ or hashlib.sha256(data).hexdigest()}).encode()
        return self.post("/os/copii/gata", body, {"X-Cyber-Semnatura": copii.done_signature(tk, body)})

    def test_good_copies_and_rotation(self):
        data = copii.seal_copy(KEY, make_tar(FILES + [("documente/mai.bin", os.urandom(1500 * 1024))]))
        self.assertGreater(len(data), copii.UPLOAD_PIECE)  # more than one piece
        code, text = self.send("copie-20261205-100000.cc", data)
        self.assertEqual((code, text.split()[0]), (200, hashlib.sha256(data).hexdigest()))
        snap = self.p.snapshot()["copii"]
        self.assertEqual(snap["copii"][0]["nume"], "copie-20261205-100000.cc")
        self.assertEqual(snap["copii"][0]["fisiere"], 5)
        for t in ("110000", "120000"):
            self.assertEqual(self.send(f"copie-20261205-{t}.cc", copii.seal_copy(KEY, make_tar(FILES)))[0], 200)
        self.assertEqual(self.p.copies.names(), ["copie-20261205-110000.cc", "copie-20261205-120000.cc"])
        self.assertTrue(os.listdir(os.path.join(self.d, ".cos")), "cea mai veche nu e in cos")

    def test_refusals(self):
        good = copii.seal_copy(KEY, make_tar(FILES))
        self.assertEqual(self.send("copie-20261205-100000.cc", good, sig_key=b"x" * 32)[0], 403)
        self.assertEqual(self.send("../copie.cc", good)[0], 400)
        self.assertEqual(self.send("copie-20261205-100000.cc", good, sum_="0" * 64)[0], 422)
        code, text = self.send("copie-20261205-100001.cc", copii.seal_copy(KEY, make_tar(FILES + [("seif.cus", b"s")])))
        self.assertEqual(code, 422)
        self.assertIn("nu are ce cauta pe TUF", text)
        self.assertTrue(self.notes, "refuzul nu a ajuns in notificari")
        self.assertEqual(self.p.copies.names(), [])
        self.assertFalse([n for n in os.listdir(self.d) if n.endswith(".nou")], "a ramas o copie pe jumatate")
        # pieces out of order
        part = good[:100]
        code, _ = self.post("/os/copii/bucata", part, {"X-Cyber-Copie": "copie-20261205-100002.cc", "X-Cyber-Pozitie": "500",
                                                       "X-Cyber-Total": str(len(good)),
                                                       "X-Cyber-Semnatura": copii.piece_signature(self.tk, "copie-20261205-100002.cc", 500, len(good), part)})
        self.assertEqual(code, 409)

    def test_weekly_probe(self):
        self.assertIsNone(self.p.copies.probe())  # no copies yet
        self.send("copie-20261205-100000.cc", copii.seal_copy(KEY, make_tar(FILES)))
        r = self.p.copies.probe()
        self.assertTrue(r["bun"], r)
        self.assertIsNone(self.p.copies.probe(), "a doua proba in aceeasi saptamana")
        # a byte changed on TUF's disk: the next week's probe fails and is announced
        path = os.path.join(self.d, "copie-20261205-100000.cc")
        with open(path, "r+b") as f:
            f.seek(100)
            b = f.read(1)
            f.seek(100)
            f.write(bytes([b[0] ^ 1]))
        self.now[0] += copii.PROBE_S + 1
        r = self.p.copies.probe()
        self.assertFalse(r["bun"])
        self.assertTrue(any("PICAT" in n for n in self.notes))
        self.assertEqual(self.p.snapshot()["copii"]["proba"]["bun"], False)

    def test_page_listener_does_not_take_copies(self):
        srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(self.p, b"pagina"))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        try:
            req = urllib.request.Request(f"http://127.0.0.1:{srv.server_address[1]}/os/copii/gata", data=b"{}", headers={})
            with self.assertRaises(urllib.error.HTTPError):
                urllib.request.urlopen(req)
        finally:
            srv.shutdown()


if __name__ == "__main__":
    unittest.main(verbosity=1)
