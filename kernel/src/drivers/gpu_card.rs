//! P6-583 (C-206 p. 5, Adrian 22 Dec 12:09-12:13; Cyber-GPU's hand-over `2c9524d`): what the Claude bridge may say about the
//! video card, from memory only.
//!
//! Every reading of the dashboard (RUSD) that a running job already makes on the real card (`EarlyDashboard::read` /
//! `read_at` with [`EarlyDashboard::bridge`](super::gpu_golden::EarlyDashboard) set) leaves a copy here ([`note`]); while such
//! a dashboard lives, [`POLLING`] is on. The bridge's `placa` tool turns the copy into text with Cyber-GPU's
//! `gsp::card_view` (`classify` + `bridge_text`): LUCREAZA (a MASURAT value of at most 10 s), TABLOU MUT, ODIHNA (no job: the
//! temperature of now cannot be seen) or LIPSESTE. Nothing here sends a command, reads a register or even reads the RUSD page:
//! the copy is made at the readings that exist anyway. The simulated dashboards (SIMULARE) never write here.

use crate::sched::Mutex;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, Ordering};
use nvidia_ga104::gsp::card_view::{self, CardFacts, CardSnapshot};
use nvidia_ga104::gsp::rusd::Dashboard;
use nvidia_ga104::gsp::rusd_watch::ThermalLimits;

/// The last reading of the real card's dashboard.
static LAST: Mutex<Option<CardSnapshot>> = Mutex::new(None);
/// A real dashboard is polled right now (an `EarlyDashboard` with `bridge` set and `start.polling()` lives).
pub static POLLING: AtomicBool = AtomicBool::new(false);

/// Milliseconds since boot: the same clock for the copy and for the bridge's question.
fn now_ms() -> u64 {
    crate::time::since_boot_us().unwrap_or(0) / 1000
}

/// One reading of the real dashboard: its values, how old the value was when read (`None` = unknown), whether the
/// thermal watch said stop.
pub fn note(dash: Dashboard, value_age_ms: Option<u64>, watch_stopped: bool) {
    *LAST.lock() = Some(CardSnapshot { dash, read_at_ms: now_ms(), value_age_ms, watch_stopped });
}

/// An NVIDIA display controller was found on PCI (configuration space only, as at boot).
fn present() -> bool {
    super::gpu::display_devices().iter().any(|d| d.vendor == super::gpu::NVIDIA)
}

/// The text of `placa` for the card (one or more lines, ASCII), from `facts` and the copy, at `now_ms`.
pub fn text_for(facts: CardFacts, last: Option<&CardSnapshot>, now_ms: u64) -> String {
    let limits = ThermalLimits::PROPOSED;
    card_view::bridge_text(&card_view::classify(facts, last, now_ms, &limits), &limits)
}

/// The text of `placa` for the card, now.
pub fn bridge_text() -> String {
    let facts = CardFacts { present: present(), polling: POLLING.load(Ordering::Acquire) };
    let last = *LAST.lock();
    text_for(facts, last.as_ref(), now_ms())
}

/// QEMU (`test-punte`): the four states from made-up copies, through the same functions as the bridge; the real copy is
/// left as it was. Returns the texts (LIPSESTE, ODIHNA without a reading, ODIHNA with one, LUCREAZA, TABLOU MUT).
#[cfg(feature = "test-punte")]
pub fn self_test_texts() -> [String; 5] {
    let mut dash = Dashboard::default();
    dash.temp_x256 = Some(64 << 8);
    let snap = CardSnapshot { dash, read_at_ms: 100_000, value_age_ms: Some(1_000), watch_stopped: false };
    let off = CardFacts { present: true, polling: false };
    let on = CardFacts { present: true, polling: true };
    [
        text_for(CardFacts { present: false, polling: false }, None, 0),
        text_for(off, None, 200_000),
        text_for(off, Some(&snap), 400_000),
        text_for(on, Some(&snap), 103_000),
        text_for(on, Some(&snap), 120_000),
    ]
}
