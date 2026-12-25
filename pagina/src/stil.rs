//! The smallest cascade that lets our own page tree (`arbore.rs`) answer `getComputedStyle` in tests: rules of the sheets
//! in the page and `style` attributes, by importance, specificity and order, with inheritance. No layout, few
//! shorthands, `@media` only for `screen` and `all`. The browser's real styles are those of the page engine.

use crate::containere::{Ask, When};
use crate::inlocuire::Fun;
use crate::selectors::{self, Complex, Ctx, Namespaces, Simple};
use crate::tree::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub(crate) type Decl = (String, String, bool);
struct Rule {
    on: Complex,
    weight: (u32, u32, u32),
    place: Place,
    /// `::before` …
    pseudo: String,
    decls: Rc<Vec<Decl>>,
    /// Of `@starting-style`.
    starting: bool,
    /// An `@property` rule (it matches no element).
    registered: Option<Rc<Registered>>,
    /// The conditions of the `@container` rules around it.
    when: Option<Rc<When>>,
    /// The cascade layer it is in, its full name (`a.b`); "" = in none. A rule with the pseudo `"\u{2}"` only says that the
    /// layer is there (`@layer a, b;`).
    layer: Rc<str>,
    /// The `@scope` rule around it.
    scope: Option<Rc<Scope>>,
}
/// An `@scope` rule (CSS Cascade 6, 2.5): which elements are the roots of the scope, and where it ends below them.
struct Scope {
    /// `(<scope-start>)`; `None` = the parent of the node that owns the sheet (the root of its tree when nothing owns it).
    start: Option<crate::selectors::List>,
    /// `to (<scope-end>)`: `:scope` in it is the root.
    end: Option<crate::selectors::List>,
    /// The `@scope` around this one: the roots of this one are in its scope.
    up: Option<Rc<Scope>>,
}
/// A custom property described by `@property` or by `CSS.registerProperty` (CSS Properties and Values API 1, 3 and 4).
#[derive(Debug)]
pub(crate) struct Registered {
    pub name: String,
    /// As written, without quotes; "*" = any value.
    pub syntax: String,
    pub inherits: bool,
    pub initial: Option<String>,
}
/// What a selector speaks of, when it crosses the edge of a shadow tree (CSS Scoping 3.2, CSS Shadow Parts 3).
#[derive(PartialEq)]
enum Place {
    /// The elements of the tree, and its host (`:host`).
    Here,
    /// `slot::slotted(…)`: `on` is for the slot.
    Slotted,
    /// `x::part(…)`: `on` is for the host.
    Part,
}
/// A rule that an element matches: how strongly, in which sheet, which one.
type Found = ((u32, (u32, u32, u32)), Rc<Vec<Rule>>, usize);
/// A rule of a tree around wins over one from inside, and the other way round with `!important` (CSS Cascade 5, 6.1).
/// `at.0` = the tree (0 inner, 1 own, 2 around) × 10 000 + the rank of the cascade layer (`UNLAYERED` = in none, the
/// strongest); with `!important` both orders turn round (CSS Cascade 5, 6.4).
/// `at.0 % 64` = how near the root of its `@scope` is (0 = in none, the weakest; CSS Cascade 6, 2.5.3), which counts after the
/// specificity and before the order, and does not turn round with `!important`.
fn strength(at: (u32, (u32, u32, u32)), important: bool) -> (u32, u32, u32) {
    let (place, w) = at;
    let (place, near) = (place / 64, place % 64);
    let (tree, layer) = (place / 10_000, (place % 10_000).min(UNLAYERED));
    let level = if important { (2 - tree.min(2)) * 10_000 + (UNLAYERED - layer) } else { tree * 10_000 + layer };
    (level * 1000 + w.0.min(999), w.1, w.2.min(60_000_000) * 64 + near)
}
/// `at.0` of a rule: the tree (0 inner, 1 own, 2 around), the rank of its layer, how near its scope root is.
fn place(tree: u32, layer: u32, near: u32) -> u32 {
    (tree * 10_000 + layer) * 64 + near
}
/// The tree and the rank of the layer of a declaration's weight (what `strength` put together).
fn layer_of(w: &(bool, bool, (u32, u32, u32))) -> (u32, u32) {
    let level = w.2.0 / 1000;
    if w.0 { (2 - (level / 10_000).min(2), UNLAYERED.saturating_sub(level % 10_000)) } else { (level / 10_000, level % 10_000) }
}
/// The rank of what is in no cascade layer.
const UNLAYERED: u32 = 9_999;
fn rank(ranks: &BTreeMap<Rc<str>, u32>, layer: &Rc<str>) -> u32 {
    if layer.is_empty() { UNLAYERED } else { ranks.get(layer).copied().unwrap_or(UNLAYERED) }
}
/// (the sheet, its rules), the last ones used.
#[derive(Default, Clone)]
pub(crate) struct Styles {
    parsed: Vec<(String, Rc<Vec<Rule>>)>,
    /// The size of the window for which they were read.
    view: (f64, f64),
    /// Sheets given by the bridge: of a `<link>`, adopted ones (by document or shadow root), or of a `<style>` that a
    /// script has changed (with the text that the element had then).
    pub given: BTreeMap<Node, (String, String)>,
    /// `Pagina::forbid_style`
    pub forbidden: Vec<Node>,
    /// The element whose rules of `@starting-style` count now.
    pub starting: Option<Node>,
    /// `Pagina::set_animated_style`, for each element.
    pub animated: BTreeMap<Node, Vec<Decl>>,
    /// Nothing changes any more here: the rules of each element may be remembered.
    /// The sizes of the windows of frames, for their media queries.
    pub views: BTreeMap<Node, (f64, f64)>,
    /// `currentcolor` is said as it is written (`Moment::Said`).
    pub said: bool,
    /// What `:hover`, `:focus` and `:active` mean now, and whether any rule asks.
    pub pointed: Rc<crate::selectors::Focused>,
    pub lively: bool,
    /// Who has a shadow tree: element → its root, and back.
    pub hosts: BTreeMap<Node, Node>,
    pub roots: BTreeMap<Node, Node>,
    pub still: bool,
    lists: BTreeMap<Node, Rc<Vec<Rc<Vec<Rule>>>>>,
    /// The sheets of each tree, as long as the tree and the windows are what they were (the last field).
    kept: BTreeMap<Node, Rc<Vec<Rc<Vec<Rule>>>>>,
    /// Only between `keep` and the question that follows it.
    pub fresh: bool,
    kept_for: (u64, (f64, f64), BTreeMap<Node, (f64, f64)>),
    found: BTreeMap<Node, Rc<Vec<Found>>>,
    /// Whether an element says anything logical, and its writing mode and direction, as long as `found` holds.
    flows: BTreeMap<Node, (Rc<str>, bool)>,
    logical_at: BTreeMap<Node, bool>,
    /// What the custom properties of elements mean, as long as `found` holds.
    meant: BTreeMap<(Node, String), String>,
    /// How many `var()` stand in one another now.
    deep: u32,
    /// The custom properties being worked out now, and from which of them on all are in a cycle (CSS Variables 1, 2.3).
    resolving: Vec<(Node, String)>,
    cycle: Option<usize>,
    /// `Pagina::set_view_transition`: for each element that has one, its names with their classes, and the dynamic sheet.
    pub transitions: BTreeMap<Node, (Vec<(String, Vec<String>, bool, bool)>, String)>,
    /// `style` attributes already cut into their declarations, by their text (the same text is asked for again and again).
    inline: BTreeMap<String, Rc<Vec<Decl>>>,
    /// `CSS.registerProperty`, for each document: they win over `@property`.
    pub scripted: BTreeMap<(Node, String), Rc<Registered>>,
    /// Some sheet has had `@property` (or a script has registered): only then are registrations looked for.
    registering: bool,
    /// Some sheet has had `@container`: only then are containers asked.
    containing: bool,
    /// The ranks of the cascade layers of the last lists of sheets (CSS Cascade 5, 6.4.4).
    ranks: Vec<(Rc<Vec<Rc<Vec<Rule>>>>, Rc<BTreeMap<Rc<str>, u32>>)>,
    /// What owns each sheet of the last lists (the `<style>` or `<link>`; `None` = given by the page engine), for `@scope`.
    owners: Vec<(Rc<Vec<Rc<Vec<Rule>>>>, Rc<Vec<Option<Node>>>)>,
    /// Container units of a pseudo-element: its element may be the container.
    cq_itself: bool,
    /// How far scroll-state containers can still scroll (top, right, bottom, left), from the last layout.
    pub scrollers: BTreeMap<Node, [f64; 4]>,
    /// Which way the last relative scroll of each scroll container went (x, y: -1, 0, 1), for `scroll-state(scrolled)`.
    pub scrolled: BTreeMap<Node, [i8; 2]>,
    /// The sizes of the content boxes of elements, from the last layout (for container queries).
    pub boxes: BTreeMap<Node, (f64, f64)>,
    /// How many container queries are being answered one inside the other.
    asking: u32,
}

/// Cuts at `at` outside quotes, brackets and comments; with `blocks`, `{…}` counts as a bracket.
fn cut(t: &str, at: char) -> Vec<&str> {
    // `esc`: after a `\`, how many hex digits came (a hex escape takes up to six and one space after them).
    let (mut out, mut start, mut depth, mut quote, mut esc) = (Vec::new(), 0, 0i32, None, None::<u8>);
    for (i, c) in t.char_indices() {
        match esc {
            Some(0) => {
                esc = c.is_ascii_hexdigit().then_some(1);
                continue;
            }
            Some(n) => {
                esc = None;
                if c.is_ascii_hexdigit() && n < 6 {
                    esc = Some(n + 1);
                    continue;
                }
                if c.is_ascii_whitespace() {
                    continue;
                }
            }
            None => {}
        }
        match (quote, c) {
            (_, '\\') => esc = Some(0),
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, c) if c == at && depth <= 0 => {
                out.push(&t[start..i]);
                start = i + c.len_utf8();
            }
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth -= 1,
            _ => {}
        }
    }
    out.push(&t[start..]);
    out
}

fn without_comments(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        rest = rest[i + 2..].split_once("*/").map_or("", |x| x.1);
        // (It keeps apart what stands on its two sides.)
        let word = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
        if out.ends_with(word) && rest.starts_with(word) {
            out.push_str("/**/");
        }
    }
    out + rest
}

/// The longhands of `transition` or `animation`.
fn motion(transition: bool, v: &str) -> Vec<(&'static str, String)> {
    const TRANSITION: [(&str, &str); 5] = [("transition-property", "all"), ("transition-duration", "0s"), ("transition-timing-function", "ease"), ("transition-delay", "0s"), ("transition-behavior", "normal")];
    const ANIMATION: [(&str, &str); 8] = [
        ("animation-name", "none"), ("animation-duration", "auto"), ("animation-timing-function", "ease"), ("animation-delay", "0s"), ("animation-iteration-count", "1"), ("animation-direction", "normal"),
        ("animation-fill-mode", "none"), ("animation-play-state", "running"),
    ];
    let of: &[(&'static str, &str)] = if transition { &TRANSITION } else { &ANIMATION };
    if matches!(v, "inherit" | "initial" | "unset") {
        return of.iter().map(|x| (x.0, v.to_string())).collect();
    }
    // (Taken apart when the variables are known.)
    if crate::inlocuire::substitutes(v) {
        return of.iter().map(|x| (x.0, format!("\u{1}{v}"))).collect();
    }
    let mut out: Vec<Vec<String>> = of.iter().map(|_| Vec::new()).collect();
    for layer in cut(v, ',') {
        let mut l: Vec<Option<String>> = of.iter().map(|_| None).collect();
        for w in cut(layer.trim(), ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
            let k = w.to_ascii_lowercase();
            let time = k.trim_end_matches('s').trim_end_matches('m').parse::<f64>().is_ok() && k.ends_with('s');
            let easing = matches!(k.as_str(), "ease" | "linear" | "ease-in" | "ease-out" | "ease-in-out" | "step-start" | "step-end") || k.starts_with("cubic-bezier(") || k.starts_with("steps(") || k.starts_with("linear(");
            // Each word goes to the first part that can take it and has nothing yet; the name takes what is left
            // (CSS Animations 1, the `animation` shorthand), so `none forwards` is an animation named "forwards".
            let takes = |i: usize| match (transition, i) {
                (_, 1) => time || k.starts_with("calc(") || (!transition && k == "auto"),
                (_, 2) => easing,
                (_, 3) => time || k.starts_with("calc("),
                (true, 4) => matches!(k.as_str(), "normal" | "allow-discrete"),
                (false, 4) => k == "infinite" || k.parse::<f64>().is_ok(),
                (false, 5) => matches!(k.as_str(), "normal" | "reverse" | "alternate" | "alternate-reverse"),
                (false, 6) => matches!(k.as_str(), "none" | "forwards" | "backwards" | "both"),
                (false, 7) => matches!(k.as_str(), "running" | "paused"),
                _ => false,
            };
            let at = (1..of.len()).find(|&i| l[i].is_none() && takes(i)).unwrap_or(0);
            l[at] = Some(if at == 0 { w.to_string() } else { k });
        }
        for (i, x) in l.into_iter().enumerate() {
            out[i].push(x.unwrap_or_else(|| of[i].1.to_string()));
        }
    }
    of.iter().zip(out).map(|(x, l)| (x.0, l.join(", "))).collect()
}

/// CSS Borders 4: the corners of a side, in the order its shorthands give them.
fn side_corners(side: &str) -> Option<[&'static str; 2]> {
    Some(match side {
        "top" => ["top-left", "top-right"],
        "right" => ["top-right", "bottom-right"],
        "bottom" => ["bottom-left", "bottom-right"],
        "left" => ["top-left", "bottom-left"],
        "block-start" => ["start-start", "start-end"],
        "block-end" => ["end-start", "end-end"],
        "inline-start" => ["start-start", "end-start"],
        "inline-end" => ["start-end", "end-end"],
        _ => return None,
    })
}
/// The physical side of a logical one, for a writing mode and a direction (CSS Writing Modes 4, 6.4).
fn physical_side(side: &str, wm: &str, rtl: bool) -> Option<&'static str> {
    let vertical = matches!(wm, "vertical-rl" | "vertical-lr" | "sideways-rl" | "sideways-lr");
    let block = match wm {
        "vertical-rl" | "sideways-rl" => "right",
        "vertical-lr" | "sideways-lr" => "left",
        _ => "top",
    };
    let inline = match (vertical, wm == "sideways-lr", rtl) {
        (false, _, false) => "left",
        (false, _, true) => "right",
        (true, true, false) | (true, false, true) => "bottom",
        _ => "top",
    };
    let away = |s: &str| match s {
        "top" => "bottom",
        "bottom" => "top",
        "left" => "right",
        _ => "left",
    };
    Some(match side {
        "block-start" => block,
        "block-end" => away(block),
        "inline-start" => inline,
        "inline-end" => away(inline),
        _ => return None,
    })
}
/// What a physical longhand that may have a logical twin contains.
const LOGICAL_GROUPS: [&str; 11] = ["top", "right", "bottom", "left", "width", "height", "overflow-", "margin", "padding", "inset", "border"];
/// The shorthands of logical longhands: the bridge puts them together.
const LOGICAL_SHORTHANDS: [&str; 22] = [
    "margin-inline", "margin-block", "padding-inline", "padding-block", "inset-inline", "inset-block", "scroll-margin-inline", "scroll-margin-block", "scroll-padding-inline", "scroll-padding-block",
    "border-inline", "border-block", "border-inline-start", "border-inline-end", "border-block-start", "border-block-end", "border-inline-width", "border-block-width", "border-inline-style", "border-block-style", "border-inline-color", "border-block-color",
];
const LOGICAL_SIDES: [&str; 4] = ["block-start", "block-end", "inline-start", "inline-end"];
const SIDED: [&str; 5] = ["margin-", "padding-", "scroll-margin-", "scroll-padding-", "inset-"];
/// The physical longhand of a logical one (CSS Logical 1), for a writing mode and a direction; `None` = it is not logical.
pub(crate) fn physical_name(k: &str, wm: &str, rtl: bool) -> Option<String> {
    let vertical = matches!(wm, "vertical-rl" | "vertical-lr" | "sideways-rl" | "sideways-lr");
    let size = |axis: &str| if (axis == "inline") != vertical { "width" } else { "height" };
    for pre in SIDED {
        if let Some(s) = k.strip_prefix(pre).and_then(|s| physical_side(s, wm, rtl)) {
            return Some(if pre == "inset-" { s.into() } else { format!("{pre}{s}") });
        }
    }
    if let Some(r) = k.strip_prefix("border-") {
        for tail in ["-width", "-style", "-color"] {
            if let Some(s) = r.strip_suffix(tail).and_then(|s| physical_side(s, wm, rtl)) {
                return Some(format!("border-{s}{tail}"));
            }
        }
    }
    let corner = |c: &str| {
        let (a, b) = c.split_once('-')?;
        if !matches!(a, "start" | "end") || !matches!(b, "start" | "end") {
            return None;
        }
        let (x, y) = (physical_side(&format!("block-{a}"), wm, rtl)?, physical_side(&format!("inline-{b}"), wm, rtl)?);
        Some(if matches!(x, "top" | "bottom") { format!("{x}-{y}") } else { format!("{y}-{x}") })
    };
    if let Some(c) = k.strip_prefix("border-").and_then(|r| r.strip_suffix("-radius")).and_then(corner) {
        return Some(format!("border-{c}-radius"));
    }
    if let Some(c) = k.strip_prefix("corner-").and_then(|r| r.strip_suffix("-shape")).and_then(corner) {
        return Some(format!("corner-{c}-shape"));
    }
    for pre in ["", "min-", "max-", "contain-intrinsic-"] {
        if let Some(axis) = k.strip_prefix(pre).and_then(|r| r.strip_suffix("-size")).filter(|a| matches!(*a, "inline" | "block")) {
            return Some(format!("{pre}{}", size(axis)));
        }
    }
    match k {
        "overflow-inline" | "overflow-block" => Some(if size(&k[9..]) == "width" { "overflow-x" } else { "overflow-y" }.into()),
        _ => None,
    }
}
/// The logical longhand that stands for a physical one here (the inverse of `physical_name`); `None` = there is none.
pub(crate) fn logical_name(k: &str, wm: &str, rtl: bool) -> Option<String> {
    let mut each: Vec<String> = Vec::new();
    for s in ["top", "right", "bottom", "left"] {
        for pre in SIDED {
            if (pre == "inset-" && k == s) || k.strip_prefix(pre) == Some(s) {
                each.extend(LOGICAL_SIDES.iter().map(|l| format!("{pre}{l}")));
            }
        }
        for tail in ["-width", "-style", "-color"] {
            if k.strip_prefix("border-").and_then(|r| r.strip_suffix(tail)) == Some(s) {
                each.extend(LOGICAL_SIDES.iter().map(|l| format!("border-{l}{tail}")));
            }
        }
    }
    let four = ["start-start", "start-end", "end-start", "end-end"];
    if k.strip_prefix("border-").and_then(|r| r.strip_suffix("-radius")).is_some_and(|c| FOUR_CORNERS.contains(&c)) {
        each.extend(four.iter().map(|c| format!("border-{c}-radius")));
    }
    if k.strip_prefix("corner-").and_then(|r| r.strip_suffix("-shape")).is_some_and(|c| FOUR_CORNERS.contains(&c)) {
        each.extend(four.iter().map(|c| format!("corner-{c}-shape")));
    }
    for pre in ["", "min-", "max-", "contain-intrinsic-"] {
        if matches!(k.strip_prefix(pre), Some("width" | "height")) {
            each.extend(["inline", "block"].iter().map(|a| format!("{pre}{a}-size")));
        }
    }
    if matches!(k, "overflow-x" | "overflow-y") {
        each.extend(["overflow-inline".to_string(), "overflow-block".to_string()]);
    }
    each.into_iter().find(|l| physical_name(l, wm, rtl).as_deref() == Some(k))
}
const FOUR_CORNERS: [&str; 4] =["top-left", "top-right", "bottom-right", "bottom-left"];
const ONE_CORNERS: [&str; 8] = ["top-left", "top-right", "bottom-right", "bottom-left", "start-start", "start-end", "end-start", "end-end"];
/// A shorthand of the corners: (its corners, does it set shapes, does it set radii); None = not one.
pub(crate) fn corner_shorthand(k: &str) -> Option<(Vec<&'static str>, bool, bool)> {
    match k {
        "corner-shape" => return Some((FOUR_CORNERS.to_vec(), true, false)),
        "corner" => return Some((FOUR_CORNERS.to_vec(), true, true)),
        _ => {}
    }
    if let Some(side) = k.strip_prefix("border-").and_then(|r| r.strip_suffix("-radius")) {
        return side_corners(side).map(|c| (c.to_vec(), false, true));
    }
    let r = k.strip_prefix("corner-")?;
    if let Some(side) = r.strip_suffix("-shape") {
        return side_corners(side).map(|c| (c.to_vec(), true, false));
    }
    if let Some(c) = side_corners(r) {
        return Some((c.to_vec(), true, true));
    }
    ONE_CORNERS.iter().find(|c| **c == r).map(|c| (alloc::vec![*c], true, true))
}
fn is_corner_shape(w: &str) -> bool {
    let l = w.to_ascii_lowercase();
    matches!(l.as_str(), "round" | "scoop" | "bevel" | "notch" | "square" | "squircle") || l.starts_with("superellipse(")
}
/// The value of corner `i` of `n` (1, 2 or 4), copied as `border-radius` copies them.
fn spread<'a>(p: &[&'a str], n: usize, i: usize) -> &'a str {
    let x = if n == 4 { p.get(i).or(if i == 3 { p.get(1) } else { p.get(i.saturating_sub(2)) }) } else { p.get(i) };
    x.or(p.first()).copied().unwrap_or("0")
}
/// The longhands set by a shorthand of the corners (its value already checked by the bridge).
fn corner_decls(k: &str, v: &str) -> Option<Vec<(String, String)>> {
    let (corners, shapes, radii) = corner_shorthand(k)?;
    let t = v.replace('/', " / ");
    let words: Vec<&str> = cut(&t, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).collect();
    let mut out = Vec::new();
    if let [w] = words[..] {
        if matches!(w.to_ascii_lowercase().as_str(), "inherit" | "initial" | "unset" | "revert" | "revert-layer" | "revert-rule") {
            for c in &corners {
                if shapes { out.push((format!("corner-{c}-shape"), w.to_string())); }
                if radii { out.push((format!("border-{c}-radius"), w.to_string())); }
            }
            return Some(out);
        }
    }
    let (s, r): (Vec<&str>, Vec<&str>) = words.iter().partition(|w| shapes && is_corner_shape(w));
    let n = corners.len();
    for (i, c) in corners.iter().enumerate() {
        if shapes {
            out.push((format!("corner-{c}-shape"), if s.is_empty() { "round".to_string() } else { spread(&s, n, i).to_string() }));
        }
    }
    if radii {
        let at = r.iter().position(|w| *w == "/");
        let (mut a, mut b) = match at { Some(i) => (&r[..i], Some(&r[i + 1..])), None => (&r[..], None) };
        // (One corner also takes `across down` without the slash.)
        if n == 1 && b.is_none() && a.len() == 2 {
            b = Some(&a[1..]);
            a = &a[..1];
        }
        for (i, c) in corners.iter().enumerate() {
            let x = if a.is_empty() { "0px" } else { spread(a, n, i) };
            let y = b.filter(|b| !b.is_empty()).map_or(x, |b| spread(b, n, i));
            out.push((format!("border-{c}-radius"), if x == y { x.to_string() } else { format!("{x} {y}") }));
        }
    }
    Some(out)
}

