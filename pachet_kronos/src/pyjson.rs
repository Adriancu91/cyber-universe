//! Scrierea textelor exact ca Python 3.12, cât trebuie pentru fișierele JSON ale pachetului:
//! - [`scrie`]: `json.dumps(x, ensure_ascii=False, indent=1)` (documentația Python, modulul `json`: separatorii
//!   `","` + rând nou și `": "` când e dat `indent`; textele scapă doar `"`, `\`, `\n`, `\r`, `\t`, `\b`, `\f` și celelalte
//!   semne de control sub U+0020 ca `\u00XX`, cu cifre mici);
//! - [`repr_f64`]: `repr(x)` pe un număr real (cel mai scurt șir care se citește înapoi la același număr; forma cu
//!   exponent când exponentul zecimal e sub −4 sau de la 16 în sus; `NaN` / `Infinity` în JSON);
//! - [`format_g`]: `format(x, "g")` (6 cifre semnificative, zerourile de la coadă tăiate).
//!
//! Regulile sunt cele din documentația Python 3.12 („Format Specification Mini-Language”, `float.__repr__`, `json`);
//! verificate în `tests/python.rs` pe valori scoase din Python 3.12 (`tests/aur/python.txt`, `proba/valori_python.py`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::json::Json;

/// Cifrele zecimale cele mai scurte ale lui |x| și exponentul: |x| = 0.d1d2…dn × 10^(exp+1), adică d1.d2…dn × 10^exp.
fn cifre_scurte(x: f64) -> (String, i32) {
    // `{:e}` din Rust dă cel mai scurt șir care se citește înapoi la același număr, ca `repr` din Python.
    // Lungimea o dă `{:e}` din Rust (cel mai scurt șir care se citește înapoi la x); dintre șirurile de acea lungime,
    // Python îl ia pe cel mai apropiat de x: rotunjirea exactă la atâtea cifre, dacă și ea se citește înapoi la x.
    let a = x.abs();
    let desparte = |s: &str| -> (String, i32) {
        let (m, e) = s.split_once('e').unwrap_or((s, "0"));
        (m.chars().filter(|c| *c != '.').collect(), e.parse().unwrap_or(0))
    };
    let scurt = format!("{:e}", a);
    let (d, e) = desparte(&scurt);
    let exact = format!("{:.*e}", d.len() - 1, a);
    if exact.parse::<f64>() == Ok(a) {
        desparte(&exact)
    } else {
        (d, e)
    }
}

/// `repr(x)` din Python pentru un număr real finit; la NaN / infinit, ce scrie `json.dumps`.
pub fn repr_f64(x: f64) -> String {
    if x.is_nan() {
        return String::from("NaN");
    }
    if x.is_infinite() {
        return String::from(if x > 0.0 { "Infinity" } else { "-Infinity" });
    }
    let semn = if x.is_sign_negative() { "-" } else { "" };
    if x == 0.0 {
        return format!("{}0.0", semn);
    }
    let (d, e) = cifre_scurte(x);
    let n = d.len() as i32;
    let corp = if (-4..16).contains(&e) {
        if e >= 0 {
            let int_len = (e + 1) as usize;
            if d.len() <= int_len {
                let mut s = d.clone();
                for _ in 0..(int_len - d.len()) {
                    s.push('0');
                }
                s.push_str(".0");
                s
            } else {
                format!("{}.{}", &d[..int_len], &d[int_len..])
            }
        } else {
            let mut s = String::from("0.");
            for _ in 0..(-e - 1) {
                s.push('0');
            }
            s.push_str(&d);
            s
        }
    } else {
        let m = if n > 1 { format!("{}.{}", &d[..1], &d[1..]) } else { d.clone() };
        format!("{}e{}{:02}", m, if e < 0 { '-' } else { '+' }, e.unsigned_abs())
    };
    format!("{}{}", semn, corp)
}

