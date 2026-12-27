// The window: timers, location, navigator, console, the hooks called by bridge.rs.

/** The time since the page began, coarsened to 5 µs (HR Time, "coarsen time"): no finer clock for timing attacks. */
function performanceNow(at = hNow()) { return Math.floor((at - startTime) * 200) / 200; }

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
  if (typeof f === 'string') { const from = newRealm.here(); if (from !== '' && !X.muted.has(from)) t.from = from; t.tag = newRealm.tag(); }
  timers.set(id, t);
  if (S(win)?.frozen) { t.left = ms; t.at = Infinity; } else planTimer(t.at, t);
  return id;
}
// X.plan: a binary heap with the moments of the timers; those of deleted timers are dropped when they reach the top.
const sooner = (a, b) => a.at < b.at || (a.at === b.at && (a.t.first === b.t.first ? a.t.id < b.t.id : a.t.first === true));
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
/** (A worker that is closing starts no timer.) */
const pageTimer = (id) => { const t = timers.get(id); if (t) t.page = true; return id; };
/** (Nothing runs in a window that is gone.) */
const aliveTimer = (id) => { if (S(win).dead) timers.delete(id); return id; };
const handlerArg = (f) => (typeof f === 'function' ? f : str(f));
/** May this text be run later (`setTimeout('…')`)? */
const laterStops = (f) => X.policed && typeof f !== 'function' && compileStops(str(f));
const laterText = (f, k) => (X.trusting && typeof f !== 'function' ? compliant('TrustedScript', f, `${frame?.worker ? 'WorkerGlobalScope' : 'Window'} ${k}`) : f);
/** Timers belong to the window they are called on, which may be another one than that of the function. */
const timerWindow = (o) => { if (!X.framed || o === undefined || o === null || o === win || !branded(o)) return null; const w = X.windows.find((x) => x === o || S(x).outer === o); return w && w !== win && reaches(S(document), S(S(w).api.document)) ? w : null; };
function nextTimer() {
  const h = X.plan;
  while (h.length > 0) {
    const { at, t } = h[0];
    if (timers.get(t.id) === t && t.at === at) return t;
    unplanTimer();
  }
  return null;
}
/** Runs `f` when the next frame is drawn, ahead of the callbacks of `requestAnimationFrame`. */
function beforeFrame(f) {
  const now = hNow(), at = Math.round((Math.floor(now / 16) + 1) * 16) - 0.5, id = addTimer(() => { X.early = at - 0.25; try { f(); } finally { X.early = undefined; } }, at - now, false, []), t = timers.get(id);
  if (t) { t.at = at; planTimer(at, t); }
}
/** The page of a view transition is not drawn while its function changes it ("rendering suppression", CSS View Transitions 1). */
const changing = (d) => { const v = d.viewing; return v !== undefined && v !== null && v.phase === 'waiting' && v.old !== undefined && v.result === undefined; };
function runTimer() {
  const t = nextTimer(), now = hNow();
  if (t === null || t.at > now) return false;
  // Nothing is drawn while the page waits for its styles.
  if (t.frame && (renderBlocked(S(S(t.win).api.document)) || changing(S(S(t.win).api.document)))) { t.at = now + 16; planTimer(t.at, t); return true; }
  if (t.repeat) { t.nested++; t.at = now + Math.max(t.ms, t.nested > 5 ? 4 : 0); planTimer(t.at, t); } else timers.delete(t.id);
  X.nesting = t.nested + 1;
  X.turn = (X.turn ?? 0) + 1;
  const w = S(t.win), running = X.running;
  X.running = t.win;
  // The browser's own tasks (`page` not set) let the promise jobs run between the listeners they call.
  const at = t.page && X.depth === 0 ? hWork(0) : 0;
  if (t.page) X.depth++;
  try {
    if (typeof t.f === 'function') {
      // All the frames drawn together have the same time.
      if (t.frame) { if (X.frameAt !== t.at) { X.frameAt = t.at; X.frameNow = hWork(3); X.slow.look = 0; X.slow.asked = t.count; } else if (t.count < X.slow.asked) X.slow.asked = t.count; X.inFrame = true; try { rApply(t.f, outside(t.win), [w.api.now(X.frameNow)]); } finally { X.inFrame = false; } } else rApply(t.f, outside(t.win), t.args);
    }
    else w.api.run(t.f, t.from, 1, t.tag);
  } catch (x) { reportException(x, t.page ? homeOf(t.f, t.win) : t.win); } finally { X.nesting = 0; X.running = running; }
  if (t.page) { cleanUp(); if (at !== 0) left(at, 'user-callback', t.frame ? 'FrameRequestCallback' : t.repeat ? 'TimerHandler:setInterval' : 'TimerHandler:setTimeout', typeof t.f === 'function' ? t.f : undefined, t.win); }
  return true;
}

// ---- localStorage and sessionStorage (HTML 12.2): one map per site, shared by its frames; the page engine keeps them

