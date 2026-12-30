//! Language values (ECMA-262 6.1): strings are UTF-16, objects live in the heap arena (`ObjId`).

use crate::math::FloatExt;
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, OnceCell};
use core::cmp::Ordering;

/// An immutable UTF-16 string. Long concatenations stay as a tree of their parts until the text is read, so
/// building a string piece by piece does not copy it every time. Short texts keep their units in the header, so
/// most strings are one allocation (part 276).
#[derive(Clone)]
pub struct JsStr(Rc<StrData>);

/// Texts up to this many units live inside the header (`Body::Inline`), and only those: every longer text is
/// `Body::Heap` (equality relies on it). The header stays 48 bytes.
const INLINE: usize = 19;

struct StrData {
    /// The length, or `u32::MAX` for a flat text at least that long (then the length is the one of `flat`).
    len: u32,
    /// The hash of the text, once computed (0 = not yet).
    hash: Cell<u32>,
    body: Body,
}

enum Body {
    /// The units, then zeros.
    Inline([u16; INLINE]),
    Heap {
        flat: OnceCell<Box<[u16]>>,
        /// The two halves, while `flat` is empty. Taken out and put back while read (never held across calls).
        parts: Cell<Option<(JsStr, JsStr)>>,
    },
}

const _: () = assert!(core::mem::size_of::<StrData>() <= 48);

/// Concatenations at least this long are kept as a tree.
const ROPE_MIN: usize = 24;

impl Drop for StrData {
    fn drop(&mut self) {
        // Without recursion, however deep the tree is.
        let Body::Heap { parts, .. } = &mut self.body else { return };
        let Some((a, b)) = parts.get_mut().take() else { return };
        let mut todo = alloc::vec![a, b];
        while let Some(s) = todo.pop() {
            if let Ok(mut d) = Rc::try_unwrap(s.0) {
                if let Body::Heap { parts, .. } = &mut d.body {
                    if let Some((a, b)) = parts.get_mut().take() {
                        todo.push(a);
                        todo.push(b);
                    }
                }
            }
        }
    }
}

/// The engine's fixed texts (names of natives, `typeof` results, descriptor keys …), each made once per machine and
/// shared after (part 272). Only short ASCII texts; past `ATOMS_MAX` new ones are made but not kept.
#[derive(Default)]
pub struct Atoms {
    slots: Vec<Option<JsStr>>,
    n: usize,
    /// The table of names of the compiled prelude, once linked (`link`).
    code: Option<Rc<core::cell::RefCell<crate::compiler::Strings>>>,
}

/// The same hash as `JsStr::hash`, for an ASCII text, so the text comes with it.
fn ascii_hash(s: &str) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for b in s.bytes() {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    crate::hashindex::mix(h as u64).max(1)
}

const ATOMS_MAX: usize = 16_384;
const ATOM_LEN_MAX: usize = 48;

