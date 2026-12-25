//! Cititorul XML al arhivelor MediaWiki (runda a zecea, verigile 2–3 din `../WIKI-NOU.md`), scris de noi după
//! regulile publice ale XML 1.0 (entitățile, sfârșitul de rând, valorile atributelor) și forma publică a exportului
//! MediaWiki (`<page>`: `title`, `ns`, `id`, `redirect`, `revision/text`). Nu e un cititor XML general: nu citește DTD,
//! nu validează; ia doar ce trebuie din fiecare `<page>…</page>`.
//!
//! [`Pagini`] primește octeții pe bucăți (de exemplu blocurile din [`crate::bz2`]) și dă paginile întregi, una câte una,
//! fără să țină arhiva în memorie. Textul paginilor e decodat ca un cititor XML obișnuit: `&lt; &gt; &amp; &quot;
//! &apos;`, `&#NN;` și `&#xNN;`; `\r\n` și `\r` scrise direct devin `\n`; în valorile atributelor `\t \n \r` devin spațiu.

use alloc::string::String;
use alloc::vec::Vec;

/// O pagină din arhivă.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Pagina {
    /// `<title>`.
    pub titlu: String,
    /// `<ns>` (0 = spațiul principal, al articolelor).
    pub ns: String,
    /// `<id>` al paginii (primul `<id>` de sub `<page>`, nu al reviziei).
    pub id: String,
    /// `<redirect title="…"/>`, dacă pagina e o redirecționare.
    pub redirect: Option<String>,
    /// `<revision><text>` (gol dacă lipsește sau e `<text … />`).
    pub text: String,
}

impl Pagina {
    /// Un articol: spațiul principal și nu e redirecționare (veriga 3).
    pub fn e_articol(&self) -> bool {
        self.ns == "0" && self.redirect.is_none()
    }
}

/// De ce nu s-a putut citi o pagină.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Eroare {
    /// Octeții unei pagini nu sunt UTF-8.
    Utf8,
    /// O entitate necunoscută sau un cod care nu e caracter.
    Entitate(String),
    /// O etichetă neterminată sau închisă greșit.
    Eticheta,
    /// Arhiva s-a terminat în mijlocul unei pagini.
    Neterminata,
}

fn cauta(h: &[u8], ac: &[u8], de_la: usize) -> Option<usize> {
    if h.len() < ac.len() {
        return None;
    }
    let p = ac[0];
    let mut i = de_la;
    while i + ac.len() <= h.len() {
        match h[i..h.len() - ac.len() + 1].iter().position(|&b| b == p) {
            None => return None,
            Some(k) => {
                i += k;
                if &h[i..i + ac.len()] == ac {
                    return Some(i);
                }
                i += 1;
            }
        }
    }
    None
}

/// Decodează textul unui element (sau, cu `atribut`, valoarea unui atribut) după regulile XML.
pub fn decodeaza(s: &str, atribut: bool) -> Result<String, Eroare> {
    let mut o = String::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    let mut ultim = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'&' || c == b'\r' || (atribut && (c == b'\n' || c == b'\t')) {
            o.push_str(&s[ultim..i]);
            if c == b'&' {
                let j = s[i..].find(';').map(|k| i + k).ok_or_else(|| Eroare::Entitate(String::from(&s[i..(i + 10).min(s.len())])))?;
                let n = &s[i + 1..j];
                let ch = match n {
                    "lt" => '<',
                    "gt" => '>',
                    "amp" => '&',
                    "quot" => '"',
                    "apos" => '\'',
                    _ => {
                        let v = if let Some(h) = n.strip_prefix("#x") {
                            u32::from_str_radix(h, 16).ok()
                        } else if let Some(d) = n.strip_prefix('#') {
                            d.parse::<u32>().ok()
                        } else {
                            None
                        };
                        match v.and_then(char::from_u32) {
                            Some(ch) => ch,
                            None => return Err(Eroare::Entitate(String::from(n))),
                        }
                    }
                };
                o.push(ch);
                i = j + 1;
            } else if c == b'\r' {
                // \r\n → \n; \r singur → \n (în atribute: spațiu)
                o.push(if atribut { ' ' } else { '\n' });
                i += 1;
                if i < b.len() && b[i] == b'\n' {
                    i += 1;
                }
            } else {
                o.push(' ');
                i += 1;
            }
            ultim = i;
        } else {
            i += 1;
        }
    }
    o.push_str(&s[ultim..]);
    Ok(o)
}

/// Valoarea atributului `nume` dintr-o etichetă de deschidere (`<redirect title="…" />`).
fn atribut(eticheta: &str, nume: &str) -> Result<Option<String>, Eroare> {
    let mut rest = eticheta;
    while let Some(p) = rest.find(nume) {
        let inainte = rest[..p].chars().last();
        let dupa = rest[p + nume.len()..].trim_start();
        if matches!(inainte, Some(' ' | '\t' | '\n' | '\r')) && dupa.starts_with('=') {
            let v = dupa[1..].trim_start();
            let q = v.chars().next().ok_or(Eroare::Eticheta)?;
            if q != '"' && q != '\'' {
                return Err(Eroare::Eticheta);
            }
            let f = v[1..].find(q).ok_or(Eroare::Eticheta)?;
            return decodeaza(&v[1..1 + f], true).map(Some);
        }
        rest = &rest[p + nume.len()..];
    }
    Ok(None)
}

