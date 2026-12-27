//! P6-481 (C-198 step 1.5): Kronos's notes on a model with the real sizes of #513 (`tools/kgr-mare.py`: embedding 768,
//! context 512, vocabulary 16 384, a file of 374 MiB), with the very command of the workstation. On 15 December that
//! command stopped there with "memory allocation of 33554432 bytes failed": the logits of one whole window (512 x 16 384
//! floats) did not fit in the program's heap, and every test model was too small to show it. Every frame must come back.
//! P6-642 (C-210 A5, L-5): with `test-kronos-note-mare-16` the model has the shape of #513 grown with `--mareste-16`
//! (16 layers x E 768, 482 MiB) and all 16 layers are computed: the notes of a grown model, on the processor.

use crate::mem::frame;

pub fn run() {
    let before = frame::free_frames();
    let t0 = crate::arch::x86_64::apic::ticks();
    let args = ["kronos", "--model", "/disk/antrenare/punct-513/model_513_pas_481.kgr", "--note-kronos", "/disk/antrenare"];
    let id = crate::proc::spawn_path("/bin/kronos", &args).expect("kronos nu porneste");
    let code = crate::proc::wait(id);
    crate::info!("test: note-mare: cod {}, {} s", code, (crate::arch::x86_64::apic::ticks() - t0) / crate::arch::x86_64::apic::HZ);
    assert!(code == 0, "note-mare: --note-kronos pe un model cat #513 a esuat (cod {})", code);
    while crate::sched::alive() > 1 {
        crate::sched::sleep_ms(10);
    }
    let after = frame::free_frames();
    assert!(after == before, "note-mare: cadre pierdute ({} -> {})", before, after);
    crate::info!("test: note-mare: notele lui Kronos pe un model cat #513 OK");
    #[cfg(feature = "test-kronos-note-mare-16")]
    crate::info!("test: note-mare-16: notele lui Kronos pe un model de 16 straturi x E 768 (marit, 482 MiB), toate 16 calculate, OK");
}
