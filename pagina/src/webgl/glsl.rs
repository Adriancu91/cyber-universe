//! The compiler of GLSL ES 1.00 and 3.00: reads the tokens once, checks the types and writes the instructions of run.rs.
//! Written after "The OpenGL ES Shading Language", versions 1.00 and 3.00.

use super::lex::{self, T, Tok, Wrong};
use super::run::{self, Bi, Dim, Ins, Level, Reg, TEX_ARGS, TexOp, Un};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Base {
    F,
    I,
    U,
    B,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Samp {
    pub dim: Dim,
    pub base: Base,
    pub shadow: bool,
}

#[derive(PartialEq, Debug)]
pub struct Struct {
    pub name: Rc<str>,
    pub members: Vec<(Rc<str>, Ty)>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Ty {
    Void,
    /// Columns and rows: 1 × 1 a number, 1 × n a vector.
    Num(Base, u8, u8),
    Sampler(Samp),
    Array(Rc<Ty>, u32),
    Struct(Rc<Struct>),
}

pub const FLOAT: Ty = Ty::Num(Base::F, 1, 1);
const INT: Ty = Ty::Num(Base::I, 1, 1);
const BOOL: Ty = Ty::Num(Base::B, 1, 1);
const fn vecf(n: u8) -> Ty {
    Ty::Num(Base::F, 1, n)
}

impl Ty {
    /// How many registers it takes.
    pub fn size(&self) -> u32 {
        match self {
            Ty::Void => 0,
            Ty::Num(_, c, r) => *c as u32 * *r as u32,
            Ty::Sampler(_) => 1,
            Ty::Array(t, n) => t.size().saturating_mul(*n),
            Ty::Struct(s) => s.members.iter().fold(0u32, |a, m| a.saturating_add(m.1.size())),
        }
    }
    fn name(&self) -> String {
        let b = |b: &Base| ["float", "int", "uint", "bool"][*b as usize];
        match self {
            Ty::Void => "void".into(),
            Ty::Num(x, 1, 1) => b(x).into(),
            Ty::Num(x, 1, n) => format!("{}vec{n}", ["", "i", "u", "b"][*x as usize]),
            Ty::Num(_, c, r) if c == r => format!("mat{c}"),
            Ty::Num(_, c, r) => format!("mat{c}x{r}"),
            Ty::Sampler(_) => "sampler".into(),
            Ty::Array(t, n) => format!("{}[{n}]", t.name()),
            Ty::Struct(s) => s.name.to_string(),
        }
    }
    fn has_sampler(&self) -> bool {
        match self {
            Ty::Sampler(_) => true,
            Ty::Array(t, _) => t.has_sampler(),
            Ty::Struct(s) => s.members.iter().any(|m| m.1.has_sampler()),
            _ => false,
        }
    }
    fn has_array(&self) -> bool {
        match self {
            Ty::Array(..) => true,
            Ty::Struct(s) => s.members.iter().any(|m| m.1.has_array()),
            _ => false,
        }
    }
}

// The registers of a program stand in three rows until it is finished; the two top bits say in which.
const CONST: u32 = 1 << 30;
const UNIFORM: u32 = 2 << 30;
const ROW: u32 = 3 << 30;

#[derive(Clone, Debug)]
pub struct Global {
    pub name: Rc<str>,
    pub ty: Ty,
    pub reg: Reg,
    pub location: Option<u32>,
    pub flat: bool,
    /// Reached from `main`.
    pub used: bool,
    pub kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Plain,
    Uniform,
    /// `attribute`, or `in` of a vertex shader; `varying` or `in` of a fragment shader.
    In,
    Out,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub name: Rc<str>,
    /// Members are called `instance.x` in the program but `Name.x` outside; with no instance, just `x`.
    pub instance: Option<Rc<str>>,
    pub array: Option<u32>,
    pub ty: Ty,
    /// For each member (and everything in it): is it `row_major`.
    pub row_major: Vec<bool>,
    pub reg: Reg,
    pub used: bool,
}

/// Where the built-in variables are.
#[derive(Clone, Copy, Default, Debug)]
pub struct Own {
    pub position: Reg,
    pub point_size: Reg,
    pub frag_coord: Reg,
    pub front: Reg,
    pub point_coord: Reg,
    pub frag_color: Reg,
    pub frag_data: Reg,
    pub frag_depth: Reg,
    pub vertex_id: Reg,
    pub instance_id: Reg,
    pub depth_range: Reg,
}

pub struct Shader {
    pub version: u32,
    pub program: run::Program,
    /// The numbers the registers begin with: (first register, bits).
    pub consts: (Reg, Vec<u32>),
    pub globals: Vec<Global>,
    pub blocks: Vec<Block>,
    pub own: Own,
    pub discards: bool,
    pub uses_depth: bool,
    pub uses_color: bool,
    pub uses_data: bool,
    pub uses_point_size: bool,
}

/// What the context can do.
#[derive(Clone)]
pub struct Setting<'a> {
    pub fragment: bool,
    pub webgl2: bool,
    pub extensions: &'a [&'a str],
    pub draw_buffers: u32,
}

#[derive(Clone)]
enum Place {
    Regs(Vec<Reg>),
    /// (start of the variable, register with the offset, the places after it)
    Far(Reg, Reg, Vec<u32>),
}

#[derive(Clone)]
struct Val {
    ty: Ty,
    at: Place,
    /// May be assigned: the level it was declared at, and the number of the variable.
    var: Option<u32>,
    /// What it was when it was read, when something has changed it since.
    early: Option<Vec<Reg>>,
}

struct Function {
    name: Rc<str>,
    ret: Ty,
    params: Vec<Param>,
    ret_reg: Reg,
    code: Option<Vec<Ins>>,
    uses: Vec<u32>,
    calls: Vec<u32>,
}

#[derive(Clone)]
struct Param {
    ty: Ty,
    reg: Reg,
    get: bool,
    give: bool,
}

#[derive(Clone)]
enum Name {
    Var { ty: Ty, regs: Vec<Reg>, level: u32, write: bool, global: Option<u32> },
    Struct(Rc<Struct>),
    Block(u32),
}

type Res<X> = Result<X, Wrong>;

#[derive(Default, Clone)]
struct Qual {
    constant: bool,
    kind: Option<Kind>,
    /// `attribute`, `varying`
    old: Option<bool>,
    inout: bool,
    flat: bool,
    precision: bool,
    location: Option<u32>,
    row_major: Option<bool>,
    any: bool,
}

struct C<'a> {
    toks: Vec<Tok>,
    at: usize,
    set: Setting<'a>,
    version: u32,
    extensions: Vec<String>,
    code: Vec<Ins>,
    next: Reg,
    top: Reg,
    consts: Vec<u32>,
    known: BTreeMap<u32, u32>,
    uniforms: u32,
    tex: Vec<TexOp>,
    scopes: Vec<BTreeMap<Rc<str>, Name>>,
    functions: Vec<Function>,
    globals: Vec<Global>,
    blocks: Vec<Block>,
    own: Own,
    /// Every body of an `if`, a loop, a function … has its own level: what was declared in the level of now may be written
    /// without asking which lanes are on.
    level: u32,
    levels: u32,
    depth: u32,
    uses: Vec<u32>,
    calls: Vec<u32>,
    /// The function being read: what it gives back, and where.
    ret: (Ty, Reg),
    loops: u32,
    switches: u32,
    float_precision: Vec<bool>,
    discards: bool,
    init: Vec<Ins>,
    /// The instructions before this place write to things that last: nothing may change where they write.
    sealed: usize,
    /// The variables that are read or written at a place known only when the program runs: first register, how many.
    far: Vec<(Reg, u32)>,
}

const PRECISIONS: &[&str] = &["highp", "mediump", "lowp"];
/// Words that no program may use as a name.
const RESERVED: &[&str] = &[
    "attribute", "const", "uniform", "varying", "break", "continue", "do", "for", "while", "if", "else", "in", "out", "inout", "true", "false", "lowp", "mediump", "highp", "precision", "invariant", "discard", "return", "struct", "asm", "class", "union",
    "enum", "typedef", "template", "this", "goto", "default", "inline", "noinline", "volatile", "public", "static", "extern", "external", "interface", "long", "short", "double", "half", "fixed", "unsigned", "input", "output", "sizeof", "cast", "namespace",
    "using", "packed", "switch", "superp", "hvec2", "hvec3", "hvec4", "dvec2", "dvec3", "dvec4", "fvec2", "fvec3", "fvec4",
];
const MOST_CODE: usize = 400_000;
const MOST_REGS: u32 = 200_000;
const DEEPEST: u32 = 100;

fn basic(name: &str, v3: bool) -> Option<Ty> {
    use Base::*;
    let s = |dim, base, shadow| Ty::Sampler(Samp { dim, base, shadow });
    Some(match name {
        "void" => Ty::Void,
        "float" => FLOAT,
        "int" => INT,
        "bool" => BOOL,
        "vec2" => vecf(2),
        "vec3" => vecf(3),
        "vec4" => vecf(4),
        "ivec2" => Ty::Num(I, 1, 2),
        "ivec3" => Ty::Num(I, 1, 3),
        "ivec4" => Ty::Num(I, 1, 4),
        "bvec2" => Ty::Num(B, 1, 2),
        "bvec3" => Ty::Num(B, 1, 3),
        "bvec4" => Ty::Num(B, 1, 4),
        "mat2" => Ty::Num(F, 2, 2),
        "mat3" => Ty::Num(F, 3, 3),
        "mat4" => Ty::Num(F, 4, 4),
        "sampler2D" => s(Dim::D2, F, false),
        "samplerCube" => s(Dim::Cube, F, false),
        _ if !v3 => return None,
        "uint" => Ty::Num(U, 1, 1),
        "uvec2" => Ty::Num(U, 1, 2),
        "uvec3" => Ty::Num(U, 1, 3),
        "uvec4" => Ty::Num(U, 1, 4),
        "mat2x2" => Ty::Num(F, 2, 2),
        "mat2x3" => Ty::Num(F, 2, 3),
        "mat2x4" => Ty::Num(F, 2, 4),
        "mat3x2" => Ty::Num(F, 3, 2),
        "mat3x3" => Ty::Num(F, 3, 3),
        "mat3x4" => Ty::Num(F, 3, 4),
        "mat4x2" => Ty::Num(F, 4, 2),
        "mat4x3" => Ty::Num(F, 4, 3),
        "mat4x4" => Ty::Num(F, 4, 4),
        "sampler3D" => s(Dim::D3, F, false),
        "sampler2DArray" => s(Dim::Layers, F, false),
        "sampler2DShadow" => s(Dim::D2, F, true),
        "samplerCubeShadow" => s(Dim::Cube, F, true),
        "sampler2DArrayShadow" => s(Dim::Layers, F, true),
        "isampler2D" => s(Dim::D2, I, false),
        "isampler3D" => s(Dim::D3, I, false),
        "isamplerCube" => s(Dim::Cube, I, false),
        "isampler2DArray" => s(Dim::Layers, I, false),
        "usampler2D" => s(Dim::D2, U, false),
        "usampler3D" => s(Dim::D3, U, false),
        "usamplerCube" => s(Dim::Cube, U, false),
        "usampler2DArray" => s(Dim::Layers, U, false),
        _ => return None,
    })
}

/// Compiles; a mistake comes back as the text of the info log.
pub fn compile(src: &str, set: Setting) -> Result<Shader, String> {
    let log = |(line, text): Wrong| format!("ERROR: 0:{line}: {text}\n");
    let s = lex::read(src, set.extensions).map_err(log)?;
    if s.version == 300 && !set.webgl2 {
        return Err("ERROR: 0:1: 'version' : version 300 es needs WebGL 2\n".into());
    }
    let mut c = C {
        toks: s.toks,
        at: 0,
        version: s.version,
        extensions: s.extensions,
        code: Vec::new(),
        next: 0,
        top: 0,
        consts: Vec::new(),
        known: BTreeMap::new(),
        uniforms: 0,
        tex: Vec::new(),
        scopes: vec![BTreeMap::new(), BTreeMap::new()],
        functions: Vec::new(),
        globals: Vec::new(),
        blocks: Vec::new(),
        own: Own::default(),
        level: 0,
        levels: 0,
        depth: 0,
        uses: Vec::new(),
        calls: Vec::new(),
        ret: (Ty::Void, 0),
        loops: 0,
        switches: 0,
        float_precision: vec![!set.fragment],
        discards: false,
        init: Vec::new(),
        sealed: 0,
        far: Vec::new(),
        set,
    };
    c.built_in();
    while c.peek() != &T::End {
        c.external().map_err(log)?;
    }
    c.finish().map_err(log)
}

