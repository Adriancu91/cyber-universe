//! Echipa 25, runda de la 16:22 (hub `echipa-25/e25-integrator/legari/aduna-pachet/`): `antrenare aduna-pachet` — the
//! package of a night made of two folders, in the OS, without Python or Windows. The same as `aduna_pachet` of
//! `e25-pachete` (hub `echipa-25/e25-pachete/FORMAT.md` §37, `pachet_kronos::aduna`): for the B arm's night Kronos gives
//! only the files that change (`reteta.json`, the 16 x 768 start, `SHA256SUMS`); the others (`ferestre.bin`, `index.json`,
//! `FORMAT.md`) stay those of the old package, already on the stick.
//!
//!   antrenare aduna-pachet <vechi> <nou> <iesire> [--minute M] [--forma LxE] [--start SHA] [--ferestre SHA] [--pasi N]
//!                          [--vocabular V]
//!
//! Each folder is a path `/...` or a name = `/usb/antrenare/pachete/<nume>` (as `copiaza-pachet <nume>`, so the result can
//! be put on the own disk with `antrenare copiaza-pachet <iesire>` afterwards). `--forma` is 16x768 when not given (the B
//! arm), the vocabulary the board's (16384), as the Linux program.
//! 1. Both folders are read (read only) and `pachet_kronos::aduna::planifica` decides what is taken from where (the new
//!    `SHA256SUMS` decides); then the package so made is judged with `noapte::verifica` (the same as
//!    `antrenare verifica-pachet`) **before anything is written**. Any refusal: nothing written.
//! 2. `<iesire>` is new or empty, not one of the two folders (nor inside one, nor around one), and not the night's own
//!    folder `/disk/antrenare/pachet` (only `copiaza-pachet` writes there); its volume must have room for all the bytes.
//! 3. Every file goes to `<nume>.incomplet` (never over a file), its SHA-256 computed from the bytes written, then it is
//!    read back from the disk and summed again; only then it gets its name. `SHA256SUMS` is written LAST (the Linux
//!    program writes in name order): a copy cut halfway never looks like a package.
//! 4. The written folder is judged once more, from the disk, and must hold exactly the chosen files, byte for byte.
//! Nothing is removed and nothing is written over: a copy cut halfway leaves `<nume>.incomplet`, and the folder fails.
//! The library's sentences are printed without the Romanian diacritics (the console's font), nothing else changed.

use super::antrenare_verifica_pachet::{self as vp, FileOnDisk};
use crate::fs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use cyber_crypto::{sha2::Sha256, Digest};
use pachet_kronos::aduna::{planifica, Sursa};

const P: &str = "antrenare aduna-pachet";
const BLOCK: usize = 1 << 20;
const USAGE: &str = "folosire: antrenare aduna-pachet <vechi> <nou> <iesire> [--minute M] [--forma LxE] [--start SHA] [--ferestre SHA] [--pasi N] [--vocabular V]   (pachetul unei nopti din dosarul vechi + fisierele noi ale lui Kronos; un nume = /usb/antrenare/pachete/<nume>; implicit --forma 16x768; nimic scris la un refuz)";

/// `antrenare aduna-pachet ...`.
pub fn command(args: &[&str]) -> Vec<String> {
    let mut expect = vp::default_expect();
    let mut shape_given = false;
    let mut folders: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if let Some(r) = vp::option(args[i], args.get(i + 1).copied(), &mut expect) {
            if let Err(e) = r {
                return vec![format!("{}: REFUZAT: {}", P, e)];
            }
            shape_given |= args[i] == "--forma";
            i += 2;
            continue;
        }
        match vp::folder_arg(args[i]) {
            Some(f) if folders.len() < 3 => folders.push(f),
            _ => return vec![String::from(USAGE)],
        }
        i += 1;
    }
    if folders.len() != 3 {
        return vec![String::from(USAGE)];
    }
    if !shape_given {
        expect.forma = Some((16, 768));
    }
    let mut out = Vec::new();
    match gather(&folders[0], &folders[1], &folders[2], expect, &mut out) {
        Ok(_) => {}
        Err(e) => out.push(format!("{}: REFUZAT: {}", P, e)),
    }
    out
}

/// `a` is `b`, or one holds the other (paths as given; `same_place` also catches `/usb` = `/usb2` when started from
/// the own disk).
fn mixed(a: &str, b: &str) -> bool {
    let (x, y) = (a.trim_end_matches('/'), b.trim_end_matches('/'));
    let inside = |p: &str, q: &str| p.eq_ignore_ascii_case(q) || (p.len() > q.len() && p[..q.len()].eq_ignore_ascii_case(q) && p.as_bytes()[q.len()] == b'/');
    inside(x, y) || inside(y, x) || fs::vfs::same_place(x, y)
}

