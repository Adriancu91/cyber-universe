//! `Document` din `pdftext.py`: obiectele găsite căutând `N G obj` în tot fișierul (fără `xref`), fluxurile, criptarea RC4
//! (R2–R4, parola de deschidere goală), fluxurile de obiecte și paginile.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::inflate::flate;
use crate::md5::{md5, rc4};
use crate::obiect::{din_hex, doar_hex, obiect, privire_e, O};
use crate::tabele::PAD;
use crate::{necitit, nesuportat, Eroare, Rez};

fn e(n: &'static str) -> Eroare {
    Eroare::Python(n)
}

/// `\s` din expresiile regulate pe octeți.
fn s_alb(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn cuvant_re(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// `d[a:b]` cu regulile de tăiere din Python (capete negative = de la sfârșit, apoi strânse între 0 și len).
pub fn felie(d: &[u8], a: i128, b: i128) -> &[u8] {
    let n = d.len() as i128;
    let f = |x: i128| -> usize {
        let x = if x < 0 { x + n } else { x };
        x.clamp(0, n) as usize
    };
    let (a, b) = (f(a), f(b));
    if a >= b { &[] } else { &d[a..b] }
}

/// `int(x)`.
pub fn int_py(x: &O) -> Rez<i128> {
    match x {
        O::Int(n) => Ok(*n),
        O::Bool(b) => Ok(*b as i128),
        O::Real(f) => {
            if f.is_nan() {
                Err(e("ValueError"))
            } else if f.is_infinite() {
                Err(e("OverflowError"))
            } else if f.abs() >= 1.0e37 {
                Err(nesuportat("int() pe un număr real foarte mare"))
            } else {
                Ok(*f as i128) // `as` taie spre zero, ca int()
            }
        }
        O::Nume(s) | O::Op(s) => {
            let t = crate::py::strip(s);
            if t.chars().any(|c| c as u32 > 0x7f) {
                return Err(e("ValueError"));
            }
            match crate::py::int_text(t.as_bytes()) {
                Some(Ok(n)) => Ok(n),
                Some(Err(())) => Err(nesuportat("int() pe un text cu un număr foarte mare")),
                None => Err(e("ValueError")),
            }
        }
        O::Sir(b) => {
            let t = trim_ascii(b);
            match crate::py::int_text(t) {
                Some(Ok(n)) => Ok(n),
                Some(Err(())) => Err(nesuportat("int() pe un șir cu un număr foarte mare")),
                None => Err(e("ValueError")),
            }
        }
        _ => Err(e("TypeError")),
    }
}

fn trim_ascii(b: &[u8]) -> &[u8] {
    let mut a = 0;
    let mut z = b.len();
    while a < z && s_alb(b[a]) {
        a += 1;
    }
    while z > a && s_alb(b[z - 1]) {
        z -= 1;
    }
    &b[a..z]
}

/// `float(x)`.
pub fn float_py(x: &O) -> Rez<f64> {
    match x {
        O::Int(n) => Ok(*n as f64),
        O::Bool(b) => Ok(*b as i128 as f64),
        O::Real(f) => Ok(*f),
        O::Nume(s) | O::Op(s) => {
            let t = crate::py::strip(s);
            if t.chars().any(|c| c as u32 > 0x7f) {
                return Err(e("ValueError"));
            }
            crate::py::float_text(t.as_bytes()).ok_or(e("ValueError"))
        }
        O::Sir(b) => crate::py::float_text(trim_ascii(b)).ok_or(e("ValueError")),
        _ => Err(e("TypeError")),
    }
}

/// `str(x)` pentru mesaje (`filtru necunoscut {f}`); ce nu știm scrie → limită.
fn str_py(x: &O) -> Rez<String> {
    Ok(match x {
        O::Nume(s) | O::Op(s) => s.clone(),
        O::Int(n) => format!("{}", n),
        O::Bool(b) => String::from(if *b { "True" } else { "False" }),
        O::Nul => String::from("None"),
        _ => return Err(nesuportat("str() pe o valoare ciudată, într-un mesaj")),
    })
}

/// `bytes(x)` (doar pe șiruri; restul e limită).
fn octeti(x: &O) -> Rez<Vec<u8>> {
    match x {
        O::Sir(b) => Ok(b.clone()),
        _ => Err(nesuportat("bytes() pe altceva decât un șir (în /Encrypt)")),
    }
}

pub struct Document<'a> {
    pub d: &'a [u8],
    /// Obiectele în ordinea în care Python le-a pus prima dată în `dict` (valoarea: ultima apariție).
    ordine: Vec<i128>,
    obiecte: BTreeMap<i128, O>,
    fluxuri: BTreeMap<i128, (usize, usize)>,
    cheie: Option<Vec<u8>>,
}

impl<'a> Document<'a> {
    pub fn nou(d: &'a [u8]) -> Rez<Self> {
        let mut doc = Document { d, ordine: Vec::new(), obiecte: BTreeMap::new(), fluxuri: BTreeMap::new(), cheie: None };
        doc.indexeaza();
        doc.criptare()?;
        doc.fluxuri_de_obiecte()?;
        Ok(doc)
    }

    fn pune(&mut self, nr: i128, v: O) {
        if self.obiecte.insert(nr, v).is_none() {
            self.ordine.push(nr);
        }
    }

    pub fn obiect(&self, nr: i128) -> Option<&O> {
        self.obiecte.get(&nr)
    }

    pub fn are_flux(&self, nr: i128) -> bool {
        self.fluxuri.contains_key(&nr)
    }

    /// `re.finditer(rb"(?<![0-9])(\d{1,7})\s+(\d{1,5})\s+obj\b", d)`: (numărul, capătul potrivirii).
    fn potriviri_obj(d: &[u8]) -> Vec<(i128, usize)> {
        let mut o = Vec::new();
        let mut p = 0;
        let cifre = |mut q: usize| {
            let s = q;
            while q < d.len() && d[q].is_ascii_digit() {
                q += 1;
            }
            (s, q)
        };
        let albe = |mut q: usize| {
            let s = q;
            while q < d.len() && s_alb(d[q]) {
                q += 1;
            }
            (s, q)
        };
        while p < d.len() {
            if d[p].is_ascii_digit() && (p == 0 || !d[p - 1].is_ascii_digit()) {
                let (a, b) = cifre(p);
                if b - a <= 7 {
                    let (w1, w2) = albe(b);
                    if w2 > w1 {
                        let (g1, g2) = cifre(w2);
                        if g2 > g1 && g2 - g1 <= 5 {
                            let (v1, v2) = albe(g2);
                            if v2 > v1 && d[v2..].starts_with(b"obj") && d.get(v2 + 3).map_or(true, |&c| !cuvant_re(c)) {
                                let mut nr = 0i128;
                                for &c in &d[a..b] {
                                    nr = nr * 10 + (c - b'0') as i128;
                                }
                                o.push((nr, v2 + 3));
                                p = v2 + 3;
                                continue;
                            }
                        }
                    }
                }
            }
            p += 1;
        }
        o
    }

    fn indexeaza(&mut self) {
        let d = self.d;
        for (nr, capat) in Self::potriviri_obj(d) {
            let (val, poz) = obiect(d, capat, None);
            // k = d.find(b"stream", poz, poz + 40)
            let sf_cautare = (poz + 40).min(d.len());
            let k = if poz <= sf_cautare { d[poz..sf_cautare].windows(6).position(|w| w == b"stream").map(|x| x + poz) } else { None };
            if let (O::Dict(_), Some(k)) = (&val, k) {
                if trim_ascii(&d[poz..k]).is_empty() {
                    let mut start = k + 6;
                    if d[start..].starts_with(b"\r\n") {
                        start += 2;
                    } else if d[start..].starts_with(b"\n") || d[start..].starts_with(b"\r") {
                        start += 1;
                    }
                    let mut sf: Option<i128> = None;
                    if let Some(l) = val.get("Length").and_then(|x| x.intreg()) {
                        let a = start as i128 + l;
                        let bucata = felie(d, a, a + 30);
                        let b = bucata.iter().position(|&c| !s_alb(c)).map_or(&bucata[bucata.len()..], |i| &bucata[i..]);
                        if b.starts_with(b"endstream") {
                            sf = Some(a);
                        }
                    }
                    let sf = match sf {
                        Some(x) => x,
                        None => {
                            let Some(mut x) = d[start..].windows(9).position(|w| w == b"endstream").map(|i| i + start) else {
                                continue;
                            };
                            while x > start && (d[x - 1] == b'\n' || d[x - 1] == b'\r') {
                                x -= 1;
                            }
                            x as i128
                        }
                    };
                    // d[start:sf], cu regulile lui Python pentru un `sf` negativ sau prea mare
                    let f = felie(d, start as i128, sf);
                    let st = if f.is_empty() { 0 } else { f.as_ptr() as usize - d.as_ptr() as usize };
                    self.fluxuri.insert(nr, (st, st + f.len()));
                }
            }
            self.pune(nr, val);
        }
    }

    /// `rezolva`: urmează referințele (cel mult 20).
    pub fn rezolva<'b>(&'b self, x: &'b O) -> &'b O {
        let mut x = x;
        let mut vazute = 0;
        while let O::Ref(n) = x {
            if vazute >= 20 {
                break;
            }
            x = self.obiecte.get(n).unwrap_or(&O::Nul);
            vazute += 1;
        }
        x
    }

    /// `rezolva(d.get(k))` (lipsă → `None`).
    pub fn ia<'b>(&'b self, d: &'b O, k: &str) -> &'b O {
        match d.get(k) {
            Some(v) => self.rezolva(v),
            None => &O::Nul,
        }
    }

    fn cheie_obiect(&self, nr: i128) -> Rez<Vec<u8>> {
        let c = self.cheie.as_ref().unwrap();
        if !(0..1 << 24).contains(&nr) {
            return Err(e("OverflowError"));
        }
        let mut k = c.clone();
        k.extend_from_slice(&(nr as u32).to_le_bytes()[..3]);
        k.extend_from_slice(&[0, 0]);
        let h = md5(&k);
        Ok(h[..(c.len() + 5).min(16)].to_vec())
    }

    fn criptare(&mut self) -> Rez<()> {
        let d = self.d;
        // /Encrypt\s+(\d+)\s+\d+\s+R — ultima potrivire
        let mut enc_ref: Option<i128> = None;
        let mut p = 0;
        while let Some(i) = d[p..].windows(8).position(|w| w == b"/Encrypt").map(|i| i + p) {
            let mut q = i + 8;
            let mut ok = false;
            let mut nr = 0i128;
            let ws = |q: &mut usize| {
                let s = *q;
                while *q < d.len() && s_alb(d[*q]) {
                    *q += 1;
                }
                *q > s
            };
            let dg = |q: &mut usize, nr: &mut i128| -> Rez<bool> {
                let s = *q;
                while *q < d.len() && d[*q].is_ascii_digit() {
                    *nr = nr.checked_mul(10).and_then(|x| x.checked_add((d[*q] - b'0') as i128)).ok_or(nesuportat("număr prea mare la /Encrypt"))?;
                    *q += 1;
                }
                Ok(*q > s)
            };
            let sari_cifre = |q: &mut usize| {
                let s = *q;
                while *q < d.len() && d[*q].is_ascii_digit() {
                    *q += 1;
                }
                *q > s
            };
            if ws(&mut q) && dg(&mut q, &mut nr)? && ws(&mut q) && sari_cifre(&mut q) && ws(&mut q) && d.get(q) == Some(&b'R') {
                ok = true;
            }
            if ok {
                enc_ref = Some(nr);
                p = q + 1;
            } else {
                p = i + 1;
            }
        }
        let Some(enc_ref) = enc_ref else { return Ok(()) };
        let enc = match self.obiecte.get(&enc_ref) {
            Some(x @ O::Dict(_)) => x.clone(),
            _ => return Err(necitit("criptat (dicționar /Encrypt negăsit)")),
        };
        let v = int_py(enc.get("V").unwrap_or(&O::Int(0)))?;
        let r = int_py(enc.get("R").unwrap_or(&O::Int(0)))?;
        if v >= 4 {
            let cf = enc.get("CF").cloned().unwrap_or(O::Dict(Vec::new()));
            if let O::Dict(cf) = &cf {
                for (_, x) in cf {
                    if let O::Dict(_) = x {
                        let m = x.get("CFM");
                        if m.map_or(false, |m| m.este("AESV2") || m.este("AESV3")) {
                            return Err(necitit("criptat AES (cititorul propriu știe doar RC4)"));
                        }
                    }
                }
            }
        }
        if v >= 5 {
            return Err(necitit("criptat AES-256"));
        }
        // /ID\s*\[\s*(<[0-9A-Fa-f]*>|\((?:[^()\\]|\\.)*\)) — prima potrivire
        let mut id_start: Option<usize> = None;
        let mut p = 0;
        while let Some(i) = d[p..].windows(3).position(|w| w == b"/ID").map(|i| i + p) {
            let mut q = i + 3;
            while q < d.len() && s_alb(d[q]) {
                q += 1;
            }
            if d.get(q) == Some(&b'[') {
                q += 1;
                while q < d.len() && s_alb(d[q]) {
                    q += 1;
                }
                let g = q;
                let bun = match d.get(q) {
                    Some(b'<') => {
                        q += 1;
                        while q < d.len() && d[q].is_ascii_hexdigit() {
                            q += 1;
                        }
                        d.get(q) == Some(&b'>')
                    }
                    Some(b'(') => {
                        q += 1;
                        loop {
                            match d.get(q) {
                                Some(b'(') | Some(b')') | None => break,
                                Some(b'\\') => {
                                    if d.get(q + 1).map_or(false, |&c| c != b'\n') {
                                        q += 2;
                                    } else {
                                        break;
                                    }
                                }
                                Some(_) => q += 1,
                            }
                        }
                        d.get(q) == Some(&b')')
                    }
                    _ => false,
                };
                if bun {
                    id_start = Some(g);
                    break;
                }
            }
            p = i + 1;
        }
        let Some(id_start) = id_start else { return Err(necitit("criptat fără /ID")) };
        let id0 = octeti(&obiect(d, id_start, None).0)?;
        let o = octeti(enc.get("O").ok_or(e("KeyError"))?)?;
        let pv = int_py(enc.get("P").ok_or(e("KeyError"))?)? & 0xffff_ffff;
        let lung = if v >= 2 { int_py(enc.get("Length").unwrap_or(&O::Int(40)))?.div_euclid(8) } else { 5 };
        let mut m = PAD.to_vec();
        m.extend_from_slice(&o);
        m.extend_from_slice(&(pv as u32).to_le_bytes());
        m.extend_from_slice(&id0);
        if r >= 4 && matches!(enc.get("EncryptMetadata"), Some(O::Bool(false))) {
            m.extend_from_slice(&[0xff; 4]);
        }
        let mut cheie = md5(&m).to_vec();
        if r >= 3 {
            for _ in 0..50 {
                cheie = md5(felie(&cheie, 0, lung)).to_vec();
            }
        }
        let cheie = felie(&cheie, 0, lung).to_vec();
        let u = octeti(enc.get("U").ok_or(e("KeyError"))?)?;
        let zero = || e("ZeroDivisionError");
        let ok = if r == 2 {
            rc4(&cheie, &PAD).ok_or_else(zero)? == u
        } else {
            let mut t = PAD.to_vec();
            t.extend_from_slice(&id0);
            let mut x = rc4(&cheie, &md5(&t)).ok_or_else(zero)?;
            for i in 1..20u8 {
                let k: Vec<u8> = cheie.iter().map(|b| b ^ i).collect();
                x = rc4(&k, &x).ok_or_else(zero)?;
            }
            x == felie(&u, 0, 16)
        };
        if !ok {
            return Err(necitit("criptat cu parolă de deschidere"));
        }
        self.cheie = Some(cheie);
        Ok(())
    }

    fn fluxuri_de_obiecte(&mut self) -> Rez<()> {
        let lista: Vec<i128> = self.ordine.clone();
        for nr in lista {
            let val = self.obiecte[&nr].clone();
            if !(matches!(val, O::Dict(_)) && val.get("Type").map_or(false, |t| t.este("ObjStm"))) {
                continue;
            }
            let date = match self.flux(nr) {
                Ok(x) => x,
                Err(Eroare::Necitit(_)) => continue,
                Err(x) => return Err(x),
            };
            let n = int_py(val.get("N").unwrap_or(&O::Int(0)))?;
            let first = int_py(val.get("First").unwrap_or(&O::Int(0)))?;
            if first <= 0 {
                continue; // `stop` ≤ 0: niciun jeton în antet
            }
            let n = n.max(0); // k ≤ 0: tot se cere un jeton (vezi `privire_e`), dar nu se păstrează
            let first_u = usize::try_from(first).map_err(|_| nesuportat("/First prea mare"))?;
            let k = usize::try_from(2 * n).map_err(|_| nesuportat("/N prea mare"))?;
            let antet = privire_e(&date, 0, k, Some(first_u)).ok_or(e("IndexError"))?;
            let mut i = 0;
            while i + 1 < antet.len() {
                if let (O::Int(onr), O::Int(off)) = (&antet[i].0, &antet[i + 1].0) {
                    if !self.obiecte.contains_key(onr) {
                        let poz = first + off;
                        if poz < 0 {
                            return Err(nesuportat("/ObjStm cu o poziție negativă"));
                        }
                        let (o, _) = obiect(&date, usize::try_from(poz).unwrap_or(usize::MAX), None);
                        self.pune(*onr, o);
                    }
                }
                i += 2;
            }
        }
        Ok(())
    }

    /// `flux(nr)`: datele fluxului, decriptate și desfăcute.
    pub fn flux(&self, nr: i128) -> Rez<Vec<u8>> {
        let Some(&(a, b)) = self.fluxuri.get(&nr) else {
            return Err(Eroare::Necitit(format!("fluxul {} lipsește", nr)));
        };
        let mut date = self.d[a..b].to_vec();
        if self.cheie.is_some() {
            date = rc4(&self.cheie_obiect(nr)?, &date).ok_or(e("ZeroDivisionError"))?;
        }
        let gol = O::Dict(Vec::new());
        let dic = self.obiecte.get(&nr).unwrap_or(&gol);
        if !matches!(dic, O::Dict(_)) {
            return Err(e("AttributeError"));
        }
        let filtre = self.ia(dic, "Filter");
        let filtre: Vec<O> = match filtre {
            O::Nul => Vec::new(),
            O::Lista(l) => l.clone(),
            x => alloc::vec![x.clone()],
        };
        for f in &filtre {
            let f = self.rezolva(f);
            if f.este("FlateDecode") || f.este("Fl") {
                date = flate(&date).ok_or(e("error"))?;
                let mut parm = self.ia(dic, "DecodeParms");
                if let O::Lista(l) = parm {
                    parm = match l.first() {
                        Some(x) => self.rezolva(x),
                        None => &O::Nul,
                    };
                }
                if let O::Dict(_) = parm {
                    if int_py(parm.get("Predictor").unwrap_or(&O::Int(1)))? >= 10 {
                        let col = int_py(parm.get("Columns").unwrap_or(&O::Int(1)))?;
                        if col < 0 {
                            return Err(e("ValueError"));
                        }
                        date = png_predictor(&date, usize::try_from(col).map_err(|_| nesuportat("/Columns prea mare"))?);
                    }
                }
            } else if f.este("ASCIIHexDecode") || f.este("AHx") {
                let pana = date.iter().position(|&c| c == b'>').unwrap_or(date.len());
                let mut hx = doar_hex(&date[..pana]);
                if hx.len() % 2 == 1 {
                    hx.push(b'0');
                }
                date = din_hex(&hx).unwrap();
            } else {
                return Err(Eroare::Necitit(format!("filtru necunoscut {}", str_py(f)?)));
            }
        }
        Ok(date)
    }

    /// `pagini()`: frunzele arborelui de pagini (cu `Resources` moștenit), sau, fără arbore, obiectele `/Type /Page`.
    pub fn pagini(&self) -> Rez<Vec<O>> {
        let mut rad: Option<&O> = None;
        for nr in &self.ordine {
            let v = &self.obiecte[nr];
            if matches!(v, O::Dict(_)) && v.get("Type").map_or(false, |t| t.este("Catalog")) {
                rad = Some(self.ia(v, "Pages"));
                break;
            }
        }
        let mut rez: Vec<O> = Vec::new();
        if let Some(r) = rad {
            if *r != O::Nul {
                self.mergi(r, &O::Nul, 0, &mut rez)?;
            }
        }
        if rez.is_empty() {
            for nr in &self.ordine {
                let v = &self.obiecte[nr];
                if matches!(v, O::Dict(_)) && v.get("Type").map_or(false, |t| t.este("Page")) {
                    rez.push(v.clone());
                }
            }
        }
        Ok(rez)
    }

    fn mergi(&self, nod: &O, mostenit: &O, adanc: u32, rez: &mut Vec<O>) -> Rez<()> {
        let nod = self.rezolva(nod);
        let O::Dict(dv) = nod else { return Ok(()) };
        if adanc > 50 {
            return Ok(());
        }
        let res = nod.get("Resources").unwrap_or(mostenit);
        if nod.get("Type").map_or(false, |t| t.este("Pages")) || nod.get("Kids").is_some() {
            let kids = self.ia(nod, "Kids");
            match kids {
                O::Lista(l) => {
                    for k in l {
                        self.mergi(k, res, adanc + 1, rez)?;
                    }
                }
                x if !x.adevarat() => {}
                O::Dict(_) | O::Nume(_) | O::Op(_) | O::Sir(_) => {} // se iterează chei / litere / octeți: nimic
                _ => return Err(e("TypeError")),
            }
        } else {
            let mut p = dv.clone();
            match p.iter_mut().find(|(k, _)| k == "Resources") {
                Some(x) => x.1 = res.clone(),
                None => p.push((String::from("Resources"), res.clone())),
            }
            rez.push(O::Dict(p));
        }
        Ok(())
    }
}

/// `_png_predictor(date, col)`.
fn png_predictor(date: &[u8], col: usize) -> Vec<u8> {
    let rand = col + 1;
    let mut out = Vec::new();
    let mut prev: Vec<u8> = alloc::vec![0; col];
    let mut k = 0;
    while k < date.len() {
        let tip = date[k];
        let mut linie: Vec<u8> = date[k + 1..(k + rand).min(date.len())].to_vec();
        for i in 0..linie.len() {
            let a = if i > 0 { linie[i - 1] as i32 } else { 0 };
            let b = if i < prev.len() { prev[i] as i32 } else { 0 };
            let c = if i > 0 && i - 1 < prev.len() { prev[i - 1] as i32 } else { 0 };
            let x = linie[i] as i32;
            linie[i] = match tip {
                1 => (x + a) & 0xff,
                2 => (x + b) & 0xff,
                3 => (x + (a + b) / 2) & 0xff,
                4 => {
                    let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
                    (x + if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }) & 0xff
                }
                _ => x,
            } as u8;
        }
        out.extend_from_slice(&linie);
        prev = linie;
        k += rand;
    }
    out
}
