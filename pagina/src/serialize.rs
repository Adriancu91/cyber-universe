//! Nodes to text: the HTML fragment serialization algorithm and the "DOM Parsing and Serialization" XML one.

use crate::tree::*;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

const VOID: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input", "keygen", "link", "meta", "param", "source", "track",
    "wbr",
];
const RAW: &[&str] = &["style", "script", "xmp", "iframe", "noembed", "noframes", "plaintext", "noscript"];

fn escape(s: &str, attr: bool, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

const MARK: &str = " customelementregistry=\"\"";

/// HTML text of the node (`outer`) or of its children. `shadows`: elements whose shadow root is written too, with the root
/// and the opening tag for it. `marked` (sorted): elements that get the attribute `customelementregistry`.
#[inline(never)]
pub fn html_with<P: Pagina>(p: &mut P, n: Node, outer: bool, shadows: &[(Node, Node, String)], marked: &[Node]) -> String {
    enum Work {
        Node(Node),
        End(String),
    }
    let mut out = String::new();
    let mut todo: Vec<Work> = Vec::new();
    fn children<P: Pagina>(p: &mut P, n: Node) -> Vec<Work> {
        let from = if p.local_name(n) == "template" && p.namespace(n) == HTML_NS { p.template_content(n).unwrap_or(n) } else { n };
        let mut v = Vec::new();
        let mut c = p.last_child(from);
        while let Some(x) = c {
            v.push(Work::Node(x));
            c = p.prev_sibling(x);
        }
        v
    }
    // (What a script has put inside `<br>` and the like is not written.)
    if !outer && p.namespace(n) == HTML_NS && VOID.contains(&p.local_name(n)) {
        return out;
    }
    let inside = |p: &mut P, todo: &mut Vec<Work>, out: &mut String, n: Node| {
        todo.extend(children(p, n));
        if let Some((_, root, tag)) = shadows.iter().find(|s| s.0 == n) {
            out.push_str(tag);
            todo.push(Work::End("</template>".into()));
            todo.extend(children(p, *root));
        }
    };
    if outer { todo.push(Work::Node(n)) } else { inside(p, &mut todo, &mut out, n) }
    while let Some(w) = todo.pop() {
        let n = match w {
            Work::End(t) => {
                out.push_str(&t);
                continue;
            }
            Work::Node(n) => n,
        };
        match p.kind(n) {
            Some(NodeKind::Element) => {
                let ns = p.namespace(n);
                let name = if matches!(ns, HTML_NS | SVG_NS | MATHML_NS) || p.prefix(n).is_empty() {
                    p.local_name(n).to_string()
                } else {
                    format!("{}:{}", p.prefix(n), p.local_name(n))
                };
                let is_html = ns == HTML_NS;
                out.push('<');
                out.push_str(&name);
                if marked.binary_search(&n).is_ok() {
                    out.push_str(MARK);
                }
                for i in 0..p.attr_count(n) {
                    let Some(a) = p.attr_at(n, i) else { break };
                    out.push(' ');
                    match a.ns {
                        XML_NS => out.push_str("xml:"),
                        XMLNS_NS if a.local != "xmlns" => out.push_str("xmlns:"),
                        XLINK_NS => out.push_str("xlink:"),
                        "" | XMLNS_NS => {}
                        _ if !a.prefix.is_empty() => {
                            out.push_str(a.prefix);
                            out.push(':');
                        }
                        _ => {}
                    }
                    out.push_str(a.local);
                    out.push_str("=\"");
                    escape(a.value, true, &mut out);
                    out.push('"');
                }
                out.push('>');
                if is_html && VOID.contains(&name.as_str()) {
                    continue;
                }
                todo.push(Work::End(format!("</{name}>")));
                inside(p, &mut todo, &mut out, n);
            }
            Some(NodeKind::Text | NodeKind::CData) => {
                let raw = p.parent(n).is_some_and(|x| p.namespace(x) == HTML_NS && RAW.contains(&p.local_name(x)));
                if raw { out.push_str(p.data(n)) } else { escape(p.data(n), false, &mut out) }
            }
            Some(NodeKind::Comment) => out.push_str(&format!("<!--{}-->", p.data(n))),
            Some(NodeKind::Pi) => out.push_str(&format!("<?{} {}?>", p.local_name(n), p.data(n))),
            Some(NodeKind::Doctype) => out.push_str(&format!("<!DOCTYPE {}>", p.local_name(n))),
            Some(NodeKind::Document | NodeKind::Fragment) => todo.extend(children(p, n)),
            None => {}
        }
    }
    out
}

fn escape_xml(s: &str, attr: bool, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            '\t' if attr => out.push_str("&#9;"),
            '\n' if attr => out.push_str("&#10;"),
            '\r' if attr => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
}

/// XML text of the node (`outer`) or of its children. `None` = nested too deep.
#[inline(never)]
pub fn xml<P: Pagina>(p: &mut P, n: Node, outer: bool, marked: &[Node]) -> Option<String> {
    let mut out = String::new();
    let mut scope: Vec<(String, String)> = alloc::vec![("xml".into(), XML_NS.into())];
    if outer {
        xml_node(p, n, &mut scope, &mut 0, marked, 0, &mut out)?;
    } else {
        let mut c = p.first_child(n);
        while let Some(x) = c {
            xml_node(p, x, &mut scope, &mut 0, marked, 0, &mut out)?;
            c = p.next_sibling(x);
        }
    }
    Some(out)
}

fn find<'a>(scope: &'a [(String, String)], prefix: &str) -> Option<&'a str> {
    scope.iter().rev().find(|x| x.0 == prefix).map(|x| x.1.as_str())
}