impl C<'_> {
    // ---- tokens

    fn peek(&self) -> &T {
        self.toks.get(self.at).map_or(&T::End, |t| &t.t)
    }
    fn peek2(&self, n: usize) -> &T {
        self.toks.get(self.at + n).map_or(&T::End, |t| &t.t)
    }
    fn line(&self) -> u32 {
        self.toks.get(self.at.min(self.toks.len().saturating_sub(1))).map_or(0, |t| t.line)
    }
    fn wrong<X>(&self, t: impl Into<String>) -> Res<X> {
        Err((self.line(), t.into()))
    }
    fn shown(&self) -> String {
        match self.peek() {
            T::Id(s) => s.to_string(),
            T::Int(i) => i.to_string(),
            T::Uint(i) => i.to_string(),
            T::Float(i) => i.to_string(),
            T::Op(o) => o.to_string(),
            T::End => "end of the program".into(),
        }
    }
    fn is(&self, op: &str) -> bool {
        matches!(self.peek(), T::Op(o) if *o == op)
    }
    fn word(&self, w: &str) -> bool {
        matches!(self.peek(), T::Id(o) if &**o == w)
    }
    fn eat(&mut self, op: &str) -> bool {
        let y = self.is(op);
        self.at += y as usize;
        y
    }
    fn eat_word(&mut self, w: &str) -> bool {
        let y = self.word(w);
        self.at += y as usize;
        y
    }
    fn need(&mut self, op: &str) -> Res<()> {
        if self.eat(op) { Ok(()) } else { self.wrong(format!("'{}' : syntax error, '{op}' expected", self.shown())) }
    }
    fn ident(&mut self) -> Res<Rc<str>> {
        let T::Id(n) = self.peek().clone() else { return self.wrong(format!("'{}' : syntax error, a name expected", self.shown())) };
        if RESERVED.contains(&&*n) || basic(&n, self.version == 300).is_some() {
            return self.wrong(format!("'{n}' : syntax error, this word is reserved"));
        }
        self.at += 1;
        Ok(n)
    }
    /// A name given by the program itself.
    fn new_name(&mut self) -> Res<Rc<str>> {
        let n = self.ident()?;
        if n.starts_with("gl_") || n.starts_with("webgl_") || n.starts_with("_webgl_") {
            return self.wrong(format!("'{n}' : this name is reserved"));
        }
        if n.len() > if self.set.webgl2 { 1024 } else { 256 } {
            return self.wrong("the name is too long");
        }
        Ok(n)
    }

    // ---- registers and instructions

    fn room(&mut self, n: u32) -> Res<Reg> {
        let r = self.next;
        self.next = self.next.saturating_add(n);
        self.top = self.top.max(self.next);
        if self.next > MOST_REGS { self.wrong("the program needs too many variables") } else { Ok(r) }
    }
    fn k(&mut self, bits: u32) -> Reg {
        if let Some(r) = self.known.get(&bits) {
            return CONST | r;
        }
        let i = self.consts.len() as u32;
        self.consts.push(bits);
        self.known.insert(bits, i);
        CONST | i
    }
    fn kf(&mut self, x: f32) -> Reg {
        self.k(x.to_bits())
    }
    fn value(&self, r: Reg) -> Option<u32> {
        (r & ROW == CONST).then(|| self.consts.get((r & !ROW) as usize).copied()).flatten()
    }
    fn emit(&mut self, i: Ins) {
        if self.code.len() < MOST_CODE {
            self.code.push(i);
        }
    }
    fn u(&mut self, op: Un, a: Reg) -> Res<Reg> {
        if let Some(v) = self.value(a) {
            let r = if matches!(op, Un::Dfdx | Un::Dfdy) { 0 } else { run::unary(op, &[v; run::W])[0] };
            return Ok(self.k(r));
        }
        let d = self.room(1)?;
        self.emit(Ins::U(op, d, a));
        Ok(d)
    }
    fn b(&mut self, op: Bi, a: Reg, b: Reg) -> Res<Reg> {
        let (x, y) = (self.value(a), self.value(b));
        if let (Some(x), Some(y)) = (x, y) {
            let r = run::binary(op, &[x; run::W], &[y; run::W])[0];
            return Ok(self.k(r));
        }
        const ONE: u32 = 0x3f80_0000;
        match op {
            Bi::FMul if y == Some(ONE) => return Ok(a),
            Bi::FMul if x == Some(ONE) => return Ok(b),
            Bi::FAdd if y == Some(0x8000_0000) => return Ok(a),
            Bi::IAdd if y == Some(0) => return Ok(a),
            Bi::IAdd if x == Some(0) => return Ok(b),
            Bi::And if x == Some(u32::MAX) => return Ok(b),
            _ => {}
        }
        let d = self.room(1)?;
        self.emit(Ins::B(op, d, a, b));
        Ok(d)
    }
    /// `a + b`, where at least one of them is used only here: a product made just now becomes `p * q + c`, in its place.
    fn add(&mut self, a: Reg, b: Reg) -> Res<Reg> {
        let from = self.code.len().saturating_sub(8).max(self.sealed);
        for (d, c) in [(b, a), (a, b)] {
            if d == c {
                break;
            }
            let Some(i) = (from..self.code.len()).rev().find(|i| made(&self.code[*i]) == Some(d)) else { continue };
            let Ins::B(Bi::FMul, _, p, q) = self.code[i] else { continue };
            if self.code[i + 1..].iter().all(|x| made(x).is_some_and(|m| m != c) && !reads(x).contains(&d)) {
                self.code[i] = Ins::Mad(d, p, q, c);
                return Ok(d);
            }
        }
        self.b(Bi::FAdd, a, b)
    }
    fn sel(&mut self, c: Reg, a: Reg, b: Reg) -> Res<Reg> {
        if let Some(v) = self.value(c) {
            return Ok(if v != 0 { a } else { b });
        }
        if a == b {
            return Ok(a);
        }
        let d = self.room(1)?;
        self.emit(Ins::Sel(d, c, a, b));
        Ok(d)
    }
    /// Copies in a row of new registers.
    fn row(&mut self, from: &[Reg]) -> Res<Reg> {
        let d = self.room(from.len() as u32)?;
        for (i, r) in from.iter().enumerate() {
            self.emit(Ins::Mov(d + i as u32, *r));
        }
        Ok(d)
    }
    fn in_a_row(&mut self, r: &[Reg]) -> Res<Reg> {
        match r.first() {
            Some(f) if r.iter().enumerate().all(|(i, x)| *x == f.wrapping_add(i as u32)) => Ok(*f),
            _ if !r.is_empty() && r.iter().all(|x| self.value(*x).is_some()) => {
                let f = self.consts.len() as u32;
                for x in r {
                    let v = self.value(*x).unwrap_or(0);
                    self.consts.push(v);
                }
                Ok(CONST | f)
            }
            _ => self.row(r),
        }
    }
    /// The registers that hold the value.
    fn load(&mut self, v: &Val) -> Res<Vec<Reg>> {
        if let Some(r) = &v.early {
            return Ok(r.clone());
        }
        match &v.at {
            Place::Regs(r) => Ok(r.clone()),
            Place::Far(base, off, sel) => {
                let mut out = Vec::with_capacity(sel.len());
                for s in sel {
                    let d = self.room(1)?;
                    self.emit(Ins::Load(d, base + s, *off));
                    out.push(d);
                }
                Ok(out)
            }
        }
    }
    fn temp(&self, ty: Ty, r: Vec<Reg>) -> Val {
        Val { ty, at: Place::Regs(r), var: None, early: None }
    }
    /// Puts `src` in the registers `dst`; `sure` = whatever the lanes that are off have there does not matter.
    fn put(&mut self, dst: &[Reg], src: &[Reg], sure: bool) -> Res<()> {
        let n = src.len();
        if sure && n > 0 && self.code.len() >= n {
            // The last instructions made just these numbers: let them write to the right place at once.
            let from = self.code.len() - n;
            let fine = from >= self.sealed
                && (0..n).all(|i| {
                    made(&self.code[from + i]) == Some(src[i])
                        && (i + 1..n).all(|j| src[i] != src[j] && !matches!(self.code[from + j], Ins::Load(..)) && !reads(&self.code[from + j]).iter().any(|r| *r == src[i] || *r == dst[i]))
                });
            if fine {
                for i in 0..n {
                    remake(&mut self.code[from + i], dst[i]);
                }
                self.sealed = self.code.len();
                return Ok(());
            }
        }
        let crossed = (0..n).any(|i| (i + 1..n).any(|j| src[j] == dst[i]));
        let kept: Vec<Reg>;
        let src = if crossed {
            let r = self.row(src)?;
            kept = (0..n as u32).map(|i| r + i).collect();
            &kept
        } else {
            src
        };
        for (d, s) in dst.iter().zip(src) {
            if d != s {
                self.emit(if sure { Ins::Mov(*d, *s) } else { Ins::MovOn(*d, *s) });
            }
        }
        self.sealed = self.code.len();
        Ok(())
    }
    fn store(&mut self, to: &Val, src: &[Reg]) -> Res<()> {
        match &to.at {
            Place::Regs(r) => {
                let sure = to.var == Some(self.level);
                self.put(&r.clone(), src, sure)
            }
            Place::Far(base, off, sel) => {
                for (s, v) in sel.clone().iter().zip(src) {
                    self.emit(Ins::Store(base + s, *off, *v));
                }
                self.sealed = self.code.len();
                Ok(())
            }
        }
    }
    /// Puts instructions before the one at `at`, which is in the expression being read.
    fn slip_in(&mut self, at: usize, more: &[Ins]) {
        let n = more.len() as u32;
        for i in self.code[at..].iter_mut() {
            match i {
                Ins::If(_, t) | Ins::Else(t) | Ins::Test(_, t) | Ins::Back(t) if *t as usize >= at => *t += n,
                _ => {}
            }
        }
        self.code.splice(at..at, more.iter().copied());
        self.sealed = self.code.len();
    }
    /// Has anything that lasts been written since `at`?
    fn wrote(&self, at: usize) -> bool {
        self.sealed > at || self.code[at..].iter().any(|i| matches!(i, Ins::Store(..) | Ins::Call(_) | Ins::If(..)))
    }
    /// The registers as they were at `at`, if something has written to them since.
    fn as_before(&mut self, regs: Vec<Reg>, at: usize) -> Res<Vec<Reg>> {
        if !self.wrote(at) || regs.iter().all(|r| r & ROW != 0) {
            return Ok(regs);
        }
        let d = self.room(regs.len() as u32)?;
        let copies: Vec<Ins> = regs.iter().enumerate().map(|(i, r)| Ins::Mov(d + i as u32, *r)).collect();
        self.slip_in(at, &copies);
        Ok((0..regs.len() as u32).map(|i| d + i).collect())
    }

    // ---- names

    fn find(&self, n: &str) -> Option<&Name> {
        self.scopes.iter().rev().find_map(|s| s.get(n))
    }
    fn declare(&mut self, n: &Rc<str>, what: Name) -> Res<()> {
        let k = self.scopes.len() - 1;
        if self.scopes[k].contains_key(n) {
            return self.wrong(format!("'{n}' : redefinition"));
        }
        self.scopes[k].insert(n.clone(), what);
        Ok(())
    }
    fn global(&mut self, name: &str, ty: Ty, reg: Reg, kind: Kind, write: bool) {
        let id = self.globals.len() as u32;
        let regs = (0..ty.size()).map(|i| reg + i).collect();
        self.globals.push(Global { name: name.into(), ty: ty.clone(), reg, location: None, flat: false, used: false, kind });
        self.scopes[0].insert(name.into(), Name::Var { ty, regs, level: u32::MAX, write, global: Some(id) });
    }
    fn built_in(&mut self) {
        let v3 = self.version == 300;
        let mut at = 0;
        fn own(c: &mut C, at: &mut u32, name: &str, ty: Ty, write: bool) -> Reg {
            let r = *at;
            *at += ty.size();
            c.global(name, ty, r, Kind::Plain, write);
            r
        }
        if self.set.fragment {
            self.own.frag_coord = own(self, &mut at, "gl_FragCoord", vecf(4), false);
            self.own.front = own(self, &mut at, "gl_FrontFacing", BOOL, false);
            self.own.point_coord = own(self, &mut at, "gl_PointCoord", vecf(2), false);
            if !v3 {
                self.own.frag_color = own(self, &mut at, "gl_FragColor", vecf(4), true);
                let n = if self.extensions.iter().any(|e| e == "GL_EXT_draw_buffers") { self.set.draw_buffers } else { 1 };
                self.own.frag_data = own(self, &mut at, "gl_FragData", Ty::Array(Rc::new(vecf(4)), n), true);
                at += 4 * (self.set.draw_buffers - n);
            }
            let name = if v3 { "gl_FragDepth" } else { "gl_FragDepthEXT" };
            if v3 || self.extensions.iter().any(|e| e == "GL_EXT_frag_depth") {
                self.own.frag_depth = own(self, &mut at, name, FLOAT, true);
            }
        } else {
            self.own.position = own(self, &mut at, "gl_Position", vecf(4), true);
            self.own.point_size = own(self, &mut at, "gl_PointSize", FLOAT, true);
            if v3 {
                self.own.vertex_id = own(self, &mut at, "gl_VertexID", INT, false);
                self.own.instance_id = own(self, &mut at, "gl_InstanceID", INT, false);
            }
        }
        self.next = at;
        self.top = at;
        let range = Ty::Struct(Rc::new(Struct { name: "gl_DepthRangeParameters".into(), members: vec![("near".into(), FLOAT), ("far".into(), FLOAT), ("diff".into(), FLOAT)] }));
        self.own.depth_range = UNIFORM;
        self.uniforms = 3;
        self.global("gl_DepthRange", range, UNIFORM, Kind::Plain, false);
        for (n, v) in super::LIMITS {
            let r = self.k(*v as u32);
            self.scopes[0].insert((*n).into(), Name::Var { ty: INT, regs: vec![r], level: u32::MAX, write: false, global: None });
        }
    }

    // ---- declarations

    fn qualifiers(&mut self) -> Res<Qual> {
        let mut q = Qual::default();
        loop {
            let T::Id(w) = self.peek().clone() else { break };
            let v3 = self.version == 300;
            match &*w {
                "const" => q.constant = true,
                "attribute" if !v3 => {
                    if self.set.fragment {
                        return self.wrong("'attribute' : only in vertex shaders");
                    }
                    q.kind = Some(Kind::In);
                    q.old = Some(false);
                }
                "varying" if !v3 => {
                    q.kind = Some(if self.set.fragment { Kind::In } else { Kind::Out });
                    q.old = Some(true);
                }
                "uniform" => q.kind = Some(Kind::Uniform),
                "in" => q.kind = Some(Kind::In),
                "out" => q.kind = Some(Kind::Out),
                "inout" => {
                    q.kind = Some(Kind::Out);
                    q.inout = true;
                }
                "centroid" | "smooth" if v3 => {}
                "flat" if v3 => q.flat = true,
                "invariant" => {}
                "highp" | "mediump" | "lowp" => q.precision = true,
                "layout" if v3 => {
                    self.at += 1;
                    self.need("(")?;
                    loop {
                        let T::Id(k) = self.peek().clone() else { return self.wrong("'layout' : syntax error") };
                        self.at += 1;
                        match &*k {
                            "location" => {
                                self.need("=")?;
                                let n = match self.peek() {
                                    T::Int(n) => *n as u32,
                                    T::Uint(n) => *n,
                                    _ => return self.wrong("'location' : a whole number expected"),
                                };
                                self.at += 1;
                                q.location = Some(n);
                            }
                            "row_major" => q.row_major = Some(true),
                            "column_major" => q.row_major = Some(false),
                            "std140" | "shared" | "packed" => {}
                            _ => return self.wrong(format!("'{k}' : not a layout")),
                        }
                        if !self.eat(",") {
                            break;
                        }
                    }
                    if !self.is(")") {
                        return self.wrong("'layout' : syntax error");
                    }
                }
                _ => break,
            }
            q.any = true;
            self.at += 1;
        }
        Ok(q)
    }

    /// The type at this place, without the sizes after it; `None` = there is no type here.
    fn type_here(&mut self, precise: bool) -> Res<Option<Ty>> {
        let T::Id(w) = self.peek().clone() else { return Ok(None) };
        if &*w == "struct" {
            return self.structure().map(Some);
        }
        if let Some(t) = basic(&w, self.version == 300) {
            self.at += 1;
            if matches!(t, Ty::Num(Base::F, ..)) && !precise && !self.float_precision.last().copied().unwrap_or(true) && !self.is("(") {
                return self.wrong(format!("'{w}' : No precision specified for (float)"));
            }
            return Ok(Some(t));
        }
        if let Some(Name::Struct(s)) = self.find(&w) {
            let t = Ty::Struct(s.clone());
            self.at += 1;
            return Ok(Some(t));
        }
        Ok(None)
    }
    fn type_needed(&mut self, precise: bool) -> Res<Ty> {
        match self.type_here(precise)? {
            Some(t) => Ok(t),
            None => self.wrong(format!("'{}' : syntax error, a type expected", self.shown())),
        }
    }
    /// `[n]`…: the sizes, the outer one first.
    fn sizes(&mut self, mut t: Ty) -> Res<Ty> {
        let mut n = Vec::new();
        while self.eat("[") {
            let v = self.constant_int()?;
            if v <= 0 {
                return self.wrong("the size of an array must be more than 0");
            }
            self.need("]")?;
            n.push(v as u32);
        }
        if n.len() > 1 || (!n.is_empty() && matches!(t, Ty::Array(..))) {
            return self.wrong("arrays of arrays are not in this version of the language");
        }
        for v in n.into_iter().rev() {
            t = Ty::Array(Rc::new(t), v);
        }
        if t.size() > MOST_REGS { self.wrong("the array is too large") } else { Ok(t) }
    }
    fn constant_int(&mut self) -> Res<i32> {
        let v = self.ternary()?;
        let r = self.load(&v)?;
        match (&v.ty, r.first().and_then(|r| self.value(*r))) {
            (Ty::Num(Base::I | Base::U, 1, 1), Some(n)) => Ok(n as i32),
            _ => self.wrong("a constant whole number expected"),
        }
    }
    fn structure(&mut self) -> Res<Ty> {
        self.at += 1;
        let name = if self.is("{") { "".into() } else { self.new_name()? };
        self.need("{")?;
        let mut members: Vec<(Rc<str>, Ty)> = Vec::new();
        while !self.eat("}") {
            let q = self.qualifiers()?;
            if q.kind.is_some() || q.constant {
                return self.wrong("a member of a struct has no such word");
            }
            let t = self.type_needed(q.precision)?;
            if t == Ty::Void {
                return self.wrong("'void' : not for a member");
            }
            let t = self.sizes(t)?;
            loop {
                let n = self.new_name()?;
                let t = self.sizes(t.clone())?;
                if members.iter().any(|m| m.0 == n) {
                    return self.wrong(format!("'{n}' : redefinition"));
                }
                members.push((n, t));
                if !self.eat(",") {
                    break;
                }
            }
            self.need(";")?;
        }
        if members.is_empty() {
            return self.wrong("a struct needs members");
        }
        let s = Rc::new(Struct { name: name.clone(), members });
        if s.members.iter().fold(0u32, |a, m| a.saturating_add(m.1.size())) > MOST_REGS {
            return self.wrong("the struct is too large");
        }
        if !name.is_empty() {
            self.declare(&name, Name::Struct(s.clone()))?;
        }
        Ok(Ty::Struct(s))
    }

    fn precision(&mut self) -> Res<()> {
        self.at += 1;
        let T::Id(p) = self.peek().clone() else { return self.wrong("'precision' : syntax error") };
        if !PRECISIONS.contains(&&*p) {
            return self.wrong(format!("'{p}' : not a precision"));
        }
        self.at += 1;
        let T::Id(t) = self.peek().clone() else { return self.wrong("'precision' : syntax error") };
        match basic(&t, self.version == 300) {
            Some(Ty::Num(Base::F, 1, 1)) => {
                if let Some(l) = self.float_precision.last_mut() {
                    *l = true;
                }
            }
            Some(Ty::Num(Base::I, 1, 1) | Ty::Sampler(_)) => {}
            _ => return self.wrong(format!("'{t}' : has no precision")),
        }
        self.at += 1;
        self.need(";")
    }

    fn external(&mut self) -> Res<()> {
        if self.eat(";") {
            return Ok(());
        }
        if self.word("precision") {
            return self.precision();
        }
        if self.word("invariant") && matches!(self.peek2(1), T::Id(_)) && matches!(self.peek2(2), T::Op(";" | ",")) {
            loop {
                self.at += 1;
                let n = self.ident()?;
                if self.find(&n).is_none() {
                    return self.wrong(format!("'{n}' : undeclared identifier"));
                }
                if !self.is(",") {
                    break;
                }
            }
            return self.need(";");
        }
        let q = self.qualifiers()?;
        if self.version == 300 && self.is(";") && q.row_major.is_some() {
            self.at += 1;
            return Ok(());
        }
        if q.kind == Some(Kind::Uniform) && self.version == 300 {
            if self.eat(";") {
                return Ok(());
            }
            if matches!(self.peek(), T::Id(_)) && self.peek2(1) == &T::Op("{") && !self.word("struct") {
                return self.block(&q);
            }
        }
        let t = self.type_needed(q.precision)?;
        if self.eat(";") {
            return Ok(());
        }
        let t = self.sizes(t)?;
        if let (T::Id(_), T::Op("(")) = (self.peek(), self.peek2(1)) {
            if q.kind.is_some() {
                return self.wrong("a function has no such word");
            }
            return self.function(t);
        }
        loop {
            self.variable(&q, t.clone())?;
            if !self.eat(",") {
                break;
            }
        }
        self.need(";")
    }

    /// One variable of a declaration, from its name on.
    fn variable(&mut self, q: &Qual, t: Ty) -> Res<()> {
        let global = self.scopes.len() == 2;
        if t == Ty::Void {
            return self.wrong("'void' : a variable cannot be void");
        }
        let n = self.new_name()?;
        // An array may take its size from what it is made of.
        let open = self.version == 300 && self.is("[") && self.peek2(1) == &T::Op("]");
        let mut t = if open {
            self.at += 2;
            t
        } else {
            self.sizes(t)?
        };
        if q.precision && matches!(t, Ty::Struct(_)) || q.precision && matches!(t, Ty::Num(Base::B, ..)) {
            return self.wrong("this type has no precision");
        }
        if t.has_sampler() && q.kind != Some(Kind::Uniform) {
            return self.wrong(format!("'{n}' : a sampler must be a uniform"));
        }
        if let Some(kind) = q.kind {
            if !global {
                return self.wrong(format!("'{n}' : only outside functions"));
            }
            if self.version == 100 && kind != Kind::Uniform && q.old.is_none() {
                return self.wrong(format!("'{n}' : 'in' and 'out' need version 300 es"));
            }
            if self.is("=") {
                return self.wrong(format!("'{n}' : cannot have a value here"));
            }
            self.check_global(&n, q, kind, &t)?;
            let size = t.size();
            let reg = if kind == Kind::Uniform {
                let r = self.uniforms;
                self.uniforms = self.uniforms.saturating_add(size);
                if self.uniforms > MOST_REGS {
                    return self.wrong("too many uniforms");
                }
                UNIFORM | r
            } else {
                self.room(size)?
            };
            let id = self.globals.len() as u32;
            let write = kind == Kind::Out;
            self.globals.push(Global { name: n.clone(), ty: t.clone(), reg, location: q.location, flat: q.flat, used: false, kind });
            let regs = (0..size).map(|i| reg + i).collect();
            return self.declare(&n, Name::Var { ty: t, regs, level: u32::MAX, write, global: Some(id) });
        }
        // (The value is read before the name exists.)
        let mark = self.code.len();
        let place = if open || q.constant { None } else { Some(self.room(t.size())?) };
        let value = if self.eat("=") {
            let v = self.assignment()?;
            let fits = if open { matches!(&v.ty, Ty::Array(e, _) if **e == t) } else { v.ty == t };
            if !fits {
                return self.wrong(format!("'=' : cannot convert from '{}' to '{}'", v.ty.name(), t.name()));
            }
            t = v.ty.clone();
            Some(self.load(&v)?)
        } else {
            if open {
                return self.wrong(format!("'{n}' : the array has no size"));
            }
            None
        };
        if self.version == 100 && value.is_some() && t.has_array() {
            return self.wrong(format!("'{n}' : arrays cannot have a first value in this version"));
        }
        if q.constant {
            let Some(v) = value else { return self.wrong(format!("'{n}' : a constant needs a value")) };
            if v.iter().all(|r| self.value(*r).is_some()) {
                let regs = if t.has_array() {
                    let f = self.in_a_row(&v)?;
                    (0..t.size()).map(|i| f + i).collect()
                } else {
                    v
                };
                return self.declare(&n, Name::Var { ty: t, regs, level: u32::MAX, write: false, global: None });
            }
            return self.wrong(format!("'=' : assigning non-constant to 'const {}'", t.name()));
        }
        let r = match place {
            Some(r) => r,
            None => self.room(t.size())?,
        };
        let regs: Vec<Reg> = (0..t.size()).map(|i| r + i).collect();
        let v = match value {
            Some(v) => v,
            None => vec![self.k(0); regs.len()],
        };
        self.put(&regs, &v, true)?;
        // What the value needed on its way is free again.
        self.next = r + t.size();
        if global {
            if self.version == 300 && self.code[mark..].iter().any(|i| !matches!(i, Ins::Mov(_, a) if a & ROW == CONST)) {
                return self.wrong(format!("'{n}' : the first value of a global must be constant"));
            }
            let code = self.code.split_off(mark);
            self.sealed = 0;
            self.init.extend(code);
        }
        let level = if global { u32::MAX } else { self.level };
        self.declare(&n, Name::Var { ty: t, regs, level, write: true, global: None })
    }
    fn check_global(&mut self, n: &str, q: &Qual, kind: Kind, t: &Ty) -> Res<()> {
        let f = self.set.fragment;
        if kind == Kind::Uniform {
            return Ok(());
        }
        let (mut b, mut array) = (t, false);
        if let Ty::Array(e, _) = b {
            array = true;
            b = e;
        }
        let whole = match b {
            Ty::Num(Base::B, ..) | Ty::Sampler(_) | Ty::Void | Ty::Array(..) => return self.wrong(format!("'{n}' : this type cannot pass between shaders")),
            Ty::Num(Base::I | Base::U, ..) => true,
            Ty::Struct(s) => {
                if self.version == 100 || (kind == Kind::In) != f {
                    return self.wrong(format!("'{n}' : a struct cannot stand here"));
                }
                s.members.iter().any(|m| matches!(m.1, Ty::Num(Base::I | Base::U, ..)))
            }
            _ => false,
        };
        let passing = (kind == Kind::In) == f;
        if !passing && array && kind == Kind::In {
            return self.wrong(format!("'{n}' : an attribute cannot be an array"));
        }
        if self.version == 100 && whole {
            return self.wrong(format!("'{n}' : must be made of float"));
        }
        if passing && whole && !q.flat {
            return self.wrong(format!("'{n}' : must be 'flat'"));
        }
        if passing && q.location.is_some() {
            return self.wrong(format!("'{n}' : cannot have a location"));
        }
        if !passing && kind == Kind::Out && matches!(b, Ty::Num(_, c, _) if *c > 1) {
            return self.wrong(format!("'{n}' : cannot be a matrix"));
        }
        Ok(())
    }

    fn block(&mut self, q: &Qual) -> Res<()> {
        let name = self.new_name()?;
        self.need("{")?;
        let major = q.row_major.unwrap_or(false);
        let (mut members, mut row_major): (Vec<(Rc<str>, Ty)>, Vec<bool>) = (Vec::new(), Vec::new());
        while !self.eat("}") {
            let q = self.qualifiers()?;
            let t = self.type_needed(q.precision)?;
            let t = self.sizes(t)?;
            if t.has_sampler() || t == Ty::Void {
                return self.wrong("this type cannot stand in a block");
            }
            loop {
                let n = self.new_name()?;
                let t = self.sizes(t.clone())?;
                if members.iter().any(|m| m.0 == n) {
                    return self.wrong(format!("'{n}' : redefinition"));
                }
                members.push((n, t));
                row_major.push(q.row_major.unwrap_or(major));
                if !self.eat(",") {
                    break;
                }
            }
            self.need(";")?;
        }
        if members.is_empty() {
            return self.wrong("a block needs members");
        }
        let ty = Ty::Struct(Rc::new(Struct { name: name.clone(), members }));
        let (mut instance, mut array) = (None, None);
        if !self.is(";") {
            instance = Some(self.new_name()?);
            if let Ty::Array(_, n) = self.sizes(ty.clone())? {
                array = Some(n);
            }
        }
        self.need(";")?;
        if self.blocks.iter().any(|b| b.name == name) {
            return self.wrong(format!("'{name}' : redefinition"));
        }
        let size = ty.size().saturating_mul(array.unwrap_or(1));
        let reg = UNIFORM | self.uniforms;
        self.uniforms = self.uniforms.saturating_add(size);
        if self.uniforms > MOST_REGS {
            return self.wrong("too many uniforms");
        }
        let id = self.blocks.len() as u32;
        match &instance {
            Some(i) => self.declare(i, Name::Block(id))?,
            None => {
                if let Ty::Struct(s) = &ty {
                    let mut r = reg;
                    for (n, t) in &s.members {
                        let regs = (0..t.size()).map(|i| r + i).collect();
                        r += t.size();
                        self.declare(n, Name::Var { ty: t.clone(), regs, level: u32::MAX, write: false, global: Some(1 << 31 | id) })?;
                    }
                }
            }
        }
        self.blocks.push(Block { name, instance, array, ty, row_major, reg, used: false });
        Ok(())
    }

    fn function(&mut self, ret: Ty) -> Res<()> {
        let name = self.new_name()?;
        self.at += 1;
        if ret.has_sampler() || (self.version == 100 && ret.has_array()) {
            return self.wrong(format!("'{name}' : cannot give back this type"));
        }
        let mut params: Vec<(Option<Rc<str>>, Ty, Qual)> = Vec::new();
        if self.word("void") && self.peek2(1) == &T::Op(")") {
            self.at += 1;
        }
        while !self.is(")") {
            let q = self.qualifiers()?;
            let t = self.type_needed(q.precision)?;
            let t = self.sizes(t)?;
            let n = if matches!(self.peek(), T::Id(_)) { Some(self.new_name()?) } else { None };
            let t = self.sizes(t)?;
            if t == Ty::Void || (t.has_sampler() && q.kind == Some(Kind::Out)) {
                return self.wrong("a parameter cannot have this type");
            }
            params.push((n, t, q));
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        let same = |f: &Function| f.name == name && f.params.len() == params.len() && f.params.iter().zip(&params).all(|(a, b)| a.ty == b.1);
        let id = match self.functions.iter().position(same) {
            Some(i) => {
                if self.functions[i].ret != ret {
                    return self.wrong(format!("'{name}' : the function was declared with another type"));
                }
                i
            }
            None => {
                let ret_reg = self.room(ret.size())?;
                let mut list = Vec::new();
                for (_, t, q) in &params {
                    let give = q.kind == Some(Kind::Out);
                    list.push(Param { ty: t.clone(), reg: self.room(t.size())?, get: !give || q.inout, give });
                }
                self.functions.push(Function { name: name.clone(), ret: ret.clone(), params: list, ret_reg, code: None, uses: Vec::new(), calls: Vec::new() });
                self.functions.len() - 1
            }
        };
        if matches!(self.scopes[1].get(&name), Some(Name::Var { .. } | Name::Struct(_))) {
            return self.wrong(format!("'{name}' : redefinition"));
        }
        if self.eat(";") {
            return Ok(());
        }
        if self.functions[id].code.is_some() {
            return self.wrong(format!("'{name}' : function already has a body"));
        }
        if &*name == "main" && (!params.is_empty() || ret != Ty::Void) {
            return self.wrong("'main' : takes nothing and gives nothing back");
        }
        self.level = self.new_level();
        self.scopes.push(BTreeMap::new());
        for (i, (n, t, q)) in params.iter().enumerate() {
            let reg = self.functions[id].params[i].reg;
            if let Some(n) = n {
                self.declare(n, Name::Var { ty: t.clone(), regs: (0..t.size()).map(|i| reg + i).collect(), level: self.level, write: !q.constant && !t.has_sampler(), global: None })?;
            }
            if q.kind == Some(Kind::Out) && !q.inout {
                let z = self.k(0);
                for i in 0..t.size() {
                    self.emit(Ins::Mov(reg + i, z));
                }
            }
        }
        self.ret = (ret, self.functions[id].ret_reg);
        self.need("{")?;
        while !self.eat("}") {
            self.statement(0)?;
        }
        self.scopes.pop();
        self.emit(Ins::EndCall);
        if self.code.len() >= MOST_CODE {
            return self.wrong("the program is too long");
        }
        // (Nothing of this function's is ever under another's: they may call each other.)
        self.next = self.top;
        let f = &mut self.functions[id];
        f.code = Some(core::mem::take(&mut self.code));
        f.uses = core::mem::take(&mut self.uses);
        f.calls = core::mem::take(&mut self.calls);
        self.sealed = 0;
        self.level = 0;
        Ok(())
    }
    fn new_level(&mut self) -> u32 {
        self.levels += 1;
        self.levels
    }

    // ---- statements

    /// A statement that only some lanes may run.
    fn branch(&mut self, depth: u32) -> Res<()> {
        let old = self.level;
        self.level = self.new_level();
        self.scopes.push(BTreeMap::new());
        self.statement(depth + 1)?;
        self.scopes.pop();
        self.level = old;
        Ok(())
    }
    fn condition(&mut self) -> Res<Reg> {
        let v = self.expression()?;
        if v.ty != BOOL {
            return self.wrong(format!("'{}' : the condition must be bool", v.ty.name()));
        }
        Ok(self.load(&v)?[0])
    }
    fn statement(&mut self, depth: u32) -> Res<()> {
        if depth > DEEPEST {
            return self.wrong("the blocks are too deep in one another");
        }
        if self.code.len() >= MOST_CODE {
            return self.wrong("the program is too long");
        }
        let held = self.next;
        let T::Id(w) = self.peek().clone() else {
            if self.eat(";") {
                return Ok(());
            }
            if self.eat("{") {
                self.scopes.push(BTreeMap::new());
                self.float_precision.push(self.float_precision.last().copied().unwrap_or(true));
                while !self.eat("}") {
                    self.statement(depth + 1)?;
                }
                self.float_precision.pop();
                self.scopes.pop();
                self.next = held;
                return Ok(());
            }
            self.expression()?;
            self.next = held;
            return self.need(";");
        };
        match &*w {
            "precision" => return self.precision(),
            "if" => {
                self.at += 1;
                self.need("(")?;
                let c = self.condition()?;
                self.need(")")?;
                let start = self.code.len();
                self.emit(Ins::If(c, 0));
                self.branch(depth)?;
                let mut end = self.code.len() as u32;
                if self.eat_word("else") {
                    let middle = self.code.len();
                    self.emit(Ins::Else(0));
                    self.branch(depth)?;
                    let last = self.code.len() as u32;
                    self.code[middle] = Ins::Else(last);
                    end = middle as u32;
                }
                self.code[start] = Ins::If(c, end);
                self.emit(Ins::EndIf);
            }
            "for" | "while" => {
                self.at += 1;
                self.need("(")?;
                self.scopes.push(BTreeMap::new());
                if &*w == "for" && !self.eat(";") {
                    self.simple()?;
                }
                self.emit(Ins::Loop);
                let start = self.code.len() as u32;
                let old = self.level;
                self.level = self.new_level();
                let held = self.next;
                let mut test = None;
                if !self.is(if &*w == "for" { ";" } else { ")" }) {
                    let c = self.condition()?;
                    test = Some((self.code.len(), c));
                    self.emit(Ins::Test(c, 0));
                }
                let mut step = None;
                if &*w == "for" {
                    self.need(";")?;
                    step = Some(self.at);
                    // The step is read after the body.
                    let mut open = 0;
                    loop {
                        match self.peek() {
                            T::Op("(" | "[") => open += 1,
                            T::Op(")") if open == 0 => break,
                            T::Op(")" | "]") => open -= 1,
                            T::End | T::Op("{" | "}" | ";") => return self.wrong("'for' : syntax error"),
                            _ => {}
                        }
                        self.at += 1;
                    }
                }
                self.need(")")?;
                self.loops += 1;
                let switches = core::mem::take(&mut self.switches);
                self.branch(depth)?;
                self.switches = switches;
                self.loops -= 1;
                self.emit(Ins::Next);
                if let Some(s) = step {
                    let after = core::mem::replace(&mut self.at, s);
                    if !self.is(")") {
                        self.level = self.new_level();
                        self.expression()?;
                        if !self.is(")") {
                            return self.wrong("'for' : syntax error");
                        }
                    }
                    self.at = after;
                }
                self.emit(Ins::Back(start));
                let end = self.code.len() as u32;
                if let Some((i, c)) = test {
                    self.code[i] = Ins::Test(c, end);
                }
                self.emit(Ins::EndLoop);
                self.next = held;
                self.level = old;
                self.scopes.pop();
            }
            "do" => {
                self.at += 1;
                self.emit(Ins::Loop);
                let start = self.code.len() as u32;
                self.loops += 1;
                let switches = core::mem::take(&mut self.switches);
                self.branch(depth)?;
                self.switches = switches;
                self.loops -= 1;
                self.emit(Ins::Next);
                if !self.eat_word("while") {
                    return self.wrong("'do' : 'while' expected");
                }
                self.need("(")?;
                let old = self.level;
                self.level = self.new_level();
                let c = self.condition()?;
                self.level = old;
                self.need(")")?;
                self.need(";")?;
                let end = self.code.len() as u32 + 2;
                self.emit(Ins::Test(c, end));
                self.emit(Ins::Back(start));
                self.emit(Ins::EndLoop);
            }
            "switch" if self.version == 300 => self.switch(depth)?,
            "case" | "default" if self.version == 300 => return self.wrong(format!("'{w}' : only in a switch")),
            "break" => {
                self.at += 1;
                if self.loops == 0 && self.switches == 0 {
                    return self.wrong("'break' : only in loops and switches");
                }
                self.emit(Ins::Break);
                self.need(";")?;
            }
            "continue" => {
                self.at += 1;
                if self.loops == 0 {
                    return self.wrong("'continue' : only in loops");
                }
                self.emit(Ins::Continue);
                self.need(";")?;
            }
            "discard" => {
                self.at += 1;
                if !self.set.fragment {
                    return self.wrong("'discard' : only in fragment shaders");
                }
                self.discards = true;
                self.emit(Ins::Discard);
                self.need(";")?;
            }
            "return" => {
                self.at += 1;
                let (t, r) = self.ret.clone();
                if self.is(";") {
                    if t != Ty::Void {
                        return self.wrong("'return' : the function must give back a value");
                    }
                } else {
                    let v = self.expression()?;
                    if v.ty != t || t == Ty::Void {
                        return self.wrong(format!("'return' : cannot convert from '{}' to '{}'", v.ty.name(), t.name()));
                    }
                    let v = self.load(&v)?;
                    self.put(&(0..t.size()).map(|i| r + i).collect::<Vec<_>>(), &v, false)?;
                }
                self.emit(Ins::Return);
                self.need(";")?;
            }
            _ => return self.simple(),
        }
        self.next = held;
        Ok(())
    }

    /// A declaration or an expression, with its `;`.
    fn simple(&mut self) -> Res<()> {
        let held = self.next;
        let start = self.at;
        let q = self.qualifiers()?;
        let t = self.type_here(q.precision)?;
        if let Some(t) = t {
            if !q.any && self.is("(") || self.version == 300 && !q.any && self.is("[") && !matches!(self.peek2(1), T::Op("]")) && self.call_after_sizes() {
                // `vec3(…)…;`
                self.at = start;
            } else {
                if self.eat(";") {
                    return Ok(());
                }
                let t = self.sizes(t)?;
                loop {
                    self.variable(&q, t.clone())?;
                    if !self.eat(",") {
                        break;
                    }
                }
                // (What the first values needed on the way stays taken until the block ends.)
                return self.need(";");
            }
        } else if q.any {
            return self.wrong(format!("'{}' : syntax error, a type expected", self.shown()));
        }
        self.expression()?;
        self.next = held;
        self.need(";")
    }
    /// Is this `[…](`, as in `float[2](…)`?
    fn call_after_sizes(&self) -> bool {
        let (mut i, mut open) = (0, 0);
        loop {
            match self.peek2(i) {
                T::Op("[") => open += 1,
                T::Op("]") => {
                    open -= 1;
                    if open == 0 {
                        return self.peek2(i + 1) == &T::Op("(");
                    }
                }
                T::End | T::Op(";") => return false,
                _ => {}
            }
            i += 1;
        }
    }

    fn switch(&mut self, depth: u32) -> Res<()> {
        self.at += 1;
        self.need("(")?;
        let v = self.expression()?;
        if !matches!(v.ty, Ty::Num(Base::I | Base::U, 1, 1)) {
            return self.wrong("'switch' : a whole number expected");
        }
        let held = self.next;
        let r = self.load(&v)?;
        let what = self.row(&r)?;
        self.need(")")?;
        self.need("{")?;
        let start = self.at;
        // First the values of all the labels: `default` is for those that have none.
        let (mut open, mut any, mut default, mut seen) = (1, self.k(0), false, Vec::new());
        while open > 0 {
            match self.peek().clone() {
                T::Op("{") => open += 1,
                T::Op("}") => open -= 1,
                T::End => return self.wrong("'switch' : '}' expected"),
                T::Id(w) if open == 1 && &*w == "case" => {
                    self.at += 1;
                    let c = self.ternary()?;
                    let c1 = self.load(&c)?[0];
                    let Some(k) = self.value(c1).filter(|_| c.ty == v.ty) else { return self.wrong("'case' : a constant of the same type expected") };
                    if seen.contains(&k) {
                        return self.wrong("'case' : this value is here twice");
                    }
                    seen.push(k);
                    let e = self.b(Bi::IEq, what, c1)?;
                    any = self.b(Bi::Or, any, e)?;
                    continue;
                }
                T::Id(w) if open == 1 && &*w == "default" => {
                    if default {
                        return self.wrong("'default' : is here twice");
                    }
                    default = true;
                }
                _ => {}
            }
            self.at += 1;
        }
        let other = self.u(Un::Not, any)?;
        self.at = start;
        self.emit(Ins::Switch);
        self.scopes.push(BTreeMap::new());
        self.switches += 1;
        let old = self.level;
        let mut first = true;
        while !self.eat("}") {
            let c = if self.eat_word("case") {
                let c = self.ternary()?;
                let c = self.load(&c)?[0];
                self.b(Bi::IEq, what, c)?
            } else if self.eat_word("default") {
                other
            } else {
                if first {
                    return self.wrong("'switch' : a statement before the first label");
                }
                self.statement(depth + 1)?;
                continue;
            };
            first = false;
            self.need(":")?;
            self.emit(Ins::Case(c));
            self.level = self.new_level();
        }
        self.level = old;
        self.switches -= 1;
        self.scopes.pop();
        self.emit(Ins::EndSwitch);
        self.next = held;
        Ok(())
    }

    // ---- expressions

    fn expression(&mut self) -> Res<Val> {
        let mut v = self.assignment()?;
        while self.eat(",") {
            v = self.assignment()?;
            v.var = None;
        }
        Ok(v)
    }

    fn assignment(&mut self) -> Res<Val> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return self.wrong("the expression is too deep");
        }
        let a = self.ternary_()?;
        let T::Op(op) = *self.peek() else {
            self.depth -= 1;
            return Ok(a);
        };
        if !matches!(op, "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=") {
            self.depth -= 1;
            return Ok(a);
        }
        self.at += 1;
        self.writable(&a, op)?;
        let b = self.assignment()?;
        let b = if op == "=" { b } else { self.arith(&op[..op.len() - 1], a.clone(), b)? };
        if a.ty != b.ty {
            return self.wrong(format!("'{op}' : cannot convert from '{}' to '{}'", b.ty.name(), a.ty.name()));
        }
        if self.version == 100 && a.ty.has_array() {
            return self.wrong("'=' : arrays cannot be copied in this version");
        }
        let r = self.load(&b)?;
        self.store(&a, &r)?;
        self.depth -= 1;
        Ok(Val { ty: a.ty.clone(), at: if matches!(a.at, Place::Far(..)) { Place::Regs(r) } else { a.at }, var: None, early: None })
    }
    fn writable(&self, a: &Val, op: &str) -> Res<()> {
        if a.var.is_none() {
            return self.wrong(format!("'{op}' : l-value required (cannot be assigned)"));
        }
        if let Place::Regs(r) = &a.at
            && (0..r.len()).any(|i| r[..i].contains(&r[i]))
        {
            return self.wrong(format!("'{op}' : the same part is there twice"));
        }
        Ok(())
    }

    fn ternary(&mut self) -> Res<Val> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return self.wrong("the expression is too deep");
        }
        let v = self.ternary_();
        self.depth -= 1;
        v
    }
    fn ternary_(&mut self) -> Res<Val> {
        let c = self.chain(0)?;
        if !self.eat("?") {
            return Ok(c);
        }
        if c.ty != BOOL {
            return self.wrong("'?' : the condition must be bool");
        }
        let c = self.load(&c)?[0];
        let start = self.code.len();
        let old = self.level;
        self.level = self.new_level();
        self.depth += 1;
        if self.depth > DEEPEST {
            return self.wrong("the expression is too deep");
        }
        let a = self.expression()?;
        self.need(":")?;
        let ra = self.load(&a)?;
        let middle = self.code.len();
        self.level = self.new_level();
        let b = self.assignment()?;
        let rb = self.load(&b)?;
        self.depth -= 1;
        self.level = old;
        if a.ty != b.ty || a.ty == Ty::Void || (a.ty.has_array() && self.version == 100) || a.ty.has_sampler() {
            return self.wrong(format!("'?' : the two sides are '{}' and '{}'", a.ty.name(), b.ty.name()));
        }
        // Calm sides are both worked out; sides that write somewhere, or long ones, only where they are needed.
        let long = |n: usize| n > 24;
        if !self.wrote(start) && !long(middle - start) && !long(self.code.len() - middle) {
            let mut out = Vec::new();
            for (x, y) in ra.iter().zip(&rb) {
                out.push(self.sel(c, *x, *y)?);
            }
            return Ok(self.temp(a.ty, out));
        }
        let c = self.as_before(vec![c], start)?[0];
        let d = self.room(ra.len() as u32)?;
        let first: Vec<Ins> = ra.iter().enumerate().map(|(i, r)| Ins::MovOn(d + i as u32, *r)).chain([Ins::Else(0)]).collect();
        // (`as_before` may have put one before everything.)
        let copies = if matches!(self.code.get(start), Some(Ins::Mov(m, _)) if *m == c) { 1 } else { 0 };
        let (start, middle) = (start + copies, middle + copies);
        self.slip_in(middle, &first);
        self.slip_in(start, &[Ins::If(c, 0)]);
        let other = middle + 1 + first.len() - 1;
        for (i, r) in rb.iter().enumerate() {
            self.emit(Ins::MovOn(d + i as u32, *r));
        }
        let end = self.code.len() as u32;
        self.code[start] = Ins::If(c, other as u32);
        self.code[other] = Ins::Else(end);
        self.emit(Ins::EndIf);
        Ok(self.temp(a.ty, (0..ra.len() as u32).map(|i| d + i).collect()))
    }

    /// Operators with two sides, by their strength.
    fn chain(&mut self, least: u8) -> Res<Val> {
        let mut a = self.prefix()?;
        loop {
            let T::Op(op) = *self.peek() else { break };
            let p = match op {
                "||" => 1,
                "^^" => 2,
                "&&" => 3,
                "|" => 4,
                "^" => 5,
                "&" => 6,
                "==" | "!=" => 7,
                "<" | ">" | "<=" | ">=" => 8,
                "<<" | ">>" => 9,
                "+" | "-" => 10,
                "*" | "/" | "%" => 11,
                _ => break,
            };
            if p <= least {
                break;
            }
            self.at += 1;
            let ra = self.load(&a)?;
            let start = self.code.len();
            if matches!(op, "&&" | "||") {
                let old = self.level;
                self.level = self.new_level();
                let b = self.chain(p)?;
                let rb = self.load(&b)?;
                self.level = old;
                if a.ty != BOOL || b.ty != BOOL {
                    return self.wrong(format!("'{op}' : both sides must be bool"));
                }
                let both = op == "&&";
                let (x, y) = (ra[0], rb[0]);
                let out = if self.wrote(start) {
                    let d = self.room(1)?;
                    let n = if both { x } else { self.room(1)? };
                    let mut before = vec![Ins::Mov(d, x)];
                    if !both {
                        before.push(Ins::U(Un::Not, n, x));
                    }
                    let i = start + before.len();
                    before.push(Ins::If(if both { d } else { n }, 0));
                    self.slip_in(start, &before);
                    self.emit(Ins::MovOn(d, y));
                    let end = self.code.len() as u32;
                    if let Ins::If(_, t) = &mut self.code[i] {
                        *t = end;
                    }
                    self.emit(Ins::EndIf);
                    d
                } else {
                    self.b(if both { Bi::And } else { Bi::Or }, x, y)?
                };
                a = self.temp(BOOL, vec![out]);
                continue;
            }
            let b = self.chain(p)?;
            let ra = self.as_before(ra, start)?;
            let left = self.temp(a.ty.clone(), ra);
            a = self.arith(op, left, b)?;
        }
        Ok(a)
    }

    fn arith(&mut self, op: &str, a: Val, b: Val) -> Res<Val> {
        let (ra, rb) = (self.load(&a)?, self.load(&b)?);
        let clash = || format!("'{op}' : wrong operand types - no operation '{op}' exists that takes a left-hand operand of type '{}' and a right operand of type '{}' (or there is no acceptable conversion)", a.ty.name(), b.ty.name());
        if matches!(op, "==" | "!=") {
            if a.ty != b.ty || a.ty == Ty::Void || a.ty.has_sampler() || (self.version == 100 && a.ty.has_array()) {
                return self.wrong(clash());
            }
            let eq = self.same(&a.ty, &ra, &rb)?;
            let r = if op == "==" { eq } else { self.u(Un::Not, eq)? };
            return Ok(self.temp(BOOL, vec![r]));
        }
        let (Ty::Num(x, ca, na), Ty::Num(y, cb, nb)) = (&a.ty, &b.ty) else { return self.wrong(clash()) };
        let (x, y, ca, na, cb, nb) = (*x, *y, *ca, *na, *cb, *nb);
        let one = |c: u8, r: u8| c == 1 && r == 1;
        let bitwise = matches!(op, "&" | "|" | "^" | "<<" | ">>" | "%");
        if bitwise && (self.version == 100 || x == Base::F || x == Base::B || y == Base::F || y == Base::B) {
            return self.wrong(clash());
        }
        let shift = matches!(op, "<<" | ">>");
        if x != y && !shift {
            return self.wrong(clash());
        }
        if op == "^^" {
            if a.ty != BOOL {
                return self.wrong(clash());
            }
            let r = self.b(Bi::Xor, ra[0], rb[0])?;
            return Ok(self.temp(BOOL, vec![r]));
        }
        if x == Base::B {
            return self.wrong(clash());
        }
        if matches!(op, "<" | ">" | "<=" | ">=") {
            if !one(ca, na) || !one(cb, nb) {
                return self.wrong(clash());
            }
            let r = self.less(op, x, ra[0], rb[0])?;
            return Ok(self.temp(BOOL, vec![r]));
        }
        // Products of matrices.
        if op == "*" && (ca > 1 || cb > 1) && !one(ca, na) && !one(cb, nb) {
            let (ty, rows, cols, inner) = if ca == 1 {
                // row vector * matrix
                if na != nb {
                    return self.wrong(clash());
                }
                (Ty::Num(x, 1, cb), 1, cb, na)
            } else {
                // matrix * (matrix or column vector)
                if ca != nb {
                    return self.wrong(clash());
                }
                (Ty::Num(x, cb, na), na, cb, ca)
            };
            let mut out = Vec::new();
            for c in 0..cols as usize {
                for r in 0..rows as usize {
                    let mut t = None;
                    for k in 0..inner as usize {
                        let l = if ca == 1 { ra[k] } else { ra[k * na as usize + r] };
                        let m = self.b(Bi::FMul, l, rb[c * nb as usize + k])?;
                        t = Some(match t {
                            None => m,
                            Some(t) => self.add(t, m)?,
                        });
                    }
                    out.push(t.unwrap_or(0));
                }
            }
            return Ok(self.temp(ty, out));
        }
        let ty = if a.ty == b.ty || (shift && ca == cb && na == nb) || one(cb, nb) {
            a.ty.clone()
        } else if one(ca, na) && !shift {
            b.ty.clone()
        } else {
            return self.wrong(clash());
        };
        let f = match (op, x) {
            ("+", Base::F) => Bi::FAdd,
            ("-", Base::F) => Bi::FSub,
            ("*", Base::F) => Bi::FMul,
            ("/", Base::F) => Bi::FDiv,
            ("+", _) => Bi::IAdd,
            ("-", _) => Bi::ISub,
            ("*", _) => Bi::IMul,
            ("/", Base::I) => Bi::IDiv,
            ("/", _) => Bi::UDiv,
            ("%", Base::I) => Bi::IRem,
            ("%", _) => Bi::URem,
            ("&", _) => Bi::And,
            ("|", _) => Bi::Or,
            ("^", _) => Bi::Xor,
            ("<<", _) => Bi::Shl,
            (">>", Base::I) => Bi::Shr,
            (">>", _) => Bi::UShr,
            _ => return self.wrong(clash()),
        };
        let alone = |l: &[Reg]| l.len() == n_out(&ra, &rb) && (0..l.len()).all(|i| !l[..i].contains(&l[i]));
        if f == Bi::FAdd && alone(&ra) && alone(&rb) && !ra.iter().any(|r| rb.contains(r)) {
            let mut out = Vec::new();
            for (x, y) in ra.iter().zip(&rb) {
                out.push(self.add(*x, *y)?);
            }
            return Ok(self.temp(ty, out));
        }
        let out = self.each2(f, &ra, &rb)?;
        Ok(self.temp(ty, out))
    }
    /// The same thing on every part; one number goes with all of them.
    fn each2(&mut self, f: Bi, a: &[Reg], b: &[Reg]) -> Res<Vec<Reg>> {
        let n = a.len().max(b.len());
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let (x, y) = (if a.len() == 1 { a[0] } else { a[i] }, if b.len() == 1 { b[0] } else { b[i] });
            out.push(self.b(f, x, y)?);
        }
        Ok(out)
    }
    fn less(&mut self, op: &str, t: Base, a: Reg, b: Reg) -> Res<Reg> {
        let (lt, le) = match t {
            Base::F => (Bi::FLt, Bi::FLe),
            Base::I => (Bi::ILt, Bi::ILe),
            _ => (Bi::ULt, Bi::ULe),
        };
        match op {
            "<" => self.b(lt, a, b),
            "<=" => self.b(le, a, b),
            ">" => self.b(lt, b, a),
            _ => self.b(le, b, a),
        }
    }
    fn same(&mut self, t: &Ty, a: &[Reg], b: &[Reg]) -> Res<Reg> {
        let mut kinds = Vec::new();
        fn walk(t: &Ty, out: &mut Vec<bool>) {
            match t {
                Ty::Num(b, ..) => out.extend((0..t.size()).map(|_| *b == Base::F)),
                Ty::Array(t, n) => (0..*n).for_each(|_| walk(t, out)),
                Ty::Struct(s) => s.members.iter().for_each(|m| walk(&m.1, out)),
                _ => out.push(false),
            }
        }
        walk(t, &mut kinds);
        let mut all = None;
        for (i, f) in kinds.iter().enumerate() {
            let e = self.b(if *f { Bi::FEq } else { Bi::IEq }, a[i], b[i])?;
            all = Some(match all {
                None => e,
                Some(x) => self.b(Bi::And, x, e)?,
            });
        }
        Ok(all.unwrap_or(0))
    }

    fn prefix(&mut self) -> Res<Val> {
        let T::Op(op) = *self.peek() else { return self.postfix() };
        if !matches!(op, "+" | "-" | "!" | "~" | "++" | "--") {
            return self.postfix();
        }
        self.at += 1;
        self.depth += 1;
        if self.depth > DEEPEST {
            return self.wrong("the expression is too deep");
        }
        let a = self.prefix()?;
        self.depth -= 1;
        let bad = format!("'{op}' : wrong operand type - no operation '{op}' exists that takes an operand of type {} (or there is no acceptable conversion)", a.ty.name());
        let Ty::Num(base, ..) = a.ty else { return self.wrong(bad) };
        match op {
            "++" | "--" => self.count(a, op, true),
            "+" if base != Base::B => {
                let r = self.load(&a)?;
                Ok(self.temp(a.ty, r))
            }
            _ => {
                let f = match (op, base) {
                    ("-", Base::F) => Un::FNeg,
                    ("-", Base::I | Base::U) => Un::INeg,
                    ("!", Base::B) if a.ty == BOOL => Un::Not,
                    ("~", Base::I | Base::U) if self.version == 300 => Un::Not,
                    _ => return self.wrong(bad),
                };
                let r = self.load(&a)?;
                let r = self.each1(f, &r)?;
                Ok(self.temp(a.ty, r))
            }
        }
    }
    fn each1(&mut self, f: Un, a: &[Reg]) -> Res<Vec<Reg>> {
        let mut out = Vec::with_capacity(a.len());
        for r in a {
            out.push(self.u(f, *r)?);
        }
        Ok(out)
    }
    fn count(&mut self, a: Val, op: &str, before: bool) -> Res<Val> {
        self.writable(&a, op)?;
        let one = match a.ty {
            Ty::Num(Base::F, ..) => self.kf(1.0),
            Ty::Num(Base::I | Base::U, ..) => self.k(1),
            _ => return self.wrong(format!("'{op}' : not for this type")),
        };
        let one = self.temp(if let Ty::Num(b, ..) = a.ty { Ty::Num(b, 1, 1) } else { FLOAT }, vec![one]);
        let old = self.load(&a)?;
        let old = if before {
            old
        } else {
            let r = self.row(&old)?;
            (0..old.len() as u32).map(|i| r + i).collect()
        };
        let now = self.temp(a.ty.clone(), old.clone());
        let new = self.arith(if op == "++" { "+" } else { "-" }, now, one)?;
        let r = self.load(&new)?;
        self.store(&a, &r)?;
        Ok(if before { Val { var: None, ..if matches!(a.at, Place::Far(..)) { self.temp(a.ty, r) } else { a } } } else { self.temp(a.ty, old) })
    }

    fn postfix(&mut self) -> Res<Val> {
        let mut v = self.primary()?;
        loop {
            if self.eat(".") {
                let T::Id(n) = self.peek().clone() else { return self.wrong("'.' : a name expected") };
                self.at += 1;
                v = self.member(v, &n)?;
            } else if self.eat("[") {
                let i = self.expression()?;
                self.need("]")?;
                v = self.index(v, i)?;
            } else if self.is("++") || self.is("--") {
                let op = if self.is("++") { "++" } else { "--" };
                self.at += 1;
                v = self.count(v, op, false)?;
            } else {
                return Ok(v);
            }
        }
    }
    /// Only these parts of the value.
    fn part(&self, v: Val, ty: Ty, which: &[u32]) -> Val {
        let at = match v.at {
            Place::Regs(r) => Place::Regs(which.iter().filter_map(|i| r.get(*i as usize).copied()).collect()),
            Place::Far(b, o, s) => Place::Far(b, o, which.iter().filter_map(|i| s.get(*i as usize).copied()).collect()),
        };
        Val { ty, at, var: v.var, early: None }
    }
    fn member(&mut self, v: Val, n: &str) -> Res<Val> {
        match v.ty.clone() {
            Ty::Struct(s) => {
                let mut at = 0;
                for (m, t) in &s.members {
                    if &**m == n {
                        return Ok(self.part(v, t.clone(), &(at..at + t.size()).collect::<Vec<_>>()));
                    }
                    at += t.size();
                }
                self.wrong(format!("'{n}' : no such field in structure"))
            }
            Ty::Num(b, 1, rows) if rows > 1 => {
                let sets = ["xyzw", "rgba", "stpq"];
                let set = sets.iter().find(|s| n.chars().next().is_some_and(|c| s.contains(c)));
                let which: Option<Vec<u32>> = set.and_then(|s| n.chars().map(|c| s.find(c).map(|i| i as u32).filter(|i| *i < rows as u32)).collect());
                match which {
                    Some(w) if w.len() <= 4 => Ok(self.part(v, Ty::Num(b, 1, w.len() as u8), &w)),
                    _ => self.wrong(format!("'{n}' : illegal vector field selection")),
                }
            }
            Ty::Array(_, size) if n == "length" && self.version == 300 => {
                self.need("(")?;
                self.need(")")?;
                let r = self.k(size);
                Ok(self.temp(INT, vec![r]))
            }
            _ => self.wrong(format!("'{n}' : field selection requires structure or vector on left hand side")),
        }
    }
    fn index(&mut self, v: Val, i: Val) -> Res<Val> {
        let (ty, n) = match &v.ty {
            Ty::Array(t, n) => ((**t).clone(), *n),
            Ty::Num(b, 1, r) if *r > 1 => (Ty::Num(*b, 1, 1), *r as u32),
            Ty::Num(b, c, r) if *c > 1 => (Ty::Num(*b, 1, *r), *c as u32),
            _ => return self.wrong(format!("'[]' : '{}' is not an array, matrix, or vector", v.ty.name())),
        };
        let Ty::Num(kind @ (Base::I | Base::U), 1, 1) = i.ty else { return self.wrong("'[]' : integer expression required") };
        let size = ty.size();
        let ri = self.load(&i)?[0];
        if let Some(k) = self.value(ri) {
            if k >= n {
                return self.wrong(format!("'[]' : array index out of range '{}'", k as i32));
            }
            return Ok(self.part(v, ty, &(k * size..(k + 1) * size).collect::<Vec<_>>()));
        }
        // Never outside: the nearest element stands for what is not there.
        let last = self.k(n - 1);
        let zero = self.k(0);
        let ri = if kind == Base::I { self.b(Bi::IMax, ri, zero)? } else { ri };
        let ri = self.b(Bi::UMin, ri, last)?;
        let step = self.k(size);
        let mut var = v.var;
        let mut off = if size == 1 { ri } else { self.b(Bi::IMul, ri, step)? };
        let at = match &v.at {
            Place::Far(_, _, s) if !s.iter().enumerate().all(|(i, x)| *x == s[0] + i as u32) => {
                var = None;
                Place::Regs(self.load(&v)?)
            }
            _ => v.at,
        };
        let (base, sel): (Reg, Vec<u32>) = match at {
            Place::Regs(r) => {
                let base = self.in_a_row(&r)?;
                // (A copy, as for `v.zyx[i]`, can only be read.)
                if base != r[0] {
                    var = None;
                }
                self.far.push((base, r.len() as u32));
                (base, (0..size).collect())
            }
            Place::Far(b, o, s) => {
                off = self.b(Bi::IAdd, off, o)?;
                (b, s.iter().take(size as usize).copied().collect())
            }
        };
        Ok(Val { ty, at: Place::Far(base, off, sel), var, early: None })
    }

    fn primary(&mut self) -> Res<Val> {
        let t = self.peek().clone();
        match t {
            T::Int(i) => {
                self.at += 1;
                let r = self.k(i as u32);
                Ok(self.temp(INT, vec![r]))
            }
            T::Uint(i) => {
                self.at += 1;
                let r = self.k(i);
                Ok(self.temp(Ty::Num(Base::U, 1, 1), vec![r]))
            }
            T::Float(x) => {
                self.at += 1;
                let r = self.kf(x);
                Ok(self.temp(FLOAT, vec![r]))
            }
            T::Op("(") => {
                self.at += 1;
                let v = self.expression()?;
                self.need(")")?;
                Ok(v)
            }
            T::Id(n) => {
                if matches!(&*n, "true" | "false") {
                    self.at += 1;
                    let r = self.k(if &*n == "true" { u32::MAX } else { 0 });
                    return Ok(self.temp(BOOL, vec![r]));
                }
                let shadowed = matches!(self.find(&n), Some(Name::Var { .. }));
                if !shadowed && let Some(t) = self.type_here(true)? {
                    // `float[](…)`, `float[2](…)`
                    let (mut t, mut open) = (t, false);
                    if self.version == 300 && self.is("[") {
                        if self.peek2(1) == &T::Op("]") {
                            self.at += 2;
                            open = true;
                        } else {
                            t = self.sizes(t)?;
                        }
                    }
                    self.need("(")?;
                    let args = self.args()?;
                    return self.make(t, open, args);
                }
                if self.peek2(1) == &T::Op("(") {
                    self.at += 2;
                    return self.call(&n);
                }
                self.ident()?;
                match self.find(&n).cloned() {
                    Some(Name::Var { ty, regs, level, write, global }) => {
                        if let Some(g) = global {
                            self.uses.push(g);
                        }
                        Ok(Val { ty, at: Place::Regs(regs), var: write.then_some(level), early: None })
                    }
                    Some(Name::Block(i)) => {
                        self.uses.push(1 << 31 | i);
                        let b = &self.blocks[i as usize];
                        let ty = match b.array {
                            Some(n) => Ty::Array(Rc::new(b.ty.clone()), n),
                            None => b.ty.clone(),
                        };
                        let reg = b.reg;
                        Ok(Val { at: Place::Regs((0..ty.size()).map(|i| reg + i).collect()), ty, var: None, early: None })
                    }
                    _ => self.wrong(format!("'{n}' : undeclared identifier")),
                }
            }
            _ => self.wrong(format!("'{}' : syntax error", self.shown())),
        }
    }
    fn args(&mut self) -> Res<Vec<Val>> {
        let mut out: Vec<Val> = Vec::new();
        if self.word("void") && self.peek2(1) == &T::Op(")") {
            self.at += 1;
        }
        if self.eat(")") {
            return Ok(out);
        }
        loop {
            let start = self.code.len();
            let v = self.assignment()?;
            // (What a later argument changes must not change the earlier ones.)
            if self.wrote(start) {
                for a in &mut out {
                    if a.early.is_none()
                        && let Place::Regs(r) = &a.at
                        && !a.ty.has_sampler()
                    {
                        a.early = Some(self.as_before(r.clone(), start)?);
                    }
                }
            }
            out.push(v);
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        Ok(out)
    }

    fn convert(&mut self, r: Reg, from: Base, to: Base) -> Res<Reg> {
        use Base::*;
        match (from, to) {
            (F, I) => self.u(Un::F2I, r),
            (F, U) => self.u(Un::F2U, r),
            (F, B) => self.u(Un::F2B, r),
            (I, F) => self.u(Un::I2F, r),
            (U, F) => self.u(Un::U2F, r),
            (I | U, B) => self.u(Un::I2B, r),
            (B, F) => self.u(Un::B2F, r),
            (B, I | U) => self.u(Un::B2I, r),
            _ => Ok(r),
        }
    }
    /// A constructor.
    fn make(&mut self, t: Ty, open: bool, args: Vec<Val>) -> Res<Val> {
        let mut regs = Vec::new();
        for a in &args {
            regs.push(self.load(a)?);
        }
        if args.is_empty() {
            return self.wrong("'constructor' : does not have any arguments");
        }
        let t = if open { Ty::Array(Rc::new(t), args.len() as u32) } else { t };
        match &t {
            Ty::Array(e, n) => {
                if args.len() != *n as usize || args.iter().any(|a| a.ty != **e) {
                    return self.wrong("'constructor' : the arguments do not fit the array");
                }
                Ok(self.temp(t.clone(), regs.concat()))
            }
            Ty::Struct(s) => {
                if args.len() != s.members.len() || args.iter().zip(&s.members).any(|(a, m)| a.ty != m.1) {
                    return self.wrong("'constructor' : the arguments do not fit the structure");
                }
                Ok(self.temp(t.clone(), regs.concat()))
            }
            Ty::Num(b, c, r) => {
                let (b, c, r) = (*b, *c as usize, *r as usize);
                let need = c * r;
                let mut kinds = Vec::new();
                for a in &args {
                    let Ty::Num(k, ..) = a.ty else { return self.wrong("'constructor' : cannot be made of this") };
                    kinds.push(k);
                }
                if args.len() == 1 && regs[0].len() == 1 {
                    let x = self.convert(regs[0][0], kinds[0], b)?;
                    let zero = self.k(0);
                    let out = (0..need).map(|i| if c == 1 || i / r == i % r { x } else { zero }).collect();
                    return Ok(self.temp(t, out));
                }
                if let (true, 1, Ty::Num(_, ac, ar)) = (c > 1, args.len(), &args[0].ty)
                    && *ac > 1
                {
                    let (one, zero) = (self.kf(1.0), self.k(0));
                    let (ac, ar) = (*ac as usize, *ar as usize);
                    let out = (0..need).map(|i| if i / r < ac && i % r < ar { regs[0][i / r * ar + i % r] } else if i / r == i % r { one } else { zero }).collect();
                    return Ok(self.temp(t, out));
                }
                if c > 1 && args.iter().any(|a| matches!(a.ty, Ty::Num(_, ac, _) if ac > 1)) {
                    return self.wrong("'constructor' : a matrix cannot be made of a matrix and something else");
                }
                let mut out = Vec::new();
                for (a, k) in regs.iter().zip(&kinds) {
                    if out.len() >= need {
                        return self.wrong("'constructor' : too many arguments");
                    }
                    for x in a {
                        if out.len() < need {
                            out.push(self.convert(*x, *k, b)?);
                        }
                    }
                }
                if out.len() < need {
                    return self.wrong("'constructor' : not enough data provided for construction");
                }
                Ok(self.temp(t, out))
            }
            _ => self.wrong("'constructor' : this type cannot be made"),
        }
    }

    fn call(&mut self, n: &Rc<str>) -> Res<Val> {
        let args = self.args()?;
        let hit = self.functions.iter().position(|f| f.name == *n && f.params.len() == args.len() && f.params.iter().zip(&args).all(|(p, a)| p.ty == a.ty));
        let Some(id) = hit else { return self.known_call(n, args) };
        let params = self.functions[id].params.clone();
        let mut given = Vec::new();
        for (p, a) in params.iter().zip(&args) {
            if p.give {
                self.writable(a, n)?;
            }
            let r = self.load(a)?;
            given.push(r);
        }
        for (p, r) in params.iter().zip(&given) {
            if p.get {
                for (i, x) in r.iter().enumerate() {
                    self.emit(Ins::Mov(p.reg + i as u32, *x));
                }
            }
        }
        self.calls.push(id as u32);
        self.emit(Ins::Call(id as u32));
        let (t, from) = (self.functions[id].ret.clone(), self.functions[id].ret_reg);
        let out = self.row(&(0..t.size()).map(|i| from + i).collect::<Vec<_>>())?;
        for (p, a) in params.iter().zip(&args) {
            if p.give {
                let src: Vec<Reg> = (0..p.ty.size()).map(|i| p.reg + i).collect();
                let a = Val { var: Some(u32::MAX - 1), ..a.clone() };
                self.store(&a, &src)?;
            }
        }
        let regs = (0..t.size()).map(|i| out + i).collect();
        Ok(self.temp(t, regs))
    }

    // ---- the functions of the language

    fn known_call(&mut self, n: &str, args: Vec<Val>) -> Res<Val> {
        let none = || {
            let t: Vec<String> = args.iter().map(|a| a.ty.name()).collect();
            format!("'{n}' : no matching overloaded function found for ({})", t.join(", "))
        };
        if let Some(Ty::Sampler(s)) = args.first().map(|a| a.ty.clone()) {
            return match self.texture(n, s, &args)? {
                Some(v) => Ok(v),
                None => self.wrong(none()),
            };
        }
        let mut r = Vec::new();
        for a in &args {
            r.push(self.load(a)?);
        }
        let ty = |i: usize| args.get(i).map(|a| a.ty.clone()).unwrap_or(Ty::Void);
        let base = |i: usize| match args.get(i).map(|a| &a.ty) {
            Some(Ty::Num(b, 1, _)) => Some(*b),
            _ => None,
        };
        let v3 = self.version == 300;
        use Base::*;
        let t0 = ty(0);
        let count = args.len();
        let all_f = !args.is_empty() && (0..count).all(|i| base(i) == Some(F));
        // One thing in, the same kind out.
        if count == 1 && all_f {
            let f = match n {
                "sin" => Un::Sin,
                "cos" => Un::Cos,
                "tan" => Un::Tan,
                "asin" => Un::Asin,
                "acos" => Un::Acos,
                "atan" => Un::Atan,
                "exp" => Un::Exp,
                "log" => Un::Log,
                "exp2" => Un::Exp2,
                "log2" => Un::Log2,
                "sqrt" => Un::Sqrt,
                "inversesqrt" => Un::InvSqrt,
                "abs" => Un::FAbs,
                "sign" => Un::FSign,
                "floor" => Un::Floor,
                "ceil" => Un::Ceil,
                "fract" => Un::Fract,
                "sinh" if v3 => Un::Sinh,
                "cosh" if v3 => Un::Cosh,
                "tanh" if v3 => Un::Tanh,
                "asinh" if v3 => Un::Asinh,
                "acosh" if v3 => Un::Acosh,
                "atanh" if v3 => Un::Atanh,
                "trunc" if v3 => Un::Trunc,
                "round" if v3 => Un::Round,
                "roundEven" if v3 => Un::RoundEven,
                _ => Un::Not,
            };
            if f != Un::Not {
                let o = self.each1(f, &r[0])?;
                return Ok(self.temp(t0, o));
            }
            match n {
                "radians" | "degrees" => {
                    let k = self.kf(if n == "radians" { core::f32::consts::PI / 180.0 } else { 180.0 / core::f32::consts::PI });
                    let o = self.each2(Bi::FMul, &r[0], &[k])?;
                    return Ok(self.temp(t0, o));
                }
                "length" => {
                    let d = self.dot(&r[0], &r[0])?;
                    let o = if r[0].len() == 1 { self.u(Un::FAbs, r[0][0])? } else { self.u(Un::Sqrt, d)? };
                    return Ok(self.temp(FLOAT, vec![o]));
                }
                "normalize" => {
                    let d = self.dot(&r[0], &r[0])?;
                    let k = self.u(Un::InvSqrt, d)?;
                    let o = self.each2(Bi::FMul, &r[0], &[k])?;
                    return Ok(self.temp(t0, o));
                }
                "dFdx" | "dFdy" | "fwidth" if self.set.fragment && (v3 || self.extensions.iter().any(|e| e == "GL_OES_standard_derivatives")) => {
                    let x = if n != "dFdy" { self.each1(Un::Dfdx, &r[0])? } else { Vec::new() };
                    let y = if n != "dFdx" { self.each1(Un::Dfdy, &r[0])? } else { Vec::new() };
                    let o = if n == "fwidth" {
                        let (x, y) = (self.each1(Un::FAbs, &x)?, self.each1(Un::FAbs, &y)?);
                        self.each2(Bi::FAdd, &x, &y)?
                    } else if n == "dFdx" {
                        x
                    } else {
                        y
                    };
                    return Ok(self.temp(t0, o));
                }
                "isnan" | "isinf" if v3 => {
                    let o = self.each1(if n == "isnan" { Un::IsNan } else { Un::IsInf }, &r[0])?;
                    return Ok(self.temp(Ty::Num(B, 1, o.len() as u8), o));
                }
                "floatBitsToInt" | "floatBitsToUint" if v3 => return Ok(self.temp(Ty::Num(if n == "floatBitsToInt" { I } else { U }, 1, r[0].len() as u8), r[0].clone())),
                "packSnorm2x16" | "packUnorm2x16" | "packHalf2x16" if v3 && r[0].len() == 2 => {
                    let mut w = Vec::new();
                    for x in &r[0] {
                        w.push(if n == "packHalf2x16" {
                            self.u(Un::ToHalf, *x)?
                        } else {
                            let (low, k) = if n == "packSnorm2x16" { (-1.0, 32767.0) } else { (0.0, 65535.0) };
                            let (low, one, k) = (self.kf(low), self.kf(1.0), self.kf(k));
                            let x = self.b(Bi::FMax, *x, low)?;
                            let x = self.b(Bi::FMin, x, one)?;
                            let x = self.b(Bi::FMul, x, k)?;
                            let x = self.u(Un::Round, x)?;
                            let x = self.u(Un::F2I, x)?;
                            let m = self.k(0xffff);
                            self.b(Bi::And, x, m)?
                        });
                    }
                    let k = self.k(16);
                    let h = self.b(Bi::Shl, w[1], k)?;
                    let o = self.b(Bi::Or, w[0], h)?;
                    return Ok(self.temp(Ty::Num(U, 1, 1), vec![o]));
                }
                _ => {}
            }
        }
        if v3 && count == 1 && r[0].len() == 1 && base(0) == Some(U) && matches!(n, "unpackSnorm2x16" | "unpackUnorm2x16" | "unpackHalf2x16") {
            let k = self.k(16);
            let m = self.k(0xffff);
            let parts = if n == "unpackSnorm2x16" {
                let l = self.b(Bi::Shl, r[0][0], k)?;
                [self.b(Bi::Shr, l, k)?, self.b(Bi::Shr, r[0][0], k)?]
            } else {
                [self.b(Bi::And, r[0][0], m)?, self.b(Bi::UShr, r[0][0], k)?]
            };
            let mut o = Vec::new();
            for p in parts {
                o.push(if n == "unpackHalf2x16" {
                    self.u(Un::FromHalf, p)?
                } else {
                    let f = self.u(Un::I2F, p)?;
                    let d = self.kf(if n == "unpackSnorm2x16" { 32767.0 } else { 65535.0 });
                    let q = self.b(Bi::FDiv, f, d)?;
                    let low = self.kf(-1.0);
                    self.b(Bi::FMax, q, low)?
                });
            }
            return Ok(self.temp(vecf(2), o));
        }
        let size = |i: usize| r.get(i).map_or(0, |x: &Vec<Reg>| x.len());
        let same_or_one = |i: usize| ty(i) == t0 || (size(i) == 1 && base(i) == base(0));
        match n {
            "abs" | "sign" if v3 && count == 1 && base(0) == Some(I) => {
                let o = self.each1(if n == "abs" { Un::IAbs } else { Un::ISign }, &r[0])?;
                return Ok(self.temp(t0, o));
            }
            "intBitsToFloat" | "uintBitsToFloat" if v3 && count == 1 && base(0) == Some(if n == "intBitsToFloat" { I } else { U }) => return Ok(self.temp(vecf(size(0) as u8), r[0].clone())),
            "pow" | "atan" if count == 2 && all_f && t0 == ty(1) => {
                let o = self.each2(if n == "pow" { Bi::Pow } else { Bi::Atan2 }, &r[0], &r[1])?;
                return Ok(self.temp(t0, o));
            }
            "mod" if count == 2 && all_f && same_or_one(1) => {
                let o = self.each2(Bi::FMod, &r[0], &r[1])?;
                return Ok(self.temp(t0, o));
            }
            "min" | "max" | "clamp" if count == 2 + (n == "clamp") as usize && base(0).is_some_and(|b| b == F || (v3 && b != B)) && same_or_one(1) && (count == 2 || ty(2) == ty(1)) => {
                let (lo, hi) = match base(0) {
                    Some(F) => (Bi::FMin, Bi::FMax),
                    Some(I) => (Bi::IMin, Bi::IMax),
                    _ => (Bi::UMin, Bi::UMax),
                };
                let o = match n {
                    "min" => self.each2(lo, &r[0], &r[1])?,
                    "max" => self.each2(hi, &r[0], &r[1])?,
                    _ => {
                        let o = self.each2(hi, &r[0], &r[1])?;
                        self.each2(lo, &o, &r[2])?
                    }
                };
                return Ok(self.temp(t0, o));
            }
            "mix" if count == 3 && t0 == ty(1) && all_f && same_or_one(2) => {
                let d = self.each2(Bi::FSub, &r[1], &r[0])?;
                let mut o = Vec::new();
                for i in 0..d.len() {
                    let m = self.b(Bi::FMul, d[i], r[2][if size(2) == 1 { 0 } else { i }])?;
                    o.push(self.add(m, r[0][i])?);
                }
                return Ok(self.temp(t0, o));
            }
            "mix" if v3 && count == 3 && t0 == ty(1) && base(0).is_some() && base(2) == Some(B) && size(2) == size(0) => {
                let mut o = Vec::new();
                for i in 0..size(0) {
                    o.push(self.sel(r[2][i], r[1][i], r[0][i])?);
                }
                return Ok(self.temp(t0, o));
            }
            "step" if count == 2 && all_f && (t0 == ty(1) || size(0) == 1) => {
                let l = self.each2(Bi::FLe, &r[0], &r[1])?;
                let o = self.each1(Un::B2F, &l)?;
                return Ok(self.temp(ty(1), o));
            }
            "smoothstep" if count == 3 && all_f && t0 == ty(1) && (t0 == ty(2) || size(0) == 1) => {
                let (zero, one, two, three) = (self.kf(0.0), self.kf(1.0), self.kf(2.0), self.kf(3.0));
                let d = self.each2(Bi::FSub, &r[1], &r[0])?;
                let x = self.each2(Bi::FSub, &r[2], &r[0])?;
                let t = self.each2(Bi::FDiv, &x, &d)?;
                let t = self.each2(Bi::FMax, &t, &[zero])?;
                let t = self.each2(Bi::FMin, &t, &[one])?;
                let mut o = Vec::new();
                for t in t {
                    let a = self.b(Bi::FMul, two, t)?;
                    let b = self.b(Bi::FSub, three, a)?;
                    let c = self.b(Bi::FMul, t, t)?;
                    o.push(self.b(Bi::FMul, c, b)?);
                }
                return Ok(self.temp(ty(2), o));
            }
            "distance" | "dot" if count == 2 && all_f && t0 == ty(1) => {
                let o = if n == "dot" {
                    self.dot(&r[0], &r[1])?
                } else {
                    let d = self.each2(Bi::FSub, &r[0], &r[1])?;
                    let s = self.dot(&d, &d)?;
                    self.u(Un::Sqrt, s)?
                };
                return Ok(self.temp(FLOAT, vec![o]));
            }
            "cross" if count == 2 && all_f && size(0) == 3 && size(1) == 3 => {
                let (a, b) = (&r[0], &r[1]);
                let mut o = Vec::new();
                for (i, j) in [(1, 2), (2, 0), (0, 1)] {
                    let x = self.b(Bi::FMul, a[i], b[j])?;
                    let y = self.b(Bi::FMul, a[j], b[i])?;
                    o.push(self.b(Bi::FSub, x, y)?);
                }
                return Ok(self.temp(t0, o));
            }
            "faceforward" if count == 3 && all_f && t0 == ty(1) && t0 == ty(2) => {
                let d = self.dot(&r[2], &r[1])?;
                let zero = self.k(0);
                let c = self.b(Bi::FLt, d, zero)?;
                let m = self.each1(Un::FNeg, &r[0])?;
                let mut o = Vec::new();
                for i in 0..m.len() {
                    o.push(self.sel(c, r[0][i], m[i])?);
                }
                return Ok(self.temp(t0, o));
            }
            "reflect" if count == 2 && all_f && t0 == ty(1) => {
                let d = self.dot(&r[1], &r[0])?;
                let two = self.kf(2.0);
                let k = self.b(Bi::FMul, two, d)?;
                let m = self.each2(Bi::FMul, &r[1], &[k])?;
                let o = self.each2(Bi::FSub, &r[0], &m)?;
                return Ok(self.temp(t0, o));
            }
            "refract" if count == 3 && all_f && t0 == ty(1) && size(2) == 1 => {
                let (one, zero, eta) = (self.kf(1.0), self.k(0), r[2][0]);
                let d = self.dot(&r[1], &r[0])?;
                let dd = self.b(Bi::FMul, d, d)?;
                let a = self.b(Bi::FSub, one, dd)?;
                let e2 = self.b(Bi::FMul, eta, eta)?;
                let b = self.b(Bi::FMul, e2, a)?;
                let k = self.b(Bi::FSub, one, b)?;
                let off = self.b(Bi::FLt, k, zero)?;
                let s = self.u(Un::Sqrt, k)?;
                let ed = self.b(Bi::FMul, eta, d)?;
                let q = self.b(Bi::FAdd, s, ed)?;
                let mut o = Vec::new();
                for i in 0..size(0) {
                    let x = self.b(Bi::FMul, eta, r[0][i])?;
                    let y = self.b(Bi::FMul, q, r[1][i])?;
                    let v = self.b(Bi::FSub, x, y)?;
                    o.push(self.sel(off, zero, v)?);
                }
                return Ok(self.temp(t0, o));
            }
            "modf" if v3 && count == 2 && all_f && t0 == ty(1) => {
                self.writable(&args[1], n)?;
                let w = self.each1(Un::Trunc, &r[0])?;
                let o = self.each2(Bi::FSub, &r[0], &w)?;
                let to = Val { var: Some(u32::MAX - 1), ..args[1].clone() };
                self.store(&to, &w)?;
                return Ok(self.temp(t0, o));
            }
            "lessThan" | "lessThanEqual" | "greaterThan" | "greaterThanEqual" if count == 2 && t0 == ty(1) && size(0) > 1 && base(0).is_some_and(|b| b != B) => {
                let op = match n {
                    "lessThan" => "<",
                    "lessThanEqual" => "<=",
                    "greaterThan" => ">",
                    _ => ">=",
                };
                let mut o = Vec::new();
                for i in 0..size(0) {
                    o.push(self.less(op, base(0).unwrap_or(F), r[0][i], r[1][i])?);
                }
                return Ok(self.temp(Ty::Num(B, 1, size(0) as u8), o));
            }
            "equal" | "notEqual" if count == 2 && t0 == ty(1) && size(0) > 1 && base(0).is_some() => {
                let f = match (n, base(0) == Some(F)) {
                    ("equal", true) => Bi::FEq,
                    ("equal", _) => Bi::IEq,
                    (_, true) => Bi::FNe,
                    _ => Bi::INe,
                };
                let o = self.each2(f, &r[0], &r[1])?;
                return Ok(self.temp(Ty::Num(B, 1, size(0) as u8), o));
            }
            "any" | "all" if count == 1 && base(0) == Some(B) && size(0) > 1 => {
                let mut o = r[0][0];
                for x in &r[0][1..] {
                    o = self.b(if n == "any" { Bi::Or } else { Bi::And }, o, *x)?;
                }
                return Ok(self.temp(BOOL, vec![o]));
            }
            "not" if count == 1 && base(0) == Some(B) && size(0) > 1 => {
                let o = self.each1(Un::Not, &r[0])?;
                return Ok(self.temp(t0, o));
            }
            "matrixCompMult" if count == 2 && t0 == ty(1) && matches!(t0, Ty::Num(_, 2.., _)) => {
                let o = self.each2(Bi::FMul, &r[0], &r[1])?;
                return Ok(self.temp(t0, o));
            }
            "outerProduct" if v3 && count == 2 && all_f && size(0) > 1 && size(1) > 1 => {
                let mut o = Vec::new();
                for c in &r[1] {
                    for x in &r[0] {
                        o.push(self.b(Bi::FMul, *x, *c)?);
                    }
                }
                return Ok(self.temp(Ty::Num(F, size(1) as u8, size(0) as u8), o));
            }
            "transpose" if v3 && count == 1 => {
                if let Ty::Num(_, c @ 2.., w) = t0 {
                    let o = (0..w as usize).flat_map(|i| (0..c as usize).map(move |j| (i, j))).map(|(i, j)| r[0][j * w as usize + i]).collect();
                    return Ok(self.temp(Ty::Num(F, w, c), o));
                }
            }
            "determinant" | "inverse" if v3 && count == 1 => {
                if let Ty::Num(_, c @ 2.., w) = t0
                    && c == w
                {
                    let k = c as usize;
                    let m = &r[0];
                    let mut cof = vec![0; k * k];
                    for col in 0..k {
                        for row in 0..k {
                            if n == "determinant" && col != 0 {
                                continue;
                            }
                            let cols: Vec<usize> = (0..k).filter(|x| *x != col).collect();
                            let rows: Vec<usize> = (0..k).filter(|x| *x != row).collect();
                            let d = self.minor(m, k, &cols, &rows)?;
                            cof[col * k + row] = if (col + row) % 2 == 1 { self.u(Un::FNeg, d)? } else { d };
                        }
                    }
                    let det = self.dot(&m[..k], &cof[..k])?;
                    if n == "determinant" {
                        return Ok(self.temp(FLOAT, vec![det]));
                    }
                    let i = self.u(Un::Rcp, det)?;
                    let mut o = Vec::new();
                    for col in 0..k {
                        for row in 0..k {
                            o.push(self.b(Bi::FMul, cof[row * k + col], i)?);
                        }
                    }
                    return Ok(self.temp(t0, o));
                }
            }
            _ => {}
        }
        self.wrong(none())
    }
    fn minor(&mut self, m: &[Reg], k: usize, cols: &[usize], rows: &[usize]) -> Res<Reg> {
        if cols.len() == 1 {
            return Ok(m[cols[0] * k + rows[0]]);
        }
        let mut sum = None;
        for (i, r) in rows.iter().enumerate() {
            let rest: Vec<usize> = rows.iter().filter(|x| *x != r).copied().collect();
            let d = self.minor(m, k, &cols[1..], &rest)?;
            let p = self.b(Bi::FMul, m[cols[0] * k + r], d)?;
            sum = Some(match sum {
                None => p,
                Some(s) => self.b(if i % 2 == 1 { Bi::FSub } else { Bi::FAdd }, s, p)?,
            });
        }
        Ok(sum.unwrap_or(0))
    }
    fn dot(&mut self, a: &[Reg], b: &[Reg]) -> Res<Reg> {
        let mut t = None;
        for (x, y) in a.iter().zip(b) {
            let m = self.b(Bi::FMul, *x, *y)?;
            t = Some(match t {
                None => m,
                Some(t) => self.add(t, m)?,
            });
        }
        Ok(t.unwrap_or(0))
    }

    /// `texture…(sampler, …)`; `None` = there is no such function.
    fn texture(&mut self, n: &str, s: Samp, args: &[Val]) -> Res<Option<Val>> {
        let v3 = self.version == 300;
        let mut r = Vec::new();
        for a in args {
            r.push(self.load(a)?);
        }
        let f = |i: usize, k: u8| args.get(i).is_some_and(|a| a.ty == vecf(k));
        let w = |i: usize, k: u8| args.get(i).is_some_and(|a| a.ty == Ty::Num(Base::I, 1, k));
        // How many numbers a place has.
        let dim = if s.dim == Dim::D2 { 2 } else { 3u8 };
        let mut op = TexOp { dim: s.dim, level: Level::Own, compare: s.shadow, offset: [0; 3] };
        let zero = self.k(0);
        let mut a = vec![zero; TEX_ARGS as usize];
        let result = |c: &Self, v: Vec<Reg>| c.temp(Ty::Num(s.base, 1, 4), v);
        let mut proj = false;
        let mut next;
        if v3 {
            let Some(rest) = n.strip_prefix("texture").or(if n == "texelFetch" || n == "texelFetchOffset" { Some(n) } else { None }) else { return Ok(None) };
            if rest == "Size" {
                if !w(1, 1) || args.len() != 2 {
                    return Ok(None);
                }
                op.level = Level::Size;
                a[4] = r[1][0];
                let o = self.tex(op, r[0][0], &a)?;
                let k = if matches!(s.dim, Dim::D2 | Dim::Cube) { 2 } else { 3 };
                return Ok(Some(self.temp(Ty::Num(Base::I, 1, k), o[..k as usize].to_vec())));
            }
            let (mut rest, mut offset) = (rest, false);
            if let Some(x) = rest.strip_suffix("Offset") {
                rest = x;
                offset = true;
            }
            if rest == "texelFetch" {
                if s.shadow || s.dim == Dim::Cube || !w(1, dim) || !w(2, 1) {
                    return Ok(None);
                }
                op.level = Level::Fetch;
                a[..dim as usize].copy_from_slice(&r[1]);
                a[4] = r[2][0];
                next = 3;
            } else {
                if let Some(x) = rest.strip_prefix("Proj") {
                    proj = true;
                    rest = x;
                }
                if proj && (s.dim == Dim::Cube || s.dim == Dim::Layers) {
                    return Ok(None);
                }
                let p = match (s.shadow, proj) {
                    (false, false) => dim,
                    (false, true) if f(1, 4) => 4,
                    (false, true) => dim + 1,
                    (true, true) => 4,
                    (true, false) => dim + 1,
                };
                if !f(1, p) {
                    return Ok(None);
                }
                a[..dim as usize].copy_from_slice(&r[1][..dim as usize]);
                if s.shadow {
                    a[3] = r[1][if s.dim == Dim::D2 { 2 } else { 3 }];
                }
                if proj {
                    let q = *r[1].last().unwrap_or(&zero);
                    for x in a.iter_mut().take(4) {
                        if *x != zero {
                            *x = self.b(Bi::FDiv, *x, q)?;
                        }
                    }
                }
                next = 2;
                match rest {
                    "Lod" => {
                        if !f(2, 1) || (s.shadow && s.dim != Dim::D2) {
                            return Ok(None);
                        }
                        op.level = Level::Given;
                        a[4] = r[2][0];
                        next = 3;
                    }
                    "Grad" => {
                        let g = if s.dim == Dim::Layers { 2 } else { dim };
                        if !f(2, g) || !f(3, g) {
                            return Ok(None);
                        }
                        op.level = Level::Grad;
                        a[5..5 + g as usize].copy_from_slice(&r[2]);
                        a[8..8 + g as usize].copy_from_slice(&r[3]);
                        next = 4;
                    }
                    "" => {}
                    _ => return Ok(None),
                }
            }
            if offset {
                let k = if s.dim == Dim::D3 { 3 } else { 2u8 };
                if !w(next, k) || s.dim == Dim::Cube {
                    return Ok(None);
                }
                for i in 0..k as usize {
                    match self.value(r[next][i]) {
                        Some(v) if (-8..8).contains(&(v as i32)) => op.offset[i] = v as i32,
                        _ => return self.wrong("the offset of a texture must be constant, between -8 and 7"),
                    }
                }
                next += 1;
            }
        } else {
            let grad = self.extensions.iter().any(|e| e == "GL_EXT_shader_texture_lod");
            let cube = n.starts_with("textureCube");
            let Some(rest) = n.strip_prefix(if cube { "textureCube" } else { "texture2D" }) else { return Ok(None) };
            if cube != (s.dim == Dim::Cube) {
                return Ok(None);
            }
            let rest = match rest.strip_suffix("EXT") {
                Some(x) if grad => x,
                Some(_) => return Ok(None),
                None if self.set.fragment && rest.ends_with("Lod") => return Ok(None),
                None if rest.ends_with("Grad") => return Ok(None),
                None => rest,
            };
            let rest = match rest.strip_prefix("Proj") {
                Some(x) if !cube => {
                    proj = true;
                    x
                }
                _ => rest,
            };
            let p = if proj && f(1, 4) { 4 } else { dim + proj as u8 };
            if !f(1, p) {
                return Ok(None);
            }
            a[..dim as usize].copy_from_slice(&r[1][..dim as usize]);
            if proj {
                let q = *r[1].last().unwrap_or(&zero);
                for x in a.iter_mut().take(2) {
                    *x = self.b(Bi::FDiv, *x, q)?;
                }
            }
            next = 2;
            match rest {
                "Lod" => {
                    if !f(2, 1) {
                        return Ok(None);
                    }
                    op.level = Level::Given;
                    a[4] = r[2][0];
                    next = 3;
                }
                "Grad" => {
                    if !f(2, dim) || !f(3, dim) {
                        return Ok(None);
                    }
                    op.level = Level::Grad;
                    a[5..5 + dim as usize].copy_from_slice(&r[2]);
                    a[8..8 + dim as usize].copy_from_slice(&r[3]);
                    next = 4;
                }
                "" => {}
                _ => return Ok(None),
            }
        }
        if op.level == Level::Own && self.set.fragment && f(next, 1) && !(s.shadow && s.dim == Dim::Layers) {
            a[4] = r[next][0];
            next += 1;
        }
        if next != args.len() {
            return Ok(None);
        }
        if op.level == Level::Own && !self.set.fragment {
            // (A vertex has no neighbours: the first level.)
            op.level = Level::Given;
        }
        let o = self.tex(op, r[0][0], &a)?;
        Ok(Some(if s.shadow { self.temp(FLOAT, vec![o[0]]) } else { result(self, o) }))
    }
    fn tex(&mut self, op: TexOp, sampler: Reg, a: &[Reg]) -> Res<Vec<Reg>> {
        let which = match self.tex.iter().position(|t| *t == op) {
            Some(i) => i,
            None => {
                self.tex.push(op);
                self.tex.len() - 1
            }
        };
        let args = self.row(a)?;
        let d = self.room(4)?;
        self.emit(Ins::Tex(which as u32, d, sampler, args));
        Ok((0..4).map(|i| d + i).collect())
    }

    // ---- the end

    fn finish(mut self) -> Res<Shader> {
        let Some(main) = self.functions.iter().position(|f| &*f.name == "main" && f.code.is_some()) else { return self.wrong("'main' : missing main()") };
        // What can be reached from main. A function that reaches itself is not allowed.
        let n = self.functions.len();
        let mut state = vec![0u8; n];
        let mut todo = vec![(main, 0usize)];
        state[main] = 1;
        let mut order = Vec::new();
        while let Some((f, i)) = todo.pop() {
            match self.functions[f].calls.get(i).map(|c| *c as usize) {
                Some(c) => {
                    todo.push((f, i + 1));
                    if state[c] == 1 {
                        return self.wrong(format!("'{}' : recursive function call", self.functions[c].name));
                    }
                    if state[c] == 0 {
                        if self.functions[c].code.is_none() {
                            return self.wrong(format!("'{}' : the function has no body", self.functions[c].name));
                        }
                        state[c] = 1;
                        todo.push((c, 0));
                    }
                }
                None => {
                    state[f] = 2;
                    order.push(f);
                }
            }
        }
        for f in &order {
            for u in &self.functions[*f].uses {
                if u >> 31 == 1 {
                    if let Some(b) = self.blocks.get_mut((u & !(1 << 31)) as usize) {
                        b.used = true;
                    }
                } else if let Some(g) = self.globals.get_mut(*u as usize) {
                    g.used = true;
                }
            }
        }
        // What the program writes begins as zero.
        let zero = self.k(0);
        let (consts_at, uniforms_at) = (self.top, self.top + self.consts.len() as u32);
        let place = move |r: Reg| match r & ROW {
            0 => r,
            CONST => consts_at + (r & !ROW),
            _ => uniforms_at + (r & !ROW),
        };
        let mut program = run::Program { code: Vec::new(), tex: core::mem::take(&mut self.tex), starts: vec![0; n], regs: uniforms_at + self.uniforms };
        let own_out = ["gl_Position", "gl_PointSize", "gl_FragColor", "gl_FragData", "gl_FragDepth", "gl_FragDepthEXT"];
        let mut code = Vec::new();
        for g in &self.globals {
            if g.kind == Kind::Out || own_out.contains(&&*g.name) {
                code.extend((0..g.ty.size()).map(|i| Ins::Mov(g.reg + i, zero)));
            }
        }
        code.extend(core::mem::take(&mut self.init));
        code.push(Ins::Call(main as u32));
        code.push(Ins::End);
        let mut push = |code: Vec<Ins>| {
            let at = program.code.len() as u32;
            program.code.extend(code.into_iter().map(|i| moved(i, &place, at)));
            at
        };
        push(code);
        let mut starts = vec![0; n];
        for f in order {
            starts[f] = push(self.functions[f].code.take().unwrap_or_default());
        }
        program.starts = starts;
        // The registers that others look at: the variables of the whole program, and those read at unknown places.
        let mut kept = vec![false; program.regs as usize];
        let own = self.globals.iter().filter(|g| g.kind != Kind::Uniform).map(|g| (g.reg, g.ty.size()));
        for (r, n) in own.chain(self.far.iter().copied()) {
            (0..n).filter_map(|i| usize::try_from(place(r) + i).ok()).for_each(|i| {
                if let Some(k) = kept.get_mut(i) {
                    *k = true;
                }
            });
        }
        tidy(&mut program, &kept, consts_at);
        if program.regs > MOST_REGS * 2 || program.code.len() > 2 * MOST_CODE {
            return self.wrong("the program is too large");
        }
        for g in &mut self.globals {
            g.reg = place(g.reg);
        }
        for b in &mut self.blocks {
            b.reg = place(b.reg);
        }
        self.own.depth_range = place(self.own.depth_range);
        let used = |n: &str| self.globals.iter().any(|g| &*g.name == n && g.used);
        Ok(Shader {
            version: self.version,
            uses_depth: used("gl_FragDepth") || used("gl_FragDepthEXT"),
            uses_color: used("gl_FragColor"),
            uses_data: used("gl_FragData"),
            uses_point_size: used("gl_PointSize"),
            program,
            consts: (consts_at, self.consts),
            globals: self.globals,
            blocks: self.blocks,
            own: self.own,
            discards: self.discards,
        })
    }
}