pub(crate) fn declarations(t: &str) -> Vec<Decl> {
    let mut out = Vec::new();
    for d in cut(t, ';') {
        let Some((k, v)) = d.split_once(':') else { continue };
        let k = k.trim();
        let k = if k.starts_with("--") { k.to_string() } else { k.to_ascii_lowercase() };
        let (v, important) = match v.rsplit_once('!') {
            Some((v, w)) if w.trim().eq_ignore_ascii_case("important") => (v.trim(), true),
            _ => (v.trim(), false),
        };
        // (A custom property may be empty: CSS Variables 1, 2.)
        if (v.is_empty() && !k.starts_with("--")) || k.is_empty() || k.contains(|c: char| c.is_whitespace() || c == '{') {
            continue;
        }
        // (CSS Writing Modes 4: what is not of their grammar is no declaration; what is is said as computed.)
        let wrote;
        let v = match flow_keyword(&k, v) {
            Some(Some(t)) => {
                wrote = t;
                wrote.as_str()
            }
            Some(None) => continue,
            None => v,
        };
        let start = out.len();
        let mut add = |k: &str, v: &str| out.push((k.to_string(), v.to_string(), important));
        match k.as_str() {
            "margin" | "padding" => {
                // (A sum stays one value: `calc(1px + 2px)`.)
                let p: Vec<&str> = cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).collect();
                let at = |i: usize| p.get(i).or(if i == 3 { p.get(1) } else { p.get(i.saturating_sub(2)) }).or(p.first()).copied().unwrap_or("0");
                for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    add(&format!("{k}-{side}"), at(i));
                }
            }
            "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
                let (mut width, mut style, mut ink) = ("medium", "none", "currentcolor");
                for w in cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
                    match w.to_ascii_lowercase().as_str() {
                        "none" | "hidden" | "dotted" | "dashed" | "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => style = w,
                        "thin" | "medium" | "thick" | "hairline" => width = w,
                        _ if w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w.starts_with("calc(") => width = w,
                        _ => ink = w,
                    }
                }
                for side in ["top", "right", "bottom", "left"] {
                    if k == "border" || k.ends_with(side) {
                        add(&format!("border-{side}-width"), width);
                        add(&format!("border-{side}-style"), style);
                        add(&format!("border-{side}-color"), ink);
                    }
                }
            }
            "border-width" | "border-style" | "border-color" | "inset" | "scroll-margin" | "scroll-padding" => {
                let p: Vec<&str> = cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).collect();
                let at = |i: usize| p.get(i).or(if i == 3 { p.get(1) } else { p.get(i.saturating_sub(2)) }).or(p.first()).copied().unwrap_or("0");
                for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    match k.split_once('-') {
                        Some(("border", what)) => add(&format!("border-{side}-{what}"), at(i)),
                        Some(_) => add(&format!("{k}-{side}"), at(i)),
                        None => add(side, at(i)),
                    }
                }
            }
            "border-radius" => {
                // (Up to four corners across, `/`, up to four down; a corner with the same two says one.)
                let (a, b) = v.split_once('/').map_or((v, None), |(a, b)| (a, Some(b)));
                fn words(t: &str) -> Vec<&str> {
                    cut(t, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).collect()
                }
                fn at<'a>(p: &[&'a str], i: usize) -> &'a str {
                    p.get(i).or(if i == 3 { p.get(1) } else { p.get(i.saturating_sub(2)) }).or(p.first()).copied().unwrap_or("0")
                }
                let (h, w) = (words(a), b.map(words));
                for (i, corner) in ["top-left", "top-right", "bottom-right", "bottom-left"].iter().enumerate() {
                    let x = at(&h, i);
                    let y = w.as_ref().map_or(x, |w| at(w, i));
                    add(&format!("border-{corner}-radius"), &if x == y { x.to_string() } else { format!("{x} {y}") });
                }
            }
            // (CSS Gaps 1: lists of rules, with repeats; `rule` is both gaps, `rule-width` and its like both of one kind.)
            "column-rule" | "row-rule" | "rule" => {
                if let Some([w, st, c]) = gap_rule(v) {
                    for g in ["column", "row"] {
                        if k == "rule" || k.starts_with(g) {
                            add(&format!("{g}-rule-width"), &w);
                            add(&format!("{g}-rule-style"), &st);
                            add(&format!("{g}-rule-color"), &c);
                        }
                    }
                }
            }
            "rule-width" | "rule-style" | "rule-color" | "rule-break" | "rule-visibility-items" => {
                add(&format!("column-{k}"), v);
                add(&format!("row-{k}"), v);
            }
            // (Where the rules stop: `cap-start cap-end / junction-start junction-end`; `start`, `end` say both of their side.)
            _ if k.contains("rule-inset") && !k.ends_with("-cap-start") && !k.ends_with("-cap-end") && !k.ends_with("-junction-start") && !k.ends_with("-junction-end") => {
                let (gaps, what) = match k.split_once("rule-inset") {
                    Some(("", w)) => (&["column", "row"][..], w),
                    Some(("column-", w)) => (&["column"][..], w),
                    Some(("row-", w)) => (&["row"][..], w),
                    _ => (&[][..], ""),
                };
                let groups: Vec<Vec<&str>> = v.split('/').map(|g| cut(g, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).collect()).collect();
                fn pair<'a>(g: &[&'a str]) -> (&'a str, &'a str) {
                    (g.first().copied().unwrap_or("0px"), g.get(1).or(g.first()).copied().unwrap_or("0px"))
                }
                let first = groups.first().map(|g| pair(g)).unwrap_or(("0px", "0px"));
                let second = groups.get(1).map_or(first, |g| pair(g));
                let sides: &[(&str, &str)] = match what {
                    "" => &[("cap-start", first.0), ("cap-end", first.1), ("junction-start", second.0), ("junction-end", second.1)],
                    "-cap" => &[("cap-start", first.0), ("cap-end", first.1)],
                    "-junction" => &[("junction-start", first.0), ("junction-end", first.1)],
                    "-start" => &[("cap-start", v), ("junction-start", v)],
                    "-end" => &[("cap-end", v), ("junction-end", v)],
                    _ => &[],
                };
                for g in gaps {
                    for (side, x) in sides {
                        add(&format!("{g}-rule-inset-{side}"), x);
                    }
                }
            }
            "outline" => {
                let (mut width, mut style, mut ink) = ("medium", "none", "currentcolor");
                for w in cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
                    match w.to_ascii_lowercase().as_str() {
                        "none" | "auto" | "dotted" | "dashed" | "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => style = w,
                        "thin" | "medium" | "thick" | "hairline" => width = w,
                        _ if w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w.starts_with("calc(") => width = w,
                        _ => ink = w,
                    }
                }
                add("outline-width", width);
                add("outline-style", style);
                add("outline-color", ink);
            }
            "text-decoration" => {
                let (mut line, mut style, mut ink, mut thick) = (String::new(), "solid", "currentcolor", "auto");
                for w in cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
                    match w.to_ascii_lowercase().as_str() {
                        "none" | "underline" | "overline" | "line-through" | "blink" => line = format!("{line}{}{w}", if line.is_empty() { "" } else { " " }),
                        "solid" | "double" | "dotted" | "dashed" | "wavy" => style = w,
                        "auto" | "from-font" => thick = w,
                        _ if w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w.starts_with("calc(") => thick = w,
                        _ => ink = w,
                    }
                }
                add("text-decoration-line", if line.is_empty() { "none" } else { &line });
                add("text-decoration-style", style);
                add("text-decoration-color", ink);
                add("text-decoration-thickness", thick);
            }
            "overflow" | "gap" | "grid-gap" => {
                let (a, b) = v.split_once(char::is_whitespace).map_or((v, v), |(a, b)| (a, b.trim()));
                let names = if k == "overflow" { ("overflow-x", "overflow-y") } else { ("row-gap", "column-gap") };
                add(names.0, a);
                add(names.1, b);
            }
            "container" => {
                // `<name> [ / <type> ]` (CSS Conditional 5, 7.4).
                let (n, t) = v.split_once('/').map_or((v, "normal"), |(n, t)| (n.trim(), t.trim()));
                add("container-name", n);
                add("container-type", t);
            }
            "contain-intrinsic-size" => {
                // One or two values `auto? [none | <length>]` (CSS Sizing 4); the second is the first when missing.
                let mut parts: Vec<String> = Vec::new();
                let mut words = v.split_ascii_whitespace();
                while let Some(w) = words.next() {
                    match w.eq_ignore_ascii_case("auto") {
                        true => parts.push(format!("auto {}", words.next().unwrap_or(""))),
                        false => parts.push(w.to_string()),
                    }
                }
                let a = parts.first().cloned().unwrap_or_default();
                let b = parts.get(1).cloned().unwrap_or_else(|| a.clone());
                add("contain-intrinsic-width", &a);
                add("contain-intrinsic-height", &b);
            }
            "flex" => {
                let (mut grow, mut shrink, mut basis, mut n) = ("1", "1", "0px", 0);
                for w in v.split_ascii_whitespace() {
                    match (w, w.parse::<f64>().is_ok(), n) {
                        ("none", ..) => (grow, shrink, basis) = ("0", "0", "auto"),
                        ("auto", _, 0) => basis = "auto",
                        ("initial", ..) => (grow, shrink, basis) = ("0", "1", "auto"),
                        (w, true, 0) => (grow, n) = (w, 1),
                        (w, true, _) => (shrink, n) = (w, 2),
                        (w, ..) => basis = w,
                    }
                }
                add("flex-grow", grow);
                add("flex-shrink", shrink);
                add("flex-basis", basis);
            }
            // (The logical ones stay logical: which side they are is known only with the writing mode of the element.)
            "margin-inline" | "margin-block" | "padding-inline" | "padding-block" | "inset-inline" | "inset-block" | "scroll-margin-inline" | "scroll-margin-block" | "scroll-padding-inline" | "scroll-padding-block" | "border-inline-width" | "border-block-width" | "border-inline-style" | "border-block-style" | "border-inline-color" | "border-block-color" => {
                let p: Vec<&str> = cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).collect();
                let (a, b) = match p[..] {
                    [a, b] => (a, b),
                    _ => (v, v),
                };
                let (what, tail) = match k.strip_prefix("border-") {
                    Some(r) => ("border", r.split_once('-').map_or("", |x| x.1)),
                    None => (k.rsplit_once('-').map_or("", |x| x.0), ""),
                };
                let axis = if k.contains("inline") { "inline" } else { "block" };
                for (end, v) in ["start", "end"].iter().zip([a, b]) {
                    if tail.is_empty() { add(&format!("{what}-{axis}-{end}"), v) } else { add(&format!("border-{axis}-{end}-{tail}"), v) }
                }
            }
            "border-inline" | "border-block" | "border-inline-start" | "border-inline-end" | "border-block-start" | "border-block-end" => {
                let (mut width, mut style, mut ink) = ("medium", "none", "currentcolor");
                for w in cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
                    match w.to_ascii_lowercase().as_str() {
                        "none" | "hidden" | "dotted" | "dashed" | "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => style = w,
                        "thin" | "medium" | "thick" | "hairline" => width = w,
                        "inherit" | "initial" | "unset" | "revert" | "revert-layer" | "revert-rule" => (width, style, ink) = (w, w, w),
                        _ if w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w.starts_with("calc(") => width = w,
                        _ => ink = w,
                    }
                }
                let r = &k[7..];
                let sides: Vec<String> = if r.contains('-') { alloc::vec![r.to_string()] } else { alloc::vec![format!("{r}-start"), format!("{r}-end")] };
                for side in sides {
                    add(&format!("border-{side}-width"), width);
                    add(&format!("border-{side}-style"), style);
                    add(&format!("border-{side}-color"), ink);
                }
            }
            "transition" | "-webkit-transition" | "animation" | "-webkit-animation" => {
                for (name, v) in motion(k.ends_with("transition"), v) {
                    add(name, &v);
                }
            }
            "font" => {
                // CSS Fonts 4, 2.8: what is wrong sets nothing.
                if let Some(l) = font_longhands(v) {
                    for (k, x) in l {
                        add(k, &x);
                    }
                }
            }
            "font-synthesis" | "font-variant" => {
                if let Some(l) = font_parts(&k, v) {
                    for (k, x) in l {
                        add(k, &x);
                    }
                }
            }
            "mask" => {
                // CSS Masking 1: layers of `image position [/ size] repeat origin clip composite mode`, in any order
                // (the bridge has checked them); `mask-border` goes back to its first values.
                let mut cols: [Vec<String>; 8] = Default::default();
                for l in cut(v, ',') {
                    // (The bridge writes the slash with spaces around it; one inside an address stays there.)
                    let w: Vec<&str> = cut(l, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).collect();
                    let (mut image, mut place, mut size, mut repeat, mut boxes, mut clip, mut composite, mut mode) = (None, Vec::new(), None, Vec::new(), Vec::new(), None, None, None);
                    let mut i = 0;
                    while i < w.len() {
                        let x = w[i];
                        let lx = x.to_ascii_lowercase();
                        match lx.as_str() {
                            "/" => {
                                let n = if w.get(i + 2).is_some_and(|z| z.starts_with(|c: char| c.is_ascii_digit() || c == '.') || z.eq_ignore_ascii_case("auto")) { 2 } else { 1 };
                                size = Some(w[i + 1..(i + 1 + n).min(w.len())].join(" "));
                                i += n;
                            }
                            "repeat" | "repeat-x" | "repeat-y" | "space" | "round" | "no-repeat" => repeat.push(x),
                            "border-box" | "padding-box" | "content-box" | "fill-box" | "stroke-box" | "view-box" => boxes.push(x),
                            "no-clip" => clip = Some(x),
                            "add" | "subtract" | "intersect" | "exclude" => composite = Some(x),
                            "alpha" | "luminance" | "match-source" => mode = Some(x),
                            _ if x == "none" || x.ends_with(')') && !x.starts_with("calc(") => image = Some(x),
                            _ => place.push(x),
                        }
                        i += 1;
                    }
                    let origin = boxes.first().copied().unwrap_or("border-box");
                    let clip = clip.or(boxes.get(1).copied()).unwrap_or(origin);
                    let place = if place.is_empty() { "0% 0%".to_string() } else { place.join(" ") };
                    let row = [image.unwrap_or("none").to_string(), place, size.unwrap_or_else(|| "auto".into()), if repeat.is_empty() { "repeat".into() } else { repeat.join(" ") }, origin.to_string(), clip.to_string(), composite.unwrap_or("add").to_string(), mode.unwrap_or("match-source").to_string()];
                    for (c, x) in cols.iter_mut().zip(row) {
                        c.push(x);
                    }
                }
                for (k, c) in ["mask-image", "mask-position", "mask-size", "mask-repeat", "mask-origin", "mask-clip", "mask-composite", "mask-mode"].iter().zip(&cols) {
                    add(k, &c.join(", "));
                }
                for (k, x) in [("mask-border-source", "none"), ("mask-border-slice", "0"), ("mask-border-width", "auto"), ("mask-border-outset", "0"), ("mask-border-repeat", "stretch")] {
                    add(k, x);
                }
            }
            "background" => {
                let layers = cut(v, ',');
                let (mut images, mut repeats, mut origins, mut clips) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                for l in &layers {
                    let w: Vec<&str> = cut(l.trim(), ' ').into_iter().filter(|w| !w.is_empty()).collect();
                    images.push(w.iter().copied().find(|w| w.starts_with("url(") || (w.ends_with(')') && (w.contains("gradient(") || w.contains("image-set(")))).unwrap_or("none"));
                    repeats.push(w.iter().copied().find(|w| w.starts_with("repeat") || *w == "no-repeat").unwrap_or("repeat"));
                    // (One box is both the origin and the clip, two are the origin then the clip; `border-area` and
                    // `text` are of the clip, and `border-area` puts the origin at the border box: CSS Backgrounds 4.)
                    let boxes: Vec<&str> = w.iter().copied().filter(|w| matches!(w.to_ascii_lowercase().as_str(), "border-box" | "padding-box" | "content-box")).collect();
                    let area = w.iter().any(|w| w.eq_ignore_ascii_case("border-area"));
                    let text = w.iter().any(|w| w.eq_ignore_ascii_case("text"));
                    origins.push(boxes.first().copied().unwrap_or(if area { "border-box" } else { "padding-box" }).to_string());
                    clips.push(match (area, text) {
                        (true, true) => "border-area text".to_string(),
                        (true, false) => "border-area".to_string(),
                        (false, true) => "text".to_string(),
                        _ => boxes.get(1).or(boxes.first()).copied().unwrap_or("border-box").to_string(),
                    });
                    if core::ptr::eq(l, layers.last().unwrap_or(l)) {
                        add("background-color", w.iter().copied().find(|w| !w.starts_with("url(") && color(w).is_some()).unwrap_or("transparent"));
                    }
                }
                add("background-image", &images.join(", "));
                add("background-repeat", &repeats.join(", "));
                add("background-origin", &origins.join(", "));
                add("background-clip", &clips.join(", "));
            }
            _ => {
                for (a, b) in corner_decls(&k, v).unwrap_or_default() {
                    add(&a, &b);
                }
            }
        }
        // (A shorthand with a variable is taken apart when the variables are known: CSS Variables 1, 3.2.)
        if !k.starts_with("--") && crate::inlocuire::substitutes(v) {
            for d in out[start..].iter_mut().filter(|d| d.0 != k && !d.1.starts_with('\u{1}')) {
                d.1 = format!("\u{2}{k}\u{2}{v}");
            }
        }
        // A colour that is none is not a declaration.
        if !(matches!(k.as_str(), "color" | "background-color") && color(v).is_none() && !is_wide(v) && !v.contains('(')) {
            out.push((k.to_string(), v.to_string(), important));
        }
    }
    out
}

