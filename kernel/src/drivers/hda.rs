//! Intel High Definition Audio (P6-TUF-24 step 1): the sound card of the TUF laptop (an Intel controller with a Realtek
//! codec) and of QEMU (`-device intel-hda -device hda-output`). Written from the public Intel HD Audio specification
//! (rev. 1.0a); no other driver's code was read.
//!
//! What it does: resets the controller, talks to the codecs through the CORB / RIRB command rings (polled, no
//! interrupts), walks the codec's widget graph, picks every output pin (speaker, headphones, line out) that reaches a DAC,
//! powers and unmutes the path, and plays one output stream: 16-bit stereo PCM at 48 kHz from a 128 KiB ring in guarded
//! DMA memory (`frame::pin`). A system thread follows the card's position (LPIB) every 10 ms, clears what was played (so an
//! idle ring plays silence, never old sound) and stops the stream after a second of silence.
//!
//! P6-TUF-61 (coada #59): recording. The first input stream fills its own 128 KiB ring from an ADC whose path reaches
//! an input pin (microphone first, then line in); a program takes what was captured (`SYS_AUDIO` ops 7-9, system programs
//! only). The ring starts filled with 0xA5 (and every piece read is filled again), so a card that does not write shows up
//! as a loud constant instead of passing for silence. Tested only in QEMU (`hda-micro` / `hda-duplex`) for now.
//!
//! Centre's conditions (5 Dec, 11:00): started at boot only under a hypervisor (QEMU); on real hardware it stays off until
//! the explicit command (`sunet porneste`), and it is never started while the stick holds a board test (`swap_refused`).
//! Only the sound card's own registers are touched.

use crate::mem::{frame, map::{PAGE_SIZE, phys_to_virt}, paging};
use crate::sched::Mutex;
use alloc::{format, string::String, vec::Vec};

/// Lowest address of the DMA memory: away from the low memory boot-time allocations come from (as e1000).
const DMA_LOW: u64 = 16 << 20;
/// The register window mapped from BAR 0 (stream descriptors end well below).
const REGS_LEN: u64 = 0x4000;
/// The play ring: 4 pieces of 32 KiB (~0.68 s of 48 kHz stereo 16-bit sound).
pub const RING: usize = 128 * 1024;
const PIECES: usize = 4;
/// Sample rate of the stream (the stream format word below says 48 kHz, 16 bits, 2 channels).
pub const RATE: u32 = 48_000;
const FORMAT_48K_16_STEREO: u16 = 0x0011;
/// Stream tag of our output stream (1..15; the DACs are told the same tag).
const STREAM_TAG: u8 = 1;
/// Bytes kept between the card's position and new data after an underrun (the card fetches ahead into its FIFO).
const LEAD: u64 = 4096;
/// Stream tag of the recording stream (the ADC is told the same tag).
const REC_TAG: u8 = 2;
/// What the recording ring holds before the card writes into it.
const REC_FILL: u8 = 0xA5;
/// A recording nobody reads for this long stops by itself (its program died or forgot it).
const REC_IDLE_MS: u64 = 2000;

// Controller registers (offsets in BAR 0).
const GCAP: u64 = 0x00;
const GCTL: u64 = 0x08;
const STATESTS: u64 = 0x0E;
const INTCTL: u64 = 0x20;
const CORBLBASE: u64 = 0x40;
const CORBUBASE: u64 = 0x44;
const CORBWP: u64 = 0x48;
const CORBRP: u64 = 0x4A;
const CORBCTL: u64 = 0x4C;
const CORBSIZE: u64 = 0x4E;
const RIRBLBASE: u64 = 0x50;
const RIRBUBASE: u64 = 0x54;
const RIRBWP: u64 = 0x58;
const RINTCNT: u64 = 0x5A;
const RIRBCTL: u64 = 0x5C;
const RIRBSTS: u64 = 0x5D;
const RIRBSIZE: u64 = 0x5E;
const DPLBASE: u64 = 0x70;
const DPUBASE: u64 = 0x74;
// Stream descriptor registers (offsets from the descriptor).
const SD_CTL: u64 = 0x00;
const SD_STS: u64 = 0x03;
const SD_LPIB: u64 = 0x04;
const SD_CBL: u64 = 0x08;
const SD_LVI: u64 = 0x0C;
const SD_FMT: u64 = 0x12;
const SD_BDPL: u64 = 0x18;
const SD_BDPU: u64 = 0x1C;

// Codec verbs (12-bit ones take an 8-bit payload, 4-bit ones a 16-bit payload).
const GET_PARAM: u32 = 0xF00;
const GET_CONN_ENTRY: u32 = 0xF02;
const SET_CONN_SELECT: u32 = 0x701;
const SET_POWER: u32 = 0x705;
const SET_STREAM: u32 = 0x706;
const SET_PIN_CTL: u32 = 0x707;
const SET_EAPD: u32 = 0x70C;
const GET_CONFIG_DEFAULT: u32 = 0xF1C;
const SET_FORMAT4: u32 = 0x2;
const SET_AMP4: u32 = 0x3;
// Parameters.
const P_VENDOR: u32 = 0x00;
const P_NODES: u32 = 0x04;
const P_FG_TYPE: u32 = 0x05;
const P_WIDGET_CAPS: u32 = 0x09;
const P_PIN_CAPS: u32 = 0x0C;
const P_IN_AMP: u32 = 0x0D;
const P_CONN_LEN: u32 = 0x0E;
const P_OUT_AMP: u32 = 0x12;

/// Widget types (widget caps bits 23:20).
const W_DAC: u32 = 0;
const W_ADC: u32 = 1;
const W_MIXER: u32 = 2;
const W_SELECTOR: u32 = 3;
const W_PIN: u32 = 4;

