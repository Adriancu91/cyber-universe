// Web workers (HTML 10): every worker is a realm of its own in the same engine, like a frame, but with a small global
// object and without a page. Its tasks take turns with those of the page.

const SCRIPT_TYPES = new Set(['application/ecmascript', 'application/javascript', 'application/x-ecmascript', 'application/x-javascript', 'text/ecmascript', 'text/javascript', 'text/javascript1.0', 'text/javascript1.1', 'text/javascript1.2', 'text/javascript1.3', 'text/javascript1.4', 'text/javascript1.5', 'text/jscript', 'text/livescript', 'text/x-ecmascript', 'text/x-javascript']);

/** The first arguments of `new Worker` / `new SharedWorker`. */
function workerOptions(url, options, shared = false) {
  if (X.trusting) url = compliant('TrustedScriptURL', url, `${shared ? 'SharedWorker' : 'Worker'} constructor`);
  const d = shared && options !== undefined && options !== null && typeof options !== 'object' && typeof options !== 'function' ? { name: options } : dict(options);
  const name = d.name === undefined ? '' : str(d.name), type = d.type === undefined ? 'classic' : oneOf(d.type, ['classic', 'module'], 'type'), credentials = d.credentials === undefined ? 'same-origin' : oneOf(d.credentials, ['omit', 'same-origin', 'include'], 'credentials');
  const u = hUrlParse(usv(url), baseUrl(S(document)), S(document).charset);
  if (u === null) fail('SyntaxError', `'${str(url)}' is not a valid address`);
  return { name, type, credentials: type === 'classic' ? 'same-origin' : credentials, asked: credentials, lasting: shared && !!d.extendedLifetime, url: X.policed && u[PROTOCOL] === 'http:' && upgrades(S(document)) ? toHttps(u) : u[HREF] };
}
/** May a worker of this window come from this address? */
const workerAllowed = (url) => url.startsWith('data:') || ((url.startsWith('blob:null/') ? blobAt(url)?.site : undefined) ?? originOf({ url })) === originOf(S(document)) || (url.startsWith('file:') && S(document).url.startsWith('file:'));

