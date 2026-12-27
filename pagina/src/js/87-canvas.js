// `<canvas>`: the drawing context (HTML 4.12.5), OffscreenCanvas, ImageBitmap, ImageData, Path2D; DOMMatrix and DOMPoint
// (Geometry Interfaces). The drawing itself is done by desen.rs: here are the rules of what scripts may ask.

// Most pages never draw: all this is made when a script first asks for a part of it.

let canvasParts = null;
const canvasKit = () => (canvasParts ??= makeCanvasKit());
/** Always there, as scripts look for it; the rest comes with the first name of the canvas. */
let bitmapFrom = null;
oDefine(win, 'createImageBitmap', { value: function createImageBitmap(image, a = undefined, b = undefined, w = undefined, h = undefined, options = undefined) { void win.ImageBitmap; return rApply(bitmapFrom, this, arguments); }, writable: true, enumerable: true, configurable: true });
lazy('DOMQuad DOMPointReadOnly DOMPoint DOMMatrixReadOnly DOMMatrix WebKitCSSMatrix ImageData ImageBitmap CanvasGradient CanvasPattern Path2D TextMetrics CanvasRenderingContext2D ImageBitmapRenderingContext OffscreenCanvasRenderingContext2D OffscreenCanvas', canvasKit);
// (A picture whose elements are never drawn on still has a file.)
mixin([G.HTMLCanvasElement], {
  getContext(contextId, options = null) { const s = E(this), k = canvasKit(); if (arguments.length < 1) few(1, arguments.length); return k.contextOf(s, k.Context2D, contextId, options); },
  toDataURL(type = undefined, quality = undefined) { const b = canvasKit().canvasFile(E(this), type, quality); return b === null ? 'data:,' : `data:${b.type};base64,${b.bytes.toBase64()}`; },
  toBlob(callback, type = undefined, quality = undefined) {
    const s = E(this);
    if (arguments.length < 1) few(1, arguments.length);
    if (typeof callback !== 'function') throw new TypeError('not a function');
    const b = canvasKit().canvasFile(s, type, quality);
    addTimer(() => { rApply(callback, undefined, [b === null ? null : brand(oCreate(Blob.prototype), { blob: true, bytes: b.bytes, type: b.type })]); }, 0, false, []);
  },
  /** A film of what is drawn (Media Capture from DOM Elements): a stream with one picture track. */
  captureStream(frameRequestRate = undefined) {
    const s = E(this);
    let rate = null;
    if (frameRequestRate !== undefined) {
      rate = +frameRequestRate;
      if (!Number.isFinite(rate)) throw new TypeError('The frame rate is not a finite number');
      if (rate < 0) fail('NotSupportedError', 'The frame rate cannot be negative');
    }
    if (s.drawing?.tainted) fail('SecurityError', 'The canvas has pictures of another site');
    const k = captureKit(), t = k.newTrack({ kind: 'video', label: '', canvasEl: this, rate });
    oSetProto(t, k.C.prototype);
    return new win.MediaStream([t]);
  },
  transferControlToOffscreen() {
    const s = E(this);
    canvasKit();
    if (s.context || s.givenAway) fail('InvalidStateError', 'The canvas has a context already');
    const o = new win.OffscreenCanvas(this.width, this.height);
    S(o).placeholder = s;
    s.givenAway = true;
    return o;
  },
});
idl(G.HTMLCanvasElement, { name: 'HTMLCanvasElement' });
// (Made with the first stream: it needs MediaStreamTrack, which comes with Web Audio.)
let captureParts = null;
function captureKit() {
  if (captureParts) return captureParts;
  const { newTrack, MediaStreamTrack } = soundKit();
  const C_ = (o) => { const s = branded(o) ? S(o) : null; if (!s?.track || !s.canvasEl) throw new TypeError('Illegal invocation'); return s; };
  class CanvasCaptureMediaStreamTrack extends MediaStreamTrack {
    constructor() { illegal(); }
    get canvas() { return C_(this).canvasEl; }
    /** The next picture is taken when the page is drawn next (here nobody watches: only the rule is kept). */
    requestFrame() { C_(this).wanted = true; if (X.framesWanted?.size) framesTaken(); }
    getSettings() { const s = C_(this), c = s.canvasEl, out = { width: c.width, height: c.height }; if (s.rate !== null) out.frameRate = s.rate; return out; }
    clone() { const s = C_(this), t = newTrack({ ...s.info, state: s.state }); oSetProto(t, CanvasCaptureMediaStreamTrack.prototype); return t; }
  }
  idl(CanvasCaptureMediaStreamTrack);
  return (captureParts = { C: CanvasCaptureMediaStreamTrack, newTrack });
}
lazy('CanvasCaptureMediaStreamTrack', captureKit);
/** Films of canvases that wait for their first picture (a drawing or `requestFrame()` after the capture began). */
function framesTaken() { const l = [...X.framesWanted]; X.framesWanted.clear(); for (const f of l) addTimer(f, 0, false, []); }

