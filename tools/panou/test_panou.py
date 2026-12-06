#!/usr/bin/env python3
"""Tests of the live panel (P6-TUF-01 step 2), without network: the hub files come from test-date/ (made-up data;
the addresses in them are from the documentation ranges 192.0.2.0/24 and a locally administered MAC).
Run: python3 tools/panou/test_panou.py"""
import json, os, re, shutil, sys, tempfile, threading, time, unittest, urllib.request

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
        d = panou.parse_queue(open(os.path.join(DATA, "main/placa/COADA.md"), encoding="utf-8").read(),
                              now=at("2026-12-05 09:00:00"))
        self.assertEqual([r["Lucrarea"] for r in d["coada"]], ["os-600: gpu-tur", "S160"])
        self.assertEqual(len(d["jurnal"]), 3)  # the old journal, kept small
        # The centre's lines are at the END of the file: newest first here.
        self.assertEqual([r["cand"] for r in d["randuri"]], ["08:40, 5 dec", "08:00, 5 dec", "07:10, 5 dec"])
        self.assertEqual(d["randuri"][0]["ora_s"], at("2026-12-05 08:40:00"))
        self.assertEqual(d["randuri"][0]["cine"], "centru")
        self.assertEqual(d["record"], {"simboluri_s": "42 948", "procent": "109,8"})  # the newest record

    def test_centre_lines_kept(self):
        md = "".join(f"- 0{i}:00, 5 dec (centru): randul {i}\n" for i in range(10))
        d = panou.parse_queue(md, now=at("2026-12-05 12:00:00"))
        self.assertEqual(len(d["randuri"]), panou.CENTRE_KEPT)
        self.assertEqual(d["randuri"][0]["text"], "randul 9")
        # A line from December read in January belongs to last year.
        d = panou.parse_queue("- 23:00, 31 dec (centru): x\n", now=at("2027-01-01 01:00:00"))
        self.assertEqual(d["randuri"][0]["ora_s"], at("2026-12-31 23:00:00"))

    def test_cycle(self):
        name = "ciclu-auto-20261205-0820.txt"
        d = panou.parse_cycle(name, open(os.path.join(DATA, "main/rezultate/os-automat/2026-12-05", name)).read())
        self.assertEqual(d["sfarsit_s"], at("2026-12-05 08:20:00"))  # the name = the end of the row
        self.assertEqual(d["inceput_s"], at("2026-12-05 08:00:00"))
        self.assertEqual(d["in_lucru"], "test-placa --i9 c135 --pas-q8")
        self.assertTrue(d["rezultat"].startswith("REZULTAT"))
        self.assertEqual(len(d["viteza"]), 1)
        cut = panou.parse_cycle("ciclu-auto-20261205-0900.txt", "in lucru: x\n")
        self.assertIsNone(cut["sfarsit_s"])  # no end line: stopped before the end
        self.assertEqual(d["unelte"], {})

    def test_cycle_hardware_tools(self):
        # P6-TUF-70: the `test-unelte` rows (P6-TUF-69) of a board test on real hardware.
        text = ("in lucru: test-unelte\nunelte: files: OK fereastra in 420 ms, 37 culori\n"
                "unelte: pdf: PICA nu apare fereastra in 5 s\nunelte: 41 din 44 pornesc; pica: pdf\n-- gata in 1000 ms\n")
        d = panou.parse_cycle("ciclu-auto-20261205-0905.txt", text)
        self.assertEqual(d["unelte"], {"files": {"ok": True, "text": "fereastra in 420 ms, 37 culori"},
                                       "pdf": {"ok": False, "text": "nu apare fereastra in 5 s"}})
        self.assertEqual(d["in_lucru"], "test-unelte")

    def test_kronos_queue(self):
        d = panou.parse_kronos_queue(open(os.path.join(DATA, "kronos/plan/coada.md"), encoding="utf-8").read())
        self.assertEqual([t["id"] for t in d["in_lucru"]], ["S160"])
        self.assertEqual([t["id"] for t in d["ultimele"]], ["S161", "S160", "S159"])
        self.assertEqual(d["ultimele"][0]["stare"], "aprobat (supraveghetor)")

    def test_kronos(self):
        d = panou.parse_kronos(open(os.path.join(DATA, "main/stare/kronos.md"), encoding="utf-8").read())
        self.assertEqual(d["ora_s"], at("2026-12-05 08:15:00"))
        self.assertEqual(d["acum"], ["Rețeta: R ≈ 1,43.", "S159 gata."])
        self.assertEqual(d["urmeaza"], ["S160 noaptea, pe placă."])

    def test_puls(self):
        d = panou.parse_puls(open(os.path.join(DATA, "os-live/live/s-20261205-0900/puls.json")).read())
        self.assertEqual(d["astept_nr"], 12)
        self.assertEqual(d["ora_s"], at("2026-12-05 09:11:00"))
        with self.assertRaises(ValueError):
            panou.parse_puls('{"forma":"alta"}')
        self.assertNotIn("profil", d)

    def test_puls_profile(self):
        base = '{"forma":"cyber-live-1","ora":"2026-12-05 09:11:00",'
        d = panou.parse_puls(base + '"profil":{"nume":" Ana Maria ","culoare":"verde"}}')
        self.assertEqual(d["profil"], {"nume": "Ana Maria", "culoare": "verde"})
        d = panou.parse_puls(base + '"profil":{"nume":"' + "x" * 50 + '","culoare":"<script>"}}')
        self.assertEqual(d["profil"], {"nume": "x" * 32, "culoare": "albastru"})
        for bad in ('null', '{"nume":""}', '"Ana"', '{"culoare":"verde"}'):
            self.assertNotIn("profil", panou.parse_puls(base + '"profil":' + bad + '}'))

    def test_redact(self):
        t = "IPv4 192.0.2.7 MAC 02:00:00:aa:BB:01 v6 fe80::1:2:3:4 os-600 12:34:56 1.5157"
        r = panou.redact(t)
        for bad in ("192.0.2.7", "02:00:00:aa:BB:01", "fe80::1:2:3:4"):
            self.assertNotIn(bad, r)
        for good in ("os-600", "12:34:56", "1.5157"):  # times and decimals stay
            self.assertIn(good, r)


