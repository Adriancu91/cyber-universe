//! Kernel heap: makes `Box`, `Vec`, `String` from the `alloc` crate work inside the kernel.
//!
//! A first-fit free list kept sorted by address, with neighbouring free blocks merged on release.
//! The heap lives in its own virtual area and grows on demand by mapping new frames.
//! Design notes: OSDev Wiki "Memory Allocation" (description only); written for this project.
//!
//! P6-470 (C-197, centre note 14 Dec 18:25: on the board the walk grew from 742 317 to 1 291 968 free-list nodes per
//! #513 step in 20 000 steps): small blocks (at most [`CACHE_MAX_SIZE`] bytes, alignment at most [`UNIT`]) are kept on
//! their own list per size when released and handed out again from there, in constant time and without touching the
//! address-ordered list. The repeated small blocks of every step stop walking past the holes, and they stop cutting new
//! holes in the ordered list. When the ordered list has no room, the kept blocks go back into it (merged) before the heap
//! grows (P6-477: only when they hold at least 1/[`DRAIN_SHARE`] of it, or when no memory is left to grow).
//!
//! P6-477 (C-197, centre note 15 Dec 07:05: with the above the board still walked 0.5-2 million nodes per #513 step):
//! most of the walking came from blocks above 4 KiB (the launch lists, the command buffers, the growing vectors), which
//! still went through the ordered list. Blocks up to [`CACHE_MAX_SIZE`] now have per-size lists too: above
//! [`CACHE_SMALL`] a block is rounded up to one of 8 sizes per doubling (at most 1/8 more than asked), so that a step
//! finds again the blocks of the step before. The idea is the size-class "quick lists" of classic allocators (e.g. Doug Lea's malloc paper; description only).

use super::map::PAGE_SIZE;
use super::{frame, paging};
use core::alloc::{GlobalAlloc, Layout};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Start of the heap's virtual area (well above the HHDM, unused by Limine).
pub const HEAP_START: u64 = 0xFFFF_9000_0000_0000;
/// Upper limit for the heap's growth (P6-95: 1 GiB — `kronos --gpu` with #513 holds the file, the model and the board's blob,
/// ~350 MiB at the peak; the heap still grows only when asked). P6-391 (centre note 7 Dec 06:03): the night list of
/// 6 Dec had the heap at 809 / 900 MiB after its first board test, and the second test of the same power-on would have
/// needed more than the 1 GiB left; raised to 8 GiB (the laptop has 64 GiB, the workstation 128 GiB; still on demand
/// only; the next virtual area starts at 0xFFFF_C000_0000_0000, far above).
pub const HEAP_MAX: u64 = 8 * 1024 * 1024 * 1024;
const INITIAL_SIZE: u64 = 1024 * 1024;
/// Every block is a multiple of this, which is also the minimum alignment and the size of a free-list node.
const UNIT: usize = 16;
/// P6-470: up to here there is one per-size list for every multiple of [`UNIT`].
pub const CACHE_SMALL: usize = 4096;
/// P6-477: the largest block kept on a per-size list when released.
pub const CACHE_MAX_SIZE: usize = 4 * 1024 * 1024;
/// P6-477: sizes per doubling between [`CACHE_SMALL`] and [`CACHE_MAX_SIZE`].
const PER_DOUBLING: usize = 8;
const SMALL_CLASSES: usize = CACHE_SMALL / UNIT;
const CLASSES: usize = SMALL_CLASSES + PER_DOUBLING * (CACHE_MAX_SIZE / CACHE_SMALL).trailing_zeros() as usize;
/// P6-470: at most this many blocks and bytes kept on the per-size lists; beyond that a release goes to the ordered list as
/// before. Bounds both the memory held back and the time of one [`Heap::drain`] (every kept block inserted once).
/// P6-477: the blocks above [`CACHE_SMALL`] have their own limit, so that they cannot push the small ones out.
const CACHE_MAX_BLOCKS: usize = 32 * 1024;
const CACHE_MAX_BYTES: usize = 16 * 1024 * 1024;
const CACHE_MAX_LARGE_BYTES: usize = 64 * 1024 * 1024;
/// P6-477: the kept blocks go back into the ordered list before a growth only from 1/8 of the mapped heap up.
const DRAIN_SHARE: u64 = 8;

