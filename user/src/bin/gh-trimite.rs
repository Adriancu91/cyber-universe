//! gh-trimite <fisier> <proprietar/depozit> <cale> [mesaj...]: puts a file from Cyber Universe into a GitHub repository
//! (P6-09) through the REST API "contents": GET the file first (if it exists: its `sha`, and nothing is sent when the
//! content is already the same), then PUT with the content in base64, the commit message and that `sha`. The commit is
//! made by the owner of the token.
//!
//! The token (fine-grained, "Contents: Read and write" for the chosen repository) is one line in /usb/github.token; it is
//! never printed. /etc/github.conf (optional, `name = value`) can change: host, port, address (connect there instead of
//! resolving the host — tests only), token (the token file), hub (where `--rapoarte` sends). Exit code 0 = on GitHub (sent
//! or already the same), 1 = not.
//!
//! `gh-trimite --rapoarte [dosar]` (C-84 item 1, P6-61): sends every report from /usb/raport that is not yet in its list
//! `trimise.txt` to the hub (`Adriancu91/Cyber-hub`, `rezultate/os-automat/<date>/<name>`), so Adrian no longer copies
//! files in Windows. Without a token it says so and the reports stay on the stick (exit code 2). A `.txt` report over
//! 1 MiB (the board journal of a long run) goes shortened: its start and its end, with a line that says what is missing.
//!
//! `gh-trimite --live <fisier> <live/...>` (P6-109, C-159 the live channel): always the hub, always the branch `os/live`
//! (made from main when missing), only under `live/`, and never over a different existing file (the same content again =
//! nothing to do, so a retry after a cut connection is safe).
//!
//! `gh-trimite --nota <text...>` (P6-475, C-198 4.6): a note written from the OS, a new file in the hub under
//! `integrare/cyber-universe/note-os/` (never written over another note).
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_json::{Value, base64};
use cyber_user::println;

cyber_user::entry!(main);
cyber_user::heap!(12 * 1024 * 1024);

#[path = "../http_client.rs"]
mod http_client;
use http_client::read_file;
#[path = "../github.rs"]
mod github;
use github::{Config, config, encode_path, valid_path, valid_repo};

/// The largest file sent (the contents API is meant for files up to about 1 MiB).
const MAX_FILE: usize = 1024 * 1024;
/// P6-499: what is kept of a longer text report: this much from its start and from its end (whole lines).
const KEEP_START: usize = 256 * 1024;
const KEEP_END: usize = 704 * 1024;
const MAX_ANSWER: usize = 4 * 1024 * 1024;