/// Citește o pagină din textul `<page>…</page>`.
pub fn pagina(x: &str) -> Result<Pagina, Eroare> {
    let mut p = Pagina::default();
    let mut stiva: Vec<&str> = Vec::new();
    let mut am_id = false;
    let mut i = 0;
    while let Some(k) = x[i..].find('<') {
        let st = i + k;
        let sf = st + x[st..].find('>').ok_or(Eroare::Eticheta)?;
        let et = &x[st + 1..sf];
        i = sf + 1;
        if et.starts_with('?') || et.starts_with('!') {
            if et.starts_with("!--") && !et.ends_with("--") {
                // comentariu care conține „>”: până la „-->”
                let f = x[st..].find("-->").ok_or(Eroare::Eticheta)?;
                i = st + f + 3;
            }
            continue;
        }
        if let Some(n) = et.strip_prefix('/') {
            let n = n.trim_end();
            if stiva.pop() != Some(n) {
                return Err(Eroare::Eticheta);
            }
            continue;
        }
        let gol = et.ends_with('/');
        let corp = if gol { &et[..et.len() - 1] } else { et };
        let nume = corp.split(|c: char| c.is_ascii_whitespace()).next().unwrap_or("");
        let cale_parinte = (stiva.len(), stiva.last().copied());
        if nume == "redirect" && cale_parinte == (1, Some("page")) {
            p.redirect = Some(atribut(corp, "title")?.unwrap_or_default());
        }
        if gol {
            continue;
        }
        // elementele cu text: titlul, ns, id (al paginii), textul reviziei
        let tinta = match (nume, cale_parinte) {
            ("title", (1, Some("page"))) => Some(0),
            ("ns", (1, Some("page"))) => Some(1),
            ("id", (1, Some("page"))) if !am_id => Some(2),
            ("text", (2, Some("revision"))) => Some(3),
            _ => None,
        };
        if let Some(t) = tinta {
            let f = i + x[i..].find('<').ok_or(Eroare::Eticheta)?;
            let inchis = format_inchidere(nume);
            if !x[f..].starts_with(inchis.as_str()) {
                return Err(Eroare::Eticheta);
            }
            let v = decodeaza(&x[i..f], false)?;
            match t {
                0 => p.titlu = v,
                1 => p.ns = v,
                2 => {
                    p.id = v;
                    am_id = true;
                }
                _ => p.text = v,
            }
            i = f + inchis.len();
            continue;
        }
        stiva.push(nume);
    }
    if !stiva.is_empty() {
        return Err(Eroare::Neterminata);
    }
    Ok(p)
}

fn format_inchidere(nume: &str) -> String {
    let mut s = String::from("</");
    s.push_str(nume);
    s.push('>');
    s
}

/// Paginile dintr-un șir de octeți care vine pe bucăți.
#[derive(Default)]
pub struct Pagini {
    buf: Vec<u8>,
    poz: usize,
    /// Câte pagini s-au dat până acum.
    pub date: usize,
}

impl Pagini {
    /// Un cititor gol.
    pub fn nou() -> Self {
        Self::default()
    }
    /// Adaugă octeți (o bucată din arhiva dezarhivată).
    pub fn adauga(&mut self, octeti: &[u8]) {
        if self.poz > 0 && self.poz * 2 > self.buf.len() {
            self.buf.drain(..self.poz);
            self.poz = 0;
        }
        self.buf.extend_from_slice(octeti);
    }
    /// Pagina următoare, dacă e întreagă în ce s-a adăugat până acum.
    pub fn urmatoarea(&mut self) -> Option<Result<Pagina, Eroare>> {
        let st = cauta(&self.buf, b"<page>", self.poz)?;
        let sf = cauta(&self.buf, b"</page>", st)? + b"</page>".len();
        self.poz = sf;
        self.date += 1;
        Some(match core::str::from_utf8(&self.buf[st..sf]) {
            Ok(s) => pagina(s),
            Err(_) => Err(Eroare::Utf8),
        })
    }
    /// La sfârșitul arhivei: eroare dacă a rămas o pagină începută.
    pub fn sfarsit(&self) -> Result<(), Eroare> {
        match cauta(&self.buf, b"<page>", self.poz) {
            Some(_) => Err(Eroare::Neterminata),
            None => Ok(()),
        }
    }
}

/// Un rând din `articole.jsonl`: `{"id": …, "title": …, "text": …}`, ca `json.dumps(…, ensure_ascii=False)` + `\n`.
pub fn rand_jsonl(id: &str, titlu: &str, text: &str) -> String {
    let mut s = String::with_capacity(text.len() + titlu.len() + 48);
    s.push_str("{\"id\": ");
    crate::pyjson::text(id, &mut s);
    s.push_str(", \"title\": ");
    crate::pyjson::text(titlu, &mut s);
    s.push_str(", \"text\": ");
    crate::pyjson::text(text, &mut s);
    s.push_str("}\n");
    s
}