/// P6-477: the bytes a block really takes: a multiple of [`UNIT`]; above [`CACHE_SMALL`], if it may go on a per-size
/// list, rounded up to the size of its list. Depends only on the layout, so `alloc` and `dealloc` always agree.
const fn block_size(size: usize, align: usize) -> usize {
    let size = if size < UNIT { UNIT } else { size };
    if size <= CACHE_SMALL || size > CACHE_MAX_SIZE || align > UNIT {
        return size.next_multiple_of(UNIT);
    }
    size.next_multiple_of(class_step(size))
}

/// P6-477: the distance between two sizes in the doubling `size` is in (`CACHE_SMALL < size <= CACHE_MAX_SIZE`).
const fn class_step(size: usize) -> usize {
    (1 << (size - 1).ilog2()) / PER_DOUBLING
}

/// The per-size list of a block of `size` bytes (as [`block_size`] returns it), when it may use one.
const fn class_of(size: usize, align: usize) -> Option<usize> {
    if align > UNIT || size > CACHE_MAX_SIZE {
        return None;
    }
    if size <= CACHE_SMALL {
        return Some(size / UNIT - 1);
    }
    let doubling = ((size - 1).ilog2() - CACHE_SMALL.ilog2()) as usize;
    Some(SMALL_CLASSES + doubling * PER_DOUBLING + size / class_step(size) - PER_DOUBLING - 1)
}

/// The size of the blocks on list `class`: the inverse of [`class_of`].
const fn class_size(class: usize) -> usize {
    if class < SMALL_CLASSES {
        return (class + 1) * UNIT;
    }
    let k = class - SMALL_CLASSES;
    let low = CACHE_SMALL << (k / PER_DOUBLING);
    low + (k % PER_DOUBLING + 1) * (low / PER_DOUBLING)
}

// Checked when the kernel is built: every list's size maps back to that list, and the sizes just above it to the next.
const _: () = {
    let mut k = 0;
    while k < CLASSES {
        let size = class_size(k);
        assert!(size % UNIT == 0 && block_size(size, UNIT) == size);
        assert!(matches!(class_of(size, UNIT), Some(c) if c == k));
        if k + 1 < CLASSES {
            assert!(block_size(size + 1, UNIT) == class_size(k + 1));
        }
        k += 1;
    }
    assert!(class_size(CLASSES - 1) == CACHE_MAX_SIZE);
};

#[repr(C)]
struct FreeBlock {
    size: usize,
    next: *mut FreeBlock,
}

struct Heap {
    head: *mut FreeBlock,
    mapped: u64,
    used: usize,
    /// P6-444 (C-197, the first night in the OS stopped silent at the end of 400 000 steps): the free block that the
    /// last release went into (always a node of the list, or null). A release above it starts its walk there instead
    /// of at the head, so freeing many blocks in address order (dropping a `Vec` of small boxes, the usual order) is
    /// linear instead of ~N^2 / 2 nodes with the interrupts off. `alloc` moves it to the node before the one it takes off
    /// the list; every `insert` points it at the block the released range ended up in.
    hint: *mut FreeBlock,
    /// P6-470: per-size lists of released blocks (list k holds blocks of exactly `class_size(k)` bytes; LIFO).
    bins: [*mut FreeBlock; CLASSES],
    cached_blocks: usize,
    cached_bytes: usize,
    /// P6-477: of `cached_bytes`, those in blocks above `CACHE_SMALL`.
    cached_large: usize,
    /// The largest block kept on release: `CACHE_MAX_SIZE`; lower only for the tests that measure the ordered list itself
    /// (0: P6-444) or the lists as they were before P6-477 (`CACHE_SMALL`).
    cache_limit: usize,
}

