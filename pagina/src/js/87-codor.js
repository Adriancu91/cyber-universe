// The film encoder of WebCodecs (VideoEncoder): VP8, with the encoder of `cyber_media` (bridge `media`, "vp8 encode").
// Pictures of another size or format are brought to I420 of the configured size first. Other codecs are not supported.

let encoderParts = null;
const encoderKit = () => (encoderParts ??= makeEncoderKit());
lazy('VideoEncoder', encoderKit);

function makeEncoderKit() {
const E = (o) => { const s = S(o).videoEncoder; if (!s) throw new TypeError('Illegal invocation'); return s; };
const whole = (v, what) => { const n = +v; if (!Number.isFinite(n) || n < 0 || n > 4294967295) throw new TypeError(`${what} is out of range`); return Math.trunc(n); };
const oneOfArg = (v, list, what) => { const t = str(v); if (!list.includes(t)) throw new TypeError(`'${t}' is not a ${what}`); return t; };
/** VideoEncoderConfig, converted (WebCodecs 7.7); null = not a valid one (7.8 "valid VideoEncoderConfig"). */
function configOf(config) {
  const d = dict(config);
  if (d.codec === undefined) throw new TypeError('`codec` is missing');
  if (d.width === undefined || d.height === undefined) throw new TypeError('`width` and `height` are needed');
  const c = { codec: str(d.codec), width: whole(d.width, 'width'), height: whole(d.height, 'height') };
  for (const k of ['displayWidth', 'displayHeight']) if (d[k] !== undefined) c[k] = whole(d[k], k);
  if (d.bitrate !== undefined) { const n = +d.bitrate; if (!Number.isFinite(n) || n < 0) throw new TypeError('bitrate is out of range'); c.bitrate = Math.trunc(n); }
  if (d.framerate !== undefined) { const n = +d.framerate; if (!Number.isFinite(n)) throw new TypeError('framerate is not finite'); c.framerate = n; }
  if (d.hardwareAcceleration !== undefined) c.hardwareAcceleration = oneOfArg(d.hardwareAcceleration, ['no-preference', 'prefer-hardware', 'prefer-software'], 'HardwareAcceleration');
  if (d.alpha !== undefined) c.alpha = oneOfArg(d.alpha, ['keep', 'discard'], 'AlphaOption');
  if (d.scalabilityMode !== undefined) c.scalabilityMode = str(d.scalabilityMode);
  if (d.bitrateMode !== undefined) c.bitrateMode = oneOfArg(d.bitrateMode, ['constant', 'variable', 'quantizer'], 'VideoEncoderBitrateMode');
  if (d.latencyMode !== undefined) c.latencyMode = oneOfArg(d.latencyMode, ['quality', 'realtime'], 'LatencyMode');
  if (d.contentHint !== undefined) c.contentHint = str(d.contentHint);
  if (/^[\t\n\f\r ]*$/.test(c.codec)) return null;
  if (c.width === 0 || c.height === 0 || c.bitrate === 0) return null;
  if ((c.displayWidth === undefined) !== (c.displayHeight === undefined) || c.displayWidth === 0 || c.displayHeight === 0) return null;
  return c;
}
const checked = (config) => { const c = configOf(config); if (c === null) throw new TypeError('The configuration is not valid'); return c; };
const supported = (c) => c.codec === 'vp8' && (c.scalabilityMode === undefined || c.scalabilityMode === 'L1T1') && c.alpha !== 'keep' && c.width <= 16383 && c.height <= 16383 && c.width * c.height <= 36000000;
/** The quality of our encoder for a bitrate (as for MediaRecorder), per pixel at 30 frames a second. */
const qualityOf = (c) => {
  if (c.bitrateMode === 'quantizer') return 0.8;
  const bits = c.bitrate ?? 2500000, perPixel = bits / ((c.framerate ?? 30) * c.width * c.height);
  return Math.min(0.95, Math.max(0.3, 0.8 + Math.log2(Math.max(perPixel, 1e-6) / 0.1) * 0.1));
};
let encoders = 0;
function closeWith(s, e) {
  resetWith(s, e);
  s.state = 'closed';
  if (e.name !== 'AbortError') { try { rApply(s.error, undefined, [e]); } catch (x) { win.reportError(x); } }
}
function resetWith(s, e) {
  s.state = 'unconfigured';
  if (s.id) { hMedia('vp8 encoder drop', s.id); s.id = 0; }
  for (const w of s.work) if (w.frame) w.frame.close();
  s.work = [];
  s.generation++;
  s.planned = false;
  if (s.queueSize > 0) { s.queueSize = 0; dequeued(s); }
  for (const p of s.flushes.splice(0)) p.reject(e);
}
function dequeued(s) {
  if (s.dequeuePlanned) return;
  s.dequeuePlanned = true;
  addTimer(() => { s.dequeuePlanned = false; dispatch(S(s.self), s.self, makeEvent(Event, 'dequeue')); }, 0, false, []);
}
/** The picture of a frame as I420 of w x h (or as RGBA of w x h, then `rgba`). */
function pictureOf(frame, w, h) {
  const vw = frame.visibleRect.width, vh = frame.visibleRect.height, f = frame.format;
  if ((f === 'I420' || f === 'I420A') && vw === w && vh === h) {
    const b = new Uint8Array(frame.allocationSize());
    frame.copyTo(b);
    return { px: b.subarray(0, w * h + 2 * Math.ceil(w / 2) * Math.ceil(h / 2)).slice(), rgba: false, space: frame.colorSpace.toJSON() };
  }
  const src = new Uint8Array(vw * vh * 4);
  frame.copyTo(src, { format: 'RGBA' });
  // (Our RGB to YUV is that of BT.601, in the limited range.)
  const space = { primaries: 'smpte170m', transfer: 'smpte170m', matrix: 'smpte170m', fullRange: false };
  if (vw === w && vh === h) return { px: src, rgba: true, space };
  // (Another size: the nearest pixel.)
  const out = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) {
    const sy = Math.min(vh - 1, Math.floor((y + 0.5) * vh / h));
    for (let x = 0; x < w; x++) { const sx = Math.min(vw - 1, Math.floor((x + 0.5) * vw / w)), i = (sy * vw + sx) * 4, o = (y * w + x) * 4; out[o] = src[i]; out[o + 1] = src[i + 1]; out[o + 2] = src[i + 2]; out[o + 3] = 255; }
  }
  return { px: out, rgba: true, space };
}
function plan(s) {
  if (s.planned) return;
  s.planned = true;
  const generation = s.generation;
  addTimer(() => {
    s.planned = false;
    if (generation !== s.generation || s.state === 'closed') return;
    const w = s.work.shift();
    if (w === undefined) return;
    if (s.work.length) plan(s);
    if (w.kind === 'configure') {
      if (!supported(w.config)) return closeWith(s, new DOMException('The configuration is not supported', 'NotSupportedError'));
      if (s.id) hMedia('vp8 encoder drop', s.id);
      s.id = ++encoders;
      s.config = w.config;
      s.told = false;
    } else if (w.kind === 'encode') {
      s.queueSize--;
      dequeued(s);
      const c = s.config, frame = w.frame;
      let r = null, space = null;
      try { const p = pictureOf(frame, c.width, c.height); space = p.space; r = hMedia('vp8 encode', s.id, c.width, c.height, qualityOf(c), p.px.buffer, w.key, p.rgba); } catch { r = null; }
      const orientation = w.orientation;
      frame.close();
      if (r === null) return closeWith(s, new DOMException('The frame could not be encoded', 'EncodingError'));
      const chunk = new win.EncodedVideoChunk({ type: r[1] ? 'key' : 'delta', timestamp: w.timestamp, ...(w.duration === null ? {} : { duration: w.duration }), data: new Uint8Array(r[0]) });
      const meta = {};
      if (!s.told) {
        s.told = true;
        const dc = { codec: 'vp8', codedWidth: c.width, codedHeight: c.height, displayAspectWidth: c.displayWidth ?? c.width, displayAspectHeight: c.displayHeight ?? c.height };
        dc.colorSpace = space;
        dc.rotation = orientation[0];
        dc.flip = orientation[1];
        meta.decoderConfig = dc;
      }
      try { rApply(s.output, undefined, [chunk, meta]); } catch (x) { win.reportError(x); }
    } else if (w.kind === 'flush') {
      addTimer(() => { const j = s.flushes.indexOf(w.p); if (j >= 0) { s.flushes.splice(j, 1); w.p.resolve(undefined); } }, 0, false, []);
    }
  }, 0, false, []);
}
class VideoEncoder extends EventTarget {
  constructor(init) {
    if (arguments.length < 1) few(1, 0);
    const d = dict(init);
    if (typeof d.output !== 'function') throw new TypeError('`output` is not a function');
    if (typeof d.error !== 'function') throw new TypeError('`error` is not a function');
    super();
    S(this).videoEncoder = { self: this, output: d.output, error: d.error, state: 'unconfigured', queueSize: 0, work: [], flushes: [], generation: 0, id: 0, config: null, planned: false, dequeuePlanned: false, told: false, orientation: undefined };
  }
  get state() { return E(this).state; }
  get encodeQueueSize() { return E(this).queueSize; }
  configure(config) {
    const s = E(this);
    if (arguments.length < 1) few(1, 0);
    const c = checked(config);
    if (s.state === 'closed') fail('InvalidStateError', 'The encoder is closed');
    s.state = 'configured';
    s.orientation = undefined;
    s.work.push({ kind: 'configure', config: c });
    plan(s);
  }
  encode(frame, options = undefined) {
    const s = E(this);
    if (arguments.length < 1) few(1, 0);
    if (!(frame instanceof win.VideoFrame)) throw new TypeError('Not a VideoFrame');
    const o = dict(options);
    if (frame.format === null) throw new TypeError('The frame is closed');
    if (s.state !== 'configured') fail('InvalidStateError', 'The encoder is not configured');
    // All frames since `configure` turn the same way (the first one says how).
    const orientation = [frame.rotation ?? 0, !!frame.flip];
    if (s.orientation === undefined) s.orientation = orientation;
    else if (s.orientation[0] !== orientation[0] || s.orientation[1] !== orientation[1]) fail('DataError', 'The frames turn in different ways');
    s.queueSize++;
    s.work.push({ kind: 'encode', frame: frame.clone(), key: !!o.keyFrame, timestamp: frame.timestamp, duration: frame.duration, orientation });
    plan(s);
  }
  flush() {
    try {
      const s = E(this);
      if (s.state !== 'configured') fail('InvalidStateError', 'The encoder is not configured');
      const p = Promise.withResolvers();
      s.flushes.push(p);
      s.work.push({ kind: 'flush', p });
      plan(s);
      return p.promise;
    } catch (x) { return Promise.reject(x); }
  }
  reset() {
    const s = E(this);
    if (s.state === 'closed') fail('InvalidStateError', 'The encoder is closed');
    resetWith(s, new DOMException('The encoder was reset', 'AbortError'));
  }
  close() {
    const s = E(this);
    if (s.state === 'closed') fail('InvalidStateError', 'The encoder is closed');
    closeWith(s, new DOMException('The encoder was closed', 'AbortError'));
  }
  static async isConfigSupported(config) {
    if (arguments.length < 1) few(1, 0);
    const c = checked(config);
    return { supported: supported(c), config: c };
  }
}
handlerAccessors(VideoEncoder.prototype, ['dequeue']);
idl(VideoEncoder);
return { VideoEncoder };
}
