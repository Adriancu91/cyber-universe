// `performance`: Performance Timeline, User Timing, Resource Timing and Navigation Timing (with the old `timing` and
// `navigation`, which many sites read without asking whether they exist).

class PerformanceEntry {
  constructor() { illegal(); }
  get name() { return S(this).name; }
  get entryType() { return S(this).type; }
  get startTime() { return S(this).start; }
  get duration() { const s = S(this); return s.nav ? s.nav.loadEventEnd ?? 0 : s.time; }
  toJSON() { const s = S(this), o = { name: s.name, entryType: s.type, startTime: s.start, duration: this.duration }; if (s.detail !== undefined) o.detail = s.detail; return o; }
}
idl(PerformanceEntry);
const entryList = [], observers = new Set();
function addEntry(o, s) {
  brand(o, s);
  entryList.push(o);
  if (entryList.length > 10000) entryList.shift();
  return tellObservers(o);
}
/** An entry that only observers get, or that is made already. */
function putEntry(o) { entryList.push(o); return tellObservers(o); }
function tellObservers(o) {
  const { type } = S(o);
  for (const w of observers) if (w.types.has(type)) give(w, [o]);
  return o;
}
/** An observer hears about its entries in a task of its own, all together. */
function give(w, list) {
  if (w.list.length === 0) addTimer(() => {
    const l = w.list.splice(0), options = { droppedEntriesCount: w.told ? undefined : [...w.types].reduce((n, t) => n + (dropped[t] ?? 0), 0) };
    if (l.length === 0) return;
    if (w.told) delete options.droppedEntriesCount;
    w.told = true;
    callPage(w.f, w.self, [entriesOf(l), w.self, options], 'PerformanceObserverCallback');
  }, 0, false, []);
  w.list.push(...list);
}
/** How many entries of a type did not find room. */
const dropped = oCreate(null);
/** The names of PerformanceTiming: marks of the page cannot take them. */
const TIMING_ATTRIBUTES = ['navigationStart', 'unloadEventStart', 'unloadEventEnd', 'redirectStart', 'redirectEnd', 'fetchStart', 'domainLookupStart', 'domainLookupEnd', 'connectStart', 'connectEnd', 'secureConnectionStart', 'requestStart', 'responseStart', 'responseEnd', 'domLoading',
  'domInteractive', 'domContentLoadedEventStart', 'domContentLoadedEventEnd', 'domComplete', 'loadEventStart', 'loadEventEnd'];
const isTimingName = (n) => !frame?.worker && TIMING_ATTRIBUTES.includes(n);
class PerformanceMark extends PerformanceEntry {
  constructor(name, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const n = str(name);
    if (isTimingName(n)) fail('SyntaxError', `'${n}' is the name of a time of the page`);
    const o = oCreate(new.target.prototype), d = dict(options), start = d.startTime === undefined ? performanceNow() : finite(d.startTime);
    if (start < 0) throw new TypeError('A mark cannot be before the page');
    return brand(o, { name: n, type: 'mark', start, time: 0, detail: d.detail === undefined ? null : structuredClone(d.detail) });
  }
  get detail() { return S(this).detail; }
}
idl(PerformanceMark);
class PerformanceMeasure extends PerformanceEntry { constructor() { illegal(); } get detail() { return S(this).detail; } }
idl(PerformanceMeasure);
class PerformancePaintTiming extends PerformanceEntry { constructor() { illegal(); } get paintTime() { return S(this).start; } get presentationTime() { S(this); return null; } toJSON() { const s = S(this); return { name: s.name, entryType: s.type, startTime: s.start, duration: 0, paintTime: s.start, presentationTime: null }; } }
idl(PerformancePaintTiming);
/** Each of them is told once. */
function paintEntry(name, at = performanceNow()) { if (!entryList.some((e) => S(e).type === 'paint' && S(e).name === name)) addEntry(oCreate(PerformancePaintTiming.prototype), { name, type: 'paint', start: at, time: 0 }); }
const finite = (v) => { const n = +v; if (!Number.isFinite(n)) throw new TypeError('not a finite number'); return n; };

