//! `scurgeri.py` (cu .parquet din runda R5, prin `crate::parquet`): ce itemi și ce ani R4 se scot din examen pentru că apar în datele de antrenare.
//! Regula (din cod): data publicării ≤ data celei mai noi surse → se scoate; un an (examen + an) cu ≥ 2 itemi găsiți →
//! se scoate tot; un item cu o bucată de 50 de caractere din enunț + variante (sau din textul notat, la Bac) găsită →
//! se scoate; un pasaj găsit ≥ 50 % → se scoate. Ieșirea: `scurgeri_r4.json` (indent=1, fără sortarea cheilor) și
//! rândurile de pe ecran, la fel ca Python.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::conv::{cheie, int_py, str_py};
use crate::data::{self, Data};
use crate::json::{self, egal, V};
use crate::pyfmt::{dumps, round_py, Js};
use crate::text::{amprente, amprente_unice, normal, TaietorJsonl, TaietorTxt};
use crate::Eroare;

pub const DATA_SURSE: &str = "2024-04-30";
pub const PRAG_PASAJ: f64 = 0.5;
pub const PRAG_AN: usize = 2;
pub const CARACTERE: i64 = 10_000_000;
const ITEMI: &str = "itemi_r4.jsonl";

fn tip() -> Eroare {
    Eroare::Python("TypeError")
}

/// Ce trebuie din `meta[g]`.
#[derive(Clone, Debug)]
pub struct Meta {
    pub examen: V,
    pub an: V,
    pub sesiune: V,
}

/// `texte_examen`: (grup → enunț + variante sau textul notat, grup → pasaj, grup → meta), în ordinea dicționarelor lui
/// Python (locul primei apariții, valoarea ultimei).
pub struct Texte {
    pub intrebari: Vec<(String, V)>,
    pub pasaje: Vec<(String, String)>,
    pub meta: Vec<(String, Meta)>,
}

fn pune<T>(v: &mut Vec<(String, T)>, k: &str, x: T) {
    if let Some(e) = v.iter_mut().find(|e| e.0 == k) {
        e.1 = x;
    } else {
        v.push((String::from(k), x));
    }
}

fn ia<'a, T>(v: &'a [(String, T)], k: &str) -> Option<&'a T> {
    v.iter().find(|e| e.0 == k).map(|e| &e.1)
}

pub fn texte_examen(itemi: &[V]) -> Result<Texte, Eroare> {
    let mut t = Texte { intrebari: Vec::new(), pasaje: Vec::new(), meta: Vec::new() };
    for r in itemi {
        let g = cheie(r.cheie("grup")?)?;
        let m = Meta { examen: r.cheie("examen")?.clone(), an: r.cheie("an")?.clone(), sesiune: r.cheie("sesiune")?.clone() };
        pune(&mut t.meta, g, m);
        if egal(r.cheie("conditie")?, &V::t("biti")) {
            pune(&mut t.intrebari, g, r.cheie("raspuns")?.clone());
            continue;
        }
        let V::Text(p) = r.cheie("prompt")? else { return Err(Eroare::Python("AttributeError")) };
        let rest: &str = if let Some(dupa) = p.strip_prefix("Text: ") {
            let (pas, rest) = match dupa.find("\nÎntrebare: ") {
                Some(i) => (&dupa[..i], &dupa[i + "\nÎntrebare: ".len()..]),
                None => (dupa, ""),
            };
            pune(&mut t.pasaje, g, String::from(pas));
            rest
        } else if let Some(dupa) = p.strip_prefix("Întrebare: ") {
            dupa
        } else {
            p
        };
        let curat = rest.replace("\nRăspuns:", "");
        let inainte = match ia(&t.intrebari, g) {
            Some(V::Text(s)) => s.clone(),
            Some(_) => return Err(tip()),
            None => curat,
        };
        let V::Text(rasp) = r.cheie("raspuns")? else { return Err(tip()) };
        pune(&mut t.intrebari, g, V::Text(format!("{}\n{}", inainte, rasp)));
    }
    Ok(t)
}

fn text_de(v: &V) -> Result<&str, Eroare> {
    match v {
        V::Text(s) => Ok(s),
        _ => Err(Eroare::Python("AttributeError")),
    }
}

