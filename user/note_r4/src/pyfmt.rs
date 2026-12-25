//! Scrierea ca Python: `repr(float)`, `round(x, n)`, `repr(str)` / `repr(list)` și
//! `json.dumps(..., ensure_ascii=False, indent=1[, sort_keys=True])`, ca notele scrise de OS să fie identice la octet cu
//! cele scrise de programele Python. Luat din crate-ul nostru `note_ec1` (același autor), cu `sorteaza` și `repr_*` adăugate.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

/// `repr(x)` din Python (forma cea mai scurtă care se citește înapoi la fel; „1e-05”, „50.0”, „1e+16”).
/// `json.dumps` scrie la fel, cu `NaN`, `Infinity`, `-Infinity` pentru valorile speciale.
pub fn repr_float(x: f64) -> String {
    if x.is_nan() {
        return String::from("NaN");
    }
    if x.is_infinite() {
        return String::from(if x > 0.0 { "Infinity" } else { "-Infinity" });
    }
    let negativ = x.is_sign_negative();
    if x == 0.0 {
        return String::from(if negativ { "-0.0" } else { "0.0" });
    }
    // Rust `{:e}` dă tot cele mai scurte cifre care se citesc înapoi la fel (ca modul 0 din dtoa al lui Python).
    let mut e = String::new();
    let _ = write!(e, "{:e}", if negativ { -x } else { x });
    let (mantisa, exp) = e.split_once('e').unwrap_or((e.as_str(), "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let cifre: String = mantisa.chars().filter(|c| c.is_ascii_digit()).collect();
    let n = cifre.len() as i32;
    let punct = exp + 1; // câte cifre stau înaintea virgulei
    let mut r = String::new();
    if negativ {
        r.push('-');
    }
    if !(-4 < punct && punct <= 16) {
        r.push_str(&cifre[..1]);
        if n > 1 {
            r.push('.');
            r.push_str(&cifre[1..]);
        }
        let _ = write!(
            r,
            "e{}{:02}",
            if exp < 0 { '-' } else { '+' },
            exp.unsigned_abs()
        );
    } else if punct <= 0 {
        r.push_str("0.");
        for _ in 0..(-punct) {
            r.push('0');
        }
        r.push_str(&cifre);
    } else if punct < n {
        r.push_str(&cifre[..punct as usize]);
        r.push('.');
        r.push_str(&cifre[punct as usize..]);
    } else {
        r.push_str(&cifre);
        for _ in 0..(punct - n) {
            r.push('0');
        }
        r.push_str(".0");
    }
    r
}

/// `round(x, n)` din Python pentru `0 ≤ n ≤ 6`: valoarea zecimală EXACTĂ a lui x, rotunjită la n zecimale cu jumătatea
/// la par, apoi cel mai apropiat număr cu virgulă (cum face CPython prin dtoa). Semnul lui zero se păstrează.
pub fn round_py(x: f64, n: u32) -> f64 {
    if !x.is_finite() || x == 0.0 || n > 6 {
        return x;
    }
    let negativ = x.is_sign_negative();
    let biti = x.to_bits();
    let exp_brut = ((biti >> 52) & 0x7ff) as i32;
    let frac = biti & ((1u64 << 52) - 1);
    // x = m · 2^e
    let (m, e) = if exp_brut == 0 {
        (frac, -1074)
    } else {
        (frac | (1u64 << 52), exp_brut - 1075)
    };
    if e >= 0 {
        return x; // x e întreg: rotunjirea la n ≥ 0 zecimale nu-l schimbă
    }
    let s = (-e) as u32;
    let zece = 10u128.pow(n);
    let num = m as u128 * zece; // < 2^53 · 10^6 < 2^73
    let q: u128 = if s >= 100 {
        0 // num < 2^73 ≤ jumătate din 2^s: se rotunjește la 0
    } else {
        let q = num >> s;
        let rest = num - (q << s);
        let jumatate = 1u128 << (s - 1);
        if rest > jumatate || (rest == jumatate && q & 1 == 1) {
            q + 1
        } else {
            q
        }
    };
    let v: f64 = format!("{}e-{}", q, n).parse().unwrap_or(0.0);
    if negativ {
        -v
    } else {
        v
    }
}

/// O valoare JSON, cu cheile în ordinea dată (ca dicționarele din Python).
#[derive(Debug, Clone, PartialEq)]
pub enum Js {
    Nul,
    Bool(bool),
    Int(i128),
    Float(f64),
    Text(String),
    Lista(Vec<Js>),
    Obiect(Vec<(String, Js)>),
}

impl Js {
    pub fn text(s: &str) -> Js {
        Js::Text(String::from(s))
    }
    pub fn int(n: usize) -> Js {
        Js::Int(n as i128)
    }
}

/// Un obiect JSON din perechi (cheie, valoare).
pub fn obiect<const N: usize>(perechi: [(&str, Js); N]) -> Js {
    Js::Obiect(
        perechi
            .into_iter()
            .map(|(k, v)| (String::from(k), v))
            .collect(),
    )
}

/// Șirul JSON al lui Python cu `ensure_ascii=False`: doar `"`, `\` și caracterele de control < 0x20 se scapă.
pub fn scrie_text(s: &str, r: &mut String) {
    r.push('"');
    for c in s.chars() {
        match c {
            '"' => r.push_str("\\\""),
            '\\' => r.push_str("\\\\"),
            '\n' => r.push_str("\\n"),
            '\r' => r.push_str("\\r"),
            '\t' => r.push_str("\\t"),
            '\u{8}' => r.push_str("\\b"),
            '\u{c}' => r.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(r, "\\u{:04x}", c as u32);
            }
            c => r.push(c),
        }
    }
    r.push('"');
}

fn rand_nou(r: &mut String, nivel: usize, indent: usize) {
    r.push('\n');
    for _ in 0..nivel * indent {
        r.push(' ');
    }
}

fn scrie(v: &Js, r: &mut String, nivel: usize, indent: usize) {
    match v {
        Js::Nul => r.push_str("null"),
        Js::Bool(b) => r.push_str(if *b { "true" } else { "false" }),
        Js::Int(n) => {
            let _ = write!(r, "{}", n);
        }
        Js::Float(f) => r.push_str(&repr_float(*f)),
        Js::Text(s) => scrie_text(s, r),
        Js::Lista(l) => {
            if l.is_empty() {
                r.push_str("[]");
                return;
            }
            r.push('[');
            for (i, x) in l.iter().enumerate() {
                if i > 0 {
                    r.push(',');
                }
                rand_nou(r, nivel + 1, indent);
                scrie(x, r, nivel + 1, indent);
            }
            rand_nou(r, nivel, indent);
            r.push(']');
        }
        Js::Obiect(o) => {
            if o.is_empty() {
                r.push_str("{}");
                return;
            }
            r.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    r.push(',');
                }
                rand_nou(r, nivel + 1, indent);
                scrie_text(k, r);
                r.push_str(": ");
                scrie(x, r, nivel + 1, indent);
            }
            rand_nou(r, nivel, indent);
            r.push('}');
        }
    }
}

