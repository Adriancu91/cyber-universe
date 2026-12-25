//! Textul unei pagini, la fel ca `_text_pagina`, `_interpreteaza` și `_aseaza` din `pdftext.py`: imaginile din flux scoase
//! (`BI … ID … EI`), operatorii de text cu starea lui Python (`q`/`Q` țin doar matricea `cm`), obiectele `/Form` citite
//! pe loc, apoi literele așezate în rânduri.

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use crate::doc::{float_py, Document};
use crate::font::{fonturi, Font};
use crate::obiect::{jetoane, O};
use crate::py::{cp1252, isspace, round1, strip};
use crate::Rez;

type M = [f64; 6];
const UNU: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
pub const ADANCIME_FORME: u32 = 8;

/// `_inm(m, n)`: m × n.
fn inm(m: &M, n: &M) -> M {
    let [a, b, c, d, e, f] = *m;
    let [aa, bb, cc, dd, ee, ff] = *n;
    [a * aa + b * cc, a * bb + b * dd, c * aa + d * cc, c * bb + d * dd, e * aa + f * cc + ee, e * bb + f * dd + ff]
}

/// O literă așezată: [x0, y, x1, mărime, text].
#[derive(Clone, Debug)]
pub struct Bucata {
    pub x: f64,
    pub y: f64,
    pub x2: f64,
    pub h: f64,
    pub t: String,
}

