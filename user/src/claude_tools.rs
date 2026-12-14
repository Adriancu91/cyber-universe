//! The tools Claude may ask for in the chat (P6-06): read a file, list a folder, write a file, run a shell command,
//! and send a file to GitHub (P6-09, through /bin/gh-trimite).
//! Reading and listing happen at once; writing and running need Adrian's "Da" on screen (the app asks through
//! `confirm`). Paths are limited to /disk, /usb and /tmp (never /bin or /etc), without "..".
//! PLAN-OS 4.4 (P6-469): `git` — Claude works in a repository: status / diff / log / show / ramuri at once; adauga,
//! commit, ramura-noua, fetch, pull, clone and push each only after Adrian's "Da" (push: the box shows what `git push`
//! would send, and only then `--da` is added — Claude can never write `--da` or `--force` itself).

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_json::Value;

/// The largest file Claude can read, and the most output kept from a command.
const READ_MAX: usize = 32 * 1024;
const OUTPUT_MAX: usize = 8 * 1024;
/// How long a command may run before we stop waiting for it.
const COMMAND_MS: u64 = 10_000;

pub const DEFINITIONS: &str = r#"[
 {"name":"read_file","description":"Citeste un fisier text din Cyber Universe OS (doar sub /disk, /usb sau /tmp; cel mult 32 KiB).","input_schema":{"type":"object","properties":{"path":{"type":"string","description":"calea completa, de ex. /disk/note.txt"}},"required":["path"]}},
 {"name":"list_dir","description":"Listeaza un dosar (doar sub /disk, /usb sau /tmp). Dosarele se termina cu /.","input_schema":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}},
 {"name":"write_file","description":"Scrie (sau inlocuieste) un fisier text sub /disk, /usb sau /tmp. Adrian trebuie sa confirme pe ecran.","input_schema":{"type":"object","properties":{"path":{"type":"string"},"content":{"type":"string"}},"required":["path","content"]}},
 {"name":"run_command","description":"Ruleaza o comanda in shell-ul Cyber Universe (de ex. ls /disk, hw, net). Adrian trebuie sa confirme pe ecran. Iesirea e taiata la 8 KiB.","input_schema":{"type":"object","properties":{"command":{"type":"string"}},"required":["command"]}},
 {"name":"git","description":"Lucreaza intr-un depozit Git din Cyber Universe (programul git al OS-ului). comanda = cuvintele de dupa git, fara ghilimele: status --scurt, diff [fisier], log --scurt -n 5, show <commit>, ramuri (pe loc); adauga <fisiere|.>, commit (mesajul in campul mesaj), ramura-noua os/<nume>, fetch, pull, push [os/<ramura>], clone <https://...> (dosar = unde) — acestea doar dupa Da-ul lui Adrian. Push doar pe ramuri os/*, niciodata main, fara force; nu scrie --da (il pune aplicatia dupa Da).","input_schema":{"type":"object","properties":{"dosar":{"type":"string","description":"depozitul, de ex. /usb/proiecte/note (sub /disk, /usb sau /tmp, fara spatii)"},"comanda":{"type":"string","description":"de ex. status --scurt"},"mesaj":{"type":"string","description":"doar pentru commit: mesajul commit-ului"}},"required":["dosar","comanda"]}},
 {"name":"github_push","description":"Trimite un fisier (de sub /disk, /usb sau /tmp, cel mult 1 MiB) intr-un depozit GitHub, ca un commit al proprietarului tokenului din /usb/github.token. Adrian trebuie sa confirme pe ecran. Caile fara spatii.","input_schema":{"type":"object","properties":{"file":{"type":"string","description":"fisierul din Cyber Universe"},"repo":{"type":"string","description":"proprietar/depozit"},"path":{"type":"string","description":"calea in depozit, de ex. note/azi.txt"}},"required":["file","repo","path"]}}
]"#;

/// Is `path` one Claude may touch?
pub fn allowed(path: &str) -> bool {
    let inside = ["/disk", "/usb", "/tmp"].iter().any(|root| path == *root || path.starts_with(&alloc::format!("{}/", root)));
    inside && !path.split('/').any(|part| part == "..")
}

/// What a tool wants to do, before it is done.
pub enum Request {
    Read(String),
    List(String),
    Write(String, String),
    Run(String),
    /// File, repository, path in the repository.
    Push(String, String, String),
    /// P6-469: a repository, the words after `git`, the commit message (commit only).
    Git(String, Vec<String>, Option<String>),
}