function makeCanvasKit() {
/** Numbers of things kept by desen.rs are freed when nobody holds their object any more. */
const canvasRegistry = new win.FinalizationRegistry((n) => hCDrop(n));
const keptNumber = (o, n) => { canvasRegistry.register(o, n); return o; };
const allFinite = (a) => { for (let i = 0; i < a.length; i++) if (!Number.isFinite(a[i])) return false; return true; };
/** The first `n` arguments as numbers; null = one of them is not finite, and the call does nothing. */
function numbers(args, n, least = n) {
  if (args.length < least) few(least, args.length);
  const out = [];
  for (let i = 0; i < n; i++) out.push(i < args.length ? +args[i] : 0);
  return allFinite(out) ? out : null;
}
const double = (v) => { const n = +v; if (!Number.isFinite(n)) throw new TypeError('not a finite number'); return n; };
/** [EnforceRange] long / unsigned long */
function whole(v, low = -2147483648, high = 2147483647) { const n = Math.trunc(+v); if (!(n >= low && n <= high)) throw new TypeError('The number is not in the range'); return n + 0; }

// ---- DOMPoint, DOMMatrix

class DOMPointReadOnly {
  constructor(x = 0, y = 0, z = 0, w = 1) { brand(this, { point: new.target === DOMPointReadOnly ? 1 : 2, x: +x, y: +y, z: +z, w: +w }); }
  static fromPoint(p) { const d = dict(p); return new this(d.x, d.y, d.z, d.w); }
  get x() { return S(this).x; } get y() { return S(this).y; } get z() { return S(this).z; } get w() { return S(this).w; }
  matrixTransform(m) { const s = S(this); return throughMatrix(matrixFrom(m).m, s); }
  toJSON() { const { x, y, z, w } = this; return { x, y, z, w }; }
}
idl(DOMPointReadOnly);
class DOMPoint extends DOMPointReadOnly {
  get x() { return S(this).x; } set x(v) { S(this).x = +v; } get y() { return S(this).y; } set y(v) { S(this).y = +v; }
  get z() { return S(this).z; } set z(v) { S(this).z = +v; } get w() { return S(this).w; } set w(v) { S(this).w = +v; }
}
idl(DOMPoint);
const throughMatrix = (m, { x, y, z, w }) => new DOMPoint(m[0] * x + m[4] * y + m[8] * z + m[12] * w, m[1] * x + m[5] * y + m[9] * z + m[13] * w, m[2] * x + m[6] * y + m[10] * z + m[14] * w, m[3] * x + m[7] * y + m[11] * z + m[15] * w);

const pointFrom = (v) => { const d = dict(v), n = (x, or) => (x === undefined ? or : +x); return new DOMPoint(n(d.x, 0), n(d.y, 0), n(d.z, 0), n(d.w, 1)); };
class DOMQuad {
  constructor(p1 = undefined, p2 = undefined, p3 = undefined, p4 = undefined) { brand(this, { quad: [p1, p2, p3, p4].map(pointFrom) }); }
  static fromRect(r = undefined) { const d = dict(r), n = (v) => (v === undefined ? 0 : +v), [x, y, w, h] = [n(d.x), n(d.y), n(d.width), n(d.height)]; return new DOMQuad({ x, y }, { x: x + w, y }, { x: x + w, y: y + h }, { x, y: y + h }); }
  static fromQuad(q = undefined) { const d = dict(q); return new DOMQuad(d.p1, d.p2, d.p3, d.p4); }
  get p1() { return S(this).quad[0]; } get p2() { return S(this).quad[1]; } get p3() { return S(this).quad[2]; } get p4() { return S(this).quad[3]; }
  getBounds() { const q = S(this).quad, x = q.map((p) => p.x), y = q.map((p) => p.y), a = Math.min(...x), b = Math.min(...y); return new DOMRect(a, b, Math.max(...x) - a, Math.max(...y) - b); }
  toJSON() { const { p1, p2, p3, p4 } = this; return { p1, p2, p3, p4 }; }
}
idl(DOMQuad);

/** The sixteen numbers stand column after column: m11 m12 m13 m14 m21 … */
const unitMatrix = () => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
const flat = ([a, b, c, d, e, f]) => [a, b, 0, 0, c, d, 0, 0, 0, 0, 1, 0, e, f, 0, 1];
function product(a, b) {
  const out = [];
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) out.push(a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3]);
  return out;
}
function inverseOf(m) {
  // Gauss and Jordan, on the rows.
  const a = [0, 1, 2, 3].map((r) => [m[r], m[4 + r], m[8 + r], m[12 + r], ...[0, 1, 2, 3].map((c) => (c === r ? 1 : 0))]);
  for (let c = 0; c < 4; c++) {
    let p = c;
    for (let r = c + 1; r < 4; r++) if (Math.abs(a[r][c]) > Math.abs(a[p][c])) p = r;
    if (!(Math.abs(a[p][c]) > 0)) return null;
    [a[c], a[p]] = [a[p], a[c]];
    const k = a[c][c];
    for (let i = 0; i < 8; i++) a[c][i] /= k;
    for (let r = 0; r < 4; r++) if (r !== c) { const f = a[r][c]; if (f !== 0) for (let i = 0; i < 8; i++) a[r][i] -= f * a[c][i]; }
  }
  const out = [];
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) out.push(a[r][4 + c]);
  return out;
}
/** The text of `new DOMMatrix('…')`: the transforms of CSS, with px and angles. */
function matrixFromText(t) {
  let m = unitMatrix(), is2D = true;
  const text = asciiTrim(t);
  if (text === '' || lower(text) === 'none') return { m, is2D };
  const bad = () => fail('SyntaxError', 'The text is not a list of transforms'), re = /\s*([a-z0-9]+)\(([^()]*)\)\s*/iy;
  while (re.lastIndex < text.length) {
    const x = re.exec(text);
    if (!x) bad();
    const name = lower(x[1]), parts = x[2].split(',').map((p) => {
      // (`perspective(none)` bends nothing.)
      if (name === 'perspective' && lower(asciiTrim(p)) === 'none') return { v: Infinity, u: 'px' };
      const n = /^\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|deg|rad|grad|turn|in|cm|mm|pt|pc|q)?\s*$/i.exec(p);
      if (!n) bad();
      return { v: +n[1], u: lower(n[2] ?? '') };
    });
    const len = (i, or = 0) => { const p = parts[i]; if (p === undefined) return or; const k = { px: 1, in: 96, cm: 96 / 2.54, mm: 9.6 / 2.54, q: 2.4 / 2.54, pt: 4 / 3, pc: 16 }[p.u]; if (k === undefined && p.v !== 0) bad(); return p.v * (k ?? 1); };
    const num = (i, or) => { const p = parts[i]; if (p === undefined) return or; if (p.u !== '') bad(); return p.v; };
    const angle = (i) => { const p = parts[i]; if (p === undefined) return 0; const k = { deg: 1, rad: 180 / Math.PI, grad: 0.9, turn: 360 }[p.u]; if (k === undefined && p.v !== 0) bad(); return p.v * (k ?? 1); };
    const tan = (d) => Math.tan(d * Math.PI / 180), count = (...l) => { if (!l.includes(parts.length)) bad(); };
    let n;
    switch (name) {
      case 'matrix': count(6); n = flat(parts.map((_, i) => num(i))); break;
      case 'matrix3d': count(16); n = parts.map((_, i) => num(i)); is2D = false; break;
      case 'translate': count(1, 2); n = flat([1, 0, 0, 1, len(0), len(1)]); break;
      case 'translatex': count(1); n = flat([1, 0, 0, 1, len(0), 0]); break;
      case 'translatey': count(1); n = flat([1, 0, 0, 1, 0, len(0)]); break;
      case 'translatez': count(1); n = unitMatrix(); n[14] = len(0); is2D = false; break;
      case 'translate3d': count(3); n = unitMatrix(); n[12] = len(0); n[13] = len(1); n[14] = len(2); is2D = false; break;
      case 'scale': count(1, 2); n = flat([num(0), 0, 0, num(1, num(0)), 0, 0]); break;
      case 'scalex': count(1); n = flat([num(0), 0, 0, 1, 0, 0]); break;
      case 'scaley': count(1); n = flat([1, 0, 0, num(0), 0, 0]); break;
      case 'scalez': count(1); n = unitMatrix(); n[10] = num(0); is2D = false; break;
      case 'scale3d': count(3); n = unitMatrix(); n[0] = num(0); n[5] = num(1); n[10] = num(2); is2D = false; break;
      case 'rotate': count(1); n = aroundAxis(0, 0, 1, angle(0)); break;
      case 'rotatez': count(1); n = aroundAxis(0, 0, 1, angle(0)); is2D = false; break;
      case 'rotatex': count(1); n = aroundAxis(1, 0, 0, angle(0)); is2D = false; break;
      case 'rotatey': count(1); n = aroundAxis(0, 1, 0, angle(0)); is2D = false; break;
      case 'rotate3d': count(4); n = aroundAxis(num(0), num(1), num(2), angle(3)); is2D = false; break;
      case 'skew': count(1, 2); n = flat([1, tan(angle(1)), tan(angle(0)), 1, 0, 0]); break;
      case 'skewx': count(1); n = flat([1, 0, tan(angle(0)), 1, 0, 0]); break;
      case 'skewy': count(1); n = flat([1, tan(angle(0)), 0, 1, 0, 0]); break;
      case 'perspective': count(1); n = unitMatrix(); n[11] = len(0) > 0 && len(0) < Infinity ? -1 / len(0) : 0; is2D = false; break;
      default: bad();
    }
    m = product(m, n);
  }
  return { m, is2D };
}
function aroundAxis(x, y, z, degrees) {
  const l = Math.hypot(x, y, z);
  if (l === 0) return unitMatrix();
  x /= l; y /= l; z /= l;
  const turn = degrees % 360, a = turn * Math.PI / 180, quarter = turn % 90 === 0 ? ((turn / 90) % 4 + 4) % 4 : -1;
  const s = quarter < 0 ? Math.sin(a) : [0, 1, 0, -1][quarter], c = quarter < 0 ? Math.cos(a) : [1, 0, -1, 0][quarter], t = 1 - c;
  return [t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0, t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0, t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0, 0, 0, 0, 1];
}
const FLAT_NAMES = [['a', 'm11'], ['b', 'm12'], ['c', 'm21'], ['d', 'm22'], ['e', 'm41'], ['f', 'm42']], FLAT_PLACES = [0, 1, 4, 5, 12, 13];
/** "Create a DOMMatrix from a dictionary": its numbers; `only2d` = DOMMatrix2DInit. */
function matrixFrom(v, only2d = false) {
  if (v !== null && typeof v === 'object' && branded(v) && S(v).matrix) return S(v);
  const d = dict(v), m = unitMatrix();
  FLAT_NAMES.forEach(([short, long], i) => {
    const x = d[short], y = d[long];
    if (x !== undefined && y !== undefined && !Object.is(+x, +y) && !(+x === 0 && +y === 0)) throw new TypeError(`${short} and ${long} are not the same`);
    const n = y ?? x;
    if (n !== undefined) m[FLAT_PLACES[i]] = +n;
  });
  if (only2d) return { m, is2D: true };
  let is2D = true;
  for (let i = 0; i < 16; i++) {
    if (FLAT_PLACES.includes(i)) continue;
    const x = d[`m${(i >> 2) + 1}${(i & 3) + 1}`];
    if (x !== undefined) { m[i] = +x; if (m[i] !== (i % 5 === 0 ? 1 : 0)) is2D = false; }
  }
  if (d.is2D !== undefined) { if (d.is2D && !is2D) throw new TypeError('The matrix is not a flat one'); is2D = !!d.is2D; }
  return { m, is2D };
}
class DOMMatrixReadOnly {
  constructor(init = undefined) {
    let m = unitMatrix(), is2D = true;
    if (init !== undefined && init !== null && typeof init === 'object' && typeof init[Symbol.iterator] === 'function') {
      const l = Array.from(init, Number);
      if (l.length === 6) m = flat(l); else if (l.length === 16) { m = l; is2D = false; } else throw new TypeError('A matrix has 6 or 16 numbers');
    } else if (init !== undefined) { if (frame?.worker) throw new TypeError('A worker does not read CSS'); ({ m, is2D } = matrixFromText(str(init))); }
    brand(this, { matrix: true, changes: new.target !== DOMMatrixReadOnly, m, is2D });
  }
  static fromMatrix(v) { const { m, is2D } = matrixFrom(v), o = new this(); S(o).m = m.slice(); S(o).is2D = is2D; return o; }
  static fromFloat32Array(a) { if (!(a instanceof Float32Array)) throw new TypeError('not a Float32Array'); return new this(a); }
  static fromFloat64Array(a) { if (!(a instanceof Float64Array)) throw new TypeError('not a Float64Array'); return new this(a); }
  get is2D() { return S(this).is2D; }
  get isIdentity() { const u = unitMatrix(); return S(this).m.every((v, i) => v === u[i]); }
  translate(x = 0, y = 0, z = 0) { return copyMatrix(this).translateSelf(x, y, z); }
  scale(x = 1, y = undefined, z = 1, ox = 0, oy = 0, oz = 0) { return copyMatrix(this).scaleSelf(x, y, z, ox, oy, oz); }
  scaleNonUniform(x = 1, y = 1) { return copyMatrix(this).scaleSelf(x, y); }
  scale3d(k = 1, ox = 0, oy = 0, oz = 0) { return copyMatrix(this).scale3dSelf(k, ox, oy, oz); }
  rotate(x = 0, y = undefined, z = undefined) { return copyMatrix(this).rotateSelf(x, y, z); }
  rotateFromVector(x = 0, y = 0) { return copyMatrix(this).rotateFromVectorSelf(x, y); }
  rotateAxisAngle(x = 0, y = 0, z = 0, a = 0) { return copyMatrix(this).rotateAxisAngleSelf(x, y, z, a); }
  skewX(a = 0) { return copyMatrix(this).skewXSelf(a); }
  skewY(a = 0) { return copyMatrix(this).skewYSelf(a); }
  multiply(o = undefined) { return copyMatrix(this).multiplySelf(o); }
  flipX() { const o = copyMatrix(this), { m } = S(o); for (let i = 0; i < 4; i++) m[i] = -m[i]; return o; }
  flipY() { const o = copyMatrix(this), { m } = S(o); for (let i = 4; i < 8; i++) m[i] = -m[i]; return o; }
  inverse() { return copyMatrix(this).invertSelf(); }
  transformPoint(p = undefined) { const d = dict(p), n = (v, or) => (v === undefined ? or : +v); return throughMatrix(S(this).m, { x: n(d.x, 0), y: n(d.y, 0), z: n(d.z, 0), w: n(d.w, 1) }); }
  toFloat32Array() { return new Float32Array(S(this).m); }
  toFloat64Array() { return new Float64Array(S(this).m); }
  toString() {
    const { m, is2D } = S(this);
    if (!allFinite(m)) fail('InvalidStateError', 'The matrix has numbers that cannot be written');
    return is2D ? `matrix(${FLAT_PLACES.map((i) => m[i]).join(', ')})` : `matrix3d(${m.join(', ')})`;
  }
  toJSON() { const o = {}; for (const [k] of FLAT_NAMES) o[k] = this[k]; for (let i = 0; i < 16; i++) { const k = `m${(i >> 2) + 1}${(i & 3) + 1}`; o[k] = this[k]; } o.is2D = this.is2D; o.isIdentity = this.isIdentity; return o; }
}
class DOMMatrix extends DOMMatrixReadOnly {
  translateSelf(x = 0, y = 0, z = 0) { const s = S(this), n = unitMatrix(); n[12] = +x; n[13] = +y; n[14] = +z; s.m = product(s.m, n); if (+z !== 0) s.is2D = false; return this; }
  scaleSelf(x = 1, y = undefined, z = 1, ox = 0, oy = 0, oz = 0) {
    const s = S(this), n = unitMatrix();
    n[0] = +x; n[5] = y === undefined ? +x : +y; n[10] = +z;
    this.translateSelf(ox, oy, oz); s.m = product(s.m, n);
    if (+z !== 1) s.is2D = false;
    return this.translateSelf(-ox, -oy, -oz);
  }
  scale3dSelf(k = 1, ox = 0, oy = 0, oz = 0) { return this.scaleSelf(k, k, k, ox, oy, oz); }
  rotateSelf(x = 0, y = undefined, z = undefined) {
    const s = S(this);
    let a = +x, b = y === undefined ? undefined : +y, c = z === undefined ? undefined : +z;
    if (b === undefined && c === undefined) { c = a; a = 0; b = 0; }
    b ??= 0; c ??= 0;
    if (a !== 0 || b !== 0) s.is2D = false;
    if (c !== 0) s.m = product(s.m, aroundAxis(0, 0, 1, c));
    if (b !== 0) s.m = product(s.m, aroundAxis(0, 1, 0, b));
    if (a !== 0) s.m = product(s.m, aroundAxis(1, 0, 0, a));
    return this;
  }
  rotateFromVectorSelf(x = 0, y = 0) { const s = S(this); s.m = product(s.m, aroundAxis(0, 0, 1, +x === 0 && +y === 0 ? 0 : Math.atan2(+y, +x) * 180 / Math.PI)); return this; }
  rotateAxisAngleSelf(x = 0, y = 0, z = 0, a = 0) { const s = S(this); s.m = product(s.m, aroundAxis(+x, +y, +z, +a)); if (+x !== 0 || +y !== 0) s.is2D = false; return this; }
  skewXSelf(a = 0) { const s = S(this); s.m = product(s.m, flat([1, 0, Math.tan(+a * Math.PI / 180), 1, 0, 0])); return this; }
  skewYSelf(a = 0) { const s = S(this); s.m = product(s.m, flat([1, Math.tan(+a * Math.PI / 180), 0, 1, 0, 0])); return this; }
  multiplySelf(o = undefined) { const s = S(this), n = matrixFrom(o); s.m = product(s.m, n.m); if (!n.is2D) s.is2D = false; return this; }
  preMultiplySelf(o = undefined) { const s = S(this), n = matrixFrom(o); s.m = product(n.m, s.m); if (!n.is2D) s.is2D = false; return this; }
  invertSelf() { const s = S(this), n = allFinite(s.m) ? inverseOf(s.m) : null; if (n === null) { s.m = Array(16).fill(NaN); s.is2D = false; } else s.m = n; return this; }
  setMatrixValue(t) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); Object.assign(s, matrixFromText(str(t))); return this; }
}
for (let i = 0; i < 16; i++) {
  const k = `m${(i >> 2) + 1}${(i & 3) + 1}`, short = FLAT_NAMES[FLAT_PLACES.indexOf(i)]?.[0];
  for (const n of short ? [k, short] : [k]) {
    const x = { get [n]() { return S(this).m[i]; }, set [n](v) { const s = S(this); s.m[i] = +v; if (!short && s.m[i] !== (i % 5 === 0 ? 1 : 0)) s.is2D = false; } }, d = oGetDesc(x, n);
    oDefine(DOMMatrixReadOnly.prototype, n, { get: d.get, enumerable: true, configurable: true });
    oDefine(DOMMatrix.prototype, n, { ...d, enumerable: true, configurable: true });
  }
}
if (frame?.worker) { delete DOMMatrixReadOnly.prototype.toString; delete DOMMatrix.prototype.setMatrixValue; }
idl(DOMMatrixReadOnly);
idl(DOMMatrix);
if (!frame?.worker) oDefine(win, 'WebKitCSSMatrix', { value: DOMMatrix, writable: true, configurable: true });
const copyMatrix = (o) => DOMMatrix.fromMatrix(o);

