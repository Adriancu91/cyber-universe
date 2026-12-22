// What touches the user's own place and device: where he is (Geolocation), the screen that stays lit (Screen Wake Lock), giving
// something to another program (Web Share), coloured pieces of text (CSS Custom Highlight API), quiet moments (requestIdleCallback).

const livesNow = () => !S(win).dead && alive_(S(document));

// ---- Geolocation

if (!frame?.worker) {
  class GeolocationCoordinates { constructor() { illegal(); } toJSON() { return { ...S(this) }; } }
  for (const k of ['accuracy', 'latitude', 'longitude', 'altitude', 'altitudeAccuracy', 'heading', 'speed']) oDefine(GeolocationCoordinates.prototype, k, { ...oGetDesc({ get [k]() { return S(this)[k]; } }, k), enumerable: true, configurable: true });
  class GeolocationPosition { constructor() { illegal(); } get coords() { return S(this).coords; } get timestamp() { return S(this).timestamp; } toJSON() { const s = S(this); return { coords: s.coords.toJSON(), timestamp: s.timestamp }; } }
  class GeolocationPositionError { constructor() { illegal(); } get code() { return S(this).code; } get message() { return S(this).message; } }
  idl(GeolocationCoordinates, { expose: secureOnly }); idl(GeolocationPosition, { expose: secureOnly });
  idl(GeolocationPositionError, { constants: { PERMISSION_DENIED: 1, POSITION_UNAVAILABLE: 2, TIMEOUT: 3 } });
  const WHY = { 1: 'The user has not allowed it', 2: 'The place is not known', 3: 'It took too long' };
  const asks = new Map();
  let last = null, number = 0;
  const callback = (f, must) => { if (f === undefined || f === null) { if (must) throw new TypeError('not a function'); return null; } if (typeof f !== 'function') throw new TypeError('not a function'); return f; };
  const clamp = (v, or) => { if (v === undefined) return or; const n = +v; return Number.isNaN(n) ? 0 : Math.min(4294967295, Math.max(0, Math.round(n))); };
  const run = (f, v) => { if (f !== null && livesNow()) try { rApply(f, undefined, [v]); } catch (x) { reportException(x); } };
  const tellError = (a, code) => run(a.bad, brand(oCreate(GeolocationPositionError.prototype), { code, message: WHY[code] }));
  /** Asks the page engine; `undefined` = the answer comes later (`placeChanged`). */
  function look(a) {
    if (!asks.has(a.id) || !livesNow()) return;
    if (!secureOnly || originOf(S(document)).startsWith('null:') || permissionState('geolocation') === 'denied') { asks.delete(a.id); tellError(a, 1); return; }
    if (last && hNow() - last.at <= a.age && a.age > 0) { found(a, last.p); return; }
    const r = hFull('place', a.fine);
    if (r === undefined) { if (a.timer === undefined && a.limit < 4294967295) a.timer = addTimer(() => { a.timer = undefined; if (asks.has(a.id)) { if (!a.watch) asks.delete(a.id); tellError(a, 3); } }, a.limit, false, []); return; }
    if (a.limit === 0) { if (!a.watch) asks.delete(a.id); tellError(a, 3); return; }
    if (r === null) { if (!a.watch) asks.delete(a.id); tellError(a, 2); return; }
    const none = (v) => (Number.isNaN(v) ? null : v), [latitude, longitude, accuracy, altitude, altitudeAccuracy, heading, speed, when] = r;
    const c = { accuracy, latitude, longitude, altitude: none(altitude), altitudeAccuracy: none(altitudeAccuracy), heading: none(heading), speed: none(speed) };
    if (c.speed === 0) c.heading = null;
    const p = brand(oCreate(GeolocationPosition.prototype), { coords: brand(oCreate(GeolocationCoordinates.prototype), c), timestamp: Number.isNaN(when) ? Date.now() : when });
    last = { p, at: hNow() };
    found(a, p);
  }
  function found(a, p) { timers.delete(a.timer); a.timer = undefined; if (!a.watch) asks.delete(a.id); run(a.good, p); }
  const ask = (g, b, o, watch) => {
    const good = callback(g, true), bad = callback(b, false), d = dict(o), a = { id: ++number, good, bad, watch, fine: !!d.enableHighAccuracy, limit: clamp(d.timeout, 4294967295), age: clamp(d.maximumAge, 0), timer: undefined };
    if (!livesNow()) { if (bad) bad(brand(oCreate(GeolocationPositionError.prototype), { code: 2, message: WHY[2] })); return 0; }
    asks.set(a.id, a);
    addTimer(() => look(a), 0, false, []);
    return a.id;
  };
  class Geolocation {
    constructor() { illegal(); }
    getCurrentPosition(successCallback, errorCallback = null, options = undefined) { if (arguments.length < 1) few(1, arguments.length); S(this); ask(successCallback, errorCallback, options, false); }
    watchPosition(successCallback, errorCallback = null, options = undefined) { if (arguments.length < 1) few(1, arguments.length); S(this); return ask(successCallback, errorCallback, options, true); }
    clearWatch(watchId) { if (arguments.length < 1) few(1, arguments.length); S(this); asks.delete(watchId | 0); }
  }
  idl(Geolocation);
  const geolocation = brand(oCreate(Geolocation.prototype), {});
  member(Navigator, { get geolocation() { S(this); return geolocation; } });
  S(win).api.placeChanged = () => { for (const a of [...asks.values()]) addTimer(() => look(a), 0, false, []); };
}
if (!frame) hOn('placeChanged', () => { for (const w of X.windows) if (!S(w).dead) S(w).api.placeChanged(); });

