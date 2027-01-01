//! The syntax tree produced by the parser (ECMA-262 clauses 13-16).

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

pub type Str16 = Vec<u16>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarKind {
    Var,
    Let,
    Const,
    Using,
    AwaitUsing,
}

#[derive(Clone, Debug)]
pub struct VarDecl {
    pub target: Pattern,
    pub init: Option<Expr>,
    /// Where it begins in the source (for the lines in errors), like the last field of some statements and expressions.
    pub pos: u32,
}

#[derive(Clone, Debug)]
pub enum ForInit {
    Var(VarKind, Vec<VarDecl>),
    Expr(Expr),
}

/// Left side of `for (... in / of ...)`.
#[derive(Clone, Debug)]
pub enum ForHead {
    Var(VarKind, Pattern),
    Target(Pattern),
}

#[derive(Clone, Debug)]
pub struct Case {
    pub test: Option<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Expr(Expr, u32),
    Var(VarKind, Vec<VarDecl>),
    Block(Vec<Stmt>),
    Empty,
    If(Expr, Box<Stmt>, Option<Box<Stmt>>, u32),
    For { init: Option<ForInit>, test: Option<Expr>, update: Option<Expr>, body: Box<Stmt> },
    ForIn { head: ForHead, right: Expr, body: Box<Stmt> },
    ForOf { head: ForHead, right: Expr, body: Box<Stmt>, is_await: bool },
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    Continue(Option<String>),
    Break(Option<String>),
    Return(Option<Expr>, u32),
    With(Expr, Box<Stmt>),
    Switch(Expr, Vec<Case>),
    Labeled(String, Box<Stmt>),
    Throw(Expr, u32),
    Try { block: Vec<Stmt>, param: Option<Pattern>, handler: Option<Vec<Stmt>>, finalizer: Option<Vec<Stmt>> },
    Debugger,
    Function(Rc<Function>),
    Class(Rc<Class>),
    Import(Box<ImportDecl>),
    Export(Box<ExportDecl>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FnKind {
    Normal,
    Arrow,
    Method,
    Getter,
    Setter,
    ClassConstructor,
    DerivedConstructor,
    /// The initializer of class fields and static blocks.
    ClassField,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub pattern: Pattern,
    pub init: Option<Expr>,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: Option<String>,
    pub kind: FnKind,
    pub is_async: bool,
    pub is_generator: bool,
    pub params: Vec<Param>,
    pub rest: Option<Pattern>,
    pub body: Vec<Stmt>,
    /// Arrow functions with an expression body: `body` holds one `Return`.
    pub expression_body: bool,
    pub strict: bool,
    /// Source span (for `Function.prototype.toString`), in characters of `text`; a class's for its constructor.
    pub start: usize,
    pub end: usize,
    /// The whole source the function comes from (shared).
    pub text: Rc<crate::lexer::Source>,
    /// The body was only skipped (`body` is empty): it is read at the first call (`parser::lazy_body`).
    pub lazy: Option<LazyBody>,
}

/// Where a skipped function body starts, and what its reading needs (only the browser's own code is skipped).
#[derive(Clone, Copy, Debug)]
pub struct LazyBody {
    /// The first token after `{`.
    pub pos: usize,
    pub module: bool,
    pub max_depth: u32,
    /// For an arrow function: what the function around it allowed (`super`, `new.target`), read with its body.
    pub arrow: Option<ArrowCtx>,
}

/// What an arrow function's body may use from the function around it (part 363).
#[derive(Clone, Copy, Debug)]
pub struct ArrowCtx {
    pub super_prop: bool,
    pub super_call: bool,
    pub new_target: bool,
    pub no_arguments: bool,
}

#[derive(Clone, Debug)]
pub enum PropKey {
    Ident(String),
    Str(Str16),
    Num(f64),
    BigInt(String),
    Computed(Box<Expr>),
    Private(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropKind {
    Init,
    Get,
    Set,
    Method,
    /// `{ a }`
    Shorthand,
    /// `__proto__: value` (non-computed, non-shorthand)
    Proto,
}

#[derive(Clone, Debug)]
pub enum ObjProp {
    Prop { key: PropKey, kind: PropKind, value: Expr },
    Spread(Expr),
}

#[derive(Clone, Debug)]
pub enum ClassMember {
    Method { key: PropKey, kind: PropKind, is_static: bool, func: Rc<Function> },
    Field { key: PropKey, is_static: bool, init: Option<Rc<Function>> },
    /// `accessor x = init` (decorators proposal): a private field with a getter and a setter over it.
    Accessor { key: PropKey, is_static: bool, init: Option<Rc<Function>>, start: usize, end: usize },
    StaticBlock(Rc<Function>),
}

#[derive(Clone, Debug)]
pub struct Class {
    pub name: Option<String>,
    pub heritage: Option<Box<Expr>>,
    pub constructor: Option<Rc<Function>>,
    pub members: Vec<ClassMember>,
    pub start: usize,
    pub end: usize,
    pub text: Rc<crate::lexer::Source>,
}

#[derive(Clone, Debug)]
pub enum Pattern {
    Ident(String),
    /// A member expression target (only in assignment patterns).
    Expr(Box<Expr>),
    Object { props: Vec<(PropKey, Pattern, Option<Expr>)>, rest: Option<Box<Pattern>> },
    Array { elems: Vec<Option<(Pattern, Option<Expr>)>>, rest: Option<Box<Pattern>> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Plus,
    Not,
    BitNot,
    TypeOf,
    Void,
    Delete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Exp,
    Shl,
    Shr,
    UShr,
    BitAnd,
    BitOr,
    BitXor,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    Lt,
    Gt,
    Le,
    Ge,
    In,
    InstanceOf,
    And,
    Or,
    Nullish,
}

#[derive(Clone, Debug)]
pub enum Arg {
    Expr(Expr),
    Spread(Expr),
}

#[derive(Clone, Debug)]
pub enum MemberProp {
    Name(String),
    Computed(Box<Expr>),
    Private(String),
}

#[derive(Clone, Debug)]
pub struct TemplateLit {
    pub cooked: Vec<Option<Str16>>,
    pub raw: Vec<Str16>,
    pub exprs: Vec<Expr>,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Num(f64),
    BigInt(String),
    Str(Str16),
    Bool(bool),
    Null,
    Template(Box<TemplateLit>),
    Tagged(Box<Expr>, Rc<TemplateLit>),
    Regex { body: Str16, flags: String },
    Ident(String),
    This,
    SuperMember(MemberProp),
    SuperCall(Vec<Arg>),
    NewTarget,
    ImportMeta,
    ImportCall(Box<Expr>, Option<Box<Expr>>),
    /// `import.defer(x)` (phase 1) / `import.source(x)` (phase 2) — proposals tested by test262.
    ImportPhaseCall(u8, Box<Expr>),
    Array(Vec<Option<Arg>>),
    Object(Vec<ObjProp>),
    Function(Rc<Function>),
    Class(Rc<Class>),
    Unary(UnaryOp, Box<Expr>),
    Update { inc: bool, prefix: bool, target: Box<Expr> },
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// `#x in obj`
    PrivateIn(String, Box<Expr>),
    /// `op` is `None` for `=`, otherwise the compound operator.
    Assign { op: Option<BinOp>, target: Box<Pattern>, value: Box<Expr> },
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call { callee: Box<Expr>, args: Vec<Arg>, optional: bool, pos: u32 },
    New(Box<Expr>, Vec<Arg>, u32),
    Member { obj: Box<Expr>, prop: MemberProp, optional: bool, pos: u32 },
    /// The whole `a?.b.c` chain (short-circuit boundary).
    OptChain(Box<Expr>),
    Seq(Vec<Expr>),
    Yield { arg: Option<Box<Expr>>, delegate: bool },
    Await(Box<Expr>),
    Paren(Box<Expr>),
}

#[derive(Clone, Debug)]
pub enum ModuleName {
    Ident(String),
    Str(Str16),
}

#[derive(Clone, Debug)]
pub struct ImportDecl {
    /// 0 = normal, 1 = `import defer`, 2 = `import source` (proposals tested by test262).
    pub phase: u8,
    pub default: Option<String>,
    pub namespace: Option<String>,
    /// (imported name, local name)
    pub named: Vec<(ModuleName, String)>,
    pub specifier: Str16,
    pub attributes: Vec<(ModuleName, Str16)>,
}

#[derive(Clone, Debug)]
pub enum ExportDecl {
    /// `export { a as b, ... }` (local name, exported name), optionally `from "m"`.
    Named { specs: Vec<(ModuleName, ModuleName)>, from: Option<(Str16, Vec<(ModuleName, Str16)>)> },
    /// `export * from "m"` / `export * as ns from "m"`
    All { alias: Option<ModuleName>, from: Str16, attributes: Vec<(ModuleName, Str16)> },
    Decl(Stmt),
    /// `export default <expr>;` (or an anonymous function / class).
    Default(Expr),
    DefaultDecl(Stmt),
}

/// A parsed Script or Module.
#[derive(Clone, Debug)]
pub struct Program {
    pub body: Vec<Stmt>,
    pub strict: bool,
    pub module: bool,
    pub text: Rc<crate::lexer::Source>,
}