// ---- ImageData, ImageBitmap

class ImageData {
  constructor(a, b, c = undefined, d = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    let data, w, h, options;
    if (a instanceof Uint8ClampedArray || a instanceof win.Float16Array) {
      data = a; w = b >>> 0; options = dict(d);
      const n = data.length;
      if (n === 0 || n % 4 !== 0) fail('InvalidStateError', 'The length of the data is not a multiple of 4');
      if (w === 0 || (n / 4) % w !== 0) fail('IndexSizeError', 'The length of the data is not a multiple of the width');
      h = n / 4 / w;
      if (c !== undefined && c >>> 0 !== h) fail('IndexSizeError', 'The height does not fit the data');
    } else {
      w = a >>> 0; h = b >>> 0; options = dict(c);
      if (w === 0 || h === 0) fail('IndexSizeError', `The source ${w === 0 ? 'width' : 'height'} is 0.`);
      if (w * h > 1 << 26) throw new RangeError('The picture is too large');
      data = oneOf(options.pixelFormat, ['rgba-unorm8', 'rgba-float16'], 'rgba-unorm8') === 'rgba-unorm8' ? new Uint8ClampedArray(w * h * 4) : new win.Float16Array(w * h * 4);
    }
    brand(this, imageDataState(w, h, data, options));
  }
  get width() { return S(this).w; } get height() { return S(this).h; } get data() { return S(this).data; } get colorSpace() { return S(this).space; }
  get pixelFormat() { return S(this).data instanceof Uint8ClampedArray ? 'rgba-unorm8' : 'rgba-float16'; }
}
idl(ImageData);
const COLOR_SPACES = ['srgb', 'display-p3', 'srgb-linear', 'display-p3-linear'];
function oneOf(v, list, or) { if (v === undefined) return or; const t = str(v); if (!list.includes(t)) throw new TypeError(`'${t}' is not one of: ${list.join(', ')}`); return t; }
function imageDataState(w, h, data, options) {
  const space = oneOf(options.colorSpace, COLOR_SPACES, 'srgb');
  return { imageData: true, w, h, data, space };
}
const newImageData = (w, h, data, space = 'srgb') => brand(oCreate(ImageData.prototype), { imageData: true, w, h, data, space });

class ImageBitmap {
  constructor() { illegal(); }
  get width() { return S(this).w; } get height() { return S(this).h; }
  close() { const s = S(this); s.w = s.h = 0; s.picture = null; }
}
idl(ImageBitmap);
const newBitmap = (number, w, h, tainted = false) => brand(oCreate(ImageBitmap.prototype), { bitmap: true, w, h, tainted, picture: keptNumber({ number }, number) });
function bitmapOptions(v) {
  const d = dict(v), side = (n) => { if (n === undefined) return undefined; const x = whole(n, 0, 4294967295); if (x === 0) fail('InvalidStateError', 'The new size is zero'); return x; };
  const turn = oneOf(d.imageOrientation, ['from-image', 'flipY', 'none'], 'from-image');
  oneOf(d.premultiplyAlpha, ['none', 'premultiply', 'default'], 'default'); oneOf(d.colorSpaceConversion, ['none', 'default'], 'default');
  return { w: side(d.resizeWidth), h: side(d.resizeHeight), flip: turn === 'flipY', quality: oneOf(d.resizeQuality, ['pixelated', 'low', 'medium', 'high'], 'low') };
}
async function makeBitmap(source, rect, options) {
  const o = bitmapOptions(options);
  if (rect && (rect[2] === 0 || rect[3] === 0)) throw new RangeError('The rectangle has no size');
  let p;
  const s = branded(source) ? S(source) : null;
  if (s?.blob) {
    const n = hCDecode(s.type, s.bytes.slice().buffer);
    if (n === null) fail('InvalidStateError', 'The source image could not be decoded.');
    p = { picture: keptNumber({ number: n[0] }, n[0]), w: n[1], h: n[2], tainted: false };
  } else if (s?.imageData) {
    if (s.data.buffer.detached) fail('InvalidStateError', 'The data is gone');
    const n = hCPicture(s.w, s.h, bytesOf(s.data));
    p = { picture: keptNumber({ number: n }, n), w: s.w, h: s.h, tainted: false };
  } else {
    p = sourceOf(source);
    if (p === null || p.w === 0 || p.h === 0) fail('InvalidStateError', 'The picture is not here');
  }
  let [x, y, w, h] = rect ?? [0, 0, p.w, p.h];
  if (w < 0) { x += w; w = -w; }
  if (h < 0) { y += h; h = -h; }
  const tw = o.w ?? (o.h === undefined ? w : Math.max(1, Math.ceil(w * o.h / h))), th = o.h ?? (o.w === undefined ? h : Math.max(1, Math.ceil(h * o.w / w)));
  // Drawn on a canvas of its own, which then gives its pixels.
  const c = hCNew(tw, th, false);
  if (o.quality === 'pixelated') hCSet(c, 7, 0);
  hCMatrix(c, tw / w, 0, 0, (o.flip ? -1 : 1) * th / h, 0, o.flip ? th : 0);
  hCDraw(c, sourceNumber(p), 0, 0, p.w, p.h, -x, -y, p.w, p.h);
  const n = hCSnap(c, 0, 0, tw, th);
  hCDrop(c);
  return newBitmap(n, tw, th, p.tainted);
}
bitmapFrom = function (image, a = undefined, b = undefined, w = undefined, h = undefined, options = undefined) {
  if (arguments.length < 1) return Promise.reject(new TypeError('1 argument required'));
  try {
    if (arguments.length === 3 || arguments.length === 4) throw new TypeError('A rectangle has four numbers');
    const rect = arguments.length >= 5 ? [whole(a), whole(b), whole(w), whole(h)] : null;
    if (!isSource(image) && !(branded(image) && (S(image).blob || S(image).imageData))) throw new TypeError('The argument is not a picture');
    return makeBitmap(image, rect, rect ? options : a);
  } catch (x) { return Promise.reject(x); }
};