class Record(unittest.TestCase):
    def test_parse_and_broken(self):
        r = panou.parse_record('{"simboluri_s": 1234567, "procent_windows": 99, "versiune": "os-1"}')
        self.assertEqual((r["simboluri_s"], r["procent"]), ("1 234 567", "99,0"))
        self.assertNotIn("optiune", r)
        with self.assertRaises(Exception):
            panou.parse_record("{nu e json")


class PanelState(unittest.TestCase):
    def panel(self, folder=DATA, now=None):
        p = panou.Panel(panou.Hub(folder))
        p.poll(now=now or at("2026-12-05 09:12:00"))
        return p

    def test_snapshot_fresh_and_redacted(self):
        snap = self.panel().snapshot(now=at("2026-12-05 09:12:00"))
        s = snap["surse"]
        self.assertEqual(set(s), {"agent", "placa", "record", "puls", "telefon", "kronos", "kronos_coada", "rezultate", "viteze"})
        # 13:35: the official record comes from placa/record.json, not from the centre's lines.
        r = s["record"]["date"]
        self.assertEqual((r["simboluri_s"], r["procent"], r["versiune"]), ("43 720", "111,8", "os-595"))
        self.assertEqual((r["optiune"]["simboluri_s"], r["optiune"]["procent"]), ("44 049", "112,6"))
        self.assertEqual(s["rezultate"]["date"]["gpu_jurnal"], "gpu-jurnal-10.txt")  # by number, not by name
        self.assertEqual(s["rezultate"]["date"]["ultimul"]["nume"], "ciclu-auto-20261205-0840.txt")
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

    def test_agent_from_os_live_first(self):
        # P6-389: the agent writes every tour on os/live; main only every ~30 min. The os/live page wins; without it, main.
        tmp = tempfile.mkdtemp()
        try:
            shutil.copytree(DATA, tmp, dirs_exist_ok=True)
            main = open(os.path.join(tmp, "main/live/os-agent.md"), encoding="utf-8").read()
            os.makedirs(os.path.join(tmp, "os-live/live"), exist_ok=True)
            with open(os.path.join(tmp, "os-live/live/os-agent.md"), "w", encoding="utf-8") as f:
                f.write(main.replace("tura ", "tura 9", 1))
            p = self.panel(tmp)
            self.assertNotEqual(p.src["agent"]["date"], panou.parse_agent(main))
            self.assertEqual(p.src["agent"]["date"], panou.parse_agent(main.replace("tura ", "tura 9", 1)))
            os.remove(os.path.join(tmp, "os-live/live/os-agent.md"))
            p = self.panel(tmp)
            self.assertEqual(p.src["agent"]["date"], panou.parse_agent(main))
        finally:
            shutil.rmtree(tmp)


def signed(key, state):
    body = json.dumps(state).encode()
    return body, panou.hmac.new(key, b"cyber-panou-1\n" + body, "sha256").hexdigest()


