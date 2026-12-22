// Streams (Streams Standard), step by step as the standard writes them: ReadableStream (4), WritableStream (5),
// TransformStream (6), queuing strategies (7), streams sent to another window or worker (8.2), and what is made of
// them: compression, the text streams of the Encoding Standard. Inside, nothing goes through functions a page can replace.

const { react } = newRealm;
const none = () => {};
const NO_OPTIONS = oCreate(null);
const optionsArg = (v) => (v === undefined || v === null ? NO_OPTIONS : dict(v));
/** "A promise resolved with" a value that may be a promise. */
const promiseOf = (v) => new Promise((ok) => ok(v));
/** A promise nobody has to look at. */
const unwatched = (p) => { react(p, none, none); return p; };
/** A promise we settle ourselves; nobody has to look at its rejection. */
function deferred() {
  const d = Promise.withResolvers(), { resolve, reject } = d;
  d.settled = false;
  d.resolve = (v) => { d.settled = true; resolve(v); };
  d.reject = (e) => { d.settled = true; reject(e); };
  unwatched(d.promise);
  return d;
}
const refuse = (d, e) => { if (d.settled) { d = deferred(); } d.reject(e); return d; };
/** Calls a function of the source: what it gives or throws, as a promise. */
const asked = (f, ...a) => { if (f === undefined) return Promise.resolve(undefined); try { return Promise.resolve(f(...a)); } catch (e) { return Promise.reject(e); } };
/** "Reacting to" a promise, with a promise for the result. */
function chain(p, ok, no) {
  const d = Promise.withResolvers(), run = (f) => (v) => { try { d.resolve(f(v)); } catch (e) { d.reject(e); } };
  react(p, ok ? run(ok) : d.resolve, no ? run(no) : d.reject);
  return d.promise;
}
const methodOf = (d, k) => { const f = d[k]; if (f === undefined) return undefined; if (typeof f !== 'function') throw new TypeError(`${k} is not a function`); return (...a) => rApply(f, d, a); };
/** The same for a function that gives a promise (what it gives is put in a new one, as Web IDL says). */
const promiseMethod = (d, k) => { const f = methodOf(d, k); return f && ((...a) => promiseOf(f(...a))); };
const objectArg = (d) => { if (d === undefined) return NO_OPTIONS; if ((typeof d !== 'object' && typeof d !== 'function') || d === null) throw new TypeError('not an object'); return d; };
const markOf = (q, d) => { const m = q.highWaterMark === undefined ? d : +q.highWaterMark; if (Number.isNaN(m) || m < 0) throw new RangeError('Bad highWaterMark'); return m; };
const sizeOf = (q) => { const f = q.size; if (f === undefined) return undefined; if (typeof f !== 'function') throw new TypeError('size is not a function'); return (x) => f(x); };

// ---- a queue with sizes (8.1): { queue, sizes, total }

function queueAdd(c, v, n) {
  if (!(n >= 0) || n === Infinity) throw new RangeError('Bad size of a chunk');
  c.queue.push(v); c.sizes.push(n); c.total += n;
}
function queueTake(c) { const v = c.queue.shift(); c.total = Math.max(0, c.total - c.sizes.shift()); return v; }
function queueEmpty(c) { c.queue = []; c.sizes = []; c.total = 0; }

// ---- ReadableStream. State: { rs, self, state, error, reader, disturbed, c }; a reader: { reading, byob, self, stream, closed, reads }

const isReadable = (v) => branded(v) && S(v).rs === true;
const isWritable = (v) => branded(v) && S(v).ws === true;
function streamArg(v) { if (isReadable(v)) return S(v); throw new TypeError('not a ReadableStream'); }
const writableArg = (v) => { if (isWritable(v)) return S(v); throw new TypeError('not a WritableStream'); };
const hasDefault = (st) => st.reader !== null && !st.reader.byob;
const hasByob = (st) => st.reader !== null && st.reader.byob;

function readableClose(st) {
  st.state = 'closed';
  const r = st.reader;
  if (r === null) return;
  r.closed.resolve(undefined);
  if (!r.byob) for (const q of r.reads.splice(0)) q.close();
}
function readableError(st, e) {
  st.state = 'errored'; st.error = e;
  const r = st.reader;
  if (r === null) return;
  r.closed.reject(e);
  for (const q of r.reads.splice(0)) q.error(e);
}
function streamCancel(st, reason) {
  st.disturbed = true;
  if (st.state === 'closed') return Promise.resolve(undefined);
  if (st.state === 'errored') return Promise.reject(st.error);
  readableClose(st);
  if (hasByob(st)) for (const q of st.reader.reads.splice(0)) q.close(undefined);
  return chain(st.c.bytes ? byteCancel(st.c, reason) : plainCancel(st.c, reason), none);
}
/** Whatever the kind of the controller. */
const streamError = (st, e) => (st.c.bytes ? byteError(st.c, e) : plainError(st.c, e));
const endReadable = (st) => { if (st.c.bytes) { if (!st.c.closing && st.state === 'readable') byteClose(st.c); } else plainClose(st.c); };
const streamAdd = (st, chunk) => (st.c.bytes ? byteEnqueue(st.c, chunk) : plainEnqueue(st.c, chunk));

// -- readers

function openReader(o, st, byob) {
  if (st.reader !== null) throw new TypeError('The stream is locked');
  const r = { reading: true, byob, self: o, stream: st, closed: deferred(), reads: [] };
  st.reader = r;
  if (st.state === 'closed') r.closed.resolve(undefined); else if (st.state === 'errored') r.closed.reject(st.error);
  return r;
}
const newReader = (st) => openReader(null, st, false);
function releaseReader(r) {
  const st = r.stream, e = new TypeError('The reader was released');
  r.closed = refuse(r.closed, e);
  if (st.c.bytes && st.c.pulls.length > 0) { const first = st.c.pulls[0]; first.kind = 'none'; st.c.pulls = [first]; }
  st.reader = null; r.stream = null;
  for (const q of r.reads.splice(0)) q.error(e);
}
/** Reads one chunk for `q` = { chunk(v), close(), error(e) }. */
function readFor(r, q) {
  const st = r.stream;
  st.disturbed = true;
  if (st.state === 'closed') q.close(); else if (st.state === 'errored') q.error(st.error); else if (st.c.bytes) bytePull(st.c, q); else plainPull(st.c, q);
}
const readerArg = (v, byob) => { const s = S(v); if (s.reading !== true || s.byob !== byob) throw new TypeError('Illegal invocation'); return s; };
const openedReader = (v, byob) => { const r = readerArg(v, byob); if (r.stream === null) throw new TypeError('The reader was released'); return r; };
class ReadableStreamDefaultReader {
  constructor(stream) {
    if (arguments.length < 1) few(1, arguments.length);
    const st = streamArg(stream);
    brand(this, openReader(this, st, false));
  }
  get closed() { try { return readerArg(this, false).closed.promise; } catch (x) { return Promise.reject(x); } }
  cancel(reason = undefined) { try { return streamCancel(openedReader(this, false).stream, reason); } catch (x) { return Promise.reject(x); } }
  read() {
    try {
      const r = openedReader(this, false), d = Promise.withResolvers();
      readFor(r, { chunk: (value) => { settling('ReadableStreamDefaultReader.read', true); d.resolve({ value, done: false }); }, close: () => d.resolve({ value: undefined, done: true }), error: d.reject });
      return d.promise;
    } catch (x) { return Promise.reject(x); }
  }
  releaseLock() { const r = readerArg(this, false); if (r.stream !== null) releaseReader(r); }
}
idl(ReadableStreamDefaultReader);
class ReadableStreamBYOBReader {
  constructor(stream) {
    if (arguments.length < 1) few(1, arguments.length);
    const st = streamArg(stream);
    if (st.reader !== null) throw new TypeError('The stream is locked');
    if (!st.c.bytes) throw new TypeError('Not a stream of bytes');
    brand(this, openReader(this, st, true));
  }
  get closed() { try { return readerArg(this, true).closed.promise; } catch (x) { return Promise.reject(x); } }
  cancel(reason = undefined) { try { return streamCancel(openedReader(this, true).stream, reason); } catch (x) { return Promise.reject(x); } }
  read(view, options = undefined) {
    try {
      const r = readerArg(this, true);
      if (arguments.length < 1) few(1, arguments.length);
      viewArg(view);
      const o = optionsArg(options), m = o.min, min = m === undefined ? 1 : countArg(m);
      if (view.byteLength === 0) throw new TypeError('The view is empty');
      if (view.buffer.byteLength === 0 || view.buffer.detached) throw new TypeError('The memory of the view is gone');
      if (min === 0) throw new TypeError('min must be at least 1');
      if (min > (view.length ?? view.byteLength)) throw new RangeError('min is more than the view holds');
      if (r.stream === null) throw new TypeError('The reader was released');
      const d = Promise.withResolvers();
      readInto(r, view, min, { chunk: (value) => { settling('ReadableStreamBYOBReader.read', true); d.resolve({ value, done: false }); }, close: (value) => d.resolve({ value, done: true }), error: d.reject });
      return d.promise;
    } catch (x) { return Promise.reject(x); }
  }
  releaseLock() { const r = readerArg(this, true); if (r.stream !== null) releaseReader(r); }
}
idl(ReadableStreamBYOBReader);
function readInto(r, view, min, q) {
  const st = r.stream;
  st.disturbed = true;
  if (st.state === 'errored') q.error(st.error); else bytePullInto(st.c, view, min, q);
}
/** [EnforceRange] unsigned long long */
function countArg(v) { const n = Math.trunc(+v); if (!Number.isFinite(n) || n < 0 || n > Number.MAX_SAFE_INTEGER) throw new TypeError('Not a whole number in range'); return n + 0; }
function viewArg(v) {
  if (!ArrayBuffer.isView(v)) throw new TypeError('not a view');
  if (Object.prototype.toString.call(v.buffer) !== '[object ArrayBuffer]') throw new TypeError('The view is of shared memory');
  if (v.buffer.resizable) throw new TypeError('The memory of the view can change its size');
}