/// Does a declaration of `name` say `asked` (or the logical `alias` of it)? `all` says every property but `direction`,
/// `unicode-bidi` and the custom ones (CSS Cascade 4, 3.2).
fn said_by(name: &str, asked: &str, alias: &str) -> bool {
    name == asked || name == alias || (name == "all" && !asked.starts_with("--") && !matches!(asked, "direction" | "unicode-bidi"))
}
const SYNTHESIS: [&str; 4] = ["font-synthesis-weight", "font-synthesis-style", "font-synthesis-small-caps", "font-synthesis-position"];
const VARIANT: [&str; 7] = ["font-variant-ligatures", "font-variant-caps", "font-variant-alternates", "font-variant-numeric", "font-variant-east-asian", "font-variant-position", "font-variant-emoji"];
/// The longhands of `font-synthesis` and `font-variant` (CSS Fonts 4, 3.8 and 6.11); what is wrong sets nothing.
fn font_parts(k: &str, v: &str) -> Option<Vec<(&'static str, String)>> {
    let names: &[&'static str] = if k == "font-synthesis" { &SYNTHESIS } else { &VARIANT };
    if is_wide(v) || crate::inlocuire::substitutes(v) {
        return Some(names.iter().map(|n| (*n, v.to_string())).collect());
    }
    let words: Vec<String> = cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).map(|w| if w.contains('(') { w.to_string() } else { w.to_ascii_lowercase() }).collect();
    if k == "font-synthesis" {
        let mut out = ["none"; 4];
        if !(words.len() == 1 && words[0] == "none") {
            for w in &words {
                let (i, x) = match w.as_str() {
                    "weight" => (0, "auto"),
                    "style" => (1, "auto"),
                    "oblique-only" => (1, "oblique-only"),
                    "small-caps" => (2, "auto"),
                    "position" => (3, "auto"),
                    _ => return None,
                };
                if out[i] != "none" {
                    return None;
                }
                out[i] = x;
            }
        }
        return Some(names.iter().zip(out).map(|(n, x)| (*n, x.to_string())).collect());
    }
    let mut out: Vec<Vec<String>> = alloc::vec![Vec::new(); 7];
    if words.len() == 1 && (words[0] == "normal" || words[0] == "none") {
        out[0].push(words[0].clone());
    } else {
        for w in &words {
            let low = w.to_ascii_lowercase();
            let fun = low.split('(').next().unwrap_or("");
            let i = match low.as_str() {
                "common-ligatures" | "no-common-ligatures" | "discretionary-ligatures" | "no-discretionary-ligatures" | "historical-ligatures" | "no-historical-ligatures" | "contextual" | "no-contextual" => 0,
                "small-caps" | "all-small-caps" | "petite-caps" | "all-petite-caps" | "unicase" | "titling-caps" => 1,
                "historical-forms" => 2,
                _ if low.ends_with(')') && matches!(fun, "stylistic" | "styleset" | "character-variant" | "swash" | "ornaments" | "annotation") => 2,
                "lining-nums" | "oldstyle-nums" | "proportional-nums" | "tabular-nums" | "diagonal-fractions" | "stacked-fractions" | "ordinal" | "slashed-zero" => 3,
                "jis78" | "jis83" | "jis90" | "jis04" | "simplified" | "traditional" | "full-width" | "proportional-width" | "ruby" => 4,
                "sub" | "super" => 5,
                "text" | "emoji" | "unicode" => 6,
                _ => return None,
            };
            out[i].push(w.clone());
        }
    }
    Some(names.iter().zip(out).map(|(n, l)| (*n, if l.is_empty() { "normal".to_string() } else { l.join(" ") })).collect())
}
/// `writing-mode`, `text-orientation`, `text-combine-upright` as computed (CSS Writing Modes 4: the values of SVG 1.1 are
/// the new ones, `sideways-right` is `sideways`, `digits` takes 2 to 4 and is `digits 2` alone). `None` = another property,
/// a keyword of the cascade or a variable; `Some(None)` = not valid.
fn flow_keyword(k: &str, v: &str) -> Option<Option<String>> {
    if !matches!(k, "writing-mode" | "text-orientation" | "text-combine-upright") {
        return None;
    }
    let low = v.to_ascii_lowercase();
    let words: Vec<&str> = low.split_ascii_whitespace().collect();
    if words.len() == 1 && matches!(words[0], "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "revert-rule") || low.contains("var(") || low.contains("attr(") {
        return None;
    }
    let one = |l: &[&str]| -> Option<String> { (words.len() == 1 && l.contains(&words[0])).then(|| words[0].to_string()) };
    Some(match k {
        "writing-mode" => match words.as_slice() {
            ["lr" | "lr-tb" | "rl" | "rl-tb"] => Some("horizontal-tb".into()),
            ["tb" | "tb-rl"] => Some("vertical-rl".into()),
            _ => one(&["horizontal-tb", "vertical-rl", "vertical-lr", "sideways-rl", "sideways-lr"]),
        },
        "text-orientation" => match words.as_slice() {
            ["sideways-right"] => Some("sideways".into()),
            _ => one(&["mixed", "upright", "sideways"]),
        },
        _ => {
            // (`digits+3` is `digits` and `+3`.)
            let t = low.trim();
            match t.strip_prefix("digits") {
                Some(rest) if rest.trim().is_empty() => Some("digits 2".into()),
                Some(rest) if rest.starts_with(|c: char| c.is_ascii_whitespace() || c == '+') => digits_count(rest.trim()).map(|n| format!("digits {n}")),
                _ => one(&["none", "all"]),
            }
        }
    })
}
/// The number of `digits`: an integer of 2 to 4, also as a sum of integers (no `1.0`, and a division only if it is exact).
fn digits_count(t: &str) -> Option<u32> {
    let whole = |w: &str| w.trim_start_matches(['+', '-']).bytes().all(|b| b.is_ascii_digit()) && !w.trim_start_matches(['+', '-']).is_empty();
    let n: i64 = if let Some(inner) = t.strip_prefix("calc(").and_then(|x| x.strip_suffix(')')) {
        let l: Vec<&str> = inner.split_ascii_whitespace().collect();
        if l.is_empty() || l.len() % 2 == 0 || !l.iter().step_by(2).all(|w| whole(w)) || !l.iter().skip(1).step_by(2).all(|o| matches!(*o, "+" | "-" | "*" | "/")) {
            return None;
        }
        // (Products first, then sums.)
        let mut sum = 0i64;
        let mut term: i64 = l[0].parse().ok()?;
        let mut sign = 1i64;
        for pair in l[1..].chunks(2) {
            let x: i64 = pair[1].parse().ok()?;
            match pair[0] {
                "*" => term = term.checked_mul(x)?,
                "/" if x != 0 && term % x == 0 => term /= x,
                "/" => return None,
                o => {
                    sum = sum.checked_add(sign.checked_mul(term)?)?;
                    sign = if o == "+" { 1 } else { -1 };
                    term = x;
                }
            }
        }
        sum.checked_add(sign.checked_mul(term)?)?
    } else if whole(t) {
        t.parse().ok()?
    } else {
        return None;
    };
    (2..=4).contains(&n).then_some(n as u32)
}

/// What a shorthand taken apart later (`"\u{2}margin\u{2}1px 2px"`, its variables known now) says of `longhand`
/// (or of `alias`, the logical one that stands for it); `None` = the shorthand is not valid so.
fn later_part(v: &str, longhand: &str, alias: &str) -> Option<Option<String>> {
    let (k, rest) = v.strip_prefix('\u{2}')?.split_once('\u{2}')?;
    let l = declarations(&format!("{k}:{rest}"));
    Some(l.into_iter().find(|d| (d.0 == longhand || d.0 == alias) && !d.1.starts_with('\u{2}')).map(|d| d.1))
}

/// The declarations of a block, and what is nested in it.
fn nested(body: &str) -> (String, String) {
    let (mut own, mut inside, mut rest) = (String::new(), String::new(), body);
    while let Some(open) = cut(rest, '{').first().map(|h| h.len()).filter(|n| *n < rest.len()) {
        let from = cut(&rest[..open], ';').split_last().map_or(0, |(last, _)| open - last.len());
        own.push_str(&rest[..from]);
        let len = cut(&rest[open + 1..], '}')[0].len();
        let end = (open + len + 2).min(rest.len());
        inside.push_str(&rest[from..end]);
        rest = &rest[end..];
    }
    own.push_str(rest);
    (own, inside)
}

/// Does a list of media queries count in a window of this size? (What is not known here does not.)
pub(crate) fn media(list: &str, view: (f64, f64)) -> bool {
    crate::medii::matches(list, &crate::medii::View::plain(view.0, view.1))
}

fn rules(t: &str, out: &mut Vec<Rule>, view: (f64, f64)) {
    rules_in(t, "", false, out, 0, view, &mut Namespaces::default(), &None, &Rc::from(""), &None);
}
/// Anonymous layers are each a layer of their own.
static ANONYMOUS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// A layer name of `@layer` (`a.b`, idents without spaces); `None` = not valid.
fn layer_name(t: &str) -> Option<&str> {
    let t = t.trim();
    (!t.is_empty() && t.split('.').all(|w| is_ident(w) && !is_wide(w) && !w.eq_ignore_ascii_case("default"))).then_some(t)
}
/// Under the layer `above`, the layer `name`.
fn sub_layer(above: &str, name: &str) -> Rc<str> {
    if above.is_empty() { Rc::from(name) } else { Rc::from(format!("{above}.{name}").as_str()) }
}
/// A rule that says that a layer is there.
fn layer_mark(out: &mut Vec<Rule>, layer: Rc<str>, spaces: &Namespaces) {
    if let Ok(l) = selectors::read(":not(*)", spaces, false, false) {
        for on in l.each() {
            out.push(Rule { weight: on.weight(), on, place: Place::Here, pseudo: "\u{2}".into(), decls: Rc::default(), starting: false, registered: None, when: None, layer: layer.clone(), scope: None });
        }
    }
}
/// `@layer a, b;` statements in a piece of text between rules.
fn layer_statements(t: &str, out: &mut Vec<Rule>, spaces: &Namespaces, layer: &Rc<str>) {
    for st in cut(t, ';') {
        let st = st.trim();
        let Some(names) = st.strip_prefix("@layer").filter(|r| r.starts_with(|c: char| c.is_ascii_whitespace())) else { continue };
        let names: Option<Vec<&str>> = cut(names, ',').into_iter().map(layer_name).collect();
        for n in names.into_iter().flatten() {
            layer_mark(out, sub_layer(layer, n), spaces);
        }
    }
}
/// `above` = the selector of the rule around them.
#[allow(clippy::too_many_arguments)]
fn rules_in(t: &str, above: &str, starting: bool, out: &mut Vec<Rule>, depth: u32, view: (f64, f64), spaces: &mut Namespaces, when: &Option<Rc<When>>, layer: &Rc<str>, scope: &Option<Rc<Scope>>) {
    // (Deeper inside `@scope`, which pages nest more: CSS Cascade 6.)
    if depth > if scope.is_some() { 100 } else { 8 } {
        return;
    }
    let mut rest = t;
    while let Some(open) = cut(rest, '{').first().map(|h| h.len()).filter(|n| *n < rest.len()) {
        let head = rest[..open].rsplit(';').next().unwrap_or("").trim();
        if rest[..open].contains("@layer") {
            let before = &rest[..open];
            layer_statements(&before[..before.len() - before.rsplit(';').next().unwrap_or("").len()], out, spaces, layer);
        }
        if depth == 0 && rest[..open].contains("@namespace") {
            cut(&rest[..open], ';').into_iter().for_each(|t| namespace(t.trim(), spaces));
        }
        let inside = &rest[open + 1..];
        let body = cut(inside, '}')[0];
        rest = inside.get(body.len() + 1..).unwrap_or("");
        let start = head == "@starting-style";
        // (A wrong prelude drops the rule; a good one holds for some elements only: CSS Conditional 5, 7.)
        let container = head.strip_prefix("@container").filter(|r| r.is_empty() || r.starts_with(|c: char| c.is_ascii_whitespace() || c == '(')).map(crate::containere::read);
        if matches!(container, Some(None)) {
            continue;
        }
        let queried = container.is_some();
        let inner = match container {
            Some(Some(conditions)) => Some(Rc::new(When { conditions, above: when.clone() })),
            _ => when.clone(),
        };
        // (A layer block: named, or a layer of its own; a wrong name drops it.)
        let layered = head.strip_prefix("@layer").filter(|r| r.is_empty() || r.starts_with(|c: char| c.is_ascii_whitespace())).map(|r| {
            if r.trim().is_empty() {
                Some(sub_layer(layer, &format!("\u{0}{}", ANONYMOUS.fetch_add(1, core::sync::atomic::Ordering::Relaxed))))
            } else {
                layer_name(r).map(|n| sub_layer(layer, n))
            }
        });
        if matches!(layered, Some(None)) {
            continue;
        }
        let in_layer = match &layered {
            Some(Some(l)) => {
                layer_mark(out, l.clone(), spaces);
                l.clone()
            }
            _ => layer.clone(),
        };
        // (`@supports`: only what is surely known here holds; CSS Conditional 3, 6.)
        let supported = || head.strip_prefix("@supports").filter(|r| r.starts_with(|c: char| c.is_ascii_whitespace() || c == '(')).is_some_and(|c| crate::inlocuire::supports(c, &|k| INHERITED.contains(&k) || KNOWN_ELSE.contains(&k)));
        if start || queried || layered.is_some() || head.strip_prefix("@media").is_some_and(|m| media(m, view)) || supported() {
            if above.is_empty() {
                rules_in(body, "", starting || start, out, depth + 1, view, spaces, &inner, &in_layer, scope);
            } else {
                let mut t = String::from(above);
                t.push('{');
                t.push_str(body);
                t.push('}');
                rules_in(&t, "", starting || start, out, depth + 1, view, spaces, &inner, &in_layer, scope);
            }
        } else if let Some(prelude) = head.strip_prefix("@scope").filter(|r| r.is_empty() || r.starts_with(|c: char| c.is_ascii_whitespace() || c == '(')) {
            // (Inside a style rule the roots are what it selects; a wrong prelude drops the rule.)
            let Some((start, end)) = scope_prelude(prelude, above) else { continue };
            let read = |t: &str, spaces: &Namespaces| selectors::read(t, spaces, true, false).ok();
            let start = match start {
                Some(t) => match read(&t, spaces) {
                    Some(l) => Some(l),
                    None => continue,
                },
                None => None,
            };
            // (`to (.b)` is `to (:scope .b)`: the root is a limit only when the selector says `:scope` or `&`.)
            let end = end.map(|t| cut(&t, ',').into_iter().map(|h| {
                let h = h.trim();
                if h.to_ascii_lowercase().contains(":scope") || h.contains('&') || h.starts_with(['>', '+', '~']) { h.to_string() } else { format!(":where(:scope) {h}") }
            }).collect::<Vec<_>>().join(","));
            let end = match end {
                Some(t) => match read(&t, spaces) {
                    Some(l) => Some(l),
                    None => continue,
                },
                None => None,
            };
            let inner = Some(Rc::new(Scope { start, end, up: scope.clone() }));
            // (Declarations said right in it are for the root, in their place among the rules: `:where(:scope) { … }`, CSS
            // Cascade 6, 2.5.4.)
            let mut t = String::new();
            let said = |t: &mut String, between: &str| {
                let mut run = String::new();
                for st in cut(between, ';') {
                    if st.trim_start().starts_with('@') {
                        if !run.is_empty() {
                            t.push_str(&format!(":where(:scope){{{run}}}"));
                            run.clear();
                        }
                        t.push_str(st);
                        t.push(';');
                    } else if st.contains(':') {
                        run.push_str(st);
                        run.push(';');
                    }
                }
                if !run.is_empty() {
                    t.push_str(&format!(":where(:scope){{{run}}}"));
                }
            };
            let mut left = body;
            while let Some(open) = cut(left, '{').first().map(|h| h.len()).filter(|n| *n < left.len()) {
                let from = cut(&left[..open], ';').split_last().map_or(0, |(last, _)| open - last.len());
                said(&mut t, &left[..from]);
                let len = cut(&left[open + 1..], '}')[0].len();
                let end = (open + len + 2).min(left.len());
                t.push_str(&left[from..end]);
                left = &left[end..];
            }
            said(&mut t, left);
            rules_in(&t, "", starting, out, depth + 1, view, spaces, when, layer, &inner);
        } else if let Some(name) = head.strip_prefix("@property") {
            if let (Some(r), Ok(l)) = (registered_rule(name, body), selectors::read(":not(*)", spaces, false, false)) {
                for on in l.each() {
                    out.push(Rule { weight: on.weight(), on, place: Place::Here, pseudo: "\u{1}".into(), decls: Rc::default(), starting, registered: Some(r.clone()), when: None, layer: layer.clone(), scope: None });
                }
            }
        } else if !head.starts_with('@') {
            let full;
            let head = if above.is_empty() {
                head
            } else {
                full = cut(head, ',').into_iter().map(|h| if h.contains('&') { h.replace('&', &format!(":is({above})")) } else { format!(":is({above}) {h}") }).collect::<Vec<_>>().join(",");
                &full
            };
            // (In `@scope` a selector without `:scope` or `&` speaks of what is below the root: `:where(:scope) …`; `&` is the
            // root, as strong as `<scope-start>`; CSS Cascade 6, 2.5.2.)
            let within;
            let head = match scope.as_ref().filter(|_| above.is_empty()) {
                Some(_) => {
                    let and = ":where(:scope)";
                    within = cut(head, ',').into_iter().map(|h| {
                        let h = h.trim();
                        let low = h.to_ascii_lowercase();
                        if low.contains(":scope") {
                            h.to_string()
                        } else if h.contains('&') {
                            h.replace('&', and)
                        } else {
                            format!(":where(:scope) {h}")
                        }
                    }).collect::<Vec<_>>().join(",");
                    &within
                }
                None => head,
            };
            let (body, more) = if body.contains('{') { nested(body) } else { (body.to_string(), String::new()) };
            if let Ok(l) = selectors::read(head, spaces, false, false) {
                let decls = Rc::new(declarations(&body));
                for on in l.each() {
                    let place = match on.tail().first() {
                        Some(t) if t.slotted.is_some() => Place::Slotted,
                        Some(t) if t.parts.is_some() => Place::Part,
                        _ => Place::Here,
                    };
                    let own = &on.tail()[(place != Place::Here) as usize..];
                    // (Nobody points at a pseudo-element here; only the place of those of a view transition is known.)
                    let only = |t: &crate::selectors::Pseudo| t.text.starts_with("::view-transition-") && t.after.iter().all(|a| matches!(a, Simple::Only { same_type: false }));
                    if own.iter().any(|t| !t.after.is_empty() && !only(t)) {
                        continue;
                    }
                    let mut pseudo: String = own.iter().map(|t| t.text.as_str()).collect();
                    if own.iter().any(|t| !t.after.is_empty()) {
                        pseudo.push_str(":only-child");
                    }
                    out.push(Rule { weight: on.weight(), on, place, pseudo, decls: decls.clone(), starting, registered: None, when: when.clone(), layer: layer.clone(), scope: scope.clone() });
                }
            }
            if !more.is_empty() {
                rules_in(&more, head, starting, out, depth + 1, view, spaces, when, layer, scope);
            }
        }
    }
    if rest.contains("@layer") {
        layer_statements(rest, out, spaces, layer);
    }
}

/// Is this a `font-style` (CSS Fonts 4: `normal | italic | left | right | oblique <angle>?`)? A bare angle is not.
fn font_style_ok(v: &str) -> bool {
    let w: Vec<String> = v.split_ascii_whitespace().map(|x| x.to_ascii_lowercase()).collect();
    match w.as_slice() {
        [a] => matches!(a.as_str(), "normal" | "italic" | "oblique" | "left" | "right") || is_wide_keyword(a),
        [a, b] => a == "oblique" && (["deg", "grad", "rad", "turn"].iter().any(|u| b.strip_suffix(u).is_some_and(|n| n.parse::<f64>().is_ok())) || b.contains('(')),
        _ => false,
    }
}
/// The longhands of the shorthand `font` (CSS Fonts 4, 2.8), those it sets back to their first values included; None = it is wrong.
fn font_longhands(v: &str) -> Option<Vec<(&'static str, String)>> {
    // (A `/` is a word of its own, also when it is written next to a size.)
    let mut words: Vec<&str> = Vec::new();
    for w in cut(v, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
        let mut rest = w;
        while let Some(i) = slash_at(rest) {
            if i > 0 {
                words.push(&rest[..i]);
            }
            words.push("/");
            rest = &rest[i + 1..];
        }
        if !rest.is_empty() {
            words.push(rest);
        }
    }
    let low = |w: &str| w.to_ascii_lowercase();
    let math = |w: &str| MATH.iter().any(|f| low(w).starts_with(f)) && w.ends_with(')');
    // (`calc()` with a unit is a size; without one, a weight.)
    let unitless = |w: &str| !w.bytes().enumerate().any(|(i, c)| (c.is_ascii_alphabetic() || c == b'%') && w.as_bytes().get(i.wrapping_sub(1)).is_some_and(|b| b.is_ascii_digit() || *b == b'.'));
    const SYSTEM: [&str; 6] = ["caption", "icon", "menu", "message-box", "small-caption", "status-bar"];
    const WIDTHS: [&str; 8] = ["ultra-condensed", "extra-condensed", "condensed", "semi-condensed", "semi-expanded", "expanded", "extra-expanded", "ultra-expanded"];
    const SIZES: [&str; 11] = ["xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large", "larger", "smaller", "math"];
    let (mut style, mut caps, mut weight, mut width): (Option<String>, Option<&str>, Option<String>, Option<&str>) = (None, None, None, None);
    let (size, line, family);
    if let [one] = words.as_slice() {
        if SYSTEM.contains(&low(one).as_str()) {
            // (The fonts of the system: those of the interface here.)
            (size, line, family) = ("13px".to_string(), "normal".to_string(), "system-ui".to_string());
            return Some(font_all(None, None, None, None, size, line, family));
        }
    }
    let mut i = 0;
    let mut before = 0;
    loop {
        let w = *words.get(i)?;
        let l = low(w);
        let size_like = SIZES.contains(&l.as_str()) || dimension(w).is_some_and(|(n, u)| n >= 0.0 && (u == "%" || ABSOLUTE.iter().chain(VIEWPORT).chain(RELATIVE).any(|x| u.eq_ignore_ascii_case(x)) || (u.is_empty() && n == 0.0))) || (math(w) && !unitless(w));
        if size_like {
            break;
        }
        before += 1;
        if before > 4 || is_wide_keyword(&l) {
            return None;
        }
        match l.as_str() {
            "normal" => {}
            "italic" if style.is_none() => style = Some("italic".into()),
            "oblique" if style.is_none() => {
                // (An angle may follow, between -90deg and 90deg.)
                let a = words.get(i + 1).copied().filter(|a| part_of("angle", a) && !(math(a) && unitless(a)));
                match a {
                    Some(a) => {
                        if let Some((n, _)) = dimension(a).filter(|(_, u)| u.eq_ignore_ascii_case("deg")) {
                            if !(-90.0..=90.0).contains(&n) {
                                return None;
                            }
                        }
                        style = Some(format!("oblique {a}"));
                        i += 1;
                    }
                    None => style = Some("oblique".into()),
                }
            }
            "small-caps" if caps.is_none() => caps = Some("small-caps"),
            "bold" | "bolder" | "lighter" if weight.is_none() => weight = Some(l.clone()),
            _ if weight.is_none() && (dimension(w).is_some_and(|(n, u)| u.is_empty() && (1.0..=1000.0).contains(&n)) || (math(w) && unitless(w))) => weight = Some(w.to_string()),
            _ if width.is_none() && WIDTHS.contains(&l.as_str()) => width = WIDTHS.iter().find(|x| **x == l).copied(),
            _ => return None,
        }
        i += 1;
    }
    size = words[i].to_string();
    i += 1;
    if words.get(i) == Some(&"/") {
        let h = *words.get(i + 1)?;
        let ok = h.eq_ignore_ascii_case("normal") || dimension(h).is_some_and(|(n, u)| n >= 0.0 && (u.is_empty() || u == "%" || ABSOLUTE.iter().chain(VIEWPORT).chain(RELATIVE).any(|x| u.eq_ignore_ascii_case(x)))) || math(h);
        if !ok {
            return None;
        }
        line = h.to_string();
        i += 2;
    } else {
        line = "normal".into();
    }
    let rest = &words[i..];
    if rest.is_empty() || rest.iter().any(|w| is_wide_keyword(&low(w)) || *w == "/") || rest[0].starts_with(',') || rest[rest.len() - 1].ends_with(',') {
        return None;
    }
    family = rest.join(" ");
    Some(font_all(style, caps, weight, width, size, line, family))
}
/// Where a `/` stands in a word, out of brackets and quotes.
fn slash_at(w: &str) -> Option<usize> {
    let (mut depth, mut quote) = (0i32, None);
    for (i, c) in w.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, '/') if depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}
#[allow(clippy::too_many_arguments)]
fn font_all(style: Option<String>, caps: Option<&str>, weight: Option<String>, width: Option<&str>, size: String, line: String, family: String) -> Vec<(&'static str, String)> {
    let mut out = alloc::vec![
        ("font-style", style.unwrap_or_else(|| "normal".into())),
        ("font-variant-caps", caps.unwrap_or("normal").into()),
        ("font-weight", weight.unwrap_or_else(|| "normal".into())),
        ("font-stretch", width.unwrap_or("normal").into()),
        ("font-size", size),
        ("line-height", line),
        ("font-family", family),
    ];
    for (k, x) in [
        ("font-variant-ligatures", "normal"), ("font-variant-numeric", "normal"), ("font-variant-east-asian", "normal"), ("font-variant-alternates", "normal"),
        ("font-variant-position", "normal"), ("font-variant-emoji", "normal"), ("font-size-adjust", "none"), ("font-kerning", "auto"), ("font-feature-settings", "normal"),
        ("font-variation-settings", "normal"), ("font-language-override", "normal"), ("font-optical-sizing", "auto"),
    ] {
        out.push((k, x.into()));
    }
    out
}
/// A number written short (six decimals at most).
fn fmt_num(n: f64) -> String {
    let r = (n.abs() * 1e6 + 0.5) as u64 as f64 / 1e6;
    format!("{}", if n < 0.0 { -r } else { r })
}
/// Computed values of the longhands of letters (CSS Fonts 4): `ex-height` is not said in `font-size-adjust`; the widths are
/// percentages; tags of `font-feature-settings` and `font-variation-settings` once each (the last one), in order.
fn font_computed(property: &str, v: &str) -> Option<String> {
    let t = v.trim();
    match property {
        "font-size-adjust" => {
            let low = t.to_ascii_lowercase();
            low.strip_prefix("ex-height").filter(|r| r.starts_with(char::is_whitespace)).map(|r| r.trim().to_string())
        }
        // (A number between 1 and 1000; `normal` is 400.)
        "font-weight" => match t {
            "normal" => Some("400".into()),
            _ => t.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| fmt_num(n.clamp(1.0, 1000.0))),
        },
        // (The angle of `oblique` between -90deg and 90deg; `oblique 0deg` is `normal`.)
        "font-style" => {
            let a = t.to_ascii_lowercase();
            let deg = a.strip_prefix("oblique ")?.trim().strip_suffix("deg")?.parse::<f64>().ok()?;
            let d = deg.clamp(-90.0, 90.0);
            Some(if d == 0.0 { "normal".into() } else { format!("oblique {}deg", fmt_num(d)) })
        }
        "font-stretch" | "font-width" => Some(
            match t.to_ascii_lowercase().as_str() {
                "ultra-condensed" => "50%",
                "extra-condensed" => "62.5%",
                "condensed" => "75%",
                "semi-condensed" => "87.5%",
                "normal" => "100%",
                "semi-expanded" => "112.5%",
                "expanded" => "125%",
                "extra-expanded" => "150%",
                "ultra-expanded" => "200%",
                _ => return None,
            }
            .into(),
        ),
        "font-palette" if t.len() > 12 && t[..12].eq_ignore_ascii_case("palette-mix(") => palette_mix(t),
        "font-feature-settings" | "font-variation-settings" if t.starts_with(['"', '\'']) && !t.contains('(') => {
            let mut l: Vec<(String, String)> = Vec::new();
            for item in cut(t, ',') {
                let item = item.trim();
                let q = item.chars().next()?;
                let end = item[1..].find(q)? + 1;
                let (tag, rest) = (&item[1..end], item[end + 1..].trim());
                l.retain(|x| x.0 != tag);
                // (`1` and `on` are not said, `off` is `0`: the shortest form.)
                let rest = match rest.to_ascii_lowercase().as_str() {
                    "1" | "on" if property == "font-feature-settings" => "",
                    "off" if property == "font-feature-settings" => "0",
                    _ => rest,
                };
                l.push((tag.to_string(), rest.to_string()));
            }
            l.sort();
            Some(l.iter().map(|(t, r)| if r.is_empty() { format!("\"{t}\"") } else { format!("\"{t}\" {r}") }).collect::<Vec<_>>().join(", "))
        }
        _ => None,
    }
}
/// `palette-mix()` as computed (CSS Fonts 4, 9.3): `in oklab` and `shorter hue` are not said, the missing percentages share
/// what is left, two halves or one whole are not said.
fn palette_mix(t: &str) -> Option<String> {
    let inner = t.get(12..)?.strip_suffix(')')?;
    let mut parts = cut(inner, ',').into_iter().map(str::trim).peekable();
    let mut how = String::new();
    if let Some(first) = parts.peek() {
        let w: Vec<String> = cut(first, ' ').into_iter().map(str::trim).filter(|x| !x.is_empty()).map(|x| x.to_ascii_lowercase()).collect();
        if w.first().is_some_and(|x| x == "in") {
            parts.next();
            let mut w = w[1..].to_vec();
            if w.first().is_some_and(|x| x == "xyz") {
                w[0] = "xyz-d65".into();
            }
            if w.get(1).is_some_and(|x| x == "shorter") {
                w.truncate(1);
            }
            if w.first().is_some_and(|x| x != "oklab") {
                how = format!("in {}, ", w.join(" "));
            }
        }
    }
    let mut all: Vec<(String, Option<String>)> = Vec::new();
    for item in parts {
        let words: Vec<&str> = cut(item, ' ').into_iter().map(str::trim).filter(|x| !x.is_empty()).collect();
        let at = words.iter().position(|w| w.ends_with('%') || w.to_ascii_lowercase().starts_with("calc("));
        let name = match (words.len(), at) {
            (1, None) => words[0],
            (2, Some(i)) => words[1 - i],
            _ => return None,
        };
        let name = if name.len() > 12 && name[..12].eq_ignore_ascii_case("palette-mix(") { palette_mix(name)? } else { name.to_string() };
        all.push((name, at.map(|i| words[i].to_string())));
    }
    if all.iter().all(|x| x.1.as_ref().is_none_or(|p| p.strip_suffix('%').is_some_and(|n| n.parse::<f64>().is_ok()))) {
        let pct = |p: &Option<String>| p.as_ref().and_then(|p| p.strip_suffix('%')?.parse::<f64>().ok());
        let sum: f64 = all.iter().filter_map(|x| pct(&x.1)).sum();
        let open = all.iter().filter(|x| x.1.is_none()).count();
        if open > 0 && open < all.len() {
            let each = format!("{}%", fmt_num((100.0 - sum).max(0.0) / open as f64));
            for x in all.iter_mut().filter(|x| x.1.is_none()) {
                x.1 = Some(each.clone());
            }
        }
        if all.len() == 2 && all.iter().all(|x| pct(&x.1) == Some(50.0)) || all.len() == 1 && pct(&all[0].1) == Some(100.0) {
            for x in all.iter_mut() {
                x.1 = None;
            }
        }
    }
    let l: Vec<String> = all.into_iter().map(|(n, p)| match p { Some(p) => format!("{n} {p}"), None => n }).collect();
    Some(format!("palette-mix({how}{})", l.join(", ")))
}
/// The element of a document.
fn element_of<P: Pagina>(p: &P, doc: Node) -> Option<Node> {
    let mut c = p.first_child(doc);
    while let Some(x) = c {
        if p.kind(x) == Some(NodeKind::Element) {
            return Some(x);
        }
        c = p.next_sibling(x);
    }
    None
}
/// The prelude of `@scope`: (`<scope-start>`, `<scope-end>`) as text; `None` = not valid. In a style rule, what it selects is the
/// start when none is said, and `&` in the start is it.
fn scope_prelude(t: &str, above: &str) -> Option<(Option<String>, Option<String>)> {
    let paren = |t: &str| -> Option<(String, usize)> {
        let t2 = t.strip_prefix('(')?;
        let mut depth = 1;
        for (i, c) in t2.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        let inside = t2[..i].trim();
                        return (!inside.is_empty()).then(|| (inside.to_string(), i + 2));
                    }
                }
                _ => {}
            }
        }
        None
    };
    let mut rest = t.trim();
    let mut start = None;
    if rest.starts_with('(') {
        let (s, n) = paren(rest)?;
        start = Some(s);
        rest = rest[n..].trim_start();
    }
    let mut end = None;
    if rest.len() >= 2 && rest[..2].eq_ignore_ascii_case("to") {
        let r = rest[2..].trim_start();
        if !r.starts_with('(') {
            return None;
        }
        let (e, n) = paren(r)?;
        end = Some(e);
        rest = r[n..].trim_start();
    }
    if !rest.is_empty() {
        return None;
    }
    if !above.is_empty() {
        start = Some(match start {
            Some(s) => cut(&s, ',').into_iter().map(|h| if h.contains('&') { h.replace('&', &format!(":is({above})")) } else { format!(":is({above}) {}", h.trim()) }).collect::<Vec<_>>().join(","),
            None => above.to_string(),
        });
    }
    Some((start, end))
}

