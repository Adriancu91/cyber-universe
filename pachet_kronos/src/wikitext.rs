//! Desfacerea wikitext-ului în text simplu (runda a zecea, veriga 4 din `../WIKI-NOU.md`, Î17 varianta (a)): reguli
//! scrise de noi, descrise pas cu pas în `../WIKITEXT.md`. Nu e o copie a niciunei unelte: forma textului ieșit e aleasă
//! ca să semene cu forma publică a copiei W2 (rândurile păstrate, titlurile de secțiune ca rând simplu, listele fără
//! semne), iar cât de aproape am ajuns e măsurat în `../WIKITEXT.md` §3.
//!
//! Pașii, în ordine ([`desface`]): comentariile; `<nowiki>` / `<pre>` (conținutul rămâne literă cu literă); etichetele
//! scoase cu tot conținutul (`<ref>`, `<math>`, `<gallery>` …); șabloanele `{{…}}` și tabelele `{|…|}` (cu imbricare);
//! legăturile interne `[[…]]` (fișierele, categoriile și legăturile spre alte limbi scoase; celelalte → textul afișat);
//! legăturile externe `[url text]` → `text`; cuvintele magice `__…__`; rând cu rând: titlurile de secțiune, semnele de
//! listă, liniile orizontale; apostrofurile de formatare; etichetele HTML (conținutul rămâne); entitățile HTML; rândurile
//! goale (cel mult unul la rând) și capetele textului. Fără `std`, fără dependențe.

use alloc::string::String;
use alloc::vec::Vec;

/// Ce scrie programul `wiki_nou --arhiva` la `desfacere` în manifest (crește când se schimbă o regulă din WIKITEXT.md).
pub const DESFACERE: &str = "pachet_kronos::wikitext v1 (WIKITEXT.md, reguli scrise de e25-pachete)";

/// Etichetele scoase cu tot cu conținut (note, formule, galerii, hărți, cronologii, stiluri).
pub const SCOASE: &[&str] = &[
    "ref", "references", "math", "chem", "ce", "gallery", "timeline", "graph", "mapframe", "maplink",
    "templatestyles", "score", "imagemap", "inputbox", "categorytree", "syntaxhighlight", "source", "hiero",
    "indicator", "section",
];

/// Etichetele HTML care se scot, dar conținutul lor rămâne.
pub const HTML: &[&str] = &[
    "sup", "sub", "span", "small", "big", "center", "div", "u", "s", "b", "i", "em", "strong", "abbr", "blockquote",
    "poem", "font", "code", "tt", "del", "ins", "strike", "var", "kbd", "samp", "cite", "q", "p", "br", "hr", "wbr",
    "onlyinclude", "includeonly", "noinclude", "bdi", "bdo", "mark", "time", "data", "ruby", "rb", "rt", "rp", "dfn",
    "table", "tr", "td", "th", "caption", "ul", "ol", "li", "dl", "dt", "dd", "h1", "h2", "h3", "h4", "h5", "h6",
];

/// Spațiile de nume ale legăturilor care nu apar în text (fișiere, categorii).
pub const FARA_TEXT: &[&str] = &["fișier", "fişier", "file", "imagine", "image", "media"];

/// Spațiile de nume ale categoriilor: `[[Categorie:X|cheie]]` → `X` (numele categoriei, fără cheia de ordonare).
pub const CATEGORII: &[&str] = &["categorie", "category"];

/// Semnul pus temporar la începutul unui rând care a fost titlu de secțiune (pasul 8), folosit de pasul 12.
const TITLU: char = '\u{F0100}';

