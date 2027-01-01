//! P6-27 (command C-25): `kronos` — the real Kronos model in the OS, through our KGR1 engine (`src/kgr.rs`).
//!
//!   kronos [optiuni] <text>                continues the text (greedy), writes it as it comes, shows tokens per second
//!   kronos [optiuni] --simboluri 1,2,3     the same from token ids
//!   kronos [optiuni] --codeaza <text>      only the tokenizer: the ids of the text and the text decoded back
//!   kronos --verifica <model.kgr> <ref>    compares the engine with a reference file (logits + greedy continuation)
//!   kronos --vectori <vectori.json> <fel>  the official Kronos test vectors (hub `integrare/kronos/vectori/`, P6-27b),
//!                                          `fel` = f32 or q8_0; the model file is next to the JSON
//!   kronos --control                       P6-38 (C-46): the 3 control texts of the model (recognised by its SHA-256)
//!                                          against the tokens Kronos published for it (hub `integrare/kronos/MODEL.md`)
//!   kronos [optiuni] --examen <a> [--examen <b> …] [--caractere N]   Kronos's bpb exam on the CPU (P6-148); with several
//!                                          files also the group's bpb = sum of bits / sum of bytes (P6-432 b)
//!   kronos [optiuni] --examen-bpb <f> | --martor <nume>=<f>   P6-450 (C-198 step 1.5): Kronos's `examen_bpb` (the first
//!                                          characters, uncut) and its witnesses (cod, numere, fabule: cut as the group),
//!                                          each its own note; with the group too, one line `NOTE KRONOS: …` with all
//!   kronos [optiuni] --note-kronos <dosar>  all five notes from the fixed places under <dosar> (`NOTE_FILES`)
//!   kronos [optiuni] --note-ec1 <dosar> [--iesire <raport.json>]   Kronos's conversation exam EC-1 (notes N1-N5, the report
//!                                          and the 20 answers), from the files under <dosar> (`src/ec1.rs`)
//! Options: `--model <cale>` (default, P6-60: kronos_513_q8_0.kgr in /usb/kronos, else kronos_477_q8_0.kgr, else
//! kronos_459_q8_0.kgr (the fallbacks), else the first *.kgr there), `--dosar <cale>` (look there instead of /usb/kronos), `--n <simboluri>` (default 32), `--fire <n>`
//! (default: every processor), `--fara-vector` (scalar arithmetic even when AVX2 + FMA exist), `--suma <hex>` (the
//! SHA-256 the file must have; otherwise `<model>.sha256` next to it, if present; otherwise, P6-38, the sum of the
//! known model with that file name), `--reglaj <cale>` (the tuning file;
//! default `/usb/kronos/reglaj-<procesor>.txt` when it exists, written by `kronos-calcul --cauta`, P6-28). `--fire` and
//! `--fara-vector` win over the tuning file. `--fire-proiectie <n>` (P6-39): threads of the attention's projection while
//! generating (default: `fire_proiectie` from the tuning file, else as many as the model's heads). `--profil` (P6-29, C-29): after the text, where the time of the generated
//! tokens went (TSC cycles per kind of work: the products per layer kind, the output head, attention, the rest, the
//! wait for threads, writing the text on the screen), with ms per token and GB/s of weights for the products.
//! `--fara-cedari` (P6-47, C-67): waiting threads never yield their processor (refused with more threads than processors).
//! With `--profil` and one block per token, every stage is also shown as seen by all threads (work, threads that worked,
//! how late the last one started, yields).
//! `--fara-ecran` (P6-36): the generated text is written only at the end (otherwise whole lines, in one block at most
//! once a second, P6-39).
//! `--repetitie <p>` (P6-29, optional, off by default): divides (or multiplies, when negative) the logit of every token
//! already in the text by p > 1 before the greedy choice; without it the result is the plain greedy one.
//! The shell splits on spaces, so the words of the text are joined back with one space (surrounding `"` removed).
//! The tokenizer is the one inside the model file (`tokenizer.bpe`, `src/bpe.rs`, P6-27b). Generation stops at a
//! special token (`<|endoftext|>`), at `--n` tokens or at the end of the context.
//!
//! `kronos intreaba "<intrebare>"` (P6-TUF-72, coada #71 of the TUF lab) is the same as `--intreaba`, for the terminal.
//! `--intreaba <intrebare>` (P6-61, C-84 item 3): Kronos as an assistant. The prompt is the last exchanges of the history
//! (`--istoric <cale>`, default `<dosar>/conversatie.txt` on the stick) plus `Intrebare: <q>\nRaspuns:`; generation stops
//! at the end of the answer's first line; the exchange is appended to the history. The model only continues text (it
//! was not trained for conversation), and the program says so.
//!
//! In the window the answer can be longer (hub `echipa-25/e25-chat-os`, diff 02): up to `--n` tokens (`ANSWER_N` = 128 when
//! `--n` is not given) and `ANSWER_LINES` lines, to the first empty line or to a line that begins a new exchange; Esc stops
//! it and keeps what was written. In the history the lines of an answer stay right under its `Raspuns:` line.
//! P6-685 (C-215 (A) item 2): an answer cut at the token budget (in the window and in `--conversatie`) ends at its last
//! whole sentence (`.`, `!`, `?` or `…` before a space or the end, with a closing quote or bracket kept), when it has
//! one; the rest of the half sentence is not shown and not saved. `--test-taiere` checks that cut on fixed texts.
//!
//! Ctrl+L in the window (hub `echipa-25/e25-chat-os`, diff 03): the list of the models on the disks (`model_list`: the
//! folder in use, `/disk/kronos`, `/usb/kronos` and the folders of the models trained in the OS, `/disk/antrenare/*/`);
//! Up / Down and Enter open a new window with the chosen model (`--fereastra=<model>`, one argument, as the launcher can
//! give) and close this one. A model chosen this way keeps its own history, `<dosar>/conversatie-<model>.txt`. The model
//! taken when nothing is chosen (`default_model`) is the same as before.
//! `--fereastra-modele` (P6-678, the menu's "Modele Kronos" through `kronos-modele`): the same window, opened with that list
//! already on the screen.
//!
//! `--scoate` (hub `echipa-25/e25-chat-os`, diff 01): the whole conversation written to a new text file next to the
//! history, `<istoric>-scoasa-N.txt`: `Întrebare: …` / `Răspuns: …` pairs with an empty line between (the form read by
//! the hub's `compara_chat`). No model is loaded and the history is only read. In the window: Ctrl+S.
//!
//! `--conversatie` (P6-65, C-87 item 3): the same, for several questions typed at the keyboard (`Tu: `), the model loaded
//! once; a line ending in `\` continues on the next one; an empty line or `gata` ends. Every exchange goes to the history.
//!
//! `--gpu` (P6-62 step 3, C-83): the greedy continuation on the video card. Started only from the shell, which asks
//! `DA` first (the whole window chain of `gpu lant` runs once, the text at its `i14-simbol` step, every token compared
//! in the kernel with the processor). Any error (no `DA`, a build that cannot write to the card, the chain stopped,
//! a token that does not match, time out) -> the same text on the processor, with a note. `--gpu-sim` = the same on
//! the gpu-sim models (test builds only). Plain greedy only (not with `--repetitie` or `--intreaba`).
//! P6-66 (C-87 item 1): after the board, the same text runs on the processor and one line compares the speeds (board
//! clock vs processor) and says whether the tokens are identical (exit 1 if not).
//!
//! `--rezuma <cale>` (P6-TUF-65, coada #63): the summary of a document (a PDF's pages or a text file), on the processor:
//! Kronos continues `Textul: <the start that fits> Rezumatul textului de mai sus, pe scurt:` up to an empty line (64
//! tokens unless `--n`), and the key sentences of the whole text are picked without the model (`src/rezumat.rs`).
//! `--rezuma=<cale>` (one argument, as the editor's Ctrl+R and the PDF reader's `k` start it) shows it in a window;
//! `s` there saves `<nume>-rezumat.txt` next to the document.
//!
//! Exit codes: 0 ok, 1 reference mismatch, 2 bad arguments, 3 wrong SHA-256, 4 cannot read or parse the model.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::{string::String, vec::Vec};
use cyber_crypto::Digest;
use cyber_crypto::sha2::Sha256;
#[path = "../unicode.rs"]
mod unicode;
#[path = "../jscan.rs"]
mod jscan;
#[path = "../bpe.rs"]
mod bpe;
#[path = "../rezumat.rs"]
mod rezumat;
#[path = "../png.rs"]
#[allow(dead_code)] // only inflate is used, by the PDF reader
mod png;
#[path = "../pdf.rs"]
#[allow(dead_code)] // only the text of the pages is used here
mod pdf;
#[path = "../kgr.rs"]
#[allow(dead_code)] // the search part (Tuning::to_text, Mat::from_q8) is used by kronos-calcul
mod kgr;
#[path = "../ec1_reluare.rs"]
mod ec1_reluare;
#[path = "../ec1_date.rs"]
mod ec1_date;
#[path = "../ec1.rs"]
mod ec1;

use bpe::Tokenizer;
use jscan::Scan;
use kgr::{File, Model};
use cyber_user::println;

cyber_user::entry!(main);
cyber_user::heap!(32 * 1024 * 1024);

/// Declared tolerance against the float64 reference: |engine - ref| <= TOL * (1 + |ref|) for every logit.
const TOL: f32 = 1e-4;

/// Writes the whole file again (the history is small).
fn save(path: &str, data: &[u8]) -> Result<(), String> {
    let _ = cyber_user::remove(path);
    let r = cyber_user::create(path, false);
    if r < 0 {
        return Err(alloc::format!("{}: {}", path, cyber_user::error_text(r)));
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(alloc::format!("{}: {}", path, cyber_user::error_text(fd)));
    }
    let w = cyber_user::write(fd as u64, data);
    cyber_user::close(fd);
    if w != data.len() as i64 { Err(alloc::format!("{}: scriere incompleta", path)) } else { Ok(()) }
}

/// Writes `data` to the new file `path`, at its end, then asks the disk to write it out. Nothing is removed or
/// rewritten: if the write stops half way, what was written stays and the error says so.
fn write_new(path: &str, data: &[u8]) -> Result<(), String> {
    let r = cyber_user::create(path, false);
    if r < 0 {
        return Err(alloc::format!("{}: {}", path, cyber_user::error_text(r)));
    }
    append(path, data)
}

/// C215-1 (hub `echipa-25/e25-revizie-os/CHAT-KRONOS.md`): adds `data` at the end of `path` (made if it is not there)
/// and asks the disk to write it out. The bytes already in the file are never removed or rewritten, so a full disk, a
/// failed write or a cut of power can lose the new piece, never the old ones. If the file does not end with an end of
/// line (an earlier write that stopped half way), an empty line goes first, so the new piece starts on its own line.
fn append(path: &str, data: &[u8]) -> Result<(), String> {
    if cyber_user::stat(path) == cyber_user::E_NOT_FOUND {
        let r = cyber_user::create(path, false);
        if r < 0 {
            return Err(alloc::format!("{}: {}", path, cyber_user::error_text(r)));
        }
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(alloc::format!("{}: {}", path, cyber_user::error_text(fd)));
    }
    let mut end = cyber_user::seek(fd, 0, 2);
    let mut cut = false;
    if end > 0 {
        let mut last = [0u8; 1];
        cut = cyber_user::seek(fd, end - 1, 0) >= 0 && cyber_user::read(fd, &mut last) == 1 && last[0] != b'\n';
        end = cyber_user::seek(fd, 0, 2);
    }
    if end < 0 {
        cyber_user::close(fd);
        return Err(alloc::format!("{}: {}", path, cyber_user::error_text(end)));
    }
    if cut && cyber_user::write(fd as u64, b"\n\n") != 2 {
        cyber_user::close(fd);
        return Err(alloc::format!("{}: scriere incompleta", path));
    }
    // RO56-2 (hub `echipa-25/e25-revizie-os/RUNDA-5.md`): the kernel takes at most `WRITE_MAX` bytes in one `write`
    // (bigger = refused whole), so the data goes in pieces; a piece written short stops here.
    let mut w = 0usize;
    for piece in data.chunks(WRITE_MAX) {
        let r = cyber_user::write(fd as u64, piece);
        w += r.max(0) as usize;
        if r != piece.len() as i64 {
            break;
        }
    }
    cyber_user::close(fd);
    let synced = cyber_user::sync(path);
    if w != data.len() {
        return Err(alloc::format!("{}: scriere incompleta ({} din {} octeti)", path, w, data.len()));
    }
    if synced < 0 {
        return Err(alloc::format!("{}: scris, dar nesincronizat: {}", path, cyber_user::error_text(synced)));
    }
    Ok(())
}

/// The most the kernel's `write` takes in one call (`kernel/src/syscall/mod.rs`, `write`).
const WRITE_MAX: usize = 64 * 1024;
/// RO75-3 (hub e25-revizie-os T75): the largest `--test-pauza-simbol` (ms after each symbol; the window does not see Esc
/// while it waits).
const TEST_PAUSE_MAX_MS: u64 = 2000;

fn now_ms() -> u64 {
    cyber_user::mem_info().map(|m| m.uptime_ms).unwrap_or(0)
}

/// The whole file in a fresh memory region (aligned to 2 MiB, so every tensor is aligned too).
fn read_all(path: &str) -> Result<&'static [u8], String> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(alloc::format!("{}: {}", path, cyber_user::error_text(size)));
    }
    let size = size as usize;
    let buf = cyber_user::mem_map(size.max(1)).map_err(|e| alloc::format!("memorie: {}", cyber_user::error_text(e)))?;
    // SAFETY: a fresh region of at least `size` bytes owned by this program, never freed while the program runs.
    let buf = unsafe { core::slice::from_raw_parts_mut(buf, size) };
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(alloc::format!("{}: {}", path, cyber_user::error_text(fd)));
    }
    let mut at = 0;
    while at < size {
        let n = cyber_user::read(fd, &mut buf[at..]);
        if n < 0 {
            cyber_user::close(fd);
            return Err(alloc::format!("{}: {}", path, cyber_user::error_text(n)));
        }
        if n == 0 {
            break;
        }
        at += n as usize;
    }
    cyber_user::close(fd);
    if at != size {
        return Err(alloc::format!("{}: am citit {} octeti din {}", path, at, size));
    }
    Ok(buf)
}

/// P6-432 b: the first `keep` bytes of a file and the SHA-256 of the WHOLE file, read in pieces of 1 MiB (Kronos's
/// validations are tens of MB; the exam needs at most 4 bytes per character). Returns (prefix, sha256, file size).
fn read_prefix_sha(path: &str, keep: usize) -> Result<(Vec<u8>, [u8; 32], usize), String> {
    let fd = cyber_user::open(path);
    if fd < 0 {
        return Err(alloc::format!("{}: {}", path, cyber_user::error_text(fd)));
    }
    let mut chunk = alloc::vec![0u8; 1 << 20];
    let mut head: Vec<u8> = Vec::new();
    let mut sha = Sha256::new();
    let mut total = 0usize;
    loop {
        let n = cyber_user::read(fd, &mut chunk);
        if n < 0 {
            cyber_user::close(fd);
            return Err(alloc::format!("{}: {}", path, cyber_user::error_text(n)));
        }
        if n == 0 {
            break;
        }
        let part = &chunk[..n as usize];
        sha.update(part);
        if head.len() < keep {
            let take = core::cmp::min(keep - head.len(), part.len());
            head.extend_from_slice(&part[..take]);
        }
        total += part.len();
    }
    cyber_user::close(fd);
    let size = cyber_user::stat(path);
    if size >= 0 && size as usize != total {
        return Err(alloc::format!("{}: am citit {} octeti din {}", path, total, size));
    }
    Ok((head, sha.finish(), total))
}

fn hex(d: &[u8; 32]) -> String {
    d.iter().map(|b| alloc::format!("{:02x}", b)).collect()
}

/// One control text of a known model: its tokens and the first greedy tokens Kronos published for it.
struct Control {
    text: &'static str,
    ids: &'static [u32],
    greedy: &'static [u32],
    greedy_text: &'static str,
}

/// A model the OS knows (P6-38, C-46): the file name expected on the stick, its SHA-256 and its control texts.
struct Known {
    name: &'static str,
    file: &'static str,
    sha256: &'static str,
    controls: [Control; 3],
}

const TEXTS: [&str; 3] = ["Ana are mere.", "Capitala României este", "def suma(a, b):"];
/// The tokens of the 3 texts with the w2 tokenizer (the same in every model below: hub `MODEL.md`, `vectori.json`).
const IDS: [&[u32]; 3] = [&[65, 1988, 1585, 2717, 46], &[7132, 1373, 2710, 5734, 1744], &[2082, 15746, 40, 97, 44, 1376, 1754]];

const fn control(i: usize, greedy: &'static [u32], greedy_text: &'static str) -> Control {
    Control { text: TEXTS[i], ids: IDS[i], greedy, greedy_text }
}

/// Hub `integrare/kronos/MODEL.md` (S83b, C-82) for #513, (S54, C-44) for #477 and #459;
/// `integrare/kronos/vectori/vectori.json` (q8_0) for the tiny random model of the official vectors (on the test disk,
/// so the control path is tested in QEMU). The order of the first three is the default choice (P6-60).
/// P6-122 (C-158 point 3): #651 (hub `integrare/kronos/MODEL_651.md`, S128), run by the test cycle with `--model`
/// (`test-placa … --k651`); never the default choice (the first three stay as they were).
const KNOWN: [Known; 5] = [
    Known {
        name: "#513",
        file: "kronos_513_q8_0.kgr",
        sha256: "66f734b3136206d1be8825b1188b1a90f0c5b00c2e19746547f327f9b95c5859",
        controls: [
            control(0, &[2233, 1585, 32, 475, 50], " Acum are 1192"),
            control(1, &[8369, 1497, 4444, 6882, 44], " orașul Baia Mare,"),
            control(2, &[1510, 1947, 1358, 1778, 1376], "\n    return a * b"),
        ],
    },
    Known {
        name: "#477 (rezerva)",
        file: "kronos_477_q8_0.kgr",
        sha256: "bcbe8187087dbb3e531a8a7b10991cd24ea14a6e067d07c0fcbb8d3edd753963",
        controls: [
            control(0, &[2233, 1585, 32, 475, 50], " Acum are 1192"),
            control(1, &[8369, 1497, 2207, 117, 44], " orașul Bacău,"),
            control(2, &[1510, 1947, 1358, 1646, 1376], "\n    return a + b"),
        ],
    },
    Known {
        name: "#459 (rezerva)",
        file: "kronos_459_q8_0.kgr",
        sha256: "e80618b4ef555983085c3127acb10114e4f4915d939734207aa849ba0f6d382e",
        controls: [
            control(0, &[2233, 1585, 32, 475, 50], " Acum are 1192"),
            control(1, &[8369, 1497, 4444, 6882, 46], " orașul Baia Mare."),
            control(2, &[1510, 1947, 1358, 1646, 1376], "\n    return a + b"),
        ],
    },
    Known {
        name: "#651",
        file: "kronos_651_q8_0.kgr",
        sha256: "2edf75ac12eedb54bd2eace55d82bf5c14cc3240e11c0fca40263d3e65ea0bf2",
        controls: [
            control(0, &[1471, 1988, 4397, 1547, 3666], " Ana stă la et"),
            control(1, &[8369, 4043, 46, 10, 10], " orașul București.\n\n"),
            control(2, &[1510, 1947, 5017, 40, 97], "\n    return sum(a"),
        ],
    },
    Known {
        name: "modelul mic al vectorilor oficiali (greutati la intamplare)",
        file: "mic_q8_0.kgr",
        sha256: "b08f4c2976b95d9e1cc3058766b41e13d1ab1a8466b5eb06fa59ff665dd692a0",
        controls: [
            control(0, &[4978, 3604, 4649, 13843, 3604], "aționale bunny ep rule bunny"),
            control(1, &[3604, 3604, 3604, 13843, 3604], " bunny bunny bunny rule bunny"),
            control(2, &[8117, 8117, 3604, 3604, 3604], " atac atac bunny bunny bunny"),
        ],
    },
];

/// How the `sursa` of a model trained by the OS starts (kernel/src/shell/antrenare_model513.rs and antrenare_kronos.rs).
const OS_TRAINED: &str = "antrenat in OS";

fn known_by_file(path: &str) -> Option<&'static Known> {
    let base = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    KNOWN.iter().find(|k| k.file == base)
}

fn known_by_sum(sum: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.sha256 == sum)
}

/// P6-38 (C-46), P6-60 (C-82): the model in `dir` (default /usb/kronos): kronos_513_q8_0.kgr, else
/// kronos_477_q8_0.kgr, else kronos_459_q8_0.kgr (the fallbacks Kronos keeps), else the first *.kgr; with a line
/// saying which and why.
fn default_model(dir: &str) -> Option<(String, String)> {
    let mut buf = [0u8; 4096];
    let n = cyber_user::list(dir, &mut buf);
    if n <= 0 {
        return None;
    }
    let names: Vec<&str> = core::str::from_utf8(&buf[..n as usize])
        .ok()?
        .split(['\n', '\0'])
        .filter(|l| l.to_ascii_lowercase().ends_with(".kgr"))
        .collect();
    let has = |f: &str| names.iter().find(|l| l.to_ascii_lowercase() == f).copied();
    let (name, why) = if let Some(l) = has(KNOWN[0].file) {
        (l, String::from("#513, modelul Kronos pentru OS"))
    } else if let Some(l) = has(KNOWN[1].file) {
        (l, alloc::format!("#477, rezerva: {} lipseste", KNOWN[0].file))
    } else if let Some(l) = has(KNOWN[2].file) {
        (l, alloc::format!("#459, rezerva: nici {}, nici {}", KNOWN[0].file, KNOWN[1].file))
    } else {
        let l = *names.first()?;
        (l, alloc::format!("primul .kgr; niciunul din {}, {}, {}", KNOWN[0].file, KNOWN[1].file, KNOWN[2].file))
    };
    Some((alloc::format!("{}/{}", dir.trim_end_matches('/'), name), why))
}

/// The names in a folder, as `list` gives them ('/' after folders); empty if it can not be read.
fn list_names(dir: &str) -> Vec<String> {
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = cyber_user::list(dir, &mut buf);
    if n <= 0 {
        return Vec::new();
    }
    String::from_utf8_lossy(&buf[..n as usize]).split(['\n', '\0']).filter(|l| !l.is_empty()).map(String::from).collect()
}

/// Where the OS keeps the models it trains: one folder per training (e.g. `punct-513/`).
const TRAINED_DIR: &str = "/disk/antrenare";

/// The models the window's list offers (whole paths): every `.kgr` in the folder in use, in `/disk/kronos`, in
/// `/usb/kronos` and in each folder under `TRAINED_DIR`, in that order, each file once. Only the list: which model is
/// taken when nothing is chosen stays with `default_model`.
fn model_list(dir: &str) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    for d in [dir, "/disk/kronos", "/usb/kronos"] {
        let d = d.trim_end_matches('/');
        if !dirs.iter().any(|x| x == d) {
            dirs.push(d.into());
        }
    }
    for sub in list_names(TRAINED_DIR) {
        if let Some(name) = sub.strip_suffix('/') {
            dirs.push(alloc::format!("{}/{}", TRAINED_DIR, name));
        }
    }
    let mut models = Vec::new();
    for d in &dirs {
        for name in list_names(d) {
            if name.to_ascii_lowercase().ends_with(".kgr") {
                models.push(alloc::format!("{}/{}", d, name));
            }
        }
    }
    models
}

