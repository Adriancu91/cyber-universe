// The files and folders that the user drops on a page, seen as a small tree (File and Directory Entries API): Gmail, Drive and
// the like read whole folders this way.

if (!frame?.worker) {
  /** A tree: Map name → Map (a folder) or File. Built once for each DataTransfer. */
  const treeOf = (list) => {
    const root = new Map();
    for (const e of list) {
      if (e.kind !== 'file' || e.data === null) continue;
      if (!e.tree) { root.set(S(e.data).name, e.data); continue; }
      const top = new Map();
      root.set(S(e.data).name, top);
      for (const f of e.tree) {
        let at = top;
        const way = S(f).path.split('/').slice(1), name = way.pop();
        for (const p of way) { if (!(at.get(p) instanceof Map)) at.set(p, new Map()); at = at.get(p); }
        at.set(name, f);
      }
    }
    return root;
  };
  const callback = (f, must) => { if (f === undefined || f === null) { if (must) throw new TypeError('not a function'); return null; } if (typeof f !== 'function') throw new TypeError('not a function'); return f; };
  const later = (f, ...a) => { if (f !== null) addTimer(() => f(...a), 0, false, []); };
  class FileSystem { constructor() { illegal(); } get name() { return S(this).name; } get root() { const s = S(this); return (s.top ??= entry(this, [])); } }
  class FileSystemEntry {
    constructor() { illegal(); }
    get isFile() { return !(EN(this).what instanceof Map); }
    get isDirectory() { return EN(this).what instanceof Map; }
    get name() { return EN(this).way.at(-1) ?? ''; }
    get fullPath() { return `/${EN(this).way.join('/')}`; }
    get filesystem() { return EN(this).fs; }
    getParent(successCallback = undefined, errorCallback = undefined) { const s = EN(this), f = callback(successCallback, false); callback(errorCallback, false); later(f, entry(s.fs, s.way.slice(0, -1))); }
  }
  const EN = (o) => { const s = S(o); if (!s.way) throw new TypeError('Illegal invocation'); return s; };
  const find = (fs, way) => { let at = S(fs).tree; for (const p of way) { if (!(at instanceof Map)) return undefined; at = at.get(p); } return at; };
  const entry = (fs, way) => { const what = find(fs, way); return brand(oCreate((what instanceof Map ? FileSystemDirectoryEntry : FileSystemFileEntry).prototype), { fs, way, what }); };
  /** getFile and getDirectory: "/a/b", "../c", "" = here. */
  function look(me, path, options, good, bad, folder) {
    const s = EN(me), p = path === undefined || path === null ? '' : usv(path), d = dict(options), create = !!d.create, g = callback(good, false), b = callback(bad, false), no = (name) => later(b, new DOMException('It cannot be given', name));
    if (/[\0\\]/.test(p)) { no('TypeMismatchError'); return; }
    if (create) { no('SecurityError'); return; }
    const way = p.startsWith('/') ? [] : s.way.slice();
    for (const x of p.split('/')) { if (x === '' || x === '.') continue; if (x === '..') way.pop(); else way.push(x); }
    const what = find(s.fs, way);
    if (what === undefined) no('NotFoundError'); else if (what instanceof Map !== folder) no('TypeMismatchError'); else later(g, entry(s.fs, way));
  }
  class FileSystemDirectoryEntry extends FileSystemEntry {
    constructor() { illegal(); }
    createReader() { const s = EN(this); return brand(oCreate(FileSystemDirectoryReader.prototype), { of: s, done: false, reading: false }); }
    getFile(path = undefined, options = undefined, successCallback = undefined, errorCallback = undefined) { look(this, path, options, successCallback, errorCallback, false); }
    getDirectory(path = undefined, options = undefined, successCallback = undefined, errorCallback = undefined) { look(this, path, options, successCallback, errorCallback, true); }
  }
  class FileSystemDirectoryReader {
    constructor() { illegal(); }
    readEntries(successCallback, errorCallback = undefined) {
      if (arguments.length < 1) few(1, 0);
      const s = S(this), g = callback(successCallback, true), b = callback(errorCallback, false);
      if (s.reading) { later(b, new DOMException('It is being read already', 'InvalidStateError')); return; }
      s.reading = true;
      addTimer(() => { s.reading = false; const l = s.done ? [] : [...s.of.what.keys()].map((k) => entry(s.of.fs, [...s.of.way, k])); s.done = true; g(l); }, 0, false, []);
    }
  }
  class FileSystemFileEntry extends FileSystemEntry {
    constructor() { illegal(); }
    file(successCallback, errorCallback = undefined) { if (arguments.length < 1) few(1, 0); const s = EN(this), g = callback(successCallback, true); callback(errorCallback, false); later(g, s.what); }
  }
  for (const C of [FileSystem, FileSystemEntry, FileSystemDirectoryEntry, FileSystemDirectoryReader, FileSystemFileEntry]) idl(C);
  let number = 0;
  member(DataTransferItem, {
    webkitGetAsEntry() {
      const s = S(this);
      if (!itemHere(s) || !readableItems(s.from) || s.entry.kind !== 'file' || s.entry.data === null) return null;
      const fs = brand(oCreate(FileSystem.prototype), { name: `${originText(S(document))}:${++number}`, tree: treeOf(s.from.list), top: undefined });
      return entry(fs, [S(s.entry.data).name]);
    },
  });
  member(G.HTMLInputElement, { get webkitEntries() { return (E(this).entries ??= Object.freeze([])); } });
}
