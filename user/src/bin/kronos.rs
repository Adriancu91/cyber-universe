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
    /// `--dosar` (P6-38): where the default model is looked for.
    dir: Option<String>,
    /// `--control` (P6-38): the control texts of the known model.
    control: bool,
    reference: Option<String>,
    ids: Vec<u32>,
    n: usize,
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
        dir: None,
        control: false,
        reference: None,
        ids: Vec::new(),
        n: 32,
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
            "--n" => o.n = val()?.parse().map_err(|_| String::from("--n cere un numar"))?,
            "--bucati" => o.pieces = Some(val()?.parse().map_err(|_| String::from("--bucati cere un numar"))?),
            "--fire-proiectie" => o.proj_threads = Some(val()?.parse().map_err(|_| String::from("--fire-proiectie cere un numar"))?),
            "--fire" => o.threads = Some(val()?.parse().map_err(|_| String::from("--fire cere un numar"))?),
            "--fara-vector" => o.scalar = true,
            "--bloc" => o.block = true,
            "--echipe" => o.team = Some(val()?.parse().map_err(|_| String::from("--echipe cere un numar"))?),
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
            "--gpu" => o.gpu = Some(false),
            "--gpu-sim" => o.gpu = Some(true),
            "--verificare-nucleu" => o.kernel_check = true,
            "--strica-verificarea" => o.spoil = Some(val()?.parse().map_err(|_| String::from("--strica-verificarea cere o pozitie"))?),
            "--istoric" => o.history = Some(val()?.into()),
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

/// The history's exchanges, oldest first: `(question, answer)` from `Intrebare: ...` / `Raspuns: ...` lines.
fn history_turns(text: &str) -> Vec<(String, String)> {
    let mut turns = Vec::new();
    let mut q: Option<String> = None;
    for line in text.lines() {
        if let Some(x) = line.strip_prefix(ASK_Q) {
            q = Some(x.trim().into());
        } else if let (Some(x), Some(qq)) = (line.strip_prefix(ASK_A), q.take()) {
            turns.push((qq, String::from(x.trim())));
        }
    }
    turns
}

