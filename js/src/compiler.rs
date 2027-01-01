//! The compiler: syntax tree -> code for the VM (one `Code` per function).
//!
//! Variables are resolved at compile time to (environment hops, slot) where the scope chain is static; names
//! that are global, or inside `with`, are looked up by name at run time. Values that statements keep across
//! their body (iterators, enumerators, the switch value, caught exceptions) live in hidden slots of the
//! function environment, so the operand stack is empty at statement boundaries.

use crate::ast::*;
use crate::value::{JsStr, Value};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

#[derive(Clone, Copy, Debug)]
pub enum Op {
    Undef,
    Null,
    True,
    False,
    Empty,
    Num(f64),
    Const(u32),
    Pop,
    Dup,
    /// a b -> a b a b
    Dup2,
    Swap,
    /// a b c -> c a b
    Rot3,
    /// a b c d -> d a b c
    Rot4,
    /// a b c d e -> e a b c d
    Rot5,
    /// a b c -> a b c a b c
    Dup3,
    /// this key fn -> this key base (GetSuperBase of the home object, before ToPropertyKey)
    SuperBase,
    /// this key base -> value
    SuperGetBase,
    /// this key base value -> value
    SuperSetBase { strict: bool },
    GetLocal { hops: u32, slot: u32, name: u32 },
    /// Reads an import binding (through its `ImportRef`, with the TDZ check of the exporting module).
    GetImport { hops: u32, slot: u32, name: u32 },
    /// `import.meta` of module `n`.
    ImportMeta(u32),
    /// `import(specifier[, options])`: referrer name constant (u32::MAX = the running script).
    DynImport { referrer: u32, has_opts: bool, phase: u8 },
    /// Like GetLocal but without the TDZ check (for `typeof` of hidden slots and internal use).
    GetLocalRaw { hops: u32, slot: u32 },
    /// Assigns the top of the stack (kept); `kind` 0 = mutable, 1 = const (throws TypeError), 2 = silent const.
    SetLocal { hops: u32, slot: u32, name: u32, kind: u8 },
    /// Initializes a binding (pops).
    InitLocal { hops: u32, slot: u32 },
    GetName(u32),
    /// The same for a name that can only be global; the place found is remembered.
    GetGlobal { name: u32, strict: bool },
    SetGlobal { name: u32, strict: bool },
    ResolveGlobal(u32),
    /// GetName in strict code (a binding deleted from a `with` object meanwhile is a ReferenceError).
    GetNameStrict(u32),
    SetName { name: u32, strict: bool },
    TypeofName(u32),
    DeleteName(u32),
    DeclareGlobalVar(u32),
    /// Pops a function and defines it as a global.
    DeclareGlobalFn(u32),
    DeclareGlobalLex { name: u32, is_const: bool },
    /// GlobalDeclarationInstantiation checks (before any binding is created): a lexical name (SyntaxError if
    /// already lexical or a restricted global property), a var name (SyntaxError if lexical), a function /
    /// var that must be definable on the global object (TypeError).
    CheckGlobalLex(u32),
    CheckGlobalVarName(u32),
    CheckGlobalFn(u32),
    CheckGlobalVar(u32),
    /// EvalDeclarationInstantiation (sloppy): a var name may not hoist over a lexical binding (SyntaxError).
    EvalCheckVar { name: u32, in_params: bool },
    /// Annex B.3.3.2 / B.3.3.3 in script or sloppy eval code: decides whether a block function also gets a
    /// var binding (creating it unless `declared`); pushes the decision.
    AnnexBDeclare { name: u32, declared: bool, eval: bool },
    /// Pops a block function's value and stores it in the variable environment's binding.
    AnnexBSetVar(u32),
    /// When the eval's variable environment is the global one: CanDeclareGlobalFunction / Var (TypeError).
    EvalCheckGlobalFn(u32),
    EvalCheckGlobalVar(u32),
    InitGlobalLex(u32),
    GetProp(u32),
    /// obj -> obj value
    GetPropKeep(u32),
    /// obj val -> val
    SetProp { name: u32, strict: bool },
    GetElem,
    /// obj key -> obj key value
    GetElemKeep,
    /// obj key val -> val
    SetElem { strict: bool },
    DeleteProp { name: u32, strict: bool },
    DeleteElem { strict: bool },
    /// f this args... -> result
    Call(u32),
    /// f this argsArray -> result
    CallSpread,
    /// Like Call, but in tail position: the current frame is replaced when the callee is a plain function.
    TailCall(u32),
    /// f args... -> result
    New(u32),
    NewSpread,
    SuperGet,
    SuperSet { strict: bool },
    Return,
    Throw,
    Jump(u32),
    JumpIfFalse(u32),
    JumpIfTrue(u32),
    /// Keeps the value when jumping, pops it otherwise (`&&`, `||`).
    JumpIfFalseKeep(u32),
    JumpIfTrueKeep(u32),
    /// Keeps the value when it is not nullish and jumps (`??`).
    JumpIfNotNullishKeep(u32),
    /// If the top is nullish: pop it, push undefined, jump (optional chains).
    JumpIfNullishUndef(u32),
    Bin(BinOp),
    Unary(UnaryOp),
    Inc,
    Dec,
    ToNumeric,
    ToPropertyKey,
    TypeOf,
    /// A new object, with room for this many properties.
    NewObject(u32),
    NewArray,
    /// arr val -> arr
    ArrayPush,
    ArrayHole,
    /// arr iterable -> arr
    ArraySpread,
    /// obj val -> obj
    DefineField(u32),
    /// obj key val -> obj
    DefineFieldElem,
    /// obj fn -> obj (getter / setter with a name constant / computed key)
    DefineGetter(u32),
    DefineSetter(u32),
    DefineGetterElem,
    DefineSetterElem,
    /// obj src -> obj
    CopyDataProps,
    /// obj src excludedKeysArray -> newObj (object rest)
    CopyDataPropsExcept,
    /// obj proto -> obj (`__proto__: v` in literals)
    SetProtoLit,
    Closure(u32),
    /// obj fn -> obj fn (sets the function's home object)
    SetHome,
    /// key fn -> key fn (SetFunctionName with a computed key; `prefix` 0 none, 1 get, 2 set)
    SetFnName(u8),
    PushEnv(u32),
    PopEnv,
    CopyEnv,
    /// Several instructions in one (see `fuse`): `a op b`, `a op k`, `a[b]`, `a.prop`, `a++` in a statement.
    LocalLocalBin { a: Loc, hops: u8, slot: u16, op: BinOp },
    LocalNumBin { a: Loc, k: i32, op: BinOp },
    LocalLocalElem { a: Loc, hops: u8, slot: u16 },
    LocalProp { a: Loc, prop: u32 },
    LocalStep { a: Loc, up: bool },
    /// The operand on the stack `op k`; global `op k`; a variable set to undefined; `g++` in a statement.
    NumBin { k: i32, op: BinOp },
    GlobalNumBin { name: u16, strict: bool, k: i32, op: BinOp },
    ClearLocal { hops: u32, slot: u32 },
    GlobalStep { name: u32, up: bool },
    /// The function and `this` of a call: `x.prop(…)` with x on the stack or in a variable, `global(…)`.
    Method(u32),
    LocalMethod { a: Loc, prop: u32 },
    GlobalCallee { name: u32, strict: bool },
    /// `PopEnv` when nothing can have kept the environment.
    FreeEnv,
    PushWith,
    PushHandler(u32),
    PopHandler,
    This { hops: u32 },
    GlobalThis,
    NewTarget { hops: u32 },
    /// obj -> iter next
    GetIterator,
    GetAsyncIterator,
    /// [hidden iter, next] -> value | jump when done
    IterStep { it: u32, exit: u32 },
    /// Destructuring: steps unless done (slot `done`), pushes the value or undefined.
    IterNextOrUndef { it: u32 },
    /// Collects the rest into an array.
    IterRest { it: u32 },
    /// Calls `return` of the iterator in hidden slots `it` (if not done).
    IterClose { it: u32 },
    /// Closes the iterator and rethrows the exception on the stack.
    IterCloseThrow { it: u32 },
    /// `using`: a new, empty DisposableResource stack in hidden slot `slot`.
    DisposeNew { slot: u32 },
    /// `using x = v`: AddDisposableResource(stack, v) for the value on top of the stack (kept); `is_async` for
    /// `await using`.
    DisposeAdd { slot: u32, is_async: bool },
    /// Async DisposeResources, one step: calls the next resource's method and leaves its result to await, or
    /// jumps to `end` when none is left.
    DisposeAsyncStep { slot: u32, end: u32 },
    /// Async DisposeResources: the exception on the stack joins the scope's completion (SuppressedError).
    DisposeAsyncError { slot: u32 },
    /// Async DisposeResources, end: throws the completion if it is an error.
    DisposeAsyncEnd { slot: u32 },
    /// Leaving a `using` scope normally (or by break / continue / return): DisposeResources.
    Dispose { slot: u32 },
    /// Leaving a `using` scope by an exception (on the stack): DisposeResources, then rethrow.
    DisposeThrow { slot: u32 },
    /// obj -> enumerator
    ForInStart,
    /// enumerator in hidden slot -> key | jump when done
    ForInNext { slot: u32, exit: u32 },
    RequireObjectCoercible,
    TemplateObject(u32),
    /// A regular expression literal: (body, flags) constants.
    RegExpLit(u32, u32),
    Arguments,
    /// Creates a class: [heritage] ctor -> F proto. The name is constant `name`, or the property key on the
    /// stack under the operands when `name_from_stack`.
    /// `proto_n` / `static_n`: how many methods the class body puts on the prototype / the constructor, at most 255
    /// (their tables are made that big at once, part 339).
    MakeClass { has_heritage: bool, name: u32, name_from_stack: bool, proto_n: u8, static_n: u8 },
    /// obj fn -> obj (class method / getter / setter: non-enumerable; `kind` 0 method, 1 get, 2 set)
    DefineMethod { name: u32, kind: u8 },
    /// obj key fn -> obj
    DefineMethodElem { kind: u8 },
    /// F proto key init -> F proto: a field (`kind` 0 public, 1 private, 5 static block) added to the
    /// class's list (`init` is a function or undefined).
    AddField { kind: u8, is_static: bool },
    /// F proto fn -> F proto: a private method (`kind` 0), getter (1) or setter (2).
    AddPrivateMethod { hops: u32, slot: u32, kind: u8, is_static: bool },
    /// F -> F: static private methods, then static fields and blocks in order.
    FinishClass,
    /// Base class constructors: InitializeInstanceElements(this, F) before the body.
    InitFields,
    /// Pushes the property key of the field whose initializer is running (computed keys: anonymous names).
    FieldKey,
    /// fn -> fn.[[Prototype]] (GetSuperConstructor)
    GetSuperCtor,
    /// superCtor args... -> result (`hops` to the constructor's environment; u32::MAX = found at run time)
    SuperCall { argc: u32, hops: u32 },
    /// superCtor argsArray -> result
    SuperCallSpread { hops: u32 },
    /// Default derived constructor: super(...arguments) without iterating them.
    SuperCallDefault,
    /// obj -> value (`keep`: obj -> obj value)
    GetPrivate { hops: u32, slot: u32, keep: bool },
    /// obj val -> val
    SetPrivate { hops: u32, slot: u32 },
    /// obj -> bool (`#x in obj`)
    HasPrivate { hops: u32, slot: u32 },
    /// Creates a new private name into a local slot (`kind` 1 field, 2 method, 3 accessor).
    NewPrivateName { hops: u32, slot: u32, name: u32, kind: u8 },
    /// Generators: value -> (suspends with {value, done: false}); on resume the stack has `value mode`.
    Yield,
    /// Like Yield but the value (an inner iterator result of `yield*`) is given as it is.
    YieldDelegate,
    /// After a yield: `value mode` -> value (mode 0 next), throws it (1 throw), or jumps to `ret` with the
    /// value (2 return: the return path of the function).
    GenResume { ret: u32 },
    /// One step of `yield*` with the inner iterator in hidden slots `it` (iterator, next, received, mode):
    /// pushes the inner result to yield, or the final value and jumps to `exit` (done) / `ret` (return).
    YieldStarStep { it: u32, exit: u32, ret: u32 },
    /// Async generators: AsyncGeneratorYield of the value; on resume the stack has `value mode`.
    AsyncGenYield,
    /// `value mode` -> if mode is 2 (return): `value`, else jumps to `skip` leaving `value mode`.
    AgAwaitIfReturn { skip: u32 },
    /// Async `yield*`, before the await: calls next / throw / return of the inner iterator (hidden slots `it`:
    /// iterator, next, received, mode). No `return` method: pushes the received value, jumps to `ret_await`.
    /// No `throw` method: calls `return` (if any), jumps to `close_await`.
    AsyncYieldStarCall { it: u32, ret_await: u32, close_await: u32 },
    /// After the await: the inner result -> its value to yield; or the final value and a jump to `exit` (done)
    /// / `ret` (done after a return).
    AsyncYieldStarResult { it: u32, exit: u32, ret: u32 },
    /// After awaiting `return()` of an inner iterator without `throw`: checks the result, throws a TypeError.
    AsyncYieldStarCloseCheck,
    /// `for await`: pushes Call(next, iterator) (to be awaited).
    AsyncIterNext { it: u32 },
    /// `for await`: the awaited result -> its value, or jumps to `exit` when done.
    AsyncIterResult { it: u32, exit: u32 },
    /// AsyncIteratorClose, normal completion: pushes Call(return, iterator) (to be awaited) or jumps to `skip`.
    AsyncIterReturn { it: u32, skip: u32 },
    /// Pops the awaited result of `return()`: TypeError if it is not an object.
    AsyncIterCheckObj,
    /// AsyncIteratorClose with a throw completion: like AsyncIterReturn, errors of getting / calling `return`
    /// are ignored.
    AsyncIterReturnThrow { it: u32, skip: u32 },
    Await,
    /// Generator start marker (the function returns its generator object here).
    InitialYield,
    /// Resolves a name inside `with`: pushes the object that holds it, or undefined (normal lookup).
    ResolveRef(u32),
    /// ref -> this value of a call through that reference (the `with` object, else undefined)
    RefThis,
    /// ref -> ref value
    GetNameRef { name: u32, strict: bool },
    /// ref value -> value
    SetNameRef { name: u32, strict: bool },
    /// Pushes argument i of the current call.
    GetArg(u32),
    /// Pushes an array of the arguments from index i.
    RestArgs(u32),
    /// `arguments.length` where nothing else is asked of `arguments`.
    ArgCount,
    /// ToString (template literals).
    ToStr,
    /// Throws a ReferenceError with the message constant.
    ThrowRef(u32),
    /// f this args... -> result; a direct eval when f is %eval%. `flags`: 1 strict, 2 global code,
    /// 4 new.target allowed, 8 super property, 16 super call, 32 no `arguments`.
    CallEval { argc: u32, flags: u32 },
    /// f this argsArray -> result (direct eval with spread arguments)
    CallEvalSpread { flags: u32 },
    /// Declares a `var` of sloppy eval code in the nearest var scope (or the global object).
    DeclareEvalVar(u32),
    /// Pops a function and binds it as a `var` of sloppy eval code.
    DeclareEvalFn(u32),
    /// `this` / `new.target` / the active function, found by walking the environments (eval code).
    ThisDynamic,
    NewTargetDynamic,
    FnDynamic,
    /// obj key fn -> obj key fn, with the function's home object = obj.
    SetHome2,
    Debugger,
    Nop,
    Unsupported(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BKind {
    Var,
    Let,
    Const,
    Fn,
    Param,
    Hidden,
    /// The name of a named function expression / class inside its body (assignments ignored in sloppy code).
    SelfName,
    Private,
    /// A simple `catch (e)` parameter (Annex B.3.4: `var e` in eval may redeclare it).
    CatchParam,
    /// A module import binding: the slot holds an `ImportRef` to the exporting module's binding (or a namespace).
    Import,
}

#[derive(Clone, Debug)]
pub struct ScopeInfo {
    /// (name, kind, slot)
    pub names: Vec<(JsStr, BKind, u32)>,
    pub nslots: u32,
    /// The environment of a non-arrow function: slots 0..3 = this, new.target, the function.
    pub has_this: bool,
    /// A var scope (function, arrow or eval code): where sloppy direct eval puts its `var`s.
    pub var_scope: bool,
}

pub struct Code {
    pub ops: Vec<Op>,
    pub consts: Vec<Value>,
    /// For each constant: where the global of that name was found (GetGlobal & co.).
    pub globals: Vec<core::cell::Cell<crate::vm::GlobalPlace>>,
    pub funcs: Vec<Rc<FuncTemplate>>,
    pub scopes: Vec<Rc<ScopeInfo>>,
    pub templates: Vec<Rc<TemplateLit>>,
    /// The scope of the function environment.
    pub fn_scope: u32,
    /// Something may keep an environment of this code after its frame is gone (closures, `arguments`, `eval`,
    /// generators). Otherwise the environments are given back as soon as the frame leaves them.
    pub captures: bool,
    /// The argument list itself is read after the parameters got their values.
    pub needs_args: bool,
    /// For each instruction: the place where it last found its property (a guess checked at every use).
    pub hints: Vec<core::cell::Cell<u32>>,
    /// Where the instructions come from: (first instruction, place in `src`).
    pub marks: Vec<(u32, u32)>,
    pub src: Rc<crate::lexer::Source>,
}

pub struct FuncTemplate {
    pub code: RefCell<Option<Rc<Code>>>,
    pub name: JsStr,
    pub length: u32,
    pub kind: FnKind,
    /// The kind of constructor its closures are (part 344), and whether they are class constructors.
    pub ctor: crate::object::CtorKind,
    pub class_ctor: bool,
    pub is_async: bool,
    pub is_generator: bool,
    pub strict: bool,
    pub is_arrow: bool,
    pub simple_params: bool,
    pub nparams: u32,
    pub ast: Rc<Function>,
    /// Not compiled yet: what the compiler saw around the function where it is written (`code` is None until
    /// the first call, see `compile_lazy`).
    pub lazy: RefCell<Option<Rc<Lazy>>>,
}

/// The compiler's view of a function being compiled, frozen where a lazily compiled function is written.
struct OuterFn {
    scopes: Vec<Rc<CScope>>,
    has_eval: bool,
    strict: bool,
    is_eval: bool,
    module: Option<u32>,
    is_arrow: bool,
    global: bool,
    is_method: bool,
    is_derived_ctor: bool,
    is_field: bool,
}

/// What a function compiled at its first call needs from the place it is written in.
pub struct Lazy {
    /// The enclosing functions, outermost first.
    outer: Vec<Rc<OuterFn>>,
    is_fn_expr: bool,
    referrer: Option<String>,
    strings: Rc<RefCell<Strings>>,
}

impl core::fmt::Debug for FuncTemplate {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "FuncTemplate({:?})", self.name)
    }
}

/// A variable in short form (see `Op::GetLocal`).
#[derive(Clone, Copy, Debug)]
pub struct Loc {
    pub hops: u8,
    pub slot: u16,
    pub name: u16,
}

impl Op {
    /// The instruction a fused one stands in the place of.
    pub fn first(self) -> Op {
        match self {
            Op::LocalLocalBin { a, .. } | Op::LocalNumBin { a, .. } | Op::LocalLocalElem { a, .. } | Op::LocalProp { a, .. } | Op::LocalMethod { a, .. } | Op::LocalStep { a, .. } => {
                Op::GetLocal { hops: a.hops as u32, slot: a.slot as u32, name: a.name as u32 }
            }
            Op::NumBin { k, .. } => Op::Num(k as f64),
            Op::GlobalNumBin { name, strict, .. } => Op::GetGlobal { name: name as u32, strict },
            Op::ClearLocal { .. } => Op::Undef,
            Op::Method(n) => Op::GetPropKeep(n),
            Op::GlobalCallee { name, strict } => Op::GetGlobal { name, strict },
            Op::GlobalStep { name, .. } => Op::ResolveGlobal(name),
            other => other,
        }
    }
}

const _: () = assert!(core::mem::size_of::<Op>() <= 16);

impl Code {
    /// The place in the source of an instruction.
    pub fn place(&self, op: usize) -> u32 {
        let n = self.marks.partition_point(|m| m.0 as usize <= op);
        self.marks.get(n.wrapping_sub(1)).map_or(0, |m| m.1)
    }

    /// One line per instruction, then the inner functions.
    pub fn dump(&self, name: &str, out: &mut String) {
        out.push_str(&alloc::format!("== {name} (captures: {})\n", self.captures));
        for (i, o) in self.ops.iter().enumerate() {
            out.push_str(&alloc::format!("{i:5} {o:?}\n"));
        }
        for f in &self.funcs {
            if let Some(c) = &*f.code.borrow() {
                c.dump(&f.name.to_rust(), out);
            }
        }
    }
}

#[derive(Clone)]
struct Binding {
    name: String,
    slot: u32,
    kind: BKind,
}

struct CScope {
    bindings: Vec<Binding>,
    has_env: bool,
    is_with: bool,
    info: u32,
    next_slot: u32,
    /// Where each name is in `bindings`, once there are many; `indexed` = how many of them it knows.
    index: crate::hashindex::HashIndex,
    indexed: usize,
    /// A copy without the hidden slots, shared by the lazy functions written here (None after a change).
    frozen: Option<Rc<CScope>>,
}

impl CScope {
    /// The first binding with this name that is not hidden.
    fn find(&self, name: &str, hash: u32) -> Option<usize> {
        let same = |i: usize| self.bindings.get(i).is_some_and(|b| b.kind != BKind::Hidden && b.name == name);
        if self.indexed == self.bindings.len() && self.indexed > 0 {
            return self.index.find(hash, same);
        }
        (0..self.bindings.len()).find(|i| same(*i))
    }

    /// After a binding was added.
    fn added(&mut self) {
        if self.bindings.last().is_some_and(|b| b.kind != BKind::Hidden) {
            self.frozen = None;
        }
        if self.bindings.len() < 12 {
            return;
        }
        for i in self.indexed..self.bindings.len() {
            let (name, hidden) = (self.bindings[i].name.as_str(), self.bindings[i].kind == BKind::Hidden);
            let h = crate::hashindex::name_hash(name);
            if !hidden && self.index.find(h, |k| self.bindings[k].name == name).is_none() {
                self.index.insert(h, i);
            }
        }
        self.indexed = self.bindings.len();
    }

    /// The names of this scope as they are now (hidden slots left out: they are never looked up by name).
    fn freeze(&mut self) -> Rc<CScope> {
        if let Some(f) = &self.frozen {
            return f.clone();
        }
        let bindings = self.bindings.iter().filter(|b| b.kind != BKind::Hidden).cloned().collect();
        let mut c = CScope { bindings, has_env: self.has_env, is_with: self.is_with, info: self.info, next_slot: self.next_slot, index: Default::default(), indexed: 0, frozen: None };
        c.added();
        let r = Rc::new(c);
        self.frozen = Some(r.clone());
        r
    }
}

#[derive(Clone)]
enum Ctrl {
    Loop { labels: Vec<String>, breaks: Vec<usize>, continues: Vec<usize>, iter: Option<u32>, depth: usize },
    Block { labels: Vec<String>, breaks: Vec<usize> },
    Switch { labels: Vec<String>, breaks: Vec<usize> },
    Finally { body: Rc<Vec<Stmt>>, depth: usize },
    /// A scope with `using` declarations: its DisposableResource stack is in hidden slot `slot`.
    Dispose { slot: u32, depth: usize, is_async: bool },
    Handler,
    Env,
    /// An array destructuring in progress: a `return` out of it (a generator closed at a `yield` inside a
    /// default value) closes its iterator.
    IterClose { it: u32, depth: usize },
}

