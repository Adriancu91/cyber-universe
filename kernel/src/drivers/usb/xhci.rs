//! XHCI USB host controller: start-up, command and event rings, and device enumeration
//! (port reset, Enable Slot, Address Device, device and configuration descriptors), with polling.
//! Written from the eXtensible Host Controller Interface for USB (xHCI) specification 1.2 and the
//! USB 2.0 specification, chapter 9 (standard requests and descriptors).

use crate::mem::{frame, map::{PAGE_SIZE, phys_to_virt}, paging};
use alloc::vec::Vec;

const TRBS: usize = (PAGE_SIZE / 16) as usize; // one 4 KiB frame per ring segment
const SPIN_LIMIT: u32 = 20_000_000;

// TRB types
const TRB_SETUP: u32 = 2;
const TRB_DATA: u32 = 3;
const TRB_STATUS: u32 = 4;
const TRB_LINK: u32 = 6;
const TRB_NORMAL: u32 = 1;
const TRB_ENABLE_SLOT: u32 = 9;
const TRB_CONFIGURE_ENDPOINT: u32 = 12;
const TRB_ADDRESS_DEVICE: u32 = 11;
const TRB_EVALUATE_CONTEXT: u32 = 13;
const TRB_DISABLE_SLOT: u32 = 10;
const TRB_RESET_ENDPOINT: u32 = 14;
const TRB_SET_TR_DEQUEUE: u32 = 16;
const EVT_TRANSFER: u32 = 32;
const EVT_COMMAND_DONE: u32 = 33;
pub const CC_SUCCESS: u32 = 1;
pub const CC_STALL: u32 = 6;
pub const CC_SHORT_PACKET: u32 = 13;
/// Our own code for "no answer in time" (the controller never reports 0).
pub const CC_TIMEOUT: u32 = 0;
/// How long a command (Enable Slot, Address Device, ...) may take.
const COMMAND_MS: u64 = 2_000;
/// How long a transfer may take: USB 2.0 §9.2.6.4 allows 5 s for a control request with data; real sticks can
/// also take seconds for their first SCSI command (QEMU answers at once, which hid too-short spin limits).
pub const TRANSFER_MS: u64 = 5_000;

/// The xHCI completion code in words (xHCI 1.2, table 6-90), for the log (`log usb`).
pub fn cc_name(code: u32) -> &'static str {
    match code {
        CC_TIMEOUT => "fara raspuns in timp",
        1 => "succes",
        2 => "eroare de buffer",
        3 => "babble",
        4 => "eroare de tranzactie USB",
        5 => "TRB gresit",
        CC_STALL => "STALL (dispozitivul refuza)",
        7 => "fara resurse",
        8 => "fara latime de banda",
        11 => "slot neactivat",
        12 => "endpoint neactivat",
        CC_SHORT_PACKET => "pachet scurt",
        17 => "parametru gresit (context)",
        19 => "stare de context gresita",
        22 => "dispozitiv incompatibil",
        26 => "oprit",
        _ => "alt cod",
    }
}

fn rd(a: u64) -> u32 {
    // SAFETY: `a` is a register of the mapped (uncached) XHCI register block.
    unsafe { (a as *const u32).read_volatile() }
}
fn wr(a: u64, v: u32) {
    // SAFETY: as in `rd`.
    unsafe { (a as *mut u32).write_volatile(v) }
}
fn wr64(a: u64, v: u64) {
    wr(a, v as u32);
    wr(a + 4, (v >> 32) as u32);
}

