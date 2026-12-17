// Small things that sites look for: cookies without `document.cookie` (Cookie Store API), tasks by priority (Prioritized Task
// Scheduling), what closes at Escape (Close Watcher), storage, the turned screen, notices, what is playing.

const secureOnly = !!win.isSecureContext;

// ---- Cookie Store API

CONVERT.cookieItems = (v) => Object.freeze(Array.from(v, (x) => { const d = dict(x), o = {}; if (d.name !== undefined) o.name = usv(d.name); if (d.value !== undefined) o.value = usv(d.value); return o; }));
const CookieChangeEvent = secureOnly ? eventClass('CookieChangeEvent', Event, [['changed', 'cookieItems', null], ['deleted', 'cookieItems', null]]) : null;
if (secureOnly) {
  const NO_COOKIES = Object.freeze([]);
  for (const k of ['changed', 'deleted']) oDefine(CookieChangeEvent.prototype, k, { ...oGetDesc({ get [k]() { return (S(this)[k] ??= NO_COOKIES); } }, k), enumerable: true, configurable: true });
}
const cookieState = { listeners: null, seen: null, planned: false };
/** The cookies that this page may see, in their order: [{ name, value }]. */
const bornAt = () => S(document).cookieUrl ?? S(document).url;
const cookiesNow = () => { const t = hCookies(bornAt(), cookieSideOf(S(document))); return t === '' ? [] : t.split('; ').map((x) => { const i = x.indexOf('='); return i < 0 ? { name: '', value: x } : { name: x.slice(0, i), value: x.slice(i + 1) }; }); };
/** Cookies may have changed: who listens hears what is new, in a task of its own. */
function cookiesMoved() {
  if (cookieState.seen === null || cookieState.planned) return;
  cookieState.planned = true;
  addTimer(() => {
    cookieState.planned = false;
    const key = (c) => `${c.name}=${c.value}`, old = cookieState.seen, now = cookiesNow(), had = new Set(old.map(key)), have = new Set(now.map(key)), names = new Set(now.map((c) => c.name));
    cookieState.seen = now;
    const changed = now.filter((c) => !had.has(key(c))), deleted = old.filter((c) => !have.has(key(c)) && !names.has(c.name)).map(({ name }) => ({ name }));
    if (changed.length || deleted.length) dispatch(cookieState, cookieStore_, makeEvent(CookieChangeEvent, 'change', { changed, deleted }));
  }, 0, false, []);
}
class CookieStore extends EventTarget {
  constructor() { illegal(); }
  addEventListener(...a) { S(this); cookieState.seen ??= cookiesNow(); return super.addEventListener(...a); }
  async get(options = undefined) { const f = cookieFilter(this, options, arguments.length, true); await cookieTurn(); const c = cookiesNow().find(f); return c === undefined ? null : { name: c.name, value: c.value }; }
  async getAll(options = undefined) { const f = cookieFilter(this, options, arguments.length, false); await cookieTurn(); return cookiesNow().filter(f); }
  async set(options, value = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    S(this);
    let d;
    if (arguments.length >= 2) d = { name: usv(options), value: usv(value) };
    else { d = { ...readCookieOptions(dict(options)) }; for (const k of ['name', 'value']) if (d[k] === undefined) throw new TypeError(`'${k}' is missing`); }
    writeCookie(d);
    await cookieTurn();
  }
  async delete(options) {
    if (arguments.length < 1) few(1, arguments.length);
    S(this);
    const d = typeof options === 'object' && options !== null ? { ...readCookieOptions(options) } : { name: usv(options) };
    if (d.name === undefined) throw new TypeError("'name' is missing");
    writeCookie({ name: d.name, value: d.name.trim() === '' ? 'x' : '', domain: d.domain, path: d.path, partitioned: d.partitioned, expires: 0 });
    await cookieTurn();
  }
}
const cookieTurn = () => new Promise((ok) => addTimer(ok, 0, false, []));
function cookiePlace() {
  if (S(win).dead) fail('InvalidStateError', 'The page is gone');
  if (originOf(S(document)).startsWith('null:')) fail('SecurityError', 'This page has no cookies');
}
const cookieTrim = (t) => t.replace(/^[\t ]+|[\t ]+$/g, '');
function readCookieOptions(v) {
  const o = {}, d = dict(v);
  for (const k of ['domain', 'expires', 'maxAge', 'name', 'partitioned', 'path', 'sameSite', 'value']) {
    const x = d[k];
    if (x === undefined) continue;
    if (x === null && (k === 'domain' || k === 'expires' || k === 'maxAge')) continue;
    o[k] = k === 'partitioned' ? !!x : k === 'expires' ? CONVERT.double(x) : k === 'maxAge' ? Math.trunc(CONVERT.double(x)) : k === 'sameSite' ? oneOf(x, ['strict', 'lax', 'none'], k) : usv(x);
  }
  return o;
}
function cookieFilter(me, options, count, one) {
  S(me);
  cookiePlace();
  if (count === 0) { if (one) throw new TypeError('Which cookie?'); return () => true; }
  let name, url;
  if (typeof options === 'object' && options !== null) {
    if (options.name !== undefined) name = usv(options.name);
    if (options.url !== undefined) url = usv(options.url);
    if (one && name === undefined && url === undefined) throw new TypeError('Which cookie?');
  } else if (options !== undefined) name = usv(options); else if (one) throw new TypeError('Which cookie?');
  if (url !== undefined) { const u = docResolve(url, S(document)); if (u === null || u.split('#')[0] !== bornAt().split('#')[0]) throw new TypeError('A page sees only the cookies of its own address'); }
  if (name !== undefined) name = cookieTrim(name);
  return name === undefined ? () => true : (c) => c.name === name;
}
/** "Set a cookie". */
function writeCookie(d) {
  cookiePlace();
  const name = cookieTrim(d.name), value = cookieTrim(d.value), bad = (m) => { throw new TypeError(m); }, length = (t) => utf8(t).length, host = hUrlParse(S(document).url, null)[HOSTNAME];
  if (/[;\x00-\x08\x0a-\x1f\x7f]/.test(d.name + d.value)) bad('The cookie has characters that cannot be there');
  if (name.includes('=')) bad("A name has no '='");
  if (name === '') { if (value.includes('=')) bad("Without a name, the value has no '='"); if (value === '') bad('The cookie is empty'); if (/^__(?:host|secure|http|hosthttp)-/i.test(value)) bad('This value looks like a protected name'); }
  if (/^__(?:http|host-http)-/i.test(name)) bad('Only the server sets this cookie');
  if (length(name) + length(value) > 4096) bad('The cookie is too long');
  if (d.maxAge !== undefined && d.expires !== undefined) bad('expires and maxAge together');
  let text = `${name}=${value}`;
  if (d.domain !== undefined) {
    if (d.domain.startsWith('.')) bad("The domain begins with '.'");
    if (/^__host-/i.test(name)) bad('A __Host- cookie has no domain');
    const h = hUrlParse(`https://${d.domain}/`, null)?.[HOSTNAME];
    if (!h || (host !== h && !host.endsWith(`.${h}`))) bad('The domain is of another site');
    if (length(h) > 1024) bad('The domain is too long');
    text += `; Domain=${h}`;
  }
  // (An empty path: the folder of the page.)
  const path = d.path === '' ? hUrlParse(bornAt(), null)[PATHNAME].replace(/\/[^/]*$/, '') || '/' : d.path ?? '/';
  if (!path.startsWith('/')) bad("The path begins with '/'");
  if (length(path) > 1024) bad('The path is too long');
  if (/[;\x00-\x1f\x7f]/.test(path)) bad('The path has characters that cannot be there');
  if (/^__host-/i.test(name) && path !== '/') bad('A __Host- cookie has the path /');
  text += `; Path=${path}`;
  if (d.maxAge !== undefined) text += `; Max-Age=${d.maxAge}`;
  else if (d.expires !== undefined) text += `; Expires=${new Date(Math.min(d.expires, 8.64e15)).toUTCString()}`;
  text += `; SameSite=${d.sameSite ?? 'strict'}; Secure${d.partitioned ? '; Partitioned' : ''}`;
  setCookie(text);
}
let cookieStore_ = null;
if (secureOnly) {
  handlerAccessors(CookieStore.prototype, ['change']);
  { const d = oGetDesc(CookieStore.prototype, 'onchange'), was = d.set; d.set = { set onchange(v) { cookieState.seen ??= cookiesNow(); rApply(was, this, [v]); } }.__lookupSetter__('onchange'); oDefine(CookieStore.prototype, 'onchange', d); }
  delete CookieStore.prototype.addEventListener;
  idl(CookieStore);
  cookieStore_ = brand(oCreate(CookieStore.prototype), cookieState);
  oDefine(win, 'cookieStore', { ...oGetDesc({ get cookieStore() { cookieState.seen ??= cookiesNow(); return cookieStore_; } }, 'cookieStore'), enumerable: true, configurable: true });
}

