//! P6-549 (command C-203 point 2, PLAN-OS 3.1): a row of the hub's queue that is a whole automatic list — a training
//! night, its exam — so nobody has to write the stick between two of them.
//!
//! ```text
//! - Q-31 · cand-752b · lista
//!   ceas 60
//!   ore-max 7
//!   reia 2
//!   test-placa …
//! ```
//!
//! The indented lines under the row are the list. Every line is checked before anything starts (one wrong line = the whole
//! row refused). The list then goes on the stick as `auto/teste.txt` with `ramai` and is run by `auto::run_if_present`,
//! the same code that ran the nights on the board: `ore-max`, the safety clock, `reia` after a cut, the emergency stop.
//! How it ended is kept on the stick (`coada-lista-stare.txt`, written by `auto.rs` through [`ended`]), so a list that was
//! cut off and went on at the next boot still reaches the queue's state (`coada::round`, `Next::Resume`).
//! Idea: batch schedulers, where a job is a script and its exit state outlives the node; our own code and format.

use super::{auto, ciclu, coada, hubcmd};
use crate::fs::{self, Kind};
use alloc::{format, string::String, vec::Vec};

/// The queue's word for such a row; also the word of `rand=` in `ciclu.txt` (`lista <sha256>`).
pub const WORD: &str = "lista";
/// The list waiting on the stick (from PORNIT until it runs, a restart into a new version included).
const TEXT: &str = "coada-lista.txt";
/// What became of it: `cheie=valoare` lines.
const STATE: &str = "coada-lista-stare.txt";
/// The end word of a list ended by the emergency stop: ESUAT, and the queue stops.
pub const EMERGENCY: &str = "URGENTA";
const MAX_LINES: usize = 40;
/// The most of the list's report that goes to the hub with the cycle's report (`gh-trimite` sends at most 1 MiB).
const REPORT_MAX: usize = 400 * 1024;

fn path(name: &str) -> String {
    format!("{}/{}", hubcmd::dir(), name)
}

/// Whether `line` of the queue file belongs to the row above it (at least two spaces or a tab in front, and text).
pub fn belongs(line: &str) -> bool {
    (line.starts_with("  ") || line.starts_with('\t')) && !line.trim().is_empty()
}

/// Checks the lines under a `lista` row: `Ok` = the list's text as it goes on the stick. `Err` = why, on one line.
pub fn check(id: u32, lines: &[&str]) -> Result<String, String> {
    let lines: Vec<&str> = lines.iter().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty()).collect();
    if lines.len() > MAX_LINES {
        return Err(format!("lista are {} randuri, cel mult {}", lines.len(), MAX_LINES));
    }
    let (mut commands, mut boards, mut ore_max) = (0usize, 0usize, false);
    for l in &lines {
        let number = |n: &str, max: u64| n.parse::<u64>().is_ok_and(|n| (1..=max).contains(&n));
        match l.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["ceas", n] if number(n, auto::MAX_MINUTES) => {}
            ["ore-max", n] if number(n, super::urgenta::ORE_MAX_MAX) => ore_max = true,
            ["reia", n] if number(n, super::reluare::MAX_RESUMES as u64) => {}
            ["ramai"] => {}
            ["ceas" | "ore-max" | "reia" | "ramai", ..] => return Err(format!("in lista: `{}` nu are forma buna", l)),
            _ => {
                match coada::row_kind(l).map_err(|why| format!("in lista: `{}`: {}", l, why))? {
                    coada::RowKind::List => {}
                    coada::RowKind::Board(_) => boards += 1,
                    coada::RowKind::Update => return Err(format!("in lista: `{}` e un rand al cozii, nu al unei liste", l)),
                }
                commands += 1;
            }
        }
    }
    if commands == 0 {
        return Err(String::from("lista e goala (randurile ei stau dedesubt, cu doua spatii in fata)"));
    }
    if boards > ciclu::MAX_BOARD_TESTS {
        return Err(format!("lista are {} teste pe placa, cel mult {} intr-o pornire", boards, ciclu::MAX_BOARD_TESTS));
    }
    if !ore_max && lines.iter().any(|l| super::urgenta::long_row(l)) {
        return Err(String::from("o rulare lunga cere `ore-max N` in lista (C-200)"));
    }
    let mut text = format!("# Q-{} din coada hub-ului (placa/coada-os.md)\nramai\n", id);
    for l in lines.iter().filter(|l| **l != "ramai") {
        text.push_str(l);
        text.push('\n');
    }
    Ok(text)
}