/// `@namespace svg url(…)`
fn namespace(t: &str, spaces: &mut Namespaces) {
    let Some(rest) = t.strip_prefix("@namespace").map(str::trim) else { return };
    let at = rest.find("url(").or_else(|| rest.find(['"', '\''])).unwrap_or(rest.len());
    let (name, uri) = (rest[..at].trim(), rest[at..].trim());
    let uri = uri.strip_prefix("url(").and_then(|u| u.strip_suffix(')')).unwrap_or(uri).trim().trim_matches(['"', '\'']).to_string();
    if name.is_empty() { spaces.default = Some(uri) } else { spaces.named.push((name.replace('\\', ""), uri)) }
}

/// Attributes of SVG elements that count as rules of no weight (SVG 2, 6.6).
const FROM_ATTRS: &[&str] = &[
    "alignment-baseline", "baseline-shift", "clip-path", "clip-rule", "color", "color-interpolation", "color-interpolation-filters", "cursor", "direction", "display", "dominant-baseline", "fill", "fill-opacity", "fill-rule", "filter", "flood-color",
    "flood-opacity", "font-family", "font-size", "font-size-adjust", "font-stretch", "font-style", "font-variant", "font-weight", "glyph-orientation-vertical", "image-rendering", "letter-spacing", "lighting-color", "marker-end", "marker-mid", "marker-start", "mask",
    "opacity", "overflow", "paint-order", "pointer-events", "shape-rendering", "stop-color", "stop-opacity", "stroke", "stroke-dasharray", "stroke-dashoffset", "stroke-linecap",
    "stroke-linejoin", "stroke-miterlimit", "stroke-opacity", "stroke-width", "text-anchor", "text-decoration", "text-rendering", "unicode-bidi", "vector-effect", "visibility", "white-space",
    "word-spacing", "writing-mode",
];
/// The "global view transition user agent style sheet" of CSS View Transitions 1 (section 7), as the standard writes it
/// (only the lengths of 0 with their unit, as they are read back).
const TRANSITION_SHEET: &str = ":root::view-transition { position: absolute; inset: 0px; }
:root::view-transition-group(*) { position: absolute; top: 0px; left: 0px; animation-duration: 0.25s; animation-fill-mode: both; }
:root::view-transition-image-pair(*) { position: absolute; inset: 0px; }
:root::view-transition-old(*), :root::view-transition-new(*) { position: absolute; inset-block-start: 0px; inline-size: 100%; block-size: auto; }
:root::view-transition-image-pair(*), :root::view-transition-old(*), :root::view-transition-new(*) { animation-duration: inherit; animation-fill-mode: inherit; animation-delay: inherit; animation-timing-function: inherit; animation-iteration-count: inherit; animation-direction: inherit; animation-play-state: inherit; }";
/// More properties that `supports()` in `if()` knows, besides the inherited ones and those with a starting value here.
const KNOWN_ELSE: &[&str] = &[
    "display", "position", "width", "height", "min-width", "min-height", "max-width", "max-height", "top", "right", "bottom", "left", "inset", "float", "clear", "overflow", "overflow-x", "overflow-y", "z-index", "opacity", "transform",
    "transform-origin", "translate", "rotate", "scale", "background", "background-color", "background-image", "border", "border-width", "border-style", "border-color", "border-radius", "outline", "margin", "padding", "flex", "flex-direction",
    "flex-wrap", "flex-grow", "flex-shrink", "flex-basis", "grid", "grid-template-columns", "grid-template-rows", "gap", "row-gap", "column-gap", "align-items", "align-self", "align-content", "justify-content", "justify-items",
    "justify-self", "order", "box-sizing", "box-shadow", "content", "filter", "transition", "animation", "aspect-ratio", "contain", "container", "container-type", "container-name", "vertical-align", "text-decoration", "mask", "clip-path",
];
const INHERITED: &[&str] = &[
    "clip-rule", "color-interpolation", "dominant-baseline", "fill", "fill-opacity", "fill-rule", "image-rendering", "marker-end", "marker-mid", "marker-start", "paint-order", "shape-rendering",
    "stroke", "stroke-dasharray", "stroke-dashoffset", "stroke-linecap", "stroke-linejoin", "stroke-miterlimit", "stroke-opacity", "stroke-width", "text-anchor", "text-rendering", "word-spacing", "writing-mode",
    "text-orientation", "text-combine-upright",
    "color", "visibility", "cursor", "direction", "font-family", "font-size", "font-style", "font-weight", "letter-spacing", "line-height", "list-style-type", "pointer-events", "text-align", "text-indent", "text-transform", "white-space", "word-spacing", "text-shadow",
    // (Also inherited, CSS 2 and the CSS modules: what the tests of animations ask for.)
    "border-spacing", "border-collapse", "caption-side", "empty-cells", "quotes", "tab-size", "orphans", "widows", "hyphens", "list-style-position", "list-style-image",
    "font-stretch", "font-size-adjust", "font-variation-settings", "font-feature-settings", "font-kerning", "accent-color", "caret-color", "text-underline-offset",
    "font-language-override", "font-optical-sizing", "font-synthesis-weight", "font-synthesis-style", "font-synthesis-small-caps", "font-synthesis-position",
    "font-variant-alternates", "font-variant-caps", "font-variant-east-asian", "font-variant-emoji", "font-variant-ligatures", "font-variant-numeric", "font-variant-position", "font-palette",
    "text-decoration-skip-ink", "text-align-last", "word-break", "overflow-wrap", "line-break", "hyphenate-character", "text-emphasis-color", "color-scheme",
    // (MathML Core, 3.2–3.4.)
    "math-depth", "math-style", "math-shift"];

impl Styles {
    fn sheet(&mut self, t: &str, view: (f64, f64)) -> Rc<Vec<Rule>> {
        if self.view != view {
            self.parsed.clear();
            self.view = view;
        }
        if let Some(x) = self.parsed.iter().find(|x| x.0 == t) {
            return x.1.clone();
        }
        let mut out = Vec::new();
        self.registering |= t.contains("@property");
        self.containing |= t.contains("@container") || has_cq(t);
        rules(&without_comments(t), &mut out, view);
        self.lively |= [":hover", ":focus", ":active", ":target"].iter().any(|w| t.contains(w));
        let out = Rc::new(out);
        if self.parsed.len() >= 64 {
            self.parsed.remove(0);
        }
        self.parsed.push((t.to_string(), out.clone()));
        out
    }

    /// Has any sheet had `@container`?
    pub fn contains_queries(&self) -> bool {
        self.containing
    }
    /// Container units were met somewhere else (a `style` attribute): the sizes of containers are needed from now on.
    pub fn want_containers(&mut self) {
        self.containing = true;
    }
    /// Do the container queries around a rule hold for `el`?
    fn allowed<P: Pagina>(&mut self, p: &P, el: Node, r: &Rule) -> bool {
        let Some(w) = &r.when else { return true };
        if self.asking > 40 {
            return false;
        }
        self.asking += 1;
        let v = w.holds(el, !r.pseudo.is_empty(), &mut Asker { s: self, p });
        self.asking -= 1;
        v
    }
    /// Does a container query hold for `el` (`Element.matchContainer`)?
    pub fn holds_when<P: Pagina>(&mut self, p: &P, el: Node, w: &crate::containere::When) -> bool {
        w.holds(el, false, &mut Asker { s: self, p })
    }
    /// Has anything been registered (a quick answer for the pages that have nothing)?
    pub fn registers(&self) -> bool {
        self.registering
    }
    /// `CSS.registerProperty` in the document `doc`.
    pub fn register(&mut self, doc: Node, r: Registered) {
        self.registering = true;
        self.scripted.insert((doc, r.name.clone()), Rc::new(r));
    }
    /// How a custom property is registered in the document of `x` (CSS Properties and Values API 1, 2.1): by a script, else
    /// by the last `@property` for it in the sheets of the document and of its shadow trees.
    pub fn registration<P: Pagina>(&mut self, p: &P, x: Node, name: &str) -> Option<Rc<Registered>> {
        if !self.registering || !name.starts_with("--") {
            return None;
        }
        let doc = if p.kind(x) == Some(NodeKind::Document) { x } else { p.owner_document(x) };
        if let Some(r) = self.scripted.get(&(doc, name.to_string())) {
            return Some(r.clone());
        }
        let mut trees = alloc::vec![doc];
        trees.extend(self.roots.keys().copied().filter(|r| p.owner_document(*r) == doc));
        let mut best = None;
        // (Within a tree the strongest cascade layer wins, then the later rule; CSS Cascade 5, 6.4.)
        for root in trees {
            let list = self.sheets(p, root);
            let ranks = self.ranks_of(&list);
            let mut here: Option<(u32, Rc<Registered>)> = None;
            for s in list.iter() {
                for (layer, r) in s.iter().filter_map(|r| Some((&r.layer, r.registered.as_ref()?))).filter(|r| r.1.name == name) {
                    let k = rank(&ranks, layer);
                    if here.as_ref().is_none_or(|h| k >= h.0) {
                        here = Some((k, r.clone()));
                    }
                }
            }
            if let Some(h) = here {
                best = Some(h.1);
            }
        }
        best
    }

    /// The sheets of the tree with this root, in order.
    fn sheets<P: Pagina>(&mut self, p: &P, root: Node) -> Rc<Vec<Rc<Vec<Rule>>>> {
        if let Some(l) = self.lists.get(&root).filter(|_| self.still) {
            return l.clone();
        }
        if let Some(l) = self.kept.get(&root).filter(|_| self.fresh) {
            return l.clone();
        }
        let l = self.new_list(p, root);
        if self.still {
            self.lists.insert(root, l.clone());
        } else if self.fresh {
            self.kept.insert(root, l.clone());
        }
        l
    }
    /// The sheets of a tree read again; with what owns them, when `@scope` needs it.
    fn new_list<P: Pagina>(&mut self, p: &P, root: Node) -> Rc<Vec<Rc<Vec<Rule>>>> {
        let (l, own) = self.read_sheets(p, root);
        let l = Rc::new(l);
        if l.iter().any(|s| s.iter().any(|r| r.scope.is_some())) {
            if self.owners.len() > 64 {
                self.owners.remove(0);
            }
            self.owners.push((l.clone(), Rc::new(own)));
        }
        l
    }
    /// The slot in which a child of a host is shown.
    fn slot<P: Pagina>(&self, p: &P, x: Node) -> Option<Node> {
        let root = *self.hosts.get(&p.parent(x)?)?;
        let name = attr(p, x, "slot").unwrap_or("");
        let mut n = next_in_tree(p, root, root);
        while let Some(s) = n {
            if p.kind(s) == Some(NodeKind::Element) && p.local_name(s) == "slot" && attr(p, s, "name").unwrap_or("") == name {
                return Some(s);
            }
            n = next_in_tree(p, s, root);
        }
        None
    }
    /// What an element takes its inherited values from: the slot that shows it, or the host of the tree, or its parent.
    fn up<P: Pagina>(&self, p: &P, x: Node) -> Option<Node> {
        let u = p.parent(x)?;
        if p.kind(u) == Some(NodeKind::Element) {
            return if self.hosts.contains_key(&u) { self.slot(p, x).or(Some(u)) } else { Some(u) };
        }
        self.roots.get(&u).copied()
    }
    /// The rules that speak of `el`, from its own tree, from the one that it has, from the one in which it is shown and from
    /// those around (for its parts): (where they are, how strongly, the sheet, which rule).
    fn matching<P: Pagina>(&mut self, p: &P, el: Node, wanted: &dyn Fn(&Rule) -> bool) -> Vec<Found> {
        let pointed = self.pointed.clone();
        let seen = |host: Option<(Node, Node)>| {
            let mut cx = Ctx::new(None, None, &pointed);
            cx.host = host;
            cx
        };
        let top = |mut n: Node| {
            while let Some(up) = p.parent(n) {
                n = up;
            }
            n
        };
        let root = top(el);
        let host = self.roots.get(&root).copied();
        let mut l = Vec::new();
        // (The inner trees first: at the same strength the later one wins.)
        if let Some(inner) = self.hosts.get(&el).copied() {
            let cx = seen(Some((inner, el)));
            let list = self.sheets(p, inner);
            let ranks = self.ranks_of(&list);
            for (si, s) in list.iter().enumerate() {
                for (i, r) in s.iter().enumerate().filter(|r| r.1.place == Place::Here && wanted(r.1)) {
                    if let Some(near) = self.hit(p, el, r, &list, si, &cx) && self.allowed(p, el, r) {
                        l.push(((place(0, rank(&ranks, &r.layer), near), r.weight), s.clone(), i));
                    }
                }
            }
        }
        if !self.hosts.is_empty() && let Some(slot) = self.slot(p, el) {
            let home = top(slot);
            let (cx, out) = (seen(self.roots.get(&home).map(|h| (home, *h))), seen(None));
            let list = self.sheets(p, home);
            let ranks = self.ranks_of(&list);
            for s in list.iter() {
                for (i, r) in s.iter().enumerate().filter(|r| r.1.place == Place::Slotted && r.1.scope.is_none() && wanted(r.1)) {
                    if r.on.matches(p, slot, &cx) && r.on.tail().first().and_then(|t| t.slotted.as_ref()).is_some_and(|a| a.matches(p, el, &out)) && self.allowed(p, el, r) {
                        l.push(((place(0, rank(&ranks, &r.layer), 0), r.weight), s.clone(), i));
                    }
                }
            }
        }
        let cx = seen(host.map(|h| (root, h)));
        let list = self.sheets(p, root);
        let ranks = self.ranks_of(&list);
        for (si, s) in list.iter().enumerate() {
            for (i, r) in s.iter().enumerate().filter(|r| r.1.place == Place::Here && wanted(r.1)) {
                if let Some(near) = self.hit(p, el, r, &list, si, &cx) && self.allowed(p, el, r) {
                    l.push(((place(1, rank(&ranks, &r.layer), near), r.weight), s.clone(), i));
                }
            }
        }
        if let Some(h) = host.filter(|_| attr(p, el, "part").is_some()) {
            let mine: Vec<&str> = attr(p, el, "part").unwrap_or("").split_ascii_whitespace().collect();
            let home = top(h);
            let cx = seen(self.roots.get(&home).map(|h| (home, *h)));
            let list = self.sheets(p, home);
            let ranks = self.ranks_of(&list);
            for s in list.iter() {
                for (i, r) in s.iter().enumerate().filter(|r| r.1.place == Place::Part && r.1.scope.is_none() && wanted(r.1)) {
                    let fits = r.on.tail().first().is_some_and(|t| t.parts.iter().flatten().all(|n| mine.contains(&n.as_str())) && t.after.iter().all(|s: &Simple| s.matches(p, el, &cx)));
                    if fits && r.on.matches(p, h, &cx) && self.allowed(p, el, r) {
                        l.push(((place(2, rank(&ranks, &r.layer), 0), r.weight), s.clone(), i));
                    }
                }
            }
        }
        l
    }
    /// Does the rule (of the sheet `si` of `list`) speak of `el`, and how near is the root of its `@scope` (0 = it has none)?
    fn hit<P: Pagina>(&self, p: &P, el: Node, r: &Rule, list: &Rc<Vec<Rc<Vec<Rule>>>>, si: usize, cx: &crate::selectors::Ctx) -> Option<u32> {
        let Some(sc) = &r.scope else { return r.on.matches(p, el, cx).then_some(0) };
        let owner = self.owners.iter().rev().find(|o| Rc::ptr_eq(&o.0, list)).and_then(|o| o.1.get(si).copied().flatten());
        // (The nearest root for which the selector holds: CSS Cascade 6, 2.5.3.)
        self.scope_roots(p, el, sc, owner, cx).into_iter().find(|(root, _)| r.on.matches(p, el, &cx.with_scope(Some(*root)))).map(|(_, hops)| 63 - hops.min(62))
    }
    /// The element above, in the tree in which the rules stand (from the top of a shadow tree, its host, and no further).
    fn above_in<P: Pagina>(&self, p: &P, x: Node) -> Option<Node> {
        let u = p.parent(x)?;
        if p.kind(u) == Some(NodeKind::Element) { Some(u) } else { self.roots.get(&u).copied() }
    }
    /// The roots of a scope that `el` is in (it or above it, not below a limit), nearest first, with how far up they are.
    /// The `@scope` rules around it are worked out from the outside in, on the elements above `el` only, so the work grows
    /// with the depth of the page and of the rules, never faster.
    fn scope_roots<P: Pagina>(&self, p: &P, el: Node, sc: &Scope, owner: Option<Node>, cx: &crate::selectors::Ctx) -> Vec<(Node, u32)> {
        if p.kind(el) != Some(NodeKind::Element) {
            return Vec::new();
        }
        // (The elements above, nearest first; from the top of a shadow tree its host, and no further.)
        let mut chain = alloc::vec![el];
        let mut at = el;
        while chain.len() < 256 {
            let crossed = p.parent(at).is_some_and(|u| p.kind(u) != Some(NodeKind::Element));
            let Some(next) = self.above_in(p, at) else { break };
            chain.push(next);
            if crossed {
                break;
            }
            at = next;
        }
        // (Without `<scope-start>`: the parent of what owns the sheet; for a shadow tree its host, for a document its element.)
        let implicit = || -> Option<Node> {
            let Some(o) = owner else { return cx.host.map(|h| h.1).or_else(|| element_of(p, p.owner_document(el))) };
            let u = p.parent(o)?;
            match p.kind(u) {
                Some(NodeKind::Element) => Some(u),
                Some(NodeKind::Document) => element_of(p, u),
                _ => self.roots.get(&u).copied(),
            }
        };
        let mut levels = Vec::new();
        let mut l = Some(sc);
        while let Some(x) = l {
            if levels.len() >= 128 {
                return Vec::new();
            }
            levels.push(x);
            l = x.up.as_deref();
        }
        // (Is `chain[i]` below a limit of the scope with the root `chain[j]`? The root itself may be one: `to (:scope)`.)
        let limited = |s: &Scope, i: usize, j: usize| -> bool {
            let Some(end) = &s.end else { return false };
            let c = cx.with_scope(Some(chain[j]));
            (i..=j).any(|m| end.matches(p, chain[m], &c))
        };
        let mut roots: Option<(Vec<bool>, &Scope)> = None;
        for s in levels.into_iter().rev() {
            let mut now = alloc::vec![false; chain.len()];
            let own = if s.start.is_none() { implicit() } else { None };
            for (i, x) in chain.iter().enumerate() {
                now[i] = match (&s.start, &roots) {
                    (None, None) => own == Some(*x),
                    (None, Some((up, us))) => own == Some(*x) && (i..chain.len()).any(|j| up[j] && !limited(us, i, j)),
                    (Some(l), None) => l.matches(p, *x, &cx.with_scope(None)),
                    // (A start that does not say `:scope` or `&` is the same for every root above.)
                    (Some(l), Some((up, us))) if !l.text().contains(":scope") && !l.text().contains('&') && !l.text().split(',').any(|c| c.trim_start().starts_with(['>', '+', '~'])) => l.matches(p, *x, &cx.with_scope(None)) && (i..chain.len()).any(|j| up[j] && !limited(us, i, j)),
                    (Some(l), Some((up, us))) => (i..chain.len()).any(|j| up[j] && !limited(us, i, j) && l.matches(p, *x, &cx.with_scope(Some(chain[j])))),
                };
            }
            roots = Some((now, s));
        }
        let Some((last, s)) = roots else { return Vec::new() };
        (0..chain.len()).filter(|i| last[*i] && !limited(s, 0, *i)).map(|i| (chain[i], i as u32)).collect()
    }
    /// The ranks of the layers of a list of sheets: the order in which they first appear, the sub-layers of a layer before
    /// what it says itself (CSS Cascade 5, 6.4.4).
    fn ranks_of(&mut self, list: &Rc<Vec<Rc<Vec<Rule>>>>) -> Rc<BTreeMap<Rc<str>, u32>> {
        if let Some(r) = self.ranks.iter().find(|r| Rc::ptr_eq(&r.0, list)) {
            return r.1.clone();
        }
        let mut path: BTreeMap<Rc<str>, Vec<u32>> = BTreeMap::new();
        let mut kids: BTreeMap<String, u32> = BTreeMap::new();
        for r in list.iter().flat_map(|s| s.iter()).filter(|r| !r.layer.is_empty()) {
            if path.contains_key(&r.layer) {
                continue;
            }
            let parts: Vec<&str> = r.layer.split('.').collect();
            for i in 0..parts.len() {
                let name: Rc<str> = Rc::from(parts[..=i].join(".").as_str());
                if path.contains_key(&name) {
                    continue;
                }
                let parent = parts[..i].join(".");
                let n = kids.entry(parent.clone()).or_insert(0);
                let mut p = path.get(parent.as_str()).cloned().unwrap_or_default();
                p.push(*n);
                *n += 1;
                path.insert(name, p);
            }
        }
        let mut names: Vec<(Vec<u32>, Rc<str>)> = path.into_iter().map(|(n, mut p)| {
            p.push(u32::MAX);
            (p, n)
        }).collect();
        names.sort();
        let ranks: Rc<BTreeMap<Rc<str>, u32>> = Rc::new(names.into_iter().enumerate().map(|(i, (_, n))| (n, (i as u32).min(UNLAYERED - 1))).collect());
        if self.ranks.len() >= 8 {
            self.ranks.remove(0);
        }
        self.ranks.push((list.clone(), ranks.clone()));
        ranks
    }
    /// Forgets what was remembered of another moment.
    pub fn anew(&mut self) {
        self.lists.clear();
        self.kept.clear();
        self.found.clear();
        self.meant.clear();
        self.flows.clear();
        self.logical_at.clear();
        self.fresh = false;
    }
    /// The sheets of this tree are read again only if something has changed since the last question.
    pub fn keep<P: Pagina>(&mut self, p: &P, el: Node, version: u64) {
        let now = (version, p.viewport());
        if (self.kept_for.0, self.kept_for.1) != now || self.kept_for.2 != self.views {
            self.kept.clear();
            self.found.clear();
            self.meant.clear();
            self.flows.clear();
            self.logical_at.clear();
            self.kept_for = (now.0, now.1, self.views.clone());
        }
        let mut root = el;
        while let Some(up) = p.parent(root) {
            root = up;
        }
        if !self.kept.contains_key(&root) {
            let l = self.new_list(p, root);
            self.kept.insert(root, l);
        }
        self.fresh = true;
    }
    /// The rules that an element matches, with `asked` only those that say something of that property.
    fn found<P: Pagina>(&mut self, p: &P, el: Node, asked: &str, alias: &str) -> Rc<Vec<Found>> {
        if let Some(l) = self.found.get(&el).filter(|_| self.still || self.fresh) {
            return l.clone();
        }
        let every = self.still || self.fresh;
        let l = Rc::new(self.matching(p, el, &|r: &Rule| r.pseudo.is_empty() && (every || r.decls.iter().any(|d| said_by(&d.0, &asked, alias)))));
        if every {
            self.found.insert(el, l.clone());
        }
        l
    }
    fn read_sheets<P: Pagina>(&mut self, p: &P, root: Node) -> (Vec<Rc<Vec<Rule>>>, Vec<Option<Node>>) {
        let doc = if p.kind(root) == Some(NodeKind::Document) { root } else { p.owner_document(root) };
        let view = self.views.get(&doc).copied().unwrap_or_else(|| p.viewport());
        let (mut texts, mut own) = (Vec::new(), Vec::new());
        let mut n = next_in_tree(p, root, root);
        while let Some(x) = n {
            let counts = || !matches!(p.local_name(x), "style" | "link") || (attr(p, x, "media").is_none_or(|m| m.trim().is_empty() || media(&m, view)) && (p.local_name(x) == "link" || attr(p, x, "type").is_none_or(|t| t.is_empty() || t.eq_ignore_ascii_case("text/css"))));
            if p.kind(x) == Some(NodeKind::Element) && !self.forbidden.contains(&x) && counts() {
                let own_text = if p.local_name(x) == "style" { Some(text_of(p, x)) } else { None };
                let had = texts.len();
                match (self.given.get(&x), own_text) {
                    (Some((then, t)), Some(now)) => texts.push(if *then == now { t.clone() } else { now }),
                    (None, Some(now)) => texts.push(now),
                    (Some((_, t)), None) if p.local_name(x) == "link" && attr(p, x, "disabled").is_none() => texts.push(t.clone()),
                    _ => {}
                }
                if texts.len() > had {
                    own.push(Some(x));
                }
            }
            n = next_in_tree(p, x, root);
        }
        if let Some(x) = self.given.get(&root) {
            texts.push(x.1.clone());
            own.push(None);
        }
        (texts.iter().map(|t| self.sheet(t, view)).collect(), own)
    }

