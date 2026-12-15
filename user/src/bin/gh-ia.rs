//! gh-ia <proprietar/depozit> <cale> <fisier>: takes one file from a GitHub repository into Cyber Universe (P6-52, C-68
//! F8: "git simplu", the other half of gh-trimite) through the REST API "contents": GET, base64 content decoded, written to
//! <fisier> (an existing file is replaced only when the download is complete) and read back.
//!
//! The token (one line in /usb/github.token) is sent when it exists (needed for private repositories) and never printed.
//! /etc/github.conf works as for gh-trimite. Files over 1 MiB are refused (the contents API gives no content for them).
//! Exit code 0 = file written (or already the same), 1 = not.
//!
//! `gh-ia --hub [comenzi [proiect] | stare [proiect] | decizii]` (C-84 item 2, P6-61): reads the Cyber Hub (only reads; the
//! repository is `hub =` in /etc/github.conf, by default Adriancu91/Cyber-hub) and shows on screen Adrian's commands for a
//! project with their state lines, a project's state file, or the latest decisions — no Windows needed to see them.
//! P6-475 (C-198 4.6): also `stari` (every project's state on one screen), `acum` (ACUM.md), `note` (the latest notes
//! written from the OS with `gh-trimite --nota`); `decizii` shows the section "În vigoare acum" + the newest decisions.
//!
//! `gh-ia --hub-ia <cale> <fisier>` (C-87 item 2, P6-64): one file of the hub to <fisier>, like the plain form (the kernel's
//! `hub ruleaza` takes `integrare/cyber-universe/os-comenzi.md` this way).
//!
//! P6-109 (C-159, the live channel): always the hub, always the branch `os/live`, only under `live/`:
//! `gh-ia --live-ia <cale> <fisier>` = one file (exit 0, 4 = not there yet, 1 = error);
//! `gh-ia --live-dosar <dosar> <fisier>` = the names in the folder, one per line, with a conditional request (the ETag of
//! the last answer is kept in `<fisier>.etag`): exit 0 = new list written, 3 = nothing changed (304, which GitHub does
//! not count against the request limit), 4 = the folder does not exist yet, 1 = error.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_json::{Value, base64};
use cyber_user::{print, println};

cyber_user::entry!(main);
cyber_user::heap!(12 * 1024 * 1024);

#[path = "../http_client.rs"]
mod http_client;
use http_client::read_file;
#[path = "../github.rs"]
mod github;
use github::{Config, config, encode_path, valid_path, valid_repo};

