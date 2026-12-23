#!/usr/bin/env python3
"""Small web site for the `web` QEMU scenario (P6-53, the text browser): the same pages over HTTPS (TLS 1.3,
certificate for test.cyber.local from tls/tests/data) on 127.0.0.1:18447 and over plain HTTP on 127.0.0.1:18448;
the guest reaches them as 10.0.2.2. Pages:
  /                   the start page: title, headings, entities, lists, a table, <pre>, links (absolute, relative,
                      to another folder, fragments and javascript: that must not get a number), a script and a
                      style that must not show
  /doc/pagina2.html   reached by link 1; long, so it has several screen pages; links back with "../"
  /vechi              301 -> /doc/pagina2.html (redirects are followed)
  /text.txt           plain text, shown as it is
  /navigator         P6-TUF-51 (the window browser): a heading, links (a page, a file to download), a picture
                      inside a link, a search form
  /stil2              P6-TUF-90 (navigator v2): colours, backgrounds, a centred block, a table in columns
  /n1                 P6-TUF-92 (navigator N1, our own engine): floats, positioning, a complex table, lists, font
                      sizes, a linked stylesheet (/n1.css) and a link at a known place for the click test
  /n1.css             its stylesheet
  /n2                 P6-TUF-93 (navigator N2): flexbox and grid, var() / calc() / transform (the link the test clicks
                      is placed by all three) — a header row, a sidebar beside a growing column, wrapping
                      cards with gaps, an auto-fill grid, grid areas, and a link placed only by flex alignment for the
                      click test; a background picture (url(x.png)), rounded corners and a gradient under an SVG
  /fisier.zip         a small file sent as application/zip (downloaded, never shown)
  /retea ...          P6-TUF-125 (the navigator's network, L3): /retea gzip, fresh for 10 minutes, with an ETag; its
                      stylesheet /retea.css Brotli, `no-cache` + ETag (checked every time: 304); /retea2 Zstandard,
                      fresh by the Last-Modified heuristic; /retea2.css deflate, `no-store`; /retea-stare tells how
                      many requests (and how many 304) each one had. The compressors are the system's own libraries
                      (libbrotlienc, libzstd) and Python's zlib: foreign encoders for our decoders.
  :18450 /tls12       P6-TUF-125: the same site over TLS 1.2 only (ChaCha20-Poly1305 suites), for servers without 1.3
  :18451 /h2          P6-TUF-125: HTTP/2 only (ALPN "h2"), a small server of its own (h2_answer): a PING first, the
                      answer's headers Huffman-coded and added to the dynamic table (the stylesheet's answer then
                      points into it), the page in several DATA frames (one padded); the title says what the request
                      carried (method, path, Accept-Encoding), as the server decoded it
  anything else       404
`web-test-server.py --print PATH` prints a page (to look at it on the host)."""
import os, socket, ssl, sys, threading

D = sys.path[0] + "/../tls/tests/data"

INDEX = """<!DOCTYPE html>
<html lang="ro"><head>
<meta charset="utf-8">
<title>Pagina de  test
 Cyber</title>
<style>body { color: red } h1::before { content: "NU SE VEDE STIL" }</style>
<script>document.write("NU SE VEDE SCRIPT <b>x</b>");</script>
</head>
<body>
<!-- un comentariu care NU SE VEDE -->
<h1>Bine ai venit</h1>
<p>Mere &amp; pere, &lt;3&gt;, &#259;&#x219;&icirc; &mdash; gata.
   Textul acesta    are spatii    multe.</p>
<h2>Liste</h2>
<ul><li>primul element</li><li>al doilea cu <a href="/doc/pagina2.html">documentatia</a></li>
<li>al treilea<ol><li>unu</li><li>doi</li></ol></li></ul>
<p>Legaturi: <a href="relativ.html">relativa</a>, <a href='https://alt.example/x?a=1&amp;b=2'>externa</a>,
<a href="#sus">fragment</a>, <a href="javascript:void(0)">script</a>, <a href=/vechi>veche</a>.</p>
<table><tr><th>Nume</th><th>Valoare</th></tr><tr><td>viteza</td><td>206 simb/s</td></tr></table>
<pre>
  cod   pastrat
    asa cum e
</pre>
<blockquote>un citat</blockquote>
<p><img src="x.png" alt="sigla Cyber"> 5 &lt; 6 si 7 > 3</p>
</body></html>
"""

