// The screen and the time of the page: scroll and resize events, media queries (Media Queries 4, CSSOM View),
// performance (User Timing, Performance Timeline) and small objects that sites look for.

// ---- scrolling (CSSOM View 12)

/** Moves a scrolled box (id) or the page (null); the events come if it really moved. `by` = a relative scroll (the page
 *  engine remembers which way it went, for `scroll-state(scrolled)`). */
function scrollBox(id, x, y, by = false) {
  const before = hScroll(id);
  hSetScroll(id, x, y, by);
  const after = hScroll(id);
  if (after[0] !== before[0] || after[1] !== before[1]) scrolled(id);
}
/** "Run the scroll steps": one `scroll` per frame for each box that moved, `scrollend` when it stops. */
function scrolled(id) {
  lookSoon();
  if (X.animationKits !== undefined) for (const k of X.animationKits) k.scrolled();
  const key = id ?? S(document).id, at = X.scrolling.get(key);
  if (at) { at.again = true; return; }
  const s = { again: false };
  X.scrolling.set(key, s);
  const target = () => wrap(key);
  const tell = (type) => fireOn(target(), type, { bubbles: hKind(key) === DOCUMENT });
  const step = () => {
    X.version++;
    s.again = false;
    tell('scroll');
    addTimer(() => { if (s.again) { step(); return; } X.scrolling.delete(key); if (hKind(key) === DOCUMENT || connected(S(wrap(key)))) tell('scrollend'); }, 100, false, []);
  };
  addTimer(step, 16, false, []);
}
// ---- media queries

const mediaLists = [];
/** (How it is read and answered: medii.rs.) */
const matchesMedia = (text) => { const [w, h] = hViewport(); return hMediaMatches(text, w, h, screen.width, screen.height, hFull('ratio'), S(win).dead || fullElement(topDocument(S(document))) === null ? 'browser' : 'fullscreen', X.onPaper ? 'print' : 'screen'); };
class MediaQueryList extends EventTarget {
  constructor() { illegal(); }
  get media() { return S(this).media; }
  get matches() { return matchesMedia(S(this).media); }
  addListener(f) { if (f) this.addEventListener('change', f); }
  removeListener(f) { if (f) this.removeEventListener('change', f); }
}
handlerAccessors(MediaQueryList.prototype, ['change']);
idl(MediaQueryList);
class MediaQueryListEvent extends Event {
  constructor(type, init = undefined) { super(type, init); const d = dict(init); S(this).media = d.media === undefined ? '' : str(d.media); S(this).matches = !!d.matches; }
  get media() { return S(this).media; }
  get matches() { return S(this).matches; }
}
idl(MediaQueryListEvent);

const mediaHeard = new Set();
function matchMedia(q) {
  if (arguments.length < 1) few(1, arguments.length);
  const s = { listeners: null, media: hMediaTexts(str(q)).join(', ') }, m = brand(oCreate(MediaQueryList.prototype), s);
  s.last = matchesMedia(s.media);
  mediaLists.push(new WeakRef(m));
  // Who listens has to hear, even if nobody holds the list.
  s.onListen = () => { mediaHeard.add(m); S(win).watchSize?.(); };
  return m;
}
/** The window has another size (or another page engine setting changed). */
function resized() {
  if (S(win).dead) return;
  X.version++;
  S(win).api.viewResized?.();
  fireOn(win, 'resize');
  mediaChanged();
  fireOn(visualViewport, 'resize');
}
function mediaChanged() {
  for (const ref of [...mediaLists]) {
    const m = ref.deref();
    if (!m) { mediaLists.splice(mediaLists.indexOf(ref), 1); continue; }
    const s = S(m), now = matchesMedia(s.media);
    if (now !== s.last) { s.last = now; dispatch(s, m, makeEvent(MediaQueryListEvent, 'change', { media: s.media, matches: now })); }
  }
}
(X.resized ??= []).push(resized);

// ---- Element.matchContainer (CSS Conditional 5, CSSWG proposal PR 13551)