/// Copies `from` to `to` (which must not be there), with the SHA-256 of the bytes written.
fn copy(from: &str, to: &str, size: u64, buf: &mut [u8]) -> Result<String, String> {
    let e = |what: &str, x: fs::FsError| format!("{}: {}", what, x.message());
    if fs::kind(to).is_ok() {
        return Err(format!("{} exista deja: nu scriu peste el", to));
    }
    fs::create(to, Kind::File).map_err(|x| e(to, x))?;
    let mut h = Sha256::new();
    let mut at = 0u64;
    while at < size {
        let n = core::cmp::min(buf.len() as u64, size - at) as usize;
        let got = match fs::read(from, at, &mut buf[..n]) {
            Ok(0) => return Err(format!("{}: s-a terminat la {} din {} octeti", from, at, size)),
            Ok(g) => g,
            Err(x) => return Err(e(from, x)),
        };
        h.update(&buf[..got]);
        match fs::write(to, at, &buf[..got]) {
            Ok(w) if w == got => {}
            Ok(_) => return Err(format!("{}: discul nu a primit tot blocul (plin?)", to)),
            Err(x) => return Err(e(to, x)),
        }
        at += got as u64;
    }
    let mut d = [0u8; 32];
    h.finish_into(&mut d);
    Ok(vp::hex(&d))
}