// ---- scheduler: tasks by priority

const PRIORITIES = ['user-blocking', 'user-visible', 'background'];
CONVERT.taskPriority = (v) => oneOf(v, PRIORITIES, 'priority');
const TaskPriorityChangeEvent = eventClass('TaskPriorityChangeEvent', Event, [['previousPriority', 'taskPriority', 'user-visible']], {}, { required: ['previousPriority'] });
class TaskSignal extends AbortSignal {
  constructor() { if (!makingSignal) illegal(); super(); const s = S(this); s.priority = 'user-visible'; s.changing = false; s.follows = null; s.followers = []; }
  static any(signals, init = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const { priority: p = 'user-visible' } = dict(init), from = branded(p) && S(p).followers ? S(p) : null, out = newTaskSignal(from ? from.priority : oneOf(p, PRIORITIES, 'priority'));
    const all = AbortSignal.any(signals);
    if (S(all).aborted) { S(out).aborted = true; S(out).reason = S(all).reason; } else { S(out).dependent = true; S(out).sources = S(all).sources; for (const x of S(out).sources) S(x).dependents.push(out); S(out).keeps = all; }
    if (from) { const root = from.follows ?? from; S(out).follows = root; root.followers.push(out); }
    return out;
  }
  get priority() { return S(this).priority; }
}
handlerAccessors(TaskSignal.prototype, ['prioritychange']);
idl(TaskSignal);
function newTaskSignal(priority) { makingSignal = true; try { const x = new TaskSignal(); S(x).priority = priority; S(x).self = x; return x; } finally { makingSignal = false; } }
class TaskController extends AbortController {
  constructor(init = undefined) { const { priority: p = 'user-visible' } = dict(init), k = oneOf(p, PRIORITIES, 'priority'); super(); S(this).controls = newTaskSignal(k); }
  setPriority(priority) {
    if (arguments.length < 1) few(1, arguments.length);
    const p = oneOf(priority, PRIORITIES, 'priority'), s = S(S(this).controls);
    if (s.changing) fail('NotAllowedError', 'The priority is being changed');
    if (s.priority === p) return;
    s.changing = true;
    const all = [S(this).controls, ...s.followers], was = s.priority;
    for (const x of all) S(x).priority = p;
    try { for (const x of all) dispatch(S(x), x, makeEvent(TaskPriorityChangeEvent, 'prioritychange', { previousPriority: was })); } finally { s.changing = false; }
  }
}
idl(TaskController);
const tasks = { list: [], order: 0, planned: 0, now: null };
/** Puts a task in the row; `more` = it goes on with something begun (`yield`): ahead of the others of its priority. */
function queueTask(t) {
  t.order = ++tasks.order;
  tasks.list.push(t);
  planTask();
}
function planTask() { if (tasks.planned < tasks.list.length) { tasks.planned++; addTimer(nextTask, 0, false, []); } }
function nextTask() {
  tasks.planned--;
  if (tasks.list.length === 0) return;
  const rank = (t) => PRIORITIES.indexOf(t.signal?.priority ?? t.priority) * 2 + (t.more ? 0 : 1);
  let best = tasks.list[0];
  for (const t of tasks.list) { const d = rank(t) - rank(best); if (d < 0 || (d === 0 && t.order < best.order)) best = t; }
  tasks.list.splice(tasks.list.indexOf(best), 1);
  const was = tasks.now;
  tasks.now = best;
  // (What its promises start belongs to it too: they run before the next task.)
  best.run();
  addTimer(() => { if (tasks.now === best) tasks.now = was; }, 0, false, []);
  planTask();
}
{
  const proto = win.Scheduler.prototype;
  for (const [k, f] of Object.entries(Object.getOwnPropertyDescriptors({
    postTask(callback, options = undefined) {
      try {
        if (arguments.length < 1) few(1, arguments.length);
        S(this);
        if (typeof callback !== 'function') throw new TypeError('not a function');
        const d = dict(options), delay = d.delay === undefined ? 0 : Math.trunc(+d.delay), priority = d.priority === undefined ? undefined : oneOf(d.priority, PRIORITIES, 'priority'), { signal } = d;
        if (!(delay >= 0) || delay > Number.MAX_SAFE_INTEGER) throw new TypeError('The delay is out of range');
        if (signal !== undefined && !(branded(signal) && S(signal).algorithms)) throw new TypeError('not an AbortSignal');
        if (signal?.aborted) return Promise.reject(signal.reason);
        const p = Promise.withResolvers(), own = priority === undefined && signal !== undefined && S(signal).followers ? S(signal) : null;
        let over = false;
        const t = { signal: own, priority: priority ?? 'user-visible', abort: signal, more: false, run() { if (over) return; over = true; try { p.resolve(callback()); } catch (x) { p.reject(x); } } };
        if (signal !== undefined) addAbort(S(signal), () => { if (over) { p.reject(signal.reason); return; } over = true; tasks.list = tasks.list.filter((x) => x !== t); p.reject(signal.reason); });
        if (delay > 0) addTimer(() => { if (!over) queueTask(t); }, delay, false, []); else queueTask(t);
        return p.promise;
      } catch (x) { return Promise.reject(x); }
    },
    yield() {
      S(this);
      const from = tasks.now, signal = from?.abort;
      if (signal?.aborted) return Promise.reject(signal.reason);
      const p = Promise.withResolvers();
      let over = false;
      const t = { signal: from?.signal ?? null, priority: from?.priority ?? 'user-visible', abort: signal, more: true, run() { if (!over) { over = true; p.resolve(undefined); } } };
      if (signal) addAbort(S(signal), () => { if (over) return; over = true; tasks.list = tasks.list.filter((x) => x !== t); p.reject(signal.reason); });
      queueTask(t);
      return p.promise;
    },
  }))) oDefine(proto, k, { ...f, enumerable: true });
}

