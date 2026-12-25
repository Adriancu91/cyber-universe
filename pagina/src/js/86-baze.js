// Indexed Database API 3.0: databases kept by a site. They live here, shared by all windows and workers of the site;
// what a transaction commits is given to the page engine (`Pagina::set_database`), which keeps it between visits.

/** A list of texts given to scripts. */
class DOMStringList {
  constructor() { illegal(); }
  get length() { return S(this).items.length; }
  item(i) { if (arguments.length < 1) few(1, arguments.length); return S(this).items[i >>> 0] ?? null; }
  contains(t) { if (arguments.length < 1) few(1, arguments.length); return S(this).items.includes(str(t)); }
}
idl(DOMStringList);
oDefine(DOMStringList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const stringListHandler = listHandler({ items: (s) => s.items });

lazy('indexedDB IDBFactory IDBDatabase IDBObjectStore IDBIndex IDBTransaction IDBRequest IDBOpenDBRequest IDBCursor IDBCursorWithValue IDBKeyRange IDBRecord IDBVersionChangeEvent', () => {
// ---- keys: { t: kind, v: value }; the kinds are in the order of the standard

const NUMBER_KEY = 1, DATE_KEY = 2, STRING_KEY = 3, BINARY_KEY = 4, ARRAY_KEY = 5;
const MAX_GENERATED = 2 ** 53;
const dateValue = win.Date.prototype.getTime;
const isDate = (v) => { try { rApply(dateValue, v, []); return true; } catch { return false; } };
const tagOf = (v) => Object.prototype.toString.call(v);
const isBuffer = (v) => { const t = tagOf(v); return t === '[object ArrayBuffer]' || t === '[object SharedArrayBuffer]'; };
/** "Convert a value to a key": null = invalid. An exception of a getter goes on to the caller. */
/** `push`, whatever setters the page has put on the prototypes. */
const append = (l, v) => oDefine(l, l.length, { value: v, writable: true, enumerable: true, configurable: true });
function toKey(v, seen = []) {
  if (typeof v === 'number') return v !== v ? null : { t: NUMBER_KEY, v: v === 0 ? 0 : v };
  if (typeof v === 'string') return { t: STRING_KEY, v };
  if (typeof v !== 'object' || v === null) return null;
  if (isDate(v)) { const n = rApply(dateValue, v, []); return n !== n ? null : { t: DATE_KEY, v: n }; }
  if (ArrayBuffer.isView(v) || isBuffer(v)) {
    const buffer = ArrayBuffer.isView(v) ? v.buffer : v;
    if (buffer.detached || tagOf(buffer) === '[object SharedArrayBuffer]') return null;
    return { t: BINARY_KEY, v: bytesOf(v) };
  }
  if (!Array.isArray(v) || seen.includes(v)) return null;
  const n = v.length, out = [], inside = [...seen, v];
  for (let i = 0; i < n; i++) {
    if (!Object.hasOwn(v, i)) return null;
    const k = toKey(v[i], inside);
    if (k === null) return null;
    append(out, k);
  }
  return { t: ARRAY_KEY, v: out };
}
function fromKey(k) {
  if (k === undefined || k === null) return undefined;
  switch (k.t) {
    case DATE_KEY: return new Date(k.v);
    case BINARY_KEY: return ownBuffer(k.v);
    case ARRAY_KEY: return k.v.map(fromKey);
    default: return k.v;
  }
}
function compareKeys(a, b) {
  if (a.t !== b.t) return a.t < b.t ? -1 : 1;
  const x = a.v, y = b.v;
  if (a.t <= STRING_KEY) return x < y ? -1 : x > y ? 1 : 0;
  const n = Math.min(x.length, y.length);
  if (a.t === BINARY_KEY) { for (let i = 0; i < n; i++) if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1; } else for (let i = 0; i < n; i++) { const c = compareKeys(x[i], y[i]); if (c) return c; }
  return x.length < y.length ? -1 : x.length > y.length ? 1 : 0;
}
const badKey = () => fail('DataError', 'The value is not a valid key');
const keyArg = (v) => toKey(v) ?? badKey();
/** [EnforceRange] */
function enforce(v, max, min = 0) {
  const n = Math.trunc(+v);
  if (!Number.isFinite(n) || n < min || n > max) throw new TypeError('The number is out of range');
  return n + 0;
}

class IDBKeyRange {
  constructor() { illegal(); }
  get lower() { const s = S(this); return (s.lowerValue ??= { v: fromKey(s.lower) }).v; }
  get upper() { const s = S(this); return (s.upperValue ??= { v: fromKey(s.upper) }).v; }
  get lowerOpen() { return S(this).lowerOpen; }
  get upperOpen() { return S(this).upperOpen; }
  static only(v) { if (arguments.length < 1) few(1, arguments.length); const k = keyArg(v); return keyRange(k, k, false, false); }
  static lowerBound(v, open = false) { if (arguments.length < 1) few(1, arguments.length); return keyRange(keyArg(v), null, !!open, true); }
  static upperBound(v, open = false) { if (arguments.length < 1) few(1, arguments.length); return keyRange(null, keyArg(v), true, !!open); }
  static bound(a, b, lowerOpen = false, upperOpen = false) {
    if (arguments.length < 2) few(2, arguments.length);
    const x = keyArg(a), y = keyArg(b), c = compareKeys(x, y);
    if (c > 0 || (c === 0 && (lowerOpen || upperOpen))) fail('DataError', 'The lower bound is over the upper one');
    return keyRange(x, y, !!lowerOpen, !!upperOpen);
  }
  includes(v) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); return inRange(keyArg(v), s); }
}
const keyRange = (lower, upper, lowerOpen, upperOpen) => brand(oCreate(IDBKeyRange.prototype), { range: true, lower, upper, lowerOpen, upperOpen });
idl(IDBKeyRange);
const WHOLE = { range: true, lower: null, upper: null, lowerOpen: true, upperOpen: true };
const aboveLower = (k, r) => { if (r.lower === null) return true; const c = compareKeys(k, r.lower); return c > 0 || (c === 0 && !r.lowerOpen); };
const belowUpper = (k, r) => { if (r.upper === null) return true; const c = compareKeys(k, r.upper); return c < 0 || (c === 0 && !r.upperOpen); };
const inRange = (k, r) => aboveLower(k, r) && belowUpper(k, r);
/** "Convert a value to a key range". */
function rangeArg(v, needed = false) {
  if (branded(v) && S(v).range) return S(v);
  if (v === undefined || v === null) return needed ? badKey() : WHOLE;
  const k = keyArg(v);
  return { range: true, lower: k, upper: k, lowerOpen: false, upperOpen: false };
}

// ---- key paths

const IDENTIFIER = /^[\p{ID_Start}$_][\p{ID_Continue}$‌‍]*$/u;
const goodPath = (p) => (typeof p === 'string' ? p === '' || p.split('.').every((x) => IDENTIFIER.test(x)) : p.length > 0 && p.every((x) => typeof x === 'string' && goodPath(x)));
/** (DOMString or sequence<DOMString>) */
const pathArg = (v) => (typeof v === 'object' && v !== null && typeof v[Symbol.iterator] === 'function' ? Array.from(v, str) : str(v));
const NOTHING = Symbol('no value');
/** "Evaluate a key path on a value" (a clone: only its own properties are read). */
function valueAt(v, path) {
  if (typeof path !== 'string') { const out = []; for (const p of path) { const x = valueAt(v, p); if (x === NOTHING) return NOTHING; append(out, x); } return out; }
  if (path === '') return v;
  for (const name of path.split('.')) {
    if (typeof v === 'string' && name === 'length') v = v.length;
    else if (Array.isArray(v) && name === 'length') v = v.length;
    else if (branded(v) && S(v).blob && (name === 'size' || name === 'type')) v = name === 'size' ? S(v).bytes.length : S(v).type;
    else if (branded(v) && S(v).blob && S(v).name !== undefined && (name === 'name' || name === 'lastModified')) v = name === 'name' ? S(v).name : S(v).modified;
    else if ((typeof v !== 'object' && typeof v !== 'function') || v === null || !Object.hasOwn(v, name)) return NOTHING;
    else { v = v[name]; if (v === undefined) return NOTHING; }
  }
  return v;
}
/** The key at a key path: undefined = there is no value, null = it is not a valid key. */
function keyAt(v, path, multi = false) {
  const x = valueAt(v, path);
  if (x === NOTHING) return undefined;
  if (!multi || !Array.isArray(x)) return toKey(x);
  const out = [];
  for (let i = 0; i < x.length; i++) { const k = Object.hasOwn(x, i) ? toKey(x[i]) : null; if (k !== null && !out.some((y) => compareKeys(k, y) === 0)) append(out, k); }
  return out;
}
const isObject = (v) => typeof v === 'object' && v !== null;
function canInject(v, path) {
  const names = path.split('.');
  names.pop();
  for (const n of names) { if (!isObject(v)) return false; if (!Object.hasOwn(v, n)) return true; v = v[n]; }
  return isObject(v);
}
function inject(v, path, key) {
  const names = path.split('.'), last = names.pop(), put = (o, n, value) => oDefine(o, n, { value, writable: true, enumerable: true, configurable: true });
  for (const n of names) { if (!Object.hasOwn(v, n)) put(v, n, {}); v = v[n]; }
  put(v, last, fromKey(key));
}

// ---- what is kept on the disk: the objects of a value as a list, written as JSON

const PLAIN_ERRORS = new Set(['EvalError', 'RangeError', 'ReferenceError', 'SyntaxError', 'TypeError', 'URIError']);
function packValue(value) {
  const nodes = [], known = new Map();
  const part = (v) => {
    switch (typeof v) {
      case 'string': case 'boolean': return v;
      case 'number': return Number.isFinite(v) && !Object.is(v, -0) ? v : { n: Object.is(v, -0) ? '-0' : `${v}` };
      case 'undefined': return { u: 1 };
      case 'bigint': return { i: `${v}` };
    }
    if (v === null) return null;
    let at = known.get(v);
    if (at === undefined) { at = nodes.length; known.set(v, at); nodes.push(null); nodes[at] = node(v); }
    return { o: at };
  };
  const members = (v) => { const out = []; for (const k of Object.keys(v)) out.push(k, part(v[k])); return out; };
  const node = (v) => {
    const tag = tagOf(v);
    if (branded(v)) {
      const s = S(v);
      if (s.blob) return ['Blob', s.bytes.toBase64(), s.type, s.name ?? null, s.modified ?? 0];
      if (s.fsHandle) return ['FileSystemHandle', s.kind, s.name, s.place.id, s.path];
      if (s.exception) return ['DOMException', s.message, s.name];
      if (s.cryptoKey) return ['CryptoKey', s.type, s.extractable, s.usages, JSON.stringify([s.algorithm, s.data], (k, v) => (v instanceof Uint8Array ? { bytes: v.toBase64() } : v))];
      return ['DOMRect', s.x, s.y, s.w, s.h];
    }
    switch (tag) {
      case '[object Array]': return ['Array', v.length, ...members(v)];
      case '[object Date]': return ['Date', part(+v)];
      case '[object RegExp]': return ['RegExp', v.source, v.flags];
      case '[object Boolean]': case '[object Number]': case '[object String]': case '[object BigInt]': return ['Box', part(v.valueOf())];
      case '[object Map]': { const out = ['Map']; for (const [k, x] of v) out.push(part(k), part(x)); return out; }
      case '[object Set]': { const out = ['Set']; for (const x of v) out.push(part(x)); return out; }
      case '[object ArrayBuffer]': return ['Buffer', new Uint8Array(v).toBase64()];
    }
    if (ArrayBuffer.isView(v)) return ['View', v[Symbol.toStringTag], part(v.buffer), v.byteOffset, v.length ?? v.byteLength];
    if (Error.isError(v)) return ['Error', v.name, v.message, Object.hasOwn(v, 'cause') ? [part(v.cause)] : null];
    return ['Object', ...members(v)];
  };
  return JSON.stringify([part(value), nodes]);
}
function unpackValue(text) {
  const [root, nodes] = JSON.parse(text), made = [];
  const part = (p) => {
    if (typeof p !== 'object' || p === null) return p;
    if (p.u) return undefined;
    if (p.n !== undefined) return +p.n;
    if (p.i !== undefined) return BigInt(p.i);
    return made[p.o] ?? make(p.o);
  };
  const members = (o, n, i) => { for (; i + 1 < n.length; i += 2) oDefine(o, n[i], { value: part(n[i + 1]), writable: true, enumerable: true, configurable: true }); return o; };
  const make = (at) => {
    const n = nodes[at], keep = (o) => (made[at] = o);
    switch (n[0]) {
      case 'FileSystemHandle': return keep(fsKit().fromParts(n[1], n[2], n[3], n[4]));
      case 'Blob': return keep(brand(oCreate((n[3] === null ? Blob : File).prototype), { blob: true, bytes: Uint8Array.fromBase64(n[1]), type: n[2], ...(n[3] === null ? {} : { name: n[3], modified: n[4] }) }));
      case 'DOMException': return keep(new DOMException(n[1], n[2]));
      case 'CryptoKey': { const [algorithm, data] = JSON.parse(n[4], (k, v) => (v?.bytes !== undefined ? Uint8Array.fromBase64(v.bytes) : v)); return keep(brand(oCreate(win.CryptoKey.prototype), { cryptoKey: true, type: n[1], extractable: n[2], usages: n[3], algorithm, data })); }
      case 'DOMRect': return keep(new DOMRect(n[1], n[2], n[3], n[4]));
      case 'Array': { const a = keep([]); a.length = n[1]; return members(a, n, 2); }
      case 'Date': return keep(new Date(part(n[1])));
      case 'RegExp': return keep(new RegExp(n[1], n[2]));
      case 'Box': return keep(Object(part(n[1])));
      case 'Map': { const m = keep(new Map()); for (let i = 1; i < n.length; i += 2) m.set(part(n[i]), part(n[i + 1])); return m; }
      case 'Set': { const m = keep(new Set()); for (let i = 1; i < n.length; i++) m.add(part(n[i])); return m; }
      case 'Buffer': return keep(Uint8Array.fromBase64(n[1]).buffer);
      case 'View': return keep(new win[n[1]](part(n[2]), n[3], n[4]));
      case 'Error': { const e = keep(new win[PLAIN_ERRORS.has(n[1]) ? n[1] : 'Error'](n[2])); if (n[3]) oDefine(e, 'cause', { value: part(n[3][0]), writable: true, configurable: true }); return e; }
      default: return members(keep({}), n, 1);
    }
  };
  return part(root);
}
const packKey = (k) => (k.t === BINARY_KEY ? [k.t, k.v.toBase64()] : k.t === ARRAY_KEY ? [k.t, k.v.map(packKey)] : [k.t, Number.isFinite(k.v) || k.t === STRING_KEY ? k.v : `${k.v}`]);
const unpackKey = ([t, v]) => ({ t, v: t === BINARY_KEY ? Uint8Array.fromBase64(v) : t === ARRAY_KEY ? v.map(unpackKey) : t === STRING_KEY ? v : +v });

const metaName = (name) => `m/${JSON.stringify(name)}`;
const recordsName = (name) => `r/${JSON.stringify(name)}/`;
const keepText = (origin, name, text) => hSetDatabase(origin, name, text === null ? null : utf8(text).buffer);

/** The databases of this site: { origin, kept, list: name → database }. */
function site(origin = storeKey()) {
  if (origin.startsWith('null:')) fail('SecurityError', 'This document has no databases');
  let a = (X.sites ??= new Map()).get(origin);
  if (!a) {
    const old = hDatabase(origin, 'm/');
    X.sites.set(origin, (a = { origin, kept: old !== null, list: new Map() }));
    for (let i = 0; old !== null && i + 1 < old.length; i += 2) {
      const m = JSON.parse(utf8Text(new Uint8Array(old[i + 1]))), db = newDatabase(a, m.name);
      db.version = m.version; db.lastId = m.lastId; db.loaded = false;
      for (const t of m.stores) db.stores.set(t.name, { ...newStore(t.id, t.name, t.path, t.next !== null), next: t.next === -1 ? Infinity : t.next ?? 1, indexes: new Map(t.indexes.map((x) => [x.name, { ...x, ready: true, records: [], deleted: false }])) });
    }
  }
  return a;
}
const newDatabase = (at, name) => { const db = { at, name, version: 0, stores: new Map(), lastId: 0, open: new Set(), work: [], busy: false, txs: [], loaded: true, waiter: null }; at.list.set(name, db); return db; };
const newStore = (id, name, path, auto) => ({ id, name, path, auto, next: 1, records: [], indexes: new Map(), leaving: [], deleted: false });
function loadRecords(db) {
  if (db.loaded) return;
  db.loaded = true;
  const prefix = recordsName(db.name), old = hDatabase(db.at.origin, prefix) ?? [], byId = new Map([...db.stores.values()].map((t) => [`${t.id}`, t]));
  for (let i = 0; i + 1 < old.length; i += 2) {
    const rest = old[i].slice(prefix.length), k = rest.indexOf('/'), t = byId.get(rest.slice(0, k));
    if (t) t.records.push({ k: unpackKey(JSON.parse(rest.slice(k + 1))), v: unpackValue(utf8Text(new Uint8Array(old[i + 1]))) });
  }
  for (const t of db.stores.values()) { t.records.sort((a, b) => compareKeys(a.k, b.k)); for (const x of t.indexes.values()) fillIndex(t, x); }
}
/** Gives the page engine what a committed transaction has changed. */
function keepChanges(tx) {
  const { db, dirty, shape } = tx;
  if (!db.at.kept) return;
  const { origin } = db.at, prefix = recordsName(db.name);
  for (const t of tx.dropped) hDropDatabase(origin, `${prefix}${t.id}/`);
  for (const [t, keys] of dirty) {
    if (t.deleted) continue;
    if (keys.all) hDropDatabase(origin, `${prefix}${t.id}/`);
    for (const [text, k] of keys.list) { const r = findRecord(t.records, k); keepText(origin, `${prefix}${t.id}/${text}`, r === null ? null : packValue(r.v)); }
  }
  if (shape) {
    const stores = [...db.stores.values()].map((t) => ({ id: t.id, name: t.name, path: t.path, next: t.auto ? (t.next === Infinity ? -1 : t.next) : null, indexes: [...t.indexes.values()].map((x) => ({ name: x.name, path: x.path, unique: x.unique, multi: x.multi })) }));
    keepText(origin, metaName(db.name), JSON.stringify({ name: db.name, version: db.version, lastId: db.lastId, stores }));
  }
}

// ---- records: sorted lists

/** How many records are before `k` (with `after`: before or at `k`). */
function place(list, k, after = false) {
  let lo = 0, hi = list.length;
  // Most records come at the end.
  if (hi > 0) { const c = compareKeys(list[hi - 1].k, k); if (c < 0 || (c === 0 && after)) return hi; }
  while (lo < hi) {
    const m = (lo + hi) >> 1, c = compareKeys(list[m].k, k);
    if (c < 0 || (c === 0 && after)) lo = m + 1; else hi = m;
  }
  return lo;
}
/** The same in an index, where records with the same key are in the order of their primary keys. */
function placeIn(list, k, p, after = false) {
  let lo = place(list, k), hi = place(list, k, true);
  while (lo < hi) {
    const m = (lo + hi) >> 1, c = compareKeys(list[m].p, p);
    if (c < 0 || (c === 0 && after)) lo = m + 1; else hi = m;
  }
  return lo;
}
function findRecord(list, k) { const i = place(list, k); return i < list.length && compareKeys(list[i].k, k) === 0 ? list[i] : null; }
/** [first, end) of the records in a range. */
const spanOf = (list, r) => [r.lower === null ? 0 : place(list, r.lower, r.lowerOpen), r.upper === null ? list.length : place(list, r.upper, !r.upperOpen)];
const indexKeys = (x, v) => { const k = keyAt(v, x.path, x.multi); return k === undefined || k === null ? [] : Array.isArray(k) ? k : [k]; };
function fillIndex(t, x) {
  for (const r of t.records) for (const k of indexKeys(x, r.v)) x.records.push({ k, p: r.k, r });
  x.records.sort((a, b) => compareKeys(a.k, b.k) || compareKeys(a.p, b.p));
}
/** The indexes that a change of the records has to follow: also those deleted by the script, until that takes place. */
const indexesOf = (t) => (t.leaving.length ? [...t.indexes.values(), ...t.leaving] : t.indexes.values());
/** Remembers for `keepChanges` which records of a store have changed (no key = all). */
function touched(tx, t, k) {
  if (!tx.db.at.kept) return;
  let d = tx.dirty.get(t);
  if (!d) tx.dirty.set(t, (d = { all: false, list: new Map() }));
  if (k === undefined) { d.all = true; d.list.clear(); } else d.list.set(JSON.stringify(packKey(k)), k);
}
function addRecord(tx, t, r) {
  const i = place(t.records, r.k), added = [];
  t.records.splice(i, 0, r);
  for (const x of indexesOf(t)) if (x.ready) for (const k of indexKeys(x, r.v)) { const e = { k, p: r.k, r }; x.records.splice(placeIn(x.records, k, r.k), 0, e); added.push([x, e]); }
  touched(tx, t, r.k);
  tx.undo.push(() => { t.records.splice(t.records.indexOf(r), 1); for (const [x, e] of added) { const at = x.records.indexOf(e); if (at >= 0) x.records.splice(at, 1); } });
}
function dropRecords(tx, t, from, end) {
  if (from >= end) return;
  const gone = t.records.slice(from, end), all = gone.length === t.records.length;
  if (all) touched(tx, t); else for (const r of gone) touched(tx, t, r.k);
  t.records = all ? [] : [...t.records.slice(0, from), ...t.records.slice(end)];
  const lists = [], set = gone.length > 8 ? new Set(gone) : null;
  for (const x of indexesOf(t)) {
    lists.push([x, x.records]);
    x.records = all ? [] : x.records.filter((e) => (set ? !set.has(e.r) : !gone.includes(e.r)));
  }
  tx.undo.push(() => { t.records = [...t.records.slice(0, from), ...gone, ...t.records.slice(from)]; for (const [x, l] of lists) x.records = l; });
}

// ---- requests

const newEvent = (C, type, init) => makeEvent(C, type, init);
class IDBVersionChangeEvent extends Event {
  constructor(type, init = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    super(type, init);
    const d = dict(init), s = S(this);
    s.oldVersion = d.oldVersion === undefined ? 0 : Math.trunc(+d.oldVersion) || 0;
    s.newVersion = d.newVersion === undefined || d.newVersion === null ? null : Math.trunc(+d.newVersion) || 0;
  }
  get oldVersion() { return S(this).oldVersion; }
  get newVersion() { return S(this).newVersion; }
}
idl(IDBVersionChangeEvent);
class IDBRequest extends EventTarget {
  constructor() { illegal(); }
  get result() { const s = S(this); if (!s.done) fail('InvalidStateError', 'The request is not finished'); return s.result; }
  get error() { const s = S(this); if (!s.done) fail('InvalidStateError', 'The request is not finished'); return s.error; }
  get source() { return S(this).source; }
  get transaction() { return S(this).tx?.self ?? null; }
  get readyState() { return S(this).done ? 'done' : 'pending'; }
}
handlerAccessors(IDBRequest.prototype, ['success', 'error']);
idl(IDBRequest);
class IDBOpenDBRequest extends IDBRequest { constructor() { illegal(); } }
handlerAccessors(IDBOpenDBRequest.prototype, ['blocked', 'upgradeneeded']);
idl(IDBOpenDBRequest);
function newRequest(source, tx, open = false) {
  const o = oCreate((open ? IDBOpenDBRequest : IDBRequest).prototype);
  return brand(o, { self: o, listeners: null, idb: 'request', source, tx, done: false, result: undefined, error: null, get eventParent() { return this.tx?.self ?? null; } });
}
/** Dispatches; true = a listener has thrown. */
function tell(s, event) {
  const before = X.listenerThrew;
  X.listenerThrew = false;
  const go = dispatch(s, s.self, event), threw = X.listenerThrew;
  X.listenerThrew = before;
  return { threw, go };
}
const soon = (f) => addTimer(() => { if (!S(win).dead) f(); }, 0, false, []);

// ---- transactions: states 'active', 'inactive', 'committing', 'finished'

class IDBTransaction extends EventTarget {
  constructor() { illegal(); }
  get objectStoreNames() { const s = S(this); return nameList(s.mode === 'versionchange' ? s.conn.names : [...s.scope.keys()]); }
  get mode() { return S(this).mode; }
  get durability() { return S(this).durability; }
  get db() { return S(this).conn.self; }
  get error() { return S(this).error; }
  objectStore(name) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), n = str(name);
    if (s.state === 'finished') fail('InvalidStateError', 'The transaction is over');
    const t = s.mode === 'versionchange' ? s.db.stores.get(n) : s.scope.get(n);
    if (!t) fail('NotFoundError', `There is no object store '${n}' here`);
    return storeHandle(s, t);
  }
  commit() { const s = S(this); if (s.state !== 'active') fail('InvalidStateError', 'The transaction is not active'); commit(s); }
  abort() { const s = S(this); if (s.state === 'committing' || s.state === 'finished') fail('InvalidStateError', 'The transaction is over'); abort(s, null); }
}
handlerAccessors(IDBTransaction.prototype, ['abort', 'complete', 'error']);
idl(IDBTransaction);
const needActive = (tx) => { if (tx.state !== 'active') fail('TransactionInactiveError', 'The transaction is not active'); };
function newTransaction(conn, mode, scope, durability) {
  const o = oCreate(IDBTransaction.prototype);
  const tx = brand(o, {
    self: o, listeners: null, idb: 'tx', conn, db: conn.db, mode, scope, durability, state: 'active', list: [], error: null, undo: [], dirty: new Map(), dropped: [], shape: false, handles: new Map(), request: null, planned: false, after: null, oldVersion: 0,
    eventParent: conn.self, work: () => planWork(tx),
  }) && S(o);
  conn.db.txs.push(tx);
  return tx;
}
/** A new transaction stays active until the script that made it, and its promise jobs, are over. */
function fresh(tx) { (X.freshTxs ??= []).push(() => { if (tx.state === 'active') { tx.state = 'inactive'; if (tx.list.length === 0) commit(tx); } }); }
const shares = (a, b) => { for (const t of a.scope.values()) for (const u of b.scope.values()) if (t === u) return true; return false; };
/** Has every older transaction that it must wait for ended? */
const mayRun = (tx) => { for (const o of tx.db.txs) { if (o === tx) return true; if ((o.mode !== 'readonly' || tx.mode !== 'readonly') && shares(o, tx)) return false; } return true; };
function planWork(tx) {
  if (tx.planned || tx.state === 'finished' || (tx.list.length === 0 && tx.state !== 'committing')) return;
  if (!mayRun(tx)) return;
  tx.planned = true;
  soon(() => { tx.planned = false; doWork(tx); });
}
/** Runs the first waiting request and tells the page about it; the last step of a commit, when there is none. */
function doWork(tx) {
  if (tx.state === 'finished') return;
  const job = tx.list[0];
  if (!job) { if (tx.state === 'committing') complete(tx); return; }
  const r = job.request, mark = tx.undo.length;
  let error = null, result;
  try { result = job.op(); } catch (x) {
    if (!branded(x) || !S(x).exception) { reportException(x); error = new DOMException('The operation failed', 'UnknownError'); } else error = x;
    undoTo(tx, mark);
  }
  if (error !== null && (tx.state === 'committing' || r === null)) { abort(tx, error); return; }
  tx.list.shift();
  if (r === null) { next(tx); return; }
  r.done = true; r.result = error === null ? result : undefined; r.error = error;
  const ok = error === null, event = newEvent(Event, ok ? 'success' : 'error', { bubbles: !ok, cancelable: !ok });
  const wasInactive = tx.state === 'inactive';
  if (wasInactive) tx.state = 'active';
  const { threw, go } = tell(r, event);
  if (tx.state === 'finished') return;
  if (wasInactive && tx.state === 'active') tx.state = 'inactive';
  if (tx.state === 'inactive') {
    if (threw) { abort(tx, new DOMException('A listener has thrown', 'AbortError')); return; }
    if (!ok && go) { abort(tx, error); return; }
  }
  next(tx);
}
function next(tx) { if (tx.list.length === 0 && tx.state === 'inactive') commit(tx); else planWork(tx); }
function undoTo(tx, mark) { while (tx.undo.length > mark) tx.undo.pop()(); }
function commit(tx) { tx.state = 'committing'; planWork(tx); }
/** Takes the transaction out; those that waited for it may begin. */
function finish(tx) {
  tx.state = 'finished';
  const { txs } = tx.db;
  txs.splice(txs.indexOf(tx), 1);
  for (const o of [...txs]) o.work();
  closeIfIdle(tx.conn);
}
function complete(tx) {
  keepChanges(tx);
  finish(tx);
  tx.undo = [];
  const open = tx.request;
  if (open) tx.conn.upgrade = null;
  tx.after?.(true);
  tell(tx, newEvent(Event, 'complete'));
  if (open) open.tx = null;
}
function abort(tx, error) {
  undoTo(tx, 0);
  if (error !== null) tx.error = error;
  const waiting = tx.list.splice(0);
  finish(tx);
  for (const { request: r } of waiting) {
    if (r === null) continue;
    soon(() => { r.done = true; r.result = undefined; r.error = new DOMException('The transaction was aborted', 'AbortError'); tell(r, newEvent(Event, 'error', { bubbles: true, cancelable: true })); });
  }
  soon(() => {
    const open = tx.request;
    if (open) tx.conn.upgrade = null;
    tell(tx, newEvent(Event, 'abort', { bubbles: true }));
    if (open) { open.tx = null; open.result = undefined; open.done = false; }
    tx.after?.(false);
  });
}
/** Puts an operation in the queue of a transaction. `request` null = work that the page does not see. */
function enqueue(tx, source, op, again = null) {
  const r = again ?? newRequest(source, tx), s = branded(r) ? S(r) : r;
  s.done = false;
  tx.list.push({ request: s, op });
  tx.work();
  return s.self;
}

