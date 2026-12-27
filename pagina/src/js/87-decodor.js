// The film decoder of WebCodecs (VideoDecoder): VP8, with the decoder of `cyber_media` (bridge `media`, "vp8 decode").
// Its pictures come out as VideoFrame (I420). Other codecs are not supported here.

let decoderParts = null;
const decoderKit = () => (decoderParts ??= makeDecoderKit());
lazy('VideoDecoder', decoderKit);

function makeDecoderKit() {
/** The decoder's own state (apart from its EventTarget state, whose names are the event system's). */
const D = (o) => { const s = S(o).videoDecoder; if (!s) throw new TypeError('Illegal invocation'); return s; };
const supportedCodec = (c) => c === 'vp8';
const positive = (v, what) => { const n = +v; if (!Number.isFinite(n) || n < 0 || n > 4294967295) throw new TypeError(`${what} is out of range`); return Math.trunc(n); };
/** "Check if a VideoDecoderConfig is a valid VideoDecoderConfig" (WebCodecs 7.5), with the members converted; null = not valid. */
function configOf(config) {
  const d = dict(config);
  if (d.codec === undefined) throw new TypeError('`codec` is missing');
  const c = { codec: str(d.codec) };
  if (d.description !== undefined) {
    const b = d.description;
    const view = ArrayBuffer.isView(b) ? b : Object.prototype.toString.call(b).match(/ArrayBuffer\]$/) ? b : null;
    if (view === null) throw new TypeError('`description` is not a BufferSource');
    if (ArrayBuffer.isView(b) ? b.buffer.detached : b.detached) return null;
    c.description = bytesOf(b).buffer;
  }
  for (const k of ['codedWidth', 'codedHeight', 'displayAspectWidth', 'displayAspectHeight']) if (d[k] !== undefined) c[k] = positive(d[k], k);
  if (d.colorSpace !== undefined) { const cs = dict(d.colorSpace); c.colorSpace = {}; for (const k of ['primaries', 'transfer', 'matrix']) c.colorSpace[k] = cs[k] === undefined ? null : str(cs[k]); c.colorSpace.fullRange = cs.fullRange === undefined ? null : !!cs.fullRange; }
  if (d.hardwareAcceleration !== undefined) { const h = str(d.hardwareAcceleration); if (!['no-preference', 'prefer-hardware', 'prefer-software'].includes(h)) throw new TypeError(`'${h}' is not a HardwareAcceleration`); c.hardwareAcceleration = h; }
  if (d.optimizeForLatency !== undefined) c.optimizeForLatency = !!d.optimizeForLatency;
  if (d.rotation !== undefined) c.rotation = +d.rotation;
  if (d.flip !== undefined) c.flip = !!d.flip;
  if (/^[\t\n\f\r ]*$/.test(c.codec)) return null;
  if ((c.codedWidth === undefined) !== (c.codedHeight === undefined) || c.codedWidth === 0 || c.codedHeight === 0) return null;
  if ((c.displayAspectWidth === undefined) !== (c.displayAspectHeight === undefined) || c.displayAspectWidth === 0 || c.displayAspectHeight === 0) return null;
  return c;
}
const checked = (config) => { const c = configOf(config); if (c === null) throw new TypeError('The configuration is not valid'); return c; };
let decoders = 0;
/** "Close VideoDecoder" with an exception: what waits is given up; the page hears the error unless it was an AbortError. */
function closeWith(s, e) {
  resetWith(s, e);
  s.state = 'closed';
  if (e.name !== 'AbortError') { try { rApply(s.error, undefined, [e]); } catch (x) { win.reportError(x); } }
}
/** "Reset VideoDecoder". */
function resetWith(s, e) {
  s.state = 'unconfigured';
  if (s.id) { hMedia('vp8 drop', s.id); s.id = 0; }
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
/** Does the next piece of work, each in a task of its own (the "codec work queue"). */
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
      if (!supportedCodec(w.config.codec)) return closeWith(s, new DOMException('The codec is not supported', 'NotSupportedError'));
      s.id = ++decoders;
      s.config = w.config;
    } else if (w.kind === 'decode') {
      s.queueSize--;
      dequeued(s);
      const r = hMedia('vp8 decode', s.id, w.bytes.buffer);
      if (typeof r === 'string') return closeWith(s, new DOMException('The frame could not be decoded', 'EncodingError'));
      const [width, height, px, shown] = r;
      if (!shown) return;
      const c = s.config, init = { format: 'I420', codedWidth: width, codedHeight: height, timestamp: w.timestamp };
      if (w.duration !== null) init.duration = w.duration;
      if (c.displayAspectWidth !== undefined) { init.displayWidth = Math.round(height * c.displayAspectWidth / c.displayAspectHeight); init.displayHeight = height; }
      if (c.colorSpace !== undefined) init.colorSpace = c.colorSpace;
      if (c.rotation !== undefined) init.rotation = c.rotation;
      if (c.flip !== undefined) init.flip = c.flip;
      const frame = new win.VideoFrame(new Uint8Array(px), init);
      try { rApply(s.output, undefined, [frame]); } catch (x) { win.reportError(x); }
    } else if (w.kind === 'flush') {
      const i = s.flushes.indexOf(w.p);
      // (In a task of its own: the dequeue events already planned come first.)
      if (i >= 0) addTimer(() => { const j = s.flushes.indexOf(w.p); if (j >= 0) { s.flushes.splice(j, 1); w.p.resolve(undefined); } }, 0, false, []);
    }
  }, 0, false, []);
}
class VideoDecoder extends EventTarget {
  constructor(init) {
    if (arguments.length < 1) few(1, 0);
    const d = dict(init);
    if (typeof d.output !== 'function') throw new TypeError('`output` is not a function');
    if (typeof d.error !== 'function') throw new TypeError('`error` is not a function');
    super();
    S(this).videoDecoder = { self: this, output: d.output, error: d.error, state: 'unconfigured', queueSize: 0, keyRequired: true, work: [], flushes: [], generation: 0, id: 0, config: null, planned: false, dequeuePlanned: false };
  }
  get state() { return D(this).state; }
  get decodeQueueSize() { return D(this).queueSize; }
  configure(config) {
    const s = D(this);
    if (arguments.length < 1) few(1, 0);
    const c = checked(config);
    if (s.state === 'closed') fail('InvalidStateError', 'The decoder is closed');
    s.state = 'configured';
    s.keyRequired = true;
    s.work.push({ kind: 'configure', config: c });
    plan(s);
  }
  decode(chunk) {
    const s = D(this);
    if (arguments.length < 1) few(1, 0);
    if (!branded(chunk) || !S(chunk).chunk || S(chunk).audio) throw new TypeError('Not an EncodedVideoChunk');
    if (s.state !== 'configured') fail('InvalidStateError', 'The decoder is not configured');
    const c = S(chunk);
    if (s.keyRequired) {
      if (c.type !== 'key') fail('DataError', 'A key frame is needed first');
      s.keyRequired = false;
    }
    s.queueSize++;
    s.work.push({ kind: 'decode', bytes: c.bytes, timestamp: c.timestamp, duration: c.duration });
    plan(s);
  }
  flush() {
    try {
      const s = D(this);
      if (s.state !== 'configured') fail('InvalidStateError', 'The decoder is not configured');
      s.keyRequired = true;
      const p = Promise.withResolvers();
      s.flushes.push(p);
      s.work.push({ kind: 'flush', p });
      plan(s);
      return p.promise;
    } catch (x) { return Promise.reject(x); }
  }
  reset() {
    const s = D(this);
    if (s.state === 'closed') fail('InvalidStateError', 'The decoder is closed');
    resetWith(s, new DOMException('The decoder was reset', 'AbortError'));
  }
  close() {
    const s = D(this);
    if (s.state === 'closed') fail('InvalidStateError', 'The decoder is closed');
    closeWith(s, new DOMException('The decoder was closed', 'AbortError'));
  }
  static async isConfigSupported(config) {
    if (arguments.length < 1) few(1, 0);
    const c = checked(config);
    return { supported: supportedCodec(c.codec), config: c };
  }
}
handlerAccessors(VideoDecoder.prototype, ['dequeue']);
idl(VideoDecoder);
return { VideoDecoder };
}
