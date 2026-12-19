//! Which copy of the OS starts (P6-553): the decision only, without the firmware, so `cargo test` covers every case.
//!
//! Two small files on the disk take part:
//! - `boot/incercare.txt`, the trial marker of an update: the state, then the version (written by `/bin/actualizeaza` and
//!   by `kernel/src/revenire.rs`): `se-pune` = files are being replaced, `de-incercat` = in place, never started,
//!   `in-incercare` = the kernel ran but has not confirmed itself;
//! - `boot/pornitor.txt`, our record of the starts made while that marker is there: `noua <version>` or
//!   `vechi <count> <version>`. The kernel removes it as soon as it can read the disk.
#![cfg_attr(not(test), no_std)]

/// How many times in a row the old copy is started before the new one gets another try (neither is ever given up).
pub const OLD_TRIES: u8 = 3;
/// The record always has this size, so writing it again changes one sector and no directory entry.
pub const RECORD: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// `boot/` with `EFI/cyber/limine.efi`.
    Now,
    /// `boot/vechi/`.
    Old,
}

/// What is known before the choice.
pub struct Found<'a> {
    pub marker: Option<&'a [u8]>,
    pub record: Option<&'a [u8]>,
    /// The old copy has its loader, configuration, kernel and initrd.
    pub old_whole: bool,
    /// The same for the one in `boot/`.
    pub now_whole: bool,
    /// `limine.conf` starts the OS (not Windows): else the kernel is not expected to run, and nothing is counted.
    pub os_default: bool,
}

/// The copy to start and, when this start counts, the record to write first (and the clock to set).
pub fn choose(f: &Found) -> (Slot, Option<[u8; RECORD]>) {
    if !f.old_whole {
        return (Slot::Now, None);
    }
    if !f.now_whole {
        return (Slot::Old, None);
    }
    let Some(marker) = f.marker.filter(|_| f.os_default) else { return (Slot::Now, None) };
    let (state, version) = (line(marker, 0), line(marker, 1));
    let before = f.record.and_then(|r| parse(r, version));
    let old_next = match (state, before) {
        (b"de-incercat", None) => None,
        (b"se-pune" | b"in-incercare", None) | (b"de-incercat" | b"se-pune" | b"in-incercare", Some(0)) => Some(1),
        (b"de-incercat" | b"se-pune" | b"in-incercare", Some(n)) if n < OLD_TRIES => Some(n + 1),
        (b"de-incercat" | b"se-pune" | b"in-incercare", Some(_)) => None,
        _ => return (Slot::Now, None), // a state we do not know: as without a marker
    };
    (if old_next.is_some() { Slot::Old } else { Slot::Now }, Some(record(old_next, version)))
}

/// The start of `limine.conf` up to the first entry: is the first entry (the OS) the default one?
pub fn starts_os(conf: &[u8]) -> bool {
    for l in conf.split(|b| *b == b'\n') {
        if l.first() == Some(&b'/') {
            break;
        }
        if let Some(v) = l.trim_ascii().strip_prefix(b"default_entry:") {
            return v.trim_ascii() == b"1";
        }
    }
    true
}

fn line(text: &[u8], n: usize) -> &[u8] {
    text.split(|b| *b == b'\n').nth(n).unwrap_or(b"").trim_ascii()
}

/// The last start recorded for `version`: 0 = the new copy, n = the old one for the n-th time. `None` = nothing about it.
fn parse(text: &[u8], version: &[u8]) -> Option<u8> {
    let l = line(text, 0);
    if let Some(v) = l.strip_prefix(b"noua ") {
        return (v == cut(version)).then_some(0);
    }
    let rest = l.strip_prefix(b"vechi ")?;
    let n = rest.first()?.checked_sub(b'0').filter(|n| (1..=9).contains(n))?;
    (rest.get(1) == Some(&b' ') && &rest[2..] == cut(version)).then_some(n)
}

/// A version name as long as the record keeps it.
fn cut(version: &[u8]) -> &[u8] {
    let v = version[..version.len().min(RECORD - 10)].trim_ascii();
    if v.is_empty() { b"?" } else { v }
}