    /// Everything that the sheets and the attributes say about an element, without inheritance.
    pub fn props<P: Pagina>(&mut self, p: &P, el: Node) -> BTreeMap<String, String> {
        let (wm, rtl) = if self.says_logical(p, el) { self.flow(p, el) } else { (String::new(), false) };
        let found = self.matching(p, el, &|r: &Rule| r.pseudo.is_empty() && !r.starting);
        // (A logical longhand is its physical one here: the later of the two wins, as one property would.)
        let named = |k: &str| -> String { physical_name(k, &wm, rtl).unwrap_or_else(|| k.to_string()) };
        let mut best: BTreeMap<String, ((bool, bool, (u32, u32, u32)), &str)> = BTreeMap::new();
        for (at, r) in found.iter().map(|f| (f.0, &f.1[f.2])) {
            for d in r.decls.iter() {
                let w = (d.2, false, strength(at, d.2));
                let k = named(&d.0);
                if best.get(&k).is_none_or(|b| w >= b.0) {
                    best.insert(k, (w, &d.1));
                }
            }
        }
        let inline = if self.forbidden.contains(&el) { Rc::default() } else { attr(p, el, "style").map(|t| self.inline_of(t)).unwrap_or_default() };
        for d in inline.iter() {
            let w = (d.2, true, (0, 0, 0));
            let k = named(&d.0);
            if best.get(&k).is_none_or(|b| w >= b.0) {
                best.insert(k, (w, &d.1));
            }
        }
        for d in self.animated.get(&el).into_iter().flatten() {
            let k = named(&d.0);
            if best.get(&k).is_none_or(|b| !b.0.0) {
                best.insert(k, ((false, true, (0, 0, 1)), &d.1));
            }
        }
        let best: Vec<(String, String)> = best.into_iter().map(|(k, v)| (k, v.1.to_string())).collect();
        let best = best.iter().map(|(k, v)| (k.as_str(), ((), v.as_str())));
        best.into_iter().map(|(k, v)| (k.to_string(), if crate::inlocuire::substitutes(v.1) { self.computed(p, el, k).unwrap_or_default() } else if k.starts_with("--") || k == "container-name" { v.1.to_string() } else { v.1.trim().to_ascii_lowercase() })).collect()
    }
    /// The writing mode and whether the direction is right to left, as computed.
    pub(crate) fn flow<P: Pagina>(&mut self, p: &P, el: Node) -> (String, bool) {
        let keep = self.still || self.fresh;
        if let Some((w, rtl)) = self.flows.get(&el).filter(|_| keep) {
            return (w.to_string(), *rtl);
        }
        let wm = self.look(p, el, "writing-mode", false).map(|v| v.to_ascii_lowercase()).unwrap_or_default();
        let rtl = self.look(p, el, "direction", false).is_some_and(|v| v.eq_ignore_ascii_case("rtl"));
        if keep {
            self.flows.insert(el, (wm.as_str().into(), rtl));
        }
        (wm, rtl)
    }
    /// Does a rule or the style of the element say a logical longhand? (If not, no physical one has a twin to look for.)
    fn says_logical<P: Pagina>(&mut self, p: &P, el: Node) -> bool {
        if !(self.still || self.fresh) {
            return true;
        }
        if let Some(b) = self.logical_at.get(&el) {
            return *b;
        }
        let logical = |k: &str| (k.contains("inline") || k.contains("block") || k.contains("start") || k.contains("end")) && physical_name(k, "", false).is_some();
        let found = self.found(p, el, "", "");
        let mut said = found.iter().any(|f| f.1[f.2].decls.iter().any(|d| logical(&d.0)));
        if !said && !self.forbidden.contains(&el) {
            if let Some(t) = attr(p, el, "style") {
                said = self.inline_of(t).iter().any(|d| logical(&d.0));
            }
        }
        self.logical_at.insert(el, said);
        said
    }

    /// Does an `!important` declaration give the value of `property` (`pseudo` = "" for the element itself)? Then it is
    /// stronger than the animations, though not than transitions (CSS Cascade 5, 6.1).
    pub fn important<P: Pagina>(&mut self, p: &P, el: Node, pseudo: &str, property: &str) -> bool {
        let starting = self.starting == Some(el);
        let found = self.matching(p, el, &|r: &Rule| r.pseudo == pseudo && (!r.starting || starting) && r.decls.iter().any(|d| d.2 && d.0 == property));
        if !found.is_empty() {
            return true;
        }
        pseudo.is_empty() && !self.forbidden.contains(&el) && attr(p, el, "style").is_some_and(|t| self.inline_of(t).iter().any(|d| d.2 && d.0 == property))
    }

    /// The style of a pseudo-element, `None` = no rule makes it.
    pub fn pseudo<P: Pagina>(&mut self, p: &P, el: Node, pseudo: &str, property: &str) -> Option<String> {
        if let Some(rest) = pseudo.strip_prefix("::view-transition") {
            return self.transition_pseudo(p, el, rest, property, 0);
        }
        let starting = self.starting == Some(el);
        let found = self.matching(p, el, &|r: &Rule| r.pseudo == pseudo && (!r.starting || starting));
        let (mut best, mut any): (Option<((bool, (u32, u32, u32)), &str)>, bool) = (None, false);
        for (at, r) in found.iter().map(|f| (f.0, &f.1[f.2])) {
            any = true;
            for d in r.decls.iter().filter(|d| d.0 == property) {
                let w = (d.2, strength(at, d.2));
                if best.is_none_or(|b| w >= b.0) {
                    best = Some((w, &d.1));
                }
            }
        }
        match best.map(|b| b.1) {
            // (Counted in the tree as the element it is of: CSS Values 5.)
            Some(v) if v != "inherit" && v != "unset" => {
                // (Its substitutions, as for its element (the custom properties said on the pseudo-element itself are not
                // looked at); `attr()` reads the attributes of the element: CSS Values 5, 7.7.)
                let subst;
                let v = if crate::inlocuire::substitutes(v) && !property.starts_with("--") {
                    match self.with_variables(p, el, v).filter(|v| !crate::inlocuire::tainted(v) || !crate::inlocuire::taint_in_url(property, v)) {
                        Some(x) => {
                            subst = crate::inlocuire::clean(&x);
                            subst.as_str()
                        }
                        None if INHERITED.contains(&property) => return self.computed(p, el, property),
                        None => return if property == "display" { Some("inline".into()) } else { initial(p, el, property) },
                    }
                } else {
                    v
                };
                let mut v = tree_counted(p, el, v).unwrap_or_else(|| v.to_string());
                // (Container units from the element's own box on: CSS Conditional 5, 7.6.)
                if has_cq(&v) && !property.starts_with("--") {
                    self.want_containers();
                    let v2 = v.clone();
                    self.cq_itself = true;
                    let t = self.in_px(p, el, &v2, property != "transform");
                    self.cq_itself = false;
                    if let Some(t) = t {
                        v = t;
                    }
                }
                Some(value(property, &v))
            }
            // (A custom property inherits into a pseudo-element that no rule speaks of, too.)
            _ if !any && !(property.starts_with("--") && matches!(pseudo, "::before" | "::after" | "::marker")) => None,
            None if !INHERITED.contains(&property) && !property.starts_with("--") => if property == "display" { Some("inline".into()) } else { initial(p, el, property) },
            _ => self.computed(p, el, property),
        }
    }

    /// A pseudo-element of a view transition (CSS View Transitions 1, 3.2 and 7): `kind` is what follows `::view-transition`
    /// (`""`, `-group(name)` …). The page's rules, then those of the standard's sheet and of the dynamic one; what is not
    /// said and inherits comes from the pseudo-element above it, the last one from the element.
    fn transition_pseudo<P: Pagina>(&mut self, p: &P, el: Node, kind: &str, property: &str, deep: u32) -> Option<String> {
        let (level, name) = match kind.split_once('(') {
            None if kind.is_empty() => (0, ""),
            Some((k, n)) => (
                match k {
                    "-group" => 1,
                    "-image-pair" => 2,
                    "-old" | "-new" => 3,
                    _ => return None,
                },
                n.strip_suffix(')')?,
            ),
            None => return None,
        };
        let classes: Vec<String> = self.transitions.get(&el).and_then(|t| t.0.iter().find(|x| x.0 == name)).map(|x| x.1.clone()).unwrap_or_default();
        // Does the pseudo-element of a rule stand for this one? `Some(true)` = with `*`, which weighs nothing.
        // `:only-child`: of the groups, when there is one name; of the pictures, when the other one is missing.
        let alone = {
            let l = self.transitions.get(&el).map(|t| &t.0);
            let me = l.and_then(|l| l.iter().find(|x| x.0 == name));
            match kind.split_once('(').map(|x| x.0) {
                Some("-group") => l.is_some_and(|l| l.len() == 1),
                Some("-image-pair") => true,
                Some("-old") => me.is_some_and(|x| !x.3),
                Some("-new") => me.is_some_and(|x| !x.2),
                _ => false,
            }
        };
        let fits = |r: &str| -> Option<bool> {
            let r = match r.strip_suffix(":only-child") {
                Some(r) if alone => r,
                Some(_) => return None,
                None => r,
            };
            let rest = r.strip_prefix("::view-transition")?;
            if level == 0 {
                return rest.is_empty().then_some(false);
            }
            let (k, arg) = rest.split_once('(')?;
            if k != kind.split_once('(')?.0 {
                return None;
            }
            let mut parts = arg.strip_suffix(')')?.split('.');
            let head = parts.next()?;
            if head != "*" && head != name {
                return None;
            }
            parts.all(|c| classes.iter().any(|x| x == c)).then_some(head == "*")
        };
        let weigh = |w: (u32, u32, u32), star: bool| if star { (w.0, w.1, w.2.saturating_sub(1)) } else { w };
        let mut best: Option<((bool, (u32, u32, u32)), String)> = None;
        let found = self.matching(p, el, &|r: &Rule| !r.starting && fits(&r.pseudo).is_some());
        for (at, r) in found.iter().map(|f| (f.0, &f.1[f.2])) {
            let star = fits(&r.pseudo) == Some(true);
            for d in r.decls.iter().filter(|d| d.0 == property) {
                let w = (d.2, strength((at.0, weigh(at.1, star)), d.2));
                if best.as_ref().is_none_or(|b| w >= b.0) {
                    best = Some((w, d.1.clone()));
                }
            }
        }
        // The sheets of the browser, if the page says nothing (or nothing important over them).
        if best.as_ref().is_none_or(|b| !b.0.0) {
            let view = self.view;
            let mut ua = alloc::vec![self.sheet(TRANSITION_SHEET, view)];
            if let Some(t) = self.transitions.get(&el).map(|t| t.1.clone()).filter(|t| !t.is_empty()) {
                ua.push(self.sheet(&t, view));
            }
            let cx = Ctx::new(None, None, &self.pointed);
            let mut own: Option<((bool, (u32, u32, u32)), String)> = None;
            for r in ua.iter().flat_map(|s| s.iter()) {
                let Some(star) = fits(&r.pseudo) else { continue };
                // (`:root`, or the element of a transition on a part of the page.)
                if !r.on.matches(p, el, &cx) && !self.transitions.contains_key(&el) {
                    continue;
                }
                for d in r.decls.iter().filter(|d| d.0 == property) {
                    let w = (d.2, weigh(r.weight, star));
                    if own.as_ref().is_none_or(|b| w >= b.0) {
                        own = Some((w, d.1.clone()));
                    }
                }
            }
            if let Some(o) = own.filter(|o| best.is_none() || o.0.0) {
                best = Some(o);
            }
        }
        let up = |me: &mut Self| -> Option<String> {
            if level == 0 || deep > 4 {
                return me.computed(p, el, property);
            }
            let above = match level {
                1 => String::new(),
                2 => format!("-group({name})"),
                _ => format!("-image-pair({name})"),
            };
            me.transition_pseudo(p, el, &above, property, deep + 1)
        };
        let inherits = INHERITED.contains(&property) || property.starts_with("--");
        match best.map(|b| b.1) {
            Some(v) if v.eq_ignore_ascii_case("initial") => initial(p, el, property),
            Some(v) if v.eq_ignore_ascii_case("inherit") || (inherits && (v.eq_ignore_ascii_case("unset") || v.eq_ignore_ascii_case("revert"))) => up(self),
            Some(v) if v.eq_ignore_ascii_case("unset") || v.eq_ignore_ascii_case("revert") || v.eq_ignore_ascii_case("revert-layer") || v.eq_ignore_ascii_case("revert-rule") => initial(p, el, property),
            Some(v) => Some(value(property, &v)),
            None if inherits => up(self),
            None if property == "display" => Some("block".into()),
            // (Its resolved size: over the whole window while there is a transition, `inset: 0`.)
            None if level == 0 && (property == "width" || property == "height") => Some(match self.transitions.get(&el) {
                Some(_) => {
                    let v = p.viewport();
                    format!("{}px", if property == "width" { v.0 } else { v.1 })
                }
                None => "auto".into(),
            }),
            None => initial(p, el, property),
        }
    }

