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
// ---- MediaRecorder (MediaStream Recording): the pictures of canvases written as VP8 key frames in WebM
// (cyber_media). Sound cannot be written yet (no Opus coder here), so every type with sound is refused, and so is a
// stream that has sound, when recording starts.
/** null = not a type written here; else the type as it will be reported. */
function recordType(type) {
  const t = `${type}`.trim();
  if (t === '') return '';
  const parts = t.split(';'), kind = lower(parts[0].trim());
  if (kind !== 'video/webm') return null;
  let codecs = null;
  for (const p of parts.slice(1)) {
    const i = p.indexOf('=');
    if (i < 0) { if (p.trim() === '') continue; return null; }
    let v = p.slice(i + 1).trim();
    if (v.length >= 2 && v[0] === '"' && v[v.length - 1] === '"') v = v.slice(1, -1);
    if (lower(p.slice(0, i).trim()) === 'codecs') codecs = v.split(',').map((c) => lower(c.trim()));
  }
  if (codecs !== null && (codecs.length === 0 || codecs.some((c) => c !== 'vp8' && !c.startsWith('vp8.')))) return null;
  return t;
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
  const s = Rec_(r), parts = [], frames = s.frames.splice(0, upto);
  if (!s.started && frames.length) { const f = frames[0]; parts.push(new Uint8Array(hMedia('webm', f.w, f.h))); s.started = true; }
  if (frames.length) {
    const idx = new Float64Array(frames.length * 3), data = new Uint8Array(frames.reduce((n, f) => n + f.bytes.length, 0));
    let at = 0;
    frames.forEach((f, i) => { idx[i * 3] = f.t; idx[i * 3 + 1] = f.key ? 1 : 0; idx[i * 3 + 2] = f.bytes.length; data.set(f.bytes, at); at += f.bytes.length; });
    parts.push(new Uint8Array(hMedia('webm cluster', idx.buffer, data.buffer)));
  }
  const all = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) { all.set(p, at); at += p.length; }
  const blob = brand(oCreate(Blob.prototype), { blob: true, bytes: all, type: s.mimeType });
  dispatch(s, r, makeEvent(BlobEvent, 'dataavailable', { data: blob, timecode: s.began + s.sent }));
  s.sent = hNow() - s.began;
}
/** The pictures of the stream's canvases now, if one is due (the track's frame rate, else at most 60 a second). */
function recSnap(s, last = false) {
  const t = hNow() - s.began - s.pausedFor;
  for (const track of s.stream.getVideoTracks()) {
    const st = S(track);
    if (!st.canvasEl || st.state !== 'live') continue;
    const gap = st.rate > 0 ? 1000 / st.rate : 1000 / 60;
    if (s.last !== null && t - s.last < (last ? 1 : gap - 0.5)) return;
    // A key frame every 2 s, or as often as the page asked (in time or in frames).
    const key = s.lastKey === null || (s.keyCount !== undefined ? s.sinceKey + 1 >= s.keyCount : t - s.lastKey >= (s.keyTime ?? 2000));
    const f = st.enabled ? canvasKit().canvasFilm(S(st.canvasEl), s.quality, s.recId, key) : null;
    if (f !== null) {
      s.frames.push({ t: Math.max(0, Math.round(t)), ...f }); s.last = t;
      if (f.key) { s.lastKey = t; s.sinceKey = 0; } else s.sinceKey++;
    }
    return; // (One picture track is written.)
  }
}
function recStop(r, error) {
  const s = Rec_(r);
  if (s.state === 'inactive') return;
  if (s.state === 'recording' && s.stream.active) recSnap(s, true); // (what is on the canvas when it stops)
  s.state = 'inactive'; s.round++;
  canvasKit().canvasFilm(null, 0, s.recId);
  addTimer(() => { if (error) dispatch(s, r, makeEvent(win.ErrorEvent, 'error', { error: new DOMException(error, 'InvalidModificationError'), message: error })); recFlush(r); recFire(r, 'stop'); }, 0, false, []);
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
    if (recordType(type) === null) fail('NotSupportedError', `'${type}' cannot be written here: only video/webm with VP8, without sound`);
    super();
    const pos = (v) => (v === undefined ? undefined : Math.max(Math.trunc(+v) >>> 0, 1));
    Object.assign(S(this), { recorder: true, recId: (X.recorders = (X.recorders ?? 0) + 1), stream, mimeType: type, state: 'inactive', video, audio, round: 0, keyTime: pos(keyTime), keyCount: pos(keyCount) });
  }
  get stream() { return Rec_(this).stream; } get mimeType() { return Rec_(this).mimeType; } get state() { return Rec_(this).state; }
  get videoBitsPerSecond() { return Rec_(this).video; } get audioBitsPerSecond() { return Rec_(this).audio; } get audioBitrateMode() { Rec_(this); return 'variable'; }
  start(timeslice = undefined) {
    const s = Rec_(this), r = this;
    if (s.state !== 'inactive') fail('InvalidStateError', 'The recorder is already recording');
    if (S(win).dead) fail('NotSupportedError', 'The page of this recorder is gone');
    if (!s.stream.active) fail('NotSupportedError', 'The stream has no live track');
    if (s.stream.getAudioTracks().length) fail('NotSupportedError', 'Sound cannot be written here yet');
    for (const t of s.stream.getVideoTracks()) if (S(t).canvasEl && S(S(t).canvasEl).drawing?.tainted) fail('SecurityError', 'The canvas has pictures of another site');
    const slice = timeslice === undefined ? 0 : Math.max(Math.trunc(+timeslice) >>> 0, 0);
    if (s.mimeType === '') s.mimeType = 'video/webm;codecs=vp8';
    // About 0.8 at 2.5 Mbit/s, lower for fewer bits, never below 0.3.
    s.quality = Math.min(0.95, Math.max(0.3, 0.55 + Math.log2(Math.max(s.video, 1) / 2500000) * 0.1 + 0.25));
    Object.assign(s, { tracks: s.stream.getTracks(), state: 'recording', began: hNow(), pausedFor: 0, pausedAt: 0, sent: 0, last: null, lastKey: null, sinceKey: 0, frames: [], started: false });
    const round = ++s.round;
    const took = () => {
      if (s.round !== round || s.state === 'inactive') return;
      const now = s.stream.getTracks();
      if (now.length !== s.tracks.length || now.some((t, i) => t !== s.tracks[i])) { recStop(r, 'A track was added to the stream or taken from it'); return; }
      if (!s.stream.active) { recStop(r, null); return; }
      if (s.state === 'recording') recSnap(s);
      (X.framesWanted ??= new Set()).add(took);
    };
    addTimer(() => { if (s.round !== round) return; took(); recFire(r, 'start'); }, 0, false, []);
    // (Tracks that end or change without a new picture are seen within a tenth of a second.)
    const watch = () => { if (s.round !== round || s.state === 'inactive') return; const now = s.stream.getTracks(); if (!s.stream.active || now.length !== s.tracks.length || now.some((t, i) => t !== s.tracks[i])) { took(); return; } addTimer(watch, 100, false, []); };
    addTimer(watch, 100, false, []);
    if (slice > 0) { const tick = () => { if (s.round !== round || s.state === 'inactive') return; if (s.state === 'recording') recFlush(r); addTimer(tick, slice, false, []); }; addTimer(tick, slice, false, []); }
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
    const upto = s.frames.length; // (what was gathered when it was asked)
    addTimer(() => { if (s.state !== 'inactive') recFlush(this, upto); }, 0, false, []);
  }
  static isTypeSupported(type) { if (arguments.length < 1) few(1, arguments.length); return recordType(str(type)) !== null; }
}
idl(MediaRecorder);
handlerAccessors(MediaRecorder.prototype, ['start', 'stop', 'dataavailable', 'pause', 'resume', 'error']);
class FragmentDirective { constructor() { illegal(); } }
idl(FragmentDirective);
member(Document, { get fragmentDirective() { const d = D(this); return (d.directive ??= brand(oCreate(FragmentDirective.prototype), {})); } });
svgLater('SVGImageElement', (C) => member(C, { decode() { return imageDecoded(E(this)); } }));