// ---- object stores and indexes

/** The names, sorted by code unit. */
const nameList = (names) => makeList(DOMStringList.prototype, stringListHandler, { items: [...names].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)) });

function storeHandle(tx, t) {
  let o = tx.handles.get(t);
  if (!o) { o = brand(oCreate(IDBObjectStore.prototype), { idb: 'store', tx, t, name: t.name, isStore: true, gone: () => t.deleted }); tx.handles.set(t, o); }
  return o;
}
function indexHandle(store, x) {
  const { tx } = store;
  let o = tx.handles.get(x);
  if (!o) { o = brand(oCreate(IDBIndex.prototype), { idb: 'index', tx, t: x, name: x.name, store, isStore: false, gone: () => x.deleted || store.t.deleted }); tx.handles.set(x, o); }
  return o;
}
/** The state of a store or an index that may be read now. */
function usable(o) {
  const s = S(o);
  if (s.gone()) fail('InvalidStateError', 'It was deleted');
  needActive(s.tx);
  return s;
}
function writable(o) { const s = usable(o); if (s.tx.mode === 'readonly') fail('ReadOnlyError', 'The transaction is for reading only'); return s; }
/** The state, when the shape of the database may change now. */
function changeable(s, message) {
  if (s.tx.mode !== 'versionchange' || s.gone()) fail('InvalidStateError', message);
  needActive(s.tx);
  return s;
}
/** What scripts get: a new copy each time. */
const cloneOut = (v) => structuredClone(v);
const pathOut = (s) => (typeof s.t.path === 'string' || s.t.path === null ? s.t.path : (s.pathValue ??= s.t.path.slice()));

