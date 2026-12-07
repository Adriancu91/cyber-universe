//! P6-TUF-91 step 1 (W2): reading the beacon and probe response frames a passive scan hears (IEEE 802.11-2020 §9.3.3,
//! §9.4.2). Pure parsing, no adapter: everything here is tested in the boot self-test with frames built by the test.
//!
//! What is read: the BSSID, the SSID (or "hidden"), the channel (DS Parameter Set, else HT Operation), the beacon
//! interval and the security (RSN element, the older WPA vendor element, the Privacy bit). A frame whose elements run
//! past its end, or whose RSN element is cut short, is refused as a whole: nothing from a broken frame is shown.

// Used by the scan (step 4, `scanare.rs`); until then only by the self-test of test builds.
#![allow(dead_code)]

use alloc::{format, string::String, vec::Vec};

/// Element IDs used here (§9.4.2.1, table 9-92).
const EID_SSID: u8 = 0;
const EID_DS_PARAMS: u8 = 3;
const EID_RSN: u8 = 48;
const EID_HT_OPERATION: u8 = 61;
const EID_VENDOR: u8 = 221;

/// The Microsoft OUI and type of the WPA (version 1) element, and the IEEE 802.11 OUI of the RSN suites.
const OUI_WPA: [u8; 3] = [0x00, 0x50, 0xF2];
const OUI_IEEE: [u8; 3] = [0x00, 0x0F, 0xAC];

/// MAC header of a management frame (§9.3.3.2): frame control, duration, three addresses, sequence control.
const MGMT_HEADER: usize = 24;
/// Timestamp (8), beacon interval (2), capability information (2): fixed fields before the elements.
const FIXED: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Beacon,
    ProbeResponse,
}

/// The security a network announces, from its elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Open,
    /// Privacy bit without RSN / WPA: WEP (broken, only reported).
    Wep,
    /// The old WPA element only (pre-RSN).
    Wpa,
    Wpa2Personal,
    Wpa2Enterprise,
    Wpa3Personal,
    /// WPA2 (PSK) and WPA3 (SAE) both accepted: transition mode.
    Wpa2Wpa3Personal,
    Wpa3Enterprise,
    /// Opportunistic Wireless Encryption ("Enhanced Open").
    Owe,
    /// RSN with key management we do not name.
    Other,
}

impl Security {
    pub fn text(self) -> &'static str {
        match self {
            Security::Open => "deschisa",
            Security::Wep => "WEP",
            Security::Wpa => "WPA",
            Security::Wpa2Personal => "WPA2",
            Security::Wpa2Enterprise => "WPA2-Enterprise",
            Security::Wpa3Personal => "WPA3",
            Security::Wpa2Wpa3Personal => "WPA2/WPA3",
            Security::Wpa3Enterprise => "WPA3-Enterprise",
            Security::Owe => "OWE",
            Security::Other => "RSN (alt tip)",
        }
    }
}

/// One network heard (a BSS).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bss {
    pub kind: Kind,
    pub bssid: [u8; 6],
    /// None = hidden (empty SSID, or all zero bytes).
    pub ssid: Option<Vec<u8>>,
    /// From the DS Parameter Set, else the HT Operation primary channel; None if the frame has neither.
    pub channel: Option<u8>,
    /// In time units of 1024 µs.
    pub beacon_interval: u16,
    pub security: Security,
}

