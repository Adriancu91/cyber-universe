//! A small page tree of our own: enough to test the bridge without the real page engine (`web/`).

use crate::cookies;
use crate::html;
use crate::asezare::{self, Layout};
use crate::stil::Styles;
use crate::tree::*;
use crate::url::Url;
use crate::xml;
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct Attr {
    pub ns: Rc<str>,
    pub prefix: Rc<str>,
    pub local: Rc<str>,
    pub value: String,
}

#[derive(Clone, Debug)]
struct Item {
    kind: NodeKind,
    doc: Node,
    parent: Option<Node>,
    first: Option<Node>,
    last: Option<Node>,
    prev: Option<Node>,
    next: Option<Node>,
    ns: Rc<str>,
    prefix: Rc<str>,
    local: Rc<str>,
    /// Text, or the public id of a doctype.
    data: String,
    system_id: String,
    attrs: Vec<Attr>,
    content: Option<Node>,
    shadow: Option<Node>,
    marks: String,
    checked: Option<bool>,
    html: bool,
    quirks: bool,
}

/// What a page wants from a WebSocket.
pub enum Wire {
    Open { id: u32, url: String, protocols: String, origin: String, from: cookies::From },
    Send { id: u32, data: Vec<u8>, binary: bool },
    Close { id: u32, code: u16, reason: String },
}

/// The outside world of the test page.
/// Fonts of the test runner: what `Pagina::add_font`, `drop_font` and `text_shape` are asked.
pub struct Letters {
    pub add: fn(u32, &str, &[u8]) -> bool,
    pub drop: fn(u32),
    pub shape: fn(&str, &str, f64, f64) -> Option<crate::tree::TextShape>,
}

#[derive(Default)]
pub struct World {
    pub url: String,
    pub now_ms: Option<fn() -> f64>,
    pub load: Option<fn(&str) -> Option<Resource>>,
    /// `Some` = scripts and frames are not loaded at once: what was asked waits here (the test answers with `Page::loaded`).
    pub loads: Option<Vec<(u32, String)>>,
    pub lines: Vec<String>,
    /// The voices that there are, and what was asked to be read (number, text; 0 = "cancel", "pause" …).
    pub voices: Vec<crate::Voice>,
    pub said: Vec<(u32, String)>,
    /// Is there something around the page where Tab can go?
    pub edge: bool,
    /// The element that has the whole screen; is the mouse caught?
    pub full: Option<Node>,
    pub caught: bool,
    /// What the user has said about the permissions asked for (the others: to be asked).
    pub permissions: alloc::collections::BTreeMap<String, u8>,
    /// What the user answers, in order (no more answers = "Cancel"), and what he was asked.
    pub answers: alloc::collections::VecDeque<String>,
    pub asked: Vec<String>,
    pub touch: bool,
    /// The access keys (`Pagina::passkeys`): are there any, those kept (id, text), what the user answers.
    pub passkeys: bool,
    /// `Pagina::accounts`, and the windows that were shown, as text.
    pub accounts: bool,
    pub account_windows: Vec<String>,
    /// `Pagina::third_party_cookies` says no.
    pub apart: bool,
    pub keys: Vec<(String, String)>,
    pub chosen: Option<Chosen>,
    /// `Pagina::pixel_ratio`; 0 = 1.
    pub ratio: f64,
    /// Sites may have service workers.
    pub services: bool,
    /// Asked for by `Clear-Site-Data`: address, cookies, for which pages the answers remembered.
    pub cleared: Vec<(String, bool, Option<String>)>,
    /// Where the user is (`navigator.geolocation`).
    pub place: Whereabouts,
    /// Exchanges that wait for their answer (the test gives it with `Page::response`).
    pub requests: Vec<Request>,
    /// The requests whose answer is not wanted any more.
    pub cancelled: Vec<u32>,
    pub cookies: cookies::Jar,
    /// A jar that is not only the page's, in place of `cookies`.
    pub jar: Option<fn(&mut dyn FnMut(&mut cookies::Jar))>,
    /// Where the page wanted to go, and the changes of its history.
    pub navigations: Vec<Navigation>,
    pub history: Vec<HistoryChange>,
    /// `Some` = scripts may open tabs: (number, the document shown).
    pub tabs: Option<Vec<(u32, Node)>>,
    /// What was asked of the sockets: (id, "open …" / "text …" / "close …").
    pub sockets: Vec<(u32, String)>,
    /// `Some` = the same for a test that has a real network.
    pub wires: Option<Vec<Wire>>,
    /// What sites keep with `indexedDB`: (origin, name) → bytes.
    pub databases: alloc::collections::BTreeMap<(String, String), Vec<u8>>,
    /// What the fields of the page were told to show.
    pub fields: Vec<(Node, Option<String>)>,
    /// The styles that animations have given to elements.
    pub animated: Vec<(Node, String)>,
    /// `set_animated_attribute`: the element, the attribute, its value now.
    pub moved: Vec<(Node, String, Option<String>)>,
    /// The headers with which the page came.
    pub headers: Vec<(String, String)>,
    /// The encoding in which it came ("" = UTF-8).
    pub encoding: String,
    /// When the way to the page began.
    pub began: Option<f64>,
    /// Everything comes through `requests` (`Pagina::requests_all`).
    pub all: bool,
    /// The page engine here knows no film or sound file (`can_play` 0, `open_media` `None`), as one without decoders: what
    /// plays then is only what the bridge plays by itself.
    pub no_films: bool,
    /// Answers a synchronous request.
    pub exchange: Option<fn(&Request) -> Option<Response>>,
    /// Decodes pictures (type, bytes) → width, height, pixels; what the images show is then kept.
    pub decode: Option<fn(&str, &[u8]) -> Option<(u32, u32, Vec<u8>)>>,
    /// `Some` = the person has a disk (File System Access): path → the bytes of a file, or `None` for a folder. The system's
    /// windows here choose by themselves: a folder = `Calculator`; open = the files right in it; save = `Calculator/<name>`.
    pub disk: Option<alloc::collections::BTreeMap<String, Option<Vec<u8>>>>,
    /// `Some` = pages may list the fonts of the computer (Local Font Access): the files of those fonts, each read with
    /// [`crate::fonturi::names`].
    pub local_fonts: Option<Vec<Vec<u8>>>,
    /// The person can take a colour from the screen (EyeDropper). The eyedroppers opened (`true`) and closed by the page
    /// (`false`) are written down here, in order; the answer is given with `Page::colour_picked`.
    pub eyedropper: bool,
    /// What was given to be heard for our own films (`play_sound`, numbers from 2^31), each one's samples one after another; and
    /// how many times each was stopped.
    pub played: alloc::collections::BTreeMap<u32, (f64, Vec<Vec<f32>>, u32)>,
    pub droppers: Vec<(u32, bool)>,
    pub shown: alloc::collections::BTreeMap<Node, Vec<u8>>,
    /// Letters for `<canvas>`: what `Pagina::text_shape` is asked.
    pub letters: Option<Letters>,
    /// `getComputedStyle` answers, for simple sheets (`stil.rs`).
    pub styled: bool,
    /// The boxes have places (`asezare.rs`).
    pub laid: bool,
    /// The size of a window in which everything scrolls without limits (our own tests; there is no layout here).
    pub window: Option<(f64, f64)>,
    /// Another size of the window than the usual one.
    pub view: Option<(f64, f64)>,
    /// Where each box is scrolled to, as scripts see it (`scrollLeft`, `scrollTop`: negative on an axis that starts at the
    /// end, see `flips`).
    pub scroll: Vec<(Option<Node>, (f64, f64))>,
    /// The boxes whose scrolling starts from the right (x) or from the bottom (y): `direction: rtl`, `vertical-rl` …
    /// (CSSOM View, "scrolling area" origin). Known when they were scrolled.
    pub flips: BTreeMap<Node, (bool, bool)>,
}

impl World {
    fn with_jar(&mut self, f: &mut dyn FnMut(&mut cookies::Jar)) {
        match self.jar {
            Some(jar) => jar(f),
            None => f(&mut self.cookies),
        }
    }
}

pub struct Arbore {
    /// (Shared with the pictures of it that `css_motion` keeps.)
    items: Vec<Rc<Item>>,
    /// Places of forgotten nodes.
    free: Vec<Node>,
    /// The names of the custom elements defined in each document, for its parser.
    customs: BTreeMap<Node, alloc::collections::BTreeSet<String>>,
    empty: Rc<str>,
    html_ns: Rc<str>,
    /// Documents being read.
    parsers: Vec<(Node, html::Parser)>,
    /// An XML page is read at once; its scripts wait here, in document order.
    xml: Vec<(Node, String)>,
    scripts: Vec<(Node, Node)>,
    /// What the page's parser has inserted (`Some` while it works).
    log: Option<Vec<Node>>,
    parsed: Vec<Node>,
    fields: Vec<(Node, Node)>,
    /// Scripts whose tag had an attribute twice.
    doubled: Vec<Node>,
    /// An XML page is read at once: the nodes that come after the script it has stopped at.
    later: Vec<Node>,
    /// Line of the script that a parser has stopped at, and its column.
    line: u32,
    column: u32,
    random: u64,
    styles: Styles,
    /// The root of each shadow tree → its element (also while `styles` is at work).
    homes: BTreeMap<Node, Node>,
    /// Counts the changes; the layouts made, with the count they are good for.
    version: u64,
    layouts: BTreeMap<Node, (u64, Rc<Layout>, bool)>,
    /// The page as it was when `css_motion` was asked about a document: now, and the time before.
    moments: BTreeMap<Node, (u64, Box<Arbore>, Option<Box<Arbore>>)>,
    /// What the frames show; the sizes of the pictures.
    frames: Vec<(Node, Node)>,
    sizes: BTreeMap<Node, (f64, f64)>,
    /// `Pagina::image_density`
    densities: BTreeMap<Node, f64>,
    pub world: World,
}

impl Default for Arbore {
    fn default() -> Self {
        Arbore::new(true)
    }
}

impl Arbore {
    /// Nodes in use.
    pub fn count(&self) -> usize {
        self.items.len() - self.free.len()
    }

    /// A page with an empty document (node 0).
    pub fn new(html: bool) -> Self {
        let mut a = Arbore { items: Vec::new(), free: Vec::new(), customs: BTreeMap::new(), empty: "".into(), html_ns: HTML_NS.into(), parsers: Vec::new(), xml: Vec::new(), scripts: Vec::new(), log: None, parsed: Vec::new(), fields: Vec::new(), doubled: Vec::new(), later: Vec::new(), line: 1, column: 1, random: 0x9E37_79B9_7F4A_7C15, styles: Styles::default(), homes: BTreeMap::new(), version: 0, layouts: BTreeMap::new(), moments: BTreeMap::new(), frames: Vec::new(), sizes: BTreeMap::new(), densities: BTreeMap::new(), world: World::default() };
        a.new_document(html);
        a
    }

    /// Starts reading `text` as the HTML source of the page; `parser_resume` does the work.
    pub fn open(&mut self, text: &str) {
        self.parsers.push((0, html::Parser::new(text.strip_prefix('\u{feff}').unwrap_or(text), 0, None)));
    }

    /// How many changes there have been: after one, the page has to be drawn again.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The same with only the beginning of the source; the rest: `parser_feed(0, …)`, then `Page::more`.
    pub fn open_beginning(&mut self, text: &str) {
        self.open_part(0, text.strip_prefix('\u{feff}').unwrap_or(text));
    }