// ---- what can be drawn

const bytesOf = (a) => { if (a instanceof Uint8ClampedArray) return a.byteOffset === 0 && a.byteLength === a.buffer.byteLength && !(a.buffer instanceof win.SharedArrayBuffer) ? a.buffer : a.slice().buffer; return Uint8ClampedArray.from(a, (v) => v * 255).buffer; };
const isCanvasElement = (s) => s.k === ELEMENT && s.local === 'canvas' && s.ns === HTML;
function isSource(v) {
  if (!branded(v)) return false;
  const s = S(v);
  return !!s.bitmap || !!s.offscreen || !!s.videoFrame || (s.k === ELEMENT && ((s.ns === HTML && ['img', 'canvas', 'video'].includes(s.local)) || (s.ns === SVG && s.local === 'image')));
}
/** "Check the usability of the image argument": { picture or canvas, w, h, tainted }, or null when there is nothing to draw yet. */
function sourceOf(v) {
  const s = S(v);
  if (s.bitmap) { if (s.picture === null) fail('InvalidStateError', 'The bitmap is closed'); return s; }
  if (s.videoFrame) return frameKit().pictureOf(s);
  if (s.offscreen || isCanvasElement(s)) {
    const [w, h] = canvasSize(s);
    if (s.detached) fail('InvalidStateError', 'The canvas was given away');
    if (w === 0 || h === 0) fail('InvalidStateError', 'The canvas has no size');
    return { canvas: drawingOf(s), w, h, tainted: !!s.drawing?.tainted };
  }
  // A film we play ourselves: the frame it shows now (one the page engine plays, it draws itself: nothing here).
  if (s.local === 'video' && s.ns === HTML) { const p = s.media && X.ownPicture(s.media); return p ? { picture: p.picture, w: p.w, h: p.h, tainted: !!s.media.foreign } : null; }
  if (s.local === 'img' || s.local === 'image') {
    const im = s.image;
    if (!im || !im.done) return null;
    if (im.broken) fail('InvalidStateError', 'The picture is broken');
    if (im.w === 0 || im.h === 0) return null;
    if (im.picture === undefined) { const n = hCNode(s.id); im.picture = n === null ? null : keptNumber({ number: n }, n); }
    return im.picture === null ? null : { picture: im.picture, w: im.w, h: im.h, tainted: !!im.foreign };
  }
  return null;
}
const sourceNumber = (p) => p.canvas ?? p.picture.number;

// ---- gradients, patterns, paths

class CanvasGradient {
  constructor() { illegal(); }
  addColorStop(offset, color) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this), o = double(offset), t = str(color);
    if (o < 0 || o > 1) fail('IndexSizeError', 'The offset is not between 0 and 1');
    const c = hCColor(t, 0, 0, 0, 1);
    if (c === null) fail('SyntaxError', `'${t}' is not a colour`);
    let i = s.stops.length;
    while (i > 0 && s.stops[i - 1][0] > o) i--;
    s.stops.splice(i, 0, [o, c[0], c[1], c[2], c[3]]);
    s.version++;
  }
}
idl(CanvasGradient);
const newGradient = (kind, parts) => brand(oCreate(CanvasGradient.prototype), { kind, parts, stops: [], version: 0 });
class CanvasPattern {
  constructor() { illegal(); }
  setTransform(m = undefined) { const s = S(this), n = matrixFrom(m, true).m, f = FLAT_PLACES.map((i) => n[i]); s.m = f; s.version++; }
}
idl(CanvasPattern);
/** A path as scripts make it, also the one of a context: `s` has the number of the path or of the canvas. */
const PATHS = {
  closePath() { hCPath(pathNumber(this), 4); },
  moveTo(x, y) { const n = numbers(arguments, 2); if (n) hCPath(pathNumber(this), 0, ...n); },
  lineTo(x, y) { const n = numbers(arguments, 2); if (n) hCPath(pathNumber(this), 1, ...n); },
  quadraticCurveTo(cpx, cpy, x, y) { const n = numbers(arguments, 4); if (n) hCPath(pathNumber(this), 2, ...n); },
  bezierCurveTo(cp1x, cp1y, cp2x, cp2y, x, y) { const n = numbers(arguments, 6); if (n) hCPath(pathNumber(this), 3, ...n); },
  arcTo(x1, y1, x2, y2, radius) { const n = numbers(arguments, 5); if (!n) return; if (n[4] < 0) fail('IndexSizeError', `The radius provided (${n[4]}) is negative.`); hCPath(pathNumber(this), 8, ...n); },
  rect(x, y, w, h) { const n = numbers(arguments, 4); if (n) hCPath(pathNumber(this), 5, ...n); },
  roundRect(x, y, w, h, radii = 0) {
    const n = numbers(arguments, 4);
    const list = radii !== null && typeof radii === 'object' && typeof radii[Symbol.iterator] === 'function' ? Array.from(radii) : [radii];
    const r = list.map((v) => { if (v !== null && typeof v === 'object') { const d = dict(v); return [d.x === undefined ? 0 : +d.x, d.y === undefined ? 0 : +d.y]; } return [+v, +v]; });
    if (!n) return;
    if (r.length < 1 || r.length > 4) throw new RangeError('There are one to four radii');
    if (!r.every(allFinite)) return;
    if (r.some((v) => v[0] < 0 || v[1] < 0)) throw new RangeError('A radius is negative');
    const [a, b = a, c = a, d = b] = r;
    hCPath(pathNumber(this), 6, ...n, ...a, ...b, ...c, ...d);
  },
  arc(x, y, radius, startAngle, endAngle, counterclockwise = false) {
    const n = numbers(arguments, 5);
    if (!n) return;
    if (n[2] < 0) fail('IndexSizeError', `The radius provided (${n[2]}) is negative.`);
    hCPath(pathNumber(this), 7, n[0], n[1], n[2], n[2], 0, n[3], n[4], counterclockwise ? 1 : 0);
  },
  ellipse(x, y, radiusX, radiusY, rotation, startAngle, endAngle, counterclockwise = false) {
    const n = numbers(arguments, 7);
    if (!n) return;
    if (n[2] < 0 || n[3] < 0) fail('IndexSizeError', 'The radius is negative');
    hCPath(pathNumber(this), 7, ...n, counterclockwise ? 1 : 0);
  },
};
const pathNumber = (o) => { const s = S(o); if (s.path2d) return s.number; if (!s.context2d) throw new TypeError('Illegal invocation'); return s.number; };
class Path2D {
  constructor(path = undefined) {
    const n = hCPath(0, 11);
    brand(this, { path2d: true, number: n });
    keptNumber(S(this), n);
    if (path !== undefined) { if (branded(path) && S(path).path2d) hCPath(n, 9, S(path).number, 1, 0, 0, 1, 0, 0); else hCPath(n, 12, str(path)); }
  }
  addPath(path, transform = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    if (!branded(path) || !S(path).path2d) throw new TypeError('not a Path2D');
    const m = matrixFrom(transform, true).m, f = FLAT_PLACES.map((i) => m[i]);
    if (allFinite(f)) hCPath(S(this).number, 9, S(path).number, ...f);
  }
}
mixin([Path2D], PATHS);
idl(Path2D);
class TextMetrics { constructor() { illegal(); } }
for (const k of ['width', 'actualBoundingBoxLeft', 'actualBoundingBoxRight', 'fontBoundingBoxAscent', 'fontBoundingBoxDescent', 'actualBoundingBoxAscent', 'actualBoundingBoxDescent', 'emHeightAscent', 'emHeightDescent', 'hangingBaseline', 'alphabeticBaseline', 'ideographicBaseline']) {
  oDefine(TextMetrics.prototype, k, { ...oGetDesc({ get [k]() { return S(this)[k]; } }, k), enumerable: true, configurable: true });
}
idl(TextMetrics);

// ---- the context

const MODES = ['source-over', 'source-in', 'source-out', 'source-atop', 'destination-over', 'destination-in', 'destination-out', 'destination-atop', 'lighter', 'copy', 'xor', 'multiply', 'screen', 'overlay', 'darken', 'lighten', 'color-dodge', 'color-burn',
  'hard-light', 'soft-light', 'difference', 'exclusion', 'hue', 'saturation', 'color', 'luminosity', 'clear'];