#[derive(Clone)]
struct Widget {
    nid: u8,
    caps: u32,
    conns: Vec<u8>,
    pin_caps: u32,
    config: u32,
    in_amp: u32,
    out_amp: u32,
}

impl Widget {
    fn kind(&self) -> u32 {
        self.caps >> 20 & 0xF
    }
}

/// The name of a pin's default device (configuration default bits 23:20).
fn device_name(config: u32) -> &'static str {
    match config >> 20 & 0xF {
        0 => "iesire de linie",
        1 => "difuzor",
        2 => "casti",
        8 => "intrare de linie",
        9 => "aux",
        0xA => "microfon",
        _ => "alta",
    }
}

/// One output path: pin <- ... <- DAC, each step with the index of the connection taken.
struct Path {
    pin: u8,
    device: &'static str,
    steps: Vec<(u8, usize)>, // (node, connection index used towards the DAC), from the pin
    dac: u8,
}

pub struct Hda {
    regs: u64,
    corb: *mut u32,
    corb_n: usize,
    rirb: *mut u64,
    rirb_n: usize,
    rirb_rp: usize,
    codec: u8,
    stream: u64,
    ring: *mut u8,
    bdl_phys: u64,
    ring_phys: u64,
    pub vendor: u32,
    pub pci: String,
    pub paths: Vec<String>,
    /// Output amplifiers on the paths: (node, steps, the 0 dB step) for the volume.
    amps: Vec<(u8, u32, u32)>,
    pub volume: u8,
    pub running: bool,
    /// Bytes ever written to and played from the ring (absolute counts; the ring index is `% RING`).
    pub written: u64,
    pub played: u64,
    last_lpib: u64,
    last_write_ms: u64,
    pub underruns: u64,
    /// P6-TUF-61: the recording side (None = no input path on the codec or no input stream).
    pub input: Option<String>,
    rec_stream: u64,
    rec_ring: *mut u8,
    rec_bdl_phys: u64,
    pub recording: bool,
    /// Bytes ever captured by the card and taken by the program (absolute counts).
    pub captured: u64,
    pub taken: u64,
    rec_lpib: u64,
    rec_last_read_ms: u64,
    pub overruns: u64,
}

// SAFETY: the raw pointers point at this driver's own pinned DMA memory and mapped registers; the driver lives behind
// the `HDA` mutex, so one thread at a time uses them.
unsafe impl Send for Hda {}

/// The sound card, once started.
pub static HDA: Mutex<Option<Hda>> = Mutex::new(None);

fn now_ms() -> u64 {
    crate::time::uptime_ms().unwrap_or(0)
}

fn delay_us(us: u64) {
    match crate::time::since_boot_us() {
        Some(start) => while crate::time::since_boot_us().is_some_and(|t| t < start + us) {
            core::hint::spin_loop();
        },
        None => (0..us * 100).for_each(|_| core::hint::spin_loop()),
    }
}

/// Writes back and drops cached copies of a DMA buffer, so the card and the processor see the same bytes.
fn dma_sync(ptr: *const u8, len: usize) {
    const LINE: usize = 64;
    let start = ptr as usize & !(LINE - 1);
    let end = ptr as usize + len;
    // SAFETY: CLFLUSH on lines of this driver's own DMA memory (mapped through the HHDM); MFENCE orders it.
    unsafe {
        core::arch::asm!("mfence", options(nostack, preserves_flags));
        for a in (start..end).step_by(LINE) {
            core::arch::asm!("clflush [{}]", in(reg) a, options(nostack, preserves_flags));
        }
        core::arch::asm!("mfence", options(nostack, preserves_flags));
    }
}

/// Fresh zeroed contiguous pinned DMA pages below 4 GiB: (physical, virtual).
fn dma_pages(pages: u64) -> Option<(u64, *mut u8)> {
    let f = frame::alloc_contiguous_between(pages, DMA_LOW, 1 << 32)?;
    frame::pin(f, pages, "hda"); // the card reads and writes here by DMA: never given to anyone else
    let p = phys_to_virt(f);
    // SAFETY: `pages` fresh contiguous frames, reachable through the HHDM; kept by the driver for good.
    unsafe { core::ptr::write_bytes(p, 0, (pages * PAGE_SIZE) as usize) };
    dma_sync(p, (pages * PAGE_SIZE) as usize);
    Some((f, p))
}

// SAFETY (all register accesses below): `regs` is the mapped, uncached register block of the controller (REGS_LEN
// bytes); every offset used is below REGS_LEN and aligned to its access size.
impl Hda {
    fn r8(&self, o: u64) -> u8 {
        unsafe { ((self.regs + o) as *const u8).read_volatile() }
    }
    fn r16(&self, o: u64) -> u16 {
        unsafe { ((self.regs + o) as *const u16).read_volatile() }
    }
    fn r32(&self, o: u64) -> u32 {
        unsafe { ((self.regs + o) as *const u32).read_volatile() }
    }
    fn w8(&self, o: u64, v: u8) {
        unsafe { ((self.regs + o) as *mut u8).write_volatile(v) }
    }
    fn w16(&self, o: u64, v: u16) {
        unsafe { ((self.regs + o) as *mut u16).write_volatile(v) }
    }
    fn w32(&self, o: u64, v: u32) {
        unsafe { ((self.regs + o) as *mut u32).write_volatile(v) }
    }

    /// Waits up to `ms` for `ok`; true if it came.
    fn wait(&self, ms: u64, ok: impl Fn(&Self) -> bool) -> bool {
        for _ in 0..ms * 20 {
            if ok(self) {
                return true;
            }
            delay_us(50);
        }
        ok(self)
    }

