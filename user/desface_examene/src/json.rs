//! JSON ca modulul `json` al lui Python: `loads` (cu dicționarele în care cheia repetată păstrează locul primei apariții
//! și valoarea ultimei; `NaN`, `Infinity` primite) și `dumps(…, ensure_ascii=False, sort_keys=True)` cu separatoarele
//! implicite `", "` și `": "`. Scris de noi după documentația publică a modulului.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use crate::Eroare;

#[derive(Debug, Clone)]
pub enum V {
    Nul,
    Bool(bool),
    Int(i64),
    Real(f64),
    Text(String),
    Lista(Vec<V>),
    Obiect(Vec<(String, V)>),
}

const DECODARE: Eroare = Eroare::Python("JSONDecodeError");

impl V {
    pub fn t(s: &str) -> V {
        V::Text(String::from(s))
    }

    /// `d[k]`: `KeyError` dacă lipsește, `TypeError` dacă nu e dicționar.
    pub fn cheie(&self, k: &str) -> Result<&V, Eroare> {
        match self {
            V::Obiect(v) => v.iter().find(|e| e.0 == k).map(|e| &e.1).ok_or(Eroare::Python("KeyError")),
            V::Lista(_) | V::Text(_) => Err(Eroare::Python("TypeError")),
            _ => Err(Eroare::Python("TypeError")),
        }
    }

    pub fn are(&self, k: &str) -> bool {
        matches!(self, V::Obiect(v) if v.iter().any(|e| e.0 == k))
    }

    pub fn text(&self) -> Result<&str, Eroare> {
        match self {
            V::Text(s) => Ok(s),
            _ => Err(Eroare::Python("TypeError")),
        }
    }

    pub fn lista(&self) -> Result<&[V], Eroare> {
        match self {
            V::Lista(v) => Ok(v),
            _ => Err(Eroare::Python("TypeError")),
        }
    }

    /// Un întreg Python (și `bool`, care e întreg în Python); altfel `TypeError`.
    pub fn intreg(&self) -> Result<i64, Eroare> {
        match self {
            V::Int(n) => Ok(*n),
            V::Bool(b) => Ok(*b as i64),
            _ => Err(Eroare::Python("TypeError")),
        }
    }

    /// Adevărul lui Python (`if x:`).
    pub fn adevarat(&self) -> bool {
        match self {
            V::Nul => false,
            V::Bool(b) => *b,
            V::Int(n) => *n != 0,
            V::Real(x) => *x != 0.0,
            V::Text(s) => !s.is_empty(),
            V::Lista(v) => !v.is_empty(),
            V::Obiect(v) => !v.is_empty(),
        }
    }

    fn numar(&self) -> Option<f64> {
        match self {
            V::Bool(b) => Some(*b as i64 as f64),
            V::Int(n) => Some(*n as f64),
            V::Real(x) => Some(*x),
            _ => None,
        }
    }
}

/// `a == b` în Python (numerele se compară după valoare, `True == 1`; dicționarele fără ordine).
pub fn egal(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::Nul, V::Nul) => true,
        (V::Text(x), V::Text(y)) => x == y,
        (V::Lista(x), V::Lista(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| egal(p, q)),
        (V::Obiect(x), V::Obiect(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.iter().find(|e| &e.0 == k).is_some_and(|e| egal(v, &e.1)))
        }
        (V::Int(x), V::Int(y)) => x == y,
        (V::Int(x), V::Bool(y)) | (V::Bool(y), V::Int(x)) => *x == *y as i64,
        (V::Bool(x), V::Bool(y)) => x == y,
        _ => match (a.numar(), b.numar()) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        },
    }
}

/// `n == v` pentru un întreg Python n.
pub fn egal_int(n: i64, v: &V) -> bool {
    egal(&V::Int(n), v)
}

// ------------------------------------------------------------------ citirea

struct Cit<'a> {
    b: &'a [u8],
    i: usize,
}

fn spatiu_json(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r')
}

impl<'a> Cit<'a> {
    fn sari(&mut self) {
        while self.i < self.b.len() && spatiu_json(self.b[self.i]) {
            self.i += 1;
        }
    }

    fn incepe(&self, s: &[u8]) -> bool {
        self.b[self.i..].starts_with(s)
    }

