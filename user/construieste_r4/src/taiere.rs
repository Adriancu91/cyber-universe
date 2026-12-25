//! Tăierea textului (`construieste.py`, rândurile 47–329 și 398–401): curățarea, Subiectele, itemii numerotați,
//! variantele a)–d), litera din barem și numărătorile pentru raport. Tiparele sunt cele din Python, scrise la fel, și se
//! potrivesc cu motorul `rex` (aceleași reguli ca modulul `re`).

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::{format, vec};

use note_r4::comun::{normalizeaza, upper};
use note_r4::py::{spatiu, strip};
use note_r4::text::lower;

use crate::rex::{Potrivire, Regex};
use crate::unicode_clase::DECIMAL;

pub const LITERE: [char; 4] = ['a', 'b', 'c', 'd'];

fn re(t: &str) -> Regex {
    Regex::nou(t, 0).expect("tipar")
}

pub fn ch(s: &str) -> Vec<char> {
    s.chars().collect()
}

fn s(c: &[char]) -> String {
    c.iter().collect()
}

/// `str.split()` (fără argument): bucățile dintre spațiile Unicode, fără cele goale.
pub fn split_ws(t: &str) -> Vec<&str> {
    t.split(spatiu).filter(|x| !x.is_empty()).collect()
}

/// `" ".join(t.split())`.
pub fn un_spatiu(t: &str) -> String {
    split_ws(t).join(" ")
}

/// `int(x)` pe o cifră Unicode `\d` (în tabelul `DECIMAL` fiecare interval începe cu 0, din 10 în 10).
fn cifra(c: char) -> u32 {
    let x = c as u32;
    for &(a, b) in DECIMAL.iter() {
        if a <= x && x <= b {
            return (x - a) % 10;
        }
    }
    0
}

/// Un `Counter` al lui Python, pentru numărătorile care se scriu sortate (`numarate`).
pub type Numarate = BTreeMap<String, i64>;

pub fn adauga(c: &mut Numarate, k: &str, n: i64) {
    *c.entry(String::from(k)).or_insert(0) += n;
}

