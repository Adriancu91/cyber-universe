// AudioWorklet (Web Audio, 1.32): scripts that make sound themselves, block by block. They live in a worker of their own;
// here both sides: the node that the page holds, and the processor inside.

function makeWorkletKit({ contextArg, prepare, adopt, channelOptions, newParam, word, count, single, real, listOf, floatsOf, later, fireAt, N_, AudioNode, TOP, now }) {
class AudioParamMap {
  constructor() { illegal(); }
  get size() { return S(this).map.size; }
  get(k) { return S(this).map.get(str(k)); } has(k) { return S(this).map.has(str(k)); }
  entries() { return S(this).map.entries(); } keys() { return S(this).map.keys(); } values() { return S(this).map.values(); }
  forEach(f, self = undefined) { for (const [k, v] of S(this).map) rApply(f, self, [v, k, this]); }
}
oDefine(AudioParamMap.prototype, Symbol.iterator, { value: AudioParamMap.prototype.entries, writable: true, configurable: true });
idl(AudioParamMap);
const W_ = (o) => { const s = S(o); if (!s.audioWorklet) throw new TypeError('Illegal invocation'); return s; };
class Worklet {
  constructor() { illegal(); }
  async addModule(moduleURL, options = undefined) {
    const s = W_(this);
    if (arguments.length < 1) few(1, arguments.length);
    const t = usv(moduleURL), d = dict(options);
    if (d.credentials !== undefined) word(d.credentials, ['omit', 'same-origin', 'include']);
    if (S(win).dead) fail('InvalidStateError', 'The page is gone');
    if (s.ended) fail('InvalidStateError', 'The context is closed');
    const u = hUrlParse(t, baseUrl(S(document)));
    if (u === null) fail('SyntaxError', `'${t}' is not a valid address`);
    const w = await open(s), r = await S(w).api.bringModule(u[HREF], d.credentials === undefined ? 'same-origin' : str(d.credentials));
    if (r === undefined) return;
    // Errors of the script itself go out as they are; a file that does not come is an AbortError.
    if (r.own) throw r.name === 'SyntaxError' ? new win.SyntaxError(r.error.message) : r.name === 'TypeError' ? new win.TypeError(r.error.message) : r.error;
    fail('AbortError', `'${u[HREF]}' could not be loaded`);
  }
}
idl(Worklet);
class AudioWorklet extends Worklet { constructor() { illegal(); } get port() { const s = W_(this); return (s.channel ??= new win.MessageChannel()).port1; } }
idl(AudioWorklet);
const newWorklet = (ctx) => brand(oCreate(AudioWorklet.prototype), { audioWorklet: true, ctx, w: null, opening: null });
// (Made out here, so that what the page keeps at its end holds only the world, not the context.)
const ender = (w) => () => killWindow(w);
const workletReport = (m) => hLog(m);
// A context that the page can no longer reach (an offline one, say, rendered long ago) lets its worklet world go too
// (part 331): `box` holds only the world, never the context.
const workletRegistry = new win.FinalizationRegistry((box) => { if (box.end) S(win).ending.delete(box.end); if (!S(box.w).dead) killWindow(box.w); });
/** The worker of a context: made when its first module is asked for. */
function open(s) {
  return (s.opening ??= new Promise((ok, no) => {
    // (The job is kept by the world it makes: it holds the worklet, and so the context, only weakly, part 331.)
    const url = win.URL.createObjectURL(new win.Blob([''], { type: 'text/javascript' })), ref = new win.WeakRef(s);
    const job = { ours: true, url, type: 'module', name: '', credentials: 'same-origin', kind: 'dedicated', stopped: false, report: workletReport,
      failed() { no(new DOMException('The worklet cannot be made', 'AbortError')); },
      ready(w) {
        const s = ref.deref();
        if (s === undefined || s.ended) { killWindow(w); no(new DOMException('The context is closed', 'InvalidStateError')); return; }
        const c = s.ctx;
        s.w = w; s.channel ??= new win.MessageChannel(); S(w).api.becomeWorklet({ id: c.cid, rate: c.rate, quantum: c.quantum, m: cloneMessage(s.channel.port2, [s.channel.port2]) }); s.end = ender(w); S(win).ending.add(s.end);
        workletRegistry.register(c.self, { w, end: s.end }, s);
        ok(w);
      } };
    startWorker(job);
  }));
}

class AudioWorkletNode extends AudioNode {
  constructor(context, name, options = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    const c = contextArg(context), n = str(name), d = dict(options), { w } = c.worklet ? S(c.worklet) : { w: null };
    const ins = d.numberOfInputs === undefined ? 1 : count(d.numberOfInputs), outs = d.numberOfOutputs === undefined ? 1 : count(d.numberOfOutputs);
    const channels = d.outputChannelCount === undefined ? null : listOf(d.outputChannelCount, count), data = d.parameterData === undefined ? {} : dict(d.parameterData);
    const made = w ? S(w).api.processors.get(n) : undefined;
    if (made === undefined) fail('InvalidStateError', `There is no processor '${n}'`);
    if (ins === 0 && outs === 0) fail('NotSupportedError', 'It needs inputs or outputs');
    if (channels) { if (channels.some((x) => x === 0 || x > 32)) fail('NotSupportedError', 'So many channels are not possible'); if (channels.length !== outs) fail('IndexSizeError', 'One number for each output is needed'); }
    const s = prepare(c, 'worklet', [ins, ...(channels ?? (ins === 1 && outs === 1 ? [0] : Array(outs).fill(1)))], ins, outs);
    super(); adopt(this);
    const t = S(this), map = new Map();
    made.descriptors.forEach((p, i) => { const slow = p.automationRate === 'k-rate'; hSound(c.cid, 'worklet param', s.n, p.defaultValue, p.minValue, p.maxValue, slow); map.set(p.name, newParam(c, s.n, i, p.defaultValue, p.minValue, p.maxValue, slow)); });
    const values = {};
    for (const k of Object.keys(data)) { values[k] = real(data[k]); if (map.has(k)) map.get(k).value = values[k]; }
    channelOptions(this, d);
    const channel = new win.MessageChannel();
    const given = { numberOfInputs: ins, numberOfOutputs: outs };
    if (d.parameterData !== undefined) given.parameterData = values;
    if (d.processorOptions !== undefined) given.processorOptions = d.processorOptions;
    if (channels) given.outputChannelCount = channels;
    for (const k of ['channelCount', 'channelCountMode', 'channelInterpretation']) if (d[k] !== undefined) given[k] = d[k];
    const m = cloneMessage({ given, port: channel.port2 }, [channel.port2]);
    Object.assign(t, { map: brand(oCreate(AudioParamMap.prototype), { map }), port: channel.port1, processor: null, names: [...map.keys()] });
    c.worklets.set(s.n, t); t.self = this;
    hSound(c.cid, 'set', s.n, 'alive', 0);
    later(() => { if (S(w).dead) return; const r = S(w).api.makeProcessor(made, m); if (r.error !== undefined) broken(t, r.error, r.at); else { t.processor = r; hSound(c.cid, 'set', s.n, 'alive', 1); } });
  }
  get parameters() { return N_(this).map; } get port() { return N_(this).port; }
}
handlerAccessors(AudioWorkletNode.prototype, ['processorerror']);
idl(AudioWorkletNode);
const unpair = (port) => { const p = port && S(port); if (p?.other) { p.other.other = null; p.other = null; } };
/** An `AudioContext` is closed: its worklet world stops, and nothing here holds it any more, so that
 * the engine can take it back (otherwise a page can make only so many contexts with a worklet). */
function endWorklet(c) {
  for (const t of c.worklets.values()) { t.processor = null; unpair(t.port); }
  c.worklets.clear();
  const s = c.worklet ? S(c.worklet) : null;
  if (!s || s.ended) return;
  s.ended = true;
  const w = s.w;
  unpair(s.channel?.port1);
  s.w = null;
  // (The promise of the opening holds the world; one that is still on its way is stopped when it comes, in `ready`.)
  if (w) s.opening = null;
  if (s.end) { S(win).ending.delete(s.end); s.end = null; }
  workletRegistry.unregister(s);
  if (w && !S(w).dead) killWindow(w);
}
function broken(s, e, at) {
  hSound(s.ctx.cid, 'set', s.n, 'alive', 0);
  const [, line, column, file] = /^(\d+) (\d+) (.*)$/s.exec(at ?? '') ?? [null, 0, 0, ''];
  s.processor = null;
  s.ctx.worklets.delete(s.n);
  later(() => { fireAt(s.self, ErrorEvent, 'processorerror', { message: `Uncaught ${errorText(e)}`, lineno: +line, colno: +column, filename: file, error: null }); });
}
function runWorklet(c, n) {
  const s = c.worklets.get(n), [ins, values, counts] = hSound(c.cid, 'worklet in', n), w = c.worklet ? S(c.worklet).w : null;
  if (!s?.processor || !w || S(w).dead) { hSound(c.cid, 'set', n, 'alive', 0); hSound(c.cid, 'worklet out', n); return; }
  // One that has said it is done is not asked while it hears nothing (it is not "actively processing", Web Audio 1.1,
  // 1.32.4.2); when sound comes to it again, it is asked again.
  if (s.more === false && ins.every((i) => i.length === 0)) { hSound(c.cid, 'worklet out', n, ...counts.map(() => 0)); return; }
  // Promises go on between two blocks, not between two nodes.
  const f = hSound(c.cid, 'frame');
  if (c.lastBlock !== f) { c.lastBlock = f; checkpoint(); }
  const r = S(w).api.process(s.processor, ins, values, counts, s.names);
  if (r.error !== undefined) { broken(s, r.error, r.at); hSound(c.cid, 'worklet out', n); return; }
  hSound(c.cid, 'worklet out', n, ...r.out.map((o) => o.length), ...r.out.flat());
  s.more = r.more;
}
return { newWorklet, runWorklet, endWorklet };
}