/// Entitățile HTML cu nume cunoscute (restul rămân cum sunt).
const ENTITATI: &[(&str, char)] = &[
    ("nbsp", '\u{A0}'), ("ndash", '–'), ("mdash", '—'), ("amp", '&'), ("lt", '<'), ("gt", '>'), ("quot", '"'),
    ("apos", '\''), ("thinsp", '\u{2009}'), ("ensp", '\u{2002}'), ("emsp", '\u{2003}'), ("hellip", '…'),
    ("laquo", '«'), ("raquo", '»'), ("bdquo", '„'), ("ldquo", '“'), ("rdquo", '”'), ("lsquo", '‘'), ("rsquo", '’'),
    ("sbquo", '‚'), ("times", '×'), ("minus", '−'), ("deg", '°'), ("middot", '·'), ("approx", '≈'), ("plusmn", '±'),
    ("prime", '′'), ("Prime", '″'), ("frac12", '½'), ("frac14", '¼'), ("frac34", '¾'), ("copy", '©'), ("reg", '®'),
    ("euro", '€'), ("pound", '£'), ("sect", '§'), ("para", '¶'), ("larr", '←'), ("rarr", '→'), ("harr", '↔'),
    ("uarr", '↑'), ("darr", '↓'), ("le", '≤'), ("ge", '≥'), ("ne", '≠'), ("infin", '∞'), ("shy", '\u{AD}'),
    ("zwj", '\u{200D}'), ("zwnj", '\u{200C}'), ("lrm", '\u{200E}'), ("rlm", '\u{200F}'), ("bull", '•'),
    ("dagger", '†'), ("Dagger", '‡'), ("micro", 'µ'), ("alpha", 'α'), ("beta", 'β'), ("gamma", 'γ'), ("delta", 'δ'),
    ("pi", 'π'), ("sigma", 'σ'), ("omega", 'ω'), ("mu", 'μ'), ("lambda", 'λ'), ("theta", 'θ'),
];

/// Semnele care, în `<nowiki>` / `<pre>`, trebuie ferite de pașii următori: se mută temporar în zona privată
/// (U+F0000 + cod) și se pun la loc la sfârșit.
const FERITE: &str = "[]{}'<>=*#:;|&_-~";
const ZONA: u32 = 0xF_0000;

fn fereste(s: &str, o: &mut String) {
    for c in s.chars() {
        if FERITE.contains(c) {
            o.push(char::from_u32(ZONA + c as u32).unwrap());
        } else {
            o.push(c);
        }
    }
}

fn pune_la_loc(s: &str) -> String {
    s.chars()
        .map(|c| {
            let v = c as u32;
            if (ZONA..ZONA + 128).contains(&v) {
                char::from_u32(v - ZONA).unwrap()
            } else {
                c
            }
        })
        .collect()
}

fn mic(s: &str) -> Vec<u8> {
    s.bytes().map(|b| b.to_ascii_lowercase()).collect()
}

fn gaseste(h: &[u8], ac: &[u8], de_la: usize) -> Option<usize> {
    if ac.is_empty() || h.len() < ac.len() || de_la > h.len() - ac.len() {
        return None;
    }
    (de_la..=h.len() - ac.len()).find(|&i| h[i] == ac[0] && &h[i..i + ac.len()] == ac)
}

/// 1. Comentariile `<!-- … -->` (unul neînchis ține până la sfârșit).
pub fn fara_comentarii(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(a) = gaseste(b, b"<!--", i) {
        o.push_str(&s[i..a]);
        match gaseste(b, b"-->", a + 4) {
            Some(z) => i = z + 3,
            None => return o,
        }
    }
    o.push_str(&s[i..]);
    o
}

/// Capătul etichetei care începe la `a` (`<nume…>`): poziția de după `>` și dacă e închisă singură (`/>`).
fn capat_eticheta(b: &[u8], a: usize) -> Option<(usize, bool)> {
    let mut i = a + 1;
    let mut ghilimea = 0u8;
    while i < b.len() {
        let c = b[i];
        if ghilimea != 0 {
            if c == ghilimea {
                ghilimea = 0;
            }
        } else if c == b'"' || c == b'\'' {
            // ghilimele doar în atribute (după `=`)
            if i > 0 && b[i - 1] == b'=' {
                ghilimea = c;
            }
        } else if c == b'>' {
            return Some((i + 1, b[i - 1] == b'/'));
        } else if c == b'<' || c == b'\n' && i - a > 500 {
            return None;
        }
        i += 1;
    }
    None
}

/// `<nume` la poziția `a`, urmat de spațiu, `>` sau `/` (nu `<numeX`).
fn e_deschidere(m: &[u8], a: usize, nume: &[u8]) -> bool {
    m.len() > a + 1 + nume.len()
        && m[a] == b'<'
        && &m[a + 1..a + 1 + nume.len()] == nume
        && matches!(m[a + 1 + nume.len()], b' ' | b'\t' | b'\n' | b'>' | b'/')
}

