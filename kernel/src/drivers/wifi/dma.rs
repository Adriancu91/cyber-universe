//! P6-TUF-91 step 3: the memory the adapter reads and writes by itself (DMA): the context info, the RX and command
//! rings, the RX buffers, the copies of the firmware sections. One physically contiguous block between 16 MiB and
//! 4 GiB, pinned for the DMA guard (`frame::pin`, owner "wifi") and kept for the life of the system: a later start
//! reuses it (the guard refuses to free pinned frames, so the driver never gives them back while the adapter might
//! still read them). Pieces are handed out in order, page aligned; `reset` starts again from the beginning.

// Used by `wifi porneste` on the real adapter (step 5); until then by the simulated adapter of the test builds.
#![allow(dead_code)]

use crate::mem::{frame, map::phys_to_virt};
use crate::sched::Mutex;

const PAGE: usize = 4096;
/// Below this physical address the boot-time allocations live (as in the other drivers).
const DMA_LOW: u64 = 16 << 20;

struct Block {
    phys: u64,
    virt: *mut u8,
    pages: usize,
}

// SAFETY: the block is plain memory owned by the driver; it is only used with BLOCK locked.
unsafe impl Send for Block {}

static BLOCK: Mutex<Option<Block>> = Mutex::new(None);

/// A piece of DMA memory: its physical address (for the adapter) and where the kernel sees it.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub phys: u64,
    pub virt: *mut u8,
    pub len: usize,
}

impl Piece {
    pub fn bytes(&self) -> &mut [u8] {
        // SAFETY: the piece is `len` bytes of the driver's pinned DMA block, mapped through the HHDM; the driver
        // hands out each piece once per start and the adapter is stopped before the pieces are handed out again.
        unsafe { core::slice::from_raw_parts_mut(self.virt, self.len) }
    }

    pub fn write32(&self, at: usize, v: u32) {
        self.bytes()[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    pub fn write64(&self, at: usize, v: u64) {
        self.bytes()[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }

    pub fn read16(&self, at: usize) -> u16 {
        let b = self.bytes();
        u16::from_le_bytes([b[at], b[at + 1]])
    }

    pub fn read32(&self, at: usize) -> u32 {
        let b = self.bytes();
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }
}

/// Hands out pieces of the block for one start of the adapter.
pub struct Arena {
    next: usize,
    total: usize,
    phys: u64,
    virt: *mut u8,
}

impl Arena {
    /// The block of at least `bytes` bytes (allocated and pinned the first time, made bigger if a later start needs
    /// more), zeroed, handed out from the start.
    pub fn take(bytes: usize) -> Option<Arena> {
        let pages = bytes.div_ceil(PAGE);
        let mut b = BLOCK.lock();
        if b.as_ref().is_none_or(|b| b.pages < pages) {
            // The old block (if any) stays pinned: the guard would refuse to free it anyway.
            let phys = frame::alloc_contiguous_between(pages as u64, DMA_LOW, 1 << 32)?;
            frame::pin(phys, pages as u64, "wifi");
            *b = Some(Block { phys, virt: phys_to_virt(phys), pages });
        }
        let blk = b.as_ref()?;
        // SAFETY: the whole block is the driver's, mapped through the HHDM; no adapter runs while it is cleared
        // (the caller stopped it before a new start).
        unsafe { core::ptr::write_bytes(blk.virt, 0, blk.pages * PAGE) };
        Some(Arena { next: 0, total: blk.pages * PAGE, phys: blk.phys, virt: blk.virt })
    }

    /// The next `len` bytes, page aligned.
    pub fn piece(&mut self, len: usize) -> Option<Piece> {
        let at = self.next;
        let size = len.max(1).next_multiple_of(PAGE);
        if at + size > self.total {
            return None;
        }
        self.next += size;
        // SAFETY: `at + size` is inside the block.
        Some(Piece { phys: self.phys + at as u64, virt: unsafe { self.virt.add(at) }, len })
    }

    pub fn used(&self) -> usize {
        self.next
    }
}

/// The bytes at physical address `phys` (the simulated adapter's view of the DMA memory).
#[cfg(feature = "qemu-test")]
pub fn at_phys(phys: u64, len: usize) -> &'static mut [u8] {
    // SAFETY: test builds only; `phys` is an address the driver gave the simulated adapter, inside the pinned block.
    unsafe { core::slice::from_raw_parts_mut(phys_to_virt(phys), len) }
}
