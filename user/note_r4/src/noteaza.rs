//! `noteaza.py`: nota R4 din biții dați de unealta Kronos. Alegerea (EN): varianta cu cei mai puțini biți pe octet
//! („norm”, principala) sau în total („brut”); la egalitate (diferență ≤ 1e-12) creditul se împarte. Biții (Bac): biți pe
//! octet pe tot textul notat. Refuzurile și ordinea verificărilor sunt cele din programul Python.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::conv::{cheie, float_py, int_py, js, repr_py, str_py};
use crate::json::{self, egal, V};
use crate::pyfmt::{dumps, round_py, Js};
use crate::radical::sqrt;
use crate::{refuz, Eroare};

pub const ITEMI: &str = "itemi_r4.jsonl";

/// `PRINCIPALA`: nota principală a fiecărei părți (fixată înainte de orice cifră).
pub fn principala(parte: &str) -> Option<&'static str> {
    match parte {
        "R4-EN" | "R4-EN-MAT" | "R4-EN-RO" => Some("acc_norm"),
        "R4-BAC-MAT" | "R4-BAC-RO" => Some("bpb"),
        _ => None,
    }
}

/// `wilson(k, n)`: intervalul de 95 % (z = 1,96), rotunjit la 4 zecimale.
pub fn wilson(k: f64, n: usize) -> Result<[f64; 2], Eroare> {
    if n == 0 {
        return Ok([0.0, 0.0]);
    }
    let z = 1.96f64;
    let nf = n as f64;
    let p = k / nf;
    let c = (p + z * z / (2 * n) as f64) / (1.0 + z * z / nf);
    let sub = p * (1.0 - p) / nf + z * z / (4 * n * n) as f64;
    if sub < 0.0 {
        return Err(Eroare::Python("ValueError"));
    }
    let d = z * sqrt(sub) / (1.0 + z * z / nf);
    Ok([round_py(c - d, 4), round_py(c + d, 4)])
}

/// `credit(valori, corect)`.
pub fn credit(valori: &[f64], corect: usize) -> f64 {
    let m = valori.iter().cloned().fold(f64::INFINITY, f64::min);
    let castig: Vec<usize> = (0..valori.len()).filter(|&i| valori[i] <= m + 1e-12).collect();
    if castig.contains(&corect) { 1.0 / castig.len() as f64 } else { 0.0 }
}

/// `set(sc["excluse"])`: elementele, ca valori (doar cele egale cu un text pot prinde un grup).
pub fn multime(v: &V) -> Result<Vec<V>, Eroare> {
    match v {
        V::Lista(l) => {
            for x in l {
                if matches!(x, V::Lista(_) | V::Obiect(_)) {
                    return Err(Eroare::Python("TypeError"));
                }
            }
            Ok(l.clone())
        }
        V::Obiect(o) => Ok(o.iter().map(|(k, _)| V::Text(k.clone())).collect()),
        V::Text(s) => Ok(s.chars().map(|c| V::Text(String::from(c))).collect()),
        _ => Err(Eroare::Python("TypeError")),
    }
}

/// `len(sc["excluse"])` (după ce `set()` a reușit).
fn lungime(v: &V) -> usize {
    match v {
        V::Lista(l) => l.len(),
        V::Obiect(o) => o.len(),
        V::Text(s) => s.chars().count(),
        _ => 0,
    }
}

fn repr_lista(l: &[&str]) -> String {
    let v: Vec<String> = l.iter().map(|s| crate::py::repr(s)).collect();
    format!("[{}]", v.join(", "))
}

struct Varianta {
    id: String,
    biti: f64,
    octeti: i128,
    /// `None` = rândul nu are `corect`.
    corect: Option<bool>,
}

#[derive(Default, Clone)]
struct Pe {
    n: usize,
    acc_norm: f64,
    acc_brut: f64,
    sansa: f64,
}