struct FnState {
    src: Rc<crate::lexer::Source>,
    /// (instruction, place in `src`): from there on, until the next one.
    marks: Vec<(u32, u32)>,
    /// The scope closed last (an index of `infos`).
    popped_info: u32,
    scopes: Vec<CScope>,
    infos: Vec<ScopeInfo>,
    ops: Vec<Op>,
    consts: Vec<Value>,
    /// Where the names are in `consts`.
    names_at: crate::hashindex::HashIndex,
    funcs: Vec<Rc<FuncTemplate>>,
    templates: Vec<Rc<TemplateLit>>,
    ctrl: Vec<Ctrl>,
    /// The `using` scope just opened by a for-of head (taken by `for_of`).
    for_dispose: Option<(u32, usize, bool)>,
    strict: bool,
    is_arrow: bool,
    /// Script top level: var / function / let at the top are globals.
    global: bool,
    uses_arguments: bool,
    /// (see `only_arguments_length`)
    argc_only: bool,
    arguments_slot: Option<u32>,
    is_generator: bool,
    is_async: bool,
    pending_labels: Vec<String>,
    /// Eval code: `this` & co. are found at run time; names it does not declare are dynamic.
    is_eval: bool,
    /// The function contains a sloppy direct eval: names it does not declare are looked up at run time.
    has_eval: bool,
    /// Compiling parameter initializers (a direct eval there may not declare `arguments`).
    in_params: bool,
    /// The body has its own variable environment (parameter expressions).
    body_env: bool,
    /// A method (it has a [[HomeObject]]: `super.x` is allowed in direct eval).
    is_method: bool,
    /// Script / sloppy eval code: Annex B.3.3 block functions and the hidden slot holding whether their
    /// var binding was created (decided at run time).
    annexb_slots: Vec<(String, u32)>,
    /// Module code: index of the module (`import.meta`); no `arguments` object.
    module: Option<u32>,
    /// A derived class constructor (`super()` allowed in direct eval).
    is_derived_ctor: bool,
    /// A class field initializer or static block (`arguments` is an early error in direct eval).
    is_field: bool,
    /// Hidden iterator slots of the `for await` loops (closed with AsyncIteratorClose).
    async_iters: Vec<u32>,
}

pub struct CompileError(pub String);

/// The names of a compilation, one string each: (text, string) and where each text is.
pub type Strings = (Vec<(String, JsStr)>, crate::hashindex::HashIndex);

/// The copy of the name `s` in a table of names.
pub fn strings_find(t: &Strings, s: &str) -> Option<JsStr> {
    let h = crate::hashindex::name_hash(s);
    t.1.find(h, |i| t.0.get(i).is_some_and(|x| x.0 == s)).and_then(|i| t.0.get(i)).map(|x| x.1.clone())
}

/// Puts the copy `x` of the name `s` (not there yet) in a table of names.
pub fn strings_put(t: &mut Strings, s: String, x: &JsStr) {
    x.hash();
    t.1.insert(crate::hashindex::name_hash(&s), t.0.len());
    t.0.push((s, x.clone()));
}

pub struct Compiler {
    fns: Vec<FnState>,
    /// The names of the compilation, one string each.
    /// (Shared with the lazy functions of the compilation, so that a name is the same string everywhere.)
    strings: Rc<RefCell<Strings>>,
    /// Pending jumps of optional chains: (function depth, op index).
    chain: Vec<(usize, usize)>,
    /// Set just before compiling a named function expression: its name gets a binding inside it.
    next_is_fn_expr: bool,
    /// Set just before compiling a default derived constructor (its body is `super(...args)`).
    next_default_ctor: bool,
    /// Set just before compiling a field initializer: the name for an anonymous function value
    /// (Some(name), or None for a computed key read at run time).
    next_field_name: Option<Option<String>>,
    /// Module compilation: the import bindings of the module (local name, namespace?) and its index.
    next_module: Option<(Vec<(String, bool)>, u32)>,
    /// Name of the script or module being compiled (the referrer of `import()`).
    pub referrer: Option<String>,
    /// Compiling a lazy function: the functions around it, outermost first (they come before `fns`).
    outer: Vec<Rc<OuterFn>>,
}

type CR<T> = Result<T, CompileError>;

fn unsupported<T>(what: &str) -> CR<T> {
    Err(CompileError(what.to_string()))
}

impl FnState {
    fn new(strict: bool, is_arrow: bool, global: bool) -> FnState {
        FnState {
            src: Rc::default(),
            marks: Vec::new(),
            popped_info: u32::MAX,
            scopes: Vec::new(),
            infos: Vec::new(),
            ops: Vec::new(),
            consts: Vec::new(),
            names_at: Default::default(),
            funcs: Vec::new(),
            templates: Vec::new(),
            ctrl: Vec::new(),
            for_dispose: None,
            strict,
            is_arrow,
            global,
            uses_arguments: false,
            argc_only: false,
            arguments_slot: None,
            is_generator: false,
            is_async: false,
            pending_labels: Vec::new(),
            is_eval: false,
            body_env: false,
            is_method: false,
            annexb_slots: Vec::new(),
            is_derived_ctor: false,
            is_field: false,
            async_iters: Vec::new(),
            has_eval: false,
            in_params: false,
            module: None,
        }
    }
}

/// Var-scoped names of a statement list (VarDeclaredNames, without entering functions).
fn var_names(body: &[Stmt], out: &mut Vec<String>) {
    for s in body {
        var_names_stmt(s, out);
    }
}

fn var_names_stmt(s: &Stmt, out: &mut Vec<String>) {
    match s {
        Stmt::Var(VarKind::Var, decls) => {
            for d in decls {
                crate::parser::bound_names(&d.target, out);
            }
        }
        Stmt::Block(b) => var_names(b, out),
        Stmt::If(_, a, b, _) => {
            var_names_stmt(a, out);
            if let Some(b) = b {
                var_names_stmt(b, out);
            }
        }
        Stmt::For { init, body, .. } => {
            if let Some(ForInit::Var(VarKind::Var, decls)) = init {
                for d in decls {
                    crate::parser::bound_names(&d.target, out);
                }
            }
            var_names_stmt(body, out);
        }
        Stmt::ForIn { head, body, .. } | Stmt::ForOf { head, body, .. } => {
            if let ForHead::Var(VarKind::Var, p) = head {
                crate::parser::bound_names(p, out);
            }
            var_names_stmt(body, out);
        }
        Stmt::While(_, b) | Stmt::DoWhile(b, _) | Stmt::With(_, b) | Stmt::Labeled(_, b) => var_names_stmt(b, out),
        Stmt::Switch(_, cases) => {
            for c in cases {
                var_names(&c.body, out);
            }
        }
        Stmt::Try { block, handler, finalizer, .. } => {
            var_names(block, out);
            if let Some(h) = handler {
                var_names(h, out);
            }
            if let Some(f) = finalizer {
                var_names(f, out);
            }
        }
        Stmt::Export(e) => {
            if let ExportDecl::Decl(d) = &**e {
                var_names_stmt(d, out);
            }
        }
        _ => {}
    }
}

/// Lexically scoped declarations directly in a statement list: (name, kind, function to hoist).
fn lexical_decls(body: &[Stmt], top_level_fn_is_var: bool) -> Vec<(String, BKind, Option<Rc<Function>>)> {
    let mut out = Vec::new();
    for s in body {
        let s = match s {
            Stmt::Labeled(_, inner) => {
                let mut x = &**inner;
                while let Stmt::Labeled(_, i) = x {
                    x = i;
                }
                x
            }
            Stmt::Export(e) => match &**e {
                ExportDecl::Decl(d) | ExportDecl::DefaultDecl(d) => d,
                _ => continue,
            },
            other => other,
        };
        match s {
            Stmt::Var(k @ (VarKind::Let | VarKind::Const | VarKind::Using | VarKind::AwaitUsing), decls) => {
                let mut names = Vec::new();
                for d in decls {
                    crate::parser::bound_names(&d.target, &mut names);
                }
                let kind = if *k == VarKind::Let { BKind::Let } else { BKind::Const };
                out.extend(names.into_iter().map(|n| (n, kind, None)));
            }
            Stmt::Class(c) => {
                if let Some(n) = &c.name {
                    out.push((n.clone(), BKind::Let, None));
                }
            }
            Stmt::Function(f) if !top_level_fn_is_var => {
                if let Some(n) = &f.name {
                    out.push((n.clone(), BKind::Fn, Some(f.clone())));
                }
            }
            _ => {}
        }
    }
    out
}

/// Annex B.3.3: names of plain function declarations in nested blocks (they also get a `var` binding),
/// skipping those where `var F` would clash with a let / const / class of an enclosing block.
fn annex_b_names(body: &[Stmt], out: &mut Vec<String>, nested: bool) {
    annex_b_list(body, out, nested, &mut Vec::new());
}

fn block_lexical_names(body: &[Stmt]) -> Vec<String> {
    lexical_decls(body, false).into_iter().filter(|(_, k, _)| *k != BKind::Fn).map(|(n, _, _)| n).collect()
}

fn annex_b_list(body: &[Stmt], out: &mut Vec<String>, nested: bool, outer: &mut Vec<String>) {
    let mine = if nested { block_lexical_names(body) } else { Vec::new() };
    let n0 = outer.len();
    for s in body {
        annex_b_stmt(s, out, nested, outer, &mine);
    }
    outer.truncate(n0);
}

fn annex_b_stmt(s: &Stmt, out: &mut Vec<String>, nested: bool, outer: &mut Vec<String>, mine: &[String]) {
    let enter = |b: &[Stmt], out: &mut Vec<String>, outer: &mut Vec<String>| {
        let n0 = outer.len();
        outer.extend(mine.iter().cloned());
        annex_b_list(b, out, true, outer);
        outer.truncate(n0);
    };
    match s {
        Stmt::Function(f) if nested && !f.is_async && !f.is_generator => {
            if let Some(n) = &f.name {
                if !out.contains(n) && !outer.contains(n) {
                    out.push(n.clone());
                }
            }
        }
        Stmt::Block(b) => enter(b, out, outer),
        Stmt::If(_, a, b, _) => {
            enter(core::slice::from_ref(&**a), out, outer);
            if let Some(b) = b {
                enter(core::slice::from_ref(&**b), out, outer);
            }
        }
        Stmt::For { init, body, .. } => {
            let n0 = outer.len();
            if let Some(ForInit::Var(k, decls)) = init {
                if *k != VarKind::Var {
                    for d in decls {
                        crate::parser::bound_names(&d.target, outer);
                    }
                }
            }
            enter(core::slice::from_ref(&**body), out, outer);
            outer.truncate(n0);
        }
        Stmt::ForIn { head, body, .. } | Stmt::ForOf { head, body, .. } => {
            let n0 = outer.len();
            if let ForHead::Var(k, p) = head {
                if *k != VarKind::Var {
                    crate::parser::bound_names(p, outer);
                }
            }
            enter(core::slice::from_ref(&**body), out, outer);
            outer.truncate(n0);
        }
        Stmt::While(_, body) | Stmt::DoWhile(body, _) | Stmt::With(_, body) => enter(core::slice::from_ref(&**body), out, outer),
        Stmt::Labeled(_, b) => annex_b_stmt(b, out, nested, outer, mine),
        Stmt::Switch(_, cases) => {
            let all: Vec<Stmt> = cases.iter().flat_map(|c| c.body.iter().cloned()).collect();
            enter(&all, out, outer);
        }
        Stmt::Try { block, param, handler, finalizer } => {
            enter(block, out, outer);
            if let Some(h) = handler {
                let n0 = outer.len();
                if let Some(p) = param {
                    if !matches!(p, Pattern::Ident(_)) {
                        crate::parser::bound_names(p, outer);
                    }
                }
                enter(h, out, outer);
                outer.truncate(n0);
            }
            if let Some(f) = finalizer {
                enter(f, out, outer);
            }
        }
        _ => {}
    }
}

fn top_functions(body: &[Stmt]) -> Vec<Rc<Function>> {
    let mut out = Vec::new();
    for s in body {
        let mut x = s;
        while let Stmt::Labeled(_, i) = x {
            x = i;
        }
        if let Stmt::Function(f) = x {
            out.push(f.clone());
        }
    }
    out
}

/// Does the function contain a direct `eval(...)` call (not inside nested non-arrow functions)?
fn contains_direct_eval(f: &Function) -> bool {
    let mut found = false;
    let mut check = |x: &Expr| {
        if let Expr::Call { callee, .. } = x {
            if matches!(&**callee, Expr::Ident(n) if n == "eval") {
                found = true;
            }
        }
    };
    for p in &f.params {
        if let Some(e) = &p.init {
            walk_expr(e, &mut check);
        }
        walk_pattern(&p.pattern, &mut check);
    }
    if let Some(r) = &f.rest {
        walk_pattern(r, &mut check);
    }
    for s in &f.body {
        walk_stmt(s, &mut check);
    }
    found
}

/// Module code with `await` outside functions (async arrows count too: a conservative answer only changes the
/// order of evaluation, not its result).
fn has_top_level_await(body: &[Stmt]) -> bool {
    fn stmt_await(s: &Stmt) -> bool {
        match s {
            Stmt::ForOf { is_await: true, .. } => true,
            Stmt::ForOf { head: ForHead::Var(VarKind::AwaitUsing, _), .. } => true,
            Stmt::Var(VarKind::AwaitUsing, _) => true,
            Stmt::Block(b) => b.iter().any(stmt_await),
            Stmt::If(_, a, b, _) => stmt_await(a) || b.as_deref().is_some_and(stmt_await),
            Stmt::For { init, body, .. } => matches!(init, Some(ForInit::Var(VarKind::AwaitUsing, _))) || stmt_await(body),
            Stmt::ForIn { body, .. } | Stmt::ForOf { body, .. } | Stmt::While(_, body) | Stmt::DoWhile(body, _) | Stmt::Labeled(_, body) => stmt_await(body),
            Stmt::Switch(_, cases) => cases.iter().any(|c| c.body.iter().any(stmt_await)),
            Stmt::Try { block, handler, finalizer, .. } => {
                block.iter().any(stmt_await) || handler.as_ref().is_some_and(|h| h.iter().any(stmt_await)) || finalizer.as_ref().is_some_and(|h| h.iter().any(stmt_await))
            }
            _ => false,
        }
    }
    let mut found = false;
    for s in body {
        if stmt_await(s) {
            return true;
        }
        walk_stmt(s, &mut |x| {
            if matches!(x, Expr::Await(_)) {
                found = true;
            }
        });
    }
    found
}

fn contains_arguments_fn(f: &Function) -> bool {
    // Conservative textual check is not possible on the tree; walk statements and expressions.
    let mut found = false;
    for p in &f.params {
        if let Some(e) = &p.init {
            walk_expr(e, &mut |x| {
                if matches!(x, Expr::Ident(n) if n == "arguments") {
                    found = true;
                }
            });
        }
        walk_pattern(&p.pattern, &mut |x| {
            if matches!(x, Expr::Ident(n) if n == "arguments") {
                found = true;
            }
        });
    }
    if let Some(r) = &f.rest {
        walk_pattern(r, &mut |x| {
            if matches!(x, Expr::Ident(n) if n == "arguments") {
                found = true;
            }
        });
    }
    for s in &f.body {
        walk_stmt(s, &mut |x| {
            if matches!(x, Expr::Ident(n) if n == "arguments") {
                found = true;
            }
        });
    }
    found
}

/// Is `arguments` used here only to read `arguments.length` as an operand or an argument (and never from an arrow
/// function)? Then the number of arguments is enough, and the object is not made. (For strict functions, where
/// nothing can be named `arguments`.)
fn only_arguments_length(f: &Function) -> bool {
    let is_length = |x: &Expr| matches!(x, Expr::Member { obj, prop: MemberProp::Name(n), optional: false, .. } if n == "length" && matches!(&**obj, Expr::Ident(a) if a == "arguments"));
    let (mut all, mut lengths, mut in_arrow) = (0usize, 0usize, false);
    let mut look = |x: &Expr| match x {
        Expr::Ident(n) if n == "arguments" => all += 1,
        Expr::Binary(_, a, b) => lengths += is_length(a) as usize + is_length(b) as usize,
        Expr::Call { args, .. } => lengths += args.iter().filter(|a| matches!(a, Arg::Expr(x) if is_length(x))).count(),
        Expr::Function(g) if g.kind == FnKind::Arrow => in_arrow |= contains_arguments_fn(g),
        _ => {}
    };
    for p in &f.params {
        if let Some(e) = &p.init {
            walk_expr(e, &mut look);
        }
        walk_pattern(&p.pattern, &mut look);
    }
    if let Some(r) = &f.rest {
        walk_pattern(r, &mut look);
    }
    for s in &f.body {
        walk_stmt(s, &mut look);
    }
    all == lengths && !in_arrow
}

/// Visits expressions (not entering non-arrow functions; arrows are entered since they share `arguments`).
fn walk_stmt(s: &Stmt, f: &mut dyn FnMut(&Expr)) {
    match s {
        Stmt::Expr(e, _) | Stmt::Throw(e, _) => walk_expr(e, f),
        Stmt::Var(_, decls) => {
            for d in decls {
                walk_pattern(&d.target, f);
                if let Some(e) = &d.init {
                    walk_expr(e, f);
                }
            }
        }
        Stmt::Block(b) => b.iter().for_each(|s| walk_stmt(s, f)),
        Stmt::If(c, a, b, _) => {
            walk_expr(c, f);
            walk_stmt(a, f);
            if let Some(b) = b {
                walk_stmt(b, f);
            }
        }
        Stmt::For { init, test, update, body } => {
            match init {
                Some(ForInit::Expr(e)) => walk_expr(e, f),
                Some(ForInit::Var(_, decls)) => {
                    for d in decls {
                        walk_pattern(&d.target, f);
                        if let Some(e) = &d.init {
                            walk_expr(e, f);
                        }
                    }
                }
                None => {}
            }
            if let Some(e) = test {
                walk_expr(e, f);
            }
            if let Some(e) = update {
                walk_expr(e, f);
            }
            walk_stmt(body, f);
        }
        Stmt::ForIn { head, right, body } | Stmt::ForOf { head, right, body, .. } => {
            match head {
                ForHead::Var(_, p) | ForHead::Target(p) => walk_pattern(p, f),
            }
            walk_expr(right, f);
            walk_stmt(body, f);
        }
        Stmt::While(e, b) | Stmt::DoWhile(b, e) | Stmt::With(e, b) => {
            walk_expr(e, f);
            walk_stmt(b, f);
        }
        Stmt::Labeled(_, b) => walk_stmt(b, f),
        Stmt::Return(Some(e), _) => walk_expr(e, f),
        Stmt::Switch(d, cases) => {
            walk_expr(d, f);
            for c in cases {
                if let Some(t) = &c.test {
                    walk_expr(t, f);
                }
                c.body.iter().for_each(|s| walk_stmt(s, f));
            }
        }
        Stmt::Try { block, param, handler, finalizer } => {
            block.iter().for_each(|s| walk_stmt(s, f));
            if let Some(p) = param {
                walk_pattern(p, f);
            }
            if let Some(h) = handler {
                h.iter().for_each(|s| walk_stmt(s, f));
            }
            if let Some(h) = finalizer {
                h.iter().for_each(|s| walk_stmt(s, f));
            }
        }
        Stmt::Class(c) => walk_class(c, f),
        Stmt::Export(e) => match &**e {
            ExportDecl::Decl(s) | ExportDecl::DefaultDecl(s) => walk_stmt(s, f),
            ExportDecl::Default(e) => walk_expr(e, f),
            _ => {}
        },
        _ => {}
    }
}

/// Puts one instruction in the place of the first of a few that often come together. The others stay where they
/// are, so jumps between them still work; when the short way does not apply, the machine runs the first one as it
/// was (`Op::first`) and goes on with them.
fn fuse(ops: &mut [Op]) {
    let local = |o: Option<&Op>| match o {
        Some(Op::GetLocal { hops, slot, name }) => Some(Loc { hops: u8::try_from(*hops).ok()?, slot: u16::try_from(*slot).ok()?, name: u16::try_from(*name).ok()? }),
        _ => None,
    };
    let whole = |x: f64| (x as i32 as f64 == x && !(x == 0.0 && x.is_sign_negative())).then_some(x as i32);
    for i in 0..ops.len() {
        let Some(a) = local(ops.get(i)) else {
            let new = match (ops.get(i), ops.get(i + 1), ops.get(i + 2)) {
                (Some(Op::Num(x)), Some(Op::Bin(op)), _) => whole(*x).map(|k| Op::NumBin { k, op: *op }),
                (Some(Op::GetGlobal { name, strict }), Some(Op::Num(x)), Some(Op::Bin(op))) => match (whole(*x), u16::try_from(*name)) {
                    (Some(k), Ok(name)) => Some(Op::GlobalNumBin { name, strict: *strict, k, op: *op }),
                    _ => None,
                },
                (Some(Op::GetPropKeep(n)), Some(Op::Swap), _) => Some(Op::Method(*n)),
                (Some(Op::GetGlobal { name, strict }), Some(Op::Undef), _) => Some(Op::GlobalCallee { name: *name, strict: *strict }),
                (Some(Op::Undef), Some(Op::InitLocal { hops, slot }), _) => Some(Op::ClearLocal { hops: *hops, slot: *slot }),
                (Some(Op::ResolveGlobal(n)), Some(Op::GetNameRef { name: a, .. }), Some(Op::ToNumeric)) if a == n => match (ops.get(i + 3), ops.get(i + 4), ops.get(i + 5)) {
                    (Some(o @ (Op::Inc | Op::Dec)), Some(Op::SetNameRef { name: b, .. }), Some(Op::Pop)) if b == n => Some(Op::GlobalStep { name: *n, up: matches!(o, Op::Inc) }),
                    _ => None,
                },
                _ => None,
            };
            if let Some(new) = new {
                ops[i] = new;
            }
            continue;
        };
        let new = match (ops.get(i + 1), ops.get(i + 2)) {
            (Some(Op::GetLocal { hops, slot, .. }), Some(next)) => match (u8::try_from(*hops), u16::try_from(*slot), next) {
                (Ok(hops), Ok(slot), Op::Bin(op)) => Op::LocalLocalBin { a, hops, slot, op: *op },
                (Ok(hops), Ok(slot), Op::GetElem) => Op::LocalLocalElem { a, hops, slot },
                _ => continue,
            },
            (Some(Op::Num(x)), Some(Op::Bin(op))) if whole(*x).is_some() => Op::LocalNumBin { a, k: *x as i32, op: *op },
            (Some(Op::GetPropKeep(n)), Some(Op::Swap)) => Op::LocalMethod { a, prop: *n },
            (Some(Op::GetProp(n)), _) => Op::LocalProp { a, prop: *n },
            (Some(Op::ToNumeric), Some(o @ (Op::Inc | Op::Dec))) => match (ops.get(i + 3), ops.get(i + 4)) {
                (Some(Op::SetLocal { hops, slot, kind: 0, .. }), Some(Op::Pop)) if *hops == a.hops as u32 && *slot == a.slot as u32 => Op::LocalStep { a, up: matches!(o, Op::Inc) },
                _ => continue,
            },
            _ => continue,
        };
        ops[i] = new;
    }
}

/// Can any of these instructions make something that keeps the environment they run in?
fn keeps_env(ops: &[Op]) -> bool {
    ops.iter().any(|o| matches!(o, Op::Closure(_) | Op::Arguments | Op::CallEval { .. } | Op::CallEvalSpread { .. } | Op::InitialYield | Op::MakeClass { .. } | Op::PushWith))
}

fn walk_class(c: &Class, f: &mut dyn FnMut(&Expr)) {
    if let Some(h) = &c.heritage {
        walk_expr(h, f);
    }
    for m in &c.members {
        match m {
            ClassMember::Method { key: PropKey::Computed(e), .. }
            | ClassMember::Field { key: PropKey::Computed(e), .. }
            | ClassMember::Accessor { key: PropKey::Computed(e), .. } => walk_expr(e, f),
            _ => {}
        }
    }
}

fn walk_pattern(p: &Pattern, f: &mut dyn FnMut(&Expr)) {
    match p {
        Pattern::Ident(n) => f(&Expr::Ident(n.clone())),
        Pattern::Expr(e) => walk_expr(e, f),
        Pattern::Object { props, rest } => {
            for (k, t, i) in props {
                if let PropKey::Computed(e) = k {
                    walk_expr(e, f);
                }
                walk_pattern(t, f);
                if let Some(i) = i {
                    walk_expr(i, f);
                }
            }
            if let Some(r) = rest {
                walk_pattern(r, f);
            }
        }
        Pattern::Array { elems, rest } => {
            for (t, i) in elems.iter().flatten() {
                walk_pattern(t, f);
                if let Some(i) = i {
                    walk_expr(i, f);
                }
            }
            if let Some(r) = rest {
                walk_pattern(r, f);
            }
        }
    }
}

