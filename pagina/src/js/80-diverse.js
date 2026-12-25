// What ordinary sites look for besides nodes and the network: message
// channels, crypto, CSS, DataTransfer.

// ---- MessageChannel, BroadcastChannel

class MessagePort extends EventTarget {
  constructor() { illegal(); }
  postMessage(message, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if ((Array.isArray(options) ? options : options?.transfer)?.includes?.(this)) fail('DataCloneError', 'A port cannot send itself');
    const to = s.other, m = cloneMessage(message, options);
    // A port sent through itself or through its pair takes the message nowhere.
    if (!to || m.ports.some((c) => c.from === to.self)) return;
    to.queue.push(m);
    portWork(to);
  }
  start() { startPort(S(this)); }
  close() { const s = S(this); s.closed = true; if (s.other) { s.other.other = null; s.other = null; } }
}
handlerAccessors(MessagePort.prototype, ['message', 'messageerror']);
{
  // Setting onmessage also starts the port.
  const d = oGetDesc(MessagePort.prototype, 'onmessage'), set = d.set;
  d.set = function (v) { rApply(set, this, [v]); startPort(S(this)); };
  oDefine(MessagePort.prototype, 'onmessage', d);
}
idl(MessagePort);
const portWork = (s) => s.work?.();
const startPort = (s) => { if (s.away) return; s.started = true; portWork(s); };
/** One task for each message, in the window of the port. */
function portTask(s) {
  if (!s.started || s.working || s.queue.length === 0) return;
  s.working = true;
  addTimer(() => {
    s.working = false;
    const m = s.queue.shift();
    if (m && s.inner) { const { data, failed } = receiveMessage(m); s.inner(data, failed); } else if (m) { const { data, ports, failed } = receiveMessage(m); dispatch(s, s.self, messageEvent(failed ? 'messageerror' : 'message', { data, ports })); }
    portTask(s);
  }, 0, false, []);
}
const newPort = () => { const o = oCreate(MessagePort.prototype); const s = { port: true, listeners: null, self: o, queue: [], started: false, working: false, away: false, other: null, work: () => portTask(s) }; return brand(o, s); };
class MessageChannel {
  constructor() { const a = newPort(), b = newPort(); S(a).other = S(b); S(b).other = S(a); brand(this, { a, b }); }
  get port1() { return S(this).a; }
  get port2() { return S(this).b; }
}
idl(MessageChannel);
S(win).api.broadcast = (c, value, origin) => { const { data, failed } = receiveMessage({ data: value, ports: [] }); dispatch(c, c.self, messageEvent(failed ? 'messageerror' : 'message', { data, origin })); };
/** The site of the tab: what a site keeps inside the pages of another one is apart from what it keeps at home. */
const partHere = () => {
  const s = S(win);
  if (s.part !== undefined) return s.part;
  let w = win;
  while (S(w).worker && S(w).parent) w = S(w).parent;
  const part = siteText(originOf(S(S(topOf(w)).api.document)));
  // (A frame of the page's own site, but with another site between them, is apart too.)
  return (s.part = farSite() !== '' && siteText(originOf(S(document))) === part ? `^${part}` : part);
};
class BroadcastChannel extends EventTarget {
  constructor(name) { if (arguments.length < 1) few(1, arguments.length); super(); const s = S(this); Object.assign(s, { name: str(name), self: this, open: true, window: win, origin: originOf(S(document)), part: partHere() }); X.channels.push(s); }
  get name() { return S(this).name; }
  postMessage(message) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if (!s.open) fail('InvalidStateError', 'The channel is closed');
    const data = structuredClone(message), origin = originText(S(document));
    // (A worker that has closed itself says nothing more.)
    if (S(win).dead || S(win).closing) return;
    X.channels = X.channels.filter((c) => c.open && !S(c.window).dead);
    for (const c of X.channels) if (c !== s && c.name === s.name && c.origin === s.origin && c.part === s.part) S(c.window).api.task(() => {
      const give = () => { if (c.open && !S(c.window).dead) S(c.window).api.broadcast(c, data, origin); };
      // A page that was left does not hear it: it will be read again. Its workers hear it later.
      if (S(c.window).frozen && (S(c.window).worker ? heldFor(c.window, give) : evict(c.window))) return;
      give();
    });
  }
  close() { S(this).open = false; }
}
handlerAccessors(BroadcastChannel.prototype, ['message', 'messageerror']);
idl(BroadcastChannel);

/** The site of the whole page, when this window is in a frame (or works for one) that has another site somewhere around it; '' = it has not. */
function farSite() {
  const s = S(win);
  if (s.farSite !== undefined) return s.farSite;
  if (!X.framed || s.worker === 'service') return '';
  let w = win;
  while (S(w).worker && S(w).parent) w = S(w).parent;
  const own = originOf(S(S(w).api.document));
  let out = '';
  for (let x = w; S(x).frame; ) { x = docState(S(x).frame).view; if (!x) return ''; if (!sameSiteOrigins(own, originOf(S(S(x).api.document)))) { out = siteText(originOf(S(S(topOf(w)).api.document))); break; } }
  return (s.farSite = out);
}
/** Under which name the things kept by a site are found here: its origin; in a frame of a page of another site, one for each such page ("storage key"). */
const storeKey = (o = originOf(S(document))) => { const f = farSite(); return f === '' ? o : `${o}^${f}`; };
S(win).api.storeKey = storeKey;