/// Toate tiparele din `construieste.py`, compilate o dată.
pub struct Tipare {
    subiect: Regex,
    subsol: Regex,
    item: Regex,
    pub varianta: Regex,
    pub varianta_punct: Regex,
    punctaj: Regex,
    litera_doar: Regex,
    litera_singura: Regex,
    control: Regex,
    dupa_raspuns: Regex,
    alfanum: Regex,
    privata: Regex,
    spatii: Regex,
    punctaj_rand: Regex,
    instructiune: Regex,
    raspuns_corect: Regex,
    semne: Vec<(&'static str, Vec<Regex>)>,
    casute: Regex,
    adevarat: Regex,
    fals: Regex,
    forma: Vec<(&'static str, Regex)>,
    raspuns: Regex,
    inainte_litera: Regex,
    semn_dupa: Regex,
    litera_ro: Regex,
    nealfanum: Regex,
}

impl Default for Tipare {
    fn default() -> Self {
        Self::nou()
    }
}

impl Tipare {
    pub fn nou() -> Tipare {
        let semne_def: [(&str, &str, &str); 5] = [
            ("a) b) c) d)", r"(?<![0-9A-Za-zĂÂÎȘȚăâîșț])%s\)", "abcd"),
            ("A) B) C) D)", r"(?<![0-9A-Za-zĂÂÎȘȚăâîșț])%s\)", "ABCD"),
            ("a. b. c. d.", r"(?m)(?:^|\s)%s\.\s", "abcd"),
            ("A. B. C. D.", r"(?m)(?:^|\s)%s\.\s", "ABCD"),
            ("(a) (b) (c) (d)", r"\(%s\)", "abcd"),
        ];
        let semne = semne_def
            .iter()
            .map(|(fel, t, lit)| (*fel, lit.chars().map(|c| re(&t.replace("%s", &c.to_string()))).collect()))
            .collect();
        let forma = vec![
            ("varianta", re(r"(?i)\bvarianta\b")),
            ("răspuns", re(r"(?i)\br[ăa]spuns")),
            ("corect", re(r"(?i)\bcorect")),
            ("litera", re(r"(?i)\blitera\b")),
            ("„:”", re(r":")),
            ("ghilimele", re(r#"[„”\"«»]"#)),
            ("„/” sau „sau”", re(r"(?i)/|\bsau\b")),
        ];
        Tipare {
            subiect: re(r"(?im)^\s*SUBIECTUL\s+(?:(?:al\s+)?(I{1,3})(?:-lea)?|(I))\b\.?"),
            subsol: re(concat!(
                r"(?i)^(?:pagina\s+\d+\s+din\s+\d+|probă\s+scrisă.*|evaluarea\s+națională.*|examenul\s+de\s+",
                r"bacalaureat.*|ministerul\s+educației.*|centrul\s+național.*|test(?:ul)?\s+\d+|varianta\s+\d+|",
                r"model|\d+\s*/\s*\d+|•\s*toate\s+subiectele.*|•\s*timpul\s+de\s+lucru.*|•\s*se\s+acordă.*)$"
            )),
            item: re(r"(?m)^\s*(?:\(?\d+\s*p(?:uncte)?\)?\s+)?(\d{1,2})\.\s+(?=\S)"),
            varianta: re(r"(?<![0-9A-Za-zĂÂÎȘȚăâîșț])([a-d])\)\s*"),
            varianta_punct: re(r"(?<![0-9A-Za-zĂÂÎȘȚăâîșț.])([a-d])\.(?:[ \t]+|\n\s*|$)"),
            punctaj: re(r"(?<![0-9A-Za-z])\d+\s*p(?:uncte)?\b\.?"),
            litera_doar: re(concat!(
                r"(?:(?i:varianta(?:\s+corect[ăa])?|r[ăa]spuns(?:ul)?(?:\s+corect)?|litera)\s*[:\-–—]?\s*)?",
                r"([a-d])\s*[).]?\s*[.;,–—-]?"
            )),
            litera_singura: re(r"(?<![0-9A-Za-zĂÂÎȘȚăâîșț])([a-d])(?![0-9A-Za-zĂÂÎȘȚăâîșț])"),
            control: re(r"[\x00-\x08\x0b\x0e-\x1f\x7f]"),
            dupa_raspuns: re(concat!(
                r"(?i:r[ăa]spuns\w*\s+(?:\w+\s+){0,2}?corect\w*(?:\s+(?:este|e))?)\s*[:\-–—]\s*(?:(?i:varianta|litera)\s+)?",
                r"([a-d])(?=\s*(?:$|[).;,:–—\-(]))"
            )),
            alfanum: re(r"[0-9A-Za-zĂÂÎȘȚăâîșț]"),
            privata: re(r"[\ue000-\uf8ff]"),
            spatii: re(r"\s+"),
            punctaj_rand: re(r"(?im)^\s*\d+\s*p\s*$"),
            instructiune: re(r"(?i)^\s*(?:\(?\d+\s*(?:de\s+)?puncte\)?|citește|citiți|răspunde|scrie|notează|A\.|B\.)\s*"),
            raspuns_corect: re(r"(?i)r[ăa]spuns(?:ul)?\s+corect"),
            semne,
            casute: re(r"[□☐▢◻❑]"),
            adevarat: re(r"(?i)\badevărat\b"),
            fals: re(r"(?i)\bfals\b"),
            forma,
            raspuns: re(r"(?i)r[ăa]spuns"),
            inainte_litera: re(r"[:\-–—]\s*(?:(?i:varianta|litera)\s+)?$"),
            semn_dupa: re(r"[).;,:–—\-(]"),
            litera_ro: re(r"[A-Za-zĂÂÎȘȚăâîșț]"),
            nealfanum: re(r"[^a-z0-9]+"),
        }
    }

    // ------------------------------------------------------------ curățarea
    /// `curata(text)`: fără semnele de control, cu semnele Symbol din zona privată traduse, normalizat, fără `\f` și
    /// fără rândurile de subsol.
    pub fn curata(&self, text: &str) -> String {
        let t = self.control.sub_cu(&ch(text), |_, _| String::new());
        let t: String = t
            .chars()
            .map(|c| match pua_symbol(c) {
                Some(x) => x,
                None => {
                    let mut o = String::new();
                    o.push(c);
                    o
                }
            })
            .collect();
        let n = normalizeaza(&t);
        let rand: Vec<&str> = n.split('\n').filter(|r| *r != "\u{c}" && self.subsol.r#match(&ch(r)).is_none()).collect();
        rand.join("\n")
    }

    // ------------------------------------------------------------ Subiectele
    fn toate_sectiunile(&self, text: &[char]) -> Vec<(String, Vec<char>)> {
        let poz: Vec<(usize, usize, String)> = self
            .subiect
            .finditer(text)
            .into_iter()
            .map(|m| {
                let g = m.text(1, text).or_else(|| m.text(2, text)).unwrap_or_default();
                (m.start(), m.end(), upper(&g))
            })
            .collect();
        let mut rez = Vec::new();
        for k in 0..poz.len() {
            let b = poz[k].1;
            let sf = if k + 1 < poz.len() { poz[k + 1].0 } else { text.len() };
            let sf = sf.max(b);
            rez.push((poz[k].2.clone(), text[b..sf].to_vec()));
        }
        rez
    }

    /// `sectiuni(text)`: numele Subiectului → textul lui (prima apariție cu itemi după ea, altfel prima).
    pub fn sectiuni(&self, text: &[char]) -> Vec<(String, Vec<char>)> {
        let mut rez: Vec<(String, Vec<char>)> = Vec::new();
        let mut cu_itemi: Vec<String> = Vec::new();
        for (nume, bucata) in self.toate_sectiunile(text) {
            if cu_itemi.contains(&nume) {
                continue;
            }
            let are = !self.itemi_numerotati(&bucata).1.is_empty();
            let poz = rez.iter().position(|x| x.0 == nume);
            if are {
                match poz {
                    Some(i) => rez[i].1 = bucata,
                    None => rez.push((nume.clone(), bucata)),
                }
                cu_itemi.push(nume);
            } else if poz.is_none() {
                rez.push((nume, bucata));
            }
        }
        rez
    }

    /// `titluri(text)`, ca perechi (cheie, număr).
    pub fn titluri(&self, text: &[char], c: &mut Numarate, prefix: &str) {
        for (nume, bucata) in self.toate_sectiunile(text) {
            adauga(c, &format!("{}titlul Subiectul {}", prefix, nume), 1);
            if !self.itemi_numerotati(&bucata).1.is_empty() {
                adauga(c, &format!("{}titlul Subiectul {}, cu itemi după el", prefix, nume), 1);
            }
        }
    }

    /// `itemi_numerotati(sect)`: (textul dinaintea primului item, [(număr, textul itemului)]).
    pub fn itemi_numerotati(&self, sect: &[char]) -> (Vec<char>, Vec<(u32, Vec<char>)>) {
        let m = self.item.finditer(sect);
        let mut ales: Vec<&Potrivire> = Vec::new();
        let mut astept = 1u32;
        for x in &m {
            let (a, b) = x.grupuri[1].unwrap();
            let n = sect[a..b].iter().fold(0u32, |n, &c| n * 10 + cifra(c));
            if n == astept {
                ales.push(x);
                astept += 1;
            }
        }
        if ales.is_empty() {
            return (sect.to_vec(), Vec::new());
        }
        let inainte = sect[..ales[0].start()].to_vec();
        let mut rez = Vec::new();
        for k in 0..ales.len() {
            let sf = if k + 1 < ales.len() { ales[k + 1].start() } else { sect.len() };
            let sf = sf.max(ales[k].end());
            rez.push((k as u32 + 1, sect[ales[k].end()..sf].to_vec()));
        }
        (inainte, rez)
    }

    // ------------------------------------------------------------ variantele
    /// `_un_rand(t)`.
    pub fn un_rand(&self, t: &[char]) -> String {
        un_spatiu(&self.punctaj.sub_cu(t, |_, _| String::from(" ")))
    }

    fn are_privata(&self, t: &str) -> bool {
        t.contains('\u{fffd}') || self.privata.search(&ch(t)).is_some()
    }

    /// `taie_variante(item, tipar)`: (enunț, [a, b, c, d]) sau motivul.
    pub fn taie_variante(&self, item: &[char], punct: bool) -> Result<(String, Vec<String>), &'static str> {
        let tipar = if punct { &self.varianta_punct } else { &self.varianta };
        let m = tipar.finditer(item);
        if m.is_empty() {
            return Err("fără variante a)–d)");
        }
        let litera = |x: &Potrivire| -> char { item[x.grupuri[1].unwrap().0] };
        let mut ultima: [Option<&Potrivire>; 4] = [None; 4];
        for x in &m {
            let k = LITERE.iter().position(|&c| c == litera(x)).unwrap();
            ultima[k] = Some(x);
        }
        if ultima.iter().any(|x| x.is_none()) {
            return Err("nu are toate cele patru variante");
        }
        let poz: Vec<&Potrivire> = ultima.iter().map(|x| x.unwrap()).collect();
        if (0..3).any(|k| poz[k].start() >= poz[k + 1].start()) {
            return Err("variantele nu sunt în ordine");
        }
        if m.iter().any(|x| x.start() < poz[0].start()) {
            return Err("litere a)–d) și în enunț (tăiere nesigură)");
        }
        let enunt = self.un_rand(&item[..poz[0].start()]);
        let var: Vec<String> = (0..4)
            .map(|k| {
                let a = poz[k].end();
                let b = if k < 3 { poz[k + 1].start() } else { item.len() };
                self.un_rand(&item[a..b.max(a)])
            })
            .collect();
        if enunt.chars().count() < 10 {
            return Err("enunț prea scurt (probabil formulă sau desen)");
        }
        for v in &var {
            if v.is_empty() || self.alfanum.search(&ch(v)).is_none() {
                return Err("variantă goală (probabil formulă sau desen)");
            }
            if v.chars().count() > 300 {
                return Err("variantă prea lungă (tăiere nesigură)");
            }
            if self.are_privata(v) {
                return Err("semne necitite în variantă");
            }
        }
        if self.are_privata(&enunt) {
            return Err("semne necitite în enunț");
        }
        let mut mici: Vec<String> = var.iter().map(|v| lower(v)).collect();
        mici.sort();
        mici.dedup();
        if mici.len() < 4 {
            return Err("variante identice după tăiere");
        }
        Ok((enunt, var))
    }

    /// `_litere(t, tipare)`: literele găsite (a–d), ca mulțime.
    pub fn litere(&self, t: &[char], punct: bool) -> Vec<char> {
        let mut v: Vec<char> = self.varianta.finditer(t).iter().map(|x| t[x.grupuri[1].unwrap().0]).collect();
        if punct {
            v.extend(self.varianta_punct.finditer(t).iter().map(|x| t[x.grupuri[1].unwrap().0]));
        }
        v.sort();
        v.dedup();
        v
    }

    /// `sum(len(tp.findall(t)) for tp in tipare)`.
    pub fn cate_semne(&self, t: &[char], punct: bool) -> usize {
        self.varianta.finditer(t).len() + if punct { self.varianta_punct.finditer(t).len() } else { 0 }
    }

    /// `litera_doar(t)`.
    pub fn litera_doar(&self, t: &[char]) -> Option<char> {
        let u = self.un_rand(t);
        let u = ch(strip(&u));
        self.litera_doar.fullmatch(&u).map(|m| u[m.grupuri[1].unwrap().0])
    }

    /// `litera_dupa_raspuns_corect(t)`.
    pub fn litera_dupa_raspuns_corect(&self, t: &[char]) -> Option<char> {
        let u = ch(&self.un_rand(t));
        let m = self.dupa_raspuns.finditer(&u);
        if m.len() != 1 || self.litera_singura.finditer(&u).len() != 1 {
            return None;
        }
        Some(u[m[0].grupuri[1].unwrap().0])
    }

    /// `litera_din_barem(sect_barem, numar, tipare, doar_litera)`.
    pub fn litera_din_barem(&self, sect_barem: &[char], numar: u32, punct: bool, doar_litera: bool) -> Option<char> {
        let (_i, itemi) = self.itemi_numerotati(sect_barem);
        for (n, t) in &itemi {
            if *n == numar {
                let l = self.litere(t, punct);
                if l.len() == 1 {
                    return Some(l[0]);
                }
                if l.is_empty() && doar_litera {
                    return self.litera_doar(t).or_else(|| self.litera_dupa_raspuns_corect(t));
                }
                return None;
            }
        }
        None
    }

    /// `re.sub(r"\s+", "", t.lower())` (`_fara_spatii`, și amprenta unui item).
    pub fn fara_spatii_mic(&self, t: &str) -> String {
        self.spatii.sub_cu(&ch(&lower(t)), |_, _| String::new())
    }

    /// `forma_barem_fara_litera(tb, var)` (doar numere, pentru raport).
    pub fn forma_barem_fara_litera(&self, tb: &[char], var: &[String], c: &mut Numarate) {
        let t = self.un_rand(tb);
        let tc = ch(&t);
        let n = tc.len();
        let lung = if n <= 3 {
            "≤ 3"
        } else if n <= 20 {
            "4–20"
        } else if n <= 80 {
            "21–80"
        } else if n <= 300 {
            "81–300"
        } else {
            "> 300"
        };
        adauga(c, &format!("barem fără literă: lungime {} semne", lung), 1);
        let singure = self.litera_singura.finditer(&tc).len();
        adauga(c, &format!("barem fără literă: {}{} litere a–d singure", singure.min(5), if singure > 5 { "+" } else { "" }), 1);
        for (nume, tipar) in &self.forma {
            if tipar.search(&tc).is_some() {
                adauga(c, &format!("barem fără literă: are {}", nume), 1);
            }
        }
        let tf = self.fara_spatii_mic(&t);
        let k = var
            .iter()
            .filter(|v| {
                let f = self.fara_spatii_mic(v);
                f.chars().count() >= 3 && tf.contains(f.as_str())
            })
            .count();
        adauga(c, &format!("barem fără literă: conține întreg textul a {} variante", k), 1);
        if let Some(m) = self.raspuns.search(&tc) {
            let k = split_ws(&s(&tc[..m.start()])).len();
            adauga(c, &format!("barem fără literă: {}{} cuvinte înainte de „răspuns”", k.min(4), if k > 4 { "+" } else { "" }), 1);
        }
        let ls = self.litera_singura.finditer(&tc);
        if ls.len() == 1 {
            let x = &ls[0];
            if self.inainte_litera.search(&tc[..x.start()]).is_some() {
                adauga(c, "barem fără literă: „:” / „–” chiar înainte de literă", 1);
            }
            let dupa = s(&tc[x.end()..]);
            let dupa = ch(strip(&dupa));
            let litere = self.litera_ro.search(&dupa).is_some();
            let fel = if dupa.is_empty() {
                "nimic"
            } else if self.semn_dupa.r#match(&dupa).is_some() && litere {
                "un semn, apoi text"
            } else if !litere {
                "doar semne"
            } else {
                "un cuvânt direct"
            };
            adauga(c, &format!("barem fără literă: după literă — {}", fel), 1);
        }
    }

    /// `de_ce_fara_litera(sect_barem, numar, tipare)`.
    pub fn de_ce_fara_litera(&self, sect_barem: &[char], numar: u32, punct: bool) -> &'static str {
        let (_i, itemi) = self.itemi_numerotati(sect_barem);
        for (n, t) in &itemi {
            if *n == numar {
                return if self.litere(t, punct).is_empty() { "nicio literă a)–d) la item" } else { "mai multe litere la item" };
            }
        }
        if itemi.is_empty() {
            "niciun item numerotat în barem"
        } else {
            "itemul nu e găsit în barem"
        }
    }

    /// `fel_barem(t)`.
    pub fn fel_barem(&self, t: &[char]) -> Vec<&'static str> {
        let mut rez = Vec::new();
        if self.varianta.search(t).is_some() {
            rez.push("„c)”");
        }
        if self.varianta_punct.search(t).is_some() {
            rez.push("„c.”");
        }
        if self.raspuns_corect.search(t).is_some() {
            rez.push("„răspuns corect”");
        }
        if rez.is_empty() {
            rez.push("fără literă cu semn");
        }
        rez
    }

    /// `semne_variante(item)`.
    pub fn semne_variante(&self, item: &[char]) -> Vec<&'static str> {
        let mut rez = Vec::new();
        for (fel, tipare) in &self.semne {
            if tipare.iter().all(|t| t.search(item).is_some()) {
                rez.push(*fel);
            }
        }
        if self.casute.search(item).is_some() {
            rez.push("căsuțe");
        }
        if self.adevarat.search(item).is_some() && self.fals.search(item).is_some() {
            rez.push("adevărat / fals");
        }
        rez
    }

