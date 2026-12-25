//! Textul dat modelului și tăierea răspunsului (REGULI-NOTARE §1–§3).

use crate::unicode::e_spatiu;
use alloc::format;
use alloc::string::String;

/// `str.strip()` din Python: fără caracterele `isspace()` de la margini.
pub fn strip(s: &str) -> &str {
    s.trim_matches(e_spatiu)
}

/// `str.lstrip()` din Python.
pub fn lstrip(s: &str) -> &str {
    s.trim_start_matches(e_spatiu)
}

/// `intrebarea(text, context)`: „Text: …⏎Întrebare: …⏎Răspuns:” (fără „Text:” când contextul e gol).
pub fn intrebarea(text: &str, context: &str) -> String {
    let c = strip(context);
    let inainte = if c.is_empty() { String::new() } else { format!("Text: {}\n", c) };
    format!("{}Întrebare: {}\nRăspuns:", inainte, strip(text))
}

/// `taie` din `examen_chat` / `examen_formulari`: înainte de `<|endoftext|>`, fără spații, primul rând, fără spații.
pub fn taie(text: &str) -> &str {
    let inainte = text.split("<|endoftext|>").next().unwrap_or("");
    let s = strip(inainte);
    strip(s.split('\n').next().unwrap_or(""))
}

/// `gata_randul`: primul rând e complet (după el, simbolurile noi nu mai schimbă răspunsul tăiat).
pub fn gata_randul(text: &str) -> bool {
    text.contains("<|endoftext|>") || lstrip(text).contains('\n')
}

/// „nu scrie” în `raspuns.lower()`. Doar A–Z pot deveni prin `lower()` literele lui „nu scrie” („İ” dă „i” urmat de un
/// semn combinant, deci nu poate face „ie”), așa că e de ajuns coborârea ASCII.
pub fn are_nu_scrie(raspuns: &str) -> bool {
    let mic: String = raspuns.chars().map(|c| c.to_ascii_lowercase()).collect();
    mic.contains("nu scrie")
}
