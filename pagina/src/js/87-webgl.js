// WebGL 1 and 2 (the specifications of Khronos): the script's side. The state, the rules and the drawing are in
// src/webgl/; here the arguments become numbers, texts and bytes, and the numbers that come back become objects.

let webglParts = null;
const webglKit = () => (webglParts ??= makeWebglKit());
lazy('WebGLObject WebGLBuffer WebGLFramebuffer WebGLProgram WebGLRenderbuffer WebGLShader WebGLTexture WebGLQuery WebGLSampler WebGLSync WebGLTransformFeedback WebGLVertexArrayObject WebGLUniformLocation WebGLActiveInfo WebGLShaderPrecisionFormat WebGLContextEvent WebGLRenderingContext WebGL2RenderingContext', webglKit);

function makeWebglKit() {
const kit = canvasKit(), OP = {};
hGlNames().forEach((n, i) => { OP[n] = i; });
const BAD_ENUM = 0x500, BAD_VALUE = 0x501, BAD_OPERATION = 0x502;

// ---- the objects

/** In the order of their numbers in src/webgl/mod.rs. */
const KINDS = ['Buffer', 'Framebuffer', 'Program', 'Renderbuffer', 'Shader', 'Texture', 'Query', 'Sampler', 'Sync', 'TransformFeedback', 'VertexArrayObject'];
class WebGLObject {
  constructor() { illegal(); }
  get label() { return glObject(this).label; } set label(v) { glObject(this).label = str(v).toWellFormed(); }
}
const glObject = (o) => { const s = S(o); if (s.glKind === undefined) throw new TypeError('Illegal invocation'); return s; };
idl(WebGLObject);
const CLASSES = KINDS.map((k) => { const n = `WebGL${k}`, X = { [n]: class extends WebGLObject { constructor() { illegal(); } } }[n]; idl(X); return X; });
const plain = (name, keys) => {
  const X = { [name]: class { constructor() { illegal(); } } }[name];
  for (const k of keys) oDefine(X.prototype, k, { ...oGetDesc({ get [k]() { return S(this)[k]; } }, k), enumerable: true, configurable: true });
  idl(X);
  return (s) => brand(oCreate(X.prototype), s);
};
const newLocation = plain('WebGLUniformLocation', []);
const newInfo = plain('WebGLActiveInfo', ['size', 'type', 'name']);
const newPrecision = plain('WebGLShaderPrecisionFormat', ['rangeMin', 'rangeMax', 'precision']);
class WebGLContextEvent extends Event {
  constructor(type, init = undefined) { if (arguments.length < 1) few(1, arguments.length); super(type, init); const d = dict(init); S(this).statusMessage = d.statusMessage === undefined ? '' : str(d.statusMessage); }
  get statusMessage() { return S(this).statusMessage; }
}
idl(WebGLContextEvent);

const G = (o) => { const s = S(o); if (!s.webgl) throw new TypeError('Illegal invocation'); return s; };
const say = (s, e) => { hGl(s.number, OP.say, e); };
const lost = (s) => s.lost;
/** The object with this number; `null` = there is none. */
const objectOf = (s, n) => (n === null || n === undefined ? null : s.objects.get(n) ?? null);
function made(s, kind, n) {
  if (typeof n !== 'number') return null;
  const o = brand(oCreate(CLASSES[kind].prototype), { glKind: kind, context: s, world: s.world, n, label: '' });
  s.objects.set(n, o);
  return o;
}

// ---- the arguments

const WRONG = Symbol();
const toLong = (v) => { const n = +v; return Number.isFinite(n) ? Math.trunc(n) + 0 : 0; };
const objectArg = (kind, needed) => (v, s) => {
  if (v === null || v === undefined) { if (needed) throw new TypeError(`not a WebGL${KINDS[kind]}`); return 0; }
  const o = typeof v === 'object' && branded(v) ? S(v) : null;
  if (o?.glKind !== kind) throw new TypeError(`not a WebGL${KINDS[kind]}`);
  return o.context === s && o.world === s.world ? o.n : WRONG;
};
const CONVERT = {
  e: (v) => v >>> 0, i: (v) => v | 0, f: Math.fround, b: (v) => !!v, l: toLong, s: str,
  B: objectArg(0), F: objectArg(1), P: objectArg(2), R: objectArg(3), H: objectArg(4), T: objectArg(5), Q: objectArg(6), S: objectArg(7), Y: objectArg(8), K: objectArg(9), V: objectArg(10),
  p: objectArg(2, true), h: objectArg(4, true), q: objectArg(6, true), m: objectArg(7, true), y: objectArg(8, true),
};
// `name:arguments` = the function of the same name in src/webgl/mod.rs, or `name:arguments:that name`. Numbers and quoted
// words among the arguments are sent as they are.
const VOID_1 = `activeTexture:e attachShader:ph bindAttribLocation:pes bindBuffer:eB bindFramebuffer:eF bindRenderbuffer:eR bindTexture:eT blendColor:ffff blendEquationSeparate:ee blendFuncSeparate:eeee clear:e clearColor:ffff clearDepth:f clearStencil:i
  colorMask:bbbb compileShader:h copyTexImage2D:eieiiiii cullFace:e depthFunc:e depthMask:b depthRange:ff detachShader:ph disable:e enable:e framebufferRenderbuffer:eeeR frontFace:e generateMipmap:e hint:ee lineWidth:f linkProgram:p pixelStorei:ei
  polygonOffset:ff sampleCoverage:fb scissor:iiii shaderSource:hs stencilFuncSeparate:eeie stencilMaskSeparate:ee stencilOpSeparate:eeee useProgram:P validateProgram:p viewport:iiii`;
const VOID_2 = `copyBufferSubData:eelll blitFramebuffer:iiiiiiiiee readBuffer:e vertexAttribDivisor:ee beginQuery:eq endQuery:e bindSampler:eS bindTransformFeedback:eK beginTransformFeedback:e endTransformFeedback: bindBufferRange:eeBll uniformBlockBinding:pee bindVertexArray:V waitSync:yel`;
const RAW_1 = 'checkFramebufferStatus:e getBufferParameter:ee getError: getProgramParameter:pe getProgramInfoLog:p getRenderbufferParameter:ee getShaderParameter:he getShaderInfoLog:h getShaderSource:h getTexParameter:ee getAttribLocation:ps';
const RAW_2 = 'getFragDataLocation:ps getQueryParameter:qe getSamplerParameter:me clientWaitSync:yel getSyncParameter:ye getUniformBlockIndex:ps getActiveUniformBlockName:pe';

const least1 = new Map(), least2 = new Map();
for (const [text, map] of [[WEBGL1_LEAST, least1], [WEBGL2_LEAST, least2]]) { const w = text.split(' '); for (let i = 0; i < w.length; i += 2) map.set(w[i], +w[i + 1]); }
/** Puts a function on the contexts: enumerable, with the length that its definition gives. */
function put(X, name, f, n) { oDefine(f, 'length', { value: n, configurable: true }); oDefine(X.prototype, name, { value: f, writable: true, enumerable: true, configurable: true }); }
function simple(X, list, least, raw) {
  for (const w of list.split(/\s+/)) {
    const [name, args] = w.split(':'), convert = [...args].map((c) => CONVERT[c]), n = convert.length, op = OP[name], pays = name === 'clear' || name === 'blitFramebuffer' || name === 'compileShader' || name === 'generateMipmap';
    put(X, name, { [name](...a) {
      const s = G(this);
      if (a.length < n) few(n, a.length);
      for (let i = 0; i < n; i++) { const v = convert[i](a[i], s); if (v === WRONG) { say(s, BAD_OPERATION); return raw ? null : undefined; } a[i] = v; }
      a.length = n;
      const r = hGl(s.number, op, ...a);
      if (pays) pay(s);
      if (raw) return r;
    } }[name], least.get(name) ?? n);
  }
}
/** The functions written out one by one. */
function own(X, source, least) {
  for (const k of rOwnKeys(source)) {
    const f = source[k], n = least.get(k) ?? f.length - 1;
    put(X, k, { [k](...a) { const s = G(this); if (a.length < n) few(n, a.length); return f(s, ...a); } }[k], n);
  }
}
const pay = (s) => { const w = hGlWork(s.number); if (w > 64) charge(w); };

const { get: tagOf } = oGetDesc(Object.getPrototypeOf(Uint8Array.prototype), Symbol.toStringTag);
const kindOf = (v) => (ArrayBuffer.isView(v) ? rApply(tagOf, v, []) ?? 'DataView' : undefined);
const sharedBuffer = (v) => typeof win.SharedArrayBuffer === 'function' && v instanceof win.SharedArrayBuffer;
const isBuffer = (v) => typeof v === 'object' && v !== null && (Object.prototype.toString.call(v) === '[object ArrayBuffer]' || sharedBuffer(v));
/** The bytes of a view or a buffer, from byte `from`, `n` of them, as an ArrayBuffer of their own. */
function bytes(v, from = 0, n = v.byteLength - from) {
  const b = isBuffer(v) ? v : v.buffer, at = (isBuffer(v) ? 0 : v.byteOffset) + from;
  return at === 0 && n === b.byteLength && !sharedBuffer(b) ? b : new Uint8Array(b, at, n).slice().buffer;
}
const unit = (v) => v.BYTES_PER_ELEMENT ?? 1;
/** A part of a view, counted in its elements; `undefined` = it is not all there. */
function part(v, from, n) {
  const k = unit(v), all = v.byteLength / k, at = toLong(from ?? 0), len = toLong(n ?? 0) >>> 0;
  if (at < 0 || at > all || at + len > all) return undefined;
  return bytes(v, at * k, (len === 0 ? all - at : len) * k);
}
/** `Float32List` and the like. */
function listOf(v, Kind) {
  if (kindOf(v) === Kind.name) return v;
  if ((typeof v !== 'object' && typeof v !== 'function') || v === null || typeof v[Symbol.iterator] !== 'function') throw new TypeError('not a list of numbers');
  return new Kind(Array.from(v, Number));
}
const sequence = (v, f) => { if ((typeof v !== 'object' && typeof v !== 'function') || v === null || typeof v[Symbol.iterator] !== 'function') throw new TypeError('not a sequence'); return Array.from(v, f); };
const bitsF = new Float32Array(4), bitsU = new Uint32Array(bitsF.buffer);
/** The argument number `i` as an object of this kind; `WRONG` was already said. */
function arg(s, c, v) { const n = CONVERT[c](v, s); if (n === WRONG) say(s, BAD_OPERATION); return n; }

// ---- textures

const FITS = { 0x1400: ['Int8Array'], 0x1401: ['Uint8Array', 'Uint8ClampedArray'], 0x1402: ['Int16Array'], 0x1404: ['Int32Array'], 0x1406: ['Float32Array'] };
for (const t of [0x1403, 0x8363, 0x8033, 0x8034, 0x140B, 0x8D61]) FITS[t] = ['Uint16Array'];
for (const t of [0x1405, 0x8368, 0x8C3B, 0x8C3E, 0x84FA]) FITS[t] = ['Uint32Array'];
const isPicture = (v) => kit.isSource(v) || (branded(v) && !!S(v).imageData);
/** texImage and texSubImage, two and three dimensions. `a` = the arguments after the sizes are known: format, type, data … */
function upload(s, three, sub, name, a) {
  const places = three ? 3 : 2, head = sub ? 2 + places : 3;
  const first = Array.from(a.slice(0, head), (v, i) => (i === 0 ? v >>> 0 : v | 0));
  const full = head + places + (sub ? 0 : 1) + 2;
  const at = sub ? [first[2], first[3], three ? first[4] : 0] : [0, 0, 0], internal = sub ? 0 : first[2] >>> 0;
  const send = (w, h, d, border, format, type, ...data) => { hGl(s.number, OP.tex, three, sub, first[0], first[1], internal, ...at, w, h, d, border, format, type, ...data); pay(s); };
  const picture = (v, size, border, format, type) => {
    const i = S(v);
    if (i.imageData) {
      if (i.data.buffer.detached) fail('InvalidStateError', 'The data is gone');
      const [w, h, d] = size ?? [i.w, i.h, 1];
      send(w, h, d, border, format, type, kit.bytesOf(i.data), 2, i.w, i.h);
      return;
    }
    const p = kit.sourceOf(v);
    if (p === null) { if (i.local === 'video') say(s, BAD_VALUE); return; }
    if (p.tainted) fail('SecurityError', 'The picture is of another site');
    const [w, h, d] = size ?? [p.w, p.h, 1];
    hGlPicture(s.number, kit.sourceNumber(p), three, sub, first[0], first[1], internal, ...at, w, h, d, border, format, type, null, 2);
    pay(s);
  };
  if (!three && a.length === head + 3) {
    const format = a[head] >>> 0, type = a[head + 1] >>> 0, v = a[head + 2];
    if (typeof v !== 'object' || v === null || !isPicture(v)) throw new TypeError(`${name}: not a picture`);
    picture(v, null, 0, format, type);
    return;
  }
  if (a.length < full + 1) throw new TypeError(`${name}: so many arguments (${a.length}) make no sense`);
  const [w, h] = [a[head] | 0, a[head + 1] | 0], d = three ? a[head + 2] | 0 : 1, border = sub ? 0 : a[head + places] | 0, format = a[full - 2] >>> 0, type = a[full - 1] >>> 0, v = a[full];
  if (v === null || v === undefined) { send(w, h, d, border, format, type, null, 0); return; }
  if (ArrayBuffer.isView(v)) {
    let data = v;
    if (a.length > full + 1 && s.v2) {
      const from = toLong(a[full + 1]);
      if (from < 0 || from > v.byteLength / unit(v)) { say(s, BAD_OPERATION); return; }
      data = { buffer: v.buffer, byteOffset: v.byteOffset + from * unit(v), byteLength: v.byteLength - from * unit(v) };
    }
    if (FITS[type] !== undefined && !FITS[type].includes(kindOf(v))) { say(s, BAD_OPERATION); return; }
    send(w, h, d, border, format, type, bytes(data), 0);
    return;
  }
  if (s.v2 && typeof v === 'object' && isPicture(v)) { picture(v, [w, h, d], border, format, type); return; }
  if (s.v2 && typeof v !== 'object') { send(w, h, d, border, format, type, toLong(v), 1); return; }
  throw new TypeError(`${name}: not data for a picture`);
}
function packed(s, three, sub, name, a) {
  const n = three ? 3 : 2, f = sub ? 2 + 2 * n : 2;
  const num = (i) => a[i] | 0, target = a[0] >>> 0, level = num(1), format = a[f] >>> 0, at = sub ? [num(2), num(3), three ? num(4) : 0] : [0, 0, 0], z = sub ? 2 + n : 3;
  const size = [num(z), num(z + 1), three ? num(z + 2) : 1], border = sub ? 0 : num(z + n), k = sub ? f + 1 : z + n + 1, v = a[k];
  const send = (...d) => { hGl(s.number, OP.compressedTex, three, sub, target, level, format, ...at, ...size, border, ...d); pay(s); };
  if (ArrayBuffer.isView(v)) {
    const b = s.v2 ? part(v, a[k + 1], a[k + 2]) : bytes(v);
    if (b === undefined) { say(s, BAD_VALUE); return; }
    send(b, 0);
  } else if (s.v2 && typeof v !== 'object' && a.length > k + 1) send(toLong(a[k + 1]), v | 0); else throw new TypeError(`${name}: not an ArrayBufferView`);
}

// ---- uniforms

const locationOf = (s, v) => {
  if (v === null || v === undefined) return null;
  const l = typeof v === 'object' && branded(v) ? S(v) : null;
  if (!l?.glPlace) throw new TypeError('not a WebGLUniformLocation');
  return l;
};
const LISTS = [Float32Array, Int32Array, Uint32Array];
function setUniform(s, where, kind, c, r, transpose, data) {
  const l = locationOf(s, where);
  if (l === null) return;
  if (l.context !== s || l.world !== s.world) { say(s, BAD_OPERATION); return; }
  if (data === undefined) { say(s, BAD_VALUE); return; }
  hGl(s.number, OP.uniform, l.program, l.serial, l.at, kind, c, r, transpose, data);
}

// ---- answers that are more than a number

const OBJECTS = new Set([0x8894, 0x8895, 0x8B8D, 0x8CA6, 0x8CA7, 0x8069, 0x8514, 0x85B5, 0x8F36, 0x8F37, 0x8C8F, 0x88ED, 0x88EF, 0x8A28, 0x8CAA, 0x8C1D, 0x806A, 0x8919, 0x8E25]);
const FLOATS = new Set([0x846E, 0x846D, 0x8005, 0x0C22, 0x0B70]), WHOLE = new Set([0x0D3A, 0x0C10, 0x0BA2]);
const uniformValue = (l) => {
  const [t, ...v] = l, floats = t === 0x1406 || (t >= 0x8B50 && t <= 0x8B52) || (t >= 0x8B5A && t <= 0x8B5C) || (t >= 0x8B65 && t <= 0x8B6A);
  if (v.length === 1) return v[0];
  return floats ? new Float32Array(v) : t >= 0x8B57 && t <= 0x8B59 ? v : t >= 0x8DC6 ? new Uint32Array(v) : new Int32Array(v);
};
const info = (l) => (l === null ? null : newInfo({ name: l[0], type: l[1], size: l[2] }));
const PRECISIONS = { 0x8DF0: [127, 127, 23], 0x8DF1: [127, 127, 23], 0x8DF2: [127, 127, 23], 0x8DF3: [31, 30, 0], 0x8DF4: [31, 30, 0], 0x8DF5: [31, 30, 0] };
const drawn = (s, ...a) => { if (hGl(s.number, OP.draw, ...a) === false && !s.lost) loseContext(s); pay(s); };

const COMMON = {
  getContextAttributes: (s) => (lost(s) ? null : { ...s.attributes }),
  isContextLost: (s) => s.lost,
  getSupportedExtensions: (s) => (lost(s) ? null : hGlExtensions(s.number)),
  getExtension(s, name) {
    const r = lost(s) ? null : hGl(s.number, OP.extension, str(name));
    if (r === null) return null;
    let e = s.extensions.get(r);
    if (e === undefined) s.extensions.set(r, e = newExtension(s, r));
    return e;
  },
  drawingBufferStorage(s, format, w, h) { if (![0x8058, 0x881A, 0x8C43].includes(format >>> 0)) say(s, BAD_ENUM); },
  drawingBufferToneMapping(s, ...a) {
    const [o] = a;
    if (o !== undefined) { const d = dict(o); s.tone = kit.oneOf(d.mode, ['standard', 'extended'], 'standard'); }
    return { mode: s.tone };
  },
  flush() {}, finish() {},
  blendEquation: (s, m) => { m >>>= 0; hGl(s.number, OP.blendEquationSeparate, m, m); },
  blendFunc: (s, a, b) => { a >>>= 0; b >>>= 0; hGl(s.number, OP.blendFuncSeparate, a, b, a, b); },
  stencilFunc: (s, f, r, m) => { hGl(s.number, OP.stencilFuncSeparate, 0x408, f >>> 0, r | 0, m >>> 0); },
  stencilMask: (s, m) => { hGl(s.number, OP.stencilMaskSeparate, 0x408, m >>> 0); },
  stencilOp: (s, a, b, c) => { hGl(s.number, OP.stencilOpSeparate, 0x408, a >>> 0, b >>> 0, c >>> 0); },
  enableVertexAttribArray: (s, i) => { hGl(s.number, OP.enableAttrib, i >>> 0, true); },
  disableVertexAttribArray: (s, i) => { hGl(s.number, OP.enableAttrib, i >>> 0, false); },
  vertexAttribPointer: (s, i, n, t, z, stride, at) => { hGl(s.number, OP.vertexAttribPointer, i >>> 0, n | 0, t >>> 0, !!z, stride | 0, toLong(at), false); },
  copyTexSubImage2D: (s, t, l, x, y, a, b, w, h) => { hGl(s.number, OP.copyTexSub, t >>> 0, l | 0, x | 0, y | 0, 0, a | 0, b | 0, w | 0, h | 0, false); },
  texParameterf: (s, t, p, v) => { v = Math.fround(v); hGl(s.number, OP.texParameter, t >>> 0, p >>> 0, v, v | 0); },
  texParameteri: (s, t, p, v) => { v |= 0; hGl(s.number, OP.texParameter, t >>> 0, p >>> 0, v, v); },
  framebufferTexture2D(s, t, a, target, tex, level) { const n = arg(s, 'T', tex); if (n !== WRONG) { target >>>= 0; hGl(s.number, OP.framebufferTexture, t >>> 0, a >>> 0, target === 0 && n !== 0 ? 1 : target, n, level | 0, 0); } },
  renderbufferStorage: (s, t, f, w, h) => { hGl(s.number, OP.renderbufferStorage, t >>> 0, 0, f >>> 0, w | 0, h | 0); },
  drawArrays: (s, m, first, n) => drawn(s, m >>> 0, first | 0, n | 0, 0, 1),
  drawElements: (s, m, n, t, at) => drawn(s, m >>> 0, toLong(at), n | 0, (t >>> 0) || 1, 1),
  createShader: (s, t) => made(s, 4, hGl(s.number, OP.create, 4, t >>> 0)),
  isEnabled(s, c) {
    c >>>= 0;
    if (![0xBE2, 0xB44, 0xB71, 0xBD0, 0x8037, 0x809E, 0x80A0, 0xC11, 0xB90].includes(c) && !(s.v2 && c === 0x8C89)) { say(s, BAD_ENUM); return false; }
    return hGl(s.number, OP.getParameter, c) === true;
  },
  getAttachedShaders(s, p) { const n = arg(s, 'p', p); if (n === WRONG) return null; const l = hGl(s.number, OP.getAttachedShaders, n); return l === null ? null : l.map((x) => objectOf(s, x)); },
  getActiveAttrib(s, p, i) { const n = arg(s, 'p', p); return n === WRONG ? null : info(hGl(s.number, OP.getActiveAttrib, n, i >>> 0)); },
  getActiveUniform(s, p, i) { const n = arg(s, 'p', p); return n === WRONG ? null : info(hGl(s.number, OP.getActiveUniform, n, i >>> 0)); },
  getParameter(s, p) {
    p >>>= 0;
    const r = hGl(s.number, OP.getParameter, p);
    if (OBJECTS.has(p)) return objectOf(s, r);
    if (r === null) return null;
    return FLOATS.has(p) ? new Float32Array(r) : WHOLE.has(p) ? new Int32Array(r) : p === 0x86A3 ? new Uint32Array(r) : r;
  },
  getFramebufferAttachmentParameter(s, t, a, p) { p >>>= 0; const r = hGl(s.number, OP.getFramebufferAttachmentParameter, t >>> 0, a >>> 0, p); return Array.isArray(r) ? objectOf(s, r[1]) : r; },
  getShaderPrecisionFormat(s, t, p) {
    t >>>= 0; p >>>= 0;
    if ((t !== 0x8B30 && t !== 0x8B31) || PRECISIONS[p] === undefined) { say(s, BAD_ENUM); return null; }
    if (lost(s)) return null;
    const [rangeMin, rangeMax, precision] = PRECISIONS[p];
    return newPrecision({ rangeMin, rangeMax, precision });
  },
  getUniformLocation(s, p, name) {
    const n = arg(s, 'p', p), t = str(name);
    if (n === WRONG) return null;
    const l = hGl(s.number, OP.getUniformLocation, n, t);
    return l === null ? null : newLocation({ glPlace: true, context: s, world: s.world, program: n, serial: l[0], at: l[1] });
  },
  getUniform(s, p, where) {
    const n = arg(s, 'p', p), l = locationOf(s, where);
    if (l === null) throw new TypeError('not a WebGLUniformLocation');
    if (n === WRONG) return null;
    if (l.context !== s || l.world !== s.world || l.program !== n) { say(s, BAD_OPERATION); return null; }
    const r = hGl(s.number, OP.getUniform, n, l.serial, l.at);
    return r === null ? null : uniformValue(r);
  },
  getVertexAttrib(s, i, p) {
    p >>>= 0;
    if (p === 0x8645) { say(s, BAD_ENUM); return null; }
    const r = hGl(s.number, OP.getVertexAttrib, i >>> 0, p);
    if (p === 0x889F) return objectOf(s, r);
    if (p !== 0x8626 || r === null) return r;
    const [k, ...v] = r;
    return k === 0 ? new Float32Array(v) : k === 1 ? new Int32Array(v) : new Uint32Array(v);
  },
  getVertexAttribOffset(s, i, p) { if (p >>> 0 !== 0x8645) { say(s, BAD_ENUM); return 0; } return hGl(s.number, OP.getVertexAttrib, i >>> 0, 0x8645) ?? 0; },
  bufferData(s, target, data, usage, from = undefined, n = undefined) {
    target >>>= 0; usage >>>= 0;
    const send = (d) => { hGl(s.number, OP.bufferData, target, d, usage); };
    if (data === null || data === undefined) { send(null); return; }
    if (ArrayBuffer.isView(data)) {
      const b = s.v2 && from !== undefined ? part(data, from, n) : bytes(data);
      if (b === undefined) say(s, BAD_VALUE); else send(b);
    } else if (isBuffer(data)) send(bytes(data)); else if (typeof data === 'object') throw new TypeError('bufferData: not a buffer'); else send(toLong(data));
  },
  bufferSubData(s, target, at, data, from = undefined, n = undefined) {
    target >>>= 0; at = toLong(at);
    if (!ArrayBuffer.isView(data) && !isBuffer(data)) throw new TypeError('bufferSubData: not a buffer');
    const b = s.v2 && from !== undefined && !isBuffer(data) ? part(data, from, n) : bytes(data);
    if (b === undefined) say(s, BAD_VALUE); else hGl(s.number, OP.bufferSubData, target, at, b);
  },
  readPixels(s, x, y, w, h, format, type, v, from = undefined) {
    const a = [x | 0, y | 0, w | 0, h | 0, format >>> 0, type >>> 0];
    if (s.drawing.tainted) fail('SecurityError', 'The canvas has pictures of another site');
    if (v === null || v === undefined) { if (s.v2 && v === undefined) throw new TypeError('not an ArrayBufferView'); hGl(s.number, OP.readPixels, ...a, null); return; }
    if (!ArrayBuffer.isView(v)) { if (!s.v2 || typeof v === 'object') throw new TypeError('not an ArrayBufferView'); hGl(s.number, OP.readPixels, ...a, toLong(v)); return; }
    if (FITS[a[5]] !== undefined && !FITS[a[5]].includes(kindOf(v))) { say(s, BAD_OPERATION); return; }
    const skip = s.v2 ? toLong(from ?? 0) * unit(v) : 0;
    if (skip < 0 || skip > v.byteLength) { say(s, BAD_VALUE); return; }
    const r = hGl(s.number, OP.readPixels, ...a, bytes(v, skip), 0);
    pay(s);
    if (r !== null) new Uint8Array(v.buffer, v.byteOffset + skip, v.byteLength - skip).set(new Uint8Array(r));
  },
  texImage2D: (s, ...a) => upload(s, false, false, 'texImage2D', a),
  texSubImage2D: (s, ...a) => upload(s, false, true, 'texSubImage2D', a),
  compressedTexImage2D: (s, ...a) => packed(s, false, false, 'compressedTexImage2D', a),
  compressedTexSubImage2D: (s, ...a) => packed(s, false, true, 'compressedTexSubImage2D', a),
};
for (let i = 0; i < 6; i++) {
  const k = KINDS[i];
  if (i !== 4) COMMON[`create${k}`] = (s) => made(s, i, hGl(s.number, OP.create, i));
}
function objectFunctions(to, i, name) {
  const c = 'BFPRHTQSYKV'[i];
  to[`delete${name}`] = (s, o) => {
    const n = arg(s, c, o);
    if (n === WRONG || n === 0 || S(o).deleted) return;
    S(o).deleted = true;
    hGl(s.number, OP.delete, i, n);
    if (i !== 2 && i !== 4) s.objects.delete(n);
  };
  to[`is${name}`] = (s, o) => { const n = CONVERT[c](o, s); return n !== WRONG && n !== 0 && !S(o).deleted && hGl(s.number, OP.is, i, n) === true; };
}
for (let i = 0; i < 6; i++) objectFunctions(COMMON, i, KINDS[i]);
for (let n = 1; n <= 4; n++) {
  COMMON[`uniform${n}f`] = (s, l, ...v) => setUniform(s, l, 0, 1, n, false, new Float32Array(v.slice(0, n)).buffer);
  COMMON[`uniform${n}i`] = (s, l, ...v) => setUniform(s, l, 1, 1, n, false, new Int32Array(v.slice(0, n)).buffer);
  for (const [k, kind] of [['f', 0], ['i', 1]]) COMMON[`uniform${n}${k}v`] = (s, l, v, from, len) => setUniform(s, l, kind, 1, n, false, part(listOf(v, LISTS[kind]), s.v2 ? from : 0, s.v2 ? len : 0));
  if (n > 1) COMMON[`uniformMatrix${n}fv`] = (s, l, t, v, from, len) => setUniform(s, l, 0, n, n, !!t, part(listOf(v, Float32Array), s.v2 ? from : 0, s.v2 ? len : 0));
  const attrib = (s, i, v) => { bitsF.set([0, 0, 0, 1]); bitsF.set(v); hGl(s.number, OP.vertexAttrib, i >>> 0, 0, ...bitsU); };
  COMMON[`vertexAttrib${n}f`] = (s, i, ...v) => attrib(s, i, v.slice(0, n));
  COMMON[`vertexAttrib${n}fv`] = (s, i, v) => { const l = listOf(v, Float32Array); if (l.length < n) say(s, BAD_VALUE); else attrib(s, i, l.subarray(0, n)); };
}

const SECOND = {
  bindBufferBase(s, t, i, b) { const n = arg(s, 'B', b); if (n !== WRONG) hGl(s.number, OP.bindBufferRange, t >>> 0, i >>> 0, n, 0, -1); },
  getBufferSubData(s, t, at, v, from = 0, n = 0) {
    if (!ArrayBuffer.isView(v)) throw new TypeError('not an ArrayBufferView');
    const k = unit(v), start = toLong(from) * k, len = (n >>> 0) * k || v.byteLength - start;
    if (start < 0 || start + len > v.byteLength || len < 0) { say(s, BAD_VALUE); return; }
    const r = hGl(s.number, OP.getBufferSubData, t >>> 0, toLong(at), len);
    if (r !== null) new Uint8Array(v.buffer, v.byteOffset + start, len).set(new Uint8Array(r));
  },
  framebufferTextureLayer(s, t, a, tex, level, layer) { const n = arg(s, 'T', tex); if (n !== WRONG) hGl(s.number, OP.framebufferTexture, t >>> 0, a >>> 0, 0, n, level | 0, layer | 0); },
  invalidateFramebuffer(s, t, l) { sequence(l, (v) => v >>> 0); hGl(s.number, OP.invalidate, t >>> 0); },
  invalidateSubFramebuffer(s, t, l) { sequence(l, (v) => v >>> 0); hGl(s.number, OP.invalidate, t >>> 0); },
  getInternalformatParameter(s, t, f, p) { const r = hGl(s.number, OP.getInternalformatParameter, t >>> 0, f >>> 0, p >>> 0); return r === null ? null : new Int32Array(r); },
  renderbufferStorageMultisample: (s, t, n, f, w, h) => { hGl(s.number, OP.renderbufferStorage, t >>> 0, n | 0, f >>> 0, w | 0, h | 0); },
  texStorage2D: (s, t, n, f, w, h) => { hGl(s.number, OP.texStorage, false, t >>> 0, n | 0, f >>> 0, w | 0, h | 0, 1); },
  texStorage3D: (s, t, n, f, w, h, d) => { hGl(s.number, OP.texStorage, true, t >>> 0, n | 0, f >>> 0, w | 0, h | 0, d | 0); },
  texImage3D: (s, ...a) => upload(s, true, false, 'texImage3D', a),
  texSubImage3D: (s, ...a) => upload(s, true, true, 'texSubImage3D', a),
  copyTexSubImage3D: (s, t, l, x, y, z, a, b, w, h) => { hGl(s.number, OP.copyTexSub, t >>> 0, l | 0, x | 0, y | 0, z | 0, a | 0, b | 0, w | 0, h | 0, true); },
  compressedTexImage3D: (s, ...a) => packed(s, true, false, 'compressedTexImage3D', a),
  compressedTexSubImage3D: (s, ...a) => packed(s, true, true, 'compressedTexSubImage3D', a),
  vertexAttribI4i: (s, i, ...v) => { hGl(s.number, OP.vertexAttrib, i >>> 0, 1, ...v.slice(0, 4).map((x) => x >>> 0)); },
  vertexAttribI4ui: (s, i, ...v) => { hGl(s.number, OP.vertexAttrib, i >>> 0, 2, ...v.slice(0, 4).map((x) => x >>> 0)); },
  vertexAttribI4iv(s, i, v) { const l = listOf(v, Int32Array); if (l.length < 4) say(s, BAD_VALUE); else hGl(s.number, OP.vertexAttrib, i >>> 0, 1, ...Array.from(l.subarray(0, 4), (x) => x >>> 0)); },
  vertexAttribI4uiv(s, i, v) { const l = listOf(v, Uint32Array); if (l.length < 4) say(s, BAD_VALUE); else hGl(s.number, OP.vertexAttrib, i >>> 0, 2, ...l.subarray(0, 4)); },
  vertexAttribIPointer: (s, i, n, t, stride, at) => { hGl(s.number, OP.vertexAttribPointer, i >>> 0, n | 0, t >>> 0, false, stride | 0, toLong(at), true); },
  drawArraysInstanced: (s, m, first, n, k) => drawn(s, m >>> 0, first | 0, n | 0, 0, k | 0),
  drawElementsInstanced: (s, m, n, t, at, k) => drawn(s, m >>> 0, toLong(at), n | 0, (t >>> 0) || 1, k | 0),
  drawRangeElements(s, m, a, b, n, t, at) { if (b >>> 0 < a >>> 0) say(s, BAD_VALUE); else drawn(s, m >>> 0, toLong(at), n | 0, (t >>> 0) || 1, 1); },
  drawBuffers: (s, l) => { hGl(s.number, OP.drawBuffers, ...sequence(l, (v) => v >>> 0)); },
  clearBufferfi(s, b, d, z, n) { bitsF[0] = z; hGl(s.number, OP.clearBuffer, b >>> 0, d | 0, bitsU[0], n >>> 0, 0, 0, 3); pay(s); },
  getQuery(s, t, p) { return objectOf(s, hGl(s.number, OP.getQuery, t >>> 0, p >>> 0)); },
  samplerParameteri(s, o, p, v) { const n = arg(s, 'm', o); v |= 0; if (n !== WRONG) hGl(s.number, OP.samplerParameter, n, p >>> 0, v, v); },
  samplerParameterf(s, o, p, v) { const n = arg(s, 'm', o); v = Math.fround(v); if (n !== WRONG) hGl(s.number, OP.samplerParameter, n, p >>> 0, v, v | 0); },
  fenceSync: (s, c, f) => made(s, 8, hGl(s.number, OP.fenceSync, c >>> 0, f >>> 0)),
  pauseTransformFeedback: (s) => { hGl(s.number, OP.pauseTransformFeedback, true); },
  resumeTransformFeedback: (s) => { hGl(s.number, OP.pauseTransformFeedback, false); },
  transformFeedbackVaryings(s, p, l, m) { const n = arg(s, 'p', p), names = sequence(l, str); if (n !== WRONG) hGl(s.number, OP.transformFeedbackVaryings, n, m >>> 0, ...names); },
  getTransformFeedbackVarying(s, p, i) { const n = arg(s, 'p', p); return n === WRONG ? null : info(hGl(s.number, OP.getTransformFeedbackVarying, n, i >>> 0)); },
  getIndexedParameter(s, t, i) { t >>>= 0; const r = hGl(s.number, OP.getIndexedParameter, t, i >>> 0); return t === 0x8A28 || t === 0x8C8F ? objectOf(s, r) : r; },
  getUniformIndices(s, p, l) { const n = arg(s, 'p', p), names = sequence(l, str); return n === WRONG ? null : hGl(s.number, OP.getUniformIndices, n, ...names); },
  getActiveUniforms(s, p, l, what) { const n = arg(s, 'p', p), i = sequence(l, (v) => v >>> 0); return n === WRONG ? null : hGl(s.number, OP.getActiveUniforms, n, what >>> 0, ...i); },
  getActiveUniformBlockParameter(s, p, i, what) { const n = arg(s, 'p', p); if (n === WRONG) return null; const r = hGl(s.number, OP.getActiveUniformBlockParameter, n, i >>> 0, what >>> 0); return Array.isArray(r) ? new Uint32Array(r) : r; },
  createQuery: (s) => made(s, 6, hGl(s.number, OP.create, 6)), createSampler: (s) => made(s, 7, hGl(s.number, OP.create, 7)),
  createTransformFeedback: (s) => made(s, 9, hGl(s.number, OP.create, 9)), createVertexArray: (s) => made(s, 10, hGl(s.number, OP.create, 10)),
};
[['Query', 6], ['Sampler', 7], ['Sync', 8], ['TransformFeedback', 9], ['VertexArray', 10]].forEach(([name, i]) => objectFunctions(SECOND, i, name));
for (const [k, kind] of [['f', 0], ['i', 1], ['ui', 2]]) SECOND[`clearBuffer${k}v`] = (s, b, d, v, from = 0) => {
  b >>>= 0;
  const l = listOf(v, LISTS[kind]), at = toLong(from), n = b === 0x1800 ? 4 : 1;
  if (at < 0 || at + n > l.length) { say(s, BAD_VALUE); return; }
  hGl(s.number, OP.clearBuffer, b, d | 0, ...new Uint32Array(l.slice(at, at + 4).buffer), ...Array(4 - Math.min(4, l.length - at)).fill(0), kind);
  pay(s);
};
for (let n = 1; n <= 4; n++) {
  SECOND[`uniform${n}ui`] = (s, l, ...v) => setUniform(s, l, 2, 1, n, false, new Uint32Array(v.slice(0, n)).buffer);
  SECOND[`uniform${n}uiv`] = (s, l, v, from, len) => setUniform(s, l, 2, 1, n, false, part(listOf(v, Uint32Array), from, len));
  for (let r = 2; n > 1 && r <= 4; r++) if (r !== n) SECOND[`uniformMatrix${n}x${r}fv`] = (s, l, t, v, from, len) => setUniform(s, l, 0, n, r, !!t, part(listOf(v, Float32Array), from, len));
}

// ---- the extensions

const multi = (s, n, lists, f) => {
  n |= 0;
  if (n < 0) { say(s, BAD_VALUE); return; }
  const l = lists.map(([v, from]) => [listOf(v, Int32Array), from >>> 0]);
  if (l.some(([v, from]) => from + n > v.length)) { say(s, BAD_OPERATION); return; }
  for (let i = 0; i < n; i++) f(...l.map(([v, from]) => v[from + i]));
};
const EXTENSIONS = {
  ANGLE_instanced_arrays: (s) => ({
    VERTEX_ATTRIB_ARRAY_DIVISOR_ANGLE: 0x88FE,
    drawArraysInstancedANGLE(m, first, n, k) { SECOND.drawArraysInstanced(s, m, first, n, k); }, drawElementsInstancedANGLE(m, n, t, at, k) { SECOND.drawElementsInstanced(s, m, n, t, at, k); },
    vertexAttribDivisorANGLE(i, d) { hGl(s.number, OP.vertexAttribDivisor, i >>> 0, d >>> 0); },
  }),
  EXT_blend_minmax: () => ({ MIN_EXT: 0x8007, MAX_EXT: 0x8008 }),
  EXT_color_buffer_half_float: () => ({ RGBA16F_EXT: 0x881A, RGB16F_EXT: 0x881B, FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE_EXT: 0x8211, UNSIGNED_NORMALIZED_EXT: 0x8C17 }),
  WEBGL_color_buffer_float: () => ({ RGBA32F_EXT: 0x8814, FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE_EXT: 0x8211, UNSIGNED_NORMALIZED_EXT: 0x8C17 }),
  EXT_sRGB: () => ({ SRGB_EXT: 0x8C40, SRGB_ALPHA_EXT: 0x8C42, SRGB8_ALPHA8_EXT: 0x8C43, FRAMEBUFFER_ATTACHMENT_COLOR_ENCODING_EXT: 0x8210 }),
  EXT_texture_filter_anisotropic: () => ({ TEXTURE_MAX_ANISOTROPY_EXT: 0x84FE, MAX_TEXTURE_MAX_ANISOTROPY_EXT: 0x84FF }),
  OES_standard_derivatives: () => ({ FRAGMENT_SHADER_DERIVATIVE_HINT_OES: 0x8B8B }),
  OES_texture_half_float: () => ({ HALF_FLOAT_OES: 0x8D61 }),
  OES_vertex_array_object: (s) => ({
    VERTEX_ARRAY_BINDING_OES: 0x85B5,
    createVertexArrayOES() { return SECOND.createVertexArray(s); }, deleteVertexArrayOES(o) { SECOND.deleteVertexArray(s, o); }, isVertexArrayOES(o) { return SECOND.isVertexArray(s, o); },
    bindVertexArrayOES(o) { const n = arg(s, 'V', o); if (n !== WRONG) hGl(s.number, OP.bindVertexArray, n); },
  }),
  WEBGL_compressed_texture_s3tc: () => ({ COMPRESSED_RGB_S3TC_DXT1_EXT: 0x83F0, COMPRESSED_RGBA_S3TC_DXT1_EXT: 0x83F1, COMPRESSED_RGBA_S3TC_DXT3_EXT: 0x83F2, COMPRESSED_RGBA_S3TC_DXT5_EXT: 0x83F3 }),
  WEBGL_compressed_texture_s3tc_srgb: () => ({ COMPRESSED_SRGB_S3TC_DXT1_EXT: 0x8C4C, COMPRESSED_SRGB_ALPHA_S3TC_DXT1_EXT: 0x8C4D, COMPRESSED_SRGB_ALPHA_S3TC_DXT3_EXT: 0x8C4E, COMPRESSED_SRGB_ALPHA_S3TC_DXT5_EXT: 0x8C4F }),
  WEBGL_debug_renderer_info: () => ({ UNMASKED_VENDOR_WEBGL: 0x9245, UNMASKED_RENDERER_WEBGL: 0x9246 }),
  WEBGL_debug_shaders: (s) => ({ getTranslatedShaderSource(o) { const n = arg(s, 'h', o); return n === WRONG ? '' : hGl(s.number, OP.getShaderSource, n) ?? ''; } }),
  WEBGL_depth_texture: () => ({ UNSIGNED_INT_24_8_WEBGL: 0x84FA }),
  WEBGL_draw_buffers(s) {
    const o = {};
    for (let i = 0; i < 16; i++) { o[`COLOR_ATTACHMENT${i}_WEBGL`] = 0x8CE0 + i; o[`DRAW_BUFFER${i}_WEBGL`] = 0x8825 + i; }
    return { ...o, MAX_COLOR_ATTACHMENTS_WEBGL: 0x8CDF, MAX_DRAW_BUFFERS_WEBGL: 0x8824, drawBuffersWEBGL(l) { SECOND.drawBuffers(s, l); } };
  },
  WEBGL_lose_context: (s) => ({ loseContext() { loseContext(s); }, restoreContext() { restoreContext(s); } }),
  WEBGL_multi_draw: (s) => ({
    multiDrawArraysWEBGL(m, a, ao, c, co, n) { multi(s, n, [[a, ao], [c, co]], (x, y) => COMMON.drawArrays(s, m, x, y)); },
    multiDrawElementsWEBGL(m, c, co, t, a, ao, n) { multi(s, n, [[c, co], [a, ao]], (x, y) => COMMON.drawElements(s, m, x, t, y)); },
    multiDrawArraysInstancedWEBGL(m, a, ao, c, co, k, ko, n) { multi(s, n, [[a, ao], [c, co], [k, ko]], (x, y, z) => SECOND.drawArraysInstanced(s, m, x, y, z)); },
    multiDrawElementsInstancedWEBGL(m, c, co, t, a, ao, k, ko, n) { multi(s, n, [[c, co], [a, ao], [k, ko]], (x, y, z) => SECOND.drawElementsInstanced(s, m, x, t, y, z)); },
  }),
};
function newExtension(s, name) {
  const members = EXTENSIONS[name]?.(s) ?? {}, proto = {};
  for (const k of rOwnKeys(members)) oDefine(proto, k, { value: members[k], writable: typeof members[k] === 'function', enumerable: true, configurable: typeof members[k] === 'function' });
  oDefine(proto, Symbol.toStringTag, { value: name, configurable: true });
  return oCreate(proto);
}

// ---- the contexts

class WebGLRenderingContext { constructor() { illegal(); } }
class WebGL2RenderingContext { constructor() { illegal(); } }
const SPACES = ['srgb', 'display-p3'];
const ATTRIBUTES = {
  get canvas() { return G(this).canvas.self; },
  get drawingBufferWidth() { const s = G(this); return hGl(s.number, OP.drawingSize)?.[0] ?? 0; }, get drawingBufferHeight() { const s = G(this); return hGl(s.number, OP.drawingSize)?.[1] ?? 0; },
  get drawingBufferFormat() { return G(this).attributes.alpha ? 0x8058 : 0x8051; },
  get drawingBufferColorSpace() { return G(this).space; }, set drawingBufferColorSpace(v) { const s = G(this), t = str(v); if (SPACES.includes(t)) s.space = t; },
  get unpackColorSpace() { return G(this).unpackSpace; }, set unpackColorSpace(v) { const s = G(this), t = str(v); if (SPACES.includes(t)) s.unpackSpace = t; },
};
const namesOf = (t) => { const w = t.split(' '), o = {}; for (let i = 0; i < w.length; i += 2) o[w[i]] = parseInt(w[i + 1], 36); return o; };
const names1 = namesOf(WEBGL1_NAMES);
const both = new Map([...least1, ...least2]);
for (const X of [WebGLRenderingContext, WebGL2RenderingContext]) { mixin([X], ATTRIBUTES); simple(X, VOID_1, least1); simple(X, RAW_1, least1, true); own(X, COMMON, least1); }
simple(WebGL2RenderingContext, VOID_2, both);
simple(WebGL2RenderingContext, RAW_2, both, true);
own(WebGL2RenderingContext, SECOND, both);
idl(WebGLRenderingContext, { constants: names1 });
idl(WebGL2RenderingContext, { constants: { ...names1, ...namesOf(WEBGL2_NAMES) } });

/** The attributes as a script asked for them. */
function readAttributes(d) {
  const b = (k, or) => { const v = d[k]; return v === undefined ? or : !!v; };
  const o = { alpha: b('alpha', true), antialias: b('antialias', true), depth: b('depth', true), desynchronized: b('desynchronized', false), failIfMajorPerformanceCaveat: b('failIfMajorPerformanceCaveat', false) };
  o.powerPreference = kit.oneOf(d.powerPreference, ['default', 'low-power', 'high-performance'], 'default');
  return { ...o, premultipliedAlpha: b('premultipliedAlpha', true), preserveDrawingBuffer: b('preserveDrawingBuffer', false), stencil: b('stencil', false) };
}
const start = (s) => { const a = s.attributes; hGlNew(s.number, s.v2, a.alpha, a.depth, a.stencil, a.premultipliedAlpha, a.preserveDrawingBuffer); };
function newGl(canvas, kind, options) {
  const attributes = readAttributes(typeof options === 'object' && options !== null ? options : {});
  // (Reading the options may have run a script that took the canvas.)
  if (canvas.context) return null;
  // Edges are not smoothed, and the page may know.
  attributes.antialias = false;
  const [w, h] = kit.canvasSize(canvas), number = hCNew(w, h, !attributes.alpha), v2 = kind === 'webgl2';
  const s = { webgl: true, v2, canvas, number, attributes, objects: new Map(), extensions: new Map(), lost: false, restorable: false, world: 0, space: 'srgb', unpackSpace: 'srgb', tone: 'standard', drawing: { number, tainted: false, now: {}, stack: [] } };
  kit.keptNumber(s, number);
  canvas.drawing = s.drawing;
  start(s);
  if (canvas.k === ELEMENT) hCShow(number, canvas.id);
  return brand(oCreate((v2 ? WebGL2RenderingContext : WebGLRenderingContext).prototype), s);
}
const tell = (s, type) => { const t = s.canvas.self, e = makeEvent(WebGLContextEvent, type, { cancelable: true, statusMessage: '' }); return dispatch(S(t), t, e); };
function loseContext(s) {
  if (s.lost) { say(s, BAD_OPERATION); return; }
  hGl(s.number, OP.lose);
  s.lost = true;
  s.restorable = false;
  addTimer(() => { s.restorable = !tell(s, 'webglcontextlost'); }, 0, false, []);
}
function restoreContext(s) {
  if (!s.lost || !s.restorable) { say(s, BAD_OPERATION); return; }
  addTimer(() => {
    if (!s.lost) return;
    start(s);
    s.lost = false;
    s.world++;
    s.objects.clear();
    tell(s, 'webglcontextrestored');
  }, 0, false, []);
}
return { newGl };
}
