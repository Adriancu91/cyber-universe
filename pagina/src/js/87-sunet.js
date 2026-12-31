// Web Audio (W3C): the contexts, the nodes and the values that change in time. What is heard is worked out in sunet.rs,
// a block of 128 frames at a time; here are the rules of what scripts may ask, and who is told when.

let soundParts = null;
const soundKit = () => (soundParts ??= makeSoundKit());
lazy('BaseAudioContext AudioContext OfflineAudioContext OfflineAudioCompletionEvent AudioBuffer AudioNode AudioParam AudioScheduledSourceNode AnalyserNode AudioBufferSourceNode AudioDestinationNode AudioListener AudioProcessingEvent BiquadFilterNode ChannelMergerNode ChannelSplitterNode ConstantSourceNode ConvolverNode DelayNode DynamicsCompressorNode GainNode IIRFilterNode MediaElementAudioSourceNode OscillatorNode PannerNode PeriodicWave ScriptProcessorNode StereoPannerNode WaveShaperNode AudioSinkInfo AudioPlaybackStats AudioParamMap Worklet AudioWorklet AudioWorkletNode MediaStream MediaStreamTrack MediaStreamTrackEvent MediaStreamAudioDestinationNode MediaStreamAudioSourceNode MediaStreamTrackAudioSourceNode', soundKit);

function makeSoundKit() {
const MODES = ['max', 'clamped-max', 'explicit'], SPREADS = ['speakers', 'discrete'];
const word = (v, list) => { const t = str(v); if (!list.includes(t)) throw new TypeError(`'${t}' is not one of: ${list.join(', ')}`); return t; };
const real = (v) => { const n = +v; if (!Number.isFinite(n)) throw new TypeError('not a finite number'); return n; };
const single = (v) => { const n = Math.fround(real(v)); if (!Number.isFinite(n)) throw new TypeError('The number is too large'); return n; };
const count = (v) => v >>> 0;
const moment = (v, name = 'time') => { const t = real(v); if (t < 0) throw new RangeError(`The ${name} is negative`); return t; };
const listOf = (v, f) => { if (v === null || typeof v !== 'object' || typeof v[Symbol.iterator] !== 'function') throw new TypeError('not a sequence'); return Array.from(v, f); };
const bytesOfList = (l) => new Float32Array(l).buffer;
const floatsOf = (b) => new Float32Array(b);
const TOP = 3.4028234663852886e38, CENTS = Math.fround(1200 * Math.log2(TOP)), GAIN_TOP = Math.fround(40 * Math.fround(Math.log10(TOP)));
const soundRegistry = new win.FinalizationRegistry(([c, n]) => hSound(c, 'drop', n));
const contextRegistry = new win.FinalizationRegistry((c) => hSound(c, 'close'));
const bufferRegistry = new win.FinalizationRegistry((n) => hSound(0, 'forget', n));
const later = (f) => addTimer(f, 0, false, []);
const fireAt = (target, C, type, init) => dispatch(S(target), target, makeEvent(C, type, init ?? {}));

// ---- AudioBuffer

const fitRate = (r) => r >= 3000 && r <= 768000;
class AudioBuffer {
  constructor(options) {
    if (arguments.length < 1) few(1, arguments.length);
    const d = dict(options), channels = d.numberOfChannels === undefined ? 1 : count(d.numberOfChannels);
    if (d.length === undefined || d.sampleRate === undefined) throw new TypeError('length and sampleRate are needed');
    Object.assign(brand(this, {}), {});
    bufferState(this, channels, count(d.length), single(d.sampleRate));
  }
  get sampleRate() { return B(this).rate; } get length() { return B(this).length; } get duration() { const s = B(this); return s.length / s.rate; } get numberOfChannels() { return B(this).channels; }
  getChannelData(channel) { if (arguments.length < 1) few(1, arguments.length); const s = B(this), c = count(channel); if (c >= s.channels) fail('IndexSizeError', 'There is no such channel'); s.open = true; return samples(s)[c]; }
  copyFromChannel(destination, channelNumber, bufferOffset = 0) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = B(this), c = count(channelNumber), at = count(bufferOffset);
    if (!(destination instanceof Float32Array)) throw new TypeError('not a Float32Array');
    if (sharedList(destination)) throw new TypeError('The array is on shared memory');
    if (c >= s.channels) fail('IndexSizeError', 'There is no such channel');
    const from = samples(s)[c], n = Math.max(0, Math.min(from.length - at, destination.length));
    if (n > 0) destination.set(from.subarray(at, at + n));
  }
  copyToChannel(source, channelNumber, bufferOffset = 0) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = B(this), c = count(channelNumber), at = count(bufferOffset);
    if (!(source instanceof Float32Array)) throw new TypeError('not a Float32Array');
    if (sharedList(source)) throw new TypeError('The array is on shared memory');
    if (c >= s.channels) fail('IndexSizeError', 'There is no such channel');
    const to = samples(s)[c], n = Math.max(0, Math.min(to.length - at, source.length));
    if (n > 0) { to.set(source.subarray(0, n), at); s.sent = null; }
  }
}
const sharedList = (v) => typeof win.SharedArrayBuffer === 'function' && v.buffer instanceof win.SharedArrayBuffer;
const B = (o) => { const s = S(o); if (!s.audioBuffer) throw new TypeError('Illegal invocation'); return s; };
/** Its channels as arrays; those that came from a file are made only when a script wants to see them. */
function samples(s) { return (s.ch ??= s.sent ? hSound(0, 'samples', s.sent.number).map(floatsOf) : Array.from({ length: s.channels }, () => new Float32Array(s.length))); }
function bufferState(o, channels, length, rate) {
  if (channels === 0 || channels > 32) fail('NotSupportedError', 'So many channels are not possible');
  if (length === 0) fail('NotSupportedError', 'The length is 0');
  if (!fitRate(rate)) fail('NotSupportedError', 'The rate is not possible');
  if (length * channels > 1 << 28) throw new RangeError('The sound is too long');
  Object.assign(S(o), { audioBuffer: true, channels, length, rate, ch: null, sent: null, open: false });
}
idl(AudioBuffer);
function newBuffer(channels, length, rate, ch = null, number = null) {
  const o = brand(oCreate(AudioBuffer.prototype), {});
  bufferState(o, channels, length, rate);
  const s = S(o);
  s.ch = ch;
  if (number !== null) { s.sent = { number }; bufferRegistry.register(s.sent, number); }
  return o;
}
/** The number of its sound in sunet.rs; null = its memory was given away. ("Acquire the content": the arrays that scripts
 * have in their hands are no longer those of the buffer.) */
function sendBuffer(s) {
  if (s.sent === null || s.open) {
    const ch = samples(s);
    if (ch.some((c) => c.buffer.detached)) return null;
    const number = hSound(0, 'keep', s.rate, ...ch.map((c) => (c.byteLength === c.buffer.byteLength ? c.buffer : c.slice().buffer)));
    s.sent = { number }; bufferRegistry.register(s.sent, number);
    s.ch = null; s.open = false;
  }
  return s.sent.number;
}

// ---- AudioParam

const P = (o) => { const s = S(o); if (!s.audioParam) throw new TypeError('Illegal invocation'); return s; };
class AudioParam {
  constructor() { illegal(); }
  get value() { const s = P(this); return Math.min(Math.max(Math.fround(hSound(s.ctx.cid, 'value', s.node, s.k) ?? s.def), s.min), s.max); }
  set value(v) { const s = P(this), n = single(v); if (clash(s, now(s.ctx))) fail('NotSupportedError', 'A curve is being played'); hSound(s.ctx.cid, 'param', s.node, s.k, 0, Math.min(Math.max(n, s.min), s.max)); }
  get automationRate() { return P(this).rate; }
  set automationRate(v) { const s = P(this), t = str(v); if (t !== 'a-rate' && t !== 'k-rate') return; if (s.fixed && t !== s.rate) fail('InvalidStateError', 'This parameter keeps its rate'); s.rate = t; hSound(s.ctx.cid, 'param', s.node, s.k, 1, t === 'k-rate' ? 1 : 0); }
  get defaultValue() { return P(this).def; } get minValue() { return P(this).min; } get maxValue() { return P(this).max; }
  setValueAtTime(value, startTime) { if (arguments.length < 2) few(2, arguments.length); return event(this, 0, single(value), moment(startTime)); }
  linearRampToValueAtTime(value, endTime) { if (arguments.length < 2) few(2, arguments.length); return event(this, 1, single(value), moment(endTime)); }
  exponentialRampToValueAtTime(value, endTime) { if (arguments.length < 2) few(2, arguments.length); const v = single(value), t = moment(endTime); if (v === 0) throw new RangeError('The value is 0'); return event(this, 2, v, t); }
  setTargetAtTime(target, startTime, timeConstant) { if (arguments.length < 3) few(3, arguments.length); const v = single(target), t = moment(startTime), k = moment(single(timeConstant), 'time constant'); return event(this, 3, v, t, k); }
  setValueCurveAtTime(values, startTime, duration) {
    if (arguments.length < 3) few(3, arguments.length);
    const s = P(this), l = listOf(values, single), t = Math.max(moment(startTime), now(s.ctx)), d = real(duration);
    if (l.length < 2) fail('InvalidStateError', 'A curve has at least two values');
    if (d <= 0) throw new RangeError('The duration is not positive');
    if (clash(s, t, d)) fail('NotSupportedError', 'Something else happens during the curve');
    hSound(s.ctx.cid, 'curve', s.node, s.k, t, d, bytesOfList(l));
    return this;
  }
  cancelScheduledValues(cancelTime) { if (arguments.length < 1) few(1, arguments.length); const s = P(this); hSound(s.ctx.cid, 'cancel', s.node, s.k, moment(cancelTime), false); return this; }
  cancelAndHoldAtTime(cancelTime) { if (arguments.length < 1) few(1, arguments.length); const s = P(this), t = moment(cancelTime); hSound(s.ctx.cid, 'cancel', s.node, s.k, Math.max(t, now(s.ctx)), true); return this; }
}
idl(AudioParam);
const now = (c) => hSound(c.cid, 'frame') / c.rate;
const clash = (s, t, d = null) => hSound(s.ctx.cid, 'clash', s.node, s.k, t, d);
function event(o, kind, v, t, k = 0) {
  const s = P(o);
  t = Math.max(t, now(s.ctx));
  if (clash(s, t)) fail('NotSupportedError', 'A curve is played at that time');
  hSound(s.ctx.cid, 'event', s.node, s.k, kind, t, v, k);
  return o;
}
const newParam = (ctx, node, k, def, min, max, slow = false, fixed = false) => brand(oCreate(AudioParam.prototype), { audioParam: true, ctx, node, k, def: Math.fround(def), min: Math.fround(min), max: Math.fround(max), rate: slow ? 'k-rate' : 'a-rate', fixed });