// -- the ordinary controller (4.6)

const canAdd = (c) => !c.closing && c.stream.state === 'readable';
const roomIn = (c) => (c.stream.state === 'errored' ? null : c.stream.state === 'closed' ? 0 : c.mark - c.total);
const forgetSource = (c) => { c.pull = c.cancel = c.size = undefined; };
function wantsMore(c) {
  if (!canAdd(c) || !c.started) return false;
  const r = c.stream.reader;
  return (r !== null && r.reads.length > 0) || roomIn(c) > 0;
}
function pullIfNeeded(c) {
  if (c.pull === undefined || !wantsMore(c)) return;
  if (c.pulling) { c.again = true; return; }
  c.pulling = true;
  react(asked(c.pull, c.self), () => { c.pulling = false; if (c.again) { c.again = false; pullIfNeeded(c); } }, (e) => { if (c.bytes) byteError(c, e); else plainError(c, e); });
}
function plainCancel(c, reason) { queueEmpty(c); const p = asked(c.cancel, reason); forgetSource(c); return p; }
function plainPull(c, q) {
  if (c.queue.length === 0) { c.stream.reader.reads.push(q); pullIfNeeded(c); return; }
  const v = queueTake(c);
  if (c.closing && c.queue.length === 0) { forgetSource(c); readableClose(c.stream); } else pullIfNeeded(c);
  q.chunk(v);
}
function plainClose(c) { if (!canAdd(c)) return; c.closing = true; if (c.queue.length === 0) { forgetSource(c); readableClose(c.stream); } }
function plainEnqueue(c, chunk) {
  if (!canAdd(c)) return;
  const r = c.stream.reader;
  if (r !== null && r.reads.length > 0) r.reads.shift().chunk(chunk);
  else {
    try { queueAdd(c, chunk, c.size === undefined ? 1 : +c.size(chunk)); } catch (e) { plainError(c, e); throw e; }
  }
  pullIfNeeded(c);
}
function plainError(c, e) { if (c.stream.state !== 'readable') return; queueEmpty(c); forgetSource(c); readableError(c.stream, e); }
class ReadableStreamDefaultController {
  constructor() { illegal(); }
  get desiredSize() { return roomIn(controllerArg(this, false)); }
  close() { const c = controllerArg(this, false); if (!canAdd(c)) throw new TypeError('The stream is closed'); plainClose(c); }
  enqueue(chunk = undefined) { const c = controllerArg(this, false); if (!canAdd(c)) throw new TypeError('The stream is closed'); plainEnqueue(c, chunk); }
  error(e = undefined) { plainError(controllerArg(this, false), e); }
}
idl(ReadableStreamDefaultController);
const controllerArg = (v, bytes) => { const c = S(v); if (c.gives !== true || c.bytes !== bytes) throw new TypeError('Illegal invocation'); return c; };

// -- the controller of a stream of bytes (4.7). c.pulls = the "pull-into descriptors": { buffer, room, off, len, filled, min, unit, C, kind }

