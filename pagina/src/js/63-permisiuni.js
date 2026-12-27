// What a page lets its frames do (Permissions Policy), the whole screen (Fullscreen API), the caught mouse (Pointer Lock 2).

// ---- Permissions Policy. A document keeps `permissions` (its header), `permissionsSaid` (the header that only reports) and
// `container`: what its frame said when the document was made

/** The features known here: true = every frame has them unless somebody says no ("*"), false = only those of the same site ("self"). */
const FEATURES = {
  __proto__: null, autoplay: false, camera: false, 'clipboard-read': false, 'clipboard-write': false, 'deferred-fetch': false, 'deferred-fetch-minimal': true, 'display-capture': false, 'focus-without-user-activation': true, fullscreen: false, gamepad: false,
  geolocation: false, 'identity-credentials-get': false, 'local-fonts': false, microphone: false, 'picture-in-picture': true, 'publickey-credentials-create': false, 'publickey-credentials-get': false, 'screen-wake-lock': false, 'speaker-selection': false, 'storage-access': true, 'sync-xhr': true, unload: true, 'web-share': false,
};
/** A dictionary of Structured Fields (RFC 8941 4.2.2), with tokens, strings, numbers and lists of them: Map name → [values, parameters]; null = broken. */
function readDictionary(t) {
  let i = 0;
  const broken = {}, out = new Map(), take = (re) => { re.lastIndex = i; const m = re.exec(t); if (m === null) throw broken; i = re.lastIndex; return m; };
  const item = () => {
    if (t[i] === '"') return { text: take(/"((?:[ !#-[\]-~]|\\["\\])*)"/y)[1].replace(/\\(.)/g, '$1') };
    if (t[i] === '?') return { flag: take(/\?([01])/y)[1] === '1' };
    if (/[-0-9]/.test(t[i] ?? '')) return { number: +take(/-?\d+(?:\.\d+)?/y)[0] };
    return { token: take(/[A-Za-z*][!#$%&'*+\-.^_`|~0-9A-Za-z:/]*/y)[0] };
  };
  const extras = () => { const p = new Map(); while (t[i] === ';') { i++; take(/ */y); const k = take(/[a-z*][a-z0-9_.*-]*/y)[0]; let v = { flag: true }; if (t[i] === '=') { i++; v = item(); } p.set(k, v); } return p; };
  try {
    take(/ */y);
    while (i < t.length) {
      const k = take(/[a-z*][a-z0-9_.*-]*/y)[0];
      let values = [{ flag: true }];
      if (t[i] === '=') {
        i++;
        if (t[i] === '(') {
          i++; values = [];
          for (;;) { take(/ */y); if (t[i] === ')') { i++; break; } values.push(item()); extras(); if (t[i] !== ' ' && t[i] !== ')') throw broken; }
        } else values = [item()];
      }
      out.delete(k);
      out.set(k, [values, extras()]);
      take(/[ \t]*/y);
      if (i >= t.length) break;
      take(/,[ \t]*/y);
      if (i >= t.length) throw broken;
    }
  } catch (x) { if (x === broken) return null; throw x; }
  return out;
}
/** One place of a list: an origin, "https:", "https://*.site.ro", "https://site.ro:*"; null = not understood. */
function originPlace(t) {
  if (/^(?:https?|wss?):$/i.test(t)) return lower(t);
  const m = /^((?:https?|wss?):\/\/)(\*|(?:\*\.)?[a-z0-9_-]+(?:\.[a-z0-9_-]+)*)(:(?:\d+|\*))?\/?$/i.exec(t);
  if (t.includes('*')) return m === null ? null : lower(m[1] + m[2] + (m[3] ?? ''));
  const o = hUrlParse(t, null)?.[ORIGIN];
  return o === undefined || o === 'null' ? null : o;
}
/** Is `origin` one of the places of `list` ({ all, self, places })? `self` = the origin for which 'self' stands. */
function placeFits(list, origin, self) {
  if (list.all || (list.self && origin === self)) return true;
  if (origin.startsWith('null:') || list.places.length === 0) return false;
  const p = hUrlParse(origin, null) ?? [];
  return list.places.some((x) => {
    if (x === origin || x === p[PROTOCOL]) return true;
    const m = x.includes('*') ? /^([a-z]+:)\/\/([^:]*)(?::(.*))?$/.exec(x) : null;
    return m !== null && m[1] === p[PROTOCOL] && hostFits(m[2], p[HOSTNAME]) && portFits(m[3], p);
  });
}
/** "Parse policy from header": feature → its list; undefined = there is none. */
function permissionsIn(text) {
  const d = text === null || text === undefined ? null : readDictionary(text);
  if (d === null) return undefined;
  const out = { __proto__: null };
  for (const [k, [values, extra]] of d) if (k in FEATURES) {
    const list = out[k] = { all: false, self: false, places: [], to: extra.get('report-to')?.token };
    for (const v of values) { if (v.token === '*') list.all = true; else if (v.token === 'self') list.self = true; else if (v.text !== undefined) { const p = originPlace(v.text); if (p !== null) list.places.push(p); } }
  }
  return out;
}
/** The `allow` attribute of a frame, with the old `allowfullscreen`: feature → its list. */
function allowedBy(allow, full) {
  const out = { __proto__: null };
  for (const part of (allow ?? '').split(';')) {
    const [name, ...words] = part.split(/[\t\n\f\r ]+/).filter((x) => x !== ''), k = name === undefined ? '' : lower(name);
    if (!(k in FEATURES)) continue;
    const list = out[k] = { all: false, self: false, source: words.length === 0, places: [] };
    for (const w of words) { const x = lower(w); if (x === '*') list.all = true; else if (x === "'self'") list.self = true; else if (x === "'src'") list.source = true; else if (x[0] !== "'") { const p = originPlace(w); if (p !== null && !p.includes('*')) list.places.push(p); } }
    // (Who names everybody says no more than that.)
    if (list.all) list.places = [];
  }
  if (full && !out.fullscreen) out.fullscreen = { all: true, self: false, source: false, places: [] };
  return out;
}
/** Where a frame wants to show pages from: the "declared origin" of its element. */
function frameOrigin(s) {
  const d = docState(s), box = hAttr(s.id, 'sandbox');
  if (box !== null && !lower(box).split(/[\t\n\f\r ]+/).includes('allow-same-origin')) return 'null:frame';
  const src = hAttr(s.id, 'src');
  if (hAttr(s.id, 'srcdoc') !== null || !src) return originOf(d);
  const p = hUrlParse(docResolve(src, d) ?? '', null);
  return p === null || p[PROTOCOL] === 'about:' ? originOf(d) : p[ORIGIN] === 'null' ? 'null:frame' : p[ORIGIN];
}
/** "Define an inherited policy for feature in container at origin". `c` = { up: the document around, allow, full, source: the declared origin, own: it shows what `src` asked for }. */
function passedOn(c, k, origin) {
  const { up } = c, here = originOf(up), said = up.permissions?.[k];
  if (!permits(up, k) || (said && !placeFits(said, origin, here))) return false;
  const list = (c.lists ??= allowedBy(c.allow, c.full))[k];
  if (list) return placeFits(list, origin, here) || (list.source && (origin === c.source || c.own));
  return FEATURES[k] || (origin === here && c.source === here);
}
/** "Is feature enabled in document for origin?" */
function permits(d, k, origin = undefined) {
  const c = d.container, own = originOf(d);
  if (c && !((c.seen ??= { __proto__: null })[k] ??= passedOn(c, k, own))) return false;
  const said = d.permissions?.[k];
  return said ? placeFits(said, origin ?? own, own) : origin === undefined || FEATURES[k] || origin === own;
}
/** A new document in a frame (or a tab) gets what its frame and its headers give it. */
function givePermissions(s, d, headers) {
  if (headers) { d.permissions = permissionsIn(headerOf(headers, 'permissions-policy')); d.permissionsSaid = permissionsIn(headerOf(headers, 'permissions-policy-report-only')); }
  if (!s || s.tab) return;
  const plain = s.local === 'iframe', allow = plain ? hAttr(s.id, 'allow') : null;
  d.container = { up: docState(s), allow, full: plain && hAttr(s.id, 'allowfullscreen') !== null, source: plain ? frameOrigin(s) : originOf(d), own: allow !== null && !!s.entry && s.entry.by === docState(s) };
}
/** May a script of document `d` use this now? The page hears of it when not. */
function useFeature(d, k) {
  const ok = permits(d, k), said = d.permissionsSaid?.[k];
  if (!ok) tellPermission(d, k, 'enforce', d.permissions?.[k]?.to); else if (said && !placeFits(said, originOf(d), originOf(d))) tellPermission(d, k, 'report', said.to);
  return ok;
}
function tellPermission(d, k, disposition, to) {
  const [, line, column, file] = /^(\d+) (\d+) (.*)$/s.exec(newRealm.where(undefined, true) ?? '') ?? [null, null, null, null];
  hLog(`Permissions-Policy${disposition === 'report' ? ' (report only)' : ''}: ${k} is not allowed here`);
  if (alive_(d)) S(d.view).api.reportOf('permissions-policy-violation', { featureId: k, sourceFile: file ? reportUrl(file) : null, lineNumber: line === null ? null : +line, columnNumber: column === null ? null : +column, disposition, allowAttribute: null, srcAttribute: null }, to === undefined ? undefined : d.endpoints?.get(to));
}

/** May the scripts of window `w` move the focus? A frame that may not needs the user's press, or the focus already inside it. */
function mayFocus(w) {
  const d = S(S(w).api.document);
  if (permits(d, 'focus-without-user-activation') || activeIn(w)) return true;
  for (let x = X.focused; x && alive_(x); ) { if (x === d) return true; const f = frameOf(x); x = f ? docState(f) : null; }
  return false;
}

/** `document.permissionsPolicy` (state { d }) and that of a frame (state { s }): what its next page would get. */
class PermissionsPolicy {
  constructor() { illegal(); }
  allowsFeature(feature, origin = undefined) {
    const p = S(this), k = str(feature), o = origin === undefined ? undefined : hUrlParse(str(origin), null)?.[ORIGIN];
    if (arguments.length < 1) few(1, arguments.length);
    if (!(k in FEATURES) || (origin !== undefined && (o === undefined || o === 'null'))) return false;
    if (p.d) return permits(p.d, k, o);
    return passedOn(frameNow(p.s), k, o ?? frameOrigin(p.s));
  }
  features() { S(this); return Object.keys(FEATURES); }
  allowedFeatures() { const p = S(this), c = p.d ? null : frameNow(p.s), o = p.d ? '' : frameOrigin(p.s); return Object.keys(FEATURES).filter((k) => (p.d ? permits(p.d, k) : passedOn(c, k, o))); }
  getAllowlistForFeature(feature) {
    if (arguments.length < 1) few(1, arguments.length);
    const p = S(this), k = str(feature);
    if (!(k in FEATURES)) return [];
    const d = p.d ?? docState(p.s), own = originText(d);
    if (!p.d) { const c = frameNow(p.s), l = allowedBy(c.allow, c.full)[k]; return !passedOn(c, k, c.source) ? [] : l ? (l.all ? ['*'] : [...new Set([...(l.self ? [own] : []), ...(l.source ? [c.source.startsWith('null:') ? 'null' : c.source] : []), ...l.places])]) : FEATURES[k] ? ['*'] : [own]; }
    if (!permits(d, k) && !d.permissions?.[k]) return [];
    const l = d.permissions?.[k] ?? { all: FEATURES[k], self: true, places: [] };
    return l.all ? ['*'] : [...new Set([...(l.self ? [own] : []), ...l.places.toSorted()])];
  }
}
idl(PermissionsPolicy);
const frameNow = (s) => ({ up: docState(s), allow: hAttr(s.id, 'allow'), full: hAttr(s.id, 'allowfullscreen') !== null, source: frameOrigin(s), own: false });
const policyObject = (s, state) => (s.policyObject ??= brand(oCreate(PermissionsPolicy.prototype), state));
member(G.HTMLIFrameElement, { get permissionsPolicy() { const s = E(this); return policyObject(s, { s }); } });

// ---- the whole screen. `s.full` = { lock: the Escape key belongs to the page, frame: asked for on the iframe itself } while
// the element has its "fullscreen flag"; it lives in the top layer of its document

const fullElement = (d) => { const l = d.topLayer; if (l) for (let i = l.length - 1; i >= 0; i--) if (l[i].full) return l[i]; return null; };
const lonelyFull = (d) => d.topLayer !== undefined && d.topLayer.filter((x) => x.full).length === 1;
const frameOf = (d) => (d.view ? S(d.view).frame : null);
const topDocument = (d) => S(S(topOf(d.view)).api.document);
/** Work that does not die with a frame. */
const pageLater = (f) => S(X.windows[0]).api.later(f);
/** May this document have the screen? */
const mayFull = (d) => alive_(d) && hFull('can') && permits(d, 'fullscreen');
/** "Fullscreen element ready check" */
const fullReady = (s) => connected(s) && mayFull(docState(s)) && !(s.ns === HTML && s.pop);
function giveScreen(s, how, d = docState(s)) {
  s.full = how;
  if (how) topLayer(s, true); else { const i = d.topLayer.indexOf(s); if (i >= 0) d.topLayer.splice(i, 1); hTopLayer(d.id, ...d.topLayer.map((x) => x.id)); }
  tellOpen(s);
  // `:fullscreen` is also the host of the shadow tree that holds it.
  const hosts = [], f = fullElement(d);
  if (f && X.shadowsUsed) for (let r = rootState(f); r.host; r = rootState(S(r.host))) hosts.push(S(r.host));
  const old = d.fullHosts ?? [];
  if (hosts.length === 0 && old.length === 0) return;
  d.fullHosts = hosts;
  for (const x of old) if (!hosts.includes(x)) { x.fullHost = false; tellOpen(x); }
  for (const x of hosts) if (!x.fullHost) { x.fullHost = true; tellOpen(x); }
}
/** Has the page asked for the Escape key? What is inside decides. */
function escapeKept(d) { let keep = false; for (let s = fullElement(d); s; s = s.frame ? fullElement(S(S(s.frame).api.document)) : null) keep = s.full.lock; return keep; }
/** The page engine shows what is on top in the document of the tab. */
function tellFull(d) { if (!alive_(d)) return; const t = topDocument(d), s = fullElement(t); hFull('show', s ? s.id : null, escapeKept(t)); }
/** "Run the fullscreen steps": the events come when the next frame is drawn, those of the page before those of its frames. */
function fullEvent(d, type, s) {
  const l = (X.fullEvents ??= []);
  l.push({ d, type, s });
  if (l.length > 1) return;
  S(X.windows[0]).api.beforeFrame(() => {
    const depth = (x) => { let n = 0; for (let f = frameOf(x); f; f = frameOf(docState(f))) n++; return n; };
    const all = X.fullEvents.splice(0).filter((e) => alive_(e.d)).map((e) => [depth(e.d), e]).sort((a, b) => a[0] - b[0]);
    for (const [, e] of all) if (alive_(e.d)) { const t = e.s && connected(e.s) && docState(e.s) === e.d ? e.s : e.d; dispatch(t, t.self, S(e.d.view).api.event('Event', e.type, { bubbles: true, composed: true })); }
  });
}
function askFull(s, options) {
  const o = dict(options), word = (k, or, list) => { const v = o[k] === undefined ? or : str(o[k]); if (!list.includes(v)) throw new TypeError(`'${v}' is not a value of ${k}`); return v; };
  const lock = word('keyboardLock', 'none', ['browser', 'none']) === 'browser';
  word('navigationUI', 'auto', ['auto', 'show', 'hide']);
  // (One screen only, whichever is asked for.)
  void o.screen;
  const d = docState(s), p = Promise.withResolvers();
  if (!alive_(d)) throw new TypeError('The document is not shown');
  const kind = s.ns === HTML ? s.local !== 'dialog' : (s.ns === SVG && s.local === 'svg') || (s.ns === MATHML && s.local === 'math');
  const ok = kind && useFeature(d, 'fullscreen') && fullReady(s) && activeIn(d.view);
  if (ok) usedUp();
  const no = new TypeError(ok || kind ? 'The whole screen is not given to this element now' : 'This kind of element cannot have the whole screen');
  pageLater(() => {
    if (!ok || docState(s) !== d || !fullReady(s)) { fullEvent(d, 'fullscreenerror', s); p.reject(no); return; }
    for (let x = s; x; x = frameOf(docState(x))) {
      const e = docState(x), how = { lock, frame: x === s && x.local === 'iframe' && x.ns === HTML };
      if (fullElement(e) === x) { how.frame ||= x.full.frame; x.full = how; continue; }
      if (e.autoPopovers?.length || e.hintPopovers?.length) dismissUntil(popoverAncestor(x, openPopovers(e, 'hint'), null) ?? popoverAncestor(x, openPopovers(e, 'auto'), null) ?? e, false, true);
      // (A listener may have taken it away.)
      if (connected(x) && docState(x) === e) giveScreen(x, how);
      fullEvent(e, 'fullscreenchange', x);
    }
    tellFull(d);
    p.resolve(undefined);
  });
  return p.promise;
}
/** "Collect documents to unfullscreen" */
function fullDocuments(d) {
  const out = [d];
  for (let x = d; lonelyFull(x); ) { const f = frameOf(x); if (!f || f.full?.frame) break; out.push((x = docState(f))); }
  return out;
}
/** "Exit fullscreen": `then` is called when it is done. */
function leaveFull(d, then = undefined, removed = false) {
  const top = topDocument(d), whole = fullDocuments(d).includes(top) && lonelyFull(top), from = whole ? top : d;
  pageLater(() => {
    if (alive_(from) && (removed || fullElement(from) !== null)) {
      const out = new Map(), inside = (x) => { for (const f of childFrames(x)) { const c = S(S(f.frame).api.document); if (fullElement(c)) out.set(c, true); inside(c); } };
      for (const x of fullDocuments(from)) out.set(x, whole);
      inside(from);
      for (const [x, all] of out) {
        const s = fullElement(x);
        // (When what had the screen left the page, only the document hears of it.)
        fullEvent(x, 'fullscreenchange', removed && x === d ? null : s);
        if (all) { for (const y of (x.topLayer ?? []).filter((z) => z.full)) giveScreen(y, null, x); } else if (s) giveScreen(s, null, x);
      }
      tellFull(from);
    }
    then?.();
  });
}
/** "Fully exit fullscreen" (the user wants out, the page goes away). */
function leaveAllFull(d) {
  const s = fullElement(d);
  if (s === null) return false;
  for (const x of d.topLayer.filter((y) => y.full && y !== s)) giveScreen(x, null, d);
  leaveFull(d);
  return true;
}
/** Elements that had the screen have left the document `d` (or it goes away). */
function fullRemoved(d, gone) {
  const s = fullElement(d);
  if (s !== null && gone(s)) leaveFull(d, undefined, true);
  for (const x of (d.topLayer ?? []).filter((y) => y.full && gone(y))) giveScreen(x, null, d);
}
/** `document.fullscreenElement` and the like: element `s` as it is seen in the tree `root`. */
const shownIn = (root, s) => { if (!s || !connected(s)) return null; const x = retarget(s.self, root.self); return S(x).id !== undefined && rootState(S(x)) === root ? x : null; };
/** Operations that answer with a promise never throw. */
const promised = (f) => { try { return Promise.resolve(f()); } catch (x) { return Promise.reject(x); } };

// ---- the caught mouse. `X.lock` = { s, d, raw, x, y: where the pointer stays } while an element has it

function askLock(s, options) {
  const raw = !!dict(options).unadjustedMovement, d = docState(s), p = Promise.withResolvers();
  const no = (name, text) => { const x = new DOMException(text, name); pageLater(() => { if (alive_(d)) lockEvent(d, 'pointerlockerror'); p.reject(x); }); return p.promise; };
  if (!alive_(d) || !connected(s)) return no('WrongDocumentError', 'The element is not in a page that is shown');
  if (!allows(d, 'allow-pointer-lock')) return no('SecurityError', 'The frame may not catch the mouse');
  if (X.lock && X.lock.d !== d) return no('InUseAttributeError', 'Another page has the mouse');
  if (!X.lock && !activeIn(d.view)) return no('NotAllowedError', 'The user has not asked for it');
  X.openUsed = true;
  pageLater(() => {
    const was = X.lock;
    if (!alive_(d) || !connected(s) || docState(s) !== d) { if (alive_(d)) lockEvent(d, 'pointerlockerror'); p.reject(new DOMException('The element has left the page', 'WrongDocumentError')); return; }
    if ((!was || was.raw !== raw) && !hFull('mouse', true, raw)) { lockEvent(d, 'pointerlockerror'); p.reject(new DOMException('The mouse cannot be caught here', 'NotSupportedError')); return; }
    X.lock = { s, d, raw, x: was?.x ?? X.pointers.get(1).x, y: was?.y ?? X.pointers.get(1).y };
    if (!was || was.s !== s || was.raw !== raw) lockEvent(d, 'pointerlockchange');
    p.resolve(undefined);
  });
  return p.promise;
}
const lockEvent = (d, type) => dispatch(d, d.self, S(d.view).api.event('Event', type, {}));
/** The mouse is free again. */
function freeMouse() {
  const l = X.lock;
  if (!l) return false;
  X.lock = null;
  hFull('mouse', false, false);
  pageLater(() => { if (alive_(l.d)) lockEvent(l.d, 'pointerlockchange'); });
  return true;
}

/** Read-only, but writing to it is no error ("LegacyLenientSetter"). */
const lenient = (C, k, get) => oDefine(C.prototype, k, { get: oGetDesc({ get [k]() { return get(this); } }, k).get, set: oGetDesc({ set [k](v) { if (!branded(this)) illegal(); } }, k).set, enumerable: true, configurable: true });
member(Element, {
  requestFullscreen(options = undefined) { return promised(() => askFull(E(this), options)); },
  requestPointerLock(options = undefined) { return promised(() => askLock(E(this), options)); },
});
handlerAccessors(Element.prototype, ['fullscreenchange', 'fullscreenerror']);
member(Element, {
  setPointerCapture(pointerId) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = E(this), p = pointerOf(pointerId | 0);
    if (!connected(s) || X.lock) fail('InvalidStateError', X.lock ? 'The mouse is caught' : 'The element is not in the page');
    if (p.buttons === 0 || p.doc !== docState(s)) return;
    p.hold = this;
    X.pointedAt = [...X.pointedAt, s.id];
  },
  releasePointerCapture(pointerId) { if (arguments.length < 1) few(1, arguments.length); const s = E(this), p = pointerOf(pointerId | 0); if (p.hold === s.self) p.hold = null; },
  hasPointerCapture(pointerId) { if (arguments.length < 1) few(1, arguments.length); const s = E(this), p = X.pointers.get(pointerId | 0); return !!p && p.hold === s.self; },
});
member(Document, {
  get permissionsPolicy() { const d = D(this); return policyObject(d, { d }); },
  get pointerLockElement() { const d = D(this); return X.lock?.d === d ? shownIn(d, X.lock.s) : null; },
  exitFullscreen() { return promised(() => { const d = D(this), p = Promise.withResolvers(); if (!alive_(d) || fullElement(d) === null) throw new TypeError('Nothing has the whole screen'); leaveFull(d, () => p.resolve(undefined)); return p.promise; }); },
  exitPointerLock() { if (X.lock?.d === D(this)) freeMouse(); },
});
lenient(Document, 'fullscreenEnabled', (o) => mayFull(D(o)));
lenient(Document, 'fullscreen', (o) => fullElement(D(o)) !== null);
lenient(Document, 'fullscreenElement', (o) => { const d = D(o); return shownIn(d, fullElement(d)); });
oGetDesc(Document.prototype, Symbol.unscopables).value.fullscreen = true;
lenient(ShadowRoot, 'fullscreenElement', (o) => { const r = N(o); return shownIn(r, fullElement(docState(r))); });
member(ShadowRoot, { get pointerLockElement() { const r = N(this); return X.lock?.d === docState(r) ? shownIn(r, X.lock.s) : null; } });
