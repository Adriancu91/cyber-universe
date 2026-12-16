// What ordinary sites look for besides nodes and the network: IntersectionObserver, ResizeObserver, message
// channels, crypto, CSS, DataTransfer.

// ---- observers of the layout: looked at together, 60 times a second while somebody waits

const layoutWatchers = new Set();
let layoutTimer = 0;
function watchLayout(s) { layoutWatchers.add(s); if (!layoutTimer) layoutTimer = addTimer(lookAtLayout, 16, false, []); }
function lookAtLayout() {
  layoutTimer = 0;
  let changed = false;
  for (const s of [...layoutWatchers]) {
    const entries = s.look();
    if (entries.length) { changed = true; try { rApply(s.callback, s.self, [entries, s.self]); } catch (x) { reportException(x, homeOf(s.callback)); } }
  }
  // Nothing moves by itself: after a quiet look the next one can wait longer.
  if (layoutWatchers.size) layoutTimer = addTimer(lookAtLayout, changed ? 16 : 100, false, []);
}
const boxOf = (s) => { const r = connected(s) ? hRects(s.id) : []; if (r.length === 0) return [0, 0, 0, 0]; let [x, y, w, h] = r; for (let i = 4; i < r.length; i += 4) { const a = Math.min(x, r[i]), b = Math.min(y, r[i + 1]); w = Math.max(x + w, r[i] + r[i + 2]) - a; h = Math.max(y + h, r[i + 1] + r[i + 3]) - b; x = a; y = b; } return [x, y, w, h]; };
const observerArg = (f) => { if (typeof f !== 'function') throw new TypeError('The callback is not a function'); return f; };
const elementArg = (v) => { if (branded(v) && S(v).k === ELEMENT) return S(v); throw new TypeError('not an Element'); };

class IntersectionObserverEntry {
  constructor(init) { if (arguments.length < 1) few(1, arguments.length); brand(this, { ...dict(init) }); }
  get time() { return S(this).time; } get rootBounds() { return S(this).rootBounds; } get boundingClientRect() { return S(this).boundingClientRect; }
  get intersectionRect() { return S(this).intersectionRect; } get isIntersecting() { return S(this).isIntersecting; } get intersectionRatio() { return S(this).intersectionRatio; } get target() { return S(this).target; }
}
idl(IntersectionObserverEntry);
class IntersectionObserver {
  constructor(callback, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const f = observerArg(callback), d = dict(options), root = d.root ?? null;
    if (root !== null && !(branded(root) && (S(root).k === ELEMENT || S(root).k === DOCUMENT))) throw new TypeError('root is not an Element');
    const margin = str(d.rootMargin ?? '0px').trim().split(/\s+/).map((t) => { const m = /^(-?[\d.]+)(px|%)$/.exec(t === '0' ? '0px' : t); if (!m) fail('SyntaxError', 'rootMargin has to be in px or %'); return [+m[1], m[2]]; });
    if (margin.length > 4) fail('SyntaxError', 'rootMargin has at most four values');
    const [a, b = a, c = a, e = b] = margin;
    const list = d.threshold === undefined ? [0] : typeof d.threshold === 'object' ? Array.from(d.threshold, Number) : [+d.threshold];
    if (list.some((t) => Number.isNaN(t))) throw new TypeError('threshold is not a number');
    if (list.some((t) => t < 0 || t > 1)) throw new RangeError('threshold is between 0 and 1');
    const thresholds = Object.freeze((list.length ? list : [0]).sort((x, y) => x - y));
    const s = { callback: f, self: this, root, margin: [a, b, c, e], thresholds, targets: new Map(), queue: [] };
    s.look = () => { intersections(s); const q = s.queue; s.queue = []; return q; };
    brand(this, s);
  }
  get root() { return S(this).root; }
  get rootMargin() { return S(this).margin.map(([n, u]) => `${n}${u}`).join(' '); }
  get scrollMargin() { S(this); return '0px 0px 0px 0px'; }
  get thresholds() { return S(this).thresholds; }
  observe(target) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), t = elementArg(target); if (!s.targets.has(t)) s.targets.set(t, { index: -1, inside: false }); watchLayout(s); }
  unobserve(target) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); s.targets.delete(elementArg(target)); if (s.targets.size === 0) layoutWatchers.delete(s); }
  disconnect() { const s = S(this); s.targets.clear(); s.queue = []; layoutWatchers.delete(s); }
  takeRecords() { const s = S(this), q = s.queue; s.queue = []; return q; }
}
idl(IntersectionObserver);
function intersections(s) {
  const [vw, vh] = hViewport(), root = s.root && S(s.root).k === ELEMENT ? boxOf(S(s.root)) : [0, 0, vw, vh];
  const px = ([n, u], of) => (u === '%' ? (n * of) / 100 : n), [mt, mr, mb, ml] = [px(s.margin[0], root[3]), px(s.margin[1], root[2]), px(s.margin[2], root[3]), px(s.margin[3], root[2])];
  const r = [root[0] - ml, root[1] - mt, root[2] + ml + mr, root[3] + mt + mb];
  for (const [t, last] of s.targets) {
    const b = boxOf(t), there = connected(t) && hRects(t.id).length > 0 && (!s.root || hContains(S(s.root).id, t.id));
    const x0 = Math.max(b[0], r[0]), y0 = Math.max(b[1], r[1]), x1 = Math.min(b[0] + b[2], r[0] + r[2]), y1 = Math.min(b[1] + b[3], r[1] + r[3]);
    const inside = there && x1 >= x0 && y1 >= y0, area = b[2] * b[3], ratio = !inside ? 0 : area > 0 ? ((x1 - x0) * (y1 - y0)) / area : 1;
    let index = inside ? s.thresholds.findIndex((th) => th > ratio) : 0;
    if (index < 0) index = s.thresholds.length;
    if (index === last.index && inside === last.inside) continue;
    s.targets.set(t, { index, inside });
    s.queue.push(brand(oCreate(IntersectionObserverEntry.prototype), {
      time: performanceNow(), rootBounds: new DOMRectReadOnly(...r), boundingClientRect: new DOMRectReadOnly(...b), intersectionRect: inside ? new DOMRectReadOnly(x0, y0, x1 - x0, y1 - y0) : new DOMRectReadOnly(), isIntersecting: inside, intersectionRatio: ratio, target: t.self,
    }));
  }
}

