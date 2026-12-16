//! Checks the body of a function (core specification 3.0, §3.3 and the algorithm in the appendix, §7.3) and, in the same
//! pass, turns it into our own code.
//!
//! The own code has no stack: because the height of the stack is known everywhere, each place of it is a fixed slot of
//! the frame, after the locals. An instruction names the slots it reads and the one it writes, so `local.get` mostly
//! costs nothing. The frame: the locals (the parameters first), then the places of the stack.

use super::module::{Bad, Module, Reader, bad};
use super::simd::{self, Kind};
use super::types::*;
use alloc::collections::BTreeSet;
use alloc::rc::Rc;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Op {
    Unreachable,
    /// To `d`; with a condition: if slot `a` is not / is zero; if the reference in `a` is / is not null.
    Br,
    BrIf,
    BrIfZ,
    BrNull,
    BrNonNull,
    /// One of the `b` + 1 branches that follow, by slot `a`.
    BrTable,
    /// To `d`, if the comparison of the slots `a` and `b` (or of `a` and the number `b`) holds.
    BrEq,
    BrNe,
    BrLtS,
    BrLtU,
    BrGtS,
    BrGtU,
    BrLeS,
    BrLeU,
    BrGeS,
    BrGeU,
    BrEqI,
    BrNeI,
    BrLtSI,
    BrLtUI,
    BrGtSI,
    BrGtUI,
    BrLeSI,
    BrLeUI,
    BrGeSI,
    BrGeUI,
    /// `b` results from slot `a`.
    Return,
    /// Function `a`; the arguments and the results from slot `d`.
    Call,
    /// The function in table `x` at slot `a`, of type `b`; the one in slot `a`. Tail calls: in place of this frame.
    CallIndirect,
    CallRef,
    TailCall,
    TailIndirect,
    TailRef,
    Copy,
    CopyN,
    /// The 64 bits `a` (low) and `b` (high).
    Const,
    /// `a` if slot `x` is not zero, otherwise `b`.
    Select,
    GlobalGet,
    GlobalSet,
    /// The same for a global seen from outside.
    OpenGet,
    OpenSet,
    /// The next instruction is for memory `a`.
    OnMemory,
    /// The address for the next instruction: the 64-bit slot `a` + the 64-bit number in the instruction after.
    Addr64,
    Number,
    I32Load,
    I64Load,
    I32Load8S,
    I32Load8U,
    I32Load16S,
    I32Load16U,
    I64Load8S,
    I64Load16S,
    I64Load32S,
    Store8,
    Store16,
    Store32,
    Store64,
    MemSize,
    MemGrow,
    MemCopy,
    MemFill,
    MemInit,
    DataDrop,
    TableGet,
    TableSet,
    TableSize,
    TableGrow,
    TableCopy,
    TableFill,
    TableInit,
    ElemDrop,
    RefFunc,
    RefIsNull,
    RefNonNull,
    I31New,
    I31GetS,
    I31GetU,
    I32Eqz,
    I32Eq,
    I32Ne,
    I32LtS,
    I32LtU,
    I32GtS,
    I32GtU,
    I32LeS,
    I32LeU,
    I32GeS,
    I32GeU,
    I64Eqz,
    I64Eq,
    I64Ne,
    I64LtS,
    I64LtU,
    I64GtS,
    I64GtU,
    I64LeS,
    I64LeU,
    I64GeS,
    I64GeU,
    F32Eq,
    F32Ne,
    F32Lt,
    F32Gt,
    F32Le,
    F32Ge,
    F64Eq,
    F64Ne,
    F64Lt,
    F64Gt,
    F64Le,
    F64Ge,
    I32Clz,
    I32Ctz,
    I32Popcnt,
    I32Add,
    I32Sub,
    I32Mul,
    I32DivS,
    I32DivU,
    I32RemS,
    I32RemU,
    I32And,
    I32Or,
    I32Xor,
    I32Shl,
    I32ShrS,
    I32ShrU,
    I32Rotl,
    I32Rotr,
    I64Clz,
    I64Ctz,
    I64Popcnt,
    I64Add,
    I64Sub,
    I64Mul,
    I64DivS,
    I64DivU,
    I64RemS,
    I64RemU,
    I64And,
    I64Or,
    I64Xor,
    I64Shl,
    I64ShrS,
    I64ShrU,
    I64Rotl,
    I64Rotr,
    // The same with a number (sign-extended) as the second operand.
    I32EqI,
    I32NeI,
    I32LtSI,
    I32LtUI,
    I32GtSI,
    I32GtUI,
    I32LeSI,
    I32LeUI,
    I32GeSI,
    I32GeUI,
    I32AddI,
    I32MulI,
    I32AndI,
    I32OrI,
    I32XorI,
    I32ShlI,
    I32ShrSI,
    I32ShrUI,
    I64EqI,
    I64AddI,
    I64MulI,
    I64AndI,
    I64OrI,
    I64XorI,
    I64ShlI,
    I64ShrSI,
    I64ShrUI,
    F32Abs,
    F32Neg,
    F32Ceil,
    F32Floor,
    F32Trunc,
    F32Nearest,
    F32Sqrt,
    F32Add,
    F32Sub,
    F32Mul,
    F32Div,
    F32Min,
    F32Max,
    F32Copysign,
    F64Abs,
    F64Neg,
    F64Ceil,
    F64Floor,
    F64Trunc,
    F64Nearest,
    F64Sqrt,
    F64Add,
    F64Sub,
    F64Mul,
    F64Div,
    F64Min,
    F64Max,
    F64Copysign,
    I32TruncF32S,
    I32TruncF32U,
    I32TruncF64S,
    I32TruncF64U,
    I64ExtendS,
    I64ExtendU,
    I64TruncF32S,
    I64TruncF32U,
    I64TruncF64S,
    I64TruncF64U,
    F32FromI32S,
    F32FromI32U,
    F32FromI64S,
    F32FromI64U,
    F32Demote,
    F64FromI32S,
    F64FromI32U,
    F64FromI64S,
    F64FromI64U,
    F64Promote,
    I32Extend8,
    I32Extend16,
    I64Extend8,
    I64Extend16,
    I32SatF32S,
    I32SatF32U,
    I32SatF64S,
    I32SatF64U,
    I64SatF32S,
    I64SatF32U,
    I64SatF64S,
    I64SatF64U,
    /// Throws an exception: its tag `b`, its values from slot `a`; the one in slot `a`; the one kept in the hidden slot `a`.
    Throw,
    ThrowRef,
    Rethrow,
    /// The vector instruction `x`; what does not fit is in the `Number` before it.
    Simd,
    /// The high half of slot `d`: the 64 bits `a` (low) and `b` (high).
    ConstHigh,
    /// The same as without V, for both halves of the slots.
    CopyV,
    CopyNV,
    SelectV,
    GlobalGetV,
    GlobalSetV,
    OpenGetV,
    OpenSetV,
    /// No change (the same bits seen as another type).
    Same,
}

/// One instruction: what it does, the slot it writes (or where it goes), what it reads.
#[derive(Clone, Copy, Debug)]
pub struct Ins {
    pub op: Op,
    pub x: u16,
    pub d: u32,
    pub a: u32,
    pub b: u32,
}

/// What happens to an exception thrown by the instructions `from .. to`.
pub struct Handler {
    pub from: u32,
    pub to: u32,
    pub catches: Vec<Catch>,
    /// It is passed on to the handlers that begin at this instruction or before (`delegate`); 0 = out of the function.
    pub pass: Option<u32>,
}

/// One kind of exception caught: those with a tag, or all.
#[derive(Clone, Copy)]
pub struct Catch {
    pub tag: Option<u32>,
    /// Where it goes on, and the slot where the values of the exception go, then (with `keep`) the exception itself.
    pub to: u32,
    pub slot: u32,
    pub keep: bool,
    /// The hidden slot that keeps the exception for `rethrow`.
    pub hidden: Option<u32>,
}

pub struct Code {
    pub ins: Vec<Ins>,
    /// The inner ones first.
    pub handlers: Vec<Handler>,
    pub params: usize,
    /// The locals with the parameters.
    pub locals: usize,
    /// How many slots the frame has.
    pub size: usize,
    /// In a function with vectors every slot has a second half (the high 64 bits), this much further; otherwise 0.
    pub high: usize,
}

