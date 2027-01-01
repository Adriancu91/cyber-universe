//! The parser: statements, declarations, functions, classes and modules (ECMA-262 clauses 14-16), with the
//! early errors of the standard. Expressions are in `parser_expr.rs`.
//!
//! Arrow functions and destructuring assignment use the standard's cover grammars: the text is parsed as an
//! expression first and turned into parameters / a pattern when `=>` or `=` follows.

use crate::ast::*;
use crate::lexer::{LexError, Lexer, Source, Tok, Token};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct ParseError {
    pub msg: String,
    pub pos: usize,
    /// Not a SyntaxError: something the engine does not handle (for example nesting over the limit).
    pub unsupported: bool,
}

pub type R<T> = Result<T, ParseError>;

/// The same for the errors that have a text of their own.
fn plain(msg: &str) -> String {
    match msg {
        "return outside a function" => "Illegal return statement",
        "break outside a loop or switch" => "Illegal break statement",
        "continue outside a loop" | "continue target is not a loop" => "Illegal continue statement: no surrounding iteration statement",
        "invalid assignment target" => "Invalid left-hand side in assignment",
        "invalid destructuring target" => "Invalid destructuring assignment target",
        "missing initializer" => "Missing initializer in const declaration",
        "'with' is not allowed in strict mode" => "Strict mode code may not include a with statement",
        "super() is only valid in derived class constructors" => "'super' keyword unexpected here",
        "import declaration only at the top level of a module" => "Cannot use import statement outside a module",
        "export declaration only at the top level of a module" => "Unexpected token 'export'",
        "import.meta is only valid in modules" => "Cannot use 'import.meta' outside a module",
        "unterminated string" | "invalid character" | "invalid character '#'" | "identifier starts immediately after numeric literal" | "missing exponent" | "missing digits after radix prefix" => "Invalid or unexpected token",
        "unterminated template" => "Unterminated template literal",
        "unterminated regular expression" => "Invalid regular expression: missing /",
        "invalid regular expression flags" => "Invalid regular expression flags",
        "more than one default clause" => "More than one default clause in switch statement",
        "try without catch or finally" => "Missing catch or finally after try",
        "line break after 'throw'" => "Illegal newline after throw",
        "duplicate constructor" => "A class may only have one constructor",
        "duplicate parameter name" => "Duplicate parameter name not allowed in this context",
        "rest parameter must be last" => "Rest parameter must be last formal parameter",
        "rest element must be last" | "rest property must be last" => "Rest element must be last element",
        "getter must have no parameters" => "Getter must not have any formal parameters.",
        "setter must have exactly one parameter" => "Setter must have exactly one formal parameter.",
        "delete of an unqualified identifier in strict mode" => "Delete of an unqualified identifier in strict mode.",
        "eval / arguments cannot be bound in strict mode" | "cannot assign to eval / arguments in strict mode" => "Unexpected eval or arguments in strict mode",
        "legacy octal literal in strict mode" => "Octal literals are not allowed in strict mode.",
        "octal escape in strict mode" => "Octal escape sequences are not allowed in strict mode.",
        "reserved word used as identifier" => "Unexpected reserved word",
        "reserved word in strict mode" => "Unexpected strict mode reserved word",
        "'let' cannot be a lexically bound name" => "let is disallowed as a lexically bound name",
        "lexical declaration not allowed in statement position" => "Lexical declaration cannot appear in a single-statement context",
        "'await' is reserved here" => "Unexpected reserved word",
        "'arguments' not allowed in class field initializer or static block" => "'arguments' is not allowed in class field initializer or static initialization block",
        _ => return match msg.strip_prefix("redeclaration of ") {
            Some(name) => alloc::format!("Identifier {name} has already been declared"),
            None => msg.to_string(),
        },
    }
    .into()
}

impl From<LexError> for ParseError {
    fn from(e: LexError) -> Self {
        ParseError { msg: plain(e.msg), pos: e.pos, unsupported: e.msg.starts_with("decorators") }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeclKind {
    Var,
    Lexical,
    Param,
    /// A plain function declaration in a block, in non-strict code (Annex B allows duplicates).
    SloppyBlockFn,
    /// A function declaration at the top level of a function or script (var-scoped).
    TopFn,
    CatchSimple,
    CatchPattern,
}

#[derive(Default)]
pub(crate) struct Scope {
    names: Vec<(String, DeclKind)>,
    var_through: Vec<String>,
    is_function: bool,
    /// To find a name fast in the two lists.
    known: [crate::hashindex::Names; 2],
}

/// What the code currently being parsed may contain (one per function, arrows inherit most of it).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Fctx {
    pub strict: bool,
    pub is_async: bool,
    pub is_generator: bool,
    pub in_function: bool,
    pub super_prop: bool,
    pub super_call: bool,
    pub new_target: bool,
    /// Class field initializer or static block: `arguments` is forbidden.
    pub no_arguments: bool,
    pub static_block: bool,
    pub module: bool,
    pub in_params: bool,
}

#[derive(Default)]
pub(crate) struct PrivateScope {
    /// (name, kind: 0 = field/method, 1 = getter, 2 = setter, 3 = getter+setter, is_static)
    declared: Vec<(String, u8, bool)>,
    used: Vec<(String, usize)>,
}

pub struct Parser {
    pub(crate) lex: Lexer,
    pub(crate) tok: Token,
    pub(crate) prev_end: usize,
    pub(crate) depth: u32,
    pub(crate) max_depth: u32,
    pub(crate) f: Fctx,
    pub(crate) scopes: Vec<Scope>,
    pub(crate) labels: Vec<(String, bool)>,
    pub(crate) label_chain: Option<usize>,
    pub(crate) loop_depth: u32,
    pub(crate) breakable_depth: u32,
    pub(crate) privates: Vec<PrivateScope>,
    /// Positions of `{ a = 1 }` shorthand initializers not yet turned into patterns.
    pub(crate) cover_init: Vec<usize>,
    /// Positions of yield / await expressions and of `await` used as an identifier (for arrow parameters).
    pub(crate) yield_await: Vec<usize>,
    pub(crate) await_ident: Vec<usize>,
    pub(crate) cover_depth: u32,
    /// The next statement is the body of an if / loop / with (a labelled function is not allowed there).
    pub(crate) body_position: bool,
    /// Number of scopes when inside a switch case block (using declarations are not allowed directly there).
    pub(crate) switch_scope: usize,
    /// Start of an arrow function just parsed as an operand (it may only be a whole AssignmentExpression).
    pub(crate) bare_arrow: Option<usize>,
    /// Module: exported names, and local names referenced by `export { ... }` without `from`.
    pub(crate) exported: Vec<String>,
    pub(crate) export_locals: Vec<(String, usize)>,
    /// Skipped bodies are read at once (a check that skipping gives the same tree: `check_lazy_reading`).
    pub(crate) materialize: bool,
}

pub(crate) const RESERVED: [&str; 37] = [
    "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do", "else",
    "enum", "export", "extends", "false", "finally", "for", "function", "if", "import", "in", "instanceof", "new",
    "null", "return", "super", "switch", "this", "throw", "true", "try", "typeof", "var", "void", "while", "with",
];
pub(crate) const STRICT_RESERVED: [&str; 9] =
    ["implements", "interface", "let", "package", "private", "protected", "public", "static", "yield"];

/// `RESERVED.contains(name)` (a `match`: the compiler finds the word by its length first, much faster than a search of the list).
fn is_reserved(name: &str) -> bool {
    matches!(name, "await" | "break" | "case" | "catch" | "class" | "const" | "continue" | "debugger" | "default" | "delete" | "do" | "else" | "enum" | "export" | "extends" | "false" | "finally" | "for" | "function" | "if" | "import" | "in" | "instanceof" | "new" | "null" | "return" | "super" | "switch" | "this" | "throw" | "true" | "try" | "typeof" | "var" | "void" | "while" | "with")
}

/// `STRICT_RESERVED.contains(name)` (a `match`: the compiler finds the word by its length first, much faster than a search of the list).
fn is_strict_reserved(name: &str) -> bool {
    matches!(name, "implements" | "interface" | "let" | "package" | "private" | "protected" | "public" | "static" | "yield")
}

/// The words the statement parser dispatches on, as static text ("" for any other word): no copy of the name.
fn word(name: &str) -> &'static str {
    match name {
        "function" => "function",
        "class" => "class",
        "const" => "const",
        "let" => "let",
        "async" => "async",
        "using" => "using",
        "await" => "await",
        "import" => "import",
        "var" => "var",
        "if" => "if",
        "for" => "for",
        "while" => "while",
        "do" => "do",
        "continue" => "continue",
        "break" => "break",
        "return" => "return",
        "with" => "with",
        "switch" => "switch",
        "throw" => "throw",
        "try" => "try",
        "debugger" => "debugger",
        "export" => "export",
        _ => "",
    }
}

pub fn parse_program(source: impl Into<Source>, module: bool, max_depth: u32) -> R<Program> {
    let mut p = Parser::new(source, module, max_depth)?;
    p.f.module = module;
    p.f.strict = module;
    p.f.is_async = module; // top-level await
    p.scopes.push(Scope { is_function: true, ..Scope::default() });
    let body = if module { p.module_body()? } else { p.script_body()? };
    Ok(Program { body, strict: p.f.strict, module, text: p.lex.src.clone() })
}

/// Reads a Script as the browser's own code twice: at once, and with every function body skipped and then read
/// (as at the first calls). The two trees must be the same (for the tests of a prelude). Returns how long the
/// printed tree is when read at once, and when the bodies are only skipped.
pub fn check_lazy_reading(source: &str, max_depth: u32) -> Result<(u64, u64), String> {
    struct Sum(u64, u64);
    impl core::fmt::Write for Sum {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            for b in s.bytes() {
                self.0 = (self.0 ^ b as u64).wrapping_mul(0x100000001b3);
                self.1 += 1;
            }
            Ok(())
        }
    }
    let sum = |p: &Program| {
        let mut h = Sum(0xcbf29ce484222325, 0);
        let _ = core::fmt::write(&mut h, format_args!("{:?}", p.body));
        (h.0, h.1)
    };
    let shown = |e: ParseError| alloc::format!("{} (at {})", e.msg, e.pos);
    let whole = parse_program(source, false, max_depth).map_err(shown)?;
    let src = Source::from(source);
    src.native.set(true);
    let mut p = Parser::new(src, false, max_depth).map_err(shown)?;
    p.materialize = true;
    p.scopes.push(Scope { is_function: true, ..Scope::default() });
    let body = p.script_body().map_err(shown)?;
    let skipped = Program { body, strict: p.f.strict, module: false, text: p.lex.src.clone() };
    let (a, b) = (sum(&whole), sum(&skipped));
    if a != b {
        return Err(alloc::format!("the trees differ ({} and {} characters printed)", a.1, b.1));
    }
    let src = Source::from(source);
    src.native.set(true);
    let lazy = parse_program(src, false, max_depth).map_err(shown)?;
    Ok((a.1, sum(&lazy).1))
}

