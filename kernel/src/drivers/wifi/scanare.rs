//! P6-TUF-91 step 4 (W2): after ALIVE, the steps the unified firmware needs before a scan, then a **passive** scan of
//! the 2.4 and 5 GHz channels (the adapter only listens: `FORCE_PASSIVE`, no probe request goes out).
//!
//! 1. `INIT_EXTENDED_CFG` (system group 2, id 3) with `IWL_INIT_NVM`, then `NVM_ACCESS_COMPLETE` (group 0xC, id 0), then
//!    the firmware's `INIT_COMPLETE` notification (as `iwl_run_unified_mvm_ucode` does);
//! 2. `TX_ANT_CONFIGURATION` (the antenna mask) and the reduced `SCAN_CFG` (chains);
//! 3. `SCAN_REQ_UMAC` in the layout of versions 14–17 (1940 bytes; the version the firmware lists must be one of these):
//!    general parameters (flags `PASS_ALL` | `NTFY_ITER_COMPLETE` | `FORCE_PASSIVE`, passive dwell 110 TU), the channel
//!    list (number, band in bit 30 of the flags, one iteration), one schedule of one iteration, no probe data;
//! 4. the frames heard arrive as `RX_MPDU` packets (a 48-byte descriptor, then the 802.11 frame, 2 bytes later if the
//!    PAD flag is set); beacons and probe responses go through `ieee80211::parse`; `SCAN_COMPLETE_UMAC` (status 1 =
//!    completed) ends it.
//!
//! Sources: iwlwifi `fw/api/scan.h`, `fw/api/rx.h`, `fw/api/alive.h`, `nvm-reg.h`, `mvm/fw.c`, `mvm/scan.c`, read as a
//! specification. To check on the adapter: the per-channel band field, the RSSI from the chain energies, the antenna
//! command's layout (one 32-bit mask).

// Used by `wifi scaneaza` on the real adapter (step 5); until then by the simulated adapter of the test builds.
#![allow(dead_code)]

use super::comenzi::*;
use super::fw::Firmware;
use super::ieee80211::{self, Bss};
use super::pornire::Adapter;
use super::regs::Bus;
use alloc::{format, string::String, vec::Vec};

/// The channels scanned: 2.4 GHz 1–13, 5 GHz UNII-1 to UNII-3 (passive listening is allowed on all of them).
pub const CHANNELS_2G: [u8; 13] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
pub const CHANNELS_5G: [u8; 25] = [36, 40, 44, 48, 52, 56, 60, 64, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144, 149, 153, 157, 161, 165];

/// SCAN_REQ_UMAC v14–v17 layout (offsets in the command payload).
pub const SCAN_REQ_SIZE: usize = 1940;
pub const SCAN_UID: usize = 0;
pub const SCAN_GENERAL: usize = 8;
pub const GEN_FLAGS: usize = 0;
pub const GEN_PASSIVE_DWELL: usize = 32;
pub const SCAN_CHANNELS: usize = 44;
pub const CH_COUNT: usize = 1;
pub const CH_CFG: usize = 4;
pub const CH_CFG_SIZE: usize = 8;
pub const CH_MAX: usize = 67;
pub const SCAN_PERIODIC: usize = 584;
/// General flags (v2): PASS_ALL, NTFY_ITER_COMPLETE, FORCE_PASSIVE.
pub const FLAG_PASS_ALL: u16 = 1 << 1;
pub const FLAG_NTFY_ITER: u16 = 1 << 2;
pub const FLAG_FORCE_PASSIVE: u16 = 1 << 11;
pub const CHAN_BAND_POS: u32 = 30;
pub const PASSIVE_DWELL_TU: u8 = 110;
pub const SCAN_COMPLETED: u8 = 1;

/// RX_MPDU descriptor (22000 family, v1): 48 bytes before the frame.
pub const MPDU_DESC: usize = 48;
pub const MPDU_LEN: usize = 0;
pub const MPDU_FLAGS2: usize = 3;
pub const MPDU_FLAG2_PAD: u8 = 0x20;
pub const MPDU_ENERGY_A: usize = 32;
pub const MPDU_ENERGY_B: usize = 33;
pub const MPDU_CHANNEL: usize = 34;

/// Versions of SCAN_REQ_UMAC that share the layout above.
pub const SCAN_VERSIONS: core::ops::RangeInclusive<u8> = 14..=17;

/// One network heard, with its signal.
#[derive(Clone, Debug)]
pub struct Heard {
    pub bss: Bss,
    /// dBm (minus the stronger chain's energy), if the descriptor gave one.
    pub rssi: Option<i32>,
}

