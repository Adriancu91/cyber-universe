//! Types of WebAssembly (core specification 3.0, §2.3, §3.1): value, reference, function, struct and array types,
//! recursive groups, and which type fits in the place of which.
//!
//! Types with an index are kept once for the whole engine (`Types`): equal groups get the same numbers, so two
//! modules can compare their types by number.

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Heap {
    Func,
    Extern,
    Any,
    Eq,
    I31,
    Struct,
    Array,
    Exn,
    None,
    NoFunc,
    NoExtern,
    NoExn,
    /// A type of `Types`, by number.
    Idx(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum VT {
    I32,
    I64,
    F32,
    F64,
    V128,
    Ref { null: bool, heap: Heap },
    /// Fits everywhere: what comes off the stack in code that is never reached.
    Bot,
}

pub const FUNCREF: VT = VT::Ref { null: true, heap: Heap::Func };
pub const EXTERNREF: VT = VT::Ref { null: true, heap: Heap::Extern };

impl VT {
    pub fn is_ref(self) -> bool {
        matches!(self, VT::Ref { .. } | VT::Bot)
    }
    pub fn is_num(self) -> bool {
        !matches!(self, VT::Ref { .. })
    }
    /// Has it a value to start with (a number, or a reference that may be null)?
    pub fn has_default(self) -> bool {
        !matches!(self, VT::Ref { null: false, .. })
    }
    pub fn name(self) -> String {
        match self {
            VT::I32 => "i32".into(),
            VT::I64 => "i64".into(),
            VT::F32 => "f32".into(),
            VT::F64 => "f64".into(),
            VT::V128 => "v128".into(),
            VT::Bot => "?".into(),
            VT::Ref { null: true, heap: Heap::Func } => "funcref".into(),
            VT::Ref { null: true, heap: Heap::Extern } => "externref".into(),
            VT::Ref { null, heap } => {
                let h = alloc::format!("{heap:?}").to_lowercase();
                if null { alloc::format!("(ref null {h})") } else { alloc::format!("(ref {h})") }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Field {
    /// The type of the value; `pack` = 8 or 16 for the small kinds (then `ty` is i32).
    pub ty: VT,
    pub pack: u8,
    pub mutable: bool,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct FuncType {
    pub params: Vec<VT>,
    pub results: Vec<VT>,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Comp {
    Func(Rc<FuncType>),
    Struct(Rc<[Field]>),
    Array(Field),
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct SubType {
    pub last: bool,
    pub sup: Option<u32>,
    pub comp: Comp,
}

/// Marks a number inside a group that is counted from the start of the group.
const REL: u32 = 0x8000_0000;

#[derive(Default)]
pub struct Types {
    pub all: Vec<SubType>,
    groups: BTreeMap<Vec<SubType>, u32>,
}

fn map_heap(h: Heap, f: &dyn Fn(u32) -> u32) -> Heap {
    match h {
        Heap::Idx(i) => Heap::Idx(f(i)),
        h => h,
    }
}

fn map_vt(t: VT, f: &dyn Fn(u32) -> u32) -> VT {
    match t {
        VT::Ref { null, heap } => VT::Ref { null, heap: map_heap(heap, f) },
        t => t,
    }
}

fn map_sub(s: &SubType, f: &dyn Fn(u32) -> u32) -> SubType {
    let field = |x: &Field| Field { ty: map_vt(x.ty, f), ..*x };
    let comp = match &s.comp {
        Comp::Func(t) => Comp::Func(Rc::new(FuncType { params: t.params.iter().map(|t| map_vt(*t, f)).collect(), results: t.results.iter().map(|t| map_vt(*t, f)).collect() })),
        Comp::Struct(l) => Comp::Struct(l.iter().map(field).collect()),
        Comp::Array(x) => Comp::Array(field(x)),
    };
    SubType { last: s.last, sup: s.sup.map(f), comp }
}

impl Types {
    /// Takes in a recursive group of a module: `known` = the numbers of the types before it. Numbers in `group` are
    /// those of the module. Returns the number of its first type.
    pub fn group(&mut self, known: &[u32], group: &[SubType]) -> u32 {
        let start = known.len() as u32;
        let rel = |i: u32| if i >= start { REL | (i - start) } else { known.get(i as usize).copied().unwrap_or(0) };
        let key: Vec<SubType> = group.iter().map(|s| map_sub(s, &rel)).collect();
        if let Some(b) = self.groups.get(&key) {
            return *b;
        }
        let base = self.all.len() as u32;
        let abs = |i: u32| if i & REL != 0 { base + (i & !REL) } else { i };
        self.all.extend(key.iter().map(|s| map_sub(s, &abs)));
        self.groups.insert(key, base);
        base
    }

    /// The number of a plain function type.
    pub fn func(&mut self, t: FuncType) -> u32 {
        self.group(&[], &[SubType { last: true, sup: None, comp: Comp::Func(Rc::new(t)) }])
    }

    pub fn func_type(&self, i: u32) -> Option<&Rc<FuncType>> {
        match self.all.get(i as usize).map(|s| &s.comp) {
            Some(Comp::Func(t)) => Some(t),
            _ => None,
        }
    }

    /// Is type `a` the type `b` or one made from it?
    pub fn sub_idx(&self, mut a: u32, b: u32) -> bool {
        for _ in 0..64 {
            if a == b {
                return true;
            }
            match self.all.get(a as usize).and_then(|s| s.sup) {
                Some(s) => a = s,
                None => return false,
            }
        }
        false
    }

    pub fn sub_heap(&self, a: Heap, b: Heap) -> bool {
        use Heap::*;
        if a == b {
            return true;
        }
        match (a, b) {
            (Idx(x), Idx(y)) => self.sub_idx(x, y),
            (Idx(x), b) => match self.all.get(x as usize).map(|s| &s.comp) {
                Some(Comp::Func(_)) => b == Func,
                Some(Comp::Struct(_)) => matches!(b, Struct | Eq | Any),
                Some(Comp::Array(_)) => matches!(b, Array | Eq | Any),
                Option::None => false,
            },
            (None, Idx(y)) => !matches!(self.all.get(y as usize).map(|s| &s.comp), Some(Comp::Func(_))),
            (NoFunc, Idx(y)) => self.func_type(y).is_some(),
            (None, Any | Eq | I31 | Struct | Array) => true,
            (NoFunc, Func) | (NoExtern, Extern) | (NoExn, Exn) => true,
            (Eq | I31 | Struct | Array, Any) | (I31 | Struct | Array, Eq) => true,
            _ => false,
        }
    }

    /// Does a value of type `a` fit where `b` is asked for?
    pub fn sub(&self, a: VT, b: VT) -> bool {
        match (a, b) {
            (VT::Bot, _) => true,
            (VT::Ref { null: n, heap: h }, VT::Ref { null: m, heap: k }) => (m || !n) && self.sub_heap(h, k),
            _ => a == b,
        }
    }

    /// May a type with the parts `a` be made from one with the parts `b`?
    pub fn sub_comp(&self, a: &Comp, b: &Comp) -> bool {
        let field = |x: &Field, y: &Field| x.mutable == y.mutable && x.pack == y.pack && if x.mutable { x.ty == y.ty } else { self.sub(x.ty, y.ty) };
        match (a, b) {
            (Comp::Func(x), Comp::Func(y)) => {
                x.params.len() == y.params.len()
                    && x.results.len() == y.results.len()
                    && x.params.iter().zip(&y.params).all(|(p, q)| self.sub(*q, *p))
                    && x.results.iter().zip(&y.results).all(|(p, q)| self.sub(*p, *q))
            }
            (Comp::Struct(x), Comp::Struct(y)) => x.len() >= y.len() && x.iter().zip(y.iter()).all(|(p, q)| field(p, q)),
            (Comp::Array(x), Comp::Array(y)) => field(x, y),
            _ => false,
        }
    }
}