class Band(unittest.TestCase):
    def src(self, lines, reports=(), os_at=None):
        q = panou.parse_queue("".join(l + "\n" for l in lines), now=at("2026-12-05 12:00:00"))
        src = {"placa": {"date": q}, "rezultate": {"date": {"inceputuri_s": [at(r) for r in reports]}}}
        if os_at:
            src["agent"] = {"ora_s": at(os_at)}
        return src

    def test_os_test_rows(self):
        lines = ["- 08:00, 5 dec (centru): os-600 pe stick; pornit cu porneste-test.txt"]
        b = panou.board_band(self.src(lines, ["2026-12-05 08:20:00"]), at("2026-12-05 08:30:00"))
        self.assertEqual((b["stare"], b["ce"][:25]), (panou.BAND_TEST, "os-600 · rândul 2 din 3 ("))
        self.assertIn("08:00, 5 dec", b["din"])
        done = self.src(lines, ["2026-12-05 08:20:00", "2026-12-05 08:40:00", "2026-12-05 09:00:00"])
        self.assertNotEqual(panou.board_band(done, at("2026-12-05 09:05:00"))["stare"], panou.BAND_TEST)
        self.assertEqual(panou.board_band(self.src(lines), at("2026-12-05 11:30:00"))["stare"], panou.BAND_FREE)  # > 3 h

    def test_quiet_while_a_row_boots(self):
        lines = ["- 08:00, 5 dec (centru): os-600 pe stick; pornit cu porneste-test.txt"]
        b = panou.board_band(self.src(lines, ["2026-12-05 08:20:00"]), at("2026-12-05 08:30:00"))
        self.assertEqual(b["rand_de_la_s"], at("2026-12-05 08:20:00"))  # row 2 started with row 1's report

        def pill(now, reports=()):
            p = panou.Panel(panou.Hub(DATA))
            p.src = self.src(lines, reports)
            return p.snapshot(at(now))["os_porneste"]
        self.assertTrue(pill("2026-12-05 08:10:00"))  # 10 min after the start line: yellow
        self.assertFalse(pill("2026-12-05 08:20:00"))  # 20 min of silence: red
        self.assertTrue(pill("2026-12-05 08:25:00", ["2026-12-05 08:20:00"]))  # a new row: yellow again

    def test_kronos_on_board(self):
        lines = ["- 19:00, 5 dec (centru): S160 Kronos pe placă (1–4 rulări)"]
        b = panou.board_band(self.src(lines), at("2026-12-05 19:30:00"))
        self.assertEqual((b["stare"], b["ce"]), (panou.BAND_KRONOS, "S160"))
        gata = ["- 19:00, 5 dec (centru): S160 gata pe placă, liber"]
        self.assertEqual(panou.board_band(self.src(gata), at("2026-12-05 19:30:00"))["stare"], panou.BAND_FREE)

    def test_kronos_live_file(self):
        """S162: the executor's live/kronos.json, fresh with ANTRENARE = Windows with Kronos; old or LIBER = not."""
        live = panou.parse_kronos_live(json.dumps({"sarcina": "S160", "rulare": "r2", "stare": "ANTRENARE", "minut": 12,
                                                   "minute_total": 60, "pas": 340, "actualizat": "2026-12-05T19:30:00"}))
        src = self.src([])
        src["kronos_live"] = {"date": live}
        b = panou.board_band(src, at("2026-12-05 19:32:00"))
        self.assertEqual((b["stare"], b["ce"]), (panou.BAND_KRONOS, "S160 · r2 · minutul 12 din 60 · pasul 340"))
        self.assertIn("live/kronos.json", b["din"])
        self.assertEqual(panou.board_band(src, at("2026-12-05 19:40:00"))["stare"], panou.BAND_FREE)  # 10 min old
        src["kronos_live"]["date"] = dict(live, stare="LIBER")
        self.assertEqual(panou.board_band(src, at("2026-12-05 19:32:00"))["stare"], panou.BAND_FREE)

    def test_qemu_never_makes_the_band(self):
        """Centre 5 Dec 18:53: the OS in QEMU on the TUF sending is not the workstation's OS."""
        src = self.src([])
        src[panou.QEMU_SOURCE] = {"ora_s": at("2026-12-05 09:00:00")}
        self.assertEqual(panou.board_band(src, at("2026-12-05 09:01:00"))["stare"], panou.BAND_FREE)
        p = panou.Panel(panou.Hub(DATA))
        p.put_os({"forma": "cyber-panou-1", "nr": 1}, "qemu")
        snap = p.snapshot()
        self.assertIn(panou.QEMU_SOURCE, snap["surse"])
        self.assertNotIn("os", snap["surse"])
        self.assertTrue(snap["os_tacut"])  # the workstation's pill stays as it was
        self.assertEqual(snap["banda"]["stare"], panou.BAND_FREE)
        p.put_os({"forma": "cyber-panou-1", "nr": 2})  # from the home network = the workstation
        snap = p.snapshot()
        self.assertFalse(snap["os_tacut"])
        self.assertEqual(snap["banda"]["stare"], panou.BAND_OS)

    def test_os_on_and_free(self):
        self.assertEqual(panou.board_band(self.src([], os_at="2026-12-05 09:00:00"), at("2026-12-05 09:02:00"))["stare"], panou.BAND_OS)
        self.assertEqual(panou.board_band(self.src([], os_at="2026-12-05 09:00:00"), at("2026-12-05 09:30:00"))["stare"], panou.BAND_FREE)


ROOT = os.path.dirname(os.path.dirname(HERE))


class Catalog(unittest.TestCase):
    cat = json.load(open(os.path.join(HERE, "catalog.json"), encoding="utf-8"))

    def test_every_help_command_is_in_the_catalog(self):
        shell = open(os.path.join(ROOT, "kernel/src/shell/mod.rs"), encoding="utf-8").read()
        body = shell[shell.index("fn help("):]
        body = body[:body.index("\n}\n")]
        names = set(re.findall(r'out!\("  ([a-z][a-z0-9-]*)', body))
        have = {c["cmd"].split()[0] for c in self.cat["comenzi"]}
        self.assertFalse(names - have, f"comenzi din help lipsa din catalog: {sorted(names - have)}")

    def test_green_ones_are_on_the_allow_list(self):
        src = open(os.path.join(ROOT, "kernel/src/shell/auto.rs"), encoding="utf-8").read()
        allowed = src[src.index("pub fn allowed"):]
        allowed = allowed[:allowed.index("\n}\n")]
        for c in self.cat["comenzi"]:
            if c["nivel"] == "verde":
                words = c["cmd"].split()
                # The sub-command matters only where the allow-list looks at it.
                check = words[:2] if words[0] in ("gpu", "run", "wifi", "panou") else words[:1]
                for w in check:
                    self.assertTrue(f'"{w}"' in allowed, f"{c['cmd']}: `{w}` nu e pe lista alba")

    def test_fields(self):
        for c in self.cat["comenzi"]:
            self.assertIn(c["nivel"], ("verde", "galben", "rosu"), c)
            self.assertIn(c["categorie"], self.cat["categorii_comenzi"], c)
        for a in self.cat["aplicatii"]:
            self.assertIn(a["stare"], ("gata", "in lucru", "planuit"), a)
            self.assertIn(a["categorie"], self.cat["categorii_aplicatii"], a)
        # Everything that writes to the board is red.
        for c in self.cat["comenzi"]:
            if any(k in c["cmd"] for k in ("--scrie", "lant", "recupereaza", "--trezire", "test-placa", "reboot")):
                self.assertEqual(c["nivel"], "rosu", c)

    def test_page_has_the_seven_tabs(self):
        page = open(os.path.join(HERE, "pagina", "index.html"), encoding="utf-8").read()
        for t in ("acum", "placa", "kronos", "os", "aplicatii", "jurnale", "sinc"):
            self.assertIn(f'data-fila="{t}"', page)
        self.assertNotIn("innerHTML", page)
        self.assertIn("export.txt?ce=toate", page)  # P6-TUF-58
        self.assertIn("export.txt?ce=notificari", page)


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

    def test_tools_report(self):
        # P6-TUF-67: /unelte.json serves the weekly report; 404 before the first one; never on the OS port.
        p = panou.Panel(panou.Hub(DATA))
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "unelte.json")
            srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina", tools_path=path))
            osrv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"", None, os_only=True, tools_path=path))
            for s in (srv, osrv):
                threading.Thread(target=s.serve_forever, daemon=True).start()
            base = f"http://127.0.0.1:{srv.server_address[1]}"
            try:
                with self.assertRaises(urllib.error.HTTPError) as e:
                    urllib.request.urlopen(base + "/unelte.json")
                self.assertEqual(e.exception.code, 404)
                with open(path, "w", encoding="utf-8") as f:
                    json.dump({"forma": "cyber-unelte-1", "randuri": []}, f)
                with urllib.request.urlopen(base + "/unelte.json") as r:
                    self.assertEqual(json.loads(r.read())["forma"], "cyber-unelte-1")
                with self.assertRaises(urllib.error.HTTPError) as e:
                    urllib.request.urlopen(f"http://127.0.0.1:{osrv.server_address[1]}/unelte.json")
                self.assertEqual(e.exception.code, 404)
            finally:
                srv.shutdown(); osrv.shutdown()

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
            # From 127.0.0.1 = the OS in QEMU on the TUF: its own source, not the workstation's (centre 5 Dec 18:53).
            self.assertIn(panou.QEMU_SOURCE, p.snapshot()["surse"])
            self.assertNotIn("os", p.snapshot()["surse"])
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