/// The board tests a row of the queue starts (`rows` = its list, or the row itself).
pub fn boards_in(rows: &str) -> usize {
    rows.lines().filter(|l| l.starts_with("test-placa")).count()
}

fn put(name: &str, text: &str) -> Result<(), String> {
    let p = path(name);
    let bad = |e: fs::FsError| format!("{}: {}", p, e.message());
    let _ = fs::remove(&p);
    fs::create(&p, Kind::File).map_err(bad)?;
    fs::write(&p, 0, text.as_bytes()).map_err(bad)?;
    fs::flush(&p).map_err(bad)
}

fn read(p: &str) -> Option<String> {
    fs::read_all(p).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Puts the list aside on the stick; returns the row's words for the cycle (`lista <sha256>`).
pub fn store(text: &str) -> Result<String, String> {
    put(TEXT, text)?;
    Ok(format!("{} {}", WORD, super::antrenare::sha256_hex(text.as_bytes())))
}

/// `lista <sha256>` -> the SHA-256.
pub fn stored_word(row: &str) -> Option<&str> {
    row.strip_prefix(WORD)?.strip_prefix(' ').filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// One `cheie=` value of the state text.
fn value<'a>(state: &'a str, key: &str) -> Option<&'a str> {
    state.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
}

/// How the list of `id` ended, from the stick: (GATA | ESUAT | URGENTA, the note, its report). None = it has no end.
pub fn outcome(id: &str) -> Option<(String, String, String)> {
    outcome_in(&read(&path(STATE))?, id)
}

fn outcome_in(state: &str, id: &str) -> Option<(String, String, String)> {
    if value(state, "comanda") != Some(id) {
        return None;
    }
    let get = |k: &str| String::from(value(state, k).unwrap_or(""));
    Some((String::from(value(state, "capat")?), get("nota"), get("raport")))
}

/// `auto.rs`, when a list ends (or is found cut off): kept for the queue when the list is the queue's own (its SHA-256).
/// Only the first end counts.
pub fn ended(sha: &str, what: &str, note: &str, report: &str) {
    let Some(state) = read(&path(STATE)) else { return };
    if value(&state, "lista") != Some(sha) || value(&state, "capat").is_some() {
        return;
    }
    let note = note.replace(['\n', '\r'], " ");
    if let Err(e) = put(STATE, &format!("{}nota={}\nraport={}\ncapat={}\n", state, note.trim(), report, what)) {
        auto::say(&format!("coada: capatul listei nu s-a putut scrie pe stick ({})\n", e));
    }
}

/// How a list that ran to its end did: GATA only with nothing refused and no board test or exam that failed. The note
/// starts with what matters most: the first failure, else the exam's grade, else the board's last verdict.
pub fn verdict(summary: &str, refused: usize, results: &[String]) -> (&'static str, String) {
    // P6-666: a training stopped on the board (`antrenare mini pe placa: oprita: …`) is not a GATA either.
    const BAD: [&str; 9] = ["NU TRECE", "NU A TERMINAT", "NU A RULAT", "NU a rulat", "oprit la ", "pornire rece", "REFUZAT la ", "pe placa: oprita: ", super::antrenare_copiaza_pachet::NOT_THERE];
    let bad = results.iter().find(|r| BAD.iter().any(|b| r.contains(b)));
    // A training's own verdict is at the end of a long line; the state file has room for a sentence.
    let short = |r: &str| -> String {
        let at = BAD.iter().filter_map(|b| r.find(b)).min().or_else(|| r.rfind("antrenare #513")).unwrap_or(0);
        let from = r[..at].rfind("; ").map_or(0, |i| i + 2);
        r[from..].chars().take(110).collect()
    };
    let what = if refused == 0 && bad.is_none() { "GATA" } else { "ESUAT" };
    match bad.or(results.last()) {
        Some(r) => (what, format!("{}; {}", short(r), summary)),
        None => (what, String::from(summary)),
    }
}