// ---- the screen that stays lit

if (secureOnly && !frame?.worker) {
  class WakeLockSentinel extends EventTarget {
    constructor() { illegal(); }
    get released() { return S(this).released; } get type() { S(this); return 'screen'; }
    async release() { letGo(S(this)); }
  }
  handlerAccessors(WakeLockSentinel.prototype, ['release']);
  idl(WakeLockSentinel);
  const held = new Set();
  const count = (n) => { const was = X.awake ?? 0; X.awake = was + n; if ((was > 0) !== (X.awake > 0)) hFull('awake', X.awake > 0); };
  const letGo = (s) => { if (s.released) return; s.released = true; held.delete(s); count(-1); if (livesNow()) dispatch(s, s.self, makeEvent(Event, 'release')); };
  class WakeLock {
    constructor() { illegal(); }
    async request(type = 'screen') {
      S(this);
      oneOf(type, ['screen'], 'type');
      const no = (m) => fail('NotAllowedError', m), d = S(document);
      if (!livesNow()) fail('InvalidStateError', 'The page is gone');
      if (!permits(d, 'screen-wake-lock')) no('This page may not keep the screen lit');
      if (permissionState('screen-wake-lock') === 'denied') no('The user has not allowed it');
      await new Promise((ok) => addTimer(ok, 0, false, []));
      if (!livesNow() || document.visibilityState === 'hidden') no('The page is not shown');
      const s = { listeners: null, self: null, released: false };
      s.self = brand(oCreate(WakeLockSentinel.prototype), s);
      held.add(s);
      count(1);
      return s.self;
    }
  }
  idl(WakeLock);
  const wakeLock = brand(oCreate(WakeLock.prototype), {});
  member(Navigator, { get wakeLock() { S(this); return wakeLock; } });
  S(win).ending.add(() => { for (const s of [...held]) { s.released = true; held.delete(s); count(-1); } });

  // ---- giving something to another program

  const shareArg = (data) => {
    const d = dict(data), o = {};
    if (d.files !== undefined) { o.files = [...d.files]; if (o.files.some((f) => !branded(f) || !S(f).blob || S(f).name === undefined)) throw new TypeError('not a File'); }
    for (const k of ['text', 'title', 'url']) if (d[k] !== undefined) o[k] = usv(d[k]);
    return o;
  };
  /** The address of what is given, or null when all of it makes no sense. */
  const shareGood = (o) => {
    if (o.files === undefined && o.title === undefined && o.text === undefined && o.url === undefined) return null;
    if (o.files !== undefined && o.files.length === 0 && o.title === undefined && o.text === undefined && o.url === undefined) return null;
    if (o.url === undefined) return '';
    const u = docResolve(o.url, S(document));
    return u !== null && /^https?:/.test(u) ? u : null;
  };
  if (win.isSecureContext) member(Navigator, {
    registerProtocolHandler(scheme, url) { const s = S(this); if (arguments.length < 2) few(2, arguments.length); const [k, u] = handlerFor(scheme, url); if (s !== undefined && userActive() && hFull('handles', true, k, u, originText(S(document))) === true) (X.handlers ??= new Map()).set(k, u); },
    unregisterProtocolHandler(scheme, url) { S(this); if (arguments.length < 2) few(2, arguments.length); const [k, u] = handlerFor(scheme, url); hFull('handles', false, k, u, originText(S(document))); if (X.handlers?.get(k) === u) X.handlers.delete(k); },
  });
  let sharing = false;
  member(Navigator, {
    canShare(data = undefined) { S(this); const o = shareArg(data); return livesNow() && permits(S(document), 'web-share') && shareGood(o) !== null; },
    async share(data = undefined) {
      S(this);
      const o = shareArg(data);
      if (!livesNow()) fail('InvalidStateError', 'The page is not shown');
      if (!permits(S(document), 'web-share')) fail('NotAllowedError', 'This page may not give anything away');
      if (sharing) fail('InvalidStateError', 'Something is being given already');
      if (!userActive()) fail('NotAllowedError', 'Only after the user has pressed something');
      const u = shareGood(o);
      if (u === null) throw new TypeError('There is nothing good to give');
      usedUp();
      sharing = true;
      try { await new Promise((ok) => addTimer(ok, 0, false, [])); if (hFull('share', o.title ?? '', o.text ?? '', u, o.files?.length ?? 0) !== true) fail('AbortError', 'The user has given it up'); } finally { sharing = false; }
    },
  });
}

