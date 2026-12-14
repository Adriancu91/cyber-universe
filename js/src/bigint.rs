//! Arbitrary-precision integers for BigInt values (ECMA-262 6.1.6.2): sign + magnitude in base 2^32.

use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;
use crate::math::FloatExt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigInt {
    pub neg: bool,
    /// Little-endian limbs, no trailing zeros; zero = empty.
    pub mag: Vec<u32>,
}

fn trim(v: &mut Vec<u32>) {
    while v.last() == Some(&0) {
        v.pop();
    }
}

fn cmp_mag(a: &[u32], b: &[u32]) -> Ordering {
    if a.len() != b.len() {
        return a.len().cmp(&b.len());
    }
    for i in (0..a.len()).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    Ordering::Equal
}

fn add_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len().max(b.len()) + 1);
    let mut carry = 0u64;
    for i in 0..a.len().max(b.len()) {
        let s = *a.get(i).unwrap_or(&0) as u64 + *b.get(i).unwrap_or(&0) as u64 + carry;
        out.push(s as u32);
        carry = s >> 32;
    }
    if carry > 0 {
        out.push(carry as u32);
    }
    out
}

/// a - b with |a| >= |b|.
fn sub_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for i in 0..a.len() {
        let mut d = a[i] as i64 - *b.get(i).unwrap_or(&0) as i64 - borrow;
        if d < 0 {
            d += 1 << 32;
            borrow = 1;
        } else {
            borrow = 0;
        }
        out.push(d as u32);
    }
    trim(&mut out);
    out
}

