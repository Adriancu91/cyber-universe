#!/usr/bin/env python3
"""Tests of the health report's TUF half (P6-TUF-47), without network beyond 127.0.0.1.
Run: python3 tools/panou/test_sanatate.py"""
import json, os, shutil, sys, tempfile, threading, unittest, urllib.error, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import panou  # noqa: E402
import sanatate  # noqa: E402

KEY = panou.TEST_KEY


def report(*rows):
    return json.dumps({"forma": sanatate.FORM, "ora": "2026-12-05 18:00", "pornit_s": 20, "versiune": "cyber-universe 0.1.0",
                       "verificari": [{"nume": n, "nivel": l, "detaliu": d} for n, l, d in rows]}).encode()


class Health(unittest.TestCase):
    def test_signature_matches_the_kernel(self):
        # the same vector as kernel/src/main.rs test_health
        self.assertEqual(sanatate.signature(KEY, b"{}"), "ebcc1d377cf324d4bdde7cea273ff5c46dbaf991d311940c11da2d17b0a3e91f")

    def test_take(self):
        d = tempfile.mkdtemp()
        try:
            said = []
            h = sanatate.Health(os.path.join(d, "s.json"), clock=lambda: 500.0)
            h.announce = lambda kind, text: said.append((kind, text))
            good = report(("disc", "bun", "x"), ("retea", "atentie", "fara adresa"))
            self.assertEqual(h.take(KEY, good, "0" * 64)[0], 403)
            for bad in (b"nu e json", json.dumps({"forma": "alta"}).encode(), report(), report(("disc", "groaznic", "?"))):
                self.assertEqual(h.take(KEY, bad, sanatate.signature(KEY, bad))[0], 400, bad)
            code, text = h.take(KEY, good, sanatate.signature(KEY, good))
            self.assertEqual((code, text), (200, "primit: 2 verificari, 0 rele, 1 atentie"))
            self.assertEqual(said, [])
            worse = report(("caderi", "rau", "1 de la pornire; rapoarte: hello (/usb)"), ("ceas", "bun", "ok"))
            self.assertEqual(h.take(KEY, worse, sanatate.signature(KEY, worse))[0], 200)
            self.assertEqual(said, [("sanatate", "Pornirea OS-ului are probleme: caderi: 1 de la pornire; rapoarte: hello (/usb)")])
            snap = h.snapshot()
            self.assertEqual(snap["ultimul"]["verificari"][0]["nume"], "caderi")
            self.assertEqual([x["rele"] for x in snap["istoric"]], [1, 0])  # newest first
            self.assertEqual(snap["istoric"][0]["rele_nume"], ["caderi"])
            again = sanatate.Health(os.path.join(d, "s.json"))  # kept across a restart of the panel
            self.assertEqual(again.snapshot(), snap)
        finally:
            shutil.rmtree(d)

    def test_long_fields_cut(self):
        h = sanatate.Health()
        body = report(("x" * 100, "bun", "y" * 1000))
        self.assertEqual(h.take(KEY, body, sanatate.signature(KEY, body))[0], 200)
        row = h.snapshot()["ultimul"]["verificari"][0]
        self.assertEqual((len(row["nume"]), len(row["detaliu"])), (40, 300))

    def test_endpoint(self):
        p = panou.Panel(panou.Hub(os.path.join(HERE, "test-date")))
        p.health = sanatate.Health()
        r = panou.OsReceiver(KEY, p)
        os_srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"", r, os_only=True))
        pg_srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina"))
        for x in (os_srv, pg_srv):
            threading.Thread(target=x.serve_forever, daemon=True).start()
        body = report(("memorie", "bun", "200 MiB"))

        def post(base, sig):
            req = urllib.request.Request(base + "/os/sanatate", data=body, headers={"X-Cyber-Semnatura": sig})
            try:
                with urllib.request.urlopen(req) as resp:
                    return resp.status
            except urllib.error.HTTPError as e:
                return e.code
        try:
            ob, pb = (f"http://127.0.0.1:{s.server_address[1]}" for s in (os_srv, pg_srv))
            self.assertEqual(post(ob, "f" * 64), 403)
            self.assertEqual(post(pb, sanatate.signature(KEY, body)), 404)  # the page listener never takes it
            self.assertIsNone(p.snapshot()["sanatate"]["ultimul"])
            self.assertEqual(post(ob, sanatate.signature(KEY, body)), 200)
            self.assertEqual(p.snapshot()["sanatate"]["ultimul"]["verificari"], [{"nume": "memorie", "nivel": "bun", "detaliu": "200 MiB"}])
        finally:
            os_srv.shutdown(); pg_srv.shutdown()


if __name__ == "__main__":
    unittest.main(verbosity=1)