/** A file brought for the page. */
class PerformanceResourceTiming extends PerformanceEntry {
  constructor() { illegal(); }
  toJSON() { const s = S(this), o = { name: s.name, entryType: s.type, startTime: s.start, duration: this.duration }; for (const k of s.nav ? [...TIMING_NAMES, ...NAVIGATION_NAMES] : TIMING_NAMES) o[k] = this[k]; o.serverTiming = this.serverTiming; if (s.nav) { o.type = this.type; o.redirectCount = this.redirectCount; o.notRestoredReasons = null; } return o; }
  get serverTiming() { return S(this).server; }
}
const TIMING_NAMES = ['initiatorType', 'deliveryType', 'nextHopProtocol', 'workerStart', 'workerRouterEvaluationStart', 'workerCacheLookupStart', 'workerMatchedRouterSource', 'workerFinalRouterSource', 'redirectStart', 'redirectEnd', 'fetchStart', 'domainLookupStart', 'domainLookupEnd', 'connectStart', 'connectEnd', 'secureConnectionStart', 'requestStart', 'finalResponseHeadersStart',
  'firstInterimResponseStart', 'responseStart', 'responseEnd', 'transferSize', 'encodedBodySize', 'decodedBodySize', 'responseStatus', 'renderBlockingStatus', 'contentType', 'contentEncoding'];