fn main() -> i64 {
    if cyber_user::acasa::guest() {
        println!("gh-trimite: mod musafir: nimic nu se trimite");
        return 1;
    }
    let mut args: Vec<&str> = cyber_user::args().skip(1).collect();
    // F8 (P6-61 step 4): `--ramura os/<nume>` = the commit goes on that branch (made from main when missing), never main.
    let mut branch = None;
    if let Some(i) = args.iter().position(|a| *a == "--ramura") {
        let Some(b) = args.get(i + 1).copied() else {
            println!("gh-trimite: --ramura cere un nume (os/<nume>)");
            return 1;
        };
        if !valid_branch(b) {
            println!("gh-trimite: ramura {} refuzata: doar ramuri os/<nume> (litere, cifre, - _ . /), niciodata main", b);
            return 1;
        }
        branch = Some(b);
        args.drain(i..i + 2);
    }
    if args.first() == Some(&"--live") {
        let (Some(file), Some(dest), None) = (args.get(1).copied(), args.get(2).copied(), args.get(3)) else {
            println!("folosire: gh-trimite --live <fisier> <live/...>");
            return 1;
        };
        if !dest.starts_with("live/") || !valid_path(dest) {
            println!("gh-trimite: {}: canalul viu scrie doar sub live/", dest);
            return 1;
        }
        let c = config();
        let message = format!("cyber-universe: canalul viu {}", dest);
        let r = load(file).and_then(|data| {
            let token = read_token(&c).ok_or_else(|| format!("lipseste tokenul GitHub (un rand in {})", c.token))?;
            ensure_branch(&c, &token, &c.hub, "os/live")?;
            // P6-129 (C-159 step 3): the heartbeat `live/<sesiune>/puls.json` is rewritten; P6-144 (C-158 point 9): so are
            // the two files of the phone state, `live/telefon/stare.md` and `live/telefon/ecran.png`.
            let only_new = !(dest.ends_with("/puls.json") || dest == "live/telefon/stare.md" || dest == "live/telefon/ecran.png");
            put_on(&c, &token, &c.hub, dest, &data, &message, Some("os/live"), only_new)
        });
        return match r {
            Ok(()) => 0,
            Err(e) => {
                println!("gh-trimite: {}", e);
                1
            }
        };
    }
    if args.first() == Some(&"--rapoarte") {
        return reports(&config(), args.get(1).copied().unwrap_or(REPORTS_DIR));
    }
    // C-104 (P6-73): `--raspuns <fisier> K-<nr>` = the answer to one hub command, in the hub (`hub =` from
    // /etc/github.conf), always at `integrare/cyber-universe/raspunsuri/K-<nr>.txt`; no other path is possible here.
    if args.first() == Some(&"--raspuns") {
        let (Some(file), Some(id)) = (args.get(1).copied(), args.get(2).copied()) else {
            println!("folosire: gh-trimite --raspuns <fisier> K-<nr>");
            return 1;
        };
        if !valid_order_id(id) {
            println!("gh-trimite: ID invalid: {} (forma: K-<cifre>)", id);
            return 1;
        }
        let c = config();
        let dest = format!("{}{}.txt", ANSWERS_DIR, id);
        let message = format!("cyber-universe: raspunsul OS la {} (hub asculta)", id);
        return match run(&c, file, &c.hub, &dest, &message, None) {
            Ok(()) => 0,
            Err(e) => {
                println!("gh-trimite: {}", e);
                1
            }
        };
    }
    // P6-351 step 3: `--coada-stare <fisier>` = the OS's test-queue state, always the hub (`hub =` from /etc/github.conf),
    // always `placa/coada-os-stare.md` (the one hub file the OS writes for its queue); no other path is possible here.
    if args.first() == Some(&"--coada-stare") {
        let Some(file) = args.get(1).copied() else {
            println!("folosire: gh-trimite --coada-stare <fisier>");
            return 1;
        };
        let c = config();
        return match run(&c, file, &c.hub, QUEUE_STATE, "cyber-universe: starea cozii de teste OS", None) {
            Ok(()) => 0,
            Err(e) => {
                println!("gh-trimite: {}", e);
                1
            }
        };
    }
    // P6-463 (C-200): `--urgenta <fisier>` = the emergency-stop file with the OS's answers on its lines, always the hub
    // (`hub =` from /etc/github.conf), always `live/urgenta.md` on main (the centre writes the requests there, the OS only
    // rewrites the state of its lines, as on the agent's channel); no other path is possible here.
    if args.first() == Some(&"--urgenta") {
        let Some(file) = args.get(1).copied() else {
            println!("folosire: gh-trimite --urgenta <fisier>");
            return 1;
        };
        let c = config();
        return match run(&c, file, &c.hub, EMERGENCY, "cyber-universe: oprirea de urgenta, raspunsul OS (C-200)", None) {
            Ok(()) => 0,
            Err(e) => {
                println!("gh-trimite: {}", e);
                1
            }
        };
    }
    // P6-475 (C-198 4.6): `--nota <text...>` = a note written from the OS, always the hub (`hub =` from /etc/github.conf),
    // always a new file `integrare/cyber-universe/note-os/AAAA-LL-ZZ_HHMMSS.md` (the board's clock, UTC); a name already
    // taken by another note gets `-2` … `-9`, never written over. The same note sent again = nothing new.
    if args.first() == Some(&"--nota") {
        let text = args[1..].join(" ");
        return match note(&config(), text.trim()) {
            Ok(()) => 0,
            Err(e) => {
                println!("gh-trimite: nota: {}", e);
                1
            }
        };
    }
    if args.len() < 3 {
        println!("folosire: gh-trimite <fisier> <proprietar/depozit> <cale in depozit> [mesaj]");
        println!("          gh-trimite --ramura os/<nume> <fisier> <proprietar/depozit> <cale>   (commit pe ramura os/..., nu pe main)");
        println!("          gh-trimite --rapoarte [dosar]   (rapoartele noi din {} -> hub, rezultate/os-automat/<data>/)", REPORTS_DIR);
        println!("          gh-trimite --raspuns <fisier> K-<nr>   (raspunsul la o comanda din hub -> {}K-<nr>.txt)", ANSWERS_DIR);
        println!("          gh-trimite --coada-stare <fisier>   (starea cozii de teste OS -> {})", QUEUE_STATE);
        println!("          gh-trimite --urgenta <fisier>   (raspunsul OS la oprirea de urgenta -> {})", EMERGENCY);
        println!("          gh-trimite --nota <text>   (o nota scrisa din OS -> {}/<data>.md)", NOTES_DIR);
        println!("  exemplu: gh-trimite /disk/note.txt Adriancu91/cyber-universe note/azi.txt   (token in /usb/github.token)");
        return 1;
    }
    let message = if args.len() > 3 { args[3..].join(" ") } else { format!("Din Cyber Universe: {}", args[2]) };
    match run(&config(), args[0], args[1], args[2], &message, branch) {
        Ok(()) => 0,
        Err(e) => {
            println!("gh-trimite: {}", e);
            1
        }
    }
}

