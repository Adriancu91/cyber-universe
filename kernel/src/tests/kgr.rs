//! P6-27 (C-25): `/bin/kronos` — our KGR1 engine on the tiny random model of `tools/kgr-mini.py` (on the test disk,
//! /disk/kronos): F32 and Q8_0 against their float64 references (logits within the declared tolerance, the greedy
//! continuation identical), once with vectors (when the processor has AVX2 + FMA) and once scalar; a wrong SHA-256
//! must be refused (exit code 3). P6-27b: the official Kronos vectors (hub `integrare/kronos/vectori/`, copied to
//! tests/kronos): tokenizer, logits, argmax and greedy for F32 and Q8_0 (vectors and scalar), the tokenizer examples of
//! the specification, and `kronos <text>`. Every frame must come back.

use crate::mem::frame;
use crate::sched;

fn run_one(args: &[&str]) -> i64 {
    let id = crate::proc::spawn_path("/bin/kronos", args).expect("kronos nu porneste");
    crate::proc::wait(id)
}

pub fn run() {
    crate::gfx::console::self_test_block_scroll();
    let before = frame::free_frames();
    let t0 = crate::arch::x86_64::apic::ticks();
    let f32 = ["kronos", "--verifica", "/disk/kronos/mini-f32.kgr", "/disk/kronos/mini-f32.ref"];
    let q8 = ["kronos", "--verifica", "/disk/kronos/mini-q8.kgr", "/disk/kronos/mini-q8.ref"];
    assert!(run_one(&f32) == 0, "kronos: F32 diferit de referinta");
    assert!(run_one(&q8) == 0, "kronos: Q8_0 diferit de referinta");
    let mut scalar = [""; 5];
    scalar[..4].copy_from_slice(&q8);
    scalar[4] = "--fara-vector";
    assert!(run_one(&scalar) == 0, "kronos: Q8_0 scalar diferit de referinta");
    let zero = "0000000000000000000000000000000000000000000000000000000000000000";
    let wrong = ["kronos", "--model", "/disk/kronos/mini-q8.kgr", "--suma", zero, "--simboluri", "1,2"];
    let code = run_one(&wrong);
    assert!(code == 3, "kronos: suma gresita acceptata (cod {})", code);
    let generate = ["kronos", "--model", "/disk/kronos/mini-q8.kgr", "--simboluri", "1,2,3,4,5", "--n", "8"];
    assert!(run_one(&generate) == 0, "kronos: generarea a esuat");
    // P6-27b: the official vectors, with the real w2 tokenizer inside the tiny random model.
    let vf32 = ["kronos", "--vectori", "/disk/kronos/vectori.json", "f32"];
    assert!(run_one(&vf32) == 0, "kronos: vectorii oficiali F32 nu se potrivesc");
    let vq8 = ["kronos", "--vectori", "/disk/kronos/vectori.json", "q8_0"];
    assert!(run_one(&vq8) == 0, "kronos: vectorii oficiali Q8_0 nu se potrivesc");
    let vq8s = ["kronos", "--vectori", "/disk/kronos/vectori.json", "q8_0", "--fara-vector"];
    assert!(run_one(&vq8s) == 0, "kronos: vectorii oficiali Q8_0 scalar nu se potrivesc");
    // P6-148 (C-158 point 10): Kronos's bpb exam on the CPU, on a small text (the exam's cut, windows, the cache check).
    let exam = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--examen", "/disk/kronos/validare.txt", "--caractere", "500", "--examen-verifica"];
    assert!(run_one(&exam) == 0, "kronos: examenul bpb a esuat");
    let exam2 = ["kronos", "--model", "/disk/kronos/mic_f32.kgr", "--examen", "/disk/kronos/validare.txt", "--caractere", "200"];
    assert!(run_one(&exam2) == 0, "kronos: examenul bpb (f32, 200 caractere) a esuat");
    // P6-432 b (C-197): the group of texts (Kronos's `bpb_romana_curat` = the sum of the bits / the sum of the bytes over
    // its three clean validations); the second text has "\r\n" lines (Kronos reads text with Python's newlines). The
    // same text twice must give exactly the bpb of one; a missing text refuses the group (no number over fewer texts).
    let group = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--examen", "/disk/kronos/validare.txt", "--examen", "/disk/kronos/validare_web.txt", "--caractere", "500"];
    assert!(run_one(&group) == 0, "kronos: examenul pe grupul de 2 texte a esuat");
    let twice = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--examen", "/disk/kronos/validare_web.txt", "--examen", "/disk/kronos/validare_web.txt", "--caractere", "500"];
    assert!(run_one(&twice) == 0, "kronos: examenul pe acelasi text de 2 ori a esuat");
    let crlf = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--examen", "/disk/kronos/validare_web.txt", "--caractere", "300"];
    assert!(run_one(&crlf) == 0, "kronos: examenul pe textul cu \\r\\n (300 caractere) a esuat");
    let missing = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--examen", "/disk/kronos/validare.txt", "--examen", "/disk/kronos/lipsa.txt", "--caractere", "500"];
    let code = run_one(&missing);
    assert!(code == 4, "kronos: grupul cu un text lipsa nu a fost refuzat (cod {})", code);
    // P6-450 (C-198 step 1.5): Kronos's other notes. `examen_bpb` takes the first characters as they are (300 of the
    // "\r\n" text, not cut at a line: 300 characters, the piece's SHA-256 = Python's `read_text()[:300]`); a witness is
    // cut as the Romanian texts (the same 207 characters and the same bpb as `--examen` on that text, above).
    let bpb = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--examen-bpb", "/disk/kronos/validare_web.txt", "--caractere", "300"];
    assert!(run_one(&bpb) == 0, "kronos: examen_bpb a esuat");
    let witness = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--martor", "cod=/disk/kronos/validare_web.txt", "--caractere", "300"];
    assert!(run_one(&witness) == 0, "kronos: martorul cod a esuat");
    // All five at once from the fixed places (`--note-kronos`), then the same folder without fabule (refused before
    // any exam, no line of notes), and the arguments refused. Few characters: every exam is seconds under TCG.
    let all = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--note-kronos", "/disk/kronos/note/", "--caractere", "200"];
    assert!(run_one(&all) == 0, "kronos: --note-kronos a esuat");
    let gap = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--note-kronos", "/disk/kronos/note-lipsa", "--caractere", "200"];
    let code = run_one(&gap);
    assert!(code == 4, "kronos: --note-kronos cu un text lipsa nu a fost refuzat (cod {})", code);
    let both = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--note-kronos", "/disk/kronos/note", "--examen", "/disk/kronos/validare.txt"];
    let code = run_one(&both);
    assert!(code == 2, "kronos: --note-kronos cu --examen nu a fost refuzat (cod {})", code);
    let bad = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--martor", "cod"];
    let code = run_one(&bad);
    assert!(code == 2, "kronos: --martor fara = nu a fost refuzat (cod {})", code);
    for text in [&["<|endoftext|>Ana"][..], &["991", "07"], &["x", "=", "1234;"]] {
        let mut a = alloc::vec!["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--codeaza"];
        a.extend_from_slice(text);
        assert!(run_one(&a) == 0, "kronos: codarea {:?} nu se decodeaza inapoi", text);
    }
    let words = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "5", "--profil", "Ana", "are", "mere."];
    assert!(run_one(&words) == 0, "kronos: kronos <text> a esuat");
    // P6-29: the thread pool with more threads than processors (workers yield) must still match the reference.
    let pool = ["kronos", "--verifica", "/disk/kronos/mini-q8.kgr", "/disk/kronos/mini-q8.ref", "--fire", "4"];
    assert!(run_one(&pool) == 0, "kronos: Q8_0 pe 4 fire diferit de referinta");
    // P6-43 (C-59): the pool alone, the number of parts changing at every job (workers without a part are not waited
    // for, and must still take the next job that has one for them).
    let pool_test = ["kronos", "--test-fire", "6"];
    assert!(run_one(&pool_test) == 0, "kronos: testul grupului de fire a esuat");
    // P6-45 (C-59, „bucățele”): the pool in pieces mode (every element once, any thread), then the same tokens as the
    // reference with 8 pieces per thread on 4 threads, and the control texts.
    let pool_pieces = ["kronos", "--test-fire", "6", "--bucati", "8"];
    assert!(run_one(&pool_pieces) == 0, "kronos: testul grupului de fire cu bucati a esuat");
    let pieces = ["kronos", "--verifica", "/disk/kronos/mini-q8.kgr", "/disk/kronos/mini-q8.ref", "--fire", "4", "--bucati", "8"];
    assert!(run_one(&pieces) == 0, "kronos: Q8_0 cu bucati diferit de referinta");
    let control_pieces = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--control", "--fire", "3", "--bucati", "4"];
    assert!(run_one(&control_pieces) == 0, "kronos: --control cu bucati nu trece");
    // P6-45 step 4 (C-59, idea 3): a generated token as ONE block (no bell between the computations): the block alone
    // (stages that need the whole stage before), then the same tokens as the reference (Q8_0 on 4 threads, F32 on 3 with
    // 8 pieces per thread) and the control texts.
    let block_test = ["kronos", "--test-fire", "6", "--bloc"];
    assert!(run_one(&block_test) == 0, "kronos: testul blocului a esuat");
    let block_q8 = ["kronos", "--verifica", "/disk/kronos/mini-q8.kgr", "/disk/kronos/mini-q8.ref", "--fire", "4", "--bloc"];
    assert!(run_one(&block_q8) == 0, "kronos: Q8_0 intr-un bloc diferit de referinta");
    let block_f32 = ["kronos", "--verifica", "/disk/kronos/mini-f32.kgr", "/disk/kronos/mini-f32.ref", "--fire", "3", "--bloc", "--bucati", "8"];
    assert!(run_one(&block_f32) == 0, "kronos: F32 intr-un bloc cu bucati diferit de referinta");
    let block_control = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--control", "--fire", "3", "--bloc"];
    assert!(run_one(&block_control) == 0, "kronos: --control intr-un bloc nu trece");
    let block_profile = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "5", "--profil", "--fire", "3", "--bloc", "Ana", "are", "mere."];
    assert!(run_one(&block_profile) == 0, "kronos: --profil intr-un bloc a esuat");
    // P6-47 (C-67): waiting threads that never yield: refused with more threads than processors, allowed otherwise;
    // the same control texts in a block on 2 threads (on 2 processors: never yielding; on 1: refused, yielding).
    let no_yield_refused = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "3", "--profil", "--fire", "3", "--bloc", "--fara-cedari", "Ana"];
    assert!(run_one(&no_yield_refused) == 0, "kronos: --fara-cedari refuzat a esuat");
    let no_yield_profile = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "3", "--profil", "--fire", "1", "--bloc", "--fara-cedari", "Ana"];
    assert!(run_one(&no_yield_profile) == 0, "kronos: --profil cu --fara-cedari a esuat");
    let no_yield_control = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--control", "--fire", "2", "--bloc", "--fara-cedari"];
    assert!(run_one(&no_yield_control) == 0, "kronos: --control cu --fara-cedari nu trece");
    // P6-45 step 3 (C-59, „echipe”): the wait in two steps (teams of 3 on up to 7 parts: a last team cut short, team 0
    // led by the main thread), then the same tokens as the reference and the control texts with teams.
    let team_test = ["kronos", "--test-fire", "7", "--echipe", "3"];
    assert!(run_one(&team_test) == 0, "kronos: testul grupului de fire cu echipe a esuat");
    let team_q8 = ["kronos", "--verifica", "/disk/kronos/mini-q8.kgr", "/disk/kronos/mini-q8.ref", "--fire", "5", "--echipe", "2"];
    assert!(run_one(&team_q8) == 0, "kronos: Q8_0 cu echipe diferit de referinta");
    let team_control = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--control", "--fire", "4", "--echipe", "2", "--bucati", "4"];
    assert!(run_one(&team_control) == 0, "kronos: --control cu echipe nu trece");
    // P6-39: the projection on its own thread count (1 of 4, and 3 = not a divisor of the heads): the same tokens.
    for n in ["1", "3"] {
        let proj = ["kronos", "--verifica", "/disk/kronos/mini-q8.kgr", "/disk/kronos/mini-q8.ref", "--fire", "4", "--fire-proiectie", n];
        assert!(run_one(&proj) == 0, "kronos: Q8_0 cu proiectia pe alt numar de fire diferit de referinta");
    }
    // P6-36: text only at the end, 3 threads (more than the tiny model's processors here): the same tokens.
    let quiet = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "5", "--fara-ecran", "--fire", "3", "Ana", "are", "mere."];
    assert!(run_one(&quiet) == 0, "kronos: --fara-ecran a esuat");
    let penalty = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "5", "--repetitie", "1.5", "Ana", "are", "mere."];
    assert!(run_one(&penalty) == 0, "kronos: --repetitie a esuat");
    // P6-61 (C-84 item 3): Kronos as an assistant — a question, then a second one that sees the first in the history.
    let _ = crate::fs::remove("/etc/conversatie.txt");
    let ask = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "12", "--istoric", "/etc/conversatie.txt", "--intreaba", "Ce", "faci?"];
    assert!(run_one(&ask) == 0, "kronos: --intreaba a esuat");
    // P6-TUF-72: the terminal form, `kronos intreaba "<intrebare>"` (the quotes are the shell's, kept in one word here).
    let ask2 = ["kronos", "intreaba", "\"Si", "acum?\"", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "12", "--istoric", "/etc/conversatie.txt"];
    assert!(run_one(&ask2) == 0, "kronos: --intreaba (a doua) a esuat");
    let h = crate::fs::read_all("/etc/conversatie.txt").unwrap_or_default();
    let h = core::str::from_utf8(&h).unwrap_or("");
    assert!(h.matches("Intrebare: ").count() == 2 && h.contains("Intrebare: Ce faci?\nRaspuns: ") && h.contains("Intrebare: Si acum?\n"), "kronos: istoricul: {:?}", h);
    crate::info!("test: kronos --intreaba: 2 schimburi in istoric OK");
    // P6-65 (C-87 item 3): a conversation typed at the keyboard, the model loaded once; the second question on two lines
    // (`\` at the end); `gata` ends it. Both exchanges are in the history.
    let _ = crate::fs::remove("/etc/conversatie2.txt");
    let chat = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--n", "12", "--istoric", "/etc/conversatie2.txt", "--conversatie"];
    let id = crate::proc::spawn_path("/bin/kronos", &chat).expect("kronos nu porneste");
    for line in ["Ce faci?", "Spune\\", "mai mult.", "gata"] {
        for ch in line.chars().chain(core::iter::once('\n')) {
            while crate::drivers::keyboard::pending() > 32 {
                sched::sleep_ms(5);
            }
            use crate::drivers::keyboard::{Key, push_key};
            push_key(if ch == '\n' { Key::Enter } else { Key::Char(ch) });
        }
    }
    assert!(crate::proc::wait(id) == 0, "kronos: --conversatie a esuat");
    let h = crate::fs::read_all("/etc/conversatie2.txt").unwrap_or_default();
    let h = core::str::from_utf8(&h).unwrap_or("");
    assert!(h.matches("Intrebare: ").count() == 2 && h.contains("Intrebare: Ce faci?\nRaspuns: ") && h.contains("Intrebare: Spune mai mult.\nRaspuns: "), "kronos: conversatia: {:?}", h);
    let bad = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--conversatie", "--gpu"];
    assert!(run_one(&bad) == 2, "kronos: --conversatie --gpu acceptat");
    crate::info!("test: kronos --conversatie: 2 intrebari tastate, istoric OK");
    // P6-38 (C-46): the control texts of a known model (here the tiny model of the official vectors) must pass; an
    // unknown model has none (exit 1). The default choice (P6-60): #513 before #477 before #459 before any other .kgr, and the built-in sum
    // of the chosen name must refuse a file that is not that model (exit 3).
    let control = ["kronos", "--model", "/disk/kronos/mic_q8_0.kgr", "--control"];
    assert!(run_one(&control) == 0, "kronos: --control pe modelul mic nu trece");
    let unknown = ["kronos", "--model", "/disk/kronos/mini-q8.kgr", "--control"];
    let code = run_one(&unknown);
    assert!(code == 1, "kronos: --control pe un model necunoscut a dat codul {}", code);
    for dir in ["/disk/kronos-513", "/disk/kronos-477", "/disk/kronos-459"] {
        let pick = ["kronos", "--dosar", dir, "--simboluri", "1,2"];
        let code = run_one(&pick);
        assert!(code == 3, "kronos: {}: copia modelului mic cu numele modelului mare acceptata (cod {})", dir, code);
    }
    card_checks();
    let ms = (crate::arch::x86_64::apic::ticks() - t0) * 1000 / crate::arch::x86_64::apic::HZ;
    while sched::alive() > 1 {
        sched::sleep_ms(10);
    }
    assert!(frame::free_frames() == before, "kronos: {} cadre libere inainte, {} dupa", before, frame::free_frames());
    crate::info!(
        "test: kronos: motorul KGR1 = referinta (F32, Q8_0, vectori si scalar), suma gresita refuzata, vectorii oficiali Kronos si tokenizerul trec, control si alegerea modelului (513 > 477 > 459) OK, {} ms, pe {} nuclee; cadre libere identice",
        ms,
        sched::running_cpus()
    );
}

