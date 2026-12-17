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
    if (p === null) throw new TypeError(`'${str(url)}' is not a valid address`);
    brand(this, { parts: p, params: null });
  }
  static parse(url, base = undefined) { if (arguments.length < 1) few(1, arguments.length); const p = hUrlParse(usv(url), base === undefined ? null : usv(base)); return p === null ? null : brand(oCreate(URL.prototype), { parts: p, params: null }); }
  static canParse(url, base = undefined) { if (arguments.length < 1) few(1, arguments.length); return hUrlParse(usv(url), base === undefined ? null : usv(base)) !== null; }
  static createObjectURL(blob) {
    if (arguments.length < 1) few(1, arguments.length);
    if (typeof blob === 'object' && blob !== null && branded(blob) && S(blob).mediaSource) { const id = `blob:${originText(S(document))}/${uuid()}`; (X.sources ??= new Map()).set(id, S(blob)); return id; }
    const s = blobArg(blob), id = `blob:${originText(S(document))}/${uuid()}`;
    X.blobs.set(id, X.policed ? { ...s, by: { csp: copyPolicies(S(document)) } } : s);
    hBlobKeep(id, s.type, s.bytes.slice().buffer);
    return id;
  }
  static revokeObjectURL(url) { if (arguments.length < 1) few(1, arguments.length); const u = str(url); if (X.sources?.delete(u)) return; if (X.blobs.delete(u)) { if (!X.dropped) { X.dropped = []; addTimer(() => { for (const x of X.dropped) hBlobDrop(x); X.dropped = null; }, 0, false, []); } X.dropped.push(u); } }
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
function blobParts(parts, endings) {
  if (typeof parts !== 'object' && typeof parts !== 'function' || parts === null || typeof parts[Symbol.iterator] !== 'function') throw new TypeError('The parts are not a sequence');
  return concat(Array.from(parts, (p) => {
    const b = bytesOf(p);
    if (b) return b;
    if (branded(p) && S(p).blob) return S(p).bytes;
    const t = usv(p);
    return utf8(endings === 'native' ? t.replace(/\r\n?|\n/g, '\n') : t);
  }));
}
/** [Clamp] long long: to the nearest whole number, halves to the even one. */
const clampLong = (v) => { const x = +v; if (!(Math.abs(x) < 2 ** 52)) return x !== x ? 0 : x; const f = Math.floor(x), d = x - f; return d < 0.5 || (d === 0.5 && f % 2 === 0) ? f : f + 1; };
class Blob {
  constructor(parts = undefined, options = undefined) {
    const d = dict(options);
    let endings = 'transparent';
    if (d.endings !== undefined) { endings = str(d.endings); if (endings !== 'transparent' && endings !== 'native') throw new TypeError('Bad endings'); }
    const type = d.type === undefined ? '' : str(d.type);
    brand(this, { blob: true, bytes: parts === undefined ? new Uint8Array(0) : blobParts(parts, endings), type: blobType(type) });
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
  get webkitRelativePath() { S(this); return ''; }
}
idl(File);
class FileList { constructor() { illegal(); } get length() { return S(this).items.length; } item(i) { return S(this).items[i >>> 0] ?? null; } }
idl(FileList);

const ProgressEvent = win.ProgressEvent;
const fire = (o, type, loaded = 0, total = 0, known = false) => dispatch(S(o), o, makeEvent(ProgressEvent, type, { loaded, total, lengthComputable: known }));
class FileReader extends EventTarget {
  constructor() { super(); Object.assign(S(this), { ready: 0, result: null, error: null, turn: 0 }); }
  get readyState() { return S(this).ready; }
  get result() { return S(this).result; }
  get error() { return S(this).error; }
  readAsArrayBuffer(b) { if (arguments.length < 1) few(1, arguments.length); readFile(this, b, (s) => s.bytes.slice().buffer); }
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

// ---- streams: what `Response.body` and simple pages need

const readerOf = (v) => { const s = S(v); if (!s.stream) throw new TypeError('Illegal invocation'); return s; };
class ReadableStreamDefaultReader {
  constructor(stream) {
    if (arguments.length < 1) few(1, arguments.length);
    const st = streamArg(stream);
    if (st.reader) throw new TypeError('The stream is locked');
    const s = { stream: st, closed: Promise.withResolvers() };
    s.closed.promise.catch(() => {});
    brand(this, s);
    st.reader = s;
    if (st.state === 'closed') s.closed.resolve(undefined); else if (st.state === 'errored') s.closed.reject(st.error);
  }
  get closed() { try { return S(this).closed.promise; } catch (x) { return Promise.reject(x); } }
  read() { try { return streamRead(readerOf(this).stream); } catch (x) { return Promise.reject(x); } }
  cancel(reason = undefined) { try { return streamCancel(readerOf(this).stream, reason); } catch (x) { return Promise.reject(x); } }
  releaseLock() {
    const s = S(this);
    if (s.stream) releaseReader(s);
  }
}
idl(ReadableStreamDefaultReader);
function releaseReader(s) {
  const st = s.stream, e = new TypeError('The reader was released');
  for (const r of st.waiting.splice(0)) r.reject(e);
  if (st.state === 'readable') s.closed.reject(e); else { s.closed = Promise.withResolvers(); s.closed.reject(e); s.closed.promise.catch(() => {}); }
  st.reader = null; s.stream = null;
}
class ReadableStreamDefaultController {
  constructor() { illegal(); }
  get desiredSize() { const st = S(this).stream; return st.state === 'errored' ? null : st.state === 'closed' ? 0 : roomIn(st); }
  enqueue(chunk = undefined) { const st = S(this).stream; if (st.state !== 'readable' || st.closing) throw new TypeError('The stream is closed'); streamAdd(st, chunk); }
  close() { const st = S(this).stream; if (st.state !== 'readable' || st.closing) throw new TypeError('The stream is closed'); st.closing = true; if (st.queue.length === 0) streamClose(st); }
  error(e = undefined) { streamError(S(this).stream, e); }
}
idl(ReadableStreamDefaultController);
/** The controller of a stream of bytes. The source never sees the reader's buffer (`byobRequest` is null): what it enqueues is copied there. */
class ReadableByteStreamController {
  constructor() { illegal(); }
  get byobRequest() { S(this); return null; }
  get desiredSize() { const st = S(this).stream; return st.state === 'errored' ? null : st.state === 'closed' ? 0 : roomIn(st); }
  enqueue(chunk) {
    if (arguments.length < 1) few(1, arguments.length);
    const st = S(this).stream;
    if (!ArrayBuffer.isView(chunk) || chunk.byteLength === 0 || chunk.buffer.byteLength === 0) throw new TypeError('not a view with bytes');
    if (st.state !== 'readable' || st.closing) throw new TypeError('The stream is closed');
    const { byteOffset, byteLength } = chunk;
    streamAdd(st, new Uint8Array(chunk.buffer.transfer(), byteOffset, byteLength));
  }
  close() { const st = S(this).stream; if (st.state !== 'readable' || st.closing) throw new TypeError('The stream is closed'); endReadable(st); }
  error(e = undefined) { streamError(S(this).stream, e); }
}
idl(ReadableByteStreamController);
class ReadableStreamBYOBReader {
  constructor(stream) {
    if (arguments.length < 1) few(1, arguments.length);
    if (!streamArg(stream).octets) throw new TypeError('Not a stream of bytes');
    const r = new ReadableStreamDefaultReader(stream);
    brand(this, S(r));
    S(r).last = Promise.resolve();
  }
  get closed() { try { return S(this).closed.promise; } catch (x) { return Promise.reject(x); } }
  read(view, options = undefined) {
    try {
      if (arguments.length < 1) few(1, arguments.length);
      const s = S(this), st = readerOf(this).stream, d = dict(options);
      if (!ArrayBuffer.isView(view)) throw new TypeError('not a view');
      const unit = view.BYTES_PER_ELEMENT ?? 1, count = view.length ?? view.byteLength, min = d.min === undefined ? 1 : Math.trunc(+d.min);
      if (view.byteLength === 0 || view.buffer.detached) throw new TypeError('The view is empty');
      if (!(min > 0)) throw new TypeError('min must be at least 1');
      if (min > count) throw new RangeError('min is more than the view holds');
      const C = view[Symbol.toStringTag] === undefined || view[Symbol.toStringTag] === 'DataView' ? win.DataView : win[view[Symbol.toStringTag]];
      const { byteOffset, byteLength } = view, buffer = view.buffer.transfer(), into = new Uint8Array(buffer, byteOffset, byteLength);
      const job = s.last.then(async () => {
        let n = 0;
        for (;;) {
          if (s.stream !== st) throw new TypeError('The reader was released');
          const { value, done } = await streamRead(st);
          if (done) { if (n % unit !== 0) throw new TypeError('The stream ended inside an element'); return { value: new C(buffer, byteOffset, n / unit), done: n === 0 }; }
          const take = Math.min(value.length, byteLength - n);
          into.set(value.subarray(0, take), n); n += take;
          const over = n % unit, full = n >= min * unit, left = full && over ? concat([into.slice(n - over, n), value.subarray(take)]) : value.subarray(take);
          if (full) n -= over;
          if (left.length) { st.queue.unshift(left); st.sizes.unshift(left.length); st.total += left.length; if (st.state === 'closed') { st.state = 'readable'; st.closing = true; } }
          if (full) return { value: new C(buffer, byteOffset, n / unit), done: false };
        }
      });
      s.last = job.then(() => {}, () => {});
      return job;
    } catch (x) { return Promise.reject(x); }
  }
  cancel(reason = undefined) { try { return streamCancel(readerOf(this).stream, reason); } catch (x) { return Promise.reject(x); } }
  releaseLock() { const s = S(this); if (s.stream) releaseReader(s); }
}
idl(ReadableStreamBYOBReader);
/** How much more the queue may hold before it is full. */
const roomIn = (st) => st.mark - (st.size || st.octets ? st.total : st.queue.length);
const lengthOf = (chunk) => chunk.byteLength;
function streamAdd(st, chunk) {
  const w = st.waiting.shift();
  if (w) w.resolve({ value: chunk, done: false });
  else {
    if (st.size || st.octets) {
      let n;
      try { n = chunkSize(st.size ?? lengthOf, chunk); } catch (x) { streamError(st, x); throw x; }
      if (st.state !== 'readable') return;
      st.sizes.push(n); st.total += n;
    }
    st.queue.push(chunk);
  }
  streamPull(st);
}
function chunkSize(size, chunk) { const n = +size(chunk); if (!(n >= 0) || n === Infinity) throw new RangeError('Bad size of a chunk'); return n; }
function streamArg(v) { if (branded(v) && S(v).queue) return S(v); throw new TypeError('not a ReadableStream'); }
function streamClose(st) { st.state = 'closed'; for (const r of st.waiting.splice(0)) r.resolve({ value: undefined, done: true }); st.reader?.closed.resolve(undefined); }
function streamError(st, e) { if (st.state !== 'readable') return; st.state = 'errored'; st.error = e; st.queue.length = 0; for (const r of st.waiting.splice(0)) r.reject(e); st.reader?.closed.reject(e); }
function streamPull(st) {
  if (st.state !== 'readable' || st.closing || !st.started || !st.pull) return;
  if (st.waiting.length === 0 && roomIn(st) <= 0) return;
  if (st.pulling) { st.again = true; return; }
  st.pulling = true;
  let p;
  try { p = Promise.resolve(st.pull(st.controller)); } catch (x) { p = Promise.reject(x); }
  p.then(() => { st.pulling = false; if (st.again) { st.again = false; streamPull(st); } }, (e) => streamError(st, e));
}
function streamRead(st) {
  st.disturbed = true;
  if (st.state === 'errored') return Promise.reject(st.error);
  if (st.queue.length) { const value = st.queue.shift(); if (st.size || st.octets) st.total = Math.max(0, st.total - st.sizes.shift()); if (st.closing && st.queue.length === 0) streamClose(st); else streamPull(st); return Promise.resolve({ value, done: false }); }
  if (st.state === 'closed') return Promise.resolve({ value: undefined, done: true });
  const r = Promise.withResolvers();
  st.waiting.push(r);
  streamPull(st);
  return r.promise;
}
async function streamCancel(st, reason) {
  st.disturbed = true;
  if (st.state === 'errored') throw st.error;
  if (st.state === 'closed') return undefined;
  st.queue.length = 0;
  streamClose(st);
  if (st.cancel) await st.cancel(reason);
  return undefined;
}
class ReadableStream {
  constructor(source = undefined, strategy = undefined) {
    const d = source === undefined ? {} : source;
    if (typeof d !== 'object' && typeof d !== 'function' || d === null) throw new TypeError('The source is not an object');
    const q = dict(strategy), given = q.highWaterMark === undefined ? undefined : +q.highWaterMark, size = sizeOf(q);
    const fn = (k) => { const f = d[k]; if (f === undefined) return undefined; if (typeof f !== 'function') throw new TypeError(`${k} is not a function`); return (...a) => rApply(f, d, a); };
    const cancel = fn('cancel'), pull = fn('pull'), start = fn('start'), { type } = d;
    if (type !== undefined && str(type) !== 'bytes') throw new TypeError('Bad type');
    if (type !== undefined && size) throw new RangeError('A byte stream has no size()');
    const mark = markOf({ highWaterMark: given }, type === undefined ? 1 : 0);
    const st = newStream(this, { pull, cancel, mark, size, bytes: type !== undefined });
    const r = start ? start(st.controller) : undefined;
    Promise.resolve(r).then(() => { st.started = true; streamPull(st); }, (e) => streamError(st, e));
  }
  get locked() { return streamArg(this).reader !== null; }
  pipeTo(to, options = undefined) {
    let o, st, w;
    try {
      if (arguments.length < 1) few(1, arguments.length);
      st = streamArg(this); w = writableArg(to); o = pipeOptions(options);
      if (st.reader || w.writer) throw new TypeError('The stream is locked');
    } catch (x) { return Promise.reject(x); }
    return pipe(this, to, o);
  }
  pipeThrough(pair, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const st = streamArg(this), { readable } = dict(pair);
    streamArg(readable);
    const { writable } = pair, w = writableArg(writable), o = pipeOptions(options);
    if (st.reader || w.writer) throw new TypeError('The stream is locked');
    pipe(this, writable, o).catch(() => {});
    return readable;
  }
  cancel(reason = undefined) { try { const st = streamArg(this); if (st.reader) throw new TypeError('The stream is locked'); return streamCancel(st, reason); } catch (x) { return Promise.reject(x); } }
  getReader(options = undefined) {
    streamArg(this);
    const { mode } = dict(options);
    if (mode !== undefined) { if (str(mode) !== 'byob') throw new TypeError('Bad mode'); return new ReadableStreamBYOBReader(this); }
    return new ReadableStreamDefaultReader(this);
  }
  tee() { return teeStream(this, false); }
  async *values(options = undefined) {
    const keep = !!dict(options).preventCancel, r = this.getReader();
    let finished = false;
    try { for (;;) { const { value, done } = await r.read(); if (done) { finished = true; return; } yield value; } } catch (x) { finished = true; throw x; } finally { if (!finished && !keep) await r.cancel(); r.releaseLock(); }
  }
  static from(list) {
    if (arguments.length < 1) few(1, arguments.length);
    if ((typeof list !== 'object' && typeof list !== 'function') || list === null) throw new TypeError('not iterable');
    const it = (list[Symbol.asyncIterator] ?? list[Symbol.iterator]);
    if (typeof it !== 'function') throw new TypeError('not iterable');
    const i = rApply(it, list, []);
    return new ReadableStream({ async pull(c) { const { value, done } = await i.next(); if (done) c.close(); else c.enqueue(await value); }, cancel(r) { return i.return?.(r); } }, { highWaterMark: 0 });
  }
}
oDefine(ReadableStream.prototype, Symbol.asyncIterator, { value: ReadableStream.prototype.values, writable: true, configurable: true });
idl(ReadableStream);
const markOf = (q, d) => { const m = q.highWaterMark === undefined ? d : +q.highWaterMark; if (Number.isNaN(m) || m < 0) throw new RangeError('Bad highWaterMark'); return m; };
const sizeOf = (q) => { const f = q.size; if (f === undefined) return undefined; if (typeof f !== 'function') throw new TypeError('size is not a function'); return (x) => f(x); };
function newStream(o, { pull, cancel, mark, size, bytes = false, started = false }) {
  const st = { octets: bytes, queue: [], size, sizes: [], total: 0, waiting: [], state: 'readable', closing: false, reader: null, pull, cancel, mark, started, pulling: false, again: false, disturbed: false, error: undefined };
  brand(o, st);
  st.controller = brand(oCreate((bytes ? ReadableByteStreamController : ReadableStreamDefaultController).prototype), { stream: st });
  return st;
}
/** A stream with one chunk: the bytes given by `get`. */
function byteStream(get) {
  const o = oCreate(ReadableStream.prototype);
  newStream(o, { pull(c) { const b = get(); if (b.length) c.enqueue(b.slice()); c.close(); }, mark: 0, bytes: true, started: true });
  return o;
}
async function readAll(stream) {
  const r = stream.getReader(), list = [];
  for (;;) {
    const { value, done } = await r.read();
    if (done) return concat(list);
    if (Object.prototype.toString.call(value) !== '[object Uint8Array]') throw new TypeError('The stream gives something else than bytes');
    list.push(value);
  }
}

// ---- Headers

const TOKEN = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;
const trimValue = (v) => v.replace(/^[\t\n\r ]+|[\t\n\r ]+$/g, '');
const byteString = (v) => { const s = `${v}`; if (/[^\x00-\xff]/.test(s)) throw new TypeError('The value has characters over U+00FF'); return s; };
const FORBIDDEN = new Set(['accept-charset', 'accept-encoding', 'access-control-request-headers', 'access-control-request-method', 'access-control-request-private-network', 'connection', 'content-length',
  'cookie', 'cookie2', 'date', 'dnt', 'expect', 'host', 'keep-alive', 'origin', 'referer', 'set-cookie', 'te', 'trailer', 'transfer-encoding', 'upgrade', 'via']);
const forbiddenHeader = (k, v) => { const n = lower(k); return FORBIDDEN.has(n) || n.startsWith('proxy-') || n.startsWith('sec-') || (['x-http-method', 'x-http-method-override', 'x-method-override'].includes(n) && v.split(',').some((m) => ['CONNECT', 'TRACE', 'TRACK'].includes(upper(m.trim())))); };
/** "CORS-safelisted request-header" */
function safelisted(k, v) {
  if (v.length > 128) return false;
  const bad = /[\x00-\x08\x10-\x1f"():<>?@[\\\]{}\x7f]/;
  switch (lower(k)) {
    case 'accept': return !bad.test(v);
    case 'accept-language': case 'content-language': return /^[0-9A-Za-z *,\-.;=]*$/.test(v);
    case 'content-type': return !bad.test(v) && ['application/x-www-form-urlencoded', 'multipart/form-data', 'text/plain'].includes(lower(v.split(';')[0].trim()));
    case 'range': return /^bytes=\d+-\d*$/.test(v);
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
    if (s.queue) { if (s.disturbed || s.reader) throw new TypeError('The stream was already used'); return { stream: v, type: null }; }
  }
  const b = bytesOf(v);
  if (b) return { bytes: b, type: null };
  return { bytes: utf8(usv(v)), type: 'text/plain;charset=UTF-8' };
}
const bodyUsed = (s) => { const stream = s.bodyStream ?? s.body?.stream; return s.used || (stream ? S(stream).disturbed : false); };
function bodyMembers(C, typeOf) {
  /** Reads the whole body once. */
  const consume = async (o, make) => {
    const s = S(o);
    if (s.headers === undefined) throw new TypeError('Illegal invocation');
    const stream = s.bodyStream ?? s.body?.stream;
    if (bodyUsed(s) || (stream && S(stream).reader)) throw new TypeError('The body was already read');
    if (s.body === null) return make(new Uint8Array(0), s);
    s.used = true;
    if (s.body.error) throw s.body.error;
    let bytes;
    if (stream) bytes = await readAll(stream); else bytes = s.body.bytes;
    if (s.body.error) throw s.body.error;
    return make(bytes, s);
  };
  mixin([C], {
    get body() {
      const s = S(this);
      if (s.body === null) return null;
      if (!s.bodyStream) { const used = s.used; s.bodyStream = s.body.stream ?? byteStream(() => { if (s.body.error) throw s.body.error; return s.body.bytes; }); if (used && !S(s.bodyStream).reader) { const r = S(s.bodyStream); s.bodyStream.getReader(); r.disturbed = true; streamClose(r); } }
      return s.bodyStream;
    },
    get bodyUsed() { const s = S(this); return s.body !== null && bodyUsed(s); },
    arrayBuffer() { return consume(this, (b) => b.slice().buffer); },
    blob() { return consume(this, (b, s) => brand(oCreate(Blob.prototype), { blob: true, bytes: b.slice(), type: blobMime(typeOf(s)) })); },
    bytes() { return consume(this, (b) => b.slice()); },
    json() { return consume(this, (b) => JSON.parse(utf8Text(b).replace(/^\ufeff/, ''))); },
    text() { return consume(this, (b) => utf8Text(b).replace(/^\ufeff/, '')); },
    /** The text, as it comes. */
    textStream() {
      const s = S(this), b = this.body;
      if (b === null) return byteStream(() => new Uint8Array(0)).pipeThrough(new win.TextDecoderStream());
      if (bodyUsed(s) || S(b).reader) throw new TypeError('The body was already read');
      return b.pipeThrough(new win.TextDecoderStream());
    },
    formData() {
      return consume(this, (b, s) => {
        const t = typeOf(s) ?? '', essence = lower(t.split(';')[0].trim());
        let list = null;
        if (essence === 'multipart/form-data') { const m = /boundary=(?:"([^"]*)"|([^;\s]*))/i.exec(t); if (m) list = parseMultipart(b, m[1] ?? m[2]); } else if (essence === 'application/x-www-form-urlencoded') list = parseForm(utf8Text(b));
        if (!list) throw new TypeError('The body is not a form');
        return brand(oCreate(FormData.prototype), { form: true, list });
      });
    },
  });
}
/** A media type as `Blob.type` shows it. */
function blobMime(t) {
  if (t === null) return '';
  const m = parseMime(t);
  return m === null ? '' : mimeText(m);
}
function parseMime(t) {
  const parts = t.replace(/^[\t\n\r ]+|[\t\n\r ]+$/g, '').match(/(?:[^;"]|"(?:[^"\\]|\\.)*"?)+/g) ?? [], m = /^([^/]+)\/([^/]+)$/.exec((parts[0] ?? '').trimEnd());
  if (!m || !TOKEN.test(m[1]) || !TOKEN.test(m[2])) return null;
  const params = new Map();
  for (const p of parts.slice(1)) {
    const i = p.indexOf('=');
    if (i < 0) continue;
    const k = lower(p.slice(0, i).trim());
    let v = p.slice(i + 1);
    if (v.startsWith('"')) v = v.replace(/^"((?:[^"\\]|\\.)*)"?.*$/s, '$1').replace(/\\(.)/g, '$1'); else { v = v.trimEnd(); if (v === '') continue; }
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
const methodName = (m) => { const t = byteString(m); if (!TOKEN.test(t)) throw new TypeError(`'${t}' is not a method`); const u = upper(t); if (['CONNECT', 'TRACE', 'TRACK'].includes(u)) throw new TypeError(`'${t}' is not allowed`); return METHODS.has(u) ? u : t; };
const oneOf = (v, list, what) => { const t = str(v); if (!list.includes(t)) throw new TypeError(`'${t}' is not a valid ${what}`); return t; };
const POLICIES = ['', 'no-referrer', 'no-referrer-when-downgrade', 'same-origin', 'origin', 'strict-origin', 'origin-when-cross-origin', 'strict-origin-when-cross-origin', 'unsafe-url'];
class Request {
  constructor(input, init = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const d = dict(init);
    let s, from = null;
    if (branded(input) && S(input).method !== undefined && S(input).headers) { from = S(input); s = { ...from, headers: null, body: from.body, bodyStream: undefined, used: false, dest: '', reload: false, inWorker: undefined }; } else {
      const u = hUrlParse(usv(input), baseUrl(S(document)));
      if (u === null) throw new TypeError(`'${str(input)}' is not a valid address`);
      if (u[USERNAME] !== '' || u[PASSWORD] !== '') throw new TypeError('The address has a user name or a password');
      s = { method: 'GET', blob: blobAt(u[HREF]), url: u[HREF], mode: 'cors', credentials: 'same-origin', cache: 'default', redirect: 'follow', referrer: 'about:client', referrerPolicy: '', integrity: '', keepalive: false, duplex: 'half', body: null, signal: null };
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
/** `copies`: the second one gets copies of the pieces, so that nobody changes what the other reads. */
function teeStream(stream, copies) {
  const st = streamArg(stream);
  if (st.reader) throw new TypeError('The stream is locked');
  const reader = stream.getReader(), outs = [], gone = [false, false], why = [], end = Promise.withResolvers();
  let reading = false, again = false;
  const pull = () => {
    if (reading) { again = true; return; }
    reading = true;
    streamRead(st).then(({ value, done }) => {
      again = false;
      outs.forEach((o, i) => { if (gone[i]) return; if (done) endReadable(o); else if (o.state === 'readable') streamAdd(o, i === 1 && copies ? structuredClone(value) : st.octets && i === 1 && !gone[0] ? value.slice() : value); });
      reading = false;
      if (done) { if (!gone[0] || !gone[1]) end.resolve(undefined); } else if (again) pull();
    }, () => { reading = false; });
  };
  reader.closed.catch((e) => { for (const o of outs) streamError(o, e); if (!gone[0] || !gone[1]) end.resolve(undefined); });
  const list = [0, 1].map((i) => {
    const o = oCreate(ReadableStream.prototype);
    outs.push(newStream(o, { pull, cancel: (r) => { gone[i] = true; why[i] = r; if (gone[0] && gone[1]) end.resolve(streamCancel(st, why)); return end.promise; }, mark: st.octets ? 0 : 1, bytes: st.octets }));
    return o;
  });
  Promise.resolve().then(() => { for (const o of outs) { o.started = true; streamPull(o); } });
  return list;
}
function cloneBody(s, c) {
  if (s.body && (s.bodyStream || s.body.stream)) { const [a, b] = teeStream(s.bodyStream ?? s.body.stream, true); s.bodyStream = a; s.body = { ...s.body, stream: a }; c.bodyStream = b; c.body = { ...s.body, stream: b }; }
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
  if (status < 200 || status > 599) throw new RangeError('The status is not between 200 and 599');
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

const networkError = (why) => new TypeError(`The request failed: ${why}`);
/** One exchange: resolves to { status, text, headers, bytes }, or rejects. Returns a function that stops it. */
function exchange(r, done) {
  const id = ++X.requestId;
  X.requests.set(id, { done, feed: null, view: r.view });
  hRequest(id, r.method, r.url, r.headers.map(([k, v]) => `${k}: ${v}`).join('\n'), r.bytes ? r.bytes.slice().buffer : null, r.cookies, r.side ?? 0, r.cache ?? 'default', r.part ?? '');
  return () => { if (X.requests.delete(id)) hCancel(id); };
}
const headerList = (text) => (text === '' ? [] : text.split('\n').map((l) => { const i = l.indexOf(':'); return [l.slice(0, i), trimValue(l.slice(i + 1))]; }));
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
const blobAt = (url) => (url.startsWith('blob:') ? X.blobs.get(url.split('#')[0]) : undefined);
/** The headers of another site's answer that scripts may read. */
function exposed(h, credentials) {
  const open = (headerOf(h, 'access-control-expose-headers') ?? '').split(',').map((x) => lower(x.trim()));
  return h.filter((x) => SAFELISTED_RESPONSE.has(lower(x[0])) || open.includes(lower(x[0])) || (open.includes('*') && !credentials));
}
// ---- files asked for before their turn (`<link rel=preload>`, the look ahead of the parser): whoever needs them later takes
// them from `early` of the document: what was asked → { x: the answer, waiting }.

const earlyKey = (r) => `${r.dest ?? ''} ${r.mode} ${r.credentials} ${r.url.replace(/#.*$/s, '')}`;
/** Asks for a file early, if it is not on its way already. */
function askEarly(r) {
  const d = r.doc, k = earlyKey(r), list = (d.early ??= new Map()), old = list.get(k);
  if (old) { if (r.blocking) old.r.blocking = true; return old; }
  const e = { x: null, waiting: [], stop: undefined, integrity: r.integrity ?? '', r: { method: 'GET', headers: [], bytes: null, redirect: 'follow', inner: true, fresh: true, ...r } };
  list.set(k, e);
  e.stop = doFetch(e.r, (a) => {
    const done = (x) => {
      // A file that is not the expected one is not given to anybody (a module is brought again).
      if (r.integrity && !r.module && x.error === undefined && (x.type === 'opaque' || !checkIntegrity(r.integrity, x.bytes ?? new Uint8Array(0)))) x = { error: 'the content is not the expected one (integrity)' };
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
    if (scheme === 'data:') {
      const x = readData(url);
      if (typeof x === 'string') { later({ error: x }); return; }
      const { mime, data } = x;
      later({ status: 200, text: 'OK', headers: [['Content-Type', mime ? mimeText(mime) : 'text/plain;charset=US-ASCII']], bytes: method === 'HEAD' ? new Uint8Array(0) : new Uint8Array(data), url, redirected: hops > 0, type: 'basic' });
      return;
    }
    if (scheme === 'blob:') {
      const b = r.blob ?? blobAt(url);
      if (!b || method !== 'GET') { later({ error: 'unknown blob address' }); return; }
      const range = headerOf(headers, 'range');
      let data = b.bytes, status = 200;
      const extra = [];
      if (range !== null) {
        const m = /^bytes=[\t ]*(\d*)[\t ]*-[\t ]*(\d*)$/.exec(range.replace(/^[\t ]+|[\t ]+$/g, ''));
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
    // (Asked for already: what the page lets it bring was looked at again just now.)
    if (hops === 0 && r.doc?.early?.size && !r.fresh) { const s = takeEarly(r, fin); if (s !== null) { stop = s; return; } }
    const rest = () => {
    if (mixed(r, url)) { later({ error: 'a page brought safely does not use plain http' }); return; }
    const same = nav || (!tainted && (p[ORIGIN] === origin || (scheme === 'file:' && origin === 'null')));
    if (!same && r.mode === 'same-origin') { later({ error: 'another site' }); return; }
    if (!same && r.mode === 'no-cors' && r.redirect !== 'follow') { later({ error: 'redirect mode' }); return; }
    const cors = !same && r.mode === 'cors', credentials = r.credentials === 'include' || (r.credentials === 'same-origin' && same);
    if (!same && (p[USERNAME] !== '' || p[PASSWORD] !== '') && hops > 0) { later({ error: 'a redirect with a user name' }); return; }
    // Too much of what is allowed is not allowed either.
    const much = headers.reduce((n, [k, v]) => n + (safelisted(k, v) ? v.length : 0), 0) > 1024;
    const unsafe = headers.filter(([k, v]) => much || !safelisted(k, v)).map((h) => lower(h[0])).sort();
    const preflight = cors && (!['GET', 'HEAD', 'POST'].includes(method) || (unsafe.length > 0 && !r.simple) || r.forcePreflight);
    const sent = headers.slice();
    // A navigation that a service worker sends on is still of the page that has asked for it: its site, its cookies.
    const by = r.first ? { ...r, ...r.first } : r, trail = r.first ? [...r.first.trail, ...urls] : urls;
    const ref = contextHeaders(sent, by, { p, urls: trail, origin: r.first && origin !== 'null' ? r.first.origin : origin, method, cors, policy });
    // (After a redirect, what was said before is what can still be said.)
    r = { ...r, referrer: ref ?? '' };
    if (headerOf(sent, 'accept') === null) sent.push(['Accept', acceptFor(r)]);
    if (headerOf(sent, 'accept-language') === null) sent.push(['Accept-Language', 'ro-RO,ro;q=0.9,en;q=0.8']);
    /** Does the answer let our origin read it? */
    const allowed = (h) => { const o = headerOf(h, 'access-control-allow-origin'); if (o === '*' && !credentials) return true; return o === origin && (!credentials || headerOf(h, 'access-control-allow-credentials') === 'true'); };
    const main = () => {
      stop = exchange({ view: r.doc?.view, method, url: url.replace(/#.*$/s, ''), headers: sent, bytes, cookies: credentials, side: cookieSide({ ...by, method }, trail), cache: r.cache, part: partitionOf(r.doc) }, (a) => {
        if (stopped) return;
        if (a.error !== undefined) { if (!same) open = false; fin(a); return; }
        if (!same || tainted || (nav && r.doc && p[ORIGIN] !== originOf(r.doc))) { const v = headerOf(a.headers, 'timing-allow-origin'), o = r.doc ? originText(r.doc) : origin; if (v === null || !v.split(',').some((t) => t.trim() === '*' || t.trim() === o)) open = false; }
        const refuse = (x) => { a.feed?.drop(); fin(x); };
        if (cors && !allowed(a.headers)) { refuse({ error: 'the other site does not allow it (CORS)' }); return; }
        if (r.mode === 'no-cors' && !same && !resourceAllowed(a.headers, r.doc ? originOf(r.doc) : origin, url)) { refuse({ error: 'the other site keeps it for itself (Cross-Origin-Resource-Policy)' }); return; }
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
        const type = same ? 'basic' : cors ? 'cors' : 'opaque';
        if (type === 'opaque' && !r.inner) { if (r.whole) { fin({ status: 0, text: '', headers: [], bytes: null, url: '', redirected: false, type, hidden: { status: a.status, text: a.text, headers: a.headers, bytes: a.bytes, feed: a.feed, url } }); return; } refuse({ status: 0, text: '', headers: [], bytes: null, url: '', redirected: false, type }); return; }
        let h = a.headers.filter((x) => !['set-cookie', 'set-cookie2'].includes(lower(x[0])));
        if (type === 'cors' && !r.inner) h = exposed(h, credentials);
        const empty = method === 'HEAD' || NULL_BODY.has(a.status);
        if (empty) a.feed?.drop();
        fin({ status: a.status, text: a.text, headers: h, bytes: empty || a.feed ? null : a.bytes, feed: empty ? undefined : a.feed, url, redirected: hops > 0, type, referrer: ref, noBody: NULL_BODY.has(a.status) });
      });
    };
    if (!preflight) { main(); return; }
    const ask = [['Accept', '*/*'], ['Access-Control-Request-Method', method], ['Origin', origin]];
    if (unsafe.length) ask.push(['Access-Control-Request-Headers', [...new Set(unsafe)].join(',')]);
    if (ref !== null) ask.push(['Referer', ref]);
    fetchMetadata(ask, { ...r, dest: '' }, urls);
    stop = exchange({ view: r.doc?.view, method: 'OPTIONS', url: url.replace(/#.*$/s, ''), headers: ask, bytes: null, cookies: false }, (a) => {
      a.feed?.drop();
      if (stopped) return;
      const words = (n) => (a.error !== undefined ? [] : (headerOf(a.headers, n) ?? '').split(',').map((x) => x.trim()));
      const methods = words('access-control-allow-methods'), names = words('access-control-allow-headers').map(lower);
      const ok = a.error === undefined && [...methods, ...names].every((x) => x === '' || TOKEN.test(x)) && a.status >= 200 && a.status <= 299 && allowed(a.headers)
        && (['GET', 'HEAD', 'POST'].includes(method) || methods.includes(method) || (methods.includes('*') && !credentials))
        && unsafe.every((n) => names.includes(n) || (names.includes('*') && !credentials && n !== 'authorization'));
      if (!ok) { fin({ error: 'the other site does not allow it (CORS)' }); return; }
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
      fin({ status: a.status, text: a.text, headers: a.headers, bytes: a.type === 'opaque' || empty || a.feed ? null : a.bytes ?? new Uint8Array(0), feed: empty ? undefined : a.feed, url: a.url || url, redirected: a.redirected, type: a.type === 'default' ? 'default' : a.type, hidden: a.hidden, referrer: r.doc ? referrerText(referrerUrl(r.doc), policy, p) : '', noBody: NULL_BODY.has(a.status), byService: true });
    });
  };
  step();
  return () => { stopped = true; stop(); };
}
function fetch(input, init = undefined) {
  const p = Promise.withResolvers();
  let r;
  try { if (arguments.length < 1) few(1, arguments.length); r = new Request(input, init); } catch (x) { p.reject(x); return p.promise; }
  const s = S(r), signal = S(s.signal);
  if (signal.aborted) { s.body?.stream && !S(s.body.stream).reader && s.body.stream.cancel(signal.reason).catch(() => {}); p.reject(signal.reason); return p.promise; }
  let stop = () => {}, response = null;
  addAbort(signal, () => {
    stop();
    p.reject(signal.reason);
    if (response && response.body && !bodyUsed(response)) { response.body.error = signal.reason; const b = response.bodyStream ?? response.body.stream; if (b) streamError(S(b), signal.reason); } else if (response?.body?.stream) streamError(S(response.body.stream), signal.reason);
  });
  const go = (bytes) => {
    if (signal.aborted) return;
    stop = doFetch({
      method: s.method, url: s.url, blob: s.blob, headers: S(s.headers).list, bytes, streamed: !!s.body?.stream, mode: s.mode, credentials: s.credentials, redirect: s.redirect, origin: originText(S(document)), referrer: s.referrer, referrerPolicy: s.referrerPolicy, cache: s.cache, wants: s.integrity, whole: S(win).whole, kept: s.keepalive, first: s.first, navigates: s.mode === 'navigate',
    }, answer);
  };
  const answer = (a) => {
      if (a.error !== undefined) { p.reject(networkError(a.error)); return; }
      const wants = s.integrity.trim();
      if (a.feed && wants !== '') { gather(a.feed, (bytes, error) => (error === null ? answer({ ...a, feed: undefined, bytes }) : p.reject(networkError(error)))); return; }
      if (wants !== '' && !checkIntegrity(wants, a.bytes)) { p.reject(networkError('the content is not the expected one (integrity)')); return; }
      response = { hidden: a.hidden, type: a.type, url: a.url, redirected: a.redirected, status: a.status, statusText: a.text, headers: newHeaders('immutable', a.headers), body: a.feed ? { stream: feedStream(a.feed) } : a.bytes === null ? null : { bytes: a.bytes }, used: false };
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
function gather(feed, then) { const list = []; feed.read((b) => { list.push(b); }, (error) => then(concat(list), error)); }
/** The body of a Response whose bytes are still coming. */
function feedStream(feed) {
  const o = oCreate(ReadableStream.prototype);
  const st = newStream(o, { cancel: () => feed.drop(), mark: 0, bytes: true, started: true });
  feed.read((b) => { if (b.length && st.state === 'readable' && !st.closing) streamAdd(st, b); }, (error) => { if (error !== null) streamError(st, networkError(error)); else endReadable(st); });
  return o;
}
/** Subresource Integrity: the strongest algorithm given has to match. */
function checkIntegrity(text, bytes) {
  const list = text.split(/[\t\n\f\r ]+/).map((t) => /^(sha(256|384|512))-([A-Za-z0-9+/_-]+={0,2})(?:\?.*)?$/.exec(t)).filter(Boolean);
  if (list.length === 0) return true;
  if (bytes === null) return false;
  const best = Math.max(...list.map((m) => +m[2])), sum = new Uint8Array(hHash(best, bytes.slice().buffer)).toBase64();
  return list.some((m) => +m[2] === best && m[3].replace(/-/g, '+').replace(/_/g, '/').replace(/=+$/, '') === sum.replace(/=+$/, ''));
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
    if (!TOKEN.test(m)) fail('SyntaxError', `'${m}' is not a method`);
    try { m = methodName(m); } catch { fail('SecurityError', `'${m}' is not allowed`); }
    const u = hUrlParse(usv(url), baseUrl(S(document)));
    if (u === null) fail('SyntaxError', `'${str(url)}' is not a valid address`);
    let href = u[HREF];
    if (u[HOST] !== '') { if (user !== null && user !== undefined) href = hUrlSet(href, USERNAME, usv(user))[HREF]; if (password !== null && password !== undefined) href = hUrlSet(href, PASSWORD, usv(password))[HREF]; }
    if (!async && (s.timeout !== 0 || s.kind !== '')) fail('InvalidAccessError', 'Not for synchronous requests');
    s.stop?.();
    Object.assign(s, { method: m, url: href, blob: blobAt(href), async: !!async, headers: [], answer: null, sending: false, cache: undefined, stop: null, failed: false, sentUpload: false });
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
      if (a.error !== undefined) { xhrFailed(this, s, 'error'); return; }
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
        if (error !== null) { xhrFailed(this, s, 'error'); return; }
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
      case 'arraybuffer': s.cache = b.slice().buffer; break;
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
const syncHeaders = (url, method, p) => { const l = [], d = S(document); contextHeaders(l, { mode: 'cors', doc: d, dest: '' }, { p, urls: [url], origin: originText(d), method, cors: false, policy: policyOf(d) }); return l; };
/** A synchronous request: the page engine waits for the answer (only the same site). */
function syncFetch(s, bytes) {
  let url = s.url, method = s.method, moved = 0;
  const begun = hNow(), tell = (x, hops) => { if (/^http/.test(s.url)) S(win).api.timing({ r: { by: 'xmlhttprequest', dest: '' }, x, url: s.url, begun, moved, hops, came: hNow(), size: x.bytes?.length ?? 0, open: x.error === undefined }); };
  for (let i = 0; i < 20; i++) {
    let p = hUrlParse(url, null);
    if (p[PROTOCOL] === 'data:' || p[PROTOCOL] === 'blob:') { fail('NetworkError', 'Not for synchronous requests'); }
    if (X.policed && upgrades(S(document)) && p[PROTOCOL] === 'http:') { url = toHttps(p); p = hUrlParse(url, null); }
    if (X.policed && policyStops(S(document), { dest: '' }, p, s.url, i)) { s.ready = 4; fail('NetworkError', 'The policy of the page (CSP) does not allow it'); }
    const a = p[ORIGIN] === originText(S(document)) || p[PROTOCOL] === 'file:' ? hRequestNow(method, url.replace(/#.*$/s, ''), [...s.headers, ['Accept', '*/*'], ...syncHeaders(url, method, p)].map(([k, v]) => `${k}: ${v}`).join('\n'), bytes ? bytes.slice().buffer : null, true, 0, 'default', partitionOf(S(document))) : null;
    if (a === null) { s.ready = 4; tell({ error: 'no answer' }, i); fail('NetworkError', 'The request failed'); }
    const headers = a[2] === '' ? [] : a[2].split('\n').map((l) => { const k = l.indexOf(':'); return [l.slice(0, k), trimValue(l.slice(k + 1))]; });
    const to = REDIRECTS.has(a[0]) ? headerOf(headers, 'location') : null;
    if (to !== null) { const n = hUrlParse(to, url); if (n === null) fail('NetworkError'); url = n[HREF]; if (a[0] === 303 || (method === 'POST' && a[0] < 303)) { method = 'GET'; bytes = null; } moved = hNow(); continue; }
    tell({ status: a[0], headers, type: 'basic', bytes: new Uint8Array(a[3]), url }, i);
    s.answer = { status: a[0], text: a[1], headers, bytes: method === 'HEAD' ? new Uint8Array(0) : new Uint8Array(a[3]), url };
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
  if (s.answer.bytes.length === 0) return null;
  const html = m.essence === 'text/html';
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
