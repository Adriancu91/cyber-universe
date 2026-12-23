//! E-mail (P6-TUF-97, row 10 of the TUF lab queue, plan step 5.6): reading the mailbox over IMAP and sending over
//! SMTP, both only through TLS 1.3 with the server certificate checked (https::open, roots in /etc/certs).
//!   email cont                                     the account used (never the password)
//!   email lista [n]                                the last n messages (20 by default)
//!   email citeste <nr | fisier.eml>                headers, text and the list of attachments
//!   email atasamente <nr> <dosar>                  saves the attachments (never over an existing file)
//!   email salveaza <nr> <fisier.eml>               saves the whole message (never over an existing file)
//!   email trimite <catre[,catre]> <subiect> <fisier-text> [atasament...]
//!   email dosare                                   the folders of the account (P6-TUF-99)
//!   email cauta <text...>                          the messages of the folder with that text (IMAP SEARCH TEXT)
//!   email necitite [n] | cu-stea [n]               only the unread / starred ones, the newest n (P6-TUF-110)
//!   email dosar <nume> <comanda...>                any command above, in that folder instead of the usual one
//!   email adrese [text] | adrese adauga <adresa>   the address book (P6-TUF-106): who was written to, newest first
//!   email ciorne                                   the drafts kept by the window (P6-TUF-107), newest first
//! The account: /usb/email.conf (else /etc/email.conf), lines `name = value`: imap, imap_port (993), smtp,
//! smtp_port (465), utilizator, adresa_mea, nume, adresa (connect there instead of resolving the names; the names must
//! still match the certificates), dosar (INBOX), parola (the password file, /usb/email.parola by default: one line,
//! never printed). The list, the search and the attachments open the folder read-only (EXAMINE, BODY.PEEK); reading a
//! message (`citeste`, Enter in the window) marks it read, as other mail programs do (P6-TUF-103); `citita` /
//! `necitita <nr>` set the mark by hand. Nothing is deleted for good (sterge = into the trash, P6-TUF-102).
//! Exit code 0 when everything asked was done, otherwise 1. The protocols and MIME are in src/mail.rs.
//! Inspiration (ideas only): command-line mail readers; the IETF RFCs named in mail.rs. No code from them.
#![no_std]
#![no_main]

extern crate alloc;

#[path = "../mail.rs"]
mod mail;
#[path = "../email_win.rs"]
mod win;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_user::https::{self, Tcp};
use cyber_user::{close, create, error_text, open, println, read, write};
use cyber_tls::Tls;

cyber_user::entry!(main);
cyber_user::heap_mare!(4 * 1024 * 1024);

#[derive(Clone)]
struct Config {
    imap: String,
    imap_port: u16,
    smtp: String,
    smtp_port: u16,
    user: String,
    me: String,
    name: String,
    address: Option<String>,
    folder: String,
    /// `trimise = <folder>` / `trimise = nu`; unset = the folder the server marks \Sent.
    sent: Option<String>,
    /// `verifica = N`: every N minutes `email veghe` looks for new mail (0 = it does not run).
    check_minutes: u32,
    password_file: String,
    file: String,
    /// P6-TUF-105: "" = the main account (`email.conf`), else the name of `email-<nume>.conf`.
    account: String,
    /// P6-TUF-108: `semnatura = <text>` (`\n` = a new line) or `semnatura = /usb/semnatura.txt`; "" = none.
    signature: String,
}

fn read_file(path: &str, max: usize) -> Result<Vec<u8>, String> {
    let fd = open(path);
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let mut out = Vec::new();
    let mut buf = alloc::vec![0u8; 64 * 1024];
    loop {
        let n = read(fd, &mut buf);
        if n < 0 {
            close(fd);
            return Err(format!("{}: {}", path, error_text(n)));
        }
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
        if out.len() > max {
            close(fd);
            return Err(format!("{}: prea mare (peste {} MiB)", path, max >> 20));
        }
    }
    close(fd);
    Ok(out)
}

/// Writes a new file (refused when the name exists).
fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    if cyber_user::stat(path) != cyber_user::E_NOT_FOUND {
        return Err(format!("{}: exista deja (nu scriu peste el)", path));
    }
    let r = create(path, false);
    let fd = if r < 0 { r } else { open(path) };
    if fd < 0 {
        return Err(format!("{}: {}", path, error_text(fd)));
    }
    let n = write(fd as u64, data);
    close(fd);
    if n != data.len() as i64 {
        return Err(format!("{}: scrierea nu a mers", path));
    }
    Ok(())
}

fn config() -> Result<Config, String> {
    config_named(None)
}

/// P6-TUF-105: the name of another account, as in `email-<nume>.conf`: small letters, digits and `-`, at most 20; the first
/// is no `-` (P6-528: `-` alone stands for the main account in the notice).
fn good_account_name(n: &str) -> bool {
    (1..=20).contains(&n.len()) && !n.starts_with('-') && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The other accounts: the `email-<nume>.conf` files on the stick, then in /etc (a name once), sorted.
fn account_names() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut buf = alloc::vec![0u8; 16 * 1024];
    for dir in ["/usb", "/etc"] {
        let n = cyber_user::list(dir, &mut buf);
        if n <= 0 {
            continue;
        }
        for name in core::str::from_utf8(&buf[..n as usize]).unwrap_or("").lines() {
            let Some(a) = name.strip_prefix("email-").and_then(|r| r.strip_suffix(".conf")) else { continue };
            if good_account_name(a) && !out.iter().any(|o| o == a) {
                out.push(a.to_string());
            }
        }
    }
    out.sort();
    out
}

/// The account `name` (None = the main one): `email[-<nume>].conf` from the stick, else from /etc; the password file
/// next to it (`email[-<nume>].parola`) unless `parola =` says another.
fn config_named(name: Option<&str>) -> Result<Config, String> {
    if let Some(n) = name {
        if !good_account_name(n) {
            return Err(format!("numele contului nu e bun: {} (litere mici, cifre si -)", n));
        }
    }
    let base = match name {
        Some(n) => format!("email-{}", n),
        None => "email".to_string(),
    };
    let mut c = Config {
        imap: String::new(),
        imap_port: 993,
        smtp: String::new(),
        smtp_port: 465,
        user: String::new(),
        me: String::new(),
        name: String::new(),
        address: None,
        folder: "INBOX".to_string(),
        sent: None,
        check_minutes: 0,
        password_file: format!("/usb/{}.parola", base),
        file: format!("/usb/{}.conf", base),
        account: name.unwrap_or("").to_string(),
        signature: String::new(),
    };
    let text = match read_file(&c.file, 16 * 1024) {
        Ok(t) => t,
        Err(_) => {
            c.file = format!("/etc/{}.conf", base);
            c.password_file = format!("/etc/{}.parola", base);
            read_file(&c.file, 16 * 1024).map_err(|_| match name {
                Some(n) => format!("nu am gasit contul {}: /usb/{}.conf (vezi: email conturi)", n, base),
                None => "nu am gasit contul: /usb/email.conf (vezi: ajutor email)".to_string(),
            })?
        }
    };
    for line in core::str::from_utf8(&text).unwrap_or("").lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim().to_string());
        if v.is_empty() {
            continue;
        }
        match k {
            "imap" => c.imap = v,
            "imap_port" => c.imap_port = v.parse().map_err(|_| format!("{}: imap_port gresit", c.file))?,
            "smtp" => c.smtp = v,
            "smtp_port" => c.smtp_port = v.parse().map_err(|_| format!("{}: smtp_port gresit", c.file))?,
            "utilizator" => c.user = v,
            "adresa_mea" => c.me = v,
            "nume" => c.name = v,
            "adresa" => c.address = Some(v),
            "dosar" => c.folder = mail::utf7_decode(&v), // either form: `Arhivă`, or as the server writes it (`Arhiv&AQM-`)
            "verifica" => {
                c.check_minutes = v.trim_end_matches("minute").trim().parse().ok().filter(|m| (1..=1440).contains(m)).ok_or(format!("{}: verifica = minute, intre 1 si 1440", c.file))?
            }
            "trimise" => c.sent = Some(mail::utf7_decode(&v)),
            "parola" => c.password_file = v,
            "semnatura" => c.signature = v,
            _ => println!("email: {}: nume necunoscut: {}", c.file, k),
        }
    }
    if c.me.is_empty() && c.user.contains('@') {
        c.me = c.user.clone();
    }
    if c.imap.is_empty() && c.smtp.is_empty() || c.user.is_empty() {
        return Err(format!("{}: lipsesc imap / smtp sau utilizator", c.file));
    }
    Ok(c)
}

