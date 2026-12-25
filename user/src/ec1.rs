//! `kronos --model <m.kgr> --note-ec1 <dosar>`: Kronos's conversation exam EC-1 (notes N1-N5) in the OS, on the processor.
//!
//! The rules of the notes are in the crate `note_ec1` (user/note_ec1, only linked here); this file gives it the engine
//! (`kgr.rs`, `bpe.rs`) and the files, in the order of Kronos's tool `unelte/examen_ec1.py noteaza`: the sums of the
//! manifest, N1, N2, N3, N4, N5, the 20 answers, the sums again, the report. `<dosar>` holds the files under the same
//! paths as in Kronos's project (`MANIFEST.json` names them), plus the word list of N5, which the manifest does not name.
//!
//! The exam's questions, keys and answers are never printed: the program's lines may end up in public reports. They
//! are only in the two files written under `<dosar>` (or `--iesire`), and until the report is there as token ids in the
//! journal next to it, with which a run that was cut goes on (`ec1_reluare.rs`).

use alloc::{collections::BTreeMap, string::String, vec::Vec};
use note_ec1::{Antet, Cunoscute, Eroare, Examen, Fel, Note, Rezultat, SIMBOLURI_R1, Secunde};

use super::ec1_date::{self as date, Listed};
use super::ec1_reluare::{Asked, Journal};
use super::{ExamCount, Model, Tokenizer, exam_positions, hex, kgr, now_ms, read_all, read_prefix_sha};
use cyber_user::println;

const DIR: &str = "docs/conversatie/ec1";
const MANIFEST: &str = "docs/conversatie/ec1/MANIFEST.json";
const SET: &str = "docs/conversatie/ec1/conv_tinut_deoparte.jsonl";
const CHAT: &str = "docs/conversatie/examen_chat.json";
const SUMS: &str = "docs/conversatie/examen_calcule.json";
const PHRASINGS: &str = "docs/conversatie/examen_formulari.json";
const HIDDEN: &str = "lucru/romana_raspunsuri/ascuns.jsonl";
const TOKENIZER: &str = "date/ws/bpe_16384.json";
/// N5 also reads these two, which `MANIFEST.json` does not name (Kronos, `docs/conversatie/ec1/N5_fisiere_sha256.md`): the
/// list has the sum published there (another one only with `cuvinte_ro.txt.sha256` next to it, for tests); the file of
/// exceptions never existed when Kronos's notes were made, so with it N5 would not be comparable: refused.
const WORDS: &str = "date/conversatie/cuvinte_ro.txt";
const WORDS_SHA256: &str = "9527ff0ce1091d62f90411a3ca5cedd3283a135410e1993d5fc26a3ab922c453";
const EXCEPTIONS: &str = "date/conversatie/exceptii_ortografie.txt";

/// Why the notes stopped, with the program's exit code.
type R<T> = Result<T, (i64, String)>;

fn unread(e: String) -> (i64, String) {
    (4, e)
}

fn rule(e: Eroare) -> (i64, String) {
    (1, alloc::format!("{:?}", e))
}

/// The engine behind the interface of `note_ec1`.
struct Engine<'a, 'b> {
    m: &'a mut Model<'b>,
    tok: &'a Tokenizer,
    /// The ids whose keys and values the engine's cache holds now.
    seen: Vec<u32>,
    /// Every token from an empty cache, exactly as Kronos's tool does (`--examen-verifica`; slow).
    from_zero: bool,
    /// The results of a run that was cut, then this one's.
    journal: Journal,
    /// The first error of the engine (the interface has no way to return one); checked after every note.
    error: Option<String>,
}

impl Engine<'_, '_> {
    fn forget(&mut self) {
        self.m.reset();
        self.seen.clear();
    }

    fn check(&mut self) -> R<()> {
        self.error.take().map_or(Ok(()), |e| Err((1, e)))
    }
}

impl note_ec1::Model for Engine<'_, '_> {
    fn codifica(&self, text: &str) -> Vec<u32> {
        self.tok.encode(text)
    }

    fn decodeaza(&self, ids: &[u32]) -> String {
        self.tok.decode(ids)
    }

    fn context(&self) -> usize {
        self.m.cfg.context
    }