fn n_out(a: &[Reg], b: &[Reg]) -> usize {
    a.len().max(b.len())
}

fn made(i: &Ins) -> Option<Reg> {
    match *i {
        Ins::U(_, d, _) | Ins::B(_, d, ..) | Ins::Mad(d, ..) | Ins::Sel(d, ..) | Ins::Mov(d, _) | Ins::Load(d, ..) => Some(d),
        _ => None,
    }
}
fn remake(i: &mut Ins, to: Reg) {
    if let Ins::U(_, d, _) | Ins::B(_, d, ..) | Ins::Mad(d, ..) | Ins::Sel(d, ..) | Ins::Mov(d, _) | Ins::Load(d, ..) = i {
        *d = to;
    }
}
fn reads(i: &Ins) -> [Reg; 3] {
    match *i {
        Ins::U(_, _, a) | Ins::Mov(_, a) => [a; 3],
        Ins::B(_, _, a, b) => [a, b, b],
        Ins::Mad(_, a, b, c) | Ins::Sel(_, a, b, c) => [a, b, c],
        // (A far place may be any of them: `put` is told that it reads what it must not change.)
        Ins::Load(_, b, o) => [b, o, o],
        _ => [u32::MAX; 3],
    }
}
/// The instruction with its registers and jumps in their last place.
fn moved(i: Ins, r: &dyn Fn(Reg) -> Reg, at: u32) -> Ins {
    match i {
        Ins::U(o, d, a) => Ins::U(o, r(d), r(a)),
        Ins::B(o, d, a, b) => Ins::B(o, r(d), r(a), r(b)),
        Ins::Mad(d, a, b, c) => Ins::Mad(r(d), r(a), r(b), r(c)),
        Ins::Sel(d, c, a, b) => Ins::Sel(r(d), r(c), r(a), r(b)),
        Ins::Mov(d, a) => Ins::Mov(r(d), r(a)),
        Ins::MovOn(d, a) => Ins::MovOn(r(d), r(a)),
        Ins::Load(d, b, o) => Ins::Load(r(d), r(b), r(o)),
        Ins::Store(b, o, v) => Ins::Store(r(b), r(o), r(v)),
        Ins::Tex(t, d, s, a) => Ins::Tex(t, r(d), r(s), r(a)),
        Ins::If(c, t) => Ins::If(r(c), t + at),
        Ins::Else(t) => Ins::Else(t + at),
        Ins::Test(c, t) => Ins::Test(r(c), t + at),
        Ins::Back(t) => Ins::Back(t + at),
        Ins::Case(c) => Ins::Case(r(c)),
        other => other,
    }
}