/// `format(x, "g")` din Python (precizia 6) pentru un număr real.
pub fn format_g(x: f64) -> String {
    if x.is_nan() {
        return String::from("nan");
    }
    if x.is_infinite() {
        return String::from(if x > 0.0 { "inf" } else { "-inf" });
    }
    let semn = if x.is_sign_negative() { "-" } else { "" };
    if x == 0.0 {
        return format!("{}0", semn);
    }
    const P: i32 = 6;
    // Exponentul după rotunjirea la P cifre (cum cere regula „g”).
    let s = format!("{:.*e}", (P - 1) as usize, x.abs());
    let (m, e) = s.split_once('e').unwrap();
    let e: i32 = e.parse().unwrap();
    let taie = |t: &str| -> String {
        if t.contains('.') {
            String::from(t.trim_end_matches('0').trim_end_matches('.'))
        } else {
            String::from(t)
        }
    };
    if -4 <= e && e < P {
        let f = format!("{:.*}", (P - 1 - e) as usize, x.abs());
        format!("{}{}", semn, taie(&f))
    } else {
        format!("{}{}e{}{:02}", semn, taie(m), if e < 0 { '-' } else { '+' }, e.unsigned_abs())
    }
}

/// Un text JSON ca `json.dumps(t, ensure_ascii=False)`.
pub fn text(t: &str, out: &mut String) {
    out.push('"');
    for c in t.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn indent(n: usize, out: &mut String) {
    out.push('\n');
    for _ in 0..n {
        out.push(' ');
    }
}

fn valoare(v: &Json, nivel: usize, pas: usize, out: &mut String) {
    match v {
        Json::Nul => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Int(i) => out.push_str(&format!("{}", i)),
        Json::Real(x) => out.push_str(&repr_f64(*x)),
        Json::Text(t) => text(t, out),
        Json::Lista(xs) => {
            if xs.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in xs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                indent((nivel + 1) * pas, out);
                valoare(x, nivel + 1, pas, out);
            }
            indent(nivel * pas, out);
            out.push(']');
        }
        Json::Obiect(kv) => {
            if kv.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, x)) in kv.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                indent((nivel + 1) * pas, out);
                text(k, out);
                out.push_str(": ");
                valoare(x, nivel + 1, pas, out);
            }
            indent(nivel * pas, out);
            out.push('}');
        }
    }
}

/// `json.dumps(v, ensure_ascii=False, indent=1)`, fără rând nou la sfârșit.
pub fn scrie(v: &Json) -> String {
    scrie_cu_indent(v, 1)
}

/// `json.dumps(v, ensure_ascii=False)` (fără `indent`: separatorii `", "` și `": "`).
pub fn scrie_pe_rand(v: &Json) -> String {
    let mut out = String::new();
    pe_rand(v, &mut out);
    out
}

fn pe_rand(v: &Json, out: &mut String) {
    match v {
        Json::Lista(xs) => {
            out.push('[');
            for (i, x) in xs.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                pe_rand(x, out);
            }
            out.push(']');
        }
        Json::Obiect(kv) => {
            out.push('{');
            for (i, (k, x)) in kv.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                text(k, out);
                out.push_str(": ");
                pe_rand(x, out);
            }
            out.push('}');
        }
        _ => valoare(v, 0, 1, out),
    }
}

/// `json.dumps(v, ensure_ascii=False, indent=pas)`, fără rând nou la sfârșit (pas ≥ 1).
pub fn scrie_cu_indent(v: &Json, pas: usize) -> String {
    let mut out = String::new();
    valoare(v, 0, pas, &mut out);
    out
}

/// `str(v)` din Python pentru valorile unei linii de comandă (numere, texte, `True` / `False`, `None`).
pub fn str_python(v: &Json) -> String {
    match v {
        Json::Nul => String::from("None"),
        Json::Bool(b) => String::from(if *b { "True" } else { "False" }),
        Json::Int(i) => format!("{}", i),
        Json::Real(x) => {
            if x.is_nan() {
                String::from("nan")
            } else if x.is_infinite() {
                String::from(if *x > 0.0 { "inf" } else { "-inf" })
            } else {
                repr_f64(*x)
            }
        }
        Json::Text(t) => t.clone(),
        _ => scrie(v),
    }
}

