// Text read aloud (Web Speech API, the part for synthesis). The voices are those of the page engine (`Pagina::voices`); where it has none,
// `getVoices()` is empty and whoever asks for reading hears that it cannot be done.

class SpeechSynthesisVoice { constructor() { illegal(); } get voiceURI() { return S(this).uri; } get name() { return S(this).name; } get lang() { return S(this).lang; } get localService() { S(this); return true; } get default() { return S(this).first; } }
idl(SpeechSynthesisVoice);
class SpeechSynthesisUtterance extends EventTarget {
  constructor(text = undefined) { super(); Object.assign(S(this), { self: this, text: text === undefined ? '' : str(text), lang: '', voice: null, volume: 1, rate: 1, pitch: 1 }); }
  get text() { return S(this).text; } set text(v) { S(this).text = str(v); }
  get lang() { return S(this).lang; } set lang(v) { S(this).lang = str(v); }
  get voice() { return S(this).voice; } set voice(v) { if (v !== null && v !== undefined && !(v instanceof SpeechSynthesisVoice)) throw new TypeError('not a SpeechSynthesisVoice'); S(this).voice = v ?? null; }
  get volume() { return S(this).volume; } set volume(v) { S(this).volume = Math.min(1, Math.max(0, CONVERT.double(v))); }
  get rate() { return S(this).rate; } set rate(v) { S(this).rate = Math.min(10, Math.max(0.1, CONVERT.double(v))); }
  get pitch() { return S(this).pitch; } set pitch(v) { S(this).pitch = Math.min(2, Math.max(0, CONVERT.double(v))); }
}
idl(SpeechSynthesisUtterance);
handlerAccessors(SpeechSynthesisUtterance.prototype, ['start', 'end', 'error', 'pause', 'resume', 'mark', 'boundary']);
CONVERT.utterance = (v) => { if (!(v instanceof SpeechSynthesisUtterance)) throw new TypeError('not a SpeechSynthesisUtterance'); return v; };
CONVERT.speechError = (v) => oneOf(v, ['canceled', 'interrupted', 'audio-busy', 'audio-hardware', 'network', 'synthesis-unavailable', 'synthesis-failed', 'language-unavailable', 'voice-unavailable', 'text-too-long', 'invalid-argument', 'not-allowed'], 'error');
const SpeechSynthesisEvent = eventClass('SpeechSynthesisEvent', Event, [['utterance', 'utterance', null], ['charIndex', 'ulong', 0], ['charLength', 'ulong', 0], ['elapsedTime', 'double', 0], ['name', 'str', '']], {}, { required: ['utterance'] });
eventClass('SpeechSynthesisErrorEvent', SpeechSynthesisEvent, [['error', 'speechError', '']], {}, { required: ['utterance', 'error'] });
class SpeechSynthesis extends EventTarget {
  constructor() { illegal(); }
  get pending() { S(this); return (X.saying ?? []).some((x) => x.w === win && !x.now); }
  get speaking() { S(this); return (X.saying ?? []).some((x) => x.w === win); }
  get paused() { return S(this).paused; }
  getVoices() { return voicesNow().slice(); }
  speak(utterance) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), u = CONVERT.utterance(utterance), x = { w: win, u: S(u), now: false, began: 0 };
    // (A page does not begin to speak by itself, before the user has done something in it.)
    if (!S(win).pressed && !X.everByUser) { said(x, 'error', { error: 'not-allowed' }); return; }
    (X.saying ??= []).push(x);
    if (!s.paused) sayNext();
  }
  cancel() {
    S(this);
    const gone = (X.saying ?? []).filter((x) => x.w === win);
    if (gone.length === 0) return;
    X.saying = X.saying.filter((x) => x.w !== win);
    if (gone.some((x) => x.now)) hFull('hush', 'cancel');
    for (const x of gone) said(x, 'error', { error: x.now ? 'interrupted' : 'canceled' });
    sayNext();
  }
  // (While something is read the state changes together with the event.)
  pause() { const s = S(this); if (s.paused) return; const x = X.saying?.find((o) => o.now && o.w === win); if (!x) { s.paused = true; return; } hFull('hush', 'pause'); said(x, 'pause', {}, () => { s.paused = true; }); }
  resume() { const s = S(this); if (!s.paused) return; const x = X.saying?.find((o) => o.now && o.w === win); if (!x) { s.paused = false; sayNext(); return; } hFull('hush', 'resume'); said(x, 'resume', {}, () => { s.paused = false; }); }
}
idl(SpeechSynthesis);
handlerAccessors(SpeechSynthesis.prototype, ['voiceschanged']);
/** The same objects as long as the voices are the same. */
function voicesNow() {
  const told = hFull('voices') ?? '', w = S(win);
  if (w.voices?.told !== told) w.voices = { told, list: told === '' ? [] : told.split('\n').map((l, i) => { const [uri, name, lang] = l.split('\t'); return brand(oCreate(SpeechSynthesisVoice.prototype), { uri, name, lang, first: i === 0 }); }) };
  return w.voices.list;
}
const said = (x, type, extra = {}, before = null) => addTimer(() => { before?.(); if (!S(x.w).dead) dispatch(x.u, x.u.self, makeEvent(win[type === 'error' ? 'SpeechSynthesisErrorEvent' : 'SpeechSynthesisEvent'], type, { utterance: x.u.self, elapsedTime: x.began ? (hNow() - x.began) / 1000 : 0, ...extra })); }, 0, false, []);
function sayNext() {
  if (X.saying === undefined || X.saying.some((x) => x.now)) return;
  const x = X.saying.find((o) => !S(S(o.w).speech)?.paused);
  if (x === undefined) return;
  if (x.w !== win) { S(x.w).api.sayNext(); return; }
  const { u } = x, lang = u.lang || u.voice?.lang || document.documentElement?.lang || win.navigator.language, all = voicesNow(), voice = u.voice ?? all.find((v) => lower(v.lang) === lower(lang)) ?? all.find((v) => lower(v.lang).split('-')[0] === lower(lang).split('-')[0]) ?? all[0];
  x.now = true; x.id = X.sayId = (X.sayId ?? 0) + 1; x.began = hNow();
  if (u.text !== '' && (voice === undefined || hFull('say', x.id, u.text, lang, voice.voiceURI, u.rate, u.pitch, u.volume) !== true)) { X.saying.splice(X.saying.indexOf(x), 1); said(x, 'error', { error: 'synthesis-unavailable' }); sayNext(); return; }
  if (u.text === '') { said(x, 'start'); sayEnds(x, 'end'); }
}
S(win).api.sayNext = sayNext;
S(win).api.sayTold = (x, type, i, n) => said(x, type, { charIndex: i, charLength: n, ...(type === 'boundary' ? { name: 'word' } : type === 'error' ? { error: 'synthesis-failed' } : {}) });
function sayEnds(x, type) { S(x.w).api.sayTold(x, type, 0, 0); X.saying.splice(X.saying.indexOf(x), 1); sayNext(); }
if (!frame) {
  hOn('said', (id, type, i, n) => { const x = X.saying?.find((o) => o.id === id); if (x === undefined) return; if (type === 'end' || type === 'error') sayEnds(x, type); else S(x.w).api.sayTold(x, type, i, n); });
  hOn('voicesChanged', () => { for (const w of [...X.windows]) if (!S(w).dead && !S(w).worker && S(w).speech) S(w).api.fireAt(S(w).speech, 'voiceschanged'); });
}
S(win).api.fireAt = (o, type) => dispatch(S(o), o, makeEvent(Event, type, {}));
S(win).speech = brand(oCreate(SpeechSynthesis.prototype), { listeners: null, paused: false });
S(S(win).speech).self = S(win).speech;
oDefine(win, 'speechSynthesis', { get: () => S(win).speech, enumerable: true, configurable: true });