// ---- AudioNode

const N_ = (o) => { const s = S(o); if (!s.audioNode) throw new TypeError('Illegal invocation'); return s; };
const contextArg = (v) => { const s = typeof v === 'object' && v !== null && branded(v) ? S(v) : null; if (!s?.audioContext) throw new TypeError('not a BaseAudioContext'); return s; };
let making = null;
class AudioNode extends EventTarget {
  constructor() { if (making === null) illegal(); super(); Object.assign(S(this), making); making = null; }
  connect(destination, output = 0, input = 0) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = N_(this), d = typeof destination === 'object' && destination !== null && branded(destination) ? S(destination) : null, o = count(output);
    if (d?.audioParam) {
      if (d.ctx !== s.ctx) fail('InvalidAccessError', 'The parameter is of another context');
      if (o >= s.outs) fail('IndexSizeError', 'There is no such output');
      edge(s, o, destination, d, d.k, true);
      return undefined;
    }
    if (!d?.audioNode) throw new TypeError('not an AudioNode');
    const i = count(input);
    if (d.ctx !== s.ctx) fail('InvalidAccessError', 'The node is of another context');
    if (o >= s.outs) fail('IndexSizeError', 'There is no such output');
    if (i >= d.ins) fail('IndexSizeError', 'There is no such input');
    edge(s, o, destination, d, i, false);
    return destination;
  }
  disconnect(a = undefined, output = undefined, input = undefined) {
    const s = N_(this), n = arguments.length;
    const cut = (test) => { const l = s.edges.filter(test); for (const e of l) hSound(s.ctx.cid, 'connect', s.n, e.out, e.to.audioParam ? e.to.node : e.to.n, e.at, !!e.to.audioParam, false); s.edges = s.edges.filter((e) => !l.includes(e)); return l.length; };
    if (n === 0) { cut(() => true); return; }
    const d = typeof a === 'object' && a !== null && branded(a) ? S(a) : null;
    if (!d) { if (typeof a === 'object') throw new TypeError('not an AudioNode'); const o = count(a); if (o >= s.outs) fail('IndexSizeError', 'There is no such output'); cut((e) => e.out === o); return; }
    if (!d.audioNode && !d.audioParam) throw new TypeError('not an AudioNode');
    if (n > 1 && count(output) >= s.outs) fail('IndexSizeError', 'There is no such output');
    if (n > 2 && d.audioNode && count(input) >= d.ins) fail('IndexSizeError', 'There is no such input');
    if (cut((e) => e.to === d && (n < 2 || e.out === count(output)) && (n < 3 || d.audioParam || e.at === count(input))) === 0) fail('InvalidAccessError', 'They are not connected');
  }
  get context() { return N_(this).ctx.self; } get numberOfInputs() { return N_(this).ins; } get numberOfOutputs() { return N_(this).outs; }
  get channelCount() { return N_(this).count; }
  set channelCount(v) {
    const s = N_(this), n = count(v), { only, most } = s.rules;
    if (only !== undefined && n !== only) fail('InvalidStateError', 'The number of channels of this node is fixed');
    if (n === 0 || n > 32 || n > (most ?? 32)) fail(s.destination && n !== 0 ? 'IndexSizeError' : 'NotSupportedError', 'So many channels are not possible');
    if (s.destination && s.ctx.offline && n !== s.count) fail('InvalidStateError', 'The number of channels of this node is fixed');
    s.count = n; hSound(s.ctx.cid, 'set', s.n, 'count', n);
  }
  get channelCountMode() { return N_(this).mode; }
  set channelCountMode(v) {
    const s = N_(this), t = str(v);
    if (!MODES.includes(t)) return;
    if (s.rules.explicit && t !== 'explicit') fail('InvalidStateError', 'This node has fixed channels');
    if (s.rules.most === 2 && t === 'max') fail('NotSupportedError', 'This node has at most two channels');
    if (s.destination && s.ctx.offline && t !== s.mode) fail('InvalidStateError', 'The mode of this node is fixed');
    s.mode = t; hSound(s.ctx.cid, 'set', s.n, 'mode', MODES.indexOf(t));
  }
  get channelInterpretation() { return N_(this).spread; }
  set channelInterpretation(v) {
    const s = N_(this), t = str(v);
    if (!SPREADS.includes(t)) return;
    if (s.rules.discrete && t !== 'discrete') fail('InvalidStateError', 'This node keeps its channels apart');
    s.spread = t; hSound(s.ctx.cid, 'set', s.n, 'discrete', t === 'discrete' ? 1 : 0);
  }
}
idl(AudioNode);
function edge(s, out, target, to, at, param) {
  if (s.edges.some((e) => e.to === to && e.out === out && e.at === at)) return;
  // (`target` keeps the node after this one alive as long as this one is.)
  s.edges.push({ out, to, at, target });
  hSound(s.ctx.cid, 'connect', s.n, out, param ? to.node : to.n, at, param, true);
}
/** The state of a new node; the class puts it on its object. `rules`: what its channels may be. */
function prepare(ctx, kind, numbers, ins, outs, { rules = {}, count = 2, mode = 'max', spread = 'speakers' } = {}) {
  const n = hSound(ctx.cid, 'node', kind, ...numbers);
  const s = { audioNode: true, ctx, n, ins, outs, count, mode, spread, rules, edges: [], params: {}, kind };
  if (count !== 2) hSound(ctx.cid, 'set', n, 'count', count);
  if (mode !== 'max') hSound(ctx.cid, 'set', n, 'mode', MODES.indexOf(mode));
  if (spread !== 'speakers') hSound(ctx.cid, 'set', n, 'discrete', 1);
  making = s;
  return s;
}
function adopt(o) { const s = S(o); soundRegistry.register(o, [s.ctx.cid, s.n]); return s; }
function channelOptions(o, d) {
  if (d.channelCount !== undefined) o.channelCount = d.channelCount;
  if (d.channelCountMode !== undefined) { word(d.channelCountMode, MODES); o.channelCountMode = d.channelCountMode; }
  if (d.channelInterpretation !== undefined) { word(d.channelInterpretation, SPREADS); o.channelInterpretation = d.channelInterpretation; }
}
/** Puts getters for the parameters on a class. */
function paramsOn(X, names) { for (const k of names) oDefine(X.prototype, k, { ...oGetDesc({ get [k]() { return N_(this).params[k]; } }, k), enumerable: true, configurable: true }); }
const firstValue = (s, name, v) => { if (v !== undefined) s.params[name].value = single(v); };
const set = (s, what, v) => hSound(s.ctx.cid, 'set', s.n, what, v);

// ---- the simple nodes

class GainNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), s = prepare(c, 'gain', [], 1, 1);
    super(); adopt(this);
    S(this).params.gain = newParam(c, s.n, 0, 1, -TOP, TOP);
    channelOptions(this, d); firstValue(s, 'gain', d.gain);
  }
}
paramsOn(GainNode, ['gain']); idl(GainNode);

class DelayNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), most = d.maxDelayTime === undefined ? 1 : real(d.maxDelayTime);
    if (!(most > 0 && most < 180)) fail('NotSupportedError', 'The longest delay must be between 0 and 180 seconds');
    const s = prepare(c, 'delay', [most], 1, 1);
    super(); adopt(this);
    S(this).params.delayTime = newParam(c, s.n, 0, 0, 0, most);
    channelOptions(this, d); firstValue(s, 'delayTime', d.delayTime);
  }
}
paramsOn(DelayNode, ['delayTime']); idl(DelayNode);

class StereoPannerNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), s = prepare(c, 'pan', [], 1, 1, { rules: { most: 2 }, mode: 'clamped-max' });
    super(); adopt(this);
    S(this).params.pan = newParam(c, s.n, 0, 0, -1, 1);
    channelOptions(this, d); firstValue(s, 'pan', d.pan);
  }
}
paramsOn(StereoPannerNode, ['pan']); idl(StereoPannerNode);

const portsOf = (v) => { const n = v === undefined ? 6 : count(v); if (n === 0 || n > 32) fail('IndexSizeError', 'So many are not possible'); return n; };
class ChannelSplitterNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), n = portsOf(d.numberOfOutputs);
    prepare(c, 'splitter', [n], 1, n, { rules: { only: n, explicit: true, discrete: true }, count: n, mode: 'explicit', spread: 'discrete' });
    super(); adopt(this);
    channelOptions(this, d);
  }
}
idl(ChannelSplitterNode);
class ChannelMergerNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), n = portsOf(d.numberOfInputs);
    prepare(c, 'merger', [n], n, 1, { rules: { only: 1, explicit: true }, count: 1, mode: 'explicit' });
    super(); adopt(this);
    channelOptions(this, d);
  }
}
idl(ChannelMergerNode);

const SHAPES = ['lowpass', 'highpass', 'bandpass', 'lowshelf', 'highshelf', 'peaking', 'notch', 'allpass'];
function threeArrays(a, n) { if (n < 3) few(3, n); for (const x of a) if (!(x instanceof Float32Array)) throw new TypeError('not a Float32Array'); if (a[0].length !== a[1].length || a[0].length !== a[2].length) fail('InvalidAccessError', 'The arrays have different lengths'); }
class BiquadFilterNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), s = prepare(c, 'biquad', [], 1, 1);
    super(); adopt(this);
    Object.assign(S(this), { type: 'lowpass' });
    Object.assign(S(this).params, { frequency: newParam(c, s.n, 0, 350, 0, c.rate / 2), detune: newParam(c, s.n, 1, 0, -CENTS, CENTS), Q: newParam(c, s.n, 2, 1, -TOP, TOP), gain: newParam(c, s.n, 3, 0, -TOP, GAIN_TOP) });
    channelOptions(this, d);
    if (d.type !== undefined) this.type = word(d.type, SHAPES);
    for (const k of ['Q', 'detune', 'frequency', 'gain']) firstValue(s, k, d[k]);
  }
  get type() { return N_(this).type; } set type(v) { const s = N_(this), t = str(v), i = SHAPES.indexOf(t); if (i < 0) return; s.type = t; set(s, 'shape', i); }
  getFrequencyResponse(frequencyHz, magResponse, phaseResponse) {
    const s = N_(this);
    threeArrays([frequencyHz, magResponse, phaseResponse], arguments.length);
    const p = s.params, [m, f] = hSound(s.ctx.cid, 'biquad', SHAPES.indexOf(s.type), p.frequency.value, p.detune.value, p.Q.value, p.gain.value, bytesOfList(frequencyHz));
    magResponse.set(floatsOf(m)); phaseResponse.set(floatsOf(f));
  }
}
paramsOn(BiquadFilterNode, ['frequency', 'detune', 'Q', 'gain']); idl(BiquadFilterNode);

class IIRFilterNode extends AudioNode {
  constructor(context, options) {
    if (arguments.length < 2) few(2, arguments.length);
    const c = contextArg(context), d = dict(options);
    if (d.feedback === undefined || d.feedforward === undefined) throw new TypeError('feedback and feedforward are needed');
    const a = listOf(d.feedback, real), b = listOf(d.feedforward, real);
    if (b.length === 0 || b.length > 20 || a.length === 0 || a.length > 20) fail('NotSupportedError', 'A filter has between 1 and 20 numbers');
    if (b.every((x) => x === 0) || a[0] === 0) fail('InvalidStateError', 'The filter does nothing');
    prepare(c, 'iir', [b.length, ...b, ...a], 1, 1);
    super(); adopt(this);
    Object.assign(S(this), { a, b });
    channelOptions(this, d);
  }
  getFrequencyResponse(frequencyHz, magResponse, phaseResponse) {
    const s = N_(this);
    threeArrays([frequencyHz, magResponse, phaseResponse], arguments.length);
    const [m, f] = hSound(s.ctx.cid, 'iir', bytesOfList(frequencyHz), s.b.length, ...s.b, ...s.a);
    magResponse.set(floatsOf(m)); phaseResponse.set(floatsOf(f));
  }
}
idl(IIRFilterNode);

class WaveShaperNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options);
    const curve = d.curve === undefined ? null : new Float32Array(listOf(d.curve, single)), times = d.oversample === undefined ? 'none' : word(d.oversample, ['none', '2x', '4x']);
    prepare(c, 'shaper', [], 1, 1);
    super(); adopt(this);
    Object.assign(S(this), { curve: null, oversample: 'none' });
    channelOptions(this, d);
    if (curve) this.curve = curve;
    this.oversample = times;
  }
  get curve() { return N_(this).curve; }
  set curve(v) {
    const s = N_(this);
    if (v !== null && v !== undefined) {
      if (!(v instanceof Float32Array)) throw new TypeError('not a Float32Array');
      if (s.curveSet) fail('InvalidStateError', 'The curve was set already');
      if (v.length < 2) fail('InvalidStateError', 'A curve has at least two values');
      s.curve = v.slice(); s.curveSet = true;
    } else s.curve = null;
    hSound(s.ctx.cid, 'shape', s.n, s.curve === null ? null : s.curve.buffer);
  }
  get oversample() { return N_(this).oversample; } set oversample(v) { const s = N_(this), t = str(v), i = ['none', '2x', '4x'].indexOf(t); if (i >= 0) { s.oversample = t; set(s, 'times', [1, 2, 4][i]); } }
}
idl(WaveShaperNode);

const bufferArg = (v) => { if (v === null || v === undefined) return null; if (typeof v !== 'object' || !branded(v) || !S(v).audioBuffer) throw new TypeError('not an AudioBuffer'); return S(v); };
class ConvolverNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options);
    prepare(c, 'convolver', [], 1, 1, { rules: { most: 2 }, mode: 'clamped-max' });
    super(); adopt(this);
    Object.assign(S(this), { buffer: null, normalize: !d.disableNormalization });
    channelOptions(this, d);
    if (d.buffer !== undefined) this.buffer = d.buffer;
  }
  get buffer() { return N_(this).buffer?.self ?? null; }
  set buffer(v) {
    const s = N_(this), b = bufferArg(v);
    if (b !== null) {
      if (![1, 2, 4].includes(b.channels)) fail('NotSupportedError', 'An echo has 1, 2 or 4 channels');
      if (b.rate !== s.ctx.rate) fail('NotSupportedError', 'The rate of the sound is not that of the context');
    }
    s.buffer = b === null ? null : { self: v };
    hSound(s.ctx.cid, 'sound', s.n, b === null ? null : sendBuffer(b), s.normalize);
  }
  get normalize() { return N_(this).normalize; } set normalize(v) { N_(this).normalize = !!v; }
}
idl(ConvolverNode);

const COMPRESSOR = [['threshold', -24, -100, 0], ['knee', 30, 0, 40], ['ratio', 12, 1, 20], ['attack', Math.fround(0.003), 0, 1], ['release', 0.25, 0, 1]];
class DynamicsCompressorNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), s = prepare(c, 'compressor', [], 1, 1, { rules: { most: 2 }, mode: 'clamped-max' });
    super(); adopt(this);
    COMPRESSOR.forEach(([k, def, min, max], i) => { S(this).params[k] = newParam(c, s.n, i, def, min, max, true, true); });
    channelOptions(this, d);
    for (const [k] of COMPRESSOR) firstValue(s, k, d[k]);
  }
  get reduction() { const s = N_(this); return Math.fround(hSound(s.ctx.cid, 'reduction', s.n)); }
}
paramsOn(DynamicsCompressorNode, COMPRESSOR.map((x) => x[0])); idl(DynamicsCompressorNode);

class AnalyserNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options);
    prepare(c, 'analyser', [], 1, 1);
    super(); adopt(this);
    const s = Object.assign(S(this), { fftSize: 2048, low: -100, high: -30, smooth: 0.8 });
    channelOptions(this, d);
    if (d.fftSize !== undefined) this.fftSize = d.fftSize;
    const low = d.minDecibels === undefined ? -100 : real(d.minDecibels), high = d.maxDecibels === undefined ? -30 : real(d.maxDecibels);
    if (low >= high) fail('IndexSizeError', 'minDecibels must be less than maxDecibels');
    s.low = low; s.high = high;
    if (d.smoothingTimeConstant !== undefined) this.smoothingTimeConstant = d.smoothingTimeConstant;
  }
  get fftSize() { return N_(this).fftSize; } set fftSize(v) { const s = N_(this), n = count(v); if (n < 32 || n > 32768 || (n & (n - 1)) !== 0) fail('IndexSizeError', 'The size must be a power of two between 32 and 32768'); s.fftSize = n; set(s, 'size', n); }
  get frequencyBinCount() { return N_(this).fftSize / 2; }
  get minDecibels() { return N_(this).low; } set minDecibels(v) { const s = N_(this), n = real(v); if (n >= s.high) fail('IndexSizeError', 'minDecibels must be less than maxDecibels'); s.low = n; }
  get maxDecibels() { return N_(this).high; } set maxDecibels(v) { const s = N_(this), n = real(v); if (n <= s.low) fail('IndexSizeError', 'maxDecibels must be more than minDecibels'); s.high = n; }
  get smoothingTimeConstant() { return N_(this).smooth; } set smoothingTimeConstant(v) { const s = N_(this), n = real(v); if (n < 0 || n > 1) fail('IndexSizeError', 'The constant must be between 0 and 1'); s.smooth = n; set(s, 'smooth', n); }
  getFloatFrequencyData(array) { if (arguments.length < 1) few(1, arguments.length); give(array, Float32Array, spectrum(N_(this))); }
  getByteFrequencyData(array) { if (arguments.length < 1) few(1, arguments.length); const s = N_(this), k = 255 / (s.high - s.low); give(array, Uint8Array, spectrum(s), (v) => Math.max(0, Math.min(255, Math.floor(k * (v - s.low))))); }
  getFloatTimeDomainData(array) { if (arguments.length < 1) few(1, arguments.length); give(array, Float32Array, waveNow(N_(this))); }
  getByteTimeDomainData(array) { if (arguments.length < 1) few(1, arguments.length); give(array, Uint8Array, waveNow(N_(this)), (v) => Math.max(0, Math.min(255, Math.floor(128 * (1 + v))))); }
}
const spectrum = (s) => floatsOf(hSound(s.ctx.cid, 'spectrum', s.n)), waveNow = (s) => floatsOf(hSound(s.ctx.cid, 'wave', s.n));
function give(to, Kind, from, f = undefined) { if (!(to instanceof Kind)) throw new TypeError(`not a ${Kind.name}`); const n = Math.min(to.length, from.length); if (f) for (let i = 0; i < n; i++) to[i] = f(from[i]); else to.set(from.subarray(0, n)); }
idl(AnalyserNode);

// ---- the panner and the listener

const DISTANCES = ['linear', 'inverse', 'exponential'], MODELS = ['equalpower', 'HRTF'];
const PLACES = ['positionX', 'positionY', 'positionZ', 'orientationX', 'orientationY', 'orientationZ'];
const PANNER = { refDistance: [1, (v) => { if (v < 0) throw new RangeError('The distance is negative'); }], maxDistance: [10000, (v) => { if (v <= 0) throw new RangeError('The distance is not positive'); }], rolloffFactor: [1, (v) => { if (v < 0) throw new RangeError('The factor is negative'); }], coneInnerAngle: [360], coneOuterAngle: [360], coneOuterGain: [0, (v) => { if (v < 0 || v > 1) fail('InvalidStateError', 'The gain is not between 0 and 1'); }] };
class PannerNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), s = prepare(c, 'panner', [], 1, 1, { rules: { most: 2 }, mode: 'clamped-max' });
    super(); adopt(this);
    const t = Object.assign(S(this), { model: 'equalpower', distance: 'inverse', numbers: {} });
    PLACES.forEach((k, i) => { t.params[k] = newParam(c, s.n, i, i === 3 ? 1 : 0, -TOP, TOP); });
    for (const k in PANNER) t.numbers[k] = PANNER[k][0];
    channelOptions(this, d);
    if (d.panningModel !== undefined) this.panningModel = word(d.panningModel, MODELS);
    if (d.distanceModel !== undefined) this.distanceModel = word(d.distanceModel, DISTANCES);
    for (const k of PLACES) firstValue(s, k, d[k]);
    for (const k in PANNER) if (d[k] !== undefined) this[k] = d[k];
  }
  get panningModel() { return N_(this).model; } set panningModel(v) { const s = N_(this), i = MODELS.indexOf(str(v)); if (i >= 0) { s.model = MODELS[i]; set(s, 'model', i); } }
  get distanceModel() { return N_(this).distance; } set distanceModel(v) { const s = N_(this), i = DISTANCES.indexOf(str(v)); if (i >= 0) { s.distance = DISTANCES[i]; set(s, 'distance', i); } }
  setPosition(x, y, z) { if (arguments.length < 3) few(3, arguments.length); setAll(N_(this), PLACES, [x, y, z]); }
  setOrientation(x, y, z) { if (arguments.length < 3) few(3, arguments.length); setAll(N_(this), PLACES.slice(3), [x, y, z]); }
}
const setAll = (s, names, v) => { const n = v.map(single); n.forEach((x, i) => { s.params[names[i]].value = x; }); };
for (const k in PANNER) oDefine(PannerNode.prototype, k, { ...oGetDesc({ get [k]() { return N_(this).numbers[k]; }, set [k](v) { const s = N_(this), n = real(v); PANNER[k][1]?.(n); s.numbers[k] = n; set(s, k, n); } }, k), enumerable: true, configurable: true });
paramsOn(PannerNode, PLACES); idl(PannerNode);

const EARS = ['positionX', 'positionY', 'positionZ', 'forwardX', 'forwardY', 'forwardZ', 'upX', 'upY', 'upZ'];
class AudioListener {
  constructor() { illegal(); }
  setPosition(x, y, z) { if (arguments.length < 3) few(3, arguments.length); setAll(L_(this), EARS, [x, y, z]); }
  setOrientation(x, y, z, xUp, yUp, zUp) { if (arguments.length < 6) few(6, arguments.length); setAll(L_(this), EARS.slice(3), [x, y, z, xUp, yUp, zUp]); }
}
const L_ = (o) => { const s = S(o); if (!s.listener) throw new TypeError('Illegal invocation'); return s; };
for (const k of EARS) oDefine(AudioListener.prototype, k, { ...oGetDesc({ get [k]() { return L_(this).params[k]; } }, k), enumerable: true, configurable: true });
idl(AudioListener);

// ---- the sources

class AudioScheduledSourceNode extends AudioNode {
  constructor() { if (making === null) illegal(); super(); }
  start(when = 0) { begin(N_(this), moment(when)); }
  stop(when = 0) { const s = N_(this), t = moment(when); if (!s.begun) fail('InvalidStateError', 'It has not been started'); if (!s.over) set(s, 'stop', Math.max(t, 0)); }
}
handlerAccessors(AudioScheduledSourceNode.prototype, ['ended']);
idl(AudioScheduledSourceNode);
function begin(s, t) {
  if (s.begun) fail('InvalidStateError', 'It was started already');
  s.begun = true;
  // Who plays stays, even if no script holds it.
  s.ctx.playing.set(s.n, s.self);
  set(s, 'start', Math.max(t, now(s.ctx)));
}
const source = (o) => { const s = adopt(o); s.self = o; return s; };

class ConstantSourceNode extends AudioScheduledSourceNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), s = prepare(c, 'constant', [], 0, 1);
    super(); source(this).params.offset = newParam(c, s.n, 0, 1, -TOP, TOP);
    firstValue(s, 'offset', d.offset);
  }
}
paramsOn(ConstantSourceNode, ['offset']); idl(ConstantSourceNode);

const WAVES = ['sine', 'square', 'sawtooth', 'triangle', 'custom'];
class PeriodicWave {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options);
    let re = d.real === undefined ? null : listOf(d.real, single), im = d.imag === undefined ? null : listOf(d.imag, single);
    if (re && im && re.length !== im.length) fail('IndexSizeError', 'The lists have different lengths');
    if ((re ?? im)?.length < 2) fail('IndexSizeError', 'A wave has at least two numbers');
    re ??= im ? im.map(() => 0) : [0, 0]; im ??= d.real === undefined ? [0, 1] : re.map(() => 0);
    re[0] = im[0] = 0;
    const number = hSound(0, 'newWave', bytesOfList(re), bytesOfList(im), !d.disableNormalization);
    brand(this, { wave: true, ctx: c, number });
    bufferRegistry.register(this, number);
  }
}
idl(PeriodicWave);
class OscillatorNode extends AudioScheduledSourceNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), type = d.type === undefined ? 'sine' : word(d.type, WAVES);
    if (type === 'custom' && d.periodicWave === undefined) fail('InvalidStateError', 'A custom oscillator needs a wave');
    const s = prepare(c, 'oscillator', [], 0, 1);
    super(); source(this);
    Object.assign(S(this), { type: 'sine' });
    Object.assign(S(this).params, { frequency: newParam(c, s.n, 0, 440, -c.rate / 2, c.rate / 2), detune: newParam(c, s.n, 1, 0, -CENTS, CENTS) });
    channelOptions(this, d);
    if (d.periodicWave !== undefined) this.setPeriodicWave(d.periodicWave); else if (type !== 'sine') this.type = type;
    firstValue(s, 'frequency', d.frequency); firstValue(s, 'detune', d.detune);
  }
  get type() { return N_(this).type; }
  set type(v) { const s = N_(this), t = str(v), i = WAVES.indexOf(t); if (i < 0) return; if (t === 'custom') { if (s.type !== 'custom') fail('InvalidStateError', 'Use setPeriodicWave'); return; } s.type = t; hSound(s.ctx.cid, 'wave of', s.n, -1 - i); }
  setPeriodicWave(periodicWave) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = N_(this), w = typeof periodicWave === 'object' && periodicWave !== null && branded(periodicWave) ? S(periodicWave) : null;
    if (!w?.wave) throw new TypeError('not a PeriodicWave');
    if (w.ctx !== s.ctx) fail('InvalidAccessError', 'The wave is of another context');
    s.type = 'custom'; s.periodic = periodicWave;
    hSound(s.ctx.cid, 'wave of', s.n, w.number);
  }
}
paramsOn(OscillatorNode, ['frequency', 'detune']); idl(OscillatorNode);

