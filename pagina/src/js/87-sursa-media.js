// Media Source Extensions (W3C): a film that a script brings in pieces. The pieces are read by media.rs (`Feed`): which frames
// they hold and when; here is which of them count, what is still missing, who is told. The picture and the sound: the page
// engine's (`Pagina::feed_media`).

lazy('MediaSource SourceBuffer SourceBufferList', () => {

const PTS = 0, END = 1, DTS = 2, KEY = 3;
const EPS = 1e-6;
/** How many bytes a reader keeps before it says that it is full. */
const FULL_VIDEO = 150 * 1048576, FULL_SOUND = 12 * 1048576;
const told = (s, type, C = Event, init = undefined) => addTimer(() => dispatch(s, s.self, makeEvent(C, type, init)), 0, false, []);

class MediaSource extends EventTarget {
  constructor() {
    super();
    const s = S(this);
    Object.assign(s, { mediaSource: true, self: this, state: 'closed', duration: NaN, all: [], m: null, live: null });
    s.buffers = newList(() => s.all); s.active = newList(() => s.all.filter((b) => b.live));
  }
  static isTypeSupported(type) { if (arguments.length < 1) few(1, arguments.length); return goodType(str(type)); }
  get sourceBuffers() { return MS(this).buffers; } get activeSourceBuffers() { return MS(this).active; } get readyState() { return MS(this).state; }
  get duration() { const s = MS(this); return s.state === 'closed' ? NaN : s.duration; }
  set duration(v) {
    const s = MS(this), n = +v;
    if (n !== n || n < 0) throw new TypeError('The length is a positive number');
    if (s.state !== 'open' || s.all.some((b) => b.updating)) fail('InvalidStateError', 'Not now');
    newDuration(s, n);
  }
  addSourceBuffer(type) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = MS(this), t = str(type);
    if (t === '') throw new TypeError('The type is empty');
    if (!goodType(t)) fail('NotSupportedError', `'${t}' cannot be played`);
    if (s.all.length >= 16) throw new (win.QuotaExceededError ?? DOMException)('Too many', 'QuotaExceededError');
    if (s.state !== 'open') fail('InvalidStateError', 'The source is not open');
    const b = newBuffer(s, t);
    s.all.push(b);
    told(S(s.buffers), 'addsourcebuffer');
    return b.self;
  }
  removeSourceBuffer(buffer) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = MS(this), b = bufferArg(buffer);
    if (!s.all.includes(b)) fail('NotFoundError', 'It is not one of this source');
    if (b.updating) stopUpdate(b);
    dropBuffer(s, b);
  }
  endOfStream(error = undefined) {
    const s = MS(this), e = error === undefined ? '' : str(error);
    if (error !== undefined && e !== 'network' && e !== 'decode') throw new TypeError(`'${e}' is not an error`);
    if (s.state !== 'open' || s.all.some((b) => b.updating)) fail('InvalidStateError', 'Not now');
    endStream(s, e);
  }
  setLiveSeekableRange(start, end) { if (arguments.length < 2) few(2, arguments.length); const s = MS(this), a = plainNumber(start), b = plainNumber(end); if (s.state !== 'open') fail('InvalidStateError', 'The source is not open'); if (a < 0 || a > b) throw new TypeError('A range goes forwards'); s.live = [a, b]; }
  clearLiveSeekableRange() { const s = MS(this); if (s.state !== 'open') fail('InvalidStateError', 'The source is not open'); s.live = null; }
}
handlerAccessors(MediaSource.prototype, ['sourceopen', 'sourceended', 'sourceclose']);
idl(MediaSource);
const MS = (o) => { const s = S(o); if (!s.mediaSource) throw new TypeError('Illegal invocation'); return s; };
/** Codecs must be said, but for the files that can hold only one. */
function goodType(t) {
  const kind = lower(asciiTrim(t.split(';')[0]));
  if (!['video/mp4', 'audio/mp4', 'video/webm', 'audio/webm', 'audio/mpeg', 'audio/aac'].includes(kind)) return false;
  const n = hMedia('can', t);
  if (/^audio\/(?:mpeg|aac)$/.test(kind)) return n > 0 && !/codecs/i.test(t);
  if (n !== 2) return n === 1 && !/codecs/i.test(t);
  return !kind.startsWith('audio/') || !/avc|hev1|hvc1|vp0?[89]|av01/i.test(t);
}