/// P6-177 (C-157 point 8): the model card picks the compute pack before `kronos --gpu` uploads anything. The tiny
/// test model (Q8_0, a form never run on the board) → "PROBA NECESARA"; the #513 and #651 cards → proved on the board;
/// an F32 file, an untied head and a broken file → refused, nothing would run on the board.
fn card_checks() {
    use crate::drivers::gpu_i14::{card_choice, card_vs_tensors, read_kgr1};
    use nvidia_ga104::transfer::I11_DEFAULT_BYTES as I11_BOARD_BYTES;
    use nvidia_ga104::kronos_diag::TokenList;
    use nvidia_ga104::kronos_layer::Prog;
    use nvidia_ga104::kronos_speed as ks;
    use alloc::vec::Vec;
    use gpu_compute::card::{KeyValue, kgr1_header, kronos_keys};
    let show = |name: &str, rows: &[alloc::string::String]| {
        for r in rows {
            crate::info!("kronos: fisa {}: {}", name, r);
        }
    };
    let mic = crate::fs::read_all("/disk/kronos/mic_q8_0.kgr").expect("fisa: lipseste mic_q8_0.kgr");
    let (r, rows) = card_choice(&mic);
    show("mic_q8_0", &rows);
    assert!(r == Ok(false) && rows.iter().any(|x| x.contains("PROBA NECESARA")), "fisa: modelul mic: {:?} {:?}", r, rows);
    for (name, form) in [("#513", (12, 12, 768, 512, 16_384)), ("#651", (24, 12, 768, 512, 16_384))] {
        let (l, h, e, c, v) = form;
        let (r, rows) = card_choice(&kgr1_header(&kronos_keys(l, h, e, c, v)));
        show(name, &rows);
        assert!(r == Ok(true) && rows.iter().any(|x| x.contains("dovedit pe placa")), "fisa {}: {:?} {:?}", name, r, rows);
        // P6-180: the card's limits (the pack's list + argmax) = the numbers `ModelLimits::of_lists` gives from the
        // shapes, as `run_model` computes them = the numbers of Cyber-GPU's reference card.
        let (l, h, e, c, v) = (l as usize, h as usize, e as usize, c as usize, v as usize);
        let shape = gpu_compute::layer::Shape { e, heads: h, eps: 1e-5 };
        let reference = if l == 12 { ks::card_k513() } else { ks::card_k651() };
        let list: TokenList = nvidia_ga104::packs::select(&reference).expect("pachetul fisei de referinta").pack.list;
        let from_shapes = ks::ModelLimits::of_lists(&shape, l, v, c, I11_BOARD_BYTES, &[list], &[Prog::Argmax]).expect("limitele din forme");
        let from_ref = ks::ModelLimits::of_card_lists(&reference, I11_BOARD_BYTES, &[list], &[Prog::Argmax]).expect("limitele fisei de referinta");
        assert!(from_ref.lines() == from_shapes.lines(), "fisa {}: referinta {:?} / forme {:?}", name, from_ref.lines(), from_shapes.lines());
        for x in from_shapes.lines() {
            let want = alloc::format!("limitele din fisa (cu argmax pe placa): {}", x);
            assert!(rows.iter().any(|r| *r == want), "fisa {}: lipseste {:?} in {:?}", name, want, rows);
        }
    }
    // P6-180: the card must describe the tensors: the tiny model's own card agrees, #513's card in front of the tiny
    // model's tensors is refused.
    let m = read_kgr1(&mic).expect("fisa: modelul mic se citeste");
    assert!(card_vs_tensors(&mic, &m).is_none(), "fisa: modelul mic nu se potriveste cu fisa lui");
    let wrong = card_vs_tensors(&kgr1_header(&kronos_keys(12, 12, 768, 512, 16_384)), &m);
    crate::info!("kronos: fisa #513 langa tensorii modelului mic: {:?}", wrong);
    assert!(wrong.as_deref().is_some_and(|x| x.starts_with("REFUZ: fisa modelului nu se potriveste cu tensorii")), "fisa gresita: {:?}", wrong);
    let f32m = crate::fs::read_all("/disk/kronos/mini-f32.kgr").expect("fisa: lipseste mini-f32.kgr");
    let (r, rows) = card_choice(&f32m);
    show("mini-f32", &rows);
    assert!(r.is_err() && rows.iter().any(|x| x.starts_with("REFUZ:")) && rows.iter().any(|x| x.contains("`f32`")), "fisa f32: {:?} {:?}", r, rows);
    let untied: Vec<(&str, KeyValue<'_>)> = kronos_keys(12, 12, 768, 512, 16_384)
        .into_iter()
        .map(|(k, v)| if k == "cap_legat" { (k, KeyValue::Int(0)) } else { (k, v) })
        .collect();
    let (r, rows) = card_choice(&kgr1_header(&untied));
    show("cap nelegat", &rows);
    assert!(r.is_err() && rows.iter().any(|x| x.contains("capul nu e legat")), "fisa cap nelegat: {:?} {:?}", r, rows);
    let (r, rows) = card_choice(&mic[..20]);
    show("taiat", &rows);
    assert!(r.is_err() && rows.len() == 1 && rows[0].starts_with("REFUZ: fisa modelului"), "fisa taiata: {:?} {:?}", r, rows);
    crate::info!("test: fisa modelului: mic = PROBA NECESARA, #513 si #651 dovedite pe placa (limitele din fisa = limitele din forme), fisa = tensorii, f32 / cap nelegat / fisier taiat / fisa straina refuzate OK");
}