    /// The window usually is the last one plus a token: then only that token runs. A window that slid (longer than the
    /// context) has other positions, so it starts from an empty cache.
    fn urmatorul(&mut self, window: &[u32]) -> u32 {
        if let Some(id) = self.journal.known(Asked::Next, window) {
            return id as u32;
        }
        if self.from_zero || window.len() <= self.seen.len() || !window.starts_with(&self.seen) {
            self.forget();
        }
        let new = &window[self.seen.len()..];
        match self.m.forward(new, false) {
            Ok(logits) => {
                self.seen.extend_from_slice(new);
                let id = kgr::argmax(&logits);
                self.journal.add(Asked::Next, window, id as u64, now_ms());
                id
            }
            Err(e) => {
                self.error.get_or_insert(e);
                self.forget();
                0
            }
        }
    }

    fn nati(&mut self, window: &[u32], n: usize) -> f64 {
        if let Some(nats) = self.journal.known(Asked::Nats(n), window) {
            return f64::from_bits(nats);
        }
        self.forget();
        let vocab = self.m.cfg.vocab;
        let (seen, targets) = (&window[..window.len() - 1], &window[1..]);
        let first = targets.len() - n;
        let tok = self.tok;
        let mut c = ExamCount { nats: 0.0, correct: 0, counted: 0, bytes_hit: 0, bytes_counted: 0 };
        let done = self.m.forward_rows(seen, &mut |at, l| {
            let end = at + l.len() / vocab;
            let from = first.max(at);
            if from < end {
                exam_positions(&l[(from - at) * vocab..], vocab, &targets[from..end], tok, &mut c, None);
            }
        });
        match done {
            Ok(_) => self.journal.add(Asked::Nats(n), window, c.nats.to_bits(), now_ms()),
            Err(e) => {
                self.error.get_or_insert(e);
            }
        }
        self.m.reset();
        c.nats
    }
}

/// A whole text file.
fn text(path: &str) -> R<&'static str> {
    core::str::from_utf8(read_all(path).map_err(unread)?).map_err(|_| (4, alloc::format!("{} nu e text UTF-8", path)))
}

/// `verifica_manifest`: every file of the manifest is there with its sum; all the wrong ones are named.
fn check_sums(dir: &str, files: &[Listed]) -> R<()> {
    let mut wrong = Vec::new();
    for f in files {
        let path = alloc::format!("{}/{}", dir, f.path);
        if cyber_user::stat(&path) < 0 {
            wrong.push(alloc::format!("{}: lipseste", f.path));
        } else if hex(&read_prefix_sha(&path, 0).map_err(unread)?.1) != f.sha256 {
            wrong.push(alloc::format!("{}: suma nu se potriveste cu manifestul", f.path));
        }
    }
    if wrong.is_empty() { Ok(()) } else { Err((3, wrong.join("; "))) }
}

/// The word list of N5 and its sum, checked, and no file of exceptions.
fn words(dir: &str) -> R<(&'static str, String)> {
    if cyber_user::stat(&alloc::format!("{}/{}", dir, EXCEPTIONS)) >= 0 {
        return Err((3, alloc::format!("{} exista: notele N5 ale lui Kronos sunt fara el, deci N5 n-ar fi comparabil", EXCEPTIONS)));
    }
    let path = alloc::format!("{}/{}", dir, WORDS);
    let own = alloc::format!("{}.sha256", path);
    let (want, whose) = if cyber_user::stat(&own) >= 0 {
        (text(&own)?.split_whitespace().next().unwrap_or("").to_ascii_lowercase(), "din fisierul .sha256 de langa ea, NU cea publicata de Kronos")
    } else {
        (String::from(WORDS_SHA256), "cea publicata de Kronos")
    };
    let sum = hex(&read_prefix_sha(&path, 0).map_err(unread)?.1);
    if sum != want {
        return Err((3, alloc::format!("{}: SHA-256 {}, astept {} ({})", WORDS, sum, want, whose)));
    }
    println!("kronos: EC-1: lista de cuvinte N5: SHA-256 {} = suma asteptata ({})", sum, whose);
    Ok((text(&path)?, sum))
}

