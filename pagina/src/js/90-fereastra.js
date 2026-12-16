// The window: timers, location, navigator, console, the hooks called by bridge.rs.

function performanceNow() { return hNow() - startTime; }

class DOMRectReadOnly {
  constructor(x = 0, y = 0, width = 0, height = 0) { brand(this, { x: +x, y: +y, w: +width, h: +height }); }
  static fromRect(r) { const d = dict(r); return new this(d.x, d.y, d.width, d.height); }
  get x() { return S(this).x; } get y() { return S(this).y; } get width() { return S(this).w; } get height() { return S(this).h; }
  get top() { const s = S(this); return Math.min(s.y, s.y + s.h); } get bottom() { const s = S(this); return Math.max(s.y, s.y + s.h); }
  get left() { const s = S(this); return Math.min(s.x, s.x + s.w); } get right() { const s = S(this); return Math.max(s.x, s.x + s.w); }
  toJSON() { const { x, y, width, height, top, right, bottom, left } = this; return { x, y, width, height, top, right, bottom, left }; }
}
idl(DOMRectReadOnly);
class DOMRect extends DOMRectReadOnly {
  get x() { return S(this).x; } set x(v) { S(this).x = +v; } get y() { return S(this).y; } set y(v) { S(this).y = +v; }
  get width() { return S(this).w; } set width(v) { S(this).w = +v; } get height() { return S(this).h; } set height(v) { S(this).h = +v; }
}
idl(DOMRect);

// ---- timers

const { timers } = X;
function addTimer(f, delay, repeat, args, nested = 0) {
  const id = ++X.timerId;
  let ms = +delay;
  if (!(ms > 0)) ms = 0;
  if (nested > 5 && ms < 4) ms = 4;
  if (S(win)?.closing) return id;
  const t = { id, win, f, ms, repeat, args, at: hNow() + ms, nested };
  // Text run later belongs to the script that gave it.
  if (typeof f === 'string') { const from = newRealm.here(); if (from !== '' && !X.muted.has(from)) t.from = from; }
  timers.set(id, t);
  planTimer(t.at, t);
  return id;
}
// X.plan: a binary heap with the moments of the timers; those of deleted timers are dropped when they reach the top.
const sooner = (a, b) => a.at < b.at || (a.at === b.at && a.t.id < b.t.id);
function planTimer(at, t) {
  const h = X.plan, x = { at, t };
  let i = h.length;
  h.push(x);
  while (i > 0) {
    const up = (i - 1) >> 1;
    if (!sooner(x, h[up])) break;
    h[i] = h[up]; i = up;
  }
  h[i] = x;
}
function unplanTimer() {
  const h = X.plan, x = h.pop(), n = h.length;
  if (n === 0) return;
  for (let i = 0; ;) {
    let k = 2 * i + 1;
    if (k + 1 < n && sooner(h[k + 1], h[k])) k++;
    if (k >= n || !sooner(h[k], x)) { h[i] = x; return; }
    h[i] = h[k]; i = k;
  }
}
/** A timer asked for by the page itself. */
const pageTimer = (id) => { timers.get(id).page = true; return id; };
const handlerArg = (f) => (typeof f === 'function' ? f : str(f));
function nextTimer() {
  const h = X.plan;
  while (h.length > 0) {
    const { at, t } = h[0];
    if (timers.get(t.id) === t && t.at === at) return t;
    unplanTimer();
  }
  return null;
}
function runTimer() {
  const t = nextTimer(), now = hNow();
  if (t === null || t.at > now) return false;
  if (t.repeat) { t.nested++; t.at = now + Math.max(t.ms, t.nested > 5 ? 4 : 0); planTimer(t.at, t); } else timers.delete(t.id);
  X.nesting = t.nested + 1;
  const w = S(t.win), running = X.running;
  X.running = t.win;
  // The browser's own tasks (`page` not set) let the promise jobs run between the listeners they call.
  if (t.page) X.depth++;
  try {
    if (typeof t.f === 'function') {
      // All the frames drawn together have the same time.
      if (t.frame) { if (X.frameAt !== t.at) { X.frameAt = t.at; X.frameNow = hNow(); } rApply(t.f, t.win, [w.api.now(X.frameNow)]); } else rApply(t.f, t.win, t.args);
    }
    else w.api.run(t.f, t.from);
  } catch (x) { reportException(x, t.page ? homeOf(t.f, t.win) : t.win); } finally { if (t.page) X.depth--; X.nesting = 0; X.running = running; }
  return true;
}

// ---- localStorage and sessionStorage (HTML 12.2): one map per site, shared by its frames; the page engine keeps them