/// The most slots a frame may have.
const MOST_SLOTS: usize = 65_000;

const I32_CMP: [Op; 10] = [Op::I32Eq, Op::I32Ne, Op::I32LtS, Op::I32LtU, Op::I32GtS, Op::I32GtU, Op::I32LeS, Op::I32LeU, Op::I32GeS, Op::I32GeU];
const I32_CMP_I: [Op; 10] = [Op::I32EqI, Op::I32NeI, Op::I32LtSI, Op::I32LtUI, Op::I32GtSI, Op::I32GtUI, Op::I32LeSI, Op::I32LeUI, Op::I32GeSI, Op::I32GeUI];
const BR_CMP: [Op; 10] = [Op::BrEq, Op::BrNe, Op::BrLtS, Op::BrLtU, Op::BrGtS, Op::BrGtU, Op::BrLeS, Op::BrLeU, Op::BrGeS, Op::BrGeU];
const BR_CMP_I: [Op; 10] = [Op::BrEqI, Op::BrNeI, Op::BrLtSI, Op::BrLtUI, Op::BrGtSI, Op::BrGtUI, Op::BrLeSI, Op::BrLeUI, Op::BrGeSI, Op::BrGeUI];
/// The place in the lists above of the opposite comparison.
const OPPOSITE: [usize; 10] = [1, 0, 8, 9, 6, 7, 4, 5, 2, 3];
const I64_CMP: [Op; 10] = [Op::I64Eq, Op::I64Ne, Op::I64LtS, Op::I64LtU, Op::I64GtS, Op::I64GtU, Op::I64LeS, Op::I64LeU, Op::I64GeS, Op::I64GeU];
const I32_BIN: [Op; 15] = [Op::I32Add, Op::I32Sub, Op::I32Mul, Op::I32DivS, Op::I32DivU, Op::I32RemS, Op::I32RemU, Op::I32And, Op::I32Or, Op::I32Xor, Op::I32Shl, Op::I32ShrS, Op::I32ShrU, Op::I32Rotl, Op::I32Rotr];
const I64_BIN: [Op; 15] = [Op::I64Add, Op::I64Sub, Op::I64Mul, Op::I64DivS, Op::I64DivU, Op::I64RemS, Op::I64RemU, Op::I64And, Op::I64Or, Op::I64Xor, Op::I64Shl, Op::I64ShrS, Op::I64ShrU, Op::I64Rotl, Op::I64Rotr];
const F_CMP: [Op; 12] = [Op::F32Eq, Op::F32Ne, Op::F32Lt, Op::F32Gt, Op::F32Le, Op::F32Ge, Op::F64Eq, Op::F64Ne, Op::F64Lt, Op::F64Gt, Op::F64Le, Op::F64Ge];
const F32_OPS: [Op; 14] = [Op::F32Abs, Op::F32Neg, Op::F32Ceil, Op::F32Floor, Op::F32Trunc, Op::F32Nearest, Op::F32Sqrt, Op::F32Add, Op::F32Sub, Op::F32Mul, Op::F32Div, Op::F32Min, Op::F32Max, Op::F32Copysign];
const F64_OPS: [Op; 14] = [Op::F64Abs, Op::F64Neg, Op::F64Ceil, Op::F64Floor, Op::F64Trunc, Op::F64Nearest, Op::F64Sqrt, Op::F64Add, Op::F64Sub, Op::F64Mul, Op::F64Div, Op::F64Min, Op::F64Max, Op::F64Copysign];
const CONV: [(Op, VT, VT); 30] = [
    (Op::Same, VT::I64, VT::I32),
    (Op::I32TruncF32S, VT::F32, VT::I32),
    (Op::I32TruncF32U, VT::F32, VT::I32),
    (Op::I32TruncF64S, VT::F64, VT::I32),
    (Op::I32TruncF64U, VT::F64, VT::I32),
    (Op::I64ExtendS, VT::I32, VT::I64),
    (Op::I64ExtendU, VT::I32, VT::I64),
    (Op::I64TruncF32S, VT::F32, VT::I64),
    (Op::I64TruncF32U, VT::F32, VT::I64),
    (Op::I64TruncF64S, VT::F64, VT::I64),
    (Op::I64TruncF64U, VT::F64, VT::I64),
    (Op::F32FromI32S, VT::I32, VT::F32),
    (Op::F32FromI32U, VT::I32, VT::F32),
    (Op::F32FromI64S, VT::I64, VT::F32),
    (Op::F32FromI64U, VT::I64, VT::F32),
    (Op::F32Demote, VT::F64, VT::F32),
    (Op::F64FromI32S, VT::I32, VT::F64),
    (Op::F64FromI32U, VT::I32, VT::F64),
    (Op::F64FromI64S, VT::I64, VT::F64),
    (Op::F64FromI64U, VT::I64, VT::F64),
    (Op::F64Promote, VT::F32, VT::F64),
    (Op::Same, VT::F32, VT::I32),
    (Op::Same, VT::F64, VT::I64),
    (Op::Same, VT::I32, VT::F32),
    (Op::Same, VT::I64, VT::F64),
    (Op::I32Extend8, VT::I32, VT::I32),
    (Op::I32Extend16, VT::I32, VT::I32),
    (Op::I64Extend8, VT::I64, VT::I64),
    (Op::I64Extend16, VT::I64, VT::I64),
    (Op::I64ExtendS, VT::I64, VT::I64),
];
const SAT: [(Op, VT, VT); 8] = [
    (Op::I32SatF32S, VT::F32, VT::I32),
    (Op::I32SatF32U, VT::F32, VT::I32),
    (Op::I32SatF64S, VT::F64, VT::I32),
    (Op::I32SatF64U, VT::F64, VT::I32),
    (Op::I64SatF32S, VT::F32, VT::I64),
    (Op::I64SatF32U, VT::F32, VT::I64),
    (Op::I64SatF64S, VT::F64, VT::I64),
    (Op::I64SatF64U, VT::F64, VT::I64),
];
/// Loads from 0x28, then stores from 0x36: what, the type of the value, the power of two of its size.
const LOADS: [(Op, VT, u32); 14] = [
    (Op::I32Load, VT::I32, 2),
    (Op::I64Load, VT::I64, 3),
    (Op::I32Load, VT::F32, 2),
    (Op::I64Load, VT::F64, 3),
    (Op::I32Load8S, VT::I32, 0),
    (Op::I32Load8U, VT::I32, 0),
    (Op::I32Load16S, VT::I32, 1),
    (Op::I32Load16U, VT::I32, 1),
    (Op::I64Load8S, VT::I64, 0),
    (Op::I32Load8U, VT::I64, 0),
    (Op::I64Load16S, VT::I64, 1),
    (Op::I32Load16U, VT::I64, 1),
    (Op::I64Load32S, VT::I64, 2),
    (Op::I32Load, VT::I64, 2),
];
const STORES: [(Op, VT, u32); 9] = [
    (Op::Store32, VT::I32, 2),
    (Op::Store64, VT::I64, 3),
    (Op::Store32, VT::F32, 2),
    (Op::Store64, VT::F64, 3),
    (Op::Store8, VT::I32, 0),
    (Op::Store16, VT::I32, 1),
    (Op::Store8, VT::I64, 0),
    (Op::Store16, VT::I64, 1),
    (Op::Store32, VT::I64, 2),
];