fn walk_expr(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match e {
        Expr::Template(t) => t.exprs.iter().for_each(|x| walk_expr(x, f)),
        Expr::Tagged(t, l) => {
            walk_expr(t, f);
            l.exprs.iter().for_each(|x| walk_expr(x, f));
        }
        Expr::SuperMember(MemberProp::Computed(x)) => walk_expr(x, f),
        Expr::SuperCall(args) | Expr::New(_, args, _) if false => args.iter().for_each(|a| walk_arg(a, f)),
        Expr::SuperCall(args) => args.iter().for_each(|a| walk_arg(a, f)),
        Expr::ImportCall(a, b) => {
            walk_expr(a, f);
            if let Some(b) = b {
                walk_expr(b, f);
            }
        }
        Expr::ImportPhaseCall(_, a) => walk_expr(a, f),
        Expr::Array(items) => items.iter().flatten().for_each(|a| walk_arg(a, f)),
        Expr::Object(props) => {
            for p in props {
                match p {
                    ObjProp::Prop { key, value, kind } => {
                        if let PropKey::Computed(k) = key {
                            walk_expr(k, f);
                        }
                        if !matches!(kind, PropKind::Get | PropKind::Set | PropKind::Method) {
                            walk_expr(value, f);
                        }
                    }
                    ObjProp::Spread(x) => walk_expr(x, f),
                }
            }
        }
        Expr::Function(func) if func.kind == FnKind::Arrow => {
            for p in &func.params {
                walk_pattern(&p.pattern, f);
                if let Some(i) = &p.init {
                    walk_expr(i, f);
                }
            }
            if let Some(r) = &func.rest {
                walk_pattern(r, f);
            }
            func.body.iter().for_each(|s| walk_stmt(s, f));
        }
        Expr::Class(c) => walk_class(c, f),
        Expr::Unary(_, x) | Expr::Await(x) | Expr::Paren(x) | Expr::OptChain(x) => walk_expr(x, f),
        Expr::Update { target, .. } => walk_expr(target, f),
        Expr::Binary(_, a, b) => {
            walk_expr(a, f);
            walk_expr(b, f);
        }
        Expr::PrivateIn(_, x) => walk_expr(x, f),
        Expr::Assign { target, value, .. } => {
            walk_pattern(target, f);
            walk_expr(value, f);
        }
        Expr::Cond(a, b, c) => {
            walk_expr(a, f);
            walk_expr(b, f);
            walk_expr(c, f);
        }
        Expr::Call { callee, args, .. } => {
            walk_expr(callee, f);
            args.iter().for_each(|a| walk_arg(a, f));
        }
        Expr::New(c, args, _) => {
            walk_expr(c, f);
            args.iter().for_each(|a| walk_arg(a, f));
        }
        Expr::Member { obj, prop, .. } => {
            walk_expr(obj, f);
            if let MemberProp::Computed(x) = prop {
                walk_expr(x, f);
            }
        }
        Expr::Seq(v) => v.iter().for_each(|x| walk_expr(x, f)),
        Expr::Yield { arg: Some(x), .. } => walk_expr(x, f),
        _ => {}
    }
}

fn walk_arg(a: &Arg, f: &mut dyn FnMut(&Expr)) {
    match a {
        Arg::Expr(e) | Arg::Spread(e) => walk_expr(e, f),
    }
}

fn str16(s: &str) -> JsStr {
    JsStr::from_str(s)
}

fn fn_length(f: &Function) -> u32 {
    let mut n = 0;
    for p in &f.params {
        if p.init.is_some() {
            break;
        }
        n += 1;
    }
    n
}

pub fn simple_params(f: &Function) -> bool {
    f.rest.is_none() && f.params.iter().all(|p| p.init.is_none() && matches!(p.pattern, Pattern::Ident(_)))
}

impl Compiler {
    pub fn new() -> Self {
        Compiler { fns: Vec::new(), strings: Default::default(), chain: Vec::new(), next_is_fn_expr: false, next_default_ctor: false, next_field_name: None, next_module: None, referrer: None, outer: Vec::new() }
    }

    /// Compiles a lazy function (its first call); the code is kept in the template.
    pub fn compile_lazy(t: &FuncTemplate) -> CR<Rc<Code>> {
        if let Some(c) = &*t.code.borrow() {
            return Ok(c.clone());
        }
        let Some(lazy) = t.lazy.borrow().clone() else { return unsupported("function has no code") };
        let mut c = Compiler::new();
        c.outer = lazy.outer.clone();
        c.referrer = lazy.referrer.clone();
        c.next_is_fn_expr = lazy.is_fn_expr;
        c.strings = lazy.strings.clone();
        let code = c.function_code(&t.ast)?;
        *t.code.borrow_mut() = Some(code.clone());
        *t.lazy.borrow_mut() = None;
        Ok(code)
    }

    fn f(&mut self) -> &mut FnState {
        // There is always a function being compiled while compiling.
        let n = self.fns.len();
        &mut self.fns[n.saturating_sub(1)]
    }

    fn emit(&mut self, op: Op) -> usize {
        let f = self.f();
        f.ops.push(op);
        f.ops.len() - 1
    }

    /// What is compiled from here on comes from this place of the source.
    fn mark(&mut self, pos: u32) {
        let f = self.f();
        let at = f.ops.len() as u32;
        match f.marks.last_mut() {
            Some(m) if m.1 == pos => {}
            Some(m) if m.0 == at => m.1 = pos,
            _ => f.marks.push((at, pos)),
        }
    }

    fn here(&mut self) -> u32 {
        self.f().ops.len() as u32
    }

    fn patch(&mut self, at: usize, target: u32) {
        if let Some(op) = self.f().ops.get_mut(at) {
            match op {
                Op::Jump(t)
                | Op::JumpIfFalse(t)
                | Op::JumpIfTrue(t)
                | Op::JumpIfFalseKeep(t)
                | Op::JumpIfTrueKeep(t)
                | Op::JumpIfNotNullishKeep(t)
                | Op::JumpIfNullishUndef(t)
                | Op::PushHandler(t) => *t = target,
                Op::IterStep { exit, .. } | Op::ForInNext { exit, .. } => *exit = target,
                Op::GenResume { ret } => *ret = target,
                Op::AgAwaitIfReturn { skip } | Op::AsyncIterReturn { skip, .. } | Op::AsyncIterReturnThrow { skip, .. } => *skip = target,
                Op::AsyncIterResult { exit, .. } => *exit = target,
                Op::DisposeAsyncStep { end, .. } => *end = target,
                _ => {}
            }
        }
    }

    fn konst(&mut self, v: Value) -> u32 {
        let f = self.f();
        f.consts.push(v);
        (f.consts.len() - 1) as u32
    }

    /// The table of names of this compilation, shared with the code it makes (lazy bodies) and with a machine's
    /// `Atoms` (part 324).
    pub fn strings(&self) -> Rc<RefCell<Strings>> {
        self.strings.clone()
    }

    /// `prop_key_name`, from the table of names when the key is written as a name or a string (part 324).
    fn key_name(&mut self, k: &PropKey) -> JsStr {
        match k {
            PropKey::Ident(s) => self.shared(s),
            PropKey::Str(u) => match String::from_utf16(u) {
                Ok(s) => self.shared(&s),
                Err(_) => JsStr::from_slice(u),
            },
            other => prop_key_name(other),
        }
    }

    /// One string per name in the whole compilation: equal names are then mostly the same pointer.
    fn shared(&mut self, s: &str) -> JsStr {
        let h = crate::hashindex::name_hash(s);
        let mut t = self.strings.borrow_mut();
        let t = &mut *t;
        match t.1.find(h, |i| t.0.get(i).is_some_and(|x| x.0 == s)).and_then(|i| t.0.get(i)) {
            Some(x) => x.1.clone(),
            None => {
                let x = JsStr::from_str(s);
                x.hash();
                t.1.insert(h, t.0.len());
                t.0.push((s.into(), x.clone()));
                x
            }
        }
    }

    fn name(&mut self, s: &str) -> u32 {
        let x = self.shared(s);
        let f = self.f();
        let h = x.hash();
        if let Some(i) = f.names_at.find(h, |i| matches!(f.consts.get(i), Some(Value::Str(y)) if y.ptr_eq(&x))) {
            return i as u32;
        }
        f.names_at.insert(h, f.consts.len());
        f.consts.push(Value::Str(x));
        (f.consts.len() - 1) as u32
    }

    // ------------------------------------------------------------------ scopes

    fn push_scope(&mut self, has_env: bool, is_with: bool) {
        let f = self.f();
        let first = f.scopes.is_empty();
        let has_this = first && !f.is_arrow && !f.global && !f.is_eval;
        let var_scope = first && !f.global && !f.is_eval;
        f.infos.push(ScopeInfo { names: Vec::new(), nslots: 0, has_this, var_scope });
        let info = (f.infos.len() - 1) as u32;
        f.scopes.push(CScope { bindings: Vec::new(), has_env, is_with, info, next_slot: 0, index: Default::default(), indexed: 0, frozen: None });
    }

    fn pop_scope(&mut self) {
        let Some(s) = self.f().scopes.pop() else { return };
        let names = s.bindings.iter().map(|b| (self.shared(&b.name), b.kind, b.slot)).collect();
        let f = self.f();
        f.popped_info = s.info;
        if let Some(info) = f.infos.get_mut(s.info as usize) {
            info.nslots = s.next_slot;
            info.names = names;
        }
    }

    /// Leaves the environment of the scope just popped. When no instruction since its `PushEnv` can have kept it,
    /// it is given back at once, and a loop uses one environment for all its rounds.
    fn end_env(&mut self) {
        let f = self.f();
        let info = f.popped_info;
        let start = f.ops.iter().rposition(|o| matches!(o, Op::PushEnv(i) if *i == info));
        if let Some(body) = start.and_then(|s| f.ops.get_mut(s..)) {
            if !keeps_env(body) {
                for o in body.iter_mut() {
                    if matches!(o, Op::CopyEnv) {
                        *o = Op::Nop;
                    }
                }
                self.emit(Op::FreeEnv);
                return;
            }
        }
        self.emit(Op::PopEnv);
    }

    fn cur_info(&mut self) -> u32 {
        self.f().scopes.last().map(|s| s.info).unwrap_or(0)
    }

    /// Adds a binding to the innermost scope (or returns the existing one).
    fn bind(&mut self, name: &str, kind: BKind) -> u32 {
        let f = self.f();
        let n = f.scopes.len();
        let Some(sc) = f.scopes.get_mut(n.saturating_sub(1)) else { return 0 };
        if kind != BKind::Hidden {
            if let Some(b) = sc.find(name, crate::hashindex::name_hash(name)).and_then(|i| sc.bindings.get_mut(i)) {
                if kind != BKind::Var && kind != BKind::Param && b.kind != kind {
                    b.kind = kind;
                    let slot = b.slot;
                    sc.frozen = None;
                    return slot;
                }
                return b.slot;
            }
        }
        let slot = sc.next_slot;
        sc.next_slot += 1;
        sc.bindings.push(Binding { name: name.to_string(), slot, kind });
        sc.added();
        slot
    }

    /// A hidden slot in the function scope; returns (hops from the current scope, slot).
    fn hidden(&mut self) -> u32 {
        let f = self.f();
        let Some(sc) = f.scopes.first_mut() else { return 0 };
        let slot = sc.next_slot;
        sc.next_slot += 1;
        sc.bindings.push(Binding { name: String::new(), slot, kind: BKind::Hidden });
        sc.added();
        slot
    }

    fn hops_to_fn_scope(&mut self) -> u32 {
        let f = self.f();
        f.scopes.iter().skip(1).filter(|s| s.has_env).count() as u32
    }

    fn get_hidden(&mut self, slot: u32) {
        let hops = self.hops_to_fn_scope();
        self.emit(Op::GetLocalRaw { hops, slot });
    }

    fn set_hidden(&mut self, slot: u32) {
        let hops = self.hops_to_fn_scope();
        self.emit(Op::InitLocal { hops, slot });
    }

    /// Resolves a name: Some((hops, slot, kind)) for a static binding, None for a dynamic lookup.
    fn resolve(&mut self, name: &str) -> Option<(u32, u32, BKind)> {
        let hash = crate::hashindex::name_hash(name);
        let mut hops = 0u32;
        let nf = self.fns.len();
        for fi in (0..nf).rev() {
            let f = &self.fns[fi];
            for sc in f.scopes.iter().rev() {
                if sc.is_with {
                    return None;
                }
                if let Some(b) = sc.find(name, hash).and_then(|i| sc.bindings.get(i)) {
                    return Some((hops, b.slot, b.kind));
                }
                if sc.has_env {
                    hops += 1;
                }
            }
            // Sloppy direct eval may add vars here at run time; eval code sees its context only by name.
            if (f.has_eval && !f.strict) || f.is_eval {
                return None;
            }
        }
        for f in self.outer.iter().rev() {
            for sc in f.scopes.iter().rev() {
                if sc.is_with {
                    return None;
                }
                if let Some(b) = sc.find(name, hash).and_then(|i| sc.bindings.get(i)) {
                    return Some((hops, b.slot, b.kind));
                }
                if sc.has_env {
                    hops += 1;
                }
            }
            if (f.has_eval && !f.strict) || f.is_eval {
                return None;
            }
        }
        None
    }

    /// Can only the global environment have this unresolved name (no `with`, no eval in between)?
    fn only_global(&self) -> bool {
        !self.fns.iter().any(|f| (f.has_eval && !f.strict) || f.is_eval || f.scopes.iter().any(|s| s.is_with))
            && !self.outer.iter().any(|f| (f.has_eval && !f.strict) || f.is_eval || f.scopes.iter().any(|s| s.is_with))
    }

    /// Pushes the reference of an unresolved name (constant `k`).
    fn emit_resolve(&mut self, k: u32) {
        let op = if self.only_global() { Op::ResolveGlobal(k) } else { Op::ResolveRef(k) };
        self.emit(op);
    }

    fn get_var(&mut self, name: &str) {
        if name == "arguments" {
            self.note_arguments();
        }
        match self.resolve(name) {
            Some((hops, slot, BKind::Import)) => {
                let n = self.name(name);
                self.emit(Op::GetImport { hops, slot, name: n });
            }
            Some((hops, slot, _)) => {
                let n = self.name(name);
                self.emit(Op::GetLocal { hops, slot, name: n });
            }
            None => {
                let n = self.name(name);
                let strict = self.f().strict;
                if self.only_global() {
                    self.emit(Op::GetGlobal { name: n, strict });
                } else if strict {
                    self.emit(Op::GetNameStrict(n));
                } else {
                    self.emit(Op::GetName(n));
                }
            }
        }
    }

    /// Assigns the top of the stack to a name (keeps it).
    fn set_var(&mut self, name: &str) {
        let strict = self.f().strict;
        match self.resolve(name) {
            Some((hops, slot, kind)) => {
                let n = self.name(name);
                let k = match kind {
                    BKind::Const | BKind::Import => 1,
                    BKind::SelfName => {
                        if strict { 1 } else { 2 }
                    }
                    _ => 0,
                };
                self.emit(Op::SetLocal { hops, slot, name: n, kind: k });
            }
            None => {
                let n = self.name(name);
                let op = if self.only_global() { Op::SetGlobal { name: n, strict } } else { Op::SetName { name: n, strict } };
                self.emit(op);
            }
        }
    }

    /// Initializes a declared binding with the top of the stack (pops).
    fn init_var(&mut self, name: &str) {
        match self.resolve(name) {
            Some((hops, slot, _)) => {
                self.emit(Op::InitLocal { hops, slot });
            }
            None => {
                // Global lexical or var: global declarations.
                let n = self.name(name);
                self.emit(Op::InitGlobalLex(n));
            }
        }
    }

    fn note_arguments(&mut self) {
        // `arguments` belongs to the nearest non-arrow function.
        let nf = self.fns.len();
        for fi in (0..nf).rev() {
            if !self.fns[fi].is_arrow && !self.fns[fi].global {
                self.fns[fi].uses_arguments = true;
                return;
            }
        }
    }

    // ------------------------------------------------------------------ entry points

    /// Compiles a Module body as a generator function (async when it has top-level `await`): calling it runs
    /// InitializeEnvironment (hoisted functions, TDZ bindings) and stops at the start, so the linker can fill the
    /// import slots; resuming it evaluates the module. `imports` = (local name, namespace import?).
    pub fn compile_module(&mut self, prog: &Program, imports: Vec<(String, bool)>, index: u32) -> CR<(Rc<FuncTemplate>, bool)> {
        let mut body = Vec::new();
        for s in &prog.body {
            match s {
                Stmt::Import(_) => {}
                Stmt::Export(e) => match &**e {
                    ExportDecl::Named { .. } | ExportDecl::All { .. } => {}
                    ExportDecl::Decl(d) => body.push(d.clone()),
                    ExportDecl::DefaultDecl(Stmt::Function(f)) if f.name.is_none() => {
                        let mut g = (**f).clone();
                        g.name = Some("*default*".into());
                        body.push(Stmt::Function(Rc::new(g)));
                    }
                    ExportDecl::DefaultDecl(Stmt::Class(c)) if c.name.is_none() => {
                        body.push(Stmt::Var(VarKind::Let, alloc::vec![VarDecl { target: Pattern::Ident("*default*".into()), init: Some(Expr::Class(c.clone())), pos: c.start as u32 }]));
                    }
                    ExportDecl::DefaultDecl(d) => body.push(d.clone()),
                    ExportDecl::Default(e) => {
                        body.push(Stmt::Var(VarKind::Let, alloc::vec![VarDecl { target: Pattern::Ident("*default*".into()), init: Some(e.clone()), pos: 0 }]));
                    }
                },
                other => body.push(other.clone()),
            }
        }
        let tla = has_top_level_await(&body);
        let func = Rc::new(Function {
            name: None,
            kind: FnKind::Normal,
            is_async: tla,
            is_generator: true,
            params: Vec::new(),
            rest: None,
            body,
            expression_body: false,
            strict: true,
            start: 0,
            end: 0,
            text: prog.text.clone(),
            lazy: None,
        });
        self.next_module = Some((imports, index));
        let t = self.compile_function(&func, Some(""))?;
        Ok((t, tla))
    }

    /// Compiles a Script. Top-level declarations become globals.
    /// `value`: the completion value of the script is wanted (it costs an instruction per statement).
    pub fn compile_script(&mut self, prog: &Program, value: bool) -> CR<Rc<Code>> {
        self.fns.push(FnState { src: prog.text.clone(), ..FnState::new(prog.strict, false, true) });
        self.push_scope(true, false);
        // Global declarations (GlobalDeclarationInstantiation, simplified): vars, functions, lexicals.
        let mut vars = Vec::new();
        var_names(&prog.body, &mut vars);
        let lex = lexical_decls(&prog.body, true);
        let tops = top_functions(&prog.body);
        let fnames: Vec<String> = tops.iter().filter_map(|f| f.name.clone()).collect();
        for (name, _, _) in &lex {
            let n = self.name(name);
            self.emit(Op::CheckGlobalLex(n));
        }
        for v in vars.iter().chain(fnames.iter()) {
            let n = self.name(v);
            self.emit(Op::CheckGlobalVarName(n));
        }
        let mut seen: Vec<&String> = Vec::new();
        for f in fnames.iter().rev() {
            if !seen.contains(&f) {
                seen.push(f);
                let n = self.name(f);
                self.emit(Op::CheckGlobalFn(n));
            }
        }
        for v in &vars {
            if !fnames.contains(v) {
                let n = self.name(v);
                self.emit(Op::CheckGlobalVar(n));
            }
        }
        for v in &vars {
            let n = self.name(v);
            self.emit(Op::DeclareGlobalVar(n));
        }
        if !prog.strict {
            let mut ab = Vec::new();
            annex_b_names(&prog.body, &mut ab, false);
            for n in ab {
                if !lex.iter().any(|(l, _, _)| *l == n) {
                    let k = self.name(&n);
                    let declared = vars.contains(&n) || fnames.contains(&n);
                    self.emit(Op::AnnexBDeclare { name: k, declared, eval: false });
                    let h = self.hidden();
                    self.set_hidden(h);
                    self.f().annexb_slots.push((n, h));
                }
            }
        }
        for (name, kind, _) in lex {
            let n = self.name(&name);
            self.emit(Op::DeclareGlobalLex { name: n, is_const: kind == BKind::Const });
        }
        for func in tops {
            let idx = self.function_template(&func)?;
            self.emit(Op::Closure(idx));
            let n = self.name(func.name.as_deref().unwrap_or(""));
            self.emit(Op::DeclareGlobalFn(n));
        }
        let result = self.hidden();
        self.emit(Op::Undef);
        self.set_hidden(result);
        for s in &prog.body {
            self.stmt(s, value.then_some(result))?;
        }
        self.get_hidden(result);
        self.emit(Op::Return);
        self.pop_scope();
        Ok(self.finish_fn())
    }

    /// Compiles eval code (19.2.1.3 EvalDeclarationInstantiation, simplified): `global` = the variable
    /// environment is the global one; otherwise sloppy vars go to the nearest var scope at run time.
    pub fn compile_eval(&mut self, prog: &Program, global: bool, in_params: bool) -> CR<Rc<Code>> {
        let strict = prog.strict;
        let _ = global;
        let mut st = FnState::new(strict, false, false);
        st.is_eval = true;
        st.src = prog.text.clone();
        self.fns.push(st);
        self.push_scope(true, false);
        let mut vars = Vec::new();
        var_names(&prog.body, &mut vars);
        let funcs = top_functions(&prog.body);
        let fnames: Vec<String> = funcs.iter().filter_map(|f| f.name.clone()).collect();
        if strict {
            for v in vars.iter().chain(fnames.iter()) {
                let slot = self.bind(v, BKind::Var);
                self.emit(Op::Undef);
                self.emit(Op::InitLocal { hops: 0, slot });
            }
            for f in &funcs {
                let idx = self.function_template(f)?;
                self.emit(Op::Closure(idx));
                self.init_var(f.name.as_deref().unwrap_or(""));
            }
        } else {
            // EvalDeclarationInstantiation: every check before any binding is created.
            for v in vars.iter().chain(fnames.iter()) {
                let n = self.name(v);
                self.emit(Op::EvalCheckVar { name: n, in_params });
            }
            let mut seen: Vec<&String> = Vec::new();
            for f in fnames.iter().rev() {
                if !seen.contains(&f) {
                    seen.push(f);
                    let n = self.name(f);
                    self.emit(Op::EvalCheckGlobalFn(n));
                }
            }
            for v in &vars {
                if !fnames.contains(v) {
                    let n = self.name(v);
                    self.emit(Op::EvalCheckGlobalVar(n));
                }
            }
            let lexn: Vec<String> = lexical_decls(&prog.body, true).into_iter().map(|(n, _, _)| n).collect();
            let mut ab = Vec::new();
            annex_b_names(&prog.body, &mut ab, false);
            for n in ab {
                if !lexn.contains(&n) {
                    let k = self.name(&n);
                    let declared = vars.contains(&n) || fnames.contains(&n);
                    self.emit(Op::AnnexBDeclare { name: k, declared, eval: true });
                    let h = self.hidden();
                    self.set_hidden(h);
                    self.f().annexb_slots.push((n, h));
                }
            }
            for v in &vars {
                if fnames.contains(v) {
                    continue;
                }
                let n = self.name(v);
                self.emit(Op::DeclareEvalVar(n));
            }
            for f in &funcs {
                let idx = self.function_template(f)?;
                self.emit(Op::Closure(idx));
                let n = self.name(f.name.as_deref().unwrap_or(""));
                self.emit(Op::DeclareEvalFn(n));
            }
        }
        for (name, kind, _) in lexical_decls(&prog.body, true) {
            let slot = self.bind(&name, kind);
            self.emit(Op::Empty);
            self.emit(Op::InitLocal { hops: 0, slot });
        }
        let result = self.hidden();
        self.emit(Op::Undef);
        self.set_hidden(result);
        for s in &prog.body {
            self.stmt(s, Some(result))?;
        }
        self.get_hidden(result);
        self.emit(Op::Return);
        self.pop_scope();
        Ok(self.finish_fn())
    }