/// Găsește `</nume>` (cu spații înainte de `>`) de la `de_la`; întoarce (început, după sfârșit).
fn inchidere(m: &[u8], nume: &[u8], de_la: usize) -> Option<(usize, usize)> {
    let mut i = de_la;
    loop {
        let a = gaseste(m, b"</", i)?;
        let n = a + 2;
        if m.len() >= n + nume.len() && &m[n..n + nume.len()] == nume {
            let mut k = n + nume.len();
            while k < m.len() && matches!(m[k], b' ' | b'\t' | b'\n') {
                k += 1;
            }
            if k < m.len() && m[k] == b'>' {
                return Some((a, k + 1));
            }
        }
        i = a + 2;
    }
}

/// 2. `<nowiki>…</nowiki>` și `<pre>…</pre>`: etichetele dispar, conținutul rămâne așa cum e scris (ferit de pașii
/// următori); `<nowiki/>` dispare.
pub fn literal(s: &str) -> String {
    let mut cur = String::from(s);
    for nume in [&b"nowiki"[..], &b"pre"[..]] {
        let m = mic(&cur);
        let b = cur.as_bytes();
        let mut o = String::with_capacity(cur.len());
        let mut i = 0;
        let mut j = 0;
        while let Some(a) = gaseste(&m, b"<", j) {
            if !e_deschidere(&m, a, nume) {
                j = a + 1;
                continue;
            }
            let Some((dupa, singur)) = capat_eticheta(b, a) else {
                j = a + 1;
                continue;
            };
            o.push_str(&cur[i..a]);
            if singur {
                i = dupa;
            } else if let Some((z, dz)) = inchidere(&m, nume, dupa) {
                fereste(&cur[dupa..z], &mut o);
                i = dz;
            } else {
                i = dupa;
            }
            j = i;
        }
        o.push_str(&cur[i..]);
        cur = o;
    }
    cur
}

/// 3. Etichetele din [`SCOASE`], cu tot conținutul (`<ref name="x" />` singură dispare și ea). Una neînchisă: doar
/// eticheta dispare.
pub fn fara_scoase(s: &str) -> String {
    let m = mic(s);
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    let mut j = 0;
    while let Some(a) = gaseste(&m, b"<", j) {
        let Some(nume) = SCOASE.iter().find(|n| e_deschidere(&m, a, n.as_bytes())) else {
            j = a + 1;
            continue;
        };
        let Some((dupa, singur)) = capat_eticheta(b, a) else {
            j = a + 1;
            continue;
        };
        o.push_str(&s[i..a]);
        i = if singur {
            dupa
        } else {
            inchidere(&m, nume.as_bytes(), dupa).map(|x| x.1).unwrap_or(dupa)
        };
        j = i;
    }
    o.push_str(&s[i..]);
    // închideri rămase singure (de exemplu `</ref>` fără deschidere)
    let m = mic(&o);
    let mut r = String::with_capacity(o.len());
    let mut i = 0;
    let mut j = 0;
    while let Some(a) = gaseste(&m, b"</", j) {
        let ok = SCOASE.iter().any(|n| {
            let n = n.as_bytes();
            m.len() > a + 2 + n.len() && &m[a + 2..a + 2 + n.len()] == n && m[a + 2 + n.len()] == b'>'
        });
        if ok {
            r.push_str(&o[i..a]);
            i = a + 2 + o[a + 2..].find('>').unwrap() + 1;
        }
        j = a + 2;
    }
    r.push_str(&o[i..]);
    r
}

/// Poziția `i` e la început de rând (înainte sunt doar spații, tab-uri sau `:` de indentare).
fn la_inceput_de_rand(b: &[u8], i: usize) -> bool {
    let mut k = i;
    while k > 0 {
        match b[k - 1] {
            b'\n' => return true,
            b' ' | b'\t' | b':' => k -= 1,
            _ => return false,
        }
    }
    true
}