class AudioBufferSourceNode extends AudioScheduledSourceNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = contextArg(context), d = dict(options), s = prepare(c, 'buffer', [], 0, 1);
    super(); source(this);
    Object.assign(S(this), { buffer: null, loop: false, from: 0, to: 0 });
    Object.assign(S(this).params, { playbackRate: newParam(c, s.n, 0, 1, -TOP, TOP, true, true), detune: newParam(c, s.n, 1, 0, -TOP, TOP, true, true) });
    if (d.buffer !== undefined) this.buffer = d.buffer;
    firstValue(s, 'detune', d.detune); firstValue(s, 'playbackRate', d.playbackRate);
    if (d.loop !== undefined) this.loop = d.loop;
    if (d.loopEnd !== undefined) this.loopEnd = d.loopEnd;
    if (d.loopStart !== undefined) this.loopStart = d.loopStart;
  }
  get buffer() { return N_(this).buffer; }
  set buffer(v) {
    const s = N_(this), b = bufferArg(v);
    if (b !== null) { if (s.bufferSet) fail('InvalidStateError', 'The sound was set already'); s.bufferSet = true; }
    s.buffer = b === null ? null : v;
    if (s.begun || b === null) hSound(s.ctx.cid, 'sound', s.n, b === null ? null : sendBuffer(b), false);
  }
  get loop() { return N_(this).loop; } set loop(v) { const s = N_(this); s.loop = !!v; set(s, 'loop', v ? 1 : 0); }
  get loopStart() { return N_(this).from; } set loopStart(v) { const s = N_(this); s.from = real(v); set(s, 'from', s.from); }
  get loopEnd() { return N_(this).to; } set loopEnd(v) { const s = N_(this); s.to = real(v); set(s, 'to', s.to); }
  start(when = 0, offset = undefined, duration = undefined) {
    const s = N_(this), t = moment(when), o = offset === undefined ? null : moment(offset, 'offset'), d = duration === undefined ? null : moment(duration, 'duration');
    if (s.begun) fail('InvalidStateError', 'It was started already');
    if (s.buffer !== null) hSound(s.ctx.cid, 'sound', s.n, sendBuffer(S(s.buffer)), false);
    if (o !== null) set(s, 'offset', o);
    if (d !== null) set(s, 'length', d);
    begin(s, t);
  }
}
paramsOn(AudioBufferSourceNode, ['playbackRate', 'detune']); idl(AudioBufferSourceNode);

class MediaElementAudioSourceNode extends AudioNode {
  constructor(context, options) {
    if (arguments.length < 2) few(2, arguments.length);
    const c = contextArg(context), d = dict(options), e = d.mediaElement;
    if (typeof e !== 'object' || e === null || !branded(e) || !['audio', 'video'].includes(S(e).local)) throw new TypeError('not an HTMLMediaElement');
    if (c.offline) throw new TypeError('not an AudioContext');
    if (S(e).heardBy) fail('InvalidStateError', 'The element has such a node already');
    // (The element's sound comes here, given by the film's side as it plays: 87-media.js `elementHeard`.)
    prepare(c, 'feed', [], 0, 1);
    super(); adopt(this);
    S(this).element = e; S(e).heardBy = this;
    X.elementHeard(S(e), c.cid, S(this).n);
  }
  get mediaElement() { return N_(this).element; }
}
idl(MediaElementAudioSourceNode);

// ---- MediaStream (Media Capture and Streams): here only as a way for sound to go from one place of the page to another

class MediaStreamTrack extends EventTarget {
  constructor() { if (makingTrack === null) illegal(); super(); Object.assign(S(this), makingTrack); makingTrack = null; }
  // (A track captured from a film of another site gives nothing of it: muted, part 338.)
  get kind() { return T_(this).kind; } get id() { return T_(this).uuid; } get label() { return T_(this).label; } get muted() { return !!T_(this).info?.element?.foreign; } get readyState() { return T_(this).state; }
  get enabled() { return T_(this).enabled; } set enabled(v) { T_(this).enabled = !!v; if (X.capEars?.size) X.capsAgain(); }
  clone() { const s = T_(this); return newTrack({ ...s.info, state: s.state }); }
  stop() { T_(this).state = 'ended'; if (X.capEars?.size) X.capsAgain(); }
  getSettings() { T_(this); return {}; } getConstraints() { T_(this); return {}; } getCapabilities() { T_(this); return {}; } async applyConstraints() { T_(this); }
}
let makingTrack = null;
const T_ = (o) => { const s = S(o); if (!s.track) throw new TypeError('Illegal invocation'); return s; };
handlerAccessors(MediaStreamTrack.prototype, ['mute', 'unmute', 'ended']);
idl(MediaStreamTrack);
function newTrack(info) { makingTrack = { track: true, kind: 'audio', uuid: win.crypto.randomUUID?.() ?? `${hRandom(8)}`, label: '', enabled: true, state: 'live', ...info, info }; return new MediaStreamTrack(); }
class MediaStreamTrackEvent extends Event { constructor(type, init) { if (arguments.length < 2) few(2, arguments.length); super(type, init); const d = dict(init); trackArg(d.track); S(this).track = d.track; } get track() { return S(this).track; } }
idl(MediaStreamTrackEvent);
const trackArg = (v) => { if (typeof v !== 'object' || v === null || !branded(v) || !S(v).track) throw new TypeError('not a MediaStreamTrack'); return S(v); };
const M_ = (o) => { const s = typeof o === 'object' && o !== null && branded(o) ? S(o) : null; if (!s?.stream) throw new TypeError('not a MediaStream'); return s; };
class MediaStream extends EventTarget {
  constructor(from = undefined) {
    const l = from === undefined ? [] : typeof from === 'object' && from !== null && branded(from) && S(from).stream ? [...S(from).tracks] : listOf(from, (x) => { trackArg(x); return x; });
    super();
    Object.assign(S(this), { stream: true, uuid: win.crypto.randomUUID?.() ?? `${hRandom(8)}`, tracks: new Set(l) });
  }
  get id() { return M_(this).uuid; } get active() { return [...M_(this).tracks].some((x) => S(x).state === 'live'); }
  getAudioTracks() { return this.getTracks().filter((x) => x.kind === 'audio'); } getVideoTracks() { return this.getTracks().filter((x) => x.kind === 'video'); } getTracks() { return [...M_(this).tracks]; }
  getTrackById(id) { return this.getTracks().find((x) => x.id === str(id)) ?? null; }
  addTrack(x) { trackArg(x); M_(this).tracks.add(x); } removeTrack(x) { trackArg(x); M_(this).tracks.delete(x); }
  clone() { return new MediaStream(this.getTracks().map((x) => x.clone())); }
}
handlerAccessors(MediaStream.prototype, ['addtrack', 'removetrack']);
idl(MediaStream);
const onlineArg = (v) => { const c = contextArg(v); if (c.offline) throw new TypeError('not an AudioContext'); return c; };
class MediaStreamAudioDestinationNode extends AudioNode {
  constructor(context, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = onlineArg(context), d = dict(options);
    prepare(c, 'gain', [], 1, 0, { mode: 'explicit' });
    super(); adopt(this);
    hSound(c.cid, 'param', S(this).n, 0, 0, 1);
    channelOptions(this, d);
    S(this).stream = new MediaStream([newTrack({ label: 'MediaStreamAudioDestinationNode', from: { c, n: S(this).n, node: this } })]);
  }
  get stream() { return N_(this).stream; }
}
idl(MediaStreamAudioDestinationNode);
/** The node that hears a track: the track's node joined to it when both are of the same context; a feed, given the other
 * context's output as it is made (`render`, `sendOn`), when they are not. */