let makingBuffers = null;
class SourceBufferList extends EventTarget {
  constructor() { if (makingBuffers === null) illegal(); super(); Object.assign(S(this), { items: makingBuffers }); makingBuffers = null; }
  get length() { return S(this).items().length; }
}
handlerAccessors(SourceBufferList.prototype, ['addsourcebuffer', 'removesourcebuffer']);
idl(SourceBufferList);
oDefine(SourceBufferList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const bufferListHandler = listHandler({ items: (s) => s.items().map((b) => b.self) });
function newList(items) { makingBuffers = items; const t = new SourceBufferList(), p = brand(new Proxy(t, bufferListHandler), S(t)); S(t).self = p; return p; }

let makingBuffer = null;
class SourceBuffer extends EventTarget {
  constructor() { if (makingBuffer === null) illegal(); super(); Object.assign(S(this), makingBuffer, { self: this }); makingBuffer = null; }
  get mode() { return SB(this).mode; }
  set mode(v) {
    const b = SB(this), t = str(v);
    if (t !== 'segments' && t !== 'sequence') return;
    calm(b);
    if (b.counts && t === 'segments') throw new TypeError('These moments are only counted');
    reopen(b.ms);
    if (b.half) fail('InvalidStateError', 'A piece is half here');
    if (t === 'sequence') b.groupStart = b.groupEnd;
    b.mode = t;
  }
  get updating() { return SB(this).updating; }
  get buffered() { const b = SB(this); if (b.gone) fail('InvalidStateError', 'It was taken out of its source'); return (b.seen ??= timeRanges(bufferedOf(b))); }
  get timestampOffset() { return SB(this).offset; }
  set timestampOffset(v) { const b = SB(this), n = plainNumber(v); calm(b); reopen(b.ms); if (b.half) fail('InvalidStateError', 'A piece is half here'); if (b.mode === 'sequence') b.groupStart = n; b.offset = n; }
  get appendWindowStart() { return SB(this).from; } set appendWindowStart(v) { const b = SB(this), n = plainNumber(v); calm(b); if (n < 0 || n >= b.to) throw new TypeError('The window begins before it ends'); b.from = n; }
  get appendWindowEnd() { return SB(this).to; } set appendWindowEnd(v) { const b = SB(this), n = +v; calm(b); if (n !== n || n <= b.from) throw new TypeError('The window ends after it begins'); b.to = n; }
  get audioTracks() { return SB(this).sounds; } get videoTracks() { return SB(this).pictures; } get textTracks() { return SB(this).texts; }
  appendBuffer(data) {
    if (arguments.length < 1) few(1, arguments.length);
    const b = SB(this), bytes = bytesOf(data);
    calm(b);
    if (b.ms.m?.error) fail('InvalidStateError', 'The element has an error');
    reopen(b.ms);
    makeRoom(b, bytes.length);
    const copy = bytes.slice();
    b.updating = true;
    const n = ++b.turn;
    told(b, 'updatestart');
    addTimer(() => { if (b.turn === n) append(b, copy, n); }, 0, false, []);
  }
  abort() {
    const b = SB(this), { ms } = b;
    if (b.gone || ms.state !== 'open') fail('InvalidStateError', 'The source is not open');
    if (b.removing) fail('InvalidStateError', 'Something is being removed');
    if (b.updating) stopUpdate(b);
    resetParser(b);
    b.from = 0; b.to = Infinity;
  }
  changeType(type) {
    if (arguments.length < 1) few(1, arguments.length);
    const b = SB(this), t = str(type);
    if (t === '') throw new TypeError('The type is empty');
    calm(b);
    if (!goodType(t)) fail('NotSupportedError', `'${t}' cannot be played`);
    reopen(b.ms);
    resetParser(b);
    b.feeds.push(b.feed = hMedia('feed', t));
    b.type = t; b.changed = true;
    b.counts = /^audio\/(?:mpeg|aac)/i.test(asciiTrim(t));
    if (b.counts) { b.mode = 'sequence'; b.groupStart = b.groupEnd; }
  }
  remove(start, end) {
    if (arguments.length < 2) few(2, arguments.length);
    const b = SB(this), a = plainNumber(start), z = +end;
    calm(b);
    if (b.ms.duration !== b.ms.duration || a < 0 || a > b.ms.duration || z <= a || z !== z) throw new TypeError('There is no such part');
    reopen(b.ms);
    b.updating = b.removing = true;
    const n = ++b.turn;
    told(b, 'updatestart');
    addTimer(() => {
      if (b.turn !== n) return;
      cutFrames(b, a, z);
      b.updating = b.removing = false;
      told(b, 'update'); told(b, 'updateend');
      sourceMoved(b.ms);
    }, 0, false, []);
  }
}
handlerAccessors(SourceBuffer.prototype, ['updatestart', 'update', 'updateend', 'error', 'abort']);
idl(SourceBuffer);
const SB = (o) => { const s = S(o); if (!s.sourceBuffer) throw new TypeError('Illegal invocation'); return s; };
const bufferArg = (v) => { if (typeof v !== 'object' || v === null || !branded(v) || !S(v).sourceBuffer) throw new TypeError('not a SourceBuffer'); return S(v); };
const bytesOf = (v) => { if (ArrayBuffer.isView(v)) return v.buffer.detached ? new Uint8Array(0) : new Uint8Array(v.buffer, v.byteOffset, v.byteLength); if (v instanceof ArrayBuffer) return v.detached ? new Uint8Array(0) : new Uint8Array(v); throw new TypeError('not bytes'); };
const calm = (b) => { if (b.gone) fail('InvalidStateError', 'It was taken out of its source'); if (b.updating) fail('InvalidStateError', 'It is still working'); };
function newBuffer(ms, type) {
  const feed = hMedia('feed', type), counts = /^audio\/(?:mpeg|aac)/i.test(asciiTrim(type));
  makingBuffer = {
    sourceBuffer: true, ms, type, feed, feeds: [feed], counts, mode: counts ? 'sequence' : 'segments', offset: 0, from: 0, to: Infinity, updating: false, removing: false, gone: false, turn: 0,
    half: false, parts: new Map(), begun: false, groupStart: null, groupEnd: 0, bytes: 0, live: false, changed: false, seen: null, sounds: null, pictures: null, texts: null,
  };
  const b = S(new SourceBuffer());
  b.sounds = newTrackList('audio', b); b.pictures = newTrackList('video', b);
  makingList = { tracks: [] };
  const t = new TextTrackList();
  b.texts = brand(new Proxy(t, trackListHandler), S(t)); S(t).self = b.texts;
  return b;
}
function reopen(ms) { if (ms.state === 'ended') { ms.state = 'open'; told(ms, 'sourceopen'); forgetSeen(ms); } }
const forgetSeen = (ms) => { for (const b of ms.all) b.seen = null; };
function stopUpdate(b) { b.turn++; b.updating = b.removing = false; told(b, 'abort'); told(b, 'updateend'); }
function resetParser(b) {
  hMedia('piece off', b.feed);
  b.half = false;
  for (const p of b.parts.values()) { p.lastD = null; p.lastLong = 0; p.high = null; p.needs = true; }
  if (b.mode === 'sequence') b.groupStart = b.groupEnd;
}
function dropTracks(b, m) {
  for (const l of [b.sounds, b.pictures]) for (const t of S(l).list.slice()) {
    dropAv(l, t);
    if (m) { dropAv(m[t.what], t); const { [t.what]: list } = m; if (list && t.on) addTimer(() => dispatch(S(list), list, makeEvent(Event, 'change')), 0, false, []); }
    t.buffer = null;
  }
}
function dropBuffer(ms, b) {
  dropTracks(b, ms.m);
  if (b.live) { b.live = false; told(S(ms.active), 'removesourcebuffer'); }
  ms.all.splice(ms.all.indexOf(b), 1);
  b.gone = true;
  for (const f of b.feeds) hMedia('feed off', f);
  told(S(ms.buffers), 'removesourcebuffer');
  sourceMoved(ms);
}
/** Bytes that are already behind what is watched can go; else the film is full. */
function makeRoom(b, more) {
  const full = S(b.pictures).list.length || /^video/i.test(b.type) ? FULL_VIDEO : FULL_SOUND;
  if (b.bytes + more <= full) return;
  const { m } = b.ms, at = m ? mediaAt(m) : 0, l = bufferedOf(b), begin = l[0]?.[0] ?? 0, whole = l.reduce((a, [x, y]) => a + y - x, 0);
  if (at - 10 > begin && whole > 0) { const before = b.bytes; cutFrames(b, begin, at - 10); b.bytes = before * bufferedOf(b).reduce((a, [x, y]) => a + y - x, 0) / whole; }
  if (b.bytes + more > full) throw win.QuotaExceededError ? new win.QuotaExceededError('The film is full: remove what was seen') : new DOMException('The film is full', 'QuotaExceededError');
}

/** "Segment parser loop", for one piece. */
function append(b, bytes, n) {
  const { ms } = b, out = bytes.length ? hMedia('piece', b.feed, bytes.buffer, b.offset) : [true, b.half, b.counts];
  b.bytes += bytes.length;
  b.half = out[1];
  let ok = out[0];
  let some = [];
  const run = () => {
    // (Counted moments begin with the one seen first.)
    b.base = Math.min(...some.map(([f]) => f[0]));
    if (some.length === 1) frames(b, some[0][1], some[0][0]); else if (some.length) {
      // Sound and picture as they are decoded, one after another.
      const l = some.flatMap(([f, p]) => { const r = []; for (let i = 0; i < f.length; i += 4) r.push([p, f[i], f[i + 1], f[i + 2], f[i + 3]]); return r; }).sort((x, y) => x[2] - y[2]);
      for (let i = 0; i < l.length; ) { let j = i + 1; while (j < l.length && l[j][0] === l[i][0]) j++; frames(b, l[i][0], l.slice(i, j).flatMap(([, ...v]) => v)); i = j; }
    }
    some = [];
  };
  for (const x of out.slice(3)) {
    if (Array.isArray(x[1])) { run(); if (!beginning(b, x)) { ok = false; break; } } else {
      const p = b.parts.get(x[0]);
      if (b.begun && p) some.push([new Float64Array(x[1].buffer ?? x[1]), p]);
    }
  }
  run();
  forgetSeen(ms);
  if (!ok) {
    // "Append error".
    resetParser(b);
    b.updating = false;
    told(b, 'error'); told(b, 'updateend');
    endStream(ms, 'decode');
    return;
  }
  if (b.parts.size) { const high = Math.max(...[...b.parts.values()].map((p) => p.frames.length ? p.frames.at(-1)[END] : 0)); if (high > ms.duration) newDuration(ms, high); }
  sourceMoved(ms);
  if (b.turn !== n) return;
  b.updating = false;
  told(b, 'update'); told(b, 'updateend');
}
/** "Initialization segment received". */
function beginning(b, [duration, l]) {
  const { ms } = b, { m } = ms, tracks = l.filter((t) => t[1] === 'v' || t[1] === 'a');
  if (tracks.length === 0) return false;
  if (ms.duration !== ms.duration) newDuration(ms, duration > 0 ? duration : Infinity);
  const said = /codecs="?([^"]*)/i.exec(b.type)?.[1].toLowerCase() ?? '';
  if (!b.begun && said !== '' && !tracks.every((t) => t[2] === '' || said.includes(CODECS[t[2]] ?? t[2].slice(0, 4)) || (t[2] === 'encv' || t[2] === 'enca'))) return false;
  if (b.begun) {
    const old = [...b.parts.values()];
    if (old.length !== tracks.length || !['v', 'a'].every((k) => old.filter((p) => p.kind === k).length === tracks.filter((t) => t[1] === k).length)) return false;
    // (One track of each kind can have another number now.)
    if (new Set(old.map((p) => p.kind)).size === old.length) b.parts = new Map(tracks.map((t) => [t[0], old.find((p) => p.kind === t[1])]));
    else if (!tracks.every((t) => b.parts.has(t[0]))) return false;
  } else {
    let live = false;
    for (const t of tracks) {
      b.parts.set(t[0], { kind: t[1], frames: [], lastD: null, lastLong: 0, high: null, needs: true, size: null, ranges: null });
      const what = t[1] === 'a' ? 'audio' : 'video', own = what === 'audio' ? b.sounds : b.pictures;
      const others = m ? S(avList(m, what)).list : S(own).list, on = !others.some((x) => x.on);
      const track = newAv(what, { name: `${++avNumber}`, kind: 'main', language: t[3], on, buffer: b });
      live ||= on;
      addAv(own, track);
      if (m) addAv(avList(m, what), track);
    }
    b.begun = true;
    if (live && !b.live) { b.live = true; told(S(ms.active), 'addsourcebuffer'); }
  }
  b.changed = false;
  for (const p of b.parts.values()) { p.needs = true; if (p.kind === 'v') { const t = tracks.find((x) => x[1] === 'v'); p.size = [t[4], t[5]]; } }
  const v = tracks.find((t) => t[1] === 'v');
  if (v && m && m.s.local === 'video' && m.ready === 0) { m.w = v[4]; m.h = v[5]; }
  if (v) m && (m.shows = true);
  return true;
}
const CODECS = { vp8: 'vp8', vp9: 'vp', av1: 'av01', 'vorbis': 'vorbis', opus: 'opus', hev1: 'h', hvc1: 'h', avc1: 'avc', avc3: 'avc', mp4a: 'mp4a' };

