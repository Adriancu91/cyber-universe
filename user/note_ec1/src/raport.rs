//! Fișierele de rezultat ale EC-1, în exact forma scrisă de `examen_ec1.noteaza` (SARCINA, pasul 6): raportul JSON
//! (`json.dumps(rez, ensure_ascii=False, indent=1, default=str)`, octeți UTF-8, fără rând nou la sfârșit) și fișierul
//! celor 20 de răspunsuri (`docs/conversatie/ec1/20_raspunsuri_<model>.md`). REGULI-NOTARE §12.

use crate::aleator::RandomPy;
use crate::n1::NotaN1;
use crate::n3::{corect_n3, NotaCalcule};
use crate::n5::{NotaR1, Procente};
use crate::note::{corect_chat, corect_formulari, Examen, NotaChat, NotaFormulari};
use crate::pyfmt::{dumps, obiect, round_py, Js};
use crate::Eroare;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Sămânța alegerii celor 20 (`SAMANTA` din `examen_ec1.py`).
pub const SAMANTA: u64 = 2216;

/// Un rând din `rezultate[N2|N3|N4]`: `corect` e `None` la perechile N2 care nu se notează (partea `c`; în JSON `null`).
#[derive(Debug, Clone, PartialEq)]
pub struct Rezultat {
    pub examen: String,
    pub id: String,
    pub intrebare: String,
    pub raspuns: String,
    pub corect: Option<bool>,
}

/// Ce examen e: dă funcția `corect` folosită în rezultate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fel {
    Chat,
    Calcule,
    Formulari,
}

/// `rezultate[cheie]` pentru un examen: `examen` = numele fișierului (`examen_chat.json` …), `raspuns(id)` = răspunsul
/// tăiat (în `examen_ec1` toate există; lipsă → `""`).
pub fn rezultate<'a>(
    fel: Fel,
    nume_fisier: &str,
    ex: &Examen,
    raspuns: impl Fn(&str) -> Option<&'a str>,
) -> Result<Vec<Rezultat>, Eroare> {
    let mut r = Vec::with_capacity(ex.perechi.len());
    for p in &ex.perechi {
        let rs = raspuns(&p.id).unwrap_or("");
        let corect = match fel {
            Fel::Chat => corect_chat(ex, p, rs)?,
            Fel::Calcule => Some(corect_n3(p, rs)?),
            Fel::Formulari => Some(corect_formulari(ex, p, rs)?),
        };
        r.push(Rezultat {
            examen: String::from(nume_fisier),
            id: p.id.clone(),
            intrebare: p.intrebare.clone(),
            raspuns: String::from(rs),
            corect,
        });
    }
    Ok(r)
}

/// Cele 20: `random.Random(2216).sample(rezultate["N2"] + rezultate["N4"], 20)`. `None` dacă sunt sub 20.
pub fn alege_20(n2: &[Rezultat], n4: &[Rezultat]) -> Option<Vec<Rezultat>> {
    let toate: Vec<&Rezultat> = n2.iter().chain(n4.iter()).collect();
    let idx = RandomPy::new(SAMANTA).sample(toate.len(), 20)?;
    Some(idx.into_iter().map(|i| toate[i].clone()).collect())
}

fn celula(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ⏎ ")
}

/// `tabel_20(model, alese)`: textul fișierului celor 20 de răspunsuri (se scrie ca octeți UTF-8, cu `\n`).
pub fn tabel_20(model: &str, alese: &[Rezultat]) -> String {
    let mut r = String::new();
    r.push_str(&format!(
        "# EC-1: 20 de răspunsuri ale modelului {} (din N2 chat + N4 formulări, random.Random({}))\n\n",
        model, SAMANTA
    ));
    r.push_str("Nota automată e cea a uneltei examenului; coloana „e bine? (Adrian)” e pentru Adrian.\n\n");
    r.push_str("| nr | examen | id | întrebare | răspunsul modelului | nota automată | e bine? (Adrian) |\n");
    r.push_str("|---|---|---|---|---|---|---|");
    for (i, x) in alese.iter().enumerate() {
        r.push_str(&format!(
            "\n| {} | {} | {} | {} | {} | {} |  |",
            i + 1,
            x.examen,
            x.id,
            celula(&x.intrebare),
            celula(&x.raspuns),
            if x.corect == Some(true) { "corect" } else { "greșit" }
        ));
    }
    r.push('\n');
    r
}