    /// `var(--x, …)`, `attr()`, `if()` and `inherit()` as what they mean for the element (CSS Variables 1, CSS Values 5,
    /// "arbitrary substitution"); `None` = it means nothing (the guaranteed-invalid value).
    fn with_variables<P: Pagina>(&mut self, p: &P, el: Node, v: &str) -> Option<String> {
        if self.deep > 12 {
            return None;
        }
        let (mut out, mut rest, mut failed) = (String::new(), v, false);
        while let Some((i, fun, open)) = crate::inlocuire::next_function(rest) {
            out.push_str(&rest[..i]);
            let inside = cut(&rest[open..], ')')[0];
            let next = rest[open..].get(inside.len() + 1..).unwrap_or("");
            self.deep += 1;
            let x = match fun {
                Fun::Var => self.var_function(p, el, inside),
                Fun::Attr => self.attr_function(p, el, inside),
                Fun::If => self.if_function(p, el, inside),
                Fun::Inherit => self.inherit_function(p, el, inside),
                Fun::Env => {
                    let parts = cut(inside, ',');
                    let name = self.with_variables(p, el, parts[0]).map(|n| n.trim().to_string());
                    match name.as_deref().and_then(crate::inlocuire::env_value) {
                        Some(v) => Some(v.into()),
                        None => parts.get(1).and_then(|_| self.with_variables(p, el, &Self::fallback_of(&inside[parts[0].len() + 1..]))),
                    }
                }
            };
            self.deep -= 1;
            // (What comes in is tokens of its own: it never makes one with what stands beside it, CSS Variables 1, 3.)
            let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '%') || !c.is_ascii());
            let mark = |c: &char| matches!(*c, crate::inlocuire::TAINT_IN | crate::inlocuire::TAINT_OUT);
            match x {
                Some(x) if !failed => {
                    if word(out.chars().rev().find(|c| !mark(c))) && word(x.chars().find(|c| !mark(c))) {
                        out.push(' ');
                    }
                    out.push_str(&x);
                    if word(out.chars().rev().find(|c| !mark(c))) && word(next.chars().next()) && crate::inlocuire::next_function(next).is_none_or(|f| f.0 != 0) {
                        out.push(' ');
                    }
                }
                _ => failed = true,
            }
            // (A value grown too long by its variables is not valid: CSS Variables 1, 3.3, "a UA-defined limit".)
            if out.len() > 1 << 20 {
                return None;
            }
            rest = next;
        }
        if failed {
            return None;
        }
        out.push_str(rest);
        Some(out)
    }
    /// A fallback that is one `{}` block is what is inside it: CSS Values 5, "arbitrary substitution".
    fn fallback_of(f: &str) -> String {
        let f = f.trim();
        match f.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
            Some(t) if cut(&f[1..], '}').len() == 2 && cut(&f[1..], '}')[1].is_empty() => t.trim().to_string(),
            _ => f.to_string(),
        }
    }
    /// What is inside `var( … )`.
    fn var_function<P: Pagina>(&mut self, p: &P, el: Node, inside: &str) -> Option<String> {
        let parts = cut(inside, ',');
        let name = parts[0].trim();
        // (One that is being worked out already: all from it on are in a cycle, and none of them takes a fallback.
        // The other references are still followed, for the cycles they may close.)
        if let Some(at) = self.resolving.iter().position(|r| r.0 == el && r.1 == name) {
            self.cycle = Some(self.cycle.map_or(at, |c| c.min(at)));
            return None;
        }
        let kept = (self.still || self.fresh) && self.animated.is_empty() && self.starting.is_none() && !self.said;
        let known = if kept { self.meant.get(&(el, name.to_string())).cloned() } else { None };
        let x = known.or_else(|| {
            let x = self.look(p, el, name, false).filter(|x| x != INVALID);
            if let Some(x) = x.as_ref().filter(|_| kept) {
                self.meant.insert((el, name.to_string()), x.clone());
            }
            x
        });
        if self.cycle.is_some_and(|c| c < self.resolving.len()) {
            return None;
        }
        x.map(crate::inlocuire::taint_whole).or_else(|| parts.get(1).and_then(|_| self.with_variables(p, el, &Self::fallback_of(&inside[parts[0].len() + 1..]))))
    }
    /// What is inside `attr( … )` (CSS Values 5, 7.7.1, "replace an attr() function").
    fn attr_function<P: Pagina>(&mut self, p: &P, el: Node, inside: &str) -> Option<String> {
        use crate::inlocuire::Kind;
        let parts = cut(inside, ',');
        let second = parts.get(1).map(|_| &inside[parts[0].len() + 1..]);
        let head = self.with_variables(p, el, parts[0]).and_then(|h| crate::inlocuire::attr_head(&h));
        let typed = !matches!(head, Some((_, _, Kind::Raw(false))));
        let got = head.and_then(|(prefix, local, kind)| {
            // (A name in the null namespace; in an HTML document, the attributes of HTML elements are matched in lower case.)
            if prefix.as_deref().is_some_and(|x| !x.is_empty()) {
                return None;
            }
            let html = p.namespace(el) == HTML_NS && p.is_html_document(p.owner_document(el));
            let local = if html { local.to_ascii_lowercase() } else { local };
            let value = (0..p.attr_count(el)).filter_map(|i| p.attr_at(el, i)).find(|a| a.ns.is_empty() && a.local == local).map(|a| a.value.to_string())?;
            match kind {
                Kind::Raw(_) => Some(crate::inlocuire::css_string(&value)),
                Kind::Number => crate::inlocuire::number_token(&value).map(String::from),
                Kind::Unit(u) => crate::inlocuire::known_unit(&u).then(|| crate::inlocuire::number_token(&value).map(|n| format!("{n}{u}"))).flatten(),
                Kind::Syntax(s) => {
                    // (`<url>` may not come from an attribute: CSS Values 5, 7.7.2.)
                    let parts = syntax_parts(&s)?;
                    if parts.iter().any(|x| x.1 && x.0 == "url") {
                        return None;
                    }
                    // (An attribute that is being worked out already is a cycle: nothing.)
                    let key = format!("\u{0}attr {local}");
                    if let Some(at) = self.resolving.iter().position(|r| r.0 == el && r.1 == key) {
                        self.cycle = Some(self.cycle.map_or(at, |c| c.min(at)));
                        return None;
                    }
                    if !crate::inlocuire::well_formed(&value) {
                        return None;
                    }
                    self.resolving.push((el, key));
                    let r = self.with_variables(p, el, &value);
                    let cyclic = self.cycle.is_some_and(|c| c + 1 >= self.resolving.len());
                    if cyclic && self.cycle == Some(self.resolving.len() - 1) {
                        self.cycle = None;
                    }
                    self.resolving.pop();
                    let r = crate::inlocuire::clean(r?.trim());
                    if cyclic {
                        return None;
                    }
                    if parts.is_empty() {
                        return (!r.is_empty()).then_some(r);
                    }
                    // (Parsed with the syntax: dimensions are written in lower case.)
                    let r = value_parts(&r).iter().map(|w| match dimension(w) { Some((_, u)) if !u.is_empty() && !w.starts_with(['"', '\'']) => w.to_ascii_lowercase(), _ => w.to_string() }).collect::<Vec<_>>().join(" ").replace(" , ", ", ");
                    (!is_wide(&r) && fits(&s, &r, false)).then_some(r)
                }
            }
        });
        if self.cycle.is_some_and(|c| c < self.resolving.len()) {
            return None;
        }
        match (got, second) {
            (Some(v), _) => Some(format!("{}{v}{}", crate::inlocuire::TAINT_IN, crate::inlocuire::TAINT_OUT)),
            (None, None) if !typed => Some("\"\"".into()),
            (None, None) => None,
            (None, Some(f)) => self.with_variables(p, el, &Self::fallback_of(f)),
        }
    }
    /// What is inside `if( … )` (CSS Values 5, 7.3, "replace an if() function").
    fn if_function<P: Pagina>(&mut self, p: &P, el: Node, inside: &str) -> Option<String> {
        let Some(branches) = crate::inlocuire::branches(inside) else { return None };
        // (A branch whose condition or value is no `<declaration-value>` makes the whole `if()` wrong.)
        if branches.iter().any(|(c, v)| !crate::inlocuire::well_formed(v) || !crate::inlocuire::well_formed(c) || c.trim().is_empty()) {
            return None;
        }
        // (Conditions that read what came from an attribute taint what the `if()` gives: CSS Values 5, 7.7.2.)
        let mut taint = false;
        for (c, v) in branches {
            let Some(c) = self.with_variables(p, el, c) else { continue };
            taint |= crate::inlocuire::tainted(&c);
            let c = crate::inlocuire::clean(&c);
            for name in c.split(|ch: char| !(ch.is_alphanumeric() || ch == '-' || ch == '_' || !ch.is_ascii())).filter(|w| w.starts_with("--") && w.len() > 2) {
                if !taint && !self.resolving.iter().any(|r| r.0 == el && r.1 == name) {
                    taint |= self.look(p, el, name, false).is_some_and(|x| crate::inlocuire::tainted(&x));
                }
            }
            let Some(c) = crate::inlocuire::condition(&c) else { continue };
            if self.if_holds(p, el, &c) {
                let v = v.trim_start();
                let x = self.with_variables(p, el, v);
                return if taint { x.map(|x| crate::inlocuire::taint_whole(format!("{}{x}", crate::inlocuire::TAINT_IN))) } else { x };
            }
        }
        Some(String::new())
    }
    fn if_holds<P: Pagina>(&mut self, p: &P, el: Node, c: &crate::inlocuire::Cond) -> bool {
        use crate::inlocuire::Cond;
        match c {
            Cond::Else => true,
            Cond::Unknown => false,
            Cond::Not(c) => !self.if_holds(p, el, c),
            Cond::And(l) => l.iter().all(|c| self.if_holds(p, el, c)),
            Cond::Or(l) => l.iter().any(|c| self.if_holds(p, el, c)),
            Cond::Test("media", t) => {
                let view = self.views.get(&p.owner_document(el)).copied().unwrap_or(self.view);
                media(&format!("({t})"), view)
            }
            Cond::Test("supports", t) => crate::inlocuire::supports(t, &|k| INHERITED.contains(&k) || initial(p, el, k).is_some() || KNOWN_ELSE.contains(&k)),
            Cond::Test(_, t) => {
                // (A test of a property being worked out now, through this very value, is false: CSS Values 5, 7.3.)
                let name = t.split(':').next().unwrap_or("").trim();
                if self.resolving.iter().any(|r| r.0 == el && r.1 == name) {
                    return false;
                }
                let mut a = Asker { s: self, p };
                crate::containere::style_holds(t, el, &mut a).unwrap_or(false)
            }
        }
    }
    /// What is inside `inherit( … )` (CSS Values 5, 7.6).
    fn inherit_function<P: Pagina>(&mut self, p: &P, el: Node, inside: &str) -> Option<String> {
        let parts = cut(inside, ',');
        let name = self.with_variables(p, el, parts[0]).map(|n| n.trim().to_string());
        let got = name.filter(|n| n.starts_with("--") && is_ident(n)).and_then(|n| {
            let up = self.up(p, el)?;
            self.look(p, up, &n, false).filter(|x| x != INVALID).map(crate::inlocuire::taint_whole)
        });
        got.or_else(|| parts.get(1).and_then(|_| self.with_variables(p, el, &Self::fallback_of(&inside[parts[0].len() + 1..]))))
    }

    /// Does some rule of this tree set a property with such a name?
    pub fn any<P: Pagina>(&mut self, p: &P, root: Node, such: &dyn Fn(&str) -> bool) -> bool {
        self.sheets(p, root).iter().flat_map(|s| s.iter()).any(|r| r.decls.iter().any(|d| such(&d.0)))
    }

    /// Every property that something in this tree says, and whether any of it may move.
    /// The declarations of a `style` attribute, cut once for each text.
    fn inline_of(&mut self, t: &str) -> Rc<Vec<Decl>> {
        if let Some(d) = self.inline.get(t) {
            return d.clone();
        }
        self.containing |= has_cq(t);
        if self.inline.len() > 4096 {
            self.inline.clear();
        }
        let d = Rc::new(declarations(&without_comments(t)));
        self.inline.insert(t.to_string(), d.clone());
        d
    }

    /// Could a transition or an animation of the element itself be said anywhere? No: no rule that it matches and not its
    /// `style` attribute names one (then they have their first values).
    pub fn may_move<P: Pagina>(&mut self, p: &P, el: Node) -> bool {
        if !(self.still || self.fresh) {
            return true;
        }
        let named = |n: &str| n.starts_with("transition") || n.starts_with("animation");
        if self.found(p, el, "", "").iter().any(|f| f.1[f.2].decls.iter().any(|d| named(&d.0))) {
            return true;
        }
        !self.forbidden.contains(&el) && attr(p, el, "style").is_some_and(|t| self.inline_of(t).iter().any(|d| named(&d.0)))
    }

    /// Every pseudo-element that some rule of this tree speaks of.
    pub fn pseudos<P: Pagina>(&mut self, p: &P, root: Node, out: &mut BTreeSet<String>) {
        for r in self.sheets(p, root).iter().flat_map(|s| s.iter()).filter(|r| !r.pseudo.is_empty()) {
            if !out.contains(&r.pseudo) {
                out.insert(r.pseudo.clone());
            }
        }
    }

    pub fn names<P: Pagina>(&mut self, p: &P, root: Node, out: &mut BTreeSet<String>) {
        for r in self.sheets(p, root).iter().flat_map(|s| s.iter()) {
            out.extend(r.decls.iter().map(|d| d.0.clone()));
        }
        let mut n = next_in_tree(p, root, root);
        while let Some(x) = n {
            if let Some(t) = attr(p, x, "style") {
                out.extend(self.inline_of(t).iter().map(|d| d.0.clone()));
            }
            n = next_in_tree(p, x, root);
        }
    }

    /// `em` and the like as `px`, by the size of the letters of the element.
    /// `angles`: in degrees too (in a `transform`, which is read as a matrix, they keep all their figures).
    /// A side of the content box of the nearest container that has it (`block` = the height, else the width), else of the window.
    fn container_side<P: Pagina>(&mut self, p: &P, el: Node, block: bool, itself: bool) -> f64 {
        let mut at = if itself { Some(el) } else { self.up(p, el) };
        let mut n = 0;
        while let Some(x) = at {
            n += 1;
            if n > 4000 || self.asking > 40 {
                break;
            }
            if let Some(b) = self.boxes.get(&x).copied() {
                self.asking += 1;
                let t = self.computed(p, x, "container-type").unwrap_or_default();
                // (`inline-size` contains the inline axis of the container itself.)
                let down = t.contains("inline-size") && self.vertical(p, x);
                self.asking -= 1;
                if t.split_ascii_whitespace().any(|w| w == "size" || (block == down && w == "inline-size")) {
                    return if block { b.1 } else { b.0 };
                }
            }
            at = self.up(p, x);
        }
        // (The window of the element's own document.)
        let view = self.views.get(&p.owner_document(el)).copied().unwrap_or(self.view);
        if block { view.1 } else { view.0 }
    }
    /// A font size worked out to px (CSS Fonts 4, 2.5; CSS Values 4, 6.1.1 and 10): `em`, `%` and the other units of the
    /// letters are of the parent's font, `lh` of the parent's line, `rem` and the other root units of the root (on the root
    /// itself, of the initial font), the window's units of its document's window.
    fn font_px<P: Pagina>(&mut self, p: &P, el: Node, v: &str) -> Option<f64> {
        let w = v.trim().to_ascii_lowercase();
        if self.asking > 40 || w.is_empty() || w.contains("var(") || w.contains("cq") {
            return None;
        }
        self.asking += 1;
        let parent = self.up(p, el);
        let size_of = |s: &mut Self, x: Node| s.look(p, x, "font-size", false).and_then(|t| t.trim_end_matches("px").parse::<f64>().ok());
        let up = parent.and_then(|u| size_of(self, u)).unwrap_or(16.0);
        let line = if w.contains("lh") { parent.and_then(|u| self.line_px(p, u)) } else { None }.unwrap_or(up * 1.15);
        let mut root = el;
        while let Some(u) = self.up(p, root) {
            root = u;
        }
        let rooted = ["rem", "rex", "rch", "ric", "rcap", "rlh"].iter().any(|u| w.contains(u));
        let (rsize, rline) = if root == el || !rooted {
            (16.0, 16.0 * 1.15)
        } else {
            let r = size_of(self, root).unwrap_or(16.0);
            (r, if w.contains("rlh") { self.line_px(p, root).unwrap_or(r * 1.15) } else { r * 1.15 })
        };
        self.asking -= 1;
        let view = self.views.get(&p.owner_document(el)).copied().unwrap_or(self.view);
        let unit = |u: &str| -> Option<crate::socoteli::Val> {
            let n = match u {
                "px" => 1.0,
                "cm" => 96.0 / 2.54,
                "mm" => 9.6 / 2.54,
                "q" => 2.4 / 2.54,
                "in" => 96.0,
                "pt" => 4.0 / 3.0,
                "pc" => 16.0,
                "em" | "ic" => up,
                "ex" | "ch" => up * 0.5,
                "cap" => up * 0.7,
                "%" => up / 100.0,
                "lh" => line,
                "rem" | "ric" => rsize,
                "rex" | "rch" => rsize * 0.5,
                "rcap" => rsize * 0.7,
                "rlh" => rline,
                _ => {
                    let t = u.strip_prefix(['s', 'l', 'd']).filter(|t| t.starts_with('v')).unwrap_or(u);
                    match t {
                        "vw" | "vi" => view.0 / 100.0,
                        "vh" | "vb" => view.1 / 100.0,
                        "vmin" => view.0.min(view.1) / 100.0,
                        "vmax" => view.0.max(view.1) / 100.0,
                        _ => return None,
                    }
                }
            };
            Some(crate::socoteli::Val { n, k: crate::socoteli::Kind::Length })
        };
        let mut s = crate::socoteli::Sums { t: &w, i: 0, unit: &unit, word: &|_| None, deep: 0 };
        let r = if w.ends_with(')') { s.one()? } else { s.plain()? };
        s.space();
        (s.i == w.len() && r.k == crate::socoteli::Kind::Length && r.n.is_finite()).then_some(r.n)
    }
    /// The height of a line of an element, in px (`normal` as our layout has it).
    fn line_px<P: Pagina>(&mut self, p: &P, el: Node) -> Option<f64> {
        if self.asking > 40 {
            return None;
        }
        self.asking += 1;
        let size = self.look(p, el, "font-size", false).and_then(|f| f.trim_end_matches("px").parse::<f64>().ok());
        let line = self.look(p, el, "line-height", false);
        self.asking -= 1;
        let size = size?;
        let l = line.unwrap_or_default();
        let l = l.trim();
        Some(if let Some(x) = l.strip_suffix("px").and_then(|t| t.parse::<f64>().ok()) {
            x
        } else if let Some(x) = l.strip_suffix('%').and_then(|t| t.parse::<f64>().ok()) {
            x * size / 100.0
        } else if let Ok(x) = l.parse::<f64>() {
            x * size
        } else if l.is_empty() || l == "normal" {
            size * 1.15
        } else {
            return None;
        })
    }
    /// Is the element written top to bottom?
    fn vertical<P: Pagina>(&mut self, p: &P, el: Node) -> bool {
        if self.asking > 40 {
            return false;
        }
        self.asking += 1;
        let w = self.computed(p, el, "writing-mode").unwrap_or_default();
        self.asking -= 1;
        w.starts_with("vertical") || w.starts_with("sideways") || w.starts_with("tb")
    }
    pub(crate) fn in_px<P: Pagina>(&mut self, p: &P, el: Node, v: &str, angles: bool) -> Option<String> {
        let itself = core::mem::take(&mut self.cq_itself);
        let b = v.as_bytes();
        let (mut out, mut from, mut i) = (String::new(), 0, 0);
        let sign = |i: usize| i > 0 && matches!(b[i - 1], b'-' | b'+') && (i < 2 || matches!(b[i - 2], b' ' | b'(' | b','));
        while i < b.len() {
            if !(b[i].is_ascii_digit() || (b[i] == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))) || (i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'#' || (b[i - 1] == b'-' && !sign(i) && i != 1))) {
                i += 1;
                continue;
            }
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            let end = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            let k = match &v[end..i] {
                "em" => 1.0,
                "ex" | "ch" => 0.5,
                "rem" => -1.0,
                // (No ideographs to measure: 1em, CSS Values 4, 6.1.1.)
                "ic" => 1.0,
                "cap" => 0.7,
                "rex" | "rch" => -0.5,
                "ric" => -1.0,
                "rcap" => -0.7,
                // The height of a line, of the element or of the root.
                u @ ("lh" | "rlh") => {
                    let mut of = el;
                    while let Some(up) = self.up(p, of).filter(|_| u == "rlh") {
                        of = up;
                    }
                    let Some(line) = self.line_px(p, of) else { continue };
                    let n: f64 = v[start..end].parse().ok()?;
                    out.push_str(&v[from..start]);
                    out.push_str(&format!("{}px", six(n * line)));
                    from = i;
                    continue;
                }
                // Of the content box of the nearest size container, else of the small viewport (CSS Conditional 5, 7.6).
                u if u.len() >= 3 && u[..2].eq_ignore_ascii_case("cq") => {
                    let t = u[2..].to_ascii_lowercase();
                    // (The logical ones in the writing mode of the element.)
                    let down = matches!(t.as_str(), "i" | "b") && self.vertical(p, el);
                    let side = match t.as_str() {
                        "w" => self.container_side(p, el, false, itself),
                        "h" => self.container_side(p, el, true, itself),
                        "i" => self.container_side(p, el, down, itself),
                        "b" => self.container_side(p, el, !down, itself),
                        "min" => self.container_side(p, el, false, itself).min(self.container_side(p, el, true, itself)),
                        "max" => self.container_side(p, el, false, itself).max(self.container_side(p, el, true, itself)),
                        _ => continue,
                    };
                    let n: f64 = v[start..end].parse().ok()?;
                    out.push_str(&v[from..start]);
                    out.push_str(&format!("{}px", six(n * side / 100.0)));
                    from = i;
                    continue;
                }
                // (Always the same: written in the first unit of their kind.)
                u => {
                    let (k, to) = match u.to_ascii_lowercase().as_str() {
                        "cm" => (96.0 / 2.54, "px"),
                        "mm" => (9.6 / 2.54, "px"),
                        "q" => (2.4 / 2.54, "px"),
                        "in" => (96.0, "px"),
                        "pt" => (4.0 / 3.0, "px"),
                        "pc" => (16.0, "px"),
                        "grad" | "rad" | "turn" if !angles => continue,
                        "grad" => (0.9, "deg"),
                        "rad" => (180.0 / core::f64::consts::PI, "deg"),
                        "turn" => (360.0, "deg"),
                        _ => continue,
                    };
                    let n: f64 = v[start..end].parse().ok()?;
                    out.push_str(&v[from..start]);
                    out.push_str(&format!("{}{to}", six(n * k)));
                    from = i;
                    continue;
                }
            };
            let mut of = el;
            while let Some(up) = self.up(p, of).filter(|_| k < 0.0) {
                of = up;
            }
            let size: f64 = self.look(p, of, "font-size", false)?.trim_end_matches("px").parse().ok()?;
            let n: f64 = v[start..end].parse().ok()?;
            out.push_str(&v[from..start]);
            let px = n * size * f64::abs(k);
            out.push_str(&format!("{}px", six(px)));
            from = i;
        }
        if from == 0 {
            return None;
        }
        out.push_str(&v[from..]);
        Some(out)
    }

    /// What an element has because of its own animations is left out, what those above it have is not.
    pub fn computed<P: Pagina>(&mut self, p: &P, el: Node, property: &str) -> Option<String> {
        // (Shorthands of the rules in gaps are put together by the bridge, from their lists.)
        if matches!(property, "column-rule" | "row-rule" | "rule" | "rule-width" | "rule-style" | "rule-color" | "rule-break" | "rule-visibility-items")
            || property.contains("rule-inset") && !property.ends_with("-cap-start") && !property.ends_with("-cap-end") && !property.ends_with("-junction-start") && !property.ends_with("-junction-end")
            || corner_shorthand(property).is_some()
            || matches!(property, "border-color" | "border-width" | "border-style" | "mask" | "border" | "border-top" | "border-right" | "border-bottom" | "border-left")
            || (property.contains("inline") || property.contains("block")) && physical_name(property, "", false).is_none() && LOGICAL_SHORTHANDS.contains(&property)
        {
            return None;
        }
        // The ring around what has the focus (HTML 15.3, "focus").
        if property == "outline-style" && self.pointed.visible && self.pointed.at == Some(el) && !self.found(p, el, property, "").iter().any(|f| f.1[f.2].decls.iter().any(|d| d.0 == property)) && !attr(p, el, "style").is_some_and(|t| t.contains("outline")) {
            return Some("auto".into());
        }
        let v = self.look(p, el, property, true).map(|v| if v == INVALID { String::new() } else if crate::inlocuire::tainted(&v) { crate::inlocuire::clean(&v) } else { v });
        // (The root's box is always a block one: CSS Display 3, 2.7.)
        if property == "display" && p.parent(el).and_then(|d| p.kind(d)) == Some(NodeKind::Document) {
            return v.map(|d| blockified(&d));
        }
        v
    }
    fn look<P: Pagina>(&mut self, p: &P, el: Node, property: &str, base: bool) -> Option<String> {
        let reg = self.registration(p, el, property);
        // (A registered custom property starts with its initial value, else with nothing: the guaranteed-invalid value.)
        let init = |p: &P, x: Node| -> Option<String> {
            match &reg {
                Some(r) => r.initial.clone(),
                None => initial(p, x, property),
            }
        };
        let mut at = Some(el);
        let mut asked = property.to_string();
        let mut above = false;
        while let Some(x) = at.filter(|x| p.kind(*x) == Some(NodeKind::Element)) {
            let given = if p.namespace(x) == SVG_NS && !matches!(p.local_name(x), "animate" | "set" | "animateTransform" | "animateMotion") && FROM_ATTRS.contains(&asked.as_str()) {
                attr(p, x, &asked).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
            } else if asked == "font-size" && p.namespace(x) == HTML_NS && p.local_name(x) == "font" {
                attr(p, x, "size").and_then(|v| legacy_font_size(&v)).map(String::from)
            } else {
                None
            };
            let mut best: Option<((bool, bool, (u32, u32, u32)), &str)> = given.as_deref().map(|v| ((false, false, (0, 0, 0)), v));
            if !self.still && !self.animated.is_empty() && !(base && x == el && asked == property) {
                if let Some(d) = self.animated.get(&x).and_then(|l| l.iter().find(|d| d.0 == asked)) {
                    return Some(value(property, tree_counted(p, x, &d.1).as_deref().unwrap_or(&d.1)));
                }
            }
            // (A physical longhand is also said by the logical one that stands for it here.)
            let alias = if LOGICAL_GROUPS.iter().any(|g| asked.contains(g)) && self.says_logical(p, x) { let (wm, rtl) = self.flow(p, x); logical_name(&asked, &wm, rtl) } else { None };
            let alias = alias.as_deref().unwrap_or("\u{0}");
            let found = self.found(p, x, &asked, alias);
            for (from, r) in found.iter().map(|f| (f.0, &f.1[f.2])) {
                if r.starting && self.starting != Some(x) {
                    continue;
                }
                for d in r.decls.iter().filter(|d| said_by(&d.0, &asked, alias)) {
                    let w = (d.2, false, strength(from, d.2));
                    if best.as_ref().is_none_or(|b| w >= b.0) {
                        best = Some((w, &d.1));
                    }
                }
            }
            let inline = if self.forbidden.contains(&x) { Rc::default() } else { attr(p, x, "style").map(|t| self.inline_of(t)).unwrap_or_default() };
            for d in inline.iter().filter(|d| said_by(&d.0, &asked, alias)) {
                let w = (d.2, true, (0, 0, 0));
                if best.as_ref().is_none_or(|b| w >= b.0) {
                    best = Some((w, &d.1));
                }
            }
            let inherits = INHERITED.contains(&asked.as_str()) || (asked.starts_with("--") && reg.as_ref().is_none_or(|r| r.inherits));
            // (`revert-layer`, also when the variables leave it: what is said under it counts. The layers are not told
            // apart here, so "under" is what is weaker.)
            let mut taint;
            let mut gone: Vec<*const Vec<Decl>> = Vec::new();
            let mut rounds = 0;
            let full = loop {
                // (`revert-rule` and `revert-layer` that send to each other: a cycle, as `unset`.)
                rounds += 1;
                if rounds > 64 {
                    taint = false;
                    break Some("unset".into());
                }
                let full = best.as_ref().filter(|b| crate::inlocuire::substitutes(b.1)).map(|b| b.1.to_string());
                let full = match full {
                    // (A custom property that cannot be worked out is the guaranteed-invalid value: CSS Variables 1, 3.3.)
                    Some(v) if asked.starts_with("--") => {
                        self.resolving.push((x, asked.clone()));
                        let r = self.with_variables(p, x, &v);
                        if self.cycle.is_some_and(|c| c + 1 >= self.resolving.len()) {
                            self.cycle = None;
                        }
                        self.resolving.pop();
                        match r {
                            Some(v) => Some(v),
                            // (Registered with a syntax, it is `unset`: CSS Properties and Values API 1, 2.4.)
                            None if reg.as_ref().is_some_and(|r| syntax_parts(&r.syntax).is_some_and(|l| !l.is_empty())) => Some("unset".into()),
                            None => return Some(INVALID.into()),
                        }
                    }
                    // (What is left must be of the property, else the declaration is invalid at computed-value time: CSS Variables 1,
                    // 3.1. Here only what plainly is no colour is told apart.)
                    Some(v) => Some(
                        self.with_variables(p, x, &v)
                            // (What came from an attribute may not make an address: CSS Values 5, 7.7.2.)
                            .and_then(|v| if !crate::inlocuire::tainted(&v) { Some(v) } else if crate::inlocuire::taint_in_url(&asked, &v) { None } else { Some(crate::inlocuire::clean(&v)) })
                            .filter(|v| !(asked == "color" || asked.ends_with("-color")) || !plainly_no_color(v))
                            .filter(|v| asked != "font-style" || font_style_ok(v))
                            .unwrap_or_else(|| "unset".into()),
                    ),
                    None => None,
                };
                let full = match full.as_deref().and_then(|v| v.strip_prefix('\u{1}')) {
                    Some(v) => motion(asked.starts_with("transition"), v).into_iter().find(|m| m.0 == asked).map(|m| m.1),
                    None => full,
                };
                // (A custom property keeps whether it came from an attribute, as a whole.)
                taint = asked.starts_with("--") && full.as_deref().is_some_and(crate::inlocuire::tainted);
                let full = if taint { full.map(|v| crate::inlocuire::clean(&v)) } else { full };
                // (A keyword of the cascade left alone by the variables is that keyword: CSS Variables 2.)
                let full = full.map(|v| if asked.starts_with("--") && matches!(v.trim().to_ascii_lowercase().as_str(), "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "revert-rule") { v.trim().to_ascii_lowercase() } else { v });
                let full = match full.as_deref().and_then(|v| later_part(v, &asked, alias)) {
                    Some(part) => Some(part.unwrap_or_else(|| "unset".into())),
                    None => full,
                };
                let back = full.as_deref().or(best.map(|b| b.1)).is_some_and(|v| v.trim().eq_ignore_ascii_case("revert-layer"));
                // (`revert-rule`: as if the style rule that says it were not there, CSS Cascade 5, 7.3.5. The `style`
                // attribute counts as one rule.)
                let back_rule = full.as_deref().or(best.map(|b| b.1)).is_some_and(|v| v.trim().eq_ignore_ascii_case("revert-rule"));
                if let Some((bound, at)) = best.filter(|_| back_rule) {
                    let own = found.iter().map(|f| &f.1[f.2]).find(|r| r.decls.iter().any(|d| core::ptr::eq(d.1.as_str(), at))).map(|r| Rc::as_ptr(&r.decls));
                    let own = own.or_else(|| inline.iter().any(|d| core::ptr::eq(d.1.as_str(), at)).then(|| Rc::as_ptr(&inline)));
                    let Some(own) = own else { break None };
                    // (Only this rule is left out, and only what comes before it in the cascade counts: a `revert-layer`
                    // that sends back to it again is a cycle, as `unset`.)
                    gone.clear();
                    gone.push(own);
                    let mut under: Option<((bool, bool, (u32, u32, u32)), &str)> = None;
                    let mut before = true;
                    for (from, r) in found.iter().map(|f| (f.0, &f.1[f.2])) {
                        if r.starting && self.starting != Some(x) {
                            continue;
                        }
                        let skip = gone.contains(&Rc::as_ptr(&r.decls));
                        for d in r.decls.iter().filter(|d| said_by(&d.0, &asked, alias)) {
                            let w = (d.2, false, strength(from, d.2));
                            before &= !core::ptr::eq(d.1.as_str(), at);
                            if !skip && (w < bound || (w == bound && before)) && under.as_ref().is_none_or(|b| w >= b.0) {
                                under = Some((w, &d.1));
                            }
                        }
                    }
                    if !gone.contains(&Rc::as_ptr(&inline)) {
                        for d in inline.iter().filter(|d| said_by(&d.0, &asked, alias)) {
                            let w = (d.2, true, (0, 0, 0));
                            if w < bound && under.as_ref().is_none_or(|b| w >= b.0) {
                                under = Some((w, &d.1));
                            }
                        }
                    }
                    // (Nothing else said: as if nothing were.)
                    best = under;
                    if best.is_some() || given.is_some() {
                        best = best.or(given.as_deref().map(|v| ((false, false, (0, 0, 0)), v)));
                        continue;
                    }
                    break None;
                }
                if let Some((bound, at)) = best.filter(|_| back) {
                    // (Weaker, or as strong and said before it.)
                    let (mut under, mut before): (Option<((bool, bool, (u32, u32, u32)), &str)>, bool) = (None, true);
                    for (from, r) in found.iter().map(|f| (f.0, &f.1[f.2])) {
                        if r.starting && self.starting != Some(x) {
                            continue;
                        }
                        for d in r.decls.iter().filter(|d| said_by(&d.0, &asked, alias)) {
                            let w = (d.2, false, strength(from, d.2));
                            before &= !core::ptr::eq(d.1.as_str(), at);
                            // (From a layer below, or of another importance; a layer below of the same tree also with
                            // `!important`, which only comes up when what was over it has been reverted.)
                            let below = bound.1 || w.0 != bound.0 || w.2.0 / 1000 < bound.2.0 / 1000;
                            let (lw, lb) = (layer_of(&w), layer_of(&bound));
                            let lower = !bound.1 && w.0 != bound.0 && lw.0 == lb.0 && lw.1 < lb.1;
                            if (lower || below && (w < bound || (w == bound && before))) && under.as_ref().is_none_or(|b| w >= b.0) {
                                under = Some((w, &d.1));
                            }
                        }
                    }
                    for d in inline.iter().filter(|d| said_by(&d.0, &asked, alias)) {
                        let w = (d.2, true, (0, 0, 0));
                        before &= !core::ptr::eq(d.1.as_str(), at);
                        if (w < bound || (w == bound && before)) && under.as_ref().is_none_or(|b| w >= b.0) {
                            under = Some((w, &d.1));
                        }
                    }
                    if under.is_some() {
                        best = under;
                        continue;
                    }
                }
                break full;
            };
            // (`sibling-index()` and `sibling-count()` are numbers in the computed value, of the element that says them: CSS Values 5.)
            let counted = full.as_deref().or(best.map(|b| b.1)).and_then(|v| tree_counted(p, x, v));
            let said = counted.as_deref().or(full.as_deref()).or(best.map(|b| b.1));
            // (A value that is not of the registered kind is invalid at computed-value time: as `unset`.)
            let said = match (&reg, said) {
                (Some(r), Some(v)) if !is_wide(v) && !fits(&r.syntax, v, false) => Some("unset"),
                _ => said,
            };
            match said {
                // (`root` is said by the sheet of the browser, not the initial value.)
                Some("initial") if property == "view-transition-name" => return Some("none".into()),
                Some("initial") => return init(p, x),
                // (No sheet of the browser is known here: going back to it is going back to nothing said.)
                Some("unset" | "revert" | "revert-layer" | "revert-rule") if !inherits => return init(p, x),
                Some("revert" | "revert-layer" | "revert-rule") => {}
                Some(v) if v.eq_ignore_ascii_case("inherit") || (asked == "color" && v.eq_ignore_ascii_case("currentcolor")) || (inherits && v.eq_ignore_ascii_case("unset")) => {}
                Some(v) if self.said && v.eq_ignore_ascii_case("currentcolor") => return Some("currentcolor".into()),
                // (currentcolor)
                Some(v) if v.eq_ignore_ascii_case("currentcolor") && asked != "color" => {
                    asked = "color".into();
                    continue;
                }
                Some(v) if asked == "font-size" => {
                    let n = |s: &str| s.parse::<f64>().ok();
                    let v = match v.to_ascii_lowercase().as_str() {
                        "xx-small" => "9px", "x-small" => "10px", "small" => "13px", "medium" => "16px", "large" => "18px", "x-large" => "24px", "xx-large" => "32px", "xxx-large" => "48px", "larger" => "1.2em", "smaller" => "0.8333em",
                        _ => v,
                    };
                    let (k, rest) = match (v.strip_suffix("em").filter(|v| !v.ends_with('r')).and_then(n), v.strip_suffix('%').and_then(n)) {
                        (Some(k), _) => (k, true),
                        (_, Some(k)) => (k / 100.0, true),
                        _ => (1.0, false),
                    };
                    if !rest {
                        // (Sizes of the root, of lines, of the window and calculations: worked out to px, never below zero.)
                        if let Some(px) = self.font_px(p, x, v) {
                            return Some(format!("{}px", six(if px > 0.0 { px } else { 0.0 })));
                        }
                        return Some(if let Some(k) = n(v) { format!("{k}px") } else { value(property, v) });
                    }
                    let up = self.up(p, x).and_then(|u| self.look(p, u, "font-size", false));
                    return Some(format!("{}px", k * up.and_then(|t| n(t.trim_end_matches("px"))).unwrap_or(16.0)));
                }
                // (MathML Core, 3.3: a whole number, of the parent's or by itself.)
                Some(v) if asked == "math-depth" => {
                    let w = v.trim().to_ascii_lowercase();
                    let up = self.up(p, x);
                    let parent = up.and_then(|u| self.look(p, u, "math-depth", false)).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
                    let n = if w == "auto-add" {
                        Some(parent + i64::from(up.and_then(|u| self.look(p, u, "math-style", false)).is_some_and(|t| t == "compact")))
                    } else if let Some(inner) = w.strip_prefix("add(").and_then(|r| r.strip_suffix(')')) {
                        whole_number(inner).map(|k| parent.saturating_add(k))
                    } else {
                        whole_number(&w)
                    };
                    // (A wrong value in a `style` attribute is not a declaration: what is inherited stays.)
                    return Some(n.unwrap_or(parent).to_string());
                }
                // (Of the letters of what is above it, or a step up or down from its weight.)
                Some(v) if asked == "line-height" && v.ends_with('%') => {
                    let n: f64 = v.trim_end_matches('%').parse().ok()?;
                    let size: f64 = self.look(p, x, "font-size", false)?.trim_end_matches("px").parse().ok()?;
                    return Some(format!("{}px", (n * size * 100.0 + 0.5) as i64 as f64 / 10000.0));
                }
               Some(v) if asked == "font-weight" && v == "bold" => return Some("700".into()),
                Some(v) if asked == "font-weight" && (v == "bolder" || v == "lighter") => {
                    let up = self.up(p, x).and_then(|u| self.look(p, u, "font-weight", false));
                    let w: u32 = match up.as_deref() { Some("bold") => 700, Some(t) => t.parse().unwrap_or(400), None => 400 };
                    let n = if v == "bolder" { if w < 350 { 400 } else if w < 550 { 700 } else { 900.max(w) } } else if w < 550 { 100.min(w) } else if w < 750 { 400 } else { 700 };
                    return Some(n.to_string());
                }
                Some(v) => {
                    let v = if asked.starts_with("--") { None } else { self.in_px(p, x, v, asked != "transform") }.unwrap_or_else(|| v.to_string());
                    if property.ends_with("color") && v.len() > 12 && v.to_ascii_lowercase().contains("currentcolor") {
                        let up = if asked == "color" { self.up(p, x) } else { Some(x) };
                        let c = up.and_then(|u| self.look(p, u, "color", false)).unwrap_or_else(|| "rgb(0, 0, 0)".into());
                        return Some(value(property, &v.to_ascii_lowercase().replace("currentcolor", &c)));
                    }
                    return Some(if taint { crate::inlocuire::taint_whole(format!("{}{}", crate::inlocuire::TAINT_IN, value(property, &v))) } else { value(property, &v) });
                }
                None if inherits => {}
                None if above => return init(p, x),
                // (The sheet of the browser names the element of a transition "root": CSS View Transitions 2, as in Chromium.)
                None if property == "view-transition-name" && self.transitions.contains_key(&el) => return Some("root".into()),
                None => return init(p, el),
            }
            at = self.up(p, x);
            above = true;
        }
        init(p, el)
    }
}

/// The box of a display as a block one ("blockify", CSS Display 3, 2.7).
fn blockified(d: &str) -> String {
    let w = d.trim().to_ascii_lowercase();
    match w.as_str() {
        "inline" | "inline-block" | "contents" | "run-in" | "inline flow" | "inline flow-root" | "ruby" | "ruby-base" | "ruby-text" | "ruby-base-container" | "ruby-text-container" => "block".into(),
        "inline-table" | "inline table" => "table".into(),
        "inline-flex" | "inline flex" => "flex".into(),
        "inline-grid" | "inline grid" => "grid".into(),
        "inline list-item" | "inline flow list-item" => "list-item".into(),
        "inline math" => "block math".into(),
        _ if w.starts_with("table-") => "block".into(),
        _ => d.to_string(),
    }
}

/// A whole number, or a calculation of numbers rounded to the nearest one (CSS Values 4, 10.9); None = it is not one.
fn whole_number(t: &str) -> Option<i64> {
    let t = t.trim();
    // (Written plainly it must be whole: `3.14` is wrong, `calc(3.14)` is rounded.)
    if !t.ends_with(')') {
        return t.strip_prefix('+').unwrap_or(t).parse::<i64>().ok();
    }
    let mut s = crate::socoteli::Sums { t, i: 0, unit: &|_| None, word: &|_| None, deep: 0 };
    let r = s.one()?;
    s.space();
    if s.i != t.len() || r.k != crate::socoteli::Kind::Number || !r.n.is_finite() {
        return None;
    }
    let n = cyber_js::numbers::floor(r.n + 0.5);
    Some(if n > 1e15 { 1_000_000_000_000_000 } else if n < -1e15 { -1_000_000_000_000_000 } else { n as i64 })
}

/// The size of `<font size>` as a keyword (HTML 15.3.5, the rules for parsing a legacy font size).
fn legacy_font_size(v: &str) -> Option<&'static str> {
    let t = v.trim_start_matches([' ', '\t', '\n', '\x0c', '\r']);
    let (way, t) = match t.as_bytes().first() {
        Some(b'+') => (1, &t[1..]),
        Some(b'-') => (-1, &t[1..]),
        _ => (0, t),
    };
    let d = t.bytes().take_while(u8::is_ascii_digit).count();
    if d == 0 {
        return None;
    }
    let n: i64 = t[..d.min(9)].parse().ok()?;
    let n = match way { 1 => 3 + n, -1 => 3 - n, _ => n }.clamp(1, 7);
    Some(["x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large"][(n - 1) as usize])
}

