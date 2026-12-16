#!/usr/bin/env python3
"""P6-TUF-96: writes the presentation the `diapozitive` scenario opens on the OS, made here and not by the program
that reads it: tests/disk/diapozitive/prezentari/proba.pptx.

The XML is written by hand after the public format (ECMA-376 PresentationML / DrawingML / OPC). Fixed dates inside
the zip, so running it again gives the same bytes. The JPEG is the project's own test picture
(tests/disk/prezentare/poze/b-color.jpg); the PNG is made here (four coloured quarters).

What is inside (tools/after-diapozitive.sh checks the drawn pixels, kernel/src/main.rs the text):
  1  layout "Titlu" (dark blue background of its own, no master shapes): "Cyber Universe OS" /
     "Prezentare de probă: ă â î ș ț"
  2  layout "Titlu și conținut": a list with two levels, bold / italic / underlined / red runs, a paragraph without
     bullet, two numbered ones; the text shrunk to 90 % (normAutofit); the master's orange bar at the bottom
  3  layout "Gol": red rectangle, ellipse (theme accent 1 at 75 % light), rounded rectangle with white text from
     the shape style, a line, a group drawn twice as large, a PNG and a JPEG
  4  layout "Doar titlu", own light grey background: a 3 x 3 table (header + banded rows), speaker notes
  5  hidden: "Diapozitivă ascunsă"
"""
import os
import struct
import sys
import zipfile
import zlib

STAMP = (2026, 12, 16, 12, 0, 0)
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "tests/disk/diapozitive/prezentari/proba.pptx")

NS = ('xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" '
      'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" '
      'xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"')
HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/"
CT = "application/vnd.openxmlformats-officedocument."
EMU = 914400  # an inch