const QUOTA = 5 * 1024 * 1024;
/** The map of this document's site: { map, size }. */
function area(kind, o = storeKey()) {
  if (o.startsWith('null:')) fail('SecurityError', 'This document has no storage');
  // Each tab has a session of its own; the page engine keeps that of the page.
  const tab = kind === 'local' ? null : tabOf(win), key = tab ? `session${tab.tab} ${o}` : `local ${o}`;
  let a = X.storage.get(key);
  if (!a) {
    const map = new Map(), old = tab?.tab ? [...(tab.session.get(o) ?? [])].flat() : hStored(kind === 'local', o);
    let size = 0;
    for (let i = 0; i + 1 < old.length; i += 2) { map.set(old[i], old[i + 1]); size += old[i].length + old[i + 1].length; }
    X.storage.set(key, (a = { map, size, kind, origin: o, tab, kept: !tab?.tab }));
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
  if (a.kept) hStore(a.kind === 'local', a.origin, k, v);
  storageEvent(s, k, old, v);
}
function storageEvent(s, key, oldValue, newValue) {
  const url = S(document).url;
  X.windows = X.windows.filter((w) => !S(w).dead);
  for (const w of X.windows) {
    if (w === win || (S(w).api.storeKey() !== s.a.origin && !S(w).api.holds?.(s.a)) || (s.a.tab && tabOf(w) !== s.a.tab)) continue;
    S(w).api.task(() => { if (!S(w).dead) dispatch(S(w), w, S(w).api.event('StorageEvent', 'storage', { key, oldValue, newValue, url, storageArea: S(w).api.storage(s.a.kind, s.a) })); });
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
    if (a.kept) hStore(a.kind === 'local', a.origin, null, null);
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
function newStorage(kind, key = undefined) {
  const a = area(kind, key), o = makeList(Storage.prototype, storageHandler, { a });
  // (What was given by `requestStorageAccess` hears of the changes too.)
  if (key !== undefined) { (S(win).given ??= new Map()).set(a, o); S(win).api.holds = (x) => S(win).given.has(x); S(win).api.storage = (k, x) => S(win).given.get(x) ?? storageOf(k); }
  return o;
}
const storageOf = (kind) => (kind === 'local' ? (localStore ??= newStorage(kind)) : (sessionStore ??= newStorage(kind)));
let localStore = null, sessionStore = null;
const cookieText = () => hCookies(S(document).url, cookieSideOf(S(document)));
const setCookie = (text) => { hSetCookie(S(document).url, text, cookieSideOf(S(document))); for (const w of X.windows) if (!S(w).dead) S(w).api.cookiesMoved?.(); };

// ---- location, history, navigator, screen

const urlParts = () => /^([a-z][a-z0-9+.-]*:)(?:\/\/([^/?#]*))?([^?#]*)(\?[^#]*)?(#.*)?$/i.exec(S(document).url) ?? ['', '', '', '', '', ''];
/** A part of the address changes and the page goes there. */
const goPart = (i, v) => { if (!S(win).dead) navigate(hUrlSet(S(document).url, i, v)[HREF], early()); };
/** Until a page has loaded, its scripts send it elsewhere without a trace in the history (unless the user clicked). */
const early = () => S(document).whole !== true && !userActive();
/** The state of `location`; other objects are refused. */
const placeOf = (v) => { const s = S(v); if (!s.place) throw new TypeError('Illegal invocation'); return s; };
class Location {
  constructor() { illegal(); }
  get href() { placeOf(this); return S(document).url; }
  set href(v) { placeOf(this); navigate(str(v), early()); }
  get origin() { placeOf(this); if (S(document).url.startsWith('blob:')) return originOfUrl(S(document).url); const m = urlParts(); return m[2] === undefined ? 'null' : `${m[1]}//${m[2]}`; }
  get protocol() { placeOf(this); return urlParts()[1]; }
  set protocol(v) {
    placeOf(this);
    const t = str(v).replace(/[\t\n\r]/g, '');
    if (!/^[a-z][a-z0-9+.-]*(:|$)/i.test(t)) fail('SyntaxError', 'This is not a protocol');
    const u = hUrlSet(S(document).url, PROTOCOL, t);
    // (Between a site and something else there is no way through this door.)
    if (u[PROTOCOL] === `${lower(t).split(':')[0]}:` && /^https?:$/.test(u[PROTOCOL]) && !S(win).dead) navigate(u[HREF], early());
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
    const u = hUrlSet(S(document).url, HASH, t);
    if (u[HASH] !== this.hash && !S(win).dead && !S(win).unloaded) toFragment(u[HASH] === '' ? `${u[HREF].split('#')[0]}#` : u[HREF], early());
  }
  /** The origins of the pages around this one, the nearest first. */
  get ancestorOrigins() {
    const t = placeOf(this), list = S(win).dead ? t.none ??= [] : S(win).around ??= [];
    if (t.around !== list) { t.around = list; t.origins = makeList(DOMStringList.prototype, stringListHandler, { items: list }); }
    return t.origins;
  }
  assign(u) { placeOf(this); if (arguments.length < 1) few(1, arguments.length); navigate(str(u), early()); }
  replace(u) { placeOf(this); if (arguments.length < 1) few(1, arguments.length); navigate(str(u), true); }
  reload() { placeOf(this); reloadPage(); }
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
newRealm.fix(location, 1);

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
    const u = hAttr(s.id, 'href') ?? (s.ns === SVG ? s.self.getAttributeNS('http://www.w3.org/1999/xlink', 'href') : null), r = u === null ? null : docResolve(u, docState(s));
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
function navigate(v, replace = false, how = undefined) {
  if (S(win).dead || S(win).unloaded) return;
  // (Whoever holds `navigation` of a page of its own site may use it.)
  if (!how?.api && caller() !== win && S(S(caller()).api.document).sandbox && !mayMove(caller(), win)) fail('SecurityError', 'This frame may not take the page somewhere else');
  // (Addresses are read from where the script began, "entry settings"; who asks is the one that calls.)
  const doc = S(document), old = doc.url;
  let u = docResolve(usv(v), S(S(entryWindow()).api.document));
  if (u === null) fail('SyntaxError', `'${v}' is not a valid address`);
  if (X.handlers) u = handledBy(u);
  if (u.includes('#') && u.split('#')[0] === old.split('#')[0]) { toFragment(u, (replace || u === old) && !how?.push, how); return; }
  if (tooMany()) return;
  if (tabHolder(win) !== X.tab) { goFrame(tabHolder(win), u, false, { by: S(S(caller()).api.document), ...how, replace: replace || how?.replace }); return; }
  const by = how?.by ?? S(S(caller()).api.document);
  if (X.trusting && u.startsWith('javascript:') && (u = trustedGoing(by, u)) === null) return;
  if (X.policed && goingStops(by, u)) return;
  if (u.startsWith('javascript:')) { runScriptUrl(u); return; }
  // (A page that wants https has it for its own site and for its forms.)
  if (S(win).nav && !S(win).nav.goingTo({ type: (replace || (u === old && !how?.form)) && !how?.push ? 'replace' : 'push', url: u, user: how?.user && !!X.trustedClick, source: sourceFor(how, doc), form: fieldsFor(how) })) return;
  if (X.policed && u.startsWith('http:') && upgrades(by)) { const p = hUrlParse(u, null); if (how?.form || p[HOSTNAME] === hUrlParse(by.url, null)?.[HOSTNAME]) u = toHttps(p); }
  hNavigate(u, 'GET', null, '', replace || doc.readyState !== 'complete', false, userActive(), null, ...comesFrom(by, how?.policy, u));
}
/** What the page engine has to know about who asks for a page: its referrer and whose cookies may go. */
function comesFrom(d, policy, u, method = 'GET') { const p = hUrlParse(u, null); return [p ? referrerText(referrerUrl(d), policy || policyOf(d), p) ?? '' : '', cookieSide({ doc: d, top: true, method }, [u])]; }
function runScriptUrl(u) {
  let code;
  try { code = decodeURIComponent(u.slice(11)); } catch { code = u.slice(11); }
  addTimer(() => S(win).api.run(code), 0, false, []);
}
function toFragment(u, replace, how = undefined) {
  if (tooMany()) return;
  const doc = S(document), old = doc.url, holder = tabHolder(win), before = holder.entry, { nav } = S(win);
  if (nav && !nav.goingTo({ type: replace ? 'replace' : 'push', url: u, same: true, state: before.navState, user: how?.user && !!X.trustedClick, source: sourceFor(how, doc) })) return;
  const from = nav ? nav.objOf(before) : null;
  S(history).state = null;
  doc.url = u;
  before.place = placeNow();
  const e = record(holder, replace || !!S(win).initial, u, doc.id, { navState: before.navState });
  if (replace) e.key = before.key;
  if (nav) { nav.entered(replace ? 'replace' : 'push', from); if (S(win).dead || holder.entry !== e) return; }
  revealFor(doc);
  showTarget(doc);
  // (An entry that is new for the document is told, even if only the fragment is new; HTML 7.4.6.2.)
  dispatch(S(win), win, makeEvent(win.PopStateEvent, 'popstate', { state: null }));
  if (S(win).dead) return;
  if (u !== old) addTimer(() => dispatch(S(win), win, makeEvent(HashChangeEvent, 'hashchange', { oldURL: old, newURL: u })), 0, false, []);
}
/** A link was followed (`a`, `area`). */
function followLink(a) {
  const s = S(a), d = docState(s), v = d.view, url = s.ns === SVG ? svgAttr(s, 'href') : hAttr(s.id, 'href');
  if (!v || S(v).dead || url === null || (s.local === 'area' && !connected(s))) return;
  const u = docResolve(url, d), download = hAttr(s.id, 'download');
  if (u === null) return;
  // (What the link says of its address is what it said when it was followed.)
  const policy = linkPolicy(s), target = targetOf(s), linked = linkedBy(s, target);
  if (download !== null) { const n = S(v).nav; if (n && !n.goingTo({ type: 'push', url: u, user: !!X.trustedClick, source: s.self, download })) return; hNavigate(u, 'GET', null, '', false, false, userActive(), download, ...comesFrom(d, policy, u), false, fetchFacts(d, u)); return; }
  goTo(v, target, u, (w) => S(w).api.navigate(u, false, { by: d, policy, user: userActive(), source: s.self }), { linked, policy });
}
/** The headers that tell a server who asks for a file to keep. */
const fetchFacts = (d, u) => { const l = []; fetchMetadata(l, { doc: d, mode: 'no-cors', dest: '' }, [u]); return l.map(([k, v]) => `${k}: ${v}`).join('\n'); };
/** The referrer policy a link asks for. */
function linkPolicy(s) { if (hTokens(lower(hAttr(s.id, 'rel') ?? '')).includes('noreferrer')) return 'no-referrer'; const p = lower(hAttr(s.id, 'referrerpolicy') ?? ''); return REFERRER_POLICIES.has(p) ? p : ''; }
/** "Get an element's target": its own (`said`), else that of `<base target>`. */
function targetOf(s, said = hAttr(s.id, 'target')) {
  if (said === null || said === '') for (const id of hByTag(docState(s).id, 'base')) { said = hName(id)[0] === HTML ? hAttr(id, 'target') : null; if (said !== null) break; }
  // (A name made of a piece of the page that was not closed in time tells it to nobody.)
  return said === null ? '' : /[\t\n\r]/.test(said) && said.includes('<') ? '_blank' : said;
}
/** Can the page opened by this link or form reach this one (`rel`, `target=_blank`)? */
function linkedBy(s, target = targetOf(s)) {
  const rel = hTokens(lower(hAttr(s.id, 'rel') ?? ''));
  return !rel.includes('noopener') && !rel.includes('noreferrer') && (lower(target) !== '_blank' || rel.includes('opener'));
}
/** Finds the window named by `target`, or opens a tab, and lets `go(window, is it new)` work on it. Gives back the
 *  window; null = there is none here (the page engine was asked to open a tab that this page cannot reach). */
function goTo(from, target, u, go, { method = 'GET', body = null, type = '', linked = true, policy = '' } = {}) {
  const t = lower(target), d = S(S(from).api.document);
  let w = null;
  if (t === '' || t === '_self') w = from;
  else if (t === '_parent') w = S(from).frame ? docState(S(from).frame).view : from;
  else if (t === '_top') w = topOf(from);
  else if (t !== '_blank') {
    // First below this window, then in its tab, then in the tabs that can reach it.
    const { group } = tabOf(from), l = X.windows.filter((x) => !S(x).dead && holderName(tabHolder(x)) === target && tabOf(x).group === group && !tabOf(x).closing);
    const under = (x) => { for (let y = x; ; y = docState(S(y).frame).view) { if (y === from) return true; if (!S(y).frame) return false; } };
    w = l.find(under) ?? l.find((x) => topOf(x) === topOf(from)) ?? l[0] ?? null;
  }
  // A sandboxed frame may not open windows or take the page around it somewhere else.
  if (w !== null) { if (!mayMove(from, w)) return null; go(w, false); return w; }
  if (d.sandbox && !d.sandbox.has('allow-popups')) return null;
  // (Nor does a frame of another site get a window that it can reach, when the page around it wants to be alone.)
  if (linked && S(from).frame) { const top = S(S(topOf(from)).api.document); if (top.coop?.v.startsWith('same-origin') && top.coop.v !== 'same-origin-allow-popups' && !sameOrigin(d, top)) { linked = false; target = '_blank'; } }
  w = newTab(from, t === '_blank' || target === '_blank' ? '' : target, linked);
  if (w === null) hNavigate(u, method, body, type, false, true, userActive(), null, ...comesFrom(d, policy, u, method)); else go(w, true);
  return w;
}
/** The third argument of `window.open`: { name: value } (HTML 7.2.2.1). */
function windowFeatures(text) {
  const out = {}, sep = /[\t\n\f\r =,]/;
  for (let i = 0; i < text.length;) {
    let name = '', value = '';
    while (i < text.length && sep.test(text[i])) i++;
    while (i < text.length && !sep.test(text[i])) name += lower(text[i++]);
    while (i < text.length && text[i] !== '=' && text[i] !== ',' && sep.test(text[i])) i++;
    if (text[i] === '=') {
      while (i < text.length && text[i] !== ',' && sep.test(text[i])) i++;
      while (i < text.length && !sep.test(text[i])) value += lower(text[i++]);
    }
    if (name !== '') out[{ screenx: 'left', screeny: 'top', innerwidth: 'width', innerheight: 'height' }[name] ?? name] = value;
  }
  return out;
}
const featureOn = (v) => v !== undefined && (v === '' || v === 'yes' || v === 'true' || (parseInt(v, 10) || 0) !== 0);
function openWindow(url, target, features) {
  // (Nor from the last events of a page.)
  if (S(win).dead || X.leaves) return null;
  const from = entryWindow(), u = url === '' ? null : docResolve(url, S(S(from).api.document));
  if (url !== '' && u === null) fail('SyntaxError', `'${url}' is not a valid address`);
  const f = windowFeatures(features), referrer = !featureOn(f.noreferrer), linked = referrer && !featureOn(f.noopener);
  const how = { by: S(S(from).api.document), policy: referrer ? '' : 'no-referrer', user: userActive() };
  let apart = !linked;
  const w = goTo(win, target === '' ? '_blank' : target, u ?? 'about:blank', (x, fresh) => {
    if (fresh) {
      apart = S(x).tab.opener === null;
      // What was asked for its size and place, and whether it is a small window without bars (a "popup").
      const t = S(x).tab, n = (k) => { const m = /^[+-]?\d+/.exec(f[k] ?? ''); return m ? parseInt(m[0], 10) : 0; }, names = Object.keys(f).filter((k) => k !== 'noopener' && k !== 'noreferrer');
      t.size = [n('width') !== 0 ? Math.max(n('width'), 100) : hViewport()[0], n('height') !== 0 ? Math.max(n('height'), 100) : hViewport()[1], Math.max(n('left'), 0), Math.max(n('top'), 0)];
      // ("Is a popup requested", HTML 7.2.2.1.)
      const on = (k, missing) => (f[k] === undefined ? missing : featureOn(f[k]));
      t.popup = linked && names.length > 0 && (f.popup !== undefined ? featureOn(f.popup) : (!on('location', false) && !on('toolbar', false)) || !on('menubar', false) || !on('resizable', true) || !on('scrollbars', false) || !on('status', false)); if (u !== null && u !== 'about:blank') goFrame(S(x).tab, u, true, how); return; }
    if (u !== null) S(x).api.navigate(u, false, how);
    if (linked && x !== win) tabHolder(x).opener = tabHolder(win);
  }, { linked, policy: how.policy });
  return w !== null && !apart ? windowSeenBy(S(document), w) : null;
}

/** The state of `history`; when the page is gone nothing of it can be read. */
/** (A method taken from another window works on the history of its own.) */
const alone = (h) => { const s = S(h); if (S(s.w).dead) fail('SecurityError', 'The page is gone'); return s; };
class History {
  constructor() { illegal(); }
  get length() { const t = tabOf(alone(this).w); return stepsOf(t).length + (t.tab ? 0 : hHistoryOthers()); }
  get state() { return alone(this).state; }
  get scrollRestoration() { return tabHolder(alone(this).w).entry.restoration ?? 'auto'; }
  set scrollRestoration(v) { const t = str(v), { w } = alone(this); if (t === 'auto' || t === 'manual') tabHolder(w).entry.restoration = t; }
  pushState(state, unused, url = null) { if (arguments.length < 2) few(2, arguments.length); S(this).change(S(this), state, url, false); }
  replaceState(state, unused, url = null) { if (arguments.length < 2) few(2, arguments.length); S(this).change(S(this), state, url, true); }
  back() { alone(this).travel(-1); }
  forward() { alone(this).travel(1); }
  go(d = 0) { alone(this).travel(d | 0); }
}
idl(History);
const history = brand(oCreate(History.prototype), { state: null, w: win, change: (...a) => changeEntry(...a), travel(n) { if (n !== 0) traverse(n); else if (!tooMany()) location.reload(); } });
/** A page that goes somewhere again and again (a loop) would leave no time for anything else: more than 200 in 10 s are not done. */
function tooMany() {
  const s = S(win), now = hNow(), c = s.moves && now - s.moves.since < 10000 ? s.moves : (s.moves = { since: now, n: 0 });
  if (++c.n <= 200) return false;
  if (c.n === 201) hLog('the page goes somewhere too often: what is more than 200 times in 10 seconds is not done');
  return true;
}
function changeEntry(h, state, url, replace) {
  if (S(win).dead) fail('SecurityError', 'The page is gone');
  // (What the history keeps is kept "for storage": HTML 7.4.4.)
  const doc = S(document), data = structuredClone(state, true);
  let u = doc.url;
  if (url !== null && url !== undefined && str(url) !== '') {
    const p = hUrlParse(usv(url), baseUrl(doc)), q = hUrlParse(doc.url, null);
    if (p === null || [PROTOCOL, USERNAME, PASSWORD, HOST].some((i) => p[i] !== q[i]) || (!/^(https?|file):$/.test(p[PROTOCOL]) && p[HREF].split('#')[0] !== q[HREF].split('#')[0]) || (p[PROTOCOL] === 'file:' && p[PATHNAME] !== q[PATHNAME])) fail('SecurityError', `A history state object with URL '${str(url)}' cannot be created in a document with origin '${originText(doc)}' and URL '${doc.url}'.`);
    u = p[HREF];
  }
  if (tooMany()) return;
  const s = tabHolder(win), { nav } = S(win), old = s.entry;
  if (nav && !nav.goingTo({ type: replace ? 'replace' : 'push', url: u, same: true, classic: { state: data }, state: replace ? old.navState : undefined })) return;
  const from = nav ? nav.objOf(old) : null;
  h.state = data;
  doc.cookieUrl ??= doc.url;
  doc.url = u;
  old.place = placeNow();
  // (Nothing is added to the first empty page of a window.)
  replace ||= !!S(win).initial;
  const e = record(s, replace, u, doc.id, { state: data, nested: null, navState: replace ? old.navState : undefined });
  if (replace) e.key = old.key;
  if (nav) nav.entered(replace ? 'replace' : 'push', from);
}
/** Would that step change the pages around this frame, when its `sandbox` does not let it do that? */
function movesOthers(t, step) {
  const { sandbox } = S(document);
  let out = false;
  if (sandbox && !sandbox.has('allow-top-navigation')) eachHolder(t, (s) => { const x = entryAtStep(s.hist, step); if (x !== null && x !== s.entry) { let w = s.frame; while (w !== win && S(w).frame) w = docState(S(w).frame).view; if (w !== win) out = true; } });
  return out;
}
/** `history.go`: each one starts from where the one before it, not done yet, is going to, not from what the page does meanwhile. */
function traverse(d) {
  if (tabHolder(win)?.leaving || tooMany()) return;
  const t = tabOf(win), before = t.aim && !S(t.aim.w).dead ? t.aim : null, step = stepFrom(t, before?.step ?? t.at, d), aim = step === undefined ? null : (t.aim = { step, w: win });
  // (A page that was on its way to a frame that this will change must not come first.)
  if (aim !== null && !movesOthers(t, step)) eachHolder(t, (s) => { const e = entryAtStep(s.hist, step); if (e !== null && e !== s.entry && s.going && !s.going.entry && !s.going.script) dropGoing(s); });
  addTimer(() => {
    const more = aim !== null && t.aim !== aim && t.aim && !S(t.aim.w).dead;
    if (t.aim === aim) t.aim = undefined;
    // (A page that is on its way out goes nowhere else.)
    if (S(win).dead || (t.going?.entry && t.frame === win)) return;
    // (Another one is to come: the pages of the frames on the way there are not asked for.)
    if (more && bringsPages(t, step)) return;
    if (aim !== null && movesOthers(t, step)) return;
    if (aim !== null) moveTo(t, step); else if (!moveBy(t, d) && !t.tab) hHistoryGo(d);
  }, 0, false, []);
}
/** The history has gone from an entry of this document (`from`) to another one. */
function movedTo(e, from, turn = undefined) {
  const doc = S(document), { nav } = S(win);
  from.place = turn?.place ?? placeNow();
  doc.url = e.url;
  const state = S(history).state = structuredClone(e.state);
  findTarget(doc);
  if (nav) { nav.entered('traverse', nav.objOf(from)); if (S(win).dead) return; }
  dispatch(S(win), win, makeEvent(win.PopStateEvent, 'popstate', { state }));
  if ((!turn || turn.state === 'none') && !S(win).dead && tabHolder(win).entry === e) backToPlace(e.place);
  if (!S(win).dead && from.url.split('#')[0] === e.url.split('#')[0] && from.url !== e.url) dispatch(S(win), win, makeEvent(HashChangeEvent, 'hashchange', { oldURL: from.url, newURL: e.url }));
}
// There are no plugins; pages still ask.
const noPlugins = (C) => { oDefine(C.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true }); idl(C); return C; };
const PluginArray = noPlugins(class PluginArray { constructor() { illegal(); } get length() { S(this); return 0; } item() { return null; } namedItem() { return null; } refresh() {} });
const MimeTypeArray = noPlugins(class MimeTypeArray { constructor() { illegal(); } get length() { S(this); return 0; } item() { return null; } namedItem() { return null; } });
class Plugin { constructor() { illegal(); } get name() { return S(this).name; } get description() { return S(this).description; } get filename() { return S(this).filename; } get length() { return S(this).types.length; } item(index) { if (arguments.length < 1) few(1, arguments.length); return S(this).types[index >>> 0] ?? null; } namedItem(name) { if (arguments.length < 1) few(1, arguments.length); return S(this).types.find((t) => t.type === str(name)) ?? null; } }
class MimeType { constructor() { illegal(); } get type() { return S(this).type; } get description() { return S(this).description; } get suffixes() { return S(this).suffixes; } get enabledPlugin() { return S(this).plugin; } }
oDefine(Plugin.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true }); idl(Plugin); idl(MimeType);
const SAFE_SCHEMES = new Set('bitcoin cabal dat did dweb ethereum ftp ftps geo hyper im ipfs ipns irc ircs magnet mailto matrix mms news nntp openpgp4fpr sftp sip sms smsto ssb ssh tel urn webcal wtai xmpp'.split(' '));
/** "Normalize protocol handler parameters": the pages of a site may open links of this kind (`mailto:` in a mail site). */
function handlerFor(scheme, url) {
  const k = lower(str(scheme)), u = usv(url);
  if (!SAFE_SCHEMES.has(k) && !/^web\+[a-z]+$/.test(k)) fail('SecurityError', `Links of the kind '${k}' are not given to sites`);
  if (!u.includes('%s')) fail('SyntaxError', "'%s' is missing: the place of the link in the address");
  const p = docResolve(u, S(document));
  if (p === null) fail('SyntaxError', `'${u}' is not a valid address`);
  const q = hUrlParse(p, null);
  if (!/^https?:$/.test(q[PROTOCOL]) || q[ORIGIN] !== originOf(S(document))) fail('SecurityError', 'The address belongs to another site');
  return [k, p];
}
/** The page that opens this link, if a site does. */
function handledBy(u) {
  const t = X.handlers?.get(u.slice(0, u.indexOf(':')));
  return t === undefined ? u : hResolve(t.replace('%s', encodeURIComponent(u)), null) ?? u;
}
class Navigator {
  constructor() { illegal(); }
  get userAgent() { return 'Mozilla/5.0 (CyberUniverse; x86_64) CyberWeb/1.0'; }
  get appVersion() { return '5.0 (CyberUniverse; x86_64) CyberWeb/1.0'; }
  get appName() { return 'Netscape'; } get appCodeName() { return 'Mozilla'; } get product() { return 'Gecko'; } get productSub() { return '20030107'; }
  get platform() { return 'CyberUniverse x86_64'; } get vendor() { return ''; } get vendorSub() { return ''; }
  get language() { return 'ro-RO'; } get languages() { return S(this).languages; }
  get onLine() { S(this); return !X.offline; } get cookieEnabled() { return true; } get hardwareConcurrency() { return 4; } get maxTouchPoints() { S(this); return hasTouch ? 5 : 0; } get webdriver() { return false; }
  get plugins() { return S(this).plugins; } get mimeTypes() { return S(this).mimeTypes; }
  get pdfViewerEnabled() { return false; } get doNotTrack() { return null; }
  get permissions() { return permissions; } get userActivation() { return userActivation; }
  javaEnabled() { return false; } vibrate() { return false; }
  sendBeacon(url, data = undefined) {
    S(this);
    if (arguments.length < 1) few(1, arguments.length);
    const u = hUrlParse(usv(url), baseUrl(S(document)));
    if (u === null || !/^https?:$/.test(u[PROTOCOL])) throw new TypeError(`'${str(url)}' is not an address for a beacon`);
    // What is sent in other ways than a form could do needs the other site's permission (CORS).
    const q = new Request(u[HREF], { method: 'POST', body: data ?? undefined, keepalive: true, credentials: 'include' }), type = headerOf(S(S(q).headers).list, 'content-type'), size = S(q).body?.bytes?.length ?? 0;
    if (type === null || safelisted('content-type', type)) S(q).mode = 'no-cors';
    // (64 KB for all that is on its way.)
    if (size + (S(win).beacons ?? 0) > 65536) return false;
    S(win).beacons = (S(win).beacons ?? 0) + size;
    fetch(q).catch(() => {}).then(() => { S(win).beacons -= size; });
    return true;
  }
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
  assert(ok = false, ...a) { if (!ok) print('Assertion failed:', ...a); },
  count(k = 'default') { const n = (counts.get(str(k)) ?? 0) + 1; counts.set(str(k), n); print(`${str(k)}: ${n}`); }, countReset(k = 'default') { counts.delete(str(k)); },
  time(k = 'default') { clocks.set(str(k), hNow()); }, timeStamp() {}, timeLog(k = 'default') { print(`${str(k)}: ${hNow() - clocks.get(str(k))} ms`); }, timeEnd(k = 'default') { console.timeLog(k); clocks.delete(str(k)); },
};
oSetProto(console, {});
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
class BarProp { constructor() { illegal(); } get visible() { S(this); return S(win).dead ? false : !S(topOf(win)).tab.popup; } }
idl(BarProp);
class Window extends EventTarget { constructor() { illegal(); } }
idl(Window);
{
  // The named properties object stands between Window.prototype and EventTarget.prototype (HTML 7.2.2.3).
  const properties = oCreate(EventTarget.prototype), named = new Proxy(properties, {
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
  oDefine(properties, Symbol.toStringTag, { value: 'WindowProperties', configurable: true });
  oSetProto(Window.prototype, named);
  newRealm.fix(properties, 1); newRealm.fix(Window.prototype, 1);
}
const NAMED_TAGS = new Set(['embed', 'form', 'img', 'object']);
function namedOnWindow(k) {
  if (k === '') return undefined;
  const named = childFrames(S(document)).find((f) => holderName(f) === k);
  // (A frame of another site does not show through, unless an element has the name as its `id`.)
  if (named && (reaches(S(document), S(S(named.frame).api.document)) || hNamed(S(document).id, k).some((id) => hAttr(id, 'id') === k))) return contentWindow(named);
  if (named) return undefined;
  // (Scripts that use these names ask for the same ones again and again.)
  if (namedAt !== X.version || namedIn !== document) { namedAt = X.version; namedIn = document; namedSeen.clear(); }
  const named_ = () => hNamed(S(document).id, k).filter((id) => hAttr(id, 'id') === k || NAMED_TAGS.has(hName(id)[2]));
  let l = namedSeen.get(k);
  if (l === undefined) { l = named_(); namedSeen.set(k, l); }
  if (l.length === 0) return undefined;
  return l.length === 1 ? wrap(l[0]) : collection(named_);
}
let namedAt = -1, namedIn = null;
const namedSeen = new Map();
oSetProto(win, Window.prototype);
if (!frame?.worker) newRealm.fix(win, 2);
brand(win, {
  listeners: null, self: win, event: undefined, dead: false, frame: frame?.element ?? null, tab: frame ? frame.tab ?? null : (X.tab = { tab: 0, frame: win, targetName: '', group: 0, opener: null }), worker: frame?.worker ?? null, parent: frame?.parent ?? null, ending: new Set(), registry: globalRegistry,
  api: { elementClass, typeError: (m) => new PlainTypeError(m),
    transfer: (...a) => newTransfer(...a), newDoc, newAttr, leavesFor: (n) => { void win.navigation; return S(win).nav?.leavesFor(n) ?? null; },
    state: pageState, report: (e, at) => reportException(e, win, at), Function, now: performanceNow, timing: (t) => addTiming(t), begins: (t, began, type) => pageBegins(t, began, type), came: (size, waits) => pageCame(size, waits), time: (name, at) => { if (at !== undefined) pageTimes()[name] = Math.max(0, at - startTime); else pageTime(name); },
    /** A script of the page, as text: where it comes from (else this page), its line there. */
    run(text, from = S(document).url, line = 1, tag = 0) { const r = X.running; X.running = win; X.depth++; try { newRealm.script(text, win, from, line, tag); } catch (x) { reportException(x); } finally { X.running = r; } cleanUp(); },
    evaluate(text) { const r = X.running; X.running = win; X.compiling = true; try { return runText(text); } catch (x) { reportException(x); } finally { X.running = r; X.compiling = false; } },
    mayCompile, byDefault, optionsByDefault, installTrust, violation: tellViolation, painted: frameDrawn, eventDone, moment: (at) => performanceNow(at), reportOf: newReport, later: (f) => addTimer(f, 0, false, []), beforeFrame, permissionsChanged, viewSize: () => hViewport(), pageKey: () => pageKey(),
    event: (name, type, init) => makeEvent(win[name], type, init),
    get document() { return document; }, eventProto, openWindow: (url, target, features) => openWindow(usv(url), str(target), strNullEmpty(features)),
    /** A "secure context": brought safely, like all the pages around it. A page without an address of its own is like the one that made it. */
    secure() { const d = S(document); if (d.maker?.view && !S(d.maker.view).dead) return S(d.maker.view).api.secure(); if (frame?.worker && d.url.startsWith('data:')) return frame.secure; const u = /^(?:about|data|blob):/.test(d.url) ? (d.fallbackBase?.startsWith('data:') ? originOf(d) : d.fallbackBase ?? originOf(d)) : d.url; if (d.url.startsWith('about:') && frame?.parent && !S(frame.parent).dead) return S(frame.parent).api.secure(); return /^(?:https|file):|^http:\/\/(?:localhost|127\.0\.0\.1|\[::1\])(?:[:/]|$)/.test(u) && (!frame?.parent || frame.worker || S(frame.parent).dead || S(frame.parent).api.secure()); },
    named: (k) => oGetDesc(win, k) === undefined && namedOnWindow(k) !== undefined, storage: storageOf, sendLater: () => { reportsLeave(); sendLater(win); }, onlySecure: () => onlySecure(), navigate, placeNow: () => placeNow(), moved: movedTo, toFragment, remember: (state) => { S(history).state = structuredClone(state); },
    open(id, url, contentType) { X.makers.set(id, makeWrapper); document = wrap(id); const s = S(document); s.url = url; s.view = win; s.readyState = 'loading'; s.contentType = contentType; S(history).state = null; onlySecure(); return win; },
  },
});
if (!frame) { const t = S(win).tab; t.at = 0; t.hist = [(t.entry = newEntry(0, S(document).url, S(document).id))]; S(document).activation = { from: null, entry: t.entry, type: 'push' }; } else if (frame.url.startsWith('about:blank')) S(document).whole = true;
/** What is only for pages brought safely. */
function onlySecure() { if (frame?.worker) return; if (S(win).api.secure()) for (const o of [win, HTMLElement.prototype, win.SVGElement?.prototype, win.MathMLElement?.prototype, Document.prototype]) { if (o) handlerAccessors(o, ['pointerrawupdate']); } else delete PointerEvent.prototype.getCoalescedEvents; if (S(win).api.secure()) oDefine(win, 'fetchLater', { value: fetchLater, writable: true, enumerable: true, configurable: true }); else if (S(document).url.startsWith('about:')) oDefine(win, 'fetchLater', { get: () => (S(win).api.secure() ? fetchLater : undefined), enumerable: true, configurable: true }); else delete win.fetchLater; }
if (!frame?.worker) X.windows.push(win);
if (frame?.element && !frame.worker) watchOwnSize();
onlySecure();
S(win).ending.add(() => { X.resized = X.resized.filter((f) => f !== resized); });
if (frame) { const s = S(document); s.url = frame.url; s.view = win; s.fallbackBase = frame.base; s.origin = frame.origin; s.contentType = frame.contentType; if (frame.loading) s.readyState = 'loading'; }
{
  const navigator = brand(oCreate(Navigator.prototype), { languages: Object.freeze(['ro-RO', 'ro', 'en']), plugins: brand(oCreate(PluginArray.prototype), {}), mimeTypes: brand(oCreate(MimeTypeArray.prototype), {}) });
  const computed = new Map();
  const bars = {}, bar = (k) => () => (bars[k] ??= brand(oCreate(BarProp.prototype), { bar: k }));
  // (A window opened with a size of its own says that, until the page engine shows it otherwise.)
  const size = (i) => S(win).tab?.size?.[i] ?? hViewport()[i], place = (i) => (S(win).dead ? 0 : S(topOf(win)).tab.size?.[i] ?? 0);
  // Numbers of requestAnimationFrame → timers.
  const frames = new Map();
  let lastFrame = 0;
  const functions = {
    setTimeout(f, ms = 0, ...args) { if (arguments.length < 1) few(1, arguments.length); const other = timerWindow(this); if (other) return S(other).api.setTimeout(f, ms, ...args); f = laterText(f, 'setTimeout'); if (laterStops(f)) return 0; return aliveTimer(pageTimer(addTimer(handlerArg(f), ms | 0, false, args, X.nesting))); },
    setInterval(f, ms = 0, ...args) { if (arguments.length < 1) few(1, arguments.length); const other = timerWindow(this); if (other) return S(other).api.setInterval(f, ms, ...args); f = laterText(f, 'setInterval'); if (laterStops(f)) return 0; return aliveTimer(pageTimer(addTimer(handlerArg(f), ms | 0, true, args, X.nesting))); },
    clearTimeout(id = 0) { timers.delete(id | 0); },
    clearInterval(id = 0) { timers.delete(id | 0); },
    requestAnimationFrame(f) { if (arguments.length < 1) few(1, arguments.length); if (typeof f !== 'function') throw new TypeError('not a function'); 
      // The next time the screen is drawn (every 16 ms).
      // (Asked for by the events that come just before a frame: in that one.)
      const now = hNow(), id = pageTimer(addTimer(f, X.early === undefined ? (Math.floor(now / 16) + 1) * 16 - now : 0, false, [])), t = timers.get(id), n = ++lastFrame;
      t.at = X.early ?? Math.round(t.at); t.frame = true; t.count = X.slow.count; unseenFrame(t); if (t.at !== Infinity) planTimer(t.at, t);
      frames.set(n, id);
      if (X.sized?.size) sizesSoon();
      lookSoon();
      if (frames.size > 100) for (const [k, v] of frames) if (!timers.has(v)) frames.delete(k);
      return n;
    },
    webkitRequestAnimationFrame(callback) { if (arguments.length < 1) few(1, arguments.length); const n = functions.requestAnimationFrame(callback); deprecated('PrefixedRequestAnimationFrame', "'webkitRequestAnimationFrame' is vendor-specific. Please use the standard 'requestAnimationFrame' instead."); return n; },
    webkitCancelAnimationFrame(n) { if (arguments.length < 1) few(1, arguments.length); functions.cancelAnimationFrame(n); },
    cancelAnimationFrame(n) { timers.delete(frames.get(n | 0)); frames.delete(n | 0); },
    requestIdleCallback(callback, options = undefined) { if (arguments.length < 1) few(1, arguments.length); if (typeof callback !== 'function') throw new TypeError('not a function'); const { timeout } = dict(options); return S(win).dead ? 0 : askIdle(callback, timeout === undefined ? 0 : timeout >>> 0); },
    cancelIdleCallback(handle) { if (arguments.length < 1) few(1, arguments.length); quiet_.delete(handle >>> 0); },
    queueMicrotask(f) { if (arguments.length < 1) few(1, arguments.length); if (typeof f !== 'function') throw new TypeError('not a function'); microtask(() => { try { f(); } catch (x) { reportException(x, homeOf(f)); } }); },
    reportError(e) { if (arguments.length < 1) few(1, arguments.length); const other = timerWindow(this); if (other) { S(other).api.sameHere.reportError(e); return; } reportException(e, win, newRealm.where(e, true)); },
    getComputedStyle(el, pseudo = undefined) {
      if (arguments.length < 1) few(1, arguments.length);
      if (!branded(el) || S(el).k !== ELEMENT) throw new TypeError('not an Element');
      const s = E(el), p = pseudoName(pseudo), d = docState(s);
      // (While the page is read, the marks of its fields and films are not written yet.)
      if (d.readyState === 'loading' && X.markedAt !== X.version) { X.markedAt = X.version; if (hByTags(d.id, 'input select textarea video audio').length) { X.validTold = true; freshFields(d, ':valid :playing'); } }
      if (p !== null) return styleObject({ computed: s, pseudo: p });
      if (!computed.has(s)) computed.set(s, styleObject({ computed: s, pseudo: null }));
      return computed.get(s);
    },
    getSelection() { return selection; },
    matchMedia,
    alert(...a) { askUser('alert', a.length ? str(a[0]) : ''); }, confirm(message = '') { return askUser('confirm', str(message)) !== null; }, prompt(message = '', defaultValue = '') { return askUser('prompt', str(message), str(defaultValue)); },
    scroll(...a) { return scrollPage(a, false); }, scrollTo(...a) { return scrollPage(a, false); }, scrollBy(...a) { return scrollPage(a, true); },
    focus() { focusWindow(win, caller()); }, blur() {}, close() { const t = S(win).tab; if (t && t.tab && !S(win).dead && mayMove(caller(), win)) closeTab(t); }, stop() { if (!S(win).dead) stopLoading(win); }, print() { printPage(); }, moveTo() {}, moveBy() {}, resizeTo() {}, resizeBy() {},
    open(url = '', target = '_blank', features = '') { return openWindow(usv(url), str(target), strNullEmpty(features)); },
    postMessage(message, target, transfer) {
      if (arguments.length < 1) few(1, arguments.length);
      if (arguments.length > 2 && transfer !== undefined && (typeof transfer !== 'object' || transfer === null || typeof transfer[Symbol.iterator] !== 'function')) throw new TypeError('The list of transferred values is not a sequence');
      const from = caller(), cluster = clusterOf(S(S(from).api.document)), m = cloneMessage(message, typeof target === 'object' && target !== null ? target : transfer), origin = originText(S(S(from).api.document)), sender = originOf(S(S(from).api.document));
      const to = typeof target === 'object' && target !== null ? target.targetOrigin ?? '/' : target === undefined ? '/' : str(target);
      if (to !== '*' && to !== '/' && hResolve('/', to) === null) fail('SyntaxError', `Invalid target origin '${to}' in a call to 'postMessage'.`);
      addTimer(() => {
        const here = originText(S(document));
        if (to === '/' ? here !== origin : to !== '*' && (hResolve('/', to) ?? '').replace(/\/$/, '') !== here) return;
        const { data, ports, failed } = receiveMessage(m, cluster !== clusterOf(S(document)));
        const e = messageEvent(failed ? 'messageerror' : 'message', { data, ports, origin, source: windowSeenBy(S(document), from) });
        S(e).from = sender;
        dispatch(S(win), win, e);
      }, 0, false, []);
    },
    find(string = '', caseSensitive = false, backwards = false, wrap = false, wholeWord = false, searchInFrames = false, showDialog = false) { return S(win).dead ? false : findText(str(string), !!caseSensitive, !!backwards, !!wrap); },
    fetch,
    structuredClone(v, options = undefined) { if (arguments.length < 1) few(1, arguments.length); const other = timerWindow(this); if (other) return S(other).api.sameHere.structuredClone(v, options); return receiveMessage(cloneMessage(v, { transfer: dict(options).transfer })).data; },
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
  S(win).api.sameHere = functions;
  const scrollPage = (a, by) => promised(() => scrollTo_(pageKey(), scrollArgs(a), by, () => { const r = document.documentElement; return r ? hStyle(S(r).id, 'scroll-behavior') : null; }));
  for (const k in functions) oDefine(win, k, { value: functions[k], writable: true, enumerable: true, configurable: true });
  // What this window is for scripts (`S(win).outer`).
  let me = win;
  Object.assign(S(win).api, {
    media: (q) => matchMedia(q).matches, standsFor: (w) => { me = w; }, focus: functions.focus, setTimeout: functions.setTimeout, setInterval: functions.setInterval, post: functions.postMessage, close: functions.close, closed: () => S(win).dead || !!S(win).tab?.closing,
    opener: () => { const o = S(win).dead ? null : tabHolder(win)?.opener ?? null; return o === null || o.gone || !o.frame || S(o.frame).dead ? null : o.frame; },
    keepSession: () => { if (!originOf(S(document)).startsWith('null:')) area('session'); },
  });
  const fixed = { window: () => me, document: () => document, location: () => location, top: () => (frame?.parent && S(win).dead ? null : windowSeenBy(S(document), topOf(win))) };
  for (const k in fixed) oDefine(win, k, { get: fixed[k], set: k === 'location' ? (v) => { location.href = v; } : undefined, enumerable: true, configurable: !!frame?.worker });
  const replaceable = {
    self: () => me, parent: () => (frame?.parent && S(win).dead ? null : frame?.parent ? windowSeenBy(S(document), frame.parent) : me), frames: () => me, length: () => childFrames(S(document)).length, event: () => S(win).event, performance: () => performance, screen: () => screen, visualViewport: () => visualViewport, scheduler: () => scheduler,
    innerWidth: () => size(0), innerHeight: () => size(1), outerWidth: () => size(0), outerHeight: () => size(1), devicePixelRatio: () => hFull('ratio'),
    scrollX: () => hScroll(pageKey())[0], scrollY: () => hScroll(pageKey())[1], pageXOffset: () => hScroll(pageKey())[0], pageYOffset: () => hScroll(pageKey())[1], screenX: () => place(2), screenY: () => place(3),
    screenLeft: () => place(2), screenTop: () => place(3), locationbar: bar('location'), menubar: bar('menu'), personalbar: bar('personal'), scrollbars: bar('scroll'), statusbar: bar('status'), toolbar: bar('tool'), origin: () => originText(S(document)), clientInformation: () => navigator,
  };
  for (const k in replaceable) {
    oDefine(win, k, { get: replaceable[k], set(v) { oDefine(win, k, { value: v, writable: true, enumerable: true, configurable: true }); }, enumerable: true, configurable: true });
  }
  let status = '';
  const plain = {
    history: [() => history], navigator: [() => navigator], customElements: [() => registry], localStorage: [() => storageOf('local')], sessionStorage: [() => storageOf('session')],
    frameElement: [() => (frame?.element && reaches(S(document), docState(frame.element)) && !S(win).dead ? frame.element.self : null)], closed: [() => S(win).api.closed()], isSecureContext: [() => S(win).api.secure()], opener: [() => { const o = S(win).api.opener(); return o === null ? null : windowSeenBy(S(document), o); }, (v) => { if (v === null) { const h = tabHolder(win); if (h) h.opener = null; } else oDefine(win, 'opener', { value: v, writable: true, enumerable: true, configurable: true }); }],
    name: [() => (S(win).dead ? '' : holderName(tabHolder(win))), (v) => { const t = str(v); if (!S(win).dead) tabHolder(win).targetName = t; }],
    originAgentCluster: [() => originOf(S(document)).startsWith('null:') || !!S(document).keyed],
    status: [() => status, (v) => { status = str(v); }], crossOriginIsolated: [() => false], crossOriginEmbedderPolicy: [() => S(document).coep?.v ?? 'unsafe-none'],
  };
  for (const k in plain) oDefine(win, k, { get: plain[k][0], set: plain[k][1], enumerable: true, configurable: true });
  const registry = brand(oCreate(CustomElementRegistry.prototype), globalRegistry);
  S(win).api.registry = () => registry;
  oDefine(win, 'console', { value: console, writable: true, configurable: true });
}
// (A worker gets its own, at its end: 97-lucratori.js.)
if (!frame?.worker) handlerAccessors(win, [...GLOBAL_HANDLERS, ...WINDOW_HANDLERS]);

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
  S(e).selected = !!selected;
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
    // `<body onload="…">` after the page has begun without it: the element is not new, its handlers are.
    if (hKind(id) === ELEMENT && (hName(id)[2] === 'body' || hName(id)[2] === 'html')) { const s = S(wrap(id)); if (s.told) { s.handlersRead = false; parsedAttributes(s); continue; } s.told = true; }
    if (X.observing) queueTree(S(wrap(p)), [wrap(id)], [], wrap(hPrev(id)), wrap(hNext(id)));
    if (hKind(id) !== ELEMENT) continue;
    const s = S(wrap(id));
    if (!s.parserMade) parsedAttributes(s);
    if (X.scopedUsed || hAttr(id, 'customelementregistry') !== null) {
      useScoped();
      // Until now the parser told only about some of the nodes: what is below this one has come with it.
      if (before) parsedRegistry(s, registryOf(S(wrap(p)))); else parsedSubtree(s, registryOf(S(wrap(p))));
    }
    if (s.parserMade && s.custom) { if (connected(s)) { callReaction(s, 'connectedCallback', []); if (s.custom.face) watchFace(s); } }
    else if (X.customElementsUsed && connected(s)) { X.parserMakes = true; try { upgradeIfDefined(id); } finally { X.parserMakes = false; } }
    if (X.policed || s.local === 'meta') policedElement(s);
    if (s.local === 'details' && s.ns === HTML) detailsArrived(s, true); else if (s.local === 'dialog') dialogArrived(s);
    if (s.local === 'style') styleLoads(s, true);
    if ((s.local === 'option' || s.local === MIRROR) && s.ns === HTML) { X.linesDue.add(s); if (s.local === MIRROR) X.mirrors = true; continue; }
    if ((s.local === 'iframe' || s.local === 'frame') && connected(s)) createFrame(s);
    else if (isPlug(s)) plugChanged(s);
    else if (s.ns === SVG && TIMED.has(s.local)) smilArrived(s);
    else if (ALL) fileArrived(s, true);
  }
  if (X.linesDue.size) linesParsed(!!end);
  return X.declared.length > 0 || X.linesDue.size > 0;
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
    // An id, or (old pages) `<a name>`; as it is written, then with its %XX read.
    const find = (t) => firstById(d, t) ?? hByAttr(d.id, 'name', t).map(wrap).find((x) => S(x).local === 'a' && S(x).ns === HTML) ?? null;
    e = find(m[1]);
    if (!e && m[1].includes('%')) e = find(hPercentDecode(m[1]));
  }
  hTarget(d.id, e ? S(e).id : null);
  return e;
}
/** "Scroll to the fragment": the place that the address names comes into view. */
function showTarget(d) {
  const e = findTarget(d), m = /#(.*)$/.exec(d.url);
  if (e) d.hadTarget = true;
  // The focus goes there too, or leaves what had it; the next Tab goes on from there.
  if (e) { if (canFocus(S(e))) focusElement(S(e)); else { if (d.active) focusElement(null, d); d.lastAt = S(e); } }
  if (!m || !laidOut()) return;
  if (e) bringIntoView(S(e), { behavior: 'auto', block: 'start', container: 'all', inline: 'nearest' });
  else if (m[1] === '' || lower(m[1]) === 'top') { const r = d.self.documentElement; scrollTo_(pageKey(), { left: 0, top: 0 }, false, () => (r ? hStyle(S(r).id, 'scroll-behavior') : null)); }
}
/** `Refresh: 5; url=…`, as a header or a `<meta>`: the page goes there by itself. */
function planRefresh(d) {
  if (d.planned) return;
  d.planned = true;
  const metas = hByTags(d.id, 'meta').map((id) => S(wrap(id))).filter((m) => lower(hAttr(m.id, 'http-equiv') ?? '') === 'refresh').map((m) => hAttr(m.id, 'content') ?? '');
  for (const text of [d.refresh, ...metas]) if (planText(d, text)) return;
}
/** false = it says nothing. */
function planText(d, text) {
    const m = text ? /^[\t\n\f\r ]*(\d*)(?:\.[\d.]*)?(?:[\t\n\f\r ]*[;,][\t\n\f\r ]*|[\t\n\f\r ]+|$)(.*)$/s.exec(text) : null;
    if (!m || (m[1] === '' && !/^[\t\n\f\r ]*\./.test(text))) return false;
    let to = m[2].replace(/^url[\t\n\f\r ]*=[\t\n\f\r ]*/i, '');
    if (/^['"]/.test(to)) { const q = to[0], end = to.indexOf(q, 1); to = end > 0 ? to.slice(1, end) : to.slice(1); }
    const u = to === '' ? d.url : docResolve(to, d);
    if (u === null || u.startsWith('javascript:') || (d.sandbox && !d.sandbox.has('allow-scripts'))) return true;
    const w = d.view;
    const t = addTimer(() => { d.movesNow = undefined; if (!S(w).dead && S(S(w).api.document) === d) S(w).api.navigate(u, true, { by: d, reload: u === d.url }); }, +m[1] * 1000, false, []);
    if (+m[1] === 0) d.movesNow = t;
    return true;
}
/** `window.stop()` */
function stopLoading(w) {
  const h = tabHolder(w), d = S(S(w).api.document);
  S(w).nav?.giveUp();
  dropGoing(h);
  forgetTravel(tabOf(w));
  // What has come of the page is all of it.
  if (d.feed && !d.feed.over) { d.feed.drop(); hGotEnd(d.feed.id); d.feed = undefined; }
  // (Its own scripts had stopped the parser: nothing more is written into it.)
  const left = !S(w).initial && !d.opened && d.readyState !== 'complete';
  if (reading(d)) d.cutShort = true;
  stopRequests(w);
  stopFiles(d);
  for (const s of [...S(w).sources ?? []]) s.stopped();
  for (const f of childFrames(d)) stopLoading(f.frame);
  // "Abort a document": what was not read is thrown away, and the page is ready as it is, without `load`.
  if (!left || S(w).dead) return;
  hStopDoc(d.id);
  for (const state of d.readyState === 'loading' ? ['interactive', 'complete'] : ['complete']) { d.readyState = state; fireOn(d.self, 'readystatechange'); if (S(w).dead) return; }
  d.ends = hNow();
  d.whole = true;
}
function pageState(id, state) {
  const d = S(wrap(id)), w = d.view;
  X.version++;
  if (state === 'interactive') {
    bringFonts(d);
    if (d.restored || d.fieldsBack) bringFields(d);
    const { entry } = tabHolder(w ?? win) ?? {}, back = d.restored || d.again;
    if (back) { findTarget(d); if (entry?.place) { backToPlace(entry.place); d.placed = placeNow(); } } else showTarget(d);
    const time = (name) => { if (w && !S(w).dead) S(w).api.time(name); };
    time('domInteractive');
    d.readyState = 'interactive';
    fireOn(d.self, 'readystatechange');
  } else if (state === 'loaded') {
    if (w && !S(w).dead) S(w).api.time('domContentLoadedEventStart');
    if (hByTags(d.id, 'input select textarea').length) { X.validTold = true; freshFields(d, ':valid'); }
    fireOn(d.self, 'DOMContentLoaded', { bubbles: true });
    if (w && !S(w).dead) S(w).api.time('domContentLoadedEventEnd');
    if (w && !S(w).dead) addTimer(() => firstFocus(d), 0, false, []);
    if (w && !S(w).dead && (d.inbound || S(w).listeners?.some((l) => l.type === 'pagereveal'))) beforeFrame(() => S(w).api.revealed());
  }
  else {
    if (w && !S(w).dead) S(w).api.time('domComplete');
    d.readyState = 'complete';
    fireOn(d.self, 'readystatechange');
    if (!w || S(w).dead) return;
    // (The page may have been too short until now for the place where the user was.)
    if (d.placed) { const p = placeNow(); if (p && p[0] === d.placed[0] && p[1] === d.placed[1]) backToPlace(tabHolder(w).entry.place); d.placed = undefined; }
    d.ends = hNow();
    S(w).api.time('loadEventStart');
    if (d.timedElements) smilBegins(d); else d.animates = true;
    // (By now a browser has drawn the page: its style is the one from which transitions start, CSS Transitions 1, "before-change style".)
    if (!renderBlocked(d)) styleMoves(d);
    dispatch(S(w), w, makeEvent(Event, 'load'), d.self);
    if (!S(w).dead) S(w).api.time('loadEventEnd');
    if (!S(w).dead) dispatch(S(w), w, S(w).api.event('PageTransitionEvent', 'pageshow', { bubbles: true, cancelable: true, persisted: false }), d.self);
    d.whole = true;
    if (d.keepsAbove) addTimer(d.keepsAbove, 0, false, []);
    if (d.printLater && !S(w).dead) S(w).api.printNow();
    if (!S(w).dead) planRefresh(d);
  }
}
if (!frame) pageBegins(null, hBegan() ?? hNow(), 'navigate');
if (!frame) {
  const on = (name, f) => hOn(name, (...a) => { if (X.freshTxs) endFresh(); return f(...a); });
  on('prepare', (id, doc) => {
    X.version++;
    const s = S(wrap(id));
    if (contentPatch(s) || parserMakes(s)) return false;
    lookAtExpected(S(wrap(doc)));
    // (One that was taken to another document before its end was read never runs.)
    if (docState(s).id !== doc && connected(s)) { s.started = true; return false; }
    return prepareScript(s, true) === 'now';
  });
  on('parsed', withReactions(parsed));
  const then = Promise.prototype.then, ran = [];
  // `docId` = the document that the script was prepared for: one that moved to another since then does not run.
  on('pageUrl', (id) => S(wrap(id)).url);
  on('scriptStart', (id, docId, module, external, parser, url) => {
    X.version++;
    const s = S(wrap(id)), d = docState(s);
    X.scripts.delete(s);
    unblockRender(s, S(wrap(docId)));
    if (s.cancelled || d.id !== docId || !d.view || S(d.view).dead) { streamGoesOn(s); return false; }
    if (external && !module) {
      if (/^https?:/.test(url) && hAttr(id, 'crossorigin') === null && originOf({ url }) !== originOf(d)) { X.muted.add(url); const said = hResolve(hAttr(id, 'src') ?? '', baseUrl(d)); if (said && said !== url) (X.scriptUrls ??= new Map()).set(url, said); } else X.muted.delete(url);
    }
    const r = { d, before: d.currentScript, keeps: module || external, parser, module, url: external ? url : d.url, at: X.depth === 0 ? hWork(0) : 0 };
    // (Those who want the focus are known in the order in which they came, whatever the script does.)
    if (!X.autoSeen && d.readyState === 'loading' && hQuery(d.id, '[autofocus]', true).length) { X.autoSeen = true; autoArrived([d.id]); }
    d.currentScript = module || rootState(s).host ? null : s.self;
    d.writePoint = null;
    if (r.keeps) d.ignoreWrites = (d.ignoreWrites ?? 0) + 1;
    if (parser) { d.parserScript = (d.parserScript ?? 0) + 1; if (external) hWrite(d.id, null, 2); }
    ran.push(r);
    X.running = d.view;
    X.depth++;
    return true;
  });
  on('scriptEnd', (id, external) => {
    if (X.depth > 0) X.depth--;
    X.running = win;
    const { d, before, keeps, parser, module, url, at } = ran.pop();
    if (at !== 0) left(at, module ? 'module-script' : 'classic-script', shortAddress(url), url, d.view ?? win);
    d.currentScript = before ?? null;
    if (keeps && d.ignoreWrites > 0) d.ignoreWrites--;
    // (A parser still waits for its script while the event is at work: what that writes goes into the page too.)
    if (external) fireOn(wrap(id), 'load');
    if (parser && d.parserScript > 0) d.parserScript--;
    streamGoesOn(S(wrap(id)));
  });
  on('scriptFailed', (id, docId, parser) => {
    const s = S(wrap(id)), d = docState(s);
    X.scripts.delete(s);
    unblockRender(s, S(wrap(docId)));
    if (d.id !== docId || !d.view || S(d.view).dead) return;
    if (parser) { d.parserScript = (d.parserScript ?? 0) + 1; d.writePoint = null; }
    fireOn(s.self, 'error');
    if (parser && d.parserScript > 0) d.parserScript--;
    streamGoesOn(s);
  });
  on('styleModule', (text, w, url) => S(w).api.sheetOf(text, url));
  on('scriptWindow', (id) => docState(S(wrap(id))).view);
  on('goOnWriting', (id) => { X.depth++; try { goOnWriting(S(wrap(id))); } finally { X.depth--; } });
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
  on('moduleWaits', (p, w) => { rApply(then, p, [undefined, (e) => { if (!S(w).dead) reportException(e, w); }]); });
  on('error', (message, value, known, id) => reportException(known ? value : message.startsWith('SyntaxError: ') ? new SyntaxError(message.slice(13)) : new Error(message), (id === null ? null : docState(S(wrap(id))).view) ?? X.workerStarting ?? win));
  /** A script that the browser's window runs (`Page::run_script`) begins or is over: its promise jobs wait for its end. */
  on('byHost', (starts) => { if (starts) X.depth++; else if (X.depth > 0) X.depth--; });
  /** Everything was stopped in the middle (no memory, or a second time too long): nobody is at work any more. */
  on('stopped', () => {
    X.depth = 0; X.running = win; X.nesting = 0; X.leaves = 0; X.early = undefined; X.input = null;
    X.reporting = X.compiling = X.inFrame = X.copying = X.parserMakes = X.policyQuiet = X.byUser = X.trustedClick = false;
    X.reactions.length = 0;
    for (const w of X.windows) S(w).event = undefined;
    S(win).event = undefined;
    newRealm.tag(false);
  });
  on('fieldsNow', () => { const l = fieldsNow(S(document)); return l.length && !S(document).noStore ? JSON.stringify(l) : ''; });
  on('fieldsBack', (t) => { try { S(document).fieldsBack = JSON.parse(t); } catch { /* not ours */ } });
  on('runTimer', runTimer);
  on('nextTimer', () => { const t = nextTimer(); return t === null ? null : Math.max(0, t.at - hNow()); });
  on('state', pageState);
  on('loadSoon', (id) => { addTimer(() => hDue(id), 0, false, []); });
  on('resized', () => { for (const f of [...X.resized]) f(); });
  on('scrolled', (id) => { X.userScrolled = true; scrolled(id); });
  on('permissions', () => { const tell = (w) => { S(w).api.permissionsChanged(); for (const s of S(w).workers ?? []) if (s.w) tell(s.w); }; X.windows.forEach(tell); });
  on('frameOpen', openFrame);
  on('frameLoaded', frameLoaded);
  on('tabClosed', (id) => { const t = X.tabs.find((x) => x.tab === id); if (t) closeTab(t, true); });
  on('network', networkAnswer);
  on('unused', dropUnused);
  on('networkStart', networkStart);
  on('networkData', networkData);
  on('networkEnd', networkEnd);
  on('freeze', () => {
    const t = X.tab;
    if (S(win).dead || !mayKeep(t)) return false;
    unloadWindow(win, true);
    freezeWindow(win);
    return true;
  });
  on('thaw', () => { if (S(win).frozen) comeBack(win); });
  on('go', (d) => moveBy(X.tab, d));
  on('resource', resourceLoaded);
  on('socket', socketEvent);
  on('leave', (now) => {
    if (now) { unloadWindow(win); return true; }
    return askLeave(win);
  });
}
