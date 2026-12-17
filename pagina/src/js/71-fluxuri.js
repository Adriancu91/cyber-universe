// Streams (Streams Standard): WritableStream (5), TransformStream (6), pipes (4.9.1), queuing strategies (7) and the
// text streams of the Encoding Standard (7). ReadableStream is in 70-retea.js.

const writableArg = (v) => { if (branded(v) && S(v).writes) return S(v); throw new TypeError('not a WritableStream'); };
const CLOSING = { __proto__: null };
/** A promise we settle ourselves; nobody has to look at its rejection. */
function deferred() {
  const d = Promise.withResolvers(), { resolve, reject } = d;
  d.settled = false;
  d.resolve = (v) => { d.settled = true; resolve(v); };
  d.reject = (e) => { d.settled = true; reject(e); };
  d.promise.catch(() => {});
  return d;
}
const refuse = (d, e) => { if (d.settled) { d = deferred(); } d.reject(e); return d; };
const later = async (f, ...a) => f(...a);

function newWritable(o, { start, write, close, abort, mark, size }) {
  const st = { writes: [], state: 'writable', error: undefined, writer: null, queue: [], total: 0, mark, size, started: false, write, close, abort, writing: null, closeAsked: null, closing: null, aborting: null, full: false, signal: new AbortController() };
  brand(o, st);
  st.controller = brand(oCreate(WritableStreamDefaultController.prototype), { stream: st });
  st.full = mark <= 0;
  const r = start ? start(st.controller) : undefined;
  Promise.resolve(r).then(() => { st.started = true; advance(st); }, (e) => { st.started = true; writeFailed(st, e); });
  return st;
}
const closeQueued = (st) => st.closeAsked !== null || st.closing !== null;
function writableError(st, e) { if (st.state === 'writable') startErroring(st, e); }
function startErroring(st, e) {
  st.state = 'erroring'; st.error = e;
  if (st.writer) st.writer.ready = refuse(st.writer.ready, e);
  if (!st.writing && !st.closing && st.started) finishErroring(st);
}
function finishErroring(st) {
  st.state = 'errored';
  st.queue.length = 0; st.total = 0;
  for (const w of st.writes.splice(0)) w.reject(st.error);
  const a = st.aborting;
  st.aborting = null;
  const end = () => {
    if (st.closeAsked) { st.closeAsked.reject(st.error); st.closeAsked = null; }
    st.writer?.closed.reject(st.error);
  };
  if (!a) { end(); return; }
  if (a.late) { a.reject(st.error); end(); return; }
  later(() => st.abort?.(a.reason)).then(() => { a.resolve(undefined); end(); }, (e) => { a.reject(e); end(); });
}
function writeFailed(st, e) { if (st.state === 'writable') startErroring(st, e); else if (st.state === 'erroring') finishErroring(st); }
function setFull(st) {
  const full = st.mark - st.total <= 0;
  if (st.writer && full !== st.full) { if (full) st.writer.ready = deferred(); else st.writer.ready.resolve(undefined); }
  st.full = full;
}
function advance(st) {
  if (!st.started || st.writing || st.closing) return;
  if (st.state === 'erroring') { finishErroring(st); return; }
  if (st.state !== 'writable' || st.queue.length === 0) return;
  const { chunk, n } = st.queue[0];
  if (chunk === CLOSING) {
    st.closing = st.closeAsked; st.closeAsked = null; st.queue.length = 0;
    later(() => st.close?.()).then(() => {
      st.closing.resolve(undefined); st.closing = null;
      if (st.state === 'erroring') { st.error = undefined; if (st.aborting) { st.aborting.resolve(undefined); st.aborting = null; } }
      st.state = 'closed';
      st.writer?.closed.resolve(undefined);
    }, (e) => {
      st.closing.reject(e); st.closing = null;
      if (st.aborting) { st.aborting.reject(e); st.aborting = null; }
      writeFailed(st, e);
    });
    return;
  }
  st.writing = st.writes.shift();
  later(() => st.write?.(chunk, st.controller)).then(() => {
    st.writing.resolve(undefined); st.writing = null;
    st.queue.shift(); st.total = Math.max(0, st.total - n);
    if (!closeQueued(st) && st.state === 'writable') setFull(st);
    advance(st);
  }, (e) => { st.writing.reject(e); st.writing = null; writeFailed(st, e); });
}
function closeWritable(st) {
  if (st.state === 'closed' || st.state === 'errored') return Promise.reject(new TypeError('The stream is closed'));
  const d = (st.closeAsked = deferred());
  if (st.writer && st.full && st.state === 'writable') st.writer.ready.resolve(undefined);
  st.queue.push({ chunk: CLOSING, n: 0 });
  advance(st);
  return d.promise;
}
function abortWritable(st, reason) {
  if (st.state === 'closed' || st.state === 'errored') return Promise.resolve(undefined);
  st.signal.abort(reason);
  if (st.state === 'closed' || st.state === 'errored') return Promise.resolve(undefined);
  if (st.aborting) return st.aborting.promise;
  const d = deferred();
  d.late = st.state === 'erroring'; d.reason = d.late ? undefined : reason;
  st.aborting = d;
  if (!d.late) startErroring(st, reason);
  return d.promise;
}
function writeTo(w, chunk) {
  const st = w.stream;
  let n = 1;
  if (st.size && st.state === 'writable') { try { n = chunkSize(st.size, chunk); } catch (x) { writableError(st, x); } }
  if (st !== w.stream) return Promise.reject(new TypeError('The writer was released'));
  if (st.state === 'errored' || st.state === 'erroring') return Promise.reject(st.error);
  if (closeQueued(st) || st.state === 'closed') return Promise.reject(new TypeError('The stream is closed'));
  const d = deferred();
  st.writes.push(d);
  st.queue.push({ chunk, n }); st.total += n;
  setFull(st);
  advance(st);
  return d.promise;
}
const writableRoom = (st) => (st.state === 'errored' || st.state === 'erroring' ? null : st.state === 'closed' ? 0 : st.mark - st.total);