const CAPS = ['butt', 'round', 'square'], JOINS = ['miter', 'round', 'bevel'];
const firstState = () => ({
  m: [1, 0, 0, 1, 0, 0], fill: '#000000', stroke: '#000000', fillSent: 0, strokeSent: 0, globalAlpha: 1, mode: 0, lineWidth: 1, cap: 0, join: 0, miterLimit: 10, dash: [], lineDashOffset: 0, shadowColor: 'rgba(0, 0, 0, 0)', shade: [0, 0, 0, 0], shadowOffsetX: 0, shadowOffsetY: 0, shadowBlur: 0,
  smooth: true, quality: 'low', font: null, textAlign: 'start', textBaseline: 'alphabetic', direction: 'inherit', letterSpacing: '0px', wordSpacing: '0px', fontKerning: 'auto', fontStretch: 'normal', fontVariantCaps: 'normal', textRendering: 'auto', lang: 'inherit', filter: 'none',
});
const C = (o) => { const s = S(o); if (!s.context2d) throw new TypeError('Illegal invocation'); return s; };
/** The size of a canvas: an element (its state) or an OffscreenCanvas. */
const canvasSize = (s) => (s.offscreen ? [s.w, s.h] : [s.self.width, s.self.height]);
/** The number of its pixels; one nobody has drawn on gets them now. */
function drawingOf(s) {
  if (s.drawing) return s.drawing.number;
  if (s.blank === undefined) { const [w, h] = canvasSize(s); s.blank = hCNew(w, h, false); keptNumber(s.blankHolder = {}, s.blank); }
  return s.blank;
}
function newContext(Class, s, options) {
  const [w, h] = canvasSize(s), opaque = options.alpha !== undefined && !options.alpha, number = hCNew(w, h, opaque);
  const d = { context2d: true, canvas: s, number, now: firstState(), stack: [], tainted: false, opaque, often: !!options.willReadFrequently, hurry: !!options.desynchronized, space: options.space, type: options.type };
  keptNumber(d, number);
  s.drawing = d;
  if (s.k === ELEMENT) hCShow(number, s.id);
  return brand(oCreate(Class.prototype), d);
}
/** Its size was set: empty pixels, and the context as at the beginning. */
function resetDrawing(s) {
  if (s.blank !== undefined) { s.blank = undefined; s.blankHolder = undefined; }
  if (!s.drawing) return;
  const [w, h] = canvasSize(s);
  hCReset(s.drawing.number, w, h);
  Object.assign(s.drawing, { now: firstState(), stack: [], tainted: false });
}
/** The colour of the element, for `currentcolor`. */
function currentColor(s) {
  const el = s.canvas;
  if (el.k !== ELEMENT || !connected(el)) return [0, 0, 0, 1];
  return hCColor(getComputedStyle(el.self).color || '#000', 0, 0, 0, 1)?.slice(0, 4) ?? [0, 0, 0, 1];
}
const colorOf = (s, t) => (/currentcolor/i.test(t) ? hCColor(t, ...currentColor(s)) : hCColor(t, 0, 0, 0, 1));
/** Sends a gradient or a pattern that has changed since it was last used. */
function freshPaint(s, stroke) {
  const { now } = s, p = stroke ? now.stroke : now.fill;
  if (typeof p === 'string') return;
  const x = S(p), sent = stroke ? now.strokeSent : now.fillSent;
  if (sent === x.version) return;
  if (stroke) now.strokeSent = x.version; else now.fillSent = x.version;
  if (x.kind === 4) hCPaint(s.number, stroke, 4, x.picture.number, x.across, x.down, ...x.m); else hCPaint(s.number, stroke, x.kind, ...x.parts, ...x.stops.flat());
}
function setPaint(s, stroke, v) {
  const { now } = s;
  if (typeof v === 'object' && v !== null && branded(v)) {
    const x = S(v);
    if (x.stops || x.picture && x.kind === 4) {
      if (stroke) { now.stroke = v; now.strokeSent = -1; } else { now.fill = v; now.fillSent = -1; }
      if (x.tainted) s.tainted = true;
      return;
    }
  }
  const c = colorOf(s, str(v));
  if (c === null) return;
  if (stroke) now.stroke = c[4]; else now.fill = c[4];
  hCPaint(s.number, stroke, 0, c[0], c[1], c[2], c[3]);
}
const sendShadow = ({ number, now }) => hCShadow(number, ...now.shade, now.shadowOffsetX, now.shadowOffsetY, now.shadowBlur);
function setMatrix(s, m) { s.now.m = m; hCMatrix(s.number, ...m); }
const flatProduct = (m, n) => [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1], m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3], m[0] * n[4] + m[2] * n[5] + m[4], m[1] * n[4] + m[3] * n[5] + m[5]];
/** The drawing was work for the processor: the script pays for it. */
const paid = (work) => { if (X.framesWanted?.size) framesTaken(); if (work > 4096) charge(work >> 5); };
/** (path or rule, rule) → [number of the path or null, even?] */
function pathAndRule(a, b, n) {
  let path = null;
  if (typeof a === 'object' && a !== null) { if (!branded(a) || !S(a).path2d) throw new TypeError('not a Path2D'); path = S(a).number; } else { if (n > 1 && a !== undefined && b !== undefined) throw new TypeError('not a Path2D'); b = a; }
  const r = b === undefined ? 'nonzero' : str(b);
  if (r !== 'nonzero' && r !== 'evenodd') throw new TypeError(`'${r}' is not a fill rule`);
  return [path, r === 'evenodd'];
}
const numberMember = (k, fine, send) => oGetDesc({ get [k]() { return C(this).now[k]; }, set [k](v) { const s = C(this), n = +v; if (Number.isFinite(n) && fine(n)) { s.now[k] = n; send(s, n); } } }, k);
const wordMember = (k, words) => oGetDesc({ get [k]() { return C(this).now[k]; }, set [k](v) { const s = C(this), t = str(v); if (words.includes(t)) s.now[k] = t; } }, k);
const lengthMember = (k) => oGetDesc({ get [k]() { return C(this).now[k]; }, set [k](v) { const s = C(this), t = lower(asciiTrim(str(v))), m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|em|rem|pt|pc|in|cm|mm|q|ex|ch|vw|vh)$/.exec(t); if (m) s.now[k] = `${+m[1]}${m[2]}`; } }, k);
const CONTEXT = {
  // state
  save() { const s = C(this); s.stack.push({ ...s.now }); hCSave(s.number); },
  restore() { const s = C(this); if (s.stack.length > 0) { s.now = s.stack.pop(); hCRestore(s.number); } },
  reset() { const s = C(this), [w, h] = canvasSize(s.canvas); hCReset(s.number, w, h); s.now = firstState(); s.stack = []; s.tainted = false; },
  isContextLost() { C(this); return false; },
  getContextAttributes() { const s = C(this); return { alpha: !s.opaque, colorSpace: s.space, colorType: s.type, desynchronized: s.hurry, willReadFrequently: s.often }; },
  // transformations
  scale(x, y) { const s = C(this), n = numbers(arguments, 2); if (n) setMatrix(s, flatProduct(s.now.m, [n[0], 0, 0, n[1], 0, 0])); },
  rotate(angle) { const s = C(this), n = numbers(arguments, 1); if (n) { const a = Math.sin(n[0]), b = Math.cos(n[0]); setMatrix(s, flatProduct(s.now.m, [b, a, -a, b, 0, 0])); } },
  translate(x, y) { const s = C(this), n = numbers(arguments, 2); if (n) setMatrix(s, flatProduct(s.now.m, [1, 0, 0, 1, n[0], n[1]])); },
  transform(a, b, c, d, e, f) { const s = C(this), n = numbers(arguments, 6); if (n) setMatrix(s, flatProduct(s.now.m, n)); },
  getTransform() { const s = C(this); return new DOMMatrix(s.now.m); },
  setTransform(a = undefined, b, c, d, e, f) {
    const s = C(this);
    if (arguments.length > 1 || (a !== undefined && typeof a !== 'object')) { const n = numbers(arguments, 6); if (n) setMatrix(s, n); return; }
    const m = matrixFrom(a, true).m, n = FLAT_PLACES.map((i) => m[i]);
    if (allFinite(n)) setMatrix(s, n);
  },
  resetTransform() { setMatrix(C(this), [1, 0, 0, 1, 0, 0]); },
  // compositing
  globalAlpha: numberMember('globalAlpha', (n) => n >= 0 && n <= 1, (s, n) => hCSet(s.number, 0, n)),
  get globalCompositeOperation() { return MODES[C(this).now.mode]; },
  set globalCompositeOperation(v) { const s = C(this), i = MODES.indexOf(str(v)); if (i >= 0) { s.now.mode = i; hCSet(s.number, 1, i); } },
  get imageSmoothingEnabled() { return C(this).now.smooth; }, set imageSmoothingEnabled(v) { const s = C(this); s.now.smooth = !!v; hCSet(s.number, 7, v ? 1 : 0); },
  get imageSmoothingQuality() { return C(this).now.quality; }, set imageSmoothingQuality(v) { const s = C(this), t = str(v); if (['low', 'medium', 'high'].includes(t)) s.now.quality = t; },
  // colours and styles
  get fillStyle() { return C(this).now.fill; }, set fillStyle(v) { setPaint(C(this), false, v); },
  get strokeStyle() { return C(this).now.stroke; }, set strokeStyle(v) { setPaint(C(this), true, v); },
  createLinearGradient(x0, y0, x1, y1) { C(this); if (arguments.length < 4) few(4, arguments.length); return newGradient(1, [double(x0), double(y0), double(x1), double(y1)]); },
  createRadialGradient(x0, y0, r0, x1, y1, r1) {
    C(this);
    if (arguments.length < 6) few(6, arguments.length);
    const n = [x0, y0, r0, x1, y1, r1].map(double);
    if (n[2] < 0 || n[5] < 0) fail('IndexSizeError', 'A radius is negative');
    return newGradient(2, n);
  },
  createConicGradient(startAngle, x, y) { C(this); if (arguments.length < 3) few(3, arguments.length); return newGradient(3, [double(startAngle), double(x), double(y)]); },
  createPattern(image, repetition) {
    C(this);
    if (arguments.length < 2) few(2, arguments.length);
    if (!isSource(image)) throw new TypeError('not a picture');
    const r = strNullEmpty(repetition), kinds = { '': [0, 0], repeat: [0, 0], 'repeat-x': [0, 1], 'repeat-y': [1, 0], 'no-repeat': [1, 1] };
    if (!Object.hasOwn(kinds, r)) { sourceOf(image); fail('SyntaxError', `'${r}' is not a repetition`); }
    const p = sourceOf(image);
    if (p === null) return null;
    let { picture } = p;
    if (!picture) { const n = hCSnap(p.canvas, 0, 0, p.w, p.h); picture = keptNumber({ number: n }, n); }
    return brand(oCreate(CanvasPattern.prototype), { kind: 4, picture, across: kinds[r][0], down: kinds[r][1], m: [1, 0, 0, 1, 0, 0], tainted: p.tainted, version: 0 });
  },
  // shadows
  shadowOffsetX: numberMember('shadowOffsetX', () => true, sendShadow), shadowOffsetY: numberMember('shadowOffsetY', () => true, sendShadow), shadowBlur: numberMember('shadowBlur', (n) => n >= 0, sendShadow),
  get shadowColor() { return C(this).now.shadowColor; }, set shadowColor(v) { const s = C(this), c = colorOf(s, str(v)); if (c) { s.now.shadowColor = c[4]; s.now.shade = c.slice(0, 4); sendShadow(s); } },
  get filter() { return C(this).now.filter; }, set filter(v) { const s = C(this), t = str(v), l = parseFilter(s, t); if (l !== null) { s.now.filter = l.length === 0 ? 'none' : t; hCFilter(s.number, ...l.flat()); } },
  // rectangles and paths
  clearRect(x, y, w, h) { const s = C(this), n = numbers(arguments, 4); if (n) paid(hCRect(s.number, 0, ...n)); },
  fillRect(x, y, w, h) { const s = C(this), n = numbers(arguments, 4); if (n) { freshPaint(s, false); paid(hCRect(s.number, 1, ...n)); } },
  strokeRect(x, y, w, h) { const s = C(this), n = numbers(arguments, 4); if (n) { freshPaint(s, true); paid(hCRect(s.number, 2, ...n)); } },
  beginPath() { hCPath(C(this).number, 10); },
  fill(path = undefined, rule = undefined) { const s = C(this), [p, even] = pathAndRule(path, rule, arguments.length); freshPaint(s, false); paid(hCFill(s.number, even, p)); },
  stroke(path = undefined) { const s = C(this); if (path !== undefined && (!branded(path) || !S(path).path2d)) throw new TypeError('not a Path2D'); freshPaint(s, true); paid(hCStroke(s.number, path === undefined ? null : S(path).number)); },
  clip(path = undefined, rule = undefined) { const s = C(this), [p, even] = pathAndRule(path, rule, arguments.length); paid(hCClip(s.number, even, p)); },
  isPointInPath(a, b, c = undefined, d = undefined) {
    const s = C(this), own = typeof a === 'object' && a !== null;
    if (arguments.length < (own ? 3 : 2)) few(own ? 3 : 2, arguments.length);
    const [p, even] = pathAndRule(own ? a : undefined, own ? d : c, 1), x = +(own ? b : a), y = +(own ? c : b), r = own ? d : c;
    if (r !== undefined && !['nonzero', 'evenodd'].includes(str(r))) throw new TypeError('not a fill rule');
    return Number.isFinite(x) && Number.isFinite(y) && hCHit(s.number, false, x, y, r !== undefined && str(r) === 'evenodd', p);
  },
  isPointInStroke(a, b, c = undefined) {
    const s = C(this), own = typeof a === 'object' && a !== null;
    if (arguments.length < (own ? 3 : 2)) few(own ? 3 : 2, arguments.length);
    const [p] = pathAndRule(own ? a : undefined, undefined, 1), x = +(own ? b : a), y = +(own ? c : b);
    return Number.isFinite(x) && Number.isFinite(y) && hCHit(s.number, true, x, y, false, p);
  },
  drawFocusIfNeeded(a, b = undefined) {
    const s = C(this), el = arguments.length > 1 ? b : a;
    if (arguments.length < 1) few(1, arguments.length);
    if (arguments.length > 1 && (!branded(a) || !S(a).path2d)) throw new TypeError('not a Path2D');
    if (!branded(el) || S(el).k !== ELEMENT) throw new TypeError('not an element');
    const e = S(el);
    if (docState(e).active !== e || !s.canvas.self.contains(el)) return;
    // A ring in the colour of the system, whatever the styles are.
    hCSave(s.number);
    hCPaint(s.number, true, 0, 0.1, 0.45, 0.9, 1); hCSet(s.number, 0, 1); hCSet(s.number, 1, 0); hCSet(s.number, 2, 2); hCDash(s.number); hCShadow(s.number, 0, 0, 0, 0, 0, 0, 0);
    paid(hCStroke(s.number, arguments.length > 1 ? S(a).number : null));
    hCRestore(s.number);
  },
  // lines
  lineWidth: numberMember('lineWidth', (n) => n > 0, (s, n) => hCSet(s.number, 2, n)), miterLimit: numberMember('miterLimit', (n) => n > 0, (s, n) => hCSet(s.number, 5, n)), lineDashOffset: numberMember('lineDashOffset', () => true, (s, n) => hCSet(s.number, 6, n)),
  get lineCap() { return CAPS[C(this).now.cap]; }, set lineCap(v) { const s = C(this), i = CAPS.indexOf(str(v)); if (i >= 0) { s.now.cap = i; hCSet(s.number, 3, i); } },
  get lineJoin() { return JOINS[C(this).now.join]; }, set lineJoin(v) { const s = C(this), i = JOINS.indexOf(str(v)); if (i >= 0) { s.now.join = i; hCSet(s.number, 4, i); } },
  setLineDash(segments) {
    const s = C(this);
    if (arguments.length < 1) few(1, arguments.length);
    if (typeof segments !== 'object' || segments === null) throw new TypeError('not a sequence');
    const l = Array.from(segments, Number);
    if (!l.every((n) => Number.isFinite(n) && n >= 0)) return;
    s.now.dash = l.length % 2 ? l.concat(l) : l;
    hCDash(s.number, ...s.now.dash);
  },
  getLineDash() { return C(this).now.dash.slice(); },
  // pictures
  drawImage(image, ...a) {
    const s = C(this);
    if (arguments.length < 3) few(3, arguments.length);
    if (!isSource(image)) throw new TypeError('not a picture');
    if (a.length === 3 || a.length === 5 || a.length === 6 || a.length === 7) throw new TypeError('drawImage takes 3, 5 or 9 arguments');
    const n = a.slice(0, 8).map(Number);
    if (!allFinite(n)) return;
    const p = sourceOf(image);
    if (p === null) return;
    const r = n.length === 2 ? [0, 0, p.w, p.h, n[0], n[1], p.w, p.h] : n.length === 4 ? [0, 0, p.w, p.h, ...n] : n;
    if (r[2] === 0 || r[3] === 0) return;
    if (p.tainted) s.tainted = true;
    paid(hCDraw(s.number, sourceNumber(p), ...r));
  },
  createImageData(a, b = undefined, options = undefined) {
    C(this);
    if (arguments.length < 1) few(1, arguments.length);
    if (arguments.length === 1) { if (!branded(a) || !S(a).imageData) throw new TypeError('not an ImageData'); const x = S(a); return newImageData(x.w, x.h, new Uint8ClampedArray(x.w * x.h * 4), x.space); }
    const w = Math.abs(whole(a)), h = Math.abs(whole(b));
    if (w === 0 || h === 0) fail('IndexSizeError', `The source ${w === 0 ? 'width' : 'height'} is 0.`);
    return new ImageData(w, h, dict(options));
  },
  getImageData(sx, sy, sw, sh, options = undefined) {
    const s = C(this);
    if (arguments.length < 4) few(4, arguments.length);
    let [x, y, w, h] = [whole(sx), whole(sy), whole(sw), whole(sh)];
    const space = oneOf(dict(options).colorSpace, COLOR_SPACES, 'srgb');
    if (w === 0 || h === 0) fail('IndexSizeError', `The source ${w === 0 ? 'width' : 'height'} is 0.`);
    if (s.tainted) fail('SecurityError', 'The canvas has pictures of another site');
    if (w < 0) { x += w; w = -w; }
    if (h < 0) { y += h; h = -h; }
    const b = hCRead(s.number, x, y, w, h);
    if (b === null) throw new RangeError('The picture is too large');
    paid(w * h);
    return newImageData(w, h, new Uint8ClampedArray(b), space);
  },
  putImageData(data, dx, dy, dirtyX = undefined, dirtyY = undefined, dirtyWidth = undefined, dirtyHeight = undefined) {
    const s = C(this);
    if (arguments.length < 3) few(3, arguments.length);
    if (!branded(data) || !S(data).imageData) throw new TypeError('not an ImageData');
    if (arguments.length > 3 && arguments.length < 7) few(7, arguments.length);
    const i = S(data), x = whole(dx), y = whole(dy);
    let d = arguments.length >= 7 ? [whole(dirtyX), whole(dirtyY), whole(dirtyWidth), whole(dirtyHeight)] : [0, 0, i.w, i.h];
    if (i.data.buffer.detached) fail('InvalidStateError', 'The data is gone');
    if (d[2] < 0) { d[0] += d[2]; d[2] = -d[2]; }
    if (d[3] < 0) { d[1] += d[3]; d[3] = -d[3]; }
    paid(i.w * i.h);
    hCWrite(s.number, bytesOf(i.data), i.w, i.h, x, y, d[0], d[1], d[0] + d[2], d[1] + d[3]);
  },
  // text
  get font() { return C(this).now.font?.text ?? '10px sans-serif'; },
  set font(v) { const s = C(this), el = s.canvas, t = str(v), own = /(?:\d(?:em|ex|ch|%)|larger|smaller)/i.test(t) && el.k === ELEMENT && connected(el) ? parseFloat(getComputedStyle(el.self).fontSize) || 16 : 10, f = parseFont(t, own); if (f) s.now.font = f; },
  textAlign: wordMember('textAlign', ['start', 'end', 'left', 'right', 'center']), textBaseline: wordMember('textBaseline', ['top', 'hanging', 'middle', 'alphabetic', 'ideographic', 'bottom']), direction: wordMember('direction', ['ltr', 'rtl', 'inherit']),
  letterSpacing: lengthMember('letterSpacing'), wordSpacing: lengthMember('wordSpacing'), fontKerning: wordMember('fontKerning', ['auto', 'normal', 'none']), fontStretch: wordMember('fontStretch', ['normal', ...FONT_WORDS.stretch]),
  fontVariantCaps: wordMember('fontVariantCaps', ['normal', 'small-caps', 'all-small-caps', 'petite-caps', 'all-petite-caps', 'unicase', 'titling-caps']), textRendering: wordMember('textRendering', ['auto', 'optimizeSpeed', 'optimizeLegibility', 'geometricPrecision']),
  get lang() { return C(this).now.lang; }, set lang(v) { C(this).now.lang = str(v); },
  fillText(text, x, y, maxWidth = undefined) { drawText(C(this), false, arguments); },
  strokeText(text, x, y, maxWidth = undefined) { drawText(C(this), true, arguments); },
  measureText(text) {
    const s = C(this);
    if (arguments.length < 1) few(1, arguments.length);
    const t = shapeText(s, str(text)), f = fontOf(s), x = alignedAt(s, t.width), y = baselineAt(s, t);
    return brand(oCreate(TextMetrics.prototype), {
      width: t.width, actualBoundingBoxLeft: -(t.left + x) + 0, actualBoundingBoxRight: t.right + x, fontBoundingBoxAscent: t.ascent - y, fontBoundingBoxDescent: t.descent + y, actualBoundingBoxAscent: -(t.top + y) + 0, actualBoundingBoxDescent: t.bottom + y,
      emHeightAscent: f.size * t.ascent / (t.ascent + t.descent || 1) - y, emHeightDescent: f.size * t.descent / (t.ascent + t.descent || 1) + y, hangingBaseline: t.ascent * 0.8 - y, alphabeticBaseline: -y + 0, ideographicBaseline: -t.descent - y,
    });
  },
};
// (Those made with `numberMember` and the like are descriptors already.)
const CONTEXT_MEMBERS = oCreate(null);
for (const k of rOwnKeys(CONTEXT)) { const d = oGetDesc(CONTEXT, k); oDefine(CONTEXT_MEMBERS, k, d.value && typeof d.value === 'object' ? { ...d.value, enumerable: true, configurable: true } : d); }
const contextMixin = (X) => { mixin([X], CONTEXT_MEMBERS); mixin([X], PATHS); };

