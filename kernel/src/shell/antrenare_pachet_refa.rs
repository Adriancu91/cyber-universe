//! Pasul 3 al Echipei 25 (hub `echipa-25/e25-integrator/legari/pachet/`): `antrenare pachet-refa <dosar> <harta.json>` —
//! checks a Kronos package without Python: the window list is drawn again HERE, from `reteta.json` and the map of the
//! sources, with `pachet_kronos` (hub `echipa-25/e25-pachete/pachet_kronos/`, the same draws as Kronos's
//! `unelte/pachet_os.py`), and compared byte for byte with the package's `ferestre.bin`. Read only, on the processor.
//! 1. `SHA256SUMS` (`pachet_kronos::verifica_sume`): `FORMAT.md`, `ferestre.bin`, `reteta.json` listed and equal; the
//!    other files it lists (`start_f32.kgr`) are named, not read: `antrenare pachet` checks them;
//! 2. `FORMAT.md` = the tool's fixed text, with `\r\n` (made on Windows) or `\n` (on Linux);
//! 3. the map: its SHA-256 = the recipe's `date.harta.sha256` when the recipe has it; `verificari.toate_ok`;
//! 4. `ferestre.bin` parsed (KFE1), its head = the recipe's, every window inside the sequence; then drawn again and
//!    compared; the recipe's own `sha256` of `FORMAT.md` and `ferestre.bin` checked too.
//! The verdict is `PACHET REFACUT` or `REFUZAT: <why>`. Next to `antrenare pachet`, which reads the windows with
//! Cyber-GPU's parser and the start's keys, and stays as it is.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use pachet_kronos::json::{self, Json};
use pachet_kronos::{Ferestre, Parametri, Randuri, reteta, sha256};

const USAGE: &str = "folosire: antrenare pachet-refa <dosar> <harta.json>   (trage din nou ferestrele pachetului Kronos din reteta si harta, fara Python, si le compara octet cu octet; doar citire, pe procesor)";

pub fn command(args: &[&str]) -> Vec<String> {
    match args {
        [d, h] if d.starts_with('/') && h.starts_with('/') => {
            let mut out = Vec::new();
            match check(d, h, &mut out) {
                Ok(()) => out.push(format!("antrenare pachet-refa: {}: PACHET REFACUT", d)),
                Err(e) => out.push(format!("antrenare pachet-refa: {}: REFUZAT: {}", d, e)),
            }
            out
        }
        _ => alloc::vec![String::from(USAGE)],
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    crate::fs::read_all(path).map_err(|e| format!("nu pot citi {}: {}", path, e.message()))
}

fn text(name: &str, b: &[u8]) -> Result<Json, String> {
    let t = core::str::from_utf8(b).map_err(|_| format!("{} nu e text UTF-8", name))?;
    json::citeste(t).map_err(|e| format!("{}: {}", name, e))
}

/// `a.b.c` of a JSON object.
fn at<'a>(j: &'a Json, path: &[&str]) -> Option<&'a Json> {
    path.iter().try_fold(j, |j, k| j.cheie(k))
}

/// A whole number of the recipe; Python may have written it as `16.0`.
fn whole(j: &Json, path: &[&str]) -> Result<i64, String> {
    match at(j, path) {
        Some(Json::Real(x)) if x.is_finite() && *x == (*x as i64) as f64 => Ok(*x as i64),
        Some(v) => v.ca_i64().ok_or_else(|| format!("reteta.json: {} nu e un intreg", path.join("."))),
        None => Err(format!("reteta.json: lipseste {}", path.join("."))),
    }
}