// ---- navigator.locks (W3C Web Locks): one page of a site at a time does something. X.locks: site → { held, queue }

class Lock { constructor() { illegal(); } get name() { return S(this).name; } get mode() { return S(this).mode; } }
idl(Lock, { expose: win.isSecureContext });
class LockManager {
  constructor() { illegal(); }
  async request(name, options, callback = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    S(this);
    const n = str(name), d = callback === undefined ? {} : dict(options), f = callback ?? options, mode = d.mode === undefined ? 'exclusive' : str(d.mode), steal = !!d.steal, now = !!d.ifAvailable, { signal } = d;
    if (typeof f !== 'function') throw new TypeError('not a function');
    if (mode !== 'exclusive' && mode !== 'shared') throw new TypeError(`Failed to read the 'mode' property from 'LockOptions': The provided value '${mode}' is not a valid enum value of type LockMode.`);
    if (signal !== undefined && !(branded(signal) && S(signal).algorithms)) throw new TypeError('not an AbortSignal');
    const all = locksHere(S(this).key);
    if (n.startsWith('-')) fail('NotSupportedError', 'Names that begin with "-" are kept for the browser');
    if (steal && now) fail('NotSupportedError', 'steal and ifAvailable together');
    if (steal && mode !== 'exclusive') fail('NotSupportedError', 'Only an exclusive lock can be stolen');
    if (signal !== undefined && (steal || now)) fail('NotSupportedError', 'A signal cannot come with steal or ifAvailable');
    if (signal?.aborted) throw signal.reason;
    const r = { name: n, mode, f, all, win, client: (S(win).client ??= uuid()), done: Promise.withResolvers(), lock: null, over: false };
    (S(win).locks ??= new Set()).add(r);
    S(win).talks = (S(win).talks ?? 0) + 1;
    if (S(win).locks.size === 1 && !S(win).locksEnd) S(win).ending.add((S(win).locksEnd = () => { for (const x of [...S(win).locks]) endLock(x); }));
    if (signal !== undefined) addAbort(S(signal), () => { if (r.lock === null && !r.over) { endLock(r); r.done.reject(signal.reason); } });
    addTimer(() => {
      if (r.over) return;
      if (steal) { for (const x of all.held.filter((h) => h.name === n)) { x.done.reject(new DOMException('The lock was taken by another request', 'AbortError')); endLock(x, false); } all.queue.unshift(r); }
      else if (now && !free(all, r)) { r.over = true; forgetLock(r); addTimer(() => { try { r.done.resolve(rApply(f, undefined, [null])); } catch (x) { r.done.reject(x); } }, 0, false, []); return; }
      else all.queue.push(r);
      giveLocks(all);
    }, 0, false, []);
    return r.done.promise;
  }
  async query() {
    S(this);
    const all = locksHere(S(this).key), seen = (l) => l.map(({ name, mode, client }) => ({ name, mode, clientId: client }));
    await new Promise((ok) => addTimer(ok, 0, false, []));
    return { held: seen(all.held), pending: seen(all.queue) };
  }
}
idl(LockManager, { expose: win.isSecureContext });
function locksHere(key) {
  if (S(win).dead) fail('InvalidStateError', 'The page is gone');
  const o = key ?? storeKey();
  if (o.startsWith('null:')) fail('SecurityError', 'This page has no locks');
  X.locks ??= new Map();
  if (!X.locks.has(o)) X.locks.set(o, { held: [], queue: [] });
  return X.locks.get(o);
}
/** Can this request have its lock now? Nobody before it waits for the same name. */
const free = (all, r) => !all.queue.some((x, i) => x !== r && x.name === r.name && (all.queue.indexOf(r) < 0 || i < all.queue.indexOf(r))) && !all.held.some((h) => h.name === r.name && (h.mode === 'exclusive' || r.mode === 'exclusive'));
function giveLocks(all) {
  for (const r of [...all.queue]) {
    if (!free(all, r)) continue;
    all.queue.splice(all.queue.indexOf(r), 1);
    all.held.push(r);
    r.lock = true;
    S(r.win).api.holdLock(r);
  }
}
S(win).api.holdLock = (r) => addTimer(() => {
  if (r.over) return;
  let out;
  try { out = Promise.resolve(rApply(r.f, undefined, [brand(oCreate(Lock.prototype), { name: r.name, mode: r.mode })])); } catch (x) { out = Promise.reject(x); }
  // (After the requests that its function has made.)
  const end = () => S(win).api.task(() => { if (!r.over) endLock(r); });
  out.then((v) => { end(); r.done.resolve(v); }, (x) => { end(); r.done.reject(x); });
}, 0, false, []);
function forgetLock(r) { if (S(r.win).locks.delete(r)) S(r.win).talks--; }
/** A lock is given back, or a request is not wanted any more. */
function endLock(r, next = true) {
  if (r.over) return;
  r.over = true;
  forgetLock(r);
  r.all.held = r.all.held.filter((x) => x !== r); r.all.queue = r.all.queue.filter((x) => x !== r);
  if (next) giveLocks(r.all);
}
if (win.isSecureContext) member(Navigator, { get locks() { return (S(this).locks ??= brand(oCreate(LockManager.prototype), {})); } });

