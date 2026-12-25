//! A doua noapte pe ferestre nevăzute: `reordoneaza` și `verifica` din `unelte/pachet_os_a2.py` (Kronos, S230, `df6b791`),
//! scrise din nou, din cod (FORMAT.md §28).
//!
//! Același pachet, aceleași ferestre la octet, în altă ordine: întâi ferestrele `prag … N−1` în ordinea lor de acum,
//! apoi `0 … prag−1` amestecate cu `random.Random(samanta).shuffle` ([`crate::pyrandom`], [`crate::fapte::shuffle`]).
//! `index.json` și `FORMAT.md` se copiază neschimbate; în `reteta.json` se schimbă doar `start`, `sha256` și se adaugă
//! `ordine`; `start_f32.kgr` = startul dat (verificat: forma ca a startului vechi, toți tensorii F32, numere finite)
//! sau, fără start nou, cel vechi copiat.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::fapte::shuffle;
use crate::json::{self, Json};
use crate::kfe1::Ferestre;
use crate::kgr::{self, Kgr};
use crate::pyjson::{self, repr_f64};
use crate::pyrandom::PyRandom;
use crate::sha256::sha256_hex;
use crate::{cu_randuri, Randuri};

/// `ABATERE_MAX_PUNCTE`: cât se poate depărta partea unei grupe (în puncte procentuale) de cea din tot pachetul vechi.
pub const ABATERE_MAX_PUNCTE: f64 = 0.5;

/// Nota pusă în `reteta.json` → `start` (textul uneltei).
pub const NOTA_START: &str = "modelul nopții 1 a brațului A (doar greutățile: AdamW și rata pornesc de la zero)";

/// `ordine_a2(n, prag, samanta)`: indicii vechi în ordinea nouă.
pub fn ordine_a2(n: usize, prag: usize, samanta: i128) -> Result<Vec<usize>, String> {
    if !(0 < prag && prag < n) {
        return Err(format!("pragul {} trebuie să fie între 1 și {}", prag, n as i128 - 1));
    }
    let mut rest: Vec<usize> = (0..prag).collect();
    let mut rng = PyRandom::new(samanta);
    shuffle(&mut rng, &mut rest);
    let mut o: Vec<usize> = (prag..n).collect();
    o.extend(rest);
    Ok(o)
}

/// `f"{x:,}".replace(",", ".")`.
pub fn cu_puncte(x: u64) -> String {
    let s = format!("{}", x);
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// `text_ordine`: rândul `ordine` din rețetă; `din_rel` = `pa._rel(din_pachet)` (calea față de rădăcina depozitului
/// Kronos, sau calea dată, dacă pachetul e în afara lui).
pub fn text_ordine(prag: u64, n: u64, samanta: i128, din_rel: &str) -> String {
    format!(
        "A2: întâi {}…{}, apoi restul (0…{}) amestecat cu random.Random({}).shuffle; ferestrele din {}, neschimbate",
        cu_puncte(prag), cu_puncte(n - 1), cu_puncte(prag - 1), samanta, din_rel
    )
}

/// Startul nou (`--start`).
pub struct StartNou<'a> {
    pub octeti: &'a [u8],
    /// `Path(start).as_posix()`: calea așa cum a fost dată.
    pub din: &'a str,
    /// `pa._rel(din_pachet / "start_f32.kgr")`.
    pub forma_ca_la: &'a str,
}

/// Ce citește `reordoneaza` din pachetul vechi.
pub struct Intrare<'a> {
    pub ferestre: &'a [u8],
    pub index: &'a [u8],
    pub format_md: &'a [u8],
    pub reteta: &'a [u8],
    /// `start_f32.kgr` al pachetului vechi, dacă are.
    pub start_vechi: Option<&'a [u8]>,
    pub prag: u64,
    pub samanta: i128,
    /// `pa._rel(din_pachet)`.
    pub din_rel: &'a str,
    pub start: Option<StartNou<'a>>,
}

fn text_utf8(b: &[u8], nume: &str) -> Result<String, String> {
    // `read_text(encoding="utf-8")`: și pe Windows rândurile `\r\n` devin `\n`; pentru JSON nu contează.
    core::str::from_utf8(b).map(String::from).map_err(|_| format!("{} nu e UTF-8", nume))
}