    fn finish_fn(&mut self) -> Rc<Code> {
        let mut f = self.fns.pop().unwrap_or_else(|| FnState::new(false, false, false));
        let scopes = f.infos.into_iter().map(Rc::new).collect();
        let captures = keeps_env(&f.ops);
        let needs_args = f.ops.iter().any(|o| matches!(o, Op::GetArg(_) | Op::RestArgs(_) | Op::Arguments | Op::SuperCallDefault | Op::CallEval { .. } | Op::CallEvalSpread { .. }));
        fuse(&mut f.ops);
        Rc::new(Code { captures, needs_args, hints: f.ops.iter().map(|_| Default::default()).collect(), ops: f.ops, globals: f.consts.iter().map(|_| Default::default()).collect(), consts: f.consts, funcs: f.funcs, scopes, templates: f.templates, fn_scope: 0, marks: f.marks, src: f.src })
    }

    /// Creates the template of a nested function and compiles its body.
    fn function_template(&mut self, func: &Rc<Function>) -> CR<u32> {
        let t = self.compile_function(func, None)?;
        let f = self.f();
        f.funcs.push(t);
        Ok((f.funcs.len() - 1) as u32)
    }

    /// Compiles the body of a function into its own code.
    fn function_code(&mut self, func: &Rc<Function>) -> CR<Rc<Code>> {
        // A body skipped at reading (the browser's own code) is read now.
        let full;
        let func = if func.lazy.is_some() {
            full = crate::parser::lazy_body(func).map_err(|e| CompileError(e.msg))?;
            &full
        } else {
            func
        };
        let is_arrow = func.kind == FnKind::Arrow;
        let mut st = FnState::new(func.strict, is_arrow, false);
        st.src = func.text.clone();
        st.is_generator = func.is_generator;
        st.is_async = func.is_async;
        st.has_eval = contains_direct_eval(func);
        st.is_method = !matches!(func.kind, FnKind::Normal | FnKind::Arrow);
        st.is_derived_ctor = func.kind == FnKind::DerivedConstructor;
        st.is_field = func.kind == FnKind::ClassField;
        self.fns.push(st);
        match self.function_body(func) {
            Ok(()) => Ok(self.finish_fn()),
            Err(e) => {
                self.fns.pop();
                Err(e)
            }
        }
    }

    /// Can this function be compiled at its first call? Its body must need nothing from the compiler but what
    /// `lazy_here` keeps: not a class constructor or field (they are made together with the class) or a module
    /// body. (Arrows find `this`, `arguments` and `super` of the function around them in the frozen scopes.)
    fn can_wait(&self, func: &Function) -> bool {
        matches!(func.kind, FnKind::Normal | FnKind::Arrow | FnKind::Method | FnKind::Getter | FnKind::Setter)
            && !self.next_default_ctor
            && self.next_field_name.is_none()
            && self.next_module.is_none()
            && !self.fns.is_empty()
    }

    /// What a lazy function written here will need: the functions around it as they are now.
    fn lazy_here(&mut self) -> Lazy {
        let mut outer = self.outer.clone();
        for f in self.fns.iter_mut() {
            let scopes = f.scopes.iter_mut().map(|s| s.freeze()).collect();
            outer.push(Rc::new(OuterFn {
                scopes,
                has_eval: f.has_eval,
                strict: f.strict,
                is_eval: f.is_eval,
                module: f.module,
                is_arrow: f.is_arrow,
                global: f.global,
                is_method: f.is_method,
                is_derived_ctor: f.is_derived_ctor,
                is_field: f.is_field,
            }));
        }
        let is_fn_expr = core::mem::replace(&mut self.next_is_fn_expr, false);
        Lazy { outer, is_fn_expr, referrer: self.referrer.clone(), strings: self.strings.clone() }
    }

    fn compile_function(&mut self, func: &Rc<Function>, name_override: Option<&str>) -> CR<Rc<FuncTemplate>> {
        let is_arrow = func.kind == FnKind::Arrow;
        let (code, lazy) = if self.can_wait(func) {
            (None, Some(Rc::new(self.lazy_here())))
        } else {
            (Some(self.function_code(func)?), None)
        };
        let mut name = name_override.map(|s| s.to_string()).or_else(|| func.name.clone()).unwrap_or_default();
        if name == "*default*" {
            name = "default".into();
        }
        Ok(Rc::new(FuncTemplate {
            code: RefCell::new(code),
            name: self.shared(&name),
            length: fn_length(func),
            kind: func.kind,
            ctor: ctor_kind(func, is_arrow),
            class_ctor: matches!(func.kind, FnKind::ClassConstructor | FnKind::DerivedConstructor),
            is_async: func.is_async,
            is_generator: func.is_generator,
            strict: func.strict,
            is_arrow,
            simple_params: simple_params(func),
            nparams: func.params.len() as u32,
            ast: func.clone(),
            lazy: RefCell::new(lazy),
        }))
    }

    /// Function scope layout: slot 0 = this, 1 = new.target, 2 = the function itself (non-arrow functions),
    /// then parameters, `arguments`, vars, lexicals, hidden slots.
    fn function_body(&mut self, func: &Rc<Function>) -> CR<()> {
        let is_fn_expr = core::mem::replace(&mut self.next_is_fn_expr, false);
        let default_ctor = core::mem::replace(&mut self.next_default_ctor, false);
        let field_name = self.next_field_name.take();
        self.push_scope(true, false);
        let is_arrow = func.kind == FnKind::Arrow;
        if !is_arrow {
            self.bind("%this", BKind::Hidden);
            self.bind("%newtarget", BKind::Hidden);
            self.bind("%fn", BKind::Hidden);
        }
        // Module code: the import bindings come first (filled in by the linker before the body runs).
        if let Some((imports, idx)) = self.next_module.take() {
            self.f().module = Some(idx);
            for (n, ns) in imports {
                self.bind(&n, if ns { BKind::Const } else { BKind::Import });
            }
        }
        // Async functions: the promise exists before the parameters are evaluated (their errors reject it).
        if func.is_async && !func.is_generator {
            self.emit(Op::InitialYield);
        }
        // Base class constructors initialize the instance elements before the parameters ([[Construct]]).
        if func.kind == FnKind::ClassConstructor {
            self.emit(Op::InitFields);
        }
        if default_ctor && func.kind == FnKind::DerivedConstructor {
            self.emit(Op::SuperCallDefault);
            self.emit(Op::Pop);
        }
        // Field initializers: `return <expr>` with NamedEvaluation of anonymous functions / classes.
        if func.kind == FnKind::ClassField && func.expression_body {
            if let Some(Stmt::Return(Some(e), _)) = func.body.first() {
                match &field_name {
                    Some(Some(n)) => self.expr_named(e, Some(n))?,
                    Some(None) if is_anonymous_fn(e) => {
                        self.emit(Op::FieldKey);
                        match strip_paren(e) {
                            Expr::Class(c) => self.class_impl(c, None, true)?,
                            other => {
                                self.expr(other)?;
                                self.emit(Op::SetFnName(0));
                            }
                        }
                        self.emit(Op::Swap);
                        self.emit(Op::Pop);
                    }
                    _ => self.expr(e)?,
                }
                self.emit(Op::Return);
                self.pop_scope();
                return Ok(());
            }
        }
        // Parameter names.
        let mut pnames = Vec::new();
        for p in &func.params {
            crate::parser::bound_names(&p.pattern, &mut pnames);
        }
        if let Some(r) = &func.rest {
            crate::parser::bound_names(r, &mut pnames);
        }
        let simple = simple_params(func);
        // Simple parameters take slots 3.. in order (the VM copies arguments there).
        if simple {
            for p in &func.params {
                if let Pattern::Ident(n) = &p.pattern {
                    // Duplicate names (sloppy): the last one wins, so each gets its own slot.
                    let f = self.f();
                    if let Some(sc) = f.scopes.last_mut() {
                        let slot = sc.next_slot;
                        sc.next_slot += 1;
                        sc.bindings.retain(|b| b.name != *n);
                        sc.index.clear();
                        sc.indexed = 0;
                        sc.bindings.push(Binding { name: n.clone(), slot, kind: BKind::Param });
                        sc.added();
                    }
                }
            }
        } else {
            // Parameters are in their TDZ until bound, in order.
            for n in &pnames {
                let slot = self.bind(n, BKind::Let);
                self.emit(Op::Empty);
                self.emit(Op::InitLocal { hops: 0, slot });
            }
        }
        // `arguments`
        let has_eval = self.f().has_eval;
        let needs_args = !is_arrow && self.f().module.is_none() && (contains_arguments_fn(func) || has_eval) && !pnames.iter().any(|n| n == "arguments");
        let argc_only = needs_args && func.strict && !has_eval && !func.is_generator && !func.is_async && only_arguments_length(func);
        self.f().argc_only = argc_only;
        let needs_args = needs_args && !argc_only;
        if needs_args {
            let slot = self.bind("arguments", BKind::Var);
            self.f().arguments_slot = Some(slot);
            self.f().uses_arguments = true;
            self.emit(Op::Arguments);
            let hops = 0;
            self.emit(Op::InitLocal { hops, slot });
        }
        // Function name binding for named function expressions is handled by the VM (slot 2 = %fn); give the
        // name its own binding if nothing else declares it.
        let mut vars = Vec::new();
        var_names(&func.body, &mut vars);
        let lex = lexical_decls(&func.body, true);
        let tops = top_functions(&func.body);
        // A named function expression sees its own name (immutable), unless something inside declares it.
        if is_fn_expr {
            if let Some(n) = &func.name {
                let mut ab = Vec::new();
                if !func.strict {
                    annex_b_names(&func.body, &mut ab, false);
                }
                let taken = pnames.contains(n)
                    || vars.contains(n)
                    || ab.contains(n)
                    || lex.iter().any(|(l, _, _)| l == n)
                    || tops.iter().any(|t| t.name.as_ref() == Some(n))
                    || self.f().scopes.last().is_some_and(|sc| sc.bindings.iter().any(|b| b.name == *n));
                if !taken {
                    let slot = self.bind(n, BKind::SelfName);
                    self.emit(Op::GetLocalRaw { hops: 0, slot: 2 });
                    self.emit(Op::InitLocal { hops: 0, slot });
                }
            }
        }
        // Non-simple parameters: evaluate them in order (with defaults and patterns) from the arguments.
        if !simple {
            self.f().in_params = true;
            for (i, p) in func.params.iter().enumerate() {
                self.emit(Op::GetArg(i as u32));
                if let Some(init) = &p.init {
                    self.default_value(init, pattern_name(&p.pattern))?;
                }
                self.bind_pattern(&p.pattern, true)?;
            }
            if let Some(r) = &func.rest {
                self.emit(Op::RestArgs(func.params.len() as u32));
                self.bind_pattern(r, true)?;
            }
            self.f().in_params = false;
            // Parameter expressions: the body gets its own variable environment (FunctionDeclarationInstantiation
            // step 28), so closures in the parameters do not see the body's declarations.
            self.push_scope(true, false);
            let idx = self.cur_info();
            if let Some(info) = self.f().infos.get_mut(idx as usize) {
                info.var_scope = true;
            }
            self.emit(Op::PushEnv(idx));
            self.f().body_env = true;
            for v in &vars {
                let same = pnames.contains(v) || (v == "arguments" && needs_args);
                if same {
                    self.get_var(v);
                } else {
                    self.emit(Op::Undef);
                }
                let slot = self.bind(v, BKind::Var);
                self.emit(Op::InitLocal { hops: 0, slot });
            }
        } else {
            for v in &vars {
                // (The slots of a new environment are undefined already.)
                if !pnames.contains(v) && !(v == "arguments" && needs_args) {
                    self.bind(v, BKind::Var);
                }
            }
        }
        if !func.strict {
            let mut ab = Vec::new();
            annex_b_names(&func.body, &mut ab, false);
            for n in ab {
                let lexical = lex.iter().any(|(l, _, _)| *l == n);
                if !pnames.contains(&n) && !vars.contains(&n) && !lexical && n != "arguments" {
                    let slot = self.bind(&n, BKind::Var);
                    self.emit(Op::Undef);
                    self.emit(Op::InitLocal { hops: 0, slot });
                }
            }
        }
        for (n, k, _) in &lex {
            let slot = self.bind(n, *k);
            let _ = slot;
        }
        // All the names first: the functions may mention each other.
        for n in tops.iter().filter_map(|t| t.name.as_ref()) {
            self.bind(n, BKind::Var);
        }
        for t in &tops {
            if let Some(n) = &t.name {
                let slot = self.bind(n, BKind::Var);
                let idx = self.function_template(t)?;
                self.emit(Op::Closure(idx));
                self.emit(Op::InitLocal { hops: 0, slot });
            }
        }
        // Lexical bindings start uninitialized (TDZ).
        for (n, _, _) in &lex {
            if let Some((hops, slot, _)) = self.resolve(n) {
                self.emit(Op::Empty);
                self.emit(Op::InitLocal { hops, slot });
            }
        }
        if func.is_generator {
            self.emit(Op::InitialYield);
        }
        let saved = func.body.len();
        let _ = saved;
        if has_using(&func.body) {
            let d = self.begin_dispose_scope(has_await_using(&func.body));
            for s in &func.body {
                self.stmt(s, None)?;
            }
            self.end_dispose_scope(d);
        } else {
            for s in &func.body {
                self.stmt(s, None)?;
            }
        }
        self.emit(Op::Undef);
        self.emit(Op::Return);
        if self.f().body_env {
            self.pop_scope();
        }
        self.pop_scope();
        Ok(())
    }

    // ------------------------------------------------------------------ statements

    /// Compiles a statement. `result` = hidden slot receiving completion values (script top level).
    fn stmt(&mut self, s: &Stmt, result: Option<u32>) -> CR<()> {
        if let Some(r) = result {
            // Control statements complete with undefined unless their body produced a value (UpdateEmpty).
            if matches!(s, Stmt::If(..) | Stmt::For { .. } | Stmt::ForIn { .. } | Stmt::ForOf { .. } | Stmt::While(..) | Stmt::DoWhile(..) | Stmt::Switch(..) | Stmt::Try { .. } | Stmt::With(..)) {
                self.emit(Op::Undef);
                self.set_hidden(r);
            }
        }
        match s {
            Stmt::Expr(e, pos) => {
                self.mark(*pos);
                match (strip_paren(e), result) {
                    // Nobody sees the old value.
                    (Expr::Update { inc, target, .. }, None) => self.update(*inc, true, target)?,
                    _ => self.expr(e)?,
                }
                match result {
                    Some(r) => self.set_hidden(r),
                    None => {
                        self.emit(Op::Pop);
                    }
                }
            }
            Stmt::Var(kind, decls) => {
                for d in decls {
                    self.mark(d.pos);
                    match &d.init {
                        Some(init) => match &d.target {
                            Pattern::Ident(n) if *kind == VarKind::Var && self.resolve(n).is_none() => {
                                // `var x = e` is PutValue on a reference resolved before `e` (it may be a
                                // `with` object).
                                let strict = self.f().strict;
                                let k = self.name(n);
                                self.emit_resolve(k);
                                self.expr_named(init, Some(n))?;
                                self.emit(Op::SetNameRef { name: k, strict });
                                self.emit(Op::Pop);
                            }
                            _ => {
                                self.expr_named(init, pattern_name(&d.target))?;
                                if matches!(*kind, VarKind::Using | VarKind::AwaitUsing) {
                                    if let Some(code) = self.dispose_code() {
                                        self.emit(Op::DisposeAdd { slot: code, is_async: *kind == VarKind::AwaitUsing });
                                    }
                                }
                                self.bind_pattern(&d.target, *kind != VarKind::Var)?;
                            }
                        },
                        None => {
                            if *kind != VarKind::Var {
                                self.emit(Op::Undef);
                                self.bind_pattern(&d.target, true)?;
                            }
                        }
                    }
                }
            }
            Stmt::Function(f) => {
                // Hoisted; Annex B: in sloppy blocks, also copy to the var binding.
                let _ = f;
            }
            Stmt::Class(c) => {
                self.class(c, c.name.as_deref())?;
                if let Some(n) = &c.name {
                    self.init_var(n);
                } else {
                    self.emit(Op::Pop);
                }
            }
            Stmt::Block(body) => self.block(body, result, Vec::new())?,
            Stmt::Empty | Stmt::Debugger => {}
            Stmt::If(test, cons, alt, pos) => {
                self.mark(*pos);
                self.expr(test)?;
                let j = self.emit(Op::JumpIfFalse(0));
                self.stmt(cons, result)?;
                match alt {
                    Some(a) => {
                        let j2 = self.emit(Op::Jump(0));
                        let h = self.here();
                        self.patch(j, h);
                        self.stmt(a, result)?;
                        let h = self.here();
                        self.patch(j2, h);
                    }
                    None => {
                        let h = self.here();
                        self.patch(j, h);
                    }
                }
            }
            Stmt::While(test, body) => {
                let labels = core::mem::take(&mut self.f().pending_labels);
                let top = self.here();
                self.expr(test)?;
                let exit = self.emit(Op::JumpIfFalse(0));
                self.loop_body(body, labels, None, result)?;
                let (breaks, continues) = self.pop_loop();
                for c in continues {
                    self.patch(c, top);
                }
                self.emit(Op::Jump(top));
                let end = self.here();
                self.patch(exit, end);
                for b in breaks {
                    self.patch(b, end);
                }
            }
            Stmt::DoWhile(body, test) => {
                let labels = core::mem::take(&mut self.f().pending_labels);
                let top = self.here();
                self.loop_body(body, labels, None, result)?;
                let (breaks, continues) = self.pop_loop();
                let cont = self.here();
                for c in continues {
                    self.patch(c, cont);
                }
                self.expr(test)?;
                self.emit(Op::JumpIfTrue(top));
                let end = self.here();
                for b in breaks {
                    self.patch(b, end);
                }
            }
            Stmt::For { init, test, update, body } => self.for_stmt(init, test, update, body, result)?,
            Stmt::ForIn { head, right, body } => self.for_in(head, right, body, result)?,
            Stmt::ForOf { head, right, body, is_await } => {
                if *is_await {
                    if !self.f().is_async {
                        return unsupported("top-level for await");
                    }
                    self.for_await(head, right, body, result)?
                } else {
                    self.for_of(head, right, body, result)?
                }
            }
            Stmt::Continue(label) => self.jump_out(label.as_deref(), true)?,
            Stmt::Break(label) => self.jump_out(label.as_deref(), false)?,
            Stmt::Return(Some(e), pos) if self.tail_ok() => {
                self.mark(*pos);
                self.tail_return(e)?;
            }
            Stmt::Return(e, pos) => {
                self.mark(*pos);
                match e {
                    Some(e) => {
                        self.expr(e)?;
                        if self.f().is_async && self.f().is_generator {
                            self.emit(Op::Await);
                            self.emit(Op::GenResume { ret: 0 });
                        }
                    }
                    None => {
                        self.emit(Op::Undef);
                    }
                }
                if self.has_cleanup() {
                    let t = self.hidden();
                    self.set_hidden(t);
                    self.cleanup_all()?;
                    // Every environment pushed in this function has been popped (but the body's own one).
                    let hops = u32::from(self.f().body_env);
                    self.emit(Op::GetLocalRaw { hops, slot: t });
                }
                self.emit(Op::Return);
            }
            Stmt::With(obj, body) => {
                self.expr(obj)?;
                self.emit(Op::PushWith);
                self.push_scope(true, true);
                self.f().ctrl.push(Ctrl::Env);
                let r = self.stmt(body, result);
                self.f().ctrl.pop();
                self.pop_scope();
                r?;
                self.end_env();
            }
            Stmt::Switch(disc, cases) => self.switch(disc, cases, result)?,
            Stmt::Labeled(label, body) => {
                let mut labels = core::mem::take(&mut self.f().pending_labels);
                labels.push(label.clone());
                let is_loop = matches!(**body, Stmt::For { .. } | Stmt::ForIn { .. } | Stmt::ForOf { .. } | Stmt::While(..) | Stmt::DoWhile(..));
                if is_loop || matches!(**body, Stmt::Labeled(..)) {
                    self.f().pending_labels = labels;
                    self.stmt(body, result)?;
                } else {
                    self.f().ctrl.push(Ctrl::Block { labels, breaks: Vec::new() });
                    let r = self.stmt(body, result);
                    let c = self.f().ctrl.pop();
                    r?;
                    let end = self.here();
                    if let Some(Ctrl::Block { breaks, .. }) = c {
                        for b in breaks {
                            self.patch(b, end);
                        }
                    }
                }
            }
            Stmt::Throw(e, pos) => {
                self.mark(*pos);
                self.expr(e)?;
                self.emit(Op::Throw);
            }
            Stmt::Try { block, param, handler, finalizer } => self.try_stmt(block, param, handler, finalizer, result)?,
            // Module code: imports are bound before the body; exports were unwrapped by `compile_module`.
            Stmt::Import(_) => {}
            Stmt::Export(_) => return unsupported("export outside module top level"),
        }
        Ok(())
    }

    fn block(&mut self, body: &[Stmt], result: Option<u32>, extra: Vec<(String, BKind)>) -> CR<()> {
        let strict = self.f().strict;
        let lex = lexical_decls(body, false);
        let needs_env = !lex.is_empty() || !extra.is_empty();
        if needs_env {
            self.push_scope(true, false);
            let idx = self.cur_info();
            self.emit(Op::PushEnv(idx));
            self.f().ctrl.push(Ctrl::Env);
            for (n, k) in &extra {
                self.bind(n, *k);
            }
            for (n, k, _) in &lex {
                let slot = self.bind(n, *k);
                if *k != BKind::Fn {
                    self.emit(Op::Empty);
                    self.emit(Op::InitLocal { hops: 0, slot });
                }
            }
            for (n, k, f) in &lex {
                if let (BKind::Fn, Some(f)) = (k, f) {
                    let idx = self.function_template(f)?;
                    self.emit(Op::Closure(idx));
                    self.init_var(n);
                }
            }
        }
        let using = if has_using(body) { Some(self.begin_dispose_scope(has_await_using(body))) } else { None };
        let r: CR<()> = (|| {
            for s in body {
                self.stmt(s, result)?;
                // Annex B.3.3: a sloppy block-level function also sets the function-scope var when evaluated.
                if !strict {
                    if let Stmt::Function(f) = s {
                        if let (Some(n), false, false) = (&f.name, f.is_async, f.is_generator) {
                            self.annex_b_copy(n);
                        }
                    }
                }
            }
            Ok(())
        })();
        if let Some(d) = using {
            if r.is_ok() {
                self.end_dispose_scope(d);
            } else {
                self.f().ctrl.pop();
            }
        }
        if needs_env {
            self.f().ctrl.pop();
            self.pop_scope();
            if r.is_ok() {
                self.end_env();
            }
        }
        r
    }

    /// Annex B.3.3: copies the block binding of a function to the var of the same name in the function scope.
    fn annex_b_copy(&mut self, name: &str) {
        let f = self.f();
        let n = f.scopes.len();
        if n < 2 {
            return;
        }
        // Only when no enclosing (non-function) scope declares the name lexically.
        let mut blocked = false;
        let first = 1 + usize::from(f.body_env);
        for sc in f.scopes[first.min(n - 1)..n - 1].iter() {
            if sc.bindings.iter().any(|b| b.name == name && b.kind != BKind::CatchParam && b.kind != BKind::Hidden) {
                blocked = true;
            }
        }
        // B.3.3.1: not over a parameter, a lexical declaration of the function or `arguments`.
        let fn_code = !f.global && !f.is_eval;
        let fn_has = f.scopes[..first.min(n)].iter().any(|sc| {
            sc.bindings.iter().any(|b| b.name == name && (matches!(b.kind, BKind::Let | BKind::Const) || (fn_code && b.kind == BKind::Param)))
        }) || (fn_code && name == "arguments");
        if blocked || fn_has {
            return;
        }
        if self.f().global || self.f().is_eval {
            // Script / eval code: only if the var binding was found definable at the start (B.3.3.2, B.3.3.3).
            let Some(h) = self.f().annexb_slots.iter().find(|(n, _)| n == name).map(|x| x.1) else { return };
            self.get_hidden(h);
            let j = self.emit(Op::JumpIfFalse(0));
            self.get_var(name);
            let nm = self.name(name);
            self.emit(Op::AnnexBSetVar(nm));
            let here = self.here();
            self.patch(j, here);
            return;
        }
        // The variable scope: the function scope, or the body's own one (parameter expressions).
        let vs = usize::from(self.f().body_env);
        self.get_var(name);
        let f = self.f();
        let hops = f.scopes.iter().skip(vs + 1).filter(|s| s.has_env).count() as u32;
        let Some(sc) = f.scopes.get_mut(vs) else { return };
        let slot = match sc.bindings.iter().find(|b| b.name == name) {
            Some(b) => b.slot,
            None => {
                // Declared at function start as var (undefined) by hoisting would be ideal; bind now.
                let slot = sc.next_slot;
                sc.next_slot += 1;
                sc.bindings.push(Binding { name: name.to_string(), slot, kind: BKind::Var });
                sc.added();
                slot
            }
        };
        self.emit(Op::InitLocal { hops, slot });
    }

