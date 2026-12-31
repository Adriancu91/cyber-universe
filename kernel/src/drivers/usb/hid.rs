//! USB keyboards and mice through the HID "boot protocol". Keyboards: 8-byte reports (modifiers, reserved,
//! up to six keys), key presses go into the same queue as the PS/2 keyboard. Mice: 3-byte reports
//! (buttons, dx, dy), into the same queue as the PS/2 mouse; a fourth byte, if it looks like one, is the wheel (P6-706, RO74-4). Written from the USB HID 1.11
//! specification (appendix B, boot protocol; SET_CONFIGURATION, SET_PROTOCOL) and the HID Usage Tables
//! (keyboard page).

use super::xhci::{Ring, UsbDevice, Xhci};
use crate::drivers::keyboard::{self, Key, push_key};
use crate::mem::{frame, map::phys_to_virt};

static FIRST_KEY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// Reports received from USB mice since start-up (the tests check that mouse events really came over USB).
pub static MOUSE_REPORTS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

pub struct Keyboard {
    /// A mouse instead of a keyboard (same protocol family, different reports).
    mouse: bool,
    slot: u8,
    dci: u8,
    ring: Ring,
    buffer: u64,
    previous: [u8; 8],
    /// RO74-4: the mouse's fourth byte, checked before it counts as the wheel.
    wheel: WheelFilter,
}

/// RO74-4: in the boot protocol only the first three bytes of a mouse report are defined; many mice put the wheel in the
/// fourth, some put something else there. A turn is taken only if it is small (|n| <= 8 per report: a fast flick gives
/// 1-3 at 125 reports a second) and the wheel is switched off once the same non-zero value came in `SAME_MAX` reports in
/// a row (a byte that never goes back to 0 is not a wheel); a 0 in that byte switches it on again.
/// RO76-1 (hub e25-revizie-os T76): only reports that also move the mouse count towards `SAME_MAX`. A real wheel turned
/// with the mouse at rest sends one report per notch with the same value (+1, +1, ...) and no 0 between them; counted,
/// a long steady scroll switched the wheel off after 64 notches. A byte that is not a wheel stays the same while the
/// mouse moves too, so it is still switched off.
#[derive(Clone, Copy, Default)]
pub struct WheelFilter {
    last: i8,
    same: u16,
    off: bool,
}

impl WheelFilter {
    pub const SAME_MAX: u16 = 64;

    /// The turn this report's fourth byte stands for (0 = none or not believed); `moved` = the report's dx or dy is not 0.
    pub fn take(&mut self, byte: u8, moved: bool) -> i32 {
        let n = byte as i8;
        if n == 0 {
            self.off = false;
            self.same = 0;
        } else if !moved {
            // RO76-1: a turn with the mouse at rest neither counts nor breaks the run.
            return if self.off || !(-8..=8).contains(&n) { 0 } else { n as i32 };
        } else if n == self.last {
            self.same = self.same.saturating_add(1);
        } else {
            self.same = 1;
        }
        self.last = n;
        if !self.off && self.same >= Self::SAME_MAX {
            self.off = true;
            crate::warn!("usb: rotita mouse-ului oprita (al 4-lea octet = {} in {} rapoarte la rand: nu e rotita)", n, Self::SAME_MAX);
        }
        if self.off || !(-8..=8).contains(&n) { 0 } else { n as i32 }
    }

    /// Whether the wheel of this mouse is switched off now (for the self-test).
    #[cfg(feature = "test-mouse")]
    pub fn off(&self) -> bool {
        self.off
    }
}

/// Keyboard page usages 0x04.. -> characters (US layout), without and with Shift.
const PLAIN: &[u8; 53] = b"abcdefghijklmnopqrstuvwxyz1234567890\n\x1b\x08\t -=[]\\\0;'`,./";
const SHIFTED: &[u8; 53] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ!@#$%^&*()\n\x1b\x08\t _+{}|\0:\"~<>?";

/// HID usages of the keys the Romanian layout changes -> their set-1 scan codes.
#[rustfmt::skip]
const USAGE_TO_SCANCODE: [(u8, u8); 18] = [
    (0x2D, 0x0C), (0x2E, 0x0D), (0x08, 0x12), (0x13, 0x19), (0x2F, 0x1A), (0x30, 0x1B), (0x16, 0x1F), (0x07, 0x20),
    (0x0F, 0x26), (0x33, 0x27), (0x34, 0x28), (0x35, 0x29), (0x31, 0x2B), (0x06, 0x2E), (0x36, 0x33), (0x37, 0x34),
    (0x38, 0x35), (0x64, 0x56),
];

