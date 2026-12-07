//! P6-TUF-91 step 2 (W1): reading an Intel Wi-Fi firmware file (`.ucode`, the "TLV" format) before it goes to the
//! adapter. The file is only read as a container — header, list of typed records, the memory sections to load — its
//! contents (the firmware code) are never looked at. Every length is checked: no record may run past the file.
//!
//! The file is accepted only if its SHA-256 matches the line Adrian wrote in `/usb/firmware/SUME.txt` when he
//! downloaded it (the `sha256sum` format), and only for the firmware API version the driver is written for.
//!
//! Layout facts (offsets, record numbers, separator values) come from iwlwifi `fw/file.h` and `fw/img.h`
//! (GPL-2.0 OR BSD-3-Clause), read as a specification; the code is ours. The tests use an invented image built by
//! `build_test_image` (same container, sections of bytes we choose), never Intel firmware.

// Used by the adapter start (step 3); until then only by the self-test of test builds.
#![allow(dead_code)]

use alloc::{format, string::String, vec::Vec};

/// "IWL\n" read as a little-endian word.
const MAGIC: u32 = 0x0A4C_5749;
/// zero (4), magic (4), human readable version (64), ver (4), build (4), ignore (8).
const HEADER: usize = 88;

/// Record types (iwlwifi `enum iwl_ucode_tlv_type`) the driver uses.
const TLV_SEC_RT: u32 = 19;
const TLV_SEC_INIT: u32 = 20;
const TLV_SECURE_SEC_RT: u32 = 24;
const TLV_SECURE_SEC_INIT: u32 = 25;
const TLV_NUM_OF_CPU: u32 = 27;
const TLV_API_CHANGES_SET: u32 = 29;
const TLV_ENABLED_CAPABILITIES: u32 = 30;
const TLV_N_SCAN_CHANNELS: u32 = 31;
const TLV_PAGING: u32 = 32;
const TLV_FW_VERSION: u32 = 36;
/// The versions of the commands this firmware speaks: entries of (cmd, group, cmd version, notification version).
/// (Record number to check on the real file.)
const TLV_CMD_VERSIONS: u32 = 48;

/// Offsets that mark, inside the section list, the end of the first CPU's sections and the paging sections.
const CPU1_CPU2_SEPARATOR: u32 = 0xFFFF_CCCC;
const PAGING_SEPARATOR: u32 = 0xAAAA_BBBB;

/// The firmware API major version this driver speaks (the `-77` of the file name); the scan command and the steps
/// after ALIVE change between versions.
pub const API_VERSION: u32 = 77;
/// More sections than this means a file we do not understand.
const MAX_SECTIONS: usize = 64;

/// One piece of memory to load: where in the adapter, which bytes of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub address: u32,
    /// Offset and length of the data inside the file.
    pub offset: usize,
    pub len: usize,
}

/// The sections of one image (runtime or init): first CPU, second CPU, paging.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub cpu1: Vec<Section>,
    pub cpu2: Vec<Section>,
    pub paging: Vec<Section>,
    /// Whether the sections came from the "secure" records (the ones the adapter checks itself).
    pub secure: bool,
}

impl Image {
    pub fn bytes(&self) -> usize {
        self.cpu1.iter().chain(&self.cpu2).chain(&self.paging).map(|s| s.len).sum()
    }

    pub fn count(&self) -> usize {
        self.cpu1.len() + self.cpu2.len() + self.paging.len()
    }
}

/// What the driver needs from a firmware file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Firmware {
    /// The header's text (e.g. the version as Intel writes it).
    pub name: String,
    /// (major, minor, local) from the FW_VERSION record, else from the header's `ver` word.
    pub version: (u32, u32, u32),
    pub build: u32,
    pub runtime: Image,
    pub init: Image,
    pub cpus: u32,
    pub scan_channels: Option<u32>,
    pub paging_size: Option<u32>,
    /// API flags and capability bits, 32 per index: (index, bits).
    pub api: Vec<(u32, u32)>,
    pub capabilities: Vec<(u32, u32)>,
    /// (group, command, version) for every command the firmware lists.
    pub cmd_versions: Vec<(u8, u8, u8)>,
}

impl Firmware {
    /// The version of command `cmd` in `group` (legacy commands are listed under group 0 or the "long" group 1).
    pub fn cmd_version(&self, group: u8, cmd: u8) -> Option<u8> {
        self.cmd_versions.iter().find(|&&(g, c, _)| c == cmd && (g == group || (group <= 1 && g <= 1))).map(|&(_, _, v)| v)
    }