class WritableStreamDefaultController {
  constructor() { illegal(); }
  get signal() { return S(this).stream.signal.signal; }
  error(e = undefined) { writableError(S(this).stream, e); }
}
idl(WritableStreamDefaultController);
const methodOf = (d, k) => { const f = d[k]; if (f === undefined) return undefined; if (typeof f !== 'function') throw new TypeError(`${k} is not a function`); return (...a) => rApply(f, d, a); };
const objectArg = (d) => { if (d === undefined) return {}; if ((typeof d !== 'object' && typeof d !== 'function') || d === null) throw new TypeError('not an object'); return d; };
class WritableStream {
  constructor(sink = undefined, strategy = undefined) {
    const d = objectArg(sink), q = dict(strategy);
    const abort = methodOf(d, 'abort'), close = methodOf(d, 'close'), start = methodOf(d, 'start');
    if (d.type !== undefined) throw new RangeError('Bad type');
    const write = methodOf(d, 'write'), size = sizeOf(q);
    newWritable(this, { start, write, close, abort, mark: markOf(q, 1), size });
  }
  get locked() { return writableArg(this).writer !== null; }
  abort(reason = undefined) { try { const st = writableArg(this); if (st.writer) throw new TypeError('The stream is locked'); return abortWritable(st, reason); } catch (x) { return Promise.reject(x); } }
  close() { try { const st = writableArg(this); if (st.writer) throw new TypeError('The stream is locked'); if (closeQueued(st)) throw new TypeError('The stream is closing'); return closeWritable(st); } catch (x) { return Promise.reject(x); } }
  getWriter() { writableArg(this); return new WritableStreamDefaultWriter(this); }
}
idl(WritableStream);
const writerArg = (v) => { const w = S(v); if (!w.isWriter) throw new TypeError('Illegal invocation'); if (!w.stream) throw new TypeError('The writer was released'); return w; };
class WritableStreamDefaultWriter {
  constructor(stream) {
    if (arguments.length < 1) few(1, arguments.length);
    const st = writableArg(stream);
    if (st.writer) throw new TypeError('The stream is locked');
    const w = { isWriter: true, stream: st, ready: deferred(), closed: deferred() };
    brand(this, w);
    st.writer = w;
    if (st.state === 'writable') { if (closeQueued(st) || !st.full) w.ready.resolve(undefined); } else if (st.state === 'closed') { w.ready.resolve(undefined); w.closed.resolve(undefined); } else { w.ready.reject(st.error); if (st.state === 'errored') w.closed.reject(st.error); }
  }
  get closed() { try { return S(this).closed.promise; } catch (x) { return Promise.reject(x); } }
  get ready() { try { return S(this).ready.promise; } catch (x) { return Promise.reject(x); } }
  get desiredSize() { return writableRoom(writerArg(this).stream); }
  abort(reason = undefined) { try { return abortWritable(writerArg(this).stream, reason); } catch (x) { return Promise.reject(x); } }
  close() { try { const { stream } = writerArg(this); if (closeQueued(stream)) throw new TypeError('The stream is closing'); return closeWritable(stream); } catch (x) { return Promise.reject(x); } }
  write(chunk = undefined) { try { return writeTo(writerArg(this), chunk); } catch (x) { return Promise.reject(x); } }
  releaseLock() { const w = S(this); if (w.stream) releaseWriter(w); }
}
idl(WritableStreamDefaultWriter);
function releaseWriter(w) {
  const e = new TypeError('The writer was released');
  w.ready = refuse(w.ready, e); w.closed = refuse(w.closed, e);
  w.stream.writer = null; w.stream = null;
}

