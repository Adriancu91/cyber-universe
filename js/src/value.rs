//! Language values (ECMA-262 6.1): strings are UTF-16, objects live in the heap arena (`ObjId`).

use crate::math::FloatExt;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// An immutable UTF-16 string.
#[derive(Clone, Eq, Hash)]
pub struct JsStr(pub Rc<[u16]>);

impl PartialEq for JsStr {
    #[inline]
    fn eq(&self, o: &JsStr) -> bool {
        Rc::ptr_eq(&self.0, &o.0) || self.0 == o.0
    }
}

impl JsStr {
    pub fn from_str(s: &str) -> JsStr {
        let v: Vec<u16> = s.encode_utf16().collect();
        JsStr(Rc::from(v))
    }
    pub fn from_units(v: Vec<u16>) -> JsStr {
        JsStr(Rc::from(v))
    }
    pub fn units(&self) -> &[u16] {
        &self.0
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn to_rust(&self) -> String {
        String::from_utf16_lossy(&self.0)
    }
    pub fn eq_str(&self, s: &str) -> bool {
        self.0.iter().copied().eq(s.encode_utf16())
    }
    pub fn concat(&self, other: &JsStr) -> JsStr {
        let mut v = Vec::with_capacity(self.len() + other.len());
        v.extend_from_slice(&self.0);
        v.extend_from_slice(&other.0);
        JsStr::from_units(v)
    }
    /// CanonicalNumericIndexString-like check: is this an array index ("0".."4294967294")?
    pub fn array_index(&self) -> Option<u32> {
        let u = &self.0;
        if u.is_empty() || u.len() > 10 {
            return None;
        }
        if u[0] == b'0' as u16 && u.len() > 1 {
            return None;
        }
        let mut v: u64 = 0;
        for &c in u.iter() {
            if !(b'0' as u16..=b'9' as u16).contains(&c) {
                return None;
            }
            v = v * 10 + (c - b'0' as u16) as u64;
        }
        if v >= 4_294_967_295 {
            return None;
        }
        Some(v as u32)
    }
}

impl PartialOrd for JsStr {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for JsStr {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.iter().cmp(other.0.iter())
    }
}

impl core::fmt::Debug for JsStr {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{:?}", self.to_rust())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SymId(pub u32);

#[derive(Clone, Debug)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(JsStr),
    Sym(SymId),
    BigInt(Rc<crate::bigint::BigInt>),
    Obj(ObjId),
    /// Internal marker: an uninitialized binding (TDZ) or an array hole. Never visible to programs.
    Empty,
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::Str(JsStr::from_str(s))
    }
    pub fn is_undefined(&self) -> bool {
        matches!(self, Value::Undefined)
    }
    pub fn is_nullish(&self) -> bool {
        matches!(self, Value::Undefined | Value::Null)
    }
    pub fn as_obj(&self) -> Option<ObjId> {
        match self {
            Value::Obj(o) => Some(*o),
            _ => None,
        }
    }
    /// ToBoolean (7.1.2).
    pub fn truthy(&self) -> bool {
        match self {
            Value::Undefined | Value::Null | Value::Empty => false,
            Value::Bool(b) => *b,
            Value::Num(n) => !(*n == 0.0 || n.is_nan()),
            Value::Str(s) => !s.is_empty(),
            Value::Sym(_) | Value::Obj(_) => true,
            Value::BigInt(b) => !b.is_zero(),
        }
    }
}

/// A property key: a string or a symbol.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PropKey {
    Str(JsStr),
    Sym(SymId),
}

impl PropKey {
    pub fn from_str(s: &str) -> PropKey {
        PropKey::Str(JsStr::from_str(s))
    }
    pub fn index(i: u32) -> PropKey {
        PropKey::Str(JsStr::from_str(&alloc::format!("{i}")))
    }
    pub fn array_index(&self) -> Option<u32> {
        match self {
            PropKey::Str(s) => s.array_index(),
            _ => None,
        }
    }
    pub fn to_value(&self) -> Value {
        match self {
            PropKey::Str(s) => Value::Str(s.clone()),
            PropKey::Sym(s) => Value::Sym(*s),
        }
    }
}