/// P6-TUF-108: the lines of the account's signature (none when it has no `semnatura`). A value that starts with `/` is
/// a text file of at most 4 KiB; else `\n` in the value breaks the line. At most 12 lines; empty lines at the end go.
fn signature(c: &Config) -> Result<Vec<String>, String> {
    let v = c.signature.trim();
    let text = if v.starts_with('/') {
        let b = read_file(v, 4096).map_err(|_| format!("semnatura: nu am gasit {} (cel mult 4 KiB)", v))?;
        String::from_utf8(b).map_err(|_| format!("semnatura: {} nu e text UTF-8", v))?
    } else {
        v.replace("\\n", "\n")
    };
    let mut lines: Vec<String> = text.trim_start_matches('\u{feff}').lines().map(|l| l.trim_end().to_string()).collect();
    // P6-532: a file copied with its own `-- ` line on top must not have two.
    if lines.first().is_some_and(|l| l == "--") {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    if lines.len() > 12 {
        return Err(format!("semnatura: {} randuri, cel mult 12", lines.len()));
    }
    Ok(lines)
}

/// The signature's block as it goes in a letter: the usual `-- ` line (RFC 3676 4.3), then the signature. Empty = none.
fn signature_block(sig: &[String]) -> Vec<String> {
    if sig.is_empty() {
        return Vec::new();
    }
    let mut b = alloc::vec!["-- ".to_string()];
    b.extend(sig.iter().cloned());
    b
}

/// The text with the signature at its end, unless it already has a signature block (written by hand, or kept so in a
/// draft): a letter is never signed twice.
fn signed(text: &str, sig: &[String]) -> String {
    // P6-532: `lines` also takes the \r\n of a text written in Windows.
    if sig.is_empty() || text.lines().any(|l| l == "-- ") {
        return text.to_string();
    }
    let body = text.trim_end();
    let mut t = String::new();
    if !body.is_empty() {
        t.push_str(body);
        t.push_str("\n\n");
    }
    t.push_str(&signature_block(sig).join("\n"));
    t.push('\n');
    t
}

fn password(c: &Config) -> Result<String, String> {
    // P6-513: the kernel hides this file from every program that does not ask for it by name.
    let _ = cyber_user::rights::ask_secret(&c.password_file);
    let p = read_file(&c.password_file, 4096).map_err(|_| format!("nu am gasit parola: {} (un singur rand)", c.password_file))?;
    let p = core::str::from_utf8(&p).map_err(|_| "parola nu e text UTF-8".to_string())?;
    let p = p.lines().next().unwrap_or("").trim_end_matches('\r');
    if p.is_empty() {
        return Err(format!("{}: parola e goala", c.password_file));
    }
    Ok(p.to_string())
}

/// TLS under the protocols.
struct TlsConn<'b> {
    io: Tcp,
    tls: Tls<'b>,
}

impl mail::Conn for TlsConn<'_> {
    fn send(&mut self, data: &[u8]) -> Result<(), String> {
        self.tls.send(&mut self.io, data).map_err(|e| format!("trimiterea pe TLS: {:?}", e))
    }
    fn recv(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        self.tls.recv(&mut self.io, buf).map_err(|e| format!("primirea pe TLS: {:?}", e))
    }
}

fn connect<'b>(host: &str, port: u16, address: Option<&str>, buf: &'b mut [u8]) -> Result<TlsConn<'b>, String> {
    let (io, tls) = https::open("email", host, port, address, buf).ok_or_else(|| format!("nu ma pot lega la {}:{}", host, port))?;
    Ok(TlsConn { io, tls })
}

fn imap_session<T>(c: &Config, f: impl FnOnce(&mut mail::Imap<TlsConn>) -> Result<T, String>) -> Result<T, String> {
    imap_login(c, |imap| {
        imap.examine(&c.folder)?;
        f(imap)
    })
}

/// The same, with no folder opened (the list of folders must work when the current one cannot be opened).
fn imap_login<T>(c: &Config, f: impl FnOnce(&mut mail::Imap<TlsConn>) -> Result<T, String>) -> Result<T, String> {
    if c.imap.is_empty() {
        return Err(format!("{}: lipseste imap", c.file));
    }
    let pass = password(c)?;
    let mut buf = alloc::vec![0u8; cyber_tls::MIN_BUFFER];
    let conn = connect(&c.imap, c.imap_port, c.address.as_deref(), &mut buf)?;
    let mut imap = mail::Imap::start(conn)?;
    imap.login(&c.user, &pass)?;
    let r = f(&mut imap);
    imap.logout();
    r
}

fn size_text(n: u64) -> String {
    if n < 1024 { format!("{} o", n) } else if n < 1024 * 1024 { format!("{} KiB", n.div_ceil(1024)) } else { format!("{} MiB", n.div_ceil(1024 * 1024)) }
}

/// "Wed, 16 Dec 2026 10:00:00 +0200" -> "16 Dec 2026 10:00".
fn short_date(d: &str) -> String {
    let d = d.split_once(", ").map(|(_, r)| r).unwrap_or(d);
    let mut w = d.split_whitespace();
    let parts: Vec<&str> = w.by_ref().take(4).collect();
    if parts.len() == 4 {
        format!("{} {} {} {}", parts[0], parts[1], parts[2], parts[3].get(..5).unwrap_or(parts[3]))
    } else {
        d.to_string()
    }
}

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n - 1).chain(core::iter::once('~')).collect() }
}

fn number(s: &str) -> Result<u32, String> {
    s.parse::<u32>().ok().filter(|&n| n > 0).ok_or_else(|| format!("numarul scrisorii nu e bun: {}", s))
}

fn list(c: &Config, n: u32) -> Result<(), String> {
    imap_session(c, |imap| {
        let total = imap.exists;
        seen_now(c, imap);
        let first = if total > n { total - n + 1 } else { 1 };
        let l = imap.summaries(first, total)?;
        println!("email: {} scrisori in {}{}", total, c.folder, unread_text(&l, total as usize));
        // P6-TUF-103: `*` before the number = not read yet.
        for s in l.iter().rev() {
            println!("{}", summary_line(s));
        }
        Ok(())
    })
}

fn show(raw: &[u8]) {
    let m = mail::parse(raw);
    println!("De la:   {}", m.from);
    println!("Catre:   {}", m.to);
    if !m.cc.is_empty() {
        println!("Cc:      {}", m.cc);
    }
    println!("Data:    {}", m.date);
    println!("Subiect: {}", m.subject);
    println!();
    for l in m.text.trim_end().lines() {
        println!("{}", l.trim_end_matches('\r'));
    }
    if m.from_html {
        println!("(textul vine din HTML, fara aspectul lui)");
    }
    println!();
    println!("atasamente: {}", m.attachments.len());
    for (i, a) in m.attachments.iter().enumerate() {
        println!("  [{}] {} ({}, {})", i + 1, a.name, a.ctype, size_text(a.data.len() as u64));
    }
}

fn fetch(c: &Config, n: u32) -> Result<Vec<u8>, String> {
    imap_session(c, |imap| {
        if n > imap.exists {
            return Err(format!("scrisoarea {} nu exista (sunt {})", n, imap.exists));
        }
        imap.message(n)
    })
}

/// One message of a list; `*` before the number = not read yet (P6-TUF-103); `[stea]` at the end = marked important
/// (P6-TUF-109); `[atasamente]` after it = sent with files (P6-TUF-115).
fn summary_line(s: &mail::Summary) -> String {
    let mark = if s.seen { ' ' } else { '*' };
    let star = if s.flagged { "  [stea]" } else { "" };
    let clip = if s.attached { "  [atasamente]" } else { "" };
    format!("{}{:>4}  {}  {}  --  {}  ({}){}{}", mark, s.number, short_date(&s.date), cut(&s.from, 40), cut(&s.subject, 60), size_text(s.size), star, clip)
}

/// ", 2 necitite", or nothing. When the list holds only the newest of `total`, it says so (P6-524): older ones may be
/// unread too.
fn unread_text(l: &[mail::Summary], total: usize) -> String {
    let k = l.iter().filter(|s| !s.seen).count();
    if k == 0 {
        return String::new();
    }
    let of = if total > l.len() { format!(" din ultimele {}", l.len()) } else { String::new() };
    format!(", {} {}{}", k, if k == 1 { "necitita" } else { "necitite" }, of)
}

/// P6-TUF-103: message `n` to read, marked as read on the server when it was not (the folder opened with SELECT;
/// BODY.PEEK, then UID STORE, so a message that cannot be fetched is never marked). `uid` (from the window's list)
/// makes sure it is still the same message. The second value: whether it is read now on the server (it may have been read
/// on the phone meanwhile, P6-524); the third: what happened to the mark, when it changed or failed.
fn read_message(c: &Config, n: u32, uid: Option<u32>) -> Result<(Vec<u8>, bool, Option<String>), String> {
    imap_login(c, |imap| {
        imap.select(&c.folder)?;
        let s = imap.summaries(n, n)?.into_iter().find(|s| s.number == n).ok_or(format!("scrisoarea {} nu exista (sunt {})", n, imap.exists))?;
        if uid.is_some_and(|u| u != s.uid) {
            return Err("lista s-a schimbat intre timp; reincarc-o (Ctrl+L / email lista)".to_string());
        }
        let raw = imap.message(n)?;
        if s.seen || s.uid == 0 {
            return Ok((raw, s.seen, None));
        }
        Ok(match imap.store_seen(s.uid, true) {
            Ok(()) => (raw, true, Some("marcata citita".to_string())),
            Err(e) => (raw, false, Some(format!("nu am putut-o marca citita ({})", e))),
        })
    })
}

