//! P6-TUF-65 (coada #63 of the TUF lab): the parts of "rezuma documentul" that need no model, shared with native tests.
//! - the sentences of a text (split at `.`, `!`, `?` followed by a space or a line end, and at empty lines);
//! - the key sentences: each word that is not a common one (a short Romanian + English list, letters folded without
//!   diacritics) counts as often as it appears in the whole text; a sentence's score is the sum over its words divided
//!   by the square root of its length (long sentences do not win by length alone), the first sentence gets a small
//!   bonus; the best ones are given back in the text's order (H. P. Luhn's frequency idea, 1958, as a description);
//! - the prompt for Kronos: the start of the text, then a line asking for the summary.
//! Included with `#[path]` by `kronos`. Our own code.

use alloc::string::String;
use alloc::vec::Vec;

/// Words too common to tell what a text is about (folded: no diacritics, lower case).
const COMMON: &[&str] = &[
    "acest", "aceasta", "aceste", "acesta", "acestea", "acolo", "acum", "adica", "aici", "ale", "alt", "alta", "alte",
    "altfel", "asa", "asta", "atat", "atunci", "avea", "avem", "aveti", "bine", "care", "cand", "catre", "cea", "cei",
    "cele", "celor", "ceva", "chiar", "cine", "cum", "dar", "daca", "deci", "decat", "deja", "despre", "din", "dintre",
    "doar", "este", "esti", "fara", "fie", "fiecare", "fost", "foarte", "fi", "intr", "intre", "inca", "isi", "lor",
    "mai", "mult", "multe", "multi", "noi", "nostru", "noastra", "nici", "pentru", "poate", "pot", "prin", "sau",
    "sunt", "suntem", "spre", "sub", "tot", "toate", "toti", "unde", "unei", "unui", "unor", "voi", "vor", "este",
    "the", "and", "for", "that", "this", "with", "from", "are", "was", "were", "have", "has", "had", "not", "but",
    "which", "their", "there", "they", "them", "then", "than", "into", "also", "been", "will", "would", "can", "could",
    "about", "more", "most", "some", "such", "these", "those", "what", "when", "where", "who", "your", "you",
];

/// A letter without diacritics, in lower case (other characters unchanged).
pub fn fold(c: char) -> char {
    match c {
        'ă' | 'â' | 'Ă' | 'Â' | 'á' | 'à' | 'ä' | 'Á' | 'À' | 'Ä' => 'a',
        'î' | 'Î' | 'í' | 'Í' => 'i',
        'ș' | 'ş' | 'Ș' | 'Ş' => 's',
        'ț' | 'ţ' | 'Ț' | 'Ţ' => 't',
        'é' | 'è' | 'ë' | 'É' | 'È' => 'e',
        'ó' | 'ö' | 'Ó' | 'Ö' => 'o',
        'ú' | 'ü' | 'Ú' | 'Ü' => 'u',
        _ => c.to_ascii_lowercase(),
    }
}

/// The words of a text that count: letters only, folded, at least 3 letters, not common.
pub fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars().chain(core::iter::once(' ')) {
        let f = fold(c);
        if f.is_ascii_alphabetic() {
            cur.push(f);
        } else if !cur.is_empty() {
            if cur.len() >= 3 && !COMMON.contains(&cur.as_str()) {
                out.push(core::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    out
}

/// How many words (anything between spaces) the text has.
pub fn word_count(s: &str) -> usize {
    s.split_whitespace().count()
}

/// The sentences, in order, each on one line (inner line ends become spaces); titles and pieces shorter than 4 words
/// (page numbers, lone words) are left out.
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        let s = cur.split_whitespace().collect::<Vec<_>>().join(" ");
        if word_count(&s) >= 4 {
            out.push(s);
        }
        cur.clear();
    };
    for para in text.split("\n\n") {
        let lines: Vec<&str> = para.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        let one_line = lines.len() == 1;
        for (n, line) in lines.iter().enumerate() {
            // A title: a short line without end punctuation that starts a sentence and stands alone or above more lines.
            let titled = !line.ends_with(['.', '!', '?', ':', ',', ';']) && word_count(line) <= 8;
            if cur.trim().is_empty() && titled && (one_line || n + 1 < lines.len()) {
                continue;
            }
            let chars: Vec<char> = line.chars().collect();
            for (i, &c) in chars.iter().enumerate() {
                cur.push(if c == '\t' { ' ' } else { c });
                let end = matches!(c, '.' | '!' | '?') && chars.get(i + 1).is_none_or(|n| n.is_whitespace());
                if end {
                    flush(&mut cur, &mut out);
                }
            }
            cur.push(' ');
        }
        flush(&mut cur, &mut out);
    }
    out
}

/// Up to `k` key sentences, in the text's order.
pub fn key_sentences(text: &str, k: usize) -> Vec<String> {
    let all = sentences(text);
    if all.len() <= k {
        return all;
    }
    // The counts of every word in the whole text (a sorted list: few thousand words at most for our documents).
    let mut counts: Vec<(String, u32)> = Vec::new();
    for w in words(text) {
        match counts.binary_search_by(|(x, _)| x.as_str().cmp(&w)) {
            Ok(i) => counts[i].1 += 1,
            Err(i) => counts.insert(i, (w, 1)),
        }
    }
    let count = |w: &str| counts.binary_search_by(|(x, _)| x.as_str().cmp(w)).map(|i| counts[i].1).unwrap_or(0);
    let mut scored: Vec<(u64, usize)> = all
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let ws = words(s);
            // Only words seen at least twice tell what the text is about.
            let sum: u32 = ws.iter().map(|w| count(w)).filter(|&c| c >= 2).sum();
            let len = word_count(s).max(1) as f64;
            let mut score = sum as f64 / sqrt(len);
            if i == 0 {
                score *= 1.25;
            }
            ((score * 1000.0) as u64, i)
        })
        .collect();
    // Best first; equal scores: the earlier sentence.
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut pick: Vec<usize> = scored.iter().take(k).map(|&(_, i)| i).collect();
    pick.sort_unstable();
    pick.into_iter().map(|i| all[i].clone()).collect()
}

/// How many key sentences for a text of `n` sentences: 3 for short texts, up to 6.
pub fn how_many(n: usize) -> usize {
    (3 + n / 25).min(6)
}

/// Newton's square root (no floating point library in `no_std`).
fn sqrt(x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut r = if x > 1.0 { x / 2.0 } else { 1.0 };
    for _ in 0..30 {
        r = 0.5 * (r + x / r);
    }
    r
}

/// The prompt's two parts around the text given to Kronos.
pub const PROMPT_HEAD: &str = "Textul:\n";
pub const PROMPT_TAIL: &str = "\n\nRezumatul textului de mai sus, pe scurt:\n";

/// The text cleaned for the model: lines joined into paragraphs, runs of spaces made one.
pub fn clean(text: &str) -> String {
    let mut out = String::new();
    for para in text.split("\n\n") {
        let p = para.split_whitespace().collect::<Vec<_>>().join(" ");
        if p.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&p);
    }
    out
}

/// The model's continuation made into the summary: up to the first empty line, at most 3 lines, trimmed.
pub fn trim_answer(s: &str) -> String {
    let s = s.trim_start();
    let first = s.split("\n\n").next().unwrap_or("");
    first.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).take(3).collect::<Vec<_>>().join(" ")
}
