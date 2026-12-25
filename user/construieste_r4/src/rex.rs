//! Copiat din `e25-pachete/pachet_kronos/src/rex.rs` (scris de echipa noastră); e25-note a adăugat steagul `i` pe o
//! bucată, `(?i: … )` (îl folosesc tiparele din `construieste.py` al lui R4). Restul e neschimbat.
//!
//! Expresiile regulate de care are nevoie lanțul conversației Kronos, cu rezultatele modulului `re` din Python 3.12
//! (pe text Unicode, `str`), scrise de noi după documentația publică a lui `re` (sintaxa, regulile potrivirilor goale
//! din 3.7, steagurile). Motorul e unul cu întoarcere (backtracking), ca al lui Python, deci ordinea în care se încearcă
//! variantele (stânga întâi, lacom / leneș) e aceeași.
//!
//! Subsetul (inventarul din `proba/inventar_re.py`): litere, `.`, clase `[...]` (intervale, negare, `\d \D \s \S \w \W`),
//! `^ $ \A \Z \b \B`, alternări, grupuri `( )`, `(?: )`, `(?P<nume> )`, repetări `* + ? {m,n}` lacome și leneșe,
//! privirile `(?= )`, `(?! )`, `(?<= )`, `(?<! )` (înapoi: lățime fixă), steagurile `I` (2), `M` (8), `S` (16) la
//! compilare sau `(?ims)` la început. Restul (trimiteri înapoi, grupuri atomice, `X`, `A`) e refuzat cu o eroare.
//!
//! Indicii sunt în caractere (puncte de cod), ca în Python; [`Potrivire::text`] dă bucata ca `String`.
//! Clasele `\d \s \w` sunt `str.isdecimal() / isspace() / isalnum() or "_"` (tabelele din `unicode_clase.rs`), iar
//! `I` compară literele mici simple (`MICI` + U+0130 → `i`) plus tabelul de excepții al lui Python (`EXTRA`).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::unicode_clase::{ALNUM, DECIMAL, SPATIU};
use crate::unicode_mici::MICI;

pub const I: u32 = 2;
pub const M: u32 = 8;
pub const S: u32 = 16;

/// Literele care, la `IGNORECASE`, se potrivesc și cu altele decât forma lor mică (`re._casefix._EXTRA_CASES` din
/// Python 3.12.3, scos cu `proba/tabel_rex.py`; cheia și valorile sunt litere mici).
static EXTRA: [(u32, &[u32]); 50] = [
    (0x69, &[0x131]), (0x73, &[0x17f]), (0xb5, &[0x3bc]), (0x131, &[0x69]), (0x17f, &[0x73]), (0x345, &[0x3b9, 0x1fbe]),
    (0x390, &[0x1fd3]), (0x3b0, &[0x1fe3]), (0x3b2, &[0x3d0]), (0x3b5, &[0x3f5]), (0x3b8, &[0x3d1]),
    (0x3b9, &[0x345, 0x1fbe]), (0x3ba, &[0x3f0]), (0x3bc, &[0xb5]), (0x3c0, &[0x3d6]), (0x3c1, &[0x3f1]),
    (0x3c2, &[0x3c3]), (0x3c3, &[0x3c2]), (0x3c6, &[0x3d5]), (0x3d0, &[0x3b2]), (0x3d1, &[0x3b8]), (0x3d5, &[0x3c6]),
    (0x3d6, &[0x3c0]), (0x3f0, &[0x3ba]), (0x3f1, &[0x3c1]), (0x3f5, &[0x3b5]), (0x432, &[0x1c80]), (0x434, &[0x1c81]),
    (0x43e, &[0x1c82]), (0x441, &[0x1c83]), (0x442, &[0x1c84, 0x1c85]), (0x44a, &[0x1c86]), (0x463, &[0x1c87]),
    (0x1c80, &[0x432]), (0x1c81, &[0x434]), (0x1c82, &[0x43e]), (0x1c83, &[0x441]), (0x1c84, &[0x442, 0x1c85]),
    (0x1c85, &[0x442, 0x1c84]), (0x1c86, &[0x44a]), (0x1c87, &[0x463]), (0x1c88, &[0xa64b]), (0x1e61, &[0x1e9b]),
    (0x1e9b, &[0x1e61]), (0x1fbe, &[0x345, 0x3b9]), (0x1fd3, &[0x390]), (0x1fe3, &[0x3b0]), (0xa64b, &[0x1c88]),
    (0xfb05, &[0xfb06]), (0xfb06, &[0xfb05]),
];

fn in_intervale(t: &[(u32, u32)], c: u32) -> bool {
    t.binary_search_by(|&(a, b)| {
        if b < c {
            core::cmp::Ordering::Less
        } else if a > c {
            core::cmp::Ordering::Greater
        } else {
            core::cmp::Ordering::Equal
        }
    })
    .is_ok()
}

/// Litera mică simplă (`_sre.unicode_tolower`): ca `lower()`, dar U+0130 dă `i`, nu două caractere.
pub fn mica_simpla(c: char) -> char {
    if (c as u32) < 0x80 {
        return c.to_ascii_lowercase();
    }
    if c == '\u{130}' {
        return 'i';
    }
    match MICI.binary_search_by_key(&(c as u32), |&(x, _)| x) {
        Ok(k) => char::from_u32(MICI[k].1[0]).unwrap_or(c),
        Err(_) => c,
    }
}

