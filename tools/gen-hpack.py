#!/usr/bin/env python3
"""P6-TUF-125: writes user/src/hpack_tabel.rs from the text of RFC 7541 (HPACK): the static table (Appendix A) and the
Huffman code (Appendix B). Both are data of the RFC.
  tools/gen-hpack.py rfc7541.txt        (the text from https://www.rfc-editor.org/rfc/rfc7541.txt)"""
import os, re, sys

text = open(sys.argv[1]).read()
codes = {}
for m in re.finditer(r"\(\s*(\d+)\)\s+\|[01|]+\s+([0-9a-f]+)\s+\[\s*(\d+)\]", text):
    codes[int(m.group(1))] = (int(m.group(2), 16), int(m.group(3)))
m = re.search(r"EOS \(256\)\s+\|[01|]+\s+([0-9a-f]+)\s+\[\s*(\d+)\]", text)
codes[256] = (int(m.group(1), 16), int(m.group(2)))
assert len(codes) == 257 and sum(2.0 ** -l for _, l in codes.values()) == 1.0, "the Huffman code is not complete"
part = text[text.index("Appendix A.  Static Table Definition"):text.index("Appendix B.  Huffman Code")]
static = [(m.group(2), m.group(3)) for m in re.finditer(r"\|\s*(\d+)\s*\|\s*(\S+)\s*\|\s*(.*?)\s*\|", part)]
assert len(static) == 61 and static[0] == (":authority", "") and static[60][0] == "www-authenticate"

out = ["//! Written by tools/gen-hpack.py from the text of RFC 7541: the static table (Appendix A) and the Huffman code",
       "//! (Appendix B). Data of the RFC; do not edit by hand.", "",
       "/// The 61 entries of the static table (index 1 = the first).",
       "pub const STATIC: [(&str, &str); 61] = ["]
out += [f'    ("{n}", "{v}"),' for n, v in static]
out += ["];", "", "/// The code of each symbol (256 = EOS): (code, length in bits).", "pub const HUFFMAN: [(u32, u8); 257] = ["]
row = []
for i in range(257):
    row.append(f"(0x{codes[i][0]:x}, {codes[i][1]})")
    if len(row) == 8 or i == 256:
        out.append("    " + ", ".join(row) + ",")
        row = []
out.append("];")
dest = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "user", "src", "hpack_tabel.rs")
open(dest, "w").write("\n".join(out) + "\n")
print("scris:", os.path.normpath(dest))