const MAX_ANSWER: usize = 4 * 1024 * 1024;

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    if args.first() == Some(&"--lista") {
        // F8 (P6-61 step 4): the files of a folder (of a branch, with `--ramura`).
        let (repo, dir, branch) = match &args[1..] {
            [r] => (*r, "", None),
            [r, d] if *d != "--ramura" => (*r, *d, None),
            [r, "--ramura", b] => (*r, "", Some(*b)),
            [r, d, "--ramura", b] => (*r, *d, Some(*b)),
            _ => {
                println!("folosire: gh-ia --lista <proprietar/depozit> [dosar] [--ramura <ramura>]");
                return 1;
            }
        };
        return match list(&config(), repo, dir, branch) {
            Ok(()) => 0,
            Err(e) => {
                println!("gh-ia: {}", e);
                1
            }
        };
    }
    if args.first() == Some(&"--hub") {
        return match hub(&config(), &args[1..]) {
            Ok(()) => 0,
            Err(e) => {
                println!("hub: {}", e);
                1
            }
        };
    }
    if args.first() == Some(&"--live-ia") || args.first() == Some(&"--live-dosar") {
        let c = config();
        let (what, rest) = (args[0], &args[1..]);
        let [path, file] = rest else {
            println!("folosire: gh-ia --live-ia <live/...> <fisier>  sau  gh-ia --live-dosar <live/...> <fisier>");
            return 1;
        };
        if !path.starts_with("live/") || !valid_path(path) {
            println!("gh-ia: {}: canalul viu citeste doar sub live/", path);
            return 1;
        }
        let r = if what == "--live-ia" {
            fetch_on(&c, &c.hub, path, Some(LIVE_BRANCH)).and_then(|d| write_checked(file, &d).map(|()| 0))
        } else {
            live_list(&c, path, file)
        };
        return match r {
            Ok(code) => code,
            Err(e) if e.starts_with(NOT_THERE) => 4,
            Err(e) => {
                println!("gh-ia: {}", e);
                1
            }
        };
    }
    if args.first() == Some(&"--hub-ia") {
        // C-87 item 2 (P6-64): one file of the hub (`hub =` in /etc/github.conf) into Cyber Universe, as `gh-ia` does.
        let c = config();
        return match &args[1..] {
            [path, file] => match run(&c, &c.hub, path, file) {
                Ok(()) => 0,
                // P6-351: exit code 4 = the file is not in the hub (the OS's queue state before its first line).
                Err(e) if e.contains(&MISSING_IN_REPO.replace("{}", &c.hub)) => {
                    println!("gh-ia: {}", e);
                    4
                }
                Err(e) => {
                    println!("gh-ia: {}", e);
                    1
                }
            },
            _ => {
                println!("folosire: gh-ia --hub-ia <cale in hub> <fisier>");
                1
            }
        };
    }
    if args.len() != 3 {
        println!("folosire: gh-ia <proprietar/depozit> <cale in depozit> <fisier>");
        println!("  exemplu: gh-ia Adriancu91/cyber-universe docs/STATE.md /usb/STATE.md   (token in /usb/github.token, daca e privat)");
        println!("          gh-ia --lista <proprietar/depozit> [dosar] [--ramura <ramura>]   (fisierele unui dosar)");
        println!("          gh-ia --hub [comenzi [proiect] | stare [proiect] | stari | acum | decizii | note]   (doar citire din Cyber Hub)");
        return 1;
    }
    match run(&config(), args[0], args[1], args[2]) {
        Ok(()) => 0,
        Err(e) => {
            println!("gh-ia: {}", e);
            1
        }
    }
}

fn run(c: &Config, repo: &str, path: &str, file: &str) -> Result<(), String> {
    let data = fetch(c, repo, path)?;
    if read_file(file, data.len() + 1).as_deref() == Some(&data[..]) {
        println!("gh-ia: {} e deja la fel ({} octeti)", file, data.len());
        return Ok(());
    }
    // Written next to the old file first; the old one is replaced only when the new one reads back right.
    let tmp = format!("{}.nou", file);
    write_checked(&tmp, &data)?;
    let _ = cyber_user::remove(file);
    if cyber_user::rename(&tmp, file) < 0 {
        // A file system without renaming (the memory one, /etc): the checked bytes written straight to the name.
        write_checked(file, &data)?;
        let _ = cyber_user::remove(&tmp);
    }
    println!("gh-ia: {} din {} -> {} ({} octeti)", path, repo, file, data.len());
    Ok(())
}

/// How many commands `hub comenzi` shows (the latest), and how many lines of decisions.
const HUB_COMMANDS: usize = 8;
const HUB_DECISIONS: usize = 40;
/// P6-475: after "În vigoare acum", this many of the newest lines of the rest of DECIZII.md.
const HUB_NEW_DECISIONS: usize = 15;
/// P6-475: `hub stari` = per project this many top-level lines of "## Acum", each cut at this many characters.
const HUB_STATE_LINES: usize = 3;
const HUB_STATE_CHARS: usize = 200;
/// P6-475: the hub folder of the notes written from the OS, and how many of the latest `hub note` shows.
pub const NOTES_DIR: &str = "integrare/cyber-universe/note-os";
const HUB_NOTES: usize = 3;
const HUB_USAGE: &str = "folosire: hub [comenzi [proiect] | stare [proiect] | stari | acum | decizii | note | nota <text>]";

