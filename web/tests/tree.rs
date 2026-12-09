//! The html5lib-tests tree construction suite (tests/html5lib/tree-construction/*.dat, MIT): every document (and
//! fragment) parsed, the tree dumped in the suite's format and compared with the expected one.

use cyber_web::dom::{Document, NodeData, NodeId, Ns};
use cyber_web::html::{Options, parse, parse_fragment};

fn dump(doc: &Document, node: NodeId, depth: usize, out: &mut String) {
    for &c in doc.children(node) {
        let ind = format!("| {}", "  ".repeat(depth));
        match &doc.nodes[c].data {
            NodeData::Doctype { name, public_id, system_id } => {
                if public_id.is_empty() && system_id.is_empty() {
                    out.push_str(&format!("{}<!DOCTYPE {}>\n", ind, name));
                } else {
                    out.push_str(&format!("{}<!DOCTYPE {} \"{}\" \"{}\">\n", ind, name, public_id, system_id));
                }
            }
            NodeData::Element(e) => {
                let prefix = match e.ns {
                    Ns::Html => "",
                    Ns::Svg => "svg ",
                    Ns::MathMl => "math ",
                };
                out.push_str(&format!("{}<{}{}>\n", ind, prefix, e.name));
                let mut attrs: Vec<(String, String)> = e
                    .attrs
                    .iter()
                    .map(|a| (match a.prefix { Some(p) => format!("{} {}", p, a.name), None => a.name.clone() }, a.value.clone()))
                    .collect();
                attrs.sort();
                for (n, v) in attrs {
                    out.push_str(&format!("{}  {}=\"{}\"\n", ind, n, v));
                }
                if let Some(t) = e.template {
                    out.push_str(&format!("{}  content\n", ind));
                    dump(doc, t, depth + 2, out);
                }
                dump(doc, c, depth + 1, out);
            }
            NodeData::Text(t) => out.push_str(&format!("{}\"{}\"\n", ind, t)),
            NodeData::Comment(t) => out.push_str(&format!("{}<!-- {} -->\n", ind, t)),
            NodeData::Document | NodeData::Fragment => {}
        }
    }
}

struct Case {
    data: String,
    fragment: Option<String>,
    scripting: Option<bool>,
    document: String,
}

fn cases(text: &str) -> Vec<Case> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.split('\n').collect();
    let mut i = 0;
    while i < lines.len() {
        if lines[i] != "#data" {
            i += 1;
            continue;
        }
        i += 1;
        let mut data = Vec::new();
        while i < lines.len() && !lines[i].starts_with("#errors") {
            data.push(lines[i]);
            i += 1;
        }
        let (mut fragment, mut scripting, mut document) = (None, None, Vec::new());
        let mut section = "";
        while i < lines.len() {
            let l = lines[i];
            if l == "#data" && (i == 0 || lines[i - 1].is_empty()) {
                break;
            }
            match l {
                "#errors" | "#new-errors" | "#document-fragment" | "#document" => section = l,
                "#script-on" => scripting = Some(true),
                "#script-off" => scripting = Some(false),
                _ => match section {
                    "#document-fragment" => fragment = Some(l.to_string()),
                    "#document" => document.push(l),
                    _ => {}
                },
            }
            i += 1;
        }
        while document.last().is_some_and(|l| l.is_empty()) {
            document.pop();
        }
        out.push(Case { data: data.join("\n"), fragment, scripting, document: document.join("\n") + "\n" });
    }
    out
}

#[test]
fn html5lib_tree_construction() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/html5lib/tree-construction");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "dat")).collect();
    files.sort();
    let (mut pass, mut fail) = (0, 0);
    let mut per_file = Vec::new();
    let show = std::env::var("ARATA").ok();
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&f).unwrap();
        let (mut p, mut q) = (0, 0);
        for (c, scripting) in cases(&text).into_iter().flat_map(|c| {
            // A test without #script-on / #script-off holds in both modes.
            let modes: Vec<bool> = match c.scripting { Some(s) => vec![s], None => vec![false, true] };
            modes.into_iter().map(move |m| (Case { data: c.data.clone(), fragment: c.fragment.clone(), scripting: c.scripting, document: c.document.clone() }, m))
        }) {
            let doc = match &c.fragment {
                Some(ctx) => {
                    let (ns, name) = match ctx.split_once(' ') {
                        Some(("svg", n)) => (Ns::Svg, n),
                        Some(("math", n)) => (Ns::MathMl, n),
                        _ => (Ns::Html, ctx.as_str()),
                    };
                    parse_fragment(&c.data, ns, name, Options { scripting, xml: false })
                }
                None => parse(&c.data, Options { scripting, xml: false }),
            };
            let mut got = String::new();
            dump(&doc, Document::ROOT, 0, &mut got);
            if got == c.document {
                p += 1;
            } else {
                q += 1;
                if show.as_deref().is_some_and(|s| name.contains(s)) {
                    eprintln!("PICA {} {:?}{}\n--- vrut:\n{}--- avut:\n{}", name, c.data, c.fragment.as_deref().map(|f| format!(" (fragment {})", f)).unwrap_or_default(), c.document, got);
                }
            }
        }
        pass += p;
        fail += q;
        per_file.push(format!("{}: {}/{}", name, p, p + q));
    }
    eprintln!("{}", per_file.join("\n"));
    eprintln!("arbore html5lib: {} trec, {} pica ({:.1} %)", pass, fail, 100.0 * pass as f64 / (pass + fail) as f64);
    assert!(fail == 0, "{} teste ale arborelui pica", fail);
}

#[test]
fn xml_namespace_prefixes_on_svg_elements() {
    let doc = parse(r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><svg:svg xmlns:svg="http://www.w3.org/2000/svg" height="5"><svg:rect width="1" height="1"/></svg:svg><p>x</p></body></html>"#, Options { xml: true, ..Options::default() });
    let mut out = String::new();
    dump(&doc, Document::ROOT, 0, &mut out);
    assert!(out.contains("<svg svg>"), "{out}");
    assert!(out.contains("<svg rect>"), "{out}");
    assert!(out.contains("<p>"), "{out}");
}

#[test]
fn xml_keeps_table_parts_where_written() {
    // XML has none of HTML's table repairs: a cell outside a table stays in its div, a row gets no tbody.
    let doc = parse(r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><div><td>a</td></div><table><tr><td>b</td></tr></table></body></html>"#, Options { xml: true, ..Options::default() });
    let mut out = String::new();
    dump(&doc, Document::ROOT, 0, &mut out);
    assert!(out.contains("<div>\n|       <td>"), "{out}");
    assert!(!out.contains("<tbody>"), "{out}");
}