/// The file name of a model without its folders.
fn model_file(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The history of a model chosen from the list: `<dir>/conversatie-<model file without .kgr>.txt`, so the exchanges of
/// one model are not shown, or put in the prompt, as another's (C215-9).
fn model_history(dir: &str, model: &str) -> String {
    let file = model_file(model);
    let stem = if file.to_ascii_lowercase().ends_with(".kgr") { &file[..file.len() - 4] } else { file };
    alloc::format!("{}/conversatie-{}.txt", dir.trim_end_matches('/'), stem)
}

/// `--control`: the 3 control texts with the key/value cache, greedy, against the published tokens. Also the smallest
/// gap between the first and the second logit on the greedy steps (Kronos publishes it: below ~0.015 a tiny numeric
/// difference could change a token).
fn run_controls(m: &mut Model, tok: &Tokenizer, k: &Known) -> Result<bool, String> {
    let mut all_ok = true;
    for (n, c) in k.controls.iter().enumerate() {
        let ids = tok.encode(c.text);
        let enc_ok = ids == c.ids;
        m.reset();
        let mut logits = m.forward(c.ids, false)?;
        let (mut got, mut gap) = (Vec::new(), f32::INFINITY);
        for i in 0..c.greedy.len() {
            let next = kgr::argmax(&logits);
            let second = logits.iter().enumerate().filter(|&(j, _)| j as u32 != next).map(|(_, &v)| v).fold(f32::NEG_INFINITY, f32::max);
            gap = gap.min(logits[next as usize] - second);
            got.push(next);
            if i + 1 < c.greedy.len() {
                logits = m.forward(&[next], false)?;
            }
        }
        let text = tok.decode(&got);
        let ok = enc_ok && got == c.greedy && text == c.greedy_text;
        all_ok &= ok;
        println!(
            "kronos: control {} `{}`: simboluri {:?} {}; greedy {:?} {}, textul `{}`; marja minima {:.3}",
            n + 1,
            c.text,
            ids,
            if enc_ok { "= asteptat" } else { "DIFERIT" },
            got,
            if got == c.greedy { "= asteptat" } else { "DIFERIT" },
            text.replace('\n', "\\n"),
            gap
        );
        if !ok {
            println!("kronos: asteptat {:?} {:?} `{}`", c.ids, c.greedy, c.greedy_text.replace('\n', "\\n"));
        }
    }
    Ok(all_ok)
}

struct Opts {
    model: Option<String>,
    /// `--test-fire N` (P6-43): only the thread pool's self-test, with up to N parts.
    pool_test: Option<usize>,
    /// P6-685: `--test-taiere`, the sentence cut checked on fixed texts (no model).
    cut_test: bool,
    days_test: Option<String>,
    /// P6-712: `--test-pauza-simbol MS`, the window waits MS ms after each symbol (QEMU test only: with KVM a 12-symbol
    /// answer of the tiny model is over before the test can see the window while Kronos writes).
    test_pause_ms: u64,
    /// `--dosar` (P6-38): where the default model is looked for.
    dir: Option<String>,
    /// `--control` (P6-38): the control texts of the known model.
    control: bool,
    reference: Option<String>,
    ids: Vec<u32>,
    n: usize,
    /// `--n` was written on the command line (the window's answer has its own default, `ANSWER_N`).
    n_given: bool,
    threads: Option<usize>,
    /// `--fire-proiectie <n>` (P6-39): threads of the projection while generating (wins over the tuning file).
    proj_threads: Option<usize>,
    /// `--bucati <n>` (P6-45, C-59): pieces per thread in every split (wins over the tuning file; 1 = fixed ranges).
    pieces: Option<usize>,
    /// `--bloc` (P6-45 step 4, C-59): a generated token as one block (wins over the tuning file).
    block: bool,
    /// `--echipe <n>` (P6-45 step 3, C-59): threads per team, the wait in two steps (wins over the tuning file).
    team: Option<usize>,
    scalar: bool,
    sum: Option<String>,
    tuning: Option<String>,
    words: Vec<String>,
    encode_only: bool,
    profile: bool,
    /// `--fara-cedari` (P6-47, C-67): waiting threads never give their processor away (only if threads <= processors).
    no_yield: bool,
    /// `--fara-ecran` (P6-36): the generated text is written only at the end (nothing on the screen while generating).
    no_screen: bool,
    /// Repetition penalty (> 1), None = off.
    penalty: Option<f32>,
    /// (vectori.json, fel)
    vectors: Option<(String, String)>,
    /// `--intreaba`: the words are a question; answer one line, keep the history.
    ask: bool,
    /// `--conversatie` (P6-65): several questions typed at the keyboard, the model loaded once.
    chat: bool,
    /// `--fereastra` (coada #42): the conversation in a window on the desktop.
    window: bool,
    /// `--istoric <cale>`: the conversation file (default `<dosar>/conversatie.txt`).
    history: Option<String>,
    /// `--fereastra=<model>`: the window with a model chosen from the window's list (its own history).
    picked: bool,
    /// `--fereastra-modele` (P6-678, the menu's "Modele Kronos"): the window opens with the list of models on the screen.
    list_first: bool,
    /// `--scoate`: write the conversation to a text file for people and leave (no model).
    export: bool,
    /// `--gpu` / `--gpu-sim` (P6-62 step 3): Some(false) = the board, Some(true) = the simulated board.
    gpu: Option<bool>,
    /// `--verificare-nucleu` (P6-99): with `--gpu`, the check between tokens by the kernel's reference engine (as up to
    /// os-313) instead of the check after the board by this program's fast engine.
    kernel_check: bool,
    /// `--strica-verificarea <pozitie>` (P6-99, with `--gpu-sim` only): this program's logits at that position are spoiled on
    /// purpose (+1 on the largest one), so the check after the board must refuse it (the test of the refusal).
    spoil: Option<usize>,
    /// `--examen <fisier>` (P6-148, C-158 p.10 / C-161 p.5): Kronos's bpb exam on this text file, on the CPU.
    /// P6-432 b: repeated, one file each time; with several files also the group's bpb = the sum of the bits / the sum of
    /// the bytes (Kronos's `bpb_romana_curat` over its three clean validations, `unelte/examen_validari_ws.py`).
    exam: Vec<String>,
    /// `--caractere <n>`: how many characters of the exam text (Kronos's default: 100 000).
    exam_chars: usize,
    /// `--examen-verifica`: the first window also with the cache, one position at a time (the same bits expected).
    exam_check: bool,
    /// P6-450 (C-198 step 1.5): `--examen-bpb <fisier>` = Kronos's `examen_bpb` (`module/examen_bpb.py`): the first
    /// `--caractere` characters of the text as they are (no cut at a whole text), its own note.
    exam_bpb: Option<String>,
    /// P6-450: `--martor <nume>=<fisier>` = one of Kronos's witnesses (`unelte/martori_date.py`: cod, numere, fabule,
    /// europarl): the piece cut as `inceput_de_text`, its own note (bits / bytes of the piece).
    witness: Vec<(String, String)>,
    /// P6-450: `--note-kronos <dosar>` = all of Kronos's notes at once, from the fixed places under `<dosar>`
    /// (`NOTE_FILES`): the Romanian group, `examen_bpb`, cod, numere, fabule.
    notes_dir: Option<String>,
    /// `--note-ec1 <dosar>` = the conversation exam EC-1 (`src/ec1.rs`); `--iesire <cale>` = where its report goes
    /// (default: next to the exam's manifest). With `--examen-verifica` every token starts from an empty cache.
    ec1_dir: Option<String>,
    ec1_report: Option<String>,
    /// P6-TUF-65: `--rezuma <cale>` (in the terminal) or `--rezuma=<cale>` (one argument: the window, as the editor and
    /// the PDF reader start it): the summary of a document.
    summarize: Option<String>,
}

impl Opts {
    /// Any of the exams (the Romanian group, `examen_bpb`, a witness).
    fn has_exam(&self) -> bool {
        !self.exam.is_empty() || self.exam_bpb.is_some() || !self.witness.is_empty()
    }
}

/// P6-450 (C-198 step 1.5): where `--note-kronos <dosar>` looks for every text of Kronos's notes, relative to `<dosar>`
/// (on the stick: `E:\antrenare\...`, i.e. `/usb/antrenare/...`). The three Romanian texts are where the centre put
/// them on 13 Dec (`validare/1..3/validare_curata.txt` = wikipedia_ro, fineweb2_ro, wikisource_ro: the order of Kronos's
/// group `romana_curat`); the others are the files of `module/examen_bpb.py` (date/tinystories_r2/validare.txt) and
/// `unelte/martori_date.py` (cod_stack and fabule_ro validations, the numbers text of seed 1 already cut).
const NOTE_FILES: &[(&str, &str)] = &[
    ("romana", "validare/1/validare_curata.txt"),
    ("romana", "validare/2/validare_curata.txt"),
    ("romana", "validare/3/validare_curata.txt"),
    ("examen_bpb", "examen_bpb/validare.txt"),
    ("cod", "martori/cod/validare.txt"),
    ("numere", "martori/numere/validare.txt"),
    ("fabule", "martori/fabule/validare.txt"),
];

fn parse_args() -> Result<Opts, String> {
    let mut o = Opts {
        model: None,
        pool_test: None,
        cut_test: false,
        days_test: None,
        test_pause_ms: 0,
        dir: None,
        control: false,
        reference: None,
        ids: Vec::new(),
        n: 32,
        n_given: false,
        threads: None,
        proj_threads: None,
        pieces: None,
        block: false,
        team: None,
        scalar: false,
        sum: None,
        tuning: None,
        words: Vec::new(),
        encode_only: false,
        profile: false,
        no_yield: false,
        no_screen: false,
        penalty: None,
        vectors: None,
        ask: false,
        chat: false,
        window: false,
        history: None,
        picked: false,
        list_first: false,
        export: false,
        gpu: None,
        kernel_check: false,
        spoil: None,
        exam: Vec::new(),
        exam_chars: 100_000,
        exam_check: false,
        exam_bpb: None,
        witness: Vec::new(),
        notes_dir: None,
        ec1_dir: None,
        ec1_report: None,
        summarize: None,
    };
    let mut args = cyber_user::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = || args.next().ok_or_else(|| alloc::format!("{} cere o valoare", a));
        match a {
            "--model" => o.model = Some(val()?.into()),
            "--dosar" => o.dir = Some(val()?.into()),
            "--control" => o.control = true,
            "--verifica" => {
                o.model = Some(val()?.into());
                o.reference = Some(val()?.into());
            }
            "--simboluri" => {
                for s in val()?.split(',').filter(|s| !s.is_empty()) {
                    o.ids.push(s.trim().parse().map_err(|_| alloc::format!("simbol gresit: `{}`", s))?);
                }
            }
            "--n" => {
                o.n = val()?.parse().map_err(|_| String::from("--n cere un numar"))?;
                o.n_given = true;
            }
            "--bucati" => o.pieces = Some(val()?.parse().map_err(|_| String::from("--bucati cere un numar"))?),
            "--fire-proiectie" => o.proj_threads = Some(val()?.parse().map_err(|_| String::from("--fire-proiectie cere un numar"))?),
            "--fire" => o.threads = Some(val()?.parse().map_err(|_| String::from("--fire cere un numar"))?),
            "--fara-vector" => o.scalar = true,
            "--bloc" => o.block = true,
            "--echipe" => o.team = Some(val()?.parse().map_err(|_| String::from("--echipe cere un numar"))?),
            "--test-taiere" => o.cut_test = true,
            "--test-zile" => o.days_test = Some(val()?.into()),
            // RO75-3 (hub e25-revizie-os T75): at most 2000 ms, so a wrong value cannot keep each symbol (and Esc) waiting minutes.
            "--test-pauza-simbol" => o.test_pause_ms = val()?.parse::<u64>().map_err(|_| String::from("--test-pauza-simbol cere un numar"))?.min(TEST_PAUSE_MAX_MS),
            "--test-fire" => o.pool_test = Some(val()?.parse().map_err(|_| String::from("--test-fire cere un numar"))?),
            "--suma" => o.sum = Some(val()?.into()),
            "--reglaj" => o.tuning = Some(val()?.into()),
            "--codeaza" => o.encode_only = true,
            "--profil" => o.profile = true,
            "--fara-cedari" => o.no_yield = true,
            "--fara-ecran" => o.no_screen = true,
            "--intreaba" => o.ask = true,
            "--conversatie" => o.chat = true,
            "--fereastra" => o.window = true,
            "--fereastra-modele" => {
                o.window = true;
                o.list_first = true;
            }
            "--gpu" => o.gpu = Some(false),
            "--gpu-sim" => o.gpu = Some(true),
            "--verificare-nucleu" => o.kernel_check = true,
            "--strica-verificarea" => o.spoil = Some(val()?.parse().map_err(|_| String::from("--strica-verificarea cere o pozitie"))?),
            "--istoric" => o.history = Some(val()?.into()),
            "--scoate" => o.export = true,
            "--examen" => o.exam.push(val()?.into()),
            "--caractere" => {
                o.exam_chars = val()?.parse().map_err(|_| String::from("--caractere cere un numar"))?;
                if o.exam_chars < 100 {
                    return Err("--caractere cere cel putin 100 (ca examenul Kronos)".into());
                }
            }
            "--examen-verifica" => o.exam_check = true,
            "--examen-bpb" => o.exam_bpb = Some(val()?.into()),
            "--martor" => {
                let v = val()?;
                match v.split_once('=') {
                    Some((n, f)) if !n.is_empty() && !f.is_empty() => o.witness.push((n.into(), f.into())),
                    _ => return Err(alloc::format!("--martor cere <nume>=<fisier> (de ex. cod=/usb/antrenare/martori/cod/validare.txt), nu `{}`", v)),
                }
            }
            "--note-kronos" => o.notes_dir = Some(val()?.into()),
            "--note-ec1" => o.ec1_dir = Some(val()?.into()),
            "--iesire" => o.ec1_report = Some(val()?.into()),
            "--rezuma" => o.summarize = Some(val()?.into()),
            _ if a.starts_with("--fereastra=") => {
                o.model = Some(a["--fereastra=".len()..].into());
                o.window = true;
                o.picked = true;
            }
            _ if a.starts_with("--rezuma=") => {
                o.summarize = Some(a["--rezuma=".len()..].into());
                o.window = true;
            }
            "--repetitie" => {
                let p: f32 = val()?.parse().map_err(|_| String::from("--repetitie cere un numar (de ex. 1.3)"))?;
                if !(p >= 1.0 && p <= 10.0) {
                    return Err("--repetitie cere un numar intre 1 si 10".into());
                }
                o.penalty = (p > 1.0).then_some(p);
            }
            "--vectori" => {
                let j = val()?;
                o.vectors = Some((j.into(), val()?.into()));
            }
            // P6-TUF-72 (coada #71): `kronos intreaba "<intrebare>"`, the assistant in the terminal (= `--intreaba`).
            "intreaba" if o.words.is_empty() && !o.ask => o.ask = true,
            _ if a.starts_with("--") => return Err(alloc::format!("argument necunoscut `{}`", a)),
            _ => o.words.push(a.into()),
        }
    }
    if let Some(d) = o.notes_dir.clone() {
        if !o.exam.is_empty() || o.exam_bpb.is_some() || !o.witness.is_empty() {
            return Err("--note-kronos ia toate textele din dosar: fara --examen, --examen-bpb sau --martor".into());
        }
        let d = d.trim_end_matches('/');
        for (kind, rel) in NOTE_FILES {
            let path = alloc::format!("{}/{}", d, rel);
            match *kind {
                "romana" => o.exam.push(path),
                "examen_bpb" => o.exam_bpb = Some(path),
                name => o.witness.push((name.into(), path)),
            }
        }
    }
    if o.ec1_report.is_some() && o.ec1_dir.is_none() {
        return Err("--iesire merge doar cu --note-ec1".into());
    }
    if o.ec1_dir.is_some() && (o.has_exam() || o.chat || o.window || o.gpu.is_some() || o.ask || o.summarize.is_some() || !o.words.is_empty()) {
        return Err("--note-ec1 merge singura: fara alte examene, --conversatie, --gpu, --intreaba, --rezuma sau text".into());
    }
    if o.spoil.is_some() && (o.gpu != Some(true) || o.kernel_check) {
        return Err("--strica-verificarea merge doar cu --gpu-sim (verificarea dupa placa, fara --verificare-nucleu)".into());
    }
    if o.summarize.is_some() && (o.chat || o.gpu.is_some() || o.ask || !o.words.is_empty() || o.has_exam()) {
        return Err("--rezuma merge singura: fara --conversatie, --gpu, --intreaba, --examen sau text".into());
    }
    if o.window && (o.chat || o.gpu.is_some() || o.ask || !o.words.is_empty()) {
        return Err("--fereastra merge singura: fara --conversatie, --gpu, --intreaba sau text".into());
    }
    if o.export && (o.window || o.chat || o.gpu.is_some() || o.ask || o.summarize.is_some() || o.has_exam() || o.ec1_dir.is_some() || !o.words.is_empty()) {
        return Err("--scoate merge singura (cel mult cu --istoric sau --dosar): doar scrie conversatia intr-un fisier".into());
    }
    if o.chat && (o.gpu.is_some() || o.ask || !o.words.is_empty()) {
        return Err("--conversatie merge singura: fara --gpu, --intreaba sau text (intrebarile le scrii la tastatura)".into());
    }
    Ok(o)
}

/// Reference file "KREF" (tools/kgr-mini.py): checks logits and the greedy continuation of every sequence.
fn verify(m: &mut Model, path: &str) -> Result<bool, String> {
    let b = read_all(path)?;
    let u = |at: usize| -> Result<u32, String> {
        b.get(at..at + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).ok_or_else(|| "referinta trunchiata".into())
    };
    if b.get(..4) != Some(b"KREF") || u(4)? != 1 {
        return Err("referinta: nu e un fisier KREF versiunea 1".into());
    }
    let (vocab, nseq) = (u(8)? as usize, u(12)? as usize);
    if vocab != m.cfg.vocab {
        return Err(alloc::format!("referinta are vocabularul {}, modelul {}", vocab, m.cfg.vocab));
    }
    let mut at = 16;
    let (mut worst, mut bad, mut total, mut ok) = (0.0f32, 0usize, 0usize, true);
    for s in 0..nseq {
        let (len, ngen) = (u(at)? as usize, u(at + 4)? as usize);
        at += 8;
        let ids: Vec<u32> = (0..len).map(|i| u(at + 4 * i)).collect::<Result<_, _>>()?;
        at += 4 * len;
        // Z7-4 (team 25's OS review): the reference logits are read from the file where they are and compared a few
        // rows at a time (`forward_rows`), so neither copy of a sequence's [len, vocab] logits is held in the 32 MiB.
        let refl = at;
        u(refl + 4 * (len * vocab).max(1) - 4)?;
        at += 4 * len * vocab;
        let want: Vec<u32> = (0..ngen).map(|i| u(at + 4 * i)).collect::<Result<_, _>>()?;
        at += 4 * ngen;
        m.reset();
        let mut last = Vec::new();
        m.forward_rows(&ids, &mut |p, rows| {
            for (k, g) in rows.iter().enumerate() {
                let i = p * vocab + k;
                let r = f32::from_bits(u32::from_le_bytes(b[refl + 4 * i..refl + 4 * i + 4].try_into().unwrap()));
                let d = (g - r).abs();
                worst = worst.max(d / (1.0 + r.abs()));
                if !(d <= TOL * (1.0 + r.abs())) {
                    bad += 1;
                }
            }
            if p * vocab + rows.len() == len * vocab {
                last = rows[rows.len() - vocab..].to_vec();
            }
        })?;
        total += len * vocab;
        // Greedy continuation with the key/value cache: one new position per step.
        let mut next = kgr::argmax(&last);
        let mut mine = Vec::new();
        for _ in 0..ngen {
            mine.push(next);
            if mine.len() == ngen {
                break;
            }
            let l = m.forward(&[next], false)?;
            next = kgr::argmax(&l);
        }
        let same = mine == want;
        ok &= same;
        println!(
            "kronos: secventa {}: {} simboluri, continuarea greedy {:?} {}",
            s + 1,
            len,
            mine,
            if same { "= referinta" } else { "DIFERITA de referinta" }
        );
        if !same {
            println!("kronos: referinta: {:?}", want);
        }
    }
    println!(
        "kronos: logit-uri: {} din {} in afara tolerantei {:e}*(1+|ref|), abaterea maxima {:e}*(1+|ref|)",
        bad, total, TOL, worst
    );
    Ok(ok && bad == 0)
}

/// The words of the text joined with one space, without surrounding quotes.
fn text_of(words: &[String]) -> String {
    let t = words.join(" ");
    match t.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        Some(inner) => inner.into(),
        None => t,
    }
}

/// Declared tolerance of the official vectors (hub `integrare/kronos/README.md`): absolute, on the logits of the
/// last position; F32 1e-4, Q8_0 1e-3 (against the Q8_0 vectors).
fn vectors_tolerance(kind: &str) -> f32 {
    if kind == "q8_0" { 1e-3 } else { 1e-4 }
}

/// One text of the official vectors.
#[derive(Default)]
struct Entry {
    text: String,
    ids: Vec<u32>,
    argmax: Vec<u32>,
    greedy: Vec<u32>,
    greedy_text: String,
    logits: Vec<f32>,
}

fn id_list(sc: &mut Scan) -> jscan::R<Vec<u32>> {
    let mut v = Vec::new();
    sc.array(|sc| {
        let n = sc.int()?;
        v.push(u32::try_from(n).map_err(|_| String::from("simbol gresit"))?);
        Ok(())
    })?;
    Ok(v)
}

/// Reads vectori.json (only the texts of `kind`); returns them with the model path (the file named in
/// `fisiere.<fel>.nume`, next to the JSON) and the SHA-256 it must have.
fn load_vectors(json_path: &str, kind: &str) -> Result<(Vec<Entry>, String, String), String> {
    let b = read_all(json_path)?;
    let text = core::str::from_utf8(b).map_err(|_| alloc::format!("{}: nu e UTF-8", json_path))?;
    let (mut name, mut sum, mut entries) = (None, None, None);
    let mut sc = Scan::new(text);
    sc.object(|sc, key| match key {
        "fisiere" => sc.object(|sc, k| {
            if k != kind {
                return sc.skip();
            }
            sc.object(|sc, f| match f {
                "nume" => sc.string().map(|v| name = Some(v)),
                "sha256" => sc.string().map(|v| sum = Some(v)),
                _ => sc.skip(),
            })
        }),
        k if k == kind => {
            let mut list = Vec::new();
            sc.array(|sc| {
                let mut e = Entry::default();
                sc.object(|sc, f| {
                    match f {
                        "text" => e.text = sc.string()?,
                        "simboluri" => e.ids = id_list(sc)?,
                        "argmax_pe_pozitii" => e.argmax = id_list(sc)?,
                        "greedy_5" => e.greedy = id_list(sc)?,
                        "greedy_5_text" => e.greedy_text = sc.string()?,
                        "logits_ultima_pozitie" => {
                            e.logits.reserve(16384);
                            sc.array(|sc| sc.float().map(|x| e.logits.push(x)))?
                        }
                        _ => sc.skip()?,
                    }
                    Ok(())
                })?;
                list.push(e);
                Ok(())
            })?;
            entries = Some(list);
            Ok(())
        }
        _ => sc.skip(),
    })
    .and_then(|_| sc.end())
    .map_err(|e| alloc::format!("{}: {}", json_path, e))?;
    let name = name.ok_or_else(|| alloc::format!("vectorii nu au fisierul `{}`", kind))?;
    let sum = sum.ok_or("vectorii: lipseste `sha256`")?;
    let entries = entries.ok_or_else(|| alloc::format!("vectorii nu au textele `{}`", kind))?;
    let dir = json_path.rfind('/').map(|i| &json_path[..i]).unwrap_or(".");
    let base = name.rsplit('/').next().unwrap_or(&name);
    Ok((entries, alloc::format!("{}/{}", dir, base), sum))
}

/// The official vectors of one kind: per text, the tokenizer both ways, argmax on every position, the logits of the
/// last position within the tolerance, the greedy tokens with and without the key/value cache, and their text.
fn verify_vectors(m: &mut Model, tok: &Tokenizer, list: &[Entry], kind: &str) -> Result<bool, String> {
    let tol = vectors_tolerance(kind);
    let vocab = m.cfg.vocab;
    let mut all_ok = true;
    for (n, e) in list.iter().enumerate() {
        let text = e.text.as_str();
        if e.logits.len() != vocab || e.ids.is_empty() {
            return Err(alloc::format!("vectorii au {} logit-uri, modelul are vocabularul {}", e.logits.len(), vocab));
        }
        let ids = tok.encode(text);
        let enc_ok = ids == e.ids;
        let dec_ok = tok.decode(&e.ids) == text;
        // Every position at once, without the cache.
        m.reset();
        // Z7-4: a few rows at a time (`forward_rows`): the argmax of each row and the last row are all that is kept.
        let t = e.ids.len();
        let (mut argmax, mut last) = (Vec::with_capacity(t), Vec::new());
        m.forward_rows(&e.ids, &mut |_, rows| {
            argmax.extend(rows.chunks(vocab).map(kgr::argmax));
            last = rows[rows.len() - vocab..].to_vec();
        })?;
        let arg_ok = argmax == e.argmax;
        let last = &last[..];
        let worst = last.iter().zip(&e.logits).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        let log_ok = worst <= tol;
        // Greedy with the cache: one new position per step.
        let mut cached = Vec::new();
        let mut next = kgr::argmax(last);
        for k in 0..e.greedy.len() {
            cached.push(next);
            if k + 1 < e.greedy.len() {
                next = kgr::argmax(&m.forward(&[next], false)?);
            }
        }
        // Greedy without the cache: the whole sequence again at every step.
        let mut seq = e.ids.clone();
        for _ in 0..e.greedy.len() {
            m.reset();
            let l = m.forward(&seq, false)?;
            seq.push(kgr::argmax(&l));
        }
        let uncached = &seq[t..];
        let greedy_ok = cached == e.greedy && uncached == e.greedy.as_slice();
        let gen_text = tok.decode(&cached);
        let text_ok = gen_text == e.greedy_text;
        let ok = enc_ok && dec_ok && arg_ok && log_ok && greedy_ok && text_ok;
        all_ok &= ok;
        let yes = |b: bool| if b { "= referinta" } else { "DIFERIT" };
        println!(
            "kronos: vectori {} text {} `{}`: simboluri {:?} {}, decodare {}; argmax pe {} pozitii {}; logit-uri abatere maxima {:e} (toleranta {:e}) {}",
            kind,
            n + 1,
            text,
            ids,
            yes(enc_ok),
            yes(dec_ok),
            t,
            yes(arg_ok),
            worst,
            tol,
            if log_ok { "OK" } else { "PESTE TOLERANTA" }
        );
        println!(
            "kronos: vectori {} text {}: greedy {:?} {} (cu si fara cache), textul `{}` {}",
            kind,
            n + 1,
            cached,
            yes(greedy_ok),
            gen_text.replace('\n', "\\n"),
            yes(text_ok)
        );
        if !enc_ok {
            println!("kronos: referinta simboluri: {:?}", e.ids);
        }
        if !arg_ok {
            println!("kronos: argmax {:?}, referinta {:?}", argmax, e.argmax);
        }
        if !greedy_ok {
            println!("kronos: greedy cu cache {:?}, fara cache {:?}, referinta {:?}", cached, uncached, e.greedy);
        }
        if !text_ok {
            println!("kronos: referinta text `{}`", e.greedy_text.replace('\n', "\\n"));
        }
    }
    Ok(all_ok)
}