/// P6-TUF-103: marks message `n` as read (`seen`) or not; Ctrl+U in the window, `email citita / necitita <nr>`.
fn set_seen(c: &Config, n: u32, uid: Option<u32>, seen: bool) -> Result<String, String> {
    imap_login(c, |imap| {
        imap.select(&c.folder)?;
        let s = imap.summaries(n, n)?.into_iter().find(|s| s.number == n).ok_or(format!("scrisoarea {} nu exista in {}", n, c.folder))?;
        if s.uid == 0 || uid.is_some_and(|u| u != s.uid) {
            return Err("lista s-a schimbat intre timp; reincarc-o (Ctrl+L / email lista)".to_string());
        }
        imap.store_seen(s.uid, seen)?;
        Ok(format!("scrisoarea {} marcata {}: {}", n, if seen { "citita" } else { "necitita" }, s.subject))
    })
}

/// P6-TUF-109: puts the star on message `n` (`on`) or takes it away; Ctrl+I in the window, `email stea / fara-stea <nr>`.
fn set_flagged(c: &Config, n: u32, uid: Option<u32>, on: bool) -> Result<String, String> {
    imap_login(c, |imap| {
        imap.select(&c.folder)?;
        let s = imap.summaries(n, n)?.into_iter().find(|s| s.number == n).ok_or(format!("scrisoarea {} nu exista in {}", n, c.folder))?;
        if s.uid == 0 || uid.is_some_and(|u| u != s.uid) {
            return Err("lista s-a schimbat intre timp; reincarc-o (Ctrl+L / email lista)".to_string());
        }
        imap.store_flagged(s.uid, on)?;
        Ok(format!("scrisoarea {} {}: {}", n, if on { "are stea" } else { "fara stea" }, s.subject))
    })
}

/// P6-TUF-111: what the window does to the messages chosen with Space.
pub enum Many {
    Seen(bool),
    Flagged(bool),
    /// To that folder (None = the trash).
    Move(Option<String>),
}

/// P6-TUF-111: `what` for every message of the open folder with one of `uids` (from the window's list), in one session.
/// By UID, so the numbers moving after each MOVE do not matter; a UID gone meanwhile (moved from the phone) is counted.
/// P6-538: `validity` is the folder's UIDVALIDITY when the list came: another one now means that the same UIDs may be
/// other messages (RFC 3501 2.3.1.1), so nothing is done. A refusal half way says how many were done before it.
fn act_on_many(c: &Config, uids: &[u32], validity: u32, what: &Many) -> Result<String, String> {
    imap_login(c, |imap| {
        let target = match what {
            Many::Move(d) => Some(move_target(c, imap, d.as_deref())?),
            _ => None,
        };
        imap.select(&c.folder)?;
        if imap.uid_validity != validity {
            return Err("dosarul s-a schimbat intre timp; alege din nou".to_string());
        }
        let there = imap.search_uid_set(uids)?;
        let done_text = |done: usize| {
            let one = done == 1;
            let did = match what {
                Many::Seen(true) => (if one { "marcata citita" } else { "marcate citite" }).to_string(),
                Many::Seen(false) => (if one { "marcata necitita" } else { "marcate necitite" }).to_string(),
                Many::Flagged(true) => "cu stea".to_string(),
                Many::Flagged(false) => "fara stea".to_string(),
                Many::Move(_) => format!("{} in {}", if one { "mutata" } else { "mutate" }, target.as_deref().unwrap_or("")),
            };
            format!("{} {} {}", done, if one { "scrisoare" } else { "scrisori" }, did)
        };
        let mut done = 0;
        for &u in uids.iter().filter(|u| there.contains(u)) {
            let r = match what {
                Many::Seen(on) => imap.store_seen(u, *on).map(|_| None),
                Many::Flagged(on) => imap.store_flagged(u, *on).map(|_| None),
                Many::Move(_) => imap.move_uid(u, target.as_deref().unwrap_or("")),
            };
            match r {
                Err(e) if done == 0 => return Err(e),
                Err(e) => return Err(format!("{}; apoi: {}", done_text(done), e)),
                Ok(to) => {
                    // As in move_message: back in INBOX it is not new mail.
                    if target.as_deref().is_some_and(|t| t.eq_ignore_ascii_case("INBOX"))
                        && let (Some((validity, at)), Some((v, next, exists))) = (to, read_seen(c))
                        && (validity, at) == (v, next)
                    {
                        write_state(c, v, next.saturating_add(1), exists.saturating_add(1));
                    }
                }
            }
            done += 1;
        }
        let gone = uids.len() - done;
        let gone = match gone {
            0 => String::new(),
            1 => format!(" (1 nu mai era in {})", c.folder),
            g => format!(" ({} nu mai erau in {})", g, c.folder),
        };
        Ok(format!("{}{}", done_text(done), gone))
    })
}

fn save_attachments(c: &Config, n: u32, dir: &str) -> Result<bool, String> {
    let raw = fetch(c, n)?;
    let m = mail::parse(&raw);
    if m.attachments.is_empty() {
        println!("email: scrisoarea {} nu are atasamente", n);
        return Ok(true);
    }
    let dir = dir.trim_end_matches('/');
    if cyber_user::stat(dir) == cyber_user::E_NOT_FOUND {
        let r = create(dir, true);
        if r < 0 {
            return Err(format!("{}: {}", dir, error_text(r)));
        }
    }
    let mut all = true;
    for a in &m.attachments {
        let path = format!("{}/{}", dir, a.name);
        match write_new(&path, &a.data) {
            Ok(()) => println!("email: salvat {} ({})", path, size_text(a.data.len() as u64)),
            Err(e) => {
                println!("email: {}", e);
                all = false;
            }
        }
    }
    Ok(all)
}

/// P6-540: whether `path` is the password of this account (`password_file`) or of any other (`email.parola`,
/// `email-<nume>.parola`, the names the kernel hides from the other programs). Any case: the stick does not tell them apart.
fn is_password(path: &str, password_file: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    path.eq_ignore_ascii_case(password_file) || name == "email.parola" || (name.starts_with("email-") && name.ends_with(".parola"))
}

/// The attachments named by `files`, read whole (their total under 3/4 of the largest message).
/// P6-540: a password is never sent (nor shown in the files' list).
fn read_attachments(files: &[&str], password_file: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut atts: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total = 0;
    for f in files {
        if is_password(f, password_file) {
            return Err(format!("{}: e fisierul cu parola, nu se trimite", f));
        }
        let d = read_file(f, mail::MAX_MESSAGE)?;
        total += d.len();
        if total > mail::MAX_MESSAGE * 3 / 4 {
            return Err(format!("atasamentele au peste {} MiB", mail::MAX_MESSAGE * 3 / 4 >> 20));
        }
        atts.push((f.rsplit('/').next().unwrap_or(f).to_string(), d));
    }
    Ok(atts)
}

/// Composes and sends one message; returns the line that says what was sent.
fn send_message(c: &Config, to: &str, subject: &str, text: &str, atts: &[(String, Vec<u8>)], in_reply_to: &str) -> Result<String, String> {
    let to = mail::address_list(to); // P6-TUF-104: a comma inside "Pop, Ion" does not split
    let msg = compose_and_send(c, &to, subject, text, atts, in_reply_to)?;
    let mut done = format!("trimis catre {} ({} atasamente, {})", to.join(", "), atts.len(), size_text(msg.len() as u64));
    if let Some(note) = keep_sent(c, &msg) {
        done.push_str("; ");
        done.push_str(&note);
    }
    // P6-TUF-106: whoever was written to goes into the address book; a book that cannot be written does not undo the letter.
    if let Err(e) = remember(&c.me, &to) {
        done.push_str("; agenda: ");
        done.push_str(&e);
    }
    Ok(done)
}

/// The letter built and handed to the SMTP server; gives its bytes. No copy in the sent folder, no address book
/// (`email proba` uses it alone, P6-585).
fn compose_and_send(c: &Config, to: &[String], subject: &str, text: &str, atts: &[(String, Vec<u8>)], in_reply_to: &str) -> Result<Vec<u8>, String> {
    if c.smtp.is_empty() {
        return Err(format!("{}: lipseste smtp", c.file));
    }
    if c.me.is_empty() {
        return Err(format!("{}: lipseste adresa_mea", c.file));
    }
    let Some(t) = cyber_user::time() else { return Err("ceasul nu e disponibil".to_string()) };
    let mut sbuf = [0u8; 4096];
    let settings = cyber_user::settings::read(&mut sbuf);
    let date = mail::date_header(
        (t.year, t.month, t.day, t.hour, t.minute, t.second),
        cyber_user::settings::utc_shift(settings),
        cyber_user::settings::time_zone(settings),
    );
    let mut random = [0u8; 16];
    if !cyber_user::random(&mut random) {
        return Err("numere aleatoare indisponibile".to_string());
    }
    let from = if c.name.is_empty() { c.me.clone() } else { format!("{} <{}>", mail::encode_words(&c.name).replace("\r\n ", " "), c.me) };
    let msg = mail::compose(&mail::Outgoing { from: &from, to, subject, text, attachments: atts, date: &date, random, in_reply_to })?;
    let pass = password(c)?;
    let mut buf = alloc::vec![0u8; cyber_tls::MIN_BUFFER];
    let conn = connect(&c.smtp, c.smtp_port, c.address.as_deref(), &mut buf)?;
    let mut smtp = mail::Smtp::start(conn, &c.user, &pass)?;
    let r = smtp.send(&c.me, to, &msg);
    smtp.quit();
    r?;
    Ok(msg)
}