impl BigInt {
    pub fn zero() -> BigInt {
        BigInt { neg: false, mag: Vec::new() }
    }
    pub fn is_zero(&self) -> bool {
        self.mag.is_empty()
    }
    pub fn from_i64(v: i64) -> BigInt {
        let neg = v < 0;
        let mut m = v.unsigned_abs();
        let mut mag = Vec::new();
        while m > 0 {
            mag.push(m as u32);
            m >>= 32;
        }
        BigInt { neg, mag }
    }
    /// Parses decimal digits (no sign).
    pub fn from_decimal(s: &str) -> Option<BigInt> {
        let mut mag: Vec<u32> = Vec::new();
        for c in s.chars() {
            let d = c.to_digit(10)? as u64;
            let mut carry = d;
            for l in mag.iter_mut() {
                let v = (*l as u64) * 10 + carry;
                *l = v as u32;
                carry = v >> 32;
            }
            if carry > 0 {
                mag.push(carry as u32);
            }
        }
        trim(&mut mag);
        Some(BigInt { neg: false, mag })
    }
    pub fn to_string_radix(&self, radix: u32) -> String {
        if self.is_zero() {
            return "0".into();
        }
        let mut digits = Vec::new();
        let mut cur = self.mag.clone();
        while !cur.is_empty() {
            let mut rem = 0u64;
            for l in cur.iter_mut().rev() {
                let v = (rem << 32) | *l as u64;
                *l = (v / radix as u64) as u32;
                rem = v % radix as u64;
            }
            trim(&mut cur);
            digits.push(core::char::from_digit(rem as u32, radix).unwrap_or('0'));
        }
        let mut s = String::new();
        if self.neg {
            s.push('-');
        }
        s.extend(digits.iter().rev());
        s
    }
    pub fn negate(&self) -> BigInt {
        BigInt { neg: !self.neg && !self.is_zero(), mag: self.mag.clone() }
    }
    pub fn add(&self, o: &BigInt) -> BigInt {
        if self.neg == o.neg {
            return BigInt { neg: self.neg, mag: add_mag(&self.mag, &o.mag) };
        }
        match cmp_mag(&self.mag, &o.mag) {
            Ordering::Equal => BigInt::zero(),
            Ordering::Greater => BigInt { neg: self.neg, mag: sub_mag(&self.mag, &o.mag) },
            Ordering::Less => BigInt { neg: o.neg, mag: sub_mag(&o.mag, &self.mag) },
        }
    }
    pub fn sub(&self, o: &BigInt) -> BigInt {
        self.add(&o.negate())
    }
    pub fn mul(&self, o: &BigInt) -> BigInt {
        if self.is_zero() || o.is_zero() {
            return BigInt::zero();
        }
        let mut out = alloc::vec![0u32; self.mag.len() + o.mag.len()];
        for (i, &a) in self.mag.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in o.mag.iter().enumerate() {
                let v = out[i + j] as u64 + a as u64 * b as u64 + carry;
                out[i + j] = v as u32;
                carry = v >> 32;
            }
            let mut k = i + o.mag.len();
            while carry > 0 {
                let v = out[k] as u64 + carry;
                out[k] = v as u32;
                carry = v >> 32;
                k += 1;
            }
        }
        trim(&mut out);
        BigInt { neg: self.neg != o.neg, mag: out }
    }
    pub fn cmp(&self, o: &BigInt) -> Ordering {
        match (self.neg, o.neg) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp_mag(&self.mag, &o.mag),
            (true, true) => cmp_mag(&o.mag, &self.mag),
        }
    }
    /// The Number value closest to this integer.
    pub fn to_f64(&self) -> f64 {
        self.to_f64_exact()
    }
    /// Number of significant bits of the magnitude.
    pub fn bit_len(&self) -> u64 {
        match self.mag.last() {
            None => 0,
            Some(&top) => (self.mag.len() as u64 - 1) * 32 + (32 - top.leading_zeros() as u64),
        }
    }
    /// The Number value closest to this integer (round half to even, as Number::from does).
    pub fn to_f64_exact(&self) -> f64 {
        let bits = self.bit_len();
        let v = if bits <= 64 {
            let mut m = 0u64;
            for (i, &l) in self.mag.iter().enumerate() {
                m |= (l as u64) << (32 * i);
            }
            m as f64
        } else {
            // Top 64 bits plus a sticky bit for everything below: 11 spare bits keep the rounding exact.
            let shift = bits - 64;
            let mut m = 0u64;
            for i in 0..64u64 {
                if self.bit(shift + i) {
                    m |= 1 << i;
                }
            }
            if (0..shift).any(|i| self.bit(i)) {
                m |= 1;
            }
            let mut f = m as f64;
            let mut s = shift;
            while s > 0 && f.is_finite() {
                let step = s.min(512);
                f *= pow2(step as i32);
                s -= step;
            }
            f
        };
        if self.neg { -v } else { v }
    }
    fn bit(&self, i: u64) -> bool {
        let limb = (i / 32) as usize;
        limb < self.mag.len() && (self.mag[limb] >> (i % 32)) & 1 == 1
    }
    /// Exact conversion of an integral finite Number.
    pub fn from_f64_int(n: f64) -> Option<BigInt> {
        if !n.is_finite() || n.fract() != 0.0 {
            return None;
        }
        let bits = n.to_bits();
        let neg = (bits >> 63) == 1;
        let exp = ((bits >> 52) & 0x7ff) as i64;
        let frac = bits & ((1u64 << 52) - 1);
        if exp == 0 {
            return Some(BigInt::zero()); // only zero is integral among subnormals
        }
        let m = frac | (1u64 << 52);
        let e = exp - 1075;
        let r = if e >= 0 { BigInt::from_u64(m).shl_bits(e as u64) } else { BigInt::from_u64(m >> (-e) as u32) };
        Some(if neg { r.negate() } else { r })
    }
    pub fn from_u64(mut m: u64) -> BigInt {
        let mut mag = Vec::new();
        while m > 0 {
            mag.push(m as u32);
            m >>= 32;
        }
        BigInt { neg: false, mag }
    }
    /// Compares this integer with a Number (not NaN), exactly.
    pub fn cmp_f64(&self, n: f64) -> Ordering {
        if n == f64::INFINITY {
            return Ordering::Less;
        }
        if n == f64::NEG_INFINITY {
            return Ordering::Greater;
        }
        let fl = crate::math::floor(n);
        let Some(b) = BigInt::from_f64_int(fl) else { return Ordering::Equal };
        match self.cmp(&b) {
            Ordering::Equal if fl != n => Ordering::Less,
            o => o,
        }
    }
    /// |self| << n.
    fn shl_bits(&self, n: u64) -> BigInt {
        if self.is_zero() {
            return BigInt::zero();
        }
        let limbs = (n / 32) as usize;
        let bits = (n % 32) as u32;
        let mut out = alloc::vec![0u32; limbs];
        let mut carry = 0u32;
        for &l in &self.mag {
            if bits == 0 {
                out.push(l);
            } else {
                out.push((l << bits) | carry);
                carry = l >> (32 - bits);
            }
        }
        if carry > 0 {
            out.push(carry);
        }
        trim(&mut out);
        BigInt { neg: self.neg, mag: out }
    }
    /// floor(self / 2^n).
    fn shr_floor(&self, n: u64) -> BigInt {
        let limbs = (n / 32) as usize;
        if limbs >= self.mag.len() {
            return if self.neg { BigInt::from_i64(-1) } else { BigInt::zero() };
        }
        let bits = (n % 32) as u32;
        let mut out = Vec::with_capacity(self.mag.len() - limbs);
        for i in limbs..self.mag.len() {
            let lo = self.mag[i];
            let hi = self.mag.get(i + 1).copied().unwrap_or(0);
            out.push(if bits == 0 { lo } else { (lo >> bits) | (hi << (32 - bits)) });
        }
        trim(&mut out);
        let r = BigInt { neg: self.neg && !out.is_empty(), mag: out };
        if self.neg && (0..n.min(self.bit_len())).any(|i| self.bit(i)) { r.sub(&BigInt::from_i64(1)) } else { r }
    }
    /// self * 2^n (n may be negative: then floor division). None if the result would be too large.
    pub fn shift_left(&self, n: &BigInt, max_bits: u64) -> Option<BigInt> {
        let amount = n.to_u64_sat();
        if n.neg {
            return Some(self.shr_floor(amount));
        }
        if self.is_zero() {
            return Some(BigInt::zero());
        }
        if amount > max_bits || self.bit_len() + amount > max_bits {
            return None;
        }
        Some(self.shl_bits(amount))
    }
    /// |self| saturated to u64.
    pub fn to_u64_sat(&self) -> u64 {
        if self.mag.len() > 2 {
            return u64::MAX;
        }
        let mut m = 0u64;
        for (i, &l) in self.mag.iter().enumerate() {
            m |= (l as u64) << (32 * i);
        }
        m
    }
    /// Truncating division and remainder (BigInt::divide / BigInt::remainder). None if o is zero.
    pub fn div_rem(&self, o: &BigInt) -> Option<(BigInt, BigInt)> {
        if o.is_zero() {
            return None;
        }
        let (q, r) = divrem_mag(&self.mag, &o.mag);
        let q = BigInt { neg: (self.neg != o.neg) && !q.is_empty(), mag: q };
        let r = BigInt { neg: self.neg && !r.is_empty(), mag: r };
        Some((q, r))
    }
    /// self ** e (e >= 0). None if the result would be larger than max_bits.
    pub fn pow(&self, e: &BigInt, max_bits: u64) -> Option<BigInt> {
        if e.is_zero() {
            return Some(BigInt::from_i64(1));
        }
        if self.is_zero() {
            return Some(BigInt::zero());
        }
        if self.mag == [1] {
            let odd = e.bit(0);
            return Some(if self.neg && odd { BigInt::from_i64(-1) } else { BigInt::from_i64(1) });
        }
        let n = e.to_u64_sat();
        if e.mag.len() > 2 || (self.bit_len() - 1).saturating_mul(n) > max_bits {
            return None;
        }
        let mut result = BigInt::from_i64(1);
        let mut base = self.clone();
        let mut k = n;
        while k > 0 {
            if k & 1 == 1 {
                result = result.mul(&base);
            }
            k >>= 1;
            if k > 0 {
                base = base.mul(&base);
            }
        }
        Some(result)
    }
    /// Two's complement limbs of the given length.
    fn twos(&self, len: usize) -> Vec<u32> {
        let mut v = self.mag.clone();
        v.resize(len, 0);
        if self.neg {
            let mut carry = 1u64;
            for l in v.iter_mut() {
                let x = (!*l) as u64 + carry;
                *l = x as u32;
                carry = x >> 32;
            }
        }
        v
    }
    fn from_twos(mut v: Vec<u32>) -> BigInt {
        let neg = v.last().is_some_and(|&t| t >> 31 == 1);
        if neg {
            let mut carry = 1u64;
            for l in v.iter_mut() {
                let x = (!*l) as u64 + carry;
                *l = x as u32;
                carry = x >> 32;
            }
        }
        trim(&mut v);
        BigInt { neg: neg && !v.is_empty(), mag: v }
    }
    /// Bitwise AND (0), OR (1) or XOR (2) on infinite two's complement.
    pub fn bitop(&self, o: &BigInt, which: u8) -> BigInt {
        let len = self.mag.len().max(o.mag.len()) + 1;
        let a = self.twos(len);
        let b = o.twos(len);
        let v = a
            .iter()
            .zip(b.iter())
            .map(|(x, y)| match which {
                0 => x & y,
                1 => x | y,
                _ => x ^ y,
            })
            .collect();
        BigInt::from_twos(v)
    }
    /// StringToBigInt (7.1.14): None when the text is not a StringIntegerLiteral.
    pub fn from_js_string(s: &str) -> Option<BigInt> {
        let t = s.trim_matches(|c: char| is_str_whitespace(c));
        if t.is_empty() {
            return Some(BigInt::zero());
        }
        let b = t.as_bytes();
        if b.len() > 2 && b[0] == b'0' {
            let radix = match b[1] {
                b'x' | b'X' => 16,
                b'o' | b'O' => 8,
                b'b' | b'B' => 2,
                _ => 0,
            };
            if radix != 0 {
                return from_radix(&t[2..], radix);
            }
        }
        let (neg, digits) = match b[0] {
            b'+' => (false, &t[1..]),
            b'-' => (true, &t[1..]),
            _ => (false, t),
        };
        if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let r = BigInt::from_decimal(digits)?;
        Some(if neg { r.negate() } else { r })
    }
}