impl Bss {
    /// The SSID as text (invalid UTF-8 shown with replacement characters), or "(ascunsa)".
    pub fn name(&self) -> String {
        match &self.ssid {
            Some(s) => String::from_utf8_lossy(s).into_owned(),
            None => String::from("(ascunsa)"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Shorter than the header and fixed fields.
    TooShort,
    /// Not a management frame.
    NotManagement,
    /// A management frame other than beacon / probe response.
    OtherSubtype,
    /// An element runs past the end of the frame.
    Truncated,
    /// The SSID element is longer than 32 bytes.
    SsidTooLong,
    /// The RSN (or WPA) element is cut short or has an unknown version.
    BadRsn,
}

impl Error {
    pub fn text(self) -> &'static str {
        match self {
            Error::TooShort => "cadru prea scurt",
            Error::NotManagement => "nu e cadru de management",
            Error::OtherSubtype => "nu e beacon / probe response",
            Error::Truncated => "element trunchiat",
            Error::SsidTooLong => "SSID mai lung de 32 de octeti",
            Error::BadRsn => "element RSN / WPA stricat",
        }
    }
}

/// The suites of an RSN or WPA element: did it list PSK, SAE, 802.1X (with or without SHA-256 / Suite B), OWE.
#[derive(Default)]
struct Akm {
    psk: bool,
    sae: bool,
    eap: bool,
    eap_wpa3: bool,
    owe: bool,
    other: bool,
}

/// Reads a 2-byte count and that many 4-byte suites at `at`; returns the suites and the offset after them.
fn suites(e: &[u8], at: usize) -> Result<(Vec<[u8; 4]>, usize), Error> {
    let n = e.get(at..at + 2).ok_or(Error::BadRsn)?;
    let n = u16::from_le_bytes([n[0], n[1]]) as usize;
    let end = at + 2 + 4 * n;
    let body = e.get(at + 2..end).ok_or(Error::BadRsn)?;
    Ok((body.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect(), end))
}

/// The key management suites of an RSN element body (§9.4.2.24): version, group cipher, pairwise ciphers, AKMs.
/// The fields after the group cipher are optional; a list that starts must be whole.
fn rsn_akm(e: &[u8], oui: [u8; 3]) -> Result<Akm, Error> {
    let version = e.get(0..2).ok_or(Error::BadRsn)?;
    if u16::from_le_bytes([version[0], version[1]]) != 1 {
        return Err(Error::BadRsn);
    }
    let mut akm = Akm::default();
    if e.len() < 6 {
        // Only the version (or a cut group cipher): defaults to PSK-less 802.1X per the standard; treat as other.
        if e.len() != 2 {
            return Err(Error::BadRsn);
        }
        akm.eap = true;
        return Ok(akm);
    }
    if e.len() == 6 {
        akm.eap = true; // no AKM list: the default is 802.1X (§9.4.2.24.1)
        return Ok(akm);
    }
    let (_, after_pairwise) = suites(e, 6)?;
    if after_pairwise == e.len() {
        akm.eap = true;
        return Ok(akm);
    }
    let (list, _) = suites(e, after_pairwise)?;
    for s in list {
        if s[..3] != oui {
            akm.other = true;
            continue;
        }
        match (oui == OUI_IEEE, s[3]) {
            (_, 2) => akm.psk = true,
            (true, 6) => akm.psk = true,       // PSK with SHA-256
            (true, 4) => akm.psk = true,       // FT over PSK
            (_, 1) => akm.eap = true,
            (true, 3) | (true, 5) => akm.eap = true, // FT / SHA-256 802.1X
            (true, 8) | (true, 9) | (true, 24) | (true, 25) => akm.sae = true, // SAE, FT-SAE, SAE-EXT-KEY (+FT)
            (true, 11) | (true, 12) | (true, 13) => akm.eap_wpa3 = true, // Suite B 192-bit, FT-802.1X-SHA384
            (true, 18) => akm.owe = true,
            _ => akm.other = true,
        }
    }
    Ok(akm)
}

fn security_of(rsn: Option<Akm>, wpa: Option<Akm>, privacy: bool) -> Security {
    if let Some(a) = rsn {
        return match () {
            _ if a.sae && a.psk => Security::Wpa2Wpa3Personal,
            _ if a.sae => Security::Wpa3Personal,
            _ if a.psk => Security::Wpa2Personal,
            _ if a.eap_wpa3 => Security::Wpa3Enterprise,
            _ if a.eap => Security::Wpa2Enterprise,
            _ if a.owe => Security::Owe,
            _ => Security::Other,
        };
    }
    if wpa.is_some() {
        return Security::Wpa;
    }
    if privacy { Security::Wep } else { Security::Open }
}

/// Parses a beacon or probe response frame (without FCS).
pub fn parse(frame: &[u8]) -> Result<Bss, Error> {
    if frame.len() < 2 {
        return Err(Error::TooShort);
    }
    let fc = u16::from_le_bytes([frame[0], frame[1]]);
    let (ftype, subtype) = ((fc >> 2) & 3, (fc >> 4) & 0xF);
    if ftype != 0 {
        return Err(Error::NotManagement);
    }
    let kind = match subtype {
        8 => Kind::Beacon,
        5 => Kind::ProbeResponse,
        _ => return Err(Error::OtherSubtype),
    };
    // The Order bit on a management frame of an HT / VHT station adds a 4-byte HT Control field (§9.2.4.1.10).
    let header = if fc & 0x8000 != 0 { MGMT_HEADER + 4 } else { MGMT_HEADER };
    if frame.len() < header + FIXED {
        return Err(Error::TooShort);
    }
    let mut bssid = [0u8; 6];
    bssid.copy_from_slice(&frame[16..22]);
    let fixed = &frame[header..header + FIXED];
    let beacon_interval = u16::from_le_bytes([fixed[8], fixed[9]]);
    let capability = u16::from_le_bytes([fixed[10], fixed[11]]);
    let privacy = capability & 0x0010 != 0;

    let (mut ssid, mut ds, mut ht, mut rsn, mut wpa) = (None, None, None, None, None);
    let mut seen_ssid = false;
    let mut at = header + FIXED;
    while at < frame.len() {
        let hdr = frame.get(at..at + 2).ok_or(Error::Truncated)?;
        let (id, len) = (hdr[0], hdr[1] as usize);
        let body = frame.get(at + 2..at + 2 + len).ok_or(Error::Truncated)?;
        match id {
            EID_SSID if !seen_ssid => {
                seen_ssid = true;
                if len > 32 {
                    return Err(Error::SsidTooLong);
                }
                if body.iter().any(|&b| b != 0) {
                    ssid = Some(body.to_vec());
                }
            }
            EID_DS_PARAMS if len >= 1 && ds.is_none() => ds = Some(body[0]),
            EID_HT_OPERATION if len >= 1 && ht.is_none() => ht = Some(body[0]),
            EID_RSN if rsn.is_none() => rsn = Some(rsn_akm(body, OUI_IEEE)?),
            EID_VENDOR if len >= 4 && body[..3] == OUI_WPA && body[3] == 1 && wpa.is_none() => {
                // The WPA element: OUI + type, then the same layout as RSN with Microsoft suites.
                wpa = Some(rsn_akm(&body[4..], OUI_WPA)?);
            }
            _ => {}
        }
        at += 2 + len;
    }
    Ok(Bss { kind, bssid, ssid, channel: ds.or(ht), beacon_interval, security: security_of(rsn, wpa, privacy) })
}

/// The line for reports outside the machine (the hub): how many networks and on which channels, never names or
/// addresses.
pub fn report_line(found: &[Bss]) -> String {
    let mut channels: Vec<u8> = found.iter().filter_map(|b| b.channel).collect();
    channels.sort_unstable();
    channels.dedup();
    let list: Vec<String> = channels.iter().map(|c| format!("{}", c)).collect();
    format!("{} retele; canale: {}", found.len(), if list.is_empty() { String::from("-") } else { list.join(", ") })
}

/// Builds a beacon for the tests and the simulated adapter: invented networks only.
pub fn build_beacon(bssid: [u8; 6], ssid: &[u8], channel: u8, security: Security) -> Vec<u8> {
    let mut f = Vec::new();
    f.extend_from_slice(&[0x80, 0x00, 0, 0]); // beacon, duration
    f.extend_from_slice(&[0xFF; 6]); // broadcast
    f.extend_from_slice(&bssid);
    f.extend_from_slice(&bssid);
    f.extend_from_slice(&[0, 0]); // sequence
    f.extend_from_slice(&[0; 8]); // timestamp
    f.extend_from_slice(&100u16.to_le_bytes());
    let privacy: u16 = if security == Security::Open { 0 } else { 0x0010 };
    f.extend_from_slice(&(0x0001 | privacy).to_le_bytes()); // ESS
    f.push(EID_SSID);
    f.push(ssid.len() as u8);
    f.extend_from_slice(ssid);
    f.extend_from_slice(&[EID_DS_PARAMS, 1, channel]);
    let akms: &[u8] = match security {
        Security::Wpa2Personal => &[2],
        Security::Wpa3Personal => &[8],
        Security::Wpa2Wpa3Personal => &[2, 8],
        Security::Wpa2Enterprise => &[1],
        Security::Wpa3Enterprise => &[12],
        Security::Owe => &[18],
        _ => &[],
    };
    if !akms.is_empty() {
        let mut e = Vec::new();
        e.extend_from_slice(&1u16.to_le_bytes());
        e.extend_from_slice(&[0x00, 0x0F, 0xAC, 4]); // group: CCMP
        e.extend_from_slice(&1u16.to_le_bytes());
        e.extend_from_slice(&[0x00, 0x0F, 0xAC, 4]);
        e.extend_from_slice(&(akms.len() as u16).to_le_bytes());
        for &a in akms {
            e.extend_from_slice(&[0x00, 0x0F, 0xAC, a]);
        }
        e.extend_from_slice(&[0x00, 0x00]); // RSN capabilities
        f.push(EID_RSN);
        f.push(e.len() as u8);
        f.extend_from_slice(&e);
    }
    if security == Security::Wpa {
        let e = [0x00, 0x50, 0xF2, 1, 1, 0, 0x00, 0x50, 0xF2, 2, 1, 0, 0x00, 0x50, 0xF2, 2, 1, 0, 0x00, 0x50, 0xF2, 2];
        f.push(EID_VENDOR);
        f.push(e.len() as u8);
        f.extend_from_slice(&e);
    }
    f
}

/// Boot self-test (test builds): frames built here, good and broken.
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    let id = [0x02, 0, 0, 0, 0, 1];
    for (sec, ch) in [
        (Security::Open, 1),
        (Security::Wep, 3),
        (Security::Wpa, 6),
        (Security::Wpa2Personal, 11),
        (Security::Wpa3Personal, 36),
        (Security::Wpa2Wpa3Personal, 44),
        (Security::Wpa2Enterprise, 149),
        (Security::Wpa3Enterprise, 1),
        (Security::Owe, 6),
    ] {
        let b = parse(&build_beacon(id, b"proba-1", ch, sec)).unwrap_or_else(|e| panic!("wifi 802.11: {:?}: {}", sec, e.text()));
        assert!(b.security == sec && b.channel == Some(ch) && b.name() == "proba-1" && b.bssid == id, "wifi 802.11: {:?} -> {:?}", sec, b);
        assert!(b.kind == Kind::Beacon && b.beacon_interval == 100, "wifi 802.11: campuri fixe");
    }
    // Hidden networks: empty SSID or all zeros.
    assert!(parse(&build_beacon(id, b"", 6, Security::Open)).is_ok_and(|b| b.ssid.is_none() && b.name() == "(ascunsa)"), "wifi: ascunsa");
    assert!(parse(&build_beacon(id, &[0; 7], 6, Security::Open)).is_ok_and(|b| b.ssid.is_none()), "wifi: ascunsa cu zerouri");
    // Probe response, HT Control present (Order bit), channel only from HT Operation.
    let mut f = build_beacon(id, b"x", 6, Security::Open);
    f[0] = 0x50;
    f[1] = 0x80;
    for _ in 0..4 {
        f.insert(24, 0);
    }
    let ds = f.len() - 3;
    f.truncate(ds);
    f.extend_from_slice(&[EID_HT_OPERATION, 22, 40]);
    f.extend_from_slice(&[0; 21]);
    let b = parse(&f).expect("wifi: probe response cu HT Control");
    assert!(b.kind == Kind::ProbeResponse && b.channel == Some(40) && b.name() == "x", "wifi: HT {:?}", b);
    // Broken frames are refused whole.
    let good = build_beacon(id, b"proba-2", 11, Security::Wpa2Personal);
    assert!(parse(&good[..30]) == Err(Error::TooShort), "wifi: scurt");
    assert!(parse(&good[..good.len() - 1]).is_err(), "wifi: RSN taiat");
    let mut cut = build_beacon(id, b"proba-3", 1, Security::Open);
    cut.extend_from_slice(&[EID_VENDOR, 10, 1, 2]);
    assert!(parse(&cut) == Err(Error::Truncated), "wifi: element trunchiat");
    let mut lone = build_beacon(id, b"proba-3", 1, Security::Open);
    lone.push(EID_VENDOR);
    assert!(parse(&lone) == Err(Error::Truncated), "wifi: un octet in plus");
    let mut long = build_beacon(id, &[b'a'; 33], 1, Security::Open);
    long[37] = 33;
    assert!(parse(&long) == Err(Error::SsidTooLong), "wifi: SSID lung");
    let mut rsn_ver = good.clone();
    let p = rsn_ver.iter().rposition(|&b| b == EID_RSN).unwrap();
    rsn_ver[p + 2] = 2;
    assert!(parse(&rsn_ver) == Err(Error::BadRsn), "wifi: versiune RSN");
    let mut data = good.clone();
    data[0] = 0x08;
    assert!(parse(&data) == Err(Error::NotManagement), "wifi: cadru de date");
    let mut auth = good.clone();
    auth[0] = 0xB0;
    assert!(parse(&auth) == Err(Error::OtherSubtype), "wifi: autentificare");
    // The hub line never carries names or addresses.
    let found = [parse(&good).unwrap(), parse(&build_beacon(id, b"proba-4", 1, Security::Open)).unwrap(), parse(&build_beacon(id, b"proba-5", 11, Security::Open)).unwrap()];
    let line = report_line(&found);
    assert!(line == "3 retele; canale: 1, 11" && !line.contains("proba"), "wifi: rand raport {}", line);
    crate::info!("test: wifi 802.11 OK (beacon, probe response, 9 feluri de securitate, ascunse, 7 cadre stricate refuzate)");
}