/// P6-TUF-106: the address book, one address per line (`Nume <adresa>` or just `adresa`), the last one written to first.
/// It fills itself with each letter sent; `email adrese adauga` adds by hand; the file can be edited (nothing else is
/// kept in it). Shared by all the accounts: the people are the same.
pub const BOOK_FILE: &str = "email/adrese.txt";
const BOOK_MAX: usize = 500;

/// The book; empty when it cannot be read (to show or to choose from; `remember` must not write over such a book).
fn read_book() -> Vec<String> {
    load_book().unwrap_or_default()
}

/// P6-531: the book, empty only when there is none. A file that is there but cannot be read is an error, so that one bad
/// read of the stick does not end with the whole book replaced by the last letter's addresses.
fn load_book() -> Result<Vec<String>, String> {
    let path = at_root(BOOK_FILE);
    // `replace_file` was cut between removing the old file and renaming the new one: the new one is whole.
    let new = format!("{}.nou", path);
    let path = if cyber_user::stat(&path) == cyber_user::E_NOT_FOUND { new } else { path };
    if cyber_user::stat(&path) == cyber_user::E_NOT_FOUND {
        return Ok(Vec::new());
    }
    let t = read_file(&path, 1 << 20)?;
    // A line edited by hand may hold several addresses.
    let mut book: Vec<String> = Vec::new();
    for item in String::from_utf8_lossy(&t).lines().flat_map(mail::address_list) {
        if let Some(bare) = mail::addr_spec(&item) {
            book.push(book_entry(&item, &bare));
        }
    }
    Ok(book)
}

/// One item of a "Catre" field as the book keeps it: as written, when it reads back as exactly this one address, also with
/// another one after it (P6-531: after a name with one quote only, the next address would vanish inside the quotes); else bare.
fn book_entry(item: &str, bare: &str) -> String {
    let item = item.trim();
    let two = mail::address_list(&format!("{}, x@y.ro", item));
    if two.len() == 2 && two[0] == item && !item.chars().any(|c| c.is_control()) && item.chars().count() <= 200 { item.to_string() } else { bare.to_string() }
}

/// Puts these at the top of the book, in this order; my own address is left out. A known address keeps the name it had
/// when it now comes bare, and takes the new one when it comes with a name. Returns how many were not there before.
fn remember(me: &str, items: &[String]) -> Result<usize, String> {
    let mut book = load_book()?;
    let before = book.clone();
    let mut added = 0;
    for item in items.iter().rev() {
        let Some(bare) = mail::addr_spec(item) else { continue };
        if bare.eq_ignore_ascii_case(me) {
            continue;
        }
        let mut entry = book_entry(item, &bare);
        match book.iter().position(|e| mail::addr_spec(e).is_some_and(|a| a.eq_ignore_ascii_case(&bare))) {
            Some(i) => {
                let old = book.remove(i);
                if entry == bare {
                    entry = old;
                }
            }
            None => added += 1,
        }
        book.insert(0, entry);
    }
    book.truncate(BOOK_MAX);
    if book != before {
        replace_file(BOOK_FILE, alloc::format!("{}\n", book.join("\n")).as_bytes())?;
    }
    Ok(added)
}

/// Lower case without the Romanian marks, so that "s" finds "Ștefan" and "tara" finds "Țăran".
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'ă' | 'â' | 'á' | 'à' | 'ä' => 'a',
            'î' | 'í' => 'i',
            'ș' | 'ş' => 's',
            'ț' | 'ţ' => 't',
            'é' | 'è' | 'ë' => 'e',
            'ó' | 'ö' => 'o',
            'ú' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

/// The entries of the book for what is being typed: a word of the name or the address starts with it. `taken` = the
/// addresses already in the field (left out). At most `max`, in the book's order (the last written to first).
fn book_matches(book: &[String], typed: &str, taken: &[String], max: usize) -> Vec<String> {
    let t = fold(typed.trim());
    if t.is_empty() {
        return Vec::new();
    }
    book.iter()
        .filter(|e| {
            let Some(bare) = mail::addr_spec(e) else { return false };
            if taken.iter().any(|a| a.eq_ignore_ascii_case(&bare)) {
                return false;
            }
            let name = e.split('<').next().unwrap_or("");
            fold(&bare).starts_with(&t) || fold(e).starts_with(&t) || fold(name).split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && w.starts_with(&t))
        })
        .take(max)
        .cloned()
        .collect()
}

/// P6-531: an entry in `n` columns: the name is cut, never the address (a long name must not hide who gets the letter).
fn book_shown(e: &str, n: usize) -> String {
    match mail::addr_spec(e) {
        Some(bare) if e.chars().count() > n && bare.len() + 6 <= n => {
            let name = e.rfind('<').map_or("", |p| e[..p].trim());
            format!("{} <{}>", cut(name, n - bare.len() - 3), bare)
        }
        _ => cut(e, n),
    }
}

/// `email adrese [text]` and `email adrese adauga <adresa...>`.
fn book_command(args: &[&str]) -> Result<bool, String> {
    if args.first() == Some(&"adauga") {
        let text = args[1..].join(" ");
        let items = mail::address_list(&text);
        if items.is_empty() {
            return Err("folosire: email adrese adauga <adresa>".to_string());
        }
        if let Some(bad) = items.iter().find(|i| mail::addr_spec(i).is_none()) {
            return Err(format!("adresa nu e buna: {}", bad));
        }
        let me = config().map(|c| c.me).unwrap_or_default();
        let n = remember(&me, &items)?;
        println!("email: agenda: {} adrese noi, {} cunoscute ({})", n, items.len() - n, at_root(BOOK_FILE));
        return Ok(true);
    }
    let book = load_book()?;
    if book.is_empty() {
        println!("email: agenda e goala ({}); se umple singura cu cei carora le scrii", at_root(BOOK_FILE));
        return Ok(true);
    }
    let shown = if args.is_empty() { book.clone() } else { book_matches(&book, &args.join(" "), &[], BOOK_MAX) };
    if args.is_empty() {
        println!("email: agenda: {} adrese ({})", book.len(), at_root(BOOK_FILE));
    } else {
        println!("email: agenda: {} potriviri pentru \"{}\"", shown.len(), args.join(" "));
    }
    for e in &shown {
        println!("  {}", e);
    }
    Ok(!shown.is_empty())
}

/// A header of the raw message, as written (a Message-ID, the raw To / Cc).
fn raw_header(m: &mail::Message, name: &str) -> String {
    m.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string()).unwrap_or_default()
}

/// P6-TUF-104: the subject of a forward ("Fwd: ..." once).
fn forward_subject(m: &mail::Message) -> String {
    let s = m.subject.trim();
    if s.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("fwd:")) || s.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("fw:")) {
        s.to_string()
    } else {
        format!("Fwd: {}", s)
    }
}

/// The text of a forward: `intro`, then the old message's headers and its text as it was (not quoted with `>`).
fn forward_text(m: &mail::Message, intro: &str) -> String {
    let mut t = String::new();
    if !intro.trim().is_empty() {
        t.push_str(intro.trim_end());
        t.push('\n');
    }
    t.push_str("\n---------- Scrisoare redirectionata ----------\n");
    for (label, v) in [("De la", &m.from), ("Data", &m.date), ("Subiect", &m.subject), ("Catre", &m.to), ("Cc", &m.cc)] {
        if !v.is_empty() {
            t.push_str(&format!("{}: {}\n", label, v));
        }
    }
    t.push('\n');
    for l in m.text.trim_end().lines() {
        t.push_str(l.trim_end_matches('\r'));
        t.push('\n');
    }
    t
}

/// The attachments of a message, to go along with its forward.
fn carried(m: &mail::Message) -> Vec<(String, Vec<u8>)> {
    m.attachments.iter().map(|a| (a.name.clone(), a.data.clone())).collect()
}

/// P6-526: one item of an address header as it goes in the "Catre" field: the decoded name with its address — only when
/// the field reads it back as exactly this one address. A name that would not survive (a comma, a quote, a `<`, a line
/// break hidden in an encoded word) goes as the bare address: else the letter went to nobody, or to someone the name
/// chose. None = not an address.
fn shown_address(item: &str) -> Option<String> {
    let bare = mail::addr_spec(item)?;
    let shown = mail::decode_words(item);
    let one = mail::address_list(&shown);
    let same = one.len() == 1 && one[0] == shown.trim() && mail::addr_spec(&shown).as_deref() == Some(bare.as_str());
    let plain = !shown.chars().any(|c| c.is_control() || c == '"') && shown.matches('<').count() <= 1;
    Some(if same && plain { shown.trim().to_string() } else { bare })
}

/// The "Catre" field of a plain reply: Reply-To, else From.
fn reply_one(m: &mail::Message) -> String {
    let who = [raw_header(m, "reply-to"), raw_header(m, "from")].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
    let out: Vec<String> = mail::address_list(&who).iter().filter_map(|i| shown_address(i)).collect();
    if out.is_empty() { m.from.clone() } else { out.join(", ") }
}

