//! A heap for the programs that want one (P6-04, P6-05): `cyber_user::heap!(1024 * 1024);` gives the program a global
//! allocator over a static area of that size, so it can use `alloc` (Vec, String, the JSON reader).
//!
//! An area is a list of blocks laid one after the other: each block starts with a 16-byte header (its size and whether
//! it is free). Alignment up to 16 bytes (enough for every type our programs use); larger alignments are refused.
//! - Small blocks (up to `SMALL` bytes) are kept, when freed, in a list per size (16-byte steps) and reused from there
//!   at once: a page of the browser makes hundreds of thousands of them (P6-TUF-92 step 7: walking every block on
//!   each allocation and joining the whole area on each free made a Wikipedia page take minutes).
//! - The others are found by next fit (the search goes on from where the last one stopped), joining neighbouring free
//!   blocks on the way; freeing joins a block with the free ones after it.
//! - When the area seems full, the small lists go back to the general blocks, everything is joined and the search is
//!   made once more, so a long-running program (the Claude chat) can allocate and free in any order.
//!
//! `heap_mare!` (`Mixed`) also grows: when its static area is full it asks the kernel for more areas (`mem_map`), and
//! gives the biggest blocks regions of their own.

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

const HEADER: usize = 16;
const MIN_BLOCK: usize = 2 * HEADER;
/// Blocks up to this many bytes (rounded up to 16) have lists of their own.
const SMALL: usize = 1024;
const CLASSES: usize = SMALL / HEADER;

/// One area of blocks: where it is, its size, the lists of freed small blocks (offsets + 1 of their headers, 0 = empty;
/// the next one is kept in the block) and where the next search for a big block starts.
struct Arena {
    base: *mut u8,
    size: usize,
    lists: [usize; CLASSES],
    rover: usize,
}

impl Arena {
    const EMPTY: Arena = Arena { base: core::ptr::null_mut(), size: 0, lists: [0; CLASSES], rover: 0 };

    /// Takes `size` bytes (16-byte aligned, a multiple of 16) at `base` as one free block.
    fn start(&mut self, base: *mut u8, size: usize) {
        self.base = base;
        self.size = size;
        self.lists = [0; CLASSES];
        self.rover = 0;
        self.set_header(0, size, true);
    }

    fn contains(&self, ptr: *mut u8) -> bool {
        let p = ptr as usize;
        p >= self.base as usize && p < self.base as usize + self.size
    }

    /// (size, free) of the block at `off`.
    fn header(&self, off: usize) -> (usize, bool) {
        // SAFETY: `off` is the start of a block inside the area (the callers walk the block list); headers are
        // 16-byte aligned and inside the area.
        unsafe {
            let p = self.base.add(off) as *const usize;
            (p.read(), p.add(1).read() != 0)
        }
    }

    fn set_header(&mut self, off: usize, size: usize, free: bool) {
        // SAFETY: as in `header`.
        unsafe {
            let p = self.base.add(off) as *mut usize;
            p.write(size);
            p.add(1).write(usize::from(free));
        }
    }

    /// The word kept at the start of a block's data (the next block of a small list).
    fn link(&self, off: usize) -> usize {
        // SAFETY: `off` is a block of at least MIN_BLOCK bytes, so its data has room for a word.
        unsafe { (self.base.add(off + HEADER) as *const usize).read() }
    }

    fn set_link(&mut self, off: usize, next: usize) {
        // SAFETY: as in `link`.
        unsafe { (self.base.add(off + HEADER) as *mut usize).write(next) }
    }

    fn data(&self, off: usize) -> *mut u8 {
        // SAFETY: off + HEADER is inside the block at `off`.
        unsafe { self.base.add(off + HEADER) }
    }

    /// Gives every block of the small lists back to the general blocks and joins all free neighbours.
    fn flush(&mut self) {
        for c in 0..CLASSES {
            let mut head = self.lists[c];
            while head != 0 {
                let off = head - 1;
                head = self.link(off);
                let (size, _) = self.header(off);
                self.set_header(off, size, true);
            }
            self.lists[c] = 0;
        }
        self.merge();
        self.rover = 0;
    }

    /// Joins the free block at `off` with the free blocks right after it; returns its new size.
    fn join_forward(&mut self, off: usize, mut size: usize) -> usize {
        while off + size < self.size {
            let (next, next_free) = self.header(off + size);
            if !next_free {
                break;
            }
            size += next;
        }
        self.set_header(off, size, true);
        // The search's starting point must stay at the start of a block.
        if off < self.rover && self.rover < off + size {
            self.rover = off;
        }
        size
    }