/// `--hub ...`: reads the hub and shows what Adrian needs from it. Nothing is written anywhere.
fn hub(c: &Config, args: &[&str]) -> Result<(), String> {
    let what = args.first().copied().unwrap_or("comenzi");
    let project = args.get(1).copied().unwrap_or("cyber-universe");
    if args.len() > 2 || !project.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(HUB_USAGE.to_string());
    }
    // P6-475: the token is read once; every request of this command reuses the header.
    let auth = auth_header(c);
    let text = |path: &str| fetch_with(c, &auth, &c.hub, path, None).map(|d| String::from_utf8_lossy(&d).into_owned());
    match what {
        "comenzi" => {
            let all = text("COMENZI.md")?;
            let picked = commands_for(&all, project);
            let fresh = picked.iter().filter(|(_, states)| states.iter().any(|s| s.trim_end() == "- stare: nou")).count();
            println!("hub: {} comenzi pentru {} in COMENZI.md ({} cu stare nou); ultimele {}:", picked.len(), project, fresh, HUB_COMMANDS.min(picked.len()));
            for (head, states) in picked.iter().skip(picked.len().saturating_sub(HUB_COMMANDS)) {
                println!("{}", head.trim_start_matches("### "));
                for s in states {
                    println!("   {}", s.trim_start_matches("- "));
                }
            }
        }
        "stare" => print!("{}", text(&format!("stare/{}.md", project))?),
        // P6-475 (C-198 4.6): every project's state on one screen.
        "stari" if args.len() == 1 => {
            let names: Vec<String> = dir_entries_with(c, &auth, &c.hub, "stare", None)?
                .into_iter()
                .filter(|e| !e.dir && e.name.ends_with(".md") && !e.name.starts_with('_'))
                .map(|e| e.name)
                .collect();
            println!("hub: starile proiectelor ({}):", names.len());
            for name in &names {
                println!("== {} ==", name.trim_end_matches(".md"));
                match text(&format!("stare/{}", name)) {
                    Ok(t) => {
                        for l in state_summary(&t) {
                            println!("  {}", l);
                        }
                    }
                    Err(e) => println!("  (nu s-a citit: {})", e),
                }
            }
        }
        "acum" if args.len() == 1 => print!("{}", text("ACUM.md")?),
        "decizii" if args.len() == 1 => {
            let all = text("DECIZII.md")?;
            let lines: Vec<&str> = all.lines().collect();
            match in_force(&lines) {
                // P6-475: since 8 Dec 2026 the file starts with "În vigoare acum"; its tail is history.
                Some((start, end)) => {
                    println!("hub: DECIZII.md, In vigoare acum ({} randuri):", end - start);
                    for l in &lines[start..end] {
                        println!("{}", l);
                    }
                    let rest: Vec<&str> = lines[end..].iter().copied().filter(|l| !l.trim().is_empty()).collect();
                    println!("hub: deciziile noi, ultimele {} randuri din {}:", HUB_NEW_DECISIONS.min(rest.len()), rest.len());
                    for l in &rest[rest.len().saturating_sub(HUB_NEW_DECISIONS)..] {
                        println!("{}", l);
                    }
                }
                None => {
                    println!("hub: DECIZII.md, ultimele {} randuri din {}:", HUB_DECISIONS.min(lines.len()), lines.len());
                    for l in &lines[lines.len().saturating_sub(HUB_DECISIONS)..] {
                        println!("{}", l);
                    }
                }
            }
        }
        // P6-475: the latest notes written from the OS (`hub nota`), so Adrian sees they arrived.
        "note" if args.len() == 1 => {
            let mut names: Vec<String> = match dir_entries_with(c, &auth, &c.hub, NOTES_DIR, None) {
                Ok(v) => v.into_iter().filter(|e| !e.dir && e.name.ends_with(".md")).map(|e| e.name).collect(),
                Err(e) if e.contains(" nu exista in ") => Vec::new(),
                Err(e) => return Err(e),
            };
            names.sort();
            println!("hub: {} note scrise din OS in {}; ultimele {}:", names.len(), NOTES_DIR, HUB_NOTES.min(names.len()));
            for name in &names[names.len().saturating_sub(HUB_NOTES)..] {
                println!("== {} ==", name);
                print!("{}", text(&format!("{}/{}", NOTES_DIR, name))?);
            }
        }
        other => return Err(format!("necunoscut: {} ({})", other, HUB_USAGE)),
    }
    Ok(())
}

/// P6-475: the lines of the section "## În vigoare acum" (heading included), up to the next "## " heading.
fn in_force(lines: &[&str]) -> Option<(usize, usize)> {
    let start = lines.iter().position(|l| {
        let l = l.trim_end();
        l.starts_with("## ") && (l.contains("vigoare acum") || l.contains("VIGOARE ACUM"))
    })?;
    let end = lines[start + 1..].iter().position(|l| l.starts_with("## ")).map(|i| start + 1 + i).unwrap_or(lines.len());
    Some((start, end))
}

