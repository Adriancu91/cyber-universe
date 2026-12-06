//! Moving the settings to another computer (P6-TUF-76, coada #75 of the TUF lab): one text file with every setting
//! (`key = "value"` lines, as in settings.toml) and the profile picture, checked by a SHA-256 of its lines.
//!   # Setari Cyber Universe - export v1
//!   # facut: 2026-12-05 21:03
//!   # sha256: <64 hex digits of every line after this one, each ending in "\n">
//!   fus_orar = "+2"
//!   ...
//!   poza_profil = "<base64 of profil.bmp>"        (only when there is a picture)
//! Nothing secret leaves: keys with `parola`, `token`, `cheie`, `secret` are left out on export and refused on import
//! (the vault and the keys stay on their computer). On import the whole file is refused when the check fails, the
//! header is not ours, a line is not `key = "value"` or a known key has a value the OS does not know; keys this
//! version does not know (made by a newer one) are taken and named. The import merges: keys of the file replace
//! those of this computer, the others stay; the old file is kept as `settings.toml.inainte-import`.
//! Included with `#[path]` next to `profil.rs`; our own code (SHA-256 from our crypto crate, base64 from our json crate).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_crypto::sha2::Sha256;
use cyber_json::base64;
use cyber_user::settings;

pub const HEADER: &str = "# Setari Cyber Universe - export v1";
/// The key of the profile picture (not a settings key: it becomes `profil.bmp`).
pub const PICTURE_KEY: &str = "poza_profil";
/// Where `settings export` writes and the window's import looks, the stick first.
pub const DEFAULT_PATHS: [&str; 2] = ["/usb/setari-cyber.txt", "/disk/setari-cyber.txt"];
/// Words that mark a secret: such keys never leave and are never taken.
const SECRET_WORDS: [&str; 4] = ["parola", "token", "cheie", "secret"];
/// The longest value taken (the picture apart).
const MAX_VALUE: usize = 200;
/// The settings text after a merge is built in a buffer this big.
const TEXT_MAX: usize = 16 * 1024;

/// The values the OS knows for some keys; any other value of these keys is refused.
const KNOWN: [(&str, &[&str]); 10] = [
    ("tastatura", &["us", "ro"]),
    ("tema", &["intunecat", "luminos"]),
    ("text", &["normal", "mare"]),
    ("putere", &["economic", "echilibrat", "performanta"]),
    ("actualizari_securitate", &["automat", "intreaba"]),
    ("actualizari_mari", &["intreaba", "oprit"]),
    ("blocare_dupa", &["0", "5", "10", "15", "30", "60"]),
    ("culoare_profil", &["albastru", "verde", "portocaliu", "mov", "rosu", "gri"]),
    ("salut", &["da", "nu"]),
    ("profil_panou", &["da", "nu"]),
];
/// Keys the OS reads (the rest are taken but named as unknown).
const OTHER_KEYS: [&str; 4] = ["fus_orar", "nume", "poza", "git_autor"];

