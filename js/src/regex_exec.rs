//! The regular expression matcher (ECMA-262 22.2.2): the parsed pattern (`regexp.rs`) is compiled to a small
//! program and run by a backtracking machine with its own stack (no recursion on the host stack except for
//! lookarounds, whose nesting the parser bounds). Positions are code unit indices into the UTF-16 input; in
//! u / v mode a character is a code point (a surrogate pair counts as one).

use crate::regexp::{Class, ClassItem, Node, Pattern, SetOp, MOD_I, MOD_M, MOD_S};
use crate::vm::{Res, Vm};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

const NONE: usize = usize::MAX;
const MAX_STACK: usize = 20_000_000;

#[derive(Clone, Debug)]
enum I {
    Char { c: u32, icase: bool, back: bool },
    Any { dotall: bool, back: bool },
    Class { idx: u32, icase: bool, back: bool },
    Start { multi: bool },
    End { multi: bool },
    WordB { neg: bool, icase: bool },
    Split { first: u32, second: u32 },
    Jmp(u32),
    Save(u32),
    CounterInit(u32),
    Rep { c: u32, min: u64, max: u64, greedy: bool, iter: u32, exit: u32 },
    RepIter { c: u32, cap_from: u32, cap_to: u32, body: u32 },
    RepEnd { c: u32, min: u64, head: u32 },
    BackRef { refs: u32, icase: bool, back: bool },
    Look { negative: bool, start: u32, end: u32 },
    LookEnd,
    Match,
}

const FOLDS: usize = crate::casefold_table::CASE_FOLD.len();
/// Inverse of the simple case folding (fold, code point), sorted, for case-insensitive classes: one for all the expressions, made
/// when the engine is compiled.
#[allow(long_running_const_eval)]
static INV: [(u32, u32); FOLDS] = {
    let mut t = [(0, 0); FOLDS];
    let mut i = 0;
    // (Almost sorted already: each one goes back to its place.)
    while i < FOLDS {
        let (a, b) = crate::casefold_table::CASE_FOLD[i];
        let mut j = i;
        while j > 0 && (t[j - 1].0 > b || (t[j - 1].0 == b && t[j - 1].1 > a)) {
            t[j] = t[j - 1];
            j -= 1;
        }
        t[j] = (b, a);
        i += 1;
    }
    t
};

pub struct Prog {
    code: Vec<I>,
    classes: Vec<Class>,
    backrefs: Vec<Vec<u32>>,
    pub ncap: u32,
    ncounters: u32,
    unicode: bool,
    vmode: bool,
    /// Where a match may start, when that can be seen from the program (a speed-up only: `None` = anywhere).
    first: Option<First>,
}

/// The code units a match can start with: the ASCII ones in a bit set, all the others together in `other`; `zero` = a
/// path that starts with `^` (not multiline) can match at index 0 only.
#[derive(Clone, Debug)]
struct First {
    ascii: [u64; 2],
    other: bool,
    zero: bool,
}

impl First {
    fn may(&self, s: &[u16], pos: usize) -> bool {
        if pos == 0 && self.zero {
            return true;
        }
        match s.get(pos) {
            None => false,
            Some(&u) if u < 128 => self.ascii[(u >> 6) as usize] & (1u64 << (u & 63)) != 0,
            Some(_) => self.other,
        }
    }
}

#[derive(Debug)]
pub enum CompileError {
    Unsupported(String),
}

struct Cx {
    icase: bool,
    multi: bool,
    dotall: bool,
    back: bool,
}

struct Compiler<'a> {
    p: &'a Pattern,
    code: Vec<I>,
    classes: Vec<Class>,
    backrefs: Vec<Vec<u32>>,
    counters: u32,
    unicode: bool,
    vmode: bool,
}

fn group_range(n: &Node, lo: &mut u32, hi: &mut u32) {
    match n {
        Node::Group { index, body, .. } => {
            if let Some(i) = index {
                *lo = (*lo).min(*i);
                *hi = (*hi).max(*i + 1);
            }
            group_range(body, lo, hi);
        }
        Node::Look { body, .. } => group_range(body, lo, hi),
        Node::Repeat { body, .. } => group_range(body, lo, hi),
        Node::Seq(v) | Node::Alt(v) => v.iter().for_each(|x| group_range(x, lo, hi)),
        _ => {}
    }
}

