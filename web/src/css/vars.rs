//! Custom properties and var() (CSS Custom Properties for Cascading Variables 1): every element's custom
//! properties are its parent's plus its own declarations, with var() inside them resolved (a cycle, or a missing
//! variable without a fallback, makes a property invalid: it is left out); then a declaration that uses var() gets
//! its tokens substituted before its normal grammar is applied (§3). env() is substituted too (CSS Environment
//! Variables 1): the safe-area insets are 0, anything else takes its fallback.

use super::parser::Cv;
use super::tokenizer::Token;
use alloc::{collections::BTreeMap, rc::Rc, string::String, vec::Vec};

/// An element's custom properties: name → tokens (already substituted).
pub type Custom = BTreeMap<Rc<str>, Rc<[Cv]>>;

/// The parts of `var(--name [, fallback])`: the name and the fallback tokens (None when there is no comma).
fn var_args(inner: &[Cv]) -> Option<(&str, Option<&[Cv]>)> {
    let first = inner.iter().position(|c| !c.is_ws())?;
    let name = inner[first].ident()?;
    let rest = &inner[first + 1..];
    let after = rest.iter().position(|c| !c.is_ws()).map_or(&rest[rest.len()..], |i| &rest[i..]);
    match after.first() {
        None => Some((name, None)),
        Some(Cv::Token(Token::Comma)) => Some((name, Some(&after[1..]))),
        _ => None,
    }
}

/// Substitutes var() / env() in `v`, appending to `out`; false when a reference cannot be resolved.
/// `lookup` gives a custom property's (substituted) tokens.
fn subst(v: &[Cv], lookup: &mut dyn FnMut(&str) -> Option<Rc<[Cv]>>, out: &mut Vec<Cv>, depth: u32) -> bool {
    if depth > 64 {
        return false;
    }
    for c in v {
        match c {
            Cv::Function(n, inner) if n.eq_ignore_ascii_case("var") => {
                let Some((name, fallback)) = var_args(inner) else { return false };
                if !name.starts_with("--") {
                    return false;
                }
                match lookup(name) {
                    Some(val) => out.extend(val.iter().cloned()),
                    None => match fallback {
                        Some(fb) => {
                            if !subst(fb, lookup, out, depth + 1) {
                                return false;
                            }
                        }
                        None => return false,
                    },
                }
            }
            Cv::Function(n, inner) if n.eq_ignore_ascii_case("env") => {
                let Some((name, fallback)) = var_args(inner) else { return false };
                if name.starts_with("safe-area-inset-") || name.starts_with("safe-area-max-inset-") {
                    out.push(Cv::Token(Token::Number(super::tokenizer::Number { value: 0.0, int: true, repr: String::from("0") })));
                } else {
                    match fallback {
                        Some(fb) => {
                            if !subst(fb, lookup, out, depth + 1) {
                                return false;
                            }
                        }
                        None => return false,
                    }
                }
            }
            Cv::Function(n, inner) => {
                let mut o = Vec::new();
                if !subst(inner, lookup, &mut o, depth) {
                    return false;
                }
                out.push(Cv::Function(n.clone(), o));
            }
            Cv::Block(ch, inner) => {
                let mut o = Vec::new();
                if !subst(inner, lookup, &mut o, depth) {
                    return false;
                }
                out.push(Cv::Block(*ch, o));
            }
            _ => out.push(c.clone()),
        }
    }
    true
}

/// A declaration's tokens with var() substituted from `map`; None when it is invalid at computed-value time.
pub fn substitute(raw: &[Cv], map: &Custom) -> Option<Vec<Cv>> {
    let mut out = Vec::new();
    let mut lookup = |n: &str| map.get(n).cloned();
    subst(raw, &mut lookup, &mut out, 0).then_some(out)
}

/// An element's custom properties from its parent's and its own declarations (in cascade order, the last wins).
pub fn resolve(parent: &Custom, own: &[(Rc<str>, Rc<[Cv]>)]) -> Custom {
    let mut map = parent.clone();
    let mut raw: BTreeMap<Rc<str>, Rc<[Cv]>> = BTreeMap::new();
    for (n, v) in own {
        // The CSS-wide keywords: initial removes the property; inherit / unset keep the parent's value.
        let kw = match &v[..] {
            [c] => c.ident().map(|s| s.to_ascii_lowercase()),
            _ => None,
        };
        match kw.as_deref() {
            Some("initial") => {
                raw.remove(n);
                map.remove(n);
                raw.insert(n.clone(), Rc::from(Vec::new()));
                // Marked as "initial": an empty list stands for the guaranteed-invalid value here.
                continue;
            }
            Some("inherit" | "unset" | "revert" | "revert-layer") => {
                raw.remove(n);
                match parent.get(n) {
                    Some(p) => {
                        map.insert(n.clone(), p.clone());
                    }
                    None => {
                        map.remove(n);
                    }
                }
                continue;
            }
            _ => {}
        }
        raw.insert(n.clone(), v.clone());
    }
    // Resolve the own ones (they may refer to each other): depth-first, a cycle makes all of it invalid.
    let names: Vec<Rc<str>> = raw.keys().cloned().collect();
    let mut state: BTreeMap<Rc<str>, u8> = BTreeMap::new(); // 1 = in progress, 2 = done
    fn visit(n: &Rc<str>, raw: &BTreeMap<Rc<str>, Rc<[Cv]>>, map: &mut Custom, state: &mut BTreeMap<Rc<str>, u8>) -> bool {
        match state.get(n) {
            Some(1) => return false,
            Some(_) => return map.contains_key(n),
            None => {}
        }
        state.insert(n.clone(), 1);
        let v = raw[n].clone();
        let ok = if v.is_empty() {
            false
        } else {
            // The references this value makes to other own properties come first.
            let mut refs = Vec::new();
            collect_refs(&v, &mut refs);
            for r in refs {
                if let Some((k, _)) = raw.get_key_value(r.as_str()) {
                    let k = k.clone();
                    if state.get(&k) == Some(&1) {
                        // A cycle: every property in it is invalid.
                        state.insert(n.clone(), 2);
                        map.remove(n);
                        return false;
                    }
                    visit(&k, raw, map, state);
                }
            }
            let mut out = Vec::new();
            let mut lookup = |name: &str| map.get(name).cloned();
            subst(&v, &mut lookup, &mut out, 0).then(|| {
                map.insert(n.clone(), Rc::from(out));
            });
            map.contains_key(n)
        };
        if !ok {
            map.remove(n);
        }
        state.insert(n.clone(), 2);
        ok
    }
    for n in &names {
        // Start from no value: a property refers to its own new value, never the parent's.
        map.remove(n);
    }
    for n in &names {
        visit(n, &raw, &mut map, &mut state);
    }
    map
}

/// The names var() refers to in `v` (fallbacks included).
fn collect_refs(v: &[Cv], out: &mut Vec<String>) {
    for c in v {
        match c {
            Cv::Function(n, inner) => {
                if n.eq_ignore_ascii_case("var")
                    && let Some((name, _)) = var_args(inner)
                {
                    out.push(String::from(name));
                }
                collect_refs(inner, out);
            }
            Cv::Block(_, inner) => collect_refs(inner, out),
            _ => {}
        }
    }
}