    /// Starts reading `text` as an XML page (XHTML, SVG).
    pub fn open_xml(&mut self, text: &str) {
        self.xml.push((0, text.to_string()));
    }

    fn intern(&self, s: &str) -> Rc<str> {
        if s.is_empty() {
            self.empty.clone()
        } else if s == HTML_NS {
            self.html_ns.clone()
        } else {
            s.into()
        }
    }

    fn at(&self, n: Node) -> Option<&Item> {
        self.items.get(n as usize).map(|i| &**i)
    }

    fn at_mut(&mut self, n: Node) -> Option<&mut Item> {
        self.version += 1;
        self.items.get_mut(n as usize).map(Rc::make_mut)
    }

    fn parent_element(&self, doc: Node) -> Option<Node> {
        let mut c = self.first_child(doc);
        while let Some(x) = c.filter(|x| self.kind(*x) != Some(NodeKind::Element)) {
            c = self.next_sibling(x);
        }
        c
    }

    // ---- what `asezare.rs` asks

    /// Is there an `::after` that goes below the floats?
    pub(crate) fn clears_after(&mut self, el: Node) -> bool {
        let mut s = core::mem::take(&mut self.styles);
        let ask = |s: &mut Styles, k: &str| s.pseudo(self, el, "::after", k);
        let found = ask(&mut s, "clear").is_some_and(|v| v != "none") && ask(&mut s, "content").is_some_and(|v| v != "none" && v != "normal");
        self.styles = s;
        found
    }
    /// The width and height asked for an `::before` / `::after` box that is a block in the flow (with content), as written;
    /// `None` = there is none such. (The layout here counts them only in what a scroll container can scroll.)
    pub(crate) fn pseudo_block(&mut self, el: Node, which: &str) -> Option<(String, String)> {
        let mut s = core::mem::take(&mut self.styles);
        let mut ask = |k: &str| s.pseudo(&*self, el, which, k).unwrap_or_default();
        let content = ask("content");
        let display = ask("display");
        let position = ask("position");
        let out = (!matches!(content.as_str(), "" | "none" | "normal")
            && matches!(display.as_str(), "block" | "flex" | "grid" | "list-item" | "table" | "flow-root")
            && !matches!(position.as_str(), "absolute" | "fixed"))
        .then(|| (ask("width"), ask("height")));
        self.styles = s;
        out
    }
    pub(crate) fn all_props(&mut self, el: Node) -> BTreeMap<String, String> {
        let mut s = core::mem::take(&mut self.styles);
        s.keep(self, el, self.version);
        let mut p = s.props(self, el);
        // (Container units, for the boxes: CSS Conditional 5, 7.6.)
        if p.values().any(|v| crate::stil::has_cq(v)) {
            s.want_containers();
            for v in p.values_mut().filter(|v| crate::stil::has_cq(v)) {
                if let Some(t) = s.in_px(self, el, v, true) {
                    *v = t;
                }
            }
        }
        // (The letters of the root and the heights of lines, which the layout does not know.)
        for (k, v) in p.iter_mut() {
            if !matches!(k.as_str(), "font-size" | "line-height" | "font") && !k.starts_with("--") && crate::stil::has_line_units(v) {
                if let Some(t) = s.in_px(self, el, v, true) {
                    *v = t;
                }
            }
        }
        s.fresh = false;
        self.styles = s;
        // (Counted in the tree, for the box: CSS Values 5.)
        for v in p.values_mut() {
            if let Some(t) = crate::stil::tree_counted(&*self, el, v) {
                *v = t;
            }
        }
        p
    }
    pub(crate) fn display_of(&self, el: Node, said: Option<&str>) -> String {
        let name = self.local_name(el);
        let marked = |w: &str| self.marks(el).split(' ').any(|x| x == w);
        if self.namespace(el) == HTML_NS {
            let shut = match name {
                "dialog" => self.attr_text(el, "open").is_none(),
                "input" => self.attr_text(el, "type").is_some_and(|t| t.eq_ignore_ascii_case("hidden")),
                _ => false,
            };
            if said.is_none() && (shut || (self.attr_text(el, "popover").is_some() && !marked("popover-open") && name != "dialog")) {
                return "none".into();
            }
            if said.is_none() && name == "slot" {
                return "contents".into();
            }
        }
        match said {
            Some("initial" | "unset") => "inline".into(),
            Some(v) if v != "revert" => v.to_string(),
            _ => crate::stil::initial(self, el, "display").unwrap_or_default(),
        }
    }
    pub(crate) fn attr_text(&self, el: Node, name: &str) -> Option<String> {
        attr(self, el, name).map(String::from)
    }
    pub(crate) fn picture_size(&self, el: Node) -> Option<(f64, f64)> {
        self.sizes.get(&el).copied()
    }
    /// The children as they are shown: the shadow tree in place of them, what stands in a slot.
    /// A list drawn by the page itself, open now.
    pub(crate) fn is_open(&self, el: Node) -> bool {
        self.marks(el).split(' ').any(|x| x == "open")
    }
    pub(crate) fn shown_children(&self, el: Node) -> Vec<Node> {
        let list = |n: Node| {
            let (mut out, mut c) = (Vec::new(), self.first_child(n));
            while let Some(x) = c {
                out.push(x);
                c = self.next_sibling(x);
            }
            out
        };
        if let Some(s) = self.at(el).and_then(|i| i.shadow) {
            return list(s);
        }
        if self.local_name(el) == "slot" {
            let mut root = el;
            while let Some(u) = self.parent(root) {
                root = u;
            }
            if let Some(host) = self.items.iter().position(|i| i.shadow == Some(root)) {
                let name = self.attr_text(el, "name").unwrap_or_default();
                let given: Vec<Node> = list(host as Node).into_iter().filter(|c| matches!(self.kind(*c), Some(NodeKind::Element | NodeKind::Text)) && self.attr_text(*c, "slot").unwrap_or_default() == name).collect();
                if !given.is_empty() {
                    return given;
                }
            }
        }
        list(el)
    }
    /// The nodes and the sheets as they are now.
    fn picture(&self) -> Box<Arbore> {
        let mut a = Arbore::new(true);
        (a.items, a.styles) = (self.items.clone(), self.styles.clone());
        (a.world.view, a.world.window) = (self.world.view, self.world.window);
        a.world.styled = true;
        a.styles.anew();
        a.styles.still = true;
        a.styles.animated.clear();
        Box::new(a)
    }
    /// The elements of a document that are shown, with those in shadow trees; (the last ones: with `display: none`, but
    /// nothing around them has it).
    fn shown(&mut self, doc: Node) -> Vec<Node> {
        let mut styles = core::mem::take(&mut self.styles);
        let (mut out, mut wait) = (Vec::new(), alloc::vec![doc]);
        while let Some(x) = wait.pop() {
            if self.kind(x) == Some(NodeKind::Element) {
                out.push(x);
                if styles.computed(self, x, "display").as_deref() == Some("none") {
                    continue;
                }
            }
            let mut kids = Vec::new();
            for from in self.shadow_of(x).into_iter().chain([x]) {
                let mut c = self.first_child(from);
                while let Some(k) = c {
                    if self.kind(k) == Some(NodeKind::Element) {
                        kids.push(k);
                    }
                    c = self.next_sibling(k);
                }
            }
            wait.extend(kids.into_iter().rev());
        }
        self.styles = styles;
        out
    }
    /// Does any sheet or attribute of the document speak of transitions or animations?
    fn stirs(&mut self, doc: Node) -> bool {
        if !self.styles.transitions.is_empty() {
            return true;
        }
        let moves = |t: &str| t.contains("transition") || t.contains("animation");
        if self.items.iter().any(|i| i.kind == NodeKind::Element && i.attrs.iter().any(|a| &*a.local == "style" && moves(&a.value))) {
            return true;
        }
        let mut roots = alloc::vec![doc];
        roots.extend(self.items.iter().filter_map(|i| i.shadow));
        let mut styles = core::mem::take(&mut self.styles);
        let found = roots.into_iter().any(|r| styles.any(self, r, &moves));
        self.styles = styles;
        found
    }
    fn shadow_of(&self, n: Node) -> Option<Node> {
        self.at(n)?.shadow
    }
    /// `Styles::may_move`, in a picture of the page.
    fn may_move(&mut self, el: Node) -> bool {
        let mut s = core::mem::take(&mut self.styles);
        let v = s.may_move(self, el);
        self.styles = s;
        v
    }
    fn motion_value(&mut self, el: Node, pseudo: &str, property: &str, starting: bool) -> Option<String> {
        self.size_up(el);
        let mut s = core::mem::take(&mut self.styles);
        // (The sheets are read once for each change, not for each question.)
        if !s.still {
            s.keep(self, el, self.version);
        }
        s.starting = Some(el).filter(|_| starting);
        let animated = core::mem::take(&mut s.animated);
        let v = if pseudo.is_empty() { s.computed(self, el, property) } else { s.pseudo(self, el, pseudo, property) };
        s.starting = None;
        s.animated = animated;
        s.fresh = false;
        self.styles = s;
        v
    }
    /// The layout of a document, made again when something has changed.
    fn layout(&mut self, doc: Node) -> Option<Rc<Layout>> {
        let view = self.view_of(doc)?;
        let queried = self.styles.contains_queries();
        // (One made before container queries were met has no sizes of containers.)
        if let Some((v, l, q)) = self.layouts.get(&doc) {
            if *v == self.version && l.view == view && (*q || !queried) {
                return Some(l.clone());
            }
        }
        self.styles.views.insert(doc, view);
        let was = self.version;
        let mut l = Rc::new(asezare::lay_out(self, doc, view));
        // (Container queries ask for the sizes of boxes, and their answers can change them: laid out again, a few times at most.)
        if self.styles.contains_queries() {
            for _ in 0..3 {
                let scrolled = self.styles.scrollers.clone();
                let sizes = self.container_sizes(&l);
                let old: BTreeMap<Node, (f64, f64)> = self.styles.boxes.iter().filter(|b| self.owner_document(*b.0) == doc || (doc == 0 && *b.0 == 0)).map(|(k, v)| (*k, *v)).collect();
                if sizes == old && scrolled == self.styles.scrollers {
                    break;
                }
                let mut boxes = core::mem::take(&mut self.styles.boxes);
                boxes.retain(|k, _| !old.contains_key(k));
                boxes.extend(sizes);
                self.styles.boxes = boxes;
                self.styles.anew();
                l = Rc::new(asezare::lay_out(self, doc, view));
            }
        }
        self.version = was;
        self.layouts.insert(doc, (was, l.clone(), self.styles.contains_queries()));
        // Nothing stays scrolled past its end.
        let mut kept = core::mem::take(&mut self.world.scroll);
        for (el, at) in kept.iter_mut().filter(|s| s.0.map_or(doc == 0, |e| self.owner_document(e) == doc)) {
            let (most, seen) = match el.filter(|e| *e != doc) {
                None => (l.extent, l.view),
                Some(e) => l.places.get(&e).filter(|p| p.scrolls).map_or(((0.0, 0.0), (0.0, 0.0)), |p| (p.extent, (p.inner().w, p.inner().h))),
            };
            let f = el.and_then(|e| self.world.flips.get(&e)).copied().unwrap_or_default();
            *at = (within(at.0, most.0 - seen.0, f.0), within(at.1, most.1 - seen.1, f.1));
        }
        kept.retain(|s| s.1 != (0.0, 0.0));
        self.world.scroll = kept;
        Some(l)
    }
    /// Does the scrolling of a box start from its right side (x) or from its bottom (y)? So it does when its inline axis
    /// or its block axis runs that way (CSSOM View 4.1, the origin of the scrolling area). Kept for `moved`.
    fn flips(&mut self, e: Node) -> (bool, bool) {
        let mut s = core::mem::take(&mut self.styles);
        let mode = s.computed(self, e, "writing-mode").unwrap_or_default();
        let rtl = s.computed(self, e, "direction").is_some_and(|d| d == "rtl");
        self.styles = s;
        let f = flip_of(&mode, rtl);
        if f == (false, false) {
            self.world.flips.remove(&e);
        } else {
            self.world.flips.insert(e, f);
        }
        f
    }
    /// The content boxes of the elements that are size containers (CSS Conditional 5, 7.2).
    fn container_sizes(&mut self, l: &Layout) -> BTreeMap<Node, (f64, f64)> {
        let (mut out, mut scrollers) = (BTreeMap::new(), BTreeMap::new());
        let mut s = core::mem::take(&mut self.styles);
        for (n, p) in &l.places {
            // (Only a box that can be contained: no inline box, no SVG element inside an `<svg>`.)
            if p.inline || (self.namespace(*n) != HTML_NS && self.local_name(*n) != "svg") {
                continue;
            }
            s.keep(self, *n, self.version);
            let kind = s.computed(self, *n, "container-type").unwrap_or_default();
            // (Size containment has no effect on the boxes of tables and their parts, nor on ruby: CSS Containment 2, 3.1.)
            let shown = s.computed(self, *n, "display").unwrap_or_default();
            let eligible = !(shown.contains("table") || shown.starts_with("ruby"));
            if kind.contains("size") && eligible {
                let i = p.inner();
                out.insert(*n, ((i.w - p.padding[1] - p.padding[3]).max(0.0), (i.h - p.padding[0] - p.padding[2]).max(0.0)));
            }
            // (How far a scroll-state container can still scroll, to each side: CSS Conditional 5, 7.5.)
            if kind.contains("scroll-state") {
                let doc = self.owner_document(*n);
                if self.parent_element(doc) == Some(*n) {
                    // (The root: what the window, or the frame, can still scroll; its `overflow` is the window's.)
                    let (x, y) = self.scroll(if doc == 0 { None } else { Some(doc) });
                    let (most, view) = (l.extent, l.view);
                    let mut left = [y, (most.0 - view.0 - x).max(0.0), (most.1 - view.1 - y).max(0.0), x];
                    let shut = |s: &mut crate::stil::Styles, k: &str| s.computed(self, *n, k).is_some_and(|v| v == "hidden" || v == "clip");
                    if shut(&mut s, "overflow-x") {
                        (left[1], left[3]) = (0.0, 0.0);
                    }
                    if shut(&mut s, "overflow-y") {
                        (left[0], left[2]) = (0.0, 0.0);
                    }
                    scrollers.insert(*n, left);
                } else if p.scrolls {
                    let i = p.inner();
                    let (x, y) = self.scroll(Some(*n));
                    let mode = s.computed(self, *n, "writing-mode").unwrap_or_default();
                    let f = flip_of(&mode, s.computed(self, *n, "direction").is_some_and(|d| d == "rtl"));
                    if f == (false, false) {
                        self.world.flips.remove(n);
                    } else {
                        self.world.flips.insert(*n, f);
                    }
                    let (x, y) = (if f.0 { x + (p.extent.0 - i.w).max(0.0) } else { x }, if f.1 { y + (p.extent.1 - i.h).max(0.0) } else { y });
                    let mut left = [y, (p.extent.0 - i.w - x).max(0.0), (p.extent.1 - i.h - y).max(0.0), x];
                    // (`hidden` scrolls only for scripts: the user cannot.)
                    let shut = |s: &mut crate::stil::Styles, k: &str| s.computed(self, *n, k).is_some_and(|v| v == "hidden" || v == "clip");
                    if shut(&mut s, "overflow-x") {
                        (left[1], left[3]) = (0.0, 0.0);
                    }
                    if shut(&mut s, "overflow-y") {
                        (left[0], left[2]) = (0.0, 0.0);
                    }
                    scrollers.insert(*n, left);
                } else {
                    scrollers.insert(*n, [0.0; 4]);
                }
            }
        }
        s.scrollers.retain(|k, _| !l.places.contains_key(k));
        s.scrollers.extend(scrollers);
        s.fresh = false;
        self.styles = s;
        out
    }
    /// The size of the window, or of the frame, in which a document is shown.
    fn view_of(&mut self, doc: Node) -> Option<(f64, f64)> {
        if doc == 0 {
            return Some(self.viewport());
        }
        let Some(frame) = self.frames.iter().find(|f| f.1 == doc).map(|f| f.0) else {
            return self.world.tabs.as_ref().is_some_and(|t| t.iter().any(|t| t.1 == doc)).then(|| self.viewport());
        };
        let l = self.layout(self.owner_document(frame))?;
        let p = l.places.get(&frame)?;
        let i = p.inner();
        Some(((i.w - p.padding[1] - p.padding[3]).max(0.0), (i.h - p.padding[0] - p.padding[2]).max(0.0)))
    }
    /// The media queries of a frame ask about the frame: its size has to be known before its styles.
    fn size_up(&mut self, el: Node) {
        let doc = self.owner_document(el);
        // (Container queries need the sizes of the boxes around; `computed_style` asks again if the sheets had them only now.)
        if self.world.laid && self.styles.contains_queries() {
            let _ = self.layout(doc);
        }
        if doc != 0 && self.world.laid {
            if let Some(v) = self.view_of(doc) {
                self.styles.views.insert(doc, v);
            }
        }
    }
    /// How far what is scrolled around a box has moved it.
    fn moved(&self, l: &Layout, doc: Node, p: &asezare::Place) -> (f64, f64) {
        let mut by = if p.fixed { (0.0, 0.0) } else { self.scroll(if doc == 0 { None } else { Some(doc) }) };
        let mut up = p.up;
        while let Some(u) = up {
            let mut s = self.scroll(Some(u));
            // (An axis that starts at the end: 0 is the far side of what is laid out.)
            if let (Some(f), Some(q)) = (self.world.flips.get(&u), l.places.get(&u)) {
                let i = q.inner();
                if f.0 {
                    s.0 += (q.extent.0 - i.w).max(0.0);
                }
                if f.1 {
                    s.1 += (q.extent.1 - i.h).max(0.0);
                }
            }
            by = (by.0 + s.0, by.1 + s.1);
            up = l.places.get(&u).and_then(|q| q.up).filter(|z| *z != u);
        }
        by
    }
    /// Sizes as they came out ("used values").
    /// The width and height of the border box, before it is transformed.
    fn box_size(&mut self, el: Node) -> Option<(f64, f64)> {
        let doc = self.owner_document(el);
        let l = self.layout(doc)?;
        let p = l.places.get(&el)?;
        let r = p.around();
        Some(p.unbent.unwrap_or((r.w, r.h)))
    }
    fn used(&mut self, el: Node, property: &str) -> Option<String> {
        if !matches!(property, "width" | "height" | "margin-top" | "margin-right" | "margin-bottom" | "margin-left") && !matches!(property, "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" | "padding-top" | "padding-right" | "padding-bottom" | "padding-left" | "overflow-x" | "overflow-y" | "overflow") {
            return None;
        }
        // (`auto` margins: what they came to.)
        if property.starts_with("margin-") && self.all_props(el).get(property).is_none_or(|v| v != "auto" && !v.contains('%')) {
            return None;
        }
        let doc = self.owner_document(el);
        if property.starts_with("overflow") {
            let p = self.all_props(el);
            // (A keyword of the cascade is worked out by the cascade: `inherit` on the root is `visible`.)
            if p.get(property).is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "inherit" | "initial" | "unset" | "revert" | "revert-layer" | "revert-rule")) {
                return None;
            }
            return Some(p.get(property).cloned().unwrap_or_else(|| crate::stil::initial(self, el, property).unwrap_or_else(|| "visible".into())));
        }
        let l = self.layout(doc)?;
        let p = l.places.get(&el)?;
        let r = p.around();
        let px = |v: f64| format!("{}px", (v * 1000.0 + if v < 0.0 { -0.5 } else { 0.5 }) as i64 as f64 / 1000.0);
        let side = ["top", "right", "bottom", "left"].iter().position(|s| property.strip_prefix("border-").and_then(|x| x.strip_suffix("-width")) == Some(s));
        if let Some(i) = side {
            return Some(px(p.border[i]));
        }
        if let Some(i) = ["top", "right", "bottom", "left"].iter().position(|s| property.strip_prefix("padding-") == Some(s)) {
            return Some(px(p.padding[i]));
        }
        if let Some(i) = ["top", "right", "bottom", "left"].iter().position(|s| property.strip_prefix("margin-") == Some(s)) {
            return if p.inline { None } else { Some(px(p.margin[i])) };
        }
        if p.inline || !matches!(property, "width" | "height") {
            return None;
        }
        let whole = self.all_props(el).get("box-sizing").is_some_and(|v| v == "border-box");
        let edge = |a: usize, b: usize| if whole { 0.0 } else { p.border[a] + p.border[b] + p.padding[a] + p.padding[b] };
        let (w, h) = p.unbent.unwrap_or((r.w, r.h));
        Some(px(if property == "width" { w - edge(1, 3) } else { h - edge(0, 2) }))
    }

    fn push(&mut self, kind: NodeKind, doc: Node) -> (Node, &mut Item) {
        let e = self.empty.clone();
        let item = Item {
            kind,
            doc,
            parent: None,
            first: None,
            last: None,
            prev: None,
            next: None,
            ns: e.clone(),
            prefix: e.clone(),
            local: e,
            data: String::new(),
            system_id: String::new(),
            attrs: Vec::new(),
            content: None,
            shadow: None,
            marks: String::new(),
            checked: None,
            html: false,
            quirks: false,
        };
        let at = match self.free.pop() {
            Some(n) if (n as usize) < self.items.len() => n as usize,
            _ => {
                self.items.push(Rc::new(item.clone()));
                self.items.len() - 1
            }
        };
        self.items[at] = Rc::new(item);
        (at as Node, Rc::make_mut(&mut self.items[at]))
    }
}

