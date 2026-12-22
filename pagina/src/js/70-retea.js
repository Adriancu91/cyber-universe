// The network seen by scripts: URL, URLSearchParams (WHATWG URL), TextEncoder / TextDecoder (Encoding), Blob, File,
// FileReader (File API), FormData, streams (a small part), Headers, Request, Response, fetch (Fetch), XMLHttpRequest.

// ---- URL

/** The parts of an address, in the order given by `urlParse` / `urlSet`. */
const [HREF, ORIGIN, PROTOCOL, USERNAME, PASSWORD, HOST, HOSTNAME, PORT, PATHNAME, SEARCH, HASH] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
const usv = (v) => { const s = `${v}`; return s.isWellFormed() ? s : s.toWellFormed(); };
class URL {
  constructor(url, base = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const p = hUrlParse(usv(url), base === undefined ? null : usv(base));
    if (p === null) throw new TypeError(base !== undefined && hUrlParse(usv(base), null) === null ? 'Invalid base URL' : 'Invalid URL');
    brand(this, { parts: p, params: null });
  }
  static parse(url, base = undefined) { if (arguments.length < 1) few(1, arguments.length); const p = hUrlParse(usv(url), base === undefined ? null : usv(base)); return p === null ? null : brand(oCreate(URL.prototype), { parts: p, params: null }); }
  static canParse(url, base = undefined) { if (arguments.length < 1) few(1, arguments.length); return hUrlParse(usv(url), base === undefined ? null : usv(base)) !== null; }
  static createObjectURL(blob) {
    if (arguments.length < 1) few(1, arguments.length);
    if (typeof blob === 'object' && blob !== null && branded(blob) && S(blob).mediaSource) { const id = `blob:${originText(S(document))}/${uuid()}`; (X.sources ??= new Map()).set(id, S(blob)); return id; }
    const s = blobArg(blob), id = `blob:${originText(S(document))}/${uuid()}`;
    const site = originOf(S(document)), plain = originText(S(document)) !== 'null';
    X.blobs.set(id, X.policed || S(document).coep ? { ...s, site, by: policyBox(S(document)) } : plain ? s : { ...s, site });
    (X.blobParts ??= new Map()).set(id, partHere());
    hBlobKeep(id, s.type, s.bytes.slice().buffer);
    // (An address dies with the page or the worker that made it.)
    if (!S(win).addresses) { S(win).addresses = new Set(); S(win).ending.add(() => { for (const x of S(win).addresses) URL.revokeObjectURL(x); }); }
    S(win).addresses.add(id);
    return id;
  }
  static revokeObjectURL(url) { if (arguments.length < 1) few(1, arguments.length); const u = str(url); if (X.sources?.delete(u) || (X.blobParts?.has(u) && (X.blobParts.get(u) !== partHere() || !u.startsWith(`blob:${originText(S(document))}/`)))) return; X.blobParts?.delete(u); S(win).addresses?.delete(u); if (X.blobs.delete(u)) { if (!X.dropped) { X.dropped = []; addTimer(() => { for (const x of X.dropped) hBlobDrop(x); X.dropped = null; }, 0, false, []); } X.dropped.push(u); } }
  get href() { return S(this).parts[HREF]; }
  set href(v) { const s = S(this), p = hUrlParse(usv(v), null); if (p === null) throw new TypeError(`'${str(v)}' is not a valid address`); s.parts = p; refreshParams(s); }
  get origin() { return S(this).parts[ORIGIN]; }
  get searchParams() { const s = S(this); if (!s.params) { s.params = new URLSearchParams(); S(s.params).url = s; refreshParams(s); } return s.params; }
  toString() { return S(this).parts[HREF]; }
  toJSON() { return S(this).parts[HREF]; }
}
const URL_PARTS = { protocol: PROTOCOL, username: USERNAME, password: PASSWORD, host: HOST, hostname: HOSTNAME, port: PORT, pathname: PATHNAME, search: SEARCH, hash: HASH };
for (const [name, i] of Object.entries(URL_PARTS)) {
  const d = oGetDesc({
    get [name]() { return S(this).parts[i]; },
    set [name](v) { const s = S(this), t = usv(v); s.parts = hUrlSet(s.parts[HREF], i, t); if (i === SEARCH) refreshParams(s); },
  }, name);
  oDefine(URL.prototype, name, { ...d, enumerable: true });
}
idl(URL);
oDefine(win, 'webkitURL', { value: URL, writable: true, configurable: true });
const uuid = () => { const h = () => Math.floor(Math.random() * 65536).toString(16).padStart(4, '0'); return `${h()}${h()}-${h()}-4${h().slice(1)}-a${h().slice(1)}-${h()}${h()}${h()}`; };

const formEncode = (t, charset = 'UTF-8') => {
  let out = '';
  const b = new Uint8Array(charset === 'UTF-8' ? hUtf8(t) : hEncodeText(charset, t));
  for (let i = 0; i < b.length; i++) {
    const c = b[i];
    if (c === 32) out += '+';
    else if ((c >= 48 && c <= 57) || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 42 || c === 45 || c === 46 || c === 95) out += String.fromCharCode(c);
    else out += `%${c < 16 ? '0' : ''}${c.toString(16).toUpperCase()}`;
  }
  return out;
};
const formDecode = (t) => (/[%+]/.test(t) ? hPercentDecode(t.replace(/\+/g, ' ')) : t);
const parseForm = (t) => { const out = []; for (const p of t.split('&')) { if (p === '') continue; const i = p.indexOf('='); out.push(i < 0 ? [formDecode(p), ''] : [formDecode(p.slice(0, i)), formDecode(p.slice(i + 1))]); } return out; };
const crlf = (t) => t.replace(/\r\n?|\n/g, '\r\n');
const formText = (list, charset) => list.map(([k, v]) => `${formEncode(k, charset)}=${formEncode(v, charset)}`).join('&');
function refreshParams(s) { if (s.params) S(s.params).list = parseForm(s.parts[SEARCH].replace(/^\?/, '')); }
function writeParams(s) { if (s.url) { const t = formText(s.list); s.url.parts = hUrlSet(s.url.parts[HREF], SEARCH, t); } }
/** A sequence or record argument as a list of pairs. */
function pairs(init, conv) {
  const it = init[Symbol.iterator];
  if (it !== undefined && it !== null) {
    if (typeof it !== 'function') throw new TypeError('not iterable');
    const out = [];
    for (const p of init) {
      if (typeof p !== 'object' || p === null || typeof p[Symbol.iterator] !== 'function') throw new TypeError('A pair is expected');
      const l = [...p];
      if (l.length !== 2) throw new TypeError('A pair has two items');
      out.push([conv(l[0]), conv(l[1])]);
    }
    return out;
  }
  const out = new Map();
  for (const k of rOwnKeys(init)) { const d = Reflect.getOwnPropertyDescriptor(init, k); if (d && d.enumerable) out.set(conv(k), conv(init[k])); }
  return [...out];
}
/** forEach / entries / keys / values over `list(state)`. */
function pairIterable(C, name, list) {
  const proto = oCreate(Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]())), {
    next: { value: function next() { const s = S(this); if (!s.over) throw new TypeError('Illegal invocation'); const l = list(s.over); if (s.i >= l.length) return { value: undefined, done: true }; const [k, v] = l[s.i++]; return { value: s.kind === 0 ? [k, v] : s.kind === 1 ? k : v, done: false }; }, writable: true, enumerable: true, configurable: true },
    [Symbol.toStringTag]: { value: `${name} Iterator`, configurable: true },
  });
  const make = (o, kind) => brand(oCreate(proto), { over: S(o), kind, i: 0 });
  mixin([C], {
    entries() { return make(this, 0); }, keys() { return make(this, 1); }, values() { return make(this, 2); },
    forEach(f, self = undefined) { if (arguments.length < 1) few(1, arguments.length); if (typeof f !== 'function') throw new TypeError('not a function'); const s = S(this); for (let i = 0; i < list(s).length; i++) { const [k, v] = list(s)[i]; rApply(f, self, [v, k, this]); } },
  });
  oDefine(C.prototype, Symbol.iterator, { value: C.prototype.entries, writable: true, configurable: true });
}
class URLSearchParams {
  constructor(init = '') {
    let list;
    if (typeof init === 'object' && init !== null || typeof init === 'function') list = pairs(init, usv);
    else list = parseForm(usv(init).replace(/^\?/, ''));
    brand(this, { list, url: null });
  }
  get size() { return S(this).list.length; }
  append(k, v) { if (arguments.length < 2) few(2, arguments.length); const s = S(this); s.list.push([usv(k), usv(v)]); writeParams(s); }
  delete(k, v = undefined) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), n = usv(k), x = v === undefined ? undefined : usv(v); s.list = s.list.filter((p) => p[0] !== n || (x !== undefined && p[1] !== x)); writeParams(s); }
  get(k) { if (arguments.length < 1) few(1, arguments.length); const n = usv(k); return S(this).list.find((p) => p[0] === n)?.[1] ?? null; }
  getAll(k) { if (arguments.length < 1) few(1, arguments.length); const n = usv(k); return S(this).list.filter((p) => p[0] === n).map((p) => p[1]); }
  has(k, v = undefined) { if (arguments.length < 1) few(1, arguments.length); const n = usv(k), x = v === undefined ? undefined : usv(v); return S(this).list.some((p) => p[0] === n && (x === undefined || p[1] === x)); }
  set(k, v) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this), n = usv(k), x = usv(v), i = s.list.findIndex((p) => p[0] === n);
    if (i < 0) s.list.push([n, x]); else { s.list[i][1] = x; s.list = s.list.filter((p, j) => j <= i || p[0] !== n); }
    writeParams(s);
  }
  sort() { const s = S(this); s.list.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)); writeParams(s); }
  toString() { return formText(S(this).list); }
}
pairIterable(URLSearchParams, 'URLSearchParams', (s) => s.list);
idl(URLSearchParams);

// ---- text and bytes

/** The bytes of a BufferSource, copied. */
function bytesOf(v) {
  if (ArrayBuffer.isView(v) ? v.buffer.detached : v?.detached === true) return new Uint8Array(0);
  if (ArrayBuffer.isView(v)) return new Uint8Array(v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength));
  const tag = Object.prototype.toString.call(v);
  if (tag === '[object ArrayBuffer]' || tag === '[object SharedArrayBuffer]') { const out = new Uint8Array(v.byteLength); out.set(new Uint8Array(v)); return out; }
  return null;
}
/** How many bytes the mark at the beginning has, and its encoding. */
const bomOf = (b) => (b[0] === 0xef && b[1] === 0xbb && b[2] === 0xbf ? [3, 'UTF-8'] : b[0] === 0xfe && b[1] === 0xff ? [2, 'UTF-16BE'] : b[0] === 0xff && b[1] === 0xfe ? [2, 'UTF-16LE'] : null);
/** A whole file as text ("decode"): a mark at the beginning wins over the encoding `name`. `last` = false: more may come. */
const textOf = (b, name, last = true) => { const m = bomOf(b); return hDecodePart(m?.[1] ?? name, (m ? b.slice(m[0]) : b.buffer.byteLength === b.length ? b : b.slice()).buffer, false, last, 0)[0]; };
const utf8 = (t) => new Uint8Array(hUtf8(t));
/** A copy of bytes for the page: an `ArrayBuffer` of its own window, whoever has brought them. */
const ownBuffer = (b) => { const u = new Uint8Array(b.length); u.set(b); return u.buffer; };
const utf8Text = (b) => hDecode('utf-8', b.buffer.byteLength === b.length ? b.buffer : b.slice().buffer, false) ?? '';
class TextEncoder {
  constructor() { brand(this, {}); }
  get encoding() { S(this); return 'utf-8'; }
  encode(t = '') { S(this); return utf8(usv(t)); }
  encodeInto(t, into) {
    if (arguments.length < 2) few(2, arguments.length);
    S(this);
    if (Object.prototype.toString.call(into) !== '[object Uint8Array]') throw new TypeError('not a Uint8Array');
    let read = 0, written = 0;
    for (const c of usv(t)) { const b = utf8(c); if (written + b.length > into.length) break; into.set(b, written); written += b.length; read += c.length; }
    return { read, written };
  }
}
idl(TextEncoder);
class TextDecoder {
  constructor(label = 'utf-8', options = undefined) {
    const d = dict(options), n = hEncoding(lower(str(label).replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, '')));
    if (n === null || n === 'replacement') throw new RangeError(`'${str(label)}' is not a known encoding`);
    brand(this, { encoding: n, fatal: !!d.fatal, ignoreBOM: !!d.ignoreBOM, rest: null, mode: 0, started: false });
  }
  get encoding() { return lower(S(this).encoding); }
  get fatal() { return S(this).fatal; }
  get ignoreBOM() { return S(this).ignoreBOM; }
  decode(input = undefined, options = undefined) {
    const s = S(this), stream = !!dict(options).stream;
    let b = input === undefined ? new Uint8Array(0) : bytesOf(input);
    if (b === null) throw new TypeError('not an ArrayBuffer or a view');
    if (s.rest) { const j = new Uint8Array(s.rest.length + b.length); j.set(s.rest); j.set(b, s.rest.length); b = j; s.rest = null; }
    const got = hDecodePart(s.encoding, b.buffer, s.fatal, !stream, s.mode);
    if (got === null) { s.mode = 0; s.started = false; throw new TypeError('The bytes are not valid'); }
    let t = got[0];
    // What begins a character that is not complete waits for the rest.
    if (got[1] < b.length) s.rest = b.slice(got[1]);
    s.mode = stream ? got[2] : 0;
    if (!s.started && !s.ignoreBOM && t.charCodeAt(0) === 0xfeff && s.encoding.startsWith('UTF-')) t = t.slice(1);
    s.started = stream && (s.started || t.length > 0 || got[1] > 0);
    return t;
  }
}
idl(TextDecoder);

// ---- Blob, File, FileReader

