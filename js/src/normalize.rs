//! Unicode normalization forms (UAX #15) for String.prototype.normalize and localeCompare: decomposition,
//! canonical ordering and composition over code points; lone surrogates pass through unchanged.

use crate::normalize_tables::*;
use alloc::vec::Vec;

// Hangul syllables decompose and compose by arithmetic (The Unicode Standard, 3.12).
const S_BASE: u32 = 0xAC00;
const L_BASE: u32 = 0x1100;
const V_BASE: u32 = 0x1161;
const T_BASE: u32 = 0x11A7;
const L_COUNT: u32 = 19;
const V_COUNT: u32 = 21;
const T_COUNT: u32 = 28;
const S_COUNT: u32 = L_COUNT * V_COUNT * T_COUNT;

fn class(c: u32) -> u8 {
    let i = CCC.partition_point(|r| r.1 < c);
    CCC.get(i).filter(|r| r.0 <= c).map_or(0, |r| r.2)
}

fn lookup(t: &[(u32, u16, u8)], c: u32) -> Option<&'static [u32]> {
    let (_, start, len) = *t.get(t.binary_search_by_key(&c, |r| r.0).ok()?)?;
    POOL.get(start as usize..start as usize + len as usize)
}

fn decompose(c: u32, compat: bool, out: &mut Vec<u32>) {
    if (S_BASE..S_BASE + S_COUNT).contains(&c) {
        let s = c - S_BASE;
        out.push(L_BASE + s / (V_COUNT * T_COUNT));
        out.push(V_BASE + s % (V_COUNT * T_COUNT) / T_COUNT);
        if s % T_COUNT != 0 {
            out.push(T_BASE + s % T_COUNT);
        }
        return;
    }
    let found = if compat { lookup(COMPAT, c) } else { None }.or_else(|| lookup(CANON, c));
    match found {
        Some(seq) => out.extend_from_slice(seq),
        None => out.push(c),
    }
}

fn pair(a: u32, b: u32) -> Option<u32> {
    if (L_BASE..L_BASE + L_COUNT).contains(&a) && (V_BASE..V_BASE + V_COUNT).contains(&b) {
        return Some(S_BASE + ((a - L_BASE) * V_COUNT + b - V_BASE) * T_COUNT);
    }
    if (S_BASE..S_BASE + S_COUNT).contains(&a) && (a - S_BASE) % T_COUNT == 0 && (T_BASE + 1..T_BASE + T_COUNT).contains(&b) {
        return Some(a + b - T_BASE);
    }
    COMPOSE.binary_search_by_key(&(a, b), |r| (r.0, r.1)).ok().map(|i| COMPOSE[i].2)
}

/// The canonical composition algorithm, in place on a decomposed, ordered sequence.
fn compose(s: &mut Vec<u32>) {
    let mut starter: Option<usize> = None;
    // The class of the last character kept after the starter (None = nothing in between).
    let mut last: Option<u8> = None;
    let mut w = 0;
    for r in 0..s.len() {
        let c = s[r];
        let k = class(c);
        if let Some(st) = starter {
            // Blocked when something between has class 0 or a class not below this one.
            if last.is_none_or(|l| l != 0 && l < k) {
                if let Some(x) = pair(s[st], c) {
                    s[st] = x;
                    continue;
                }
            }
        }
        if k == 0 {
            starter = Some(w);
            last = None;
        } else {
            last = Some(k);
        }
        s[w] = c;
        w += 1;
    }
    s.truncate(w);
}

/// `units` in NFC / NFD (`compat` false) or NFKC / NFKD.
pub fn normalize(units: &[u16], composed: bool, compat: bool) -> Vec<u16> {
    // Nothing below U+00A0 changes in any form (and nothing below U+0300 in NFC).
    let plain = if composed && !compat { 0x300 } else { 0xA0 };
    if units.iter().all(|u| *u < plain) {
        return units.to_vec();
    }
    let mut s = Vec::with_capacity(units.len());
    for c in char::decode_utf16(units.iter().copied()) {
        match c {
            Ok(c) => decompose(c as u32, compat, &mut s),
            Err(e) => s.push(e.unpaired_surrogate() as u32),
        }
    }
    // Canonical ordering: each run of non-starters sorted by class, stably.
    let mut i = 0;
    while i < s.len() {
        let n = s[i..].iter().take_while(|c| class(**c) != 0).count();
        if n > 1 {
            s[i..i + n].sort_by_key(|c| class(*c));
        }
        i += n + 1;
    }
    if composed {
        compose(&mut s);
    }
    let mut out = Vec::with_capacity(s.len());
    let mut buf = [0u16; 2];
    for c in s {
        match char::from_u32(c) {
            Some(c) => out.extend_from_slice(c.encode_utf16(&mut buf)),
            None => out.push(c as u16),
        }
    }
    out
}