/// The size written at the beginning of an image; nothing is drawn here.
fn image_size(b: &[u8]) -> Option<(f64, f64)> {
    let be = |i: usize| Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as f64);
    let le = |i: usize| Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]) as f64);
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some((be(16)? * 65536.0 + be(18)?, be(20)? * 65536.0 + be(22)?)),
        [b'G', b'I', b'F', b'8', ..] => Some((le(6)?, le(8)?)),
        [b'B', b'M', ..] => Some((le(18)?, le(22)?)),
        [0xff, 0xd8, ..] => {
            let mut i = 2;
            loop {
                let (mark, kind) = (*b.get(i)?, *b.get(i + 1)?);
                if mark != 0xff {
                    return None;
                }
                if matches!(kind, 0xc0..=0xcf) && !matches!(kind, 0xc4 | 0xc8 | 0xcc) {
                    return Some((be(i + 7)?, be(i + 5)?));
                }
                i += 2 + be(i + 2)? as usize;
            }
        }
        _ => {
            let t = core::str::from_utf8(b).ok()?;
            let svg = &t[t.find("<svg")?..];
            let tag = &svg[..svg.find('>')?];
            if !tag.contains("http://www.w3.org/2000/svg") {
                return None;
            }
            let part = |n: &str| tag.split_once(n).and_then(|x| x.1.split(['"', '\'']).nth(1)).and_then(|v| v.trim_end_matches("px").parse::<f64>().ok());
            let shape = tag.split_once(" viewBox=").and_then(|x| x.1.split(['"', '\'']).nth(1)).and_then(|v| {
                let n: Vec<f64> = v.split([' ', ',']).filter(|x| !x.is_empty()).filter_map(|x| x.parse().ok()).collect();
                (n.len() == 4 && n[2] > 0.0 && n[3] > 0.0).then(|| n[2] / n[3])
            });
            // What is missing comes from the shape, inside 300 × 150 ("default sizing algorithm", CSS Images 3).
            Some(match (part(" width="), part(" height="), shape) {
                (Some(w), None, Some(r)) => (w, w / r),
                (None, Some(h), Some(r)) => (h * r, h),
                (None, None, Some(r)) => (f64::min(300.0, 150.0 * r), f64::min(150.0, 300.0 / r)),
                (w, h, _) => (w.unwrap_or(300.0), h.unwrap_or(150.0)),
            })
        }
    }
}

