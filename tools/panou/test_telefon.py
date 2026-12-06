#!/usr/bin/env python3
"""P6-TUF-83: phone <-> OS through the panel (telefon.py and its two routes). Run: python3 -m unittest test_telefon"""
import json, os, stat, tempfile, threading, unittest, urllib.error, urllib.parse, urllib.request

import panou, telefon

HERE = os.path.dirname(os.path.abspath(__file__))


class Names(unittest.TestCase):
    def test_clean(self):
        self.assertEqual(telefon.clean_name("poza.jpg"), "poza.jpg")
        self.assertEqual(telefon.clean_name("../../etc/passwd"), "passwd")
        self.assertEqual(telefon.clean_name("C:\\Users\\a\\doc.pdf"), "doc.pdf")
        self.assertEqual(telefon.clean_name("  ..ascuns.txt "), "ascuns.txt")
        self.assertEqual(telefon.clean_name("a\x00b\u202e.txt"), "ab.txt")
        self.assertEqual(telefon.clean_name("Șase țări.png"), "Șase țări.png")
        long = telefon.clean_name("x" * 300 + ".jpeg")
        self.assertTrue(len(long) <= telefon.MAX_NAME and long.endswith(".jpeg"))
        for bad in ("", "..", "/", ".", "   ", None):
            with self.assertRaises(telefon.Refused):
                telefon.clean_name(bad)


class Receive(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.log = []
        self.ph = telefon.Phone(self.d, max_file=1000, max_total=2500, journal=self.log.append)

    def test_only_primite_no_overwrite_no_exec(self):
        old = os.umask(0o000)
        self.addCleanup(os.umask, old)
        self.assertEqual(self.ph.receive("../poza.jpg", b"1" * 10), "poza.jpg")
        self.assertEqual(self.ph.receive("poza.jpg", b"2" * 10), "poza (2).jpg")
        self.assertEqual(self.ph.receive("poza.jpg", b"3" * 10), "poza (3).jpg")
        self.assertEqual(self.ph.receive("fara-punct", b"4"), "fara-punct")
        self.assertEqual(self.ph.receive("fara-punct", b"5"), "fara-punct (2)")
        self.assertEqual(sorted(os.listdir(self.d)), ["primite"])
        inside = sorted(os.listdir(os.path.join(self.d, "primite")))
        self.assertEqual(inside, ["fara-punct", "fara-punct (2)", "poza (2).jpg", "poza (3).jpg", "poza.jpg"])
        with open(os.path.join(self.d, "primite", "poza.jpg"), "rb") as f:
            self.assertEqual(f.read(), b"1" * 10)  # the first one was not overwritten
        for n in inside:
            mode = os.stat(os.path.join(self.d, "primite", n)).st_mode
            self.assertFalse(mode & (stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH), n)
        self.assertEqual(len(self.log), 5)

    def test_limits(self):
        with self.assertRaises(telefon.Refused) as e:
            self.ph.receive("mare.bin", b"x" * 1001)
        self.assertEqual(e.exception.code, 413)
        with self.assertRaises(telefon.Refused):
            self.ph.receive("gol.txt", b"")
        self.ph.receive("a", b"x" * 1000)
        self.ph.receive("b", b"x" * 1000)
        with self.assertRaises(telefon.Refused) as e:
            self.ph.receive("c", b"x" * 600)  # 2600 > 2500 in primite/
        self.assertEqual(e.exception.code, 507)
        self.assertFalse([n for n in os.listdir(os.path.join(self.d, "primite")) if n.startswith(".")])  # no leftovers

    def test_program_is_marked_not_run(self):
        self.ph.receive("instaleaza.sh", b"#!/bin/sh\necho x\n")
        snap = self.ph.snapshot()
        self.assertEqual([(f["nume"], f["program"]) for f in snap["primite"]], [("instaleaza.sh", True)])
        self.assertIn("nu se ruleaza", self.log[-1])

    def test_read_out(self):
        out = os.path.join(self.d, "trimise")
        os.makedirs(out)
        with open(os.path.join(out, "raport.txt"), "wb") as f:
            f.write(b"din OS")
        os.symlink("/etc/passwd", os.path.join(out, "legatura"))
        with open(os.path.join(out, ".ascuns"), "wb") as f:
            f.write(b"x")
        self.assertEqual(self.ph.read_out("raport.txt"), b"din OS")
        for bad in ("legatura", ".ascuns", "../primite/x", "/etc/passwd", "nu-exista"):
            self.assertIsNone(self.ph.read_out(bad), bad)
        self.assertEqual([f["nume"] for f in self.ph.snapshot()["trimise"]], ["raport.txt"])


class Http(unittest.TestCase):
    def test_routes(self):
        d = tempfile.mkdtemp()
        p = panou.Panel(panou.Hub(os.path.join(HERE, "test-date")))
        p.phone = telefon.Phone(d, max_file=100)
        srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina"))
        osrv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"", None, os_only=True))
        for s in (srv, osrv):
            threading.Thread(target=s.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{srv.server_address[1]}"

        def post(name, data, header=True, port=None):
            h = {"X-Cyber-Nume": urllib.parse.quote(name), "Content-Type": "application/octet-stream"}
            if header:
                h["X-Cyber-Panou"] = "1"
            url = (f"http://127.0.0.1:{port}" if port else base) + "/panou/telefon/trimite"
            try:
                with urllib.request.urlopen(urllib.request.Request(url, data=data, headers=h, method="POST")) as r:
                    return r.status, json.loads(r.read())
            except urllib.error.HTTPError as e:
                body = e.read()
                return e.code, (json.loads(body) if body.startswith(b"{") else body)
        try:
            self.assertEqual(post("x.txt", b"a", header=False)[0], 403)  # another site's form cannot send
            code, out = post("Poză 1.jpg", b"jpeg")
            self.assertEqual((code, out["stare"], out["nume"]), (200, "PRIMIT", "Poză 1.jpg"))
            self.assertEqual(post("mare", b"x" * 101)[0], 413)
            self.assertEqual(post("x.txt", b"a", port=osrv.server_address[1])[0], 404)  # never on the OS listener
            with urllib.request.urlopen(base + "/stare.json") as r:
                st = json.loads(r.read())["telefon"]
            self.assertEqual([f["nume"] for f in st["primite"]], ["Poză 1.jpg"])
            os.makedirs(os.path.join(d, "trimise"))
            with open(os.path.join(d, "trimise", "notă.txt"), "wb") as f:
                f.write(b"de la OS")
            with urllib.request.urlopen(base + "/telefon/fisier/" + urllib.parse.quote("notă.txt")) as r:
                self.assertEqual(r.read(), b"de la OS")
                self.assertEqual(r.headers["Content-Type"], "application/octet-stream")
                self.assertTrue(r.headers["Content-Disposition"].startswith("attachment;"))
                self.assertIn(urllib.parse.quote("notă.txt"), r.headers["Content-Disposition"])
            for bad in ("..%2Fprimite%2FPoz%C4%83%201.jpg", "%2Fetc%2Fpasswd", "nimic"):
                with self.assertRaises(urllib.error.HTTPError) as e:
                    urllib.request.urlopen(base + "/telefon/fisier/" + bad)
                self.assertEqual(e.exception.code, 404, bad)
            p.phone = None
            self.assertEqual(post("x.txt", b"a")[0], 503)  # without the sync nothing would reach the OS
        finally:
            for s in (srv, osrv):
                s.shutdown(); s.server_close()


if __name__ == "__main__":
    unittest.main()
