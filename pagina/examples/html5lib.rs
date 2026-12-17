//! The parser (`src/html.rs`) against the files of html5lib-tests (`*.dat`), without a page.
//!
//! `cargo run --release --example html5lib -- <folder with .dat files> [-v]`

use cyber_pagina::arbore::Arbore;
use cyber_pagina::tree::*;
use std::fmt::Write;

fn show(p: &mut Arbore, n: Node, depth: usize, out: &mut String) {
    let pad = format!("| {}", "  ".repeat(depth));
    match p.kind(n) {
        Some(NodeKind::Doctype) => {
            let (a, b) = p.doctype_ids(n);
            let _ = if a.is_empty() && b.is_empty() { writeln!(out, "{pad}<!DOCTYPE {}>", p.local_name(n)) } else { writeln!(out, "{pad}<!DOCTYPE {} \"{a}\" \"{b}\">", p.local_name(n)) };
        }
        Some(NodeKind::Text) => drop(writeln!(out, "{pad}\"{}\"", p.data(n))),
        Some(NodeKind::Comment) => drop(writeln!(out, "{pad}<!-- {} -->", p.data(n))),
        Some(NodeKind::Pi) => drop(writeln!(out, "{pad}<?{} {}?>", p.local_name(n), p.data(n))),
        Some(NodeKind::Element) => {
            let ns = match p.namespace(n) {
                SVG_NS => "svg ",
                MATHML_NS => "math ",
                _ => "",
            };
            let _ = writeln!(out, "{pad}<{ns}{}>", p.local_name(n));
            let mut attrs: Vec<(String, String)> = (0..p.attr_count(n)).filter_map(|i| p.attr_at(n, i)).map(|a| (match a.ns {
                XLINK_NS => format!("xlink {}", a.local),
                XML_NS => format!("xml {}", a.local),
                XMLNS_NS => format!("xmlns {}", a.local),
                _ => a.local.to_string(),
            }, a.value.to_string())).collect();
            attrs.sort();
            for (k, v) in attrs {
                let _ = writeln!(out, "{pad}  {k}=\"{v}\"");
            }
            if let Some(c) = p.template_content(n) {
                let _ = writeln!(out, "{pad}  content");
                children(p, c, depth + 2, out);
            }
            children(p, n, depth + 1, out);
        }
        _ => {}
    }
}

fn children(p: &mut Arbore, n: Node, depth: usize, out: &mut String) {
    let mut c = p.first_child(n);
    while let Some(x) = c {
        show(p, x, depth, out);
        c = p.next_sibling(x);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let loud = args.iter().any(|a| a == "-v");
    let (mut good, mut all) = (0, 0);
    let mut files: Vec<_> = std::fs::read_dir(&args[0]).expect("a folder").flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "dat")).collect();
    files.sort();
    for f in files {
        let text = std::fs::read(&f).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let (mut ok, mut n) = (0, 0);
        for case in format!("\n{text}").split("\n#data\n").skip(1) {
            let (data, rest) = case.split_once("\n#errors").or_else(|| case.split_once("\n#document")).unwrap_or((case, ""));
            let rest = format!("\n#errors{rest}");
            let want = rest.split_once("\n#document\n").map_or("", |x| x.1.split("\n\n#description").next().unwrap_or("")).trim_end_matches('\n');
            let part = rest.split_once("\n#document-fragment\n").map(|x| x.1.lines().next().unwrap_or("").to_string());
            for scripts in [true, false] {
                if rest.contains(if scripts { "\n#script-off" } else { "\n#script-on" }) {
                    continue;
                }
                n += 1;
                let mut p = Arbore::new(true);
                let mut out = String::new();
                if let Some(c) = &part {
                    let (ns, name) = match c.split_once(' ') {
                        Some(("svg", n)) => (SVG_NS, n),
                        Some(("math", n)) => (MATHML_NS, n),
                        _ => (HTML_NS, c.as_str()),
                    };
                    let doc = p.new_document(true);
                    let el = p.new_node(doc, NewNode::Element { ns, prefix: "", local: name });
                    let root = p.new_node(doc, NewNode::Fragment);
                    let mut parser = cyber_pagina::html::fragment(&p, data, el, root);
                    if !scripts {
                        parser = parser.without_scripts();
                    }
                    while let ParserStop::Script(_) = parser.run(&mut p) {}
                    children(&mut p, root, 0, &mut out);
                } else {
                    let doc = p.new_document(true);
                    let mut parser = cyber_pagina::html::Parser::new(data, doc, None);
                    if !scripts {
                        parser = parser.without_scripts();
                    }
                    while let ParserStop::Script(_) = parser.run(&mut p) {}
                    children(&mut p, doc, 0, &mut out);
                }
                let out = out.trim_end_matches('\n');
                // (Letter by letter: a wrong tree inside a long text is seen too.)
                if out == want {
                    ok += 1;
                } else if loud {
                    println!("---- {} (scripts: {scripts})\n{data}\n-- wanted\n{want}\n-- got\n{out}", f.file_name().unwrap_or_default().to_string_lossy());
                }
            }
        }
        if ok != n {
            println!("{:<45} {ok} / {n}", f.file_name().unwrap_or_default().to_string_lossy());
        }
        good += ok;
        all += n;
    }
    println!("html5lib: {good} / {all}");
}