const giveBuffer = ArrayBuffer.prototype.transfer;
/** Takes the memory from whoever holds it. */
const takeBuffer = (b) => rApply(giveBuffer, b, []);
const filledView = (d) => new d.C(takeBuffer(d.buffer), d.off, d.filled / d.unit);
function byteCancel(c, reason) { dropPulls(c); queueEmpty(c); const p = asked(c.cancel, reason); forgetSource(c); return p; }
function dropPulls(c) { forgetAsk(c); c.pulls = []; }
/** The byobRequest of before means nothing any more. */
function forgetAsk(c) { if (c.ask === null) return; const a = S(c.ask); a.c = null; a.view = null; c.ask = null; }
function byteError(c, e) { if (c.stream.state !== 'readable') return; dropPulls(c); queueEmpty(c); forgetSource(c); readableError(c.stream, e); }
function byteClose(c) {
  if (c.closing || c.stream.state !== 'readable') return;
  if (c.total > 0) { c.closing = true; return; }
  if (c.pulls.length > 0 && c.pulls[0].filled % c.pulls[0].unit !== 0) { const e = new TypeError('The stream ended inside an element'); byteError(c, e); throw e; }
  forgetSource(c); readableClose(c.stream);
}
function afterTaking(c) { if (c.total === 0 && c.closing) { forgetSource(c); readableClose(c.stream); } else pullIfNeeded(c); }
const keepBytes = (c, buffer, off, len) => { c.queue.push({ buffer, off, len }); c.total += len; };
function firstBytes(c, q) { const e = c.queue.shift(); c.total -= e.len; afterTaking(c); q.chunk(new Uint8Array(e.buffer, e.off, e.len)); }
function bytePull(c, q) {
  if (c.total > 0) { firstBytes(c, q); return; }
  if (c.auto !== undefined) {
    let buffer;
    try { buffer = new ArrayBuffer(c.auto); } catch (e) { q.error(e); return; }
    c.pulls.push({ buffer, room: c.auto, off: 0, len: c.auto, filled: 0, min: 1, unit: 1, C: Uint8Array, kind: 'default' });
  }
  c.stream.reader.reads.push(q);
  pullIfNeeded(c);
}
/** Copies from the queue into the reader's memory; true = it has enough. */
function fillFromQueue(c, d) {
  const most = Math.min(c.total, d.len - d.filled), end = d.filled + most, whole = end - (end % d.unit), ready = whole >= d.min;
  let left = ready ? whole - d.filled : most;
  while (left > 0) {
    const e = c.queue[0], n = Math.min(left, e.len);
    new Uint8Array(d.buffer, d.off + d.filled, n).set(new Uint8Array(e.buffer, e.off, n));
    if (e.len === n) c.queue.shift(); else { e.off += n; e.len -= n; }
    c.total -= n; d.filled += n; left -= n;
  }
  return ready;
}
function fillPulls(c) {
  const done = [];
  while (c.pulls.length > 0 && c.total > 0) if (fillFromQueue(c, c.pulls[0])) done.push(dropFirstPull(c));
  return done;
}
const dropFirstPull = (c) => c.pulls.shift();
function commitPull(st, d) {
  const closed = st.state === 'closed', v = filledView(d), q = st.reader.reads.shift();
  if (closed) q.close(d.kind === 'default' ? undefined : v); else q.chunk(v);
}
function queueCopy(c, buffer, off, len) {
  let b;
  try { b = buffer.slice(off, off + len); } catch (e) { byteError(c, e); throw e; }
  keepBytes(c, b, 0, len);
}
/** What was read for a reader that has left goes back to the queue. */
function queueOrphan(c, d) { if (d.filled > 0) queueCopy(c, d.buffer, d.off, d.filled); dropFirstPull(c); }
function byteEnqueue(c, chunk) {
  const st = c.stream;
  if (c.closing || st.state !== 'readable') return;
  const { buffer, byteOffset, byteLength } = chunk;
  if (buffer.detached) throw new TypeError('The memory of the chunk is gone');
  const b = takeBuffer(buffer);
  if (c.pulls.length > 0) {
    const d = c.pulls[0];
    if (d.buffer.detached) throw new TypeError('The memory of the reader is gone');
    forgetAsk(c);
    d.buffer = takeBuffer(d.buffer);
    if (d.kind === 'none') queueOrphan(c, d);
  }
  if (hasDefault(st)) {
    const r = st.reader;
    while (r.reads.length > 0 && c.total > 0) firstBytes(c, r.reads.shift());
    if (r.reads.length === 0) keepBytes(c, b, byteOffset, byteLength);
    else { if (c.pulls.length > 0) dropFirstPull(c); r.reads.shift().chunk(new Uint8Array(b, byteOffset, byteLength)); }
  } else {
    keepBytes(c, b, byteOffset, byteLength);
    if (hasByob(st)) for (const d of fillPulls(c)) commitPull(st, d);
  }
  pullIfNeeded(c);
}
function bytePullInto(c, view, min, q) {
  const st = c.stream, unit = view.BYTES_PER_ELEMENT ?? 1, C = view[Symbol.toStringTag] === undefined ? win.DataView : viewMakers[view[Symbol.toStringTag]];
  const { byteOffset: off, byteLength: len } = view;
  let buffer;
  try { buffer = takeBuffer(view.buffer); } catch (e) { q.error(e); return; }
  const d = { buffer, room: buffer.byteLength, off, len, filled: 0, min: min * unit, unit, C, kind: 'byob' };
  if (c.pulls.length > 0) { c.pulls.push(d); st.reader.reads.push(q); return; }
  if (st.state === 'closed') { q.close(new C(d.buffer, off, 0)); return; }
  if (c.total > 0) {
    if (fillFromQueue(c, d)) { const v = filledView(d); afterTaking(c); q.chunk(v); return; }
    if (c.closing) { const e = new TypeError('The stream ended inside an element'); byteError(c, e); q.error(e); return; }
  }
  c.pulls.push(d);
  st.reader.reads.push(q);
  pullIfNeeded(c);
}
const viewMakers = { __proto__: null, Uint8Array };
for (const k of ['DataView', 'Int8Array', 'Uint8ClampedArray', 'Int16Array', 'Uint16Array', 'Int32Array', 'Uint32Array', 'BigInt64Array', 'BigUint64Array', 'Float16Array', 'Float32Array', 'Float64Array']) viewMakers[k] = win[k];
/** The source has written `n` bytes in the memory it was shown. */
function respond(c, n) {
  const st = c.stream, d = c.pulls[0];
  forgetAsk(c);
  if (st.state === 'closed') {
    if (d.kind === 'none') dropFirstPull(c);
    if (hasByob(st)) { const list = []; while (list.length < st.reader.reads.length) list.push(dropFirstPull(c)); for (const x of list) commitPull(st, x); }
  } else {
    d.filled += n;
    if (d.kind === 'none') { queueOrphan(c, d); for (const x of fillPulls(c)) commitPull(st, x); } else if (d.filled >= d.min) {
      dropFirstPull(c);
      const over = d.filled % d.unit;
      if (over > 0) queueCopy(c, d.buffer, d.off + d.filled - over, over);
      d.filled -= over;
      const more = fillPulls(c);
      commitPull(st, d);
      for (const x of more) commitPull(st, x);
    }
  }
  pullIfNeeded(c);
}
class ReadableByteStreamController {
  constructor() { illegal(); }
  get byobRequest() {
    const c = controllerArg(this, true);
    if (c.ask === null && c.pulls.length > 0) { const d = c.pulls[0]; c.ask = brand(oCreate(ReadableStreamBYOBRequest.prototype), { ask: true, c, view: new Uint8Array(d.buffer, d.off + d.filled, d.len - d.filled) }); }
    return c.ask;
  }
  get desiredSize() { return roomIn(controllerArg(this, true)); }
  close() { const c = controllerArg(this, true); if (!canAdd(c)) throw new TypeError('The stream is closed'); byteClose(c); }
  enqueue(chunk) {
    const c = controllerArg(this, true);
    if (arguments.length < 1) few(1, arguments.length);
    viewArg(chunk);
    if (chunk.byteLength === 0 || chunk.buffer.byteLength === 0) throw new TypeError('The chunk is empty');
    if (!canAdd(c)) throw new TypeError('The stream is closed');
    byteEnqueue(c, chunk);
  }
  error(e = undefined) { byteError(controllerArg(this, true), e); }
}
idl(ReadableByteStreamController);
class ReadableStreamBYOBRequest {
  constructor() { illegal(); }
  get view() { return askArg(this).view; }
  respond(bytesWritten) {
    const a = askArg(this);
    if (arguments.length < 1) few(1, arguments.length);
    const n = countArg(bytesWritten);
    if (a.c === null) throw new TypeError('The request was answered');
    if (a.view.buffer.detached) throw new TypeError('The memory of the request is gone');
    const { c } = a, d = c.pulls[0];
    if (c.stream.state === 'closed') { if (n !== 0) throw new TypeError('The stream is closed'); } else {
      if (n === 0) throw new TypeError('Nothing was written');
      if (d.filled + n > d.len) throw new RangeError('More than there is room for');
    }
    d.buffer = takeBuffer(d.buffer);
    respond(c, n);
  }
  respondWithNewView(view) {
    const a = askArg(this);
    if (arguments.length < 1) few(1, arguments.length);
    viewArg(view);
    if (a.c === null) throw new TypeError('The request was answered');
    if (view.buffer.detached) throw new TypeError('The memory of the view is gone');
    const { c } = a, d = c.pulls[0], n = view.byteLength;
    if (c.stream.state === 'closed') { if (n !== 0) throw new TypeError('The stream is closed'); } else if (n === 0) throw new TypeError('Nothing was written');
    if (d.off + d.filled !== view.byteOffset) throw new RangeError('The view starts somewhere else');
    if (d.room !== view.buffer.byteLength) throw new RangeError('The memory has another size');
    if (d.filled + n > d.len) throw new RangeError('More than there is room for');
    d.buffer = takeBuffer(view.buffer);
    respond(c, n);
  }
}
const askArg = (v) => { const a = S(v); if (a.ask !== true) throw new TypeError('Illegal invocation'); return a; };
idl(ReadableStreamBYOBRequest);

// -- the stream itself

