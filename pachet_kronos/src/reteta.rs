//! Pachetul întreg al unealtei `unelte/pachet_os.py` (S165), fără start (`--fara-start`: greutățile de start se trag pe
//! placă, `FORMAT.md` §7 Î5): `ferestre.bin`, `FORMAT.md`, `reteta.json`, `SHA256SUMS`, toate identice la octet cu ale
//! unealtei pe aceleași intrări (`tests/pachet_intreg.rs`). Descrierea câmp cu câmp: `../FORMAT.md` §5 și §12.
//!
//! Intrările sunt cele pe care le citește unealta: `rezultat.json` al rulării (argumentele), `rezultat.json` al rulărilor
//! de referință (pașii), harta grupelor și, dacă nu e `--fara-sume-date`, sumele fișierelor de date.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::Json;
use crate::pyjson::{self, cale_posix, egal_python, str_python};
use crate::tragere::{self, Grupa, Tragere, GRUPE};
use crate::{sha256, Parametri, Randuri};

/// `laborator_trepte.SAMANTA`.
pub const SAMANTA: i64 = 1163;
/// `laborator_trepte.RATA_VARF`.
pub const RATA_VARF: f64 = 6e-4;
/// `laborator_date.HARTA`.
pub const HARTA: &str = "lucru/laborator/harta_surse_w2.json";
/// `laborator_trepte.TOKENIZER`.
pub const TOKENIZER: &str = "date/ws/bpe_16384.json";
/// `laborator_trepte.BUCATI`.
pub const BUCATI: &str = "lucru/bucati/w2_amestec_be12";
/// `pachet_os.REZERVA_PASI`.
pub const REZERVA_PASI: f64 = 1.3;

/// Argumentele lui `laborator_date.parser()`, în ordinea din parser, cu implicitele lui
/// `parse_args(["--reteta", "0", "--iesire", "x"])` (citite din cod, `unelte/laborator_date.py`).
pub fn argumente_implicite() -> Vec<(&'static str, Json)> {
    use Json::*;
    alloc::vec![
        ("reteta", Int(0)), ("minute", Real(60.0)), ("k", Int(4)), ("minute_bucati", Real(40.0)),
        ("samanta", Int(SAMANTA)), ("dispozitiv", Json::text("cuda")), ("iesire", Json::text("x")),
        ("straturi", Int(12)), ("capete", Int(12)), ("n_emb", Int(768)), ("context", Int(512)), ("lot", Int(12)),
        ("adunare", Int(8)), ("rata", Real(RATA_VARF)), ("incalzire_minute", Real(3.0)), ("racire_minute", Real(15.0)),
        ("secunde_intre_randuri", Real(60.0)), ("fara_r1", Bool(false)), ("fara_examene", Bool(false)),
        ("memorie_max_gb", Real(5.9)), ("harta", Json::text(HARTA)), ("amestec", Nul), ("amestec_2", Nul),
        ("minut_schimb", Nul), ("martori", Bool(false)), ("ferestre_trepte", Nul), ("qk_norm", Bool(false)),
    ]
}

/// `pachet_os.argumente_din_rulare`: argumentele rulării, în ordinea parserului (cele în plus sunt lăsate deoparte),
/// cu sămânța schimbată dacă e dată, și aceleași refuzuri.
pub fn argumente_din_rulare(rezultat: &Json, samanta: Option<i64>) -> Result<Json, String> {
    let mut vechi = rezultat.cheie("argumente").cloned().ok_or("rezultat.json: lipsește argumente")?;
    if !matches!(vechi, Json::Obiect(_)) {
        return Err(String::from("rezultat.json: argumente nu e un obiect"));
    }
    if let Some(s) = samanta {
        vechi.pune("samanta", Json::Int(s));
    }
    let impl_ = argumente_implicite();
    let mut lipsa: Vec<&str> = impl_.iter().filter(|(k, _)| vechi.cheie(k).is_none()).map(|(k, _)| *k).collect();
    if !lipsa.is_empty() {
        lipsa.sort();
        return Err(format!("rularea n-are argumentele {:?}: nu e o rulare laborator_date", lipsa));
    }
    let a = Json::Obiect(impl_.iter().map(|(k, _)| (String::from(*k), vechi.cheie(k).unwrap().clone())).collect());
    let g = |k: &str| a.cheie(k).unwrap();
    if egal_python(g("reteta"), &Json::Int(1)) {
        let k = g("k").ca_f64().ok_or("k nu e număr")?;
        let mb = g("minute_bucati").ca_f64().ok_or("minute_bucati nu e număr")?;
        if k < 2.0 || mb <= 0.0 {
            return Err(String::from("rețeta 1 cere --k ≥ 2 și --minute-bucati > 0"));
        }
    }
    if !matches!(g("amestec_2"), Json::Nul) {
        return Err(String::from("--amestec-2 schimbă tragerea după ceas: pachetul de acum nu știe asta"));
    }
    if g("ferestre_trepte").adevarat() {
        return Err(String::from("rularea are --ferestre-trepte (L3): formatul v1 nu poate descrie L3, vezi PACHET_OS.md"));
    }
    Ok(a)
}