/// The git commands Claude may run at once (they only read) and those that need the "Da".
const GIT_READ: [&str; 5] = ["status", "diff", "log", "show", "ramuri"];
const GIT_WRITE: [&str; 7] = ["adauga", "commit", "ramura-noua", "fetch", "pull", "push", "clone"];
/// Where Claude's commit message is put for `git commit -F`, inside the repository's `.git` (the shell splits words,
/// so the message cannot go on the line; /tmp may not exist).
fn git_message(dir: &str) -> String {
    alloc::format!("{}/.git/mesaj-claude.txt", dir.trim_end_matches('/'))
}
/// The network commands may take longer than the shell's usual wait.
const GIT_NET_MS: u64 = 180_000;

impl Request {
    /// The `git` request checked: allowed folder, known command, no `--da` / `--force`, only plain words.
    fn git_check(&self) -> Result<(), String> {
        let Request::Git(dir, words, msg) = self else { return Ok(()) };
        if !allowed(dir) || dir.contains(char::is_whitespace) {
            return Err(alloc::format!("dosarul {} nu e permis (doar /disk, /usb, /tmp, fara .. si fara spatii)", dir));
        }
        let Some(cmd) = words.first() else { return Err("comanda git e goala".to_string()) };
        if !GIT_READ.contains(&cmd.as_str()) && !GIT_WRITE.contains(&cmd.as_str()) {
            return Err(alloc::format!("git {} nu e permis aici (doar {} si {})", cmd, GIT_READ.join(", "), GIT_WRITE.join(", ")));
        }
        if let Some(w) = words.iter().find(|w| *w == "--da" || *w == "--force" || *w == "-f" || w.starts_with("--force") || *w == "-C") {
            return Err(alloc::format!("{} nu e permis: Adrian confirma pe ecran, fara force, dosarul vine din campul dosar", w))
        }
        if words.iter().any(|w| !w.chars().all(|c| c.is_ascii_graphic() || (!c.is_ascii() && !c.is_whitespace())) || w.contains(['"', '\'', ';', '|', '&'])) {
            return Err("comanda git: doar cuvinte simple (fara ghilimele, ; | &)".to_string());
        }
        if cmd == "commit" && msg.as_deref().is_none_or(|m| m.trim().is_empty()) {
            return Err("git commit: scrie mesajul in campul mesaj".to_string());
        }
        if cmd == "clone" && words.len() != 2 {
            return Err("git clone: comanda = clone <https://...>, iar dosarul = unde".to_string());
        }
        Ok(())
    }

    /// The shell line for a `git` request (`confirmed`: push gets `--da`).
    fn git_line(&self, confirmed: bool) -> String {
        let Request::Git(dir, words, _) = self else { return String::new() };
        match words[0].as_str() {
            "clone" => alloc::format!("run git clone {} {}", words[1], dir),
            "commit" => alloc::format!("run git -C {} commit -F {}", dir, git_message(dir)),
            "push" if confirmed => alloc::format!("run git -C {} {} --da", dir, words.join(" ")),
            _ => alloc::format!("run git -C {} {}", dir, words.join(" ")),
        }
    }

    /// The lines of the confirmation box, worked out when they need the computer: for push, what `git push` (without
    /// `--da`) says it would send; a refusal there goes straight back to Claude (Err), without asking Adrian.
    pub fn details_live(&self, term: &mut Option<i64>) -> Result<Vec<String>, String> {
        if let Request::Git(dir, words, _) = self {
            self.git_check()?;
            if words[0] == "push" {
                let out = run_command_for(&self.git_line(false), term, GIT_NET_MS)?;
                if !out.contains("Repeta cu --da") {
                    return Err(out);
                }
                let mut v = alloc::vec![alloc::format!("Claude vrea sa trimita pe GitHub, din {}:", dir)];
                v.extend(out.lines().filter(|l| !l.starts_with("Repeta")).map(|l| alloc::format!("  {}", l.trim_start_matches("git push: as trimite "))));
                return Ok(v);
            }
        }
        Ok(self.details())
    }
}

impl Request {
    /// Reads a tool_use block's name and input.
    pub fn from(name: &str, input: &Value) -> Result<Request, String> {
        let field = |k: &str| input.get(k).and_then(Value::as_str).map(String::from).ok_or(alloc::format!("lipseste campul {}", k));
        Ok(match name {
            "read_file" => Request::Read(field("path")?),
            "list_dir" => Request::List(field("path")?),
            "write_file" => Request::Write(field("path")?, field("content")?),
            "run_command" => Request::Run(field("command")?),
            "github_push" => Request::Push(field("file")?, field("repo")?, field("path")?),
            "git" => Request::Git(
                field("dosar")?,
                field("comanda")?.split_whitespace().map(String::from).collect(),
                input.get("mesaj").and_then(Value::as_str).map(String::from),
            ),
            other => return Err(alloc::format!("unealta necunoscuta: {}", other)),
        })
    }

