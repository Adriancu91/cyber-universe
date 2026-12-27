// The sound encoder of WebCodecs (AudioEncoder): Opus with the CELT encoder of `cyber_media` (bridge `media`, "audio enc …",
// `src/sunet_dec.rs`), and the linear / G.711 PCM of the PCM registration, made here. An Opus packet holds one or more CELT
// frames of 2.5, 5, 10 or 20 ms, as long as `frameDuration`; the Ogg format, AAC, FLAC, Vorbis are not supported.

let audioEncoderParts = null;
const audioEncoderKit = () => (audioEncoderParts ??= makeAudioEncoderKit());
lazy('AudioEncoder', audioEncoderKit);

function makeAudioEncoderKit() {
const E = (o) => { const s = S(o).audioEncoder; if (!s) throw new TypeError('Illegal invocation'); return s; };
const PCM = { 'pcm-u8': 'u8', 'pcm-s16': 's16', 'pcm-s24': 's24', 'pcm-s32': 's32', 'pcm-f32': 'f32', ulaw: 'ulaw', alaw: 'alaw' };
const whole = (v, what, most) => { const n = +v; if (!Number.isFinite(n) || n < 0 || n > most) throw new TypeError(`${what} is out of range`); return Math.trunc(n); };
const oneOfArg = (v, list, what) => { const t = str(v); if (!list.includes(t)) throw new TypeError(`'${t}' is not a ${what}`); return t; };
/** AudioEncoderConfig, converted (WebCodecs 7.11 and the Opus registration); null = not a valid one. */
function configOf(config) {
  const d = dict(config);
  for (const k of ['codec', 'sampleRate', 'numberOfChannels']) if (d[k] === undefined) throw new TypeError(`\`${k}\` is missing`);
  const c = { codec: str(d.codec), sampleRate: whole(d.sampleRate, 'sampleRate', 4294967295), numberOfChannels: whole(d.numberOfChannels, 'numberOfChannels', 4294967295) };
  if (d.bitrate !== undefined) c.bitrate = whole(d.bitrate, 'bitrate', Number.MAX_SAFE_INTEGER);
  c.bitrateMode = d.bitrateMode === undefined ? 'variable' : oneOfArg(d.bitrateMode, ['constant', 'variable'], 'BitrateMode');
  if (d.opus !== undefined) {
    const o = dict(d.opus), x = {};
    x.format = o.format === undefined ? 'opus' : oneOfArg(o.format, ['opus', 'ogg'], 'OpusBitstreamFormat');
    if (o.signal !== undefined) x.signal = oneOfArg(o.signal, ['auto', 'music', 'voice'], 'OpusSignal');
    if (o.application !== undefined) x.application = oneOfArg(o.application, ['voip', 'audio', 'lowdelay'], 'OpusApplication');
    x.frameDuration = o.frameDuration === undefined ? 20000 : whole(o.frameDuration, 'frameDuration', Number.MAX_SAFE_INTEGER);
    x.complexity = o.complexity === undefined ? 9 : whole(o.complexity, 'complexity', 4294967295);
    x.packetlossperc = o.packetlossperc === undefined ? 0 : whole(o.packetlossperc, 'packetlossperc', 4294967295);
    x.useinbandfec = !!o.useinbandfec;
    x.usedtx = !!o.usedtx;
    c.opus = x;
  }
  if (d.flac !== undefined) {
    const f = dict(d.flac);
    c.flac = { blockSize: f.blockSize === undefined ? 0 : whole(f.blockSize, 'blockSize', 4294967295), compressLevel: f.compressLevel === undefined ? 5 : whole(f.compressLevel, 'compressLevel', 4294967295) };
  }
  if (/^[\t\n\f\r ]*$/.test(c.codec)) return null;
  if (c.sampleRate === 0 || c.numberOfChannels === 0 || c.bitrate === 0) return null;
  if (c.codec === 'opus') {
    // (The Opus registration: frames of 2.5 ms … 120 ms, in steps of 2.5 ms; complexity up to 10; losses up to 100 %;
    // 6 … 510 kbit/s.)
    const o = c.opus;
    if (o && (o.frameDuration === 0 || o.frameDuration % 2500 !== 0 || o.frameDuration > 120000 || o.complexity > 10 || o.packetlossperc > 100)) return null;
    if (c.bitrate !== undefined && (c.bitrate < 6000 || c.bitrate > 510000)) return null;
  }
  if (c.flac && c.flac.compressLevel > 8) return null;
  return c;
}
const checked = (config) => { const c = configOf(config); if (c === null) throw new TypeError('The configuration is not valid'); return c; };
/** The CELT frame size (120 << lm samples) and how many of them make a packet of `frameDuration`: the longest frames that
 * fit (RFC 6716 3.2.5 allows up to 48 frames, 120 ms); null = a duration we cannot make. */
function groupOf(c) {
  const d = c.opus?.frameDuration ?? 20000;
  for (let lm = 3; lm >= 0; lm--) { const f = 2500 << lm; if (d % f === 0 && d / f <= 48) return { lm, count: d / f }; }
  return null;
}
function supported(c) {
  if (c.codec === 'opus') return c.sampleRate >= 3000 && c.sampleRate <= 384000 && c.numberOfChannels <= 2 && groupOf(c) !== null && (c.opus?.format ?? 'opus') === 'opus';
  if (PCM[c.codec]) return c.sampleRate >= 3000 && c.sampleRate <= 768000 && c.numberOfChannels <= 32;
  return false;
}
let encoders = 0;
function closeWith(s, e) {
  resetWith(s, e);
  s.state = 'closed';
  if (e.name !== 'AbortError') { try { rApply(s.error, undefined, [e]); } catch (x) { win.reportError(x); } }
}
function dropOpus(s) { if (s.id) { hMedia('audio enc drop', s.id); s.id = 0; } }
function resetWith(s, e) {
  s.state = 'unconfigured';
  dropOpus(s);
  for (const w of s.work) if (w.data) w.data.close();
  s.work = [];
  s.generation++;
  s.planned = false;
  s.active = null;
  if (s.queueSize > 0) { s.queueSize = 0; dequeued(s); }
  for (const p of s.flushes.splice(0)) p.reject(e);
}
function dequeued(s) {
  if (s.dequeuePlanned) return;
  s.dequeuePlanned = true;
  addTimer(() => { s.dequeuePlanned = false; dispatch(S(s.self), s.self, makeEvent(Event, 'dequeue')); }, 0, false, []);
}
/** The decoder's configuration of what comes out now (given with the first chunk after `configure`). */
function decoderConfigOf(a) {
  const dc = { codec: a.config.codec, sampleRate: a.config.sampleRate, numberOfChannels: a.config.numberOfChannels };
  if (a.head) dc.description = new Uint8Array(a.head).buffer;
  return dc;
}
/** Gives out a chunk; `false` = the encoder was reset or closed meanwhile (by the callback). */
function give(s, a, bytes, timestamp, duration) {
  const g = s.generation;
  const chunk = new win.EncodedAudioChunk({ type: 'key', timestamp, duration, data: new Uint8Array(bytes) });
  const meta = {};
  if (!a.told) { a.told = true; meta.decoderConfig = decoderConfigOf(a); }
  try { rApply(s.output, undefined, [chunk, meta]); } catch (x) { win.reportError(x); }
  return g === s.generation && s.state !== 'closed';
}
/** Opus packets out, one after another in time from the first sound given. */
function giveOpus(s, a, packets) {
  const dur = a.dur;
  for (const p of packets) {
    const t = a.base + Math.round(a.count * dur);
    a.count++;
    if (p === null) continue;
    if (!give(s, a, p, t, dur)) return false;
  }
  return true;
}
/** What the encoder at work still holds (the end of the sound) comes out: before a new configuration and at `flush`. */
function finish(s) {
  const a = s.active;
  if (!a || !a.id) return true;
  const ok = a.base === null || giveOpus(s, a, hMedia('audio enc flush', a.id) ?? []);
  if (a.base !== null) a.base = null, a.count = 0;
  return ok;
}
// (G.711, ITU-T G.711 tables 1a / 2a: the segment of the magnitude, then four bits within it.)
function ulawOf(x) {
  let v = Math.round(Math.max(-1, Math.min(1, x)) * 32767) >> 2;
  const neg = v < 0; if (neg) v = -v - 1;
  v = Math.min(v + 33, 8191);
  let seg = 0; while (seg < 7 && v >= 64 << seg) seg++;
  return (~((neg ? 0x80 : 0) | (seg << 4) | ((v >> (seg + 1)) & 15))) & 0xff;
}
function alawOf(x) {
  let v = Math.round(Math.max(-1, Math.min(1, x)) * 32767) >> 3;
  const neg = v < 0; if (neg) v = -v - 1;
  let seg = 0; while (seg < 7 && v >= 32 << seg) seg++;
  const code = (seg << 4) | ((seg === 0 ? v >> 1 : v >> seg) & 15);
  return (code | (neg ? 0 : 0x80)) ^ 0x55;
}
/** One AudioData as PCM of the codec: interleaved, in the codec's sample format. */
function pcmOf(codec, data) {
  const n = data.numberOfFrames, c = data.numberOfChannels, f = PCM[codec];
  if (f === 'ulaw' || f === 'alaw') {
    const x = new Float32Array(n * c); data.copyTo(x, { planeIndex: 0, format: 'f32' });
    const out = new Uint8Array(n * c), g = f === 'ulaw' ? ulawOf : alawOf;
    for (let i = 0; i < x.length; i++) out[i] = g(x[i]);
    return out;
  }
  if (f === 's24') {
    const x = new Int32Array(n * c); data.copyTo(x, { planeIndex: 0, format: 's32' });
    const out = new Uint8Array(n * c * 3);
    for (let i = 0; i < x.length; i++) { const v = x[i] >> 8; out[3 * i] = v & 255; out[3 * i + 1] = (v >> 8) & 255; out[3 * i + 2] = (v >> 16) & 255; }
    return out;
  }
  const out = new Uint8Array(data.allocationSize({ planeIndex: 0, format: f }));
  data.copyTo(out, { planeIndex: 0, format: f });
  return out;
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
      // (A new configuration: what the one before still holds comes out first, under it.)
      if (!finish(s)) return;
      dropOpus(s);
      const c = w.config;
      if (!supported(c)) return closeWith(s, new DOMException('The configuration is not supported', 'NotSupportedError'));
      const a = { config: c, told: false, head: null, id: 0, dur: 0, base: null, count: 0 };
      if (c.codec === 'opus') {
        const g = groupOf(c);
        a.id = ++encoders; a.dur = (c.opus?.frameDuration ?? 20000);
        const bits = c.bitrate ?? 64000 * c.numberOfChannels;
        a.head = hMedia('audio enc new', a.id, c.sampleRate, c.numberOfChannels, bits, g.lm, g.count, !!c.opus?.usedtx, c.bitrateMode !== 'constant');
        if (a.head === null) return closeWith(s, new DOMException('The configuration is not supported', 'NotSupportedError'));
        s.id = a.id;
      }
      s.active = a;
    } else if (w.kind === 'encode') {
      s.queueSize--;
      dequeued(s);
      const a = s.active, c = a.config, data = w.data;
      if (data.sampleRate !== c.sampleRate || data.numberOfChannels !== c.numberOfChannels) {
        data.close();
        return closeWith(s, new DOMException('The sound has another rate or number of channels than the configuration', 'EncodingError'));
      }
      if (a.id) {
        const n = data.numberOfFrames, x = new Float32Array(n * c.numberOfChannels);
        for (let k = 0; k < c.numberOfChannels; k++) data.copyTo(x.subarray(k * n, (k + 1) * n), { planeIndex: k, format: 'f32-planar' });
        if (a.base === null) { a.base = data.timestamp; a.count = 0; }
        data.close();
        const r = hMedia('audio enc', a.id, x.buffer);
        if (r === null) return closeWith(s, new DOMException('The sound could not be encoded', 'EncodingError'));
        giveOpus(s, a, r);
      } else {
        const bytes = pcmOf(c.codec, data), t = data.timestamp, d = data.duration;
        data.close();
        give(s, a, bytes, t, d);
      }
    } else if (w.kind === 'flush') {
      if (!finish(s)) return;
      addTimer(() => { const j = s.flushes.indexOf(w.p); if (j >= 0) { s.flushes.splice(j, 1); w.p.resolve(undefined); } }, 0, false, []);
    }
  }, 0, false, []);
}
class AudioEncoder extends EventTarget {
  constructor(init) {
    if (arguments.length < 1) few(1, 0);
    const d = dict(init);
    if (typeof d.output !== 'function') throw new TypeError('`output` is not a function');
    if (typeof d.error !== 'function') throw new TypeError('`error` is not a function');
    super();
    S(this).audioEncoder = { self: this, output: d.output, error: d.error, state: 'unconfigured', queueSize: 0, work: [], flushes: [], generation: 0, id: 0, active: null, planned: false, dequeuePlanned: false };
  }
  get state() { return E(this).state; }
  get encodeQueueSize() { return E(this).queueSize; }
  configure(config) {
    const s = E(this);
    if (arguments.length < 1) few(1, 0);
    const c = checked(config);
    if (s.state === 'closed') fail('InvalidStateError', 'The encoder is closed');
    s.state = 'configured';
    s.work.push({ kind: 'configure', config: c });
    plan(s);
  }
  encode(data) {
    const s = E(this);
    if (arguments.length < 1) few(1, 0);
    if (!(data instanceof win.AudioData)) throw new TypeError('Not an AudioData');
    if (data.format === null) throw new TypeError('The sound is closed');
    if (s.state !== 'configured') fail('InvalidStateError', 'The encoder is not configured');
    s.queueSize++;
    s.work.push({ kind: 'encode', data: data.clone() });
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
handlerAccessors(AudioEncoder.prototype, ['dequeue']);
idl(AudioEncoder);
return { AudioEncoder };
}