/// Six figures, as numbers are written back; whole numbers stay whole.
fn six(n: f64) -> f64 {
    if n == (n as i64) as f64 || n - n != 0.0 {
        return n;
    }
    let (mut k, mut a) = (1.0, n.abs());
    while a < 100_000.0 && k < 1e12 {
        a *= 10.0;
        k *= 10.0;
    }
    let r = (a + 0.5) as i64 as f64 / k;
    if n < 0.0 { -r } else { r }
}

fn text_of<P: Pagina>(p: &P, el: Node) -> String {
    let mut t = String::new();
    let mut c = p.first_child(el);
    while let Some(x) = c {
        if matches!(p.kind(x), Some(NodeKind::Text | NodeKind::CData)) {
            t.push_str(p.data(x));
        }
        c = p.next_sibling(x);
    }
    t
}

/// `<width> || <style> || <color>`, as a list with repeats (CSS Gaps 1) → the three lists.
fn gap_rule(v: &str) -> Option<[String; 3]> {
    fn one(t: &str) -> [String; 3] {
        let (mut width, mut style, mut ink) = ("medium", "none", "currentcolor");
        for w in cut(t, ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()) {
            match w.to_ascii_lowercase().as_str() {
                "none" | "hidden" | "dotted" | "dashed" | "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => style = w,
                "thin" | "medium" | "thick" | "hairline" => width = w,
                _ if w.starts_with(|c: char| c.is_ascii_digit() || c == '.') || w.starts_with("calc(") => width = w,
                _ => ink = w,
            }
        }
        [width.into(), style.into(), ink.into()]
    }
    let mut out: [Vec<String>; 3] = Default::default();
    for item in cut(v, ',').into_iter().map(str::trim) {
        let inner = item.get(..7).filter(|h| h.eq_ignore_ascii_case("repeat(")).and_then(|_| item[7..].strip_suffix(')'));
        match inner {
            Some(inner) => {
                let l: Vec<&str> = cut(inner, ',').into_iter().map(str::trim).collect();
                let (n, rest) = l.split_first()?;
                let parts: Vec<[String; 3]> = rest.iter().map(|t| one(t)).collect();
                for (i, o) in out.iter_mut().enumerate() {
                    o.push(format!("repeat({n}, {})", parts.iter().map(|x| x[i].as_str()).collect::<Vec<_>>().join(", ")));
                }
            }
            None => {
                for (o, x) in out.iter_mut().zip(one(item)) {
                    o.push(x);
                }
            }
        }
    }
    Some(out.map(|l| l.join(", ")))
}

/// A list of the rules in gaps (CSS Gaps 1), each item as computed; `None` = it is a single value.
fn gap_list(property: &str, v: &str) -> Option<String> {
    if !matches!(property, "column-rule-width" | "row-rule-width" | "column-rule-color" | "row-rule-color" | "column-rule-style" | "row-rule-style") {
        return None;
    }
    let items = cut(v, ',');
    if items.len() == 1 && !v.trim_start().get(..7).is_some_and(|h| h.eq_ignore_ascii_case("repeat(")) {
        return None;
    }
    let leaf = |t: &str| {
        let t = t.trim();
        if property.ends_with("width") {
            match t.to_ascii_lowercase().as_str() {
                "thin" | "hairline" => return "1px".to_string(),
                "medium" => return "3px".to_string(),
                "thick" => return "5px".to_string(),
                _ => {}
            }
        }
        value(property, t)
    };
    let mut out = Vec::new();
    for item in items.into_iter().map(str::trim) {
        match item.get(..7).filter(|h| h.eq_ignore_ascii_case("repeat(")).and_then(|_| item[7..].strip_suffix(')')) {
            Some(inner) => {
                let l: Vec<&str> = cut(inner, ',').into_iter().map(str::trim).collect();
                let (n, rest) = l.split_first()?;
                out.push(format!("repeat({}, {})", n.to_ascii_lowercase(), rest.iter().map(|t| leaf(t)).collect::<Vec<_>>().join(", ")));
            }
            None => out.push(leaf(item)),
        }
    }
    Some(out.join(", "))
}

/// `v` with `sibling-index()` and `sibling-count()` said as the numbers they are for `x`: its place among the elements
/// of its parent, from 1, and how many they are (CSS Values 5, "tree counting"). `None` when `v` has neither.
pub(crate) fn tree_counted<P: Pagina>(p: &P, x: Node, v: &str) -> Option<String> {
    if !v.as_bytes().windows(8).any(|w| w.eq_ignore_ascii_case(b"sibling-")) {
        return None;
    }
    let low = v.to_ascii_lowercase();
    if !low.contains("sibling-index(") && !low.contains("sibling-count(") {
        return None;
    }
    let elements = |mut at: Option<Node>, back: bool| {
        let mut n = 0usize;
        while let Some(c) = at {
            if p.kind(c) == Some(NodeKind::Element) {
                n += 1;
            }
            at = if back { p.prev_sibling(c) } else { p.next_sibling(c) };
        }
        n
    };
    let index = elements(p.prev_sibling(x), true) + 1;
    let count = index + elements(p.next_sibling(x), false);
    let mut out = String::with_capacity(v.len());
    let mut i = 0;
    let b = v.as_bytes();
    while i < b.len() {
        let rest = &low[i..];
        let n = if rest.starts_with("sibling-index(") { Some((index, 14)) } else if rest.starts_with("sibling-count(") { Some((count, 14)) } else { None };
        // (Only the empty form is a number; one with something inside stays as written, and is not valid.)
        let before = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'-' || b[i - 1] == b'_');
        if let (Some((k, len)), true) = (n, before) {
            let mut j = i + len;
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < b.len() && b[j] == b')' {
                out.push_str(&format!("{k}"));
                i = j + 1;
                continue;
            }
        }
        let c = v[i..].chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8().max(1);
    }
    Some(out)
}

/// The guaranteed-invalid value of a custom property, as `look` says it (CSS Variables 1, 2.2); outside it is "".
const INVALID: &str = "\u{3}";

fn value(property: &str, v: &str) -> String {
    if let Some(t) = gap_list(property, v) {
        return t;
    }
    if let Some(t) = font_computed(property, v) {
        return t;
    }
    // (The width of a rule in a gap is a length: CSS Gaps 1, as `border-width`.)
    if matches!(property, "column-rule-width" | "row-rule-width") {
        match v.trim().to_ascii_lowercase().as_str() {
            "thin" | "hairline" => return "1px".into(),
            "medium" => return "3px".into(),
            "thick" => return "5px".into(),
            _ => {}
        }
    }
    if matches!(property, "transform-origin" | "perspective-origin") {
        if let Some(t) = origin_computed(v) {
            return t;
        }
    }
    if matches!(property, "background-position-x" | "background-position-y" | "mask-position-x" | "mask-position-y") && !v.contains('(') {
        if let Some(t) = axis_computed(v) {
            return t;
        }
    }
    if matches!(property, "translate" | "scale" | "rotate") {
        if let Some(t) = own_transform(property, &v.to_ascii_lowercase()) {
            return t;
        }
    }
    if property.ends_with("color") || matches!(property, "fill" | "stroke") {
        if let Some(c) = color(v) {
            return c;
        }
    }
    if v == "0" && (property.starts_with("margin") || property.starts_with("padding") || matches!(property, "width" | "height" | "top" | "left")) {
        return "0px".into();
    }
    if let Some(u) = v.strip_prefix("url(").and_then(|u| u.strip_suffix(')')).filter(|_| cut(v, ' ').len() == 1) {
        return format!("url(\"{}\")", u.trim_matches(['"', '\'']));
    }
    if property.starts_with("--") || matches!(property, "font-family" | "animation-name" | "transition-property" | "container-name" | "container") || v.contains(['"', '\'', '(']) { v.to_string() } else { v.to_ascii_lowercase() }
}

