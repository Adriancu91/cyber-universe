#!/usr/bin/env python3
"""Generates src/unicode_props.rs: the code point sets behind \\p{...} in regular expressions.

Usage: python3 tools/gen_unicode_props.py <folder with the Unicode files>
Sources (Unicode 17.0.0, the version test262 e4a5a93b tests):
  https://www.unicode.org/Public/17.0.0/ucd/: Scripts.txt, ScriptExtensions.txt, extracted/DerivedGeneralCategory.txt,
  PropList.txt, DerivedCoreProperties.txt, emoji/emoji-data.txt, extracted/DerivedBinaryProperties.txt,
  DerivedNormalizationProps.txt, PropertyValueAliases.txt, PropertyAliases.txt
  https://www.unicode.org/Public/17.0.0/emoji/: emoji-sequences.txt, emoji-zwj-sequences.txt
Written by the Navigator agent (C-199); only the data comes from Unicode.
"""
import os
import sys

D = sys.argv[1]


def lines(name):
    for line in open(os.path.join(D, name), encoding="utf-8"):
        line = line.split("#", 1)[0].strip()
        if line:
            yield [f.strip() for f in line.split(";")]


def rng(field):
    if ".." in field:
        a, b = field.split("..")
        return int(a, 16), int(b, 16)
    v = int(field, 16)
    return v, v


def merge(rs):
    rs = sorted(rs)
    out = []
    for a, b in rs:
        if out and a <= out[-1][1] + 1:
            out[-1] = (out[-1][0], max(out[-1][1], b))
        else:
            out.append((a, b))
    return out


def subtract(rs, minus):
    out = []
    minus = merge(minus)
    for a, b in merge(rs):
        cur = a
        for c, d in minus:
            if d < cur or c > b:
                continue
            if c > cur:
                out.append((cur, c - 1))
            cur = max(cur, d + 1)
            if cur > b:
                break
        if cur <= b:
            out.append((cur, b))
    return out


def complement(rs):
    return subtract([(0, 0x10FFFF)], rs)


tables = {}  # canonical key -> ranges

# General_Category
gc = {}
for f in lines("DerivedGeneralCategory.txt"):
    gc.setdefault(f[1], []).append(rng(f[0]))
groups = {"L": "Lu Ll Lt Lm Lo", "LC": "Lu Ll Lt", "M": "Mn Mc Me", "N": "Nd Nl No", "P": "Pc Pd Ps Pe Pi Pf Po",
          "S": "Sm Sc Sk So", "Z": "Zs Zl Zp", "C": "Cc Cf Cs Co Cn"}
for g, members in groups.items():
    gc[g] = [r for m in members.split() for r in gc.get(m, [])]
for k, v in gc.items():
    tables["gc=" + k] = merge(v)

# Scripts and Script_Extensions
short_of = {}
long_of = {}
aliases = []
for f in lines("PropertyValueAliases.txt"):
    if f[0] == "sc":
        short_of[f[2]] = f[1]
        long_of[f[1]] = f[2]
        for a in f[1:]:
            aliases.append(("sc:" + a, "sc=" + f[2]))
            aliases.append(("scx:" + a, "scx=" + f[2]))
    elif f[0] == "gc":
        for a in f[1:]:
            aliases.append(("gc:" + a, "gc=" + f[1]))
sc = {}
for f in lines("Scripts.txt"):
    sc.setdefault(f[1], []).append(rng(f[0]))
sc["Unknown"] = complement([r for v in sc.values() for r in v])
listed = []
for f in lines("ScriptExtensions.txt"):
    listed.append((rng(f[0]), set(f[1].split())))
listed_ranges = [r for r, _ in listed]
for name in long_of.values():
    base = subtract(sc.get(name, []), listed_ranges)
    extra = [r for r, s in listed if short_of.get(name) in s]
    tables["sc=" + name] = merge(sc.get(name, []))
    tables["scx=" + name] = merge(base + extra)

# Binary properties
binary = {}
for fname in ["PropList.txt", "DerivedCoreProperties.txt", "emoji-data.txt", "DerivedBinaryProperties.txt", "DerivedNormalizationProps.txt"]:
    for f in lines(fname):
        if len(f) == 2:
            binary.setdefault(f[1], []).append(rng(f[0]))