const concat = (list) => { let n = 0; for (const b of list) n += b.length; const out = new Uint8Array(n); n = 0; for (const b of list) { out.set(b, n); n += b.length; } return out; };
const blobType = (t) => (/^[\x20-\x7e]*$/.test(t) ? lower(t) : '');
function blobArg(v) { if (branded(v) && S(v).blob) return S(v); throw new TypeError('not a Blob'); }
/** The parts as they were given, each read once and in order: bytes, or text. */
function partsOf(parts) {
  const walk = (typeof parts !== 'object' && typeof parts !== 'function') || parts === null ? undefined : parts[Symbol.iterator];
  if (typeof walk !== 'function') throw new TypeError('The parts are not a sequence');
  return Array.from({ [Symbol.iterator]: () => rApply(walk, parts, []) }, (p) => bytesOf(p) ?? (branded(p) && S(p).blob ? S(p).bytes : usv(p)));
}
const blobParts = (list, endings) => concat(list.map((p) => (typeof p !== 'string' ? p : utf8(endings === 'native' ? p.replace(/\r\n?|\n/g, '\n') : p))));
/** [Clamp] long long: to the nearest whole number, halves to the even one. */
const clampLong = (v) => { const x = +v; if (!(Math.abs(x) < 2 ** 52)) return x !== x ? 0 : x; const f = Math.floor(x), d = x - f; return d < 0.5 || (d === 0.5 && f % 2 === 0) ? f : f + 1; };
class Blob {
  constructor(parts = undefined, options = undefined) {
    const list = parts === undefined ? [] : partsOf(parts), d = dict(options);
    let endings = 'transparent';
    if (d.endings !== undefined) { endings = str(d.endings); if (endings !== 'transparent' && endings !== 'native') throw new TypeError('Bad endings'); }
    const type = d.type === undefined ? '' : str(d.type);
    brand(this, { blob: true, bytes: blobParts(list, endings), type: blobType(type) });
  }
  get size() { return blobArg(this).bytes.length; }
  get type() { return blobArg(this).type; }
  slice(start = 0, end = undefined, type = '') {
    const s = blobArg(this), n = s.bytes.length, at = (v, d) => { if (v === undefined) return d; const x = clampLong(v); return x < 0 ? Math.max(n + x, 0) : Math.min(x, n); };
    const a = at(start, 0), b = at(end, n);
    return brand(oCreate(Blob.prototype), { blob: true, bytes: s.bytes.slice(a, Math.max(a, b)), type: blobType(str(type)) });
  }
  stream() { const b = blobArg(this).bytes; return byteStream(() => b); }
  textStream() { const b = blobArg(this).bytes; return byteStream(() => b).pipeThrough(new win.TextDecoderStream()); }
  async text() { return utf8Text(blobArg(this).bytes).replace(/^\ufeff/, ''); }
  async arrayBuffer() { return blobArg(this).bytes.slice().buffer; }
  async bytes() { return blobArg(this).bytes.slice(); }
}
idl(Blob);
class File extends Blob {
  constructor(parts, name, options = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    super(parts, options);
    const d = dict(options), s = S(this);
    s.name = usv(name);
    s.modified = d.lastModified === undefined ? Math.floor(hNow()) : Math.trunc(+d.lastModified) || 0;
  }
  get name() { return S(this).name; }
  get lastModified() { return S(this).modified; }
  get webkitRelativePath() { return S(this).path ?? ''; }
}
idl(File);
class FileList { constructor() { illegal(); } get length() { return S(this).items.length; } item(index) { if (arguments.length < 1) few(1, 0); return S(this).items[index >>> 0] ?? null; } }
idl(FileList);
oDefine(FileList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });

const ProgressEvent = win.ProgressEvent;
const fire = (o, type, loaded = 0, total = 0, known = false) => dispatch(S(o), o, makeEvent(ProgressEvent, type, { loaded, total, lengthComputable: known }));
class FileReader extends EventTarget {
  constructor() { super(); Object.assign(S(this), { ready: 0, result: null, error: null, turn: 0 }); }
  get readyState() { return S(this).ready; }
  get result() { return S(this).result; }
  get error() { return S(this).error; }
  readAsArrayBuffer(b) { if (arguments.length < 1) few(1, arguments.length); readFile(this, b, (s) => ownBuffer(s.bytes)); }
  readAsText(b, label = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    readFile(this, b, (s) => {
      const n = (label !== undefined && hEncoding(lower(str(label)))) || hEncoding(/charset=([^;]+)/i.exec(s.type)?.[1] ?? '') || 'UTF-8';
      return textOf(s.bytes, n);
    });
  }
  readAsDataURL(b) { if (arguments.length < 1) few(1, arguments.length); readFile(this, b, (s) => `data:${s.type || 'application/octet-stream'};base64,${s.bytes.toBase64()}`); }
  readAsBinaryString(b) { if (arguments.length < 1) few(1, arguments.length); readFile(this, b, (s) => latin1(s.bytes)); }
  abort() { const s = S(this); if (s.ready !== 1) { s.result = null; return; } s.turn++; s.ready = 2; s.result = null; fire(this, 'abort'); if (s.ready !== 1) fire(this, 'loadend'); }
}
idl(FileReader, { constants: { EMPTY: 0, LOADING: 1, DONE: 2 } });
handlerAccessors(FileReader.prototype, ['loadstart', 'progress', 'load', 'abort', 'error', 'loadend']);
const latin1 = (b) => { let t = ''; for (let i = 0; i < b.length; i++) t += String.fromCharCode(b[i]); return t; };
function readFile(reader, blob, make) {
  const s = S(reader), b = blobArg(blob);
  if (s.ready === 1) fail('InvalidStateError', 'The reader is busy');
  s.ready = 1; s.result = null; s.error = null;
  const turn = ++s.turn, n = b.bytes.length;
  addTimer(() => {
    if (s.turn !== turn) return;
    fire(reader, 'loadstart', 0, n, true);
    addTimer(() => {
      if (s.turn !== turn) return;
      if (n) fire(reader, 'progress', n, n, true);
      if (s.turn !== turn) return;
      s.ready = 2; s.result = make(b);
      fire(reader, 'load', n, n, true);
      if (s.ready !== 1) fire(reader, 'loadend', n, n, true);
    }, 0, false, []);
  }, 0, false, []);
}

// ---- FormData

const entryValue = (v, name) => {
  if (!(branded(v) && S(v).blob)) return usv(v);
  const s = S(v);
  if (s.name !== undefined && name === undefined) return v;
  return brand(oCreate(File.prototype), { blob: true, bytes: s.bytes, type: s.type, name: name === undefined ? 'blob' : usv(name), modified: s.modified ?? Math.floor(hNow()) });
};
class FormData {
  constructor(form = undefined, submitter = null) {
    const s = { form: true, list: [] };
    if (form !== undefined) {
      if (!branded(form) || S(form).local !== 'form') throw new TypeError('not a form');
      if (submitter !== null && submitter !== undefined) {
        if (!branded(submitter) || !['submit', 'image'].includes(submitter.type)) throw new TypeError('not a submit button');
        if (submitter.form !== form) fail('NotFoundError', 'The button belongs to another form');
      }
      s.list = formEntries(S(form), submitter ?? null);
    }
    brand(this, s);
  }
  append(name, value, filename) { if (arguments.length < 2) few(2, arguments.length); if (arguments.length > 2) blobArg(value); S(this).list.push([usv(name), entryValue(value, filename)]); }
  delete(name) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), n = usv(name); s.list = s.list.filter((p) => p[0] !== n); }
  get(name) { if (arguments.length < 1) few(1, arguments.length); const n = usv(name); return S(this).list.find((p) => p[0] === n)?.[1] ?? null; }
  getAll(name) { if (arguments.length < 1) few(1, arguments.length); const n = usv(name); return S(this).list.filter((p) => p[0] === n).map((p) => p[1]); }
  has(name) { if (arguments.length < 1) few(1, arguments.length); const n = usv(name); return S(this).list.some((p) => p[0] === n); }
  set(name, value, filename) {
    if (arguments.length < 2) few(2, arguments.length);
    if (arguments.length > 2) blobArg(value);
    const s = S(this), n = usv(name), v = entryValue(value, filename), i = s.list.findIndex((p) => p[0] === n);
    if (i < 0) s.list.push([n, v]); else { s.list[i] = [n, v]; s.list = s.list.filter((p, j) => j <= i || p[0] !== n); }
  }
}
pairIterable(FormData, 'FormData', (s) => s.list);
idl(FormData);
const DIRECTED = new Set(['hidden', 'text', 'search', 'tel', 'url', 'email', 'password', 'submit', 'reset', 'button']);
/** "Constructing the entry list" of a form. */
function formEntries(form, submitter, charset = 'UTF-8') {
  const out = [];
  if (form.building) fail('InvalidStateError', 'The form is being read');
  form.building = true;
  try {
    for (const id of formControls(form, true)) {
      const el = wrap(id), s = S(el), type = el.type;
      if (hMatches(id, ':disabled')) continue;
      if (isFace(s)) { if (!faceDisabled(s)) out.push(...faceEntries(s)); continue; }
      if (hQuery(form.id, 'datalist', true).length && hMatches(id, 'datalist *')) continue;
      if (s.local === 'button' || ['submit', 'reset', 'button', 'image'].includes(type)) { if (el !== submitter) continue; }
      if ((type === 'checkbox' || type === 'radio') && s.local === 'input' && !isChecked(s)) continue;
      const name = hAttr(id, 'name') ?? '';
      if (type === 'image') { const p = name ? `${name}.` : ''; out.push([`${p}x`, '0'], [`${p}y`, '0']); continue; }
      if (name === '') continue;
      if (s.local === 'select') { for (const o of selectedIds(s)) if (!hMatches(o, ':disabled')) out.push([usv(name), usv(wrap(o).value)]); continue; }
      if (type === 'file') { const l = s.files ? S(s.files).items : []; if (l.length) for (const f of l) out.push([usv(name), f]); else out.push([usv(name), new File([], '', { type: 'application/octet-stream' })]); continue; }
      if (s.local === 'object' || s.local === 'output' || s.local === 'fieldset') continue;
      if (type === 'hidden' && lower(name) === '_charset_') { out.push([name, charset]); continue; }
      out.push([usv(name), usv(s.local === 'textarea' ? wrappedText(s) : el.value)]);
      const dir = hAttr(id, 'dirname');
      if (dir && (s.local === 'textarea' || DIRECTED.has(type))) out.push([usv(dir), hMatches(id, ':dir(rtl)') ? 'rtl' : 'ltr']);
    }
    const fd = brand(oCreate(FormData.prototype), { form: true, list: out });
    dispatch(form, form.self, makeEvent(win.FormDataEvent, 'formdata', { bubbles: true, formData: fd }));
    return S(fd).list.slice();
  } finally { form.building = false; }
}
const multipartName = (t) => t.replace(/\r\n?|\n/g, '\r\n').replace(/\n/g, '%0A').replace(/\r/g, '%0D').replace(/"/g, '%22');
function multipart(list, charset = 'UTF-8') {
  const bytes = charset === 'UTF-8' ? utf8 : (t) => new Uint8Array(hEncodeText(charset, t));
  const mark = `----CyberFormBoundary${uuid().replace(/-/g, '').slice(0, 16)}`, parts = [];
  for (const [k, v] of list) {
    const head = `--${mark}\r\nContent-Disposition: form-data; name="${multipartName(k)}"`;
    if (typeof v === 'string') parts.push(bytes(`${head}\r\n\r\n${v.replace(/\r\n?|\n/g, '\r\n')}\r\n`));
    else parts.push(bytes(`${head}; filename="${S(v).name.replace(/\n/g, '%0A').replace(/\r/g, '%0D').replace(/"/g, '%22')}"\r\nContent-Type: ${S(v).type || 'application/octet-stream'}\r\n\r\n`), S(v).bytes, utf8('\r\n'));
  }
  parts.push(utf8(`--${mark}--\r\n`));
  return [concat(parts), `multipart/form-data; boundary=${mark}`];
}
function parseMultipart(bytes, mark) {
  const t = latin1(bytes), out = [], text = (a) => utf8Text(Uint8Array.from(a, (c) => c.charCodeAt(0)));
  const sep = `--${mark}`;
  let i = t.indexOf(sep);
  if (i < 0) return null;
  for (;;) {
    i += sep.length;
    if (t.startsWith('--', i)) return out;
    while (t[i] === ' ' || t[i] === '\t') i++;
    if (!t.startsWith('\r\n', i)) return null;
    const h = t.indexOf('\r\n\r\n', i), e = h < 0 ? -1 : t.indexOf(`\r\n${sep}`, h + 2);
    if (e < 0) return null;
    const head = t.slice(i + 2, h), body = t.slice(h + 4, Math.max(h + 4, e));
    const unq = (x) => text(x.replace(/%0A/gi, '\n').replace(/%0D/gi, '\r').replace(/%22/g, '"'));
    const name = /content-disposition:\s*form-data;.*?\bname="([^"]*)"/i.exec(head), file = /\bfilename="([^"]*)"/i.exec(head), type = /content-type:\s*([^\r\n]+)/i.exec(head);
    if (!name) return null;
    out.push([unq(name[1]), file ? new File([Uint8Array.from(body, (c) => c.charCodeAt(0))], unq(file[1]), { type: type ? type[1] : 'text/plain' }) : text(body)]);
    i = e + 2;
  }
}

// ---- Headers

const TOKEN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;
const trimValue = (v) => v.replace(/^[\t\n\r ]+|[\t\n\r ]+$/g, '');
const byteString = (v) => { const s = `${v}`; if (/[^\x00-\xff]/.test(s)) throw new TypeError('The value has characters over U+00FF'); return s; };
const FORBIDDEN = new Set(['accept-charset', 'accept-encoding', 'available-dictionary', 'dictionary-id', 'access-control-request-headers', 'access-control-request-method', 'access-control-request-private-network', 'connection', 'content-length',
  'cookie', 'cookie2', 'date', 'dnt', 'expect', 'host', 'keep-alive', 'origin', 'referer', 'set-cookie', 'te', 'trailer', 'transfer-encoding', 'upgrade', 'via']);
const forbiddenHeader = (k, v) => { const n = lower(k); return FORBIDDEN.has(n) || n.startsWith('proxy-') || n.startsWith('sec-') || (['x-http-method', 'x-http-method-override', 'x-method-override'].includes(n) && v.split(',').some((m) => ['CONNECT', 'TRACE', 'TRACK'].includes(upper(m.trim())))); };
/** "CORS-safelisted request-header" */
function safelisted(k, v) {
  if (v.length > 128) return false;
  const bad = /[\x00-\x08\x0a-\x1f"():<>?@[\\\]{}\x7f]/;
  switch (lower(k)) {
    case 'accept': return !bad.test(v);
    case 'accept-language': case 'content-language': return /^[0-9A-Za-z *,\-.;=]*$/.test(v);
    case 'content-type': return !bad.test(v) && ['application/x-www-form-urlencoded', 'multipart/form-data', 'text/plain'].includes(lower(v.split(';')[0].trim()));
    case 'range': { const m = /^bytes=(\d+)-(\d*)$/.exec(v); return m !== null && (m[2] === '' || +m[2] >= +m[1]); }
    default: return false;
  }
}
class Headers {
  constructor(init = undefined) {
    const s = brandHeaders(this, 'none');
    if (init !== undefined) fillHeaders(s, init);
  }
  append(k, v) { if (arguments.length < 2) few(2, arguments.length); appendHeader(S(this), byteString(k), trimValue(byteString(v))); }
  delete(k) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), n = byteString(k);
    if (!TOKEN.test(n)) throw new TypeError('Bad header name');
    if (s.guard === 'immutable') throw new TypeError('The headers cannot be changed');
    if (s.guard === 'request' && forbiddenHeader(n, '')) return;
    if (s.guard === 'request-no-cors' && !['accept', 'accept-language', 'content-language', 'content-type', 'range'].includes(lower(n))) return;
    s.list = s.list.filter((h) => lower(h[0]) !== lower(n));
  }
  get(k) { if (arguments.length < 1) few(1, arguments.length); const n = byteString(k); if (!TOKEN.test(n)) throw new TypeError('Bad header name'); return getHeader(S(this), n); }
  getSetCookie() { return S(this).list.filter((h) => lower(h[0]) === 'set-cookie').map((h) => h[1]); }
  has(k) { if (arguments.length < 1) few(1, arguments.length); const n = byteString(k); if (!TOKEN.test(n)) throw new TypeError('Bad header name'); return getHeader(S(this), n) !== null; }
  set(k, v) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this), n = byteString(k), x = trimValue(byteString(v));
    if (!headerAllowed(s, n, x)) return;
    setHeader(s, n, x);
  }
}
pairIterable(Headers, 'Headers', (s) => {
  const names = [...new Set(s.list.map((h) => lower(h[0])))].sort(), out = [];
  for (const n of names) { if (n === 'set-cookie') for (const h of s.list) { if (lower(h[0]) === n) out.push([n, h[1]]); } else out.push([n, getHeader(s, n)]); }
  return out;
});
idl(Headers);
const brandHeaders = (o, guard) => { const s = { list: [], guard }; brand(o, s); return s; };
const newHeaders = (guard, list = []) => { const o = oCreate(Headers.prototype); brandHeaders(o, guard).list = list.map((h) => h.slice()); return o; };
const getHeader = (s, n) => { const l = s.list.filter((h) => lower(h[0]) === lower(n)); return l.length ? l.map((h) => h[1]).join(', ') : null; };
function setHeader(s, n, v) { const i = s.list.findIndex((h) => lower(h[0]) === lower(n)); if (i < 0) s.list.push([n, v]); else { s.list[i] = [s.list[i][0], v]; s.list = s.list.filter((h, j) => j <= i || lower(h[0]) !== lower(n)); } }
function headerAllowed(s, k, v) {
  if (!TOKEN.test(k)) throw new TypeError('Bad header name');
  if (/[\0\r\n]/.test(v)) throw new TypeError('Bad header value');
  if (s.guard === 'immutable') throw new TypeError('The headers cannot be changed');
  if (s.guard === 'request' && forbiddenHeader(k, v)) return false;
  if (s.guard === 'response' && ['set-cookie', 'set-cookie2'].includes(lower(k))) return false;
  if (s.guard === 'request-no-cors' && (lower(k) === 'range' || !safelisted(k, v))) return false;
  return true;
}
function appendHeader(s, k, v) {
  if (!TOKEN.test(k)) throw new TypeError('Bad header name');
  if (s.guard === 'request-no-cors' && !/[\0\r\n]/.test(v)) { const old = getHeader(s, k); if (!headerAllowed(s, k, old === null ? v : `${old}, ${v}`)) return; } else if (!headerAllowed(s, k, v)) return;
  // The same name keeps its first spelling.
  s.list.push([s.list.find((h) => lower(h[0]) === lower(k))?.[0] ?? k, v]);
}
function fillHeaders(s, init) {
  if (typeof init !== 'object' && typeof init !== 'function' || init === null) throw new TypeError('The headers are not an object');
  for (const [k, v] of pairs(init, byteString)) appendHeader(s, k, trimValue(v));
}