/// Defaults, then the tuning file (if any), then `--fire` / `--fara-vector`.
fn tuning(o: &Opts) -> kgr::Tuning {
    let mut t = kgr::Tuning::default_for(cyber_user::cpus().max(1) as usize);
    let cpu = kgr::processor_name();
    let path = o.tuning.clone().unwrap_or_else(|| alloc::format!("/usb/kronos/reglaj-{}.txt", cpu));
    match read_all(&path).ok().and_then(|b| core::str::from_utf8(b).ok()) {
        Some(text) => {
            let (got, notes) = kgr::Tuning::parse(text, t, &cpu);
            for n in notes {
                println!("kronos: reglaj: {}", n);
            }
            println!("kronos: reglaj din {}: {}", path, got.describe());
            t = got;
        }
        None if o.tuning.is_some() => println!("kronos: reglaj: nu pot citi {}; valorile implicite", path),
        None => println!("kronos: reglaj: niciun fisier pentru `{}` (kronos-calcul --cauta il scrie); valorile implicite", cpu),
    }
    if let Some(n) = o.proj_threads {
        t.proj_threads = n.clamp(1, kgr::MAX_THREADS);
    }
    if let Some(n) = o.pieces {
        t.pieces = n.min(64);
    }
    kgr::set_pieces(t.pieces);
    if o.block {
        t.block = true;
    }
    if let Some(n) = o.team {
        t.team = n.min(kgr::MAX_THREADS);
    }
    kgr::set_team(t.team);
    if let Some(n) = o.threads {
        t.threads = n.clamp(1, kgr::MAX_THREADS);
    }
    if o.scalar {
        t.simd = false;
    }
    // P6-47 (C-67): only when every thread has its processor (otherwise a spinning thread could keep the one it waits
    // for from running until the timer takes the processor away).
    let cpus = cyber_user::cpus().max(1) as usize;
    if o.no_yield && t.threads > cpus {
        println!("kronos: --fara-cedari refuzat: {} fire pe {} procesoare (firele care asteapta trebuie sa cedeze)", t.threads, cpus);
    }
    kgr::set_no_yield(o.no_yield && t.threads <= cpus);
    t
}

/// Repetition penalty (as in the CTRL paper's rule): for every distinct token already in the text, a positive logit is
/// divided by `p` and a negative one multiplied by it.
fn penalize(logits: &mut [f32], seen: &[u32], p: f32) {
    let mut done = Vec::with_capacity(seen.len());
    for &id in seen {
        if done.contains(&id) {
            continue;
        }
        done.push(id);
        if let Some(l) = logits.get_mut(id as usize) {
            *l = if *l > 0.0 { *l / p } else { *l * p };
        }
    }
}

/// P6-47: short names of the block's stages in `--profil` (index = `prof` kind).
const PROFILE_SHORT: [&str; kgr::prof::N] = ["qkv", "proiectie", "fc 4E", "iesire MLP", "cap", "atentie", "restul", "asteptare"];

/// What the board made (P6-66): its tokens (cut at the end-of-text token) and its speed line from the kernel, if any.
struct GpuDone {
    tokens: Vec<u32>,
    /// Tokens per second ×100 on the board's clock (driver pauses included), from the kernel's `generare (...)` line.
    per_s_x100: Option<u64>,
    sim: bool,
}

/// `12.34 simboluri/s` → 1234 (the first such number after `simboluri noi; `).
fn speed_of(line: &str) -> Option<u64> {
    let rest = line.split("simboluri noi; ").nth(1)?;
    let num = rest.split(" simboluri/s").next()?;
    let (a, b) = num.split_once('.').unwrap_or((num, "0"));
    Some(a.trim().parse::<u64>().ok()? * 100 + b.trim().get(..2).unwrap_or(b.trim()).parse::<u64>().ok()?)
}

/// P6-62 step 3: `--gpu`. `Some(..)` = done on the board (P6-66: the same text then runs on the processor, for the
/// speed comparison in the same report); `None` = continue on the processor (the note says why).
fn on_gpu(o: &Opts, m: &mut Model, path: &str, n: usize, sim: bool, tok: Option<&Tokenizer>) -> Option<GpuDone> {
    let back = |why: &str| {
        println!("kronos: --gpu: {} -> continui pe procesor", why);
        None
    };
    if o.penalty.is_some() || o.ask {
        return back("pe placa doar alegerea greedy simpla (fara --repetitie si --intreaba)");
    }
    if n == 0 {
        return back("nimic de generat");
    }
    let ids: Vec<String> = o.ids.iter().map(|x| alloc::format!("{}", x)).collect();
    let os_check = !o.kernel_check;
    let req = alloc::format!(
        "{}\n{}\n{}\n{}\n{}",
        if sim { "sim" } else { "placa" },
        path,
        n,
        ids.join(","),
        if os_check { "verificare os\n" } else { "" }
    );
    println!("kronos: --gpu{}: lantul ferestrei porneste, apoi {} simboluri pe placa (pot trece cateva minute)", if sim { " (SIMULARE)" } else { "" }, n);
    if os_check {
        println!("kronos: --gpu: verificarea dupa placa: fiecare pozitie judecata in nucleu fata de motorul rapid al acestui program ({})", m.tune.describe());
    }
    // P6-311 (os-551): 64 KiB no longer held the whole chain text of a long `--antrenare-513` row (lines that did not
    // fit were dropped by the kernel: the verdicts at the end — S141 / Q3, the bench — never reached the report).
    let mut buf = alloc::vec![0u8; 1024 * 1024];
    let t0 = now_ms();
    let mut got = cyber_user::gpu_kronos(&req, &mut buf);
    // P6-99 (C-148 point 2): the check after the board: the kernel asks for this engine's logits, one position at a time
    // (in order, the board's own tokens), and judges them with the same rule as before (`kronos_model::judge`).
    let mut seen: Vec<u32> = Vec::new();
    let (mut asked, mut check_ms) = (0usize, 0u64);
    while got > 0 && buf.starts_with(b"verifica ") {
        let line = String::from_utf8_lossy(&buf[..got as usize]).into_owned();
        let mut w = line.trim().split(' ').skip(1).map(|x| x.parse::<usize>().ok());
        let (Some(Some(token)), Some(Some(pos))) = (w.next(), w.next()) else {
            return back(&alloc::format!("intrebare de neinteles de la nucleu: {}", line.trim()));
        };
        let c0 = now_ms();
        let mut logits = check_logits(m, &mut seen, token, pos).unwrap_or_else(|e| {
            println!("kronos: --gpu: verificarea dupa placa: pozitia {}: {}", pos, e);
            Vec::new()
        });
        if o.spoil == Some(pos) {
            if let Some(top) = (!logits.is_empty()).then(|| kgr::argmax(&logits) as usize) {
                logits[top] += 1.0;
                println!("kronos: --strica-verificarea: logit-ul {} al pozitiei {} stricat intentionat (+1)", top, pos);
            }
        }
        check_ms += now_ms() - c0;
        asked += 1;
        got = cyber_user::gpu_kronos_logits(pos, &logits, &mut buf);
    }
    let ms = now_ms() - t0;
    m.reset();
    if got < 0 {
        return back(&alloc::format!("apelul a fost refuzat (cod {})", got));
    }
    if asked > 0 {
        println!("kronos: --gpu: verificarea dupa placa: {} pozitii calculate de motorul rapid in {} ms", asked, check_ms);
    }
    let text = String::from_utf8_lossy(&buf[..got as usize]).into_owned();
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    // The chain's last lines (its result) say where it stopped.
    let rest: Vec<&str> = lines.collect();
    // P6-98: also the board's performance state read at the end of the chain (`ks: …`, C-148 point 3).
    // P6-300 (centre 1 dec 13:27): also the early dashboard's reads and the thermal watch (`kw …`: the temperature and
    // the power at the start of each row, the summary with the stop), which never reached the cycle's report.
    // P6-506: in blocks of whole lines (a long #513 run has 5 000 of them): the console moves the screen once per block,
    // not once or more per line; the report and the serial port get the same text.
    const BLOCK: usize = 32 * 1024;
    let mut block = String::with_capacity(BLOCK + 1024);
    for l in rest.iter().filter(|l| l.contains("kronos --gpu") || l.contains("rezultat lant") || l.contains(": ks: ") || l.contains(": kw ")) {
        block.push_str("kronos: lant: ");
        block.push_str(l);
        block.push('\n');
        if block.len() >= BLOCK {
            cyber_user::write(1, block.as_bytes());
            block.clear();
        }
    }
    if !block.is_empty() {
        cyber_user::write(1, block.as_bytes());
    }
    let per_s_x100 = rest.iter().find(|l| l.contains("kronos --gpu: generare (")).and_then(|l| speed_of(l));
    let Some(list) = first.strip_prefix("ok ") else {
        return back(first.strip_prefix("eroare ").unwrap_or(first));
    };
    let parsed: Option<Vec<u32>> = list.split(',').map(|t| t.trim().parse::<u32>().ok()).collect();
    let Some(mut out) = parsed.filter(|v| v.len() == n) else {
        return back(&alloc::format!("raspuns de neinteles de la nucleu: {}", first));
    };
    let mut ended = false;
    if let Some(t) = tok {
        if let Some(cut) = out.iter().position(|&x| t.is_special(x)) {
            out.truncate(cut);
            ended = true;
        }
        println!("kronos: continuare: {}", t.decode(&out));
        println!(
            "kronos: textul generat `{}`{}",
            t.decode(&out).replace('\n', "\\n"),
            if ended { " (oprit la simbolul de sfarsit)" } else { "" }
        );
        println!("kronos: simboluri generate: {:?}", out);
    } else {
        println!("kronos: continuare: {:?}", out);
    }
    println!(
        "kronos: PE PLACA{}: {} simboluri, fiecare comparat in nucleu cu procesorul{} (lantul intreg + textul in {} ms)",
        if sim { " (SIMULARE)" } else { "" },
        out.len(),
        if os_check { " (dupa placa, motorul rapid al OS-ului)" } else { "" },
        ms
    );
    Some(GpuDone { tokens: out, per_s_x100, sim })
}

/// P6-99: this engine's logits for `token` at `pos` (the board's sequence, asked in order from position 0). `seen` holds
/// the tokens of the positions already computed; a question that goes back (the kernel restarted the text) starts the
/// engine again from the tokens it already has.
fn check_logits(m: &mut Model, seen: &mut Vec<u32>, token: usize, pos: usize) -> Result<Vec<f32>, String> {
    if pos > seen.len() {
        return Err(alloc::format!("pozitia {} sare peste pozitii (am {})", pos, seen.len()));
    }
    let token = u32::try_from(token).map_err(|_| String::from("simbol prea mare"))?;
    seen.truncate(pos);
    if m.len != pos {
        m.reset();
        if pos > 0 {
            m.forward(&seen[..pos], false)?;
        }
    }
    let l = m.forward(&[token], false)?;
    seen.push(token);
    Ok(l)
}

/// `--profil`: where the cycles of the generated tokens went.
/// P6-39 (C-48): the generated text goes to the screen at most this often (whole lines, one block).
const FLUSH_MS: u64 = 1000;

fn profile_report(m: &Model, passes: usize, total: u64, screen: u64, pick: u64, per_ms: u64) {
    use kgr::prof;
    let ms = |c: u64| c as f64 / per_ms.max(1) as f64;
    let pct = |c: u64| c as f64 * 100.0 / total.max(1) as f64;
    let per = passes.max(1) as f64;
    println!(
        "kronos: profil: {} treceri prin model (un simbol nou fiecare), {}, TSC {} cicluri/ms; total {:.1} ms = {:.2} ms/simbol",
        passes,
        m.tune.describe(),
        per_ms,
        ms(total),
        ms(total) / per
    );
    let mut known = 0u64;
    for k in 0..prof::N {
        let (c, b) = prof::get(k);
        if k != prof::SYNC {
            known += c;
        }
        let rate = if b > 0 && c > 0 {
            alloc::format!(", {:.2} GB/s ({:.2} MiB/simbol)", b as f64 / (ms(c) * 1e6), b as f64 / per / 1048576.0)
        } else {
            String::new()
        };
        println!("kronos: profil: {:<34} {:>9.1} ms {:>7.3} ms/simbol {:>5.1} %{}", prof::NAMES[k], ms(c), ms(c) / per, pct(c), rate);
    }
    // P6-43 (C-59): how many waits for the threads, and what one costs on average.
    let (barriers, yields) = (prof::counted(prof::BARRIERS), prof::counted(prof::YIELDS));
    println!(
        "kronos: profil: bariere (asteptari ale firelor): {} = {:.1} pe simbol, {:.1} us in medie pe bariera; cedari ale procesorului: {}",
        barriers,
        barriers as f64 / per,
        ms(prof::get(prof::SYNC).0) * 1000.0 / barriers.max(1) as f64,
        yields
    );
    // P6-45 (C-59): where the wait goes, per barrier on average: waking the workers, waiting for the slowest part,
    // gathering (the last part done until the main thread sees it). Several can overlap the main thread's own part.
    let us = |c: u64| ms(c) * 1000.0 / barriers.max(1) as f64;
    println!(
        "kronos: profil: bariera in medie: trezire {:.1} us, asteptat cel mai lent {:.1} us, adunare {:.1} us{}",
        us(prof::wait_part(prof::WAKE)),
        us(prof::wait_part(prof::SLOWEST)),
        us(prof::wait_part(prof::GATHER)),
        if m.tune.block { " (un bloc pe simbol: barierele = asteptarile intre etape, fara despartire)" } else { "" }
    );
    // P6-47 (C-67): how the waiting threads behave, and (one block per token) every stage seen from ALL threads.
    let cpus = cyber_user::cpus();
    println!(
        "kronos: profil: {} procesoare, {} {}; firele care asteapta: {}",
        cpus,
        m.tune.threads,
        if m.tune.threads == 1 { "fir" } else { "fire" },
        match kgr::spin_policy() {
            None => String::from("nu cedeaza niciodata procesorul (--fara-cedari)"),
            Some(n) => alloc::format!("cedeaza procesorul dupa {} pauze", n),
        }
    );
    if m.tune.block {
        for k in [prof::QKV, prof::ATTN, prof::PROJ, prof::FC, prof::OUT, prof::HEAD] {
            let [work, pieces, yields, lag, helpers, stages] = prof::block(k);
            if stages == 0 {
                continue;
            }
            let (wall, bytes) = prof::get(k);
            let st = stages as f64;
            let us_st = |c: u64| ms(c) * 1000.0 / st;
            let rate = if bytes > 0 && work > 0 {
                alloc::format!("; cu toate firele ocupate: {:.2} GB/s", bytes as f64 * m.tune.threads as f64 / (ms(work) * 1e6))
            } else {
                String::new()
            };
            println!(
                "kronos: profil: etapa {:<11} {:>7.1} us/etapa (firul 0); lucrul / {} fire = {:>6.1} us{}; au lucrat {:.1} fire, {:.1} bucati; ultimul fir a inceput la {:.1} us; cedari {:.1}/etapa",
                PROFILE_SHORT[k],
                us_st(wall),
                m.tune.threads,
                us_st(work) / m.tune.threads.max(1) as f64,
                rate,
                helpers as f64 / st,
                pieces as f64 / st,
                us_st(lag),
                yields as f64 / st
            );
        }
    }
    for (name, c) in [("afisarea textului pe ecran", screen), ("alegerea simbolului (argmax)", pick)] {
        known += c;
        println!("kronos: profil: {:<34} {:>9.1} ms {:>7.3} ms/simbol {:>5.1} %", name, ms(c), ms(c) / per, pct(c));
    }
    let other = total.saturating_sub(known);
    println!("kronos: profil: {:<34} {:>9.1} ms {:>7.3} ms/simbol {:>5.1} %", "nemasurat (alocari, intreruperi)", ms(other), ms(other) / per, pct(other));
    let (mut wc, mut wb) = (0u64, 0u64);
    for k in [prof::QKV, prof::PROJ, prof::FC, prof::OUT, prof::HEAD] {
        let (c, b) = prof::get(k);
        wc += c;
        wb += b;
    }
    if wc > 0 {
        println!(
            "kronos: profil: toate produsele: {:.2} GB/s de greutati; fara ecran ar fi {:.1} simboluri/s",
            wb as f64 / (ms(wc) * 1e6),
            per * 1000.0 / ms(total.saturating_sub(screen)).max(1e-3)
        );
    }
}

/// The history's exchanges, oldest first: `(question, answer)` from `Intrebare: ...` / `Raspuns: ...` lines. The lines
/// right under a `Raspuns:` line, up to the first empty one, are the rest of that answer (joined with `\n`).
fn history_turns(text: &str) -> Vec<(String, String)> {
    let mut turns: Vec<(String, String)> = Vec::new();
    let mut q: Option<String> = None;
    let mut open = false; // the newest answer can still get lines
    for line in text.lines() {
        if let Some(x) = line.strip_prefix(ASK_Q) {
            q = Some(x.trim().into());
            open = false;
        } else if let (Some(x), Some(qq)) = (line.strip_prefix(ASK_A), q.take()) {
            turns.push((qq, String::from(x.trim())));
            open = true;
        } else if line.trim().is_empty() || line.starts_with(ASK_A) {
            open = false;
        } else if let (true, Some(last)) = (open, turns.last_mut()) {
            last.1.push('\n');
            last.1 += line.trim();
        }
    }
    turns
}

/// The answer inside what the model wrote after `Raspuns:`: its first line, then the lines under it up to `lines` in
/// all, to the first empty line or to a line that begins a new exchange (the model goes on with `Intrebare:` by itself).
/// Every line is trimmed. With `lines` = 1 this is the first line, as before.
fn answer_text(raw: &str, lines: usize) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for line in raw.trim_start().lines() {
        let line = line.trim();
        let new_exchange = is_label(line);
        if kept.len() == lines.max(1) || (!kept.is_empty() && (line.is_empty() || new_exchange)) {
            break;
        }
        kept.push(line);
    }
    // C215-4 (hub `echipa-25/e25-revizie-os/CHAT-KRONOS.md`): an answer cut at the budget inside a letter of two bytes
    // ends in U+FFFD after decoding; that half letter is not shown and not saved.
    String::from(kept.join("\n").trim_end_matches('\u{FFFD}').trim_end())
}

/// RO56-4 (hub `echipa-25/e25-revizie-os/RUNDA-5.md`): does `line` begin with a question or an answer label as the
/// hub's `compara_chat` reads the exported file (any case, with or without diacritics, spaces before ':')? Such a line
/// inside an answer would be read there as a new pair, so the answer ends before it.
fn is_label(line: &str) -> bool {
    let low: String = line.trim_start().chars().flat_map(char::to_lowercase).map(|c| match c {
        'î' => 'i',
        'ă' => 'a',
        c => c,
    }).collect();
    ["intrebare", "raspuns"].iter().any(|w| low.strip_prefix(w).is_some_and(|r| r.trim_start().starts_with(':')))
}

/// True once nothing the model writes next would be kept by `answer_text`: `lines` lines are closed, or an empty line
/// or the beginning of a new exchange came after the first line. With `lines` = 1: at the first end of line, as before.
fn answer_ended(raw: &str, lines: usize) -> bool {
    let parts: Vec<&str> = raw.trim_start().split('\n').collect();
    if parts.len() > lines.max(1) {
        return true;
    }
    parts.iter().enumerate().skip(1).any(|(i, p)| {
        let p = p.trim();
        (p.is_empty() && i + 1 < parts.len()) || is_label(p)
    })
}

/// P6-685 (C-215 (A) item 2): `text` up to its last whole sentence, or None when that is the whole text or there is
/// none. A sentence ends at `.`, `!`, `?` or `…` followed by a space, a line end or the end of the text, optionally
/// through closing quotes or brackets (`"”»)'`), and only after a letter or a digit somewhere before it (so "1.5",
/// "a.b" and a lone "..." are not ends). RO69-1: nor is the number of a list ("1." at a line start, after `:` or after
/// the end of a sentence).
fn cut_at_sentence(text: &str) -> Option<String> {
    let mut end = None;
    let mut seen_word = false;
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c.is_alphanumeric() {
            seen_word = true;
            continue;
        }
        if !matches!(c, '.' | '!' | '?' | '…') || !seen_word {
            continue;
        }
        // RO69-1: digits and a `.` at the start of a line, or after `:` or the end of a sentence, number a list ("1.").
        if c == '.' {
            let before = text[..i].trim_end_matches(|d: char| d.is_ascii_digit());
            if before.len() < i && before.trim_end_matches([' ', '\t']).chars().next_back().is_none_or(|p| matches!(p, '\n' | ':' | '.' | '!' | '?' | '…')) {
                continue;
            }
        }
        let mut at = i + c.len_utf8();
        while let Some(&(j, q)) = it.peek() {
            if matches!(q, '.' | '!' | '?' | '…') {
                at = j + q.len_utf8();
                it.next();
            } else {
                break;
            }
        }
        let mut close = at;
        let rest = &text[at..];
        for q in rest.chars() {
            if matches!(q, '"' | '”' | '»' | ')' | '\'') {
                close += q.len_utf8();
            } else {
                break;
            }
        }
        if text[close..].chars().next().is_none_or(char::is_whitespace) {
            end = Some(close);
        }
    }
    let end = end?;
    let whole = text[..end].trim_end();
    (whole.len() < text.trim_end().len()).then(|| String::from(whole))
}

/// P6-685: `--test-taiere`, the cut of `cut_at_sentence` on fixed texts; 0 when every case gives what it should.
fn cut_self_test() -> i64 {
    let cases: [(&str, Option<&str>); 16] = [
        ("Ana are mere. Ion are pe", Some("Ana are mere.")),
        ("Ana are mere.", None),
        ("fara niciun punct aici", None),
        ("Vine? Da! Si apoi pleaca", Some("Vine? Da!")),
        ("Pretul e 1.5 lei si", None),
        ("El a spus \"Gata.\" Apoi a", Some("El a spus \"Gata.\"")),
        ("Asa (pe scurt.) si mai", Some("Asa (pe scurt.)")),
        ("Stai... ce e", Some("Stai...")),
        ("... si apoi", None),
        ("Prima linie.\nA doua linie fara", Some("Prima linie.")),
        ("Știu că e așa… Și totuși ț", Some("Știu că e așa…")),
        ("a.b.c fara capat", None),
        // RO69-1 (hub `echipa-25/e25-revizie-os/reparatii-5/T69/`): a number and a `.` that number a list are no end.
        ("1. Deschizi fereastra si apoi apesi pe", None),
        ("Pasii sunt:\n1. Deschizi fereastra\n2. Apesi pe", None),
        ("Asa se face. 1. Deschizi fereastra si", Some("Asa se face.")),
        ("S-a intamplat in 2026. Apoi a", Some("S-a intamplat in 2026.")),
    ];
    let mut bad = 0;
    for (text, want) in cases.iter() {
        let got = cut_at_sentence(text);
        if got.as_deref() != *want {
            println!("kronos: test taiere: GRESIT {:?}: {:?}, asteptat {:?}", text, got, want);
            bad += 1;
        }
    }
    if bad == 0 {
        println!("kronos: test taiere la punct: {} cazuri, toate ca asteptat (OK)", cases.len());
        0
    } else {
        println!("kronos: test taiere la punct: {} din {} GRESITE", bad, cases.len());
        1
    }
}

/// The conversation as text for people: one `Întrebare: …` / `Răspuns: …` pair per exchange, an empty line between
/// pairs (the form the hub's `compara_chat` reads). An empty answer is written as `Răspuns:` alone.
fn export_text(turns: &[(String, String)]) -> String {
    let mut s = String::new();
    for (i, (q, a)) in turns.iter().enumerate() {
        if i > 0 {
            s.push('\n');
        }
        s += &alloc::format!("{}{}\n{}\n", OUT_Q, q, alloc::format!("{}{}", OUT_A, a).trim_end());
    }
    s
}