/// P6-TUF-104, "reply to all": the one who wrote (Reply-To, else From), then everyone in To and Cc, without my own
/// address and without doubles; as a "Catre" field. A name that would not survive the field (a comma, a quote) goes as
/// the bare address.
fn reply_all(c: &Config, m: &mail::Message) -> String {
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    let first = [raw_header(m, "reply-to"), raw_header(m, "from")].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
    for list in [first, raw_header(m, "to"), raw_header(m, "cc")] {
        for item in mail::address_list(&list) {
            let Some(a) = mail::addr_spec(&item) else { continue };
            let key = a.to_ascii_lowercase();
            if key == c.me.to_ascii_lowercase() || key == c.user.to_ascii_lowercase() || seen.contains(&key) {
                continue;
            }
            seen.push(key);
            out.push(shown_address(&item).unwrap_or(a));
        }
    }
    out.join(", ")
}

/// `email redirectioneaza <nr> <catre> [fisier-text]`: message `n` to someone else, with its attachments.
fn forward(c: &Config, n: u32, to: &str, intro_file: Option<&str>) -> Result<(), String> {
    let intro = match intro_file {
        Some(f) => {
            let b = read_file(f, 1024 * 1024)?;
            String::from_utf8(b).map_err(|_| format!("{}: nu e text UTF-8", f))?
        }
        None => String::new(),
    };
    let intro = signed(&intro, &signature(c)?);
    let raw = fetch(c, n)?;
    let m = mail::parse(&raw);
    println!("email: {}", send_message(c, to, &forward_subject(&m), &forward_text(&m, &intro), &carried(&m), "")?);
    Ok(())
}

/// Mail providers whose SMTP server itself keeps a copy in the sent folder (a second copy would be a double).
const KEEPS_SENT: [&str; 6] = ["gmail.com", "googlemail.com", "outlook.com", "office365.com", "hotmail.com", "live.com"];

/// Whether the provider keeps the copy: both servers must be its own. (Sending through Gmail for a mailbox kept elsewhere
/// puts the copy in the Gmail account, not in this one.)
fn server_keeps_sent(c: &Config) -> bool {
    let known = |host: &str| {
        let host = host.to_ascii_lowercase();
        KEEPS_SENT.iter().any(|d| host == *d || host.ends_with(&format!(".{}", d)))
    };
    known(&c.imap) && known(&c.smtp)
}

/// After a message went out: a copy (marked as read) in the account's sent folder, as other mail programs keep it.
/// Says what happened; None when the account has no IMAP. A failed copy does not undo the sending.
fn keep_sent(c: &Config, msg: &[u8]) -> Option<String> {
    if c.imap.is_empty() {
        return None;
    }
    let named = match c.sent.as_deref() {
        Some(f) if f.eq_ignore_ascii_case("nu") => return Some("fara copie (trimise = nu)".to_string()),
        Some(f) => Some(f.to_string()),
        None if server_keeps_sent(c) => return Some("copia o pastreaza serverul".to_string()),
        None => None,
    };
    // One IMAP session: the folder list (when the account names none), then the copy.
    let r = imap_login(c, |imap| {
        let folder = match named {
            Some(f) => f,
            None => match imap.folders()?.into_iter().find(|f| folder_kind(&f.flags) == "trimise") {
                Some(f) => f.name,
                None => return Ok(None),
            },
        };
        imap.append(&folder, msg)?;
        Ok(Some(folder))
    });
    Some(match r {
        Ok(Some(folder)) => format!("copie in {}", folder),
        Ok(None) => "fara copie: contul nu are dosar de trimise (vezi: trimise = <dosar>)".to_string(),
        Err(e) => format!("copia nu a mers: {}", e),
    })
}

fn send(c: &Config, to: &str, subject: &str, text_file: &str, files: &[&str]) -> Result<(), String> {
    let text = read_file(text_file, 1024 * 1024)?;
    let text = core::str::from_utf8(&text).map_err(|_| format!("{}: nu e text UTF-8", text_file))?;
    let text = signed(text, &signature(c)?);
    let atts = read_attachments(files, &c.password_file)?;
    println!("email: {}", send_message(c, to, subject, &text, &atts, "")?);
    Ok(())
}

/// The kind of a folder from its special-use flag (RFC 6154), in Romanian; empty when it has none.
fn folder_kind(flags: &str) -> &'static str {
    let f = flags.to_ascii_lowercase();
    [("\\sent", "trimise"), ("\\drafts", "ciorne"), ("\\trash", "cos"), ("\\junk", "nedorite"), ("\\archive", "arhiva"), ("\\all", "toate"), ("\\flagged", "cu stea")]
        .iter()
        .find(|(k, _)| f.split_ascii_whitespace().any(|w| w == *k))
        .map_or("", |(_, v)| v)
}

fn folders(c: &Config) -> Result<Vec<mail::Folder>, String> {
    imap_login(c, |imap| imap.folders())
}

fn print_folders(c: &Config) -> Result<(), String> {
    let f = folders(c)?;
    println!("email: {} dosare", f.len());
    for d in &f {
        let k = folder_kind(&d.flags);
        println!("  {}{}", d.name, if k.is_empty() { String::new() } else { format!("  ({})", k) });
    }
    Ok(())
}

/// The newest `shown` messages of the folder with `text` (empty = any) that pass `filter`: (how many matched, their
/// short looks, newest first, the folder's UIDVALIDITY).
fn search(c: &Config, text: &str, filter: mail::Filter, shown: usize) -> Result<(usize, Vec<mail::Summary>, u32), String> {
    imap_session(c, |imap| {
        let found = imap.search(text, filter)?;
        let last = &found[found.len().saturating_sub(shown)..];
        let mut l = imap.summaries_of(last)?;
        l.reverse();
        Ok((found.len(), l, imap.uid_validity))
    })
}

fn print_search(c: &Config, text: &str) -> Result<(), String> {
    let (n, l, _) = search(c, text, mail::Filter::All, 50)?;
    println!("email: {} scrisori cu \"{}\" in {}", n, text, c.folder);
    for s in &l {
        println!("{}", summary_line(s));
    }
    Ok(())
}

/// P6-TUF-110: "necitite" / "cu stea", the words for a filter after the number of messages.
fn filter_text(f: mail::Filter) -> &'static str {
    match f {
        mail::Filter::All => "",
        mail::Filter::Unread => " necitite",
        mail::Filter::Starred => " cu stea",
    }
}

/// P6-TUF-110: `email necitite [n]`, `email cu-stea [n]`: the newest n of those in the whole folder (the server
/// searches, so an old unread message is found too).
fn print_filtered(c: &Config, filter: mail::Filter, n: usize) -> Result<(), String> {
    let (total, l, _) = search(c, "", filter, n)?;
    let of = if total > l.len() { format!(" (aici ultimele {})", l.len()) } else { String::new() };
    println!("email: {} scrisori{} in {}{}", total, filter_text(filter), c.folder, of);
    for s in &l {
        println!("{}", summary_line(s));
    }
    Ok(())
}

/// P6-TUF-101: the new mail. What was last seen in INBOX (`noi.stare`) and the notice for the desktop's bar
/// (`veste.txt`: the text, "AAAA-LL-ZZ HH:MM", how many messages it stands for), both in <stick or disk>/email/.
const SEEN_FILE: &str = "email/noi.stare";

/// P6-TUF-105: each account has its own last look (`noi.stare`, `noi-<nume>.stare`).
fn seen_file(c: &Config) -> String {
    if c.account.is_empty() { SEEN_FILE.to_string() } else { format!("email/noi-{}.stare", c.account) }
}

/// The accounts the notice on the bar speaks for and how many messages of each (P6-528), from its 4th line
/// (`-:1 birou:2`; `-` = the main one), the one its text is about last; no 4th line = the main one, with the 3rd.
fn notice_accounts() -> Vec<(String, usize)> {
    let Ok(t) = read_file(&at_root(NOTICE_FILE), 4096) else { return Vec::new() };
    let t = core::str::from_utf8(&t).unwrap_or("");
    let mut l = t.lines().skip(2);
    let total = l.next().and_then(|n| n.trim().parse().ok()).unwrap_or(0);
    match l.next() {
        Some(l) if !l.trim().is_empty() => {
            l.split_ascii_whitespace().filter_map(|w| w.split_once(':')).map(|(a, n)| (a.to_string(), n.parse().unwrap_or(0))).collect()
        }
        _ => alloc::vec![("-".to_string(), total)],
    }
}

/// Puts the notice on the bar: `text`, the hour, the total, and the accounts when one is not the main one.
fn write_notice(text: &str, stamp: &str, accounts: &[(String, usize)]) -> Result<(), String> {
    let total: usize = accounts.iter().map(|(_, n)| n).sum();
    // With the main account alone the file stays as before (no 4th line).
    let who = if accounts.iter().all(|(a, _)| a == "-") {
        String::new()
    } else {
        let w: Vec<String> = accounts.iter().map(|(a, n)| format!("{}:{}", a, n)).collect();
        format!("{}\n", w.join(" "))
    };
    replace_file(NOTICE_FILE, format!("{}\n{}\n{}\n{}", text, stamp, total, who).as_bytes())
}

fn account_key(c: &Config) -> String {
    if c.account.is_empty() { "-".to_string() } else { c.account.clone() }
}
pub const NOTICE_FILE: &str = "email/veste.txt";

fn at_root(name: &str) -> String {
    format!("{}/{}", win::root(), name)
}

