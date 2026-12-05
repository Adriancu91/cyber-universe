#!/usr/bin/env python3
"""Tests of tools/panou/sinc.py (P6-TUF-35), no network: a small OS imitated in Python runs whole rounds."""
import hashlib, os, pathlib, shutil, sys, tempfile, unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import sinc  # noqa: E402

KEY = sinc.aead_key(sinc.TEST_KEY)


def sha(b):
    return hashlib.sha256(b).hexdigest()


class FakeOs:
    """The OS's half, as the kernel does it: files in a dict, a round = lista, trimite, ia, sterge, gata."""

    def __init__(self, sync, files=None):
        self.sync, self.files, self.nr, self.trash = sync, dict(files or {}), 0, {}

    def call(self, op, header, payload=b"", key=KEY):
        path = "/os/sinc/" + op
        header = dict(header, forma=sinc.FORM, op=op)
        req = sinc.seal(key, f"{sinc.FORM} {path}", header, payload)
        code, body = self.sync.handle(path, req)
        if code != 200:
            return code, body.decode(), b""
        h, data = sinc.unseal(KEY, sinc.answer_aad(path, req), body)
        return code, h, data

    def round(self, stop_after_one_piece=False):
        listing = [[p, len(b), sha(b)] for p, b in sorted(self.files.items())]
        code, plan, _ = self.call("lista", {"fisiere": listing, "ocupat": None})
        assert code == 200, plan
        tok, took, gone, errors = plan["runda"], [], [], []
        for p in plan["trimite"]:
            b, at = self.files[p], 0
            while True:
                self.nr += 1
                piece = b[at:at + sinc.CHUNK]
                code, h, _ = self.call("trimite", {"runda": tok, "nr": self.nr, "cale": p, "de_la": at}, piece)
                assert code == 200, h
                at += len(piece)
                if stop_after_one_piece:
                    return plan
                if h["gata"]:
                    break
        for p, size, s in plan["ia"]:
            got = b""
            while len(got) < size:
                self.nr += 1
                code, h, data = self.call("ia", {"runda": tok, "nr": self.nr, "cale": p, "de_la": len(got)})
                assert code == 200, h
                got += data
            if sha(got) == s:
                if p in self.files:
                    self.trash[p] = self.files[p]
                self.files[p] = got
                took.append([p, s])
            else:
                errors.append([p, "suma gresita"])
        for p in plan["sterge"]:
            self.trash[p] = self.files.pop(p, b"")
            gone.append(p)
        self.nr += 1
        code, h, _ = self.call("gata", {"runda": tok, "nr": self.nr, "luate": took, "sterse": gone, "erori": errors})
        assert code == 200, h
        return plan


class Compare(unittest.TestCase):
    def test_every_row_of_the_table(self):
        b = {"neschimbat": "1", "os": "1", "tuf": "1", "ambele": "1", "la-fel": "1", "sters-os": "1", "sters-tuf": "1"}
        o = {"neschimbat": "1", "os": "2", "tuf": "1", "ambele": "2", "la-fel": "3", "sters-tuf": "1", "nou-os": "9",
             "nou-ambele": "5"}
        t = {"neschimbat": "1", "os": "1", "tuf": "2", "ambele": "3", "la-fel": "3", "sters-os": "1", "nou-tuf": "8",
             "nou-ambele": "6"}
        p = sinc.plan(o, t, b, {})
        self.assertEqual(p["trimite"], ["nou-os", "os"])
        self.assertEqual(p["ia"], ["nou-tuf", "tuf"])
        self.assertEqual(p["conflicte"], ["ambele", "nou-ambele"])
        self.assertEqual(p["sters_pe_os"], ["sters-os"])
        self.assertEqual(p["sters_pe_tuf"], ["sters-tuf"])
        self.assertEqual(sorted(p["la_fel"]), ["la-fel", "neschimbat"])
        self.assertEqual(p["sterge_os"] + p["sterge_tuf"], [])

    def test_clicks(self):
        b, o, t = {"x": "1", "d": "1"}, {"x": "2"}, {"x": "3", "d": "1"}
        self.assertEqual(sinc.plan(o, t, b, {"x": "os"})["trimite"], ["x"])
        self.assertEqual(sinc.plan(o, t, b, {"x": "tuf"})["ia"], ["x"])
        self.assertEqual(sinc.plan(o, t, b, {"x": "amandoua"})["amandoua"], ["x"])
        self.assertEqual(sinc.plan(o, t, b, {"d": "sterge"})["sterge_tuf"], ["d"])
        self.assertEqual(sinc.plan(o, t, b, {"d": "pune"})["ia"], ["d"])
        self.assertEqual(sinc.tuf_copy_name("a/b.txt"), "a/b (TUF).txt")
        self.assertEqual(sinc.tuf_copy_name("fara"), "fara (TUF)")

    def test_bad_paths(self):
        for bad in ["", "/etc/passwd", "../x", "a/../../x", "a//b", "a\\b", ".sinc-stare", "a/.sinc-nou/x", "./x", "x\0"]:
            with self.assertRaises(sinc.Refused, msg=bad):
                sinc.safe_rel(bad)
        self.assertEqual(sinc.safe_rel("dosar/fisier.txt"), "dosar/fisier.txt")