    /// Writing and running need Adrian's "Da".
    pub fn needs_confirmation(&self) -> bool {
        match self {
            Request::Git(_, words, _) => !words.first().is_some_and(|c| GIT_READ.contains(&c.as_str())),
            _ => matches!(self, Request::Write(..) | Request::Run(_) | Request::Push(..)),
        }
    }

    /// One line for the conversation and the serial log.
    pub fn describe(&self) -> String {
        match self {
            Request::Read(p) => alloc::format!("citesc {}", p),
            Request::List(p) => alloc::format!("listez {}", p),
            Request::Write(p, c) => alloc::format!("scriu {} ({} octeti)", p, c.len()),
            Request::Run(c) => alloc::format!("rulez: {}", c),
            Request::Push(f, r, p) => alloc::format!("trimit pe GitHub {} -> {}:{}", f, r, p),
            Request::Git(d, w, _) => alloc::format!("git {} (in {})", w.join(" "), d),
        }
    }

    /// The lines shown in the confirmation box.
    pub fn details(&self) -> Vec<String> {
        match self {
            Request::Write(p, c) => {
                let mut v = alloc::vec![alloc::format!("Claude vrea sa scrie fisierul {}", p), alloc::format!("({} octeti), incepand cu:", c.len())];
                v.extend(c.lines().take(4).map(|l| alloc::format!("  {}", l.chars().take(40).collect::<String>())));
                v
            }
            Request::Run(c) => alloc::vec!["Claude vrea sa ruleze comanda:".to_string(), alloc::format!("  {}", c)],
            Request::Push(f, r, p) => alloc::vec![
                "Claude vrea sa trimita pe GitHub fisierul".to_string(),
                alloc::format!("  {}", f),
                alloc::format!("in depozitul {}, la {}", r, p),
            ],
            Request::Git(d, w, m) => {
                let mut v = alloc::vec![alloc::format!("Claude vrea sa ruleze in {}:", d), alloc::format!("  git {}", w.join(" "))];
                if let Some(m) = m.as_ref().filter(|_| w[0] == "commit") {
                    v.push("cu mesajul:".to_string());
                    v.extend(m.lines().take(3).map(|l| alloc::format!("  {}", l.chars().take(40).collect::<String>())));
                }
                v
            }
            _ => Vec::new(),
        }
    }

    /// Does it (after the confirmation, when one is needed). Ok = the result for Claude, Err = an error for Claude.
    pub fn run(&self, term: &mut Option<i64>) -> Result<String, String> {
        match self {
            Request::Read(p) | Request::List(p) | Request::Write(p, _) if !allowed(p) => {
                Err(alloc::format!("calea {} nu e permisa (doar /disk, /usb, /tmp, fara ..)", p))
            }
            Request::Read(p) => {
                let fd = cyber_user::open(p);
                if fd < 0 {
                    return Err(alloc::format!("{}: {}", p, cyber_user::error_text(fd)));
                }
                let mut data = Vec::new();
                let mut buf = [0u8; 2048];
                while data.len() < READ_MAX {
                    let n = cyber_user::read(fd, &mut buf);
                    if n <= 0 {
                        break;
                    }
                    data.extend_from_slice(&buf[..n as usize]);
                }
                cyber_user::close(fd);
                data.truncate(READ_MAX);
                Ok(String::from_utf8_lossy(&data).into_owned())
            }
            Request::List(p) => {
                let mut buf = alloc::vec![0u8; 8192];
                let n = cyber_user::list(p, &mut buf);
                if n < 0 {
                    return Err(alloc::format!("{}: {}", p, cyber_user::error_text(n)));
                }
                Ok(String::from_utf8_lossy(&buf[..n as usize]).into_owned())
            }
            Request::Write(p, content) => {
                let r = cyber_user::remove(p);
                let r = if r < 0 && r != cyber_user::E_NOT_FOUND { r } else { cyber_user::create(p, false) };
                let fd = if r < 0 { r } else { cyber_user::open(p) };
                if fd < 0 {
                    return Err(alloc::format!("{}: {}", p, cyber_user::error_text(fd)));
                }
                let mut done = 0;
                let bytes = content.as_bytes();
                while done < bytes.len() {
                    let n = cyber_user::write(fd as u64, &bytes[done..bytes.len().min(done + 16 * 1024)]);
                    if n <= 0 {
                        break;
                    }
                    done += n as usize;
                }
                cyber_user::close(fd);
                if done == bytes.len() { Ok(alloc::format!("scris {} ({} octeti)", p, done)) } else { Err("scriere incompleta".to_string()) }
            }
            Request::Run(command) => run_command(command, term),
            Request::Push(f, _, _) if !allowed(f) => Err(alloc::format!("fisierul {} nu e permis (doar /disk, /usb, /tmp, fara ..)", f)),
            Request::Push(f, r, p) => {
                if [f, r, p].iter().any(|x| x.is_empty() || x.contains([' ', '\n', '\t'])) {
                    return Err("fisierul, depozitul si calea trebuie sa fie fara spatii".to_string());
                }
                run_command(&alloc::format!("run gh-trimite {} {} {}", f, r, p), term)
            }
            Request::Git(dir, words, msg) => {
                self.git_check()?;
                if words[0] == "commit" {
                    let m = msg.as_deref().unwrap_or("");
                    let path = git_message(dir);
                    let _ = cyber_user::remove(&path);
                    let fd = if cyber_user::create(&path, false) < 0 { -1 } else { cyber_user::open(&path) };
                    if fd < 0 || cyber_user::write(fd as u64, m.as_bytes()) != m.len() as i64 {
                        if fd >= 0 {
                            cyber_user::close(fd);
                        }
                        return Err(alloc::format!("nu pot scrie mesajul commit-ului in {}", path));
                    }
                    cyber_user::close(fd);
                }
                let net = ["clone", "fetch", "pull", "push"].contains(&words[0].as_str());
                run_command_for(&self.git_line(true), term, if net { GIT_NET_MS } else { COMMAND_MS })
            }
        }
    }
}