/// The instruction with a number in place of the second operand, if there is one (subtraction: the number negated).
fn with_number(op: Op, n: i64) -> Option<(Op, u32)> {
    let small = i32::try_from(n).ok()?;
    if let Some(i) = I32_CMP.iter().position(|o| *o == op) {
        return Some((I32_CMP_I[i], small as u32));
    }
    let o = match op {
        Op::I32Add => Op::I32AddI,
        Op::I32Sub => return Some((Op::I32AddI, small.wrapping_neg() as u32)),
        Op::I32Mul => Op::I32MulI,
        Op::I32And => Op::I32AndI,
        Op::I32Or => Op::I32OrI,
        Op::I32Xor => Op::I32XorI,
        Op::I32Shl => Op::I32ShlI,
        Op::I32ShrS => Op::I32ShrSI,
        Op::I32ShrU => Op::I32ShrUI,
        Op::I64Eq => Op::I64EqI,
        Op::I64Add => Op::I64AddI,
        Op::I64Sub if small != i32::MIN => return Some((Op::I64AddI, (-small) as u32)),
        Op::I64Mul => Op::I64MulI,
        Op::I64And => Op::I64AndI,
        Op::I64Or => Op::I64OrI,
        Op::I64Xor => Op::I64XorI,
        Op::I64Shl => Op::I64ShlI,
        Op::I64ShrS => Op::I64ShrSI,
        Op::I64ShrU => Op::I64ShrUI,
        _ => return None,
    };
    Some((o, small as u32))
}

/// Is this byte an instruction at all?
pub fn is_op(b: u8) -> bool {
    matches!(b, 0x00..=0x15 | 0x18..=0x1c | 0x1f..=0x26 | 0x28..=0xc4 | 0xd0..=0xd6 | 0xfb..=0xfd)
}

#[derive(Clone, Copy)]
struct Opd {
    ty: VT,
    /// The local whose value it still is; otherwise the value is in its own slot.
    local: Option<u32>,
}

struct Ctl {
    /// The byte of the instruction: 0x02 block, 0x03 loop, 0x04 if, 0x05 else.
    op: u8,
    sig: Rc<FuncType>,
    height: usize,
    /// From here to the end of the block nothing is reached.
    dead: bool,
    /// Was the block itself reached?
    live: bool,
    target: usize,
    patches: Vec<usize>,
    skip: Option<usize>,
    inits: usize,
    /// For `try`: the handler being made (its hidden slot).
    hidden: u32,
    catches: Vec<Catch>,
    /// The end of the part the handler watches, once known.
    watched: Option<u32>,
}

pub struct Maker<'a> {
    m: &'a Module,
    types: &'a mut Types,
    empty: Rc<FuncType>,
    code: Vec<Ins>,
    st: Vec<Opd>,
    /// All operands before this place are in their own slots.
    settled: usize,
    ctl: Vec<Ctl>,
    locals: Vec<VT>,
    /// Which locals have a value, where that matters; those given one since the function began.
    unset: BTreeSet<u32>,
    inits: Vec<u32>,
    /// The instruction that wrote the last operand, while it is also the last instruction.
    def: Option<usize>,
    /// The last operand, if it is a number just put there (with `def`).
    number: Option<i64>,
    most: usize,
    /// Does the function at hand use vectors?
    vectors: bool,
    handlers: Vec<Handler>,
    /// How many hidden slots the function needs.
    hidden: u32,
}

impl<'a> Maker<'a> {
    pub fn new(m: &'a Module, types: &'a mut Types) -> Self {
        Maker {
            m,
            types,
            empty: Rc::default(),
            code: Vec::new(),
            st: Vec::new(),
            settled: 0,
            ctl: Vec::new(),
            locals: Vec::new(),
            unset: BTreeSet::new(),
            inits: Vec::new(),
            def: None,
            number: None,
            most: 0,
            vectors: false,
            handlers: Vec::new(),
            hidden: 0,
        }
    }

    pub fn function(&mut self, ty: u32, body: &[u8]) -> Bad<Code> {
        let Some(ft) = self.types.func_type(ty).cloned() else { return bad("unknown type") };
        let mut r = Reader::new(body);
        self.locals.clear();
        self.locals.extend_from_slice(&ft.params);
        self.unset.clear();
        self.inits.clear();
        self.st.clear();
        self.settled = 0;
        self.ctl.clear();
        self.def = None;
        self.number = None;
        self.most = 0;
        self.hidden = 0;
        self.handlers.clear();
        self.vectors = ft.params.contains(&VT::V128) || ft.results.contains(&VT::V128);
        for _ in 0..r.count()? {
            let n = r.u32()? as usize;
            let t = r.vt(&|i| self.m.known(i))?;
            if n > 50_000 || self.locals.len() + n > 50_000 {
                return bad("too many locals");
            }
            self.vectors |= t == VT::V128;
            for _ in 0..n {
                if !t.has_default() {
                    self.unset.insert(self.locals.len() as u32);
                }
                self.locals.push(t);
            }
        }
        let results = ft.results.len();
        self.ctl.push(Ctl { op: 0x02, sig: ft.clone(), height: 0, dead: false, live: true, target: 0, patches: Vec::new(), skip: None, inits: 0, hidden: 0, catches: Vec::new(), watched: None });
        while !self.ctl.is_empty() {
            let op = r.u8()?;
            self.op(op, &mut r)?;
        }
        if !r.done() {
            return bad("operators remaining after end of function");
        }
        // The hidden slots come last.
        let first = (self.locals.len() + self.most).max(results).max(ft.params.len()) + 1;
        let size = first + self.hidden as usize;
        for i in self.code.iter_mut().filter(|i| i.op == Op::Rethrow) {
            i.a += first as u32;
        }
        let mut handlers = core::mem::take(&mut self.handlers);
        for c in handlers.iter_mut().flat_map(|h| &mut h.catches) {
            c.hidden = c.hidden.map(|h| h + first as u32);
        }
        if size > MOST_SLOTS {
            return bad("function too large");
        }
        let mut ins = core::mem::take(&mut self.code);
        ins.shrink_to_fit();
        let mut high = 0;
        if self.vectors {
            high = size;
            for i in &mut ins {
                i.op = match i.op {
                    Op::Copy => Op::CopyV,
                    Op::CopyN => Op::CopyNV,
                    Op::Select => Op::SelectV,
                    o => o,
                };
            }
        }
        Ok(Code { ins, handlers, params: ft.params.len(), locals: self.locals.len(), size: size + high, high })
    }

    // ------------------------------------------------------------------ the stack

    fn top(&self) -> Bad<&Ctl> {
        self.ctl.last().ok_or_else(|| "unexpected end".into())
    }

    fn live(&self) -> bool {
        self.ctl.last().is_some_and(|c| c.live && !c.dead)
    }

    #[inline]
    fn emit(&mut self, op: Op, x: u16, d: u32, a: u32, b: u32) {
        self.def = None;
        self.number = None;
        if self.live() {
            self.code.push(Ins { op, x, d, a, b });
        }
    }

    /// An instruction that writes the operand just pushed.
    #[inline]
    fn emit_def(&mut self, op: Op, d: u32, a: u32, b: u32) {
        self.emit(op, 0, d, a, b);
        if self.live() {
            self.def = Some(self.code.len() - 1);
        }
    }

    fn slot(&self, at: usize) -> u32 {
        (self.locals.len() + at) as u32
    }

    fn push(&mut self, ty: VT) -> u32 {
        self.vectors |= ty == VT::V128;
        self.st.push(Opd { ty, local: None });
        self.most = self.most.max(self.st.len());
        self.slot(self.st.len() - 1)
    }

    fn pop_any(&mut self) -> Bad<(VT, u32)> {
        let c = self.top()?;
        if self.st.len() == c.height {
            if c.dead {
                return Ok((VT::Bot, self.slot(self.st.len())));
            }
            return bad("type mismatch: nothing on the stack");
        }
        let Some(o) = self.st.pop() else { return bad("type mismatch") };
        let at = self.st.len();
        self.settled = self.settled.min(at);
        Ok((o.ty, o.local.unwrap_or(self.slot(at))))
    }

    fn pop(&mut self, want: VT) -> Bad<u32> {
        let (t, s) = self.pop_any()?;
        if t != want && !self.types.sub(t, want) {
            return bad(&alloc::format!("type mismatch: expected {}, found {}", want.name(), t.name()));
        }
        Ok(s)
    }

    /// Takes off values of these types; the last `n` are first put in their own slots. Returns the slot of the first.
    fn pop_all(&mut self, ts: &[VT]) -> Bad<u32> {
        self.settle_top(ts.len());
        for t in ts.iter().rev() {
            self.pop(*t)?;
        }
        Ok(self.slot(self.st.len()))
    }

    fn push_all(&mut self, ts: &[VT]) {
        for t in ts {
            self.push(*t);
        }
        self.def = None;
        self.number = None;
    }