/// Replaces a small file of ours (write_new refuses to write over one): `<name>.nou` first, then it takes the old
/// one's place, so that neither a full disk nor the bar reading it meanwhile finds half of it.
fn replace_file(name: &str, data: &[u8]) -> Result<(), String> {
    win::ensure_dir(&at_root("email"))?;
    let path = at_root(name);
    let new = format!("{}.nou", path);
    let _ = cyber_user::remove(&new);
    write_new(&new, data)?;
    let _ = cyber_user::remove(&path);
    let r = cyber_user::rename(&new, &path);
    if r < 0 { Err(format!("{}: {}", path, error_text(r))) } else { Ok(()) }
}

/// The last look at INBOX for this account: (UIDVALIDITY, UIDNEXT, messages).
fn read_seen(c: &Config) -> Option<(u32, u32, u32)> {
    let t = read_file(&at_root(&seen_file(c)), 4096).ok()?;
    let t = core::str::from_utf8(&t).ok()?;
    let mut w = t.split_ascii_whitespace();
    if w.next()? != c.user {
        return None;
    }
    let mut n = || w.next().and_then(|x| x.parse::<u32>().ok());
    Some((n()?, n()?, n()?))
}

/// Written only when it changed: the watch looks all day, and an unchanged box must not wear the stick.
fn write_seen<C: mail::Conn>(c: &Config, imap: &mail::Imap<C>) {
    if read_seen(c) == Some((imap.uid_validity, imap.uid_next, imap.exists)) {
        return;
    }
    write_state(c, imap.uid_validity, imap.uid_next, imap.exists);
}

fn write_state(c: &Config, validity: u32, next: u32, exists: u32) {
    let line = format!("{} {} {} {}\n", c.user, validity, next, exists);
    if let Err(e) = replace_file(&seen_file(c), line.as_bytes()) {
        println!("email: {}", e);
    }
}

/// INBOX was shown now (the list, in the terminal or the window): what came so far is no longer new, the bar's
/// notice goes.
fn seen_now<C: mail::Conn>(c: &Config, imap: &mail::Imap<C>) {
    if c.folder.eq_ignore_ascii_case("INBOX") {
        write_seen(c, imap);
        // P6-TUF-105: a notice that also speaks of another account stays until that one is looked at too. An account
        // that is no longer on the stick cannot be looked at: it does not hold the notice (P6-528).
        let before = notice_accounts();
        let names = account_names();
        let rest: Vec<(String, usize)> = before.iter().filter(|(a, _)| *a != account_key(c) && (a == "-" || names.contains(a))).cloned().collect();
        if rest.len() == before.len() {
            return;
        }
        let Some((name, n)) = rest.last() else {
            let _ = cyber_user::remove(&at_root(NOTICE_FILE));
            return;
        };
        let Ok(t) = read_file(&at_root(NOTICE_FILE), 4096) else { return };
        let t = String::from_utf8_lossy(&t).into_owned();
        let mut l = t.lines();
        let (text, stamp) = (l.next().unwrap_or(""), l.next().unwrap_or(""));
        // P6-528: the text spoke of the account just looked at: now it speaks of the one that still waits.
        let text = if before.last().is_some_and(|(a, _)| a == name) {
            text.to_string()
        } else {
            let count = if *n == 1 { "o scrisoare noua".to_string() } else { format!("{} scrisori noi", n) };
            if name == "-" { count } else { format!("({}) {}", name, count) }
        };
        if let Err(e) = write_notice(&text, stamp, &rest) {
            println!("email: {}", e);
        }
    }
}

/// The new messages of INBOX since the last look: None the first time (it only notes where INBOX is); else how many
/// and the newest 20 (oldest first). The look is noted either way.
fn check_new(c: &Config) -> Result<Option<(usize, Vec<mail::Summary>)>, String> {
    imap_login(c, |imap| {
        imap.examine("INBOX")?;
        let r = match read_seen(c) {
            Some((validity, next, exists)) if validity == imap.uid_validity => {
                if next != 0 && imap.uid_next != 0 {
                    // UIDs only grow: an unchanged UIDNEXT = nothing came (no search). What comes from now on is the
                    // next look's, so the search ends at UIDNEXT - 1.
                    let found = imap.search_uids(next, imap.uid_next - 1)?;
                    let last = &found[found.len().saturating_sub(20)..];
                    // Read already (on the phone, say) = not news (P6-524).
                    let mut l = imap.summaries_of(last)?;
                    let shown = l.len();
                    l.retain(|s| !s.seen);
                    Some((found.len() - (shown - l.len()).min(found.len()), l))
                } else if imap.exists > exists {
                    // A server that gives no UIDNEXT: only the count.
                    let first = exists.max(imap.exists.saturating_sub(20)) + 1;
                    Some(((imap.exists - exists) as usize, imap.summaries(first, imap.exists)?))
                } else {
                    Some((0, Vec::new()))
                }
            }
            _ => None,
        };
        write_seen(c, imap);
        Ok(r)
    })
}

/// "Ana Pop <ana@exemplu.ro>" -> "Ana Pop"; an address alone stays.
fn sender_name(from: &str) -> String {
    let name = from.split('<').next().unwrap_or("").trim().trim_matches('"').trim();
    if name.is_empty() { from.trim().trim_matches(|c| c == '<' || c == '>').to_string() } else { name.to_string() }
}

/// The text of the bar's notice for `count` new messages of `account` ("" = the main one), `newest` the last one.
fn notice_text(account: &str, count: usize, newest: &mail::Summary) -> String {
    let subject = if newest.subject.trim().is_empty() { "(fara subiect)" } else { newest.subject.trim() };
    // An encoded subject may hold a line end: it must not become the notice's second line.
    let t = if count == 1 {
        format!("scrisoare noua de la {}: {}", sender_name(&newest.from), subject)
    } else {
        format!("{} scrisori noi, ultima de la {}: {}", count, sender_name(&newest.from), subject)
    };
    let t = if account.is_empty() { t } else { format!("({}) {}", account, t) };
    let t: String = t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    // At most 90 bytes (a letter with diacritics has two): the bar's line holds 128, with the hour and "clic = deschide".
    if t.len() <= 90 {
        return t;
    }
    let mut end = 89;
    while !t.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}~", &t[..end])
}

/// The local "AAAA-LL-ZZ HH:MM" (the zone from the settings).
fn local_stamp() -> String {
    let Some(t) = cyber_user::time() else { return String::new() };
    let mut buf = [0u8; 4096];
    let zone = cyber_user::settings::display_zone(cyber_user::settings::read(&mut buf));
    let mins = (t.hour as i32 * 60 + t.minute as i32 + zone * 60).rem_euclid(24 * 60);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, mins / 60, mins % 60)
}

/// One look for new mail; prints what it found and puts the notice on the bar. The notice counts everything that came
/// since INBOX was last shown, not only since the last look.
/// `quiet` (the watch): nothing when nothing came, and only the number when something did. What a background program
/// prints lands in the report of the command that runs beside it (which may go to the hub): no names, no subjects.
fn new_mail(c: &Config, quiet: bool) -> Result<(), String> {
    let found = check_new(c)?;
    if quiet && !matches!(found, Some((n, _)) if n > 0) {
        return Ok(());
    }
    let Some((count, l)) = found else {
        println!("email: noi: prima verificare a casutei; de acum spun doar ce vine nou");
        return Ok(());
    };
    if count == 0 {
        println!("email: nicio scrisoare noua");
        return Ok(());
    }
    if quiet {
        println!("email: veghe: {} scrisori noi", count);
    } else {
        println!("email: {} scrisori noi in INBOX", count);
        for s in l.iter().rev() {
            println!("{:>5}  {}  {}  --  {}", s.number, short_date(&s.date), cut(&s.from, 40), cut(&s.subject, 60));
        }
    }
    if let Some(newest) = l.last() {
        // P6-528: each account counts its own; the one just found goes last (the text is about it).
        let mut accounts = notice_accounts();
        let key = account_key(c);
        let own = count + accounts.iter().find(|(a, _)| *a == key).map_or(0, |(_, n)| *n);
        accounts.retain(|(a, _)| *a != key);
        accounts.push((key, own));
        let text = notice_text(&c.account, own, newest);
        write_notice(&text, &local_stamp(), &accounts)?;
        if !quiet {
            println!("email: vestea e pe bara: {}", text);
        }
    }
    Ok(())
}