/** "Coded frame processing". `l`: four numbers for each frame. */
function frames(b, p, l) {
  const all = [...b.parts.values()];
  for (let i = 0; i < l.length; i += 4) {
    const long = l[i + 2], key = l[i + 3] === 1;
    let a, d;
    for (;;) {
      if (b.mode === 'sequence' && b.groupStart !== null) { b.offset = b.groupStart - (b.base ?? l[i]); b.groupEnd = b.groupStart; for (const x of all) x.needs = true; b.groupStart = null; }
      b.base = null;
      a = l[i] + b.offset; d = l[i + 1] + b.offset;
      if (p.lastD === null || (d >= p.lastD - EPS && d - p.lastD <= 2 * Math.max(p.lastLong, 0.05) + EPS)) break;
      if (b.mode === 'segments') b.groupEnd = a; else b.groupStart = b.groupEnd;
      for (const x of all) { x.lastD = null; x.lastLong = 0; x.high = null; x.needs = true; }
      if (b.mode !== 'sequence') break;
    }
    const e = a + long;
    p.lastD = d; p.lastLong = long;
    if (a < b.from - EPS || e > b.to + EPS) {
      // Sound can be cut at the window's edges; a picture cannot.
      if (p.kind !== 'a' || e <= b.from || a >= b.to) { p.needs = true; p.lastD = null; continue; }
    }
    if (p.needs) { if (!key) continue; p.needs = false; p.group = (p.group ?? 0) + 1; }
    place(p, [Math.max(a, b.from), Math.min(e, b.to), d, key, p.size, p.group, ++frameNumber]);
    p.high = p.high === null ? e : Math.max(p.high, e);
    b.groupEnd = Math.max(b.groupEnd, e);
    if (b.counts) b.offset = e - (l[i + 4] ?? e - b.offset);
  }
  if (b.counts) b.offset = b.groupEnd;
}
/** The place of a moment in frames kept in the order they are seen. */
function placeAt(l, t) { let a = 0, z = l.length; while (a < z) { const i = (a + z) >> 1; if (l[i][PTS] < t) a = i + 1; else z = i; } return a; }
let frameNumber = 0;
function place(p, f) {
  const l = p.frames;
  if (l.length === 0 || l.at(-1)[PTS] < f[PTS] - EPS) {
    if (l.length && p.high === null && l.at(-1)[END] > f[PTS] + EPS) { l.at(-1)[END] = f[PTS]; p.ranges = null; }
    if (p.ranges) {
      const r = p.ranges.at(-1);
      if (r && f[PTS] <= r[1] + Math.max(l.at(-1)[END] - l.at(-1)[PTS], 0.04) + EPS) r[1] = Math.max(r[1], f[END]); else p.ranges.push([f[PTS], f[END]]);
    }
    l.push(f);
    return;
  }
  p.ranges = null;
  // What was there before in its place goes, with the pictures that were made from it.
  const from = p.high !== null && p.high <= f[PTS] + EPS ? p.high : f[PTS];
  const i = placeAt(l, from - EPS), j = placeAt(l, f[END] - EPS);
  if (i < j) cutAt(p, i, j, p.group);
  p.frames.splice(placeAt(p.frames, f[PTS]), 0, f);
}
function cutAt(p, i, j, group) {
  p.ranges = null;
  const l = p.frames, gone = l.splice(i, j - i);
  if (p.kind !== 'v') return;
  // Pictures made from one that is gone: all those decoded after it, until one that stands by itself.
  const one = gone.reduce((a, x) => x[DTS] < a[DTS] || (x[DTS] === a[DTS] && x[6] < a[6]) ? x : a), last = one[DTS], after = (x) => x[DTS] > last || (x[DTS] === last && x[6] > one[6]);
  let next = Infinity;
  for (const x of l) if (x[KEY] && after(x) && x[DTS] < next) next = x[DTS];
  if (l.some((x) => !x[KEY] && after(x) && x[DTS] < next)) p.frames = l.filter((x) => !after(x) || x[DTS] >= next || x[5] === group);
}
function cutFrames(b, a, z) {
  for (const p of b.parts.values()) {
    const next = p.frames.find((x) => x[KEY] && x[PTS] >= z - EPS), to = next ? next[PTS] : b.ms.duration >= 0 ? Math.max(b.ms.duration, z) + 1 : Infinity;
    const i = placeAt(p.frames, a - EPS), j = placeAt(p.frames, to - EPS);
    if (i < j) cutAt(p, i, j);
  }
  for (const f of b.feeds) hMedia('feed cut', f, a, z);
  forgetSeen(b.ms);
}
/** What a track has, as ranges; tiny holes between frames do not count. */
function rangesOf(p) {
  if (p.ranges) return p.ranges.map((x) => [...x]);
  const out = [];
  let end = -1, d = 0;
  for (const f of p.frames) {
    if (out.length && f[PTS] <= end + Math.max(d, 0.04) + EPS) end = Math.max(end, f[END]); else { if (out.length) out.at(-1)[1] = end; out.push([f[PTS], f[END]]); end = f[END]; }
    d = f[END] - f[PTS];
  }
  if (out.length) out.at(-1)[1] = end;
  p.ranges = out;
  return out.map((x) => [...x]);
}
const both = (a, b) => { const out = []; for (const [x, y] of a) for (const [u, v] of b) { const s = Math.max(x, u), e = Math.min(y, v); if (s < e) out.push([s, e]); } return out; };
function together(lists, ended) {
  if (lists.length === 0) return [];
  const high = Math.max(...lists.map((l) => l.at(-1)?.[1] ?? 0));
  if (ended) lists = lists.map((l) => l.length ? [...l.slice(0, -1), [l.at(-1)[0], high]] : l);
  return lists.reduce(both);
}
const bufferedOf = (b) => together([...b.parts.values()].map(rangesOf), b.ms.state === 'ended');
const bufferedAll = (ms) => together(ms.all.filter((b) => b.live).map((b) => (b.seen ??= timeRanges(bufferedOf(b)), S(b.seen).ranges)), ms.state === 'ended');