class Rounds(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp)
        self.root = os.path.join(self.tmp, "CyberSync")
        self.s = sinc.Sync(sinc.TEST_KEY, self.root, os.path.join(self.tmp, "stare"), max_file=1 << 20)

    def put(self, rel, data):
        p = os.path.join(self.root, *rel.split("/"))
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as f:
            f.write(data)

    def get(self, rel):
        try:
            with open(os.path.join(self.root, *rel.split("/")), "rb") as f:
                return f.read()
        except FileNotFoundError:
            return None

    def test_whole_story(self):
        big = os.urandom(600 * 1024)  # three pieces
        self.put("din-tuf.txt", b"salut de pe TUF")
        os_ = FakeOs(self.s, {"din-os.txt": b"salut de pe OS", "dosar/adanc.bin": big})
        p = os_.round()
        self.assertEqual(sorted(p["trimite"]), ["din-os.txt", "dosar/adanc.bin"])
        self.assertEqual(self.get("dosar/adanc.bin"), big)
        self.assertEqual(os_.files["din-tuf.txt"], b"salut de pe TUF")
        # A second round moves nothing.
        p = os_.round()
        self.assertEqual((p["trimite"], p["ia"], p["sterge"], p["conflicte"]), ([], [], [], 0))
        # One-sided changes travel; a change on both sides is a conflict and nothing is overwritten.
        os_.files["din-os.txt"] = b"schimbat pe OS"
        self.put("din-tuf.txt", b"schimbat pe TUF")
        os_.files["dosar/adanc.bin"] = b"OS"
        self.put("dosar/adanc.bin", b"TUF")
        p = os_.round()
        self.assertEqual(p["conflicte"], 1)
        self.assertEqual(self.get("din-os.txt"), b"schimbat pe OS")
        self.assertEqual(os_.files["din-tuf.txt"], b"schimbat pe TUF")
        self.assertEqual((os_.files["dosar/adanc.bin"], self.get("dosar/adanc.bin")), (b"OS", b"TUF"))
        self.assertEqual(self.s.snapshot()["conflicte"][0]["cale"], "dosar/adanc.bin")
        # "Amandoua": TUF's copy keeps its own name, the OS's copy wins the name, the copy reaches the OS next round.
        self.assertEqual(self.s.choose("dosar/adanc.bin", "amandoua")[0], 200)
        os_.round()
        self.assertEqual(self.get("dosar/adanc.bin"), b"OS")
        self.assertEqual(self.get("dosar/adanc (TUF).bin"), b"TUF")
        os_.round()
        self.assertEqual(os_.files["dosar/adanc (TUF).bin"], b"TUF")
        # The old TUF version is in the trash.
        trash = os.path.join(self.root, ".sinc-cos")
        kept = [pathlib.Path(d, f).read_bytes() for d, _, fs in os.walk(trash) for f in fs]
        self.assertIn(b"TUF", kept)

    def test_deletions_wait_for_a_click(self):
        self.put("a.txt", b"a")
        os_ = FakeOs(self.s, {"b.txt": b"b"})
        os_.round()
        del os_.files["a.txt"]          # deleted on the OS
        os.remove(os.path.join(self.root, "b.txt"))  # deleted on TUF
        p = os_.round()
        self.assertEqual(p["asteapta"], 2)
        self.assertEqual(self.get("a.txt"), b"a")  # nothing deleted by itself
        self.assertIn("b.txt", os_.files)
        v = self.s.snapshot()
        self.assertEqual([x["cale"] for x in v["sters_pe_os"]], ["a.txt"])
        self.assertEqual([x["cale"] for x in v["sters_pe_tuf"]], ["b.txt"])
        self.assertEqual(self.s.choose("nimic.txt", "sterge")[0], 404)
        self.assertEqual(self.s.choose("a.txt", "rade")[0], 400)
        self.s.choose("a.txt", "sterge")
        self.s.choose("b.txt", "pune")
        os_.round()
        self.assertIsNone(self.get("a.txt"))
        self.assertEqual(self.get("b.txt"), b"b")
        p = os_.round()
        self.assertEqual((p["asteapta"], p["conflicte"]), (0, 0))
        # Deleting on TUF after a click: the OS gets `sterge`, the file goes to its trash.
        os.remove(os.path.join(self.root, "b.txt"))
        os_.round()
        self.s.choose("b.txt", "sterge")
        p = os_.round()
        self.assertEqual(p["sterge"], ["b.txt"])
        self.assertNotIn("b.txt", os_.files)
        self.assertEqual(os_.trash["b.txt"], b"b")

    def test_refusals(self):
        os_ = FakeOs(self.s, {"x.txt": b"x"})
        code, why, _ = os_.call("lista", {"fisiere": [], "ocupat": None}, key=sinc.aead_key(b"o-alta-cheie-" * 4))
        self.assertEqual((code, why), (403, "pecete gresita\n"))
        code, why, _ = os_.call("lista", {"fisiere": [["../x", 1, "00"]], "ocupat": None})
        self.assertEqual(code, 400)
        code, why, _ = os_.call("lista", {"fisiere": [], "ocupat": "placa ruleaza un test"})
        self.assertEqual(code, 423)
        code, plan, _ = os_.call("lista", {"fisiere": [["x.txt", 1, sha(b"x")]], "ocupat": None})
        tok = plan["runda"]
        code, h, _ = os_.call("trimite", {"runda": tok, "nr": 5, "cale": "x.txt", "de_la": 0}, b"x")
        self.assertEqual(code, 200)
        code, why, _ = os_.call("gata", {"runda": tok, "nr": 5})  # the same number again
        self.assertEqual((code, why), (409, "cerere repetata\n"))
        code, why, _ = os_.call("gata", {"runda": "altceva", "nr": 9})
        self.assertEqual(code, 409)
        # A request sealed for one path is not good for another.
        body = sinc.seal(KEY, f"{sinc.FORM} /os/sinc/lista", {"forma": sinc.FORM, "op": "gata"})
        self.assertEqual(self.s.handle("/os/sinc/gata", body)[0], 403)

    def test_too_big_skipped_and_symlinks_ignored(self):
        self.put("mare.bin", b"x" * ((1 << 20) + 1))
        os.symlink("/etc/passwd", os.path.join(self.root, "legatura"))
        os_ = FakeOs(self.s, {"mare-os.bin": b"y" * ((1 << 20) + 1)})
        p = os_.round()
        self.assertEqual((p["trimite"], p["ia"], p["sarite"]), ([], [], 2))
        self.assertNotIn("legatura", os_.files)
        self.assertEqual(sorted(x["cale"] for x in self.s.snapshot()["sarite"]), ["mare-os.bin", "mare.bin"])

    def test_interrupted_round_resumes(self):
        big = os.urandom(300 * 1024)
        os_ = FakeOs(self.s, {"mare.bin": big})
        os_.round(stop_after_one_piece=True)
        self.assertIsNone(self.get("mare.bin"))  # the real name only after the whole file is checked
        p = os_.round()
        self.assertEqual(p["trimite"], ["mare.bin"])
        self.assertEqual(self.get("mare.bin"), big)

    def test_state_survives_a_restart(self):
        os_ = FakeOs(self.s, {"a.txt": b"a"})
        os_.round()
        again = sinc.Sync(sinc.TEST_KEY, self.root, os.path.join(self.tmp, "stare"))
        os_.sync = again
        p = os_.round()
        self.assertEqual((p["trimite"], p["ia"]), ([], []))


