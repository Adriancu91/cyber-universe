//! The parser, part 2: expressions (ECMA-262 clause 13), arrow functions and destructuring patterns.

use crate::ast::*;
use crate::lexer::Tok;
use crate::parser::{DeclKind, Fctx, Parser, R};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;

fn is_arrow(e: &Expr) -> bool {
    matches!(e, Expr::Function(f) if f.kind == FnKind::Arrow)
}

fn binop(p: &str) -> Option<(BinOp, u8)> {
    Some(match p {
        "??" => (BinOp::Nullish, 1),
        "||" => (BinOp::Or, 2),
        "&&" => (BinOp::And, 3),
        "|" => (BinOp::BitOr, 4),
        "^" => (BinOp::BitXor, 5),
        "&" => (BinOp::BitAnd, 6),
        "==" => (BinOp::Eq, 7),
        "!=" => (BinOp::Ne, 7),
        "===" => (BinOp::StrictEq, 7),
        "!==" => (BinOp::StrictNe, 7),
        "<" => (BinOp::Lt, 8),
        ">" => (BinOp::Gt, 8),
        "<=" => (BinOp::Le, 8),
        ">=" => (BinOp::Ge, 8),
        "<<" => (BinOp::Shl, 9),
        ">>" => (BinOp::Shr, 9),
        ">>>" => (BinOp::UShr, 9),
        "+" => (BinOp::Add, 10),
        "-" => (BinOp::Sub, 10),
        "*" => (BinOp::Mul, 11),
        "/" => (BinOp::Div, 11),
        "%" => (BinOp::Mod, 11),
        "**" => (BinOp::Exp, 12),
        _ => return None,
    })
}

fn assign_op(p: &str) -> Option<Option<BinOp>> {
    Some(match p {
        "=" => None,
        "+=" => Some(BinOp::Add),
        "-=" => Some(BinOp::Sub),
        "*=" => Some(BinOp::Mul),
        "/=" => Some(BinOp::Div),
        "%=" => Some(BinOp::Mod),
        "**=" => Some(BinOp::Exp),
        "<<=" => Some(BinOp::Shl),
        ">>=" => Some(BinOp::Shr),
        ">>>=" => Some(BinOp::UShr),
        "&=" => Some(BinOp::BitAnd),
        "|=" => Some(BinOp::BitOr),
        "^=" => Some(BinOp::BitXor),
        "&&=" => Some(BinOp::And),
        "||=" => Some(BinOp::Or),
        "??=" => Some(BinOp::Nullish),
        _ => return None,
    })
}

impl Parser {
    /// Expression (comma-separated).
    pub(crate) fn expression(&mut self, no_in: bool) -> R<Expr> {
        let first = self.assign(no_in)?;
        if !self.is(",") {
            return Ok(first);
        }
        let mut list = vec![first];
        while self.eat(",")? {
            list.push(self.assign(no_in)?);
        }
        Ok(Expr::Seq(list))
    }

    /// AssignmentExpression.
    pub(crate) fn assign(&mut self, no_in: bool) -> R<Expr> {
        self.enter()?;
        let r = self.assign_inner(no_in);
        self.leave();
        r
    }

    fn assign_inner(&mut self, no_in: bool) -> R<Expr> {
        if self.f.is_generator && self.is_kw("yield") {
            return self.yield_expr(no_in);
        }
        let start = self.tok.start;
        let cover_before = self.cover_init.len();
        let saved_bare = core::mem::replace(&mut self.bare_arrow, None);
        let lhs = self.conditional(no_in);
        let bare = core::mem::replace(&mut self.bare_arrow, saved_bare);
        let lhs = lhs?;
        if let Some(arrow_start) = bare {
            if !(is_arrow(&lhs) && arrow_start == start) {
                return self.err_at("arrow function cannot be an operand", arrow_start);
            }
            if let Tok::P(p) = &self.tok.tok {
                if assign_op(p).is_some() {
                    return self.err("arrow function cannot be assigned to");
                }
            }
            return Ok(lhs);
        }
        let op = match &self.tok.tok {
            Tok::P(p) => assign_op(p),
            _ => None,
        };
        let Some(op) = op else {
            if self.cover_depth == 0 {
                self.check_cover_init(cover_before)?;
            }
            return Ok(lhs);
        };
        // `(x) = function () {}`: a parenthesized target is not an IdentifierRef, so no NamedEvaluation (13.15.2).
        let paren_ident = matches!(&lhs, Expr::Paren(_)) && {
            let mut inner = &lhs;
            while let Expr::Paren(i) = inner {
                inner = i;
            }
            matches!(inner, Expr::Ident(_))
        };
        let target = if op.is_none() && matches!(lhs, Expr::Object(_) | Expr::Array(_)) {
            let p = self.to_pattern(lhs, false, start)?;
            self.cover_init.truncate(cover_before);
            p
        } else {
            if self.cover_depth == 0 {
                self.check_cover_init(cover_before)?;
            }
            let logical = matches!(op, Some(BinOp::And) | Some(BinOp::Or) | Some(BinOp::Nullish));
            self.simple_target(lhs, !logical, start)?
        };
        self.advance()?;
        let value = self.assign(no_in)?;
        let value = if paren_ident { Expr::Seq(alloc::vec![value]) } else { value };
        Ok(Expr::Assign { op, target: Box::new(target), value: Box::new(value) })
    }

    pub(crate) fn check_cover_init(&self, before: usize) -> R<()> {
        if let Some(&pos) = self.cover_init.get(before) {
            return self.err_at("invalid shorthand property initializer or duplicate __proto__", pos);
        }
        Ok(())
    }