    fn loop_body(&mut self, body: &Stmt, labels: Vec<String>, iter: Option<u32>, result: Option<u32>) -> CR<()> {
        let depth = self.f().scopes.len();
        self.f().ctrl.push(Ctrl::Loop { labels, breaks: Vec::new(), continues: Vec::new(), iter, depth });
        self.stmt(body, result)
    }

    fn pop_loop(&mut self) -> (Vec<usize>, Vec<usize>) {
        match self.f().ctrl.pop() {
            Some(Ctrl::Loop { breaks, continues, .. }) => (breaks, continues),
            _ => (Vec::new(), Vec::new()),
        }
    }

    /// Environment hops from scope depth `depth` (exclusive) down to the function scope.
    fn hops_at(&mut self, depth: usize) -> u32 {
        let f = self.f();
        f.scopes.iter().take(depth).skip(1).filter(|s| s.has_env).count() as u32
    }

    /// Encodes a hidden slot with the hops from the current scope (for iterator / enumerator ops).
    fn hid_code(&mut self, slot: u32) -> u32 {
        slot | (self.hops_to_fn_scope() << 24)
    }

    /// Opens a `using` scope (DisposeNew + handler); returns (slot, handler op, async?) for `end_dispose_scope`.
    /// An async scope (it has `await using`) disposes its resources with awaits (DisposeResources, async hint).
    fn begin_dispose_scope(&mut self, is_async: bool) -> (u32, usize, bool) {
        let ds = self.hidden();
        let code = self.hid_code(ds);
        self.emit(Op::DisposeNew { slot: code });
        let h = self.emit(Op::PushHandler(0));
        let depth = self.f().scopes.len();
        self.f().ctrl.push(Ctrl::Dispose { slot: ds, depth, is_async });
        (ds, h, is_async)
    }

    /// Closes a `using` scope: DisposeResources on the normal path and on the exception path.
    fn end_dispose_scope(&mut self, (ds, h, is_async): (u32, usize, bool)) {
        self.f().ctrl.pop();
        self.emit(Op::PopHandler);
        let code = self.hid_code(ds);
        if is_async {
            let j = self.emit(Op::Jump(0));
            let c = self.here();
            self.patch(h, c);
            self.emit(Op::DisposeAsyncError { slot: code });
            let l = self.here();
            self.patch(j, l);
            self.async_dispose_loop(code);
            return;
        }
        self.emit(Op::Dispose { slot: code });
        let j = self.emit(Op::Jump(0));
        let c = self.here();
        self.patch(h, c);
        self.emit(Op::DisposeThrow { slot: code });
        let e = self.here();
        self.patch(j, e);
    }

    /// The asynchronous DisposeResources loop: one resource per turn, its result awaited; rejections are
    /// collected into the scope's completion, thrown at the end.
    fn async_dispose_loop(&mut self, code: u32) {
        let top = self.here();
        let step = self.emit(Op::DisposeAsyncStep { slot: code, end: 0 });
        let h = self.emit(Op::PushHandler(0));
        self.emit(Op::Await);
        self.emit(Op::GenResume { ret: 0 });
        self.emit(Op::PopHandler);
        self.emit(Op::Pop);
        self.emit(Op::Jump(top));
        let c = self.here();
        self.patch(h, c);
        self.emit(Op::DisposeAsyncError { slot: code });
        self.emit(Op::Jump(top));
        let end = self.here();
        self.patch(step, end);
        self.emit(Op::DisposeAsyncEnd { slot: code });
    }

    /// The hidden slot of the innermost `using` scope, encoded for the current scope.
    fn dispose_code(&mut self) -> Option<u32> {
        let slot = self.f().ctrl.iter().rev().find_map(|c| match c {
            Ctrl::Dispose { slot, .. } => Some(*slot),
            _ => None,
        })?;
        Some(self.hid_code(slot))
    }

    /// IsInTailPosition for a `return` here: strict function code, not a generator / async body, and nothing
    /// (finally, catch, iterator, disposal) to run after the call.
    fn tail_ok(&mut self) -> bool {
        let f = self.f();
        f.strict && !f.global && !f.is_eval && !f.is_generator && !f.is_async && !self.has_cleanup()
    }

    /// Compiles `return e` with the calls in tail position as tail calls (PrepareForTailCall).
    fn tail_return(&mut self, e: &Expr) -> CR<()> {
        match e {
            Expr::Paren(i) => return self.tail_return(i),
            Expr::Cond(t, a, b) => {
                self.expr(t)?;
                let j = self.emit(Op::JumpIfFalse(0));
                self.tail_return(a)?;
                let h = self.here();
                self.patch(j, h);
                return self.tail_return(b);
            }
            Expr::Binary(op @ (BinOp::And | BinOp::Or | BinOp::Nullish), a, b) => {
                self.expr(a)?;
                let j = match op {
                    BinOp::And => self.emit(Op::JumpIfFalseKeep(0)),
                    BinOp::Or => self.emit(Op::JumpIfTrueKeep(0)),
                    _ => self.emit(Op::JumpIfNotNullishKeep(0)),
                };
                self.tail_return(b)?;
                let h = self.here();
                self.patch(j, h);
                self.emit(Op::Return);
                return Ok(());
            }
            Expr::Seq(list) if !list.is_empty() => {
                let n = list.len();
                for x in &list[..n - 1] {
                    self.expr(x)?;
                    self.emit(Op::Pop);
                }
                return self.tail_return(&list[n - 1]);
            }
            _ => {}
        }
        self.expr(e)?;
        let is_call = match e {
            Expr::Call { callee, optional: false, .. } => !matches!(&**callee, Expr::Ident(n) if n == "eval"),
            Expr::Tagged(..) => true,
            _ => false,
        };
        if is_call || matches!(e, Expr::Call { optional: false, .. }) {
            if let Some(last) = self.f().ops.last_mut() {
                match last {
                    Op::Call(n) if is_call => *last = Op::TailCall(*n),
                    Op::CallEval { flags, .. } => *flags |= crate::vm::TAIL_EVAL,
                    _ => {}
                }
            }
        }
        self.emit(Op::Return);
        Ok(())
    }

    fn has_cleanup(&mut self) -> bool {
        self.f().ctrl.iter().any(|c| matches!(c, Ctrl::Finally { .. } | Ctrl::Dispose { .. } | Ctrl::Handler | Ctrl::Loop { iter: Some(_), .. } | Ctrl::IterClose { .. }))
    }

    /// Before `return`: runs finally blocks and closes iterators of every enclosing statement.
    fn cleanup_all(&mut self) -> CR<()> {
        let ctrl = self.f().ctrl.clone();
        let mut i = ctrl.len();
        while i > 0 {
            i -= 1;
            self.cleanup_one(&ctrl, i)?;
        }
        Ok(())
    }

    fn cleanup_one(&mut self, ctrl: &[Ctrl], i: usize) -> CR<()> {
        match &ctrl[i] {
            Ctrl::Finally { body, depth } => {
                self.emit(Op::PopHandler);
                // Compile the finally body as it is outside this try: control stack and scopes cut back.
                let saved_ctrl = core::mem::replace(&mut self.f().ctrl, ctrl[..i].to_vec());
                let cut = (*depth).min(self.f().scopes.len());
                let saved_scopes = self.f().scopes.split_off(cut);
                let r: CR<()> = (|| {
                    for s in body.iter() {
                        self.stmt(s, None)?;
                    }
                    Ok(())
                })();
                self.f().scopes.extend(saved_scopes);
                // Jumps out of the finally body were recorded on the copied entries: carry them back.
                let copy = core::mem::replace(&mut self.f().ctrl, saved_ctrl);
                for (j, c) in copy.into_iter().enumerate() {
                    match (self.f().ctrl.get_mut(j), c) {
                        (Some(Ctrl::Loop { breaks, continues, .. }), Ctrl::Loop { breaks: b2, continues: c2, .. }) => {
                            *breaks = b2;
                            *continues = c2;
                        }
                        (Some(Ctrl::Switch { breaks, .. }), Ctrl::Switch { breaks: b2, .. }) => *breaks = b2,
                        (Some(Ctrl::Block { breaks, .. }), Ctrl::Block { breaks: b2, .. }) => *breaks = b2,
                        _ => {}
                    }
                }
                r?;
            }
            Ctrl::Handler => {
                self.emit(Op::PopHandler);
            }
            Ctrl::Dispose { slot, depth, is_async } => {
                let hops = self.hops_at(*depth);
                self.emit(Op::PopHandler);
                if *is_async {
                    self.async_dispose_loop(*slot | (hops << 24));
                } else {
                    self.emit(Op::Dispose { slot: *slot | (hops << 24) });
                }
            }
            Ctrl::Loop { iter: Some(it), depth, .. } | Ctrl::IterClose { it, depth } => {
                let hops = self.hops_at(*depth);
                self.emit(Op::PopHandler);
                self.iter_close(*it, hops);
            }
            Ctrl::Env => {
                self.emit(Op::PopEnv);
            }
            _ => {}
        }
        Ok(())
    }

    /// IteratorClose / AsyncIteratorClose (normal completion) of the loop iterator in hidden slot `it`.
    fn iter_close(&mut self, it: u32, hops: u32) {
        let code = it | (hops << 24);
        if self.f().async_iters.contains(&it) {
            let j = self.emit(Op::AsyncIterReturn { it: code, skip: 0 });
            self.emit(Op::Await);
            self.emit(Op::GenResume { ret: 0 });
            self.emit(Op::AsyncIterCheckObj);
            let h = self.here();
            self.patch(j, h);
        } else {
            self.emit(Op::IterClose { it: code });
        }
    }

    fn jump_out(&mut self, label: Option<&str>, is_continue: bool) -> CR<()> {
        let ctrl = self.f().ctrl.clone();
        let mut target = None;
        for i in (0..ctrl.len()).rev() {
            let ok = match &ctrl[i] {
                Ctrl::Loop { labels, .. } => label.is_none() || labels.iter().any(|l| Some(l.as_str()) == label),
                Ctrl::Switch { labels, .. } => !is_continue && (label.is_none() || labels.iter().any(|l| Some(l.as_str()) == label)),
                Ctrl::Block { labels, .. } => !is_continue && label.is_some() && labels.iter().any(|l| Some(l.as_str()) == label),
                _ => false,
            };
            if ok {
                target = Some(i);
                break;
            }
        }
        let Some(t) = target else { return unsupported("jump target") };
        let mut i = ctrl.len();
        while i > t + 1 {
            i -= 1;
            self.cleanup_one(&ctrl, i)?;
        }
        if !is_continue {
            // Leaving the target loop itself: close its iterator.
            if let Ctrl::Loop { iter: Some(it), depth, .. } = &ctrl[t] {
                let hops = self.hops_at(*depth);
                self.emit(Op::PopHandler);
                self.iter_close(*it, hops);
            }
        }
        let j = self.emit(Op::Jump(0));
        match self.f().ctrl.get_mut(t) {
            Some(Ctrl::Loop { breaks, continues, .. }) => {
                if is_continue {
                    continues.push(j)
                } else {
                    breaks.push(j)
                }
            }
            Some(Ctrl::Switch { breaks, .. }) | Some(Ctrl::Block { breaks, .. }) => breaks.push(j),
            _ => {}
        }
        Ok(())
    }

    fn for_stmt(&mut self, init: &Option<ForInit>, test: &Option<Expr>, update: &Option<Expr>, body: &Stmt, result: Option<u32>) -> CR<()> {
        let labels = core::mem::take(&mut self.f().pending_labels);
        let mut lexical = false;
        let mut using = None;
        if let Some(ForInit::Var(k, decls)) = init {
            if *k != VarKind::Var {
                lexical = true;
                self.push_scope(true, false);
                let idx = self.cur_info();
                self.emit(Op::PushEnv(idx));
                self.f().ctrl.push(Ctrl::Env);
                let mut names = Vec::new();
                for d in decls {
                    crate::parser::bound_names(&d.target, &mut names);
                }
                let kind = if *k == VarKind::Let { BKind::Let } else { BKind::Const };
                for n in &names {
                    let slot = self.bind(n, kind);
                    self.emit(Op::Empty);
                    self.emit(Op::InitLocal { hops: 0, slot });
                }
            }
            if matches!(*k, VarKind::Using | VarKind::AwaitUsing) {
                using = Some(self.begin_dispose_scope(*k == VarKind::AwaitUsing));
            }
            self.stmt(&Stmt::Var(*k, decls.clone()), None)?;
        } else if let Some(ForInit::Expr(e)) = init {
            self.expr(e)?;
            self.emit(Op::Pop);
        }
        if lexical {
            self.emit(Op::CopyEnv);
        }
        let top = self.here();
        let mut exit = None;
        if let Some(t) = test {
            self.expr(t)?;
            exit = Some(self.emit(Op::JumpIfFalse(0)));
        }
        self.loop_body(body, labels, None, result)?;
        let (breaks, continues) = self.pop_loop();
        let cont = self.here();
        for c in continues {
            self.patch(c, cont);
        }
        if lexical {
            self.emit(Op::CopyEnv);
        }
        if let Some(u) = update {
            match strip_paren(u) {
                Expr::Update { inc, target, .. } => self.update(*inc, true, target)?,
                _ => self.expr(u)?,
            }
            self.emit(Op::Pop);
        }
        self.emit(Op::Jump(top));
        let end = self.here();
        if let Some(x) = exit {
            self.patch(x, end);
        }
        for b in breaks {
            self.patch(b, end);
        }
        if let Some(d) = using {
            self.end_dispose_scope(d);
        }
        if lexical {
            self.f().ctrl.pop();
            self.pop_scope();
            self.end_env();
        }
        Ok(())
    }

    /// Assigns the value on the stack to a for-in / for-of head (pops it). Returns whether it pushed an
    /// iteration scope (closed by the caller).
    fn for_head_assign(&mut self, head: &ForHead) -> CR<bool> {
        match head {
            ForHead::Var(VarKind::Var, p) | ForHead::Target(p) => {
                self.assign_pattern(p, false)?;
                Ok(false)
            }
            ForHead::Var(k, p) => {
                self.push_scope(true, false);
                let idx = self.cur_info();
                // The value is under the new environment: PushEnv does not touch the stack.
                self.emit(Op::PushEnv(idx));
                self.f().ctrl.push(Ctrl::Env);
                let mut names = Vec::new();
                crate::parser::bound_names(p, &mut names);
                let kind = if *k == VarKind::Let { BKind::Let } else { BKind::Const };
                for n in &names {
                    let slot = self.bind(n, kind);
                    self.emit(Op::Empty);
                    self.emit(Op::InitLocal { hops: 0, slot });
                }
                if matches!(*k, VarKind::Using | VarKind::AwaitUsing) {
                    let d = self.begin_dispose_scope(*k == VarKind::AwaitUsing);
                    let code = self.hid_code(d.0);
                    self.emit(Op::DisposeAdd { slot: code, is_async: *k == VarKind::AwaitUsing });
                    self.f().for_dispose = Some(d);
                }
                self.bind_pattern(p, true)?;
                Ok(true)
            }
        }
    }

    /// TDZ scope for the right side of `for (let x of <expr>)`.
    fn for_rhs(&mut self, head: &ForHead, right: &Expr) -> CR<()> {
        if let ForHead::Var(k, p) = head {
            if *k != VarKind::Var {
                self.push_scope(true, false);
                let idx = self.cur_info();
                self.emit(Op::PushEnv(idx));
                let mut names = Vec::new();
                crate::parser::bound_names(p, &mut names);
                for n in &names {
                    let slot = self.bind(n, BKind::Let);
                    self.emit(Op::Empty);
                    self.emit(Op::InitLocal { hops: 0, slot });
                }
                self.f().ctrl.push(Ctrl::Env);
                let r = self.expr(right);
                self.f().ctrl.pop();
                self.pop_scope();
                self.end_env();
                return r;
            }
        }
        self.expr(right)
    }

    fn for_in(&mut self, head: &ForHead, right: &Expr, body: &Stmt, result: Option<u32>) -> CR<()> {
        let labels = core::mem::take(&mut self.f().pending_labels);
        self.for_rhs(head, right)?;
        self.emit(Op::ForInStart);
        let en = self.hidden();
        self.set_hidden(en);
        let top = self.here();
        let code = self.hid_code(en);
        let step = self.emit(Op::ForInNext { slot: code, exit: 0 });
        let depth = self.f().scopes.len();
        self.f().ctrl.push(Ctrl::Loop { labels, breaks: Vec::new(), continues: Vec::new(), iter: None, depth });
        let scoped = self.for_head_assign(head)?;
        let r = self.stmt(body, result);
        if scoped {
            self.f().ctrl.pop();
            self.pop_scope();
            self.end_env();
        }
        r?;
        let (breaks, continues) = self.pop_loop();
        let cont = self.here();
        self.emit(Op::Jump(top));
        let end = self.here();
        for c in continues {
            self.patch(c, cont);
        }
        self.patch(step, end);
        for b in breaks {
            self.patch(b, end);
        }
        Ok(())
    }

    fn for_of(&mut self, head: &ForHead, right: &Expr, body: &Stmt, result: Option<u32>) -> CR<()> {
        let labels = core::mem::take(&mut self.f().pending_labels);
        self.for_rhs(head, right)?;
        self.emit(Op::GetIterator);
        // Iterator record in hidden slots: it (iterator), it+1 (next method), it+2 (done flag).
        let it = self.hidden();
        self.hidden();
        self.hidden();
        let hops = self.hops_to_fn_scope();
        self.emit(Op::InitLocal { hops, slot: it + 1 });
        self.emit(Op::InitLocal { hops, slot: it });
        let top = self.here();
        let code = self.hid_code(it);
        let step = self.emit(Op::IterStep { it: code, exit: 0 });
        // A throw in the head assignment or the body closes the iterator.
        let h = self.emit(Op::PushHandler(0));
        let depth = self.f().scopes.len();
        self.f().ctrl.push(Ctrl::Loop { labels, breaks: Vec::new(), continues: Vec::new(), iter: Some(it), depth });
        let scoped = self.for_head_assign(head)?;
        let using = self.f().for_dispose.take();
        let r = self.stmt(body, result);
        if let (Some(d), true) = (using, r.is_ok()) {
            self.end_dispose_scope(d);
        }
        if scoped {
            self.f().ctrl.pop();
            self.pop_scope();
            self.end_env();
        }
        r?;
        let (breaks, continues) = self.pop_loop();
        let cont = self.here();
        self.emit(Op::PopHandler);
        self.emit(Op::Jump(top));
        let catch = self.here();
        self.patch(h, catch);
        let code = self.hid_code(it);
        self.emit(Op::IterCloseThrow { it: code });
        let end = self.here();
        self.patch(step, end);
        for c in continues {
            self.patch(c, cont);
        }
        for b in breaks {
            self.patch(b, end);
        }
        Ok(())
    }

    fn for_await(&mut self, head: &ForHead, right: &Expr, body: &Stmt, result: Option<u32>) -> CR<()> {
        let labels = core::mem::take(&mut self.f().pending_labels);
        self.for_rhs(head, right)?;
        self.emit(Op::GetAsyncIterator);
        // Hidden slots: it (iterator), it+1 (next), it+2 (done flag), it+3 (exception while closing).
        let it = self.hidden();
        self.hidden();
        self.hidden();
        self.hidden();
        self.f().async_iters.push(it);
        let hops = self.hops_to_fn_scope();
        self.emit(Op::InitLocal { hops, slot: it + 1 });
        self.emit(Op::InitLocal { hops, slot: it });
        let top = self.here();
        let code = self.hid_code(it);
        self.emit(Op::AsyncIterNext { it: code });
        self.emit(Op::Await);
        self.emit(Op::GenResume { ret: 0 });
        let step = self.emit(Op::AsyncIterResult { it: code, exit: 0 });
        let h = self.emit(Op::PushHandler(0));
        let depth = self.f().scopes.len();
        self.f().ctrl.push(Ctrl::Loop { labels, breaks: Vec::new(), continues: Vec::new(), iter: Some(it), depth });
        let scoped = self.for_head_assign(head)?;
        let using = self.f().for_dispose.take();
        let r = self.stmt(body, result);
        if let (Some(d), true) = (using, r.is_ok()) {
            self.end_dispose_scope(d);
        }
        if scoped {
            self.f().ctrl.pop();
            self.pop_scope();
            self.end_env();
        }
        r?;
        let (breaks, continues) = self.pop_loop();
        let cont = self.here();
        self.emit(Op::PopHandler);
        self.emit(Op::Jump(top));
        // A throw in the body: AsyncIteratorClose with the throw completion, then rethrow.
        let catch = self.here();
        self.patch(h, catch);
        let code = self.hid_code(it);
        let hops = self.hops_to_fn_scope();
        self.emit(Op::InitLocal { hops, slot: it + 3 });
        let j = self.emit(Op::AsyncIterReturnThrow { it: code, skip: 0 });
        let h2 = self.emit(Op::PushHandler(0));
        self.emit(Op::Await);
        self.emit(Op::GenResume { ret: 0 });
        self.emit(Op::PopHandler);
        self.emit(Op::Pop);
        let j2 = self.emit(Op::Jump(0));
        let c2 = self.here();
        self.patch(h2, c2);
        self.emit(Op::Pop);
        let skip = self.here();
        self.patch(j, skip);
        self.patch(j2, skip);
        self.emit(Op::GetLocalRaw { hops, slot: it + 3 });
        self.emit(Op::Throw);
        let end = self.here();
        self.patch(step, end);
        for c in continues {
            self.patch(c, cont);
        }
        for b in breaks {
            self.patch(b, end);
        }
        Ok(())
    }

    fn switch(&mut self, disc: &Expr, cases: &[Case], result: Option<u32>) -> CR<()> {
        let labels = core::mem::take(&mut self.f().pending_labels);
        self.expr(disc)?;
        let d = self.hidden();
        self.set_hidden(d);
        let all: Vec<Stmt> = cases.iter().flat_map(|c| c.body.iter().cloned()).collect();
        let lex = lexical_decls(&all, false);
        let needs_env = !lex.is_empty();
        if needs_env {
            self.push_scope(true, false);
            let idx = self.cur_info();
            self.emit(Op::PushEnv(idx));
            self.f().ctrl.push(Ctrl::Env);
            for (n, k, _) in &lex {
                let slot = self.bind(n, *k);
                if *k != BKind::Fn {
                    self.emit(Op::Empty);
                    self.emit(Op::InitLocal { hops: 0, slot });
                }
            }
            for (n, k, f) in &lex {
                if let (BKind::Fn, Some(f)) = (k, f) {
                    let idx = self.function_template(f)?;
                    self.emit(Op::Closure(idx));
                    self.init_var(n);
                }
            }
        }
        self.f().ctrl.push(Ctrl::Switch { labels, breaks: Vec::new() });
        let mut jumps = Vec::new();
        let mut default = None;
        for (i, c) in cases.iter().enumerate() {
            match &c.test {
                Some(t) => {
                    self.get_hidden(d);
                    self.expr(t)?;
                    self.emit(Op::Bin(BinOp::StrictEq));
                    jumps.push((i, self.emit(Op::JumpIfTrue(0))));
                }
                None => default = Some(i),
            }
        }
        let to_default = self.emit(Op::Jump(0));
        let mut starts = Vec::new();
        for c in cases {
            starts.push(self.here());
            let strict = self.f().strict;
            for s in &c.body {
                self.stmt(s, result)?;
                // Annex B.3.3: function declarations directly in a case clause, as in a block.
                if !strict {
                    if let Stmt::Function(f) = s {
                        if let (Some(n), false, false) = (&f.name, f.is_async, f.is_generator) {
                            self.annex_b_copy(n);
                        }
                    }
                }
            }
        }
        let end = self.here();
        for (i, j) in jumps {
            self.patch(j, starts[i]);
        }
        self.patch(to_default, default.map(|i| starts[i]).unwrap_or(end));
        if let Some(Ctrl::Switch { breaks, .. }) = self.f().ctrl.pop() {
            for b in breaks {
                self.patch(b, end);
            }
        }
        if needs_env {
            self.f().ctrl.pop();
            self.pop_scope();
            self.end_env();
        }
        Ok(())
    }