class Http(unittest.TestCase):
    """The sync on the panel's two listeners: `/os/sinc/*` only on the OS's, the clicks only on the page's."""

    def test_listeners(self):
        import json, threading, urllib.error, urllib.request
        import panou
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp)
        p = panou.Panel(panou.Hub(os.path.join(HERE, "test-date")))
        p.sync = sinc.Sync(sinc.TEST_KEY, os.path.join(tmp, "d"), os.path.join(tmp, "s"))
        osl = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"x", None, os_only=True))
        page = panou.ThreadingHTTPServer(("127.0.0.1", 0), panou.make_handler(p, b"x"))
        for srv in (osl, page):
            threading.Thread(target=srv.serve_forever, daemon=True).start()
            self.addCleanup(srv.shutdown)
        url = lambda srv, path: f"http://127.0.0.1:{srv.server_address[1]}{path}"
        body = sinc.seal(KEY, f"{sinc.FORM} /os/sinc/lista", {"forma": sinc.FORM, "op": "lista", "fisiere": [["a.txt", 1, sha(b"a")]]})
        with urllib.request.urlopen(urllib.request.Request(url(osl, "/os/sinc/lista"), data=body)) as r:
            answer = r.read()
            h, _ = sinc.unseal(KEY, sinc.answer_aad("/os/sinc/lista", body), answer)
            self.assertEqual(h["trimite"], ["a.txt"])
        # P6-358: the same answer does not fit a new request (another nonce): an old answer sent again is refused.
        body2 = sinc.seal(KEY, f"{sinc.FORM} /os/sinc/lista", {"forma": sinc.FORM, "op": "lista", "fisiere": []})
        with self.assertRaises(sinc.Refused):
            sinc.unseal(KEY, sinc.answer_aad("/os/sinc/lista", body2), answer)
        with self.assertRaises(urllib.error.HTTPError) as e:  # not on the page's listener
            urllib.request.urlopen(urllib.request.Request(url(page, "/os/sinc/lista"), data=body))
        self.assertEqual(e.exception.code, 404)
        ask = lambda v, hdr=True: urllib.request.Request(url(page, "/panou/sinc"), data=json.dumps(v).encode(),
                                                         headers={"X-Cyber-Panou": "1"} if hdr else {})
        with self.assertRaises(urllib.error.HTTPError) as e:
            urllib.request.urlopen(ask({"cale": "a.txt", "alege": "os"}, hdr=False))
        self.assertEqual(e.exception.code, 403)
        with self.assertRaises(urllib.error.HTTPError) as e:
            urllib.request.urlopen(ask({"cale": "../a", "alege": "os"}))
        self.assertEqual(e.exception.code, 400)
        with self.assertRaises(urllib.error.HTTPError) as e:  # nothing waits for a choice
            urllib.request.urlopen(ask({"cale": "a.txt", "alege": "os"}))
        self.assertEqual(e.exception.code, 404)
        with urllib.request.urlopen(url(page, "/stare.json")) as r:
            self.assertIn("conflicte", json.loads(r.read())["sinc"])