static mut HEAP: Heap = Heap {
    head: null_mut(),
    mapped: 0,
    used: 0,
    hint: null_mut(),
    bins: [null_mut(); CLASSES],
    cached_blocks: 0,
    cached_bytes: 0,
    cached_large: 0,
    cache_limit: CACHE_MAX_SIZE,
};
static LOCK: AtomicBool = AtomicBool::new(false);
/// P6-396 (centrul, 7 dec 11:10: ~29 ms per step outside the board at `--pas-q8-adunare-2`): free-list nodes walked by
/// `alloc` / `insert` since boot (the allocator is first-fit on one address-ordered list: its cost grows with the number
/// of free blocks), and how many times the heap grew. Diagnostics only; incremented under `LOCK`.
static WALKED: AtomicU64 = AtomicU64::new(0);
static GROWS: AtomicU64 = AtomicU64::new(0);
/// P6-470: how many times the per-size lists were emptied back into the ordered list (before a growth).
static DRAINS: AtomicU64 = AtomicU64::new(0);
/// P6-477: requests that reached the ordered structure (not served by a per-size list), counted per size: bucket 0 = at
/// most 4 KiB, then one bucket per doubling, the last = everything larger. Diagnostics only; incremented under `LOCK`.
pub const SIZE_BUCKETS: usize = 12;
static ORDERED: [AtomicU64; SIZE_BUCKETS] = [const { AtomicU64::new(0) }; SIZE_BUCKETS];

/// P6-477: the bucket of [`ORDERED`] for a block of `size` bytes: 0 = up to 4 KiB, 1 = up to 8 KiB, 2 = up to 16 KiB ...
fn size_bucket(size: usize) -> usize {
    let pages = size.div_ceil(4096).max(1);
    (pages.next_power_of_two().trailing_zeros() as usize).min(SIZE_BUCKETS - 1)
}

fn with_heap<R>(f: impl FnOnce(&mut Heap) -> R) -> R {
    let irq = crate::sched::spin::lock(&LOCK);
    // SAFETY: LOCK grants exclusive access until released below.
    let r = f(unsafe { &mut *core::ptr::addr_of_mut!(HEAP) });
    crate::sched::spin::unlock(&LOCK, irq);
    r
}

impl Heap {
    /// Inserts a free region into the sorted list and merges it with its neighbours.
    ///
    /// # Safety
    /// `[addr, addr + size)` must be mapped, unused heap memory; `addr` and `size` multiples of UNIT.
    unsafe fn insert(&mut self, addr: usize, size: usize) {
        let mut prev: *mut FreeBlock = null_mut();
        let mut cur = self.head;
        let mut walked = 0u64;
        // SAFETY (whole block): every node in the list is a valid FreeBlock inside mapped heap memory; `hint`, when not
        // null, is one of them (see the field).
        unsafe {
            // P6-444: the list is sorted by address, so every node before `hint` is below `addr` too.
            if !self.hint.is_null() && (self.hint as usize) < addr {
                prev = self.hint;
                cur = (*prev).next;
            }
            while !cur.is_null() && (cur as usize) < addr {
                prev = cur;
                cur = (*cur).next;
                walked += 1;
            }
            WALKED.fetch_add(walked, Ordering::Relaxed);
            let node = addr as *mut FreeBlock;
            node.write(FreeBlock { size, next: cur });
            if !cur.is_null() && addr + size == cur as usize {
                (*node).size += (*cur).size;
                (*node).next = (*cur).next;
            }
            if prev.is_null() {
                self.head = node;
                self.hint = node;
            } else if prev as usize + (*prev).size == addr {
                (*prev).size += (*node).size;
                (*prev).next = (*node).next;
                self.hint = prev;
            } else {
                (*prev).next = node;
                self.hint = node;
            }
        }
    }

    /// Maps at least `bytes` more memory at the end of the heap and adds it to the free list.
    fn grow(&mut self, bytes: u64) -> bool {
        let bytes = bytes.next_multiple_of(PAGE_SIZE);
        if self.mapped + bytes > HEAP_MAX {
            return false;
        }
        let start = HEAP_START + self.mapped;
        let mut got = 0u64;
        while got < bytes {
            let Some(f) = frame::alloc_frame() else { break };
            if paging::map(start + got, f, paging::WRITABLE | paging::NO_EXECUTE).is_err() {
                frame::free_frame(f);
                break;
            }
            got += PAGE_SIZE;
        }
        self.mapped += got;
        // P6-477: when the frames end half way, the pages already mapped stay usable (they used to be lost).
        if got > 0 {
            // SAFETY: the range was just mapped and nothing uses it.
            unsafe { self.insert(start as usize, got as usize) };
            GROWS.fetch_add(1, Ordering::Relaxed);
        }
        got == bytes
    }

