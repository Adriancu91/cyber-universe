// Documents (DOM 4.5), DOMImplementation, DOMParser, XMLSerializer, NodeIterator, TreeWalker.

function initDocument(s, id) {
  const html = hIsHtml(id);
  s.contentType = html ? 'text/html' : 'application/xml';
  s.url = 'about:blank';
  s.charset = 'UTF-8';
  s.readyState = 'complete';
  s.view = null;
}
/** A document as plain parts: its state always has `id`. */
function D(o) { const s = S(o); if (s.k !== DOCUMENT) throw new TypeError('Illegal invocation'); return s; }
function baseUrl(doc) {
  const own = doc.fallbackBase ?? doc.url;
  // (Asked for at every `a.href`: the whole tree is looked through only when a node has come or gone.)
  const now = X.version - X.attrs;
  if (doc.basesAt !== now) { doc.bases = hByTag(doc.id, 'base', HTML, true); doc.basesAt = now; }
  for (const id of doc.bases) { const h = hAttr(id, 'href'); if (h !== null) { const u = hResolve(h, own); return u === null || /^(?:data|javascript):/.test(u) || (X.policed && baseStops(doc, u)) ? own : u; } }
  // (A copy of a document without a <base> has the address that the first one had then.)
  return (doc.bases.length === 0 && doc.copiedBase) || own;
}
/** The elements that a document has as properties of its own (HTML 3.1.6): by name, some by `id` too. Like the other
 *  engines try to, we do not let them hide what a document always has (`document.forms`). */
const DOCUMENT_NAMES = new Set(['embed', 'form', 'iframe', 'img', 'object']);
function namedIds(d, k) {
  if (k === '') return [];
  if (d.namedAt !== X.version) { d.namedAt = X.version; d.namedIds = new Map(); }
  let l = d.namedIds.get(k);
  if (l === undefined) {
    l = hNamed(d.id, k).filter((id) => { const n = hName(id); return n[0] === HTML && DOCUMENT_NAMES.has(n[2]) && (hAttr(id, 'name') === k || n[2] === 'object' || (n[2] === 'img' && hAttr(id, 'name'))); });
    d.namedIds.set(k, l);
  }
  return l;
}
function namedOnDocument(d, k) {
  const l = namedIds(d, k);
  if (l.length === 0) return undefined;
  if (l.length > 1) {
    const lists = (d.namedLists ??= new Map());
    let c = lists.get(k);
    if (c === undefined) lists.set(k, (c = collection(() => namedIds(d, k).slice())));
    return c;
  }
  const s = S(wrap(l[0]));
  return s.local === 'iframe' && s.frame ? contentWindow(s) : s.self;
}
/** Asked only for what the document and its prototypes do not have (`tail`). */
const namedHandler = {
  get(t, k) { return typeof k === 'string' ? namedOnDocument(S(t), k) : undefined; },
  has(t, k) { return typeof k === 'string' && namedIds(S(t), k).length > 0; },
  getOwnPropertyDescriptor(t, k) { const v = typeof k === 'string' ? namedOnDocument(S(t), k) : undefined; return v === undefined ? undefined : { value: v, writable: false, enumerable: false, configurable: true }; },
  ownKeys(t) {
    const out = new Set();
    for (const id of hElements(S(t).id)) {
      const [ns, , local] = hName(id);
      if (ns !== HTML || !DOCUMENT_NAMES.has(local)) continue;
      const name = hAttr(id, 'name');
      if (local === 'object' || (local === 'img' && name)) { const i = hAttr(id, 'id'); if (i) out.add(i); }
      if (name) out.add(name);
    }
    return Array.from(out);
  },
};
/** The address `u` as document `d` means it: its query in the encoding of the page. */
const docResolve = (u, d) => hResolve(u, baseUrl(d), d.charset);
const firstOf = (id, name) => { for (const c of elementChildren(id)) { const n = hName(c); if (n[0] === HTML && n[2] === name) return c; } return null; };
const rootElement = (s) => elementChildren(s.id)[0] ?? null;
const htmlElement = (s) => { const r = rootElement(s); if (r === null) return null; const n = hName(r); return n[0] === HTML && n[2] === 'html' ? r : null; };
/** The namespace `createElement` uses. */
const defaultNs = (s) => (hIsHtml(s.id) || s.contentType === 'application/xhtml+xml' ? HTML : null);

