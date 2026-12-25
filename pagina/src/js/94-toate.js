// What every big browser has and pages call without asking first: small things of many standards, found by comparing the lists of names.

const { Error: OwnError } = win;
oDefine(OwnError, 'captureStackTrace', { value: function captureStackTrace(error, constructor = undefined) {
  if ((typeof error !== 'object' && typeof error !== 'function') || error === null) throw new TypeError('not an object');
  let head = 'Error';
  try { head = `${OwnError.prototype.toString.call(error)}`; } catch { /* it stays so */ }
  const lines = `${new OwnError('').stack ?? ''}`.split('\n').slice(1), own = typeof constructor === 'function' && constructor.name ? lines.findIndex((l) => new RegExp(`\\bat (?:new )?${constructor.name.replace(/[$]/g, '\\$&')} `).test(l)) : -1;
  oDefine(error, 'stack', { value: [head, ...lines.slice(own + 1)].join('\n'), writable: true, enumerable: false, configurable: true });
}, writable: true, enumerable: false, configurable: true });

// ---- the mouse and its wheel (UI Events, the old names)

const turned = (e, k) => { const s = S(e), v = s[k] ?? 0; return s.notch ? Math.round(v * -1.2) : Math.trunc(v) || 0; };
member(win.WheelEvent, { get wheelDelta() { return turned(this, 'deltaY') || turned(this, 'deltaX'); }, get wheelDeltaX() { return turned(this, 'deltaX'); }, get wheelDeltaY() { return turned(this, 'deltaY'); } });
const comes = new Set(['mouseover', 'mouseenter', 'pointerover', 'pointerenter', 'dragenter']), goes = new Set(['mouseout', 'mouseleave', 'pointerout', 'pointerleave', 'dragleave']);
member(win.MouseEvent, {
  get fromElement() { const r = this.relatedTarget, t = this.target; return this.type.startsWith('pointer') ? null : comes.has(this.type) || !goes.has(this.type) ? r : t; },
  get toElement() { const r = this.relatedTarget, t = this.target; return this.type.startsWith('pointer') ? null : comes.has(this.type) || !goes.has(this.type) ? t : r; },
});

// ---- documents and windows (HTML 16.3 and 7.2.2)

member(Document, {
  clear() { D(this); }, captureEvents() { D(this); }, releaseEvents() { D(this); },
  get prerendering() { D(this); return false; },
  get xmlEncoding() { return D(this).xmlEncoding ?? null; }, get xmlStandalone() { return D(this).xmlStandalone ?? false; }, set xmlStandalone(v) { D(this).xmlStandalone = !!v; },
  get xmlVersion() { const d = D(this); return d.xmlVersion ?? (d.html ? null : '1.0'); }, set xmlVersion(v) { const d = D(this), t = strOrNull(v); if (d.html) fail('NotSupportedError', 'Only for XML'); if (t !== '1.0') fail('NotSupportedError', `'${t}' is not a version of XML`); d.xmlVersion = t; },
  caretRangeFromPoint(x = 0, y = 0) { const d = D(this), c = d.view ? caretAt(d, +x, +y) : null; return c ? newRange(c[0], c[1], c[0], c[1]) : null; },
});
class External { constructor() { illegal(); } AddSearchProvider() { S(this); } IsSearchProviderInstalled() { S(this); } }
idl(External);
const external = brand(oCreate(External.prototype), {});
oDefine(win, 'external', { get() { return external; }, set(v) { oDefine(win, 'external', { value: v, writable: true, enumerable: true, configurable: true }); }, enumerable: true, configurable: true });
for (const k of ['captureEvents', 'releaseEvents']) oDefine(win, k, { value: { [k]() {} }[k], writable: true, enumerable: true, configurable: true });

// ---- `document.all`: there, but `if (document.all)` says no, so that old scripts do not take this browser for a very old one (HTML 2.7.2.1, ECMA-262 B.3.6)