/// P6-475: what `hub stari` shows of one state file: the "Actualizat" line and the first top-level lines of "## Acum"
/// (a file without them: its first non-empty lines after the title).
fn state_summary(t: &str) -> Vec<String> {
    let cut = |l: &str| {
        let l = l.trim().replace("**", "");
        match l.char_indices().nth(HUB_STATE_CHARS) {
            Some((i, _)) => format!("{} …", &l[..i]),
            None => l,
        }
    };
    let mut out: Vec<String> = Vec::new();
    if let Some(l) = t.lines().find(|l| l.contains("Actualizat")) {
        out.push(cut(l));
    }
    let lines: Vec<&str> = t.lines().collect();
    let body: Vec<&str> = match lines.iter().position(|l| l.starts_with("## Acum")) {
        Some(i) => lines[i + 1..].iter().copied().take_while(|l| !l.starts_with("## ")).filter(|l| l.starts_with("- ")).collect(),
        None => lines.iter().copied().filter(|l| !l.trim().is_empty() && !l.starts_with('#') && !l.contains("Actualizat")).collect(),
    };
    for l in body.iter().take(HUB_STATE_LINES) {
        out.push(cut(l));
    }
    out
}

/// The commands (`### C-NN · proiecte · titlu`) whose project list names `project`, each with its `- stare...` lines.
fn commands_for<'a>(all: &'a str, project: &str) -> Vec<(&'a str, Vec<&'a str>)> {
    let mut out: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut current = false;
    for line in all.lines() {
        if line.starts_with("### ") {
            let projects = line.split(" · ").nth(1).unwrap_or("");
            current = line.starts_with("### C-")
                && projects.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')).any(|w| w == project);
            if current {
                out.push((line, Vec::new()));
            }
        } else if line.starts_with("## ") {
            current = false;
        } else if current && line.starts_with("- stare") {
            if let Some(last) = out.last_mut() {
                last.1.push(line);
            }
        }
    }
    out
}

/// The entries of a folder through the contents API (an array of `{name, type, size}`), one per line.
fn list(c: &Config, repo: &str, dir: &str, branch: Option<&str>) -> Result<(), String> {
    let items = dir_entries(c, repo, dir, branch)?;
    println!("gh-ia: {}/{}{}: {} intrari", repo, dir, branch.map(|b| format!(" (ramura {})", b)).unwrap_or_default(), items.len());
    for it in &items {
        if it.dir {
            println!("  {}/", it.name);
        } else {
            println!("  {}  ({} octeti)", it.name, it.size);
        }
    }
    Ok(())
}

/// One entry of a folder (contents API).
struct Entry {
    name: String,
    dir: bool,
    size: u64,
}

/// P6-475: the entries of a folder through the contents API (an array of `{name, type, size}`), in the API's order.
fn dir_entries(c: &Config, repo: &str, dir: &str, branch: Option<&str>) -> Result<Vec<Entry>, String> {
    dir_entries_with(c, &auth_header(c), repo, dir, branch)
}