/** IDBObjectStore.put / add, IDBCursor.update */
function putRecord(s, value, key, noOverwrite, self, checked = false) {
  const { t, tx } = s;
  if (!checked) {
    if (t.path !== null && key !== undefined) fail('DataError', 'The key is inside the value');
    if (t.path === null && !t.auto && key === undefined) fail('DataError', 'A key is needed');
  }
  let k = key === undefined ? undefined : checked ? key : keyArg(key);
  const v = cloneIn(tx, value);
  if (t.path !== null && !checked) {
    k = keyAt(v, t.path);
    if (k === null) badKey();
    if (k === undefined && (!t.auto || !canInject(v, t.path))) fail('DataError', 'The value has no key at the key path');
  }
  return enqueue(tx, self, () => {
    let at = k;
    if (t.auto) {
      const old = t.next;
      if (at === undefined) {
        if (old > MAX_GENERATED) fail('ConstraintError', 'There are no more generated keys');
        at = { t: NUMBER_KEY, v: old };
        t.next = old + 1;
        if (t.path !== null) inject(v, t.path, at);
      } else if (at.t === NUMBER_KEY && Math.floor(at.v) >= old) t.next = at.v >= MAX_GENERATED ? Infinity : Math.floor(at.v) + 1;
      if (t.next !== old) { tx.shape = true; tx.undo.push(() => { t.next = old; }); }
    }
    const i = place(t.records, at), there = i < t.records.length && compareKeys(t.records[i].k, at) === 0;
    if (there && noOverwrite) fail('ConstraintError', 'The key is already there');
    if (there) dropRecords(tx, t, i, i + 1);
    for (const x of indexesOf(t)) if (x.unique && x.ready) for (const n of indexKeys(x, v)) if (findRecord(x.records, n)) fail('ConstraintError', `The index '${x.name}' already has this key`);
    addRecord(tx, t, { k: at, v });
    return fromKey(at);
  });
}
/** Clones a value to be stored; the transaction cannot be used by the getters that run meanwhile. */
function cloneIn(tx, value) {
  tx.state = 'inactive';
  try { return structuredClone(value, true); } finally { if (tx.state === 'inactive') tx.state = 'active'; }
}

