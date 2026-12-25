// CSS Typed OM (and the colours of its second part): styles as numbers and objects, not texts. The numbers themselves
// (their types, sums, what `calc()` says) are the plain trees of 29-css.js; here they get their faces.

// Few pages use it: all this is made when a script first asks for a part of it.
let typedParts = null;
const typedKit = () => (typedParts ??= makeTypedKit());
lazy('CSSStyleValue CSSKeywordValue CSSUnparsedValue CSSVariableReferenceValue CSSNumericValue CSSUnitValue CSSMathValue CSSMathSum CSSMathProduct CSSMathNegate CSSMathInvert CSSMathMin CSSMathMax CSSMathClamp CSSNumericArray CSSTransformValue CSSTransformComponent ' +
  'CSSTranslate CSSRotate CSSScale CSSSkew CSSSkewX CSSSkewY CSSPerspective CSSMatrixComponent CSSImageValue CSSColorValue CSSRGB CSSHSL CSSHWB CSSLab CSSLCH CSSOKLab CSSOKLCH CSSColor StylePropertyMapReadOnly StylePropertyMap', typedKit);
mixin([G.HTMLElement, G.SVGElement, G.MathMLElement].filter(Boolean), {
  get attributeStyleMap() { const s = E(this); S(this.style); return (s.typedStyle ??= typedKit().mapOf({ decl: s.style })); },
});
mixin([Element], { computedStyleMap() { const s = E(this); return (s.typedComputed ??= typedKit().mapOf({ el: s })); } });
mixin([win.CSSStyleRule], { get styleMap() { const s = S(this); return (s.typedStyle ??= typedKit().mapOf({ decl: s.decl })); } });
for (const u of ['number', 'percent', 'deg', 'grad', 'rad', 'turn', 's', 'ms', 'Hz', 'kHz', 'dpi', 'dpcm', 'dppx', 'fr', ...[...LENGTHS].map((x) => (x === 'q' ? 'Q' : x))]) {
  oDefine(CSS, u, { value: { [u](value) { if (arguments.length < 1) few(1, arguments.length); return typedKit().numObj(unitNode(cssDouble(value), lower(u))); } }[u], writable: true, enumerable: true, configurable: true });
}
function cssDouble(v) { const n = +v; if (n - n !== 0) throw new TypeError('The number is not finite'); return n; }