    /// Brings the operands from place `from` on into their own slots.
    fn settle_from(&mut self, from: usize) {
        for i in from.max(self.settled)..self.st.len() {
            if let Some(l) = self.st[i].local.take() {
                let d = self.slot(i);
                self.emit(Op::Copy, 0, d, l, 0);
            }
        }
        if from <= self.settled {
            self.settled = self.st.len();
        }
    }

    fn settle_top(&mut self, n: usize) {
        self.settle_from(self.st.len().saturating_sub(n));
    }

    /// The rest of the block is never reached.
    fn stop(&mut self) {
        if let Some(c) = self.ctl.last_mut() {
            c.dead = true;
            self.st.truncate(c.height);
        }
        self.settled = self.settled.min(self.st.len());
        self.def = None;
        self.number = None;
    }

    // ------------------------------------------------------------------ blocks and branches

    fn block_type(&mut self, r: &mut Reader) -> Bad<Rc<FuncType>> {
        match r.peek() {
            Some(0x40) => {
                r.at += 1;
                Ok(self.empty.clone())
            }
            Some(b) if b & 0xc0 == 0x40 => {
                let t = r.vt(&|i| self.m.known(i))?;
                Ok(Rc::new(FuncType { params: Vec::new(), results: alloc::vec![t] }))
            }
            _ => {
                let i = r.i33()?;
                let t = u32::try_from(i).ok().and_then(|i| self.m.known(i)).and_then(|t| self.types.func_type(t));
                match t {
                    Some(t) => Ok(t.clone()),
                    None => bad("unknown type"),
                }
            }
        }
    }

    fn begin(&mut self, op: u8, sig: Rc<FuncType>, skip: Option<usize>) {
        let live = self.live();
        let height = self.st.len();
        self.ctl.push(Ctl { op, sig: sig.clone(), height, dead: false, live, target: self.code.len(), patches: Vec::new(), skip, inits: self.inits.len(), hidden: 0, catches: Vec::new(), watched: None });
        self.push_all(&sig.params);
        self.settled = self.settled.max(self.st.len());
    }

    /// The comparison that gave the last operand, taken back: it becomes part of the branch.
    fn comparison(&mut self, cond: u32) -> Option<Ins> {
        let i = self.def?;
        let ins = *self.code.get(i)?;
        if i + 1 != self.code.len() || ins.d != cond || !(ins.op == Op::I32Eqz || I32_CMP.contains(&ins.op) || I32_CMP_I.contains(&ins.op)) {
            return None;
        }
        self.code.pop();
        self.def = None;
        Some(ins)
    }

    /// A branch taken if slot `cond` is not zero (`yes`) or is zero. Returns its place, to be given a target.
    fn branch_if(&mut self, cond: u32, cmp: Option<Ins>, yes: bool) -> usize {
        match cmp {
            Some(c) if c.op == Op::I32Eqz => self.emit(if yes { Op::BrIfZ } else { Op::BrIf }, 0, 0, c.a, 0),
            Some(c) => {
                let (i, list) = match I32_CMP.iter().position(|o| *o == c.op) {
                    Some(i) => (i, &BR_CMP),
                    None => (I32_CMP_I.iter().position(|o| *o == c.op).unwrap_or(0), &BR_CMP_I),
                };
                self.emit(list[if yes { i } else { OPPOSITE[i] }], 0, 0, c.a, c.b);
            }
            None => self.emit(if yes { Op::BrIf } else { Op::BrIfZ }, 0, 0, cond, 0),
        }
        self.code.len().saturating_sub(1)
    }

    fn patch(&mut self, at: usize) {
        let here = self.code.len() as u32;
        if let Some(i) = self.code.get_mut(at) {
            i.d = here;
        }
        self.def = None;
        self.number = None;
    }

    /// What a branch to a label carries.
    fn label(&self, depth: u32) -> Bad<(usize, Vec<VT>)> {
        let Some(at) = self.ctl.len().checked_sub(1 + depth as usize) else { return bad("unknown label") };
        let c = &self.ctl[at];
        Ok((at, if c.op == 0x03 { c.sig.params.clone() } else { c.sig.results.clone() }))
    }

    /// Goes to the label at `at`, with the `n` values that start in slot `from`.
    fn go(&mut self, at: usize, n: usize, from: u32) {
        if !self.live() {
            return;
        }
        if at == 0 {
            self.emit(Op::Return, 0, 0, from, n as u32);
            return;
        }
        let d = self.slot(self.ctl[at].height);
        if n > 0 && d != from {
            if n == 1 { self.emit(Op::Copy, 0, d, from, 0) } else { self.emit(Op::CopyN, 0, d, from, n as u32) }
        }
        self.emit(Op::Br, 0, self.ctl[at].target as u32, 0, 0);
        if self.ctl[at].op != 0x03 {
            let i = self.code.len() - 1;
            self.ctl[at].patches.push(i);
        }
    }

    /// A conditional branch just emitted at `i` (its place), to the label at `at`.
    fn aim(&mut self, i: usize, at: usize) {
        if !self.live() {
            return;
        }
        if self.ctl[at].op == 0x03 {
            self.code[i].d = self.ctl[at].target as u32;
        } else {
            self.ctl[at].patches.push(i);
        }
    }

    fn br_if(&mut self, depth: u32) -> Bad<()> {
        let cond = self.pop(VT::I32)?;
        let cmp = if self.live() { self.comparison(cond) } else { None };
        let (at, ts) = self.label(depth)?;
        let from = self.pop_all(&ts)?;
        self.push_all(&ts);
        let straight = at > 0 && (ts.is_empty() || from == self.slot(self.ctl[at].height));
        if straight {
            let i = self.branch_if(cond, cmp, true);
            self.aim(i, at);
        } else {
            let i = self.branch_if(cond, cmp, false);
            self.go(at, ts.len(), from);
            if self.live() {
                self.patch(i);
            }
        }
        Ok(())
    }

    fn end(&mut self) -> Bad<()> {
        let Some(c) = self.ctl.last() else { return bad("unexpected end") };
        let sig = c.sig.clone();
        let height = c.height;
        let from = self.pop_all(&sig.results)?;
        if self.st.len() != height {
            return bad("type mismatch: values remaining on stack at end of block");
        }
        let at = self.ctl.len() - 1;
        if at == 0 {
            self.go(0, sig.results.len(), from);
        }
        let Some(c) = self.ctl.pop() else { return bad("unexpected end") };
        if c.op == 0x04 && sig.params != sig.results && !(sig.params.len() == sig.results.len() && sig.params.iter().zip(&sig.results).all(|(a, b)| self.types.sub(*a, *b))) {
            return bad("type mismatch: if without else");
        }
        self.undo_inits(c.inits);
        if matches!(c.op, 0x06 | 0x07 | 0x19 | 0x1f) && c.live {
            let to = c.watched.unwrap_or(self.code.len() as u32);
            self.handlers.push(Handler { from: c.target as u32, to, catches: c.catches, pass: None });
        }
        for i in c.patches.into_iter().chain(c.skip) {
            self.patch(i);
        }
        self.def = None;
        self.number = None;
        if at > 0 {
            self.push_all(&sig.results);
            self.settled = self.settled.max(self.st.len());
        }
        Ok(())
    }

    fn undo_inits(&mut self, to: usize) {
        while self.inits.len() > to {
            if let Some(l) = self.inits.pop() {
                self.unset.insert(l);
            }
        }
    }

    // ------------------------------------------------------------------ instructions

    fn local(&self, r: &mut Reader) -> Bad<(u32, VT)> {
        let i = r.u32()?;
        match self.locals.get(i as usize) {
            Some(t) => Ok((i, *t)),
            None => bad("unknown local"),
        }
    }

    /// Gives local `l` the value in slot `from`.
    fn set_local(&mut self, l: u32, from: u32) {
        // Operands that still are this local must be kept.
        for i in self.settled..self.st.len() {
            if self.st[i].local == Some(l) {
                let d = self.slot(i);
                self.emit(Op::Copy, 0, d, l, 0);
                self.st[i].local = None;
                self.def = None;
            }
        }
        if self.unset.remove(&l) {
            self.inits.push(l);
        }
        match self.def {
            Some(i) if i + 1 == self.code.len() && self.code[i].d == from => {
                self.code[i].d = l;
                self.def = None;
                self.number = None;
            }
            _ if from != l => self.emit(Op::Copy, 0, l, from, 0),
            _ => {}
        }
    }