fn check(d: &str, map_path: &str, out: &mut Vec<String>) -> Result<(), String> {
    // 1. The sums.
    let (format_md, windows, recipe) = (read(&format!("{}/FORMAT.md", d))?, read(&format!("{}/ferestre.bin", d))?, read(&format!("{}/reteta.json", d))?);
    let sums = read(&format!("{}/SHA256SUMS", d))?;
    let files: [(&str, &[u8]); 3] = [("FORMAT.md", &format_md), ("ferestre.bin", &windows), ("reteta.json", &recipe)];
    let others = pachet_kronos::verifica_sume(&sums, &files)?;
    let others = if others.is_empty() { String::new() } else { format!("; necitite aici: {}", others.join(", ")) };
    out.push(format!("antrenare pachet-refa: sumele SHA-256: FORMAT.md, ferestre.bin, reteta.json la fel ca in SHA256SUMS{}", others));
    // 2. The fixed text.
    let lines = if format_md == pachet_kronos::format_md(Randuri::Windows) {
        "\\r\\n, facut pe Windows"
    } else if format_md == pachet_kronos::format_md(Randuri::Linux) {
        "\\n, facut pe Linux"
    } else {
        return Err(String::from("FORMAT.md nu e textul uneltei pachet_os"));
    };
    out.push(format!("antrenare pachet-refa: FORMAT.md = textul uneltei ({})", lines));
    // 3. The map.
    let r = text("reteta.json", &recipe)?;
    let map_bytes = read(map_path)?;
    let map_sum = sha256::sha256_hex(&map_bytes);
    match at(&r, &["date", "harta", "sha256"]).and_then(Json::ca_text) {
        Some(want) if want != map_sum => return Err(format!("harta are alta suma SHA-256 decat in reteta ({}…, reteta {}…)", &map_sum[..12], want.get(..12).unwrap_or(want))),
        Some(_) => out.push(format!("antrenare pachet-refa: harta: suma SHA-256 = cea din reteta ({}…)", &map_sum[..12])),
        None => out.push(format!("antrenare pachet-refa: harta: reteta nu are suma hartii (pachet fara sume de date); harta data are {}…", &map_sum[..12])),
    }
    let map = text(map_path, &map_bytes)?;
    let mix = match at(&r, &["amestec", "text"]) {
        Some(Json::Text(t)) => Some(t.as_str()),
        Some(Json::Nul) | None => None,
        Some(_) => return Err(String::from("reteta.json: amestec.text nu e text")),
    };
    let draw = reteta::tragere_din_harta(&map, mix).map_err(|e| format!("harta: {}", e))?;
    let total = whole(&map, &["simboluri_total"]).map_err(|_| String::from("harta: simboluri_total"))? as u64;
    // 4. The windows: the same numbers as `pachet_os` takes (`argumente`, `setari_model`, `ferestre.pasi`).
    let u32_of = |path: &[&str]| -> Result<u32, String> {
        u32::try_from(whole(&r, path)?).map_err(|_| format!("reteta.json: {} nu incape pe 32 de biti", path.join(".")))
    };
    let seed = whole(&r, &["argumente", "samanta"])?;
    let p = Parametri {
        samanta: u64::try_from(seed).map_err(|_| String::from("reteta.json: samanta negativa"))?,
        pasi: u64::try_from(whole(&r, &["ferestre", "pasi"])?).map_err(|_| String::from("reteta.json: ferestre.pasi"))?,
        adunare: u32_of(&["argumente", "adunare"])?,
        lot: u32_of(&["argumente", "lot"])?,
        context: u32_of(&["setari_model", "context"])?,
        k: u32_of(&["setari_model", "k_bucata"])?,
    };
    let read_back = Ferestre::citeste(&windows).map_err(|e| format!("ferestre.bin: {}", e))?;
    pachet_kronos::verifica_ferestre(&read_back, Some(&p), Some(total)).map_err(|e| format!("ferestre.bin: {}", e))?;
    out.push(format!(
        "antrenare pachet-refa: ferestre.bin: {} pasi x adunare {} x lot {}, context {} + K {}, {} ferestre, toate in sirul de {} simboluri",
        p.pasi,
        p.adunare,
        p.lot,
        p.context,
        p.k,
        read_back.inceputuri.len(),
        total
    ));
    let again = pachet_kronos::ferestre(&p, &draw)?;
    if again.inceputuri != read_back.inceputuri || again.grupe != read_back.grupe {
        let i = (0..again.inceputuri.len()).find(|&i| again.inceputuri.get(i) != read_back.inceputuri.get(i) || again.grupe.get(i) != read_back.grupe.get(i)).unwrap_or(0);
        return Err(format!(
            "ferestrele trase aici nu sunt ale pachetului: prima diferita e fereastra {} (aici {} grupa {}, in pachet {} grupa {})",
            i,
            again.inceputuri.get(i).copied().unwrap_or(-1),
            again.grupe.get(i).copied().unwrap_or(0),
            read_back.inceputuri.get(i).copied().unwrap_or(-1),
            read_back.grupe.get(i).copied().unwrap_or(0)
        ));
    }
    if again.scrie()? != windows {
        return Err(String::from("ferestrele sunt aceleasi, dar ferestre.bin nu e scris octet cu octet ca de unealta"));
    }
    for (name, b) in [("FORMAT.md", &format_md), ("ferestre.bin", &windows)] {
        if let Some(want) = at(&r, &["sha256", name]).and_then(Json::ca_text) {
            if want != sha256::sha256_hex(b) {
                return Err(format!("reteta.json: sha256.{} nu e suma fisierului", name));
            }
        }
    }
    let kind = if mix.is_some() { "pe grupe (amestecul retetei)" } else { "uniform" };
    out.push(format!(
        "antrenare pachet-refa: ferestre.bin tras din nou aici, {}, samanta {}: identic octet cu octet ({} octeti)",
        kind,
        seed,
        windows.len()
    ));
    Ok(())
}