    /// A finally block: its completion value counts only if it ends abruptly (`break` / `continue`), as
    /// UpdateEmpty(F, undefined); otherwise the value from before it is kept.
    fn finally_body(&mut self, fb: &[Stmt], result: Option<u32>) -> CR<()> {
        let Some(r) = result else {
            for s in fb {
                self.stmt(s, None)?;
            }
            return Ok(());
        };
        let saved = self.hidden();
        self.get_hidden(r);
        self.set_hidden(saved);
        self.emit(Op::Undef);
        self.set_hidden(r);
        for s in fb {
            self.stmt(s, Some(r))?;
        }
        self.get_hidden(saved);
        self.set_hidden(r);
        Ok(())
    }

    fn try_stmt(&mut self, block: &[Stmt], param: &Option<Pattern>, handler: &Option<Vec<Stmt>>, finalizer: &Option<Vec<Stmt>>, result: Option<u32>) -> CR<()> {
        let fin_body = finalizer.as_ref().map(|f| Rc::new(f.clone()));
        let mut fin_handler = None;
        if let Some(fb) = &fin_body {
            fin_handler = Some(self.emit(Op::PushHandler(0)));
            let depth = self.f().scopes.len();
            self.f().ctrl.push(Ctrl::Finally { body: fb.clone(), depth });
        }
        if let Some(h) = handler {
            let ph = self.emit(Op::PushHandler(0));
            self.f().ctrl.push(Ctrl::Handler);
            self.block(block, result, Vec::new())?;
            self.f().ctrl.pop();
            self.emit(Op::PopHandler);
            let skip = self.emit(Op::Jump(0));
            let catch = self.here();
            self.patch(ph, catch);
            // The exception is on the stack.
            match param {
                Some(p) => {
                    self.push_scope(true, false);
                    let idx = self.cur_info();
                    self.emit(Op::PushEnv(idx));
                    self.f().ctrl.push(Ctrl::Env);
                    let mut names = Vec::new();
                    crate::parser::bound_names(p, &mut names);
                    let simple = matches!(p, Pattern::Ident(_));
                    for n in &names {
                        self.bind(n, if simple { BKind::CatchParam } else { BKind::Let });
                    }
                    self.bind_pattern(p, true)?;
                    self.block(h, result, Vec::new())?;
                    self.f().ctrl.pop();
                    self.pop_scope();
                    self.end_env();
                }
                None => {
                    self.emit(Op::Pop);
                    self.block(h, result, Vec::new())?;
                }
            }
            let end = self.here();
            self.patch(skip, end);
        } else {
            self.block(block, result, Vec::new())?;
        }
        if let (Some(fb), Some(fh)) = (fin_body, fin_handler) {
            self.f().ctrl.pop();
            self.emit(Op::PopHandler);
            self.finally_body(&fb, result)?;
            let skip = self.emit(Op::Jump(0));
            let catch = self.here();
            self.patch(fh, catch);
            let t = self.hidden();
            self.set_hidden(t);
            self.finally_body(&fb, result)?;
            self.get_hidden(t);
            self.emit(Op::Throw);
            let end = self.here();
            self.patch(skip, end);
        }
        Ok(())
    }

    // ------------------------------------------------------------------ patterns

    /// Binds a declaration pattern to the value on the stack (pops). `init` = initialize (let / const / params).
    fn bind_pattern(&mut self, p: &Pattern, init: bool) -> CR<()> {
        match p {
            Pattern::Ident(n) => {
                if init {
                    self.init_var(n);
                } else {
                    self.set_var(n);
                    self.emit(Op::Pop);
                }
                Ok(())
            }
            _ => self.destructure(p, init, true),
        }
    }

    /// Assigns the value on the stack to an assignment pattern (pops).
    fn assign_pattern(&mut self, p: &Pattern, _keep: bool) -> CR<()> {
        match p {
            Pattern::Ident(n) => {
                self.set_var(n);
                self.emit(Op::Pop);
                Ok(())
            }
            Pattern::Expr(e) => self.assign_to_expr(e),
            _ => self.destructure(p, false, false),
        }
    }

    /// Assigns the value on the stack to a member expression target (pops).
    fn assign_to_expr(&mut self, e: &Expr) -> CR<()> {
        let strict = self.f().strict;
        match e {
            Expr::Member { obj, prop, .. } => {
                self.expr(obj)?;
                match prop {
                    MemberProp::Name(n) => {
                        self.emit(Op::Swap);
                        let k = self.name(n);
                        self.emit(Op::SetProp { name: k, strict });
                    }
                    MemberProp::Computed(k) => {
                        self.expr(k)?;
                        // value obj key -> obj key value
                        self.emit(Op::Rot3);
                        self.emit(Op::Rot3);
                        self.emit(Op::SetElem { strict });
                    }
                    MemberProp::Private(p) => {
                        let (hops, slot) = self.private_ref(p)?;
                        self.emit(Op::Swap);
                        self.emit(Op::SetPrivate { hops, slot });
                    }
                }
                self.emit(Op::Pop);
                Ok(())
            }
            Expr::Paren(inner) => self.assign_to_expr(inner),
            Expr::Ident(n) => {
                self.set_var(n);
                self.emit(Op::Pop);
                Ok(())
            }
            Expr::Call { .. } => {
                self.expr(e)?;
                self.emit(Op::Pop);
                let k = self.konst(Value::str("Invalid assignment target"));
                self.emit(Op::ThrowRef(k));
                Ok(())
            }
            _ => unsupported("assignment target"),
        }
    }

    fn pattern_target(&mut self, t: &Pattern, init: bool, binding: bool) -> CR<()> {
        if binding { self.bind_pattern(t, init) } else { self.assign_pattern(t, false) }
    }

    /// Evaluates a member-expression assignment target before its value (pushes obj [key]); returns the kind
    /// for `finish_target`: 0 = not a member (assigned by `pattern_target`), 1 = named, 2 = computed, 3 = private,
    /// 4 = a name resolved at run time.
    fn prep_target(&mut self, t: &Pattern, init: bool, binding: bool) -> CR<u8> {
        // A name found only at run time is resolved before the value is read (it may be a `with` object).
        if let (false, Some(n)) = (init, target_name(t)) {
            if self.resolve(n).is_none() {
                let k = self.name(n);
                self.emit_resolve(k);
                return Ok(4);
            }
        }
        if binding {
            return Ok(0);
        }
        let Pattern::Expr(e) = t else { return Ok(0) };
        match strip_paren(e) {
            Expr::Member { obj, prop: MemberProp::Name(_), .. } => {
                self.expr(obj)?;
                Ok(1)
            }
            Expr::Member { obj, prop: MemberProp::Computed(k), .. } => {
                self.expr(obj)?;
                self.expr(k)?;
                Ok(2)
            }
            Expr::Member { obj, prop: MemberProp::Private(_), .. } => {
                self.expr(obj)?;
                Ok(3)
            }
            _ => Ok(0),
        }
    }

    /// Stores the value on the stack into a target prepared by `prep_target` (pops everything).
    fn finish_target(&mut self, t: &Pattern, kind: u8, init: bool, binding: bool) -> CR<()> {
        let strict = self.f().strict;
        match (kind, t) {
            (1, Pattern::Expr(e)) => {
                if let Expr::Member { prop: MemberProp::Name(n), .. } = strip_paren(e) {
                    let k = self.name(n);
                    self.emit(Op::SetProp { name: k, strict });
                    self.emit(Op::Pop);
                }
                Ok(())
            }
            (2, _) => {
                self.emit(Op::SetElem { strict });
                self.emit(Op::Pop);
                Ok(())
            }
            (3, Pattern::Expr(e)) => {
                if let Expr::Member { prop: MemberProp::Private(p), .. } = strip_paren(e) {
                    let (hops, slot) = self.private_ref(p)?;
                    self.emit(Op::SetPrivate { hops, slot });
                    self.emit(Op::Pop);
                }
                Ok(())
            }
            (4, _) => {
                let k = self.name(target_name(t).unwrap_or(""));
                self.emit(Op::SetNameRef { name: k, strict });
                self.emit(Op::Pop);
                Ok(())
            }
            _ => self.pattern_target(t, init, binding),
        }
    }

    fn destructure(&mut self, p: &Pattern, init: bool, binding: bool) -> CR<()> {
        match p {
            Pattern::Object { props, rest } => {
                self.emit(Op::RequireObjectCoercible);
                let src = self.hidden();
                self.set_hidden(src);
                let mut keys_slot = None;
                if rest.is_some() {
                    let ks = self.hidden();
                    self.emit(Op::NewArray);
                    self.set_hidden(ks);
                    keys_slot = Some(ks);
                }
                let kslot = self.hidden();
                for (key, target, def) in props {
                    // A written name and no rest: read as `src.name` (the name has nothing to evaluate; part 308).
                    if let (PropKey::Ident(n), None) = (key, keys_slot) {
                        let k = self.name(n);
                        let kind = self.prep_target(target, init, binding)?;
                        self.get_hidden(src);
                        self.emit(Op::GetProp(k));
                        if let Some(d) = def {
                            self.default_value(d, pattern_name(target))?;
                        }
                        self.finish_target(target, kind, init, binding)?;
                        continue;
                    }
                    // The source key first, then the target reference, then the value.
                    match key {
                        PropKey::Computed(k) => {
                            self.expr(k)?;
                            self.emit(Op::ToPropertyKey);
                        }
                        other => {
                            let kn = self.key_name(other);
                            let c = self.konst(Value::Str(kn));
                            self.emit(Op::Const(c));
                        }
                    }
                    if let Some(ks) = keys_slot {
                        self.emit(Op::Dup);
                        self.get_hidden(ks);
                        self.emit(Op::Swap);
                        self.emit(Op::ArrayPush);
                        self.emit(Op::Pop);
                    }
                    self.set_hidden(kslot);
                    let kind = self.prep_target(target, init, binding)?;
                    self.get_hidden(src);
                    self.get_hidden(kslot);
                    self.emit(Op::GetElem);
                    if let Some(d) = def {
                        self.default_value(d, pattern_name(target))?;
                    }
                    self.finish_target(target, kind, init, binding)?;
                }
                if let (Some(r), Some(ks)) = (rest, keys_slot) {
                    let kind = self.prep_target(r, init, binding)?;
                    self.emit(Op::NewObject(0));
                    self.get_hidden(src);
                    self.get_hidden(ks);
                    self.emit(Op::CopyDataPropsExcept);
                    self.finish_target(r, kind, init, binding)?;
                }
                Ok(())
            }
            Pattern::Array { elems, rest } => {
                self.emit(Op::GetIterator);
                let it = self.hidden();
                self.hidden();
                self.hidden();
                let hops = self.hops_to_fn_scope();
                self.emit(Op::InitLocal { hops, slot: it + 1 });
                self.emit(Op::InitLocal { hops, slot: it });
                self.emit(Op::False);
                self.emit(Op::InitLocal { hops, slot: it + 2 });
                let code = self.hid_code(it);
                let h = self.emit(Op::PushHandler(0));
                let depth = self.f().scopes.len();
                self.f().ctrl.push(Ctrl::IterClose { it, depth });
                let r = (|| -> CR<()> {
                for el in elems {
                    match el {
                        None => {
                            self.emit(Op::IterNextOrUndef { it: code });
                            self.emit(Op::Pop);
                        }
                        Some((t, d)) => {
                            let kind = self.prep_target(t, init, binding)?;
                            self.emit(Op::IterNextOrUndef { it: code });
                            if let Some(d) = d {
                                self.default_value(d, pattern_name(t))?;
                            }
                            self.finish_target(t, kind, init, binding)?;
                        }
                    }
                }
                if let Some(r) = rest {
                    let kind = self.prep_target(r, init, binding)?;
                    self.emit(Op::IterRest { it: code });
                    self.finish_target(r, kind, init, binding)?;
                }
                Ok(())
                })();
                self.f().ctrl.pop();
                r?;
                self.emit(Op::PopHandler);
                self.emit(Op::IterClose { it: code });
                let skip = self.emit(Op::Jump(0));
                let catch = self.here();
                self.patch(h, catch);
                self.emit(Op::IterCloseThrow { it: code });
                let end = self.here();
                self.patch(skip, end);
                Ok(())
            }
            Pattern::Ident(_) | Pattern::Expr(_) => self.pattern_target(p, init, binding),
        }
    }

    /// value -> (value === undefined ? default : value)
    fn default_value(&mut self, d: &Expr, name: Option<&str>) -> CR<()> {
        self.emit(Op::Dup);
        self.emit(Op::Undef);
        self.emit(Op::Bin(BinOp::StrictEq));
        let j = self.emit(Op::JumpIfFalse(0));
        self.emit(Op::Pop);
        self.expr_named(d, name)?;
        let h = self.here();
        self.patch(j, h);
        Ok(())
    }

    // ------------------------------------------------------------------ expressions

    /// Compiles an expression; anonymous functions / classes get `name` (NamedEvaluation).
    fn expr_named(&mut self, e: &Expr, name: Option<&str>) -> CR<()> {
        let name = if name == Some("*default*") { Some("default") } else { name };
        match (e, name) {
            (Expr::Function(f), Some(n)) if f.name.is_none() => {
                let t = self.compile_function(f, Some(n))?;
                let fs = self.f();
                fs.funcs.push(t);
                let idx = (fs.funcs.len() - 1) as u32;
                self.emit(Op::Closure(idx));
                Ok(())
            }
            (Expr::Class(c), Some(n)) if c.name.is_none() => self.class(c, Some(n)),
            (Expr::Paren(inner), Some(_)) => self.expr_named(inner, name),
            _ => self.expr(e),
        }
    }

    pub(crate) fn expr(&mut self, e: &Expr) -> CR<()> {
        match e {
            Expr::Num(n) => {
                self.emit(Op::Num(*n));
            }
            Expr::Str(s) => {
                let k = self.konst(Value::Str(JsStr::from_slice(s)));
                self.emit(Op::Const(k));
            }
            Expr::BigInt(s) => {
                let b = crate::bigint::BigInt::from_decimal(s).unwrap_or_else(crate::bigint::BigInt::zero);
                let k = self.konst(Value::BigInt(Rc::new(b)));
                self.emit(Op::Const(k));
            }
            Expr::Bool(b) => {
                self.emit(if *b { Op::True } else { Op::False });
            }
            Expr::Null => {
                self.emit(Op::Null);
            }
            Expr::Template(t) => {
                if t.exprs.is_empty() {
                    let s = t.cooked.first().cloned().flatten().unwrap_or_default();
                    let k = self.konst(Value::Str(JsStr::from_units(s)));
                    self.emit(Op::Const(k));
                } else {
                    let s = t.cooked.first().cloned().flatten().unwrap_or_default();
                    let k = self.konst(Value::Str(JsStr::from_units(s)));
                    self.emit(Op::Const(k));
                    for (i, x) in t.exprs.iter().enumerate() {
                        self.expr(x)?;
                        self.emit(Op::ToStr);
                        self.emit(Op::Bin(BinOp::Add));
                        let s = t.cooked.get(i + 1).cloned().flatten().unwrap_or_default();
                        if !s.is_empty() {
                            let k = self.konst(Value::Str(JsStr::from_units(s)));
                            self.emit(Op::Const(k));
                            self.emit(Op::Bin(BinOp::Add));
                        }
                    }
                }
            }
            Expr::Tagged(tag, lit) => {
                // this value for member tags
                self.callee_with_this(tag)?;
                let f = self.f();
                f.templates.push(lit.clone());
                let idx = (f.templates.len() - 1) as u32;
                self.emit(Op::TemplateObject(idx));
                for x in &lit.exprs {
                    self.expr(x)?;
                }
                self.emit(Op::Call(1 + lit.exprs.len() as u32));
            }
            Expr::Regex { body, flags } => {
                let kb = self.konst(Value::Str(JsStr::from_slice(body)));
                let kf = self.konst(Value::str(flags));
                self.emit(Op::RegExpLit(kb, kf));
            }
            Expr::Ident(n) => {
                if n == "undefined" && self.resolve(n).is_none() && !self.in_with() {
                    self.get_var(n);
                } else {
                    self.get_var(n);
                }
            }
            Expr::This => self.this()?,
            Expr::SuperMember(p) => {
                self.super_ref(p)?;
                self.emit(Op::SuperGetBase);
            }
            Expr::SuperCall(args) => {
                let hops = match self.fn_hops() {
                    Ok(h) => {
                        self.emit(Op::GetLocalRaw { hops: h, slot: 2 });
                        h
                    }
                    Err(e) if e.0 == "eval" => {
                        self.emit(Op::FnDynamic);
                        u32::MAX
                    }
                    Err(_) => return unsupported("super() outside a constructor"),
                };
                self.emit(Op::GetSuperCtor);
                if args.iter().any(|a| matches!(a, Arg::Spread(_))) {
                    self.spread_array(args)?;
                    self.emit(Op::SuperCallSpread { hops });
                } else {
                    for a in args {
                        if let Arg::Expr(x) = a {
                            self.expr(x)?;
                        }
                    }
                    self.emit(Op::SuperCall { argc: args.len() as u32, hops });
                }
            }
            Expr::NewTarget => match self.fn_hops() {
                Ok(hops) => {
                    self.emit(Op::NewTarget { hops });
                }
                Err(_) => {
                    self.emit(Op::NewTargetDynamic);
                }
            },
            Expr::ImportMeta => match self.fns.iter().rev().find_map(|f| f.module).or_else(|| self.outer.iter().rev().find_map(|f| f.module)) {
                Some(m) => {
                    self.emit(Op::ImportMeta(m));
                }
                None => return unsupported("import.meta outside a module"),
            },
            Expr::ImportCall(spec, opts) => {
                self.expr(spec)?;
                if let Some(o) = opts {
                    self.expr(o)?;
                }
                let referrer = match self.referrer.clone() {
                    Some(r) => self.konst(Value::Str(str16(&r))),
                    None => u32::MAX,
                };
                self.emit(Op::DynImport { referrer, has_opts: opts.is_some(), phase: 0 });
            }
            Expr::ImportPhaseCall(phase, spec) => {
                self.expr(spec)?;
                let referrer = match self.referrer.clone() {
                    Some(r) => self.konst(Value::Str(str16(&r))),
                    None => u32::MAX,
                };
                self.emit(Op::DynImport { referrer, has_opts: false, phase: *phase });
            }
            Expr::Array(items) => {
                self.emit(Op::NewArray);
                for it in items {
                    match it {
                        None => {
                            self.emit(Op::ArrayHole);
                        }
                        Some(Arg::Expr(x)) => {
                            self.expr(x)?;
                            self.emit(Op::ArrayPush);
                        }
                        Some(Arg::Spread(x)) => {
                            self.expr(x)?;
                            self.emit(Op::ArraySpread);
                        }
                    }
                }
            }
            Expr::Object(props) => self.object(props)?,
            Expr::Function(f) => {
                self.next_is_fn_expr = f.name.is_some() && f.kind != FnKind::Arrow;
                let idx = self.function_template(f)?;
                self.emit(Op::Closure(idx));
            }
            Expr::Class(c) => self.class(c, c.name.as_deref())?,
            Expr::Unary(op, x) => self.unary(*op, x)?,
            Expr::Update { inc, prefix, target } => self.update(*inc, *prefix, target)?,
            Expr::Binary(op, a, b) => match op {
                BinOp::And | BinOp::Or | BinOp::Nullish => {
                    self.expr(a)?;
                    let j = match op {
                        BinOp::And => self.emit(Op::JumpIfFalseKeep(0)),
                        BinOp::Or => self.emit(Op::JumpIfTrueKeep(0)),
                        _ => self.emit(Op::JumpIfNotNullishKeep(0)),
                    };
                    self.expr(b)?;
                    let h = self.here();
                    self.patch(j, h);
                }
                _ => {
                    self.expr(a)?;
                    self.expr(b)?;
                    self.emit(Op::Bin(*op));
                }
            },
            Expr::PrivateIn(p, x) => {
                let (hops, slot) = self.private_ref(p)?;
                self.expr(x)?;
                self.emit(Op::HasPrivate { hops, slot });
            }
            Expr::Assign { op, target, value } => self.assign(*op, target, value)?,
            Expr::Cond(t, a, b) => {
                self.expr(t)?;
                let j = self.emit(Op::JumpIfFalse(0));
                self.expr(a)?;
                let j2 = self.emit(Op::Jump(0));
                let h = self.here();
                self.patch(j, h);
                self.expr(b)?;
                let h = self.here();
                self.patch(j2, h);
            }
            Expr::Call { callee, args, optional, pos } => {
                self.mark(*pos);
                if let Expr::Ident(n) = &**callee {
                    if n == "eval" && !optional && !args.iter().any(|a| matches!(a, Arg::Spread(_))) {
                        self.get_var(n);
                        self.emit(Op::Undef);
                        for a in args {
                            if let Arg::Expr(x) = a {
                                self.expr(x)?;
                            }
                        }
                        let flags = self.eval_flags();
                        self.emit(Op::CallEval { argc: args.len() as u32, flags });
                        return Ok(());
                    }
                    if n == "eval" && !optional {
                        // eval(...xs) is still a direct eval.
                        self.get_var(n);
                        self.emit(Op::Undef);
                        self.spread_array(args)?;
                        let flags = self.eval_flags();
                        self.emit(Op::CallEvalSpread { flags });
                        return Ok(());
                    }
                }
                self.callee_with_this(callee)?;
                let mut nullish_jump = None;
                if *optional {
                    // f?.() : stack f this
                    self.emit(Op::Swap);
                    nullish_jump = Some(self.emit(Op::JumpIfNullishUndef(0)));
                    self.emit(Op::Swap);
                }
                self.args_call(args, *pos)?;
                if let Some(j) = nullish_jump {
                    // Leave only undefined: the stack had `this` under the callee.
                    let skip = self.emit(Op::Jump(0));
                    let h = self.here();
                    self.patch(j, h);
                    self.emit(Op::Swap);
                    self.emit(Op::Pop);
                    // The rest of the chain (`f?.().x`) is not done either.
                    let out = self.emit(Op::Jump(0));
                    self.chain_push(out);
                    let end = self.here();
                    self.patch(skip, end);
                }
            }
            Expr::New(callee, args, pos) => {
                self.mark(*pos);
                self.expr(callee)?;
                if args.iter().any(|a| matches!(a, Arg::Spread(_))) {
                    self.spread_array(args)?;
                    self.mark(*pos);
                    self.emit(Op::NewSpread);
                } else {
                    for a in args {
                        if let Arg::Expr(x) = a {
                            self.expr(x)?;
                        }
                    }
                    self.mark(*pos);
                    self.emit(Op::New(args.len() as u32));
                }
            }
            Expr::Member { obj, .. } if self.f().argc_only && matches!(&**obj, Expr::Ident(a) if a == "arguments") => {
                self.emit(Op::ArgCount);
            }
            Expr::Member { obj, prop, optional, pos } => {
                self.expr(obj)?;
                if *optional {
                    let j = self.emit(Op::JumpIfNullishUndef(0));
                    self.chain_push(j);
                }
                self.mark(*pos);
                self.member_get(prop)?;
            }
            Expr::OptChain(inner) => {
                let saved = self.chain_start();
                self.expr(inner)?;
                self.chain_end(saved);
            }
            Expr::Seq(list) => {
                for (i, x) in list.iter().enumerate() {
                    self.expr(x)?;
                    if i + 1 < list.len() {
                        self.emit(Op::Pop);
                    }
                }
            }
            Expr::Yield { arg, delegate } => self.yield_expr(arg.as_deref(), *delegate)?,
            Expr::Await(x) => {
                if !self.f().is_async {
                    return unsupported("top-level await");
                }
                self.expr(x)?;
                self.emit(Op::Await);
                self.emit(Op::GenResume { ret: 0 });
            }
            Expr::Paren(x) => self.expr(x)?,
        }
        Ok(())
    }