/// Reads the body of a function whose body was skipped (`Parser::skip_body`), at its first call: the same
/// function, with its body. It must end where the skipping ended.
pub fn lazy_body(f: &Function) -> R<Rc<Function>> {
    lazy_body_in(f, false)
}

pub(crate) fn lazy_body_in(f: &Function, materialize: bool) -> R<Rc<Function>> {
    let Some(lb) = f.lazy else { return Ok(Rc::new(f.clone())) };
    let fail = |msg: &str| ParseError { msg: msg.into(), pos: lb.pos, unsupported: false };
    let mut p = Parser::from_lexer(Lexer { src: f.text.clone(), pos: lb.pos, module: lb.module }, lb.max_depth)?;
    p.materialize = materialize;
    p.f = Fctx {
        strict: f.strict,
        is_async: f.is_async,
        is_generator: f.is_generator,
        in_function: true,
        super_prop: matches!(f.kind, FnKind::Method | FnKind::Getter | FnKind::Setter),
        super_call: false,
        new_target: true,
        no_arguments: false,
        static_block: false,
        module: lb.module,
        in_params: false,
    };
    if let Some(a) = lb.arrow {
        (p.f.super_prop, p.f.super_call, p.f.new_target, p.f.no_arguments) = (a.super_prop, a.super_call, a.new_target, a.no_arguments);
    }
    p.push_scope(true);
    for q in &f.params {
        p.declare_pattern(&q.pattern, DeclKind::Param, lb.pos)?;
    }
    if let Some(r) = &f.rest {
        p.declare_pattern(r, DeclKind::Param, lb.pos)?;
    }
    let mut body = Vec::new();
    while !p.is("}") {
        if p.tok.tok == Tok::Eof {
            return Err(fail("a skipped function body does not end"));
        }
        body.push(p.statement_list_item()?);
    }
    if p.tok.end != f.end {
        return Err(fail("a skipped function body ends elsewhere"));
    }
    let mut g = f.clone();
    g.body = body;
    g.lazy = None;
    Ok(Rc::new(g))
}

/// Where a direct `eval` runs: what its code may contain (19.2.1.1, PerformEval steps on the context).
#[derive(Clone, Copy, Debug, Default)]
pub struct EvalCtx {
    pub strict: bool,
    pub new_target: bool,
    pub super_prop: bool,
    pub super_call: bool,
    pub no_arguments: bool,
}

/// Parses the code of an `eval` call as a Script with the restrictions of its context.
pub fn parse_eval(source: impl Into<Source>, ctx: EvalCtx, max_depth: u32) -> R<Program> {
    parse_eval_privates(source, ctx, max_depth, Vec::new())
}

/// Like `parse_eval`, with the private names of the enclosing classes visible (PerformEval step 7).
pub fn parse_eval_privates(source: impl Into<Source>, ctx: EvalCtx, max_depth: u32, privates: Vec<String>) -> R<Program> {
    let mut p = Parser::new(source, false, max_depth)?;
    let has_privates = !privates.is_empty();
    if has_privates {
        p.privates.push(PrivateScope { declared: privates.into_iter().map(|n| (n, 0, false)).collect(), used: Vec::new() });
    }
    p.f.strict = ctx.strict;
    p.f.new_target = ctx.new_target;
    p.f.super_prop = ctx.super_prop;
    p.f.super_call = ctx.super_call;
    p.f.no_arguments = ctx.no_arguments;
    p.scopes.push(Scope { is_function: true, ..Scope::default() });
    let body = p.script_body()?;
    if has_privates {
        let scope = p.privates.pop().unwrap_or_default();
        for (n, pos) in scope.used {
            if !scope.declared.iter().any(|(d, _, _)| *d == n) {
                return p.err_at("undeclared private name", pos);
            }
        }
    }
    Ok(Program { body, strict: p.f.strict, module: false, text: p.lex.src.clone() })
}

impl Parser {
    pub(crate) fn new(source: impl Into<Source>, module: bool, max_depth: u32) -> R<Self> {
        Self::from_lexer(Lexer::new(source, module), max_depth)
    }

    /// A parser reading on from where `lex` stands.
    pub(crate) fn from_lexer(mut lex: Lexer, max_depth: u32) -> R<Self> {
        let tok = lex.next()?;
        Ok(Parser {
            lex,
            tok,
            prev_end: 0,
            depth: 0,
            max_depth,
            f: Fctx::default(),
            scopes: Vec::new(),
            labels: Vec::new(),
            label_chain: None,
            loop_depth: 0,
            breakable_depth: 0,
            privates: Vec::new(),
            cover_init: Vec::new(),
            yield_await: Vec::new(),
            await_ident: Vec::new(),
            cover_depth: 0,
            body_position: false,
            switch_scope: usize::MAX,
            bare_arrow: None,
            exported: Vec::new(),
            export_locals: Vec::new(),
            materialize: false,
        })
    }

    // ------------------------------------------------------------------ token helpers

    pub(crate) fn err<T>(&self, msg: &str) -> R<T> {
        Err(ParseError { msg: self.said(msg), pos: self.tok.start, unsupported: false })
    }

    /// The text of an error, as pages know it from the other browsers: what stands here and should not.
    fn said(&self, msg: &str) -> String {
        if msg == "missing '}'" && self.tok.tok == Tok::Eof {
            return "Unexpected end of input".into();
        }
        if !(msg.starts_with("expected ") || msg.starts_with("missing ';'") || msg.starts_with("unexpected ") || msg == "missing '}'" || msg == "reserved word used as identifier") {
            return plain(msg);
        }
        match &self.tok.tok {
            Tok::Eof => "Unexpected end of input".into(),
            Tok::Ident { name, .. } if msg == "missing ';'" && self.prev_is("await") => {
                let _ = name;
                "await is only valid in async functions and the top level bodies of modules".into()
            }
            Tok::Ident { name, .. } if self.f.strict && STRICT_RESERVED.contains(&name.as_str()) => "Unexpected strict mode reserved word".into(),
            Tok::Ident { name, .. } if RESERVED.contains(&name.as_str()) => alloc::format!("Unexpected token '{name}'"),
            Tok::Ident { name, .. } => alloc::format!("Unexpected identifier '{name}'"),
            Tok::Private(name) => alloc::format!("Unexpected identifier '#{name}'"),
            Tok::P(p) => alloc::format!("Unexpected token '{p}'"),
            Tok::Num { .. } | Tok::BigInt(_) => "Unexpected number".into(),
            Tok::Str { .. } => "Unexpected string".into(),
            Tok::Template { .. } => "Unexpected template string".into(),
            Tok::Regex { .. } => "Unexpected regular expression".into(),
        }
    }

    /// Is this the word just before the token here?
    fn prev_is(&self, word: &str) -> bool {
        let w: Vec<char> = word.chars().collect();
        self.prev_end >= w.len() && self.lex.src.chars.get(self.prev_end - w.len()..self.prev_end) == Some(&w[..])
    }

    /// Valid (or possibly valid) code using something outside ECMA-262 or not written yet.
    pub(crate) fn unsup<T>(&self, msg: &str) -> R<T> {
        Err(ParseError { msg: msg.to_string(), pos: self.tok.start, unsupported: true })
    }

    pub(crate) fn err_at<T>(&self, msg: &str, pos: usize) -> R<T> {
        Err(ParseError { msg: if pos == self.tok.start && msg == "reserved word used as identifier" { self.said(msg) } else { plain(msg) }, pos, unsupported: false })
    }

    pub(crate) fn advance(&mut self) -> R<Token> {
        let next = self.lex.next()?;
        self.prev_end = self.tok.end;
        Ok(core::mem::replace(&mut self.tok, next))
    }

    pub(crate) fn is(&self, p: &str) -> bool {
        matches!(&self.tok.tok, Tok::P(x) if *x == p)
    }

