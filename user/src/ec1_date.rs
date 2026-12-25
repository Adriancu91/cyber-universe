//! EC-1 in the OS (`src/ec1.rs`), the part without a model and without system calls: from Kronos's exam files (JSON and
//! JSON lines, read with `cyber_json`) to the structures of `note_ec1`, and the word list of note N5 cut to the rows
//! that can matter. Pure functions over text, so they are also tested on the host.

use alloc::{string::String, vec::Vec};
use cyber_json::Value;
use note_ec1::{Examen, InregistrareN1, Pereche, PerecheR1, n5};

pub type R<T> = Result<T, String>;

/// A file of the manifest: its path under the folder and the SHA-256 it must have.
pub struct Listed {
    pub path: String,
    pub sha256: String,
}

fn parse(name: &str, text: &str) -> R<Value> {
    cyber_json::parse(text).map_err(|e| alloc::format!("{}: JSON gresit ({:?} la octetul {})", name, e.kind, e.at))
}

/// The text of a key that must be there. Only the key and the place are named: the exam's texts never reach the screen.
fn need(v: &Value, key: &str, at: &str) -> R<String> {
    v.get(key).and_then(Value::as_str).map(String::from).ok_or_else(|| alloc::format!("{}: lipseste `{}`", at, key))
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(String::from)
}

fn texts(v: &Value) -> Option<Vec<String>> {
    v.as_array()?.iter().map(|x| x.as_str().map(String::from)).collect()
}

/// `MANIFEST.json`: the files and their sums, in the order of the file.
pub fn manifest(name: &str, json: &str) -> R<Vec<Listed>> {
    let v = parse(name, json)?;
    let Some(Value::Object(files)) = v.get("fisiere") else {
        return Err(alloc::format!("{}: lipseste `fisiere`", name));
    };
    files.iter().map(|(path, d)| Ok(Listed { path: path.clone(), sha256: need(d, "sha256", path)? })).collect()
}

/// `examen_chat.json` / `examen_calcule.json` / `examen_formulari.json` (N2, N3, N4).
pub fn exam(name: &str, json: &str) -> R<Examen> {
    let v = parse(name, json)?;
    let mut ex = Examen::default();
    if let Some(Value::Object(words)) = v.get("cuvinte_cheie") {
        for (k, list) in words {
            let list = texts(list).ok_or_else(|| alloc::format!("{}: cuvinte_cheie nu e o lista de texte", name))?;
            ex.cuvinte_cheie.insert(k.clone(), list);
        }
    }
    let pairs = v.get("perechi").and_then(Value::as_array).ok_or_else(|| alloc::format!("{}: lipseste `perechi`", name))?;
    for (i, p) in pairs.iter().enumerate() {
        let at = alloc::format!("{}, perechea {}", name, i + 1);
        let int = |k: &str| p.get(k).and_then(Value::as_i64);
        ex.perechi.push(Pereche {
            id: need(p, "id", &at)?,
            parte: text(p, "parte").unwrap_or_default(),
            categorie: text(p, "categorie").unwrap_or_default(),
            cheie: text(p, "cheie"),
            a: int("a"),
            b: int("b"),
            rezultat: int("rezultat"),
            operatie: text(p, "operatie").unwrap_or_default(),
            formulare: text(p, "formulare").unwrap_or_default(),
            intrebare: need(p, "intrebare", &at)?,
        });
    }
    Ok(ex)
}

/// The JSON values of a `.jsonl` file, one per line that is not blank (as `citeste_jsonl` in Kronos's tool).
fn lines<T>(name: &str, jsonl: &str, each: impl Fn(&Value, &str) -> R<T>) -> R<Vec<T>> {
    let mut out = Vec::new();
    for (i, line) in jsonl.split('\n').enumerate() {
        if !line.trim().is_empty() {
            let at = alloc::format!("{}, randul {}", name, i + 1);
            out.push(each(&parse(&at, line)?, &at)?);
        }
    }
    Ok(out)
}

/// `conv_tinut_deoparte.jsonl` (N1).
pub fn records(name: &str, jsonl: &str) -> R<Vec<InregistrareN1>> {
    lines(name, jsonl, |v, at| {
        Ok(InregistrareN1 { id: need(v, "id", at)?, fel: need(v, "fel", at)?, prompt: need(v, "prompt", at)?, raspuns: need(v, "raspuns", at)? })
    })
}

/// `ascuns.jsonl` (N5).
pub fn hidden(name: &str, jsonl: &str) -> R<Vec<PerecheR1>> {
    lines(name, jsonl, |v, at| {
        Ok(PerecheR1 {
            id: need(v, "id", at)?,
            fel: need(v, "fel", at)?,
            prompt: need(v, "prompt", at)?,
            raspuns: need(v, "raspuns", at)?,
            cheie: v.get("cheie").and_then(texts).ok_or_else(|| alloc::format!("{}: lipseste `cheie`", at))?,
            subiect: text(v, "subiect"),
            numar: v.get("numar").and_then(Value::as_i64),
        })
    })
}

/// A character without its Romanian diacritics, as `n5::Cunoscute` compares the words of the list.
fn plain(c: char) -> char {
    match c {
        'ă' | 'â' | 'Ă' | 'Â' => 'a',
        'î' | 'Î' => 'i',
        'ș' | 'Ș' => 's',
        'ț' | 'Ț' => 't',
        c => c,
    }
}

/// Longest start of a word compared in `relevant_rows`.
const KEY: usize = 64;

fn start(b: &[u8]) -> &[u8] {
    &b[..b.len().min(KEY)]
}

/// The rows of the word list (`cuvant<TAB>numar`) that can change note N5 for these answers.
///
/// The real list has 615 020 rows: as the crate's sorted sets it takes far more than this program's heap, while the
/// answers hold a few thousand words. `n5::Cunoscute` is only asked about words cut out of the answers (small letters),
/// and what it says about a word depends on that word's row and on the rows equal to it once the diacritics are off.
/// So a row is kept when its word without diacritics is found anywhere in the answers without diacritics: a few rows
/// too many, never one too few. Every row dropped here is still checked (a wrong number refuses the list, as in Kronos's tool).
pub fn relevant_rows(list: &str, answers: &[String]) -> R<String> {
    let mut all = String::new();
    for a in answers {
        all.extend(a.to_lowercase().chars().map(plain));
        all.push('\n');
    }
    let all = all.as_bytes();
    // Every place a word can start, in the order of the text that follows (its first KEY bytes).
    let mut places: Vec<u32> = (0..all.len() as u32).filter(|&i| all[i as usize] & 0xC0 != 0x80).collect();
    places.sort_unstable_by(|&a, &b| start(&all[a as usize..]).cmp(start(&all[b as usize..])));
    let mut out = String::new();
    let mut word = String::new();
    // `split('\n')` first: `splitlines` of the whole list would be a list of 615 020 slices.
    for row in list.split('\n').flat_map(n5::splitlines) {
        if note_ec1::strip(row).is_empty() {
            continue;
        }
        let (w, n) = row.split_once('\t').unwrap_or((row, ""));
        if !n.is_empty() && n5::int_py(n).is_none() {
            return Err("lista de cuvinte: un rand nu are un numar dupa TAB".into());
        }
        word.clear();
        word.extend(w.chars().map(plain));
        let key = start(word.as_bytes());
        let at = places.partition_point(|&i| start(&all[i as usize..]) < key);
        // A word longer than KEY is kept when its start is there.
        if places.get(at).is_some_and(|&i| all[i as usize..].starts_with(key)) {
            out.push_str(row);
            out.push('\n');
        }
    }
    Ok(out)
}