// ---- Close Watcher (HTML 6.13): what Escape closes, the last opened first

/** The watchers of a window, in groups: one press of the user lets one more group in, so that a page cannot hold somebody with a hundred of them. */
const closers = (w) => (S(w).closers ??= { groups: [], allowed: (X.presses ?? 0) > 0 ? 2 : 1, next: !((X.presses ?? 0) > 0), used: 0 });
class CloseWatcher extends EventTarget {
  constructor(options = undefined) {
    super();
    const s = S(this), { signal } = dict(options);
    if (S(win).dead) fail('InvalidStateError', 'The page is gone');
    if (signal !== undefined && !(branded(signal) && S(signal).algorithms)) throw new TypeError('not an AbortSignal');
    Object.assign(s, { self: this, active: !signal?.aborted, asking: false });
    if (!s.active) return;
    joinClosers(s);
    if (signal !== undefined) addAbort(S(signal), () => dropCloser(s));
  }
  requestClose() { const s = S(this); askCloser(s, false); }
  close() { closeCloser(S(this)); }
  destroy() { dropCloser(S(this)); }
}
handlerAccessors(CloseWatcher.prototype, ['cancel', 'close']);
idl(CloseWatcher);
function dropCloser(s) { s.active = false; const m = closers(win); m.groups = m.groups.map((g) => g.filter((x) => x !== s)).filter((g) => g.length); }
function closeCloser(s) { if (!s.active || S(win).dead) return; dropCloser(s); if (s.element) s.end(); else dispatch(s, s.self, makeEvent(Event, 'close')); }
/** A dialog or a popover has its watcher too: the same rules. `asks` = it hears `cancel` first; `end()` closes it; `on()` = does Escape count for it now? */
function watchElement(element, asks, end, on) { const s = { element, asks, end, on, active: true, asking: false }; joinClosers(s); return () => dropCloser(s); }
function joinClosers(s) { const m = closers(win); if (m.groups.length < m.allowed) m.groups.push([s]); else m.groups[m.groups.length - 1].push(s); m.next = true; }
/** "Request to close": false = the page has said no. */
function askCloser(s, byKey) {
  if (s.asking || !s.active || S(win).dead) return true;
  const m = closers(win), can = !byKey || (m.groups.length < m.allowed && X.pressedIn !== undefined && (X.presses ?? 0) > 0 && m.used !== X.presses && pressedHere());
  s.asking = true;
  let go;
  try { go = s.element ? !s.asks || dispatch(s.element, s.element.self, makeEvent(Event, 'cancel', { cancelable: can })) : dispatch(s, s.self, makeEvent(Event, 'cancel', { cancelable: can })); } finally { s.asking = false; }
  if (!go) { m.used = X.presses; return false; }
  closeCloser(s);
  return true;
}
/** Has the user pressed something in this page (or around it)? */
const pressedHere = () => topOf(X.pressedIn) === topOf(win) && reaches(S(S(X.pressedIn).api.document), S(document));
/** "Process close watchers": true = something heard it. */
function closeByKey() {
  const m = S(win).closers;
  if (!m || m.groups.length === 0) return false;
  let heard = false;
  for (const s of [...m.groups[m.groups.length - 1]].reverse()) { if (s.on && !s.on()) continue; heard = true; if (!askCloser(s, true)) break; }
  if (m.allowed > 1) m.allowed--;
  return heard;
}
function closersPressed() { const m = S(win).closers; if (m && m.next) { m.allowed++; m.next = false; } }
Object.assign(S(win).api, { cookiesMoved, watchElement, closeByKey, closersPressed });