fn extra(c: char) -> &'static [u32] {
    match EXTRA.binary_search_by_key(&(c as u32), |&(x, _)| x) {
        Ok(k) => EXTRA[k].1,
        Err(_) => &[],
    }
}

fn e_cuvant(c: char) -> bool {
    c == '_' || in_intervale(&ALNUM, c as u32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cat {
    Cifra,
    NuCifra,
    Spatiu,
    NuSpatiu,
    Cuvant,
    NuCuvant,
}

impl Cat {
    fn are(self, c: char) -> bool {
        match self {
            Cat::Cifra => in_intervale(&DECIMAL, c as u32),
            Cat::NuCifra => !in_intervale(&DECIMAL, c as u32),
            Cat::Spatiu => in_intervale(&SPATIU, c as u32),
            Cat::NuSpatiu => !in_intervale(&SPATIU, c as u32),
            Cat::Cuvant => e_cuvant(c),
            Cat::NuCuvant => !e_cuvant(c),
        }
    }
}

#[derive(Clone, Debug)]
enum Elem {
    Car(char),
    Interval(char, char),
    Cat(Cat),
}

#[derive(Clone, Debug)]
struct Clasa {
    neg: bool,
    elem: Vec<Elem>,
    /// la `I`: caracterul se pune întâi la litera mică
    mica: bool,
}

impl Clasa {
    fn are(&self, c: char) -> bool {
        let c = if self.mica { mica_simpla(c) } else { c };
        let da = self.elem.iter().any(|e| match *e {
            Elem::Car(x) => x == c,
            Elem::Interval(a, b) => a <= c && c <= b,
            Elem::Cat(k) => k.are(c),
        });
        da != self.neg
    }

    /// Forma pentru `IGNORECASE`: literele și intervalele trec la litere mici (+ excepțiile), ca `_compile_charset`.
    fn la_mica(self) -> Clasa {
        let mut elem = Vec::new();
        let pune = |c: char, elem: &mut Vec<Elem>| {
            let l = mica_simpla(c);
            elem.push(Elem::Car(l));
            for &x in extra(l) {
                elem.push(Elem::Car(char::from_u32(x).unwrap_or(l)));
            }
        };
        for e in self.elem {
            match e {
                Elem::Car(c) => pune(c, &mut elem),
                Elem::Interval(a, b) => {
                    let toate_mici = (a as u32..=b as u32)
                        .filter_map(char::from_u32)
                        .all(|c| mica_simpla(c) == c && extra(c).is_empty());
                    if toate_mici || (b as u32 - a as u32) > 0x30000 {
                        elem.push(Elem::Interval(a, b));
                    } else {
                        for c in (a as u32..=b as u32).filter_map(char::from_u32) {
                            pune(c, &mut elem);
                        }
                    }
                }
                Elem::Cat(k) => elem.push(Elem::Cat(k)),
            }
        }
        Clasa { neg: self.neg, elem, mica: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Anc {
    Inceput,
    Sfarsit,
    InceputText,
    SfarsitText,
    Margine,
    NuMargine,
}

#[derive(Clone, Debug)]
enum Nod {
    Gol,
    Car(char),
    Orice,
    Clasa(Clasa),
    Anc(Anc),
    Grup(Option<usize>, Box<Nod>),
    Concat(Vec<Nod>),
    Alt(Vec<Nod>),
    Rep { n: Box<Nod>, min: u32, max: Option<u32>, lacom: bool },
    Priv { inainte: bool, neg: bool, n: Box<Nod> },
    /// `(?i: … )`: steagurile adăugate doar pe bucată
    Steag(u32, Box<Nod>),
}

/// De ce nu s-a putut compila un tipar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eroare {
    pub mesaj: &'static str,
    pub poz: usize,
}

struct Analizor<'a> {
    t: &'a [char],
    p: usize,
    grupuri: usize,
    nume: Vec<(String, usize)>,
    steaguri: u32,
}

fn err<T>(mesaj: &'static str, poz: usize) -> Result<T, Eroare> {
    Err(Eroare { mesaj, poz })
}

impl<'a> Analizor<'a> {
    fn vezi(&self) -> Option<char> {
        self.t.get(self.p).copied()
    }

    fn alternare(&mut self) -> Result<Nod, Eroare> {
        let mut ramuri = vec![self.concat()?];
        while self.vezi() == Some('|') {
            self.p += 1;
            ramuri.push(self.concat()?);
        }
        Ok(if ramuri.len() == 1 { ramuri.pop().unwrap() } else { Nod::Alt(ramuri) })
    }

    fn concat(&mut self) -> Result<Nod, Eroare> {
        let mut v = Vec::new();
        while let Some(c) = self.vezi() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom()?;
            let atom = self.repetare(atom)?;
            v.push(atom);
        }
        Ok(match v.len() {
            0 => Nod::Gol,
            1 => v.pop().unwrap(),
            _ => Nod::Concat(v),
        })
    }

    fn numar(&mut self) -> Option<u32> {
        let i = self.p;
        while matches!(self.vezi(), Some('0'..='9')) {
            self.p += 1;
        }
        if self.p == i {
            return None;
        }
        let mut n: u32 = 0;
        for &c in &self.t[i..self.p] {
            n = n.saturating_mul(10).saturating_add(c as u32 - '0' as u32);
        }
        Some(n)
    }

    fn repetare(&mut self, atom: Nod) -> Result<Nod, Eroare> {
        let (min, max) = match self.vezi() {
            Some('*') => {
                self.p += 1;
                (0, None)
            }
            Some('+') => {
                self.p += 1;
                (1, None)
            }
            Some('?') => {
                self.p += 1;
                (0, Some(1))
            }
            Some('{') => {
                let inapoi = self.p;
                self.p += 1;
                let lo = self.numar();
                let (lo, hi) = if self.vezi() == Some(',') {
                    self.p += 1;
                    (lo.unwrap_or(0), self.numar())
                } else {
                    match lo {
                        Some(n) => (n, Some(n)),
                        None => {
                            self.p = inapoi;
                            return Ok(atom);
                        }
                    }
                };
                if self.vezi() != Some('}') {
                    self.p = inapoi;
                    return Ok(atom);
                }
                self.p += 1;
                if let Some(h) = hi {
                    if h < lo {
                        return err("min repeat greater than max repeat", self.p);
                    }
                }
                (lo, hi)
            }
            _ => return Ok(atom),
        };
        if matches!(atom, Nod::Gol | Nod::Anc(_) | Nod::Rep { .. }) {
            return err("nothing to repeat / multiple repeat", self.p);
        }
        let mut lacom = true;
        match self.vezi() {
            Some('?') => {
                self.p += 1;
                lacom = false;
            }
            Some('+') => return err("possessive repeat (neacceptat)", self.p),
            _ => {}
        }
        Ok(Nod::Rep { n: Box::new(atom), min, max, lacom })
    }

    fn escape_comun(&mut self, c: char) -> Result<Option<char>, Eroare> {
        // \a \f \n \r \t \v \\ \xhh \uhhhh \Uhhhhhhhh și semnele care nu sunt litere / cifre ASCII
        Ok(Some(match c {
            'a' => '\x07',
            'f' => '\x0c',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\x0b',
            'x' | 'u' | 'U' => {
                let n = match c {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let mut v = 0u32;
                for _ in 0..n {
                    let d = self.vezi().and_then(|d| d.to_digit(16));
                    match d {
                        Some(d) => {
                            v = v * 16 + d;
                            self.p += 1;
                        }
                        None => return err("bad escape (hex)", self.p),
                    }
                }
                match char::from_u32(v) {
                    Some(x) => x,
                    None => return err("bad escape (hex)", self.p),
                }
            }
            c if c.is_ascii_alphanumeric() => return Ok(None),
            c => c,
        }))
    }

    fn cat(c: char) -> Option<Cat> {
        Some(match c {
            'd' => Cat::Cifra,
            'D' => Cat::NuCifra,
            's' => Cat::Spatiu,
            'S' => Cat::NuSpatiu,
            'w' => Cat::Cuvant,
            'W' => Cat::NuCuvant,
            _ => return None,
        })
    }

    fn clasa(&mut self) -> Result<Nod, Eroare> {
        // după '['
        let mut neg = false;
        if self.vezi() == Some('^') {
            neg = true;
            self.p += 1;
        }
        let mut elem = Vec::new();
        let mut primul = true;
        loop {
            let c = match self.vezi() {
                None => return err("unterminated character set", self.p),
                Some(c) => c,
            };
            if c == ']' && !primul {
                self.p += 1;
                break;
            }
            primul = false;
            self.p += 1;
            let st: Elem = if c == '\\' {
                let e = match self.vezi() {
                    None => return err("bad escape (end of pattern)", self.p),
                    Some(e) => e,
                };
                self.p += 1;
                if let Some(k) = Self::cat(e) {
                    Elem::Cat(k)
                } else if e == 'b' {
                    Elem::Car('\x08')
                } else {
                    match self.escape_comun(e)? {
                        Some(x) => Elem::Car(x),
                        None => return err("bad escape in set", self.p),
                    }
                }
            } else {
                Elem::Car(c)
            };
            // un interval „a-b”
            if let Elem::Car(a) = st {
                if self.vezi() == Some('-') && self.t.get(self.p + 1).is_some_and(|&x| x != ']') {
                    self.p += 1;
                    let b = self.vezi().unwrap();
                    self.p += 1;
                    let b = if b == '\\' {
                        let e = match self.vezi() {
                            None => return err("bad escape (end of pattern)", self.p),
                            Some(e) => e,
                        };
                        self.p += 1;
                        if e == 'b' {
                            '\x08'
                        } else {
                            match self.escape_comun(e)? {
                                Some(x) => x,
                                None => return err("bad character range", self.p),
                            }
                        }
                    } else {
                        b
                    };
                    if b < a {
                        return err("bad character range", self.p);
                    }
                    elem.push(Elem::Interval(a, b));
                    continue;
                }
            }
            elem.push(st);
        }
        Ok(Nod::Clasa(Clasa { neg, elem, mica: false }))
    }

    fn atom(&mut self) -> Result<Nod, Eroare> {
        let c = self.vezi().unwrap();
        self.p += 1;
        Ok(match c {
            '.' => Nod::Orice,
            '^' => Nod::Anc(Anc::Inceput),
            '$' => Nod::Anc(Anc::Sfarsit),
            '[' => self.clasa()?,
            '*' | '+' | '?' => return err("nothing to repeat", self.p - 1),
            '{' => {
                // un '{' care nu e repetare e literă (ca în Python); repetarea lui o tratează `repetare`
                Nod::Car('{')
            }
            '\\' => {
                let e = match self.vezi() {
                    None => return err("bad escape (end of pattern)", self.p),
                    Some(e) => e,
                };
                self.p += 1;
                if let Some(k) = Self::cat(e) {
                    Nod::Clasa(Clasa { neg: false, elem: vec![Elem::Cat(k)], mica: false })
                } else {
                    match e {
                        'b' => Nod::Anc(Anc::Margine),
                        'B' => Nod::Anc(Anc::NuMargine),
                        'A' => Nod::Anc(Anc::InceputText),
                        'Z' => Nod::Anc(Anc::SfarsitText),
                        _ => match self.escape_comun(e)? {
                            Some(x) => Nod::Car(x),
                            None => return err("bad escape / backreference (neacceptat)", self.p),
                        },
                    }
                }
            }
            '(' => self.grup()?,
            c => Nod::Car(c),
        })
    }

    fn grup(&mut self) -> Result<Nod, Eroare> {
        // după '('
        let deschis = self.p - 1;
        if self.vezi() == Some('?') {
            self.p += 1;
            let c = self.vezi();
            self.p += 1;
            match c {
                Some(':') => {
                    let n = self.alternare()?;
                    self.inchide()?;
                    return Ok(Nod::Grup(None, Box::new(n)));
                }
                Some('=') | Some('!') => {
                    let n = self.alternare()?;
                    self.inchide()?;
                    return Ok(Nod::Priv { inainte: true, neg: c == Some('!'), n: Box::new(n) });
                }
                Some('<') if matches!(self.vezi(), Some('=') | Some('!')) => {
                    let neg = self.vezi() == Some('!');
                    self.p += 1;
                    let n = self.alternare()?;
                    self.inchide()?;
                    if latime(&n).is_none() {
                        return err("look-behind requires fixed-width pattern", self.p);
                    }
                    return Ok(Nod::Priv { inainte: false, neg, n: Box::new(n) });
                }
                Some('P') if self.vezi() == Some('<') => {
                    self.p += 1;
                    let i = self.p;
                    while self.vezi().is_some_and(|x| x != '>') {
                        self.p += 1;
                    }
                    if self.vezi() != Some('>') || self.p == i {
                        return err("missing group name", self.p);
                    }
                    let nume: String = self.t[i..self.p].iter().collect();
                    self.p += 1;
                    self.grupuri += 1;
                    let g = self.grupuri;
                    self.nume.push((nume, g));
                    let n = self.alternare()?;
                    self.inchide()?;
                    return Ok(Nod::Grup(Some(g), Box::new(n)));
                }
                Some(x) if matches!(x, 'i' | 'm' | 's') => {
                    // steaguri globale „(?ims)”: Python 3.11+ le acceptă doar la începutul tiparului
                    let mut st = 0;
                    let mut x = x;
                    loop {
                        st |= match x {
                            'i' => I,
                            'm' => M,
                            's' => S,
                            _ => return err("unknown flag (neacceptat)", self.p),
                        };
                        match self.vezi() {
                            Some(')') | Some(':') => {
                                self.p += 1;
                                break;
                            }
                            Some(y) => {
                                self.p += 1;
                                x = y;
                            }
                            None => return err("missing ), unterminated subpattern", self.p),
                        }
                    }
                    if self.t.get(self.p - 1) == Some(&':') {
                        // „(?i: … )”: steagul doar pe bucată (e25-note); `m` și `s` pe bucată nu sunt acceptate
                        if st != I {
                            return err("steag pe bucată neacceptat (doar i)", self.p);
                        }
                        let n = self.alternare()?;
                        self.inchide()?;
                        return Ok(Nod::Steag(st, Box::new(n)));
                    }
                    if deschis != 0 {
                        return err("global flags not at the start of the expression", deschis);
                    }
                    self.steaguri |= st;
                    return Ok(Nod::Gol);
                }
                _ => return err("unknown extension (neacceptat)", self.p),
            }
        }
        self.grupuri += 1;
        let g = self.grupuri;
        let n = self.alternare()?;
        self.inchide()?;
        Ok(Nod::Grup(Some(g), Box::new(n)))
    }

    fn inchide(&mut self) -> Result<(), Eroare> {
        if self.vezi() == Some(')') {
            self.p += 1;
            Ok(())
        } else {
            err("missing ), unterminated subpattern", self.p)
        }
    }
}

/// Lățimea fixă (în caractere) a unui nod, sau None dacă variază.
fn latime(n: &Nod) -> Option<usize> {
    match n {
        Nod::Gol | Nod::Anc(_) | Nod::Priv { .. } => Some(0),
        Nod::Car(_) | Nod::Orice | Nod::Clasa(_) => Some(1),
        Nod::Grup(_, x) | Nod::Steag(_, x) => latime(x),
        Nod::Concat(v) => v.iter().map(latime).sum(),
        Nod::Alt(v) => {
            let w = latime(&v[0])?;
            for x in &v[1..] {
                if latime(x)? != w {
                    return None;
                }
            }
            Some(w)
        }
        Nod::Rep { n, min, max, .. } => {
            if Some(*min) == *max {
                Some(latime(n)? * *min as usize)
            } else {
                None
            }
        }
    }
}

fn poate_gol(n: &Nod) -> bool {
    match n {
        Nod::Gol | Nod::Anc(_) | Nod::Priv { .. } => true,
        Nod::Car(_) | Nod::Orice | Nod::Clasa(_) => false,
        Nod::Grup(_, x) | Nod::Steag(_, x) => poate_gol(x),
        Nod::Concat(v) => v.iter().all(poate_gol),
        Nod::Alt(v) => v.iter().any(poate_gol),
        Nod::Rep { n, min, .. } => *min == 0 || poate_gol(n),
    }
}

#[derive(Clone, Debug)]
enum Inst {
    Car(char),
    /// la `I`: litera mică a caracterului = prima, sau una dintre excepții
    CarI(char, &'static [u32]),
    Orice,
    OriceNl,
    Clasa(usize),
    Split(usize, usize),
    Jmp(usize),
    Salv(usize),
    Anc(Anc),
    Priv(usize),
    Marcheaza(usize),
    /// după o trecere prin corpul unei repetări care poate fi gol: dacă poziția n-a avansat de la `Marcheaza`, trecerea
    /// (goală) e primită, dar repetarea se oprește (sare la ieșire), ca `MAX_UNTIL` / `MIN_UNTIL` din `_sre`
    Progres(usize, usize),
    Gata,
}

#[derive(Clone, Debug)]
struct Privire {
    pc: usize,
    inainte: bool,
    neg: bool,
    latime: usize,
}

/// Un tipar compilat (ca `re.compile(tipar, steaguri)`).
#[derive(Clone, Debug)]
pub struct Regex {
    prog: Vec<Inst>,
    clase: Vec<Clasa>,
    priviri: Vec<Privire>,
    registre: usize,
    /// numărul grupurilor cu captură (`Pattern.groups`)
    pub grupuri: usize,
    /// numele grupurilor (`Pattern.groupindex`)
    pub nume: Vec<(String, usize)>,
    /// steagurile efective (`Pattern.flags` fără `UNICODE`)
    pub steaguri: u32,
}

struct Compilator {
    prog: Vec<Inst>,
    clase: Vec<Clasa>,
    priviri: Vec<Privire>,
    registre: usize,
    steaguri: u32,
}

impl Compilator {
    fn pune(&mut self, i: Inst) -> usize {
        self.prog.push(i);
        self.prog.len() - 1
    }

    fn registru(&mut self, trebuie: bool) -> usize {
        if trebuie {
            self.registre += 1;
            self.registre - 1
        } else {
            0
        }
    }

    fn nod(&mut self, n: &Nod) {
        match n {
            Nod::Gol => {}
            Nod::Car(c) => {
                if self.steaguri & I != 0 {
                    let l = mica_simpla(*c);
                    self.pune(Inst::CarI(l, extra(l)));
                } else {
                    self.pune(Inst::Car(*c));
                }
            }
            Nod::Orice => {
                self.pune(if self.steaguri & S != 0 { Inst::OriceNl } else { Inst::Orice });
            }
            Nod::Clasa(k) => {
                let k = if self.steaguri & I != 0 { k.clone().la_mica() } else { k.clone() };
                self.clase.push(k);
                let i = self.clase.len() - 1;
                self.pune(Inst::Clasa(i));
            }
            Nod::Anc(a) => {
                self.pune(Inst::Anc(*a));
            }
            Nod::Grup(g, x) => {
                if let Some(g) = g {
                    self.pune(Inst::Salv(2 * g));
                    self.nod(x);
                    self.pune(Inst::Salv(2 * g + 1));
                } else {
                    self.nod(x);
                }
            }
            Nod::Concat(v) => {
                for x in v {
                    self.nod(x);
                }
            }
            Nod::Steag(st, x) => {
                let inainte = self.steaguri;
                self.steaguri |= *st;
                self.nod(x);
                self.steaguri = inainte;
            }
            Nod::Alt(v) => {
                let mut salturi = Vec::new();
                for (k, x) in v.iter().enumerate() {
                    if k + 1 < v.len() {
                        let s = self.pune(Inst::Split(0, 0));
                        self.nod(x);
                        salturi.push(self.pune(Inst::Jmp(0)));
                        let urm = self.prog.len();
                        self.prog[s] = Inst::Split(s + 1, urm);
                    } else {
                        self.nod(x);
                    }
                }
                let sf = self.prog.len();
                for s in salturi {
                    self.prog[s] = Inst::Jmp(sf);
                }
            }
            Nod::Rep { n, min, max, lacom } => {
                for _ in 0..*min {
                    self.nod(n);
                }
                match max {
                    None => {
                        let gol = poate_gol(n);
                        let reg = self.registru(gol);
                        let l = self.pune(Inst::Split(0, 0));
                        if gol {
                            self.pune(Inst::Marcheaza(reg));
                        }
                        self.nod(n);
                        let pr = if gol { Some(self.pune(Inst::Progres(reg, 0))) } else { None };
                        self.pune(Inst::Jmp(l));
                        let sf = self.prog.len();
                        self.prog[l] = if *lacom { Inst::Split(l + 1, sf) } else { Inst::Split(sf, l + 1) };
                        if let Some(pr) = pr {
                            self.prog[pr] = Inst::Progres(reg, sf);
                        }
                    }
                    Some(mx) => {
                        let gol = poate_gol(n);
                        let reg = self.registru(gol);
                        let mut splituri = Vec::new();
                        let mut progrese = Vec::new();
                        for _ in *min..*mx {
                            splituri.push(self.pune(Inst::Split(0, 0)));
                            if gol {
                                self.pune(Inst::Marcheaza(reg));
                            }
                            self.nod(n);
                            if gol {
                                progrese.push(self.pune(Inst::Progres(reg, 0)));
                            }
                        }
                        let sf = self.prog.len();
                        for s in splituri {
                            self.prog[s] = if *lacom { Inst::Split(s + 1, sf) } else { Inst::Split(sf, s + 1) };
                        }
                        for pr in progrese {
                            self.prog[pr] = Inst::Progres(reg, sf);
                        }
                    }
                }
            }
            Nod::Priv { inainte, neg, n } => {
                // subprogramul privirii stă în același vector, sărit de un Jmp
                let lat = latime(n).unwrap_or(0);
                let i = self.priviri.len();
                self.priviri.push(Privire { pc: 0, inainte: *inainte, neg: *neg, latime: lat });
                self.pune(Inst::Priv(i));
                let j = self.pune(Inst::Jmp(0));
                self.priviri[i].pc = self.prog.len();
                self.nod(n);
                self.pune(Inst::Gata);
                let sf = self.prog.len();
                self.prog[j] = Inst::Jmp(sf);
            }
        }
    }
}

/// O potrivire: intervalele grupurilor (0 = toată potrivirea), în caractere; None = grupul nu participă.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Potrivire {
    pub grupuri: Vec<Option<(usize, usize)>>,
}

impl Potrivire {
    pub fn start(&self) -> usize {
        self.grupuri[0].unwrap().0
    }
    pub fn end(&self) -> usize {
        self.grupuri[0].unwrap().1
    }
    /// `m.group(g)` ca text.
    pub fn text(&self, g: usize, t: &[char]) -> Option<String> {
        self.grupuri.get(g).copied().flatten().map(|(a, b)| t[a..b].iter().collect())
    }
}

enum Cadru {
    Incearca(usize, usize),
    Cap(usize, usize),
    Reg(usize, usize),
}

const NIMIC: usize = usize::MAX;

struct Cerinte {
    /// respinge potrivirea goală care se termină aici („must_advance”)
    respinge_gol: Option<usize>,
    /// potrivirea trebuie să se termine la sfârșitul textului (`fullmatch`)
    pana_la_capat: bool,
}

impl Regex {
    /// `re.compile(tipar, steaguri)`; steagurile acceptate: [`I`], [`M`], [`S`].
    pub fn nou(tipar: &str, steaguri: u32) -> Result<Regex, Eroare> {
        if steaguri & !(I | M | S) != 0 {
            return err("steag neacceptat", 0);
        }
        let t: Vec<char> = tipar.chars().collect();
        let mut a = Analizor { t: &t, p: 0, grupuri: 0, nume: Vec::new(), steaguri };
        let n = a.alternare()?;
        if a.p < t.len() {
            return err("unbalanced parenthesis", a.p);
        }
        let mut c = Compilator { prog: Vec::new(), clase: Vec::new(), priviri: Vec::new(), registre: 0, steaguri: a.steaguri };
        c.pune(Inst::Salv(0));
        c.nod(&n);
        c.pune(Inst::Salv(1));
        c.pune(Inst::Gata);
        Ok(Regex {
            prog: c.prog,
            clase: c.clase,
            priviri: c.priviri,
            registre: c.registre,
            grupuri: a.grupuri,
            nume: a.nume,
            steaguri: a.steaguri,
        })
    }

    fn ancora(&self, a: Anc, t: &[char], p: usize) -> bool {
        let n = t.len();
        match a {
            Anc::Inceput => p == 0 || (self.steaguri & M != 0 && t[p - 1] == '\n'),
            Anc::Sfarsit => {
                if self.steaguri & M != 0 {
                    p == n || t[p] == '\n'
                } else {
                    p == n || (p + 1 == n && t[p] == '\n')
                }
            }
            Anc::InceputText => p == 0,
            Anc::SfarsitText => p == n,
            Anc::Margine | Anc::NuMargine => {
                if n == 0 {
                    return false;
                }
                let inainte = p > 0 && e_cuvant(t[p - 1]);
                let dupa = p < n && e_cuvant(t[p]);
                (inainte != dupa) == (a == Anc::Margine)
            }
        }
    }

    /// Rulează programul de la `pc` la poziția `p`; întoarce sfârșitul, cu `cap` completat.
    fn ruleaza(&self, t: &[char], pc0: usize, p0: usize, cap: &mut [usize], reg: &mut [usize], cer: &Cerinte) -> Option<usize> {
        let mut stiva: Vec<Cadru> = Vec::new();
        let (mut pc, mut p) = (pc0, p0);
        loop {
            let ok = match &self.prog[pc] {
                Inst::Car(c) => {
                    if p < t.len() && t[p] == *c {
                        p += 1;
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::CarI(l, ex) => {
                    if p < t.len() {
                        let m = mica_simpla(t[p]);
                        if m == *l || ex.contains(&(m as u32)) {
                            p += 1;
                            pc += 1;
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                }
                Inst::Orice => {
                    if p < t.len() && t[p] != '\n' {
                        p += 1;
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::OriceNl => {
                    if p < t.len() {
                        p += 1;
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Clasa(k) => {
                    if p < t.len() && self.clase[*k].are(t[p]) {
                        p += 1;
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Split(a, b) => {
                    stiva.push(Cadru::Incearca(*b, p));
                    pc = *a;
                    true
                }
                Inst::Jmp(a) => {
                    pc = *a;
                    true
                }
                Inst::Salv(s) => {
                    stiva.push(Cadru::Cap(*s, cap[*s]));
                    cap[*s] = p;
                    pc += 1;
                    true
                }
                Inst::Anc(a) => {
                    if self.ancora(*a, t, p) {
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Marcheaza(r) => {
                    stiva.push(Cadru::Reg(*r, reg[*r]));
                    reg[*r] = p;
                    pc += 1;
                    true
                }
                Inst::Progres(r, iesire) => {
                    pc = if reg[*r] != p { pc + 1 } else { *iesire };
                    true
                }
                Inst::Priv(i) => {
                    let pv = &self.priviri[*i];
                    let start = if pv.inainte {
                        Some(p)
                    } else if p >= pv.latime {
                        Some(p - pv.latime)
                    } else {
                        None
                    };
                    let mut cap2: Vec<usize> = cap.to_vec();
                    let mut reg2: Vec<usize> = reg.to_vec();
                    let gasit = match start {
                        Some(s) => self
                            .ruleaza(t, pv.pc, s, &mut cap2, &mut reg2, &Cerinte { respinge_gol: None, pana_la_capat: false })
                            .is_some(),
                        None => false,
                    };
                    if gasit != pv.neg {
                        if gasit {
                            for s in 0..cap.len() {
                                if cap2[s] != cap[s] {
                                    stiva.push(Cadru::Cap(s, cap[s]));
                                    cap[s] = cap2[s];
                                }
                            }
                        }
                        pc += 1; // la Jmp-ul care sare peste subprogram
                        true
                    } else {
                        false
                    }
                }
                Inst::Gata => {
                    let bun = !(cer.respinge_gol == Some(p)) && (!cer.pana_la_capat || p == t.len());
                    if bun {
                        return Some(p);
                    }
                    false
                }
            };
            if ok {
                continue;
            }
            // înapoi
            loop {
                match stiva.pop() {
                    None => return None,
                    Some(Cadru::Cap(s, v)) => cap[s] = v,
                    Some(Cadru::Reg(r, v)) => reg[r] = v,
                    Some(Cadru::Incearca(a, q)) => {
                        pc = a;
                        p = q;
                        break;
                    }
                }
            }
        }
    }

    fn incearca_la(&self, t: &[char], s: usize, cer: &Cerinte) -> Option<Potrivire> {
        let mut cap = vec![NIMIC; 2 * (self.grupuri + 1)];
        let mut reg = vec![NIMIC; self.registre];
        self.ruleaza(t, 0, s, &mut cap, &mut reg, cer)?;
        let grupuri = (0..=self.grupuri)
            .map(|g| {
                let (a, b) = (cap[2 * g], cap[2 * g + 1]);
                if a == NIMIC || b == NIMIC {
                    None
                } else {
                    Some((a, b))
                }
            })
            .collect();
        Some(Potrivire { grupuri })
    }

    fn cauta_de_la(&self, t: &[char], start: usize, respinge_gol: bool) -> Option<Potrivire> {
        let cer = Cerinte { respinge_gol: if respinge_gol { Some(start) } else { None }, pana_la_capat: false };
        (start..=t.len()).find_map(|s| self.incearca_la(t, s, &cer))
    }

    /// `p.search(t)`.
    pub fn search(&self, t: &[char]) -> Option<Potrivire> {
        self.cauta_de_la(t, 0, false)
    }

    /// `p.match(t)`.
    pub fn r#match(&self, t: &[char]) -> Option<Potrivire> {
        self.incearca_la(t, 0, &Cerinte { respinge_gol: None, pana_la_capat: false })
    }

    /// `p.fullmatch(t)`.
    pub fn fullmatch(&self, t: &[char]) -> Option<Potrivire> {
        self.incearca_la(t, 0, &Cerinte { respinge_gol: None, pana_la_capat: true })
    }

    /// `list(p.finditer(t))`, cu regula potrivirilor goale din Python 3.7+ (după o potrivire goală, următoarea care
    /// începe în același loc trebuie să nu fie goală).
    pub fn finditer(&self, t: &[char]) -> Vec<Potrivire> {
        let mut v = Vec::new();
        let (mut p, mut gol) = (0, false);
        while p <= t.len() {
            match self.cauta_de_la(t, p, gol) {
                None => break,
                Some(m) => {
                    gol = m.end() == m.start();
                    p = m.end();
                    v.push(m);
                }
            }
        }
        v
    }

    /// `p.findall(t)`: fără grupuri, potrivirile; cu un grup, grupul 1; cu mai multe, toate (un grup absent = "").
    pub fn findall(&self, t: &[char]) -> Vec<Vec<String>> {
        let n = self.grupuri;
        self.finditer(t)
            .into_iter()
            .map(|m| {
                let g: Vec<usize> = if n == 0 { vec![0] } else { (1..=n).collect() };
                g.into_iter().map(|g| m.text(g, t).unwrap_or_default()).collect()
            })
            .collect()
    }

    /// `p.sub(sablon, t)`, cu șablonul în forma lui Python (`\1`, `\g<1>`, `\g<nume>`, `\n`, `\\`).
    pub fn sub(&self, sablon: &str, t: &[char]) -> Result<String, Eroare> {
        let parti = self.sablon(sablon)?;
        Ok(self.sub_cu(t, |m, t| {
            let mut s = String::new();
            for x in &parti {
                match x {
                    Parte::Text(a) => s.push_str(a),
                    Parte::Grup(g) => {
                        if let Some(v) = m.text(*g, t) {
                            s.push_str(&v);
                        }
                    }
                }
            }
            s
        }))
    }

    /// `p.sub(functie, t)`.
    pub fn sub_cu<F: FnMut(&Potrivire, &[char]) -> String>(&self, t: &[char], mut f: F) -> String {
        let mut out = String::new();
        let mut i = 0;
        for m in self.finditer(t) {
            out.extend(&t[i..m.start()]);
            out.push_str(&f(&m, t));
            i = m.end();
        }
        out.extend(&t[i..]);
        out
    }

    /// `p.split(t)` (fără limită): bucățile, cu grupurile între ele (None = grupul nu participă).
    pub fn split(&self, t: &[char]) -> Vec<Option<String>> {
        let mut out = Vec::new();
        let mut ultim = 0;
        for m in self.finditer(t) {
            out.push(Some(t[ultim..m.start()].iter().collect()));
            for g in 1..=self.grupuri {
                out.push(m.text(g, t));
            }
            ultim = m.end();
        }
        out.push(Some(t[ultim..].iter().collect()));
        out
    }

    fn sablon(&self, s: &str) -> Result<Vec<Parte>, Eroare> {
        let c: Vec<char> = s.chars().collect();
        let mut v = Vec::new();
        let mut txt = String::new();
        let mut i = 0;
        while i < c.len() {
            if c[i] != '\\' || i + 1 == c.len() {
                txt.push(c[i]);
                i += 1;
                continue;
            }
            let e = c[i + 1];
            i += 2;
            let grup = match e {
                'g' => {
                    if c.get(i) != Some(&'<') {
                        return err("missing <", i);
                    }
                    let j = i + 1;
                    let k = (j..c.len()).find(|&k| c[k] == '>').ok_or(Eroare { mesaj: "missing >", poz: i })?;
                    let nume: String = c[j..k].iter().collect();
                    i = k + 1;
                    match nume.parse::<usize>() {
                        Ok(g) => Some(g),
                        Err(_) => Some(
                            self.nume.iter().find(|(n, _)| *n == nume).map(|x| x.1).ok_or(Eroare { mesaj: "unknown group name", poz: i })?,
                        ),
                    }
                }
                '1'..='9' => {
                    let mut g = e as usize - '0' as usize;
                    if c.get(i).is_some_and(|x| x.is_ascii_digit()) {
                        g = g * 10 + (c[i] as usize - '0' as usize);
                        i += 1;
                    }
                    Some(g)
                }
                '0' => return err("escape octal în șablon (neacceptat)", i),
                'n' => {
                    txt.push('\n');
                    None
                }
                't' => {
                    txt.push('\t');
                    None
                }
                'r' => {
                    txt.push('\r');
                    None
                }
                '\\' => {
                    txt.push('\\');
                    None
                }
                x if x.is_ascii_alphabetic() => return err("bad escape în șablon", i),
                x => {
                    txt.push('\\');
                    txt.push(x);
                    None
                }
            };
            if let Some(g) = grup {
                if g > self.grupuri {
                    return err("invalid group reference", i);
                }
                if !txt.is_empty() {
                    v.push(Parte::Text(core::mem::take(&mut txt)));
                }
                v.push(Parte::Grup(g));
            }
        }
        if !txt.is_empty() {
            v.push(Parte::Text(txt));
        }
        Ok(v)
    }
}

enum Parte {
    Text(String),
    Grup(usize),
}