class Buttons(unittest.TestCase):
    """P6-TUF-03: the commands' queue and the endpoints."""

    def setUp(self):
        self.now = [1000.0]
        self.tmp = tempfile.mkdtemp()
        catalog = json.load(open(os.path.join(HERE, "catalog.json"), encoding="utf-8"))
        self.c = panou.Commands(panou.TEST_COMMAND_KEY, catalog, os.path.join(self.tmp, "j.txt"), clock=lambda: self.now[0])

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def test_levels_from_catalog(self):
        self.assertEqual(self.c.level("mem"), "verde")
        self.assertEqual(self.c.level("gpu tur"), "verde")
        self.assertEqual(self.c.level("gpu tur --trezire"), "rosu")  # the longest command wins
        self.assertEqual(self.c.level("ping cyber.local"), "galben")
        self.assertIsNone(self.c.level("rm -rf"))

    def test_green_signed_like_the_kernel(self):
        code, item = self.c.submit("mem")
        self.assertEqual((code, item["stare"]), (200, "in coada"))
        raw = json.loads(self.c.for_os(7, None, "QEMU"))
        self.assertEqual((raw["nr"], raw["sesiune"], raw["fel"], raw["text"]), (7, "panou", "comanda", "mem"))
        canon = "cyber-live-1\npanou\n7\ncomanda\nmem".encode()
        self.assertEqual(raw["semnatura"], panou.hmac.new(panou.TEST_COMMAND_KEY, canon, "sha256").hexdigest())
        self.assertIsNone(self.c.for_os(8, None, "QEMU"))  # sent once
        self.assertEqual(self.c.answer({"nr": 7, "stare": "ok", "cod": 0, "durata_ms": 3, "iesire": "libera 1 MiB"}), (200, "primit"))
        self.assertEqual(self.c.snapshot()["lista"][0]["stare"], "gata")

    def test_red_and_unknown_refused_here(self):
        for text in ("reboot", "gpu i6 --scrie", "rm -rf /"):
            code, item = self.c.submit(text)
            self.assertEqual((code, item["stare"]), (403, "REFUZAT"))
        self.assertIsNone(self.c.for_os(1, None, "QEMU"))

    def test_yellow_waits_for_yes(self):
        code, item = self.c.submit("ping cyber.local")
        self.assertEqual(item["stare"], "asteapta Da")
        self.assertIsNone(self.c.for_os(1, None, "QEMU"))  # nothing before "Da"
        self.assertEqual(self.c.confirm("altceva", True)[0], 410)
        self.assertEqual(self.c.confirm(item["jeton"], True)[1]["stare"], "in coada")
        self.assertEqual(self.c.confirm(item["jeton"], True)[0], 410)  # the token is used once
        self.assertEqual(json.loads(self.c.for_os(1, None, "QEMU"))["text"], "ping cyber.local")

    def test_yellow_v2_only(self):
        for ok in ("ora", "ora pool.ntp.org", "tastatura ro", "ping cyber.local", "host x", "lucrare opreste a", "hub opreste", "trimite"):
            self.assertTrue(panou.yellow_v2(ok), ok)
        for bad in ("run demo", "desktop", "exit", "tastatura de", "lucrare a", "hub ruleaza", "fetch x"):
            self.assertFalse(panou.yellow_v2(bad), bad)
        code, item = self.c.submit("desktop")
        self.assertEqual((code, item["stare"]), (403, "REFUZAT"))
        self.assertIn("neaprobat", item["motiv"])

    def test_page_has_the_same_yellow_list(self):
        page = open(os.path.join(HERE, "pagina", "index.html"), encoding="utf-8").read()
        js = re.search(r"const YELLOW_V2 = (\[.*?\]);", page).group(1)
        self.assertEqual(json.loads(js), list(panou.YELLOW_V2_ROWS))

    def test_yellow_token_expires(self):
        _, item = self.c.submit("ping cyber.local")
        self.now[0] += 61
        self.assertEqual(self.c.confirm(item["jeton"], True)[0], 410)
        self.assertEqual(self.c.snapshot()["lista"][0]["stare"], "anulat")

    def test_busy_os_takes_nothing(self):
        self.c.submit("mem")
        self.assertIsNone(self.c.for_os(1, "placa e ocupata", "workstation"))
        self.assertEqual(self.c.snapshot()["lista"][0]["stare"], "ocupat")

    def test_no_answer(self):
        self.c.submit("mem")
        self.now[0] += 61
        self.assertEqual(self.c.snapshot()["lista"][0]["stare"], "fara raspuns")

    def test_kronos_line(self):
        self.c.submit('salut "Kronos"', fel="kronos")
        raw = json.loads(self.c.for_os(1, None, "QEMU"))
        self.assertEqual(raw["text"], "run kronos --n 48 --fara-ecran --intreaba salut 'Kronos'")
        self.c.answer({"nr": 1, "stare": "ok", "cod": 0, "iesire": "kronos: model\nKronos: buna ziua\nkronos: (0 schimburi)"})
        self.assertEqual(self.c.snapshot()["lista"][0]["iesire"], "buna ziua")
        self.assertEqual(panou.kronos_reply("kronos: model\nkronos: raspuns: lumea mare\nkronos: istoric salvat"), "lumea mare")

    def test_kronos_history_kept_and_cleared(self):
        path = os.path.join(self.tmp, "k.jsonl")
        catalog = json.load(open(os.path.join(HERE, "catalog.json"), encoding="utf-8"))
        c = panou.Commands(panou.TEST_COMMAND_KEY, catalog, None, clock=lambda: self.now[0], history=panou.KronosHistory(path))
        for n, q in enumerate(["salut", "ce faci?"], 1):
            c.submit(q, fel="kronos")
            c.for_os(n, None, "QEMU")
            c.answer({"nr": n, "stare": "ok", "cod": 0, "durata_ms": 900, "iesire": f"Kronos: raspuns {n} de la 10.0.0.9"})
            self.now[0] += 2
        c.submit("a treia", fel="kronos")  # still waiting: not in the history, not deleted
        h = c.snapshot()["kronos_istoric"]
        self.assertEqual([x["intrebare"] for x in h], ["salut", "ce faci?"])
        self.assertNotIn("10.0.0.9", h[0]["raspuns"])  # redacted
        again = panou.KronosHistory(path)  # a restart of the panel keeps it
        self.assertEqual(len(again.snapshot()), 2)
        code, out = c.clear_kronos()
        self.assertEqual((code, out["stare"]), (200, "STERS"))
        self.assertIn("2 schimburi", out["mesaj"])
        self.assertFalse(os.path.exists(path))
        snap = c.snapshot()
        self.assertEqual(snap["kronos_istoric"], [])
        self.assertEqual([i["text"] for i in snap["lista"]], ["a treia"])

    def test_journal(self):
        self.c.submit("mem")
        self.c.submit("reboot")
        j = open(os.path.join(self.tmp, "j.txt"), encoding="utf-8").read()
        self.assertIn("\tverde\tmem\tin coada", j)
        self.assertIn("\trosu\treboot\tREFUZAT de panou", j)

    def test_endpoints(self):
        p = panou.Panel(panou.Hub(DATA))
        p.commands = self.c
        r = panou.OsReceiver(panou.TEST_KEY, p)
        page = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina"))
        osl = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina", r, os_only=True))
        for s in (page, osl):
            threading.Thread(target=s.serve_forever, daemon=True).start()
        pb, ob = f"http://127.0.0.1:{page.server_address[1]}", f"http://127.0.0.1:{osl.server_address[1]}"
        post = lambda url, data, headers: urllib.request.urlopen(urllib.request.Request(url, data=data, headers=headers))
        try:
            with self.assertRaises(urllib.error.HTTPError) as e:  # no X-Cyber-Panou: another site's form
                post(pb + "/panou/comanda", b'{"text":"mem"}', {})
            self.assertEqual(e.exception.code, 403)
            with post(pb + "/panou/comanda", b'{"text":"mem"}', {"X-Cyber-Panou": "1"}) as resp:
                self.assertEqual(json.loads(resp.read())["stare"], "in coada")
            with self.assertRaises(urllib.error.HTTPError) as e:  # the page listener has no /os/…
                post(pb + "/os/comenzi", b"{}", {})
            self.assertEqual(e.exception.code, 404)
            with self.assertRaises(urllib.error.HTTPError) as e:  # the OS listener has no /panou/…
                post(ob + "/panou/comanda", b'{"text":"mem"}', {"X-Cyber-Panou": "1"})
            self.assertEqual(e.exception.code, 404)
            body, sig = signed(panou.TEST_KEY, {"forma": "cyber-panou-1", "fel": "astept", "astept": 1, "ocupat": None})
            with self.assertRaises(urllib.error.HTTPError) as e:
                post(ob + "/os/comenzi", body, {"X-Cyber-Semnatura": "0" * 64})
            self.assertEqual(e.exception.code, 403)
            with post(ob + "/os/comenzi", body, {"X-Cyber-Semnatura": sig}) as resp:
                self.assertEqual(json.loads(resp.read())["text"], "mem")
            ans, sig = signed(panou.TEST_KEY, {"forma": "cyber-live-1", "sesiune": "panou", "nr": 1, "ecou": "{}", "stare": "ok", "cod": 0, "iesire": "x"})
            with post(ob + "/os/raspuns", ans, {"X-Cyber-Semnatura": sig}) as resp:
                self.assertEqual(resp.status, 200)
            self.assertEqual(p.snapshot()["comenzi"]["lista"][0]["stare"], "gata")
            time.sleep(1.05)  # one button a second
            with self.assertRaises(urllib.error.HTTPError) as e:  # P6-TUF-39: deleting needs the "Da"
                post(pb + "/panou/kronos/sterge", b'{}', {"X-Cyber-Panou": "1"})
            self.assertEqual(e.exception.code, 400)
            time.sleep(1.05)
            with post(pb + "/panou/kronos/sterge", b'{"da": true}', {"X-Cyber-Panou": "1"}) as resp:
                self.assertEqual(json.loads(resp.read())["stare"], "STERS")
        finally:
            page.shutdown()
            osl.shutdown()