/// The results a row of the list printed: the board test's result line, the exam's grade; P6-554: Kronos's five notes on
/// one line (printed last, so it is what the queue's state shows) and a package that could not be put on the disk.
pub fn results_of(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            l.strip_prefix("REZULTAT TEST PLACA: ")
                .or_else(|| l.strip_prefix("kronos: ").filter(|r| r.starts_with("EXAMEN: ") || r.starts_with("NOTE KRONOS: ")))
                .or_else(|| l.strip_prefix("antrenare copiaza-pachet: ").filter(|r| r.starts_with(super::antrenare_copiaza_pachet::NOT_THERE)))
        })
        .map(String::from)
        .collect()
}

/// Runs the stored list now (`ciclu::test`, the version already checked). Returns the cycle's text, with how it ended.
pub fn run(id: &str, tag: &str, sha: &str) -> String {
    let stopped = |why: &str| format!("CICLU OPRIT: {}; nimic scris in placa\n", why);
    let Some(text) = read(&path(TEXT)).filter(|t| super::antrenare::sha256_hex(t.as_bytes()) == sha) else {
        return stopped("lista cozii nu mai e pe stick sau s-a schimbat");
    };
    let list = format!("{}/teste.txt", auto::DIR);
    if fs::kind(&list).is_ok() {
        return stopped("pe stick e deja o lista automata nerulata (auto/teste.txt)");
    }
    if fs::kind(auto::DIR).is_err() {
        let _ = fs::create(auto::DIR, Kind::Dir);
    }
    if let Err(e) = put(STATE, &format!("comanda={}\nversiune={}\nlista={}\n", id, tag, sha)) {
        return stopped(&e);
    }
    let written = fs::create(&list, Kind::File).and_then(|_| fs::write(&list, 0, text.as_bytes())).and_then(|_| fs::flush(&list));
    if let Err(e) = written {
        let _ = fs::remove(&list);
        return stopped(&format!("{}: {}", list, e.message()));
    }
    auto::run_if_present();
    end_text(id, tag)
}

/// The cycle's text for a list that ended (now, or at a boot after a cut).
pub fn end_text(id: &str, tag: &str) -> String {
    let Some((what, note, report)) = outcome(id) else {
        return String::from("CICLU ESUAT: lista nu a ajuns la capat (vezi rapoartele din auto/ de pe stick)\n");
    };
    let body = read(&report).map(|t| report_part(&t, REPORT_MAX)).unwrap_or_default();
    let line = match what.as_str() {
        "GATA" => format!("CICLU GATA ({}): {}", tag, note),
        _ => format!("CICLU ESUAT: {}", note),
    };
    format!("{}\n-- raportul listei: {}\n{}\n", line, report, body)
}

/// The part of the list's report worth sending: up to its result (the boot log after it stays on the stick). A longer one
/// keeps its start and, mostly, its end, where the summaries and the verdicts are (P6-558), with a row saying what is missing.
fn report_part(text: &str, max: usize) -> String {
    let end = text.find("\n== REZULTAT: ").map_or(text.len(), |i| text[i + 1..].find('\n').map_or(text.len(), |j| i + 1 + j));
    let text = &text[..end];
    if text.len() <= max {
        return String::from(text);
    }
    // Whole rows: the head ends after a line feed, the tail starts after one (a row longer than its part is cut in it).
    let mut a = max * 3 / 8;
    while !text.is_char_boundary(a) {
        a -= 1;
    }
    let head = text[..a].rfind('\n').map_or(a, |i| i + 1);
    let mut b = text.len() - (max - max * 3 / 8);
    while !text.is_char_boundary(b) {
        b += 1;
    }
    let tail = text[b..].find('\n').filter(|i| b + i + 1 < text.len()).map_or(b, |i| b + i + 1);
    let gap = if text[..head].ends_with('\n') { "" } else { "\n" };
    format!("{}{}-- lipsesc {} octeti din mijlocul raportului (intreg: pe stick) --\n{}", &text[..head], gap, tail - head, &text[tail..])
}

