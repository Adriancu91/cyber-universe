//! Reading and checking a WebAssembly module (core specification 3.0, §3.4 and §5.5).

use super::code::{self, Code};
use super::types::*;
use alloc::collections::BTreeSet;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

pub type Bad<T> = Result<T, String>;

pub fn bad<T>(s: &str) -> Bad<T> {
    Err(s.into())
}

/// Reads bytes one after the other; `at` is never past the end.
#[derive(Clone)]
pub struct Reader<'a> {
    pub b: &'a [u8],
    pub at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Reader { b, at: 0 }
    }
    pub fn done(&self) -> bool {
        self.at >= self.b.len()
    }
    #[inline]
    pub fn u8(&mut self) -> Bad<u8> {
        match self.b.get(self.at) {
            Some(x) => {
                self.at += 1;
                Ok(*x)
            }
            None => bad("unexpected end"),
        }
    }
    pub fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }
    pub fn take(&mut self, n: usize) -> Bad<&'a [u8]> {
        match self.at.checked_add(n).and_then(|e| self.b.get(self.at..e)) {
            Some(s) => {
                self.at += n;
                Ok(s)
            }
            None => bad("unexpected end"),
        }
    }
    fn leb_u(&mut self, bits: u32) -> Bad<u64> {
        let mut v: u64 = 0;
        let mut s = 0;
        loop {
            let b = self.u8()?;
            let left = bits - s;
            if left < 7 && (b & 0x7f) >> left != 0 || left <= 7 && b & 0x80 != 0 {
                return bad(if b & 0x80 != 0 { "integer representation too long" } else { "integer too large" });
            }
            v |= ((b & 0x7f) as u64) << s;
            if b & 0x80 == 0 {
                return Ok(v);
            }
            s += 7;
        }
    }
    fn leb_s(&mut self, bits: u32) -> Bad<i64> {
        let mut v: i64 = 0;
        let mut s = 0;
        loop {
            let b = self.u8()?;
            let left = bits - s;
            if left <= 7 {
                if b & 0x80 != 0 {
                    return bad("integer representation too long");
                }
                // The bits that do not fit must repeat the sign.
                let rest = ((b << 1) as i8) >> 1 >> (left - 1);
                if rest != 0 && rest != -1 {
                    return bad("integer too large");
                }
            }
            v |= ((b & 0x7f) as i64) << s;
            s += 7;
            if b & 0x80 == 0 {
                if s < 64 && b & 0x40 != 0 {
                    v |= -1i64 << s;
                }
                return Ok(v);
            }
        }
    }
    #[inline]
    pub fn u32(&mut self) -> Bad<u32> {
        if let Some(&b) = self.b.get(self.at) {
            if b < 0x80 {
                self.at += 1;
                return Ok(b as u32);
            }
        }
        self.leb_u(32).map(|v| v as u32)
    }
    pub fn u64(&mut self) -> Bad<u64> {
        self.leb_u(64)
    }
    pub fn i32(&mut self) -> Bad<i32> {
        self.leb_s(32).map(|v| v as i32)
    }
    pub fn i64(&mut self) -> Bad<i64> {
        self.leb_s(64)
    }
    pub fn i33(&mut self) -> Bad<i64> {
        self.leb_s(33)
    }
    pub fn name(&mut self) -> Bad<String> {
        let n = self.u32()? as usize;
        let s = self.take(n)?;
        match core::str::from_utf8(s) {
            Ok(s) => Ok(s.into()),
            Err(_) => bad("malformed UTF-8 encoding"),
        }
    }
    /// How many things follow: never more than the bytes left.
    pub fn count(&mut self) -> Bad<usize> {
        let n = self.u32()? as usize;
        if n > self.b.len() - self.at {
            return bad("length out of bounds");
        }
        Ok(n)
    }

    /// A heap type; `f` gives the number of a type by its index in the module.
    pub fn heap(&mut self, f: &dyn Fn(u32) -> Option<u32>) -> Bad<Heap> {
        let v = self.i33()?;
        if v >= 0 {
            return match f(v as u32) {
                Some(i) => Ok(Heap::Idx(i)),
                None => bad("unknown type"),
            };
        }
        match heap_code((v & 0x7f) as u8) {
            Some(h) if v >= -64 => Ok(h),
            _ => bad("malformed heap type"),
        }
    }
    pub fn vt(&mut self, f: &dyn Fn(u32) -> Option<u32>) -> Bad<VT> {
        let b = self.u8()?;
        Ok(match b {
            0x7f => VT::I32,
            0x7e => VT::I64,
            0x7d => VT::F32,
            0x7c => VT::F64,
            0x7b => VT::V128,
            0x63 => VT::Ref { null: true, heap: self.heap(f)? },
            0x64 => VT::Ref { null: false, heap: self.heap(f)? },
            b => match heap_code(b) {
                Some(heap) => VT::Ref { null: true, heap },
                None => return bad("malformed value type"),
            },
        })
    }
    pub fn ref_type(&mut self, f: &dyn Fn(u32) -> Option<u32>) -> Bad<VT> {
        match self.vt(f)? {
            t @ VT::Ref { .. } => Ok(t),
            _ => bad("malformed reference type"),
        }
    }
    fn limits(&mut self, memory: bool) -> Bad<Limits> {
        let flag = self.u8()?;
        if flag & 2 != 0 && memory {
            return bad("shared memory is not supported yet");
        }
        if flag & !5 != 0 {
            return bad("malformed limits flags");
        }
        let is64 = flag & 4 != 0;
        let num = |r: &mut Self| if is64 { r.u64() } else { r.u32().map(|v| v as u64) };
        let min = num(self)?;
        let max = if flag & 1 != 0 { Some(num(self)?) } else { None };
        if max.is_some_and(|m| m < min) {
            return bad("size minimum must not be greater than maximum");
        }
        if memory && min.max(max.unwrap_or(0)) > if is64 { 1 << 48 } else { 65536 } {
            return bad("memory size must be at most 65536 pages (4GiB)");
        }
        Ok(Limits { min, max, is64 })
    }
}