    /// Sends one command to the codec and waits for its answer (solicited responses only).
    fn command(&mut self, cmd: u32) -> Option<u32> {
        let wp = (self.r16(CORBWP) as usize + 1) % self.corb_n;
        // SAFETY: `wp` < corb_n entries of the CORB page.
        unsafe { self.corb.add(wp).write_volatile(cmd) };
        dma_sync(self.corb as *const u8, self.corb_n * 4);
        self.w16(CORBWP, wp as u16);
        for _ in 0..2000 {
            let hw = (self.r16(RIRBWP) & 0xFF) as usize % self.rirb_n;
            while self.rirb_rp != hw {
                self.rirb_rp = (self.rirb_rp + 1) % self.rirb_n;
                // SAFETY: `rirb_rp` < rirb_n entries of the RIRB; the card wrote it by DMA (cached copy dropped first).
                let e = unsafe {
                    let p = self.rirb.add(self.rirb_rp);
                    dma_sync(p as *const u8, 8);
                    p.read_volatile()
                };
                self.w8(RIRBSTS, 0x05); // clear the response flags (QEMU counts responses until they are cleared)
                if e >> 32 & 0x10 == 0 {
                    return Some(e as u32);
                }
            }
            delay_us(25);
        }
        None
    }

    fn verb(&mut self, nid: u8, verb: u32, payload: u8) -> Option<u32> {
        self.command((self.codec as u32) << 28 | (nid as u32) << 20 | verb << 8 | payload as u32)
    }
    fn verb4(&mut self, nid: u8, verb: u32, payload: u16) -> Option<u32> {
        self.command((self.codec as u32) << 28 | (nid as u32) << 20 | verb << 16 | payload as u32)
    }
    fn param(&mut self, nid: u8, p: u32) -> u32 {
        self.verb(nid, GET_PARAM, p as u8).unwrap_or(0)
    }

    /// The connection list of a widget (short and long forms, ranges expanded).
    fn connections(&mut self, nid: u8) -> Vec<u8> {
        let p = self.param(nid, P_CONN_LEN);
        let (long, n) = (p & 0x80 != 0, (p & 0x7F) as usize);
        let mut out: Vec<u8> = Vec::new();
        let per = if long { 2 } else { 4 };
        let mut i = 0;
        while i < n && out.len() < 64 {
            let r = self.verb(nid, GET_CONN_ENTRY, i as u8).unwrap_or(0);
            for k in 0..per {
                if i + k >= n {
                    break;
                }
                let (e, range) = if long {
                    (r >> (16 * k) & 0x7FFF, r >> (16 * k) & 0x8000 != 0)
                } else {
                    (r >> (8 * k) & 0x7F, r >> (8 * k) & 0x80 != 0)
                };
                match (range, out.last().copied()) {
                    (true, Some(prev)) if (e as u8) > prev && e - (prev as u32) < 32 => out.extend(prev + 1..=e as u8),
                    _ => out.push(e as u8),
                }
            }
            i += per;
        }
        out
    }

    /// Resets the controller and starts the command rings; returns the codecs present (STATESTS bits).
    fn reset_and_rings(&mut self) -> Result<u16, String> {
        // Stop anything the firmware left running: command rings and all stream DMA.
        self.w8(CORBCTL, 0);
        self.w8(RIRBCTL, 0);
        let gcap = self.r16(GCAP);
        let streams = ((gcap >> 12 & 0xF) + (gcap >> 8 & 0xF) + (gcap >> 3 & 0x1F)) as u64;
        for s in 0..streams.min(30) {
            let sd = 0x80 + 0x20 * s;
            self.w8(sd + SD_CTL, self.r8(sd + SD_CTL) & !0x02);
        }
        self.wait(10, |h| h.r8(CORBCTL) & 2 == 0 && h.r8(RIRBCTL) & 2 == 0);
        self.w32(GCTL, self.r32(GCTL) & !1);
        if !self.wait(100, |h| h.r32(GCTL) & 1 == 0) {
            return Err(String::from("controlerul nu intra in reset (GCTL)"));
        }
        delay_us(200);
        self.w32(GCTL, self.r32(GCTL) | 1);
        if !self.wait(100, |h| h.r32(GCTL) & 1 == 1) {
            return Err(String::from("controlerul nu iese din reset (GCTL)"));
        }
        // The codecs ask for an address within 521 us after the reset ends.
        self.wait(20, |h| h.r16(STATESTS) & 0x7FFF != 0);
        delay_us(1000);
        let codecs = self.r16(STATESTS) & 0x7FFF;
        self.w16(STATESTS, codecs);
        self.w32(INTCTL, 0); // polled: no interrupts
        // CORB and RIRB in one page: CORB (up to 256 x 4 bytes) at 0, RIRB (up to 256 x 8 bytes) at 2 KiB.
        let (phys, virt) = dma_pages(1).ok_or("fara memorie DMA pentru cozile de comenzi")?;
        let pick = |caps: u8| -> (u8, usize) {
            if caps & 0x40 != 0 {
                (2, 256)
            } else if caps & 0x20 != 0 {
                (1, 16)
            } else {
                (0, 2)
            }
        };
        let (cs, cn) = pick(self.r8(CORBSIZE) >> 0);
        let (rs, rn) = pick(self.r8(RIRBSIZE) >> 0);
        self.w8(CORBSIZE, (self.r8(CORBSIZE) & !3) | cs);
        self.w8(RIRBSIZE, (self.r8(RIRBSIZE) & !3) | rs);
        self.corb = virt as *mut u32;
        self.corb_n = cn;
        // SAFETY: 2 KiB into the page just allocated; the RIRB needs at most 2 KiB.
        self.rirb = unsafe { virt.add(2048) } as *mut u64;
        self.rirb_n = rn;
        self.w32(CORBLBASE, phys as u32);
        self.w32(CORBUBASE, (phys >> 32) as u32);
        self.w32(RIRBLBASE, (phys + 2048) as u32);
        self.w32(RIRBUBASE, ((phys + 2048) >> 32) as u32);
        self.w16(CORBWP, 0);
        // Read pointer reset: set bit 15, wait for it, clear it (some controllers never show it: the waits are short).
        self.w16(CORBRP, 0x8000);
        self.wait(5, |h| h.r16(CORBRP) & 0x8000 != 0);
        self.w16(CORBRP, 0);
        self.wait(5, |h| h.r16(CORBRP) & 0x8000 == 0);
        self.w16(RIRBWP, 0x8000);
        self.rirb_rp = 0;
        self.w16(RINTCNT, 0xFF);
        self.w32(DPLBASE, 0);
        self.w32(DPUBASE, 0);
        self.w8(CORBCTL, 0x02);
        self.w8(RIRBCTL, 0x02);
        if !self.wait(10, |h| h.r8(CORBCTL) & 2 != 0 && h.r8(RIRBCTL) & 2 != 0) {
            return Err(String::from("cozile de comenzi CORB / RIRB nu pornesc"));
        }
        Ok(codecs)
    }