/** The filter functions of CSS as desen.rs wants them: a list of [0, sigma], [1, twenty numbers], [2, colour, x, y, sigma]; null = not a filter. */
function parseFilter(s, text) {
  const t = asciiTrim(text), out = [];
  if (lower(t) === 'none') return out;
  const re = /\s*([a-z-]+)\(((?:[^()]|\([^()]*\))*)\)\s*/iy, size = fontOf(s).size;
  if (t === '') return null;
  const length = (x) => { const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|em|rem|pt|pc|in|cm|mm|q|ex|ch|vw|vh)?$/i.exec(x); return !m || (m[2] === undefined && +m[1] !== 0) ? null : m[2] === undefined ? 0 : pxOf(`${m[1]}${lower(m[2])}`, size); };
  const gray = (k) => [0.2126 + 0.7874 * k, 0.7152 - 0.7152 * k, 0.0722 - 0.0722 * k, 0, 0, 0.2126 - 0.2126 * k, 0.7152 + 0.2848 * k, 0.0722 - 0.0722 * k, 0, 0, 0.2126 - 0.2126 * k, 0.7152 - 0.7152 * k, 0.0722 + 0.9278 * k, 0, 0, 0, 0, 0, 1, 0];
  const each = (k, b = 0) => [k, 0, 0, 0, b, 0, k, 0, 0, b, 0, 0, k, 0, b, 0, 0, 0, 1, 0];
  while (re.lastIndex < t.length) {
    const m = re.exec(t);
    if (!m) return null;
    const name = lower(m[1]), a = asciiTrim(m[2]);
    if (name === 'blur') { const n = a === '' ? 0 : length(a); if (n === null || n < 0) return null; out.push([0, n]); continue; }
    if (name === 'drop-shadow') {
      const parts = a.match(/[^\s()]+(?:\([^()]*\))?/g) ?? [], l = [];
      let color = null;
      for (const p of parts) { const n = length(p); if (n !== null) { if (color !== null && l.length > 0 && parts[0] === p) return null; l.push(n); } else if (color === null) { color = colorOf(s, p); if (color === null) return null; } else return null; }
      if (l.length < 2 || l.length > 3 || l[2] < 0) return null;
      out.push([2, ...(color ?? currentColor(s)).slice(0, 4), l[0], l[1], l[2] ?? 0]);
      continue;
    }
    if (name === 'hue-rotate') {
      const x = /^([+-]?(?:\d+\.?\d*|\.\d+))(deg|rad|grad|turn)?$/i.exec(a === '' ? '0' : a);
      if (!x || (x[2] === undefined && +x[1] !== 0)) return null;
      const r = x[1] * { deg: Math.PI / 180, rad: 1, grad: Math.PI / 200, turn: 2 * Math.PI }[lower(x[2] ?? 'deg')], c = Math.cos(r), n = Math.sin(r);
      out.push([1, 0.213 + c * 0.787 - n * 0.213, 0.715 - c * 0.715 - n * 0.715, 0.072 - c * 0.072 + n * 0.928, 0, 0, 0.213 - c * 0.213 + n * 0.143, 0.715 + c * 0.285 + n * 0.14, 0.072 - c * 0.072 - n * 0.283, 0, 0, 0.213 - c * 0.213 - n * 0.787, 0.715 - c * 0.715 + n * 0.715, 0.072 + c * 0.928 + n * 0.072, 0, 0, 0, 0, 0, 1, 0]);
      continue;
    }
    const x = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(%)?$/i.exec(a === '' ? '1' : a);
    if (!x || +x[1] < 0) return null;
    const k = x[2] ? x[1] / 100 : +x[1], one = Math.min(1, k);
    switch (name) {
      case 'brightness': out.push([1, ...each(k)]); break;
      case 'contrast': out.push([1, ...each(k, 0.5 - 0.5 * k)]); break;
      case 'grayscale': out.push([1, ...gray(1 - one)]); break;
      case 'saturate': out.push([1, 0.213 + 0.787 * k, 0.715 - 0.715 * k, 0.072 - 0.072 * k, 0, 0, 0.213 - 0.213 * k, 0.715 + 0.285 * k, 0.072 - 0.072 * k, 0, 0, 0.213 - 0.213 * k, 0.715 - 0.715 * k, 0.072 + 0.928 * k, 0, 0, 0, 0, 0, 1, 0]); break;
      case 'invert': out.push([1, ...each(1 - 2 * one, one)]); break;
      case 'opacity': { const c = each(1); c[18] = one; out.push([1, ...c]); break; }
      case 'sepia': { const q = 1 - one; out.push([1, 0.393 + 0.607 * q, 0.769 - 0.769 * q, 0.189 - 0.189 * q, 0, 0, 0.349 - 0.349 * q, 0.686 + 0.314 * q, 0.168 - 0.168 * q, 0, 0, 0.272 - 0.272 * q, 0.534 - 0.534 * q, 0.131 + 0.869 * q, 0, 0, 0, 0, 0, 1, 0]); break; }
      default: return null;
    }
  }
  return out;
}