/// `email veghe [minute]`: a look for new mail now and then every N minutes (from `verifica` in the account), while
/// the computer runs. The desktop starts it at boot when there is an account; with no `verifica` it ends at once.
/// A network or server error is said once, and the next round tries again.
/// `only` (`email contul <nume> veghe`) = that account alone.
fn watch(only: Option<&str>, minutes: Option<u32>) -> Result<(), String> {
    // P6-TUF-105: every account with `verifica` is looked at in the same round; the round comes as often as the most
    // eager of them asks (or as `email veghe N` says). P6-528: one that cannot be read does not stop the others, the
    // main one neither.
    let names = account_names();
    let mut all: Vec<Config> = Vec::new();
    let wanted: Vec<Option<&str>> = match only {
        Some(n) => alloc::vec![Some(n)],
        None => core::iter::once(None).chain(names.iter().map(|n| Some(n.as_str()))).collect(),
    };
    let mut first_error = None;
    for n in wanted {
        match config_named(n) {
            Ok(a) => all.push(a),
            Err(e) => {
                println!("email: veghe: {}", e);
                first_error.get_or_insert(e);
            }
        }
    }
    if let (true, Some(e)) = (all.is_empty(), first_error) {
        return Err(e);
    }
    let watched: Vec<Config> = all.into_iter().filter(|a| minutes.is_some() || a.check_minutes > 0).collect();
    let m = minutes.or_else(|| watched.iter().map(|a| a.check_minutes).min()).unwrap_or(0);
    if m == 0 || watched.is_empty() {
        return Ok(());
    }
    if watched.len() == 1 {
        println!("email: veghe: la fiecare {} minute", m);
    } else {
        println!("email: veghe: {} conturi, la fiecare {} minute", watched.len(), m);
    }
    // The desktop starts it before DHCP gave an address: without this, the first look fails and the next is m minutes away.
    for _ in 0..120 {
        if cyber_user::net::info().is_some_and(|i| i.ip != [0; 4]) {
            break;
        }
        cyber_user::sleep_ms(500);
    }
    let mut last_error: Vec<String> = alloc::vec![String::new(); watched.len()];
    loop {
        for (a, last) in watched.iter().zip(last_error.iter_mut()) {
            match new_mail(a, true) {
                Ok(_) => last.clear(),
                Err(e) if e != *last => {
                    println!("email: veghe: {} (incerc iar peste {} minute)", e, m);
                    *last = e;
                }
                Err(_) => {}
            }
        }
        cyber_user::sleep_ms(m as u64 * 60 * 1000);
    }
}

/// Where `move_message` / `act_on_many` put messages: `dest` as the account names it, or the trash (None). Refused when it
/// is the open folder or when the server cannot MOVE.
fn move_target(c: &Config, imap: &mut mail::Imap<TlsConn>, dest: Option<&str>) -> Result<String, String> {
    let list = imap.folders()?;
    let target = match dest {
        Some(d) => {
            let d = mail::utf7_decode(d);
            list.iter().find(|f| f.name == d).or_else(|| list.iter().find(|f| f.name.eq_ignore_ascii_case(&d))).map(|f| f.name.clone()).ok_or(format!("dosarul {} nu exista (vezi: email dosare)", d))?
        }
        None => list
            .iter()
            .find(|f| folder_kind(&f.flags) == "cos")
            .map(|f| f.name.clone())
            .ok_or("contul nu are cos (\\Trash); o poti muta in alt dosar: email muta <nr> <dosar>")?,
    };
    let same = |a: &str, b: &str| a == b || a.eq_ignore_ascii_case("INBOX") && b.eq_ignore_ascii_case("INBOX");
    if same(&target, &c.folder) {
        return Err(if dest.is_none() {
            "scrisoarea e deja in cos (golirea lui se face pe site-ul contului)".to_string()
        } else {
            format!("scrisoarea e deja in {}", target)
        });
    }
    if !imap.can("MOVE")? {
        return Err("serverul nu stie sa mute scrisori (MOVE, RFC 6851)".to_string());
    }
    Ok(target)
}

/// P6-TUF-102: moves message `n` of the open folder to `dest` (None = the account's trash, the folder marked \Trash).
/// `uid` (from the window's list) makes sure it is still the same message. Nothing is ever deleted for good here: the
/// trash is emptied on the account's site (or by the server, after its days).
fn move_message(c: &Config, n: u32, uid: Option<u32>, dest: Option<&str>) -> Result<String, String> {
    imap_login(c, |imap| {
        let target = move_target(c, imap, dest)?;
        imap.select(&c.folder)?;
        let s = imap.summaries(n, n)?.into_iter().find(|s| s.number == n).ok_or(format!("scrisoarea {} nu exista in {}", n, c.folder))?;
        if s.uid == 0 || uid.is_some_and(|u| u != s.uid) {
            return Err("lista s-a schimbat intre timp; reincarc-o (Ctrl+L / email lista)".to_string());
        }
        let to = imap.move_uid(s.uid, &target)?;
        // Back in INBOX it has a new UID, so the next look would announce it as new mail: when it is the first one after
        // the last look, that look now covers it too. If real mail came in between, nothing is hidden.
        if target.eq_ignore_ascii_case("INBOX")
            && let (Some((validity, at)), Some((v, next, exists))) = (to, read_seen(c))
            && (validity, at) == (v, next)
        {
            write_state(c, v, next.saturating_add(1), exists.saturating_add(1));
        }
        Ok(format!("scrisoarea {} mutata in {}: {}", n, target, s.subject))
    })
}

/// `email conturi`: the main account and the others, with their user (never a password).
fn list_accounts() -> i64 {
    let mut any = false;
    match config() {
        Ok(c) => {
            println!("email: principal: {} ({})", c.user, c.file);
            any = true;
        }
        Err(e) => println!("email: principal: {}", e),
    }
    for n in account_names() {
        match config_named(Some(&n)) {
            Ok(c) => {
                println!("email: {}: {} ({})", n, c.user, c.file);
                any = true;
            }
            Err(e) => println!("email: {}: {}", n, e),
        }
    }
    println!("email: alt cont = alt fisier, /usb/email-<nume>.conf (si parola in /usb/email-<nume>.parola); email contul <nume> <comanda>");
    if any { 0 } else { 1 }
}

/// P6-585 (PLAN-OS 5.6, "citit si trimis un mesaj"): the whole check of an account in one command, for a list row on the
/// workstation. (1) IMAP: sign in, INBOX opened read-only; (2) the newest letter read with BODY.PEEK (nothing on the
/// server changes, not even the "read" mark); (3) a short letter with a random code sent to the account's own address;
/// (4) INBOX looked at every few seconds until that letter comes back, then read and its code checked. What it prints
/// can go to a public report: counts, sizes, the servers and the code, never an address, a sender or a subject of the
/// person's own mail. Nothing is deleted; the test letter stays in INBOX.
fn proba(c: &Config, wait_s: u32) -> Result<bool, String> {
    let fail = |step: u32, what: &str, e: &str| {
        println!("email proba {}/4 {}: NU ({})", step, what, e);
        println!("EMAIL PROBA: PICA la pasul {} ({})", step, what);
        Ok(false)
    };
    println!("email proba: contul din {} (IMAP {}:{}, SMTP {}:{})", c.file, c.imap, c.imap_port, c.smtp, c.smtp_port);
    let first = imap_login(c, |imap| {
        imap.examine("INBOX")?;
        let n = imap.exists;
        let newest = if n > 0 { Some(imap.message(n)) } else { None };
        Ok((n, newest))
    });
    let newest = match first {
        Ok((n, newest)) => {
            println!("email proba 1/4 legatura IMAP si autentificarea: DA (INBOX: {} scrisori)", n);
            newest
        }
        Err(e) => return fail(1, "legatura IMAP si autentificarea", &e),
    };
    match newest {
        None => println!("email proba 2/4 citit: SAR (INBOX e gol; se citeste la pasul 4 scrisoarea de proba)"),
        Some(Ok(raw)) => {
            let m = mail::parse(&raw);
            println!("email proba 2/4 citit: DA (cea mai noua scrisoare, {}, {} atasamente; semnul \"citita\" neatins)", size_text(raw.len() as u64), m.attachments.len());
        }
        Some(Err(e)) => return fail(2, "citit", &e),
    }
    let mut random = [0u8; 4];
    if !cyber_user::random(&mut random) {
        return fail(3, "trimis", "numere aleatoare indisponibile");
    }
    let code: String = core::iter::once("CU-".to_string()).chain(random.iter().map(|b| format!("{:02x}", b))).collect();
    let subject = format!("Cyber Universe OS: proba e-mail {}", code);
    let text = format!(
        "Scrisoare de proba, trimisa de \"email proba\" din Cyber Universe OS catre contul propriu.\nCodul: {}\nNu trebuie facut nimic; o poti sterge.\n",
        code
    );
    let me = alloc::vec![c.me.clone()];
    match compose_and_send(c, &me, &subject, &text, &[], "") {
        Ok(msg) => println!("email proba 3/4 trimis catre contul propriu: DA (codul {}, {})", code, size_text(msg.len() as u64)),
        Err(e) => return fail(3, "trimis", &e),
    }
    // The letter needs a moment to come back: the first look after 2 s, then every 5 s, until `wait_s`.
    let mut waited = 0u32;
    let mut errors = 0u32;
    let mut last_error = String::new();
    loop {
        let pause = if waited == 0 { 2 } else { 5.min(wait_s.saturating_sub(waited)).max(1) };
        cyber_user::sleep_ms(pause as u64 * 1000);
        waited += pause;
        let look = imap_login(c, |imap| {
            imap.examine("INBOX")?;
            let n = imap.exists;
            if n == 0 {
                return Ok(None);
            }
            // The newest 50: the test letter is among them even if others came meanwhile or some were moved away.
            let l = imap.summaries(n.saturating_sub(49).max(1), n)?;
            match l.iter().rev().find(|s| s.subject.contains(&code)) {
                Some(s) => Ok(Some(imap.message(s.number)?)),
                None => Ok(None),
            }
        });
        match look {
            Ok(Some(raw)) => {
                let m = mail::parse(&raw);
                if !m.text.contains(&code) {
                    return fail(4, "primit inapoi", "scrisoarea a venit, dar textul ei nu are codul");
                }
                println!("email proba 4/4 primit inapoi si citit: DA (in ~{} s, codul {} gasit in text)", waited, code);
                println!("EMAIL PROBA: TRECE (citit, trimis si primit; scrisoarea de proba ramane in INBOX, nu sterg nimic)");
                return Ok(true);
            }
            Ok(None) => errors = 0,
            Err(e) => {
                errors += 1;
                last_error = e;
                if errors >= 3 {
                    return fail(4, "primit inapoi", &format!("3 incercari la rand nereusite: {}", last_error));
                }
            }
        }
        if waited >= wait_s {
            let why = if last_error.is_empty() { format!("nu a venit in {} s", wait_s) } else { format!("nu a venit in {} s; ultima eroare: {}", wait_s, last_error) };
            return fail(4, "primit inapoi", &why);
        }
    }
}