/** "Duration change". */
function newDuration(ms, n) {
  if (n === ms.duration) return;
  const high = Math.max(0, ...ms.all.flatMap((b) => [...b.parts.values()].map((p) => p.frames.at(-1)?.[PTS] ?? 0))), end = Math.max(0, ...ms.all.flatMap((b) => [...b.parts.values()].map((p) => p.frames.at(-1)?.[END] ?? 0)));
  if (n < high) fail('InvalidStateError', 'There are frames after it: remove them first');
  ms.duration = Math.max(n, end);
  const { m } = ms;
  if (!m) return;
  const at = mediaAt(m);
  m.duration = ms.duration;
  mediaEvent(m, 'durationchange');
  if (at > m.duration) seekTo(m, m.duration); else mediaTurn(m, at);
}
function endStream(ms, error) {
  ms.state = 'ended';
  told(ms, 'sourceended');
  const { m } = ms;
  forgetSeen(ms);
  if (error === '') {
    const end = Math.max(0, ...ms.all.flatMap((b) => [...b.parts.values()].map((p) => p.frames.at(-1)?.[END] ?? 0)));
    if (end !== ms.duration) newDuration(ms, end);
    sourceMoved(ms);
  } else if (m) {
    if (m.ready === 0) m.broken?.(); else {
      m.error = mediaError(error === 'network' ? 2 : 3, 'The film could not be brought whole');
      m.network = MEDIA_IDLE;
      mediaTurn(m);
      mediaEvent(m, 'error');
    }
  }
}
/** The picture may have another size from here on. */
function sizeNow(ms, at) {
  const { m } = ms;
  for (const b of ms.all) for (const p of b.parts.values()) if (p.kind === 'v' && b.live && p.frames.length && m.s.local === 'video') {
    const z = p.frames[Math.max(0, placeAt(p.frames, at + EPS) - 1)][4];
    if (z && (z[0] !== m.w || z[1] !== m.h)) { [m.w, m.h] = z; mediaEvent(m, 'resize'); }
  }
}
/** "SourceBuffer monitoring": what the element can do with what it has now. */
function sourceMoved(ms) {
  const { m } = ms;
  if (!m || m.error) return;
  if (m.ready === 0) {
    if (ms.all.length === 0 || !ms.all.every((b) => b.begun)) return;
    hMedia('feeds', m.s.id, ...ms.all.flatMap((b) => b.feeds));
    m.ready = 1;
    mediaEvent(m, 'loadedmetadata');
    if (m.w > 0) mediaEvent(m, 'resize');
    if (m.start > 0) seekTo(m, m.start); else mediaTurn(m, 0);
  }
  const l = bufferedAll(ms), at = mediaAt(m);
  sizeNow(ms, at);
  const here = l.find(([a, z]) => at >= a - 0.1 && (at < z - EPS || (z >= ms.duration - 0.001 && at <= z + 0.001)));
  m.limit = here ? here[1] : at;
  if (m.awaits && here) { const f = m.awaits; m.awaits = null; f(); return; }
  if (m.seeking) return;
  // (Enough = until its end, or for the next moments.)
  const ready = !here ? 1 : here[1] - at > 0.15 || here[1] >= ms.duration - 0.001 ? (m.ready === 3 || here[1] - at > 1 || here[1] >= ms.duration - 0.001 || ms.state === 'ended' ? 4 : 3) : 2;
  const before = m.ready;
  if (ready === before) { mediaTurn(m, at); return; }
  if (ready < 3 && before >= 3) {
    mediaTurn(m, at);
    m.ready = ready;
    mediaTurn(m, at);
    if (!m.paused) { mediaEvent(m, 'timeupdate'); mediaEvent(m, 'waiting'); }
    return;
  }
  m.ready = ready;
  if (before < 2 && ready >= 2 && !m.first) { m.first = true; mediaEvent(m, 'loadeddata'); }
  if (before < 3 && ready >= 3) { mediaEvent(m, 'canplay'); if (!m.paused) playingNow(m); }
  if (ready === 4) {
    mediaEvent(m, 'canplaythrough');
    if (m.autoplaying && m.paused && hAttr(m.s.id, 'autoplay') !== null && mayPlay(m)) { m.paused = false; tellOpen(m.s); mediaEvent(m, 'play'); playingNow(m); }
  }
  mediaTurn(m, at);
}
/** The element begins with this source, or leaves it. */
Object.assign(X, {
  attachSource(m, ms, failed) {
    if (ms.state !== 'closed' || ms.m) { failed(); return; }
    ms.m = m; m.ms = ms; m.limit = 0; m.first = false; m.awaits = null;
    m.broken = failed;
    ms.state = 'open';
    ms.duration = NaN;
    unholdMedia(m);
    told(ms, 'sourceopen');
  },
  leaveSource(m) {
    const { ms } = m;
    m.ms = null; m.limit = null; m.awaits = null;
    ms.m = null; ms.state = 'closed'; ms.duration = NaN;
    const had = ms.all.slice(), live = had.some((b) => b.live);
    for (const b of had) {
      dropTracks(b, m);
      if (b.updating) { b.turn++; b.updating = b.removing = false; } b.live = false; b.gone = true; for (const f of b.feeds) hMedia('feed off', f); }
    ms.all = [];
    if (live) told(S(ms.active), 'removesourcebuffer');
    if (had.length) told(S(ms.buffers), 'removesourcebuffer');
    told(ms, 'sourceclose');
  },
  sourceMoved, sizeNow, sourceBuffered: bufferedAll,
  /** A buffer none of whose tracks is chosen does not count. */
  liveChanged(b) {
    const on = [b.sounds, b.pictures].some((l) => S(l).list.some((t) => t.on));
    if (on === b.live) return;
    b.live = on;
    told(S(b.ms.active), on ? 'addsourcebuffer' : 'removesourcebuffer');
    sourceMoved(b.ms);
  },
});
});

