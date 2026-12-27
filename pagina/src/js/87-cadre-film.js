// The pictures of a film as objects (WebCodecs: VideoFrame, VideoColorSpace) and MediaStreamTrackProcessor, which gives
// them one by one from a track (Media Capture Transform). Here only the pictures: nothing is coded or decoded.

let frameParts = null;
const frameKit = () => (frameParts ??= makeFrameKit());
lazy('VideoFrame VideoColorSpace MediaStreamTrackProcessor', frameKit);

function makeFrameKit() {
// planes: [bytes per sample, how many samples together, columns per sample, rows per sample]
const FORMATS = {
  I420: [[1, 1, 1, 1], [1, 1, 2, 2], [1, 1, 2, 2]], I420A: [[1, 1, 1, 1], [1, 1, 2, 2], [1, 1, 2, 2], [1, 1, 1, 1]],
  I422: [[1, 1, 1, 1], [1, 1, 2, 1], [1, 1, 2, 1]], I422A: [[1, 1, 1, 1], [1, 1, 2, 1], [1, 1, 2, 1], [1, 1, 1, 1]],
  I444: [[1, 1, 1, 1], [1, 1, 1, 1], [1, 1, 1, 1]], I444A: [[1, 1, 1, 1], [1, 1, 1, 1], [1, 1, 1, 1], [1, 1, 1, 1]],
  NV12: [[1, 1, 1, 1], [1, 2, 2, 2]],
  RGBA: [[1, 4, 1, 1]], RGBX: [[1, 4, 1, 1]], BGRA: [[1, 4, 1, 1]], BGRX: [[1, 4, 1, 1]],
};
for (const b of ['P10', 'P12']) for (const f of ['I420', 'I420A', 'I422', 'I422A', 'I444', 'I444A']) FORMATS[f.endsWith('A') ? `${f.slice(0, -1)}A${b}` : `${f}${b}`] = FORMATS[f].map(([, n, c, r]) => [2, n, c, r]);
const RGB = new Set(['RGBA', 'RGBX', 'BGRA', 'BGRX']);
const hasAlpha = (f) => f === 'RGBA' || f === 'BGRA' || /A(?:P1[02])?$/.test(f) && f.startsWith('I');
const formatArg = (v) => { const f = str(v); if (!(f in FORMATS)) throw new TypeError(`'${f}' is not a VideoPixelFormat`); return f; };
const PRIMARIES = ['bt709', 'bt470bg', 'smpte170m', 'bt2020', 'smpte432'], TRANSFERS = ['bt709', 'smpte170m', 'iec61966-2-1', 'linear', 'pq', 'hlg'], MATRICES = ['rgb', 'bt709', 'bt470bg', 'smpte170m', 'bt2020-ncl'];
const enumOrNull = (v, list, what) => { if (v === undefined || v === null) return null; const t = str(v); if (!list.includes(t)) throw new TypeError(`'${t}' is not a ${what}`); return t; };

class VideoColorSpace {
  constructor(init = undefined) {
    const d = dict(init);
    brand(this, { colorSpace: true, fullRange: d.fullRange === undefined || d.fullRange === null ? null : !!d.fullRange, matrix: enumOrNull(d.matrix, MATRICES, 'VideoMatrixCoefficients'), primaries: enumOrNull(d.primaries, PRIMARIES, 'VideoColorPrimaries'), transfer: enumOrNull(d.transfer, TRANSFERS, 'VideoTransferCharacteristics') });
  }
  get primaries() { return CS(this).primaries; } get transfer() { return CS(this).transfer; } get matrix() { return CS(this).matrix; } get fullRange() { return CS(this).fullRange; }
  toJSON() { const s = CS(this); return { fullRange: s.fullRange, matrix: s.matrix, primaries: s.primaries, transfer: s.transfer }; }
}
const CS = (o) => { const s = branded(o) ? S(o) : null; if (!s?.colorSpace) throw new TypeError('Illegal invocation'); return s; };
idl(VideoColorSpace);
const newSpace = (d) => brand(oCreate(VideoColorSpace.prototype), { colorSpace: true, fullRange: null, matrix: null, primaries: null, transfer: null, ...d });
const SRGB = { primaries: 'bt709', transfer: 'iec61966-2-1', matrix: 'rgb', fullRange: true }, REC709 = { primaries: 'bt709', transfer: 'bt709', matrix: 'bt709', fullRange: false };

const F = (o) => { const s = branded(o) ? S(o) : null; if (!s?.videoFrame) throw new TypeError('Illegal invocation'); return s; };
const live = (o) => { const s = F(o); if (s.closed) fail('InvalidStateError', 'The frame is closed'); return s; };
const whole32 = (v, what) => { const n = +v; if (!Number.isFinite(n)) throw new TypeError(`${what} is not a finite number`); const t = Math.trunc(n); if (t < 0 || t > 4294967295) throw new TypeError(`${what} is out of range`); return t; };
const time = (v) => { const n = +v; if (!Number.isFinite(n)) throw new TypeError('The time is not a finite number'); return Math.trunc(n); };
/** DOMRectInit → [x, y, w, h], checked against the coded size and the samples of the format. */
function rectArg(v, f, cw, ch) {
  const d = dict(v), r = ['x', 'y', 'width', 'height'].map((k) => { const n = +(d[k] ?? 0); if (!Number.isFinite(n)) throw new TypeError('The rectangle is not finite'); return n; });
  const [x, y, w, h] = r;
  if (w <= 0 || h <= 0 || x < 0 || y < 0 || x + w > cw || y + h > ch) throw new TypeError('The rectangle is not inside the frame');
  if (r.some((n) => !Number.isInteger(n))) throw new TypeError('The rectangle is not in whole pixels');
  for (const [, , c, rr] of FORMATS[f]) if (x % c !== 0 || y % rr !== 0) throw new TypeError('The rectangle does not begin on a whole sample');
  return r;
}
/** Where each plane of a rectangle goes: [{ offset, stride, rows, width (bytes) }], and the bytes needed. */
function layoutOf(f, [x, y, w, h], given) {
  const planes = FORMATS[f];
  if (given !== undefined && given.length !== planes.length) throw new TypeError('The layout has the wrong number of planes');
  const out = [];
  let end = 0, size = 0;
  for (let i = 0; i < planes.length; i++) {
    const [b, n, c, r] = planes[i], width = Math.ceil((x + w) / c) * n * b - Math.floor(x / c) * n * b, rows = Math.ceil((y + h) / r) - Math.floor(y / r);
    let offset = end, stride = width;
    if (given !== undefined) {
      const g = dict(given[i]);
      offset = whole32(g.offset ?? 0, 'offset'); stride = whole32(g.stride ?? 0, 'stride');
      if (stride < width) throw new TypeError('A stride is smaller than a row');
    }
    out.push({ offset, stride, rows, width, sx: Math.floor(x / c) * n * b, sy: Math.floor(y / r) });
    end = offset + stride * rows;
    if (end > 4294967295) throw new TypeError('The layout goes past what can be addressed');
    size = Math.max(size, end);
  }
  // Planes may not cross.
  for (let i = 0; i < out.length; i++) for (let j = i + 1; j < out.length; j++) {
    const a = out[i], b = out[j], ae = a.offset + a.stride * (a.rows - 1) + a.width, be = b.offset + b.stride * (b.rows - 1) + b.width;
    if (a.offset < be && b.offset < ae) throw new TypeError('Two planes of the layout cross');
  }
  return { planes: out, size };
}
const layoutsArg = (v) => (v === undefined ? undefined : [...v]);

class VideoFrame {
  constructor(source, init = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const buf = typeof source === 'object' && source !== null && (ArrayBuffer.isView(source) || ['[object ArrayBuffer]', '[object SharedArrayBuffer]'].includes(Object.prototype.toString.call(source)));
    brand(this, buf ? fromBuffer(source, init) : fromImage(source, init));
  }
  get format() { const s = F(this); return s.closed ? null : s.format; }
  get codedWidth() { const s = F(this); return s.closed ? 0 : s.cw; } get codedHeight() { const s = F(this); return s.closed ? 0 : s.ch; }
  get codedRect() { const s = F(this); return s.closed ? null : new win.DOMRectReadOnly(0, 0, s.cw, s.ch); }
  get visibleRect() { const s = F(this); return s.closed ? null : new win.DOMRectReadOnly(...s.visible); }
  get rotation() { return F(this).rotation; } get flip() { return F(this).flip; }
  get displayWidth() { const s = F(this); return s.closed ? 0 : s.dw; } get displayHeight() { const s = F(this); return s.closed ? 0 : s.dh; }
  get duration() { return F(this).duration; } get timestamp() { return F(this).timestamp; }
  get colorSpace() { const s = F(this); return s.closed ? newSpace({}) : newSpace(s.space); }
  metadata() { return { ...live(this).metadata }; }
  allocationSize(options = undefined) { const s = live(this), o = copyOptions(s, options); return o.layout.size; }
  copyTo(destination, options = undefined) {
    try {
      const s = live(this), o = copyOptions(s, options);
      const view = ArrayBuffer.isView(destination) ? new Uint8Array(destination.buffer, destination.byteOffset, destination.byteLength) : new Uint8Array(destination);
      if (view.byteLength < o.layout.size) throw new TypeError('The destination is too small');
      if (o.format !== s.format) { const px = rgbaOf(s, o.rect); writeRgb(view, o.layout.planes[0], px, o.rect[2], o.rect[3], o.format); } else copyPlanes(s, view, o);
      return Promise.resolve(o.layout.planes.map((p) => ({ offset: p.offset, stride: p.stride })));
    } catch (x) { return Promise.reject(x); }
  }
  clone() { const s = live(this); return brand(oCreate(VideoFrame.prototype), { ...s, picture: undefined }); }
  close() { const s = F(this); s.closed = true; s.bytes = null; s.picture = undefined; }
}
idl(VideoFrame);
/** What `allocationSize` / `copyTo` were asked: the rectangle, the layout, the format. */
function copyOptions(s, options) {
  const d = dict(options), format = d.format === undefined ? s.format : formatArg(d.format);
  if (format !== s.format && (!RGB.has(format))) fail('NotSupportedError', 'Only RGB formats can be made from another one');
  if (d.colorSpace !== undefined && !['srgb', 'display-p3'].includes(str(d.colorSpace))) throw new TypeError('Not a PredefinedColorSpace');
  const rect = d.rect === undefined ? s.visible : rectArg(d.rect, s.format, s.cw, s.ch);
  return { format, rect, layout: layoutOf(format, rect, layoutsArg(d.layout)) };
}
function copyPlanes(s, view, o) {
  const own = layoutOf(s.format, [0, 0, s.cw, s.ch], undefined).planes;
  o.layout.planes.forEach((p, i) => {
    const from = s.layout[i] ?? own[i];
    for (let r = 0; r < p.rows; r++) {
      const at = from.offset + (p.sy + r) * from.stride + p.sx;
      view.set(s.bytes.subarray(at, at + p.width), p.offset + r * p.stride);
    }
  });
}
function writeRgb(view, p, px, w, h, format) {
  const bgr = format.startsWith('BGR'), x = format.endsWith('X');
  for (let r = 0; r < h; r++) for (let c = 0; c < w; c++) {
    const i = (r * w + c) * 4, o = p.offset + r * p.stride + c * 4;
    view[o] = px[i + (bgr ? 2 : 0)]; view[o + 1] = px[i + 1]; view[o + 2] = px[i + (bgr ? 0 : 2)]; view[o + 3] = x ? 255 : px[i + 3];
  }
}
/** The pixels of a rectangle as RGBA (Y′CbCr made RGB after the frame's matrix and range). */
function rgbaOf(s, [x0, y0, w, h]) {
  const out = new Uint8ClampedArray(w * h * 4), f = s.format, planes = FORMATS[f], own = s.layout;
  const sample = (i, x, y) => { const [b, n, c, r] = planes[i], p = own[i], o = p.offset + Math.floor(y / r) * p.stride + Math.floor(x / c) * n * b; return b === 2 ? s.bytes[o] | s.bytes[o + 1] << 8 : s.bytes[o]; };
  if (RGB.has(f)) {
    const bgr = f.startsWith('BGR'), keep = f.endsWith('A');
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const p = own[0], o = p.offset + (y0 + y) * p.stride + (x0 + x) * 4, i = (y * w + x) * 4;
      out[i] = s.bytes[o + (bgr ? 2 : 0)]; out[i + 1] = s.bytes[o + 1]; out[i + 2] = s.bytes[o + (bgr ? 0 : 2)]; out[i + 3] = keep ? s.bytes[o + 3] : 255;
    }
    return out;
  }
  const depth = planes[0][0] === 2 ? (f.endsWith('10') ? 10 : 12) : 8, scale = 255 / ((1 << depth) - 1);
  const m = s.space.matrix === 'bt470bg' || s.space.matrix === 'smpte170m' ? [0.299, 0.114] : s.space.matrix === 'bt2020-ncl' ? [0.2627, 0.0593] : [0.2126, 0.0722];
  const full = !!s.space.fullRange, [kr, kb] = m, kg = 1 - kr - kb;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const X = x0 + x, Y = y0 + y, i = (y * w + x) * 4;
    let l = sample(0, X, Y) * scale, u, v;
    if (f === 'NV12') { const p = own[1], o = p.offset + Math.floor(Y / 2) * p.stride + Math.floor(X / 2) * 2; u = s.bytes[o]; v = s.bytes[o + 1]; } else { u = sample(1, X, Y) * scale; v = sample(2, X, Y) * scale; }
    let yy = full ? l / 255 : (l - 16) / 219, pb = full ? (u - 128) / 255 : (u - 128) / 224, pr = full ? (v - 128) / 255 : (v - 128) / 224;
    const r = yy + 2 * (1 - kr) * pr, b = yy + 2 * (1 - kb) * pb, g = (yy - kr * r - kb * b) / kg;
    out[i] = Math.round(r * 255); out[i + 1] = Math.round(g * 255); out[i + 2] = Math.round(b * 255);
    out[i + 3] = planes.length === 4 ? Math.round(sample(3, X, Y) * scale) : 255;
  }
  return out;
}
/** The common part of both constructors: the rectangle shown, the size shown, the times. */
function finishInit(s, d, defaults) {
  if (d.visibleRect !== undefined) s.visible = rectArg(d.visibleRect, s.format, s.cw, s.ch);
  else s.visible = defaults.visible ?? [0, 0, s.cw, s.ch];
  const rot = d.rotation === undefined ? defaults.rotation ?? 0 : ((Math.round(+d.rotation / 90) * 90) % 360 + 360) % 360;
  if (d.rotation !== undefined && (!Number.isFinite(+d.rotation))) throw new TypeError('The rotation is not finite');
  s.rotation = defaults.rotation === undefined || d.rotation === undefined ? rot : (defaults.rotation + rot) % 360;
  s.flip = d.flip === undefined ? defaults.flip ?? false : !!d.flip !== !!defaults.flip;
  if ((d.displayWidth === undefined) !== (d.displayHeight === undefined)) throw new TypeError('Give both displayWidth and displayHeight, or neither');
  if (d.displayWidth !== undefined) {
    s.dw = whole32(d.displayWidth, 'displayWidth'); s.dh = whole32(d.displayHeight, 'displayHeight');
    if (s.dw === 0 || s.dh === 0) throw new TypeError('The size shown cannot be zero');
  } else if (defaults.dw !== undefined && d.visibleRect === undefined) { s.dw = defaults.dw; s.dh = defaults.dh; } else if (defaults.dw !== undefined) {
    // A new rectangle of a frame shown wider or taller than it is keeps that scale.
    const [, , ow, oh] = defaults.visible, turned = defaults.rotation === 90 || defaults.rotation === 270, [sw, sh] = turned ? [defaults.dh / ow, defaults.dw / oh] : [defaults.dw / ow, defaults.dh / oh];
    const [, , w, h] = s.visible;
    s.dw = Math.round(w * sw); s.dh = Math.round(h * sh);
    if (s.dw === 0 || s.dh === 0) throw new TypeError('The size shown would be zero');
  } else {
    const [, , w, h] = s.visible, turned = s.rotation === 90 || s.rotation === 270;
    s.dw = turned ? h : w; s.dh = turned ? w : h;
  }
  s.duration = d.duration === undefined || d.duration === null ? defaults.duration ?? null : whole32(d.duration, 'duration');
  s.metadata = d.metadata === undefined ? defaults.metadata ?? {} : { ...dict(d.metadata) };
  return s;
}
function fromBuffer(data, init) {
  const d = dict(init);
  if (d.format === undefined || d.codedWidth === undefined || d.codedHeight === undefined || d.timestamp === undefined) throw new TypeError('format, codedWidth, codedHeight and timestamp are needed');
  const format = formatArg(d.format), cw = whole32(d.codedWidth, 'codedWidth'), ch = whole32(d.codedHeight, 'codedHeight');
  if (cw === 0 || ch === 0) throw new TypeError('The frame has no size');
  const timestamp = time(d.timestamp);
  const lay = layoutOf(format, [0, 0, cw, ch], layoutsArg(d.layout)), b = bytesOfBuffer(data);
  if (b.byteLength < lay.size) throw new TypeError('The data is smaller than the frame');
  const space = RGB.has(format) ? { ...SRGB } : { ...REC709 };
  if (d.colorSpace !== undefined) { const c = new VideoColorSpace(d.colorSpace); for (const k of ['primaries', 'transfer', 'matrix', 'fullRange']) if (S(c)[k] !== null) space[k] = S(c)[k]; }
  const s = { videoFrame: true, closed: false, format, cw, ch, timestamp, bytes: b.slice(0, lay.size), layout: lay.planes.map((p) => ({ offset: p.offset, stride: p.stride })), space };
  return finishInit(s, d, {});
}
const bytesOfBuffer = (v) => (ArrayBuffer.isView(v) ? new Uint8Array(v.buffer, v.byteOffset, v.byteLength) : new Uint8Array(v)).slice();
function fromImage(image, init) {
  const k = canvasKit(), d = dict(init);
  if (!(branded(image) && (k.isSource(image) || S(image).videoFrame))) throw new TypeError('The source is not a picture or bytes');
  const src = S(image);
  if (src.videoFrame) {
    if (src.closed) fail('InvalidStateError', 'The frame is closed');
    const s = { ...src, picture: undefined, timestamp: d.timestamp === undefined ? src.timestamp : time(d.timestamp) };
    if (d.alpha === 'discard' && hasAlpha(s.format)) s.format = RGB.has(s.format) ? s.format.replace('A', 'X') : s.format.replace(/A(?=(?:P1[02])?$)/, '');
    return finishInit(s, d, { visible: src.visible, rotation: src.rotation, flip: src.flip, dw: src.dw, dh: src.dh, duration: src.duration, metadata: src.metadata });
  }
  // (A film: only one we play ourselves has its picture here; its frame's time is the timestamp.)
  const own = src.local === 'video' ? src.media && X.ownPicture(src.media) : null;
  if (src.local === 'video' && !own) fail('InvalidStateError', 'The film has no picture here');
  const p = k.sourceOf(image);
  if (p === null || p.w === 0 || p.h === 0) fail('InvalidStateError', 'The picture is not ready');
  if (p.tainted) fail('SecurityError', 'The picture comes from another site');
  if (d.timestamp === undefined && !own) throw new TypeError('A timestamp is needed for a picture');
  const stamp = d.timestamp === undefined ? Math.round(own.time * 1e6) : d.timestamp;
  const c = hCNew(p.w, p.h, false);
  hCDraw(c, k.sourceNumber(p), 0, 0, p.w, p.h, 0, 0, p.w, p.h);
  const px = new Uint8Array(hCRead(c, 0, 0, p.w, p.h) ?? new ArrayBuffer(p.w * p.h * 4));
  hCDrop(c);
  const keep = d.alpha !== 'discard';
  const s = { videoFrame: true, closed: false, format: keep ? 'RGBA' : 'RGBX', cw: p.w, ch: p.h, timestamp: time(stamp), bytes: px, layout: [{ offset: 0, stride: p.w * 4 }], space: { ...SRGB } };
  return finishInit(s, d, {});
}
/** For drawImage / createImageBitmap: { picture, w, h } of the rectangle shown. */
function pictureOf(s) {
  if (s.closed) fail('InvalidStateError', 'The frame is closed');
  if (s.picture === undefined) {
    const [, , w, h] = s.visible;
    let n = hCPicture(w, h, rgbaOf(s, s.visible).buffer);
    // Shown at its display size.
    if (s.dw !== w || s.dh !== h) {
      const c = hCNew(s.dw, s.dh, false);
      hCMatrix(c, s.dw / w, 0, 0, s.dh / h, 0, 0);
      hCDraw(c, n, 0, 0, w, h, 0, 0, w, h);
      hCDrop(n);
      n = hCSnap(c, 0, 0, s.dw, s.dh);
      hCDrop(c);
    }
    s.picture = canvasKit().keptNumber({ number: n }, n);
  }
  return { picture: s.picture, w: s.dw, h: s.dh, tainted: false };
}

