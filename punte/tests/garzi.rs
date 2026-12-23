//! The guards, against a pretend machine that records every change.
use cyber_crypto::sha2::Sha256;
use cyber_punte::{cale::Path, *};
use std::cell::Cell;
use std::collections::BTreeMap;

#[derive(Default)]
struct Mem {
    files: BTreeMap<String, Vec<u8>>,
    dirs: Vec<String>,
    now: u64,
    busy: bool,
    free: u64,
    /// Faults: bytes damaged on the disk, a write that fails at this offset, a source that grows while it is read.
    damage: bool,
    fail_at: Option<u64>,
    grows: Option<String>,
    reads: Cell<u64>,
    changes: usize,
    /// P6-578: what was asked of the machine, and its refusal when set.
    power: Vec<Power>,
    power_no: Option<&'static str>,
    /// P6-580: lists started (their SHA-256), the queue's switches, the machine's refusal when set.
    lists: Vec<String>,
    queue: Vec<bool>,
    list_no: Option<&'static str>,
    /// P6-582: the emergency stops asked (level 2?, reason), and the machine's refusal when set.
    stops: Vec<(bool, String)>,
    stop_no: Option<&'static str>,
    /// P6-584: the updates asked, and the machine's refusal when set.
    updates: Vec<String>,
    update_no: Option<&'static str>,
    /// P6-591: the copies handed to the machine (it runs them later, one step at a time), and its refusal when set.
    copies: Vec<CopyJob>,
    copy_no: Option<&'static str>,
}

const SECRETS: &[&str] = &["github.token", "claude.key", "live.cheie", "punte.cheie"];

impl Mem {
    fn new() -> Mem {
        let mut m = Mem { free: 100 << 30, ..Mem::default() };
        for d in ["/disk", "/disk/raport", "/disk/raport/vechi", "/disk/punte", "/disk/antrenare", "/usb", "/usb/raport", "/usb/auto", "/usb/punte", "/usb/hub", "/usb/firmware", "/usb/antrenare"] {
            m.dirs.push(d.into());
        }
        for (p, d) in [
            ("/disk/raport/ciclu.txt", "pasul 1\npasul 2\n"),
            ("/disk/raport/github.token", "SECRET"),
            ("/usb/github.token", "SECRET"),
            ("/usb/VERSIUNE", "commit abc\n"),
            ("/usb/hub/live.cheie", "SECRET"),
            ("/usb/firmware/gsp.bin", "FW"),
            ("/usb/auto/teste.txt", "paznic\n"),
            ("/usb/hub/urgenta.txt", "punte opreste incepe\n"),
            ("/usb/hub/permite-disc", "da\n"),
            ("/usb/antrenare/index.json", "{}"),
            ("/disk/punte/vechi.txt", "ce era"),
            ("/disk/raport-privat.txt", "altceva"),
        ] {
            m.files.insert(p.into(), d.as_bytes().to_vec());
        }
        m
    }
    /// FAT: names compared without regard to case.
    fn key(&self, p: &str) -> Option<String> {
        self.files.keys().find(|k| k.eq_ignore_ascii_case(p)).cloned()
    }
}