/// P6-351: the OS's queue state in the hub (written only by the OS; the centre writes `placa/coada-os.md`).
const QUEUE_STATE: &str = "placa/coada-os-stare.md";
/// P6-463 (C-200): the emergency-stop file (the centre writes the requests, the OS only the state of its lines).
const EMERGENCY: &str = "live/urgenta.md";

/// P6-475: the hub folder of the notes written from the OS (the same as `gh-ia --hub note` reads).
const NOTES_DIR: &str = "integrare/cyber-universe/note-os";
/// P6-475: the longest note text, in bytes (a note, not a file: files go with the plain form).
const MAX_NOTE: usize = 2000;

/// P6-475: the note as it is written in the hub.
fn note_body(text: &str, when: &str) -> String {
    format!("# Nota scrisa din Cyber Universe OS\n\n- cand: {} (ceasul placii, UTC)\n- de unde: `hub nota`, de la tastatura OS-ului\n\n{}\n", when, text)
}

/// P6-475: sends one note to the hub as a new file; prints where it went.
fn note(c: &Config, text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Err(String::from("fara text (folosire: hub nota <textul notei>)"));
    }
    if text.len() > MAX_NOTE {
        return Err(format!("are {} octeti; o nota are cel mult {}", text.len(), MAX_NOTE));
    }
    if text.bytes().any(|b| b < 0x20 && b != b'\t') {
        return Err(String::from("caractere de control in text"));
    }
    let Some(t) = cyber_user::time() else {
        return Err(String::from("ceasul placii nu se poate citi (nota are nevoie de data)"));
    };
    let stamp = format!("{:04}-{:02}-{:02}_{:02}{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second);
    let when = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second);
    let token = read_token(c).ok_or_else(|| format!("lipseste tokenul GitHub (un rand in {}); nota nu a plecat", c.token))?;
    let body = note_body(text, &when);
    let message = format!("cyber-universe: nota scrisa din OS ({})", when);
    for n in 1..=9 {
        let dest = if n == 1 { format!("{}/{}.md", NOTES_DIR, stamp) } else { format!("{}/{}-{}.md", NOTES_DIR, stamp, n) };
        match put_on(c, &token, &c.hub, &dest, body.as_bytes(), &message, None, true) {
            Ok(()) => {
                println!("gh-trimite: nota e in hub: {} ({} octeti de text)", dest, text.len());
                return Ok(());
            }
            Err(e) if e.contains(" exista deja in ") => continue,
            Err(e) => return Err(e),
        }
    }
    Err(format!("9 note in aceeasi secunda ({}); mai incearca o data", stamp))
}