/// `reordoneaza`: fișierele dosarului nou, `[(nume, octeți)]`, în ordinea numelor (ca `SHA256SUMS`), cu `SHA256SUMS` la
/// sfârșit. `r` = rândurile fișierelor text scrise de unealtă (`reteta.json`, `SHA256SUMS`).
pub fn reordoneaza(i: &Intrare, r: Randuri) -> Result<Vec<(String, Vec<u8>)>, String> {
    let vechi = Ferestre::citeste(i.ferestre)?;
    let n = vechi.inceputuri.len();
    let prag = usize::try_from(i.prag).map_err(|_| String::from("prag prea mare"))?;
    let ordine = ordine_a2(n, prag, i.samanta)?;
    let mut start_info = None;
    if let Some(s) = &i.start {
        let k_nou = Kgr::citeste(s.octeti)?;
        if let Some(sv) = i.start_vechi {
            let dif = kgr::compara_forma(&k_nou, &Kgr::citeste(sv)?);
            if !dif.is_empty() {
                return Err(format!("startul nu are forma pachetului vechi: {}", dif.join("; ")));
            }
        }
        let vs = kgr::verifica_start(s.octeti)?;
        if !vs.ok() {
            let nef: Vec<&str> = vs.nefiniti.iter().map(|x| x.as_str()).collect();
            let py = |b: bool| if b { "True" } else { "False" };
            return Err(format!(
                "startul nu e bun: {{'tensori': {}, 'toti_f32': {}, 'nefiniti': {}, 'parametri': {}, 'ok': {}}}",
                vs.tensori, py(vs.toti_f32), kgr::repr_lista_texte(&nef), vs.parametri, py(vs.ok())
            ));
        }
        let mar = |k: &str| pyjson::str_python(k_nou.cheie(k).unwrap_or(&Json::Nul));
        let sha = sha256_hex(s.octeti);
        start_info = Some(Json::obiect(alloc::vec![
            ("fisier", Json::text("start_f32.kgr")),
            ("din", Json::text(s.din)),
            ("sha256_sursa", Json::Text(sha.clone())),
            ("copiat_neschimbat", Json::Bool(true)),
            ("tensori", Json::Int(vs.tensori as i64)),
            ("toti_f32", Json::Bool(vs.toti_f32)),
            ("toti_finiti", Json::Bool(vs.nefiniti.is_empty())),
            ("marime", Json::Text(format!("{} × {}", mar("n_straturi"), mar("n_emb")))),
            ("forma_ca_la", Json::text(s.forma_ca_la)),
            ("egal_cu_startul_din_windows", Json::Bool(false)),
            ("nota", Json::text(NOTA_START)),
        ]));
    }
    let f = Ferestre {
        inceputuri: ordine.iter().map(|&o| vechi.inceputuri[o]).collect(),
        grupe: ordine.iter().map(|&o| vechi.grupe[o]).collect(),
        ..vechi.clone()
    };
    let fb = f.scrie()?;
    let mut reteta = json::citeste(&text_utf8(i.reteta, "reteta.json")?)?;
    if !matches!(reteta, Json::Obiect(_)) {
        return Err(String::from("reteta.json nu e un obiect"));
    }
    let start_fis: Option<Vec<u8>> = match (&i.start, i.start_vechi) {
        (Some(s), _) => Some(s.octeti.to_vec()),
        (None, Some(sv)) => Some(sv.to_vec()),
        (None, None) => None,
    };
    if let Some(si) = start_info {
        reteta.pune("start", si);
    }
    reteta.pune("ordine", Json::Text(text_ordine(i.prag, n as u64, i.samanta, i.din_rel)));
    if let Json::Obiect(kv) = &mut reteta {
        kv.retain(|(k, _)| k != "sha256");
    }
    let mut fisiere: Vec<(String, Vec<u8>)> = alloc::vec![
        (String::from("FORMAT.md"), i.format_md.to_vec()),
        (String::from("ferestre.bin"), fb),
        (String::from("index.json"), i.index.to_vec()),
    ];
    if let Some(s) = start_fis {
        fisiere.push((String::from("start_f32.kgr"), s));
    }
    fisiere.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    reteta.pune("sha256", Json::Obiect(fisiere.iter().map(|(n, b)| (n.clone(), Json::Text(sha256_hex(b)))).collect()));
    let rj = cu_randuri(&pyjson::scrie(&reteta), r);
    fisiere.push((String::from("reteta.json"), rj));
    fisiere.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let refs: Vec<(&str, &[u8])> = fisiere.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    let ss = crate::sha256sums(&refs, r);
    fisiere.push((String::from("SHA256SUMS"), ss));
    Ok(fisiere)
}

