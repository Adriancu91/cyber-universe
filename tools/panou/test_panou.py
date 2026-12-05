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

    def test_refuses_all_interfaces(self):
        with self.assertRaises(SystemExit):
            panou.main(["--dosar", DATA, "--adresa", "0.0.0.0"])


if __name__ == "__main__":
    unittest.main(verbosity=1)