/// C-104: where the answers to the hub commands go (our folder of the hub).
const ANSWERS_DIR: &str = "integrare/cyber-universe/raspunsuri/";

/// `K-<1..6 digits>`, the form of the hub command IDs (as `hubcmd::parse` in the kernel).
fn valid_order_id(id: &str) -> bool {
    id.strip_prefix("K-").is_some_and(|n| !n.is_empty() && n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Where `--rapoarte` looks by default: the reports written on the stick (`raport`, `gpu lant`, updates).
const REPORTS_DIR: &str = "/usb/raport";
/// The list of reports already in the hub (one `name -> path in hub` per line), kept next to them.
const LEDGER: &str = "trimise.txt";

/// C-84 item 1 (P6-61): every report in `dir` not yet in its ledger goes to the hub, `rezultate/os-automat/<date>/<name>`.
/// Exit code 0 = nothing left to send, 1 = some did not go, 2 = no token (the reports stay on the stick).
fn reports(c: &Config, dir: &str) -> i64 {
    let mut buf = alloc::vec![0u8; 64 * 1024];
    let n = cyber_user::list(dir, &mut buf);
    if n < 0 {
        println!("gh-trimite: {}: {} (niciun raport de trimis)", dir, cyber_user::error_text(n));
        return 0;
    }
    let ledger_path = format!("{}/{}", dir, LEDGER);
    let ledger = read_file(&ledger_path, 1024 * 1024).map(|t| String::from_utf8_lossy(&t).into_owned()).unwrap_or_default();
    let sent: Vec<&str> = ledger.lines().filter_map(|l| l.split(" -> ").next()).collect();
    let names = String::from_utf8_lossy(&buf[..n as usize]).into_owned();
    let mut pending: Vec<String> = names
        .lines()
        .filter(|l| !l.is_empty() && !l.ends_with('/') && *l != LEDGER && !sent.contains(l))
        .map(String::from)
        .collect();
    // P6-86 (C-117): from the `analiza` folders only the redacted inventory and the short report; `inventory.json`
    // (with the serial numbers) never leaves the stick.
    pending.extend(uhl_files(dir).into_iter().filter(|n| !sent.contains(&n.as_str())));
    if pending.is_empty() {
        println!("gh-trimite: nimic nou de trimis din {} ({} trimise deja)", dir, sent.len());
        return 0;
    }
    let Some(token) = read_token(c) else {
        println!(
            "gh-trimite: lipseste tokenul GitHub (un rand in {}): {} rapoarte raman pe stick in {} (vezi docs/USB.md)",
            c.token,
            pending.len(),
            dir
        );
        return 2;
    };
    let day = cyber_user::time()
        .map(|t| format!("{:04}-{:02}-{:02}", t.year, t.month, t.day))
        .unwrap_or_else(|| String::from("fara-data"));
    let mut ledger = ledger;
    let (mut ok, mut failed) = (0, 0);
    for name in pending.iter().map(|n| n.as_str()) {
        let file = format!("{}/{}", dir, name);
        let dest = format!("rezultate/os-automat/{}/{}", day, name);
        let message = format!("cyber-universe: raport din OS ({}, trimis automat)", name);
        let result = load_report(&file).and_then(|data| put(c, &token, &c.hub, &dest, &data, &message));
        match result {
            Ok(_) => {
                ok += 1;
                ledger.push_str(&format!("{} -> {}\n", name, dest));
                if let Err(e) = write_whole(&ledger_path, ledger.as_bytes()) {
                    println!("gh-trimite: {} (lista celor trimise nu s-a scris; la data viitoare se retrimit)", e);
                }
            }
            Err(e) => {
                failed += 1;
                println!("gh-trimite: {}: NU s-a trimis: {} (ramane pe stick)", name, e);
            }
        }
    }
    println!("gh-trimite: rapoarte: {} trimise in {} (rezultate/os-automat/{}/), {} netrimise", ok, c.hub, day, failed);
    if failed == 0 { 0 } else { 1 }
}

/// The only files of `<dir>/uhl/<machine>/<session>/` that may be sent, as paths relative to `dir`.
const UHL_SENDABLE: &[&str] = &["inventory.redacted.json", "report.txt"];

fn uhl_files(dir: &str) -> Vec<String> {
    let entries = |path: &str| -> Vec<String> {
        let mut buf = alloc::vec![0u8; 16 * 1024];
        let n = cyber_user::list(path, &mut buf);
        if n < 0 {
            return Vec::new();
        }
        String::from_utf8_lossy(&buf[..n as usize]).lines().filter(|l| !l.is_empty()).map(String::from).collect()
    };
    let mut out = Vec::new();
    for machine in entries(&format!("{}/uhl", dir)).iter().filter_map(|e| e.strip_suffix('/')) {
        for session in entries(&format!("{}/uhl/{}", dir, machine)).iter().filter_map(|e| e.strip_suffix('/')) {
            let files = entries(&format!("{}/uhl/{}/{}", dir, machine, session));
            for name in UHL_SENDABLE.iter().filter(|n| files.iter().any(|f| f == *n)) {
                out.push(format!("uhl/{}/{}/{}", machine, session, name));
            }
        }
    }
    out
}

/// Writes `data` as the whole content of `path` (the ledger is small; written again each time).
fn write_whole(path: &str, data: &[u8]) -> Result<(), String> {
    let _ = cyber_user::remove(path);
    let r = cyber_user::create(path, false);
    if r < 0 {
        return Err(format!("{}: {}", path, cyber_user::error_text(r)));
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, cyber_user::error_text(fd)));
    }
    let w = cyber_user::write(fd as u64, data);
    cyber_user::close(fd);
    if w != data.len() as i64 {
        return Err(format!("{}: scriere incompleta", path));
    }
    Ok(())
}