/// Writes a file that does not exist yet; one written only in part is removed.
fn write_new(path: &str, data: &[u8]) -> R<()> {
    let fail = |e: i64| (4, alloc::format!("{}: {}", path, cyber_user::error_text(e)));
    let r = cyber_user::create(path, false);
    if r < 0 {
        return Err(fail(r));
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(fail(fd));
    }
    let mut bad = None;
    for part in data.chunks(64 * 1024) {
        let w = cyber_user::write(fd as u64, part);
        if w != part.len() as i64 {
            bad = Some(if w < 0 { fail(w) } else { (4, alloc::format!("{}: scriere incompleta (discul e plin?)", path)) });
            break;
        }
    }
    cyber_user::close(fd);
    if let Some(e) = bad {
        cyber_user::remove(path);
        return Err(e);
    }
    let s = cyber_user::sync(path);
    if s < 0 { Err(fail(s)) } else { Ok(()) }
}

/// The same for a file that others read: it gets its name only when it is whole. A `.part` is what a cut run left.
fn write_whole(path: &str, data: &[u8]) -> R<()> {
    let part = alloc::format!("{}.part", path);
    if cyber_user::stat(&part) >= 0 {
        cyber_user::remove(&part);
    }
    write_new(&part, data)?;
    let named = cyber_user::rename(&part, path);
    if named < 0 {
        return Err((4, alloc::format!("{}: {}; fisierul intreg e {}", path, cyber_user::error_text(named), part)));
    }
    let synced = cyber_user::sync(path);
    if synced < 0 { Err((4, alloc::format!("{}: {}", path, cyber_user::error_text(synced)))) } else { Ok(()) }
}

/// Whether the tokenizer inside the model says the same as the exam's file (the texts of the two may be laid out differently).
fn same_tokenizer(inside: &str, file: &str) -> bool {
    match (cyber_json::parse(inside), cyber_json::parse(file)) {
        (Ok(a), Ok(b)) => ["versiune", "reguli", "imbinari", "speciale"].iter().all(|k| a.get(k) == b.get(k)),
        _ => false,
    }
}

/// How far a long note is (the real ones take minutes on the processor).
fn progress(note: &str, done: usize, of: usize, t0: u64) {
    if done % 100 == 0 && done < of {
        println!("kronos: EC-1: {}: {} din {}, {} s", note, done, of, (now_ms() - t0) / 1000);
    }
}

/// N2-N4: the cut answer to every question of an exam.
fn answers(e: &mut Engine, note: &str, ex: &Examen) -> R<BTreeMap<String, String>> {
    let t0 = now_ms();
    let mut out = BTreeMap::new();
    for (i, p) in ex.perechi.iter().enumerate() {
        out.insert(p.id.clone(), note_ec1::raspunde(e, &p.intrebare));
        e.check()?;
        progress(note, i + 1, ex.perechi.len(), t0);
    }
    Ok(out)
}

/// The notes of the model `m` (file `path`, its sum `sum`) on the files under `dir`; returns the exit code.
pub fn run(m: &mut Model, tok: &Tokenizer, path: &str, sum: &str, dir: &str, report: Option<&str>, from_zero: bool) -> i64 {
    match notes(m, tok, path, sum, dir.trim_end_matches('/'), report, from_zero) {
        Ok(()) => 0,
        Err((code, why)) => {
            println!("kronos: EC-1: REFUZAT: {}", why);
            code
        }
    }
}