    /// Joins every run of neighbouring free blocks.
    fn merge(&mut self) {
        let mut off = 0;
        while off < self.size {
            let (size, free) = self.header(off);
            if free {
                let mut end = off + size;
                while end < self.size {
                    let (next, next_free) = self.header(end);
                    if !next_free {
                        break;
                    }
                    end += next;
                }
                self.set_header(off, end - off, true);
                off = end;
            } else {
                off += size;
            }
        }
    }

    /// (bytes in free blocks, biggest free block); gives the small lists back first.
    fn free_stats(&mut self) -> (usize, usize) {
        self.flush();
        let (mut off, mut total, mut big) = (0, 0, 0);
        while off < self.size {
            let (size, free) = self.header(off);
            if free {
                total += size - HEADER;
                big = big.max(size - HEADER);
            }
            off += size;
        }
        (total, big)
    }

    /// A block for `layout` (alignment already checked), or null when the area is full.
    fn alloc(&mut self, layout: Layout) -> *mut u8 {
        let data = layout.size().max(1).next_multiple_of(HEADER);
        if data <= SMALL {
            let c = data / HEADER - 1;
            if self.lists[c] != 0 {
                let off = self.lists[c] - 1;
                self.lists[c] = self.link(off);
                return self.data(off);
            }
        }
        let need = HEADER + data.max(HEADER);
        if let Some(off) = self.next_fit(need) {
            return self.data(off);
        }
        // Full: the small lists go back to the general blocks, and one more search.
        self.flush();
        match self.next_fit(need) {
            Some(off) => self.data(off),
            None => core::ptr::null_mut(),
        }
    }

    /// Takes a block of `need` bytes (header included): the search starts where the last one stopped and goes round
    /// the area once.
    fn next_fit(&mut self, need: usize) -> Option<usize> {
        let start = if self.rover < self.size { self.rover } else { 0 };
        let mut off = start;
        let mut wrapped = false;
        loop {
            if off >= self.size {
                if wrapped {
                    return None;
                }
                wrapped = true;
                off = 0;
            }
            if wrapped && off >= start {
                return None;
            }
            let (mut size, free) = self.header(off);
            if free {
                size = self.join_forward(off, size);
                if size >= need {
                    if size - need >= MIN_BLOCK {
                        self.set_header(off + need, size - need, true);
                        self.set_header(off, need, false);
                        self.rover = off + need;
                    } else {
                        self.set_header(off, size, false);
                        self.rover = off + size;
                    }
                    return Some(off);
                }
            }
            off += size;
        }
    }

    fn dealloc(&mut self, ptr: *mut u8, layout: Layout) {
        let off = ptr as usize - self.base as usize - HEADER;
        let data = layout.size().max(1).next_multiple_of(HEADER);
        if data <= SMALL {
            let c = data / HEADER - 1;
            self.set_link(off, self.lists[c]);
            self.lists[c] = off + 1;
            return;
        }
        let (size, _) = self.header(off);
        self.join_forward(off, size);
    }

    /// Whether the block at `ptr` can keep `new_size` bytes where it is. A small block also keeps its size class
    /// (its list is chosen from the layout when it is freed).
    fn fits(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> bool {
        let off = ptr as usize - self.base as usize - HEADER;
        let (size, _) = self.header(off);
        let old_class = layout.size().max(1).next_multiple_of(HEADER);
        let new_class = new_size.max(1).next_multiple_of(HEADER);
        HEADER + new_size <= size && (old_class > SMALL || new_class == old_class)
    }
}

/// The lock all heaps use: held while a thread walks or changes the blocks (programs may have several threads, K6-04).
/// A thread that finds it taken gives up its processor after a short spin (the holder may have been preempted).
fn locked<R>(lock: &AtomicBool, f: impl FnOnce() -> R) -> R {
    let mut spins = 0u32;
    while lock.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
        spins += 1;
        if spins % 64 == 0 {
            crate::yield_now();
        } else {
            core::hint::spin_loop();
        }
    }
    let r = f();
    lock.store(false, Ordering::Release);
    r
}

#[repr(C, align(16))]
struct Area<const N: usize>([u8; N]);

/// The heap over a static area of `N` bytes (`heap!`).
pub struct Heap<const N: usize> {
    area: UnsafeCell<Area<N>>,
    arena: UnsafeCell<Arena>,
    lock: AtomicBool,
}

