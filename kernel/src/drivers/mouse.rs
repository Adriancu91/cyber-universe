//! PS/2 mouse on the second port of the 8042 controller (IRQ 12): 3-byte packets -> `input::MouseEvent`; a mouse with a
//! wheel (IntelliMouse, device ID 3 or 4 after the sample-rate knock 200, 100, 80) sends 4-byte packets, the fourth byte
//! being the wheel -> `input::push_wheel` (P6-706).
//! Written from the PS/2 mouse protocol description (OSDev Wiki "PS/2 Mouse", "Mouse Input"; descriptions only).

use super::keyboard::{DATA, command, wait_read, wait_write};
use crate::arch::x86_64::{apic, idt, inb, outb};
use core::sync::atomic::{AtomicU64, AtomicU8, AtomicUsize, Ordering};

const IRQ: u8 = 12;
static PACKET: [AtomicU8; 4] = [AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0)];
static INDEX: AtomicUsize = AtomicUsize::new(0);
/// 3, or 4 once the mouse said it has a wheel.
static PACKET_LEN: AtomicUsize = AtomicUsize::new(3);
/// The timer tick of the last byte (RO74-4: a packet whose bytes are far apart in time is a broken one).
static LAST_TICK: AtomicU64 = AtomicU64::new(0);
/// RO74-4: bytes of one packet arrive within ~1 ms; after a pause this long the next byte starts a new packet.
const RESYNC_TICKS: u64 = apic::HZ / 10;

/// RO74-4: the wheel byte of a finished 4-byte packet, or `None` if it cannot be one (the packet is then out of step,
/// e.g. after a lost byte, and is dropped whole). ID 3: the byte is the turn, -8..=7 (IntelliMouse); ID 4: the low four
/// bits are the turn (sign-extended), bits 4 / 5 are buttons 4 / 5 and bits 6 / 7 are always 0. + = towards the user.
pub fn ps2_wheel(z: u8, id: u8) -> Option<i8> {
    if id == 4 {
        (z & 0xC0 == 0).then(|| ((z << 4) as i8) >> 4)
    } else {
        let z = z as i8;
        (-8..=7).contains(&z).then_some(z)
    }
}

/// Sends one byte to the mouse and waits for its acknowledgement (0xFA).
fn send(byte: u8) -> bool {
    command(0xD4); // next data byte goes to port 2
    wait_write();
    // SAFETY: data byte for the device on port 2, requested by command 0xD4.
    unsafe { outb(DATA, byte) };
    // SAFETY: the mouse answers on the data port.
    wait_read() && unsafe { inb(DATA) } == 0xFA
}

extern "x86-interrupt" fn handler(_frame: idt::InterruptStackFrame) {
    // SAFETY: IRQ 12 means the controller has a byte from the mouse.
    let byte = unsafe { inb(DATA) };
    let now = apic::ticks();
    let mut i = INDEX.load(Ordering::Relaxed);
    if i > 0 && now.wrapping_sub(LAST_TICK.load(Ordering::Relaxed)) > RESYNC_TICKS {
        i = 0; // RO74-4: the rest of the last packet never came; this byte may start a new one
    }
    LAST_TICK.store(now, Ordering::Relaxed);
    if i == 0 && byte & 0x08 == 0 {
        INDEX.store(0, Ordering::Relaxed);
        apic::eoi(); // not the first byte of a packet: wait for one that is (resynchronise)
        return;
    }
    PACKET[i].store(byte, Ordering::Relaxed);
    if i + 1 < PACKET_LEN.load(Ordering::Relaxed) {
        INDEX.store(i + 1, Ordering::Relaxed);
    } else {
        INDEX.store(0, Ordering::Relaxed);
        let b0 = PACKET[0].load(Ordering::Relaxed);
        // RO74-4: with a wheel, the fourth byte must look like one too, or the packet is out of step and dropped.
        let wheel = if i == 3 { ps2_wheel(PACKET[3].load(Ordering::Relaxed), PACKET_LEN_ID.load(Ordering::Relaxed)) } else { Some(0) };
        if b0 & 0xC0 == 0 && wheel.is_some() {
            // 9-bit two's complement values; PS/2 counts y upwards, the screen downwards.
            let dx = PACKET[1].load(Ordering::Relaxed) as i16 - (((b0 as i16) << 4) & 0x100);
            let dy = PACKET[2].load(Ordering::Relaxed) as i16 - (((b0 as i16) << 3) & 0x100);
            crate::input::push_mouse(crate::input::MouseEvent { dx, dy: -dy, buttons: b0 & 0x07 });
            // PS/2 counts a turn towards the user as +, `push_wheel` the other way round.
            if let Some(z) = wheel {
                crate::input::push_wheel(-(z as i32));
            }
        }
    }
    apic::eoi();
}

/// Enables the PS/2 mouse. Must run after `keyboard::init` (which sets up the controller).
pub fn init() -> bool {
    // The controller's answers would otherwise raise IRQ 1 and be eaten by the keyboard handler.
    let flags = crate::sched::irq_save();
    let ok = setup();
    crate::sched::irq_restore(flags);
    if ok {
        idt::set_handler(apic::IRQ_BASE + IRQ, handler as idt::Handler as u64);
        apic::route_irq(IRQ);
        crate::info!("mouse: PS/2 gata");
    }
    ok
}

/// The device ID the mouse answered after the knock (0 = a plain mouse, 3 / 4 = with a wheel).
static PACKET_LEN_ID: AtomicU8 = AtomicU8::new(0);

/// The IntelliMouse knock: sample rates 200, 100, 80, then "get device ID". A plain mouse keeps answering 0 and 3-byte
/// packets; a wheel mouse answers 3 (or 4) and from now on sends 4 bytes. Any missing answer = a plain mouse.
fn knock_wheel() -> u8 {
    for rate in [200u8, 100, 80] {
        if !(send(0xF3) && send(rate)) {
            return 0;
        }
    }
    if !send(0xF2) || !wait_read() {
        return 0;
    }
    // SAFETY: the byte after the acknowledgement of "get device ID" is the ID.
    let id = unsafe { inb(DATA) };
    // Back to the usual 100 samples a second (the knock left it at 80).
    let _ = send(0xF3) && send(100);
    id
}

fn setup() -> bool {
    command(0xA8); // enable port 2
    if !send(0xF6) {
        crate::info!("mouse: niciun mouse PS/2");
        return false;
    }
    let id = knock_wheel();
    if id == 3 || id == 4 {
        PACKET_LEN_ID.store(id, Ordering::Relaxed);
        PACKET_LEN.store(4, Ordering::Relaxed);
        crate::info!("mouse: PS/2 cu rotita (id {})", id);
    }
    if !send(0xF4) {
        // start sending packets
        crate::info!("mouse: niciun mouse PS/2");
        return false;
    }
    command(0x20);
    if !wait_read() {
        crate::warn!("mouse: controlerul PS/2 nu raspunde");
        return false;
    }
    // SAFETY: response to the "read config" command.
    let config = unsafe { inb(DATA) };
    command(0x60);
    wait_write();
    // SAFETY: configuration byte: IRQ 12 on, port 2 clock on.
    unsafe { outb(DATA, (config | 0b10) & !0b10_0000) };
    true
}