/// Amprentele tuturor textelor examenului (întrebări, apoi pasaje), unice și crescător: ce se caută în antrenare.
pub fn amprente_examen(t: &Texte) -> Result<Vec<u64>, Eroare> {
    let mut tot = Vec::new();
    for (_, x) in &t.intrebari {
        tot.extend(amprente_unice(text_de(x)?));
    }
    for (_, x) in &t.pasaje {
        tot.extend(amprente_unice(x));
    }
    tot.sort_unstable();
    tot.dedup();
    Ok(tot)
}

/// Căutarea în antrenare: fiecare bucată se normalizează și se păstrează amprentele ei care sunt și în examen.
pub struct Cautare {
    examen: Vec<u64>,
    pub gasite: BTreeSet<u64>,
    /// Câte caractere au trecut (`citite` din Python).
    pub citite: u64,
}

impl Cautare {
    pub fn nou(examen: Vec<u64>) -> Self {
        Cautare { examen, gasite: BTreeSet::new(), citite: 0 }
    }
    pub fn bucata(&mut self, b: &str) {
        for h in amprente(&normal(b)) {
            if self.examen.binary_search(&h).is_ok() {
                self.gasite.insert(h);
            }
        }
        self.citite += b.chars().count() as u64;
    }
}

fn parte_scurta(examen: &V) -> Result<String, Eroare> {
    // `m["examen"].split("-")[1]`
    let s = text_de(examen)?;
    s.split('-').nth(1).map(String::from).ok_or(Eroare::Python("IndexError"))
}

fn data_publicarii(an: &V, sesiune: &V) -> Result<Data, Eroare> {
    let a = int_py(an)?;
    if egal(sesiune, &V::t("model")) {
        data::data(a - 1, 10, 1)
    } else if egal(sesiune, &V::t("simulare")) {
        data::data(a, 3, 1)
    } else {
        data::data(a, 6, 1)
    }
}

fn hashabil(v: &V) -> Result<(), Eroare> {
    match v {
        V::Lista(_) | V::Obiect(_) => Err(tip()),
        _ => Ok(()),
    }
}

fn are_cheie(v: &[((String, V), usize)], e: &str, an: &V) -> Option<usize> {
    v.iter().position(|((x, a), _)| x == e && egal(a, an))
}