// ---- the sounds and pictures of a film, one of which can be chosen (HTML 4.8.11.10)

let avNumber = 0, makingAv = null;
class AudioTrack {
  constructor() { illegal(); }
  get id() { return S(this).name; } get kind() { return S(this).kind; } get label() { return S(this).label; } get language() { return S(this).language; }
  get enabled() { return S(this).on; } set enabled(v) { const s = S(this); if (s.on !== !!v) { s.on = !!v; avChanged(s); } }
  get sourceBuffer() { return S(this).buffer?.self ?? null; }
}
idl(AudioTrack);
class VideoTrack {
  constructor() { illegal(); }
  get id() { return S(this).name; } get kind() { return S(this).kind; } get label() { return S(this).label; } get language() { return S(this).language; }
  get selected() { return S(this).on; } set selected(v) { const s = S(this); if (s.on !== !!v) { if (v) for (const l of s.lists) for (const x of S(l).list) x.on = false; s.on = !!v; avChanged(s); } }
  get sourceBuffer() { return S(this).buffer?.self ?? null; }
}
idl(VideoTrack);
function newAv(what, state) { const o = oCreate((what === 'audio' ? AudioTrack : VideoTrack).prototype), s = { what, label: '', kind: '', language: '', on: false, buffer: null, lists: [], ...state, self: o }; brand(o, s); return s; }
const avChanged = (s) => { if (s.buffer && !s.buffer.gone) X.liveChanged(s.buffer); for (const l of s.lists) addTimer(() => dispatch(S(l), l, makeEvent(Event, 'change')), 0, false, []); };
const avHandler = listHandler({ items: (s) => s.list.map((t) => t.self) });
const avMembers = { get length() { return S(this).list.length; }, getTrackById(id) { if (arguments.length < 1) few(1, arguments.length); const t = str(id); return S(this).list.find((x) => x.name === t)?.self ?? null; } };
class AudioTrackList extends EventTarget { constructor() { if (makingAv === null) illegal(); super(); Object.assign(S(this), makingAv); makingAv = null; } }
class VideoTrackList extends EventTarget { constructor() { if (makingAv === null) illegal(); super(); Object.assign(S(this), makingAv); makingAv = null; } get selectedIndex() { return S(this).list.findIndex((t) => t.on); } }
for (const C of [AudioTrackList, VideoTrackList]) { mixin([C], avMembers); handlerAccessors(C.prototype, ['change', 'addtrack', 'removetrack']); oDefine(C.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true }); }
idl(AudioTrackList); idl(VideoTrackList);
function newTrackList(what) { makingAv = { list: [] }; const t = what === 'audio' ? new AudioTrackList() : new VideoTrackList(), p = brand(new Proxy(t, avHandler), S(t)); S(t).self = p; return p; }
const avList = (m, what) => (m[what] ??= newTrackList(what));
function addAv(l, t) { S(l).list.push(t); t.lists.push(l); const { self } = t; addTimer(() => dispatch(S(l), l, makeEvent(TrackEvent, 'addtrack', { track: self })), 0, false, []); }
function dropAv(l, t) { if (!l) return; const { list } = S(l), i = list.indexOf(t); if (i < 0) return; list.splice(i, 1); const { self } = t; addTimer(() => dispatch(S(l), l, makeEvent(TrackEvent, 'removetrack', { track: self })), 0, false, []); }
mixin([HTMLMediaElement], { get audioTracks() { return avList(V_(this), 'audio'); }, get videoTracks() { return avList(V_(this), 'video'); } });
