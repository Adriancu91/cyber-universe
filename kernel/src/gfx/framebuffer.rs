//! Linear framebuffer provided by Limine (32 bits per pixel, 0x00RRGGBB).

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// P6-458 (PLAN-OS 2.4, C-198; Cyber-GPU note C-198_2.4, point 2): on the workstation the screen is in the RTX's BAR1, and
/// by the PCIe ordering rules a read of the board (the training step's end record, every ~100 µs) cannot pass the screen
/// writes posted before it. While pacing is on, the writes to video memory go in bursts of at most `BURST_MAX` bytes,
/// each followed by `BURST_PAUSE_US` without screen writes (64 KiB at ~2 000 MB/s), so a read waits behind at most one
/// burst. Turned on by the training run that asks for it (`--ecran-ab`); off = the writes as before.
static PACED: AtomicBool = AtomicBool::new(false);
/// Bytes written to video memory since the last pause (only counted while paced).
static BURST: AtomicU64 = AtomicU64::new(0);
/// The largest burst seen since `set_paced(true)`, and how many pauses were made.
static BURST_PEAK: AtomicU64 = AtomicU64::new(0);
static PAUSES: AtomicU64 = AtomicU64::new(0);
/// P6-506: how many times the text console moved the screen up since boot (each one rewrites most of the screen: ~6 ms on
/// the workstation's processor 0, up to ~100 ms on a processor that writes the screen uncached).
static MOVES: AtomicU64 = AtomicU64::new(0);

/// P6-506, only in the `raport-lung` scenario: how long one move takes at least (the workstation's uncached screen).
#[cfg(feature = "test-raport-lung")]
pub static SLOW_MOVE_US: AtomicU64 = AtomicU64::new(0);

pub fn moves() -> u64 {
    MOVES.load(Ordering::Relaxed)
}
/// P6-458: the most bytes written to video memory in one go while paced (4 tiles of 64 x 64 x 4 bytes).
pub const BURST_MAX: u64 = 64 << 10;
/// P6-458: the pause after a burst, in µs (64 KiB at 2 000 MB/s, the slow end Cyber-GPU assumed for the link).
pub const BURST_PAUSE_US: u64 = 32;

/// P6-458: turns the bursts' pacing on or off (and, when turning it on, clears its counters).
pub fn set_paced(on: bool) {
    if on {
        BURST.store(0, Ordering::Relaxed);
        BURST_PEAK.store(0, Ordering::Relaxed);
        PAUSES.store(0, Ordering::Relaxed);
    }
    PACED.store(on, Ordering::Release);
}

/// P6-458: whether the bursts are paced now.
pub fn paced() -> bool {
    PACED.load(Ordering::Acquire)
}

/// P6-458: (largest burst in bytes, pauses) since pacing was turned on.
pub fn burst_stats() -> (u64, u64) {
    (BURST_PEAK.load(Ordering::Relaxed), PAUSES.load(Ordering::Relaxed))
}

/// P6-458: called before `n` bytes (at most `BURST_MAX`) are written to video memory. While paced, a burst that would
/// pass `BURST_MAX` first ends the one before: the posted writes are pushed out (`sfence`) and the screen waits
/// `BURST_PAUSE_US`, so the board's reads get through.
#[inline]
fn before_vram_write(n: u64) {
    if !PACED.load(Ordering::Relaxed) {
        return;
    }
    let b = BURST.load(Ordering::Relaxed);
    if b + n > BURST_MAX && b > 0 {
        // SAFETY: `sfence` only orders this processor's stores; it has no other effect.
        unsafe { core::arch::asm!("sfence", options(nostack, preserves_flags)) };
        let end = crate::time::since_boot_us().unwrap_or(0) + BURST_PAUSE_US;
        while crate::time::since_boot_us().unwrap_or(u64::MAX) < end {
            core::hint::spin_loop();
        }
        PAUSES.fetch_add(1, Ordering::Relaxed);
        BURST.store(n, Ordering::Relaxed);
        BURST_PEAK.fetch_max(n, Ordering::Relaxed);
    } else {
        BURST.store(b + n, Ordering::Relaxed);
        BURST_PEAK.fetch_max(b + n, Ordering::Relaxed);
    }
}

/// A drawable view of the boot framebuffer.
pub struct Framebuffer {
    addr: *mut u8,
    pub width: usize,
    pub height: usize,
    pitch: usize,
    /// A copy of the screen in RAM (P6-29), once the heap exists: every write goes to both, reads and scrolling use
    /// the copy. Reading video memory is very slow on a real graphics card (the workstation's screen is in the RTX's
    /// BAR1, over PCIe, uncached): scrolling by copying the screen onto itself took about a second per line there.
    shadow: Option<alloc::vec::Vec<u8>>,
}