/// The word of a `run kronos` row that stands for the model of the last finished #513 run (its step is only known after
/// the run, so a queue written in the evening cannot name the file).
pub const LAST_MODEL: &str = "ultimul-513";

/// `cmd` with [`LAST_MODEL`] replaced by the file; any other command as it is. `Err` = there is no such model.
pub fn with_last_model(cmd: &str) -> Result<String, String> {
    with_model(cmd, super::antrenare_model513::last_model)
}

fn with_model(cmd: &str, model: impl Fn() -> Result<String, String>) -> Result<String, String> {
    let words: Vec<&str> = cmd.split_whitespace().collect();
    if !matches!(words.as_slice(), ["run", "kronos", ..]) || !words.contains(&LAST_MODEL) {
        return Ok(String::from(cmd));
    }
    let file = model().map_err(|why| format!("{}: {}", LAST_MODEL, why))?;
    Ok(words.iter().map(|w| if *w == LAST_MODEL { file.as_str() } else { *w }).collect::<Vec<_>>().join(" "))
}

/// P6-580 (C-206 p. 3, Adrian 22 Dec "da"): Adrian's key for a list started through the bridge (beside the queue's switch).
pub const BRIDGE_KEY: &str = "permite-punte-lista";
/// A list the bridge started in this power-on and that has not ended (the `ramai` ones end without a restart).
static BRIDGE_LIST: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// Training rows go deep; the list runs in its own thread so the bridge keeps answering `stare` / `citeste` meanwhile.
const BRIDGE_STACK: usize = 256 * 1024;
/// The answer leaves first (the relay passes it on to claude.ai).
const BRIDGE_AFTER_MS: u64 = 2_000;

/// P6-580: a list started through the bridge is on its way (before its first row too).
pub fn bridge_list() -> bool {
    BRIDGE_LIST.load(core::sync::atomic::Ordering::Acquire)
}

/// P6-580: why a list may not start through the bridge now (its rows were already accepted one by one by `auto::check_row`).
pub fn bridge_refused(text: &str) -> Option<String> {
    let key = format!("{}/{}", hubcmd::dir(), BRIDGE_KEY);
    if fs::kind(&key).is_err() {
        return Some(format!("lipseste cheia lui Adrian {}: lista nu porneste (o poti pune deoparte cu `scrie` in /disk/punte)", key));
    }
    if crate::revenire::confirming("/usb") {
        return Some(String::from("versiunea noua e in primul ei minut (inca neconfirmata); incearca peste un minut"));
    }
    if bridge_list() || auto::unattended() || auto::list_in_loop() {
        return Some(String::from("ruleaza deja o lista automata"));
    }
    if ciclu::in_progress() {
        return Some(String::from("ruleaza un ciclu de probe; dupa capatul lui"));
    }
    if super::urgenta::stop_asked() {
        return Some(String::from("o oprire de urgenta e in curs"));
    }
    if coada::active() {
        return Some(String::from("coada din hub e pornita: intai `coada-opreste` (sau lista ca rand `lista` in coada, prin centru)"));
    }
    if fs::kind(&format!("{}/teste.txt", auto::DIR)).is_ok() {
        return Some(format!("pe stick e deja o lista nerulata ({}/teste.txt)", auto::DIR));
    }
    if let Err((why, cold)) = ciclu::slots_for(boards_in(text)) {
        return Some(format!("{}; {}", why, if cold { "trebuie o pornire rece (Adrian)" } else { "intai `reporneste`, apoi lista" }));
    }
    None
}

