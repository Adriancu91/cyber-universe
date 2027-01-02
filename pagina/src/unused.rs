//! Which nodes does nobody need any more? A tree that is not in a page stays as long as a script holds any node of it.
//! Here is the part that knows the trees; the engine (`vm::unused`) tells which wrappers the scripts still hold.

use crate::bridge::Bridge;
use crate::tree::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

impl<P: Pagina + 'static> Bridge<P> {
    /// The root of the tree of `n`; a shadow tree and the content of a template go on with the tree of their element.
    fn top(&self, n: Node) -> Node {
        let mut n = n;
        // (The bound only keeps a wrong page engine from holding us here.)
        for _ in 0..1_000_000 {
            match self.page.parent(n).or_else(|| self.hosts.get(&n).copied()) {
                Some(p) => n = p,
                None => break,
            }
        }
        n
    }

    /// All nodes that live and die with the tree of `top`: its nodes, the contents of templates, shadow trees.
    fn whole(&mut self, top: Node, seen: &mut BTreeSet<Node>, out: &mut Vec<Node>) {
        let mut todo = alloc::vec![top];
        while let Some(x) = todo.pop() {
            if !seen.insert(x) {
                continue;
            }
            out.push(x);
            let mut c = self.page.first_child(x);
            while let Some(y) = c {
                todo.push(y);
                c = self.page.next_sibling(y);
            }
            if self.page.local_name(x) == "template" && self.page.kind(x) == Some(NodeKind::Element) {
                todo.extend(self.page.template_content(x));
            }
            todo.extend(self.shadows.get(&x));
        }
    }

    /// Nodes and the number of the group of each one, for the trees that are in none of the `live` documents. The
    /// trees of the same document that is not shown are one group: they can all ask for it.
    pub(crate) fn look_for_unused(&mut self, live: &[Node]) -> (Vec<Node>, Vec<Node>) {
        let mut groups: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
        let mut tops: BTreeSet<Node> = BTreeSet::new();
        for n in core::mem::take(&mut self.loose) {
            if self.page.kind(n).is_some() {
                tops.insert(self.top(n));
            }
        }
        let mut seen = BTreeSet::new();
        for t in tops {
            let doc = self.page.owner_document(t);
            if live.contains(&t) {
                continue;
            }
            let mut nodes = Vec::new();
            if live.contains(&doc) {
                self.whole(t, &mut seen, &mut nodes);
                groups.entry(t).or_default().extend(nodes);
            } else {
                self.whole(t, &mut seen, &mut nodes);
                self.whole(doc, &mut seen, &mut nodes);
                groups.entry(doc).or_default().extend(nodes);
            }
        }
        self.loose_groups = groups.into_values().collect();
        let (mut ids, mut of) = (Vec::new(), Vec::new());
        for (k, g) in self.loose_groups.iter().enumerate() {
            ids.extend(g);
            of.extend(g.iter().map(|_| k as Node));
        }
        (ids, of)
    }

    /// For the collector (`Host::dead_groups`, part 373): the nodes of each closed document, with the trees out of it
    /// that it owns — as `look_for_unused` groups them. Those that a script holds stay, with their group.
    pub(crate) fn closed_groups(&mut self) -> Vec<Vec<Node>> {
        let page = &self.page;
        self.dead_docs.retain(|d| page.kind(*d) == Some(NodeKind::Document));
        if self.dead_docs.is_empty() {
            return Vec::new();
        }
        let mut tops: BTreeSet<Node> = BTreeSet::new();
        for &n in self.loose.iter().chain(self.loose_groups.iter().flatten()) {
            if self.page.kind(n).is_some() {
                tops.insert(self.top(n));
            }
        }
        let mut owned: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
        for t in tops {
            if self.page.kind(t) != Some(NodeKind::Document) {
                owned.entry(self.page.owner_document(t)).or_default().push(t);
            }
        }
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for d in self.dead_docs.clone() {
            let mut nodes = Vec::new();
            self.whole(d, &mut seen, &mut nodes);
            for &t in owned.get(&d).map_or(&[][..], Vec::as_slice) {
                self.whole(t, &mut seen, &mut nodes);
            }
            out.push(nodes);
        }
        out
    }

    /// The groups `dead` (numbers from the last `look_for_unused`) go; the others are looked at again next time.
    pub(crate) fn drop_unused(&mut self, dead: &[usize]) -> usize {
        let mut count = 0;
        for (k, g) in core::mem::take(&mut self.loose_groups).into_iter().enumerate() {
            let roots: Vec<Node> = g.iter().copied().filter(|n| self.page.parent(*n).is_none()).collect();
            if !dead.contains(&k) {
                self.loose.extend(roots);
                continue;
            }
            for n in &g {
                self.shadows.remove(n);
                self.hosts.remove(n);
                self.targets.remove(n);
            }
            count += g.len();
            for r in roots {
                self.page.forget(r);
            }
        }
        count
    }
}