/// P6-23: the token file is visible only to a program that asks for it; given up right after reading.
fn read_token(c: &Config) -> Option<String> {
    let _ = cyber_user::rights::ask_secret(&c.token);
    let token = read_file(&c.token, 512).map(|t| String::from_utf8_lossy(&t).trim().to_string()).filter(|t| !t.is_empty());
    let _ = cyber_user::rights::drop_secrets();
    token
}

fn load(file: &str) -> Result<Vec<u8>, String> {
    let size = cyber_user::stat(file);
    if size < 0 {
        return Err(format!("{}: {}", file, cyber_user::error_text(size)));
    }
    if size as usize > MAX_FILE {
        return Err(format!("{} are {} KiB; trimit cel mult {} KiB", file, size >> 10, MAX_FILE >> 10));
    }
    read_file(file, MAX_FILE).ok_or_else(|| format!("nu pot citi {}", file))
}

/// P6-499: a report to send. A text over `MAX_FILE` used to be refused at every send, for ever (and the exit code stayed
/// 1 after everything else had gone); now its start and its end go, and the whole file stays on the stick.
fn load_report(file: &str) -> Result<Vec<u8>, String> {
    let size = cyber_user::stat(file);
    if size <= MAX_FILE as i64 || !file.ends_with(".txt") {
        return load(file);
    }
    let fd = cyber_user::open(file);
    if fd < 0 {
        return Err(format!("{}: {}", file, cyber_user::error_text(fd)));
    }
    let start = read_part(fd, 0, KEEP_START);
    let end = read_part(fd, size - KEEP_END as i64, KEEP_END);
    cyber_user::close(fd);
    let (Some(start), Some(end)) = (start, end) else {
        return Err(format!("nu pot citi {}", file));
    };
    let start = &start[..start.iter().rposition(|&b| b == b'\n').map_or(start.len(), |i| i + 1)];
    let end = &end[end.iter().position(|&b| b == b'\n').map_or(0, |i| i + 1)..];
    let missing = size as usize - start.len() - end.len();
    let mut out = start.to_vec();
    out.extend_from_slice(
        format!("\n== gh-trimite: raport de {} KiB, prea mare pentru hub: aici lipsesc {} octeti; intreg pe stick: {} ==\n\n", size >> 10, missing, file).as_bytes(),
    );
    out.extend_from_slice(end);
    println!("gh-trimite: {} are {} KiB: trimit inceputul si sfarsitul ({} KiB)", file, size >> 10, out.len() >> 10);
    Ok(out)
}