/// The first free `<history without .txt>-scoasa-N.txt`. Stops at any answer of `stat` that is neither "exists" nor
/// "not found" (the stick pulled out) and after `OUT_MAX` names, so it can not loop for ever.
fn export_name(hist: &str) -> Result<String, String> {
    let base = hist.strip_suffix(".txt").unwrap_or(hist);
    for i in 1..=OUT_MAX {
        let name = alloc::format!("{}-scoasa-{}.txt", base, i);
        let r = cyber_user::stat(&name);
        if r == cyber_user::E_NOT_FOUND {
            return Ok(name);
        }
        if r < 0 {
            return Err(alloc::format!("{}: {}", name, cyber_user::error_text(r)));
        }
    }
    Err(alloc::format!("sunt deja {} fisiere {}-scoasa-N.txt; muta-le sau sterge din ele", OUT_MAX, base))
}

/// `--scoate` and Ctrl+S in the window: the whole conversation into a new file next to the history. The history is only
/// read. Returns the file's name and the number of pairs.
fn export_history(hist: &str) -> Result<(String, usize), String> {
    let turns = history_turns(&read_text(hist));
    if turns.is_empty() {
        return Err(alloc::format!("nimic de scos: {} nu are nicio pereche intrebare / raspuns", hist));
    }
    let to = export_name(hist)?;
    write_new(&to, export_text(&turns).as_bytes())?;
    Ok((to, turns.len()))
}

// ---- P6-735 (C-220 (A), Adrian 1 Jan 02:04 / 02:08): the day's conversation, original and corrected ----------------
//
// Step 1: every answer of the chat window goes, by itself, into the day's "original" file (the form of the hub's
// `echipa-25/e25-chat-unelte/FORMA.md`: `Întrebare:` / `Răspuns:` lines, the pairs of one discussion one under the other,
// an empty line between two discussions, a title line before the first pair). Step 2: next to each answer of the
// window, "lasa" (the pair goes into the day's "corrected" file as it is), "indreapta" (Adrian writes the answer again;
// the pair goes there with his answer) and "scoate" (nothing goes there). An answer he did not touch goes nowhere.
// Both files are only ever added to (`append`): nothing is removed or written again. They sit next to the history, in
// `<folder of the history>/discutii/` (usually `/usb/kronos/discutii/`, on the stick), one pair of files a day and a
// model: `AAAA-LL-ZZ_<model>_<first 8 of its SHA-256>-original.txt` and `…-indreptat.txt`.

/// The clock's date and time moved by `zone` hours, the days of the months counted (23:30 UTC + 2 is the next day).
fn shift_hours(t: cyber_user::DateTime, zone: i32) -> cyber_user::DateTime {
    let days_in = |y: u16, m: u8| match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let mut t = t;
    let mut h = t.hour as i32 + zone;
    while h >= 24 {
        h -= 24;
        t.day += 1;
        if t.day > days_in(t.year, t.month) {
            t.day = 1;
            t.month += 1;
            if t.month > 12 {
                t.month = 1;
                t.year += 1;
            }
        }
    }
    while h < 0 {
        h += 24;
        if t.day > 1 {
            t.day -= 1;
        } else {
            if t.month > 1 {
                t.month -= 1;
            } else {
                t.month = 12;
                t.year -= 1;
            }
            t.day = days_in(t.year, t.month);
        }
    }
    t.hour = h as u8;
    t
}

/// The local date and time (the computer's clock and the time zone of the settings), if the computer has a clock.
fn local_now() -> Option<cyber_user::DateTime> {
    let mut buf = [0u8; 512];
    let zone = cyber_user::settings::display_zone(cyber_user::settings::read(&mut buf));
    cyber_user::time().map(|t| shift_hours(t, zone))
}

/// One pair in the form of `FORMA.md` (an answer of several lines keeps them; an empty answer is `Răspuns:` alone).
fn pair_text(q: &str, a: &str) -> String {
    alloc::format!("{}{}\n{}\n", OUT_Q, q, alloc::format!("{}{}", OUT_A, a).trim_end())
}

/// The day's two files of the chat window for one model (P6-735).
pub struct DayFiles {
    /// `<folder of the history>/discutii`.
    dir: String,
    /// `<model file without .kgr>_<first 8 hex of its SHA-256>`.
    model: String,
    /// The files written in the discussion under way, one list per kind (empty = a new discussion begins). Mărunt B of
    /// `e25-revizie-os` trecerea 86: before, only the last one was kept, so after a decision on yesterday's answer, one on
    /// today's and one more on yesterday's, yesterday's file got a second empty line inside the same discussion.
    seen: [Vec<String>; 2],
}

/// Which of the day's files: the original (written by the window) or the corrected one (Adrian's decisions).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Original = 0,
    Corrected = 1,
}

impl DayFiles {
    pub fn new(hist: &str, model: &str, sum: &str) -> Self {
        let folder = match hist.rfind('/') {
            Some(0) => "",
            Some(i) => &hist[..i],
            None => ".",
        };
        let stem = model_file(model);
        let stem = stem.strip_suffix(".kgr").unwrap_or(stem);
        let short: String = sum.chars().take(8).collect();
        DayFiles { dir: alloc::format!("{}/discutii", folder), model: alloc::format!("{}_{}", stem, short), seen: [Vec::new(), Vec::new()] }
    }

    /// The file of `kind` for the day of `t` (`fara-data` when the computer has no clock).
    pub fn path(&self, kind: Kind, t: Option<cyber_user::DateTime>) -> String {
        let day = t.map(|t| alloc::format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)).unwrap_or_else(|| String::from("fara-data"));
        alloc::format!("{}/{}_{}-{}.txt", self.dir, day, self.model, if kind == Kind::Original { "original" } else { "indreptat" })
    }

    /// The next pair begins a new discussion (the window opened, or "Sterge conversatia"): an empty line goes first.
    pub fn new_discussion(&mut self) {
        self.seen = [Vec::new(), Vec::new()];
    }

    /// Adds the pair `q` / `a` to the day's file of `kind`: the folder and the file are made when missing (the file
    /// then begins with its title line), an empty line goes first when a new discussion begins in a file already there.
    /// Returns the file's path.
    pub fn add(&mut self, kind: Kind, q: &str, a: &str) -> Result<String, String> {
        let t = local_now();
        let path = self.path(kind, t);
        self.add_at(kind, path, t, q, a)
    }

    /// RO84-1 (hub `echipa-25/e25-revizie-os/RUNDA-5.md`): Adrian's decision on an answer goes into the corrected file of
    /// that answer's own original (`orig`, the path `add` gave for it), even when he decides after midnight: the two
    /// files of one day stay a pair (the hub's `compara_chat` and `verifica.sh` read them by the day in the name).
    pub fn add_beside(&mut self, orig: &str, q: &str, a: &str) -> Result<String, String> {
        let t = local_now();
        let path = match orig.strip_suffix("-original.txt") {
            Some(stem) => alloc::format!("{}-indreptat.txt", stem),
            None => self.path(Kind::Corrected, t),
        };
        self.add_at(Kind::Corrected, path, t, q, a)
    }

    /// `add` into `path` (`t` = now, for the hour of a new file's title; the day of the title is the one in the name).
    fn add_at(&mut self, kind: Kind, path: String, t: Option<cyber_user::DateTime>, q: &str, a: &str) -> Result<String, String> {
        let d = cyber_user::stat(&self.dir);
        if d == cyber_user::E_NOT_FOUND {
            let r = cyber_user::create(&self.dir, true);
            if r < 0 {
                return Err(alloc::format!("{}: {}", self.dir, cyber_user::error_text(r)));
            }
        } else if d < 0 && d != cyber_user::E_IS_DIR {
            // (`stat` on a folder answers "is a folder": it is there.)
            return Err(alloc::format!("{}: {}", self.dir, cyber_user::error_text(d)));
        }
        let mut piece = String::new();
        let there = cyber_user::stat(&path);
        if there == cyber_user::E_NOT_FOUND {
            // RO84-1: the day of the name (a corrected file begun after midnight keeps its original's day).
            let name = path.rsplit('/').next().unwrap_or(&path);
            let day = match name.split('_').next() {
                Some(d) if d.len() == 10 && d != "fara-data" => String::from(d),
                _ => String::from("fara data"),
            };
            let at = t.map_or(String::from("--:--"), |t| alloc::format!("{:02}:{:02}", t.hour, t.minute));
            let what = if kind == Kind::Original { "originalul, scris de fereastra" } else { "indreptat de Adrian" };
            piece += &alloc::format!("Discuții cu Kronos · {} · de la {} · model {} · {}\n", day, at, self.model, what);
        } else if there < 0 {
            return Err(alloc::format!("{}: {}", path, cyber_user::error_text(there)));
        } else if !self.seen[kind as usize].contains(&path) {
            piece.push('\n');
        }
        piece += &pair_text(q, a);
        append(&path, piece.as_bytes())?;
        if !self.seen[kind as usize].contains(&path) {
            self.seen[kind as usize].push(path.clone());
        }
        Ok(path)
    }
}

/// Mărunt B (`e25-revizie-os` trecerea 86): `--test-zile <dosar>`, the day files of one discussion with decisions on
/// yesterday's and today's answers, in turn: each file has one empty line before its pairs of this discussion (none when
/// the file is new), and one more only after a new discussion. 0 when both files are as they should be.
fn days_self_test(folder: &str) -> i64 {
    if cyber_user::stat(folder) == cyber_user::E_NOT_FOUND && cyber_user::create(folder, true) < 0 {
        println!("kronos: test zile: nu pot face {}", folder);
        return 1;
    }
    let hist = alloc::format!("{}/istoric.txt", folder);
    let mut day = DayFiles::new(&hist, "/disk/kronos/proba.kgr", "0123456789abcdef");
    let old = alloc::format!("{}/2026-12-31_proba_01234567-original.txt", day.dir);
    let new = alloc::format!("{}/2027-01-01_proba_01234567-original.txt", day.dir);
    let (old_c, new_c) = (old.replace("-original.txt", "-indreptat.txt"), new.replace("-original.txt", "-indreptat.txt"));
    for p in [&old_c, &new_c] {
        let _ = cyber_user::remove(p);
    }
    // Yesterday's corrected file is already there, from an earlier discussion.
    if let Err(e) = day.add_beside(&old, "Ieri?", "Da.") {
        println!("kronos: test zile: {}", e);
        return 1;
    }
    day.new_discussion();
    let steps: [(&str, &str); 4] = [(&old, "A?"), (&new, "B?"), (&old, "C?"), (&new, "D?")];
    for (orig, q) in steps.iter() {
        if let Err(e) = day.add_beside(orig, q, "Bine.") {
            println!("kronos: test zile: {}", e);
            return 1;
        }
    }
    let body = |p: &str| {
        let t = read_text(p);
        t.split_once('\n').map_or(String::new(), |(_, rest)| String::from(rest))
    };
    let want_old = alloc::format!("{}\n{}{}", pair_text("Ieri?", "Da."), pair_text("A?", "Bine."), pair_text("C?", "Bine."));
    let want_new = alloc::format!("{}{}", pair_text("B?", "Bine."), pair_text("D?", "Bine."));
    let (got_old, got_new) = (body(&old_c), body(&new_c));
    let mut bad = 0;
    if got_old != want_old {
        println!("kronos: test zile: GRESIT fisierul de ieri: {:?}, asteptat {:?}", got_old, want_old);
        bad += 1;
    }
    if got_new != want_new {
        println!("kronos: test zile: GRESIT fisierul de azi: {:?}, asteptat {:?}", got_new, want_new);
        bad += 1;
    }
    for p in [&old_c, &new_c] {
        let _ = cyber_user::remove(p);
    }
    if bad == 0 {
        println!("kronos: test zile: ieri / azi / ieri / azi intr-o discutie: un singur rand gol, doar la discutia noua (OK)");
    }
    bad
}

/// The prompt: as many of the latest exchanges as fit in about 3/4 of the context, then the question.
fn ask_prompt(tok: &Tokenizer, turns: &[(String, String)], question: &str, context: usize) -> (String, usize) {
    // C215-3 (hub `echipa-25/e25-revizie-os/CHAT-KRONOS.md`): from the newest exchange backwards, one more while the
    // prompt still fits. Before, the search began with the whole history and dropped the oldest exchange one at a
    // time, encoding everything left at every step: with a long history, most of the wait before each answer.
    let mut prompt = alloc::format!("{}{}\n{}", ASK_Q, question, ASK_A.trim_end());
    let mut used = 0;
    for (q, a) in turns.iter().rev() {
        let longer = alloc::format!("{}{}\n{}{}\n\n{}", ASK_Q, q, ASK_A, a, prompt);
        if tok.encode(&longer).len() > context * 3 / 4 {
            break;
        }
        prompt = longer;
        used += 1;
    }
    (prompt, used)
}

/// One question typed at the keyboard: lines ending in `\\` continue on the next one (joined with a space). `None` = the
/// window closed.
fn read_question() -> Option<String> {
    let mut q = String::new();
    let mut buf = [0u8; 1024];
    loop {
        cyber_user::print!("{}", if q.is_empty() { "Tu: " } else { "... " });
        let n = cyber_user::read_line(&mut buf);
        if n < 0 {
            return None;
        }
        let line = String::from_utf8_lossy(&buf[..n as usize]).into_owned();
        let (part, more) = match line.trim_end().strip_suffix('\\') {
            Some(p) => (p.trim(), true),
            None => (line.trim(), false),
        };
        if !q.is_empty() && !part.is_empty() {
            q.push(' ');
        }
        q += part;
        if !more {
            return Some(q);
        }
    }
}

/// One answer of the assistant (`--conversatie`, `--fereastra`).
struct Answer {
    text: String,
    used: usize,
    tokens: usize,
    ms: u64,
    save_error: Option<String>,
    /// `tick` asked for the end (Esc in the window): the answer is what was written until then.
    stopped: bool,
    /// P6-685: bytes of a half sentence taken off the end of an answer cut at the budget (0 = nothing taken off).
    cut: usize,
}

/// The whole text of a file, or empty (the history: read at every question, so not through `read_all`'s mapping).
fn read_text(path: &str) -> String {
    let size = cyber_user::stat(path);
    if size <= 0 {
        return String::new();
    }
    let fd = cyber_user::open(path);
    if fd < 0 {
        return String::new();
    }
    let mut buf = alloc::vec![0u8; size as usize];
    let mut at = 0;
    while at < buf.len() {
        let n = cyber_user::read(fd, &mut buf[at..]);
        if n <= 0 {
            break;
        }
        at += n as usize;
    }
    cyber_user::close(fd);
    buf.truncate(at);
    String::from_utf8_lossy(&buf).into_owned()
}

/// Asks the model one question: the prompt = the latest exchanges of the history that fit + the question; greedy until
/// the end of the answer (`answer_ended`: at most `lines` lines) or `n` tokens; the exchange is appended to the history.
/// `tick` is called after every token with their number; `true` = stop here (what was written is the answer).
fn answer_one(m: &mut Model, tok: &Tokenizer, hist: &str, q: &str, n: usize, context: usize, lines: usize, tick: &mut dyn FnMut(usize, &str) -> bool) -> Result<Answer, String> {
    let old = read_text(hist);
    let turns = history_turns(&old);
    let (prompt, used) = ask_prompt(tok, &turns, q, context);
    let ids = tok.encode(&prompt);
    let budget = n.min(context.saturating_sub(ids.len()));
    if budget == 0 {
        return Err(alloc::format!("intrebarea e prea lunga pentru contextul modelului ({} simboluri); scrie una mai scurta", context));
    }
    m.reset();
    let t0 = now_ms();
    let mut logits = m.forward(&ids, false).map_err(|e| alloc::format!("{}", e))?;
    let mut out: Vec<u32> = Vec::new();
    let mut stopped = false;
    let mut ended = false;
    while out.len() < budget {
        let next = kgr::argmax(&logits);
        if tok.is_special(next) {
            break;
        }
        out.push(next);
        let so_far = tok.decode(&out);
        // RO69-2: an answer that ends by itself on the budget's last token is not cut back.
        ended = answer_ended(&so_far, lines);
        if out.len() == budget || ended {
            break;
        }
        // P6-687: the answer so far, as the window shows it while Kronos writes.
        if tick(out.len(), &answer_text(&so_far, lines)) {
            stopped = true;
            break;
        }
        logits = match m.forward(&[next], false) {
            Ok(l) => l,
            Err(e) => {
                println!("kronos: {}", e);
                break;
            }
        };
    }
    let mut text = answer_text(&tok.decode(&out), lines);
    let mut cut = 0;
    // P6-685: only an answer stopped by the budget is cut back; one that ended by itself or by Esc stays as written.
    if out.len() == budget && !stopped && !ended {
        if let Some(whole) = cut_at_sentence(&text) {
            cut = text.len() - whole.len();
            text = whole;
        }
    }
    let ms = now_ms() - t0;
    // C215-1: only the new exchange is written, at the end; the history read above is never written again (so a read
    // that failed, C215-1b, or bytes that are not UTF-8, C215-1c, can not damage what is on the disk).
    let save_error = append(hist, alloc::format!("{}{}\n{}{}\n\n", ASK_Q, q, ASK_A, text).as_bytes()).err();
    Ok(Answer { text, used, tokens: out.len(), ms, save_error, stopped, cut })
}

/// `--conversatie` (P6-65, C-87 item 3): questions typed one after another, the model loaded once; each answer sees the
/// latest exchanges of the history (as `--intreaba`) and is appended to it. An empty line or `gata` ends.
fn conversation(m: &mut Model, tok: &Tokenizer, hist: &str, n: usize, context: usize, name: &str) -> i64 {
    println!("kronos: conversatie cu {} (istoric {})", name, hist);
    println!("kronos: scrie intrebarea si Enter; `\\` la capat = continui pe randul urmator; rand gol sau `gata` = sfarsit");
    println!("kronos: (modelul continua text; nu e antrenat pentru conversatie, raspunsul poate fi fara legatura)");
    let mut asked = 0;
    loop {
        let Some(q) = read_question() else { break };
        if q.is_empty() || q.eq_ignore_ascii_case("gata") {
            break;
        }
        match answer_one(m, tok, hist, &q, n, context, 1, &mut |_, _| false) {
            Ok(a) => {
                println!("Kronos: {}", a.text);
                println!("kronos: ({} schimburi din istoric, {} simboluri, {} ms)", a.used, a.tokens, a.ms);
                if let Some(e) = a.save_error {
                    println!("kronos: istoricul NU s-a salvat: {}", e);
                }
            }
            Err(e) => {
                println!("kronos: {}", e);
                continue;
            }
        }
        asked += 1;
    }
    println!("kronos: conversatie incheiata: {} intrebari; istoricul in {}", asked, hist);
    0
}

// ---- coada #42 (P6-TUF-44): the chat window on the OS desktop, on the processor ---------------------------------
//
// The same conversation as `--conversatie` (and as the chat card of the TUF panel): the model is loaded once, every
// exchange goes to the history file, which the window shows as bubbles (the question on the right, the answer on the
// left). Enter asks, Esc closes; "Sterge conversatia" asks "Sigur?" first and then moves the history aside
// (`conversatie-vechi-N.txt` next to it), so nothing is lost.

/// What stopped Kronos, in one plain sentence for its windows; the exact reason goes under it.
fn stopped_short(code: i64) -> &'static str {
    match code {
        3 => "Fisierul modelului e stricat sau e alt model decat cel asteptat.",
        4 => "Nu gasesc modelul Kronos sau nu se poate citi. Modelul sta in dosarul kronos/, de obicei pe stick: baga stick-ul si porneste de pe el, sau copiaza dosarul pe discul propriu.",
        _ => "Kronos s-a oprit la pornire.",
    }
}

mod chat_win {
    use super::*;
    use cyber_user::gfx::{Canvas, Event, Window};

    // P6-660 (C-215 (B), Adrian 28 Dec 15:41 / 18:38 "Da e OK designul": `centru/design/PROPUNERE-2026-12-28.md`): the
    // chat window in the panel's palette: a dark title bar with the hourglass, a left column (the model, the
    // conversations, a small "Sterge conversatia"), the bubbles TU / KRONOS, "Kronos scrie..." while it works, the input
    // with a cyan outline and "Trimite". Only the look changed: the same history, the same answer, the same two-press
    // clear; P6-664's keys (Ctrl+S, Ctrl+L, Esc during an answer) and its tall-bubble rule (C215-2) stay as they were.
    // P6-688 (C-215 (A) item 5): the window opens at 960 x 600 and can be maximized or resized by its corner (never
    // smaller than 2/3 of that, the window server's rule); every place below comes from the size now (`w()`, `h()`).
    pub const W0: usize = 960;
    pub const H0: usize = 600;
    static SIZE_W: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(W0);
    static SIZE_H: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(H0);
    fn w() -> usize {
        SIZE_W.load(core::sync::atomic::Ordering::Relaxed)
    }
    fn h() -> usize {
        SIZE_H.load(core::sync::atomic::Ordering::Relaxed)
    }
    /// The title bar's height, the left column's width.
    const BAR: usize = 40;
    const SIDE: usize = 264;
    const LINE_H: usize = 22;
    fn input_y() -> usize {
        h() - 76
    }
    const INPUT_H: usize = 36;
    /// The status line (what happened, or the keys), under the input.
    fn status_y() -> usize {
        h() - 26
    }
    /// (x, y, width, height) of "Sterge conversatia" (bottom of the left column) and of "Trimite".
    fn clear_button() -> (usize, usize, usize, usize) {
        (16, h() - 52, SIDE - 32, 30)
    }
    fn send_button() -> (usize, usize, usize, usize) {
        (w() - 16 - 108, input_y(), 108, INPUT_H)
    }
    /// The text of a bubble: characters per line at scale 2 (12 px each), the widest bubble 3/4 of the chat area
    /// (42 at 960 px; P6-688: as many more or fewer as the chat area is wider or narrower).
    const CHARS0: usize = 42;
    fn chars() -> usize {
        (CHARS0 * (w() - SIDE - 32) / (W0 - SIDE - 32)).max(12)
    }
    const MAX_INPUT: usize = 400;
    /// Rows of the list of models (16 px each, under its title): 18 at 600 px, fewer in a lower window (P6-688).
    fn pick_rows() -> usize {
        ((input_y() - 12 - (BAR + 12)).saturating_sub(40) / 16).clamp(1, 18)
    }
    /// The first model drawn in the list: the chosen one (`at`) always among the `pick_rows()` rows.
    fn pick_first(at: usize) -> usize {
        (at + 1).saturating_sub(pick_rows())
    }
    /// The list's row `k` (0 = the first drawn) spans y `PICK_Y + 16 k - 3 .. + 16` and x `SIDE + 16 .. w() - 16`.
    const PICK_Y: usize = BAR + 12 + 34;
    /// P6-711 (C-215 (A) item 7): the model under a click at (x, y) of the window, when it is on one of the list's rows.
    pub fn pick_at(x: usize, y: usize, at: usize, len: usize) -> Option<usize> {
        if x < SIDE + 16 || x >= w() - 16 || y + 3 < PICK_Y {
            return None;
        }
        let row = (y + 3 - PICK_Y) / 16;
        let k = pick_first(at) + row;
        (row < pick_rows() && k < len).then_some(k)
    }
    /// P6-711: the chosen model after `notches` of the wheel over the list (away from the user = up the list), within it.
    pub fn pick_wheel(at: usize, notches: i8, len: usize) -> usize {
        if notches >= 0 { at.saturating_sub(notches as usize) } else { (at + notches.unsigned_abs() as usize).min(len.saturating_sub(1)) }
    }
    /// P6-711: a model's size as the list shows it (`stat`): MiB from 1 MiB up, else KiB; empty when it cannot be read.
    pub fn size_label(bytes: i64) -> String {
        if bytes < 0 {
            String::new()
        } else if bytes >= 1 << 20 {
            alloc::format!("{} MiB", (bytes + (1 << 19)) >> 20)
        } else {
            alloc::format!("{} KiB", (bytes + 512) >> 10)
        }
    }
    /// A bubble's room besides its lines, in rows of `LINE_H`: its padding (8 px) and the label above it (24 px).
    const BUBBLE_EXTRA: usize = 2;
    const HELP: &str = "Enter: intreaba  Sus/Jos: istoricul  Ctrl+S: scoate discutia  Ctrl+L: alt model  Esc: inchide";