/// `judeca(itemi, gasite, data_surse)`: dicționarul rezultatului, în ordinea cheilor lui Python.
pub fn judeca(itemi: &[V], gasite: &BTreeSet<u64>, data_surse: Data) -> Result<Vec<(String, Js)>, Eroare> {
    let t = texte_examen(itemi)?;
    let mut pe_grup: Vec<(String, Vec<(String, Js)>)> = Vec::new();
    let mut atins: Vec<(String, usize)> = Vec::new();
    for (g, x) in &t.intrebari {
        let a = amprente_unice(text_de(x)?);
        let n = a.iter().filter(|h| gasite.contains(h)).count();
        if n > 0 {
            atins.push((g.clone(), n));
            pe_grup.push((g.clone(), alloc::vec![
                (String::from("intrebare_gasite"), Js::int(n)),
                (String::from("din"), Js::int(a.len())),
            ]));
        }
    }
    let mut acoperire: Vec<(String, f64)> = Vec::new();
    for (g, x) in &t.pasaje {
        let a = amprente_unice(x);
        if !a.is_empty() {
            let k = a.iter().filter(|h| gasite.contains(h)).count();
            let cov = k as f64 / a.len() as f64;
            acoperire.push((g.clone(), cov));
            if cov > 0.0 {
                let intrare = match pe_grup.iter().position(|e| &e.0 == g) {
                    Some(i) => &mut pe_grup[i].1,
                    None => {
                        pe_grup.push((g.clone(), Vec::new()));
                        &mut pe_grup.last_mut().unwrap().1
                    }
                };
                let val = Js::Float(round_py(cov, 4));
                match intrare.iter_mut().find(|e| e.0 == "pasaj_acoperire") {
                    Some(e) => e.1 = val,
                    None => intrare.push((String::from("pasaj_acoperire"), val)),
                }
            }
        }
    }
    // pe_an: (examen scurt, an) → câți itemi găsiți; cheia păstrează valoarea primei apariții (ca dicționarele).
    let mut pe_an: Vec<((String, V), usize)> = Vec::new();
    for (g, _) in &atins {
        let m = ia(&t.meta, g).unwrap();
        let e = parte_scurta(&m.examen)?;
        hashabil(&m.an)?;
        match are_cheie(&pe_an, &e, &m.an) {
            Some(i) => pe_an[i].1 += 1,
            None => pe_an.push(((e, m.an.clone()), 1)),
        }
    }
    let ani_scosi: Vec<(String, V)> = pe_an.iter().filter(|e| e.1 >= PRAG_AN).map(|e| e.0.clone()).collect();
    let mut ani_text: Vec<String> = Vec::new();
    for (e, a) in &ani_scosi {
        ani_text.push(format!("{} {}", e, str_py(a)?));
    }
    ani_text.sort();
    let mut meta_sortat: Vec<&(String, Meta)> = t.meta.iter().collect();
    meta_sortat.sort_by(|a, b| a.0.cmp(&b.0));
    let mut excluse: Vec<String> = Vec::new();
    let mut motive: Vec<(String, usize)> = Vec::new();
    let mut pe_parte: Vec<(String, [usize; 3])> = Vec::new();
    for (g, m) in meta_sortat {
        let motiv: Option<&str> = if data_publicarii(&m.an, &m.sesiune)? <= data_surse {
            Some("publicat înainte de cea mai nouă sursă de antrenare")
        } else if {
            let e = parte_scurta(&m.examen)?;
            hashabil(&m.an)?;
            ani_scosi.iter().any(|(x, a)| x == &e && egal(a, &m.an))
        } {
            Some("anul apare în datele de antrenare (≥ 2 itemi găsiți)")
        } else if atins.iter().any(|e| &e.0 == g) {
            Some("enunț / variante / text notat găsit în antrenare")
        } else if ia(&acoperire, g).copied().unwrap_or(0.0) >= PRAG_PASAJ {
            Some("textul de citit găsit în antrenare (≥ 50 %)")
        } else {
            None
        };
        let parte = text_de(&m.examen).map_err(|_| Eroare::Python("nesuportat: examen care nu e text"))?;
        let i = match pe_parte.iter().position(|e| e.0 == parte) {
            Some(i) => i,
            None => {
                pe_parte.push((String::from(parte), [0, 0, 0]));
                pe_parte.len() - 1
            }
        };
        pe_parte[i].1[0] += 1;
        if let Some(mo) = motiv {
            excluse.push(g.clone());
            match motive.iter_mut().find(|e| e.0 == mo) {
                Some(e) => e.1 += 1,
                None => motive.push((String::from(mo), 1)),
            }
            pe_parte[i].1[1] += 1;
        } else {
            pe_parte[i].1[2] += 1;
        }
    }
    let ramase = atins.iter().filter(|(g, _)| !excluse.contains(g)).count();
    let iso = data::iso(data_surse);
    let txt = |v: &[String]| Js::Lista(v.iter().map(|s| Js::text(s)).collect());
    Ok(alloc::vec![
        (String::from("data_surse"), Js::Text(iso.clone())),
        (String::from("pe_grup"), Js::Obiect(pe_grup.into_iter().map(|(g, v)| (g, Js::Obiect(v))).collect())),
        (String::from("excluse"), txt(&excluse)),
        (String::from("ani_scosi"), txt(&ani_text)),
        (String::from("motive"), Js::Obiect(motive.into_iter().map(|(k, n)| (k, Js::int(n))).collect())),
        (
            String::from("pe_parte"),
            Js::Obiect(
                pe_parte
                    .into_iter()
                    .map(|(k, s)| {
                        (k, Js::Obiect(alloc::vec![
                            (String::from("itemi"), Js::int(s[0])),
                            (String::from("scosi"), Js::int(s[1])),
                            (String::from("raman"), Js::int(s[2])),
                        ]))
                    })
                    .collect()
            )
        ),
        (String::from("potriviri_ramase_in_ce_se_noteaza"), Js::int(ramase)),
        (
            String::from("regula"),
            Js::Text(format!(
                "data publicării > {}; un item se scoate la o bucată de {} de caractere găsită în enunț + variante (sau în \
                 textul notat la Bac), ori la pasaj găsit ≥ 50%; un an întreg se scoate la ≥ {} itemi găsiți",
                iso,
                crate::text::LUNGIME,
                PRAG_AN
            ))
        ),
    ])
}

/// Fișierele: `citeste(cale)` cu calea așa cum a fost dată (`itemi_r4.jsonl` pentru examen); `None` = nu există.
pub trait Disc {
    fn citeste(&self, cale: &str) -> Option<Vec<u8>>;
}