// ---- bodies

/** "Extract a body": { bytes or stream, type }. */
function extractBody(v) {
  if (branded(v)) {
    const s = S(v);
    if (s.blob) return { bytes: s.bytes, type: s.type || null };
    if (s.form) { const [bytes, type] = multipart(s.list); return { bytes, type }; }
    if (s.list && s.url !== undefined) return { bytes: utf8(formText(s.list)), type: 'application/x-www-form-urlencoded;charset=UTF-8' };
    if (s.rs) { if (s.disturbed || s.reader) throw new TypeError('The stream was already used'); return { stream: v, type: null }; }
  }
  const b = bytesOf(v);
  if (b) return { bytes: b, type: null };
  return { bytes: utf8(usv(v)), type: 'text/plain;charset=UTF-8' };
}
const bodyUsed = (s) => { const stream = s.bodyStream ?? s.body?.stream; return s.used || (stream ? S(stream).disturbed : false); };
function bodyMembers(C, typeOf) {
  /** Reads the whole body once. */
  const consume = async (o, make, name) => {
    const s = S(o), from = new Error();
    if (s.headers === undefined) throw new TypeError('Illegal invocation');
    const stream = s.bodyStream ?? s.body?.stream;
    if (s.body?.error && !(stream && S(stream).reader)) throw s.body.error;
    if (bodyUsed(s) || (stream && S(stream).reader)) throw new TypeError('The body was already read');
    if (s.body === null) return make(new Uint8Array(0), s);
    s.used = true;
    if (s.body.error) throw s.body.error;
    let bytes;
    // (The bytes do not go through a promise: a page that has changed `Object.prototype` could see them.)
    if (stream) await new Promise((ok, no) => readWhole(stream, (b) => { bytes = b; ok(); }, no)); else bytes = s.body.bytes;
    // ("Fully read": what comes next is a task of its own, after everything that already waits for the answer itself.)
    if (!S(win).dead) await new Promise((ok) => { addTimer(() => { settling(`${C.name}.${name}`, true, from); ok(); }, 0, false, []); });
    if (s.body.error) throw s.body.error;
    return make(bytes, s);
  };
  mixin([C], {
    get body() {
      const s = S(this);
      if (s.body === null) return null;
      if (!s.bodyStream) { const used = s.used; s.bodyStream = s.body.stream ?? byteStream(() => { if (s.body.error) throw s.body.error; return s.body.bytes; }); if (used && !S(s.bodyStream).reader) { const r = S(s.bodyStream); newReader(r); r.disturbed = true; readableClose(r); } }
      return s.bodyStream;
    },
    get bodyUsed() { const s = S(this); return s.body !== null && bodyUsed(s); },
    arrayBuffer() { return consume(this, (b) => b.slice().buffer, 'arrayBuffer'); },
    blob() { return consume(this, (b, s) => brand(oCreate(Blob.prototype), { blob: true, bytes: b.slice(), type: bodyMime(s) }), 'blob'); },
    bytes() { return consume(this, (b) => b.slice(), 'bytes'); },
    json() { return consume(this, (b) => JSON.parse(utf8Text(b).replace(/^\ufeff/, '')), 'json'); },
    text() { return consume(this, (b) => utf8Text(b).replace(/^\ufeff/, ''), 'text'); },
    /** The text, as it comes. */
    textStream() {
      const s = S(this), b = this.body;
      if (b === null) return byteStream(() => new Uint8Array(0)).pipeThrough(new win.TextDecoderStream());
      if (bodyUsed(s) || S(b).reader) throw new TypeError('The body was already read');
      return b.pipeThrough(new win.TextDecoderStream());
    },
    formData() {
      return consume(this, (b, s) => {
        const t = extractType(S(s.headers).list), essence = t?.essence;
        let list = null;
        if (essence === 'multipart/form-data') { const m = t.params.get('boundary'); if (m !== undefined) list = parseMultipart(b, m); } else if (essence === 'application/x-www-form-urlencoded') list = parseForm(utf8Text(b));
        if (!list) throw new TypeError('The body is not a form');
        return brand(oCreate(FormData.prototype), { form: true, list });
      }, 'formData');
    },
  });
}
/** `typeOf`, where that name means something else. */
const extractType = (headers) => typeOf(headers);
const bodyMime = (s) => { const m = extractType(S(s.headers).list); return m === null ? '' : mimeText(m); };
/** A media type as `Blob.type` shows it. */
function blobMime(t) {
  if (t === null) return '';
  const m = parseMime(t);
  return m === null ? '' : mimeText(m);
}
function parseMime(t) {
  const x = t.replace(/^[\t\n\r ]+|[\t\n\r ]+$/g, ''), end = x.indexOf(';') < 0 ? x.length : x.indexOf(';'), m = /^([^/]+)\/([^/]+)$/.exec(x.slice(0, end).replace(/[\t\n\r ]+$/, ''));
  if (!m || !TOKEN.test(m[1]) || !TOKEN.test(m[2])) return null;
  const params = new Map(), till = (i, set) => { while (i < x.length && !set.includes(x[i])) i++; return i; };
  for (let i = end; i < x.length;) {
    i++;
    while (i < x.length && '\t\n\r '.includes(x[i])) i++;
    let j = till(i, ';=');
    const k = lower(x.slice(i, j));
    i = j;
    if (x[i] !== '=') continue;
    i++;
    if (i >= x.length) break;
    let v = '';
    if (x[i] === '"') {
      for (i++; i < x.length && x[i] !== '"'; i++) { if (x[i] === '\\' && i + 1 < x.length) i++; v += x[i]; }
      i = till(i, ';');
    } else { j = till(i, ';'); v = x.slice(i, j).replace(/[\t\n\r ]+$/, ''); i = j; if (v === '') continue; }
    if (TOKEN.test(k) && /^[\t\x20-\x7e\x80-\xff]*$/.test(v) && !params.has(k)) params.set(k, v);
  }
  return { essence: `${lower(m[1])}/${lower(m[2])}`, params };
}
/** "Extract a MIME type": from all the Content-Type headers together; the last good one counts, and keeps the charset of the
 *  one before it when they are of the same kind. Null = none. */
function typeOf(headers) {
  const text = headerOf(headers, 'content-type');
  let out = null, charset = null;
  for (const part of text === null ? [] : text.match(/(?:[^,"]|"(?:[^"\\]|\\.)*"?)+/g) ?? []) {
    const m = parseMime(part);
    if (m === null || m.essence === '*/*') continue;
    if (out === null || m.essence !== out.essence) charset = m.params.get('charset') ?? null;
    else if (m.params.has('charset')) charset = m.params.get('charset');
    else if (charset !== null) m.params.set('charset', charset);
    out = m;
  }
  return out;
}
const mimeText = (m) => m.essence + [...m.params].map(([k, v]) => `;${k}=${TOKEN.test(v) ? v : `"${v.replace(/(["\\])/g, '\\$1')}"`}`).join('');

// ---- Request, Response