    pub fn has_capability(&self, bit: u32) -> bool {
        self.capabilities.iter().any(|&(i, b)| i == bit / 32 && b & (1 << (bit % 32)) != 0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    TooShort,
    BadMagic,
    /// A record runs past the end of the file (record type, its offset).
    Truncated(u32, usize),
    /// A section record shorter than its 4-byte address.
    BadSection(u32),
    TooManySections,
    NoRuntime,
    /// The file is for another API version than the driver's.
    WrongVersion(u32),
    /// SHA-256 not in SUME.txt, or different.
    NoChecksum,
    BadChecksum,
}

impl Error {
    pub fn text(&self) -> String {
        match self {
            Error::TooShort => String::from("fisier prea scurt"),
            Error::BadMagic => String::from("nu e firmware Intel Wi-Fi (antet gresit)"),
            Error::Truncated(t, at) => format!("inregistrarea {} de la {} iese din fisier", t, at),
            Error::BadSection(t) => format!("sectiune {} fara adresa", t),
            Error::TooManySections => format!("mai mult de {} de sectiuni", MAX_SECTIONS),
            Error::NoRuntime => String::from("nicio sectiune de rulare"),
            Error::WrongVersion(v) => format!("firmware nepotrivit, versiunea {} (driverul e scris pentru {})", v, API_VERSION),
            Error::NoChecksum => String::from("suma SHA-256 lipseste din /usb/firmware/SUME.txt"),
            Error::BadChecksum => String::from("suma SHA-256 nu se potriveste cu /usb/firmware/SUME.txt"),
        }
    }
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Adds a section record to the image, following the separators (which switch to the next CPU / to paging).
fn add_section(img: &mut Image, part: &mut u8, ty: u32, file: &[u8], at: usize, len: usize) -> Result<(), Error> {
    if len < 4 {
        return Err(Error::BadSection(ty));
    }
    let address = le32(file, at);
    match address {
        CPU1_CPU2_SEPARATOR => *part = 1,
        PAGING_SEPARATOR => *part = 2,
        _ => {
            let s = Section { address, offset: at + 4, len: len - 4 };
            match *part {
                0 => img.cpu1.push(s),
                1 => img.cpu2.push(s),
                _ => img.paging.push(s),
            }
        }
    }
    if img.count() > MAX_SECTIONS {
        return Err(Error::TooManySections);
    }
    Ok(())
}

/// Reads the container. Does not check the version or the checksum (see `check`).
pub fn parse(file: &[u8]) -> Result<Firmware, Error> {
    if file.len() < HEADER {
        return Err(Error::TooShort);
    }
    if le32(file, 0) != 0 || le32(file, 4) != MAGIC {
        return Err(Error::BadMagic);
    }
    let text = &file[8..72];
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let name = String::from_utf8_lossy(&text[..end]).into_owned();
    let ver = le32(file, 72);
    let build = le32(file, 76);
    let mut fw = Firmware {
        name,
        // The old `ver` word: major in the top byte, minor in the next one.
        version: (ver >> 24, (ver >> 16) & 0xFF, 0),
        build,
        runtime: Image::default(),
        init: Image::default(),
        cpus: 1,
        scan_channels: None,
        paging_size: None,
        api: Vec::new(),
        capabilities: Vec::new(),
        cmd_versions: Vec::new(),
    };
    let (mut rt_part, mut init_part) = (0u8, 0u8);
    let mut at = HEADER;
    while at < file.len() {
        if file.len() - at < 8 {
            return Err(Error::Truncated(0, at));
        }
        let (ty, len) = (le32(file, at), le32(file, at + 4) as usize);
        let data = at + 8;
        if len > file.len() - data {
            return Err(Error::Truncated(ty, at));
        }
        match ty {
            TLV_SEC_RT | TLV_SECURE_SEC_RT => {
                fw.runtime.secure |= ty == TLV_SECURE_SEC_RT;
                add_section(&mut fw.runtime, &mut rt_part, ty, file, data, len)?;
            }
            TLV_SEC_INIT | TLV_SECURE_SEC_INIT => {
                fw.init.secure |= ty == TLV_SECURE_SEC_INIT;
                add_section(&mut fw.init, &mut init_part, ty, file, data, len)?;
            }
            TLV_NUM_OF_CPU if len >= 4 => fw.cpus = le32(file, data),
            TLV_N_SCAN_CHANNELS if len >= 4 => fw.scan_channels = Some(le32(file, data)),
            TLV_PAGING if len >= 4 => fw.paging_size = Some(le32(file, data)),
            TLV_FW_VERSION if len >= 12 => fw.version = (le32(file, data), le32(file, data + 4), le32(file, data + 8)),
            TLV_API_CHANGES_SET if len >= 8 => fw.api.push((le32(file, data), le32(file, data + 4))),
            TLV_ENABLED_CAPABILITIES if len >= 8 => fw.capabilities.push((le32(file, data), le32(file, data + 4))),
            TLV_CMD_VERSIONS => {
                for e in file[data..data + len].chunks_exact(4) {
                    fw.cmd_versions.push((e[1], e[0], e[2]));
                }
            }
            _ => {}
        }
        // Records are padded to 4 bytes; the padding may be missing after the last one.
        at = data + len.next_multiple_of(4);
    }
    if fw.runtime.cpu1.is_empty() {
        return Err(Error::NoRuntime);
    }
    Ok(fw)
}

/// The SHA-256 written for `name` in a `sha256sum`-style list ("<64 hex>  <name>", `*name` for binary mode too).
pub fn expected_sum<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|l| {
        let mut parts = l.split_whitespace();
        let sum = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        let file = file.rsplit('/').next().unwrap_or(file);
        (sum.len() == 64 && sum.bytes().all(|c| c.is_ascii_hexdigit()) && file == name).then_some(sum)
    })
}

pub fn sha256_hex(b: &[u8]) -> String {
    use cyber_crypto::{Digest, sha2::Sha256};
    let mut h = Sha256::new();
    h.update(b);
    let mut out = [0u8; 32];
    h.finish_into(&mut out);
    out.iter().map(|b| format!("{:02x}", b)).collect()
}

/// Everything before the adapter may see the file: the checksum Adrian wrote, the container, the API version.
pub fn check(file: &[u8], name: &str, sums: &str) -> Result<Firmware, Error> {
    let want = expected_sum(sums, name).ok_or(Error::NoChecksum)?;
    if !sha256_hex(file).eq_ignore_ascii_case(want) {
        return Err(Error::BadChecksum);
    }
    let fw = parse(file)?;
    if fw.version.0 != API_VERSION {
        return Err(Error::WrongVersion(fw.version.0));
    }
    Ok(fw)
}

/// The lines `wifi porneste` shows about the file.
pub fn lines(fw: &Firmware) -> Vec<String> {
    alloc::vec![
        format!("firmware: {} (versiunea {}.{}.{}, build {})", fw.name, fw.version.0, fw.version.1, fw.version.2, fw.build),
        format!(
            "firmware: rulare {} sectiuni / {} KiB ({} + {} + {} paginare){}, init {} sectiuni, {} procesoare, {} canale de scanare",
            fw.runtime.count(),
            fw.runtime.bytes() / 1024,
            fw.runtime.cpu1.len(),
            fw.runtime.cpu2.len(),
            fw.runtime.paging.len(),
            if fw.runtime.secure { ", sigure" } else { "" },
            fw.init.count(),
            fw.cpus,
            fw.scan_channels.map_or(String::from("?"), |n| format!("{}", n)),
        ),
    ]
}

/// An invented image in the same container (tests and the simulated adapter): sections of bytes from a simple
/// generator, at made-up addresses. Not Intel firmware.
pub fn build_test_image(major: u32) -> Vec<u8> {
    fn record(out: &mut Vec<u8>, ty: u32, data: &[u8]) {
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    fn section(address: u32, len: usize, seed: u32) -> Vec<u8> {
        let mut d = address.to_le_bytes().to_vec();
        let mut x = seed;
        for _ in 0..len {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            d.push((x >> 16) as u8);
        }
        d
    }
    let mut out = Vec::new();
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&MAGIC.to_le_bytes());
    let mut text = [0u8; 64];
    let name = b"proba-cyber (inventat, nu e firmware Intel)";
    text[..name.len()].copy_from_slice(name);
    out.extend_from_slice(&text);
    out.extend_from_slice(&(major << 24).to_le_bytes());
    out.extend_from_slice(&4242u32.to_le_bytes());
    out.extend_from_slice(&[0; 8]);
    record(&mut out, TLV_NUM_OF_CPU, &2u32.to_le_bytes());
    let mut v = Vec::new();
    for w in [major, 0, 7] {
        v.extend_from_slice(&w.to_le_bytes());
    }
    record(&mut out, TLV_FW_VERSION, &v);
    record(&mut out, TLV_N_SCAN_CHANNELS, &56u32.to_le_bytes());
    record(&mut out, TLV_ENABLED_CAPABILITIES, &[0, 0, 0, 0, 0x05, 0, 0, 0]);
    record(&mut out, TLV_API_CHANGES_SET, &[1, 0, 0, 0, 0x10, 0, 0, 0]);
    // SCAN_REQ_UMAC (long group) version 14, SCAN_CFG_CMD version 3.
    record(&mut out, TLV_CMD_VERSIONS, &[0x0D, 1, 14, 0, 0x0C, 1, 3, 0]);
    record(&mut out, TLV_SECURE_SEC_RT, &section(0x0040_0000, 3001, 1));
    record(&mut out, TLV_SECURE_SEC_RT, &section(0x0080_0000, 1024, 2));
    record(&mut out, TLV_SECURE_SEC_RT, &CPU1_CPU2_SEPARATOR.to_le_bytes());
    record(&mut out, TLV_SECURE_SEC_RT, &section(0x0045_6000, 2049, 3));
    record(&mut out, TLV_SECURE_SEC_RT, &PAGING_SEPARATOR.to_le_bytes());
    record(&mut out, TLV_SECURE_SEC_RT, &section(0, 4096, 4));
    record(&mut out, TLV_PAGING, &4096u32.to_le_bytes());
    record(&mut out, TLV_SECURE_SEC_INIT, &section(0x0040_0000, 512, 5));
    record(&mut out, 99, b"necunoscut"); // an unknown record: skipped
    out
}

/// Boot self-test (test builds): the invented image, its checksum line, and broken files.
#[cfg(feature = "qemu-test")]
pub fn self_test() {
    let img = build_test_image(API_VERSION);
    let fw = parse(&img).unwrap_or_else(|e| panic!("wifi fw: {}", e.text()));
    assert!(fw.name.starts_with("proba-cyber") && fw.version == (77, 0, 7) && fw.build == 4242, "wifi fw: antet {:?}", fw.version);
    assert!(fw.runtime.cpu1.len() == 2 && fw.runtime.cpu2.len() == 1 && fw.runtime.paging.len() == 1 && fw.runtime.secure, "wifi fw: sectiuni");
    assert!(fw.runtime.cpu1[0].address == 0x0040_0000 && fw.runtime.cpu1[0].len == 3001, "wifi fw: prima sectiune");
    let s = fw.runtime.cpu1[0];
    assert!(img[s.offset] == section_first_byte(1), "wifi fw: datele sectiunii");
    assert!(fw.init.count() == 1 && fw.cpus == 2 && fw.scan_channels == Some(56) && fw.paging_size == Some(4096), "wifi fw: restul");
    assert!(fw.cmd_version(1, 0x0D) == Some(14) && fw.cmd_version(0, 0x0D) == Some(14) && fw.cmd_version(2, 3).is_none(), "wifi fw: versiunile comenzilor");
    assert!(fw.has_capability(0) && !fw.has_capability(1) && fw.has_capability(2) && fw.api == [(1, 0x10)], "wifi fw: capabilitati");
    // The checksum list as `sha256sum` writes it; the driver refuses without it, with another sum, or another version.
    let sum = sha256_hex(&img);
    let sums = format!("{}  altceva.ucode\n{} *iwlwifi-proba-77.ucode\n", "0".repeat(64), sum);
    assert!(check(&img, "iwlwifi-proba-77.ucode", &sums).is_ok(), "wifi fw: suma buna");
    assert!(check(&img, "lipsa.ucode", &sums) == Err(Error::NoChecksum), "wifi fw: fara suma");
    let mut changed = img.clone();
    let last = changed.len() - 1;
    changed[last] ^= 1;
    assert!(check(&changed, "iwlwifi-proba-77.ucode", &sums) == Err(Error::BadChecksum), "wifi fw: suma gresita");
    let other = build_test_image(74);
    let other_sums = format!("{}  iwlwifi-proba-74.ucode\n", sha256_hex(&other));
    assert!(check(&other, "iwlwifi-proba-74.ucode", &other_sums) == Err(Error::WrongVersion(74)), "wifi fw: versiune");
    // Broken containers.
    assert!(parse(&img[..40]) == Err(Error::TooShort), "wifi fw: scurt");
    let mut magic = img.clone();
    magic[4] = b'X';
    assert!(parse(&magic) == Err(Error::BadMagic), "wifi fw: magic");
    assert!(matches!(parse(&img[..HEADER + 30]), Err(Error::Truncated(..))), "wifi fw: TLV taiat");
    let mut huge = img.clone();
    huge[HEADER + 4..HEADER + 8].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
    assert!(matches!(parse(&huge), Err(Error::Truncated(TLV_NUM_OF_CPU, _))), "wifi fw: lungime uriasa");
    let mut no_rt = img[..HEADER].to_vec();
    no_rt.extend_from_slice(&[27, 0, 0, 0, 4, 0, 0, 0, 2, 0, 0, 0]);
    assert!(parse(&no_rt) == Err(Error::NoRuntime), "wifi fw: fara rulare");
    let text = lines(&fw).join("\n");
    assert!(text.contains("77.0.7") && text.contains("rulare 4 sectiuni") && text.contains("56 canale"), "wifi fw: text {}", text);
    crate::info!("test: wifi firmware OK (antet, 4 sectiuni + separatori, suma SHA-256, versiunea {}, 5 fisiere stricate refuzate)", API_VERSION);
}

/// The first data byte `build_test_image` writes for a section with this seed.
#[cfg(feature = "qemu-test")]
fn section_first_byte(seed: u32) -> u8 {
    (seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) >> 16) as u8
}