fn from_radix(d: &str, radix: u32) -> Option<BigInt> {
    if d.is_empty() {
        return None;
    }
    let mut mag: Vec<u32> = Vec::new();
    for c in d.chars() {
        let mut carry = c.to_digit(radix)? as u64;
        for l in mag.iter_mut() {
            let v = (*l as u64) * radix as u64 + carry;
            *l = v as u32;
            carry = v >> 32;
        }
        if carry > 0 {
            mag.push(carry as u32);
        }
    }
    trim(&mut mag);
    Some(BigInt { neg: false, mag })
}

/// StrWhiteSpaceChar: WhiteSpace or LineTerminator.
fn is_str_whitespace(c: char) -> bool {
    matches!(c, '\u{9}' | '\u{b}' | '\u{c}' | ' ' | '\u{a0}' | '\u{feff}' | '\n' | '\r' | '\u{2028}' | '\u{2029}')
        || matches!(c, '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}


fn pow2(e: i32) -> f64 {
    // 2^e for 0 <= e <= 1023 (exact).
    f64::from_bits(((e as i64 + 1023) as u64) << 52)
}

/// Magnitude division (schoolbook, bit by bit for multi-limb divisors).
fn divrem_mag(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if cmp_mag(a, b) == Ordering::Less {
        return (Vec::new(), a.to_vec());
    }
    if b.len() == 1 {
        let d = b[0] as u64;
        let mut q = alloc::vec![0u32; a.len()];
        let mut rem = 0u64;
        for i in (0..a.len()).rev() {
            let v = (rem << 32) | a[i] as u64;
            q[i] = (v / d) as u32;
            rem = v % d;
        }
        trim(&mut q);
        let mut r = alloc::vec![rem as u32];
        trim(&mut r);
        return (q, r);
    }
    let total = a.len() * 32;
    let mut q = alloc::vec![0u32; a.len()];
    let mut r: Vec<u32> = Vec::new();
    for i in (0..total).rev() {
        // r = r * 2 + bit i of a
        let mut carry = (a[i / 32] >> (i % 32)) & 1;
        for l in r.iter_mut() {
            let nc = *l >> 31;
            *l = (*l << 1) | carry;
            carry = nc;
        }
        if carry > 0 {
            r.push(carry);
        }
        if cmp_mag(&r, b) != Ordering::Less {
            r = sub_mag(&r, b);
            q[i / 32] |= 1 << (i % 32);
        }
    }
    trim(&mut q);
    trim(&mut r);
    (q, r)
}

impl BigInt {
    /// |self| mod 2^bits.
    fn low_bits(&self, bits: u64) -> BigInt {
        let limbs = (bits / 32) as usize;
        let rest = (bits % 32) as u32;
        let mut mag: Vec<u32> = self.mag.iter().take(limbs + 1).copied().collect();
        if mag.len() > limbs {
            if rest == 0 {
                mag.truncate(limbs);
            } else if let Some(l) = mag.get_mut(limbs) {
                *l &= (1u32 << rest) - 1;
            }
        }
        trim(&mut mag);
        BigInt { neg: false, mag }
    }

    fn pow2(bits: u64) -> BigInt {
        let mut mag = alloc::vec![0u32; (bits / 32) as usize + 1];
        if let Some(l) = mag.last_mut() {
            *l = 1u32 << (bits % 32);
        }
        BigInt { neg: false, mag }
    }

    /// BigInt.asUintN: self mod 2^bits. None if the result would exceed `max_bits`.
    pub fn as_uint_n(&self, bits: u64, max_bits: u64) -> Option<BigInt> {
        if !self.neg {
            if bits >= self.bit_len() {
                return Some(self.clone());
            }
            return Some(self.low_bits(bits));
        }
        let m = self.low_bits(bits);
        if m.is_zero() {
            return Some(m);
        }
        if bits > max_bits {
            return None;
        }
        Some(BigInt::pow2(bits).sub(&m))
    }

    /// BigInt.asIntN: self wrapped into [-2^(bits-1), 2^(bits-1)).
    pub fn as_int_n(&self, bits: u64, max_bits: u64) -> Option<BigInt> {
        if bits == 0 {
            return Some(BigInt::zero());
        }
        if bits > self.bit_len() {
            return Some(self.clone());
        }
        let u = self.as_uint_n(bits, max_bits)?;
        if u.bit_len() == bits {
            return Some(u.sub(&BigInt::pow2(bits)));
        }
        Some(u)
    }
}
