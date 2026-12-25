//! Jetoanele și obiectele PDF, la fel ca `jetoane`, `obiect` și `_privire` din `pdftext.py` (cu ciudățeniile lor:
//! `true` e un întreg la verificarea lui `n g R`, un nume `/R` ține loc de `R` după un număr de sus, un `<<` închis cu `]`
//! dă o listă).

use alloc::string::String;
use alloc::vec::Vec;

/// O valoare din PDF, cum o ține Python.
#[derive(Clone, Debug, PartialEq)]
pub enum O {
    Nul,
    Bool(bool),
    Int(i128),
    Real(f64),
    /// `Nume` (octeții după `/`, cu `#xx`, citiți ca latin-1).
    Nume(String),
    /// `Op` (un cuvânt care nu e număr; și `<<`, `>>`, `[`, `]`, `{`, `}`).
    Op(String),
    Sir(Vec<u8>),
    Lista(Vec<O>),
    /// Un dicționar (cheile în ordinea primei apariții; o cheie repetată ia valoarea de la urmă).
    Dict(Vec<(String, O)>),
    Ref(i128),
    /// Semnul „[” de pe stiva interpretorului (un `str` simplu în Python).
    Marcaj,
}

impl O {
    /// `isinstance(x, str)` și textul lui (`Nume` sau `Op`).
    pub fn text(&self) -> Option<&str> {
        match self {
            O::Nume(s) | O::Op(s) => Some(s),
            _ => None,
        }
    }
    /// `x == "…"` (un `Nume` sau un `Op` cu textul ăsta).
    pub fn este(&self, s: &str) -> bool {
        self.text() == Some(s)
    }
    /// `isinstance(x, int)` (și `bool`).
    pub fn intreg(&self) -> Option<i128> {
        match self {
            O::Int(n) => Some(*n),
            O::Bool(b) => Some(*b as i128),
            _ => None,
        }
    }
    /// `isinstance(x, (int, float))` (și `bool`).
    pub fn numar(&self) -> Option<f64> {
        match self {
            O::Int(n) => Some(*n as f64),
            O::Bool(b) => Some(*b as i128 as f64),
            O::Real(x) => Some(*x),
            _ => None,
        }
    }
    pub fn dict(&self) -> Option<&[(String, O)]> {
        match self {
            O::Dict(d) => Some(d),
            _ => None,
        }
    }
    pub fn lista(&self) -> Option<&[O]> {
        match self {
            O::Lista(l) => Some(l),
            _ => None,
        }
    }
    /// `dic.get(cheie)` (doar pe dicționare).
    pub fn get(&self, k: &str) -> Option<&O> {
        self.dict().and_then(|d| d.iter().find(|(c, _)| c == k).map(|(_, v)| v))
    }
    /// Valoarea de adevăr din Python (`bool(x)`).
    pub fn adevarat(&self) -> bool {
        match self {
            O::Nul => false,
            O::Bool(b) => *b,
            O::Int(n) => *n != 0,
            O::Real(x) => *x != 0.0,
            O::Nume(s) | O::Op(s) => !s.is_empty(),
            O::Sir(b) => !b.is_empty(),
            O::Lista(l) => !l.is_empty(),
            O::Dict(d) => !d.is_empty(),
            O::Ref(_) | O::Marcaj => true,
        }
    }
}

pub const ALB: &[u8] = b" \t\r\n\x0c\x00";
const DELIM: &[u8] = b"()<>[]{}/%";

/// `_sir_literal`: șirul `( … )` care începe la `i`.
fn sir_literal(d: &[u8], mut i: usize, n: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    let mut adanc = 1;
    i += 1;
    // (în Python, `_sir_literal` merge până la capătul lui `d`, nu până la `stop`)
    let _ = n;
    while i < d.len() {
        let c = d[i];
        if c == 0x5c {
            i += 1;
            if i >= d.len() {
                break;
            }
            let c = d[i];
            let esc = match c {
                0x6e => Some(10),
                0x72 => Some(13),
                0x74 => Some(9),
                0x62 => Some(8),
                0x66 => Some(12),
                0x28 => Some(0x28),
                0x29 => Some(0x29),
                0x5c => Some(0x5c),
                _ => None,
            };
            if let Some(e) = esc {
                out.push(e);
                i += 1;
            } else if (0x30..=0x37).contains(&c) {
                let mut j = i;
                while j < d.len() && j < i + 3 && (0x30..=0x37).contains(&d[j]) {
                    j += 1;
                }
                let mut v: u32 = 0;
                for &x in &d[i..j] {
                    v = v * 8 + (x - b'0') as u32;
                }
                out.push((v & 0xff) as u8);
                i = j;
            } else if c == 0x0d {
                i += if d.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
            } else if c == 0x0a {
                i += 1;
            } else {
                out.push(c);
                i += 1;
            }
            continue;
        }
        if c == 0x28 {
            adanc += 1;
        } else if c == 0x29 {
            adanc -= 1;
            if adanc == 0 {
                return (out, i + 1);
            }
        }
        out.push(c);
        i += 1;
    }
    (out, i)
}