    // The palette of the proposal (the TUF panel's, SARCINA-02); no pink.
    // P6-708 (C-215 (A), "chatul pe paleta temei"): the window follows the theme of Setari > Aspect. The dark theme keeps
    // the proposal's colours exactly (they are `tema::DARK`'s, plus three shades of its own); the light theme takes
    // `tema::LIGHT`'s surfaces, text and blue, with matching shades for the rules, the picked row and the grey hints.
    #[derive(Clone, Copy)]
    pub struct ChatPalette {
        pub bg: u32,
        pub panel: u32,
        pub panel2: u32,
        pub rule: u32,
        pub pick: u32,
        pub cyan: u32,
        /// RO74-3: the blue of the small hint lines (on the light theme darker than `cyan`, for 4.5 : 1).
        pub link: u32,
        pub gold: u32,
        pub text: u32,
        pub dim: u32,
        pub grey: u32,
    }
    pub const DARK: ChatPalette = ChatPalette {
        bg: 0x00_06_0B_1A,
        panel: 0x00_0A_13_29,
        panel2: 0x00_0D_1A_36,
        rule: 0x00_1B_2B_52,
        pick: 0x00_14_26_4D,
        cyan: 0x00_22_D3_EE,
        link: 0x00_22_D3_EE,
        gold: 0x00_F5_B9_42,
        text: 0x00_E6_F1_FF,
        dim: 0x00_A9_B8_D4,
        grey: 0x00_7C_8B_A8,
    };
    pub const LIGHT: ChatPalette = ChatPalette {
        bg: cyber_user::tema::LIGHT.background,
        panel: cyber_user::tema::LIGHT.bar,
        panel2: cyber_user::tema::LIGHT.surface,
        rule: 0x00_B4_C0_CC,
        // RO74-3 (hub e25-revizie-os T74): the picked row / your bubble at 1.29 : 1 on the background (1.05 before; 1.32
        // on the dark theme), the small blue lines 4.83 : 1 and the grey hints 4.78 : 1 (3.66 and 3.07 before).
        pick: 0x00_A8_C4_E8,
        cyan: cyber_user::tema::LIGHT.accent,
        link: 0x00_18_5C_A8,
        gold: cyber_user::tema::LIGHT.highlight,
        text: cyber_user::tema::LIGHT.text,
        dim: cyber_user::tema::LIGHT.dim,
        grey: 0x00_52_5E_6A,
    };
    static LIGHT_ON: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    fn pal() -> ChatPalette {
        if LIGHT_ON.load(core::sync::atomic::Ordering::Relaxed) { LIGHT } else { DARK }
    }


    /// Splits `s` into lines of at most `width` characters, at spaces when it can.
    pub fn wrap(s: &str, width: usize) -> Vec<String> {
        let mut lines = Vec::new();
        let mut cur = String::new();
        for word in s.split(' ').filter(|w| !w.is_empty()) {
            let mut word: Vec<char> = word.chars().collect();
            while word.len() > width {
                if !cur.is_empty() {
                    lines.push(core::mem::take(&mut cur));
                }
                lines.push(word[..width].iter().collect());
                word.drain(..width);
            }
            let wlen = word.len();
            if wlen == 0 {
                continue;
            }
            if !cur.is_empty() && cur.chars().count() + 1 + wlen > width {
                lines.push(core::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.extend(word);
        }
        if !cur.is_empty() || lines.is_empty() {
            lines.push(cur);
        }
        lines
    }

    /// C215-2 (hub `echipa-25/e25-revizie-os/CHAT-KRONOS.md`): how many of the first lines of a bubble of `len` lines are
    /// left out when `drawn` rows of the `fit` that the window holds are taken. `Some(0)` = the whole bubble fits;
    /// `None` = it does not, stop here (the older bubbles stay out). The newest bubble (`drawn` = 0), taller than the
    /// window by itself, is drawn with its last `fit - 1` lines: before, nothing was drawn and the window looked empty.
    pub fn bubble_skip(len: usize, drawn: usize, fit: usize) -> Option<usize> {
        if drawn + len <= fit {
            Some(0)
        } else if drawn == 0 && fit > 1 {
            Some(len - (fit - 1))
        } else {
            None
        }
    }

    /// RO69-4: how many of `bubbles`, newest first, the chat draws in `fit` rows (the same count as `Chat::draw`).
    pub fn shown_of(bubbles: &[(bool, Vec<String>)], fit: usize) -> usize {
        let mut drawn = 0;
        let mut shown = 0;
        for (_, lines) in bubbles.iter().rev() {
            let Some(skip) = bubble_skip(lines.len() + BUBBLE_EXTRA, drawn, fit) else { break };
            shown += 1;
            drawn += lines.len() - skip.min(lines.len().saturating_sub(1)) + BUBBLE_EXTRA;
        }
        shown
    }

    /// P6-686 (C-215 (A) item 3): the scroll of the history, in bubbles. `scroll` = how many of the newest bubbles are
    /// left out under the window; Up adds one, Down takes one, Home goes to the oldest, End back to the newest. It never
    /// passes `top`: RO69-4, the smallest scroll at which the oldest bubbles fill the window (`Chat::scroll_top`; before,
    /// `count - 1`, and Home left a single bubble at the bottom of an empty window).
    pub fn scrolled(scroll: usize, key: char, top: usize) -> usize {
        match key {
            cyber_user::gfx::KEY_UP => (scroll + 1).min(top),
            cyber_user::gfx::KEY_DOWN => scroll.saturating_sub(1).min(top),
            cyber_user::gfx::KEY_HOME => top,
            cyber_user::gfx::KEY_END => 0,
            _ => scroll.min(top),
        }
    }

    /// P6-706 (C-215 (A), the wheel): the scroll after `notches` turns of the mouse wheel (+ = away from the user = older
    /// bubbles come down), one bubble a notch, never past `top` nor below 0, like Up / Down.
    pub fn wheeled(scroll: usize, notches: i8, top: usize) -> usize {
        let to = if notches >= 0 { scroll.saturating_add(notches as usize) } else { scroll.saturating_sub(notches.unsigned_abs() as usize) };
        to.min(top)
    }

    /// The first free `<dir>/conversatie-vechi-N.txt` next to the history.
    pub fn aside_name(hist: &str) -> String {
        let base = hist.strip_suffix(".txt").unwrap_or(hist);
        let mut i = 1;
        loop {
            let name = alloc::format!("{}-vechi-{}.txt", base, i);
            if cyber_user::stat(&name) == cyber_user::E_NOT_FOUND {
                return name;
            }
            i += 1;
        }
    }

    /// How many conversations were put aside next to the history (`<dir>/conversatie-vechi-N.txt`, N from 1, at most 99).
    fn kept(hist: &str) -> usize {
        let base = hist.strip_suffix(".txt").unwrap_or(hist);
        (1..100).take_while(|i| cyber_user::stat(&alloc::format!("{}-vechi-{}.txt", base, i)) >= 0).count()
    }

    /// The text with `gap` more pixels between letters (the proposal's spaced capitals); its width.
    fn spaced(c: &mut Canvas, x: usize, y: usize, s: &str, color: u32, scale: usize, gap: usize) -> usize {
        let mut at = x;
        for ch in s.chars() {
            let mut b = [0u8; 4];
            at += c.text(at, y, ch.encode_utf8(&mut b), color, scale) + gap;
        }
        at.saturating_sub(x + gap)
    }

    /// The text drawn twice, one pixel apart (the nearest the one bitmap font gets to bold letters); its width.
    fn bold(c: &mut Canvas, x: usize, y: usize, s: &str, color: u32, scale: usize) -> usize {
        c.text(x + 1, y, s, color, scale);
        c.text(x, y, s, color, scale) + 1
    }

    /// A 1-pixel frame.
    fn outline(c: &mut Canvas, x: usize, y: usize, w: usize, h: usize, color: u32) {
        c.fill(x, y, w, 1, color);
        c.fill(x, y + h - 1, w, 1, color);
        c.fill(x, y, 1, h, color);
        c.fill(x + w - 1, y, 1, h, color);
    }

    /// The hourglass mark, `w` x `h` (h even): cyan above, gold below, a bar at each end.
    fn hourglass(c: &mut Canvas, x: usize, y: usize, w: usize, h: usize) {
        let half = h / 2;
        c.fill(x, y, w, 2, pal().dim);
        c.fill(x, y + h - 2, w, 2, pal().dim);
        for r in 2..half {
            let width = (w * (half - r) / half).max(2);
            c.fill(x + (w - width) / 2, y + r, width, 1, pal().cyan);
        }
        for r in half..h - 2 {
            let width = (w * (r - half + 1) / half).max(2);
            c.fill(x + (w - width) / 2, y + r, width, 1, pal().gold);
        }
    }

    /// The dark title bar with the mark and the name (also on the loading and failed screens).
    fn title(c: &mut Canvas, right: &str) {
        c.fill(0, 0, w(), BAR, pal().panel);
        c.fill(0, BAR, w(), 1, pal().rule);
        hourglass(c, 16, 8, 16, 24);
        spaced(c, 44, 10, "KRONOS", pal().text, 2, 4);
        // P6-688: in a narrow window the note on the right gets shorter, never over the name.
        let right: String = right.chars().take(70.min(w().saturating_sub(200) / 6)).collect();
        let tw = right.chars().count() * 6;
        c.text(w().saturating_sub(16 + tw), 16, &right, pal().grey, 1);
    }

    /// P6-688: the status line cut to the chat area's width (6 px a character), its start kept, "..." at the end.
    fn fit_status(s: &str) -> String {
        let room = (w() - SIDE - 32) / 6;
        if s.chars().count() <= room {
            return String::from(s);
        }
        let mut out: String = s.chars().take(room.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }

    fn inside((x0, y0, w, h): (usize, usize, usize, usize), x: usize, y: usize) -> bool {
        (x0..x0 + w).contains(&x) && (y0..y0 + h).contains(&y)
    }

    /// What the left column says about the model.
    pub struct ModelInfo {
        pub name: String,
        pub file: String,
        pub layers: usize,
        pub emb: usize,
        pub context: usize,
        pub vocab: usize,
        /// P6-735: the SHA-256 of the model file (hex), for the names of the day's files.
        pub sum: String,
    }

    impl ModelInfo {
        /// The weights of a model of this shape (GPT-2 layout: 12·E² + 13·E per layer, the embeddings, the last norm).
        fn params(&self) -> usize {
            let e = self.emb;
            self.layers * (12 * e * e + 13 * e) + self.vocab * e + self.context * e + 2 * e
        }
    }

    pub struct Chat<'a> {
        pub hist: &'a str,
        pub info: &'a ModelInfo,
        pub input: String,
        pub status: String,
        pub asking: bool,
        pub busy: bool,
        /// The path of the model in use.
        pub model: &'a str,
        /// Ctrl+L: the list of models on the screen, their sizes as shown (read once when the list opens, RO75-2) and
        /// the row chosen in it.
        pub picking: Option<(Vec<String>, Vec<String>, usize)>,
        /// The last answer's symbols and milliseconds, shown under it.
        pub last: Option<(usize, u64)>,
        /// P6-686: how many of the newest bubbles are scrolled out under the window (0 = the newest at the bottom).
        pub scroll: usize,
        /// P6-687 (C-215 (A) item 6): while Kronos writes, the answer so far, drawn as its "KRONOS" bubble.
        pub partial: String,
        /// RO69-3: while Kronos writes, the history read and broken into lines once, at the question.
        pub held: Option<Held>,
        /// RO69-5: the exchanges whose history did not save, with the number of saved exchanges before each; they stay
        /// on the screen where they were written (not in the history on disk, so not in the next prompts either).
        pub unsaved: Vec<(usize, String, String)>,
        /// P6-735 (C-220 (A)): the day's original and corrected files.
        pub day: DayFiles,
        /// P6-735: the answers of this window written to the day's original, each with Adrian's decision (if any).
        pub review: Vec<Review>,
        /// P6-735: the answer of `review` being written again in the input ("indreapta"), if any.
        pub editing: Option<usize>,
        /// P6-735: where the last draw put the "lasa / indreapta / scoate" of each answer (for the clicks).
        pub hits: core::cell::RefCell<Vec<(usize, Act, (usize, usize, usize, usize))>>,
    }

    /// P6-735: what Adrian does with one answer.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Act {
        /// "lasa": the pair goes into the corrected file as it is.
        Keep,
        /// "indreapta": he writes the answer again; the pair goes there with his answer.
        Fix,
        /// "scoate": nothing goes there.
        Drop,
    }

    /// P6-735: one answer of this window in the day's original.
    pub struct Review {
        /// Its exchange among `Chat::turns()` (None after "Sterge conversatia": it is no longer on the screen).
        pub turn: Option<usize>,
        pub q: String,
        pub a: String,
        pub done: Option<Act>,
        /// RO84-1: the day's original file it was written to (its corrected file is the one next to it).
        pub orig: String,
    }

    /// P6-735: the words next to an answer not decided yet, and where they start right of the "KRONOS" label.
    const ACTS: [(Act, &str, usize); 3] = [(Act::Keep, "lasa", 90), (Act::Fix, "indreapta", 132), (Act::Drop, "scoate", 204)];
    /// P6-735: the longest answer written again (more than the 400 of a question: an answer can be ~450 characters).
    const MAX_FIX: usize = 2000;

    /// RO70-1: how many times a draw read the whole history from the disk while Kronos wrote (0 after a resize too).
    static BUSY_READS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

    /// P6-712: `--test-pauza-simbol MS` (0 = none, the default): the wait after each symbol, for the QEMU test only.
    /// RO75-3: at most `TEST_PAUSE_MAX_MS` (the option is capped when it is read).
    pub static TEST_PAUSE_MS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

    /// RO69-3 (hub `echipa-25/e25-revizie-os/RUNDA-5.md`, trecerea 69): the bubbles of the history while Kronos writes,
    /// for the width of the window they were broken for, so a look every 100 ms does not read the whole history again.
    pub struct Held {
        width: usize,
        turns: usize,
        bubbles: Vec<(bool, Vec<String>)>,
    }

    impl Chat<'_> {
        /// The bubbles of the history: a question and its answer each (an answer keeps its own line ends, P6-664).
        fn bubbles(turns: &[(String, String)]) -> Vec<(bool, Vec<String>)> {
            let mut bubbles = Vec::new();
            for (q, a) in turns {
                bubbles.push((true, wrap(q, chars())));
                let shown: &str = if a.is_empty() { "(fara raspuns)" } else { a };
                bubbles.push((false, shown.lines().flat_map(|part| wrap(part, chars())).collect()));
            }
            bubbles
        }

        /// The exchanges on the screen: the history on disk with the unsaved ones (RO69-5) where they were written.
        fn turns(&self) -> Vec<(String, String)> {
            let mut turns = history_turns(&read_text(self.hist));
            for (k, (at, q, a)) in self.unsaved.iter().enumerate() {
                let at = (*at + k).min(turns.len());
                turns.insert(at, (q.clone(), a.clone()));
            }
            turns
        }

        /// How many bubbles the history has now (for the scroll keys).
        fn bubble_count(&self) -> usize {
            2 * self.turns().len()
        }

        /// RO69-4: the highest useful scroll, the smallest at which no older bubble is left above (the window stays
        /// full). Counted with the room the window has when scrolled up (the "v N mai noi" line under the bubbles).
        fn scroll_top(&self) -> usize {
            let bubbles = Self::bubbles(&self.turns());
            let fit = (input_y() - 12 - 22 - (BAR + 12 + 16)) / LINE_H;
            (0..bubbles.len()).find(|&s| shown_of(&bubbles[..bubbles.len() - s], fit) == bubbles.len() - s).unwrap_or(0)
        }

        /// RO69-3: the history read once, at the question (cleared when the answer is in).
        fn hold(&mut self) {
            let turns = self.turns();
            self.held = Some(Held { width: chars(), turns: turns.len(), bubbles: Self::bubbles(&turns) });
        }

        fn side(&self, c: &mut Canvas, turns: usize) {
            c.fill(0, BAR + 1, SIDE, h() - BAR - 1, pal().panel);
            c.fill(SIDE, BAR + 1, 1, h() - BAR - 1, pal().rule);
            spaced(c, 16, BAR + 16, "MODELUL", pal().grey, 1, 2);
            let name: String = self.info.name.chars().take(19).collect();
            bold(c, 16, BAR + 32, &name, pal().text, 2);
            let m = self.info;
            let rows = [
                alloc::format!("{} straturi x {}, context {}", m.layers, m.emb, m.context),
                alloc::format!("~{} mil. greutati, vocabular {}", (m.params() + 500_000) / 1_000_000, m.vocab),
                String::from("pe procesor (placa video neatinsa)"),
            ];
            for (i, r) in rows.iter().enumerate() {
                c.text(16, BAR + 64 + i * 16, r, pal().dim, 1);
            }
            for (i, l) in wrap(&m.file, 38).iter().take(2).enumerate() {
                c.text(16, BAR + 116 + i * 14, l, pal().grey, 1);
            }
            c.text(16, BAR + 150, "alt model: Ctrl+L (lista de pe disc)", pal().grey, 1);
            c.text(16, BAR + 164, "scoate discutia: Ctrl+S", pal().grey, 1);
            c.text(16, BAR + 178, "Ctrl+D lasa, E indreapta, X scoate", pal().grey, 1);
            let y = BAR + 200;
            spaced(c, 16, y, "CONVERSATII", pal().grey, 1, 2);
            c.fill(8, y + 18, SIDE - 16, 28, pal().pick);
            c.fill(8, y + 18, 3, 28, pal().gold);
            c.text(20, y + 22, "Azi", pal().text, 2);
            c.text(64, y + 28, &alloc::format!("{} schimburi", turns), pal().dim, 1);
            let k = kept(self.hist);
            c.text(20, y + 58, &if k == 0 { String::from("Pastrate: niciuna") } else { alloc::format!("Pastrate: {}", k) }, pal().dim, 1);
            let (bx, by, bw, bh) = clear_button();
            outline(c, bx, by, bw, bh, if self.asking { pal().gold } else { pal().rule });
            let label = if self.asking { "Sigur? Apasa iar" } else { "Sterge conversatia" };
            c.text(bx + (bw.saturating_sub(label.chars().count() * 6)) / 2, by + 10, label, if self.asking { pal().gold } else { pal().dim }, 1);
        }

        pub fn draw(&self, c: &mut Canvas, win: &Window) {
            c.fill(0, 0, w(), h(), pal().bg);
            title(c, "Kronos continua text; raspunsul poate fi fara legatura");
            // RO69-3: while Kronos writes, the history held at the question (read again only after a new width).
            let fresh;
            let (turns, base): (usize, &[(bool, Vec<String>)]) = match self.held.as_ref().filter(|h| self.busy && h.width == chars()) {
                Some(h) => (h.turns, &h.bubbles),
                None => {
                    if self.busy {
                        // RO70-1: counted for the self-test (a read of the history while Kronos writes).
                        BUSY_READS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                    }
                    let t = self.turns();
                    fresh = Self::bubbles(&t);
                    (t.len(), &fresh)
                }
            };
            self.side(c, turns);
            // The bubbles, newest at the bottom: as many as fit between the bar and the input line. Each has its label
            // above it ("TU" right, "KRONOS" left in gold).
            let left = SIDE + 16;
            let right = w() - 16;
            let top = BAR + 12;
            let mut bottom = input_y() - 12;
            // Under the newest answer: its symbols and time; while Kronos works, three gold squares and "Kronos scrie...".
            if self.busy {
                for i in 0..3 {
                    c.fill(left + i * 10, bottom - 10, 6, 6, pal().gold);
                }
                c.text(left + 40, bottom - 12, "Kronos scrie...", pal().gold, 1);
                bottom -= 22;
            } else if self.scroll > 0 {
                // P6-686: scrolled up; a cyan square at the right end of this line marks it (the QEMU test looks at it).
                c.text(left, bottom - 12, &alloc::format!("v {} mai noi dedesubt (Jos: inapoi, End: la cele noi)", self.scroll), pal().link, 1);
                c.fill(right - 10, bottom - 12, 8, 8, pal().cyan);
                bottom -= 22;
            } else if let Some((n, ms)) = self.last.filter(|_| turns > 0) {
                c.text(left, bottom - 12, &alloc::format!("{} simboluri - {}.{} secunde", n, ms / 1000, (ms % 1000) / 100), pal().grey, 1);
                bottom -= 22;
            }
            let mut extra = Vec::new();
            if self.busy {
                if let Some(q) = Some(self.input.trim()).filter(|q| !q.is_empty()) {
                    extra.push((true, wrap(q, chars())));
                }
                let part = self.partial.trim();
                if !part.is_empty() {
                    extra.push((false, part.lines().flat_map(|l| wrap(l, chars())).collect()));
                }
            }
            let total = base.len() + extra.len();
            // C215-2 in rows of LINE_H: a bubble takes its lines + BUBBLE_EXTRA; the newest one, taller than the room by
            // itself, shows its last lines.
            // P6-686: scrolled up, the newest `scroll` bubbles stay under the window (none while Kronos writes).
            // The bubbles start 16 px lower than the list of models, for the "older above" line (the same 19 rows fit).
            let fit = (bottom - (top + 16)) / LINE_H;
            let mut drawn = 0;
            let mut y = bottom;
            let skipped = if self.busy { 0 } else { self.scroll.min(total.saturating_sub(1)) };
            let mut shown = 0;
            self.hits.borrow_mut().clear();
            let all: Vec<&(bool, Vec<String>)> = base.iter().chain(extra.iter()).collect();
            for (i, (mine, lines)) in all.into_iter().enumerate().rev().skip(skipped) {
                let Some(skip) = bubble_skip(lines.len() + BUBBLE_EXTRA, drawn, fit) else { break };
                shown += 1;
                let lines = &lines[skip.min(lines.len().saturating_sub(1))..];
                drawn += lines.len() + BUBBLE_EXTRA;
                let h = lines.len() * LINE_H + 8;
                y -= h;
                let wid = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) * 12 + 20;
                let x = if *mine { right - wid } else { left };
                if *mine {
                    c.fill(x, y, wid, h, pal().pick);
                } else {
                    c.fill(x, y, wid, h, pal().panel2);
                    outline(c, x, y, wid, h, pal().rule);
                }
                for (k, l) in lines.iter().enumerate() {
                    c.text(x + 10, y + 6 + k * LINE_H, l, pal().text, 2);
                }
                y -= 14;
                if *mine {
                    spaced(c, right - 14, y, "TU", pal().grey, 1, 2);
                } else {
                    spaced(c, x, y, "KRONOS", pal().gold, 1, 2);
                    // P6-735: right of the label, what Adrian can do with this answer, or what he did.
                    let r = (i < base.len()).then_some(i / 2).and_then(|t| self.review.iter().position(|r| r.turn == Some(t)));
                    if let Some(k) = r {
                        self.marks(c, k, x, y);
                    }
                }
                y -= 10;
            }
            let older = total - skipped - shown;
            if older > 0 && self.picking.is_none() {
                // P6-686: older bubbles above; Up brings them down.
                c.text(left, top, &alloc::format!("^ {} mai vechi deasupra (Sus: urca, Home: la inceput)", older), pal().link, 1);
            }
            if turns == 0 && !self.busy {
                // P6-688: on as many lines as the chat area's width needs.
                for (i, l) in wrap("Scrie o intrebare si apasa Enter sau Trimite.", (right - left) / 12).iter().enumerate() {
                    c.text(left, top + 20 + i * LINE_H, l, pal().dim, 2);
                }
            }
            if let Some((models, sizes, at)) = &self.picking {
                // The list of models, over the bubbles: pick_rows() rows at a time, the chosen one always among them.
                c.fill(left - 4, top, right - left + 8, input_y() - 12 - top, pal().panel2);
                outline(c, left - 4, top, right - left + 8, input_y() - 12 - top, pal().rule);
                spaced(c, left + 6, top + 8, "ALEGE MODELUL", pal().gold, 1, 2);
                let first = pick_first(*at);
                for (row, path) in models.iter().enumerate().skip(first).take(pick_rows()) {
                    let y = PICK_Y + (row - first) * 16;
                    if row == *at {
                        c.fill(left, y - 3, right - left, 16, pal().pick);
                        c.fill(left, y - 3, 3, 16, pal().gold);
                    }
                    // RO65-2 (P6-679): the end of the path, so that it and "  (in folosinta)" (16 characters) stay
                    // inside the panel, 6 px a character from left + 10.
                    // P6-711: the size at the right end of the row (as many characters fewer for the path, and 2 between).
                    // RO75-2 (hub e25-revizie-os T75): the size read once in open_list, not a `stat` per row at every draw.
                    let size = &sizes[row];
                    let size_x = right - 10 - size.len() * 6;
                    if !size.is_empty() {
                        c.text(size_x, y, size, if row == *at { pal().text } else { pal().dim }, 1);
                    }
                    let used = path == self.model;
                    // RO75-1 (hub e25-revizie-os T75): the path ends 2 characters (12 px) left of where the size starts;
                    // counted from `right` it ran up to 2 px from the size (the size sits 10 px in from `right`).
                    let fits = if size.is_empty() { (right - left - 10) / 6 } else { size_x.saturating_sub(left + 10 + 12) / 6 };
                    let keep = if used { fits.saturating_sub(16) } else { fits.min(96) };
                    let chars: Vec<char> = path.chars().collect();
                    let tail: String = chars[chars.len().saturating_sub(keep)..].iter().collect();
                    let label = if used { alloc::format!("{}  (in folosinta)", tail) } else { tail };
                    c.text(left + 10, y, &label, if row == *at { pal().text } else { pal().dim }, 1);
                }
            }
            // The input: a cyan frame, ">" and the end of what was typed, a cursor; "Trimite" beside it.
            let iw = send_button().0 - 12 - left;
            c.fill(left, input_y(), iw, INPUT_H, pal().panel);
            outline(c, left, input_y(), iw, INPUT_H, pal().cyan);
            c.text(left + 10, input_y() + 8, ">", pal().cyan, 2);
            let room = (iw - 48) / 12;
            // RO65-1 (P6-679): while Kronos answers, the question is already its "TU" bubble; the input line shows empty.
            let shown: Vec<char> = if self.busy { Vec::new() } else { self.input.chars().collect() };
            let from = shown.len().saturating_sub(room);
            let tail: String = shown[from..].iter().collect();
            let w = c.text(left + 34, input_y() + 8, &tail, pal().text, 2);
            if !self.busy {
                c.fill(left + 34 + w, input_y() + 6, 2, 24, pal().cyan);
            }
            let (sx, sy, sw, sh) = send_button();
            c.fill(sx, sy, sw, sh, if self.busy { pal().rule } else { pal().cyan });
            bold(c, sx + (sw - 7 * 12) / 2, sy + 8, "Trimite", pal().bg, 2);
            // The last line: what happened (or the keys).
            c.text(left, status_y(), &fit_status(&self.status), pal().grey, 1);
            win.present_all(c);
        }