// ---- small things that all the other browsers have

/** Where a film or a sound is heard: here only where the user hears everything (the other places are not told to pages). */
member(HTMLMediaElement, {
  get sinkId() { E(this); return ''; },
  async setSinkId(sinkId) { if (arguments.length < 1) few(1, arguments.length); E(this); if (str(sinkId) !== '' && str(sinkId) !== 'default') fail('NotFoundError', 'There is no such place to hear it'); },
  get mediaKeys() { E(this); return null; },
  // (Locked films are not opened here: `requestMediaKeySystemAccess` says no, so nobody can have keys to give.)
  async setMediaKeys(mediaKeys) { if (arguments.length < 1) few(1, arguments.length); E(this); if (mediaKeys !== null) throw new TypeError('not a MediaKeys'); },
});
// ---- MediaRecorder (MediaStream Recording): the pictures of canvases written as VP8 and the sound of Web Audio as
// Opus, in WebM (cyber_media). Sound tracks the page cannot hear (an element's sound is the host's) are written as silence.
const REC_KNOWN_NOT = /^(vorbis|vp9|vp09|av1|av01|avc1|avc3|hvc1|hev1|mp4a|pcm|flac|h264|h265|theora|aac|mp3)(\.|$)/;
/** null = not a type written here; else { type, kind: 'video' | 'audio', codecs (null = any), unknown: a codec not known yet }. */
function recordType(type) {
  const t = `${type}`.trim();
  if (t === '') return { type: '', kind: '', codecs: null, unknown: false };
  const parts = t.split(';'), kind = lower(parts[0].trim());
  if (kind !== 'video/webm' && kind !== 'audio/webm') return null;
  let codecs = null;
  for (const p of parts.slice(1)) {
    const i = p.indexOf('=');
    if (i < 0) { if (p.trim() === '') continue; return null; }
    let v = p.slice(i + 1).trim();
    if (v.length >= 2 && v[0] === '"' && v[v.length - 1] === '"') v = v.slice(1, -1);
    if (lower(p.slice(0, i).trim()) === 'codecs') codecs = v.split(',').map((c) => lower(c.trim()));
  }
  if (codecs !== null && codecs.length === 0) return null;
  let unknown = false;
  for (const c of codecs ?? []) {
    const vp8 = c === 'vp8' || c.startsWith('vp8.');
    if (vp8 && kind === 'video/webm') continue;
    if (c === 'opus') continue;
    if (vp8 || REC_KNOWN_NOT.test(c) || c === '') return null;
    unknown = true; // (said asynchronously, when recording starts)
  }
  return { type: t, kind: kind.slice(0, 5), codecs, unknown };
}
class BlobEvent extends Event {
  constructor(type, init) {
    if (arguments.length < 2) few(2, arguments.length);
    const d = dict(init);
    if (d.data === undefined || typeof d.data !== 'object' || d.data === null || !branded(d.data) || !S(d.data).blob) throw new TypeError('BlobEventInit needs a Blob as data');
    super(type, init);
    S(this).data = d.data; S(this).timecode = d.timecode === undefined ? NaN : +d.timecode;
  }
  get data() { return S(this).data; } get timecode() { return S(this).timecode; }
}
idl(BlobEvent);
const Rec_ = (o) => { const s = typeof o === 'object' && o !== null && branded(o) ? S(o) : null; if (!s?.recorder) throw new TypeError('Illegal invocation'); return s; };
const recFire = (r, type) => dispatch(S(r), r, makeEvent(Event, type, {}));
/** What was gathered since the last time, as a Blob event (the file's start the first time). */
function recFlush(r, upto = Infinity) {
  const s = Rec_(r), parts = [];
  // (The file starts with the first frame, once the size of the picture is known.)
  const frames = s.started || s.frames.slice(0, upto).some((f) => !f.audio || !s.recVideo) ? s.frames.splice(0, upto) : [];
  if (!s.started && frames.length) {
    const v = frames.find((f) => !f.audio);
    parts.push(new Uint8Array(hMedia('webm', v ? v.w : 0, v ? v.h : 0, s.recAudio ? s.channels : 0))); s.started = true;
  }
  if (frames.length) {
    frames.sort((a, b) => a.t - b.t);
    const idx = new Float64Array(frames.length * 4), data = new Uint8Array(frames.reduce((n, f) => n + f.bytes.length, 0));
    let at = 0;
    frames.forEach((f, i) => { idx[i * 4] = f.t; idx[i * 4 + 1] = f.key ? 1 : 0; idx[i * 4 + 2] = f.bytes.length; idx[i * 4 + 3] = f.audio && s.recVideo ? 2 : 1; data.set(f.bytes, at); at += f.bytes.length; });
    parts.push(new Uint8Array(hMedia('webm cluster', idx.buffer, data.buffer)));
  }
  const all = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) { all.set(p, at); at += p.length; }
  const blob = brand(oCreate(Blob.prototype), { blob: true, bytes: all, type: s.mimeType });
  dispatch(s, r, makeEvent(BlobEvent, 'dataavailable', { data: blob, timecode: s.began + s.sent }));
  s.sent = hNow() - s.began;
}
/** The sound heard since the last time, as Opus packets (20 ms each); `last` = the recording ends. */
function recSound(s, last = false) {
  if (!s.recAudio) return;
  const a = s.sound, ch = s.channels;
  let got = [];
  const c = a.from?.c;
  if (c !== undefined) {
    const heard = c.state === 'closed' ? null : hSound(c.cid, 'tapped', a.from.n);
    // (A track captured from an element that plays a stream: only while all on the way play, part 337.)
    const on = a.gate === null || !!X.capSource(a.gate)?.on;
    if (heard !== null && heard !== undefined && s.state === 'recording' && S(a.track).enabled && on) got = hSound(0, 'opus', s.recId, c.rate, ch, s.audio, heard[0], heard[1]) ?? [];
    else if (heard && s.state === 'recording') got = hSound(0, 'opus', s.recId, c.rate, ch, s.audio, heard[0].byteLength / 4) ?? [];
  } else if (a.root) {
    // The sound captured from an element that plays a file, given while it plays (part 337). It comes a little ahead: what
    // is ahead of the recording's time waits (`held`); when none comes, silence fills the time, so that the recording lasts
    // as long as it took.
    const h = hMedia('cap tapped', a.root.s.id, s.recId);
    if (s.state === 'recording') {
      if (h && X.capSource(a.track)?.on) {
        if (a.held?.rate !== h[0]) a.held = { rate: h[0], l: new Float32Array(0), r: new Float32Array(0) };
        const join = (x, y) => { const z = new Float32Array(x.length + y.byteLength / 4); z.set(x); z.set(new Float32Array(y.buffer ?? y, y.byteOffset ?? 0, y.byteLength / 4), x.length); return z; };
        a.held.l = join(a.held.l, h[1]); a.held.r = join(a.held.r, h[2]);
      } else if (h) a.held = null;
      const time = (hNow() - s.began - s.pausedFor) / 1000, d = a.held;
      if (d) {
        const k = Math.min(d.l.length, Math.max(0, Math.round((time - a.givenS) * d.rate)));
        if (k > 0) { got = hSound(0, 'opus', s.recId, d.rate, ch, s.audio, d.l.slice(0, k).buffer, d.r.slice(0, k).buffer) ?? []; d.l = d.l.slice(k); d.r = d.r.slice(k); a.givenS += k / d.rate; }
      }
      const due = time - a.givenS, rate = d?.rate ?? 48000;
      if (due > 0.05) { const n = Math.floor(due * rate); got = got.concat(hSound(0, 'opus', s.recId, rate, ch, s.audio, n) ?? []); a.givenS += n / rate; }
    }
  } else if (s.state === 'recording') {
    // (Silence, as long as the recording has lasted.)
    const t = hNow() - s.began - s.pausedFor, due = Math.max(0, Math.floor(t * 48) - a.given);
    a.given += due;
    got = hSound(0, 'opus', s.recId, 48000, ch, s.audio, due) ?? [];
  }
  if (last) got = got.concat(hSound(0, 'opus end', s.recId) ?? []);
  for (const bytes of got) { s.frames.push({ t: a.sent * 20, key: true, bytes: new Uint8Array(bytes), audio: true }); a.sent++; }
}
/** The pictures of the stream's canvases now, if one is due (the track's frame rate, else at most 60 a second). */
function recSnap(s, last = false) {
  recSound(s);
  if (!s.recVideo) return;
  const t = hNow() - s.began - s.pausedFor;
  for (const track of s.stream.getVideoTracks()) {
    const st = S(track), el = st.canvasEl ? null : st.info?.element;
    if ((!st.canvasEl && !el) || st.state !== 'live') continue;
    const gap = el ? 1000 / 30 : st.rate > 0 ? 1000 / st.rate : 1000 / 60;
    if (s.last !== null && t - s.last < (last ? 1 : gap - 0.5)) return;
    // A key frame every 2 s, or as often as the page asked (in time or in frames).
    const key = s.lastKey === null || (s.keyCount !== undefined ? s.sinceKey + 1 >= s.keyCount : t - s.lastKey >= (s.keyTime ?? 2000));
    const f = !st.enabled ? null : el ? elementFilm(s, el, key) : canvasKit().canvasFilm(S(st.canvasEl), s.quality, s.recId, key);
    if (f !== null) {
      s.frames.push({ t: Math.max(0, Math.round(t)), ...f, audio: false }); s.last = t;
      if (f.key) { s.lastKey = t; s.sinceKey = 0; } else s.sinceKey++;
    }
    return; // (One picture track is written.)
  }
}
/** The picture of an element whose film was captured (`captureStream()`, part 335), drawn on the recording's own hidden
 * canvas and written as VP8; null while it has none. */