    /// The audio function group of the current codec, with its widgets.
    fn read_graph(&mut self) -> Option<(u8, Vec<Widget>)> {
        let n = self.param(0, P_NODES);
        let (start, count) = ((n >> 16 & 0xFF) as u8, (n & 0xFF) as u8);
        for fg in start..start.saturating_add(count) {
            if self.param(fg, P_FG_TYPE) & 0xFF != 1 {
                continue; // not an audio function group (a modem one, say)
            }
            let _ = self.verb(fg, SET_POWER, 0); // D0
            delay_us(1000);
            let fg_in = self.param(fg, P_IN_AMP);
            let fg_out = self.param(fg, P_OUT_AMP);
            let n = self.param(fg, P_NODES);
            let (ws, wc) = ((n >> 16 & 0xFF) as u8, (n & 0xFF) as u8);
            let mut widgets = Vec::new();
            for nid in ws..ws.saturating_add(wc) {
                let caps = self.param(nid, P_WIDGET_CAPS);
                let over = caps & 1 << 3 != 0;
                let conns = if caps & 1 << 8 != 0 { self.connections(nid) } else { Vec::new() };
                let kind = caps >> 20 & 0xF;
                let (pin_caps, config) = if kind == W_PIN {
                    (self.param(nid, P_PIN_CAPS), self.verb(nid, GET_CONFIG_DEFAULT, 0).unwrap_or(0))
                } else {
                    (0, 0)
                };
                let in_amp = if caps & 1 << 1 == 0 { 0 } else if over { self.param(nid, P_IN_AMP) } else { fg_in };
                let out_amp = if caps & 1 << 2 == 0 { 0 } else if over { self.param(nid, P_OUT_AMP) } else { fg_out };
                widgets.push(Widget { nid, caps, conns, pin_caps, config, in_amp, out_amp });
            }
            return Some((fg, widgets));
        }
        None
    }

    /// A path from `nid` down to a DAC (depth-first, at most 5 widgets), as (node, connection index) steps.
    fn find_dac(widgets: &[Widget], nid: u8, depth: usize, steps: &mut Vec<(u8, usize)>) -> Option<u8> {
        let w = widgets.iter().find(|w| w.nid == nid)?;
        if w.kind() == W_DAC {
            return Some(nid);
        }
        if depth > 5 || !(w.kind() == W_PIN || w.kind() == W_MIXER || w.kind() == W_SELECTOR) || steps.iter().any(|s| s.0 == nid) {
            return None;
        }
        for (i, &c) in w.conns.iter().enumerate() {
            steps.push((nid, i));
            if let Some(d) = Self::find_dac(widgets, c, depth + 1, steps) {
                return Some(d);
            }
            steps.pop();
        }
        None
    }

    /// P6-TUF-61: whether `target` (a pin) is reached from `nid` (an ADC, then mixers / selectors), as (node, connection
    /// index) steps from the ADC; at most 5 widgets deep.
    fn find_pin(widgets: &[Widget], nid: u8, target: u8, depth: usize, steps: &mut Vec<(u8, usize)>) -> bool {
        if nid == target {
            return true;
        }
        let Some(w) = widgets.iter().find(|w| w.nid == nid) else { return false };
        if depth > 5 || !(w.kind() == W_ADC || w.kind() == W_MIXER || w.kind() == W_SELECTOR) || steps.iter().any(|s| s.0 == nid) {
            return false;
        }
        for (i, &c) in w.conns.iter().enumerate() {
            steps.push((nid, i));
            if Self::find_pin(widgets, c, target, depth + 1, steps) {
                return true;
            }
            steps.pop();
        }
        false
    }