    fn in_with(&mut self) -> bool {
        self.fns.iter().any(|f| f.scopes.iter().any(|s| s.is_with)) || self.outer.iter().any(|f| f.scopes.iter().any(|s| s.is_with))
    }

    // Optional chains: jumps to the end of the whole chain, collected on a side stack.
    fn chain_start(&mut self) -> usize {
        self.chain.len()
    }
    fn chain_push(&mut self, j: usize) {
        let d = self.fns.len();
        self.chain.push((d, j));
    }
    fn chain_end(&mut self, saved: usize) {
        let end = self.here();
        let d = self.fns.len();
        let tail: Vec<(usize, usize)> = self.chain.split_off(saved.min(self.chain.len()));
        for (dd, j) in tail {
            if dd == d {
                self.patch(j, end);
            } else {
                self.chain.push((dd, j));
            }
        }
    }

    fn member_get(&mut self, prop: &MemberProp) -> CR<()> {
        match prop {
            MemberProp::Name(n) => {
                let k = self.name(n);
                self.emit(Op::GetProp(k));
            }
            MemberProp::Computed(k) => {
                self.expr(k)?;
                self.emit(Op::GetElem);
            }
            MemberProp::Private(p) => {
                let (hops, slot) = self.private_ref(p)?;
                self.emit(Op::GetPrivate { hops, slot, keep: false });
            }
        }
        Ok(())
    }

    /// Pushes callee and this value for a call.
    fn callee_with_this(&mut self, callee: &Expr) -> CR<()> {
        match callee {
            Expr::Member { obj, prop, optional, pos } => {
                self.expr(obj)?;
                if *optional {
                    let j = self.emit(Op::JumpIfNullishUndef(0));
                    self.chain_push(j);
                }
                self.mark(*pos);
                match prop {
                    MemberProp::Name(n) => {
                        let k = self.name(n);
                        self.emit(Op::GetPropKeep(k));
                    }
                    MemberProp::Computed(k) => {
                        self.expr(k)?;
                        self.emit(Op::GetElemKeep);
                        // obj key value -> obj value
                        self.emit(Op::Swap);
                        self.emit(Op::Pop);
                    }
                    MemberProp::Private(p) => {
                        let (hops, slot) = self.private_ref(p)?;
                        self.emit(Op::GetPrivate { hops, slot, keep: true });
                    }
                }
                // obj f -> f obj
                self.emit(Op::Swap);
            }
            Expr::SuperMember(_) => {
                self.expr(callee)?;
                self.this()?;
            }
            Expr::Paren(inner) if matches!(**inner, Expr::Member { .. }) => self.callee_with_this(inner)?,
            Expr::Paren(inner) if matches!(&**inner, Expr::OptChain(m) if matches!(**m, Expr::Member { .. })) => {
                // (a?.b)() keeps `a` as this; a short-circuited chain gives undefined, undefined.
                let Expr::OptChain(m) = &**inner else { return unsupported("optional chain") };
                let saved = self.chain_start();
                self.callee_with_this(m)?;
                let done = self.emit(Op::Jump(0));
                self.chain_end(saved);
                self.emit(Op::Undef);
                let h = self.here();
                self.patch(done, h);
            }
            Expr::Ident(n) if self.resolve(n).is_none() && (self.in_with() || self.fns.iter().any(|f| f.is_eval) || self.outer.iter().any(|f| f.is_eval)) => {
                // Inside `with`, the object holding the name is the `this` of the call.
                let strict = self.f().strict;
                let k = self.name(n);
                self.emit_resolve(k);
                self.emit(Op::GetNameRef { name: k, strict });
                self.emit(Op::Swap);
                self.emit(Op::RefThis);
            }
            _ => {
                self.expr(callee)?;
                self.emit(Op::Undef);
            }
        }
        Ok(())
    }

    fn args_call(&mut self, args: &[Arg], pos: u32) -> CR<()> {
        if args.iter().any(|a| matches!(a, Arg::Spread(_))) {
            self.spread_array(args)?;
            self.mark(pos);
            self.emit(Op::CallSpread);
        } else {
            for a in args {
                if let Arg::Expr(x) = a {
                    self.expr(x)?;
                }
            }
            self.mark(pos);
            self.emit(Op::Call(args.len() as u32));
        }
        Ok(())
    }

    fn spread_array(&mut self, args: &[Arg]) -> CR<()> {
        self.emit(Op::NewArray);
        for a in args {
            match a {
                Arg::Expr(x) => {
                    self.expr(x)?;
                    self.emit(Op::ArrayPush);
                }
                Arg::Spread(x) => {
                    self.expr(x)?;
                    self.emit(Op::ArraySpread);
                }
            }
        }
        Ok(())
    }

    /// Hops to the nearest non-arrow function scope (for this / new.target).
    fn fn_hops(&mut self) -> CR<u32> {
        let mut hops = 0u32;
        let nf = self.fns.len();
        for fi in (0..nf).rev() {
            let f = &self.fns[fi];
            if f.global {
                return Err(CompileError("global".into()));
            }
            if f.is_eval {
                return Err(CompileError("eval".into()));
            }
            let n = f.scopes.len();
            for (i, sc) in f.scopes.iter().enumerate().rev() {
                if i == 0 && !f.is_arrow {
                    return Ok(hops);
                }
                if sc.has_env {
                    hops += 1;
                }
                let _ = n;
            }
        }
        for f in self.outer.iter().rev() {
            if f.global {
                return Err(CompileError("global".into()));
            }
            if f.is_eval {
                return Err(CompileError("eval".into()));
            }
            for (i, sc) in f.scopes.iter().enumerate().rev() {
                if i == 0 && !f.is_arrow {
                    return Ok(hops);
                }
                if sc.has_env {
                    hops += 1;
                }
            }
        }
        Err(CompileError("no function".into()))
    }

    fn this(&mut self) -> CR<()> {
        match self.fn_hops() {
            Ok(hops) => {
                self.emit(Op::This { hops });
            }
            Err(e) if e.0 == "eval" => {
                self.emit(Op::ThisDynamic);
            }
            Err(_) => {
                self.emit(Op::GlobalThis);
            }
        }
        Ok(())
    }

    fn home_fn(&mut self) -> CR<()> {
        match self.fn_hops() {
            Ok(hops) => {
                self.emit(Op::GetLocalRaw { hops, slot: 2 });
            }
            Err(e) if e.0 == "eval" => {
                self.emit(Op::FnDynamic);
            }
            Err(_) => return Err(CompileError("super outside method".into())),
        }
        Ok(())
    }

    /// Flags of a direct eval made here (see `Op::CallEval`).
    /// Pushes `this key base` for a super property reference (MakeSuperPropertyReference).
    fn super_ref(&mut self, p: &MemberProp) -> CR<()> {
        self.this()?;
        match p {
            MemberProp::Name(n) => {
                let k = self.konst(Value::str(n));
                self.emit(Op::Const(k));
            }
            MemberProp::Computed(x) => self.expr(x)?,
            MemberProp::Private(_) => return unsupported("super private"),
        }
        self.home_fn()?;
        self.emit(Op::SuperBase);
        Ok(())
    }

    fn eval_flags(&mut self) -> u32 {
        let mut flags = 0;
        if self.f().strict {
            flags |= 1;
        }
        if self.f().in_params {
            flags |= 64;
        }
        // The nearest non-arrow function decides new.target / super / arguments.
        let mut global = true;
        let here = self.fns.iter().rev().map(|f| (f.is_arrow, f.is_eval, f.global, f.is_method, f.is_derived_ctor, f.is_field));
        let around = self.outer.iter().rev().map(|f| (f.is_arrow, f.is_eval, f.global, f.is_method, f.is_derived_ctor, f.is_field));
        for (is_arrow, is_eval, f_global, is_method, is_derived_ctor, is_field) in here.chain(around) {
            if is_arrow {
                continue;
            }
            if is_eval {
                // Nested eval: inherits nothing statically; allow what the runtime context allows.
                global = false;
                flags |= 4 | 8;
                break;
            }
            if !f_global {
                global = false;
                flags |= 4;
                if is_method {
                    flags |= 8;
                }
                if is_derived_ctor {
                    flags |= 16;
                }
                if is_field {
                    flags |= 32;
                }
            }
            break;
        }
        if global {
            flags |= 2;
        }
        flags
    }

    fn unary(&mut self, op: UnaryOp, x: &Expr) -> CR<()> {
        let strict = self.f().strict;
        match op {
            UnaryOp::TypeOf => {
                if let Expr::Ident(n) = strip_paren(x) {
                    if self.resolve(n).is_none() {
                        let k = self.name(n);
                        self.emit(Op::TypeofName(k));
                        return Ok(());
                    }
                }
                self.expr(x)?;
                self.emit(Op::TypeOf);
            }
            UnaryOp::Delete => {
                let mut inner = x;
                while let Expr::Paren(i) = inner {
                    inner = i;
                }
                match inner {
                    Expr::Member { obj, prop, optional: false, .. } => {
                        self.expr(obj)?;
                        match prop {
                            MemberProp::Name(n) => {
                                let k = self.name(n);
                                self.emit(Op::DeleteProp { name: k, strict });
                            }
                            MemberProp::Computed(k) => {
                                self.expr(k)?;
                                self.emit(Op::DeleteElem { strict });
                            }
                            MemberProp::Private(_) => return unsupported("private"),
                        }
                    }
                    Expr::Ident(n) => {
                        if self.resolve(n).is_some() {
                            self.emit(Op::False);
                        } else {
                            let k = self.name(n);
                            self.emit(Op::DeleteName(k));
                        }
                    }
                    Expr::SuperMember(_) => {
                        self.this()?;
                        self.emit(Op::Pop);
                        let k = self.konst(Value::str("Unsupported reference to 'super'"));
                        self.emit(Op::ThrowRef(k));
                    }
                    Expr::OptChain(m) if matches!(&**m, Expr::Member { prop: MemberProp::Name(_) | MemberProp::Computed(_), .. }) => {
                        // delete a?.b: `true` when the chain is cut.
                        let Expr::Member { obj, prop, optional, .. } = &**m else { return unsupported("optional chain") };
                        let saved = self.chain_start();
                        self.expr(obj)?;
                        if *optional {
                            let j = self.emit(Op::JumpIfNullishUndef(0));
                            self.chain_push(j);
                        }
                        if let MemberProp::Computed(k) = prop {
                            self.expr(k)?;
                            self.emit(Op::DeleteElem { strict });
                        } else if let MemberProp::Name(n) = prop {
                            let k = self.name(n);
                            self.emit(Op::DeleteProp { name: k, strict });
                        }
                        let done = self.emit(Op::Jump(0));
                        self.chain_end(saved);
                        self.emit(Op::Pop);
                        self.emit(Op::True);
                        let h = self.here();
                        self.patch(done, h);
                    }
                    _ => {
                        self.expr(x)?;
                        self.emit(Op::Pop);
                        self.emit(Op::True);
                    }
                }
            }
            _ => {
                self.expr(x)?;
                self.emit(Op::Unary(op));
            }
        }
        Ok(())
    }

    fn update(&mut self, inc: bool, prefix: bool, target: &Expr) -> CR<()> {
        let op = if inc { Op::Inc } else { Op::Dec };
        let strict = self.f().strict;
        match target {
            Expr::Ident(n) if self.resolve(n).is_none() => {
                let k = self.name(n);
                self.emit_resolve(k);
                self.emit(Op::GetNameRef { name: k, strict });
                self.emit(Op::ToNumeric);
                if !prefix {
                    // ref old -> old ref old
                    self.emit(Op::Dup);
                    self.emit(Op::Rot3);
                }
                self.emit(op);
                self.emit(Op::SetNameRef { name: k, strict });
                if !prefix {
                    self.emit(Op::Pop);
                }
            }
            Expr::Ident(n) => {
                self.get_var(n);
                self.emit(Op::ToNumeric);
                if !prefix {
                    self.emit(Op::Dup);
                }
                self.emit(op);
                self.set_var(n);
                if !prefix {
                    self.emit(Op::Pop);
                }
            }
            Expr::Member { obj, prop, .. } => {
                self.expr(obj)?;
                match prop {
                    MemberProp::Name(n) => {
                        let k = self.name(n);
                        self.emit(Op::GetPropKeep(k));
                        self.emit(Op::ToNumeric);
                        // obj old
                        if !prefix {
                            self.emit(Op::Dup);
                            self.emit(Op::Rot3);
                            // old obj old
                            self.emit(op);
                            self.emit(Op::SetProp { name: k, strict });
                            self.emit(Op::Pop);
                        } else {
                            self.emit(op);
                            self.emit(Op::SetProp { name: k, strict });
                        }
                    }
                    MemberProp::Computed(kx) => {
                        self.expr(kx)?;
                        self.emit(Op::GetElemKeep);
                        self.emit(Op::ToNumeric);
                        // obj key old
                        if !prefix {
                            self.emit(Op::Dup);
                            self.emit(Op::Rot4);
                            // old obj key old
                            self.emit(op);
                            self.emit(Op::SetElem { strict });
                            self.emit(Op::Pop);
                        } else {
                            self.emit(op);
                            self.emit(Op::SetElem { strict });
                        }
                    }
                    MemberProp::Private(p) => {
                        let (hops, slot) = self.private_ref(p)?;
                        self.emit(Op::GetPrivate { hops, slot, keep: true });
                        self.emit(Op::ToNumeric);
                        if !prefix {
                            self.emit(Op::Dup);
                            self.emit(Op::Rot3);
                            self.emit(op);
                            self.emit(Op::SetPrivate { hops, slot });
                            self.emit(Op::Pop);
                        } else {
                            self.emit(op);
                            self.emit(Op::SetPrivate { hops, slot });
                        }
                    }
                }
            }
            Expr::SuperMember(p) => {
                self.super_ref(p)?;
                self.emit(Op::Swap);
                self.emit(Op::ToPropertyKey);
                self.emit(Op::Swap);
                self.emit(Op::Dup3);
                self.emit(Op::SuperGetBase);
                self.emit(Op::ToNumeric);
                // this key base old
                if !prefix {
                    self.emit(Op::Dup);
                    self.emit(Op::Rot5);
                    // old this key base old
                    self.emit(op);
                    self.emit(Op::SuperSetBase { strict });
                    self.emit(Op::Pop);
                } else {
                    self.emit(op);
                    self.emit(Op::SuperSetBase { strict });
                }
            }
            Expr::Paren(inner) => return self.update(inc, prefix, inner),
            _ => {
                self.expr(target)?;
                let k = self.konst(Value::str("Invalid update target"));
                self.emit(Op::ThrowRef(k));
            }
        }
        Ok(())
    }

    fn assign(&mut self, op: Option<BinOp>, target: &Pattern, value: &Expr) -> CR<()> {
        let strict = self.f().strict;
        match (op, target) {
            (None, Pattern::Ident(n)) => {
                if self.resolve(n).is_none() {
                    // The reference is resolved before the value (it may be a `with` object).
                    let k = self.name(n);
                    self.emit_resolve(k);
                    self.expr_named(value, Some(n))?;
                    self.emit(Op::SetNameRef { name: k, strict });
                    return Ok(());
                }
                self.expr_named(value, Some(n))?;
                self.set_var(n);
            }
            (None, Pattern::Expr(e)) => match &**e {
                Expr::Member { obj, prop, .. } => {
                    self.expr(obj)?;
                    match prop {
                        MemberProp::Name(n) => {
                            self.expr(value)?;
                            let k = self.name(n);
                            self.emit(Op::SetProp { name: k, strict });
                        }
                        MemberProp::Computed(k) => {
                            self.expr(k)?;
                            self.expr(value)?;
                            self.emit(Op::SetElem { strict });
                        }
                        MemberProp::Private(p) => {
                            let (hops, slot) = self.private_ref(p)?;
                            self.expr(value)?;
                            self.emit(Op::SetPrivate { hops, slot });
                        }
                    }
                }
                Expr::Paren(_) | Expr::Ident(_) => {
                    self.expr(value)?;
                    self.emit(Op::Dup);
                    self.assign_to_expr(e)?;
                }
                Expr::SuperMember(p) => {
                    self.super_ref(p)?;
                    self.expr(value)?;
                    self.emit(Op::SuperSetBase { strict });
                }
                _ => {
                    self.expr(e)?;
                    self.emit(Op::Pop);
                    let k = self.konst(Value::str("Invalid assignment target"));
                    self.emit(Op::ThrowRef(k));
                }
            },
            (None, p) => {
                self.expr(value)?;
                self.emit(Op::Dup);
                self.destructure(p, false, false)?;
            }
            (Some(op), Pattern::Ident(n)) if !matches!(op, BinOp::And | BinOp::Or | BinOp::Nullish) && self.resolve(n).is_none() => {
                let k = self.name(n);
                self.emit_resolve(k);
                self.emit(Op::GetNameRef { name: k, strict });
                self.expr(value)?;
                self.emit(Op::Bin(op));
                self.emit(Op::SetNameRef { name: k, strict });
            }
            (Some(op), Pattern::Ident(n)) if self.resolve(n).is_none() => {
                // Logical assignment to a dynamic name: the reference is resolved once.
                let k = self.name(n);
                self.emit_resolve(k);
                self.emit(Op::GetNameRef { name: k, strict });
                let j = match op {
                    BinOp::And => self.emit(Op::JumpIfFalseKeep(0)),
                    BinOp::Or => self.emit(Op::JumpIfTrueKeep(0)),
                    _ => self.emit(Op::JumpIfNotNullishKeep(0)),
                };
                self.expr_named(value, Some(n))?;
                self.emit(Op::SetNameRef { name: k, strict });
                let done = self.emit(Op::Jump(0));
                let h = self.here();
                self.patch(j, h);
                self.emit(Op::Swap);
                self.emit(Op::Pop);
                let h = self.here();
                self.patch(done, h);
            }
            (Some(op), Pattern::Ident(n)) => {
                self.get_var(n);
                match op {
                    BinOp::And | BinOp::Or | BinOp::Nullish => {
                        let j = match op {
                            BinOp::And => self.emit(Op::JumpIfFalseKeep(0)),
                            BinOp::Or => self.emit(Op::JumpIfTrueKeep(0)),
                            _ => self.emit(Op::JumpIfNotNullishKeep(0)),
                        };
                        self.expr_named(value, Some(n))?;
                        self.set_var(n);
                        let h = self.here();
                        self.patch(j, h);
                    }
                    _ => {
                        self.expr(value)?;
                        self.emit(Op::Bin(op));
                        self.set_var(n);
                    }
                }
            }
            (Some(op), Pattern::Expr(e)) if matches!(strip_paren(e), Expr::SuperMember(_)) => {
                let Expr::SuperMember(p) = strip_paren(e) else { return unsupported("super") };
                self.super_ref(p)?;
                // GetValue converts the key once; the same key is used by PutValue.
                self.emit(Op::Swap);
                self.emit(Op::ToPropertyKey);
                self.emit(Op::Swap);
                self.emit(Op::Dup3);
                self.emit(Op::SuperGetBase);
                match op {
                    BinOp::And | BinOp::Or | BinOp::Nullish => {
                        let j = match op {
                            BinOp::And => self.emit(Op::JumpIfFalseKeep(0)),
                            BinOp::Or => self.emit(Op::JumpIfTrueKeep(0)),
                            _ => self.emit(Op::JumpIfNotNullishKeep(0)),
                        };
                        self.expr(value)?;
                        self.emit(Op::SuperSetBase { strict });
                        let done = self.emit(Op::Jump(0));
                        let h = self.here();
                        self.patch(j, h);
                        // this key base v -> v
                        self.emit(Op::Rot4);
                        self.emit(Op::Pop);
                        self.emit(Op::Pop);
                        self.emit(Op::Pop);
                        let h = self.here();
                        self.patch(done, h);
                    }
                    _ => {
                        self.expr(value)?;
                        self.emit(Op::Bin(op));
                        self.emit(Op::SuperSetBase { strict });
                    }
                }
            }
            (Some(op), Pattern::Expr(e)) => {
                let Expr::Member { obj, prop, .. } = strip_paren(e) else {
                    self.expr(e)?;
                    let k = self.konst(Value::str("Invalid assignment target"));
                    self.emit(Op::ThrowRef(k));
                    return Ok(());
                };
                self.expr(obj)?;
                let logical = matches!(op, BinOp::And | BinOp::Or | BinOp::Nullish);
                match prop {
                    MemberProp::Name(n) => {
                        let k = self.name(n);
                        self.emit(Op::GetPropKeep(k));
                        if logical {
                            let j = match op {
                                BinOp::And => self.emit(Op::JumpIfFalseKeep(0)),
                                BinOp::Or => self.emit(Op::JumpIfTrueKeep(0)),
                                _ => self.emit(Op::JumpIfNotNullishKeep(0)),
                            };
                            self.expr(value)?;
                            self.emit(Op::SetProp { name: k, strict });
                            let skip = self.emit(Op::Jump(0));
                            let h = self.here();
                            self.patch(j, h);
                            // obj old -> old
                            self.emit(Op::Swap);
                            self.emit(Op::Pop);
                            let end = self.here();
                            self.patch(skip, end);
                        } else {
                            self.expr(value)?;
                            self.emit(Op::Bin(op));
                            self.emit(Op::SetProp { name: k, strict });
                        }
                    }
                    MemberProp::Computed(kx) => {
                        self.expr(kx)?;
                        self.emit(Op::GetElemKeep);
                        if logical {
                            let j = match op {
                                BinOp::And => self.emit(Op::JumpIfFalseKeep(0)),
                                BinOp::Or => self.emit(Op::JumpIfTrueKeep(0)),
                                _ => self.emit(Op::JumpIfNotNullishKeep(0)),
                            };
                            self.expr(value)?;
                            self.emit(Op::SetElem { strict });
                            let skip = self.emit(Op::Jump(0));
                            let h = self.here();
                            self.patch(j, h);
                            // obj key old -> old
                            self.emit(Op::Rot3);
                            self.emit(Op::Pop);
                            self.emit(Op::Pop);
                            let end = self.here();
                            self.patch(skip, end);
                        } else {
                            self.expr(value)?;
                            self.emit(Op::Bin(op));
                            self.emit(Op::SetElem { strict });
                        }
                    }
                    MemberProp::Private(p) => {
                        let (hops, slot) = self.private_ref(p)?;
                        self.emit(Op::GetPrivate { hops, slot, keep: true });
                        if logical {
                            let j = match op {
                                BinOp::And => self.emit(Op::JumpIfFalseKeep(0)),
                                BinOp::Or => self.emit(Op::JumpIfTrueKeep(0)),
                                _ => self.emit(Op::JumpIfNotNullishKeep(0)),
                            };
                            self.expr(value)?;
                            self.emit(Op::SetPrivate { hops, slot });
                            let skip = self.emit(Op::Jump(0));
                            let h = self.here();
                            self.patch(j, h);
                            self.emit(Op::Swap);
                            self.emit(Op::Pop);
                            let end = self.here();
                            self.patch(skip, end);
                        } else {
                            self.expr(value)?;
                            self.emit(Op::Bin(op));
                            self.emit(Op::SetPrivate { hops, slot });
                        }
                    }
                }
            }
            _ => return unsupported("compound assignment target"),
        }
        Ok(())
    }

