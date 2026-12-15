//! K6-03: large memory regions for programs. `/bin/memorie` asks for 1 GiB with `mem_map`, writes and checks it, frees
//! it, then a small region and a refused request. Here: the program must exit with 0, use 2 MiB pages, and every frame
//! must come back when it ends (freed regions and the region left for the kernel to free at exit).

use crate::mem::frame;
use crate::sched;

pub fn run() {
    // P6-470: the P6-444 check measures the ordered list itself, so the per-size lists are off for it.
    let was = crate::mem::heap::set_cache_limit(0);
    free_order();
    crate::mem::heap::set_cache_limit(was);
    holes_513();
    large_513();
    sizes_intact();
    steps_513();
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

/// P6-470 (C-197, the centre's note of 14 Dec 18:25: on the board `lista libera` grew from 742 317 to 1 291 968 nodes
/// per #513 step in 20 000 steps, with the heap constant). The shape of a #513 step on the processor: thousands of small
/// blocks taken and given back every step (the launches' texts and buffers), a few larger buffers, and every 100th step a
/// row that stays (the `procesorul in pasul` rows, the board's samples). With one first-fit list, each kept row lands in a
/// hole at the low end and cuts it in two, so the list gets longer and every later small request walks past more holes.
/// Witness (per-size lists off): the walk per step at the end must be clearly above the one at the start. Then the same
/// with the per-size lists on: the walk per step must stay small and flat.
fn holes_513() {
    let was = crate::mem::heap::set_cache_limit(0);
    let old = holes_probe(10_000);
    crate::mem::heap::set_cache_limit(crate::mem::heap::CACHE_MAX_SIZE);
    let new = holes_probe(10_000);
    crate::mem::heap::set_cache_limit(was);
    crate::info!(
        "test: memorie: gaurile #513 (P6-470): martor fara liste pe marimi: {} -> {} noduri pe pas, {} -> {} blocuri libere; cu listele pe marimi: {} -> {} noduri pe pas, {} -> {} blocuri libere",
        old.0, old.1, old.2, old.3, new.0, new.1, new.2, new.3
    );
    assert!(old.1 >= old.0 + old.0 / 4 && old.3 > old.2 + 20, "memorie: martorul nu creste: proba n-ar vedea gaurile");
    assert!(new.1 <= 100 && new.1 <= new.0 + 20, "memorie: cu listele pe marimi lista libera tot creste: {} -> {}", new.0, new.1);
    crate::info!("test: memorie: lista libera constanta pe pasii #513 (P6-470)");
}

/// P6-477 (C-197, the centre's note of 15 Dec 07:05: with the per-size lists up to 4 KiB the board still walked 0.5-2
/// million nodes per #513 step). A step also takes hundreds of blocks above 4 KiB (the requests counted on the real step in
/// SIMULARE: 4 KiB - 4 MiB, most of them up to 128 KiB), on a list with ~700 holes as on the board. Witness (the lists up
/// to 4 KiB, as in P6-470): above the 10 000 nodes per step of rule P1; with the lists up to 4 MiB: below it.
fn large_513() {
    const MAX: u64 = 10_000;
    let was = crate::mem::heap::set_cache_limit(crate::mem::heap::CACHE_SMALL);
    let old = large_probe(200);
    crate::mem::heap::set_cache_limit(crate::mem::heap::CACHE_MAX_SIZE);
    let new = large_probe(1_000);
    crate::mem::heap::set_cache_limit(was);
    crate::info!(
        "test: memorie: blocurile mari #513 (P6-477): {} gauri; martor (liste pana la 4 KiB): {} noduri pe pas; cu liste pana la 4 MiB: {} noduri pe pas (pragul {}), heap-ul crescut de {} ori dupa pasul 1",
        new.0, old.1, new.1, MAX, new.2
    );
    assert!(old.1 > MAX, "memorie: martorul parcurge doar {} noduri pe pas: proba n-ar vedea cererile mari", old.1);
    assert!(new.1 <= MAX, "memorie: cererile mari parcurg tot {} noduri pe pas", new.1);
    assert!(new.2 <= 1, "memorie: heap-ul creste in pasi ({} ori)", new.2);
    crate::info!("test: memorie: blocurile mari nu mai parcurg lista libera (P6-477)");
}

/// P6-477: `steps` steps as above; (free blocks before the steps, nodes walked per step over the last 100 steps, times the
/// heap grew after step 1).
fn large_probe(steps: usize) -> (usize, u64, u64) {
    use alloc::vec::Vec;
    // ~700 holes in the ordered list: every second block of a row given back while the per-size lists are off.
    let limit = crate::mem::heap::set_cache_limit(0);
    let mut row: Vec<Option<Vec<u8>>> = (0..1_400usize).map(|i| Some(alloc::vec![0u8; 512 + (i * 7 % 29) * 128])).collect();
    for b in row.iter_mut().step_by(2) {
        *b = None;
    }
    crate::mem::heap::set_cache_limit(limit);
    let holes = crate::mem::heap::free_list().0;
    let mut held: Vec<Vec<u8>> = Vec::with_capacity(256);
    let mut kept: Vec<Vec<u8>> = Vec::with_capacity(steps / 100 + 1);
    let (mut w_end, mut grows) = (0u64, 0u64);
    for k in 1..=steps {
        if k + 100 == steps + 1 {
            w_end = crate::mem::heap::work().0;
        }
        for i in 0..240usize {
            // 4 KiB ... 128 KiB, the same sizes every step, in another order.
            held.push(Vec::with_capacity(4_097 + ((i * 37 + k) % 240) * 520));
        }
        held.push(Vec::with_capacity(3 * 1024 * 1024 + 5));
        // Above the per-size lists: stays with the ordered list.
        held.push(Vec::with_capacity(5 * 1024 * 1024));
        // A vector that grows while it is filled (a command buffer).
        let mut grown: Vec<u32> = Vec::new();
        for v in 0..40_000u32 {
            grown.push(v);
        }
        if k % 100 == 0 {
            kept.push(alloc::vec![1u8; 6_000]);
        }
        held.clear();
        drop(grown);
        if k == 1 {
            grows = crate::mem::heap::work().1;
        }
    }
    let (w, g, _) = crate::mem::heap::work();
    (holes, (w - w_end) / 100, g - grows)
}

/// P6-477: blocks of sizes around every list's size, all held at once, each filled with its own byte: no block may
/// change another, also when they are given back and taken again in another order; the bytes in use return to the start.
fn sizes_intact() {
    use alloc::vec::Vec;
    let mut sizes: Vec<usize> = Vec::new();
    let mut low = 2_048usize;
    while low <= 1024 * 1024 {
        for part in 8..16 {
            let s = low / 8 * part;
            sizes.extend([s - 1, s, s + 1]);
        }
        low *= 2;
    }
    let before = crate::mem::heap::stats().0;
    for round in 0..3usize {
        let n = sizes.len();
        let mut held: Vec<(u8, Vec<u8>)> = Vec::with_capacity(n);
        for i in 0..n {
            let mark = (i * 31 + round) as u8;
            held.push((mark, alloc::vec![mark; sizes[(i * 7 + round) % n]]));
        }
        for (i, (mark, b)) in held.iter().enumerate() {
            assert!(b.iter().all(|x| x == mark), "memorie: blocul {} ({} octeti) a fost scris de altul", i, b.len());
        }
    }
    drop(sizes);
    let after = crate::mem::heap::stats().0;
    assert!(after <= before, "memorie: {} octeti folositi inainte, {} dupa", before, after);
    crate::info!("test: memorie: blocurile de toate marimile raman intregi (P6-477)");
}

/// P6-470: `steps` steps of the shape above; (walk per step at steps 901-1000, walk per step over the last 100 steps,
/// free blocks after step 1000, free blocks at the end). The kept rows are dropped at the end.
fn holes_probe(steps: usize) -> (u64, u64, usize, usize) {
    use alloc::string::String;
    use alloc::vec::Vec;
    let mut kept: Vec<String> = Vec::with_capacity(steps / 100 + 1);
    let mut held: Vec<Vec<u8>> = Vec::with_capacity(64);
    let (mut w900, mut walk_start, mut w_end, mut blocks_start) = (0u64, 0u64, 0u64, 0usize);
    for k in 1..=steps {
        if k == 901 {
            w900 = crate::mem::heap::work().0;
        }
        if k + 100 == steps + 1 {
            w_end = crate::mem::heap::work().0;
        }
        // Small blocks of a step: taken in a batch, given back at the end of the step.
        for i in 0..64usize {
            held.push(alloc::vec![k as u8; 24 + ((i * 37 + k) % 23) * 16]);
            // The row that stays is written in the middle of the step, while the step's blocks are still taken.
            if i == 10 && k % 100 == 0 {
                kept.push(alloc::format!("procesorul in pasul {}: pregatit aici 7200, asteptarea partilor 57000", k));
            }
        }
        let big: Vec<u8> = alloc::vec![0u8; 12 * 1024 + (k % 3) * 4096];
        held.clear();
        drop(big);
        if k == 1000 {
            walk_start = (crate::mem::heap::work().0 - w900) / 100;
            blocks_start = crate::mem::heap::free_list().0;
        }
    }
    let walk_end = (crate::mem::heap::work().0 - w_end) / 100;
    let blocks_end = crate::mem::heap::free_list().0;
    drop(kept);
    (walk_start, walk_end, blocks_start, blocks_end)
}

/// P6-465 (C-197, the centre's note of 14 Dec 07:40: "a QEMU test that shows the heap constant over 50 000 steps"; note
/// Cyber-GPU `C-197_scurgerea_513.md` §3): the per-step memory of a long #513 run (the real step profile of
/// `nvidia-ga104` at `31c1349`, 494 launches as #513's default chain, and the real per-step series, reserved before the
/// steps as `train_513_resident` does). First the witness: the profile without a bound (`with_keep(0)`) for 5 000 steps
/// must grow the heap by ~launches x 8 bytes per step, so the check below can see a leak; then 50 000 steps the new way:
/// heap after the last step - after step 1 <= 1 MiB, free-list walk per step at the end <= 2 x the one at step 1 000.
fn steps_513() {
    use crate::drivers::pasi513_serii::probe;
    const LAUNCHES: usize = 494;
    let t0 = crate::arch::x86_64::apic::ticks();
    let old = probe(5_000, LAUNCHES, Some(0));
    crate::info!("test: memorie: pasii #513 martor (profil fara limita): {}", old.row());
    let grew = old.heap_end.saturating_sub(old.heap_start);
    assert!(grew >= 4_000 * LAUNCHES * 8, "memorie: martorul nu creste ({} o): proba n-ar vedea scurgerea", grew);
    assert!(!old.passes(), "memorie: martorul trece: proba nu deosebeste scurgerea");
    let new = probe(50_000, LAUNCHES, None);
    let ms = (crate::arch::x86_64::apic::ticks() - t0) * 1000 / crate::arch::x86_64::apic::HZ;
    crate::info!("test: memorie: pasii #513 (P6-465): {} ({} ms)", new.row(), ms);
    assert!(new.passes(), "memorie: pasii #513: heap-ul sau lista libera cresc: {}", new.row());
    assert!(new.kept <= nvidia_ga104::train_profile::PROFILE_KEEP_STEPS && new.seen == 50_000, "memorie: profilul: {} / {}", new.kept, new.seen);
    crate::info!("test: memorie: heap-ul constant pe 50000 de pasi #513 (P6-465)");
}