    /// A simple assignment target: identifier or member expression (call expressions in non-strict code
    /// for web compatibility: they throw at run time).
    pub(crate) fn simple_target(&mut self, e: Expr, allow_call: bool, pos: usize) -> R<Pattern> {
        match e {
            Expr::Ident(n) => {
                if self.f.strict && (n == "eval" || n == "arguments") {
                    return self.err_at("cannot assign to eval / arguments in strict mode", pos);
                }
                Ok(Pattern::Ident(n))
            }
            Expr::Member { optional: false, .. } | Expr::SuperMember(_) => Ok(Pattern::Expr(Box::new(e))),
            Expr::Call { .. } if allow_call && !self.f.strict => Ok(Pattern::Expr(Box::new(e))),
            Expr::Paren(inner) => match *inner {
                Expr::Ident(_) | Expr::Member { .. } | Expr::SuperMember(_) | Expr::Paren(_) => self.simple_target(*inner, false, pos),
                Expr::Call { .. } if allow_call && !self.f.strict => self.simple_target(*inner, true, pos),
                _ => self.err_at("invalid assignment target", pos),
            },
            _ => self.err_at("invalid assignment target", pos),
        }
    }

    /// Target of `for (x in / of ...)`.
    pub(crate) fn to_assign_target(&mut self, e: Expr, _for_head: bool, pos: usize) -> R<Pattern> {
        if matches!(e, Expr::Object(_) | Expr::Array(_)) {
            return self.to_pattern(e, false, pos);
        }
        self.simple_target(e, true, pos)
    }

    /// Turns a parsed expression into a destructuring pattern (assignment) or binding pattern (`binding`).
    pub(crate) fn to_pattern(&mut self, e: Expr, binding: bool, pos: usize) -> R<Pattern> {
        match e {
            Expr::Ident(n) => {
                if binding {
                    self.check_ident(&n, true, pos)?;
                } else if self.f.strict && (n == "eval" || n == "arguments") {
                    return self.err_at("cannot assign to eval / arguments in strict mode", pos);
                }
                Ok(Pattern::Ident(n))
            }
            Expr::Member { optional: false, .. } | Expr::SuperMember(_) if !binding => Ok(Pattern::Expr(Box::new(e))),
            Expr::Paren(inner) if !binding => match *inner {
                Expr::Ident(_) | Expr::Member { .. } | Expr::SuperMember(_) | Expr::Paren(_) => self.simple_target(*inner, false, pos),
                _ => self.err_at("invalid destructuring target", pos),
            },
            Expr::Array(items) => {
                let mut elems = Vec::new();
                let mut rest = None;
                let n = items.len();
                for (i, it) in items.into_iter().enumerate() {
                    match it {
                        None => elems.push(None),
                        Some(Arg::Expr(x)) => elems.push(Some(self.to_element(x, binding, pos)?)),
                        Some(Arg::Spread(x)) => {
                            if i + 1 != n {
                                return self.err_at("rest element must be last", pos);
                            }
                            if matches!(x, Expr::Assign { .. }) {
                                return self.err_at("rest element may not have a default", pos);
                            }
                            rest = Some(Box::new(self.to_pattern(x, binding, pos)?));
                        }
                    }
                }
                Ok(Pattern::Array { elems, rest })
            }
            Expr::Object(props) => {
                let mut out = Vec::new();
                let mut rest = None;
                let n = props.len();
                for (i, p) in props.into_iter().enumerate() {
                    match p {
                        ObjProp::Spread(x) => {
                            if i + 1 != n {
                                return self.err_at("rest property must be last", pos);
                            }
                            let ok = match &x {
                                Expr::Ident(_) => true,
                                Expr::Member { optional: false, .. } | Expr::SuperMember(_) => !binding,
                                Expr::Paren(inner) => !binding && matches!(**inner, Expr::Ident(_) | Expr::Member { .. }),
                                _ => false,
                            };
                            if !ok {
                                return self.err_at("invalid rest property", pos);
                            }
                            rest = Some(Box::new(self.to_pattern(x, binding, pos)?));
                        }
                        ObjProp::Prop { key, kind, value } => match kind {
                            PropKind::Init | PropKind::Proto => {
                                let (t, init) = self.to_element(value, binding, pos)?;
                                out.push((key, t, init));
                            }
                            PropKind::Shorthand => {
                                let (t, init) = self.to_element(value, binding, pos)?;
                                out.push((key, t, init));
                            }
                            _ => return self.err_at("invalid destructuring target", pos),
                        },
                    }
                }
                Ok(Pattern::Object { props: out, rest })
            }
            _ => self.err_at("invalid destructuring target", pos),
        }
    }

    /// One element of a pattern: a target with an optional default.
    fn to_element(&mut self, e: Expr, binding: bool, pos: usize) -> R<(Pattern, Option<Expr>)> {
        if let Expr::Assign { op: None, target, value } = e {
            if let Pattern::Ident(n) = &*target {
                if !binding && self.f.strict && (n == "eval" || n == "arguments") {
                    return self.err_at("cannot assign to eval / arguments in strict mode", pos);
                }
            }
            let t = if binding { self.validate_binding(*target, pos)? } else { *target };
            return Ok((t, Some(*value)));
        }
        Ok((self.to_pattern(e, binding, pos)?, None))
    }

    /// An already-converted assignment pattern used as a binding pattern: no member expressions allowed.
    fn validate_binding(&mut self, p: Pattern, pos: usize) -> R<Pattern> {
        match p {
            Pattern::Ident(n) => {
                self.check_ident(&n, true, pos)?;
                Ok(Pattern::Ident(n))
            }
            Pattern::Expr(_) => self.err_at("invalid binding pattern", pos),
            Pattern::Object { props, rest } => {
                let mut out = Vec::new();
                for (k, t, i) in props {
                    out.push((k, self.validate_binding(t, pos)?, i));
                }
                let rest = match rest {
                    Some(r) => Some(Box::new(self.validate_binding(*r, pos)?)),
                    None => None,
                };
                Ok(Pattern::Object { props: out, rest })
            }
            Pattern::Array { elems, rest } => {
                let mut out = Vec::new();
                for e in elems {
                    out.push(match e {
                        Some((t, i)) => Some((self.validate_binding(t, pos)?, i)),
                        None => None,
                    });
                }
                let rest = match rest {
                    Some(r) => Some(Box::new(self.validate_binding(*r, pos)?)),
                    None => None,
                };
                Ok(Pattern::Array { elems: out, rest })
            }
        }
    }