    fn number_value(&mut self, ty: VT, v: u64) {
        let d = self.push(ty);
        self.emit_def(Op::Const, d, v as u32, (v >> 32) as u32);
        if self.live() {
            self.number = Some(if ty == VT::I32 { v as u32 as i32 as i64 } else { v as i64 });
        }
    }

    fn binary(&mut self, op: Op, t: VT, out: VT) -> Bad<()> {
        let number = self.number;
        let b = self.pop(t)?;
        if let Some((o, n)) = number.and_then(|n| with_number(op, n)) {
            if self.def.is_some_and(|i| i + 1 == self.code.len() && self.code[i].d == b) {
                self.code.pop();
                let a = self.pop(t)?;
                let d = self.push(out);
                self.emit_def(o, d, a, n);
                return Ok(());
            }
        }
        let a = self.pop(t)?;
        let d = self.push(out);
        self.emit_def(op, d, a, b);
        Ok(())
    }

    fn unary(&mut self, op: Op, t: VT, out: VT) -> Bad<()> {
        if op == Op::Same {
            // The same slot, under another type.
            let height = self.top()?.height;
            if self.st.len() > height {
                let Some(o) = self.st.last_mut() else { return bad("type mismatch") };
                if o.ty != t && o.ty != VT::Bot {
                    return bad("type mismatch");
                }
                o.ty = out;
            } else {
                self.pop(t)?;
                self.push(out);
            }
            self.def = None;
            self.number = None;
            return Ok(());
        }
        let a = self.pop(t)?;
        let d = self.push(out);
        self.emit_def(op, d, a, 0);
        Ok(())
    }

    fn table(&self, i: u32) -> Bad<(VT, VT)> {
        match self.m.tables.get(i as usize) {
            Some(t) if i < 65536 => Ok((t.elem, if t.limits.is64 { VT::I64 } else { VT::I32 })),
            _ => bad("unknown table"),
        }
    }

    /// The type of the addresses of memory `i`.
    fn memory(&self, i: u32) -> Bad<VT> {
        match self.m.memories.get(i as usize) {
            Some(l) => Ok(if l.is64 { VT::I64 } else { VT::I32 }),
            None => bad("unknown memory"),
        }
    }

    /// The alignment, the memory and the offset of a load or store.
    fn place(&self, r: &mut Reader, most: u32) -> Bad<(VT, u32, u64)> {
        let mut align = r.u32()?;
        if align >= 0x80 {
            return bad("malformed memop flags");
        }
        let mem = if align & 0x40 != 0 { r.u32()? } else { 0 };
        align &= 0x3f;
        let offset = r.u64()?;
        let t = self.memory(mem)?;
        if align > most {
            return bad("alignment must not be larger than natural");
        }
        if t == VT::I32 && offset > u32::MAX as u64 {
            return bad("offset out of range");
        }
        Ok((t, mem, offset))
    }

    /// What goes before a load or store: the address of a 64-bit memory, the choice of another memory.
    fn before(&mut self, t: VT, mem: u32, addr: u32, offset: u64) -> (u32, u32) {
        let mut out = (addr, offset as u32);
        if t == VT::I64 {
            let d = self.slot(self.st.len());
            self.most = self.most.max(self.st.len() + 1);
            self.emit(Op::Addr64, 0, d, addr, 0);
            self.emit(Op::Number, 0, 0, offset as u32, (offset >> 32) as u32);
            out = (d, 0);
        }
        if mem != 0 {
            self.emit(Op::OnMemory, 0, 0, mem, 0);
        }
        out
    }

    fn func_type(&self, t: u32) -> Bad<(u32, Rc<FuncType>)> {
        let t = self.m.known(t).and_then(|t| Some((t, self.types.func_type(t)?.clone())));
        t.ok_or_else(|| "unknown type".into())
    }

    fn tag(&self, t: u32) -> Bad<Rc<FuncType>> {
        match self.m.tags.get(t as usize).and_then(|t| self.types.func_type(*t)) {
            Some(t) => Ok(t.clone()),
            None => bad("unknown tag"),
        }
    }

    fn tail(&mut self, ft: &FuncType) -> Bad<()> {
        let want = self.ctl.first().map(|c| c.sig.clone()).unwrap_or_default();
        if ft.results.len() != want.results.len() || !ft.results.iter().zip(&want.results).all(|(a, b)| self.types.sub(*a, *b)) {
            return bad("type mismatch: results of a tail call");
        }
        Ok(())
    }

    /// A call: `op` with its slot of the function (or index), or the tail call in its place.
    fn call(&mut self, ft: &FuncType, ops: (Op, Op), tail: bool, x: u16, a: u32, b: u32) -> Bad<()> {
        if tail {
            self.tail(ft)?;
        }
        let from = self.pop_all(&ft.params)?;
        if tail {
            self.emit(ops.1, x, from, a, b);
            self.stop();
        } else {
            self.emit(ops.0, x, from, a, b);
            self.push_all(&ft.results);
        }
        Ok(())
    }