fn record(old: Option<u8>, version: &[u8]) -> [u8; RECORD] {
    let mut out = [b' '; RECORD];
    out[RECORD - 1] = b'\n';
    let mut head = *b"vechi 0 ";
    let head: &[u8] = match old {
        Some(n) => {
            head[6] = b'0' + n;
            &head
        }
        None => b"noua ",
    };
    out[..head.len()].copy_from_slice(head);
    let v = cut(version);
    out[head.len()..head.len() + v.len()].copy_from_slice(v);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(marker: Option<&'a [u8]>, record: Option<&'a [u8]>) -> Found<'a> {
        Found { marker, record, old_whole: true, now_whole: true, os_default: true }
    }

    /// The starts made one after another while nothing on the disk but our record changes.
    fn starts(marker: &[u8], n: usize) -> Vec<Slot> {
        let mut rec: Option<[u8; RECORD]> = None;
        (0..n)
            .map(|_| {
                let (c, r) = choose(&found(Some(marker), rec.as_ref().map(|r| &r[..])));
                rec = Some(r.expect("the start must be counted"));
                c
            })
            .collect()
    }

    #[test]
    fn without_a_marker_the_copy_in_boot_starts_and_nothing_is_written() {
        assert_eq!(choose(&found(None, None)), (Slot::Now, None));
        assert_eq!(choose(&found(None, Some(b"vechi 2 os-9"))), (Slot::Now, None));
        assert_eq!(choose(&found(Some(b"altceva\nos-9\n"), None)), (Slot::Now, None));
        assert_eq!(choose(&found(Some(b""), None)), (Slot::Now, None));
    }

    #[test]
    fn a_new_version_gets_one_try_then_the_old_one_starts() {
        use Slot::*;
        assert_eq!(starts(b"de-incercat\nos-9\n", 6), [Now, Old, Old, Old, Now, Old]);
        assert_eq!(starts(b"de-incercat\r\nos-9\r\n", 2), [Now, Old]);
        assert_eq!(starts(b"de-incercat", 2), [Now, Old]); // no version named
    }

    #[test]
    fn a_version_cut_while_put_in_place_or_not_confirmed_is_not_started_again() {
        use Slot::*;
        for m in [&b"se-pune\nos-9\n"[..], b"in-incercare\nos-9\n"] {
            assert_eq!(starts(m, 5), [Old, Old, Old, Now, Old]);
        }
    }

    #[test]
    fn the_record_of_another_version_does_not_count() {
        let (c, r) = choose(&found(Some(b"de-incercat\nos-10\n"), Some(b"noua os-1\n")));
        assert_eq!(c, Slot::Now);
        assert!(r.unwrap().starts_with(b"noua os-10 "));
        for torn in [&b""[..], b"vechi", b"vechi x os-10", b"vechi 0 os-10", b"\0\0\0"] {
            assert_eq!(choose(&found(Some(b"de-incercat\nos-10\n"), Some(torn))).0, Slot::Now);
        }
    }

    #[test]
    fn a_copy_with_missing_files_is_never_chosen_over_a_whole_one() {
        let m = Some(&b"in-incercare\nos-9\n"[..]);
        assert_eq!(choose(&Found { old_whole: false, ..found(m, None) }), (Slot::Now, None));
        assert_eq!(choose(&Found { now_whole: false, ..found(None, None) }), (Slot::Old, None));
        assert_eq!(choose(&Found { now_whole: false, old_whole: false, ..found(m, None) }), (Slot::Now, None));
    }

    #[test]
    fn windows_as_the_default_is_not_a_failed_start() {
        assert_eq!(choose(&Found { os_default: false, ..found(Some(b"de-incercat\nos-9\n"), Some(b"noua os-9")) }), (Slot::Now, None));
        assert!(starts_os(b"timeout: 0\n\n/Cyber Universe OS\n    default_entry: 2\n"));
        assert!(starts_os(b"timeout: 0\r\ndefault_entry: 1\r\n/Cyber\r\n"));
        assert!(!starts_os(b"timeout: 0\ndefault_entry: 2\n/Cyber\n/Windows\n"));
        assert!(starts_os(b""));
    }

    #[test]
    fn a_long_version_name_still_matches_its_own_record() {
        let m = [&b"de-incercat\n"[..], &[b'x'; 200], b"\n"].concat();
        assert_eq!(starts(&m, 2), [Slot::Now, Slot::Old]);
    }
}