impl Host for Mem {
    fn now_s(&self) -> u64 {
        self.now
    }
    fn busy(&self) -> bool {
        self.busy
    }
    fn is_secret(&self, lower: &str) -> bool {
        assert_eq!(lower, lower.to_ascii_lowercase());
        SECRETS.contains(&lower.rsplit('/').next().unwrap())
    }
    fn status(&self) -> String {
        "os-786".into()
    }
    fn card(&self) -> String {
        "placa video: ODIHNA".into()
    }
    fn kind(&self, p: &str) -> Option<Kind> {
        if self.dirs.iter().any(|d| d.eq_ignore_ascii_case(p)) { Some(Kind::Dir) } else { self.key(p).map(|_| Kind::File) }
    }
    fn size(&self, p: &str) -> Result<u64, String> {
        Ok(self.files[&self.key(p).ok_or("lipseste")?].len() as u64)
    }
    fn list(&self, p: &str) -> Result<Vec<(String, Kind)>, String> {
        let pre = format!("{}/", p.to_ascii_lowercase());
        let one = |k: &String| k.to_ascii_lowercase().strip_prefix(&pre).filter(|r| !r.contains('/')).map(|_| k[pre.len()..].to_string());
        Ok(self.files.keys().filter_map(one).map(|n| (n, Kind::File)).chain(self.dirs.iter().filter_map(one).map(|n| (n, Kind::Dir))).collect())
    }
    fn read(&self, p: &str, at: u64, buf: &mut [u8]) -> Result<usize, String> {
        let k = self.key(p).ok_or("lipseste")?;
        self.reads.set(self.reads.get() + 1);
        let mut d = self.files[&k].clone();
        if self.grows.as_deref() == Some(k.as_str()) {
            d[0] = self.reads.get() as u8; // a file still being written
        }
        let at = (at as usize).min(d.len());
        let n = buf.len().min(d.len() - at).min(5000); // short reads are normal
        buf[..n].copy_from_slice(&d[at..at + n]);
        Ok(n)
    }
    fn free(&self, _: &str) -> Result<u64, String> {
        Ok(self.free)
    }
    fn create(&mut self, p: &str) -> Result<(), String> {
        assert!(self.key(p).is_none(), "create over {p}");
        self.changes += 1;
        self.files.insert(p.into(), vec![]);
        Ok(())
    }
    fn append(&mut self, p: &str, at: u64, data: &[u8]) -> Result<(), String> {
        assert!(p.ends_with(".punte-nou"), "write to {p}");
        if self.fail_at.is_some_and(|f| at >= f) {
            return Err("discul a refuzat".into());
        }
        let f = self.files.get_mut(p).unwrap();
        assert_eq!(f.len() as u64, at);
        f.extend_from_slice(data);
        if self.damage {
            *f.last_mut().unwrap() ^= 1;
        }
        Ok(())
    }
    fn rename(&mut self, a: &str, b: &str) -> Result<(), String> {
        assert!(self.key(b).is_none(), "rename over {b}");
        let d = self.files.remove(a).unwrap();
        self.files.insert(b.into(), d);
        Ok(())
    }
    fn remove_unfinished(&mut self, p: &str) -> Result<(), String> {
        assert!(p.ends_with(".punte-nou"), "remove {p}");
        self.files.remove(&self.key(p).unwrap());
        Ok(())
    }
    fn check_row(&self, row: &str, _list: &str) -> Result<(), String> {
        if row == "paznic" || row.starts_with("ceas ") { Ok(()) } else { Err("nu e pe lista alba".into()) }
    }
    fn power(&mut self, what: Power) -> Result<String, String> {
        if let Some(why) = self.power_no {
            return Err(why.into());
        }
        self.power.push(what);
        Ok("repornesc in 3 s".into())
    }
    fn start_list(&mut self, _text: &str, sha: &str) -> Result<String, String> {
        if let Some(why) = self.list_no {
            return Err(why.into());
        }
        self.lists.push(sha.into());
        Ok("lista pornita".into())
    }
    fn queue(&mut self, on: bool) -> Result<String, String> {
        self.queue.push(on);
        Ok(if on { "coada merge".into() } else { "coada oprita".into() })
    }
    fn emergency(&mut self, now: bool, reason: &str) -> Result<String, String> {
        if let Some(why) = self.stop_no {
            return Err(why.into());
        }
        self.stops.push((now, reason.into()));
        Ok("oprirea a inceput".into())
    }
    fn update(&mut self, version: &str) -> Result<String, String> {
        if let Some(why) = self.update_no {
            return Err(why.into());
        }
        self.updates.push(version.into());
        Ok("actualizez".into())
    }
    fn start_copy(&mut self, job: CopyJob) -> Result<String, String> {
        if let Some(why) = self.copy_no {
            return Err(why.into());
        }
        self.copies.push(job);
        Ok("copia a inceput".into())
    }
}

/// A copy the bridge handed to the machine is run to its end here, as the machine's thread would.
fn ask(m: &mut Mem, c: Call) -> Result<Reply, Refusal> {
    match Bridge::new().run(m, &c).0 {
        Ok(Reply::Started { .. }) => {
            let job = m.copies.pop().unwrap();
            job.run(m)
        }
        r => r,
    }
}
fn rd(p: &str) -> Call {
    Call::Read { path: p.into(), offset: 0, len: READ_MAX }
}
fn wr(p: &str, t: &str) -> Call {
    Call::Write { path: p.into(), text: t.into() }
}
fn cp(a: &str, b: &str) -> Call {
    Call::Copy { from: a.into(), to: b.into() }
}

