// <audio>, <video>, <track> (HTML 4.8.11 "Media elements", 4.8.11.11 "Timed text tracks"). All the rules are here: what is
// loaded and when, play and pause, the time, the events, the subtitles (the WebVTT files: 87-vtt.js). The page engine shows the
// picture and makes the sound (`Pagina::open_media`, `media_state`); whether it knows a file it says too (`can_play`).

const MEDIA_EMPTY = 0, MEDIA_IDLE = 1, MEDIA_LOADING = 2, MEDIA_NOTHING = 3;
const isMedia = (s) => s.k === ELEMENT && s.ns === HTML && (s.local === 'video' || s.local === 'audio');
const MEDIA_PARTS = 'audio video source track', MEDIA_NAMES = new Set(MEDIA_PARTS.split(' '));
/** Is something of a film under (or at) this node? (Then it does not go the quick way.) */
const mediaNear = (s) => MEDIA_NAMES.has(s.local) || hByTags(s.id, MEDIA_PARTS).length > 0;

/** The player behind an element, made when it is first needed. */
function mediaOf(s) {
  if (s.media) return s.media;
  X.mediaUsed = true;
  return (s.media = {
    s, network: MEDIA_EMPTY, ready: 0, error: null, url: '', source: null, paused: true, ended: false, seeking: false, autoplaying: true,
    duration: NaN, w: 0, h: 0, shows: false, video: null, at: 0, since: 0, start: 0, rate: 1, usual: 1, pitch: true, volume: 1, hush: null, played: [], from: null,
    waiting: [], promised: [], gen: 0, own: false, ownSound: false, pump: null, pic: null, pick: 0, seek: 0, tick: null, told: 0, marched: null, tracks: [], list: null, sink: '', stopFetch: null, letGo: null, next: null, ms: null, limit: null, awaits: null, given: null, audio: null, ear: null, twin: false, bytes: null,
  });
}
/** Silent: as a script has said, else as the attribute says. */
const silent = (m) => m.hush ?? hAttr(m.s.id, 'muted') !== null;
const V_ = (o) => { const s = E(o); if (!isMedia(s)) throw new TypeError('Illegal invocation'); return mediaOf(s); };
const tellMedia = (s, type) => dispatch(s, s.self, makeEvent(Event, type));
/** A task of the element; `load()` forgets those still waiting. */
function mediaTask(m, f) { const g = m.gen; addTimer(() => { if (m.gen === g) f(); }, 0, false, []); }
const mediaEvent = (m, type) => mediaTask(m, () => tellMedia(m.s, type));
/** Promises given by `play()` are kept even when `load()` forgets the other tasks. */
function promiseTask(m, f) {
  const x = { f, done: false, run() { if (!x.done) { x.done = true; m.promised.splice(m.promised.indexOf(x), 1); f(); } } };
  m.promised.push(x);
  addTimer(x.run, 0, false, []);
}
const takePromises = (m) => m.waiting.splice(0);
const refusePlay = (l, name, text) => { for (const p of l) p.reject(new DOMException(text, name)); };

// ---- the time

const moving = (m) => !m.paused && !m.ended && !m.seeking && m.ready >= 3 && m.error === null;
/** Where it is now. */
function mediaAt(m) {
  if (m.since === null || !m.runs) return m.at;
  const t = m.at + (hNow() - m.since) / 1000 * m.rate;
  const end = m.ms ? Math.min(m.limit, m.duration) : m.duration;
  return end >= 0 ? Math.min(t, end) : t;
}
/** Something changed: what has passed is counted, then time goes on or stands. */
function mediaTurn(m, at = mediaAt(m)) {
  if (m.from !== null) { const now = mediaAt(m); if (now > m.from) addRange(m.played, m.from, now); m.from = null; }
  m.at = at;
  m.since = hNow();
  m.runs = moving(m);
  if (m.runs) m.from = at;
  if (m.ready > 0) hMedia('now', m.s.id, m.runs, at, m.rate, silent(m) ? 0 : m.volume);
  ownSound(m);
  mediaPlan(m);
  if (m.calls?.list.size) frameCalls(m);
  tellOpen(m.s);
  if (capEars.size) capsAgain();
}
/** A film we play ourselves (the page engine did not know it): its sound is given to the page engine bit by bit while it plays. */
function ownSound(m) {
  const on = ((m.own && m.ownSound) || m.twin) && m.runs && m.rate > 0 && m.ready > 0;
  if (on && m.pump === null) { hMedia('own sound', m.s.id); m.pump = addTimer(() => hMedia('own sound', m.s.id), 50, true, []); }
  else if (!on && m.pump !== null) { timers.delete(m.pump); m.pump = null; }
}
/** The picture of our own film at the current position: { picture, w, h, time }, or null; kept while the same frame shows. */
function ownPicture(m) {
  if (!m.own || m.ready < 2) return null;
  const f = hMedia('own at', m.s.id, mediaAt(m));
  if (f === null) return null;
  const [i, time, w, h] = f;
  if (m.pic?.i !== i || m.pic.w !== w || m.pic.h !== h) {
    const n = hMedia('own picture', m.s.id);
    if (n === null) return null;
    m.pic = { i, w, h, time, picture: canvasKit().keptNumber({ number: n }, n) };
  }
  return m.pic;
}
X.ownPicture = ownPicture;
/** A MediaElementAudioSourceNode hears the element (Web Audio 1.1.21): from now on its sound goes to node `n` of context
 * `cid` only. A file the page engine plays is decoded here too, for the node (`bytes`, or the ones kept when it came). */