const DIRECTIONS = ['next', 'nextunique', 'prev', 'prevunique'];
/** Reading members shared by object stores and indexes. */
class Readable {
  get(query) { if (arguments.length < 1) few(1, arguments.length); const s = usable(this), r = rangeArg(query, true); return enqueue(s.tx, this, () => { const e = firstIn(s, r); return e ? cloneOut((e.r ?? e).v) : undefined; }); }
  getKey(query) { if (arguments.length < 1) few(1, arguments.length); const s = usable(this), r = rangeArg(query, true); return enqueue(s.tx, this, () => { const e = firstIn(s, r); return e ? fromKey(e.p ?? e.k) : undefined; }); }
  getAll(query = undefined, count = undefined) { return getMany(this, query, count, (e) => cloneOut((e.r ?? e).v)); }
  getAllKeys(query = undefined, count = undefined) { return getMany(this, query, count, (e) => fromKey(e.p ?? e.k)); }
  getAllRecords(options = undefined) {
    const d = dict(options);
    return getMany(this, { query: d.query, count: d.count, direction: d.direction }, undefined, (e) => brand(oCreate(IDBRecord.prototype), { key: fromKey(e.k), primaryKey: fromKey(e.p ?? e.k), value: cloneOut((e.r ?? e).v) }));
  }
  count(query = undefined) { const s = usable(this), r = rangeArg(query); return enqueue(s.tx, this, () => { const [a, b] = spanOf(s.t.records, r); return Math.max(0, b - a); }); }
  openCursor(query = undefined, direction = 'next') { return openCursor(this, query, direction, true); }
  openKeyCursor(query = undefined, direction = 'next') { return openCursor(this, query, direction, false); }
}
const firstIn = (s, r) => { const [a, b] = spanOf(s.t.records, r); return a < b ? s.t.records[a] : null; };
/** Could this value be a key or a range? (Anything else is a dictionary of options.) */
const looksLikeQuery = (v) => v !== undefined && v !== null && ((branded(v) && S(v).range) || typeof v !== 'object' || Array.isArray(v) || isDate(v) || isBuffer(v) || ArrayBuffer.isView(v));
function getMany(o, query, count, make) {
  let direction = 'next', n = count === undefined ? 0 : enforce(count, 4294967295);
  if (query !== undefined && query !== null && !looksLikeQuery(query)) {
    const d = query;
    n = d.count === undefined ? 0 : enforce(d.count, 4294967295);
    if (d.direction !== undefined) direction = oneOf(d.direction, DIRECTIONS, 'direction');
    query = d.query;
  }
  const s = usable(o), r = rangeArg(query);
  return enqueue(s.tx, o, () => {
    const [a, b] = spanOf(s.t.records, r), l = s.t.records, out = [], max = n || Infinity, unique = direction.endsWith('unique');
    if (direction.startsWith('next')) {
      for (let i = a; i < b && out.length < max; i++) if (!unique || i === a || compareKeys(l[i - 1].k, l[i].k) !== 0) out.push(l[i]);
    } else for (let i = b - 1; i >= a && out.length < max; i--) if (!unique || i === a || compareKeys(l[i - 1].k, l[i].k) !== 0) out.push(l[i]);
    return out.map(make);
  });
}
class IDBRecord {
  constructor() { illegal(); }
  get key() { return S(this).key; }
  get primaryKey() { return S(this).primaryKey; }
  get value() { return S(this).value; }
}
idl(IDBRecord);