    /// P6-470: every kept block back into the ordered list (merged with its neighbours). Runs only when the ordered list
    /// has no room for a request (see `alloc`).
    fn drain(&mut self) {
        for k in 0..CLASSES {
            let mut cur = self.bins[k];
            self.bins[k] = null_mut();
            while !cur.is_null() {
                // SAFETY: every node on a per-size list is a released block of `class_size(k)` bytes inside the mapped
                // heap, written by `dealloc` and only changed under `LOCK`.
                unsafe {
                    let next = (*cur).next;
                    self.insert(cur as usize, class_size(k));
                    cur = next;
                }
            }
        }
        self.cached_blocks = 0;
        self.cached_bytes = 0;
        self.cached_large = 0;
        DRAINS.fetch_add(1, Ordering::Relaxed);
    }

    fn alloc(&mut self, layout: Layout) -> *mut u8 {
        let size = block_size(layout.size(), layout.align());
        let align = layout.align().max(UNIT);
        if let Some(k) = class_of(size, layout.align()) {
            let node = self.bins[k];
            if !node.is_null() {
                // SAFETY: see `drain`: a kept block of exactly `size` bytes, UNIT-aligned like every heap block.
                self.bins[k] = unsafe { (*node).next };
                self.cached_blocks -= 1;
                self.cached_bytes -= size;
                if size > CACHE_SMALL {
                    self.cached_large -= size;
                }
                self.used += size;
                return node as *mut u8;
            }
        }
        ORDERED[size_bucket(size)].fetch_add(1, Ordering::Relaxed);
        loop {
            let mut prev: *mut FreeBlock = null_mut();
            let mut cur = self.head;
            let mut walked = 0u64;
            // SAFETY: list nodes are valid FreeBlocks in mapped heap memory.
            unsafe {
                while !cur.is_null() {
                    walked += 1;
                    let start = cur as usize;
                    let end = start + (*cur).size;
                    let mut alloc_start = start.next_multiple_of(align);
                    // A front gap must be able to hold a free-list node.
                    if alloc_start != start && alloc_start - start < UNIT {
                        alloc_start = (start + UNIT).next_multiple_of(align);
                    }
                    let alloc_end = alloc_start + size;
                    if alloc_end <= end {
                        let next = (*cur).next;
                        if prev.is_null() { self.head = next } else { (*prev).next = next }
                        // P6-444: `cur` leaves the list; the hint may have been it. P6-478 (Cyber-GPU note C-197, point 3):
                        // `prev` stays on it, right below what is left of `cur`, so the two inserts below start there.
                        self.hint = prev;
                        if alloc_start > start {
                            self.insert(start, alloc_start - start);
                        }
                        if end > alloc_end {
                            self.insert(alloc_end, end - alloc_end);
                        }
                        self.used += size;
                        WALKED.fetch_add(walked, Ordering::Relaxed);
                        return alloc_start as *mut u8;
                    }
                    prev = cur;
                    cur = (*cur).next;
                }
            }
            WALKED.fetch_add(walked, Ordering::Relaxed);
            // P6-470: the kept blocks may merge into room for this request. P6-477: give them back before growing only when
            // they are a real part of the heap: one such round costs the walk of every kept block, and then of every
            // request of the next step (the whole rest of the walk on the real #513 step in SIMULARE).
            if self.cached_blocks > 0 && self.cached_bytes as u64 >= self.mapped / DRAIN_SHARE {
                self.drain();
                continue;
            }
            let want = (size + align) as u64;
            if self.grow(want.max(INITIAL_SIZE)) {
                continue;
            }
            // No more memory to map: the kept blocks are the last place to look.
            if self.cached_blocks == 0 {
                return null_mut();
            }
            self.drain();
        }
    }