fn notes(m: &mut Model, tok: &Tokenizer, path: &str, sum: &str, dir: &str, report: Option<&str>, from_zero: bool) -> R<()> {
    let start = now_ms();
    let file = path.rsplit('/').next().unwrap_or(path);
    let name = file.strip_suffix(".kgr").unwrap_or(file);
    let report = report.map_or_else(|| alloc::format!("{}/{}/note_{}.json", dir, DIR, name), String::from);
    // An empty report is only the left-over of the place test below, cut before its `remove`: not a run.
    if cyber_user::stat(&report) == 0 {
        cyber_user::remove(&report);
        println!("kronos: EC-1: {} era gol (proba locului, taiata): sters", report);
    }
    // R20-2: a run cut after the report got its name leaves its journal, one of another engine (R20-1) stays too: the
    // line names them.
    if cyber_user::stat(&report) >= 0 {
        return Err((2, alloc::format!("{0} exista deja: EC-1 nu se ruleaza a doua oara pe acelasi fisier; {0}.*.partial, daca au ramas langa el, sunt ale unor rulari oprite: nu mai folosesc, se pot sterge", report)));
    }
    // Everything that can refuse does so now, before the long part: the sums, the texts, a place that can be written.
    let manifest = text(&alloc::format!("{}/{}", dir, MANIFEST))?;
    let manifest_sum = hex(&read_prefix_sha(&alloc::format!("{}/{}", dir, MANIFEST), 0).map_err(unread)?.1);
    let listed = date::manifest(MANIFEST, manifest).map_err(unread)?;
    if let Some(p) = [SET, CHAT, SUMS, PHRASINGS, HIDDEN, TOKENIZER].iter().find(|p| !listed.iter().any(|f| f.path == **p)) {
        return Err((3, alloc::format!("{} nu e in {}", p, MANIFEST)));
    }
    check_sums(dir, &listed)?;
    println!("kronos: EC-1: {} fisiere = sumele din MANIFEST.json (SHA-256 {})", listed.len(), manifest_sum);
    let (list, list_sum) = words(dir)?;
    let read = |p: &str| text(&alloc::format!("{}/{}", dir, p));
    let set = date::records(SET, read(SET)?).map_err(unread)?;
    let exams = [
        ("N2", Fel::Chat, "examen_chat.json", date::exam(CHAT, read(CHAT)?).map_err(unread)?),
        ("N3", Fel::Calcule, "examen_calcule.json", date::exam(SUMS, read(SUMS)?).map_err(unread)?),
        ("N4", Fel::Formulari, "examen_formulari.json", date::exam(PHRASINGS, read(PHRASINGS)?).map_err(unread)?),
    ];
    let hidden = date::hidden(HIDDEN, read(HIDDEN)?).map_err(unread)?;
    println!(
        "kronos: EC-1: tokenizerul din model {} cel al examenului ({})",
        if same_tokenizer(m.tokenizer, read(TOKENIZER)?) { "=" } else { "NU e" },
        TOKENIZER
    );
    write_new(&report, b"")?;
    cyber_user::remove(&report);
    // A `.part` without a report is what a cut run left of it (`write_whole`).
    let part = alloc::format!("{}.part", report);
    if cyber_user::stat(&part) >= 0 {
        cyber_user::remove(&part);
    }

    // R20-1 (e25-revizie-os): the engine too (our sources and the pinned crates, `build.rs`): a journal of another OS is not resumed.
    let of = [sum, manifest_sum.as_str(), list_sum.as_str(), if from_zero { "de la gol" } else { "cu cache" }, concat!("motor ", env!("CYBER_USER_SRC_FNV"))];
    let journal = Journal::open(&report, &of, now_ms());
    let mut e = Engine { m, tok, seen: Vec::new(), from_zero, journal, error: None };
    let seconds = |t: u64| (now_ms() - t) as f64 / 1000.0;
    let mut took = Secunde::default();

    let t = now_ms();
    let n1 = note_ec1::conv_bpb(&mut e, &set).map_err(rule)?;
    e.check()?;
    e.journal.flush(now_ms());
    took.n1 = seconds(t);
    println!(
        "kronos: EC-1: N1 conv_bpb {:.6} ({} octeti, {} inregistrari, {:.1} s; mai mic = mai bine)",
        n1.conv_bpb, n1.octeti, n1.inregistrari, took.n1
    );
    for (kind, bpb, bytes) in &n1.pe_fel {
        println!("kronos: EC-1: N1 {}: {:.6} ({} octeti)", kind, bpb, bytes);
    }

    let mut given = Vec::new();
    let mut results: Vec<Vec<Rezultat>> = Vec::new();
    for (note, kind, file, ex) in &exams {
        let t = now_ms();
        let a = answers(&mut e, note, ex)?;
        e.journal.flush(now_ms());
        results.push(note_ec1::rezultate(*kind, file, ex, |id| a.get(id).map(String::as_str)).map_err(rule)?);
        given.push(a);
        let s = seconds(t);
        match kind {
            Fel::Chat => took.n2 = s,
            Fel::Calcule => took.n3 = s,
            Fel::Formulari => took.n4 = s,
        }
        // The questions without a note (`corect` = none, part `c` of N2) are not counted.
        let marked = || results[results.len() - 1].iter().filter_map(|r| r.corect);
        println!("kronos: EC-1: {} {}/{} ({:.1} s)", note, marked().filter(|&c| c).count(), marked().count(), s);
    }
    let answer = |i: usize| { let a = &given[i]; move |id: &str| a.get(id).map(String::as_str) };
    let n2 = note_ec1::noteaza_chat(&exams[0].3, answer(0)).map_err(rule)?;
    let n3 = note_ec1::noteaza_calcule(&exams[1].3, answer(1)).map_err(rule)?;
    let n4 = note_ec1::noteaza_formulari(&exams[2].3, answer(2)).map_err(rule)?;

    let t = now_ms();
    let mut said = Vec::with_capacity(hidden.len());
    for (i, p) in hidden.iter().enumerate() {
        said.push(note_ec1::completeaza_rand(&mut e, &p.prompt, SIMBOLURI_R1));
        e.check()?;
        progress("N5", i + 1, hidden.len(), t);
    }
    e.journal.flush(now_ms());
    let known = Cunoscute::din_lista(&date::relevant_rows(list, &said).map_err(unread)?).map_err(rule)?;
    let by_id: BTreeMap<&str, &str> = hidden.iter().zip(&said).map(|(p, s)| (p.id.as_str(), s.as_str())).collect();
    let n5 = note_ec1::noteaza_r1(&hidden, |id| by_id.get(id).copied(), &known, &Default::default()).map_err(rule)?;
    took.n5 = seconds(t);
    println!(
        "kronos: EC-1: N5 R1 {:.2} (corect {:.2}, in tema {:.2}, limba curata {:.2}; {} raspunsuri, {:.1} s)",
        n5.scor_r1, n5.toate.corect, n5.toate.in_tema, n5.toate.limba_curata, n5.toate.n, took.n5
    );

    // The line first: it stays in the log even if a file below cannot be written.
    println!(
        "kronos: NOTE EC-1: N1 {:.6}; N2 {}/{}; N3 {}/{}; N4 {}/{}; N5 {:.2}",
        n1.conv_bpb, n2.total, n2.total_din, n3.total, n3.total_din, n4.total, n4.total_din, n5.scor_r1
    );
    let twenty = note_ec1::cale_douazeci(name, false);
    let twenty_path = alloc::format!("{}/{}", dir, twenty);
    let chosen = note_ec1::alege_20(&results[0], &results[2]).ok_or((1, String::from("sub 20 de raspunsuri la N2 + N4")))?;
    // The checks first: a run that fails them leaves no file of the 20 behind for the next run's report to name.
    check_sums(dir, &listed)?;
    let after = hex(&read_prefix_sha(path, 0).map_err(unread)?.1);
    if after != sum {
        return Err((3, alloc::format!("{}: suma modelului s-a schimbat in timpul notarii", path)));
    }
    let table = note_ec1::tabel_20(name, &chosen);
    // R21-1 (e25-revizie-os): an empty file of the 20 is what a rename cut right after its new entry left (fat32 writes the
    // name first, the size after; the whole file is still the `.part`): it is written again.
    if cyber_user::stat(&twenty_path) == 0 {
        cyber_user::remove(&twenty_path);
    }
    let twenty = if cyber_user::stat(&twenty_path) < 0 {
        write_whole(&twenty_path, table.as_bytes())?;
        println!("kronos: EC-1: cele 20 de raspunsuri: {}", twenty_path);
        twenty
    } else if read_all(&twenty_path).map_err(unread)? == table.as_bytes() {
        println!("kronos: EC-1: {} exista deja: nu scriu peste el (aceleasi 20 de raspunsuri)", twenty_path);
        twenty
    } else {
        // Another run's 20: kept, and this report does not claim them (its own answers are all in the report).
        println!("kronos: EC-1: {} exista deja: nu scriu peste el; are ALTE raspunsuri decat rularea aceasta, raportul nu il numeste", twenty_path);
        String::new()
    };
    took.total = seconds(start);
    let head = Antet {
        model: name.into(),
        fisier_model: path.into(),
        sha256_model_inainte: sum.into(),
        sha256_model_dupa: after,
        dispozitiv: match e.journal.resumed() {
            0 => "cpu, Cyber Universe OS".into(),
            n => alloc::format!("cpu, Cyber Universe OS; reluata: {} rezultate ale motorului din rularea oprita, secundele sunt doar ale celei din urma", n),
        },
        manifest_sha256: manifest_sum,
        douazeci: twenty,
    };
    let all = Note { n1: &n1, n2: &n2, n3: &n3, n4: &n4, n5: &n5, rezultate_n2: &results[0], rezultate_n3: &results[1], rezultate_n4: &results[2] };
    write_whole(&report, note_ec1::raport_json(&head, &all, &took).as_bytes())?;
    println!("kronos: EC-1: raportul: {} ({:.1} s in total)", report, took.total);
    e.journal.remove();
    Ok(())
}