/// Every register that an instruction reads.
fn all_reads(i: &Ins, tex: &[TexOp], mut f: impl FnMut(Reg)) {
    match *i {
        Ins::U(_, _, a) | Ins::Mov(_, a) | Ins::MovOn(_, a) | Ins::If(a, _) | Ins::Test(a, _) | Ins::Case(a) => f(a),
        Ins::B(_, _, a, b) => [a, b].into_iter().for_each(f),
        Ins::Mad(_, a, b, c) | Ins::Sel(_, a, b, c) | Ins::Store(a, b, c) => [a, b, c].into_iter().for_each(f),
        Ins::Load(_, b, o) => [b, o].into_iter().for_each(f),
        Ins::Tex(t, _, s, a) => {
            f(s);
            let Some(op) = tex.get(t as usize) else { return };
            let n = if op.dim == Dim::D2 { 2 } else { 3 };
            (0..n).for_each(|k| f(a + k));
            if op.compare {
                f(a + 3);
            }
            if op.level == Level::Grad {
                (5..TEX_ARGS).for_each(|k| f(a + k));
            } else {
                f(a + 4);
            }
        }
        _ => {}
    }
}
/// The registers that it writes: the first, and how many.
fn writes(i: &Ins) -> Option<(Reg, u32)> {
    match *i {
        Ins::MovOn(d, _) => Some((d, 1)),
        Ins::Tex(_, d, ..) => Some((d, 4)),
        _ => made(i).map(|d| (d, 1)),
    }
}

