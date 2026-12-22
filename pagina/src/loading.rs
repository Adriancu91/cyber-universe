//! How a page and its frames load (HTML 13.2.7, 4.12.1, 8.1.4): the parser stops at the scripts it has to wait for,
//! the others run when they arrive, each in its turn; `load` comes after all of them. The modules of a script or of an
//! `import()` are brought together, with everything they import.
//!
//! Nothing here waits: what has not arrived yet is looked at again when it does (`Page::loaded`). With a page engine
//! that only has `Pagina::load`, every answer comes at once.

use crate::bridge::{Page, describe};
use crate::encoding;
use crate::local::is_local;
use crate::sha2;
use crate::tree::*;
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cyber_js::{HostValue as V, JsError};

/// How a script waits for its turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum How {
    /// The parser waits for it.
    Block,
    /// After the parser, in the order of the page.
    Defer,
    /// As soon as it can, but after the others of this kind that came before it.
    Order,
    /// As soon as it arrives.
    Async,
}

/// What the prelude gives us to do.
pub(crate) enum News {
    Script { el: Node, how: How, doc: Node, window: u32, module: bool, external: bool, url: String, text: String, integrity: String },
    /// `text` = the page is already known.
    Frame { token: u32, url: String, text: Option<String>, parent: Node },
    Worker,
    /// Pages were told about their rejected promises (`Loader::telling`).
    Told,
    /// Nobody reads this document any more (its frame is gone, or a script writes another one in its place).
    Stop { doc: Node, window: Option<u32> },
    /// A written document is complete: its deferred scripts, then its events.
    End(Node),
    /// `import()`
    Import { id: u32, url: String, kind: u8 },
    /// A file asked for by the hook `bring` (`Pagina::requests_all`).
    Got { id: u32, file: Option<Resource> },
    /// The same for the page of a frame that is read as it comes: its address, the charset of its type, the encoding when
    /// nobody says it; then its bytes, then the end.
    Head { id: u32, url: String, charset: String, or: String },
    Bytes { id: u32, bytes: Vec<u8> },
    Done(u32),
    /// The turn of the `load` event of this document.
    Due(Node),
    /// The `load` event of this document waits for one more file / for one less.
    Hold(Node),
    LetGo(Node),
    /// The scripts that the parser of this document has stopped at wait for one more style sheet / for one less.
    Sheet(Node, bool),
}

/// A module: the window it belongs to, its address, its kind (`cyber_js::Host::import_later`).
type Key = (u32, String, u8);