    fn yield_expr(&mut self, no_in: bool) -> R<Expr> {
        if self.f.in_params {
            return self.err("yield expression in formal parameters");
        }
        self.yield_await.push(self.tok.start);
        self.advance()?;
        if self.tok.nl_before {
            return Ok(Expr::Yield { arg: None, delegate: false });
        }
        if self.eat("*")? {
            let a = self.assign(no_in)?;
            return Ok(Expr::Yield { arg: Some(Box::new(a)), delegate: true });
        }
        let ends = match &self.tok.tok {
            Tok::Eof => true,
            Tok::P(p) => matches!(*p, ")" | "]" | "}" | "," | ";" | ":" | "=>" | "?") || assign_op(p).is_some() && *p != "/=" || (binop(p).is_some() && *p != "/" && *p != "+" && *p != "-"),
            Tok::Ident { name, escaped: false } => name == "in" || name == "of" && false || name == "instanceof",
            _ => false,
        };
        if ends {
            return Ok(Expr::Yield { arg: None, delegate: false });
        }
        let a = self.assign(no_in)?;
        Ok(Expr::Yield { arg: Some(Box::new(a)), delegate: false })
    }

    fn conditional(&mut self, no_in: bool) -> R<Expr> {
        let test = self.binary(0, no_in)?;
        if self.bare_arrow.is_some() || !self.is("?") {
            return Ok(test);
        }
        self.advance()?;
        let cons = self.assign(false)?;
        self.expect(":")?;
        let alt = self.assign(no_in)?;
        Ok(Expr::Cond(Box::new(test), Box::new(cons), Box::new(alt)))
    }