// ---- pipes

function pipeOptions(options) {
  const d = dict(options), o = { keepAbort: !!d.preventAbort, keepCancel: !!d.preventCancel, keepClose: !!d.preventClose, signal: d.signal };
  if (o.signal !== undefined && !(branded(o.signal) && S(o.signal).algorithms)) throw new TypeError('not an AbortSignal');
  return o;
}
function pipe(from, to, o) {
  const src = streamArg(from), dst = writableArg(to), reader = from.getReader(), writer = to.getWriter(), w = S(writer), end = deferred();
  src.disturbed = true;
  let ending = false, last = Promise.resolve(), reading = null;
  // "Shutdown with an action": the chunks already read are written first.
  const shut = (action, failed, error) => {
    if (ending) return;
    ending = true;
    const finish = (bad, e) => {
      if (w.stream) releaseWriter(w);
      reader.releaseLock();
      if (o.signal) o.signal.removeEventListener('abort', stop);
      if (bad) end.reject(e); else end.resolve(undefined);
    };
    const act = () => { if (!action) { finish(failed, error); return; } action().then(() => finish(failed, error), (e) => finish(true, e)); };
    if (dst.state === 'writable' && !closeQueued(dst)) { const wait = () => { const l = last, r = src.state === 'closed' ? reading : null; Promise.allSettled([l, r]).then(() => { if (l === last && (r === null || r === reading)) act(); else wait(); }); }; wait(); } else act();
  };
  const stop = () => {
    const e = o.signal.reason;
    shut(() => Promise.all([o.keepAbort || dst.state !== 'writable' ? undefined : abortWritable(dst, e), o.keepCancel || src.state !== 'readable' ? undefined : streamCancel(src, e)]), true, e);
  };
  const sourceFailed = () => (o.keepAbort ? shut(null, true, src.error) : shut(() => abortWritable(dst, src.error), true, src.error));
  const targetFailed = () => (o.keepCancel ? shut(null, true, dst.error) : shut(() => streamCancel(src, dst.error), true, dst.error));
  const sourceClosed = () => (o.keepClose ? shut(null) : shut(() => (closeQueued(dst) || dst.state === 'closed' ? Promise.resolve() : dst.state === 'errored' ? Promise.reject(dst.error) : closeWritable(dst))));
  if (o.signal) { if (o.signal.aborted) { stop(); return end.promise; } o.signal.addEventListener('abort', stop); }
  if (src.state === 'errored') sourceFailed();
  else if (dst.state === 'errored' || dst.state === 'erroring') targetFailed();
  else if (src.state === 'closed') sourceClosed();
  else if (closeQueued(dst) || dst.state === 'closed') { const e = new TypeError('The stream to write to is closed'); if (o.keepCancel) shut(null, true, e); else shut(() => streamCancel(src, e), true, e); }
  if (ending) return end.promise;
  reader.closed.then(sourceClosed, sourceFailed);
  w.closed.promise.then(() => {}, () => { if (!ending) targetFailed(); });
  const step = () => {
    if (ending) return;
    w.ready.promise.then(() => {
      if (ending) return;
      reading = streamRead(src);
      reading.then(({ value, done }) => {
        if (done) { sourceClosed(); return; }
        last = w.stream ? writeTo(w, value) : last;
        last.catch(() => {});
        step();
      }, () => {});
    }, () => {});
  };
  step();
  return end.promise;
}

// ---- TransformStream