class IDBObjectStore {
  constructor() { illegal(); }
  get name() { return S(this).name; }
  set name(v) {
    const n = str(v), s = changeable(S(this), 'The store cannot be renamed now'), { tx, t } = s, { stores } = tx.db, old = t.name;
    if (n === old) return;
    if (stores.has(n)) fail('ConstraintError', `There is already a store '${n}'`);
    const names = tx.conn.names;
    const put = (a, b) => { stores.delete(a); stores.set(b, t); t.name = b; };
    put(old, n);
    s.name = n;
    tx.conn.names = names.map((x) => (x === old ? n : x));
    tx.shape = true;
    tx.undo.push(() => { put(n, old); if (t.madeIn !== tx) s.name = old; tx.conn.names = names; });
  }
  get keyPath() { return pathOut(S(this)); }
  get indexNames() { return nameList(S(this).t.indexes.keys()); }
  get transaction() { return S(this).tx.self; }
  get autoIncrement() { return S(this).t.auto; }
  put(value, key = undefined) { if (arguments.length < 1) few(1, arguments.length); return putRecord(writable(this), value, key, false, this); }
  add(value, key = undefined) { if (arguments.length < 1) few(1, arguments.length); return putRecord(writable(this), value, key, true, this); }
  delete(query) { if (arguments.length < 1) few(1, arguments.length); const s = writable(this), r = rangeArg(query, true); return enqueue(s.tx, this, () => { dropRecords(s.tx, s.t, ...spanOf(s.t.records, r)); }); }
  clear() { const s = writable(this); return enqueue(s.tx, this, () => { dropRecords(s.tx, s.t, 0, s.t.records.length); }); }
  index(name) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), n = str(name);
    if (s.gone() || s.tx.state === 'finished') fail('InvalidStateError', 'The transaction is over or the store was deleted');
    const x = s.t.indexes.get(n);
    if (!x) fail('NotFoundError', `There is no index '${n}'`);
    return indexHandle(s, x);
  }
  createIndex(name, keyPath, options = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    const n = str(name), path = pathArg(keyPath), d = dict(options), multi = !!d.multiEntry, unique = !!d.unique;
    const s = changeable(S(this), 'Indexes cannot be made now'), { t, tx } = s;
    if (t.indexes.has(n)) fail('ConstraintError', `There is already an index '${n}'`);
    if (!goodPath(path)) fail('SyntaxError', 'The key path is not valid');
    if (multi && typeof path !== 'string') fail('InvalidAccessError', 'multiEntry needs a single key path');
    const x = { name: n, path, unique, multi, records: [], deleted: false, ready: false, madeIn: tx };
    t.indexes.set(n, x);
    tx.shape = true;
    tx.undo.push(() => { t.indexes.delete(x.name); x.deleted = true; });
    tx.list.push({ request: null, op: () => {
      fillIndex(t, x);
      x.ready = true;
      if (unique) for (let i = 1; i < x.records.length; i++) if (compareKeys(x.records[i - 1].k, x.records[i].k) === 0) fail('ConstraintError', 'Two records have the same key');
    } });
    tx.work();
    return indexHandle(s, x);
  }
  deleteIndex(name) {
    if (arguments.length < 1) few(1, arguments.length);
    const n = str(name), s = changeable(S(this), 'Indexes cannot be deleted now'), { t, tx } = s, x = t.indexes.get(n);
    if (!x) fail('NotFoundError', `There is no index '${n}'`);
    t.indexes.delete(n);
    x.deleted = true;
    if (tx.list.length) { t.leaving.push(x); tx.list.push({ request: null, op: () => { t.leaving.splice(t.leaving.indexOf(x), 1); } }); }
    tx.shape = true;
    tx.undo.push(() => { x.deleted = false; t.leaving = []; t.indexes.set(x.name, x); if (x.ready) { x.records = []; fillIndex(t, x); } });
  }
}
class IDBIndex {
  constructor() { illegal(); }
  get name() { return S(this).name; }
  set name(v) {
    const n = str(v), s = changeable(S(this), 'The index cannot be renamed now'), { tx, t: x } = s, { indexes } = s.store.t, old = x.name;
    if (n === old) return;
    if (indexes.has(n)) fail('ConstraintError', `There is already an index '${n}'`);
    const put = (a, b) => { indexes.delete(a); indexes.set(b, x); x.name = b; };
    put(old, n);
    s.name = n;
    tx.shape = true;
    tx.undo.push(() => { put(n, old); if (x.madeIn !== tx) s.name = old; });
  }
  get objectStore() { const s = S(this); return storeHandle(s.tx, s.store.t); }
  get keyPath() { return pathOut(S(this)); }
  get multiEntry() { return S(this).t.multi; }
  get unique() { return S(this).t.unique; }
}
for (const C of [IDBObjectStore, IDBIndex]) for (const k of oNames(Readable.prototype)) if (k !== 'constructor') {
  // Every interface has functions of its own.
  const f = Readable.prototype[k], own = { [k](...a) { return rApply(f, this, a); } }[k];
  oDefine(own, 'length', { value: f.length, configurable: true });
  oDefine(C.prototype, k, { value: own, writable: true, configurable: true });
}
idl(IDBObjectStore);
idl(IDBIndex);