/** Makes a stream of `o`. `start` = a function; `started` = it begins at once. */
function newStream(o, { start, pull, cancel, mark, size, bytes = false, auto, started = false }) {
  const st = { rs: true, self: o, state: 'readable', error: undefined, reader: null, disturbed: false, c: null };
  const c = { gives: true, bytes, self: null, stream: st, queue: [], sizes: [], total: 0, started, closing: false, pulling: false, again: false, pull, cancel, mark, size, auto, pulls: [], ask: null };
  brand(o, st);
  st.c = c;
  c.self = brand(oCreate((bytes ? ReadableByteStreamController : ReadableStreamDefaultController).prototype), c);
  if (!started) react(promiseOf(start?.(c.self)), () => { c.started = true; pullIfNeeded(c); }, (e) => streamError(st, e));
  return st;
}
const bareStream = (o) => { const x = oCreate(ReadableStream.prototype); newStream(x, { __proto__: null, ...o }); return x; };
class ReadableStream {
  constructor(source = undefined, strategy = undefined) {
    const d = source === undefined ? NO_OPTIONS : source;
    if ((typeof d !== 'object' && typeof d !== 'function') || d === null) throw new TypeError('The source is not an object');
    const q = optionsArg(strategy), given = { highWaterMark: q.highWaterMark === undefined ? undefined : +q.highWaterMark }, size = sizeOf(q);
    const a = d.autoAllocateChunkSize, auto = a === undefined ? undefined : countArg(a);
    const cancel = promiseMethod(d, 'cancel'), pull = promiseMethod(d, 'pull'), start = methodOf(d, 'start'), { type } = d, bytes = type !== undefined;
    if (bytes && str(type) !== 'bytes') throw new TypeError('Bad type');
    if (bytes && size) throw new RangeError('A byte stream has no size()');
    const mark = markOf(given, bytes ? 0 : 1);
    if (bytes && auto === 0) throw new TypeError('autoAllocateChunkSize cannot be 0');
    newStream(this, { __proto__: null, start, pull, cancel, mark, size, bytes, auto: bytes ? auto : undefined });
  }
  static from(list) { if (arguments.length < 1) few(1, arguments.length); return streamFrom(list); }
  get locked() { return streamArg(this).reader !== null; }
  cancel(reason = undefined) { try { const st = streamArg(this); if (st.reader !== null) throw new TypeError('The stream is locked'); return streamCancel(st, reason); } catch (x) { return Promise.reject(x); } }
  getReader(options = undefined) {
    const st = streamArg(this), { mode } = optionsArg(options);
    if (mode !== undefined) { if (str(mode) !== 'byob') throw new TypeError('Bad mode'); return new ReadableStreamBYOBReader(this); }
    const r = oCreate(ReadableStreamDefaultReader.prototype);
    return brand(r, openReader(r, st, false));
  }
  pipeThrough(pair, options = undefined) {
    const st = streamArg(this);
    if (arguments.length < 1) few(1, arguments.length);
    const p = optionsArg(pair), { readable } = p;
    streamArg(readable);
    const { writable } = p, w = writableArg(writable), o = pipeOptions(options);
    if (st.reader !== null || w.writer !== null) throw new TypeError('The stream is locked');
    unwatched(pipe(st, w, o));
    return readable;
  }
  pipeTo(to, options = undefined) {
    try {
      const st = streamArg(this);
      if (arguments.length < 1) few(1, arguments.length);
      const w = writableArg(to), o = pipeOptions(options);
      if (st.reader !== null || w.writer !== null) throw new TypeError('The stream is locked');
      return pipe(st, w, o);
    } catch (x) { return Promise.reject(x); }
  }
  tee() { return teeStream(streamArg(this), false); }
  values(options = undefined) {
    const st = streamArg(this), keep = !!optionsArg(options).preventCancel;
    return brand(oCreate(StreamIterator), { steps: true, reader: openReader(null, st, false), keep, now: null, finished: false });
  }
}
const StreamIterator = oCreate(Object.getPrototypeOf(Object.getPrototypeOf((async function* () {}).prototype)), {
  next: { value: { next() { return iterating(this, (s) => stepStream(s)); } }.next, writable: true, enumerable: true, configurable: true },
  return: {
    value: { return(value) {
      return iterating(this, (s) => {
        if (s.finished) return Promise.resolve(undefined);
        s.finished = true;
        const r = s.reader, p = s.keep ? Promise.resolve(undefined) : streamCancel(r.stream, value);
        releaseReader(r);
        return p;
      }, () => ({ value, done: true }));
    } }.return, writable: true, enumerable: true, configurable: true,
  },
  [Symbol.toStringTag]: { value: 'ReadableStream AsyncIterator', configurable: true },
});
/** One call at a time of an asynchronous iterator (Web IDL 3.7.10.2). */
function iterating(o, f, last) {
  let s;
  try { s = S(o); if (s.steps !== true) throw new TypeError('Illegal invocation'); } catch (x) { return Promise.reject(x); }
  const go = () => f(s);
  s.now = s.now === null ? go() : chain(s.now, go, go);
  return last ? chain(s.now, last) : s.now;
}
function stepStream(s) {
  if (s.finished) return Promise.resolve({ value: undefined, done: true });
  const d = Promise.withResolvers(), r = s.reader;
  readFor(r, { chunk: (v) => d.resolve([v]), close: () => { releaseReader(r); d.resolve(null); }, error: (e) => { releaseReader(r); d.reject(e); } });
  return chain(d.promise, (l) => { s.now = null; if (l === null) { s.finished = true; return { value: undefined, done: true }; } return { value: l[0], done: false }; }, (e) => { s.now = null; s.finished = true; throw e; });
}
oDefine(ReadableStream.prototype, Symbol.asyncIterator, { value: ReadableStream.prototype.values, writable: true, configurable: true });
idl(ReadableStream);

/** ReadableStreamFromIterable */
function streamFrom(list) {
  if ((typeof list !== 'object' && typeof list !== 'function') || list === null) throw new TypeError('not iterable');
  const methodAt = (o, k) => { const f = o[k]; if (f === undefined || f === null) return undefined; if (typeof f !== 'function') throw new TypeError('not a function'); return f; };
  const object = (r) => { if ((typeof r !== 'object' && typeof r !== 'function') || r === null) throw new TypeError('not an object'); return r; };
  let f = methodAt(list, Symbol.asyncIterator);
  const plain = f === undefined;
  if (plain) f = methodAt(list, Symbol.iterator);
  if (f === undefined) throw new TypeError('not iterable');
  const it = object(rApply(f, list, [])), { next } = it;
  // (An iterator that is not asynchronous: its values are awaited.)
  const awaited = (r, closes) => {
    object(r);
    const done = !!r.done;
    let p;
    try { p = Promise.resolve(r.value); } catch (e) { if (!done && closes) try { methodAt(it, 'return')?.call(it); } catch { /* the first error counts */ } throw e; }
    return chain(p, (value) => ({ value, done }), !done && closes ? (e) => { try { const g = methodAt(it, 'return'); if (g) rApply(g, it, []); } catch { /* the first error counts */ } throw e; } : undefined);
  };
  return bareStream({
    mark: 0,
    pull(c) {
      const r = rApply(next, it, []);
      return chain(promiseOf(plain ? awaited(r, true) : r), (x) => { object(x); if (x.done) plainClose(S(c)); else plainEnqueue(S(c), x.value); });
    },
    cancel(reason) {
      const g = methodAt(it, 'return');
      if (g === undefined) return undefined;
      const r = rApply(g, it, [reason]);
      return chain(promiseOf(plain ? awaited(r, false) : r), (x) => { object(x); });
    },
  });
}

