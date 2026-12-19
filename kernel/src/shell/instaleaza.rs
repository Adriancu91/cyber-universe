//! P6-552 (C-203, PLAN-OS 3.6; Adrian 18 Dec 22:39 "da" for the OS on the Kingston SSD, at the probe): the OS that runs
//! from the stick is put on the computer's own data partition (`/disk`, marked `cyber.rw`), next to what is already there:
//!
//!   instaleaza-os         what it would do; nothing is written
//!   instaleaza-os scrie   does it; only with the stick file `hub/permite-disc` (used up after a good installation)
//!
//! No partition is made, formatted or changed, and none of the files already on the disk is removed or written over,
//! except the files of an OS installed there before. Written: `EFI/BOOT/BOOTX64.EFI` (our starter, P6-553), `EFI/cyber/limine.efi`, `boot/limine/limine.conf`,
//! `boot/kernel`, `boot/initrd.tar`, `VERSIUNE`, `ACTUALIZARE.toml` (if the stick has it), and the files of `config/` the
//! disk does not have (the settings). Keys, tokens, the vault, the hub switches and the lists stay on the stick: whether
//! they may live on the disk is Adrian's decision; the rows at the end name what was left behind.
//!
//! A cut at any moment leaves a disk that either does not start (the firmware goes on to the stick / Windows) or starts a
//! whole OS: every file is first written as `<name>.nou` and read back (SHA-256); then the old starter, if any, goes away,
//! the files get their names, and `EFI/BOOT/BOOTX64.EFI` comes last.

use crate::fs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use cyber_crypto::{sha2::Sha256, Digest};

const FROM: &str = "/usb";
const TO: &str = "/disk";
const STARTER: &str = "EFI/BOOT/BOOTX64.EFI";
/// P6-553: on the disk the first program is ours (`pornitor/`, carried in the initrd): it starts Limine, the one of the
/// version in `boot/` or the one of `boot/vechi/` when the new version does not start.
const OUR_STARTER: &str = "/etc/pornitor.efi";
const LIMINE: &str = "EFI/cyber/limine.efi";
/// Every file of the OS that must be there, in the order they are put in place: `VERSIUNE` first (it says the other
/// files are ours, so a cut installation can be run again), the starter last.
const FILES: [&str; 6] = ["VERSIUNE", "boot/kernel", "boot/initrd.tar", crate::pornire::CONF, LIMINE, STARTER];
const OPTIONAL: &str = "ACTUALIZARE.toml";
const BLOCK: usize = 1 << 20;
/// Free space kept on the disk beyond the OS: room for the two more copies an update needs, and for the reports.
const COPIES: u64 = 3;
const SPARE: u64 = 4 << 20;
const P: &str = "instaleaza-os";

fn at(dir: &str, rel: &str) -> String {
    format!("{}/{}", dir, rel)
}

/// Where a file of the disk comes from.
fn source(rel: &str) -> String {
    match rel {
        STARTER => String::from(OUR_STARTER),
        LIMINE => at(FROM, STARTER),
        _ => at(FROM, rel),
    }
}

fn err(what: &str, e: fs::FsError) -> String {
    format!("{}: {}", what, e.message())
}

/// `instaleaza-os [scrie]`.
pub fn command(args: &[&str]) -> Vec<String> {
    let write = match args {
        [] => false,
        ["scrie"] => true,
        _ => return vec![format!("folosire: {} (doar arata) | {} scrie (cere fisierul hub/{} pe stick)", P, P, super::agentplaca::DISK_KEY)],
    };
    let mut rows = Vec::new();
    if let Err(e) = run(write, &mut rows) {
        rows.push(format!("{}: REFUZAT: {}", P, e));
    }
    rows
}

/// The SHA-256 of `path`, read block by block; with `to`, every block is also written there.
fn pass(path: &str, to: Option<&str>) -> Result<[u8; 32], String> {
    let size = fs::size(path).map_err(|e| err(path, e))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let mut pos = 0u64;
    while pos < size {
        let n = (size - pos).min(BLOCK as u64) as usize;
        let got = fs::read(path, pos, &mut buf[..n]).map_err(|e| err(path, e))?;
        if got == 0 {
            return Err(format!("{}: citire scurta la {}", path, pos));
        }
        h.update(&buf[..got]);
        if let Some(to) = to
            && fs::write(to, pos, &buf[..got]).map_err(|e| err(to, e))? != got
        {
            return Err(format!("{}: discul nu a primit tot blocul", to));
        }
        pos += got as u64;
    }
    let mut d = [0u8; 32];
    h.finish_into(&mut d);
    Ok(d)
}