    fn dealloc(&mut self, ptr: *mut u8, layout: Layout) {
        let size = block_size(layout.size(), layout.align());
        self.used -= size;
        if let Some(k) = class_of(size, layout.align()) {
            let large = size > CACHE_SMALL;
            let room = if large {
                self.cached_large + size <= CACHE_MAX_LARGE_BYTES
            } else {
                self.cached_bytes - self.cached_large + size <= CACHE_MAX_BYTES
            };
            if size <= self.cache_limit && self.cached_blocks < CACHE_MAX_BLOCKS && room {
                let node = ptr as *mut FreeBlock;
                // SAFETY: `ptr` came from `alloc` with the same layout: `size` >= UNIT bytes of heap memory, now unused.
                unsafe { node.write(FreeBlock { size, next: self.bins[k] }) };
                self.bins[k] = node;
                self.cached_blocks += 1;
                self.cached_bytes += size;
                if large {
                    self.cached_large += size;
                }
                return;
            }
        }
        // SAFETY: `ptr` came from `alloc` with the same layout, so the block is ours to return.
        unsafe { self.insert(ptr as usize, size) };
    }
}

pub struct KernelAllocator;

// SAFETY: allocations never overlap (each block leaves the free list while in use) and are aligned as requested.
unsafe impl GlobalAlloc for KernelAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        with_heap(|h| h.alloc(layout))
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        with_heap(|h| h.dealloc(ptr, layout))
    }
}

#[global_allocator]
static ALLOCATOR: KernelAllocator = KernelAllocator;

/// Maps the initial heap area. Must run after paging and the frame allocator are ready.
pub fn init() -> bool {
    let ok = with_heap(|h| h.grow(INITIAL_SIZE));
    if ok {
        crate::info!("mem: heap gata la {:#x}, {} KiB initial", HEAP_START, INITIAL_SIZE / 1024);
    } else {
        crate::error!("mem: heap-ul nu a putut fi creat");
    }
    ok
}

/// (bytes in use, bytes mapped)
pub fn stats() -> (usize, u64) {
    with_heap(|h| (h.used, h.mapped))
}

/// P6-396: the free list as it is now: (free blocks, the longest one in bytes, free bytes). Walks the whole list once
/// under the lock (a diagnostic: call it outside timed work).
pub fn free_list() -> (usize, usize, usize) {
    with_heap(|h| {
        let (mut n, mut longest, mut total) = (0usize, 0usize, 0usize);
        let mut cur = h.head;
        while !cur.is_null() {
            // SAFETY: every node on the list was written by `insert` inside the mapped heap and is only changed under
            // `LOCK`, which `with_heap` holds here.
            let (size, next) = unsafe { ((*cur).size, (*cur).next) };
            n += 1;
            longest = longest.max(size);
            total += size;
            cur = next;
        }
        (n, longest, total)
    })
}

/// P6-470: the per-size lists now: (blocks kept, bytes kept, times they were emptied into the ordered list since boot).
pub fn cache() -> (usize, usize, u64) {
    with_heap(|h| (h.cached_blocks, h.cached_bytes, DRAINS.load(Ordering::Relaxed)))
}

/// The largest block the per-size lists keep (0 = the lists are off); returns the old limit. The kept blocks go back into
/// the ordered list first. For the tests that measure the ordered list itself (P6-444) or a lower limit (P6-477).
pub fn set_cache_limit(limit: usize) -> usize {
    with_heap(|h| {
        if h.cached_blocks > 0 {
            h.drain();
        }
        core::mem::replace(&mut h.cache_limit, limit)
    })
}

/// P6-396: (free-list nodes walked by the allocator since boot, times the heap grew since boot, P6-477: times the per-size
/// lists were emptied into the ordered list since boot).
pub fn work() -> (u64, u64, u64) {
    (WALKED.load(Ordering::Relaxed), GROWS.load(Ordering::Relaxed), DRAINS.load(Ordering::Relaxed))
}

/// P6-477: how many requests reached the ordered structure since boot, per size (see [`SIZE_BUCKETS`]).
pub fn ordered_requests() -> [u64; SIZE_BUCKETS] {
    core::array::from_fn(|k| ORDERED[k].load(Ordering::Relaxed))
}