/** Two streams from one (4.9.1). `copies`: the second one gets copies of the pieces, so that nobody changes what the other reads. */
function teeStream(st, copies) { return st.c.bytes ? teeBytes(st) : teePlain(st, copies); }
function teePlain(st, copies) {
  const reader = newReader(st), gone = [false, false], why = [undefined, undefined], end = Promise.withResolvers(), outs = [];
  let reading = false, again = false;
  const both = (f) => { for (const i of [0, 1]) if (!gone[i]) f(S(outs[i]).c, i); };
  const pull = () => {
    if (reading) { again = true; return undefined; }
    reading = true;
    readFor(reader, {
      chunk: (v) => react(Promise.resolve(undefined), () => {
        again = false;
        let second = v;
        if (copies && !gone[1]) { try { second = structuredClone(v); } catch (e) { for (const o of outs) plainError(S(o).c, e); end.resolve(streamCancel(st, e)); return; } }
        both((c, i) => plainEnqueue(c, i === 1 ? second : v));
        reading = false;
        if (again) pull();
      }),
      close: () => { reading = false; both((c) => plainClose(c)); if (!gone[0] || !gone[1]) end.resolve(undefined); },
      error: () => { reading = false; },
    });
    return undefined;
  };
  const cancel = (i) => (reason) => { gone[i] = true; why[i] = reason; if (gone[1 - i]) end.resolve(streamCancel(st, [why[0], why[1]])); return end.promise; };
  outs.push(bareStream({ pull, cancel: cancel(0), mark: 1 }), bareStream({ pull, cancel: cancel(1), mark: 1 }));
  react(reader.closed.promise, none, (e) => { for (const o of outs) plainError(S(o).c, e); if (!gone[0] || !gone[1]) end.resolve(undefined); });
  return outs;
}
function teeBytes(st) {
  let reader = newReader(st), reading = false;
  const gone = [false, false], why = [undefined, undefined], again = [false, false], end = Promise.withResolvers(), outs = [];
  const at = (i) => S(outs[i]).c;
  const watch = (r) => react(r.closed.promise, none, (e) => { if (r !== reader) return; byteError(at(0), e); byteError(at(1), e); if (!gone[0] || !gone[1]) end.resolve(undefined); });
  const more = () => { reading = false; if (again[0]) pull(0); else if (again[1]) pull(1); };
  const copyOf = (v) => { try { return new Uint8Array(v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength)); } catch (e) { byteError(at(0), e); byteError(at(1), e); end.resolve(streamCancel(st, e)); return null; } };
  const ordinary = () => {
    if (reader.byob) { releaseReader(reader); reader = newReader(st); watch(reader); }
    readFor(reader, {
      chunk: (v) => react(Promise.resolve(undefined), () => {
        again[0] = again[1] = false;
        let second = v;
        if (!gone[0] && !gone[1]) { second = copyOf(v); if (second === null) return; }
        if (!gone[0]) byteEnqueue(at(0), v);
        if (!gone[1]) byteEnqueue(at(1), second);
        more();
      }),
      close: () => {
        reading = false;
        for (const i of [0, 1]) if (!gone[i]) byteClose(at(i));
        for (const i of [0, 1]) if (at(i).pulls.length > 0) { const c = at(i); c.pulls[0].buffer = takeBuffer(c.pulls[0].buffer); respond(c, 0); }
        if (!gone[0] || !gone[1]) end.resolve(undefined);
      },
      error: () => { reading = false; },
    });
  };
  const into = (view, i) => {
    if (!reader.byob) { releaseReader(reader); reader = openReader(null, st, true); watch(reader); }
    const mine = at(i), other = at(1 - i);
    const answer = (c, v) => { const n = v.byteLength; c.pulls[0].buffer = takeBuffer(v.buffer); respond(c, n); };
    readInto(reader, view, 1, {
      chunk: (v) => react(Promise.resolve(undefined), () => {
        again[0] = again[1] = false;
        const goneMine = gone[i], goneOther = gone[1 - i];
        if (!goneOther) {
          const copy = copyOf(v);
          if (copy === null) return;
          if (!goneMine) answer(mine, v);
          byteEnqueue(other, copy);
        } else if (!goneMine) answer(mine, v);
        more();
      }),
      close: (v) => {
        reading = false;
        const goneMine = gone[i], goneOther = gone[1 - i];
        if (!goneMine) byteClose(mine);
        if (!goneOther) byteClose(other);
        if (v !== undefined) {
          if (!goneMine) answer(mine, v);
          if (!goneOther && other.pulls.length > 0) { other.pulls[0].buffer = takeBuffer(other.pulls[0].buffer); respond(other, 0); }
        }
        if (!goneMine || !goneOther) end.resolve(undefined);
      },
      error: () => { reading = false; },
    });
  };
  const pull = (i) => {
    if (reading) { again[i] = true; return undefined; }
    reading = true;
    const a = at(i).self.byobRequest;
    if (a === null) ordinary(); else into(S(a).view, i);
    return undefined;
  };
  const cancel = (i) => (reason) => { gone[i] = true; why[i] = reason; if (gone[1 - i]) end.resolve(streamCancel(st, [why[0], why[1]])); return end.promise; };
  for (const i of [0, 1]) outs.push(bareStream({ pull: () => pull(i), cancel: cancel(i), mark: 0, bytes: true }));
  watch(reader);
  return outs;
}

/** A stream with one chunk: the bytes given by `get`. */
const byteStream = (get) => bareStream({ pull(c) { const b = get(), s = S(c); if (b.length) byteEnqueue(s, b.slice()); byteClose(s); }, mark: 0, bytes: true, started: true });
const readAll = (stream) => new Promise((ok, no) => readWhole(stream, ok, no));
function readWhole(stream, then, failed) {
  const list = [];
  let r;
  try { r = newReader(streamArg(stream)); } catch (e) { failed(e); return; }
  const next = () => readFor(r, {
    chunk(v) {
      if (Object.prototype.toString.call(v) !== '[object Uint8Array]') { failed(new TypeError('The stream gives something else than bytes')); return; }
      list.push(v);
      react(Promise.resolve(undefined), next);
    },
    close: () => then(concat(list)), error: failed,
  });
  next();
}

// ---- WritableStream (5). State: { ws, self, state, error, writer, c, writing, closing, closeAsked, aborting, writes, full }