/// `pachet_os._argv_din`: linia de comandă `laborator_date` (doar ce diferă de implicite, plus `--reteta` și `--iesire`).
pub fn argv_din(a: &Json) -> Vec<String> {
    let impl_ = argumente_implicite();
    let mut out = alloc::vec![String::from("--reteta"), str_python(a.cheie("reteta").unwrap_or(&Json::Nul))];
    if let Json::Obiect(kv) = a {
        for (k, v) in kv {
            if k == "reteta" {
                continue;
            }
            let implicit = impl_.iter().find(|(n, _)| n == k).map(|(_, v)| v);
            if k != "iesire" && implicit.map(|d| egal_python(v, d)).unwrap_or(false) {
                continue;
            }
            let opt = format!("--{}", k.replace('_', "-"));
            match v {
                Json::Bool(b) => {
                    if *b {
                        out.push(opt);
                    }
                }
                Json::Nul => {}
                _ => {
                    out.push(opt);
                    out.push(str_python(v));
                }
            }
        }
    }
    out
}

fn ori_60(v: &Json) -> Result<Json, String> {
    v.ca_f64().map(|x| Json::Real(x * 60.0)).ok_or_else(|| String::from("aștept un număr"))
}

fn int_python(v: &Json) -> Result<i64, String> {
    match v {
        Json::Real(x) if x.is_finite() => Ok(*x as i64),
        _ => v.ca_i64().ok_or_else(|| String::from("aștept un întreg")),
    }
}

/// `laborator_trepte.setari_model` (cu `cale_tokenizer` și `dispozitiv` puse cum le pune `pachet_os` în rețetă).
pub fn setari_model(a: &Json) -> Result<Json, String> {
    let g = |k: &str| a.cheie(k).cloned().unwrap_or(Json::Nul);
    let r1 = egal_python(&g("reteta"), &Json::Int(1));
    Ok(Json::obiect(alloc::vec![
        ("n_straturi", g("straturi")), ("n_capete", g("capete")), ("n_emb", g("n_emb")), ("context", g("context")),
        ("lot", g("lot")), ("rata_invatare", g("rata")), ("dropout", Json::Real(0.0)), ("tokenizer", Json::text("bpe")),
        ("cale_tokenizer", Json::text(TOKENIZER)), ("dispozitiv", g("dispozitiv")), ("samanta", g("samanta")),
        ("adunare_loturi", g("adunare")), ("abatere_incorporari", Json::Real(0.02)),
        ("incalzire_secunde", ori_60(&g("incalzire_minute"))?), ("racire_secunde", ori_60(&g("racire_minute"))?),
        ("k_bucata", if r1 { g("k") } else { Json::Int(1) }),
        ("minute_bucati", if r1 { g("minute_bucati") } else { Json::Real(0.0) }),
    ]))
}

fn numar_max(xs: &[&Json]) -> Result<Json, String> {
    let mut best: Option<&Json> = None;
    for x in xs {
        let v = x.ca_f64().ok_or("pasi nu e număr")?;
        if best.map(|b| v > b.ca_f64().unwrap()).unwrap_or(true) {
            best = Some(x);
        }
    }
    best.cloned().ok_or_else(|| String::from("nicio rulare de referință"))
}

fn ceil_poz(x: f64) -> i64 {
    let t = x as i64;
    if (t as f64) < x {
        t + 1
    } else {
        t
    }
}