const QUOTA = 5 * 1024 * 1024;
/** The map of this document's site: { map, size }. */
function area(kind) {
  const d = S(document), o = originOf(d);
  if (o.startsWith('null:')) fail('SecurityError', 'This document has no storage');
  const key = `${kind} ${o}`;
  let a = X.storage.get(key);
  if (!a) {
    const map = new Map(), old = hStored(kind === 'local', o);
    let size = 0;
    for (let i = 0; i + 1 < old.length; i += 2) { map.set(old[i], old[i + 1]); size += old[i].length + old[i + 1].length; }
    X.storage.set(key, (a = { map, size, kind, origin: o }));
  }
  return a;
}
/** Changes one entry (value null = removes it) and tells the other windows of the site. */
function store(s, k, v) {
  const { a } = s, old = a.map.get(k) ?? null;
  if (old === v) return;
  if (v !== null) {
    const size = a.size + v.length + (old === null ? k.length : -old.length);
    if (size > QUOTA) throw new QuotaExceededError('The storage is full');
    a.size = size; a.map.set(k, v);
  } else { a.size -= k.length + old.length; a.map.delete(k); }
  hStore(a.kind === 'local', a.origin, k, v);
  storageEvent(s, k, old, v);
}
function storageEvent(s, key, oldValue, newValue) {
  const url = S(document).url;
  X.windows = X.windows.filter((w) => !S(w).dead);
  for (const w of X.windows) {
    if (w === win || originOf(S(S(w).api.document)) !== s.a.origin) continue;
    addTimer(() => { if (!S(w).dead) dispatch(S(w), w, S(w).api.event('StorageEvent', 'storage', { key, oldValue, newValue, url, storageArea: S(w).api.storage(s.a.kind) })); }, 0, false, []);
  }
}
class QuotaExceededError extends DOMException {
  constructor(message = '', options = undefined) { super(message, 'QuotaExceededError'); const d = dict(options), s = S(this); s.quota = d.quota === undefined ? null : +d.quota; s.requested = d.requested === undefined ? null : +d.requested; }
  get quota() { return S(this).quota; }
  get requested() { return S(this).requested; }
}
idl(QuotaExceededError);
class Storage {
  constructor() { illegal(); }
  get length() { return S(this).a.map.size; }
  key(i) { if (arguments.length < 1) few(1, arguments.length); return [...S(this).a.map.keys()][i >>> 0] ?? null; }
  getItem(k) { if (arguments.length < 1) few(1, arguments.length); return S(this).a.map.get(str(k)) ?? null; }
  setItem(k, v) { if (arguments.length < 2) few(2, arguments.length); store(S(this), str(k), str(v)); }
  removeItem(k) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), n = str(k); if (s.a.map.has(n)) store(s, n, null); }
  clear() {
    const s = S(this), { a } = s;
    if (a.map.size === 0) return;
    a.map.clear(); a.size = 0;
    hStore(a.kind === 'local', a.origin, null, null);
    storageEvent(s, null, null, null);
  }
}
idl(Storage);
/** Every name is a key, numbers too; only the members of the prototype come first. */
const storageHandler = {
  get: (t, k, r) => (typeof k !== 'string' || k in t ? rGet(t, k, r) : S(t).a.map.get(k)),
  has: (t, k) => k in t || (typeof k === 'string' && S(t).a.map.has(k)),
  set(t, k, v, r) { if (typeof k !== 'string') return rSet(t, k, v); store(S(t), k, str(v)); return true; },
  deleteProperty(t, k) { const s = S(t); if (typeof k === 'string' && !(k in t) && s.a.map.has(k)) { store(s, k, null); return true; } return Reflect.deleteProperty(t, k); },
  defineProperty(t, k, d) { if (typeof k !== 'string') return Reflect.defineProperty(t, k, d); if ('get' in d || 'set' in d) return false; store(S(t), k, str(d.value)); return true; },
  getOwnPropertyDescriptor(t, k) { if (typeof k !== 'string' || k in t) return oGetDesc(t, k); const v = S(t).a.map.get(k); return v === undefined ? undefined : { value: v, writable: true, enumerable: true, configurable: true }; },
  ownKeys(t) { return [...[...S(t).a.map.keys()].filter((k) => !(k in t)), ...rOwnKeys(t)]; },
  preventExtensions: () => false,
};
function newStorage(kind) {
  return makeList(Storage.prototype, storageHandler, { a: area(kind) });
}
const storageOf = (kind) => (kind === 'local' ? (localStore ??= newStorage(kind)) : (sessionStore ??= newStorage(kind)));
let localStore = null, sessionStore = null;
const cookieText = () => hCookies(S(document).url);
const setCookie = (text) => { hSetCookie(S(document).url, text); };

// ---- location, history, navigator, screen