fn wait(mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..SPIN_LIMIT {
        if done() {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

/// Calls `f` until it returns something or `ms` milliseconds pass (measured with the clock; a spin count only if
/// the clock is not running yet).
fn wait_ms<T>(ms: u64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    match crate::time::since_boot_us() {
        Some(start) => loop {
            if let Some(v) = f() {
                return Some(v);
            }
            if crate::time::since_boot_us().is_none_or(|t| t > start + ms * 1000) {
                return f();
            }
            core::hint::spin_loop();
        },
        None => {
            for _ in 0..SPIN_LIMIT {
                if let Some(v) = f() {
                    return Some(v);
                }
                core::hint::spin_loop();
            }
            None
        }
    }
}

/// A zeroed frame the controller will use (DMA).
fn dma_frame() -> Option<u64> {
    let f = frame::alloc_frame()?;
    // SAFETY: fresh frame, reachable through the HHDM.
    unsafe { core::ptr::write_bytes(phys_to_virt(f), 0, PAGE_SIZE as usize) };
    Some(f)
}

fn mem32(phys: u64, index: usize) -> *mut u32 {
    // SAFETY (for users): `phys` is a DMA frame owned by the driver; `index` < 1024.
    unsafe { (phys_to_virt(phys) as *mut u32).add(index) }
}

/// A producer ring (command ring or transfer ring): one segment that loops through a Link TRB.
pub struct Ring {
    pub base: u64,
    index: usize,
    cycle: bool,
}

impl Ring {
    pub fn new() -> Option<Ring> {
        let base = dma_frame()?;
        // Last TRB: link back to the start, toggling the cycle bit.
        let link = TRBS - 1;
        // SAFETY: inside the ring's own frame.
        unsafe {
            mem32(base, link * 4).write_volatile(base as u32);
            mem32(base, link * 4 + 1).write_volatile((base >> 32) as u32);
            mem32(base, link * 4 + 3).write_volatile(TRB_LINK << 10 | 1 << 1); // toggle cycle
        }
        Some(Ring { base, index: 0, cycle: true })
    }

    /// Where the next TRB will go and its cycle bit (for Set TR Dequeue Pointer after a stall).
    fn position(&self) -> (u64, bool) {
        (self.base + self.index as u64 * 16, self.cycle)
    }

    /// Writes one TRB (the cycle bit is added here); returns its physical address.
    fn push(&mut self, trb: [u32; 4]) -> u64 {
        let addr = self.base + self.index as u64 * 16;
        // SAFETY: inside the ring's own frame; the controller does not own this slot (cycle bit not set yet).
        unsafe {
            for i in 0..3 {
                mem32(self.base, self.index * 4 + i).write_volatile(trb[i]);
            }
            mem32(self.base, self.index * 4 + 3).write_volatile(trb[3] | self.cycle as u32);
        }
        self.index += 1;
        if self.index == TRBS - 1 {
            // Hand the link TRB to the controller with the current cycle bit, then wrap.
            // SAFETY: the link TRB is inside the ring's frame.
            unsafe {
                let ctrl = mem32(self.base, (TRBS - 1) * 4 + 3);
                ctrl.write_volatile((ctrl.read_volatile() & !1) | self.cycle as u32);
            }
            self.index = 0;
            self.cycle = !self.cycle;
        }
        addr
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UsbDevice {
    #[allow(dead_code)] // used by the keyboard and storage drivers (P3-06, P3-07)
    pub slot: u8,
    pub port: u8,
    pub speed: u8,
    pub vendor: u16,
    pub product: u16,
    /// Class, subclass and protocol of the first interface.
    pub class: (u8, u8, u8),
    /// Number of the first interface and of the configuration that holds it.
    pub interface: u8,
    pub config: u8,
    /// Endpoints of that interface: (address, attributes, max packet size, interval).
    pub endpoints: [Option<(u8, u8, u16, u8)>; 4],
    /// For each endpoint, bMaxBurst from its SuperSpeed companion descriptor (0 below SuperSpeed).
    pub bursts: [u8; 4],
    /// Index of the XHCI controller the device is on (0 = the first one started; P6-25).
    pub ctrl: u8,
    /// Route String (xHCI 1.2 §8.9): one 4-bit hub port number per hub tier below the root port; 0 on a root port.
    pub route: u32,
    /// Number of hubs between the root port and the device (0 = on a root port).
    pub tier: u8,
    /// Transaction translator for a full/low-speed device behind a high-speed hub: (hub slot, hub port); (0, 0) = none.
    pub tt: (u8, u8),
    /// For a hub, after `explore_hub`: its number of ports and TT think time (slot context fields); 0 otherwise.
    pub hub_ports: u8,
    pub hub_ttt: u8,
    /// HID "boot" interfaces anywhere in the configuration (P6-80): keyboard (protocol 1) or mouse (protocol 2), with
    /// their interrupt IN endpoint. A wireless keyboard + mouse receiver has both.
    pub hid: [Option<HidInterface>; 2],
}

/// A HID boot interface: (interface number, protocol 1 = keyboard / 2 = mouse, interrupt IN endpoint).
pub type HidInterface = (u8, u8, (u8, u8, u16, u8));

/// What changed on a root port since the last look (P6-80).
pub enum PortChange {
    /// Devices found on a newly connected port (the device, and the ones behind it if it is a hub).
    Connected(Vec<UsbDevice>),
    /// Slots of the devices that were on a port that is now empty.
    Disconnected(Vec<u8>),
}

/// Endpoint transfer types (USB attributes bits 0-1).
pub const BULK: u8 = 2;
pub const INTERRUPT: u8 = 3;

impl UsbDevice {
    /// The first endpoint of the given transfer type and direction (`input` = device to host).
    pub fn endpoint(&self, kind: u8, input: bool) -> Option<(u8, u8, u16, u8)> {
        self.endpoints.iter().flatten().copied().find(|&(addr, attr, _, _)| attr & 3 == kind && (addr & 0x80 != 0) == input)
    }
}

impl UsbDevice {
    /// Where the device is: the root port, then the hub port on each tier ("26.3" = port 3 of the hub on root port 26).
    /// On a second or later controller the location starts with it ("c2/4" = port 4 of controller 2).
    pub fn location(&self) -> alloc::string::String {
        let mut s = if self.ctrl == 0 { alloc::string::String::new() } else { alloc::format!("c{}/", self.ctrl + 1) };
        s += &alloc::format!("{}", self.port);
        for t in 0..self.tier {
            s += &alloc::format!(".{}", self.route >> (4 * t as u32) & 0xF);
        }
        s
    }

    pub fn kind(&self) -> &'static str {
        match self.class {
            (0x03, 0x01, 0x01) => "tastatura (HID)",
            (0x03, 0x01, 0x02) => "mouse (HID)",
            (0x03, _, _) => "dispozitiv HID",
            (0x08, 0x06, 0x50) => "stocare (Mass Storage)",
            (0x08, _, _) => "stocare",
            (0x09, _, _) => "hub",
            (0x0E, _, _) => "camera video",
            (0xE0, _, _) => "bluetooth/wireless",
            _ => "alt dispozitiv",
        }
    }
}

pub struct Xhci {
    /// Position in the list of started controllers (P6-25).
    pub index: u8,
    op: u64,
    runtime: u64,
    doorbells: u64,
    ports: u8,
    context_size: usize,
    dcbaa: u64,
    commands: Ring,
    events: u64,
    event_index: usize,
    event_cycle: bool,
    /// Transfer ring of endpoint 0 for each slot.
    ep0: Vec<(u8, Ring)>,
    pub devices: Vec<UsbDevice>,
    /// Transfer events read from the event ring but not yet claimed by their driver.
    pending: [Transfer; 32],
    pending_len: usize,
}

/// A transfer event: (slot, endpoint DCI, completion code, bytes NOT transferred).
pub type Transfer = (u8, u8, u32, u32);

impl Xhci {
    fn port_reg(&self, port: u8) -> u64 {
        self.op + 0x400 + 0x10 * (port as u64 - 1)
    }

    /// Takes the next event from the event ring, if the controller has written one.
    fn next_event(&mut self) -> Option<[u32; 4]> {
        let i = self.event_index;
        // SAFETY: the event ring frame belongs to the driver; slot i < TRBS.
        let ctrl = unsafe { mem32(self.events, i * 4 + 3).read_volatile() };
        if (ctrl & 1 != 0) != self.event_cycle {
            return None;
        }
        // SAFETY: as above.
        let trb = unsafe { [0, 1, 2].map(|k| mem32(self.events, i * 4 + k).read_volatile()) };
        self.event_index += 1;
        if self.event_index == TRBS {
            self.event_index = 0;
            self.event_cycle = !self.event_cycle;
        }
        // Tell the controller how far we read (and clear the "event handler busy" bit).
        wr64(self.runtime + 0x20 + 0x18, (self.events + self.event_index as u64 * 16) | 1 << 3);
        Some([trb[0], trb[1], trb[2], ctrl])
    }

    /// Keeps a transfer event for the driver that will ask for it (the oldest is dropped if full).
    fn keep(&mut self, e: [u32; 4]) {
        let t = ((e[3] >> 24) as u8, ((e[3] >> 16) & 0x1F) as u8, e[2] >> 24, e[2] & 0xFF_FFFF);
        if self.pending_len == self.pending.len() {
            self.pending.copy_within(1.., 0);
            self.pending_len -= 1;
        }
        self.pending[self.pending_len] = t;
        self.pending_len += 1;
    }

    /// Waits up to `ms` for an event of type `kind`. Transfer events of other endpoints are kept for their
    /// drivers; other events (port changes) are skipped.
    fn wait_event(&mut self, kind: u32, ms: u64) -> Option<[u32; 4]> {
        wait_ms(ms, || {
            let e = self.next_event()?;
            let t = (e[3] >> 10) & 0x3F;
            if t == kind && (kind != EVT_TRANSFER || (e[3] >> 16) & 0x1F == 1) {
                return Some(e);
            }
            if t == EVT_TRANSFER {
                self.keep(e);
            }
            None
        })
    }

    /// The next finished transfer of endpoint `dci` of `slot`, if there is one (no waiting).
    pub fn take_transfer(&mut self, slot: u8, dci: u8) -> Option<Transfer> {
        while let Some(e) = self.next_event() {
            if (e[3] >> 10) & 0x3F == EVT_TRANSFER {
                self.keep(e);
            }
        }
        let i = self.pending[..self.pending_len].iter().position(|t| t.0 == slot && t.1 == dci)?;
        let t = self.pending[i];
        self.pending.copy_within(i + 1..self.pending_len, i);
        self.pending_len -= 1;
        Some(t)
    }

    /// Waits up to `TRANSFER_MS` for the next finished transfer of endpoint `dci` of `slot`.
    pub fn wait_transfer(&mut self, slot: u8, dci: u8) -> Option<Transfer> {
        wait_ms(TRANSFER_MS, || self.take_transfer(slot, dci))
    }

    /// Forgets finished transfers of an endpoint nobody waited for (e.g. one that answered after its time-out).
    pub fn drop_stale(&mut self, slot: u8, dci: u8) -> usize {
        let mut n = 0;
        while self.take_transfer(slot, dci).is_some() {
            n += 1;
        }
        n
    }

    /// After a STALL on endpoint `dci` (address `ep_addr`): Reset Endpoint, move the controller past the stalled
    /// TRB (Set TR Dequeue Pointer) and CLEAR_FEATURE(ENDPOINT_HALT) on the device (xHCI 1.2 §4.6.8, USB 2.0 §9.4.1).
    pub fn clear_halt(&mut self, slot: u8, dci: u8, ep_addr: u8, ring: &Ring) -> Result<(), u32> {
        let target = (dci as u32) << 16 | (slot as u32) << 24;
        self.command([0, 0, 0, TRB_RESET_ENDPOINT << 10 | target])?;
        let (at, cycle) = ring.position();
        self.command([at as u32 | cycle as u32, (at >> 32) as u32, 0, TRB_SET_TR_DEQUEUE << 10 | target])?;
        self.control_out(slot, [0x02, 1, 0, 0, ep_addr, 0, 0, 0])
    }

    /// Runs one command; returns the completion event.
    fn command(&mut self, trb: [u32; 4]) -> Result<[u32; 4], u32> {
        self.commands.push(trb);
        wr(self.doorbells, 0);
        let e = self.wait_event(EVT_COMMAND_DONE, COMMAND_MS).ok_or(CC_TIMEOUT)?;
        let code = e[2] >> 24;
        if code == CC_SUCCESS { Ok(e) } else { Err(code) }
    }

    /// Control transfer on endpoint 0 of `slot` without a data stage (a "set" request).
    pub fn control_out(&mut self, slot: u8, request: [u8; 8]) -> Result<(), u32> {
        let ring = &mut self.ep0.iter_mut().find(|(s, _)| *s == slot).ok_or(CC_TIMEOUT)?.1;
        let setup = u64::from_le_bytes(request);
        ring.push([setup as u32, (setup >> 32) as u32, 8, TRB_SETUP << 10 | 1 << 6]); // IDT, no data
        ring.push([0, 0, 0, TRB_STATUS << 10 | 1 << 16 | 1 << 5]); // IN status, interrupt on completion
        wr(self.doorbells + 4 * slot as u64, 1);
        let e = self.wait_event(EVT_TRANSFER, TRANSFER_MS).ok_or(CC_TIMEOUT)?;
        let code = e[2] >> 24;
        if code == CC_SUCCESS { Ok(()) } else { Err(code) }
    }

    /// Sets up endpoints of `dev` (one Configure Endpoint command) and returns the DCI and ring of each.
    pub fn configure_endpoints(&mut self, dev: &UsbDevice, eps: &[(u8, u8, u16, u8)]) -> Option<Vec<(u8, Ring)>> {
        let input = dma_frame()?;
        let mut out = Vec::new();
        let mut add = 1u32; // slot context
        let mut last = 1;
        for &(addr, attr, mps, interval) in eps {
            let input_dir = addr & 0x80 != 0;
            let dci = (addr & 0x0F) * 2 + input_dir as u8; // OUT n -> 2n, IN n -> 2n + 1
            let ring = Ring::new()?;
            let kind: u32 = match (attr & 3, input_dir) {
                (BULK, false) => 2,
                (BULK, true) => 6,
                (INTERRUPT, false) => 3,
                (INTERRUPT, true) => 7,
                _ => return None,
            };
            // Interval in 125 us units, as a power of two: full/low speed give milliseconds, faster ones 2^(n-1).
            let ival = match attr & 3 {
                INTERRUPT if dev.speed < 3 => (interval.max(1) as u32 * 8).ilog2(),
                INTERRUPT => interval.clamp(1, 16) as u32 - 1,
                _ => 0,
            };
            let esit = if attr & 3 == INTERRUPT { mps as u32 } else { 0 };
            // SuperSpeed: the burst the device announced (companion descriptor); 0 (one packet) otherwise.
            let burst = dev.endpoints.iter().position(|e| e.is_some_and(|e| e.0 == addr)).map_or(0, |k| dev.bursts[k]) as u32;
            // Average TRB length: 3 KiB for bulk (xHCI 1.2 §4.14.1.1), 8 for interrupt.
            let average = if esit != 0 { 8 } else { 3072 };
            // SAFETY: input context frame owned by the driver; offsets inside it.
            unsafe {
                let ep = self.ctx(input, dci as usize + 1);
                ep.write_volatile(ival << 16);
                ep.add(1).write_volatile((mps as u32) << 16 | burst << 8 | kind << 3 | 3 << 1); // type, 3 retries
                ep.add(2).write_volatile(ring.base as u32 | 1);
                ep.add(3).write_volatile((ring.base >> 32) as u32);
                ep.add(4).write_volatile(esit << 16 | average);
            }
            add |= 1 << dci;
            last = last.max(dci as u32);
            out.push((dci, ring));
        }
        // SAFETY: as above.
        unsafe {
            self.ctx(input, 0).add(1).write_volatile(add);
            let slot_ctx = self.ctx(input, 1);
            // A hub also gets the Hub bit, its port count and (high speed) TT think time here (xHCI 1.2 §4.6.6, §6.2.2).
            let hub = (dev.hub_ports != 0) as u32;
            slot_ctx.write_volatile(last << 27 | hub << 26 | (dev.speed as u32) << 20 | dev.route);
            slot_ctx.add(1).write_volatile((dev.hub_ports as u32) << 24 | (dev.port as u32) << 16);
            slot_ctx.add(2).write_volatile((dev.hub_ttt as u32 * hub) << 16 | (dev.tt.1 as u32) << 8 | dev.tt.0 as u32);
        }
        let r = self.command([input as u32, (input >> 32) as u32, 0, TRB_CONFIGURE_ENDPOINT << 10 | (dev.slot as u32) << 24]);
        frame::free_frame(input);
        if let Err(code) = r {
            crate::warn!("usb: port {}: Configure Endpoint a esuat (cod {}: {})", dev.location(), code, cc_name(code));
            return None;
        }
        crate::info!("usb: port {}: Configure Endpoint ok ({} endpoint-uri)", dev.location(), eps.len());
        Some(out)
    }

    /// Queues a transfer of `len` bytes from/to `buf` (physical) on `ring`, endpoint `dci` of `slot`
    /// (the direction is the endpoint's).
    pub fn queue(&mut self, slot: u8, dci: u8, ring: &mut Ring, buf: u64, len: u32) {
        ring.push([buf as u32, (buf >> 32) as u32, len, TRB_NORMAL << 10 | 1 << 5 | 1 << 2]); // IOC, ISP
        wr(self.doorbells + 4 * slot as u64, dci as u32);
    }

    /// Control transfer on endpoint 0 of `slot` with an IN data stage into `buf` (physical, <= 4 KiB).
    fn control_in(&mut self, slot: u8, request: [u8; 8], buf: u64, len: u16) -> Result<(), u32> {
        let ring = &mut self.ep0.iter_mut().find(|(s, _)| *s == slot).ok_or(CC_TIMEOUT)?.1;
        let setup = u64::from_le_bytes(request);
        ring.push([setup as u32, (setup >> 32) as u32, 8, TRB_SETUP << 10 | 1 << 6 | 3 << 16]); // IDT, IN data
        ring.push([buf as u32, (buf >> 32) as u32, len as u32, TRB_DATA << 10 | 1 << 16]); // IN
        ring.push([0, 0, 0, TRB_STATUS << 10 | 1 << 5]); // OUT status, interrupt on completion
        wr(self.doorbells + 4 * slot as u64, 1); // endpoint 0 = DCI 1
        let e = self.wait_event(EVT_TRANSFER, TRANSFER_MS).ok_or(CC_TIMEOUT)?;
        let code = e[2] >> 24;
        if code == CC_SUCCESS || code == CC_SHORT_PACKET { Ok(()) } else { Err(code) }
    }

    /// Context `index` (0 = slot / input control, 1 = slot in an input context, ...) inside a context frame.
    fn ctx(&self, frame: u64, index: usize) -> *mut u32 {
        mem32(frame, index * self.context_size / 4)
    }

    /// Resets a connected port and gives the device an address. Returns its slot.
    fn attach(&mut self, port: u8) -> Option<UsbDevice> {
        let reg = self.port_reg(port);
        let sc = rd(reg);
        if sc & 1 == 0 {
            return None; // nothing connected
        }
        if sc & (1 << 1) == 0 {
            // Not enabled yet (USB 2 ports need a reset): PP | PR, then wait for "reset change".
            wr(reg, 1 << 9 | 1 << 4);
            if !wait(|| rd(reg) & (1 << 21) != 0) {
                crate::warn!("usb: portul {} nu se reseteaza", port);
                return None;
            }
            wr(reg, 1 << 9 | 1 << 21 | 1 << 17); // clear the change bits
            if !wait(|| rd(reg) & (1 << 1) != 0) {
                return None;
            }
        }
        let speed = ((rd(reg) >> 10) & 0xF) as u8;
        self.address(port, 0, 0, speed, (0, 0))
    }

    /// Gives an address to the device on root port `port` (directly, or behind hubs: `route`, `tier`, `tt`) and reads
    /// its descriptors. Every step goes to the log (`log usb`) with the controller's completion code.
    fn address(&mut self, port: u8, route: u32, tier: u8, speed: u8, tt: (u8, u8)) -> Option<UsbDevice> {
        let mut at = alloc::format!("{}", port);
        for t in 0..tier {
            at += &alloc::format!(".{}", route >> (4 * t as u32) & 0xF);
        }
        let fail = |step: &str, code: u32| -> Option<UsbDevice> {
            crate::warn!("usb: port {}: {} a esuat (cod {}: {})", at, step, code, cc_name(code));
            None
        };
        let slot = match self.command([0, 0, 0, TRB_ENABLE_SLOT << 10]) {
            Ok(e) => (e[3] >> 24) as u8,
            Err(c) => return fail("Enable Slot", c),
        };

        // Device context (output) and input context for Address Device.
        let output = dma_frame()?;
        let input = dma_frame()?;
        let ring = Ring::new()?;
        // SAFETY: DCBAA has 256 entries of 8 bytes in its frame; slot < 256.
        unsafe { (phys_to_virt(self.dcbaa) as *mut u64).add(slot as usize).write_volatile(output) };
        let max_packet: u32 = match speed {
            4 => 512, // SuperSpeed
            3 => 64,  // High Speed
            _ => 8,   // Full/Low Speed: 8 to start with, corrected after the first descriptor
        };
        // SAFETY: input context frame owned by the driver; all offsets are inside it.
        unsafe {
            self.ctx(input, 0).add(1).write_volatile(0b11); // add slot context and endpoint 0
            let slot_ctx = self.ctx(input, 1);
            slot_ctx.write_volatile(1 << 27 | (speed as u32) << 20 | route); // one context entry, speed, route
            slot_ctx.add(1).write_volatile((port as u32) << 16); // root hub port
            slot_ctx.add(2).write_volatile((tt.1 as u32) << 8 | tt.0 as u32); // TT hub slot and port (behind a hub)
            let ep0 = self.ctx(input, 2);
            ep0.add(1).write_volatile(max_packet << 16 | 4 << 3 | 3 << 1); // control endpoint, 3 retries
            ep0.add(2).write_volatile(ring.base as u32 | 1); // dequeue pointer, cycle state 1
            ep0.add(3).write_volatile((ring.base >> 32) as u32);
            ep0.add(4).write_volatile(8); // average TRB length
        }
        self.ep0.push((slot, ring));
        if let Err(code) = self.command([input as u32, (input >> 32) as u32, 0, TRB_ADDRESS_DEVICE << 10 | (slot as u32) << 24]) {
            return fail("Address Device", code);
        }

        // Device descriptor: first 8 bytes (to learn the real max packet size), then all 18.
        let buf = dma_frame()?;
        let get = |kind: u16, len: u16| [0x80u8, 6, 0, (kind >> 8) as u8, 0, 0, len as u8, (len >> 8) as u8];
        if let Err(c) = self.control_in(slot, get(0x0100, 8), buf, 8) {
            return fail("GET_DESCRIPTOR dispozitiv (8 octeti)", c);
        }
        // SAFETY: the buffer frame belongs to the driver; the transfer finished.
        let mps0 = unsafe { *phys_to_virt(buf).add(7) } as u32;
        if speed < 3 && mps0 != max_packet && mps0 != 0 {
            // SAFETY: input context frame owned by the driver.
            unsafe {
                self.ctx(input, 0).add(1).write_volatile(0b10); // evaluate endpoint 0 only
                let ep0 = self.ctx(input, 2).add(1);
                ep0.write_volatile((ep0.read_volatile() & 0xFFFF) | mps0 << 16);
            }
            if let Err(c) = self.command([input as u32, (input >> 32) as u32, 0, TRB_EVALUATE_CONTEXT << 10 | (slot as u32) << 24]) {
                return fail("Evaluate Context", c);
            }
        }
        if let Err(c) = self.control_in(slot, get(0x0100, 18), buf, 18) {
            return fail("GET_DESCRIPTOR dispozitiv (18 octeti)", c);
        }
        // SAFETY: as above; 18 bytes were written.
        let d = unsafe { core::slice::from_raw_parts(phys_to_virt(buf), 18) };
        let (vendor, product) = (u16::from_le_bytes([d[8], d[9]]), u16::from_le_bytes([d[10], d[11]]));
        let mut class = (d[4], d[5], d[6]);

        // Configuration descriptor: the device class is often in the first interface.
        if let Err(c) = self.control_in(slot, get(0x0200, 9), buf, 9) {
            return fail("GET_DESCRIPTOR configuratie (9 octeti)", c);
        }
        // SAFETY: as above.
        let total = u16::from_le_bytes(unsafe { [*phys_to_virt(buf).add(2), *phys_to_virt(buf).add(3)] }).min(512);
        if let Err(c) = self.control_in(slot, get(0x0200, total), buf, total) {
            return fail("GET_DESCRIPTOR configuratie (completa)", c);
        }
        // SAFETY: as above; `total` bytes were requested (fewer may arrive: the rest stays zero).
        let cfg = unsafe { core::slice::from_raw_parts(phys_to_virt(buf), total as usize) };
        let config = cfg.get(5).copied().unwrap_or(1);
        let (mut interface, mut endpoints, mut found, mut in_first) = (0, [None; 4], 0, false);
        let mut bursts = [0u8; 4];
        let mut seen_interface = false;
        let mut hid: [Option<HidInterface>; 2] = [None; 2];
        // The HID boot interface being read (number, protocol) until its interrupt IN endpoint is found.
        let mut hid_open: Option<(u8, u8)> = None;
        let mut i = 0;
        while i + 2 <= cfg.len() && cfg[i] >= 2 {
            match cfg[i + 1] {
                4 if i + 9 <= cfg.len() => {
                    // Interface descriptor: only the first one is used for now.
                    in_first = !seen_interface;
                    let (c, sc, p) = (cfg[i + 5], cfg[i + 6], cfg[i + 7]);
                    hid_open = if c == 0x03 && sc == 0x01 && (p == 1 || p == 2) { Some((cfg[i + 2], p)) } else { None };
                    if !seen_interface {
                        seen_interface = true;
                        interface = cfg[i + 2];
                        if class.0 == 0 {
                            class = (cfg[i + 5], cfg[i + 6], cfg[i + 7]);
                        }
                    }
                }
                5 if i + 7 <= cfg.len() => {
                    // Endpoint descriptor: address, attributes, max packet size, interval.
                    let mps = u16::from_le_bytes([cfg[i + 4], cfg[i + 5]]) & 0x7FF;
                    let ep = (cfg[i + 2], cfg[i + 3], mps, cfg[i + 6]);
                    if in_first && found < endpoints.len() {
                        endpoints[found] = Some(ep);
                        found += 1;
                    }
                    if let Some((num, protocol)) = hid_open {
                        if ep.1 & 3 == INTERRUPT && ep.0 & 0x80 != 0 {
                            if let Some(free) = hid.iter_mut().find(|h| h.is_none()) {
                                *free = Some((num, protocol, ep));
                            }
                            hid_open = None;
                        }
                    }
                }
                0x30 if i + 3 <= cfg.len() && in_first && found > 0 => {
                    // SuperSpeed endpoint companion of the endpoint just read: bMaxBurst.
                    bursts[found - 1] = cfg[i + 2].min(15);
                }
                _ => {}
            }
            i += cfg[i] as usize;
        }
        frame::free_frame(buf);
        frame::free_frame(input);
        // A keyboard or mouse whose first interface is something else: show it as what it is (P6-80).
        if let Some((num, protocol, _)) = hid[0] {
            if class != (0x03, 0x01, protocol) && (class.0 == 0 || class.0 == 0x03 || class.0 == 0xFF) {
                crate::info!("usb: port {}: interfata HID boot {} ({}) folosita", at, num, if protocol == 1 { "tastatura" } else { "mouse" });
                class = (0x03, 0x01, protocol);
            }
        }
        crate::info!(
            "usb: port {}: slot {}, viteza {}, pachet maxim EP0 {}, configuratia {} ({} octeti), endpoint-uri {}",
            at, slot, speed, if speed < 3 && mps0 != 0 { mps0 } else { max_packet }, config, total,
            endpoints.iter().flatten().zip(bursts).map(|(e, b)| alloc::format!("{:02x}/{}/{}/b{}", e.0, e.1 & 3, e.2, b))
                .collect::<Vec<_>>().join(" ")
        );
        Some(UsbDevice {
            slot, port, speed, vendor, product, class, interface, config, endpoints, bursts,
            ctrl: self.index, route, tier, tt, hub_ports: 0, hub_ttt: 0, hid,
        })
    }

    /// Hub class request on endpoint 0 of `hub` without data (USB 2.0 §11.24.2, USB 3.2 §10.16.2).
    fn hub_out(&mut self, hub: &UsbDevice, request: u8, value: u16, index: u16) -> Result<(), u32> {
        // Recipient: the hub itself (index 0, e.g. SET_HUB_DEPTH) or one of its ports.
        let kind = if index == 0 { 0x20 } else { 0x23 };
        self.control_out(hub.slot, [kind, request, value as u8, (value >> 8) as u8, index as u8, (index >> 8) as u8, 0, 0])
    }

    /// GET_STATUS of hub port `p`: (wPortStatus, wPortChange).
    fn hub_port_status(&mut self, hub: &UsbDevice, p: u8, buf: u64) -> Option<(u16, u16)> {
        self.control_in(hub.slot, [0xA3, 0, 0, 0, p, 0, 4, 0], buf, 4).ok()?;
        // SAFETY: the buffer frame belongs to the driver; 4 bytes were written.
        let b = unsafe { core::slice::from_raw_parts(phys_to_virt(buf), 4) };
        Some((u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]])))
    }

    /// Looks at every root port for a connect status change (P6-80, xHCI 1.2 §5.4.8): a new device gets an address (and,
    /// for a hub, its devices too); the devices of a port that became empty lose their slot. Ports whose change bit is
    /// set but whose state matches what is known (a device found at start-up) are only acknowledged.
    pub fn port_changes(&mut self) -> Vec<PortChange> {
        let mut out = Vec::new();
        for port in 1..=self.ports {
            let reg = self.port_reg(port);
            let sc = rd(reg);
            if sc & (1 << 17) == 0 {
                continue;
            }
            // Acknowledge: write 1 only to the change bit (bit 1 would disable the port), keep the port powered.
            wr(reg, 1 << 9 | 1 << 17);
            let known = self.devices.iter().any(|d| d.port == port);
            if sc & 1 != 0 && !known {
                crate::sched::sleep_ms(100); // connection debounce (USB 2.0 §7.1.7.3)
                if rd(reg) & 1 == 0 {
                    continue;
                }
                let found = self.attach_all(port);
                if !found.is_empty() {
                    out.push(PortChange::Connected(found));
                }
            } else if sc & 1 == 0 && known {
                let slots: Vec<u8> = self.devices.iter().filter(|d| d.port == port).map(|d| d.slot).collect();
                self.devices.retain(|d| d.port != port);
                for &slot in &slots {
                    self.release_slot(slot);
                }
                crate::info!(
                    "usb: port {}{}: deconectat (slot {} eliberat)",
                    if self.index == 0 { alloc::string::String::new() } else { alloc::format!("c{}/", self.index + 1) },
                    port,
                    slots.iter().map(|s| alloc::format!("{}", s)).collect::<Vec<_>>().join(", ")
                );
                out.push(PortChange::Disconnected(slots));
            }
        }
        out
    }

    /// Gives an address to the device on root port `port` and, if it is a hub, to the devices behind it; logs them
    /// and adds them to `devices`.
    fn attach_all(&mut self, port: u8) -> Vec<UsbDevice> {
        let Some(first) = self.attach(port) else {
            crate::warn!("usb: port {}: conectat, dar dispozitivul nu raspunde", port);
            return Vec::new();
        };
        let mut found = alloc::vec![first];
        let mut i = 0;
        while i < found.len() {
            if found[i].class.0 == 0x09 {
                let mut hub = found[i];
                let behind = self.explore_hub(&mut hub);
                found[i] = hub;
                found.extend(behind);
            }
            i += 1;
        }
        for d in &found {
            crate::info!(
                "usb: port {}: conectat {:04x}:{:04x} {} (clasa {:02x}:{:02x}:{:02x}, viteza {})",
                d.location(), d.vendor, d.product, d.kind(), d.class.0, d.class.1, d.class.2, d.speed
            );
        }
        self.devices.extend(found.iter().copied());
        found
    }

    /// Frees `slot` after its device was unplugged: Disable Slot, its endpoint-0 ring, its device context and any
    /// transfer events still kept for it.
    fn release_slot(&mut self, slot: u8) {
        if let Err(code) = self.command([0, 0, 0, TRB_DISABLE_SLOT << 10 | (slot as u32) << 24]) {
            crate::warn!("usb: Disable Slot {} a esuat (cod {}: {})", slot, code, cc_name(code));
        }
        let keep: Vec<Transfer> = self.pending[..self.pending_len].iter().copied().filter(|t| t.0 != slot).collect();
        self.pending_len = keep.len();
        self.pending[..keep.len()].copy_from_slice(&keep);
        if let Some(k) = self.ep0.iter().position(|(s, _)| *s == slot) {
            let (_, ring) = self.ep0.remove(k);
            frame::free_frame(ring.base);
        }
        // SAFETY: DCBAA has 256 entries of 8 bytes in its frame; slot < 256. The slot is disabled, so the controller no
        // longer uses its device context.
        unsafe {
            let entry = (phys_to_virt(self.dcbaa) as *mut u64).add(slot as usize);
            let output = entry.read_volatile();
            entry.write_volatile(0);
            if output != 0 {
                frame::free_frame(output);
            }
        }
    }

    /// Turns `hub` into a hub for the controller and gives an address to every device on its ports (USB 2.0 chapter 11,
    /// USB 3.2 chapter 10, xHCI 1.2 §4.6.6 and §8.9). Returns those devices; `hub` gets its port count.
    fn explore_hub(&mut self, hub: &mut UsbDevice) -> Vec<UsbDevice> {
        let mut out = Vec::new();
        let at = hub.location();
        let warn = |step: &str, code: u32| {
            crate::warn!("usb: hub {}: {} a esuat (cod {}: {})", at, step, code, cc_name(code));
        };
        if hub.tier >= 5 {
            crate::warn!("usb: hub {}: prea multe hub-uri unul dupa altul (maxim 5)", at);
            return out;
        }
        let Some(buf) = dma_frame() else { return out };
        if let Err(c) = self.control_out(hub.slot, [0, 9, hub.config, 0, 0, 0, 0, 0]) {
            warn("SET_CONFIGURATION", c);
            frame::free_frame(buf);
            return out;
        }
        // Hub descriptor: type 0x2A for SuperSpeed hubs, 0x29 for USB 2 hubs.
        let (kind, len) = if hub.speed >= 4 { (0x2Au8, 12u8) } else { (0x29, 71) };
        if let Err(c) = self.control_in(hub.slot, [0xA0, 6, 0, kind, 0, 0, len, 0], buf, len as u16) {
            warn("GET_DESCRIPTOR hub", c);
            frame::free_frame(buf);
            return out;
        }
        // SAFETY: as above; at least the fixed part (7 bytes) of the descriptor was requested.
        let d = unsafe { core::slice::from_raw_parts(phys_to_virt(buf), 8) };
        let ports = d[2].min(15);
        let characteristics = u16::from_le_bytes([d[3], d[4]]);
        let power_ms = (d[5] as u64 * 2).max(20);
        hub.hub_ports = ports;
        hub.hub_ttt = if hub.speed == 3 { (characteristics >> 5 & 3) as u8 } else { 0 };
        // The controller learns it is a hub (Hub bit, ports, TT) through Configure Endpoint; the status-change
        // endpoint is configured with it but not used (the ports are read once, here).
        let eps: Vec<_> = hub.endpoint(INTERRUPT, true).into_iter().collect();
        if self.configure_endpoints(hub, &eps).is_none() {
            return out;
        }
        if hub.speed >= 4 {
            if let Err(c) = self.hub_out(hub, 12, hub.tier as u16, 0) {
                warn("SET_HUB_DEPTH", c); // SuperSpeed hubs need their tier for the route string
            }
        }
        crate::info!(
            "usb: hub {}: {:04x}:{:04x}, viteza {}, {} porturi, alimentare {} ms",
            at, hub.vendor, hub.product, hub.speed, ports, power_ms
        );
        for p in 1..=ports {
            if let Err(c) = self.hub_out(hub, 3, 8, p as u16) {
                warn("SET_FEATURE PORT_POWER", c);
            }
        }
        crate::sched::sleep_ms(power_ms + 100); // power good + connect debounce (USB 2.0 §7.1.7.3)
        for p in 1..=ports {
            let Some((status, _)) = self.hub_port_status(hub, p, buf) else {
                crate::warn!("usb: hub {} port {}: GET_STATUS a esuat", at, p);
                continue;
            };
            if status & 1 == 0 {
                continue; // nothing connected
            }
            if let Err(c) = self.hub_out(hub, 3, 4, p as u16) {
                warn("SET_FEATURE PORT_RESET", c);
                continue;
            }
            // Wait for C_PORT_RESET (change bit 4) with the port enabled (status bit 1).
            let done = wait_ms(500, || {
                crate::sched::sleep_ms(10);
                self.hub_port_status(hub, p, buf).filter(|&(s, c)| c & 1 << 4 != 0 && s & 2 != 0)
            });
            let _ = self.hub_out(hub, 1, 20, p as u16); // clear C_PORT_RESET
            let _ = self.hub_out(hub, 1, 16, p as u16); // clear C_PORT_CONNECTION
            let Some((status, _)) = done else {
                crate::warn!("usb: hub {} port {}: resetul nu s-a terminat", at, p);
                continue;
            };
            crate::sched::sleep_ms(10); // reset recovery (USB 2.0 §7.1.7.5)
            // xHCI speed codes: 1 full, 2 low, 3 high, 4 SuperSpeed.
            let speed = if hub.speed >= 4 {
                4
            } else if status & 1 << 9 != 0 {
                2
            } else if status & 1 << 10 != 0 {
                3
            } else {
                1
            };
            let route = hub.route | (p as u32) << (4 * hub.tier as u32);
            let tt = if hub.speed == 3 && speed < 3 { (hub.slot, p) } else { hub.tt };
            crate::info!("usb: hub {} port {}: dispozitiv conectat, viteza {} (stare {:04x})", at, p, speed, status);
            if let Some(d) = self.address(hub.port, route, hub.tier + 1, speed, tt) {
                out.push(d);
            }
        }
        frame::free_frame(buf);
        out
    }
}

/// Starts every XHCI controller on PCI and finds the devices on their ports. A laptop can have several
/// (Tiger Lake: one for Thunderbolt, one for the USB-A ports, C-23); one that fails does not stop the others.
pub fn init_all() -> Vec<Xhci> {
    let mut out = Vec::new();
    for dev in crate::pci::find_all(0x0C, 0x03, 0x30) {
        let index = out.len() as u8;
        match start(dev, index) {
            Some(x) => {
                dev.claim("xhci");
                out.push(x);
            }
            None => crate::warn!("usb: controlerul XHCI {} nu porneste", dev.address()),
        }
    }
    if out.len() > 1 {
        let total: usize = out.iter().map(|x| x.devices.len()).sum();
        crate::info!("usb: {} controlere XHCI pornite, {} dispozitive in total", out.len(), total);
    }
    out
}

/// Starts one XHCI controller and finds the devices connected to its ports.
fn start(dev: crate::pci::Device, index: u8) -> Option<Xhci> {
    dev.enable();
    let base = paging::map_mmio(dev.bar(0)?, 0x10000).ok()?;
    let caplen = rd(base) & 0xFF;
    let hcs1 = rd(base + 0x04);
    let hcs2 = rd(base + 0x08);
    let hcc1 = rd(base + 0x10);
    let op = base + caplen as u64;
    let runtime = base + (rd(base + 0x18) & !0x1F) as u64;
    let doorbells = base + (rd(base + 0x14) & !0x3) as u64;

    // Take the controller from the firmware (USB Legacy Support capability).
    let mut cap = base + (((hcc1 >> 16) & 0xFFFF) as u64) * 4;
    if cap != base {
        loop {
            let v = rd(cap);
            if v & 0xFF == 1 {
                wr(cap, v | 1 << 24);
                wait(|| rd(cap) & (1 << 16) == 0);
                break;
            }
            let next = (v >> 8) & 0xFF;
            if next == 0 {
                break;
            }
            cap += next as u64 * 4;
        }
    }

    // Stop and reset.
    wr(op, rd(op) & !1);
    if !wait(|| rd(op + 0x04) & 1 != 0) {
        crate::warn!("usb: controlerul nu se opreste");
        return None;
    }
    wr(op, 1 << 1);
    if !wait(|| rd(op) & (1 << 1) == 0 && rd(op + 0x04) & (1 << 11) == 0) {
        crate::warn!("usb: controlerul nu termina resetarea");
        return None;
    }

    let slots = (hcs1 & 0xFF).min(32);
    wr(op + 0x38, slots);
    let dcbaa = dma_frame()?;
    let scratch = ((hcs2 >> 27) & 0x1F) | ((hcs2 >> 21) & 0x1F) << 5;
    if scratch > 0 {
        let array = dma_frame()?;
        for i in 0..scratch.min(512) as usize {
            let page = dma_frame()?;
            // SAFETY: the scratchpad array frame holds 512 pointers; i < 512.
            unsafe { (phys_to_virt(array) as *mut u64).add(i).write_volatile(page) };
        }
        // SAFETY: entry 0 of the DCBAA points to the scratchpad array.
        unsafe { (phys_to_virt(dcbaa) as *mut u64).write_volatile(array) };
    }
    wr64(op + 0x30, dcbaa);
    let commands = Ring::new()?;
    wr64(op + 0x18, commands.base | 1);

    // Event ring: one segment, described by a one-entry segment table.
    let events = dma_frame()?;
    let erst = dma_frame()?;
    // SAFETY: the ERST frame belongs to the driver: entry 0 = segment address and size.
    unsafe {
        (phys_to_virt(erst) as *mut u64).write_volatile(events);
        (phys_to_virt(erst) as *mut u32).add(2).write_volatile(TRBS as u32);
    }
    let ir0 = runtime + 0x20;
    wr(ir0 + 0x08, 1);
    wr64(ir0 + 0x18, events);
    wr64(ir0 + 0x10, erst);

    wr(op, rd(op) | 1); // run
    if !wait(|| rd(op + 0x04) & 1 == 0) {
        crate::warn!("usb: controlerul nu porneste");
        return None;
    }
    let mut x = Xhci {
        index,
        op,
        runtime,
        doorbells,
        ports: (hcs1 >> 24) as u8,
        context_size: if hcc1 & (1 << 2) != 0 { 64 } else { 32 },
        dcbaa,
        commands,
        events,
        event_index: 0,
        event_cycle: true,
        ep0: Vec::new(),
        devices: Vec::new(),
        pending: [(0, 0, 0, 0); 32],
        pending_len: 0,
    };
    // USB 3 ports finish link training on their own; give them a moment after the start.
    crate::sched::sleep_ms(50);
    for port in 1..=x.ports {
        if let Some(d) = x.attach(port) {
            crate::info!(
                "usb: port {}: {:04x}:{:04x} {} (clasa {:02x}:{:02x}:{:02x}, viteza {})",
                d.location(), d.vendor, d.product, d.kind(), d.class.0, d.class.1, d.class.2, d.speed
            );
            x.devices.push(d);
        }
    }
    // Devices behind hubs (P6-14): each hub found, root or not, is explored once; its devices join the list.
    let mut i = 0;
    while i < x.devices.len() {
        if x.devices[i].class.0 == 0x09 {
            let mut hub = x.devices[i];
            let found = x.explore_hub(&mut hub);
            x.devices[i] = hub;
            for d in found {
                crate::info!(
                    "usb: port {}: {:04x}:{:04x} {} (clasa {:02x}:{:02x}:{:02x}, viteza {})",
                    d.location(), d.vendor, d.product, d.kind(), d.class.0, d.class.1, d.class.2, d.speed
                );
                x.devices.push(d);
            }
        }
        i += 1;
    }
    crate::info!("usb: controler XHCI pornit, {} porturi, {} dispozitive ({})", x.ports, x.devices.len(), dev.address());
    Some(x)
}