    /// P6-TUF-61: one input path (microphone first, then line in, then aux) from a pin to an ADC: powered, selected,
    /// unmuted at 0 dB, the pin's input on, the ADC told our recording tag and format. Its text, or None.
    fn set_up_input(&mut self, widgets: &[Widget]) -> Option<String> {
        let mut pins: Vec<&Widget> = widgets
            .iter()
            .filter(|w| w.kind() == W_PIN && w.pin_caps & 1 << 5 != 0 && w.config >> 30 != 1 && matches!(w.config >> 20 & 0xF, 8 | 9 | 0xA))
            .collect();
        pins.sort_by_key(|w| match w.config >> 20 & 0xF {
            0xA => 0,
            8 => 1,
            _ => 2,
        });
        for pin in pins {
            for adc in widgets.iter().filter(|w| w.kind() == W_ADC) {
                let mut steps = Vec::new();
                if !Self::find_pin(widgets, adc.nid, pin.nid, 0, &mut steps) {
                    continue;
                }
                let mut text = format!("pin {:#04x} ({})", pin.nid, device_name(pin.config));
                for &(nid, i) in steps.iter().rev() {
                    let Some(w) = widgets.iter().find(|w| w.nid == nid) else { continue };
                    let _ = self.verb(nid, SET_POWER, 0);
                    if w.kind() != W_MIXER && w.conns.len() > 1 {
                        let _ = self.verb(nid, SET_CONN_SELECT, i as u8);
                    }
                    if w.caps & 1 << 1 != 0 {
                        let _ = self.verb4(nid, SET_AMP4, 0x4000 | 0x3000 | (i as u16) << 8 | (w.in_amp & 0x7F) as u16);
                    }
                    if w.kind() != W_ADC {
                        text.push_str(&format!(" -> {:#04x}", nid));
                    }
                }
                let _ = self.verb(pin.nid, SET_POWER, 0);
                let _ = self.verb(pin.nid, SET_PIN_CTL, 0x20); // input on
                if pin.caps & 1 << 1 != 0 {
                    let _ = self.verb4(pin.nid, SET_AMP4, 0x4000 | 0x3000 | (pin.in_amp & 0x7F) as u16);
                }
                let _ = self.verb4(adc.nid, SET_FORMAT4, FORMAT_48K_16_STEREO);
                let _ = self.verb(adc.nid, SET_STREAM, REC_TAG << 4);
                text.push_str(&format!(" -> ADC {:#04x}", adc.nid));
                return Some(text);
            }
        }
        None
    }

    /// Powers, selects and unmutes every output path; tells the DACs our stream tag and format.
    fn set_up_paths(&mut self, widgets: &[Widget]) -> Vec<Path> {
        let mut pins: Vec<&Widget> = widgets
            .iter()
            .filter(|w| w.kind() == W_PIN && w.pin_caps & 1 << 4 != 0 && w.config >> 30 != 1 && w.config >> 20 & 0xF <= 2)
            .collect();
        // Speaker first, then headphones, then line out.
        pins.sort_by_key(|w| match w.config >> 20 & 0xF {
            1 => 0,
            2 => 1,
            _ => 2,
        });
        let mut paths = Vec::new();
        for pin in pins {
            let mut steps = Vec::new();
            let Some(dac) = Self::find_dac(widgets, pin.nid, 0, &mut steps) else { continue };
            paths.push(Path { pin: pin.nid, device: device_name(pin.config), steps, dac });
        }
        let zero_db = |amp: u32| amp & 0x7F; // the 0 dB step (offset)
        for p in &paths {
            let dac = widgets.iter().find(|w| w.nid == p.dac).cloned();
            let mut nodes: Vec<(u8, Option<usize>)> = p.steps.iter().map(|&(n, i)| (n, Some(i))).collect();
            nodes.push((p.dac, None));
            for (nid, idx) in nodes {
                let Some(w) = widgets.iter().find(|w| w.nid == nid) else { continue };
                let _ = self.verb(nid, SET_POWER, 0);
                if let Some(i) = idx {
                    if w.kind() != W_MIXER && w.conns.len() > 1 {
                        let _ = self.verb(nid, SET_CONN_SELECT, i as u8);
                    }
                    if w.caps & 1 << 1 != 0 {
                        // Input amplifier: index i unmuted at 0 dB (mixers sum all inputs: only ours is opened).
                        let g = zero_db(w.in_amp) as u16;
                        let _ = self.verb4(nid, SET_AMP4, 0x4000 | 0x3000 | (i as u16) << 8 | g);
                    }
                }
                if w.caps & 1 << 2 != 0 && !self.amps.iter().any(|a| a.0 == nid) {
                    self.amps.push((nid, w.out_amp >> 8 & 0x7F, zero_db(w.out_amp)));
                }
                if w.kind() == W_PIN {
                    let hp = if w.config >> 20 & 0xF == 2 { 0x80 } else { 0 };
                    let _ = self.verb(nid, SET_PIN_CTL, 0x40 | hp);
                    if w.pin_caps & 1 << 16 != 0 {
                        let _ = self.verb(nid, SET_EAPD, 0x02); // external amplifier on
                    }
                }
            }
            if let Some(d) = dac {
                let _ = self.verb4(d.nid, SET_FORMAT4, FORMAT_48K_16_STEREO);
                let _ = self.verb(d.nid, SET_STREAM, STREAM_TAG << 4);
            }
        }
        self.apply_volume();
        paths
    }

    /// Sets every output amplifier on the paths from `volume` (100 = 0 dB, 0 = muted).
    fn apply_volume(&mut self) {
        let amps = self.amps.clone();
        for (nid, _steps, zero) in amps {
            let payload = if self.volume == 0 {
                0x8000 | 0x3000 | 0x80
            } else {
                // Linear in steps below 0 dB (each step is usually 0.75 or 1.5 dB): never above 0 dB, so no clipping.
                let g = (zero * self.volume as u32 + 50) / 100;
                0x8000 | 0x3000 | g as u16
            };
            let _ = self.verb4(nid, SET_AMP4, payload);
        }
    }

    pub fn set_volume(&mut self, v: u8) {
        self.volume = v.min(100);
        self.apply_volume();
    }

    /// Resets and programs the output stream (BDL, length, format, tag); it starts at position 0.
    fn stream_setup(&mut self) {
        self.program_stream(self.stream, self.bdl_phys, STREAM_TAG);
        self.last_lpib = 0;
    }

