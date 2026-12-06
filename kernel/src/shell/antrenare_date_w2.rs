//! P6-383 (C-183 O1, pasul 2b; hub `integrare/kronos/PACHET_OS.md`, block `date` written by cyberspace
//! `unelte/pachet_os.py::sume_date`): `antrenare date-w2 <reteta.json> <radacina>` — checks the W2 training data that
//! a Kronos run reads (the chunk folder, the source map, the tokenizer) against the SHA-256 sums in the recipe's `date`
//! block, before any run in the OS uses them. Read only, on the processor; nothing touches the board.
//!
//! The block (as `sume_date` writes it):
//! `{"bucati": {<name>: {"sha256", "octeti"}}, "director_bucati": <path>, "harta": {"cale", "sha256"},
//!   "tokenizer": {"cale", "sha256"}}` — paths are relative to the cyberspace root, which is `<radacina>` here.
//! `sume_date` lists every file of the chunk folder, so the folder must hold exactly those files: a missing one or an
//! extra one is refused, as is a different size or sum. Paths must be plain relative paths (no `..`, no `\`, no drive).
//! `--proba <dosar>` writes a small data set of the same form there and checks that it is accepted and that a changed
//! byte, a missing chunk, an extra file, another tokenizer, a path with `..` and a recipe without `date` are refused.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use cyber_json::Value;

const USAGE: &str = "folosire: antrenare date-w2 <reteta.json> <radacina> | antrenare date-w2 --proba <dosar>   (verifica datele W2 ale retetei: bucatile, harta, tokenizerul, cu sumele SHA-256 din reteta.json -> date; doar citire, pe procesor)";

pub fn command(args: &[&str]) -> Vec<String> {
    match args {
        ["--proba", d] if d.starts_with('/') => proba(d),
        [r, root] if r.starts_with('/') && root.starts_with('/') => {
            let mut out = Vec::new();
            match check_file(r, root, &mut out) {
                Ok(()) => out.push(format!("antrenare date-w2: {}: DATE BUNE", root)),
                Err(e) => out.push(format!("antrenare date-w2: {}: REFUZAT: {}", root, e)),
            }
            out
        }
        _ => alloc::vec![String::from(USAGE)],
    }
}

/// One file the recipe names: its path under the root, its sum, its size when the recipe gives one.
pub(super) struct Want {
    pub(super) path: String,
    pub(super) sha256: String,
    pub(super) bytes: Option<u64>,
}

/// A plain relative path: segments not empty, not `.` / `..`, no `\`, no `:` (a Windows drive), not absolute.
fn relative(p: &str) -> Result<&str, String> {
    let bad = p.is_empty() || p.starts_with('/') || p.contains('\\') || p.contains(':') || p.split('/').any(|s| s.is_empty() || s == "." || s == "..");
    if bad {
        return Err(format!("cale nepermisa: {}", p));
    }
    Ok(p)
}

fn sum(v: Option<&Value>, what: &str) -> Result<String, String> {
    let s = v.and_then(|x| x.as_str()).ok_or_else(|| format!("{}: lipseste sha256", what))?;
    if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{}: suma stricata", what));
    }
    Ok(s.to_ascii_lowercase())
}

/// Parses the `date` block: the chunk folder, the chunks (sorted by name, as `sume_date` lists them), the map, the
/// tokenizer.
pub(super) fn parse(json: &str) -> Result<(String, Vec<Want>, Want, Want), String> {
    let v = cyber_json::parse_limited(json, 16 << 20).map_err(|e| format!("reteta.json: JSON gresit ({:?})", e))?;
    let d = v.get("date").filter(|d| !d.is_null()).ok_or("reteta.json: lipseste blocul date (pachet facut cu --fara-sume-date?)")?;
    let dir = relative(d.get("director_bucati").and_then(|x| x.as_str()).ok_or("date: lipseste director_bucati")?)?;
    let Some(Value::Object(list)) = d.get("bucati") else {
        return Err(String::from("date: lipseste lista bucati"));
    };
    if list.is_empty() {
        return Err(String::from("date: lista bucati e goala"));
    }
    let mut chunks = Vec::new();
    for (name, b) in list {
        if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
            return Err(format!("date: numele bucatii nu e un nume simplu: {}", name));
        }
        let bytes = b.get("octeti").and_then(|x| x.as_i64()).filter(|x| *x >= 0).ok_or_else(|| format!("date: {}: lipseste octeti", name))?;
        chunks.push(Want { path: format!("{}/{}", dir, name), sha256: sum(b.get("sha256"), name)?, bytes: Some(bytes as u64) });
    }
    chunks.sort_by(|a, b| a.path.cmp(&b.path));
    let one = |k: &str| -> Result<Want, String> {
        let o = d.get(k).ok_or_else(|| format!("date: lipseste {}", k))?;
        let p = relative(o.get("cale").and_then(|x| x.as_str()).ok_or_else(|| format!("date: {}: lipseste cale", k))?)?;
        Ok(Want { path: String::from(p), sha256: sum(o.get("sha256"), k)?, bytes: None })
    };
    Ok((String::from(dir), chunks, one("harta")?, one("tokenizer")?))
}

