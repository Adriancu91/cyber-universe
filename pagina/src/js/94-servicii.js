// What a site keeps and runs by itself: `caches` (Service Workers 5) and service workers: a program of the site that answers
// instead of the network. The registrations and their rules live in the page's own realm (`X.services`); every realm has its
// own objects for them. They exist only if the page engine wants them (`Pagina::service_workers`); `caches`, always.

const problem = ([kind, message]) => (kind === 'TypeError' ? new TypeError(message) : new DOMException(message, kind));
const secureHere = () => S(win).api.secure();
const ownOrigin = () => { const o = originOf(S(document)); return o.startsWith('null:') ? null : o; };
const noHash = (u) => u.replace(/#.*$/s, '');

// ---- answers as plain records: what a cache keeps, what a worker gives back

/** The state of a Response → a record whose body is read; a promise. */
async function answerRecord(s) {
  if (bodyUsed(s) || (s.bodyStream && S(s.bodyStream).reader)) throw new TypeError('The body was already read');
  const stream = s.bodyStream ?? s.body?.stream, bytes = s.body === null ? null : stream ? await readAll(stream) : s.body.bytes;
  if (s.body !== null) s.used = true;
  return { type: s.type, url: s.url, redirected: s.redirected, status: s.status, text: s.statusText, headers: S(s.headers).list.map((h) => h.slice()), bytes, hidden: s.hidden === undefined ? undefined : { ...s.hidden, bytes: await wholeHidden(s.hidden) } };
}
/** The body of an answer of another site, which scripts do not see. */
const wholeHidden = (h) => new Promise((go, no) => { if (!h.feed) { go(h.bytes ?? null); return; } gather(h.feed, (bytes, error) => { h.feed = undefined; h.bytes = bytes; if (error === null) go(bytes); else no(networkError(error)); }); });
/** A Response of this realm from a record. */
const answerObject = (a) => brand(oCreate(Response.prototype), { type: a.type, url: a.url, redirected: a.redirected, status: a.status, statusText: a.text, headers: newHeaders('immutable', a.headers), body: a.bytes === null ? null : { bytes: a.bytes }, used: false, hidden: a.hidden });
const requestRecord = (s) => ({ method: s.method, url: s.url, headers: S(s.headers).list.map((h) => h.slice()), mode: s.mode, credentials: s.credentials, cache: s.cache, redirect: s.redirect, referrer: s.referrer, referrerPolicy: s.referrerPolicy, integrity: s.integrity, keepalive: s.keepalive, dest: s.dest ?? '', reload: !!s.reload });
const requestObject = (r, signal = newSignal()) => brand(oCreate(Request.prototype), { ...r, body: r.bytes ? { bytes: r.bytes } : null, headers: newHeaders('immutable', r.headers), signal, used: false, duplex: 'half' });

// ---- caches: site → name → { name, list of { request, answer } }

/** The caches of this site; what was kept before is read now. */
function cachesHere(key = undefined) {
  // (With a service worker, which is of the whole site, its caches.)
  const own = ownOrigin(), origin = own === null ? null : key ?? (S(win).client?.sw ? own : storeKey());
  if (origin === null || !allows(S(document), 'allow-same-origin')) fail('SecurityError', 'This document has no caches');
  const all = (X.caches ??= new Map());
  let a = all.get(origin);
  if (!a) {
    all.set(origin, (a = { origin, list: new Map(), next: 1 }));
    const old = hDatabase(origin, 'c/') ?? [], found = [];
    for (let i = 0; i + 1 < old.length; i += 2) { const m = /^c\/(\d+)\/(\d+)$/.exec(old[i]); if (m) found.push([+m[1], +m[2], new Uint8Array(old[i + 1])]); }
    found.sort((x, y) => x[0] - y[0] || x[1] - y[1]);
    const byId = new Map();
    for (const [id, n, bytes] of found) {
      a.next = Math.max(a.next, id + 1);
      if (n === 0) { const name = utf8Text(bytes).slice(1), c = { id, name, list: [], next: 1, at: a, gone: false }; byId.set(id, c); a.list.set(name, c); continue; }
      const c = byId.get(id), size = new DataView(bytes.buffer, bytes.byteOffset).getUint32(0);
      if (!c) continue;
      const m = JSON.parse(utf8Text(bytes.slice(4, 4 + size))), body = bytes.slice(4 + size);
      if (m.hidden) m.answer.hidden = { ...m.hidden, bytes: body }; else if (m.answer.bytes !== null) m.answer.bytes = body;
      c.next = Math.max(c.next, n + 1);
      c.list.push({ n, request: m.request, answer: m.answer });
    }
  }
  return a;
}
const keepCache = (c, n, bytes) => { if (!c.gone) hSetDatabase(c.at.origin, `c/${c.id}/${n}`, bytes === null ? null : bytes.slice().buffer); };
function keepEntry(c, e) {
  const { hidden, ...answer } = e.answer, body = hidden ? hidden.bytes ?? new Uint8Array(0) : answer.bytes ?? new Uint8Array(0), head = utf8(JSON.stringify({ request: e.request, answer: { ...answer, bytes: answer.bytes === null ? null : 0 }, hidden: hidden ? { ...hidden, bytes: undefined, feed: undefined } : undefined })), size = new Uint8Array(4);
  new DataView(size.buffer).setUint32(0, head.length);
  keepCache(c, e.n, concat([size, head, body]));
}
/** Does the kept entry answer this question? */
function cacheFits(e, q, o) {
  if (!o.ignoreMethod && q.method !== 'GET') return false;
  let a = noHash(q.url), b = noHash(e.request.url);
  if (o.ignoreSearch) { a = a.replace(/\?.*$/s, ''); b = b.replace(/\?.*$/s, ''); }
  if (a !== b) return false;
  const vary = o.ignoreVary ? null : headerOf(e.answer.headers, 'vary');
  return vary === null || vary.split(',').map((x) => lower(x.trim())).every((k) => k === '' || (k !== '*' && headerOf(e.request.headers, k) === headerOf(q.headers, k)));
}
const cacheQuestion = (v) => requestRecord(branded(v) && v instanceof Request ? S(v) : S(new Request(v)));
const cacheOptions = (v, many = false) => { const d = dict(v); return { ignoreSearch: !!d.ignoreSearch, ignoreMethod: !!d.ignoreMethod, ignoreVary: !!d.ignoreVary, cacheName: !many || d.cacheName === undefined ? undefined : str(d.cacheName) }; };
const cacheOf = (o) => { const c = S(o).cache_; if (c === undefined) throw new TypeError('Illegal invocation'); return c; };
const turn = () => new Promise((go) => addTimer(go, 0, false, []));
function cachePut(c, list) {
  // (All of them are put, or none.)
  const made = [];
  for (const [request, answer] of list) {
    if (made.some((e) => cacheFits(e, request, {}))) fail('InvalidStateError', 'Two of the requests are the same');
    made.push({ n: 0, request, answer });
  }
  for (const e of made) {
    for (const old of c.list.filter((x) => cacheFits(x, e.request, {}))) { c.list.splice(c.list.indexOf(old), 1); keepCache(c, old.n, null); }
    e.n = c.next++;
    c.list.push(e);
    keepEntry(c, e);
  }
}
/** What a script gets of a kept entry: an answer of another site only if it may come into this page ("cross-origin resource policy"). */
function fromCache(e) {
  const { type, hidden } = e.answer, d = S(document);
  if (type === 'opaque' && hidden?.headers && originOfUrl(hidden.url) !== originOf(d) && !mayUse(d, originOf(d), hidden.headers, hidden.url, { first: hidden.first, cred: hidden.cred ?? true })) throw new TypeError('The other site keeps it for itself (Cross-Origin-Resource-Policy)');
  return answerObject(e.answer);
}
const badVary = (headers) => (headerOf(headers, 'vary') ?? '').split(',').some((x) => x.trim() === '*');
async function cacheAdd(c, inputs) {
  const requests = inputs.map((x) => new Request(x));
  for (const r of requests) if (!/^https?:/.test(S(r).url) || S(r).method !== 'GET') throw new TypeError('Only GET requests of the web can be kept');
  const stop = new AbortController();
  try {
    const list = await Promise.all(requests.map(async (r) => {
      const a = await fetchWhole(r, stop.signal), s = S(a);
      if (s.type === 'error' || (s.type !== 'opaque' && (s.status < 200 || s.status > 299)) || (s.hidden?.status ?? s.status) === 206 || badVary(S(s.headers).list)) throw new TypeError('The answer cannot be kept');
      return [requestRecord(S(r)), await answerRecord(s)];
    }));
    cachePut(c, list);
  } catch (x) { stop.abort(); throw x; }
}
const fetchWhole = (r, signal) => { S(win).whole = true; return fetch(r, { signal: signal === undefined ? S(r).signal : AbortSignal.any([signal, S(r).signal]) }); };

class Cache {
  constructor() { illegal(); }
  async match(request, options = undefined) { const c = cacheOf(this); if (arguments.length < 1) few(1, arguments.length); const q = cacheQuestion(request), o = cacheOptions(options); await turn(); const e = c.list.find((x) => cacheFits(x, q, o)); return e ? fromCache(e) : undefined; }
  async matchAll(request = undefined, options = undefined) { const c = cacheOf(this), q = request === undefined ? null : cacheQuestion(request), o = cacheOptions(options); await turn(); return Object.freeze(c.list.filter((x) => q === null || cacheFits(x, q, o)).map(fromCache)); }
  async add(request) { const c = cacheOf(this); if (arguments.length < 1) few(1, arguments.length); await cacheAdd(c, [request]); }
  async addAll(requests) { const c = cacheOf(this); if (arguments.length < 1) few(1, arguments.length); await cacheAdd(c, seqArg(requests, (x) => (branded(x) && x instanceof Request ? x : usv(x)))); }
  async put(request, response) {
    const c = cacheOf(this);
    if (arguments.length < 2) few(2, arguments.length);
    const q = cacheQuestion(request);
    if (!/^https?:/.test(q.url) || q.method !== 'GET') throw new TypeError('Only GET requests of the web can be kept');
    if (!branded(response) || !(response instanceof Response)) throw new TypeError('not a Response');
    const s = S(response);
    if (s.status === 206) throw new TypeError('A part of a file cannot be kept');
    if (badVary(S(s.headers).list)) throw new TypeError('Vary: * cannot be kept');
    const a = await answerRecord(s);
    await turn();
    cachePut(c, [[q, a]]);
  }
  async delete(request, options = undefined) { const c = cacheOf(this); if (arguments.length < 1) few(1, arguments.length); const q = cacheQuestion(request), o = cacheOptions(options); await turn(); const l = c.list.filter((x) => cacheFits(x, q, o)); for (const e of l) { c.list.splice(c.list.indexOf(e), 1); keepCache(c, e.n, null); } return l.length > 0; }
  async keys(request = undefined, options = undefined) { const c = cacheOf(this), q = request === undefined ? null : cacheQuestion(request), o = cacheOptions(options); await turn(); return Object.freeze(c.list.filter((x) => q === null || cacheFits(x, q, o)).map((e) => requestObject(e.request))); }
}
idl(Cache, { expose: secureHere() });
class CacheStorage {
  constructor() { illegal(); }
  async match(request, options = undefined) {
    S(this);
    if (arguments.length < 1) few(1, arguments.length);
    const q = cacheQuestion(request), o = cacheOptions(options, true), a = cachesHere(S(this).key);
    await turn();
    for (const c of o.cacheName === undefined ? a.list.values() : [a.list.get(o.cacheName)]) { const e = c?.list.find((x) => cacheFits(x, q, o)); if (e) return fromCache(e); }
    return undefined;
  }
  async has(cacheName) { S(this); if (arguments.length < 1) few(1, arguments.length); const n = str(cacheName), a = cachesHere(S(this).key); await turn(); return a.list.has(n); }
  async open(cacheName) {
    S(this);
    if (arguments.length < 1) few(1, arguments.length);
    const n = str(cacheName), a = cachesHere(S(this).key);
    // (What it will fetch may be meant for the cache: the bytes of other sites are kept too.)
    S(win).whole = true;
    await turn();
    let c = a.list.get(n);
    if (!c) { a.list.set(n, (c = { id: a.next++, name: n, list: [], next: 1, at: a, gone: false })); keepCache(c, 0, utf8(`.${n}`)); }
    return brand(oCreate(Cache.prototype), { cache_: c });
  }
  async delete(cacheName) { S(this); if (arguments.length < 1) few(1, arguments.length); const n = str(cacheName), a = cachesHere(S(this).key); await turn(); const c = a.list.get(n); if (!c) return false; a.list.delete(n); c.gone = true; hDropDatabase(a.origin, `c/${c.id}/`); return true; }
  async keys() { S(this); const a = cachesHere(S(this).key); await turn(); return [...a.list.keys()]; }
}
idl(CacheStorage, { expose: secureHere() });
const caches = brand(oCreate(CacheStorage.prototype), {});
if (secureHere()) oDefine(win, 'caches', { get: () => caches, set: undefined, enumerable: true, configurable: true });

// ---- clients: the windows and workers of a site

/** The client of a window or of a worker: { id, w, sw: the worker that answers for it, url }. */
const clientOf = (w) => (S(w).client ??= { id: uuid(), w, sw: null, url: S(S(w).api.document).url, waiting: [], told: false });
const isAlive = (c) => !S(c.w).dead;
/** A new page (or worker): who answers for it. `from` = the window that made it, for addresses without a site of their own. */
S(win).api.controlledBy = (sw, from) => {
  const c = clientOf(win);
  c.url = S(document).url;
  if (!X.services) return;
  const reg = sw ?? (/^(?:about|blob):/.test(c.url) && from && !S(from).dead ? clientOf(from).sw?.reg : undefined);
  if (reg?.active && secureHere() && ownOrigin() !== null) c.sw = reg.active;
};
S(win).ending.add(() => { const c = S(win).client; if (c?.sw && X.services) X.services.left(c); });

// ---- the registrations: only in the page's own realm

if (!frame && hServices()) {
  const regs = new Map(), jobs = new Map();
  const task = (f) => addTimer(f, 0, false, []);
  const V_ = X.services = { regs, begins() {} };
  /** The registration for an address: the longest scope. */
  V_.match = (url) => { let best = null; const u = noHash(url); for (const r of regs.values()) if (u.startsWith(r.scope) && (best === null || r.scope.length > best.scope.length)) best = r; return best; };
  V_.clients = (origin) => [...X.windows, ...(X.workerWindows ?? [])].filter((w) => !S(w).dead && !S(w).client?.reserved && originOf(S(S(w).api.document)) === origin).map(clientOf);
  const using = (reg) => [...X.windows, ...(X.workerWindows ?? [])].some((w) => !S(w).dead && S(w).client?.sw?.reg === reg);
  const toObjects = (x, f) => { for (const o of x.objects) if (!S(o.w).dead) S(o.w).api.task(() => { if (!S(o.w).dead) f(o); }); };
  const showReg = (reg) => { const { installing, waiting, active } = reg; toObjects(reg, (o) => { o.seen = { installing, waiting, active }; }); };
  const setState = (sw, state) => { sw.state = state; if (state === 'redundant') endWorker(sw); toObjects(sw, (o) => { o.state = state; S(o.w).api.tellService(o.self, 'statechange'); }); if (state === 'activated') for (const f of sw.waiting.splice(0)) f(); };
  const endWorker = (sw) => { const { w } = sw; if (w) task(() => { if (sw.busy > 0 || !sw.w) return; if (!S(sw.w).dead) killWindow(sw.w); sw.w = null; if (sw.state === 'redundant') sw.scripts = new Map(); }); };
  const queue = (scope, f) => {
    let q = jobs.get(scope);
    if (!q) jobs.set(scope, (q = []));
    q.push(f);
    const next = () => { if (q.length === 0) { jobs.delete(scope); return; } let over = false; q[0](() => { if (over) return; over = true; q.shift(); task(next); }); };
    if (!q.runs) { q.runs = true; task(next); }
  };
  V_.queue = queue;
  const newWorker = (reg, o) => ({ id: uuid(), url: o.url, type: o.type, state: 'parsed', reg, w: null, scripts: new Map(), csp: undefined, skip: false, busy: 0, waiting: [], starting: null, handles: false, objects: new Set(), ...o });
  /** The worker runs, or is started now; `done(false)` = it cannot. */
  V_.running = (sw, done) => {
    if (sw.w && !S(sw.w).dead) { done(true); return; }
    if (sw.starting) { sw.starting.push(done); return; }
    sw.starting = [done];
    let threw = false;
    const end = (ok) => { const l = sw.starting; sw.starting = null; for (const f of l) f(ok); };
    (X.workers ??= []).push({
      url: sw.url, type: sw.type, name: '', credentials: 'same-origin', kind: 'service', service: sw, stopped: false, owner: win, file: [sw.url, 'text/javascript', sw.scripts.get(sw.url)], csp: sw.csp, coep: sw.coep, endpoints: sw.endpoints, policy: sw.policy ?? '',
      report(message) { if (sw.starting) threw = true; hLog(`Service worker: ${message}`); },
      failed() { end(false); },
      ready(w) { sw.w = w; sw.handles = (S(w).listeners ?? []).some((l) => l.type === 'fetch') || !!S(w).handlers?.get?.('fetch'); end(!threw); },
    });
    hWorker();
  };
  /** An event in the worker; `done(good)` after all that it waits for. */
  V_.event = (sw, type, init, done) => {
    sw.busy++;
    V_.running(sw, (ok) => {
      const end = (good) => { sw.busy--; done(good); if (sw.busy === 0 && sw.state === 'redundant') endWorker(sw); if (sw.busy === 0 && sw.reg.waiting && sw.reg.active === sw) V_.tryActivate(sw.reg); };
      if (!ok) { init.failed?.(); end(false); return; }
      S(sw.w).api.task(() => S(sw.w).api.serviceEvent(type, init, end));
    });
  };
  const bring = (via, type, doc, url, done) => doFetch({ url, method: 'GET', headers: [['Service-Worker', 'script']], bytes: null, mode: 'same-origin', credentials: type === 'module' ? 'omit' : 'same-origin', redirect: 'error', inner: true, dest: 'serviceworker', cache: via === 'all' ? 'default' : 'no-cache', doc, origin: originText(doc), referrerPolicy: 'same-origin' }, (a) => {
    if (a.feed) gather(a.feed, (bytes, error) => done(error === null ? { ...a, feed: undefined, bytes } : { error })); else done(a);
  });
  /** "Update": brings the script again; a new one is installed. `done(error, reg)` */
  function update(reg, o, doc, done, next) {
    const newest = reg.installing ?? reg.waiting ?? reg.active;
    const no = (kind, message) => { if (!reg.installing && !reg.waiting && !reg.active && regs.get(reg.scope) === reg) forget(reg); done([kind, message]); next(); };
    bring(o.via ?? reg.via, o.type, doc, o.url, (a) => {
      if (a.error !== undefined) { no(a.policy || (a.error === 'a redirect' && !o.again) ? 'SecurityError' : 'TypeError', `The script could not be loaded: ${a.error}`); return; }
      if (a.status < 200 || a.status > 299) { no('TypeError', `The script could not be loaded (${a.status})`); return; }
      if (!SCRIPT_TYPES.has(typeOf(a.headers)?.essence ?? '')) { no('SecurityError', 'The file is not a script'); return; }
      const allowed = headerOf(a.headers, 'service-worker-allowed'), top = hUrlParse(allowed ?? './', o.url);
      if (top === null || top[ORIGIN] !== originOfUrl(o.url) || !hUrlParse(reg.scope, null)[PATHNAME].startsWith(top[PATHNAME])) { no('SecurityError', 'The scope is not under the path of the script'); return; }
      if (o.via) reg.via = o.via;
      const text = utf8Text(a.bytes), sw = newWorker(reg, { url: o.url, type: o.type });
      sw.scripts.set(o.url, text);
      sw.coep = embedderPolicy(a.headers, a.url); sw.endpoints = endpointsIn(a.headers, a.url);
      sw.csp = policiesFrom(a.headers, a.url); sw.policy = headerPolicy(headerOf(a.headers, 'referrer-policy'));
      const go = () => {
        V_.running(sw, (ok) => {
          if (!ok) { sw.state = 'redundant'; endWorker(sw); no('TypeError', 'The script of the service worker failed'); return; }
          if (reg.gone) { endWorker(sw); no('AbortError', 'The registration is gone'); return; }
          install(reg, sw, done, next);
        });
      };
      if (newest && newest.url === o.url && newest.type === o.type && newest.scripts.get(o.url) === text) {
        // The files that it has imported may be others.
        const rest = [...newest.scripts.keys()].filter((u) => u !== o.url);
        let left = rest.length, changed = false;
        const end = () => { if (changed) go(); else { done(null, reg); next(); } };
        if (left === 0) { end(); return; }
        for (const u of rest) doFetch({ url: u, method: 'GET', headers: [], bytes: null, mode: o.type === 'module' ? 'cors' : 'no-cors', credentials: o.type === 'module' ? 'omit' : 'same-origin', redirect: 'follow', inner: true, dest: o.type === 'module' ? 'serviceworker' : 'script', cache: reg.via === 'none' ? 'no-cache' : 'default', doc, origin: originText(doc) }, (x) => { const put = (bytes) => { const text = bytes === null ? null : utf8Text(bytes); if (text !== null) sw.scripts.set(u, text); if (text !== null && text !== newest.scripts.get(u)) changed = true; if (--left === 0) end(); }; if (x.error !== undefined || x.status > 299) put(null); else if (x.feed) gather(x.feed, (b, e) => put(e === null ? b : null)); else put(x.bytes); });
        return;
      }
      go();
    });
  }
  function install(reg, sw, done, next) {
    reg.installing = sw;
    sw.state = 'installing';
    showReg(reg);
    toObjects(sw, (o) => { o.state = 'installing'; });
    done(null, reg);
    // After the promise of `register`, which may be the one that makes the object.
    task(() => {
      toObjects(reg, (o) => S(o.w).api.tellService(o.self, 'updatefound'));
      V_.event(sw, 'install', {}, (good) => {
        if (reg.installing !== sw) { next(); return; }
        reg.installing = null;
        if (!good) { showReg(reg); setState(sw, 'redundant'); if (!reg.waiting && !reg.active && regs.get(reg.scope) === reg) forget(reg); next(); return; }
        const old = reg.waiting;
        reg.waiting = sw;
        showReg(reg);
        if (old) setState(old, 'redundant');
        setState(sw, 'installed');
        next();
        task(() => V_.tryActivate(reg));
      });
    });
  }
  V_.tryActivate = (reg) => {
    const sw = reg.waiting, old = reg.active;
    if (!sw || old?.state === 'activating') return;
    if (old && (old.busy > 0 || (!sw.skip && using(reg)))) return;
    reg.active = sw; reg.waiting = null;
    showReg(reg);
    if (old) setState(old, 'redundant');
    setState(sw, 'activating');
    for (const w of [...X.windows, ...(X.workerWindows ?? [])]) {
      if (S(w).dead) continue;
      const c = S(w).client;
      if (c?.sw?.reg === reg) control(c, sw);
      S(w).api.serviceReady?.();
    }
    keep(reg);
    V_.event(sw, 'activate', {}, () => { if (sw.state === 'activating') setState(sw, 'activated'); });
  };
  const control = (c, sw) => { c.sw = sw; S(c.w).api.task(() => { if (isAlive(c)) S(c.w).api.controllerChanged?.(); }); };
  V_.claim = (sw) => {
    for (const c of V_.clients(originOfUrl(sw.url))) {
      if (S(c.w).worker === 'service' || !S(c.w).api.secure() || V_.match(c.url) !== sw.reg || c.sw === sw) continue;
      const before = c.sw?.reg;
      control(c, sw);
      if (before && before !== sw.reg) settle(before);
    }
  };
  /** A client went away, or is another's now. */
  const settle = (reg) => task(() => { if (using(reg)) return; if (reg.gone) clear(reg); else V_.tryActivate(reg); });
  V_.left = (c) => { const { reg } = c.sw; c.sw = null; settle(reg); };
  const forget = (reg) => { if (regs.get(reg.scope) === reg) regs.delete(reg.scope); reg.gone = true; hSetDatabase(originOfUrl(reg.scope), `w/${reg.scope}`, null); };
  function clear(reg) {
    const l = [reg.installing, reg.waiting, reg.active].filter(Boolean);
    reg.installing = reg.waiting = reg.active = null;
    if (l.length === 0) return;
    showReg(reg);
    for (const sw of l) setState(sw, 'redundant');
  }
  V_.unregister = (reg, done) => queue(reg.scope, (next) => {
    const there = regs.get(reg.scope) === reg;
    if (there) { forget(reg); if (!using(reg)) clear(reg); }
    done(there);
    next();
  });
  const newReg = (scope, via) => ({ scope, via, installing: null, waiting: null, active: null, gone: false, objects: new Set(), preload: { enabled: false, headerValue: 'true' } });
  V_.register = (o, doc, done) => queue(o.scope, (next) => {
    let reg = regs.get(o.scope);
    if (reg) {
      const newest = reg.installing ?? reg.waiting ?? reg.active;
      if (newest && newest.url === o.url && newest.type === o.type && reg.via === o.via) { done(null, reg); next(); return; }
    } else regs.set(o.scope, (reg = newReg(o.scope, o.via)));
    update(reg, o, doc, done, next);
  });
  V_.update = (reg, doc, done, soft = false) => queue(reg.scope, (next) => {
    const newest = reg.installing ?? reg.waiting ?? reg.active;
    if (regs.get(reg.scope) !== reg || !newest) { done(['TypeError', 'The registration is gone']); next(); return; }
    update(reg, { url: newest.url, type: newest.type, byUser: !soft, again: true }, doc, done, next);
  });
  // What lasts after the page: the active worker of each registration, with its files.
  const keep = (reg) => hSetDatabase(originOfUrl(reg.scope), `w/${reg.scope}`, utf8(JSON.stringify({ scope: reg.scope, via: reg.via, url: reg.active.url, type: reg.active.type, policy: reg.active.policy, coep: reg.active.coep, places: [...reg.active.endpoints ?? []], scripts: [...reg.active.scripts], handles: reg.active.handles, preload: reg.preload })).buffer);
  V_.keep = (reg) => { if (reg.active && !reg.gone) keep(reg); };
  {
    const origin = ownOrigin(), old = origin === null ? null : hDatabase(origin, 'w/');
    for (let i = 0; old !== null && i + 1 < old.length; i += 2) {
      const m = JSON.parse(utf8Text(new Uint8Array(old[i + 1]))), reg = newReg(m.scope, m.via);
      reg.active = newWorker(reg, { url: m.url, type: m.type, state: 'activated', scripts: new Map(m.scripts), policy: m.policy, coep: m.coep, endpoints: new Map(m.places ?? []), handles: m.handles });
      reg.preload = m.preload;
      regs.set(m.scope, reg);
    }
    const mine = V_.match(S(document).url);
    if (mine?.active && secureHere()) clientOf(win).sw = mine.active;
    // (A newer script is looked for when the page is being read.)
    V_.begins = (d) => { const reg = clientOf(win).sw?.reg; if (reg) softUpdate(reg, d); };
    /** The page itself is asked from the worker of its site (`Page::open_through`); false = there is none. */
    let opened = null;
    hOn('openThrough', (method, type, body, referrer, side, reload, user) => {
      const { url } = S(document), c = clientOf(win), reg = c.sw?.reg;
      if (!reg?.active) return false;
      const bytes = body === null ? null : new Uint8Array(body), headers = type === '' ? [] : [['Content-Type', type]], from = referrer === '' ? undefined : originOfUrl(referrer);
      c.reserved = true;
      opened = null;
      const r = { url, method, headers, bytes, mode: 'navigate', dest: 'document', doc: null, top: true, user, side, from, origin: side || from === undefined ? 'null' : from, referrer, credentials: 'include', redirect: 'manual', cache: reload ? 'no-cache' : 'default', reload, next: c.id };
      askService(reg, r, { nav: true, method, url, headers, bytes, origin: r.origin, urls: [url] }, (a) => {
        if (a === null) { opened = ['network']; return; }
        const no = (why) => { a.feed?.drop(); hLog(`${url}: ${why}`); opened = ['failed', why]; };
        if (a.error !== undefined) { no(a.error); return; }
        const inside = a.type === 'opaqueredirect' ? a.hidden : a, to = inside && REDIRECTS.has(inside.status) ? placeIn(inside.headers) : null;
        if (to !== null) { a.feed?.drop(); const n = hUrlParse(to, a.url || url); if (n === null || !/^https?:$/.test(n[PROTOCOL])) no('a bad redirect'); else opened = ['redirect', n[HASH] === '' && url.includes('#') ? n[HREF] + url.slice(url.indexOf('#')) : n[HREF]]; return; }
        if (a.type === 'opaque' || a.type === 'opaqueredirect' || a.redirected) { no('an answer of the service worker that does not fit the request'); return; }
        const give = (bytes, error = null) => { if (error === null) opened = ['page', a.status, a.text, a.headers.map((h) => `${h[0]}: ${h[1]}`).join('\n'), bytes.slice().buffer]; else no(error); };
        if (a.feed) gather(a.feed, give); else give(a.bytes ?? new Uint8Array(0));
      });
      return true;
    });
    hOn('opened', (i) => opened?.[i]);
  }
}

// ---- the request goes to the worker first ("handle fetch")

/** The registration whose worker answers for this request; null = none. `r` as in `doFetch`. */
function serviceFor(r, nav, url) {
  if (r.doc?.view && S(r.doc.view).worker === 'service') return null;
  if (r.dest === 'serviceworker' || r.dest === 'report' || r.dest === 'object' || r.dest === 'embed' || !/^https?:/.test(url)) return null;
  if (r.forWorker) { const w = r.forWorker; return S(w).dead || S(w).worker === 'service' ? null : S(w).client?.sw?.reg ?? null; }
  if (nav || r.dest === 'worker' || r.dest === 'sharedworker') {
    if (nav && r.box && !r.box.has('allow-same-origin')) return null;
    const reg = X.services.match(url);
    return reg?.active ? reg : null;
  }
  const w = r.doc?.view;
  if (!w || S(w).dead) return null;
  return S(w).client?.sw?.reg ?? null;
}
/** After a navigation into its scope, a registration looks for a newer script ("soft update"). */
function softUpdate(reg, doc) { if (reg.soft || reg.gone) return; reg.soft = true; S(X.windows[0]).api.later(() => { reg.soft = false; if (!reg.gone) X.services.update(reg, S(S(X.windows[0]).api.document), () => {}, true); }); }
/** Asks the worker. `done(null)` = it has nothing to say: the network goes on. */
function askService(reg, r, { nav, method, url, headers, bytes, origin, urls }, done) {
  const first = nav || (!r.forWorker && (r.dest === 'worker' || r.dest === 'sharedworker')), sw = first ? reg.active : S(r.forWorker ?? r.doc.view).client.sw;
  let over = false;
  const end = (a) => { if (over) return; over = true; done(a); };
  const ask = () => {
    if (sw.w && !sw.handles) { end(null); return; }
    const w = r.forWorker ?? r.doc?.view, c = w && !S(w).dead ? clientOf(w) : null, sent = headers.filter((h) => !forbiddenHeader(h[0], h[1]));
    if (headerOf(sent, 'accept') === null) sent.push(['Accept', acceptFor(r)]);
    const said = (r.doc ? referrerText(r.referrer === undefined || r.referrer === 'about:client' ? referrerUrl(r.doc) : r.referrer, r.referrerPolicy || policyOf(r.doc), hUrlParse(url, null)) : r.referrer) ?? '';
    const first = nav ? { doc: r.doc, side: r.side, from: r.from, inside: r.inside, top: r.top, user: r.user, origin, trail: urls.slice(0, -1) } : undefined;
    X.services.event(sw, 'fetch', {
      request: { method, url, headers: sent, bytes, mode: r.mode, credentials: r.credentials, cache: r.cache === 'no-cache' && nav ? 'no-cache' : r.cache ?? 'default', redirect: nav ? 'manual' : r.redirect, referrer: said, referrerPolicy: r.referrerPolicy || (r.doc ? policyOf(r.doc) : '') || 'strict-origin-when-cross-origin', integrity: r.wants ?? r.integrity ?? '', keepalive: !!(r.kept ?? r.keepalive), dest: r.dest ?? '', reload: !!r.reload, first },
      clientId: nav ? '' : c?.id ?? '', preload: nav && method === 'GET' && reg.preload.enabled ? (give) => doFetch({ ...r, url, first, headers: [...headers, ['Service-Worker-Navigation-Preload', reg.preload.headerValue]], redirect: 'manual', inner: true, whole: true, direct: true }, give) : null, resultingClientId: first ? (r.next ??= uuid()) : '', origin: originOfUrl(sw.url), end, failed: () => end(null),
    }, () => {});
  };
  if (sw.state === 'activating') sw.waiting.push(ask); else addTimer(ask, 0, false, []);
  return () => { over = true; };
}

// ---- the objects of each realm

if (X.services && (secureHere() || S(document).url.startsWith('about:')) && frame?.worker !== 'none') {
  const V_ = X.services, objects = new Map(), inService = frame?.worker === 'service', me = inService ? X.workerJob.service : null;
  const swObject = (sw) => {
    if (!sw) return null;
    let o = objects.get(sw);
    if (!o) { o = oCreate(ServiceWorker.prototype); brand(o, { listeners: null, self: o, w: win, sw, state: sw.state }); objects.set(sw, o); sw.objects.add(S(o)); }
    return o;
  };
  const regObject = (reg) => {
    let o = objects.get(reg);
    if (!o) { o = oCreate(ServiceWorkerRegistration.prototype); brand(o, { listeners: null, self: o, w: win, reg, seen: { installing: reg.installing, waiting: reg.waiting, active: reg.active } }); objects.set(reg, o); reg.objects.add(S(o)); }
    return o;
  };
  S(win).ending.add(() => { for (const [x, o] of objects) x.objects.delete(S(o)); });
  class ServiceWorker extends EventTarget {
    constructor() { illegal(); }
    get scriptURL() { return S(this).sw.url; }
    get state() { return S(this).state; }
    postMessage(message, options = undefined) {
      if (arguments.length < 1) few(1, arguments.length);
      const { sw } = S(this), m = cloneMessage(message, options), from = inService ? { sw: me } : { client: clientOf(win) };
      V_.event(sw, 'message', { m, from, origin: originText(S(document)) }, () => {});
    }
  }
  handlerAccessors(ServiceWorker.prototype, ['statechange', 'error']);
  idl(ServiceWorker, { expose: secureHere() });
  class NavigationPreloadManager {
    constructor() { illegal(); }
    async enable() { needActive(this).enabled = true; V_.keep(S(this).reg); }
    async disable() { needActive(this).enabled = false; V_.keep(S(this).reg); }
    async setHeaderValue(value) { if (arguments.length < 1) few(1, arguments.length); const v = byteString(value); if (/[\0\r\n]/.test(v)) throw new TypeError('Bad value'); needActive(this).headerValue = v; V_.keep(S(this).reg); }
    async getState() { const { enabled, headerValue } = S(this).reg.preload; return { enabled, headerValue }; }
  }
  const needActive = (o) => { const { reg } = S(o); if (!reg.active) fail('InvalidStateError', 'There is no active worker'); return reg.preload; };
  idl(NavigationPreloadManager, { expose: secureHere() });
  class ServiceWorkerRegistration extends EventTarget {
    constructor() { illegal(); }
    get installing() { return swObject(S(this).seen.installing); }
    get waiting() { return swObject(S(this).seen.waiting); }
    get active() { return swObject(S(this).seen.active); }
    get navigationPreload() { const s = S(this); return (s.preload ??= brand(oCreate(NavigationPreloadManager.prototype), { reg: s.reg })); }
    get scope() { return S(this).reg.scope; }
    get updateViaCache() { return S(this).reg.via; }
    async update() {
      const { reg } = S(this);
      if (!(reg.installing ?? reg.waiting ?? reg.active) || (me && me.state === 'installing')) fail('InvalidStateError', 'There is nothing to update now');
      return calls((done) => V_.update(reg, S(document), done));
    }
    async unregister() { const { reg } = S(this); return new Promise((go) => V_.unregister(reg, (there) => S(win).api.task(() => go(there)))); }
  }
  handlerAccessors(ServiceWorkerRegistration.prototype, ['updatefound']);
  idl(ServiceWorkerRegistration, { expose: secureHere() });
  /** A call to the registrations; the promise is of this realm. */
  const calls = (f) => new Promise((go, no) => f((error, reg) => S(win).api.task(() => { if (S(win).dead) return; if (error) no(problem(error)); else go(regObject(reg)); })));
  class ServiceWorkerContainer extends EventTarget {
    constructor() { illegal(); }
    get controller() { S(this); return swObject(clientOf(win).sw); }
    get ready() { let s; try { s = S(this); if (!('ready' in s)) illegal(); } catch (e) { return Promise.reject(e); } if (!s.ready) { s.ready = Promise.withResolvers(); S(win).api.serviceReady(); } return s.ready.promise; }
    async register(scriptURL, options = undefined) {
      S(this);
      if (arguments.length < 1) few(1, arguments.length);
      const given = X.trusting ? compliant('TrustedScriptURL', scriptURL, 'ServiceWorkerContainer register') : usv(scriptURL), d = dict(options), type = d.type === undefined ? 'classic' : oneOf(d.type, ['classic', 'module'], 'type'), via = d.updateViaCache === undefined ? 'imports' : oneOf(d.updateViaCache, ['imports', 'all', 'none'], 'updateViaCache');
      const base = baseUrl(S(document)), u = hUrlParse(given, base);
      if (u === null) throw new TypeError(`'${given}' is not a valid address`);
      const fine = (p, what) => { if (!/^https?:$/.test(p[PROTOCOL])) throw new TypeError(`The ${what} is not on the web`); if (/%2f|%5c/i.test(p[PATHNAME])) throw new TypeError(`The ${what} has a hidden '/'`); };
      fine(u, 'script');
      const url = noHash(u[HREF]), p = d.scope === undefined ? hUrlParse('./', url) : hUrlParse(usv(d.scope), base);
      if (p === null) throw new TypeError('The scope is not a valid address');
      fine(p, 'scope');
      const origin = ownOrigin();
      if (origin === null || u[ORIGIN] !== origin || p[ORIGIN] !== origin) fail('SecurityError', 'The script and the scope belong to the site itself');
      if (S(win).dead) fail('InvalidStateError', 'The document is not shown');
      return calls((done) => V_.register({ url, scope: noHash(p[HREF]), type, via }, S(document), done));
    }
    async getRegistration(clientURL = '') {
      S(this);
      const u = hUrlParse(usv(clientURL), baseUrl(S(document)));
      if (u === null) throw new TypeError('Not a valid address');
      if (ownOrigin() === null || u[ORIGIN] !== ownOrigin()) fail('SecurityError', 'The address belongs to another site');
      await turn();
      const reg = V_.match(u[HREF]);
      return reg ? regObject(reg) : undefined;
    }
    async getRegistrations() { S(this); const o = ownOrigin(); if (o === null) fail('SecurityError', 'This document has no service workers'); await turn(); return Object.freeze([...V_.regs.values()].filter((r) => originOfUrl(r.scope) === o).map(regObject)); }
    startMessages() { S(this); startTelling(); }
  }
  handlerAccessors(ServiceWorkerContainer.prototype, ['controllerchange', 'message', 'messageerror']);
  {
    const d = oGetDesc(ServiceWorkerContainer.prototype, 'onmessage'), was = d.set;
    d.set = oGetDesc({ set onmessage(v) { rApply(was, this, [v]); startTelling(); } }, 'onmessage').set;
    oDefine(ServiceWorkerContainer.prototype, 'onmessage', d);
  }
  idl(ServiceWorkerContainer, { expose: secureHere() });
  const container = oCreate(ServiceWorkerContainer.prototype);
  brand(container, { listeners: null, self: container, ready: null });
  const startTelling = () => { const c = clientOf(win); c.told = true; for (const f of c.waiting.splice(0)) S(win).api.task(f); };
  if (!frame?.worker) addListener(S(document), document, 'DOMContentLoaded', () => startTelling(), { once: true }); else clientOf(win).told = true;
  Object.assign(S(win).api, {
    tellService(o, type) { dispatch(S(o), o, makeEvent(Event, type)); },
    serviceReady() { const s = S(container); if (!s.ready || s.ready.over) return; const reg = V_.match(clientOf(win).url); if (reg?.active) { s.ready.over = true; S(win).api.task(() => s.ready.resolve(regObject(reg))); } },
    controllerChanged() { dispatch(S(container), container, makeEvent(Event, 'controllerchange')); },
    /** A message from a service worker to this client. */
    fromService(m, sw, origin) {
      const c = clientOf(win), tell = () => { if (S(win).dead) return; const { data, ports, failed } = receiveMessage(m), e = messageEvent(failed ? 'messageerror' : 'message', { data, ports, origin }); S(e).source = swObject(sw); dispatch(S(container), container, e); };
      if (c.told) S(win).api.task(tell); else c.waiting.push(tell);
    },
  });
  const place_ = (C) => oDefine(C.prototype, 'serviceWorker', { ...oGetDesc({ get serviceWorker() { S(this); if (!secureHere()) return undefined; if (!allows(S(document), 'allow-same-origin')) fail('SecurityError', 'A sandboxed document has no service workers'); return container; } }, 'serviceWorker'), enumerable: true, configurable: true });
  if (secureHere()) place_(Navigator);

  // ---- inside a service worker
  if (inService) {
    const events = new Set(), noticeJustPressed = () => hNow() - (X.noticePressed ?? -Infinity) < 5000;
    const ExtendableEvent = eventClass('ExtendableEvent', Event, [], {
      waitUntil(f) {
        if (arguments.length < 1) few(1, arguments.length);
        const s = S(this);
        if (!s.trusted || !s.waits || (!s.dispatching && s.waits.left === 0)) fail('InvalidStateError', 'The event is over');
        hold(s.waits, Promise.resolve(f));
      },
    });
    /** One more promise that the event waits for. */
    const hold = (x, p) => { x.left++; const end = (ok) => { if (!ok) x.good = false; microtask(() => { x.left--; x.check(); }); }; p.then(() => end(true), () => end(false)); };
    const InstallEvent = eventClass('InstallEvent', ExtendableEvent, [], { async addRoutes() { throw new TypeError('Routes are not supported'); } });
    const FetchEvent = eventClass('FetchEvent', ExtendableEvent, [['request', 'any', undefined], ['preloadResponse', 'any', undefined], ['clientId', 'str', ''], ['resultingClientId', 'str', ''], ['replacesClientId', 'str', ''], ['handled', 'any', undefined]], {
      respondWith(r) {
        if (arguments.length < 1) few(1, arguments.length);
        const s = S(this);
        if (!s.dispatching || s.answered) fail('InvalidStateError', 'The event was already answered');
        s.answered = Promise.resolve(r);
        s.stop = s.stopNow = true;
        if (s.waits) hold(s.waits, s.answered.then(() => {}, () => {}));
      },
    }, { required: ['request'] });
    const ExtendableMessageEvent = eventClass('ExtendableMessageEvent', ExtendableEvent, [['data', 'any', null], ['origin', 'str', ''], ['lastEventId', 'str', ''], ['source', 'any', null], ['ports', 'targets', Object.freeze([])]]);
    const s = S(win);
    /** Dispatches an event that can wait; `end(good)` when nothing waits any more. */
    const run = (e, end) => {
      const st = S(e), x = (st.waits = { left: 1, good: true, over: false, check() { if (this.left === 0 && !this.over && !st.dispatching) { this.over = true; events.delete(e); end(this.good); } } });
      events.add(e);
      let threw = false;
      const before = s.onThrow;
      s.onThrow = () => { threw = true; };
      try { dispatch(s, win, e); } finally { s.onThrow = before; }
      if (threw && st.type === 'install') x.good = x.good && true;
      x.left--;
      x.check();
    };
    const client = (c) => {
      const window_ = !S(c.w).worker, o = oCreate((window_ ? WindowClient : Client).prototype), d = S(S(c.w).api.document), tab = window_ ? tabHolder(c.w) : null;
      return brand(o, { client: c, url: c.url, id: c.id, type: window_ ? 'window' : S(c.w).worker === 'shared' ? 'sharedworker' : 'worker', frameType: !window_ ? 'none' : S(c.w).frame ? 'nested' : tab?.opener ? 'auxiliary' : 'top-level', visibilityState: 'visible', focused: hasTheFocus(d), around: window_ ? S(c.w).around ?? [] : [] });
    };
    class Client {
      constructor() { illegal(); }
      get url() { return S(this).url; } get frameType() { return S(this).frameType; } get id() { return S(this).id; } get type() { return S(this).type; }
      postMessage(message, options = undefined) { if (arguments.length < 1) few(1, arguments.length); const c = S(this).client, m = cloneMessage(message, options); if (isAlive(c)) S(c.w).api.fromService(m, me, originText(S(document))); }
    }
    idl(Client);
    class WindowClient extends Client {
      get visibilityState() { return S(this).visibilityState; } get focused() { return S(this).focused; }
      get ancestorOrigins() { const x = S(this); return (x.shown ??= Object.freeze([...x.around])); }
      async focus() { const c = S(this).client; if (!noticeJustPressed()) fail('InvalidAccessError', 'Only after a click of the user'); X.noticePressed = undefined; if (!isAlive(c)) throw new TypeError('The client is gone'); S(c.w).api.focus(); hFull('front', tabOf(c.w).tab); await turn(); return client(c); }
      async navigate(url) {
        if (arguments.length < 1) few(1, arguments.length);
        const c = S(this).client, u = hUrlParse(usv(url), baseUrl(S(document)));
        if (u === null || u[HREF].split(/[?#]/)[0] === 'about:blank') throw new TypeError('The client cannot go there');
        if (!isAlive(c) || c.sw !== me) throw new TypeError('The client is not controlled by this worker');
        const h = tabHolder(c.w);
        if (!h || c.w === X.windows[0]) throw new TypeError('The client cannot go there');
        goFrame(h, u[HREF], false, { by: S(S(c.w).api.document), replace: false });
        const holder = h, old = c.w;
        return new Promise((go, no) => {
          let n = 0;
          const look = () => {
            const w = holder.frame;
            if (w && w !== old && !S(w).initial && loadedWhole(holder)) { const d = S(S(w).api.document); if (d.failed) no(new TypeError('The page could not be loaded')); else go(sameOrigin(d, S(document)) ? client(clientOf(w)) : null); return; }
            if (w === old && S(S(w).api.document).url === u[HREF] && u[HASH] !== '') { go(client(clientOf(w))); return; }
            if (++n > 500) { no(new TypeError('The page could not be loaded')); return; }
            addTimer(look, 10, false, []);
          };
          look();
        });
      }
    }
    idl(WindowClient);
    class Clients {
      constructor() { illegal(); }
      async get(id) { S(this); if (arguments.length < 1) few(1, arguments.length); const n = str(id); await turn(); const c = V_.clients(ownOrigin()).find((x) => x.id === n && S(x.w).worker !== 'service'); return c ? client(c) : undefined; }
      async matchAll(options = undefined) {
        S(this);
        const d = dict(options), all = !!d.includeUncontrolled, type = d.type === undefined ? 'window' : oneOf(d.type, ['window', 'worker', 'sharedworker', 'all'], 'type');
        await turn();
        const l = V_.clients(ownOrigin()).filter((c) => S(c.w).worker !== 'service' && (all || c.sw === me) && !S(c.w).initial).map(client).filter((c) => type === 'all' || S(c).type === type);
        return Object.freeze(l.sort((a, b) => S(b).focused - S(a).focused));
      }
      async openWindow(url) { if (arguments.length < 1) few(1, arguments.length); const u = hUrlParse(usv(url), baseUrl(S(document))); if (u === null) throw new TypeError('Not a valid address'); if (!noticeJustPressed()) fail('InvalidAccessError', 'Only after a click of the user'); X.noticePressed = undefined; hNavigate(u[HREF], 'GET', null, '', false, true, true, null, '', 0, false); await turn(); return null; }
      async claim() { S(this); if (me.reg.active !== me) fail('InvalidStateError', 'Only the active worker can do it'); V_.claim(me); await turn(); }
    }
    idl(Clients);
    const clients = brand(oCreate(Clients.prototype), {});
    for (const [k, f] of Object.entries({ clients: () => clients, registration: () => regObject(me.reg), serviceWorker: () => swObject(me) })) oDefine(win, k, { get: f, set: undefined, enumerable: true, configurable: true });
    oDefine(win, 'skipWaiting', { value: async function skipWaiting() { me.skip = true; await turn(); V_.tryActivate(me.reg); }, writable: true, enumerable: true, configurable: true });
    /** The answer of `respondWith` as a record for `doFetch`. */
    const toRecord = (r) => {
      if (!branded(r) || !(r instanceof Response)) return { error: 'the service worker gave no Response' };
      const x = S(r);
      if (x.type === 'error') return { error: 'the service worker gave an error' };
      if (bodyUsed(x) || (x.bodyStream ?? x.body?.stream) && S(x.bodyStream ?? x.body.stream).reader) return { error: 'the body was already read' };
      const a = { type: x.type, url: x.url, redirected: x.redirected, status: x.status, text: x.statusText, headers: S(x.headers).list.map((h) => h.slice()), bytes: null, feed: undefined, hidden: x.hidden }, stream = x.bodyStream ?? x.body?.stream;
      if (x.body !== null) x.used = true;
      if (!stream) { a.bytes = x.body === null ? null : x.body.bytes; return a; }
      const reader = stream.getReader(), feed = newFeed(() => { reader.cancel().catch(() => {}); });
      const next = () => reader.read().then(({ value, done }) => { if (done) { feed.finish(null); return; } if (Object.prototype.toString.call(value) !== '[object Uint8Array]') { feed.finish('a piece of the body is not bytes'); return; } feed.add(value.slice()); next(); }, () => feed.finish('the body broke off'));
      next();
      a.feed = feed;
      return a;
    };
    /** An answer that may still be on its way. */
    const answerObjectLive = (a) => brand(oCreate(Response.prototype), { type: a.type, url: a.url, redirected: a.redirected, status: a.status, statusText: a.text, headers: newHeaders('immutable', a.headers), body: a.feed ? { stream: feedStream(a.feed) } : a.bytes === null ? null : { bytes: a.bytes }, used: false, hidden: a.hidden });
    Object.assign(s.api, {
      serviceEvent(type, init, end) {
        if (type === 'message') {
          const { data, ports, failed } = receiveMessage(init.m), source = init.from.sw ? swObject(init.from.sw) : isAlive(init.from.client) ? client(init.from.client) : null, e = makeEvent(ExtendableMessageEvent, failed ? 'messageerror' : 'message', { origin: init.origin, source });
          S(e).data = data; S(e).ports = Object.freeze(ports);
          run(e, end);
          return;
        }
        if (init.notice) { run(s.api.noticeEvent(type, init), end); return; }
        if (type !== 'fetch') { run(makeEvent(type === 'install' ? InstallEvent : ExtendableEvent, type, {}), end); return; }
        const request = requestObject(init.request), handled = Promise.withResolvers(), e = makeEvent(FetchEvent, 'fetch', { cancelable: true, request, preloadResponse: init.preload ? new Promise((go, no) => { init.preload((a) => { if (a.error !== undefined) no(networkError(a.error)); else go(answerObjectLive(a)); }); }) : Promise.resolve(undefined), clientId: init.clientId, resultingClientId: init.resultingClientId, handled: handled.promise });
        handled.promise.catch(() => {});
        run(e, end);
        const x = S(e);
        if (!x.answered) { if (x.canceled) { handled.reject(networkError('canceled')); init.end({ error: 'the service worker canceled it' }); } else { handled.resolve(undefined); init.end(null); } return; }
        x.answered.then((r) => { const a = toRecord(r); if (a.error !== undefined) handled.reject(networkError(a.error)); else handled.resolve(undefined); init.end(a); }, () => { handled.reject(networkError('the service worker failed')); init.end({ error: 'the service worker failed' }); });
      },
    });
  }
}
