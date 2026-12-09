//! The DOM the parser builds: every node in one vector, linked by indices (no pointers, no reference counting).
//! Node 0 is the Document. A `template` element's contents live in a separate DocumentFragment node.

use alloc::{string::String, vec::Vec};

pub type NodeId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ns {
    Html,
    Svg,
    MathMl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quirks {
    No,
    Limited,
    Full,
}

/// An attribute; `prefix` is set for the namespaced ones of foreign content (`xlink:href`, `xml:lang`, `xmlns:xlink`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub prefix: Option<&'static str>,
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub ns: Ns,
    pub name: String,
    pub attrs: Vec<Attribute>,
    /// The DocumentFragment holding a `template` element's contents.
    pub template: Option<NodeId>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.prefix.is_none() && a.name == name).map(|a| a.value.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeData {
    Document,
    Fragment,
    Doctype { name: String, public_id: String, system_id: String },
    Element(Element),
    Text(String),
    Comment(String),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub data: NodeData,
}

#[derive(Clone, Debug)]
pub struct Document {
    pub nodes: Vec<Node>,
    pub quirks: Quirks,
    /// Parsed as XML (XHTML): attribute names keep their case.
    pub xml: bool,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub const ROOT: NodeId = 0;

    pub fn new() -> Document {
        Document { nodes: alloc::vec![Node { parent: None, children: Vec::new(), data: NodeData::Document }], quirks: Quirks::No, xml: false }
    }

    pub fn create(&mut self, data: NodeData) -> NodeId {
        self.nodes.push(Node { parent: None, children: Vec::new(), data });
        self.nodes.len() - 1
    }

    pub fn element(&self, id: NodeId) -> Option<&Element> {
        match &self.nodes[id].data {
            NodeData::Element(e) => Some(e),
            _ => None,
        }
    }

    pub fn element_mut(&mut self, id: NodeId) -> Option<&mut Element> {
        match &mut self.nodes[id].data {
            NodeData::Element(e) => Some(e),
            _ => None,
        }
    }

    /// True when `id` is an element in namespace `ns` named `name`.
    pub fn is(&self, id: NodeId, ns: Ns, name: &str) -> bool {
        self.element(id).is_some_and(|e| e.ns == ns && e.name == name)
    }

    /// True when `id` is an HTML element whose name is one of `names`.
    pub fn is_html(&self, id: NodeId, names: &[&str]) -> bool {
        self.element(id).is_some_and(|e| e.ns == Ns::Html && names.contains(&e.name.as_str()))
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].parent
    }

    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.nodes[id].children
    }

    /// Takes `child` out of its parent, if it has one.
    pub fn detach(&mut self, child: NodeId) {
        if let Some(p) = self.nodes[child].parent.take() {
            self.nodes[p].children.retain(|&c| c != child);
        }
    }

    /// Inserts `child` into `parent` before `before` (at the end when None), taking it out of its old place first.
    pub fn insert(&mut self, parent: NodeId, child: NodeId, before: Option<NodeId>) {
        self.detach(child);
        let at = before.and_then(|b| self.nodes[parent].children.iter().position(|&c| c == b)).unwrap_or(self.nodes[parent].children.len());
        self.nodes[parent].children.insert(at, child);
        self.nodes[child].parent = Some(parent);
    }

    pub fn append(&mut self, parent: NodeId, child: NodeId) {
        self.insert(parent, child, None);
    }

    /// Inserts text, joining it to the Text node right before the insertion point when there is one.
    pub fn insert_text(&mut self, parent: NodeId, text: &str, before: Option<NodeId>) {
        let kids = &self.nodes[parent].children;
        let at = before.and_then(|b| kids.iter().position(|&c| c == b)).unwrap_or(kids.len());
        if at > 0 {
            let prev = kids[at - 1];
            if let NodeData::Text(t) = &mut self.nodes[prev].data {
                t.push_str(text);
                return;
            }
        }
        let t = self.create(NodeData::Text(String::from(text)));
        self.insert(parent, t, before);
    }

    /// The text of all Text nodes below `id`, in document order.
    pub fn text_content(&self, id: NodeId) -> String {
        let mut out = String::new();
        let mut stack = alloc::vec![id];
        while let Some(n) = stack.pop() {
            if let NodeData::Text(t) = &self.nodes[n].data {
                out.push_str(t);
            }
            stack.extend(self.nodes[n].children.iter().rev());
        }
        out
    }
}