/// 4. Șabloanele `{{…}}` (și parametrii `{{{…}}}`) și tabelele `{| … |}`, cu imbricare. Tabelul începe cu `{|` și se
/// termină cu `|}`, amândouă la început de rând. Un șablon sau un tabel neînchis până la sfârșit: semnele lui rămân
/// în text (ca la afișare), iar restul se citește mai departe.
pub fn fara_sabloane(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    let mut ultim = 0;
    while i < b.len() {
        let sablon = b[i] == b'{' && i + 1 < b.len() && b[i + 1] == b'{';
        let tabel = b[i] == b'{' && i + 1 < b.len() && b[i + 1] == b'|' && la_inceput_de_rand(b, i);
        if !sablon && !tabel {
            i += 1;
            continue;
        }
        // caută capătul, cu o stivă: T = șablon, B = tabel
        let mut stiva: Vec<u8> = Vec::new();
        let mut k = i;
        let mut capat = None;
        while k < b.len() {
            if b[k..].starts_with(b"{{{") && !b[k..].starts_with(b"{{{{") {
                stiva.push(b'P');
                k += 3;
            } else if b[k..].starts_with(b"}}}") && stiva.last() == Some(&b'P') {
                stiva.pop();
                k += 3;
            } else if b[k] == b'{' && k + 1 < b.len() && b[k + 1] == b'{' {
                stiva.push(b'T');
                k += 2;
            } else if b[k] == b'{' && k + 1 < b.len() && b[k + 1] == b'|' && la_inceput_de_rand(b, k) {
                stiva.push(b'B');
                k += 2;
            } else if b[k] == b'}' && k + 1 < b.len() && b[k + 1] == b'}' && stiva.last() == Some(&b'T') {
                stiva.pop();
                k += 2;
            } else if b[k] == b'|' && k + 1 < b.len() && b[k + 1] == b'}' && stiva.last() == Some(&b'B')
                && la_inceput_de_rand(b, k)
            {
                stiva.pop();
                k += 2;
            } else {
                k += 1;
            }
            if stiva.is_empty() {
                capat = Some(k);
                break;
            }
        }
        match capat {
            Some(z) => {
                o.push_str(&s[ultim..i]);
                i = z;
                ultim = z;
            }
            None => i += 2,
        }
    }
    o.push_str(&s[ultim..]);
    o
}

fn e_limba(p: &str) -> bool {
    // prefixul unei legături spre alt limbaj: 2–3 litere mici, poate cu „-…” (en, de, fr, zh-yue, be-tarask)
    let (a, rest) = match p.find('-') {
        Some(k) => (&p[..k], &p[k + 1..]),
        None => (p, ""),
    };
    (2..=3).contains(&a.len())
        && a.bytes().all(|c| c.is_ascii_lowercase())
        && rest.bytes().all(|c| c.is_ascii_lowercase())
        && !matches!(a, "wp" | "en_")
}

/// 5. Legăturile interne `[[țintă|text]]`. Fișierele, imaginile și categoriile ([`FARA_TEXT`]) și legăturile spre alte
/// limbi (`[[en:…]]`) dispar cu tot cu ce conțin; `[[:Categorie:X|y]]` e o legătură obișnuită. Altfel rămâne textul
/// afișat: ce e după primul `|`, sau ținta (fără `:` de la început) dacă nu e `|` sau textul e gol. Literele lipite după
/// `]]` rămân lipite. O legătură neînchisă rămâne cum e scrisă.
pub fn fara_legaturi(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    let mut ultim = 0;
    while i + 1 < b.len() {
        if !(b[i] == b'[' && b[i + 1] == b'[') {
            i += 1;
            continue;
        }
        // capătul, cu imbricare
        let mut adanc = 0;
        let mut k = i;
        let mut capat = None;
        while k + 1 < b.len() {
            if b[k] == b'[' && b[k + 1] == b'[' {
                adanc += 1;
                k += 2;
            } else if b[k] == b']' && b[k + 1] == b']' {
                adanc -= 1;
                k += 2;
                if adanc == 0 {
                    capat = Some(k);
                    break;
                }
            } else {
                k += 1;
            }
        }
        let Some(z) = capat else {
            i += 2;
            continue;
        };
        o.push_str(&s[ultim..i]);
        let interior = &s[i + 2..z - 2];
        let (tinta, text) = match interior.find('|') {
            Some(p) => (&interior[..p], Some(&interior[p + 1..])),
            None => (interior, None),
        };
        let t = tinta.trim();
        let vizibil = t.starts_with(':');
        let mut categorie: Option<&str> = None;
        let fara = if vizibil {
            false
        } else {
            match t.find(':') {
                Some(p) => {
                    let pre: String = t[..p].trim().chars().flat_map(|c| c.to_lowercase()).collect();
                    let pre = pre.replace('_', " ");
                    if CATEGORII.contains(&pre.as_str()) {
                        categorie = Some(t[p + 1..].trim());
                        false
                    } else {
                        FARA_TEXT.contains(&pre.as_str()) || e_limba(&pre)
                    }
                }
                None => false,
            }
        };
        if let Some(c) = categorie {
            o.push_str(c);
        } else if !fara {
            let afisat = match text {
                Some(x) if !x.trim().is_empty() => fara_legaturi(x),
                _ => String::from(t.trim_start_matches(':')),
            };
            o.push_str(&afisat);
        }
        i = z;
        ultim = z;
    }
    o.push_str(&s[ultim..]);
    o
}