/// Number::toString(x) for radix 10 (6.1.6.1.20): shortest round-trip digits, spec layout.
pub fn number_to_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if x < 0.0 {
        let mut s = String::from("-");
        s.push_str(&number_to_string(-x));
        return s;
    }
    if x.fract() == 0.0 && x < 1e21 {
        // Integers below 10^21 print all their digits.
        if x < 9_007_199_254_740_992.0 {
            return alloc::format!("{}", x as u64);
        }
    }
    // `{:e}` gives the shortest digits that round-trip: "d.ddddde±n".
    let e = alloc::format!("{:e}", x);
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().unwrap_or(0) + 1;
    let mut s = String::new();
    if k <= n && n <= 21 {
        s.push_str(&digits);
        for _ in 0..(n - k) {
            s.push('0');
        }
    } else if 0 < n && n <= 21 {
        s.push_str(&digits[..n as usize]);
        s.push('.');
        s.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        s.push_str("0.");
        for _ in 0..(-n) {
            s.push('0');
        }
        s.push_str(&digits);
    } else {
        s.push_str(&digits[..1]);
        if k > 1 {
            s.push('.');
            s.push_str(&digits[1..]);
        }
        s.push('e');
        let e = n - 1;
        s.push(if e < 0 { '-' } else { '+' });
        s.push_str(&alloc::format!("{}", e.abs()));
    }
    s
}

/// StringToNumber (7.1.4.1.1): the StringNumericLiteral grammar.
pub fn string_to_number(s: &[u16]) -> f64 {
    let text = String::from_utf16_lossy(s);
    let t = text.trim_matches(|c: char| crate::lexer::is_whitespace(c) || crate::lexer::is_line_terminator(c));
    if t.is_empty() {
        return 0.0;
    }
    let lower = t.as_bytes();
    if lower.len() > 2 && lower[0] == b'0' {
        let radix = match lower[1] {
            b'x' | b'X' => 16,
            b'o' | b'O' => 8,
            b'b' | b'B' => 2,
            _ => 0,
        };
        if radix != 0 {
            let digits = &t[2..];
            if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
                return f64::NAN;
            }
            let mut v = 0.0f64;
            for c in digits.chars() {
                v = v * radix as f64 + c.to_digit(radix).unwrap_or(0) as f64;
            }
            return v;
        }
    }
    let (sign, body) = match t.as_bytes()[0] {
        b'+' => (1.0, &t[1..]),
        b'-' => (-1.0, &t[1..]),
        _ => (1.0, t),
    };
    if body == "Infinity" {
        return sign * f64::INFINITY;
    }
    // StrUnsignedDecimalLiteral: digits [. digits] [e[+-]digits] | . digits [exp]
    let b = body.as_bytes();
    let mut i = 0;
    let mut int_digits = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        int_digits += 1;
    }
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            frac_digits += 1;
        }
    }
    if int_digits + frac_digits == 0 {
        return f64::NAN;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let s = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == s {
            return f64::NAN;
        }
    }
    if i != b.len() {
        return f64::NAN;
    }
    let mut norm = String::new();
    if body.starts_with('.') {
        norm.push('0');
    }
    norm.push_str(body);
    if norm.ends_with('.') {
        norm.push('0');
    }
    let norm = norm.replace(".e", ".0e").replace(".E", ".0E");
    sign * norm.parse::<f64>().unwrap_or(f64::NAN)
}

/// ToInt32 / ToUint32 helpers (7.1.6, 7.1.7).
pub fn to_uint32(n: f64) -> u32 {
    if !n.is_finite() || n == 0.0 {
        return 0;
    }
    let t = n.trunc();
    let m = t.rem_euclid(4_294_967_296.0);
    m as u32
}

pub fn to_int32(n: f64) -> i32 {
    to_uint32(n) as i32
}
