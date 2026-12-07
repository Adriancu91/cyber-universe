//! A style sheet made ready for the cascade: style rules with parsed selectors and longhand declarations,
//! the @media conditions around them (kept, so a resize only re-evaluates them), @supports evaluated once,
//! @layer contents taken in order, and the @import addresses (fetched by the caller).

use super::media::{self, Device};
use super::parser::{self, Cv, Item};
use super::props::{self, Prop, Sv};
use super::selectors::{self, SelectorList};
use super::tokenizer::Token;
use alloc::{string::String, vec::Vec};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    UserAgent,
    Author,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PDecl {
    pub prop: Prop,
    pub value: Sv,
    pub important: bool,
    /// From a flow-relative inline property (margin-inline-start, inset-inline…): left and right trade places in
    /// a right-to-left element (CSS Logical Properties 1 §4).
    pub flip: bool,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub selectors: SelectorList,
    pub decls: Vec<PDecl>,
    /// Indices into `Sheet::media`; every one must match.
    pub media: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub origin: Origin,
    pub rules: Vec<Rule>,
    pub media: Vec<Vec<Cv>>,
    /// `@import` addresses with their media lists, in order.
    pub imports: Vec<(String, Vec<Cv>)>,
}

/// Declarations from a list (a rule's block or a `style` attribute) turned into longhands.
pub fn decls_from(list: &[parser::Declaration]) -> Vec<PDecl> {
    let mut out = Vec::new();
    for d in list {
        if let Some(lh) = props::parse_declaration(&d.name, &d.value) {
            let n = d.name.to_ascii_lowercase();
            let flip = n.contains("-inline") && !n.ends_with("inline-size");
            out.extend(lh.into_iter().map(|(prop, value)| PDecl { prop, value, important: d.important, flip }));
        }
    }
    out
}

/// A `style="..."` attribute.
pub fn parse_style_attr(s: &str) -> Vec<PDecl> {
    let list: Vec<parser::Declaration> =
        parser::parse_declaration_list(s).into_iter().filter_map(|i| if let Item::Decl(d) = i { Some(d) } else { None }).collect();
    decls_from(&list)
}

impl Sheet {
    /// Rewrites the sheet's url() values (a style sheet's addresses are relative to the sheet itself, not to the
    /// page that links it): `f` gives the address to keep for one as written.
    pub fn resolve_urls(&mut self, f: &dyn Fn(&str) -> String) {
        for r in &mut self.rules {
            for d in &mut r.decls {
                match &mut d.value {
                    Sv::Url(u) => *u = f(u),
                    // The images of generated content.
                    Sv::Content(items) => {
                        for it in items.iter_mut() {
                            if let super::props::ContentItem::Url(u) = it {
                                *u = f(u);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn parse(css: &str, origin: Origin) -> Sheet {
        // A byte order mark is not part of the sheet (CSS Syntax 3 §3.2).
        let css = css.strip_prefix('\u{FEFF}').unwrap_or(css);
        let mut sh = Sheet { origin, rules: Vec::new(), media: Vec::new(), imports: Vec::new() };
        let items = parser::parse_stylesheet(css);
        sh.add(&items, &Vec::new(), true);
        sh
    }

    fn add(&mut self, items: &[Item], media: &Vec<u32>, top: bool) {
        let mut seen_rule = false;
        for it in items {
            match it {
                Item::Qualified(q) => {
                    seen_rule = true;
                    let Some(selectors) = selectors::parse_list(&q.prelude) else { continue };
                    let decls = decls_from(&parser::declarations_of(&q.block));
                    if !decls.is_empty() {
                        self.rules.push(Rule { selectors, decls, media: media.clone() });
                    }
                }
                Item::At(a) => {
                    let name = a.name.to_ascii_lowercase();
                    match (name.as_str(), &a.block) {
                        ("import", None) if top && !seen_rule => {
                            let mut v = a.prelude.iter().filter(|c| !c.is_ws());
                            let url = match v.next() {
                                Some(Cv::Token(Token::Str(s) | Token::Url(s))) => s.clone(),
                                Some(c) => match super::values::url(c) {
                                    Some(u) => u,
                                    None => continue,
                                },
                                None => continue,
                            };
                            let rest: Vec<Cv> = v.cloned().collect();
                            self.imports.push((url, rest));
                        }
                        ("media", Some(block)) => {
                            self.media.push(a.prelude.clone());
                            let mut m = media.clone();
                            m.push(self.media.len() as u32 - 1);
                            self.add(&parser::rules_of(block), &m, false);
                            seen_rule = true;
                        }
                        ("supports", Some(block)) => {
                            if supports(&a.prelude) {
                                self.add(&parser::rules_of(block), media, false);
                            }
                            seen_rule = true;
                        }
                        ("layer", Some(block)) => {
                            self.add(&parser::rules_of(block), media, false);
                            seen_rule = true;
                        }
                        ("charset" | "layer" | "namespace", None) => {}
                        _ => seen_rule = true,
                    }
                }
                _ => {}
            }
        }
    }

    /// Which rules apply on this device (their @media conditions all true).
    pub fn active(&self, d: &Device) -> Vec<bool> {
        let m: Vec<bool> = self.media.iter().map(|q| media::eval(q, d)).collect();
        self.rules.iter().map(|r| r.media.iter().all(|&i| m[i as usize])).collect()
    }
}

/// `@supports` conditions: `(prop: value)`, `not`, `and`, `or`, `selector(...)`.
pub fn supports(cvs: &[Cv]) -> bool {
    let v: Vec<&Cv> = cvs.iter().filter(|c| !c.is_ws()).collect();
    cond(&v).unwrap_or(false)
}

fn cond(v: &[&Cv]) -> Option<bool> {
    if v.first()?.ident().is_some_and(|s| s.eq_ignore_ascii_case("not")) {
        return Some(!one(v.get(1)?)?);
    }
    let mut r = one(v[0])?;
    let mut i = 1;
    while i < v.len() {
        let w = v[i].ident()?.to_ascii_lowercase();
        let n = one(v.get(i + 1)?)?;
        r = match w.as_str() {
            "and" => r && n,
            "or" => r || n,
            _ => return None,
        };
        i += 2;
    }
    Some(r)
}

fn one(c: &Cv) -> Option<bool> {
    match c {
        Cv::Block('(', inner) => {
            let v: Vec<&Cv> = inner.iter().filter(|c| !c.is_ws()).collect();
            if let (Some(Cv::Token(Token::Ident(name))), Some(Cv::Token(Token::Colon))) = (v.first(), v.get(1)) {
                let colon = inner.iter().position(|c| *c == Cv::Token(Token::Colon))?;
                let d = parser::Declaration { name: name.clone(), value: inner[colon + 1..].to_vec(), important: false };
                return Some(props::parse_declaration(&d.name, &d.value).is_some());
            }
            cond(&v)
        }
        Cv::Function(f, args) if f.eq_ignore_ascii_case("selector") => Some(selectors::parse_list(args).is_some()),
        _ => Some(false),
    }
}