impl Compiler<'_> {
    fn pc(&self) -> u32 {
        self.code.len() as u32
    }
    fn emit(&mut self, i: I) -> u32 {
        self.code.push(i);
        self.pc() - 1
    }
    fn patch(&mut self, at: u32, i: I) {
        if let Some(x) = self.code.get_mut(at as usize) {
            *x = i;
        }
    }

    fn node(&mut self, n: &Node, cx: &Cx) -> Result<(), CompileError> {
        match n {
            Node::Empty => {}
            Node::Char(c) => {
                self.emit(I::Char { c: *c, icase: cx.icase, back: cx.back });
            }
            Node::Dot => {
                self.emit(I::Any { dotall: cx.dotall, back: cx.back });
            }
            Node::Class(cl) => self.class(cl, cx)?,
            Node::Start => {
                self.emit(I::Start { multi: cx.multi });
            }
            Node::End => {
                self.emit(I::End { multi: cx.multi });
            }
            Node::WordBoundary(neg) => {
                self.emit(I::WordB { neg: !*neg, icase: cx.icase && self.unicode });
            }
            Node::Look { behind, negative, body } => {
                let at = self.emit(I::LookEnd);
                let c2 = Cx { back: *behind, ..*cx };
                self.node(body, &c2)?;
                self.emit(I::LookEnd);
                let end = self.pc();
                self.patch(at, I::Look { negative: *negative, start: at + 1, end });
            }
            Node::Group { index, body, add, remove, .. } => {
                let mut c2 = Cx { ..*cx };
                for (bit, f) in [(MOD_I, 0), (MOD_M, 1), (MOD_S, 2)] {
                    let v = if add & bit != 0 {
                        Some(true)
                    } else if remove & bit != 0 {
                        Some(false)
                    } else {
                        None
                    };
                    if let Some(v) = v {
                        match f {
                            0 => c2.icase = v,
                            1 => c2.multi = v,
                            _ => c2.dotall = v,
                        }
                    }
                }
                match index {
                    Some(i) => {
                        let (open, close) = if cx.back { (2 * i + 1, 2 * i) } else { (2 * i, 2 * i + 1) };
                        self.emit(I::Save(open));
                        self.node(body, &c2)?;
                        self.emit(I::Save(close));
                    }
                    None => self.node(body, &c2)?,
                }
            }
            Node::BackRef(i) => {
                self.backrefs.push(vec![*i]);
                let r = self.backrefs.len() as u32 - 1;
                self.emit(I::BackRef { refs: r, icase: cx.icase, back: cx.back });
            }
            Node::NamedBackRef(name) => {
                let idx: Vec<u32> = self
                    .p
                    .group_names
                    .iter()
                    .enumerate()
                    .filter(|(_, g)| g.as_deref() == Some(name.as_str()))
                    .map(|(i, _)| i as u32 + 1)
                    .collect();
                self.backrefs.push(idx);
                let r = self.backrefs.len() as u32 - 1;
                self.emit(I::BackRef { refs: r, icase: cx.icase, back: cx.back });
            }
            Node::Seq(v) => {
                if cx.back {
                    for x in v.iter().rev() {
                        self.node(x, cx)?;
                    }
                } else {
                    for x in v {
                        self.node(x, cx)?;
                    }
                }
            }
            Node::Alt(v) => self.alt(v.iter().collect(), cx)?,
            Node::Repeat { body, min, max, greedy } => {
                let c = self.counters;
                self.counters += 1;
                let (mut lo, mut hi) = (u32::MAX, 0);
                group_range(body, &mut lo, &mut hi);
                if lo == u32::MAX {
                    lo = 0;
                    hi = 0;
                }
                self.emit(I::CounterInit(c));
                let head = self.emit(I::Jmp(0));
                let iter = self.emit(I::RepIter { c, cap_from: lo, cap_to: hi, body: 0 });
                let body_pc = self.pc();
                self.node(body, cx)?;
                self.emit(I::RepEnd { c, min: *min, head });
                let exit = self.pc();
                self.patch(head, I::Rep { c, min: *min, max: max.unwrap_or(u64::MAX), greedy: *greedy, iter, exit });
                self.patch(iter, I::RepIter { c, cap_from: lo, cap_to: hi, body: body_pc });
            }
        }
        Ok(())
    }

    /// Alternatives in order: Split(first, next) … Jmp(end).
    fn alt(&mut self, v: Vec<&Node>, cx: &Cx) -> Result<(), CompileError> {
        let mut jumps = Vec::new();
        for (k, x) in v.iter().enumerate() {
            if k + 1 < v.len() {
                let sp = self.emit(I::Split { first: 0, second: 0 });
                self.node(x, cx)?;
                jumps.push(self.emit(I::Jmp(0)));
                let next = self.pc();
                self.patch(sp, I::Split { first: sp + 1, second: next });
            } else {
                self.node(x, cx)?;
            }
        }
        let end = self.pc();
        for j in jumps {
            self.patch(j, I::Jmp(end));
        }
        Ok(())
    }

    fn class(&mut self, cl: &Class, cx: &Cx) -> Result<(), CompileError> {
        let mut resolved = resolve_class(cl)?;
        if self.vmode && cx.icase {
            fold_strings(&mut resolved);
        }
        let cl = &resolved;
        if self.vmode && has_strings(cl) {
            // A class of strings: the longest strings first, then single characters, then the empty string.
            let mut strs: Vec<Vec<u32>> = Vec::new();
            collect_strings(cl, &mut strs);
            strs.retain(|s| s.len() != 1 && class_has_string(cl, s));
            strs.sort_by(|a, b| b.len().cmp(&a.len()));
            strs.dedup();
            let has_empty = strs.iter().any(|s| s.is_empty());
            strs.retain(|s| !s.is_empty());
            let mut nodes: Vec<Node> = strs.into_iter().map(|s| Node::Seq(s.into_iter().map(Node::Char).collect())).collect();
            self.classes.push(cl.clone());
            let idx = self.classes.len() as u32 - 1;
            // the single-character part as its own alternative
            let mut alts: Vec<&Node> = nodes.iter().collect();
            let marker = Node::Empty;
            alts.push(&marker);
            let empty = Node::Empty;
            if has_empty {
                alts.push(&empty);
            }
            // compile manually so the marker becomes the class instruction
            let mut jumps = Vec::new();
            let n = alts.len();
            for (k, x) in alts.iter().enumerate() {
                let last = k + 1 == n;
                let sp = if last { None } else { Some(self.emit(I::Split { first: 0, second: 0 })) };
                if core::ptr::eq(*x, &marker) {
                    self.emit(I::Class { idx, icase: cx.icase, back: cx.back });
                } else {
                    self.node(x, cx)?;
                }
                if let Some(sp) = sp {
                    jumps.push(self.emit(I::Jmp(0)));
                    let next = self.pc();
                    self.patch(sp, I::Split { first: sp + 1, second: next });
                }
            }
            let end = self.pc();
            for j in jumps {
                self.patch(j, I::Jmp(end));
            }
            nodes.clear();
            return Ok(());
        }
        self.classes.push(cl.clone());
        let idx = self.classes.len() as u32 - 1;
        self.emit(I::Class { idx, icase: cx.icase, back: cx.back });
        Ok(())
    }
}