    /// Resets stream descriptor `sd` and points it at a ring of RING bytes in PIECES pieces (list at `bdl`).
    fn program_stream(&mut self, sd: u64, bdl: u64, tag: u8) {
        self.w8(sd + SD_CTL, self.r8(sd + SD_CTL) & !0x02);
        self.wait(10, |h| h.r8(sd + SD_CTL) & 0x02 == 0);
        self.w8(sd + SD_CTL, 0x01);
        self.wait(10, |h| h.r8(sd + SD_CTL) & 0x01 != 0);
        self.w8(sd + SD_CTL, 0x00);
        self.wait(10, |h| h.r8(sd + SD_CTL) & 0x01 == 0);
        self.w8(sd + SD_STS, 0x1C);
        self.w32(sd + SD_BDPL, bdl as u32);
        self.w32(sd + SD_BDPU, (bdl >> 32) as u32);
        self.w32(sd + SD_CBL, RING as u32);
        self.w16(sd + SD_LVI, (PIECES - 1) as u16);
        self.w16(sd + SD_FMT, FORMAT_48K_16_STEREO);
        self.w8(sd + SD_CTL + 2, tag << 4);
    }

    /// P6-TUF-61: starts recording into the input ring (filled with REC_FILL first).
    pub fn record_start(&mut self) -> Result<(), &'static str> {
        if self.input.is_none() {
            return Err("placa nu are o intrare de sunet (microfon sau linie)");
        }
        if self.recording {
            return Err("inregistreaza deja");
        }
        // SAFETY: the recording ring is this driver's own RING bytes of DMA memory.
        unsafe { core::ptr::write_bytes(self.rec_ring, REC_FILL, RING) };
        dma_sync(self.rec_ring, RING);
        self.program_stream(self.rec_stream, self.rec_bdl_phys, REC_TAG);
        self.w8(self.rec_stream + SD_CTL, 0x02);
        self.recording = true;
        (self.captured, self.taken, self.rec_lpib, self.overruns) = (0, 0, 0, 0);
        self.rec_last_read_ms = now_ms();
        Ok(())
    }

    /// Follows the recording stream's position (bytes the card wrote).
    pub fn record_update(&mut self) {
        if !self.recording {
            return;
        }
        let lpib = (self.r32(self.rec_stream + SD_LPIB) as u64).min(RING as u64 - 1);
        self.captured += (lpib + RING as u64 - self.rec_lpib) % RING as u64;
        self.rec_lpib = lpib;
    }

    /// Copies what was captured and not yet taken (whole frames) into `out`; the ring part read is filled again.
    pub fn record_read(&mut self, out: &mut [u8]) -> usize {
        self.record_update();
        self.rec_last_read_ms = now_ms();
        if self.captured - self.taken > (RING - 8192) as u64 {
            // The program was too slow: the oldest sound was written over. Keep the newest half ring.
            self.overruns += 1;
            self.taken = self.captured - (RING / 2) as u64;
        }
        let n = ((self.captured - self.taken) as usize).min(out.len()) & !3;
        let at = (self.taken % RING as u64) as usize;
        let first = n.min(RING - at);
        for (dst, src, len) in [(0usize, at, first), (first, 0, n - first)] {
            if len == 0 {
                continue;
            }
            // SAFETY: `src..src + len` is inside the ring (as in `clear`); the cached copy is dropped first so the bytes
            // the card wrote by DMA are read; the destination is the caller's buffer of at least `n` bytes.
            unsafe {
                let p = self.rec_ring.add(src);
                dma_sync(p, len);
                core::ptr::copy_nonoverlapping(p, out.as_mut_ptr().add(dst), len);
                core::ptr::write_bytes(p, REC_FILL, len);
                dma_sync(p, len);
            }
        }
        self.taken += n as u64;
        n
    }

    pub fn record_stop(&mut self) {
        if self.recording {
            self.w8(self.rec_stream + SD_CTL, self.r8(self.rec_stream + SD_CTL) & !0x02);
            self.wait(10, |h| h.r8(h.rec_stream + SD_CTL) & 0x02 == 0);
            self.recording = false;
        }
    }

    fn start_stream(&mut self) {
        self.stream_setup();
        self.w8(self.stream + SD_CTL, 0x02);
        self.running = true;
    }

    fn stop_stream(&mut self) {
        self.w8(self.stream + SD_CTL, self.r8(self.stream + SD_CTL) & !0x02);
        self.wait(10, |h| h.r8(h.stream + SD_CTL) & 0x02 == 0);
        self.running = false;
        // SAFETY: the ring is this driver's own RING bytes of DMA memory.
        unsafe { core::ptr::write_bytes(self.ring, 0, RING) };
        dma_sync(self.ring, RING);
        self.written = 0;
        self.played = 0;
        self.last_lpib = 0;
    }

    /// Follows the card's position: counts what was played and clears it (so a ring nobody fills plays silence).
    pub fn update(&mut self) {
        if !self.running {
            return;
        }
        let lpib = (self.r32(self.stream + SD_LPIB) as u64).min(RING as u64 - 1);
        let delta = (lpib + RING as u64 - self.last_lpib) % RING as u64;
        if delta > 0 {
            self.clear(self.last_lpib as usize, delta as usize);
            self.played += delta;
            self.last_lpib = lpib;
        }
    }

    /// Zeroes `len` ring bytes from index `at` (wrapping).
    fn clear(&mut self, at: usize, len: usize) {
        let first = len.min(RING - at);
        // SAFETY: both ranges are inside the ring (at < RING, first <= RING - at, len - first < RING).
        unsafe {
            core::ptr::write_bytes(self.ring.add(at), 0, first);
            core::ptr::write_bytes(self.ring, 0, len - first);
        }
        dma_sync(unsafe { self.ring.add(at) }, first);
        dma_sync(self.ring, len - first);
    }

    /// Copies as much of `pcm` (16-bit stereo, 48 kHz, whole frames) as fits; returns the bytes taken. Starts the stream.
    pub fn write(&mut self, pcm: &[u8]) -> usize {
        self.update();
        if self.running && self.written < self.played + 256 {
            // The card caught up with us (or nothing was written for a while): new sound starts a little ahead of it.
            if self.written < self.played {
                self.underruns += 1;
            }
            self.written = self.played + LEAD;
        }
        let used = (self.written - self.played) as usize;
        let n = pcm.len().min(RING.saturating_sub(used + 64)) & !3;
        if n == 0 {
            return 0;
        }
        let at = (self.written % RING as u64) as usize;
        let first = n.min(RING - at);
        // SAFETY: both copies stay inside the ring (see `clear`); the source is the caller's checked buffer.
        unsafe {
            core::ptr::copy_nonoverlapping(pcm.as_ptr(), self.ring.add(at), first);
            core::ptr::copy_nonoverlapping(pcm.as_ptr().add(first), self.ring, n - first);
            dma_sync(self.ring.add(at), first);
        }
        dma_sync(self.ring, n - first);
        self.written += n as u64;
        self.last_write_ms = now_ms();
        if !self.running {
            self.start_stream();
        }
        n
    }

    /// Bytes written and not yet played.
    pub fn pending(&self) -> u64 {
        self.written.saturating_sub(self.played)
    }

    pub fn stop(&mut self) {
        if self.running {
            self.stop_stream();
        }
    }

    /// One text for `sunet` (and the agent): the card, the codec, the paths and the stream.
    pub fn describe(&self) -> String {
        let mut s = format!(
            "sunet: placa HDA {}, codec {} = {:04x}:{:04x}\n",
            self.pci,
            self.codec,
            self.vendor >> 16,
            self.vendor & 0xFFFF
        );
        for p in &self.paths {
            s.push_str(&format!("sunet: iesire {}\n", p));
        }
        match &self.input {
            Some(i) => s.push_str(&format!(
                "sunet: intrare {}{}\n",
                i,
                if self.recording { format!(", inregistreaza ({} octeti)", self.captured) } else { String::new() }
            )),
            None => s.push_str("sunet: fara intrare de inregistrare\n"),
        }
        s.push_str(&format!(
            "sunet: volum {}%, flux {} (48000 Hz, 16 biti, stereo), {} octeti in asteptare, {} goluri\n",
            self.volume,
            if self.running { "pornit" } else { "oprit" },
            self.pending(),
            self.underruns
        ));
        s
    }
}