/// Calea fișierului celor 20, relativă la rădăcina Kronos, ca `str(Path)`: în Windows cu `\`, altfel cu `/`.
pub fn cale_douazeci(model: &str, windows: bool) -> String {
    let s = format!("docs/conversatie/ec1/20_raspunsuri_{}.md", model);
    if windows {
        s.replace('/', "\\")
    } else {
        s
    }
}

/// Secundele fiecărei note, netrunchiate (ceasul OS-ului); raportul le rotunjește la 0,1 ca Python.
#[derive(Debug, Clone, Copy, Default)]
pub struct Secunde {
    pub n1: f64,
    pub n2: f64,
    pub n3: f64,
    pub n4: f64,
    pub n5: f64,
    pub total: f64,
}

/// Tot ce intră în raport, în afară de note.
#[derive(Debug, Clone, Default)]
pub struct Antet {
    /// Numele modelului (`nume`: numărul experimentului sau dosarul fișierului `.pt`).
    pub model: String,
    pub fisier_model: String,
    pub sha256_model_inainte: String,
    pub sha256_model_dupa: String,
    pub dispozitiv: String,
    pub manifest_sha256: String,
    /// `cale_douazeci(...)`.
    pub douazeci: String,
}

fn perechi_text(v: &[(String, String)]) -> Js {
    Js::Obiect(v.iter().map(|(k, x)| (k.clone(), Js::text(x))).collect())
}

fn js_n1(n: &NotaN1) -> Js {
    obiect([
        ("conv_bpb", Js::Float(n.conv_bpb)),
        ("octeti", Js::int(n.octeti)),
        ("inregistrari", Js::int(n.inregistrari)),
        (
            "pe_fel",
            Js::Obiect(
                n.pe_fel
                    .iter()
                    .map(|(f, b, o)| (f.clone(), obiect([("conv_bpb", Js::Float(*b)), ("octeti", Js::int(*o))])))
                    .collect(),
            ),
        ),
    ])
}

fn js_n2(n: &NotaChat) -> Js {
    obiect([
        ("a", Js::int(n.a)),
        ("b", Js::int(n.b)),
        ("total", Js::int(n.total)),
        ("total_din", Js::int(n.total_din)),
        ("pe_categorie", perechi_text(&n.pe_categorie)),
    ])
}

fn js_n3(n: &NotaCalcule) -> Js {
    obiect([
        ("total", Js::int(n.total)),
        ("total_din", Js::int(n.total_din)),
        ("pe_operatie", perechi_text(&n.pe_operatie)),
        ("pe_formulare", perechi_text(&n.pe_formulare)),
        ("nu_scrie_in_text", Js::int(n.nu_scrie_in_text)),
        ("fara_niciun_numar", Js::int(n.fara_niciun_numar)),
    ])
}

fn js_n4(n: &NotaFormulari) -> Js {
    obiect([
        ("total", Js::int(n.total)),
        ("total_din", Js::int(n.total_din)),
        ("procent", Js::Float(n.procent())),
        ("calcule", Js::int(n.calcule)),
        ("calcule_din", Js::int(n.calcule_din)),
        ("sociale", Js::int(n.sociale)),
        ("sociale_din", Js::int(n.sociale_din)),
        ("pe_categorie", perechi_text(&n.pe_categorie)),
        ("nu_scrie_in_text", Js::int(n.nu_scrie_in_text)),
    ])
}