const ALL_NAMED = new Set(['a', 'button', 'embed', 'form', 'frame', 'frameset', 'iframe', 'img', 'input', 'map', 'meta', 'object', 'select', 'textarea']);
const allOf = (o) => { const s = branded(o) ? S(o) : undefined; if (s?.all === undefined) throw new TypeError('Illegal invocation'); return hElements(s.all.id); };
const goesBy = (id, name) => hAttr(id, 'id') === name || (hAttr(id, 'name') === name && (S(wrap(id)).ns === HTML) && ALL_NAMED.has(S(wrap(id)).local));
const allNamed = (d, name) => {
  if (name === '') return null;
  const l = hElements(d.id).filter((id) => goesBy(id, name));
  return l.length === 0 ? null : l.length === 1 ? wrap(l[0]) : collection(() => hElements(d.id).filter((id) => goesBy(id, name)));
};
const indexSaid = (k) => (/^(?:0|[1-9]\d{0,9})$/.test(k) && +k < 4294967295 ? +k : -1);
const allItem = (d, v) => { const t = str(v), i = indexSaid(t); if (i < 0) return allNamed(d, t); const id = hElements(d.id)[i]; return id === undefined ? null : wrap(id); };
class HTMLAllCollection {
  constructor() { illegal(); }
  get length() { return allOf(this).length; }
  namedItem(name) { allOf(this); if (arguments.length < 1) few(1, arguments.length); return allNamed(S(this).all, str(name)); }
  item(nameOrIndex = undefined) { allOf(this); return nameOrIndex === undefined ? null : allItem(S(this).all, nameOrIndex); }
}
oDefine(HTMLAllCollection.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
idl(HTMLAllCollection);
const allGet = (d, k) => { const i = indexSaid(k); if (i < 0) return allNamed(d, k) ?? undefined; const id = hElements(d.id)[i]; return id === undefined ? undefined : wrap(id); };
const ALL_PROTO = HTMLAllCollection.prototype;
const allHandler = {
  get(t, k, r) { if (typeof k !== 'string' || k in ALL_PROTO) return rGet(ALL_PROTO, k, r); return allGet(S(t).all, k); },
  has(t, k) { return k in ALL_PROTO || (typeof k === 'string' && allGet(S(t).all, k) !== undefined); },
  set() { return false; }, defineProperty() { return false; }, deleteProperty(t, k) { return typeof k !== 'string' || allGet(S(t).all, k) === undefined; }, preventExtensions() { return false; },
  ownKeys(t) { const d = S(t).all, l = hElements(d.id), names = new Set(); for (const id of l) { const a = hAttr(id, 'id'), b = (S(wrap(id)).ns === HTML) && ALL_NAMED.has(S(wrap(id)).local) ? hAttr(id, 'name') : null; if (a) names.add(a); if (b) names.add(b); } const own = l.map((_, i) => `${i}`); for (const n of names) if (indexSaid(n) < 0) own.push(n); return own; },
  getOwnPropertyDescriptor(t, k) { const v = typeof k === 'string' && !(k in ALL_PROTO) ? allGet(S(t).all, k) : undefined; return v === undefined ? undefined : { value: v, writable: false, enumerable: indexSaid(k) >= 0, configurable: true }; },
  apply(t, self, args) { return args.length === 0 || args[0] === undefined ? null : allItem(S(t).all, args[0]); },
};
member(Document, { get all() {
  const d = D(this);
  if (d.allList === undefined) {
    const { all: t } = { all() {} };
    delete t.length; delete t.name;
    oSetProto(t, ALL_PROTO);
    const st = { all: d };
    d.allList = brand(new Proxy(brand(t, st), allHandler), st);
    newRealm.undetectable(d.allList);
  }
  return d.allList;
} });

// ---- elements

member(Element, {
  get part() { return tokenList(E(this), 'part', null); }, set part(v) { changeAttr(E(this), null, null, 'part', str(v)); },
  scrollIntoViewIfNeeded(centerIfNeeded = true) {
    const s = E(this);
    if (!connected(s)) return;
    const b = this.getBoundingClientRect(), v = docState(s).view;
    if (b.top >= 0 && b.left >= 0 && b.bottom <= v.innerHeight && b.right <= v.innerWidth) { let seen = true; for (let p = this.parentElement; p !== null && seen; p = p.parentElement) if (p.scrollHeight > p.clientHeight && p.clientHeight > 0 && p !== this.ownerDocument.documentElement) { const r = p.getBoundingClientRect(); seen = b.top >= r.top && b.bottom <= r.bottom; } if (seen) return; }
    this.scrollIntoView({ block: centerIfNeeded ? 'center' : 'nearest', inline: centerIfNeeded ? 'center' : 'nearest' });
  },
});
reflect(G.HTMLLinkElement, 'imageSrcset=imagesrcset imageSizes=imagesizes');
member(G.HTMLMapElement, { get areas() { const s = E(this); return (s.areas ??= this.getElementsByTagName('area')); } });
if (G.HTMLMarqueeElement) member(G.HTMLMarqueeElement, { start() { E(this); }, stop() { E(this); } });
member(Selection, { get baseNode() { return this.anchorNode; }, get baseOffset() { return this.anchorOffset; }, get extentNode() { return this.focusNode; }, get extentOffset() { return this.focusOffset; } });
{
  const viewportOf = (s, last) => { let found = null; for (let id = hParent(s.id); id !== null && hKind(id) === ELEMENT; id = hParent(id)) { const u = S(wrap(id)); if (u.ns !== SVG || u.local === 'foreignObject') break; if (u.local === 'svg' || (!last && u.local === 'symbol')) { found = u.self; if (!last) break; } } return found; };
  svgLater('SVGGraphicsElement', (G) => member(G, { get nearestViewportElement() { return viewportOf(E(this), false); }, get farthestViewportElement() { return viewportOf(E(this), true); } }));
  for (const name of ['SVGSVGElement', 'SVGViewElement']) svgLater(name, (C) => {
    ['UNKNOWN', 'DISABLE', 'MAGNIFY'].forEach((n, i) => { for (const o of [C, C.prototype]) oDefine(o, `SVG_ZOOMANDPAN_${n}`, { value: i, writable: false, enumerable: true, configurable: false }); });
    member(C, { get zoomAndPan() { const v = hAttr(E(this).id, 'zoomAndPan'); return v === 'disable' ? 1 : 2; }, set zoomAndPan(v) { const n = v & 0xffff; if (n !== 1 && n !== 2) throw new TypeError('not a value of zoomAndPan'); changeAttr(E(this), null, null, 'zoomAndPan', n === 1 ? 'disable' : 'magnify'); } });
  });
}

// ---- games: no gamepad is ever there, but they ask at every frame (Gamepad)

class Gamepad { constructor() { illegal(); } }
for (const k of ['id', 'index', 'connected', 'timestamp', 'mapping', 'axes', 'buttons', 'vibrationActuator']) member(Gamepad, oDefine({}, k, { get() { return S(this)[k]; }, enumerable: true, configurable: true }));
idl(Gamepad);
class GamepadButton { constructor() { illegal(); } get pressed() { return S(this).pressed; } get touched() { return S(this).touched; } get value() { return S(this).value; } }
idl(GamepadButton);
eventClass('GamepadEvent', Event, [['gamepad', 'any', null]]);
handlerAccessors(win, ['gamepadconnected', 'gamepaddisconnected']);
member(win.Navigator, { getGamepads() { S(this); if (!permits(S(document), 'gamepad')) fail('SecurityError', 'Gamepads are not allowed here'); return [null, null, null, null]; } });

// ---- camera and microphone: there are none (Media Capture and Streams); protected films (Encrypted Media Extensions): no key system

if (win.isSecureContext) {
  class MediaDeviceInfo { constructor() { illegal(); } get deviceId() { return S(this).deviceId; } get kind() { return S(this).kind; } get label() { return S(this).label; } get groupId() { return S(this).groupId; } toJSON() { const { deviceId, kind, label, groupId } = this; return { deviceId, kind, label, groupId }; } }
  idl(MediaDeviceInfo);
  const KNOWN = 'aspectRatio autoGainControl channelCount deviceId displaySurface echoCancellation facingMode frameRate groupId height latency noiseSuppression resizeMode sampleRate sampleSize width'.split(' ');
  const asked = (c) => { const d = dict(c), some = (k) => d[k] !== undefined && d[k] !== false; if (!some('audio') && !some('video')) throw new TypeError('At least one of audio and video must be asked for'); };
  class MediaDevices extends EventTarget {
    constructor() { illegal(); }
    async enumerateDevices() { S(this); return []; }
    getSupportedConstraints() { S(this); return Object.fromEntries(KNOWN.map((k) => [k, true])); }
    async getUserMedia(constraints = undefined) { S(this); asked(constraints); fail('NotFoundError', 'There is no such device'); }
    async getDisplayMedia(options = undefined) { S(this); dict(options); fail('NotAllowedError', 'The screen cannot be shared'); }
  }
  handlerAccessors(MediaDevices.prototype, ['devicechange']);
  idl(MediaDevices);
  const devices = brand(oCreate(MediaDevices.prototype), { listeners: null });
  member(win.Navigator, {
    get mediaDevices() { S(this); return devices; },
    async requestMediaKeySystemAccess(keySystem, supportedConfigurations) {
      S(this);
      if (arguments.length < 2) few(2, arguments.length);
      if (str(keySystem) === '' || [...supportedConfigurations].length === 0) throw new TypeError('Which system, and for what?');
      fail('NotSupportedError', `'${keySystem}' is not here`);
    },
  });
}

// ---- custom properties that have a kind of their own (CSS Properties and Values API)

const KINDS = { length: ['len'], number: ['num'], percentage: ['pct'], 'length-percentage': ['len', 'pct'], color: ['color'], image: ['image', 'url'], url: ['url'], integer: ['int'], angle: ['angle'], time: ['time'], resolution: ['any'], 'transform-function': ['fn'], 'transform-list': ['fn'], 'custom-ident': ['ident'], string: ['string'] };
/** `<length> | auto | <color>#` → a list of grammars; null = `*`; undefined = wrong. */
function kindsIn(text) {
  const t = asciiTrim(text);
  if (t === '*') return null;
  if (t === '') return undefined;
  const out = [];
  for (const one of t.split('|')) {
    const m = /^(?:<([a-z-]+)>|(-?-?[a-zA-Z_\u0080-\uffff][\w\u0080-\uffff-]*))([+#]?)$/.exec(one.trim());
    if (m === null || (m[1] !== undefined && !Object.hasOwn(KINDS, m[1])) || (m[1] === 'transform-list' && m[3] !== '') || (m[2] !== undefined && (WIDE.has(lower(m[2])) || lower(m[2]) === 'default'))) return undefined;
    out.push({ kind: m[1], word: m[2], words: new Set(m[1] === undefined ? [] : KINDS[m[1]]), many: m[1] === 'transform-list' ? '+' : m[3] });
  }
  return out;
}
/** The value as it is written back, or null when it is of none of the kinds. */
function ofKind(kinds, v) {
  if (kinds === null) return v;
  const parts = cssParts(v);
  if (parts === null || parts.length === 0) return null;
  for (const k of kinds) {
    const out = [];
    let ok = true, want = true;
    for (const p of parts) {
      if (k.many === '#' && p === ',') { if (want) ok = false; want = true; continue; }
      const x = !want && k.many === '#' || p === '/' || p === ',' ? null : k.word !== undefined ? (p === k.word ? p : null) : k.kind === 'resolution' ? (/^[\d.]+(?:x|dppx|dpi|dpcm)$/i.test(p) ? lower(p) : null) : takePart(k, p);
      if (x === null) { ok = false; break; }
      out.push(k.kind?.startsWith('transform') ? x.replace(/\b(translate|scale|rotate|skew)([xyz])(?=\()/g, (_, f, c) => f + upper(c)) : x); want = false;
    }
    if (ok && !want && (k.many !== '' || out.length === 1)) return out.join(k.many === '#' ? ', ' : ' ');
  }
  return null;
}
CSS_.own ??= new Map();
/** A custom property that a script has described, as an element has it: `said` = what the page engine answers. */
/** A registered property as computed (CSS Properties and Values API 1, 2.4; CSS Values 4): colours in `rgb()`, lengths in
 * `px` (also those of the screen and of the letters), angles in `deg`, times in `s`, resolutions in `dppx`, `calc()` worked out. */
const UNIT_ = { turn: [360, 'deg'], rad: [180 / Math.PI, 'deg'], grad: [0.9, 'deg'], ms: [0.001, 's'], dpi: [1 / 96, 'dppx'], dpcm: [2.54 / 96, 'dppx'], x: [1, 'dppx'], in: [96, 'px'], cm: [96 / 2.54, 'px'], mm: [96 / 25.4, 'px'], q: [96 / 101.6, 'px'], pt: [4 / 3, 'px'], pc: [16, 'px'] };
const NUMERIC_ = new Set(['length', 'length-percentage', 'number', 'integer', 'percentage', 'angle', 'time', 'resolution']);
const NUM_ = '([+-]?(?:\\d+\\.?\\d*|\\.\\d+)(?:e[+-]?\\d+)?)';
const OTHER_UNITS_ = new RegExp(`${NUM_}(turn|rad|grad|ms|dpi|dpcm|x|in|cm|mm|q|pt|pc)\\b`, 'gi'), LETTER_UNITS_ = new RegExp(`${NUM_}(r?em|r?ex|r?ch|r?lh|r?cap|r?ic|[sld]?v(?:w|h|i|b|min|max))\\b`, 'gi');
const fig_ = (n) => `${+n.toFixed(6)}`;
function ownNumber(kind, p, el, screen) {
  let t = p.replace(OTHER_UNITS_, (_, n, u) => `${fig_(n * UNIT_[lower(u)][0])}${UNIT_[lower(u)][1]}`);
  if (kind === 'length' || kind === 'length-percentage') {
    const size = (id) => parseFloat(hStyle(id, 'font-size')) || 16, top = el.self.ownerDocument.documentElement, root = S(top).id, [w, h] = screen && S(el.self.ownerDocument) !== S(document) && el.self.ownerDocument.defaultView ? [el.self.ownerDocument.defaultView.innerWidth, el.self.ownerDocument.defaultView.innerHeight] : hViewport();
    t = t.replace(LETTER_UNITS_, (all, n, u) => {
      const k = lower(u).replace(/^[sld](?=v)/, '');
      if (k[0] === 'v' && !screen) return all;
      const r = k[0] === 'r' ? root : el.id, b = k.replace(/^r(?=em|ex|ch|lh|cap|ic)/, '');
      const f = b === 'vw' || b === 'vi' ? w / 100 : b === 'vh' || b === 'vb' ? h / 100 : b === 'vmin' ? Math.min(w, h) / 100 : b === 'vmax' ? Math.max(w, h) / 100
        : b === 'lh' ? (parseFloat(hStyle(r, 'line-height')) || size(r) * 1.2) : size(r) * (b === 'em' || b === 'cap' || b === 'ic' ? 1 : 0.5);
      return `${fig_(n * f)}px`;
    });
  }
  if (HAS_MATH.test(t)) { const m = mathText(t, true); if (m !== null) t = m; }
  if (kind === 'integer' && /^[+-]?[\d.]+(?:e[+-]?\d+)?$/i.test(t)) t = String(Math.floor(+t + 0.5));
  return t;
}
const OTHER_KINDS_ = new Set(['color', 'url', 'image', 'transform-function', 'transform-list']);
/** `screen` = the lengths of the screen (`vw` …) too: an initial value is worked out whole (CSS Properties and Values API 1, 3.3). */
function ownComputed(kinds, v, el, screen = false) {
  if (/["']/.test(v) && !kinds.some((t) => t.kind === 'url' || t.kind === 'image') || !kinds.some((t) => OTHER_KINDS_.has(t.kind) || NUMERIC_.has(t.kind))) return v;
  const one = (p) => {
    const kind = kinds.find((t) => ofKind([{ ...t, many: '' }], p) !== null)?.kind;
    if (kind === 'color' && /^(?:#|[a-z-]+$|(?:rgba?|hsla?|hwb)\()/i.test(p) && !/^(?:currentcolor|inherit)$/i.test(p)) { const c = hCColor(p, 0, 0, 0, 1); if (c) { const n = c.slice(0, 3).map((x) => Math.min(255, Math.round(Math.max(0, Math.min(1, x)) * 255 + 1e-3))).join(', '); return c[3] >= 1 ? `rgb(${n})` : `rgba(${n}, ${+Math.max(0, c[3]).toFixed(3)})`; } }
    if (kind === 'transform-function' || kind === 'transform-list') return mathInside(p, true) ?? p;
    // (An address against the document.)
    if (kind === 'url' || kind === 'image') return p.replace(/^url\(\s*(?:"([^"\n]*)"|'([^'\n]*)'|([^"'()\s]+))\s*\)$/i, (all, x, y, z) => { const u = x ?? y ?? z; if (u === '' || u[0] === '#') return all; const full = /^[a-z][a-z\d+.-]*:/i.test(u) ? u : docResolve(u, docState(el)); return full ? `url("${full}")` : all; });
    return NUMERIC_.has(kind) ? ownNumber(kind, p, el, screen) : p;
  };
  const comma = v.includes(','), out = [];
  let d = 0, from = 0;
  for (let i = 0; i <= v.length; i++) { const c = v[i]; if (c === '(') d++; else if (c === ')') d--; else if ((i === v.length || c === (comma ? ',' : ' ')) && d === 0) { const x = asciiTrim(v.slice(from, i)); if (x !== '') out.push(one(x)); from = i + 1; } }
  return out.join(comma ? ', ' : ' ');
}
const REGISTERED_ = new Map();
/** By a script, else by the last `@property` of the sheets (which the page engine reads): "syntax\0inherits\0initial". */
describedOf = (k, el = undefined) => {
  const own = S(document).described?.get(k);
  if (own !== undefined || !k.startsWith('--')) return own;
  const t = hRegistration(el?.id ?? S(document).id, k);
  if (typeof t !== 'string') return undefined;
  let r = REGISTERED_.get(t);
  if (r === undefined) {
    const [syntax, inherits, start] = t.split('\0'), kinds = kindsIn(syntax) ?? null;
    r = { kinds, start: start === undefined || kinds === null ? start : ofKind(kinds, start) ?? start, inherits: inherits === '1' };
    REGISTERED_.set(t, r);
  }
  return r;
};
computedOwn = (el, k, said) => {
  const r = describedOf(k, el);
  if (r === undefined) return said;
  // ("": the page engine says that it is the guaranteed-invalid value.)
  if (said === '') return '';
  let v = said === null || said === undefined || asciiTrim(said) === '' ? null : asciiTrim(said);
  if (v !== null && r.kinds !== null) v = ofKind(r.kinds, v);
  if (v === null) return r.kinds === null ? r.start ?? '' : r.start === undefined ? '' : ownComputed(r.kinds, r.start, el, true);
  if (r.kinds === null) return v;
  // (The initial value as the page engine gives it, or a value inherited from the parent: worked out where it is.)
  if (v === r.start) return ownComputed(r.kinds, v, el, true);
  const up = r.inherits && /\d(?:r?em|r?ex|r?ch|r?lh|r?cap|r?ic)\b/i.test(v) ? hParent(el.id) : null;
  if (up !== null && hKind(up) === ELEMENT && asciiTrim(hStyle(up, k) ?? '') === asciiTrim(said ?? '')) return computedOwn(S(wrap(up)), k, said);
  return ownComputed(r.kinds, v, el);
};
oDefine(CSS, 'registerProperty', { value: function registerProperty(definition) {
  if (arguments.length < 1) few(1, arguments.length);
  const d = dict(definition);
  if (d.name === undefined) throw new TypeError('A name is required');
  const name = str(d.name), syntax = d.syntax === undefined ? '*' : str(d.syntax), own = (S(document).described ??= new Map());
  if (!/^--./.test(name)) fail('SyntaxError', `'${name}' is not the name of a custom property`);
  if (own.has(name)) fail('InvalidModificationError', `'${name}' is described already`);
  const kinds = kindsIn(syntax);
  if (kinds === undefined) fail('SyntaxError', `'${syntax}' is not a syntax`);
  let start = d.initialValue === undefined ? undefined : asciiTrim(str(d.initialValue));
  if (start !== undefined && kinds !== null) { const v = /\bvar\(|\d(?:r?em|r?ex|r?ch|r?lh|cq\w+)\b/i.test(start) ? null : ofKind(kinds, start); if (v === null) fail('SyntaxError', `'${start}' is not of this kind`); start = v; }
  const inherits = d.inherits === undefined ? true : !!d.inherits;
  own.set(name, { kinds, start, inherits });
  // (The page engine puts the initial value in other values as it is computed.)
  const top = document.documentElement, worked = start !== undefined && kinds !== null && top !== null ? ownComputed(kinds, start, S(top), true) : start;
  hRegisterProperty(S(document).id, name, syntax, inherits, worked ?? null);
}, writable: true, enumerable: true, configurable: true });

// ---- how many arguments a function says it needs (Web IDL 3.7.7): those that can be left out do not count

for (const line of `Node getRootNode 0;Document createElement 1 createElementNS 2;MutationObserver observe 1;HTMLSlotElement assignedElements 0 assignedNodes 0;HTMLSelectElement remove 0;FormData append 2 set 2
ElementInternals setValidity 1;DOMPointReadOnly matrixTransform 0;CustomElementRegistry define 2;CanvasRenderingContext2D drawImage 3;OffscreenCanvasRenderingContext2D drawImage 3;AbortController abort 0;Navigator vibrate 1
PluginArray item 1 namedItem 1;MimeTypeArray item 1 namedItem 1`.split(/[;\n]/)) {
  const [C, ...l] = line.split(' '), o = oGetDesc(win, C)?.value?.prototype; // (those made only when they are asked for stay so)
  for (let i = 0; i < l.length; i += 2) { const f = o && oGetDesc(o, l[i])?.value; if (typeof f === 'function') oDefine(f, 'length', { value: +l[i + 1], configurable: true }); }
}
for (const [k, n] of [['moveBy', 2], ['moveTo', 2], ['resizeBy', 2], ['resizeTo', 2], ['postMessage', 1]]) if (typeof win[k] === 'function' && oGetDesc(win, k)?.value) oDefine(win[k], 'length', { value: n, configurable: true });
member(G.HTMLFormElement, { get relList() { return tokenList(E(this), 'rel', ['noreferrer', 'noopener', 'opener']); } });

// ---- the parts of a table, given whole (HTML 4.9.1)

const partSetter = (p, C, tag, put) => {
  const { get } = oGetDesc(G.HTMLTableElement.prototype, p);
  oDefine(G.HTMLTableElement.prototype, p, { get, set(v) {
    const s = E(this), w = v === undefined ? null : v;
    if (w !== null && !(branded(w) && C.prototype.isPrototypeOf(w))) throw new TypeError(`not a ${C.name}`);
    if (w !== null && S(w).local !== tag) fail('HierarchyRequestError', `It is not a ${tag}`);
    const old = get.call(this);
    if (old !== null) this.removeChild(old);
    if (w !== null) this.insertBefore(w, put(s));
  }, enumerable: true, configurable: true });
};
partSetter('caption', G.HTMLTableCaptionElement, 'caption', (s) => wrap(hChildren(s.id)[0] ?? null));
partSetter('tHead', G.HTMLTableSectionElement, 'thead', (s) => wrap(hKids(s.id).find((id) => { const k = S(wrap(id)); return k.ns !== HTML || (k.local !== 'caption' && k.local !== 'colgroup'); }) ?? null));
partSetter('tFoot', G.HTMLTableSectionElement, 'tfoot', () => null);
