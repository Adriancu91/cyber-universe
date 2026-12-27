// The coded pieces of films and sounds (WebCodecs: EncodedVideoChunk, EncodedAudioChunk). They only hold bytes; the
// coders and decoders that make and use them are elsewhere.

let chunkParts = null;
const chunkKit = () => (chunkParts ??= makeChunkKit());
lazy('EncodedVideoChunk EncodedAudioChunk', chunkKit);

function makeChunkKit() {
const C = (o) => { const s = S(o); if (!s.chunk) throw new TypeError('Illegal invocation'); return s; };
/** [EnforceRange] long long / unsigned long long. */
const whole = (v, what, unsigned) => {
  const n = +v;
  if (!Number.isFinite(n)) throw new TypeError(`${what} is not a finite number`);
  const t = Math.trunc(n);
  if (t > Number.MAX_SAFE_INTEGER || t < (unsigned ? 0 : -Number.MAX_SAFE_INTEGER)) throw new TypeError(`${what} is out of range`);
  return t;
};
/** The bytes of an (Allow)SharedBufferSource, as a view on them; null = not one. */
const viewOf = (v) => {
  if (ArrayBuffer.isView(v)) return new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
  const tag = Object.prototype.toString.call(v);
  return tag === '[object ArrayBuffer]' || tag === '[object SharedArrayBuffer]' ? new Uint8Array(v) : null;
};
/** "Create an EncodedVideoChunk / EncodedAudioChunk" from its init (WebCodecs 8.1.2, 8.2.2). */
function chunkState(init, audio) {
  const d = dict(init);
  if (d.type === undefined) throw new TypeError('`type` is missing');
  const type = str(d.type);
  if (type !== 'key' && type !== 'delta') throw new TypeError(`'${type}' is not an EncodedChunkType`);
  if (d.timestamp === undefined) throw new TypeError('`timestamp` is missing');
  const timestamp = whole(d.timestamp, 'timestamp', false);
  const duration = d.duration === undefined ? null : whole(d.duration, 'duration', true);
  if (d.data === undefined) throw new TypeError('`data` is missing');
  const data = viewOf(d.data);
  if (data === null) throw new TypeError('`data` is not a BufferSource');
  const transfer = d.transfer === undefined ? [] : Array.from(d.transfer, (b) => { if (Object.prototype.toString.call(b) !== '[object ArrayBuffer]') throw new TypeError('`transfer` holds something that is not an ArrayBuffer'); return b; });
  if (transfer.some((b, i) => transfer.indexOf(b) !== i)) fail('DataCloneError', 'An ArrayBuffer is twice in `transfer`');
  if (transfer.some((b) => b.detached)) fail('DataCloneError', 'An ArrayBuffer in `transfer` was given away');
  const bytes = data.buffer.detached ? new Uint8Array(0) : data.slice();
  for (const b of transfer) b.transfer();
  return { chunk: true, audio, type, timestamp, duration, bytes };
}
function copyTo(s, destination) {
  const view = viewOf(destination);
  if (view === null) throw new TypeError('The destination is not a BufferSource');
  if (view.buffer.detached) throw new TypeError('The destination was given away');
  if (view.byteLength < s.bytes.length) throw new TypeError('The destination is too small');
  view.set(s.bytes);
}
class EncodedVideoChunk {
  constructor(init) {
    if (arguments.length < 1) few(1, 0);
    brand(this, chunkState(init, false));
  }
  get type() { return C(this).type; } get timestamp() { return C(this).timestamp; } get duration() { return C(this).duration; } get byteLength() { return C(this).bytes.length; }
  copyTo(destination) { const s = C(this); if (arguments.length < 1) few(1, 0); copyTo(s, destination); }
}
idl(EncodedVideoChunk);
class EncodedAudioChunk {
  constructor(init) {
    if (arguments.length < 1) few(1, 0);
    brand(this, chunkState(init, true));
  }
  get type() { return C(this).type; } get timestamp() { return C(this).timestamp; } get duration() { return C(this).duration; } get byteLength() { return C(this).bytes.length; }
  copyTo(destination) { const s = C(this); if (arguments.length < 1) few(1, 0); copyTo(s, destination); }
}
idl(EncodedAudioChunk);
/** The copy of a chunk in this window (structured clone: the bytes never change, so they are shared). */
const cloneChunk = (s) => brand(oCreate((s.audio ? EncodedAudioChunk : EncodedVideoChunk).prototype), { ...s });
return { EncodedVideoChunk, EncodedAudioChunk, cloneChunk };
}