class Stress(unittest.TestCase):
    """P6-TUF-42 (coada #40): odd names, empty files, a file of many pieces, hundreds of files."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp)
        self.root = os.path.join(self.tmp, "CyberSync")
        self.s = sinc.Sync(sinc.TEST_KEY, self.root, os.path.join(self.tmp, "stare"), max_file=8 << 20)

    def test_odd_names_both_ways(self):
        names = ["nume cu spatii.txt", "diacritice-ăîșțâ ĂÎȘȚÂ.txt", "n" * 200 + ".txt", ".incepe-cu-punct",
                 "emoji-🙂.txt", "  spatii la capete  .txt", "dosar adanc/" * 8 + "jos.txt", "gol.txt"]
        os_ = FakeOs(self.s, {n: (b"" if n == "gol.txt" else n.encode()) for n in names})
        p = os_.round()
        self.assertEqual(sorted(p["trimite"]), sorted(names))
        for n in names:
            with open(os.path.join(self.root, *n.split("/")), "rb") as f:
                self.assertEqual(f.read(), b"" if n == "gol.txt" else n.encode())
        tuf_name = "de pe TUF — ăîș 🙂.txt"
        with open(os.path.join(self.root, tuf_name), "wb") as f:
            f.write(b"x")
        p = os_.round()
        self.assertEqual([x[0] for x in p["ia"]], [tuf_name])
        self.assertEqual(os_.files[tuf_name], b"x")

    def test_big_file_many_pieces(self):
        big = os.urandom(5 * 1024 * 1024 + 123)  # 21 pieces, the last one short
        os_ = FakeOs(self.s, {"mare.bin": big})
        os_.round()
        with open(os.path.join(self.root, "mare.bin"), "rb") as f:
            self.assertEqual(f.read(), big)
        with open(os.path.join(self.root, "mare.bin"), "wb") as f:
            f.write(big[::-1])
        os_.round()
        self.assertEqual(os_.files["mare.bin"], big[::-1])

    def test_hundreds_of_files(self):
        files = {f"d{i % 7}/f{i:04d}.txt": str(i).encode() for i in range(600)}
        os_ = FakeOs(self.s, files)
        p = os_.round()
        self.assertEqual(len(p["trimite"]), 600)
        p = os_.round()
        self.assertEqual((p["trimite"], p["ia"]), ([], []))

    def test_too_many_files_refused(self):
        os_ = FakeOs(self.s, {f"f{i}": b"" for i in range(sinc.MAX_FILES + 1)})
        listing = [[p, 0, sha(b"")] for p in os_.files]
        code, why, _ = os_.call("lista", {"fisiere": listing, "ocupat": None})
        self.assertEqual(code, 400)


if __name__ == "__main__":
    unittest.main(verbosity=1)