const CLOSING = { __proto__: null };
function newWritable(o, { start, write, close, abort, mark, size }) {
  const st = { ws: true, self: o, state: 'writable', error: undefined, writer: null, c: null, writing: null, closing: null, closeAsked: null, aborting: null, writes: [], full: false };
  const c = { takes: true, self: null, stream: st, queue: [], sizes: [], total: 0, started: false, mark, size, write, close, abort, signal: null, stop: null };
  brand(o, st);
  st.c = c;
  c.self = brand(oCreate(WritableStreamDefaultController.prototype), c);
  st.full = mark <= 0;
  react(promiseOf(start?.(c.self)), () => { c.started = true; advance(st); }, (e) => { c.started = true; writeFailed(st, e); });
  return st;
}
const closeQueued = (st) => st.closeAsked !== null || st.closing !== null;
const forgetSink = (c) => { c.write = c.close = c.abort = c.size = undefined; };
function writableError(st, e) { if (st.state !== 'writable') return; forgetSink(st.c); startErroring(st, e); }
function startErroring(st, e) {
  st.state = 'erroring'; st.error = e;
  if (st.writer !== null) st.writer.ready = refuse(st.writer.ready, e);
  if (st.writing === null && st.closing === null && st.c.started) finishErroring(st);
}
function finishErroring(st) {
  const { c } = st, a = st.aborting;
  st.state = 'errored';
  queueEmpty(c);
  for (const w of st.writes.splice(0)) w.reject(st.error);
  st.aborting = null;
  const end = () => {
    if (st.closeAsked !== null) { st.closeAsked.reject(st.error); st.closeAsked = null; }
    st.writer?.closed.reject(st.error);
  };
  if (a === null) { end(); return; }
  if (a.late) { a.reject(st.error); end(); return; }
  const p = asked(c.abort, a.reason);
  forgetSink(c);
  react(p, () => { a.resolve(undefined); end(); }, (e) => { a.reject(e); end(); });
}
function writeFailed(st, e) { if (st.state === 'writable') startErroring(st, e); else finishErroring(st); }
function setFull(st, full) {
  if (st.writer !== null && full !== st.full) { if (full) st.writer.ready = deferred(); else st.writer.ready.resolve(undefined); }
  st.full = full;
}
const isFull = (c) => c.mark - c.total <= 0;
function advance(st) {
  const { c } = st;
  if (!c.started || st.writing !== null) return;
  if (st.state === 'erroring') { finishErroring(st); return; }
  if (c.queue.length === 0) return;
  const chunk = c.queue[0];
  if (chunk === CLOSING) {
    st.closing = st.closeAsked; st.closeAsked = null;
    queueTake(c);
    const p = asked(c.close);
    forgetSink(c);
    react(p, () => {
      st.closing.resolve(undefined); st.closing = null;
      if (st.state === 'erroring') { st.error = undefined; if (st.aborting !== null) { st.aborting.resolve(undefined); st.aborting = null; } }
      st.state = 'closed';
      st.writer?.closed.resolve(undefined);
    }, (e) => {
      st.closing.reject(e); st.closing = null;
      if (st.aborting !== null) { st.aborting.reject(e); st.aborting = null; }
      writeFailed(st, e);
    });
    return;
  }
  st.writing = st.writes.shift();
  react(asked(c.write, chunk, c.self), () => {
    st.writing.resolve(undefined); st.writing = null;
    queueTake(c);
    if (!closeQueued(st) && st.state === 'writable') setFull(st, isFull(c));
    advance(st);
  }, (e) => { if (st.state === 'writable') forgetSink(c); st.writing.reject(e); st.writing = null; writeFailed(st, e); });
}
function closeWritable(st) {
  if (st.state === 'closed' || st.state === 'errored') return Promise.reject(new TypeError('The stream is closed'));
  const d = (st.closeAsked = Promise.withResolvers());
  if (st.writer !== null && st.full && st.state === 'writable') st.writer.ready.resolve(undefined);
  queueAdd(st.c, CLOSING, 0);
  advance(st);
  return d.promise;
}
function abortWritable(st, reason) {
  if (st.state === 'closed' || st.state === 'errored') return Promise.resolve(undefined);
  stopSink(st.c, reason);
  if (st.state === 'closed' || st.state === 'errored') return Promise.resolve(undefined);
  if (st.aborting !== null) return st.aborting.promise;
  const d = Promise.withResolvers();
  d.late = st.state === 'erroring'; d.reason = d.late ? undefined : reason;
  st.aborting = d;
  if (!d.late) startErroring(st, reason);
  return d.promise;
}
/** The signal of the controller (made when a sink first asks for it). */
function stopSink(c, reason) { c.stop ??= { reason }; if (c.signal !== null) c.signal.abort(reason); }
function writeTo(w, chunk) {
  const st = w.stream, { c } = st;
  let n = 1;
  if (c.size !== undefined) { try { n = +c.size(chunk); } catch (x) { writableError(st, x); } }
  if (st !== w.stream) return Promise.reject(new TypeError('The writer was released'));
  if (st.state === 'errored') return Promise.reject(st.error);
  if (closeQueued(st) || st.state === 'closed') return Promise.reject(new TypeError('The stream is closed'));
  if (st.state === 'erroring') return Promise.reject(st.error);
  const d = Promise.withResolvers();
  st.writes.push(d);
  try { queueAdd(c, chunk, n); } catch (x) { writableError(st, x); return d.promise; }
  if (!closeQueued(st) && st.state === 'writable') setFull(st, isFull(c));
  advance(st);
  return d.promise;
}
const writableRoom = (st) => (st.state === 'errored' || st.state === 'erroring' ? null : st.state === 'closed' ? 0 : st.c.mark - st.c.total);
const sinkArg = (v) => { const c = S(v); if (c.takes !== true) throw new TypeError('Illegal invocation'); return c; };
class WritableStreamDefaultController {
  constructor() { illegal(); }
  get signal() { const c = sinkArg(this); if (c.signal === null) { c.signal = new AbortController(); if (c.stop !== null) c.signal.abort(c.stop.reason); } return c.signal.signal; }
  error(e = undefined) { writableError(sinkArg(this).stream, e); }
}
idl(WritableStreamDefaultController);
class WritableStream {
  constructor(sink = undefined, strategy = undefined) {
    const d = objectArg(sink), q = optionsArg(strategy), given = { highWaterMark: q.highWaterMark === undefined ? undefined : +q.highWaterMark }, size = sizeOf(q);
    const abort = promiseMethod(d, 'abort'), close = promiseMethod(d, 'close'), start = methodOf(d, 'start'), { type } = d, write = promiseMethod(d, 'write');
    if (type !== undefined) throw new RangeError('Bad type');
    newWritable(this, { __proto__: null, start, write, close, abort, mark: markOf(given, 1), size });
  }
  get locked() { return writableArg(this).writer !== null; }
  abort(reason = undefined) { try { const st = writableArg(this); if (st.writer !== null) throw new TypeError('The stream is locked'); return abortWritable(st, reason); } catch (x) { return Promise.reject(x); } }
  close() { try { const st = writableArg(this); if (st.writer !== null) throw new TypeError('The stream is locked'); if (closeQueued(st)) throw new TypeError('The stream is closing'); return closeWritable(st); } catch (x) { return Promise.reject(x); } }
  getWriter() { const st = writableArg(this), w = oCreate(WritableStreamDefaultWriter.prototype); return brand(w, openWriter(st)); }
}
idl(WritableStream);
function openWriter(st) {
  if (st.writer !== null) throw new TypeError('The stream is locked');
  const w = { isWriter: true, stream: st, ready: deferred(), closed: deferred() };
  st.writer = w;
  if (st.state === 'writable') { if (closeQueued(st) || !st.full) w.ready.resolve(undefined); } else if (st.state === 'erroring') w.ready.reject(st.error);
  else if (st.state === 'closed') { w.ready.resolve(undefined); w.closed.resolve(undefined); } else { w.ready.reject(st.error); w.closed.reject(st.error); }
  return w;
}
const anyWriter = (v) => { const w = S(v); if (w.isWriter !== true) throw new TypeError('Illegal invocation'); return w; };
const writerArg = (v) => { const w = anyWriter(v); if (w.stream === null) throw new TypeError('The writer was released'); return w; };
class WritableStreamDefaultWriter {
  constructor(stream) {
    if (arguments.length < 1) few(1, arguments.length);
    brand(this, openWriter(writableArg(stream)));
  }
  get closed() { try { return anyWriter(this).closed.promise; } catch (x) { return Promise.reject(x); } }
  get desiredSize() { return writableRoom(writerArg(this).stream); }
  get ready() { try { return anyWriter(this).ready.promise; } catch (x) { return Promise.reject(x); } }
  abort(reason = undefined) { try { return abortWritable(writerArg(this).stream, reason); } catch (x) { return Promise.reject(x); } }
  close() { try { const { stream } = writerArg(this); if (closeQueued(stream)) throw new TypeError('The stream is closing'); return closeWritable(stream); } catch (x) { return Promise.reject(x); } }
  releaseLock() { const w = anyWriter(this); if (w.stream !== null) releaseWriter(w); }
  write(chunk = undefined) { try { return writeTo(writerArg(this), chunk); } catch (x) { return Promise.reject(x); } }
}
idl(WritableStreamDefaultWriter);
function releaseWriter(w) {
  const e = new TypeError('The writer was released');
  w.ready = refuse(w.ready, e); w.closed = refuse(w.closed, e);
  w.stream.writer = null; w.stream = null;
}

// ---- pipes (ReadableStreamPipeTo)