fn drum<'a>(j: &'a Json, chei: &[&str]) -> Result<&'a Json, String> {
    let mut v = j;
    for k in chei {
        v = v.cheie(k).ok_or_else(|| format!("rezultat.json: lipsește {}", chei.join(".")))?;
    }
    Ok(v)
}

/// `pachet_os.referinta`: pașii rulărilor de referință (`dosar` așa cum a fost dat, `rezultat.json` al lui).
pub fn referinta(rulari: &[(&str, &Json)]) -> Result<(Json, Json, i64), String> {
    let mut lista = Vec::new();
    let mut pasi = Vec::new();
    for (d, rez) in rulari {
        let b = drum(rez, &["bucla"])?;
        pasi.push(drum(b, &["pasi"])?);
        lista.push(Json::obiect(alloc::vec![
            ("dosar", Json::Text(cale_posix(d))), ("samanta", drum(rez, &["argumente", "samanta"])?.clone()),
            ("pasi", drum(b, &["pasi"])?.clone()), ("pasi_bucati", drum(b, &["pe_faza", "bucati", "pasi"])?.clone()),
            ("pasi_simboluri", drum(b, &["pe_faza", "simboluri", "pasi"])?.clone()),
            ("secunde_bucla", drum(b, &["secunde_bucla"])?.clone()),
            ("versiuni", rez.cheie("versiuni").cloned().unwrap_or(Json::Nul)),
        ]));
    }
    let max = numar_max(&pasi)?;
    let ceruti = ceil_poz(REZERVA_PASI * max.ca_f64().unwrap());
    let j = Json::obiect(alloc::vec![
        ("rulari", Json::Lista(lista)), ("pasi_max", max.clone()), ("rezerva", Json::Real(REZERVA_PASI)),
        ("pasi_ceruti", Json::Int(ceruti)),
    ]);
    Ok((j, max, ceruti))
}

/// Grupele și ponderile din hartă (`harta_surse_w2.json`), pentru tragerea cu amestec; refuză o hartă fără
/// `verificari.toate_ok` (ca `laborator_date.citeste_harta`).
pub fn tragere_din_harta(harta: &Json, amestec: Option<&str>) -> Result<Tragere, String> {
    if !harta.cheie("verificari").and_then(|v| v.cheie("toate_ok")).map(|v| v.adevarat()).unwrap_or(false) {
        return Err(String::from("harta nu are toate verificările trecute"));
    }
    let total = harta.cheie("simboluri_total").and_then(|v| v.ca_i64()).ok_or("harta: simboluri_total")?;
    let Some(text) = amestec else {
        return Ok(Tragere::Uniform { simboluri_total: total as u64 });
    };
    let gr = harta.cheie("grupe").ok_or("harta: lipsește grupe")?;
    let mut grupe = Vec::new();
    let mut naturale = Vec::new();
    for g in GRUPE {
        let x = gr.cheie(g).ok_or_else(|| format!("harta: lipsește grupa {}", g))?;
        let mut intervale = Vec::new();
        if let Some(Json::Lista(iv)) = x.cheie("intervale") {
            for p in iv {
                match p {
                    Json::Lista(ab) if ab.len() == 2 => {
                        let a = ab[0].ca_i64().ok_or("harta: interval")?;
                        let b = ab[1].ca_i64().ok_or("harta: interval")?;
                        intervale.push((a as u64, b as u64));
                    }
                    _ => return Err(String::from("harta: interval greșit")),
                }
            }
        }
        grupe.push(Grupa { intervale });
        naturale.push(x.cheie("parte_reala").and_then(|v| v.ca_f64()).unwrap_or(0.0));
    }
    let ponderi = tragere::citeste_amestec(text, &GRUPE, Some(&naturale))?;
    Ok(Tragere::PeGrupe { grupe, ponderi })
}

/// Sumele datelor (`pachet_os.sume_date`), date de cine are fișierele: bucățile W2 (nume, SHA-256, octeți), harta,
/// tokenizerul.
#[derive(Clone, Debug)]
pub struct SumeDate {
    pub bucati: Vec<(String, String, u64)>,
    pub harta_sha256: String,
    pub tokenizer_sha256: String,
}