    /// Binary operators by precedence climbing; `min` is the lowest precedence accepted.
    fn binary(&mut self, min: u8, no_in: bool) -> R<Expr> {
        let mut left = if let Tok::Private(name) = &self.tok.tok {
            // `#x in obj`
            let name = name.clone();
            let pos = self.tok.start;
            let next = self.peek()?;
            if min > 8 || no_in || !matches!(&next.tok, Tok::Ident { name, escaped: false } if name == "in") {
                return self.err("unexpected private name");
            }
            self.use_private(&name, pos)?;
            self.advance()?;
            self.advance()?;
            let right = self.binary(9, no_in)?;
            Expr::PrivateIn(name, Box::new(right))
        } else {
            self.unary()?
        };
        loop {
            if self.bare_arrow.is_some() {
                return Ok(left);
            }
            let (op, prec) = match &self.tok.tok {
                Tok::P(p) => match binop(p) {
                    Some(x) => x,
                    None => break,
                },
                Tok::Ident { name, escaped: false } if name == "instanceof" => (BinOp::InstanceOf, 8),
                Tok::Ident { name, escaped: false } if name == "in" && !no_in => (BinOp::In, 8),
                _ => break,
            };
            if prec < min || prec == 0 {
                break;
            }
            if op == BinOp::Exp && matches!(left, Expr::Unary(..) | Expr::Await(_)) {
                return self.err("unary expression before '**' needs parentheses");
            }
            self.advance()?;
            // `**` is right-associative.
            let right = if op == BinOp::Exp { self.binary(prec, no_in)? } else { self.binary(prec + 1, no_in)? };
            if self.bare_arrow.is_some() {
                return self.err("arrow function cannot be an operand");
            }
            match op {
                BinOp::Nullish => {
                    if matches!(left, Expr::Binary(BinOp::And | BinOp::Or, ..)) || matches!(right, Expr::Binary(BinOp::And | BinOp::Or, ..)) {
                        return self.err("cannot mix ?? with && or || without parentheses");
                    }
                }
                BinOp::And | BinOp::Or => {
                    if matches!(left, Expr::Binary(BinOp::Nullish, ..)) || matches!(right, Expr::Binary(BinOp::Nullish, ..)) {
                        return self.err("cannot mix ?? with && or || without parentheses");
                    }
                }
                _ => {}
            }
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> R<Expr> {
        self.enter()?;
        let r = self.unary_inner();
        self.leave();
        r
    }

    fn unary_inner(&mut self) -> R<Expr> {
        let pos = self.tok.start;
        let op = match &self.tok.tok {
            Tok::P("!") => Some(UnaryOp::Not),
            Tok::P("~") => Some(UnaryOp::BitNot),
            Tok::P("+") => Some(UnaryOp::Plus),
            Tok::P("-") => Some(UnaryOp::Neg),
            Tok::Ident { name, escaped: false } => match name.as_str() {
                "typeof" => Some(UnaryOp::TypeOf),
                "void" => Some(UnaryOp::Void),
                "delete" => Some(UnaryOp::Delete),
                _ => None,
            },
            _ => None,
        };
        if let Some(op) = op {
            self.advance()?;
            let arg = self.unary()?;
            if self.bare_arrow.is_some() {
                return self.err_at("arrow function cannot be an operand", pos);
            }
            if op == UnaryOp::Delete {
                let mut inner = &arg;
                while let Expr::Paren(i) = inner {
                    inner = i;
                }
                if self.f.strict && matches!(inner, Expr::Ident(_)) {
                    return self.err_at("delete of an unqualified identifier in strict mode", pos);
                }
                if matches!(inner, Expr::Member { prop: MemberProp::Private(_), .. }) {
                    return self.err_at("private fields cannot be deleted", pos);
                }
                if let Expr::OptChain(c) = inner {
                    if matches!(**c, Expr::Member { prop: MemberProp::Private(_), .. }) {
                        return self.err_at("private fields cannot be deleted", pos);
                    }
                }
            }
            return Ok(Expr::Unary(op, Box::new(arg)));
        }
        if self.is_kw("await") && (self.f.is_async || self.f.static_block) {
            if self.f.static_block && !self.f.is_async {
                return self.err("'await' not allowed in a class static block");
            }
            if self.f.in_params {
                return self.err("await expression in formal parameters");
            }
            self.yield_await.push(pos);
            self.advance()?;
            let arg = self.unary()?;
            return Ok(Expr::Await(Box::new(arg)));
        }
        if self.is("++") || self.is("--") {
            let inc = self.is("++");
            self.advance()?;
            let tpos = self.tok.start;
            let arg = self.unary()?;
            if self.bare_arrow.is_some() {
                return self.err_at("arrow function cannot be an operand", pos);
            }
            let t = self.simple_target(arg, true, tpos)?;
            let target = match t {
                Pattern::Ident(n) => Expr::Ident(n),
                Pattern::Expr(e) => *e,
                _ => return self.err_at("invalid update target", tpos),
            };
            return Ok(Expr::Update { inc, prefix: true, target: Box::new(target) });
        }
        let e = self.lhs_expression()?;
        if self.bare_arrow.is_none() && (self.is("++") || self.is("--")) && !self.tok.nl_before {
            let inc = self.is("++");
            let t = self.simple_target(e, true, pos)?;
            self.advance()?;
            let target = match t {
                Pattern::Ident(n) => Expr::Ident(n),
                Pattern::Expr(e) => *e,
                _ => return self.err_at("invalid update target", pos),
            };
            return Ok(Expr::Update { inc, prefix: false, target: Box::new(target) });
        }
        Ok(e)
    }

    /// LeftHandSideExpression: new / call / member chains, optional chains, tagged templates.
    pub(crate) fn lhs_expression(&mut self) -> R<Expr> {
        let start = self.tok.start;
        let mut e = if self.is_kw("new") {
            self.new_expression()?
        } else if self.is_kw("super") {
            self.super_expression()?
        } else if self.is_kw("import") {
            self.import_expression()?
        } else {
            self.primary()?
        };
        if self.bare_arrow.is_some() {
            return Ok(e);
        }
        let mut in_chain = false;
        loop {
            match &self.tok.tok {
                Tok::P(".") => {
                    self.advance()?;
                    e = self.member_name(e, false)?;
                }
                Tok::P("?.") => {
                    if matches!(e, Expr::SuperCall(_)) && false {
                        return self.err("unexpected '?.'");
                    }
                    self.advance()?;
                    in_chain = true;
                    if self.is("(") {
                        let args = self.arguments()?;
                        e = Expr::Call { pos: call_place(&e, start), callee: Box::new(e), args, optional: true };
                    } else if self.eat("[")? {
                        let at = self.tok.start as u32;
                        let p = self.expression(false)?;
                        self.expect("]")?;
                        e = Expr::Member { obj: Box::new(e), prop: MemberProp::Computed(Box::new(p)), optional: true, pos: at };
                    } else if matches!(self.tok.tok, Tok::Template { .. }) {
                        return self.err("tagged template in optional chain");
                    } else {
                        e = self.member_name(e, true)?;
                    }
                }
                Tok::P("[") => {
                    self.advance()?;
                    let at = self.tok.start as u32;
                    let p = self.expression(false)?;
                    self.expect("]")?;
                    e = Expr::Member { obj: Box::new(e), prop: MemberProp::Computed(Box::new(p)), optional: false, pos: at };
                }
                Tok::P("(") => {
                    let args = self.arguments()?;
                    e = Expr::Call { pos: call_place(&e, start), callee: Box::new(e), args, optional: false };
                }
                Tok::Template { .. } => {
                    if in_chain {
                        return self.err("tagged template in optional chain");
                    }
                    let t = self.template(true)?;
                    e = Expr::Tagged(Box::new(e), Rc::new(t));
                }
                _ => break,
            }
        }
        Ok(if in_chain { Expr::OptChain(Box::new(e)) } else { e })
    }

    fn member_name(&mut self, obj: Expr, optional: bool) -> R<Expr> {
        match &self.tok.tok {
            Tok::Private(n) => {
                let n = n.clone();
                let pos = self.tok.start;
                self.use_private(&n, pos)?;
                self.advance()?;
                Ok(Expr::Member { obj: Box::new(obj), prop: MemberProp::Private(n), optional, pos: pos as u32 })
            }
            Tok::Ident { .. } => {
                let pos = self.tok.start as u32;
                let n = self.ident_name()?;
                Ok(Expr::Member { obj: Box::new(obj), prop: MemberProp::Name(n), optional, pos })
            }
            _ => self.err("expected property name"),
        }
    }

    fn arguments(&mut self) -> R<Vec<Arg>> {
        self.expect("(")?;
        let mut args = Vec::new();
        while !self.is(")") {
            if self.eat("...")? {
                let e = self.assign(false)?;
                // A spread followed by a comma is wrapped in a one-element sequence (same value): it can no
                // longer become a rest parameter.
                args.push(Arg::Spread(if self.is(",") { Expr::Seq(vec![e]) } else { e }));
            } else {
                args.push(Arg::Expr(self.assign(false)?));
            }
            if !self.is(")") {
                self.expect(",")?;
            }
        }
        self.advance()?;
        Ok(args)
    }

    fn new_expression(&mut self) -> R<Expr> {
        let pos = self.tok.start;
        self.advance()?; // new
        if self.is(".") {
            self.advance()?;
            if !self.is_kw("target") {
                return self.err("expected new.target");
            }
            if !self.f.new_target {
                return self.err_at("new.target outside a function", pos);
            }
            self.advance()?;
            return Ok(Expr::NewTarget);
        }
        self.enter()?;
        let callee = if self.is_kw("new") {
            self.new_expression()
        } else if self.is_kw("super") {
            self.super_expression()
        } else if self.is_kw("import") {
            let next = self.peek()?;
            if matches!(next.tok, Tok::P("(")) {
                self.leave();
                return self.err("cannot use new with import()");
            }
            let e = self.import_expression();
            if matches!(e, Ok(Expr::ImportPhaseCall(..))) {
                self.leave();
                return self.err("cannot use new with an import call");
            }
            e
        } else {
            self.primary()
        };
        self.leave();
        let mut callee = callee?;
        if self.bare_arrow.is_some() {
            return self.err_at("arrow function cannot be an operand", pos);
        }
        loop {
            match &self.tok.tok {
                Tok::P(".") => {
                    self.advance()?;
                    callee = self.member_name(callee, false)?;
                }
                Tok::P("[") => {
                    self.advance()?;
                    let at = self.tok.start as u32;
                    let p = self.expression(false)?;
                    self.expect("]")?;
                    callee = Expr::Member { obj: Box::new(callee), prop: MemberProp::Computed(Box::new(p)), optional: false, pos: at };
                }
                Tok::Template { .. } => {
                    let t = self.template(true)?;
                    callee = Expr::Tagged(Box::new(callee), Rc::new(t));
                }
                Tok::P("?.") => return self.err("optional chain in new expression"),
                _ => break,
            }
        }
        let args = if self.is("(") { self.arguments()? } else { Vec::new() };
        Ok(Expr::New(Box::new(callee), args, pos as u32))
    }

    fn super_expression(&mut self) -> R<Expr> {
        let pos = self.tok.start;
        self.advance()?;
        match &self.tok.tok {
            Tok::P("(") => {
                if !self.f.super_call {
                    return self.err_at("super() is only valid in derived class constructors", pos);
                }
                let args = self.arguments()?;
                Ok(Expr::SuperCall(args))
            }
            Tok::P(".") | Tok::P("[") => {
                if !self.f.super_prop {
                    return self.err_at("'super' keyword unexpected here", pos);
                }
                if self.eat(".")? {
                    if let Tok::Private(_) = self.tok.tok {
                        return self.err("super.#private is not allowed");
                    }
                    let n = self.ident_name()?;
                    Ok(Expr::SuperMember(MemberProp::Name(n)))
                } else {
                    self.advance()?;
                    let p = self.expression(false)?;
                    self.expect("]")?;
                    Ok(Expr::SuperMember(MemberProp::Computed(Box::new(p))))
                }
            }
            _ => self.err_at("'super' keyword unexpected here", pos),
        }
    }

    fn import_expression(&mut self) -> R<Expr> {
        let pos = self.tok.start;
        self.advance()?; // import
        if self.eat(".")? {
            if self.is_kw("defer") || self.is_kw("source") {
                let phase = if self.is_kw("defer") { 1 } else { 2 };
                self.advance()?;
                if !self.is("(") {
                    return self.err("expected '(' after import phase");
                }
                self.advance()?;
                if self.is(")") || self.is("...") {
                    return self.err("import phase call needs one argument");
                }
                let spec = self.assign(false)?;
                self.expect(")")?;
                return Ok(Expr::ImportPhaseCall(phase, Box::new(spec)));
            }
            if !self.is_kw("meta") {
                return self.err("expected import.meta");
            }
            if !self.f.module {
                return self.err_at("import.meta is only valid in modules", pos);
            }
            self.advance()?;
            return Ok(Expr::ImportMeta);
        }
        if !self.is("(") {
            return self.err_at("unexpected 'import'", pos);
        }
        self.advance()?;
        if self.is(")") || self.is("...") {
            return self.err("import() needs one or two arguments");
        }
        let spec = self.assign(false)?;
        let mut opts = None;
        if self.eat(",")? && !self.is(")") {
            if self.is("...") {
                return self.err("spread not allowed in import()");
            }
            opts = Some(Box::new(self.assign(false)?));
            self.eat(",")?;
        }
        self.expect(")")?;
        Ok(Expr::ImportCall(Box::new(spec), opts))
    }

    // ------------------------------------------------------------------ primary expressions

    fn primary(&mut self) -> R<Expr> {
        let pos = self.tok.start;
        match &self.tok.tok {
            &Tok::Num { value, legacy } => {
                if legacy && self.f.strict {
                    return self.err("legacy octal literal in strict mode");
                }
                self.advance()?;
                Ok(Expr::Num(value))
            }
            Tok::BigInt(_) => match self.advance()?.tok {
                Tok::BigInt(s) => Ok(Expr::BigInt(s)),
                _ => self.err_at("unexpected token", pos),
            },
            &Tok::Str { legacy_escape, .. } => {
                if legacy_escape && self.f.strict {
                    return self.err("octal escape in strict mode");
                }
                match self.advance()?.tok {
                    Tok::Str { value, .. } => Ok(Expr::Str(value)),
                    _ => self.err_at("unexpected token", pos),
                }
            }
            Tok::Template { .. } => Ok(Expr::Template(Box::new(self.template(false)?))),
            Tok::P("/") | Tok::P("/=") => {
                let t = self.lex.rescan_regex(pos, self.tok.nl_before)?;
                let next = self.lex.next()?;
                self.prev_end = t.end;
                self.tok = next;
                let Tok::Regex { body, flags } = t.tok else { return self.err_at("bad regular expression", pos) };
                if !crate::regexp::valid_flags(&flags) {
                    return self.err_at("invalid regular expression flags", pos);
                }
                let cps: Vec<u32> = char::decode_utf16(body.iter().copied()).map(|r| r.map_or_else(|e| e.unpaired_surrogate() as u32, |c| c as u32)).collect();
                match crate::regexp::parse(&cps, &flags) {
                    Ok(_) => {}
                    Err(crate::regexp::RegexError::Syntax(m)) => return self.err_at(m, pos),
                    Err(crate::regexp::RegexError::TooDeep) => return self.unsup("regular expression nested too deeply"),
                }
                Ok(Expr::Regex { body, flags })
            }
            Tok::P("(") => self.paren_or_arrow(),
            Tok::P("[") => self.array_literal(),
            Tok::P("{") => self.object_literal(),
            Tok::Ident { name, escaped } => {
                let name = if *escaped { "" } else { primary_word(name) };
                {
                    match name {
                        "this" => {
                            self.advance()?;
                            return Ok(Expr::This);
                        }
                        "null" => {
                            self.advance()?;
                            return Ok(Expr::Null);
                        }
                        "true" | "false" => {
                            self.advance()?;
                            return Ok(Expr::Bool(name == "true"));
                        }
                        "function" => return self.function_expression(false, pos),
                        "class" => {
                            self.advance()?;
                            let name = if self.is_kw("extends") || self.is("{") {
                                None
                            } else {
                                let saved = self.f.strict;
                                self.f.strict = true;
                                let n = self.binding_ident();
                                self.f.strict = saved;
                                Some(n?)
                            };
                            let c = self.class_tail(name, pos)?;
                            return Ok(Expr::Class(c));
                        }
                        "async" => {
                            let next = self.peek()?;
                            if !next.nl_before {
                                if matches!(&next.tok, Tok::Ident { name, escaped: false } if name == "function") {
                                    self.advance()?;
                                    return self.function_expression(true, pos);
                                }
                                if matches!(next.tok, Tok::Ident { .. }) && self.async_ident_arrow()? {
                                    // `async x => ...`
                                    self.advance()?;
                                    let ppos = self.tok.start;
                                    let pname = self.ident_name()?;
                                    if !self.is("=>") || self.tok.nl_before {
                                        return self.err("expected '=>'");
                                    }
                                    let outer_async = self.f.is_async;
                                    self.f.is_async = true;
                                    let r = self.check_ident(&pname, true, ppos);
                                    self.f.is_async = outer_async;
                                    r?;
                                    self.advance()?;
                                    let params = vec![Param { pattern: Pattern::Ident(pname), init: None }];
                                    return self.arrow_body(params, None, true, pos, false);
                                }
                                if matches!(next.tok, Tok::P("(")) {
                                    return self.async_call_or_arrow(pos);
                                }
                            }
                        }
                        "let" if self.f.strict => return self.err("'let' is reserved in strict mode"),
                        _ => {}
                    }
                }
                let name = self.checked_ident(false)?;
                if self.is("=>") && !self.tok.nl_before {
                    // `x => ...`
                    if self.f.strict && (name == "eval" || name == "arguments") {
                        return self.err_at("invalid parameter name", pos);
                    }
                    self.advance()?;
                    let params = vec![Param { pattern: Pattern::Ident(name), init: None }];
                    return self.arrow_body(params, None, false, pos, false);
                }
                Ok(Expr::Ident(name))
            }
            Tok::Private(_) => self.err("unexpected private name"),
            Tok::Eof => self.err("unexpected end of input"),
            _ => self.err("unexpected token"),
        }
    }

    /// After `async`: is it `async x =>` (identifier then `=>` on the same line)?
    fn async_ident_arrow(&mut self) -> R<bool> {
        let save = self.lex.pos;
        let a = self.lex.next();
        let b = self.lex.next();
        self.lex.pos = save;
        Ok(matches!((a, b), (Ok(_), Ok(b)) if matches!(b.tok, Tok::P("=>")) && !b.nl_before))
    }

    fn function_expression(&mut self, is_async: bool, start: usize) -> R<Expr> {
        self.expect_kw("function")?;
        let is_gen = self.eat("*")?;
        let name_pos = self.tok.start;
        let name = if self.is("(") {
            None
        } else {
            // The name of a function expression is bound in the function's own context.
            let saved = self.f;
            self.f.is_generator = is_gen;
            self.f.is_async = is_async;
            self.f.static_block = false;
            self.f.module = saved.module;
            let n = self.binding_ident();
            self.f = saved;
            Some(n?)
        };
        let f = self.function_rest(name, FnKind::Normal, is_async, is_gen, start, name_pos)?;
        Ok(Expr::Function(f))
    }

    /// `async ( ... )`: a call of a function named `async`, or the head of an async arrow function.
    fn async_call_or_arrow(&mut self, start: usize) -> R<Expr> {
        self.advance()?; // async
        let ya = self.yield_await.len();
        let aw = self.await_ident.len();
        let cover_before = self.cover_init.len();
        self.cover_depth += 1;
        let r = self.arguments();
        self.cover_depth -= 1;
        let args = r?;
        if self.is("=>") && !self.tok.nl_before {
            if self.yield_await.len() > ya || self.await_ident.len() > aw {
                return self.err_at("await / yield in async arrow parameters", start);
            }
            let mut items = Vec::new();
            let mut rest = None;
            let n = args.len();
            for (i, a) in args.into_iter().enumerate() {
                match a {
                    Arg::Expr(e) => items.push(e),
                    Arg::Spread(e) => {
                        if i + 1 != n {
                            return self.err_at("rest parameter must be last", start);
                        }
                        rest = Some(e);
                    }
                }
            }
            let outer_async = self.f.is_async;
            self.f.is_async = true;
            let r = self.cover_to_params(items, rest, start);
            self.f.is_async = outer_async;
            let (params, rest) = r?;
            self.cover_init.truncate(cover_before);
            self.advance()?;
            return self.arrow_body(params, rest, true, start, false);
        }
        Ok(Expr::Call { callee: Box::new(Expr::Ident("async".into())), args, optional: false, pos: self.tok.start as u32 })
    }

    fn cover_to_params(&mut self, items: Vec<Expr>, rest: Option<Expr>, pos: usize) -> R<(Vec<Param>, Option<Pattern>)> {
        let mut params = Vec::new();
        for it in items {
            match it {
                Expr::Assign { op: None, target, value } => {
                    let p = self.validate_binding(*target, pos)?;
                    params.push(Param { pattern: p, init: Some(*value) });
                }
                other => {
                    let p = self.to_pattern(other, true, pos)?;
                    params.push(Param { pattern: p, init: None });
                }
            }
        }
        let rest = match rest {
            Some(Expr::Assign { .. }) => return self.err_at("rest parameter may not have a default", pos),
            Some(e) => Some(self.to_pattern(e, true, pos)?),
            None => None,
        };
        Ok((params, rest))
    }

    /// `( ... )`: a parenthesized expression or the parameters of an arrow function.
    fn paren_or_arrow(&mut self) -> R<Expr> {
        let start = self.tok.start;
        self.advance()?;
        let ya = self.yield_await.len();
        let aw = self.await_ident.len();
        let cover_before = self.cover_init.len();
        self.cover_depth += 1;
        let mut items = Vec::new();
        let mut rest: Option<Pattern> = None;
        let mut trailing_comma = false;
        let r: R<()> = (|| {
            while !self.is(")") {
                if self.eat("...")? {
                    rest = Some(self.binding_target()?);
                    if !self.is(")") {
                        return self.err("rest parameter must be last");
                    }
                    break;
                }
                items.push(self.assign(false)?);
                if self.is(",") {
                    self.advance()?;
                    if self.is(")") {
                        trailing_comma = true;
                    }
                } else if !self.is(")") {
                    return self.err("expected ')'");
                }
            }
            Ok(())
        })();
        self.cover_depth -= 1;
        r?;
        self.expect(")")?;
        if self.is("=>") && !self.tok.nl_before {
            if self.yield_await.len() > ya {
                return self.err_at("yield / await expression in arrow parameters", start);
            }
            if self.f.is_async && self.await_ident.len() > aw {
                return self.err_at("'await' in arrow parameters", start);
            }
            let (params, _) = self.cover_to_params(items, None, start)?;
            self.cover_init.truncate(cover_before);
            self.advance()?;
            return self.arrow_body(params, rest, false, start, false);
        }
        if items.is_empty() || rest.is_some() || trailing_comma {
            return self.err_at("invalid parenthesized expression", start);
        }
        let inner = if items.len() == 1 { items.pop().unwrap_or(Expr::Null) } else { Expr::Seq(items) };
        Ok(Expr::Paren(Box::new(inner)))
    }

    /// Parses the body after `=>` and builds the arrow function.
    fn arrow_body(&mut self, params: Vec<Param>, rest: Option<Pattern>, is_async: bool, start: usize, no_in: bool) -> R<Expr> {
        let outer = self.f;
        self.f = Fctx {
            strict: outer.strict,
            is_async,
            is_generator: false,
            in_function: true,
            super_prop: outer.super_prop,
            super_call: outer.super_call,
            new_target: outer.new_target,
            no_arguments: outer.no_arguments,
            static_block: false,
            module: outer.module,
            in_params: false,
        };
        let saved_labels = core::mem::take(&mut self.labels);
        let saved_loop = (self.loop_depth, self.breakable_depth);
        let saved_cover = core::mem::replace(&mut self.cover_depth, 0);
        let ya = self.yield_await.len();
        let aw = self.await_ident.len();
        self.loop_depth = 0;
        self.breakable_depth = 0;
        self.push_scope(true);
        let r = self.arrow_body_inner(params, rest, is_async, start, no_in);
        self.pop_scope();
        self.yield_await.truncate(ya);
        self.await_ident.truncate(aw);
        self.cover_depth = saved_cover;
        self.labels = saved_labels;
        self.loop_depth = saved_loop.0;
        self.breakable_depth = saved_loop.1;
        self.f = outer;
        let f = r?;
        self.bare_arrow = Some(start);
        Ok(Expr::Function(f))
    }

    fn arrow_body_inner(&mut self, params: Vec<Param>, rest: Option<Pattern>, is_async: bool, start: usize, no_in: bool) -> R<Rc<Function>> {
        let simple = rest.is_none() && params.iter().all(|p| p.init.is_none() && matches!(p.pattern, Pattern::Ident(_)));
        for p in &params {
            self.declare_pattern(&p.pattern, DeclKind::Param, start)?;
        }
        if let Some(r) = &rest {
            self.declare_pattern(r, DeclKind::Param, start)?;
        }
        let mut body = Vec::new();
        let expression_body;
        let mut lazy = None;
        if self.is("{") {
            self.advance()?;
            lazy = self.skip_arrow_body()?;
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
            self.advance()?;
            expression_body = false;
        } else {
            let pos = self.tok.start as u32;
            let e = self.assign(no_in)?;
            body.push(Stmt::Return(Some(e), pos));
            expression_body = true;
        }
        let strict = self.f.strict;
        self.check_params(&params, &rest, true, strict, start)?;
        let end = self.prev_end;
        let f = Function { name: None, kind: FnKind::Arrow, is_async, is_generator: false, params, rest, body, expression_body, strict, start, end, lazy, text: self.lex.src.clone() };
        if self.materialize && f.lazy.is_some() {
            return crate::parser::lazy_body_in(&f, true);
        }
        Ok(Rc::new(f))
    }

    fn array_literal(&mut self) -> R<Expr> {
        self.advance()?;
        self.cover_depth += 1;
        let mut elems = Vec::new();
        let r: R<()> = (|| {
            loop {
                if self.eat("]")? {
                    break;
                }
                if self.is(",") {
                    self.advance()?;
                    elems.push(None);
                    continue;
                }
                let el = if self.eat("...")? {
                    let e = self.assign(false)?;
                    // Spread then comma: wrapped so it cannot become a rest element (same value).
                    Arg::Spread(if self.is(",") { Expr::Seq(vec![e]) } else { e })
                } else {
                    Arg::Expr(self.assign(false)?)
                };
                elems.push(Some(el));
                if !self.is("]") {
                    self.expect(",")?;
                }
            }
            Ok(())
        })();
        self.cover_depth -= 1;
        r?;
        Ok(Expr::Array(elems))
    }

    pub(crate) fn property_key(&mut self) -> R<PropKey> {
        let pos = self.tok.start;
        Ok(match &self.tok.tok {
            Tok::Ident { .. } => PropKey::Ident(self.ident_name()?),
            &Tok::Str { legacy_escape, .. } => {
                if legacy_escape && self.f.strict {
                    return self.err("octal escape in strict mode");
                }
                match self.advance()?.tok {
                    Tok::Str { value, .. } => PropKey::Str(value),
                    _ => return self.err_at("expected property name", pos),
                }
            }
            &Tok::Num { value, legacy } => {
                if legacy && self.f.strict {
                    return self.err("legacy octal literal in strict mode");
                }
                self.advance()?;
                PropKey::Num(value)
            }
            Tok::BigInt(_) => match self.advance()?.tok {
                Tok::BigInt(s) => PropKey::BigInt(s),
                _ => return self.err_at("expected property name", pos),
            },
            Tok::P("[") => {
                self.advance()?;
                let saved = core::mem::replace(&mut self.cover_depth, 0);
                let e = self.assign(false);
                self.cover_depth = saved;
                let e = e?;
                self.expect("]")?;
                PropKey::Computed(Box::new(e))
            }
            _ => return self.err("expected property name"),
        })
    }

    fn object_literal(&mut self) -> R<Expr> {
        self.advance()?;
        self.cover_depth += 1;
        let mut props = Vec::new();
        let mut proto_seen = false;
        let r: R<()> = (|| {
            loop {
                if self.eat("}")? {
                    break;
                }
                if self.eat("...")? {
                    let e = self.assign(false)?;
                    props.push(ObjProp::Spread(if self.is(",") { Expr::Seq(vec![e]) } else { e }));
                } else {
                    let p = self.object_property(&mut proto_seen)?;
                    props.push(p);
                }
                if !self.is("}") {
                    self.expect(",")?;
                }
            }
            Ok(())
        })();
        self.cover_depth -= 1;
        r?;
        Ok(Expr::Object(props))
    }

    fn object_property(&mut self, proto_seen: &mut bool) -> R<ObjProp> {
        let start = self.tok.start;
        let mut is_async = false;
        let mut is_gen = false;
        let mut kind = PropKind::Init;
        if self.is_kw("async") {
            let next = self.peek()?;
            if !next.nl_before && !matches!(next.tok, Tok::P("(") | Tok::P(":") | Tok::P(",") | Tok::P("}") | Tok::P("=")) {
                self.advance()?;
                is_async = true;
            }
        }
        if self.eat("*")? {
            is_gen = true;
        }
        if !is_async && !is_gen && (self.is_kw("get") || self.is_kw("set")) {
            let next = self.peek()?;
            if !matches!(next.tok, Tok::P("(") | Tok::P(":") | Tok::P(",") | Tok::P("}") | Tok::P("=")) {
                kind = if self.is_kw("get") { PropKind::Get } else { PropKind::Set };
                self.advance()?;
            }
        }
        let key_pos = self.tok.start;
        let key_tok_is_ident = matches!(self.tok.tok, Tok::Ident { .. });
        let key = self.property_key()?;
        if self.is("(") {
            let fkind = match kind {
                PropKind::Get => FnKind::Getter,
                PropKind::Set => FnKind::Setter,
                _ => FnKind::Method,
            };
            let saved = core::mem::replace(&mut self.cover_depth, 0);
            let f = self.function_rest(None, fkind, is_async, is_gen, start, key_pos);
            self.cover_depth = saved;
            let f = f?;
            let pk = if kind == PropKind::Init { PropKind::Method } else { kind };
            // Methods make the object invalid as a destructuring pattern (checked in to_pattern).
            return Ok(ObjProp::Prop { key, kind: pk, value: Expr::Function(f) });
        }
        if is_async || is_gen || kind != PropKind::Init {
            return self.err("expected '('");
        }
        if self.eat(":")? {
            let value = self.assign(false)?;
            let is_proto = match &key {
                PropKey::Ident(n) => n == "__proto__",
                PropKey::Str(s) => *s == "__proto__".encode_utf16().collect::<Vec<u16>>(),
                _ => false,
            };
            if is_proto {
                if *proto_seen {
                    // Allowed only if the object becomes a destructuring pattern.
                    self.cover_init.push(key_pos);
                }
                *proto_seen = true;
                return Ok(ObjProp::Prop { key, kind: PropKind::Proto, value });
            }
            return Ok(ObjProp::Prop { key, kind: PropKind::Init, value });
        }
        // Shorthand `{ a }` or CoverInitializedName `{ a = 1 }`.
        let PropKey::Ident(name) = &key else { return self.err("expected ':'") };
        if !key_tok_is_ident {
            return self.err("expected ':'");
        }
        let name = name.clone();
        self.check_ident(&name, false, key_pos)?;
        if self.f.strict && false {
            return self.err("unreachable");
        }
        if self.is("=") {
            self.cover_init.push(key_pos);
            self.advance()?;
            let init = self.assign(false)?;
            let value = Expr::Assign { op: None, target: Box::new(Pattern::Ident(name)), value: Box::new(init) };
            return Ok(ObjProp::Prop { key, kind: PropKind::Shorthand, value });
        }
        Ok(ObjProp::Prop { key, kind: PropKind::Shorthand, value: Expr::Ident(name) })
    }

    /// A template literal; the current token is its first piece.
    pub(crate) fn template(&mut self, tagged: bool) -> R<TemplateLit> {
        let mut t = TemplateLit { cooked: Vec::new(), raw: Vec::new(), exprs: Vec::new() };
        loop {
            let Tok::Template { cooked, raw, tail } = self.tok.tok.clone() else { return self.err("expected template") };
            if cooked.is_none() && !tagged {
                return self.err("invalid escape sequence in template");
            }
            t.cooked.push(cooked);
            t.raw.push(raw);
            if tail {
                self.advance()?;
                return Ok(t);
            }
            self.advance()?;
            let saved = core::mem::replace(&mut self.cover_depth, 0);
            let e = self.expression(false);
            self.cover_depth = saved;
            t.exprs.push(e?);
            if !self.is("}") {
                return self.err("expected '}' in template");
            }
            let start = self.tok.start;
            let piece = self.lex.rescan_template(start)?;
            self.tok = piece;
        }
    }
}

/// Where errors place a call: at the name of the method, or at the beginning of the expression.
fn call_place(callee: &Expr, start: usize) -> u32 {
    match callee {
        Expr::Member { pos, .. } => *pos,
        _ => start as u32,
    }
}

/// The words `primary` treats apart, as static text ("" for any other word).
fn primary_word(name: &str) -> &'static str {
    match name {
        "this" => "this",
        "null" => "null",
        "true" => "true",
        "false" => "false",
        "function" => "function",
        "class" => "class",
        "async" => "async",
        "let" => "let",
        _ => "",
    }
}