const PLAIN_PIPE = { keepAbort: false, keepCancel: false, keepClose: false, signal: undefined };
function pipeOptions(options) {
  const d = optionsArg(options), o = { keepAbort: !!d.preventAbort, keepCancel: !!d.preventCancel, keepClose: !!d.preventClose, signal: d.signal };
  if (o.signal !== undefined && !(branded(o.signal) && S(o.signal).algorithms)) throw new TypeError('not an AbortSignal');
  return o;
}
function pipe(src, dst, o) {
  const reader = newReader(src), writer = openWriter(dst), end = Promise.withResolvers();
  src.disturbed = true;
  // `moving` = a chunk was read and will be written in a moment; `last` = the end of the last write.
  let ending = false, last = null, moving = false, moved = null, unhear = none;
  const settle = (then) => {
    if (moving) { moved = () => settle(then); return; }
    const l = last;
    const on = () => { if (l === last && !moving) then(); else settle(then); };
    react(l ?? Promise.resolve(undefined), on, on);
  };
  // "Shutdown with an action": the chunks already read are written first.
  const shut = (action, failed, error) => {
    if (ending) return;
    ending = true;
    const finish = (bad, e) => {
      releaseWriter(writer); releaseReader(reader); unhear();
      if (bad) end.reject(e); else end.resolve(undefined);
    };
    const act = () => { if (action === null) finish(failed, error); else react(action(), () => finish(failed, error), (e) => finish(true, e)); };
    if (dst.state === 'writable' && !closeQueued(dst)) settle(act); else act();
  };
  const stop = () => {
    const e = S(o.signal).reason, list = [];
    if (!o.keepAbort) list.push(() => (dst.state === 'writable' ? abortWritable(dst, e) : Promise.resolve(undefined)));
    if (!o.keepCancel) list.push(() => (src.state === 'readable' ? streamCancel(src, e) : Promise.resolve(undefined)));
    shut(() => allDone(list.map((f) => f())), true, e);
  };
  const sourceFailed = () => (o.keepAbort ? shut(null, true, src.error) : shut(() => abortWritable(dst, src.error), true, src.error));
  const targetFailed = () => (o.keepCancel ? shut(null, true, dst.error) : shut(() => streamCancel(src, dst.error), true, dst.error));
  const sourceClosed = () => (o.keepClose ? shut(null, false) : shut(() => (closeQueued(dst) || dst.state === 'closed' ? Promise.resolve(undefined) : dst.state === 'errored' ? Promise.reject(dst.error) : closeWritable(dst)), false));
  if (o.signal !== undefined) {
    if (S(o.signal).aborted) { stop(); return end.promise; }
    const s = S(o.signal), f = stop;
    addAbort(s, f);
    unhear = () => dropAbort(s, f);
  }
  if (src.state === 'errored') sourceFailed();
  else if (dst.state === 'errored' || dst.state === 'erroring') targetFailed();
  else if (src.state === 'closed') sourceClosed();
  else if (closeQueued(dst) || dst.state === 'closed') { const e = new TypeError('The stream to write to is closed'); if (o.keepCancel) shut(null, true, e); else shut(() => streamCancel(src, e), true, e); }
  if (ending) return end.promise;
  react(reader.closed.promise, () => { if (!ending) sourceClosed(); }, () => { if (!ending) sourceFailed(); });
  react(writer.closed.promise, none, () => { if (!ending) targetFailed(); });
  const step = () => {
    if (ending) return;
    const read = () => {
      if (ending) return;
      readFor(reader, {
        chunk(v) {
          moving = true;
          react(Promise.resolve(undefined), () => {
            last = unwatched(writeTo(writer, v));
            moving = false;
            if (moved !== null) { const f = moved; moved = null; f(); }
            step();
          });
        },
        close: none, error: none,
      });
    };
    if (dst.state === 'writable' && !dst.full) read(); else react(writer.ready.promise, read, none);
  };
  step();
  return end.promise;
}
/** "Get a promise to wait for all" */
function allDone(list) {
  const d = Promise.withResolvers();
  let left = list.length;
  if (left === 0) d.resolve(undefined);
  for (const p of list) react(p, () => { if (--left === 0) d.resolve(undefined); }, d.reject);
  return d.promise;
}

// ---- TransformStream (6). State: { transform, readable, writable (states), full ("backpressure"), change, finish, c }

const turnArg = (v) => { const c = S(v); if (c.turns !== true) throw new TypeError('Illegal invocation'); return c; };
class TransformStreamDefaultController {
  constructor() { illegal(); }
  get desiredSize() { return roomIn(turnArg(this).t.readable.c); }
  enqueue(chunk = undefined) {
    const { t } = turnArg(this), { c } = t.readable;
    if (!canAdd(c)) throw new TypeError('The stream is closed');
    try { plainEnqueue(c, chunk); } catch (x) { stopWriting(t, x); throw t.readable.error; }
    const full = !wantsMore(c);
    if (full !== t.full) setWaiting(t, true);
  }
  error(reason = undefined) { transformError(turnArg(this).t, reason); }
  terminate() { const { t } = turnArg(this); plainClose(t.readable.c); stopWriting(t, new TypeError('The stream was ended')); }
}
idl(TransformStreamDefaultController);
function setWaiting(t, full) { t.change?.resolve(undefined); t.change = Promise.withResolvers(); t.full = full; }
const forgetTurn = (c) => { c.transform = c.flush = c.cancel = undefined; };
function stopWriting(t, e) { forgetTurn(t.c); writableError(t.writable, e); if (t.full) setWaiting(t, false); }
function transformError(t, e) { plainError(t.readable.c, e); stopWriting(t, e); }
function newTransform(o, { start, transform, flush, cancel, inMark = 1, inSize, outMark = 0, outSize }) {
  const t = { transform: true, full: undefined, change: null, finish: null, c: null, readable: null, writable: null, readableObject: null, writableObject: null }, begin = Promise.withResolvers();
  const c = (t.c = { turns: true, t, self: null, transform: transform ?? ((chunk) => rApply(TransformStreamDefaultController.prototype.enqueue, c.self, [chunk])), flush, cancel });
  brand(o, t);
  const run = (chunk) => chain(asked(c.transform, chunk, c.self), undefined, (e) => { transformError(t, e); throw e; });
  /** The end comes once, from one of the sides. */
  const gone = (f, a, good, bad) => {
    if (t.finish !== null) return t.finish.promise;
    const d = (t.finish = deferred()), p = asked(f, a);
    forgetTurn(c);
    react(p, () => good(d), (e) => { bad(e); d.reject(e); });
    return d.promise;
  };
  t.writableObject = oCreate(WritableStream.prototype);
  t.writable = newWritable(t.writableObject, { __proto__: null,
    start: () => begin.promise, mark: inMark, size: inSize,
    write(chunk) {
      if (!t.full) return run(chunk);
      return chain(t.change.promise, () => { if (t.writable.state === 'erroring') throw t.writable.error; return run(chunk); });
    },
    close: () => gone(c.flush, c.self, (d) => { const r = t.readable; if (r.state === 'errored') d.reject(r.error); else { plainClose(r.c); d.resolve(undefined); } }, (e) => plainError(t.readable.c, e)),
    abort: (reason) => gone(c.cancel, reason, (d) => { const r = t.readable; if (r.state === 'errored') d.reject(r.error); else { plainError(r.c, reason); d.resolve(undefined); } }, (e) => plainError(t.readable.c, e)),
  });
  t.readableObject = bareStream({
    start: () => begin.promise, mark: outMark, size: outSize,
    pull: () => { setWaiting(t, false); return t.change.promise; },
    cancel: (reason) => gone(c.cancel, reason, (d) => { const w = t.writable; if (w.state === 'errored') d.reject(w.error); else { writableError(w, reason); if (t.full) setWaiting(t, false); d.resolve(undefined); } }, (e) => { writableError(t.writable, e); if (t.full) setWaiting(t, false); }),
  });
  t.readable = S(t.readableObject);
  setWaiting(t, true);
  c.self = brand(oCreate(TransformStreamDefaultController.prototype), c);
  begin.resolve(start?.(c.self));
  return t;
}
class TransformStream {
  constructor(transformer = undefined, inStrategy = undefined, outStrategy = undefined) {
    const d = objectArg(transformer), strategy = (v) => { const q = optionsArg(v); return { highWaterMark: q.highWaterMark === undefined ? undefined : +q.highWaterMark, size: sizeOf(q) }; }, a = strategy(inStrategy), b = strategy(outStrategy);
    const cancel = promiseMethod(d, 'cancel'), flush = promiseMethod(d, 'flush'), { readableType } = d, start = methodOf(d, 'start'), transform = promiseMethod(d, 'transform'), { writableType } = d;
    if (readableType !== undefined) throw new RangeError('Bad readableType');
    if (writableType !== undefined) throw new RangeError('Bad writableType');
    const outMark = markOf(b, 0), inMark = markOf(a, 1);
    newTransform(this, { __proto__: null, start, transform, flush, cancel, inMark, inSize: a.size, outMark, outSize: b.size });
  }
  get readable() { return transformArg(this).readableObject; }
  get writable() { return transformArg(this).writableObject; }
}
const transformArg = (v) => { const s = S(v); if (s.transform !== true) throw new TypeError('Illegal invocation'); return s; };
idl(TransformStream);

for (const [name, size] of [['CountQueuingStrategy', () => 1], ['ByteLengthQueuingStrategy', (chunk) => chunk.byteLength]]) {
  oDefine(size, 'name', { value: 'size', configurable: true });
  const C = { [name]: class { constructor(init) { if (arguments.length < 1) few(1, arguments.length); const { highWaterMark } = optionsArg(init); if (highWaterMark === undefined) throw new TypeError('highWaterMark is missing'); brand(this, { mark: +highWaterMark }); } get highWaterMark() { return S(this).mark; } get size() { S(this); return size; } } }[name];
  idl(C);
}