#[test]
fn only_the_allowed_places_can_be_read() {
    let mut m = Mem::new();
    for ok in ["/disk/raport/ciclu.txt", "/DISK/Raport/CICLU.TXT", "/usb/VERSIUNE", "/usb/auto/teste.txt", "/usb/hub/urgenta.txt", "/usb/antrenare/index.json"] {
        assert!(matches!(ask(&mut m, rd(ok)), Ok(Reply::Read { next: None, .. })), "{ok}");
    }
    // Secrets, files outside, tricks with the path, and a file that really is missing: the same answer.
    for bad in [
        "/usb/github.token", "/disk/raport/github.token", "/disk/raport/GitHub.Token", "/usb/hub/live.cheie", "/usb/firmware/gsp.bin",
        "/usb/hub/permite-disc", "/usb/hub/urgenta.txt/x", "/usb/hub/../hub/urgenta.txt",
        "/disk/raport/../../usb/github.token", "/disk/raport/./ciclu.txt", "/disk//raport/ciclu.txt", "/disk/raport/ciclu.txt/", "/disk/raport/ciclu.txt.",
        "/disk/raport/ciclu.txt ", "/disk/raport\\..\\..\\usb\\github.token", "/disk/raport/a:b", "/disk/raport-privat.txt", "/disk/raportx", "disk/raport/ciclu.txt",
        "", "/", "/usb", "/disk", "/usb/versiune/x", "/disk/raport/ci\u{200b}clu.txt", "/disk/raport/a\0b", "/disk/raport/nu-e.txt",
    ] {
        assert_eq!(ask(&mut m, rd(bad)), Err(Refusal::NotFound), "{bad:?}");
        assert!(ask(&mut m, Call::List { path: bad.into(), from: 0 }).is_err(), "{bad:?}");
        assert_eq!(ask(&mut m, cp(bad, "/disk/punte/copie")), Err(Refusal::NotFound), "{bad:?}");
    }
    assert_eq!(ask(&mut m, rd("/disk/raport")), Err(Refusal::BadRequest("e un dosar")));
    assert_eq!(m.changes, 0);
}

#[test]
fn a_list_hides_what_cannot_be_read() {
    let mut m = Mem::new();
    let Ok(Reply::List { entries, total }) = ask(&mut m, Call::List { path: "/disk/raport".into(), from: 0 }) else { panic!() };
    assert_eq!(entries.iter().map(|e| (e.name.as_str(), e.size)).collect::<Vec<_>>(), [("ciclu.txt", 16), ("vechi", 0)]);
    assert_eq!(total, 2);
    for i in 0..1200 {
        m.files.insert(format!("/disk/raport/vechi/{i:04}.txt"), vec![]);
    }
    let mut seen = vec![];
    while let Ok(Reply::List { entries, total: 1200 }) = ask(&mut m, Call::List { path: "/disk/raport/vechi".into(), from: seen.len() }) {
        if entries.is_empty() { break }
        assert!(entries.len() <= LIST_MAX);
        seen.extend(entries.into_iter().map(|e| e.name));
    }
    assert_eq!(seen.len(), 1200);
    assert!(seen.is_sorted());
}

#[test]
fn a_long_text_comes_whole_in_pieces() {
    let mut m = Mem::new();
    let text = "pierderea scade, învățarea ține țara și mașina 🙂 ".repeat(5000);
    m.files.insert("/disk/raport/lung.txt".into(), text.clone().into_bytes());
    for len in [4usize, 7, 1000, READ_MAX] {
        let limit = if len < 1000 { 600 } else { usize::MAX };
        let (mut at, mut got, mut n) = (0, vec![], 0);
        loop {
            let Ok(Reply::Read { data, size, next }) = ask(&mut m, Call::Read { path: "/disk/raport/lung.txt".into(), offset: at, len }) else { panic!() };
            assert_eq!(size, text.len() as u64);
            assert!(std::str::from_utf8(&data).is_ok() && data.len() <= len);
            got.extend(data);
            n += 1;
            match next { Some(x) if n < limit => at = x, Some(_) => break, None => { assert_eq!(got.len(), text.len()); break } }
        }
        assert!(text.as_bytes().starts_with(&got));
    }
    // Bytes that are no text still come whole, and even 1-byte pieces of a wide character move forward.
    let bin: Vec<u8> = (0..200_000u32).map(|i| (i * 7 >> 3) as u8).collect();
    m.files.insert("/disk/antrenare/model.kgr".into(), bin.clone());
    let (mut at, mut got) = (0, vec![]);
    loop {
        let Ok(Reply::Read { data, next, .. }) = ask(&mut m, Call::Read { path: "/disk/antrenare/model.kgr".into(), offset: at, len: READ_MAX }) else { panic!() };
        got.extend(data);
        match next { Some(x) => { assert!(x > at); at = x } None => break }
    }
    assert_eq!(got, bin);
    assert!(matches!(ask(&mut m, Call::Read { path: "/disk/raport/lung.txt".into(), offset: 26, len: 1 }), Ok(Reply::Read { next: Some(27), .. })));
    for (offset, len) in [(0, 0), (0, READ_MAX + 1), (u64::MAX, 1)] {
        assert!(matches!(ask(&mut m, Call::Read { path: "/usb/VERSIUNE".into(), offset, len }), Err(Refusal::BadRequest(_))));
    }
}