// ---- storage, the turned screen, notices, what is playing

if (secureOnly) {
  const here = () => { if (S(win).dead) fail('InvalidStateError', 'The page is gone'); if (originOf(S(document)).startsWith('null:')) throw new TypeError('This page keeps nothing'); };
  class StorageManager {
    constructor() { illegal(); }
    async persisted() { S(this); here(); return false; }
    async persist() { S(this); here(); return false; }
    async estimate() {
      S(this); here();
      const o = originOf(S(document));
      let usage = 0;
      for (const [k, a] of X.storage) if (k.includes(o)) for (const [x, y] of a.map) usage += 2 * (x.length + y.length);
      const site = X.sites?.get(o);
      if (site) for (const db of site.list.values()) for (const st of db.stores.values()) usage += 64 + 256 * (st.records?.length ?? st.records?.size ?? 0);
      return { quota: 2 ** 31, usage };
    }
  }
  idl(StorageManager);
  const storage = brand(oCreate(StorageManager.prototype), {});
  member(Navigator, { get storage() { S(this); return storage; } });
}
class ScreenOrientation extends EventTarget {
  constructor() { illegal(); }
  get type() { S(this); const [w, h] = hViewport(); return h > w ? 'portrait-primary' : 'landscape-primary'; }
  get angle() { S(this); return 0; }
  async lock(orientation) {
    if (arguments.length < 1) few(1, arguments.length);
    S(this);
    oneOf(orientation, ['any', 'natural', 'landscape', 'portrait', 'portrait-primary', 'portrait-secondary', 'landscape-primary', 'landscape-secondary'], 'orientation');
    const d = S(document);
    if (S(win).dead) fail('InvalidStateError', 'The page is gone');
    if (d.sandbox && !d.sandbox.has('allow-orientation-lock')) fail('SecurityError', 'A sandboxed frame may not turn the screen');
    fail('NotSupportedError', 'This screen cannot be turned');
  }
  unlock() { S(this); if (S(win).dead) fail('InvalidStateError', 'The page is gone'); const d = S(document); if (d.sandbox && !d.sandbox.has('allow-orientation-lock')) fail('SecurityError', 'A sandboxed frame may not turn the screen'); }
}
if (!frame?.worker) {
  handlerAccessors(ScreenOrientation.prototype, ['change']);
  idl(ScreenOrientation);
  const orientation = brand(oCreate(ScreenOrientation.prototype), { listeners: null });
  member(Screen, { get orientation() { S(this); return orientation; } });
}

