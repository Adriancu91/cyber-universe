// The screen and the time of the page: scroll and resize events, media queries (Media Queries 4, CSSOM View),
// performance (User Timing, Performance Timeline) and small objects that sites look for.

// ---- scrolling (CSSOM View 12)

/** Moves a scrolled box (id) or the page (null); the events come if it really moved. */
function scrollBox(id, x, y) {
  const before = hScroll(id);
  hSetScroll(id, x, y);
  const after = hScroll(id);
  if (after[0] !== before[0] || after[1] !== before[1]) scrolled(id);
}
/** scrollTo / scrollBy: (x, y) or { left, top }. */
function boxTo(s, x, y, by) {
  const [a, b] = hScroll(s.id);
  let [l, t] = typeof x === 'object' && x !== null ? [x.left, x.top] : [x, y];
  l = l === undefined ? (by ? 0 : a) : +l || 0; t = t === undefined ? (by ? 0 : b) : +t || 0;
  scrollBox(s.id, by ? a + l : l, by ? b + t : t);
}
/** "Run the scroll steps": one `scroll` per frame for each box that moved, `scrollend` when it stops. */
function scrolled(id) {
  const key = id ?? S(document).id, at = X.scrolling.get(key);
  if (at) { at.again = true; return; }
  const s = { again: false };
  X.scrolling.set(key, s);
  const target = () => wrap(key);
  const tell = (type) => fireOn(target(), type, { bubbles: id === null });
  const step = () => {
    X.version++;
    s.again = false;
    tell('scroll');
    addTimer(() => { if (s.again) { step(); return; } X.scrolling.delete(key); tell('scrollend'); }, 100, false, []);
  };
  addTimer(step, 16, false, []);
}
member(Element, {
  get scrollTop() { return hScroll(E(this).id)[1]; },
  set scrollTop(v) { const s = E(this); scrollBox(s.id, hScroll(s.id)[0], +v || 0); },
  get scrollLeft() { return hScroll(E(this).id)[0]; },
  set scrollLeft(v) { const s = E(this); scrollBox(s.id, +v || 0, hScroll(s.id)[1]); },
});

// ---- media queries