/// The same, with the `Authorization` header already read (a program may ask for the token file only once).
fn dir_entries_with(c: &Config, auth: &str, repo: &str, dir: &str, branch: Option<&str>) -> Result<Vec<Entry>, String> {
    if !valid_repo(repo) {
        return Err(format!("depozit invalid: {} (forma: proprietar/depozit)", repo));
    }
    if !dir.is_empty() && !valid_path(dir) {
        return Err(format!("cale invalida in depozit: {} (fara / la inceput, fara ..)", dir));
    }
    if let Some(b) = branch {
        if b.is_empty() || b.contains("..") || !b.bytes().all(|x| x.is_ascii_alphanumeric() || b"-_./".contains(&x)) {
            return Err(format!("ramura invalida: {}", b));
        }
    }
    let mut api = format!("/repos/{}/contents/{}", repo, encode_path(dir));
    if let Some(b) = branch {
        api += &format!("?ref={}", encode_path(b));
    }
    let headers = format!("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n{}", auth);
    let r = http_client::request("gh-ia", c.address.as_deref(), &c.host, c.port, "GET", &api, &headers, &[], MAX_ANSWER)?;
    match r.status {
        200 => {}
        401 => return Err("tokenul GitHub e gresit sau a expirat (401)".to_string()),
        404 => return Err(format!("{} nu exista in {} (sau depozitul e privat si lipseste tokenul)", if dir.is_empty() { "/" } else { dir }, repo)),
        s => return Err(format!("eroare {} de la GitHub", s)),
    }
    let j = core::str::from_utf8(&r.body).ok().and_then(|t| cyber_json::parse(t).ok()).ok_or("raspunsul GitHub nu e JSON")?;
    let Some(items) = j.as_array() else {
        return Err(format!("{} e un fisier, nu un dosar", dir));
    };
    Ok(items
        .iter()
        .map(|it| Entry {
            name: it.get("name").and_then(Value::as_str).unwrap_or("?").to_string(),
            dir: it.get("type").and_then(Value::as_str) == Some("dir"),
            size: it.get("size").and_then(Value::as_f64).unwrap_or(0.0) as u64,
        })
        .collect())
}

/// The branch of the live channel (C-159).
const LIVE_BRANCH: &str = "os/live";
/// The start of the error for a missing file or folder (the live channel's exit code 4: "not yet").
const NOT_THERE: &str = "nu exista: ";
/// P6-351: the words of a 404 on the default branch (`{}` = the repository).
const MISSING_IN_REPO: &str = " nu exista in {}";

/// P6-109: the names of a folder of the hub on `os/live`, with `If-None-Match` from `<file>.etag`.
fn live_list(c: &Config, dir: &str, file: &str) -> Result<i64, String> {
    let etag_file = format!("{}.etag", file);
    let old = read_file(&etag_file, 512).map(|t| String::from_utf8_lossy(&t).trim().to_string()).filter(|t| !t.is_empty());
    let _ = cyber_user::rights::ask_secret(&c.token);
    let token = read_file(&c.token, 512).map(|t| String::from_utf8_lossy(&t).trim().to_string()).filter(|t| !t.is_empty());
    let _ = cyber_user::rights::drop_secrets();
    let mut headers = String::from("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n");
    if let Some(t) = token {
        headers += &format!("Authorization: Bearer {}\r\n", t);
    }
    // Only plain ETag characters go back into a header.
    if let Some(e) = old.as_ref().filter(|e| e.len() < 200 && e.bytes().all(|b| (0x21..0x7f).contains(&b))) {
        headers += &format!("If-None-Match: {}\r\n", e);
    }
    let api = format!("/repos/{}/contents/{}?ref={}", c.hub, encode_path(dir), encode_path(LIVE_BRANCH));
    let r = http_client::request("gh-ia", c.address.as_deref(), &c.host, c.port, "GET", &api, &headers, &[], MAX_ANSWER)?;
    match r.status {
        200 => {}
        304 => return Ok(3),
        401 => return Err("tokenul GitHub e gresit sau a expirat (401)".to_string()),
        403 => return Err("GitHub a refuzat (403): limita de cereri sau token fara drept de citire".to_string()),
        404 => return Err(format!("{}{}", NOT_THERE, dir)),
        s => return Err(format!("eroare {} de la GitHub", s)),
    }
    let j = core::str::from_utf8(&r.body).ok().and_then(|t| cyber_json::parse(t).ok()).ok_or("raspunsul GitHub nu e JSON")?;
    let items = j.as_array().ok_or_else(|| format!("{} nu e un dosar", dir))?;
    let mut names = String::new();
    for name in items.iter().filter_map(|it| it.get("name").and_then(Value::as_str)) {
        names.push_str(name);
        names.push('\n');
    }
    write_checked(file, names.as_bytes())?;
    let _ = cyber_user::remove(&etag_file);
    if let Some(e) = r.etag {
        let _ = write_checked(&etag_file, e.as_bytes());
    }
    Ok(0)
}

/// GET of one file through the contents API (base64 decoded, size checked).
fn fetch(c: &Config, repo: &str, path: &str) -> Result<Vec<u8>, String> {
    fetch_on(c, repo, path, None)
}