#[test]
fn writing_makes_new_files_in_one_folder_only() {
    let mut m = Mem::new();
    let before = m.files.clone();
    for bad in ["/disk/raport/x.txt", "/usb/auto/teste.txt", "/usb/punte/x.txt", "/disk/punte", "/disk/punte/../x", "/disk/punte/lipsa/x.txt", "/disk/punte/github.token", "/disk/punte/x.punte-nou", "/disk/punte/X.PUNTE-NOU", "/usb/hub/permite-disc", "/disk/punte2/x"] {
        assert_eq!(ask(&mut m, wr(bad, "x")), Err(Refusal::NotFound), "{bad}");
    }
    for same in ["/disk/punte/vechi.txt", "/DISK/PUNTE/VECHI.TXT"] {
        assert_eq!(ask(&mut m, wr(same, "x")), Err(Refusal::Exists));
        assert_eq!(ask(&mut m, cp("/usb/VERSIUNE", same)), Err(Refusal::Exists));
    }
    assert_eq!(ask(&mut m, wr("/disk/punte/mare", &"x".repeat(WRITE_MAX + 1))), Err(Refusal::TooBig));
    assert!(matches!(ask(&mut m, wr("/disk/punte/esc", "a\u{1b}[2J")), Err(Refusal::BadRequest(_))));
    assert_eq!((m.files.clone(), m.changes), (before, 0));
    for text in ["", "ceas 60\nțară\n", &"x".repeat(WRITE_MAX)] {
        let name = format!("/disk/punte/Lista {}.txt", text.len());
        assert_eq!(ask(&mut m, wr(&name, text)), Ok(Reply::Stored { bytes: text.len() as u64, sha256: Sha256::digest(text.as_bytes()) }));
        assert_eq!(m.files[&name], text.as_bytes());
    }
    assert!(!m.files.keys().any(|k| k.ends_with(".punte-nou")));
}

#[test]
fn a_copy_is_read_back_or_leaves_nothing() {
    let mut m = Mem::new();
    let data: Vec<u8> = (0..300_001u32).map(|i| (i ^ i >> 8) as u8).collect();
    m.files.insert("/disk/antrenare/model.kgr".into(), data.clone());
    let want = Ok(Reply::Stored { bytes: data.len() as u64, sha256: Sha256::digest(&data) });
    assert_eq!(ask(&mut m, cp("/disk/antrenare/model.kgr", "/usb/punte/model.kgr")), want);
    assert_eq!(m.files["/usb/punte/model.kgr"], data);
    assert_eq!(ask(&mut m, cp("/disk/antrenare/model.kgr", "/usb/auto/teste2.txt")), Err(Refusal::NotFound));
    let before = m.files.clone();
    let go = cp("/disk/antrenare/model.kgr", "/disk/punte/m.kgr");
    m.damage = true;
    assert!(matches!(ask(&mut m, go.clone()), Err(Refusal::Failed(_))));
    m.damage = false;
    m.fail_at = Some(0); // P6-591: this file is one piece; a failure in the middle of a bigger one: below
    assert!(matches!(ask(&mut m, go.clone()), Err(Refusal::Failed(_))));
    m.fail_at = None;
    m.grows = Some("/disk/antrenare/model.kgr".into());
    assert!(matches!(ask(&mut m, go.clone()), Err(Refusal::Failed(_))));
    m.grows = None;
    m.free = SPACE_KEPT + data.len() as u64 - 1;
    assert_eq!(ask(&mut m, go.clone()), Err(Refusal::NoSpace));
    assert_eq!(m.files, before);
    // What a power cut left is replaced, and the copy then works.
    m.free += 1;
    m.files.insert("/disk/punte/m.kgr.punte-nou".into(), vec![1, 2, 3]);
    assert_eq!(ask(&mut m, go), want);
    assert_eq!(m.files.len(), before.len() + 1);
}

#[test]
fn while_the_card_works_nothing_is_written() {
    let mut m = Mem::new();
    m.busy = true;
    for c in [wr("/disk/punte/x", "x"), cp("/usb/VERSIUNE", "/disk/punte/x"), Call::CheckList { text: "paznic".into() }] {
        assert_eq!(ask(&mut m, c), Err(Refusal::Busy));
    }
    assert_eq!(ask(&mut m, Call::Status), Ok(Reply::Status("os-786".into())));
    assert!(ask(&mut m, rd("/usb/VERSIUNE")).is_ok());
    assert!(ask(&mut m, Call::List { path: "/usb/auto".into(), from: 0 }).is_ok());
    assert_eq!(m.changes, 0);
}