/** Names already checked by createElement, with their lower case. */
const tagNames = new Map();
class Document extends Node {
  constructor() {
    const id = newDoc(false), s = { k: DOCUMENT };
    initDocument(s, id);
    s.originOf = S(document);
    const o = oCreate(new.target.prototype);
    oDefine(o, 'location', locationOfDocument);
    return adoptWrapper(id, o, s);
  }
  get implementation() { const s = D(this); return (s.impl ??= brand(oCreate(DOMImplementation.prototype), { doc: s })); }
  get URL() { return D(this).url; }
  get documentURI() { return D(this).url; }
  get compatMode() { return hQuirks(D(this).id) ? 'BackCompat' : 'CSS1Compat'; }
  get characterSet() { return D(this).charset; }
  get charset() { return D(this).charset; }
  get inputEncoding() { return D(this).charset; }
  get contentType() { return D(this).contentType; }
  get customElementRegistry() { const r = registryOf(D(this)); return r ? registryObject(r) : null; }
  get doctype() { for (const c of hChildren(D(this).id)) if (hKind(c) === DOCTYPE) return wrap(c); return null; }
  get documentElement() { return wrap(rootElement(D(this))); }
  getElementsByTagName(name) { if (arguments.length < 1) few(1, arguments.length); return byTagName(D(this), str(name)); }
  getElementsByTagNameNS(ns, local) { if (arguments.length < 2) few(2, arguments.length); return byTagNameNS(D(this), nsArg(ns), str(local)); }
  getElementsByClassName(names) { if (arguments.length < 1) few(1, arguments.length); return byClassName(D(this), str(names)); }
  getElementById(id) { if (arguments.length < 1) few(1, arguments.length); const i = str(id); return i === '' ? null : firstById(D(this), i); }
  createElement(name, options) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = D(this);
    let n = str(name);
    const html = (s.html ??= hIsHtml(s.id)), known = html ? tagNames.get(n) : undefined;
    if (known !== undefined) n = known; else {
      if (!validElementName(n)) fail('InvalidCharacterError', `The tag name provided ('${n}') is not a valid name.`);
      if (html) { const l = lower(n); if (tagNames.size < 1000) tagNames.set(n, l); n = l; }
    }
    const is = typeof options === 'object' && options !== null && options.is !== undefined ? str(options.is) : null;
    const reg = typeof options === 'object' && options !== null ? registryOption(options, s) : undefined;
    if (is !== null && reg !== undefined) fail('NotSupportedError', '`is` is only for the registry of the window');
    return createElementIn(s.id, html ? HTML : defaultNs(s), null, n, is, true, reg).self;
  }
  createElementNS(ns, name, options) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = D(this), [n, prefix, local] = extract(nsArg(ns), str(name), true);
    const is = typeof options === 'object' && options !== null && options.is !== undefined ? str(options.is) : null;
    const reg = typeof options === 'object' && options !== null ? registryOption(options, s) : undefined;
    if (is !== null && reg !== undefined) fail('NotSupportedError', '`is` is only for the registry of the window');
    return createElementIn(s.id, n, prefix, local, is, true, reg).self;
  }
  createDocumentFragment() { return wrap(hCreate(D(this).id, FRAGMENT)); }
  createTextNode(data) { if (arguments.length < 1) few(1, arguments.length); return newText(D(this).id, str(data)).self; }
  createCDATASection(data) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = D(this), d = str(data);
    if (hIsHtml(s.id)) fail('NotSupportedError', 'Only XML documents have CDATA sections');
    if (d.includes(']]>')) fail('InvalidCharacterError', "The text contains ']]>'");
    return wrap(hCreate(s.id, CDATA, d));
  }
  createComment(data) { if (arguments.length < 1) few(1, arguments.length); return wrap(hCreate(D(this).id, COMMENT, str(data))); }
  createProcessingInstruction(target, data) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = D(this), t = str(target), d = str(data);
    if (!hValidName(t)) fail('InvalidCharacterError', `'${t}' is not a valid name`);
    if (d.includes('?>')) fail('InvalidCharacterError', "The text contains '?>'");
    return wrap(hCreate(s.id, PI, t, d));
  }
  importNode(node, options = false) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = D(this), n = nodeArg(node);
    const deep = typeof options === 'object' && options !== null ? !options.selfOnly : !!options;
    if (n.k === DOCUMENT || n.host) fail('NotSupportedError', 'This node cannot be imported');
    const reg = registryOption(options, s);
    if (reg === null) throw new TypeError('not a CustomElementRegistry');
    return cloneNode(n, s.id, deep, reg ?? registryOf(s)).self;
  }
  adoptNode(node) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = D(this), n = nodeArg(node);
    if (n.k === DOCUMENT) fail('NotSupportedError', 'A document cannot be adopted');
    if (n.host) fail('HierarchyRequestError', 'A shadow root cannot be adopted');
    if (n.k === ATTRIBUTE) { if (n.el) dropAttr(n.el, n.ns, n.local); n.doc = this; return node; }
    adoptInto(n, s.id);
    if (X.backup.length) settleReactions();
    return node;
  }
  createAttribute(name) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = D(this), n = str(name);
    if (!validAttrName(n)) fail('InvalidCharacterError', `'${n}' is not a valid attribute name`);
    return newAttr(this, null, null, hIsHtml(s.id) ? lower(n) : n, '');
  }
  createAttributeNS(ns, name) { if (arguments.length < 2) few(2, arguments.length); D(this); const [n, prefix, local] = extract(nsArg(ns), str(name), false); return newAttr(this, n, prefix, local, ''); }
  createEvent(name) {
    if (arguments.length < 1) few(1, arguments.length);
    D(this);
    const X = EVENT_INTERFACES[lower(str(name))];
    if (!X) fail('NotSupportedError', `'${str(name)}' is not a known event interface`);
    let e;
    trustedEvent = true;
    try { e = new X('', {}); } finally { trustedEvent = false; }
    S(e).trusted = false; S(e).initialized = false;
    return e;
  }
  createRange() { const s = D(this); return newRange(s.id, 0, s.id, 0); }
  createNodeIterator(root, whatToShow = 0xffffffff, filter = null) {
    if (arguments.length < 1) few(1, arguments.length);
    D(this);
    const r = nodeArg(root), s = { root: r.self, show: whatToShow >>> 0, filter: filterArg(filter), reference: r.id, before: true, active: false, iterates: true };
    if (r.k !== ATTRIBUTE) trackLive(liveIterators, s);
    return brand(oCreate(NodeIterator.prototype), s);
  }
  createTreeWalker(root, whatToShow = 0xffffffff, filter = null) {
    if (arguments.length < 1) few(1, arguments.length);
    D(this);
    const r = nodeArg(root);
    return brand(oCreate(TreeWalker.prototype), { root: r.self, show: whatToShow >>> 0, filter: filterArg(filter), current: r.self, active: false });
  }
  // HTML's part
  get location() { const s = D(this); return s.view ? location : null; }
  set location(v) { const s = D(this); if (s.view) location.href = v; }
  get domain() { const d = D(this); return domainHolder(d).domain ?? /^[a-z]+:\/\/(\[[^\]]*\]|[^/:?#]*)/i.exec(originOf(d.view || d.originOf ? d : S(document)))?.[1] ?? ''; }
  set domain(v) {
    const d = D(this), t = str(v), host = /^[a-z]+:\/\/(\[[^\]]*\]|[^/:?#]*)/i.exec(originOf(d))?.[1], name = hUrlParse(`http://${t}/`, null)?.[HOSTNAME];
    if (!d.view || d.sandbox || host === undefined || name === undefined || t === '') fail('SecurityError', 'This document cannot change its domain');
    // Only to its own name or to a longer part of it that one owner can have.
    if (name !== host && (!host.endsWith(`.${name}`) || /^[\d.]+$/.test(host) || hSite(`x.${name}`) === `x.${name}`)) fail('SecurityError', `'${t}' is not a part of this site's name`);
    if (d.keyed) return;
    domainHolder(d).domain = name;
    if (X.framed) for (const w of X.windows) if (!S(w).dead) markSite(w);
  }
  get referrer() { const s = D(this); return s.referrer ?? (s.id === 0 ? hReferrer() : ''); }
  get cookie() { const s = cookieDocument(this); return s.view ? cookieText() : ''; }
  set cookie(v) { const s = cookieDocument(this); if (s.view) setCookie(str(v)); }
  get lastModified() { const s = D(this), at = s.modified ? Date.parse(s.modified) : NaN, d = Number.isNaN(at) ? new Date() : new Date(at), p = (n) => `${n}`.padStart(2, '0'); return `${p(d.getMonth() + 1)}/${p(d.getDate())}/${d.getFullYear()} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`; }
  get readyState() { return D(this).readyState; }
  get title() {
    const s = D(this), r = rootElement(s);
    let t = null;
    if (r !== null && hName(r)[0] === SVG && hName(r)[2] === 'svg') t = elementChildren(r).find((c) => hName(c)[0] === SVG && hName(c)[2] === 'title') ?? null;
    else t = hByTag(s.id, 'title', HTML, true)[0] ?? null;
    return t === null ? '' : childText({ id: t }).replace(/[\t\n\f\r ]+/g, ' ').replace(/^ | $/g, '');
  }
  set title(v) {
    const s = D(this), r = rootElement(s), text = str(v);
    if (r === null) return;
    const [ns, , local] = hName(r);
    let t;
    if (ns === SVG && local === 'svg') {
      t = elementChildren(r).find((c) => hName(c)[0] === SVG && hName(c)[2] === 'title');
      if (t === undefined) { const n = S(wrap(hCreate(s.id, ELEMENT, SVG, '', 'title'))); insertNode(n, S(wrap(r)), hFirst(r)); t = n.id; }
    } else if (ns === HTML) {
      t = hByTag(s.id, 'title', HTML, true)[0];
      if (t === undefined) { const h = firstOf(r, 'head'); if (h === null) return; const n = S(wrap(hCreate(s.id, ELEMENT, HTML, '', 'title'))); insertNode(n, S(wrap(h)), null); t = n.id; }
    } else return;
    setTextContent(S(wrap(t)), text);
  }
  get dir() { const r = htmlElement(D(this)); return r === null ? '' : wrap(r).dir; }
  set dir(v) { const r = htmlElement(D(this)); if (r !== null) wrap(r).dir = v; }
  get body() { const r = htmlElement(D(this)); if (r === null) return null; return wrap(elementChildren(r).find((c) => { const n = hName(c); return n[0] === HTML && (n[2] === 'body' || n[2] === 'frameset'); }) ?? null); }
  set body(v) {
    const s = D(this);
    if (v !== null && !(branded(v) && S(v).k === ELEMENT)) throw new TypeError('not an HTMLElement');
    if (v === null || S(v).ns !== HTML || (S(v).local !== 'body' && S(v).local !== 'frameset')) fail('HierarchyRequestError', 'Not a body');
    const old = this.body;
    if (old === v) return;
    if (old) { replaceChild(S(old.parentNode), S(v), S(old)); return; }
    const r = rootElement(s);
    if (r === null) fail('HierarchyRequestError', 'The document has no root element');
    preInsert(S(v), S(wrap(r)), null);
  }
  get head() { const r = htmlElement(D(this)); return r === null ? null : wrap(firstOf(r, 'head')); }
  get images() { const s = D(this); return cached(s, 'images', () => collection(() => hByTag(s.id, 'img', HTML, true))); }
  get embeds() { const s = D(this); return cached(s, 'embeds', () => collection(() => hByTag(s.id, 'embed', HTML, true))); }
  get plugins() { return this.embeds; }
  get links() { const s = D(this); return cached(s, 'links', () => collection(() => hQuery(s.id, 'a[href], area[href]', false).filter((id) => hName(id)[0] === HTML))); }
  get forms() { const s = D(this); return cached(s, 'forms', () => collection(() => hByTag(s.id, 'form', HTML, true))); }
  get scripts() { const s = D(this); return cached(s, 'scripts', () => collection(() => hByTag(s.id, 'script', HTML, true))); }
  get anchors() { const s = D(this); return cached(s, 'anchors', () => collection(() => hByTag(s.id, 'a', HTML, true).filter((id) => hAttr(id, 'name') !== null))); }
  get applets() { const s = D(this); return cached(s, 'applets', () => collection(() => [])); }
  getElementsByName(name) { if (arguments.length < 1) few(1, arguments.length); const s = D(this), n = str(name); return cached(s, `name${n}`, () => liveList(() => hByAttr(s.id, 'name', n, true))); }
  get currentScript() { return D(this).currentScript ?? null; }
  get defaultView() { return seenAs(D(this).view); }
  hasFocus() { return hasTheFocus(D(this)); }
  get designMode() { return D(this).design ?? 'off'; }
  set designMode(v) { const t = lower(str(v)); if (t === 'on' || t === 'off') D(this).design = t; }
  get hidden() { return visibilityOf(D(this)) === 'hidden'; }
  get visibilityState() { return visibilityOf(D(this)); }
  get activeElement() { const s = D(this), a = s.active; return a && connected(a) ? retarget(a.self, this) : this.body ?? this.documentElement; }
  get scrollingElement() { return this.documentElement; }
  get rootElement() { const e = this.documentElement; return e !== null && S(e).ns === SVG && S(e).local === 'svg' ? e : null; }
  elementFromPoint(x, y) { if (arguments.length < 2) few(2, arguments.length); return hitsFrom(D(this), x, y)[0] ?? null; }
  elementsFromPoint(x, y) { if (arguments.length < 2) few(2, arguments.length); return hitsFrom(D(this), x, y); }
  getSelection() { return D(this).view ? selection : null; }
  open(...a) {
    const s = D(this);
    if (a.length > 2) return s.view ? S(s.view).api.openWindow(...a) : fail('InvalidAccessError');
    if (mayOpen(s)) openForWriting(s);
    return this;
  }
  close() { const s = D(this); if (!hIsHtml(s.id)) fail('InvalidStateError', 'Only HTML documents can be closed'); if (s.makes) fail('InvalidStateError', 'The parser is making an element'); if (s.opened) closeWritten(s); }
  write(...text) { writeDocument(D(this), text.map(str).join('')); }
  writeln(...text) { writeDocument(D(this), `${text.map(str).join('')}\n`); }
}
mixin([Document], parentMixin);
idl(Document, { unscopables: PARENT_NODE });
// Every document has it as its own, and it cannot be changed ("LegacyUnforgeable").
const locationOfDocument = { ...oGetDesc(Document.prototype, 'location'), enumerable: true, configurable: false };
delete Document.prototype.location;
if (!frame?.worker) handlerAccessors(Document.prototype, [...GLOBAL_HANDLERS, 'readystatechange', 'visibilitychange', 'freeze', 'resume', 'fullscreenchange', 'fullscreenerror', 'pointerlockchange', 'pointerlockerror']);
class XMLDocument extends Document { constructor() { illegal(); } }
idl(XMLDocument);
oDefine(win, 'HTMLDocument', { value: Document, writable: true, configurable: true });

/** Is the page still being read by its parser? */
const reading = (s) => s.view !== null && s.readyState === 'loading' && !s.opened;
/** A script that the parser waits for is at work: what it writes goes into the page, right after it. */
const writable = (s) => reading(s) && s.parserScript > 0;
/** The first of the "document open steps"; false = nothing happens. */
function mayOpen(s) {
  if (!hIsHtml(s.id)) fail('InvalidStateError', 'Only HTML documents can be opened');
  if (s.makes) fail('InvalidStateError', 'The parser is making an element');
  const from = S(S(entryWindow()).api.document);
  if (!sameOrigin(s, from)) fail('SecurityError', 'The document belongs to another site');
  return !writable(s) && !s.ignoreWrites && !s.leaves && !s.cutShort;
}
function openForWriting(s) {
  s.keepsAbove?.();
  const from = S(S(entryWindow()).api.document);
  // The parser of the page, if it still had something to read, stops here.
  hStopDoc(s.id);
  s.feed?.drop();
  s.feed = undefined;
  if (s.view && !S(s.view).dead) {
    const h = tabHolder(s.view), soon = s.movesNow && !S(s.view).dead;
    // (On its way to another page: it does not go there any more, and what it was still bringing is not wanted.)
    if (h.going || soon) { stopLoading(s.view); if (soon) { timers.delete(s.movesNow); s.movesNow = undefined; } }
    planRefresh(s);
    // (What is written now may have a `<meta http-equiv=refresh>` of its own.)
    s.planned = false; s.refresh = undefined;
  }
  // Nobody in the old page hears anything any more.
  const deaf = (x) => { for (const l of x.listeners ?? []) l.removed = true; x.listeners = null; x.handlers = undefined; };
  const allDeaf = (top) => { for (const id of inclusiveDescendants(top)) if (wrappers[id] !== undefined) { const x = S(wrappers[id]); deaf(x); if (x.shadow) { deaf(S(x.shadow)); allDeaf(S(x.shadow).id); } } };
  allDeaf(s.id);
  deaf(s);
  if (s.view && !S(s.view).dead) deaf(S(s.view));
  replaceAll(null, s);
  // It has the address of the page that writes it now.
  if (s.view && !S(s.view).dead && S(S(s.view).api.document) === s) {
    const url = from === s ? s.url : from.url.replace(/#.*$/s, ''), w = S(s.view);
    if (url !== s.url) { const h = tabHolder(s.view), e = h.entry; s.cookieUrl ??= s.url; s.origin ??= originOf(s); s.url = url; s.fallbackBase = undefined; record(h, true, url, s.id, { state: e?.state ?? null, nested: null }); }
    w.initial = false;
  }
  s.parserScript = 0; s.held = false; s.ending = false;
  s.written = undefined;
  s.opened = s.begun = true;
  if (s.view) s.readyState = 'loading';
  hOpenDoc(s.id);
}
function closeWritten(s) {
  // (The page around is not whole before what was written into its frame is.)
  const f = s.view && !S(s.view).dead ? S(s.view).frame : null;
  if (f && !s.keepsAbove) { const go = holdLoad(f), { ending } = S(s.view); const end = () => { s.keepsAbove = undefined; ending.delete(end); go(); }; s.keepsAbove = end; ending.add(end); }
  // A written script has not come yet: the rest of the text waits for it.
  if (s.held) { s.ending = true; return; }
  s.ending = true;
  if (s.written === undefined) readWritten(s, hCloseDoc(s.id), () => hCloseDoc(s.id));
  if (s.held) return;
  s.opened = false; s.ending = false;
  if (!s.view) return;
  s.readyState = 'interactive';
  // The scripts with `defer`, DOMContentLoaded, load.
  addTimer(() => { if (!s.opened && s.view && !S(s.view).dead) hEndDoc(s.id); }, 0, false, []);
}
/** The script that a written document was waiting for has run. */
function goOnWriting(s) {
  s.held = false;
  if (!s.opened) return;
  if (!s.ending) readWritten(s, hWrite(s.id, null, 3)); else closeWritten(s);
}
/** `<template for>` (html.rs, `next_patch`): the parser has stopped at it so that the page takes out what was between the marks, or, at its
 *  end, the marks. false = it is not one of those. */
const contentPatch = withReactions((t) => {
  if (t.local !== 'template') return false;
  const [what, parent, start, end] = (hAttr(t.id, 'patch') ?? '').split(' '), last = end === '' ? null : +end, out = [];
  if (what === 'end') { if (start !== '0') out.push(+start); if (last !== null) out.push(last); } else for (let n = hNext(+start); n !== null && n !== last; n = hNext(n)) out.push(n);
  const home = S(wrap(+parent)), docs = new Set([docState(home), docState(t)]);
  for (const d of docs) d.makes = (d.makes ?? 0) + 1;
  try { for (const n of out) { const p = hParent(n); if (p !== null && (what === 'end' || p === home.id)) removeNode(S(wrap(n))); } } finally { for (const d of docs) d.makes--; }
  // (No script has seen the change: the parser still knows where the other marks are.)
  if (X.observing === 0 && !out.some((n) => hKind(n) === ELEMENT && ((X.framed && (/^(?:i?frame|object|embed)$/.test(hName(n)[2]) || hByTags(n, 'iframe frame object embed').length > 0)) || (X.customElementsUsed && customIn(n).length > 0)))) hSetAttr(t.id, '', '', 'patch', 'done'); else hRemoveAttr(t.id, '', 'patch');
  return true;
});
const parsedNow = withReactions((r, end) => parsed(r, end));
/** Goes on as long as the parser stops at scripts. `r` = its answer (`hWrite`); false = it cannot do this. */
function readWritten(s, r, next = () => hWrite(s.id, null, 0)) {
  if (r === null) return false;
  for (;;) {
    const stop = r.shift();
    X.version++;
    parsedNow(r, stop === null);
    if (stop === null) return true;
    const x = S(wrap(stop));
    if (contentPatch(x) || parserMakes(x)) { r = next(); if (r === null) return true; continue; }
    const how = prepareScript(x, true);
    // It runs when the script that writes is over; the parser waits for it.
    if (how === 'block') { if (s.opened) s.held = true; hWrite(s.id, null, 1); return true; }
    if (how === 'now') startScript(x, true);
    r = next();
    if (r === null) return true;
  }
}

/** document.write: the text goes after the script that is running (or into an opened document). */
function writeDocument(s, text) {
  if (!hIsHtml(s.id)) fail('InvalidStateError', 'Only HTML documents can be written');
  charge(text.length >> 4);
  if (s.makes) fail('InvalidStateError', 'The parser is making an element');
  if (s.cutShort) return;
  if (!writable(s)) {
    // Scripts that the parser does not wait for (`async`, `defer`, modules) may not wipe it.
    // (Those that the parser of a page opened here waits for, may write.)
    if ((s.ignoreWrites && !(s.opened && s.parserScript > 0)) || s.leaves) return;
    if (!s.opened) { if (!mayOpen(s)) return; openForWriting(s); }
    if (readWritten(s, hWrite(s.id, text, 0))) return;
    s.written = (s.written ?? '') + text;
    replaceAll(null, s);
    hParseDoc(s.id, s.written);
    X.version++;
    return;
  }
  if (readWritten(s, hWrite(s.id, text, 0))) return;
  const at = s.currentScript ? S(s.currentScript) : null;
  if (!at || hParent(at.id) === null) return;
  const parent = S(wrap(hParent(at.id)));
  const f = S(wrap(hParseFragment(parent.k === ELEMENT ? parent.id : S(s.self.body ?? s.self.documentElement).id, text)));
  let next = s.writePoint && hParent(s.writePoint) === parent.id ? hNext(s.writePoint) : hNext(at.id);
  const last = hLast(f.id);
  insertNode(f, parent, next);
  s.writePoint = last;
}

/** What a method makes belongs to the page of its document, whoever has called it from another frame. */
const homeApi = (d) => { const w = d.view; return w && w !== win && !S(w).dead ? S(w).api : null; };
const newDocFor = (d, html) => (homeApi(d)?.newDoc ?? newDoc)(html);
class DOMImplementation {
  constructor() { illegal(); }
  createDocumentType(name, publicId, systemId) {
    if (arguments.length < 3) few(3, arguments.length);
    const n = str(name), p = str(publicId), y = str(systemId);
    if (!validDoctypeName(n)) fail('InvalidCharacterError', `'${n}' is not a valid name`);
    return wrap(hCreate(S(this).doc.id, DOCTYPE, n, p, y));
  }
  createDocument(ns, name, doctype = null) {
    if (arguments.length < 2) few(2, arguments.length);
    const n = nsArg(ns), q = strNullEmpty(name), dt = nodeOrNull(doctype);
    if (dt && dt.k !== DOCTYPE) throw new TypeError('not a DocumentType');
    const s = S(wrap(newDocFor(S(this).doc, false)));
    s.originOf = S(this).doc;
    let el = null;
    if (q !== '') { const [a, b, c] = extract(n, q, true); el = createElementIn(s.id, a, b, c, null, true); }
    if (dt) preInsert(dt, s, null);
    if (el) preInsert(el, s, null);
    s.contentType = n === HTML ? 'application/xhtml+xml' : n === SVG ? 'image/svg+xml' : 'application/xml';
    return s.self;
  }
  createHTMLDocument(title = undefined) {
    const s = S(wrap(newDocFor(S(this).doc, true))), make = (n) => hCreate(s.id, ELEMENT, HTML, '', n);
    s.originOf = S(this).doc;
    hInsert(s.id, hCreate(s.id, DOCTYPE, 'html', '', ''), null);
    const html = make('html'), head = make('head');
    hInsert(s.id, html, null);
    hInsert(html, head, null);
    if (title !== undefined) { const t = make('title'); hInsert(head, t, null); hInsert(t, hCreate(s.id, TEXT, str(title)), null); }
    hInsert(html, make('body'), null);
    X.version++;
    return s.self;
  }
  hasFeature() { S(this); return true; }
}
idl(DOMImplementation);

function parseHtmlDocument(text, url = S(document).url) {
  const s = S(wrap(newDoc(true)));
  hParseDoc(s.id, text);
  s.url = url;
  X.version++;
  markParsed(s.id, true);
  return s.self;
}
class DOMParser {
  constructor() { brand(this, { doc: S(document) }); }
  parseFromString(text, type) {
    if (arguments.length < 2) few(2, arguments.length);
    S(this);
    const x = str(text), t = str(type);
    const { url } = S(this).doc;
    if (t === 'text/html') return parseHtmlDocument(x, url);
    if (!['text/xml', 'application/xml', 'application/xhtml+xml', 'image/svg+xml'].includes(t)) throw new TypeError(`The provided value '${t}' is not a valid enum value of type SupportedType.`);
    let s = S(wrap(newDoc(false)));
    const error = hParseDoc(s.id, x);
    if (error !== null) {
      s = S(wrap(newDoc(false)));
      const ns = 'http://www.mozilla.org/newlayout/xml/parsererror.xml';
      const el = hCreate(s.id, ELEMENT, ns, '', 'parsererror');
      hInsert(el, hCreate(s.id, TEXT, error), null);
      hInsert(s.id, el, null);
    }
    s.contentType = t;
    s.url = url;
    oSetProto(s.self, Document.prototype);
    X.version++;
    markParsed(s.id, true);
    return s.self;
  }
}
idl(DOMParser);
class XMLSerializer {
  constructor() { brand(this, {}); }
  serializeToString(root) { if (arguments.length < 1) few(1, arguments.length); S(this); const s = nodeArg(root); return s.k === ATTRIBUTE ? attrValue(s) : xmlText(s.id, true); }
}
idl(XMLSerializer);

// ---- walking

const NodeFilter = { NodeFilter() { illegal(); } }.NodeFilter;
for (const [k, v] of Object.entries({
  FILTER_ACCEPT: 1, FILTER_REJECT: 2, FILTER_SKIP: 3, SHOW_ALL: 0xffffffff, SHOW_ELEMENT: 1, SHOW_ATTRIBUTE: 2, SHOW_TEXT: 4, SHOW_CDATA_SECTION: 8, SHOW_ENTITY_REFERENCE: 16,
  SHOW_ENTITY: 32, SHOW_PROCESSING_INSTRUCTION: 64, SHOW_COMMENT: 128, SHOW_DOCUMENT: 256, SHOW_DOCUMENT_TYPE: 512, SHOW_DOCUMENT_FRAGMENT: 1024, SHOW_NOTATION: 2048,
})) oDefine(NodeFilter, k, { value: v, enumerable: true });
oDefine(win, 'NodeFilter', { value: NodeFilter, writable: true, configurable: true });

function filterArg(v) {
  if (v === null || v === undefined) return null;
  if (typeof v !== 'function' && typeof v !== 'object') throw new TypeError('The filter is not an object');
  return v;
}
/** The filter's answer for a node number: 1 accept, 2 reject, 3 skip. */
function runFilter(s, id) {
  if (s.active) fail('InvalidStateError', 'The filter is already running');
  if (!((1 << (hKind(id) - 1)) & s.show)) return 3;
  if (s.filter === null) return 1;
  s.active = true;
  try {
    const f = s.filter, node = wrap(id);
    if (typeof f === 'function') return rApply(f, undefined, [node]) & 0xffff;
    const g = f.acceptNode;
    if (typeof g !== 'function') throw new TypeError('acceptNode is not a function');
    return rApply(g, f, [node]) & 0xffff;
  } finally { s.active = false; }
}
const following = (id, root) => { for (let n = id; n !== null && n !== root; n = hParent(n)) { const x = hNext(n); if (x !== null) return x; } return null; };
const nextNode = (id, root) => hFirst(id) ?? following(id, root);
const deepest = (id) => { for (let x = hLast(id); x !== null; x = hLast(id)) id = x; return id; };
const previousNode = (id, root) => { if (id === root) return null; const p = hPrev(id); return p === null ? hParent(id) : deepest(p); };

class NodeIterator {
  constructor() { illegal(); }
  get root() { return I(this).root; }
  get referenceNode() { const s = I(this); return s.reference === undefined ? s.root : wrap(s.reference); }
  get pointerBeforeReferenceNode() { return I(this).before; }
  get whatToShow() { return I(this).show; }
  get filter() { return I(this).filter; }
  nextNode() { return iterate(I(this), true); }
  previousNode() { return iterate(I(this), false); }
  detach() { I(this); }
}
idl(NodeIterator);
function I(o) { const s = S(o); if (!s.iterates) throw new TypeError('Illegal invocation'); return s; }
function iterate(s, forward) {
  const root = S(s.root).id;
  let node = s.reference, before = s.before;
  for (;;) {
    if (forward) { if (before) before = false; else { node = nextNode(node, root); if (node === null) return null; } } else if (!before) before = true;
    else { node = previousNode(node, root); if (node === null) return null; }
    if (runFilter(s, node) === 1) break;
  }
  s.reference = node;
  s.before = before;
  return wrap(node);
}
/** NodeIterator "pre-removing steps". */
function iteratorRemoving(s, id) {
  const root = S(s.root).id;
  if (!hContains(id, s.reference) || hContains(id, root)) return;
  if (s.before) {
    const n = following(id, root);
    if (n !== null) { s.reference = n; return; }
    s.before = false;
  }
  const p = hPrev(id);
  s.reference = p === null ? hParent(id) : deepest(p);
}

class TreeWalker {
  constructor() { illegal(); }
  get root() { return W(this).root; }
  get whatToShow() { return W(this).show; }
  get filter() { return W(this).filter; }
  get currentNode() { return W(this).current; }
  set currentNode(v) { W(this).current = nodeArg(v).self; }
  parentNode() {
    const s = W(this), root = S(s.root).id;
    let n = S(s.current).id;
    while (n !== null && n !== undefined && n !== root) { n = hParent(n); if (n !== null && runFilter(s, n) === 1) return (s.current = wrap(n)); }
    return null;
  }
  firstChild() { return walkChildren(W(this), hFirst, hNext); }
  lastChild() { return walkChildren(W(this), hLast, hPrev); }
  nextSibling() { return walkSiblings(W(this), hFirst, hNext); }
  previousSibling() { return walkSiblings(W(this), hLast, hPrev); }
  previousNode() {
    const s = W(this), root = S(s.root).id;
    let n = S(s.current).id;
    while (n !== undefined && n !== root) {
      let p = hPrev(n);
      while (p !== null) {
        n = p;
        let r = runFilter(s, n);
        while (r !== 2 && hLast(n) !== null) { n = hLast(n); r = runFilter(s, n); }
        if (r === 1) return (s.current = wrap(n));
        p = hPrev(n);
      }
      if (n === root || hParent(n) === null) return null;
      n = hParent(n);
      if (runFilter(s, n) === 1) return (s.current = wrap(n));
    }
    return null;
  }
  nextNode() {
    const s = W(this), root = S(s.root).id;
    let n = S(s.current).id, r = 1;
    if (n === undefined) return null;
    for (;;) {
      while (r !== 2 && hFirst(n) !== null) { n = hFirst(n); r = runFilter(s, n); if (r === 1) return (s.current = wrap(n)); }
      n = following(n, root);
      if (n === null) return null;
      r = runFilter(s, n);
      if (r === 1) return (s.current = wrap(n));
    }
  }
}
idl(TreeWalker);
function W(o) { const s = S(o); if (s.current === undefined || s.show === undefined) throw new TypeError('Illegal invocation'); return s; }
function walkChildren(s, child, sibling) {
  const cur = S(s.current).id, root = S(s.root).id;
  if (cur === undefined) return null;
  let n = child(cur);
  while (n !== null) {
    const r = runFilter(s, n);
    if (r === 1) return (s.current = wrap(n));
    if (r === 3) { const c = child(n); if (c !== null) { n = c; continue; } }
    for (;;) {
      const x = sibling(n);
      if (x !== null) { n = x; break; }
      const p = hParent(n);
      if (p === null || p === root || p === cur) return null;
      n = p;
    }
  }
  return null;
}
function walkSiblings(s, child, sibling) {
  const root = S(s.root).id;
  let n = S(s.current).id;
  if (n === undefined || n === root) return null;
  for (;;) {
    let x = sibling(n);
    while (x !== null) {
      n = x;
      const r = runFilter(s, n);
      if (r === 1) return (s.current = wrap(n));
      x = child(n);
      if (r === 2 || x === null) x = sibling(n);
    }
    n = hParent(n);
    if (n === null || n === root) return null;
    if (runFilter(s, n) === 1) return null;
  }
}

// ---- scripts put into the page by other scripts

const JS_TYPES = new Set(['', 'text/javascript', 'application/javascript', 'application/ecmascript', 'application/x-ecmascript', 'application/x-javascript', 'text/ecmascript', 'text/javascript1.0',
  'text/javascript1.1', 'text/javascript1.2', 'text/javascript1.3', 'text/javascript1.4', 'text/javascript1.5', 'text/jscript', 'text/livescript', 'text/x-ecmascript', 'text/x-javascript']);
/** A document of no site (a sandboxed frame) has no cookies to read. */
function cookieDocument(x) { const d = D(x); if (d.view && d.sandbox && !d.sandbox.has('allow-same-origin')) fail('SecurityError', 'This document has no cookies'); return d; }
/** HTML 8.1.6.2 "parse an import map string"; the rules are kept by the bridge (importmap.rs). */
function addImportMap(text, base, view) {
  const isMap = (v) => typeof v === 'object' && v !== null && !Array.isArray(v), m = JSON.parse(text);
  if (!isMap(m)) throw new TypeError('An import map is an object');
  for (const k of ['imports', 'scopes', 'integrity']) if (m[k] !== undefined && !isMap(m[k])) throw new TypeError(`"${k}" of an import map is an object`);
  const rules = [], names = (scope, l) => {
    for (const k of Object.keys(l)) {
      if (k === '') { hLog('Import map: an empty name'); continue; }
      let u = typeof l[k] === 'string' ? hLike(l[k], base) : null;
      if (u !== null && k.endsWith('/') && !u.endsWith('/')) u = null;
      if (u === null) hLog(`Import map: no good address for "${k}"`);
      rules.push([scope, hLike(k, base) ?? k, u]);
    }
  };
  names('', m.imports ?? {});
  for (const k of Object.keys(m.scopes ?? {})) {
    if (!isMap(m.scopes[k])) throw new TypeError('A scope of an import map is an object');
    const u = hUrlParse(k, base);
    if (u === null) hLog(`Import map: no good address for "${k}"`); else names(u[HREF], m.scopes[k]);
  }
  for (const r of rules) hImportRule(view, ...r);
  for (const k of Object.keys(m.integrity ?? {})) {
    const u = hLike(k, base), v = m.integrity[k];
    if (u === null || typeof v !== 'string') hLog(`Import map: no good "integrity" for "${k}"`); else hImportHash(view, u, v);
  }
}
const asciiTrim = (t) => t.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '');
/** The address of an external script, or null: `src`, in SVG `href`. */
const scriptSource = (s) => (s.ns === HTML ? hAttr(s.id, 'src') : hAttr(s.id, 'href') ?? hAttrNs(s.id, 'http://www.w3.org/1999/xlink', 'href'));
/** HTML "prepare the script element". The answer: false (it does not run), 'now' (it runs at once), or how it waits for
 *  its turn: 'block' (the parser waits for it), 'defer', 'order', 'async'. Those that wait are given to bridge.rs. */
function prepareScript(s, parser, stream) {
  if (s.started || (s.ns !== HTML && s.ns !== SVG)) return false;
  if (parser && X.trusting && s.trustedText === undefined) s.trustedText = childText(s);
  const src = scriptSource(s), async = hAttr(s.id, 'async') !== null;
  let text = childText(s);
  // One that the parser made but that cannot run yet is from now on like one made by a script.
  const later = () => { if (parser && !async) s.forceAsync = true; return false; };
  if (X.trusting && text !== (s.trustedText ?? '') && connected(s) && docState(s).view) { text = scriptText(s, docState(s), text); if (s.started) return false; if (text === null) return later(); }
  if (src === null && text === '') return later();
  if (!connected(s)) return later();
  const type = hAttr(s.id, 'type'), language = hAttr(s.id, 'language');
  const t = type === null ? (language ? `text/${lower(language)}` : '') : type === '' ? '' : lower(type), essence = asciiTrim(t);
  const module = t === 'module', map = t === 'importmap';
  if (!module && !map && (!JS_TYPES.has(type === null ? t : essence) || (essence === '' && t !== ''))) return later();
  const doc = docState(s);
  s.started = true;
  if (!doc.view || S(doc.view).dead || !allows(doc, 'allow-scripts')) return false;
  if (!module && !map) {
    if (hAttr(s.id, 'nomodule') !== null) return false;
    const on = hAttr(s.id, 'event'), target = hAttr(s.id, 'for');
    if (s.ns === HTML && on !== null && target !== null && (lower(asciiTrim(target)) !== 'window' || !/^onload(?:\(\))?$/.test(lower(asciiTrim(on))))) return false;
  }
  const wrong = () => { addTimer(() => dispatch(s, s.self, makeEvent(Event, 'error')), 0, false, []); return false; };
  let url = baseUrl(doc);
  s.byParser = parser || !!s.parserPut;
  if (src === null && ((X.policed && inlineStops(doc, s, 'script', text)) || (hAttr(s.id, 'signature') !== null && inlineUnsigned(s, text)))) return false;
  if (src !== null) {
    if (map || asciiTrim(src) === '') return wrong();
    const u = hResolve(src, url, doc.charset);
    if (u === null) return wrong();
    url = u;
  } else if (map) {
    try { addImportMap(text, url, doc.view); } catch (x) { reportException(x, doc.view); }
    return false;
  } else if (!module) return 'now';
  const how = async || s.forceAsync || (s.ns === SVG && !parser) ? 'async' : !parser ? 'order' : module || hAttr(s.id, 'defer') !== null ? 'defer' : 'block';
  X.scripts.add(s);
  // (What the attribute says later does not count.)
  if (src !== null) s.wanted = hAttr(s.id, 'integrity') ?? '';
  if (blocksRender(s) || (parser && how === 'block')) blockRender(s, doc, parser && how === 'block');
  hScript(s.id, stream && how === 'block' ? 'async' : how, doc.id, doc.view, module, src !== null, url, src === null ? text : '', src === null ? '' : hAttr(s.id, 'integrity') ?? (module ? hExpectedHash(doc.view, url) : ''));
  return how;
}
/** A script put into the page by another one, or changed by it. */
function runInsertedScript(s) { if (prepareScript(s, false) === 'now') startScript(s, false); }
/** Runs an inline classic script. */
function startScript(s, parser) {
  const doc = docState(s), before = doc.currentScript;
  doc.currentScript = rootState(s).host ? null : s.self;
  if (parser) doc.parserScript = (doc.parserScript ?? 0) + 1;
  try { S(doc.view).api.run(X.trusting && s.trustedText !== undefined ? s.trustedText : childText(s), undefined, undefined, scriptTag(s)); } finally { doc.currentScript = before; if (parser && doc.parserScript > 0) doc.parserScript--; }
}

// The old colours of the page, kept on its `<body>`.
for (const [prop, attr] of [['fgColor', 'text'], ['bgColor', 'bgcolor'], ['linkColor', 'link'], ['vlinkColor', 'vlink'], ['alinkColor', 'alink']]) {
  mixin([Document], { get [prop]() { const { body } = D(this).self; return body === null || S(body).local !== 'body' ? '' : hAttr(S(body).id, attr) ?? ''; }, set [prop](v) { const { body } = D(this).self; if (body !== null && S(body).local === 'body') changeAttr(S(body), null, null, attr, strNullEmpty(v)); } });
}