/** Asks bridge.rs for the script of a worker. `job` = { url, type, name, kind, ready(window), failed() }. */
function startWorker(job) {
  // (The empty one of a worklet is ours, not the page's: no policy speaks of it.)
  if (!job.ours && !workerAllowed(job.url)) { addTimer(() => job.failed(), 0, false, []); return; }
  if (!job.ours && X.policed && !/^https?:/.test(job.url) && policyStops(S(document), { dest: job.kind === 'shared' ? 'sharedworker' : 'worker' }, hUrlParse(job.url, null) ?? [], job.url)) { addTimer(() => job.failed(), 0, false, []); return; }
  if (job.url.startsWith('blob:')) job.blob = blobHere(job.url) !== undefined;
  job.owner = win;
  if (ALL && /^https?:/.test(job.url)) {
    const go = holdLoad(S(document));
    bringFile({ url: job.url, mode: 'same-origin', dest: job.kind === 'shared' ? 'sharedworker' : 'worker', credentials: job.credentials, doc: S(document), origin: originText(S(document)) }, (x) => {
      job.service_ = x.service;
      job.next = x.times?.r.next;
      job.file = x.error === undefined && x.status >= 200 && x.status <= 299 ? [x.url, typeOf(x.headers)?.essence ?? 'unknown/unknown', utf8Text(x.bytes)] : [job.url, '', null];
      job.policy = x.error === undefined ? headerPolicy(headerOf(x.headers, 'referrer-policy')) : '';
      if (x.error === undefined) { job.csp = policiesFrom(x.headers, x.url); job.endpoints = endpointsIn(x.headers, x.url); job.coep = win.isSecureContext ? embedderPolicy(x.headers, x.url) : undefined; }
      // (A worker of this page alone has to be as careful as the page.)
      if (job.file[2] !== null && job.kind === 'dedicated' && !embedsWell(S(document), job.coep, x.times?.url ?? x.url, 'worker initialization')) job.file = [job.url, '', null];
      (X.workers ??= []).push(job);
      hWorker();
      go();
    });
    return;
  }
  (X.workers ??= []).push(job);
  hWorker();
}
if (!frame) {
  /** The address of the next worker's script, or null. */
  hOn('nextWorker', () => {
    for (;;) {
      const j = X.workers?.shift();
      if (!j) return null;
      if (j.stopped || S(j.owner).dead) continue;
      X.workerJob = j;
      return j.url;
    }
  });
  /** What is already here of the script: 0 = its final address, 1 = its type, 2 = its text (null = it could not be brought); undefined = nothing. */
  hOn('workerFile', (i) => X.workerJob.file?.[i]);
  /** The script arrived: makes the global object; null = there will be no worker. */
  hOn('workerOpen', (ok, contentType, url) => {
    const j = X.workerJob, good = ok && (!/^https?:/.test(j.url) || SCRIPT_TYPES.has(contentType));
    const w = good ? S(j.owner).api.openWorker(j, url) : null;
    if (w === null) { S(j.owner).api.task(() => j.failed()); return null; }
    X.workerStarting = w;
    X.running = w;
    X.depth++;
    return w;
  });
  /** Is it a module? Then it waits for all that it imports (`workerGoes`). */
  hOn('workerModule', () => {
    if (X.workerJob.type !== 'module') return false;
    if (X.depth > 0) X.depth--;
    X.running = win;
    (X.modulesOfWorkers ??= new Map()).set(X.workerStarting, X.workerJob);
    X.workerStarting = null;
    return true;
  });
  /** Everything is here, or something could not be brought or read: then there is no worker. */
  hOn('workerGoes', (w, ok) => {
    const j = X.modulesOfWorkers.get(w);
    X.modulesOfWorkers.delete(w);
    if (j === undefined || S(w).dead) return false;
    if (!ok || j.stopped || S(j.owner).dead) { killWindow(w); if (!j.stopped && !S(j.owner).dead) S(j.owner).api.task(() => j.failed()); return false; }
    X.workerJob = j;
    X.workerStarting = w;
    X.running = w;
    X.depth++;
    return true;
  });
  /** The script is not valid: the page gets a plain `error` event and the worker never runs. */
  hOn('workerBroken', () => { if (X.depth > 0) X.depth--; X.running = win; const w = X.workerStarting, j = X.workerJob; X.workerStarting = null; killWindow(w); S(j.owner).api.task(() => j.failed()); });
  hOn('workerStarted', () => { if (X.depth > 0) X.depth--; X.running = win; const w = X.workerStarting; X.workerStarting = null; if (w && !S(w).dead) X.workerJob.ready(w); });
}
S(win).api.task = (f) => addTimer(f, 0, false, []);
S(win).api.openWorker = (j, url) => {
  const address = url && !j.url.startsWith('blob:') ? url : j.url;
  let w;
  try {
    const doc = blankDocument();
    w = newRealm(gazda, X, { worker: j.kind, module: j.type === 'module', name: j.name, doc, parent: win, element: null, url: address, contentType: 'text/html', loading: false, origin: address.startsWith('data:') ? `null:${doc}` : address.startsWith('blob:null/') ? originOf(S(document)) : undefined, secure: win.isSecureContext, report: j.report });
  } catch (x) { if (x instanceof RangeError) return null; throw x; }
  const d = S(S(w).api.document);
  d.policy = j.policy;
  S(w).credentials = j.credentials;
  S(w).farSite = j.own || j.kind === 'service' ? '' : farSite();
  if (j.own) { S(w).part = ownSite(); S(w).given = true; }
  if (j.kind === 'dedicated' && S(win).ownBlobs) S(w).ownBlobs = true;
  // (Cookies given back to a frame go for its worker too, if it was made after; not for a shared one.)
  if (j.kind === 'dedicated' && S(document).hasAccess) d.hasAccess = true;
  if (/^https?:/.test(j.url)) d.endpoints = j.endpoints;
  else { const by = j.url.startsWith('blob:') ? blobAt(j.url)?.by ?? S(document) : S(document); d.endpoints = S(document).endpoints; j.csp = copyPolicies(by); j.coep = by.coep; }
  setPolicies(d, j.csp); d.coep = j.coep;
  if (X.services && j.kind !== 'service') { (X.workerWindows ??= new Set()).add(w); S(w).ending.add(() => X.workerWindows.delete(w)); S(w).api.controlledBy(j.service_, address.startsWith('blob:') ? win : null); if (j.next) S(w).client.id = j.next; }
  return w;
};

/** Messages that a worker cannot take yet wait until its script has run. */
function deliver(s, w, m) {
  if (S(w).dead) return;
  S(w).api.task(() => { if (!S(w).dead) S(w).api.message(m); });
}