#[test]
fn thirty_requests_a_minute() {
    let (mut m, mut b) = (Mem::new(), Bridge::new());
    for i in 0..PER_MINUTE as u64 {
        m.now = 1000 + i;
        assert!(b.run(&mut m, &Call::Status).0.is_ok());
    }
    for now in [1030, 1059] {
        m.now = now;
        assert_eq!(b.run(&mut m, &Call::Status).0, Err(Refusal::TooMany));
    }
    m.now = 1060; // the first one is a minute old
    assert!(b.run(&mut m, &Call::Status).0.is_ok());
    assert_eq!(b.run(&mut m, &Call::Status).0, Err(Refusal::TooMany));
}

#[test]
fn a_list_is_checked_row_by_row_and_never_started() {
    let mut m = Mem::new();
    let text = "# noaptea\nceas 60 # minute\n\n  paznic\nsterge tot\n";
    let Ok(Reply::Checked { rows, sha256 }) = ask(&mut m, Call::CheckList { text: text.into() }) else { panic!() };
    assert_eq!(rows.iter().map(|r| (r.0.as_str(), r.1.is_ok())).collect::<Vec<_>>(), [("ceas 60", true), ("paznic", true), ("sterge tot", false)]);
    assert_eq!(sha256, Sha256::digest(text.as_bytes()));
    assert!(ask(&mut m, Call::CheckList { text: "# nimic\n".into() }).is_err());
    assert_eq!(ask(&mut m, Call::CheckList { text: "paznic\n".repeat(ROWS_MAX + 1) }), Err(Refusal::TooBig));
    assert_eq!(m.changes, 0);
}

#[test]
fn the_journal_has_one_line_and_no_content() {
    let mut m = Mem::new();
    let mut line = |c: Call| Bridge::new().run(&mut m, &c).1;
    assert_eq!(line(wr("/disk/punte/a.txt", "PAROLA")), "scrie \u{b7} /disk/punte/a.txt \u{b7} gata, 6 octeti");
    assert_eq!(line(rd("/disk/raport/ciclu.txt")), "citeste \u{b7} /disk/raport/ciclu.txt \u{b7} gata, 16 octeti");
    assert_eq!(line(Call::CheckList { text: "PAROLA".into() }), "lista-verifica \u{b7} - \u{b7} gata, 0 primite, 1 refuzate");
    assert_eq!(line(Call::Card), "placa \u{b7} - \u{b7} gata");
    let evil = line(rd(&format!("/disk\n{}\u{202e}", "a".repeat(5000))));
    assert!(!evil.contains(['\n', '\u{202e}']) && evil.chars().count() < 200, "{evil}");
}

#[test]
fn every_tool_says_whether_it_changes_something() {
    for (c, r) in [(Call::Status, true), (Call::Card, true), (rd("/"), true), (Call::CheckList { text: "".into() }, true), (wr("/", ""), false), (cp("/", "/"), false), (Call::Power(Power::Os), false), (Call::Power(Power::Off), false)] {
        assert_eq!(c.read_only(), r, "{}", c.tool());
    }
}

/// 200 000 paths glued from tricky parts: whatever is accepted, read plainly, stays in the allowed folders.
#[test]
fn no_glued_path_gets_out() {
    const PARTS: &[&str] = &["/", "/", "/", "/disk/raport", "/disk/punte/", "/usb/punte/a", "/usb/", "disk", "usb", "raport", "punte", "auto", "hub", "..", ".", "VERSIUNE", "github.token", "a", " ", "\\", "\0", "DISK", "Punte", ".punte-nou", "%2e%2e", "ț"];
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let mut accepted = 0;
    for _ in 0..200_000 {
        let mut s = String::new();
        for _ in 0..(2 + x % 9) {
            x ^= x << 13; x ^= x >> 7; x ^= x << 17;
            s.push_str(PARTS[(x >> 20) as usize % PARTS.len()]);
        }
        let Some(p) = Path::new(&s) else { continue };
        let plain = std::path::Path::new(&p.lower);
        assert!(plain.components().all(|c| !matches!(c, std::path::Component::ParentDir | std::path::Component::CurDir)), "{s:?}");
        if p.readable() {
            accepted += 1;
            assert!(p.lower == "/usb/versiune" || ["/disk/raport", "/disk/punte", "/disk/antrenare", "/usb/raport", "/usb/auto"].iter().any(|d| plain.starts_with(d)), "{s:?}");
        }
        if p.writable() { assert!(plain.starts_with("/disk/punte") && plain != std::path::Path::new("/disk/punte"), "{s:?}"); }
        if p.copy_target() { assert!(plain.starts_with("/disk/punte") || plain.starts_with("/usb/punte"), "{s:?}"); }
    }
    assert!(accepted > 2_000, "{accepted}");
}