const METHODS = new Set(['DELETE', 'GET', 'HEAD', 'OPTIONS', 'POST', 'PUT']);
const methodName = (m) => { const t = byteString(m); if (!TOKEN.test(t)) throw new TypeError(`'${t}' is not a valid HTTP method.`); const u = upper(t); if (['CONNECT', 'TRACE', 'TRACK'].includes(u)) throw new TypeError(`'${t}' is not allowed`); return METHODS.has(u) ? u : t; };
const oneOf = (v, list, what) => { const t = str(v); if (!list.includes(t)) throw new TypeError(`'${t}' is not a valid ${what}`); return t; };
const POLICIES = ['', 'no-referrer', 'no-referrer-when-downgrade', 'same-origin', 'origin', 'strict-origin', 'origin-when-cross-origin', 'strict-origin-when-cross-origin', 'unsafe-url'];
/** An address with a new line and a `<` in it has swallowed a piece of the page: somebody wants to carry it away ("dangling markup"). */
const dangles = (t) => { const x = t.replace(/^[\0-\x20]+|[\0-\x20]+$/g, ''); return x.includes('<') && /[\t\n\r]/.test(x); };
class Request {
  constructor(input, init = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const d = dict(init);
    let s, from = null;
    if (branded(input) && S(input).method !== undefined && S(input).headers) { from = S(input); s = { ...from, headers: null, body: from.body, bodyStream: undefined, used: false, dest: '', reload: false, inWorker: undefined }; } else {
      const u = hUrlParse(usv(input), baseUrl(S(document)));
      if (u === null) throw new TypeError(`Failed to parse URL from ${str(input)}`);
      if (u[USERNAME] !== '' || u[PASSWORD] !== '') throw new TypeError('The address has a user name or a password');
      s = { method: 'GET', dangling: dangles(str(input)), blob: blobHere(u[HREF]) ?? null, url: u[HREF], mode: 'cors', credentials: 'same-origin', cache: 'default', redirect: 'follow', referrer: 'about:client', referrerPolicy: '', integrity: '', keepalive: false, duplex: 'half', body: null, signal: null };
    }
    if (d.window !== undefined && d.window !== null) throw new TypeError('window can only be null');
    const changed = Object.keys(d).length > 0;
    if (changed && s.mode === 'navigate') s.mode = 'same-origin';
    if (changed) s.first = undefined;
    if (from && changed) { s.referrer = 'about:client'; s.referrerPolicy = ''; }
    if (d.referrer !== undefined) { const r = usv(d.referrer); if (r === '') s.referrer = ''; else { const u = hUrlParse(r, baseUrl(S(document))); if (u === null) throw new TypeError('Bad referrer'); s.referrer = u[HREF] === 'about:client' || u[ORIGIN] !== originText(S(document)) ? 'about:client' : u[HREF]; } }
    if (d.referrerPolicy !== undefined) s.referrerPolicy = oneOf(d.referrerPolicy, POLICIES, 'referrerPolicy');
    if (d.mode !== undefined) { s.mode = oneOf(d.mode, ['navigate', 'same-origin', 'no-cors', 'cors'], 'mode'); if (s.mode === 'navigate') throw new TypeError('mode cannot be navigate'); }
    if (d.credentials !== undefined) s.credentials = oneOf(d.credentials, ['omit', 'same-origin', 'include'], 'credentials');
    if (d.cache !== undefined) s.cache = oneOf(d.cache, ['default', 'no-store', 'reload', 'no-cache', 'force-cache', 'only-if-cached'], 'cache');
    if (s.cache === 'only-if-cached' && s.mode !== 'same-origin') throw new TypeError('only-if-cached needs the mode same-origin');
    if (d.redirect !== undefined) s.redirect = oneOf(d.redirect, ['follow', 'error', 'manual'], 'redirect');
    if (d.integrity !== undefined) s.integrity = str(d.integrity);
    if (d.keepalive !== undefined) s.keepalive = !!d.keepalive;
    if (d.method !== undefined) s.method = methodName(d.method);
    let signal = from ? from.signal : null;
    if (d.signal !== undefined) { signal = d.signal; if (signal !== null && !(branded(signal) && S(signal).aborted !== undefined)) throw new TypeError('signal is not an AbortSignal'); }
    if (d.priority !== undefined) oneOf(d.priority, ['high', 'low', 'auto'], 'priority');
    if (s.mode === 'no-cors' && !['GET', 'HEAD', 'POST'].includes(s.method)) throw new TypeError('The method is not allowed with no-cors');
    s.headers = newHeaders(s.mode === 'no-cors' ? 'request-no-cors' : 'request');
    const given = d.headers !== undefined ? d.headers : null;
    if (given !== null) fillHeaders(S(s.headers), given); else if (from) for (const [k, v] of S(from.headers).list) appendHeader(S(s.headers), k, v);
    if (d.duplex !== undefined && str(d.duplex) !== 'half') throw new TypeError('duplex must be "half"');
    const body = d.body;
    if (((body !== undefined && body !== null) || (from && from.body !== null && body === undefined)) && (s.method === 'GET' || s.method === 'HEAD')) throw new TypeError(`A ${s.method} request cannot have a body`);
    if (body !== undefined && body !== null) {
      const b = extractBody(body);
      if (b.stream && d.duplex === undefined) throw new TypeError('A stream body needs duplex: "half"');
      if (b.stream && s.mode !== 'same-origin' && s.mode !== 'cors') throw new TypeError('A stream body needs the mode cors or same-origin');
      s.body = b;
      if (b.type && getHeader(S(s.headers), 'content-type') === null) appendHeader(S(s.headers), 'Content-Type', b.type);
    } else if (from && from.body !== null && body === undefined) {
      if (bodyUsed(from) || (from.bodyStream && S(from.bodyStream).reader)) throw new TypeError('The body was already read');
      if (from.bodyStream) { s.body = { stream: from.bodyStream }; from.bodyStream = undefined; }
      from.used = true;
    } else if (body === null) s.body = null;
    s.signal = signal === null ? newSignal() : AbortSignal.any([signal]);
    brand(this, s);
  }
  get method() { return S(this).method; } get url() { return S(this).url; } get headers() { return S(this).headers; } get destination() { return S(this).dest ?? ''; }
  get referrer() { return S(this).referrer; } get referrerPolicy() { return S(this).referrerPolicy; } get mode() { return S(this).mode; } get credentials() { return S(this).credentials; }
  get cache() { return S(this).cache; } get redirect() { return S(this).redirect; } get integrity() { return S(this).integrity; } get keepalive() { return S(this).keepalive; }
  get isReloadNavigation() { return !!S(this).reload; } get isHistoryNavigation() { S(this); return false; } get signal() { return S(this).signal; } get duplex() { S(this); return 'half'; }
  clone() {
    const s = S(this);
    if (bodyUsed(s) || (s.bodyStream && S(s.bodyStream).reader)) throw new TypeError('The body was already read');
    const c = { ...s, headers: newHeaders(S(s.headers).guard, S(s.headers).list), signal: AbortSignal.any([s.signal]) };
    cloneBody(s, c);
    return brand(oCreate(Request.prototype), c);
  }
}
function cloneBody(s, c) {
  if (s.body && (s.bodyStream || s.body.stream)) { const [a, b] = teeStream(S(s.bodyStream ?? s.body.stream), true); s.bodyStream = a; s.body = { ...s.body, stream: a }; c.bodyStream = b; c.body = { ...s.body, stream: b }; }
}
bodyMembers(Request, (s) => getHeader(S(s.headers), 'content-type'));
idl(Request);