/// `len` bytes of the open file from `at`; `None` if they cannot all be read.
fn read_part(fd: i64, at: i64, len: usize) -> Option<Vec<u8>> {
    if cyber_user::seek(fd, at, 0) != at {
        return None;
    }
    let mut out = alloc::vec![0u8; len];
    let mut got = 0;
    while got < len {
        let n = cyber_user::read(fd, &mut out[got..]);
        if n <= 0 {
            return None;
        }
        got += n as usize;
    }
    Some(out)
}

fn error_for(status: u16, body: &[u8]) -> String {
    let text = core::str::from_utf8(body).ok().and_then(|t| cyber_json::parse(t).ok());
    let msg = text.as_ref().and_then(|j| j.get("message")).and_then(Value::as_str).unwrap_or("").to_string();
    match status {
        401 => "tokenul GitHub e gresit sau a expirat (401)".to_string(),
        403 => format!("GitHub a refuzat (403): tokenul nu are drept de scriere pe depozit sau limita de cereri ({})", msg),
        404 => "depozitul nu exista sau tokenul nu are acces la el (404)".to_string(),
        409 => "fisierul s-a schimbat pe GitHub intre timp (409); incearca din nou".to_string(),
        s => format!("eroare {} de la GitHub: {}", s, msg),
    }
}

/// A branch the OS may write to: `os/<name>`, plain characters, no `..`, no end slash.
fn valid_branch(b: &str) -> bool {
    b.strip_prefix("os/").is_some_and(|rest| {
        !rest.is_empty()
            && !rest.ends_with('/')
            && !rest.contains("..")
            && !rest.contains("//")
            && rest.bytes().all(|x| x.is_ascii_alphanumeric() || b"-_./".contains(&x))
    })
}

fn run(c: &Config, file: &str, repo: &str, path: &str, message: &str, branch: Option<&str>) -> Result<(), String> {
    if !valid_repo(repo) {
        return Err(format!("depozit invalid: {} (forma: proprietar/depozit)", repo));
    }
    if !valid_path(path) {
        return Err(format!("cale invalida in depozit: {} (fara / la inceput, fara ..)", path));
    }
    let data = load(file)?;
    let Some(token) = read_token(c) else {
        return Err(format!("lipseste tokenul GitHub (un rand in {})", c.token));
    };
    if let Some(b) = branch {
        ensure_branch(c, &token, repo, b)?;
    }
    put_on(c, &token, repo, path, &data, message, branch, false)
}

/// The branch `b` exists after this: if GitHub does not have it, it is made from the tip of `main` (git refs API).
fn ensure_branch(c: &Config, token: &str, repo: &str, b: &str) -> Result<(), String> {
    let headers = format!("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\nAuthorization: Bearer {}\r\n", token);
    let ask = |method: &str, api: &str, extra: &str, body: &[u8]| {
        http_client::request("gh-trimite", c.address.as_deref(), &c.host, c.port, method, api, &format!("{}{}", headers, extra), body, MAX_ANSWER)
    };
    let r = ask("GET", &format!("/repos/{}/git/ref/heads/{}", repo, encode_path(b)), "", &[])?;
    match r.status {
        200 => return Ok(()),
        404 => {}
        s => return Err(error_for(s, &r.body)),
    }
    let r = ask("GET", &format!("/repos/{}/git/ref/heads/main", repo), "", &[])?;
    if r.status != 200 {
        return Err(format!("nu gasesc ramura main in {}: {}", repo, error_for(r.status, &r.body)));
    }
    let j = core::str::from_utf8(&r.body).ok().and_then(|t| cyber_json::parse(t).ok()).ok_or("raspunsul GitHub nu e JSON")?;
    let sha = j.get("object").and_then(|o| o.get("sha")).and_then(Value::as_str).ok_or("raspuns fara sha pentru main")?.to_string();
    let body = Value::Object(alloc::vec![
        (String::from("ref"), Value::String(format!("refs/heads/{}", b))),
        (String::from("sha"), Value::String(sha.clone())),
    ])
    .to_string();
    let r = ask("POST", &format!("/repos/{}/git/refs", repo), "Content-Type: application/json\r\n", body.as_bytes())?;
    if r.status != 201 {
        return Err(format!("ramura {} nu s-a facut: {}", b, error_for(r.status, &r.body)));
    }
    println!("gh-trimite: ramura noua {} in {} (din main, {})", b, repo, &sha[..sha.len().min(7)]);
    Ok(())
}

