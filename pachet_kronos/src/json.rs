//! Un cititor JSON mic (RFC 8259), cât trebuie pentru tokenizerul din `tokenizer.bpe` și pentru fișierele de probă.
//! Numerele întregi rămân întregi (`Int`), celelalte `f64` (citite cu `str::parse`, rotunjite corect).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Nul,
    Bool(bool),
    Int(i64),
    Real(f64),
    Text(String),
    Lista(Vec<Json>),
    /// Perechile în ordinea din text.
    Obiect(Vec<(String, Json)>),
}

impl Json {
    pub fn cheie(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obiect(v) => v.iter().find(|(x, _)| x == k).map(|(_, y)| y),
            _ => None,
        }
    }
}

struct Cititor<'a> {
    b: &'a [u8],
    p: usize,
    adancime: usize,
}

fn eroare(p: usize, ce: &str) -> String {
    format!("JSON, octetul {}: {}", p, ce)
}

impl<'a> Cititor<'a> {
    fn spatii(&mut self) {
        while let Some(c) = self.b.get(self.p) {
            if matches!(c, b' ' | b'\t' | b'\n' | b'\r') {
                self.p += 1;
            } else {
                break;
            }
        }
    }

    fn valoare(&mut self) -> Result<Json, String> {
        self.spatii();
        self.adancime += 1;
        if self.adancime > 64 {
            return Err(eroare(self.p, "prea adânc"));
        }
        let v = match self.b.get(self.p) {
            None => Err(eroare(self.p, "se termină prea devreme")),
            Some(b'{') => self.obiect(),
            Some(b'[') => self.lista(),
            Some(b'"') => self.text().map(Json::Text),
            Some(b't') => self.cuvant("true", Json::Bool(true)),
            Some(b'f') => self.cuvant("false", Json::Bool(false)),
            Some(b'n') => self.cuvant("null", Json::Nul),
            Some(_) => self.numar(),
        };
        self.adancime -= 1;
        v
    }

    fn cuvant(&mut self, w: &str, v: Json) -> Result<Json, String> {
        if self.b[self.p..].starts_with(w.as_bytes()) {
            self.p += w.len();
            Ok(v)
        } else {
            Err(eroare(self.p, "cuvânt necunoscut"))
        }
    }

    fn numar(&mut self) -> Result<Json, String> {
        let st = self.p;
        let mut real = false;
        while let Some(&c) = self.b.get(self.p) {
            match c {
                b'0'..=b'9' | b'-' | b'+' => {}
                b'.' | b'e' | b'E' => real = true,
                _ => break,
            }
            self.p += 1;
        }
        let t = core::str::from_utf8(&self.b[st..self.p]).map_err(|_| eroare(st, "număr"))?;
        if t.is_empty() {
            return Err(eroare(st, "caracter neașteptat"));
        }
        if !real {
            if let Ok(i) = t.parse::<i64>() {
                return Ok(Json::Int(i));
            }
        }
        t.parse::<f64>().map(Json::Real).map_err(|_| eroare(st, "număr greșit"))
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let h = self.b.get(self.p..self.p + 4).ok_or_else(|| eroare(self.p, "\\u scurt"))?;
        let h = core::str::from_utf8(h).map_err(|_| eroare(self.p, "\\u"))?;
        let v = u32::from_str_radix(h, 16).map_err(|_| eroare(self.p, "\\u"))?;
        self.p += 4;
        Ok(v)
    }

    fn text(&mut self) -> Result<String, String> {
        self.p += 1;
        let mut s = String::new();
        loop {
            let st = self.p;
            while let Some(&c) = self.b.get(self.p) {
                if c == b'"' || c == b'\\' || c < 0x20 {
                    break;
                }
                self.p += 1;
            }
            s.push_str(core::str::from_utf8(&self.b[st..self.p]).map_err(|_| eroare(st, "text care nu e UTF-8"))?);
            match self.b.get(self.p) {
                Some(b'"') => {
                    self.p += 1;
                    return Ok(s);
                }
                Some(b'\\') => {
                    self.p += 1;
                    let c = *self.b.get(self.p).ok_or_else(|| eroare(self.p, "se termină în \\"))?;
                    self.p += 1;
                    match c {
                        b'"' => s.push('"'),
                        b'\\' => s.push('\\'),
                        b'/' => s.push('/'),
                        b'b' => s.push('\u{8}'),
                        b'f' => s.push('\u{c}'),
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        b'u' => {
                            let mut v = self.hex4()?;
                            if (0xD800..0xDC00).contains(&v) && self.b[self.p..].starts_with(b"\\u") {
                                self.p += 2;
                                let w = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&w) {
                                    return Err(eroare(self.p, "pereche \\u greșită"));
                                }
                                v = 0x10000 + ((v - 0xD800) << 10) + (w - 0xDC00);
                            }
                            s.push(char::from_u32(v).ok_or_else(|| eroare(self.p, "jumătate de pereche \\u"))?);
                        }
                        _ => return Err(eroare(self.p, "\\ necunoscut")),
                    }
                }
                _ => return Err(eroare(self.p, "text neterminat")),
            }
        }
    }

    fn lista(&mut self) -> Result<Json, String> {
        self.p += 1;
        let mut v = Vec::new();
        self.spatii();
        if self.b.get(self.p) == Some(&b']') {
            self.p += 1;
            return Ok(Json::Lista(v));
        }
        loop {
            v.push(self.valoare()?);
            self.spatii();
            match self.b.get(self.p) {
                Some(b',') => self.p += 1,
                Some(b']') => {
                    self.p += 1;
                    return Ok(Json::Lista(v));
                }
                _ => return Err(eroare(self.p, "lipsește , sau ]")),
            }
        }
    }

    fn obiect(&mut self) -> Result<Json, String> {
        self.p += 1;
        let mut v = Vec::new();
        self.spatii();
        if self.b.get(self.p) == Some(&b'}') {
            self.p += 1;
            return Ok(Json::Obiect(v));
        }
        loop {
            self.spatii();
            if self.b.get(self.p) != Some(&b'"') {
                return Err(eroare(self.p, "cheia trebuie să fie text"));
            }
            let k = self.text()?;
            self.spatii();
            if self.b.get(self.p) != Some(&b':') {
                return Err(eroare(self.p, "lipsește :"));
            }
            self.p += 1;
            let x = self.valoare()?;
            v.push((k, x));
            self.spatii();
            match self.b.get(self.p) {
                Some(b',') => self.p += 1,
                Some(b'}') => {
                    self.p += 1;
                    return Ok(Json::Obiect(v));
                }
                _ => return Err(eroare(self.p, "lipsește , sau }")),
            }
        }
    }
}

/// Tot textul trebuie să fie o singură valoare JSON (spațiile de la capete sunt voie).
pub fn citeste(text: &str) -> Result<Json, String> {
    let mut c = Cititor { b: text.as_bytes(), p: 0, adancime: 0 };
    let v = c.valoare()?;
    c.spatii();
    if c.p != c.b.len() {
        return Err(eroare(c.p, "ceva după valoare"));
    }
    Ok(v)
}
