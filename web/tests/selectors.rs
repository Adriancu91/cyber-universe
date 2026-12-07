//! Selector matching on small documents, written by us after the examples of Selectors Level 3 / 4.

use cyber_web::css::selectors::{self, Context, parse_list_str, select_all};
use cyber_web::dom::{Document, NodeId};
use cyber_web::html::{Options, parse};

const PAGE: &str = r#"<!DOCTYPE html><html lang="ro-RO"><head><title>t</title></head><body>
<div id="main" class="box Big">
  <h1 class="title">Titlu</h1>
  <p id="p1" class="intro">Unu <a href="/x" hreflang="EN-us">legatura</a> <a name="ancora">ancora</a></p>
  <p id="p2">Doi</p>
  <p id="p3" lang="en"><span>Trei</span></p>
  <ul><li id="l1">1</li><li id="l2">2</li><li id="l3" class="sel">3</li><li id="l4">4</li><li id="l5" class="sel">5</li></ul>
  <form><fieldset disabled><legend><input id="i1"></legend><input id="i2" type="checkbox" checked></fieldset>
  <input id="i3" type="TEXT" placeholder="scrie" required><textarea id="t1" readonly></textarea></form>
  <section id="gol"></section><section id="gol2"><!-- c --></section>
  <svg><foreignObject id="fo"></foreignObject></svg>
</div></body></html>"#;

fn doc() -> Document {
    parse(PAGE, Options::default())
}