// ---- cursors

class IDBCursor {
  constructor() { illegal(); }
  get source() { return S(this).source; }
  get direction() { return S(this).direction; }
  get key() { return S(this).key; }
  get primaryKey() { return S(this).primaryKey; }
  get request() { return S(this).request.self; }
  advance(count) {
    if (arguments.length < 1) few(1, arguments.length);
    const n = enforce(count, 4294967295), s = S(this);
    if (n === 0) throw new TypeError('The count cannot be 0');
    movable(s);
    move(s, n);
  }
  continue(key = undefined) {
    const s = S(this);
    movable(s);
    let k;
    if (key !== undefined) { k = keyArg(key); const c = compareKeys(k, s.at); if (s.direction.startsWith('next') ? c <= 0 : c >= 0) fail('DataError', 'The key is behind the cursor'); }
    move(s, 1, k);
  }
  continuePrimaryKey(key, primaryKey) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this), o = S(s.source), forward = s.direction === 'next';
    needActive(o.tx);
    if (o.gone()) fail('InvalidStateError', 'It was deleted');
    if (o.isStore || (!forward && s.direction !== 'prev')) fail('InvalidAccessError', 'Only for indexes, with the direction next or prev');
    if (!s.ready) fail('InvalidStateError', 'The cursor is moving or at the end');
    const k = keyArg(key), p = keyArg(primaryKey), c = compareKeys(k, s.at), d = compareKeys(p, s.atPrimary);
    if (forward ? c < 0 || (c === 0 && d <= 0) : c > 0 || (c === 0 && d >= 0)) fail('DataError', 'The key is behind the cursor');
    move(s, 1, k, p);
  }
  update(value) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), o = S(s.source), store = changingCursor(s, o), { t, tx } = store;
    const v = cloneIn(tx, value);
    if (t.path !== null) { const k = keyAt(v, t.path); if (!k || compareKeys(k, s.atPrimary) !== 0) fail('DataError', 'The key cannot change'); }
    return putRecord(store, v, s.atPrimary, false, this, true);
  }
  delete() { const s = S(this), o = S(s.source), { t, tx } = changingCursor(s, o), k = s.atPrimary; return enqueue(tx, this, () => { const i = place(t.records, k); if (i < t.records.length && compareKeys(t.records[i].k, k) === 0) dropRecords(tx, t, i, i + 1); }); }
}
idl(IDBCursor);
class IDBCursorWithValue extends IDBCursor { constructor() { illegal(); } get value() { return S(this).value; } }
idl(IDBCursorWithValue);
function movable(s) {
  const o = S(s.source);
  needActive(o.tx);
  if (o.gone()) fail('InvalidStateError', 'It was deleted');
  if (!s.ready) fail('InvalidStateError', 'The cursor is moving or at the end');
}
/** The store whose records the cursor may change. */
function changingCursor(s, o) {
  needActive(o.tx);
  if (o.tx.mode === 'readonly') fail('ReadOnlyError', 'The transaction is for reading only');
  if (o.gone()) fail('InvalidStateError', 'It was deleted');
  if (!s.ready) fail('InvalidStateError', 'The cursor is moving or at the end');
  if (!s.withValue) fail('InvalidStateError', 'The cursor has only keys');
  return o.isStore ? o : o.store;
}
function openCursor(o, query, direction, withValue) {
  const dir = oneOf(direction, DIRECTIONS, 'direction'), s = usable(o), range = rangeArg(query);
  const self = oCreate((withValue ? IDBCursorWithValue : IDBCursor).prototype);
  const c = brand(self, { self, idb: 'cursor', source: o, direction: dir, range, withValue, at: null, atPrimary: null, key: undefined, primaryKey: undefined, value: undefined, ready: false, request: null }) && S(self);
  const r = enqueue(s.tx, o, () => step(c, 1));
  c.request = S(r);
  return r;
}
function move(c, count, key, primary) {
  c.ready = false;
  enqueue(S(c.source).tx, null, () => step(c, count, key, primary), c.request);
}
/** "Iterate a cursor": null = there are no more records. */
function step(c, count, key, primary) {
  const o = S(c.source), l = o.t.records, forward = c.direction.startsWith('next'), unique = c.direction.endsWith('unique');
  const [from, end] = spanOf(l, c.range);
  let at = null, { at: pos, atPrimary: posPrimary } = c;
  for (let n = 0; n < count; n++) {
    let i;
    if (forward) {
      i = from;
      if (key !== undefined) i = Math.max(i, primary !== undefined && !o.isStore ? placeIn(l, key, primary) : place(l, key));
      if (pos !== null) i = Math.max(i, o.isStore || unique ? place(l, pos, true) : placeIn(l, pos, posPrimary, true));
      at = i < end ? l[i] : null;
    } else {
      i = end;
      if (key !== undefined) i = Math.min(i, primary !== undefined && !o.isStore ? placeIn(l, key, primary, true) : place(l, key, true));
      if (pos !== null) i = Math.min(i, o.isStore || unique ? place(l, pos) : placeIn(l, pos, posPrimary));
      at = i > from ? l[unique ? Math.max(from, place(l, l[i - 1].k)) : i - 1] : null;
    }
    if (at === null) break;
    pos = at.k; posPrimary = at.p ?? at.k;
  }
  if (at === null) { c.key = undefined; c.primaryKey = undefined; c.value = undefined; return null; }
  c.at = pos; c.atPrimary = posPrimary;
  c.key = fromKey(pos); c.primaryKey = fromKey(posPrimary);
  if (c.withValue) c.value = cloneOut((at.r ?? at).v);
  c.ready = true;
  return c.self;
}