const NULL_BODY = new Set([101, 103, 204, 205, 304]);
class Response {
  constructor(body = null, init = undefined) {
    const s = { type: 'default', url: '', redirected: false, status: 200, statusText: '', headers: newHeaders('response'), body: null, used: false };
    const b = body === null ? null : extractBody(body);
    fillResponse(s, b, init);
    brand(this, s);
  }
  static error() { return brand(oCreate(Response.prototype), { type: 'error', url: '', redirected: false, status: 0, statusText: '', headers: newHeaders('immutable'), body: null, used: false }); }
  static redirect(url, status = 302) {
    if (arguments.length < 1) few(1, arguments.length);
    const u = hUrlParse(usv(url), baseUrl(S(document))), n = status & 0xffff;
    if (u === null) throw new TypeError('Bad address');
    if (![301, 302, 303, 307, 308].includes(n)) throw new RangeError('Not a redirect status');
    return brand(oCreate(Response.prototype), { type: 'default', url: '', redirected: false, status: n, statusText: '', headers: newHeaders('immutable', [['Location', u[HREF]]]), body: null, used: false });
  }
  static json(data, init = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const t = JSON.stringify(data);
    if (t === undefined) throw new TypeError('The value cannot be written as JSON');
    const s = { type: 'default', url: '', redirected: false, status: 200, statusText: '', headers: newHeaders('response'), body: null, used: false };
    fillResponse(s, { bytes: utf8(t), type: 'application/json' }, init);
    return brand(oCreate(Response.prototype), s);
  }
  get type() { return S(this).type; } get url() { return S(this).url.replace(/#.*$/, ''); } get redirected() { return S(this).redirected; } get status() { return S(this).status; }
  get ok() { const n = S(this).status; return n >= 200 && n <= 299; } get statusText() { return S(this).statusText; } get headers() { return S(this).headers; }
  clone() {
    const s = S(this);
    if (bodyUsed(s) || (s.bodyStream && S(s.bodyStream).reader)) throw new TypeError('The body was already read');
    const c = { ...s, headers: newHeaders(S(s.headers).guard, S(s.headers).list) };
    cloneBody(s, c);
    return brand(oCreate(Response.prototype), c);
  }
}
function fillResponse(s, b, init) {
  const d = dict(init), status = d.status === undefined ? 200 : d.status & 0xffff;
  const text = d.statusText === undefined ? '' : byteString(d.statusText);
  if (status < 200 || status > 599) throw new RangeError(`The status provided (${status}) is outside the range [200, 599].`);
  if (!/^[\t\x20-\x7e\x80-\xff]*$/.test(text)) throw new TypeError('Bad status text');
  s.status = status; s.statusText = text;
  if (d.headers !== undefined) fillHeaders(S(s.headers), d.headers);
  if (b === null) return;
  if (NULL_BODY.has(status)) throw new TypeError('This status has no body');
  s.body = b;
  if (b.type && getHeader(S(s.headers), 'content-type') === null) S(s.headers).list.push(['Content-Type', b.type]);
}
bodyMembers(Response, (s) => getHeader(S(s.headers), 'content-type'));
idl(Response);

// ---- fetching: the rules are here, the page engine makes one exchange at a time (it does not follow redirects)

/** (Libraries go by this text when they try again; why it failed is for who looks for a mistake.) */
const networkError = (why) => { const e = new PlainTypeError('Failed to fetch'); failures.set(e, why); return e; };
const failures = new WeakMap();
/** One exchange: resolves to { status, text, headers, bytes }, or rejects. Returns a function that stops it. */
function exchange(r, done) {
  const id = ++X.requestId;
  X.requests.set(id, { done, feed: null, view: r.view });
  hRequest(id, r.method, r.url, r.headers.map(([k, v]) => `${k}: ${v}`).join('\n'), r.bytes ? r.bytes.slice().buffer : null, r.cookies, r.side ?? 0, r.cache ?? 'default', r.part ?? '');
  return () => { if (X.requests.delete(id)) hCancel(id); };
}
const headerList = (text) => (text === '' ? [] : text.split('\n').map((l) => { const i = l.indexOf(':'); return [l.slice(0, i), trimValue(l.slice(i + 1))]; }));
/** "Abort a document": what its scripts wait for does not come any more. (They hear of it in a task.) */
function stopRequests(w) {
  for (const [id, r] of [...X.requests]) if (r.view === w && X.requests.delete(id)) { hCancel(id); addTimer(() => { if (r.feed) r.feed.finish('stopped'); else r.done({ error: 'stopped', stopped: true }); }, 0, false, []); }
}
/** Called by bridge.rs when an exchange ends. `status` 0 = it failed, `text` says why. */
function networkAnswer(id, status, text, headers, bytes) {
  const r = X.requests.get(id);
  if (r?.view && heldFor(r.view, () => networkAnswer(id, status, text, headers, bytes))) return;
  X.requests.delete(id);
  if (!r) return;
  if (r.feed) { if (status === 0) r.feed.finish(text); return; }
  r.done(status === 0 ? { error: text } : { status, text, headers: headerList(headers), bytes: new Uint8Array(bytes) });
}
/** An answer that comes piece by piece: its beginning, then the bytes, then the end (`error` null = it is whole). */
function networkStart(id, status, text, headers) {
  const r = X.requests.get(id);
  if (!r || r.feed) return;
  if (r.view && heldFor(r.view, () => networkStart(id, status, text, headers))) return;
  r.feed = newFeed(() => { if (X.requests.delete(id)) hCancel(id); });
  r.done({ status, text, headers: headerList(headers), feed: r.feed });
}
function networkData(id, bytes) { const r = X.requests.get(id); if (r?.view && heldFor(r.view, () => networkData(id, bytes))) return; X.requests.get(id)?.feed?.add(new Uint8Array(bytes)); }
function networkEnd(id, error) { const r = X.requests.get(id); if (r?.view && heldFor(r.view, () => networkEnd(id, error))) return; X.requests.delete(id); if (r) { if (r.feed) r.feed.finish(error); else r.done({ error: error ?? 'no answer' }); } }
/** The bytes of an answer on their way: they wait here until somebody reads them with `read(data, end)`. */
function newFeed(stop) {
  const waiting = [];
  let sink = null, over = false, error = null, size = 0;
  return {
    /** Called with the number of bytes when all have come. */
    ended: undefined,
    add(b) { if (over) return; size += b.length; if (sink) sink.data(b); else waiting.push(b); },
    finish(e) { if (over) return; over = true; error = e; this.ended?.(size); if (sink) sink.end(e); },
    read(data, end) { sink = { data, end }; for (const b of waiting.splice(0)) data(b); if (over) end(error); },
    drop() { if (!over) { over = true; waiting.length = 0; sink = null; stop(); } },
  };
}
const REDIRECTS = new Set([301, 302, 303, 307, 308]);
const originOfUrl = (u) => hUrlParse(u, null)?.[ORIGIN] ?? 'null';
/** The `Location` of a redirect: its bytes are UTF-8. */
const placeIn = (headers) => { const t = headerOf(headers, 'location'); return t === null || !/[\x80-\xff]/.test(t) ? t : utf8Text(Uint8Array.from(t, (c) => c.charCodeAt(0))); };
const headerOf = (list, n) => { const l = list.filter((h) => lower(h[0]) === n); return l.length ? l.map((h) => h[1]).join(', ') : null; };
const SAFELISTED_RESPONSE = new Set(['cache-control', 'content-language', 'content-length', 'content-type', 'expires', 'last-modified', 'pragma']);
/**
 * The "main fetch" with redirects and CORS. `r`: { method, url, headers, bytes, mode, credentials, redirect, origin, referrer, forcePreflight };
 * for files of the page itself (74-incarcare.js) also { doc, dest, top, inside, user, inner: the answer is for us, not for a script }.
 * `end` gets { error } or { status, text, headers, bytes, url, redirected, type }. Returns a function that stops it.
 */
/** The media type and the bytes of a `data:` address; a text = why it is not a good one. */
function readData(url) {
  const m = /^data:([^,]*),(.*)$/s.exec(url.replace(/#.*$/s, ''));
  if (!m) return 'bad data address';
  let type = m[1].replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, ''), data = hPercentBytes(m[2]);
  if (/; *base64$/i.test(type)) {
    type = type.replace(/; *base64$/i, '');
    const t = latin1(new Uint8Array(data)).replace(/[\t\n\f\r ]/g, '');
    const bare = t.length % 4 === 0 ? t.replace(/==?$/, '') : t;
    if (bare.length % 4 === 1 || /[^A-Za-z0-9+/]/.test(bare)) return 'bad base64';
    data = Uint8Array.fromBase64(bare).buffer;
  }
  if (type.startsWith(';')) type = `text/plain${type}`;
  return { mime: parseMime(type), data };
}
/** The same, only if it was made under this site (`partHere`). */
const blobHere = (url) => {
  if (!url.startsWith('blob:')) return undefined;
  const u = url.split('#')[0], part = X.blobParts?.get(u);
  // (`ownBlobs`: a frame that has been given those of its site, by `requestStorageAccess`.)
  return (part === partHere() && workerAllowed(url)) || S(document).url.split('#')[0] === u || (part !== undefined && S(win).ownBlobs && part === ownSite() && workerAllowed(url)) ? blobAt(url) : undefined;
};
const blobAt = (url) => (url.startsWith('blob:') ? X.blobs.get(url.split('#')[0]) : undefined);
/** The headers of another site's answer that scripts may read. */
function exposed(h, credentials) {
  // (One bad name, and the whole list says nothing.)
  let open = (headerOf(h, 'access-control-expose-headers') ?? '').split(',').map((x) => lower(x.replace(/^[\t ]+|[\t ]+$/g, ''))).filter((x) => x !== '');
  if (!open.every((x) => TOKEN.test(x))) open = [];
  return h.filter((x) => SAFELISTED_RESPONSE.has(lower(x[0])) || open.includes(lower(x[0])) || (open.includes('*') && !credentials));
}
// ---- files asked for before their turn (`<link rel=preload>`, the look ahead of the parser): whoever needs them later takes
// them from `early` of the document: what was asked → { x: the answer, waiting }.

const earlyKey = (r) => `${r.dest ?? ''} ${r.mode} ${r.credentials} ${r.url.replace(/#.*$/s, '')}`;
/** Asks for a file early, if it is not on its way already. */
function askEarly(r) {
  const d = r.doc, k = earlyKey(r), list = (d.early ??= new Map()), old = list.get(k);
  if (old) { if (r.blocking) old.r.blocking = true; return old; }
  const e = { x: null, waiting: [], stop: undefined, integrity: r.integrity ?? '', r: { method: 'GET', headers: [], bytes: null, redirect: 'follow', inner: true, fresh: true, wants: r.integrity, ...r } };
  list.set(k, e);
  e.stop = doFetch(e.r, (a) => {
    const done = (x) => {
      // A file that is not the expected one is not given to anybody (a module is brought again).
      if (r.integrity && !r.module && x.error === undefined && !fitsWants(r.integrity, x)) x = { error: 'the content is not the expected one (integrity)' };
      e.x = x;
      for (const f of e.waiting.splice(0)) f(x);
    };
    if (a.feed) gather(a.feed, (bytes, error) => done(error === null ? { ...a, feed: undefined, bytes } : { error })); else done(a);
  });
  return e;
}
/** The answer of a file asked for early goes to this request; null = there is none for it. */
function takeEarly(r, end) {
  if ((r.method ?? 'GET') !== 'GET' || r.bytes || r.headers?.length || r.cache === 'no-store' || r.cache === 'reload' || r.streamed) return null;
  const k = earlyKey(r), e = r.doc.early.get(k);
  if (!e) return null;
  // Each is used once; a picture, as often as the page wants.
  if (r.dest !== 'image') r.doc.early.delete(k);
  let wanted = true;
  if (r.blocking) e.r.blocking = true;
  const give = (x) => {
    if (!wanted) return;
    if (x.error === undefined && !r.inner) {
      if (x.type === 'opaque') x = { status: 0, text: '', headers: [], bytes: null, url: '', redirected: false, type: 'opaque' };
      else if (x.type === 'cors') x = { ...x, headers: exposed(x.headers, r.credentials === 'include') };
    }
    end({ ...x, early: true });
  };
  if (e.x) addTimer(() => give(e.x), 0, false, []); else e.waiting.push(give);
  return () => { wanted = false; };
}
/** "CORS-unsafe request-header names", sorted: too much of what is allowed is not allowed either. */
function unsafeNames(headers) {
  const much = headers.reduce((n, [k, v]) => n + (safelisted(k, v) ? v.length : 0), 0) > 1024;
  return headers.filter(([k, v]) => much || !safelisted(k, v)).map((h) => lower(h[0])).sort();
}
/** The question asked before a request that the other site may not expect. */
function askHeaders(method, origin, unsafe, ref, r, urls) {
  const ask = [['Accept', '*/*'], ['Access-Control-Request-Method', method], ['Origin', origin]];
  if (unsafe.length) ask.push(['Access-Control-Request-Headers', [...new Set(unsafe)].join(',')]);
  if (ref !== null) ask.push(['Referer', ref]);
  fetchMetadata(ask, { ...r, dest: '' }, urls);
  return ask;
}
/** Does the answer let our origin read it? */
const letsIn = (h, origin, credentials) => { const o = headerOf(h, 'access-control-allow-origin'); if (o === '*' && !credentials) return true; return o === origin && (!credentials || headerOf(h, 'access-control-allow-credentials') === 'true'); };
// What other sites have allowed is remembered for a while (`Access-Control-Max-Age`): the same question is not asked again.
const asKey = (origin, url, credentials, part) => `${origin} ${part} ${credentials} ${url.replace(/#.*$/s, '')}`;
/** Has the other site allowed this already? `force` = even a plain method has to have been allowed. */
function wasAllowed(key, method, unsafe, force) {
  const l = X.allowedBefore?.get(key);
  if (!l) return false;
  if (l.until <= hNow()) { X.allowedBefore.delete(key); return false; }
  return (l.methods.has(method) || l.methods.has('*') || (!force && ['GET', 'HEAD', 'POST'].includes(method))) && unsafe.every((n) => l.names.has(n) || (l.names.has('*') && n !== 'authorization'));
}
function rememberAllowed(key, a, method, credentials, force) {
  const words = (n) => (headerOf(a.headers, n) ?? '').split(',').map((x) => x.trim()).filter((x) => x !== ''), methods = words('access-control-allow-methods'), said = (headerOf(a.headers, 'access-control-max-age') ?? '').trim();
  const age = /^-?\d+$/.test(said) ? Math.max(0, Math.min(+said, 7200)) : 5, all = (X.allowedBefore ??= new Map());
  if (methods.length === 0 && force) methods.push(method);
  if (age === 0) { all.delete(key); return; }
  if (all.size > 500) all.clear();
  const star = (x) => x !== '*' || !credentials;
  all.set(key, { until: hNow() + age * 1000, methods: new Set(methods.filter(star)), names: new Set(words('access-control-allow-headers').map(lower).filter(star)) });
}
/** Does the answer to the question let the request go? */
function maySend(a, method, unsafe, origin, credentials) {
  const words = (n) => (headerOf(a.headers, n) ?? '').split(',').map((x) => x.trim()), methods = words('access-control-allow-methods'), names = words('access-control-allow-headers').map(lower);
  return [...methods, ...names].every((x) => x === '' || TOKEN.test(x)) && a.status >= 200 && a.status <= 299 && letsIn(a.headers, origin, credentials)
    && (['GET', 'HEAD', 'POST'].includes(method) || methods.includes(method) || (methods.includes('*') && !credentials))
    && unsafe.every((n) => names.includes(n) || (names.includes('*') && !credentials && n !== 'authorization'));
}
function doFetch(r, end) {
  if (r.doc === undefined) r = { ...r, doc: S(document) };
  const begun = hNow();
  // Do all the sites on the way let the times be seen (`Timing-Allow-Origin`)?
  let open = true, moved = 0;
  const nav = r.mode === 'navigate', urls = [];
  let policy = r.referrerPolicy || (r.doc ? policyOf(r.doc) : '');
  let stop = () => {}, stopped = false, hops = 0, service = null, noService = false;
  const fin = (x) => {
    if (stopped) return;
    stopped = true;
    if (service) x.service = service;
    x.times = { r, x, url: urls[0] ?? url, begun, moved, hops, came: hNow(), open, size: 0 };
    if (!x.early && !(nav && notShown(x)) && r.doc?.view && !r.top && r.dest !== 'report' && /^http/.test(urls[0] ?? '')) {
      const t = { r, x, url: urls[0], begun, moved, hops, came: hNow(), open }, w = r.doc.view;
      if (x.feed) x.feed.ended = (size) => { if (!S(w).dead) S(w).api.timing({ ...t, size }); }; else S(w).api.timing({ ...t, size: x.bytes?.length ?? 0 });
    }
    end(x);
  };
  const later = (x) => { addTimer(() => fin(x), 0, false, []); };
  let { method, url, headers, bytes } = r, tainted = false, origin = r.origin;
  const step = () => {
    let p = hUrlParse(url, null);
    if (p === null) { later({ error: 'bad address' }); return; }
    const guard = nav ? (r.top ? null : r.inside) : r.doc, seen = r.dest === 'object' || r.dest === 'embed' ? urls[0] ?? url : nav && guard && p[ORIGIN] !== originOf(guard) && /^http/.test(url) ? p[ORIGIN] : nav ? url : urls[0] ?? url;
    if (X.policed) policyStops(guard, r, p, seen, hops, true);
    if (r.doc && r.dest !== 'report') { const u = upgraded(nav && !r.form ? guard : r.doc, r, p); if (u !== p[HREF]) { url = u; p = hUrlParse(url, null); } }
    urls.push(url);
    const scheme = p[PROTOCOL];
    if (X.policed && policyStops(guard, r, p, seen, hops, false)) { later({ error: 'the policy of the page (CSP)', policy: true }); return; }
    if (X.policed && r.form && hops > 0 && goingStops(r.doc, url, true, null, hops, urls[0])) { later({ error: 'the policy of the page (CSP)', policy: true }); return; }
    if (hops === 0 && r.doc?.sumRules && sumRulesStop(r.doc, r, url, !!r.fresh)) { later({ error: 'the site wants every such file checked (Integrity-Policy)', policy: true }); return; }
    if (scheme === 'data:') {
      const x = readData(url);
      if (typeof x === 'string') { later({ error: x }); return; }
      const { mime, data } = x;
      later({ status: 200, text: 'OK', headers: [['Content-Type', mime ? mimeText(mime) : 'text/plain;charset=US-ASCII']], bytes: method === 'HEAD' ? new Uint8Array(0) : new Uint8Array(data), url, redirected: hops > 0, type: 'basic' });
      return;
    }
    if (scheme === 'blob:') {
      const b = r.blob === null ? undefined : r.blob ?? blobAt(url);
      if (!b || method !== 'GET') { later({ error: 'unknown blob address' }); return; }
      const range = headerOf(headers, 'range');
      let data = b.bytes, status = 200;
      const extra = [];
      if (range !== null) {
        const m = /^bytes[\t ]*=[\t ]*(\d*)[\t ]*-[\t ]*(\d*)$/.exec(range.replace(/^[\t ]+|[\t ]+$/g, ''));
        if (!m || (m[1] === '' && m[2] === '')) { later({ error: 'bad range' }); return; }
        const n = data.length, from = m[1] === '' ? Math.max(0, n - m[2]) : +m[1], to = m[1] === '' || m[2] === '' ? n - 1 : Math.min(+m[2], n - 1);
        if (from >= n || to < from) { later({ error: 'bad range' }); return; }
        data = data.slice(from, to + 1); status = 206;
        extra.push(['Content-Range', `bytes ${from}-${to}/${n}`]);
      }
      later({ status, text: status === 206 ? 'Partial Content' : 'OK', headers: [['Content-Length', `${data.length}`], ['Content-Type', parseMime(b.type) === null ? '' : b.type], ...extra], bytes: data, url, redirected: false, type: 'basic' });
      return;
    }
    if (scheme === 'about:' && url.split(/[?#]/)[0] === 'about:blank' && hops === 0 && r.allowBlank) { later({ status: 200, text: 'OK', headers: [['Content-Type', 'text/html;charset=utf-8']], bytes: new Uint8Array(0), url, redirected: false, type: 'basic' }); return; }
    if (scheme !== 'http:' && scheme !== 'https:' && scheme !== 'file:') { later({ error: `'${scheme}' cannot be loaded` }); return; }
    if (hops === 0 && r.dangling && scheme !== 'file:') { later({ error: 'the address has a piece of the page in it' }); return; }
    // A name and a password in the address of a part of the page: only those of the page itself.
    if (hops === 0 && (p[USERNAME] !== '' || p[PASSWORD] !== '') && r.doc && (nav ? !r.top : r.inner) && r.dest !== 'report') {
      const own = hUrlParse(r.doc.url, null) ?? [];
      if (own[ORIGIN] !== p[ORIGIN] || own[USERNAME] !== p[USERNAME] || own[PASSWORD] !== p[PASSWORD]) { later({ error: 'the address has a user name or a password' }); return; }
    }
    // (Asked for already: what the page lets it bring was looked at again just now.)
    if (hops === 0 && r.doc?.early?.size && !r.fresh) { const s = takeEarly(r, fin); if (s !== null) { stop = s; return; } }
    const rest = () => {
    if (mixed(r, url)) { later({ error: 'a page brought safely does not use plain http' }); return; }
    const same = nav || (!tainted && (p[ORIGIN] === origin || (scheme === 'file:' && origin === 'null')));
    if (!same && r.mode === 'same-origin') { later({ error: 'another site' }); return; }
    if (!same && r.mode === 'no-cors' && r.redirect !== 'follow' && !r.own) { later({ error: 'redirect mode' }); return; }
    const cors = !same && r.mode === 'cors', credentials = (r.credentials === 'include' || (r.credentials === 'same-origin' && same)) && (r.mode !== 'no-cors' || cookiesGo(r.doc, same));
    if (!same && (p[USERNAME] !== '' || p[PASSWORD] !== '') && hops > 0) { later({ error: 'a redirect with a user name' }); return; }
    const unsafe = unsafeNames(headers);
    const preflight = cors && (!['GET', 'HEAD', 'POST'].includes(method) || (unsafe.length > 0 && !r.simple) || r.forcePreflight);
    // (The same name written in two ways is one header.)
    const sent = [];
    for (const [k, v] of headers) { const old = sent.find((x) => lower(x[0]) === lower(k)); if (old) old[1] += `, ${v}`; else sent.push([k, v]); }
    // A navigation that a service worker sends on is still of the page that has asked for it: its site, its cookies.
    const by = r.first ? { ...r, ...r.first } : r, trail = r.first ? [...r.first.trail, ...urls] : urls;
    const ref = contextHeaders(sent, by, { p, urls: trail, origin: r.first && origin !== 'null' ? r.first.origin : origin, method, cors, policy, cred: r.credentials === 'include' && credentials });
    // (After a redirect, what was said before is what can still be said.)
    r = { ...r, referrer: ref ?? '' };
    if (headerOf(sent, 'accept') === null) sent.push(['Accept', acceptFor(r)]);
    if (headerOf(sent, 'accept-language') === null) sent.push(['Accept-Language', 'ro-RO,ro;q=0.9,en;q=0.8']);
    if (r.wants) askSignatures(sent, r.wants);
    const allowed = (h) => letsIn(h, origin, credentials);
    const main = () => {
      stop = exchange({ view: r.doc?.view, method, url: url.replace(/#.*$/s, ''), headers: sent, bytes, cookies: credentials, side: cookieSide({ ...by, method }, trail), cache: r.cache, part: partitionOf(r.doc) }, (a) => {
        if (stopped) return;
        if (a.error !== undefined) { if (!same) open = false; fin(a); return; }
        // The other site asks for its cookies, that it may have: once more, with them.
        if (!r.activated && headerOf(sent, 'sec-fetch-storage-access') === 'inactive') {
          const m = /^\s*retry\s*;\s*allowed-origin\s*=\s*(?:"([^"]*)"|([^\s;]+))/.exec(headerOf(a.headers, 'activate-storage-access') ?? ''), who = m && (m[1] ?? m[2]);
          if (m && (who === '*' || who === headerOf(sent, 'origin'))) { a.feed?.drop(); r = { ...r, activated: true }; urls.pop(); step(); return; }
        }
        clearSite(headerOf(a.headers, 'clear-site-data'), url, partitionOf(r.doc));
        heardLogin(a.headers, url, r);
        if (!same || tainted || (nav && r.doc && p[ORIGIN] !== originOf(r.doc))) { const v = headerOf(a.headers, 'timing-allow-origin'), o = r.doc ? originText(r.doc) : origin; if (v === null || !v.split(',').some((t) => t.trim() === '*' || t.trim() === o)) open = false; }
        const refuse = (x) => { a.feed?.drop(); fin(x); };
        // (What it has allowed before is forgotten too.)
        if (cors && !allowed(a.headers)) { X.allowedBefore?.delete(asKey(origin, url, credentials, partitionOf(r.doc))); refuse({ error: 'the other site does not allow it (CORS)' }); return; }
        if (r.mode === 'no-cors' && !same && !r.own && !mayUse(r.doc, r.doc ? originOf(r.doc) : origin, a.headers, url, { first: urls[0], dest: r.dest, cred: credentials })) { refuse({ error: 'the other site keeps it for itself (Cross-Origin-Resource-Policy)' }); return; }
        if (nav && !r.top && r.inside?.coep && p[ORIGIN] !== originOf(r.inside) && !mayUse(r.inside, originOf(r.inside), a.headers, url, { first: urls[0], dest: r.dest, nav })) { refuse({ error: 'the page around wants to be asked first (Cross-Origin-Embedder-Policy)' }); return; }
        const halt = r.hop?.(a, url, ref) ?? null;
        if (halt !== null) { refuse({ error: halt }); return; }
        const to = REDIRECTS.has(a.status) ? placeIn(a.headers) : null;
        if (REDIRECTS.has(a.status) && r.redirect !== 'follow') {
          if (r.redirect === 'error') { refuse({ error: 'a redirect' }); return; }
          refuse({ status: 0, text: '', headers: [], bytes: null, url, redirected: false, type: 'opaqueredirect', hidden: r.whole ? { status: a.status, text: a.text, headers: a.headers, bytes: null, url } : undefined });
          return;
        }
        if (to !== null) {
          a.feed?.drop();
          const n = hUrlParse(to, url);
          if (n === null || ++hops > 20 || !/^https?:$/.test(n[PROTOCOL])) { fin({ error: 'a bad redirect' }); return; }
          const next = n[HASH] === '' && url.includes('#') ? n[HREF] + url.slice(url.indexOf('#')) : n[HREF];
          if (r.mode === 'cors' && (n[USERNAME] !== '' || n[PASSWORD] !== '') && (n[ORIGIN] !== origin || tainted)) { fin({ error: 'a redirect with a user name' }); return; }
          if (a.status === 303 ? !['GET', 'HEAD'].includes(method) : method === 'POST' && (a.status === 301 || a.status === 302)) {
            method = 'GET'; bytes = null;
            headers = headers.filter((h) => !['content-encoding', 'content-language', 'content-location', 'content-type'].includes(lower(h[0])));
          } else if (r.streamed && bytes) { fin({ error: 'a redirect of a stream' }); return; }
          if (n[ORIGIN] !== p[ORIGIN]) { headers = headers.filter((h) => lower(h[0]) !== 'authorization'); if (p[ORIGIN] !== origin) origin = 'null'; }
          if (!same) tainted = true;
          policy = headerPolicy(headerOf(a.headers, 'referrer-policy')) || policy;
          moved = hNow();
          url = next;
          step();
          return;
        }
        const type = same ? 'basic' : cors ? 'cors' : 'opaque', given = (a) => {
        if (type === 'opaque' && !r.inner) { if (r.whole) { fin({ status: 0, text: '', headers: [], bytes: null, url: '', redirected: false, type, hidden: { status: a.status, text: a.text, headers: a.headers, bytes: a.bytes, feed: a.feed, url, first: urls[0], cred: credentials } }); return; } refuse({ status: 0, text: '', headers: [], bytes: null, url: '', redirected: false, type }); return; }
        let h = a.headers.filter((x) => !['set-cookie', 'set-cookie2'].includes(lower(x[0])));
        if (type === 'cors' && !r.inner) h = exposed(h, credentials);
        const empty = method === 'HEAD' || NULL_BODY.has(a.status);
        if (empty) a.feed?.drop();
        fin({ status: a.status, text: a.text, headers: h, bytes: empty || a.feed ? null : a.bytes, feed: empty ? undefined : a.feed, url, redirected: hops > 0, crossed: hops > 0 && urls.some((x) => originOfUrl(x) !== originOfUrl(urls[0])), type, referrer: ref, noBody: NULL_BODY.has(a.status), checked: r.wants, signers: a.signers });
        };
        const pass = (a) => { if (nav) given(a); else checkAnswer(a, r, url, method, type, (a) => { if (!stopped) given(a); else a.feed?.drop(); }, (error) => { if (!stopped) refuse({ error }); }); };
        // (A font asked for early without CORS is let through, as in Chromium: its page would read it with CORS anyway.)
        if (type !== 'opaque' || nav || r.mode !== 'no-cors' || r.own || r.dest === 'font') { pass(a); return; }
        const head = orbHead(a), blocked = () => refuse({ error: 'the other site does not give this to pages of other sites (ORB)' });
        if (head === true) pass(a); else if (head === false) { a.feed?.drop(); blocked(); }
        else if (!a.feed) { if (orbBody(a, a.bytes ?? new Uint8Array(0), r.hint)) pass(a); else blocked(); }
        else gather(a.feed, (bytes, error) => { if (stopped) return; if (error !== null) { refuse({ error }); return; } const whole = { ...a, feed: undefined, bytes }; if (orbBody(whole, bytes, r.hint)) pass(whole); else blocked(); });
      });
    };
    const key = preflight ? asKey(origin, url, credentials, partitionOf(r.doc)) : '';
    if (!preflight || wasAllowed(key, method, unsafe, !!r.forcePreflight)) { main(); return; }
    const ask = askHeaders(method, origin, unsafe, ref, r, urls);
    stop = exchange({ view: r.doc?.view, method: 'OPTIONS', url: url.replace(/#.*$/s, ''), headers: ask, bytes: null, cookies: false }, (a) => {
      a.feed?.drop();
      if (stopped) return;
      if (a.error !== undefined || !maySend(a, method, unsafe, origin, credentials)) { fin({ error: 'the other site does not allow it (CORS)' }); return; }
      rememberAllowed(key, a, method, credentials, !!r.forcePreflight);
      main();
    });
    };
    // A service worker of the site may answer instead of the network.
    const reg = X.services && !noService && !r.direct ? serviceFor(r, nav, url) : null;
    if (nav) service = reg;
    if (reg === null) { rest(); return; }
    if (r.dest === 'worker' || r.dest === 'sharedworker') service = reg;
    stop = askService(reg, r, { nav, method, url, headers, bytes, origin, urls }, (a) => {
      if (stopped) return;
      if (a === null) { if (!nav) noService = true; rest(); return; }
      const bad = (why) => { a.feed?.drop(); fin({ error: why }); };
      if (a.error !== undefined) { bad(a.error); return; }
      if ((a.type === 'opaque' && r.mode !== 'no-cors') || (a.type === 'opaqueredirect' && !nav && r.redirect !== 'manual') || (a.redirected && (nav || r.redirect !== 'follow'))) { bad('an answer of the service worker that does not fit the request'); return; }
      if (a.type === 'cors' && r.mode === 'same-origin') { bad('an answer of another site'); return; }
      if (a.type === 'opaque' && a.hidden?.headers && !mayUse(r.doc, r.doc ? originOf(r.doc) : origin, a.hidden.headers, a.hidden.url, { first: a.hidden.first, dest: r.dest, cred: a.hidden.cred ?? true })) { bad('the other site keeps it for itself (Cross-Origin-Resource-Policy)'); return; }
      const halt = r.hop?.(a.type === 'opaqueredirect' ? a.hidden : a, a.url || url, r.doc ? referrerText(referrerUrl(r.doc), policy, p) : '') ?? null;
      if (halt !== null) { bad(halt); return; }
      const inside = a.type === 'opaqueredirect' ? a.hidden : a, to = inside && REDIRECTS.has(inside.status) ? placeIn(inside.headers) : null;
      if (to !== null && (nav || (r.redirect === 'follow' && a.type !== 'opaqueredirect'))) {
        a.feed?.drop();
        const n = hUrlParse(to, a.url || url);
        if (n === null || ++hops > 20 || !/^https?:$/.test(n[PROTOCOL])) { fin({ error: 'a bad redirect' }); return; }
        url = n[HASH] === '' && url.includes('#') ? n[HREF] + url.slice(url.indexOf('#')) : n[HREF];
        step();
        return;
      }
      if (a.type === 'opaque' && r.inner) { if (!a.hidden) { bad('nothing inside the answer'); return; } fin({ ...a.hidden, redirected: false, type: 'opaque', url: a.hidden.url, byService: true }); return; }
      const empty = method === 'HEAD' || NULL_BODY.has(a.status);
      if (empty) a.feed?.drop();
      fin({ status: a.status, text: a.text, headers: a.headers, bytes: a.type === 'opaque' || empty || a.feed ? null : a.bytes ?? new Uint8Array(0), feed: empty ? undefined : a.feed, /* (A page has the address that was asked for.) */ url: nav ? url : a.url || url, redirected: a.redirected, type: a.type === 'default' ? 'default' : a.type, hidden: a.hidden, referrer: r.doc ? referrerText(referrerUrl(r.doc), policy, p) : '', noBody: NULL_BODY.has(a.status), byService: true });
    });
  };
  step();
  return () => { stopped = true; stop(); };
}
const KEEPALIVE_QUOTA = 65536;
function fetch(input, init = undefined) {
  const p = Promise.withResolvers(), from = new Error();
  let r;
  try { if (arguments.length < 1) few(1, arguments.length); r = new Request(input, init); } catch (x) { p.reject(x); return p.promise; }
  const s = S(r), signal = S(s.signal);
  if (signal.aborted) { s.body?.stream && !S(s.body.stream).reader && s.body.stream.cancel(signal.reason).catch(() => {}); p.reject(signal.reason); return p.promise; }
  let stop = () => {}, response = null;
  addAbort(signal, () => {
    stop();
    release();
    p.reject(signal.reason);
    if (response && response.body && !bodyUsed(response)) { response.body.error = signal.reason; const b = response.bodyStream ?? response.body.stream; if (b) streamError(S(b), signal.reason); } else if (response?.body?.stream) streamError(S(response.body.stream), signal.reason);
  });
  // `keepalive`: the bodies of such requests still on the way, for all the page, are at most 64 KiB (Fetch, "fetch" step 4).
  let kept = 0;
  const release = () => { if (kept) { S(document).keptBytes -= kept; kept = 0; } };
  const go = (bytes) => {
    if (signal.aborted) return;
    if (s.keepalive && bytes && bytes.length) {
      const d = S(document), used = d.keptBytes ?? 0;
      if (bytes.length > KEEPALIVE_QUOTA - used) { p.reject(new TypeError('Failed to fetch: the bodies of keepalive requests are over 64 KiB')); return; }
      d.keptBytes = used + bytes.length; kept = bytes.length;
    }
    stop = doFetch({
      method: s.method, url: s.url, dangling: s.dangling, blob: s.blob, headers: S(s.headers).list, bytes, streamed: !!s.body?.stream, mode: s.mode, credentials: s.credentials, redirect: s.redirect, origin: originText(S(document)), referrer: s.referrer, referrerPolicy: s.referrerPolicy, cache: s.cache, wants: s.integrity.trim(), whole: S(win).whole, kept: s.keepalive, first: s.first, navigates: s.mode === 'navigate',
    }, answer);
  };
  const answer = (a) => {
      if (a.error !== undefined) release();
      if (a.error !== undefined) { settling('Window.fetch', false, from); p.reject(a.stopped ? new DOMException('The page was stopped', 'AbortError') : networkError(a.error)); return; }
      const wants = s.integrity.trim();
      if (a.checked === wants) ; else if (a.feed && wants !== '') { gather(a.feed, (bytes, error) => (error === null ? answer({ ...a, feed: undefined, bytes }) : p.reject(networkError(error)))); return; }
      if (a.checked !== wants && wants !== '' && !fitsWants(wants, a)) { p.reject(networkError('the content is not the expected one (integrity)')); return; }
      response = { hidden: a.hidden, type: a.type, url: a.url, redirected: a.redirected, status: a.status, statusText: a.text, headers: newHeaders('immutable', a.headers), body: a.feed ? { stream: feedStream(a.feed, kept ? release : null) } : a.bytes === null ? null : { bytes: a.bytes }, used: false };
      if (!a.feed) release();
      settling('Window.fetch', true, from);
      p.resolve(brand(oCreate(Response.prototype), response));
  };
  if (s.body?.stream || s.bodyStream) readAll(s.bodyStream ?? s.body.stream).then(go, (e) => p.reject(e)); else go(s.body ? s.body.bytes : null);
  s.used = s.body !== null;
  return p.promise;
}
// ---- fetchLater (Fetch, "deferred fetching"): requests that leave when the page goes away

const LATER_ALL = 512 * 1024, LATER_SITE = 64 * 1024, LATER_FRAME = 8 * 1024;
class FetchLaterResult { constructor() { illegal(); } get activated() { return S(this).sent; } }
/** The window whose limits count for this one: the last one above it of the same site. */
function laterOwner(w) { for (let x = w; ;) { const up = S(x).frame ? docState(S(x).frame).view : null; if (!up || S(up).dead || !sameOrigin(S(S(up).api.document), S(S(x).api.document))) return x; x = up; } }
const sentLater = new Set();
function fetchLater(input, init = undefined) {
  if (arguments.length < 1) few(1, arguments.length);
  const d = S(document);
  if (S(win).dead || d.view === null) fail('InvalidStateError', 'The page is not active');
  const q = new Request(input, init), s = S(q), signal = S(s.signal), o = dict(init).activateAfter, after = o === undefined || o === null ? null : finite(o);
  if (signal.aborted) throw signal.reason;
  if (after !== null && after < 0) throw new RangeError('activateAfter is negative');
  const p = hUrlParse(s.url, null);
  if (!/^https?:$/.test(p[PROTOCOL]) || !trustworthy(p[HREF])) throw new TypeError('Only for addresses that are brought safely');
  if (s.body?.stream) throw new TypeError('The body cannot be a stream');
  // What it takes: the address, the referrer, the headers, the body.
  const ref = referrerText(s.referrer === 'about:client' ? referrerUrl(d) : s.referrer, s.referrerPolicy || policyOf(d), p) ?? '';
  const size = p[HREF].replace(/#.*$/s, '').length + (s.referrer === '' ? 0 : ref.length) + S(s.headers).list.reduce((n, [k, v]) => n + k.length + v.length, 0) + (s.body?.bytes?.length ?? 0);
  const owner = laterOwner(win), list = (S(owner).later ??= new Set()), top = !S(owner).frame;
  let all = 0, site = 0;
  for (const x of list) { all += x.size; if (x.origin === p[ORIGIN]) site += x.size; }
  const left = top ? Math.min(LATER_ALL - all, LATER_SITE - site) : LATER_FRAME - all;
  if (size > left) throw new QuotaExceededError('Too much is waiting to be sent', { quota: Math.max(0, left), requested: size });
  const out = brand(oCreate(FetchLaterResult.prototype), { sent: false }), x = { size, origin: p[ORIGIN], win, send: null };
  x.send = () => {
    if (!list.delete(x)) return;
    S(out).sent = true;
    if (timer !== null) timers.delete(timer);
    const stop = doFetch({ method: s.method, url: s.url, headers: S(s.headers).list, bytes: s.body ? s.body.bytes : null, mode: s.mode, credentials: s.credentials, redirect: s.redirect, origin: originText(d), referrer: s.referrer, referrerPolicy: s.referrerPolicy, cache: s.cache, doc: d, keepalive: true }, () => { sentLater.delete(stop); });
    sentLater.add(stop);
  };
  list.add(x);
  const timer = after === null ? null : addTimer(x.send, after, false, []);
  addAbort(signal, () => { if (list.delete(x) && timer !== null) timers.delete(timer); });
  return out;
}
if (!frame?.worker) idl(FetchLaterResult);
/** The page goes away (or sleeps until somebody comes back to it). */
function sendLater(w) { for (const x of [...S(laterOwner(w)).later ?? []]) if (x.win === w) x.send(); }

/** Waits for the whole answer. */
// ---- "opaque response blocking" (ORB, the Fetch proposal that follows CORB): what a page asks for without CORS from another site
// is given to it only if it is a picture, a sound, a film, a script or a style sheet; documents and data (HTML, JSON, PDF…) never.

const ORB_SAFE = new Set(['text/css', 'image/svg+xml']);
/** HTML, JSON and XML: never with `nosniff`, whatever the bytes look like. */
const orbBlocklisted = (e) => e === 'text/html' || e === 'application/json' || e === 'text/json' || e.endsWith('+json') || e === 'text/xml' || e === 'application/xml' || e.endsWith('+xml');
const ORB_NEVER = new Set(['application/gzip', 'application/msexcel', 'application/mspowerpoint', 'application/msword', 'application/msword-template', 'application/pdf',
  'application/vnd.ces-quickpoint', 'application/vnd.ces-quicksheet', 'application/vnd.ces-quickword', 'application/vnd.ms-excel', 'application/vnd.ms-excel.sheet.macroenabled.12',
  'application/vnd.ms-powerpoint', 'application/vnd.ms-powerpoint.presentation.macroenabled.12', 'application/vnd.ms-word', 'application/vnd.ms-word.document.12',
  'application/vnd.ms-word.document.macroenabled.12', 'application/vnd.msword', 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  'application/vnd.openxmlformats-officedocument.presentationml.template', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  'application/vnd.openxmlformats-officedocument.spreadsheetml.template', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  'application/vnd.openxmlformats-officedocument.wordprocessingml.template', 'application/vnd.presentation-openxml', 'application/vnd.presentation-openxmlm',
  'application/vnd.spreadsheet-openxml', 'application/vnd.wordprocessing-openxml', 'application/x-gzip', 'application/x-protobuf', 'application/x-protobuffer', 'application/zip',
  'multipart/byteranges', 'multipart/signed', 'text/event-stream', 'text/csv', 'text/vtt', 'audio/mpegurl', 'application/vnd.apple.mpegurl', 'application/dash+xml']);
/** The first bytes are those of a picture, a sound or a film (MIME Sniffing 6.1 and 6.2, the patterns only). */
function mediaBytes(b) {
  const at = (i, ...x) => x.every((v, j) => v === null || b[i + j] === v), ascii = (i, s) => [...s].every((c, j) => b[i + j] === c.charCodeAt(0));
  if (at(0, 0, 0, 1, 0) || at(0, 0, 0, 2, 0) || ascii(0, 'BM') || ascii(0, 'GIF87a') || ascii(0, 'GIF89a') || at(0, 0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a) || at(0, 0xff, 0xd8, 0xff)) return true;
  if (ascii(0, 'RIFF') && (ascii(8, 'WEBPVP') || ascii(8, 'WAVE') || ascii(8, 'AVI '))) return true;
  if (ascii(4, 'ftyp') || at(0, 0x1a, 0x45, 0xdf, 0xa3) || ascii(0, 'OggS\0') || ascii(0, 'ID3') || ascii(0, 'fLaC') || ascii(0, 'FORM') || ascii(0, '.snd') || ascii(0, 'MThd')) return true;
  // (An MP3 frame without a header: the sync bits.)
  return b.length > 1 && b[0] === 0xff && (b[1] & 0xe0) === 0xe0 && (b[1] & 0x06) !== 0;
}
/** Does ORB give this answer `a` (with its whole body) to the page? `head` = what can be said from the headers only (undefined = it needs the body). */
function orbHead(a) {
  const m = typeOf(a.headers), sniffless = nosniff(a.headers), e = m?.essence ?? null;
  if (e !== null && (SCRIPT_TYPES.has(e) || ORB_SAFE.has(e))) return true;
  if (e !== null && ORB_NEVER.has(e)) return false;
  if (e !== null && sniffless && orbBlocklisted(e)) return false;
  if (a.status === 206) { const r = /^\s*bytes\s+(\d+)\s*-/i.exec(headerOf(a.headers, 'content-range') ?? ''); if (r && +r[1] !== 0) return false; }
  // (Films and sounds are not held back to be looked at: they come as they are read.)
  if (e !== null && /^(?:audio|video)\//.test(e) && !sniffless) return true;
  return undefined;
}
function orbBody(a, bytes, hint = null) {
  const m = typeOf(a.headers), e = m?.essence ?? null;
  if (mediaBytes(bytes.subarray(0, 1024))) return true;
  if (nosniff(a.headers)) return false;
  if (e === null) return true;
  // (An error page of the server is let through, as in Chromium: what it says is not the data asked for.)
  if (a.status >= 400) return true;
  if (a.status < 200 || a.status > 299) return false;
  if (/^(?:image|audio|video)\//.test(e)) return false;
  // (The encoding: the answer's, else that which the element asks for, as for its script.)
  const charset = m.params.get('charset') ?? hint;
  const text = bytes[0] === 0xfe && bytes[1] === 0xff ? hDecode('utf-16be', bytes.slice().buffer, true) ?? '' : bytes[0] === 0xff && bytes[1] === 0xfe ? hDecode('utf-16le', bytes.slice().buffer, true) ?? '' : charset ? hDecode(hEncoding(lower(charset)) ?? 'utf-8', bytes.slice().buffer, true) ?? '' : utf8Text(bytes);
  // Data, not a script.
  try { JSON.parse(text); return false; } catch { /* not JSON */ }
  return newRealm.parses(text);
}
function gather(feed, then) { const list = []; feed.read((b) => { list.push(b); }, (error) => then(concat(list), error)); }
/** The body of a Response whose bytes are still coming. */
function feedStream(feed, done = null) {
  const o = oCreate(ReadableStream.prototype);
  const st = newStream(o, { __proto__: null, cancel: () => { feed.drop(); done?.(); }, mark: 0, bytes: true, started: true });
  feed.read((b) => { if (b.length) byteEnqueue(st.c, b); }, (error) => { done?.(); if (error !== null) streamError(st, networkError(error)); else endReadable(st); });
  return o;
}
// ---- XMLHttpRequest

class XMLHttpRequestEventTarget extends EventTarget { constructor() { super(); } }
handlerAccessors(XMLHttpRequestEventTarget.prototype, ['loadstart', 'progress', 'abort', 'error', 'load', 'timeout', 'loadend']);
idl(XMLHttpRequestEventTarget);
class XMLHttpRequestUpload extends XMLHttpRequestEventTarget {}
idl(XMLHttpRequestUpload);
class XMLHttpRequest extends XMLHttpRequestEventTarget {
  constructor() {
    super();
    Object.assign(S(this), { xhr: true, ready: 0, sending: false, async: true, method: '', url: '', headers: [], timeout: 0, with: false, owner: this, upload: new XMLHttpRequestUpload(), answer: null, kind: '', mime: null, stop: null, cache: undefined, turn: 0, failed: false });
  }
  get readyState() { return S(this).ready; }
  open(method, url, async = true, user = null, password = null) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this);
    let m = byteString(method);
    if (!TOKEN.test(m)) fail('SyntaxError', `'${m}' is not a valid HTTP method.`);
    try { m = methodName(m); } catch { fail('SecurityError', `'${m}' is not allowed`); }
    const u = hUrlParse(usv(url), baseUrl(S(document)));
    if (u === null) fail('SyntaxError', `'${str(url)}' is not a valid address`);
    let href = u[HREF];
    if (u[HOST] !== '') { if (user !== null && user !== undefined) href = hUrlSet(href, USERNAME, usv(user))[HREF]; if (password !== null && password !== undefined) href = hUrlSet(href, PASSWORD, usv(password))[HREF]; }
    if (!async && (s.timeout !== 0 || s.kind !== '')) fail('InvalidAccessError', 'Not for synchronous requests');
    s.stop?.();
    Object.assign(s, { method: m, url: href, blob: blobHere(href) ?? null, async: !!async, headers: [], answer: null, sending: false, cache: undefined, stop: null, failed: false, sentUpload: false });
    s.turn++;
    if (s.ready !== 1) { s.ready = 1; fireReady(this); }
  }
  setRequestHeader(k, v) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this), n = byteString(k), x = trimValue(byteString(v));
    if (s.ready !== 1 || s.sending) fail('InvalidStateError', 'The request is not open');
    if (!TOKEN.test(n) || /[\0\r\n]/.test(x)) fail('SyntaxError', 'Bad header');
    if (forbiddenHeader(n, x)) return;
    const h = s.headers.find((y) => lower(y[0]) === lower(n));
    if (h) h[1] += `, ${x}`; else s.headers.push([n, x]);
  }
  get timeout() { return S(this).timeout; }
  set timeout(v) { const s = S(this); if (!s.async && s.ready > 0) fail('InvalidAccessError', 'Not for synchronous requests'); s.timeout = v >>> 0; if (s.sending) armTimeout(this, s); }
  get withCredentials() { return S(this).with; }
  set withCredentials(v) { const s = S(this); if (s.ready > 1 || s.sending) fail('InvalidStateError', 'The request was already sent'); s.with = !!v; }
  get upload() { return S(this).upload; }
  send(body = null) {
    const s = S(this);
    if (s.ready !== 1 || s.sending) fail('InvalidStateError', 'The request is not open');
    if (s.method === 'GET' || s.method === 'HEAD') body = null;
    let bytes = null;
    if (body !== null && body !== undefined) {
      let b;
      if (branded(body) && S(body).k === DOCUMENT) { const html = hIsHtml(S(body).id); b = { bytes: utf8(usv(html ? hHtml(S(body).id, false) : xmlText(S(body).id, false))), type: `${html ? 'text/html' : 'application/xml'};charset=UTF-8` }; } else { b = extractBody(body); if (b.stream) throw new TypeError('A stream cannot be sent'); }
      bytes = b.bytes;
      const h = s.headers.find((x) => lower(x[0]) === 'content-type');
      if (!h) { if (b.type) s.headers.push(['Content-Type', b.type]); } else if (typeof body === 'string' || (branded(body) && S(body).k === DOCUMENT)) {
        // Text is always sent as UTF-8.
        const m = parseMime(h[1]);
        if (m && m.params.has('charset') && lower(m.params.get('charset')) !== 'utf-8') { m.params.set('charset', 'UTF-8'); h[1] = mimeText(m); }
      }
    }
    const up = s.upload, hasUpload = (S(up).listeners?.length ?? 0) > 0, n = bytes ? bytes.length : 0, turn = s.turn;
    s.failed = false; s.answer = null; s.cache = undefined; s.startedAt = hNow();
    if (!s.async) { if (!S(win).worker && !useFeature(S(document), 'sync-xhr')) fail('NetworkError', 'The page may not wait for answers'); syncFetch(s, bytes); return; }
    s.sending = true;
    fire(this, 'loadstart', 0, 0);
    s.uploading = n > 0;
    if (s.uploading && hasUpload) fire(up, 'loadstart', 0, n, true);
    if (s.ready !== 1 || !s.sending || s.turn !== turn) return;
    s.stop = doFetch({ by: 'xmlhttprequest', method: s.method, url: s.url, blob: s.blob, headers: s.headers, bytes, mode: 'cors', credentials: s.with ? 'include' : 'same-origin', redirect: 'follow', origin: originText(S(document)), forcePreflight: hasUpload }, (a) => {
      if (s.turn !== turn) return;
      if (a.error !== undefined) { xhrFailed(this, s, a.stopped ? 'abort' : 'error'); return; }
      if (s.uploading) { s.uploading = false; if (hasUpload) for (const t of ['progress', 'load', 'loadend']) fire(up, t, n, n, true); }
      if (s.turn !== turn) return;
      const len = headerOf(a.headers, 'content-length'), total = len !== null && headerOf(a.headers, 'content-encoding') === null ? +len || 0 : 0;
      let parts = [], loaded = 0;
      // Joined only when somebody looks.
      s.answer = { ...a, get bytes() { if (parts.length !== 1) parts = [concat(parts)]; return parts[0]; } };
      const here = () => s.turn === turn && s.sending;
      const data = (b) => {
        if (!here() || b.length === 0) return;
        parts.push(b); loaded += b.length;
        s.ready = 3; fireReady(this);
        if (here()) fire(this, 'progress', loaded, total, total > 0);
      };
      const end = (error) => {
        if (!here()) return;
        if (error !== null) { xhrFailed(this, s, error === 'stopped' ? 'abort' : 'error'); return; }
        if (loaded === 0) fire(this, 'progress', 0, total, total > 0);
        if (!here()) return;
        s.ready = 4; s.sending = false; clearXhrTimer(s);
        fireReady(this);
        if (s.turn !== turn) return;
        fire(this, 'load', loaded, total, total > 0);
        if (s.turn !== turn) return;
        fire(this, 'loadend', loaded, total, total > 0);
      };
      s.ready = 2; fireReady(this);
      if (s.turn !== turn || s.ready !== 2) return;
      if (a.feed) { a.feed.read(data, end); return; }
      data(a.bytes ?? new Uint8Array(0)); end(null);
    });
    armTimeout(this, s);
  }
  abort() {
    const s = S(this);
    s.stop?.(); s.stop = null;
    if ((s.ready === 1 && s.sending) || s.ready === 2 || s.ready === 3) xhrFailed(this, s, 'abort');
    if (s.ready === 4) { s.ready = 0; s.answer = null; s.failed = true; }
  }
  get responseURL() { const a = S(this).answer; return a ? a.url.replace(/#.*$/s, '') : ''; }
  get status() { const a = S(this).answer; return a ? a.status : 0; }
  get statusText() { const a = S(this).answer; return a ? a.text : ''; }
  getResponseHeader(k) { if (arguments.length < 1) few(1, arguments.length); const a = S(this).answer, n = lower(byteString(k)); return a ? headerOf(a.headers, n) : null; }
  getAllResponseHeaders() { const a = S(this).answer; if (!a) return ''; const names = [...new Set(a.headers.map((h) => lower(h[0])))].sort((x, y) => (upper(x) < upper(y) ? -1 : 1)); return names.map((n) => `${n}: ${headerOf(a.headers, n)}\r\n`).join(''); }
  overrideMimeType(t) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); if (s.ready > 2) fail('InvalidStateError', 'The answer is already here'); s.mime = parseMime(str(t)) ?? { essence: 'application/octet-stream', params: new Map() }; }
  get responseType() { return S(this).kind; }
  set responseType(v) {
    const s = S(this), t = str(v);
    if (!['', 'arraybuffer', 'blob', 'document', 'json', 'text'].includes(t)) return;
    if (s.ready > 2) fail('InvalidStateError', 'The answer is already here');
    if (!s.async && s.ready > 0) fail('InvalidAccessError', 'Not for synchronous requests');
    s.kind = t;
  }
  get response() {
    const s = S(this);
    if (s.kind === '' || s.kind === 'text') return s.ready < 3 || !s.answer ? '' : xhrText(s);
    if (s.ready !== 4 || !s.answer) return null;
    if (s.cache !== undefined) return s.cache;
    const b = s.answer.bytes;
    switch (s.kind) {
      case 'arraybuffer': s.cache = ownBuffer(b); break;
      case 'blob': s.cache = brand(oCreate(Blob.prototype), { blob: true, bytes: b, type: mimeText(xhrMime(s)) }); break;
      case 'document': s.cache = xhrDocument(s); break;
      default: try { s.cache = s.answer.bytes.length === 0 && s.answer.noBody ? null : JSON.parse(utf8Text(b).replace(/^\ufeff/, '')); } catch { s.cache = null; }
    }
    return s.cache;
  }
  get responseText() { const s = S(this); if (s.kind !== '' && s.kind !== 'text') fail('InvalidStateError', 'The answer is not text'); return s.ready < 3 || !s.answer ? '' : xhrText(s); }
  get responseXML() { const s = S(this); if (s.kind !== '' && s.kind !== 'document') fail('InvalidStateError', 'The answer is not a document'); if (s.ready !== 4 || !s.answer) return null; return (s.document ??= { turn: s.turn, d: xhrDocument(s) }).turn === s.turn ? s.document.d : (s.document = { turn: s.turn, d: xhrDocument(s) }).d; }
}
handlerAccessors(XMLHttpRequest.prototype, ['readystatechange']);
idl(XMLHttpRequest, { constants: { UNSENT: 0, OPENED: 1, HEADERS_RECEIVED: 2, LOADING: 3, DONE: 4 } });
const fireReady = (x) => dispatch(S(x), x, makeEvent(Event, 'readystatechange'));
const clearXhrTimer = (s) => { if (s.timer) { timers.delete(s.timer); s.timer = 0; } };
function armTimeout(x, s) { clearXhrTimer(s); if (s.timeout > 0) s.timer = addTimer(() => { s.stop?.(); xhrFailed(x, s, 'timeout'); }, Math.max(0, s.startedAt + s.timeout - hNow()), false, []); }
/** "Request error steps" */
function xhrFailed(x, s, type) {
  clearXhrTimer(s);
  const turn = s.turn, up = s.upload;
  s.ready = 4; s.sending = false; s.failed = true; s.answer = null; s.stop = null;
  fireReady(x);
  if (s.uploading) { s.uploading = false; if (S(up).listeners?.length) { fire(up, type); fire(up, 'loadend'); } }
  if (s.turn !== turn) return;
  fire(x, type);
  if (s.turn !== turn) return;
  fire(x, 'loadend');
}
/** A synchronous request: the page engine waits for the answer. */
function syncFetch(s, bytes) {
  const d = S(document), home = originText(d), urls = [];
  let url = s.url, method = s.method, moved = 0, origin = home, tainted = false, sent = s.headers, policy = policyOf(d);
  const no = (why, i) => { s.ready = 4; tell({ error: why }, i); fail('NetworkError', `The request failed: ${why}`); };
  const ask = (method, list, body, cookies) => {
    const a = hRequestNow(method, url.replace(/#.*$/s, ''), list.map(([k, v]) => `${k}: ${v}`).join('\n'), body ? body.slice().buffer : null, cookies, cookieSide({ doc: d, method }, urls), 'default', partitionOf(d));
    return a === null ? null : { status: a[0], text: a[1], headers: a[2] === '' ? [] : a[2].split('\n').map((l) => { const k = l.indexOf(':'); return [l.slice(0, k), trimValue(l.slice(k + 1))]; }), bytes: new Uint8Array(a[3]) };
  };
  const begun = hNow(), tell = (x, hops) => { if (/^http/.test(s.url)) S(win).api.timing({ r: { by: 'xmlhttprequest', dest: '' }, x, url: s.url, begun, moved, hops, came: hNow(), size: x.bytes?.length ?? 0, open: x.error === undefined }); };
  for (let i = 0; i < 20; i++) {
    let p = hUrlParse(url, null);
    if (p[PROTOCOL] === 'data:' || p[PROTOCOL] === 'blob:') { fail('NetworkError', 'Not for synchronous requests'); }
    if (X.policed && upgrades(d) && p[PROTOCOL] === 'http:') { url = toHttps(p); p = hUrlParse(url, null); }
    if (X.policed && policyStops(d, { dest: '' }, p, s.url, i)) { s.ready = 4; fail('NetworkError', 'The policy of the page (CSP) does not allow it'); }
    if (!/^(?:https?|file):$/.test(p[PROTOCOL])) no('this address cannot be loaded', i);
    const r = { mode: 'cors', doc: d, dest: '' };
    if (mixed(r, url)) no('a page brought safely does not use plain http', i);
    urls.push(url);
    const same = p[PROTOCOL] === 'file:' || (!tainted && p[ORIGIN] === origin), credentials = same || s.with;
    if (!same && i > 0 && (p[USERNAME] !== '' || p[PASSWORD] !== '')) no('a redirect with a user name', i);
    const list = sent.slice(), ref = contextHeaders(list, r, { p, urls, origin, method, cors: !same, policy });
    if (headerOf(list, 'accept') === null) list.push(['Accept', '*/*']);
    if (!same) {
      const unsafe = unsafeNames(sent);
      const key = asKey(origin, url, credentials, partitionOf(d));
      if ((unsafe.length > 0 || !['GET', 'HEAD', 'POST'].includes(method)) && !wasAllowed(key, method, unsafe, false)) { const q = ask('OPTIONS', askHeaders(method, origin, unsafe, ref, r, urls), null, false); if (q === null || !maySend(q, method, unsafe, origin, credentials)) no('the other site does not allow it (CORS)', i); rememberAllowed(key, q, method, credentials, false); }
    }
    const a = ask(method, list, bytes, credentials);
    if (a === null) no('no answer', i);
    if (!same && !letsIn(a.headers, origin, credentials)) no('the other site does not allow it (CORS)', i);
    const to = REDIRECTS.has(a.status) ? placeIn(a.headers) : null;
    if (to !== null) {
      const n = hUrlParse(to, url);
      if (n === null || (!/^https?:$/.test(n[PROTOCOL]))) no('a bad redirect', i);
      if (a.status === 303 ? !['GET', 'HEAD'].includes(method) : method === 'POST' && a.status < 303) { method = 'GET'; bytes = null; sent = sent.filter((h) => !['content-encoding', 'content-language', 'content-location', 'content-type'].includes(lower(h[0]))); }
      if (n[ORIGIN] !== p[ORIGIN]) { sent = sent.filter((h) => lower(h[0]) !== 'authorization'); if (p[ORIGIN] !== origin) origin = 'null'; }
      if (!same) tainted = true;
      policy = headerPolicy(headerOf(a.headers, 'referrer-policy')) || policy;
      url = n[HREF]; moved = hNow();
      continue;
    }
    let headers = a.headers.filter((x) => !['set-cookie', 'set-cookie2'].includes(lower(x[0])));
    if (!same) headers = exposed(headers, credentials);
    tell({ status: a.status, headers: a.headers, type: same ? 'basic' : 'cors', bytes: a.bytes, url }, i);
    s.answer = { status: a.status, text: a.text, headers, bytes: method === 'HEAD' ? new Uint8Array(0) : a.bytes, url };
    s.ready = 4;
    fireReady(xhrOf(s));
    for (const t of ['load', 'loadend']) fire(xhrOf(s), t, s.answer.bytes.length, s.answer.bytes.length, true);
    return;
  }
  fail('NetworkError', 'Too many redirects');
}
const xhrOf = (s) => s.owner;
const xhrMime = (s) => s.mime ?? typeOf(s.answer.headers) ?? { essence: 'text/xml', params: new Map() };
function xhrText(s) {
  const b = s.answer.bytes;
  if (s.text && s.text.b === b && (s.ready === 4) === s.text.whole) return s.text.t;
  let n = null;
  const c = s.mime?.params.get('charset') ?? typeOf(s.answer.headers)?.params.get('charset');
  if (c !== undefined) n = hEncoding(lower(c));
  s.text = { b, whole: s.ready === 4, t: textOf(b, n ?? 'UTF-8', s.ready === 4) };
  return s.text.t;
}
function xhrDocument(s) {
  const m = xhrMime(s);
  const html = m.essence === 'text/html';
  if (s.answer.bytes.length === 0 && !html) return null;
  if (html ? s.kind === '' : !XML_TYPE.test(m.essence)) return null;
  const d = S(wrap(newDoc(html)));
  const error = hParseDoc(d.id, xhrText(s));
  if (error !== null) return null;
  X.version++;
  markParsed(d.id, true);
  d.url = s.answer.url; d.contentType = m.essence; d.originOf = S(document);
  return d.self;
}

// ---- WebAssembly from the network (WebAssembly Web API)

/** The bytes of a Response (or of the promise of one) that holds a module. */
async function moduleBytes(source) {
  const r = await source, s = branded(r) ? S(r) : null;
  if (s === null || s.headers === undefined || s.statusText === undefined) throw new TypeError('The argument is not a Response');
  if (s.type === 'opaque' || s.type === 'opaqueredirect' || s.type === 'error' || s.status < 200 || s.status > 299) throw new TypeError('The module did not arrive well');
  if (lower(Response.prototype.__lookupGetter__('headers').call(r).get('content-type') ?? '') !== 'application/wasm') throw new TypeError("The module does not have the type 'application/wasm'");
  return Response.prototype.arrayBuffer.call(r);
}
const { compile: compileWasm, instantiate: instantiateWasm } = WebAssembly;
Object.assign(WebAssembly, {
  async compileStreaming(source) { return compileWasm(await moduleBytes(source)); },
  async instantiateStreaming(source, imports = undefined) {
    if (imports !== undefined && (imports === null || typeof imports !== 'object' && typeof imports !== 'function')) throw new TypeError('The imports are not an object');
    return instantiateWasm(await moduleBytes(source), imports);
  },
});