/// P6-580: puts the list on the stick as `auto/teste.txt` (exactly the checked text) and runs it in its own thread, by the
/// same code as a list found at boot. `Ok(what happens now)`.
pub fn start_for_bridge(text: &str, sha: &str) -> Result<String, String> {
    if let Some(why) = bridge_refused(text) {
        return Err(why);
    }
    if BRIDGE_LIST.swap(true, core::sync::atomic::Ordering::AcqRel) {
        return Err(String::from("ruleaza deja o lista automata"));
    }
    let list = format!("{}/teste.txt", auto::DIR);
    let written = fs::create_dirs(auto::DIR)
        .and_then(|_| fs::create(&list, Kind::File))
        .and_then(|_| fs::write(&list, 0, text.as_bytes()))
        .and_then(|_| fs::flush(&list));
    if let Err(e) = written {
        let _ = fs::remove(&list);
        BRIDGE_LIST.store(false, core::sync::atomic::Ordering::Release);
        return Err(format!("{}: {}", list, e.message()));
    }
    // Read back: the list that runs is the one that was checked.
    if fs::read_all(&list).map(|b| super::antrenare::sha256_hex(&b)).ok().as_deref() != Some(sha) {
        let _ = fs::remove(&list);
        BRIDGE_LIST.store(false, core::sync::atomic::Ordering::Release);
        return Err(String::from("lista recitita de pe stick nu e aceeasi; nu porneste"));
    }
    crate::sched::spawn_with_stack(run_for_bridge, BRIDGE_STACK);
    let after = if text.lines().any(|l| l.split('#').next().unwrap_or("").trim() == "ramai") {
        "dupa ea OS-ul ramane pornit (ramai)"
    } else {
        "la capat calculatorul reporneste (fara `ramai` in lista)"
    };
    Ok(format!("lista pusa pe stick ({}) si pornita peste cateva secunde, ca o lista gasita la pornire; raportul: {}/raport-*.txt; {}. \
Cat ruleaza, puntea merge doar cu stare, listeaza, citeste si coada-opreste.", list, auto::DIR, after))
}

fn run_for_bridge() {
    crate::sched::sleep_ms(BRIDGE_AFTER_MS);
    auto::say("auto: lista pornita prin punte\n");
    auto::run_if_present(); // returns only for a list that keeps the OS on (`ramai`)
    BRIDGE_LIST.store(false, core::sync::atomic::Ordering::Release);
    crate::net::punte::note_from_list("lista pornita prin punte: gata, OS-ul ramane pornit");
}