/// Takes out of a finished program what nobody needs: copies of things that do not change, and numbers nobody reads.
fn tidy(p: &mut run::Program, kept: &[bool], consts_at: Reg) {
    let n = kept.len();
    let mut count = vec![0u8; n];
    for i in &p.code {
        if let Some((d, k)) = writes(i) {
            (d..d + k).for_each(|r| if let Some(c) = count.get_mut(r as usize) { *c = c.saturating_add(1) });
        }
    }
    // A register written once, as a copy of one that is written once (or never), is that other one.
    let mut same: Vec<Reg> = (0..n as u32).collect();
    for i in &p.code {
        if let Ins::Mov(d, a) = *i
            && let (Some(1), Some(false), Some(false)) = (count.get(d as usize).copied(), kept.get(d as usize), kept.get(a as usize))
            && (a >= consts_at || count.get(a as usize) == Some(&1))
        {
            same[d as usize] = same[a as usize];
        }
    }
    let to = |r: Reg| {
        let mut r = r;
        for _ in 0..8 {
            let s = same.get(r as usize).copied().unwrap_or(r);
            if s == r {
                break;
            }
            r = s;
        }
        r
    };
    for i in &mut p.code {
        match i {
            Ins::U(_, _, a) | Ins::Mov(_, a) | Ins::MovOn(_, a) | Ins::If(a, _) | Ins::Test(a, _) | Ins::Case(a) | Ins::Tex(_, _, a, _) => *a = to(*a),
            Ins::B(_, _, a, b) => (*a, *b) = (to(*a), to(*b)),
            Ins::Mad(_, a, b, c) | Ins::Sel(_, a, b, c) => (*a, *b, *c) = (to(*a), to(*b), to(*c)),
            Ins::Load(_, _, o) => *o = to(*o),
            Ins::Store(_, o, v) => (*o, *v) = (to(*o), to(*v)),
            _ => {}
        }
    }
    let mut gone = vec![false; p.code.len()];
    for _ in 0..12 {
        let mut read = kept.to_vec();
        for (i, g) in p.code.iter().zip(&gone) {
            if !g {
                all_reads(i, &p.tex, |r| if let Some(x) = read.get_mut(r as usize) { *x = true });
            }
        }
        let mut any = false;
        for (i, g) in p.code.iter().zip(&mut gone) {
            if !*g
                && let Some((d, k)) = writes(i)
                && (d..d + k).all(|r| !read.get(r as usize).copied().unwrap_or(true))
            {
                *g = true;
                any = true;
            }
        }
        if !any {
            break;
        }
    }
    let mut place = Vec::with_capacity(gone.len() + 1);
    let mut at = 0;
    for g in &gone {
        place.push(at);
        at += !*g as u32;
    }
    place.push(at);
    let go = |t: u32| place.get(t as usize).copied().unwrap_or(at);
    let mut k = 0;
    p.code.retain(|_| {
        k += 1;
        !gone[k - 1]
    });
    for i in &mut p.code {
        if let Ins::If(_, t) | Ins::Else(t) | Ins::Test(_, t) | Ins::Back(t) = i {
            *t = go(*t);
        }
    }
    p.starts.iter_mut().for_each(|s| *s = go(*s));
}