// SAFETY: every access to `area` and `arena` happens with `lock` held (see `with`).
unsafe impl<const N: usize> Sync for Heap<N> {}

impl<const N: usize> Default for Heap<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Heap<N> {
    pub const fn new() -> Heap<N> {
        Heap { area: UnsafeCell::new(Area([0; N])), arena: UnsafeCell::new(Arena::EMPTY), lock: AtomicBool::new(false) }
    }

    /// Runs `f` on the arena with the lock held (the arena takes the static area on first use).
    fn with<R>(&self, f: impl FnOnce(&mut Arena) -> R) -> R {
        locked(&self.lock, || {
            // SAFETY: the lock is held, so this is the only reference to the arena.
            let a = unsafe { &mut *self.arena.get() };
            if a.base.is_null() {
                a.start(self.area.get() as *mut u8, N / HEADER * HEADER);
            }
            f(a)
        })
    }

    /// Bytes in free blocks (for tests and the program's own information).
    pub fn free(&self) -> usize {
        self.with(|a| a.free_stats().0)
    }

    /// The biggest free block (bytes usable), to tell a full heap from a fragmented one.
    pub fn largest(&self) -> usize {
        self.with(|a| a.free_stats().1)
    }
}

// SAFETY: blocks are disjoint pieces of the static area, 16-byte aligned (bigger alignments are refused); every change
// happens with the lock held.
unsafe impl<const N: usize> GlobalAlloc for Heap<N> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() > HEADER {
            return core::ptr::null_mut();
        }
        self.with(|a| a.alloc(layout))
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        self.with(|a| a.dealloc(ptr, layout))
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        self.with(|a| {
            if a.fits(ptr, layout, new_size) {
                return ptr;
            }
            // SAFETY: the layout with the new size is valid (GlobalAlloc's contract for realloc).
            let new = a.alloc(unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) });
            if !new.is_null() {
                // SAFETY: both blocks are ours, distinct, and at least layout.size() long.
                unsafe { core::ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size)) };
                a.dealloc(ptr, layout);
            }
            new
        })
    }
}

/// Gives the program a heap of `size` bytes (see the module documentation).
#[macro_export]
macro_rules! heap {
    ($size:expr) => {
        #[global_allocator]
        static HEAP: $crate::heap::Heap<{ $size }> = $crate::heap::Heap::new();
    };
}

/// Blocks from this size up get a region of their own.
pub const BIG: usize = 1024 * 1024;
/// Size of each area `Mixed` adds when the ones it has are full.
pub const GROW: usize = 16 * 1024 * 1024;
/// At most this many added areas (`GROW` each: 512 MiB).
const MAX_GROWN: usize = 32;

/// P6-TUF-15/16: a heap of `N` bytes for small blocks plus, for blocks of `BIG` bytes and more (pages, pictures,
/// archives, whole files), regions of their own from the kernel (`mem_map`, freed with `mem_unmap` when dropped). The
/// program image stays small (the kernel takes at most 64 MiB per program image) while big data can use free memory.
/// When the small blocks no longer fit, it adds areas of `GROW` bytes from the kernel (P6-TUF-92 step 7: the browser
/// with four tabs and a Wikipedia page needs more than its 48 MiB, and that memory was broken into small pieces).
/// The added areas are kept for the life of the program.
/// For programs with one thread only: `mem_unmap` is refused while other threads run.
pub struct Mixed<const N: usize> {
    area: UnsafeCell<Area<N>>,
    /// The static area first, then the added ones.
    arenas: UnsafeCell<[Arena; 1 + MAX_GROWN]>,
    /// (arenas in use, the one tried first).
    used: UnsafeCell<(usize, usize)>,
    lock: AtomicBool,
}

// SAFETY: every access to `area`, `arenas` and `used` happens with `lock` held (see `with`).
unsafe impl<const N: usize> Sync for Mixed<N> {}

impl<const N: usize> Default for Mixed<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Mixed<N> {
    pub const fn new() -> Mixed<N> {
        Mixed {
            area: UnsafeCell::new(Area([0; N])),
            arenas: UnsafeCell::new([Arena::EMPTY; 1 + MAX_GROWN]),
            used: UnsafeCell::new((0, 0)),
            lock: AtomicBool::new(false),
        }
    }