const kindToHear = (c, track) => { const { from, element } = S(track).info ?? {}; return element || (from?.c && from.c !== c) ? 'feed' : 'gain'; };
let sendKeys = 0;
function hear(o, c, track) {
  const s = S(o), { from, element } = S(track).info ?? {};
  s.track = track;
  // (A track captured from an element: its sound is given by the element's side, 87-media.js `capsAgain`.)
  if (element) X.capHeard(c, s.n, track);
  else if (from?.c === c) hSound(c.cid, 'connect', from.n, 0, s.n, 0, false, true);
  else if (from?.c && from.c.state !== 'closed') {
    const key = ++sendKeys;
    (from.c.sends ??= new Map()).set(key, { c, n: s.n, from: from.n, track });
    (c.hears ??= new Set()).add(from.c);
    hSound(from.c.cid, 'send', from.n, key, true);
  }
}
/** What a context has made goes to the nodes of other contexts that hear it (while their track lives and is on). */
function sendOn(c) {
  for (const [key, l] of c.sends) {
    if (l.c.state === 'closed') { c.sends.delete(key); hSound(c.cid, 'send', l.from, key, false); continue; }
    const got = hSound(c.cid, 'sent', l.from, key);
    const t = S(l.track), g = l.gain ? l.gain() : 1;
    if (t.state === 'live' && t.enabled && g > 0) { if (got && got.length && got[0].byteLength) hSound(l.c.cid, 'feed', l.n, c.rate, ...(g === 1 ? got : got.map((b) => { const f = new Float32Array(b); for (let i = 0; i < f.length; i++) f[i] *= g; return b; }))); }
    // (A track stopped or turned off is silence at once: what was on its way is forgotten.)
    else hSound(l.c.cid, 'unfeed', l.n);
  }
}
/** A context closes: those that heard it hear nothing more, at once. */
/** A MediaElementAudioSourceNode whose element plays a `MediaStream` (part 332): it hears the stream's first sound track
 * (as a MediaStreamAudioSourceNode would), from its context or from another, while the element plays, with its volume.
 * Called again when the element's `srcObject` changes. `m` is the element's film state (87-media.js), `gain` what the
 * element lets through now (0 = silence). */
function elementStream(m, gain) {
  const o = m.s.heardBy, s = o ? S(o) : null;
  if (!s) return;
  const c = s.ctx;
  if (s.capEar) { X.capForget(s.capEar); s.capEar = null; }
  if (s.sendKey) {
    const { c: fc, from } = s.sendFrom;
    if (fc.sends?.delete(s.sendKey) && fc.state !== 'closed') hSound(fc.cid, 'send', from, s.sendKey, false);
    if (c.state !== 'closed') hSound(c.cid, 'unfeed', s.n);
    s.sendKey = 0; s.sendFrom = null;
  }
  const v = m.source, l = v !== null && S(v).stream ? [...S(v).tracks].filter((x) => S(x).kind === 'audio').sort((a, b) => (S(a).uuid < S(b).uuid ? -1 : 1)) : [];
  // (A stream captured from another element: heard as that element's captured sound, with this element's volume; part 338.)
  if (l.length && !S(l[0]).info?.from && S(l[0]).info?.element) { if (c.state !== 'closed') s.capEar = X.capHeard(c, s.n, l[0], gain); return; }
  const from = l.length ? S(l[0]).info?.from : null;
  if (!from?.c || from.c.state === 'closed' || c.state === 'closed') return;
  const key = ++sendKeys;
  (from.c.sends ??= new Map()).set(key, { c, n: s.n, from: from.n, track: l[0], gain });
  if (from.c !== c) (c.hears ??= new Set()).add(from.c);
  hSound(from.c.cid, 'send', from.n, key, true);
  s.sendKey = key; s.sendFrom = { c: from.c, from: from.n };
}
/** The output of node `from.n` of context `from.c` goes to the feed node `n` of context `c` (of the same context too), as
 * `gain()` lets it through (part 334); `closeSend` ends it, and the feed node hears silence at once. */
function openSend(c, n, from, track, gain) {
  const key = ++sendKeys;
  (from.c.sends ??= new Map()).set(key, { c, n, from: from.n, track, gain });
  if (from.c !== c) (c.hears ??= new Set()).add(from.c);
  hSound(from.c.cid, 'send', from.n, key, true);
  return { c: from.c, from: from.n, key };
}
function closeSend(h, c, n) {
  if (h.c.sends?.delete(h.key) && h.c.state !== 'closed') hSound(h.c.cid, 'send', h.from, h.key, false);
  if (c.state !== 'closed') hSound(c.cid, 'unfeed', n);
}
function unsend(c) { for (const l of c.sends?.values() ?? []) { l.c.hears?.delete(c); if (l.c.state !== 'closed') hSound(l.c.cid, 'unfeed', l.n); } c.sends?.clear(); c.hears = null; }
class MediaStreamAudioSourceNode extends AudioNode {
  constructor(context, options) {
    if (arguments.length < 2) few(2, arguments.length);
    const c = onlineArg(context), { mediaStream } = dict(options), l = [...M_(mediaStream).tracks].filter((x) => S(x).kind === 'audio').sort((a, b) => (S(a).uuid < S(b).uuid ? -1 : 1));
    if (l.length === 0) fail('InvalidStateError', 'The stream has no sound');
    prepare(c, kindToHear(c, l[0]), [], 0, 1);
    super(); adopt(this);
    S(this).mediaStream = mediaStream;
    hear(this, c, l[0]);
  }
  get mediaStream() { return N_(this).mediaStream; }
}
idl(MediaStreamAudioSourceNode);
class MediaStreamTrackAudioSourceNode extends AudioNode {
  constructor(context, options) {
    if (arguments.length < 2) few(2, arguments.length);
    const c = onlineArg(context), { mediaStreamTrack } = dict(options);
    if (trackArg(mediaStreamTrack).kind !== 'audio') fail('InvalidStateError', 'The track is not a sound');
    prepare(c, kindToHear(c, mediaStreamTrack), [], 0, 1);
    super(); adopt(this);
    hear(this, c, mediaStreamTrack);
  }
}
idl(MediaStreamTrackAudioSourceNode);

// ---- ScriptProcessorNode

class AudioProcessingEvent extends Event {
  constructor(type, init) {
    if (arguments.length < 2) few(2, arguments.length);
    super(type, init);
    const d = dict(init);
    for (const k of ['playbackTime', 'inputBuffer', 'outputBuffer']) if (d[k] === undefined) throw new TypeError(`${k} is needed`);
    bufferArg(d.inputBuffer); bufferArg(d.outputBuffer);
    Object.assign(S(this), { playbackTime: real(d.playbackTime), inputBuffer: d.inputBuffer, outputBuffer: d.outputBuffer });
  }
  get playbackTime() { return S(this).playbackTime; } get inputBuffer() { return S(this).inputBuffer; } get outputBuffer() { return S(this).outputBuffer; }
}
idl(AudioProcessingEvent);
class ScriptProcessorNode extends AudioNode { constructor() { if (making === null) illegal(); super(); } get bufferSize() { return N_(this).size; } }
handlerAccessors(ScriptProcessorNode.prototype, ['audioprocess']);
idl(ScriptProcessorNode);
function newScript(c, size, ins, outs) {
  if (size === 0) size = c.offline ? 256 : 2048;
  if (![256, 512, 1024, 2048, 4096, 8192, 16384].includes(size)) fail('IndexSizeError', 'The size must be a power of two between 256 and 16384');
  if (ins > 32 || outs > 32) fail('IndexSizeError', 'So many channels are not possible');
  if (ins === 0 && outs === 0) fail('IndexSizeError', 'It needs channels');
  prepare(c, 'script', [size, ins, outs], 1, 1, { rules: { only: ins || 1, explicit: true }, count: ins || 1, mode: 'explicit' });
  const o = new ScriptProcessorNode(), s = adopt(o);
  Object.assign(s, { size, channelsIn: ins, channelsOut: outs });
  c.scripts.set(s.n, new WeakRef(o));
  return o;
}
function runScript(c, n) {
  const o = c.scripts.get(n)?.deref(), input = hSound(c.cid, 'heard', n).map(floatsOf);
  if (!o) return;
  const s = S(o), make = (k, ch) => newBuffer(Math.max(1, k), s.size, c.rate, ch), out = make(s.channelsOut, null);
  fireAt(o, AudioProcessingEvent, 'audioprocess', { playbackTime: now(c) + s.size / c.rate, inputBuffer: make(s.channelsIn, s.channelsIn ? input : null), outputBuffer: out });
  if (s.channelsOut) hSound(c.cid, 'answered', n, ...samples(S(out)).map((x) => x.buffer));
}

// ---- the contexts