class Worker extends EventTarget {
  constructor(scriptURL, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const o = workerOptions(scriptURL, options);
    super();
    const s = S(this), self = this;
    Object.assign(s, { worker: true, self, w: null, waiting: [], over: false });
    const job = {
      ...o, kind: 'dedicated', stopped: false,
      ready(w) { s.w = w; if (S(w).closing) s.closed = true; S(w).outside = s; for (const m of s.waiting.splice(0)) deliver(s, w, m); },
      failed() { if (!s.over) dispatch(s, self, makeEvent(Event, 'error', { cancelable: true })); },
      /** An error that nobody in the worker has handled. */
      report(message, filename, lineno, colno) {
        addTimer(() => {
          if (s.over && !s.closed) return;
          const e = makeEvent(ErrorEvent, 'error', { cancelable: true, message, filename, lineno, colno, error: null });
          if (dispatch(s, self, e)) { const g = makeEvent(ErrorEvent, 'error', { cancelable: true, message, filename, lineno, colno, error: null }); if (dispatch(S(win), win, g)) { hLog(message); frame?.report?.(message, filename, lineno, colno); } }
        }, 0, false, []);
      },
    };
    s.job = job;
    s.receive = (m) => { const { data, ports, failed } = receiveMessage(m); if (!s.over || s.closed) dispatch(s, self, messageEvent(failed ? 'messageerror' : 'message', { data, ports })); };
    s.ending = () => stopWorker(s);
    S(win).ending.add(s.ending);
    (S(win).workers ??= new Set()).add(s);
    startWorker(job);
  }
  postMessage(message, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), m = cloneMessage(message, options);
    if (s.over) return;
    if (s.w) deliver(s, s.w, m); else s.waiting.push(m);
  }
  terminate() { stopWorker(S(this)); }
}
function stopWorker(s) {
  if (s.over) return;
  s.over = true; s.job.stopped = true;
  S(win).ending.delete(s.ending);
  S(win).workers?.delete(s);
  const { w } = s;
  s.w = null;
  if (w) killWindow(w);
}
handlerAccessors(Worker.prototype, ['message', 'messageerror', 'error']);
idl(Worker);

const ownSite = () => siteText(originOf(S(document)));
class SharedWorker extends EventTarget {
  constructor(scriptURL, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const o = workerOptions(scriptURL, options, true);
    super();
    const s = S(this), self = this, inside = newPort(), port = newPort();
    S(inside).other = S(port); S(port).other = S(inside);
    Object.assign(s, { port, self });
    const failed = () => dispatch(s, self, makeEvent(Event, 'error', { cancelable: true }));
    if (!workerAllowed(o.url) || (S(win).asOwn && o.url.startsWith('blob:') && X.blobParts?.get(o.url.split('#')[0]) !== ownSite())) { addTimer(failed, 0, false, []); return; }
    const own = S(win).asOwn, key = `${own ? ownSite() : partitionOf(S(document))} ${own ? originOf(S(document)) : storeKey()} ${o.url} ${o.name}`, all = (X.shared ??= new Map());
    let x = all.get(key);
    if (x && (x.type !== o.type || x.asked !== o.asked || x.lasting !== o.lasting)) { addTimer(failed, 0, false, []); return; }
    if (!x) {
      all.set(key, (x = { ...o, w: null, owners: new Set(), waiting: [] }));
      const job = { ...o, kind: 'shared', own, stopped: false, report: (message) => hLog(message), failed() { all.delete(key); for (const c of x.waiting.splice(0)) c.failed(); }, ready(w) { x.w = w; S(w).gone = () => all.delete(key); for (const c of x.waiting.splice(0)) c.connect(w); } };
      x.job = job;
      startWorker(job);
    }
    const connect = (w) => S(w).api.task(() => { if (!S(w).dead) S(w).api.connect(inside); });
    if (x.w) connect(x.w); else x.waiting.push({ connect, failed });
    x.owners.add(win);
    S(win).ending.add(() => { x.owners.delete(win); if (x.owners.size === 0) { all.delete(key); x.job.stopped = true; if (x.w) killWindow(x.w); } });
  }
  get port() { return S(this).port; }
}
handlerAccessors(SharedWorker.prototype, ['error']);
idl(SharedWorker);

// ---- inside a worker