fn usage() {
    println!("folosire: email cont | lista [n] | citeste <nr|fisier.eml> | atasamente <nr> <dosar> |");
    println!("          salveaza <nr> <fisier.eml> | trimite <catre> <subiect> <fisier-text> [atasament...] |");
    println!("          dosare | cauta <text> | necitite [n] | cu-stea [n] | dosar <nume> <comanda...> | noi | veghe [minute] |");
    println!("          sterge <nr> (in cos) | muta <nr> <dosar> | citita <nr> | necitita <nr> | stea <nr> | fara-stea <nr> |");
    println!("          redirectioneaza <nr> <catre> [fisier-text] | conturi | contul <nume> [comanda...] |");
    println!("          adrese [text] | adrese adauga <adresa> | ciorne | proba [secunde]");
    println!("contul: /usb/email.conf si parola in /usb/email.parola (vezi: ajutor email)");
}

fn main() -> i64 {
    let args: Vec<&str> = cyber_user::args().skip(1).collect();
    // P6-TUF-98: no words = the window; one file = that saved message in the window.
    let Some(&cmd) = args.first() else { return win::run(None) };
    // P6-528: a program starts another with one argument: the desktop's click on the notice gives "contul birou" as one.
    if let (1, Some(name)) = (args.len(), cmd.strip_prefix("contul ")) {
        return win::run_account(name.trim());
    }
    if args.len() == 1 && (cmd.contains('/') || cmd.ends_with(".eml")) {
        return win::run(Some(cmd));
    }
    // A .eml file read straight from the disk needs no account.
    if cmd == "citeste" && args.len() == 2 && args[1].parse::<u32>().is_err() {
        return match read_file(args[1], mail::MAX_MESSAGE) {
            Ok(raw) => {
                show(&raw);
                0
            }
            Err(e) => {
                println!("email: {}", e);
                1
            }
        };
    }
    if cmd == "conturi" && args.len() == 1 {
        return list_accounts();
    }
    // P6-TUF-107: the drafts need no account either.
    if cmd == "ciorne" && args.len() == 1 {
        let d = win::draft_files();
        println!("email: {} ciorne ({}/email/ciorne)", d.len(), win::root());
        for (path, to, subject) in &d {
            let to = if to.trim().is_empty() { "-" } else { to.as_str() };
            println!("  {}  catre {}: {}", path.rsplit('/').next().unwrap_or(path), cut(to, 40), cut(subject, 50));
        }
        return 0;
    }
    // P6-TUF-106: the address book needs no account.
    if cmd == "adrese" {
        return match book_command(&args[1..]) {
            Ok(true) => 0,
            Ok(false) => 1,
            Err(e) => {
                println!("email: {}", e);
                1
            }
        };
    }
    // P6-TUF-105: `contul <nume> <comanda...>` = the command with another account (`email-<nume>.conf`).
    let (named, cmd, args) = if cmd == "contul" && args.len() >= 3 {
        (Some(args[1]), args[2], args[2..].to_vec())
    } else {
        (None, cmd, args)
    };
    // P6-528: `contul <nume>` alone = the window on that account (the notice on the bar opens it so).
    if cmd == "contul" && args.len() == 2 {
        return win::run_account(args[1]);
    }
    if cmd == "veghe" && args.len() <= 2 {
        let r = match args.get(1) {
            Some(m) => number(m).and_then(|m| watch(named, Some(m.clamp(1, 1440)))),
            None => watch(named, None),
        };
        return match r {
            Ok(()) => 0,
            Err(e) => {
                println!("email: {}", e);
                1
            }
        };
    }
    let mut c = match config_named(named) {
        Ok(c) => c,
        Err(e) => {
            println!("email: {}", e);
            return 1;
        }
    };
    // P6-TUF-99: `dosar <nume> <comanda...>` = the command in another folder.
    let (cmd, args) = if cmd == "dosar" && args.len() >= 3 {
        c.folder = args[1].to_string();
        (args[2], args[2..].to_vec())
    } else {
        (cmd, args)
    };
    let r: Result<bool, String> = match (cmd, args.len()) {
        ("cont", 1) => {
            println!("email: contul din {}", c.file);
            println!("  IMAP {}:{} (dosar {}), SMTP {}:{}", c.imap, c.imap_port, c.folder, c.smtp, c.smtp_port);
            println!("  utilizator {}, adresa mea {}", c.user, if c.me.is_empty() { "-" } else { &c.me });
            let copy = match c.sent.as_deref() {
                _ if c.imap.is_empty() => "niciuna (contul nu are imap)",
                Some(f) if f.eq_ignore_ascii_case("nu") => "niciuna (trimise = nu)",
                Some(f) => f,
                None if server_keeps_sent(&c) => "o pastreaza serverul singur",
                None => "dosarul de trimise al serverului",
            };
            println!("  copia trimiselor: {}", copy);
            match signature(&c) {
                Ok(s) if s.is_empty() => println!("  semnatura: niciuna (vezi: semnatura = ...)"),
                Ok(s) => println!("  semnatura: {} randuri: {}", s.len(), s.join(" / ")),
                Err(e) => println!("  {}", e),
            }
            let _ = cyber_user::rights::ask_secret(&c.password_file); // P6-513: hidden otherwise
            let found = cyber_user::stat(&c.password_file) != cyber_user::E_NOT_FOUND;
            println!("  parola: {} ({})", if found { "gasita" } else { "lipseste" }, c.password_file);
            Ok(found)
        }
        ("lista", 1) => list(&c, 20).map(|_| true),
        ("lista", 2) => number(args[1]).and_then(|n| list(&c, n.min(1000))).map(|_| true),
        ("citeste", 2) => number(args[1]).and_then(|n| read_message(&c, n, None)).map(|(raw, _, note)| {
            show(&raw);
            if let Some(t) = note {
                println!("email: {}", t);
            }
            true
        }),
        ("citita", 2) | ("necitita", 2) => number(args[1]).and_then(|n| set_seen(&c, n, None, cmd == "citita")).map(|t| {
            println!("email: {}", t);
            true
        }),
        ("stea", 2) | ("fara-stea", 2) => number(args[1]).and_then(|n| set_flagged(&c, n, None, cmd == "stea")).map(|t| {
            println!("email: {}", t);
            true
        }),
        ("atasamente", 3) => number(args[1]).and_then(|n| save_attachments(&c, n, args[2])),
        ("salveaza", 3) => number(args[1]).and_then(|n| fetch(&c, n)).and_then(|raw| write_new(args[2], &raw)).map(|_| {
            println!("email: salvat {}", args[2]);
            true
        }),
        ("redirectioneaza", 3) => number(args[1]).and_then(|n| forward(&c, n, args[2], None)).map(|_| true),
        ("redirectioneaza", 4) => number(args[1]).and_then(|n| forward(&c, n, args[2], Some(args[3]))).map(|_| true),
        ("trimite", n) if n >= 4 => send(&c, args[1], args[2], args[3], &args[4..]).map(|_| true),
        ("dosare", 1) => print_folders(&c).map(|_| true),
        ("sterge", 2) => number(args[1]).and_then(|n| move_message(&c, n, None, None)).map(|t| {
            println!("email: {}", t);
            true
        }),
        ("muta", 3) => number(args[1]).and_then(|n| move_message(&c, n, None, Some(args[2]))).map(|t| {
            println!("email: {}", t);
            true
        }),
        ("noi", 1) => new_mail(&c, false).map(|_| true),
        // P6-585: the whole check of the account (read, send to itself, received back); 120 s to wait by default.
        ("proba", 1) => proba(&c, 120),
        ("proba", 2) => args[1].parse::<u32>().map_err(|_| format!("secundele nu sunt bune: {}", args[1])).and_then(|w| proba(&c, w.clamp(5, 600))),
        ("cauta", n) if n >= 2 => print_search(&c, &args[1..].join(" ")).map(|_| true),
        ("necitite" | "cu-stea", 1 | 2) => {
            let f = if cmd == "necitite" { mail::Filter::Unread } else { mail::Filter::Starred };
            let n = if args.len() == 2 { number(args[1]) } else { Ok(20) };
            n.and_then(|n| print_filtered(&c, f, n.min(1000) as usize)).map(|_| true)
        }
        _ => {
            usage();
            Ok(false)
        }
    };
    match r {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(e) => {
            println!("email: {}", e);
            1
        }
    }
}