const mediaLists = [];
const mediaLength = (t) => { const m = /^([+-]?[\d.]+)(px|em|rem|in|cm|mm|pt|pc)?$/.exec(t); return m ? m[1] * ({ em: 16, rem: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, pt: 4 / 3, pc: 16 }[m[2]] ?? 1) : NaN; };
const mediaRatio = (t) => { const [a, b = 1] = t.split('/'); return a / b; };
const mediaDensity = (t) => { const m = /^([\d.]+)(dppx|x|dpi|dpcm)$/.exec(t); return m ? m[1] / ({ dpi: 96, dpcm: 96 / 2.54 }[m[2]] ?? 1) : NaN; };
/** Features with sizes: [value, how to read the other side]. */
const MEDIA_RANGES = {
  width: () => [hViewport()[0], mediaLength], height: () => [hViewport()[1], mediaLength], 'device-width': () => [hViewport()[0], mediaLength], 'device-height': () => [hViewport()[1], mediaLength],
  'aspect-ratio': () => [hViewport()[0] / hViewport()[1], mediaRatio], 'device-aspect-ratio': () => [hViewport()[0] / hViewport()[1], mediaRatio],
  resolution: () => [1, mediaDensity], '-webkit-device-pixel-ratio': () => [1, Number], color: () => [8, Number], monochrome: () => [0, Number], 'color-index': () => [0, Number], grid: () => [0, Number],
};
const MEDIA_WORDS = {
  __proto__: null, orientation: () => (hViewport()[1] >= hViewport()[0] ? 'portrait' : 'landscape'), hover: () => 'hover', 'any-hover': () => 'hover', pointer: () => 'fine', 'any-pointer': () => 'fine',
  'prefers-color-scheme': () => 'light', 'prefers-reduced-motion': () => 'no-preference', 'prefers-reduced-transparency': () => 'no-preference', 'prefers-contrast': () => 'no-preference', 'forced-colors': () => 'none', 'inverted-colors': () => 'none',
  update: () => 'fast', 'overflow-block': () => 'scroll', 'overflow-inline': () => 'scroll', scripting: () => 'enabled', 'color-gamut': () => 'srgb', 'display-mode': () => 'browser', 'dynamic-range': () => 'standard',
};
const COMPARE = { '<': (a, b) => a < b, '<=': (a, b) => a <= b, '>': (a, b) => a > b, '>=': (a, b) => a >= b, '=': (a, b) => a === b };
/** One feature without its parentheses: true, false or null (unknown). */
function mediaFeature(t) {
  let m = /^(min-|max-|-webkit-min-|-webkit-max-)?([a-z-]+)\s*(?::\s*(.+))?$/.exec(t);
  if (m) {
    const [, side, name, value] = m, webkit = side?.startsWith('-webkit-'), range = MEDIA_RANGES[webkit ? `-webkit-${name}` : name];
    if (range) {
      const [own, read] = range();
      if (value === undefined) return side ? null : own !== 0;
      const other = read(value.replace(/\s+/g, ''));
      if (Number.isNaN(other)) return null;
      return side === undefined ? Math.abs(own - other) < 1e-9 : side.endsWith('min-') ? own >= other : own <= other;
    }
    const word = MEDIA_WORDS[name]?.();
    if (word === undefined || side) return null;
    return value === undefined ? word !== 'none' && word !== 'no-preference' : word === value;
  }
  // (width >= 600px), (400px <= width <= 700px)
  m = /^([^<>=]+?)\s*(<=|>=|<|>|=)\s*([^<>=]+?)(?:\s*(<=|>=|<|>)\s*([^<>=]+))?$/.exec(t);
  if (!m) return null;
  const own = (a) => MEDIA_RANGES[a] !== undefined, sides = m[4] ? [[m[1], m[2], m[3]], [m[3], m[4], m[5]]] : [[m[1], m[2], m[3]]];
  let ok = true;
  for (const [a, op, b] of sides) {
    if (own(a) === own(b)) return null;
    const [x, read] = MEDIA_RANGES[own(a) ? a : b](), y = read((own(a) ? b : a).replace(/\s+/g, ''));
    if (Number.isNaN(y)) return null;
    ok &&= own(a) ? COMPARE[op](x, y) : COMPARE[op](y, x);
  }
  return ok;
}
/** A condition: features in parentheses joined with `and` / `or`, `not`. */
function mediaCondition(t) {
  t = t.trim();
  const parts = [], joins = [];
  let i = 0;
  if (/^not[\s(]/.test(t)) { const v = mediaCondition(t.slice(3)); return v === null ? null : !v; }
  while (i < t.length) {
    if (t[i] !== '(') return null;
    let depth = 0, j = i;
    for (; j < t.length; j++) { if (t[j] === '(') depth++; else if (t[j] === ')' && --depth === 0) break; }
    if (depth !== 0) return null;
    const inner = t.slice(i + 1, j).trim();
    parts.push(inner[0] === '(' || /^not[\s(]/.test(inner) ? mediaCondition(inner) : mediaFeature(inner));
    const m = /^\s*(?:(and|or)\s*)?/.exec(t.slice(j + 1));
    i = j + 1 + m[0].length;
    if (i < t.length) { if (!m[1]) return null; joins.push(m[1]); }
  }
  if (parts.length === 0 || new Set(joins).size > 1) return null;
  if (joins[0] === 'or') return parts.includes(true) ? true : parts.includes(null) ? null : false;
  return parts.includes(false) ? false : parts.includes(null) ? null : true;
}
function mediaQuery(q) {
  const m = /^(?:(not|only)\s+)?([a-z-]+)(?:\s+and\s+(.*))?$/.exec(q);
  if (m && !(m[2] === 'not' || m[2] === 'only')) {
    const type = m[2] === 'all' || m[2] === 'screen', rest = m[3] === undefined ? true : mediaCondition(m[3]), v = rest === null ? null : type && rest;
    return m[1] === 'not' ? v === false : v === true;
  }
  return mediaCondition(q) === true;
}
const matchesMedia = (text) => { const t = lower(text).replace(/\/\*.*?\*\//gs, '').trim(); return t === '' || t.split(',').some((q) => mediaQuery(q.trim())); };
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
  const s = { listeners: null, media: str(q).trim() }, m = brand(oCreate(MediaQueryList.prototype), s);
  s.last = matchesMedia(s.media);
  mediaLists.push(new WeakRef(m));
  // Who listens has to hear, even if nobody holds the list.
  s.onListen = () => mediaHeard.add(m);
  return m;
}
/** The window has another size (or another page engine setting changed). */
function resized() {
  if (S(win).dead) return;
  X.version++;
  fireOn(win, 'resize');
  for (const ref of [...mediaLists]) {
    const m = ref.deref();
    if (!m) { mediaLists.splice(mediaLists.indexOf(ref), 1); continue; }
    const s = S(m), now = matchesMedia(s.media);
    if (now !== s.last) { s.last = now; dispatch(s, m, makeEvent(MediaQueryListEvent, 'change', { media: s.media, matches: now })); }
  }
  fireOn(visualViewport, 'resize');
}
(X.resized ??= []).push(resized);

class VisualViewport extends EventTarget {
  constructor() { illegal(); }
  get offsetLeft() { return 0; } get offsetTop() { return 0; } get pageLeft() { return hScroll(null)[0]; } get pageTop() { return hScroll(null)[1]; }
  get width() { return hViewport()[0]; } get height() { return hViewport()[1]; } get scale() { return 1; }
}
handlerAccessors(VisualViewport.prototype, ['resize', 'scroll', 'scrollend']);
idl(VisualViewport);
const visualViewport = brand(oCreate(VisualViewport.prototype), { listeners: null });
class Screen {
  constructor() { illegal(); }
  get width() { S(this); return hViewport()[0]; } get height() { return hViewport()[1]; } get availWidth() { return hViewport()[0]; } get availHeight() { return hViewport()[1]; }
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
for (const [prop, attr] of ARIA) newRealm.mix(Element.prototype, ariaMember(prop, attr));
member(Element, {
  checkVisibility(options = undefined) {
    const s = E(this), d = dict(options);
    if (!connected(s) || hRects(s.id).length === 0 && getComputedStyleOf(this).display === 'none') return false;
    const style = getComputedStyleOf(this);
    if ((d.visibilityProperty || d.checkVisibilityCSS) && style.visibility !== '' && style.visibility !== 'visible') return false;
    return !((d.opacityProperty || d.checkOpacity) && style.opacity === '0');
  },
});
const getComputedStyleOf = (el) => win.getComputedStyle(el);

/** CSS Font Loading: the page engine loads the fonts itself, so for scripts they are always ready. */
class FontFaceSet extends EventTarget {
  constructor() { illegal(); }
  get status() { return 'loaded'; }
  get ready() { return (S(this).ready ??= Promise.resolve(this)); }
  get size() { return 0; }
  check() { return true; }
  async load() { return []; }
  forEach() {} has() { return false; }
  [Symbol.iterator]() { return [].values(); }
}
handlerAccessors(FontFaceSet.prototype, ['loading', 'loadingdone', 'loadingerror']);
idl(FontFaceSet);
member(Document, { get fonts() { const s = D(this); return (s.fonts ??= brand(oCreate(FontFaceSet.prototype), { listeners: null })); } });

class PermissionStatus extends EventTarget { constructor() { illegal(); } get state() { return S(this).state; } get name() { return S(this).name; } }
handlerAccessors(PermissionStatus.prototype, ['change']);
idl(PermissionStatus);
/** Nothing that needs the user's permission exists yet: every answer is "denied". */
class Permissions { constructor() { illegal(); } async query(d) { const name = str(dict(d).name); return brand(oCreate(PermissionStatus.prototype), { listeners: null, name, state: 'denied' }); } }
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