const C_ = (o) => { const s = S(o); if (!s.audioContext) throw new TypeError('Illegal invocation'); return s; };
const makers = { createAnalyser: () => AnalyserNode, createBiquadFilter: () => BiquadFilterNode, createBufferSource: () => AudioBufferSourceNode, createConstantSource: () => ConstantSourceNode, createConvolver: () => ConvolverNode, createDynamicsCompressor: () => DynamicsCompressorNode, createGain: () => GainNode, createOscillator: () => OscillatorNode, createPanner: () => PannerNode, createStereoPanner: () => StereoPannerNode, createWaveShaper: () => WaveShaperNode };
class BaseAudioContext extends EventTarget {
  constructor() { if (makingContext === null) illegal(); super(); const s = Object.assign(S(this), makingContext); makingContext = null; s.self = this; }
  get destination() { return C_(this).destination; } get sampleRate() { return C_(this).rate; } get currentTime() { const s = C_(this); return s.lastTime ?? now(s); } get listener() { return C_(this).listener; } get state() { return C_(this).state; } get renderQuantumSize() { return C_(this).quantum; }
  get audioWorklet() { const s = C_(this); return (s.worklet ??= newWorklet(s)); }
  createBuffer(numberOfChannels, length, sampleRate) { C_(this); if (arguments.length < 3) few(3, arguments.length); return newBuffer(count(numberOfChannels), count(length), single(sampleRate)); }
  createChannelMerger(numberOfInputs = 6) { return new ChannelMergerNode(this, { numberOfInputs }); }
  createChannelSplitter(numberOfOutputs = 6) { return new ChannelSplitterNode(this, { numberOfOutputs }); }
  createDelay(maxDelayTime = 1) { return new DelayNode(this, { maxDelayTime }); }
  createIIRFilter(feedforward, feedback) { C_(this); if (arguments.length < 2) few(2, arguments.length); return new IIRFilterNode(this, { feedforward, feedback }); }
  createPeriodicWave(real, imag, constraints = undefined) { C_(this); if (arguments.length < 2) few(2, arguments.length); return new PeriodicWave(this, { real, imag, disableNormalization: !!dict(constraints).disableNormalization }); }
  createScriptProcessor(bufferSize = 0, numberOfInputChannels = 2, numberOfOutputChannels = 2) { return newScript(C_(this), count(bufferSize), count(numberOfInputChannels), count(numberOfOutputChannels)); }
  decodeAudioData(audioData, successCallback = undefined, errorCallback = undefined) {
    let s;
    try {
      s = C_(this);
      if (arguments.length < 1) few(1, arguments.length);
      if (Object.prototype.toString.call(audioData) !== '[object ArrayBuffer]') throw new TypeError('not an ArrayBuffer');
      if (S(win).dead) fail('InvalidStateError', 'The page is gone');
    } catch (e) { return Promise.reject(e); }
    const bad = (name, text) => { const e = new DOMException(text, name); later(() => { if (typeof errorCallback === 'function') rApply(errorCallback, undefined, [e]); }); return Promise.reject(e); };
    if (audioData.detached) return bad('DataCloneError', 'The buffer is gone');
    const bytes = audioData.transfer(), r = hSound(0, 'decode', bytes, s.rate);
    return new Promise((ok, no) => later(() => {
      if (r === null) { const e = new DOMException('The sound cannot be decoded', 'EncodingError'); if (typeof errorCallback === 'function') rApply(errorCallback, undefined, [e]); no(e); return; }
      const [number, channels, length] = r, b = newBuffer(channels, length, s.rate, null, number);
      if (typeof successCallback === 'function') rApply(successCallback, undefined, [b]);
      ok(b);
    }));
  }
}
for (const k in makers) { const X = makers[k]; oDefine(BaseAudioContext.prototype, k, { value: { [k]() { C_(this); return new (X())(this); } }[k], writable: true, enumerable: true, configurable: true }); }
handlerAccessors(BaseAudioContext.prototype, ['statechange']);
idl(BaseAudioContext);
let makingContext = null;
class AudioDestinationNode extends AudioNode { constructor() { if (making === null) illegal(); super(); } get maxChannelCount() { const s = N_(this); return s.ctx.offline ? s.count : 2; } }
idl(AudioDestinationNode);

function sizeHint(v) { if (v === undefined) return 128; if (v === 'default' || v === 'hardware') return 128; if (typeof v === 'string') throw new TypeError(`'${v}' is not a size`); const n = count(v); return n; }
function openContext(offline, channels, rate, quantum) {
  const id = hSound(0, 'open', rate, channels, quantum);
  return { audioContext: true, offline, cid: id, rate, channels, quantum, state: 'suspended', playing: new Map(), scripts: new Map(), worklets: new Map(), suspends: [], lastTime: null };
}
function furnish(o) {
  const c = S(o);
  making = { audioNode: true, destination: true, ctx: c, n: 1, ins: 1, outs: 1, count: c.channels, mode: 'explicit', spread: 'speakers', rules: c.offline ? {} : { most: 2 }, edges: [], params: {} };
  c.destination = new AudioDestinationNode();
  const params = {};
  EARS.forEach((k, i) => { params[k] = newParam(c, 0, i, i === 5 ? -1 : i === 7 ? 1 : 0, -TOP, TOP); });
  c.listener = brand(oCreate(AudioListener.prototype), { listener: true, params });
  contextRegistry.register(o, c.cid);
  return c;
}
function setState(c, v) { if (c.state === v) return; c.state = v; later(() => { if (!S(win).dead) fireAt(c.self, Event, 'statechange'); }); }
/** Renders up to so many frames; scripts that make sound run on the way. `false` = stopped (nothing more to do). */
function render(c, frames) {
  const end = hSound(c.cid, 'frame') + frames;
  for (;;) {
    const left = end - hSound(c.cid, 'frame');
    if (left <= 0) break;
    const [kind, n, work] = hSound(c.cid, 'render', left);
    charge(work);
    if (kind === 1) runScript(c, n); else if (kind === 2) runWorklet(c, n); else break;
    if (c.state === 'closed') break;
  }
  if (c.sends?.size) sendOn(c);
  for (const n of hSound(c.cid, 'ended')) {
    const o = c.playing.get(n);
    c.playing.delete(n);
    if (o === undefined) continue;
    S(o).over = true;
    later(() => { if (c.state !== 'closed' || c.offline) fireAt(o, Event, 'ended'); });
  }
}

class AudioSinkInfo { constructor() { illegal(); } get type() { return S(this).type; } }
idl(AudioSinkInfo);
class AudioPlaybackStats {
  constructor() { illegal(); }
  get underrunDuration() { S(this); return 0; } get underrunEvents() { S(this); return 0; } get totalDuration() { return now(S(this).ctx); } get averageLatency() { S(this); return 0; } get minimumLatency() { S(this); return 0; } get maximumLatency() { S(this); return 0; }
  resetLatency() { S(this); }
  toJSON() { const o = {}; for (const k of ['underrunDuration', 'underrunEvents', 'totalDuration', 'averageLatency', 'minimumLatency', 'maximumLatency']) o[k] = this[k]; return o; }
}
idl(AudioPlaybackStats);
const A_ = (o) => { const s = C_(o); if (s.offline) throw new TypeError('Illegal invocation'); return s; };
const AHEAD = 0.05;
class AudioContext extends BaseAudioContext {
  constructor(contextOptions = undefined) {
    if (S(win).dead) fail('InvalidStateError', 'The page is gone');
    const d = dict(contextOptions);
    if (d.latencyHint !== undefined && typeof d.latencyHint !== 'number') word(d.latencyHint, ['balanced', 'interactive', 'playback']); else if (d.latencyHint !== undefined) real(d.latencyHint);
    const rate = d.sampleRate === undefined ? hSound(0, 'rate') : single(d.sampleRate);
    if (!fitRate(rate)) fail('NotSupportedError', 'The rate is not possible');
    const sink = d.sinkId === undefined ? '' : sinkArg(d.sinkId), q = sizeHint(d.renderSizeHint);
    if (q === 0 || q > 6 * rate) fail('NotSupportedError', 'The size of a block is not possible');
    makingContext = openContext(false, 2, rate, q);
    super();
    const c = furnish(this);
    c.sink = sink; c.asked = null; c.waits = [];
    liveContexts.add(c);
    if (hSound(0, 'allowed') || userActive()) { later(() => startClock(c)); } else c.blocked = true;
    c.end = () => { closeContext(c); c.state = 'closed'; };
    S(win).ending.add(c.end);
  }
  get baseLatency() { const s = A_(this); return s.quantum / s.rate; } get outputLatency() { A_(this); return 0; }
  get sinkId() { return A_(this).sink; }
  get playbackStats() { const s = A_(this); return (s.stats ??= brand(oCreate(AudioPlaybackStats.prototype), { ctx: s })); }
  getOutputTimestamp() { const s = A_(this), at = now(s); if (s.startedAt === undefined || at === 0) return { contextTime: 0, performanceTime: 0 }; const t = win.performance.now(); return { contextTime: Math.max(0, Math.min(at, s.base + (hNow() - s.startedAt) / 1000)), performanceTime: t }; }
  async resume() { const s = A_(this); active(); if (s.state === 'closed') fail('InvalidStateError', 'The context is closed'); if (s.blocked && !userActive() && !hSound(0, 'allowed')) { await new Promise((r) => { s.waits.push(r); }); return; } await new Promise((r) => later(r)); startClock(s); }
  async suspend() { const s = A_(this); active(); if (s.state === 'closed') fail('InvalidStateError', 'The context is closed'); s.blocked = false; await new Promise((r) => later(r)); if (s.state === 'closed') return; stopClock(s); setState(s, 'suspended'); }
  async close() { const s = A_(this); active(); if (s.state === 'closed' || s.closing) fail('InvalidStateError', 'The context is closed'); s.closing = true; await new Promise((r) => later(r)); closeContext(s); }
  async setSinkId(sinkId) { const s = A_(this); if (arguments.length < 1) few(1, arguments.length); if (!useFeature(S(document), 'speaker-selection')) fail('NotAllowedError', 'The page may not choose the speakers'); const t = sinkArg(sinkId); if (s.state === 'closed') fail('InvalidStateError', 'The context is closed'); if (t === s.sink || (typeof t === 'object' && typeof s.sink === 'object')) return; if (typeof t === 'string' && t !== '') fail('NotFoundError', 'There is no such device'); await new Promise((r) => later(r)); s.sink = t; later(() => fireAt(s.self, Event, 'sinkchange')); }
  createMediaElementSource(mediaElement) { if (arguments.length < 1) few(1, arguments.length); return new MediaElementAudioSourceNode(this, { mediaElement }); }
  createMediaStreamSource(mediaStream) { if (arguments.length < 1) few(1, arguments.length); return new MediaStreamAudioSourceNode(this, { mediaStream }); }
  createMediaStreamTrackSource(mediaStreamTrack) { if (arguments.length < 1) few(1, arguments.length); return new MediaStreamTrackAudioSourceNode(this, { mediaStreamTrack }); }
  createMediaStreamDestination() { return new MediaStreamAudioDestinationNode(this); }
}
const active = () => { if (S(win).dead) fail('InvalidStateError', 'The page is gone'); };
const sinkArg = (v) => { if (typeof v !== 'object' || v === null) return str(v); const t = word(v.type, ['none']); return brand(oCreate(AudioSinkInfo.prototype), { type: t }); };
handlerAccessors(AudioContext.prototype, ['sinkchange', 'error']);
idl(AudioContext);
oDefine(win, 'webkitAudioContext', { value: AudioContext, writable: true, configurable: true });
const liveContexts = new Set();
/** A context that plays renders a little ahead of the clock, every few milliseconds. */
function startClock(c) {
  if (c.state !== 'suspended') return;
  c.blocked = false;
  setState(c, 'running');
  c.startedAt = hNow(); c.base = now(c);
  const tick = () => {
    if (c.state !== 'running') return;
    // (The contexts that this one hears make theirs first, so that their sound is here before it is needed.)
    for (const p of c.hears ?? []) if (p.sends?.size) catchUp(p);
    catchUp(c);
    hSound(c.cid, 'play', typeof c.sink === 'string');
    c.timer = addTimer(tick, Math.max(10, 1000 * c.quantum / c.rate), false, []);
  };
  for (const r of c.waits.splice(0)) r();
  tick();
}
/** A playing context renders up to where its clock is, and a little ahead. */
function catchUp(c) {
  if (c.state !== 'running' || c.startedAt === undefined || c.catching) return;
  c.catching = true;
  try {
    const want = (c.base + (hNow() - c.startedAt) / 1000 + AHEAD) * c.rate, have = hSound(c.cid, 'frame');
    // (After a long stop the sound goes on from where it was, not all at once.)
    if (want - have > c.rate) { c.base = have / c.rate; c.startedAt = hNow(); render(c, c.quantum); } else if (want > have) render(c, want - have);
  } finally { c.catching = false; }
}
function stopClock(c) { if (c.timer !== undefined) timers.delete(c.timer); c.timer = undefined; }
function closeContext(c) { if (c.end) { S(win).ending.delete(c.end); c.end = null; } stopClock(c); liveContexts.delete(c); c.lastTime = now(c); setState(c, 'closed'); c.playing.clear(); unsend(c); endWorklet(c); }