class TransformStreamDefaultController {
  constructor() { illegal(); }
  get desiredSize() { const { readable: r } = S(this).transform; return r.state === 'errored' ? null : r.state === 'closed' ? 0 : roomIn(r); }
  enqueue(chunk = undefined) {
    const t = S(this).transform, r = t.readable;
    if (r.state !== 'readable' || r.closing) throw new TypeError('The stream is closed');
    try { streamAdd(r, chunk); } catch (x) { stopWriting(t, x); throw r.error; }
    const full = !(r.waiting.length > 0 || roomIn(r) > 0);
    if (full !== t.full) setWaiting(t, true);
  }
  error(reason = undefined) { const t = S(this).transform; streamError(t.readable, reason); stopWriting(t, reason); }
  terminate() { const t = S(this).transform; endReadable(t.readable); stopWriting(t, new TypeError('The stream was ended')); }
}
idl(TransformStreamDefaultController);
function endReadable(r) { if (r.state !== 'readable' || r.closing) return; r.closing = true; if (r.queue.length === 0) streamClose(r); }
function setWaiting(t, full) { t.change?.resolve(undefined); t.change = deferred(); t.full = full; }
function stopWriting(t, e) { writableError(t.writable, e); if (t.full) setWaiting(t, false); }
function newTransform(o, { start, transform, flush, cancel, inMark = 1, inSize, outMark = 0, outSize }) {
  const t = { transform: true, full: undefined, change: null, finish: null }, begin = deferred();
  brand(o, t);
  t.controller = brand(oCreate(TransformStreamDefaultController.prototype), { transform: t });
  const run = async (chunk) => { try { if (transform) await transform(chunk, t.controller); else t.controller.enqueue(chunk); } catch (e) { streamError(t.readable, e); stopWriting(t, e); throw e; } };
  const gone = (f) => { if (!t.finish) { t.finish = deferred(); later(f).then(t.finish.resolve, t.finish.reject); } return t.finish.promise; };
  t.writableObject = oCreate(WritableStream.prototype);
  t.readableObject = oCreate(ReadableStream.prototype);
  t.writable = newWritable(t.writableObject, {
    start: () => begin.promise, mark: inMark, size: inSize,
    async write(chunk) {
      if (t.full) { await t.change.promise; if (t.writable.state === 'erroring') throw t.writable.error; }
      return run(chunk);
    },
    close: () => gone(async () => {
      const r = t.readable;
      try { await flush?.(t.controller); } catch (e) { streamError(r, e); throw r.error; }
      if (r.state === 'errored') throw r.error;
      endReadable(r);
    }),
    abort: (reason) => gone(async () => {
      const r = t.readable;
      try { await cancel?.(reason); } catch (e) { streamError(r, e); throw e; }
      if (r.state === 'errored') throw r.error;
      streamError(r, reason);
    }),
  });
  t.readable = newStream(t.readableObject, {
    mark: outMark, size: outSize,
    pull: () => { setWaiting(t, false); return t.change.promise; },
    cancel: (reason) => gone(async () => {
      try { await cancel?.(reason); } catch (e) { stopWriting(t, e); throw e; }
      if (t.writable.state === 'errored') throw t.writable.error;
      stopWriting(t, reason);
    }),
  });
  begin.promise.then(() => { t.readable.started = true; streamPull(t.readable); }, (e) => streamError(t.readable, e));
  setWaiting(t, true);
  begin.resolve(start ? start(t.controller) : undefined);
  return t;
}
class TransformStream {
  constructor(transformer = undefined, inStrategy = undefined, outStrategy = undefined) {
    const d = objectArg(transformer), a = dict(inStrategy), b = dict(outStrategy);
    const cancel = methodOf(d, 'cancel'), flush = methodOf(d, 'flush');
    if (d.readableType !== undefined) throw new RangeError('Bad readableType');
    const start = methodOf(d, 'start'), transform = methodOf(d, 'transform');
    if (d.writableType !== undefined) throw new RangeError('Bad writableType');
    const outMark = markOf(b, 0), outSize = sizeOf(b), inMark = markOf(a, 1), inSize = sizeOf(a);
    newTransform(this, { start, transform, flush, cancel, inMark, inSize, outMark, outSize });
  }
  get readable() { return transformArg(this).readableObject; }
  get writable() { return transformArg(this).writableObject; }
}
const transformArg = (v) => { const s = S(v); if (!s.transform) throw new TypeError('Illegal invocation'); return s; };
idl(TransformStream);

for (const [name, size] of [['CountQueuingStrategy', () => 1], ['ByteLengthQueuingStrategy', (chunk) => chunk.byteLength]]) {
  oDefine(size, 'name', { value: 'size', configurable: true });
  const C = { [name]: class { constructor(init) { if (arguments.length < 1) few(1, arguments.length); const d = dict(init); if (d.highWaterMark === undefined) throw new TypeError('highWaterMark is missing'); brand(this, { mark: +d.highWaterMark }); } get highWaterMark() { return S(this).mark; } get size() { S(this); return size; } } }[name];
  idl(C);
}

// ---- compressed streams (src/comprimare.rs)

const packsLeft = new win.FinalizationRegistry((id) => hPack('drop', id));
function packStream(me, format, open) {
  const f = str(format), id = hPack('new', f, open);
  if (id === null) throw new TypeError(`'${f}' is not a way to compress known here`);
  const pass = (c, [b, good, more]) => { if (b.byteLength) c.enqueue(new Uint8Array(b)); if (!good) throw new TypeError('The compressed data is not good'); return more; };
  const t = newTransform({}, {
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
    brand(this, { d, t: newTransform({}, {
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
    brand(this, { t: newTransform({}, {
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