fn check_file(r: &str, root: &str, out: &mut Vec<String>) -> Result<(), String> {
    let bytes = crate::fs::read_all(r).map_err(|e| format!("nu pot citi {}: {}", r, e.message()))?;
    let json = core::str::from_utf8(&bytes).map_err(|_| String::from("reteta.json nu e text UTF-8"))?;
    check(json, root, out)
}

fn check_one(root: &str, w: &Want, what: &str) -> Result<u64, String> {
    let p = format!("{}/{}", root, w.path);
    let size = crate::fs::size(&p).map_err(|e| format!("{} {} lipseste ({})", what, w.path, e.message()))?;
    if let Some(b) = w.bytes {
        if b != size {
            return Err(format!("{}: marime diferita (asteptat {} octeti, gasit {})", w.path, b, size));
        }
    }
    let got = super::date_bucati::sha256_file(&p, None)?;
    if got != w.sha256 {
        return Err(format!("{}: suma SHA-256 diferita (asteptat {}…, gasit {}…)", w.path, &w.sha256[..12], &got[..12]));
    }
    Ok(size)
}

pub(super) fn check(json: &str, root: &str, out: &mut Vec<String>) -> Result<(), String> {
    let (dir, chunks, map, tok) = parse(json)?;
    // The folder holds exactly the files the recipe lists (sume_date hashes every file in it).
    let folder = format!("{}/{}", root, dir);
    let listed = crate::fs::list(&folder).map_err(|e| format!("dosarul bucatilor {} lipseste ({})", dir, e.message()))?;
    for (n, k) in &listed {
        if *k == crate::fs::Kind::File && !chunks.iter().any(|c| c.path.rsplit('/').next() == Some(n.as_str())) {
            return Err(format!("{}: fisier in plus, nu e in reteta: {}", dir, n));
        }
    }
    let mut total = 0u64;
    for c in &chunks {
        total += check_one(root, c, "bucata")?;
    }
    out.push(format!("antrenare date-w2: {}: {} fisiere, {} octeti, la fel ca in reteta", dir, chunks.len(), total));
    check_one(root, &map, "harta")?;
    out.push(format!("antrenare date-w2: harta {}: suma la fel", map.path));
    check_one(root, &tok, "tokenizerul")?;
    out.push(format!("antrenare date-w2: tokenizerul {}: suma la fel", tok.path));
    Ok(())
}

// --- the probe --------------------------------------------------------------------------------------------------------

const DIR: &str = "lucru/bucati/w2_proba";
const MAP: &str = "lucru/laborator/harta_proba.json";
const TOK: &str = "date/ws/bpe_proba.json";

fn write(root: &str, rel: &str, b: &[u8]) -> Result<(), String> {
    let p = format!("{}/{}", root, rel);
    if let Some(at) = p.rfind('/') {
        crate::fs::create_dirs(&p[..at]).map_err(|e| format!("{}: {}", &p[..at], e.message()))?;
    }
    crate::fs::bucati::write_safe(&p, b).map_err(|e| format!("{}: {}", p, e.message()))
}

/// A recipe with only the `date` block, as `sume_date` writes it, for these files.
fn recipe(dir: &str, chunks: &[(&str, &[u8])], map: &[u8], tok: &[u8]) -> String {
    let h = super::antrenare::sha256_hex;
    let mut s = String::from("{\n \"date\": {\n  \"bucati\": {");
    for (i, (n, b)) in chunks.iter().enumerate() {
        s.push_str(&format!("{}\n   \"{}\": {{\"sha256\": \"{}\", \"octeti\": {}}}", if i == 0 { "" } else { "," }, n, h(b), b.len()));
    }
    s.push_str(&format!(
        "\n  }},\n  \"director_bucati\": \"{}\",\n  \"harta\": {{\"cale\": \"{}\", \"sha256\": \"{}\"}},\n  \"tokenizer\": {{\"cale\": \"{}\", \"sha256\": \"{}\"}}\n }}\n}}\n",
        dir,
        MAP,
        h(map),
        TOK,
        h(tok)
    ));
    s
}

