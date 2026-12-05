//! P6-TUF-26 (coada #24): the app store's catalog. `catalog.toml` lists the project's apps; `catalog.sig` is an ECDSA
//! P-256 signature over it (DER, as `openssl dgst -sha256 -sign` writes it) made with the same key as the releases
//! (P6-TUF-25, `/etc/cheie-actualizari.pub`). Unsigned catalogs and packages are never taken (Adrian, 5 Dec 11:49).
//! The catalog carries each package's SHA-256, so the one signature covers every package.
//!
//! Format (a small part of TOML, written by tools/mkcatalog.py):
//! ```text
//! versiune = 3                 # the catalog's own number, only goes up
//! [[aplicatie]]
//! nume = "salut"
//! versiune = "1.0"
//! categorie = "Unelte"
//! descriere = "Ce face, pe scurt"
//! marime = 4096
//! sha256 = "<64 hex>"
//! url = "https://.../salut.cum"
//! drepturi = ["fisiere-proprii"]
//! depinde = []
//! ```
//! Inspiration (ideas only): signed repository indexes of F-Droid and of Linux distributions.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The categories, in the order the store shows them.
pub const CATEGORIES: [&str; 6] = ["Birou", "Internet", "Sunet si video", "Unelte", "Jocuri", "Dezvoltare"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub name: String,
    pub version: String,
    pub category: String,
    pub description: String,
    pub size: u64,
    pub sha256: [u8; 32],
    pub url: String,
    pub rights: Vec<String>,
    pub depends: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Catalog {
    pub number: u64,
    pub apps: Vec<App>,
}

fn quoted(v: &str) -> Option<String> {
    let v = v.trim();
    (v.len() >= 2 && v.starts_with('"') && v.ends_with('"') && !v[1..v.len() - 1].contains('"')).then(|| v[1..v.len() - 1].to_string())
}

fn list(v: &str) -> Option<Vec<String>> {
    let inner = v.trim().strip_prefix('[')?.strip_suffix(']')?;
    inner.split(',').map(str::trim).filter(|s| !s.is_empty()).map(quoted).collect()
}

fn sum(v: &str) -> Option<[u8; 32]> {
    let h = quoted(v)?;
    if h.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

/// A module name as the module manager accepts it (a-z, 0-9, -; at most 32).
pub fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 32 && n.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// Reads the catalog text. Any line it does not understand is an error: the text is signed, so it is never "almost right".
pub fn parse(text: &str) -> Result<Catalog, String> {
    let mut c = Catalog::default();
    let mut cur: Option<App> = None;
    let finish = |a: App, apps: &mut Vec<App>| -> Result<(), String> {
        if !valid_name(&a.name) || a.version.is_empty() || a.url.is_empty() || a.sha256 == [0; 32] {
            return Err(alloc::format!("aplicatia `{}` e incompleta in catalog", a.name));
        }
        if apps.iter().any(|b| b.name == a.name) {
            return Err(alloc::format!("aplicatia `{}` apare de doua ori in catalog", a.name));
        }
        apps.push(a);
        Ok(())
    };
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split(" #").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[aplicatie]]" {
            if let Some(a) = cur.take() {
                finish(a, &mut c.apps)?;
            }
            cur = Some(App::default());
            continue;
        }
        let bad = || alloc::format!("catalogul e stricat la randul {}", i + 1);
        let (k, v) = line.split_once('=').ok_or_else(bad)?;
        let (k, v) = (k.trim(), v.trim());
        let Some(a) = cur.as_mut() else {
            match k {
                "versiune" => c.number = v.parse().map_err(|_| bad())?,
                _ => return Err(bad()),
            }
            continue;
        };
        match k {
            "nume" => a.name = quoted(v).ok_or_else(bad)?,
            "versiune" => a.version = quoted(v).ok_or_else(bad)?,
            "categorie" => a.category = quoted(v).ok_or_else(bad)?,
            "descriere" => a.description = quoted(v).ok_or_else(bad)?,
            "marime" => a.size = v.parse().map_err(|_| bad())?,
            "sha256" => a.sha256 = sum(v).ok_or_else(bad)?,
            "url" => a.url = quoted(v).filter(|u| u.starts_with("https://")).ok_or_else(bad)?,
            "drepturi" => a.rights = list(v).ok_or_else(bad)?,
            "depinde" => a.depends = list(v).ok_or_else(bad)?,
            "capturi" => {}
            _ => return Err(bad()),
        }
    }
    if let Some(a) = cur.take() {
        finish(a, &mut c.apps)?;
    }
    for a in &c.apps {
        if let Some(d) = a.depends.iter().find(|d| !c.apps.iter().any(|b| &b.name == *d)) {
            return Err(alloc::format!("`{}` depinde de `{}`, care nu e in catalog", a.name, d));
        }
    }
    Ok(c)
}