impl Atoms {
    pub fn get(&mut self, s: &str) -> JsStr {
        self.find_or_keep(s)
    }
    /// From now on the names of compiled code (`t`, the prelude's table) and the texts kept here are the same copies
    /// (part 324): a text kept here with a copy in `t` takes that copy, the others go into `t`; later, a text not
    /// kept here is looked for in `t` first, and one made here goes into `t` too.
    pub fn link(&mut self, t: Rc<core::cell::RefCell<crate::compiler::Strings>>) {
        {
            let mut tb = t.borrow_mut();
            for slot in self.slots.iter_mut().flatten() {
                let s = slot.to_rust();
                match crate::compiler::strings_find(&tb, &s) {
                    Some(x) => {
                        x.0.hash.set(slot.0.hash.get());
                        *slot = x;
                    }
                    None => crate::compiler::strings_put(&mut tb, s, slot),
                }
            }
        }
        self.code = Some(t);
    }
    pub fn linked(&self) -> bool {
        self.code.is_some()
    }
    /// The text kept for `s`, without keeping a new one.
    pub fn find(&self, s: &str) -> Option<JsStr> {
        if s.len() > ATOM_LEN_MAX || !s.is_ascii() {
            return None;
        }
        let h = ascii_hash(s);
        let mask = self.slots.len().checked_sub(1)?;
        let mut i = h as usize & mask;
        while let Some(Some(j)) = self.slots.get(i) {
            if j.0.hash.get() == h && j.len() == s.len() && j.units().iter().zip(s.bytes()).all(|(a, b)| *a == b as u16) {
                return Some(j.clone());
            }
            i = (i + 1) & mask;
        }
        self.code.as_ref().and_then(|t| crate::compiler::strings_find(&t.borrow(), s))
    }
    fn find_or_keep(&mut self, s: &str) -> JsStr {
        if s.len() > ATOM_LEN_MAX || !s.is_ascii() {
            return JsStr::from_str(s);
        }
        let h = ascii_hash(s);
        if self.slots.is_empty() {
            self.slots.resize(1024, None);
        }
        let mask = self.slots.len() - 1;
        let mut i = h as usize & mask;
        while let Some(Some(j)) = self.slots.get(i) {
            if j.0.hash.get() == h && j.len() == s.len() && j.units().iter().zip(s.bytes()).all(|(a, b)| *a == b as u16) {
                return j.clone();
            }
            i = (i + 1) & mask;
        }
        // (The copy of the compiled code, when there is one: part 324.)
        let j = match &self.code {
            Some(t) => {
                let found = crate::compiler::strings_find(&t.borrow(), s);
                match found {
                    Some(x) => x,
                    None => {
                        let x = JsStr::from_str(s);
                        crate::compiler::strings_put(&mut t.borrow_mut(), s.into(), &x);
                        x
                    }
                }
            }
            None => JsStr::from_str(s),
        };
        j.0.hash.set(h);
        if self.n >= ATOMS_MAX {
            return j;
        }
        if let Some(slot) = self.slots.get_mut(i) {
            *slot = Some(j.clone());
            self.n += 1;
        }
        if self.n * 2 > self.slots.len() {
            let old = core::mem::take(&mut self.slots);
            self.slots.resize(old.len() * 2, None);
            let mask = self.slots.len() - 1;
            for j in old.into_iter().flatten() {
                let mut i = j.0.hash.get() as usize & mask;
                while let Some(Some(_)) = self.slots.get(i) {
                    i = (i + 1) & mask;
                }
                if let Some(slot) = self.slots.get_mut(i) {
                    *slot = Some(j);
                }
            }
        }
        j
    }
}

impl PartialEq for JsStr {
    #[inline]
    fn eq(&self, o: &JsStr) -> bool {
        if Rc::ptr_eq(&self.0, &o.0) {
            return true;
        }
        let (x, y) = (&*self.0, &*o.0);
        if x.len != y.len {
            return false;
        }
        let (a, b) = (x.hash.get(), y.hash.get());
        if a != b && a != 0 && b != 0 {
            return false;
        }
        x.same_units(y)
    }
}
impl StrData {
    /// The rest of `eq`, once the cheap checks have passed (kept out of the many places `eq` is inlined into).
    #[inline(never)]
    fn same_units(&self, o: &StrData) -> bool {
        match (&self.body, &o.body) {
            // The unused tail is always zero, so the whole arrays can be compared.
            (Body::Inline(p), Body::Inline(q)) => p == q,
            _ => JsStr::units_of(self) == JsStr::units_of(o),
        }
    }
}
impl Eq for JsStr {}