/// The scan request for all channels (passive).
pub fn scan_request(uid: u32) -> Vec<u8> {
    let mut r = alloc::vec![0u8; SCAN_REQ_SIZE];
    r[SCAN_UID..SCAN_UID + 4].copy_from_slice(&uid.to_le_bytes());
    let g = SCAN_GENERAL;
    r[g + GEN_FLAGS..g + GEN_FLAGS + 2].copy_from_slice(&(FLAG_PASS_ALL | FLAG_NTFY_ITER | FLAG_FORCE_PASSIVE).to_le_bytes());
    r[g + GEN_PASSIVE_DWELL] = PASSIVE_DWELL_TU;
    r[g + GEN_PASSIVE_DWELL + 1] = PASSIVE_DWELL_TU;
    let list: Vec<(u8, u32)> = CHANNELS_2G.iter().map(|&c| (c, 0)).chain(CHANNELS_5G.iter().map(|&c| (c, 1))).collect();
    r[SCAN_CHANNELS + CH_COUNT] = list.len() as u8;
    for (i, &(ch, band)) in list.iter().enumerate() {
        let at = SCAN_CHANNELS + CH_CFG + i * CH_CFG_SIZE;
        r[at..at + 4].copy_from_slice(&(band << CHAN_BAND_POS).to_le_bytes());
        r[at + 4] = ch;
        r[at + 5] = band as u8;
        r[at + 6] = 1; // one iteration
        r[at + 7] = 0;
    }
    // One schedule: one iteration, no interval.
    r[SCAN_PERIODIC + 2] = 1;
    r
}

/// The 802.11 frame and signal inside an RX_MPDU packet.
pub fn mpdu_frame(d: &[u8]) -> Option<(&[u8], Option<i32>, u8)> {
    if d.len() < MPDU_DESC {
        return None;
    }
    let len = u16::from_le_bytes([d[MPDU_LEN], d[MPDU_LEN + 1]]) as usize;
    let start = MPDU_DESC + if d[MPDU_FLAGS2] & MPDU_FLAG2_PAD != 0 { 2 } else { 0 };
    let frame = d.get(start..start + len)?;
    // The chain energies are positive numbers of -dBm; 0 = chain not used.
    let energy = [d[MPDU_ENERGY_A], d[MPDU_ENERGY_B]].into_iter().filter(|&e| e != 0).min();
    Some((frame, energy.map(|e| -(e as i32)), d[MPDU_CHANNEL]))
}

/// Steps 1–4 on a started adapter. `log` gets one line per step; returns the networks heard (one per BSSID).
pub fn scan(bus: &mut dyn Bus, a: &mut Adapter, fw: &Firmware, log: &mut Vec<String>) -> Result<Vec<Heard>, String> {
    let version = fw.cmd_version(1, SCAN_REQ_UMAC.1).ok_or_else(|| String::from("firmware-ul nu spune versiunea comenzii de scanare"))?;
    if !SCAN_VERSIONS.contains(&version) {
        return Err(format!("comanda de scanare are versiunea {} (driverul stie 14-17)", version));
    }
    let mut c = Commands::new();
    let e = |e: Error| e.text();
    c.call(bus, a, INIT_EXTENDED_CFG, 0, &0x2u32.to_le_bytes(), "INIT_EXTENDED_CFG").map_err(e)?;
    c.call(bus, a, NVM_ACCESS_COMPLETE, 0, &[0; 4], "NVM_ACCESS_COMPLETE").map_err(e)?;
    c.wait(bus, a, 1000, |p| is(p, INIT_COMPLETE_NOTIF) && p.sequence & SEQ_UNSOLICITED != 0)
        .ok_or_else(|| Error::Missing("INIT_COMPLETE").text())?;
    log.push(String::from("firmware initializat (INIT_COMPLETE)"));
    c.call(bus, a, TX_ANT_CONFIGURATION, 0, &3u32.to_le_bytes(), "TX_ANT_CONFIGURATION").map_err(e)?;
    let mut cfg = [0u8; 12];
    cfg[4..8].copy_from_slice(&3u32.to_le_bytes());
    cfg[8..12].copy_from_slice(&3u32.to_le_bytes());
    let cfg_version = fw.cmd_version(1, SCAN_CFG.1).unwrap_or(0);
    c.call(bus, a, SCAN_CFG, cfg_version, &cfg, "SCAN_CFG").map_err(e)?;
    let req = scan_request(1);
    c.call(bus, a, SCAN_REQ_UMAC, version, &req, "SCAN_REQ_UMAC").map_err(e)?;
    log.push(format!(
        "scanare pasiva pornita (SCAN_REQ_UMAC v{}): {} canale 2,4 GHz + {} canale 5 GHz, {} TU pe canal, nimic emis",
        version,
        CHANNELS_2G.len(),
        CHANNELS_5G.len(),
        PASSIVE_DWELL_TU
    ));
    // A passive scan: 38 channels of ~110 ms, plus margin.
    let mut heard: Vec<Heard> = Vec::new();
    let mut broken = 0;
    let done = loop {
        let p = c.wait(bus, a, 10_000, |p| is(p, RX_MPDU) || is(p, SCAN_COMPLETE_UMAC) || is(p, SCAN_ITERATION_COMPLETE_UMAC));
        let Some(p) = p else { break None };
        if is(&p, SCAN_COMPLETE_UMAC) {
            break Some(p);
        }
        if !is(&p, RX_MPDU) {
            continue;
        }
        let Some((frame, rssi, _)) = mpdu_frame(&p.data) else {
            broken += 1;
            continue;
        };
        match ieee80211::parse(frame) {
            Ok(bss) => match heard.iter_mut().find(|h| h.bss.bssid == bss.bssid) {
                Some(h) => {
                    if rssi > h.rssi {
                        h.rssi = rssi;
                    }
                }
                None => heard.push(Heard { bss, rssi }),
            },
            Err(ieee80211::Error::OtherSubtype) | Err(ieee80211::Error::NotManagement) => {}
            Err(_) => broken += 1,
        }
    };
    let Some(done) = done else {
        // Asks the firmware to stop the scan before the adapter is reset.
        let mut abort = [0u8; 8];
        abort[0..4].copy_from_slice(&1u32.to_le_bytes());
        let _ = c.send(bus, a, SCAN_ABORT_UMAC, 0, &abort);
        return Err(String::from("scanarea nu s-a terminat in 10 s"));
    };
    let status = done.data.get(6).copied().unwrap_or(0);
    log.push(format!(
        "scanare gata (stare {}{}), {} retele, {} cadre stricate ignorate",
        status,
        if status == SCAN_COMPLETED { ", terminata" } else { ", oprita" },
        heard.len(),
        broken
    ));
    if status != SCAN_COMPLETED {
        return Err(format!("scanarea s-a oprit cu starea {}", status));
    }
    heard.sort_by_key(|h| core::cmp::Reverse(h.rssi.unwrap_or(-200)));
    Ok(heard)
}

