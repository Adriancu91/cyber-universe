// Fonts as scripts see them (CSS Font Loading): FontFace, `document.fonts`. The page engine keeps and draws the fonts; the
// files that scripts ask for are brought here and given to it.

// ---- the shorthand `font`, also for `<canvas>`

const FONT_WORDS = { style: ['italic', 'oblique'], caps: ['small-caps'], weight: ['bold', 'bolder', 'lighter'], stretch: ['ultra-condensed', 'extra-condensed', 'condensed', 'semi-condensed', 'semi-expanded', 'expanded', 'extra-expanded', 'ultra-expanded'] };
const FONT_SIZES = { 'xx-small': 9, 'x-small': 10, small: 13, medium: 16, large: 18, 'x-large': 24, 'xx-large': 32, 'xxx-large': 48 };
const SYSTEM_FONTS = ['caption', 'icon', 'menu', 'message-box', 'small-caption', 'status-bar'];
/** The CSS shorthand `font`: its parts and the text that scripts read back; null = it is not one. */
function parseFont(text, own) {
  const t = asciiTrim(text);
  if (SYSTEM_FONTS.includes(lower(t))) return { size: 13, family: 'sans-serif', style: '', caps: '', weight: '', stretch: '', text: '13px sans-serif' };
  const f = { style: '', caps: '', weight: '', stretch: '' };
  let rest = t, size = null;
  for (;;) {
    const m = /^(\S+)(?:\s+|$)/.exec(rest);
    if (!m) return null;
    const w = lower(m[1]);
    if (w === 'normal') { rest = rest.slice(m[0].length); continue; }
    let kind = null;
    for (const k in FONT_WORDS) if (FONT_WORDS[k].includes(w)) kind = k;
    if (kind === null && /^[1-9]\d{0,2}$|^1000$/.test(w)) kind = 'weight';
    if (kind === null) break;
    if (f[kind] !== '') return null;
    f[kind] = kind === 'weight' && w === '400' ? 'normal' : kind === 'weight' && w === '700' ? 'bold' : w;
    rest = rest.slice(m[0].length);
  }
  const m = /^([^\s/]+)(?:\s*\/\s*([^\s]+))?\s+([^]+)$/.exec(rest);
  if (!m) return null;
  const word = lower(m[1]), n = /^\+?(\d*\.?\d+(?:e[+-]?\d+)?)(px|pt|pc|in|cm|mm|q|em|rem|ex|ch|vw|vh|%)$/.exec(word);
  if (Object.hasOwn(FONT_SIZES, word)) size = FONT_SIZES[word]; else if (word === 'larger') size = own * 1.2; else if (word === 'smaller') size = own / 1.2;
  else if (n) { const [vw, vh] = hViewport(); size = n[1] * { px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 9.6 / 2.54, q: 2.4 / 2.54, em: own, rem: 16, ex: own / 2, ch: own / 2, vw: vw / 100, vh: vh / 100, '%': own / 100 }[n[2]]; }
  if (size === null) return null;
  const family = [];
  for (const x of m[3].match(/(?:"[^"]*"|'[^']*'|[^,"'])+/g) ?? []) {
    const y = asciiTrim(x), q = /^(["'])([^]*)\1$/.exec(y);
    if (q) { family.push(/^[a-z_][\w-]*$/i.test(q[2]) ? q[2] : `"${q[2].replace(/"/g, '\\"')}"`); continue; }
    if (!/^-?[a-z_\u0080-￿][\w\u0080-￿-]*(?:\s+-?[a-z_\u0080-￿][\w\u0080-￿-]*)*$/i.test(y) || /^(?:inherit|initial|unset|revert|default)$/i.test(y)) return null;
    family.push(/^(?:serif|sans-serif|monospace|cursive|fantasy|system-ui|math|ui-[a-z-]+)$/i.test(y) ? lower(y) : y.replace(/\s+/g, ' '));
  }
  if (family.length === 0 || /,\s*$/.test(m[3]) || /,\s*,/.test(m[3])) return null;
  Object.assign(f, { size, family: family.join(', ') });
  f.text = [f.style, f.caps, f.weight === 'normal' ? '' : f.weight, f.stretch, `${+size.toFixed(4)}px`, f.family].filter(Boolean).join(' ');
  return f;
}

// ---- FontFace

/** Attribute of FontFace → descriptor of `@font-face`, what it is when not said. */
const FACE_PARTS = { style: ['font-style', 'normal'], weight: ['font-weight', 'normal'], stretch: ['font-stretch', 'normal'], width: ['font-stretch', 'normal'], variant: ['font-variant', 'normal'], unicodeRange: ['unicode-range', 'U+0-10FFFF'], featureSettings: ['font-feature-settings', 'normal'], variationSettings: ['font-variation-settings', 'normal'],
  display: ['font-display', 'auto'], ascentOverride: ['ascent-override', 'normal'], descentOverride: ['descent-override', 'normal'], lineGapOverride: ['line-gap-override', 'normal'], sizeAdjust: ['size-adjust', '100%'] };
const STRETCHES = { 'ultra-condensed': 50, 'extra-condensed': 62.5, condensed: 75, 'semi-condensed': 87.5, normal: 100, 'semi-expanded': 112.5, expanded: 125, 'extra-expanded': 150, 'ultra-expanded': 200 };
const FACE_CHECKS = {
  get width() { return this.stretch; }, style: /^(?:normal|italic|oblique(?:\s+[-+]?[\d.]+(?:deg|grad|rad|turn)){0,2})$/i, weight: /^(?:normal|bold|[\d.]+)(?:\s+(?:normal|bold|[\d.]+))?$/i, stretch: /^(?:(?:ultra|extra|semi)-(?:condensed|expanded)|condensed|expanded|normal|[\d.]+%)(?:\s+(?:(?:ultra|extra|semi)-(?:condensed|expanded)|condensed|expanded|normal|[\d.]+%))?$/i,
  variant: /^[a-z][a-z\s()-]*$/i, unicodeRange: /^\s*u\+[0-9a-f?]{1,6}(?:-[0-9a-f]{1,6})?(?:\s*,\s*u\+[0-9a-f?]{1,6}(?:-[0-9a-f]{1,6})?)*\s*$/i, featureSettings: /^(?:normal|["'][\x20-\x7e]{4}["'](?:\s+(?:\d+|on|off))?(?:\s*,\s*["'][\x20-\x7e]{4}["'](?:\s+(?:\d+|on|off))?)*)$/i, variationSettings: /^(?:normal|["'][\x20-\x7e]{4}["']\s+[-+]?[\d.]+(?:\s*,\s*["'][\x20-\x7e]{4}["']\s+[-+]?[\d.]+)*)$/i,
  display: /^(?:auto|block|swap|fallback|optional)$/i, ascentOverride: /^(?:normal|\+?[\d.]+%)$/i, descentOverride: /^(?:normal|\+?[\d.]+%)$/i, lineGapOverride: /^(?:normal|\+?[\d.]+%)$/i, sizeAdjust: /^\+?[\d.]+%$/,
};
const facePart = (k, v) => { const t = asciiTrim(v); if (k === 'style' || k === 'weight' || k === 'stretch' || k === 'width') { const x = faceValue(FACE_PARTS[k][0], t); if (x === null) fail('SyntaxError', `'${v}' is not a ${FACE_PARTS[k][0]}`); return x; } if (!FACE_CHECKS[k].test(t)) fail('SyntaxError', `'${v}' is not a ${FACE_PARTS[k][0]}`); return k === 'display' || k === 'style' || k === 'weight' || k === 'stretch' || k === 'variant' ? lower(t) : k === 'variationSettings' || k === 'featureSettings' ? t.replace(/'/g, '"') : t; };
/** The list in `src`: [{ url } or { local }], or null. */
function faceSources(text) {
  const out = [];
  for (const x of cutAtCommas(text)) {
    let m = /^url\(\s*(?:"([^"]*)"|'([^']*)'|([^"'()\s]*))\s*\)(?:\s+format\(\s*["']?([\w-]+)["']?(?:\s*,\s*["']?[\w-]+["']?)*\s*\))?(?:\s+tech\([^)]*\))?$/i.exec(x);
    if (m) { if (m[4] === undefined || /^(?:truetype|opentype|woff|woff2|collection)(?:-variations)?$/i.test(m[4])) out.push({ url: m[1] ?? m[2] ?? m[3] }); continue; }
    m = /^local\(\s*(?:"([^"]*)"|'([^']*)'|([^"'()]+?))\s*\)$/i.exec(x);
    if (!m) return null;
    out.push({ local: m[1] ?? m[2] ?? m[3] });
  }
  return out.length > 0 ? out : null;
}
function cutAtCommas(t) {
  const out = [];
  let from = 0, deep = 0, quote = '';
  for (let i = 0; i <= t.length; i++) {
    const c = t[i];
    if (quote) { if (c === quote) quote = ''; else if (c !== undefined) continue; }
    else if (c === '"' || c === "'") quote = c; else if (c === '(') deep++; else if (c === ')') deep--;
    else if ((c === ',' && deep === 0) || c === undefined) { out.push(asciiTrim(t.slice(from, i))); from = i + 1; }
  }
  return out;
}
const familyName = (t) => { const x = asciiTrim(t), m = /^(["'])([^]*)\1$/.exec(x); return lower(m ? m[2] : x); };
const promiseThen = Promise.prototype.then;
let facesMade = 0;
class FontFace {
  constructor(family, source, descriptors = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = { face: true, number: ++facesMade, family: str(family), parts: {}, status: 'unloaded', sets: new Set(), sources: null, rule: null, base: baseUrl(S(document)), doc: S(document) };
    const bytes = typeof source === 'object' && source !== null && (ArrayBuffer.isView(source) || Object.prototype.toString.call(source) === '[object ArrayBuffer]') ? (ArrayBuffer.isView(source) ? new Uint8Array(source.buffer, source.byteOffset, source.byteLength) : new Uint8Array(source)).slice() : null;
    const text = bytes === null ? str(source) : '', d = dict(descriptors);
    brand(this, s);
    s.self = this;
    newLoaded(s);
    try {
      for (const k in FACE_PARTS) if (d[k] !== undefined) { s.parts[k] = facePart(k, str(d[k])); if (k === 'width') s.parts.stretch = s.parts.width; if (k === 'stretch' && d.width === undefined) s.parts.width = s.parts.stretch; }
      if (bytes === null && (s.sources = faceSources(text)) === null) fail('SyntaxError', 'There is no font in the source');
      if (asciiTrim(s.family) === '') fail('SyntaxError', 'A font needs a name');
    } catch (x) { if (!branded(x) || !S(x).exception) throw x; s.parts = {}; faceDone(s, x); return this; }
    if (bytes !== null) { faceBegins(s); addTimer(() => faceDone(s, keepFont(s, bytes) ? null : new DOMException('The data is not a font', 'SyntaxError')), 0, false, []); }
  }
  get family() { const s = F(this); return s.rule ? declared(s, 'font-family') : s.family; }
  set family(v) { const s = F(this), t = str(v); if (asciiTrim(t) === '') fail('SyntaxError', 'A font needs a name'); s.family = t; if (s.rule) s.rule.self.style.setProperty('font-family', t); }
  get status() { return F(this).status; }
  get loaded() { return F(this).loaded.promise; }
  load() { const s = F(this); if (s.status === 'unloaded') bringFace(s); return s.loaded.promise; }
}
for (const k in FACE_PARTS) {
  oDefine(FontFace.prototype, k, { ...oGetDesc({
    get [k]() { const s = F(this); return (s.rule ? declared(s, FACE_PARTS[k][0]) : s.parts[k]) || FACE_PARTS[k][1]; },
    set [k](v) { const s = F(this), t = facePart(k, str(v)); if (k === 'width' || k === 'stretch') s.parts.width = s.parts.stretch = t; if (s.rule) s.rule.self.style.setProperty(FACE_PARTS[k][0], t); else s.parts[k] = t; },
  }, k), enumerable: true, configurable: true });
}
idl(FontFace);
const F = (o) => { const s = S(o); if (!s.face) throw new TypeError('Illegal invocation'); return s; };
const declared = (s, name) => s.rule.self.style.getPropertyValue(name).trim();
/** (A page that does not look at the promise is not told of the failure.) */
function newLoaded(s) { s.loaded = Promise.withResolvers(); rApply(promiseThen, s.loaded.promise, [undefined, () => {}]); }
const keepFont = (s, bytes) => hAddFont(s.number, familyName(s.self.family), Object.keys(FACE_PARTS).filter((k) => k !== 'width').map((k) => `${FACE_PARTS[k][0]}: ${s.self[k]}`).join('; '), bytes.slice().buffer);
function faceBegins(s) { s.status = 'loading'; for (const set of s.sets) setBegins(set, s); }
function faceDone(s, error) {
  s.status = error === null ? 'loaded' : 'error';
  if (error === null) s.loaded.resolve(s.self); else s.loaded.reject(error);
  for (const set of s.sets) setDone(set, s);
}
/** Brings the first of its files that can be used. */
function bringFace(s) {
  faceBegins(s);
  const list = (s.rule ? faceSources(declared(s, 'src')) : s.sources) ?? [], d = s.doc;
  let i = 0;
  const next = () => {
    if (i >= list.length) { addTimer(() => faceDone(s, new DOMException('A network error occurred.', 'NetworkError')), 0, false, []); return; }
    const x = list[i++];
    if (x.local !== undefined) { if (hLocalFont(s.number, x.local, familyName(s.self.family))) addTimer(() => faceDone(s, null), 0, false, []); else next(); return; }
    const url = hResolve(x.url, s.base);
    if (url === null || !d.view || S(d.view).dead) { next(); return; }
    bringFile({ url, mode: 'cors', dest: 'font', credentials: 'same-origin', doc: d, origin: originText(d), by: 'css' }, (a) => {
      if (a.error === undefined && a.status >= 200 && a.status <= 299 && keepFont(s, a.bytes ?? new Uint8Array(0))) faceDone(s, null); else next();
    });
  };
  next();
}

// ---- document.fonts

class FontFaceSetLoadEvent extends Event {
  constructor(type, init = undefined) { super(type, init); S(this).faces = Object.freeze(Array.from(dict(init).fontfaces ?? [], (f) => (F(f), f))); }
  get fontfaces() { return S(this).faces; }
}
idl(FontFaceSetLoadEvent);
class FontFaceSet extends EventTarget {
  constructor() { illegal(); }
  get status() { return S(this).loading.size > 0 ? 'loading' : 'loaded'; }
  get ready() { return S(this).ready.promise; }
  get size() { return facesOf(S(this)).length; }
  add(face) { const s = S(this), f = faceArg(face, arguments.length); if (f.rule) fail('InvalidModificationError', 'The font belongs to a style sheet'); if (!s.added.has(f)) { s.added.add(f); f.sets.add(s); if (f.status === 'loading') setBegins(s, f); } return this; }
  delete(face) { const s = S(this), f = faceArg(face, arguments.length); if (f.rule || !s.added.delete(f)) return false; f.sets.delete(s); setDone(s, f, true); if (f.sets.size === 0) hDropFont(f.number); return true; }
  clear() { for (const f of [...S(this).added]) this.delete(f.self); }
  has(face) { return facesOf(S(this)).includes(faceArg(face, arguments.length)); }
  forEach(f, self = undefined) { for (const x of facesOf(S(this))) rApply(f, self, [x.self, x.self, this]); }
  keys() { return facesOf(S(this)).map((f) => f.self).values(); }
  values() { return this.keys(); }
  entries() { return facesOf(S(this)).map((f) => [f.self, f.self]).values(); }
  check(font, text = ' ') {
    if (arguments.length < 1) few(1, arguments.length);
    return facesFor(S(this), str(font), str(text)).every((f) => f.status === 'loaded');
  }
  async load(font, text = ' ') {
    if (arguments.length < 1) few(1, arguments.length);
    const l = facesFor(S(this), str(font), str(text));
    for (const f of l) if (f.status === 'unloaded') bringFace(f);
    return Promise.all(l.map((f) => f.loaded.promise));
  }
}
oDefine(FontFaceSet.prototype, Symbol.iterator, { value: FontFaceSet.prototype.values, writable: true, configurable: true });
const faceArg = (v, n) => { if (n < 1) few(1, n); if (!branded(v) || !S(v).face) throw new TypeError('not a FontFace'); return S(v); };
handlerAccessors(FontFaceSet.prototype, ['loading', 'loadingdone', 'loadingerror']);
idl(FontFaceSet);
/** The fonts of the sheets, in the order of the page, then those that scripts have added. */
function facesOf(set) {
  const out = [], d = set.doc;
  const look = (rules, sheet) => {
    for (const r of rules) {
      if (r.type === 5 && r.decl) {
        if (!r.face) {
          const s = { face: true, number: ++facesMade, family: '', parts: {}, status: 'unloaded', sets: new Set([set]), sources: null, rule: r, base: sheet.href ?? baseUrl(d), doc: d };
          newLoaded(s);
          s.self = brand(oCreate(FontFace.prototype), s);
          r.face = s;
        }
        if (declared(r.face, 'font-family') !== '' && declared(r.face, 'src') !== '') out.push(r.face);
      } else if (r.rules.length > 0 && !(r.type === 4 && !S(d.view ?? win).api.media(r.head.replace(/^@media\s*/i, '')))) look(r.rules, sheet);
    }
  };
  if (d.view) for (const o of [...sheetsOf({ root: d }), ...(d.adopted ?? [])]) { const x = S(o); if (!x.disabled && !x.foreign) look(rulesIn(x), x); }
  return out.concat([...set.added]);
}
const inRange = (range, text) => {
  if (range === FACE_PARTS.unicodeRange[1]) return true;
  const l = range.split(',').map((r) => { const m = /u\+([0-9a-f?]+)(?:-([0-9a-f]+))?/i.exec(r); return m ? [parseInt(m[1].replace(/\?/g, '0'), 16), parseInt(m[2] ?? m[1].replace(/\?/g, 'f'), 16)] : [1, 0]; });
  for (const c of text) { const n = c.codePointAt(0); if (l.some(([a, b]) => n >= a && n <= b)) return true; }
  return false;
};
const weightNumber = (t) => ({ normal: 400, bold: 700, bolder: 700, lighter: 300, '': 400 }[t] ?? +t);
/** The faces that a text in this font needs: for each family the nearest ones. */
function facesFor(set, font, text) {
  const p = /(?:^|\s)(?:inherit|initial|unset|revert|revert-layer|revert-rule|default)\s*$|var\(/i.test(font) ? null : parseFont(font, 16), out = [];
  if (p === null) fail('SyntaxError', `'${font}' is not a font`);
  const all = facesOf(set), weight = weightNumber(p.weight), slanted = p.style !== '';
  for (const name of cutAtCommas(p.family)) {
    let l = all.filter((f) => familyName(f.self.family) === familyName(name));
    if (l.length === 0) continue;
    const far = (f) => {
      const w = f.self.weight.split(/\s+/).map(weightNumber), from = w[0], to = w[1] ?? w[0], own = Math.max(from, Math.min(to, weight)), gap = own - weight;
      // Lighter ones are looked at first under 400, bolder ones over 500.
      const side = weight >= 400 && weight <= 500 ? (gap > 0 && own <= 500 ? 0 : gap < 0 ? 1000 : 2000) : weight < 400 ? (gap > 0 ? 1000 : 0) : gap < 0 ? 1000 : 0;
      return (gap === 0 ? 0 : Math.abs(gap) + side) + ((f.self.style !== 'normal') === slanted ? 0 : 10000) + Math.abs((STRETCHES[p.stretch || 'normal'] ?? 100) - (STRETCHES[f.self.stretch] ?? parseFloat(f.self.stretch) ?? 100)) * 1e5;
    };
    const best = Math.min(...l.map(far));
    l = l.filter((f) => far(f) === best && inRange(f.self.unicodeRange, text));
    out.push(...l);
  }
  return out;
}
function setBegins(set, f) {
  if (set.loading.size === 0) {
    if (set.settled) { set.settled = false; set.ready = Promise.withResolvers(); }
    addTimer(() => tellSet(set, 'loading', []), 0, false, []);
  }
  set.loading.add(f);
}
function setDone(set, f, dropped = false) {
  if (!set.loading.delete(f)) return;
  if (!dropped) (f.status === 'loaded' ? set.good : set.bad).push(f.self);
  if (set.loading.size > 0) return;
  addTimer(() => {
    if (set.loading.size > 0) return;
    const good = set.good.splice(0), bad = set.bad.splice(0);
    set.settled = true;
    set.ready.resolve(set.self);
    tellSet(set, 'loadingdone', good);
    if (bad.length > 0) tellSet(set, 'loadingerror', bad);
  }, 0, false, []);
}
const tellSet = (set, type, faces) => { const e = makeEvent(FontFaceSetLoadEvent, type); S(e).faces = Object.freeze(faces); dispatch(set, set.self, e); };
/** For a page engine that does not bring the fonts of the sheets: all of them are brought here. */
const OWN_FONTS = hLoadsFonts();
function bringFonts(d) { if (!OWN_FONTS && d.view && !S(d.view).dead) for (const f of facesOf(S(fontsOf(d)))) if (f.rule && f.status === 'unloaded') bringFace(f); }
function fontsOf(d) {
  if (d.fonts) return d.fonts;
  const s = { listeners: null, doc: d, added: new Set(), loading: new Set(), good: [], bad: [], settled: false, ready: Promise.withResolvers() };
  d.fonts = s.self = brand(oCreate(FontFaceSet.prototype), s);
  // (While the page is read, its fonts may still come.)
  const settle = () => { if (d.readyState === 'loading' && d.view) { addTimer(settle, 10, false, []); return; } if (s.loading.size === 0 && !s.settled) { s.settled = true; s.ready.resolve(s.self); } };
  if (d.readyState === 'loading') addTimer(settle, 10, false, []); else settle();
  return d.fonts;
}
member(Document, { get fonts() { const d = D(this), f = fontsOf(d); bringFonts(d); return f; } });