/// Ok(true) = BUN (the folder is written and good); Ok(false) = refused (the lines are in `out`); Err = cannot go on.
fn gather(old: &str, new: &str, dest: &str, expect: pachet_kronos::noapte::Asteptari, out: &mut Vec<String>) -> Result<bool, String> {
    let t0 = vp::now_ms();
    out.push(format!("{}: vechi {} + nou {} -> {}", P, old, new, dest));
    // where it may write
    let mut refuse_dest: Vec<String> = Vec::new();
    for d in [old, new] {
        if mixed(dest, d) {
            refuse_dest.push(format!("iesirea {} e (sau sta in) {}, ori invers: alege un dosar separat", dest, d));
        }
    }
    if mixed(old, new) {
        refuse_dest.push(String::from("dosarul vechi si cel nou sunt acelasi dosar (sau unul sta in celalalt)"));
    }
    let night = super::antrenare_copiaza_pachet::DEST;
    if mixed(dest, night) {
        refuse_dest.push(format!("iesirea {} e dosarul noptii ({}): acolo scrie doar `antrenare copiaza-pachet`; alege alt dosar si copiaza-l dupa", dest, night));
    }
    match fs::kind(dest) {
        Ok(Kind::Dir) => match fs::list(dest) {
            Ok(l) if l.iter().any(|(n, _)| n != "." && n != "..") => {
                // a copy that was cut leaves whole files and one `.incomplet`: say so, the folder cannot be continued
                let cut = l.iter().find(|(n, _)| n.ends_with(".incomplet"));
                let why = cut.map_or(String::new(), |(n, _)| format!(" (are {}, dintr-o copie taiata de dinainte: alege alt dosar)", n));
                refuse_dest.push(format!("iesirea {} exista si nu e goala: nu scriu peste nimic{}", dest, why))
            }
            Ok(_) => {}
            Err(x) => refuse_dest.push(format!("iesirea {}: {}", dest, x.message())),
        },
        Ok(Kind::File) => refuse_dest.push(format!("iesirea {} exista si nu e un dosar", dest)),
        Err(_) => {}
    }
    // read both folders and plan
    let (old_files, _old_subdirs, _) = vp::read_folder(old).map_err(|e| format!("dosarul vechi {}: {}", old, e))?;
    let (new_files, new_subdirs, _) = vp::read_folder(new).map_err(|e| format!("dosarul nou {}: {}", new, e))?;
    let sums_of = |l: &[FileOnDisk]| l.iter().find(|f| f.f.nume == "SHA256SUMS").and_then(|f| fs::read_all(&f.path).ok());
    let (so, sn) = (sums_of(&old_files), sums_of(&new_files));
    let fo: Vec<_> = old_files.iter().map(|f| f.f.clone()).collect();
    let fnw: Vec<_> = new_files.iter().map(|f| f.f.clone()).collect();
    let plan = planifica(&fo, so.as_deref(), &fnw, sn.as_deref(), &new_subdirs);
    let chosen: Vec<FileOnDisk> = plan
        .fisiere
        .iter()
        .filter_map(|(n, s)| if *s == Sursa::Nou { &new_files } else { &old_files }.iter().find(|f| f.f.nume == *n).cloned())
        .collect();
    out.push(format!("{}: Planul:", P));
    for (n, s) in &plan.fisiere {
        out.push(format!("{}:   {:<6} {}", P, if *s == Sursa::Nou { "nou" } else { "vechi" }, n));
    }
    if !plan.lasate.is_empty() {
        out.push(format!("{}:   (din dosarul vechi raman neatinse si nu intra: {})", P, plan.lasate.join(", ")));
    }
    for b in &plan.bune {
        out.push(format!("{}:   bun    {}", P, vp::plain(b)));
    }
    for b in plan.refuzuri.iter().chain(&refuse_dest) {
        out.push(format!("{}:   REFUZ  {}", P, vp::plain(b)));
    }
    if !plan.bun() || !refuse_dest.is_empty() {
        out.push(format!("{}: REFUZAT: {} motive (mai sus). N-am scris nimic.", P, plan.refuzuri.len() + refuse_dest.len()));
        return Ok(false);
    }
    let (l, w) = expect.forma.unwrap_or((0, 0));
    out.push(format!("{}: Verificarea pachetului, inainte de copiere (forma ceruta {} x {}):", P, l, w));
    let r = vp::judge(&chosen, Vec::new(), expect.clone())?;
    vp::lines(P, &r, out);
    if !r.bun() {
        out.push(format!("{}: REFUZAT: {} motive (mai sus). N-am scris nimic.", P, r.refuzuri.len()));
        return Ok(false);
    }
    // room on the destination's volume (the parent, when the folder is not there yet)
    let need: u64 = chosen.iter().map(|f| f.f.marime).sum();
    let parent = match dest.rfind('/') {
        Some(0) | None => "/",
        Some(k) => &dest[..k],
    };
    let probe = if fs::kind(dest).is_ok() { dest } else { parent };
    if let Ok(Some((_, free))) = fs::space(probe) {
        if free < need + (1 << 20) {
            out.push(format!("{}:   REFUZ  pe volumul lui {} sunt liberi {} MiB, pachetul cere {} MiB", P, dest, free >> 20, (need >> 20) + 1));
            out.push(format!("{}: REFUZAT: 1 motive (mai sus). N-am scris nimic.", P));
            return Ok(false);
        }
    }
    // the copy: SHA256SUMS last
    let e = |what: &str, x: fs::FsError| format!("{}: {}", what, x.message());
    fs::create_dirs(dest).map_err(|x| e(dest, x))?;
    let mut order: Vec<&FileOnDisk> = chosen.iter().filter(|f| f.f.nume != "SHA256SUMS").collect();
    order.extend(chosen.iter().filter(|f| f.f.nume == "SHA256SUMS"));
    let mut buf = vec![0u8; BLOCK];
    for fd in order {
        let target = format!("{}/{}", dest, fd.f.nume);
        let tmp = format!("{}.incomplet", target);
        let s = copy(&fd.path, &tmp, fd.f.marime, &mut buf).map_err(|m| format!("{} (copia ramane ca {})", m, tmp))?;
        fs::flush(dest).map_err(|x| e("golirea discului", x))?;
        let (s2, _) = vp::sum(&tmp, fd.f.marime, None)?;
        if s != fd.f.sha256 || s2 != fd.f.sha256 {
            out.push(format!("{}:   REFUZ  {}: copia are alta suma ({}... / {}..., sursa {}...); ramane ca {}", P, fd.f.nume, &s[..12], &s2[..12], &fd.f.sha256[..12], tmp));
            out.push(format!("{}: REFUZAT: copia nu e la octet. Dosarul {} nu e bun.", P, dest));
            return Ok(false);
        }
        if fs::kind(&target).is_ok() {
            out.push(format!("{}:   REFUZ  {} a aparut intre timp in iesire: nu scriu peste el; copia ramane ca {}", P, target, tmp));
            out.push(format!("{}: REFUZAT: dosarul {} nu e bun.", P, dest));
            return Ok(false);
        }
        fs::rename(&tmp, &target).map_err(|x| e(&target, x))?;
        fs::flush(dest).map_err(|x| e("golirea discului", x))?;
        out.push(format!("{}:   copiat {} ({} octeti, {}...)", P, fd.f.nume, fd.f.marime, &fd.f.sha256[..16]));
    }
    // the second judgement, from the disk
    out.push(format!("{}: Verificarea dosarului scris ({}):", P, dest));
    let (written, sub, _) = vp::read_folder(dest)?;
    let r2 = vp::judge(&written, sub, expect)?;
    vp::lines(P, &r2, out);
    let same = written.len() == chosen.len()
        && written.iter().zip(&chosen).all(|(x, y)| x.f.nume == y.f.nume && x.f.sha256 == y.f.sha256 && x.f.marime == y.f.marime);
    if !same {
        out.push(format!("{}:   REFUZ  dosarul scris nu are exact fisierele alese, la octet", P));
    }
    if r2.bun() && same {
        out.push(format!(
            "{}: BUN: {} fisiere puse laolalta, la octet, in {} ms; dosarul se poate folosi pentru noapte (pe disc: antrenare copiaza-pachet {})",
            P,
            written.len(),
            vp::now_ms().saturating_sub(t0),
            dest
        ));
        Ok(true)
    } else {
        out.push(format!("{}: REFUZAT: dosarul scris nu trece. Nu-l folosi pentru noapte.", P));
        Ok(false)
    }
}