// ---- streams that go to another window or to a worker (8.2): pieces sent through a pair of ports

const isStream = (v) => branded(v) && (S(v).rs === true || S(v).ws === true || S(v).transform === true);
/** Can it be given away? */
function checkStream(v) {
  const s = S(v), busy = s.rs ? s.reader !== null : s.ws ? s.writer !== null : s.readable.reader !== null || s.writable.writer !== null;
  if (busy) fail('DataCloneError', 'A locked stream cannot be transferred');
}
/** Takes a stream from its owner: { from, kind, ports }. */
function sendStream(v) {
  const s = S(v);
  checkStream(v);
  if (s.transform) return { from: v, kind: 'transform', ports: [sendStream(s.readableObject).ports[0], sendStream(s.writableObject).ports[0]] };
  const { port1, port2 } = new MessageChannel(), mine = S(port1);
  if (s.rs) { const w = oCreate(WritableStream.prototype); unwatched(pipe(s, sinkTo(w, mine), PLAIN_PIPE)); } else { const r = oCreate(ReadableStream.prototype); unwatched(pipe(sourceFrom(r, mine), s, PLAIN_PIPE)); }
  return { from: v, kind: s.rs ? 'readable' : 'writable', ports: [sendPort(port2)] };
}
/** The stream of this window in the place of one that was sent. */
function landStream({ kind, ports }) {
  const [a, b] = ports.map((p) => S(landPort(p)));
  if (kind === 'readable') { const r = oCreate(ReadableStream.prototype); sourceFrom(r, a); return r; }
  if (kind === 'writable') { const w = oCreate(WritableStream.prototype); sinkTo(w, a); return w; }
  const t = { transform: true, readableObject: oCreate(ReadableStream.prototype), writableObject: oCreate(WritableStream.prototype) };
  t.readable = sourceFrom(t.readableObject, a); t.writable = sinkTo(t.writableObject, b);
  return brand(oCreate(TransformStream.prototype), t);
}
function tellPort(port, type, value) { if (port.other === null) return; port.other.queue.push({ data: structuredClone({ type, value }), ports: [], streams: [] }); portWork(port.other); }
/** The same; when the value cannot be copied, the other side hears of the error. */
function tellOrFail(port, type, value) { try { tellPort(port, type, value); } catch (e) { tellPort(port, 'error', e); throw e; } }
const shutPort = (port) => { if (port.other !== null) { port.shut = true; port.other = null; } };
function hearPort(port, f) { port.inner = (data, failed) => { if (port.shut) return; if (failed) f('messageerror'); else f(data.type, data.value); }; port.started = true; portWork(port); }
const badPiece = () => new DOMException('A piece could not be copied', 'DataCloneError');
/** SetUpCrossRealmTransformWritable */
function sinkTo(o, port) {
  let wait = Promise.withResolvers();
  const st = newWritable(o, { __proto__: null,
    mark: 1, size: undefined,
    write: (chunk) => chain(wait === null ? Promise.resolve(undefined) : wait.promise, () => { wait = Promise.withResolvers(); try { tellOrFail(port, 'chunk', chunk); } catch (e) { shutPort(port); throw e; } }),
    close: () => { tellPort(port, 'close', undefined); shutPort(port); },
    abort: (reason) => { try { tellOrFail(port, 'error', reason); } finally { shutPort(port); } },
  });
  const go = () => { if (wait !== null) { wait.resolve(undefined); wait = null; } };
  hearPort(port, (type, value) => {
    if (type === 'pull') go();
    else if (type === 'error') { writableError(st, value); go(); } else if (type === 'messageerror') { const e = badPiece(); tellPort(port, 'error', e); writableError(st, e); shutPort(port); }
  });
  return st;
}
/** SetUpCrossRealmTransformReadable */
function sourceFrom(o, port) {
  const st = newStream(o, { __proto__: null,
    mark: 0, size: undefined,
    pull: () => { tellPort(port, 'pull', undefined); },
    cancel: (reason) => { try { tellOrFail(port, 'error', reason); } finally { shutPort(port); } },
  });
  hearPort(port, (type, value) => {
    if (type === 'chunk') plainEnqueue(st.c, value);
    else if (type === 'close') { plainClose(st.c); shutPort(port); } else if (type === 'error') { plainError(st.c, value); shutPort(port); } else if (type === 'messageerror') { const e = badPiece(); tellPort(port, 'error', e); plainError(st.c, e); shutPort(port); }
  });
  return st;
}

// ---- compressed streams (src/comprimare.rs)

const packsLeft = new win.FinalizationRegistry((id) => hPack('drop', id));
function packStream(me, format, open) {
  const f = str(format), id = hPack('new', f, open);
  if (id === null) throw new TypeError(`'${f}' is not a way to compress known here`);
  const pass = (c, [b, good, more]) => { if (b.byteLength) c.enqueue(new Uint8Array(b)); if (!good) throw new TypeError('The compressed data is not good'); return more; };
  const t = newTransform({}, { __proto__: null,
    transform(chunk, c) {
      if (!(ArrayBuffer.isView(chunk) ? Object.prototype.toString.call(chunk.buffer) === '[object ArrayBuffer]' : Object.prototype.toString.call(chunk) === '[object ArrayBuffer]')) throw new TypeError('not an ArrayBuffer or a view of one');
      let b = bytesOf(chunk);
      while (pass(c, hPack('add', id, b.buffer))) b = new Uint8Array(0);
    },
    flush(c) { pass(c, hPack('end', id)); },
    cancel() { hPack('drop', id); },
  });
  brand(me, { t, packs: open });
  packsLeft.register(me, id);
}
const PS = (o, open) => { const s = S(o); if (s.packs !== open) throw new TypeError('Illegal invocation'); return s; };
class CompressionStream { constructor(format) { if (arguments.length < 1) few(1, arguments.length); packStream(this, format, false); } get readable() { return partOf.readable(PS(this, false)); } get writable() { return partOf.writable(PS(this, false)); } }
idl(CompressionStream);
class DecompressionStream { constructor(format) { if (arguments.length < 1) few(1, arguments.length); packStream(this, format, true); } get readable() { return partOf.readable(PS(this, true)); } get writable() { return partOf.writable(PS(this, true)); } }
idl(DecompressionStream);

// ---- text streams

const partOf = { readable: (s) => s.t.readableObject, writable: (s) => s.t.writableObject };
class TextDecoderStream {
  constructor(label = 'utf-8', options = undefined) {
    const d = new TextDecoder(label, options), give = (c, t) => { if (t !== '') c.enqueue(t); };
    brand(this, { d, t: newTransform({}, { __proto__: null,
      transform(chunk, c) { if (bytesOf(chunk) === null) throw new TypeError('not bytes'); give(c, d.decode(chunk, { stream: true })); },
      flush(c) { give(c, d.decode()); },
    }) });
  }
  get encoding() { return S(this).d.encoding; }
  get fatal() { return S(this).d.fatal; }
  get ignoreBOM() { return S(this).d.ignoreBOM; }
  get readable() { return partOf.readable(S(this)); }
  get writable() { return partOf.writable(S(this)); }
}
idl(TextDecoderStream);
class TextEncoderStream {
  constructor() {
    let high = '';
    brand(this, { t: newTransform({}, { __proto__: null,
      transform(chunk, c) {
        let t = high + str(chunk);
        high = '';
        if (/[\ud800-\udbff]$/.test(t)) { high = t.slice(-1); t = t.slice(0, -1); }
        if (t !== '') c.enqueue(utf8(usv(t)));
      },
      flush(c) { if (high) c.enqueue(new Uint8Array([0xef, 0xbf, 0xbd])); },
    }) });
  }
  get encoding() { S(this); return 'utf-8'; }
  get readable() { return partOf.readable(S(this)); }
  get writable() { return partOf.writable(S(this)); }
}
idl(TextEncoderStream);