fn js_procente(p: &Procente) -> Js {
    obiect([
        ("n", Js::int(p.n)),
        ("corect", Js::Float(p.corect)),
        ("in_tema", Js::Float(p.in_tema)),
        ("limba_curata", Js::Float(p.limba_curata)),
        ("limba_curata_min2", Js::Float(p.limba_curata_min2)),
        ("R1", Js::Float(p.r1)),
    ])
}

fn js_n5(n: &NotaR1) -> Js {
    obiect([
        ("toate", js_procente(&n.toate)),
        ("instructiuni", js_procente(&n.instructiuni)),
        ("vechi", js_procente(&n.vechi)),
        ("pe_fel", Js::Obiect(n.pe_fel.iter().map(|(f, p)| (f.clone(), js_procente(p))).collect())),
        ("scor_R1", Js::Float(n.scor_r1)),
    ])
}

fn js_rezultate(r: &[Rezultat]) -> Js {
    Js::Lista(
        r.iter()
            .map(|x| {
                obiect([
                    ("examen", Js::text(&x.examen)),
                    ("id", Js::text(&x.id)),
                    ("intrebare", Js::text(&x.intrebare)),
                    ("raspuns", Js::text(&x.raspuns)),
                    ("corect", x.corect.map_or(Js::Nul, Js::Bool)),
                ])
            })
            .collect(),
    )
}

/// Notele și rezultatele, cum le-a calculat crate-ul.
pub struct Note<'a> {
    pub n1: &'a NotaN1,
    pub n2: &'a NotaChat,
    pub n3: &'a NotaCalcule,
    pub n4: &'a NotaFormulari,
    pub n5: &'a NotaR1,
    pub rezultate_n2: &'a [Rezultat],
    pub rezultate_n3: &'a [Rezultat],
    pub rezultate_n4: &'a [Rezultat],
}

/// Raportul ca valoare JSON (cheile în ordinea lui `rez` din `examen_ec1.noteaza`).
pub fn raport(antet: &Antet, note: &Note, secunde: &Secunde) -> Js {
    let s = |x: f64| Js::Float(round_py(x, 1));
    obiect([
        ("model", Js::text(&antet.model)),
        ("fisier_model", Js::text(&antet.fisier_model)),
        ("sha256_model_inainte", Js::text(&antet.sha256_model_inainte)),
        ("sha256_model_dupa", Js::text(&antet.sha256_model_dupa)),
        ("dispozitiv", Js::text(&antet.dispozitiv)),
        ("manifest_sha256", Js::text(&antet.manifest_sha256)),
        ("N1", js_n1(note.n1)),
        ("N2", js_n2(note.n2)),
        ("N3", js_n3(note.n3)),
        ("N4", js_n4(note.n4)),
        ("N5", js_n5(note.n5)),
        (
            "secunde",
            obiect([
                ("N1", s(secunde.n1)),
                ("N2", s(secunde.n2)),
                ("N3", s(secunde.n3)),
                ("N4", s(secunde.n4)),
                ("N5", s(secunde.n5)),
                ("total", s(secunde.total)),
            ]),
        ),
        ("douazeci", Js::text(&antet.douazeci)),
        (
            "raspunsuri",
            obiect([
                ("N2", js_rezultate(note.rezultate_n2)),
                ("N3", js_rezultate(note.rezultate_n3)),
                ("N4", js_rezultate(note.rezultate_n4)),
                (
                    "N5",
                    Js::Lista(
                        note.n5
                            .note
                            .iter()
                            .map(|x| {
                                obiect([
                                    ("id", Js::text(&x.id)),
                                    ("raspuns", Js::text(&x.raspuns_model)),
                                    ("corect", Js::Bool(x.corect)),
                                    ("in_tema", Js::Bool(x.in_tema)),
                                    ("limba_curata", Js::Bool(x.limba_curata)),
                                ])
                            })
                            .collect(),
                    ),
                ),
            ]),
        ),
    ])
}

/// Textul raportului, exact ca Python (de scris ca octeți UTF-8, fără nimic adăugat).
pub fn raport_json(antet: &Antet, note: &Note, secunde: &Secunde) -> String {
    dumps(&raport(antet, note, secunde), 1)
}