/// `from` -> `<to>.nou`, read back and compared.
fn copy_new(from: &str, to: &str) -> Result<(), String> {
    let new = format!("{}.nou", to);
    if let Some((dir, _)) = to.rsplit_once('/') {
        fs::create_dirs(dir).map_err(|e| err(dir, e))?;
    }
    let _ = fs::remove(&new); // of a cut installation
    fs::create(&new, Kind::File).map_err(|e| err(&new, e))?;
    let want = pass(from, Some(&new))?;
    fs::flush(&new).map_err(|e| err(&new, e))?;
    if pass(&new, None)? != want {
        return Err(format!("{}: ce am citit inapoi nu e ce am scris", new));
    }
    Ok(())
}

/// `<to>.nou` becomes `to`.
fn into_place(to: &str) -> Result<(), String> {
    if fs::kind(to).is_ok() {
        fs::remove(to).map_err(|e| err(to, e))?;
    }
    fs::rename(&format!("{}.nou", to), to).map_err(|e| err(to, e))?;
    fs::flush(to).map_err(|e| err(to, e))
}

/// The settings (`config/`) the disk does not have yet, never a secret.
fn settings() -> Vec<String> {
    fs::list(&at(FROM, "config"))
        .unwrap_or_default()
        .into_iter()
        .filter(|(n, k)| *k == Kind::File && !crate::proc::rights::is_secret_name(&n.to_ascii_lowercase()))
        .map(|(n, _)| format!("config/{}", n))
        .filter(|f| fs::kind(&at(TO, f)).is_err())
        .collect()
}

/// What of the stick's root is not copied (names only).
fn left_behind() -> Vec<String> {
    let ours = ["EFI", "boot", "VERSIUNE", "ACTUALIZARE.toml", "config", "cyber.rw", "raport"];
    fs::list(FROM)
        .unwrap_or_default()
        .into_iter()
        .filter(|(n, _)| !ours.iter().any(|o| o.eq_ignore_ascii_case(n)) && fs::kind(&at(TO, n)).is_err())
        .map(|(n, k)| if k == Kind::Dir { format!("{}/", n) } else { n })
        .collect()
}