        /// Only the status line: while an answer is being written (`draw` reads the whole history from the disk).
        pub fn draw_status(&self, c: &mut Canvas, win: &Window) {
            c.fill(SIDE + 1, status_y() - 2, w() - SIDE - 1, h() - status_y() + 2, pal().bg);
            c.text(SIDE + 16, status_y(), &fit_status(&self.status), pal().grey, 1);
            win.present_all(c);
        }

        /// P6-735: right of an answer's "KRONOS" label (at `x`, `y`): "lasa  indreapta  scoate" in blue while it is not
        /// decided (each remembered for the clicks), what he decided in grey after, "se indreapta..." while he writes.
        fn marks(&self, c: &mut Canvas, k: usize, x: usize, y: usize) {
            let r = &self.review[k];
            match r.done {
                Some(done) => {
                    let said = match done {
                        Act::Keep => "lasat (in fisierul indreptat)",
                        Act::Fix => "indreptat de tine",
                        Act::Drop => "scos (nu intra)",
                    };
                    c.text(x + ACTS[0].2, y, said, pal().grey, 1);
                }
                None if self.editing == Some(k) => {
                    c.text(x + ACTS[0].2, y, "se indreapta: scrie raspunsul jos, Enter", pal().gold, 1);
                }
                None if !self.busy => {
                    for (act, word, dx) in ACTS {
                        c.text(x + dx, y, word, pal().link, 1);
                        c.fill(x + dx, y + 10, word.len() * 6 - 1, 1, pal().link);
                        self.hits.borrow_mut().push((k, act, (x + dx - 4, y - 4, word.len() * 6 + 8, 18)));
                    }
                }
                None => {}
            }
        }

        /// P6-735: the answer of `review` a click at (x, y) falls on, and what it asks.
        pub fn hit(&self, x: usize, y: usize) -> Option<(usize, Act)> {
            self.hits.borrow().iter().find(|(_, _, b)| inside(*b, x, y)).map(|(k, a, _)| (*k, *a))
        }

        /// P6-735: the oldest answer of this window not decided yet (the keys Ctrl+D / Ctrl+E / Ctrl+X work on it).
        pub fn undecided(&self) -> Option<usize> {
            self.review.iter().position(|r| r.done.is_none() && r.turn.is_some())
        }

        /// RO84-5: the answers of this window nobody decided (they stay only in the original file); one line in the
        /// report when the window closes, so none is lost without a word.
        pub fn report_undecided(&self) {
            let left = self.review.iter().filter(|r| r.done.is_none()).count();
            if left > 0 {
                println!("kronos: fereastra: la inchidere {} raspunsuri nehotarate din {} (raman doar in original, RO84-5)", left, self.review.len());
            }
        }

        /// P6-735: an answer Kronos just gave (exchange `turn` of `turns()`) goes into the day's original file.
        pub fn record(&mut self, turn: usize, q: &str, a: &str) -> Result<String, String> {
            let path = self.day.add(Kind::Original, q, a)?;
            self.review.push(Review { turn: Some(turn), q: String::from(q), a: String::from(a), done: None, orig: path.clone() });
            Ok(path)
        }

        /// P6-735: "lasa", "indreapta" or "scoate" on answer `k`. "indreapta" puts the answer in the input to be
        /// written again (`fixed` ends it); the other two are done at once.
        pub fn act(&mut self, k: usize, act: Act) {
            self.asking = false;
            if self.editing.is_some() {
                self.status = String::from("intai termina indreptarea: Enter o pastreaza, Esc renunta");
                return;
            }
            let Some(r) = self.review.get(k).filter(|r| r.done.is_none()) else { return };
            let q: String = r.q.chars().take(40).collect();
            let n = k + 1;
            let of = self.review.len();
            match act {
                Act::Keep => match self.day.add_beside(&self.review[k].orig.clone(), &self.review[k].q.clone(), &self.review[k].a.clone()) {
                    Ok(path) => {
                        self.review[k].done = Some(Act::Keep);
                        self.status = alloc::format!("lasat: raspunsul la \"{}\" e in {}", q, path);
                        println!("kronos: fereastra: indreptare: lasat raspunsul {} din {} ({})", n, of, path);
                    }
                    Err(e) => self.status = alloc::format!("NU s-a scris in fisierul indreptat: {}", e),
                },
                // RO84-3 (the hub's `biblioteca/retete/chat-kronos/RETETA.md` §7 (a)): "scoate" writes the pair with an empty
                // `Răspuns:` (FORMA.md: "scoasa prin raspuns gol"), so a missing pair means "not decided", not "removed".
                Act::Drop => match self.day.add_beside(&self.review[k].orig.clone(), &self.review[k].q.clone(), "") {
                    Ok(path) => {
                        self.review[k].done = Some(Act::Drop);
                        self.status = alloc::format!("scos: raspunsul la \"{}\" e in {} cu raspunsul gol (nu intra in raft)", q, path);
                        println!("kronos: fereastra: indreptare: scos raspunsul {} din {} ({})", n, of, path);
                    }
                    Err(e) => self.status = alloc::format!("NU s-a scris in fisierul indreptat: {}", e),
                },
                Act::Fix => {
                    self.editing = Some(k);
                    self.input = self.review[k].a.replace('\n', " ");
                    self.scroll = 0;
                    self.status = String::from("rescrie raspunsul si apasa Enter (Ctrl+U: goleste randul, Esc: renunta)");
                    println!("kronos: fereastra: indreptare: rescriu raspunsul {} din {}", n, of);
                }
            }
        }

        /// P6-735: Enter while an answer is written again: his answer goes into the corrected file.
        pub fn fixed(&mut self) {
            let Some(k) = self.editing else { return };
            let text = String::from(self.input.trim());
            if text.is_empty() {
                self.status = String::from("raspunsul e gol: scrie-l, sau Esc (ori \"scoate\" daca nu-l vrei deloc)");
                return;
            }
            let q = self.review[k].q.clone();
            let orig = self.review[k].orig.clone();
            match self.day.add_beside(&orig, &q, &text) {
                Ok(path) => {
                    self.review[k].done = Some(Act::Fix);
                    self.editing = None;
                    self.input.clear();
                    let short: String = q.chars().take(40).collect();
                    self.status = alloc::format!("indreptat: raspunsul tau la \"{}\" e in {}", short, path);
                    println!("kronos: fereastra: indreptare: indreptat raspunsul {} din {} ({})", k + 1, self.review.len(), path);
                }
                Err(e) => self.status = alloc::format!("NU s-a scris in fisierul indreptat: {}", e),
            }
        }

        /// The second press of "Sterge conversatia": the history goes aside.
        pub fn clear(&mut self) {
            self.asking = false;
            self.last = None;
            self.scroll = 0;
            self.unsaved.clear();
            // P6-735: the answers go off the screen (an undecided one stays out of the corrected file); what Kronos
            // says next is a new discussion in the day's files (an empty line before it).
            for r in self.review.iter_mut() {
                r.turn = None;
            }
            if self.editing.take().is_some() {
                self.input.clear();
            }
            self.day.new_discussion();
            if cyber_user::stat(self.hist) < 0 {
                self.status = String::from("conversatia e deja goala");
                return;
            }
            let to = aside_name(self.hist);
            let r = cyber_user::rename(self.hist, &to);
            self.status = if r < 0 {
                alloc::format!("nu pot muta istoricul: {}", cyber_user::error_text(r))
            } else {
                alloc::format!("conversatie noua; cea veche e in {}", to)
            };
            println!("kronos: fereastra: {}", self.status);
        }
    }

    /// P6-688: the pixels of the window, room for the whole screen (taken once, when the window opens).
    static mut PIXELS: (*mut u32, usize) = (core::ptr::null_mut(), 0);

    /// A canvas of the window's size now over `PIXELS`. The caller drops the canvas it had before (`resized`).
    fn canvas() -> Canvas<'static> {
        // SAFETY: PIXELS is written once in `open` (a leaked allocation of `len` values, never freed) before any call
        // here; one window per program, and `resized` lets go of the old canvas before it takes the new one, so this
        // is the only live reference to the pixels.
        let (ptr, len) = unsafe { *core::ptr::addr_of!(PIXELS) };
        let n = (w() * h()).min(len);
        Canvas::new(w(), h(), unsafe { core::slice::from_raw_parts_mut(ptr, n) })
    }

    pub fn open() -> Result<(Window, Canvas<'static>), i64> {
        let win = Window::open_resizable("Kronos", W0, H0)?;
        let light = cyber_user::tema::current().0;
        LIGHT_ON.store(light, core::sync::atomic::Ordering::Relaxed);
        if light {
            println!("kronos: fereastra: tema luminoasa");
        }
        let (sw, sh) = cyber_user::screen_size().unwrap_or((W0, H0));
        let buf: &'static mut [u32] = alloc::vec![0u32; sw.max(W0) * sh.max(H0)].leak();
        // SAFETY: written once here, before the first `canvas()`; read only by `canvas()` and `resized`.
        unsafe { *core::ptr::addr_of_mut!(PIXELS) = (buf.as_mut_ptr(), buf.len()) };
        Ok((win, canvas()))
    }

    /// P6-688 (C-215 (A) item 5): the window was maximized, restored or resized by its corner: the new size (kept within
    /// the pixels taken at the start), a canvas of that size; the caller draws again.
    pub fn resized(win: &mut Window, c: &mut Canvas<'static>, nw: usize, nh: usize) {
        // SAFETY: only reads the length written once in `open`.
        let len = unsafe { (*core::ptr::addr_of!(PIXELS)).1 };
        let nh = nh.min(len / nw.max(1)).max(1);
        if (nw, nh) == (w(), h()) {
            return;
        }
        *c = Canvas::new(0, 0, &mut []);
        SIZE_W.store(nw, core::sync::atomic::Ordering::Relaxed);
        SIZE_H.store(nh, core::sync::atomic::Ordering::Relaxed);
        win.width = nw;
        win.height = nh;
        *c = canvas();
        println!("kronos: fereastra: marime noua {} x {}", nw, nh);
    }

    pub fn loading(win: &Window, c: &mut Canvas, what: &str) {
        c.fill(0, 0, w(), h(), pal().bg);
        title(c, "");
        c.text(SIDE + 16, BAR + 40, what, pal().dim, 2);
        win.present_all(c);
    }

    /// P6-566: Kronos stopped before the conversation: the window says why and waits for Esc.
    pub fn failed(mut win: Window, mut c: Canvas<'static>, code: i64, reason: &str) {
        let draw = |c: &mut Canvas, win: &Window| {
            c.fill(0, 0, w(), h(), pal().bg);
            title(c, "");
            bold(c, 16, BAR + 20, "Kronos nu a pornit", pal().gold, 2);
            for (i, line) in wrap(super::stopped_short(code), (w() - 32) / 12).iter().enumerate() {
                c.text(16, BAR + 60 + i * 26, line, pal().text, 2);
            }
            for (i, line) in wrap(reason, (w() - 32) / 6).iter().take(8).enumerate() {
                c.text(16, BAR + 200 + i * 16, line, pal().dim, 1);
            }
            c.text(16, h() - 34, "Esc: inchide", pal().grey, 2);
            win.present_all(c);
        };
        draw(&mut c, &win);
        println!("kronos: fereastra: Kronos nu a pornit (cod {}), motivul e pe ecran", code);
        while let Some(e) = win.wait_event() {
            match e {
                Event::Key('\u{1b}') => break,
                Event::Resize { w, h } => {
                    resized(&mut win, &mut c, w, h);
                    draw(&mut c, &win);
                }
                _ => {}
            }
        }
    }

    /// Ctrl+L (and `--fereastra-modele`, P6-678): the list of the models on the screen, the one in use chosen.
    fn open_list(chat: &mut Chat, dir: &str) {
        chat.asking = false;
        let models = model_list(dir);
        if models.is_empty() {
            chat.status = String::from("niciun model (.kgr) gasit pe disc sau pe stick");
        } else {
            let at = models.iter().position(|p| p == chat.model).unwrap_or(0);
            println!("kronos: fereastra: lista de modele: {} gasite", models.len());
            let sizes: Vec<String> = models.iter().map(|p| size_label(cyber_user::stat(p))).collect();
            for (i, (p, s)) in models.iter().zip(&sizes).enumerate() {
                println!("kronos: fereastra: in lista {}: {} ({})", i + 1, p, s);
            }
            chat.status = String::from("Sus / Jos / rotita: alege   Enter sau clic pe cel ales: deschide   Esc: inapoi");
            chat.picking = Some((models, sizes, at));
        }
    }

    /// `dir` = the folder of the models (for the list), `model` = the path of the one in use; `list` = open with the list
    /// of models on the screen (`--fereastra-modele`, the menu's "Modele Kronos").
    pub fn run(mut win: Window, mut c: Canvas<'static>, m: &mut Model, tok: &Tokenizer, hist: &str, n: usize, context: usize, info: &ModelInfo, dir: &str, model: &str, list: bool) -> i64 {
        let mut chat = Chat { hist, info, input: String::new(), status: String::from(HELP), asking: false, busy: false, model, picking: None, last: None, scroll: 0, partial: String::new(), held: None, unsaved: Vec::new(), day: DayFiles::new(hist, model, &info.sum), review: Vec::new(), editing: None, hits: core::cell::RefCell::new(Vec::new()) };
        println!("kronos: fereastra de conversatie cu {} (istoric {})", info.name, hist);
        if list {
            open_list(&mut chat, dir);
        }
        chat.draw(&mut c, &win);
        while let Some(e) = win.wait_event() {
            if let Event::Resize { w, h } = e {
                resized(&mut win, &mut c, w, h);
                chat.draw(&mut c, &win);
                continue;
            }
            if let Some((models, sizes, mut at)) = chat.picking.take() {
                // The list of models is on the screen: the keys are its own until Enter or Esc.
                // P6-711: a click on a row chooses that model; a click on the chosen one opens it, as Enter.
                let clicked = match e {
                    Event::Click { x, y, buttons } if buttons & 1 != 0 => Some(pick_at(x, y, at, models.len())),
                    _ => None,
                };
                let open = matches!(e, Event::Key('\n')) || clicked == Some(Some(at));
                if let Some(Some(k)) = clicked.filter(|_| !open) {
                    at = k;
                    println!("kronos: fereastra: lista: clic pe {} din {}", at + 1, models.len());
                    chat.picking = Some((models, sizes, at));
                    chat.draw(&mut c, &win);
                    continue;
                }
                if let Event::Wheel { notches, .. } = e {
                    let to = pick_wheel(at, notches, models.len());
                    if to != at {
                        println!("kronos: fereastra: lista: rotita la {} din {}", to + 1, models.len());
                    }
                    chat.picking = Some((models, sizes, to));
                    chat.draw(&mut c, &win);
                    continue;
                }
                match e {
                    Event::Key('\u{1b}') => chat.status = String::from(HELP),
                    _ if open && models[at] == model => chat.status = String::from("acelasi model: ramane fereastra aceasta"),
                    _ if open => {
                        // The model taken when nothing is chosen opens the usual way (the usual history).
                        let usual = default_model(dir).is_some_and(|(p, _)| p == models[at]);
                        let arg = if usual { String::from("--fereastra") } else { alloc::format!("--fereastra={}", models[at]) };
                        let r = cyber_user::spawn_with("/bin/kronos", &arg);
                        if r >= 0 {
                            println!("kronos: fereastra: model ales din lista: {} (fereastra noua; aceasta se inchide)", models[at]);
                            chat.report_undecided();
                            return 0;
                        }
                        chat.status = alloc::format!("nu pot porni Kronos cu {}: {}", model_file(&models[at]), cyber_user::error_text(r));
                    }
                    other => {
                        match other {
                            Event::Key(cyber_user::gfx::KEY_UP) => at = at.saturating_sub(1),
                            Event::Key(cyber_user::gfx::KEY_DOWN) => at = (at + 1).min(models.len() - 1),
                            _ => {}
                        }
                        chat.picking = Some((models, sizes, at));
                    }
                }
                chat.draw(&mut c, &win);
                continue;
            }
            // "Trimite" does what Enter does (P6-660).
            let send = match e {
                Event::Key('\n') => true,
                Event::Click { x, y, buttons } if buttons & 1 != 0 && inside(send_button(), x, y) => true,
                _ => false,
            };
            if send && chat.editing.is_some() {
                // P6-735: Enter while an answer is written again keeps Adrian's answer; nothing is asked.
                chat.fixed();
                chat.draw(&mut c, &win);
                continue;
            }
            if send {
                let q = String::from(chat.input.trim());
                if q.is_empty() {
                    continue;
                }
                chat.asking = false;
                chat.busy = true;
                chat.hold();
                BUSY_READS.store(0, core::sync::atomic::Ordering::Relaxed);
                let mut resizes = 0usize;
                chat.status = String::from("Kronos se gandeste...");
                chat.draw(&mut c, &win);
                // Between tokens: Esc (or the window closed) stops the answer; anything else typed meanwhile is
                // dropped, so an impatient Enter does not start a second question. The status line counts the tokens.
                // RO56-3 (hub `echipa-25/e25-revizie-os/RUNDA-5.md`): a look costs up to one tick of the clock (10 ms;
                // `wait_event_for(1)` waits for the next one), so at most one look every `LOOK_MS`.
                // P6-687 (C-215 (A) item 6): the answer appears as it is written: the whole window is drawn again with the
                // text so far at the first symbol and then at each look (no event look at the first one).
                let started = now_ms();
                let mut looked = started;
                let mut tick = |count: usize, so_far: &str| {
                    let pause = TEST_PAUSE_MS.load(core::sync::atomic::Ordering::Relaxed);
                    if pause > 0 {
                        cyber_user::sleep_ms(pause);
                    }
                    let now = now_ms();
                    if count == 1 {
                        chat.partial = String::from(so_far);
                        chat.status = String::from("Kronos scrie... (Esc: opreste)");
                        chat.draw(&mut c, &win);
                        println!("kronos: fereastra: raspunsul apare pe parcurs (primul simbol dupa {} ms)", now.saturating_sub(started));
                        return false;
                    }
                    if now.saturating_sub(looked) < LOOK_MS {
                        return false;
                    }
                    looked = now;
                    let mut stop = false;
                    let mut new_size = false;
                    loop {
                        match win.wait_event_for(1) {
                            Ok(Some(Event::Key('\u{1b}'))) | Err(()) => stop = true,
                            // P6-688: the window can change size while Kronos writes; it is drawn again at once.
                            Ok(Some(Event::Resize { w, h })) => {
                                resized(&mut win, &mut c, w, h);
                                // RO70-1: the held history broken again for the new width (once), not read every look.
                                chat.hold();
                                resizes += 1;
                                new_size = true;
                            }
                            Ok(Some(_)) => {}
                            Ok(None) => break,
                        }
                        if stop {
                            break;
                        }
                    }
                    if !stop {
                        chat.status = alloc::format!("Kronos scrie... {} simboluri (Esc: opreste)", count);
                        if so_far != chat.partial || new_size {
                            chat.partial = String::from(so_far);
                            chat.draw(&mut c, &win);
                        } else {
                            chat.draw_status(&mut c, &win);
                        }
                    }
                    stop
                };
                let answer = answer_one(m, tok, hist, &q, n, context, ANSWER_LINES, &mut tick);
                let mut kept_error: Option<String> = None;
                match answer {
                    Ok(a) => {
                        println!("kronos: fereastra: Kronos: {}", a.text.replace('\n', " / "));
                        if a.cut > 0 {
                            println!("kronos: fereastra: raspunsul ajuns la {} simboluri, oprit la ultima propozitie intreaga ({} octeti taiati)", a.tokens, a.cut);
                        }
                        chat.input.clear();
                        chat.last = Some((a.tokens, a.ms));
                        chat.scroll = 0;
                        if a.save_error.is_some() {
                            // RO69-5: the answer seen growing stays on the screen, under the history that did save.
                            let at = history_turns(&read_text(hist)).len();
                            chat.unsaved.push((at, q.clone(), a.text.clone()));
                        }
                        // P6-735 (C-220 (A) step 1): the pair goes into the day's original file by itself.
                        let turn = chat.turns().len().saturating_sub(1);
                        kept_error = match chat.record(turn, &q, &a.text) {
                            Ok(path) => {
                                if chat.review.len() == 1 {
                                    println!("kronos: fereastra: originalul zilei: {}", path);
                                }
                                None
                            }
                            Err(e) => {
                                println!("kronos: fereastra: originalul NU s-a scris: {}", e);
                                Some(e)
                            }
                        };
                        chat.status = match (a.save_error, a.stopped) {
                            (Some(e), _) => alloc::format!("istoricul NU s-a salvat: {}", e),
                            (None, true) => alloc::format!("oprit din Esc dupa {} simboluri; ce a scris ramane", a.tokens),
                            (None, false) if a.cut > 0 => alloc::format!("{} simboluri in {} ms, oprit la ultima propozitie intreaga", a.tokens, a.ms),
                            (None, false) => alloc::format!("{} simboluri in {} ms ({} schimburi vechi in prompt)", a.tokens, a.ms, a.used),
                        };
                    }
                    Err(e) => chat.status = e,
                }
                if let Some(e) = kept_error.take() {
                    chat.status = alloc::format!("{}; originalul zilei NU s-a scris: {}", chat.status, e);
                }
                if resizes > 0 {
                    let reads = BUSY_READS.load(core::sync::atomic::Ordering::Relaxed);
                    println!("kronos: fereastra: {} schimbari de marime cat a scris, istoricul recitit in desen de {} ori (RO70-1)", resizes, reads);
                }
                chat.busy = false;
                chat.held = None;
                chat.partial.clear();
                chat.draw(&mut c, &win);
                continue;
            }
            match e {
                Event::Key(k @ (cyber_user::gfx::KEY_UP | cyber_user::gfx::KEY_DOWN | cyber_user::gfx::KEY_HOME | cyber_user::gfx::KEY_END)) => {
                    let count = chat.bubble_count();
                    let to = scrolled(chat.scroll, k, chat.scroll_top());
                    if to != chat.scroll {
                        chat.scroll = to;
                        if to == 0 {
                            println!("kronos: fereastra: istoricul inapoi la cele noi");
                        } else if k == cyber_user::gfx::KEY_HOME {
                            println!("kronos: fereastra: istoricul la inceput: {} bule mai sus din {}, cele mai vechi umplu fereastra (RO69-4)", to, count);
                        } else {
                            println!("kronos: fereastra: istoricul urcat: {} bule mai sus din {}", to, count);
                        }
                    }
                }
                Event::Wheel { notches, .. } => {
                    let to = wheeled(chat.scroll, notches, chat.scroll_top());
                    if to != chat.scroll {
                        chat.scroll = to;
                        if to == 0 {
                            println!("kronos: fereastra: istoricul inapoi la cele noi (rotita)");
                        } else {
                            println!("kronos: fereastra: rotita: {} bule mai sus din {}", to, chat.bubble_count());
                        }
                    }
                }
                Event::Ctrl('l') if chat.editing.is_some() => {
                    // RO84-5: another model closes this window; the answer being written again would be lost.
                    chat.status = String::from("intai termina indreptarea: Enter o pastreaza, Esc renunta");
                    println!("kronos: fereastra: lista: intai termina indreptarea (RO84-5)");
                }
                Event::Ctrl('l') => open_list(&mut chat, dir),
                Event::Key('\u{1b}') if chat.editing.is_some() => {
                    // P6-735: Esc while an answer is written again gives it up; the answer stays undecided.
                    chat.editing = None;
                    chat.input.clear();
                    chat.status = String::from("indreptarea lasata; raspunsul ramane nehotarat");
                    println!("kronos: fereastra: indreptare: renuntat");
                }
                Event::Key('\u{1b}') => break,
                Event::Key('\u{8}') => {
                    chat.input.pop();
                }
                Event::Ctrl('u') if chat.editing.is_some() => chat.input.clear(),
                Event::Ctrl(k @ ('d' | 'e' | 'x')) => {
                    // P6-735: the keys work on the oldest answer of this window not decided yet.
                    let act = match k {
                        'd' => Act::Keep,
                        'e' => Act::Fix,
                        _ => Act::Drop,
                    };
                    match chat.undecided() {
                        Some(i) => chat.act(i, act),
                        None if chat.editing.is_some() => chat.status = String::from("intai termina indreptarea: Enter o pastreaza, Esc renunta"),
                        None => chat.status = String::from("niciun raspuns de hotarat in fereastra aceasta"),
                    }
                }
                Event::Ctrl('s') => {
                    chat.asking = false;
                    chat.status = match export_history(hist) {
                        Ok((to, pairs)) => alloc::format!("discutia scoasa: {} ({} perechi)", to, pairs),
                        Err(e) => alloc::format!("discutia NU a fost scoasa: {}", e),
                    };
                    println!("kronos: fereastra: {}", chat.status);
                }
                Event::Key(ch) if !ch.is_control() && (ch as u32) < 0xF700 && chat.input.chars().count() < if chat.editing.is_some() { MAX_FIX } else { MAX_INPUT } => {
                    chat.input.push(ch);
                    chat.asking = false;
                }
                Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                    if let Some((k, act)) = chat.hit(x, y) {
                        println!("kronos: fereastra: indreptare: clic pe \"{}\"", match act { Act::Keep => "lasa", Act::Fix => "indreapta", Act::Drop => "scoate" });
                        chat.act(k, act);
                    } else if inside(clear_button(), x, y) {
                        if chat.asking {
                            chat.clear();
                        } else {
                            chat.asking = true;
                            chat.status = String::from("Sigur? Conversatia se muta deoparte (nu se pierde).");
                        }
                    } else {
                        chat.asking = false;
                    }
                }
                _ => {}
            }
            chat.draw(&mut c, &win);
        }
        chat.report_undecided();
        println!("kronos: fereastra inchisa; istoricul in {}", hist);
        0
    }
}