const urlParts = () => /^([a-z][a-z0-9+.-]*:)(?:\/\/([^/?#]*))?([^?#]*)(\?[^#]*)?(#.*)?$/i.exec(S(document).url) ?? ['', '', '', '', '', ''];
/** A part of the address changes and the page goes there. */
const goPart = (i, v) => { if (!S(win).dead) navigate(hUrlSet(S(document).url, i, v)[HREF]); };
/** The state of `location`; other objects are refused. */
const placeOf = (v) => { const s = S(v); if (!s.place) throw new TypeError('Illegal invocation'); return s; };
class Location {
  constructor() { illegal(); }
  get href() { placeOf(this); return S(document).url; }
  set href(v) { placeOf(this); navigate(str(v)); }
  get origin() { placeOf(this); const m = urlParts(); return m[2] === undefined ? 'null' : `${m[1]}//${m[2]}`; }
  get protocol() { placeOf(this); return urlParts()[1]; }
  set protocol(v) {
    placeOf(this);
    const t = str(v).replace(/[\t\n\r]/g, '');
    if (!/^[a-z][a-z0-9+.-]*(:|$)/i.test(t)) fail('SyntaxError', 'This is not a protocol');
    const u = hUrlSet(S(document).url, PROTOCOL, t);
    // (Between a site and something else there is no way through this door.)
    if (u[PROTOCOL] === `${lower(t).split(':')[0]}:` && /^https?:$/.test(u[PROTOCOL]) && !S(win).dead) navigate(u[HREF]);
  }
  get host() { placeOf(this); return urlParts()[2] ?? ''; }
  set host(v) { placeOf(this); goPart(HOST, usv(v)); }
  get hostname() { placeOf(this); return (urlParts()[2] ?? '').replace(/:\d+$/, ''); }
  set hostname(v) { placeOf(this); goPart(HOSTNAME, usv(v)); }
  get port() { placeOf(this); return /:(\d+)$/.exec(urlParts()[2] ?? '')?.[1] ?? ''; }
  set port(v) { placeOf(this); goPart(PORT, usv(v)); }
  get pathname() { placeOf(this); return urlParts()[3]; }
  set pathname(v) { placeOf(this); goPart(PATHNAME, usv(v)); }
  get search() { placeOf(this); const x = urlParts()[4] ?? ''; return x === '?' ? '' : x; }
  set search(v) { placeOf(this); goPart(SEARCH, usv(v)); }
  get hash() { placeOf(this); const x = urlParts()[5] ?? ''; return x === '#' ? '' : x; }
  set hash(v) {
    placeOf(this);
    const t = usv(v);
    // The same fragment again is nothing new.
    if (hUrlSet(S(document).url, HASH, t)[HASH] !== this.hash) navigate(t.startsWith('#') ? t : `#${t}`);
  }
  /** The origins of the pages around this one, the nearest first. */
  get ancestorOrigins() {
    const t = placeOf(this), list = S(win).dead ? t.none ??= [] : S(win).around ??= [];
    if (t.around !== list) { t.around = list; t.origins = makeList(DOMStringList.prototype, stringListHandler, { items: list }); }
    return t.origins;
  }
  assign(u) { placeOf(this); if (arguments.length < 1) few(1, arguments.length); navigate(str(u)); }
  replace(u) { placeOf(this); if (arguments.length < 1) few(1, arguments.length); navigate(str(u), true); }
  reload() { placeOf(this); if (S(win).dead) return; const f = S(win).frame; if (f) goFrame(f, S(document).url, false); else hNavigate(S(document).url.split('#')[0], 'GET', null, '', true, false, X.byUser, null); }
  toString() { placeOf(this); return S(document).url; }
}
idl(Location);
/** Everything in it is its own and cannot be changed (HTML 7.2.4, "LegacyUnforgeable"); its prototype is fixed. */
const location = (() => {
  const own = oCreate(Location.prototype);
  for (const k of oNames(Location.prototype)) {
    if (k === 'constructor') continue;
    const d = oGetDesc(Location.prototype, k);
    delete Location.prototype[k];
    d.configurable = false; d.enumerable = true;
    if ('value' in d) d.writable = false;
    oDefine(own, k, d);
  }
  oDefine(own, 'valueOf', { value: Object.prototype.valueOf });
  oDefine(own, Symbol.toPrimitive, { value: undefined });
  return brand(new Proxy(own, { setPrototypeOf: (t, p) => p === Location.prototype, preventExtensions: () => false }), { place: true });
})();

// ---- Origin (HTML 7.1.1): an origin as an object. State: `o` = the text of `originOf`, "null:…" for the opaque ones

let opaqueOrigins = 0;
const newOpaque = () => `null:nou${++opaqueOrigins}`;
/** The origin of an address, or null when it is not one. */
function addressOrigin(u) { const p = hUrlParse(u, null); return p === null ? null : /^[a-z]+:\/\//.test(p[ORIGIN]) && !p[ORIGIN].startsWith('file:') ? p[ORIGIN] : newOpaque(); }
/** The origin that an object of the page stands for, or null. */
function objectOrigin(v) {
  const s = S(v);
  if (v instanceof Origin) return s.o;
  if (v instanceof URL) return addressOrigin(v.href);
  if (s.api !== undefined) return sameOrigin(S(document), S(s.api.document)) ? originOf(S(s.api.document)) : null;
  if (s.k === ELEMENT) {
    if (s.local !== 'a' && (s.local !== 'area' || s.ns !== HTML)) return null;
    const u = hAttr(s.id, 'href') ?? (s.ns === SVG ? s.self.getAttributeNS('http://www.w3.org/1999/xlink', 'href') : null), r = u === null ? null : hResolve(u, baseUrl(docState(s)));
    return r === null ? null : addressOrigin(r);
  }
  return s.from ?? null;
}
class Origin {
  constructor() { brand(this, { o: newOpaque() }); }
  static from(v) {
    if (arguments.length < 1) few(1, arguments.length);
    const o = typeof v === 'string' ? addressOrigin(usv(v)) : branded(v) ? objectOrigin(v) : null;
    if (o === null) throw new TypeError('The value has no origin');
    return brand(oCreate(Origin.prototype), { o });
  }
  get opaque() { return S(this).o.startsWith('null:'); }
  isSameOrigin(other) { const s = S(this); if (!(other instanceof Origin)) throw new TypeError('not an Origin'); return S(other).o === s.o; }
  isSameSite(other) {
    const s = S(this);
    if (!(other instanceof Origin)) throw new TypeError('not an Origin');
    const { o } = S(other), part = (x) => /^([a-z]+):\/\/(\[.*\]|[^:]*)/.exec(x);
    if (o === s.o || o.startsWith('null:') || s.o.startsWith('null:')) return o === s.o;
    const a = part(o), b = part(s.o);
    return a[1] === b[1] && hSite(a[2]) === hSite(b[2]);
  }
}
idl(Origin);

/** `location = …`: inside the document when only the fragment changes, else the frame or the page is left. */
function navigate(v, replace = false) {
  if (S(win).dead) return;
  const doc = S(document), old = doc.url, u = hResolve(usv(v), baseUrl(S(S(X.running).api.document)));
  if (u === null) fail('SyntaxError', `'${v}' is not a valid address`);
  if (u.includes('#') && u.split('#')[0] === old.split('#')[0]) { toFragment(u, replace || u === old); return; }
  if (u.startsWith('javascript:')) { runScriptUrl(u); return; }
  if (S(win).frame) { goFrame(S(win).frame, u, false); return; }
  hNavigate(u, 'GET', null, '', replace || doc.readyState !== 'complete', false, X.byUser, null);
}
function runScriptUrl(u) {
  let code;
  try { code = decodeURIComponent(u.slice(11)); } catch { code = u.slice(11); }
  addTimer(() => S(win).api.run(code), 0, false, []);
}
function toFragment(u, replace) {
  const doc = S(document), old = doc.url;
  if (replace) entries[entryAt] = { url: u, state: null }; else { entries.length = entryAt + 1; entries.push({ url: u, state: null }); entryAt++; }
  S(history).state = null;
  doc.url = u;
  findTarget(doc);
  if (!frame) hHistoryChanged(replace ? 1 : 0, u);
  if (u !== old) addTimer(() => dispatch(S(win), win, makeEvent(HashChangeEvent, 'hashchange', { oldURL: old, newURL: u })), 0, false, []);
}
/** A link was followed (`a`, `area`). */
function followLink(a) {
  const s = S(a), d = docState(s), v = d.view, url = hAttr(s.id, 'href');
  if (!v || S(v).dead || url === null) return;
  const u = hResolve(url, baseUrl(d)), download = hAttr(s.id, 'download');
  if (u === null) return;
  if (download !== null) { hNavigate(u, 'GET', null, '', false, false, X.byUser, download); return; }
  goTo(v, hAttr(s.id, 'target') ?? '', u, (w) => S(w).api.navigate(u));
}
/** Finds the window named by `target` and lets `go` work on it, or opens a tab. */
function goTo(from, target, u, go, method = 'GET', body = null, type = '') {
  const t = lower(target);
  let w = from;
  if (t === '_parent' || t === '_top') { do { const f = S(w).frame; if (!f) break; w = docState(f).view; } while (t === '_top'); } else if (t === '_blank') w = null;
  else if (t !== '' && t !== '_self') w = X.windows.find((x) => !S(x).dead && S(x).frame && hAttr(S(x).frame.id, 'name') === target) ?? null;
  // A sandboxed frame may not open windows or take the page around it somewhere else.
  const d = S(S(from).api.document);
  if (d.sandbox && w !== from) {
    if (w === null) { if (!d.sandbox.has('allow-popups')) return; } else if (!S(w).frame && !d.sandbox.has('allow-top-navigation') && !(X.byUser && d.sandbox.has('allow-top-navigation-by-user-activation'))) return;
  }
  if (w === null) hNavigate(u, method, body, type, false, true, X.byUser, null); else go(w);
}

// The entries of this document in the tab's history (the others are the page engine's).
const entries = [];
let entryAt = 0;
/** The state of `history`; when the page is gone nothing of it can be read. */
const alone = (h) => { const s = S(h); if (S(win).dead) fail('SecurityError', 'The page is gone'); return s; };
class History {
  constructor() { illegal(); }
  get length() { alone(this); return entries.length + (frame ? 0 : hHistoryOthers()); }
  get state() { return alone(this).state; }
  get scrollRestoration() { return alone(this).restoration; }
  set scrollRestoration(v) { const t = str(v), s = alone(this); if (t === 'auto' || t === 'manual') s.restoration = t; }
  pushState(state, unused, url = null) { if (arguments.length < 2) few(2, arguments.length); changeEntry(S(this), state, url, false); }
  replaceState(state, unused, url = null) { if (arguments.length < 2) few(2, arguments.length); changeEntry(S(this), state, url, true); }
  back() { alone(this); traverse(-1); }
  forward() { alone(this); traverse(1); }
  go(d = 0) { alone(this); const n = d | 0; if (n === 0) location.reload(); else traverse(n); }
}
idl(History);
const history = brand(oCreate(History.prototype), { state: null, restoration: 'auto' });
function changeEntry(h, state, url, replace) {
  if (S(win).dead) fail('SecurityError', 'The page is gone');
  const doc = S(document), data = structuredClone(state);
  let u = doc.url;
  if (url !== null && url !== undefined && str(url) !== '') {
    const p = hUrlParse(usv(url), baseUrl(doc)), q = hUrlParse(doc.url, null);
    if (p === null || [PROTOCOL, USERNAME, PASSWORD, HOST].some((i) => p[i] !== q[i]) || (!/^(https?|file):$/.test(p[PROTOCOL]) && p[HREF].split('#')[0] !== q[HREF].split('#')[0]) || (p[PROTOCOL] === 'file:' && p[PATHNAME] !== q[PATHNAME])) fail('SecurityError', 'The address belongs to another site');
    u = p[HREF];
  }
  if (replace) entries[entryAt] = { url: u, state: data }; else { entries.length = entryAt + 1; entries.push({ url: u, state: data }); entryAt++; }
  h.state = data;
  doc.url = u;
  if (!frame) hHistoryChanged(replace ? 1 : 0, u);
}
function traverse(d) { addTimer(() => { if (!goEntry(d) && !frame) hHistoryGo(d); }, 0, false, []); }
/** Moves between the entries of this document; false = there is none there. */
function goEntry(d) {
  const e = entries[entryAt + d], doc = S(document), old = doc.url;
  if (!e || S(win).dead) return false;
  entryAt += d;
  doc.url = e.url;
  S(history).state = structuredClone(e.state);
  findTarget(doc);
  if (!frame) hHistoryChanged(2, e.url, d);
  dispatch(S(win), win, makeEvent(win.PopStateEvent, 'popstate', { state: S(history).state }));
  if (old.split('#')[0] === e.url.split('#')[0] && old !== e.url) dispatch(S(win), win, makeEvent(HashChangeEvent, 'hashchange', { oldURL: old, newURL: e.url }));
  return true;
}
// There are no plugins; pages still ask.
const noPlugins = (C) => { oDefine(C.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true }); idl(C); return C; };
const PluginArray = noPlugins(class PluginArray { constructor() { illegal(); } get length() { S(this); return 0; } item() { return null; } namedItem() { return null; } refresh() {} });
const MimeTypeArray = noPlugins(class MimeTypeArray { constructor() { illegal(); } get length() { S(this); return 0; } item() { return null; } namedItem() { return null; } });
class Navigator {
  constructor() { illegal(); }
  get userAgent() { return 'Mozilla/5.0 (CyberUniverse; x86_64) CyberWeb/1.0'; }
  get appVersion() { return '5.0 (CyberUniverse; x86_64) CyberWeb/1.0'; }
  get appName() { return 'Netscape'; } get appCodeName() { return 'Mozilla'; } get product() { return 'Gecko'; } get productSub() { return '20030107'; }
  get platform() { return 'CyberUniverse x86_64'; } get vendor() { return ''; } get vendorSub() { return ''; }
  get language() { return 'ro-RO'; } get languages() { return S(this).languages; }
  get onLine() { return true; } get cookieEnabled() { return true; } get hardwareConcurrency() { return 4; } get maxTouchPoints() { return 0; } get webdriver() { return false; }
  get plugins() { return S(this).plugins; } get mimeTypes() { return S(this).mimeTypes; }
  get pdfViewerEnabled() { return false; } get doNotTrack() { return null; }
  get permissions() { return permissions; } get userActivation() { return userActivation; }
  javaEnabled() { return false; } vibrate() { return false; }
  sendBeacon(url, data = undefined) { if (arguments.length < 1) few(1, arguments.length); try { fetch(url, { method: 'POST', body: data ?? undefined, keepalive: true, credentials: 'include', mode: 'no-cors' }).catch(() => {}); return true; } catch (x) { if (x instanceof TypeError) throw x; return false; } }
}
idl(Navigator);

// ---- console

const inspect = (v, depth = 0) => {
  if (typeof v === 'string') return depth ? JSON.stringify(v) : v;
  if (typeof v === 'function') return `[function ${v.name}]`;
  if (typeof v !== 'object' || v === null) return String(v);
  try {
    if (branded(v)) { const s = S(v); if (s.exception) return `${s.name}: ${s.message}`; return s.k === ELEMENT ? `<${s.local}>` : Object.prototype.toString.call(v); }
    if (v instanceof Error) return `${v.name}: ${v.message}`;
    if (depth > 2) return Array.isArray(v) ? '[…]' : '{…}';
    if (Array.isArray(v)) return `[${v.slice(0, 100).map((x) => inspect(x, depth + 1)).join(', ')}]`;
    return `{${Object.keys(v).slice(0, 50).map((k) => `${k}: ${inspect(v[k], depth + 1)}`).join(', ')}}`;
  } catch { return '[object]'; }
};
const counts = new Map(), clocks = new Map();
const print = (...a) => hLog(a.map((x) => inspect(x)).join(' '));
const console = {
  log: print, info: print, warn: print, error: print, debug: print, trace: print, dir: print, dirxml: print, table: print, group: print, groupCollapsed: print, groupEnd() {}, clear() {},
  assert(ok, ...a) { if (!ok) print('Assertion failed:', ...a); },
  count(k = 'default') { const n = (counts.get(str(k)) ?? 0) + 1; counts.set(str(k), n); print(`${str(k)}: ${n}`); }, countReset(k = 'default') { counts.delete(str(k)); },
  time(k = 'default') { clocks.set(str(k), hNow()); }, timeLog(k = 'default') { print(`${str(k)}: ${hNow() - clocks.get(str(k))} ms`); }, timeEnd(k = 'default') { this.timeLog(k); clocks.delete(str(k)); },
};
oDefine(console, Symbol.toStringTag, { value: 'console', configurable: true });

// ---- the global object

if (frame) X.makers.set(frame.doc, makeWrapper);
let document = wrap(frame ? frame.doc : 0);
if (!frame) {
  const s = S(document);
  s.url = hUrl();
  s.view = win;
  s.readyState = 'loading';
  if (!hIsHtml(0)) { oSetProto(document, XMLDocument.prototype); s.contentType = 'application/xhtml+xml'; }
}
class Window extends EventTarget { constructor() { illegal(); } }
idl(Window);
{
  // The named properties object stands between Window.prototype and EventTarget.prototype (HTML 7.2.2.3).
  const named = new Proxy(oCreate(EventTarget.prototype), {
    get(t, k, r) { if (typeof k === 'string' && !(k in t)) { const v = namedOnWindow(k); if (v !== undefined) return v; } return rGet(t, k, r); },
    has(t, k) { return k in t || (typeof k === 'string' && namedOnWindow(k) !== undefined); },
    getOwnPropertyDescriptor(t, k) {
      const d = oGetDesc(t, k);
      if (d || typeof k !== 'string' || k in t) return d;
      const v = namedOnWindow(k);
      return v === undefined ? undefined : { value: v, writable: true, enumerable: false, configurable: true };
    },
    defineProperty() { return false; }, deleteProperty() { return false; }, preventExtensions() { return false; },
  });
  oSetProto(Window.prototype, named);
}
const NAMED_TAGS = new Set(['embed', 'form', 'frameset', 'img', 'object']);
function namedOnWindow(k) {
  if (k === '') return undefined;
  const named = childFrames(S(document)).find((f) => hAttr(f.id, 'name') === k);
  if (named) return contentWindow(named);
  const l = hNamed(S(document).id, k).filter((id) => hAttr(id, 'id') === k || NAMED_TAGS.has(hName(id)[2]));
  if (l.length === 0) return undefined;
  return l.length === 1 ? wrap(l[0]) : collection(() => l);
}
oSetProto(win, Window.prototype);
brand(win, {
  listeners: null, self: win, event: undefined, dead: false, frame: frame?.element ?? null, worker: frame?.worker ?? null, ending: new Set(), registry: globalRegistry,
  api: {
    state: pageState, report: (e, at) => reportException(e, win, at), Function, now: performanceNow,
    /** A script of the page, as text: where it comes from (else this page), its line there. */
    run(text, from = S(document).url, line = 1) { const r = X.running; X.running = win; X.depth++; try { newRealm.script(text, win, from, line); } catch (x) { reportException(x); } finally { X.running = r; } cleanUp(); },
    evaluate(text) { const r = X.running; X.running = win; try { return runText(text); } catch (x) { reportException(x); } finally { X.running = r; } },
    event: (name, type, init) => makeEvent(win[name], type, init),
    get document() { return document; },
    storage: storageOf, navigate,
    open(id, url, contentType) { X.makers.set(id, makeWrapper); document = wrap(id); const s = S(document); s.url = url; s.view = win; s.readyState = 'loading'; s.contentType = contentType; entries.length = 0; entries.push({ url, state: null }); entryAt = 0; return win; },
  },
});
entries.push({ url: frame ? frame.url : S(document).url, state: null });
if (!frame?.worker) X.windows.push(win);
S(win).ending.add(() => { X.resized = X.resized.filter((f) => f !== resized); });
if (frame) { const s = S(document); s.url = frame.url; s.view = win; s.fallbackBase = frame.base; s.origin = frame.origin; s.contentType = frame.contentType; if (frame.loading) s.readyState = 'loading'; }
{
  const navigator = brand(oCreate(Navigator.prototype), { languages: Object.freeze(['ro-RO', 'ro', 'en']), plugins: brand(oCreate(PluginArray.prototype), {}), mimeTypes: brand(oCreate(MimeTypeArray.prototype), {}) });
  const computed = new Map();
  const bar = { visible: true };
  // Numbers of requestAnimationFrame → timers.
  const frames = new Map();
  let lastFrame = 0;
  const functions = {
    setTimeout(f, ms = 0, ...args) { if (arguments.length < 1) few(1, arguments.length); return pageTimer(addTimer(handlerArg(f), ms | 0, false, args, X.nesting)); },
    setInterval(f, ms = 0, ...args) { if (arguments.length < 1) few(1, arguments.length); return pageTimer(addTimer(handlerArg(f), ms | 0, true, args, X.nesting)); },
    clearTimeout(id = 0) { timers.delete(id | 0); },
    clearInterval(id = 0) { timers.delete(id | 0); },
    requestAnimationFrame(f) { if (arguments.length < 1) few(1, arguments.length); if (typeof f !== 'function') throw new TypeError('not a function'); 
      // The next time the screen is drawn (every 16 ms).
      const now = hNow(), id = pageTimer(addTimer(f, (Math.floor(now / 16) + 1) * 16 - now, false, [])), t = timers.get(id), n = ++lastFrame;
      t.at = Math.round(t.at); t.frame = true; planTimer(t.at, t);
      frames.set(n, id);
      if (frames.size > 100) for (const [k, v] of frames) if (!timers.has(v)) frames.delete(k);
      return n;
    },
    cancelAnimationFrame(n) { timers.delete(frames.get(n | 0)); frames.delete(n | 0); },
    requestIdleCallback(f) { if (arguments.length < 1) few(1, arguments.length); return pageTimer(addTimer(() => f({ didTimeout: false, timeRemaining: () => 10 }), 1, false, [])); },
    cancelIdleCallback(id) { timers.delete(id | 0); },
    queueMicrotask(f) { if (arguments.length < 1) few(1, arguments.length); if (typeof f !== 'function') throw new TypeError('not a function'); microtask(() => { try { f(); } catch (x) { reportException(x, homeOf(f)); } }); },
    reportError(e) { if (arguments.length < 1) few(1, arguments.length); reportException(e, win, newRealm.where(e, true)); },
    getComputedStyle(el) { if (arguments.length < 1) few(1, arguments.length); const s = E(el); if (!computed.has(s)) computed.set(s, styleObject({ computed: s })); return computed.get(s); },
    getSelection() { return selection; },
    matchMedia,
    alert(t) { hLog(`[alert] ${t === undefined ? '' : str(t)}`); }, confirm() { return false; }, prompt() { return null; },
    scroll(x, y) { scrollPage(x, y, false); }, scrollTo(x, y) { scrollPage(x, y, false); }, scrollBy(x, y) { scrollPage(x, y, true); },
    focus() {}, blur() {}, close() {}, stop() {}, print() {},
    open(url = '', target = '_blank') { const u = str(url) === '' ? 'about:blank' : hResolve(usv(url), baseUrl(S(document))); if (u === null) fail('SyntaxError', `'${str(url)}' is not a valid address`); let w = null; goTo(win, str(target), u, (x) => { w = x; if (u !== 'about:blank') S(x).api.navigate(u); }); return w; },
    postMessage(message, target, transfer) {
      if (arguments.length < 1) few(1, arguments.length);
      if (S(win).dead && S(win).next) return S(win).next.postMessage(message, target, transfer);
      const from = X.running, m = cloneMessage(message, typeof target === 'object' && target !== null ? target : transfer), origin = originText(S(S(from).api.document)), sender = originOf(S(S(from).api.document));
      const to = typeof target === 'object' && target !== null ? target.targetOrigin ?? '/' : target === undefined ? '/' : str(target);
      if (to !== '*' && to !== '/' && hResolve('/', to) === null) fail('SyntaxError', `'${to}' is not an origin`);
      addTimer(() => {
        const here = originText(S(document));
        if (to === '/' ? here !== origin : to !== '*' && (hResolve('/', to) ?? '').replace(/\/$/, '') !== here) return;
        const { data, ports, failed } = receiveMessage(m);
        const e = messageEvent(failed ? 'messageerror' : 'message', { data, ports, origin, source: windowSeenBy(S(document), from) });
        S(e).from = sender;
        dispatch(S(win), win, e);
      }, 0, false, []);
    },
    fetch,
    structuredClone(v, options = undefined) { if (arguments.length < 1) few(1, arguments.length); return receiveMessage(cloneMessage(v, { transfer: dict(options).transfer })).data; },
    btoa(text) { if (arguments.length < 1) few(1, arguments.length); const t = str(text); for (let i = 0; i < t.length; i++) if (t.charCodeAt(i) > 255) fail('InvalidCharacterError', 'Only Latin-1 text'); return Uint8Array.from(t, (c) => c.charCodeAt(0)).toBase64(); },
    atob(text) {
      if (arguments.length < 1) few(1, arguments.length);
      let t = str(text).replace(/[\t\n\f\r ]+/g, '');
      if (t.length % 4 === 0) t = t.replace(/==?$/, '');
      if (t.length % 4 === 1 || /[^A-Za-z0-9+/]/.test(t)) fail('InvalidCharacterError', 'Not base64');
      let out = '';
      for (const b of Uint8Array.fromBase64(t)) out += String.fromCharCode(b);
      return out;
    },
  };
  const scrollPage = (x, y, by) => {
    const [a, b] = hScroll(null);
    let [l, t] = typeof x === 'object' && x !== null ? [x.left, x.top] : [x, y];
    l = l === undefined ? (by ? 0 : a) : +l || 0; t = t === undefined ? (by ? 0 : b) : +t || 0;
    scrollBox(null, by ? a + l : l, by ? b + t : t);
  };
  for (const k in functions) oDefine(win, k, { value: functions[k], writable: true, enumerable: true, configurable: true });
  const fixed = { window: () => win, document: () => document, location: () => location, top: () => { let w = win; while (S(w).frame) w = docState(S(w).frame).view ?? S(w).parent; return windowSeenBy(S(document), w); } };
  for (const k in fixed) oDefine(win, k, { get: fixed[k], set: k === 'location' ? (v) => { location.href = v; } : undefined, enumerable: true, configurable: !!frame?.worker });
  const replaceable = {
    self: () => win, parent: () => (frame ? windowSeenBy(S(document), frame.parent) : win), frames: () => win, length: () => childFrames(S(document)).length, event: () => S(win).event, performance: () => performance, screen: () => screen, visualViewport: () => visualViewport, scheduler: () => scheduler,
    innerWidth: () => hViewport()[0], innerHeight: () => hViewport()[1], outerWidth: () => hViewport()[0], outerHeight: () => hViewport()[1], devicePixelRatio: () => 1,
    scrollX: () => hScroll(null)[0], scrollY: () => hScroll(null)[1], pageXOffset: () => hScroll(null)[0], pageYOffset: () => hScroll(null)[1], screenX: () => 0, screenY: () => 0,
    screenLeft: () => 0, screenTop: () => 0, locationbar: () => bar, menubar: () => bar, personalbar: () => bar, scrollbars: () => bar, statusbar: () => bar, toolbar: () => bar, origin: () => location.origin, clientInformation: () => navigator,
  };
  for (const k in replaceable) {
    oDefine(win, k, { get: replaceable[k], set(v) { oDefine(win, k, { value: v, writable: true, enumerable: true, configurable: true }); }, enumerable: true, configurable: true });
  }
  let opener = null, windowName = '', status = '';
  const plain = {
    history: [() => history], navigator: [() => navigator], customElements: [() => registry], localStorage: [() => storageOf('local')], sessionStorage: [() => storageOf('session')],
    frameElement: [() => (frame && sameOrigin(S(document), docState(frame.element)) && !S(win).dead ? frame.element.self : null)], closed: [() => false], isSecureContext: [() => /^(https|file):|^http:\/\/(localhost|127\.0\.0\.1|\[::1\])[:/]/.test(S(document).url)], opener: [() => opener, (v) => { opener = v; }], name: [() => windowName, (v) => { windowName = str(v); }],
    status: [() => status, (v) => { status = str(v); }], crossOriginIsolated: [() => false],
  };
  for (const k in plain) oDefine(win, k, { get: plain[k][0], set: plain[k][1], enumerable: true, configurable: true });
  const registry = brand(oCreate(CustomElementRegistry.prototype), globalRegistry);
  S(win).api.registry = () => registry;
  oDefine(win, 'console', { value: console, writable: true, configurable: true });
}
handlerAccessors(win, [...GLOBAL_HANDLERS, ...WINDOW_HANDLERS]);

const constructorFor = (name, X, tag) => {
  const f = { [name](...args) { if (!new.target) throw new TypeError(`${name} needs 'new'`); return X(args); } }[name];
  const ctor = new Proxy(function () {}, { construct: (_, args) => X(args), get: (t, k) => (k === 'name' ? name : k === 'prototype' ? htmlClasses[tag].prototype : rGet(t, k)) });
  oDefine(win, name, { value: ctor, writable: true, configurable: true });
  return f;
};
constructorFor('Image', ([w, h]) => { const e = document.createElement('img'); if (w !== undefined) e.width = w; if (h !== undefined) e.height = h; return e; }, 'img');
constructorFor('Audio', ([src]) => { const e = document.createElement('audio'); e.setAttribute('preload', 'auto'); if (src !== undefined) e.src = src; return e; }, 'audio');
constructorFor('Option', ([text = '', value, defaultSelected = false, selected = false]) => {
  const e = document.createElement('option');
  if (text !== '') e.appendChild(document.createTextNode(text));
  if (value !== undefined) e.setAttribute('value', value);
  if (defaultSelected) e.setAttribute('selected', '');
  e.selected = selected;
  return e;
}, 'option');

// ---- hooks (only the page's own realm talks to bridge.rs)

const fireOn = (target, type, init) => dispatch(S(target), target, makeEvent(Event, type, init));
/** Nodes the parser has put into the page since the last time (only those that somebody here waits for). */
function parsed(ids, end) {
  X.version++;
  fillDeclared(end);
  const before = X.scopedUsed;
  for (const id of ids) {
    const p = hParent(id);
    if (p === null) continue;
    if (hKind(id) === ELEMENT && hName(id)[2] === 'template' && hAttr(id, 'shadowrootmode') !== null && declareShadow(id)) continue;
    if (X.observing) queueTree(S(wrap(p)), [wrap(id)], [], wrap(hPrev(id)), wrap(hNext(id)));
    if (hKind(id) !== ELEMENT) continue;
    const s = S(wrap(id));
    parsedAttributes(s);
    if (X.scopedUsed || hAttr(id, 'customelementregistry') !== null) {
      useScoped();
      // Until now the parser told only about some of the nodes: what is below this one has come with it.
      if (before) parsedRegistry(s, registryOf(S(wrap(p)))); else parsedSubtree(s, registryOf(S(wrap(p))));
    }
    if (X.customElementsUsed && connected(s)) upgradeIfDefined(id);
    if (s.local === 'details' && s.ns === HTML) detailsArrived(s, true);
    if ((s.local === 'iframe' || s.local === 'frame') && connected(s)) createFrame(s);
  }
  return X.declared.length > 0;
}
/** What the parser has put since the last time into templates that became shadow roots. */
function fillDeclared(end) {
  for (const [content, root] of X.declared) moveInto(content, root);
  if (end) X.declared.length = 0;
}
/** The element named by the address's fragment (`:target`). */
function findTarget(d) {
  const m = /#(.+)$/.exec(d.url);
  let e = null;
  if (m) {
    e = firstById(d, m[1]);
    if (!e) try { e = firstById(d, decodeURIComponent(m[1])); } catch { /* not an encoded name */ }
  }
  hTarget(d.id, e ? S(e).id : null);
}
function pageState(id, state) {
  const d = S(wrap(id)), w = d.view;
  X.version++;
  if (state === 'interactive') {
    findTarget(d);
    d.readyState = 'interactive';
    fireOn(d.self, 'readystatechange');
  } else if (state === 'loaded') {
    fireOn(d.self, 'DOMContentLoaded', { bubbles: true });
    if (w && !S(w).dead) addTimer(() => firstFocus(d), 0, false, []);
  }
  else {
    d.readyState = 'complete';
    fireOn(d.self, 'readystatechange');
    if (!w || S(w).dead) return;
    dispatch(S(w), w, makeEvent(Event, 'load'), d.self);
    if (!S(w).dead) fireOn(w, 'pageshow');
  }
}
if (!frame) {
  const on = (name, f) => hOn(name, (...a) => { if (X.freshTxs) endFresh(); return f(...a); });
  on('prepare', (id) => { X.version++; return prepareScript(S(wrap(id)), true) === 'now'; });
  on('parsed', withReactions(parsed));
  const then = Promise.prototype.then, ran = [];
  // `docId` = the document that the script was prepared for: one that moved to another since then does not run.
  on('pageUrl', (id) => S(wrap(id)).url);
  on('scriptStart', (id, docId, module, external, parser, url) => {
    X.version++;
    const s = S(wrap(id)), d = docState(s);
    X.scripts.delete(s);
    if (d.id !== docId || !d.view || S(d.view).dead) return false;
    if (external && !module) {
      if (/^https?:/.test(url) && hAttr(id, 'crossorigin') === null && originOf({ url }) !== originOf(d)) X.muted.add(url); else X.muted.delete(url);
    }
    const r = { d, before: d.currentScript, keeps: module || external, parser };
    d.currentScript = module || rootState(s).host ? null : s.self;
    d.writePoint = null;
    if (r.keeps) d.ignoreWrites = (d.ignoreWrites ?? 0) + 1;
    if (parser) d.parserScript = (d.parserScript ?? 0) + 1;
    ran.push(r);
    X.running = d.view;
    X.depth++;
    return true;
  });
  on('scriptEnd', (id, external) => {
    if (X.depth > 0) X.depth--;
    X.running = win;
    const { d, before, keeps, parser } = ran.pop();
    d.currentScript = before ?? null;
    if (keeps && d.ignoreWrites > 0) d.ignoreWrites--;
    // (A parser still waits for its script while the event is at work: what that writes goes into the page too.)
    if (external) fireOn(wrap(id), 'load');
    if (parser && d.parserScript > 0) d.parserScript--;
  });
  on('scriptFailed', (id, docId, parser) => {
    const s = S(wrap(id)), d = docState(s);
    X.scripts.delete(s);
    if (d.id !== docId || !d.view || S(d.view).dead) return;
    if (parser) { d.parserScript = (d.parserScript ?? 0) + 1; d.writePoint = null; }
    fireOn(s.self, 'error');
    if (parser && d.parserScript > 0) d.parserScript--;
  });
  on('styleModule', (text, w, url) => S(w).api.sheetOf(text, url));
  on('scriptWindow', (id) => docState(S(wrap(id))).view);
  on('goOnWriting', (id) => { X.depth++; try { goOnWriting(S(wrap(id))); } finally { X.depth--; } });
  // A module that still waits for something (`await`): a late error is reported like an early one.
  // Promises rejected while nobody waited for them: the pages are told in a task.
  on('rejections', () => {
    const l = newRealm.rejections(), tell = (w, type, promise, reason, cancelable) => dispatch(S(w), w, S(w).api.event('PromiseRejectionEvent', type, { cancelable, promise, reason }));
    const list = [];
    for (let i = 0; i < l.length; i += 4) {
      const p = l[i], reason = l[i + 1], w = l[i + 2], from = l[i + 3];
      if (!branded(w) || S(w).api === undefined || S(w).dead) continue;
      if (from === undefined) { if (X.told.delete(p)) list.push(() => tell(w, 'rejectionhandled', p, reason, false)); continue; }
      if (X.muted.has(from)) continue;
      list.push(() => {
        if (newRealm.handled(p) || S(w).dead) return;
        if (tell(w, 'unhandledrejection', p, reason, true)) hLog(`Uncaught (in promise) ${errorText(reason)}`);
        if (!newRealm.handled(p)) X.told.add(p);
      });
    }
    if (list.length === 0) return false;
    addTimer(() => { hTold(); for (const f of list) f(); }, 0, false, []);
    return true;
  });
  // A module that still waits for something (`await`): a late error is reported like an early one.
  // Promises rejected while nobody waited for them.
  on('rejections', () => {
    const l = newRealm.rejections(), tell = (w, type, promise, reason, cancelable) => dispatch(S(w), w, S(w).api.event('PromiseRejectionEvent', type, { cancelable, promise, reason }));
    for (let i = 0; i < l.length; i += 4) {
      const p = l[i], reason = l[i + 1], w = l[i + 2], from = l[i + 3];
      if (S(w).dead || S(w).api === undefined) continue;
      if (from === undefined) { if (X.told.delete(p)) tell(w, 'rejectionhandled', p, reason, false); continue; }
      if (newRealm.handled(p) || X.muted.has(from)) continue;
      if (tell(w, 'unhandledrejection', p, reason, true)) hLog(`Uncaught (in promise) ${errorText(reason)}`);
      if (!newRealm.handled(p)) X.told.add(p);
    }
  });
  on('moduleWaits', (p, w) => { rApply(then, p, [undefined, (e) => { if (!S(w).dead) reportException(e, w); }]); });
  on('error', (message, value, known, id) => reportException(known ? value : new SyntaxError(message.replace(/^SyntaxError: /, '')), (id === null ? null : docState(S(wrap(id))).view) ?? X.workerStarting ?? win));
  on('runTimer', runTimer);
  on('nextTimer', () => { const t = nextTimer(); return t === null ? null : Math.max(0, t.at - hNow()); });
  on('state', pageState);
  on('resized', () => { for (const f of [...X.resized]) f(); });
  on('scrolled', (id) => scrolled(id));
  on('frameOpen', openFrame);
  on('frameLoaded', frameLoaded);
  on('network', networkAnswer);
  on('unused', dropUnused);
  on('networkStart', networkStart);
  on('networkData', networkData);
  on('networkEnd', networkEnd);
  on('go', goEntry);
  on('resource', resourceLoaded);
  on('socket', socketEvent);
  on('leave', (now) => {
    if (now) { dispatch(S(win), win, makeEvent(win.PageTransitionEvent, 'pagehide'), document); dispatch(S(win), win, makeEvent(Event, 'unload'), document); return true; }
    const e = makeEvent(BeforeUnloadEvent, 'beforeunload', { cancelable: true });
    return dispatch(S(win), win, e) && !S(e).answer;
  });
}