/** A notice on the screen (Notifications API). The page engine shows it (`Pagina::notify`), if the user has allowed this site. */
if (!frame?.worker || secureOnly) lazy('Notification', () => {
  const mayNotify = () => (!secureOnly || originOf(S(document)).startsWith('null:') ? 'denied' : ((p) => (p === 'prompt' ? 'default' : p))(permissionState('notifications')));
  const byTag = new Map(), goodLang = (t) => { if (t === '') return t; try { win.Intl.getCanonicalLocales(t); return t; } catch { return ''; } };
  class Notification extends EventTarget {
    constructor(title, options = undefined) {
      if (arguments.length < 1) few(1, arguments.length);
      super();
      const t = str(title), d = dict(options), s = S(this), url = (k) => (d[k] === undefined ? '' : hResolve(usv(d[k]), baseUrl(S(document))) ?? '');
      const dir = d.dir === undefined ? 'auto' : oneOf(d.dir, ['auto', 'ltr', 'rtl'], 'dir');
      if (d.silent === true && d.vibrate !== undefined) throw new TypeError('silent and vibrate together');
      if (d.renotify && (d.tag === undefined || str(d.tag) === '')) throw new TypeError('renotify needs a tag');
      Object.assign(s, { self: this, title: t, dir, lang: goodLang(d.lang === undefined ? '' : str(d.lang)), body: d.body === undefined ? '' : str(d.body), navigate: url('navigate'), tag: d.tag === undefined ? '' : str(d.tag), image: url('image'), icon: url('icon'), badge: url('badge'),
        vibrate: Object.freeze(d.vibrate === undefined ? [] : [d.vibrate].flat().map((x) => x >>> 0)), timestamp: d.timestamp === undefined ? Math.floor(Date.now()) : Math.trunc(+d.timestamp), renotify: !!d.renotify, silent: d.silent === undefined || d.silent === null ? null : !!d.silent, requireInteraction: !!d.requireInteraction,
        data: d.data === undefined ? null : structuredClone(d.data, true), actions: Object.freeze([]) });
      const old = s.tag === '' ? undefined : byTag.get(s.tag);
      if (old) old.close();
      if (s.tag !== '') byTag.set(s.tag, this);
      const shown = mayNotify() === 'granted' && hFull('notify', originText(S(document)), s.title, s.body, s.icon, s.tag);
      addTimer(() => dispatch(s, this, makeEvent(Event, shown ? 'show' : 'error')), 0, false, []);
    }
    static get permission() { return mayNotify(); }
    static get maxActions() { return 0; }
    static requestPermission(callback = undefined) { const p = mayNotify(); return new Promise((ok) => addTimer(() => { if (typeof callback === 'function') callback(p); ok(p); }, 0, false, [])); }
    close() { const s = S(this); if (s.closed) return; s.closed = true; addTimer(() => dispatch(s, this, makeEvent(Event, 'close')), 0, false, []); }
  }
  for (const k of ['title', 'dir', 'lang', 'body', 'navigate', 'tag', 'image', 'icon', 'badge', 'vibrate', 'timestamp', 'renotify', 'silent', 'requireInteraction', 'data', 'actions']) oDefine(Notification.prototype, k, { ...oGetDesc({ get [k]() { return S(this)[k]; } }, k), enumerable: true, configurable: true });
  handlerAccessors(Notification.prototype, ['click', 'show', 'error', 'close']);
  idl(Notification);
});