impl JsStr {
    pub fn from_str(s: &str) -> JsStr {
        // UTF-16 never has more units than UTF-8 has bytes.
        if s.len() <= INLINE {
            let mut buf = [0u16; INLINE];
            let mut n = 0;
            if s.is_ascii() {
                for (d, u) in buf.iter_mut().zip(s.bytes()) {
                    *d = u as u16;
                }
                n = s.len();
            } else {
                for (d, u) in buf.iter_mut().zip(s.encode_utf16()) {
                    *d = u;
                    n += 1;
                }
            }
            return JsStr::inline(n, buf);
        }
        let v: Vec<u16> = if s.is_ascii() { s.bytes().map(u16::from).collect() } else { s.encode_utf16().collect() };
        JsStr::from_units(v)
    }
    pub fn from_units(v: Vec<u16>) -> JsStr {
        if v.len() <= INLINE {
            return JsStr::from_slice(&v);
        }
        JsStr::heap(v.into_boxed_slice())
    }
    /// The hash `JsStr::hash` gives the text `u`.
    pub fn hash_of(u: &[u16]) -> u32 {
        let mut h: u32 = 0x811C_9DC5;
        for &c in u {
            h = (h ^ c as u32).wrapping_mul(0x0100_0193);
        }
        crate::hashindex::mix(h as u64).max(1)
    }
    /// `from_slice`, with its hash (`hash_of(u)`) already known.
    pub fn from_slice_hashed(u: &[u16], h: u32) -> JsStr {
        let s = JsStr::from_slice(u);
        s.0.hash.set(h);
        s
    }
    /// A string with a copy of these units.
    pub fn from_slice(u: &[u16]) -> JsStr {
        if u.len() <= INLINE {
            let mut buf = [0u16; INLINE];
            if let Some(d) = buf.get_mut(..u.len()) {
                d.copy_from_slice(u);
            }
            return JsStr::inline(u.len(), buf);
        }
        JsStr::heap(u.into())
    }
    #[inline]
    fn inline(len: usize, buf: [u16; INLINE]) -> JsStr {
        JsStr(Rc::new(StrData { len: len as u32, hash: Cell::new(0), body: Body::Inline(buf) }))
    }
    fn heap(b: Box<[u16]>) -> JsStr {
        let len = u32::try_from(b.len()).unwrap_or(u32::MAX);
        JsStr(Rc::new(StrData { len, hash: Cell::new(0), body: Body::Heap { flat: OnceCell::from(b), parts: Cell::new(None) } }))
    }
    #[inline]
    pub fn units(&self) -> &[u16] {
        JsStr::units_of(&self.0)
    }
    #[inline]
    fn units_of(d: &StrData) -> &[u16] {
        match &d.body {
            Body::Inline(b) => b.get(..d.len as usize).unwrap_or(&[]),
            Body::Heap { flat, .. } => match flat.get() {
                Some(f) => f,
                None => flat.get_or_init(|| JsStr::flatten(d)),
            },
        }
    }
    /// Joins the parts (and lets go of them).
    fn flatten(d: &StrData) -> Box<[u16]> {
        let mut out = Vec::with_capacity(if d.len == u32::MAX { 0 } else { d.len as usize });
        let Body::Heap { parts, .. } = &d.body else { return out.into_boxed_slice() };
        let Some((a, b)) = parts.take() else { return out.into_boxed_slice() };
        let mut todo = alloc::vec![b, a];
        while let Some(s) = todo.pop() {
            match &s.0.body {
                Body::Inline(_) => out.extend_from_slice(s.units()),
                Body::Heap { flat, parts } => {
                    if let Some(f) = flat.get() {
                        out.extend_from_slice(f);
                    } else if let Some((a, b)) = parts.take() {
                        todo.push(b.clone());
                        todo.push(a.clone());
                        parts.set(Some((a, b)));
                    }
                }
            }
        }
        out.into_boxed_slice()
    }
    #[inline]
    pub fn ptr_eq(&self, o: &JsStr) -> bool {
        Rc::ptr_eq(&self.0, &o.0)
    }
    /// A hash of the text (never 0), computed once.
    #[inline]
    pub fn hash(&self) -> u32 {
        let h = self.0.hash.get();
        if h != 0 {
            return h;
        }
        let mut h: u32 = 0x811C_9DC5;
        for &u in self.units() {
            h = (h ^ u as u32).wrapping_mul(0x0100_0193);
        }
        let h = crate::hashindex::mix(h as u64).max(1);
        self.0.hash.set(h);
        h
    }
    #[inline]
    pub fn len(&self) -> usize {
        match self.0.len {
            u32::MAX => self.units().len(),
            n => n as usize,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn to_rust(&self) -> String {
        let u = self.units();
        if u.iter().all(|c| *c < 0x80) {
            let mut out = String::with_capacity(u.len());
            out.extend(u.iter().map(|c| *c as u8 as char));
            return out;
        }
        String::from_utf16_lossy(u)
    }
    pub fn eq_str(&self, s: &str) -> bool {
        // UTF-16 never has more units than UTF-8 has bytes, and as many only for ASCII.
        let n = self.len();
        if n > s.len() {
            return false;
        }
        if n == s.len() {
            return self.units().iter().zip(s.bytes()).all(|(a, b)| b < 0x80 && *a == b as u16);
        }
        self.units().iter().copied().eq(s.encode_utf16())
    }
    pub fn concat(&self, other: &JsStr) -> JsStr {
        if self.is_empty() {
            return other.clone();
        }
        if other.is_empty() {
            return self.clone();
        }
        let len = self.len() + other.len();
        if len >= ROPE_MIN && len < u32::MAX as usize {
            let parts = Cell::new(Some((self.clone(), other.clone())));
            return JsStr(Rc::new(StrData { len: len as u32, hash: Cell::new(0), body: Body::Heap { flat: OnceCell::new(), parts } }));
        }
        if len <= INLINE {
            let (a, b) = (self.units(), other.units());
            let mut buf = [0u16; INLINE];
            if let Some(x) = buf.get_mut(..a.len()) {
                x.copy_from_slice(a);
            }
            if let Some(y) = buf.get_mut(a.len()..len) {
                y.copy_from_slice(b);
            }
            return JsStr::inline(len, buf);
        }
        let mut v = Vec::with_capacity(len);
        v.extend_from_slice(self.units());
        v.extend_from_slice(other.units());
        JsStr::from_units(v)
    }
    /// CanonicalNumericIndexString-like check: is this an array index ("0".."4294967294")?
    #[inline]
    pub fn array_index(&self) -> Option<u32> {
        let n = self.0.len as usize;
        // Up to 10 units is always inline.
        let (1..=10, Body::Inline(b)) = (n, &self.0.body) else { return None };
        let u = b.get(..n)?;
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
        self.units().cmp(other.units())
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
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PropKey {
    Str(JsStr),
    Sym(SymId),
}

impl PropKey {
    pub fn hash(&self) -> u32 {
        match self {
            PropKey::Str(s) => s.hash(),
            PropKey::Sym(s) => crate::hashindex::mix(s.0 as u64 + 1),
        }
    }
    pub fn from_str(s: &str) -> PropKey {
        PropKey::Str(JsStr::from_str(s))
    }
    pub fn index(i: u32) -> PropKey {
        let mut buf = [0u16; 10];
        let (mut at, mut n) = (buf.len(), i);
        loop {
            at -= 1;
            buf[at] = b'0' as u16 + (n % 10) as u16;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        PropKey::Str(JsStr::from_slice(buf.get(at..).unwrap_or(&[])))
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
#[inline]
pub fn to_uint32(n: f64) -> u32 {
    // Below 2^63 the integer part is exact in an i64, and its low bits are the answer.
    if n > -9.2e18 && n < 9.2e18 {
        return n as i64 as u32;
    }
    if !n.is_finite() || n == 0.0 {
        return 0;
    }
    let t = n.trunc();
    let m = t.rem_euclid(4_294_967_296.0);
    m as u32
}

#[inline]
pub fn to_int32(n: f64) -> i32 {
    to_uint32(n) as i32
}
