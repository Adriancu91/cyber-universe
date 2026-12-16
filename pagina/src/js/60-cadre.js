// Frames (HTML 4.8.5, 7.3): every iframe is a realm of its own, with its own window and document, in the same engine.
// A frame from another site is seen only through a narrow proxy (HTML 7.2.1.3, "cross-origin objects").

const MAX_FRAME_DEPTH = 6;

/** scheme://host:port of a document; "null:…" = an opaque origin, equal only to itself. */
function originOf(d) {
  if (d.origin !== undefined) return d.origin;
  const m = /^(?:blob:)?((?:https?|wss?|ftp):\/\/[^/?#]*)/.exec(d.url);
  if (m) return m[1];
  if (d.originOf) return originOf(d.originOf);
  return d.url.startsWith('file:') ? 'file://' : `null:${d.id}`;
}
/** What the `sandbox` of the frames around a document lets it do (HTML 7.6.2). */
const allows = (d, what) => !d.sandbox || d.sandbox.has(what);
/** The tokens for the next document of a frame; null = no sandbox. */
function sandboxFor(s) {
  const own = s.local === 'iframe' ? hAttr(s.id, 'sandbox') : null, up = docState(s).sandbox ?? null;
  if (own === null) return up;
  const list = lower(own).split(/[\t\n\f\r ]+/);
  return new Set(up ? list.filter((x) => up.has(x)) : list);
}
function putSandbox(d, box) {
  d.sandbox = box;
  if (box && !box.has('allow-same-origin')) d.origin = `null:${d.id}`;
}
const sameOrigin = (a, b) => originOf(a) === originOf(b);
const originText = (d) => { const o = originOf(d); return o.startsWith('null:') || o === 'file://' ? 'null' : o; };

const frameIds = (d) => (X.framed ? [...hByTag(d.id, 'iframe'), ...hByTag(d.id, 'frame')] : []);
/** The frames of a document that have a window (states of their elements). */
const childFrames = (d) => frameIds(d).map((id) => S(wrap(id))).filter((s) => s.frame);

function contentWindow(s) { return s.frame && !S(s.frame).dead ? windowSeenBy(docState(s), s.frame) : null; }
function contentDocument(s) {
  if (!s.frame || S(s.frame).dead) return null;
  const d = S(s.frame).api.document;
  return sameOrigin(docState(s), S(d)) ? d : null;
}

/** The window `w` as the scripts of document `d` may see it. */
function windowSeenBy(d, w) {
  const s = S(w);
  if (w === d.view || sameOrigin(d, S(s.api.document))) return w;
  const other = (x) => windowSeenBy(d, x);
  const denied = () => fail('SecurityError', 'The frame belongs to another site');
  const place = new Proxy(oCreate(null), { get(t, k) { return k === 'replace' ? () => {} : denied(); }, set(t, k) { return k === 'href' ? true : denied(); }, ownKeys: denied, getOwnPropertyDescriptor: denied });
  const known = {
    postMessage: (...a) => rApply(w.postMessage, w, a), close() {}, focus() {}, blur() {}, closed: () => s.dead, location: () => place, length: () => childFrames(S(s.api.document)).length,
    window: () => seen, self: () => seen, frames: () => seen, opener: () => null, parent: () => other(s.frame ? docState(s.frame).view ?? w : w),
    top: () => { let x = w; while (S(x).frame && docState(S(x).frame).view) x = docState(S(x).frame).view; return other(x); },
  };
  const METHODS = new Set(['postMessage', 'close', 'focus', 'blur']);
  const seen = new Proxy(oCreate(null), {
    get(t, k) {
      if (typeof k === 'string' && Object.hasOwn(known, k)) return METHODS.has(k) ? known[k] : known[k]();
      if (typeof k === 'string' && /^\d+$/.test(k)) { const f = childFrames(S(s.api.document))[k]; if (f) return other(f.frame); }
      if (k === 'then' || typeof k === 'symbol') return undefined;
      return denied();
    },
    set(t, k) { return k === 'location' ? true : denied(); },
    has(t, k) { if (typeof k === 'string' && Object.hasOwn(known, k)) return true; return denied(); },
    getPrototypeOf: () => null, setPrototypeOf: (t, p) => p === null, isExtensible: () => true, preventExtensions: () => false,
    getOwnPropertyDescriptor(t, k) { if (typeof k === 'symbol' || k === 'then') return undefined; return typeof k === 'string' && Object.hasOwn(known, k) ? { value: this.get(t, k), writable: false, enumerable: false, configurable: true } : denied(); },
    defineProperty: denied, deleteProperty: denied, ownKeys: () => [...Object.keys(known), 'then', Symbol.toStringTag, Symbol.hasInstance, Symbol.isConcatSpreadable],
  });
  return (s.seen ??= seen);
}

/** Gives an iframe that entered the page its window, with an empty document. */
function createFrame(s) {
  const d = docState(s);
  if (s.frame || s.ns !== HTML || !d.view || S(d.view).dead) return;
  let depth = 0;
  for (let w = d.view; S(w).frame; w = docState(S(w).frame).view) { if (++depth >= MAX_FRAME_DEPTH) return; }
  if (!X.framed) { X.framed = true; }
  let w;
  try { w = makeWindow(s, blankDocument(), 'about:blank', 'text/html', false); } catch (x) { if (x instanceof RangeError) return; throw x; }
  s.frame = w;
  putSandbox(S(S(w).api.document), sandboxFor(s));
  S(w).around = originsAround(s);
  S(w).initial = true;
  refreshFrames(d);
  navigateFrame(s, true);
}
/** The origins of the pages around a frame, the nearest first; `referrerpolicy` can hide them (HTML 7.2.4, `ancestorOrigins`). */
function originsAround(s) {
  const d = docState(s), own = originText(d), policy = s.local === 'iframe' ? lower(hAttr(s.id, 'referrerpolicy') ?? '') : '', above = S(d.view).around ?? [];
  let hide = policy === 'no-referrer' || (policy === 'same-origin' && s.frame && !sameOrigin(d, S(S(s.frame).api.document)));
  return [hide ? 'null' : own, ...above.map((o) => { hide &&= o === own; return hide ? 'null' : o; })];
}
function blankDocument() {
  const id = hNewDoc(true), make = (n) => hCreate(id, ELEMENT, HTML, '', n), html = make('html');
  hInsert(html, make('head'), null);
  hInsert(html, make('body'), null);
  hInsert(id, html, null);
  return id;
}
function makeWindow(s, doc, url, contentType, loading) {
  const d = docState(s), inherits = url.startsWith('about:');
  return newRealm(gazda, X, { doc, parent: d.view, element: s, url, contentType, loading, base: inherits ? baseUrl(d) : undefined, origin: inherits || url.startsWith('blob:null/') ? originOf(d) : url.startsWith('data:') ? `null:${doc}` : undefined });
}
/** window[0], window[1] … */
function refreshFrames(d) {
  const w = d.view;
  if (!w) return;
  const n = childFrames(d).length, s = S(w);
  for (let i = s.frameCount ?? 0; i < n; i++) {
    oDefine(w, `${i}`, { get: () => { const f = childFrames(d)[i]; return f ? contentWindow(f) : undefined; }, enumerable: true, configurable: true });
  }
  for (let i = n; i < (s.frameCount ?? 0); i++) delete w[i];
  s.frameCount = n;
}
/** "Process the iframe attributes". */
function navigateFrame(s, first) {
  const srcdoc = s.local === 'iframe' ? hAttr(s.id, 'srcdoc') : null, src = hAttr(s.id, 'src');
  if (srcdoc !== null) { queueFrame(s, 'about:srcdoc', srcdoc, 'text/html'); return; }
  const url = src === null || src === '' ? 'about:blank' : hResolve(src, baseUrl(docState(s))) ?? 'about:blank';
  goFrame(s, url, first);
}
function goFrame(s, url, first) {
  if (first && url.split(/[?#]/)[0] === 'about:blank') {
    if (url !== 'about:blank') S(S(s.frame).api.document).url = url;
    dispatch(s, s.self, makeEvent(Event, 'load'));
    return;
  }
  if (url.startsWith('javascript:')) {
    // The script runs in the frame; a text it gives becomes the document.
    const code = decodeURIComponent(url.slice(11)), w = s.frame;
    if (!sameOrigin(docState(s), S(S(w).api.document)) || !allows(S(S(w).api.document), 'allow-scripts')) return;
    addTimer(() => { if (S(w).dead) return; const r = S(w).api.evaluate(code); if (typeof r === 'string') queueFrame(s, S(S(w).api.document).url, r, 'text/html'); }, 0, false, []);
    return;
  }
  const data = /^data:([^,]*?)(;base64)?,(.*)$/s.exec(url);
  if (data) {
    let text = decodeURIComponent(data[3].replace(/#.*$/s, ''));
    if (data[2]) text = win.atob(text);
    queueFrame(s, url, text, lower(data[1].split(';')[0]) || 'text/plain');
    return;
  }
  queueFrame(s, url, null, null);
}
/** `text` = null: the page engine has to load the address. */
function queueFrame(s, url, text, contentType) {
  if (text === null && url.startsWith('about:blank')) { text = ''; contentType = 'text/html'; }
  // A newer address takes the place of one that has not come yet.
  if (s.going) X.frames.delete(s.going.id);
  const f = { id: ++X.frameId, s, url, text, contentType, around: originsAround(s), box: sandboxFor(s) };
  s.going = f;
  X.frames.set(f.id, f);
  hFrame(f.id, url, text, docState(s).id);
}
/** bridge.rs asks: is this frame still waiting for what it asked? */
const frameWaits = (f) => f !== undefined && f.s.going === f && !!f.s.frame && connected(f.s);
const XML_TYPE = /^(?:text\/xml|application\/xml|.*\+xml)$/;
/** The text arrived: makes the new document (and window) and returns its number (null = nobody wants it any more). */
function openFrame(token, ok, contentType, url) {
  const f = X.frames.get(token);
  X.frames.delete(token);
  if (!frameWaits(f)) { if (f && f.s.going === f) f.s.going = null; return null; }
  const { s } = f, type = f.contentType ?? contentType, address = f.text === null && url ? url : f.url;
  s.going = null;
  const old = s.frame, html = !XML_TYPE.test(type);
  const doc = hNewDoc(html);
  // The first page takes the window of the empty document, when it comes from the same site.
  const inherits = address.startsWith('about:');
  const same = inherits || address.startsWith('blob:null/') || /^(?:blob:)?([a-z]+:\/\/[^/?#]*)/.exec(address)?.[1] === originOf(docState(s));
  // (The sandbox is the one from when the way here began.)
  const { box } = f, opaque = box !== null && !box.has('allow-same-origin');
  if (S(old).initial && (opaque ? originOf(S(S(old).api.document)).startsWith('null:') : same)) {
    S(S(old).api.document).view = null;
    S(old).api.open(doc, address, type);
    const d = S(S(old).api.document);
    if (inherits) { d.fallbackBase = baseUrl(docState(s)); d.origin = originOf(docState(s)); }
  } else {
    killWindow(old);
    s.frame = makeWindow(s, doc, address, type, true);
    S(old).next = s.frame;
  }
  putSandbox(S(S(s.frame).api.document), box);
  S(s.frame).initial = false;
  S(s.frame).around = f.around;
  return doc;
}
function frameLoaded(doc) {
  const w = S(wrap(doc)).view, s = w && S(w).frame;
  // (When it is already on its way to another page, the event waits for that one.)
  if (s && s.frame === w && !s.going && connected(s)) dispatch(s, s.self, makeEvent(Event, 'load'));
}

/** A window whose document is gone: no timers, no listeners. */
function killWindow(w) {
  const s = S(w);
  if (s.dead) return;
  s.dead = true;
  for (const f of [...s.ending]) f();
  X.windows = X.windows.filter((x) => x !== w);
  X.channels = X.channels.filter((c) => c.window !== w);
  newRealm.release(w);
  for (const f of childFrames(S(s.api.document))) { killWindow(f.frame); f.frame = null; }
  const d = S(s.api.document);
  d.view = null;
  d.oldRegistry = s.registry;
  X.makers.delete(d.id);
  hStopDoc(d.id, w);
  for (const x of X.scripts) if (docState(x) === d) X.scripts.delete(x);
  hNowLoose(d.id);
  for (const t of [...timers.values()]) if (t.win === w) timers.delete(t.id);
}
function framesRemoved(id) {
  const parent = S(wrap(hOwner(id)));
  let any = false;
  const name = hKind(id) === ELEMENT ? hName(id)[2] : '';
  for (const x of [...(name === 'iframe' || name === 'frame' ? [id] : []), ...hByTag(id, 'iframe'), ...hByTag(id, 'frame')]) {
    const s = S(wrap(x));
    if (s.frame) {
      const w = s.frame;
      killWindow(w);
      s.frame = null;
      any = true;
    }
  }
  if (any) refreshFrames(parent);
}
// ---- structured clone (HTML 2.7)

/** `stored` = for storage, where nothing can be shared. */
function structuredClone(value, stored = false, seen = new Map()) {
  const bad = (w) => fail('DataCloneError', `${w} cannot be cloned`);
  const copy = (v, depth) => {
    if (typeof v === 'symbol') bad('A symbol');
    if (typeof v === 'function') bad('A function');
    if (typeof v !== 'object' || v === null) return v;
    if (seen.has(v)) return seen.get(v);
    if (depth > 500) bad('A very deep object');
    const keep = (c) => { seen.set(v, c); return c; };
    const tag = Object.prototype.toString.call(v);
    if (branded(v)) {
      const s = S(v);
      if (s.exception) return keep(new DOMException(s.message, s.name));
      if (s.blob) return keep(brand(oCreate(s.name !== undefined ? File.prototype : Blob.prototype), { ...s }));
      
      if (s.items && tag === '[object FileList]') return keep(makeList(FileList.prototype, fileListHandler, { items: s.items.map((f) => copy(f, depth + 1)) }));
      if (s.w !== undefined && s.h !== undefined) return keep(new DOMRect(s.x, s.y, s.w, s.h));
      bad(tag);
    }
    switch (tag) {
      case '[object Array]': { const c = keep(new Array(v.length)); for (const k of Object.keys(v)) c[k] = copy(v[k], depth + 1); return c; }
      case '[object Date]': return keep(new Date(+v));
      case '[object RegExp]': return keep(new RegExp(v.source, v.flags));
      case '[object Boolean]': case '[object Number]': case '[object String]': case '[object BigInt]': return keep(Object(v.valueOf()));
      case '[object Map]': { const c = keep(new Map()); for (const [k, x] of [...v]) c.set(copy(k, depth + 1), copy(x, depth + 1)); return c; }
      case '[object Set]': { const c = keep(new Set()); for (const x of [...v]) c.add(copy(x, depth + 1)); return c; }
      case '[object ArrayBuffer]': if (v.detached) bad('A buffer that was given away'); { if (!v.resizable) return keep(v.slice(0)); const c = keep(new ArrayBuffer(v.byteLength, { maxByteLength: v.maxByteLength })); new Uint8Array(c).set(new Uint8Array(v)); return c; }
      case '[object SharedArrayBuffer]': return bad('Shared memory');
      case '[object DataView]': return keep(new win.DataView(copy(v.buffer, depth + 1), v.byteOffset, v.byteLength));
      case '[object Promise]': case '[object WeakMap]': case '[object WeakSet]': case '[object WeakRef]': case '[object Generator]': return bad(tag);
    }
    if (ArrayBuffer.isView(v)) return keep(new win[v[Symbol.toStringTag]](copy(v.buffer, depth + 1), v.byteOffset, v.length));
    if (Error.isError(v)) {
      const name = ['EvalError', 'RangeError', 'ReferenceError', 'SyntaxError', 'TypeError', 'URIError'].includes(v.name) ? v.name : 'Error';
      const m = oGetDesc(v, 'message'), c = keep(m && 'value' in m ? new win[name](str(m.value)) : new win[name]());
      if (Object.hasOwn(v, 'cause')) oDefine(c, 'cause', { value: copy(v.cause, depth + 1), writable: true, configurable: true });
      return c;
    }
    const c = keep({});
    for (const k of Object.keys(v)) { const x = copy(v[k], depth + 1); if (k in c) oDefine(c, k, { value: x, writable: true, enumerable: true, configurable: true }); else c[k] = x; }
    return c;
  };
  return copy(value, 0);
}
/** The copy of a message, with what it transfers: { data, ports, moved }. `options` = a list or { transfer }. */
function cloneMessage(value, options) {
  const given = options === undefined || options === null ? undefined : typeof options === 'object' && Symbol.iterator in options ? options : dict(options).transfer;
  if (given !== undefined && (given === null || typeof given !== 'object' || typeof given[Symbol.iterator] !== 'function')) throw new TypeError('The list of transferred values is not a sequence');
  const list = given === undefined ? [] : [...given], ports = [], buffers = [];
  for (const x of list) {
    if (branded(x) && S(x).port && !S(x).away && !ports.includes(x)) ports.push(x);
    else if (Object.prototype.toString.call(x) === '[object ArrayBuffer]' && !x.detached && !buffers.includes(x)) buffers.push(x);
    else fail('DataCloneError', 'A value cannot be transferred');
  }
  // The ports stay themselves in the copy; the receiver puts its own in their place.
  const data = structuredClone(value, false, new Map(ports.map((p) => [p, p])));
  for (const p of ports) if (S(p).away) fail('DataCloneError', 'A port was already given away');
  for (const b of buffers) b.transfer();
  return { data, ports: ports.map(sendPort) };
}
/** Takes a port from its owner: { from, state }. */
function sendPort(p) {
  const s = S(p), carrier = { port: true, from: p, other: s.other, queue: s.queue, started: false, working: false, away: false, carried: true };
  if (s.other) s.other.other = carrier;
  Object.assign(s, { away: true, other: null, queue: [], started: false });
  return carrier;
}
/** The message as the scripts of this window (or worker) get it. */
function receiveMessage({ data, ports }) {
  const mine = ports.map(landPort);
  try { return { data: structuredClone(data, false, new Map(ports.map((c, i) => [c.from, mine[i]]))), ports: mine }; } catch { return { data: null, ports: [], failed: true }; }
}
/** A port of this window in the place of one that was sent. */
function landPort(carrier) {
  const p = newPort(), s = S(p);
  s.other = carrier.other; s.queue = carrier.queue;
  if (s.other) s.other.other = s;
  return p;
}
const movePort = (p) => landPort(sendPort(p));
/** A MessageEvent of the browser; `data` may be undefined. */
function messageEvent(type, init) { const e = makeEvent(MessageEvent, type, init); S(e).data = init.data; Object.freeze(S(e).ports); return e; }