fn prop_index(key: &str) -> Option<u16> {
    let t = crate::unicode_props::KEYS;
    t.binary_search_by(|p| p.0.cmp(key)).ok().map(|i| t[i].1)
}

/// Replaces `\p{..}` items by their tables (properties of strings by their sequences too).
fn resolve_class(cl: &Class) -> Result<Class, CompileError> {
    let mut items = Vec::with_capacity(cl.items.len());
    for it in &cl.items {
        items.push(match it {
            ClassItem::Property { name, value, negated } => {
                let neg = *negated;
                let found = match value {
                    Some(v) => {
                        let prefix = match name.as_str() {
                            "General_Category" | "gc" => "gc",
                            "Script" | "sc" => "sc",
                            _ => "scx",
                        };
                        prop_index(&alloc::format!("{prefix}:{v}")).map(|idx| ClassItem::Table { idx, negated: neg })
                    }
                    None => {
                        if let Some(idx) = prop_index(&alloc::format!("gc:{name}")).or_else(|| prop_index(&alloc::format!("bin:{name}"))) {
                            Some(ClassItem::Table { idx, negated: neg })
                        } else if let Some(idx) = prop_index(&alloc::format!("str:{name}")) {
                            let seqs: Vec<Vec<u32>> = crate::unicode_props::STRINGS
                                .iter()
                                .find(|(n, _)| *n == name.as_str())
                                .map(|(_, v)| v.iter().map(|s| s.to_vec()).collect())
                                .unwrap_or_default();
                            Some(ClassItem::Nested(alloc::boxed::Box::new(Class {
                                negated: false,
                                op: SetOp::Union,
                                items: vec![ClassItem::Table { idx, negated: false }, ClassItem::Strings(seqs)],
                            })))
                        } else {
                            None
                        }
                    }
                };
                match found {
                    Some(x) => x,
                    None => return Err(CompileError::Unsupported(alloc::format!("Unicode property \\p{{{name}}}"))),
                }
            }
            ClassItem::Nested(c) => ClassItem::Nested(alloc::boxed::Box::new(resolve_class(c)?)),
            other => other.clone(),
        });
    }
    Ok(Class { negated: cl.negated, op: cl.op, items })
}