for (const k of TIMING_NAMES) oDefine(PerformanceResourceTiming.prototype, k, { ...oGetDesc({ get [k]() { return S(this).parts[k] ?? (k.endsWith('RouterSource') ? '' : 0); } }, k), enumerable: true, configurable: true });
idl(PerformanceResourceTiming);
const NAVIGATION_NAMES = ['unloadEventStart', 'unloadEventEnd', 'domInteractive', 'domContentLoadedEventStart', 'domContentLoadedEventEnd', 'domComplete', 'loadEventStart', 'loadEventEnd', 'activationStart', 'criticalCHRestart'];
class PerformanceNavigationTiming extends PerformanceResourceTiming {
  constructor() { illegal(); }
  get type() { return S(this).nav.type; }
  get redirectCount() { return S(this).nav.redirectCount; }
  get notRestoredReasons() { S(this); return null; }
}
for (const k of NAVIGATION_NAMES) oDefine(PerformanceNavigationTiming.prototype, k, { ...oGetDesc({ get [k]() { return S(this).nav[k] ?? 0; } }, k), enumerable: true, configurable: true });
class PerformanceServerTiming {
  constructor() { illegal(); }
  get name() { return S(this).name; } get duration() { return S(this).time; } get description() { return S(this).text; }
  toJSON() { S(this); const { name, duration, description } = this; return { name, duration, description }; }
}
idl(PerformanceServerTiming);
/** The header `Server-Timing`. */
function serverTimes(headers) {
  const t = headerOf(headers, 'server-timing') ?? '', out = [];
  let i = 0;
  const blank = () => { while (t[i] === ' ' || t[i] === '\t') i++; }, token = () => { const from = i; while (i < t.length && /[!#$%&'*+.^`|~\w-]/.test(t[i])) i++; return t.slice(from, i); };
  /** "…" to its end; '' without one. */
  const quoted = () => { const from = i; let v = ''; for (i++; i < t.length && t[i] !== '"'; i++) { if (t[i] === '\\') i++; v += t[i] ?? ''; } if (i >= t.length) { i = from + 1; return ''; } i++; return v; };
  while (i < t.length) {
    blank();
    const name = token();
    if (name === '') break;
    let time, text;
    for (;;) {
      // (What does not belong here is passed over.)
      while (i < t.length && t[i] !== ';' && t[i] !== ',') i++;
      if (t[i] !== ';') break;
      i++; blank();
      const k = lower(token());
      let v = '';
      blank();
      if (t[i] === '=') { i++; blank(); v = t[i] === '"' ? quoted() : token(); }
      if (k === 'dur') time ??= parseFloat(v) || 0; else if (k === 'desc') text ??= v;
    }
    i++;
    out.push(brand(oCreate(PerformanceServerTiming.prototype), { name, time: time ?? 0, text: text ?? '' }));
  }
  return out;
}
const INITIATORS = { script: 'script', style: 'link', image: 'img', '': 'fetch', iframe: 'iframe', frame: 'frame', object: 'object', embed: 'embed', json: 'script', text: 'script' };
/** "Minimize a supported MIME type": scripts cannot learn exactly what another file was. */
function shortType(headers) {
  const t = typeOf(headers)?.essence ?? '';
  if (SCRIPT_TYPES.has(t)) return 'text/javascript';
  if (/^(?:application|text)\/json$|\+json$/.test(t)) return 'application/json';
  if (t === 'image/svg+xml') return t;
  if (XML_TYPE.test(t)) return 'application/xml';
  return IMAGE_TYPE.test(t) || /^(?:audio|video|font)\//.test(t) || ['text/html', 'text/css', 'text/plain', 'text/vtt'].includes(t) ? t : '';
}
const shortEncoding = (headers) => { const l = (headerOf(headers, 'content-encoding') ?? '').split(',').map((x) => lower(x.trim())).filter((x) => x !== ''); return l.length === 0 ? '' : l.length > 1 ? 'multiple' : ['gzip', 'deflate', 'br', 'zstd', 'dcb', 'dcz', 'identity'].includes(l[0]) ? l[0] : '@unknown'; };
/** The times of an exchange, as far as another site lets them be seen. `t` = what `doFetch` knows: { r, x, url, begun, moved: when the last redirect came, sent, hops, came, size, open, plain }. */
function timesOf({ r, x, url, begun, moved, hops, came, size, open }, navigation) {
  const at = (v) => Math.max(0, v - startTime), start = at(begun), fine = x.error === undefined, shown = fine && (x.type === 'basic' || x.type === 'cors') && (navigation || (r.dest !== 'iframe' && r.dest !== 'frame') || open), last = hops > 0 ? at(moved) : start;
  const seen = (v) => (open ? v : 0), secure = open && /^https/.test(x.url || url);
  return {
    initiatorType: navigation ? 'navigation' : r.by ?? INITIATORS[r.dest ?? ''] ?? 'other', deliveryType: '', nextHopProtocol: open && fine ? 'http/1.1' : '', redirectStart: hops > 0 ? seen(start) : 0, redirectEnd: hops > 0 ? seen(last) : 0, fetchStart: open ? last : start,
    domainLookupStart: seen(last), domainLookupEnd: seen(last), connectStart: seen(last), connectEnd: seen(last), secureConnectionStart: secure ? last : 0, requestStart: seen(last), finalResponseHeadersStart: fine ? seen(at(came)) : 0, responseStart: fine ? seen(at(came)) : 0, responseEnd: performanceNow(),
    transferSize: open && fine ? 300 + (shown ? size : 0) : 0, encodedBodySize: shown ? size : 0, decodedBodySize: shown ? size : 0, responseStatus: shown ? x.status ?? 0 : 0, renderBlockingStatus: r.blocking ? 'blocking' : 'non-blocking', contentType: shown ? shortType(x.headers ?? []) : '', contentEncoding: shown ? shortEncoding(x.headers ?? []) : '',
  };
}
// The room for `resource` entries ("add a PerformanceResourceTiming entry"): what comes after it is full waits in `spill` until
// the page has been told.
let timingRoom = 250, timingsFull = false, resources = 0;
const spill = [];
function keepTiming(o) { resources++; entryList.push(o); }
function addTiming(t) {
  if (t.r.dest === 'sharedworker') return;
  const parts = timesOf(t), start = Math.max(0, t.begun - startTime);
  const o = brand(oCreate(PerformanceResourceTiming.prototype), { name: t.url.replace(/#.*$/s, ''), type: 'resource', start, time: parts.responseEnd - start, parts, server: Object.freeze(t.open ? serverTimes(t.x.headers ?? []) : []) });
  tellObservers(o);
  if (resources < timingRoom && !timingsFull) { keepTiming(o); return; }
  spill.push(o);
  if (timingsFull) return;
  timingsFull = true;
  addTimer(() => {
    while (spill.length > 0) {
      const before = spill.length;
      if (resources >= timingRoom) fire(performance, 'resourcetimingbufferfull');
      while (spill.length > 0 && resources < timingRoom) keepTiming(spill.shift());
      if (before <= spill.length) { dropped.resource = (dropped.resource ?? 0) + spill.length; spill.length = 0; }
    }
    timingsFull = false;
  }, 0, false, []);
}

// ---- the times of the page itself

/** They are kept with the document (`S(document).times`) and change while it loads: { type, redirectCount, domInteractive … }. */
const pageTimes = () => (S(document).times ??= { type: 'navigate', redirectCount: 0 });
let navigationEntry = null;
/** `t` = how the page came (`timesOf`), or null for one that did not come over the network. `began` = when the way to it did. */
function pageBegins(t, began, type) {
  startTime = Math.min(began, hNow());
  const times = pageTimes();
  times.type = type;
  times.redirectCount = t !== null && t.open ? t.hops : 0;
  times.domLoading = performanceNow();
  const now = performanceNow(), parts = t === null ? { initiatorType: 'navigation', deliveryType: '', nextHopProtocol: '', renderBlockingStatus: 'non-blocking', contentType: '', contentEncoding: '', responseEnd: now, ...(/^http/.test(S(document).url) ? { responseStart: now, finalResponseHeadersStart: now, transferSize: 300, responseStatus: 200, nextHopProtocol: 'http/1.1' } : {}) } : timesOf(t, true);
  if (parts.secureConnectionStart === undefined && /^https/.test(S(document).url)) parts.secureConnectionStart = now;
  const s = { name: S(document).url.replace(/#.*$/s, ''), type: 'navigation', start: 0, time: 0, parts, server: Object.freeze(t !== null ? serverTimes(t.x.headers ?? []) : serverTimes(headerList(frame ? '' : hHeaders()))), nav: times };
  if (navigationEntry) { const i = entryList.indexOf(navigationEntry); if (i >= 0) entryList.splice(i, 1); }
  entryList.unshift((navigationEntry = brand(oCreate(PerformanceNavigationTiming.prototype), s)));
}
/** A moment of the loading of the page has come. */
function pageTime(name) { const t = pageTimes(); t[name] ??= performanceNow(); if (name === 'loadEventEnd' && navigationEntry) tellObservers(navigationEntry); }
/** All that has come of the page is read. */
function pageCame(size, waits = false) { if (navigationEntry) { const p = S(navigationEntry).parts; p.responseEnd = waits ? undefined : performanceNow(); if (p.transferSize) { p.transferSize = 300 + size; p.encodedBodySize = p.decodedBodySize = size; } } }
/** Zero says that it has not been; the others can be at the very beginning. */
const MAYBE_TIMES = new Set(['redirectStart', 'redirectEnd', 'secureConnectionStart', 'unloadEventStart', 'unloadEventEnd']), ALWAYS_TIMES = new Set(['navigationStart', 'fetchStart', 'domainLookupStart', 'domainLookupEnd', 'connectStart', 'connectEnd', 'requestStart']);
class PerformanceTiming {
  constructor() { illegal(); }
  toJSON() { const o = {}; for (const k of TIMING_ATTRIBUTES) o[k] = this[k]; return o; }
}
/** A time of `performance.timing`, from the beginning of the page; undefined = it has not been. */
const timeNamed = (k) => (k === 'navigationStart' ? 0 : pageTimes()[k] ?? (navigationEntry && S(navigationEntry).parts[k]) ?? undefined);
for (const k of TIMING_ATTRIBUTES) oDefine(PerformanceTiming.prototype, k, { ...oGetDesc({ get [k]() { S(this); const v = timeNamed(k); return v || (v !== undefined && !MAYBE_TIMES.has(k)) || ALWAYS_TIMES.has(k) ? Math.floor(startTime + (v ?? 0)) : 0; } }, k), enumerable: true, configurable: true });
class PerformanceNavigation {
  constructor() { illegal(); }
  get type() { S(this); return { navigate: 0, reload: 1, back_forward: 2 }[pageTimes().type] ?? 0; }
  get redirectCount() { S(this); return pageTimes().redirectCount; }
  toJSON() { const { type, redirectCount } = this; return { type, redirectCount }; }
}
const inOrder = (list) => list.slice().sort((a, b) => S(a).start - S(b).start);
const pickEntries = (list, name, type) => inOrder(list.filter((e) => (name === undefined || S(e).name === str(name)) && (type === undefined || S(e).type === str(type))));
/** A mark by its name or a number → a time. */
function momentOf(v) {
  if (typeof v === 'number') { if (v < 0) throw new TypeError('A negative time'); return finite(v); }
  const n = str(v), m = entryList.findLast((e) => S(e).type === 'mark' && S(e).name === n);
  if (m) return S(m).start;
  if (!isTimingName(n)) fail('SyntaxError', `The mark '${n}' does not exist.`);
  if (n === 'navigationStart') return 0;
  const t = performance.timing[n];
  if (t === 0) fail('InvalidAccessError', `'${n}' has not been yet`);
  return t - performance.timing.navigationStart;
}
class Performance extends EventTarget {
  constructor() { illegal(); }
  get timeOrigin() { S(this); return startTime; }
  now() { S(this); return performanceNow(); }
  mark(name, options = undefined) { S(this); if (arguments.length < 1) few(1, arguments.length); return addEntry(oCreate(PerformanceMark.prototype), { ...S(new PerformanceMark(name, options)) }); }
  measure(name, from = undefined, to = undefined) {
    S(this);
    if (arguments.length < 1) few(1, arguments.length);
    const n = str(name);
    let start, end, detail = null;
    const d = (typeof from === 'object' || typeof from === 'function') && from !== null ? from : null;
    if (d !== null && (d.start !== undefined || d.end !== undefined || d.duration !== undefined || d.detail !== undefined)) {
      if (to !== undefined) throw new TypeError('An end beside the options');
      if (d.start === undefined && d.end === undefined) throw new TypeError('start or end is needed');
      if (d.start !== undefined && d.end !== undefined && d.duration !== undefined) throw new TypeError('start, end and duration together');
      end = d.end !== undefined ? momentOf(d.end) : d.start !== undefined && d.duration !== undefined ? momentOf(d.start) + momentOf(+d.duration) : performanceNow();
      start = d.start !== undefined ? momentOf(d.start) : d.duration !== undefined ? momentOf(d.end) - momentOf(+d.duration) : 0;
      detail = d.detail === undefined ? null : structuredClone(d.detail);
    } else {
      end = to !== undefined ? momentOf(to) : performanceNow();
      start = from !== undefined && from !== null && d === null ? momentOf(from) : 0;
    }
    return addEntry(oCreate(PerformanceMeasure.prototype), { name: n, type: 'measure', start, time: end - start, detail });
  }
  clearMarks(name = undefined) { S(this); clearEntries('mark', name); }
  clearMeasures(name = undefined) { S(this); clearEntries('measure', name); }
  clearResourceTimings() { S(this); clearEntries('resource', undefined); resources = 0; }
  setResourceTimingBufferSize(n) { S(this); if (arguments.length < 1) few(1, arguments.length); timingRoom = n >>> 0; }
  getEntries() { S(this); return inOrder(entryList); }
  getEntriesByType(type) { S(this); if (arguments.length < 1) few(1, arguments.length); return pickEntries(entryList, undefined, type); }
  getEntriesByName(name, type = undefined) { S(this); if (arguments.length < 1) few(1, arguments.length); return pickEntries(entryList, name, type); }
  toJSON() { const o = { timeOrigin: startTime }; if (!frame?.worker) Object.assign(o, { timing: this.timing.toJSON(), navigation: this.navigation.toJSON() }); return o; }
}
const clearEntries = (type, name) => { const n = name === undefined ? undefined : str(name); for (let i = entryList.length - 1; i >= 0; i--) { const s = S(entryList[i]); if (s.type === type && (n === undefined || s.name === n)) entryList.splice(i, 1); } };
idl(Performance);
handlerAccessors(Performance.prototype, ['resourcetimingbufferfull']);
const performance = brand(oCreate(Performance.prototype), { listeners: null });
if (!frame?.worker) {
  idl(PerformanceNavigationTiming);
  idl(PerformanceTiming);
  idl(PerformanceNavigation, { constants: { TYPE_NAVIGATE: 0, TYPE_RELOAD: 1, TYPE_BACK_FORWARD: 2, TYPE_RESERVED: 255 } });
  const timing = brand(oCreate(PerformanceTiming.prototype), {}), navigation = brand(oCreate(PerformanceNavigation.prototype), {});
  member(Performance, { get timing() { S(this); return timing; }, get navigation() { S(this); return navigation; } });
}
class PerformanceObserverEntryList {
  constructor() { illegal(); }
  getEntries() { return inOrder(S(this).entries); }
  getEntriesByType(type) { if (arguments.length < 1) few(1, arguments.length); return pickEntries(S(this).entries, undefined, type); }
  getEntriesByName(name, type = undefined) { if (arguments.length < 1) few(1, arguments.length); return pickEntries(S(this).entries, name, type); }
}
idl(PerformanceObserverEntryList);
const entriesOf = (list) => brand(oCreate(PerformanceObserverEntryList.prototype), { entries: list });
const ENTRY_TYPES = Object.freeze(frame?.worker ? ['mark', 'measure', 'resource'] : ['event', 'first-input', 'largest-contentful-paint', 'long-animation-frame', 'longtask', 'mark', 'measure', 'navigation', 'paint', 'resource', 'visibility-state']);
class PerformanceObserver {
  constructor(f) { if (arguments.length < 1) few(1, arguments.length); if (typeof f !== 'function') throw new TypeError('not a function'); brand(this, { f, self: this, list: [], types: new Set(), kind: null, told: false }); }
  static get supportedEntryTypes() { return ENTRY_TYPES; }
  observe(options = undefined) {
    const s = S(this), d = dict(options);
    if (d.entryTypes === undefined && d.type === undefined) throw new TypeError('entryTypes or type is needed');
    if (d.entryTypes !== undefined && d.type !== undefined) throw new TypeError('entryTypes stands alone');
    const kind = d.entryTypes !== undefined ? 'many' : 'one';
    if (kind === 'many' && (typeof d.entryTypes !== 'object' || d.entryTypes === null || typeof d.entryTypes[Symbol.iterator] !== 'function')) throw new TypeError('entryTypes is not a sequence');
    if (s.kind !== null && s.kind !== kind) fail('InvalidModificationError', 'The observer already listens in the other way');
    s.kind = kind;
    const types = (kind === 'many' ? [...d.entryTypes].map(str) : [str(d.type)]).filter((t) => ENTRY_TYPES.includes(t));
    if (types.length === 0) return;
    if (kind === 'many') s.types = new Set(types); else s.types.add(types[0]);
    if (kind === 'one' && types[0] === 'event') s.least = Math.max(16, d.durationThreshold === undefined ? 104 : finite(d.durationThreshold));
    observers.add(s);
    if (kind === 'one' && d.buffered) { const old = pickEntries(types[0] === 'event' ? io.log : types[0] === 'largest-contentful-paint' ? largest.log : types[0] === 'longtask' ? longTasks : entryList, undefined, types[0]).filter((e) => (S(e).type !== 'event' || S(e).time >= s.least) && (S(e).type !== 'navigation' || pageTimes().loadEventEnd !== undefined)); if (old.length) give(s, old); }
  }
  disconnect() { const s = S(this); observers.delete(s); s.list.length = 0; s.types.clear(); s.kind = null; }
  takeRecords() { return S(this).list.splice(0); }
}
idl(PerformanceObserver);
