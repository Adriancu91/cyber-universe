//! HTML that is cleaned while it is read (HTML Standard, "sanitization": `setHTML`, `Sanitizer`): which elements, attributes,
//! comments and processing instructions come into the tree. The rules are made in `js/65-curat.js`; the parser asks here.

use crate::tree::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fate {
    Keep,
    /// Not in the tree, nor what is inside.
    Gone,
    /// Only what is inside.
    Open,
}

#[derive(Default)]
pub struct Rules {
    /// The elements allowed, with rules of their own; `None` = all but `removed`.
    elements: Option<BTreeMap<String, Local>>,
    removed: BTreeSet<String>,
    replaced: BTreeSet<String>,
    attributes: Option<BTreeSet<String>>,
    removed_attributes: BTreeSet<String>,
    instructions: Option<BTreeSet<String>>,
    removed_instructions: BTreeSet<String>,
    comments: bool,
    data_attributes: bool,
    javascript: bool,
}

#[derive(Default)]
struct Local {
    attributes: Option<BTreeSet<String>>,
    removed: BTreeSet<String>,
}

fn key(ns: &str, name: &str) -> String {
    let mut k = String::with_capacity(ns.len() + name.len() + 1);
    k.push_str(ns);
    k.push('\0');
    k.push_str(name);
    k
}

impl Rules {
    /// From the list that the prelude makes: each set begins with its size ("-" = there is none), each name comes after its
    /// namespace.
    pub fn read<'a>(mut words: impl Iterator<Item = &'a str>) -> Self {
        fn names<'a>(words: &mut impl Iterator<Item = &'a str>) -> Option<BTreeSet<String>> {
            let n: usize = words.next()?.parse().ok()?;
            Some((0..n).map_while(|_| Some(key(words.next()?, words.next()?))).collect())
        }
        let mut r = Rules::default();
        let flags = words.next().unwrap_or("");
        r.comments = flags.contains('c');
        r.data_attributes = flags.contains('d');
        r.javascript = flags.contains('j');
        if let Some(n) = words.next().and_then(|n| n.parse::<usize>().ok()) {
            let mut all = BTreeMap::new();
            for _ in 0..n {
                let (Some(ns), Some(name)) = (words.next(), words.next()) else { break };
                let local = Local { attributes: names(&mut words), removed: names(&mut words).unwrap_or_default() };
                all.insert(key(ns, name), local);
            }
            r.elements = Some(all);
        }
        r.removed = names(&mut words).unwrap_or_default();
        r.replaced = names(&mut words).unwrap_or_default();
        r.attributes = names(&mut words);
        r.removed_attributes = names(&mut words).unwrap_or_default();
        r.instructions = names(&mut words);
        r.removed_instructions = names(&mut words).unwrap_or_default();
        r
    }

    pub fn element(&self, ns: &str, name: &str) -> Fate {
        let k = key(ns, name);
        if self.replaced.contains(&k) {
            Fate::Open
        } else if self.removed.contains(&k) || self.elements.as_ref().is_some_and(|e| !e.contains_key(&k)) {
            Fate::Gone
        } else {
            Fate::Keep
        }
    }

    pub fn comments(&self) -> bool {
        self.comments
    }

    pub fn instruction(&self, target: &str) -> bool {
        let k = key("", target);
        self.instructions.as_ref().map_or_else(|| !self.removed_instructions.contains(&k), |l| l.contains(&k))
    }

    /// May this attribute of the element stay?
    pub fn attribute(&self, el: (&str, &str), ns: &str, name: &str, value: &str) -> bool {
        let k = key(ns, name);
        let own = self.elements.as_ref().and_then(|e| e.get(&key(el.0, el.1)));
        if own.is_some_and(|o| o.removed.contains(&k)) || self.removed_attributes.contains(&k) {
            return false;
        }
        let listed = own.and_then(|o| o.attributes.as_ref()).map(|l| l.contains(&k));
        let allowed = match &self.attributes {
            Some(all) => all.contains(&k) || listed == Some(true) || (self.data_attributes && ns.is_empty() && name.starts_with("data-")),
            None => listed != Some(false),
        };
        allowed && (self.javascript || !runs(el, ns, name, value))
    }
}

/// Is it an address that runs a script, where the element goes to it, or an animation that could write one?
fn runs(el: (&str, &str), ns: &str, name: &str, value: &str) -> bool {
    let goes = match (el.0, ns) {
        (HTML_NS, "") => matches!((el.1, name), ("a" | "area" | "base", "href") | ("button" | "input", "formaction") | ("form", "action") | ("iframe", "src")),
        (SVG_NS, "") if matches!(el.1, "animate" | "animateTransform" | "set") && name == "attributeName" => {
            return value == "href" || value.split_once(':').is_some_and(|(_, l)| l == "href");
        }
        (SVG_NS, "" | XLINK_NS) => el.1 == "a" && name == "href",
        (MATHML_NS, "" | XLINK_NS) => name == "href",
        _ => false,
    };
    goes && value.trim_start_matches(|c: char| c <= ' ').chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).take(11).map(|c| c.to_ascii_lowercase()).eq("javascript:".chars())
}