function elementHeard(s, cid, n, bytes = undefined) {
  const m = mediaOf(s);
  m.ear = { cid, n };
  hMedia('heard', s.id, cid, n, !!m.foreign);
  const b = bytes ?? m.bytes;
  m.bytes = null;
  if (!m.own && b) m.twin = !!hMedia('twin', s.id, b.slice().buffer);
  ownSound(m);
  if (m.source !== null && S(m.source).stream) soundKit().elementStream(m, () => streamGain(m));
}
X.elementHeard = elementHeard;
/** How much of its stream an element heard by Web Audio lets through now (part 332): while it plays, its volume. */
const streamGain = (m) => (m.runs && m.ready > 0 && !silent(m) ? m.volume : 0);
function addRange(l, a, b) {
  l.push([a, b]);
  l.sort((x, y) => x[0] - y[0]);
  for (let i = 1; i < l.length; ) if (l[i][0] <= l[i - 1][1]) { l[i - 1][1] = Math.max(l[i - 1][1], l[i][1]); l.splice(i, 1); } else i++;
}
/** When must we look again? At the end, at the next subtitle, or after a quarter of a second ("timeupdate"). */
function mediaPlan(m) {
  if (m.tick !== null) { timers.delete(m.tick); m.tick = null; }
  if (!m.runs || m.rate <= 0) return;
  const at = mediaAt(m);
  let next = Math.min((m.ms ? Math.min(m.limit, m.duration) : m.duration) - at, 0.25 * m.rate);
  for (const t of m.tracks) if (t.mode !== 'disabled') for (const c of t.cues) { const { start, end } = S(c); if (start > at) next = Math.min(next, start - at); if (end > at) next = Math.min(next, end - at); }
  m.tick = addTimer(() => { m.tick = null; mediaLook(m); }, Math.max(1, Math.ceil(next / m.rate * 1000)), false, []);
}
function mediaLook(m) {
  const at = mediaAt(m);
  if (at >= m.duration && (!m.ms || m.ms.state === 'ended')) {
    if (hAttr(m.s.id, 'loop') !== null && m.rate > 0) { marchOn(m, false); seekTo(m, 0); return; }
    mediaTurn(m, m.duration);
    if (m.ms) X.sizeNow(m.ms, at);
    mediaEnds(m);
    return;
  }
  // A film in pieces: what comes next is not here yet.
  if (m.ms) X.sourceMoved(m.ms);
  marchOn(m, false);
  mediaPlan(m);
}
/** "When the current playback position reaches the end" and it does not begin again. */
function mediaEnds(m) {
  m.ended = true;
  // (Playing it again makes new captured tracks.)
  if (m.captures) { captureEnd(m); m.capturedAgain = true; }
  mediaTurn(m);
  marchOn(m, false);
  mediaTask(m, () => {
    tellMedia(m.s, 'timeupdate');
    if (m.ended && !m.paused) { m.paused = true; tellOpen(m.s); tellMedia(m.s, 'pause'); refusePlay(takePromises(m), 'AbortError', 'It has ended'); }
    tellMedia(m.s, 'ended');
  });
}
function seekTo(m, to) {
  if (m.ready === 0) { m.start = to; return; }
  const n = ++m.seek, g = m.gen;
  m.seeking = true;
  m.ended = false;
  const at = Math.max(0, Math.min(to, m.duration));
  mediaTurn(m, at);
  mediaEvent(m, 'seeking');
  const land = () => {
    if (m.seek !== n || m.gen !== g) return;
    m.seeking = false;
    tellOpen(m.s);
    m.marched = null;
    if (!m.paused && m.ready >= 3 && at < m.duration) mediaTurn(m);
    marchOn(m, true);
    mediaTask(m, () => { tellMedia(m.s, 'timeupdate'); tellMedia(m.s, 'seeked'); });
    if (at >= m.duration && !(hAttr(m.s.id, 'loop') !== null && !m.paused)) mediaTask(m, () => { if (m.seek === n) mediaEnds(m); });
    else if (at >= m.duration) mediaTask(m, () => { if (m.seek === n) seekTo(m, 0); });
    if (m.ms) X.sourceMoved(m.ms);
  };
  if (m.ms) {
    // It lands only where something is.
    m.awaits = () => mediaTask(m, land);
    const here = X.sourceBuffered(m.ms).some(([a, z]) => at >= a - 0.1 && (at < z || z >= m.duration - 0.001));
    if (!here && m.ready > 1) { m.ready = 1; if (!m.paused) mediaEvent(m, 'waiting'); }
    mediaTask(m, () => { if (m.seek === n && m.ms) X.sourceMoved(m.ms); });
  } else mediaTask(m, land);
}

// ---- loading (4.8.11.5)