// ---- CSS.highlights: text coloured without elements

if (!frame?.worker) {
  const rangeArg = (r) => { if (!branded(r) || !(r instanceof win.AbstractRange)) throw new TypeError('not a range'); return r; };
  const listed = (name, C, items) => {
    // (The iterators stay right when the list changes.)
    const P = C === Highlight ? Set.prototype : Map.prototype, own = { forEach: P.forEach, size: oGetDesc(P, 'size').get };
    for (const k of ['entries', 'keys', 'values']) { own[k] = P[k]; oDefine(C.prototype, k, { value: { [k]() { const l = items(this); return rApply(own[k], l, []); } }[k], writable: true, enumerable: true, configurable: true }); }
    oDefine(C.prototype, 'forEach', { value: { forEach(callback, thisArg = undefined) { const l = items(this), me = this; if (arguments.length < 1) few(1, 0); if (typeof callback !== 'function') throw new TypeError('not a function'); rApply(own.forEach, l, [(v, k) => rApply(callback, thisArg, [v, k, me])]); } }.forEach, writable: true, enumerable: true, configurable: true });
    oDefine(C.prototype, 'size', { ...oGetDesc({ get size() { return rApply(own.size, items(this), []); } }, 'size'), enumerable: true, configurable: true });
    oDefine(C.prototype, Symbol.iterator, { value: C.prototype[name], writable: true, configurable: true });
  };
  const SET = { ...Object.fromEntries(['add', 'delete', 'clear', 'has'].map((k) => [k, Set.prototype[k]])) }, MAP = { ...Object.fromEntries(['get', 'set', 'delete', 'clear', 'has'].map((k) => [k, Map.prototype[k]])) };
  /** The page engine paints them: it hears of every change, once before the next frame. */
  const changed = () => { const r = S(highlights); if (r.planned || S(win).dead) return; r.planned = true; beforeFrame(() => { r.planned = false; if (S(win).dead) return; const out = []; let n = 0; for (const [name, h] of r.map) { const s = S(h); const l = [...s.set].filter((x) => !isOpaque(x)); out.push(name, s.type, s.priority, n++, l.length); for (const x of l) { const at = (n) => S(n).id; out.push(at(x.startContainer), x.startOffset, at(x.endContainer), x.endOffset); } } hFull('highlights', S(document).id, ...out); }); };
  class Highlight {
    constructor(...initialRanges) { const set = new Set(initialRanges.map(rangeArg)); brand(this, { set, priority: 0, type: 'highlight' }); }
    add(value) { if (arguments.length < 1) few(1, arguments.length); rApply(SET.add, S(this).set, [rangeArg(value)]); changed(); return this; }
    has(value) { if (arguments.length < 1) few(1, arguments.length); return rApply(SET.has, S(this).set, [rangeArg(value)]); }
    delete(value) { if (arguments.length < 1) few(1, arguments.length); const out = rApply(SET.delete, S(this).set, [rangeArg(value)]); if (out) changed(); return out; }
    clear() { rApply(SET.clear, S(this).set, []); changed(); }
    get priority() { return S(this).priority; } set priority(v) { S(this).priority = v | 0; changed(); }
    get type() { return S(this).type; } set type(v) { const t = str(v); if (['highlight', 'spelling-error', 'grammar-error'].includes(t)) { S(this).type = t; changed(); } }
  }
  listed('values', Highlight, (o) => S(o).set);
  idl(Highlight);
  class HighlightRegistry {
    constructor() { illegal(); }
    get(key) { if (arguments.length < 1) few(1, arguments.length); return rApply(MAP.get, S(this).map, [str(key)]); }
    set(key, value) { if (arguments.length < 2) few(2, arguments.length); const s = S(this), k = str(key); if (!(value instanceof Highlight)) throw new TypeError('not a Highlight'); rApply(MAP.set, s.map, [k, value]); changed(); return this; }
    delete(key) { if (arguments.length < 1) few(1, arguments.length); const out = rApply(MAP.delete, S(this).map, [str(key)]); if (out) changed(); return out; }
    clear() { rApply(MAP.clear, S(this).map, []); changed(); }
    highlightsFromPoint(x, y, options = undefined) {
      if (arguments.length < 2) few(2, arguments.length);
      const s = S(this), px = CONVERT.double(x), py = CONVERT.double(y), out = [];
      const d = dict(options), roots = d.shadowRoots === undefined ? [] : [...d.shadowRoots];
      if (px < 0 || py < 0 || document.elementFromPoint(px, py) === null) return out;
      // (What is in a shadow tree counts only when the caller names its root, and the roots around it.)
      const named = (id) => { for (let root = hRootOf(id); hKind(root) === FRAGMENT; root = hRootOf(id)) { const w = wrap(root), host = S(w).host; if (!host) return true; if (!roots.includes(w)) return false; id = S(host).id; } return true; };
      const nodeOf = (r) => { try { return isOpaque(r) ? S(r).el?.id : S(r.startContainer).id; } catch { return undefined; } };
      let n = 0;
      for (const [, h] of s.map) {
        const ranges = [...S(h).set].filter((r) => { const at = nodeOf(r); if (at !== undefined && X.shadowsUsed && !named(at)) return false; const l = r instanceof Range || isOpaque(r) ? r : (() => { const q = new Range(); try { q.setStart(r.startContainer, r.startOffset); q.setEnd(r.endContainer, r.endOffset); return q; } catch { return null; } })(); return l !== null && !l.collapsed && [...l.getClientRects()].some((b) => px >= b.left && px < b.right && py >= b.top && py < b.bottom); });
        if (ranges.length) out.push({ highlight: h, ranges, n: n++ });
      }
      return out.sort((a, b) => S(b.highlight).priority - S(a.highlight).priority || b.n - a.n).map(({ highlight, ranges }) => ({ highlight, ranges }));
    }
  }
  listed('entries', HighlightRegistry, (o) => S(o).map);
  oDefine(HighlightRegistry.prototype, 'has', { value: { has(key) { if (arguments.length < 1) few(1, arguments.length); return rApply(MAP.has, S(this).map, [str(key)]); } }.has, writable: true, enumerable: true, configurable: true });
  idl(HighlightRegistry);
  const highlights = brand(oCreate(HighlightRegistry.prototype), { map: new Map(), planned: false });
  oDefine(win.CSS, 'highlights', { ...oGetDesc({ get highlights() { return highlights; } }, 'highlights'), enumerable: true, configurable: true });
}

// ---- quiet moments

const quiet_ = new Map();
let quietId = 0;
class IdleDeadline {
  constructor() { illegal(); }
  get didTimeout() { return S(this).late; }
  timeRemaining() { const s = S(this); return S(win).dead ? 0 : Math.max(0, s.end - hNow()); }
}
if (!frame?.worker) idl(IdleDeadline);
function askIdle(f, timeout) {
  const id = ++quietId, at = hNow();
  quiet_.set(id, f);
  const go = () => {
    if (!quiet_.has(id)) return;
    const now = hNow(), due = timeout > 0 && now >= at + timeout, next = X.plan[0];
    // (Other work that is due goes first, unless the callback has waited as long as it was ready to.)
    if (!due && next && next.at <= now && timers.get(next.t.id) === next.t) { addTimer(go, 1, false, []); return; }
    quiet_.delete(id);
    const end = due ? now : now + Math.min(50, next ? Math.max(0, next.at - now) : 50);
    callPage(f, win, [brand(oCreate(IdleDeadline.prototype), { late: due, end })], 'IdleRequestCallback');
  };
  addTimer(go, 1, false, []);
  return id;
}