// ---- connections

class IDBDatabase extends EventTarget {
  constructor() { illegal(); }
  get name() { return S(this).db.name; }
  get version() { return S(this).version; }
  get objectStoreNames() { return nameList(S(this).names); }
  transaction(names, mode = 'readonly', options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const list = [...new Set([pathArg(names)].flat())], how = oneOf(mode, ['readonly', 'readwrite', 'versionchange'], 'mode'), d = dict(options), durability = d.durability === undefined ? 'default' : oneOf(d.durability, ['default', 'strict', 'relaxed'], 'durability'), s = S(this);
    if (s.upgrade || s.closing) fail('InvalidStateError', 'The connection is closed or the database is being upgraded');
    const scope = new Map();
    for (const n of list) { const t = s.db.stores.get(n); if (!t) fail('NotFoundError', `There is no object store '${n}'`); scope.set(n, t); }
    if (list.length === 0) fail('InvalidAccessError', 'No object store was given');
    if (how === 'versionchange') throw new TypeError("The mode is 'readonly' or 'readwrite'");
    const tx = newTransaction(s, how, scope, durability);
    fresh(tx);
    return tx.self;
  }
  close() { closeConnection(S(this)); }
  createObjectStore(name, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const n = str(name), d = dict(options), auto = !!d.autoIncrement, path = d.keyPath === undefined || d.keyPath === null ? null : pathArg(d.keyPath), s = S(this), tx = upgradeOf(s);
    if (path !== null && !goodPath(path)) fail('SyntaxError', 'The key path is not valid');
    if (s.db.stores.has(n)) fail('ConstraintError', `There is already a store '${n}'`);
    if (auto && (path === '' || (path !== null && typeof path !== 'string'))) fail('InvalidAccessError', 'Generated keys need a simple key path');
    const t = newStore(++s.db.lastId, n, path, auto), { names } = s;
    t.madeIn = tx;
    s.db.stores.set(n, t);
    tx.scope.set(t, t);
    s.names = [...names, n];
    tx.shape = true;
    tx.undo.push(() => { s.db.stores.delete(t.name); t.deleted = true; s.names = names; });
    return storeHandle(tx, t);
  }
  deleteObjectStore(name) {
    if (arguments.length < 1) few(1, arguments.length);
    const n = str(name), s = S(this), tx = upgradeOf(s), t = s.db.stores.get(n), { names } = s;
    if (!t) fail('NotFoundError', `There is no object store '${n}'`);
    s.db.stores.delete(n);
    const indexes = new Map(t.indexes);
    t.deleted = true;
    for (const x of indexes.values()) x.deleted = true;
    t.indexes.clear();
    s.names = names.filter((x) => x !== n);
    tx.shape = true;
    tx.dropped.push(t);
    tx.undo.push(() => { s.db.stores.set(t.name, t); t.deleted = false; for (const [k, x] of indexes) { x.deleted = false; t.indexes.set(k, x); } s.names = names; });
  }
}
handlerAccessors(IDBDatabase.prototype, ['abort', 'close', 'error', 'versionchange']);
idl(IDBDatabase);
function upgradeOf(s) {
  if (!s.upgrade) fail('InvalidStateError', 'The database is not being upgraded');
  needActive(s.upgrade);
  return s.upgrade;
}
function closeConnection(s) { s.closing = true; closeIfIdle(s); }
/** A connection is closed when its transactions are over; somebody may wait for that. */
function closeIfIdle(s) {
  if (!s.closing || s.db.txs.some((t) => t.conn === s)) return;
  if (s.db.open.delete(s)) { S(win).talks--; s.db.waiter?.(); }
}