    /// One instruction, its first byte already read.
    fn op(&mut self, op: u8, r: &mut Reader) -> Bad<()> {
        match op {
            0x00 => {
                self.emit(Op::Unreachable, 0, 0, 0, 0);
                self.stop();
            }
            0x01 => {}
            0x02 | 0x03 => {
                let sig = self.block_type(r)?;
                self.settle_from(0);
                self.pop_all(&sig.params)?;
                self.def = None;
                self.begin(op, sig, None);
            }
            0x04 => {
                let sig = self.block_type(r)?;
                let cond = self.pop(VT::I32)?;
                let cmp = if self.live() { self.comparison(cond) } else { None };
                self.settle_from(0);
                self.pop_all(&sig.params)?;
                let live = self.live();
                let i = self.branch_if(cond, cmp, false);
                self.begin(op, sig, live.then_some(i));
            }
            0x05 => {
                let (sig, height) = match self.ctl.last() {
                    Some(c) if c.op == 0x04 => (c.sig.clone(), c.height),
                    _ => return bad("else without if"),
                };
                self.pop_all(&sig.results)?;
                if self.st.len() != height {
                    return bad("type mismatch: values remaining on stack at end of block");
                }
                let inits = self.ctl.last().map_or(0, |c| c.inits);
                if self.live() {
                    self.emit(Op::Br, 0, 0, 0, 0);
                    let i = self.code.len() - 1;
                    if let Some(c) = self.ctl.last_mut() {
                        c.patches.push(i);
                    }
                }
                let skip = self.ctl.last_mut().and_then(|c| {
                    c.op = 0x05;
                    c.dead = false;
                    c.skip.take()
                });
                if let Some(i) = skip {
                    self.patch(i);
                }
                self.undo_inits(inits);
                self.push_all(&sig.params);
                self.settled = self.settled.max(self.st.len());
            }
            0x06 => {
                let sig = self.block_type(r)?;
                self.settle_from(0);
                self.pop_all(&sig.params)?;
                // (So that no two blocks with handlers begin at the same instruction.)
                self.emit(Op::Same, 0, 0, 0, 0);
                let hidden = self.hidden;
                self.hidden += 1;
                self.begin(op, sig, None);
                if let Some(c) = self.ctl.last_mut() {
                    c.hidden = hidden;
                }
            }
            0x07 | 0x19 => {
                let tag = if op == 0x07 { Some(r.u32()?) } else { None };
                let (sig, height, from) = match self.ctl.last() {
                    Some(c) if matches!(c.op, 0x06 | 0x07) => (c.sig.clone(), c.height, c.op),
                    _ => return bad("catch without try"),
                };
                let values = match tag {
                    Some(t) => self.tag(t)?.params.clone(),
                    None => Vec::new(),
                };
                self.pop_all(&sig.results)?;
                if self.st.len() != height {
                    return bad("type mismatch: values remaining on stack at end of block");
                }
                let here = self.code.len() as u32;
                if self.live() {
                    self.emit(Op::Br, 0, 0, 0, 0);
                    let i = self.code.len() - 1;
                    if let Some(c) = self.ctl.last_mut() {
                        c.patches.push(i);
                    }
                }
                let (slot, to) = (self.slot(height), self.code.len() as u32);
                let inits = self.ctl.last().map_or(0, |c| c.inits);
                if let Some(c) = self.ctl.last_mut() {
                    if from == 0x06 {
                        c.watched = Some(here);
                    }
                    c.op = op;
                    c.dead = false;
                    c.catches.push(Catch { tag, to, slot, keep: false, hidden: Some(c.hidden) });
                }
                self.undo_inits(inits);
                self.push_all(&values);
                self.settled = self.settled.max(self.st.len());
            }
            0x18 => {
                let l = r.u32()?;
                match self.ctl.last() {
                    Some(c) if c.op == 0x06 => {}
                    _ => return bad("delegate without try"),
                }
                let Some(at) = (self.ctl.len() - 1).checked_sub(1 + l as usize) else { return bad("unknown label") };
                let pass = if at == 0 { 0 } else { self.ctl[at].target as u32 };
                let n = self.handlers.len();
                self.end()?;
                if let Some(h) = self.handlers.get_mut(n) {
                    h.pass = Some(pass);
                }
            }
            0x08 => {
                let t = r.u32()?;
                let ft = self.tag(t)?;
                let a = self.pop_all(&ft.params)?;
                self.emit(Op::Throw, 0, 0, a, t);
                self.stop();
            }
            0x09 => {
                let l = r.u32()?;
                let Some(at) = self.ctl.len().checked_sub(1 + l as usize) else { return bad("unknown label") };
                if !matches!(self.ctl[at].op, 0x07 | 0x19) {
                    return bad("rethrow not within a catch");
                }
                let h = self.ctl[at].hidden;
                self.emit(Op::Rethrow, 0, 0, h, 0);
                self.stop();
            }
            0x0a => {
                let a = self.pop(VT::Ref { null: true, heap: Heap::Exn })?;
                self.emit(Op::ThrowRef, 0, 0, a, 0);
                self.stop();
            }
            0x1f => {
                let sig = self.block_type(r)?;
                self.settle_from(0);
                self.pop_all(&sig.params)?;
                let live = self.live();
                let over = self.code.len();
                self.emit(Op::Br, 0, 0, 0, 0);
                let mut catches = Vec::new();
                let exn = VT::Ref { null: false, heap: Heap::Exn };
                for _ in 0..r.count()? {
                    let k = r.u8()?;
                    let tag = match k {
                        0 | 1 => Some(r.u32()?),
                        2 | 3 => None,
                        _ => return bad("malformed catch clause"),
                    };
                    let (at, ts) = self.label(r.u32()?)?;
                    let mut values = match tag {
                        Some(t) => self.tag(t)?.params.clone(),
                        None => Vec::new(),
                    };
                    if k & 1 == 1 {
                        values.push(exn);
                    }
                    if values.len() != ts.len() || !values.iter().zip(&ts).all(|(a, b)| self.types.sub(*a, *b)) {
                        return bad("type mismatch: values of a catch clause");
                    }
                    // Where the exception lands: its values in place, the branch to the label.
                    let slot = self.slot(self.st.len());
                    self.most = self.most.max(self.st.len() + values.len());
                    self.vectors |= values.contains(&VT::V128);
                    catches.push(Catch { tag, to: self.code.len() as u32, slot, keep: k & 1 == 1, hidden: None });
                    self.go(at, values.len(), slot);
                }
                if live {
                    self.patch(over);
                }
                self.emit(Op::Same, 0, 0, 0, 0);
                self.begin(op, sig, None);
                if let Some(c) = self.ctl.last_mut() {
                    c.catches = catches;
                }
            }
            0x0b => self.end()?,
            0x0c => {
                let (at, ts) = self.label(r.u32()?)?;
                let from = self.pop_all(&ts)?;
                self.go(at, ts.len(), from);
                self.stop();
            }
            0x0d => {
                let l = r.u32()?;
                self.br_if(l)?;
            }
            0x0e => {
                let n = r.count()?;
                let mut to = Vec::with_capacity(n + 1);
                for _ in 0..=n {
                    to.push(r.u32()?);
                }
                let i = self.pop(VT::I32)?;
                let (_, last) = self.label(to[n])?;
                let arity = last.len();
                self.settle_top(arity);
                let from = self.slot(self.st.len().saturating_sub(arity));
                for l in &to {
                    let (_, ts) = self.label(*l)?;
                    if ts.len() != arity {
                        return bad("type mismatch: labels with different numbers of values");
                    }
                    // Each label must be able to take the same values.
                    let (height, dead) = self.top().map(|c| (c.height, c.dead))?;
                    for (k, t) in ts.iter().enumerate() {
                        let ok = match (self.st.len() + k).checked_sub(arity) {
                            Some(p) if p >= height => self.types.sub(self.st[p].ty, *t),
                            _ => dead,
                        };
                        if !ok {
                            return bad("type mismatch");
                        }
                    }
                }
                if self.live() {
                    self.emit(Op::BrTable, 0, 0, i, n as u32);
                    let first = self.code.len();
                    for _ in &to {
                        self.emit(Op::Br, 0, 0, 0, 0);
                    }
                    for (k, l) in to.iter().enumerate() {
                        let (at, _) = self.label(*l)?;
                        let straight = at > 0 && (arity == 0 || from == self.slot(self.ctl[at].height));
                        if straight {
                            self.aim(first + k, at);
                        } else {
                            self.patch(first + k);
                            self.go(at, arity, from);
                        }
                    }
                }
                self.stop();
            }
            0x0f => {
                let ts = self.label(self.ctl.len() as u32 - 1)?.1;
                let from = self.pop_all(&ts)?;
                self.go(0, ts.len(), from);
                self.stop();
            }
            0x10 | 0x12 => {
                let f = r.u32()?;
                let Some(ft) = self.m.funcs.get(f as usize).and_then(|t| self.types.func_type(*t)).cloned() else { return bad("unknown function") };
                self.call(&ft, (Op::Call, Op::TailCall), op == 0x12, 0, f, 0)?;
            }
            0x11 | 0x13 => {
                let (t, ft) = self.func_type(r.u32()?)?;
                let table = r.u32()?;
                let (elem, at) = self.table(table)?;
                if !self.types.sub(elem, FUNCREF) {
                    return bad("type mismatch: not a table of functions");
                }
                let i = self.pop(at)?;
                self.call(&ft, (Op::CallIndirect, Op::TailIndirect), op == 0x13, table as u16, i, t)?;
            }
            0x14 | 0x15 => {
                let (t, ft) = self.func_type(r.u32()?)?;
                let f = self.pop(VT::Ref { null: true, heap: Heap::Idx(t) })?;
                self.call(&ft, (Op::CallRef, Op::TailRef), op == 0x15, 0, f, t)?;
            }
            0x1a => {
                self.pop_any()?;
            }
            0x1b | 0x1c => {
                let want = if op == 0x1c {
                    if r.count()? != 1 {
                        return bad("invalid result arity");
                    }
                    Some(r.vt(&|i| self.m.known(i))?)
                } else {
                    None
                };
                let c = self.pop(VT::I32)?;
                let (t, b, a) = match want {
                    Some(t) => (t, self.pop(t)?, self.pop(t)?),
                    None => {
                        let (t, b) = self.pop_any()?;
                        let (u, a) = self.pop_any()?;
                        if !t.is_num() || !u.is_num() || t != u && t != VT::Bot && u != VT::Bot {
                            return bad("type mismatch");
                        }
                        (if t == VT::Bot { u } else { t }, b, a)
                    }
                };
                let d = self.push(t);
                if c as usize >= MOST_SLOTS {
                    return bad("function too large");
                }
                self.emit_def(Op::Select, d, a, b);
                if let Some(i) = self.def {
                    self.code[i].x = c as u16;
                }
            }
            0x20 => {
                let (l, t) = self.local(r)?;
                if self.unset.contains(&l) {
                    return bad("uninitialized local");
                }
                self.push(t);
                if let Some(o) = self.st.last_mut() {
                    o.local = Some(l);
                }
                self.def = None;
                self.number = None;
            }
            0x21 => {
                let (l, t) = self.local(r)?;
                let from = self.pop(t)?;
                self.set_local(l, from);
            }
            0x22 => {
                let (l, t) = self.local(r)?;
                let from = self.pop(t)?;
                self.set_local(l, from);
                self.push(t);
                if let Some(o) = self.st.last_mut() {
                    o.local = Some(l);
                }
                self.def = None;
                self.number = None;
            }
            0x23 | 0x24 => {
                let i = r.u32()?;
                let Some(g) = self.m.globals.get(i as usize).copied() else { return bad("unknown global") };
                let open = self.m.global_open.get(i as usize).copied().unwrap_or(true);
                if op == 0x23 {
                    let d = self.push(g.ty);
                    let o = match (open, g.ty == VT::V128) {
                        (true, false) => Op::OpenGet,
                        (false, false) => Op::GlobalGet,
                        (true, true) => Op::OpenGetV,
                        (false, true) => Op::GlobalGetV,
                    };
                    self.emit_def(o, d, i, 0);
                } else {
                    if !g.mutable {
                        return bad("immutable global");
                    }
                    let a = self.pop(g.ty)?;
                    let o = match (open, g.ty == VT::V128) {
                        (true, false) => Op::OpenSet,
                        (false, false) => Op::GlobalSet,
                        (true, true) => Op::OpenSetV,
                        (false, true) => Op::GlobalSetV,
                    };
                    self.emit(o, 0, 0, a, i);
                }
            }
            0x25 => {
                let t = r.u32()?;
                let (elem, at) = self.table(t)?;
                let a = self.pop(at)?;
                let d = self.push(elem);
                self.emit_def(Op::TableGet, d, a, t);
            }
            0x26 => {
                let t = r.u32()?;
                let (elem, at) = self.table(t)?;
                let v = self.pop(elem)?;
                let a = self.pop(at)?;
                self.emit(Op::TableSet, 0, v, a, t);
            }
            0x28..=0x35 => {
                let (o, t, size) = LOADS[(op - 0x28) as usize];
                let (at, mem, offset) = self.place(r, size)?;
                let a = self.pop(at)?;
                let (a, off) = self.before(at, mem, a, offset);
                let d = self.push(t);
                self.emit_def(o, d, a, off);
            }
            0x36..=0x3e => {
                let (o, t, size) = STORES[(op - 0x36) as usize];
                let (at, mem, offset) = self.place(r, size)?;
                let v = self.pop(t)?;
                let a = self.pop(at)?;
                let (a, off) = self.before(at, mem, a, offset);
                self.emit(o, 0, v, a, off);
            }
            0x3f => {
                let i = r.u32()?;
                let t = self.memory(i)?;
                let d = self.push(t);
                self.emit_def(Op::MemSize, d, i, 0);
            }
            0x40 => {
                let i = r.u32()?;
                let t = self.memory(i)?;
                let a = self.pop(t)?;
                let d = self.push(t);
                self.emit(Op::MemGrow, 0, d, a, i);
            }
            0x41 => {
                let v = r.i32()?;
                self.number_value(VT::I32, v as u32 as u64);
            }
            0x42 => {
                let v = r.i64()?;
                self.number_value(VT::I64, v as u64);
            }
            0x43 => {
                let b = r.take(4)?;
                let d = self.push(VT::F32);
                self.emit_def(Op::Const, d, u32::from_le_bytes([b[0], b[1], b[2], b[3]]), 0);
            }
            0x44 => {
                let b = r.take(8)?;
                let d = self.push(VT::F64);
                self.emit_def(Op::Const, d, u32::from_le_bytes([b[0], b[1], b[2], b[3]]), u32::from_le_bytes([b[4], b[5], b[6], b[7]]));
            }
            0x45 => self.unary(Op::I32Eqz, VT::I32, VT::I32)?,
            0x46..=0x4f => self.binary(I32_CMP[(op - 0x46) as usize], VT::I32, VT::I32)?,
            0x50 => self.unary(Op::I64Eqz, VT::I64, VT::I32)?,
            0x51..=0x5a => self.binary(I64_CMP[(op - 0x51) as usize], VT::I64, VT::I32)?,
            0x5b..=0x66 => self.binary(F_CMP[(op - 0x5b) as usize], if op < 0x61 { VT::F32 } else { VT::F64 }, VT::I32)?,
            0x67..=0x69 => self.unary([Op::I32Clz, Op::I32Ctz, Op::I32Popcnt][(op - 0x67) as usize], VT::I32, VT::I32)?,
            0x6a..=0x78 => self.binary(I32_BIN[(op - 0x6a) as usize], VT::I32, VT::I32)?,
            0x79..=0x7b => self.unary([Op::I64Clz, Op::I64Ctz, Op::I64Popcnt][(op - 0x79) as usize], VT::I64, VT::I64)?,
            0x7c..=0x8a => self.binary(I64_BIN[(op - 0x7c) as usize], VT::I64, VT::I64)?,
            0x8b..=0x91 => self.unary(F32_OPS[(op - 0x8b) as usize], VT::F32, VT::F32)?,
            0x92..=0x98 => self.binary(F32_OPS[(op - 0x8b) as usize], VT::F32, VT::F32)?,
            0x99..=0x9f => self.unary(F64_OPS[(op - 0x99) as usize], VT::F64, VT::F64)?,
            0xa0..=0xa6 => self.binary(F64_OPS[(op - 0x99) as usize], VT::F64, VT::F64)?,
            0xa7..=0xc4 => {
                let (o, t, out) = CONV[(op - 0xa7) as usize];
                self.unary(o, t, out)?;
            }
            0xd0 => {
                let heap = r.heap(&|i| self.m.known(i))?;
                let d = self.push(VT::Ref { null: true, heap });
                self.emit_def(Op::Const, d, 0, 0);
            }
            0xd1 => {
                let (t, a) = self.pop_any()?;
                if !t.is_ref() {
                    return bad("type mismatch");
                }
                let d = self.push(VT::I32);
                self.emit_def(Op::RefIsNull, d, a, 0);
            }
            0xd2 => {
                let f = r.u32()?;
                let Some(t) = self.m.funcs.get(f as usize).copied() else { return bad("unknown function") };
                if !self.m.declared.contains(&f) {
                    return bad("undeclared function reference");
                }
                let d = self.push(VT::Ref { null: false, heap: Heap::Idx(t) });
                self.emit_def(Op::RefFunc, d, f, 0);
            }
            0xd3 => {
                let eq = VT::Ref { null: true, heap: Heap::Eq };
                self.binary(Op::I64Eq, eq, VT::I32)?;
            }
            0xd4 => {
                let (t, a) = self.pop_any()?;
                let t = match t {
                    VT::Ref { heap, .. } => VT::Ref { null: false, heap },
                    VT::Bot => VT::Bot,
                    _ => return bad("type mismatch"),
                };
                self.emit(Op::RefNonNull, 0, 0, a, 0);
                let d = self.push(t);
                if d != a {
                    self.emit_def(Op::Copy, d, a, 0);
                }
            }
            0xd5 => {
                let l = r.u32()?;
                let (t, a) = self.pop_any()?;
                let t = match t {
                    VT::Ref { heap, .. } => VT::Ref { null: false, heap },
                    VT::Bot => VT::Bot,
                    _ => return bad("type mismatch"),
                };
                let (at, ts) = self.label(l)?;
                let from = self.pop_all(&ts)?;
                self.push_all(&ts);
                self.emit(Op::BrNonNull, 0, 0, a, 0);
                let i = self.code.len().saturating_sub(1);
                self.go(at, ts.len(), from);
                if self.live() {
                    self.patch(i);
                }
                let d = self.push(t);
                if d != a {
                    self.emit_def(Op::Copy, d, a, 0);
                }
            }
            0xd6 => {
                let l = r.u32()?;
                let (at, mut ts) = self.label(l)?;
                self.settle_top(1);
                let (t, a) = self.pop_any()?;
                let t = match t {
                    VT::Ref { heap, .. } => VT::Ref { null: false, heap },
                    VT::Bot => VT::Bot,
                    _ => return bad("type mismatch"),
                };
                let n = ts.len();
                match ts.pop() {
                    Some(w) if w.is_ref() && self.types.sub(t, w) => {}
                    _ => return bad("type mismatch"),
                }
                let from = self.pop_all(&ts)?;
                self.push_all(&ts);
                self.emit(Op::BrNull, 0, 0, a, 0);
                let i = self.code.len().saturating_sub(1);
                self.go(at, n, from);
                if self.live() {
                    self.patch(i);
                }
            }
            0xfb => match r.u32()? {
                28 => self.unary(Op::I31New, VT::I32, VT::Ref { null: false, heap: Heap::I31 })?,
                29 => self.unary(Op::I31GetS, VT::Ref { null: true, heap: Heap::I31 }, VT::I32)?,
                30 => self.unary(Op::I31GetU, VT::Ref { null: true, heap: Heap::I31 }, VT::I32)?,
                0..=27 => return bad("garbage-collected objects are not supported yet"),
                _ => return bad("illegal opcode"),
            },
            0xfc => self.more(r)?,
            0xfd => {
                let x = r.u32()?;
                match simd::kind(x) {
                    Some(k) => self.vector(x, k, r)?,
                    None => return bad("illegal opcode"),
                }
            }
            _ => return bad("illegal opcode"),
        }
        Ok(())
    }