    /// Runs `f` on the arenas in use (and the index of the one tried first) with the lock held.
    fn with<R>(&self, f: impl FnOnce(&mut [Arena], &mut usize) -> R) -> R {
        locked(&self.lock, || {
            // SAFETY: the lock is held, so these are the only references.
            let (arenas, used) = unsafe { (&mut *self.arenas.get(), &mut *self.used.get()) };
            if used.0 == 0 {
                arenas[0].start(self.area.get() as *mut u8, N / HEADER * HEADER);
                *used = (1, 0);
            }
            let (n, cur) = used;
            let n = *n;
            f(&mut arenas[..n], cur)
        })
    }

    /// A small block: the current arena, then the others, then a new arena from the kernel.
    fn alloc_small(&self, layout: Layout) -> *mut u8 {
        let p = self.with(|arenas, cur| {
            let p = arenas[*cur].alloc(layout);
            if !p.is_null() {
                return p;
            }
            for i in 0..arenas.len() {
                if i != *cur {
                    let p = arenas[i].alloc(layout);
                    if !p.is_null() {
                        *cur = i;
                        return p;
                    }
                }
            }
            core::ptr::null_mut()
        });
        if !p.is_null() || layout.size() + HEADER > GROW {
            return p;
        }
        let Ok(base) = crate::mem_map(GROW) else { return core::ptr::null_mut() };
        let p = locked(&self.lock, || {
            // SAFETY: the lock is held, so these are the only references.
            let (arenas, used) = unsafe { (&mut *self.arenas.get(), &mut *self.used.get()) };
            if used.0 > MAX_GROWN {
                return None;
            }
            let i = used.0;
            // `mem_map` regions are 2 MiB aligned and zero-filled.
            arenas[i].start(base, GROW);
            *used = (i + 1, i);
            Some(arenas[i].alloc(layout))
        });
        match p {
            Some(p) => p,
            None => {
                crate::mem_unmap(base, GROW);
                core::ptr::null_mut()
            }
        }
    }

    /// Free bytes left for small blocks, in all arenas.
    pub fn free(&self) -> usize {
        self.with(|arenas, _| arenas.iter_mut().map(|a| a.free_stats().0).sum())
    }

    /// The biggest free block for small blocks.
    pub fn largest(&self) -> usize {
        self.with(|arenas, _| arenas.iter_mut().map(|a| a.free_stats().1).max().unwrap_or(0))
    }

    /// Bytes of the small-block arenas (the static one and those added).
    pub fn size(&self) -> usize {
        self.with(|arenas, _| arenas.iter().map(|a| a.size).sum())
    }
}

// SAFETY: small blocks are disjoint pieces of the arenas (static area or whole `mem_map` regions kept for the
// program's life), 16-byte aligned; big ones are whole `mem_map` regions (2 MiB aligned, zero-filled, so any
// alignment up to that holds), given back with `mem_unmap` with the same length.
unsafe impl<const N: usize> GlobalAlloc for Mixed<N> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() >= BIG {
            return crate::mem_map(layout.size()).unwrap_or(core::ptr::null_mut());
        }
        if layout.align() > HEADER {
            return core::ptr::null_mut();
        }
        self.alloc_small(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if layout.size() >= BIG {
            crate::mem_unmap(ptr, layout.size());
            return;
        }
        self.with(|arenas, _| {
            if let Some(a) = arenas.iter_mut().find(|a| a.contains(ptr)) {
                a.dealloc(ptr, layout);
            }
        })
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if layout.size() < BIG && new_size < BIG {
            let stays = self.with(|arenas, _| arenas.iter().find(|a| a.contains(ptr)).is_some_and(|a| a.fits(ptr, layout, new_size)));
            if stays {
                return ptr;
            }
        }
        // SAFETY: the same alignment with the new size is a valid layout; the old block holds `layout.size()` bytes.
        unsafe {
            let new = self.alloc(Layout::from_size_align_unchecked(new_size, layout.align()));
            if !new.is_null() {
                core::ptr::copy_nonoverlapping(ptr, new, layout.size().min(new_size));
                self.dealloc(ptr, layout);
            }
            new
        }
    }
}

/// Gives the program a `Mixed` heap: `size` bytes for small blocks, more areas and kernel regions when needed (see
/// `Mixed`).
#[macro_export]
macro_rules! heap_mare {
    ($size:expr) => {
        #[global_allocator]
        static HEAP: $crate::heap::Mixed<{ $size }> = $crate::heap::Mixed::new();
    };
}