// ---- verifica ----------------------------------------------------------------------------------------------------

/// `round(x, nd)` din Python pentru un număr real: rotunjirea corectă a valorii exacte, la jumătate spre cifra pară.
pub fn round_py(x: f64, nd: usize) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    // Valoarea exactă a unui f64 are cel mult 1.074 de cifre după virgulă: cu 1.100, șirul e exact.
    let s = format!("{:.1100}", x.abs());
    let (ip, fp) = s.split_once('.').unwrap_or((&s, ""));
    let (pastrat, rest) = fp.split_at(nd.min(fp.len()));
    let mut cifre: Vec<u8> = ip.bytes().chain(pastrat.bytes()).collect();
    let rb = rest.as_bytes();
    let sus = match rb.first() {
        None => false,
        Some(&c) if c > b'5' => true,
        Some(&c) if c < b'5' => false,
        _ => rb[1..].iter().any(|&c| c != b'0') || (cifre.last().copied().unwrap_or(b'0') - b'0') % 2 == 1,
    };
    if sus {
        let mut j = cifre.len();
        loop {
            if j == 0 {
                cifre.insert(0, b'1');
                break;
            }
            j -= 1;
            if cifre[j] == b'9' {
                cifre[j] = b'0';
            } else {
                cifre[j] += 1;
                break;
            }
        }
    }
    let virgula = cifre.len() - pastrat.len();
    let mut t = String::from(core::str::from_utf8(&cifre[..virgula]).unwrap());
    t.push('.');
    t.push_str(core::str::from_utf8(&cifre[virgula..]).unwrap());
    t.push('0');
    let v: f64 = t.parse().unwrap_or(0.0);
    if x < 0.0 {
        -v
    } else {
        v
    }
}

/// `parti(grupe, nume)`: partea fiecărei grupe, în procente rotunjite la 4 zecimale.
pub fn parti(grupe: &[u8], nume: &[String]) -> Vec<(String, f64)> {
    let n = grupe.len() as f64;
    let mut c = [0u64; 256];
    for &g in grupe {
        c[g as usize] += 1;
    }
    nume.iter().enumerate().map(|(i, g)| (g.clone(), round_py(100.0 * c[i] as f64 / n, 4))).collect()
}

fn obiect_reale(p: &[(String, f64)]) -> Json {
    Json::Obiect(p.iter().map(|(k, v)| (k.clone(), Json::Real(*v))).collect())
}

/// `repr` din Python pentru un dicționar text → număr real.
fn repr_dict(p: &[(String, f64)]) -> String {
    let v: Vec<String> = p.iter().map(|(k, x)| format!("{}: {}", kgr::repr_text(k), repr_f64(*x))).collect();
    format!("{{{}}}", v.join(", "))
}

/// `chei_diferite(a, b)`: cheile care diferă (sau lipsesc dintr-o parte), în ordinea `sorted`.
pub fn chei_diferite(a: &Json, b: &Json) -> Vec<String> {
    let (Json::Obiect(x), Json::Obiect(y)) = (a, b) else { return Vec::new() };
    let mut toate: Vec<&String> = x.iter().chain(y.iter()).map(|(k, _)| k).collect();
    toate.sort();
    toate.dedup();
    toate
        .into_iter()
        .filter(|k| match (a.cheie(k), b.cheie(k)) {
            (Some(p), Some(q)) => !pyjson::egal_python(p, q),
            _ => true,
        })
        .cloned()
        .collect()
}