fn run(write: bool, rows: &mut Vec<String>) -> Result<(), String> {
    if fs::started_from_own_disk() {
        return Err(String::from("OS-ul e deja pornit de pe discul propriu; versiunile noi vin cu `actualizeaza`"));
    }
    if !fs::own_disk_writable() || fs::kind(&at(TO, "cyber.rw")).is_err() {
        return Err(String::from("/disk nu e o partitie a discului propriu cu cyber.rw"));
    }
    for f in FILES {
        if fs::kind(&source(f)) != Ok(Kind::File) {
            return Err(format!("{} lipseste", source(f)));
        }
    }
    if fs::kind(&at(FROM, "boot/incercare.txt")).is_ok() {
        return Err(String::from("versiunea de pe stick e in incercare; intai trebuie confirmata"));
    }
    if let Some((run, now)) = crate::versiune::restart_needed() {
        return Err(format!("merge {}, dar pe stick e {}: intai o repornire", run, now));
    }
    let Some(version) = crate::versiune::running() else {
        return Err(String::from("versiunea pornita nu se cunoaste"));
    };
    let there = fs::read_all(&at(TO, "VERSIUNE")).ok().map(|b| String::from(String::from_utf8_lossy(&b).lines().next().unwrap_or("?").trim()));
    if there.is_none() && FILES.iter().any(|f| fs::kind(&at(TO, f)).is_ok()) {
        return Err(String::from("pe disc sunt fisiere de pornire care nu sunt ale OS-ului nostru (fara VERSIUNE); nu scriu peste ele"));
    }
    let mut files: Vec<&str> = Vec::from(FILES);
    if fs::kind(&at(FROM, OPTIONAL)).is_ok() {
        files.insert(1, OPTIONAL);
    }
    let mut total = 0;
    for f in &files {
        total += fs::size(&source(f)).map_err(|e| err(f, e))?;
    }
    let need = total * COPIES + SPARE;
    let free = fs::space(TO).ok().flatten().map(|(_, f)| f).unwrap_or(0);
    let settings = settings();
    rows.push(format!(
        "{}: {} de pe stick pe discul propriu ({}): {} fisiere, {} MiB; liberi {} MiB; pe disc acum: {}",
        P,
        version,
        TO,
        files.len() + settings.len(),
        total >> 20,
        free >> 20,
        there.as_deref().unwrap_or("niciun OS")
    ));
    rows.push(format!("{}: datele de pe disc nu se ating: nicio partitie schimbata, niciun fisier al altcuiva sters", P));
    if free < need {
        return Err(format!("e nevoie de {} MiB liberi (versiunea, copia de intoarcere, una noua)", need >> 20));
    }
    let key = format!("{}/hub/{}", FROM, super::agentplaca::DISK_KEY);
    if !write {
        rows.push(format!("{}: nimic scris; pentru instalare: `{} scrie`, cu fisierul {} pe stick", P, P, key));
        return Ok(());
    }
    if fs::kind(&key) != Ok(Kind::File) {
        return Err(format!("scrie pe disc: fara fisierul {} nu ruleaza; nimic scris", key));
    }
    // 1. Every file whole next to its place; nothing that starts has changed yet.
    let all: Vec<String> = files.iter().map(|f| String::from(*f)).chain(settings.iter().cloned()).collect();
    for f in &all {
        if let Err(e) = copy_new(&source(f), &at(TO, f)) {
            for f in &all {
                let _ = fs::remove(&format!("{}.nou", at(TO, f)));
            }
            return Err(format!("{}; pe disc nu s-a schimbat nimic", e));
        }
        let _ = super::auto::push_safety_clock(120_000);
    }
    rows.push(format!("{}: {} fisiere copiate si recitite, aceleasi sume SHA-256", P, all.len()));
    // 2. Into place, the starter last. The marks of an older OS there go away: its kept version is not ours.
    let place = || -> Result<(), String> {
        if fs::kind(&at(TO, STARTER)).is_ok() {
            fs::remove(&at(TO, STARTER)).map_err(|e| err(STARTER, e))?;
            fs::flush(TO).map_err(|e| err(TO, e))?;
        }
        for f in ["boot/incercare.txt", "boot/vechi/kernel", "boot/vechi/initrd.tar", "boot/vechi/VERSIUNE", "boot/vechi/limine.efi", "boot/vechi/limine.conf", crate::revenire::STARTS] {
            let _ = fs::remove(&at(TO, f));
        }
        for f in all.iter().filter(|f| *f != STARTER) {
            into_place(&at(TO, f))?;
        }
        // The stick may be on "Windows next" (`porneste garda`): the disk's own copy starts the OS.
        crate::pornire::choose(TO, crate::pornire::Choice::OsUnguarded)?;
        into_place(&at(TO, STARTER))?;
        fs::flush(TO).map_err(|e| err(TO, e))
    };
    place().map_err(|e| format!("{}; instalarea nu e intreaga: discul nu porneste, porneste de pe stick si ruleaz-o din nou", e))?;
    rows.push(format!("{}: pe disc: {}", P, crate::pornire::status(TO).trim_start_matches("porneste: ")));
    let left = left_behind();
    if !left.is_empty() {
        rows.push(format!("{}: raman doar pe stick (cheile si listele nu se copiaza singure): {}", P, left.join(", ")));
    }
    let stamp = crate::drivers::rtc::now()
        .map(|t| format!("{:04}{:02}{:02}-{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute))
        .unwrap_or_else(|| String::from("fara-ceas"));
    rows.push(format!("{}: {}", P, super::agentplaca::use_up_disk_key(&at(FROM, "hub"), &stamp).trim()));
    rows.push(format!("{}: GATA: {} e pe discul propriu; calculatorul porneste de pe el cand BIOS-ul il alege (stick-ul ramane de salvare)", P, version));
    Ok(())
}

/// Scenario `instaleaza-os`: from the stick the installation, then (tools/after-instaleaza-os.sh) the same kernel started
/// from the disk it wrote.
#[cfg(feature = "test-instaleaza")]
pub fn self_test() {
    let has = |rows: &[String], t: &str| rows.iter().any(|r| r.contains(t));
    let data = || fs::read_all("/disk/antrenare/date.txt").unwrap_or_default();
    if fs::started_from_own_disk() {
        assert!(crate::versiune::running().as_deref() == Some("os-551 proba"), "test: instalare: versiunea {:?}", crate::versiune::running());
        assert!(data() == b"datele lui Kronos\n", "test: instalare: datele");
        assert!(fs::read_all("/usb/config/settings.toml").is_ok() && fs::kind("/usb/github.token").is_err(), "test: instalare: setarile / tokenul");
        let r = command(&["scrie"]);
        assert!(has(&r, "REFUZAT: OS-ul e deja pornit de pe discul propriu"), "test: instalare: {:?}", r);
        crate::info!("test: instalare: pornit de pe discul instalat, cu versiunea, setarile si datele la loc OK");
        return;
    }
    let key = "/usb/hub/permite-disc";
    let show = command(&[]);
    assert!(has(&show, "niciun OS") && has(&show, "nimic scris"), "test: instalare: {:?}", show);
    let no_key = command(&["scrie"]);
    assert!(has(&no_key, "REFUZAT: scrie pe disc: fara fisierul") && fs::kind("/disk/boot").is_err(), "test: instalare fara cheie: {:?}", no_key);
    let _ = fs::create("/usb/hub", Kind::Dir);
    let put = |p: &str, t: &[u8]| crate::revenire::write_file(p, t).expect("test: instalare: scriere");
    put(key, b"da\n");
    // Somebody else's starter is never written over.
    fs::create_dirs("/disk/EFI/BOOT").expect("test: dosar");
    put("/disk/EFI/BOOT/BOOTX64.EFI", b"al altcuiva");
    let other = command(&["scrie"]);
    assert!(has(&other, "nu sunt ale OS-ului nostru") && fs::read_all("/disk/EFI/BOOT/BOOTX64.EFI").unwrap() == b"al altcuiva", "test: instalare: {:?}", other);
    let _ = fs::remove("/disk/EFI/BOOT/BOOTX64.EFI");
    crate::info!("test: instalare: fara cheie / alt sistem pe disc: refuzat, nimic scris");
    // The stick is on "Windows next"; a cut installation left a piece.
    crate::pornire::choose("/usb", crate::pornire::Choice::Windows).expect("test: porneste windows");
    put("/disk/boot-rest.txt", b"x");
    for round in 1..=2 {
        if round == 2 {
            // As a cut between two files of the first installation leaves it.
            for f in [STARTER, "boot/kernel"] {
                fs::remove(&at(TO, f)).expect("test: instalare taiata");
            }
        }
        put(key, b"da\n");
        let r = command(&["scrie"]);
        for l in &r {
            crate::info!("{}", l);
        }
        assert!(has(&r, "GATA: os-551 proba") && has(&r, "implicit \"Cyber Universe OS\"") && has(&r, "github.token"), "test: instalare {}: {:?}", round, r);
        assert!(fs::kind(key).is_err(), "test: instalare: cheia nu s-a consumat");
        assert!(data() == b"datele lui Kronos\n" && fs::read_all("/disk/boot-rest.txt").unwrap() == b"x", "test: instalare: datele");
        assert!(fs::read_all("/disk/boot/kernel").unwrap() == fs::read_all("/usb/boot/kernel").unwrap(), "test: instalare: nucleul");
        assert!(fs::read_all("/disk/EFI/cyber/limine.efi").unwrap() == fs::read_all("/usb/EFI/BOOT/BOOTX64.EFI").unwrap(), "test: instalare: Limine");
        assert!(fs::read_all("/disk/EFI/BOOT/BOOTX64.EFI").unwrap() == fs::read_all(OUR_STARTER).unwrap(), "test: instalare: pornitorul");
        assert!(fs::kind("/disk/github.token").is_err() && fs::kind("/disk/hub").is_err(), "test: instalare: o cheie copiata");
    }
    crate::info!("test: instalare: de doua ori la rand (si dupa una taiata), cheia de unica folosinta, datele neatinse OK");
}