/// Runs `command` in the app's own shell (a terminal, as in /bin/terminal) and returns what it printed.
pub fn run_command(command: &str, term: &mut Option<i64>) -> Result<String, String> {
    run_command_for(command, term, COMMAND_MS)
}

/// P6-223: [`run_command`] waiting up to `wait_ms` for the prompt (a signed board test from the agent's channel).
pub fn run_command_for(command: &str, term: &mut Option<i64>, wait_ms: u64) -> Result<String, String> {
    const PROMPT: &str = "cyber> ";
    let mut buf = [0u8; 2048];
    let id = match *term {
        Some(id) => id,
        None => {
            let id = cyber_user::term::open();
            if id < 0 {
                return Err("nu pot porni un shell".to_string());
            }
            // Wait for the first prompt and drop the greeting.
            let mut seen = String::new();
            for _ in 0..200 {
                let n = cyber_user::term::read(id, &mut buf);
                if n > 0 {
                    seen.push_str(&String::from_utf8_lossy(&buf[..n as usize]));
                }
                if seen.ends_with(PROMPT) {
                    break;
                }
                cyber_user::sleep_ms(10);
            }
            *term = Some(id);
            id
        }
    };
    if command.contains('\n') {
        return Err("comanda trebuie sa fie pe un singur rand".to_string());
    }
    cyber_user::term::write(id, &alloc::format!("{}\n", command));
    let mut out = String::new();
    let mut waited = 0;
    loop {
        let n = cyber_user::term::read(id, &mut buf);
        if n < 0 {
            *term = None;
            break;
        }
        if n > 0 {
            out.push_str(&String::from_utf8_lossy(&buf[..n as usize]));
            if out.len() > 4 * OUTPUT_MAX {
                out.drain(..out.len() - 2 * OUTPUT_MAX);
            }
        }
        if out.ends_with(PROMPT) {
            out.truncate(out.len() - PROMPT.len());
            break;
        }
        if waited >= wait_ms {
            out.push_str(&alloc::format!("\n(comanda inca ruleaza dupa {} s; nu mai astept)", wait_ms / 1000));
            break;
        }
        cyber_user::sleep_ms(20);
        waited += 20;
    }
    // The shell echoes the command: drop that first line.
    let out = match out.split_once('\n') {
        Some((first, rest)) if first.trim_end() == command.trim_end() => rest.to_string(),
        _ => out,
    };
    let mut out = out.trim_end().to_string();
    if out.len() > OUTPUT_MAX {
        let mut cut = OUTPUT_MAX;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str("\n(iesire taiata la 8 KiB)");
    }
    Ok(out)
}

/// A write outside the allowed folders is refused without asking Adrian (there is nothing to confirm).
pub fn allowed_request(r: &Request) -> bool {
    match r {
        Request::Write(p, _) => allowed(p),
        Request::Git(..) => r.git_check().is_ok(),
        _ => true,
    }
}