function elementFilm(s, m, key) {
  if (m.ready < 2 || !(m.w > 0 && m.h > 0)) return null;
  if (s.pad?.w !== m.w || s.pad.h !== m.h) { const c = new win.OffscreenCanvas(m.w, m.h); s.pad = { c, x: c.getContext('2d'), w: m.w, h: m.h }; }
  s.pad.x.drawImage(m.s.self, 0, 0);
  return canvasKit().canvasFilm(S(s.pad.c), s.quality, s.recId, key);
}
/** Is there something to give (the file begins only with a picture, when pictures are written)? */
const recHas = (s) => (s.started ? s.frames.length > 0 : s.frames.some((f) => !f.audio || !s.recVideo));
function recStop(r, error, name = 'InvalidModificationError') {
  const s = Rec_(r);
  if (s.state === 'inactive') return;
  if (s.state === 'recording' && s.stream.active) recSnap(s, true); // (what is on the canvas when it stops)
  if (s.recAudio) { const st = s.state; s.state = 'paused'; recSound(s, true); s.state = st; }
  if (s.sound?.from?.c && s.sound.from.c.state !== 'closed') hSound(s.sound.from.c.cid, 'tap', s.sound.from.n, false);
  if (s.sound?.root) hMedia('cap tap', s.sound.root.s.id, s.recId, false);
  s.state = 'inactive'; s.round++;
  canvasKit().canvasFilm(null, 0, s.recId);
  addTimer(() => { if (error) dispatch(s, r, makeEvent(win.ErrorEvent, 'error', { error: new DOMException(error, name), message: error })); recFlush(r); recFire(r, 'stop'); }, 0, false, []);
}
class MediaRecorder extends EventTarget {
  constructor(stream, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    if (typeof stream !== 'object' || stream === null || !branded(stream) || !S(stream).stream) throw new TypeError('not a MediaStream');
    if (S(win).dead) fail('NotSupportedError', 'The page of this recorder is gone');
    const d = dict(options), type = d.mimeType === undefined ? '' : str(d.mimeType);
    const bits = (v) => (v === undefined ? undefined : Math.trunc(+v) >>> 0);
    const all = bits(d.bitsPerSecond), video = bits(d.videoBitsPerSecond) ?? (all === undefined ? 2500000 : Math.max(all - 128000, 0)), audio = bits(d.audioBitsPerSecond) ?? 128000;
    const keyTime = d.videoKeyFrameIntervalDuration, keyCount = d.videoKeyFrameIntervalCount; // (every frame is a key frame here)
    if (keyTime !== undefined && keyCount !== undefined) fail('NotSupportedError', 'Give the distance between key frames in time or in frames, not both');
    const kind = recordType(type);
    if (kind === null) fail('NotSupportedError', `'${type}' cannot be written here: only WebM, with VP8 and Opus`);
    super();
    const pos = (v) => (v === undefined ? undefined : Math.max(Math.trunc(+v) >>> 0, 1));
    Object.assign(S(this), { recorder: true, recId: (X.recorders = (X.recorders ?? 0) + 1), stream, mimeType: type, kind, state: 'inactive', video, audio, round: 0, keyTime: pos(keyTime), keyCount: pos(keyCount) });
  }
  get stream() { return Rec_(this).stream; } get mimeType() { return Rec_(this).mimeType; } get state() { return Rec_(this).state; }
  get videoBitsPerSecond() { return Rec_(this).video; } get audioBitsPerSecond() { return Rec_(this).audio; } get audioBitrateMode() { Rec_(this); return 'variable'; }
  start(timeslice = undefined) {
    const s = Rec_(this), r = this;
    if (s.state !== 'inactive') fail('InvalidStateError', 'The recorder is already recording');
    if (S(win).dead) fail('NotSupportedError', 'The page of this recorder is gone');
    if (!s.stream.active) fail('NotSupportedError', 'The stream has no live track');
    for (const t of s.stream.getVideoTracks()) if (S(t).canvasEl && S(S(t).canvasEl).drawing?.tainted) fail('SecurityError', 'The canvas has pictures of another site');
    const slice = timeslice === undefined ? 0 : Math.max(Math.trunc(+timeslice) >>> 0, 0);
    // What is written: pictures when the type allows them, sound when it allows it (a type that names only
    // one of them leaves the other out).
    const k = s.kind, may = (c) => k.codecs === null || k.codecs.some((x) => x === c || x.startsWith(`${c}.`));
    const vt = s.stream.getVideoTracks().find((t) => S(t).canvasEl || S(t).info?.element), at = s.stream.getAudioTracks()[0];
    // (A canvas says when it has a new picture; an element's picture, and the sound alone, are looked at 30 times a second.)
    const byTime = vt === undefined || !S(vt).canvasEl;
    const recVideo = k.kind !== 'audio' && may('vp8') && vt !== undefined, recAudio = may('opus') && at !== undefined;
    if (s.mimeType !== '' && !k.unknown && !(k.kind !== 'audio' && may('vp8') && s.stream.getVideoTracks().length) && !recAudio) fail('NotSupportedError', `'${s.mimeType}' cannot hold the tracks of this stream`);
    // (A track captured from an element: the sound of its file, or of the stream it plays; part 337.)
    const cap = at && !S(at).info?.from && S(at).info?.element ? X.capSource(at) : null;
    const from = at ? S(at).info?.from ?? cap?.from : undefined, root = cap?.root ?? null;
    if (root) { hMedia('cap tap', root.s.id, s.recId, true); X.capTwin(root); }
    const channels = from?.node ? Math.min(2, Math.max(1, S(from.node).count ?? 2)) : 2;
    if (from?.c && from.c.state !== 'closed') hSound(from.c.cid, 'tap', from.n, true);
    const chosen = recVideo && recAudio ? 'video/webm;codecs=vp8,opus' : recVideo ? 'video/webm;codecs=vp8' : recAudio ? 'audio/webm;codecs=opus' : 'video/webm';
    // About 0.8 at 2.5 Mbit/s, lower for fewer bits, never below 0.3.
    s.quality = Math.min(0.95, Math.max(0.3, 0.55 + Math.log2(Math.max(s.video, 1) / 2500000) * 0.1 + 0.25));
    Object.assign(s, { tracks: s.stream.getTracks(), state: 'recording', began: hNow(), pausedFor: 0, pausedAt: 0, sent: 0, last: null, lastKey: null, sinceKey: 0, frames: [], started: false, recVideo, recAudio, channels, sound: { track: at, from, given: 0, sent: 0, root, gate: cap?.from ? at : null, givenS: 0, held: null } });
    const round = ++s.round;
    const took = () => {
      if (s.round !== round || s.state === 'inactive') return;
      const now = s.stream.getTracks();
      if (now.length !== s.tracks.length || now.some((t, i) => t !== s.tracks[i])) { recStop(r, 'A track was added to the stream or taken from it'); return; }
      if (!s.stream.active) { recStop(r, null); return; }
      if (s.state === 'recording') recSnap(s); else recSound(s); // (sound heard while paused is let go)
      if (byTime) addTimer(took, 1000 / 30, false, []); else (X.framesWanted ??= new Set()).add(took);
    };
    addTimer(() => {
      if (s.round !== round) return;
      if (s.mimeType === '') s.mimeType = chosen;
      if (k.unknown) { recStop(r, `'${s.mimeType}' names a codec that cannot be written here`, 'NotSupportedError'); return; }
      took(); recFire(r, 'start');
    }, 0, false, []);
    // (Tracks that end or change without a new picture are seen within a tenth of a second.)
    const watch = () => { if (s.round !== round || s.state === 'inactive') return; const now = s.stream.getTracks(); if (!s.stream.active || now.length !== s.tracks.length || now.some((t, i) => t !== s.tracks[i])) { took(); return; } addTimer(watch, 100, false, []); };
    addTimer(watch, 100, false, []);
    if (slice > 0) { const tick = () => { if (s.round !== round || s.state === 'inactive') return; if (s.state === 'recording') recFlush(r); addTimer(tick, slice, false, []); }; addTimer(tick, slice, false, []); }
    // `start(0)`: what is written goes out as it comes (looked at every 10 ms; nothing new, no event).
    else if (timeslice !== undefined) { const tick = () => { if (s.round !== round || s.state === 'inactive') return; if (s.state === 'recording' && recHas(s)) recFlush(r); addTimer(tick, 10, false, []); }; addTimer(tick, 10, false, []); }
  }
  stop() { recStop(this, null); }
  pause() {
    const s = Rec_(this);
    if (s.state === 'inactive') fail('InvalidStateError', 'The recorder is not recording');
    if (s.state === 'paused') return;
    s.state = 'paused'; s.pausedAt = hNow();
    addTimer(() => recFire(this, 'pause'), 0, false, []);
  }
  resume() {
    const s = Rec_(this);
    if (s.state === 'inactive') fail('InvalidStateError', 'The recorder is not recording');
    if (s.state === 'recording') return;
    s.state = 'recording'; s.pausedFor += hNow() - s.pausedAt;
    addTimer(() => recFire(this, 'resume'), 0, false, []);
  }
  requestData() {
    const s = Rec_(this);
    if (s.state === 'inactive') fail('InvalidStateError', 'The recorder is not recording');
    if (s.state === 'recording') recSound(s);
    const upto = s.frames.length; // (what was gathered when it was asked)
    addTimer(() => { if (s.state !== 'inactive') recFlush(this, upto); }, 0, false, []);
  }
  static isTypeSupported(type) { if (arguments.length < 1) few(1, arguments.length); const k = recordType(str(type)); return k !== null && !k.unknown; }
}
idl(MediaRecorder);
handlerAccessors(MediaRecorder.prototype, ['start', 'stop', 'dataavailable', 'pause', 'resume', 'error']);
class FragmentDirective { constructor() { illegal(); } }
idl(FragmentDirective);
member(Document, { get fragmentDirective() { const d = D(this); return (d.directive ??= brand(oCreate(FragmentDirective.prototype), {})); } });
svgLater('SVGImageElement', (C) => member(C, { decode() { return imageDecoded(E(this)); } }));