const ASK_Q: &str = "Intrebare: ";
const ASK_A: &str = "Raspuns: ";
/// The labels of the exported conversation (`--scoate`): for people and for the hub's `compara_chat`, with diacritics.
/// The history and the prompt keep `ASK_Q` / `ASK_A`.
const OUT_Q: &str = "Întrebare: ";
const OUT_A: &str = "Răspuns: ";
const OUT_MAX: usize = 10_000;
/// The window's answer when `--n` is not given: 128 tokens = four times the old 32. Why 128: about 2 s on the
/// processor at the ~73 tokens/s of the hub's measurement for #513 (a CALCULATION, not measured in the window), and
/// about 450 characters = ~10 bubble lines of 46, under the 15 that fit in the window.
const ANSWER_N: usize = 128;
/// The window's answer: at most this many lines of the model's text (each can wrap into several bubble lines).
const ANSWER_LINES: usize = 8;
/// RO56-3: the most time between two looks at the keys while an answer is written (Esc answers within it).
const LOOK_MS: u64 = 100;

// ---- P6-148 (C-158 point 10, C-161 point 5): Kronos's exam in the OS, on the CPU --------------------------------
//
// Written from Kronos's description (hub `integrare/kronos/FISA_ANTRENARE.md`, section 5; the exam's rules as Kronos
// runs them): the text = the first N characters of the file (newlines read as "\n"), cut after the last whole text
// (`<|endoftext|>`) if that is past the middle, else after the last line end; bits = log2(vocabulary) for the first
// token + the cross-entropy of every next token, in windows of `context` tokens starting at 0, context, 2·context, …
// (each window starts with nothing before it; the last one may be shorter); bpb = bits / UTF-8 bytes. Plus how many
// tokens the most likely guess got right and how many bytes those tokens hold.

const LN2: f64 = 0.693_147_180_559_945_3;
const SEPARATOR: &str = "<|endoftext|>";

/// Natural logarithm (f64, no_std): x = m·2^e with m in [√½, √2), ln m by the atanh series.
fn ln64(x: f64) -> f64 {
    if !(x > 0.0) {
        return f64::NEG_INFINITY;
    }
    let bits = x.to_bits();
    let mut e = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | (1023u64 << 52));
    if m > core::f64::consts::SQRT_2 {
        m /= 2.0;
        e += 1;
    }
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let (mut term, mut sum) = (s, 0.0);
    let mut k = 1.0;
    while k < 60.0 {
        sum += term / k;
        term *= s2;
        k += 2.0;
    }
    2.0 * sum + e as f64 * LN2
}

/// e^x (f64, no_std): x = k·ln2 + r, |r| ≤ ln2/2, e^r by its series, then ·2^k.
fn exp64(x: f64) -> f64 {
    if x < -745.0 {
        return 0.0;
    }
    if x > 709.0 {
        return f64::INFINITY;
    }
    let q = x / LN2;
    let k = (if q < 0.0 { q - 0.5 } else { q + 0.5 }) as i64;
    let r = x - k as f64 * LN2;
    let (mut term, mut sum) = (1.0, 1.0);
    for i in 1..24 {
        term *= r / i as f64;
        sum += term;
    }
    let pow2 = |k: i64| f64::from_bits(((k + 1023) as u64) << 52);
    if k < -1000 {
        sum * pow2(-1000) * pow2(k + 1000)
    } else {
        sum * pow2(k)
    }
}

/// The exam's piece of text (as Kronos's `inceput_de_text`): newlines as "\n", at most `chars` characters, cut after
/// the last whole text if that is past the middle, else after the last line end.
fn exam_text(raw: &str, chars: usize) -> String {
    let norm = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut cut = norm.len();
    for (n, (i, _)) in norm.char_indices().enumerate() {
        if n == chars {
            cut = i;
            break;
        }
    }
    if cut == norm.len() {
        return norm;
    }
    let head = &norm[..cut];
    if let Some(b) = head.rfind(SEPARATOR)
        && head[..b].chars().count() > chars / 2
    {
        return String::from(&head[..b]);
    }
    match head.rfind('\n') {
        Some(b) => String::from(&head[..b + 1]),
        None => String::from(head),
    }
}

/// P6-450: Kronos's `examen_bpb` piece (`date.text_validare()[: max_caractere]`, the text read by Python with its
/// newlines): newlines as "\n", the first `chars` characters as they are, no cut at a whole text or a line.
fn exam_prefix(raw: &str, chars: usize) -> String {
    let norm = raw.replace("\r\n", "\n").replace('\r', "\n");
    match norm.char_indices().nth(chars) {
        Some((i, _)) => String::from(&norm[..i]),
        None => norm,
    }
}

/// How an exam takes its piece of the text.
#[derive(Clone, Copy, PartialEq)]
enum Cut {
    /// Kronos's `inceput_de_text` (the Romanian group and the witnesses).
    Whole,
    /// Kronos's `examen_bpb`: the first characters as they are.
    Prefix,
}

/// The nats of every next token in `row`-major logits (`n` positions), the guesses, and the bytes of the guessed ones.
struct ExamCount {
    nats: f64,
    correct: usize,
    counted: usize,
    bytes_hit: usize,
    bytes_counted: usize,
}

fn exam_positions(l: &[f32], vocab: usize, targets: &[u32], tok: &Tokenizer, c: &mut ExamCount, per_pos: Option<&mut Vec<f64>>) {
    let mut per = per_pos;
    for (i, &y) in targets.iter().enumerate() {
        let row = &l[i * vocab..(i + 1) * vocab];
        let max = row.iter().fold(f32::NEG_INFINITY, |a, &b| if b > a { b } else { a }) as f64;
        let sum: f64 = row.iter().map(|&v| exp64(v as f64 - max)).sum();
        let nat = max + ln64(sum) - row[y as usize] as f64;
        c.nats += nat;
        if let Some(v) = per.as_deref_mut() {
            v.push(nat);
        }
        let len = tok.token_bytes(y).len();
        c.counted += 1;
        c.bytes_counted += len;
        if kgr::argmax(row) == y {
            c.correct += 1;
            c.bytes_hit += len;
        }
    }
}

/// P6-432 b: the exam on every file of `paths`, in order; with more than one file, the group's bpb = the sum of the bits
/// over the sum of the bytes (= Kronos's byte-weighted mean, `numere()` in `unelte/examen_validari_ws.py`). A file that
/// cannot be read or is empty stops the group without a group number (a mean over fewer texts is not comparable, K1).
fn run_exams(m: &mut Model, tok: &Tokenizer, paths: &[String], chars: usize, check: bool) -> Result<f64, i64> {
    let (mut bits, mut bytes) = (0.0f64, 0usize);
    for (i, path) in paths.iter().enumerate() {
        match run_exam(m, tok, path, chars, check, Cut::Whole) {
            Ok((b, n)) => {
                bits += b;
                bytes += n;
            }
            Err(code) => {
                if paths.len() > 1 {
                    println!(
                        "kronos: EXAMEN: grupul de {} texte REFUZAT la textul {} ({}): fara nota de grup (media pe mai putine texte nu se compara cu Kronos)",
                        paths.len(),
                        i + 1,
                        path
                    );
                }
                return Err(code);
            }
        }
    }
    let bpb = bits / bytes as f64;
    if paths.len() == 1 {
        println!("kronos: EXAMEN: bpb {:.4} (mai mic = mai bine)", bpb);
    } else {
        println!(
            "kronos: EXAMEN: bpb {:.4} pe grupul de {} texte (suma bitilor {:.3} / suma octetilor {}, ca bpb_romana_curat la Kronos; mai mic = mai bine)",
            bpb,
            paths.len(),
            bits,
            bytes
        );
    }
    Ok(bpb)
}

/// P6-450 (C-198 step 1.5): every note asked for, in Kronos's order — the Romanian group (`romana_bpb`), `examen_bpb`,
/// then the witnesses — each with its own line; with more than one note, one line with all of them (6 decimals, to be
/// compared with the same model noted in Windows: `laborator_trepte.examene` + `martori_date.py`). The first text that
/// is missing refuses before any exam runs; one that cannot be read stops everything, without the line of notes (notes
/// over fewer texts are not Kronos's notes).
fn run_notes(m: &mut Model, tok: &Tokenizer, o: &Opts) -> i64 {
    let mut notes: Vec<(String, f64)> = Vec::new();
    let refuse = |name: &str, path: &str, code: i64| {
        println!("kronos: NOTE KRONOS: REFUZAT la {} ({}): fara randul de note", name, path);
        code
    };
    // Every text is looked for before the first exam (the real ones take minutes each on the processor): a missing
    // one refuses at once, naming it.
    let wanted = o.exam.iter().map(|p| ("romana", p.as_str()))
        .chain(o.exam_bpb.iter().map(|p| ("examen_bpb", p.as_str())))
        .chain(o.witness.iter().map(|(n, p)| (n.as_str(), p.as_str())));
    for (i, (name, path)) in wanted.enumerate() {
        let size = cyber_user::stat(path);
        if size < 0 {
            println!("kronos: examen: {}: {}", path, cyber_user::error_text(size));
            if i < o.exam.len() && o.exam.len() > 1 {
                println!(
                    "kronos: EXAMEN: grupul de {} texte REFUZAT la textul {} ({}): fara nota de grup (media pe mai putine texte nu se compara cu Kronos)",
                    o.exam.len(),
                    i + 1,
                    path
                );
            }
            return refuse(name, path, 4);
        }
    }
    if !o.exam.is_empty() {
        match run_exams(m, tok, &o.exam, o.exam_chars, o.exam_check) {
            Ok(b) => notes.push(("romana".into(), b)),
            Err(code) => return refuse("romana", &o.exam[0], code),
        }
    }
    if let Some(path) = &o.exam_bpb {
        match run_exam(m, tok, path, o.exam_chars, o.exam_check, Cut::Prefix) {
            Ok((bits, bytes)) => {
                let b = bits / bytes as f64;
                println!(
                    "kronos: EXAMEN examen_bpb: bpb {:.4} (primele {} caractere, netaiate, ca module/examen_bpb.py; mai mic = mai bine)",
                    b, o.exam_chars
                );
                notes.push(("examen_bpb".into(), b));
            }
            Err(code) => return refuse("examen_bpb", path, code),
        }
    }
    for (name, path) in &o.witness {
        match run_exam(m, tok, path, o.exam_chars, o.exam_check, Cut::Whole) {
            Ok((bits, bytes)) => {
                let b = bits / bytes as f64;
                println!(
                    "kronos: EXAMEN martor {}: bpb {:.4} (bucata taiata ca inceput_de_text, ca unelte/martori_date.py; mai mic = mai bine)",
                    name, b
                );
                notes.push((name.clone(), b));
            }
            Err(code) => return refuse(name, path, code),
        }
    }
    if notes.len() > 1 {
        let all: Vec<String> = notes.iter().map(|(n, b)| alloc::format!("{} {:.6}", n, b)).collect();
        println!("kronos: NOTE KRONOS: {} (biti pe octet, mai mic = mai bine)", all.join("; "));
    }
    0
}

/// The exam on one file: its line, and (bits, bytes) of its piece of text; Err = the exit code.
fn run_exam(m: &mut Model, tok: &Tokenizer, path: &str, chars: usize, check: bool, cut: Cut) -> Result<(f64, usize), i64> {
    // A character is at most 4 bytes in UTF-8 (and "\r\n" = 2 bytes for one character), so 4 × (chars + 1) bytes always
    // hold the chars + 1 characters Kronos's `inceput_de_text` reads.
    let keep = chars.saturating_add(1).saturating_mul(4);
    let (raw, sum, size) = match read_prefix_sha(path, keep) {
        Ok(r) => r,
        Err(e) => {
            println!("kronos: examen: {}", e);
            return Err(4);
        }
    };
    let sum = hex(&sum);
    // The prefix may end inside a character: only that last, cut character is dropped; anything else is an error.
    let raw = match core::str::from_utf8(&raw) {
        Ok(t) => t,
        Err(e) if size > raw.len() && e.error_len().is_none() => {
            // `valid_up_to` is always a character boundary.
            core::str::from_utf8(&raw[..e.valid_up_to()]).unwrap_or("")
        }
        Err(_) => {
            println!("kronos: examen: {} nu e text UTF-8", path);
            return Err(4);
        }
    };
    let t0 = now_ms();
    let text = match cut {
        Cut::Whole => exam_text(raw, chars),
        Cut::Prefix => exam_prefix(raw, chars),
    };
    let piece: [u8; 32] = Sha256::digest(text.as_bytes()).into();
    let piece = hex(&piece);
    let ids = tok.encode(&text);
    let (vocab, ctx) = (m.cfg.vocab, m.cfg.context);
    let bytes = text.len();
    if bytes == 0 || ids.is_empty() {
        println!("kronos: examen: textul din {} e gol", path);
        return Err(4);
    }
    let mut c = ExamCount { nats: 0.0, correct: 0, counted: 0, bytes_hit: 0, bytes_counted: 0 };
    let mut windows = 0usize;
    let mut first: Vec<f64> = Vec::new();
    let mut s = 0usize;
    while s + 1 < ids.len() {
        let n = core::cmp::min(ctx, ids.len() - 1 - s);
        m.reset();
        // P6-481: the logits come a few positions at a time (a whole window of #513 = 32 MiB, as much as the heap).
        let next = &ids[s + 1..s + n + 1];
        let done = m.forward_rows(&ids[s..s + n], &mut |at, l| {
            let targets = &next[at..at + l.len() / vocab];
            exam_positions(l, vocab, targets, tok, &mut c, (windows == 0).then_some(&mut first));
        });
        if let Err(e) = done {
            println!("kronos: examen: fereastra {}: {}", windows, e);
            return Err(1);
        }
        windows += 1;
        s += ctx;
    }
    let bits = ln64(vocab as f64) / LN2 + c.nats / LN2;
    let bpb = bits / bytes as f64;
    let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { 100.0 * a as f64 / b as f64 };
    println!(
        "kronos: examen {}: {} caractere ({} cerute), {} octeti, {} simboluri, {} ferestre de cel mult {}; biti {:.3}; bpb {:.4}; bucati corecte {:.2}% ({} din {}); octeti ghiciti {:.2}%; {} ms; fisierul: {} octeti, SHA-256 {}; bucata SHA-256 {}",
        path,
        text.chars().count(),
        chars,
        bytes,
        ids.len(),
        windows,
        ctx,
        bits,
        bpb,
        pct(c.correct, c.counted),
        c.correct,
        c.counted,
        pct(c.bytes_hit, c.bytes_counted),
        now_ms() - t0,
        size,
        sum,
        piece
    );
    if check && !first.is_empty() {
        // The first window again, one position at a time with the cache (as generation does).
        m.reset();
        let n = first.len();
        let mut again = ExamCount { nats: 0.0, correct: 0, counted: 0, bytes_hit: 0, bytes_counted: 0 };
        let mut per: Vec<f64> = Vec::new();
        for i in 0..n {
            let l = match m.forward(&ids[i..i + 1], false) {
                Ok(l) => l,
                Err(e) => {
                    println!("kronos: examen: verificarea cu cache: {}", e);
                    return Err(1);
                }
            };
            exam_positions(&l, vocab, &ids[i + 1..i + 2], tok, &mut again, Some(&mut per));
        }
        let worst = first.iter().zip(&per).map(|(a, b)| if a > b { a - b } else { b - a }).fold(0.0f64, |a, b| if b > a { b } else { a });
        let ok = worst <= 1e-3;
        println!(
            "kronos: examen: verificarea primei ferestre cu cache, pozitie cu pozitie: {} pozitii, abaterea maxima {:.2e} nati (prag 1e-3): {}",
            n,
            worst,
            if ok { "ACELEASI" } else { "DIFERITE" }
        );
        if !ok {
            return Err(1);
        }
    }
    Ok((bits, bytes))
}

// ---- P6-TUF-65 (coada #63): "rezuma documentul" ----

/// Tokens Kronos may write for a summary (unless `--n` says otherwise).
const SUMMARY_TOKENS: usize = 64;
/// The most bytes of a document read for the summary.
const SUMMARY_MAX_FILE: usize = 16 << 20;

/// The text of a document: the pages of a PDF, any other file as text.
fn doc_text(path: &str) -> Result<String, String> {
    let size = cyber_user::stat(path);
    if size < 0 {
        return Err(alloc::format!("{}: {}", path, cyber_user::error_text(size)));
    }
    if size as usize > SUMMARY_MAX_FILE {
        return Err(alloc::format!("{}: prea mare pentru rezumat ({} MiB; cel mult 16)", path, size >> 20));
    }
    let bytes = read_all(path)?;
    if path.to_ascii_lowercase().ends_with(".pdf") {
        let doc = pdf::Doc::open(bytes.to_vec()).map_err(|e| alloc::format!("{}: {}", path, e))?;
        let mut out = String::new();
        for i in 0..doc.pages.len() {
            for line in pdf::page_lines(&pdf::page_glyphs(&doc, i)) {
                out.push_str(&line);
                out.push('\n');
            }
            out.push('\n');
        }
        return Ok(out);
    }
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return Err(alloc::format!("{}: nu e un text (un fisier binar)", path));
    }
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

/// A summary: Kronos' lines and the key sentences of the text.
struct Summary {
    kronos: String,
    keys: Vec<String>,
    /// Words the model read, of all the words.
    read_words: usize,
    words: usize,
    tokens: usize,
    ms: u64,
}

/// The start of the text that fits in the context with room for `n` tokens; then greedy until an empty line.
fn summarize(m: &mut Model, tok: &Tokenizer, text: &str, n: usize, context: usize) -> Result<Summary, String> {
    let clean = rezumat::clean(text);
    if rezumat::word_count(&clean) == 0 {
        return Err(String::from("documentul nu are text (o poza scanata sau un PDF fara litere?)"));
    }
    // The key sentences from the text as it is: its line ends tell the titles apart (`clean` joins them).
    let keys = rezumat::key_sentences(text, rezumat::how_many(rezumat::sentences(text).len()));
    let frame = tok.encode(&alloc::format!("{}{}", rezumat::PROMPT_HEAD, rezumat::PROMPT_TAIL)).len();
    let room = context.saturating_sub(n.min(context / 4) + frame + 2);
    if room < 16 {
        return Err(alloc::format!("contextul modelului ({} simboluri) e prea mic pentru un rezumat", context));
    }
    // Only the start of a long text fits: cut at a word on the tokens, then decode back.
    let ids = tok.encode(&clean);
    let part = if ids.len() <= room {
        clean.clone()
    } else {
        let cut = tok.decode(&ids[..room]);
        String::from(cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a))
    };
    let prompt = alloc::format!("{}{}{}", rezumat::PROMPT_HEAD, part, rezumat::PROMPT_TAIL);
    let ids = tok.encode(&prompt);
    let budget = n.min(context.saturating_sub(ids.len()));
    m.reset();
    let t0 = now_ms();
    let mut logits = m.forward(&ids, false).map_err(|e| alloc::format!("{}", e))?;
    let mut out: Vec<u32> = Vec::new();
    while out.len() < budget {
        let next = kgr::argmax(&logits);
        if tok.is_special(next) {
            break;
        }
        out.push(next);
        if out.len() == budget || tok.decode(&out).trim_start().contains("\n\n") {
            break;
        }
        logits = m.forward(&[next], false).map_err(|e| alloc::format!("{}", e))?;
    }
    Ok(Summary {
        kronos: rezumat::trim_answer(&tok.decode(&out)),
        keys,
        read_words: rezumat::word_count(&part),
        words: rezumat::word_count(&clean),
        tokens: out.len(),
        ms: now_ms() - t0,
    })
}

/// The summary as text (shown in the terminal, saved from the window).
fn summary_text(doc: &str, s: &Summary, model: &str) -> String {
    let mut t = alloc::format!("Rezumat: {}\n\nPe scurt (Kronos, {}; modelul continua textul si poate gresi):\n", doc, model);
    t += if s.kronos.is_empty() { "(Kronos nu a scris nimic)" } else { &s.kronos };
    t += "\n\nFrazele cheie (luate din text, nu scrise de Kronos):\n";
    for k in &s.keys {
        t += &alloc::format!("- {}\n", k);
    }
    t += &alloc::format!(
        "\nKronos a citit {} din {} cuvinte{}; {} simboluri in {} ms, pe procesor.\n",
        s.read_words,
        s.words,
        if s.read_words < s.words { " (inceputul documentului)" } else { "" },
        s.tokens,
        s.ms
    );
    t
}

/// Where a summary is saved: next to the document, `<nume>-rezumat.txt`.
fn summary_path(doc: &str) -> String {
    let base = doc.rsplit_once('.').filter(|(a, b)| !b.contains('/') && !a.is_empty()).map_or(doc, |(a, _)| a);
    alloc::format!("{}-rezumat.txt", base)
}

/// `kronos --rezuma <cale>`: the summary written in the terminal.
fn summarize_terminal(m: &mut Model, tok: &Tokenizer, doc: &str, n: usize, context: usize, model: &str) -> i64 {
    let text = match doc_text(doc) {
        Ok(t) => t,
        Err(e) => {
            println!("kronos: rezumat: {}", e);
            return 2;
        }
    };
    match summarize(m, tok, &text, n, context) {
        Ok(s) => {
            cyber_user::print!("{}", summary_text(doc, &s, model));
            0
        }
        Err(e) => {
            println!("kronos: rezumat: {}", e);
            1
        }
    }
}

mod summary_win {
    use super::*;
    use cyber_user::gfx::{Canvas, Event, KEY_DOWN, KEY_UP, Window};

    const W: usize = 760;
    const H: usize = 520;
    const TOP: usize = 56;
    const LINE: usize = 16;
    const CHARS: usize = 118; // characters per line at scale 1 (6 px each)
    const BAR_Y: usize = H - 40;

    const BG: u32 = 0x00_EE_F1_F5;
    const TEXT: u32 = 0x00_10_18_20;
    const DIM: u32 = 0x00_60_70_80;
    const HEAD: u32 = 0x00_20_70_C0;
    const KRONOS: u32 = 0x00_FF_FF_FF;
    const ERR: u32 = 0x00_B0_20_20;

    static mut PIXELS: [u32; W * H] = [0; W * H];

    pub fn open() -> Result<(Window, Canvas<'static>), i64> {
        let win = Window::open("Kronos - rezumat", W, H)?;
        // SAFETY: one window per program; the only reference to PIXELS.
        let c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
        Ok((win, c))
    }

    fn file_name(doc: &str) -> &str {
        doc.rsplit('/').next().unwrap_or(doc)
    }