fn secret(key: &str) -> bool {
    SECRET_WORDS.iter().any(|w| key.contains(w))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// `key = "value"` -> (key, value); None for anything else.
fn pair(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once('=')?;
    let (k, v) = (k.trim(), v.trim());
    let ok_key = !k.is_empty() && k.len() <= 40 && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    (ok_key && v.len() >= 2 && v.starts_with('"') && v.ends_with('"')).then(|| (k, &v[1..v.len() - 1]))
}

/// Why `value` is not taken for `key`; None = fine.
fn bad_value(key: &str, value: &str) -> Option<String> {
    if value.contains('"') || value.contains('\n') || value.contains('\r') {
        return Some(String::from("ghilimele sau rand nou in valoare"));
    }
    if value.len() > MAX_VALUE {
        return Some(format!("valoare prea lunga ({} octeti)", value.len()));
    }
    if let Some((_, values)) = KNOWN.iter().find(|(k, _)| *k == key)
        && !values.contains(&value)
    {
        return Some(format!("\"{}\" nu e una din: {}", value, values.join(", ")));
    }
    if key == "fus_orar" {
        let n: Option<i32> = value.trim_start_matches('+').parse().ok();
        if !n.is_some_and(|n| (-12..=14).contains(&n)) {
            return Some(format!("fus orar \"{}\" (trebuie intre -12 si +14)", value));
        }
    }
    None
}

/// The export file of settings `text` and the profile picture file (`profil.bmp`'s bytes), made at `when`.
pub fn export_text(text: &str, picture: Option<&[u8]>, when: &str) -> (String, usize) {
    let mut body = String::new();
    let mut keys = 0;
    for line in text.lines() {
        let Some((k, v)) = pair(line) else { continue };
        if secret(k) || k == PICTURE_KEY || bad_value(k, v).is_some() {
            continue;
        }
        body.push_str(&format!("{} = \"{}\"\n", k, v));
        keys += 1;
    }
    if let Some(p) = picture {
        body.push_str(&format!("{} = \"{}\"\n", PICTURE_KEY, base64::encode(p)));
    }
    let out = format!("{}\n# facut: {}\n# sha256: {}\n{}", HEADER, when, hex(&Sha256::digest(body.as_bytes())), body);
    (out, keys)
}

/// A checked export file.
pub struct Checked {
    /// (key, value) in the file's order, the picture apart.
    pub pairs: Vec<(String, String)>,
    /// `profil.bmp`'s bytes, when the file has a picture.
    pub picture: Option<Vec<u8>>,
    /// Keys this version does not read (taken anyway).
    pub unknown: Vec<String>,
    pub made: String,
}

/// Checks an export file; Err = why it is refused (nothing is taken then).
pub fn check(data: &[u8], picture_ok: impl Fn(&[u8]) -> bool) -> Result<Checked, String> {
    let text = core::str::from_utf8(data).map_err(|_| String::from("nu e text UTF-8"))?;
    let mut lines = text.split_inclusive('\n');
    if lines.next().map(|l| l.trim_end()) != Some(HEADER) {
        return Err(format!("nu e un export de setari (primul rand trebuie sa fie \"{}\")", HEADER));
    }
    let made = lines.next().and_then(|l| l.trim_end().strip_prefix("# facut: ")).unwrap_or("").to_string();
    let want = lines.next().and_then(|l| l.trim_end().strip_prefix("# sha256: ")).ok_or_else(|| String::from("lipseste randul # sha256"))?.to_string();
    let body: String = lines.collect();
    if hex(&Sha256::digest(body.as_bytes())) != want {
        return Err(String::from("verificarea SHA-256 nu se potriveste: fisierul e stricat sau schimbat de mana"));
    }
    let mut out = Checked { pairs: Vec::new(), picture: None, unknown: Vec::new(), made };
    for (n, line) in body.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = pair(line) else { return Err(format!("randul {} nu e cheie = \"valoare\"", n + 4)) };
        if secret(k) {
            return Err(format!("cheia {} pare secreta; secretele nu se muta asa", k));
        }
        if k == PICTURE_KEY {
            let bytes = base64::decode(v).ok_or_else(|| String::from("poza profilului: base64 gresit"))?;
            if !picture_ok(&bytes) {
                return Err(String::from("poza profilului nu e o poza de profil (96 x 96)"));
            }
            out.picture = Some(bytes);
            continue;
        }
        if let Some(why) = bad_value(k, v) {
            return Err(format!("{}: {}", k, why));
        }
        if out.pairs.iter().any(|(pk, _)| pk == k) {
            return Err(format!("cheia {} apare de doua ori", k));
        }
        let known = KNOWN.iter().any(|(kk, _)| *kk == k) || OTHER_KEYS.contains(&k) || k.starts_with("pornire_") || k.starts_with("seif_");
        if !known {
            out.unknown.push(k.to_string());
        }
        out.pairs.push((k.to_string(), v.to_string()));
    }
    Ok(out)
}

/// What the import changes on this computer: (key, old value or "-", new value); and how many stay the same.
pub fn changes(current: &str, c: &Checked) -> (Vec<(String, String, String)>, usize) {
    let mut changed = Vec::new();
    let mut same = 0;
    for (k, v) in &c.pairs {
        match settings::value(current, k) {
            Some(old) if old == v => same += 1,
            old => changed.push((k.clone(), old.unwrap_or("-").to_string(), v.clone())),
        }
    }
    (changed, same)
}

/// The settings text after the import: `current` with every key of the file set.
pub fn merged(current: &str, c: &Checked) -> Result<String, String> {
    let mut text = if current.is_empty() { String::from("# Setarile Cyber Universe (importate)\n") } else { current.to_string() };
    let mut out = alloc::vec![0u8; TEXT_MAX];
    for (k, v) in &c.pairs {
        let n = settings::with(&text, k, v, &mut out).ok_or_else(|| String::from("setarile nu incap"))?;
        text = String::from(core::str::from_utf8(&out[..n]).unwrap_or(""));
    }
    Ok(text)
}

/// Writes `data` to `path` (replacing it); the bytes written or the error.
pub fn write_file(path: &str, data: &[u8]) -> Result<(), i64> {
    let _ = cyber_user::remove(path);
    let r = cyber_user::create(path, false);
    let fd = if r < 0 { r } else { cyber_user::open(path) };
    if fd < 0 {
        return Err(fd);
    }
    let n = cyber_user::write(fd as u64, data);
    cyber_user::close(fd);
    if n == data.len() as i64 { Ok(()) } else { Err(if n < 0 { n } else { -10 }) }
}

/// The whole file at `path` (at most `max` bytes).
pub fn read_file(path: &str, max: usize) -> Option<Vec<u8>> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut buf = alloc::vec![0u8; 16 * 1024];
    loop {
        let n = cyber_user::read(fd, &mut buf);
        if n <= 0 || out.len() + n as usize > max {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    cyber_user::close(fd);
    Some(out)
}

/// The whole settings file of this computer (as `settings::read` finds it), or "" when there is none.
pub fn current_text() -> String {
    for (_, path) in settings::PATHS {
        if let Some(d) = read_file(path, TEXT_MAX) {
            return String::from_utf8_lossy(&d).into_owned();
        }
    }
    String::new()
}

/// Keeps the current settings file as `settings.toml.inainte-import` next to it; the copy's path, if any.
pub fn keep_old() -> Option<String> {
    for (_, path) in settings::PATHS {
        if let Some(d) = read_file(path, TEXT_MAX) {
            let old = format!("{}.inainte-import", path);
            return write_file(&old, &d).ok().map(|_| old);
        }
    }
    None
}
