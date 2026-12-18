// A film that goes on in a small window above everything (Picture-in-Picture), and the callbacks for each of its pictures
// (`requestVideoFrameCallback`). The page engine shows the small window (`Pagina::small_window`).

if (!frame?.worker) {
  // ---- the small window. X.pip = { s: the <video>, d: its document, w: the PictureInPictureWindow }

  class PictureInPictureWindow extends EventTarget {
    constructor() { illegal(); }
    get width() { return PW(this).width; } get height() { return PW(this).height; }
  }
  const PW = (o) => { const s = S(o); if (s.width === undefined) throw new TypeError('Illegal invocation'); return s; };
  handlerAccessors(PictureInPictureWindow.prototype, ['resize']);
  idl(PictureInPictureWindow);
  const PictureInPictureEvent = eventClass('PictureInPictureEvent', Event, [['pictureInPictureWindow', 'any', undefined]], {}, { required: ['pictureInPictureWindow'] });
  eventSpecs.get(PictureInPictureEvent).convert.pictureInPictureWindow = (v) => { if (!(v instanceof PictureInPictureWindow)) throw new TypeError('not a PictureInPictureWindow'); return v; };
  const tell = (s, type, w) => dispatch(s, s.self, makeEvent(PictureInPictureEvent, type, { bubbles: true, pictureInPictureWindow: w }));
  const can = (d) => alive_(d) && hFull('pip?') === true;
  /** "Exit Picture-in-Picture"; `quiet` = the page itself is going. */
  function leaveSmall(quiet = false) {
    const p = X.pip;
    if (!p) return;
    X.pip = null;
    p.s.pip = false;
    tellOpen(p.s);
    hFull('pip', null, 0, 0);
    const w = S(p.w);
    w.width = w.height = 0;
    if (!quiet) tell(p.s, 'leavepictureinpicture', p.w);
    if (p.s.media && !p.s.media.paused && !connected(p.s)) mediaPause(p.s.media);
  }
  const barred = (s) => hAttr(s.id, 'disablepictureinpicture') !== null;
  const no = (m) => fail('InvalidStateError', m);
  member(win.HTMLVideoElement, {
    requestPictureInPicture() {
      return promised(() => {
        const m = V_(this), { s } = m, d = docState(s);
        if (!can(d)) fail('NotSupportedError', 'There is no small window here');
        if (!permits(d, 'picture-in-picture')) fail('SecurityError', 'The page around this one does not allow it');
        if (m.ready === 0) no('Nothing is known of the film yet');
        if (!m.shows) no('There is no picture in it');
        if (barred(s)) no('This film does not want it');
        if (!X.pip || X.pip.d !== d) { if (!userActive()) fail('NotAllowedError', 'Only after the user has pressed something'); usedUp(); }
        return new Promise((ok, bad) => addTimer(() => {
          if (!alive_(d) || barred(s)) { bad(new DOMException('This film does not want it', 'InvalidStateError')); return; }
          if (X.pip?.s === s) { ok(X.pip.w); return; }
          if (X.pip) S(X.pip.d.view).api.leaveSmall();
          const size = hFull('pip', s.id, m.w, m.h);
          if (!size) { bad(new DOMException('The small window cannot be shown', 'NotSupportedError')); return; }
          const w = brand(oCreate(PictureInPictureWindow.prototype), { listeners: null, width: Math.round(size[0]), height: Math.round(size[1]) });
          S(w).self = w;
          X.pip = { s, d, w };
          s.pip = true;
          tellOpen(s);
          if (!S(win).pipEnd) S(win).ending.add((S(win).pipEnd = () => { if (X.pip?.d === S(document)) leaveSmall(true); }));
          tell(s, 'enterpictureinpicture', w);
          ok(w);
        }, 0, false, []));
      });
    },
    get disablePictureInPicture() { return barred(V_(this).s); },
    set disablePictureInPicture(v) { const { s } = V_(this); if (v) { changeAttr(s, null, null, 'disablepictureinpicture', ''); if (X.pip?.s === s) leaveSmall(); } else dropAttr(s, null, 'disablepictureinpicture'); },
  });
  handlerAccessors(win.HTMLVideoElement.prototype, ['enterpictureinpicture', 'leavepictureinpicture']);
  const smallIn = (root, d) => { const p = X.pip; if (!p || p.d !== d) return null; if (root.k !== DOCUMENT && !connected(S(root.host))) return null; const x = retarget(p.s.self, root.self); return S(x).k === ELEMENT && (root.k === DOCUMENT || rootState(S(x)) === root) ? x : null; };
  member(Document, {
    get pictureInPictureEnabled() { const d = D(this); return can(d) && permits(d, 'picture-in-picture'); },
    get pictureInPictureElement() { const d = D(this); return smallIn(d, d); },
    exitPictureInPicture() { return promised(() => { const d = D(this); if (X.pip?.d !== d) no('No film of this page is in the small window'); return new Promise((ok) => addTimer(() => { if (X.pip?.d === d) leaveSmall(); ok(); }, 0, false, [])); }); },
  });
  member(ShadowRoot, { get pictureInPictureElement() { const r = N(this); return smallIn(r, docState(r)); } });
  Object.assign(S(win).api, { leaveSmall, smallSized(w, h) { const s = S(X.pip.w); if (s.width === w && s.height === h) return; s.width = w; s.height = h; dispatch(s, X.pip.w, makeEvent(Event, 'resize')); } });
  if (!frame) hOn('small', (w, h) => { if (X.pip) { const { api } = S(X.pip.d.view); if (w > 0 && h > 0) api.smallSized(Math.round(w), Math.round(h)); else api.leaveSmall(); } });

  // ---- each picture of a film. `m.calls` = { next: number, list: number → callback, shown, count, planned }

  member(win.HTMLVideoElement, {
    requestVideoFrameCallback(callback) {
      const m = V_(this);
      if (arguments.length < 1) few(1, 0);
      if (typeof callback !== 'function') throw new TypeError('not a function');
      const c = (m.calls ??= { next: 0, list: new Map(), shown: '', count: 0, planned: false });
      c.list.set(++c.next, callback);
      frameCalls(m);
      return c.next;
    },
    cancelVideoFrameCallback(handle) { const m = V_(this); if (arguments.length < 1) few(1, 0); m.calls?.list.delete(handle >>> 0); },
  });
}
/** Is there a new picture to tell of? Looked at before a frame is drawn, as long as somebody waits and the film goes. */
function frameCalls(m) {
  const c = m.calls;
  // (Asked for in one of these callbacks: at the next frame.)
  if (X.early !== undefined) { if (!c.later) { c.later = true; addTimer(() => { c.later = false; frameCalls(m); }, 1, false, []); } return; }
  if (c.planned || c.list.size === 0 || m.ready < 2 || !m.shows || (!m.runs && c.shown === `${m.gen} ${mediaAt(m)}`)) return;
  c.planned = true;
  beforeFrame(() => {
    c.planned = false;
    if (S(win).dead || c.list.size === 0 || m.ready < 2) return;
    if (X.frameAt !== X.early) { X.frameAt = X.early; X.frameNow = hNow(); }
    const at = mediaAt(m), now = performanceNow(X.frameNow), shown = `${m.gen} ${at}`;
    if (c.shown !== shown) {
      c.shown = shown;
      const list = [...c.list], about = { presentationTime: now, expectedDisplayTime: now, width: m.w, height: m.h, mediaTime: at, presentedFrames: ++c.count, processingDuration: 0 };
      for (const [n, f] of list) if (c.list.delete(n)) try { rApply(f, m.s.self, [now, { ...about }]); } catch (x) { reportException(x, homeOf(f)); }
    }
    frameCalls(m);
  });
}