const fontOf = (s) => s.now.font ?? { size: 10, text: '10px sans-serif', family: 'sans-serif' };
const pxOf = (t, size) => { const m = /^(.*?)(px|em|rem|pt|pc|in|cm|mm|q|ex|ch|vw|vh)$/.exec(t); return m[1] * ({ px: 1, em: size, rem: 16, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 9.6 / 2.54, q: 2.4 / 2.54, ex: size / 2, ch: size / 2 }[m[2]] ?? hViewport()[m[2] === 'vw' ? 0 : 1] / 100); };
/** How long a text is in the font of now, and what it looks like: the page engine knows the fonts. */
function shapeText(s, text) {
  bringFonts(s.canvas.k === ELEMENT ? docState(s.canvas) : S(document));
  const f = fontOf(s), t = text.replace(/[\t\n\f\r\v]/g, ' ');
  const [number, width, ascent, descent, left, top, right, bottom] = hCText(s.number, f.text, t, pxOf(s.now.letterSpacing, f.size), pxOf(s.now.wordSpacing, f.size));
  return { number, width, ascent, descent, left, top, right, bottom };
}
function textGoesLeft(s) {
  const d = s.now.direction;
  if (d !== 'inherit') return d === 'rtl';
  const el = s.canvas;
  return el.k === ELEMENT && connected(el) && getComputedStyle(el.self).direction === 'rtl';
}
function alignedAt(s, width) {
  const a = s.now.textAlign, left = a === 'left' || (a === 'start' && !textGoesLeft(s)) || (a === 'end' && textGoesLeft(s));
  return a === 'center' ? -width / 2 : left ? 0 : -width;
}
/** How far under the point the letters stand. */
function baselineAt(s, t) {
  const { size } = fontOf(s), up = size * t.ascent / (t.ascent + t.descent || 1);
  switch (s.now.textBaseline) {
    case 'top': return up;
    case 'hanging': return t.ascent * 0.8;
    case 'middle': return up - size / 2;
    case 'ideographic': return -t.descent;
    case 'bottom': return up - size;
    default: return 0;
  }
}
function drawText(s, stroke, args) {
  if (args.length < 3) few(3, args.length);
  const text = str(args[0]), x = +args[1], y = +args[2], most = args.length > 3 && args[3] !== undefined ? +args[3] : Infinity;
  if (!Number.isFinite(x) || !Number.isFinite(y) || Number.isNaN(most) || most <= 0 || (args[3] !== undefined && !Number.isFinite(most))) return;
  const t = shapeText(s, text), k = t.width > most ? most / t.width : 1;
  if (t.number === null) return;
  freshPaint(s, stroke);
  hCPath(t.number, 13, k, 0, 0, 1, x + alignedAt(s, t.width * k), y + baselineAt(s, t));
  paid(stroke ? hCStroke(s.number, t.number) : hCFill(s.number, false, t.number));
  hCDrop(t.number);
}