class Journals(unittest.TestCase):
    """P6-TUF-37: the OS log history, the filters and the two endpoints."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp)

    def test_overlap_keeps_each_line_once(self):
        log = panou.OsLog(os.path.join(self.tmp, "os.txt"))
        a = ["[   1.000] INFO  net: a", "[   2.000] WARN  usb: b", "[   3.000] INFO  net: c"]
        self.assertEqual(log.add(a), 3)
        self.assertEqual(log.add(a), 0)
        self.assertEqual(log.add(a[1:] + ["[   4.000] ERR   fs: d"]), 1)
        self.assertEqual([l for _, l in log.entries()], a + ["[   4.000] ERR   fs: d"])
        again = panou.OsLog(os.path.join(self.tmp, "os.txt"))  # a restart of the panel keeps the history
        self.assertEqual(len(again.entries()), 4)
        self.assertEqual(log.add(None), 0)

    def test_filters(self):
        e = [("t", "[   1.000] INFO  net: legat la 192.168.1.7"), ("t", "[   2.000] WARN  usb: lent"),
             ("t", "[   3.000] ERR   fs: disc plin"), ("t", "fara nivel")]
        self.assertEqual(panou.log_view(e, "os")["total"], 4)
        self.assertEqual(panou.log_view(e, "os", "avertismente")["total"], 2)
        self.assertEqual([r["modul"] for r in panou.log_view(e, "os", "erori")["randuri"]], ["fs"])
        self.assertEqual(panou.log_view(e, "os", module="usb")["total"], 1)
        v = panou.log_view(e, "os", search="NET legat")
        self.assertEqual(v["total"], 1)
        self.assertNotIn("192.168", v["randuri"][0]["rand"])  # redacted
        self.assertEqual(panou.log_view(e, "os")["module"], ["fs", "net", "usb"])
        self.assertEqual(len(panou.log_view(e, "os", n=2)["randuri"]), 2)
        c = [("t", "c1  nr=-  rosu  reboot  REFUZAT de panou: rosu"), ("t", "c2  nr=3  verde  mem  ok")]
        self.assertEqual(panou.log_view(c, "comenzi", "erori")["total"], 1)

    def test_endpoints(self):
        p = panou.Panel(panou.Hub(DATA))
        p.put_os({"forma": "x", "jurnal": ["[   1.000] INFO  net: unu", "[   2.000] ERR   fs: doi"]})
        srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina"))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{srv.server_address[1]}"
        try:
            with urllib.request.urlopen(base + "/jurnal.json?sursa=os&nivel=erori") as r:
                v = json.loads(r.read())
                self.assertEqual(v["total"], 1)
                self.assertIn("doi", v["randuri"][0]["rand"])
            with urllib.request.urlopen(base + "/jurnal.txt?sursa=os&cauta=unu") as r:
                self.assertIn("attachment", r.headers["Content-Disposition"])
                self.assertIn(b"net: unu", r.read())
            with urllib.request.urlopen(base + "/jurnal.json?sursa=comenzi") as r:
                self.assertEqual(json.loads(r.read())["total"], 0)  # no buttons on this panel
            with self.assertRaises(urllib.error.HTTPError) as e:
                urllib.request.urlopen(base + "/jurnal.json?sursa=altceva")
            self.assertEqual(e.exception.code, 400)
        finally:
            srv.shutdown()


class Announcements(unittest.TestCase):
    """P6-TUF-38: the page's notices."""

    def test_first_look_quiet_then_changes(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp)
        clock = [1000.0]
        n = panou.Notices(os.path.join(tmp, "n.json"), clock=lambda: clock[0])
        rec = lambda s: {"record": {"date": {"simboluri_s": s, "procent": "100,0", "piesa": "p"}}}
        self.assertFalse(n.check(rec("43 720"), False))  # the first look only remembers
        self.assertFalse(n.check(rec("43 720"), False))
        self.assertTrue(n.check(rec("44 001"), False))
        self.assertIn("Record nou: 44 001", n.snapshot()[0]["text"])
        test = {"rezultate": {"date": {"ultimul": {"nume": "ciclu-auto-1.txt", "gata_ms": 5, "rezultat": "REZULTAT: trece"}}}}
        n.check(test, False)
        test["rezultate"]["date"]["ultimul"] = {"nume": "ciclu-auto-2.txt", "gata_ms": 9, "rezultat": "REZULTAT: pica 10.1.2.3"}
        self.assertTrue(n.check(test, False))
        self.assertNotIn("10.1.2.3", n.snapshot()[0]["text"])  # redacted
        self.assertTrue(n.check({}, True))
        self.assertEqual(n.snapshot()[0]["fel"], "oprit")
        self.assertFalse(n.check({}, None))  # no OS data: nothing said
        lab = {"laborator": {"date": {"ora_s": 1000.0 - 4 * 3600}}}
        n.check(lab, True)
        lab["laborator"]["date"]["ora_s"] = 1000.0
        self.assertTrue(n.check(lab, True))
        self.assertIn("scrie din nou", n.snapshot()[0]["text"])
        again = panou.Notices(os.path.join(tmp, "n.json"))  # kept across a restart
        self.assertEqual(len(again.snapshot()), len(n.snapshot()))
        self.assertTrue(again.check(rec("45 000"), False))
        self.assertGreater(again.snapshot()[0]["id"], n.snapshot()[0]["id"])

    def test_export(self):
        """P6-TUF-58: the button journal and the notices as one text file (also from the command line)."""
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp)
        n = panou.Notices(os.path.join(tmp, "n.json"), clock=lambda: 1000.0)
        n.announce("test", "Proba copiei a picat pe 10.1.2.3")
        n.announce("record", "Record nou: 44 001")
        c = [("2026-12-05 18:00:01", "c1  nr=3  verde  mem  ok"),
             ("2026-12-05 18:01:00", "c2  nr=-  rosu  reboot  REFUZAT de panou: rosu, adresa 192.168.1.9")]
        t = panou.export_text("toate", c, n.all(), now=2000.0)
        self.assertIn("== Jurnalul de comenzi (2 randuri) ==", t)
        self.assertIn("== Notificari (2) ==", t)
        self.assertLess(t.index("Proba copiei"), t.index("Record nou"))  # oldest first
        self.assertLess(t.index("c1  nr=3"), t.index("c2  nr=-"))
        self.assertNotIn("10.1.2.3", t)
        self.assertNotIn("192.168", t)
        only = panou.export_text("notificari", c, n.all())
        self.assertNotIn("Jurnalul de comenzi", only)
        self.assertIn("[record]  Record nou", only)
        self.assertIn("(nicio comanda trimisa)", panou.export_text("comenzi", [], []))
        self.assertIn("(nicio notificare)", panou.export_text("notificari", [], []))
        self.assertEqual(len(n.all()), 2)
        p = panou.Panel(panou.Hub(DATA))
        p.notices = n
        srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina"))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{srv.server_address[1]}"
        try:
            with urllib.request.urlopen(base + "/export.txt?ce=notificari") as r:
                self.assertIn("attachment", r.headers["Content-Disposition"])
                self.assertIn("panou-notificari-", r.headers["Content-Disposition"])
                body = r.read().decode()
                self.assertIn("Record nou: 44 001", body)
                self.assertNotIn("10.1.2.3", body)
            with urllib.request.urlopen(base + "/export.txt") as r:
                self.assertIn("(nicio comanda trimisa)", r.read().decode())  # no buttons on this panel
            with self.assertRaises(urllib.error.HTTPError) as e:
                urllib.request.urlopen(base + "/export.txt?ce=altceva")
            self.assertEqual(e.exception.code, 400)
        finally:
            srv.shutdown()
        out = os.path.join(tmp, "dosar", "export.txt")
        journal = os.path.join(tmp, "comenzi.txt")
        with open(journal, "w", encoding="utf-8") as f:
            f.write("2026-12-05 18:00:01\tc1\tnr=3\tverde\tmem\tok\n")
        self.assertEqual(panou.main(["--exporta", out, "--ce", "comenzi", "--jurnal-comenzi", journal]), 0)
        with open(out, encoding="utf-8") as f:
            text = f.read()
        self.assertIn("2026-12-05 18:00:01  c1  nr=3  verde  mem  ok", text)
        self.assertNotIn("Notificari", text)

    def test_parse_lab(self):
        v = panou.parse_lab("# x\n\n**Actualizat: 2026-12-05 15:10 (ora României)**\n\n## Acum — coada #36: ceva\n")
        self.assertEqual(v["acum"], "coada #36: ceva")
        self.assertEqual(time.strftime("%H:%M", time.localtime(v["ora_s"])), "15:10")