fn table_contains(idx: u16, c: u32) -> bool {
    let Some(t) = crate::unicode_props::TABLES.get(idx as usize) else { return false };
    // flat [lo, hi, lo, hi ...]: find the last lo <= c
    let n = t.len() / 2;
    let (mut lo, mut hi) = (0usize, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if t[2 * mid] <= c {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo > 0 && c <= t[2 * (lo - 1) + 1]
}

fn has_strings(cl: &Class) -> bool {
    cl.items.iter().any(|it| match it {
        ClassItem::Strings(v) => v.iter().any(|s| s.len() != 1),
        ClassItem::Nested(c) => has_strings(c),
        _ => false,
    })
}

fn collect_strings(cl: &Class, out: &mut Vec<Vec<u32>>) {
    for it in &cl.items {
        match it {
            ClassItem::Strings(v) => out.extend(v.iter().cloned()),
            ClassItem::Nested(c) => collect_strings(c, out),
            _ => {}
        }
    }
}

fn item_has_string(it: &ClassItem, s: &[u32]) -> bool {
    match it {
        ClassItem::Strings(v) => v.iter().any(|x| x.as_slice() == s),
        ClassItem::Nested(c) => class_has_string(c, s),
        _ => s.len() == 1 && item_contains(it, s[0], false),
    }
}

fn class_has_string(cl: &Class, s: &[u32]) -> bool {
    let r = match cl.op {
        SetOp::Union => cl.items.iter().any(|it| item_has_string(it, s)),
        SetOp::Intersection => cl.items.iter().all(|it| item_has_string(it, s)),
        SetOp::Subtraction => {
            cl.items.first().is_some_and(|f| item_has_string(f, s)) && !cl.items.iter().skip(1).any(|it| item_has_string(it, s))
        }
    };
    if s.len() == 1 && cl.negated { !r } else { r }
}

fn is_line_term(c: u32) -> bool {
    matches!(c, 0x0A | 0x0D | 0x2028 | 0x2029)
}

fn is_space(c: u32) -> bool {
    char::from_u32(c).is_some_and(|ch| crate::lexer::is_whitespace(ch) || crate::lexer::is_line_terminator(ch))
}

fn is_word_basic(c: u32) -> bool {
    matches!(c, 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | 0x5F)
}

/// `extra`: u / v mode with ignoreCase (ſ and the Kelvin sign fold into word characters).
fn is_word(c: u32, extra: bool) -> bool {
    is_word_basic(c) || (extra && (c == 0x17F || c == 0x212A))
}

fn item_contains(it: &ClassItem, c: u32, word_extra: bool) -> bool {
    match it {
        ClassItem::Char(x) => *x == c,
        ClassItem::Range(a, b) => *a <= c && c <= *b,
        ClassItem::Digit(neg) => (0x30..=0x39).contains(&c) != *neg,
        ClassItem::Word(neg) => is_word(c, word_extra) != *neg,
        ClassItem::Space(neg) => is_space(c) != *neg,
        ClassItem::Property { .. } => false,
        ClassItem::Table { idx, negated } => table_contains(*idx, c) != *negated,
        ClassItem::Nested(cl) => class_contains(cl, c, word_extra),
        ClassItem::Strings(v) => v.iter().any(|s| s.len() == 1 && s[0] == c),
    }
}

fn class_contains(cl: &Class, c: u32, word_extra: bool) -> bool {
    class_items(cl, c, word_extra) != cl.negated
}

/// Membership ignoring the class's own negation.
fn class_items(cl: &Class, c: u32, word_extra: bool) -> bool {
    match cl.op {
        SetOp::Union => cl.items.iter().any(|it| item_contains(it, c, word_extra)),
        SetOp::Intersection => cl.items.iter().all(|it| item_contains(it, c, word_extra)),
        SetOp::Subtraction => {
            cl.items.first().is_some_and(|f| item_contains(f, c, word_extra)) && !cl.items.iter().skip(1).any(|it| item_contains(it, c, word_extra))
        }
    }
}

/// v mode with ignoreCase: the sets are folded first (MaybeSimpleCaseFolding), complements and set operations
/// come after. `cands` = a folded character and everything that folds to it.
fn folded_items(cl: &Class, cands: &[u32]) -> bool {
    let has = |it: &ClassItem| {
        let any = |f: &dyn Fn(u32) -> bool| cands.iter().any(|c| f(*c));
        match it {
            ClassItem::Digit(neg) => any(&|c| (0x30..=0x39).contains(&c)) != *neg,
            ClassItem::Word(neg) => any(&is_word_basic) != *neg,
            ClassItem::Space(neg) => any(&is_space) != *neg,
            ClassItem::Table { idx, negated } => any(&|c| table_contains(*idx, c)) != *negated,
            ClassItem::Nested(cl) => folded_items(cl, cands) != cl.negated,
            it => any(&|c| item_contains(it, c, false)),
        }
    };
    match cl.op {
        SetOp::Union => cl.items.iter().any(has),
        SetOp::Intersection => cl.items.iter().all(has),
        SetOp::Subtraction => cl.items.first().is_some_and(has) && !cl.items.iter().skip(1).any(has),
    }
}

/// Every string of a class folded (v mode with ignoreCase).
fn fold_strings(cl: &mut Class) {
    for it in &mut cl.items {
        match it {
            ClassItem::Strings(v) => v.iter_mut().flatten().for_each(|c| *c = simple_fold(*c)),
            ClassItem::Nested(c) => fold_strings(c),
            _ => {}
        }
    }
}

/// Simple case folding (CaseFolding.txt C + S).
pub fn simple_fold(c: u32) -> u32 {
    let t = crate::casefold_table::CASE_FOLD;
    match t.binary_search_by_key(&c, |p| p.0) {
        Ok(i) => t[i].1,
        Err(_) => c,
    }
}

/// Canonicalize (22.2.2.7.3) for ignoreCase.
fn canonicalize(c: u32, unicode: bool) -> u32 {
    if unicode {
        return simple_fold(c);
    }
    let Some(ch) = char::from_u32(c) else { return c };
    let mut up = ch.to_uppercase();
    let (Some(u), None) = (up.next(), up.next()) else { return c };
    let cu = u as u32;
    if cu > 0xFFFF {
        return c;
    }
    if c >= 128 && cu < 128 {
        return c;
    }
    cu
}

/// Compiles a parsed pattern with the given flags.
pub fn compile(p: &Pattern, flags: &str) -> Result<Prog, CompileError> {
    let unicode = flags.contains('u') || flags.contains('v');
    let mut c = Compiler { p, code: Vec::new(), classes: Vec::new(), backrefs: Vec::new(), counters: 0, unicode, vmode: flags.contains('v') };
    let cx = Cx { icase: flags.contains('i'), multi: flags.contains('m'), dotall: flags.contains('s'), back: false };
    c.emit(I::Save(0));
    c.node(&p.root, &cx)?;
    c.emit(I::Save(1));
    c.emit(I::Match);
    let mut prog = Prog { code: c.code, classes: c.classes, backrefs: c.backrefs, ncap: p.group_count, ncounters: c.counters, unicode, vmode: flags.contains('v'), first: None };
    prog.first = first_units(&prog);
    Ok(prog)
}

/// Follows every path from the start of the program to its first instruction that reads a character, and collects what
/// that one accepts. Anything harder to follow (lookarounds, boundaries, back references, an empty path) gives up: `None`.
fn first_units(p: &Prog) -> Option<First> {
    let m = M { p, s: &[], caps: Vec::new(), counters: Vec::new(), starts: Vec::new(), steps: 0, depth: 0 };
    let mut f = First { ascii: [0; 2], other: false, zero: false };
    let mut seen = vec![false; p.code.len()];
    let mut todo: Vec<u32> = vec![0];
    let add = |f: &mut First, ok: &dyn Fn(u32) -> bool| {
        for x in 0..128u32 {
            if ok(x) {
                f.ascii[(x >> 6) as usize] |= 1u64 << (x & 63);
            }
        }
    };
    while let Some(pc) = todo.pop() {
        let Some(slot) = seen.get_mut(pc as usize) else { return None };
        if *slot {
            continue;
        }
        *slot = true;
        if todo.len() > 4096 {
            return None;
        }
        match p.code.get(pc as usize)? {
            I::Save(_) | I::CounterInit(_) => todo.push(pc + 1),
            I::Jmp(t) => todo.push(*t),
            I::Split { first, second } => {
                todo.push(*first);
                todo.push(*second);
            }
            I::Rep { min, max, iter, exit, .. } => {
                if *max == 0 {
                    todo.push(*exit);
                } else if *min > 0 {
                    todo.push(*iter);
                } else {
                    todo.push(*iter);
                    todo.push(*exit);
                }
            }
            I::RepIter { body, .. } => todo.push(*body),
            I::Start { multi: false } => f.zero = true,
            I::Char { c, icase, back: false } => {
                let (c, icase, u) = (*c, *icase, p.unicode);
                add(&mut f, &|x| x == c || (icase && canonicalize(x, u) == canonicalize(c, u)));
                f.other |= c >= 128 || icase;
            }
            I::Any { dotall, back: false } => {
                let d = *dotall;
                add(&mut f, &|x| d || !is_line_term(x));
                f.other = true;
            }
            I::Class { idx, icase, back: false } => {
                let (idx, icase) = (*idx, *icase);
                add(&mut f, &|x| m.class_match(idx, x, icase));
                f.other = true;
            }
            _ => return None,
        }
    }
    Some(f)
}

pub(crate) enum Bt {
    Alt { pc: u32, pos: usize },
    Cap { slot: u32, old: usize },
    Counter { c: u32, old: u64 },
    Start { c: u32, old: usize },
}

struct M<'a> {
    p: &'a Prog,
    s: &'a [u16],
    caps: Vec<usize>,
    counters: Vec<u64>,
    starts: Vec<usize>,
    steps: u32,
    depth: u32,
}

impl M<'_> {
    fn fwd(&self, pos: usize) -> Option<(u32, usize)> {
        let a = *self.s.get(pos)?;
        if self.p.unicode && (0xD800..0xDC00).contains(&a) {
            if let Some(&b) = self.s.get(pos + 1) {
                if (0xDC00..0xE000).contains(&b) {
                    return Some((0x10000 + (((a as u32) - 0xD800) << 10) + (b as u32 - 0xDC00), pos + 2));
                }
            }
        }
        Some((a as u32, pos + 1))
    }

    fn bwd(&self, pos: usize) -> Option<(u32, usize)> {
        if pos == 0 {
            return None;
        }
        let b = *self.s.get(pos - 1)?;
        if self.p.unicode && (0xDC00..0xE000).contains(&b) && pos >= 2 {
            let a = self.s[pos - 2];
            if (0xD800..0xDC00).contains(&a) {
                return Some((0x10000 + (((a as u32) - 0xD800) << 10) + (b as u32 - 0xDC00), pos - 2));
            }
        }
        Some((b as u32, pos - 1))
    }

    fn step(&self, pos: usize, back: bool) -> Option<(u32, usize)> {
        if back { self.bwd(pos) } else { self.fwd(pos) }
    }

    fn class_match(&self, idx: u32, c: u32, icase: bool) -> bool {
        let Some(cl) = self.p.classes.get(idx as usize) else { return false };
        let extra = icase && self.p.unicode;
        if !icase {
            return class_contains(cl, c, extra);
        }
        let f = simple_fold(c);
        let mut cands: Vec<u32> = vec![f];
        let lo = INV.partition_point(|p| p.0 < f);
        cands.extend(INV[lo..].iter().take_while(|p| p.0 == f).map(|p| p.1));
        if self.p.vmode {
            return folded_items(cl, &cands) != cl.negated;
        }
        // Some character with the same canonical form is in the class.
        let canon = canonicalize(c, self.p.unicode);
        let found = class_items(cl, c, extra) || cands.into_iter().any(|x| x != c && canonicalize(x, self.p.unicode) == canon && class_items(cl, x, extra));
        found != cl.negated
    }

    fn word_at(&self, pos: usize, extra: bool) -> bool {
        // IsWordChar: the code unit at pos (code units, as the standard's input list in non-u mode; the u / v
        // mode surrogates are never word characters either way).
        self.s.get(pos).is_some_and(|&c| is_word(c as u32, extra))
    }

    /// Runs the program from `pc` at `pos`; Some(end) on reaching Match / LookEnd.
    fn run(&mut self, vm: &mut Vm, pc0: u32, pos0: usize) -> Res<Option<usize>> {
        // The backtrack list of the last run, emptied, is taken again (part 356); a nested run (a lookaround) finds it
        // taken and makes its own.
        let mut stack = core::mem::take(&mut vm.re_stack);
        stack.clear();
        let r = self.run_with(vm, pc0, pos0, &mut stack);
        if stack.capacity() <= 4096 {
            stack.clear();
            vm.re_stack = stack;
        }
        r
    }

    fn run_with(&mut self, vm: &mut Vm, pc0: u32, pos0: usize, stack: &mut Vec<Bt>) -> Res<Option<usize>> {
        let mut pc = pc0;
        let mut pos = pos0;
        loop {
            self.steps += 1;
            if self.steps >= 512 {
                self.steps = 0;
                vm.charge()?;
            }
            let ok = match self.p.code.get(pc as usize) {
                None => false,
                Some(i) => match i {
                    I::Match | I::LookEnd => return Ok(Some(pos)),
                    I::Char { c, icase, back } => match self.step(pos, *back) {
                        Some((x, np)) if x == *c || (*icase && canonicalize(x, self.p.unicode) == canonicalize(*c, self.p.unicode)) => {
                            pos = np;
                            pc += 1;
                            true
                        }
                        _ => false,
                    },
                    I::Any { dotall, back } => match self.step(pos, *back) {
                        Some((x, np)) if *dotall || !is_line_term(x) => {
                            pos = np;
                            pc += 1;
                            true
                        }
                        _ => false,
                    },
                    I::Class { idx, icase, back } => match self.step(pos, *back) {
                        Some((x, np)) if self.class_match(*idx, x, *icase) => {
                            pos = np;
                            pc += 1;
                            true
                        }
                        _ => false,
                    },
                    I::Start { multi } => {
                        let ok = pos == 0 || (*multi && is_line_term(self.s[pos - 1] as u32));
                        pc += 1;
                        ok
                    }
                    I::End { multi } => {
                        let ok = pos == self.s.len() || (*multi && self.s.get(pos).is_some_and(|&c| is_line_term(c as u32)));
                        pc += 1;
                        ok
                    }
                    I::WordB { neg, icase } => {
                        let a = pos > 0 && self.word_at(pos - 1, *icase);
                        let b = self.word_at(pos, *icase);
                        pc += 1;
                        (a != b) != *neg
                    }
                    I::Split { first, second } => {
                        stack.push(Bt::Alt { pc: *second, pos });
                        pc = *first;
                        true
                    }
                    I::Jmp(t) => {
                        pc = *t;
                        true
                    }
                    I::Save(slot) => {
                        let s = *slot as usize;
                        if let Some(old) = self.caps.get(s).copied() {
                            stack.push(Bt::Cap { slot: *slot, old });
                            self.caps[s] = pos;
                        }
                        pc += 1;
                        true
                    }
                    I::CounterInit(c) => {
                        let ci = *c as usize;
                        stack.push(Bt::Counter { c: *c, old: self.counters[ci] });
                        self.counters[ci] = 0;
                        pc += 1;
                        true
                    }
                    I::Rep { c, min, max, greedy, iter, exit } => {
                        let n = self.counters[*c as usize];
                        if n >= *max {
                            pc = *exit;
                        } else if n < *min {
                            pc = *iter;
                        } else if *greedy {
                            stack.push(Bt::Alt { pc: *exit, pos });
                            pc = *iter;
                        } else {
                            stack.push(Bt::Alt { pc: *iter, pos });
                            pc = *exit;
                        }
                        true
                    }
                    I::RepIter { c, cap_from, cap_to, body } => {
                        let ci = *c as usize;
                        stack.push(Bt::Start { c: *c, old: self.starts[ci] });
                        self.starts[ci] = pos;
                        for g in *cap_from..*cap_to {
                            for slot in [2 * g, 2 * g + 1] {
                                let s = slot as usize;
                                if self.caps.get(s).is_some_and(|v| *v != NONE) {
                                    stack.push(Bt::Cap { slot, old: self.caps[s] });
                                    self.caps[s] = NONE;
                                }
                            }
                        }
                        pc = *body;
                        true
                    }
                    I::RepEnd { c, min, head } => {
                        let ci = *c as usize;
                        let n = self.counters[ci];
                        if n >= *min && pos == self.starts[ci] {
                            false
                        } else {
                            stack.push(Bt::Counter { c: *c, old: n });
                            self.counters[ci] = n + 1;
                            pc = *head;
                            true
                        }
                    }
                    I::BackRef { refs, icase, back } => {
                        let mut range = None;
                        if let Some(list) = self.p.backrefs.get(*refs as usize) {
                            for g in list {
                                let (a, b) = (self.caps.get(2 * *g as usize).copied().unwrap_or(NONE), self.caps.get(2 * *g as usize + 1).copied().unwrap_or(NONE));
                                if a != NONE && b != NONE && a <= b {
                                    range = Some((a, b));
                                    break;
                                }
                            }
                        }
                        match range {
                            None => {
                                pc += 1;
                                true
                            }
                            Some((a, b)) => {
                                let len = b - a;
                                let (st, ok_range) = if *back { (pos.wrapping_sub(len), pos >= len) } else { (pos, pos + len <= self.s.len()) };
                                let ok = ok_range && {
                                    let x = &self.s[a..b];
                                    let y = &self.s[st..st + len];
                                    if *icase {
                                        self.eq_icase(x, y)
                                    } else {
                                        x == y
                                    }
                                };
                                if ok {
                                    pos = if *back { st } else { st + len };
                                    pc += 1;
                                }
                                ok
                            }
                        }
                    }
                    I::Look { negative, start, end } => {
                        let (neg, start, end) = (*negative, *start, *end);
                        self.depth += 1;
                        if self.depth > 200 {
                            return vm.fatal(crate::JsError::Unsupported("lookarounds nested too deeply".into()));
                        }
                        let snapshot = self.caps.clone();
                        let r = self.run(vm, start, pos)?;
                        self.depth -= 1;
                        match (r.is_some(), neg) {
                            (true, false) => {
                                for (i, old) in snapshot.iter().enumerate() {
                                    if self.caps[i] != *old {
                                        stack.push(Bt::Cap { slot: i as u32, old: *old });
                                    }
                                }
                                pc = end;
                                true
                            }
                            (false, true) => {
                                self.caps = snapshot;
                                pc = end;
                                true
                            }
                            _ => {
                                self.caps = snapshot;
                                false
                            }
                        }
                    }
                },
            };
            if ok {
                if stack.len() > MAX_STACK {
                    return vm.fatal(crate::JsError::OutOfMemory);
                }
                continue;
            }
            // Backtrack.
            loop {
                match stack.pop() {
                    None => return Ok(None),
                    Some(Bt::Cap { slot, old }) => {
                        if let Some(s) = self.caps.get_mut(slot as usize) {
                            *s = old;
                        }
                    }
                    Some(Bt::Counter { c, old }) => self.counters[c as usize] = old,
                    Some(Bt::Start { c, old }) => self.starts[c as usize] = old,
                    Some(Bt::Alt { pc: p, pos: q }) => {
                        pc = p;
                        pos = q;
                        break;
                    }
                }
            }
        }
    }

    fn eq_icase(&self, x: &[u16], y: &[u16]) -> bool {
        if x.len() != y.len() {
            return false;
        }
        let (mut i, mut j) = (0, 0);
        let mx = M { p: self.p, s: x, caps: Vec::new(), counters: Vec::new(), starts: Vec::new(), steps: 0, depth: 0 };
        let my = M { p: self.p, s: y, caps: Vec::new(), counters: Vec::new(), starts: Vec::new(), steps: 0, depth: 0 };
        while i < x.len() && j < y.len() {
            let (Some((a, ni)), Some((b, nj))) = (mx.fwd(i), my.fwd(j)) else { return false };
            if a != b && canonicalize(a, self.p.unicode) != canonicalize(b, self.p.unicode) {
                return false;
            }
            i = ni;
            j = nj;
        }
        i == x.len() && j == y.len()
    }
}

/// Can a match start at `pos`? (`false` only when it surely cannot.)
pub fn may_start(p: &Prog, s: &[u16], pos: usize) -> bool {
    p.first.as_ref().is_none_or(|f| f.may(s, pos))
}

/// Matches at exactly `start`; the capture slots (2 per group, group 0 = the match) on success.
pub fn match_at(vm: &mut Vm, p: &Prog, s: &[u16], start: usize) -> Res<Option<Vec<usize>>> {
    let nslots = 2 * (p.ncap as usize + 1);
    let mut m = M { p, s, caps: vec![NONE; nslots], counters: vec![0; p.ncounters as usize], starts: vec![0; p.ncounters as usize], steps: 0, depth: 0 };
    match m.run(vm, 0, start)? {
        Some(_) => Ok(Some(m.caps)),
        None => Ok(None),
    }
}

pub fn none() -> usize {
    NONE
}