    fn object(&mut self, props: &[ObjProp]) -> CR<()> {
        // `{ ...d, … }` takes a copy of d's table in place of its own (CopyDataProperties' short path), so it asks
        // for no room first (part 352).
        let room = if matches!(props.first(), Some(ObjProp::Spread(_))) { 0 } else { props.len().min(64) as u32 };
        self.emit(Op::NewObject(room));
        for p in props {
            match p {
                ObjProp::Spread(x) => {
                    self.expr(x)?;
                    self.emit(Op::CopyDataProps);
                }
                ObjProp::Prop { key, kind, value } => match kind {
                    PropKind::Proto => {
                        self.expr(value)?;
                        self.emit(Op::SetProtoLit);
                    }
                    PropKind::Init | PropKind::Shorthand => match key {
                        PropKey::Computed(k) => {
                            self.expr(k)?;
                            self.emit(Op::ToPropertyKey);
                            let anon = is_anonymous_fn(value);
                            self.expr(value)?;
                            if anon {
                                self.emit(Op::SetFnName(0));
                            }
                            self.emit(Op::DefineFieldElem);
                        }
                        other => {
                            let name = self.key_name(other);
                            let rust = name.to_rust();
                            self.expr_named(value, Some(&rust))?;
                            let c = self.konst(Value::Str(name));
                            self.emit(Op::DefineField(c));
                        }
                    },
                    PropKind::Method | PropKind::Get | PropKind::Set => {
                        let Expr::Function(f) = value else { return unsupported("method") };
                        match key {
                            PropKey::Computed(k) => {
                                self.expr(k)?;
                                self.emit(Op::ToPropertyKey);
                                let idx = self.function_template(f)?;
                                self.emit(Op::Closure(idx));
                                self.emit(Op::SetHome2);
                                let prefix = match kind {
                                    PropKind::Get => 1,
                                    PropKind::Set => 2,
                                    _ => 0,
                                };
                                self.emit(Op::SetFnName(prefix));
                                match kind {
                                    PropKind::Get => self.emit(Op::DefineGetterElem),
                                    PropKind::Set => self.emit(Op::DefineSetterElem),
                                    _ => self.emit(Op::DefineFieldElem),
                                };
                            }
                            other => {
                                let name = self.key_name(other);
                                let rust = name.to_rust();
                                let fname = match kind {
                                    PropKind::Get => alloc::format!("get {rust}"),
                                    PropKind::Set => alloc::format!("set {rust}"),
                                    _ => rust.clone(),
                                };
                                let t = self.compile_function(f, Some(&fname))?;
                                let fs = self.f();
                                fs.funcs.push(t);
                                let idx = (fs.funcs.len() - 1) as u32;
                                self.emit(Op::Closure(idx));
                                self.emit(Op::SetHome);
                                let c = self.konst(Value::Str(name));
                                match kind {
                                    PropKind::Get => self.emit(Op::DefineGetter(c)),
                                    PropKind::Set => self.emit(Op::DefineSetter(c)),
                                    _ => self.emit(Op::DefineField(c)),
                                };
                            }
                        }
                    }
                },
            }
        }
        Ok(())
    }

    fn class(&mut self, c: &Class, name: Option<&str>) -> CR<()> {
        self.class_impl(c, name, false)
    }

    /// The binding of a private name `#name` (hops, slot), visible from here.
    fn private_ref(&mut self, name: &str) -> CR<(u32, u32)> {
        let key = alloc::format!("#{name}");
        let mut hops = 0u32;
        for f in self.fns.iter().rev() {
            for sc in f.scopes.iter().rev() {
                if let Some(b) = sc.bindings.iter().find(|b| b.name == key && b.kind == BKind::Private) {
                    return Ok((hops, b.slot));
                }
                if sc.has_env {
                    hops += 1;
                }
            }
            if f.is_eval {
                // Eval code: the name is looked up in the environments at run time.
                let k = self.konst(Value::str(&key));
                return Ok((u32::MAX, k));
            }
        }
        for f in self.outer.iter().rev() {
            for sc in f.scopes.iter().rev() {
                if let Some(b) = sc.bindings.iter().find(|b| b.name == key && b.kind == BKind::Private) {
                    return Ok((hops, b.slot));
                }
                if sc.has_env {
                    hops += 1;
                }
            }
            if f.is_eval {
                let k = self.konst(Value::str(&key));
                return Ok((u32::MAX, k));
            }
        }
        unsupported("private name")
    }

    /// ClassDefinitionEvaluation (15.7.14). Leaves the class constructor on the stack. With
    /// `name_from_stack`, the class name is the property key on top of the stack (kept there).
    fn class_impl(&mut self, c: &Class, name: Option<&str>, name_from_stack: bool) -> CR<()> {
        let saved_strict = core::mem::replace(&mut self.f().strict, true);
        let r = self.class_inner(c, name, name_from_stack);
        self.f().strict = saved_strict;
        r
    }

    fn class_inner(&mut self, c: &Class, name: Option<&str>, name_from_stack: bool) -> CR<()> {
        self.push_scope(true, false);
        let idx = self.cur_info();
        self.emit(Op::PushEnv(idx));
        self.f().ctrl.push(Ctrl::Env);
        let r = self.class_body(c, name, name_from_stack);
        self.f().ctrl.pop();
        r?;
        self.emit(Op::PopEnv);
        self.pop_scope();
        Ok(())
    }

    fn class_body(&mut self, c: &Class, name: Option<&str>, name_from_stack: bool) -> CR<()> {
        let mut name_slot = None;
        if let Some(n) = &c.name {
            let slot = self.bind(n, BKind::Const);
            self.emit(Op::Empty);
            self.emit(Op::InitLocal { hops: 0, slot });
            name_slot = Some(slot);
        }
        // The heritage sees the class binding (in its TDZ) but the outer private names.
        if let Some(h) = &c.heritage {
            self.expr(h)?;
        }
        // Private names of the class body.
        let mut privs: Vec<(String, u8)> = Vec::new();
        for (mi, m) in c.members.iter().enumerate() {
            if let ClassMember::Accessor { .. } = m {
                privs.push((alloc::format!(" accessor{mi}"), 1));
            }
            let (key, kind) = match m {
                ClassMember::Method { key: PropKey::Private(p), kind, .. } => {
                    (p, if matches!(kind, PropKind::Get | PropKind::Set) { 3 } else { 2 })
                }
                ClassMember::Field { key: PropKey::Private(p), .. } => (p, 1),
                ClassMember::Accessor { key: PropKey::Private(p), .. } => (p, 3),
                _ => continue,
            };
            if !privs.iter().any(|(n, _)| n == key) {
                privs.push((key.clone(), kind));
            }
        }
        for (p, kind) in &privs {
            let key = alloc::format!("#{p}");
            let slot = self.bind(&key, BKind::Private);
            let n = self.konst(Value::str(&key));
            self.emit(Op::NewPrivateName { hops: 0, slot, name: n, kind: *kind });
        }
        // The constructor.
        let derived = c.heritage.is_some();
        let ctor = match &c.constructor {
            Some(f) => f.clone(),
            None => {
                self.next_default_ctor = true;
                Rc::new(Function {
                    name: None,
                    kind: if derived { FnKind::DerivedConstructor } else { FnKind::ClassConstructor },
                    is_async: false,
                    is_generator: false,
                    params: Vec::new(),
                    rest: None,
                    body: Vec::new(),
                    expression_body: false,
                    strict: true,
                    start: c.start,
                    end: c.end,
                    text: c.text.clone(),
                    lazy: None,
                })
            }
        };
        let cname = name.unwrap_or("");
        let t = self.compile_function(&ctor, Some(cname));
        self.next_default_ctor = false;
        let t = t?;
        let fs = self.f();
        fs.funcs.push(t);
        let fidx = (fs.funcs.len() - 1) as u32;
        self.emit(Op::Closure(fidx));
        let nk = self.konst(Value::str(cname));
        let (proto_n, static_n) = class_table_sizes(&c.members);
        self.emit(Op::MakeClass { has_heritage: derived, name: nk, name_from_stack, proto_n, static_n });
        // Stack: F proto. Elements in order.
        for (mi, m) in c.members.iter().enumerate() {
            match m {
                ClassMember::Method { key, kind, is_static, func } => {
                    let mk = match kind {
                        PropKind::Get => 1,
                        PropKind::Set => 2,
                        _ => 0u8,
                    };
                    if let PropKey::Private(p) = key {
                        let fname = match mk {
                            1 => alloc::format!("get #{p}"),
                            2 => alloc::format!("set #{p}"),
                            _ => alloc::format!("#{p}"),
                        };
                        let (hops, slot) = self.private_ref(p)?;
                        let idx = self.method_template(func, &fname)?;
                        self.emit(Op::Closure(idx));
                        self.emit(Op::AddPrivateMethod { hops, slot, kind: mk, is_static: *is_static });
                        continue;
                    }
                    if *is_static {
                        self.emit(Op::Swap);
                    }
                    match key {
                        PropKey::Computed(k) => {
                            self.expr(k)?;
                            self.emit(Op::ToPropertyKey);
                            let idx = self.function_template(func)?;
                            self.emit(Op::Closure(idx));
                            self.emit(Op::SetHome2);
                            self.emit(Op::SetFnName(mk));
                            self.emit(Op::DefineMethodElem { kind: mk });
                        }
                        other => {
                            let pname = self.key_name(other);
                            let rust = pname.to_rust();
                            let fname = match mk {
                                1 => alloc::format!("get {rust}"),
                                2 => alloc::format!("set {rust}"),
                                _ => rust.clone(),
                            };
                            let idx = self.method_template(func, &fname)?;
                            self.emit(Op::Closure(idx));
                            self.emit(Op::SetHome);
                            let k = self.konst(Value::Str(pname));
                            self.emit(Op::DefineMethod { name: k, kind: mk });
                        }
                    }
                    if *is_static {
                        self.emit(Op::Swap);
                    }
                }
                ClassMember::Field { key, is_static, init } => self.class_field(key, *is_static, init, None)?,
                ClassMember::Accessor { key, is_static, init, start, end } => {
                    self.auto_accessor(key, *is_static, (*start, *end), &c.text, &alloc::format!(" accessor{mi}"))?;
                    let shown = match key {
                        PropKey::Private(p) => Some(alloc::format!("#{p}")),
                        PropKey::Computed(_) => None,
                        other => Some(prop_key_name(other).to_rust()),
                    };
                    self.class_field(&PropKey::Private(alloc::format!(" accessor{mi}")), *is_static, init, shown.as_deref())?;
                }
                ClassMember::StaticBlock(f) => {
                    self.emit(Op::Undef);
                    let idx = self.method_template(f, "")?;
                    self.emit(Op::Closure(idx));
                    self.emit(Op::AddField { kind: 5, is_static: true });
                }
            }
        }
        self.emit(Op::Pop);
        if let Some(slot) = name_slot {
            self.emit(Op::Dup);
            self.emit(Op::InitLocal { hops: 0, slot });
        }
        self.emit(Op::FinishClass);
        Ok(())
    }

    /// A field of a class: its key, initializer and place in the class's list. `shown` = the name an anonymous
    /// function in the initializer gets, when it is not the key.
    fn class_field(&mut self, key: &PropKey, is_static: bool, init: &Option<Rc<Function>>, shown: Option<&str>) -> CR<()> {
        let (kind, fname) = match key {
            PropKey::Private(p) => {
                let (hops, slot) = self.private_ref(p)?;
                self.emit(Op::GetLocalRaw { hops, slot });
                (1u8, Some(alloc::format!("#{p}")))
            }
            PropKey::Computed(k) => {
                self.expr(k)?;
                self.emit(Op::ToPropertyKey);
                (0, None)
            }
            other => {
                let pname = self.key_name(other);
                let rust = pname.to_rust();
                let k = self.konst(Value::Str(pname));
                self.emit(Op::Const(k));
                (0, Some(rust))
            }
        };
        match init {
            Some(f) => {
                self.next_field_name = Some(shown.map(String::from).or(fname));
                let t = self.compile_function(f, Some(""));
                self.next_field_name = None;
                let t = t?;
                let fs = self.f();
                fs.funcs.push(t);
                let idx = (fs.funcs.len() - 1) as u32;
                self.emit(Op::Closure(idx));
            }
            None => {
                self.emit(Op::Undef);
            }
        }
        self.emit(Op::AddField { kind, is_static });
        Ok(())
    }

    /// The getter and the setter of `accessor key`, over the private field `#storage`.
    fn auto_accessor(&mut self, key: &PropKey, is_static: bool, span: (usize, usize), text: &Rc<crate::lexer::Source>, storage: &str) -> CR<()> {
        let field = || Expr::Member { obj: Box::new(Expr::This), prop: MemberProp::Private(storage.into()), optional: false, pos: 0 };
        let func = |kind: FnKind, params: Vec<Param>, stmt: Stmt| {
            Rc::new(Function { name: None, kind, is_async: false, is_generator: false, params, rest: None, body: alloc::vec![stmt], expression_body: false, strict: true, start: span.0, end: span.1, lazy: None, text: text.clone() })
        };
        let getter = func(FnKind::Getter, Vec::new(), Stmt::Return(Some(field()), 0));
        let set = Expr::Assign { op: None, target: Box::new(Pattern::Expr(Box::new(field()))), value: Box::new(Expr::Ident("v".into())) };
        let setter = func(FnKind::Setter, alloc::vec![Param { pattern: Pattern::Ident("v".into()), init: None }], Stmt::Expr(set, 0));
        let mut computed = None;
        if let PropKey::Computed(k) = key {
            // The key is evaluated once.
            self.expr(k)?;
            self.emit(Op::ToPropertyKey);
            let slot = self.hidden();
            self.set_hidden(slot);
            computed = Some(slot);
        }
        for (mk, f) in [(1u8, getter), (2, setter)] {
            let prefix = if mk == 1 { "get" } else { "set" };
            if let PropKey::Private(p) = key {
                let (hops, slot) = self.private_ref(p)?;
                let idx = self.method_template(&f, &alloc::format!("{prefix} #{p}"))?;
                self.emit(Op::Closure(idx));
                self.emit(Op::AddPrivateMethod { hops, slot, kind: mk, is_static });
                continue;
            }
            if is_static {
                self.emit(Op::Swap);
            }
            if let Some(slot) = computed {
                self.get_hidden(slot);
                let idx = self.function_template(&f)?;
                self.emit(Op::Closure(idx));
                self.emit(Op::SetHome2);
                self.emit(Op::SetFnName(mk));
                self.emit(Op::DefineMethodElem { kind: mk });
            } else {
                let pname = self.key_name(key);
                let idx = self.method_template(&f, &alloc::format!("{prefix} {}", pname.to_rust()))?;
                self.emit(Op::Closure(idx));
                self.emit(Op::SetHome);
                let k = self.konst(Value::Str(pname));
                self.emit(Op::DefineMethod { name: k, kind: mk });
            }
            if is_static {
                self.emit(Op::Swap);
            }
        }
        Ok(())
    }

    /// The `return` path of a generator resumed by `return(value)`: the value is on the stack.
    fn return_path(&mut self) -> CR<()> {
        if self.has_cleanup() {
            let t = self.hidden();
            self.set_hidden(t);
            self.cleanup_all()?;
            let hops = u32::from(self.f().body_env);
            self.emit(Op::GetLocalRaw { hops, slot: t });
        }
        self.emit(Op::Return);
        Ok(())
    }

    fn yield_expr(&mut self, arg: Option<&Expr>, delegate: bool) -> CR<()> {
        if self.f().is_async {
            return self.async_yield(arg, delegate);
        }
        if !delegate {
            match arg {
                Some(a) => self.expr(a)?,
                None => {
                    self.emit(Op::Undef);
                }
            }
            self.emit(Op::Yield);
            let j = self.emit(Op::GenResume { ret: 0 });
            let skip = self.emit(Op::Jump(0));
            let r = self.here();
            self.patch(j, r);
            self.return_path()?;
            let end = self.here();
            self.patch(skip, end);
            return Ok(());
        }
        match arg {
            Some(a) => self.expr(a)?,
            None => {
                self.emit(Op::Undef);
            }
        }
        self.emit(Op::GetIterator);
        let it = self.hidden();
        self.hidden();
        self.hidden();
        self.hidden();
        let hops = self.hops_to_fn_scope();
        self.emit(Op::InitLocal { hops, slot: it + 1 });
        self.emit(Op::InitLocal { hops, slot: it });
        self.emit(Op::Undef);
        self.emit(Op::InitLocal { hops, slot: it + 2 });
        self.emit(Op::Num(0.0));
        self.emit(Op::InitLocal { hops, slot: it + 3 });
        let code = self.hid_code(it);
        let top = self.here();
        let step = self.emit(Op::YieldStarStep { it: code, exit: 0, ret: 0 });
        self.emit(Op::YieldDelegate);
        self.emit(Op::InitLocal { hops, slot: it + 3 });
        self.emit(Op::InitLocal { hops, slot: it + 2 });
        self.emit(Op::Jump(top));
        let ret = self.here();
        self.return_path()?;
        let exit = self.here();
        if let Some(Op::YieldStarStep { exit: e, ret: r, .. }) = self.f().ops.get_mut(step) {
            *e = exit;
            *r = ret;
        }
        Ok(())
    }

    /// `yield` / `yield*` in an async generator (27.6.3.8 AsyncGeneratorYield, 15.5.5 yield*).
    fn async_yield(&mut self, arg: Option<&Expr>, delegate: bool) -> CR<()> {
        match arg {
            Some(a) => self.expr(a)?,
            None => {
                self.emit(Op::Undef);
            }
        }
        if !delegate {
            self.emit(Op::Await);
            self.emit(Op::GenResume { ret: 0 });
            self.emit(Op::AsyncGenYield);
            let j = self.emit(Op::GenResume { ret: 0 });
            let skip = self.emit(Op::Jump(0));
            let r = self.here();
            self.patch(j, r);
            // A return resumption: await the value, then return.
            self.emit(Op::Await);
            self.emit(Op::GenResume { ret: 0 });
            self.return_path()?;
            let end = self.here();
            self.patch(skip, end);
            return Ok(());
        }
        self.emit(Op::GetAsyncIterator);
        let it = self.hidden();
        self.hidden();
        self.hidden();
        self.hidden();
        let hops = self.hops_to_fn_scope();
        self.emit(Op::InitLocal { hops, slot: it + 1 });
        self.emit(Op::InitLocal { hops, slot: it });
        self.emit(Op::Undef);
        self.emit(Op::InitLocal { hops, slot: it + 2 });
        self.emit(Op::Num(0.0));
        self.emit(Op::InitLocal { hops, slot: it + 3 });
        let code = self.hid_code(it);
        let top = self.here();
        let call = self.emit(Op::AsyncYieldStarCall { it: code, ret_await: 0, close_await: 0 });
        self.emit(Op::Await);
        self.emit(Op::GenResume { ret: 0 });
        let res = self.emit(Op::AsyncYieldStarResult { it: code, exit: 0, ret: 0 });
        self.emit(Op::AsyncGenYield);
        let j = self.emit(Op::AgAwaitIfReturn { skip: 0 });
        self.emit(Op::Await);
        self.emit(Op::GenResume { ret: 0 });
        self.emit(Op::Num(2.0));
        let sk = self.here();
        self.patch(j, sk);
        self.emit(Op::InitLocal { hops, slot: it + 3 });
        self.emit(Op::InitLocal { hops, slot: it + 2 });
        self.emit(Op::Jump(top));
        // No `throw` method: the awaited result of `return()`, then a TypeError.
        let close_await = self.here();
        self.emit(Op::Await);
        self.emit(Op::GenResume { ret: 0 });
        self.emit(Op::AsyncYieldStarCloseCheck);
        // No `return` method: await the received value, then return it.
        let ret_await = self.here();
        self.emit(Op::Await);
        self.emit(Op::GenResume { ret: 0 });
        let ret = self.here();
        self.return_path()?;
        let exit = self.here();
        if let Some(Op::AsyncYieldStarCall { ret_await: a, close_await: c, .. }) = self.f().ops.get_mut(call) {
            *a = ret_await;
            *c = close_await;
        }
        if let Some(Op::AsyncYieldStarResult { exit: e, ret: r, .. }) = self.f().ops.get_mut(res) {
            *e = exit;
            *r = ret;
        }
        Ok(())
    }

    fn method_template(&mut self, func: &Rc<Function>, name: &str) -> CR<u32> {
        let t = self.compile_function(func, Some(name))?;
        let fs = self.f();
        fs.funcs.push(t);
        Ok((fs.funcs.len() - 1) as u32)
    }
}

fn strip_paren(e: &Expr) -> &Expr {
    let mut x = e;
    while let Expr::Paren(i) = x {
        x = i;
    }
    x
}

fn is_anonymous_fn(e: &Expr) -> bool {
    match e {
        Expr::Paren(i) => is_anonymous_fn(i),
        Expr::Function(f) => f.name.is_none(),
        Expr::Class(c) => c.name.is_none(),
        _ => false,
    }
}

/// The name a destructuring target writes to, if it is one.
fn target_name(p: &Pattern) -> Option<&str> {
    match p {
        Pattern::Ident(n) => Some(n.as_str()),
        Pattern::Expr(e) => match strip_paren(e) {
            Expr::Ident(n) => Some(n.as_str()),
            _ => None,
        },
        _ => None,
    }
}

fn pattern_name(p: &Pattern) -> Option<&str> {
    match p {
        Pattern::Ident(n) => Some(n.as_str()),
        _ => None,
    }
}

pub fn prop_key_name(k: &PropKey) -> JsStr {
    match k {
        PropKey::Ident(s) => JsStr::from_str(s),
        PropKey::Str(s) => JsStr::from_slice(s),
        PropKey::Num(n) => JsStr::from_str(&crate::value::number_to_string(*n)),
        PropKey::BigInt(s) => JsStr::from_str(s),
        PropKey::Computed(_) | PropKey::Private(_) => JsStr::from_str(""),
    }
}

#[allow(dead_code)]
fn _unused(_: Box<u8>, _: vec::Vec<u8>) {}

/// Whether a statement list declares `using` bindings directly (a scope with a DisposableResource stack).
fn has_using(body: &[Stmt]) -> bool {
    body.iter().any(|s| matches!(s, Stmt::Var(VarKind::Using | VarKind::AwaitUsing, _)))
}

fn has_await_using(body: &[Stmt]) -> bool {
    body.iter().any(|s| matches!(s, Stmt::Var(VarKind::AwaitUsing, _)))
}

/// How many public properties a class body puts on the prototype and on the constructor (part 339): methods,
/// accessors (a getter and a setter with the same written key count once), `accessor` members, static fields.
/// Only a hint for the size of the tables: a computed key may repeat another one.
fn class_table_sizes(members: &[ClassMember]) -> (u8, u8) {
    let (mut proto, mut stat) = (0usize, 0usize);
    let mut pairs: Vec<(&PropKey, bool)> = Vec::new();
    for m in members {
        let (key, is_static) = match m {
            ClassMember::Method { key, kind, is_static, .. } => {
                if matches!(kind, PropKind::Get | PropKind::Set) && matches!(key, PropKey::Ident(_) | PropKey::Str(_)) {
                    let same = |k: &PropKey| match (k, key) {
                        (PropKey::Ident(a), PropKey::Ident(b)) => a == b,
                        (PropKey::Str(a), PropKey::Str(b)) => a == b,
                        _ => false,
                    };
                    if pairs.iter().any(|(k, s)| *s == *is_static && same(k)) {
                        continue;
                    }
                    pairs.push((key, *is_static));
                }
                (key, *is_static)
            }
            ClassMember::Accessor { key, is_static, .. } => (key, *is_static),
            ClassMember::Field { key, is_static: true, .. } => (key, true),
            _ => continue,
        };
        if matches!(key, PropKey::Private(_)) {
            continue;
        }
        if is_static { stat += 1 } else { proto += 1 }
    }
    (proto.min(255) as u8, stat.min(255) as u8)
}

/// Which kind of constructor a function is ([[ConstructorKind]], or none: 10.2.3 OrdinaryFunctionCreate, 15.7.14).
fn ctor_kind(func: &Function, is_arrow: bool) -> crate::object::CtorKind {
    use crate::object::CtorKind;
    if is_arrow || func.is_generator || func.is_async || matches!(func.kind, FnKind::Method | FnKind::Getter | FnKind::Setter | FnKind::ClassField) {
        CtorKind::None
    } else if func.kind == FnKind::DerivedConstructor {
        CtorKind::Derived
    } else {
        CtorKind::Base
    }
}