// ---- crypto: random numbers (the keys and what they do: 79-chei.js)

class Crypto {
  constructor() { illegal(); }
  getRandomValues(view) {
    if (arguments.length < 1) few(1, arguments.length);
    S(this);
    const tag = ArrayBuffer.isView(view) ? view[Symbol.toStringTag] : '';
    if (!/^(Int|Uint|BigInt|BigUint)(8|16|32|64)(Clamped)?Array$/.test(tag)) { if (!ArrayBuffer.isView(view)) throw new TypeError('not an ArrayBufferView'); fail('TypeMismatchError', `The provided ArrayBufferView is of type '${oGetDesc(Object.getPrototypeOf(view).constructor, 'name')?.value}', which is not an integer array type.`); };
    if (view.byteLength > 65536) throw new QuotaExceededError(`Failed to execute 'getRandomValues' on 'Crypto': The ArrayBufferView's byte length (${view.byteLength}) exceeds the number of bytes of entropy available via this API (65536).`, { quota: 65536, requested: view.byteLength });
    new Uint8Array(view.buffer, view.byteOffset, view.byteLength).set(new Uint8Array(hRandom(view.byteLength)));
    return view;
  }
  randomUUID() { S(this); const b = new Uint8Array(hRandom(16)); b[6] = (b[6] & 15) | 64; b[8] = (b[8] & 63) | 128; const h = b.toHex(); return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`; }
}
if (win.isSecureContext) member(Crypto, { get subtle() { const s = S(this); return (s.subtle ??= brand(oCreate(win.SubtleCrypto.prototype), {})); } });
idl(Crypto);

// ---- CSS

const CSS = {
  escape(v) {
    if (arguments.length < 1) few(1, arguments.length);
    const t = str(v);
    let out = '';
    for (let i = 0; i < t.length; i++) {
      const c = t.charCodeAt(i), ch = t[i];
      if (c === 0) out += '�';
      else if ((c >= 1 && c <= 31) || c === 127 || (c >= 48 && c <= 57 && (i === 0 || (i === 1 && t[0] === '-')))) out += `\\${c.toString(16)} `;
      else if (i === 0 && ch === '-' && t.length === 1) out += '\\-';
      else out += c >= 128 || /[-\w]/.test(ch) ? ch : `\\${ch}`;
    }
    return out;
  },
  supports(a, b) {
    if (arguments.length < 1) few(1, arguments.length);
    if (b !== undefined) return supportsValue(str(a), str(b)) && str(a).trim() === str(a);
    // (Brackets left open at the end are closed there, as CSS Syntax reads it.)
    let t = str(a).trim(), d = 0, q = '';
    for (let j = 0; j < t.length; j++) { const c = t[j]; if (c === '\\') { j++; continue; } if (q) { if (c === q) q = ''; } else if (c === '"' || c === "'") q = c; else if (c === '(') d++; else if (c === ')') d = Math.max(0, d - 1); }
    if (d > 0 && d < 64 && !q) t += ')'.repeat(d);
    return supportsText(t) ?? supportsText(`(${t})`) ?? false;
  },
};
oDefine(CSS, Symbol.toStringTag, { value: 'CSS', configurable: true });

{
  // A script may give an <input type=file> the files of a DataTransfer.
  const d = oGetDesc({
    get files() { const s = E(this); return inputType(s) === 'file' ? (s.files ??= makeList(FileList.prototype, fileListHandler, { items: [] })) : null; },
    set files(v) { const s = E(this); if (v === null) return; if (!branded(v) || !S(v).items) throw new TypeError('not a FileList'); if (inputType(s) === 'file') s.files = v; },
  }, 'files');
  oDefine(win.HTMLInputElement.prototype, 'files', { ...d, enumerable: true });
}
{
  const crypto = brand(oCreate(Crypto.prototype), {});
  oDefine(win, 'crypto', { get: { get crypto() { if (this !== win && this !== undefined && this !== S(win).outer) throw new TypeError('not a window'); return crypto; } }.__lookupGetter__('crypto'), set: undefined, enumerable: true, configurable: true });
  oDefine(win, 'CSS', { value: CSS, writable: true, configurable: true });
}