/// `noteaza(itemi, biti, excluse)`: dicționarul notei (părțile; `_` îl adaugă `principal`).
pub fn noteaza(itemi: &[V], biti: &[(String, V)], excluse: &[V]) -> Result<Vec<(String, Js)>, Eroare> {
    let mut ids: Vec<String> = Vec::new();
    for r in itemi {
        let id = cheie(r.cheie("id")?)?;
        if !ids.iter().any(|x| x == id) {
            ids.push(String::from(id));
        }
    }
    let lipsa: Vec<&str> = ids.iter().filter(|i| !biti.iter().any(|b| &b.0 == *i)).map(|s| s.as_str()).collect();
    let prisos: Vec<&str> = biti.iter().filter(|b| !ids.contains(&b.0)).map(|b| b.0.as_str()).collect();
    if !lipsa.is_empty() || !prisos.is_empty() {
        let mut l = lipsa;
        let mut p = prisos;
        l.sort();
        p.sort();
        l.truncate(5);
        p.truncate(5);
        return Err(refuz(format!("REFUZ: id-urile nu se potrivesc (lipsă {}, în plus {})", repr_lista(&l), repr_lista(&p))));
    }
    let mut alegeri: Vec<((String, String), Vec<Varianta>)> = Vec::new();
    let mut bpb: Vec<(String, (f64, i128, usize))> = Vec::new();
    for r in itemi {
        let id = cheie(r.cheie("id")?)?;
        let b = &biti.iter().find(|x| x.0 == id).unwrap().1;
        let oct = int_py(b.cheie("octeti")?)?;
        let V::Text(rasp) = r.cheie("raspuns")? else { return Err(Eroare::Python("AttributeError")) };
        let lung = rasp.len() as i128;
        if oct != lung {
            return Err(refuz(format!("REFUZ: {} are {} octeți, aștept {}", id, str_py(b.cheie("octeti")?)?, lung)));
        }
        let bt = float_py(b.cheie("biti")?)?;
        if !(bt.is_finite() && float_py(b.cheie("biti")?)? >= 0.0) {
            return Err(refuz(format!("REFUZ: {} are biți nevalizi: {}", id, repr_py(b.cheie("biti")?)?)));
        }
        let grup = r.cheie("grup")?;
        if matches!(grup, V::Lista(_) | V::Obiect(_)) {
            return Err(Eroare::Python("TypeError"));
        }
        if excluse.iter().any(|x| egal(x, grup)) {
            continue;
        }
        if egal(r.cheie("conditie")?, &V::t("biti")) {
            let examen = cheie(r.cheie("examen")?)?;
            let s = match bpb.iter_mut().find(|e| e.0 == examen) {
                Some(e) => &mut e.1,
                None => {
                    bpb.push((String::from(examen), (0.0, 0, 0)));
                    &mut bpb.last_mut().unwrap().1
                }
            };
            s.0 += bt;
            s.1 += oct;
            s.2 += 1;
        } else {
            let examen = cheie(r.cheie("examen")?)?;
            let g = cheie(grup)?;
            // `corect` se citește abia la notarea grupului (după sortare): o lipsă devine `KeyError` acolo.
            let corect = r.cheie("corect").ok().map(|c| c.adevarat());
            let v = Varianta { id: String::from(id), biti: bt, octeti: oct, corect };
            let k = (String::from(examen), String::from(g));
            match alegeri.iter_mut().find(|e| e.0 == k) {
                Some(e) => e.1.push(v),
                None => alegeri.push((k, alloc::vec![v])),
            }
        }
    }
    alegeri.sort_by(|a, b| a.0.cmp(&b.0));
    let mut pe: Vec<(String, Pe)> = Vec::new();
    for ((parte, g), mut var) in alegeri {
        let mut chei = Vec::with_capacity(var.len());
        for v in &var {
            let Some((_, coada)) = v.id.rsplit_once("-v") else { return Err(Eroare::Python("IndexError")) };
            chei.push(crate::conv::int_din_text(coada)?);
        }
        let mut perechi: Vec<(i128, Varianta)> = chei.into_iter().zip(var.drain(..)).collect();
        perechi.sort_by(|a, b| a.0.cmp(&b.0)); // stabilă, ca `list.sort`
        let var: Vec<Varianta> = perechi.into_iter().map(|p| p.1).collect();
        if var.iter().any(|v| v.corect.is_none()) {
            return Err(Eroare::Python("KeyError"));
        }
        let corect: Vec<usize> = (0..var.len()).filter(|&i| var[i].corect == Some(true)).collect();
        if corect.len() != 1 || var.len() != 4 {
            return Err(refuz(format!("REFUZ: grupul {} are {} variante și {} corecte", g, var.len(), corect.len())));
        }
        for p in [parte.as_str(), "R4-EN"] {
            let i = match pe.iter().position(|e| e.0 == p) {
                Some(i) => i,
                None => {
                    pe.push((String::from(p), Pe::default()));
                    pe.len() - 1
                }
            };
            pe[i].1.n += 1;
            let mut norm = Vec::with_capacity(4);
            for v in &var {
                if v.octeti == 0 {
                    return Err(Eroare::Python("ZeroDivisionError"));
                }
                norm.push(v.biti / v.octeti as f64);
            }
            let brut: Vec<f64> = var.iter().map(|v| v.biti).collect();
            pe[i].1.acc_norm += credit(&norm, corect[0]);
            pe[i].1.acc_brut += credit(&brut, corect[0]);
            pe[i].1.sansa += 0.25;
        }
    }
    let mut nota: Vec<(String, Js)> = Vec::new();
    pe.sort_by(|a, b| a.0.cmp(&b.0));
    for (parte, s) in pe {
        let n = s.n;
        let w = wilson(s.acc_norm, n)?;
        let pr = principala(&parte).ok_or(Eroare::Python("KeyError"))?;
        let v = Js::Obiect(alloc::vec![
            (String::from("n"), Js::int(n)),
            (String::from("acc_norm"), Js::Float(round_py(s.acc_norm / n as f64, 4))),
            (String::from("acc_brut"), Js::Float(round_py(s.acc_brut / n as f64, 4))),
            (String::from("sansa"), Js::Float(round_py(s.sansa / n as f64, 4))),
            (String::from("interval_95_principala"), Js::Lista(alloc::vec![Js::Float(w[0]), Js::Float(w[1])])),
            (String::from("principala"), Js::text(pr)),
        ]);
        nota.push((parte, v));
    }
    bpb.sort_by(|a, b| a.0.cmp(&b.0));
    for (parte, (bt, oc, n)) in bpb {
        let v = Js::Obiect(alloc::vec![
            (String::from("n"), Js::int(n)),
            (String::from("bpb"), if oc != 0 { Js::Float(round_py(bt / oc as f64, 6)) } else { Js::Nul }),
            (String::from("octeti"), Js::Int(oc)),
            (String::from("principala"), Js::text("bpb")),
        ]);
        match nota.iter_mut().find(|e| e.0 == parte) {
            Some(e) => e.1 = v,
            None => nota.push((parte, v)),
        }
    }
    Ok(nota)
}

