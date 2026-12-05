#!/usr/bin/env python3
"""Tests of the live panel (P6-TUF-01 step 2), without network: the hub files come from test-date/ (made-up data;
the addresses in them are from the documentation ranges 192.0.2.0/24 and a locally administered MAC).
Run: python3 tools/panou/test_panou.py"""
import json, os, shutil, sys, tempfile, threading, time, unittest, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import panou  # noqa: E402

DATA = os.path.join(HERE, "test-date")


def at(stamp):
    return time.mktime(time.strptime(stamp, "%Y-%m-%d %H:%M:%S"))


class Parsers(unittest.TestCase):
    def test_agent(self):
        d = panou.parse_agent(open(os.path.join(DATA, "main/live/os-agent.md"), encoding="utf-8").read())
        self.assertEqual(d["ora_s"], at("2026-12-05 09:10:00"))
        self.assertEqual(d["rezumat"]["Acum"], "ruleaza testul de placa gpu-tur.")
        self.assertEqual(d["abateri"], ["o scriere pe USB a durat 811 ms"])
        self.assertIn("libera 130339 MiB", d["cifre"]["mem"])
        self.assertNotIn("net", d["cifre"])  # the network block is never taken
        self.assertEqual(len(d["jurnal"]), 2)

    def test_agent_nothing_new(self):
        d = panou.parse_agent("# x\n\n## Abateri noi\n- niciuna\n")
        self.assertEqual(d["abateri"], [])
        self.assertNotIn("ora_s", d)

    def test_queue(self):
        d = panou.parse_queue(open(os.path.join(DATA, "main/placa/COADA.md"), encoding="utf-8").read())
        self.assertEqual([r["Lucrarea"] for r in d["coada"]], ["os-600: gpu-tur", "S160"])
        self.assertEqual(len(d["jurnal"]), 5)
        self.assertTrue(d["jurnal"][0].startswith("5 dec 09:00"))

    def test_puls(self):
        d = panou.parse_puls(open(os.path.join(DATA, "os-live/live/s-20261205-0900/puls.json")).read())
        self.assertEqual(d["astept_nr"], 12)
        self.assertEqual(d["ora_s"], at("2026-12-05 09:11:00"))
        with self.assertRaises(ValueError):
            panou.parse_puls('{"forma":"alta"}')

    def test_redact(self):
        t = "IPv4 192.0.2.7 MAC 02:00:00:aa:BB:01 v6 fe80::1:2:3:4 os-600 12:34:56 1.5157"
        r = panou.redact(t)
        for bad in ("192.0.2.7", "02:00:00:aa:BB:01", "fe80::1:2:3:4"):
            self.assertNotIn(bad, r)
        for good in ("os-600", "12:34:56", "1.5157"):  # times and decimals stay
            self.assertIn(good, r)


class PanelState(unittest.TestCase):
    def panel(self, folder=DATA):
        p = panou.Panel(panou.Hub(folder))
        p.poll()
        return p

    def test_snapshot_fresh_and_redacted(self):
        snap = self.panel().snapshot(now=at("2026-12-05 09:12:00"))
        s = snap["surse"]
        self.assertEqual(set(s), {"agent", "placa", "puls", "telefon"})
        self.assertEqual(s["puls"]["date"]["sesiune"], "s-20261205-0900")  # the newest session
        self.assertEqual(s["agent"]["varsta_s"], 120)
        self.assertFalse(s["agent"]["tacut"])
        self.assertFalse(snap["os_tacut"])
        text = json.dumps(snap)
        self.assertNotIn("192.0.2.7", text)
        self.assertNotIn("02:00:00:00:00:01", text)

    def test_silent_after_5_minutes(self):
        snap = self.panel().snapshot(now=at("2026-12-05 09:20:00"))
        self.assertTrue(snap["surse"]["agent"]["tacut"])
        self.assertTrue(snap["surse"]["puls"]["tacut"])
        self.assertTrue(snap["os_tacut"])
        self.assertFalse(snap["surse"]["placa"]["tacut"])  # the centre's queue is never "the OS is silent"
        self.assertFalse(snap["surse"]["placa"]["ora_proprie"])

    def test_broken_and_missing_files(self):
        tmp = tempfile.mkdtemp()
        try:
            shutil.copytree(DATA, tmp, dirs_exist_ok=True)
            with open(os.path.join(tmp, "os-live/live/s-20261205-0900/puls.json"), "w") as f:
                f.write("{nu e json")
            os.remove(os.path.join(tmp, "main/placa/COADA.md"))
            snap = self.panel(tmp).snapshot(now=at("2026-12-05 09:12:00"))
            self.assertIn("eroare", snap["surse"]["puls"])
            self.assertTrue(snap["surse"]["puls"]["eroare"])
            self.assertNotIn("placa", snap["surse"])
            self.assertFalse(snap["surse"]["agent"]["tacut"])  # the rest still works
        finally:
            shutil.rmtree(tmp)


def signed(key, state):
    body = json.dumps(state).encode()
    return body, panou.hmac.new(key, b"cyber-panou-1\n" + body, "sha256").hexdigest()