/// The prompt: as many of the latest exchanges as fit in about 3/4 of the context, then the question.
fn ask_prompt(tok: &Tokenizer, turns: &[(String, String)], question: &str, context: usize) -> (String, usize) {
    let tail = alloc::format!("{}{}\n{}", ASK_Q, question, ASK_A.trim_end());
    let mut first = 0;
    loop {
        let mut p = String::new();
        for (q, a) in &turns[first..] {
            p += &alloc::format!("{}{}\n{}{}\n\n", ASK_Q, q, ASK_A, a);
        }
        p += &tail;
        if first == turns.len() || tok.encode(&p).len() <= context * 3 / 4 {
            return (p, turns.len() - first);
        }
        first += 1;
    }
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
/// the end of the answer's first line; the exchange is appended to the history.
fn answer_one(m: &mut Model, tok: &Tokenizer, hist: &str, q: &str, n: usize, context: usize) -> Result<Answer, String> {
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
    while out.len() < budget {
        let next = kgr::argmax(&logits);
        if tok.is_special(next) {
            break;
        }
        out.push(next);
        if out.len() == budget || tok.decode(&out).trim_start().contains('\n') {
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
    let text = String::from(tok.decode(&out).trim_start().lines().next().unwrap_or("").trim());
    let ms = now_ms() - t0;
    let all = old + &alloc::format!("{}{}\n{}{}\n\n", ASK_Q, q, ASK_A, text);
    let save_error = save(hist, all.as_bytes()).err();
    Ok(Answer { text, used, tokens: out.len(), ms, save_error })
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
        match answer_one(m, tok, hist, &q, n, context) {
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

    // P6-660 (C-215 (B), Adrian 28 Dec 15:41 "Da e OK designul": `centru/design/PROPUNERE-2026-12-28.md`): the chat window
    // in the panel's palette: a dark title bar with the hourglass, a left column (the model, the conversations, a small
    // "Sterge conversatia"), the bubbles TU / KRONOS, "Kronos scrie..." while it works, the input with a cyan outline and
    // "Trimite". Only the look changed: the same history, the same answer, the same two-press clear.
    pub const W: usize = 960;
    pub const H: usize = 600;
    /// The title bar's height, the left column's width.
    const BAR: usize = 40;
    const SIDE: usize = 264;
    const LINE_H: usize = 22;
    const INPUT_Y: usize = H - 76;
    const INPUT_H: usize = 36;
    /// (x, y, width, height) of "Sterge conversatia" (bottom of the left column) and of "Trimite".
    pub const CLEAR: (usize, usize, usize, usize) = (16, H - 52, SIDE - 32, 30);
    const SEND: (usize, usize, usize, usize) = (W - 16 - 108, INPUT_Y, 108, INPUT_H);
    /// The text of a bubble: characters per line at scale 2 (12 px each), the widest bubble 3/4 of the chat area.
    const CHARS: usize = 42;
    const MAX_INPUT: usize = 400;

    // The palette of the proposal (the TUF panel's, SARCINA-02); no pink.
    const BG: u32 = 0x00_06_0B_1A;
    const PANEL: u32 = 0x00_0A_13_29;
    const PANEL2: u32 = 0x00_0D_1A_36;
    const RULE: u32 = 0x00_1B_2B_52;
    const PICK: u32 = 0x00_14_26_4D;
    const CYAN: u32 = 0x00_22_D3_EE;
    const GOLD: u32 = 0x00_F5_B9_42;
    const TEXT: u32 = 0x00_E6_F1_FF;
    const DIM: u32 = 0x00_A9_B8_D4;
    const GREY: u32 = 0x00_7C_8B_A8;

    static mut PIXELS: [u32; W * H] = [0; W * H];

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
        c.fill(x, y, w, 2, DIM);
        c.fill(x, y + h - 2, w, 2, DIM);
        for r in 2..half {
            let width = (w * (half - r) / half).max(2);
            c.fill(x + (w - width) / 2, y + r, width, 1, CYAN);
        }
        for r in half..h - 2 {
            let width = (w * (r - half + 1) / half).max(2);
            c.fill(x + (w - width) / 2, y + r, width, 1, GOLD);
        }
    }

    /// The dark title bar with the mark and the name (also on the loading and failed screens).
    fn title(c: &mut Canvas, right: &str) {
        c.fill(0, 0, W, BAR, PANEL);
        c.fill(0, BAR, W, 1, RULE);
        hourglass(c, 16, 8, 16, 24);
        spaced(c, 44, 10, "KRONOS", TEXT, 2, 4);
        let right: String = right.chars().take(70).collect();
        let w = right.chars().count() * 6;
        c.text(W.saturating_sub(16 + w), 16, &right, GREY, 1);
    }

    /// What the left column says about the model.
    pub struct ModelInfo {
        pub name: String,
        pub file: String,
        pub layers: usize,
        pub emb: usize,
        pub context: usize,
        pub vocab: usize,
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
        pub model: &'a ModelInfo,
        pub input: String,
        pub status: String,
        pub asking: bool,
        pub busy: bool,
        /// The last answer's symbols and milliseconds, shown under it.
        pub last: Option<(usize, u64)>,
    }

    impl Chat<'_> {
        fn side(&self, c: &mut Canvas, turns: usize) {
            c.fill(0, BAR + 1, SIDE, H - BAR - 1, PANEL);
            c.fill(SIDE, BAR + 1, 1, H - BAR - 1, RULE);
            spaced(c, 16, BAR + 16, "MODELUL", GREY, 1, 2);
            let name: String = self.model.name.chars().take(19).collect();
            bold(c, 16, BAR + 32, &name, TEXT, 2);
            let m = self.model;
            let rows = [
                alloc::format!("{} straturi x {}, context {}", m.layers, m.emb, m.context),
                alloc::format!("~{} mil. greutati, vocabular {}", (m.params() + 500_000) / 1_000_000, m.vocab),
                String::from("pe procesor (placa video neatinsa)"),
            ];
            for (i, r) in rows.iter().enumerate() {
                c.text(16, BAR + 64 + i * 16, r, DIM, 1);
            }
            for (i, l) in wrap(&m.file, 38).iter().take(2).enumerate() {
                c.text(16, BAR + 116 + i * 14, l, GREY, 1);
            }
            c.text(16, BAR + 150, "alt model: run kronos --fereastra", GREY, 1);
            c.text(16, BAR + 164, "  --model <cale>", GREY, 1);
            let y = BAR + 200;
            spaced(c, 16, y, "CONVERSATII", GREY, 1, 2);
            c.fill(8, y + 18, SIDE - 16, 28, PICK);
            c.fill(8, y + 18, 3, 28, GOLD);
            c.text(20, y + 22, "Azi", TEXT, 2);
            c.text(64, y + 28, &alloc::format!("{} schimburi", turns), DIM, 1);
            let k = kept(self.hist);
            c.text(20, y + 58, &if k == 0 { String::from("Pastrate: niciuna") } else { alloc::format!("Pastrate: {}", k) }, DIM, 1);
            let (bx, by, bw, bh) = CLEAR;
            outline(c, bx, by, bw, bh, if self.asking { GOLD } else { RULE });
            let label = if self.asking { "Sigur? Apasa iar" } else { "Sterge conversatia" };
            c.text(bx + (bw.saturating_sub(label.chars().count() * 6)) / 2, by + 10, label, if self.asking { GOLD } else { DIM }, 1);
        }

        pub fn draw(&self, c: &mut Canvas, win: &Window) {
            c.fill(0, 0, W, H, BG);
            title(c, "Kronos continua text; raspunsul poate fi fara legatura");
            let turns = history_turns(&read_text(self.hist));
            self.side(c, turns.len());
            // The bubbles, newest at the bottom: as many as fit between the bar and the input line. Each has its label
            // above it ("TU" right, "KRONOS" left in gold).
            let left = SIDE + 16;
            let right = W - 16;
            let top = BAR + 12;
            let mut bottom = INPUT_Y - 12;
            // Under the newest answer: its symbols and time; while Kronos works, three gold squares and "Kronos scrie...".
            if self.busy {
                for i in 0..3 {
                    c.fill(left + i * 10, bottom - 10, 6, 6, GOLD);
                }
                c.text(left + 40, bottom - 12, "Kronos scrie...", GOLD, 1);
                bottom -= 22;
            } else if let Some((n, ms)) = self.last.filter(|_| !turns.is_empty()) {
                c.text(left, bottom - 12, &alloc::format!("{} simboluri - {}.{} secunde", n, ms / 1000, (ms % 1000) / 100), GREY, 1);
                bottom -= 22;
            }
            let mut bubbles: Vec<(bool, Vec<String>)> = Vec::new();
            for (q, a) in &turns {
                bubbles.push((true, wrap(q, CHARS)));
                bubbles.push((false, wrap(if a.is_empty() { "(fara raspuns)" } else { a }, CHARS)));
            }
            if self.busy {
                if let Some(q) = Some(self.input.trim()).filter(|q| !q.is_empty()) {
                    bubbles.push((true, wrap(q, CHARS)));
                }
            }
            let mut y = bottom;
            for (mine, lines) in bubbles.iter().rev() {
                let h = lines.len() * LINE_H + 8;
                if y < top + h + 18 {
                    break;
                }
                y -= h;
                let wid = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) * 12 + 20;
                let x = if *mine { right - wid } else { left };
                if *mine {
                    c.fill(x, y, wid, h, PICK);
                } else {
                    c.fill(x, y, wid, h, PANEL2);
                    outline(c, x, y, wid, h, RULE);
                }
                for (k, l) in lines.iter().enumerate() {
                    c.text(x + 10, y + 6 + k * LINE_H, l, TEXT, 2);
                }
                y -= 14;
                if *mine {
                    spaced(c, right - 14, y, "TU", GREY, 1, 2);
                } else {
                    spaced(c, x, y, "KRONOS", GOLD, 1, 2);
                }
                y -= 10;
            }
            if turns.is_empty() && !self.busy {
                c.text(left, top + 20, "Scrie o intrebare si apasa Enter sau Trimite.", DIM, 2);
            }
            // The input: a cyan frame, ">" and the end of what was typed, a cursor; "Trimite" beside it.
            let iw = SEND.0 - 12 - left;
            c.fill(left, INPUT_Y, iw, INPUT_H, PANEL);
            outline(c, left, INPUT_Y, iw, INPUT_H, CYAN);
            c.text(left + 10, INPUT_Y + 8, ">", CYAN, 2);
            let room = (iw - 48) / 12;
            let shown: Vec<char> = self.input.chars().collect();
            let from = shown.len().saturating_sub(room);
            let tail: String = shown[from..].iter().collect();
            let w = c.text(left + 34, INPUT_Y + 8, &tail, TEXT, 2);
            if !self.busy {
                c.fill(left + 34 + w, INPUT_Y + 6, 2, 24, CYAN);
            }
            let (sx, sy, sw, sh) = SEND;
            c.fill(sx, sy, sw, sh, if self.busy { RULE } else { CYAN });
            bold(c, sx + (sw - 7 * 12) / 2, sy + 8, "Trimite", BG, 2);
            // The last line: what happened (or the keys).
            c.text(left, H - 26, &self.status, GREY, 1);
            win.present_all(c);
        }

        /// The second press of "Sterge conversatia": the history goes aside.
        pub fn clear(&mut self) {
            self.asking = false;
            self.last = None;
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

    pub fn open() -> Result<(Window, Canvas<'static>), i64> {
        let win = Window::open("Kronos", W, H)?;
        // SAFETY: one window per program; the only reference to PIXELS.
        let c = Canvas::new(W, H, unsafe { &mut *core::ptr::addr_of_mut!(PIXELS) });
        Ok((win, c))
    }

    pub fn loading(win: &Window, c: &mut Canvas, what: &str) {
        c.fill(0, 0, W, H, BG);
        title(c, "");
        c.text(SIDE + 16, BAR + 40, what, DIM, 2);
        win.present_all(c);
    }

    /// P6-566: Kronos stopped before the conversation: the window says why and waits for Esc.
    pub fn failed(win: Window, mut c: Canvas, code: i64, reason: &str) {
        c.fill(0, 0, W, H, BG);
        title(&mut c, "");
        bold(&mut c, 16, BAR + 20, "Kronos nu a pornit", GOLD, 2);
        for (i, line) in wrap(super::stopped_short(code), (W - 32) / 12).iter().enumerate() {
            c.text(16, BAR + 60 + i * 26, line, TEXT, 2);
        }
        for (i, line) in wrap(reason, (W - 32) / 6).iter().take(8).enumerate() {
            c.text(16, BAR + 200 + i * 16, line, DIM, 1);
        }
        c.text(16, H - 34, "Esc: inchide", GREY, 2);
        win.present_all(&mut c);
        println!("kronos: fereastra: Kronos nu a pornit (cod {}), motivul e pe ecran", code);
        while let Some(e) = win.wait_event() {
            if matches!(e, Event::Key('\u{1b}')) {
                break;
            }
        }
    }

    fn inside((x0, y0, w, h): (usize, usize, usize, usize), x: usize, y: usize) -> bool {
        (x0..x0 + w).contains(&x) && (y0..y0 + h).contains(&y)
    }

    pub fn run(win: Window, mut c: Canvas, m: &mut Model, tok: &Tokenizer, hist: &str, n: usize, context: usize, model: &ModelInfo) -> i64 {
        let mut chat = Chat { hist, model, input: String::new(), status: String::from("Enter sau Trimite: intreaba   Esc: inchide"), asking: false, busy: false, last: None };
        println!("kronos: fereastra de conversatie cu {} (istoric {})", model.name, hist);
        chat.draw(&mut c, &win);
        while let Some(e) = win.wait_event() {
            let send = match e {
                Event::Key('\u{1b}') => break,
                Event::Key('\n') => true,
                Event::Click { x, y, buttons } if buttons & 1 != 0 && inside(SEND, x, y) => true,
                _ => false,
            };
            if send {
                let q = String::from(chat.input.trim());
                if q.is_empty() {
                    continue;
                }
                chat.asking = false;
                chat.busy = true;
                chat.status = String::from("Kronos se gandeste...");
                chat.draw(&mut c, &win);
                match answer_one(m, tok, hist, &q, n, context) {
                    Ok(a) => {
                        println!("kronos: fereastra: Kronos: {}", a.text);
                        chat.input.clear();
                        chat.last = Some((a.tokens, a.ms));
                        chat.status = match a.save_error {
                            Some(e) => alloc::format!("istoricul NU s-a salvat: {}", e),
                            None => alloc::format!("{} simboluri in {} ms ({} schimburi vechi in prompt)", a.tokens, a.ms, a.used),
                        };
                    }
                    Err(e) => chat.status = e,
                }
                chat.busy = false;
                chat.draw(&mut c, &win);
                continue;
            }
            match e {
                Event::Key('\u{8}') => {
                    chat.input.pop();
                }
                Event::Key(ch) if !ch.is_control() && (ch as u32) < 0xF700 && chat.input.chars().count() < MAX_INPUT => {
                    chat.input.push(ch);
                    chat.asking = false;
                }
                Event::Click { x, y, buttons } if buttons & 1 != 0 => {
                    if inside(CLEAR, x, y) {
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
        println!("kronos: fereastra inchisa; istoricul in {}", hist);
        0
    }
}

const ASK_Q: &str = "Intrebare: ";
const ASK_A: &str = "Raspuns: ";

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
        let hist = o.history.clone().unwrap_or_else(|| alloc::format!("{}/conversatie.txt", dir));
        // P6-660: the left column names the model, its file and its shape (a model of the OS's own runs is not one of the
        // known files, so its file name says which night and step it is).
        let info = chat_win::ModelInfo {
            name: String::from(known.map(|k| k.name).unwrap_or("model necunoscut")),
            file: String::from(path.rsplit('/').next().unwrap_or(path.as_str())),
            layers: c.layers,
            emb: c.emb,
            context: c.context,
            vocab: c.vocab,
        };
        let code = chat_win::run(win, canvas, &mut m, tok, &hist, o.n, c.context, &info);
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
            all += &alloc::format!("{}{}\n{}{}\n\n", ASK_Q, text_of(&o.words).rsplit(ASK_Q).next().unwrap_or("").split('\n').next().unwrap_or(""), ASK_A, answer);
            match save(hist, all.as_bytes()) {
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
