//! Kernel heap: makes `Box`, `Vec`, `String` from the `alloc` crate work inside the kernel.
//!
//! A first-fit free list kept sorted by address, with neighbouring free blocks merged on release.
//! The heap lives in its own virtual area and grows on demand by mapping new frames.
//! Design notes: OSDev Wiki "Memory Allocation" (description only); written for this project.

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
    /// linear instead of ~N^2 / 2 nodes with the interrupts off. `alloc` clears it whenever it takes a node off the
    /// list; every `insert` points it at the block the released range ended up in.
    hint: *mut FreeBlock,
}

static mut HEAP: Heap = Heap { head: null_mut(), mapped: 0, used: 0, hint: null_mut() };
static LOCK: AtomicBool = AtomicBool::new(false);
/// P6-396 (centrul, 7 dec 11:10: ~29 ms per step outside the board at `--pas-q8-adunare-2`): free-list nodes walked by
/// `alloc` / `insert` since boot (the allocator is first-fit on one address-ordered list: its cost grows with the number
/// of free blocks), and how many times the heap grew. Diagnostics only; incremented under `LOCK`.
static WALKED: AtomicU64 = AtomicU64::new(0);
static GROWS: AtomicU64 = AtomicU64::new(0);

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
        for off in (0..bytes).step_by(PAGE_SIZE as usize) {
            let Some(f) = frame::alloc_frame() else { return false };
            if paging::map(start + off, f, paging::WRITABLE | paging::NO_EXECUTE).is_err() {
                frame::free_frame(f);
                return false;
            }
            self.mapped += PAGE_SIZE;
        }
        // SAFETY: the range was just mapped and nothing uses it.
        unsafe { self.insert(start as usize, bytes as usize) };
        GROWS.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn alloc(&mut self, layout: Layout) -> *mut u8 {
        let size = layout.size().max(UNIT).next_multiple_of(UNIT);
        let align = layout.align().max(UNIT);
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
                        // P6-444: `cur` leaves the list; the hint may have been it.
                        self.hint = null_mut();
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
            let want = (size + align) as u64;
            if !self.grow(want.max(INITIAL_SIZE)) {
                return null_mut();
            }
        }
    }

    fn dealloc(&mut self, ptr: *mut u8, layout: Layout) {
        let size = layout.size().max(UNIT).next_multiple_of(UNIT);
        self.used -= size;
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

/// P6-396: (free-list nodes walked by the allocator since boot, times the heap grew since boot).
pub fn work() -> (u64, u64) {
    (WALKED.load(Ordering::Relaxed), GROWS.load(Ordering::Relaxed))
}