    pub(crate) fn eat(&mut self, p: &str) -> R<bool> {
        if self.is(p) {
            self.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub(crate) fn expect(&mut self, p: &str) -> R<()> {
        if self.is(p) {
            self.advance()?;
            Ok(())
        } else {
            self.err(&alloc::format!("expected '{p}'"))
        }
    }

    /// An unescaped identifier-like token with this exact text (keywords and contextual keywords).
    pub(crate) fn is_kw(&self, kw: &str) -> bool {
        matches!(&self.tok.tok, Tok::Ident { name, escaped: false } if name == kw)
    }

    pub(crate) fn eat_kw(&mut self, kw: &str) -> R<bool> {
        if self.is_kw(kw) {
            self.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub(crate) fn expect_kw(&mut self, kw: &str) -> R<()> {
        if self.is_kw(kw) {
            self.advance()?;
            Ok(())
        } else {
            self.err(&alloc::format!("expected '{kw}'"))
        }
    }

    /// Looks at the token after the current one without consuming anything.
    pub(crate) fn peek(&mut self) -> R<Token> {
        let save = self.lex.pos;
        let t = self.lex.next();
        self.lex.pos = save;
        Ok(t?)
    }

    pub(crate) fn semicolon(&mut self) -> R<()> {
        if self.is(";") {
            self.advance()?;
            return Ok(());
        }
        if self.is("}") || self.tok.tok == Tok::Eof || self.tok.nl_before {
            return Ok(());
        }
        self.err("missing ';'")
    }

    pub(crate) fn enter(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > self.max_depth {
            return Err(ParseError { msg: "nesting too deep".into(), pos: self.tok.start, unsupported: true });
        }
        Ok(())
    }

    pub(crate) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    // ------------------------------------------------------------------ identifiers

    /// Checks that `name` may be used as an IdentifierReference / BindingIdentifier here.
    pub(crate) fn check_ident(&mut self, name: &str, binding: bool, pos: usize) -> R<()> {
        if name == "yield" {
            if self.f.is_generator || self.f.strict {
                return self.err_at("'yield' is reserved here", pos);
            }
            return Ok(());
        }
        if name == "await" {
            if self.f.is_async || self.f.module || self.f.static_block {
                return self.err_at("'await' is reserved here", pos);
            }
            self.await_ident.push(pos);
            return Ok(());
        }
        if is_reserved(name) {
            return self.err_at("reserved word used as identifier", pos);
        }
        if self.f.strict && is_strict_reserved(name) {
            return self.err_at("reserved word in strict mode", pos);
        }
        if binding && self.f.strict && (name == "eval" || name == "arguments") {
            return self.err_at("eval / arguments cannot be bound in strict mode", pos);
        }
        if name == "arguments" && self.f.no_arguments {
            return self.err_at("'arguments' not allowed in class field initializer or static block", pos);
        }
        Ok(())
    }

    /// A LabelIdentifier: like an identifier reference, but `arguments` is fine anywhere.
    fn check_label(&mut self, name: &str, pos: usize) -> R<()> {
        let saved = self.f.no_arguments;
        self.f.no_arguments = false;
        let r = self.check_ident(name, false, pos);
        self.f.no_arguments = saved;
        r
    }

    /// Reads a BindingIdentifier.
    pub(crate) fn binding_ident(&mut self) -> R<String> {
        if !matches!(self.tok.tok, Tok::Ident { .. }) {
            return self.err("expected identifier");
        }
        self.checked_ident(true)
    }

    /// The current token, an identifier, checked as an identifier reference / binding and consumed; its name is
    /// moved out, not copied.
    pub(crate) fn checked_ident(&mut self, binding: bool) -> R<String> {
        let pos = self.tok.start;
        let Tok::Ident { name, .. } = &mut self.tok.tok else { return self.err("expected identifier") };
        let name = core::mem::take(name);
        if self.check_ident(&name, binding, pos).is_err() {
            // The error message may quote the token: put the name back first, then report it the same way.
            if let Tok::Ident { name: n, .. } = &mut self.tok.tok {
                *n = name.clone();
            }
            self.check_ident(&name, binding, pos)?;
        }
        self.advance()?;
        Ok(name)
    }

    /// Reads an IdentifierName (any word, reserved or not) — after `.`, in property keys, in module names.
    pub(crate) fn ident_name(&mut self) -> R<String> {
        match &mut self.tok.tok {
            Tok::Ident { name, .. } => {
                let n = core::mem::take(name);
                self.advance()?;
                Ok(n)
            }
            _ => self.err("expected name"),
        }
    }

    // ------------------------------------------------------------------ scopes

    pub(crate) fn push_scope(&mut self, is_function: bool) {
        self.scopes.push(Scope { is_function, ..Scope::default() });
    }

    pub(crate) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(crate) fn declare(&mut self, name: &str, kind: DeclKind, pos: usize) -> R<()> {
        let strict = self.f.strict;
        let n = self.scopes.len();
        if n == 0 {
            return Ok(());
        }
        match kind {
            DeclKind::Var | DeclKind::TopFn => {
                let mut i = n;
                while i > 0 {
                    i -= 1;
                    let sc = &mut self.scopes[i];
                    // (The list is looked through only when the index has the name, part 365.)
                    let there = sc.known[0].has(sc.names.len(), |i| &sc.names[i].0, name);
                    for (m, k) in sc.names.iter().take(if there { usize::MAX } else { 0 }) {
                        if m != name {
                            continue;
                        }
                        match k {
                            DeclKind::Lexical | DeclKind::SloppyBlockFn => {
                                return Err(ParseError { msg: alloc::format!("Identifier '{name}' has already been declared"), pos, unsupported: false });
                            }
                            DeclKind::CatchPattern if kind == DeclKind::Var => {
                                return Err(ParseError { msg: alloc::format!("Identifier '{name}' has already been declared"), pos, unsupported: false });
                            }
                            _ => {}
                        }
                    }
                    // (A function declared at the top of its function is in `names`, which a later declaration of
                    // the same name meets first: it need not pass through there too, part 365.)
                    let top_fn = sc.is_function && kind == DeclKind::TopFn;
                    if !top_fn && !sc.known[1].has(sc.var_through.len(), |i| &sc.var_through[i], name) {
                        sc.var_through.push(name.to_string());
                    }
                    if sc.is_function {
                        if top_fn {
                            sc.names.push((name.to_string(), DeclKind::TopFn));
                        }
                        break;
                    }
                }
                Ok(())
            }
            _ => {
                let sc = &mut self.scopes[n - 1];
                let there = sc.known[0].has(sc.names.len(), |i| &sc.names[i].0, name);
                for (m, k) in sc.names.iter().take(if there { usize::MAX } else { 0 }) {
                    if m != name {
                        continue;
                    }
                    let ok = match (k, kind) {
                        (DeclKind::SloppyBlockFn, DeclKind::SloppyBlockFn) => !strict,
                        (DeclKind::Param, DeclKind::Param) => true, // duplicates checked per function
                        (DeclKind::TopFn, _) | (DeclKind::Var, _) => false,
                        _ => false,
                    };
                    if !ok {
                        return Err(ParseError { msg: alloc::format!("Identifier '{name}' has already been declared"), pos, unsupported: false });
                    }
                }
                if kind != DeclKind::Param && kind != DeclKind::CatchSimple && kind != DeclKind::CatchPattern {
                    if sc.known[1].has(sc.var_through.len(), |i| &sc.var_through[i], name) {
                        return Err(ParseError { msg: alloc::format!("Identifier '{name}' has already been declared"), pos, unsupported: false });
                    }
                }
                sc.names.push((name.to_string(), kind));
                Ok(())
            }
        }
    }

    pub(crate) fn declare_pattern(&mut self, p: &Pattern, kind: DeclKind, pos: usize) -> R<()> {
        let mut names = Vec::new();
        bound_names_ref(p, &mut names);
        for n in names {
            if kind == DeclKind::Lexical && n == "let" {
                return self.err_at("'let' cannot be a lexically bound name", pos);
            }
            self.declare(n, kind, pos)?;
        }
        Ok(())
    }

    // ------------------------------------------------------------------ program bodies

    fn script_body(&mut self) -> R<Vec<Stmt>> {
        let mut body = Vec::new();
        self.directives(&mut body)?;
        while self.tok.tok != Tok::Eof {
            body.push(self.statement_list_item()?);
        }
        Ok(body)
    }

    fn module_body(&mut self) -> R<Vec<Stmt>> {
        let mut body = Vec::new();
        while self.tok.tok != Tok::Eof {
            if self.is_kw("import") {
                let next = self.peek()?;
                if !matches!(next.tok, Tok::P("(") | Tok::P(".")) {
                    body.push(self.import_decl()?);
                    continue;
                }
            }
            if self.is_kw("export") {
                body.push(self.export_decl()?);
                continue;
            }
            body.push(self.statement_list_item()?);
        }
        // Every `export { x }` must name a declared top-level binding.
        let locals = core::mem::take(&mut self.export_locals);
        for (name, pos) in locals {
            let declared = self.scopes.first().is_some_and(|s| {
                s.names.iter().any(|(n, _)| *n == name) || s.var_through.iter().any(|n| *n == name)
            });
            if !declared {
                return self.err_at("exported binding is not declared", pos);
            }
        }
        Ok(body)
    }

    /// Reads the directive prologue; sets strict mode on "use strict". Returns whether it has that directive.
    pub(crate) fn directives(&mut self, body: &mut Vec<Stmt>) -> R<bool> {
        let mut legacy_before = None;
        let mut became_strict = false;
        while let Tok::Str { legacy_escape, .. } = &self.tok.tok {
            let legacy = *legacy_escape;
            let start = self.tok.start;
            let end = self.tok.end;
            let raw: String = self.lex.src.get(start + 1..end.saturating_sub(1)).map(|s| s.iter().collect()).unwrap_or_default();
            // A directive is a whole ExpressionStatement made of the string alone.
            let next = self.peek()?;
            let alone = match next.tok {
                Tok::P(";") | Tok::P("}") | Tok::Eof => true,
                Tok::P(p) => next.nl_before && matches!(p, "{" | "!" | "~" | "++" | "--"),
                Tok::Template { .. } => false,
                _ => next.nl_before,
            };
            if !alone {
                break;
            }
            if legacy && legacy_before.is_none() {
                legacy_before = Some(start);
            }
            if raw == "use strict" {
                became_strict = true;
                self.f.strict = true;
                if let Some(p) = legacy_before {
                    return self.err_at("octal escape before \"use strict\"", p);
                }
            }
            body.push(self.statement_list_item()?);
        }
        Ok(became_strict)
    }

    // ------------------------------------------------------------------ statements

    pub(crate) fn statement_list_item(&mut self) -> R<Stmt> {
        self.enter()?;
        let r = self.statement_list_item_inner();
        self.leave();
        r
    }

    fn statement_list_item_inner(&mut self) -> R<Stmt> {
        if let Tok::Ident { name, escaped: false } = &self.tok.tok {
            let name = word(name);
            match name {
                "function" => return self.function_declaration(false, false),
                "class" => return self.class_declaration(false),
                "const" => return self.lexical_declaration(VarKind::Const),
                "let" if self.let_starts_declaration()? => return self.lexical_declaration(VarKind::Let),
                "async" => {
                    let next = self.peek()?;
                    if !next.nl_before && matches!(&next.tok, Tok::Ident { name, escaped: false } if name == "function") {
                        return self.function_declaration(true, false);
                    }
                }
                "using" if self.using_starts_declaration()? => return self.using_declaration(false),
                "await" if self.f.is_async && self.await_using_starts()? => return self.using_declaration(true),
                "import" if !self.f.module => {}
                _ => {}
            }
        }
        self.statement()
    }

    fn let_starts_declaration(&mut self) -> R<bool> {
        let next = self.peek()?;
        Ok(match &next.tok {
            Tok::P("[") | Tok::P("{") => true,
            Tok::Ident { name, .. } => {
                // `let` followed by an identifier on the next line is still a declaration, except
                // for `let \n in` / `instanceof` / `of`... keep it simple: only keywords that cannot be bindings break.
                !(next.nl_before && (name == "in" || name == "instanceof")) && (name != "in" && name != "instanceof")
            }
            _ => false,
        })
    }

    fn using_starts_declaration(&mut self) -> R<bool> {
        let next = self.peek()?;
        Ok(!next.nl_before && matches!(&next.tok, Tok::Ident { name, .. } if name != "in" && name != "instanceof" && name != "of" || matches!(&next.tok, Tok::Ident { name, .. } if name == "of")))
    }

    fn await_using_starts(&mut self) -> R<bool> {
        // `await using x` — needs two tokens of lookahead.
        let save = self.lex.pos;
        let a = self.lex.next();
        let b = self.lex.next();
        self.lex.pos = save;
        let (Ok(a), Ok(b)) = (a, b) else { return Ok(false) };
        Ok(!a.nl_before
            && matches!(&a.tok, Tok::Ident { name, escaped: false } if name == "using")
            && !b.nl_before
            && matches!(&b.tok, Tok::Ident { .. }))
    }

    fn using_declaration(&mut self, is_await: bool) -> R<Stmt> {
        let pos = self.tok.start;
        if !self.f.module && self.scopes.len() <= 1 && !self.f.in_function {
            return self.err("'using' declarations are not allowed at the top level of a script");
        }
        if self.switch_scope == self.scopes.len() {
            return self.err("'using' declarations are not allowed directly in a case clause");
        }
        if is_await {
            self.advance()?;
        }
        self.advance()?; // using
        let kind = if is_await { VarKind::AwaitUsing } else { VarKind::Using };
        let decls = self.var_declarations(kind, false)?;
        let _ = pos;
        self.semicolon()?;
        Ok(Stmt::Var(kind, decls))
    }

    fn lexical_declaration(&mut self, kind: VarKind) -> R<Stmt> {
        self.advance()?;
        let decls = self.var_declarations(kind, false)?;
        self.semicolon()?;
        Ok(Stmt::Var(kind, decls))
    }

    /// Reads `a = 1, [b] = c, ...` and declares the names. `no_in` inside `for (` heads.
    pub(crate) fn var_declarations(&mut self, kind: VarKind, no_in: bool) -> R<Vec<VarDecl>> {
        let mut decls = Vec::new();
        loop {
            let pos = self.tok.start;
            let target = if matches!(kind, VarKind::Using | VarKind::AwaitUsing) {
                Pattern::Ident(self.binding_ident()?)
            } else {
                self.binding_target()?
            };
            let dk = if kind == VarKind::Var { DeclKind::Var } else { DeclKind::Lexical };
            self.declare_pattern(&target, dk, pos)?;
            let init = if self.eat("=")? { Some(self.assign(no_in)?) } else { None };
            if init.is_none() && !no_in {
                let needs = kind == VarKind::Const || matches!(kind, VarKind::Using | VarKind::AwaitUsing) || !matches!(target, Pattern::Ident(_));
                if needs {
                    return self.err_at("missing initializer", pos);
                }
            }
            decls.push(VarDecl { target, init, pos: pos as u32 });
            if !self.eat(",")? {
                break;
            }
        }
        Ok(decls)
    }

    /// A BindingIdentifier or a BindingPattern.
    pub(crate) fn binding_target(&mut self) -> R<Pattern> {
        if self.is("[") || self.is("{") {
            self.enter()?;
            let r = self.binding_pattern();
            self.leave();
            r
        } else {
            Ok(Pattern::Ident(self.binding_ident()?))
        }
    }

    fn binding_pattern(&mut self) -> R<Pattern> {
        if self.eat("[")? {
            let mut elems = Vec::new();
            let mut rest = None;
            loop {
                if self.eat("]")? {
                    break;
                }
                if self.is(",") {
                    self.advance()?;
                    elems.push(None);
                    continue;
                }
                if self.eat("...")? {
                    rest = Some(Box::new(self.binding_target()?));
                    self.expect("]")?;
                    break;
                }
                let t = self.binding_target()?;
                let init = if self.eat("=")? { Some(self.assign(false)?) } else { None };
                elems.push(Some((t, init)));
                if !self.is("]") {
                    self.expect(",")?;
                }
            }
            return Ok(Pattern::Array { elems, rest });
        }
        self.expect("{")?;
        let mut props = Vec::new();
        let mut rest = None;
        loop {
            if self.eat("}")? {
                break;
            }
            if self.eat("...")? {
                rest = Some(Box::new(Pattern::Ident(self.binding_ident()?)));
                self.expect("}")?;
                break;
            }
            let pos = self.tok.start;
            let is_ident = matches!(self.tok.tok, Tok::Ident { .. });
            let key = self.property_key()?;
            let (target, init) = if self.eat(":")? {
                let t = self.binding_target()?;
                let init = if self.eat("=")? { Some(self.assign(false)?) } else { None };
                (t, init)
            } else {
                let PropKey::Ident(name) = &key else { return self.err("expected ':'") };
                if !is_ident {
                    return self.err("expected ':'");
                }
                let name = name.clone();
                self.check_ident(&name, true, pos)?;
                let init = if self.eat("=")? { Some(self.assign(false)?) } else { None };
                (Pattern::Ident(name), init)
            };
            props.push((key, target, init));
            if !self.is("}") {
                self.expect(",")?;
            }
        }
        Ok(Pattern::Object { props, rest })
    }

    /// A Statement (not a declaration).
    pub(crate) fn statement(&mut self) -> R<Stmt> {
        self.enter()?;
        let chain = self.label_chain.take();
        let r = self.statement_inner(chain);
        self.leave();
        r
    }

    fn statement_inner(&mut self, chain: Option<usize>) -> R<Stmt> {
        let start = self.tok.start;
        let body_position = core::mem::take(&mut self.body_position);
        match &self.tok.tok {
            Tok::P("{") => {
                self.advance()?;
                self.push_scope(false);
                let body = self.block_body()?;
                self.pop_scope();
                return Ok(Stmt::Block(body));
            }
            Tok::P(";") => {
                self.advance()?;
                return Ok(Stmt::Empty);
            }
            Tok::Ident { name, escaped: false } => {
                let name = word(name);
                match name {
                    "var" => {
                        self.advance()?;
                        let decls = self.var_declarations(VarKind::Var, false)?;
                        self.semicolon()?;
                        return Ok(Stmt::Var(VarKind::Var, decls));
                    }
                    "if" => return self.if_statement(),
                    "for" => return self.for_statement(chain),
                    "while" => {
                        self.advance()?;
                        self.expect("(")?;
                        let test = self.expression(false)?;
                        self.expect(")")?;
                        let body = self.loop_body(chain)?;
                        return Ok(Stmt::While(test, Box::new(body)));
                    }
                    "do" => {
                        self.advance()?;
                        let body = self.loop_body(chain)?;
                        self.expect_kw("while")?;
                        self.expect("(")?;
                        let test = self.expression(false)?;
                        self.expect(")")?;
                        // A semicolon after do-while is optional (ASI special case).
                        self.eat(";")?;
                        return Ok(Stmt::DoWhile(Box::new(body), test));
                    }
                    "continue" | "break" => {
                        let is_continue = name == "continue";
                        self.advance()?;
                        let mut label = None;
                        if !self.tok.nl_before {
                            if let Tok::Ident { name: l, .. } = &self.tok.tok {
                                let l = l.clone();
                                let pos = self.tok.start;
                                if RESERVED.contains(&l.as_str()) && l != "await" {
                                    return self.err("unexpected keyword");
                                }
                                self.check_label(&l, pos)?;
                                let found = self.labels.iter().rev().find(|(n, _)| *n == l).cloned();
                                match found {
                                    None => return self.err_at("undefined label", pos),
                                    Some((_, is_loop)) => {
                                        if is_continue && !is_loop {
                                            return self.err_at("continue target is not a loop", pos);
                                        }
                                    }
                                }
                                self.advance()?;
                                label = Some(l);
                            }
                        }
                        if label.is_none() {
                            if is_continue && self.loop_depth == 0 {
                                return self.err_at("continue outside a loop", start);
                            }
                            if !is_continue && self.breakable_depth == 0 {
                                return self.err_at("break outside a loop or switch", start);
                            }
                        }
                        self.semicolon()?;
                        return Ok(if is_continue { Stmt::Continue(label) } else { Stmt::Break(label) });
                    }
                    "return" => {
                        if !self.f.in_function {
                            return self.err("return outside a function");
                        }
                        self.advance()?;
                        let arg = if self.is(";") || self.is("}") || self.tok.tok == Tok::Eof || self.tok.nl_before {
                            None
                        } else {
                            Some(self.expression(false)?)
                        };
                        self.semicolon()?;
                        return Ok(Stmt::Return(arg, start as u32));
                    }
                    "with" => {
                        if self.f.strict {
                            return self.err("'with' is not allowed in strict mode");
                        }
                        self.advance()?;
                        self.expect("(")?;
                        let obj = self.expression(false)?;
                        self.expect(")")?;
                        let body = self.sub_statement()?;
                        return Ok(Stmt::With(obj, Box::new(body)));
                    }
                    "switch" => return self.switch_statement(),
                    "throw" => {
                        self.advance()?;
                        if self.tok.nl_before {
                            return self.err("line break after 'throw'");
                        }
                        let e = self.expression(false)?;
                        self.semicolon()?;
                        return Ok(Stmt::Throw(e, start as u32));
                    }
                    "try" => return self.try_statement(),
                    "debugger" => {
                        self.advance()?;
                        self.semicolon()?;
                        return Ok(Stmt::Debugger);
                    }
                    "function" => return self.err("function declaration not allowed in statement position"),
                    "class" => return self.err("class declaration not allowed in statement position"),
                    "import" if self.f.module || true => {
                        let next = self.peek()?;
                        if !matches!(next.tok, Tok::P("(") | Tok::P(".")) {
                            return self.err("import declaration only at the top level of a module");
                        }
                    }
                    "export" => return self.err("export declaration only at the top level of a module"),
                    "let" => {
                        let next = self.peek()?;
                        if matches!(next.tok, Tok::P("[")) {
                            return self.err("lexical declaration not allowed in statement position");
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        // Labelled statement?
        if matches!(self.tok.tok, Tok::Ident { .. }) && matches!(self.peek()?.tok, Tok::P(":")) {
            let name = match &self.tok.tok {
                Tok::Ident { name, .. } if !RESERVED.contains(&name.as_str()) || name == "await" => name.clone(),
                _ => String::new(),
            };
            if !name.is_empty() {
                let pos = self.tok.start;
                self.check_label(&name, pos)?;
                if self.labels.iter().any(|(n, _)| *n == name) {
                    return self.err("duplicate label");
                }
                self.advance()?;
                self.advance()?;
                let chain_start = chain.unwrap_or(self.labels.len());
                self.labels.push((name.clone(), false));
                let body = if self.is_kw("function") {
                    if body_position {
                        self.labels.pop();
                        return self.err("labelled function declaration in a statement body");
                    }
                    if self.f.strict {
                        self.labels.pop();
                        return self.err("labelled function declaration in strict mode");
                    }
                    // Annex B: labelled plain function declarations (not in loop bodies).
                    self.function_declaration(false, true)?
                } else {
                    self.label_chain = Some(chain_start);
                    self.body_position = body_position;
                    let s = self.statement();
                    self.label_chain = None;
                    s?
                };
                self.labels.pop();
                return Ok(Stmt::Labeled(name, Box::new(body)));
            }
        }
        // ExpressionStatement: lookahead ∉ { {, function, async function, class, let [ }.
        if self.is_kw("async") {
            let next = self.peek()?;
            if !next.nl_before && matches!(&next.tok, Tok::Ident { name, escaped: false } if name == "function") {
                return self.err("async function declaration not allowed in statement position");
            }
        }
        let e = self.expression(false)?;
        self.semicolon()?;
        Ok(Stmt::Expr(e, start as u32))
    }

    /// Body of if / with / labelled statements: Annex B lets non-strict code put a plain function declaration
    /// in an `if` body; everywhere else, a declaration is an error.
    fn sub_statement(&mut self) -> R<Stmt> {
        if self.is_kw("function") {
            return self.err("function declaration not allowed in statement position");
        }
        self.body_position = true;
        self.statement()
    }

    fn loop_body(&mut self, chain: Option<usize>) -> R<Stmt> {
        if let Some(c) = chain {
            for l in self.labels.iter_mut().skip(c) {
                l.1 = true;
            }
        }
        self.loop_depth += 1;
        self.breakable_depth += 1;
        if self.is_kw("function") {
            return self.err("function declaration not allowed in loop body");
        }
        self.body_position = true;
        let r = self.statement();
        self.loop_depth -= 1;
        self.breakable_depth -= 1;
        r
    }

    pub(crate) fn block_body(&mut self) -> R<Vec<Stmt>> {
        let mut body = Vec::new();
        while !self.is("}") {
            if self.tok.tok == Tok::Eof {
                return self.err("missing '}'");
            }
            body.push(self.statement_list_item()?);
        }
        self.advance()?;
        Ok(body)
    }

    fn if_statement(&mut self) -> R<Stmt> {
        let start = self.tok.start;
        self.advance()?;
        self.expect("(")?;
        let test = self.expression(false)?;
        self.expect(")")?;
        let cons = self.if_branch()?;
        let alt = if self.eat_kw("else")? { Some(Box::new(self.if_branch()?)) } else { None };
        Ok(Stmt::If(test, Box::new(cons), alt, start as u32))
    }

    fn if_branch(&mut self) -> R<Stmt> {
        if self.is_kw("function") && !self.f.strict {
            // Annex B.3.3: `if (x) function f() {}` acts like a block around the declaration.
            self.push_scope(false);
            let r = self.function_declaration(false, true);
            self.pop_scope();
            return Ok(Stmt::Block(vec![r?]));
        }
        self.sub_statement()
    }

    fn for_statement(&mut self, chain: Option<usize>) -> R<Stmt> {
        self.advance()?;
        let mut is_await = false;
        if self.is_kw("await") {
            if !self.f.is_async {
                return self.err("for await only in async functions");
            }
            self.advance()?;
            is_await = true;
        }
        self.expect("(")?;
        self.push_scope(false);
        let r = self.for_rest(chain, is_await);
        self.pop_scope();
        r
    }

    fn for_rest(&mut self, chain: Option<usize>, is_await: bool) -> R<Stmt> {
        let start = self.tok.start;
        let mut init: Option<ForInit> = None;
        // Declarations in the head.
        let decl_kind = if self.is_kw("var") {
            Some(VarKind::Var)
        } else if self.is_kw("const") {
            Some(VarKind::Const)
        } else if self.is_kw("let") {
            let next = self.peek()?;
            match &next.tok {
                Tok::P("[") | Tok::P("{") => Some(VarKind::Let),
                Tok::Ident { name, .. } if name != "in" && !(name == "of") => Some(VarKind::Let),
                Tok::Ident { name, .. } if name == "of" => {
                    // `for (let of x)` is not allowed; `for (let of = 1; ;)` is a declaration of `of`.
                    Some(VarKind::Let)
                }
                _ => None,
            }
        } else if self.is_kw("using") {
            let next = self.peek()?;
            match &next.tok {
                Tok::Ident { name, .. } if !next.nl_before && name != "in" && name != "of" => Some(VarKind::Using),
                Tok::Ident { name, .. } if !next.nl_before && name == "of" => {
                    // `for (using of ...)` is never a for-of declaration ([lookahead != using of]): `using` is an
                    // identifier there; only `for (using of = ...; ...)` declares `of`.
                    let save = self.lex.pos;
                    let _ = self.lex.next();
                    let third = self.lex.next();
                    self.lex.pos = save;
                    match third {
                        Ok(t) if matches!(t.tok, Tok::P("=") | Tok::P(";")) => Some(VarKind::Using),
                        _ => None,
                    }
                }
                _ => None,
            }
        } else if self.is_kw("await") && self.f.is_async && self.await_using_starts()? {
            Some(VarKind::AwaitUsing)
        } else {
            None
        };
        if let Some(kind) = decl_kind {
            if kind == VarKind::AwaitUsing {
                self.advance()?;
            }
            self.advance()?;
            let decl_pos = self.tok.start;
            let decls = self.var_declarations(kind, true)?;
            if decls.len() == 1 && (self.is_kw("of") || self.is_kw("in")) {
                let is_of = self.is_kw("of");
                let mut d = decls.into_iter().next().unwrap_or(VarDecl { target: Pattern::Ident(String::new()), init: None, pos: 0 });
                let annex_init = d.init.is_some() && !is_of;
                if let Some(_) = d.init {
                    // Annex B: `for (var x = 1 in obj)` in non-strict code with a simple binding.
                    let ok = !is_of && kind == VarKind::Var && !self.f.strict && matches!(d.target, Pattern::Ident(_));
                    if !ok {
                        return self.err_at("for-in/of declaration may not have an initializer", decl_pos);
                    }
                }
                if !is_of && matches!(kind, VarKind::Using | VarKind::AwaitUsing) {
                    return self.err("'using' not allowed in for-in");
                }
                if kind == VarKind::Let && is_of {
                    // fine
                }
                self.advance()?;
                let right = if is_of { self.assign(false)? } else { self.expression(false)? };
                self.expect(")")?;
                let body = self.loop_body(chain)?;
                // B.3.5: the initializer runs once, before the object expression.
                let pre = if annex_init { Some(Stmt::Var(VarKind::Var, alloc::vec![VarDecl { target: d.target.clone(), init: d.init.take(), pos: d.pos }])) } else { None };
                let head = ForHead::Var(kind, d.target);
                if let Some(pre) = pre {
                    return Ok(Stmt::Block(alloc::vec![pre, Stmt::ForIn { head, right, body: Box::new(body) }]));
                }
                return Ok(if is_of {
                    Stmt::ForOf { head, right, body: Box::new(body), is_await }
                } else {
                    if is_await {
                        return self.err_at("for await requires 'of'", start);
                    }
                    Stmt::ForIn { head, right, body: Box::new(body) }
                });
            }
            if is_await {
                return self.err_at("for await requires 'of'", start);
            }
            for d in &decls {
                if d.init.is_none() && (kind == VarKind::Const || matches!(kind, VarKind::Using | VarKind::AwaitUsing) || !matches!(d.target, Pattern::Ident(_))) {
                    return self.err_at("missing initializer", decl_pos);
                }
            }
            init = Some(ForInit::Var(kind, decls));
        } else if !self.is(";") {
            // Expression or assignment target.
            let starts_let = self.is_kw("let");
            let starts_async = self.is_kw("async") && !matches!(&self.tok.tok, Tok::Ident { escaped: true, .. });
            let e_start = self.tok.start;
            let cover_before = self.cover_init.len();
            self.cover_depth += 1;
            let e = self.expression(true);
            self.cover_depth -= 1;
            let e = e?;
            if self.is_kw("of") || self.is_kw("in") {
                let is_of = self.is_kw("of");
                if is_of && starts_let {
                    return self.err_at("'let' cannot start a for-of target", e_start);
                }
                if is_of && starts_async && matches!(e, Expr::Ident(ref n) if n == "async") && !is_await {
                    return self.err_at("'async' cannot start a for-of target", e_start);
                }
                let target = self.to_assign_target(e, true, e_start)?;
                self.cover_init.truncate(cover_before);
                self.advance()?;
                let right = if is_of { self.assign(false)? } else { self.expression(false)? };
                self.expect(")")?;
                let body = self.loop_body(chain)?;
                let head = ForHead::Target(target);
                return Ok(if is_of {
                    Stmt::ForOf { head, right, body: Box::new(body), is_await }
                } else {
                    if is_await {
                        return self.err_at("for await requires 'of'", start);
                    }
                    Stmt::ForIn { head, right, body: Box::new(body) }
                });
            }
            self.check_cover_init(cover_before)?;
            if is_await {
                return self.err_at("for await requires 'of'", start);
            }
            init = Some(ForInit::Expr(e));
        } else if is_await {
            return self.err_at("for await requires 'of'", start);
        }
        self.expect(";")?;
        let test = if self.is(";") { None } else { Some(self.expression(false)?) };
        self.expect(";")?;
        let update = if self.is(")") { None } else { Some(self.expression(false)?) };
        self.expect(")")?;
        let body = self.loop_body(chain)?;
        Ok(Stmt::For { init, test, update, body: Box::new(body) })
    }

    fn switch_statement(&mut self) -> R<Stmt> {
        self.advance()?;
        self.expect("(")?;
        let disc = self.expression(false)?;
        self.expect(")")?;
        self.expect("{")?;
        self.push_scope(false);
        self.breakable_depth += 1;
        let saved_switch = core::mem::replace(&mut self.switch_scope, self.scopes.len());
        let mut cases = Vec::new();
        let mut seen_default = false;
        let r: R<()> = (|| {
            while !self.is("}") {
                let test = if self.eat_kw("case")? {
                    Some(self.expression(false)?)
                } else if self.is_kw("default") {
                    if seen_default {
                        return self.err("more than one default clause");
                    }
                    seen_default = true;
                    self.advance()?;
                    None
                } else {
                    return self.err("expected 'case' or 'default'");
                };
                self.expect(":")?;
                let mut body = Vec::new();
                while !self.is("}") && !self.is_kw("case") && !self.is_kw("default") {
                    if self.tok.tok == Tok::Eof {
                        return self.err("missing '}'");
                    }
                    body.push(self.statement_list_item()?);
                }
                cases.push(Case { test, body });
            }
            self.advance()?;
            Ok(())
        })();
        self.breakable_depth -= 1;
        self.switch_scope = saved_switch;
        self.pop_scope();
        r?;
        Ok(Stmt::Switch(disc, cases))
    }

    fn try_statement(&mut self) -> R<Stmt> {
        self.advance()?;
        self.expect("{")?;
        self.push_scope(false);
        let block = self.block_body();
        self.pop_scope();
        let block = block?;
        let mut param = None;
        let mut handler = None;
        if self.eat_kw("catch")? {
            self.push_scope(false);
            let r: R<()> = (|| {
                if self.eat("(")? {
                    let pos = self.tok.start;
                    let p = self.binding_target()?;
                    let mut names = Vec::new();
                    bound_names_ref(&p, &mut names);
                    for (i, n) in names.iter().enumerate() {
                        if names[..i].contains(n) {
                            return self.err_at("duplicate catch parameter name", pos);
                        }
                    }
                    let kind = if matches!(p, Pattern::Ident(_)) { DeclKind::CatchSimple } else { DeclKind::CatchPattern };
                    self.declare_pattern(&p, kind, pos)?;
                    param = Some(p);
                    self.expect(")")?;
                }
                self.expect("{")?;
                handler = Some(self.block_body()?);
                Ok(())
            })();
            self.pop_scope();
            r?;
        }
        let finalizer = if self.eat_kw("finally")? {
            self.expect("{")?;
            self.push_scope(false);
            let b = self.block_body();
            self.pop_scope();
            Some(b?)
        } else {
            None
        };
        if handler.is_none() && finalizer.is_none() {
            return self.err("try without catch or finally");
        }
        Ok(Stmt::Try { block, param, handler, finalizer })
    }

    // ------------------------------------------------------------------ functions

    /// `function` / `async function` declarations. `annex_b` = in an if-body or label (plain functions only).
    fn function_declaration(&mut self, is_async: bool, annex_b: bool) -> R<Stmt> {
        let start = self.tok.start;
        if is_async {
            self.advance()?;
        }
        self.expect_kw("function")?;
        let is_gen = self.eat("*")?;
        if annex_b && (is_gen || is_async) {
            return self.err_at("only plain function declarations are allowed here", start);
        }
        let name_pos = self.tok.start;
        let name = self.binding_ident()?;
        let at_top = self.scopes.last().is_some_and(|s| s.is_function);
        let kind = if at_top && !self.f.module {
            DeclKind::TopFn
        } else if at_top && self.f.module && self.scopes.len() > 1 {
            DeclKind::TopFn
        } else if !self.f.strict && !is_gen && !is_async && !at_top {
            DeclKind::SloppyBlockFn
        } else {
            DeclKind::Lexical
        };
        self.declare(&name, kind, name_pos)?;
        let func = self.function_rest(Some(name), FnKind::Normal, is_async, is_gen, start, name_pos)?;
        Ok(Stmt::Function(func))
    }

    /// Everything after the name: `(params) { body }`. Checks the early errors of the function.
    pub(crate) fn function_rest(&mut self, name: Option<String>, kind: FnKind, is_async: bool, is_gen: bool, start: usize, name_pos: usize) -> R<Rc<Function>> {
        let outer = self.f;
        let mut f = Fctx {
            strict: outer.strict,
            is_async,
            is_generator: is_gen,
            in_function: true,
            super_prop: matches!(kind, FnKind::Method | FnKind::Getter | FnKind::Setter | FnKind::ClassConstructor | FnKind::DerivedConstructor),
            super_call: kind == FnKind::DerivedConstructor,
            new_target: true,
            no_arguments: false,
            static_block: false,
            module: outer.module,
            in_params: true,
        };
        if kind == FnKind::ClassConstructor || kind == FnKind::DerivedConstructor {
            f.strict = true;
        }
        self.f = f;
        let saved_labels = core::mem::take(&mut self.labels);
        let saved_loop = (self.loop_depth, self.breakable_depth);
        self.loop_depth = 0;
        self.breakable_depth = 0;
        let saved_cover = core::mem::replace(&mut self.cover_depth, 0);
        let saved_bare = self.bare_arrow.take();
        let ya = self.yield_await.len();
        let aw = self.await_ident.len();
        self.push_scope(true);
        let r = self.function_inner(name, kind, is_async, is_gen, start, name_pos);
        self.pop_scope();
        self.yield_await.truncate(ya);
        self.await_ident.truncate(aw);
        self.cover_depth = saved_cover;
        self.bare_arrow = saved_bare;
        self.labels = saved_labels;
        self.loop_depth = saved_loop.0;
        self.breakable_depth = saved_loop.1;
        self.f = outer;
        r
    }

    fn function_inner(&mut self, name: Option<String>, kind: FnKind, is_async: bool, is_gen: bool, start: usize, name_pos: usize) -> R<Rc<Function>> {
        self.expect("(")?;
        let params_start = self.tok.start;
        let (params, rest) = self.formal_params()?;
        self.expect(")")?;
        match kind {
            FnKind::Getter if !params.is_empty() || rest.is_some() => return self.err_at("getter must have no parameters", params_start),
            FnKind::Setter if params.len() != 1 || rest.is_some() => return self.err_at("setter must have exactly one parameter", params_start),
            _ => {}
        }
        self.f.in_params = false;
        let simple = rest.is_none() && params.iter().all(|p| p.init.is_none() && matches!(p.pattern, Pattern::Ident(_)));
        for p in &params {
            self.declare_pattern(&p.pattern, DeclKind::Param, params_start)?;
        }
        if let Some(r) = &rest {
            self.declare_pattern(r, DeclKind::Param, params_start)?;
        }
        self.expect("{")?;
        let mut body = Vec::new();
        let lazy = self.skip_body(kind)?;
        let became_strict = if lazy.is_some() { false } else { self.directives(&mut body)? };
        if became_strict && !simple {
            return self.err_at("\"use strict\" not allowed in a function with non-simple parameters", start);
        }
        while !self.is("}") {
            if self.tok.tok == Tok::Eof {
                return self.err("missing '}'");
            }
            body.push(self.statement_list_item()?);
        }
        let end = self.tok.end;
        self.advance()?;
        let strict = self.f.strict;
        let unique = strict || !simple || matches!(kind, FnKind::Arrow | FnKind::Method | FnKind::Getter | FnKind::Setter | FnKind::ClassConstructor | FnKind::DerivedConstructor);
        self.check_params(&params, &rest, unique, strict, params_start)?;
        if became_strict {
            if let Some(n) = &name {
                if n == "eval" || n == "arguments" || STRICT_RESERVED.contains(&n.as_str()) {
                    return self.err_at("invalid function name in strict mode", name_pos);
                }
            }
        }
        let f = Function { name, kind, is_async, is_generator: is_gen, params, rest, body, expression_body: false, strict, start, end, lazy, text: self.lex.src.clone() };
        if self.materialize && f.lazy.is_some() {
            return lazy_body_in(&f, true);
        }
        Ok(Rc::new(f))
    }

    /// The browser's own code (a prelude): the body of a plain function or method (its `{` just read) is only
    /// skipped, and read at the first call (`lazy_body`). Not when it begins with a directive (it could change
    /// the strictness), and not where the skipping stops (`Lexer::skip_body`): then it is read now.
    fn skip_body(&mut self, kind: FnKind) -> R<Option<LazyBody>> {
        if !self.lex.src.native.get() || !matches!(kind, FnKind::Normal | FnKind::Method | FnKind::Getter | FnKind::Setter) || self.is("}") || matches!(self.tok.tok, Tok::Str { .. } | Tok::Eof) {
            return Ok(None);
        }
        let (pos, after) = (self.tok.start, self.lex.pos);
        self.lex.pos = pos;
        let mut names = false;
        if self.lex.skip_body(self.f.strict, &mut names).is_none() {
            self.lex.pos = after;
            return Ok(None);
        }
        self.tok = self.lex.next()?;
        Ok(Some(LazyBody { pos, module: self.f.module, max_depth: self.max_depth, arrow: None }))
    }

    /// The body of an arrow function in the browser's own code (its `{` just read), as `skip_body` (part 363); also
    /// not when the body holds `arguments` or `eval`: the function around it must know of those.
    pub(crate) fn skip_arrow_body(&mut self) -> R<Option<LazyBody>> {
        if !self.lex.src.native.get() || self.is("}") || matches!(self.tok.tok, Tok::Str { .. } | Tok::Eof) {
            return Ok(None);
        }
        let (pos, after) = (self.tok.start, self.lex.pos);
        self.lex.pos = pos;
        let mut names = false;
        if self.lex.skip_body(self.f.strict, &mut names).is_none() || names {
            self.lex.pos = after;
            return Ok(None);
        }
        self.tok = self.lex.next()?;
        let f = &self.f;
        let arrow = Some(ArrowCtx { super_prop: f.super_prop, super_call: f.super_call, new_target: f.new_target, no_arguments: f.no_arguments });
        Ok(Some(LazyBody { pos, module: f.module, max_depth: self.max_depth, arrow }))
    }

    pub(crate) fn check_params(&self, params: &[Param], rest: &Option<Pattern>, unique: bool, strict: bool, pos: usize) -> R<()> {
        let mut names = Vec::new();
        for p in params {
            bound_names_ref(&p.pattern, &mut names);
        }
        if let Some(r) = rest {
            bound_names_ref(r, &mut names);
        }
        for (i, &n) in names.iter().enumerate() {
            if strict && (n == "eval" || n == "arguments" || STRICT_RESERVED.contains(&n)) {
                return self.err_at("invalid parameter name in strict mode", pos);
            }
            if unique && names[..i].contains(&n) {
                return self.err_at("duplicate parameter name", pos);
            }
        }
        Ok(())
    }

    /// FormalParameters (without the parentheses).
    pub(crate) fn formal_params(&mut self) -> R<(Vec<Param>, Option<Pattern>)> {
        let mut params = Vec::new();
        let mut rest = None;
        while !self.is(")") {
            if self.eat("...")? {
                rest = Some(self.binding_target()?);
                if self.is("=") {
                    return self.err("rest parameter may not have a default");
                }
                break;
            }
            let pattern = self.binding_target()?;
            let init = if self.eat("=")? { Some(self.assign(false)?) } else { None };
            params.push(Param { pattern, init });
            if !self.is(")") {
                self.expect(",")?;
            }
        }
        Ok((params, rest))
    }

    // ------------------------------------------------------------------ classes

    fn class_declaration(&mut self, default_export: bool) -> R<Stmt> {
        let start = self.tok.start;
        self.advance()?;
        let name = if default_export && (self.is_kw("extends") || self.is("{")) {
            None
        } else {
            let pos = self.tok.start;
            let saved = self.f.strict;
            self.f.strict = true;
            let n = self.binding_ident();
            self.f.strict = saved;
            let n = n?;
            self.declare(&n, DeclKind::Lexical, pos)?;
            Some(n)
        };
        let c = self.class_tail(name, start)?;
        Ok(Stmt::Class(c))
    }

    pub(crate) fn class_tail(&mut self, name: Option<String>, start: usize) -> R<Rc<Class>> {
        let saved = self.f.strict;
        self.f.strict = true;
        let r = self.class_tail_inner(name, start);
        self.f.strict = saved;
        r
    }

    fn class_tail_inner(&mut self, name: Option<String>, start: usize) -> R<Rc<Class>> {
        let heritage = if self.eat_kw("extends")? {
            let saved = self.bare_arrow.take();
            let h = self.lhs_expression();
            let arrow = core::mem::replace(&mut self.bare_arrow, saved);
            let h = h?;
            if arrow.is_some() {
                return self.err("arrow function as class heritage");
            }
            Some(Box::new(h))
        } else {
            None
        };
        self.expect("{")?;
        self.privates.push(PrivateScope::default());
        let r = self.class_body(heritage.is_some());
        let scope = self.privates.pop().unwrap_or_default();
        let (mut constructor, members) = r?;
        // Unresolved private names go to the enclosing class, or are an error.
        for (n, pos) in scope.used {
            if !scope.declared.iter().any(|(d, _, _)| *d == n) {
                match self.privates.last_mut() {
                    Some(outer) => outer.used.push((n, pos)),
                    None => return self.err_at("undeclared private name", pos),
                }
            }
        }
        let end = self.prev_end;
        // The source text of a class constructor is the whole class.
        if let Some(f) = constructor.as_mut().and_then(Rc::get_mut) {
            f.start = start;
            f.end = end;
        }
        Ok(Rc::new(Class { name, heritage, constructor, members, start, end, text: self.lex.src.clone() }))
    }

    fn class_body(&mut self, derived: bool) -> R<(Option<Rc<Function>>, Vec<ClassMember>)> {
        let mut constructor = None;
        let mut members = Vec::new();
        loop {
            if self.eat(";")? {
                continue;
            }
            if self.eat("}")? {
                break;
            }
            if self.tok.tok == Tok::Eof {
                return self.err("missing '}'");
            }
            let mut m_start = self.tok.start;
            let mut is_static = false;
            if self.is_kw("static") {
                let next = self.peek()?;
                if !matches!(next.tok, Tok::P("(") | Tok::P("=") | Tok::P(";") | Tok::P("}")) && !(next.nl_before && false) {
                    if matches!(next.tok, Tok::P("{")) {
                        self.advance()?;
                        let block = self.static_block(m_start)?;
                        members.push(ClassMember::StaticBlock(block));
                        continue;
                    }
                    self.advance()?;
                    is_static = true;
                    m_start = self.tok.start;
                }
            }
            let mut is_async = false;
            let mut is_gen = false;
            let mut kind = PropKind::Method;
            if self.is_kw("async") {
                let next = self.peek()?;
                if !next.nl_before && !matches!(next.tok, Tok::P("(") | Tok::P("=") | Tok::P(";") | Tok::P("}")) {
                    self.advance()?;
                    is_async = true;
                }
            }
            if self.eat("*")? {
                is_gen = true;
            }
            if !is_async && !is_gen && (self.is_kw("get") || self.is_kw("set")) {
                let next = self.peek()?;
                if !matches!(next.tok, Tok::P("(") | Tok::P("=") | Tok::P(";") | Tok::P("}") | Tok::P("*")) {
                    kind = if self.is_kw("get") { PropKind::Get } else { PropKind::Set };
                    self.advance()?;
                }
            }
            let mut accessor = false;
            if !is_async && !is_gen && kind == PropKind::Method && self.is_kw("accessor") {
                let next = self.peek()?;
                if !next.nl_before && !matches!(next.tok, Tok::P("(") | Tok::P("=") | Tok::P(";") | Tok::P("}")) {
                    self.advance()?;
                    accessor = true;
                }
            }
            let key_pos = self.tok.start;
            let key = self.class_key()?;
            let key_name: Option<String> = match &key {
                PropKey::Ident(s) => Some(s.clone()),
                PropKey::Str(s) => String::from_utf16(s).ok(),
                _ => None,
            };
            if let PropKey::Private(p) = &key {
                if p == "constructor" {
                    return self.err_at("#constructor is not allowed", key_pos);
                }
                let pk = match kind {
                    PropKind::Get => 1,
                    PropKind::Set => 2,
                    _ if accessor => 3,
                    _ => 0,
                };
                self.declare_private(p, pk, is_static, key_pos)?;
            }
            if self.is("(") && !accessor {
                // Method.
                let is_ctor = !is_static && key_name.as_deref() == Some("constructor");
                if is_ctor {
                    if kind != PropKind::Method || is_async || is_gen {
                        return self.err_at("class constructor may not be a special method", key_pos);
                    }
                    if constructor.is_some() {
                        return self.err_at("duplicate constructor", key_pos);
                    }
                }
                if is_static && key_name.as_deref() == Some("prototype") {
                    return self.err_at("static 'prototype' method", key_pos);
                }
                let fkind = if is_ctor {
                    if derived { FnKind::DerivedConstructor } else { FnKind::ClassConstructor }
                } else {
                    match kind {
                        PropKind::Get => FnKind::Getter,
                        PropKind::Set => FnKind::Setter,
                        _ => FnKind::Method,
                    }
                };
                let func = self.function_rest(None, fkind, is_async, is_gen, m_start, key_pos)?;
                if is_ctor {
                    constructor = Some(func);
                } else {
                    members.push(ClassMember::Method { key, kind, is_static, func });
                }
                continue;
            }
            if is_async || is_gen || kind != PropKind::Method {
                return self.err("expected '('");
            }
            // Field.
            if key_name.as_deref() == Some("constructor") {
                return self.err_at("class field named 'constructor'", key_pos);
            }
            if is_static && key_name.as_deref() == Some("prototype") {
                return self.err_at("static field named 'prototype'", key_pos);
            }
            let init = if self.is("=") {
                self.advance()?;
                Some(self.field_initializer(m_start)?)
            } else {
                None
            };
            self.semicolon()?;
            members.push(if accessor {
                ClassMember::Accessor { key, is_static, init, start: m_start, end: self.prev_end }
            } else {
                ClassMember::Field { key, is_static, init }
            });
        }
        Ok((constructor, members))
    }

    fn declare_private(&mut self, name: &str, kind: u8, is_static: bool, pos: usize) -> R<()> {
        let Some(scope) = self.privates.last_mut() else { return Ok(()) };
        for d in scope.declared.iter_mut() {
            if d.0 != name {
                continue;
            }
            let pair = (d.1 == 1 && kind == 2 || d.1 == 2 && kind == 1) && d.2 == is_static;
            if pair {
                d.1 = 3;
                return Ok(());
            }
            return Err(ParseError { msg: "duplicate private name".into(), pos, unsupported: false });
        }
        scope.declared.push((name.to_string(), kind, is_static));
        Ok(())
    }

    fn class_key(&mut self) -> R<PropKey> {
        if let Tok::Private(n) = &self.tok.tok {
            let n = n.clone();
            self.advance()?;
            return Ok(PropKey::Private(n));
        }
        self.property_key()
    }

    /// Context of a class field initializer or static block body.
    fn field_ctx(&self) -> Fctx {
        Fctx {
            strict: true,
            is_async: false,
            is_generator: false,
            in_function: false,
            super_prop: true,
            super_call: false,
            new_target: true,
            no_arguments: true,
            static_block: false,
            module: self.f.module,
            in_params: false,
        }
    }

    fn field_initializer(&mut self, start: usize) -> R<Rc<Function>> {
        let outer = self.f;
        self.f = self.field_ctx();
        self.push_scope(true);
        let r = self.assign(false);
        self.pop_scope();
        self.f = outer;
        let e = r?;
        let end = self.prev_end;
        Ok(Rc::new(Function {
            name: None,
            kind: FnKind::ClassField,
            is_async: false,
            is_generator: false,
            params: Vec::new(),
            rest: None,
            body: vec![Stmt::Return(Some(e), 0)],
            expression_body: true,
            strict: true,
            start,
            end,
            text: self.lex.src.clone(),
            lazy: None,
        }))
    }

    fn static_block(&mut self, start: usize) -> R<Rc<Function>> {
        self.expect("{")?;
        let outer = self.f;
        let mut f = self.field_ctx();
        f.static_block = true;
        self.f = f;
        let saved_labels = core::mem::take(&mut self.labels);
        let saved_loop = (self.loop_depth, self.breakable_depth);
        self.loop_depth = 0;
        self.breakable_depth = 0;
        self.push_scope(true);
        let r = self.block_body();
        self.pop_scope();
        self.labels = saved_labels;
        self.loop_depth = saved_loop.0;
        self.breakable_depth = saved_loop.1;
        self.f = outer;
        let body = r?;
        Ok(Rc::new(Function {
            name: None,
            kind: FnKind::ClassField,
            is_async: false,
            is_generator: false,
            params: Vec::new(),
            rest: None,
            body,
            expression_body: false,
            strict: true,
            start,
            end: self.prev_end,
            text: self.lex.src.clone(),
            lazy: None,
        }))
    }

    pub(crate) fn use_private(&mut self, name: &str, pos: usize) -> R<()> {
        match self.privates.last_mut() {
            Some(s) => {
                s.used.push((name.to_string(), pos));
                Ok(())
            }
            None => self.err_at("private name outside a class", pos),
        }
    }

    // ------------------------------------------------------------------ modules

    fn module_name(&mut self) -> R<ModuleName> {
        match &self.tok.tok {
            Tok::Str { value, .. } => {
                let v = value.clone();
                if String::from_utf16(&v).is_err() {
                    return self.err("module export name must be well-formed Unicode");
                }
                self.advance()?;
                Ok(ModuleName::Str(v))
            }
            Tok::Ident { name, .. } => {
                let n = name.clone();
                self.advance()?;
                Ok(ModuleName::Ident(n))
            }
            _ => self.err("expected name"),
        }
    }

    fn module_specifier(&mut self) -> R<Str16> {
        match &self.tok.tok {
            Tok::Str { value, .. } => {
                let v = value.clone();
                self.advance()?;
                Ok(v)
            }
            _ => self.err("expected module specifier string"),
        }
    }

    fn with_clause(&mut self) -> R<Vec<(ModuleName, Str16)>> {
        let mut attrs: Vec<(ModuleName, Str16)> = Vec::new();
        if !(self.is_kw("with")) {
            return Ok(attrs);
        }
        self.advance()?;
        self.expect("{")?;
        while !self.is("}") {
            let pos = self.tok.start;
            let key = self.module_name()?;
            self.expect(":")?;
            let v = self.module_specifier()?;
            let kstr: Vec<u16> = match &key {
                ModuleName::Ident(s) => s.encode_utf16().collect(),
                ModuleName::Str(s) => s.clone(),
            };
            if attrs.iter().any(|(k, _)| match k {
                ModuleName::Ident(s) => s.encode_utf16().collect::<Vec<u16>>() == kstr,
                ModuleName::Str(s) => *s == kstr,
            }) {
                return self.err_at("duplicate import attribute", pos);
            }
            attrs.push((key, v));
            if !self.is("}") {
                self.expect(",")?;
            }
        }
        self.advance()?;
        Ok(attrs)
    }

    fn import_decl(&mut self) -> R<Stmt> {
        self.advance()?; // import
        let mut d = ImportDecl { phase: 0, default: None, namespace: None, named: Vec::new(), specifier: Vec::new(), attributes: Vec::new() };
        if let Tok::Str { .. } = self.tok.tok {
            d.specifier = self.module_specifier()?;
            d.attributes = self.with_clause()?;
            self.semicolon()?;
            return Ok(Stmt::Import(Box::new(d)));
        }
        let mut need_more = true;
        if self.is_kw("defer") && matches!(self.peek()?.tok, Tok::P("*")) {
            // `import defer * as ns from "m"`
            self.advance()?;
            self.advance()?;
            self.expect_kw("as")?;
            let pos = self.tok.start;
            let n = self.binding_ident()?;
            self.declare(&n, DeclKind::Lexical, pos)?;
            d.phase = 1;
            d.namespace = Some(n);
            self.expect_kw("from")?;
            d.specifier = self.module_specifier()?;
            d.attributes = self.with_clause()?;
            self.semicolon()?;
            return Ok(Stmt::Import(Box::new(d)));
        }
        if self.is_kw("source") {
            // `import source x from "m"` (two-token lookahead: binding, then `from`).
            let save = self.lex.pos;
            let a = self.lex.next();
            let b = self.lex.next();
            self.lex.pos = save;
            if let (Ok(a), Ok(b)) = (a, b) {
                if matches!(a.tok, Tok::Ident { .. }) && matches!(&b.tok, Tok::Ident { name, escaped: false } if name == "from") {
                    self.advance()?;
                    let pos = self.tok.start;
                    let n = self.binding_ident()?;
                    self.declare(&n, DeclKind::Lexical, pos)?;
                    d.phase = 2;
                    d.default = Some(n);
                    self.expect_kw("from")?;
                    d.specifier = self.module_specifier()?;
                    d.attributes = self.with_clause()?;
                    self.semicolon()?;
                    return Ok(Stmt::Import(Box::new(d)));
                }
            }
        }
        if matches!(self.tok.tok, Tok::Ident { .. }) {
            let pos = self.tok.start;
            let n = self.binding_ident()?;
            self.declare(&n, DeclKind::Lexical, pos)?;
            d.default = Some(n);
            need_more = self.eat(",")?;
        }
        if need_more {
            if self.eat("*")? {
                self.expect_kw("as")?;
                let pos = self.tok.start;
                let n = self.binding_ident()?;
                self.declare(&n, DeclKind::Lexical, pos)?;
                d.namespace = Some(n);
            } else if self.eat("{")? {
                while !self.is("}") {
                    let pos = self.tok.start;
                    let is_str = matches!(self.tok.tok, Tok::Str { .. });
                    let imported = self.module_name()?;
                    let local = if self.eat_kw("as")? {
                        let pos = self.tok.start;
                        let n = self.binding_ident()?;
                        self.declare(&n, DeclKind::Lexical, pos)?;
                        n
                    } else {
                        if is_str {
                            return self.err_at("string import name needs 'as'", pos);
                        }
                        let ModuleName::Ident(n) = &imported else { return self.err_at("bad import", pos) };
                        let n = n.clone();
                        self.check_ident(&n, true, pos)?;
                        self.declare(&n, DeclKind::Lexical, pos)?;
                        n
                    };
                    d.named.push((imported, local));
                    if !self.is("}") {
                        self.expect(",")?;
                    }
                }
                self.advance()?;
            } else {
                return self.err("expected import clause");
            }
        }
        self.expect_kw("from")?;
        d.specifier = self.module_specifier()?;
        d.attributes = self.with_clause()?;
        self.semicolon()?;
        Ok(Stmt::Import(Box::new(d)))
    }

    fn add_export(&mut self, name: &ModuleName, pos: usize) -> R<()> {
        let s = match name {
            ModuleName::Ident(s) => s.clone(),
            ModuleName::Str(v) => String::from_utf16_lossy(v),
        };
        if self.exported.contains(&s) {
            return self.err_at("duplicate export name", pos);
        }
        self.exported.push(s);
        Ok(())
    }

    fn export_decl(&mut self) -> R<Stmt> {
        let start = self.tok.start;
        self.advance()?; // export
        if self.eat("*")? {
            let alias = if self.eat_kw("as")? {
                let pos = self.tok.start;
                let n = self.module_name()?;
                self.add_export(&n, pos)?;
                Some(n)
            } else {
                None
            };
            self.expect_kw("from")?;
            let from = self.module_specifier()?;
            let attributes = self.with_clause()?;
            self.semicolon()?;
            return Ok(Stmt::Export(Box::new(ExportDecl::All { alias, from, attributes })));
        }
        if self.is("{") {
            self.advance()?;
            let mut specs = Vec::new();
            let mut locals = Vec::new();
            while !self.is("}") {
                let pos = self.tok.start;
                let is_reserved = false;
                let local = self.module_name()?;
                let exported = if self.eat_kw("as")? {
                    let p = self.tok.start;
                    let n = self.module_name()?;
                    self.add_export(&n, p)?;
                    n
                } else {
                    self.add_export(&local, pos)?;
                    local.clone()
                };
                locals.push((local.clone(), pos, is_reserved));
                specs.push((local, exported));
                if !self.is("}") {
                    self.expect(",")?;
                }
            }
            self.advance()?;
            if self.eat_kw("from")? {
                let from = self.module_specifier()?;
                let attrs = self.with_clause()?;
                self.semicolon()?;
                return Ok(Stmt::Export(Box::new(ExportDecl::Named { specs, from: Some((from, attrs)) })));
            }
            for (l, pos, reserved) in locals {
                match l {
                    ModuleName::Str(_) => return self.err_at("string export name needs 'from'", pos),
                    ModuleName::Ident(n) => {
                        if reserved || RESERVED.contains(&n.as_str()) || STRICT_RESERVED.contains(&n.as_str()) {
                            return self.err_at("reserved word in export list", pos);
                        }
                        self.export_locals.push((n, pos));
                    }
                }
            }
            self.semicolon()?;
            return Ok(Stmt::Export(Box::new(ExportDecl::Named { specs, from: None })));
        }
        if self.is_kw("default") {
            let pos = self.tok.start;
            self.advance()?;
            self.add_export(&ModuleName::Ident("default".into()), pos)?;
            if self.is_kw("function") || self.is_kw("async") && {
                let n = self.peek()?;
                !n.nl_before && matches!(&n.tok, Tok::Ident { name, escaped: false } if name == "function")
            } {
                let fstart = self.tok.start;
                let is_async = self.eat_kw("async")?;
                self.expect_kw("function")?;
                let is_gen = self.eat("*")?;
                let name_pos = self.tok.start;
                let name = if self.is("(") {
                    None
                } else {
                    let n = self.binding_ident()?;
                    self.declare(&n, DeclKind::Lexical, name_pos)?;
                    Some(n)
                };
                if name.is_none() {
                    self.declare("*default*", DeclKind::Lexical, name_pos)?;
                }
                let func = self.function_rest(name, FnKind::Normal, is_async, is_gen, fstart, name_pos)?;
                return Ok(Stmt::Export(Box::new(ExportDecl::DefaultDecl(Stmt::Function(func)))));
            }
            if self.is_kw("class") {
                let s = self.class_declaration(true)?;
                return Ok(Stmt::Export(Box::new(ExportDecl::DefaultDecl(s))));
            }
            let e = self.assign(false)?;
            self.semicolon()?;
            return Ok(Stmt::Export(Box::new(ExportDecl::Default(e))));
        }
        // export var / let / const / function / class / async function
        let decl_start = self.tok.start;
        let ok = self.is_kw("var")
            || self.is_kw("let")
            || self.is_kw("const")
            || self.is_kw("function")
            || self.is_kw("class")
            || self.is_kw("async");
        if !ok {
            return self.err_at("unexpected token after export", start);
        }
        let names_before: usize = self.scopes.first().map(|s| s.names.len()).unwrap_or(0);
        let vt_before: usize = self.scopes.first().map(|s| s.var_through.len()).unwrap_or(0);
        let s = self.statement_list_item()?;
        let mut new_names: Vec<String> = Vec::new();
        match &s {
            Stmt::Var(_, decls) => {
                for d in decls {
                    bound_names(&d.target, &mut new_names);
                }
            }
            Stmt::Function(f) => new_names.extend(f.name.clone()),
            Stmt::Class(c) => new_names.extend(c.name.clone()),
            _ => return self.err_at("unexpected token after export", decl_start),
        }
        let _ = (names_before, vt_before);
        for n in new_names {
            self.add_export(&ModuleName::Ident(n), decl_start)?;
        }
        Ok(Stmt::Export(Box::new(ExportDecl::Decl(s))))
    }
}

/// BoundNames of a pattern.
/// The same, borrowed (no copies of the names).
pub(crate) fn bound_names_ref<'a>(p: &'a Pattern, out: &mut Vec<&'a str>) {
    match p {
        Pattern::Ident(n) => out.push(n),
        Pattern::Expr(_) => {}
        Pattern::Object { props, rest } => {
            for (_, t, _) in props {
                bound_names_ref(t, out);
            }
            if let Some(r) = rest {
                bound_names_ref(r, out);
            }
        }
        Pattern::Array { elems, rest } => {
            for (t, _) in elems.iter().flatten() {
                bound_names_ref(t, out);
            }
            if let Some(r) = rest {
                bound_names_ref(r, out);
            }
        }
    }
}

pub(crate) fn bound_names(p: &Pattern, out: &mut Vec<String>) {
    match p {
        Pattern::Ident(n) => out.push(n.clone()),
        Pattern::Expr(_) => {}
        Pattern::Object { props, rest } => {
            for (_, t, _) in props {
                bound_names(t, out);
            }
            if let Some(r) = rest {
                bound_names(r, out);
            }
        }
        Pattern::Array { elems, rest } => {
            for (t, _) in elems.iter().flatten() {
                bound_names(t, out);
            }
            if let Some(r) = rest {
                bound_names(r, out);
            }
        }
    }
}