/// Fișierele de intrare (`None` = nu există), cu numele lui `--raspunsuri` (`Path.name`).
pub struct Intrari<'a> {
    pub manifest: Option<&'a [u8]>,
    pub itemi: Option<&'a [u8]>,
    pub excluse: Option<&'a [u8]>,
    pub raspunsuri: Option<&'a [u8]>,
    pub nume_raspunsuri: &'a str,
}

/// Ce a ieșit: ce s-ar scrie pe ecran (stdout), conținutul lui `--iesire` și codul de ieșire / eroarea.
pub struct RezNota {
    pub ecran: String,
    pub fisier: Option<String>,
    pub iesire: Result<i32, Eroare>,
}

pub fn principal(f: &Intrari) -> RezNota {
    match ruleaza(f) {
        Ok(t) => RezNota { ecran: format!("{}\n", t), fisier: Some(format!("{}\n", t)), iesire: Ok(0) },
        Err(e) => RezNota { ecran: String::new(), fisier: None, iesire: Err(e) },
    }
}

const LIPSA: Eroare = Eroare::Python("FileNotFoundError");

fn ruleaza(f: &Intrari) -> Result<String, Eroare> {
    let man = json::citeste(f.manifest.ok_or(LIPSA)?)?;
    let suma = crate::sha256::sha256_hex(f.itemi.ok_or(LIPSA)?);
    let astept = man.cheie("desfacute")?.cheie(ITEMI)?.cheie("sha256")?;
    if !egal(astept, &V::Text(suma.clone())) {
        return Err(refuz(format!("REFUZ: {} nu are suma din MANIFEST.json", ITEMI)));
    }
    let sc = json::citeste(f.excluse.ok_or(LIPSA)?)?;
    let V::Obiect(_) = sc else { return Err(Eroare::Python("AttributeError")) };
    let ramase = if sc.are("potriviri_ramase_in_ce_se_noteaza") {
        sc.cheie("potriviri_ramase_in_ce_se_noteaza")?.clone()
    } else {
        V::Int(1)
    };
    if !egal(&ramase, &V::Int(0)) {
        return Err(refuz(String::from("REFUZ: scurgerile nu sunt la zero după scoatere")));
    }
    let itemi = json::citeste_jsonl(f.itemi.ok_or(LIPSA)?)?;
    let mut biti: Vec<(String, V)> = Vec::new();
    for r in json::citeste_jsonl(f.raspunsuri.ok_or(LIPSA)?)? {
        let id = cheie(r.cheie("id")?)?;
        if biti.iter().any(|b| b.0 == id) {
            return Err(refuz(format!("REFUZ: id dublu în răspunsuri: {}", id)));
        }
        biti.push((String::from(id), r));
    }
    let ex = sc.cheie("excluse")?;
    let multe = multime(ex)?;
    let mut nota = noteaza(&itemi, &biti, &multe)?;
    let ia = |k: &str, implicit: Js| if sc.are(k) { js(sc.cheie(k).unwrap()) } else { implicit };
    nota.push((
        String::from("_"),
        Js::Obiect(alloc::vec![
            (String::from("examen"), Js::text("R4")),
            (String::from("sha256_itemi"), js(astept)),
            (String::from("excluse"), Js::int(lungime(ex))),
            (String::from("ani_scosi"), ia("ani_scosi", Js::Lista(Vec::new()))),
            (String::from("data_surse"), ia("data_surse", Js::Nul)),
            (String::from("raspunsuri"), Js::text(f.nume_raspunsuri)),
        ]),
    ));
    let mut tot = Js::Obiect(nota);
    tot.sorteaza();
    Ok(dumps(&tot, 1))
}