/// The screen lines for the networks (names are shown only on this machine's screen, never in reports).
pub fn lines(heard: &[Heard]) -> Vec<String> {
    heard
        .iter()
        .map(|h| {
            format!(
                "{:<32} canal {:>3}  {}  {}",
                h.bss.name(),
                h.bss.channel.map_or(String::from("?"), |c| format!("{}", c)),
                h.rssi.map_or(String::from("? dBm"), |r| format!("{} dBm", r)),
                h.bss.security.text()
            )
        })
        .collect()
}

/// Boot self-test (test builds): the request's layout and the RX_MPDU reading.
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    let r = scan_request(7);
    assert!(r.len() == SCAN_REQ_SIZE && r[0] == 7, "wifi scan: marime / uid");
    let flags = u16::from_le_bytes([r[SCAN_GENERAL], r[SCAN_GENERAL + 1]]);
    assert!(flags & FLAG_FORCE_PASSIVE != 0 && r[SCAN_GENERAL + GEN_PASSIVE_DWELL] == 110, "wifi scan: pasiva");
    assert!(r[SCAN_CHANNELS + CH_COUNT] == 38 && r[SCAN_CHANNELS + CH_CFG + 4] == 1, "wifi scan: canale");
    let last = SCAN_CHANNELS + CH_CFG + 37 * CH_CFG_SIZE;
    assert!(r[last + 4] == 165 && r[last + 3] == 0x40 && r[last + 5] == 1, "wifi scan: ultimul canal 165 pe 5 GHz");
    assert!(SCAN_CHANNELS + CH_CFG + CH_MAX * CH_CFG_SIZE == SCAN_PERIODIC, "wifi scan: lista de canale are 67 de locuri");
    let beacon = ieee80211::build_beacon([2, 0, 0, 0, 0, 9], b"x", 6, ieee80211::Security::Open);
    let mut d = alloc::vec![0u8; MPDU_DESC + 2];
    d[0..2].copy_from_slice(&(beacon.len() as u16).to_le_bytes());
    d[MPDU_FLAGS2] = MPDU_FLAG2_PAD;
    d[MPDU_ENERGY_A] = 60;
    d[MPDU_ENERGY_B] = 48;
    d[MPDU_CHANNEL] = 6;
    d.extend_from_slice(&beacon);
    let (frame, rssi, ch) = mpdu_frame(&d).expect("wifi scan: RX_MPDU");
    assert!(frame == &beacon[..] && rssi == Some(-48) && ch == 6, "wifi scan: cadrul / semnalul");
    assert!(mpdu_frame(&d[..MPDU_DESC + 10]).is_none(), "wifi scan: RX_MPDU taiat");
    crate::info!("test: wifi scanare OK (cererea pasiva: 38 de canale, 1940 de octeti; RX_MPDU)");
}