const SCHEME: &[&str] = &["http://", "https://", "//", "ftp://", "ftps://", "mailto:", "news:", "irc://", "ircs://"];

/// 6. Legăturile externe `[url text]` → `text`; `[url]` → nimic. Adresele scrise simplu rămân.
pub fn fara_externe(s: &str) -> String {
    let b = s.as_bytes();
    let m = mic(s);
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    let mut ultim = 0;
    while i < b.len() {
        if b[i] != b'[' || !SCHEME.iter().any(|x| m[i + 1..].starts_with(x.as_bytes())) {
            i += 1;
            continue;
        }
        let Some(k) = s[i..].find([']', '\n']).map(|k| i + k) else {
            i += 1;
            continue;
        };
        if b[k] != b']' {
            i += 1;
            continue;
        }
        o.push_str(&s[ultim..i]);
        let inter = &s[i + 1..k];
        if let Some(p) = inter.find([' ', '\t']) {
            o.push_str(inter[p..].trim_start_matches([' ', '\t']));
        }
        i = k + 1;
        ultim = i;
    }
    o.push_str(&s[ultim..]);
    o
}

/// 7. Cuvintele magice `__TOC__`, `__NOTOC__`, `__FORCETOC__` … (litere mari între două perechi de `_`).
pub fn fara_magice(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    let mut ultim = 0;
    while let Some(a) = gaseste(b, b"__", i) {
        let mut k = a + 2;
        while k < b.len() && (b[k].is_ascii_uppercase()) {
            k += 1;
        }
        if k > a + 2 && b[k..].starts_with(b"__") {
            o.push_str(&s[ultim..a]);
            ultim = k + 2;
            i = k + 2;
        } else {
            i = a + 1;
        }
    }
    o.push_str(&s[ultim..]);
    o
}

/// 8. Rând cu rând: titlul de secțiune `== X ==` → `X ` (semnele `=` și spațiile de după cele de deschidere dispar, cele
/// dinaintea celor de închidere rămân; pasul 12 le scoate și pe acestea dacă secțiunea e goală); semnele de listă `* # : ;` de la începutul rândului dispar (restul rândului
/// rămâne, cu spațiul de după semn); linia orizontală `----` → rând gol.
pub fn randuri(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for (k, r) in s.split('\n').enumerate() {
        if k > 0 {
            o.push('\n');
        }
        let fara_spatii = r.trim_end_matches([' ', '\t']);
        let st = fara_spatii.bytes().take_while(|&c| c == b'=').count();
        let sf = fara_spatii.bytes().rev().take_while(|&c| c == b'=').count();
        if st >= 1 && sf >= 1 && fara_spatii.len() > st + sf {
            let n = st.min(sf).min(6);
            let inter = &fara_spatii[n..fara_spatii.len() - n];
            o.push(TITLU);
            o.push_str(inter.trim_start_matches([' ', '\t']));
            continue;
        }
        if r.len() >= 4 && r.bytes().take_while(|&c| c == b'-').count() >= 4 {
            continue;
        }
        let semne = r.bytes().take_while(|c| matches!(c, b'*' | b'#' | b':' | b';')).count();
        o.push_str(&r[semne..]);
    }
    o
}

/// 9. Apostrofurile de formatare: orice șir de cel puțin două `'` dispare.
pub fn fara_apostrofuri(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    let mut ultim = 0;
    while i < b.len() {
        if b[i] == b'\'' {
            let k = i + b[i..].iter().take_while(|&&c| c == b'\'').count();
            if k - i >= 2 {
                o.push_str(&s[ultim..i]);
                ultim = k;
            }
            i = k;
        } else {
            i += 1;
        }
    }
    o.push_str(&s[ultim..]);
    o
}

