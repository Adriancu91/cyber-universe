#!/usr/bin/env python3
"""Makes the sample PDFs of scenario `pdf` (P6-TUF-23) in tests/disk/pdf/pdf/: hand-written files (a classic xref with
WinAnsi + /Differences; a PDF 1.5 with a compressed xref stream, an object stream and a Type0 / Identity-H font with
ToUnicode), one made by Ghostscript from PostScript, a repaired one (wrong startxref), a password one and a broken one.
The text oracle is `pdftotext` (tools/after-pdf.sh)."""
import os, subprocess, sys, zlib

out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), '..', 'tests', 'disk', 'pdf', 'pdf')
os.makedirs(out, exist_ok=True)

def classic(objs, root=1, extra_trailer=b'', bad_startxref=False):
    """objs: list of bytes (object bodies, numbered from 1)."""
    b = bytearray(b'%PDF-1.4\n%\xe2\xe3\xcf\xd3\n')
    offs = []
    for i, body in enumerate(objs, 1):
        offs.append(len(b))
        b += b'%d 0 obj\n' % i + body + b'\nendobj\n'
    x = len(b)
    b += b'xref\n0 %d\n0000000000 65535 f \n' % (len(objs) + 1)
    for o in offs:
        b += b'%010d 00000 n \n' % o
    b += b'trailer\n<< /Size %d /Root %d 0 R /Info %d 0 R %s>>\nstartxref\n%d\n%%%%EOF\n' % (len(objs) + 1, root, len(objs), extra_trailer, 999999 if bad_startxref else x)
    return bytes(b)

def stream(data, extra=b'', compress=False):
    if compress:
        data = zlib.compress(data)
        extra += b' /Filter /FlateDecode'
    return b'<< /Length %d%s >>\nstream\n' % (len(data), extra) + data + b'\nendstream'

# 1. simplu.pdf: two pages, Helvetica and Courier, kerning in TJ, ' and " operators, Romanian letters via /Differences.
p1 = (b'BT /F1 24 Tf 72 740 Td (Titlu de proba) Tj ET\n'
      b'BT /F1 12 Tf 72 700 Td 14 TL (Primul rand al paragrafului, cu cuvinte simple.) Tj T* '
      b'[(Al doilea rand cu ) -20 (K) 40 (erning in TJ si ) (litere romanesti: ) ] TJ T* '
      b'(\\200nc\\201 o dat\\201: \\202ase, \\204coal\\201, \\203ar\\201.) Tj ET\n'
      b'BT /F1 10 Tf 1 0 0 1 300 500 Tm (Text mutat cu Tm la dreapta.) Tj ET\n')
p2 = (b'BT /F2 11 Tf 72 720 Td 13 TL (Pagina a doua, scrisa cu Courier.) Tj '
      b"(Rand nou cu apostroful operator.) ' "
      b'2 1 (Rand nou cu ghilimele operator.) " ET\n'
      b'q 2 0 0 2 0 0 cm BT /F1 9 Tf 36 300 Td (Text marit de cm de doua ori.) Tj ET Q\n')
enc = b'<< /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [128 /Icircumflex /abreve /scommaaccent /tcommaaccent /Scommaaccent] >>'
objs = [
    b'<< /Type /Catalog /Pages 2 0 R >>',
    b'<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 595 842] /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>',
    b'<< /Type /Page /Parent 2 0 R /Contents 7 0 R >>',
    b'<< /Type /Page /Parent 2 0 R /Contents 8 0 R >>',
    b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding 9 0 R >>',
    b'<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>',
    stream(p1),
    stream(p2, compress=True),
    enc,
    b'<< /Title (Proba simpla) /Producer (fa-pdf-proba.py) >>',
]
simplu = classic(objs)
open(os.path.join(out, 'simplu.pdf'), 'wb').write(simplu)
open(os.path.join(out, 'reparat.pdf'), 'wb').write(classic(objs, bad_startxref=True))
open(os.path.join(out, 'parola.pdf'), 'wb').write(classic(objs, extra_trailer=b'/Encrypt << /Filter /Standard /V 1 /R 2 /O <00> /U <00> /P -4 >> '))
open(os.path.join(out, 'stricat.pdf'), 'wb').write(b'%PDF-1.4\n' + bytes(range(256)) * 8 + b'\n%%EOF\n')

# 2. comprimat.pdf: PDF 1.5, xref stream (predictor 12), object stream, Type0 Identity-H font with ToUnicode.
text = 'Document comprimat: ăâîșț ĂÂÎȘȚ și un rând nou.'
cids = {ch: 3 + i for i, ch in enumerate(sorted(set(text + 'Al doilea rând, cu bfrange: ABCDEFG.')))}
def enc2(s):
    return ''.join('%04X' % cids[c] for c in s).encode()
