//! `Font` din `pdftext.py`: ToUnicode → `/Differences` (+ Symbol) → cp1252, lățimile, regula „un cod sursă de ≥ 4 cifre hex
//! face tot fontul pe 2 octeți”. Și `_fonturi` (fonturile unei resurse, ținute după numărul obiectului).

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use crate::doc::{float_py, int_py, Document};
use crate::obiect::{din_hex, O};
use crate::tabele::{CIFRE, GLIFE, SYMBOL};
use crate::{nesuportat, Eroare, Rez};

fn e(n: &'static str) -> Eroare {
    Eroare::Python(n)
}

pub struct Font {
    pub doi_octeti: bool,
    harta: BTreeMap<u128, String>,
    baza: BTreeMap<i128, String>,
    latimi: BTreeMap<i128, f64>,
    latime_implicita: f64,
}

/// `chr(n)`: peste 0x10FFFF → `ValueError`; un surogat singur nu se poate ține într-un `String` → limită.
fn chr(n: u32) -> Rez<char> {
    if n > 0x10ffff {
        return Err(e("ValueError"));
    }
    char::from_u32(n).ok_or_else(|| nesuportat("surogat Unicode singur într-un nume de glifă"))
}

fn hex4(s: &str) -> Option<u32> {
    if s.chars().all(|c| c.is_ascii_hexdigit()) { u32::from_str_radix(s, 16).ok() } else { None }
}

/// `_glifa(nume)`.
fn glifa(nume: &str) -> Rez<Option<String>> {
    if let Ok(i) = GLIFE.binary_search_by(|(k, _)| (*k).cmp(nume)) {
        return Ok(Some(String::from(GLIFE[i].1)));
    }
    if nume.chars().count() == 1 {
        return Ok(Some(String::from(nume)));
    }
    if let Some(i) = CIFRE.iter().position(|c| *c == nume) {
        return Ok(Some(alloc::format!("{}", i)));
    }
    if let Some(r) = nume.strip_prefix("uni") {
        if !r.is_empty() && r.len() % 4 == 0 && r.chars().all(|c| c.is_ascii_hexdigit()) {
            let mut o = String::new();
            for k in (0..r.len()).step_by(4) {
                o.push(chr(hex4(&r[k..k + 4]).unwrap())?);
            }
            return Ok(Some(o));
        }
    }
    if let Some(r) = nume.strip_prefix('u') {
        if (4..=6).contains(&r.len()) && r.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(Some(String::from(chr(hex4(r).unwrap())?)));
        }
    }
    Ok(None)
}

/// `_e_symbol`: `(?:[A-Z]{6}\+)?Symbol(?:MT)?(?:,.*|-.*)?` pe tot numele (`.` fără `\n`).
fn e_symbol(n: &O) -> bool {
    let Some(s) = n.text() else { return false };
    let s = {
        let b = s.as_bytes();
        if b.len() >= 7 && b[..6].iter().all(|c| c.is_ascii_uppercase()) && b[6] == b'+' { &s[7..] } else { s }
    };
    let Some(r) = s.strip_prefix("Symbol") else { return false };
    let r = r.strip_prefix("MT").unwrap_or(r);
    r.is_empty() || ((r.starts_with(',') || r.starts_with('-')) && !r.contains('\n'))
}

/// `b.decode("utf-16-be")`; greșit → „”.
fn u16be(b: &[u8]) -> String {
    if b.len() % 2 == 1 {
        return String::new();
    }
    let u: Vec<u16> = b.chunks(2).map(|p| ((p[0] as u16) << 8) | p[1] as u16).collect();
    match String::from_utf16(&u) {
        Ok(s) => s,
        Err(_) => String::new(),
    }
}

/// `int(hex, 16)` (fără limită în Python; aici 128 de biți, altfel limită).
fn hex_int(h: &[u8]) -> Rez<u128> {
    let t: &[u8] = {
        let z = h.iter().position(|&c| c != b'0').unwrap_or(h.len());
        &h[z..]
    };
    if t.len() > 32 {
        return Err(nesuportat("cod ToUnicode peste 128 de biți"));
    }
    let mut v = 0u128;
    for &c in t {
        v = v * 16 + (c as char).to_digit(16).unwrap() as u128;
    }
    Ok(v)
}