class OfflineAudioCompletionEvent extends Event {
  constructor(type, init) { if (arguments.length < 2) few(2, arguments.length); super(type, init); const d = dict(init); if (d.renderedBuffer === undefined || bufferArg(d.renderedBuffer) === null) throw new TypeError('renderedBuffer is needed'); S(this).renderedBuffer = d.renderedBuffer; }
  get renderedBuffer() { return S(this).renderedBuffer; }
}
idl(OfflineAudioCompletionEvent);
const O_ = (o) => { const s = C_(o); if (!s.offline) throw new TypeError('Illegal invocation'); return s; };
class OfflineAudioContext extends BaseAudioContext {
  constructor(a, length = undefined, sampleRate = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    if (arguments.length === 2) few(3, 2);
    if (S(win).dead) fail('InvalidStateError', 'The page is gone');
    let n, l, r, q = 128;
    if (arguments.length === 1) {
      if (typeof a !== 'object' || a === null) throw new TypeError('The options are not an object');
      if (a.sampleRate === undefined) throw new TypeError('sampleRate is needed');
      n = a.numberOfChannels === undefined ? 1 : count(a.numberOfChannels); l = a.length === undefined || a.length === null ? null : count(a.length); r = single(a.sampleRate); q = sizeHint(a.renderSizeHint);
    } else { n = count(a); l = count(length); r = single(sampleRate); }
    if (n === 0 || n > 32 || l === 0 || !fitRate(r) || q === 0 || q > 6 * r) fail('NotSupportedError', 'Such a context is not possible');
    if (l !== null && l * n > 1 << 28) throw new RangeError('The sound is too long');
    makingContext = openContext(true, n, r, q);
    super();
    const c = furnish(this);
    Object.assign(c, { length: l, given: 0, parts: [], started: false });
    // (Once it is done, the page holds nothing of it at its end.)
    c.end = () => { c.state = 'closed'; c.parts.length = 0; };
    S(win).ending.add(c.end);
  }
  get length() { return O_(this).length; }
  async startRendering(chunkSize = undefined) {
    const s = O_(this), size = chunkSize === undefined || chunkSize === null ? null : count(chunkSize), whole = (n) => Math.ceil(n / s.quantum) * s.quantum;
    active();
    if (size === 0) fail('NotSupportedError', 'The part is empty');
    if (s.state === 'closed' || s.closing || (s.length !== null && s.given >= s.length)) fail('InvalidStateError', 'There is nothing more to render');
    const end = Math.min(s.given + (size === null ? (s.length === null ? s.quantum : whole(s.length - s.given)) : whole(size)), s.length ?? Infinity), from = s.given;
    s.given = end;
    const first = !s.started;
    s.started = true;
    return new Promise((ok, no) => { s.parts.push({ from, end, ok, no }); if (first) later(() => { setState(s, 'running'); later(() => goOn(s)); }); else if (s.parts.length === 1) later(() => goOn(s)); });
  }
  async suspend(suspendTime) {
    const s = O_(this);
    if (arguments.length < 1) few(1, arguments.length);
    const t = real(suspendTime);
    active();
    if (t < 0) fail('InvalidStateError', 'The time is negative');
    const f = Math.ceil(t * s.rate / s.quantum - 1e-9) * s.quantum;
    if (f < hSound(s.cid, 'frame') + (s.started && s.state === 'running' ? 1 : 0) || f >= (s.length ?? Infinity) || s.suspends.some((x) => x.f === f)) fail('InvalidStateError', 'It cannot stop then');
    return new Promise((ok) => { s.suspends.push({ f, ok }); s.suspends.sort((x, y) => x.f - y.f); });
  }
  async resume() { const s = O_(this); active(); if (!s.started || s.state === 'closed') fail('InvalidStateError', 'It is not stopped'); if (s.state === 'running') return; setState(s, 'running'); later(() => goOn(s)); }
  async close() { const s = O_(this); active(); if (s.state === 'closed') fail('InvalidStateError', 'It is closed'); s.closing = true; if (s.parts.length > 0) await new Promise((r) => { s.idle = r; }); s.lastTime = now(s); S(win).ending.delete(s.end); setState(s, 'closed'); }
}
handlerAccessors(OfflineAudioContext.prototype, ['complete']);
idl(OfflineAudioContext);
/** Renders a part of what was asked for, then lets the page do other things. */
function goOn(s) {
  if (s.state !== 'running' || s.parts.length === 0) return;
  const at = hSound(s.cid, 'frame'), stop = s.suspends[0], part = s.parts[0];
  if (at < part.end) {
    if (stop !== undefined && stop.f <= at) { s.suspends.shift(); setState(s, 'suspended'); stop.ok(); return; }
    const upto = Math.min(stop?.f ?? Infinity, part.end, at + 1024 * s.quantum);
    try { render(s, upto - at); } catch (e) { s.parts.shift(); part.no(e); return; }
    later(() => goOn(s));
    return;
  }
  const n = part.end - part.from, ch = hSound(s.cid, 'result').map((b) => { const f = floatsOf(b); return f.length === n ? f : f.slice(0, n); }), b = newBuffer(s.channels, n, s.rate, ch), last = s.length !== null && part.end >= s.length;
  s.parts.shift();
  if (last) s.lastTime = at / s.rate;
  part.ok(b);
  if (last) { S(win).ending.delete(s.end); setState(s, 'closed'); later(() => { fireAt(s.self, OfflineAudioCompletionEvent, 'complete', { renderedBuffer: b }); }); }
  if (s.parts.length > 0) later(() => goOn(s)); else s.idle?.();
}

const worklets = makeWorkletKit({ contextArg, prepare, adopt, channelOptions, newParam, word, count, single, real, listOf, floatsOf, later, fireAt, N_, AudioNode, TOP, now });
const { newWorklet, runWorklet, endWorklet } = worklets;
return { newTrack, MediaStreamTrack, elementStream, openSend, closeSend };
}