    /// The vector instruction `x`.
    fn vector(&mut self, x: u32, k: Kind, r: &mut Reader) -> Bad<()> {
        const V: VT = VT::V128;
        let number = |s: &mut Self, a: u32, b: u32| s.emit(Op::Number, 0, 0, a, b);
        let lane = |r: &mut Reader, n: u32| -> Bad<u32> {
            let l = r.u8()? as u32;
            if l < n { Ok(l) } else { bad("invalid lane index") }
        };
        let (out, a, b) = match k {
            Kind::Two | Kind::Shift => {
                let b = self.pop(if k == Kind::Two { V } else { VT::I32 })?;
                (V, self.pop(V)?, b)
            }
            Kind::One => (V, self.pop(V)?, 0),
            Kind::Three => {
                let c = self.pop(V)?;
                let b = self.pop(V)?;
                let a = self.pop(V)?;
                number(self, c, 0);
                (V, a, b)
            }
            Kind::Test => (VT::I32, self.pop(V)?, 0),
            Kind::Splat(t) => (V, self.pop(t)?, 0),
            Kind::Get(t, n) => {
                let l = lane(r, n as u32)?;
                (t, self.pop(V)?, l)
            }
            Kind::Put(t, n) => {
                let l = lane(r, n as u32)?;
                let v = self.pop(t)?;
                let a = self.pop(V)?;
                number(self, l, 0);
                (V, a, v)
            }
            Kind::Load(size) => {
                let (at, mem, offset) = self.place(r, size)?;
                let a = self.pop(at)?;
                let (a, off) = self.before(at, mem, a, offset);
                (V, a, off)
            }
            Kind::Store(size) => {
                let (at, mem, offset) = self.place(r, size)?;
                let v = self.pop(V)?;
                let a = self.pop(at)?;
                let (a, off) = self.before(at, mem, a, offset);
                self.emit(Op::Simd, x as u16, v, a, off);
                return Ok(());
            }
            Kind::LoadLane(size) | Kind::StoreLane(size) => {
                let (at, mem, offset) = self.place(r, size)?;
                let l = lane(r, 16 >> size)?;
                let v = self.pop(V)?;
                let a = self.pop(at)?;
                let (a, off) = self.before(at, mem, a, offset);
                number(self, l, v);
                if matches!(k, Kind::StoreLane(_)) {
                    self.emit(Op::Simd, x as u16, v, a, off);
                    return Ok(());
                }
                (V, a, off)
            }
            Kind::Const => {
                let b = r.take(16)?;
                let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
                let d = self.push(V);
                self.emit(Op::Const, 0, d, word(0), word(4));
                self.emit(Op::ConstHigh, 0, d, word(8), word(12));
                return Ok(());
            }
            Kind::Shuffle => {
                let l = r.take(16)?;
                if l.iter().any(|x| *x >= 32) {
                    return bad("invalid lane index");
                }
                let word = |i: usize| u32::from_le_bytes([l[i], l[i + 1], l[i + 2], l[i + 3]]);
                let b = self.pop(V)?;
                let a = self.pop(V)?;
                // Two numbers before it: the lanes.
                number(self, word(0), word(4));
                number(self, word(8), word(12));
                (V, a, b)
            }
        };
        let d = self.push(out);
        self.vectors = true;
        self.emit_def(Op::Simd, d, a, b);
        if let Some(i) = self.def {
            self.code[i].x = x as u16;
        }
        Ok(())
    }