fn e_hex(c: u8) -> bool {
    c.is_ascii_hexdigit()
}

fn s_alb(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// `re.findall(rb"<([0-9A-Fa-f]*)>", b)`.
fn hexuri(b: &[u8]) -> Vec<&[u8]> {
    let mut o = Vec::new();
    let mut p = 0;
    while p < b.len() {
        if b[p] == b'<' {
            let mut q = p + 1;
            while q < b.len() && e_hex(b[q]) {
                q += 1;
            }
            if q < b.len() && b[q] == b'>' {
                o.push(&b[p + 1..q]);
                p = q + 1;
                continue;
            }
        }
        p += 1;
    }
    o
}

/// `re.findall(rb"<inceput>(.*?)<sfarsit>", d, re.S)`.
fn blocuri<'d>(d: &'d [u8], inc: &[u8], sf: &[u8]) -> Vec<&'d [u8]> {
    let mut o = Vec::new();
    let mut p = 0;
    let cauta = |p: usize, x: &[u8]| d.get(p..).and_then(|r| r.windows(x.len()).position(|w| w == x)).map(|i| i + p);
    while let Some(i) = cauta(p, inc) {
        let a = i + inc.len();
        match cauta(a, sf) {
            Some(j) => {
                o.push(&d[a..j]);
                p = j + sf.len();
            }
            None => break,
        }
    }
    o
}

impl Font {
    pub fn nou(doc: &Document, dic: &O) -> Rez<Font> {
        let mut f = Font { doi_octeti: false, harta: BTreeMap::new(), baza: BTreeMap::new(), latimi: BTreeMap::new(), latime_implicita: 500.0 };
        let sub = doc.ia(dic, "Subtype");
        let enc = doc.ia(dic, "Encoding");
        if sub.este("Type0") {
            f.doi_octeti = true;
            let desc = doc.ia(dic, "DescendantFonts");
            let d0 = match desc {
                O::Lista(l) if !l.is_empty() => doc.rezolva(&l[0]),
                _ => &O::Nul,
            };
            if let O::Dict(_) = d0 {
                let dw = doc.ia(d0, "DW");
                f.latime_implicita = if dw.adevarat() { float_py(dw)? } else { 1000.0 };
                let w: &[O] = match doc.ia(d0, "W") {
                    O::Lista(l) => l,
                    x if !x.adevarat() => &[],
                    // un dicționar: `w[0]` → KeyError (cheile sunt texte); un text: literele nu sunt numere, nu schimbă nimic
                    O::Dict(_) => return Err(e("KeyError")),
                    O::Nume(_) | O::Op(_) => &[],
                    // un șir: octeții sunt întregi, luați câte trei (a b lățime), ca în Python
                    O::Sir(b) => {
                        let mut k = 0;
                        while k + 2 < b.len() {
                            let (a, bb, c) = (b[k] as i128, b[k + 1] as i128, b[k + 2] as f64);
                            let mut j = a;
                            while j <= bb {
                                f.latimi.insert(j, c);
                                j += 1;
                            }
                            k += 3;
                        }
                        &[]
                    }
                    _ => return Err(e("TypeError")),
                };
                let mut k = 0;
                while k < w.len() {
                    let a = doc.rezolva(&w[k]);
                    let b = if k + 1 < w.len() { doc.rezolva(&w[k + 1]) } else { &O::Nul };
                    if let O::Lista(bl) = b {
                        for (j, x) in bl.iter().enumerate() {
                            let x = doc.rezolva(x);
                            if let Some(v) = x.numar() {
                                f.latimi.insert(int_py(a)? + j as i128, v);
                            }
                        }
                        k += 2;
                    } else if k + 2 < w.len() {
                        let c = doc.rezolva(&w[k + 2]);
                        if let (Some(a), Some(b), Some(c)) = (a.intreg(), b.intreg(), c.numar()) {
                            if b - a < 70000 {
                                let mut j = a;
                                while j <= b {
                                    f.latimi.insert(j, c);
                                    j += 1;
                                }
                            }
                        }
                        k += 3;
                    } else {
                        break;
                    }
                }
            }
        } else {
            let first = doc.ia(dic, "FirstChar");
            let w = doc.ia(dic, "Widths");
            if let (Some(first), O::Lista(w)) = (first.intreg(), w) {
                for (j, x) in w.iter().enumerate() {
                    if let Some(v) = doc.rezolva(x).numar() {
                        f.latimi.insert(first + j as i128, v);
                    }
                }
            }
            let fd = doc.ia(dic, "FontDescriptor");
            let mw = if matches!(fd, O::Dict(_)) { doc.ia(fd, "MissingWidth") } else { &O::Nul };
            if mw.numar().is_some() && mw.adevarat() {
                f.latime_implicita = mw.numar().unwrap();
            } else if !f.latimi.is_empty() {
                let mut v: Vec<f64> = f.latimi.values().copied().collect();
                v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
                f.latime_implicita = v[v.len() / 2];
            }
        }
        if !sub.este("Type0") && e_symbol(doc.ia(dic, "BaseFont")) {
            let fara_baza = match enc {
                O::Nul => true,
                O::Dict(_) => matches!(enc.get("BaseEncoding"), None | Some(O::Nul)),
                _ => false,
            };
            if fara_baza {
                for (c, t) in SYMBOL {
                    f.baza.insert(*c as i128, String::from(*t));
                }
            }
        }
        if let O::Dict(_) = enc {
            let dif = doc.ia(enc, "Differences");
            let mut cod: i128 = 0;
            match dif {
                O::Lista(l) => {
                    for x in l {
                        if let Some(n) = x.intreg() {
                            cod = n;
                        } else if let O::Nume(nm) = x {
                            if let Some(g) = glifa(nm)? {
                                f.baza.insert(cod, g);
                            }
                            cod += 1;
                        }
                    }
                }
                x if !x.adevarat() => {}
                O::Sir(_) => return Err(nesuportat("/Differences ca șir")),
                O::Dict(_) | O::Nume(_) | O::Op(_) => {}
                _ => return Err(e("TypeError")),
            }
        }
        if let Some(O::Ref(n)) = dic.get("ToUnicode") {
            if doc.are_flux(*n) {
                match doc.flux(*n) {
                    Ok(d) => f.cmap(&d)?,
                    Err(x @ Eroare::Necitit(_)) | Err(x @ Eroare::Python("error")) => drop(x),
                    Err(x) => return Err(x),
                }
            }
        }
        Ok(f)
    }