// SAFETY: the framebuffer is only accessed through the console lock (single owner).
unsafe impl Send for Framebuffer {}

/// Where Limine's first framebuffer is in physical memory, saved at boot by `from_limine` (Limine's answer lives in
/// memory the kernel reclaims later): address, width, height, pitch, bpp. Address 0 = not known.
static INFO: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// (physical address, size in bytes, width, height, pitch, bpp) of the boot framebuffer, as saved at boot.
/// Read only (C-26: the GPU driver must not hand out the video memory that holds the screen).
#[cfg_attr(all(feature = "qemu-test", not(feature = "test-shell")), allow(dead_code))] // `hw`
pub fn boot_info() -> Option<(u64, u64, u64, u64, u64, u16)> {
    let [phys, w, h, pitch, bpp] = [0, 1, 2, 3, 4].map(|i| INFO[i].load(Ordering::Relaxed));
    if phys == 0 {
        return None;
    }
    Some((phys, pitch * h, w, h, pitch, bpp as u16))
}

impl Framebuffer {
    /// Takes the first framebuffer from Limine. Returns `None` if there is none or it is not 32 bpp.
    pub fn from_limine() -> Option<Self> {
        let response = crate::boot::FRAMEBUFFER.get_response()?;
        let fb = response.framebuffers().next()?;
        // Limine hands the framebuffer as a higher-half direct-map address: physical = virtual - HHDM offset.
        if let Some(hhdm) = crate::boot::HHDM.get_response() {
            if let Some(phys) = (fb.addr() as u64).checked_sub(hhdm.offset()) {
                for (i, v) in [phys, fb.width(), fb.height(), fb.pitch(), fb.bpp() as u64].into_iter().enumerate() {
                    INFO[i].store(v, Ordering::Relaxed);
                }
            }
        }
        if fb.bpp() != 32 {
            crate::serial_println!("AVERTISMENT: framebuffer cu {} bpp, doar 32 bpp e suportat", fb.bpp());
            return None;
        }
        Some(Self {
            addr: fb.addr(),
            width: fb.width() as usize,
            height: fb.height() as usize,
            pitch: fb.pitch() as usize,
            shadow: None,
        })
    }

    /// A framebuffer in ordinary memory (`width * height` pixels at `addr`, pitch = width * 4), for self-tests.
    ///
    /// # Safety
    /// `addr` must point at `width * height * 4` writable bytes that outlive the value and nobody else uses.
    #[cfg(any(feature = "test-kronos-kgr", feature = "test-raport-lung"))]
    pub unsafe fn in_memory(addr: *mut u8, width: usize, height: usize) -> Self {
        Self { addr, width, height, pitch: width * 4, shadow: None }
    }

    /// Starts the RAM copy (needs the heap). Rows `0..used` are read once from the screen, the rest are `fill` (the
    /// console cleared the screen and wrote only those rows). Returns false (and keeps working without a copy) if
    /// the memory is not there.
    pub fn enable_shadow(&mut self, used: usize, fill: u32) -> bool {
        if self.shadow.is_some() {
            return true;
        }
        let len = self.pitch * self.height;
        let mut v = alloc::vec::Vec::new();
        if v.try_reserve_exact(len).is_err() {
            return false;
        }
        v.resize(len, 0);
        let used = used.min(self.height);
        // SAFETY: rows 0..used lie inside the framebuffer, `v` has room for them.
        unsafe { core::ptr::copy_nonoverlapping(self.addr, v.as_mut_ptr(), used * self.pitch) };
        for y in used..self.height {
            for x in 0..self.width {
                v[y * self.pitch + x * 4..y * self.pitch + x * 4 + 4].copy_from_slice(&fill.to_le_bytes());
            }
        }
        self.shadow = Some(v);
        true
    }

    /// Whether the RAM copy is on.
    pub fn has_shadow(&self) -> bool {
        self.shadow.is_some()
    }

    /// Sets one pixel. Coordinates outside the screen are ignored.
    #[inline]
    pub fn put_pixel(&mut self, x: usize, y: usize, color: u32) {
        if x >= self.width || y >= self.height {
            return;
        }
        let offset = y * self.pitch + x * 4;
        if let Some(sh) = &mut self.shadow {
            sh[offset..offset + 4].copy_from_slice(&color.to_le_bytes());
        }
        before_vram_write(4);
        // SAFETY: (x, y) is inside the framebuffer, which Limine maps for the kernel; offset is 4-byte aligned.
        unsafe { (self.addr.add(offset) as *mut u32).write_volatile(color) }
    }