fn proba(d: &str) -> Vec<String> {
    let mut out = Vec::new();
    // Three chunks of different sizes (one over the 1 MiB hashing block), the index, the map, the tokenizer.
    let big: Vec<u8> = (0..(1u32 << 20) + 4099).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    let c1: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
    let c2: Vec<u8> = (0..777u32).map(|i| (i * 7 % 256) as u8).collect();
    let index = b"{\"versiune\": 1, \"proba\": true}\n".to_vec();
    let map = b"{\"surse\": [\"proba\"]}\n".to_vec();
    let tok = b"{\"model\": {\"type\": \"BPE\"}}\n".to_vec();
    let files: [(&str, &[u8]); 4] = [("bucata_00000.bin", &big), ("bucata_00001.bin", &c1), ("bucata_00002.bin", &c2), ("index.json", &index)];
    let setup = || -> Result<(), String> {
        for (n, b) in files.iter() {
            write(d, &format!("{}/{}", DIR, n), b)?;
        }
        write(d, MAP, &map)?;
        write(d, TOK, &tok)
    };
    if let Err(e) = setup() {
        return alloc::vec![format!("antrenare date-w2: proba: PICA: nu s-a scris: {}", e)];
    }
    let good = recipe(DIR, &files, &map, &tok);
    let mut bad = 0usize;
    let mut rows = Vec::new();
    match check(&good, d, &mut rows) {
        Ok(()) => {
            out.extend(rows);
            out.push(String::from("antrenare date-w2: proba: datele bune PRIMITE"));
        }
        Err(e) => {
            bad += 1;
            out.push(format!("antrenare date-w2: proba: datele bune REFUZATE: {}", e));
        }
    }
    // Data that must be refused: what is done, the expected words in the reason.
    let cases: [(&str, &str); 6] = [
        ("un octet schimbat", "suma SHA-256 diferita"),
        ("o bucata lipsa", "lipseste"),
        ("un fisier in plus", "fisier in plus"),
        ("alt tokenizer", "bpe_proba.json: suma SHA-256 diferita"),
        ("o cale cu ..", "cale nepermisa"),
        ("reteta fara date", "lipseste blocul date"),
    ];
    let mut refused = 0usize;
    for (i, (what, why)) in cases.iter().enumerate() {
        let res: Result<Result<(), String>, String> = (|| {
            setup()?;
            let mut json = good.clone();
            match i {
                0 => {
                    let mut f = big.clone();
                    f[(1 << 20) + 17] ^= 1;
                    write(d, &format!("{}/bucata_00000.bin", DIR), &f)?;
                }
                1 => {
                    crate::fs::remove(&format!("{}/{}/bucata_00002.bin", d, DIR)).map_err(|e| String::from(e.message()))?;
                }
                2 => write(d, &format!("{}/bucata_00003.bin", DIR), b"in plus")?,
                3 => write(d, TOK, b"{\"model\": {\"type\": \"alt BPE\"}}\n")?,
                4 => json = recipe("lucru/../bucati/w2_proba", &files, &map, &tok),
                _ => json = String::from("{\"argumente\": {}}"),
            }
            let mut rows = Vec::new();
            let r = check(&json, d, &mut rows);
            if i == 2 {
                crate::fs::remove(&format!("{}/{}/bucata_00003.bin", d, DIR)).map_err(|e| String::from(e.message()))?;
            }
            Ok(r)
        })();
        match res {
            Ok(Err(e)) if e.contains(why) => {
                refused += 1;
                out.push(format!("antrenare date-w2: proba: {} -> REFUZAT ({})", what, e));
            }
            Ok(Err(e)) => out.push(format!("antrenare date-w2: proba: {} -> refuzat din alt motiv: {}", what, e)),
            Ok(Ok(())) => out.push(format!("antrenare date-w2: proba: {} -> PRIMIT (gresit)", what)),
            Err(e) => out.push(format!("antrenare date-w2: proba: {} -> nu s-a scris: {}", what, e)),
        }
    }
    if refused != cases.len() {
        bad += 1;
    }
    // Leave the good data and its recipe on disk, so the command can be tried by hand on them.
    let fin = setup().and_then(|_| write(d, "reteta_proba.json", good.as_bytes()));
    if let Err(e) = fin {
        bad += 1;
        out.push(format!("antrenare date-w2: proba: nu s-a refacut: {}", e));
    }
    out.push(format!("antrenare date-w2: proba: date stricate refuzate {} din {}", refused, cases.len()));
    out.push(String::from(if bad == 0 { "antrenare date-w2: proba: TRECE" } else { "antrenare date-w2: proba: PICA" }));
    out
}