/** The answer of a container query for an element, now: the containers around it, as `@container` rules see them. */
class ContainerQueryList extends EventTarget {
  constructor() { illegal(); }
  get query() { return S(this).query; }
  get matches() { return containerHolds(S(this)); }
  addListener(f) { if (f) this.addEventListener('change', f); }
  removeListener(f) { if (f) this.removeEventListener('change', f); }
}
handlerAccessors(ContainerQueryList.prototype, ['change']);
idl(ContainerQueryList);
const containerHeard = new Set();
/** An element out of the page has no container. */
const containerHolds = (s) => connected(s.el) && hContainerMatches(s.el.id, s.query) === true;
member(Element, {
  matchContainer(query) {
    if (arguments.length < 1) few(1, arguments.length);
    const el = E(this), t = hContainerText(str(query));
    if (t === null) fail('SyntaxError', `'${str(query)}' is not a container query`);
    const s = { listeners: null, query: t[0], el }, m = brand(oCreate(ContainerQueryList.prototype), s);
    s.last = containerHolds(s);
    // Who listens has to hear, even if nobody holds the list: looked at before each frame is drawn.
    s.onListen = () => { containerHeard.add(m); watchContainers(); };
    return m;
  },
});
/** Before each frame, while somebody listens: a `change` for each list whose answer is not what it was at the last frame. */
function watchContainers() {
  if (X.containerWatch) return;
  X.containerWatch = true;
  const look = () => {
    X.containerWatch = false;
    for (const m of [...containerHeard]) {
      const s = S(m);
      if (!s.listeners || s.listeners.length === 0) { containerHeard.delete(m); continue; }
      // (In a document that is not fully active nothing is drawn: nothing is told either.)
      if (!alive_(docState(s.el))) continue;
      const now = containerHolds(s);
      if (now !== s.last) { s.last = now; dispatch(s, m, makeEvent(Event, 'change', {})); }
    }
    if (containerHeard.size > 0) { X.containerWatch = true; beforeFrame(look); }
  };
  beforeFrame(look);
}

class VisualViewport extends EventTarget {
  constructor() { illegal(); }
  get offsetLeft() { return 0; } get offsetTop() { return 0; } get pageLeft() { return hScroll(pageKey())[0]; } get pageTop() { return hScroll(pageKey())[1]; }
  get width() { return hViewport()[0]; } get height() { return hViewport()[1]; } get scale() { return 1; }
}
handlerAccessors(VisualViewport.prototype, ['resize', 'scroll', 'scrollend']);
idl(VisualViewport);
const visualViewport = brand(oCreate(VisualViewport.prototype), { listeners: null });
class Screen {
  constructor() { illegal(); }
  get width() { S(this); return hPageView()[0]; } get height() { return hPageView()[1]; } get availWidth() { return hPageView()[0]; } get availHeight() { return hPageView()[1]; }
  get colorDepth() { return 24; } get pixelDepth() { return 24; } get availLeft() { return 0; } get availTop() { return 0; }
}
idl(Screen);
const screen = brand(oCreate(Screen.prototype), {});

// ---- small things sites ask about

// ARIA attributes as properties (WAI-ARIA 1.3, "ARIAMixin"): null = no attribute.
const ARIA = ('Atomic AutoComplete BrailleLabel BrailleRoleDescription Busy Checked ColCount ColIndex ColIndexText ColSpan Current Description Disabled Expanded HasPopup Hidden Invalid KeyShortcuts Label Level Live Modal MultiLine MultiSelectable '
  + 'Orientation Placeholder PosInSet Pressed ReadOnly Relevant Required RoleDescription RowCount RowIndex RowIndexText RowSpan Selected SetSize Sort ValueMax ValueMin ValueNow ValueText').split(' ').map((n) => [`aria${n}`, `aria-${lower(n)}`]);