/// The ids (or tag names when there is no id) of the elements a selector matches, in document order.
fn q(d: &Document, sel: &str) -> String {
    let Some(list) = parse_list_str(sel) else { return "INVALID".into() };
    select_all(d, Document::ROOT, &list)
        .into_iter()
        .map(|n: NodeId| {
            let e = d.element(n).unwrap();
            e.attr("id").map(String::from).unwrap_or_else(|| e.name.clone())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn simple_and_combinators() {
    let d = doc();
    assert_eq!(q(&d, "p"), "p1 p2 p3");
    assert_eq!(q(&d, "P.intro"), "p1");
    assert_eq!(q(&d, "#main > h1"), "h1");
    assert_eq!(q(&d, "div p span"), "span");
    assert_eq!(q(&d, "#p1 + p"), "p2");
    assert_eq!(q(&d, "h1 ~ p"), "p1 p2 p3");
    assert_eq!(q(&d, ".box.big"), "", "class names are case-sensitive");
    assert_eq!(q(&d, ".box.Big"), "main");
    assert_eq!(q(&d, "li.sel, h1"), "h1 l3 l5");
    assert_eq!(q(&d, "*|li#l1"), "l1");
    assert_eq!(q(&d, "foreignobject"), "fo");
    assert_eq!(q(&d, "body > * > ul > li:first-child"), "l1");
}

#[test]
fn attributes() {
    let d = doc();
    assert_eq!(q(&d, "[href]"), "a");
    assert_eq!(q(&d, "a[name=ancora]"), "a");
    assert_eq!(q(&d, "[class~=Big]"), "main");
    assert_eq!(q(&d, "[hreflang|=en]"), "a", "hreflang compares case-insensitively in HTML");
    assert_eq!(q(&d, "[id^=l][id$='3']"), "l3");
    assert_eq!(q(&d, "[id*=ol]"), "gol gol2");
    assert_eq!(q(&d, "[id^='']"), "");
    assert_eq!(q(&d, "[class=BOX i]"), "");
    assert_eq!(q(&d, "[class='box big' i]"), "main");
    assert_eq!(q(&d, "input[type=text]"), "i3");
}

#[test]
fn structural() {
    let d = doc();
    assert_eq!(q(&d, "li:nth-child(2n+1)"), "l1 l3 l5");
    assert_eq!(q(&d, "li:nth-child(even)"), "l2 l4");
    assert_eq!(q(&d, "li:nth-last-child(-n+2)"), "l4 l5");
    assert_eq!(q(&d, "li:nth-child(2 of .sel)"), "l5");
    assert_eq!(q(&d, "p:nth-of-type(2)"), "p2");
    assert_eq!(q(&d, "p:last-of-type"), "p3");
    assert_eq!(q(&d, "span:only-child"), "span");
    assert_eq!(q(&d, "section:empty"), "gol gol2");
    assert_eq!(q(&d, ":root"), "html");
    assert_eq!(q(&d, "h1:first-child"), "h1");
    assert_eq!(q(&d, "li:last-child"), "l5");
}

#[test]
fn logical_and_states() {
    let d = doc();
    assert_eq!(q(&d, "li:not(.sel)"), "l1 l2 l4");
    assert_eq!(q(&d, "li:not(.sel, #l1)"), "l2 l4");
    assert_eq!(q(&d, ":is(h1, #p2)"), "h1 p2");
    assert_eq!(q(&d, ":where(ul) > :is(.sel, :unknown)"), "l3 l5", "forgiving list drops the invalid part");
    assert_eq!(q(&d, "li:unknown"), "INVALID");
    assert_eq!(q(&d, "li:not(:unknown)"), "INVALID");
    assert_eq!(q(&d, "a:link"), "a");
    assert_eq!(q(&d, "a:visited"), "");
    assert_eq!(q(&d, "input:disabled"), "i2", "the input in the first legend stays enabled");
    assert_eq!(q(&d, "input:enabled"), "i1 i3");
    assert_eq!(q(&d, ":checked"), "i2");
    assert_eq!(q(&d, ":required"), "i3");
    assert_eq!(q(&d, ":placeholder-shown"), "i3");
    assert_eq!(q(&d, "textarea:read-only"), "t1");
    assert_eq!(q(&d, "p:lang(en)"), "p3");
    assert_eq!(q(&d, "p:lang(ro)"), "p1 p2");
    let list = parse_list_str("li:hover").unwrap();
    let l2 = select_all(&d, Document::ROOT, &parse_list_str("#l2").unwrap())[0];
    let cx = Context { hover: Some(l2), ..Context::default() };
    assert!(selectors::matches(&d, l2, &list[0], &cx));
}

#[test]
fn invalid_and_pseudo_elements() {
    let d = doc();
    for bad in ["", "p,", ",p", "p >", "> p", "p..x", "#0x", "a[", "[x=]", "[x=y z]", "p::bogus", "p::before span", "ns|p", ":nth-child(x)"] {
        assert_eq!(q(&d, bad), "INVALID", "{:?}", bad);
    }
    let l = parse_list_str("p::before, p:after, li::marker").unwrap();
    assert!(l.iter().all(|s| s.pseudo_element.is_some()));
    assert_eq!(q(&d, "p::before"), "", "pseudo-elements do not match elements");
}

#[test]
fn specificity() {
    let sp = |s: &str| parse_list_str(s).unwrap()[0].specificity;
    let abc = |a: u32, b: u32, c: u32| a << 20 | b << 10 | c;
    assert_eq!(sp("*"), 0);
    assert_eq!(sp("LI"), abc(0, 0, 1));
    assert_eq!(sp("UL OL+LI"), abc(0, 0, 3));
    assert_eq!(sp("H1 + *[REL=up]"), abc(0, 1, 1));
    assert_eq!(sp("UL OL LI.red"), abc(0, 1, 3));
    assert_eq!(sp("LI.red.level"), abc(0, 2, 1));
    assert_eq!(sp("#x34y"), abc(1, 0, 0));
    assert_eq!(sp("#s12:not(FOO)"), abc(1, 0, 1));
    assert_eq!(sp(":is(em, #foo)"), abc(1, 0, 0));
    assert_eq!(sp(":where(em, #foo)"), 0);
    assert_eq!(sp("li:nth-child(2n of .a, #b)"), abc(1, 1, 1));
    assert_eq!(sp("p::before"), abc(0, 0, 2));
}