content = (b'BT /F1 14 Tf 72 760 Td <' + enc2(text) + b'> Tj 0 -20 Td <' + enc2('Al doilea rând, cu bfrange: ABCDEFG.') + b'> Tj ET\n')
chars = sorted(cids.items(), key=lambda kv: kv[1])
bfchar = b''.join(b'<%04X> <%s>\n' % (cid, ch.encode('utf-16-be').hex().upper().encode()) for ch, cid in chars if ch not in 'ABCDEFG')
abc = [cids[c] for c in 'ABCDEFG']
assert abc == list(range(abc[0], abc[0] + 7))
cmap = (b'/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n/CMapName /Proba def\n'
        b'1 begincodespacerange <0000> <FFFF> endcodespacerange\n'
        b'%d beginbfchar\n' % (len(chars) - 7) + bfchar + b'endbfchar\n'
        b'1 beginbfrange\n<%04X> <%04X> <0041>\nendbfrange\nendcmap CMapName currentdict /CMap defineresource pop end end\n' % (abc[0], abc[-1]))
widths = b' '.join(b'%d [%d]' % (cid, 500) for _, cid in chars)
in_objstm = {  # objects kept in the object stream (number -> body)
    1: b'<< /Type /Catalog /Pages 2 0 R >>',
    2: b'<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    3: b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>',
    5: b'<< /Type /Font /Subtype /Type0 /BaseFont /ProbaSans /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>',
    6: b'<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ProbaSans /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 600 /W [' + widths + b'] >>',
}
b = bytearray(b'%PDF-1.5\n%\xe2\xe3\xcf\xd3\n')
offs = {}
def put(n, body):
    offs[n] = len(b)
    b.extend(b'%d 0 obj\n' % n + body + b'\nendobj\n')
put(4, stream(content, compress=True))
put(7, stream(cmap, compress=True))
head = b' '.join(b'%d %d' % (n, 0) for n in in_objstm)  # offsets filled below
parts, pos = [], 0
for n, body in in_objstm.items():
    parts.append((n, pos))
    pos += len(body) + 1
head = b' '.join(b'%d %d' % (n, o) for n, o in parts) + b'\n'
objstm_data = head + b'\n'.join(in_objstm.values()) + b'\n'
put(8, b'<< /Type /ObjStm /N %d /First %d /Length %d /Filter /FlateDecode >>\nstream\n' % (len(in_objstm), len(head), len(zlib.compress(objstm_data))) + zlib.compress(objstm_data) + b'\nendstream')
xref_at = len(b)
rows = [(0, 0, 65535)]
for n in range(1, 10):
    if n in in_objstm:
        rows.append((2, 8, list(in_objstm).index(n)))
    elif n in offs:
        rows.append((1, offs[n], 0))
    elif n == 9:
        rows.append((1, xref_at, 0))
    else:
        rows.append((0, 0, 0))
raw = b''.join(bytes([t]) + o.to_bytes(4, 'big') + g.to_bytes(2, 'big') for t, o, g in rows)
# PNG "Up" predictor rows (predictor 12), as most writers do.
rowlen, prev, pred = 7, bytes(7), bytearray()
for i in range(0, len(raw), rowlen):
    r = raw[i:i + rowlen]
    pred += b'\x02' + bytes((r[k] - prev[k]) & 0xFF for k in range(rowlen))
    prev = r
z = zlib.compress(bytes(pred))
b.extend(b'9 0 obj\n<< /Type /XRef /Size 10 /Root 1 0 R /W [1 4 2] /Filter /FlateDecode /DecodeParms << /Columns 7 /Predictor 12 >> /Length %d >>\nstream\n' % len(z) + z + b'\nendstream\nendobj\n')
b.extend(b'startxref\n%d\n%%%%EOF\n' % xref_at)
open(os.path.join(out, 'comprimat.pdf'), 'wb').write(bytes(b))

# 3. gs.pdf: made by Ghostscript (ps2pdf) from PostScript: what a real writer produces.
ps = """%!PS
/Times-Roman findfont 20 scalefont setfont 72 720 moveto (Pagina facuta de Ghostscript) show
/Helvetica findfont 12 scalefont setfont
72 690 moveto (Un paragraf scurt, scris cu fontul Helvetica.) show
72 674 moveto (Al doilea rand: numere 12345 si semne ,.;:!?) show
showpage
/Courier findfont 12 scalefont setfont 72 720 moveto (A doua pagina, Courier.) show
showpage
"""
subprocess.run(['gs', '-q', '-dNOPAUSE', '-dBATCH', '-dSAFER', '-sDEVICE=pdfwrite', '-dCompatibilityLevel=1.7', '-sOutputFile=' + os.path.join(out, 'gs.pdf'), '-'], input=ps.encode(), check=True)
print('probe PDF in', out, ':', sorted(os.listdir(out)))