if (!frame?.worker) {
  class ChapterInformation { constructor() { illegal(); } get title() { return S(this).title; } get startTime() { return S(this).startTime; } get artwork() { return S(this).artwork; } }
  idl(ChapterInformation);
  class MediaMetadata {
    constructor(init = undefined) { const d = dict(init); brand(this, { artwork: artwork(d.artwork ?? []), title: d.title === undefined ? '' : str(d.title), artist: d.artist === undefined ? '' : str(d.artist), album: d.album === undefined ? '' : str(d.album), chapters: Object.freeze(Array.from(d.chapterInfo ?? [], (x) => { const c = dict(x); return brand(oCreate(ChapterInformation.prototype), { title: c.title === undefined ? '' : str(c.title), startTime: c.startTime === undefined ? 0 : CONVERT.double(c.startTime), artwork: artwork(c.artwork ?? []) }); })) }); }
    get artwork() { return S(this).artwork; } set artwork(v) { S(this).artwork = artwork(v); }
    get chapterInfo() { return S(this).chapters; }
  }
  const artwork = (list) => Object.freeze(Array.from(list, (x) => { const d = dict(x); if (d.src === undefined) throw new TypeError("'src' is missing"); const u = hResolve(usv(d.src), baseUrl(S(document))); if (u === null) throw new TypeError('not an address'); return Object.freeze({ sizes: d.sizes === undefined ? '' : str(d.sizes), src: u, type: d.type === undefined ? '' : str(d.type) }); }));
  for (const k of ['title', 'artist', 'album']) newRealm.mix(MediaMetadata.prototype, { get [k]() { return S(this)[k]; }, set [k](v) { S(this)[k] = str(v); } });
  idl(MediaMetadata);
  const ACTIONS = ['play', 'pause', 'seekbackward', 'seekforward', 'previoustrack', 'nexttrack', 'skipad', 'stop', 'seekto', 'togglemicrophone', 'togglecamera', 'togglescreenshare', 'hangup', 'previousslide', 'nextslide', 'enterpictureinpicture', 'voiceactivity'];
  class MediaSession {
    constructor() { illegal(); }
    get metadata() { return S(this).metadata; } set metadata(v) { const s = S(this); if (v !== null && v !== undefined && !(v instanceof MediaMetadata)) throw new TypeError('not a MediaMetadata'); s.metadata = v ?? null; }
    get playbackState() { return S(this).state; } set playbackState(v) { const s = S(this), t = str(v); if (['none', 'paused', 'playing'].includes(t)) s.state = t; }
    setActionHandler(action, handler) { if (arguments.length < 2) few(2, arguments.length); const s = S(this), a = oneOf(action, ACTIONS, 'action'); if (handler !== null && handler !== undefined && typeof handler !== 'function') throw new TypeError('not a function'); if (handler) s.handlers.set(a, handler); else s.handlers.delete(a); }
    setPositionState(state = undefined) {
      const s = S(this), d = dict(state), n = (k, or) => { if (d[k] === undefined) return or; const v = +d[k]; if (Number.isNaN(v) || (k !== 'duration' && !Number.isFinite(v))) throw new TypeError(`'${k}' is not a number`); return v; };
      if (Object.keys(d).length === 0) { s.position = null; return; }
      const duration = n('duration'), position = n('position', 0), playbackRate = n('playbackRate', 1);
      if (duration === undefined || duration < 0 || position < 0 || position > duration || playbackRate === 0) throw new TypeError('This cannot be a place in a film');
      s.position = { duration, position, playbackRate };
    }
    async setMicrophoneActive(active) { if (arguments.length < 1) few(1, 0); S(this); void active; } async setCameraActive(active) { if (arguments.length < 1) few(1, 0); S(this); void active; } async setScreenshareActive(active) { if (arguments.length < 1) few(1, 0); S(this); void active; }
  }
  idl(MediaSession);
  const session = brand(oCreate(MediaSession.prototype), { metadata: null, state: 'none', handlers: new Map(), position: null });
  member(Navigator, { get mediaSession() { S(this); return session; } });
}
if (!frame?.worker) {
  class MediaCapabilities {
    constructor() { illegal(); }
    async decodingInfo(configuration) { if (arguments.length < 1) few(1, arguments.length); S(this); return mediaAnswer(configuration, ['file', 'media-source', 'webrtc'], (t, type) => (type === 'media-source' ? win.MediaSource.isTypeSupported(t) : document.createElement('video').canPlayType(t) !== '')); }
    async encodingInfo(configuration) { if (arguments.length < 1) few(1, arguments.length); S(this); return mediaAnswer(configuration, ['record', 'webrtc'], () => false); }
  }
  /** Is this film one that can be shown? The measures have to make sense first. */
  const mediaAnswer = (configuration, types, can) => {
    const c = dict(configuration), type = oneOf(c.type, types, 'type'), bad = () => { throw new TypeError('This does not describe a film'); };
    if (c.video === undefined && c.audio === undefined) bad();
    if (c.keySystemConfiguration !== undefined) { if (type === 'webrtc') bad(); if (!secureOnly) fail('SecurityError', 'Only for pages brought safely'); fail('NotSupportedError', 'There are no key systems here'); }
    const part = (d, kind) => {
      const need = (k) => { if (d[k] === undefined) throw new TypeError(`'${k}' is missing`); return d[k]; }, t = str(need('contentType')), m = /^\s*(audio|video|application)\/([\w.+-]+)\s*(?:;\s*(.*?)\s*)?$/i.exec(t);
      if (kind === 'video') { for (const k of ['width', 'height']) if (!Number.isFinite(+need(k))) bad(); need('bitrate'); const f = +need('framerate'); if (!Number.isFinite(f) || f <= 0) bad(); }
      if (m === null || (lower(m[1]) !== kind && lower(m[1]) !== 'application')) bad();
      if (m[3] !== undefined && !/^codecs\s*=\s*(?:"[^",]*"|[^\s",;]+)$/i.test(m[3]) && type !== 'webrtc') bad();
      return can(t, type);
    };
    const ok = [c.video === undefined || part(dict(c.video), 'video'), c.audio === undefined || part(dict(c.audio), 'audio')].every(Boolean);
    return { supported: ok, smooth: ok, powerEfficient: ok, ...(types.includes('file') ? { keySystemAccess: null } : {}), configuration: c };
  };
  idl(MediaCapabilities);
  const capabilities = brand(oCreate(MediaCapabilities.prototype), {});
  member(Navigator, { get mediaCapabilities() { S(this); return capabilities; } });
}