PAGE2 = (
    "<html><head><title>Documentatie</title></head><body><h1>Documentatie</h1>\n"
    + "".join(f"<p>Paragraful {i}: un text de documentatie destul de lung ca sa se imparta pe mai multe randuri "
              f"pe ecran.</p>\n" for i in range(1, 31))
    + '<p>Inapoi la <a href="../">pagina de start</a> sau <a href="pagina3.html?x=1#y">pagina 3</a>.</p>'
    + "<p>Sfarsitul documentatiei.</p></body></html>\n"
)

# P6-61 step 6 (F6b): two forms. F1: GET to /cauta (text, hidden, checked checkbox, unchecked one, select with a
# selected option); F2: POST to /trimite (textarea with a starting text, password, submit button).
FORMS = """<html><head><title>Formulare</title></head><body><h1>Cautare</h1>
<form action="/cauta" method="get">Cauta: <input type="text" name="q"> <input type=hidden name=lang value=ro>
<input type="checkbox" name="exact" value="da" checked> exact <input type="checkbox" name="vechi"> vechi
<select name="unde"><option value="tot">tot</option><option value="titlu" selected>titlu</option></select>
<input type="submit" value="Cauta"></form>
<form action="trimite" method="POST"><textarea name="mesaj">scrie aici</textarea>
<input type="password" name="parola" value="abc"><button>Trimite</button></form>
</body></html>
"""

# P6-61 step 6 (F6b): basic CSS. The words in capitals must not show; the hidden field is still sent.
STIL = """<html><head><title>Stil</title><style>/* foaia */ .ascuns, #reclama { display: none }
@media print { .tipar { display: none } } div p { display: none }</style></head><body>
<h1>Stil de baza</h1><div id="reclama">RECLAMA <a href="/r">LEGATURA</a></div><p class="ascuns">SECRET</p>
<p hidden>ATRIBUT</p><p style="display: none">INLINE</p><p class="tipar">vizibil pe ecran</p>
<ul><li hidden>ASCUNS<li>element vizibil</ul>
<form action="/cauta"><div class="ascuns"><input name="capcana" value="z">CAMP</div><input name="q" value="a"></form>
<p>sfarsit stil</p></body></html>
"""