// ---- inside

/** An error that the module throws while it runs is only reported: the module is there (HTML 11.2, "addModule"). */
S(win).api.bringModule = (url, credentials) => {
  S(win).credentials = credentials;
  const was = X.compiling;
  X.compiling = true;
  let p;
  try { p = runText(`import(${JSON.stringify(url)})`); } finally { X.compiling = was; }
  return p.then(() => undefined, (error) => {
    const linked = error instanceof SyntaxError || /^Failed to resolve module specifier/.test(`${error?.message}`), missing = !linked && (branded(error) || /load|fetch/i.test(`${error?.message}`));
    if (!missing && !linked) { hLog(`error: ${error}`); return undefined; }
    return { own: !missing, error, name: error?.name };
  });
};
S(win).api.becomeWorklet = ({ id, rate, quantum, m }) => {
  S(win).worklet = true;
  const shared = receiveMessage(m).data;
  const processors = new Map();
  let port = null;
  class AudioWorkletProcessor {
    constructor() { if (port === null) throw new TypeError('Only an AudioWorkletNode makes a processor'); const p = port; port = null; brand(this, { processor: true, port: p }); }
    get port() { return S(this).port; }
  }
  idl(AudioWorkletProcessor);
  class AudioWorkletGlobalScope extends EventTarget { constructor() { illegal(); } }
  idl(AudioWorkletGlobalScope);
  for (const k of ['setTimeout', 'setInterval', 'clearTimeout', 'clearInterval', 'fetch', 'XMLHttpRequest', 'postMessage', 'close', 'importScripts', 'location', 'navigator', 'indexedDB', 'performance', 'name', 'WebSocket', 'DedicatedWorkerGlobalScope', 'WorkerGlobalScope', 'requestAnimationFrame', 'cancelAnimationFrame', 'self', 'atob', 'btoa']) delete win[k];
  oSetProto(win, AudioWorkletGlobalScope.prototype);
  const frame = () => hSound(id, 'frame'), fixed = { currentFrame: frame, currentTime: () => frame() / rate, sampleRate: () => rate, renderQuantumSize: () => quantum, port: () => shared };
  for (const k in fixed) oDefine(win, k, { get: fixed[k], set(v) { oDefine(win, k, { value: v, writable: true, enumerable: true, configurable: true }); }, enumerable: true, configurable: true });
  const registerProcessor = function registerProcessor(name, processorCtor) {
    if (arguments.length < 2) few(2, arguments.length);
    const n = str(name);
    if (typeof processorCtor !== 'function') throw new TypeError('not a constructor');
    if (n === '') fail('NotSupportedError', 'The name is empty');
    if (processors.has(n)) fail('NotSupportedError', `'${n}' is registered already`);
    try { rConstruct(Object, [], processorCtor); } catch (e) { if (e instanceof TypeError) throw new TypeError('not a constructor'); throw e; }
    const { prototype } = processorCtor;
    if ((typeof prototype !== 'object' && typeof prototype !== 'function') || prototype === null) throw new TypeError('The prototype is not an object');
    const list = processorCtor.parameterDescriptors, descriptors = [];
    if (list !== undefined) {
      if (list === null || typeof list !== 'object' || typeof list[Symbol.iterator] !== 'function') throw new TypeError('parameterDescriptors is not a list');
      const single = (v, or) => { if (v === undefined) return or; const x = Math.fround(+v); if (!Number.isFinite(x)) throw new TypeError('not a finite number'); return x; }, top = 3.4028234663852886e38;
      for (const x of list) {
        const d = dict(x);
        if (d.name === undefined) throw new TypeError('A parameter needs a name');
        const p = { name: str(d.name), defaultValue: single(d.defaultValue, 0), minValue: single(d.minValue, -top), maxValue: single(d.maxValue, top), automationRate: d.automationRate === undefined ? 'a-rate' : str(d.automationRate) };
        if (p.automationRate !== 'a-rate' && p.automationRate !== 'k-rate') throw new TypeError('not a rate');
        if (descriptors.some((q) => q.name === p.name)) fail('NotSupportedError', `The parameter '${p.name}' is there twice`);
        if (!(p.minValue <= p.defaultValue && p.defaultValue <= p.maxValue)) fail('InvalidStateError', 'The default value is outside its limits');
        descriptors.push(p);
      }
    }
    processors.set(n, { ctor: processorCtor, descriptors });
  };
  oDefine(win, 'registerProcessor', { value: registerProcessor, writable: true, enumerable: true, configurable: true });
  Object.assign(S(win).api, {
    processors,
    makeProcessor({ ctor }, m) {
      const { data } = receiveMessage(m);
      port = data.port;
      try { const o = new ctor(data.given); if (!branded(o) || !S(o).processor) throw new TypeError('not an AudioWorkletProcessor'); return { o }; } catch (error) { return { error: error ?? new TypeError('thrown'), at: newRealm.where(error) }; } finally { port = null; }
    },
    process({ o }, ins, values, counts, names) {
      try {
        const list = (l) => Object.freeze(l), inputs = list(ins.map((i) => list(i.map((b) => new Float32Array(b))))), outputs = list(counts.map((n) => list(Array.from({ length: n }, () => new Float32Array(quantum)))));
        const parameters = {};
        names.forEach((k, i) => { const v = new Float32Array(values[i]); parameters[k] = v; });
        const { process } = o;
        if (typeof process !== 'function') throw new TypeError('process is not a function');
        const more = !!rApply(process, o, [inputs, outputs, parameters]);
        return { more, out: outputs.map((c) => c.map((x) => (x.buffer.detached || x.buffer.byteLength !== 4 * quantum ? new Float32Array(quantum).buffer : x.buffer))) };
      } catch (error) { return { error: error ?? new TypeError('thrown'), at: newRealm.where(error) }; }
    },
  });
};
