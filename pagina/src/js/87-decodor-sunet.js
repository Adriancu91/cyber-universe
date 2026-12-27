// The sound decoder of WebCodecs (AudioDecoder): Opus, Vorbis, FLAC and PCM, with the decoders of `cyber_media` (bridge
// `media`, "audio …", `src/sunet_dec.rs`). The samples come out as AudioData in f32-planar.

let audioDecoderParts = null;
const audioDecoderKit = () => (audioDecoderParts ??= makeAudioDecoderKit());
lazy('AudioDecoder', audioDecoderKit);

function makeAudioDecoderKit() {
const D = (o) => { const s = S(o).audioDecoder; if (!s) throw new TypeError('Illegal invocation'); return s; };
/** "Check if an AudioDecoderConfig is a valid AudioDecoderConfig" (WebCodecs 7.3), the members converted; null = not valid. */
function configOf(config) {
  const d = dict(config);
  for (const k of ['codec', 'sampleRate', 'numberOfChannels']) if (d[k] === undefined) throw new TypeError(`\`${k}\` is missing`);
  const c = { codec: str(d.codec) };
  const rate = +d.sampleRate, ch = +d.numberOfChannels;
  if (!Number.isFinite(ch) || ch < 0 || ch > 4294967295) throw new TypeError('numberOfChannels is out of range');
  c.sampleRate = rate; c.numberOfChannels = Math.trunc(ch);
  if (d.description !== undefined) {
    const b = d.description;
    const ok = ArrayBuffer.isView(b) || /ArrayBuffer\]$/.test(Object.prototype.toString.call(b));
    if (!ok) throw new TypeError('`description` is not a BufferSource');
    if (ArrayBuffer.isView(b) ? b.buffer.detached : b.detached) return null;
    c.description = bytesOf(b).buffer;
  }
  if (/^[\t\n\f\r ]*$/.test(c.codec)) return null;
  if (!(rate > 0) || !Number.isFinite(rate) || c.numberOfChannels === 0) return null;
  return c;
}
const checked = (config) => { const c = configOf(config); if (c === null) throw new TypeError('The configuration is not valid'); return c; };
const supportedConfig = (c) => hMedia('audio supported', c.codec, c.numberOfChannels);
let decoders = 0;
function closeWith(s, e) {
  resetWith(s, e);
  s.state = 'closed';
  if (e.name !== 'AbortError') { try { rApply(s.error, undefined, [e]); } catch (x) { win.reportError(x); } }
}
function resetWith(s, e) {
  s.state = 'unconfigured';
  if (s.id) { hMedia('audio drop', s.id); s.id = 0; }
  s.work = [];
  s.generation++;
  s.planned = false;
  s.next = null;
  if (s.queueSize > 0) { s.queueSize = 0; dequeued(s); }
  for (const p of s.flushes.splice(0)) p.reject(e);
}
function dequeued(s) {
  if (s.dequeuePlanned) return;
  s.dequeuePlanned = true;
  addTimer(() => { s.dequeuePlanned = false; dispatch(S(s.self), s.self, makeEvent(Event, 'dequeue')); }, 0, false, []);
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
      const c = w.config;
      if (!supportedConfig(c)) return closeWith(s, new DOMException('The codec is not supported', 'NotSupportedError'));
      if (s.id) hMedia('audio drop', s.id);
      s.id = ++decoders;
      if (!hMedia('audio new', s.id, c.codec, c.sampleRate, c.numberOfChannels, c.description ?? null)) { s.id = 0; return closeWith(s, new DOMException('The description does not fit the codec', 'NotSupportedError')); }
      s.next = null;
    } else if (w.kind === 'decode') {
      s.queueSize--;
      dequeued(s);
      // (The time of the stream: from its first chunk on, as the samples come. The decoder's delay (Opus pre-skip) is left
      // out at the start; a stream that begins before 0 begins after it.)
      if (s.next === null) { const k = hMedia('audio skip', s.id); s.next = w.timestamp < 0 ? w.timestamp + Math.round(k * 1e6) : w.timestamp; }
      const r = hMedia('audio decode', s.id, w.bytes.buffer);
      if (typeof r === 'string') return closeWith(s, new DOMException('The sound could not be decoded', 'EncodingError'));
      if (r === null) return;
      const [rate, channels, samples] = r;
      const frames = samples.byteLength / 4 / channels;
      const data = new win.AudioData({ format: 'f32', sampleRate: rate, numberOfFrames: frames, numberOfChannels: channels, timestamp: s.next, data: samples });
      s.next += Math.round(frames / rate * 1e6);
      try { rApply(s.output, undefined, [data]); } catch (x) { win.reportError(x); }
    } else if (w.kind === 'flush') {
      s.next = null;
      if (s.id) hMedia('audio flush', s.id);
      if (s.flushes.includes(w.p)) addTimer(() => { const j = s.flushes.indexOf(w.p); if (j >= 0) { s.flushes.splice(j, 1); w.p.resolve(undefined); } }, 0, false, []);
    }
  }, 0, false, []);
}
class AudioDecoder extends EventTarget {
  constructor(init) {
    if (arguments.length < 1) few(1, 0);
    const d = dict(init);
    if (typeof d.output !== 'function') throw new TypeError('`output` is not a function');
    if (typeof d.error !== 'function') throw new TypeError('`error` is not a function');
    super();
    S(this).audioDecoder = { self: this, output: d.output, error: d.error, state: 'unconfigured', queueSize: 0, keyRequired: true, work: [], flushes: [], generation: 0, id: 0, planned: false, dequeuePlanned: false, next: null };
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
    if (!branded(chunk) || !S(chunk).chunk || !S(chunk).audio) throw new TypeError('Not an EncodedAudioChunk');
    if (s.state !== 'configured') fail('InvalidStateError', 'The decoder is not configured');
    const c = S(chunk);
    if (s.keyRequired) {
      if (c.type !== 'key') fail('DataError', 'A key chunk is needed first');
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
    return { supported: supportedConfig(c), config: c };
  }
}
handlerAccessors(AudioDecoder.prototype, ['dequeue']);
idl(AudioDecoder);
return { AudioDecoder };
}