def tiny_png(w=3, h=2):
    """A PNG header good enough for `png_size` (the panel does not decode the picture)."""
    ihdr = w.to_bytes(4, "big") + h.to_bytes(4, "big") + bytes([8, 2, 0, 0, 0])
    return b"\x89PNG\r\n\x1a\n" + (13).to_bytes(4, "big") + b"IHDR" + ihdr + b"\0\0\0\0" + b"rest"


class AppPictures(unittest.TestCase):
    """P6-TUF-43: `arata <aplicatie>` in the OS, the picture sent to POST /os/captura, shown by the tab Aplicatii."""

    def test_list_is_the_kernels(self):
        src = open(os.path.join(ROOT, "kernel/src/shell/arata.rs"), encoding="utf-8").read()
        block = src[src.index("pub const APPS"):]
        block = block[:block.index("];")]
        kernel = re.findall(r'"([a-z0-9-]+)"', block)
        cat = json.load(open(os.path.join(HERE, "catalog.json"), encoding="utf-8"))
        self.assertEqual(cat["arata"], kernel)
        for bad in ("putere", "seif", "actualizeaza", "agent", "kronos", "magazin", "desktop", "fetch"):
            self.assertNotIn(bad, kernel)
        # every app on the list is a real program
        for a in kernel:
            self.assertTrue(os.path.exists(os.path.join(ROOT, "user/src/bin", a + ".rs")), a)

    def test_signature_matches_the_kernel(self):
        # The same text as `sign_picture` in panou.rs: "cyber-panou-1 captura <app>\n" + png.
        self.assertEqual(panou.picture_signature(b"k" * 32, "ceas", b"x"),
                         __import__("hmac").new(b"k" * 32, b"cyber-panou-1 captura ceas\nx", "sha256").hexdigest())

    def test_take_and_serve(self):
        d = tempfile.mkdtemp()
        try:
            p = panou.Panel(panou.Hub(DATA))
            p.pictures = panou.Pictures(d, ["settings", "ceas"], clock=lambda: 1000.0)
            r = panou.OsReceiver(panou.TEST_KEY, p)
            os_srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"", r, os_only=True))
            pg_srv = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"pagina"))
            for x in (os_srv, pg_srv):
                threading.Thread(target=x.serve_forever, daemon=True).start()
            ob, pb = f"http://127.0.0.1:{os_srv.server_address[1]}", f"http://127.0.0.1:{pg_srv.server_address[1]}"

            def post(app, body, sig):
                req = urllib.request.Request(ob + "/os/captura", data=body, headers={"X-Cyber-Aplicatie": app, "X-Cyber-Semnatura": sig})
                try:
                    with urllib.request.urlopen(req) as resp:
                        return resp.status
                except urllib.error.HTTPError as e:
                    return e.code
            png = tiny_png(1280, 800)
            good = panou.picture_signature(panou.TEST_KEY, "settings", png)
            self.assertEqual(post("settings", png, "0" * 64), 403)
            self.assertEqual(post("ceas", png, good), 403)  # signed for another app
            self.assertEqual(post("putere", png, panou.picture_signature(panou.TEST_KEY, "putere", png)), 400)
            self.assertEqual(post("../x", png, good), 400)
            self.assertEqual(post("settings", b"nu e png", panou.picture_signature(panou.TEST_KEY, "settings", b"nu e png")), 400)
            with self.assertRaises(urllib.error.HTTPError) as e:
                urllib.request.urlopen(pb + "/captura/settings.png")
            self.assertEqual(e.exception.code, 404)
            self.assertEqual(post("settings", png, good), 200)
            with urllib.request.urlopen(pb + "/captura/settings.png") as resp:
                self.assertEqual(resp.read(), png)
                self.assertEqual(resp.headers["Content-Type"], "image/png")
            self.assertEqual(p.snapshot()["capturi"]["settings"], {"ora_s": 1000.0, "octeti": len(png), "latime": 1280, "inaltime": 800})
            # the OS listener never serves the picture; the page listener never takes one
            with self.assertRaises(urllib.error.HTTPError):
                urllib.request.urlopen(ob + "/captura/settings.png")
            req = urllib.request.Request(pb + "/os/captura", data=png, headers={"X-Cyber-Aplicatie": "settings", "X-Cyber-Semnatura": good})
            with self.assertRaises(urllib.error.HTTPError):
                urllib.request.urlopen(req)
            os_srv.shutdown(); pg_srv.shutdown()
            # kept across a restart of the panel
            again = panou.Pictures(d, ["settings"])
            self.assertEqual(again.get("settings"), png)
            self.assertIsNone(again.get("ceas"))
        finally:
            shutil.rmtree(d)