function makeTypedKit() {
const bad = (t) => { throw new TypeError(t); };
const index = (k) => (typeof k === 'string' && /^(?:0|[1-9]\d{0,8})$/.test(k) ? +k : -1);
/** Objects that are also lists: their state has `items`, and `put` when scripts may write. */
const listed = {
  get(t, k, r) { const i = index(k); return i < 0 ? rGet(t, k, r) : S(t).items[i]; },
  set(t, k, v, r) { const i = index(k); if (i < 0) return rSet(t, k, v, r); const s = S(t); if (!s.put) return false; s.put(i, v); return true; },
  has(t, k) { const i = index(k); return i < 0 ? rHas(t, k) : i < S(t).items.length; },
  ownKeys(t) { return [...S(t).items.map((_, i) => `${i}`), ...rOwnKeys(t)]; },
  getOwnPropertyDescriptor(t, k) { const i = index(k), s = S(t); return i < 0 ? oGetDesc(t, k) : i < s.items.length ? { value: s.items[i], writable: !!s.put, enumerable: true, configurable: true } : undefined; },
  defineProperty(t, k, d) { const i = index(k); if (i < 0) return Reflect.defineProperty(t, k, d); const s = S(t); if (!s.put || !('value' in d)) return false; s.put(i, d.value); return true; },
};
function listing(C) {
  const P = Array.prototype;
  for (const [k, f] of [['entries', P.entries], ['keys', P.keys], ['values', P.values], ['forEach', P.forEach]]) oDefine(C.prototype, k, { value: f, writable: true, enumerable: true, configurable: true });
  oDefine(C.prototype, Symbol.iterator, { value: P.values, writable: true, configurable: true });
}

// ---- values

/** The text of a value (its state). */
function textOf(s) {
  if (s.num !== undefined) return numText(s);
  if (s.keyword !== undefined) return win.CSS.escape(s.keyword);
  if (s.segments) return segmentsText(s.items);
  if (s.components) return s.items.map((c) => c.toString()).join(' ');
  if (s.ink) return s.ink(s);
  return s.text;
}
class CSSStyleValue {
  constructor() { if (new.target === CSSStyleValue) illegal(); }
  toString() { return textOf(S(this)); }
  static parse(property, cssText) { if (arguments.length < 2) few(2, arguments.length); return readValues(usv(property), usv(cssText))[0]; }
  static parseAll(property, cssText) { if (arguments.length < 2) few(2, arguments.length); return readValues(usv(property), usv(cssText)); }
}
idl(CSSStyleValue);
class CSSImageValue extends CSSStyleValue { constructor() { illegal(); } }
idl(CSSImageValue);
class CSSKeywordValue extends CSSStyleValue {
  constructor(value) { if (arguments.length < 1) few(1, arguments.length); super(); const v = usv(value); if (v === '') bad('The keyword is empty'); brand(this, { keyword: v }); }
  get value() { return S(this).keyword; }
  set value(v) { const t = usv(v); if (t === '') bad('The keyword is empty'); S(this).keyword = t; }
}
idl(CSSKeywordValue);
const keyword = (t) => new CSSKeywordValue(t);
const valueOf = (C, state) => brand(oCreate(C.prototype), state);

// ---- values with var()

const isRef = (v) => branded(v) && S(v).variable !== undefined;
const segment = (v) => (isRef(v) ? v : usv(v));
function segmentsText(items) {
  let out = '', text = false;
  for (const x of items) {
    const t = isRef(x) ? refText(S(x)) : x;
    // Two pieces may not become one word.
    if (out !== '' && /[\w\u0080-\uffff-]$/.test(out) && /^[\w\u0080-\uffff\\(-]/.test(t)) out += '/**/';
    out += t;
    text = !isRef(x);
  }
  return out;
}
const refText = (s) => `var(${s.variable}${s.fallback === null ? '' : `,${s.fallback}`})`;
class CSSUnparsedValue extends CSSStyleValue {
  constructor(members) { if (arguments.length < 1) few(1, arguments.length); if (typeof members !== 'object' || members === null || typeof members[Symbol.iterator] !== 'function') bad('The pieces are not a sequence'); super(); return unparsed([...members].map(segment)); }
  get length() { return S(this).items.length; }
}
listing(CSSUnparsedValue);
idl(CSSUnparsedValue);
const unparsed = (items) => makeList(CSSUnparsedValue.prototype, listed, { segments: true, items, put(i, v) { const x = segment(v); if (i > items.length) throw new RangeError('The index is past the end'); items[i] = x; } });
class CSSVariableReferenceValue {
  constructor(variable, fallback = null) {
    if (arguments.length < 1) few(1, arguments.length);
    if (fallback !== null && !(branded(fallback) && S(fallback).segments)) bad('not a CSSUnparsedValue');
    brand(this, { variable: customName(variable), fallback });
  }
  get variable() { return S(this).variable; }
  set variable(v) { S(this).variable = customName(v); }
  get fallback() { return S(this).fallback; }
}
function customName(v) { const t = usv(v); if (!/^--./s.test(t)) bad('not the name of a custom property'); return t; }
idl(CSSVariableReferenceValue);
/** Cuts a text at its var(). */
function readUnparsed(t) {
  const items = [];
  let from = 0, quote = '';
  for (let i = 0; i < t.length; i++) {
    const c = t[i];
    if (c === '\\') { i++; continue; }
    if (quote) { if (c === quote) quote = ''; continue; }
    if (c === '"' || c === "'") { quote = c; continue; }
    if (c === '/' && t[i + 1] === '*') { const e = t.indexOf('*/', i + 2); i = e < 0 ? t.length : e + 1; continue; }
    if ((c !== 'v' && c !== 'V') || !/^var\(/i.test(t.slice(i, i + 4)) || (i > 0 && /[\w\u0080-\uffff-]/.test(t[i - 1]))) continue;
    let depth = 0, q = '', comma = -1, e = i + 3;
    for (; e < t.length; e++) {
      const x = t[e];
      if (x === '\\') { e++; continue; }
      if (q) { if (x === q) q = ''; continue; }
      if (x === '"' || x === "'") q = x; else if (x === '(' || x === '[' || x === '{') depth++; else if (x === ')' || x === ']' || x === '}') { if (--depth === 0) break; } else if (x === ',' && depth === 1 && comma < 0) comma = e;
    }
    const name = t.slice(i + 4, comma < 0 ? e : comma).trim();
    if (!/^--./s.test(name)) continue;
    if (i > from) items.push(t.slice(from, i));
    items.push(new CSSVariableReferenceValue(name, comma < 0 ? null : readUnparsed(t.slice(comma + 1, e))));
    from = e + 1;
    i = e;
  }
  if (from < t.length) items.push(t.slice(from));
  return unparsed(items);
}

// ---- numbers

const isNum = (v) => branded(v) && S(v).num !== undefined;
/** CSSNumberish → its node. */
const nodeOf = (v) => (isNum(v) ? S(v) : unitNode(cssDouble(v), 'number'));
/** CSSNumericValue → its node. */
const numeric = (v) => (isNum(v) ? S(v) : bad('not a CSSNumericValue'));
const typed = (n) => { if (numType(n) === null) bad('These units do not go together'); return n; };
class CSSNumericValue extends CSSStyleValue {
  constructor() { super(); if (new.target === CSSNumericValue) illegal(); }
  add(...v) { const a = S(this); return numObj(joined('sum', a, v.map(nodeOf), (x, y) => x + y)); }
  sub(...v) { const a = S(this); return numObj(joined('sum', a, v.map((x) => negated(nodeOf(x))), (x, y) => x + y)); }
  mul(...v) { return numObj(times(S(this), v.map(nodeOf))); }
  div(...v) { const a = S(this); return numObj(times(a, v.map((x) => inverted(nodeOf(x))))); }
  min(...v) { const a = S(this); return numObj(joined('min', a, v.map(nodeOf), Math.min)); }
  max(...v) { const a = S(this); return numObj(joined('max', a, v.map(nodeOf), Math.max)); }
  equals(...v) { const a = S(this); return v.map(nodeOf).every((b) => sameNode(a, b)); }
  to(unit) {
    if (arguments.length < 1) few(1, arguments.length);
    const a = S(this), u = lower(usv(unit));
    if (unitBase(u) === undefined) fail('SyntaxError', `'${u}' is not a unit`);
    return numObj(inUnit(a, u));
  }
  toSum(...units) {
    const a = S(this), l = units.map((u) => lower(usv(u)));
    for (const u of l) if (unitBase(u) === undefined) fail('SyntaxError', `'${u}' is not a unit`);
    const sum = sumValue(a);
    if (sum === null) bad('The value cannot be written as a sum');
    let items = sum.map((x) => { const n = itemNode(x); if (n === null) bad('The value has compound units'); return n; });
    if (l.length === 0) return numObj(typed({ num: 'sum', l: items.sort((x, y) => (x.u < y.u ? -1 : x.u > y.u ? 1 : 0)) }));
    const out = l.map((u) => {
      const r = unitNode(0, u);
      items = items.filter((x) => { const c = convertUnit(x, u); if (c === null) return true; r.v += c.v; return false; });
      return r;
    });
    if (items.length) bad('Some units are left over');
    return numObj(typed({ num: 'sum', l: out }));
  }
  type() { const t = numType(S(this)), out = {}; for (const k of ['length', 'angle', 'time', 'frequency', 'resolution', 'flex', 'percent']) if (t[k]) out[k] = t[k]; if (t.hint) out.percentHint = t.hint; return out; }
  static parse(cssText) {
    if (arguments.length < 1) few(1, arguments.length);
    const l = cssParts(usv(cssText)), n = l === null || l.length !== 1 ? null : readNumber(l[0]);
    if (n === null || n === undefined || hasCall(n)) fail('SyntaxError', `'${str(cssText)}' is not a number`);
    return numObj(n);
  }
}
idl(CSSNumericValue);
class CSSUnitValue extends CSSNumericValue {
  constructor(value, unit) {
    if (arguments.length < 2) few(2, arguments.length);
    const v = cssDouble(value), u = lower(usv(unit));
    super();
    if (unitBase(u) === undefined) bad(`'${u}' is not a unit`);
    faced(this, unitNode(v, u));
  }
  get value() { return S(this).v; }
  set value(v) { S(this).v = cssDouble(v); }
  get unit() { return S(this).u; }
}
idl(CSSUnitValue);
class CSSMathValue extends CSSNumericValue {
  constructor() { super(); if (new.target === CSSMathValue) illegal(); }
  get operator() { return S(this).num; }
}
idl(CSSMathValue);
class CSSNumericArray { constructor() { illegal(); } get length() { return S(this).items.length; } }
listing(CSSNumericArray);
idl(CSSNumericArray);
const faced = (o, n) => { n.self = o; return brand(o, n); };
const several = (num, l) => { if (l.length === 0) fail('SyntaxError', 'A calculation needs values'); return typed({ num, l: l.map(nodeOf) }); };
const valuesOf = (n) => (n.array ??= makeList(CSSNumericArray.prototype, listed, { items: n.l.map(numObj) }));
class CSSMathSum extends CSSMathValue { constructor(...args) { const n = several('sum', args); super(); faced(this, n); } get values() { return valuesOf(S(this)); } }
idl(CSSMathSum);
class CSSMathProduct extends CSSMathValue { constructor(...args) { const n = several('product', args); super(); faced(this, n); } get values() { return valuesOf(S(this)); } }
idl(CSSMathProduct);
class CSSMathMin extends CSSMathValue { constructor(...args) { const n = several('min', args); super(); faced(this, n); } get values() { return valuesOf(S(this)); } }
idl(CSSMathMin);
class CSSMathMax extends CSSMathValue { constructor(...args) { const n = several('max', args); super(); faced(this, n); } get values() { return valuesOf(S(this)); } }
idl(CSSMathMax);
class CSSMathNegate extends CSSMathValue { constructor(arg) { if (arguments.length < 1) few(1, arguments.length); const n = { num: 'negate', l: [nodeOf(arg)] }; super(); faced(this, n); } get value() { return numObj(S(this).l[0]); } }
idl(CSSMathNegate);
class CSSMathInvert extends CSSMathValue { constructor(arg) { if (arguments.length < 1) few(1, arguments.length); const n = { num: 'invert', l: [nodeOf(arg)] }; super(); faced(this, n); } get value() { return numObj(S(this).l[0]); } }
idl(CSSMathInvert);
class CSSMathClamp extends CSSMathValue {
  constructor(lower_, value, upper_) { if (arguments.length < 3) few(3, arguments.length); const n = typed({ num: 'clamp', l: [lower_, value, upper_].map(nodeOf) }); super(); faced(this, n); }
  get lower() { return numObj(S(this).l[0]); } get value() { return numObj(S(this).l[1]); } get upper() { return numObj(S(this).l[2]); }
}
idl(CSSMathClamp);
const FACES = { unit: CSSUnitValue, sum: CSSMathSum, product: CSSMathProduct, min: CSSMathMin, max: CSSMathMax, negate: CSSMathNegate, invert: CSSMathInvert, clamp: CSSMathClamp };
/** The object of a node, always the same. */
const numObj = (n) => n.self ?? faced(oCreate(FACES[n.num].prototype), n);

/** Functions as `sin()` have no object of their own. */
const hasCall = (n) => n.num === 'fn' || (n.l?.some(hasCall) ?? false);
const negated = (n) => (n.num === 'negate' ? n.l[0] : n.num === 'unit' ? unitNode(-n.v, n.u) : { num: 'negate', l: [n] });
function inverted(n) {
  if (n.num === 'invert') return n.l[0];
  if (n.num === 'unit' && n.u === 'number') { if (n.v === 0) throw new RangeError('A division by zero'); return unitNode(1 / n.v, 'number'); }
  return { num: 'invert', l: [n] };
}
function joined(num, a, rest, f) {
  const l = a.num === num ? [...a.l, ...rest] : [a, ...rest];
  if (l.every((x) => x.num === 'unit' && x.u === l[0].u)) return unitNode(l.map((x) => x.v).reduce((x, y) => f(x, y)), l[0].u);
  return typed({ num, l });
}
function times(a, rest) {
  const l = a.num === 'product' ? [...a.l, ...rest] : [a, ...rest];
  if (l.every((x) => x.num === 'unit')) { const u = l.filter((x) => x.u !== 'number'); if (u.length < 2) return unitNode(l.reduce((v, x) => v * x.v, 1), u[0]?.u ?? 'number'); }
  return typed({ num: 'product', l });
}
const sameNode = (a, b) => a === b || (a.num === b.num && (a.num === 'unit' ? a.v === b.v && a.u === b.u : a.l.length === b.l.length && a.l.every((x, i) => sameNode(x, b.l[i]))));
/** "Create a sum value": [{ v, units: { px: 1 } }], or null. */
function sumValue(n) {
  const key = (x) => Object.keys(x.units).sort().map((u) => `${u}^${x.units[u]}`).join();
  switch (n.num) {
    case 'unit': { const c = canonNode(n); return [{ v: c.v, units: c.u === 'number' ? {} : { [c.u]: 1 } }]; }
    case 'sum': {
      const out = [];
      for (const x of n.l) { const l = sumValue(x); if (l === null) return null; for (const y of l) { const same = out.find((z) => key(z) === key(y)); if (same) same.v += y.v; else out.push({ ...y }); } }
      return out;
    }
    case 'negate': return sumValue(n.l[0])?.map((x) => ({ v: -x.v, units: x.units })) ?? null;
    case 'invert': { const l = sumValue(n.l[0]); if (l === null || l.length > 1) return null; return [{ v: 1 / l[0].v, units: Object.fromEntries(Object.entries(l[0].units).map(([u, p]) => [u, -p])) }]; }
    case 'product': {
      let out = [{ v: 1, units: {} }];
      for (const x of n.l) {
        const l = sumValue(x);
        if (l === null) return null;
        out = out.flatMap((a) => l.map((b) => { const units = { ...a.units }; for (const u in b.units) { units[u] = (units[u] ?? 0) + b.units[u]; if (units[u] === 0) delete units[u]; } return { v: a.v * b.v, units }; }));
      }
      return out;
    }
    default: {
      const l = n.l.map(sumValue);
      if (l.some((x) => x === null || x.length > 1 || key(x[0]) !== key(l[0][0]))) return null;
      const v = l.map((x) => x[0].v);
      return [{ v: n.num === 'min' ? Math.min(...v) : n.num === 'max' ? Math.max(...v) : Math.max(v[0], Math.min(v[1], v[2])), units: l[0][0].units }];
    }
  }
}
const itemNode = (x) => { const k = Object.keys(x.units); return k.length === 0 ? unitNode(x.v, 'number') : k.length === 1 && x.units[k[0]] === 1 ? unitNode(x.v, k[0]) : null; };
function inUnit(n, u) {
  const sum = sumValue(n), x = sum?.length === 1 ? itemNode(sum[0]) : null, c = x === null ? null : convertUnit(x, u);
  return c ?? bad(`The value cannot be written in ${u}`);
}

// ---- transforms

const matches = (n, base, percent = false) => { const t = numType(n); if (t === null) return false; const k = Object.keys(t).filter((x) => x !== 'hint'); return base === '' ? k.length === 0 && !t.hint : k.length === 1 && t[k[0]] === 1 && (k[0] === base || (percent && k[0] === 'percent')) && (percent || !t.hint); };
const checked = (base, percent) => (v) => { const n = numeric(v); if (!matches(n, base, percent)) bad(`The value is not a${base === 'angle' ? 'n' : ''} ${base || 'number'}`); return v; };
const aLength = checked('length'), aPlace = checked('length', true), anAngle = checked('angle');
const aNumber = (v) => { const n = nodeOf(v); if (!matches(n, '')) bad('The value is not a number'); return numObj(n); };
const num = (v) => numObj(unitNode(v, 'number')), px = (v) => numObj(unitNode(v, 'px'));
class CSSTransformComponent {
  constructor() { if (new.target === CSSTransformComponent) illegal(); }
  get is2D() { const s = S(this); return s.flat; }
  set is2D(v) { const s = S(this); if (!s.fixed) s.flat = !!v; }
  toMatrix() { const s = S(this); return s.matrix(s); }
  toString() { const s = S(this); return s.write(s); }
}
idl(CSSTransformComponent);
const inPx = (v) => inUnit(S(v), 'px').v, inDeg = (v) => inUnit(S(v), 'deg').v, plainNum = (v) => inUnit(S(v), 'number').v;
const matrix = (...a) => new win.DOMMatrix(...a);
const said = (v) => numText(S(v).num === 'unit' ? S(v) : sortedNode(S(v)));
/** Properties of a component: each with its check. */
function member_(C, names) { for (const [k, check] of names) newRealm.mix(C.prototype, { get [k]() { return S(this)[k]; }, set [k](v) { const s = S(this); s[k] = check(v); } }); }
class CSSTranslate extends CSSTransformComponent {
  constructor(x, y, z = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    super();
    brand(this, { x: aPlace(x), y: aPlace(y), z: z === undefined ? px(0) : aLength(z), flat: z === undefined,
      matrix: (s) => matrix().translateSelf(inPx(s.x), inPx(s.y), s.flat ? 0 : inPx(s.z)), write: (s) => (s.flat ? `translate(${said(s.x)}, ${said(s.y)})` : `translate3d(${said(s.x)}, ${said(s.y)}, ${said(s.z)})`) });
  }
}
member_(CSSTranslate, [['x', aPlace], ['y', aPlace], ['z', aLength]]);
idl(CSSTranslate);
class CSSRotate extends CSSTransformComponent {
  constructor(...a) {
    if (a.length < 1 || (a.length > 1 && a.length < 4)) few(a.length < 1 ? 1 : 4, a.length);
    super();
    const flat = a.length < 4;
    brand(this, { x: flat ? num(0) : aNumber(a[0]), y: flat ? num(0) : aNumber(a[1]), z: flat ? num(1) : aNumber(a[2]), angle: anAngle(a[flat ? 0 : 3]), flat,
      matrix: (s) => (s.flat ? matrix().rotateSelf(inDeg(s.angle)) : matrix().rotateAxisAngleSelf(plainNum(s.x), plainNum(s.y), plainNum(s.z), inDeg(s.angle))),
      write: (s) => (s.flat ? `rotate(${said(s.angle)})` : `rotate3d(${said(s.x)}, ${said(s.y)}, ${said(s.z)}, ${said(s.angle)})`) });
  }
}
member_(CSSRotate, [['x', aNumber], ['y', aNumber], ['z', aNumber], ['angle', anAngle]]);
idl(CSSRotate);
class CSSScale extends CSSTransformComponent {
  constructor(x, y, z = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    super();
    brand(this, { x: aNumber(x), y: aNumber(y), z: z === undefined ? num(1) : aNumber(z), flat: z === undefined,
      matrix: (s) => matrix().scaleSelf(plainNum(s.x), plainNum(s.y), s.flat ? 1 : plainNum(s.z)), write: (s) => (s.flat ? `scale(${said(s.x)}, ${said(s.y)})` : `scale3d(${said(s.x)}, ${said(s.y)}, ${said(s.z)})`) });
  }
}
member_(CSSScale, [['x', aNumber], ['y', aNumber], ['z', aNumber]]);
idl(CSSScale);
const tan = (v) => Math.tan(inUnit(S(v), 'rad').v);
class CSSSkew extends CSSTransformComponent {
  constructor(ax, ay) { if (arguments.length < 2) few(2, arguments.length); super(); brand(this, { ax: anAngle(ax), ay: anAngle(ay), flat: true, fixed: true, matrix: (s) => matrix([1, tan(s.ay), tan(s.ax), 1, 0, 0]), write: (s) => (S(s.ay).num === 'unit' && S(s.ay).v === 0 ? `skew(${said(s.ax)})` : `skew(${said(s.ax)}, ${said(s.ay)})`) }); }
}
member_(CSSSkew, [['ax', anAngle], ['ay', anAngle]]);
idl(CSSSkew);
class CSSSkewX extends CSSTransformComponent { constructor(ax) { if (arguments.length < 1) few(1, arguments.length); super(); brand(this, { ax: anAngle(ax), flat: true, fixed: true, matrix: (s) => matrix([1, 0, tan(s.ax), 1, 0, 0]), write: (s) => `skewX(${said(s.ax)})` }); } }
member_(CSSSkewX, [['ax', anAngle]]);
idl(CSSSkewX);
class CSSSkewY extends CSSTransformComponent { constructor(ay) { if (arguments.length < 1) few(1, arguments.length); super(); brand(this, { ay: anAngle(ay), flat: true, fixed: true, matrix: (s) => matrix([1, tan(s.ay), 0, 1, 0, 0]), write: (s) => `skewY(${said(s.ay)})` }); } }
member_(CSSSkewY, [['ay', anAngle]]);
idl(CSSSkewY);
const aDepth = (v) => { if (isNum(v)) return aLength(v); const k = branded(v) && S(v).keyword !== undefined ? v : typeof v === 'string' ? keyword(v) : bad('not a length or `none`'); if (lower(S(k).keyword) !== 'none') bad('The only keyword here is `none`'); return k; };
class CSSPerspective extends CSSTransformComponent {
  constructor(length) {
    if (arguments.length < 1) few(1, arguments.length);
    super();
    brand(this, { length: aDepth(length), flat: false, fixed: true,
      matrix: (s) => matrix([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, S(s.length).keyword !== undefined ? 0 : -1 / Math.max(1, inPx(s.length)), 0, 0, 0, 1]),
      write: (s) => { const n = S(s.length); return `perspective(${n.keyword !== undefined ? 'none' : n.num === 'unit' && n.v < 0 ? `calc(${numText(n)})` : said(s.length)})`; } });
  }
}
member_(CSSPerspective, [['length', aDepth]]);
idl(CSSPerspective);
const aMatrix = (v) => { if (!branded(v) || !S(v).matrix || S(v).write) bad('not a DOMMatrix'); return v; };
class CSSMatrixComponent extends CSSTransformComponent {
  constructor(m, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    super();
    const o = dict(options);
    brand(this, { m: win.DOMMatrix.fromMatrix(aMatrix(m)), flat: o.is2D === undefined ? m.is2D : !!o.is2D,
      matrix: (s) => (s.flat && !s.m.is2D ? matrix([s.m.m11, s.m.m12, s.m.m21, s.m.m22, s.m.m41, s.m.m42]) : win.DOMMatrix.fromMatrix(s.m)), write: (s) => `${s.matrix(s)}` });
  }
  get matrix() { return S(this).m; }
  set matrix(v) { S(this).m = aMatrix(v); }
}
idl(CSSMatrixComponent);
const component = (v) => (branded(v) && S(v).write ? v : bad('not a CSSTransformComponent'));
class CSSTransformValue extends CSSStyleValue {
  constructor(transforms) {
    if (typeof transforms !== 'object' || transforms === null || typeof transforms[Symbol.iterator] !== 'function') bad('The transforms are not a sequence');
    super();
    const items = [...transforms].map(component);
    if (items.length === 0) bad('There are no transforms');
    return transformed(items);
  }
  get length() { return S(this).items.length; }
  get is2D() { return S(this).items.every((c) => S(c).flat); }
  toMatrix() { const m = matrix(); for (const c of S(this).items) m.multiplySelf(c.toMatrix()); return m; }
}
listing(CSSTransformValue);
idl(CSSTransformValue);
const transformed = (items) => makeList(CSSTransformValue.prototype, listed, { components: true, items, put(i, v) { const x = component(v); if (i > items.length) throw new RangeError('The index is past the end'); items[i] = x; } });
/** The text of `transform` → its object; null = there is something in it that has none. */
function readTransform(t) {
  const out = [];
  for (const p of cssParts(t) ?? []) {
    const m = /^([a-z0-9]+)\((.*)\)$/is.exec(p);
    if (m === null) return null;
    const f = lower(m[1]), args = (layersOf(cssParts(m[2]) ?? []) ?? []).map((x) => (x.length === 1 ? x[0] : ''));
    const l = f === 'perspective' && lower(args[0] ?? '') === 'none' ? [keyword('none')] : args.map((x) => { const n = readNumber(x); return n && !hasCall(n) ? numObj(n) : null; });
    if (l.length === 0 || l.includes(null)) return null;
    const zero = () => px(0), none = () => numObj(unitNode(0, 'deg'));
    // (A bare 0 is a length, or an angle.)
    const unit = (u) => l.map((x) => (S(x).num === 'unit' && S(x).u === 'number' && S(x).v === 0 ? numObj(unitNode(0, u)) : x));
    try {
      const d = unit('px'), a = unit('deg');
      out.push(f === 'translate' ? new CSSTranslate(d[0], d[1] ?? zero()) : f === 'translatex' ? new CSSTranslate(d[0], zero()) : f === 'translatey' ? new CSSTranslate(zero(), d[0]) : f === 'translatez' ? new CSSTranslate(zero(), zero(), d[0]) : f === 'translate3d' ? new CSSTranslate(d[0], d[1], d[2])
        : f === 'scale' ? new CSSScale(l[0], l[1] ?? num(S(l[0]).v)) : f === 'scalex' ? new CSSScale(l[0], 1) : f === 'scaley' ? new CSSScale(1, l[0]) : f === 'scalez' ? new CSSScale(1, 1, l[0]) : f === 'scale3d' ? new CSSScale(l[0], l[1], l[2])
          : f === 'rotate' ? new CSSRotate(a[0]) : f === 'rotatex' ? new CSSRotate(1, 0, 0, a[0]) : f === 'rotatey' ? new CSSRotate(0, 1, 0, a[0]) : f === 'rotatez' ? new CSSRotate(0, 0, 1, a[0]) : f === 'rotate3d' ? new CSSRotate(l[0], l[1], l[2], a[3])
            : f === 'skew' ? new CSSSkew(a[0], a[1] ?? none()) : f === 'skewx' ? new CSSSkewX(a[0]) : f === 'skewy' ? new CSSSkewY(a[0]) : f === 'perspective' ? new CSSPerspective(d[0])
              : f === 'matrix' || f === 'matrix3d' ? new CSSMatrixComponent(new win.DOMMatrixReadOnly(l.map(plainNum))) : null);
    } catch { return null; }
    if (out.at(-1) === null) return null;
  }
  return out.length ? transformed(out) : null;
}

// ---- colours

const wrong = () => fail('SyntaxError', 'The part of the colour is not of the right kind');
/** One part of a colour: a number makes a percentage (or a plain number, or degrees). */
const inkPart = (types, plain) => (v) => {
  if (isNum(v)) { if (!types.some((t) => matches(S(v), t))) wrong(); return v; }
  if (typeof v === 'number') return numObj(plain === 'percent' ? unitNode(cssDouble(v) * 100, 'percent') : unitNode(cssDouble(v), plain));
  const k = branded(v) && S(v).keyword !== undefined ? v : keyword(v);
  if (lower(S(k).keyword) !== 'none' && plain !== 'deg') wrong();
  return k;
};
const RGB_PART = inkPart(['', 'percent'], 'percent'), PERCENT = inkPart(['percent'], 'percent'), ANGLE = inkPart(['angle'], 'deg'), PLAIN = inkPart([''], 'number');
class CSSColorValue extends CSSStyleValue {
  constructor() { super(); if (new.target === CSSColorValue) illegal(); }
  static parse(cssText) {
    if (arguments.length < 1) few(1, arguments.length);
    const t = usv(cssText).trim(), l = lower(t), c = t === '' || WIDE.has(l) || HAS_VAR.test(t) ? null : cssColor(t);
    if (c === null) fail('SyntaxError', `'${t}' is not a colour`);
    if (l === 'currentcolor' || SYSTEM_COLORS.has(l)) return keyword(l);
    const m = /^(hsl|hwb|lab|lch|oklab|oklch)a?\((?!\s*from\b)(.*)\)$/is.exec(t);
    if (m !== null) {
      const p = (cssParts(m[2]) ?? []).filter((x) => x !== ',' && x !== '/').map((x) => (lower(x) === 'none' ? keyword('none') : readNumber(x))).map((x) => (x && x.num !== undefined && hasCall(x) ? null : x)), C = INKS[lower(m[1])];
      const part = (x, i) => { if (x === undefined) return 1; if (x === null) wrong(); if (x.num === undefined) return x; if (x.num !== 'unit' || x.u !== 'number') return numObj(x); const kind = i < 3 ? C.kinds[i] : PERCENT; return kind === ANGLE || (i === 0 && C === INKS.hwb) ? numObj(unitNode(x.v, 'deg')) : kind === PERCENT ? x.v * (i < 3 && !C.unit ? 0.01 : 1) : x.v; };
      if (p.length === 3 || p.length === 4) return new C.C(...p.map(part));
    }
    const v = hCColor(l, 0, 0, 0, 1);
    return new CSSRGB(...v.slice(0, 3).map((x) => num(Math.round(x * 255))), v[3]);
  }
}
idl(CSSColorValue);
const INKS = {};
function ink(name, key, parts, unit = false) {
  const C = { [name]: class extends CSSColorValue {
    constructor(a, b, c, alpha = 1) {
      if (arguments.length < 3) few(3, arguments.length);
      super();
      const s = {}, v = [a, b, c];
      parts.forEach(([k, kind], i) => { s[`${k}_`] = kind(v[i]); });
      s.alpha_ = PERCENT(alpha);
      s.ink = () => { const a_ = S(s.alpha_), full = a_.num === 'unit' && a_.v === 100; return `${key}(${parts.map(([k]) => s[`${k}_`]).join(' ')}${full ? '' : ` / ${s.alpha_}`})`; };
      brand(this, s);
    }
  } }[name];
  for (const [k, kind] of [...parts, ['alpha', PERCENT]]) newRealm.mix(C.prototype, { get [k]() { return S(this)[`${k}_`]; }, set [k](v) { const s = S(this); s[`${k}_`] = kind(v); } });
  INKS[key] = { C, kinds: parts.map((p) => p[1]), unit };
  return idl(C, { name });
}
const CSSRGB = ink('CSSRGB', 'rgb', [['r', RGB_PART], ['g', RGB_PART], ['b', RGB_PART]]);
ink('CSSHSL', 'hsl', [['h', ANGLE], ['s', PERCENT], ['l', PERCENT]]);
ink('CSSHWB', 'hwb', [['h', (v) => { numeric(v); return ANGLE(v); }], ['w', PERCENT], ['b', PERCENT]]);
ink('CSSLab', 'lab', [['l', PERCENT], ['a', PLAIN], ['b', PLAIN]]);
ink('CSSLCH', 'lch', [['l', PERCENT], ['c', PERCENT], ['h', ANGLE]]);
ink('CSSOKLab', 'oklab', [['l', PERCENT], ['a', PLAIN], ['b', PLAIN]], true);
ink('CSSOKLCH', 'oklch', [['l', PERCENT], ['c', PERCENT], ['h', ANGLE]], true);
class CSSColor extends CSSColorValue {
  constructor(colorSpace, channels, alpha = 1) {
    if (arguments.length < 2) few(2, arguments.length);
    super();
    const s = { space: spaceOf(colorSpace), channels: [...channels].map(PERCENT), alpha: PERCENT(alpha) };
    s.ink = () => `color(${s.space} ${s.channels.join(' ')}${S(s.alpha).num === 'unit' && S(s.alpha).v === 100 ? '' : ` / ${s.alpha}`})`;
    brand(this, s);
  }
  get colorSpace() { return S(this).space; } set colorSpace(v) { S(this).space = spaceOf(v); }
  get channels() { return S(this).channels; } set channels(v) { S(this).channels = [...v].map(PERCENT); }
  get alpha() { return S(this).alpha; } set alpha(v) { S(this).alpha = PERCENT(v); }
}
const spaceOf = (v) => (branded(v) && S(v).keyword !== undefined ? v : keyword(v));
idl(CSSColor);

// ---- from texts to values

const IMAGES = new Set(['background-image', 'border-image-source', 'list-style-image', 'mask-image', 'shape-outside', 'content']);
const plainValue = (property, text) => valueOf(CSSStyleValue, { text, property });
/** One value of a longhand. `computed`: numbers in the first unit of their kind, in their range. */
function reify(k, t, computed) {
  const parts = cssParts(t);
  if (parts !== null && k === 'transform' && lower(t) !== 'none') { const v = readTransform(computed ? computedTransform(t) : t); if (v !== null) return v; }
  if (parts === null || parts.length !== 1) return plainValue(k, t);
  const [type, text] = cssPart(parts[0]), w = grammarOf(k)?.words;
  if (computed && SEVERAL.test(k)) return plainValue(k, t);
  if ((type === 'ident' || type === 'num') && UNTYPED.test(`${k} ${lower(text)}`)) return plainValue(k, t);
  if (k === 'font-family' || (k === 'font-palette' && !w.has(lower(t))) || (k === 'will-change' && lower(t) !== 'auto')) return plainValue(k, t);
  if (!computed && type === 'fn' && /^steps\(1(?:, (?:start|end|jump-start|jump-end))?\)$/.test(text)) return keyword(text.includes('start') ? 'step-start' : 'step-end');
  if (computed && type === 'ident') { const n = WORD_NUMBERS[/^(?:border|outline|column-rule|row-rule)-.*width$/.test(k) ? `width ${lower(text)}` : `${k} ${lower(text)}`]; if (n) return numObj(readNumber(n)); }
  if (type === 'ident') return w?.has('color') && lower(text) !== 'currentcolor' && !w.has(lower(text)) ? plainValue(k, t) : keyword(text);
  if (type === 'url' || type === 'image') return IMAGES.has(k) ? valueOf(CSSImageValue, { text, property: k }) : plainValue(k, t);
  if (type === 'fn' || type === 'colorfn' || type === 'string') return plainValue(k, t);
  let n = readNumber(parts[0]);
  if (n === null || n === undefined || (!computed && hasCall(n))) return plainValue(k, t);
  if (computed) { n = inGrammar(k, w, foldNode(n)); if (k === 'letter-spacing' && n.v === 0 && n.u === 'px') return keyword('normal'); if (hasCall(n)) return plainValue(k, t); }
  return numObj(n);
}
/** Computed values of more than one part. */
const SEVERAL = /^border-image-(?:outset|slice|width|repeat)$|-radius$|^(?:column|row)-rule-(?:width|style)$/;
/** Words and numbers that have no object of their own in the first level of the standard. */
const UNTYPED = /^(?:counter-\w+ (?!none$)|grid-(?:row|column)-(?:start|end) \d|offset-rotate reverse|scroll-snap-align |transition-property (?!none$|all$)|vertical-align |marker )/;
const WORD_NUMBERS = { 'width thin': '1px', 'width medium': '3px', 'width thick': '5px', 'width hairline': '1px', 'font-weight normal': '400', 'font-weight bold': '700', 'word-spacing normal': '0px' };
const computedTransform = (t) => t.replace(/[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?(?:cm|mm|q|in|pt|pc|rad|grad|turn)\b/gi, (x) => numText(foldNode(readNumber(x))));
const isLayered = (k) => (grammarOf(k)?.list === true && !/^(?:anchor-|timeline-scope|will-change|transition-property)/.test(k)) || LAYERED.has(k);
const LAYERED = new Set('box-shadow font-family mask-image mask-mode mask-position mask-size mask-repeat mask-origin mask-clip mask-composite animation-timeline'.split(' '));
function reifyAll(k, t, computed = false) {
  if (k.startsWith('--') || (t.includes('(') && HAS_VAR.test(t))) return [readUnparsed(t)];
  if (SHORTHANDS.has(k) || k === 'all' || WHOLE.has(k)) return [WIDE.has(lower(t)) ? keyword(t) : plainValue(k, t)];
  if (WIDE.has(lower(t))) return [keyword(t)];
  return isLayered(k) ? listOf(t).map((x) => reify(k, x, computed)) : [reify(k, t, computed)];
}
/** The name of a property that there is. */
function propertyName(t) { const k = cssNameOf(t); if (k.startsWith('--') ? k.length < 3 : !KNOWN_CSS.has(k)) bad(`'${t}' is not a property`); return k; }
function readValues(property, text) {
  const k = propertyName(property), m = new Map(), t = text.trim();
  if (t === '' || !declare(m, k, t, false)) bad(`'${text}' is not a value of ${k}`);
  return reifyAll(k, declaredValue(m, k));
}
/** What a script gives to `set` or `append`, as a text that the property takes. */
function writtenValue(k, v) {
  const no = () => bad(`The value does not fit ${k}`);
  if (!branded(v) || !(v instanceof CSSStyleValue)) { const t = usv(v); if (t.trim() === '' || !declare(new Map(), k, t.trim(), false)) no(); return t.trim(); }
  const s = S(v), t = textOf(s), custom = k.startsWith('--');
  if (s.segments) return t;
  if (s.components && k !== 'transform' && !custom) no();
  if (s.property !== undefined && !s.image && s.property !== k && !(v instanceof CSSImageValue)) no();
  if (custom) return t;
  if (s.keyword !== undefined) { if (cssTaken(k, t) === null) no(); return t; }
  if (s.num !== undefined) {
    const w = SHORTHANDS.has(k) ? null : /^grid-template-(?:columns|rows)$/.test(k) ? GRID_TRACKS : grammarOf(k)?.words;
    if (!w || w.has('any') || /^counter-|^font-style$|^grid-(?:row|column)-(?:start|end)$|^text-combine-upright$/.test(k)) no();
    const words = numberWords(s);
    if (words.some((x) => w.has(x))) return t;
    if (words.some((x) => w.has(`${x}+`))) return s.num === 'unit' && s.v < 0 ? (words[0] === 'fr' ? no() : `calc(${t})`) : t;
    if (words.includes('num') && (w.has('int') || w.has('int+'))) return s.num === 'unit' && (s.v % 1 !== 0 || (w.has('int+') && s.v < 1)) ? `calc(${t})` : t;
    no();
  }
  if (cssTaken(k, t) === null) no();
  return t;
}
const GRID_TRACKS = new Set(['len+', 'pct+', 'fr+']);
const varies = (t) => t.includes('(') && HAS_VAR.test(t);

// ---- the maps

class StylePropertyMapReadOnly {
  constructor() { illegal(); }
  get(property) { if (arguments.length < 1) few(1, arguments.length); return valuesIn(S(this), propertyName(usv(property)))[0]; }
  getAll(property) { if (arguments.length < 1) few(1, arguments.length); return valuesIn(S(this), propertyName(usv(property))); }
  has(property) { if (arguments.length < 1) few(1, arguments.length); return textIn(S(this), propertyName(usv(property))) !== ''; }
  get size() { return namesIn(S(this)).length; }
  entries() { const s = S(this); return namesIn(s).map((k) => [k, valuesIn(s, k)]).values(); }
  keys() { return namesIn(S(this)).values(); }
  values() { const s = S(this); return namesIn(s).map((k) => valuesIn(s, k)).values(); }
  forEach(f, self = undefined) { const s = S(this); for (const k of namesIn(s)) rApply(f, self, [valuesIn(s, k), k, this]); }
}
oDefine(StylePropertyMapReadOnly.prototype, Symbol.iterator, { value: StylePropertyMapReadOnly.prototype.entries, writable: true, configurable: true });
idl(StylePropertyMapReadOnly);
class StylePropertyMap extends StylePropertyMapReadOnly {
  constructor() { super(); }
  set(property, ...values) {
    if (arguments.length < 1) few(1, arguments.length);
    const { decl } = S(this), k = propertyName(usv(property)), l = values.map((v) => writtenValue(k, v));
    if (l.length === 0) return;
    if (l.length > 1 && (!isLayered(k) || l.some((t) => varies(t)) || values.some((v) => branded(v) && S(v).segments))) bad(`${k} takes one value`);
    const t = l.join(', '), m = styleMap(decl);
    if (!declare(new Map(), k, t, false)) bad(`The value does not fit ${k}`);
    if (declare(m, k, t, false)) writeStyle(decl);
  }
  append(property, ...values) {
    if (arguments.length < 1) few(1, arguments.length);
    const { decl } = S(this), k = propertyName(usv(property)), spaced = k === 'filter' || k === 'backdrop-filter';
    if (k.startsWith('--') || !(isLayered(k) || spaced)) bad(`${k} is not a list`);
    const l = values.map((v) => { const t = writtenValue(k, v); if (varies(t) || WIDE.has(lower(t)) || (branded(v) && S(v).segments) || (spaced && lower(t) === 'none')) bad('This value cannot be added to a list'); return t; });
    if (l.length === 0) return;
    const old = styleMap(decl).get(k)?.[3] ?? declaredValue(styleMap(decl), k);
    if (varies(old) || WIDE.has(lower(old)) || (spaced && lower(old) === 'none')) bad(`Nothing can be added to '${old}'`);
    const t = [...(old ? [old] : []), ...l].join(spaced ? ' ' : ', ');
    if (!declare(new Map(), k, t, false)) bad(`The value does not fit ${k}`);
    if (declare(styleMap(decl), k, t, false)) writeStyle(decl);
  }
  delete(property) { if (arguments.length < 1) few(1, arguments.length); const { decl } = S(this), k = propertyName(usv(property)); if (undeclare(styleMap(decl), k)) writeStyle(decl); }
  clear() { const { decl } = S(this), m = styleMap(decl); if (m.size) { m.clear(); writeStyle(decl); } }
}
idl(StylePropertyMap);
const mapOf = (state) => valueOf(state.el ? StylePropertyMapReadOnly : StylePropertyMap, { typedMap: true, ...state });
function textIn(s, k) {
  if (s.decl) return declaredValue(styleMap(s.decl), k);
  if (!connected(s.el)) return '';
  styleMoves(docState(s.el));
  if (k.startsWith('--')) return (s.el.animated?.(s.el, k).get(k) ?? hStyle(s.el.id, k) ?? '').trim();
  return s.el.animated?.(s.el, k).get(k) ?? (SHORTHANDS.has(k) ? undefined : hMotionStyle(s.el.id, '', k, 3)) ?? (computedValue(s.el, k) || INITIAL.get(k) || FIRST.get(k) || (SHORTHANDS.has(k) ? firstShort(k) : 'none'));
}
/** The first values of properties for which the page engine has no answer. */
const FIRST = new Map('width:auto height:auto min-width:auto min-height:auto max-width:none max-height:none top:auto right:auto bottom:auto left:auto z-index:auto order:0 flex-grow:0 flex-shrink:1 flex-basis:auto'.split(' ').map((x) => x.split(':')));
const firstShort = (k) => { const x = SHORTHANDS.get(k), l = x.parts.map((p) => FIRST.get(p) ?? INITIAL.get(p) ?? '0px'); return x.write(l) || l.join(' '); };
const valuesIn = (s, k) => { const t = textIn(s, k); return t === '' ? [] : reifyAll(k, t, s.el !== undefined); };
function namesIn(s) {
  if (s.decl) return [...styleMap(s.decl).keys()];
  if (!connected(s.el)) return [];
  const plain = computedNamesList().filter((k) => k[0] !== '-').sort(), own = computedNamesList().filter((k) => k[0] === '-').sort(), made = new Set();
  // The custom ones that something in the page says, and that count here.
  const look = (m) => { for (const k of m.keys()) if (k.startsWith('--')) made.add(k); };
  for (let el = s.el.self; el !== null; el = el.parentElement) if (S(el).style || hAttr(S(el).id, 'style') !== null) { el.style; look(styleMap(S(el).style)); }
  const rules = (l) => { for (const r of l) { const x = S(r); if (x.decl) look(styleMap(x.decl)); let inside = null; try { inside = r.cssRules; } catch { /* of another site */ } if (inside) rules(inside); } };
  for (const sheet of S(document).self.styleSheets) try { rules(sheet.cssRules); } catch { /* of another site */ }
  return [...plain, ...own, ...[...made].filter((k) => (hStyle(s.el.id, k) ?? '') !== '').sort()];
}
return { numObj, mapOf };
}
