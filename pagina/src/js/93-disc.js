// Files and folders (WHATWG File System): the site's own folder (`navigator.storage.getDirectory()`, kept like `indexedDB`)
// and, when the host has a disk (`Pagina::has_disk`), the person's own files through the system's Open / Save / Folder
// windows (WICG File System Access: `showOpenFilePicker`, `showSaveFilePicker`, `showDirectoryPicker`).
// A handle is a place: (where, path). What is there is looked up every time, as the standard asks.

let fsParts = null;
const fsKit = () => (fsParts ??= makeFsKit());
// (Made at once: the IDL tests look for plain values, not getters, on the window.)
if (secureOnly && !frame?.worker) fsKit();
if (secureOnly && !frame?.worker && hDisk(0)) {
  for (const k of ['showOpenFilePicker', 'showSaveFilePicker', 'showDirectoryPicker']) {
    oDefine(win, k, { value: { [k](options = undefined) { return fsKit()[k](options); } }[k], writable: true, enumerable: true, configurable: true });
  }
}
/** The root of the site's own folder (for StorageManager.getDirectory). */
const siteFolder = () => fsKit().siteRoot();

function makeFsKit() {
const FILE = 'file', DIRECTORY = 'directory';
const AsyncIteratorPrototype = oGetProto(oGetProto((async function* () {}).prototype));

// ---- where the files are: the site's folder (in memory, kept through the host's database) and the host's disk

const keyOf = (path, dir) => `o/${path.map(encodeURIComponent).join('/')}${dir ? '/' : ''}`;
function siteStore(origin) {
  X.siteFolders ??= new Map();
  let st = X.siteFolders.get(origin);
  if (st) return st;
  const root = { dir: true, kids: new Map() };
  st = { origin, root, number: X.siteFolders.size + 1 };
  // What was kept before: the folders end with '/'.
  for (const [k, v] of (hDatabase(origin, 'o/') ?? []).map((x, i, l) => (i % 2 === 0 ? [x, l[i + 1]] : null)).filter(Boolean)) {
    const dir = k.endsWith('/'), names = k.slice(2, dir ? -1 : undefined).split('/').map(decodeURIComponent);
    let at = root;
    for (let i = 0; i < names.length; i++) {
      const last = i === names.length - 1;
      let n = at.kids.get(names[i]);
      if (!n) { n = last && !dir ? { dir: false, bytes: new Uint8Array(v), modified: Math.floor(hNow()) } : { dir: true, kids: new Map() }; at.kids.set(names[i], n); }
      if (!n.dir) break;
      at = n;
    }
  }
  X.siteFolders.set(origin, st);
  return st;
}
/** The site's folder: the same methods as the disk's, on the nodes kept here. */
function memoryPlace(st) {
  const node = (path) => { let n = st.root; for (const p of path) { if (!n.dir) return null; n = n.kids.get(p); if (!n) return null; } return n; };
  const keep = (path, n) => { hSetDatabase(st.origin, keyOf(path, n.dir), n.dir ? new ArrayBuffer(0) : n.bytes.slice().buffer); };
  const forget = (path, n) => { if (n.dir) { hDropDatabase(st.origin, keyOf(path, true)); } else hSetDatabase(st.origin, keyOf(path, false), null); };
  const keepAll = (path, n) => { keep(path, n); if (n.dir) for (const [k, c] of n.kids) keepAll([...path, k], c); };
  return {
    id: `site:${st.origin}`,
    kind: (path) => { const n = node(path); return n === null ? null : n.dir ? DIRECTORY : FILE; },
    list: (path) => { const n = node(path); return n?.dir ? [...n.kids].map(([k, c]) => [k, c.dir]) : null; },
    read: (path) => { const n = node(path); return n && !n.dir ? { bytes: n.bytes, modified: n.modified } : null; },
    write: (path, bytes) => { const n = node(path); if (!n || n.dir) return false; n.bytes = bytes; n.modified = Math.floor(hNow()); keep(path, n); return true; },
    make: (path, dir) => { const up = node(path.slice(0, -1)); if (!up?.dir) return false; const n = dir ? { dir: true, kids: new Map() } : { dir: false, bytes: new Uint8Array(0), modified: Math.floor(hNow()) }; up.kids.set(path.at(-1), n); keep(path, n); return true; },
    remove: (path) => {
      if (path.length === 0) { st.root.kids.clear(); hDropDatabase(st.origin, 'o/'); return true; }
      const up = node(path.slice(0, -1)), n = up?.dir ? up.kids.get(path.at(-1)) : null; if (!n) return false; up.kids.delete(path.at(-1)); forget(path, n); return true; },
    rename: (from, to) => {
      const a = node(from.slice(0, -1)), b = node(to.slice(0, -1)), n = a?.dir ? a.kids.get(from.at(-1)) : null;
      if (!n || !b?.dir) return false;
      a.kids.delete(from.at(-1)); forget(from, n); b.kids.set(to.at(-1), n); keepAll(to, n); return true;
    },
    unique: (path) => { const n = node(path); if (n === null) return null; return (n.unique ??= crypto.randomUUID()); },
  };
}
/** The host's disk: a path is the host's own, cut at '/'. */
function diskPlace() {
  const at = (path) => path.join('/');
  return {
    id: 'disk:',
    kind: (path) => [null, FILE, DIRECTORY][hDisk(2, at(path))] ?? null,
    list: (path) => { const l = hDisk(3, at(path)); if (l === null) return null; const out = []; for (let i = 0; i + 1 < l.length; i += 2) out.push([l[i], l[i + 1]]); return out; },
    read: (path) => { const r = hDisk(4, at(path)); return r === null ? null : { bytes: new Uint8Array(r[0]), modified: r[1] }; },
    write: (path, bytes) => hDisk(5, at(path), bytes.slice().buffer),
    make: (path, dir) => hDisk(6, at(path), dir),
    remove: (path, recursive) => hDisk(7, at(path), recursive),
    rename: (from, to) => hDisk(8, at(from), at(to)),
    unique: (path) => (hDisk(2, at(path)) ? `disk:${at(path)}` : null),
  };
}
const places = new Map();
const placeOf = (id, make) => { let p = places.get(id); if (!p) { p = make(); places.set(id, p); } return p; };

// ---- what is held open: a file written to with `exclusive` holds it alone; `siloed` writers share it

X.fsLocks ??= new Map();
const lockKey = (h) => `${h.place.id}\0${h.path.join('\0')}`;
function takeLock(h, mode) {
  const k = lockKey(h), l = X.fsLocks.get(k) ?? { mode: null, n: 0 };
  if (l.n > 0 && (mode === 'exclusive' || l.mode === 'exclusive')) fail('NoModificationAllowedError', 'The file is held open by another writer');
  l.mode = mode; l.n++; X.fsLocks.set(k, l);
  return () => { l.n--; if (l.n === 0) X.fsLocks.delete(k); };
}
const isHeld = (h) => { const pre = lockKey(h); for (const k of X.fsLocks.keys()) if (k === pre || k.startsWith(`${pre}\0`)) return true; return false; };

// ---- the handles

const validName = (name) => name !== '' && name !== '.' && name !== '..' && !name.includes('/') && !name.includes('\\');
const nameArg = (v) => { const n = usv(v); if (!validName(n)) throw new TypeError(`Not a valid name: "${n}"`); return n; };
const H = (o, kind) => { const s = branded(o) ? S(o) : null; if (!s?.fsHandle || (kind && s.kind !== kind)) throw new TypeError('Illegal invocation'); return s; };
/** Grants already given, by place: 'read' or 'readwrite'. The site's folder is always the site's. */
X.fsGrants ??= new Map();
function permission(h, mode) {
  if (h.place.id.startsWith('site:')) return 'granted';
  // A grant for a folder is one for what is in it.
  for (let n = h.path.length; n >= 0; n--) {
    const g = X.fsGrants.get(`${h.place.id}\0${h.path.slice(0, n).join('\0')}`);
    if (g === 'readwrite' || (g === 'read' && mode === 'read')) return 'granted';
  }
  return 'prompt';
}
const grant = (h, mode) => X.fsGrants.set(`${h.place.id}\0${h.path.join('\0')}`, mode);
function needs(h, mode) { if (permission(h, mode) !== 'granted') fail('NotAllowedError', 'Not allowed: ask with requestPermission() first'); }
const modeArg = (d) => { const m = d.mode === undefined ? 'read' : str(d.mode); if (m !== 'read' && m !== 'readwrite') throw new TypeError(`Not a FileSystemPermissionMode: ${m}`); return m; };
function handle(place, path, kind, name = path.at(-1) ?? '') {
  return brand(oCreate((kind === FILE ? FileSystemFileHandle : FileSystemDirectoryHandle).prototype), { fsHandle: true, kind, name, place, path });
}
/** The entry of a handle is still there, of its kind; else NotFoundError (or TypeMismatchError). */
function there(h) {
  const k = h.place.kind(h.path);
  if (k === null) fail('NotFoundError', 'The entry is not there any more');
  if (k !== h.kind) fail('TypeMismatchError', 'The entry is of another kind now');
}
class FileSystemHandle {
  constructor() { illegal(); }
  get kind() { return H(this).kind; }
  get name() { return H(this).name; }
  async isSameEntry(other) {
    const s = H(this);
    if (arguments.length < 1) few(1, arguments.length);
    const o = H(other);
    return s.kind === o.kind && s.place.id === o.place.id && s.path.length === o.path.length && s.path.every((p, i) => p === o.path[i]);
  }
  async queryPermission(descriptor = undefined) { const s = H(this); return permission(s, modeArg(dict(descriptor))); }
  async requestPermission(descriptor = undefined) {
    const s = H(this), mode = modeArg(dict(descriptor));
    if (permission(s, mode) === 'granted') return 'granted';
    if (!userActive()) fail('SecurityError', 'Asking needs the person to have just done something');
    usedUp();
    if (!hDisk(9, s.path.join('/'), mode === 'readwrite')) return 'denied';
    grant(s, mode);
    return 'granted';
  }
  async remove(options = undefined) {
    const s = H(this), d = dict(options);
    needs(s, 'readwrite');
    there(s);
    removeAt(s, !!d.recursive);
  }
  async getUniqueId() { const s = H(this); there(s); return s.place.unique(s.path); }
}
idl(FileSystemHandle);
function removeAt(s, recursive) {
  if (isHeld(s)) fail('NoModificationAllowedError', 'A file is held open');
  // (The root of the site's folder goes with all in it: a new, empty one is there next time.)
  if (s.kind === DIRECTORY && !recursive && s.path.length > 0 && (s.place.list(s.path)?.length ?? 0) > 0) fail('InvalidModificationError', 'The folder is not empty');
  if (!s.place.remove(s.path, recursive)) fail('InvalidModificationError', 'It could not be removed');
}

class FileSystemFileHandle extends FileSystemHandle {
  constructor() { illegal(); }
  async getFile() {
    const s = H(this, FILE);
    needs(s, 'read');
    there(s);
    const r = s.place.read(s.path);
    if (r === null) fail('NotReadableError', 'The file could not be read');
    return brand(oCreate(File.prototype), { blob: true, bytes: r.bytes.slice(), type: '', name: s.name, modified: r.modified });
  }
  async createWritable(options = undefined) {
    const s = H(this, FILE), d = dict(options), mode = d.mode === undefined ? 'siloed' : str(d.mode);
    if (mode !== 'siloed' && mode !== 'exclusive') throw new TypeError(`Not a FileSystemWritableFileStreamMode: ${mode}`);
    needs(s, 'readwrite');
    there(s);
    const free = takeLock(s, mode);
    return newFileWriter(s, d.keepExistingData ? s.place.read(s.path)?.bytes ?? new Uint8Array(0) : new Uint8Array(0), free);
  }
  async move(a = undefined, b = undefined) { return moveTo(H(this, FILE), arguments.length, a, b); }
}
idl(FileSystemFileHandle);

async function moveTo(s, count, a, b) {
  if (count < 1) few(1, count);
  let dir = s.path.slice(0, -1), name;
  if (typeof a === 'object' && a !== null && branded(a) && S(a).fsHandle) {
    const t = H(a, DIRECTORY);
    if (t.place.id !== s.place.id) fail('InvalidModificationError', 'It cannot go to another place');
    dir = t.path;
    name = b === undefined ? s.name : nameArg(b);
  } else name = nameArg(a);
  needs(s, 'readwrite');
  there(s);
  const to = [...dir, name];
  if (to.length >= s.path.length && s.path.every((p, i) => p === to[i]) && to.length > s.path.length) fail('InvalidModificationError', 'A folder cannot go into itself');
  if (s.place.kind(dir) !== DIRECTORY) fail('NotFoundError', 'The folder is not there');
  if (isHeld(s)) fail('NoModificationAllowedError', 'The file is held open');
  const same = to.length === s.path.length && to.every((p, i) => p === s.path[i]);
  if (!same) {
    const old = s.place.kind(to);
    if (old !== null) {
      if (old === DIRECTORY || s.kind === DIRECTORY) fail('InvalidModificationError', 'Something of that name is there');
      if (isHeld({ place: s.place, path: to })) fail('NoModificationAllowedError', 'The file there is held open');
      s.place.remove(to, false);
    }
    if (!s.place.rename(s.path, to)) fail('InvalidModificationError', 'It could not be moved');
  }
  s.path = to; s.name = name;
}

/** A listing that goes on while the folder changes: each step gives a child not given before, if there is one. */
class FileSystemDirectoryHandleIterator {
  constructor() { illegal(); }
  next() {
    const it = S(this);
    const step = () => {
      const l = it.of.place.list(it.of.path);
      if (l === null) { it.done = true; return Promise.reject(new DOMException('The folder is not there any more', 'NotFoundError')); }
      for (const [name, dir] of l) {
        if (it.seen.has(name)) continue;
        it.seen.add(name);
        const h = handle(it.of.place, [...it.of.path, name], dir ? DIRECTORY : FILE);
        return Promise.resolve({ value: it.what === 'keys' ? name : it.what === 'values' ? h : [name, h], done: false });
      }
      it.done = true;
      return Promise.resolve({ value: undefined, done: true });
    };
    if (it.done) return Promise.resolve({ value: undefined, done: true });
    const p = (it.last ?? Promise.resolve()).then(() => (it.done ? { value: undefined, done: true } : step()));
    it.last = p.then(none, none);
    return p;
  }
  async return(value = undefined) { S(this).done = true; return { value, done: true }; }
}
oSetProto(FileSystemDirectoryHandleIterator.prototype, AsyncIteratorPrototype);
oDefine(FileSystemDirectoryHandleIterator.prototype, Symbol.toStringTag, { value: 'FileSystemDirectoryHandle AsyncIterator', configurable: true });
const none = () => {};
const listing = (s, what) => { needs(s, 'read'); return brand(oCreate(FileSystemDirectoryHandleIterator.prototype), { of: s, what, seen: new Set(), done: false, last: null }); };

class FileSystemDirectoryHandle extends FileSystemHandle {
  constructor() { illegal(); }
  entries() { return listing(H(this, DIRECTORY), 'entries'); }
  keys() { return listing(H(this, DIRECTORY), 'keys'); }
  values() { return listing(H(this, DIRECTORY), 'values'); }
  async getFileHandle(name, options = undefined) { if (arguments.length < 1) few(1, arguments.length); return child(H(this, DIRECTORY), nameArg(name), dict(options), FILE); }
  async getDirectoryHandle(name, options = undefined) { if (arguments.length < 1) few(1, arguments.length); return child(H(this, DIRECTORY), nameArg(name), dict(options), DIRECTORY); }
  async removeEntry(name, options = undefined) {
    const s = H(this, DIRECTORY);
    if (arguments.length < 1) few(1, arguments.length);
    const n = nameArg(name), d = dict(options);
    needs(s, 'readwrite');
    there(s);
    const k = s.place.kind([...s.path, n]);
    if (k === null) fail('NotFoundError', `"${n}" is not there`);
    removeAt({ place: s.place, path: [...s.path, n], kind: k }, !!d.recursive);
  }
  async resolve(possibleDescendant) {
    const s = H(this, DIRECTORY);
    if (arguments.length < 1) few(1, arguments.length);
    const o = H(possibleDescendant);
    if (o.place.id !== s.place.id || o.path.length < s.path.length || !s.path.every((p, i) => p === o.path[i])) return null;
    return o.path.slice(s.path.length);
  }
  async move(a = undefined, b = undefined) { return moveTo(H(this, DIRECTORY), arguments.length, a, b); }
}
oDefine(FileSystemDirectoryHandle.prototype, Symbol.asyncIterator, { value: FileSystemDirectoryHandle.prototype.entries, writable: true, configurable: true });
idl(FileSystemDirectoryHandle);
function child(s, name, d, kind) {
  const create = !!d.create;
  needs(s, create ? 'readwrite' : 'read');
  there(s);
  const path = [...s.path, name], k = s.place.kind(path);
  if (k === null) {
    if (!create) fail('NotFoundError', `"${name}" is not there`);
    if (!s.place.make(path, kind === DIRECTORY)) fail('InvalidModificationError', `"${name}" could not be made`);
  } else if (k !== kind) fail('TypeMismatchError', `"${name}" is a ${k}`);
  return handle(s.place, path, kind);
}

// ---- writing: into a copy, which takes the file's place when the stream closes

class FileSystemWritableFileStream extends WritableStream {
  constructor() { illegal(); }
  write(data) { return byWriter(this, (w) => writeTo(w, data)); }
  seek(position) { return byWriter(this, (w) => writeTo(w, { type: 'seek', position })); }
  truncate(size) { return byWriter(this, (w) => writeTo(w, { type: 'truncate', size })); }
}
idl(FileSystemWritableFileStream);
function byWriter(o, f) {
  try {
    const st = S(o);
    if (!st.ws || !st.fileWriter) throw new TypeError('Illegal invocation');
    const w = openWriter(st), p = f(w);
    releaseWriter(w);
    return p;
  } catch (x) { return Promise.reject(x); }
}
/** Bytes of what may be written: BufferSource, Blob or text. */
function chunkBytes(v) {
  const b = typeof v === 'object' && v !== null ? bytesOf(v) : null;
  if (b !== null) return b;
  if (branded(v) && S(v).blob) return S(v).bytes;
  return utf8(usv(v));
}
const whole = (v) => { const n = Math.trunc(+v); if (!Number.isFinite(n) || n < 0) throw new TypeError('Not an unsigned number'); return n; };
function newFileWriter(h, start, free) {
  const o = oCreate(FileSystemWritableFileStream.prototype);
  const w = { bytes: new Uint8Array(Math.max(16, start.length)), size: start.length, pos: 0, done: false };
  w.bytes.set(start);
  const room = (n) => { if (n <= w.bytes.length) return; const b = new Uint8Array(Math.max(n, w.bytes.length * 2)); b.set(w.bytes.subarray(0, w.size)); w.bytes = b; };
  const put = (b, at) => { room(at + b.length); if (at > w.size) w.bytes.fill(0, w.size, at); w.bytes.set(b, at); w.size = Math.max(w.size, at + b.length); w.pos = at + b.length; };
  const end = () => { if (!w.done) { w.done = true; free(); } };
  const st = newWritable(o, {
    start: undefined,
    // (A write that fails errors the stream, and lets the file go.)
    write: (chunk) => new Promise((ok) => { try { writeOne(chunk); } catch (e) { end(); throw e; } ok(); }),
    close: () => new Promise((ok) => {
      try {
        there(h);
        if (!h.place.write(h.path, w.bytes.slice(0, w.size))) fail('InvalidStateError', 'The file could not be written');
      } finally { end(); }
      ok();
    }),
    abort: () => { end(); return Promise.resolve(); },
    mark: 1,
    size: undefined,
  });
  st.fileWriter = w;
  return o;
  function writeOne(chunk) {
      const isParams = typeof chunk === 'object' && chunk !== null && bytesOf(chunk) === null && !(branded(chunk) && S(chunk).blob);
      if (!isParams) { put(chunkBytes(chunk), w.pos); return; }
      const type = chunk.type === undefined ? undefined : str(chunk.type);
      if (type === 'write') {
        if (chunk.data === undefined) fail('SyntaxError', 'write() needs data');
        if (chunk.data === null) throw new TypeError('write() needs data, not null');
        const b = chunkBytes(chunk.data);
        put(b, chunk.position === undefined || chunk.position === null ? w.pos : whole(chunk.position));
      } else if (type === 'seek') {
        if (chunk.position === undefined || chunk.position === null) fail('SyntaxError', 'seek() needs a position');
        w.pos = whole(chunk.position);
      } else if (type === 'truncate') {
        if (chunk.size === undefined || chunk.size === null) fail('SyntaxError', 'truncate() needs a size');
        const n = whole(chunk.size);
        room(n);
        if (n > w.size) w.bytes.fill(0, w.size, n);
        w.size = n;
        if (w.pos > n) w.pos = n;
      } else throw new TypeError(`Not a WriteCommandType: ${type}`);
  }
}

// ---- the system's windows

const WELL_KNOWN = ['desktop', 'documents', 'downloads', 'music', 'pictures', 'videos'];
const TOKEN = /^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/;
/** The types of a picker as "description|mime ext ext;…" for the host, checked as File System Access asks. */
function acceptList(d) {
  const out = [];
  for (const t of d.types === undefined ? [] : [...d.types]) {
    const td = dict(t), desc = td.description === undefined ? '' : usv(td.description);
    const parts = [];
    for (const [mime, exts] of Object.entries(td.accept === undefined ? {} : td.accept)) {
      const m = usv(mime).replace(/^[\t\n\r ]+|[\t\n\r ]+$/g, ''), slash = m.indexOf('/');
      if (slash < 0 || !TOKEN.test(m.slice(0, slash)) || !TOKEN.test(m.slice(slash + 1))) throw new TypeError(`Not a MIME type without parameters: "${mime}"`);
      const list = typeof exts === 'string' ? [exts] : [...exts].map(usv);
      for (const e of list) if (!/^\.[A-Za-z0-9+.]{1,15}$/.test(e) || e.endsWith('.')) throw new TypeError(`Not a file extension: "${e}"`);
      parts.push([m, ...list].join(' '));
    }
    out.push(`${desc.replace(/[|;]/g, ' ')}|${parts.join(',')}`);
  }
  if (out.length === 0 && d.excludeAcceptAllOption) throw new TypeError('A picker needs at least one type it accepts');
  return out.join(';');
}
function startArg(d) {
  if (d.id !== undefined) { const id = usv(d.id); if (id.length > 32 || !/^[A-Za-z0-9_-]*$/.test(id)) throw new TypeError(`Not a starting folder id: "${id}"`); }
  if (d.startIn === undefined) return '';
  if (branded(d.startIn) && S(d.startIn).fsHandle) { const s = S(d.startIn); return s.place.id === 'disk:' ? s.path.join('/') : ''; }
  const w = str(d.startIn);
  if (!WELL_KNOWN.includes(w)) throw new TypeError(`Not a well-known folder: "${w}"`);
  return `:${w}`;
}
function shown(kind, d, accept, suggested) {
  if (!S(win).api.secure() || S(document).sandbox) fail('SecurityError', 'Not in this page');
  if (frame?.parent && !sameOrigin(S(document), S(S(frame.parent).api.document))) fail('SecurityError', 'Not in a frame of another site');
  if (!userActive()) fail('SecurityError', 'A picker needs the person to have just done something');
  usedUp();
  const paths = hDisk(1, kind, !!d.multiple, accept, suggested, startArg(d));
  if (paths === null || paths.length === 0) fail('AbortError', 'Nothing was chosen');
  return paths;
}
async function showOpenFilePicker(options = undefined) {
  const d = dict(options), accept = acceptList(d);
  startArg(d);
  return shown(0, d, accept, '').map((p) => { const h = rootHandle(p, FILE); grant(h, 'read'); return h.self; });
}
async function showSaveFilePicker(options = undefined) {
  const d = dict(options), accept = acceptList(d), name = d.suggestedName === undefined || d.suggestedName === null ? '' : usv(d.suggestedName);
  startArg(d);
  const [p] = shown(1, d, accept, name), h = rootHandle(p, FILE);
  grant(h, 'readwrite');
  return h.self;
}
async function showDirectoryPicker(options = undefined) {
  const d = dict(options), mode = modeArg(d);
  startArg(d);
  const [p] = shown(2, d, '', ''), h = rootHandle(p, DIRECTORY);
  grant(h, mode);
  return h.self;
}
/** A handle at a path the host gave. */
function rootHandle(p, kind) {
  const o = handle(placeOf('disk:', diskPlace), str(p).split('/'), kind);
  return { ...S(o), self: o };
}
function siteRoot() {
  const d = S(document), origin = storeKey();
  if (originOf(d).startsWith('null:')) fail('SecurityError', 'A page without an origin has no folder');
  const st = siteStore(origin);
  return handle(placeOf(`site:${origin}`, () => memoryPlace(st)), [], DIRECTORY, '');
}
/** A handle made again from its parts (structuredClone, postMessage, indexedDB). */
const cloneHandle = (s) => brand(oCreate((s.kind === FILE ? FileSystemFileHandle : FileSystemDirectoryHandle).prototype), { ...s, path: [...s.path] });
/** A handle from what `indexedDB` kept of it. */
function fromParts(kind, name, id, path) {
  const place = id === 'disk:' ? placeOf(id, diskPlace) : placeOf(id, () => memoryPlace(siteStore(id.slice(5))));
  return handle(place, [...path], kind === FILE ? FILE : DIRECTORY, name);
}
return { fromParts, FileSystemHandle, FileSystemFileHandle, FileSystemDirectoryHandle, FileSystemWritableFileStream, showOpenFilePicker, showSaveFilePicker, showDirectoryPicker, siteRoot, cloneHandle };
}