impl Pagina for Arbore {
    fn forget(&mut self, n: Node) {
        let mut todo = alloc::vec![n];
        while let Some(x) = todo.pop() {
            let mut c = self.first_child(x);
            while let Some(y) = c {
                todo.push(y);
                c = self.next_sibling(y);
            }
            let empty = self.empty.clone();
            if let Some(i) = self.at_mut(x) {
                *i = Item { kind: NodeKind::Comment, doc: 0, parent: None, first: None, last: None, prev: None, next: None, ns: empty.clone(), prefix: empty.clone(), local: empty, data: String::new(), system_id: String::new(), attrs: Vec::new(), content: None, shadow: None, marks: String::new(), checked: None, html: false, quirks: false };
                if let Some(r) = self.styles.hosts.remove(&x) {
                    self.styles.roots.remove(&r);
                    self.homes.remove(&r);
                }
                self.free.push(x);
            }
        }
    }
    fn set_marks(&mut self, el: Node, words: &str) {
        if let Some(i) = self.at_mut(el) {
            i.marks = words.to_string();
        }
    }
    fn marks(&self, el: Node) -> &str {
        self.at(el).map_or("", |i| &i.marks)
    }
    fn set_field(&mut self, el: Node, value: Option<&str>, checked: Option<bool>, _indeterminate: bool) {
        if let Some(i) = self.at_mut(el) {
            i.checked = checked;
            self.world.fields.push((el, value.map(String::from)));
        }
    }
    fn field_text(&self, el: Node) -> Option<&str> {
        self.world.fields.iter().rev().find(|f| f.0 == el)?.1.as_deref()
    }
    fn field_checked(&self, el: Node) -> Option<bool> {
        self.at(el).and_then(|i| i.checked)
    }
    fn has_disk(&self) -> bool {
        self.world.disk.is_some()
    }
    fn pick_files(&mut self, kind: u8, multiple: bool, _accept: &str, suggested: &str, _start: &str) -> Option<Vec<String>> {
        let d = self.world.disk.as_mut()?;
        d.entry("Calculator".into()).or_insert(None);
        match kind {
            0 => {
                let l: Vec<String> = d.iter().filter(|(k, v)| v.is_some() && k.strip_prefix("Calculator/").is_some_and(|r| !r.contains('/'))).map(|(k, _)| k.clone()).collect();
                if l.is_empty() { None } else { Some(if multiple { l } else { l[..1].to_vec() }) }
            }
            1 => {
                let p = format!("Calculator/{}", if suggested.is_empty() || suggested.contains('/') { "fisier" } else { suggested });
                d.entry(p.clone()).or_insert(Some(Vec::new()));
                Some(alloc::vec![p])
            }
            _ => Some(alloc::vec!["Calculator".into()]),
        }
    }
    fn disk_kind(&mut self, path: &str) -> u8 {
        match self.world.disk.as_ref().and_then(|d| d.get(path)) {
            Some(Some(_)) => 1,
            Some(None) => 2,
            None => 0,
        }
    }
    fn disk_list(&mut self, path: &str) -> Option<Vec<(String, bool)>> {
        let d = self.world.disk.as_ref()?;
        if !matches!(d.get(path), Some(None)) {
            return None;
        }
        let pre = format!("{path}/");
        Some(d.iter().filter_map(|(k, v)| k.strip_prefix(pre.as_str()).filter(|r| !r.contains('/')).map(|r| (r.to_string(), v.is_none()))).collect())
    }
    fn disk_read(&mut self, path: &str) -> Option<(Vec<u8>, f64)> {
        let b = self.world.disk.as_ref()?.get(path)?.clone()?;
        Some((b, 1_700_000_000_000.0))
    }
    fn disk_write(&mut self, path: &str, bytes: &[u8]) -> bool {
        match self.world.disk.as_mut().and_then(|d| d.get_mut(path)) {
            Some(Some(b)) => {
                *b = bytes.to_vec();
                true
            }
            _ => false,
        }
    }
    fn disk_make(&mut self, path: &str, folder: bool) -> bool {
        let Some(d) = self.world.disk.as_mut() else { return false };
        let up = path.rsplit_once('/').map_or("", |x| x.0);
        if !matches!(d.get(up), Some(None)) || d.contains_key(path) {
            return false;
        }
        d.insert(path.into(), if folder { None } else { Some(Vec::new()) });
        true
    }
    fn disk_remove(&mut self, path: &str, recursive: bool) -> bool {
        let Some(d) = self.world.disk.as_mut() else { return false };
        let pre = format!("{path}/");
        let inside: Vec<String> = d.keys().filter(|k| k.starts_with(pre.as_str())).cloned().collect();
        if !inside.is_empty() && !recursive {
            return false;
        }
        for k in inside {
            d.remove(&k);
        }
        d.remove(path).is_some()
    }
    fn disk_rename(&mut self, from: &str, to: &str) -> bool {
        let Some(d) = self.world.disk.as_mut() else { return false };
        let pre = format!("{from}/");
        let moved: Vec<String> = d.keys().filter(|k| *k == from || k.starts_with(pre.as_str())).cloned().collect();
        if moved.is_empty() || d.contains_key(to) {
            return false;
        }
        for k in moved {
            let v = d.remove(&k).unwrap_or(None);
            d.insert(format!("{to}{}", &k[from.len()..]), v);
        }
        true
    }
    fn disk_allow(&mut self, _path: &str, _write: bool) -> bool {
        self.world.disk.is_some()
    }
    fn database(&mut self, origin: &str, prefix: &str) -> Option<Vec<(String, Vec<u8>)>> {
        Some(self.world.databases.iter().filter(|(k, _)| k.0 == origin && k.1.starts_with(prefix)).map(|(k, v)| (k.1.clone(), v.clone())).collect())
    }
    fn set_database(&mut self, origin: &str, name: &str, value: Option<&[u8]>) {
        let key = (origin.to_string(), name.to_string());
        match value {
            Some(v) => self.world.databases.insert(key, v.to_vec()),
            None => self.world.databases.remove(&key),
        };
    }
    fn clear_site(&mut self, url: &str, cookies: bool, cache: Option<&str>) {
        self.world.cleared.push((url.to_string(), cookies, cache.map(|c| c.to_string())));
    }
    fn drop_database(&mut self, origin: &str, prefix: &str) {
        self.world.databases.retain(|k, _| k.0 != origin || !k.1.starts_with(prefix));
    }
    fn viewport(&self) -> (f64, f64) {
        self.world.window.or(self.world.view).unwrap_or((1024.0, 768.0))
    }
    fn permission(&self, _origin: &str, name: &str) -> u8 {
        self.world.permissions.get(name).copied().unwrap_or(1)
    }
    fn service_workers(&self) -> bool {
        self.world.services
    }
    fn notify(&mut self, _origin: &str, _title: &str, _body: &str, _icon: &str, _tag: &str) -> bool {
        true
    }
    fn place(&mut self, _precise: bool) -> Whereabouts {
        self.world.place
    }
    fn share(&mut self, _title: &str, _text: &str, _url: &str, _files: u32) -> bool {
        true
    }
    fn third_party_cookies(&self) -> bool {
        !self.world.apart
    }
    fn accounts(&self) -> bool {
        self.world.accounts
    }
    fn ask_account(&mut self, what: AccountWindow<'_>) {
        self.world.account_windows.push(format!("{what:?}"));
    }
    fn passkeys(&self) -> bool {
        self.world.passkeys
    }
    fn kept_passkeys(&mut self) -> Vec<String> {
        self.world.keys.iter().map(|k| k.1.clone()).collect()
    }
    fn keep_passkey(&mut self, id: &str, key: Option<&str>) {
        self.world.keys.retain(|k| k.0 != id);
        if let Some(t) = key {
            self.world.keys.push((id.to_string(), t.to_string()));
        }
    }
    fn ask_passkey(&mut self, make: bool, site: &str, names: &[(&str, &str)]) -> Option<Chosen> {
        self.world.lines.push(alloc::format!("{} {site}: {}", if make { "new key" } else { "key" }, names.iter().map(|n| alloc::format!("{} ({})", n.0, n.1)).collect::<Vec<_>>().join(", ")));
        self.world.chosen
    }
    fn handles(&mut self, on: bool, _scheme: &str, _url: &str, _origin: &str) -> bool {
        on
    }
    fn has_touch(&self) -> bool {
        self.world.touch
    }
    fn pixel_ratio(&self) -> f64 {
        if self.world.ratio > 0.0 { self.world.ratio } else { 1.0 }
    }
    fn ask_permission(&mut self, origin: &str, name: &str) -> bool {
        self.world.asked.push(format!("{origin} {name}"));
        false
    }
    fn has_small_window(&self) -> bool {
        true
    }
    fn small_window(&mut self, el: Option<Node>, width: f64, height: f64) -> Option<(f64, f64)> {
        el.map(|_| (width / 2.0, height / 2.0))
    }
    fn voices(&self) -> Vec<crate::Voice> {
        self.world.voices.clone()
    }
    fn say(&mut self, id: u32, what: &crate::Saying<'_>) -> bool {
        self.world.said.push((id, String::from(what.text)));
        true
    }
    fn hush(&mut self, what: &str) {
        self.world.said.push((0, String::from(what)));
    }
    fn focus_leaves(&mut self, _back: bool) -> bool {
        self.world.edge
    }
    fn open_picker(&mut self, el: Node, what: Picker<'_>) -> bool {
        self.world.asked.push(format!("{el} {what:?}"));
        true
    }
    fn ask_user(&mut self, what: Question<'_>, origin: &str, text: &str) -> Option<String> {
        if what == Question::Alert {
            self.log(&format!("[alert] {text}"));
        }
        self.world.asked.push(format!("{what:?} {origin} {text}"));
        self.world.answers.pop_front()
    }
    fn print(&mut self, _doc: Node) {
        self.log("[print]");
    }
    fn can_fullscreen(&self) -> bool {
        true
    }
    fn set_fullscreen(&mut self, el: Option<Node>, _escape: bool) {
        self.world.full = el;
    }
    fn catch_mouse(&mut self, on: bool, _raw: bool) -> bool {
        self.world.caught = on;
        true
    }
    fn rects(&mut self, el: Node) -> Vec<Rect> {
        if !self.world.laid {
            return Vec::new();
        }
        let Some(l) = self.layout(self.owner_document(el)) else { return Vec::new() };
        let Some(p) = l.places.get(&el) else { return Vec::new() };
        let by = self.moved(&l, self.owner_document(el), p);
        // (Without the dust of the sums.)
        let clean = |v: f64| ((v * 1e6 + if v < 0.0 { -0.5 } else { 0.5 }) as i64) as f64 / 1e6;
        p.rects.iter().map(|r| Rect { x: clean(r.x - by.0), y: clean(r.y - by.1), w: clean(r.w), h: clean(r.h) }).collect()
    }
    fn text_rects(&mut self, text: Node, from: usize, to: usize) -> Vec<Rect> {
        if !self.world.laid {
            return Vec::new();
        }
        let doc = self.owner_document(text);
        let Some(l) = self.layout(doc) else { return Vec::new() };
        let mut up = self.parent(text);
        while let Some(x) = up.filter(|x| !l.places.contains_key(x)) {
            up = self.parent(x);
        }
        let Some(p) = up.and_then(|x| l.places.get(&x)) else { return Vec::new() };
        let inside = asezare::Place { up: if p.scrolls { up } else { p.up }, ..p.clone() };
        let by = self.moved(&l, doc, &inside);
        let mut out: Vec<Rect> = Vec::new();
        for r in l.runs.iter().filter(|r| r.node == text && (if from == to { r.from <= from && from <= r.to } else { r.from < to && from < r.to })) {
            let n = (r.to - r.from).max(1) as f64;
            let (a, b) = (from.max(r.from), to.min(r.to).max(from.max(r.from)));
            let x = r.at.x + r.at.w * (a - r.from) as f64 / n - by.0;
            let now = Rect { x, y: r.at.y - by.1, w: r.at.w * (b - a) as f64 / n, h: r.at.h };
            match out.last_mut() {
                Some(o) if o.y == now.y && (o.x + o.w - now.x).abs() < 0.01 => o.w += now.w,
                _ => out.push(now),
            }
            if from == to {
                break;
            }
        }
        out
    }
    fn scroll_size(&mut self, n: Node) -> Option<(f64, f64)> {
        if !self.world.laid {
            return None;
        }
        let doc = self.owner_document(n);
        let l = self.layout(doc)?;
        if n == doc { Some(l.extent) } else { l.places.get(&n).map(|p| p.extent) }
    }
    fn frame_shows(&mut self, frame: Node, doc: Node) {
        self.frames.retain(|f| f.0 != frame && f.1 != doc);
        self.frames.push((frame, doc));
        self.version += 1;
    }
    fn hit_test_in(&mut self, doc: Node, x: f64, y: f64) -> Vec<Node> {
        if !self.world.laid {
            return self.hit_test(x, y);
        }
        let Some(l) = self.layout(doc) else { return Vec::new() };
        let mut found: Vec<(Vec<(i32, u32)>, Node)> = Vec::new();
        for (n, p) in &l.places {
            let by = self.moved(&l, doc, p);
            if !p.seen || !p.touched || !p.rects.iter().any(|r| x >= r.x - by.0 && x < r.x - by.0 + r.w && y >= r.y - by.1 && y < r.y - by.1 + r.h) {
                continue;
            }
            // What the boxes around it cut away is not there.
            let (mut up, mut cut) = (p.up, false);
            while let Some((u, q)) = up.and_then(|u| Some((u, l.places.get(&u)?))) {
                let (i, b) = (q.inner(), self.moved(&l, doc, q));
                cut |= q.cuts && !(x >= i.x - b.0 && x < i.x - b.0 + i.w && y >= i.y - b.1 && y < i.y - b.1 + i.h);
                up = q.up.filter(|z| *z != u);
            }
            if !cut {
                found.push((p.order.clone(), *n));
            }
        }
        found.sort();
        let mut out: Vec<Node> = found.into_iter().rev().map(|f| f.1).collect();
        // The root takes what nothing else does.
        let root = self.parent_element(doc);
        if let Some(r) = root.filter(|r| x >= 0.0 && y >= 0.0 && x <= l.view.0 && y <= l.view.1 && l.places.contains_key(r)) {
            out.retain(|n| *n != r);
            out.push(r);
        }
        out
    }
    fn scroll(&self, el: Option<Node>) -> (f64, f64) {
        self.world.scroll.iter().find(|s| s.0 == el).map_or((0.0, 0.0), |s| s.1)
    }
    fn set_scroll(&mut self, el: Option<Node>, x: f64, y: f64) {
        if self.world.window.is_some() {
            self.world.scroll.retain(|s| s.0 != el);
            self.world.scroll.push((el, (x.max(0.0), y.max(0.0))));
        } else if self.world.laid {
            let doc = el.map_or(0, |e| self.owner_document(e));
            self.world.scroll.retain(|s| s.0 != el);
            let Some(l) = self.layout(doc) else { return };
            let (most, view) = match el.filter(|e| *e != doc) {
                None => (l.extent, l.view),
                Some(e) => match l.places.get(&e).filter(|p| p.scrolls) {
                    Some(p) => (p.extent, (p.inner().w, p.inner().h)),
                    None => return,
                },
            };
            let f = match el.filter(|e| *e != doc) {
                Some(e) => self.flips(e),
                None => (false, false),
            };
            let (x, y) = (within(x, most.0 - view.0, f.0), within(y, most.1 - view.1, f.1));
            if (x, y) != (0.0, 0.0) {
                self.world.scroll.push((el, (x, y)));
            }
            // (A scroll-state container answers its queries by where it is now; the window's is the root.)
            let e = match el {
                Some(e) if e != doc => Some(e),
                _ => self.parent_element(doc),
            };
            if let Some(e) = e {
                let (x, y) = (if f.0 { x + (most.0 - view.0).max(0.0) } else { x }, if f.1 { y + (most.1 - view.1).max(0.0) } else { y });
                let mut now = [y, (most.0 - view.0 - x).max(0.0), (most.1 - view.1 - y).max(0.0), x];
                let mut st = core::mem::take(&mut self.styles);
                for (k, (i, j)) in [("overflow-x", (1, 3)), ("overflow-y", (0, 2))] {
                    if st.computed(self, e, k).is_some_and(|v| v == "hidden" || v == "clip") {
                        (now[i], now[j]) = (0.0, 0.0);
                    }
                }
                self.styles = st;
                if self.styles.scrollers.get(&e).is_some_and(|w| *w != now) {
                    self.styles.scrollers.insert(e, now);
                    self.styles.anew();
                }
            }
        }
    }
    fn in_px(&mut self, el: Node, value: &str, angles: bool) -> Option<String> {
        if !self.world.styled {
            return None;
        }
        self.styles.want_containers();
        self.size_up(el);
        let mut s = core::mem::take(&mut self.styles);
        s.keep(self, el, self.version);
        let v = s.in_px(self, el, value, angles);
        s.fresh = false;
        self.styles = s;
        v
    }
    fn container_matches(&mut self, el: Node, query: &str) -> Option<bool> {
        if !self.world.styled {
            return None;
        }
        let w = crate::containere::When { conditions: crate::containere::read(query)?, above: None };
        // (The sizes of the containers are needed from now on.)
        self.styles.want_containers();
        self.size_up(el);
        let mut s = core::mem::take(&mut self.styles);
        s.keep(self, el, self.version);
        let v = s.holds_when(self, el, &w);
        s.fresh = false;
        self.styles = s;
        Some(v)
    }
    fn scrolled_toward(&mut self, el: Option<Node>, x: i8, y: i8) {
        // (The window, or the page of a frame, is the scrolling of its root element.)
        let e = match el {
            None => self.parent_element(0),
            Some(d) if self.kind(d) == Some(NodeKind::Document) => self.parent_element(d),
            Some(e) => Some(e).filter(|e| self.kind(*e) == Some(NodeKind::Element)),
        };
        let Some(e) = e else { return };
        let was = self.styles.scrolled.get(&e).copied().unwrap_or([0, 0]);
        let now = [if x != 0 { x } else { was[0] }, if y != 0 { y } else { was[1] }];
        if now != was || !self.styles.scrolled.contains_key(&e) {
            self.styles.scrolled.insert(e, now);
            self.styles.anew();
        }
    }
    fn document(&self) -> Node {
        0
    }
    fn kind(&self, n: Node) -> Option<NodeKind> {
        self.at(n).map(|i| i.kind)
    }
    fn parent(&self, n: Node) -> Option<Node> {
        self.at(n)?.parent
    }
    fn first_child(&self, n: Node) -> Option<Node> {
        self.at(n)?.first
    }
    fn last_child(&self, n: Node) -> Option<Node> {
        self.at(n)?.last
    }
    fn next_sibling(&self, n: Node) -> Option<Node> {
        self.at(n)?.next
    }
    fn prev_sibling(&self, n: Node) -> Option<Node> {
        self.at(n)?.prev
    }
    fn owner_document(&self, n: Node) -> Node {
        self.at(n).map_or(0, |i| i.doc)
    }
    fn is_html_document(&self, doc: Node) -> bool {
        self.at(doc).is_some_and(|i| i.html)
    }
    fn is_quirks(&self, doc: Node) -> bool {
        self.at(doc).is_some_and(|i| i.quirks)
    }
    fn set_quirks(&mut self, doc: Node, quirks: bool) {
        if let Some(i) = self.at_mut(doc) {
            i.quirks = quirks;
        }
    }
    fn namespace(&self, n: Node) -> &str {
        self.at(n).map_or("", |i| &i.ns)
    }
    fn prefix(&self, n: Node) -> &str {
        self.at(n).map_or("", |i| &i.prefix)
    }
    fn local_name(&self, n: Node) -> &str {
        self.at(n).map_or("", |i| &i.local)
    }
    fn data(&self, n: Node) -> &str {
        self.at(n).map_or("", |i| &i.data)
    }
    fn doctype_ids(&self, n: Node) -> (&str, &str) {
        self.at(n).map_or(("", ""), |i| (&i.data, &i.system_id))
    }
    fn attr_count(&self, el: Node) -> usize {
        self.at(el).map_or(0, |i| i.attrs.len())
    }
    fn attr_at(&self, el: Node, i: usize) -> Option<AttrRef<'_>> {
        self.at(el)?.attrs.get(i).map(|a| AttrRef { ns: &a.ns, prefix: &a.prefix, local: &a.local, value: &a.value })
    }

    fn new_document(&mut self, html: bool) -> Node {
        let (id, i) = self.push(NodeKind::Document, 0);
        i.doc = id;
        i.html = html;
        id
    }

    fn new_node(&mut self, doc: Node, what: NewNode<'_>) -> Node {
        let (n, template) = match what {
            NewNode::Element { ns, prefix, local } => {
                let (ns, prefix, local) = (self.intern(ns), self.intern(prefix), self.intern(local));
                let template = &*ns == HTML_NS && &*local == "template";
                let (n, i) = self.push(NodeKind::Element, doc);
                (i.ns, i.prefix, i.local) = (ns, prefix, local);
                (n, template)
            }
            NewNode::Text(s) => {
                let (n, i) = self.push(NodeKind::Text, doc);
                i.data = s.to_string();
                (n, false)
            }
            NewNode::CData(s) => {
                let (n, i) = self.push(NodeKind::CData, doc);
                i.data = s.to_string();
                (n, false)
            }
            NewNode::Comment(s) => {
                let (n, i) = self.push(NodeKind::Comment, doc);
                i.data = s.to_string();
                (n, false)
            }
            NewNode::Pi { target, data } => {
                let (n, i) = self.push(NodeKind::Pi, doc);
                i.local = target.into();
                i.data = data.to_string();
                (n, false)
            }
            NewNode::Doctype { name, public_id, system_id } => {
                let (n, i) = self.push(NodeKind::Doctype, doc);
                i.local = name.into();
                i.data = public_id.to_string();
                i.system_id = system_id.to_string();
                (n, false)
            }
            NewNode::Fragment => (self.push(NodeKind::Fragment, doc).0, false),
        };
        if template {
            let (c, _) = self.push(NodeKind::Fragment, doc);
            if let Some(i) = self.at_mut(n) {
                i.content = Some(c);
            }
        }
        n
    }

    fn insert(&mut self, parent: Node, child: Node, before: Option<Node>) {
        if self.at(parent).is_none() || self.at(child).is_none_or(|c| c.parent.is_some()) || parent == child {
            return;
        }
        if let Some(l) = &mut self.log {
            l.push(child);
        }
        let before = before.filter(|b| self.parent(*b) == Some(parent));
        let prev = match before {
            Some(b) => self.prev_sibling(b),
            None => self.last_child(parent),
        };
        if let Some(c) = self.at_mut(child) {
            (c.parent, c.prev, c.next) = (Some(parent), prev, before);
        }
        match prev.and_then(|p| self.at_mut(p)) {
            Some(p) => p.next = Some(child),
            None => {
                if let Some(p) = self.at_mut(parent) {
                    p.first = Some(child);
                }
            }
        }
        match before.and_then(|b| self.at_mut(b)) {
            Some(b) => b.prev = Some(child),
            None => {
                if let Some(p) = self.at_mut(parent) {
                    p.last = Some(child);
                }
            }
        }
    }

    fn remove(&mut self, child: Node) {
        let Some(c) = self.at_mut(child) else { return };
        let Some(parent) = c.parent.take() else { return };
        let (prev, next) = (c.prev.take(), c.next.take());
        match prev.and_then(|p| self.at_mut(p)) {
            Some(p) => p.next = next,
            None => {
                if let Some(p) = self.at_mut(parent) {
                    p.first = next;
                }
            }
        }
        match next.and_then(|n| self.at_mut(n)) {
            Some(n) => n.prev = prev,
            None => {
                if let Some(p) = self.at_mut(parent) {
                    p.last = prev;
                }
            }
        }
    }

    fn set_owner_document(&mut self, n: Node, doc: Node) {
        if let Some(i) = self.at_mut(n) {
            i.doc = doc;
        }
    }
    fn set_data(&mut self, n: Node, data: &str) {
        if let Some(i) = self.at_mut(n) {
            i.data = data.to_string();
        }
    }
    fn set_attr(&mut self, el: Node, ns: &str, prefix: &str, local: &str, value: &str) {
        let (rns, rprefix) = (self.intern(ns), self.intern(prefix));
        let Some(i) = self.at_mut(el) else { return };
        match i.attrs.iter_mut().find(|a| &*a.local == local && &*a.ns == ns) {
            Some(a) => a.value = value.to_string(),
            None => i.attrs.push(Attr { ns: rns, prefix: rprefix, local: local.into(), value: value.to_string() }),
        }
    }
    fn remove_attr(&mut self, el: Node, ns: &str, local: &str) {
        if let Some(i) = self.at_mut(el) {
            i.attrs.retain(|a| !(&*a.local == local && &*a.ns == ns));
        }
    }
    fn template_content(&mut self, el: Node) -> Option<Node> {
        self.at(el)?.content
    }
    fn attach_shadow(&mut self, el: Node) -> Option<Node> {
        let doc = self.owner_document(el);
        let n = self.push(NodeKind::Fragment, doc).0;
        self.at_mut(el)?.shadow = Some(n);
        self.styles.hosts.insert(el, n);
        self.styles.roots.insert(n, el);
        self.homes.insert(n, el);
        Some(n)
    }

    fn parse_fragment(&mut self, context: Node, html: &str) -> Node {
        let doc = self.owner_document(context);
        let frag = self.new_node(doc, NewNode::Fragment);
        let mut p = html::fragment(self, html, context, frag);
        while let ParserStop::Script(_) = p.run(self) {}
        self.fields.append(&mut p.fields());
        self.doubled.append(&mut p.doubled());
        frag
    }

    fn parse_document(&mut self, doc: Node, text: &str) -> Result<(), String> {
        if self.is_html_document(doc) {
            let mut p = html::Parser::new(text, doc, None).without_scripts();
            while let ParserStop::Script(_) = p.run(self) {}
            self.fields.append(&mut p.fields());
        self.doubled.append(&mut p.doubled());
            Ok(())
        } else {
            xml::parse_into(self, doc, text)
        }
    }

    fn open_document(&mut self, doc: Node, text: &str) {
        self.parsers.retain(|x| x.0 != doc);
        if self.is_html_document(doc) {
            let mut p = html::Parser::new(text, doc, None);
            for name in self.customs.get(&doc).into_iter().flatten() {
                p.watch(name);
            }
            self.parsers.push((doc, p));
        } else {
            self.xml.push((doc, text.to_string()));
        }
    }

    fn open_part(&mut self, doc: Node, text: &str) -> bool {
        if !self.is_html_document(doc) {
            return false;
        }
        self.open_document(doc, "");
        self.parser_feed(doc, text, false);
        true
    }

    fn parser_feed(&mut self, doc: Node, text: &str, last: bool) {
        if let Some((_, p)) = self.parsers.iter_mut().find(|x| x.0 == doc) {
            p.feed(text, last);
        }
    }

    fn parser_watch(&mut self, doc: Node, name: &str) {
        self.customs.entry(doc).or_default().insert(name.to_string());
        if let Some((_, p)) = self.parsers.iter_mut().find(|x| x.0 == doc) {
            p.watch(name);
        }
    }

    fn parser_made(&mut self, doc: Node, el: Node, instead: Node) {
        if let Some((_, p)) = self.parsers.iter_mut().find(|x| x.0 == doc) {
            p.made(el, instead);
        }
    }

    fn parser_rest(&self, doc: Node) -> Option<String> {
        Some(self.parsers.iter().find(|x| x.0 == doc)?.1.rest().iter().collect())
    }

    fn parser_fields(&mut self) -> Vec<(Node, Node)> {
        core::mem::take(&mut self.fields)
    }

    fn parser_doubled(&mut self) -> Vec<Node> {
        core::mem::take(&mut self.doubled)
    }

    fn parser_inserted(&mut self) -> Vec<Node> {
        core::mem::take(&mut self.parsed)
    }

    fn parser_resume(&mut self, doc: Node) -> ParserStop {
        if let Some(i) = self.xml.iter().position(|x| x.0 == doc) {
            let (_, t) = self.xml.remove(i);
            self.log = Some(Vec::new());
            let r = xml::parse_into(self, doc, &t);
            self.parsed.extend(self.log.take().unwrap_or_default());
            if let Err(e) = r {
                self.log(&e);
                // A page that is not XML at all shows the error.
                let mut c = self.first_child(doc);
                while let Some(x) = c.filter(|x| self.kind(*x) != Some(NodeKind::Element)) {
                    c = self.next_sibling(x);
                }
                if c.is_none() {
                    let el = self.new_node(doc, NewNode::Element { ns: HTML_NS, prefix: "", local: "parsererror" });
                    let t = self.new_node(doc, NewNode::Text(&e));
                    self.insert(el, t, None);
                    self.insert(doc, el, None);
                }
            }
            let first = self.scripts.len();
            let mut n = Some(doc);
            while let Some(x) = n {
                if self.local_name(x) == "script" && self.kind(x) == Some(NodeKind::Element) {
                    self.scripts.push((doc, x));
                }
                n = next_in_tree(self, x, doc);
            }
            self.scripts[first..].reverse();
        }
        self.parsed.append(&mut self.later);
        if let Some(i) = self.scripts.iter().rposition(|x| x.0 == doc) {
            let s = self.scripts.remove(i).1;
            self.line = 1;
            self.column = 1;
            if let Some(k) = self.parsed.iter().position(|n| *n == s) {
                self.later = self.parsed.split_off(k + 1);
            }
            return ParserStop::Script(s);
        }
        let Some(i) = self.parsers.iter().position(|x| x.0 == doc) else { return ParserStop::End };
        let (_, mut p) = self.parsers.remove(i);
        self.log = Some(Vec::new());
        let stop = p.run(self);
        self.parsed.append(&mut p.merged());
        self.line = p.script_line();
        self.column = p.script_column();
        self.fields.append(&mut p.fields());
        self.doubled.append(&mut p.doubled());
        self.parsed.extend(self.log.take().unwrap_or_default());
        if stop != ParserStop::End {
            self.parsers.push((doc, p));
        }
        stop
    }

    fn set_style_sheet(&mut self, owner: Node, css: &str) {
        let mut then = String::new();
        let mut c = self.first_child(owner);
        while let Some(x) = c.filter(|_| self.local_name(owner) == "style") {
            then.push_str(self.data(x));
            c = self.next_sibling(x);
        }
        self.version += 1;
        self.styles.given.insert(owner, (then, css.to_string()));
    }
    fn set_view_transition(&mut self, scope: Node, names: &str, css: &str) {
        self.version += 1;
        if names.is_empty() {
            self.styles.transitions.remove(&scope);
            return;
        }
        // ("-": it has begun, nothing is captured yet.)
        let names = if names == "-" { "" } else { names };
        let l = names.lines().filter_map(|x| {
            let mut f = x.split('\t');
            let n = f.next().filter(|n| !n.is_empty())?.to_string();
            let classes = f.next().unwrap_or("").split_ascii_whitespace().map(String::from).collect();
            Some((n, classes, f.next() == Some("1"), f.next() == Some("1")))
        });
        self.styles.transitions.insert(scope, (l.collect(), css.to_string()));
    }
    fn register_property(&mut self, doc: Node, name: &str, syntax: &str, inherits: bool, initial: Option<&str>) {
        self.version += 1;
        self.styles.register(doc, crate::stil::Registered { name: name.into(), syntax: syntax.into(), inherits, initial: initial.map(String::from) });
    }
    fn registration(&mut self, el: Node, name: &str) -> Option<(String, bool, Option<String>)> {
        if !self.styles.registers() || !self.world.styled {
            return None;
        }
        let mut styles = core::mem::take(&mut self.styles);
        styles.keep(self, el, self.version);
        let r = styles.registration(self, el, name);
        styles.fresh = false;
        self.styles = styles;
        r.map(|r| (r.syntax.clone(), r.inherits, r.initial.clone()))
    }
    fn forbid_style(&mut self, el: Node, forbidden: bool) {
        self.version += 1;
        self.styles.forbidden.retain(|x| *x != el);
        if forbidden {
            self.styles.forbidden.push(el);
        }
    }
    fn host_of(&self, root: Node) -> Option<Node> {
        self.homes.get(&root).copied()
    }
    fn pointed(&mut self, state: &Rc<crate::selectors::Focused>) {
        self.styles.pointed = state.clone();
        if self.styles.lively {
            self.version += 1;
        }
    }
    fn pseudo_style(&mut self, el: Node, pseudo: &str, property: &str) -> Option<String> {
        if !self.world.styled {
            return None;
        }
        self.size_up(el);
        let asked_before = self.styles.contains_queries();
        let mut styles = core::mem::take(&mut self.styles);
        styles.keep(self, el, self.version);
        let v = styles.pseudo(self, el, pseudo, property);
        styles.fresh = false;
        self.styles = styles;
        // (Container queries met only now: asked again, with the sizes of the boxes.)
        if !asked_before && self.styles.contains_queries() && self.world.laid {
            return self.pseudo_style(el, pseudo, property);
        }
        v
    }
    fn important(&mut self, el: Node, pseudo: &str, property: &str) -> bool {
        if !self.world.styled {
            return false;
        }
        let mut styles = core::mem::take(&mut self.styles);
        styles.keep(self, el, self.version);
        let v = styles.important(self, el, pseudo, property);
        styles.fresh = false;
        self.styles = styles;
        v
    }
    fn computed_style(&mut self, el: Node, property: &str) -> Option<String> {
        if !self.world.styled {
            return None;
        }
        // (A logical longhand is what its physical one is, for the writing mode of the element: CSS Logical 1.)
        if ["inline", "block", "start", "end"].iter().any(|w| property.contains(w)) && !property.starts_with("--") {
            let mut s = core::mem::take(&mut self.styles);
            s.keep(self, el, self.version);
            let (wm, rtl) = s.flow(self, el);
            s.fresh = false;
            self.styles = s;
            if let Some(ph) = crate::stil::physical_name(property, &wm, rtl) {
                return self.computed_style(el, &ph);
            }
        }
        let asked_before = self.styles.contains_queries();
        self.size_up(el);
        // (What an animation says as it is; but a size that is no length is worked out.)
        let own = self.styles.animated.get(&el).is_some_and(|l| l.iter().any(|d| d.0 == property && (!matches!(property, "width" | "height") || (d.1.ends_with("px") && !d.1.contains('(')))));
        if self.world.laid && !own {
            if let Some(v) = self.used(el, property) {
                return Some(v);
            }
        }
        let mut s = core::mem::take(&mut self.styles);
        s.keep(self, el, self.version);
        let v = s.computed(self, el, property);
        s.fresh = false;
        self.styles = s;
        // (Container queries or units met only now: asked again, with the sizes of the boxes.)
        if !asked_before && self.styles.contains_queries() && self.world.laid {
            return self.computed_style(el, property);
        }
        // (The origins are read in pixels of the box: CSSOM, "resolved value", for `transform-origin` and `perspective-origin`.)
        if matches!(property, "transform-origin" | "perspective-origin") && self.world.laid {
            if let (Some(t), Some((w, h))) = (v.as_deref(), self.box_size(el)) {
                if let Some(r) = origin_px(t, w, h) {
                    return Some(r);
                }
            }
        }
        v
    }

    fn css_motion(&mut self, doc: Node) -> Option<Motion> {
        if !self.world.styled {
            return None;
        }
        // (What the boxes are now, for container queries, before the picture of this moment is taken.)
        if self.world.laid && self.styles.contains_queries() {
            let _ = self.layout(doc);
        }
        let was = self.moments.remove(&doc);
        if let Some(m) = was {
            if m.0 == self.version {
                self.moments.insert(doc, m);
                return Some(Motion::default());
            }
            self.moments.insert(doc, (self.version, self.picture(), Some(m.1)));
        } else {
            self.moments.insert(doc, (self.version, self.picture(), None));
        }
        let (version, mut now, mut before) = self.moments.remove(&doc)?;
        // (Most pages of the tests have nothing that moves.)
        if !now.stirs(doc) && !before.as_mut().is_some_and(|b| b.stirs(doc)) {
            self.moments.insert(doc, (version, now, before));
            return Some(Motion { changed: true, list: Vec::new() });
        }
        let mut list = Vec::new();
        let shown = now.shown(doc);
        let (mut names, mut spoken) = (BTreeSet::new(), BTreeSet::new());
        for a in [Some(&mut now), before.as_mut()].into_iter().flatten() {
            let mut styles = core::mem::take(&mut a.styles);
            let mut roots = alloc::vec![doc];
            roots.extend(shown.iter().filter_map(|x| a.shadow_of(*x)));
            for root in roots {
                styles.names(&**a, root, &mut names);
                styles.pseudos(&**a, root, &mut spoken);
            }
            a.styles = styles;
        }
        // (The pseudo-elements of a view transition move by the sheet of the browser.)
        if !now.styles.transitions.is_empty() {
            names.extend(["animation-name", "animation-duration", "animation-delay", "animation-fill-mode", "animation-timing-function", "animation-iteration-count", "animation-direction", "animation-play-state"].map(String::from));
        }
        if names.iter().any(|n| n.starts_with("transition") || n.starts_with("animation")) {
            // (Shown before: also what only a transition or an animation of `display` kept on the screen.)
            let kept: BTreeSet<Node> = self.styles.animated.iter().filter(|(_, l)| l.iter().any(|d| d.0 == "display" && d.1 != "none")).map(|(n, _)| *n).collect();
            let seen: BTreeSet<Node> = before.as_mut().map(|b| b.shown(doc).into_iter().filter(|x| kept.contains(x) || b.motion_value(*x, "", "display", false).as_deref() != Some("none")).collect()).unwrap_or_default();
            let moves = |a: &mut Arbore, el: Node, pseudo: &str| {
                if pseudo.is_empty() && !a.may_move(el) {
                    return false;
                }
                let some = |v: Option<String>| v.is_some_and(|v| v.split(',').any(|t| t.trim().trim_start_matches('-').chars().any(|c| ('1'..='9').contains(&c))));
                some(a.motion_value(el, pseudo, "transition-duration", false)) || some(a.motion_value(el, pseudo, "transition-delay", false)) || a.motion_value(el, pseudo, "animation-name", false).is_some_and(|v| v != "none")
            };
            let there = |a: &mut Arbore, el: Node, pseudo: &str| pseudo.is_empty() || (pseudo == "::marker" && a.motion_value(el, "", "display", false).as_deref() == Some("list-item")) || (pseudo == "::backdrop" && a.at(el).is_some_and(|i| i.marks.split(' ').any(|m| m == "modal" || m == "popover-open")) && a.motion_value(el, "", "display", false).as_deref() != Some("none")) || (a.motion_value(el, pseudo, "content", false).is_some_and(|c| c != "none" && c != "normal") && a.motion_value(el, "", "display", false).as_deref() != Some("none"));
            for el in shown {
                let mut pseudos: Vec<String> = ["", "::marker", "::backdrop", "::before", "::after"].map(String::from).to_vec();
                let made = |a: &Arbore| a.styles.transitions.get(&el).map(|t| t.0.iter().flat_map(|(n, _, old, new)| {
                    let mut l = alloc::vec![format!("::view-transition-group({n})"), format!("::view-transition-image-pair({n})")];
                    if *old { l.push(format!("::view-transition-old({n})")); }
                    if *new { l.push(format!("::view-transition-new({n})")); }
                    l
                }).chain(core::iter::once("::view-transition".to_string())).collect::<Vec<_>>()).unwrap_or_default();
                let fresh_made = made(&now);
                let old_made = before.as_ref().map(|b| made(b)).unwrap_or_default();
                pseudos.extend(fresh_made.iter().cloned());
                for pseudo in pseudos.iter().map(String::as_str) {
                    let vt = pseudo.starts_with("::view-transition");
                    // (A pseudo-element that no rule speaks of has no style that could move.)
                    if !vt && !pseudo.is_empty() && !spoken.contains(pseudo) {
                        continue;
                    }
                    if vt { if !fresh_made.iter().any(|x| x == pseudo) { continue; } } else if !there(&mut now, el, pseudo) {
                        continue;
                    }
                    let mut old = before.as_mut();
                    if !(seen.contains(&el) && old.as_mut().is_some_and(|b| if vt { old_made.iter().any(|x| x == pseudo) } else { there(b, el, pseudo) })) {
                        old = None;
                    }
                    if !moves(&mut now, el, pseudo) && !old.as_mut().is_some_and(|b| moves(b, el, pseudo)) {
                        continue;
                    }
                    let fresh = old.is_none();
                    let changed: Vec<String> = names.iter().filter(|n| {
                        let then = match old.as_mut() {
                            Some(b) => b.motion_value(el, pseudo, n, false),
                            None => now.motion_value(el, pseudo, n, true),
                        };
                        then != now.motion_value(el, pseudo, n, false)
                    }).cloned().collect();
                    if fresh || !changed.is_empty() {
                        list.push(Moved { el, pseudo: pseudo.into(), fresh, changed });
                    }
                }
            }
        }
        self.moments.insert(doc, (version, now, before));
        Some(Motion { changed: true, list })
    }
    fn motion_style(&mut self, el: Node, pseudo: &str, property: &str, when: Moment) -> Option<String> {
        let doc = self.owner_document(el);
        match when {
            Moment::Now => self.motion_value(el, pseudo, property, false),
            Moment::Said => {
                self.styles.said = true;
                let v = self.motion_value(el, pseudo, property, false);
                self.styles.said = false;
                v
            }
            Moment::Starting => self.motion_value(el, pseudo, property, true),
            Moment::Before => self.moments.get_mut(&doc)?.2.as_mut()?.motion_value(el, pseudo, property, false),
        }
    }

    fn script_line(&self, _script: Node) -> u32 {
        self.line
    }

    fn script_column(&self, _script: Node) -> u32 {
        self.column
    }

    fn parser_write(&mut self, doc: Node, what: Written<'_>) -> Option<ParserStop> {
        let i = self.parsers.iter().position(|x| x.0 == doc)?;
        let (_, mut p) = self.parsers.remove(i);
        self.log = Some(Vec::new());
        let stop = p.write(self, what);
        self.parsed.append(&mut p.merged());
        self.fields.append(&mut p.fields());
        self.doubled.append(&mut p.doubled());
        self.parsed.extend(self.log.take().unwrap_or_default());
        self.parsers.push((doc, p));
        Some(stop)
    }

    /// There is no layout here: every element of the body fills the page, so the last one is on top.
    fn hit_test(&mut self, _x: f64, _y: f64) -> Vec<Node> {
        let mut out = Vec::new();
        let mut n = Some(0);
        while let Some(x) = n {
            let hidden = self.kind(x) == Some(NodeKind::Element) && matches!(self.local_name(x), "head" | "script" | "style" | "template" | "noscript");
            if self.kind(x) == Some(NodeKind::Element) && !hidden {
                out.push(x);
            }
            n = if hidden { next_skipping(self, x, 0) } else { next_in_tree(self, x, 0) };
        }
        out.reverse();
        out
    }

    fn url(&self) -> String {
        if self.world.url.is_empty() { "about:blank".into() } else { self.world.url.clone() }
    }
    fn now_ms(&mut self) -> f64 {
        self.world.now_ms.map_or(0.0, |f| f())
    }
    /// SplitMix64 (public domain algorithm), mixed with the clock.
    fn random_u64(&mut self) -> u64 {
        self.random = self.random.wrapping_add(0x9E37_79B9_7F4A_7C15) ^ (self.now_ms() as u64) << 20;
        let mut z = self.random;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn log(&mut self, text: &str) {
        self.world.lines.push(text.to_string());
    }
    fn page_headers(&self) -> Vec<(String, String)> {
        self.world.headers.clone()
    }
    fn navigation_began(&self) -> Option<f64> {
        self.world.began
    }
    fn encoding(&self) -> String {
        if self.world.encoding.is_empty() { "UTF-8".into() } else { self.world.encoding.clone() }
    }
    fn requests_all(&self) -> bool {
        self.world.all
    }
    // (The rules of films are ours; here nobody sees or hears them.)
    fn can_play(&self, mime: &str) -> u8 {
        if self.world.all && !self.world.no_films { crate::media::known(mime) } else { 0 }
    }
    fn play_sound(&mut self, context: u32, rate: f64, channels: &[Vec<f32>]) {
        if context < 1 << 31 {
            return;
        }
        let e = self.world.played.entry(context).or_insert((rate, Vec::new(), 0));
        e.0 = rate;
        e.1.resize(e.1.len().max(channels.len()), Vec::new());
        for (a, b) in e.1.iter_mut().zip(channels) {
            a.extend_from_slice(b);
        }
    }
    fn stop_sound(&mut self, context: u32) {
        if context < 1 << 31 {
            return;
        }
        self.world.played.entry(context).or_insert((0.0, Vec::new(), 0)).2 += 1;
    }
    fn open_media(&mut self, _el: Node, _url: &str, file: &[u8]) -> Option<crate::media::Media> {
        if self.world.no_films { None } else { crate::media::read(file) }
    }
    fn show_image(&mut self, el: Node, _url: &str, content_type: &str, bytes: &[u8]) -> Option<(f64, f64)> {
        self.world.shown.remove(&el);
        self.version += 1;
        self.sizes.remove(&el);
        let mut size = image_size(bytes);
        if let Some(decode) = self.world.decode {
            if matches!(bytes, [0x89, b'P', ..] | [b'G', b'I', b'F', ..] | [0xff, 0xd8, 0xff, ..]) {
                let (w, h, _) = decode(content_type, bytes)?;
                self.world.shown.insert(el, bytes.to_vec());
                size = Some((w as f64, h as f64));
            } else if bytes.starts_with(b"BM") && decode(content_type, bytes).is_some() {
                self.world.shown.insert(el, bytes.to_vec());
            }
        }
        let k = self.densities.get(&el).copied().unwrap_or(1.0);
        let (w, h) = size?;
        self.sizes.insert(el, (w / k, h / k));
        size
    }
    fn image_density(&mut self, el: Node, density: f64) {
        if density == 1.0 || density.is_nan() || density <= 0.0 { self.densities.remove(&el) } else { self.densities.insert(el, density) };
    }
    fn picture_of(&mut self, el: Node) -> Option<(u32, u32, Vec<u8>)> {
        let b = self.world.shown.get(&el)?;
        self.world.decode?("", b)
    }
    fn set_animated_style(&mut self, el: Node, style: &str) {
        if self.world.styled {
            if style.is_empty() { self.styles.animated.remove(&el) } else { self.styles.animated.insert(el, crate::stil::declarations(style)) };
            self.layouts.clear();
        }
        if self.world.animated.len() < 1000 {
            self.world.animated.push((el, style.into()));
        }
    }
    fn set_animated_attribute(&mut self, el: Node, name: &str, value: Option<&str>) {
        if self.world.moved.len() < 1000 {
            self.world.moved.push((el, name.into(), value.map(String::from)));
        }
    }
    fn loads_fonts(&self) -> bool {
        self.world.letters.is_none()
    }
    fn add_font(&mut self, number: u32, family: &str, _descriptors: &str, bytes: &[u8]) -> bool {
        match &self.world.letters {
            Some(l) => (l.add)(number, family, bytes),
            None => bytes.len() > 100,
        }
    }
    fn has_local_fonts(&self) -> bool {
        self.world.local_fonts.is_some()
    }
    fn local_fonts(&mut self) -> Vec<crate::fonturi::LocalFont> {
        self.world.local_fonts.iter().flatten().flat_map(|f| crate::fonturi::names(f)).collect()
    }
    fn local_font_file(&mut self, postscript: &str) -> Option<Vec<u8>> {
        self.world.local_fonts.iter().flatten().find(|f| crate::fonturi::names(f).iter().any(|n| n.postscript == postscript)).cloned()
    }
    fn has_eyedropper(&self) -> bool {
        self.world.eyedropper
    }
    fn open_eyedropper(&mut self, id: u32) -> bool {
        self.world.droppers.push((id, true));
        self.world.eyedropper
    }
    fn close_eyedropper(&mut self, id: u32) {
        self.world.droppers.push((id, false));
    }
    fn drop_font(&mut self, number: u32) {
        if let Some(l) = &self.world.letters {
            (l.drop)(number);
        }
    }
    fn decode_picture(&mut self, content_type: &str, bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
        self.world.decode?(content_type, bytes)
    }
    fn text_shape(&mut self, font: &str, text: &str, letter: f64, word: f64) -> crate::tree::TextShape {
        if let Some(t) = self.world.letters.as_ref().and_then(|f| (f.shape)(font, text, letter, word)) {
            return t;
        }
        crate::tree::guess_text(font, text, letter, word)
    }
    fn cookies(&mut self, url: &str) -> String {
        self.cookies_from(url, cookies::From::SameSite)
    }
    fn cookies_from(&mut self, url: &str, from: cookies::From) -> String {
        let now = self.now_ms();
        let mut out = String::new();
        if let Some(u) = Url::parse(url, None) {
            self.world.with_jar(&mut |j| out = j.get(&u, false, from, now));
        }
        out
    }
    fn set_cookie(&mut self, url: &str, text: &str) {
        self.set_cookie_from(url, text, cookies::From::SameSite)
    }
    fn set_cookie_from(&mut self, url: &str, text: &str, from: cookies::From) {
        let now = self.now_ms();
        if let Some(u) = Url::parse(url, None) {
            self.world.with_jar(&mut |j| { j.set(&u, text, false, from, now); });
        }
    }
    fn navigate(&mut self, n: Navigation) {
        self.world.navigations.push(n);
    }
    fn open_tab(&mut self, tab: u32, _by_user: bool) -> bool {
        match &mut self.world.tabs {
            Some(l) => {
                l.push((tab, 0));
                true
            }
            None => false,
        }
    }
    fn tab_shows(&mut self, tab: u32, doc: Node) {
        for t in self.world.tabs.iter_mut().flatten().filter(|t| t.0 == tab) {
            t.1 = doc;
        }
    }
    fn close_tab(&mut self, tab: u32) {
        if let Some(l) = &mut self.world.tabs {
            l.retain(|t| t.0 != tab);
        }
    }
    fn history_changed(&mut self, c: HistoryChange) {
        self.world.history.push(c);
    }
    fn socket_open(&mut self, id: u32, url: &str, protocols: &str, _origin: &str) {
        self.world.sockets.push((id, format!("open {url} {protocols}")));
    }
    fn socket_open_from(&mut self, id: u32, url: &str, protocols: &str, origin: &str, from: cookies::From) {
        match &mut self.world.wires {
            Some(w) => w.push(Wire::Open { id, url: url.into(), protocols: protocols.into(), origin: origin.into(), from }),
            None => self.socket_open(id, url, protocols, origin),
        }
    }
    fn socket_send(&mut self, id: u32, data: &[u8], binary: bool) {
        if let Some(w) = &mut self.world.wires {
            return w.push(Wire::Send { id, data: data.to_vec(), binary });
        }
        self.world.sockets.push((id, format!("{} {}", if binary { "bytes" } else { "text" }, String::from_utf8_lossy(data))));
    }
    fn socket_close(&mut self, id: u32, code: u16, reason: &str) {
        if let Some(w) = &mut self.world.wires {
            return w.push(Wire::Close { id, code, reason: reason.into() });
        }
        self.world.sockets.push((id, format!("close {code} {reason}")));
    }
    fn request(&mut self, r: Request) {
        self.world.requests.push(r);
    }
    fn cancel_request(&mut self, id: u32) {
        self.world.requests.retain(|r| r.id != id);
        self.world.cancelled.push(id);
    }
    fn request_now(&mut self, r: Request) -> Option<Response> {
        self.world.exchange.and_then(|f| f(&r))
    }
    fn load_later(&mut self, id: u32, url: &str) -> bool {
        match &mut self.world.loads {
            Some(l) => {
                l.push((id, url.to_string()));
                true
            }
            None => false,
        }
    }

    fn load(&mut self, url: &str) -> Option<Resource> {
        self.world.load.and_then(|f| f(url))
    }
}