/// Ce citește `verifica`: dosarul nou (fișierele lui, după nume) și pachetul vechi.
pub struct IntrareVerifica<'a> {
    /// Fișierele dosarului nou: cel puțin `SHA256SUMS`, `ferestre.bin`, `index.json`, `FORMAT.md`, `reteta.json`.
    pub pachet: &'a [(&'a str, &'a [u8])],
    pub ferestre_vechi: &'a [u8],
    pub index_vechi: &'a [u8],
    pub format_vechi: &'a [u8],
    pub reteta_veche: &'a [u8],
    pub prag: u64,
    pub samanta: i128,
    pub vazute: Option<u64>,
}

/// `verifica`: raportul, aceleași chei și valori ca unealta (`json.dumps(rez, ensure_ascii=False, indent=1)` =
/// `pyjson::scrie(&raport)`); `raport["ok"]` spune dacă pachetul e bun.
pub fn verifica(i: &IntrareVerifica) -> Result<Json, String> {
    let fis = |n: &str| -> Result<&[u8], String> {
        i.pachet.iter().find(|(x, _)| *x == n).map(|(_, b)| *b).ok_or_else(|| format!("lipsește {}", n))
    };
    let mut probleme: Vec<String> = Vec::new();
    let mut sume: Vec<(String, Json)> = Vec::new();
    for (s, f) in crate::citeste_sume(fis("SHA256SUMS")?)? {
        let bun = s == sha256_hex(fis(&f)?);
        if !bun {
            probleme.push(format!("suma {}", f));
        }
        if let Some(p) = sume.iter_mut().find(|(k, _)| *k == f) {
            p.1 = Json::Bool(bun);
        } else {
            sume.push((f, Json::Bool(bun)));
        }
    }
    let f = Ferestre::citeste(fis("ferestre.bin")?)?;
    let v = Ferestre::citeste(i.ferestre_vechi)?;
    let n = v.inceputuri.len();
    let antet = (v.pasi, v.adunare, v.lot, v.context, v.k, &v.nume_grupe) == (f.pasi, f.adunare, f.lot, f.context, f.k, &f.nume_grupe);
    if !antet || f.inceputuri.len() != n {
        probleme.push(String::from("antetul, numele grupelor sau numărul de ferestre diferă"));
        return Ok(Json::obiect(alloc::vec![
            ("sume", Json::Obiect(sume)),
            ("probleme", Json::Lista(probleme.into_iter().map(Json::Text).collect())),
            ("ok", Json::Bool(false)),
        ]));
    }
    let perechi = |x: &Ferestre| {
        let mut p: Vec<(i64, u8)> = x.inceputuri.iter().copied().zip(x.grupe.iter().copied()).collect();
        p.sort_unstable();
        p
    };
    let aceeasi_multime = perechi(&f) == perechi(&v);
    if !aceeasi_multime {
        probleme.push(String::from("mulțimea ferestrelor diferă de pachetul vechi"));
    }
    let prag = usize::try_from(i.prag).map_err(|_| String::from("prag prea mare"))?;
    if prag > n {
        return Err(format!("pragul {} trebuie să fie între 1 și {}", prag, n as i128 - 1));
    }
    let m = n - prag;
    let coada_intai = f.inceputuri[..m] == v.inceputuri[prag..] && f.grupe[..m] == v.grupe[prag..];
    if !coada_intai {
        probleme.push(format!("primele {} ferestre nu sunt coada veche în ordine", m));
    }
    let ordine = ordine_a2(n, prag, i.samanta)?;
    let ordinea_calculata =
        ordine.iter().enumerate().all(|(j, &o)| f.inceputuri[j] == v.inceputuri[o] && f.grupe[j] == v.grupe[o]);
    if !ordinea_calculata {
        probleme.push(String::from("ordinea nu e cea calculată din nou (prag / sămânță)"));
    }
    for (x, vechi) in [("index.json", i.index_vechi), ("FORMAT.md", i.format_vechi)] {
        if fis(x)? != vechi {
            probleme.push(format!("{} diferă de cel vechi", x));
        }
    }
    let r_n = json::citeste(&text_utf8(fis("reteta.json")?, "reteta.json")?)?;
    let r_v = json::citeste(&text_utf8(i.reteta_veche, "reteta.json")?)?;
    let dif = chei_diferite(&r_n, &r_v);
    let neasteptate: Vec<&str> =
        dif.iter().map(|s| s.as_str()).filter(|k| !["start", "sha256", "ordine"].contains(k)).collect();
    if !neasteptate.is_empty() {
        probleme.push(format!(
            "chei schimbate în rețetă în afară de start / sha256 / ordine: {}",
            kgr::repr_lista_texte(&neasteptate)
        ));
    }
    let start = match i.pachet.iter().find(|(x, _)| *x == "start_f32.kgr") {
        None => Json::Nul,
        Some((_, b)) => {
            let sha = sha256_hex(b);
            let egal = matches!(r_n.cheie("start"), Some(Json::Obiect(_)))
                && r_n.cheie("start").and_then(|s| s.cheie("sha256_sursa")).and_then(|x| x.ca_text()) == Some(sha.as_str());
            Json::obiect(alloc::vec![("sha256", Json::Text(sha)), ("egal_cu_reteta", Json::Bool(egal))])
        }
    };
    let nume = &f.nume_grupe;
    let tot_vechi = parti(&v.grupe, nume);
    let mut pp: Vec<(String, Vec<(String, f64)>)> = Vec::new();
    let mut pune = |k: String, p: Vec<(String, f64)>| {
        if let Some(x) = pp.iter_mut().find(|(a, _)| *a == k) {
            x.1 = p;
        } else {
            pp.push((k, p));
        }
    };
    pune(String::from("tot_vechi"), tot_vechi.clone());
    pune(format!("primele_{}", m), parti(&f.grupe[..m], nume));
    if let Some(vz) = i.vazute.filter(|&x| x != 0) {
        let vz_u = (vz as usize).min(n);
        pune(format!("primele_{}", vz), parti(&f.grupe[..vz_u], nume));
        pune(format!("vechi_primele_{}", vz), parti(&v.grupe[..vz_u], nume));
    }
    pune(format!("primele_{}", prag), parti(&f.grupe[..prag], nume));
    let mut abateri: Vec<(String, Json)> = Vec::new();
    for (cheie, p) in &pp {
        if cheie == "tot_vechi" || cheie.starts_with("vechi_") {
            continue;
        }
        let ab: Vec<(String, f64)> =
            p.iter().zip(&tot_vechi).map(|((g, x), (_, t))| (g.clone(), round_py(x - t, 4))).collect();
        let mari: Vec<(String, f64)> = ab.iter().filter(|(_, d)| d.abs() > ABATERE_MAX_PUNCTE).cloned().collect();
        if !mari.is_empty() {
            probleme.push(format!(
                "{}: grupe peste ±{} puncte: {}", cheie, repr_f64(ABATERE_MAX_PUNCTE), repr_dict(&mari)
            ));
        }
        if let Some(x) = abateri.iter_mut().find(|(a, _)| a == cheie) {
            x.1 = obiect_reale(&ab);
        } else {
            abateri.push((cheie.clone(), obiect_reale(&ab)));
        }
    }
    let ok = probleme.is_empty();
    Ok(Json::obiect(alloc::vec![
        ("sume", Json::Obiect(sume)),
        ("ferestre", Json::Int(n as i64)),
        ("prag", Json::Int(i.prag as i64)),
        ("antet_la_fel", Json::Bool(antet)),
        ("aceeasi_multime", Json::Bool(aceeasi_multime)),
        ("coada_intai", Json::Bool(coada_intai)),
        ("ordinea_calculata", Json::Bool(ordinea_calculata)),
        ("chei_schimbate_reteta", Json::Lista(dif.into_iter().map(Json::Text).collect())),
        ("start", start),
        ("parti_pe_grupe", Json::Obiect(pp.into_iter().map(|(k, p)| (k, obiect_reale(&p))).collect())),
        ("abateri_puncte", Json::Obiect(abateri)),
        ("probleme", Json::Lista(probleme.into_iter().map(Json::Text).collect())),
        ("ok", Json::Bool(ok)),
    ]))
}