/// `json.dumps(v, ensure_ascii=False, indent=indent)` (separatorii impliciți cu indent: `","` și `": "`).
pub fn dumps(v: &Js, indent: usize) -> String {
    let mut r = String::new();
    scrie(v, &mut r, 0, indent);
    r
}

impl Js {
    /// `sort_keys=True`: cheile fiecărui obiect, la orice adâncime, în ordinea textului (Python compară punctele de cod;
    /// ordinea octeților UTF-8 e aceeași).
    pub fn sorteaza(&mut self) {
        match self {
            Js::Lista(l) => l.iter_mut().for_each(Js::sorteaza),
            Js::Obiect(o) => {
                o.sort_by(|a, b| a.0.cmp(&b.0));
                o.iter_mut().for_each(|(_, v)| v.sorteaza());
            }
            _ => {}
        }
    }
}

/// `repr(x)` pentru un `float` din Python, în text (nu JSON): `nan`, `inf`, `-inf` cu litere mici.
pub fn repr_float_py(x: f64) -> String {
    if x.is_nan() {
        return String::from("nan");
    }
    if x.is_infinite() {
        return String::from(if x > 0.0 { "inf" } else { "-inf" });
    }
    repr_float(x)
}

/// `repr(s)` pentru un `str`: ghilimele simple, afară de cazul în care textul are `'` și nu are `"`. Se scapă `\\`,
/// ghilimeaua aleasă, `\n`, `\r`, `\t` și caracterele de control (`\xNN`). (Caracterele Unicode netipăribile în afara
/// ASCII nu apar în id-uri; ele s-ar scrie altfel în Python.)
pub fn repr_str(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut r = String::new();
    r.push(q);
    for c in s.chars() {
        match c {
            '\\' => r.push_str("\\\\"),
            '\n' => r.push_str("\\n"),
            '\r' => r.push_str("\\r"),
            '\t' => r.push_str("\\t"),
            c if c == q => {
                r.push('\\');
                r.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f || (0x80..0xa0).contains(&(c as u32)) => {
                let _ = write!(r, "\\x{:02x}", c as u32);
            }
            c => r.push(c),
        }
    }
    r.push(q);
    r
}

/// `repr(list[str])`: `['a', 'b']`, `[]`.
pub fn repr_lista(l: &[&str]) -> String {
    let mut r = String::from("[");
    for (i, s) in l.iter().enumerate() {
        if i > 0 {
            r.push_str(", ");
        }
        r.push_str(&repr_str(s));
    }
    r.push(']');
    r
}