class SpeedHistory(unittest.TestCase):
    """P6-TUF-79 (queue #78): the speed chart's data."""

    def test_parse_speeds(self):
        text = open(os.path.join(DATA, "main/rezultate/2026-12-05-workstation-os601-d3h/REZULTAT.md"), encoding="utf-8").read()
        self.assertEqual(panou.parse_speeds(text), [(43959, "-pmax2")])  # the table without a step column is left out
        rows = panou.parse_speeds("| Rând | Pas placă | simb/s |\n|---|---|---|\n| **a** | 1 | **41\u202f234** |\n| b | 2 | n/a |\n")
        self.assertEqual(rows, [(41234, "a")])
        self.assertEqual(panou.parse_speeds("nimic aici"), [])

    def test_points_and_cache(self):
        tmp = tempfile.mkdtemp()
        try:
            path = os.path.join(tmp, "viteze.json")
            clock = [at("2026-12-05 18:00:00")]
            sp = panou.Speeds(path, clock=lambda: clock[0])
            self.assertTrue(sp.due())
            self.assertTrue(sp.refresh(panou.Hub(DATA)))
            pts = sp.points()
            self.assertEqual([(p["data"], p["simboluri_s"]) for p in pts],
                             [("2026-12-04", 42948), ("2026-12-05", 43720), ("2026-12-05", 43959)])
            self.assertEqual(pts[1]["rand"], "-pmax")
            self.assertFalse(sp.due())  # read again only after SPEEDS_S
            clock[0] += panou.SPEEDS_S
            self.assertTrue(sp.due())
            # A restart reads the file; the old folders are not asked for again.
            asked = []

            class Counting(panou.Hub):
                def get(self, path, ref="main", repo=panou.HUB):
                    asked.append(path)
                    return super().get(path, ref, repo)
            again = panou.Speeds(path, clock=lambda: clock[0] + 10 * 86400)
            self.assertEqual(again.points(), pts)
            self.assertFalse(again.refresh(Counting(DATA)))
            self.assertEqual(asked, ["rezultate"])
        finally:
            shutil.rmtree(tmp)

    def test_panel_source(self):
        panel = panou.Panel(panou.Hub(DATA))
        panel.poll()
        snap = panel.snapshot()
        v = snap["surse"]["viteze"]["date"]
        self.assertEqual(len(v["puncte"]), 3)
        rec = snap["surse"]["record"]["date"]
        self.assertEqual((rec["simboluri_s_nr"], rec["reper_windows"]), (43720, 39115))


if __name__ == "__main__":
    unittest.main(verbosity=1)