def png_test():
    """P6-61 step 6 (F6b): a 48 x 32 RGBA PNG with every row filter (0..4, in turn) and some transparent pixels,
    built here with zlib (no picture library), so /bin/web's own PNG decoder is checked against known pixels."""
    import struct, zlib
    w, h = 48, 32
    px = [[((x * 5) & 255, (y * 8) & 255, ((x ^ y) * 9) & 255, 255 if (x + y) % 7 else (x * 5) & 255) for x in range(w)] for y in range(h)]
    raw = bytearray()
    prev = bytes(w * 4)
    for y in range(h):
        row = bytes(c for p in px[y] for c in p)
        f = y % 5
        out = bytearray()
        for i in range(len(row)):
            a = row[i - 4] if i >= 4 else 0
            b = prev[i]
            c = prev[i - 4] if i >= 4 else 0
            if f == 0: pred = 0
            elif f == 1: pred = a
            elif f == 2: pred = b
            elif f == 3: pred = (a + b) // 2
            else:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
            out.append((row[i] - pred) & 255)
        raw += bytes([f]) + out
        prev = row
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) \
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
    # The checksum /bin/web prints: FNV-1a 64 of the pixels composited over white, as little-endian 0x00RRGGBB.
    hsum = 0xcbf29ce484222325
    for y in range(h):
        for (r, g, b, al) in px[y]:
            v = [(c * al + 255 * (255 - al)) // 255 for c in (r, g, b)]
            for byte in (v[2], v[1], v[0], 0):
                hsum = ((hsum ^ byte) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return data, hsum


PNG_TEST, PNG_SUM = png_test()

# P6-TUF-51: the window browser's test page.
NAVIGATOR = """<!DOCTYPE html><html><head><meta charset="utf-8"><title>Navigator de test</title></head><body>
<h1>Pagina navigatorului</h1>
<p>Un paragraf cu diacritice (ăîșțâ) si o <a href="/doc/pagina2.html">legatura spre documentatie</a>.</p>
<p>Un fisier: <a href="/fisier.zip">arhiva de test</a>.</p>
<p><a href="/"><img src="/x.png" alt="sigla"></a></p>
<form action="/cauta" method="get">Cauta: <input type="text" name="q"> <input type="submit" value="Cauta"></form>
<h2>Sfarsit</h2><p>Ultimul paragraf.</p>
</body></html>
"""
# P6-TUF-90 (navigator v2): colours, backgrounds, bold / italic / underline / strike, a centred block, white text
# on white (must still be readable), a table laid out in columns, a nested table (laid out cell by cell), a picture.
STIL2 = """<!DOCTYPE html><html><head><meta charset="utf-8"><title>Stiluri de test</title>
<style>
body { color: #203040 }
.rosu { color: #c02020 }
.cutie { background-color: #fff4d0; text-align: center }
#nota { font-style: italic; color: rgb(30, 110, 60) }
p.dreapta { text-align: right }
.ascuns-alb { color: white }
.meniu a { color: white }
</style></head><body>
<h1>Pagina cu stiluri</h1>
<p>Text normal, <b>ingrosat</b>, <i>inclinat</i>, <u>subliniat</u>, <s>taiat</s>, <code>cod()</code> si <mark>marcat</mark>.</p>
<p class="rosu">Un paragraf rosu cu o <a href="/doc/pagina2.html">legatura</a> in el.</p>
<div class="cutie"><p>Un bloc galben, centrat.</p></div>
<p id="nota">O nota verde, inclinata.</p>
<p class="dreapta">Text la dreapta</p>
<p class="ascuns-alb">Text alb pe fundal alb: trebuie sa se vada.</p>
<p><span style="background:#203040; color:#ffffff">alb pe albastru inchis</span> si <font color="#a000a0">font mov</font>.</p>
<table>
<tr><th>Oras</th><th>Locuitori</th><th>Judet</th></tr>
<tr><td>Bucuresti</td><td>1 716 000</td><td>Ilfov (capitala)</td></tr>
<tr><td>Cluj-Napoca</td><td>286 000</td><td><a href="/">Cluj</a></td></tr>
<tr><td>Iasi</td><td>271 000</td><td>Iasi</td></tr>
</table>
<table><tr><td>exterior
<table><tr><td>a1</td><td>b1</td></tr><tr><td>a2</td><td>b2</td></tr></table>
</td><td>a doua celula exterioara</td></tr></table>
<p><img src="/x.png" alt="sigla"></p>
<p>Sfarsitul paginii cu stiluri.</p>
</body></html>
"""
# P6-TUF-92 (navigator N1): the engine's test page, with a linked stylesheet.
N1 = """<!DOCTYPE html><html lang="ro"><head><meta charset="utf-8"><title>Pagina N1</title>
<link rel="stylesheet" href="/n1.css">
<style>.mare { font-size: 28px } .mic { font-size: 11px }</style></head><body>
<a id="tinta" href="/doc/pagina2.html">TINTA</a>
<h1>Motorul web N1 — ă î ș ț â</h1>
<div class="float">Un float la dreapta, cu <b>text ingrosat</b> care se rupe pe mai multe randuri.</div>
<p>Paragraf normal care curge in jurul float-ului din dreapta: <i>inclinat</i>, <u>subliniat</u>, <s>taiat</s>,
<code>cod()</code> si o <a href="/navigator">legatura</a>. Al doilea rand, destul de lung ca sa se rupa frumos.</p>
<ul><li>primul element</li><li>al doilea, cu o lista in el<ol><li>unu</li><li>doi</li></ol></li></ul>
<table>
<caption>Tabel cu celule unite</caption>
<tr><th rowspan="2">Oras</th><th colspan="2">Locuitori</th></tr>
<tr><th>2011</th><th>2021</th></tr>
<tr><td>Bucuresti</td><td>1 883 425</td><td>1 716 961</td></tr>
<tr><td>Cluj-Napoca</td><td colspan="2" class="centru">aproape 300 000</td></tr>
</table>
<p class="relativ">Paragraf mutat cu position: relative.</p>
<p class="mare">Text mare, 28 px</p><p class="mic">Text mic, 11 px</p>
<p><img src="/x.png" alt="sigla" width="96" height="64"></p>
<form action="/cauta"><input name="q" placeholder="cauta..."> <input type="submit" value="Cauta"></form>
<p><img src="/n1.webp" alt="webp"> <img src="/n1.gif" alt="gif"> <img src="/n1.jpg" alt="jpeg progresiv"></p>
</body></html>
"""
N1_CSS = """body { font-family: sans-serif; margin: 16px 24px; color: #203040 }
h1 { color: #1a5fb4; border-bottom: 2px solid #1a5fb4; padding-bottom: 4px }
.float { float: right; width: 220px; margin: 0 0 8px 12px; padding: 8px; background: #fde8ef; border: 1px dashed #c06 }
table { border-collapse: separate; border: 1px solid #889; margin: 8px 0 }
td, th { border: 1px solid #aab; padding: 4px 10px } th { background: #eef }
.centru { text-align: center; background: #efe }
.relativ { position: relative; left: 30px; background: #ffd }
#tinta { position: absolute; left: 600px; top: 420px; font-size: 20px; padding: 6px 12px; background: #1a5fb4; color: white;
  text-decoration: none }
"""
# P6-TUF-93 (navigator N2): flexbox and grid. The link #tinta is placed only by flex alignment: a 720 x 400 container,
# justify-content: flex-end, align-items: center, the link 100 x 30 => page (620..720, 185..215).
N2 = """<!DOCTYPE html><html lang="ro"><head><meta charset="utf-8"><title>Pagina N2</title>
<style>
body { margin: 0; font-family: sans-serif; color: #203040 }
:root { --lat: 120px; --albastru: #1a5fb4 }
#tinta-bara { display: flex; justify-content: flex-end; align-items: center; width: calc(var(--lat) * 6 - 100px);
  height: 400px; position: absolute; left: 0; top: 0 }
#tinta { display: block; width: 100px; height: 30px; background: var(--albastru); color: white; text-decoration: none;
  text-align: center; line-height: 30px; transform: translateX(100%) }
header { display: flex; justify-content: space-between; align-items: center; background: #1a5fb4; color: white;
  padding: 8px 16px }
header nav { display: flex; gap: 16px }
header a { color: white }
.pagina { display: flex; gap: 12px; padding: 12px }
.lateral { flex: 0 0 160px; background: #eef url(x.png) no-repeat 50% 100%; padding: 8px 8px 80px; border-radius: 8px }
.continut { flex: 1; display: flex; flex-direction: column; gap: 8px }
.carduri { display: flex; flex-wrap: wrap; gap: 8px }
.card { flex: 1 1 140px; background: #fde8ef; border: 1px solid #c06; padding: 8px }
.centru { display: flex; justify-content: center; align-items: center; height: 60px;
  background: url(s.svg) no-repeat 8px 50% / 44px 44px, linear-gradient(to right, #efe, #9cf) }
.invers { display: flex; flex-direction: row-reverse; justify-content: flex-end; gap: 6px }
.invers span { background: #ffd; padding: 2px 8px }
.grila { display: grid; grid-template-columns: repeat(auto-fill, minmax(110px, 1fr)); gap: 6px }
.grila div { background: #e8f0fe; border: 1px solid #1a5fb4; padding: 4px; text-align: center }
.schelet { display: grid; grid-template: "sus sus" 30px "stg dr" 40px / 120px 1fr; gap: 4px }
.schelet > * { background: #f3e8fd; padding: 2px 6px }
</style></head><body>
<div id="tinta-bara"><a id="tinta" href="/doc/pagina2.html">TINTA</a></div>
<header><b>Cyber N2</b><nav><a href="/n1">N1</a><a href="/navigator">Test</a><a href="/stil2">Stil</a></nav></header>
<div class="pagina">
<div class="lateral">Bara laterala, 160 px, nu se micsoreaza.</div>
<div class="continut">
<h1>Flexbox — ă î ș ț â</h1>
<div class="carduri"><div class="card">Card 1</div><div class="card">Card 2, cu mai mult text care se rupe</div>
<div class="card">Card 3</div><div class="card">Card 4</div><div class="card">Card 5</div></div>
<div class="centru"><span>centrat pe ambele axe</span></div>
<div class="invers"><span>1</span><span>2</span><span>3</span></div>
<div class="grila"><div>G1</div><div>G2</div><div>G3</div><div>G4</div><div>G5</div><div>G6</div><div>G7</div></div>
<div class="schelet"><div style="grid-area: sus">Grid: zona de sus</div><div style="grid-area: stg">stanga</div>
<div style="grid-area: dr">dreapta, coloana 1fr</div></div>
</div></div>
</body></html>
"""
# The N1 page's newer picture formats: test files of tools/imagini-host (lossy WebP with alpha, animated GIF,
# progressive JPEG).
IMAGES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "imagini-host", "date")
def picture_file(name):
    with open(os.path.join(IMAGES, name), "rb") as f:
        return f.read()

# An SVG background (P6-TUF-93): a circle, a star path with a stroke, drawn by our own SVG code.
SVG_TEST = """<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
  <circle cx="50" cy="50" r="46" fill="#1a5fb4"/>
  <path d="M50 12 L61 38 L89 38 L66 55 L75 83 L50 66 L25 83 L34 55 L11 38 L39 38 Z" fill="#f6d32d"
        stroke="#fff" stroke-width="4" stroke-linejoin="round"/>
</svg>
"""

ZIP_TEST = b"PK\x03\x04" + bytes(range(256)) * 4

PAGES = {
    "/x.png": ("200 OK", "image/png", PNG_TEST),
    "/s.svg": ("200 OK", "image/svg+xml", SVG_TEST.encode()),
    "/navigator": ("200 OK", "text/html; charset=utf-8", NAVIGATOR.encode()),
    "/fisier.zip": ("200 OK", "application/zip", ZIP_TEST),
    "/stil": ("200 OK", "text/html", STIL.encode()),
    "/stil2": ("200 OK", "text/html; charset=utf-8", STIL2.encode()),
    "/n1": ("200 OK", "text/html; charset=utf-8", N1.encode()),
    "/n1.css": ("200 OK", "text/css", N1_CSS.encode()),
    "/n2": ("200 OK", "text/html; charset=utf-8", N2.encode()),
    "/n1.webp": ("200 OK", "image/webp", picture_file("vp8-alfa.webp")),
    "/n1.gif": ("200 OK", "image/gif", picture_file("animat.gif")),
    "/n1.jpg": ("200 OK", "image/jpeg", picture_file("progresiv.jpg")),
    "/formular": ("200 OK", "text/html", FORMS.encode()),
    "/": ("200 OK", "text/html; charset=utf-8", INDEX.encode()),
    "/doc/pagina2.html": ("200 OK", "text/html", PAGE2.encode()),
    "/tls12": ("200 OK", "text/html", b"<!DOCTYPE html><html><head><title>Pagina TLS 1.2</title></head><body><p>Venita prin TLS 1.2.</p></body></html>"),
    "/text.txt": ("200 OK", "text/plain", "Text simplu, fara HTML.\nRandul doi <nu e eticheta>.\n".encode()),
}


RETEA = """<!DOCTYPE html><html lang="ro"><head><meta charset="utf-8"><title>Retea {n}</title>
<link rel="stylesheet" href="/retea{n}.css"></head><body><h1>Pagina de retea {n}</h1>
<p>{text}</p><p><a href="{link}">legatura</a></p></body></html>"""
WORDS = " ".join(f"cuvantul {i % 37} din pagina" for i in range(400))
RETEA1 = RETEA.format(n="", text="Comprimata gzip, proaspata 10 minute. " + WORDS, link="/retea2").encode()
RETEA2 = RETEA.format(n="2", text="Comprimata Zstandard. " + WORDS, link="/retea").encode()
CSS1 = ("h1 { color: #204080 } p { margin: 4px } " * 40).encode()
CSS2 = ("h1 { color: #802040 } " * 40).encode()
COUNT = {}


def brotli(data):
    import ctypes
    lib = ctypes.CDLL("libbrotlienc.so.1")
    out = ctypes.create_string_buffer(len(data) + 1024)
    size = ctypes.c_size_t(len(out))
    # BrotliEncoderCompress(quality, lgwin, mode, input_size, input, *encoded_size, encoded)
    ok = lib.BrotliEncoderCompress(11, 22, 0, ctypes.c_size_t(len(data)), data, ctypes.byref(size), out)
    assert ok, "brotli"
    return out.raw[:size.value]


def zstd(data):
    import ctypes
    lib = ctypes.CDLL("libzstd.so.1")
    lib.ZSTD_compressBound.restype = ctypes.c_size_t
    lib.ZSTD_compress.restype = ctypes.c_size_t
    out = ctypes.create_string_buffer(lib.ZSTD_compressBound(ctypes.c_size_t(len(data))))
    n = lib.ZSTD_compress(out, ctypes.c_size_t(len(out)), data, ctypes.c_size_t(len(data)), 19)
    return out.raw[:n]


def retea(conn, path, req):
    """P6-TUF-125: compressed and cacheable answers; True when `path` was one of them."""
    import email.utils, gzip, time, zlib
    if not path.startswith("/retea"):
        return False
    heads = {l.split(":", 1)[0].strip().lower(): l.split(":", 1)[1].strip()
             for l in req.decode(errors="replace").split("\r\n")[1:] if ":" in l}
    now = email.utils.formatdate(usegmt=True)
    old = email.utils.formatdate(time.time() - 30 * 86400, usegmt=True)
    pages = {
        "/retea": ('"p1"', "max-age=600", "gzip", "text/html", lambda: gzip.compress(RETEA1), ""),
        "/retea.css": ('"c1"', "no-cache", "br", "text/css", lambda: brotli(CSS1), ""),
        "/retea2": (None, None, "zstd", "text/html", lambda: zstd(RETEA2), f"Last-Modified: {old}\r\n"),
        "/retea2.css": (None, "no-store", "deflate", "text/css", lambda: zlib.compress(CSS2), ""),
    }
    if path == "/retea-stare":
        c = lambda p: f"{COUNT.get(p, (0, 0))[0]} (304: {COUNT.get(p, (0, 0))[1]})"
        body = (f"<html><head><title>cereri: retea {c('/retea')}, retea.css {c('/retea.css')}, retea2 {c('/retea2')}, "
                f"retea2.css {c('/retea2.css')}</title></head><body>stare</body></html>").encode()
        conn.sendall(f"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nContent-Length: {len(body)}\r\n"
                     f"Connection: close\r\n\r\n".encode() + body)
        return True
    if path not in pages:
        return False
    etag, cc, coding, ctype, make, extra = pages[path]
    asked = heads.get("accept-encoding", "")
    n, n304 = COUNT.get(path, (0, 0))
    head = f"Date: {now}\r\n" + extra + (f"ETag: {etag}\r\n" if etag else "") + (f"Cache-Control: {cc}\r\n" if cc else "")
    if etag and heads.get("if-none-match") == etag:
        COUNT[path] = (n + 1, n304 + 1)
        conn.sendall(f"HTTP/1.1 304 Not Modified\r\n{head}Connection: close\r\n\r\n".encode())
        return True
    COUNT[path] = (n + 1, n304)
    if coding not in asked:
        body = b"<h1>Accept-Encoding fara " + coding.encode() + b"</h1>"
        conn.sendall(f"HTTP/1.1 406 Not Acceptable\r\nContent-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode() + body)
        return True
    body = make()
    conn.sendall(f"HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Encoding: {coding}\r\n{head}Content-Length: {len(body)}\r\n"
                 f"Connection: close\r\n\r\n".encode() + body)
    return True


def hpack_huffman():
    """The Huffman code of RFC 7541, read from the table our client is built with (tools/gen-hpack.py)."""
    import re
    src = open(sys.path[0] + "/../user/src/hpack_tabel.rs").read()
    part = src[src.index("HUFFMAN"):]
    return [(int(c, 16), int(n)) for c, n in re.findall(r"\(0x([0-9a-f]+), (\d+)\)", part)]


def hpack_static():
    import re
    src = open(sys.path[0] + "/../user/src/hpack_tabel.rs").read()
    part = src[src.index("pub const STATIC"):src.index("pub const HUFFMAN")]
    return re.findall(r'\("([^"]*)", "([^"]*)"\)', part)


def h2_answer(conn):
    """P6-TUF-125: one HTTP/2 request on this connection (our client sends one), answered."""
    import gzip, struct
    huff, static = hpack_huffman(), hpack_static()

    def hstr(b, use_huffman):
        if use_huffman:
            acc, bits, out = 0, 0, bytearray()
            for ch in b:
                code, n = huff[ch]
                acc, bits = (acc << n) | code, bits + n
                while bits >= 8:
                    bits -= 8
                    out.append((acc >> bits) & 0xff)
            if bits:
                out.append(((acc << (8 - bits)) & 0xff) | (0xff >> bits))
            return hint(len(out), 7, 0x80) + bytes(out)
        return hint(len(b), 7, 0) + b

    def hint(v, prefix, first):
        m = (1 << prefix) - 1
        if v < m:
            return bytes([first | v])
        out, v = bytearray([first | m]), v - m
        while v >= 128:
            out.append((v & 0x7f) | 0x80)
            v >>= 7
        return bytes(out + bytearray([v]))

    def frame(kind, flags, stream, payload):
        return struct.pack(">I", len(payload))[1:] + bytes([kind, flags]) + struct.pack(">I", stream) + payload

    def read_exact(n):
        b = b""
        while len(b) < n:
            d = conn.recv(n - len(b))
            if not d:
                raise EOFError("inchis")
            b += d
        return b

    def decode(block):
        """Our client's HPACK: indexed static entries and literals without indexing (name indexed or new)."""
        out, i = [], 0

        def integer(prefix):
            nonlocal i
            m = (1 << prefix) - 1
            v = block[i] & m
            i += 1
            if v == m:
                shift = 0
                while True:
                    b = block[i]
                    i += 1
                    v += (b & 0x7f) << shift
                    shift += 7
                    if not b & 0x80:
                        break
            return v

        def string():
            nonlocal i
            assert not block[i] & 0x80, "clientul nu foloseste Huffman"
            n = integer(7)
            v = block[i:i + n].decode()
            i += n
            return v
        while i < len(block):
            if block[i] & 0x80:
                out.append(static[integer(7) - 1])
            else:
                assert block[i] & 0xf0 in (0x00, 0x10), "reprezentare neasteptata"
                idx = integer(4)
                name = static[idx - 1][0] if idx else string()
                out.append((name, string()))
        return dict(out)

    assert read_exact(24) == b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n", "prefata"
    conn.sendall(frame(4, 0, 0, b"") + frame(6, 0, 0, b"pingpong"))
    block, req, pinged = b"", None, False
    while req is None or not pinged:
        head = read_exact(9)
        n = int.from_bytes(head[:3], "big")
        kind, flags, stream = head[3], head[4], int.from_bytes(head[5:], "big") & 0x7fffffff
        payload = read_exact(n)
        if kind == 4 and not flags & 1:
            conn.sendall(frame(4, 1, 0, b""))
        elif kind == 6 and flags & 1:
            pinged = payload == b"pingpong"
        elif kind in (1, 9) and stream == 1:
            block += payload
            if flags & 4:
                req = decode(block)
    path, coding = req[":path"], req.get("accept-encoding", "")
    log("h2:", req[":method"], path, "accept-encoding:", coding)
    title = f"Pagina HTTP/2: {req[':method']} {path}, gzip {'acceptat' if 'gzip' in coding else 'LIPSA'}"
    if path == "/h2":
        body = (f"<!DOCTYPE html><html><head><title>{title}</title><link rel=stylesheet href=/h2.css></head><body>"
                + "<p>Text lung, venit pe bucati prin HTTP/2.</p>" * 700 + "</body></html>").encode()
        heads = [("content-type", "text/html"), ("cache-control", "no-store")]
    elif path == "/h2.css":
        body = gzip.compress(("p { margin: 2px } " * 300).encode())
        heads = [("content-type", "text/css"), ("cache-control", "no-store"), ("content-encoding", "gzip")]
    else:
        body, heads = b"nu exista", [("content-type", "text/plain")]
    # :status 200 is static entry 8; the rest literal with incremental indexing (into the dynamic table) and
    # Huffman, except that a header already in the table is sent as its index (62 = the newest).
    found = path in ("/h2", "/h2.css")
    hb = bytearray(hint(8 if found else 13, 7, 0x80))  # :status 200 / :status 404, both static entries
    for k, v in heads + [("content-length", str(len(body))), ("server", "cyber-test-h2")]:
        hb += hint(0, 6, 0x40) + hstr(k.encode(), True) + hstr(v.encode(), True)
    # The same block twice would show the table: the second `server` header points at the entry just added.
    hb += hint(62, 7, 0x80)
    # HEADERS split: half in HEADERS, the rest in CONTINUATION.
    half = len(hb) // 2
    out = frame(1, 0, 1, bytes(hb[:half])) + frame(9, 4, 1, bytes(hb[half:]))
    pieces = [body[i:i + 9000] for i in range(0, len(body), 9000)] or [b""]
    for j, piece in enumerate(pieces):
        last = 1 if j == len(pieces) - 1 else 0
        if j == 0 and len(pieces) > 1:
            out += frame(0, 0x8, 1, bytes([5]) + piece + b"\0" * 5)  # padded
        else:
            out += frame(0, last, 1, piece)
    conn.sendall(out)
    try:
        while True:
            head = read_exact(9)
            payload = read_exact(int.from_bytes(head[:3], "big"))
            if head[3] == 7:
                break
    except Exception:
        pass


def log(*a):
    print("web-test-server:", *a, flush=True)


def answer(conn):
    req = b""
    while b"\r\n\r\n" not in req:
        d = conn.recv(4096)
        if not d:
            return
        req += d
    line = req.split(b"\r\n")[0].decode(errors="replace")
    parts = line.split(" ")
    path = parts[1] if len(parts) > 1 else "/"
    log(line)
    if path.startswith("/cauta?"):
        body = ("<html><head><title>Rezultate</title></head><body><p>cautare primita: " + path[len("/cauta?"):]
                + "</p></body></html>").encode()
        conn.sendall(f"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode() + body)
        return
    if parts[0] == "POST" and path == "/trimite":
        head, _, data = req.partition(b"\r\n\r\n")
        hl = head.decode(errors="replace").lower()
        n = next((int(l.split(":", 1)[1]) for l in hl.split("\r\n") if l.startswith("content-length:")), 0)
        while len(data) < n:
            d = conn.recv(4096)
            if not d:
                break
            data += d
        ok = "content-type: application/x-www-form-urlencoded" in hl
        body = ("<html><body><p>POST primit (" + ("tip bun" if ok else "TIP GRESIT") + "): " + data.decode(errors="replace")
                + "</p></body></html>").encode()
        conn.sendall(f"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode() + body)
        return
    if retea(conn, path, req):
        return
    if path == "/vechi":
        head = "HTTP/1.1 301 Moved Permanently\r\nLocation: /doc/pagina2.html\r\nContent-Length: 0\r\n"
        conn.sendall((head + "Connection: close\r\n\r\n").encode())
        return
    status, ctype, body = PAGES.get(path, ("404 Not Found", "text/html", b"<h1>Nu exista</h1>"))
    head = f"HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {len(body)}\r\nConnection: close\r\n\r\n"
    conn.sendall(head.encode() + body)


def serve(port, tls, v12=False, h2=False):
    ctx = None
    if tls:
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.minimum_version = ssl.TLSVersion.TLSv1_3
        if h2:
            ctx.set_alpn_protocols(["h2"])
        if v12:
            ctx.minimum_version = ctx.maximum_version = ssl.TLSVersion.TLSv1_2
            ctx.set_ciphers("ECDHE-ECDSA-CHACHA20-POLY1305")
        ctx.load_cert_chain(D + "/ec.pem", D + "/ec.key")
    srv = socket.socket()
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", port))
    srv.listen(8)
    while True:
        raw, _ = srv.accept()
        raw.settimeout(10)
        try:
            conn = ctx.wrap_socket(raw, server_side=True) if tls else raw
            if h2:
                assert conn.selected_alpn_protocol() == "h2", "clientul nu a cerut h2"
                h2_answer(conn)
            else:
                answer(conn)
            if tls:
                try:
                    conn.unwrap()
                except Exception:
                    pass
            conn.close()
        except Exception as e:
            log("eroare:", e)
            raw.close()


if len(sys.argv) == 2 and sys.argv[1] == "--png-suma":
    print(f"{PNG_SUM:016x}")
    sys.exit(0)

if len(sys.argv) == 3 and sys.argv[1] == "--print":
    sys.stdout.write(PAGES[sys.argv[2]][2].decode())
    sys.exit(0)

threading.Thread(target=serve, args=(18448, False), daemon=True).start()
threading.Thread(target=serve, args=(18450, True, True), daemon=True).start()
threading.Thread(target=serve, args=(18451, True, False, True), daemon=True).start()
serve(18447, True)