/// Boot-time self test (every test build): the lines, the verdict, the state, the model's word.
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    const NIGHT: &str = "test-placa --baza --pas-q8-adunare-2 --viteza-513 --lot-513 6 --pasi-513 72819 --punct-513 2000 --rata-kronos --start-pachet --adunare-loturi-4 --ferestre-pachet";
    let night = ["  ceas 60", "  ore-max 7", "  reia 2", "  paznic", "  antrenare copiaza-pachet", "  antrenare punct-nou", "  test-placa --baza", "  antrenare punct-513"];
    let with_long: Vec<&str> = night.iter().map(|l| if l.contains("--baza") { NIGHT } else { *l }).collect();
    let text = check(31, &with_long).expect("coada lista: noaptea");
    assert!(text.starts_with("# Q-31 ") && text.contains("\nramai\nceas 60\nore-max 7\nreia 2\npaznic\n") && text.ends_with("antrenare punct-513\n"), "coada lista: {}", text);
    assert!(boards_in(&text) == 1 && check(32, &with_long) != Ok(text.clone()), "coada lista: doua nopti la fel trebuie sa fie liste diferite");
    let four = ["test-placa"; 4];
    assert!(check(1, &four).is_ok());
    for (lines, why) in [
        (&["ceas 60", "ramai"][..], "goala"),
        (&["test-placa"; 5][..], "cel mult 4"),
        (&["ceas 60", NIGHT][..], "ore-max"),
        (&["ore-max 0", "uptime"][..], "forma buna"),
        (&["uptime", "rm -r /"][..], "rm -r /"),
        (&["uptime", "gpu lant"][..], "Adrian de fata"),
        (&["paznic proba"][..], "reporneste"),
        (&["test-placa --nimic"][..], "refuzat"),
    ] {
        assert!(check(1, lines).is_err_and(|w| w.contains(why)), "coada lista: {:?} -> {:?}", lines, check(1, lines));
    }
    assert!(belongs("  uptime") && belongs("\tuptime") && !belongs("- Q-2") && !belongs("   ") && !belongs(" nota"));
    // The verdict rows as the board wrote them on 18 Dec (os-automat, raport-20261218-1539 / -2128) and 16 Dec.
    let trains = results_of("x\nREZULTAT TEST PLACA: kronos: lant: gpu0: rezultat lant: toti pasii au trecut (5862889 scrieri); kronos: PE PLACA: 16 simboluri; antrenare #513 pe placa (arena in VRAM): TRECE (pasul #513)\n");
    let (what, note) = verdict("REZULTAT: 6 rulate, 0 refuzate, 20241 s", 0, &trains);
    assert!(what == "GATA" && note.starts_with("antrenare #513 pe placa (arena in VRAM): TRECE") && note.ends_with("20241 s"), "coada lista: {} {}", what, note);
    assert_eq!(verdict("r", 1, &trains).0, "ESUAT");
    let cut = results_of("REZULTAT TEST PLACA: kronos: rezultat lant: toti pasii au trecut; antrenare #513 pe placa (arena in VRAM): NU A TERMINAT (vezi raportul)");
    assert!(matches!(verdict("r", 0, &cut), ("ESUAT", ref n) if n.starts_with("antrenare #513 pe placa (arena in VRAM): NU A TERMINAT")), "coada lista: {:?}", verdict("r", 0, &cut));
    // P6-666: the proba-24 summary (29 Dec) with the stop now in it = ESUAT, the stop named.
    let p24 = results_of("REZULTAT TEST PLACA: kronos: lant: gpu0: rezultat lant: toti pasii au trecut (4649 scrieri); antrenare mini pe placa (arena in VRAM): TRECE (antrenarea cu arena in VRAM = oracolul); antrenare mini pe placa: oprita: argument invalid: antrenare-513: comenzile unui pas nu incap\n");
    assert!(matches!(verdict("r", 0, &p24), ("ESUAT", ref n) if n.contains("oprita: argument invalid")), "coada lista: {:?}", verdict("r", 0, &p24));
    // P6-673 (§3a): #513's stop under its own label still ends the list ESUAT.
    let s3a = results_of("REZULTAT TEST PLACA: kronos: lant: gpu0: rezultat lant: toti pasii au trecut (4649 scrieri); antrenare mini pe placa (arena in VRAM): TRECE (antrenarea cu arena in VRAM = oracolul); antrenare #513 pe placa: oprita: timeout dupa 2000000 us (eroarea antrenarii #513; antrenarea mini a trecut mai sus)\n");
    assert!(matches!(verdict("r", 0, &s3a), ("ESUAT", ref n) if n.contains("antrenare #513 pe placa: oprita: timeout")), "coada lista: {:?}", verdict("r", 0, &s3a));
    // P6-669 (RO60-1): a #513 row refused before step 1 (T46-2, Z4-2 ...) = ESUAT, no longer GATA after the mini run's TRECE.
    let refused = results_of("REZULTAT TEST PLACA: kronos: lant: gpu0: rezultat lant: toti pasii au trecut (4649 scrieri); antrenare mini pe placa (arena in VRAM): TRECE (antrenarea cu arena in VRAM = oracolul); antrenare #513 pe placa: NU A RULAT: refuzat inainte de primul pas (vezi randul de mai sus); nimic trimis\n");
    assert!(matches!(verdict("r", 0, &refused), ("ESUAT", ref n) if n.contains("refuzat inainte de primul pas")), "coada lista: {:?}", verdict("r", 0, &refused));
    let stop = results_of("REZULTAT TEST PLACA: kronos: lant: gpu0: rezultat lant: oprit la i7-booter-gsp (722 scrieri); #513 NU a rulat pe placa");
    assert_eq!(verdict("r", 0, &stop).0, "ESUAT");
    let exam = results_of("kronos: examen /usb/1: bpb 1.0789\nkronos: EXAMEN: bpb 1.2678 pe grupul de 3 texte (suma)\n");
    assert!(matches!(verdict("r", 0, &exam), ("GATA", ref n) if n.starts_with("EXAMEN: bpb 1.2678 pe grupul de 3 texte")));
    // P6-554: the five notes; a refused exam; a package that is not on the stick, before a training that then refused.
    let five = results_of("kronos: EXAMEN: bpb 1.2666 pe grupul de 3 texte\nkronos: EXAMEN martor fabule: bpb 0.1031 (x)\nkronos: NOTE KRONOS: romana 1.266554; examen_bpb 0.430700; cod 0.898700; numere 0.504900; fabule 0.103100 (biti pe octet, mai mic = mai bine)\n");
    assert!(matches!(verdict("r", 0, &five), ("GATA", ref n) if n.starts_with("NOTE KRONOS: romana 1.266554;") && n.contains("fabule 0.103100")), "coada lista: {:?}", verdict("r", 0, &five));
    assert_eq!(verdict("r", 0, &results_of("kronos: NOTE KRONOS: REFUZAT la cod (/usb/x): fara randul de note")).0, "ESUAT");
    let gone = results_of("antrenare copiaza-pachet: PACHETUL CERUT NU E PE DISC: S9; pe disc nu e niciun pachet intreg; pe stick\nREZULTAT TEST PLACA: antrenare #513 pe placa: NU A RULAT\n");
    assert!(matches!(verdict("r", 0, &gone), ("ESUAT", ref n) if n.starts_with("PACHETUL CERUT NU E PE DISC: S9")), "coada lista: {:?}", verdict("r", 0, &gone));
    // The state on the stick.
    let st = "comanda=Q-31\nversiune=os-1\nlista=aa\n";
    assert!(outcome_in(st, "Q-31").is_none());
    let st = format!("{}nota=a=b; c\nraport=/usb/auto/r.txt\ncapat=GATA\n", st);
    assert_eq!(outcome_in(&st, "Q-31"), Some((String::from("GATA"), String::from("a=b; c"), String::from("/usb/auto/r.txt"))));
    assert!(outcome_in(&st, "Q-3").is_none());
    assert_eq!(report_part("a\n== REZULTAT: 1 rulate ==\njurnal\n", REPORT_MAX), "a\n== REZULTAT: 1 rulate ==");
    // P6-558: a night's report is longer than the limit; its end (the verdict) must get through, in whole rows.
    let rows: String = (0..200).map(|i| format!("pasul {:03} ă\n", i)).collect();
    let long = format!("{}TRECE\n== REZULTAT: 1 rulate ==\njurnal\n", rows);
    let full = long.len() - "\njurnal\n".len();
    assert_eq!(report_part(&long, full), long[..full]);
    for max in 400..430 {
        let part = report_part(&long, max);
        let (head, rest) = part.split_once("-- lipsesc ").expect("coada lista: raportul lung fara semn");
        let (missing, tail) = rest.split_once(" octeti din mijlocul raportului (intreg: pe stick) --\n").expect("coada lista: semnul");
        assert!(head.starts_with("pasul 000 ă\n") && head.ends_with("ă\n") && tail.starts_with("pasul ") && tail.ends_with("ă\nTRECE\n== REZULTAT: 1 rulate =="), "coada lista: {}", part);
        assert!(head.len() + tail.len() <= max && missing.parse() == Ok(full - head.len() - tail.len()), "coada lista: {}", part);
    }
    let one = "x".repeat(1000);
    assert!(report_part(&one, 80) == format!("{}\n-- lipsesc 920 octeti din mijlocul raportului (intreg: pe stick) --\n{}", &one[..30], &one[..50]));
    assert!(stored_word(&format!("lista {}", "a".repeat(64))).is_some() && stored_word("lista rm").is_none() && stored_word("listas").is_none());
    // The model of the last finished run.
    let m = || Ok(String::from("/disk/m.kgr"));
    assert_eq!(with_model("run kronos --model ultimul-513 --examen /usb/a", m), Ok(String::from("run kronos --model /disk/m.kgr --examen /usb/a")));
    assert_eq!(with_model("cat ultimul-513", m), Ok(String::from("cat ultimul-513")));
    assert!(with_model("run kronos --model ultimul-513", || Err(String::from("lipseste"))).is_err_and(|e| e.contains("ultimul-513: lipseste")));
    crate::info!("test: coada OS (P6-549): lista intreaga ca un rand, verdictul, capatul pe stick, ultimul model OK");
}