/// A point of the box (`transform-origin`, `perspective-origin`) in pixels: words, percentages and `calc()` of a length and a
/// percentage; the third part, a length, stays (said only when it is not 0). None = it is not such a point.
fn origin_px(v: &str, w: f64, h: f64) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let (mut depth, mut cur) = (0i32, String::new());
    for c in v.trim().chars() {
        match c {
            '(' => { depth += 1; cur.push(c); }
            ')' => { depth -= 1; cur.push(c); }
            c if c.is_whitespace() && depth == 0 => { if !cur.is_empty() { parts.push(core::mem::take(&mut cur)); } }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let low: Vec<String> = parts.iter().map(|p| p.to_ascii_lowercase()).collect();
    let vertical = |t: &str| matches!(t, "top" | "bottom");
    let horizontal = |t: &str| matches!(t, "left" | "right");
    let (x, y) = match low.len() {
        1 if vertical(&low[0]) => ("center", low[0].as_str()),
        1 => (low[0].as_str(), "center"),
        _ if vertical(&low[0]) || horizontal(&low[1]) => (low[1].as_str(), low[0].as_str()),
        _ => (low[0].as_str(), low[1].as_str()),
    };
    let one = |t: &str, size: f64| -> Option<f64> {
        match t {
            "left" | "top" => return Some(0.0),
            "center" => return Some(size / 2.0),
            "right" | "bottom" => return Some(size),
            _ => {}
        }
        let inner = t.strip_prefix("calc(").and_then(|r| r.strip_suffix(')')).unwrap_or(t);
        let mut sum = 0.0;
        let mut sign = 1.0;
        let mut any = false;
        for term in inner.split_whitespace() {
            match term {
                "+" => sign = 1.0,
                "-" => sign = -1.0,
                _ => {
                    let n = if let Some(n) = term.strip_suffix('%') { n.parse::<f64>().ok()? * size / 100.0 } else if let Some(n) = term.strip_suffix("px") { n.parse::<f64>().ok()? } else if term == "0" { 0.0 } else { return None };
                    sum += sign * n;
                    sign = 1.0;
                    any = true;
                }
            }
        }
        any.then_some(sum)
    };
    let px = |n: f64| { let r = (n * 10000.0 + if n < 0.0 { -0.5 } else { 0.5 }) as i64 as f64 / 10000.0; format!("{}px", if r == 0.0 { 0.0 } else { r }) };
    let mut out = format!("{} {}", px(one(x, w)?), px(one(y, h)?));
    if let Some(z) = low.get(2) {
        let n = z.strip_suffix("px").and_then(|n| n.parse::<f64>().ok()).or_else(|| (z == "0").then_some(0.0))?;
        if n != 0.0 {
            out.push(' ');
            out.push_str(&px(n));
        }
    }
    Some(out)
}

/// A place to scroll to, kept between the ends: `0 ..= most`, or `-most ..= 0` on an axis that starts at the end.
fn within(v: f64, most: f64, flipped: bool) -> f64 {
    let most = most.max(0.0);
    let v = if v.is_finite() { v } else { 0.0 };
    if flipped { v.max(-most).min(0.0) } else { v.min(most).max(0.0) }
}
/// Which axes of a box with this writing mode and direction scroll from their far end: (x, y).
fn flip_of(mode: &str, rtl: bool) -> (bool, bool) {
    match mode {
        "vertical-rl" | "sideways-rl" | "tb" | "tb-rl" => (true, rtl),
        "vertical-lr" => (false, rtl),
        "sideways-lr" => (false, !rtl),
        _ => (rtl, false),
    }
}