class ResizeObserverSize { constructor() { illegal(); } get inlineSize() { return S(this).i; } get blockSize() { return S(this).b; } }
idl(ResizeObserverSize);
class ResizeObserverEntry {
  constructor() { illegal(); }
  get target() { return S(this).target; } get contentRect() { return S(this).rect; } get borderBoxSize() { return S(this).size; } get contentBoxSize() { return S(this).size; } get devicePixelContentBoxSize() { return S(this).size; }
}
idl(ResizeObserverEntry);
class ResizeObserver {
  constructor(callback) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = { callback: observerArg(callback), self: this, targets: new Map() };
    s.look = () => {
      const out = [];
      for (const [t, old] of s.targets) {
        const [, , w, h] = boxOf(t);
        if (old !== null && w === old[0] && h === old[1]) continue;
        // The first look tells the size; an element without a box has nothing to tell.
        if (old === null && w === 0 && h === 0) { s.targets.set(t, [0, 0]); continue; }
        s.targets.set(t, [w, h]);
        out.push(brand(oCreate(ResizeObserverEntry.prototype), { target: t.self, rect: new DOMRectReadOnly(0, 0, w, h), size: Object.freeze([brand(oCreate(ResizeObserverSize.prototype), { i: w, b: h })]) }));
      }
      return out;
    };
    brand(this, s);
  }
  observe(target, options = undefined) { if (arguments.length < 1) few(1, arguments.length); dict(options); const s = S(this); s.targets.set(elementArg(target), null); watchLayout(s); }
  unobserve(target) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); s.targets.delete(elementArg(target)); if (s.targets.size === 0) layoutWatchers.delete(s); }
  disconnect() { const s = S(this); s.targets.clear(); layoutWatchers.delete(s); }
}
idl(ResizeObserver);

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
    s.other.queue.push(m);
    portWork(s.other);
  }
  start() { const s = S(this); if (s.away) return; s.started = true; portWork(s); }
  close() { const s = S(this); if (s.other) { s.other.other = null; s.other = null; } }
}
handlerAccessors(MessagePort.prototype, ['message', 'messageerror']);
{
  // Setting onmessage also starts the port.
  const d = oGetDesc(MessagePort.prototype, 'onmessage'), set = d.set;
  d.set = function (v) { rApply(set, this, [v]); this.start(); };
  oDefine(MessagePort.prototype, 'onmessage', d);
}
idl(MessagePort);
const portWork = (s) => s.work?.();
/** One task for each message, in the window of the port. */
function portTask(s) {
  if (!s.started || s.working || s.queue.length === 0) return;
  s.working = true;
  addTimer(() => {
    s.working = false;
    const m = s.queue.shift();
    if (m) { const { data, ports, failed } = receiveMessage(m); dispatch(s, s.self, messageEvent(failed ? 'messageerror' : 'message', { data, ports })); }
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
class BroadcastChannel extends EventTarget {
  constructor(name) { if (arguments.length < 1) few(1, arguments.length); super(); const s = S(this); Object.assign(s, { name: str(name), self: this, open: true, window: win, origin: originOf(S(document)) }); X.channels.push(s); }
  get name() { return S(this).name; }
  postMessage(message) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if (!s.open) fail('InvalidStateError', 'The channel is closed');
    const data = structuredClone(message), origin = originText(S(document));
    X.channels = X.channels.filter((c) => c.open && !S(c.window).dead);
    for (const c of X.channels) if (c !== s && c.name === s.name && c.origin === s.origin) addTimer(() => { if (c.open && !S(c.window).dead) S(c.window).api.broadcast(c, data, origin); }, 0, false, []);
  }
  close() { S(this).open = false; }
}
handlerAccessors(BroadcastChannel.prototype, ['message', 'messageerror']);
idl(BroadcastChannel);

// ---- crypto: random numbers and digests (keys and encryption are not here)

class SubtleCrypto {
  constructor() { illegal(); }
  async digest(algorithm, data) {
    if (arguments.length < 2) few(2, arguments.length);
    S(this);
    const name = upper(str(typeof algorithm === 'object' && algorithm !== null ? algorithm.name : algorithm)), bits = { 'SHA-256': 256, 'SHA-384': 384, 'SHA-512': 512 }[name], b = bytesOf(data);
    if (!bits) fail('NotSupportedError', `'${name}' is not available`);
    if (b === null) throw new TypeError('not an ArrayBuffer or a view');
    return hHash(bits, b.buffer);
  }
}
for (const k of ['encrypt', 'decrypt', 'sign', 'verify', 'generateKey', 'deriveKey', 'deriveBits', 'importKey', 'exportKey', 'wrapKey', 'unwrapKey']) {
  oDefine(SubtleCrypto.prototype, k, { value: { async [k]() { fail('NotSupportedError', 'Not available yet'); } }[k], writable: true, configurable: true });
}
idl(SubtleCrypto);
class Crypto {
  constructor() { illegal(); }
  get subtle() { return S(this).subtle; }
  getRandomValues(view) {
    if (arguments.length < 1) few(1, arguments.length);
    S(this);
    const tag = ArrayBuffer.isView(view) ? view[Symbol.toStringTag] : '';
    if (!/^(Int|Uint|BigInt|BigUint)(8|16|32|64)(Clamped)?Array$/.test(tag)) fail('TypeMismatchError', 'A typed array of whole numbers is expected');
    if (view.byteLength > 65536) fail('QuotaExceededError', 'Too many bytes at once');
    new Uint8Array(view.buffer, view.byteOffset, view.byteLength).set(new Uint8Array(hRandom(view.byteLength)));
    return view;
  }
  randomUUID() { S(this); const b = new Uint8Array(hRandom(16)); b[6] = (b[6] & 15) | 64; b[8] = (b[8] & 63) | 128; const h = b.toHex(); return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`; }
}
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
  /** Only what the list of known properties says; the page engine knows more (to be asked through `Pagina`). */
  supports(a, b) {
    if (arguments.length < 1) few(1, arguments.length);
    if (b !== undefined) return KNOWN_CSS.has(lower(str(a))) || str(a).startsWith('--');
    const m = /^\s*\(?\s*([\w-]+)\s*:[^()]+\)?\s*$/.exec(str(a));
    return m !== null && (KNOWN_CSS.has(lower(m[1])) || m[1].startsWith('--'));
  },
};
oDefine(CSS, Symbol.toStringTag, { value: 'CSS', configurable: true });
for (const k of ['px', 'em', 'rem', 'percent', 'vw', 'vh', 'deg', 's', 'ms', 'number']) CSS[k] = (v) => ({ value: +v, unit: k, toString: () => `${+v}${k === 'percent' ? '%' : k === 'number' ? '' : k}` });

// ---- DataTransfer (drag and drop, the clipboard): the object, without anything from the system yet

class DataTransferItemList {
  constructor() { illegal(); }
  get length() { return S(this).list.length; }
  add(data, type = undefined) { const s = S(this); if (branded(data) && S(data).blob) s.list.push({ kind: 'file', type: S(data).type, data }); else { if (arguments.length < 2) few(2, arguments.length); const t = lower(str(type)); if (s.list.some((i) => i.kind === 'string' && i.type === t)) fail('NotSupportedError', 'The type is already there'); s.list.push({ kind: 'string', type: t, data: str(data) }); } return itemOf(s.list[s.list.length - 1]); }
  remove(i) { S(this).list.splice(i >>> 0, 1); }
  clear() { S(this).list.length = 0; }
}
idl(DataTransferItemList);
const itemOf = (i) => (i.item ??= { kind: i.kind, type: i.type, getAsFile: () => (i.kind === 'file' ? i.data : null), getAsString(f) { if (i.kind === 'string' && f) addTimer(() => f(i.data), 0, false, []); } });
const itemListHandler = listHandler({ items: (s) => s.list.map(itemOf) }), fileListHandler = listHandler({ items: (s) => s.items });
const dataType = (t) => { const x = lower(str(t)); return x === 'text' ? 'text/plain' : x === 'url' ? 'text/uri-list' : x; };
class DataTransfer {
  constructor() { const list = []; brand(this, { list, items: makeList(DataTransferItemList.prototype, itemListHandler, { list }), drop: 'none', allowed: 'none' }); }
  get dropEffect() { return S(this).drop; } set dropEffect(v) { const t = str(v); if (['none', 'copy', 'link', 'move'].includes(t)) S(this).drop = t; }
  get effectAllowed() { return S(this).allowed; } set effectAllowed(v) { const t = str(v); if (['none', 'copy', 'copyLink', 'copyMove', 'link', 'linkMove', 'move', 'all', 'uninitialized'].includes(t)) S(this).allowed = t; }
  get items() { return S(this).items; }
  get types() { const s = S(this); return Object.freeze([...s.list.filter((i) => i.kind === 'string').map((i) => i.type), ...(s.list.some((i) => i.kind === 'file') ? ['Files'] : [])]); }
  get files() { return makeList(FileList.prototype, fileListHandler, { items: S(this).list.filter((i) => i.kind === 'file').map((i) => i.data) }); }
  getData(type) { if (arguments.length < 1) few(1, arguments.length); const t = dataType(type); return S(this).list.find((i) => i.kind === 'string' && i.type === t)?.data ?? ''; }
  setData(type, data) { if (arguments.length < 2) few(2, arguments.length); const s = S(this), t = dataType(type), d = str(data); const i = s.list.findIndex((x) => x.kind === 'string' && x.type === t); if (i >= 0) s.list.splice(i, 1); s.list.push({ kind: 'string', type: t, data: d }); }
  clearData(type = undefined) { const s = S(this), t = type === undefined ? null : dataType(type); for (let i = s.list.length - 1; i >= 0; i--) if (s.list[i].kind === 'string' && (t === null || s.list[i].type === t)) s.list.splice(i, 1); }
  setDragImage() { S(this); }
}
idl(DataTransfer);
{
  // A script may give an <input type=file> the files of a DataTransfer.
  const d = oGetDesc({
    get files() { const s = E(this); return inputType(s) === 'file' ? (s.files ??= makeList(FileList.prototype, fileListHandler, { items: [] })) : null; },
    set files(v) { const s = E(this); if (v === null) return; if (!branded(v) || !S(v).items) throw new TypeError('not a FileList'); if (inputType(s) === 'file') s.files = v; },
  }, 'files');
  oDefine(win.HTMLInputElement.prototype, 'files', { ...d, enumerable: true });
}
{
  const crypto = brand(oCreate(Crypto.prototype), { subtle: brand(oCreate(SubtleCrypto.prototype), {}) });
  oDefine(win, 'crypto', { get: () => crypto, set: undefined, enumerable: true, configurable: true });
  oDefine(win, 'CSS', { value: CSS, writable: true, configurable: true });
}