ARIA.push(['role', 'role']);
const ariaMember = (p, a) => ({ get [p]() { return hAttr(E(this).id, a); }, set [p](v) { const s = E(this); if (v === null || v === undefined) dropAttr(s, null, a); else changeAttr(s, null, null, a, str(v)); } });
// (Not in a worker: it shows no element.)
if (!frame?.worker) for (const [prop, attr] of ARIA) newRealm.mix(Element.prototype, ariaMember(prop, attr));
// The same for those that name other elements (HTML 2.6.1, "reflecting … elements"): [property, attribute, a list?].
const ARIA_LINKS = 'ActiveDescendant Actions Controls DescribedBy Details ErrorMessage FlowTo LabelledBy Owns'.split(' ').map((n) => [`aria${n}Element${n === 'ActiveDescendant' ? '' : 's'}`, `aria-${lower(n)}`, n !== 'ActiveDescendant']);
for (const l of ARIA_LINKS) knownAttrs.set(l[1], 1);
/** The elements that `attr` of `s` names: those given by a script as long as they can be reached, else by number; null = no such attribute. */
function ariaRefs(s, attr) {
  const given = s.refs?.get(attr) ?? (hAttr(s.id, attr) === null && s.internals ? S(s.internals).refs?.get(attr) : undefined);
  if (given !== undefined) return (branded(given) ? [given] : given).filter((x) => { const root = rootState(S(x)); for (let r = rootState(s); ; r = rootState(S(r.host))) { if (r === root) return true; if (!r.host) return false; } });
  const t = hAttr(s.id, attr);
  if (t === null) return null;
  const root = rootState(s), out = [];
  for (const id of t.split(/[\t\n\f\r ]+/)) { const x = id === '' ? null : firstById(root, id); if (x !== null) out.push(x); }
  return out;
}
/** A list is the same object as long as the same elements are in it. */
function sameList(s, attr, l) {
  const was = s.refLists?.get(attr);
  if (l === null) { s.refLists?.delete(attr); return null; }
  if (was && was.length === l.length && was.every((x, i) => x === l[i])) return was;
  const now = Object.freeze([...l]);
  (s.refLists ??= new Map()).set(attr, now);
  return now;
}
function elementsGiven(v) {
  if ((typeof v !== 'object' && typeof v !== 'function') || typeof v[Symbol.iterator] !== 'function') throw new TypeError('not a list of elements');
  const l = [...v];
  for (const x of l) if (!branded(x) || S(x).k !== ELEMENT) throw new TypeError('not an Element');
  return l;
}
if (!frame?.worker) for (const [prop, attr, many] of ARIA_LINKS) {
  newRealm.mix(Element.prototype, many ? {
    get [prop]() { const s = E(this); return sameList(s, attr, ariaRefs(s, attr)); },
    set [prop](v) {
      const s = E(this);
      if (v === null || v === undefined) { s.refs?.delete(attr); dropAttr(s, null, attr); return; }
      const l = elementsGiven(v);
      changeAttr(s, null, null, attr, '');
      (s.refs ??= new Map()).set(attr, l);
    },
  } : { get [prop]() { return elementRef(E(this), attr); }, set [prop](v) { setElementRef(E(this), attr, v); } });
}
ariaInside();
member(Element, {
  checkVisibility(options = undefined) {
    const s = E(this), d = dict(options);
    if (!connected(s) || hRects(s.id).length === 0 && getComputedStyleOf(this).display === 'none') return false;
    for (let x = shownParent(s); x; x = shownParent(x)) if (x.k === ELEMENT && (hStyle(x.id, 'content-visibility') ?? '') === 'hidden') return false;
    const style = getComputedStyleOf(this);
    if ((d.visibilityProperty || d.checkVisibilityCSS) && style.visibility !== '' && style.visibility !== 'visible') return false;
    return !((d.opacityProperty || d.checkOpacity) && style.opacity === '0');
  },
});
const getComputedStyleOf = (el) => win.getComputedStyle(el);