binary["Any"] = [(0, 0x10FFFF)]
binary["ASCII"] = [(0, 0x7F)]
binary["Assigned"] = complement(gc["Cn"])
wanted = ["ASCII", "ASCII_Hex_Digit", "Alphabetic", "Any", "Assigned", "Bidi_Control", "Bidi_Mirrored", "Case_Ignorable", "Cased",
          "Changes_When_Casefolded", "Changes_When_Casemapped", "Changes_When_Lowercased", "Changes_When_NFKC_Casefolded",
          "Changes_When_Titlecased", "Changes_When_Uppercased", "Dash", "Default_Ignorable_Code_Point", "Deprecated", "Diacritic",
          "Emoji", "Emoji_Component", "Emoji_Modifier", "Emoji_Modifier_Base", "Emoji_Presentation", "Extended_Pictographic",
          "Extender", "Grapheme_Base", "Grapheme_Extend", "Hex_Digit", "IDS_Binary_Operator", "IDS_Trinary_Operator", "ID_Continue",
          "ID_Start", "Ideographic", "Join_Control", "Logical_Order_Exception", "Lowercase", "Math", "Noncharacter_Code_Point",
          "Pattern_Syntax", "Pattern_White_Space", "Quotation_Mark", "Radical", "Regional_Indicator", "Sentence_Terminal",
          "Soft_Dotted", "Terminal_Punctuation", "Unified_Ideograph", "Uppercase", "Variation_Selector", "White_Space",
          "XID_Continue", "XID_Start"]
prop_alias = {}
for f in lines("PropertyAliases.txt"):
    prop_alias[f[1]] = f[0]
for w in wanted:
    tables["bin=" + w] = merge(binary.get(w, []))
    aliases.append(("bin:" + w, "bin=" + w))
    if w in prop_alias and prop_alias[w] != w:
        aliases.append(("bin:" + prop_alias[w], "bin=" + w))
aliases.append(("bin:space", "bin=White_Space"))

# Properties of strings (v mode)
strprops = {}
for fname in ["emoji-sequences.txt", "emoji-zwj-sequences.txt"]:
    for f in lines(fname):
        kind = f[1]
        if ".." in f[0]:
            a, b = rng(f[0])
            seqs = [[c] for c in range(a, b + 1)]
        else:
            seqs = [[int(x, 16) for x in f[0].split()]]
        strprops.setdefault(kind, []).extend(seqs)
strprops["RGI_Emoji"] = [s for k in ["Basic_Emoji", "Emoji_Keycap_Sequence", "RGI_Emoji_Modifier_Sequence", "RGI_Emoji_Flag_Sequence",
                                     "RGI_Emoji_Tag_Sequence", "RGI_Emoji_ZWJ_Sequence"] for s in strprops.get(k, [])]
for k, seqs in strprops.items():
    singles = [(s[0], s[0]) for s in seqs if len(s) == 1]
    tables["str1=" + k] = merge(singles)

keys = sorted(tables)
index = {k: i for i, k in enumerate(keys)}
amap = sorted(set((a, index[t]) for a, t in aliases if t in index))
for k in keys:
    if k.startswith("str1="):
        amap.append(("str:" + k[5:], index[k]))
amap = sorted(set(amap))

out = ["// Generated by tools/gen_unicode_props.py from the Unicode 17.0.0 data files. Do not edit.", "",
       "/// The sets: flat [start, end, start, end, ...] inclusive ranges, sorted.",
       "pub static TABLES: &[&[u32]] = &["]
for k in keys:
    flat = ",".join("0x%X,0x%X" % (a, b) for a, b in tables[k])
    out.append("    &[" + flat + "], // " + k)
out.append("];")
out.append("")
out.append("/// \"gc:Lu\", \"sc:Latn\", \"scx:Latin\", \"bin:Alpha\", \"str:RGI_Emoji\" (single code points) -> index in TABLES; sorted.")
out.append("pub static KEYS: &[(&str, u16)] = &[")
for a, i in amap:
    out.append('    ("%s", %d),' % (a, i))
out.append("];")
out.append("")
out.append("/// Properties of strings: the sequences of two or more code points.")
out.append("pub static STRINGS: &[(&str, &[&[u32]])] = &[")
for k in sorted(strprops):
    seqs = [s for s in strprops[k] if len(s) > 1]
    body = ",".join("&[" + ",".join("0x%X" % c for c in s) + "]" for s in seqs)
    out.append('    ("%s", &[%s]),' % (k, body))
out.append("];")
open("src/unicode_props.rs", "w").write("\n".join(out) + "\n")
print(len(keys), "tables,", len(amap), "names")