/// P6-578 (C-206 p. 2): never while the card works; the machine's own refusal goes back as it is; a good one is asked once.
#[test]
fn restart_and_switch_off_wait_for_the_card() {
    let mut m = Mem::new();
    m.busy = true;
    for p in [Power::Os, Power::Windows { minutes: 60 }, Power::Off] {
        let (r, line) = Bridge::new().run(&mut m, &Call::Power(p));
        assert_eq!(r, Err(Refusal::Busy));
        assert!(line.contains("REFUZAT: placa lucreaza") && line.contains("oprirea curata a rularii"), "{line}");
    }
    assert!(m.power.is_empty());
    m.busy = false;
    m.power_no = Some("garda pornirii nu a confirmat inca");
    let (r, line) = Bridge::new().run(&mut m, &Call::Power(Power::Os));
    assert_eq!(r, Err(Refusal::Refused("garda pornirii nu a confirmat inca".into())));
    assert_eq!(line, "reporneste \u{b7} os \u{b7} REFUZAT: refuzat: garda pornirii nu a confirmat inca");
    m.power_no = None;
    assert_eq!(ask(&mut m, Call::Power(Power::Windows { minutes: 9 })), Err(Refusal::BadRequest("minute: intre 10 si 960")));
    assert!(m.power.is_empty());
    let (r, line) = Bridge::new().run(&mut m, &Call::Power(Power::Windows { minutes: 120 }));
    assert_eq!(r, Ok(Reply::Power("repornesc in 3 s".into())));
    assert_eq!(line, "reporneste \u{b7} windows 120 min \u{b7} gata, pregatit");
    assert_eq!(ask(&mut m, Call::Power(Power::Off)), Ok(Reply::Power("repornesc in 3 s".into())));
    assert_eq!(m.power, [Power::Windows { minutes: 120 }, Power::Off]);
    assert_eq!(m.changes, 0);
}

fn hex(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{:02x}", b)).collect()
}

/// P6-580 (C-206 p. 3): only the very text `lista-verifica` saw, every row accepted, never while the card works; the machine's
/// own refusal goes back as it is.
#[test]
fn a_list_starts_only_as_it_was_checked() {
    let mut m = Mem::new();
    let list = "ceas 30\npaznic   # o proba\n";
    let Ok(Reply::Checked { sha256, .. }) = ask(&mut m, Call::CheckList { text: list.into() }) else { panic!() };
    let sha: String = sha256.iter().map(|b| format!("{:02x}", b)).collect();
    assert_eq!(sha, hex(list));
    // Another text (one character more), another hash, a hash of nothing: refused before the machine is asked.
    for (text, h) in [(format!("{list}\n"), sha.clone()), (list.into(), hex("paznic\n")), (list.into(), String::new())] {
        let r = ask(&mut m, Call::StartList { text, sha256: h });
        assert!(matches!(r, Err(Refusal::BadRequest(w)) if w.contains("lista-verifica")), "{r:?}");
    }
    // A refused row: the whole list stays.
    let bad = "paznic\ngpu i6 --scrie\n";
    let (r, line) = Bridge::new().run(&mut m, &Call::StartList { text: bad.into(), sha256: hex(bad) });
    assert_eq!(r, Err(Refusal::Refused("randul `gpu i6 --scrie` e refuzat (nu e pe lista alba); lista nu porneste".into())));
    assert!(line.starts_with("lista-porneste \u{b7} sha256 ") && line.contains("REFUZAT"), "{line}");
    assert_eq!(ask(&mut m, Call::StartList { text: "# nimic\n".into(), sha256: hex("# nimic\n") }), Err(Refusal::BadRequest("lista nu are niciun rand")));
    m.busy = true;
    assert_eq!(ask(&mut m, Call::StartList { text: list.into(), sha256: sha.clone() }), Err(Refusal::Busy));
    m.busy = false;
    m.list_no = Some("lipseste cheia lui Adrian");
    assert_eq!(ask(&mut m, Call::StartList { text: list.into(), sha256: sha.clone() }), Err(Refusal::Refused("lipseste cheia lui Adrian".into())));
    assert!(m.lists.is_empty());
    m.list_no = None;
    let (r, line) = Bridge::new().run(&mut m, &Call::StartList { text: list.into(), sha256: sha.to_uppercase() });
    assert_eq!(r, Ok(Reply::Power("lista pornita".into())));
    assert_eq!(line, format!("lista-porneste \u{b7} sha256 {} \u{b7} gata, pornita", &sha.to_uppercase()[..16]));
    assert_eq!(m.lists, [sha]);
    assert_eq!(m.changes, 0);
}