fn path_text(p: &Path) -> String {
    let mut s = format!("pin {:#04x} ({})", p.pin, p.device);
    for &(n, _) in p.steps.iter().skip(1) {
        s.push_str(&format!(" <- {:#04x}", n));
    }
    s.push_str(&format!(" <- DAC {:#04x}", p.dac));
    s
}

/// Finds the HD Audio controller (PCI class 04:03) and starts it. `Err` says why not.
fn start() -> Result<Hda, String> {
    let dev = crate::pci::find_all(0x04, 0x03, 0x00).into_iter().next().ok_or("nu gasesc o placa de sunet HD Audio (PCI 04:03)")?;
    dev.enable();
    let bar = dev.bar(0).ok_or("placa de sunet nu are registre (BAR 0)")?;
    let regs = paging::map_mmio(bar, REGS_LEN).map_err(|_| String::from("nu pot mapa registrele placii de sunet"))?;
    let pci = format!("{:04x}:{:04x} la {}", dev.vendor, dev.device, dev.address());
    let mut h = Hda {
        regs,
        corb: core::ptr::null_mut(),
        corb_n: 0,
        rirb: core::ptr::null_mut(),
        rirb_n: 0,
        rirb_rp: 0,
        codec: 0,
        stream: 0,
        ring: core::ptr::null_mut(),
        bdl_phys: 0,
        ring_phys: 0,
        vendor: 0,
        pci,
        paths: Vec::new(),
        amps: Vec::new(),
        volume: 100,
        running: false,
        written: 0,
        played: 0,
        last_lpib: 0,
        last_write_ms: 0,
        underruns: 0,
        input: None,
        rec_stream: 0,
        rec_ring: core::ptr::null_mut(),
        rec_bdl_phys: 0,
        recording: false,
        captured: 0,
        taken: 0,
        rec_lpib: 0,
        rec_last_read_ms: 0,
        overruns: 0,
    };
    let gcap = h.r16(GCAP);
    let (oss, iss) = ((gcap >> 12 & 0xF) as u64, (gcap >> 8 & 0xF) as u64);
    crate::info!("sunet: placa HDA {} (registre la {:#x}), HDA {}.{}, {} fluxuri de iesire, {} de intrare", h.pci, bar, h.r8(0x03), h.r8(0x02), oss, iss);
    if oss == 0 {
        return Err(String::from("controlerul nu are fluxuri de iesire"));
    }
    let codecs = h.reset_and_rings()?;
    crate::info!("sunet: codecuri prezente {:#06x}", codecs);
    for c in 0..15u8 {
        if codecs & 1 << c == 0 {
            continue;
        }
        h.codec = c;
        let vendor = h.param(0, P_VENDOR);
        let Some((afg, widgets)) = h.read_graph() else {
            crate::info!("sunet: codec {} = {:08x} fara grup audio (modem?)", c, vendor);
            continue;
        };
        h.vendor = vendor;
        crate::info!("sunet: codec {} = {:04x}:{:04x}, grup audio {:#04x}, {} noduri", c, vendor >> 16, vendor & 0xFFFF, afg, widgets.len());
        for w in &widgets {
            let kind = ["DAC", "ADC", "mixer", "selector", "pin", "putere", "volum", "bip"].get(w.kind() as usize).copied().unwrap_or("alt");
            let pin = if w.kind() == W_PIN { format!(", pin {:08x} config {:08x} ({})", w.pin_caps, w.config, device_name(w.config)) } else { String::new() };
            crate::info!("sunet:   nod {:#04x} {} caps {:08x}, legaturi {:x?}{}", w.nid, kind, w.caps, w.conns, pin);
        }
        let paths = h.set_up_paths(&widgets);
        if paths.is_empty() {
            crate::info!("sunet: codec {}: niciun pin de iesire legat de un DAC", c);
            continue;
        }
        h.paths = paths.iter().map(path_text).collect();
        for p in &h.paths {
            crate::info!("sunet: iesire {}", p);
        }
        if iss > 0 {
            h.input = h.set_up_input(&widgets);
        }
        break;
    }
    if h.paths.is_empty() {
        return Err(String::from("niciun codec cu iesire de sunet"));
    }
    // Output streams follow the input ones.
    h.stream = 0x80 + 0x20 * iss;
    let (bdl_phys, bdl) = dma_pages(1).ok_or("fara memorie DMA pentru lista de bucati")?;
    let (ring_phys, ring) = dma_pages((RING as u64).div_ceil(PAGE_SIZE)).ok_or("fara memorie DMA pentru inelul de sunet")?;
    for i in 0..PIECES {
        let piece = (RING / PIECES) as u64;
        // SAFETY: entry i of the BDL page (16 bytes each, PIECES of them, 128-byte aligned page start).
        unsafe {
            let e = bdl.add(16 * i);
            (e as *mut u64).write_volatile(ring_phys + piece * i as u64);
            (e.add(8) as *mut u32).write_volatile(piece as u32);
            (e.add(12) as *mut u32).write_volatile(0); // no interrupt on completion: polled
        }
    }
    dma_sync(bdl, 16 * PIECES);
    h.bdl_phys = bdl_phys;
    h.ring_phys = ring_phys;
    h.ring = ring;
    h.stream_setup();
    crate::info!("sunet: flux de iesire la {:#x}, inel de {} KiB la {:#x} ({} bucati), lista la {:#x}", h.stream, RING / 1024, ring_phys, PIECES, bdl_phys);
    if h.input.is_some() {
        // P6-TUF-61: the first input stream, with its own list and ring.
        let (rec_bdl_phys, rec_bdl) = dma_pages(1).ok_or("fara memorie DMA pentru lista inregistrarii")?;
        let (rec_ring_phys, rec_ring) = dma_pages((RING as u64).div_ceil(PAGE_SIZE)).ok_or("fara memorie DMA pentru inelul inregistrarii")?;
        for i in 0..PIECES {
            let piece = (RING / PIECES) as u64;
            // SAFETY: entry i of the recording BDL page, as for the output list above.
            unsafe {
                let e = rec_bdl.add(16 * i);
                (e as *mut u64).write_volatile(rec_ring_phys + piece * i as u64);
                (e.add(8) as *mut u32).write_volatile(piece as u32);
                (e.add(12) as *mut u32).write_volatile(0);
            }
        }
        dma_sync(rec_bdl, 16 * PIECES);
        h.rec_stream = 0x80;
        h.rec_bdl_phys = rec_bdl_phys;
        h.rec_ring = rec_ring;
        crate::info!("sunet: intrare {}, flux de intrare la {:#x}, inel la {:#x}", h.input.as_deref().unwrap_or(""), h.rec_stream, rec_ring_phys);
    } else {
        crate::info!("sunet: fara intrare de inregistrare");
    }
    Ok(h)
}