/// Compares dotted versions number by number ("1.10" > "1.9"); a part that is not a number compares as text.
pub fn newer(a: &str, b: &str) -> bool {
    let (mut x, mut y) = (a.split('.'), b.split('.'));
    loop {
        match (x.next(), y.next()) {
            (None, None) => return false,
            (Some(_), None) => return true,
            (None, Some(_)) => return false,
            (Some(p), Some(q)) => {
                let ord = match (p.parse::<u64>(), q.parse::<u64>()) {
                    (Ok(m), Ok(n)) => m.cmp(&n),
                    _ => p.cmp(q),
                };
                if ord != core::cmp::Ordering::Equal {
                    return ord == core::cmp::Ordering::Greater;
                }
            }
        }
    }
}

/// The apps that match a search: every word in the name, the description or the category (no case).
pub fn search<'a>(c: &'a Catalog, words: &str) -> Vec<&'a App> {
    let words: Vec<String> = words.split_whitespace().map(|w| w.to_ascii_lowercase()).collect();
    c.apps
        .iter()
        .filter(|a| {
            let hay = alloc::format!("{} {} {}", a.name, a.description, a.category).to_ascii_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

/// The install order for `name`: its missing dependencies first (depth first), then itself. `installed` says
/// whether a module is already there. Errors on a cycle.
pub fn plan(c: &Catalog, name: &str, installed: &dyn Fn(&str) -> bool) -> Result<Vec<String>, String> {
    fn visit(c: &Catalog, n: &str, installed: &dyn Fn(&str) -> bool, path: &mut Vec<String>, out: &mut Vec<String>) -> Result<(), String> {
        if out.iter().any(|o| o == n) || installed(n) {
            return Ok(());
        }
        if path.iter().any(|p| p == n) {
            return Err(alloc::format!("dependente in cerc la `{}`", n));
        }
        let a = c.apps.iter().find(|a| a.name == n).ok_or_else(|| alloc::format!("`{}` nu e in catalog", n))?;
        path.push(n.to_string());
        for d in &a.depends {
            visit(c, d, installed, path, out)?;
        }
        path.pop();
        out.push(n.to_string());
        Ok(())
    }
    let mut out = Vec::new();
    visit(c, name, installed, &mut Vec::new(), &mut out)?;
    Ok(out)
}

/// `module.toml` from a `.cum` package (ustar), without unpacking the rest.
pub fn package_manifest(data: &[u8]) -> Option<String> {
    let mut at = 0;
    while at + 512 <= data.len() {
        let h = &data[at..at + 512];
        if h.iter().all(|&b| b == 0) {
            return None;
        }
        let name_end = h[..100].iter().position(|&b| b == 0).unwrap_or(100);
        let size_text = core::str::from_utf8(&h[124..136]).ok()?.trim_matches(|c: char| c == '\0' || c == ' ');
        let size = usize::from_str_radix(size_text, 8).ok()?;
        let start = at + 512;
        if &h[..name_end] == b"module.toml" {
            return data.get(start..start + size).map(|d| String::from_utf8_lossy(d).into_owned());
        }
        at = start + size.div_ceil(512) * 512;
    }
    None
}

/// `key = ["a", "b"]` from a module.toml (empty when missing).
pub fn manifest_list(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| list(v)).flatten()
        })
        .unwrap_or_default()
}

/// One right of the `drepturi` list in plain words (P6-TUF-27), for the windows that ask Adrian.
pub fn right_words(r: &str) -> String {
    let fixed = match r {
        "ferestre" => Some("deschide ferestre"),
        "sunet" => Some("reda sunet"),
        "retea" => Some("foloseste internetul"),
        "procese" => Some("porneste alte programe"),
        "module" => Some("porneste si opreste module"),
        "toate" => Some("tot ce poate un program al sistemului"),
        _ => None,
    };
    if let Some(f) = fixed {
        return f.to_string();
    }
    if let Some(rest) = r.strip_prefix("fisiere:") {
        let (path, how) = rest.rsplit_once(':').unwrap_or((rest, "citire"));
        return if how == "citire+scriere" { alloc::format!("citeste si scrie in dosarul {}", path) } else { alloc::format!("citeste dosarul {}", path) };
    }
    if let Some(path) = r.strip_prefix("secret:") {
        return alloc::format!("citeste secretul {} (cheie sau token)", path);
    }
    alloc::format!("cere \"{}\" (necunoscut: nu se da)", r)
}

/// `key = "value"` from a module.toml.
pub fn manifest_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| quoted(v)).flatten()
    })
}