enum Known {
    Coming,
    /// Its place in the engine.
    Here(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Owner {
    Script(u32),
    Import(u32),
    /// A worker that is a module: its global object. Its files are asked for in the name of the page that made it.
    Worker(u32),
}

/// A module and everything it imports, until all of it is here.
struct Graph {
    owner: Owner,
    window: u32,
    root: Option<Key>,
    at: Option<usize>,
    seen: BTreeSet<Key>,
    missing: BTreeSet<Key>,
    /// `integrity` of the script element: only for its own file.
    integrity: String,
}

enum Body {
    Coming,
    /// It could not be brought: the element gets an `error` event.
    Gone,
    Text(String),
    Module(usize),
}

struct Script {
    id: u32,
    el: Node,
    doc: Node,
    window: u32,
    how: How,
    external: bool,
    url: String,
    integrity: String,
    body: Body,
    /// What the policy of the page (CSP) has to know of it later (`scriptTag` in the prelude).
    tag: u32,
    /// When it arrived, compared with the others.
    stamp: u32,
}

/// What an address was asked for.
enum What {
    Script(u32),
    Module(Key),
    Frame(u32, Node),
    /// The beginning of the page of a frame is here (the number of its `Stream`).
    Stream(u32, Node),
}

/// The page of a frame on its way.
struct Stream {
    id: u32,
    token: u32,
    parent: Node,
    url: String,
    charset: String,
    or: String,
    /// Not read yet: the beginning, until we know its encoding; later, half a character.
    bytes: Vec<u8>,
    /// Waits in `arrived` to be opened.
    ready: bool,
    doc: Option<Node>,
    encoding: &'static str,
    mode: u32,
    done: bool,
    /// The whole text, for a page engine that does not read in pieces.
    whole: Option<String>,
}
impl Stream {
    /// Has enough come to know the encoding? A page that does not say it is guessed from its text: it waits for some that is not ASCII.
    fn enough(&self) -> bool {
        if encoding::find(&self.bytes, &self.charset, true).0.is_some() || encoding::known(&self.or).is_some() || self.bytes.len() >= 1 << 16 {
            return true;
        }
        self.bytes.iter().position(|c| *c >= 0x80).is_some_and(|p| self.bytes.len() >= p + 512)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Parse,
    Defer,
    /// Waits for everything that holds up the `load` event.
    Wait,
}

/// A document being read.
struct Reading {
    doc: Node,
    parent: Option<Node>,
    stage: Stage,
    /// The script that the parser waits for.
    blocked: Option<u32>,
    /// The inline script that is ready, but waits for style sheets.
    ready: Option<(Node, String)>,
    /// Its parser has read all that has come so far.
    hungry: bool,
    /// What was last looked at before its turn (`Page::look_ahead`).
    looked: String,
    /// It is filled by `document.write`, not by its own parser.
    written: bool,
    /// Its `load` event is a task in the queue (`Some(false)`) that has come to its turn (`Some(true)`).
    due: Option<bool>,
}

#[derive(Default)]
pub(crate) struct Loader {
    /// The parser has stopped at a `<template for>`.
    patching: bool,
    /// Pages made here around a text or a picture: they are never in quirks mode.
    made: Vec<Node>,
    /// What was asked of the page engine, by number.
    asked: BTreeMap<u32, What>,
    arrived: VecDeque<(What, Option<Resource>)>,
    count: u32,
    stamps: u32,
    scripts: Vec<Script>,
    known: BTreeMap<Key, Known>,
    /// The addresses of the modules that are here, by their number in the engine; who has asked for those that come.
    places: BTreeMap<usize, String>,
    importers: BTreeMap<Key, String>,
    graphs: Vec<Graph>,
    readings: Vec<Reading>,
    streams: Vec<Stream>,
    workers: u32,
    /// How many style sheets the scripts of a document wait for ("script-blocking style sheets").
    sheets: BTreeMap<Node, u32>,
    /// How many files of its elements the `load` event of a document waits for.
    holds: BTreeMap<Node, u32>,
    pub(crate) worker_globals: BTreeSet<u32>,
    /// The parser is filling a shadow root written in the page (`shadowrootmode`).
    declared: bool,
    /// Tasks in the queue that tell pages about rejected promises: the `load` event comes after them.
    pub(crate) telling: u32,
    /// Some work was left for the next task.
    pub(crate) more: bool,
}

/// How many pieces of work one task may do: scripts that keep adding scripts must not hold the browser.
const PIECES: u32 = 2000;

impl<P: Pagina + 'static> Page<P> {
    /// Reads the page: the parser stops at every script, which runs before the rest is read; then the deferred scripts,
    /// `DOMContentLoaded`, the frames and `load`. What has to come from the network first goes on when it arrives
    /// (`loaded`); with a page engine without `Pagina::load_later`, the page is complete when this returns.
    pub fn load(&mut self) {
        let doc = self.page().document();
        self.hook("begin", &[]);
        self.loader.readings.push(Reading { doc, parent: None, stage: Stage::Parse, blocked: None, ready: None, hungry: false, looked: String::new(), written: false, due: None });
        self.settle();
    }

    /// The answer to `Pagina::load_later`; `None` = it could not be brought.
    pub fn loaded(&mut self, id: u32, answer: Option<Resource>) {
        if let Some(what) = self.loader.asked.remove(&id) {
            let answer = answer.map(|r| Resource { body: without_bom(r.body), ..r });
            self.loader.arrived.push_back((what, answer));
            self.settle();
        }
    }

    /// After every task: goes on with whatever can go on now.
    pub(crate) fn settle(&mut self) {
        let mut left = PIECES;
        self.loader.more = false;
        self.task_ends();
        while self.step() {
            self.task_ends();
            left -= 1;
            if left == 0 {
                self.loader.more = true;
                return;
            }
        }
        if self.wants_cleaning() {
            self.free_unused();
        }
    }

    /// One piece of work; false = there is nothing to do now.
    fn step(&mut self) -> bool {
        self.take_news();
        // Scripts first. The page of a frame waits until the documents already here have been read.
        if let Some(i) = self.loader.arrived.iter().position(|a| !matches!(a.0, What::Frame(..) | What::Stream(..))) {
            if let Some((what, r)) = self.loader.arrived.remove(i) {
                self.arrive(what, r);
            }
            return true;
        }
        if let Some(s) = self.next_script() {
            self.run_waiting(s, false);
            return true;
        }
        // The newest first: a frame is read to its end before the next one.
        for i in (0..self.loader.readings.len()).rev() {
            if self.advance(i) {
                return true;
            }
        }
        if let Some((what, r)) = self.loader.arrived.pop_front() {
            self.arrive(what, r);
            return true;
        }
        if self.loader.workers > 0 {
            self.loader.workers -= 1;
            if let V::String(url) = self.hook("nextWorker", &[]) {
                let mut part = |i: u8| self.hook("workerFile", &[V::Number(i as f64)]);
                let file = match (part(0), part(1), part(2)) {
                    (V::String(url), V::String(content_type), V::String(body)) => Some(Some(Resource { url, content_type, body })),
                    (V::String(_), ..) => Some(None),
                    _ => None,
                };
                self.run_worker(&url, file);
            }
            return true;
        }
        false
    }

    fn take_news(&mut self) {
        while let Some(n) = self.engine().host_mut().news.pop_front() {
            match n {
                News::Script { el, how, doc, window, module, external, url, text, integrity } => {
                    let tag = self.script_tag(el);
                    self.loader.count += 1;
                    let id = self.loader.count;
                    if how == How::Block {
                        match self.loader.readings.iter_mut().find(|r| r.doc == doc) {
                            Some(r) => r.blocked = Some(id),
                            None => self.loader.readings.push(Reading { doc, parent: None, stage: Stage::Parse, blocked: Some(id), ready: None, hungry: false, looked: String::new(), written: true, due: None }),
                        }
                    }
                    self.loader.scripts.push(Script { id, el, doc, window, how, external, url: url.clone(), integrity: integrity.clone(), body: Body::Coming, tag, stamp: 0 });
                    if !module {
                        self.ask(What::Script(id), url);
                    } else if external {
                        self.want_graph(Owner::Script(id), window, (window, url, 0), integrity);
                    } else {
                        self.engine().set_script_tag(tag);
                        let at = self.engine().module_add(window, &url, "", 0, &text, false);
                        self.engine().set_script_tag(0);
                        match at {
                            Ok(at) => {
                                if how != How::Order {
                                    let line = self.page().script_line(el);
                                    self.engine().module_line(at, line);
                                }
                                self.loader.places.insert(at, url.clone());
                                self.start_graph(Owner::Script(id), window, None, Some(at), String::new());
                            }
                            Err(e) => {
                                self.page_mut().log(&describe(&e));
                                self.script_done(id, Body::Gone);
                            }
                        }
                    }
                }
                News::Frame { token, url, text, parent } => match text {
                    Some(body) => self.loader.arrived.push_back((What::Frame(token, parent), Some(Resource { url: String::new(), content_type: String::new(), body }))),
                    None => self.ask(What::Frame(token, parent), url),
                },
                News::Worker => self.loader.workers += 1,
                News::Told => self.loader.telling = self.loader.telling.saturating_sub(1),
                News::Stop { doc, window } => self.stop(doc, window),
                News::End(doc) => {
                    self.loader.readings.retain(|r| r.doc != doc);
                    self.loader.readings.push(Reading { doc, parent: None, stage: Stage::Defer, blocked: None, ready: None, hungry: false, looked: String::new(), written: true, due: None });
                }
                News::Head { id, url, charset, or } => {
                    if let Some(What::Frame(token, parent)) = self.loader.asked.remove(&id) {
                        self.loader.streams.push(Stream { id, token, parent, url, charset, or, bytes: Vec::new(), ready: false, doc: None, encoding: "", mode: 0, done: false, whole: None });
                    }
                }
                News::Bytes { id, bytes } => {
                    if let Some(s) = self.loader.streams.iter_mut().find(|s| s.id == id) {
                        s.bytes.extend(bytes);
                        self.stream_goes_on(id);
                    }
                }
                News::Done(id) => {
                    if let Some(s) = self.loader.streams.iter_mut().find(|s| s.id == id) {
                        s.done = true;
                        self.stream_goes_on(id);
                    }
                }
                News::Got { id, file } => {
                    self.loader.streams.retain(|s| s.id != id || s.doc.is_some());
                    if let Some(what) = self.loader.asked.remove(&id) {
                        self.loader.arrived.push_back((what, file));
                    }
                }
                News::Due(doc) => {
                    for r in self.loader.readings.iter_mut().filter(|r| r.doc == doc && r.due.is_some()) {
                        r.due = Some(true);
                    }
                }
                News::Sheet(doc, more) => {
                    let n = self.loader.sheets.entry(doc).or_default();
                    *n = if more { *n + 1 } else { n.saturating_sub(1) };
                }
                News::Hold(doc) => *self.loader.holds.entry(doc).or_default() += 1,
                News::LetGo(doc) => {
                    if let Some(n) = self.loader.holds.get_mut(&doc) {
                        *n = n.saturating_sub(1);
                    }
                }
                News::Import { id, url, kind } => {
                    if let Some(window) = self.engine().import_global(id) {
                        // Style sheets are only for windows.
                        if kind == 5 && self.loader.worker_globals.contains(&window) {
                            self.import_done(id, false, None);
                            continue;
                        }
                        // A service worker has only what it has imported at its beginning.
                        if self.loader.worker_globals.contains(&window) && self.hook("importStops", &[V::JsObject(window)]) == V::Bool(true) {
                            self.import_done(id, false, None);
                            continue;
                        }
                        let by = self.engine().import_referrer(id).to_string();
                        if by.starts_with("http") && !self.loader.known.contains_key(&(window, url.clone(), kind)) {
                            self.loader.importers.insert((window, url.clone(), kind), by);
                        }
                        let hash = self.engine().host_mut().expected(window, &url).into();
                        self.want_graph(Owner::Import(id), window, (window, url, kind), hash);
                    }
                }
            }
        }
    }

    /// The parser of `doc` has something new to read.
    pub(crate) fn loader_goes_on(&mut self, doc: Node) {
        for r in self.loader.readings.iter_mut().filter(|r| r.doc == doc) {
            r.hungry = false;
        }
    }

    /// Something has come for a stream: its beginning is opened when we can know its encoding, the rest goes to its parser.
    fn stream_goes_on(&mut self, id: u32) {
        let Some(i) = self.loader.streams.iter().position(|s| s.id == id) else { return };
        let s = &mut self.loader.streams[i];
        let Some(doc) = s.doc else {
            if !s.ready && (s.done || s.bytes.len() >= 1024 && s.enough() || s.bytes.len() > 2 && encoding::find(&s.bytes, &s.charset, false).0.is_some()) {
                s.ready = true;
                let what = What::Stream(id, s.parent);
                self.loader.arrived.push_back((what, None));
            }
            return;
        };
        let mut t = String::new();
        let n = encoding::decode_part(s.encoding, &s.bytes, false, s.done, &mut s.mode, &mut t).unwrap_or(s.bytes.len());
        s.bytes.drain(..n);
        let done = s.done;
        if let Some(w) = &mut s.whole {
            w.push_str(&t);
            t = if done { core::mem::take(w) } else { String::new() };
            if done {
                self.page_mut().open_document(doc, &t);
                self.loader_goes_on(doc);
            }
            t.clear();
        } else if done || !t.is_empty() {
            self.page_mut().parser_feed(doc, &t, done);
            self.loader_goes_on(doc);
        }
        if done {
            self.loader.streams.retain(|s| s.id != id);
        }
    }

    fn stop(&mut self, doc: Node, window: Option<u32>) {
        if let Some(w) = window {
            self.engine().host_mut().maps.remove(&w);
        }
        let l = &mut self.loader;
        l.streams.retain(|s| s.doc != Some(doc) && s.parent != doc);
        l.readings.retain(|r| r.doc != doc);
        l.holds.remove(&doc);
        l.sheets.remove(&doc);
        if let Some(w) = window {
            l.worker_globals.remove(&w);
            l.scripts.retain(|s| s.doc != doc && s.window != w);
            l.known.retain(|k, _| k.0 != w);
            l.importers.retain(|k, _| k.0 != w);
            l.graphs.retain(|g| g.window != w);
            let gone: Vec<u32> = l.asked.iter().filter(|(_, what)| matches!(what, What::Module(k) if k.0 == w) || matches!(what, What::Frame(_, p) if *p == doc)).map(|(id, _)| *id).collect();
            for id in gone {
                l.asked.remove(&id);
            }
            l.arrived.retain(|(what, _)| !matches!(what, What::Module(k) if k.0 == w));
        } else {
            l.scripts.retain(|s| s.doc != doc || !matches!(s.how, How::Block | How::Defer));
        }
    }

    /// Asks for an address; the answer goes through `arrived`, maybe at once.
    fn ask(&mut self, what: What, url: String) {
        if is_local(&url) {
            let tag = if let What::Module(key) = &what { self.tag_of(key) } else { 0 };
            let allowed = match self.bring_args(&what) {
                Some((kind, a, b, el)) => self.hook("mayBring", &[V::String(kind.into()), V::String(url.clone()), a, b, el, V::Number(tag as f64)]) != V::Bool(false),
                None => true,
            };
            let r = if allowed { self.engine().host_mut().load(&url) } else { None };
            self.loader.arrived.push_back((what, r));
            return;
        }
        self.loader.count += 1;
        let id = self.loader.count;
        if self.page().requests_all() {
            // The rules of requests are the prelude's: it asks the page engine, follows redirects, and gives the file back.
            let Some((kind, a, b, el)) = self.bring_args(&what) else { return };
            let tag = if let What::Module(key) = &what { self.tag_of(key) } else { 0 };
            let by = if let What::Module(key) = &what { self.loader.importers.remove(key) } else { None };
            self.loader.asked.insert(id, what);
            self.hook("bring", &[V::Number(id as f64), V::String(kind.into()), V::String(url), a, b, el, V::Number(tag as f64), by.map_or(V::Null, V::String)]);
            return;
        }
        if self.page_mut().load_later(id, &url) {
            self.loader.asked.insert(id, what);
        } else {
            let r = self.page_mut().load(&url);
            self.loader.arrived.push_back((what, r));
        }
    }

    fn script_tag(&mut self, el: Node) -> u32 {
        if let V::Number(n) = self.hook("scriptTag", &[V::Number(el as f64)]) { n as u32 } else { 0 }
    }

    /// The tag of the script in whose name a module is brought.
    fn tag_of(&mut self, key: &Key) -> u32 {
        let Some(owner) = self.loader.graphs.iter().find(|g| g.seen.contains(key)).map(|g| g.owner) else { return 0 };
        match owner {
            Owner::Script(s) => self.loader.scripts.iter().find(|x| x.id == s).map_or(0, |x| x.tag),
            Owner::Import(id) => self.engine().import_tag(id),
            Owner::Worker(_) => 0,
        }
    }

    /// What the prelude has to know about a file: its kind; for modules their window and kind, for frames their number; the
    /// script element that asks for it. `None` = its script is gone.
    fn bring_args(&self, what: &What) -> Option<(&'static str, V, V, V)> {
        let l = &self.loader;
        let el = |n: Option<Node>| n.map_or(V::Null, |n| V::Number(n as f64));
        let of = |s: u32| l.scripts.iter().find(|x| x.id == s).map(|x| x.el);
        Some(match what {
            What::Script(s) => ("script", V::Null, V::Null, el(Some(of(*s)?))),
            What::Module(key) => {
                let mine = || l.graphs.iter().filter(|g| g.seen.contains(key));
                let by = if mine().any(|g| matches!(g.owner, Owner::Worker(_))) { V::Bool(true) } else { el(mine().find_map(|g| if let Owner::Script(s) = g.owner { of(s) } else { None })) };
                ("module", V::JsObject(key.0), V::Number(key.2 as f64), by)
            }
            What::Frame(token, _) | What::Stream(token, _) => ("frame", V::Number(*token as f64), V::Null, V::Null),
        })
    }

    fn arrive(&mut self, what: What, r: Option<Resource>) {
        match what {
            What::Script(id) => {
                let Some(s) = self.loader.scripts.iter().find(|s| s.id == id) else { return };
                let good = r.filter(|r| !never_script(&r.content_type) && intact(&s.integrity, &r.body));
                if good.is_none() {
                    let line = format!("script not found: {}", s.url);
                    self.page_mut().log(&line);
                }
                match good {
                    Some(r) => {
                        if !r.url.is_empty() {
                            if let Some(s) = self.loader.scripts.iter_mut().find(|s| s.id == id) {
                                s.url = r.url;
                            }
                        }
                        self.script_done(id, Body::Text(without_bom(r.body)))
                    }
                    None => self.script_done(id, Body::Gone),
                }
            }
            What::Module(key) => {
                if !matches!(self.loader.known.get(&key), Some(Known::Coming)) {
                    return;
                }
                let mut good = r.filter(|r| right_kind(key.2, &r.content_type));
                // The first module of a graph has the hash its element gives; one that is imported, that of the import map.
                let hash: String = self.engine().host_mut().expected(key.0, &key.1).into();
                let mut wrong: Vec<Owner> = Vec::new();
                if let Some(r) = &good {
                    let imported = intact(&hash, &r.body);
                    let waiting = || self.loader.graphs.iter().filter(|g| g.missing.contains(&key));
                    wrong = waiting().filter(|g| if g.root.as_ref() == Some(&key) { !intact(&g.integrity, &r.body) } else { !imported }).map(|g| g.owner).collect();
                    if !wrong.is_empty() && wrong.len() == waiting().count() {
                        good = None;
                    }
                }
                // The module is known by the address it was asked for; what it imports goes by the one it came from.
                let tag = self.tag_of(&key);
                self.engine().set_script_tag(tag);
                let at = good.and_then(|r| {
                    let at = self.engine().module_add(key.0, &key.1, &r.url, key.2, &without_bom(r.body), true).ok()?;
                    self.loader.places.insert(at, if r.url.is_empty() { key.1.clone() } else { r.url });
                    Some(at)
                });
                self.engine().set_script_tag(0);
                match at {
                    Some(at) => {
                        self.loader.known.insert(key.clone(), Known::Here(at));
                    }
                    None => {
                        let line = format!("module not found: {}", key.1);
                        self.page_mut().log(&line);
                        // The next one who asks tries again.
                        self.loader.known.remove(&key);
                    }
                }
                let (mut hit, rest): (Vec<_>, Vec<_>) = core::mem::take(&mut self.loader.graphs).into_iter().partition(|g| g.missing.contains(&key));
                self.loader.graphs = rest;
                for g in &mut hit {
                    g.missing.remove(&key);
                }
                for mut g in hit {
                    match at {
                        Some(_) if wrong.contains(&g.owner) => self.graph_done(g, false),
                        Some(at) => {
                            if g.root.as_ref() == Some(&key) {
                                g.at = Some(at);
                            }
                            self.grow(g, at);
                        }
                        None => self.graph_done(g, false),
                    }
                }
            }
            What::Stream(id, parent) => {
                let Some(i) = self.loader.streams.iter().position(|s| s.id == id) else { return };
                let s = &mut self.loader.streams[i];
                let (said, skip) = encoding::find(&s.bytes, &s.charset, true);
                s.encoding = said.or_else(|| encoding::known(&s.or)).unwrap_or_else(|| crate::ghicit::guess(&s.bytes, crate::url::Url::parse(&s.url, None).map_or(String::new(), |u| u.host.unwrap_or_default()).as_str()));
                s.bytes.drain(..skip);
                let (token, url, name) = (s.token, s.url.clone(), s.encoding);
                let doc = match self.hook("frameOpen", &[V::Number(token as f64), V::Bool(true), V::String("text/html".into()), V::String(url), V::String(name.into())]) {
                    V::Number(doc) => doc as Node,
                    _ => {
                        self.loader.streams.retain(|s| s.id != id);
                        return;
                    }
                };
                // (With a page engine that reads only whole texts, the reading begins at the end.)
                let parts = self.page_mut().open_part(doc, "");
                self.loader.readings.push(Reading { doc, parent: Some(parent), stage: Stage::Parse, blocked: None, ready: None, hungry: true, looked: String::new(), written: false, due: None });
                if let Some(s) = self.loader.streams.iter_mut().find(|s| s.id == id) {
                    s.doc = Some(doc);
                    s.whole = (!parts).then(String::new);
                }
                self.stream_goes_on(id);
            }
            What::Frame(token, parent) => {
                let ok = r.is_some();
                let r = r.unwrap_or(Resource { url: String::new(), content_type: "text/html".into(), body: String::new() });
                let V::Number(doc) = self.hook("frameOpen", &[V::Number(token as f64), V::Bool(ok), V::String(r.content_type.clone()), V::String(r.url)]) else { return };
                let doc = doc as Node;
                let plain = !self.page().is_html_document(doc) || r.content_type.is_empty() || r.content_type == "text/html";
                // A picture or a film alone in a frame: a page with only that in it.
                let shown = if ok && !plain { media_page(&r.content_type, match self.hook("pageUrl", &[V::Number(doc as f64)]) { V::String(u) => u, _ => String::new() }) } else { None };
                let body = if plain { r.body } else if let Some(page) = shown { page } else { format!("<pre>{}</pre>", r.body.replace('&', "&amp;").replace('<', "&lt;")) };
                if !plain {
                    self.loader.made.push(doc);
                }
                self.page_mut().open_document(doc, &body);
                self.loader.readings.push(Reading { doc, parent: Some(parent), stage: Stage::Parse, blocked: None, ready: None, hungry: false, looked: String::new(), written: false, due: None });
            }
        }
    }

    fn script_done(&mut self, id: u32, body: Body) {
        let l = &mut self.loader;
        l.stamps += 1;
        let stamp = l.stamps;
        if let Some(s) = l.scripts.iter_mut().find(|s| s.id == id) {
            s.body = body;
            s.stamp = stamp;
        }
    }

    // ---- modules

    /// Brings the module `key` with all that it imports.
    fn want_graph(&mut self, owner: Owner, window: u32, key: Key, integrity: String) {
        match self.loader.known.get(&key) {
            Some(Known::Here(at)) => {
                let at = *at;
                self.start_graph(owner, window, Some(key), Some(at), integrity);
            }
            Some(Known::Coming) => self.start_graph(owner, window, Some(key), None, integrity),
            None => {
                self.loader.known.insert(key.clone(), Known::Coming);
                let (kind, url) = (What::Module(key.clone()), key.1.clone());
                self.start_graph(owner, window, Some(key), None, integrity);
                self.ask(kind, url);
            }
        }
    }

    /// `at` = the first module is already here.
    fn start_graph(&mut self, owner: Owner, window: u32, root: Option<Key>, at: Option<usize>, integrity: String) {
        let mut g = Graph { owner, window, at, seen: BTreeSet::new(), missing: BTreeSet::new(), root: root.clone(), integrity };
        g.seen.extend(root.clone());
        match at {
            Some(at) => self.grow(g, at),
            None => {
                g.missing.extend(root);
                self.loader.graphs.push(g);
            }
        }
    }

    /// Module `at` of the graph is here: what does it need?
    fn grow(&mut self, mut g: Graph, at: usize) {
        let (mut todo, mut asks) = (alloc::vec![at], Vec::new());
        while let Some(m) = todo.pop() {
            for (url, kind) in self.engine().module_wants(g.window, m) {
                let key = (g.window, url, kind);
                if !g.seen.insert(key.clone()) {
                    continue;
                }
                match self.loader.known.get(&key) {
                    Some(Known::Here(k)) => todo.push(*k),
                    Some(Known::Coming) => {
                        g.missing.insert(key);
                    }
                    None => {
                        self.loader.known.insert(key.clone(), Known::Coming);
                        g.missing.insert(key.clone());
                        if let Some(by) = self.loader.places.get(&m) {
                            self.loader.importers.insert(key.clone(), by.clone());
                        }
                        asks.push(key);
                    }
                }
            }
        }
        if g.missing.is_empty() {
            return self.graph_done(g, true);
        }
        // (First it takes its place: who asks for a file is found there.)
        self.loader.graphs.push(g);
        for key in asks {
            let url = key.1.clone();
            self.ask(What::Module(key), url);
        }
    }

    fn graph_done(&mut self, g: Graph, ok: bool) {
        match (g.owner, g.at) {
            (Owner::Script(id), Some(at)) if ok => self.script_done(id, Body::Module(at)),
            (Owner::Script(id), _) => self.script_done(id, Body::Gone),
            (Owner::Import(id), _) => {
                let url = g.root.map(|k| k.1);
                self.import_done(id, ok, url);
            }
            (Owner::Worker(w), at) => {
                // One wrong module anywhere and the worker does not begin.
                let all: Vec<usize> = g.seen.iter().filter_map(|k| if let Some(Known::Here(m)) = self.loader.known.get(k) { Some(*m) } else { None }).collect();
                let wrong = all.into_iter().any(|m| self.engine().module_broken(m));
                self.worker_goes(w, at.filter(|_| ok && !wrong));
            }
        }
    }

    fn import_done(&mut self, id: u32, ok: bool, url: Option<String>) {
        self.engine().new_task();
        let (window, from) = (self.engine().import_global(id), self.work(0.0));
        if let Err(e) = self.engine().import_arrived(id, ok) {
            self.page_mut().log(&describe(&e));
        }
        // (Nothing else waits before it: a task begins here.)
        if let Err(e) = self.engine().run_first_job() {
            self.page_mut().log(&describe(&e));
        }
        match (window, from, url) {
            (Some(w), V::Number(at), Some(url)) if at != 0.0 => {
                self.hook("moduleRan", &[V::Number(at), V::String(url), V::JsObject(w)]);
            }
            _ => {
                self.work(1.0);
            }
        }
        self.jobs();
    }

    /// Brings all that a module worker imports, then runs it.
    pub(crate) fn start_worker_graph(&mut self, global: u32, url: &str, text: &str) {
        match self.engine().module_add(global, url, "", 0, text, false) {
            Ok(at) => {
                self.loader.places.insert(at, url.into());
                self.start_graph(Owner::Worker(global), global, None, Some(at), String::new());
            }
            Err(_) => self.worker_goes(global, None),
        }
    }

    fn worker_goes(&mut self, global: u32, at: Option<usize>) {
        let at = at.filter(|at| !self.engine().module_broken(*at));
        self.engine().new_task();
        if self.hook("workerGoes", &[V::JsObject(global), V::Bool(at.is_some())]) != V::Bool(true) {
            return;
        }
        let Some(at) = at else { return };
        self.engine().new_task();
        match self.engine().module_run(global, at) {
            Ok(Some(promise)) => {
                self.hook("moduleWaits", &[V::JsObject(promise), V::JsObject(global)]);
            }
            Ok(None) => {}
            Err(e) => {
                // The error is reported to the worker.
                let _ = self.finish(Err(e), None);
            }
        }
        self.jobs();
        self.engine().new_task();
        self.hook("workerStarted", &[]);
    }

    // ---- scripts

    /// The next script that runs as soon as it can, if one has arrived.
    fn next_script(&self) -> Option<u32> {
        let mut waits: Vec<Node> = Vec::new();
        let mut best: Option<&Script> = None;
        for s in &self.loader.scripts {
            match s.how {
                How::Order if waits.contains(&s.doc) => continue,
                How::Order => waits.push(s.doc),
                How::Async => {}
                How::Block | How::Defer => continue,
            }
            if !matches!(s.body, Body::Coming) && best.is_none_or(|b| s.stamp < b.stamp) {
                best = Some(s);
            }
        }
        best.map(|s| s.id)
    }

    /// Runs a script whose turn it is ("execute the script element").
    fn run_waiting(&mut self, id: u32, parser: bool) {
        let Some(i) = self.loader.scripts.iter().position(|s| s.id == id) else { return };
        let s = self.loader.scripts.remove(i);
        let el = V::Number(s.el as f64);
        self.engine().new_task();
        if matches!(s.body, Body::Gone | Body::Coming) {
            self.hook("scriptFailed", &[el, V::Number(s.doc as f64), V::Bool(parser)]);
            return;
        }
        let module = matches!(s.body, Body::Module(_));
        if self.hook("scriptStart", &[el.clone(), V::Number(s.doc as f64), V::Bool(module), V::Bool(s.external), V::Bool(parser), V::String(s.url.clone())]) != V::Bool(true) {
            return;
        }
        self.engine().new_task();
        let r = match s.body {
            Body::Module(at) => match self.engine().module_run(s.window, at) {
                Ok(Some(promise)) => {
                    self.hook("moduleWaits", &[V::JsObject(promise), V::JsObject(s.window)]);
                    Ok(())
                }
                Ok(None) => Ok(()),
                Err(e) => {
                    // The promise jobs of the module come before the report of its error.
                    let value = self.engine().take_thrown();
                    let object = if let Some(V::JsObject(o)) = value { Some(o) } else { None };
                    if let Some(o) = object {
                        self.engine().keep_alive(o);
                    }
                    self.jobs();
                    self.report(&e, value, Some(s.el));
                    if let Some(o) = object {
                        self.engine().let_go(o);
                    }
                    Ok(())
                }
            },
            Body::Text(t) => {
                self.engine().set_script_tag(s.tag);
                self.engine().eval_script_in(s.window, &t, &s.url, 1)
            }
            _ => Ok(()),
        };
        // The error is already reported to the page.
        let _ = self.finish(r, Some(s.el));
        self.hook("scriptEnd", &[el, V::Bool(s.external)]);
    }

    /// Runs the inline script that the parser has stopped at.
    fn run_inline(&mut self, n: Node, text: &str) {
        let el = V::Number(n as f64);
        let V::JsObject(window) = self.hook("scriptWindow", core::slice::from_ref(&el)) else { return };
        let doc = self.page().owner_document(n);
        let V::String(url) = self.hook("pageUrl", &[V::Number(doc as f64)]) else { return };
        if self.hook("scriptStart", &[el.clone(), V::Number(doc as f64), V::Bool(false), V::Bool(false), V::Bool(true)]) != V::Bool(true) {
            return;
        }
        self.engine().new_task();
        let (line, tag) = (self.page().script_line(n), self.script_tag(n));
        self.engine().set_script_tag(tag);
        let r: Result<(), JsError> = self.engine().eval_script_in(window, text, &url, line);
        let _ = self.finish(r, Some(n));
        self.hook("scriptEnd", &[el, V::Bool(false)]);
    }

    // ---- documents

    /// Goes on with a document; false = it has to wait.
    fn advance(&mut self, i: usize) -> bool {
        let Some(r) = self.loader.readings.get(i) else { return false };
        let (doc, stage, written) = (r.doc, r.stage, r.written);
        let id = V::Number(doc as f64);
        match stage {
            Stage::Parse => {
                let waits = self.loader.sheets.get(&doc).is_some_and(|n| *n > 0) || r.blocked.is_some_and(|s| self.loader.scripts.iter().any(|x| x.id == s && matches!(x.body, Body::Coming)));
                if (r.blocked.is_some() || r.ready.is_some()) && waits {
                    self.look_ahead(i);
                }
                let r = &self.loader.readings[i];
                if (r.blocked.is_some() || r.ready.is_some()) && self.loader.sheets.get(&doc).is_some_and(|n| *n > 0) {
                    return false;
                }
                if let Some((n, text)) = self.loader.readings[i].ready.take() {
                    // (One that was taken to another document meanwhile does not run.)
                    if self.page().owner_document(n) == doc {
                        self.run_inline(n, &text);
                    }
                    return true;
                }
                if let Some(s) = self.loader.readings[i].blocked {
                    if self.loader.scripts.iter().any(|x| x.id == s && matches!(x.body, Body::Coming)) {
                        return false;
                    }
                    self.loader.readings[i].blocked = None;
                    self.run_waiting(s, true);
                    if written {
                        self.take_news();
                        if self.loader.readings.iter().any(|r| r.doc == doc && r.blocked.is_none()) {
                            self.loader.readings.retain(|r| r.doc != doc);
                            self.engine().new_task();
                            self.hook("goOnWriting", &[id]);
                        }
                    }
                    return true;
                }
                if written {
                    return false;
                }
                if self.loader.readings[i].hungry {
                    return false;
                }
                let stop = self.page_mut().parser_resume(doc);
                // `<template for>`: only the page's own work comes between two pieces, its jobs wait.
                self.loader.patching = matches!(stop, ParserStop::Script(n) if self.page().local_name(n) == "template");
                self.parsed();
                match stop {
                    ParserStop::More => {
                        if let Some(r) = self.loader.readings.iter_mut().find(|r| r.doc == doc) {
                            r.hungry = true;
                        }
                    }
                    ParserStop::End => {
                        if let Some(i) = self.loader.made.iter().position(|d| *d == doc) {
                            self.loader.made.swap_remove(i);
                            self.page_mut().set_quirks(doc, false);
                        }
                        if self.loader.declared {
                            self.loader.declared = self.hook("parsed", &[V::List(Vec::new()), V::Bool(true)]) == V::Bool(true);
                        }
                        self.stage(doc, Stage::Defer);
                        self.engine().new_task();
                        self.hook("state", &[id, V::String("interactive".into())]);
                    }
                    ParserStop::Script(n) if core::mem::take(&mut self.loader.patching) => {
                        self.engine().new_task();
                        self.hook_alone("prepare", &[V::Number(n as f64), id]);
                    }
                    ParserStop::Script(n) => {
                        self.engine().new_task();
                        if self.hook("prepare", &[V::Number(n as f64), id]) == V::Bool(true) {
                            // (What it says now is what runs, even if it changes while it waits.)
                            let mut t = String::new();
                            let mut c = self.page().first_child(n);
                            while let Some(x) = c {
                                if matches!(self.page().kind(x), Some(NodeKind::Text | NodeKind::CData)) {
                                    t.push_str(self.page().data(x));
                                }
                                c = self.page().next_sibling(x);
                            }
                            if let Some(r) = self.loader.readings.iter_mut().find(|r| r.doc == doc) {
                                r.ready = Some((n, t));
                            }
                        }
                    }
                }
                true
            }
            Stage::Defer => {
                match self.loader.scripts.iter().find(|s| s.doc == doc && s.how == How::Defer).map(|s| (s.id, matches!(s.body, Body::Coming))) {
                    Some((_, true)) => return false,
                    // (They may ask how things look.)
                    Some(_) if self.loader.sheets.get(&doc).is_some_and(|n| *n > 0) => return false,
                    Some((s, false)) => self.run_waiting(s, false),
                    None => {
                        self.stage(doc, Stage::Wait);
                        self.engine().new_task();
                        self.hook("state", &[id, V::String("loaded".into())]);
                    }
                }
                true
            }
            Stage::Wait => {
                let l = &self.loader;
                let frame = |w: &What| matches!(w, What::Frame(_, p) | What::Stream(_, p) if *p == doc);
                if l.telling > 0 || l.scripts.iter().any(|s| s.doc == doc) || l.readings.iter().any(|r| r.parent == Some(doc)) || l.asked.values().any(frame) || l.arrived.iter().any(|a| frame(&a.0)) || l.streams.iter().any(|s| s.parent == doc && s.doc.is_none()) || l.workers > 0 || l.graphs.iter().any(|g| matches!(g.owner, Owner::Worker(_))) || l.holds.get(&doc).is_some_and(|n| *n > 0) {
                    return false;
                }
                // What other pages were told before comes first.
                match self.loader.readings[i].due {
                    Some(true) => {}
                    Some(false) => return false,
                    None => {
                        self.loader.readings[i].due = Some(false);
                        self.hook("loadSoon", &[id]);
                        return true;
                    }
                }
                self.loader.readings.retain(|r| r.doc != doc);
                self.loader.holds.remove(&doc);
                self.loader.sheets.remove(&doc);
                self.engine().new_task();
                self.hook("state", &[id.clone(), V::String("complete".into())]);
                // (Also for a frame whose page was written by a script.)
                self.engine().new_task();
                self.hook("frameLoaded", &[id]);
                true
            }
        }
    }

    /// The parser has to wait: meanwhile the files named in the text that follows are asked for.
    fn look_ahead(&mut self, i: usize) {
        if !self.page().requests_all() {
            return;
        }
        let doc = self.loader.readings[i].doc;
        let Some(rest) = self.page().parser_rest(doc) else { return };
        // (What was looked at already is not looked at again.)
        if rest.is_empty() || self.loader.readings[i].looked.ends_with(&rest) {
            return;
        }
        let found = crate::html::ahead(&rest);
        self.loader.readings[i].looked = rest;
        if !found.iter().any(|f| !matches!(f.0.as_str(), "base" | "meta" | "picture" | "/picture")) {
            return;
        }
        let list = found.into_iter().map(|(name, attrs)| V::List(core::iter::once(name).chain(attrs.into_iter().flat_map(|(k, v)| [k, v])).map(V::String).collect())).collect();
        self.hook("ahead", &[V::Number(doc as f64), V::List(list)]);
    }

    fn stage(&mut self, doc: Node, stage: Stage) {
        if let Some(r) = self.loader.readings.iter_mut().find(|r| r.doc == doc) {
            r.stage = stage;
        }
    }

    /// Tells the prelude about the new nodes it has to do something for.
    fn parsed(&mut self) {
        self.engine().host_mut().work.changed = true;
        let new = self.engine().host_mut().new_nodes();
        if !new.is_empty() || self.loader.declared {
            let new = new.into_iter().map(|n| V::Number(n as f64)).collect();
            let new = [V::List(new)];
            self.loader.declared = V::Bool(true) == if self.loader.patching { self.hook_alone("parsed", &new) } else { self.hook("parsed", &new) };
        }
    }
}

/// The page that shows a picture, a film or a sound on its own (HTML 7.5.4, "media documents"); `None` = it is something else.
fn media_page(kind: &str, url: String) -> Option<String> {
    let (what, _) = kind.split_once('/')?;
    let tag = match what {
        "image" => "img",
        "video" => "video controls autoplay name=\"media\"",
        "audio" => "audio controls autoplay name=\"media\"",
        _ => return None,
    };
    let url = url.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
    Some(format!("<html><head><meta name=\"viewport\" content=\"width=device-width\"></head><body style=\"margin: 0\"><{tag} src=\"{url}\"></body></html>"))
}

fn without_bom(t: String) -> String {
    match t.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => t,
    }
}

/// Media types that are never run as a script, whatever the page says (Fetch, "should response be blocked due to its
/// MIME type").
fn never_script(t: &str) -> bool {
    t.starts_with("image/") || t.starts_with("audio/") || t.starts_with("video/") || t == "text/csv"
}

/// Modules are strict about their type. An empty one = the page engine does not know it.
fn right_kind(kind: u8, t: &str) -> bool {
    const JS: &[&str] = &[
        "application/ecmascript", "application/javascript", "application/x-ecmascript", "application/x-javascript", "text/ecmascript", "text/javascript", "text/javascript1.0", "text/javascript1.1", "text/javascript1.2",
        "text/javascript1.3", "text/javascript1.4", "text/javascript1.5", "text/jscript", "text/livescript", "text/x-ecmascript", "text/x-javascript",
    ];
    match kind {
        _ if t.is_empty() => true,
        0 => JS.contains(&t),
        1 => t == "application/json" || t == "text/json" || t.ends_with("+json"),
        5 => t == "text/css",
        _ => true,
    }
}

/// Subresource Integrity (3.3): does the text have one of the strongest of these hashes? Nothing known = yes.
pub(crate) fn intact(integrity: &str, body: &str) -> bool {
    let mut best: (u8, Vec<&str>) = (0, Vec::new());
    for one in integrity.split_ascii_whitespace() {
        let Some((name, hash)) = one.split('?').next().and_then(|h| h.split_once('-')) else { continue };
        let rank = match name.to_ascii_lowercase().as_str() {
            "sha256" => 1,
            "sha384" => 2,
            "sha512" => 3,
            _ => continue,
        };
        // (What is not base64 is not a hash.)
        if hash.trim_end_matches('=').is_empty() || !hash.trim_end_matches('=').bytes().all(|c| c.is_ascii_alphanumeric() || b"+/-_".contains(&c)) {
            continue;
        }
        if rank > best.0 {
            best = (rank, Vec::new());
        }
        if rank == best.0 {
            best.1.push(hash);
        }
    }
    if best.1.is_empty() {
        return true;
    }
    // The page engine gives text: if the file began with a byte order mark, the hash counts it too.
    [String::new(), "\u{feff}".to_string()].iter().any(|bom| {
        let have = sha2::hash([256, 256, 384, 512][best.0 as usize], format!("{bom}{body}").as_bytes());
        best.1.iter().any(|h| unbase64(h) == have)
    })
}

/// The bytes of a base64 text, up to the first character that is none.
fn unbase64(t: &str) -> Vec<u8> {
    let (mut out, mut bits, mut n) = (Vec::new(), 0u32, 0);
    for c in t.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => break,
        };
        bits = (bits << 6 | v as u32) & 0xff_ffff;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    out
}