fn hex_val(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// `bytes.fromhex` pe cifrele hex date (număr par); `None` dacă sunt impare (`ValueError`).
pub fn din_hex(h: &[u8]) -> Option<Vec<u8>> {
    if h.len() % 2 == 1 {
        return None;
    }
    Some(h.chunks(2).map(|p| hex_val(p[0]).unwrap() * 16 + hex_val(p[1]).unwrap()).collect())
}

/// Doar cifrele hex dintr-o bucată (`re.sub(rb"[^0-9A-Fa-f]", b"", …)`).
pub fn doar_hex(d: &[u8]) -> Vec<u8> {
    d.iter().copied().filter(|&c| hex_val(c).is_some()).collect()
}

/// Un jeton și poziția de după el.
pub type Jeton = (O, usize);

/// `jetoane(d, i, stop)`: jetoanele, unul câte unul.
pub struct Jetoane<'a> {
    d: &'a [u8],
    i: usize,
    n: usize,
    /// Python ar fi citit `d[k]` cu k ≥ len(d) (când `stop` e dincolo de capăt): `IndexError`.
    pub eroare: bool,
}

pub fn jetoane(d: &[u8], i: usize, stop: Option<usize>) -> Jetoane<'_> {
    Jetoane { d, i, n: stop.unwrap_or(d.len()), eroare: false }
}

impl<'a> Jetoane<'a> {
    fn la(&mut self, k: usize) -> Option<u8> {
        match self.d.get(k) {
            Some(&c) => Some(c),
            None => {
                self.eroare = true;
                None
            }
        }
    }
}

/// `float(w) if b"." in w else int(w)`, altfel `Op`.
fn cuvant(w: &[u8]) -> O {
    if w.contains(&b'.') {
        if let Some(x) = crate::py::float_text(w) {
            return O::Real(x);
        }
    } else if let Some(r) = crate::py::int_text(w) {
        match r {
            Ok(n) => return O::Int(n),
            Err(()) => return O::Op(String::from("\u{0}NUMAR-PREA-MARE")), // limită: întreg peste 128 de biți
        }
    }
    O::Op(w.iter().map(|&c| c as char).collect())
}

impl<'a> Iterator for Jetoane<'a> {
    type Item = Jeton;
    fn next(&mut self) -> Option<Jeton> {
        let (d, n) = (self.d, self.n);
        if self.eroare {
            return None;
        }
        while self.i < n {
            let i = self.i;
            let c = self.la(i)?;
            if ALB.contains(&c) {
                self.i += 1;
                continue;
            }
            if c == b'%' {
                let mut i = i;
                while i < n {
                    let x = self.la(i)?;
                    if x == b'\r' || x == b'\n' {
                        break;
                    }
                    i += 1;
                }
                self.i = i;
                continue;
            }
            if c == b'/' {
                let mut j = i + 1;
                while j < n {
                    let x = self.la(j)?;
                    if ALB.contains(&x) || DELIM.contains(&x) {
                        break;
                    }
                    j += 1;
                }
                let raw = &d[i + 1..j];
                let mut s = String::new();
                let mut k = 0;
                while k < raw.len() {
                    if raw[k] == b'#' {
                        if let (Some(a), Some(b)) = (raw.get(k + 1).and_then(|&x| hex_val(x)), raw.get(k + 2).and_then(|&x| hex_val(x))) {
                            s.push((a * 16 + b) as char);
                            k += 3;
                            continue;
                        }
                    }
                    s.push(raw[k] as char);
                    k += 1;
                }
                self.i = j;
                return Some((O::Nume(s), j));
            }
            if c == b'(' {
                let (s, j) = sir_literal(d, i, n);
                self.i = j;
                return Some((O::Sir(s), j));
            }
            if c == b'<' {
                if d.get(i + 1) == Some(&b'<') {
                    self.i = i + 2;
                    return Some((O::Op(String::from("<<")), i + 2));
                }
                // `d.find(b">", i)` caută în tot `d` (nu doar până la `stop`)
                let j = d[i..].iter().position(|&x| x == b'>').map(|p| p + i).unwrap_or(n);
                let mut hx = doar_hex(&d[(i + 1).min(d.len())..j.min(d.len())]);
                if hx.len() % 2 == 1 {
                    hx.push(b'0');
                }
                self.i = j + 1;
                return Some((O::Sir(din_hex(&hx).unwrap()), j + 1));
            }
            if c == b'>' && d.get(i + 1) == Some(&b'>') {
                self.i = i + 2;
                return Some((O::Op(String::from(">>")), i + 2));
            }
            if b"[]{}".contains(&c) {
                self.i = i + 1;
                return Some((O::Op(String::from(c as char)), i + 1));
            }
            let mut j = i;
            while j < n {
                let x = self.la(j)?;
                if ALB.contains(&x) || DELIM.contains(&x) {
                    break;
                }
                j += 1;
            }
            if j == i {
                self.i += 1;
                continue;
            }
            self.i = j;
            return Some((cuvant(&d[i..j]), j));
        }
        None
    }
}