/// 10. Etichetele HTML din [`HTML`] (deschise, închise sau singure) dispar; conținutul rămâne.
pub fn fara_html(s: &str) -> String {
    let m = mic(s);
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    let mut j = 0;
    while let Some(a) = gaseste(&m, b"<", j) {
        let start = if m.get(a + 1) == Some(&b'/') { a + 1 } else { a };
        let n = m[start + 1..].iter().take_while(|c| c.is_ascii_alphanumeric()).count();
        let nume = &m[start + 1..start + 1 + n];
        let cunoscut = n > 0 && HTML.iter().any(|h| h.as_bytes() == nume);
        let urm = m.get(start + 1 + n).copied();
        if !cunoscut || !matches!(urm, Some(b' ' | b'\t' | b'\n' | b'>' | b'/')) {
            j = a + 1;
            continue;
        }
        let Some((dupa, _)) = capat_eticheta(b, start.max(a)) else {
            j = a + 1;
            continue;
        };
        o.push_str(&s[i..a]);
        i = dupa;
        j = dupa;
    }
    o.push_str(&s[i..]);
    o
}

/// 11. Entitățile HTML: cele cu nume din tabelul de mai sus și cele cu număr (`&#NN;`, `&#xNN;`).
pub fn entitati(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    let mut ultim = 0;
    while let Some(k) = s[i..].find('&') {
        let a = i + k;
        let rest = &s[a + 1..];
        let fin = rest.bytes().take(12).position(|c| c == b';');
        let mut gasit = None;
        if let Some(f) = fin {
            let n = &rest[..f];
            if let Some(h) = n.strip_prefix("#x").or_else(|| n.strip_prefix("#X")) {
                gasit = u32::from_str_radix(h, 16).ok().and_then(char::from_u32);
            } else if let Some(d) = n.strip_prefix('#') {
                gasit = d.parse::<u32>().ok().and_then(char::from_u32);
            } else {
                gasit = ENTITATI.iter().find(|(x, _)| *x == n).map(|x| x.1);
            }
            if let Some(c) = gasit {
                o.push_str(&s[ultim..a]);
                o.push(c);
                ultim = a + 1 + f + 1;
            }
        }
        i = a + 1;
        if gasit.is_some() {
            i = ultim;
        }
    }
    o.push_str(&s[ultim..]);
    o
}

/// 12. Rândurile goale și titlurile: un rând doar cu spații devine gol; mai multe rânduri goale la rând devin unul;
/// un titlu de secțiune își păstrează spațiile de la sfârșit (cum sunt scrise) doar dacă sub el, până la titlul
/// următor, e text (o secțiune goală — de exemplu doar cu `<references />` sau un șablon — rămâne doar cu titlul); textul pierde spațiile și
/// rândurile goale de la capete.
pub fn randuri_goale(s: &str) -> String {
    let r: Vec<&str> = s.split('\n').filter(|_| true).collect();
    let gol = |x: &str| x.trim_matches([' ', '\t', '\r']).is_empty();
    let mut o = String::with_capacity(s.len());
    let mut goale = 0;
    let mut primul = true;
    for (k, x) in r.iter().enumerate() {
        if gol(x) {
            goale += 1;
            continue;
        }
        if !primul {
            o.push('\n');
            if goale > 0 {
                o.push('\n');
            }
        }
        primul = false;
        goale = 0;
        if let Some(t) = x.strip_prefix(TITLU) {
            let urm = r[k + 1..].iter().find(|y| !gol(y));
            if matches!(urm, Some(y) if !y.starts_with(TITLU)) {
                o.push_str(t);
            } else {
                o.push_str(t.trim_end_matches([' ', '\t']));
            }
        } else {
            o.push_str(x);
        }
    }
    String::from(o.trim_matches(|c: char| c.is_whitespace()))
}

/// Wikitext → text, toți pașii în ordine (`../WIKITEXT.md` §1).
pub fn desface(w: &str) -> String {
    let t = fara_comentarii(w);
    let t = literal(&t);
    let t = fara_scoase(&t);
    let t = fara_sabloane(&t);
    let t = fara_legaturi(&t);
    let t = fara_externe(&t);
    let t = fara_magice(&t);
    let t = randuri(&t);
    let t = fara_apostrofuri(&t);
    let t = fara_html(&t);
    let t = entitati(&t);
    let t = pune_la_loc(&t);
    randuri_goale(&t)
}