/// `{nume: {"sha256", "octeti"}}` în ordinea numelor.
pub fn sume_fisiere(xs: &[(String, String, u64)]) -> Json {
    let mut v: Vec<&(String, String, u64)> = xs.iter().collect();
    v.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    Json::Obiect(v.into_iter().map(|(n, s, o)| (n.clone(), Json::obiect(alloc::vec![
        ("sha256", Json::text(s)), ("octeti", Json::Int(*o as i64))]))).collect())
}

/// Intrările lui `pachet_os.main` cu `--fara-start`.
pub struct Intrare<'a> {
    /// `--din-rulare`, cum a fost dat.
    pub din_rulare: &'a str,
    /// `rezultat.json` al rulării.
    pub rezultat: &'a Json,
    /// `--samanta`.
    pub samanta: Option<i64>,
    /// `--rulari-referinta`: (dosarul cum a fost dat, `rezultat.json` al lui).
    pub referinte: Vec<(&'a str, &'a Json)>,
    /// `--pasi`.
    pub pasi: Option<u64>,
    /// Harta din `argumente.harta`.
    pub harta: &'a Json,
    /// `None` = `--fara-sume-date`.
    pub date: Option<SumeDate>,
}

pub const CE_ESTE: &str = "S165 (C-183 A0): rețeta unei antrenări laborator_date, ca să pornească în OS exact ca în Windows";