/// Valoarea numerică a unui număr JSON așa cum o vede Python (`True` = 1, `False` = 0).
fn numar(v: &Json) -> Option<f64> {
    match v {
        Json::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Json::Int(i) => Some(*i as f64),
        Json::Real(x) => Some(*x),
        _ => None,
    }
}

/// `a == b` din Python pentru valorile citite din JSON (`60 == 60.0`, `True == 1`, `None == None`).
pub fn egal_python(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Int(x), Json::Int(y)) => x == y,
        (Json::Nul, Json::Nul) => true,
        (Json::Text(x), Json::Text(y)) => x == y,
        (Json::Lista(x), Json::Lista(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| egal_python(p, q)),
        (Json::Obiect(x), Json::Obiect(y)) => {
            x.len() == y.len() && x.iter().all(|(k, p)| y.iter().any(|(k2, q)| k == k2 && egal_python(p, q)))
        }
        _ => match (numar(a), numar(b)) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        },
    }
}

impl Json {
    /// `d[k] = v` din Python: pe loc dacă cheia există, altfel la sfârșit.
    pub fn pune(&mut self, k: &str, v: Json) {
        if let Json::Obiect(kv) = self {
            if let Some(p) = kv.iter_mut().find(|(x, _)| x == k) {
                p.1 = v;
            } else {
                kv.push((String::from(k), v));
            }
        }
    }

    /// Un obiect din perechi date în ordine.
    pub fn obiect(kv: Vec<(&str, Json)>) -> Json {
        Json::Obiect(kv.into_iter().map(|(k, v)| (String::from(k), v)).collect())
    }

    pub fn text(t: &str) -> Json {
        Json::Text(String::from(t))
    }

    pub fn ca_i64(&self) -> Option<i64> {
        match self {
            Json::Int(i) => Some(*i),
            Json::Bool(b) => Some(*b as i64),
            _ => None,
        }
    }

    pub fn ca_f64(&self) -> Option<f64> {
        numar(self)
    }

    pub fn ca_text(&self) -> Option<&str> {
        match self {
            Json::Text(t) => Some(t),
            _ => None,
        }
    }

    /// `bool(v)` din Python.
    pub fn adevarat(&self) -> bool {
        match self {
            Json::Nul => false,
            Json::Bool(b) => *b,
            Json::Int(i) => *i != 0,
            Json::Real(x) => *x != 0.0,
            Json::Text(t) => !t.is_empty(),
            Json::Lista(x) => !x.is_empty(),
            Json::Obiect(x) => !x.is_empty(),
        }
    }
}

/// `Path(p).as_posix()` pe Linux (`PurePosixPath`): `/` dublate strânse, bucățile `.` scoase, `/` de la sfârșit tăiat;
/// `\` din Windows făcut `/` (unealta rulează pe Windows, unde `\` e despărțitor). Gol → `.`.
pub fn cale_posix(p: &str) -> String {
    let p: String = p.chars().map(|c| if c == '\\' { '/' } else { c }).collect();
    let absolut = p.starts_with('/');
    let dublu = p.starts_with("//") && !p.starts_with("///");
    let bucati: Vec<&str> = p.split('/').filter(|b| !b.is_empty() && *b != ".").collect();
    let mut s = String::new();
    if dublu {
        s.push_str("//");
    } else if absolut {
        s.push('/');
    }
    s.push_str(&bucati.join("/"));
    if s.is_empty() {
        s.push('.');
    }
    s
}

/// `Path(p).name`: ultima bucată a căii.
pub fn nume_cale(p: &str) -> String {
    let c = cale_posix(p);
    if c == "." {
        return String::new();
    }
    String::from(c.rsplit('/').next().unwrap_or(""))
}