/** What the user may be asked for. The page engine knows the answers (`Pagina::permission`); frames also need the word of the page around them. */
const PERMISSIONS = new Set(('accelerometer ambient-light-sensor background-fetch background-sync bluetooth camera clipboard-read clipboard-write display-capture fullscreen geolocation gyroscope keyboard-lock local-fonts magnetometer microphone midi nfc notifications ' +
  'persistent-storage pointer-lock push screen-wake-lock speaker-selection storage-access window-management xr-spatial-tracking').split(' '));
const permissionState = (name) => { const d = S(document); return !S(win).worker && name in FEATURES && !permits(d, name) ? 'denied' : hFull('permission', originText(d), name); };
/** What a page is told: that the user has said no to its cookies stays hidden. */
const permissionSaid = (name) => { const v = permissionState(name); return v === 'denied' && name === 'storage-access' ? 'prompt' : v; };
class PermissionStatus extends EventTarget { constructor() { illegal(); } get state() { return S(this).state; } get name() { return S(this).name; } }
handlerAccessors(PermissionStatus.prototype, ['change']);
idl(PermissionStatus);
const permissionsSeen = [], permissionsHeard = new Set();
class Permissions {
  constructor() { illegal(); }
  async query(permissionDesc) {
    if (!branded(this)) illegal();
    if (arguments.length < 1) few(1, arguments.length);
    if (typeof permissionDesc !== 'object' || permissionDesc === null) throw new TypeError('not an object');
    const word = () => { const v = permissionDesc.name; if (v === undefined) throw new TypeError('`name` is missing'); return str(v); }, name = word();
    if (!S(win).worker && !alive_(S(document))) fail('InvalidStateError', 'The document is not shown');
    if (!PERMISSIONS.has(name)) throw new TypeError(`'${name}' is not a permission`);
    // (Read again as the kind of its name.)
    word();
    if (name === 'midi') void permissionDesc.sysex; else if (name === 'push') void permissionDesc.userVisibleOnly; else if (name === 'camera') void permissionDesc.panTiltZoom; else if (name === 'fullscreen') void permissionDesc.allowWithoutGesture;
    const s = { listeners: null, name, state: permissionSaid(name) }, o = brand(oCreate(PermissionStatus.prototype), s);
    permissionsSeen.push(new WeakRef(o));
    if (permissionsSeen.length > 200) permissionsSeen.splice(0, permissionsSeen.length, ...permissionsSeen.filter((r) => r.deref()));
    // Who listens has to hear, even if nobody holds it.
    s.onListen = () => permissionsHeard.add(o);
    return o;
  }
}
/** The user has changed his mind about something. */
function permissionsChanged() {
  for (const r of permissionsSeen) {
    const o = r.deref(), s = o && S(o);
    if (!s) continue;
    const now = permissionSaid(s.name);
    if (now !== s.state) { s.state = now; addTimer(() => dispatch(s, o, makeEvent(Event, 'change')), 0, false, []); }
  }
  permissionAnswered();
}
idl(Permissions);
const permissions = brand(oCreate(Permissions.prototype), {});
class UserActivation { constructor() { illegal(); } get isActive() { return userActive(); } get hasBeenActive() { return !!X.everByUser || !!X.byUser; } }
idl(UserActivation);
const userActivation = brand(oCreate(UserActivation.prototype), {});

class Scheduler {
  constructor() { illegal(); }
  postTask(f, options = undefined) {
    const d = dict(options), p = Promise.withResolvers(), { signal } = d;
    if (signal?.aborted) return Promise.reject(signal.reason);
    const id = addTimer(() => { try { p.resolve(f()); } catch (x) { p.reject(x); } }, Math.max(0, +d.delay || 0), false, []);
    signal?.addEventListener('abort', () => { timers.delete(id); p.reject(signal.reason); });
    return p.promise;
  }
  yield() { return new Promise((ok) => { addTimer(() => ok(undefined), 0, false, []); }); }
}
idl(Scheduler);
const scheduler = brand(oCreate(Scheduler.prototype), {});