/// `str(Path(cale))` pe POSIX: fără `//` repetate (afară de exact două la început), fără `.`, fără `/` la capăt.
pub fn cale_py(s: &str) -> String {
    if s.is_empty() {
        return String::from(".");
    }
    let radacina = if s.starts_with("//") && !s.starts_with("///") {
        "//"
    } else if s.starts_with('/') {
        "/"
    } else {
        ""
    };
    let parti: Vec<&str> = s.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    let r = format!("{}{}", radacina, parti.join("/"));
    if r.is_empty() { String::from(".") } else { r }
}

/// `Path(cale).name` și `.suffix`.
pub fn nume_si_sufix(s: &str) -> (String, String) {
    let c = cale_py(s);
    let nume = if c == "." || c == "/" || c == "//" { "" } else { c.rsplit('/').next().unwrap_or("") };
    let sufix = match nume.rfind('.') {
        Some(i) if i > 0 && i < nume.len() - 1 => &nume[i..],
        _ => "",
    };
    (String::from(nume), String::from(sufix))
}

/// Ce a ieșit dintr-o rulare a lui `scurgeri.py`.
pub struct RezScurgeri {
    pub ecran: String,
    /// Conținutul lui `--iesire` (dacă s-a ajuns la scriere).
    pub fisier: Option<String>,
    pub iesire: Result<i32, Eroare>,
}

/// `main()`: `antrenare` = căile date la `--antrenare`, `data_surse` = `--data-surse`, `caractere` = `--caractere`;
/// `ceas()` = secundele trecute de la începutul căutării (doar pentru rândurile de pe ecran).
pub fn principal(disc: &dyn Disc, antrenare: &[&str], data_surse: &str, caractere: i64, ceas: &mut dyn FnMut() -> f64) -> RezScurgeri {
    let mut ecran = String::new();
    let mut fisier = None;
    let iesire = ruleaza(disc, antrenare, data_surse, caractere, ceas, &mut ecran, &mut fisier);
    RezScurgeri { ecran, fisier, iesire }
}

fn ruleaza(
    disc: &dyn Disc,
    antrenare: &[&str],
    data_surse: &str,
    caractere: i64,
    ceas: &mut dyn FnMut() -> f64,
    ecran: &mut String,
    fisier: &mut Option<String>,
) -> Result<i32, Eroare> {
    let itemi = json::citeste_jsonl(&disc.citeste(ITEMI).ok_or(Eroare::Python("FileNotFoundError"))?)?;
    let t = texte_examen(&itemi)?;
    let ex = amprente_examen(&t)?;
    let mut c = Cautare::nou(ex);
    for cale in antrenare {
        let (nume, sufix) = nume_si_sufix(cale);
        let sufix = sufix.to_lowercase();
        let b = disc.citeste(cale).ok_or(Eroare::Python("FileNotFoundError"))?;
        let mut bucati: Vec<String> = Vec::new();
        if sufix == ".parquet" {
            bucati_parquet(&b, caractere, &mut |x| bucati.push(x))?;
        } else if sufix == ".jsonl" {
            let mut tj = TaietorJsonl::nou(caractere);
            tj.adauga(&b, &mut |x| bucati.push(String::from(x)))?;
            tj.gata(&mut |x| bucati.push(String::from(x)))?;
        } else {
            let mut tt = TaietorTxt::nou(caractere);
            tt.adauga(&b, &mut |x| bucati.push(String::from(x)));
            tt.gata(&mut |x| bucati.push(String::from(x)));
        }
        for x in &bucati {
            c.bucata(x);
        }
        ecran.push_str(&format!("  {}: {:.2} miliarde de caractere, {:.0} s\n", nume, c.citite as f64 / 1e9, ceas()));
    }
    let data = data::din_iso(data_surse)?;
    let mut rez = judeca(&itemi, &c.gasite, data)?;
    let pe_parte = rez.iter().find(|e| e.0 == "pe_parte").map(|e| e.1.clone());
    let ani = rez.iter().find(|e| e.0 == "ani_scosi").map(|e| e.1.clone());
    let ramase = rez.iter().find(|e| e.0 == "potriviri_ramase_in_ce_se_noteaza").map(|e| e.1.clone());
    rez.push((
        String::from("antrenare"),
        Js::Lista(antrenare.iter().map(|a| Js::Text(cale_py(a))).collect()),
    ));
    rez.push((
        String::from("amprente_gasite"),
        Js::Lista(c.gasite.iter().map(|&h| Js::Int(h as i128)).collect()),
    ));
    let mut f = dumps(&Js::Obiect(rez), 1);
    f.push('\n');
    *fisier = Some(f);
    if let Some(Js::Obiect(pp)) = pe_parte {
        let mut pp = pp;
        pp.sort_by(|a, b| a.0.cmp(&b.0));
        for (parte, s) in pp {
            let Js::Obiect(s) = s else { continue };
            let n = |k: &str| match s.iter().find(|e| e.0 == k) {
                Some((_, Js::Int(x))) => *x,
                _ => 0,
            };
            ecran.push_str(&format!("{}: {} itemi, scoși {}, rămân {}\n", parte, n("itemi"), n("scosi"), n("raman")));
        }
    }
    let ani_txt = match ani {
        Some(Js::Lista(l)) if !l.is_empty() => {
            let v: Vec<String> = l.iter().map(|x| if let Js::Text(s) = x { crate::py::repr(s) } else { String::new() }).collect();
            format!("[{}]", v.join(", "))
        }
        _ => String::from("niciunul"),
    };
    let ramase = match ramase {
        Some(Js::Int(n)) => n,
        _ => 0,
    };
    ecran.push_str(&format!("ani scoși: {}; potriviri rămase: {}\n", ani_txt, ramase));
    Ok(0)
}