    /// `pasaj_romana(inainte)`.
    pub fn pasaj_romana(&self, inainte: &[char]) -> String {
        let t = s(inainte);
        let mut rand: Vec<&str> = Vec::new();
        for r in t.split('\n') {
            if self.instructiune.r#match(&ch(r)).is_some() && r.chars().count() < 120 {
                continue;
            }
            rand.push(r);
        }
        un_spatiu(&rand.join(" "))
    }

    /// `_fara_punctaje(t)`.
    pub fn fara_punctaje(&self, t: &[char]) -> String {
        let t = self.punctaj_rand.sub_cu(t, |_, _| String::new());
        let t = self.punctaj.sub_cu(&ch(&t), |_, _| String::from(" "));
        let v: Vec<String> = t.split('\n').filter(|r| !strip(r).is_empty()).map(un_spatiu).collect();
        v.join("\n")
    }

    /// Partea din `doc_id`: `re.sub(r"[^a-z0-9]+", "-", x.lower()).strip("-")`.
    pub fn id_doc(&self, x: &str) -> String {
        let t = self.nealfanum.sub_cu(&ch(&lower(x)), |_, _| String::from("-"));
        String::from(t.trim_matches('-'))
    }
}

/// `semne_necitite(t)`: numele semnelor necitite (U+FFFD și zona privată).
pub fn semne_necitite(t: &[char], c: &mut Numarate) {
    for &x in t {
        if x == '\u{fffd}' {
            adauga(c, "semn necitit U+FFFD REPLACEMENT CHARACTER", 1);
        } else if ('\u{e000}'..='\u{f8ff}').contains(&x) {
            adauga(c, &format!("semn necitit U+{:04X} ?", x as u32), 1);
        }
    }
}

/// `PUA_SYMBOL`: U+F000 + cod → semnul din tabelul fontului Symbol, doar dacă semnul nu e tot în zona privată.
pub fn pua_symbol(c: char) -> Option<String> {
    let x = c as u32;
    if !(0xF020..=0xF0FF).contains(&x) {
        return None;
    }
    let cod = (x - 0xF000) as u8;
    let v = pdf_text_r4::tabele::SYMBOL.iter().find(|e| e.0 == cod)?.1;
    if v.chars().all(|ch| ('\u{e000}'..='\u{f8ff}').contains(&ch)) {
        return None;
    }
    Some(String::from(v))
}

/// `semne_symbol_traduse(text)`.
pub fn semne_symbol_traduse(t: &str) -> i64 {
    t.chars().filter(|&c| pua_symbol(c).is_some()).count() as i64
}