/// The same, from `branch` (None = the default branch).
fn fetch_on(c: &Config, repo: &str, path: &str, branch: Option<&str>) -> Result<Vec<u8>, String> {
    fetch_with(c, &auth_header(c), repo, path, branch)
}

/// P6-23: the token file is visible only to a program that asks for it, once; given up right after reading. The
/// `Authorization` header (empty without a token), to be reused for every request of this program.
fn auth_header(c: &Config) -> String {
    let _ = cyber_user::rights::ask_secret(&c.token);
    let token = read_file(&c.token, 512).map(|t| String::from_utf8_lossy(&t).trim().to_string()).filter(|t| !t.is_empty());
    let _ = cyber_user::rights::drop_secrets();
    let auth = token.map(|t| format!("Authorization: Bearer {}\r\n", t)).unwrap_or_default();
    auth
}

/// One file, with the `Authorization` header already read (P6-475: `hub stari` / `hub note` make several requests).
fn fetch_with(c: &Config, auth: &str, repo: &str, path: &str, branch: Option<&str>) -> Result<Vec<u8>, String> {
    if !valid_repo(repo) {
        return Err(format!("depozit invalid: {} (forma: proprietar/depozit)", repo));
    }
    if !valid_path(path) {
        return Err(format!("cale invalida in depozit: {} (fara / la inceput, fara ..)", path));
    }
    let mut api = format!("/repos/{}/contents/{}", repo, encode_path(path));
    if let Some(b) = branch {
        api += &format!("?ref={}", encode_path(b));
    }
    let headers = format!("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n{}", auth);
    let r = http_client::request("gh-ia", c.address.as_deref(), &c.host, c.port, "GET", &api, &headers, &[], MAX_ANSWER)?;
    match r.status {
        200 => {}
        401 => return Err("tokenul GitHub e gresit sau a expirat (401)".to_string()),
        403 => return Err("GitHub a refuzat (403): limita de cereri sau token fara drept de citire".to_string()),
        404 if branch.is_some() => return Err(format!("{}{}", NOT_THERE, path)),
        // P6-351: `--hub-ia` answers 4 (not there) on these words, apart from 1 (could not ask).
        404 => return Err(format!("{}{} (sau depozitul e privat si lipseste tokenul)", path, MISSING_IN_REPO.replace("{}", repo))),
        s => return Err(format!("eroare {} de la GitHub", s)),
    }
    let j = core::str::from_utf8(&r.body).ok().and_then(|t| cyber_json::parse(t).ok()).ok_or("raspunsul GitHub nu e JSON")?;
    if j.as_array().is_some() || j.get("type").and_then(Value::as_str) != Some("file") {
        return Err(format!("{} nu e un fisier in {}", path, repo));
    }
    let content = j.get("content").and_then(Value::as_str).unwrap_or("");
    let size = j.get("size").and_then(Value::as_f64).unwrap_or(0.0) as usize;
    if content.is_empty() && size > 0 {
        return Err(format!("{} are {} KiB; iau cel mult 1024 KiB", path, size >> 10));
    }
    let data = base64::decode(content).ok_or("continut base64 stricat")?;
    if data.len() != size {
        return Err(format!("am primit {} octeti, GitHub spune {}", data.len(), size));
    }
    Ok(data)
}

/// Writes `data` as a new file `path` and reads it back; on any failure the half-written file is removed.
fn write_checked(path: &str, data: &[u8]) -> Result<(), String> {
    let _ = cyber_user::remove(path);
    let r = cyber_user::create(path, false);
    if r < 0 {
        return Err(format!("{}: {}", path, cyber_user::error_text(r)));
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, cyber_user::error_text(fd)));
    }
    for part in data.chunks(64 * 1024) {
        if cyber_user::write(fd as u64, part) != part.len() as i64 {
            cyber_user::close(fd);
            let _ = cyber_user::remove(path);
            return Err(format!("{}: scriere incompleta", path));
        }
    }
    cyber_user::close(fd);
    if read_file(path, data.len() + 1).as_deref() != Some(data) {
        let _ = cyber_user::remove(path);
        return Err(format!("{}: ce am citit inapoi nu e ce am scris", path));
    }
    Ok(())
}