/// `bucati_parquet`: coloana `text`, grup cu grup de rânduri; după fiecare grup, dacă s-au strâns ≥ `caractere`
/// caractere (puncte de cod, `len(t)`), se dă `"\n".join(strans)` și se golește (și când nu s-a strâns nimic, dacă
/// `caractere` ≤ 0); la sfârșit restul, dacă a rămas vreo valoare. Între bucăți nu se păstrează nimic (spre deosebire
/// de .txt). Excepțiile, măsurate la pyarrow 27.0.0 (`vectori/fa_vectori_parquet.py`): coada stricată → `ArrowInvalid`
/// / `OSError`; fără coloana `text` (și măcar un grup) → `IndexError`; o coloană care nu dă `str` (număr, octeți,
/// structură, listă) și are rânduri → `TypeError`; într-un grup: întâi octeții UTF-8 stricați (`UnicodeDecodeError`,
/// la `to_pylist`), apoi valoarea lipsă (`TypeError`, la `len(None)`).
pub fn bucati_parquet(f: &[u8], caractere: i64, da: &mut dyn FnMut(String)) -> Result<(), Eroare> {
    use crate::parquet::{self as pq, Fel, Problema};
    let lim = |p: Problema| match p {
        Problema::Python(n) => Eroare::Python(n),
        Problema::Limita(m) => nesuportat(&m),
    };
    let m = pq::deschide(f).map_err(lim)?;
    let fel = pq::fel_coloana(&m, "text").map_err(lim)?;
    let mut strans: Vec<String> = Vec::new();
    let mut marime: i64 = 0;
    for rg in pq::grupuri(&m).map_err(lim)? {
        match fel {
            None => return Err(Eroare::Python("IndexError")),
            Some(Fel::Alt) => {
                if pq::randuri(rg).map_err(lim)? > 0 {
                    return Err(Eroare::Python("TypeError"));
                }
            }
            Some(Fel::Text { max_def }) => {
                let v = pq::valori_text(f, rg, "text", max_def).map_err(lim)?;
                let mut texte = Vec::with_capacity(v.len());
                for x in &v {
                    if let Some(b) = x {
                        texte.push(Some(core::str::from_utf8(b).map_err(|_| Eroare::Python("UnicodeDecodeError"))?));
                    } else {
                        texte.push(None);
                    }
                }
                for t in texte {
                    let t = t.ok_or(Eroare::Python("TypeError"))?;
                    marime += t.chars().count() as i64;
                    strans.push(String::from(t));
                }
            }
        }
        if marime >= caractere {
            da(strans.join("\n"));
            strans.clear();
            marime = 0;
        }
    }
    if !strans.is_empty() {
        da(strans.join("\n"));
    }
    Ok(())
}

/// O limită a cititorului (Python ar fi mers mai departe sau ar fi dat altă excepție, nemăsurată): „nesuportat: …”.
fn nesuportat(m: &str) -> Eroare {
    Eroare::Python(alloc::boxed::Box::leak(format!("nesuportat: .parquet ({})", m).into_boxed_str()))
}