/// Pachetul: `[(nume, octeți)]` pentru `FORMAT.md`, `ferestre.bin`, `reteta.json`, `SHA256SUMS`.
pub fn pachet_os(i: &Intrare, r: Randuri) -> Result<Vec<(String, Vec<u8>)>, String> {
    let ar = argumente_din_rulare(i.rezultat, i.samanta)?;
    let g = |k: &str| ar.cheie(k).unwrap().clone();
    let (ref_j, pasi_max, ceruti) = referinta(&i.referinte)?;
    let pasi = i.pasi.map(|p| p as i64).unwrap_or(ceruti);
    if pasi <= 0 {
        return Err(String::from("pașii trebuie să fie cel puțin 1"));
    }
    let setari = setari_model(&ar)?;
    let s = |k: &str| setari.cheie(k).unwrap().clone();
    let amestec = g("amestec");
    let t = tragere_din_harta(i.harta, amestec.ca_text())?;
    if !matches!(amestec, Json::Nul | Json::Text(_)) {
        return Err(String::from("--amestec nu e text"));
    }
    let context = int_python(&s("context"))?;
    let k = int_python(&s("k_bucata"))?;
    let samanta = g("samanta").ca_i64().ok_or("samanta nu e întreg")?;
    if samanta < 0 {
        return Err(String::from("sămânță negativă: torch.manual_seed n-a fost măsurat aici"));
    }
    let u32_ = |v: Json, n: &str| -> Result<u32, String> {
        v.ca_i64().and_then(|x| u32::try_from(x).ok()).ok_or_else(|| format!("{} nu e un întreg pe 32 de biți", n))
    };
    let p = Parametri { samanta: samanta as u64, pasi: pasi as u64, adunare: u32_(g("adunare"), "adunare")?,
                        lot: u32_(g("lot"), "lot")?, context: u32::try_from(context).map_err(|_| "context")?,
                        k: u32::try_from(k).map_err(|_| "k")? };
    let f = crate::ferestre(&p, &t)?;
    let total = i.harta.cheie("simboluri_total").and_then(|v| v.ca_i64()).unwrap_or(0) as u64;
    crate::verifica_in_sir(&f.inceputuri, (context + k) as u64, total).map_err(|_| String::from("o fereastră iese din șirul de simboluri"))?;
    let fb = f.scrie()?;
    let fm = crate::format_md(r);

    let pe_grupe = Json::Obiect(GRUPE.iter().enumerate().map(|(gi, n)| {
        (String::from(*n), Json::Int(f.grupe.iter().filter(|&&x| x as usize == gi).count() as i64))
    }).collect());
    let ponderi = match &t {
        Tragere::PeGrupe { ponderi, .. } => Json::Obiect(GRUPE.iter().zip(ponderi).map(|(n, v)| (String::from(*n), Json::Real(*v))).collect()),
        Tragere::Uniform { .. } => Json::Nul,
    };
    let comanda = format!("python -X utf8 unelte/laborator_date.py {}", argv_din(&ar).join(" "));
    let mut setari_r = setari.clone();
    setari_r.pune("cale_tokenizer", Json::text(TOKENIZER));
    setari_r.pune("dispozitiv", g("dispozitiv"));
    let pmax = pasi_max.ca_f64().unwrap();
    if pmax == 0.0 {
        return Err(String::from("rularea de referință are 0 pași"));
    }
    let mut reteta = Json::obiect(alloc::vec![
        ("ce_este", Json::text(CE_ESTE)),
        ("din_rulare", Json::Text(cale_posix(i.din_rulare))),
        ("samanta", g("samanta")),
        ("argumente", ar.clone()),
        ("comanda_windows", Json::Text(comanda)),
        ("setari_model", setari_r),
        ("optimizator", Json::obiect(alloc::vec![
            ("fel", Json::text("AdamW")), ("beta1", Json::Real(0.9)), ("beta2", Json::Real(0.999)),
            ("eps", Json::Real(1e-8)), ("scaderea_greutatilor", Json::Real(0.1)), ("taierea_gradientului", Json::Real(1.0)),
            ("rata_varf", g("rata")),
            ("rata_dupa_ceas", Json::text("încălzire liniară în incalzire_secunde, constantă, răcire liniară la 0 în \
ultimele racire_secunde ale bugetului (ModelTrepte.rata_dupa_ceas)")),
            ("pierderea_pe_pas", Json::text("media celor `adunare` loturi (pierderea ÷ adunare, gradientele adunate)")),
        ])),
        ("precizie", Json::text("bf16 cu autocast pe placă (dacă torch.cuda.is_bf16_supported()), greutățile și AdamW în float32")),
        ("faze", Json::obiect(alloc::vec![
            ("buget_secunde", ori_60(&g("minute"))?), ("bucati_secunde", ori_60(&s("minute_bucati"))?),
            ("k_bucata", s("k_bucata")), ("lungime_fereastra_bucati", Json::Int(context + k)),
            ("lungime_fereastra_simboluri", Json::Int(context + 1)),
            ("nota", Json::text("faza după ceas; începuturile ferestrelor sunt aceleași în ambele faze")),
        ])),
        ("amestec", Json::obiect(alloc::vec![("text", amestec.clone()), ("ponderi", ponderi)])),
        ("la_sfarsit", Json::obiect(alloc::vec![
            ("examene", Json::Bool(!g("fara_examene").adevarat())), ("r1", Json::Bool(!g("fara_r1").adevarat())),
            ("martori", g("martori")),
            ("ce", Json::text("laborator_trepte.examene (română curat, examen_bpb) + martori_date.masoara_model")),
        ])),
        ("ferestre", Json::obiect(alloc::vec![
            ("fisier", Json::text("ferestre.bin")), ("pasi", Json::Int(pasi)),
            ("ferestre", Json::Int(f.inceputuri.len() as i64)), ("pe_grupe", pe_grupe),
            ("rezerva_fata_de_cea_mai_lunga", Json::Real(pasi as f64 / pmax)),
        ])),
        ("referinta", ref_j),
        ("start", Json::Nul),
    ]);
    if let Some(d) = &i.date {
        reteta.pune("date", Json::obiect(alloc::vec![
            ("bucati", sume_fisiere(&d.bucati)), ("director_bucati", Json::text(BUCATI)),
            ("harta", Json::obiect(alloc::vec![("cale", Json::text(HARTA)), ("sha256", Json::text(&d.harta_sha256))])),
            ("tokenizer", Json::obiect(alloc::vec![("cale", Json::text(TOKENIZER)), ("sha256", Json::text(&d.tokenizer_sha256))])),
        ]));
    }
    reteta.pune("sha256", Json::obiect(alloc::vec![
        ("FORMAT.md", Json::Text(sha256::sha256_hex(&fm))), ("ferestre.bin", Json::Text(sha256::sha256_hex(&fb))),
    ]));
    let rj = crate::cu_randuri(&pyjson::scrie(&reteta), r);
    let ss = crate::sha256sums(&[("FORMAT.md", &fm), ("ferestre.bin", &fb), ("reteta.json", &rj)], r);
    Ok(alloc::vec![(String::from("FORMAT.md"), fm), (String::from("ferestre.bin"), fb),
                   (String::from("reteta.json"), rj), (String::from("SHA256SUMS"), ss)])
}