fn put(c: &Config, token: &str, repo: &str, path: &str, data: &[u8], message: &str) -> Result<(), String> {
    put_on(c, token, repo, path, data, message, None, false)
}

/// GET (is it there, is it the same?) then PUT, on `branch` (None = the default branch). Prints what happened.
/// `only_new`: a different file already there is an error, never replaced (the live channel only adds).
#[allow(clippy::too_many_arguments)]
fn put_on(c: &Config, token: &str, repo: &str, path: &str, data: &[u8], message: &str, branch: Option<&str>, only_new: bool) -> Result<(), String> {
    if !valid_repo(repo) || !valid_path(path) {
        return Err(format!("depozit sau cale invalida: {} {}", repo, path));
    }
    let api = format!("/repos/{}/contents/{}", repo, encode_path(path));
    let get_api = match branch {
        Some(b) => format!("{}?ref={}", api, encode_path(b)),
        None => api.clone(),
    };
    let headers = format!("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\nAuthorization: Bearer {}\r\n", token);
    let ask = |method: &str, extra: &str, body: &[u8]| {
        let url = if method == "GET" { &get_api } else { &api };
        http_client::request("gh-trimite", c.address.as_deref(), &c.host, c.port, method, url, &format!("{}{}", headers, extra), body, MAX_ANSWER)
    };

    // 1. Is it there already?
    let r = ask("GET", "", &[])?;
    let old_sha = match r.status {
        200 => {
            let j = core::str::from_utf8(&r.body).ok().and_then(|t| cyber_json::parse(t).ok()).ok_or("raspunsul GitHub nu e JSON")?;
            if j.as_array().is_some() || j.get("type").and_then(Value::as_str) == Some("dir") {
                return Err(format!("{} e un dosar in {}", path, repo));
            }
            let sha = j.get("sha").and_then(Value::as_str).ok_or("raspuns fara sha")?.to_string();
            let same = j.get("content").and_then(Value::as_str).and_then(base64::decode).is_some_and(|old| old == *data);
            if same {
                println!("gh-trimite: {} e deja la fel in {} (nimic de trimis)", path, repo);
                return Ok(());
            }
            if only_new {
                return Err(format!("{} exista deja in {} cu alt continut (canalul viu nu rescrie)", path, repo));
            }
            Some(sha)
        }
        404 => None,
        s => return Err(error_for(s, &r.body)),
    };

    // 2. Send it.
    let mut fields = alloc::vec![
        (String::from("message"), Value::str(message)),
        (String::from("content"), Value::String(base64::encode(data))),
    ];
    if let Some(sha) = &old_sha {
        fields.push((String::from("sha"), Value::str(sha)));
    }
    if let Some(b) = branch {
        fields.push((String::from("branch"), Value::str(b)));
    }
    let body = Value::Object(fields).to_string();
    let r = ask("PUT", "Content-Type: application/json\r\n", body.as_bytes())?;
    drop(body);
    if r.status != 200 && r.status != 201 {
        return Err(error_for(r.status, &r.body));
    }
    let j = core::str::from_utf8(&r.body).ok().and_then(|t| cyber_json::parse(t).ok());
    let commit = j.as_ref().and_then(|j| j.get("commit")).and_then(|c| c.get("sha")).and_then(Value::as_str).unwrap_or("");
    println!(
        "gh-trimite: {} {} in {}{} (commit {})",
        if old_sha.is_some() { "actualizat" } else { "creat" },
        path,
        repo,
        branch.map(|b| format!(" pe ramura {}", b)).unwrap_or_default(),
        &commit[..commit.len().min(7)]
    );
    Ok(())
}