/// `_privire(d, i, k, stop)`: primele `k` jetoane.
pub fn privire(d: &[u8], i: usize, k: usize, stop: Option<usize>) -> Vec<Jeton> {
    jetoane(d, i, stop).take(k).collect()
}

/// `_privire` cu `IndexError` (`stop` dincolo de capăt): `None`. Ca în Python (`enumerate` pe generator), se mai cere
/// un jeton după cele `k` (aruncat), deci și citirea lui poate da `IndexError`.
pub fn privire_e(d: &[u8], i: usize, k: usize, stop: Option<usize>) -> Option<Vec<Jeton>> {
    let mut j = jetoane(d, i, stop);
    let mut v = Vec::new();
    loop {
        match j.next() {
            Some(x) => {
                if v.len() >= k {
                    break;
                }
                v.push(x)
            }
            None => break,
        }
    }
    if j.eroare { None } else { Some(v) }
}

/// `obiect(d, i, stop)`: un obiect (cu dicționare, liste și `n g R`) și poziția de după el.
pub fn obiect(d: &[u8], i: usize, stop: Option<usize>) -> (O, usize) {
    let mut stiva: Vec<Vec<O>> = Vec::new();
    for (tok, poz) in jetoane(d, i, stop) {
        let mut tok = tok;
        if let O::Op(op) = &tok {
            let op = op.clone();
            if op == "<<" || op == "[" {
                stiva.push(alloc::vec![O::Op(op)]);
                continue;
            }
            if op == ">>" || op == "]" {
                let Some(cadru) = stiva.pop() else {
                    return (O::Nul, poz);
                };
                let elem = &cadru[1..];
                let val = if op == "]" {
                    O::Lista(elem.to_vec())
                } else {
                    let mut dv: Vec<(String, O)> = Vec::new();
                    let mut k = 0;
                    while k + 1 < elem.len() {
                        if let O::Nume(c) = &elem[k] {
                            match dv.iter_mut().find(|(x, _)| x == c) {
                                Some(e) => e.1 = elem[k + 1].clone(),
                                None => dv.push((c.clone(), elem[k + 1].clone())),
                            }
                        }
                        k += 2;
                    }
                    O::Dict(dv)
                };
                if let Some(v) = stiva.last_mut() {
                    v.push(val);
                    continue;
                }
                return (val, poz);
            }
            if op == "R" {
                if let Some(v) = stiva.last_mut() {
                    let l = v.len();
                    if l >= 3 && v[l - 1].intreg().is_some() && v[l - 2].intreg().is_some() {
                        v.pop();
                        let nr = v.pop().unwrap().intreg().unwrap();
                        v.push(O::Ref(nr));
                        continue;
                    }
                }
            }
            if op == "true" || op == "false" || op == "null" {
                tok = match op.as_str() {
                    "true" => O::Bool(true),
                    "false" => O::Bool(false),
                    _ => O::Nul,
                };
            } else if stiva.is_empty() {
                return (tok, poz);
            }
        }
        if stiva.is_empty() {
            if let Some(n) = tok.intreg() {
                let rest = privire(d, poz, 2, stop);
                if rest.len() == 2 && rest[0].0.intreg().is_some() && matches!(&rest[0].0, O::Int(_)) && rest[1].0.este("R") {
                    return (O::Ref(n), rest[1].1);
                }
            }
            return (tok, poz);
        }
        stiva.last_mut().unwrap().push(tok);
    }
    (O::Nul, d.len())
}