def png(w, h, quarters):
    raw = b""
    for y in range(h):
        row = b"\x00"
        for x in range(w):
            q = (1 if x >= w // 2 else 0) + (2 if y >= h // 2 else 0)
            row += bytes(quarters[q])
        raw += row

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def rels(items):
    body = "".join(f'<Relationship Id="{i}" Type="{REL}{t}" Target="{target}"/>' for i, t, target in items)
    return HEAD + f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>'


def xfrm(x, y, w, h, tag="a:xfrm", extra=""):
    return f'<{tag}{extra}><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></{tag}>'


def nv(kind, i, name, ph=""):
    inner = {"sp": "<p:cNvSpPr/>", "pic": '<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr>',
             "cxnSp": "<p:cNvCxnSpPr/>", "grpSp": "<p:cNvGrpSpPr/>", "graphicFrame": "<p:cNvGraphicFramePr/>"}[kind]
    return f'<p:nv{kind[0].upper() + kind[1:]}Pr><p:cNvPr id="{i}" name="{name}"/>{inner}<p:nvPr>{ph}</p:nvPr></p:nv{kind[0].upper() + kind[1:]}Pr>'


def ph(t=None, idx=None):
    a = (f' type="{t}"' if t else "") + (f' idx="{idx}"' if idx is not None else "")
    return f"<p:ph{a}/>"


def run(text, **k):
    a = ""
    for key in ("sz", "b", "i", "u"):
        if key in k:
            a += f' {key}="{k[key]}"'
    fill = f'<a:solidFill><a:srgbClr val="{k["color"]}"/></a:solidFill>' if "color" in k else ""
    return f'<a:r><a:rPr lang="ro-RO"{a}>{fill}</a:rPr><a:t>{text}</a:t></a:r>'


def para(*runs, ppr=""):
    return f"<a:p>{ppr}{''.join(runs)}</a:p>"


def body(*paras, bodypr="<a:bodyPr/>"):
    return f"<p:txBody>{bodypr}<a:lstStyle/>{''.join(paras)}</p:txBody>"


def tree(*shapes):
    return ('<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>'
            '<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>'
            + "".join(shapes) + "</p:spTree>")


def main():
    W, H = 12192000, 6858000
    theme = HEAD + f'''<a:theme {NS} name="Proba"><a:themeElements><a:clrScheme name="Proba">
<a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>
<a:dk2><a:srgbClr val="1F3864"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2>
<a:accent1><a:srgbClr val="2E75B6"/></a:accent1><a:accent2><a:srgbClr val="C55A11"/></a:accent2>
<a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4>
<a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="548235"/></a:accent6>
<a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme>
<a:fontScheme name="Proba"><a:majorFont><a:latin typeface="Calibri Light"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
<a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme>
<a:fmtScheme name="Proba"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
<a:lnStyleLst><a:ln w="6350"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="12700"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="19050"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
<a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
</a:fmtScheme></a:themeElements></a:theme>'''

    title_box = (838200, 365125, 10515600, 1325563)
    body_box = (838200, 1825625, 10515600, 4351338)
    bar = ('<p:sp>' + nv("sp", 7, "Bara") + '<p:spPr>' + xfrm(0, H - 365760, W, 365760)
           + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent2"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>')
    master = HEAD + f'''<p:sldMaster {NS}><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg>''' + tree(
        '<p:sp>' + nv("sp", 2, "Titlu", ph("title")) + '<p:spPr>' + xfrm(*title_box)
        + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>' + body(para(run("Titlu")), bodypr='<a:bodyPr anchor="ctr"/>') + '</p:sp>',
        '<p:sp>' + nv("sp", 3, "Text", ph("body", 1)) + '<p:spPr>' + xfrm(*body_box)
        + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>' + body(para(run("Text"))) + '</p:sp>',
        bar) + '''</p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/><p:sldLayoutId id="2147483650" r:id="rId2"/><p:sldLayoutId id="2147483651" r:id="rId3"/><p:sldLayoutId id="2147483652" r:id="rId4"/></p:sldLayoutIdLst>
<p:txStyles><p:titleStyle><a:lvl1pPr algn="l"><a:defRPr sz="4400" b="1"><a:solidFill><a:schemeClr val="tx2"/></a:solidFill></a:defRPr></a:lvl1pPr></p:titleStyle>
<p:bodyStyle><a:lvl1pPr marL="228600" indent="-228600"><a:buChar char="•"/><a:defRPr sz="2800"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:defRPr></a:lvl1pPr>
<a:lvl2pPr marL="685800" indent="-228600"><a:buChar char="–"/><a:defRPr sz="2400"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:defRPr></a:lvl2pPr></p:bodyStyle>
<p:otherStyle><a:lvl1pPr><a:defRPr sz="1800"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:defRPr></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>'''

    def layout(name, kind, shapes, extra="", bg=""):
        return HEAD + f'<p:sldLayout {NS} type="{kind}"{extra}><p:cSld name="{name}">{bg}' + tree(*shapes) + '</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>'

    lay_title = layout("Titlu", "title", [
        '<p:sp>' + nv("sp", 2, "Titlu", ph("ctrTitle")) + '<p:spPr>' + xfrm(1524000, 1122363, 9144000, 2387600) + '</p:spPr>'
        + '<p:txBody><a:bodyPr anchor="b"/><a:lstStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="6000"><a:solidFill><a:schemeClr val="bg1"/></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>'
        + para(run("Titlul")) + '</p:txBody></p:sp>',
        '<p:sp>' + nv("sp", 3, "Subtitlu", ph("subTitle", 1)) + '<p:spPr>' + xfrm(1524000, 3602038, 9144000, 1655762) + '</p:spPr>'
        + '<p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr marL="0" indent="0" algn="ctr"><a:buNone/><a:defRPr sz="2400"><a:solidFill><a:schemeClr val="lt2"/></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>'
        + para(run("Subtitlul")) + '</p:txBody></p:sp>'],
        extra=' showMasterSp="0"', bg='<p:bg><p:bgPr><a:solidFill><a:schemeClr val="tx2"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>')
    lay_content = layout("Titlu și conținut", "obj", [
        '<p:sp>' + nv("sp", 2, "Titlu", ph("title")) + '<p:spPr/>' + body(para(run("Titlul"))) + '</p:sp>',
        '<p:sp>' + nv("sp", 3, "Continut", ph(None, 1)) + '<p:spPr/>' + body(para(run("Textul"))) + '</p:sp>'])
    lay_blank = layout("Gol", "blank", [])
    lay_title_only = layout("Doar titlu", "titleOnly", [
        '<p:sp>' + nv("sp", 2, "Titlu", ph("title")) + '<p:spPr/>' + body(para(run("Titlul"))) + '</p:sp>'])

    def slide(shapes, bg="", extra=""):
        return HEAD + f'<p:sld {NS}{extra}><p:cSld>{bg}' + tree(*shapes) + '</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>'

    s1 = slide([
        '<p:sp>' + nv("sp", 2, "Titlu 1", ph("ctrTitle")) + '<p:spPr/>' + body(para(run("Cyber Universe OS"))) + '</p:sp>',
        '<p:sp>' + nv("sp", 3, "Subtitlu 2", ph("subTitle", 1)) + '<p:spPr/>' + body(para(run("Prezentare de probă: ă â î ș ț"))) + '</p:sp>'])
    s2 = slide([
        '<p:sp>' + nv("sp", 2, "Titlu 1", ph("title")) + '<p:spPr/>' + body(para(run("Ce face programul"))) + '</p:sp>',
        '<p:sp>' + nv("sp", 3, "Continut 2", ph(None, 1)) + '<p:spPr/>' + body(
            para(run("Citește fișierele .pptx")),
            para(run("scrise de la zero, după standardul public"), ppr='<a:pPr lvl="1"/>'),
            para(run("Text "), run("îngroșat", b="1"), run(", "), run("înclinat", i="1"), run(", "), run("subliniat", u="sng"),
                 run(" și "), run("roșu", color="FF0000")),
            para(run("Un rând fără bulină"), ppr='<a:pPr marL="0" indent="0"><a:buNone/></a:pPr>'),
            para(run("primul pas"), ppr='<a:pPr marL="457200" indent="-457200"><a:buAutoNum type="arabicPeriod"/></a:pPr>'),
            para(run("al doilea pas"), ppr='<a:pPr marL="457200" indent="-457200"><a:buAutoNum type="arabicPeriod"/></a:pPr>'),
            bodypr='<a:bodyPr><a:normAutofit fontScale="90000"/></a:bodyPr>') + '</p:sp>'])

    def sp(i, name, box, prst, fill, ln="", style="", text="", flip=""):
        return ('<p:sp>' + nv("sp", i, name) + '<p:spPr>' + xfrm(*box, extra=flip) + f'<a:prstGeom prst="{prst}"><a:avLst/></a:prstGeom>'
                + fill + ln + '</p:spPr>' + style + (text or body(bodypr='<a:bodyPr/>')) + '</p:sp>')

    style6 = ('<p:style><a:lnRef idx="2"><a:schemeClr val="accent6"><a:shade val="50000"/></a:schemeClr></a:lnRef>'
              '<a:fillRef idx="1"><a:schemeClr val="accent6"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent6"/></a:effectRef>'
              '<a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></p:style>')
    group = ('<p:grpSp>' + nv("grpSp", 20, "Grup") + '<p:grpSpPr><a:xfrm><a:off x="914400" y="5029200"/><a:ext cx="3657600" cy="914400"/>'
             '<a:chOff x="0" y="0"/><a:chExt cx="1828800" cy="457200"/></a:xfrm></p:grpSpPr>'
             + sp(21, "Verde", (0, 0, 914400, 457200), "rect", '<a:solidFill><a:srgbClr val="00B050"/></a:solidFill>', '<a:ln><a:noFill/></a:ln>')
             + sp(22, "Galben", (914400, 0, 914400, 457200), "rect", '<a:solidFill><a:srgbClr val="FFFF00"/></a:solidFill>', '<a:ln><a:noFill/></a:ln>')
             + '</p:grpSp>')

    def pic(i, name, rid, box):
        return ('<p:pic>' + nv("pic", i, name) + f'<p:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>'
                '<p:spPr>' + xfrm(*box) + '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>')

    s3 = slide([
        sp(2, "Rosu", (914400, 914400, 2 * EMU, 3 * EMU // 2), "rect", '<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>',
           '<a:ln w="38100"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln>'),
        sp(3, "Elipsa", (4 * EMU, EMU, 2 * EMU, 3 * EMU // 2), "ellipse",
           '<a:solidFill><a:schemeClr val="accent1"><a:lumMod val="75000"/></a:schemeClr></a:solidFill>', '<a:ln><a:noFill/></a:ln>'),
        sp(4, "Rotunjit", (914400, 3 * EMU, 5 * EMU, EMU), "roundRect", "", "", style6,
           body(para(run("Rotunjit", sz="2400"), ppr='<a:pPr algn="ctr"/>'), bodypr='<a:bodyPr anchor="ctr"/>')),
        '<p:cxnSp>' + nv("cxnSp", 5, "Linie") + '<p:spPr>' + xfrm(7 * EMU, EMU, EMU, 4 * EMU, extra=' flipV="1"')
        + '<a:prstGeom prst="line"><a:avLst/></a:prstGeom><a:ln w="57150"><a:solidFill><a:srgbClr val="7030A0"/></a:solidFill></a:ln></p:spPr></p:cxnSp>',
        group,
        pic(6, "Poza PNG", "rId2", (8 * EMU + 457200, EMU // 2, 3 * EMU, 9 * EMU // 4)),
        pic(7, "Poza JPEG", "rId3", (8 * EMU + 457200, 3 * EMU + EMU // 2, 3 * EMU, 2 * EMU))])

    def cell(text, b=False):
        return f'<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{para(run(text, **({"b": "1"} if b else {})))}</a:txBody><a:tcPr/></a:tc>'
    rows = [("Produs", "Cantitate", "Preț"), ("Șurub", "100", "0,50 lei"), ("Piuliță", "250", "0,30 lei")]
    table = ('<p:graphicFrame>' + nv("graphicFrame", 3, "Tabel") + xfrm(838200, 1825625, 9144000, 1483360, tag="p:xfrm")
             + '<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl>'
             '<a:tblPr firstRow="1" bandRow="1"><a:tableStyleId>{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}</a:tableStyleId></a:tblPr>'
             '<a:tblGrid><a:gridCol w="4572000"/><a:gridCol w="2286000"/><a:gridCol w="2286000"/></a:tblGrid>'
             + "".join('<a:tr h="494453">' + "".join(cell(c) for c in r) + '</a:tr>' for r in rows)
             + '</a:tbl></a:graphicData></a:graphic></p:graphicFrame>')
    s4 = slide([
        '<p:sp>' + nv("sp", 2, "Titlu 1", ph("title")) + '<p:spPr/>' + body(para(run("Tabel"))) + '</p:sp>', table],
        bg='<p:bg><p:bgPr><a:solidFill><a:srgbClr val="F2F2F2"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>')
    s5 = slide(['<p:sp>' + nv("sp", 2, "Titlu 1", ph("title")) + '<p:spPr/>' + body(para(run("Diapozitivă ascunsă"))) + '</p:sp>'], extra=' show="0"')
    notes4 = HEAD + f'<p:notes {NS}><p:cSld>' + tree(
        '<p:sp>' + nv("sp", 2, "Notite", ph("body", 1)) + '<p:spPr/>' + body(para(run("Notițe pentru vorbitor: prețurile sunt fără TVA."))) + '</p:sp>') + '</p:cSld></p:notes>'

    pres = HEAD + f'''<p:presentation {NS} saveSubsetFonts="1"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>
<p:sldIdLst>''' + "".join(f'<p:sldId id="{256 + i}" r:id="rId{2 + i}"/>' for i in range(5)) + f'''</p:sldIdLst>
<p:sldSz cx="{W}" cy="{H}"/><p:notesSz cx="6858000" cy="9144000"/>
<p:defaultTextStyle><a:lvl1pPr><a:defRPr sz="1800"/></a:lvl1pPr></p:defaultTextStyle></p:presentation>'''

    jpeg = open(os.path.join(ROOT, "tests/disk/prezentare/poze/b-color.jpg"), "rb").read()
    quarters = png(40, 30, [(255, 0, 0), (0, 176, 80), (0, 112, 192), (255, 192, 0)])

    parts = {
        "[Content_Types].xml": HEAD + '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
        '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
        '<Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>'
        '<Default Extension="jpeg" ContentType="image/jpeg"/>'
        f'<Override PartName="/ppt/presentation.xml" ContentType="{CT}presentationml.presentation.main+xml"/>'
        f'<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="{CT}presentationml.slideMaster+xml"/>'
        + "".join(f'<Override PartName="/ppt/slideLayouts/slideLayout{i}.xml" ContentType="{CT}presentationml.slideLayout+xml"/>' for i in range(1, 5))
        + "".join(f'<Override PartName="/ppt/slides/slide{i}.xml" ContentType="{CT}presentationml.slide+xml"/>' for i in range(1, 6))
        + f'<Override PartName="/ppt/notesSlides/notesSlide1.xml" ContentType="{CT}presentationml.notesSlide+xml"/>'
        f'<Override PartName="/ppt/theme/theme1.xml" ContentType="{CT}theme+xml"/></Types>',
        "_rels/.rels": rels([("rId1", "officeDocument", "ppt/presentation.xml")]),
        "ppt/presentation.xml": pres,
        "ppt/_rels/presentation.xml.rels": rels([("rId1", "slideMaster", "slideMasters/slideMaster1.xml")]
                                                + [(f"rId{2 + i}", "slide", f"slides/slide{1 + i}.xml") for i in range(5)]
                                                + [("rId7", "theme", "theme/theme1.xml")]),
        "ppt/theme/theme1.xml": theme,
        "ppt/slideMasters/slideMaster1.xml": master,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels": rels([(f"rId{i}", "slideLayout", f"../slideLayouts/slideLayout{i}.xml") for i in range(1, 5)]
                                                             + [("rId5", "theme", "../theme/theme1.xml")]),
        "ppt/slideLayouts/slideLayout1.xml": lay_title,
        "ppt/slideLayouts/slideLayout2.xml": lay_content,
        "ppt/slideLayouts/slideLayout3.xml": lay_blank,
        "ppt/slideLayouts/slideLayout4.xml": lay_title_only,
    }
    for i in range(1, 5):
        parts[f"ppt/slideLayouts/_rels/slideLayout{i}.xml.rels"] = rels([("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")])
    for i, (s, lay) in enumerate([(s1, 1), (s2, 2), (s3, 3), (s4, 4), (s5, 4)], 1):
        parts[f"ppt/slides/slide{i}.xml"] = s
        extra = []
        if i == 3:
            extra = [("rId2", "image", "../media/image1.png"), ("rId3", "image", "../media/image2.jpeg")]
        if i == 4:
            extra = [("rId2", "notesSlide", "../notesSlides/notesSlide1.xml")]
        parts[f"ppt/slides/_rels/slide{i}.xml.rels"] = rels([("rId1", "slideLayout", f"../slideLayouts/slideLayout{lay}.xml")] + extra)
    parts["ppt/notesSlides/notesSlide1.xml"] = notes4
    parts["ppt/notesSlides/_rels/notesSlide1.xml.rels"] = rels([("rId1", "slide", "../slides/slide4.xml")])
    parts["ppt/media/image1.png"] = quarters
    parts["ppt/media/image2.jpeg"] = jpeg

    out = sys.argv[1] if len(sys.argv) > 1 else OUT
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in parts.items():
            info = zipfile.ZipInfo(name, STAMP)
            info.compress_type = zipfile.ZIP_STORED if name.startswith("ppt/media/") else zipfile.ZIP_DEFLATED
            z.writestr(info, data.encode("utf-8") if isinstance(data, str) else data)
    print(out, os.path.getsize(out), "octeti")


if __name__ == "__main__":
    main()