    fn valoare(&mut self, adanc: usize) -> Result<V, Eroare> {
        if adanc > 900 {
            return Err(Eroare::Python("RecursionError"));
        }
        self.sari();
        let c = *self.b.get(self.i).ok_or(DECODARE)?;
        match c {
            b'{' => {
                self.i += 1;
                let mut v: Vec<(String, V)> = Vec::new();
                self.sari();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(V::Obiect(v));
                }
                loop {
                    self.sari();
                    if self.b.get(self.i) != Some(&b'"') {
                        return Err(DECODARE);
                    }
                    self.i += 1;
                    let k = self.sir()?;
                    self.sari();
                    if self.b.get(self.i) != Some(&b':') {
                        return Err(DECODARE);
                    }
                    self.i += 1;
                    let x = self.valoare(adanc + 1)?;
                    if let Some(e) = v.iter_mut().find(|e| e.0 == k) {
                        e.1 = x;
                    } else {
                        v.push((k, x));
                    }
                    self.sari();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(V::Obiect(v));
                        }
                        _ => return Err(DECODARE),
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                self.sari();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(V::Lista(v));
                }
                loop {
                    v.push(self.valoare(adanc + 1)?);
                    self.sari();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(V::Lista(v));
                        }
                        _ => return Err(DECODARE),
                    }
                }
            }
            b'"' => {
                self.i += 1;
                Ok(V::Text(self.sir()?))
            }
            _ => {
                for (s, v) in [
                    (&b"null"[..], V::Nul),
                    (b"true", V::Bool(true)),
                    (b"false", V::Bool(false)),
                    (b"NaN", V::Real(f64::NAN)),
                    (b"Infinity", V::Real(f64::INFINITY)),
                    (b"-Infinity", V::Real(f64::NEG_INFINITY)),
                ] {
                    if self.incepe(s) {
                        self.i += s.len();
                        return Ok(v);
                    }
                }
                self.numar()
            }
        }
    }

    fn cifre(&mut self) -> usize {
        let a = self.i;
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        self.i - a
    }

    fn numar(&mut self) -> Result<V, Eroare> {
        let a = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        match self.b.get(self.i) {
            Some(b'0') => self.i += 1,
            Some(c) if c.is_ascii_digit() => {
                self.cifre();
            }
            _ => return Err(DECODARE),
        }
        let mut real = false;
        if self.b.get(self.i) == Some(&b'.') && self.b.get(self.i + 1).is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
            self.cifre();
            real = true;
        }
        if matches!(self.b.get(self.i), Some(b'e') | Some(b'E')) {
            let inapoi = self.i;
            self.i += 1;
            if matches!(self.b.get(self.i), Some(b'+') | Some(b'-')) {
                self.i += 1;
            }
            if self.cifre() == 0 {
                self.i = inapoi;
            } else {
                real = true;
            }
        }
        let s = core::str::from_utf8(&self.b[a..self.i]).map_err(|_| DECODARE)?;
        if real {
            s.parse::<f64>().map(V::Real).map_err(|_| DECODARE)
        } else {
            // Python are întregi oricât de mari; aici ajung doar cei de 64 de biți.
            s.parse::<i64>().map(V::Int).map_err(|_| Eroare::Python("OverflowError"))
        }
    }

    fn hex4(&mut self) -> Result<u32, Eroare> {
        let h = self.b.get(self.i..self.i + 4).ok_or(DECODARE)?;
        let mut v = 0u32;
        for &c in h {
            v = v * 16 + (c as char).to_digit(16).ok_or(DECODARE)?;
        }
        self.i += 4;
        Ok(v)
    }

    /// Șirul de după `"` (strict, ca `json.loads`: fără caractere de control netrecute prin `\`).
    fn sir(&mut self) -> Result<String, Eroare> {
        let mut r = String::new();
        loop {
            let a = self.i;
            while self.i < self.b.len() && self.b[self.i] != b'"' && self.b[self.i] != b'\\' && self.b[self.i] >= 0x20 {
                self.i += 1;
            }
            r.push_str(core::str::from_utf8(&self.b[a..self.i]).map_err(|_| Eroare::Python("UnicodeDecodeError"))?);
            match self.b.get(self.i) {
                Some(b'"') => {
                    self.i += 1;
                    return Ok(r);
                }
                Some(b'\\') => {
                    self.i += 1;
                    let c = *self.b.get(self.i).ok_or(DECODARE)?;
                    self.i += 1;
                    match c {
                        b'"' => r.push('"'),
                        b'\\' => r.push('\\'),
                        b'/' => r.push('/'),
                        b'b' => r.push('\u{8}'),
                        b'f' => r.push('\u{c}'),
                        b'n' => r.push('\n'),
                        b'r' => r.push('\r'),
                        b't' => r.push('\t'),
                        b'u' => {
                            let u = self.hex4()?;
                            if (0xD800..0xDC00).contains(&u) && self.incepe(b"\\u") {
                                let inapoi = self.i;
                                self.i += 2;
                                let w = self.hex4()?;
                                if (0xDC00..0xE000).contains(&w) {
                                    r.push(char::from_u32(0x10000 + ((u - 0xD800) << 10) + (w - 0xDC00)).unwrap());
                                    continue;
                                }
                                self.i = inapoi;
                            }
                            // Un surogat singur: Python îl primește, dar nu-l poate scrie apoi în UTF-8.
                            r.push(char::from_u32(u).ok_or(Eroare::Python("UnicodeEncodeError"))?);
                        }
                        _ => return Err(DECODARE),
                    }
                }
                _ => return Err(DECODARE),
            }
        }
    }
}