/// P6-580: the queue may be paused while the card works (no new row starts), let go on only when nothing runs.
#[test]
fn the_queue_pauses_any_time_and_goes_on_when_free() {
    let mut m = Mem::new();
    m.busy = true;
    let (r, line) = Bridge::new().run(&mut m, &Call::Queue(false));
    assert_eq!(r, Ok(Reply::Power("coada oprita".into())));
    assert_eq!(line, "coada-opreste \u{b7} - \u{b7} gata");
    assert_eq!(ask(&mut m, Call::Queue(true)), Err(Refusal::Busy));
    m.busy = false;
    assert_eq!(ask(&mut m, Call::Queue(true)), Ok(Reply::Power("coada merge".into())));
    assert_eq!(m.queue, [false, true]);
    assert!(!Call::Queue(false).read_only() && !Call::StartList { text: String::new(), sha256: String::new() }.read_only());
}

/// P6-582 (C-206 p. 6): the emergency stop goes while the card works (that is its time), with level 1 by default, level 2 when
/// asked; a long or many-line reason and the machine's refusal are refused; nothing on any disk changes here.
#[test]
fn the_emergency_stop_goes_while_the_card_works() {
    let mut m = Mem::new();
    m.busy = true;
    let (r, line) = Bridge::new().run(&mut m, &Call::Emergency { now: false, reason: "temperatura".into() });
    assert_eq!(r, Ok(Reply::Power("oprirea a inceput".into())));
    assert_eq!(line, "opreste-urgent \u{b7} opreste \u{b7} gata, oprirea a inceput");
    let (r, line) = Bridge::new().run(&mut m, &Call::Emergency { now: true, reason: String::new() });
    assert!(r.is_ok() && line.starts_with("opreste-urgent \u{b7} opreste-acum \u{b7} "), "{line}");
    assert_eq!(m.stops, [(false, String::from("temperatura")), (true, String::new())]);
    for bad in ["a\nb", &"x".repeat(201)] {
        assert!(matches!(ask(&mut m, Call::Emergency { now: false, reason: bad.into() }), Err(Refusal::BadRequest(_))));
    }
    m.stop_no = Some("nimic nu lucreaza");
    let (r, line) = Bridge::new().run(&mut m, &Call::Emergency { now: false, reason: String::new() });
    assert_eq!(r, Err(Refusal::Refused("nimic nu lucreaza".into())));
    assert!(line.contains("REFUZAT"), "{line}");
    assert_eq!(m.stops.len(), 2);
    assert_eq!(m.changes, 0);
    assert!(!Call::Emergency { now: false, reason: String::new() }.read_only());
}

/// P6-583 (C-206 p. 5): `placa` answers while the card works too, and only reads (the host's own text, nothing changed).
#[test]
fn the_card_is_read_while_it_works() {
    let mut m = Mem::new();
    m.busy = true;
    assert_eq!(ask(&mut m, Call::Card), Ok(Reply::Status("placa video: ODIHNA".into())));
    m.busy = false;
    assert_eq!(ask(&mut m, Call::Card), Ok(Reply::Status("placa video: ODIHNA".into())));
    assert_eq!(m.changes, 0);
    assert!(m.power.is_empty() && m.stops.is_empty() && m.lists.is_empty());
    assert!(Refusal::Busy.text().contains("placa,"));
}

/// P6-584 (C-206 p. 4): `actualizeaza` takes only an official release's name, never while the card works, and the machine has
/// the last word; it changes nothing through the bridge's own files.
#[test]
fn an_update_is_only_an_official_release_and_never_while_the_card_works() {
    let mut m = Mem::new();
    let (r, line) = Bridge::new().run(&mut m, &Call::Update { version: "os-812".into() });
    assert_eq!(r, Ok(Reply::Power("actualizez".into())));
    assert_eq!(line, "actualizeaza \u{b7} os-812 \u{b7} gata, actualizarea a inceput");
    for bad in ["", "os-", "os-1234567", "cand-812a", "os-81x", "OS-812", " os-812", "os-812\n", "os-８１２", "../os-1"] {
        let (r, line) = Bridge::new().run(&mut m, &Call::Update { version: bad.into() });
        assert!(matches!(r, Err(Refusal::BadRequest(w)) if w.contains("os-<numar>")), "{bad:?}");
        assert!(!line.contains('\n'), "{line}");
    }
    m.busy = true;
    assert_eq!(ask(&mut m, Call::Update { version: "os-813".into() }), Err(Refusal::Busy));
    m.busy = false;
    m.update_no = Some("OS-ul nu are cheia de semnare a proiectului");
    let (r, line) = Bridge::new().run(&mut m, &Call::Update { version: "os-814".into() });
    assert_eq!(r, Err(Refusal::Refused("OS-ul nu are cheia de semnare a proiectului".into())));
    assert!(line.ends_with("REFUZAT: refuzat: OS-ul nu are cheia de semnare a proiectului"), "{line}");
    assert_eq!(m.updates, ["os-812"]);
    assert_eq!(m.changes, 0);
    assert!(!Call::Update { version: "os-1".into() }.read_only());
    assert!(cyber_punte::release_ok("os-1") && cyber_punte::release_ok("os-999999") && !cyber_punte::release_ok("os-0x1"));
    assert!(Refusal::Busy.text().contains("actualizarea"));
}