/// `translate`, `scale`, `rotate` as computed (CSS Transforms 2): the last parts that change nothing are not said,
/// a turn about a named axis says it with numbers and one about z says only its angle.
fn own_transform(property: &str, v: &str) -> Option<String> {
    let mut l: Vec<String> = cut(v.trim(), ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).map(String::from).collect();
    if l.is_empty() || l.len() == 1 && l[0] == "none" {
        return None;
    }
    match property {
        "translate" => {
            let zero = |w: &str| w == "0" || w == "0px";
            if l.len() == 3 && zero(&l[2]) {
                l.pop();
            }
            if l.len() == 2 && zero(&l[1]) {
                l.pop();
            }
        }
        "scale" => {
            for w in l.iter_mut() {
                if let Some(n) = w.strip_suffix('%').and_then(|n| n.parse::<f64>().ok()) {
                    *w = format!("{}", six(n / 100.0));
                }
            }
            if l.len() == 3 && l[2].parse::<f64>().ok() == Some(1.0) {
                l.pop();
            }
            if l.len() == 2 && l[0].parse::<f64>().ok().is_some() && l[0].parse::<f64>().ok() == l[1].parse::<f64>().ok() {
                l.pop();
            }
        }
        _ => {
            let (angle, axis): (Vec<String>, Vec<String>) = l.into_iter().partition(|w| w.ends_with("deg") || w.ends_with("rad") || w.ends_with("turn"));
            let axis: Vec<String> = match axis.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
                ["x"] => alloc::vec!["1".into(), "0".into(), "0".into()],
                ["y"] => alloc::vec!["0".into(), "1".into(), "0".into()],
                [] | ["z"] => Vec::new(),
                [a, b, c] if a.parse::<f64>().ok() == Some(0.0) && b.parse::<f64>().ok() == Some(0.0) && c.parse::<f64>().is_ok_and(|n| n > 0.0) => Vec::new(),
                _ => axis,
            };
            l = axis.into_iter().chain(angle).collect();
        }
    }
    Some(l.join(" "))
}

/// Without any rule: the first values, and what the browser's own sheet says of `display`.
pub(crate) fn initial<P: Pagina>(p: &P, el: Node, property: &str) -> Option<String> {
    let name = p.local_name(el);
    Some(
        match property {
            "color" => "rgb(0, 0, 0)",
            // (The sheet of the browser: `:root { view-transition-name: root }`.)
            "view-transition-name" if p.parent(el).and_then(|d| p.kind(d)) == Some(NodeKind::Document) => "root",
            "background-color" => "rgba(0, 0, 0, 0)",
            "background-image" | "transform" | "float" | "translate" | "scale" | "rotate" | "perspective" => "none",
            "transform-origin" | "perspective-origin" => "50% 50%",
            "direction" => if selectors::right_to_left(p, el) { "rtl" } else { "ltr" },
            "visibility" => "visible",
            // (A drawing is cut at its edges.)
            "overflow" | "overflow-x" | "overflow-y" if p.namespace(el) == SVG_NS && matches!(name, "svg" | "symbol" | "image" | "marker" | "pattern" | "foreignObject") && p.parent(el).is_some_and(|u| p.parent(u).is_some()) => "hidden",
            "position" => "static",
            "opacity" => "1",
            "appearance" => if matches!(name, "button" | "input" | "select" | "textarea" | "meter" | "progress") { "auto" } else { "none" },
            "z-index" => "auto",
            "font-size" => "16px",
            "display" if attr(p, el, "hidden").is_some() => "none",
            "display" => match name {
                "head" | "script" | "style" | "template" | "title" | "meta" | "link" | "base" | "noscript" | "datalist" => "none",
                "a" | "abbr" | "b" | "bdi" | "bdo" | "br" | "cite" | "code" | "em" | "font" | "i" | "iframe" | "img" | "label" | "mark" | "q" | "s" | "samp" | "small" | "span" | "strong" | "sub" | "sup" | "time" | "u" | "var" => "inline",
                "button" | "input" | "select" | "textarea" => "inline-block",
                "li" => "list-item",
                "table" => "table",
                "caption" => "table-caption",
                "tr" => "table-row",
                "td" | "th" => "table-cell",
                "thead" => "table-header-group",
                "tbody" => "table-row-group",
                "tfoot" => "table-footer-group",
                "col" => "table-column",
                "colgroup" => "table-column-group",
                "area" | "noembed" | "noframes" | "param" | "rp" => "none",
                "address" | "article" | "aside" | "blockquote" | "body" | "center" | "dd" | "details" | "dialog" | "dir" | "div" | "dl" | "dt" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                | "header" | "hgroup" | "hr" | "html" | "legend" | "listing" | "main" | "menu" | "nav" | "ol" | "optgroup" | "option" | "p" | "plaintext" | "pre" | "search" | "section" | "summary" | "ul" | "xmp" => "block",
                _ => "inline",
            },
            "fill" => "rgb(0, 0, 0)",
            "stroke" | "clip-path" | "mask" | "filter" | "marker-start" | "marker-mid" | "marker-end" | "stroke-dasharray" | "vector-effect" => "none",
            "fill-rule" | "clip-rule" => "nonzero",
            "fill-opacity" | "stroke-opacity" | "stop-opacity" | "flood-opacity" => "1",
            "stroke-width" => "1px",
            "stroke-dashoffset" => "0px",
            "stroke-linecap" => "butt",
            "stroke-linejoin" => "miter",
            "stroke-miterlimit" => "4",
            "text-anchor" => "start",
            "pointer-events" => "auto",
            "stop-color" | "flood-color" => "rgb(0, 0, 0)",
            "lighting-color" => "rgb(255, 255, 255)",
            // (As computed: a width is a percentage, CSS Fonts 4, 2.3.)
            "font-stretch" | "font-width" => "100%",
            // (HTML 15.3: the places around paragraphs, titles and lists.)
            "margin-top" | "margin-bottom" if p.namespace(el) == HTML_NS => match name {
                "p" | "dl" | "ul" | "ol" | "menu" | "blockquote" | "figure" | "pre" | "h4" => "16px",
                "h1" => "21.44px",
                "h2" => "19.92px",
                "h3" => "18.72px",
                "h5" => "22.1776px",
                "h6" => "24.9776px",
                "body" => "8px",
                _ => "0px",
            },
            _ if property.starts_with("margin-") || property.starts_with("padding-") => "0px",
            "border-top-left-radius" | "border-top-right-radius" | "border-bottom-right-radius" | "border-bottom-left-radius" | "border-spacing" => "0px",
            _ => return None,
        }
        .into(),
    )
}

/// A colour as `getComputedStyle` writes it.
fn color(v: &str) -> Option<String> {
    crate::culoare::computed(v)
}

/// A point of the box as computed (CSS Transforms 1, `transform-origin`): across, then down, words as percentages.
pub(crate) fn origin_computed(v: &str) -> Option<String> {
    let l: Vec<String> = cut(v.trim(), ' ').into_iter().map(str::trim).filter(|w| !w.is_empty()).map(|w| w.to_ascii_lowercase()).collect();
    if l.len() == 4 {
        // (An edge and how far from it, twice: `top 20% left 40%`.)
        let (a, b) = if matches!(l[0].as_str(), "top" | "bottom") { ((&l[2], &l[3]), (&l[0], &l[1])) } else { ((&l[0], &l[1]), (&l[2], &l[3])) };
        if !matches!(a.0.as_str(), "left" | "right") || !matches!(b.0.as_str(), "top" | "bottom") {
            return None;
        }
        let edge = |k: &str, o: &str| -> Option<String> {
            if matches!(k, "left" | "top") {
                return Some(if o == "0" { "0px".into() } else { o.to_string() });
            }
            if o == "0" {
                return Some("100%".into());
            }
            if let Some(n) = o.strip_suffix('%').and_then(|n| n.parse::<f64>().ok()) {
                return Some(format!("{}%", 100.0 - n));
            }
            o.ends_with("px").then(|| format!("calc(100% - {o})"))
        };
        return Some(format!("{} {}", edge(a.0, a.1)?, edge(b.0, b.1)?));
    }
    if l.is_empty() || l.len() > 3 {
        return None;
    }
    let vertical = |t: &str| matches!(t, "top" | "bottom");
    let horizontal = |t: &str| matches!(t, "left" | "right");
    let (x, y) = match l.len() {
        1 if vertical(&l[0]) => ("center", l[0].as_str()),
        1 => (l[0].as_str(), "center"),
        _ if vertical(&l[0]) || horizontal(&l[1]) => (l[1].as_str(), l[0].as_str()),
        _ => (l[0].as_str(), l[1].as_str()),
    };
    let word = |t: &str| match t {
        "left" | "top" => "0%".to_string(),
        "center" => "50%".to_string(),
        "right" | "bottom" => "100%".to_string(),
        "0" => "0px".to_string(),
        t => t.to_string(),
    };
    if [x, y].iter().any(|t| matches!(*t, "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "revert-rule")) {
        return None;
    }
    let mut out = format!("{} {}", word(x), word(y));
    if let Some(z) = l.get(2) {
        out.push(' ');
        out.push_str(&word(z));
    }
    Some(out)
}

/// `background-position-x` / `-y` as computed: in each layer the words as percentages, `right 10px` as `calc(100% - 10px)`.
pub(crate) fn axis_computed(v: &str) -> Option<String> {
    let mut out = Vec::new();
    for layer in v.split(',') {
        let l: Vec<String> = layer.split_whitespace().map(|w| w.to_ascii_lowercase()).collect();
        let far = |t: &str| match t { "left" | "top" => Some(0.0), "center" => Some(50.0), "right" | "bottom" => Some(100.0), _ => None };
        match l.as_slice() {
            [a] => out.push(far(a).map(|n| format!("{n}%")).unwrap_or_else(|| a.clone())),
            [a, o] if far(a).is_some_and(|n| n != 50.0) => {
                if far(a) == Some(0.0) {
                    out.push(o.clone());
                } else if let Some(n) = o.strip_suffix('%').and_then(|n| n.parse::<f64>().ok()) {
                    out.push(format!("{}%", 100.0 - n));
                } else if o.ends_with("px") {
                    out.push(format!("calc(100% - {o})"));
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(out.join(", "))
}

// ---- registered custom properties (CSS Properties and Values API 1)

/// `initial`, `inherit`, `unset`, `revert`, `revert-layer`, `revert-rule`.
pub(crate) fn is_wide_keyword(v: &str) -> bool {
    is_wide(v)
}
fn is_wide(v: &str) -> bool {
    matches!(v.trim().to_ascii_lowercase().as_str(), "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "revert-rule")
}
const SYNTAX_TYPES: &[&str] = &["length", "number", "percentage", "length-percentage", "color", "image", "url", "integer", "angle", "time", "resolution", "transform-function", "transform-list", "custom-ident", "string"];
fn is_ident(w: &str) -> bool {
    let b = w.as_bytes();
    let start = |c: u8| c.is_ascii_alphabetic() || c == b'_' || c >= 0x80;
    let first = match b {
        [b'-', b'-', ..] => 2,
        [b'-', c, ..] if start(*c) => 1,
        [c, ..] if start(*c) => 0,
        _ => return false,
    };
    b.len() > first.max(1) - 1 && b[first..].iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-') || *c >= 0x80) && !(first == 2 && b.len() == 2)
}
/// The components of a syntax (`<length> | auto | <color>#`): (a type or a word, its multiplier); `None` = not a syntax,
/// `Some(empty)` = `*`.
fn syntax_parts(s: &str) -> Option<Vec<(String, bool, char)>> {
    let s = s.trim_matches([' ', '\t', '\n', '\r', '\u{c}']);
    if s == "*" {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for one in s.split('|') {
        let one = one.trim_matches([' ', '\t', '\n', '\r', '\u{c}']);
        let (body, many) = match one.as_bytes().last() {
            Some(b'+') => (&one[..one.len() - 1], '+'),
            Some(b'#') => (&one[..one.len() - 1], '#'),
            _ => (one, ' '),
        };
        if let Some(name) = body.strip_prefix('<').and_then(|b| b.strip_suffix('>')) {
            if !SYNTAX_TYPES.contains(&name) || (name == "transform-list" && many != ' ') {
                return None;
            }
            out.push((name.to_string(), true, many));
        } else {
            if !is_ident(body) || is_wide(body) || body.eq_ignore_ascii_case("default") {
                return None;
            }
            out.push((body.to_string(), false, many));
        }
    }
    Some(out)
}
/// The value cut into its parts at the top level: by spaces, and `,` as a part of its own.
fn value_parts(v: &str) -> Vec<&str> {
    let (b, mut out, mut depth, mut start, mut i) = (v.as_bytes(), Vec::new(), 0i32, None::<usize>, 0);
    while i < b.len() {
        let c = b[i];
        if depth == 0 && (c.is_ascii_whitespace() || c == b',') {
            if let Some(s) = start.take() {
                out.push(&v[s..i]);
            }
            if c == b',' {
                out.push(",");
            }
            i += 1;
            continue;
        }
        start.get_or_insert(i);
        match c {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'"' | b'\'' => {
                i += 1;
                while i < b.len() && b[i] != c {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'\\' => i += 1,
            _ => {}
        }
        i += 1;
    }
    if let Some(s) = start {
        out.push(&v[s.min(v.len())..]);
    }
    out
}
/// A number and what follows it: `12.5px` → (12.5, "px").
fn dimension(t: &str) -> Option<(f64, &str)> {
    let b = t.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let digits = |i: &mut usize| { let s = *i; while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } *i > s };
    let whole = digits(&mut i);
    let part = if b.get(i) == Some(&b'.') { i += 1; digits(&mut i) } else { false };
    if !whole && !part {
        return None;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) && b.get(i + 1).is_some_and(|c| c.is_ascii_digit() || ((*c == b'+' || *c == b'-') && b.get(i + 2).is_some_and(u8::is_ascii_digit))) {
        i += 2;
        digits(&mut i);
    }
    Some((t[..i].parse().ok()?, &t[i..]))
}
const ABSOLUTE: &[&str] = &["px", "cm", "mm", "q", "in", "pt", "pc"];
const VIEWPORT: &[&str] = &["vw", "vh", "vi", "vb", "vmin", "vmax", "svw", "svh", "svi", "svb", "svmin", "svmax", "lvw", "lvh", "lvi", "lvb", "lvmin", "lvmax", "dvw", "dvh", "dvi", "dvb", "dvmin", "dvmax"];
const RELATIVE: &[&str] = &["em", "rem", "ex", "rex", "ch", "rch", "cap", "rcap", "ic", "ric", "lh", "rlh", "cqw", "cqh", "cqi", "cqb", "cqmin", "cqmax"];
/// Has the value lengths that depend on the font or on a container (not "computationally independent")?
fn relative(v: &str) -> bool {
    let b = v.as_bytes();
    (0..b.len()).any(|i| {
        if !b[i].is_ascii_digit() || b.get(i + 1).is_some_and(u8::is_ascii_digit) {
            return false;
        }
        let rest = &v[i + 1..];
        let n = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        n > 0 && RELATIVE.iter().any(|u| rest[..n].eq_ignore_ascii_case(u))
    })
}
const MATH: &[&str] = &["calc(", "min(", "max(", "clamp(", "round(", "mod(", "rem(", "abs(", "sign(", "sin(", "cos(", "tan(", "asin(", "acos(", "atan(", "atan2(", "pow(", "sqrt(", "hypot(", "log(", "exp(", "sibling-index(", "sibling-count(", "progress("];
const TRANSFORMS: &[&str] = &["matrix", "matrix3d", "translate", "translatex", "translatey", "translatez", "translate3d", "scale", "scalex", "scaley", "scalez", "scale3d", "rotate", "rotatex", "rotatey", "rotatez", "rotate3d", "skew", "skewx", "skewy", "perspective"];
/// Is one part of a value of this type?
fn part_of(kind: &str, w: &str) -> bool {
    let l = w.to_ascii_lowercase();
    let math = MATH.iter().any(|f| l.starts_with(f)) && l.ends_with(')');
    let unit = |units: &[&str]| dimension(w).is_some_and(|(_, u)| units.iter().any(|x| u.eq_ignore_ascii_case(x)));
    let length = || unit(ABSOLUTE) || unit(VIEWPORT) || unit(RELATIVE) || dimension(w).is_some_and(|(n, u)| u.is_empty() && n == 0.0);
    match kind {
        "length" => length() || math,
        "percentage" => unit(&["%"]) || math,
        "length-percentage" => length() || unit(&["%"]) || math,
        "number" => dimension(w).is_some_and(|(_, u)| u.is_empty()) || math,
        "integer" => (dimension(w).is_some_and(|(_, u)| u.is_empty()) && !w.contains(['.', 'e', 'E'])) || math,
        "angle" => unit(&["deg", "grad", "rad", "turn"]) || math,
        "time" => unit(&["s", "ms"]) || math,
        "resolution" => unit(&["dppx", "dpi", "dpcm", "x"]) || math,
        "color" => matches!(l.as_str(), "currentcolor" | "transparent") || crate::culoare::computed(w).is_some(),
        "url" => (l.starts_with("url(") || l.starts_with("src(")) && l.ends_with(')'),
        "image" => (l.starts_with("url(") || l.contains("gradient(") || l.starts_with("image(") || l.starts_with("image-set(") || l.starts_with("cross-fade(") || l.starts_with("element(")) && l.ends_with(')'),
        "string" => w.len() >= 2 && (w.starts_with('"') && w.ends_with('"') || w.starts_with('\'') && w.ends_with('\'')),
        "custom-ident" => is_ident(w) && !is_wide(w) && !l.eq_ignore_ascii_case("default"),
        "transform-function" | "transform-list" => l.find('(').is_some_and(|i| TRANSFORMS.contains(&&l[..i]) && l.ends_with(')')),
        _ => false,
    }
}
/// Is the value of the syntax (`independent` = also without `var()` and lengths of the font: an `initial-value`)?
pub(crate) fn fits(syntax: &str, v: &str, independent: bool) -> bool {
    let Some(parts) = syntax_parts(syntax) else { return true };
    let lower = v.to_ascii_lowercase();
    if independent && (lower.contains("var(") || lower.contains("attr(") || lower.contains("env(")) {
        return false;
    }
    if parts.is_empty() {
        return true;
    }
    if independent && relative(v) {
        return false;
    }
    let l = value_parts(v.trim());
    if l.is_empty() {
        return false;
    }
    parts.iter().any(|(name, typed, many)| {
        let one = |w: &str| if *typed { part_of(name, w) } else { w == name };
        match (many, name.as_str()) {
            (_, "transform-list") | ('+', _) => l.iter().all(|w| *w != "," && one(w)),
            ('#', _) => l.len() % 2 == 1 && l.iter().enumerate().all(|(i, w)| if i % 2 == 1 { *w == "," } else { *w != "," && one(w) }),
            _ => l.len() == 1 && one(l[0]),
        }
    })
}
/// An `@property` rule (`name` = what follows `@property`), or `None` when it is not valid (CSS Properties and Values API 1, 3).
fn registered_rule(name: &str, body: &str) -> Option<Rc<Registered>> {
    let name = name.trim();
    if !name.starts_with("--") || !is_ident(name) {
        return None;
    }
    let (mut syntax, mut inherits, mut initial) = (String::from("*"), true, None);
    for d in cut(body, ';') {
        let Some((k, v)) = d.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match k.as_str() {
            // (A syntax that is not one, or not a string, is left out: then it is `*`.)
            "syntax" => {
                let q = v.as_bytes().first().copied();
                if let Some(s) = v.strip_prefix(['"', '\'']).and_then(|s| s.strip_suffix(q.map_or('"', char::from))).filter(|_| v.len() >= 2) {
                    if syntax_parts(s).is_some() {
                        syntax = s.to_string();
                    }
                }
            }
            "inherits" if v.eq_ignore_ascii_case("true") => inherits = true,
            "inherits" if v.eq_ignore_ascii_case("false") => inherits = false,
            // (Empty: a space, CSS Properties and Values API 1, 3.3.)
            "initial-value" => initial = Some(if v.is_empty() { String::from(" ") } else { v.to_string() }),
            _ => {}
        }
    }
    if let Some(v) = &initial {
        if !fits(&syntax, v, true) {
            return None;
        }
    }
    Some(Rc::new(Registered { name: name.to_string(), syntax, inherits, initial }))
}

/// A value that cannot be a colour: a number, a length, a string, an address.
fn plainly_no_color(v: &str) -> bool {
    let v = v.trim();
    let l = v.to_ascii_lowercase();
    v.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '"' | '\'' | '.' | '+')) || l.starts_with("url(") || l.starts_with("src(") || l.contains("gradient(")
}

/// What a container query asks of the cascade.
struct Asker<'a, P: Pagina> {
    s: &'a mut Styles,
    p: &'a P,
}
impl<P: Pagina> Ask for Asker<'_, P> {
    fn up(&mut self, n: Node) -> Option<Node> {
        self.s.up(self.p, n)
    }
    fn value(&mut self, n: Node, property: &str) -> Option<String> {
        self.s.computed(self.p, n, property)
    }
    fn size(&mut self, n: Node) -> Option<(f64, f64)> {
        self.s.boxes.get(&n).copied()
    }
    fn resolve(&mut self, n: Node, text: &str) -> Option<String> {
        self.s.with_variables(self.p, n, text).map(|v| crate::inlocuire::clean(&v))
    }
    fn scrolling(&mut self, n: Node) -> Option<[f64; 4]> {
        self.s.scrollers.get(&n).copied()
    }
    fn scrolled(&mut self, n: Node) -> Option<[i8; 2]> {
        self.s.scrolled.get(&n).copied()
    }
    fn registered(&mut self, n: Node, name: &str) -> Option<(String, Option<String>)> {
        self.s.registration(self.p, n, name).map(|r| (r.syntax.clone(), r.initial.clone()))
    }
    fn inherits(&mut self, n: Node, name: &str) -> Option<bool> {
        self.s.registration(self.p, n, name).map(|r| r.inherits)
    }
    fn viewport(&mut self, n: Node) -> Option<(f64, f64)> {
        Some(self.s.views.get(&self.p.owner_document(n)).copied().unwrap_or(self.s.view))
    }
}

/// Are units of the root's letters or of lines written in it (`2rlh`, `1lh`, `3rex`)?
pub(crate) fn has_line_units(t: &str) -> bool {
    let b = t.as_bytes();
    ["lh", "rex", "rch", "ric", "rcap", "ic"].iter().any(|u| t.match_indices(u).any(|(i, _)| {
        let mut j = i;
        if *u == "lh" && j > 0 && b[j - 1] == b'r' {
            j -= 1;
        }
        j > 0 && (b[j - 1].is_ascii_digit() || b[j - 1] == b'.') && !b.get(i + u.len()).is_some_and(|c| c.is_ascii_alphanumeric())
    }))
}
/// Are container units written in it (`10cqw`)?
pub(crate) fn has_cq(t: &str) -> bool {
    let b = t.as_bytes();
    t.match_indices("cq").any(|(i, _)| i > 0 && b[i - 1].is_ascii_digit() && matches!(b.get(i + 2), Some(b'w' | b'h' | b'i' | b'b' | b'm')))
}
