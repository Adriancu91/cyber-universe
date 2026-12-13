//! K6-03: large memory regions for programs. `/bin/memorie` asks for 1 GiB with `mem_map`, writes and checks it, frees
//! it, then a small region and a refused request. Here: the program must exit with 0, use 2 MiB pages, and every frame
//! must come back when it ends (freed regions and the region left for the kernel to free at exit).

use crate::mem::frame;
use crate::sched;

pub fn run() {
    free_order();
    // Warm-up run: lets kernel tables reach their working size, so the comparison below sees only the program.
    let small = crate::proc::spawn_path("/bin/memorie", &["memorie", "4"]).expect("memorie nu porneste");
    assert!(crate::proc::wait(small) == 0, "memorie 4 MiB a esuat");
    while sched::alive() > 1 {
        sched::sleep_ms(10);
    }
    let before = frame::free_frames();
    let t0 = crate::arch::x86_64::apic::ticks();
    let id = crate::proc::spawn_path("/bin/memorie", &["memorie", "1024"]).expect("memorie nu porneste");
    let code = crate::proc::wait(id);
    assert!(code == 0, "memorie a iesit cu {}", code);
    while sched::alive() > 1 {
        sched::sleep_ms(10);
    }
    let after = frame::free_frames();
    assert!(after == before, "memorie: {} cadre libere inainte, {} dupa", before, after);
    crate::info!(
        "test: memorie: 1 GiB alocat, scris, verificat si eliberat in {} ms; cadre libere identice ({})",
        (crate::arch::x86_64::apic::ticks() - t0) * 1000 / crate::arch::x86_64::apic::HZ,
        after
    );
}

/// P6-444 (C-197, the centre's note of 13 Dec 04:15: the first night in the OS stopped without its report right at the
/// end of 400 000 steps): a long #513 run kept two tiny heap blocks per step (the thermal watch's verdict text of
/// `step_dash` and `load_dash`) interleaved in memory. Freeing one set leaves N separate free blocks, and the old
/// first-fit free list walked from its head for every release: ~N^2 / 2 nodes with the heap lock held and the
/// interrupts off (400 000 steps -> ~8e10 nodes: the whole machine silent for minutes, until the watchdog restarted
/// it). Here the same shape with N = 20 000, freed in order: with the release hint the walk is linear.
fn free_order() {
    use alloc::boxed::Box;
    use alloc::vec::Vec;
    const N: usize = 20_000;
    let mut a: Vec<Box<[u8; 16]>> = Vec::with_capacity(N);
    let mut b: Vec<Box<[u8; 16]>> = Vec::with_capacity(N);
    for k in 0..N {
        a.push(Box::new([k as u8; 16]));
        b.push(Box::new([!(k as u8); 16]));
    }
    let (blocks_before, _, _) = crate::mem::heap::free_list();
    let w0 = crate::mem::heap::work().0;
    let t0 = crate::arch::x86_64::apic::ticks();
    drop(a);
    let (blocks_holes, _, _) = crate::mem::heap::free_list();
    let w1 = crate::mem::heap::work().0;
    drop(b);
    let w2 = crate::mem::heap::work().0;
    let ms = (crate::arch::x86_64::apic::ticks() - t0) * 1000 / crate::arch::x86_64::apic::HZ;
    let (blocks_after, _, _) = crate::mem::heap::free_list();
    crate::info!(
        "test: memorie: eliberarea in ordine (P6-444): {} + {} blocuri mici intercalate; dupa primul set {} blocuri libere (inainte {}), apoi {}; noduri parcurse {} + {} ({} ms)",
        N, N, blocks_holes, blocks_before, blocks_after, w1 - w0, w2 - w1, ms
    );
    assert!(blocks_holes >= blocks_before + N / 2, "memorie: gaurile nu s-au format ({} blocuri)", blocks_holes);
    assert!(w2 - w0 <= 20 * (2 * N) as u64, "memorie: eliberarea in ordine a parcurs {} noduri (patratic)", w2 - w0);
    crate::info!("test: memorie: eliberarea in ordine e liniara (P6-444)");
}