fn key_for(usage: u8, shift: bool, ctrl: bool, altgr: bool) -> Option<Key> {
    if keyboard::layout() == keyboard::Layout::Ro && !ctrl {
        if let Some(&(_, code)) = USAGE_TO_SCANCODE.iter().find(|(u, _)| *u == usage) {
            return keyboard::romanian(code, shift, altgr, false)?;
        }
    }
    if usage == 0x64 {
        return Some(Key::Char(if shift { '|' } else { '\\' }));
    }
    match usage {
        0x50 => return Some(Key::Left),
        0x4F => return Some(Key::Right),
        0x52 => return Some(Key::Up),
        0x51 => return Some(Key::Down),
        0x4A => return Some(Key::Home),
        0x4D => return Some(Key::End),
        0x4C => return Some(Key::Delete),
        0x3A => return Some(Key::F1),
        _ => {}
    }
    let i = usage.checked_sub(4)? as usize;
    if ctrl && i < 26 {
        return Some(Key::Ctrl(PLAIN[i] as char));
    }
    let c = *if shift { SHIFTED } else { PLAIN }.get(i)?;
    match c {
        0 => None,
        b'\n' => Some(Key::Enter),
        0x08 => Some(Key::Backspace),
        b'\t' => Some(Key::Tab),
        0x1B => Some(Key::Escape),
        c => Some(Key::Char(c as char)),
    }
}

impl Keyboard {
    /// Configures every HID boot interface of `dev` (a keyboard, a mouse, or both on one wireless receiver; P6-80) and
    /// starts listening for their reports: SET_CONFIGURATION once, SET_PROTOCOL(boot) on each interface, one Configure
    /// Endpoint with all their interrupt endpoints.
    pub fn start_all(x: &mut Xhci, dev: &UsbDevice) -> Option<alloc::vec::Vec<Keyboard>> {
        let hids: alloc::vec::Vec<_> = dev.hid.iter().flatten().copied().collect();
        if hids.is_empty() {
            return None;
        }
        x.control_out(dev.slot, [0x00, 9, dev.config, 0, 0, 0, 0, 0]).ok()?; // SET_CONFIGURATION
        for &(num, _, _) in &hids {
            x.control_out(dev.slot, [0x21, 0x0B, 0, 0, num, 0, 0, 0]).ok()?; // SET_PROTOCOL(boot)
        }
        let eps: alloc::vec::Vec<_> = hids.iter().map(|h| h.2).collect();
        let rings = x.configure_endpoints(dev, &eps)?;
        let mut out = alloc::vec::Vec::new();
        for ((_, protocol, _), (dci, ring)) in hids.into_iter().zip(rings) {
            let buffer = frame::alloc_frame()?;
            let mut k = Keyboard { mouse: protocol == 2, slot: dev.slot, dci, ring, buffer, previous: [0; 8], wheel: WheelFilter::default() };
            x.queue(k.slot, k.dci, &mut k.ring, k.buffer, 8);
            out.push(k);
        }
        Some(out)
    }

    /// The device slot this driver listens to (to stop it when the device is unplugged).
    pub fn slot(&self) -> u8 {
        self.slot
    }

    /// A mouse (otherwise a keyboard).
    pub fn is_mouse(&self) -> bool {
        self.mouse
    }

    /// Frees the transfer ring and the report buffer after the device was unplugged (its slot is already disabled).
    pub fn release(self) {
        frame::free_frame(self.ring.base);
        frame::free_frame(self.buffer);
    }

    /// Handles every finished report: new keys go to the keyboard queue; the next report is queued.
    pub fn poll(&mut self, x: &mut Xhci) {
        while let Some(t) = x.take_transfer(self.slot, self.dci) {
            // The transfer's last field is what was left of the 8 bytes asked for (a short report).
            self.on_report(x, 8usize.saturating_sub(t.3 as usize));
        }
    }

    fn on_report(&mut self, x: &mut Xhci, got: usize) {
        // SAFETY: the report buffer frame belongs to this driver; the controller finished writing it.
        let report: [u8; 8] = unsafe { *(phys_to_virt(self.buffer) as *const [u8; 8]) };
        if self.mouse {
            MOUSE_REPORTS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let e = crate::input::MouseEvent { dx: report[1] as i8 as i16, dy: report[2] as i8 as i16, buttons: report[0] & 7 };
            crate::input::push_mouse(e);
            // P6-706: many mice send a fourth byte even in the boot protocol, the wheel (+ = away from the user, HID
            // Usage Tables "Wheel"); a 3-byte report has none (the byte left in the buffer is an older one).
            if got >= 4 {
                crate::input::push_wheel(self.wheel.take(report[3], e.dx != 0 || e.dy != 0));
            }
            x.queue(self.slot, self.dci, &mut self.ring, self.buffer, 8);
            return;
        }
        let shift = report[0] & 0x22 != 0; // left or right Shift
        let ctrl = report[0] & 0x11 != 0; // left or right Ctrl
        let altgr = report[0] & 0x40 != 0; // right Alt
        for &usage in &report[2..8] {
            if usage >= 4 && !self.previous[2..8].contains(&usage) {
                if let Some(key) = key_for(usage, shift, ctrl, altgr) {
                    if !FIRST_KEY.swap(true, core::sync::atomic::Ordering::Relaxed) {
                        crate::info!("usb: prima tasta de la tastatura USB");
                    }
                    push_key(key);
                }
            }
        }
        self.previous = report;
        x.queue(self.slot, self.dci, &mut self.ring, self.buffer, 8);
    }
}
