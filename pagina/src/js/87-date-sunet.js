// The sound of WebCodecs that is not coded (WebCodecs 9.2 "AudioData"): samples of one of eight formats (u8, s16, s32,
// f32, each interleaved or one plane per channel), with their rate and time. They are copied in at the constructor and
// out with copyTo (in any of the formats: WebCodecs asks for f32-planar, the others are allowed and given too).

let audioDataParts = null;
const audioDataKit = () => (audioDataParts ??= makeAudioDataKit());
lazy('AudioData', audioDataKit);

function makeAudioDataKit() {
const FORMATS = ['u8', 's16', 's32', 'f32', 'u8-planar', 's16-planar', 's32-planar', 'f32-planar'];
const SIZE = { u8: 1, s16: 2, s32: 4, f32: 4 };
const base = (f) => f.replace('-planar', '');
const planar = (f) => f.endsWith('-planar');
const A = (o) => { const s = S(o); if (!s.audioData) throw new TypeError('Illegal invocation'); return s; };
/** [EnforceRange] numbers. */
const whole = (v, what, least, most) => {
  const n = +v;
  if (!Number.isFinite(n)) throw new TypeError(`${what} is not a finite number`);
  const t = Math.trunc(n);
  if (t < least || t > most) throw new TypeError(`${what} is out of range`);
  return t;
};
/** The bytes of an (Allow)SharedBufferSource, as a view on them; null = not one. */
const viewOf = (v) => {
  if (ArrayBuffer.isView(v)) return new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
  const tag = Object.prototype.toString.call(v);
  return tag === '[object ArrayBuffer]' || tag === '[object SharedArrayBuffer]' ? new Uint8Array(v) : null;
};
const formatOf = (v, what) => { const f = str(v); if (!FORMATS.includes(f)) throw new TypeError(`'${f}' is not a valid ${what}`); return f; };
/** One sample as stored: little-endian, as the platforms that WebCodecs knows. */
function read(dv, type, at) {
  switch (type) {
    case 'u8': return dv.getUint8(at);
    case 's16': return dv.getInt16(at, true);
    case 's32': return dv.getInt32(at, true);
    default: return dv.getFloat32(at, true);
  }
}
function write(dv, type, at, v) {
  switch (type) {
    case 'u8': dv.setUint8(at, v); break;
    case 's16': dv.setInt16(at, v, true); break;
    case 's32': dv.setInt32(at, v, true); break;
    default: dv.setFloat32(at, v, true);
  }
}
const clamp = (x, a, b) => (x < a ? a : x > b ? b : x);
/** A sample from one type to another: whole numbers by shifting (the extremes and silence stay exact), floats scaled. */
function convert(v, from, to) {
  if (from === to) return v;
  const shift = { u8: 24, s16: 16, s32: 0 };
  if (from !== 'f32' && to !== 'f32') {
    const signed = from === 'u8' ? v - 128 : v;
    const s32 = signed * 2 ** shift[from];
    const out = Math.floor(s32 / 2 ** shift[to]);
    return to === 'u8' ? out + 128 : out;
  }
  if (to === 'f32') return from === 'u8' ? (v - 128) / 128 : from === 's16' ? v / 32768 : v / 2147483648;
  const x = Number.isNaN(v) ? 0 : v;
  if (to === 'u8') return clamp(Math.round(x * 128 + 128), 0, 255);
  if (to === 's16') return clamp(Math.round(x * 32768), -32768, 32767);
  return clamp(Math.round(x * 2147483648), -2147483648, 2147483647);
}
/** "Create an AudioData" from its init (9.2.2), the checks of "valid AudioDataInit" first. */
function dataState(init) {
  const d = dict(init);
  for (const k of ['sampleRate', 'numberOfFrames', 'numberOfChannels', 'timestamp', 'data', 'format']) if (d[k] === undefined) throw new TypeError(`\`${k}\` is missing`);
  const format = formatOf(d.format, 'AudioSampleFormat');
  const rate = +d.sampleRate;
  if (!Number.isFinite(rate)) throw new TypeError('sampleRate is not a finite number');
  if (!(rate > 0)) throw new TypeError('sampleRate must be more than 0');
  const frames = whole(d.numberOfFrames, 'numberOfFrames', 0, 4294967295);
  const channels = whole(d.numberOfChannels, 'numberOfChannels', 0, 4294967295);
  const timestamp = whole(d.timestamp, 'timestamp', -Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER);
  if (frames === 0) throw new TypeError('numberOfFrames must be more than 0');
  if (channels === 0) throw new TypeError('numberOfChannels must be more than 0');
  const data = viewOf(d.data);
  if (data === null) throw new TypeError('`data` is not a BufferSource');
  const need = frames * channels * SIZE[base(format)];
  if (data.byteLength < need) throw new TypeError(`\`data\` is too small: ${need} bytes are needed`);
  if (need > 2 ** 30) throw new RangeError('The sound is too long');
  const transfer = d.transfer === undefined ? [] : Array.from(d.transfer, (b) => { if (Object.prototype.toString.call(b) !== '[object ArrayBuffer]') throw new TypeError('`transfer` holds something that is not an ArrayBuffer'); return b; });
  if (transfer.some((b, i) => transfer.indexOf(b) !== i)) fail('DataCloneError', 'An ArrayBuffer is twice in `transfer`');
  if (transfer.some((b) => b.detached)) fail('DataCloneError', 'An ArrayBuffer in `transfer` was given away');
  const bytes = new Uint8Array(need);
  bytes.set(data.subarray(0, need));
  for (const b of transfer) b.transfer();
  return { audioData: true, closed: false, format, rate, frames, channels, timestamp, bytes };
}
/** "Compute Copy Element Count" (9.2.5): the samples to copy, after the checks; and the format given out. */
function copyCount(s, options) {
  const o = dict(options);
  if (o.planeIndex === undefined) throw new TypeError('`planeIndex` is missing');
  const plane = whole(o.planeIndex, 'planeIndex', 0, 4294967295);
  const to = o.format === undefined ? s.format : formatOf(o.format, 'AudioSampleFormat');
  if (!planar(to) && plane > 0) throw new RangeError('An interleaved format has only plane 0');
  if (planar(to) && plane >= s.channels) throw new RangeError(`There are only ${s.channels} planes`);
  const offset = o.frameOffset === undefined ? 0 : whole(o.frameOffset, 'frameOffset', 0, 4294967295);
  if (offset >= s.frames) throw new RangeError('frameOffset is past the last frame');
  let count = s.frames - offset;
  if (o.frameCount !== undefined) {
    const n = whole(o.frameCount, 'frameCount', 0, 4294967295);
    if (n > count) throw new RangeError('frameCount is more than the frames there are');
    count = n;
  }
  return { plane, to, offset, count, elements: planar(to) ? count : count * s.channels };
}
function copyTo(s, destination, options) {
  if (s.closed) fail('InvalidStateError', 'The AudioData is closed');
  const c = copyCount(s, options), size = SIZE[base(c.to)];
  const view = viewOf(destination);
  if (view === null) throw new TypeError('The destination is not a BufferSource');
  if (view.byteLength < c.elements * size) throw new RangeError('The destination is too small');
  const from = base(s.format), to = base(c.to), fromSize = SIZE[from];
  // (Quick ways: the same sample type, a stretch of bytes as it is; floats from one layout to the other, as floats.)
  if (from === to && (planar(s.format) === planar(c.to) || s.channels === 1)) {
    const first = planar(s.format) ? c.plane * s.frames + c.offset : c.offset * s.channels;
    view.set(s.bytes.subarray(first * size, (first + c.elements) * size));
    return;
  }
  if (from === 'f32' && to === 'f32' && s.bytes.byteOffset % 4 === 0 && view.byteOffset % 4 === 0) {
    const a = new Float32Array(s.bytes.buffer, s.bytes.byteOffset, s.bytes.byteLength >> 2), b = new Float32Array(view.buffer, view.byteOffset, view.byteLength >> 2);
    const n = s.frames, k = s.channels;
    if (planar(c.to)) { const st = planar(s.format) ? 1 : k, o = planar(s.format) ? c.plane * n : c.plane; for (let i = 0; i < c.count; i++) b[i] = a[o + (c.offset + i) * st]; }
    else for (let i = 0; i < c.count; i++) for (let ch = 0; ch < k; ch++) b[i * k + ch] = a[ch * n + c.offset + i];
    return;
  }
  const src = new DataView(s.bytes.buffer, s.bytes.byteOffset, s.bytes.byteLength);
  const dst = new DataView(view.buffer, view.byteOffset, view.byteLength);
  const at = (ch, f) => (planar(s.format) ? ch * s.frames + f : f * s.channels + ch) * fromSize;
  if (planar(c.to)) {
    for (let i = 0; i < c.count; i++) write(dst, to, i * size, convert(read(src, from, at(c.plane, c.offset + i)), from, to));
  } else {
    for (let i = 0; i < c.count; i++) for (let ch = 0; ch < s.channels; ch++) write(dst, to, (i * s.channels + ch) * size, convert(read(src, from, at(ch, c.offset + i)), from, to));
  }
}
class AudioData {
  constructor(init) {
    if (arguments.length < 1) few(1, 0);
    brand(this, dataState(init));
  }
  get format() { const s = A(this); return s.closed ? null : s.format; }
  get sampleRate() { const s = A(this); return s.closed ? 0 : s.rate; }
  get numberOfFrames() { const s = A(this); return s.closed ? 0 : s.frames; }
  get numberOfChannels() { const s = A(this); return s.closed ? 0 : s.channels; }
  get duration() { const s = A(this); return s.closed ? 0 : Math.trunc(s.frames / s.rate * 1e6); }
  get timestamp() { return A(this).timestamp; }
  allocationSize(options) {
    const s = A(this);
    if (arguments.length < 1) few(1, 0);
    if (s.closed) fail('InvalidStateError', 'The AudioData is closed');
    const c = copyCount(s, options);
    return c.elements * SIZE[base(c.to)];
  }
  copyTo(destination, options) {
    const s = A(this);
    if (arguments.length < 2) few(2, arguments.length);
    copyTo(s, destination, options);
  }
  clone() {
    const s = A(this);
    if (s.closed) fail('InvalidStateError', 'The AudioData is closed');
    return cloneData(s);
  }
  close() { closeData(A(this)); }
}
idl(AudioData);
/** A copy that shares the samples (they never change). */
const cloneData = (s) => brand(oCreate(AudioData.prototype), { ...s });
function closeData(s) { s.closed = true; s.bytes = new Uint8Array(0); }
return { AudioData, cloneData, closeData };
}