    fn cmap(&mut self, d: &[u8]) -> Rez<()> {
        for bloc in blocuri(d, b"beginbfchar", b"endbfchar") {
            let hx = hexuri(bloc);
            let mut k = 0;
            while k + 1 < hx.len() {
                if hx[k].len() >= 4 {
                    self.doi_octeti = true;
                }
                let v = u16be(&din_hex(hx[k + 1]).ok_or(e("ValueError"))?);
                let c = hex_int(if hx[k].is_empty() { b"0" } else { hx[k] })?;
                self.harta.insert(c, v);
                k += 2;
            }
        }
        for bloc in blocuri(d, b"beginbfrange", b"endbfrange") {
            // <([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*(<[0-9A-Fa-f]*>|\[[^\]]*\])
            let b = bloc;
            let mut p = 0;
            while p < b.len() {
                let pot = (|| -> Option<(usize, usize, usize, usize, usize, usize, usize)> {
                    let mut q = p;
                    let hex1 = |q: &mut usize| -> Option<(usize, usize)> {
                        if b.get(*q) != Some(&b'<') {
                            return None;
                        }
                        let s = *q + 1;
                        let mut r = s;
                        while r < b.len() && e_hex(b[r]) {
                            r += 1;
                        }
                        if r == s || b.get(r) != Some(&b'>') {
                            return None;
                        }
                        *q = r + 1;
                        Some((s, r))
                    };
                    let (a1, a2) = hex1(&mut q)?;
                    while q < b.len() && s_alb(b[q]) {
                        q += 1;
                    }
                    let (b1, b2) = hex1(&mut q)?;
                    while q < b.len() && s_alb(b[q]) {
                        q += 1;
                    }
                    let d1 = q;
                    match b.get(q) {
                        Some(b'<') => {
                            let mut r = q + 1;
                            while r < b.len() && e_hex(b[r]) {
                                r += 1;
                            }
                            if b.get(r) != Some(&b'>') {
                                return None;
                            }
                            Some((a1, a2, b1, b2, d1, r + 1, r + 1))
                        }
                        Some(b'[') => {
                            let r = b[q + 1..].iter().position(|&c| c == b']')? + q + 1;
                            Some((a1, a2, b1, b2, d1, r + 1, r + 1))
                        }
                        _ => None,
                    }
                })();
                let Some((a1, a2, b1, b2, d1, d2, capat)) = pot else {
                    p += 1;
                    continue;
                };
                p = capat;
                let a = hex_int(&b[a1..a2])?;
                let bb = hex_int(&b[b1..b2])?;
                if a2 - a1 >= 4 {
                    self.doi_octeti = true;
                }
                let dst = &b[d1..d2];
                if dst[0] == b'[' {
                    for (k, hx) in hexuri(dst).into_iter().enumerate() {
                        let v = u16be(&din_hex(hx).ok_or(e("ValueError"))?);
                        self.harta.insert(a + k as u128, v);
                    }
                } else {
                    let baza = din_hex(&dst[1..dst.len() - 1]).ok_or(e("ValueError"))?;
                    if (bb as i128 - a as i128) > 65535 || baza.is_empty() {
                        continue;
                    }
                    if bb < a {
                        continue;
                    }
                    for k in 0..=(bb - a) {
                        // int.from_bytes(baza) + k, înapoi pe len(baza) octeți (peste → OverflowError)
                        let mut v = baza.clone();
                        let mut t = k;
                        for x in v.iter_mut().rev() {
                            let s = *x as u128 + (t & 0xff);
                            *x = (s & 0xff) as u8;
                            t = (t >> 8) + (s >> 8);
                        }
                        if t != 0 {
                            return Err(e("OverflowError"));
                        }
                        self.harta.insert(a + k, u16be(&v));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn coduri(&self, s: &[u8]) -> Vec<u32> {
        if self.doi_octeti {
            s.chunks_exact(2).map(|p| ((p[0] as u32) << 8) | p[1] as u32).collect()
        } else {
            s.iter().map(|&c| c as u32).collect()
        }
    }

    pub fn latime(&self, c: u32) -> f64 {
        *self.latimi.get(&(c as i128)).unwrap_or(&self.latime_implicita)
    }

    pub fn un_cod(&self, c: u32) -> String {
        if self.doi_octeti {
            return self.harta.get(&(c as u128)).cloned().unwrap_or_default();
        }
        if let Some(t) = self.harta.get(&(c as u128)) {
            return t.clone();
        }
        if let Some(t) = self.baza.get(&(c as i128)) {
            return t.clone();
        }
        String::from(crate::py::cp1252((c & 0xff) as u8))
    }
}

/// `_fonturi(doc, res, cache)`: (numele din resursă, fontul).
pub fn fonturi(doc: &Document, res: &O, cache: &mut BTreeMap<i128, Rc<Font>>) -> Rez<Vec<(String, Rc<Font>)>> {
    let mut rez: Vec<(String, Rc<Font>)> = Vec::new();
    if let O::Dict(_) = res {
        let f = doc.ia(res, "Font");
        let lista: &[(String, O)] = match f {
            O::Dict(d) => d,
            x if !x.adevarat() => &[],
            _ => return Err(e("AttributeError")),
        };
        for (nume, r) in lista {
            let cheie = if let O::Ref(n) = r { Some(*n) } else { None };
            if let Some(c) = cheie {
                if let Some(x) = cache.get(&c) {
                    rez.push((nume.clone(), x.clone()));
                    continue;
                }
            }
            let fd = doc.rezolva(r);
            if let O::Dict(_) = fd {
                let font = Rc::new(Font::nou(doc, fd)?);
                if let Some(c) = cheie {
                    cache.insert(c, font.clone());
                }
                rez.push((nume.clone(), font));
            }
        }
    }
    Ok(rez)
}