class OsStates(unittest.TestCase):
    KEY = panou.TEST_KEY

    def test_signature_vector_same_as_kernel(self):
        # The same vector as kernel/src/shell/panou.rs::self_test: both sides sign the same text.
        got = panou.hmac.new(self.KEY, b"cyber-panou-1\n" + b'{"nr":1}', "sha256").hexdigest()
        self.assertEqual(got, "3e527d476f3084b6c44013ffec4a2be46761b212aac35cc1b35bf0c936119311")

    def test_take(self):
        p = panou.Panel(panou.Hub(DATA))
        r = panou.OsReceiver(self.KEY, p)
        st = {"forma": "cyber-panou-1", "nr": 1, "pornit_s": 100, "ora": "x", "jurnal": ["net 192.0.2.7"]}
        body, sig = signed(self.KEY, st)
        self.assertEqual(r.take(body, "0" * 64)[0], 403)
        self.assertEqual(r.take(body, None)[0], 403)
        self.assertEqual(r.take(body, sig)[0], 200)
        self.assertEqual(r.take(body, sig)[0], 409)  # the same number again
        b2, s2 = signed(self.KEY, dict(st, nr=2, pornit_s=105))
        self.assertEqual(r.take(b2, s2)[0], 200)
        b3, s3 = signed(self.KEY, dict(st, nr=1, pornit_s=3))  # the OS restarted: numbers start again
        self.assertEqual(r.take(b3, s3)[0], 200)
        b4, s4 = signed(self.KEY, {"forma": "alta", "nr": 9, "pornit_s": 9})
        self.assertEqual(r.take(b4, s4)[0], 400)
        snap = p.snapshot()
        self.assertFalse(snap["surse"]["os"]["tacut"])
        self.assertFalse(snap["os_tacut"])
        self.assertNotIn("192.0.2.7", json.dumps(snap))
        self.assertEqual(len(r.states), 3)

    def test_accept_limit_then_410(self):
        r = panou.OsReceiver(self.KEY, panou.Panel(panou.Hub(DATA)), accept_limit=2)
        codes = []
        for n in range(1, 5):
            body, sig = signed(self.KEY, {"forma": "cyber-panou-1", "nr": n, "pornit_s": n})
            codes.append(r.take(body, sig)[0])
        self.assertEqual(codes, [200, 200, 410, 410])


class Server(unittest.TestCase):
    def test_http(self):
        p = panou.Panel(panou.Hub(DATA))
        p.poll()
        page = open(os.path.join(HERE, "pagina", "index.html"), "rb").read()
        srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, page))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{srv.server_address[1]}"
        try:
            with urllib.request.urlopen(base + "/") as r:
                self.assertIn(b"Cyber Universe OS", r.read())
                self.assertIn("frame-ancestors 'none'", r.headers["Content-Security-Policy"])
            with urllib.request.urlopen(base + "/stare.json") as r:
                st = json.loads(r.read())
                self.assertEqual(st["forma"], "cyber-panou-pagina-1")
                self.assertIn("agent", st["surse"])
            with self.assertRaises(urllib.error.HTTPError) as e:
                urllib.request.urlopen(base + "/../../etc/passwd")
            self.assertEqual(e.exception.code, 404)
        finally:
            srv.shutdown()

    def test_os_listener_only_takes_states(self):
        p = panou.Panel(panou.Hub(DATA))
        r = panou.OsReceiver(panou.TEST_KEY, p)
        srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina", r, os_only=True))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{srv.server_address[1]}"
        try:
            for path in ("/", "/stare.json", "/evenimente"):  # the home network never sees the page or the state
                with self.assertRaises(urllib.error.HTTPError) as e:
                    urllib.request.urlopen(base + path)
                self.assertEqual(e.exception.code, 404)
            body, sig = signed(panou.TEST_KEY, {"forma": "cyber-panou-1", "nr": 1, "pornit_s": 1})
            req = urllib.request.Request(base + "/os/stare", data=body, headers={"X-Cyber-Semnatura": sig})
            with urllib.request.urlopen(req) as resp:
                self.assertEqual(resp.status, 200)
            self.assertIn("os", p.snapshot()["surse"])
        finally:
            srv.shutdown()

    def test_stream_pushes_os_states(self):
        p = panou.Panel(panou.Hub(DATA))
        srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina"))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        try:
            resp = urllib.request.urlopen(f"http://127.0.0.1:{srv.server_address[1]}/evenimente", timeout=10)
            first = resp.readline()
            self.assertTrue(first.startswith(b"data: "))
            resp.readline()
            p.put_os({"forma": "cyber-panou-1", "nr": 5, "pornit_s": 9})
            second = json.loads(resp.readline()[6:])
            self.assertEqual(second["surse"]["os"]["date"]["nr"], 5)
            resp.close()
        finally:
            srv.shutdown()

    def test_refuses_all_interfaces(self):
        with self.assertRaises(SystemExit):
            panou.main(["--dosar", DATA, "--adresa", "0.0.0.0"])


if __name__ == "__main__":
    unittest.main(verbosity=1)