/// P6-591: `copiaza` answers before anything is written; the copy goes on in pieces, its progress grows, and the bridge
/// answers meanwhile. The machine may refuse it (another copy under way).
#[test]
fn a_copy_runs_on_its_own_in_pieces() {
    let mut m = Mem::new();
    let data: Vec<u8> = (0..(3 * COPY_PIECE + 12_345) as u32).map(|i| (i * 7 ^ i >> 9) as u8).collect();
    m.files.insert("/disk/antrenare/model.kgr".into(), data.clone());
    let mut b = Bridge::new();
    let (r, line) = b.run(&mut m, &cp("/disk/antrenare/model.kgr", "/usb/punte/model.kgr"));
    assert_eq!(r, Ok(Reply::Started { bytes: data.len() as u64, text: "copia a inceput".into() }));
    assert!(line.starts_with("copiaza \u{b7} /disk/antrenare/model.kgr -> /usb/punte/model.kgr \u{b7} inceputa"), "{line}");
    assert_eq!(m.changes, 0, "nothing written before the job runs");
    let mut job = m.copies.pop().unwrap();
    assert!(job.progress().starts_with("verific sursa"), "{}", job.progress());
    let (mut steps, mut last) = (0, 0);
    let end = loop {
        steps += 1;
        if let Some(r) = job.step(&mut m).unwrap() {
            break r;
        }
        let (done, all) = job.work();
        assert!(done > last && done <= all && all == 3 * data.len() as u64);
        last = done;
        // Between two pieces the bridge answers.
        assert_eq!(b.run(&mut m, &Call::Status).0, Ok(Reply::Status("os-786".into())));
        if steps == 5 {
            assert!(job.progress().starts_with("scriu copia: /usb/punte/model.kgr 1 / 3 MiB"), "{}", job.progress());
            assert!(m.files.contains_key("/usb/punte/model.kgr.punte-nou") && !m.files.contains_key("/usb/punte/model.kgr"));
        }
    };
    // Four pieces each for the source, the writing and the reading back.
    assert_eq!(steps, 12);
    assert!(job.done() && job.step(&mut m).is_err());
    assert_eq!(end, Reply::Stored { bytes: data.len() as u64, sha256: Sha256::digest(&data) });
    assert_eq!(m.files["/usb/punte/model.kgr"], data);
    assert!(!m.files.keys().any(|k| k.ends_with(".punte-nou")));
    // A write refused in the middle (the second piece): nothing left.
    m.fail_at = Some(COPY_PIECE as u64);
    assert_eq!(ask(&mut m, cp("/disk/antrenare/model.kgr", "/disk/punte/d.kgr")), Err(Refusal::Failed("discul a refuzat".into())));
    assert!(!m.files.keys().any(|k| k.starts_with("/disk/punte/d.kgr")));
    m.fail_at = None;
    // The machine's refusal, as it is; nothing written.
    m.copy_no = Some("o copie prin punte e deja in lucru");
    let before = m.changes;
    assert_eq!(ask(&mut m, cp("/disk/antrenare/model.kgr", "/disk/punte/b.kgr")), Err(Refusal::Refused("o copie prin punte e deja in lucru".into())));
    assert_eq!(m.changes, before);
    // A file made meanwhile at the target: refused when the writing begins, nothing of the other one touched.
    m.copy_no = None;
    assert!(matches!(b.run(&mut m, &cp("/usb/VERSIUNE", "/disk/punte/c.txt")).0, Ok(Reply::Started { .. })));
    let mut job = m.copies.pop().unwrap();
    m.files.insert("/disk/punte/c.txt".into(), b"altul".to_vec());
    assert_eq!(job.step(&mut m), Err(Refusal::Exists));
    assert_eq!(m.files["/disk/punte/c.txt"], b"altul");
    // An empty file copies too.
    m.files.insert("/disk/antrenare/gol".into(), vec![]);
    assert_eq!(ask(&mut m, cp("/disk/antrenare/gol", "/disk/punte/gol")), Ok(Reply::Stored { bytes: 0, sha256: Sha256::digest(b"") }));
}
