// What goes from one place to another: DataTransfer (HTML 6.11.3, for drag and drop and the clipboard), the clipboard (Clipboard API and events).

// ---- DataTransfer. `s.mode` = 'rw' (a page fills it), 'ro' (a page reads it), 'hidden' (only the types are seen), 'off' (the event is over)

class DataTransferItem {
  constructor() { illegal(); }
  get kind() { const s = S(this); return itemHere(s) ? s.entry.kind : ''; }
  get type() { const s = S(this); return itemHere(s) ? s.entry.type : ''; }
  getAsString(f) {
    const s = S(this);
    if (arguments.length < 1) few(1, arguments.length);
    if (f === null || f === undefined) return;
    if (typeof f !== 'function') throw new TypeError('not a function');
    if (!itemHere(s) || !readableItems(s.from) || s.entry.kind !== 'string') return;
    const t = s.entry.data;
    addTimer(() => f(t), 0, false, []);
  }
  getAsFile() { const s = S(this); return itemHere(s) && readableItems(s.from) && s.entry.kind === 'file' ? s.entry.data : null; }
}
idl(DataTransferItem);
const readableItems = (d) => d.mode === 'rw' || d.mode === 'ro';
const itemHere = (s) => s.from.mode !== 'off' && s.from.list.includes(s.entry);
const itemOf = (from, entry) => (entry.item ??= brand(oCreate(DataTransferItem.prototype), { from, entry }));
class DataTransferItemList {
  constructor() { illegal(); }
  get length() { const d = S(this).from; return d.mode === 'off' ? 0 : d.list.length; }
  add(data, type = undefined) {
    const d = S(this).from, n = arguments.length;
    if (n < 1) few(1, n);
    let entry;
    if (branded(data) && S(data).blob && n < 2) entry = { kind: 'file', type: lower(S(data).type), data };
    else { if (n < 2) throw new TypeError('not a File'); entry = { kind: 'string', type: lower(str(type)), data: str(data) }; }
    if (d.mode !== 'rw') return null;
    if (entry.kind === 'string' && d.list.some((i) => i.kind === 'string' && i.type === entry.type)) fail('NotSupportedError', 'The type is already there');
    d.list.push(entry);
    return itemOf(d, entry);
  }
  remove(i) { const d = S(this).from; if (arguments.length < 1) few(1, arguments.length); if (d.mode !== 'rw') fail('InvalidStateError', 'Nothing can be taken out now'); if (d.list[i >>> 0] !== undefined) d.list.splice(i >>> 0, 1); }
  clear() { const d = S(this).from; if (d.mode === 'rw') d.list.length = 0; }
}
idl(DataTransferItemList);
oDefine(DataTransferItemList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const itemListHandler = listHandler({ items: (s) => (s.from.mode === 'off' ? [] : s.from.list.map((e) => itemOf(s.from, e))) });
const filesOfItems = (d) => (readableItems(d) ? d.list.filter((i) => i.kind === 'file').map((i) => i.data) : []);
const fileListHandler = listHandler({ items: (s) => (s.from ? filesOfItems(s.from) : s.items) });
const dataType = (t) => { const x = lower(str(t)).trim(); return x === 'text' ? 'text/plain' : x === 'url' ? 'text/uri-list' : x; };
const DROPS = ['none', 'copy', 'link', 'move'], ALLOWED = ['none', 'copy', 'copyLink', 'copyMove', 'link', 'linkMove', 'move', 'all', 'uninitialized'];
function transferState(mode = 'rw', list = [], allowed = 'none') {
  const s = { list, mode, drop: 'none', allowed };
  s.items = makeList(DataTransferItemList.prototype, itemListHandler, { from: s });
  return s;
}
class DataTransfer {
  constructor() { brand(this, transferState()); }
  get dropEffect() { return S(this).drop; } set dropEffect(v) { const t = str(v); if (DROPS.includes(t)) S(this).drop = t; }
  get effectAllowed() { return S(this).allowed; } set effectAllowed(v) { const s = S(this), t = str(v); if (s.mode === 'rw' && ALLOWED.includes(t)) s.allowed = t; }
  get items() { return S(this).items; }
  get types() {
    const s = S(this), l = s.mode === 'off' ? [] : [...s.list.filter((i) => i.kind === 'string').map((i) => i.type), ...(s.list.some((i) => i.kind === 'file') ? ['Files'] : [])];
    if (!s.types || s.types.length !== l.length || s.types.some((t, i) => t !== l[i])) s.types = Object.freeze(l);
    return s.types;
  }
  get files() { const s = S(this); return (s.files ??= makeList(FileList.prototype, fileListHandler, { from: s, get items() { return filesOfItems(s); } })); }
  getData(type) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), asked = lower(str(type)).trim(), t = dataType(type), found = readableItems(s) ? s.list.find((i) => i.kind === 'string' && i.type === t)?.data ?? '' : '';
    return asked === 'url' ? found.split(/\r\n|\n/).map((l) => l.trim()).find((l) => l !== '' && !l.startsWith('#')) ?? '' : found;
  }
  setData(type, data) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this), t = dataType(type), d = str(data);
    if (s.mode !== 'rw') return;
    const i = s.list.findIndex((x) => x.kind === 'string' && x.type === t);
    if (i >= 0) s.list.splice(i, 1);
    s.list.push({ kind: 'string', type: t, data: d });
  }
  clearData(type = undefined) { const s = S(this), t = type === undefined ? null : dataType(type); if (s.mode !== 'rw') return; for (let i = s.list.length - 1; i >= 0; i--) if (s.list[i].kind === 'string' && (t === null || s.list[i].type === t)) s.list.splice(i, 1); }
  setDragImage(image, x, y) { const s = S(this); if (arguments.length < 3) few(3, arguments.length); if (!branded(image) || S(image).k !== ELEMENT) throw new TypeError('not an Element'); if (s.mode === 'rw') s.image = [image, x | 0, y | 0]; }
}
idl(DataTransfer);
const newTransfer = (mode, list, allowed) => brand(oCreate(DataTransfer.prototype), transferState(mode, list, allowed));
const textEntry = (type, data) => ({ kind: 'string', type, data });
const transferArg = (v) => { if (v !== null && !(branded(v) && S(v).list && S(v).mode)) throw new TypeError('not a DataTransfer'); return v; };
{
  eventSpecs.get(eventClass('ClipboardEvent', Event, [['clipboardData', 'any', null]])).convert.clipboardData = transferArg;
  eventSpecs.get(win.DragEvent ?? eventClass('DragEvent', MouseEvent, [['dataTransfer', 'any', null]])).convert.dataTransfer = transferArg;
  eventSpecs.get(InputEvent).convert.dataTransfer = transferArg;
  const c = eventSpecs.get(eventClass('ClipboardChangeEvent', Event, [['types', 'any', Object.freeze([])], ['changeId', 'any', 0n]], {}, { expose: win.isSecureContext })).convert;
  c.types = (v) => Object.freeze([...v].map(str)); c.changeId = (v) => BigInt.asUintN(128, BigInt(v));
}