    pub fn loading(win: &Window, c: &mut Canvas, doc: &str) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 12, &alloc::format!("Rezumat: {}", file_name(doc)), TEXT, 2);
        c.text(16, 70, "Kronos citeste documentul (pe procesor)...", DIM, 2);
        c.text(16, 100, "Un model mare poate avea nevoie de un minut.", DIM, 1);
        win.present_all(c);
    }

    /// The rows shown: (colour, text); an empty text = a gap.
    fn rows(doc: &str, r: &Result<Summary, String>, model: &str) -> Vec<(u32, String)> {
        let mut out = Vec::new();
        match r {
            Err(e) => {
                out.push((ERR, alloc::format!("Nu pot face rezumatul lui {}:", file_name(doc))));
                for l in chat_win::wrap(e, CHARS) {
                    out.push((ERR, l));
                }
            }
            Ok(s) => {
                out.push((HEAD, alloc::format!("Pe scurt - Kronos ({}); modelul continua textul si poate gresi:", model)));
                let k = if s.kronos.is_empty() { String::from("(Kronos nu a scris nimic)") } else { s.kronos.clone() };
                for l in chat_win::wrap(&k, CHARS - 2) {
                    out.push((KRONOS, l));
                }
                out.push((TEXT, String::new()));
                out.push((HEAD, String::from("Frazele cheie, luate din text (nu scrise de Kronos):")));
                for key in &s.keys {
                    for (i, l) in chat_win::wrap(key, CHARS - 4).into_iter().enumerate() {
                        out.push((TEXT, alloc::format!("{} {}", if i == 0 { "-" } else { " " }, l)));
                    }
                }
                out.push((TEXT, String::new()));
                out.push((
                    DIM,
                    alloc::format!(
                        "Kronos a citit {} din {} cuvinte{}; {} simboluri in {} ms.",
                        s.read_words,
                        s.words,
                        if s.read_words < s.words { " (inceputul documentului)" } else { "" },
                        s.tokens,
                        s.ms
                    ),
                ));
            }
        }
        out
    }

    fn draw(c: &mut Canvas, win: &Window, doc: &str, rows: &[(u32, String)], top: usize, status: &str) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 12, &alloc::format!("Rezumat: {}", file_name(doc)), TEXT, 2);
        let fit = (BAR_Y - TOP - 8) / LINE;
        for (i, (colour, line)) in rows.iter().skip(top).take(fit).enumerate() {
            let y = TOP + i * LINE;
            if *colour == KRONOS && !line.is_empty() {
                c.fill(12, y - 3, W - 24, LINE, KRONOS);
                c.text(18, y, line, TEXT, 1);
            } else {
                c.text(16, y, line, *colour, 1);
            }
        }
        c.fill(0, BAR_Y - 6, W, 1, DIM);
        c.text(16, BAR_Y + 4, "s = salveaza langa document   Sus / Jos = derulare   Esc = inchide", DIM, 1);
        c.text(16, BAR_Y + 20, status, TEXT, 1);
        win.present_all(c);
    }

    /// Kronos stopped before the summary: the reason is in the log; the window says where to look and waits for Esc.
    pub fn failed(win: Window, mut c: Canvas, code: i64, reason: &str) {
        c.fill(0, 0, W, H, BG);
        c.text(16, 12, "Rezumat: Kronos nu a pornit", ERR, 2);
        c.text(16, 70, stopped_short(code), TEXT, 1);
        for (i, line) in chat_win::wrap(reason, (W - 32) / 6).iter().take(6).enumerate() {
            c.text(16, 92 + i * 16, line, DIM, 1);
        }
        c.text(16, BAR_Y + 4, "Esc = inchide", DIM, 1);
        win.present_all(&mut c);
        println!("kronos: rezumat: Kronos nu a pornit (cod {})", code);
        while let Some(e) = win.wait_event() {
            if matches!(e, Event::Key('\u{1b}') | Event::Key('q')) {
                break;
            }
        }
    }

    pub fn run(win: Window, mut c: Canvas, m: &mut Model, tok: &Tokenizer, doc: &str, n: usize, context: usize, model: &str) -> i64 {
        let r = doc_text(doc).and_then(|t| summarize(m, tok, &t, n, context));
        match &r {
            Ok(s) => println!(
                "kronos: rezumat: {}: {} fraze cheie, Kronos a citit {} din {} cuvinte, {} simboluri in {} ms",
                doc,
                s.keys.len(),
                s.read_words,
                s.words,
                s.tokens,
                s.ms
            ),
            Err(e) => println!("kronos: rezumat: {}", e),
        }
        let rows = rows(doc, &r, model);
        let mut top = 0;
        let mut status = String::new();
        draw(&mut c, &win, doc, &rows, top, &status);
        while let Some(e) = win.wait_event() {
            match e {
                Event::Key('\u{1b}') | Event::Key('q') => break,
                Event::Key('s') => {
                    status = match &r {
                        Ok(s) => {
                            let to = summary_path(doc);
                            match save(&to, summary_text(doc, s, model).as_bytes()) {
                                Ok(()) => alloc::format!("salvat in {}", to),
                                Err(e) => alloc::format!("nu s-a salvat: {}", e),
                            }
                        }
                        Err(_) => String::from("nu e niciun rezumat de salvat"),
                    };
                    println!("kronos: rezumat: {}", status);
                }
                Event::Key(KEY_DOWN) if top + 1 < rows.len() => top += 1,
                Event::Key(KEY_UP) => top = top.saturating_sub(1),
                _ => {}
            }
            draw(&mut c, &win, doc, &rows, top, &status);
        }
        println!("kronos: rezumat: fereastra inchisa");
        if r.is_ok() { 0 } else { 1 }
    }
}


fn main() -> i64 {
    // P6-TUF-65: a summary window still open here means Kronos stopped before the summary (no model, a bad file): the
    // window says so and waits for Esc instead of vanishing.
    // P6-566 (Adrian, 21 Dec: the chat opened from the disk without the stick vanished without a word): the chat window too,
    // and both say the reason itself.
    let mut held = Held { summary: None, chat: None, why: String::new() };
    let code = run(&mut held);
    if let Some((win, canvas)) = held.summary.take() {
        summary_win::failed(win, canvas, code, &held.why);
    }
    if let Some((win, canvas)) = held.chat.take() {
        chat_win::failed(win, canvas, code, &held.why);
    }
    code
}

type Open = Option<(cyber_user::gfx::Window, cyber_user::gfx::Canvas<'static>)>;

/// The window opened before the model is read, until the conversation or the summary takes it; `why` = what stopped Kronos.
struct Held {
    summary: Open,
    chat: Open,
    why: String,
}

impl Held {
    /// The reason in the log (as before) and kept for the window.
    fn stop(&mut self, code: i64, why: String) -> i64 {
        println!("kronos: {}", why);
        self.why = why;
        code
    }
}

fn run(held: &mut Held) -> i64 {
    let mut o = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            println!("kronos: {}", e);
            return 2;
        }
    };
    if o.cut_test {
        return cut_self_test();
    }
    if let Some(folder) = o.days_test.take() {
        return days_self_test(&folder);
    }
    // coada #42: the window opens before the model is read (a real model takes seconds), with a line saying so.
    if let (true, Some(doc)) = (o.window, &o.summarize) {
        match summary_win::open() {
            Ok((win, mut canvas)) => {
                summary_win::loading(&win, &mut canvas, doc);
                held.summary = Some((win, canvas));
            }
            Err(e) => {
                println!("kronos: nu pot deschide fereastra ({})", cyber_user::error_text(e));
                return 2;
            }
        }
    } else if o.window {
        match chat_win::open() {
            Ok((win, mut canvas)) => {
                chat_win::loading(&win, &mut canvas, "Se incarca modelul...");
                held.chat = Some((win, canvas));
            }
            Err(e) => {
                println!("kronos: nu pot deschide fereastra ({})", cyber_user::error_text(e));
                return 2;
            }
        }
    }
    if let Some(n) = o.pool_test {
        kgr::set_pieces(o.pieces.unwrap_or(0));
        kgr::set_team(o.team.unwrap_or(0));
        if o.block {
            // P6-45 step 4: the block (stages that each need the whole stage before, tails between them).
            let r = kgr::self_test_block(n);
            kgr::stop_pool();
            return match r {
                Ok(runs) => {
                    println!("kronos: test bloc: {} blocuri pe 1..{} fire, 12 etape fiecare, fiecare element = calculul pe un fir (OK)", runs, n);
                    0
                }
                Err(e) => {
                    println!("kronos: test bloc: GRESIT: {}", e);
                    1
                }
            };
        }
        let r = kgr::self_test_pool(n);
        kgr::stop_pool();
        return match r {
            Ok(jobs) => {
                let mut mode = match o.pieces {
                    Some(k) if k > 1 => alloc::format!(", {} bucati pe fir", k),
                    _ => String::new(),
                };
                if let Some(k) = o.team.filter(|&k| k > 1) {
                    mode += &alloc::format!(", echipe de {}", k);
                }
                println!("kronos: test fire: {} lucrari cu 1..{} parti{}, fiecare element scris o data, firele fara parte nu sunt asteptate (OK)", jobs, n, mode);
                0
            }
            Err(e) => {
                println!("kronos: test fire: GRESIT: {}", e);
                1
            }
        };
    }
    let vectors = match &o.vectors {
        Some((json, kind)) => match load_vectors(json, kind) {
            Ok((j, model, sum)) => {
                o.model = Some(model);
                o.sum = Some(sum);
                Some((j, kind.clone()))
            }
            Err(e) => {
                return held.stop(4, alloc::format!("{}", e));
            }
        },
        None => None,
    };
    // P6-100 (C-148 point 5): the computer's own disk first, when its partition is marked `cyber.rw` and has a model.
    let dir = o.dir.clone().unwrap_or_else(|| {
        let own = cyber_user::stat("/disk/cyber.rw") >= 0;
        if own && default_model("/disk/kronos").is_some() {
            println!("kronos: discul propriu /disk are cyber.rw si un model: caut in /disk/kronos (nu pe stick)");
            String::from("/disk/kronos")
        } else {
            String::from("/usb/kronos")
        }
    });
    if o.export {
        let hist = o.history.clone().unwrap_or_else(|| alloc::format!("{}/conversatie.txt", dir));
        return match export_history(&hist) {
            Ok((to, pairs)) => {
                println!("kronos: discutia scoasa in {} ({} perechi; istoricul {} neatins)", to, pairs, hist);
                0
            }
            Err(e) => {
                println!("kronos: discutia NU a fost scoasa: {}", e);
                1
            }
        };
    }
    let path = match o.model.clone() {
        Some(p) => p,
        None => match default_model(&dir) {
            Some((p, why)) => {
                println!("kronos: model ales: {} ({})", p, why);
                p
            }
            None => {
                return held.stop(4, alloc::format!("niciun model: pune {} (si {}.sha256) pe stick in {}/ (sau --model <cale>)", KNOWN[0].file, KNOWN[0].file, dir));
            }
        },
    };
    let t0 = now_ms();
    let bytes = match read_all(&path) {
        Ok(b) => b,
        Err(e) => {
            return held.stop(4, alloc::format!("{}", e));
        }
    };
    let t_read = now_ms();
    let sum = hex(&Sha256::digest(bytes));
    let expected = o
        .sum
        .clone()
        .or_else(|| read_all(&alloc::format!("{}.sha256", path)).ok().and_then(|b| core::str::from_utf8(b).ok().map(String::from)))
        .or_else(|| {
            known_by_file(&path).map(|k| {
                println!("kronos: fara {}.sha256: folosesc suma cunoscuta a lui {}", path, k.name);
                String::from(k.sha256)
            })
        });
    match expected.as_deref().map(|s| s.trim().split_whitespace().next().unwrap_or("").to_ascii_lowercase()) {
        Some(e) if e == sum => println!("kronos: SHA-256 {} = suma asteptata", sum),
        Some(e) => {
            return held.stop(3, alloc::format!("SHA-256 GRESIT: fisierul are {}, astept {} — fisierul e stricat sau altul", sum, e));
        }
        None => println!("kronos: SHA-256 {} (nicio suma asteptata: --suma sau {}.sha256)", sum, path),
    }
    let known = known_by_sum(&sum);
    if let Some(k) = known {
        println!("kronos: modelul cunoscut {} ({})", k.name, k.file);
    }
    if o.control && known.is_none() {
        println!("kronos: --control: nu am textele de control pentru acest model (SHA-256 {}); CONTROL: NU TRECE", sum);
        return 1;
    }
    let file = match File::parse(bytes) {
        Ok(f) => f,
        Err(e) => {
            return held.stop(4, alloc::format!("{}: {}", path, e));
        }
    };
    if known.is_none() {
        // P6-481: a model trained by the OS cannot be in the list of published sums; its `sursa` says what it is.
        match file.text("sursa") {
            Some(s) if s.starts_with(OS_TRAINED) => println!("kronos: model {} (suma lui nu e o suma publicata de Kronos)", s),
            _ => println!("kronos: model necunoscut OS-ului (nu e #513, #477, #459 sau #651, nici antrenat in OS)"),
        }
    }
    let mut m = match Model::new(&file) {
        Ok(m) => m,
        Err(e) => {
            return held.stop(4, alloc::format!("{}: {}", path, e));
        }
    };
    m.tune = tuning(&o);
    let c = m.cfg;
    println!(
        "kronos: {} ({}, {} MiB, citit in {} ms): {} straturi, {} capete, n_emb {}, context {}, vocabular {}, {} parametri",
        path,
        m.kind,
        bytes.len() >> 20,
        t_read - t0,
        c.layers,
        c.heads,
        c.emb,
        c.context,
        c.vocab,
        m.parameters()
    );
    println!("kronos: sursa `{}`, tokenizer {} octeti; {}", m.source, m.tokenizer.len(), m.tune.describe());
    println!(
        "kronos: proiectia la generare pe {} ({})",
        match m.tune.proj_for(c.heads) {
            1 => String::from("1 fir"),
            n => alloc::format!("{} fire", n),
        },
        if m.tune.proj_threads > 0 { "din reglaj sau --fire-proiectie" } else { "cate capete are modelul" }
    );
    let tok = if vectors.is_some() || !o.words.is_empty() || o.control || o.chat || o.window || o.has_exam() || o.ec1_dir.is_some() || o.summarize.is_some() {
        match Tokenizer::from_json(m.tokenizer, c.vocab) {
            Ok(t) => {
                println!(
                    "kronos: tokenizer {:?}: {} imbinari, {} simboluri (Unicode {})",
                    t.rules,
                    t.merges,
                    t.vocab(),
                    unicode::UNICODE_VERSION
                );
                Some(t)
            }
            Err(e) => {
                return held.stop(4, alloc::format!("{}: {}", path, e));
            }
        }
    } else {
        None
    };
    if let (Some((j, kind)), Some(tok)) = (&vectors, &tok) {
        return match verify_vectors(&mut m, tok, j, kind) {
            Ok(true) => {
                println!("kronos: vectorii oficiali Kronos ({}): tokenizer, logit-uri, argmax si greedy = referinta (OK)", kind);
                0
            }
            Ok(false) => {
                println!("kronos: vectorii oficiali Kronos ({}): NU se potrivesc", kind);
                1
            }
            Err(e) => {
                println!("kronos: {}", e);
                1
            }
        };
    }
    if o.control {
        let (Some(k), Some(tok)) = (known, &tok) else {
            return 1;
        };
        let ok = run_controls(&mut m, tok, k);
        kgr::stop_pool();
        return match ok {
            Ok(true) => {
                println!("kronos: CONTROL: TRECE ({}: 3 texte, simbolurile si textul = cele publicate de Kronos)", k.name);
                0
            }
            Ok(false) => {
                println!("kronos: CONTROL: NU TRECE ({}): motorul nu da simbolurile publicate de Kronos", k.name);
                1
            }
            Err(e) => {
                println!("kronos: {}", e);
                1
            }
        };
    }
    if let (true, Some(tok)) = (o.has_exam(), &tok) {
        let code = run_notes(&mut m, tok, &o);
        kgr::stop_pool();
        return code;
    }
    if let (Some(dir), Some(tok)) = (&o.ec1_dir, &tok) {
        let code = ec1::run(&mut m, tok, &path, &sum, dir, o.ec1_report.as_deref(), o.exam_check);
        kgr::stop_pool();
        return code;
    }
    if let (Some(doc), Some(tok)) = (&o.summarize, &tok) {
        let name = known.map(|k| k.name).unwrap_or("model necunoscut");
        let n = if o.n != 32 { o.n } else { SUMMARY_TOKENS }; // 32 = the default of --n: a summary gets more
        let code = match held.summary.take() {
            Some((win, canvas)) => summary_win::run(win, canvas, &mut m, tok, doc, n, c.context, name),
            None => summarize_terminal(&mut m, tok, doc, n, c.context, name),
        };
        kgr::stop_pool();
        return code;
    }
    if let (Some((win, canvas)), Some(tok)) = (held.chat.take(), &tok) {
        // A model chosen from the window's list has its own history; C215-9: a model without a published sum (trained
        // in the OS) is shown by its file name, not as "model necunoscut".
        let hist = o.history.clone().unwrap_or_else(|| if o.picked { model_history(&dir, &path) } else { alloc::format!("{}/conversatie.txt", dir) });
        // P6-660: the left column names the model, its file and its shape.
        let info = chat_win::ModelInfo {
            name: String::from(known.map(|k| k.name).unwrap_or(model_file(&path))),
            file: String::from(model_file(&path)),
            layers: c.layers,
            emb: c.emb,
            context: c.context,
            vocab: c.vocab,
            sum: sum.clone(),
        };
        chat_win::TEST_PAUSE_MS.store(o.test_pause_ms, core::sync::atomic::Ordering::Relaxed);
        if o.test_pause_ms > 0 {
            println!("kronos: fereastra: pauza de proba {} ms dupa fiecare simbol", o.test_pause_ms);
        }
        let code = chat_win::run(win, canvas, &mut m, tok, &hist, if o.n_given { o.n } else { ANSWER_N }, c.context, &info, &dir, &path, o.list_first);
        kgr::stop_pool();
        return code;
    }
    if let (true, Some(tok)) = (o.chat, &tok) {
        let hist = o.history.clone().unwrap_or_else(|| alloc::format!("{}/conversatie.txt", dir));
        let code = conversation(&mut m, tok, &hist, o.n, c.context, known.map(|k| k.name).unwrap_or("model necunoscut"));
        kgr::stop_pool();
        return code;
    }
    let mut ask_turns = 0;
    if let (true, Some(tok)) = (o.ask, &tok) {
        let question = text_of(&o.words).replace('\n', " ");
        let hist = o.history.clone().unwrap_or_else(|| alloc::format!("{}/conversatie.txt", dir));
        let old = read_all(&hist).ok().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        let turns = history_turns(&old);
        let (prompt, used) = ask_prompt(tok, &turns, &question, c.context);
        ask_turns = used;
        println!("kronos: intrebare cu {} schimburi din istoric ({}, {} in total)", used, hist, turns.len());
        println!("kronos: (modelul continua text; nu e antrenat pentru conversatie, raspunsul poate fi fara legatura)");
        o.words = alloc::vec![prompt];
        o.history = Some(hist);
    }
    if let Some(tok) = &tok {
        let text = text_of(&o.words);
        o.ids = tok.encode(&text);
        let back = tok.decode(&o.ids);
        if o.ask {
            println!("kronos: intrebarea cu istoricul = {} simboluri (context {})", o.ids.len(), c.context);
        } else {
        println!(
            "kronos: textul `{}` = {} simboluri {:?}; decodat inapoi {}",
            text,
            o.ids.len(),
            o.ids,
            if back == text { "identic" } else { "DIFERIT" }
        );
        }
        if o.encode_only {
            return if back == text { 0 } else { 1 };
        }
    }
    if let Some(r) = &o.reference {
        return match verify(&mut m, r) {
            Ok(true) => {
                println!("kronos: motorul KGR1 = referinta (OK)");
                0
            }
            Ok(false) => {
                println!("kronos: motorul KGR1 NU se potriveste cu referinta");
                1
            }
            Err(e) => {
                println!("kronos: {}", e);
                1
            }
        };
    }
    if o.ids.is_empty() {
        println!("kronos: dati un text (kronos Ana are) sau simboluri (kronos --simboluri 1,2,3)");
        return 2;
    }
    let n = o.n.min(c.context.saturating_sub(o.ids.len()));
    let mut gpu_done: Option<GpuDone> = None;
    if let Some(sim) = o.gpu {
        gpu_done = on_gpu(&o, &mut m, &path, n, sim, tok.as_ref());
        if gpu_done.is_some() {
            println!("kronos: acelasi text si pe procesor, pentru comparatia de viteza (C-87):");
        }
    }
    let per_ms = if o.profile { kgr::prof::calibrate() } else { 0 };
    kgr::prof::set_detail(o.profile);
    let t1 = now_ms();
    let mut logits = match m.forward(&o.ids, false) {
        Ok(l) => l,
        Err(e) => {
            println!("kronos: {}", e);
            return 2;
        }
    };
    let t2 = now_ms();
    // The profile counts only the generated tokens (the given text runs as one batch, timed above).
    kgr::prof::reset();
    let (mut c_screen, mut c_pick, c_start) = (0u64, 0u64, kgr::prof::now());
    let mut out = Vec::new();
    let mut stream = bpe::TextStream::default();
    let mut pending = String::new();
    let mut ended = false;
    let mut last_flush = now_ms();
    if tok.is_some() {
        cyber_user::print!("kronos: continuare: ");
    }
    let mut seen = o.ids.clone();
    for _ in 0..n {
        let c0 = kgr::prof::now();
        if let Some(p) = o.penalty {
            penalize(&mut logits, &seen, p);
        }
        let next = kgr::argmax(&logits);
        let c1 = kgr::prof::now();
        c_pick += c1 - c0;
        if let Some(t) = &tok {
            if t.is_special(next) {
                ended = true;
                break;
            }
            // P6-36 (C-40): the text goes to the screen in whole lines, or only at the end (`--fara-ecran`).
            // P6-39 (C-48): on the workstation each line still cost ~59 ms (45.7 % of the time): every new line at the
            // bottom moves the whole screen up. Now the finished lines go out in one block at most once a second
            // (the console moves the screen once per block), and the rest at the end.
            pending.push_str(&stream.push(t.token_bytes(next)));
            if !o.no_screen && pending.contains('\n') && now_ms() >= last_flush + FLUSH_MS {
                let cut = pending.rfind('\n').unwrap() + 1;
                cyber_user::print!("{}", &pending[..cut]);
                pending.drain(..cut);
                last_flush = now_ms();
            }
        }
        c_screen += kgr::prof::now() - c1;
        out.push(next);
        seen.push(next);
        if out.len() == n {
            break;
        }
        // `--intreaba`: the answer is the first line (a new line after some text ends it).
        if let (true, Some(t)) = (o.ask, &tok) {
            let so_far = t.decode(&out);
            if so_far.trim_start().contains('\n') {
                break;
            }
        }
        logits = match m.forward(&[next], false) {
            Ok(l) => l,
            Err(e) => {
                println!("kronos: {}", e);
                break;
            }
        };
    }
    let c_total = kgr::prof::now() - c_start;
    let t3 = now_ms();
    if let Some(t) = &tok {
        println!("{}{}", pending, stream.finish());
        println!(
            "kronos: textul generat `{}`{}",
            t.decode(&out).replace('\n', "\\n"),
            if ended { " (oprit la simbolul de sfarsit)" } else { "" }
        );
        println!("kronos: simboluri generate: {:?}", out);
        if o.no_screen {
            println!("kronos: textul a fost scris doar la sfarsit (--fara-ecran)");
        }
        if let (true, Some(hist)) = (o.ask, &o.history) {
            let answer = String::from(t.decode(&out).trim_start().lines().next().unwrap_or("").trim());
            println!("kronos: raspuns: {}", answer);
            let mut all = read_all(hist).ok().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
            // C215-1: the new exchange is appended; `all` is only for the count in the line below.
            let one = alloc::format!("{}{}\n{}{}\n\n", ASK_Q, text_of(&o.words).rsplit(ASK_Q).next().unwrap_or("").split('\n').next().unwrap_or(""), ASK_A, answer);
            all += &one;
            match append(hist, one.as_bytes()) {
                Ok(()) => println!("kronos: istoric salvat in {} ({} schimburi; {} folosite acum)", hist, history_turns(&all).len(), ask_turns),
                Err(e) => println!("kronos: istoricul NU s-a salvat: {}", e),
            }
        }
    } else {
        println!("kronos: continuare: {:?}", out);
    }
    if let Some(p) = o.penalty {
        println!("kronos: penalizarea repetitiilor {} (fara --repetitie: alegerea greedy simpla)", p);
    }
    let gen_ms = (t3 - t2).max(1);
    println!(
        "kronos: textul dat ({} simboluri) in {} ms; {} simboluri noi in {} ms = {}.{} simboluri/s",
        o.ids.len(),
        t2 - t1,
        out.len(),
        t3 - t2,
        out.len() as u64 * 1000 / gen_ms,
        out.len() as u64 * 10000 / gen_ms % 10
    );
    if o.profile {
        // `out.len() - 1` forward passes ran after the given text (the first new token comes from the text's pass).
        profile_report(&m, out.len().saturating_sub(1), c_total, c_screen, c_pick, per_ms);
    }
    kgr::stop_pool();
    if let Some(g) = gpu_done {
        // P6-66 (C-87 item 1): the board and the processor on the same text, in the same report.
        let same = g.tokens[..] == out[..];
        let cpu_x100 = out.len() as u64 * 100_000 / gen_ms;
        let board = match g.per_s_x100 {
            Some(v) => alloc::format!("{}.{:02} simboluri/s (ceasul placii)", v / 100, v % 100),
            None => String::from("? simboluri/s (fara randul de viteza al nucleului)"),
        };
        println!(
            "kronos: comparatie: placa{} {} / procesor {}.{:02} simboluri/s; simbolurile {}",
            if g.sim { " (SIMULARE)" } else { "" },
            board,
            cpu_x100 / 100,
            cpu_x100 % 100,
            if same { "IDENTICE" } else { "DIFERITE" }
        );
        if !same {
            println!("kronos: placa {:?}, procesor {:?}", g.tokens, out);
            return 1;
        }
    }
    0
}