/** The next request to open or delete the database `db` (one at a time). */
function nextWork(db) { const w = db.work[0]; if (w && !db.busy) { db.busy = true; w(); } }
function workDone(db) {
  db.busy = false;
  db.work.shift();
  if (db.version === 0 && db.open.size === 0 && db.work.length === 0) db.at.list.delete(db.name);
  nextWork(db);
}
function queueWork(db, f) { db.work.push(() => soon(f)); nextWork(db); }
/** Asks the other connections to close, then waits until they do. */
function whenAlone(db, oldVersion, newVersion, request, then) {
  const others = [...db.open];
  for (const c of others) if (!c.closing) c.ask(oldVersion, newVersion);
  soon(() => {
    if (db.open.size === 0) { then(); return; }
    tell(request, newEvent(IDBVersionChangeEvent, 'blocked', { oldVersion, newVersion }));
    const check = () => { if (db.open.size === 0) { db.waiter = null; soon(then); } };
    db.waiter = check;
    check();
  });
}
const databaseNamed = (at, name) => at.list.get(name) ?? newDatabase(at, name);

class IDBFactory {
  constructor() { illegal(); }
  open(name, version = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const { key } = S(this), n = str(name), v = version === undefined ? undefined : enforce(version, Number.MAX_SAFE_INTEGER);
    if (v === 0) throw new TypeError('The version cannot be 0');
    const at = site(key), r = S(newRequest(null, null, true)), db = databaseNamed(at, n);
    queueWork(db, () => openDatabase(db, v, r));
    return r.self;
  }
  deleteDatabase(name) {
    if (arguments.length < 1) few(1, arguments.length);
    const { key } = S(this), n = str(name), at = site(key), r = S(newRequest(null, null, true)), db = databaseNamed(at, n);
    queueWork(db, () => {
      const old = db.version;
      whenAlone(db, old, null, r, () => {
        db.version = 0; db.stores = new Map(); db.lastId = 0; db.loaded = true;
        if (at.kept) { hDropDatabase(at.origin, recordsName(n)); hSetDatabase(at.origin, metaName(n), null); }
        r.done = true;
        tell(r, newEvent(IDBVersionChangeEvent, 'success', { oldVersion: old, newVersion: null }));
        workDone(db);
      });
    });
    return r.self;
  }
  async databases() {
    const at = site(S(this).key);
    await new Promise((go) => soon(go));
    return [...at.list.values()].map((d) => ({ name: d.name, version: d.upgrading ? d.before : d.version })).filter((d) => d.version > 0);
  }
  cmp(a, b) { if (arguments.length < 2) few(2, arguments.length); S(this); return compareKeys(keyArg(a), keyArg(b)); }
}
idl(IDBFactory);
function openDatabase(db, wanted, r) {
  const refuse = (error) => { r.done = true; r.result = undefined; r.error = error; tell(r, newEvent(Event, 'error', { bubbles: true, cancelable: true })); workDone(db); };
  const version = wanted ?? (db.version || 1);
  if (db.version > version) { refuse(new DOMException('The database has a newer version', 'VersionError')); return; }
  loadRecords(db);
  const self = oCreate(IDBDatabase.prototype);
  const c = brand(self, {
    self, listeners: null, idb: 'db', db, version, names: [...db.stores.keys()], closing: false, upgrade: null,
    ask(oldVersion, newVersion) { soon(() => { if (!c.closing) tell(c, newEvent(IDBVersionChangeEvent, 'versionchange', { oldVersion, newVersion })); }); },
  }) && S(self);
  connections.add(c);
  const ready = () => { r.done = true; r.result = self; r.error = null; tell(r, newEvent(Event, 'success')); workDone(db); };
  if (db.version === version) { S(win).talks = (S(win).talks ?? 0) + 1; db.open.add(c); ready(); return; }
  const old = db.version;
  whenAlone(db, old, version, r, () => {
    S(win).talks = (S(win).talks ?? 0) + 1;
    db.open.add(c);
    db.upgrading = true; db.before = old;
    const tx = newTransaction(c, 'versionchange', new Map([...db.stores.values()].map((t) => [t, t])), 'default');
    c.upgrade = tx; tx.request = r; tx.shape = true;
    db.version = version;
    tx.undo.push(() => { db.version = old; c.version = old; });
    r.done = true; r.result = self; r.tx = tx;
    const unfinished = () => new DOMException('The upgrade was not finished', 'AbortError');
    tx.after = (ok) => {
      db.upgrading = false;
      if (ok) { soon(() => { if (c.closing) refuse(unfinished()); else ready(); }); return; }
      closeConnection(c);
      soon(() => refuse(unfinished()));
    };
    const { threw } = tell(r, newEvent(IDBVersionChangeEvent, 'upgradeneeded', { oldVersion: old, newVersion: version }));
    if (tx.state !== 'active') return;
    tx.state = 'inactive';
    if (threw) abort(tx, new DOMException('A listener has thrown', 'AbortError')); else next(tx);
  });
}
/** The connections of this window: they end with it, without events. */
const connections = new Set();
S(win).ending.add(() => {
  for (const c of connections) {
    for (const tx of [...c.db.txs]) if (tx.conn === c) { undoTo(tx, 0); tx.list.length = 0; finish(tx); }
    if (c.upgrade) { c.db.upgrading = false; c.db.busy = false; c.db.work.shift(); }
    closeConnection(c);
    nextWork(c.db);
  }
});
{
  const factory = brand(oCreate(IDBFactory.prototype), {});
  oDefine(win, 'indexedDB', { get: () => factory, set: undefined, enumerable: true, configurable: true });
}
});