// ---- the clipboard. X.clip = [{ type, bytes }]: what was copied last; the page engine keeps the one of the whole system

const CLIP_TYPES = ['text/plain', 'text/html', 'image/png', 'image/svg+xml', 'text/uri-list'];
const onClip = () => { const l = hClip(); if (l === null) return X.clip ?? []; const out = []; for (let i = 0; i < l.length; i += 2) out.push({ type: l[i], bytes: new Uint8Array(l[i + 1]) }); return out; };
function putClip(list) { X.clip = list; X.clipAt = (X.clipAt ?? 0) + 1; hSetClip(...list.flatMap((e) => [e.type, e.bytes.slice().buffer])); clipChanged(list); }
X.clipHeard ??= new Set();
/** The pages that listen hear that the clipboard holds something else (only its types). */
function clipChanged(list) { const types = list.map((e) => e.type).filter((t) => CLIP_TYPES.includes(t)); for (const tell of X.clipHeard) tell(types); }
/** From what a page wrote (DataTransfer) to the clipboard, and back. */
const clipOfTransfer = (s) => s.list.map((i) => (i.kind === 'string' ? { type: i.type, bytes: utf8(i.data) } : { type: i.type, bytes: S(i.data).bytes }));
const transferOfClip = () => onClip().map((e) => (/^(?:text\/|web )/.test(e.type) ? textEntry(e.type, utf8Text(e.bytes)) : { kind: 'file', type: e.type, data: new File([e.bytes], `image.${e.type.slice(6)}`, { type: e.type }) }));
/** HTML from somewhere else: without what could run. */
function harmlessHtml(text) {
  const d = parseHtmlDocument(text);
  for (const e of d.querySelectorAll('script, iframe, object, embed, base, meta, link, noscript, template')) e.remove();
  for (const e of d.querySelectorAll('*')) for (const a of [...e.attributes]) if (/^on/i.test(a.name) || (/^(?:href|src|action|formaction|xlink:href)$/i.test(a.name) && /^[\s\x00-\x20]*javascript:/i.test(a.value))) e.removeAttribute(a.name);
  return d;
}
const cleanHtml = (text) => { const d = harmlessHtml(text); return /<html|<head/i.test(text) && d.head.childNodes.length ? d.documentElement.outerHTML : d.body.innerHTML; };
function mayClip(name) {
  const d = S(document);
  if (!d.view || S(win).dead) fail('NotAllowedError', 'The page is gone');
  if (!permits(d, name)) fail('NotAllowedError', 'The page that holds this one does not allow it');
  const state = permissionState(name);
  if (state === 'denied' || (state !== 'granted' && !(name === 'clipboard-write' && userActive()))) fail('NotAllowedError', 'The user did not allow it');
}
const clipType = (t) => { const web = t.startsWith('web '), m = parseMime(web ? t.slice(4) : t); return m === null ? null : `${web ? 'web ' : ''}${m.essence}`; };
const essenceText = (t) => lower((t.startsWith('web ') ? t.slice(4) : t).split(';')[0].trim());
class ClipboardItem {
  constructor(items, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    if (items === null || (typeof items !== 'object' && typeof items !== 'function')) throw new TypeError('not a record');
    const keys = rOwnKeys(items).filter((k) => typeof k === 'string' && oGetDesc(items, k)?.enumerable), style = options === undefined || options === null ? undefined : options.presentationStyle;
    if (style !== undefined && !['unspecified', 'inline', 'attachment'].includes(str(style))) throw new TypeError('not a presentation style');
    if (keys.length === 0) throw new TypeError('The item is empty');
    const data = new Map();
    for (const k of keys) { const t = clipType(k); if (t === null) throw new TypeError(`'${k}' is not a type`); const p = Promise.resolve(items[k]); rApply(then, p, [undefined, () => {}]); data.set(t, p); }
    brand(this, { data, style: style === undefined ? 'unspecified' : str(style), types: Object.freeze([...data.keys()]) });
  }
  get presentationStyle() { return S(this).style; }
  get types() { return S(this).types; }
  getType(type) {
    return promised(() => {
      const s = S(this), n = arguments.length;
      if (n < 1) few(1, n);
      const t = clipType(str(type));
      if (t === null) throw new TypeError('not a type');
      if (!s.data.has(t)) fail('NotFoundError', 'Not in the item');
      if (s.at !== undefined && s.at !== X.clipAt) fail('InvalidStateError', 'The clipboard holds something else now');
      return rApply(then, s.data.get(t), [(v) => (typeof v === 'string' || !branded(v) ? new Blob([str(v)], { type: t }) : v)]);
    });
  }
  static supports(type) { if (arguments.length < 1) few(1, arguments.length); const t = str(type); if (t.startsWith('web ')) return clipType(t) !== null && clipType(t) === lower(t); return CLIP_TYPES.includes(t); }
}
class Clipboard extends EventTarget {
  constructor() { illegal(); }
  read(options = undefined) {
    return promised(() => {
      S(this);
      let raw = [];
      if (options !== undefined && options !== null) { const u = options.unsanitized; if (u !== undefined) { if (u === null || typeof u !== 'object') throw new TypeError('not a list'); raw = [...u].map(str); } }
      if (raw.some((t) => t !== 'text/html')) fail('NotAllowedError', 'Only text/html can be read as it is');
      mayClip('clipboard-read');
      const at = X.clipAt ??= 0, data = new Map();
      for (const e of onClip()) {
        if (!CLIP_TYPES.includes(e.type) && !e.type.startsWith('web ')) continue;
        data.set(e.type, Promise.resolve(new Blob([(e.type === 'text/html' || e.type === 'image/svg+xml') && !raw.includes(e.type) ? cleanHtml(utf8Text(e.bytes)) : e.bytes], { type: e.type })));
      }
      return clipLater(() => (data.size ? [brand(oCreate(ClipboardItem.prototype), { data, style: 'unspecified', types: Object.freeze([...data.keys()]), at })] : []));
    });
  }
  readText() { return promised(() => { S(this); mayClip('clipboard-read'); const e = onClip().find((x) => x.type === 'text/plain'); return clipLater(() => (e ? utf8Text(e.bytes) : '')); }); }
  write(data) {
    return promised(() => {
      const s = S(this), n = arguments.length;
      if (n < 1) few(1, n);
      if (data === null || typeof data !== 'object' || typeof data[Symbol.iterator] !== 'function') throw new TypeError('not a list of ClipboardItem');
      const items = [...data];
      for (const i of items) if (!branded(i) || !(S(i).data instanceof Map)) throw new TypeError('not a ClipboardItem');
      mayClip('clipboard-write');
      if (items.length > 1) fail('NotAllowedError', 'Only one item');
      if (items.length === 0) return clipLater(() => { putClip([]); });
      const l = [...S(items[0]).data], turn = s.turn = {};
      if (l.filter(([t]) => t.startsWith('web ')).length > 100) fail('NotAllowedError', 'Too many types');
      for (const [t] of l) if (!t.startsWith('web ') && !CLIP_TYPES.includes(t)) fail('NotAllowedError', `${t} cannot be written`);
      return (async () => {
        const out = [];
        for (const [type, p] of l) {
          const v = await p;
          let bytes;
          if (typeof v === 'string' || !branded(v)) bytes = utf8(usv(v)); else { if (essenceText(S(v).type) !== essenceText(type)) fail('NotAllowedError', 'The Blob is of another type'); bytes = S(v).bytes; }
          if (type === 'text/html' || type === 'image/svg+xml') bytes = utf8(type === 'text/html' ? cleanHtml(utf8Text(bytes)) : utf8Text(bytes));
          if (type === 'image/png' && !(bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47)) fail('DataError', 'Not a PNG picture');
          out.push({ type, bytes });
        }
        if (s.turn !== turn) fail('AbortError', 'Something else is written instead');
        if (S(win).dead) fail('NotAllowedError', 'The page is gone');
        await clipLater(() => putClip(out));
      })();
    });
  }
  writeText(text) { return promised(() => { const s = S(this); if (arguments.length < 1) few(1, arguments.length); const t = str(text); mayClip('clipboard-write'); s.turn = {}; return clipLater(() => putClip([{ type: 'text/plain', bytes: utf8(usv(t)) }])); }); }
}
const clipLater = (f) => new Promise((ok, no) => { addTimer(() => { try { ok(f()); } catch (x) { no(x); } }, 0, false, []); });
handlerAccessors(Clipboard.prototype, ['clipboardchange']);
idl(ClipboardItem, { expose: win.isSecureContext });
idl(Clipboard, { expose: win.isSecureContext });
if (win.isSecureContext) member(Navigator, { get clipboard() { return (S(this).clipboard ??= newClipboard()); } });
function newClipboard() {
  const c = brand(oCreate(Clipboard.prototype), { listeners: null });
  S(c).self = c;
  let last = null;
  X.clipHeard.add((types) => addTimer(() => { if (S(win).dead || last === X.clipAt || !S(c).listeners?.length) return; last = X.clipAt; dispatch(S(c), c, makeEvent(win.ClipboardChangeEvent, 'clipboardchange', { types: Object.freeze(types), changeId: BigInt(X.clipAt) })); }, 0, false, []));
  return c;
}
