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
/** Nothing is written as sound or film here yet: a page that asks first hears "no" to every kind, and does not offer to record. */
class MediaRecorder extends EventTarget {
  constructor(stream, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    if (!(stream instanceof win.MediaStream)) throw new TypeError('not a MediaStream');
    dict(options);
    super();
    fail('NotSupportedError', 'No kind of sound or film can be written here');
  }
  // (No recorder can be made, so these are only for who asks whether they exist.)
  get stream() { return S(this).stream; } get mimeType() { return S(this).mimeType; } get state() { return S(this).state; } get videoBitsPerSecond() { return S(this).video; } get audioBitsPerSecond() { return S(this).audio; }
  start() { S(this); } stop() { S(this); } pause() { S(this); } resume() { S(this); } requestData() { S(this); }
  static isTypeSupported(type) { if (arguments.length < 1) few(1, arguments.length); str(type); return false; }
}
idl(MediaRecorder);
handlerAccessors(MediaRecorder.prototype, ['start', 'stop', 'dataavailable', 'pause', 'resume', 'error']);
class FragmentDirective { constructor() { illegal(); } }
idl(FragmentDirective);
member(Document, { get fragmentDirective() { const d = D(this); return (d.directive ??= brand(oCreate(FragmentDirective.prototype), {})); } });
svgLater('SVGImageElement', (C) => member(C, { decode() { return imageDecoded(E(this)); } }));