/// Under a hypervisor (QEMU): the CPUID "hypervisor" bit. On real hardware the driver waits for the explicit command.
fn in_virtual_machine() -> bool {
    core::arch::x86_64::__cpuid(1).ecx & 1 << 31 != 0
}

/// Why the sound card must not be started now, if it must not (the centre's rule: never during a board test).
fn refused() -> Option<String> {
    crate::revenire::swap_refused("/usb")
}

/// Starts the card and its follower thread; returns the description, or why not.
pub fn turn_on() -> Result<String, String> {
    if let Some(h) = HDA.lock().as_ref() {
        return Ok(h.describe());
    }
    if let Some(why) = refused() {
        return Err(format!("nu pornesc placa de sunet: {}", why));
    }
    let h = start()?;
    if let Some(d) = crate::pci::find_all(0x04, 0x03, 0x00).into_iter().next() {
        d.claim("hda");
    }
    let text = h.describe();
    *HDA.lock() = Some(h);
    crate::sched::spawn_system(follow);
    Ok(text)
}

/// P6-TUF-69: the card's state for a report, without ever starting it.
pub fn state() -> String {
    if let Some(h) = HDA.lock().as_ref() {
        return format!("pornita: {}", h.describe());
    }
    match crate::pci::find_all(0x04, 0x03, 0x00).first() {
        Some(d) => format!("placa HDA {:04x}:{:04x} gasita, oprita (nu o pornesc)", d.vendor, d.device),
        None => String::from("nicio placa HDA"),
    }
}

/// At boot: started only in a virtual machine; on real hardware the card is only named.
pub fn init_boot() {
    if crate::pci::find_all(0x04, 0x03, 0x00).is_empty() {
        return;
    }
    if !in_virtual_machine() {
        crate::info!("sunet: placa HDA gasita, oprita pe hardware real (pornire: `sunet porneste`)");
        return;
    }
    match turn_on() {
        Ok(_) => crate::info!("sunet: pornit (masina virtuala)"),
        Err(e) => crate::warn!("sunet: {}", e),
    }
}

/// The follower thread: every 10 ms the position; after a second with nothing to play, the stream stops.
fn follow() {
    loop {
        crate::sched::sleep_ms(10);
        let mut g = HDA.lock();
        let Some(h) = g.as_mut() else { continue };
        h.update();
        if h.running && h.pending() == 0 && now_ms().saturating_sub(h.last_write_ms) > 1000 {
            h.stop_stream();
        }
        h.record_update();
        if h.recording && now_ms().saturating_sub(h.rec_last_read_ms) > REC_IDLE_MS {
            crate::info!("sunet: inregistrarea s-a oprit singura (nimeni nu o mai citea)");
            h.record_stop();
        }
    }
}