    /// The instructions after the byte 0xfc.
    fn more(&mut self, r: &mut Reader) -> Bad<()> {
        let small = |a: VT, b: VT| if a == VT::I64 && b == VT::I64 { VT::I64 } else { VT::I32 };
        match r.u32()? {
            n @ 0..=7 => {
                let (o, t, out) = SAT[n as usize];
                self.unary(o, t, out)?;
            }
            8 => {
                let d = r.u32()?;
                let m = r.u32()?;
                let t = self.memory(m)?;
                match self.m.data_count {
                    None => return bad("data count section required"),
                    Some(n) if d >= n => return bad("unknown data segment"),
                    _ => {}
                }
                let a = self.pop_all(&[t, VT::I32, VT::I32])?;
                self.emit(Op::MemInit, 0, d, a, m);
            }
            9 => {
                let d = r.u32()?;
                match self.m.data_count {
                    None => return bad("data count section required"),
                    Some(n) if d >= n => return bad("unknown data segment"),
                    _ => {}
                }
                self.emit(Op::DataDrop, 0, 0, d, 0);
            }
            10 => {
                let (to, from) = (r.u32()?, r.u32()?);
                let (t, f) = (self.memory(to)?, self.memory(from)?);
                let a = self.pop_all(&[t, f, small(t, f)])?;
                self.emit(Op::MemCopy, 0, from, a, to);
            }
            11 => {
                let m = r.u32()?;
                let t = self.memory(m)?;
                let a = self.pop_all(&[t, VT::I32, t])?;
                self.emit(Op::MemFill, 0, 0, a, m);
            }
            12 => {
                let e = r.u32()?;
                let t = r.u32()?;
                let (elem, at) = self.table(t)?;
                let Some(s) = self.m.elems.get(e as usize) else { return bad("unknown elem segment") };
                if !self.types.sub(s.ty, elem) {
                    return bad("type mismatch");
                }
                let a = self.pop_all(&[at, VT::I32, VT::I32])?;
                self.emit(Op::TableInit, 0, e, a, t);
            }
            13 => {
                let e = r.u32()?;
                if e as usize >= self.m.elems.len() {
                    return bad("unknown elem segment");
                }
                self.emit(Op::ElemDrop, 0, 0, e, 0);
            }
            14 => {
                let (to, from) = (r.u32()?, r.u32()?);
                let ((te, t), (fe, f)) = (self.table(to)?, self.table(from)?);
                if !self.types.sub(fe, te) {
                    return bad("type mismatch");
                }
                let a = self.pop_all(&[t, f, small(t, f)])?;
                self.emit(Op::TableCopy, 0, from, a, to);
            }
            15 => {
                let t = r.u32()?;
                let (elem, at) = self.table(t)?;
                let a = self.pop_all(&[elem, at])?;
                let d = self.push(at);
                self.emit(Op::TableGrow, 0, d, a, t);
            }
            16 => {
                let t = r.u32()?;
                let (_, at) = self.table(t)?;
                let d = self.push(at);
                self.emit_def(Op::TableSize, d, t, 0);
            }
            17 => {
                let t = r.u32()?;
                let (elem, at) = self.table(t)?;
                let a = self.pop_all(&[at, elem, at])?;
                self.emit(Op::TableFill, 0, 0, a, t);
            }
            _ => return bad("illegal opcode"),
        }
        Ok(())
    }
}