fn heap_code(b: u8) -> Option<Heap> {
    Some(match b {
        0x70 => Heap::Func,
        0x6f => Heap::Extern,
        0x6e => Heap::Any,
        0x6d => Heap::Eq,
        0x6c => Heap::I31,
        0x6b => Heap::Struct,
        0x6a => Heap::Array,
        0x69 => Heap::Exn,
        0x71 => Heap::None,
        0x73 => Heap::NoFunc,
        0x72 => Heap::NoExtern,
        0x74 => Heap::NoExn,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Limits {
    pub min: u64,
    pub max: Option<u64>,
    pub is64: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TableType {
    pub elem: VT,
    pub limits: Limits,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GlobalType {
    pub ty: VT,
    pub mutable: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum What {
    Func(u32),
    Table(TableType),
    Memory(Limits),
    Global(GlobalType),
    Tag(u32),
}

pub struct Import {
    pub module: String,
    pub name: String,
    pub what: What,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Out {
    Func,
    Table,
    Memory,
    Global,
    Tag,
}

impl Out {
    pub fn name(self) -> &'static str {
        match self {
            Out::Func => "function",
            Out::Table => "table",
            Out::Memory => "memory",
            Out::Global => "global",
            Out::Tag => "tag",
        }
    }
}

/// One step of a constant expression.
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Put(u128),
    Global(u32),
    Func(u32),
    I31,
    Math(u8),
}

pub type Expr = Vec<Step>;

pub enum Items {
    Funcs(Vec<u32>),
    Exprs(Vec<Expr>),
}

impl Items {
    pub fn len(&self) -> usize {
        match self {
            Items::Funcs(f) => f.len(),
            Items::Exprs(f) => f.len(),
        }
    }
}

/// When a segment is put in its place: at the start, when asked, or never.
pub enum Mode {
    Active(u32, Expr),
    Passive,
    Declared,
}

pub struct Elem {
    pub ty: VT,
    pub mode: Mode,
    pub items: Items,
}

pub struct Data {
    pub mode: Mode,
    pub bytes: Rc<[u8]>,
}

#[derive(Default)]
pub struct Module {
    /// The numbers (`Types`) of its types.
    pub types: Vec<u32>,
    pub imports: Vec<Import>,
    /// The type of each function, the imported ones first.
    pub funcs: Vec<u32>,
    pub imported_funcs: usize,
    pub tables: Vec<TableType>,
    pub table_init: Vec<Option<Expr>>,
    pub memories: Vec<Limits>,
    pub globals: Vec<GlobalType>,
    pub global_init: Vec<Expr>,
    /// Which globals are seen from outside (imported or exported): they live in an object of their own.
    pub global_open: Vec<bool>,
    pub tags: Vec<u32>,
    pub exports: Vec<(String, Out, u32)>,
    pub start: Option<u32>,
    pub elems: Vec<Elem>,
    pub datas: Vec<Data>,
    pub data_count: Option<u32>,
    pub code: Vec<Rc<Code>>,
    pub custom: Vec<(String, Vec<u8>)>,
    /// Functions that `ref.func` may name.
    pub declared: BTreeSet<u32>,
}

impl Module {
    pub fn read(bytes: &[u8], types: &mut Types) -> Bad<Module> {
        let mut m = Module::default();
        let mut r = Reader::new(bytes);
        if r.take(4).ok() != Some(b"\0asm") {
            return bad("magic header not detected");
        }
        if r.take(4).ok() != Some(&[1, 0, 0, 0]) {
            return bad("unknown binary version");
        }
        let mut last = 0;
        let mut funcs: Vec<u32> = Vec::new();
        let mut bodies: Vec<&[u8]> = Vec::new();
        while !r.done() {
            let id = r.u8()?;
            let n = r.u32()? as usize;
            let mut s = Reader::new(r.take(n)?);
            if id == 0 {
                let name = s.name()?;
                m.custom.push((name, s.b[s.at..].to_vec()));
                continue;
            }
            // The order of the sections: the tags stand after the memories, the count of data before the code.
            let order = match id {
                1..=5 => id,
                13 => 6,
                6..=9 => id + 1,
                12 => 11,
                10 | 11 => id + 2,
                _ => return bad("malformed section id"),
            };
            if order <= last {
                return bad("unexpected content after last section");
            }
            last = order;
            match id {
                1 => m.read_types(&mut s, types)?,
                2 => {
                    for _ in 0..s.count()? {
                        let (module, name) = (s.name()?, s.name()?);
                        let what = m.what(&mut s, types)?;
                        match what {
                            What::Func(t) => m.funcs.push(t),
                            What::Table(t) => {
                                m.tables.push(t);
                                m.table_init.push(None);
                            }
                            What::Memory(l) => m.memories.push(l),
                            What::Global(g) => {
                                m.globals.push(g);
                                m.global_open.push(true);
                            }
                            What::Tag(t) => m.tags.push(t),
                        }
                        m.imports.push(Import { module, name, what });
                    }
                }
                3 => {
                    for _ in 0..s.count()? {
                        let t = m.func_type(&mut s, types)?;
                        funcs.push(t);
                    }
                }
                4 => {
                    let imported = m.table_init.len();
                    for _ in 0..s.count()? {
                        let init = if s.peek() == Some(0x40) {
                            s.at += 1;
                            if s.u8()? != 0 {
                                return bad("malformed table");
                            }
                            true
                        } else {
                            false
                        };
                        let t = m.table_type(&mut s)?;
                        // (Functions named here belong to the module: their types are not all known yet.)
                        m.tables.push(t);
                        let e = if init {
                            let all = m.funcs.iter().chain(&funcs).copied().collect::<Vec<u32>>();
                            Some(m.expr(&mut s, t.elem, types, &all)?)
                        } else if t.elem.has_default() {
                            None
                        } else {
                            return bad("type mismatch: a table of this type needs a first value");
                        };
                        m.table_init.push(e);
                    }
                    let _ = imported;
                }
                5 => {
                    for _ in 0..s.count()? {
                        let l = s.limits(true)?;
                        m.memories.push(l);
                    }
                }
                13 => {
                    for _ in 0..s.count()? {
                        let t = m.tag_type(&mut s, types)?;
                        m.tags.push(t);
                    }
                }
                6 => {
                    let all = m.funcs.iter().chain(&funcs).copied().collect::<Vec<u32>>();
                    for _ in 0..s.count()? {
                        let g = m.global_type(&mut s)?;
                        let e = m.expr(&mut s, g.ty, types, &all)?;
                        m.globals.push(g);
                        m.global_open.push(false);
                        m.global_init.push(e);
                    }
                }
                7 => {
                    let mut seen = BTreeSet::new();
                    for _ in 0..s.count()? {
                        let name = s.name()?;
                        let k = s.u8()?;
                        let i = s.u32()?;
                        let (out, most, msg) = match k {
                            0 => (Out::Func, m.funcs.len() + funcs.len(), "unknown function"),
                            1 => (Out::Table, m.tables.len(), "unknown table"),
                            2 => (Out::Memory, m.memories.len(), "unknown memory"),
                            3 => (Out::Global, m.globals.len(), "unknown global"),
                            4 => (Out::Tag, m.tags.len(), "unknown tag"),
                            _ => return bad("malformed export kind"),
                        };
                        if i as usize >= most {
                            return bad(msg);
                        }
                        if !seen.insert(name.clone()) {
                            return bad("duplicate export name");
                        }
                        if k == 3 {
                            m.global_open[i as usize] = true;
                        }
                        if k == 0 {
                            m.declared.insert(i);
                        }
                        m.exports.push((name, out, i));
                    }
                }
                8 => {
                    let i = s.u32()?;
                    let t = m.funcs.iter().chain(&funcs).nth(i as usize);
                    match t.and_then(|t| types.func_type(*t)) {
                        Some(t) if t.params.is_empty() && t.results.is_empty() => m.start = Some(i),
                        Some(_) => return bad("start function"),
                        None => return bad("unknown function"),
                    }
                }
                9 => {
                    let all = m.funcs.iter().chain(&funcs).copied().collect::<Vec<u32>>();
                    for _ in 0..s.count()? {
                        let e = m.elem(&mut s, types, &all)?;
                        m.elems.push(e);
                    }
                }
                12 => m.data_count = Some(s.u32()?),
                10 => {
                    for _ in 0..s.count()? {
                        let n = s.u32()? as usize;
                        bodies.push(s.take(n)?);
                    }
                }
                _ => {
                    for _ in 0..s.count()? {
                        let flag = s.u32()?;
                        let mem = match flag {
                            0 => Some(0),
                            1 => None,
                            2 => Some(s.u32()?),
                            _ => return bad("malformed data segment flag"),
                        };
                        let mode = match mem {
                            Some(i) => {
                                let Some(l) = m.memories.get(i as usize) else { return bad("unknown memory") };
                                let t = if l.is64 { VT::I64 } else { VT::I32 };
                                let all = m.funcs.iter().chain(&funcs).copied().collect::<Vec<u32>>();
                                Mode::Active(i, m.expr(&mut s, t, types, &all)?)
                            }
                            None => Mode::Passive,
                        };
                        let n = s.u32()? as usize;
                        m.datas.push(Data { mode, bytes: s.take(n)?.into() });
                    }
                }
            }
            if !s.done() {
                return bad("section size mismatch");
            }
        }
        if funcs.len() != bodies.len() {
            return bad("function and code section have inconsistent lengths");
        }
        if m.data_count.is_some_and(|n| n as usize != m.datas.len()) {
            return bad("data count and data section have inconsistent lengths");
        }
        m.imported_funcs = m.funcs.len();
        m.funcs.append(&mut funcs);
        let mut code = Vec::with_capacity(bodies.len());
        let mut maker = code::Maker::new(&m, types);
        for (i, b) in bodies.iter().enumerate() {
            let at = m.imported_funcs + i;
            code.push(Rc::new(maker.function(m.funcs[at], b).map_err(|e| alloc::format!("{e} (in function #{at})"))?));
        }
        m.code = code;
        Ok(m)
    }

    pub fn known(&self, i: u32) -> Option<u32> {
        self.types.get(i as usize).copied()
    }

    fn read_types(&mut self, s: &mut Reader, types: &mut Types) -> Bad<()> {
        for _ in 0..s.count()? {
            let start = self.types.len() as u32;
            let n = if s.peek() == Some(0x4e) {
                s.at += 1;
                s.count()? as u32
            } else {
                1
            };
            let mut group = Vec::with_capacity(n as usize);
            // Inside a group the numbers are still those of the module.
            let f = |i: u32| (i < start + n).then_some(i);
            for k in 0..n {
                let mut head = s.u8()?;
                let (mut last, mut sup) = (true, None);
                if head == 0x50 || head == 0x4f {
                    last = head == 0x4f;
                    let n = s.count()?;
                    if n > 1 {
                        return bad("sub type can have only one super type");
                    }
                    if n == 1 {
                        let x = s.u32()?;
                        if x >= start + k {
                            return bad("unknown type");
                        }
                        sup = Some(x);
                    }
                    head = s.u8()?;
                }
                let field = |s: &mut Reader| -> Bad<Field> {
                    let (ty, pack) = match s.peek() {
                        Some(0x78) => (VT::I32, 8),
                        Some(0x77) => (VT::I32, 16),
                        _ => (VT::Bot, 0),
                    };
                    let ty = if pack != 0 {
                        s.at += 1;
                        ty
                    } else {
                        s.vt(&f)?
                    };
                    let mutable = match s.u8()? {
                        0 => false,
                        1 => true,
                        _ => return bad("malformed mutability"),
                    };
                    Ok(Field { ty, pack, mutable })
                };
                let comp = match head {
                    0x60 => {
                        let mut t = FuncType::default();
                        for _ in 0..s.count()? {
                            t.params.push(s.vt(&f)?);
                        }
                        for _ in 0..s.count()? {
                            t.results.push(s.vt(&f)?);
                        }
                        Comp::Func(Rc::new(t))
                    }
                    0x5f => {
                        let mut l = Vec::new();
                        for _ in 0..s.count()? {
                            l.push(field(s)?);
                        }
                        Comp::Struct(l.into())
                    }
                    0x5e => Comp::Array(field(s)?),
                    _ => return bad("malformed type"),
                };
                group.push(SubType { last, sup, comp });
            }
            let base = types.group(&self.types, &group);
            for k in 0..n {
                self.types.push(base + k);
            }
            for k in 0..n {
                let Some(t) = types.all.get((base + k) as usize) else { continue };
                let Some(up) = t.sup.and_then(|u| types.all.get(u as usize)) else { continue };
                if up.last || !types.sub_comp(&t.comp, &up.comp) {
                    return bad("sub type does not match its super type");
                }
            }
        }
        Ok(())
    }

    fn func_type(&self, s: &mut Reader, types: &Types) -> Bad<u32> {
        let t = s.u32()?;
        match self.known(t) {
            Some(t) if types.func_type(t).is_some() => Ok(t),
            _ => bad("unknown type"),
        }
    }

    fn tag_type(&self, s: &mut Reader, types: &Types) -> Bad<u32> {
        if s.u8()? != 0 {
            return bad("malformed tag attribute");
        }
        let t = self.func_type(s, types)?;
        if types.func_type(t).is_some_and(|t| !t.results.is_empty()) {
            return bad("non-empty tag result type");
        }
        Ok(t)
    }

    fn table_type(&self, s: &mut Reader) -> Bad<TableType> {
        let elem = s.ref_type(&|i| self.known(i))?;
        let limits = s.limits(false)?;
        Ok(TableType { elem, limits })
    }

    fn global_type(&self, s: &mut Reader) -> Bad<GlobalType> {
        let ty = s.vt(&|i| self.known(i))?;
        let mutable = match s.u8()? {
            0 => false,
            1 => true,
            _ => return bad("malformed mutability"),
        };
        Ok(GlobalType { ty, mutable })
    }

    fn what(&self, s: &mut Reader, types: &Types) -> Bad<What> {
        Ok(match s.u8()? {
            0 => What::Func(self.func_type(s, types)?),
            1 => What::Table(self.table_type(s)?),
            2 => What::Memory(s.limits(true)?),
            3 => What::Global(self.global_type(s)?),
            4 => What::Tag(self.tag_type(s, types)?),
            _ => return bad("malformed import kind"),
        })
    }

    fn elem(&mut self, s: &mut Reader, types: &Types, funcs: &[u32]) -> Bad<Elem> {
        let flag = s.u32()?;
        if flag > 7 {
            return bad("malformed elements segment kind");
        }
        let table = if flag & 1 != 0 {
            None
        } else if flag & 2 != 0 {
            Some(s.u32()?)
        } else {
            Some(0)
        };
        let mode = match table {
            Some(t) => {
                let Some(tt) = self.tables.get(t as usize).copied() else { return bad("unknown table") };
                Mode::Active(t, self.expr(s, if tt.limits.is64 { VT::I64 } else { VT::I32 }, types, funcs)?)
            }
            None if flag & 2 != 0 => Mode::Declared,
            None => Mode::Passive,
        };
        let mut ty = if flag & 4 != 0 { FUNCREF } else { VT::Ref { null: false, heap: Heap::Func } };
        if flag & 3 != 0 {
            if flag & 4 != 0 {
                ty = s.ref_type(&|i| self.known(i))?;
            } else if s.u8()? != 0 {
                return bad("malformed element kind");
            }
        }
        if let Mode::Active(t, _) = &mode {
            let tt = self.tables[*t as usize];
            if !types.sub(ty, tt.elem) {
                return bad("type mismatch");
            }
        }
        let n = s.count()?;
        let items = if flag & 4 != 0 {
            let mut l = Vec::with_capacity(n);
            for _ in 0..n {
                l.push(self.expr(s, ty, types, funcs)?);
            }
            Items::Exprs(l)
        } else {
            let mut l = Vec::with_capacity(n);
            for _ in 0..n {
                let f = s.u32()?;
                if f as usize >= funcs.len() {
                    return bad("unknown function");
                }
                self.declared.insert(f);
                l.push(f);
            }
            Items::Funcs(l)
        };
        Ok(Elem { ty, mode, items })
    }

    /// A constant expression of type `want` (§3.3.10). `funcs`: the types of all functions of the module.
    fn expr(&mut self, s: &mut Reader, want: VT, types: &Types, funcs: &[u32]) -> Bad<Expr> {
        let mut out = Vec::new();
        let mut st: Vec<VT> = Vec::new();
        loop {
            match s.u8()? {
                0x0b => break,
                0x41 => {
                    out.push(Step::Put(s.i32()? as u32 as u128));
                    st.push(VT::I32);
                }
                0x42 => {
                    out.push(Step::Put(s.i64()? as u64 as u128));
                    st.push(VT::I64);
                }
                0x43 => {
                    let b = s.take(4)?;
                    out.push(Step::Put(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u128));
                    st.push(VT::F32);
                }
                0x44 => {
                    let mut x = [0; 8];
                    x.copy_from_slice(s.take(8)?);
                    out.push(Step::Put(u64::from_le_bytes(x) as u128));
                    st.push(VT::F64);
                }
                0x23 => {
                    let i = s.u32()?;
                    match self.globals.get(i as usize) {
                        Some(g) if !g.mutable => {
                            out.push(Step::Global(i));
                            st.push(g.ty);
                        }
                        Some(_) => return bad("constant expression required"),
                        None => return bad("unknown global"),
                    }
                }
                0xd0 => {
                    let heap = s.heap(&|i| self.known(i))?;
                    out.push(Step::Put(0));
                    st.push(VT::Ref { null: true, heap });
                }
                0xd2 => {
                    let i = s.u32()?;
                    let Some(t) = funcs.get(i as usize) else { return bad("unknown function") };
                    self.declared.insert(i);
                    out.push(Step::Func(i));
                    st.push(VT::Ref { null: false, heap: Heap::Idx(*t) });
                }
                op @ (0x6a..=0x6c | 0x7c..=0x7e) => {
                    let t = if op < 0x70 { VT::I32 } else { VT::I64 };
                    if st.pop() != Some(t) || st.pop() != Some(t) {
                        return bad("type mismatch");
                    }
                    out.push(Step::Math(op));
                    st.push(t);
                }
                0xfb => match s.u32()? {
                    28 => {
                        if st.pop() != Some(VT::I32) {
                            return bad("type mismatch");
                        }
                        out.push(Step::I31);
                        st.push(VT::Ref { null: false, heap: Heap::I31 });
                    }
                    _ => return bad("garbage-collected objects are not supported yet"),
                },
                0xfd => {
                    if s.u32()? != 12 {
                        return bad("constant expression required");
                    }
                    let mut x = [0; 16];
                    x.copy_from_slice(s.take(16)?);
                    out.push(Step::Put(u128::from_le_bytes(x)));
                    st.push(VT::V128);
                }
                op if super::code::is_op(op) => return bad("constant expression required"),
                _ => return bad("illegal opcode"),
            }
        }
        match st[..] {
            [t] if types.sub(t, want) => Ok(out),
            _ => bad("type mismatch"),
        }
    }
}