fn xml_node<P: Pagina>(p: &mut P, n: Node, scope: &mut Vec<(String, String)>, gen_id: &mut u32, marked: &[Node], depth: u32, out: &mut String) -> Option<()> {
    if depth > 800 {
        return None;
    }
    match p.kind(n)? {
        NodeKind::Element => {
            let base = scope.len();
            let ns = p.namespace(n).to_string();
            // The declarations written on the element itself.
            for i in 0..p.attr_count(n) {
                let Some(a) = p.attr_at(n, i) else { break };
                if a.ns == XMLNS_NS {
                    let pre = if a.local == "xmlns" && a.prefix.is_empty() { "" } else { a.local };
                    scope.push((pre.into(), a.value.into()));
                }
            }
            let mut extra: Vec<(String, String)> = Vec::new();
            let mut prefix = p.prefix(n).to_string();
            let mut skip_default = false;
            if ns == XML_NS {
                prefix = "xml".into();
            } else if prefix.is_empty() {
                if find(scope, "").unwrap_or("") != ns {
                    // Its own xmlns="" says something else: the element's namespace wins.
                    skip_default = scope[base..].iter().any(|x| x.0.is_empty());
                    scope.retain({
                        let mut i = 0;
                        move |x| {
                            i += 1;
                            !(i > base && x.0.is_empty())
                        }
                    });
                    scope.push((String::new(), ns.clone()));
                    extra.push((String::new(), ns.clone()));
                }
            } else if find(scope, &prefix) != Some(&ns) {
                scope.push((prefix.clone(), ns.clone()));
                extra.push((prefix.clone(), ns.clone()));
            }
            let name = if prefix.is_empty() { p.local_name(n).to_string() } else { format!("{prefix}:{}", p.local_name(n)) };
            out.push('<');
            out.push_str(&name);
            for (pre, v) in &extra {
                out.push_str(if pre.is_empty() { " xmlns" } else { " xmlns:" });
                out.push_str(pre);
                out.push_str("=\"");
                escape_xml(v, true, out);
                out.push('"');
            }
            if marked.binary_search(&n).is_ok() {
                out.push_str(MARK);
            }
            for i in 0..p.attr_count(n) {
                let Some(a) = p.attr_at(n, i) else { break };
                if skip_default && a.ns == XMLNS_NS && a.local == "xmlns" {
                    continue;
                }
                let mut decl = None;
                let q = match a.ns {
                    "" => a.local.to_string(),
                    XML_NS => format!("xml:{}", a.local),
                    XMLNS_NS => if a.local == "xmlns" { "xmlns".into() } else { format!("xmlns:{}", a.local) },
                    ans => {
                        let pre = if !a.prefix.is_empty() && find(scope, a.prefix) == Some(ans) {
                            a.prefix.to_string()
                        } else if let Some(x) = scope.iter().rev().find(|x| x.1 == ans && !x.0.is_empty() && find(scope, &x.0) == Some(ans)) {
                            x.0.clone()
                        } else {
                            let pre = if !a.prefix.is_empty() && find(&scope[base..], a.prefix).is_none() {
                                a.prefix.to_string()
                            } else {
                                *gen_id += 1;
                                format!("ns{gen_id}")
                            };
                            decl = Some((pre.clone(), ans.to_string()));
                            pre
                        };
                        format!("{pre}:{}", a.local)
                    }
                };
                if let Some((pre, v)) = &decl {
                    out.push_str(&format!(" xmlns:{pre}=\""));
                    escape_xml(v, true, out);
                    out.push('"');
                }
                out.push(' ');
                out.push_str(&q);
                out.push_str("=\"");
                escape_xml(a.value, true, out);
                out.push('"');
                scope.extend(decl);
            }
            let is_html = ns == HTML_NS;
            let from = if is_html && p.local_name(n) == "template" { p.template_content(n).unwrap_or(n) } else { n };
            match p.first_child(from) {
                None if is_html && VOID.contains(&p.local_name(n)) => out.push_str(" />"),
                None if !is_html => out.push_str("/>"),
                first => {
                    out.push('>');
                    let mut c = first;
                    while let Some(x) = c {
                        xml_node(p, x, scope, gen_id, marked, depth + 1, out)?;
                        c = p.next_sibling(x);
                    }
                    out.push_str(&format!("</{name}>"));
                }
            }
            scope.truncate(base);
        }
        NodeKind::Text => escape_xml(p.data(n), false, out),
        NodeKind::CData => out.push_str(&format!("<![CDATA[{}]]>", p.data(n))),
        NodeKind::Comment => out.push_str(&format!("<!--{}-->", p.data(n))),
        NodeKind::Pi => out.push_str(&format!("<?{} {}?>", p.local_name(n), p.data(n))),
        NodeKind::Doctype => {
            let (public, system) = p.doctype_ids(n);
            out.push_str("<!DOCTYPE ");
            out.push_str(p.local_name(n));
            if !public.is_empty() {
                out.push_str(&format!(" PUBLIC \"{public}\""));
            } else if !system.is_empty() {
                out.push_str(" SYSTEM");
            }
            if !system.is_empty() {
                out.push_str(&format!(" \"{system}\""));
            }
            out.push('>');
        }
        NodeKind::Document | NodeKind::Fragment => {
            let mut c = p.first_child(n);
            while let Some(x) = c {
                xml_node(p, x, scope, gen_id, marked, depth + 1, out)?;
                c = p.next_sibling(x);
            }
        }
    }
    Some(())
}