fn cuvant(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// `re.sub(rb"(?<![A-Za-z])BI\b.*?\bID\b.*?\bEI\b", b" ", d, flags=re.S)`.
pub fn fara_imagini(d: &[u8]) -> Vec<u8> {
    let marg = |q: usize, s: &[u8; 2]| -> bool {
        d[q..].starts_with(s) && (q == 0 || !cuvant(d[q - 1])) && d.get(q + 2).map_or(true, |&c| !cuvant(c))
    };
    let cauta = |de_la: usize, s: &[u8; 2]| -> Option<usize> { (de_la..d.len().saturating_sub(1)).find(|&q| marg(q, s)) };
    let mut o = Vec::with_capacity(d.len());
    let mut p = 0;
    let mut copiat = 0;
    while p + 1 < d.len() {
        if d[p] == b'B' && d[p + 1] == b'I' && (p == 0 || !d[p - 1].is_ascii_alphabetic()) && d.get(p + 2).map_or(true, |&c| !cuvant(c)) {
            let Some(q) = cauta(p + 2, b"ID") else { break };
            let Some(r) = cauta(q + 2, b"EI") else { break };
            o.extend_from_slice(&d[copiat..p]);
            o.push(b' ');
            p = r + 2;
            copiat = p;
            continue;
        }
        p += 1;
    }
    o.extend_from_slice(&d[copiat..]);
    o
}

/// `_semn_de_control`.
fn semn_de_control(t: &str) -> bool {
    !t.is_empty() && t.chars().all(|c| ((c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\x0c' | '\r')) || c as u32 == 0x7f)
}

struct Stare {
    font: Option<Rc<Font>>,
    marime: f64,
    tc: f64,
    tw: f64,
    tz: f64,
    tl: f64,
    rise: f64,
    ctm: M,
    tm: M,
    tlm: M,
}

impl Stare {
    fn pozitie(&self) -> (f64, f64, f64) {
        let m = inm(&inm(&[self.marime * self.tz, 0.0, 0.0, self.marime, 0.0, self.rise], &self.tm), &self.ctm);
        let h = if m[3].abs() != 0.0 {
            m[3].abs()
        } else if m[1].abs() != 0.0 {
            m[1].abs()
        } else {
            self.marime
        };
        (m[4], m[5], h)
    }
    fn arata(&mut self, s: &[u8], bucati: &mut Vec<Bucata>) {
        let coduri: Vec<u32> = match &self.font {
            Some(f) => f.coduri(s),
            None => s.iter().map(|&c| c as u32).collect(),
        };
        for c in coduri {
            let text = match &self.font {
                Some(f) => f.un_cod(c),
                None => String::from(cp1252(c as u8)),
            };
            let (x, y, h) = self.pozitie();
            let w = match &self.font {
                Some(f) => f.latime(c),
                None => 500.0,
            } / 1000.0;
            let spatiu = if c == 32 && !self.font.as_ref().map_or(false, |f| f.doi_octeti) { self.tw } else { 0.0 };
            let dx = (w * self.marime + self.tc + spatiu) * self.tz;
            self.tm = inm(&[1.0, 0.0, 0.0, 1.0, dx, 0.0], &self.tm);
            let (x2, _, _) = self.pozitie();
            if !text.is_empty() && !semn_de_control(&text) {
                bucati.push(Bucata { x, y, x2, h, t: text });
            }
        }
    }
    fn muta(&mut self, m: M) {
        self.tlm = m;
        self.tm = m;
    }
}

/// `str(x)` pentru numele fontului la `Tf` (doar ce poate fi cheie într-un dicționar de fonturi; restul: nicio potrivire).
fn nume_tf(x: &O) -> Option<String> {
    match x {
        O::Nume(s) | O::Op(s) => Some(s.clone()),
        O::Int(n) => Some(alloc::format!("{}", n)),
        _ => None,
    }
}

pub struct Context<'a, 'd> {
    pub doc: &'a Document<'d>,
    pub bucati: Vec<Bucata>,
    pub in_lucru: Vec<i128>,
    pub cache: BTreeMap<i128, Rc<Font>>,
}

/// `_interpreteaza(date, res, doc, ctm, bucati, in_lucru, cache, adanc)`.
pub fn interpreteaza(cx: &mut Context, date: &[u8], res: &O, ctm: M, adanc: u32) -> Rez<()> {
    let fonturi = fonturi(cx.doc, res, &mut cx.cache)?;
    let mut st = Stare { font: None, marime: 10.0, tc: 0.0, tw: 0.0, tz: 1.0, tl: 0.0, rise: 0.0, ctm, tm: UNU, tlm: UNU };
    let mut stari: Vec<M> = Vec::new();
    let mut stiva: Vec<O> = Vec::new();
    for (tok, _) in jetoane(date, 0, None) {
        let e_op = matches!(tok, O::Op(_));
        if !e_op || tok.este("[") || tok.este("]") || tok.este("<<") || tok.este(">>") {
            if tok.este("[") {
                stiva.push(O::Marcaj);
            } else if tok.este("]") {
                let k = stiva.iter().rposition(|x| matches!(x, O::Marcaj));
                let lista = match k {
                    Some(k) => stiva[k + 1..].to_vec(),
                    None => Vec::new(),
                };
                stiva.truncate(k.unwrap_or(0));
                stiva.push(O::Lista(lista));
            } else {
                stiva.push(tok);
            }
            continue;
        }
        let op = String::from(tok.text().unwrap());
        let nr: Vec<f64> = stiva.iter().filter_map(|v| match v {
            O::Int(n) => Some(*n as f64),
            O::Real(x) => Some(*x),
            _ => None,
        }).collect();
        let r = operator(cx, &op, &stiva, &nr, &mut st, &mut stari, &fonturi, res, adanc);
        if let Err(e) = r {
            if !e.inghitita() {
                return Err(e);
            }
        }
        stiva.clear();
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn operator(
    cx: &mut Context,
    op: &str,
    stiva: &[O],
    nr: &[f64],
    st: &mut Stare,
    stari: &mut Vec<M>,
    fonturi: &[(String, Rc<Font>)],
    res: &O,
    adanc: u32,
) -> Rez<()> {
    let ultim = stiva.last();
    let n = nr.len();
    match op {
        "Tf" if stiva.len() >= 2 => {
            let k = nume_tf(&stiva[stiva.len() - 2]);
            st.font = k.and_then(|k| fonturi.iter().find(|(n, _)| *n == k).map(|(_, f)| f.clone()));
            match ultim {
                Some(O::Int(v)) => st.marime = *v as f64,
                Some(O::Real(v)) => st.marime = *v,
                _ => {}
            }
        }
        "Tj" if matches!(ultim, Some(O::Sir(_))) => {
            let Some(O::Sir(s)) = ultim else { unreachable!() };
            st.arata(s, &mut cx.bucati);
        }
        "'" | "\"" if matches!(ultim, Some(O::Sir(_))) => {
            let Some(O::Sir(s)) = ultim else { unreachable!() };
            if op == "\"" && n >= 2 {
                st.tw = nr[n - 2];
                st.tc = nr[n - 1];
            }
            let m = inm(&[1.0, 0.0, 0.0, 1.0, 0.0, -st.tl], &st.tlm);
            st.muta(m);
            st.arata(s, &mut cx.bucati);
        }
        "TJ" if matches!(ultim, Some(O::Lista(_))) => {
            let Some(O::Lista(l)) = ultim else { unreachable!() };
            for el in l {
                match el {
                    O::Sir(s) => st.arata(s, &mut cx.bucati),
                    O::Int(_) | O::Real(_) => {
                        let v = el.numar().unwrap();
                        st.tm = inm(&[1.0, 0.0, 0.0, 1.0, -v / 1000.0 * st.marime * st.tz, 0.0], &st.tm);
                    }
                    _ => {}
                }
            }
        }
        "Td" | "TD" if n >= 2 => {
            let (tx, ty) = (nr[n - 2], nr[n - 1]);
            if op == "TD" {
                st.tl = -ty;
            }
            let m = inm(&[1.0, 0.0, 0.0, 1.0, tx, ty], &st.tlm);
            st.muta(m);
        }
        "T*" => {
            let m = inm(&[1.0, 0.0, 0.0, 1.0, 0.0, -st.tl], &st.tlm);
            st.muta(m);
        }
        "Tm" if n >= 6 => st.muta([nr[n - 6], nr[n - 5], nr[n - 4], nr[n - 3], nr[n - 2], nr[n - 1]]),
        "BT" => st.muta(UNU),
        "TL" if n > 0 => st.tl = nr[n - 1],
        "Tc" if n > 0 => st.tc = nr[n - 1],
        "Tw" if n > 0 => st.tw = nr[n - 1],
        "Tz" if n > 0 => st.tz = nr[n - 1] / 100.0,
        "Ts" if n > 0 => st.rise = nr[n - 1],
        "cm" if n >= 6 => st.ctm = inm(&[nr[n - 6], nr[n - 5], nr[n - 4], nr[n - 3], nr[n - 2], nr[n - 1]], &st.ctm),
        "q" => stari.push(st.ctm),
        "Q" => {
            if let Some(m) = stari.pop() {
                st.ctm = m;
            }
        }
        "Do" if matches!(ultim, Some(O::Nume(_))) => {
            let Some(O::Nume(nume)) = ultim else { unreachable!() };
            forma(cx, nume, res, st.ctm, adanc)?;
        }
        _ => {}
    }
    Ok(())
}

/// `_forma(nume)`: un obiect `/Form` citit pe loc.
fn forma(cx: &mut Context, nume: &str, res: &O, ctm: M, adanc: u32) -> Rez<()> {
    let doc = cx.doc;
    let xo = if matches!(res, O::Dict(_)) { doc.ia(res, "XObject") } else { &O::Nul };
    let r = if matches!(xo, O::Dict(_)) { xo.get(nume).unwrap_or(&O::Nul) } else { &O::Nul };
    let x = doc.rezolva(r);
    let O::Ref(nr) = r else { return Ok(()) };
    if !(matches!(x, O::Dict(_)) && x.get("Subtype").map_or(false, |s| s.este("Form"))) {
        return Ok(());
    }
    if cx.in_lucru.contains(nr) || adanc >= ADANCIME_FORME {
        return Ok(());
    }
    let m = doc.ia(x, "Matrix");
    let m: M = match m {
        O::Lista(l) if l.len() == 6 => {
            let mut v = [0.0; 6];
            for (i, e) in l.iter().enumerate() {
                v[i] = float_py(doc.rezolva(e))?;
            }
            v
        }
        _ => UNU,
    };
    let r2 = match doc.ia(x, "Resources") {
        d @ O::Dict(_) => d,
        _ => res,
    };
    cx.in_lucru.push(*nr);
    let rez = (|| -> Rez<()> {
        let date = fara_imagini(&doc.flux(*nr)?);
        interpreteaza(cx, &date, r2, inm(&m, &ctm), adanc + 1)
    })();
    if let Some(i) = cx.in_lucru.iter().position(|x| x == nr) {
        cx.in_lucru.remove(i);
    }
    rez
}

/// `max(a, b)` / `min(a, b)` din Python (întoarce primul dacă nu e strict mai mic / mai mare).
fn pmax(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}
fn pmin(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

fn acelasi_rand(y_r: f64, h_r: f64, y: f64, h: f64) -> bool {
    let (h_r, h) = (pmax(h_r, 1.0), pmax(h, 1.0));
    let supra = pmin(y_r + h_r, y + h) - pmax(y_r, y);
    supra >= 0.5 * pmin(h_r, h)
}

fn cmp_f(a: f64, b: f64) -> core::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(core::cmp::Ordering::Equal)
}

/// `_aseaza(bucati)`.
pub fn aseaza(mut b: Vec<Bucata>) -> String {
    if b.is_empty() {
        return String::new();
    }
    b.sort_by(|p, q| cmp_f(-round1(p.y), -round1(q.y)).then(cmp_f(p.x, q.x)));
    let mut randuri: Vec<(f64, f64, Vec<Bucata>)> = Vec::new();
    for x in b {
        let st = randuri.len().saturating_sub(6);
        let mut pus = false;
        for r in randuri[st..].iter_mut() {
            if acelasi_rand(r.0, r.1, x.y, x.h) {
                if x.h > r.1 {
                    r.0 = x.y;
                    r.1 = x.h;
                }
                r.2.push(x.clone());
                pus = true;
                break;
            }
        }
        if !pus {
            randuri.push((x.y, x.h, alloc::vec![x]));
        }
    }
    randuri.sort_by(|p, q| cmp_f(-p.0, -q.0));
    let mut linii: Vec<String> = Vec::new();
    for (_, _, mut bs) in randuri {
        bs.sort_by(|p, q| cmp_f(p.x, q.x));
        let mut t = String::new();
        let mut x_ultim: Option<f64> = None;
        for x in &bs {
            if !x.t.is_empty() && x.t.chars().all(isspace) {
                if !t.is_empty() && !t.ends_with(' ') {
                    t.push(' ');
                }
                x_ultim = Some(match x_ultim {
                    None => x.x2,
                    Some(u) => pmax(u, x.x2),
                });
                continue;
            }
            if let Some(u) = x_ultim {
                if x.x - u > 0.15 * x.h && !t.is_empty() && !t.ends_with(' ') {
                    t.push(' ');
                }
            }
            t.push_str(&x.t);
            x_ultim = Some(match x_ultim {
                None => x.x2,
                Some(u) => pmax(u, x.x2),
            });
        }
        let s = strip(&t);
        if !s.is_empty() {
            linii.push(String::from(s));
        }
    }
    linii.join("\n")
}

/// `_text_pagina(doc, pag)`.
pub fn text_pagina(doc: &Document, pag: &O) -> Rez<String> {
    let res = doc.ia(pag, "Resources");
    let gol = O::Dict(Vec::new());
    let res = if res.adevarat() { res } else { &gol };
    let cont = pag.get("Contents").unwrap_or(&O::Nul);
    let cont_l = doc.rezolva(cont);
    let refs: Vec<&O> = match cont_l {
        O::Lista(l) => l.iter().collect(),
        _ => alloc::vec![cont],
    };
    let mut date: Vec<u8> = Vec::new();
    for r in refs {
        if let O::Ref(n) = r {
            if doc.are_flux(*n) {
                date.extend_from_slice(&doc.flux(*n)?);
                date.push(b'\n');
            }
        }
    }
    let mut cx = Context { doc, bucati: Vec::new(), in_lucru: Vec::new(), cache: BTreeMap::new() };
    interpreteaza(&mut cx, &fara_imagini(&date), res, UNU, 0)?;
    Ok(aseaza(cx.bucati))
}