const unholdMedia = (m) => { m.letGo?.(); m.letGo = null; };
function holdMedia(m) { m.letGo ??= holdLoad(m.s); }
/** "The media element load algorithm". */
function mediaLoad(s) {
  const m = mediaOf(s);
  if (m.captures) { captureEnd(m); m.capturedAgain = false; }
  m.pick++; m.gen++;
  if (m.ms) X.leaveSource(m);
  for (const l of [m.audio, m.video]) if (l) for (const t of S(l).list.slice()) dropAv(l, t);
  m.stopFetch?.(); m.stopFetch = null; m.next = null; m.wake = null;
  for (const x of m.promised.slice()) x.run();
  if (m.network === MEDIA_LOADING || m.network === MEDIA_IDLE) mediaEvent(m, 'abort');
  if (m.network !== MEDIA_EMPTY) {
    mediaEvent(m, 'emptied');
    if (m.ready > 0) hMedia('gone', s.id);
    m.own = m.ownSound = m.twin = false; m.bytes = null; m.pic = null; ownSound(m);
    for (const t of m.tracks) for (const c of t.cues) S(c).active = false;
    const at = mediaAt(m);
    m.ready = 0;
    if (!m.paused) { m.paused = true; refusePlay(takePromises(m), 'AbortError', 'Something else is loaded'); }
    m.seeking = false; m.ended = false; m.runs = false; m.at = 0; m.start = 0; m.from = null; m.played = []; m.marched = null; tellOpen(s);
    if (at !== 0) mediaEvent(m, 'timeupdate');
    if (m.duration === m.duration) m.duration = NaN;
    m.w = m.h = 0;
  }
  mediaPlan(m);
  if (m.rate !== m.usual) { m.rate = m.usual; mediaEvent(m, 'ratechange'); }
  m.error = null;
  m.autoplaying = true;
  // (Its address may be taken back as soon as it was given.)
  const src = hAttr(s.id, 'src');
  m.given = X.sources && src ? X.sources.get((docResolve(src, docState(s)) ?? '').split('#')[0]) ?? null : null;
  pickMedia(m);
}
/** "The resource selection algorithm". */
function pickMedia(m) {
  const { s } = m, n = ++m.pick, here = () => m.pick === n;
  m.network = MEDIA_NOTHING;
  holdMedia(m);
  microtask(() => {
    if (!here()) return;
    const own = m.source !== null ? m.source : hAttr(s.id, 'src');
    const first = own === null ? mediaSources(s)[0] : undefined;
    if (own === null && first === undefined) { m.network = MEDIA_EMPTY; unholdMedia(m); return; }
    m.network = MEDIA_LOADING;
    mediaEvent(m, 'loadstart');
    const failed = () => {
      m.error = mediaError(4, 'The file cannot be brought, or is of no kind that can be played');
      m.network = MEDIA_NOTHING;
      if (m.ms) X.leaveSource(m);
      mediaTask(m, () => {
        refusePlay(takePromises(m), 'NotSupportedError', 'No file that can be played');
        tellMedia(s, 'error');
        unholdMedia(m);
      });
    };
    if (m.source !== null) {
      m.url = '';
      if (S(m.source).stream) { streamArrived(m); return; }
      if (S(m.source).mediaSource) { X.attachSource(m, S(m.source), failed); return; }
      const url = win.URL.createObjectURL(m.source);
      bringMedia(m, url, () => { win.URL.revokeObjectURL(url); failed(); }, here);
    } else if (own !== null) {
      const url = own === '' ? null : docResolve(own, docState(s));
      if (url === null) { if (own !== '') m.url = own; failed(); return; }
      m.url = url;
      if (m.given) { X.attachSource(m, m.given, failed); return; }
      bringMedia(m, url, failed, here);
    } else trySource(m, S(wrap(first)), here);
  });
}
const isSource = (id) => hName(id)[2] === 'source' && S(wrap(id)).ns === HTML;
const mediaSources = (s) => elementChildren(s.id).filter(isSource);
/** One `<source>`, then the next. */
function trySource(m, c, here) {
  const { s } = m, src = hAttr(c.id, 'src'), type = hAttr(c.id, 'type'), media = hAttr(c.id, 'media');
  m.candidate = c;
  const failed = () => {
    mediaTask(m, () => tellMedia(c, 'error'));
    microtask(() => { if (here()) nextSource(m, c, here); });
  };
  const url = src === null || src === '' ? null : docResolve(src, docState(s)), view = docState(s).view;
  if (url === null || (type !== null && asciiTrim(type) !== '' && !playable(type)) || (media !== null && asciiTrim(media) !== '' && view && !S(view).api.media(media))) { failed(); return; }
  m.url = url;
  if (X.sources?.has(url)) { X.attachSource(m, X.sources.get(url), failed); return; }
  bringMedia(m, url, failed, here);
}
function nextSource(m, c, here) {
  // After this one, wherever it is now; one taken away leaves its place (`m.after`).
  let id = c.gap !== undefined ? c.gap : hNext(c.id);
  for (; id !== null; id = hNext(id)) if (hKind(id) === ELEMENT && isSource(id)) break;
  c.gap = undefined;
  if (id !== null) { m.network = MEDIA_LOADING; trySource(m, S(wrap(id)), here); return; }
  m.network = MEDIA_NOTHING;
  m.next = here;
  // (The last one tried: what comes after it is tried when it comes.)
  m.last = hLast(m.s.id);
  mediaTask(m, () => unholdMedia(m));
}
const playable = (type) => { const t = asciiTrim(type); return /^application\/octet-stream/i.test(t) ? 0 : hMedia('can', t); };
/** "The resource fetch algorithm". */
function bringMedia(m, url, failed, here) {
  const { s } = m, d = docState(s), cors = hAttr(s.id, 'crossorigin'), preload = lower(hAttr(s.id, 'preload') ?? '');
  if (!d.view && !S(document).view) return;
  const go = () => {
    const doc = d.view ? d : S(document);
    let ended = false;
    const stop = bringFile({ url, mode: cors === null ? 'no-cors' : 'cors', dest: s.local, dangling: dangles((m.candidate && m.source === null && hAttr(s.id, 'src') === null ? hAttr(m.candidate.id, 'src') : hAttr(s.id, 'src')) ?? ''), credentials: credentialsOf(s, cors), doc, origin: originText(doc), by: s.local }, (x) => {
      ended = true;
      if (!here()) return;
      m.stopFetch = null;
      const known = x.error === undefined && (x.type === 'opaque' || (x.status >= 200 && x.status <= 299)) ? hMedia('open', s.id, x.url, x.bytes.slice().buffer) : null;
      if (known === null) { failed(); return; }
      m.foreign = x.type === 'opaque';
      mediaArrivedWhole(m, known, url);
      if (m.ear) elementHeard(s, m.ear.cid, m.ear.n, x.bytes);
      else if (!known[5] && x.bytes.byteLength <= 64 << 20) m.bytes = x.bytes;
    });
    m.stopFetch = () => { if (!ended) stop(); };
  };
  if (preload === 'none' && !url.startsWith('blob:') && hAttr(s.id, 'autoplay') === null && m.paused) {
    mediaTask(m, () => { m.network = MEDIA_IDLE; tellMedia(s, 'suspend'); unholdMedia(m); });
    m.wake = () => { m.wake = null; holdMedia(m); mediaTask(m, () => { m.network = MEDIA_LOADING; go(); }); };
  } else go();
}
function mediaArrivedWhole(m, [duration, w, h, audio, video, own], url) {
  const { s } = m;
  m.own = !!own; m.ownSound = !!own && audio; m.pic = null;
  mediaTask(m, () => {
    tellMedia(s, 'progress');
    mediaTask(m, () => {
      m.duration = duration;
      if (s.local === 'video' && video) { m.w = w; m.h = h; }
      m.shows = video;
      for (const [what, any] of [['audio', audio], ['video', video]]) if (any) { addAv(avList(m, what), newAv(what, { name: `${++avNumber}`, kind: 'main', on: true })); for (const c of m.captures ?? []) captured(m, c, what, true); }
      tellMedia(s, 'durationchange');
      if (m.w > 0) mediaEvent(m, 'resize');
      m.ready = 1;
      mediaEvent(m, 'loadedmetadata');
      // Where to begin: what a script asked for, else "#t=10" in the address.
      const t = /[#&]t=(?:npt:)?([^&,]*)/.exec(url)?.[1], from = m.start || (t ? mediaMoment(t) : 0);
      if (from > 0) seekTo(m, from); else mediaTurn(m, 0);
      mediaTask(m, () => {
        m.ready = 2;
        tellMedia(s, 'loadeddata');
        unholdMedia(m);
        m.network = MEDIA_IDLE;
        mediaEvent(m, 'suspend');
        mediaReady(m);
      });
    });
  });
}
const mediaMoment = (t) => { const p = decodeURIComponentSafe(t).split(':'); return p.length <= 3 && p.every((x) => /^\d+(?:\.\d*)?s?$/.test(x)) ? p.reduce((a, x) => a * 60 + parseFloat(x), 0) : 0; };
const decodeURIComponentSafe = (t) => { try { return decodeURIComponent(t); } catch { return t; } };
/** All is here; but the subtitles that will be shown must be too. */
function mediaReady(m) {
  if (m.ready !== 2 || m.tracks.some((t) => t.pending && t.mode !== 'disabled')) return;
  const { s } = m;
  m.ready = 4;
  mediaEvent(m, 'canplay');
  if (!m.paused) playingNow(m);
  mediaEvent(m, 'canplaythrough');
  if (m.autoplaying && m.paused && hAttr(s.id, 'autoplay') !== null && mayPlay(m)) { m.paused = false; tellOpen(s); mediaEvent(m, 'play'); playingNow(m); }
  mediaTurn(m);
}
/** A `MediaStream`: it has no end. Its tracks know their element: who hears the sound one hears the element (`capsAgain`);
 * a MediaRecorder writes the picture one from the element's picture (94-voce.js `elementFilm`). */
function captured(m, c, kind, tell) {
  const t = soundKit().newTrack({ kind, label: '', element: m });
  S(c).tracks.add(t);
  if (tell) addTimer(() => c.dispatchEvent(new win.MediaStreamTrackEvent('addtrack', { track: t })), 0, false, []);
}
/** A track in stream `c` for each that the element has now (of its file, or of the MediaStream it plays). */
function captureAll(m, c, tell) {
  if (m.source !== null && S(m.source).stream) { if (m.ready > 0) for (const t of S(m.source).tracks) captured(m, c, S(t).kind, tell); }
  else for (const what of ['audio', 'video']) if (m[what]) for (const _ of S(m[what]).list) captured(m, c, what, tell);
}
/** Playback ended, or something else is loaded (part 336): each track captured from the element ends (its `ended` event),
 * then, a task later, leaves its stream (`removetrack`). */
function captureEnd(m) {
  const gone = [];
  for (const c of m.captures ?? []) for (const t of S(c).tracks) { const st = S(t); if (st.info?.element === m && st.state === 'live') { st.state = 'ended'; gone.push([c, t]); } }
  if (gone.length === 0) return;
  addTimer(() => {
    for (const [, t] of gone) dispatch(S(t), t, makeEvent(Event, 'ended'));
    addTimer(() => {
      for (const [c, t] of gone) S(c).tracks.delete(t);
      for (const [c, t] of gone) c.dispatchEvent(new win.MediaStreamTrackEvent('removetrack', { track: t }));
    }, 0, false, []);
  }, 0, false, []);
  if (capEars.size) capsAgain();
}

// ---- the sound of captureStream() (Media Capture from DOM Elements, part 334): who hears a captured sound track hears the
// element while it plays, whole: the element's `volume` and `muted` do not count ("muting the audio on a media element does
// not cause the capture to produce silence"); paused, or the track stopped or off, it is silence.

/** Those who hear a captured sound track: { c, n, track, send, gain }; `gain()` = how loud now (1 = whole), for a
 * MediaElementAudioSourceNode whose element plays the captured stream (part 338). */
const capEars = new Set();
let capRoots = new Set();
X.capEars = capEars;
X.capHeard = (c, n, track, gain = null) => { const e = { c, n, track, send: null, gain }; capEars.add(e); capsAgain(); return e; };
/** A listener hears no more. */
X.capForget = (e) => { if (!capEars.delete(e)) return; if (e.send) soundKit().closeSend(e.send, e.c, e.n); capsAgain(); };
const byUuid = (a, b) => (S(a).uuid < S(b).uuid ? -1 : 1);
/** Where the sound of captured track `t` comes from: an element that plays a file (`root`) or a node of a context (`from`,
 * when the element plays a MediaStream, also one captured from another element); `on` = whether it comes now (each element on
 * the way plays, each track on the way lives and is on). */
function capSource(t) {
  let on = true;
  for (let i = 0; i < 16; i++) {
    const s = S(t), info = s.info ?? {};
    on &&= s.state === 'live' && s.enabled;
    if (info.from?.c) return { from: info.from, on: on && info.from.c.state !== 'closed' };
    const m = info.element;
    if (!m) return null;
    on &&= m.runs && m.ready > 0;
    const v = m.source;
    if (v === null || !S(v).stream) return { root: m, on: on && !m.foreign };
    const l = [...S(v).tracks].filter((x) => S(x).kind === 'audio').sort(byUuid);
    if (l.length === 0) return null;
    t = l[0];
  }
  return null;
}
/** Something that counts changed (an element, a track, a new listener): each listener is given again what it hears. */
function capsAgain() {
  const roots = new Map(), k = soundKit();
  for (const e of capEars) {
    const src = e.c.state === 'closed' ? null : capSource(e.track), from = src?.from ?? null;
    if (e.send && e.from !== from) { k.closeSend(e.send, e.c, e.n); e.send = null; e.from = null; }
    if (from && !e.send) { e.from = from; e.send = k.openSend(e.c, e.n, from, e.track, () => (capSource(e.track)?.on ? (e.gain ? e.gain() : 1) : 0)); }
    if (src?.root) { const l = roots.get(src.root) ?? [], g = e.gain ? e.gain() : 1; roots.set(src.root, l); if (src.on && g > 0) l.push(e.c.cid, e.n, g); }
  }
  for (const m of capRoots) if (!roots.has(m)) hMedia('caps', m.s.id);
  capRoots = new Set(roots.keys());
  for (const [m, l] of roots) { capTwin(m); hMedia('caps', m.s.id, ...l); ownSound(m); }
}
X.capsAgain = capsAgain;
X.capSource = capSource;
/** A file the page engine plays: its sound is decoded here too (as for a MediaElementAudioSourceNode), to be given. */
function capTwin(m) { if (!m.own && !m.twin && m.bytes) m.twin = !!hMedia('twin', m.s.id, m.bytes.slice().buffer); ownSound(m); }
X.capTwin = capTwin;
function streamArrived(m) {
  // A film of a canvas has nothing to show before its first picture.
  const pictures = S(m.source).tracks ? [...S(m.source).tracks].filter((t) => S(t).kind === 'video') : [];
  if (pictures.length > 0 && pictures.every((t) => S(t).canvasEl && !S(t).wanted)) { unholdMedia(m); (X.framesWanted ??= new Set()).add(() => { if (m.source !== null) streamCame(m); }); return; }
  streamCame(m);
}
function streamCame(m) { mediaTask(m, () => { m.duration = Infinity; tellMedia(m.s, 'durationchange'); m.ready = 1; if (m.source !== null && S(m.source).stream) for (const c of m.captures ?? []) captureAll(m, c, true); mediaEvent(m, 'loadedmetadata'); mediaTurn(m, 0); mediaTask(m, () => { m.ready = 2; tellMedia(m.s, 'loadeddata'); unholdMedia(m); mediaReady(m); }); }); }
const mayPlay = (m) => silent(m) || m.volume === 0 || hSound(0, 'allowed') || !!X.everByUser || !!X.byUser;
function playingNow(m) { marchOn(m, true); const l = takePromises(m); promiseTask(m, () => { if (m.ready > 0) tellMedia(m.s, 'playing'); for (const p of l) p.resolve(); }); }
function mediaPause(m) {
  m.autoplaying = false;
  if (m.paused) return;
  m.paused = true;
  tellOpen(m.s);
  const l = takePromises(m);
  promiseTask(m, () => { tellMedia(m.s, 'timeupdate'); tellMedia(m.s, 'pause'); refusePlay(l, 'AbortError', 'It was stopped'); });
  mediaTurn(m);
}

// ---- what comes into the page, and what goes

/** A film just came (from the parser, from text, as a copy): does it have something to load? */
function mediaCame(s) {
  if (s.ns !== HTML) return;
  if (isMedia(s)) {
    const m = mediaOf(s);
    if (m.network === MEDIA_EMPTY && (hAttr(s.id, 'src') !== null || mediaSources(s).length)) hAttr(s.id, 'src') !== null ? mediaLoad(s) : pickMedia(m);
    for (const id of elementChildren(s.id)) if (hName(id)[2] === 'track') trackCame(S(wrap(id)));
    return;
  }
  const up = hParent(s.id), p = up === null ? null : S(wrap(up));
  if (p === null || !isMedia(p)) return;
  if (s.local === 'track') trackCame(s); else if (s.local === 'source') sourceCame(p, s);
}
function sourceCame(p, c) {
  const m = mediaOf(p);
  if (m.network === MEDIA_EMPTY && hAttr(p.id, 'src') === null && m.source === null) { pickMedia(m); return; }
  // The place after the last tried one got something.
  if (m.next !== null && m.next() && hNext(c.id) === null) { const here = m.next; m.next = null; holdMedia(m); m.network = MEDIA_LOADING; microtask(() => { if (here()) trySource(m, c, here); }); }
}
/** `inserted` (20-noduri.js): new nodes under `parent`. */
function mediaInserted(ids, parent) {
  if (isMedia(parent)) { for (const id of ids) if (hKind(id) === ELEMENT && MEDIA_NAMES.has(hName(id)[2])) mediaCame(S(wrap(id))); return; }
  for (const id of ids) if (hKind(id) === ELEMENT) for (const x of hByTags(id, 'audio video')) mediaCame(S(wrap(x)));
}
/** `removeNode`: a node went away from `parent`; `next` = what was after it. */
function mediaRemoved(id, parent, next) {
  if (hKind(id) !== ELEMENT) return;
  if (isMedia(parent)) {
    const s = S(wrap(id));
    if (s.local === 'track' && s.track) dropTrack(mediaOf(parent), s.track);
    if (s.local === 'source') { if (parent.media?.candidate === s) s.gap = next; }
  }
  const l = hByTags(id, 'audio video');
  if (hName(id)[2] === 'audio' || hName(id)[2] === 'video') l.push(id);
  for (const x of l) { const { media: m } = S(wrap(x)); if (m && !m.paused) microtask(() => { if (!connected(m.s) && !m.s.pip) mediaPause(m); }); }
}

// ---- what scripts see

class MediaError { constructor() { illegal(); } get code() { return S(this).code; } get message() { return S(this).message; } }
idl(MediaError, { constants: { MEDIA_ERR_ABORTED: 1, MEDIA_ERR_NETWORK: 2, MEDIA_ERR_DECODE: 3, MEDIA_ERR_SRC_NOT_SUPPORTED: 4 } });
const mediaError = (code, message) => brand(oCreate(MediaError.prototype), { code, message });
class TimeRanges {
  constructor() { illegal(); }
  get length() { return S(this).ranges.length; }
  start(i) { if (arguments.length < 1) few(1, arguments.length); return rangeAt(S(this), i)[0]; } end(i) { if (arguments.length < 1) few(1, arguments.length); return rangeAt(S(this), i)[1]; }
}
idl(TimeRanges);
const rangeAt = (s, i) => s.ranges[i >>> 0] ?? fail('IndexSizeError', 'There is no such range');
const timeRanges = (ranges) => brand(oCreate(TimeRanges.prototype), { ranges });
const plainNumber = (v) => { const n = +v; if (!Number.isFinite(n)) throw new TypeError('The value is not finite'); return n; };
const goodRate = (v) => { const n = plainNumber(v); if (n < 0 || (n !== 0 && n < 0.0625) || n > 16) fail('NotSupportedError', 'It cannot be played at this rate'); return n; };
member(HTMLMediaElement, {
  get error() { return V_(this).error; }, get networkState() { return V_(this).network; }, get readyState() { return V_(this).ready; }, get seeking() { return V_(this).seeking; },
  get currentSrc() { return V_(this).url; }, get paused() { return V_(this).paused; }, get duration() { return V_(this).duration; },
  /** A film of what the element plays (Media Capture from DOM Elements): its tracks now, and those it gets later. */
  captureStream() {
    const m = V_(this);
    if (m.foreign) fail('SecurityError', 'The film comes from another site');
    const c = new win.MediaStream();
    (m.captures ??= []).push(c);
    captureAll(m, c, false);
    return c;
  },
  get srcObject() { return V_(this).source; },
  set srcObject(v) { const m = V_(this); if (v === undefined) v = null; if (v !== null && (typeof v !== 'object' || !branded(v) || !(S(v).stream || S(v).mediaSource || v instanceof Blob))) throw new TypeError('not a MediaStream or a Blob'); m.source = v; mediaLoad(m.s); if (m.ear) soundKit().elementStream(m, () => streamGain(m)); if (capEars.size) capsAgain(); },
  get buffered() { const m = V_(this); return m.ms ? timeRanges(X.sourceBuffered(m.ms)) : timeRanges(m.ready > 0 && m.duration > 0 && m.duration < Infinity ? [[0, m.duration]] : []); },
  get seekable() { const m = V_(this); if (m.ms) { const d = m.ms.duration, l = X.sourceBuffered(m.ms), { live } = m.ms; return timeRanges(d !== d ? [] : d < Infinity ? [[0, d]] : live ? [[Math.min(live[0], l[0]?.[0] ?? live[0]), Math.max(live[1], l.at(-1)?.[1] ?? 0)]] : l.length ? [[0, l.at(-1)[1]]] : []); } return timeRanges(m.ready > 0 && m.duration < Infinity ? [[0, m.duration]] : []); },
  get played() { const m = V_(this), l = m.played.map((x) => [...x]); if (m.from !== null) { const now = mediaAt(m); if (now > m.from) addRange(l, m.from, now); } return timeRanges(l); },
  load() { mediaLoad(V_(this).s); },
  canPlayType(type) { if (arguments.length < 1) few(1, arguments.length); V_(this); return ['', 'maybe', 'probably'][playable(str(type))]; },
  // (Scripts see the same moment until they end.)
  get currentTime() { const m = V_(this); if (m.ready === 0) return m.start; if (!m.runs) return m.at; if (m.seen === undefined) { m.seen = mediaAt(m); microtask(() => { m.seen = undefined; }); } return m.seen; },
  set currentTime(v) { const m = V_(this), t = plainNumber(v); m.seen = undefined; seekTo(m, t); },
  fastSeek(time) { if (arguments.length < 1) few(1, arguments.length); const m = V_(this); seekTo(m, plainNumber(time)); },
  getStartDate() { V_(this); return new win.Date(NaN); },
  get defaultPlaybackRate() { return V_(this).usual; }, set defaultPlaybackRate(v) { const m = V_(this), n = goodRate(v); if (n !== m.usual) { m.usual = n; mediaEvent(m, 'ratechange'); } },
  get playbackRate() { return V_(this).rate; }, set playbackRate(v) { const m = V_(this), n = goodRate(v); if (n !== m.rate) { const at = mediaAt(m); m.rate = n; m.since = hNow(); m.at = at; mediaTurn(m, at); mediaEvent(m, 'ratechange'); } },
  get preservesPitch() { return V_(this).pitch; }, set preservesPitch(v) { V_(this).pitch = !!v; },
  get ended() { const m = V_(this); return m.ended && m.ready > 0 && hAttr(m.s.id, 'loop') === null; },
  play() {
    let m;
    try { m = V_(this); } catch (e) { return Promise.reject(e); }
    const p = Promise.withResolvers();
    if (!mayPlay(m)) { p.reject(new DOMException('The user has done nothing in this page yet', 'NotAllowedError')); return p.promise; }
    if (m.error !== null && m.error.code === 4) { p.reject(new DOMException('No file that can be played', 'NotSupportedError')); return p.promise; }
    m.waiting.push(p);
    if (m.network === MEDIA_EMPTY) pickMedia(m);
    if (m.ended && m.rate > 0) seekTo(m, 0);
    if (m.capturedAgain) { m.capturedAgain = false; for (const c of m.captures) captureAll(m, c, true); }
    if (m.paused) {
      m.paused = false;
      tellOpen(m.s);
      mediaEvent(m, 'play');
      if (m.ready < 3) mediaEvent(m, 'waiting'); else playingNow(m);
      m.wake?.();
    } else if (m.ready >= 3) { const l = takePromises(m); promiseTask(m, () => { for (const x of l) x.resolve(); }); }
    m.autoplaying = false;
    mediaTurn(m);
    return p.promise;
  },
  pause() { const m = V_(this); if (m.network === MEDIA_EMPTY) pickMedia(m); mediaPause(m); },
  get volume() { return V_(this).volume; }, set volume(v) { const m = V_(this), n = plainNumber(v); if (n < 0 || n > 1) fail('IndexSizeError', 'The volume is between 0 and 1'); if (n !== m.volume) { m.volume = n; mediaTurn(m); mediaEvent(m, 'volumechange'); } },
  get muted() { return silent(V_(this)); }, set muted(v) { const m = V_(this), was = silent(m); m.hush = !!v; if (!!v !== was) { mediaTurn(m); mediaEvent(m, 'volumechange'); } },
  get textTracks() { return tracksOf(V_(this)); },
  addTextTrack(kind, label = '', language = '') {
    if (arguments.length < 1) few(1, arguments.length);
    const m = V_(this), k = str(kind);
    if (!TRACK_KINDS.includes(k)) throw new TypeError(`'${k}' is not a kind of text track`);
    const t = newTextTrack({ kind: k, label: str(label), language: str(language), mode: 'hidden', loaded: 2 });
    putTrack(m, S(t));
    return t;
  },
  get sinkId() { return V_(this).sink; },
  get controlsList() { const { s } = V_(this); return tokenList(s, 'controlslist', ['nodownload', 'nofullscreen', 'noplaybackrate', 'noremoteplayback']); }, set controlsList(v) { V_(this); changeAttr(E(this), null, null, 'controlslist', str(v)); },
  get disableRemotePlayback() { return hAttr(V_(this).s.id, 'disableremoteplayback') !== null; }, set disableRemotePlayback(v) { V_(this); if (v) changeAttr(E(this), null, null, 'disableremoteplayback', ''); else dropAttr(E(this), null, 'disableremoteplayback'); },
});
idl(HTMLMediaElement, { constants: { NETWORK_EMPTY: 0, NETWORK_IDLE: 1, NETWORK_LOADING: 2, NETWORK_NO_SOURCE: 3, HAVE_NOTHING: 0, HAVE_METADATA: 1, HAVE_CURRENT_DATA: 2, HAVE_FUTURE_DATA: 3, HAVE_ENOUGH_DATA: 4 } });
member(win.HTMLVideoElement, {
  get videoWidth() { return V_(this).w; }, get videoHeight() { return V_(this).h; },
  getVideoPlaybackQuality() { const m = V_(this); return brand(oCreate(win.VideoPlaybackQuality.prototype), { time: win.performance.now(), total: Math.round(mediaAt(m) * 25) }); },
});
class VideoPlaybackQuality { constructor() { illegal(); } get creationTime() { return S(this).time; } get droppedVideoFrames() { S(this); return 0; } get totalVideoFrames() { return S(this).total; } get corruptedVideoFrames() { S(this); return 0; } }
idl(VideoPlaybackQuality);

// ---- text tracks (4.8.11.11)

const TRACK_KINDS = ['subtitles', 'captions', 'descriptions', 'chapters', 'metadata'];
let makingText = null;
class TextTrack extends EventTarget {
  constructor() { if (makingText === null) illegal(); super(); Object.assign(S(this), makingText, { self: this }); makingText = null; }
  get kind() { const s = TT(this); return s.el ? s.el.self.kind : s.kind; }
  get label() { const s = TT(this); return s.el ? s.el.self.label : s.label; }
  get language() { const s = TT(this); return s.el ? s.el.self.srclang : s.language; }
  get id() { const s = TT(this); return s.el ? s.el.self.id : ''; }
  get inBandMetadataTrackDispatchType() { TT(this); return ''; }
  get mode() { return TT(this).mode; }
  set mode(v) { const s = TT(this), t = str(v); if (!['disabled', 'hidden', 'showing'].includes(t) || t === s.mode) return; s.mode = t; trackMode(s); }
  get cues() { const s = TT(this); return s.mode === 'disabled' ? null : (s.all ??= cueList(s, (x) => x.cues)); }
  get activeCues() { const s = TT(this); return s.mode === 'disabled' ? null : (s.now ??= cueList(s, (x) => x.cues.filter((c) => S(c).active))); }
  addCue(cue) { if (arguments.length < 1) few(1, arguments.length); const s = TT(this), c = CU(cue); if (c.track) dropCue(S(c.track), cue); c.track = this; c.active = false; putCue(s, cue); cuesMoved(s); }
  removeCue(cue) { if (arguments.length < 1) few(1, arguments.length); const s = TT(this), c = CU(cue); if (c.track !== this) fail('NotFoundError', 'The cue is not in this track'); dropCue(s, cue); cuesMoved(s); }
}
handlerAccessors(TextTrack.prototype, ['cuechange']);
idl(TextTrack);
const TT = (o) => { const s = S(o); if (!s.textTrack) throw new TypeError('Illegal invocation'); return s; };
const CU = (o) => { const s = typeof o === 'object' && o !== null && branded(o) ? S(o) : null; if (!s?.cue) throw new TypeError('not a TextTrackCue'); return s; };
function newTextTrack(state) { makingText = { textTrack: true, kind: 'subtitles', label: '', language: '', mode: 'disabled', cues: [], el: null, m: null, loaded: 0, pending: false, regions: [], ...state }; return new TextTrack(); }
/** Cues stay in order: the one that begins first, then the one that ends last, then as they came. */
const cueBefore = (a, b) => { const x = S(a), y = S(b); return x.start - y.start || y.end - x.end || x.turn - y.turn; };
let cueTurn = 0;
function putCue(t, c) { S(c).turn = ++cueTurn; t.cues.push(c); t.cues.sort(cueBefore); }
function dropCue(t, c) { t.cues.splice(t.cues.indexOf(c), 1); S(c).track = null; S(c).active = false; }
const cuesMoved = (t) => { if (t.m) { marchOn(t.m, true); mediaPlan(t.m); } };
const cueItems = (s) => s.items(s.of), cueListHandler = listHandler({ items: cueItems });
class TextTrackCueList { constructor() { illegal(); } get length() { return cueItems(S(this)).length; } getCueById(id) { if (arguments.length < 1) few(1, arguments.length); const t = str(id); return t === '' ? null : cueItems(S(this)).find((c) => S(c).name === t) ?? null; } }
idl(TextTrackCueList);
oDefine(TextTrackCueList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const cueList = (of, items) => makeList(TextTrackCueList.prototype, cueListHandler, { of, items });

/** The tracks in their order: those of `<track>` elements as they are in the page, then the others as they came. */
function mediaTracks(m) {
  const own = m.tracks.filter((t) => t.el), place = new Map();
  if (own.length > 1) elementChildren(m.s.id).forEach((id, i) => place.set(id, i));
  return [...own.sort((a, b) => place.get(a.el.id) - place.get(b.el.id)), ...m.tracks.filter((t) => !t.el)].map((t) => t.self);
}
const trackItems = (s) => mediaTracks(s.m), trackListHandler = listHandler({ items: trackItems });
let makingList = null;
class TextTrackList extends EventTarget {
  constructor() { if (makingList === null) illegal(); super(); S(this).m = makingList; makingList = null; }
  get length() { return trackItems(S(this)).length; }
  getTrackById(id) { if (arguments.length < 1) few(1, arguments.length); const t = str(id); return trackItems(S(this)).find((x) => x.id === t) ?? null; }
}
handlerAccessors(TextTrackList.prototype, ['change', 'addtrack', 'removetrack']);
idl(TextTrackList);
oDefine(TextTrackList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
function tracksOf(m) {
  if (m.list === null) { makingList = m; const t = new TextTrackList(); m.list = brand(new Proxy(t, trackListHandler), S(t)); S(t).self = m.list; }
  return m.list;
}
const TrackEvent = eventClass('TrackEvent', Event, [['track', 'any', null]]);
const listEvent = (m, type, track) => addTimer(() => { const l = tracksOf(m); dispatch(S(l), l, makeEvent(track ? TrackEvent : Event, type, track ? { track } : undefined)); }, 0, false, []);
function putTrack(m, t) { t.m = m; m.tracks.push(t); listEvent(m, 'addtrack', t.self); }
function dropTrack(m, t) { const i = m.tracks.indexOf(t); if (i < 0) return; m.tracks.splice(i, 1); t.m = null; listEvent(m, 'removetrack', t.self); marchOn(m, true); if (t.pending) { t.pending = false; mediaReady(m); } }
function trackMode(t) {
  const { m } = t;
  if (m !== null) {
    if (!m.changing) { m.changing = true; addTimer(() => { m.changing = false; const l = tracksOf(m); dispatch(S(l), l, makeEvent(Event, 'change')); }, 0, false, []); }
    cuesMoved(t);
    if (t.mode === 'disabled') mediaReady(m);
  }
  if (t.el) trackLoad(t.el);
}
/** "Honor user preferences for automatic text track selection". */
function chooseTracks(m) {
  const l = mediaTracks(m).map(S).filter((t) => t.el);
  for (const kinds of [['subtitles', 'captions'], ['chapters'], ['descriptions']]) {
    const same = l.filter((t) => kinds.includes(t.self.kind));
    if (same.some((t) => t.mode === 'showing')) continue;
    const t = same.find((x) => x.mode === 'disabled' && hAttr(x.el.id, 'default') !== null);
    if (t) t.mode = 'showing';
  }
  for (const t of l) if (t.self.kind === 'metadata' && t.mode === 'disabled' && hAttr(t.el.id, 'default') !== null) t.mode = 'hidden';
  for (const t of l) trackLoad(t.el);
}
const ownTrack = (s) => { if (!s.track) { s.track = S(newTextTrack({ el: s })); } return s.track; };
function trackCame(s) {
  const m = mediaOf(S(wrap(hParent(s.id)))), t = ownTrack(s);
  if (t.m === m) return;
  putTrack(m, t);
  addTimer(() => { if (t.m === m) chooseTracks(m); }, 0, false, []);
  trackLoad(s);
}
/** "Start the track processing model". */
function trackLoad(s) {
  const t = ownTrack(s);
  if (t.mode === 'disabled' || t.m === null || t.running) return;
  const src = hAttr(s.id, 'src');
  t.running = true;
  microtask(() => {
    t.running = false;
    if (t.m === null || t.mode === 'disabled') return;
    const { m } = t, d = docState(s), src = hAttr(s.id, 'src'), url = src === null || src === '' ? null : docResolve(src, d);
    if (t.url === (url ?? '') && t.loaded !== 0) return;
    t.url = url ?? '';
    t.stop?.();
    t.stop = null;
    t.loaded = 1;
    t.pending = true;
    const end = (ok) => addTimer(() => {
      if (t.url !== (url ?? '')) return;
      t.loaded = ok ? 2 : 3;
      t.pending = false;
      if (ok) cuesMoved(t);
      tellMedia(s, ok ? 'load' : 'error');
      if (t.m) mediaReady(t.m);
    }, 0, false, []);
    if (url === null || !d.view) { end(false); return; }
    const cors = hAttr(m.s.id, 'crossorigin');
    t.stop = bringFile({ url, mode: cors === null ? 'same-origin' : 'cors', dest: 'track', credentials: credentialsOf(m.s, cors), doc: d, origin: originText(d), by: 'track' }, (x) => {
      t.stop = null;
      if (t.url !== url) return;
      const file = x.error === undefined && x.status >= 200 && x.status <= 299 ? readVtt(textOf(x.bytes, 'UTF-8')) : null;
      if (file !== null) { t.regions = file.regions; for (const c of file.cues) { S(c).track = t.self; putCue(t, c); } }
      end(file !== null);
    });
  });
}
/** `src` of a `<track>` got another value: what it had brought is forgotten at once. */
function trackSource(s) {
  const t = ownTrack(s), src = hAttr(s.id, 'src');
  if (t.loaded === 2 && src && docResolve(src, docState(s)) === t.url) return;
  t.stop?.(); t.stop = null;
  for (const c of t.cues.slice()) dropCue(t, c);
  t.url = undefined; t.loaded = 0; t.pending = false;
  cuesMoved(t);
  trackLoad(s);
}
member(win.HTMLTrackElement, { get readyState() { return ownTrack(E(this)).loaded; }, get track() { return ownTrack(E(this)).self; } });
idl(win.HTMLTrackElement, { name: 'HTMLTrackElement', constants: { NONE: 0, LOADING: 1, LOADED: 2, ERROR: 3 } });

/** "Time marches on": which cues are to be seen now, who is told. `jumped` = not by playing. */
function marchOn(m, jumped) {
  if (m.ready === 0) return;
  const at = mediaAt(m), last = jumped ? null : m.marched, now = hNow(), seen = [];
  m.marched = at;
  if (!jumped && !m.paused && now - m.told >= 240) { m.told = now; mediaEvent(m, 'timeupdate'); }
  let stop = false;
  for (const self of mediaTracks(m)) {
    const t = S(self);
    if (t.mode === 'disabled') { for (const c of t.cues) S(c).active = false; continue; }
    for (const c of t.cues) {
      const s = S(c), here = s.start <= at && s.end > at, missed = !here && !s.active && last !== null && s.start >= last && s.end <= at && !(s.start === last && s.past === last);
      if (here === s.active && !missed) continue;
      if (here || missed) seen.push({ at: s.start, c, type: 'enter', t });
      if (!here) { seen.push({ at: Math.max(s.start, s.end), c, type: 'exit', t }); if (s.pauses && !jumped) stop = true; }
      s.active = here;
      s.past = at;
    }
  }
  if (seen.length === 0) return;
  if (stop && !m.paused) mediaPause(m);
  // (`sort` keeps the order of those at the same moment: that of the tracks and their cues.)
  seen.sort((a, b) => a.at - b.at || (a.type === b.type ? 0 : a.c === b.c ? (a.type === 'enter' ? -1 : 1) : a.type === 'exit' ? -1 : 1));
  for (const x of seen) mediaTask(m, () => dispatch(S(x.c), x.c, makeEvent(Event, x.type)));
  for (const t of new Set(seen.map((x) => x.t))) mediaTask(m, () => { dispatch(t, t.self, makeEvent(Event, 'cuechange')); if (t.el) tellMedia(t.el, 'cuechange'); });
}