/// `json.loads(text)`.
pub fn loads(text: &str) -> Result<V, Eroare> {
    let mut c = Cit { b: text.as_bytes(), i: 0 };
    let v = c.valoare(0)?;
    c.sari();
    if c.i != c.b.len() {
        return Err(DECODARE);
    }
    Ok(v)
}

/// Octeții unui fișier citit cu `open(encoding="utf-8")` (textul, cu capetele de rând lăsate de Python la citire).
pub fn utf8(b: &[u8]) -> Result<&str, Eroare> {
    core::str::from_utf8(b).map_err(|_| Eroare::Python("UnicodeDecodeError"))
}

/// `citeste_jsonl`: rândurile (cu `\n`, `\r\n` și `\r` drept capăt, ca la citirea în mod text), fără cele goale după `strip()`.
pub fn citeste_jsonl(b: &[u8]) -> Result<Vec<V>, Eroare> {
    let t = utf8(b)?;
    let mut rez = Vec::new();
    let mut rest = t;
    while !rest.is_empty() {
        let (rand, dupa) = match rest.find(['\n', '\r']) {
            Some(p) => {
                let l = if rest[p..].starts_with("\r\n") { 2 } else { 1 };
                (&rest[..p], &rest[p + l..])
            }
            None => (rest, ""),
        };
        if !crate::py::strip(rand).is_empty() {
            rez.push(loads(rand)?);
        }
        rest = dupa;
    }
    Ok(rez)
}

/// `json.loads(path.read_text(encoding="utf-8"))` (citirea în mod text face din `\r\n` și `\r` un `\n`).
pub fn citeste(b: &[u8]) -> Result<V, Eroare> {
    let t = utf8(b)?;
    if t.contains('\r') {
        let n = t.replace("\r\n", "\n").replace('\r', "\n");
        return loads(&n);
    }
    loads(t)
}

// ------------------------------------------------------------------ scrierea

fn scrie_text(s: &str, r: &mut String) {
    r.push('"');
    for c in s.chars() {
        match c {
            '"' => r.push_str("\\\""),
            '\\' => r.push_str("\\\\"),
            '\n' => r.push_str("\\n"),
            '\r' => r.push_str("\\r"),
            '\t' => r.push_str("\\t"),
            '\u{8}' => r.push_str("\\b"),
            '\u{c}' => r.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(r, "\\u{:04x}", c as u32);
            }
            c => r.push(c),
        }
    }
    r.push('"');
}

fn scrie(v: &V, r: &mut String) -> Result<(), Eroare> {
    match v {
        V::Nul => r.push_str("null"),
        V::Bool(true) => r.push_str("true"),
        V::Bool(false) => r.push_str("false"),
        V::Int(n) => {
            let _ = write!(r, "{}", n);
        }
        // Numerele cu virgulă nu apar în rândurile desfăcute (nu le scriem ca `repr(float)` aici).
        V::Real(_) => return Err(Eroare::Python("nesuportat: număr cu virgulă în ieșire")),
        V::Text(s) => scrie_text(s, r),
        V::Lista(l) => {
            r.push('[');
            for (i, x) in l.iter().enumerate() {
                if i > 0 {
                    r.push_str(", ");
                }
                scrie(x, r)?;
            }
            r.push(']');
        }
        V::Obiect(o) => {
            let mut chei: Vec<&(String, V)> = o.iter().collect();
            chei.sort_by(|a, b| a.0.cmp(&b.0));
            r.push('{');
            for (i, (k, x)) in chei.into_iter().enumerate() {
                if i > 0 {
                    r.push_str(", ");
                }
                scrie_text(k, r);
                r.push_str(": ");
                scrie(x, r)?;
            }
            r.push('}');
        }
    }
    Ok(())
}

/// `json.dumps(v, ensure_ascii=False, sort_keys=True)`.
pub fn dumps(v: &V) -> Result<String, Eroare> {
    let mut r = String::new();
    scrie(v, &mut r)?;
    Ok(r)
}