    /// Fills a rectangle, clipped to the screen.
    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u32) {
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);
        for py in y.min(self.height)..y_end {
            for px in x.min(self.width)..x_end {
                self.put_pixel(px, py, color);
            }
        }
    }

    /// Copies a row of pixels to (x, y), clipped to the screen (one memory copy: fast).
    #[allow(dead_code)] // used by `Canvas::present` (self-tests now, the window server in P4-04)
    pub fn write_row(&mut self, x: usize, y: usize, pixels: &[u32]) {
        if y >= self.height || x >= self.width {
            return;
        }
        let n = pixels.len().min(self.width - x);
        let at = y * self.pitch + x * 4;
        if let Some(sh) = &mut self.shadow {
            // SAFETY: [at, at + 4n) is inside the copy (same layout as the framebuffer); pixels are 4 bytes.
            unsafe { core::ptr::copy_nonoverlapping(pixels.as_ptr() as *const u8, sh.as_mut_ptr().add(at), n * 4) }
        }
        before_vram_write((n * 4) as u64);
        // SAFETY: the row segment [x, x + n) of line y is inside the framebuffer; pixels are 4 bytes.
        unsafe { core::ptr::copy_nonoverlapping(pixels.as_ptr(), self.addr.add(at) as *mut u32, n) }
    }

    /// Reads a pixel (`None` outside the screen).
    #[allow(dead_code)] // used by the self-tests
    pub fn pixel(&self, x: usize, y: usize) -> Option<u32> {
        // SAFETY: (x, y) is inside the framebuffer when the check passes; offset is 4-byte aligned.
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = y * self.pitch + x * 4;
        if let Some(sh) = &self.shadow {
            return Some(u32::from_le_bytes(sh[at..at + 4].try_into().unwrap()));
        }
        Some(unsafe { (self.addr.add(at) as *const u32).read_volatile() })
    }

    /// P6-399: the whole screen as pixels, row-major, `width` per row (from the RAM copy when there is one: reading
    /// video memory is slow on the real card).
    pub fn copy_out(&self) -> alloc::vec::Vec<u32> {
        let mut out = alloc::vec::Vec::with_capacity(self.width * self.height);
        for y in 0..self.height {
            let row = y * self.pitch;
            if let Some(sh) = &self.shadow {
                out.extend(sh[row..row + self.width * 4].chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])));
            } else {
                for x in 0..self.width {
                    // SAFETY: (x, y) is inside the framebuffer; the offset is 4-byte aligned.
                    out.push(unsafe { (self.addr.add(row + x * 4) as *const u32).read_volatile() });
                }
            }
        }
        out
    }

    /// Fills the whole screen.
    pub fn clear(&mut self, color: u32) {
        self.fill_rect(0, 0, self.width, self.height, color);
    }

    /// Moves every pixel row up by `rows` and clears the freed area (used for scrolling).
    pub fn scroll_up(&mut self, rows: usize, color: u32) {
        MOVES.fetch_add(1, Ordering::Relaxed);
        #[cfg(feature = "test-raport-lung")]
        {
            let end = crate::time::since_boot_us().unwrap_or(0) + SLOW_MOVE_US.load(Ordering::Relaxed);
            while crate::time::since_boot_us().unwrap_or(u64::MAX) < end {
                core::hint::spin_loop();
            }
        }
        if rows >= self.height {
            self.clear(color);
            return;
        }
        let bytes = (self.height - rows) * self.pitch;
        if let Some(sh) = &mut self.shadow {
            // Only writes to video memory, never reads: for every line, the pixels that differ between the line that
            // moves up and the one it replaces (found in RAM) are written to the screen; then the copy moves too.
            for y in 0..self.height - rows {
                let (old, new) = (y * self.pitch, (y + rows) * self.pitch);
                let differs = |i: usize| sh[old + i * 4..old + i * 4 + 4] != sh[new + i * 4..new + i * 4 + 4];
                let Some(first) = (0..self.width).find(|&i| differs(i)) else { continue };
                let last = (first..self.width).rev().find(|&i| differs(i)).unwrap_or(first);
                let (a, b) = (first * 4, (last + 1) * 4);
                before_vram_write((b - a) as u64);
                // SAFETY: [a, b) of line y + rows is inside the copy, [a, b) of line y inside the framebuffer.
                unsafe { core::ptr::copy_nonoverlapping(sh.as_ptr().add(new + a), self.addr.add(old + a), b - a) }
            }
            sh.copy_within(rows * self.pitch..rows * self.pitch + bytes, 0);
        } else {
            // SAFETY: both ranges lie inside the framebuffer; `copy` handles the overlap.
            unsafe { core::ptr::copy(self.addr.add(rows * self.pitch), self.addr, bytes) }
        }
        self.fill_rect(0, self.height - rows, self.width, rows, color);
    }
}