const contextOptions = (v) => { const d = typeof v === 'object' && v !== null ? v : {}; return { alpha: d.alpha, desynchronized: d.desynchronized, willReadFrequently: d.willReadFrequently, space: oneOf(d.colorSpace, COLOR_SPACES, 'srgb'), type: oneOf(d.colorType, ['unorm8', 'float16'], 'unorm8') }; };
const CONTEXT_KINDS = ['2d', 'bitmaprenderer', 'webgl', 'webgl2', 'webgpu'];
function contextOf(s, Class, kind, options) {
  if (s.detached || s.givenAway) fail('InvalidStateError', 'The canvas was given away');
  const asked = str(kind), k = asked === 'experimental-webgl' ? 'webgl' : asked;
  if (k !== '2d' && k !== 'bitmaprenderer' && k !== 'webgl' && k !== 'webgl2') return null;
  if (s.context) return s.contextKind === k ? s.context : null;
  if (k === 'webgl' || k === 'webgl2') {
    const gl = webglKit().newGl(s, k, options);
    if (gl !== null) { s.contextKind = k; s.context = gl; }
    return s.contextKind === k ? s.context : null;
  }
  const context = k === '2d' ? newContext(Class, s, contextOptions(options)) : newRenderer(s, typeof options === 'object' && options !== null ? options : {});
  s.contextKind = k;
  return (s.context = context);
}
class ImageBitmapRenderingContext {
  constructor() { illegal(); }
  get canvas() { return S(this).canvas.self; }
  transferFromImageBitmap(b) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), d = s.canvas.drawing, [w, h] = canvasSize(s.canvas);
    if (b === null) { hCReset(d.number, w, h); d.tainted = false; return; }
    if (!branded(b) || !S(b).bitmap) throw new TypeError('not an ImageBitmap');
    const x = S(b);
    if (x.picture === null) fail('InvalidStateError', 'The bitmap is closed');
    hCReset(d.number, x.w, x.h);
    hCDraw(d.number, x.picture.number, 0, 0, x.w, x.h, 0, 0, x.w, x.h);
    d.tainted = x.tainted;
    b.close();
  }
}
idl(ImageBitmapRenderingContext);
function newRenderer(s, options) {
  const [w, h] = canvasSize(s), number = hCNew(w, h, options.alpha !== undefined && !options.alpha);
  s.drawing = keptNumber({ number, tainted: false, now: {}, stack: [] }, number);
  if (s.k === ELEMENT) hCShow(number, s.id);
  return brand(oCreate(ImageBitmapRenderingContext.prototype), { canvas: s });
}
/** The file with what is on a canvas, `{ bytes, type }`: JPEG when asked (the type compared without ASCII case), with the
 *  quality if it is a number from 0 to 1 (else 0.92); every other type is PNG, the one every browser has to know. */
function canvasFile(s, type = undefined, quality = undefined) {
  const t = type === undefined ? 'image/png' : `${type}`.replace(/[A-Z]+/g, (c) => c.toLowerCase());
  const [w, h] = canvasSize(s);
  if (s.drawing?.tainted) fail('SecurityError', 'The canvas has pictures of another site');
  if (w === 0 || h === 0) return null;
  if (t === 'image/jpeg') {
    const b = hCPng(drawingOf(s), 1, typeof quality === 'number' && quality >= 0 && quality <= 1 ? quality : 0.92);
    return b === null ? null : { bytes: new Uint8Array(b[0]), type: b[1] ? 'image/jpeg' : 'image/png' };
  }
  const b = hCPng(drawingOf(s));
  return b === null ? null : { bytes: new Uint8Array(b), type: 'image/png' };
}
/** One VP8 frame of what is on a canvas for recorder `id`, `{ bytes, key, w, h }` (a key frame when `key`, or the first,
 *  or after a change of size), for MediaRecorder; null when it has no size. `canvasFilm(null, 0, id)` forgets the recorder. */
function canvasFilm(s, quality, id, key = false) {
  if (s === null) { hCPng(0, 3, 0, id); return null; }
  const [w, h] = canvasSize(s);
  if (w === 0 || h === 0 || s.drawing?.tainted) return null;
  const b = hCPng(drawingOf(s), 2, quality, id, key);
  return b === null ? null : { bytes: new Uint8Array(b[0]), key: b[1], w, h };
}
class CanvasRenderingContext2D { constructor() { illegal(); } get canvas() { return C(this).canvas.self; } }
if (!frame?.worker) { contextMixin(CanvasRenderingContext2D); idl(CanvasRenderingContext2D); }
class OffscreenCanvasRenderingContext2D { constructor() { illegal(); } get canvas() { return C(this).canvas.self; } }
contextMixin(OffscreenCanvasRenderingContext2D);
delete OffscreenCanvasRenderingContext2D.prototype.drawFocusIfNeeded;
delete OffscreenCanvasRenderingContext2D.prototype.getContextAttributes;
idl(OffscreenCanvasRenderingContext2D);
const O = (o) => { const s = S(o); if (!s.offscreen) throw new TypeError('Illegal invocation'); return s; };
const pixelSide = (v) => whole(v, 0, 9007199254740991);
class OffscreenCanvas extends EventTarget {
  constructor(width, height) {
    if (arguments.length < 2) few(2, arguments.length);
    const w = pixelSide(width), h = pixelSide(height);
    const o = super();
    Object.assign(S(this), { offscreen: true, w, h, self: this, drawing: undefined });
    return o;
  }
  get width() { return O(this).w; } set width(v) { const s = O(this); s.w = pixelSide(v); resetDrawing(s); }
  get height() { return O(this).h; } set height(v) { const s = O(this); s.h = pixelSide(v); resetDrawing(s); }
  getContext(contextId, options = null) {
    const s = O(this);
    if (arguments.length < 1) few(1, arguments.length);
    oneOf(contextId, CONTEXT_KINDS);
    const c = contextOf(s, OffscreenCanvasRenderingContext2D, contextId, options);
    if (s.placeholder && s.drawing) { hCShow(s.drawing.number, s.placeholder.id); s.placeholder.drawing = s.drawing; }
    return c;
  }
  transferToImageBitmap() {
    const s = O(this);
    if (s.detached || !s.context) fail('InvalidStateError', 'The canvas has no context');
    const n = hCSnap(s.drawing.number, 0, 0, s.w, s.h);
    if (n === null || s.w === 0 || s.h === 0) fail('InvalidStateError', 'The canvas has no size');
    const b = newBitmap(n, s.w, s.h, s.drawing.tainted);
    hCEmpty(s.drawing.number);
    return b;
  }
  async convertToBlob(options = undefined) {
    const s = O(this);
    dict(options);
    if (s.detached) fail('InvalidStateError', 'The canvas was given away');
    const quality = options?.quality === undefined ? undefined : +options.quality, type = options?.type === undefined ? undefined : `${options.type}`;
    const b = canvasFile(s, type, quality);
    if (b === null) fail('IndexSizeError', 'The canvas has no size');
    return brand(oCreate(Blob.prototype), { blob: true, bytes: b.bytes, type: b.type });
  }
}
idl(OffscreenCanvas);
handlerAccessors(OffscreenCanvas.prototype, ['contextlost', 'contextrestored']);
/** What is drawn on goes to another window or worker whole: `mayGive` refuses what cannot go, `giveAway` empties the object here and gives its
 *  state, `land` makes the one over there. */
function mayGive(s) {
  if (s.bitmap) { if (s.picture === null) fail('DataCloneError', 'The bitmap is closed'); } else if (s.detached) fail('DataCloneError', 'The canvas was given away already'); else if (s.context) fail('InvalidStateError', 'The canvas has a context already');
}
function giveAway(s) {
  const to = s.bitmap ? { ...s } : { offscreen: true, w: s.w, h: s.h, placeholder: s.placeholder, drawing: undefined };
  if (s.bitmap) { s.picture = null; s.w = s.h = 0; } else { s.detached = true; s.w = s.h = 0; s.placeholder = undefined; }
  return to;
}
function land(state) {
  if (state.bitmap) return brand(oCreate(ImageBitmap.prototype), state);
  const o = new OffscreenCanvas(0, 0);
  Object.assign(S(o), state);
  return o;
}
/** Copies for `structuredClone`; null = it is none of ours. */
function cloneDrawn(s) {
  if (s.imageData) { if (s.data.buffer.detached) fail('DataCloneError', 'The data is gone'); return newImageData(s.w, s.h, new win[s.data[Symbol.toStringTag]](s.data), s.space); }
  if (s.bitmap) { if (s.picture === null) fail('DataCloneError', 'The bitmap is closed'); return brand(oCreate(ImageBitmap.prototype), { ...s }); }
  if (s.matrix) return brand(oCreate((s.changes ? DOMMatrix : DOMMatrixReadOnly).prototype), { ...s, m: s.m.slice() });
  if (s.quad) return brand(oCreate(DOMQuad.prototype), { quad: s.quad.map((p) => new DOMPoint(p.x, p.y, p.z, p.w)) });
  if (s.point) return brand(oCreate((s.point === 2 ? DOMPoint : DOMPointReadOnly).prototype), { ...s });
  return null;
}
return { contextOf, canvasFile, canvasFilm, resetDrawing, cloneDrawn, mayGive, giveAway, land, isSource, sourceOf, sourceNumber, bytesOf, canvasSize, keptNumber, oneOf, Context2D: CanvasRenderingContext2D };
}