if (frame?.worker) {
  const dedicated = frame.worker === 'dedicated', service = frame.worker === 'service', s = S(win);
  class WorkerGlobalScope extends EventTarget { constructor() { illegal(); } }
  idl(WorkerGlobalScope);
  const Scope = dedicated ? class DedicatedWorkerGlobalScope extends WorkerGlobalScope { constructor() { illegal(); } } : service ? class ServiceWorkerGlobalScope extends WorkerGlobalScope { constructor() { illegal(); } } : class SharedWorkerGlobalScope extends WorkerGlobalScope { constructor() { illegal(); } };
  idl(Scope, { constants: undefined });

  class WorkerLocation {
    constructor() { illegal(); }
    get href() { S(this); return S(document).url; }
    toString() { return this.href; }
  }
  for (const k of ['origin', 'protocol', 'host', 'hostname', 'port', 'pathname', 'search', 'hash']) oDefine(WorkerLocation.prototype, k, { ...oGetDesc({ get [k]() { const u = S(this).parts; return u[k === 'origin' ? ORIGIN : URL_PARTS[k]]; } }, k), enumerable: true });
  idl(WorkerLocation);
  class WorkerNavigator { constructor() { illegal(); } }
  for (const k of ['appCodeName', 'appName', 'appVersion', 'platform', 'product', 'userAgent', 'language', 'languages', 'onLine', 'hardwareConcurrency', 'permissions', 'locks', 'storage', 'serviceWorker', 'setAppBadge', 'clearAppBadge', 'globalPrivacyControl']) { const x = oGetDesc(Navigator.prototype, k); if (x) oDefine(WorkerNavigator.prototype, k, x); }
  idl(WorkerNavigator);

  // Only what the standards expose in workers stays on the global object.
  const keep = new Set([...nativeNames, ...(`AbortController AbortSignal Blob BroadcastChannel ByteLengthQueuingStrategy CloseEvent CompressionStream CountQueuingStrategy Crypto CryptoKey CustomEvent DOMException DOMMatrix DOMMatrixReadOnly DOMPoint DOMPointReadOnly DOMQuad
    DOMRect DOMRectReadOnly CanvasGradient CanvasPattern ImageBitmap ImageBitmapRenderingContext ImageData OffscreenCanvas OffscreenCanvasRenderingContext2D Path2D TextMetrics createImageBitmap DOMStringList DecompressionStream ErrorEvent Event EventSource EventTarget File FileList FileReader FormData Headers IDBCursor IDBCursorWithValue IDBDatabase IDBFactory IDBIndex IDBKeyRange IDBObjectStore IDBOpenDBRequest IDBRecord IDBRequest
    IDBTransaction IDBVersionChangeEvent Lock LockManager MessageChannel MessageEvent MessagePort Origin Performance PerformanceEntry PerformanceMark PerformanceMeasure PerformanceObserver PerformanceObserverEntryList PerformanceResourceTiming PerformanceServerTiming PerformanceResourceTiming Permissions PermissionStatus ProgressEvent PromiseRejectionEvent
    Cache CacheStorage caches ServiceWorker ServiceWorkerRegistration ServiceWorkerContainer NavigationPreloadManager QuotaExceededError SecurityPolicyViolationEvent ReportingObserver ReadableByteStreamController ReadableStream ReadableStreamBYOBReader ReadableStreamBYOBRequest ReadableStreamDefaultController ReadableStreamDefaultReader Request Response Scheduler SubtleCrypto TrustedHTML TrustedScript TrustedScriptURL TrustedTypePolicy TrustedTypePolicyFactory trustedTypes TextDecoder TextDecoderStream TextEncoder TextEncoderStream
    TransformStream TransformStreamDefaultController URL URLPattern URLSearchParams WebSocket WorkerGlobalScope WorkerLocation WorkerNavigator WritableStream WritableStreamDefaultController WritableStreamDefaultWriter XMLHttpRequest XMLHttpRequestEventTarget XMLHttpRequestUpload Worker
    atob btoa clearInterval clearTimeout console crossOriginIsolated crossOriginEmbedderPolicy StorageManager Notification TaskController TaskSignal TaskPriorityChangeEvent crypto fetch indexedDB isSecureContext origin performance queueMicrotask reportError scheduler self setInterval setTimeout structuredClone Intl`).split(/\s+/), Scope.name]);
  if (service) { for (const k of ['ExtendableEvent', 'InstallEvent', 'FetchEvent', 'ExtendableMessageEvent', 'Client', 'WindowClient', 'Clients', 'clients', 'registration', 'serviceWorker', 'skipWaiting', 'cookieStore', 'CookieStore', 'CookieChangeEvent', 'NotificationEvent']) keep.add(k); for (const k of ['XMLHttpRequest', 'XMLHttpRequestEventTarget', 'XMLHttpRequestUpload', 'Worker']) keep.delete(k); s.whole = true; }
  if (dedicated) for (const k of ['requestAnimationFrame', 'cancelAnimationFrame']) keep.add(k);
  for (const k of oNames(win)) if (!keep.has(k)) delete win[k];
  oSetProto(win, Scope.prototype);
  if (!service) delete XMLHttpRequest.prototype.responseXML; else { delete win.URL.createObjectURL; delete win.URL.revokeObjectURL; }

  const url = hUrlParse(frame.url, null), location = brand(oCreate(WorkerLocation.prototype), { parts: url ?? Array(11).fill('') }), navigator = brand(oCreate(WorkerNavigator.prototype), { languages: Object.freeze(['ro-RO', 'ro', 'en']) });
  const { name } = frame;
  const fixed = { self: () => win, location: () => location, navigator: () => navigator, isSecureContext: () => frame.secure };
  for (const k in fixed) oDefine(win, k, { get: fixed[k], set: undefined, enumerable: true, configurable: true });
  oDefine(win, 'name', { get: () => name, set(v) { oDefine(win, 'name', { value: v, writable: true, enumerable: true, configurable: true }); }, enumerable: true, configurable: true });
  s.close = () => {
    if (s.closing) return;
    s.closing = true;
    for (const t of [...timers.values()]) if (t.win === win) timers.delete(t.id);
    if (s.outside) s.outside.closed = true;
    S(frame.parent).api.task(() => { if (s.outside) { s.outside.over = true; s.outside.w = null; } if (!s.dead) killWindow(win); });
  };
  s.ending.add(() => s.gone?.());
  const mine = service ? X.workerJob.service : null;
  const functions = {
    close() { if (!service) s.close(); },
    importScripts(...urls) {
      if (X.trusting) urls = urls.map((u) => compliant('TrustedScriptURL', u, 'WorkerGlobalScope importScripts'));
      const list = urls.map((u) => { const p = hUrlParse(usv(u), baseUrl(S(document))); if (p === null) fail('SyntaxError', `'${str(u)}' is not a valid address`); return p[HREF]; });
      if (frame.module) throw new TypeError('A module worker uses import');
      for (const u of list) {
        if (mine?.scripts.has(u) && u !== mine.url) { newRealm.script(mine.scripts.get(u), win, u); continue; }
        if (mine && mine.state !== 'parsed' && mine.state !== 'installing') fail('NetworkError', `'${u}' was not imported before the worker was installed`);
        if (ALL && /^https?:/.test(u)) {
          const f = scriptNow(u, mine?.reg.via === 'none' ? 'no-cache' : 'default');
          if (f === null) fail('NetworkError', `'${u}' could not be loaded`);
          if (originOfUrl(f.url) !== originText(S(document))) X.muted.add(f.url);
          mine?.scripts.set(u, f.text);
          newRealm.script(f.text, win, f.url);
          continue;
        }
        if (X.policed && policyStops(S(document), { dest: 'script' }, hUrlParse(u, null) ?? [], u)) fail('NetworkError', `'${u}' is not allowed by the policy (CSP)`);
        const r = hLoadScript(u);
        if (r === null || !(!/^https?:/.test(u) || SCRIPT_TYPES.has(r[0]))) fail('NetworkError', `'${u}' could not be loaded`);
        newRealm.script(r[1], win, u);
      }
    },
  };
  if (dedicated) functions.postMessage = function postMessage(message, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const m = cloneMessage(message, options), o = s.outside, send = () => S(frame.parent).api.task(() => s.outside?.receive(m));
    if (o) send(); else s.early.push(send);
  };
  s.early = [];
  for (const k in functions) oDefine(win, k, { value: functions[k], writable: true, enumerable: true, configurable: true });
  let { outside } = s;
  // What the script sends while it runs for the first time leaves when the worker is known outside.
  oDefine(s, 'outside', { get: () => outside, set(v) { outside = v; for (const f of s.early.splice(0)) f(); } });
  Object.assign(s.api, {
    message(m) { const { data, ports, failed } = receiveMessage(m); dispatch(s, win, messageEvent(failed ? 'messageerror' : 'message', { data, ports })); },
    connect(p) { const port = movePort(p); const e = messageEvent('connect', { data: '', ports: [port] }); S(e).source = port; dispatch(s, win, e); },
  });
  handlerAccessors(win, ['error', 'languagechange', 'offline', 'online', 'rejectionhandled', 'securitypolicyviolation', 'unhandledrejection', ...(dedicated ? ['message', 'messageerror'] : service ? ['install', 'activate', 'fetch', 'message', 'messageerror'] : ['connect'])]);
}