// ---- MediaStreamTrackProcessor: the pictures of a canvas's film, as they are drawn

class MediaStreamTrackProcessor {
  constructor(init) {
    if (arguments.length < 1) few(1, arguments.length);
    const d = dict(init), t = d.track;
    if (typeof t !== 'object' || t === null || !branded(t) || !S(t).track) throw new TypeError('not a MediaStreamTrack');
    if (S(t).state === 'ended') throw new TypeError('The track has ended');
    const st = S(t);
    const next = () => new Promise((ok) => { (X.framesWanted ??= new Set()).add(ok); });
    const readable = new win.ReadableStream({
      pull: async (c) => {
        if (st.state === 'ended') { c.close(); return; }
        if (st.kind === 'video' && st.canvasEl) { await next(); if (st.state === 'ended') { c.close(); return; } c.enqueue(new VideoFrame(st.canvasEl, { timestamp: Math.round(hNow() * 1000) })); return; }
        await new Promise(() => {}); // (Other tracks carry nothing here.)
      },
    }, { highWaterMark: 0 });
    brand(this, { processor: true, readable });
  }
  get readable() { const s = S(this); if (!s.processor) throw new TypeError('Illegal invocation'); return s.readable; }
}
idl(MediaStreamTrackProcessor);
return { VideoFrame, pictureOf };
}
