// Where things are, how big they are, what is scrolled (CSSOM View), and the observers of all that (Intersection Observer,
// Resize Observer). The page engine gives rectangles and styles; the rules are here.

/** The numbers that the page engine gives for a style ("3px" → 3). */
const pxOfStyle = (s, name) => parseFloat(hStyle(s.id, name) ?? '') || 0;
/** Is there a layout at all? */
const laidOut = () => hScrollSize(hOwner(0)) !== null;
/** Width and height of the window of this document: that of the tab, or the inside of its frame. */
function hViewport() {
  if (!frame?.element || frame.worker) return hPageView();
  const s = frame.element, r = connected(s) ? hRects(s.id) : [];
  if (r.length === 0) return laidOut() ? [0, 0] : [300, 150];
  const b = insetsOf(s, 'border', '-width'), p = insetsOf(s, 'padding');
  return [Math.max(0, r[2] - b[1] - b[3] - p[1] - p[3]), Math.max(0, r[3] - b[0] - b[2] - p[0] - p[2])];
}
/** Whose scrolling is that of the window: null = the page, else the document of the frame. */
const pageKey = () => (frame?.element ? S(document).id : null);
const SIDES = ['top', 'right', 'bottom', 'left'];
const insetsOf = (s, what, tail = '') => SIDES.map((x) => pxOfStyle(s, `${what}-${x}${tail}`));
/** The rectangles of an element; those of the shapes in a picture come from their own numbers. */
function rectsOf(s) {
  styleMoves(docState(s));
  const r = hRects(s.id);
  if (r.length !== 0 || s.ns !== SVG || !connected(s) || svgHidden(s)) return r;
  let b = null, m = null;
  try { b = s.self.getBBox?.(); m = s.self.getScreenCTM?.(); } catch { /* (it is not drawn) */ }
  if (!b || !m) return r;
  const x = [], y = [];
  for (const [a, c] of [[b.x, b.y], [b.x + b.width, b.y], [b.x, b.y + b.height], [b.x + b.width, b.y + b.height]]) { x.push(m.a * a + m.c * c + m.e); y.push(m.b * a + m.d * c + m.f); }
  const x0 = Math.min(...x), y0 = Math.min(...y);
  return [x0, y0, Math.max(...x) - x0, Math.max(...y) - y0];
}
/** [w, h] of the border box as laid out, before any `transform` around it bends it (`offsetWidth`, `clientWidth`). */
function unbentSize(s, b = boxOf(s)) {
  if (b[2] === 0 && b[3] === 0) return [0, 0];
  if (s.ns !== HTML || inLine(s) || bentBy(s) === null) return [b[2], b[3]];
  const p = geoPlaceOf(s);
  return p?.bent ? p.size : [b[2], b[3]];
}
const boxOf = (s) => { const r = connected(s) ? rectsOf(s) : []; if (r.length === 0) return [0, 0, 0, 0]; let [x, y, w, h] = r; for (let i = 4; i < r.length; i += 4) { const a = Math.min(x, r[i]), b = Math.min(y, r[i + 1]); w = Math.max(x + w, r[i] + r[i + 2]) - a; h = Math.max(y + h, r[i + 1] + r[i + 3]) - b; x = a; y = b; } return [x, y, w, h]; };
/** [x, y, w, h] without the borders (`what` = 'border') or without paddings too ('padding'). */
function innerBox(s, what) {
  const box = boxOf(s);
  let [x, y] = box, [w, h] = unbentSize(s, box);
  for (const [k, tail] of [['border', '-width'], ['padding', '']]) {
    const [t, r, b, l] = insetsOf(s, k, tail);
    x += l; y += t; w = Math.max(0, w - l - r); h = Math.max(0, h - t - b);
    if (k === what) break;
  }
  return [x, y, w, h];
}
const SIZED = new Set(['img', 'iframe', 'video', 'canvas', 'embed', 'object', 'input', 'select', 'textarea', 'button', 'svg', 'audio', 'meter', 'progress']);
/** A piece of a line, without a box of its own. */
const inLine = (s) => !SIZED.has(s.local) && (hStyle(s.id, 'display') ?? '') === 'inline';
const rootState_ = (d) => { const r = d.self.documentElement; return r === null ? null : S(r); };
const bodyState = (d) => { const b = d.self.body; return b === null ? null : S(b); };
/** Does this element stand for the window of its page when it is measured or scrolled? */
function isWindow(s) {
  const d = docState(s), root = rootState_(d);
  if (!hQuirks(d.id)) return s === root;
  return s === bodyState(d) && !(scrollable(s) && root !== null && scrollable(root));
}
const scrollable = (s) => /auto|scroll|hidden|overlay/.test(`${hStyle(s.id, 'overflow-x') ?? ''} ${hStyle(s.id, 'overflow-y') ?? ''}`);
const viewOf = (d) => S(d.view).api.viewSize();
/** Can the box of `s` scroll what is in it? (What `html` and `body` say is for the window.) */
function scrollsInside(s) {
  if (!scrollable(s) || s.ns !== HTML) return false;
  const d = docState(s), root = rootState_(d);
  return s !== root && !(s === bodyState(d) && root !== null && !scrollable(root)) && hRects(s.id).length > 0 && !inLine(s);
}

member(Element, {
  getClientRects() { const r = rectsOf(E(this)), out = []; for (let i = 0; i < r.length; i += 4) out.push(new DOMRect(r[i], r[i + 1], r[i + 2], r[i + 3])); return rectList(out); },
  get clientTop() { const s = E(this); return hRects(s.id).length === 0 || inLine(s) ? 0 : Math.round(pxOfStyle(s, 'border-top-width')); },
  get clientLeft() { const s = E(this); return hRects(s.id).length === 0 || inLine(s) ? 0 : Math.round(pxOfStyle(s, 'border-left-width')); },
  get clientWidth() { return clientSize(E(this), 0); },
  get clientHeight() { return clientSize(E(this), 1); },
  get scrollWidth() { return scrollSizeOf(E(this), 0); },
  get scrollHeight() { return scrollSizeOf(E(this), 1); },
  get currentCSSZoom() { E(this); return 1; },
  get scrollTop() { return scrolledBy(E(this), 1); },
  set scrollTop(v) { const s = E(this); scrollElement(s, { top: +v }, false); },
  get scrollLeft() { return scrolledBy(E(this), 0); },
  set scrollLeft(v) { const s = E(this); scrollElement(s, { left: +v }, false); },
  scroll(...a) { return promised(() => { const s = E(this); return scrollElement(s, scrollArgs(a), false); }); },
  scrollTo(...a) { return promised(() => { const s = E(this); return scrollElement(s, scrollArgs(a), false); }); },
  scrollBy(...a) { return promised(() => { const s = E(this); return scrollElement(s, scrollArgs(a), true); }); },
  scrollIntoView(arg = undefined) {
    return promised(() => {
      const s = E(this), o = arg === true || arg === undefined ? {} : arg === false ? { block: 'end' } : dict(arg), word = (k, or, list) => { const v = o[k] === undefined ? or : str(o[k]); if (!list.includes(v)) throw new TypeError(`'${v}' is not a value of ${k}`); return v; };
      const how = { behavior: word('behavior', 'auto', BEHAVIORS), block: word('block', 'start', PLACES), container: word('container', 'all', ['all', 'nearest']), inline: word('inline', 'nearest', PLACES) };
      return bringIntoView(s, how);
    });
  },
});
for (const k of ['scroll', 'scrollTo', 'scrollBy']) oDefine(Element.prototype[k], 'length', { value: 0, configurable: true });
class DOMRectList { constructor() { illegal(); } get length() { return S(this).items.length; } item(i) { if (arguments.length < 1) few(1, arguments.length); return S(this).items[i >>> 0] ?? null; } }
idl(DOMRectList);
oDefine(DOMRectList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const rectListHandler = listHandler({ items: (s) => s.items });
const rectList = (items) => makeList(DOMRectList.prototype, rectListHandler, { items });
function clientSize(s, i) {
  styleMoves(docState(s));
  if (isWindow(s)) return Math.round(viewOfState(s)[i]);
  if (hRects(s.id).length === 0 || inLine(s)) return 0;
  return Math.round(innerBox(s, 'border')[2 + i]);
}
const viewOfState = (s) => { const d = docState(s); return alive_(d) ? viewOf(d) : [0, 0]; };
function scrollSizeOf(s, i) {
  const d = docState(s);
  styleMoves(d);
  if (isWindow(s)) { const a = hScrollSize(d.id), v = viewOfState(s)[i]; return Math.round(a === null ? v : Math.max(a[i], v)); }
  if (hRects(s.id).length === 0 || inLine(s)) return 0;
  const a = hScrollSize(s.id);
  return a === null ? clientSize(s, i) : Math.round(Math.max(a[i], innerBox(s, 'border')[2 + i]));
}
/** The number by which the page engine knows the scrolling of `s` ("undefined" = it does not scroll). */
function scrollKey(s) {
  const d = docState(s);
  if (!alive_(d)) return undefined;
  if (isWindow(s)) return S(d.view).api.pageKey();
  if (hQuirks(d.id) && s === rootState_(d)) return undefined;
  return s.id;
}
function scrolledBy(s, i) { const k = scrollKey(s); return k === undefined || (k === s.id && laidOut() && hRects(s.id).length === 0) ? 0 : hScroll(k)[i]; }

// ---- scrolling by the user: the wheel

/** Can `s` (an element; the root for the window) still move by (dx, dy) on an axis that the user may scroll? */
function canMoveBy(s, dx, dy, win_) {
  const free = (k) => win_ || /auto|scroll|overlay/.test(hStyle(s.id, k) ?? '');
  const room = (i, d) => { if (d === 0) return false; const at = scrolledBy(s, i), most = scrollSizeOf(s, i) - clientSize(s, i); return d > 0 ? at < most - 0.5 : at > 0.5; };
  return (free('overflow-x') && room(0, dx)) || (free('overflow-y') && room(1, dy));
}
/** The default action of a wheel turned over `s` (state) by (dx, dy) pixels: the nearest box around it, in the flat tree,
 *  that the user may scroll and that can still move that way takes it; else the window, else the page around the frame
 *  (CSSOM View, "scroll chaining"). For a page engine that does not choose itself. */
function wheelScroll(s, dx, dy) { chainScroll(s, () => [dx, dy]); }
/** The same chaining for the keys that scroll, as browsers do: arrows by 40 px, PageUp / PageDown and the space bar (with
 *  Shift: up) by most of what is seen: relative scrolls; Home / End to the ends: absolute ones. */
const SCROLL_KEYS = new Set(['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'PageUp', 'PageDown', ' ', 'Home', 'End']);
function keyScroll(s, key, shift) {
  chainScroll(s, (x, win_) => {
    const h = win_ ? viewOfState(x)[1] : clientSize(x, 1), page = Math.max(40, h * 0.875);
    switch (key) {
      case 'ArrowUp': return [0, -40];
      case 'ArrowDown': return [0, 40];
      case 'ArrowLeft': return [-40, 0];
      case 'ArrowRight': return [40, 0];
      case 'PageUp': return [0, -page];
      case 'PageDown': return [0, page];
      case ' ': return [0, shift ? -page : page];
      case 'Home': return [0, -1e9];
      case 'End': return [0, 1e9];
    }
    return [0, 0];
  }, key === 'Home' || key === 'End');
}
/** Can the user focus `s` because it is a box that scrolls what overflows it, with nothing inside that takes the focus
 *  ("keyboard-focusable scrollers", as browsers do; HTML lets them: "scrollable regions" are focusable areas)? */
function focusScroller(s) {
  if (s.ns !== HTML || !laidOut() || !scrollsInside(s) || !/auto|scroll|overlay/.test(`${hStyle(s.id, 'overflow-x') ?? ''} ${hStyle(s.id, 'overflow-y') ?? ''}`)) return false;
  if (scrollSizeOf(s, 0) <= clientSize(s, 0) && scrollSizeOf(s, 1) <= clientSize(s, 1)) return false;
  for (const id of hQuery(s.id, '*', false) ?? []) { const c = S(wrap(id)); if (focusable(c) || tabPlace(c) !== null) return false; }
  return true;
}
/** `amount(box, isWindow)` = by how much; `absolute`: to the end it points to, not by it. Did something scroll? */
function chainScroll(s, amount, absolute = false) {
  const go = (key, dx, dy) => scrollTo_(key, absolute ? { top: dy > 0 ? 1e9 : 0, behavior: 'instant' } : { left: dx, top: dy, behavior: 'instant' }, !absolute, () => null);
  // (A target that has left the page: its window.)
  let x = s.k !== DOCUMENT && !connected(s) ? rootState_(docState(s)) : s;
  for (let n = 0; x && n < 4096; n++) {
    const d = docState(x);
    if (!alive_(d)) return;
    let [dx, dy] = x.k === ELEMENT && !isWindow(x) ? amount(x, false) : [0, 0];
    if (x.k === ELEMENT && !isWindow(x) && scrollsInside(x) && canMoveBy(x, dx, dy, false)) { go(x.id, dx, dy); return true; }
    // (A box that scrolls on that axis, with `overscroll-behavior: contain` or `none` there, lets nothing go on to the boxes
    // around: CSS Overscroll Behavior 1.)
    const holds = (k, d) => d !== 0 && /auto|scroll|hidden|overlay/.test(hStyle(x.id, `overflow-${k}`) ?? '') && !/^(auto)?$/.test(hStyle(x.id, `overscroll-behavior-${k}`) ?? '');
    if (x.k === ELEMENT && !isWindow(x) && scrollsInside(x) && (holds('x', dx) || holds('y', dy))) return false;
    const p = x.k !== DOCUMENT && hParent(x.id) !== null || x.host ? eventParentNode(wrap(x.id)) : null;
    if (p !== null && p !== undefined && S(p).k !== DOCUMENT) { x = S(p); continue; }
    // The window of this page, then the frame in the page around it.
    const root = rootState_(d);
    if (root !== null) [dx, dy] = amount(root, true);
    if (root !== null && canMoveBy(root, dx, dy, true)) { go(S(d.view).api.pageKey(), dx, dy); return true; }
    // (The element of the frame, as a state.)
    x = S(d.view).frame ?? null;
  }
}

// ---- scrolling by scripts

const BEHAVIORS = ['auto', 'instant', 'smooth'], PLACES = ['start', 'center', 'end', 'nearest'];
/** (x, y) or { left, top, behavior }. */
function scrollArgs(a) {
  if (a.length === 0) return {};
  if (a.length === 1) { const o = dict(a[0]), b = o.behavior === undefined ? 'auto' : str(o.behavior); if (!BEHAVIORS.includes(b)) throw new TypeError(`'${b}' is not a behavior`); return { behavior: b, left: o.left === undefined ? undefined : +o.left, top: o.top === undefined ? undefined : +o.top }; }
  return { left: +a[0], top: +a[1] };
}
const scrollElement = (s, to, by) => {
  const k = scrollKey(s);
  if (k === undefined || (k === s.id && laidOut() && !scrollsInside(s))) return Promise.resolve({ interrupted: false });
  return scrollTo_(k, to, by, () => hStyle(s.id, 'scroll-behavior'));
};
/** Moves the window (`key` = `pageKey()`) or a box to or by `left` / `top`; answers when it is there. `usual` = how the style wants it. */
function scrollTo_(key, { left, top, behavior = 'auto' }, by, usual) {
  const now = X.gliding.get(key), [x, y] = hScroll(key), num = (v, at) => (v === undefined ? at : (Number.isFinite(v) ? v : 0) + (by ? at : 0));
  const to = [num(left, x), num(top, y)], smooth = behavior === 'smooth' || (behavior === 'auto' && (usual() ?? '') === 'smooth');
  if (now) now.stop();
  const p = Promise.withResolvers();
  if (!smooth) { scrollBox(key, to[0], to[1], by); addTimer(() => p.resolve({ interrupted: false }), 16, false, []); return p.promise; }
  glide(key, [x, y], to, p, by);
  return p.promise;
}
/** A scroll that can be seen: about a quarter of a second. */
function glide(key, from, to, p, by = false) {
  const began = hNow(), long = 250;
  // (Where it ends is known only by the page engine: it stops there.)
  hSetScroll(key, to[0], to[1]);
  const end = hScroll(key);
  hSetScroll(key, from[0], from[1]);
  if (end[0] === from[0] && end[1] === from[1]) { addTimer(() => p.resolve({ interrupted: false }), 0, false, []); return; }
  const g = { timer: 0, at: from, stop() { timers.delete(g.timer); X.gliding.delete(key); p.resolve({ interrupted: true }); } };
  const step = () => {
    const now = hScroll(key);
    // Somebody else has moved it.
    if (Math.abs(now[0] - g.at[0]) > 1 || Math.abs(now[1] - g.at[1]) > 1) { g.stop(); return; }
    const t = Math.min(1, (hNow() - began) / long), e = t * t * (3 - 2 * t);
    scrollBox(key, from[0] + (end[0] - from[0]) * e, from[1] + (end[1] - from[1]) * e, by);
    g.at = hScroll(key);
    if (t < 1) g.timer = addTimer(step, 16, false, []); else { X.gliding.delete(key); p.resolve({ interrupted: false }); }
  };
  X.gliding.set(key, g);
  g.timer = addTimer(step, 16, false, []);
}
/** "Scroll a target into view": every box that scrolls around it, the window, then the pages around the frame. */
function bringIntoView(s, how, rect = null, limit = 0) {
  const waits = [], d = docState(s), vertical = /^(?:vertical|sideways)/.test(hStyle(s.id, 'writing-mode') ?? ''), rtl = (hStyle(s.id, 'direction') ?? '') === 'rtl';
  if (!alive_(d) || (rect === null && rectsOf(s).length === 0)) return Promise.resolve({ interrupted: false });
  let [x, y, w, h] = rect ?? boxOf(s);
  if (rect === null) { const [t, r, b, l] = insetsOf(s, 'scroll-margin'); x -= l; y -= t; w += l + r; h += t + b; }
  const axisX = vertical ? how.block : how.inline, axisY = vertical ? how.inline : how.block, flip = vertical ? /rl$/.test(hStyle(s.id, 'writing-mode')) : rtl;
  /** How far along one axis: `a`, `n` = the target; `b`, `m` = the window it has to be seen in. */
  const far = (want, a, n, b, m, back) => {
    if (want === 'center') return a + n / 2 - (b + m / 2);
    if (want === 'start') return back ? a + n - (b + m) : a - b;
    if (want === 'end') return back ? a - b : a + n - (b + m);
    const before = a < b, after = a + n > b + m;
    if (before === after) return 0;
    return (before && n <= m) || (after && n > m) ? a - b : a + n - (b + m);
  };
  const turn = (key, box, pad, usual) => {
    const [t, r, b, l] = pad, [bx, by, bw, bh] = box, dx = far(axisX, x, w, bx + l, bw - l - r, flip), dy = far(axisY, y, h, by + t, bh - t - b, false);
    const was = hScroll(key), g = X.gliding.get(key);
    hSetScroll(key, was[0] + dx, was[1] + dy);
    const end = hScroll(key);
    hSetScroll(key, was[0], was[1]);
    if (end[0] !== was[0] || end[1] !== was[1] || g) waits.push(scrollTo_(key, { left: end[0], top: end[1], behavior: how.behavior }, false, usual));
    x -= end[0] - was[0]; y -= end[1] - was[1];
  };
  let position = rect === null ? hStyle(s.id, 'position') : 'static', inWindow = true;
  for (let n = shownParent(s); n; n = shownParent(n)) {
    if (n.k !== ELEMENT) continue;
    if (position === 'fixed') { inWindow = false; break; }
    const own = hStyle(n.id, 'position') ?? 'static', moved = (hStyle(n.id, 'transform') ?? 'none') !== 'none';
    if (position === 'absolute' && own === 'static' && !moved) continue;
    if (scrollsInside(n)) { turn(n.id, innerBox(n, 'border'), insetsOf(n, 'scroll-padding'), () => hStyle(n.id, 'scroll-behavior')); if (how.container === 'nearest') return allScrolled(waits); }
    position = own;
  }
  if (position === 'fixed') inWindow = false;
  const { api } = S(d.view), root = rootState_(d);
  if (inWindow) turn(api.pageKey(), [0, 0, ...viewOf(d)], root ? insetsOf(root, 'scroll-padding') : [0, 0, 0, 0], () => (root ? hStyle(root.id, 'scroll-behavior') : null));
  const f = frameOf(d);
  if (f && how.container !== 'nearest' && limit < MAX_FRAME_DEPTH && reaches(d, docState(f))) { const [fx, fy] = innerBox(f, 'padding'); waits.push(bringIntoView(f, how, [x + fx, y + fy, w, h], limit + 1)); }
  return allScrolled(waits);
}
const allScrolled = (l) => Promise.all(l).then((r) => ({ interrupted: r.some((x) => x.interrupted) }));

// ---- HTMLElement: offsets

/** "offsetParent" */
function offsetParentOf(s) {
  const d = docState(s), body = bodyState(d), root = rootState(s);
  if (!connected(s) || (laidOut() && hRects(s.id).length === 0) || s === body || s === rootState_(d)) return null;
  const fixed = hStyle(s.id, 'position') === 'fixed', still = (hStyle(s.id, 'position') ?? 'static') === 'static' || hStyle(s.id, 'position') === '';
  for (let x = shownParent(s); x; x = shownParent(x)) {
    if (x.k !== ELEMENT) continue;
    // (What is hidden in a shadow tree that this one does not live in is passed over.)
    const r = rootState(x);
    if (r !== root && r.host && !includesShadow(r, s)) continue;
    const moved = (hStyle(x.id, 'transform') ?? 'none') !== 'none', p = hStyle(x.id, 'position') ?? '';
    if (fixed) { if (moved) return x; continue; }
    if (x === body || moved || (p !== '' && p !== 'static') || (still && x.ns === HTML && ['td', 'th', 'table'].includes(x.local))) return x;
  }
  return null;
}
function offsetOf(s, i) {
  styleMoves(docState(s));
  const d = docState(s), r = hRects(s.id).slice(0, 4);
  if (r.length === 0 || s === bodyState(d)) return 0;
  // (Where the layout put it: a `transform` does not move it here.)
  const laid = laidAt(s);
  if (laid !== null) { r[0] = laid[0]; r[1] = laid[1]; }
  const p = offsetParentOf(s), page = () => hScroll(alive_(d) ? S(d.view).api.pageKey() : null)[i];
  if (p === null) return Math.round(hStyle(s.id, 'position') === 'fixed' ? r[i] : r[i] + page());
  // (From a `body` that stands where it should, it is counted from the page.)
  if (p === bodyState(d) && ['', 'static'].includes(hStyle(p.id, 'position') ?? '')) return Math.round(r[i] + page());
  const q = hRects(p.id).slice(0, 4), laidUp = q.length === 0 ? null : laidAt(p);
  if (laidUp !== null) { q[0] = laidUp[0]; q[1] = laidUp[1]; }
  return Math.round(r[i] - (q[i] ?? 0) - (inLine(p) ? 0 : pxOfStyle(p, i === 0 ? 'border-left-width' : 'border-top-width')) + (scrollsInside(p) ? hScroll(p.id)[i] : 0));
}
member(HTMLElement, {
  get offsetParent() { return offsetParentOf(E(this))?.self ?? null; },
  get offsetTop() { return offsetOf(E(this), 1); },
  get offsetLeft() { return offsetOf(E(this), 0); },
  get offsetWidth() { return Math.round(unbentSize(E(this))[0]); },
  get offsetHeight() { return Math.round(unbentSize(E(this))[1]); },
  scrollParent() {
    const s = E(this), d = docState(s), root = rootState(s);
    if (!connected(s) || hRects(s.id).length === 0 || s === rootState_(d) || (s === bodyState(d) && hQuirks(d.id))) return null;
    let position = hStyle(s.id, 'position');
    for (let x = shownParent(s); x; x = shownParent(x)) {
      if (x.k !== ELEMENT) continue;
      if (position === 'fixed') return null;
      const own = hStyle(x.id, 'position') ?? 'static';
      if (position === 'absolute' && own === 'static') continue;
      position = own;
      const r = rootState(x);
      if (scrollsInside(x) && !(r !== root && r.host && !includesShadow(r, s))) return x.self;
    }
    return position === 'fixed' ? null : d.self.scrollingElement;
  },
});
member(G.HTMLImageElement, { get x() { const s = E(this); return Math.round((laidAt(s)?.[0] ?? hRects(s.id)[0] ?? 0) + hScroll(pageKey())[0]); }, get y() { const s = E(this); return Math.round((laidAt(s)?.[1] ?? hRects(s.id)[1] ?? 0) + hScroll(pageKey())[1]); } });
member(Document, { get scrollingElement() { const d = D(this); if (!hQuirks(d.id)) return this.documentElement; const b = bodyState(d), root = rootState_(d); return b === null || (laidOut() && scrollable(b) && root !== null && scrollable(root)) ? null : b.self; } });

// ---- rectangles of a range

/** (The letters of an SVG text are where the drawing puts them.) */
function lettersRects(id, from, to) {
  const l = hTextRects(id, from, to), up = hParent(id);
  if (l.length > 0 || up === null || hKind(up) !== ELEMENT || hName(up)[0] !== SVG || !IN_TEXT.has(hName(up)[2])) return l;
  const e = S(wrap(up)), m = ctmOf(e, true);
  let b = null;
  for (const c of lettersOf(e)) if (c.node === id && c.at >= from && (c.at < to || from === to) && !c.gone && !c.low) { b = boxUnion(b, boxAround(cellOf(c, m))); if (from === to) return [b[0], b[1], 0, b[3] - b[1]]; }
  return b === null ? l : [b[0], b[1], b[2] - b[0], b[3] - b[1]];
}
/** The rectangles of what a range holds: whole elements by their boxes, texts by their letters. */
function rangeRects(r) {
  const out = [], take = (l) => { for (let i = 0; i < l.length; i += 4) out.push([l[i], l[i + 1], l[i + 2], l[i + 3]]); };
  if (!hContains(hOwner(r.sc), r.sc)) return out;
  if (r.sc === r.ec && isText(r.sc)) { take(lettersRects(r.sc, r.so, r.eo)); return out; }
  if (r.sc === r.ec && r.so === r.eo) return out;
  const root = commonAncestor(r), over = new Set();
  for (let n = r.sc; n !== null; n = nextNode(n, root)) {
    const text = isText(n);
    if (n === r.sc && text) take(lettersRects(n, r.so, hData(n).length));
    else if (n === r.ec && text) take(lettersRects(n, 0, r.eo));
    else if (contained(r, n)) {
      const p = hParent(n);
      if (text) { if (!over.has(p)) take(lettersRects(n, 0, hData(n).length)); } else if (hKind(n) === ELEMENT && !over.has(p)) take(hName(n)[0] === SVG ? rectsOf(S(wrap(n))) : hRects(n));
      if (!text && (over.has(p) || hKind(n) === ELEMENT)) over.add(n);
    }
    if (n === r.ec && (n !== root || text)) break;
  }
  return out;
}
member(Range, {
  getClientRects() { return rectList(rangeRects(R(this)).map((r) => new DOMRect(...r))); },
  getBoundingClientRect() {
    const l = rangeRects(R(this)), some = l.filter((r) => r[2] !== 0 && r[3] !== 0);
    if (l.length === 0) return new DOMRect(0, 0, 0, 0);
    if (some.length === 0) return new DOMRect(...l[0]);
    const x = Math.min(...some.map((r) => r[0])), y = Math.min(...some.map((r) => r[1]));
    return new DOMRect(x, y, Math.max(...some.map((r) => r[0] + r[2])) - x, Math.max(...some.map((r) => r[1] + r[3])) - y);
  },
});

// ---- the observers: looked at after the callbacks of `requestAnimationFrame`, when the page is drawn

const layoutWatchers = new Set();
let layoutTimer = 0, lookDue = 0;
/** The next look comes with the frame that is drawn next. */
function lookSoon(when) {
  if (layoutWatchers.size === 0 || S(win).dead) return;
  const now = hNow(), at = when ?? Math.round((Math.floor(now / 16) + 1) * 16) + 0.5, old = timers.get(layoutTimer);
  if (old && old.at <= at) return;
  timers.delete(layoutTimer);
  const id = addTimer(lookAtLayout, at - now, false, []), t = timers.get(id);
  layoutTimer = id;
  lookDue = at;
  if (t) { t.at = at; planTimer(at, t); }
}
function watchLayout(s) { layoutWatchers.add(s); lookSoon(); }
let lookedAt = -1;
function lookAtLayout() {
  layoutTimer = 0;
  const began = hNow();
  // (Late: the callbacks of the frame, late too, go first.)
  if (began - lookDue > 4) for (const t of timers.values()) if (t.frame && t.at <= began && t.at > lookDue && !S(t.win).dead) { lookSoon(t.at + 0.5); return; }
  if (X.slow.look === 0) X.slow.look = began;
  let changed = X.version !== lookedAt;
  // The sizes first: what their listeners change is looked at again, always deeper in the page.
  let depth = -1, left = false;
  for (let round = 0; round < 50; round++) {
    let next = Infinity;
    left = false;
    for (const s of [...layoutWatchers]) {
      if (!s.sizes) continue;
      const { entries, least, more } = s.sizes(depth);
      left ||= more;
      if (entries.length === 0) continue;
      changed = true;
      next = Math.min(next, least);
      callPage(s.callback, s.self, [entries, s.self], 'ResizeObserverCallback');
    }
    if (next === Infinity) break;
    depth = next;
  }
  if (left) { const message = 'ResizeObserver loop completed with undelivered notifications.'; dispatch(S(win), win, makeEvent(ErrorEvent, 'error', { message, filename: S(document).url, cancelable: true })); }
  const told = [...layoutWatchers].filter((s) => s.look).filter((s) => { s.look(); return s.queue.length > 0 && !s.told && (s.told = true); });
  if (told.length) {
    changed = true;
    addTimer(() => { for (const s of told) { s.told = false; const q = s.queue.splice(0); if (q.length) callPage(s.callback, s.self, [q, s.self], 'IntersectionObserverCallback'); } }, 0, false, []);
  }
  for (const s of [...layoutWatchers]) s.seen?.();
  lookedAt = X.version;
  // Nothing moves by itself: after a quiet look the next one can wait longer.
  if (layoutWatchers.size && !layoutTimer) { if (changed) lookSoon(); else { let wait = 100; for (const s of layoutWatchers) if (s.due < wait) wait = Math.max(1, Math.ceil(s.due + 0.01)); layoutTimer = addTimer(lookAtLayout, wait, false, []); lookDue = hNow() + wait; } }
}
const observerArg = (f) => { if (typeof f !== 'function') throw new TypeError('The callback is not a function'); return f; };
const elementArg = (v) => { if (branded(v) && S(v).k === ELEMENT) return S(v); throw new TypeError('not an Element'); };

class IntersectionObserverEntry {
  constructor(init) {
    if (arguments.length < 1) few(1, arguments.length);
    const d = dict(init), rect = (k) => { const v = d[k]; if (v === undefined) throw new TypeError(`'${k}' is missing`); const r = dict(v); return new DOMRectReadOnly(+(r.x ?? 0), +(r.y ?? 0), +(r.width ?? 0), +(r.height ?? 0)); };
    brand(this, { boundingClientRect: rect('boundingClientRect'), intersectionRatio: CONVERT.double(d.intersectionRatio), intersectionRect: rect('intersectionRect'), isIntersecting: !!d.isIntersecting, isVisible: !!d.isVisible, rootBounds: d.rootBounds === null ? null : rect('rootBounds'), target: elementArg(d.target).self, time: CONVERT.double(d.time) });
  }
  get time() { return S(this).time; } get rootBounds() { return S(this).rootBounds; } get boundingClientRect() { return S(this).boundingClientRect; }
  get intersectionRect() { return S(this).intersectionRect; } get isIntersecting() { return S(this).isIntersecting; } get intersectionRatio() { return S(this).intersectionRatio; } get target() { return S(this).target; } get isVisible() { return S(this).isVisible; }
}
idl(IntersectionObserverEntry);
/** "Parse a margin": one to four values in px or %. */
function marginArg(v) {
  const l = str(v ?? '').trim().split(/\s+/).filter((t) => t !== '').map((t) => { const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|%|cm|mm|q|in|pt|pc)$/i.exec(t) ?? (/^[+-]?0+(?:\.0*)?$/.test(t) ? [t, 0, 'px'] : null); if (!m) fail('SyntaxError', 'A margin has to be in px or %'); const k = { cm: 96 / 2.54, mm: 9.6 / 2.54, q: 2.4 / 2.54, in: 96, pt: 4 / 3, pc: 16 }[lower(m[2])]; return k ? [Math.trunc(m[1] * k), 'px'] : [+m[1], lower(m[2])]; });
  if (l.length > 4) fail('SyntaxError', 'A margin has at most four values');
  const [a = [0, 'px'], b = a, c = a, e = b] = l;
  return [a, b, c, e];
}
class IntersectionObserver {
  constructor(callback, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const f = observerArg(callback), d = dict(options), root = d.root ?? null;
    if (root !== null && !(branded(root) && (S(root).k === ELEMENT || S(root).k === DOCUMENT))) throw new TypeError('root is not an Element');
    const margin = marginArg(d.rootMargin), inner = marginArg(d.scrollMargin);
    const list = d.threshold === undefined ? [0] : typeof d.threshold === 'object' ? Array.from(d.threshold, CONVERT.double) : [CONVERT.double(d.threshold)];
    if (list.some((t) => t < 0 || t > 1)) throw new RangeError('threshold is between 0 and 1');
    const thresholds = Object.freeze((list.length ? list : [0]).sort((x, y) => x - y));
    const visible = !!d.trackVisibility, said = d.delay === undefined ? 0 : d.delay | 0, delay = visible ? Math.max(100, said) : Math.max(0, said);
    const s = { callback: f, self: this, root, margin, inner, thresholds, visible, delay, due: undefined, targets: new Map(), queue: [], told: false, look: () => intersections(s) };
    brand(this, s);
  }
  get root() { return S(this).root; }
  get rootMargin() { return S(this).margin.map(([n, u]) => `${n}${u}`).join(' '); }
  get scrollMargin() { return S(this).inner.map(([n, u]) => `${n}${u}`).join(' '); }
  get thresholds() { return S(this).thresholds; }
  get delay() { return S(this).delay; } get trackVisibility() { return S(this).visible; }
  observe(target) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), t = elementArg(target); if (!s.targets.has(t)) s.targets.set(t, { index: -1, inside: false, shown: false, at: -Infinity }); watchLayout(s); }
  unobserve(target) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); s.targets.delete(elementArg(target)); if (s.targets.size === 0) layoutWatchers.delete(s); }
  disconnect() { const s = S(this); s.targets.clear(); s.queue = []; layoutWatchers.delete(s); }
  takeRecords() { return S(this).queue.splice(0); }
}
idl(IntersectionObserver);
const cutRect = (a, b) => { const x = Math.max(a[0], b[0]), y = Math.max(a[1], b[1]), x1 = Math.min(a[0] + a[2], b[0] + b[2]), y1 = Math.min(a[1] + a[3], b[1] + b[3]); return x1 < x || y1 < y ? null : [x, y, x1 - x, y1 - y]; };
const widened = (r, m) => { const px = ([n, u], of) => (u === '%' ? (n * of) / 100 : n), [t, g, b, l] = [px(m[0], r[3]), px(m[1], r[2]), px(m[2], r[3]), px(m[3], r[2])]; const own = (x) => (x < 0 && x > -1e-6 ? 0 : x); return [r[0] - l, r[1] - t, own(r[2] + l + g), own(r[3] + t + b)]; };
const cutsOut = (s) => /auto|scroll|hidden|clip|overlay/.test(`${hStyle(s.id, 'overflow-x') ?? ''} ${hStyle(s.id, 'overflow-y') ?? ''}`);
/** What `overflow` leaves of the things in `s`: only the side that cuts, when the other one does not. */
function cutBox(s) {
  const b = innerBox(s, 'border'), [x, y] = ['overflow-x', 'overflow-y'].map((k) => (hStyle(s.id, k) ?? '') !== 'visible' && (hStyle(s.id, k) ?? '') !== '');
  if (x === y || !/clip/.test(hStyle(s.id, x ? 'overflow-x' : 'overflow-y') ?? '')) return b;
  return x ? [b[0], -1e7, b[2], 2e7] : [-1e7, b[1], 2e7, b[3]];
}
/** The box of a `clip-path` made of lengths (`inset`, `polygon`); undefined = none, or another kind. */
function clipBox(s) {
  const m = /^\s*(inset|polygon)\(([^()]*)\)/.exec(hStyle(s.id, 'clip-path') ?? '');
  if (m === null) return undefined;
  const b = boxOf(s), px = (t, of) => { const u = /^([+-]?[\d.]+)(px|%)?$/.exec(t); return u === null ? NaN : u[2] === '%' ? (u[1] * of) / 100 : +u[1]; };
  if (m[1] === 'inset') {
    const [a = '0', c = a, d = a, e = c] = m[2].split(/\bround\b/)[0].trim().split(/\s+/), [t, r, o, l] = [px(a, b[3]), px(c, b[2]), px(d, b[3]), px(e, b[2])];
    return [t, r, o, l].some(Number.isNaN) ? undefined : [b[0] + l, b[1] + t, Math.max(-1, b[2] - l - r), Math.max(-1, b[3] - t - o)];
  }
  const dots = m[2].replace(/^\s*(?:nonzero|evenodd)\s*,/, '').split(',').map((p) => p.trim().split(/\s+/)).map(([x, y]) => [px(x, b[2]), px(y ?? '', b[3])]);
  if (dots.some((p) => p.some(Number.isNaN))) return undefined;
  const xs = dots.map((p) => p[0]), ys = dots.map((p) => p[1]), x = Math.min(...xs), y = Math.min(...ys);
  return [b[0] + x, b[1] + y, Math.max(...xs) - x, Math.max(...ys) - y];
}
/** Turned so that only its edge could be seen. */
const edgeOn = (s) => /\brotate[xy]\(\s*-?(?:90|270)deg\s*\)/i.test(hStyle(s.id, 'transform') ?? '');
const skipsInside = (s, c) => (s.local === 'details' && s.ns === HTML && hAttr(s.id, 'open') === null && firstSummary(s.self) !== c.self) || hStyle(s.id, 'content-visibility') === 'hidden';
/** "Compute the intersection": what is seen of `t` in the root (`root` = element state, document state or null), as [x, y, w, h] from the
 *  corner of the window of the root's page, with how far the page of `t` is from it; null = nothing. */
function seenPart(t, root, base, inner, start = boxOf(t)) {
  if (edgeOn(t)) return null;
  const own_ = docState(t);
  let r = start, from = t, d = own_, dx = 0, dy = 0, position = hStyle(t.id, 'position');
  for (let depth = 0; depth <= MAX_FRAME_DEPTH; depth++) {
    for (let c = from, n = shownParent(from); n; c = n, n = shownParent(n)) {
      if (n.k !== ELEMENT) continue;
      // (What a closed `<details>` keeps is measured, but nobody sees it.)
      if (edgeOn(n) || skipsInside(n, c)) return null;
      const clip = clipBox(n);
      if (clip !== undefined) { r = cutRect(r, clip); if (!r) return null; }
      if (position === 'fixed') break;
      const own = hStyle(n.id, 'position') ?? 'static';
      if (position === 'absolute' && own === 'static' && (hStyle(n.id, 'transform') ?? 'none') === 'none') { if (n === root) return null; continue; }
      if (n === root) { r = cutRect(r, base); return r && [r, dx, dy]; }
      position = own;
      if (cutsOut(n) && n !== rootState_(d) && !(n === bodyState(d) && rootState_(d) && !cutsOut(rootState_(d))) && !inLine(n)) { r = cutRect(r, scrollsInside(n) ? widened(innerBox(n, 'border'), inner) : cutBox(n)); if (!r) return null; }
    }
    const f = frameOf(d);
    if (root !== null && root.k === ELEMENT) { if (!f || docState(root) === d) return null; } else if ((root === null && !f) || root === d) { r = cutRect(r, base); return r && [r, dx, dy]; }
    if (!f || hRects(f.id).length === 0 || edgeOn(f)) return null;
    // (The margin does not go on into pages of other sites.)
    if (!reaches(own_, docState(f))) inner = [[0, 'px'], [0, 'px'], [0, 'px'], [0, 'px']];
    r = cutRect(r, widened([0, 0, ...viewOf(d)], inner));
    if (!r) return null;
    const [fx, fy] = innerBox(f, 'padding');
    r = [r[0] + fx, r[1] + fy, r[2], r[3]]; dx += fx; dy += fy;
    from = f; d = docState(f); position = hStyle(f.id, 'position');
  }
  return null;
}
function intersections(s) {
  if (S(win).dead) return;
  const root = s.root ? S(s.root) : null, now = performanceNow();
  let of = null, plain = null, base = null, through = null;
  s.due = undefined;
  for (const [t, last] of s.targets) {
    // (Not more often than it was asked for.)
    if (s.delay > 0 && now - last.at <= s.delay) { s.due = Math.min(s.due ?? Infinity, last.at + s.delay - now); continue; }
    const d = docState(t);
    // (The page it is in is not shown.)
    if (root === null && !alive_(d)) continue;
    last.at = now;
    const top = root === null ? topDocument(d) : docState(root);
    if (top !== of) {
      of = top;
      plain = root !== null && root.k === ELEMENT ? (cutsOut(root) ? innerBox(root, 'border') : boxOf(root)) : alive_(top) ? [0, 0, ...viewOf(top)] : [0, 0, 0, 0];
      base = widened(plain, s.margin);
      through = root !== null && root.k === ELEMENT ? (scrollsInside(root) ? widened(base, s.inner) : base) : widened(base, s.inner);
    }
    // (A root of its own sees only its own document.)
    const here = connected(t) && (root === null || d === top), there = here && alive_(d) && rectsOf(t).length > 0, near = sameOrigin(d, top);
    const b = here ? boxOf(t) : [0, 0, 0, 0], seen = there ? seenPart(t, root, root === null && !near ? plain : through, s.inner) : null;
    const part = seen === null ? null : [seen[0][0] - seen[1], seen[0][1] - seen[2], seen[0][2], seen[0][3]];
    const area = b[2] * b[3], ratio = part === null ? 0 : area > 0 ? Math.min(1, (part[2] * part[3]) / area) : 1;
    let index = part !== null ? s.thresholds.findIndex((th) => th > ratio) : 0;
    if (index < 0) index = s.thresholds.length;
    // (Seen, but not enough for the first threshold.)
    const inside = index > 0, shown = s.visible && inside && reallySeen(t, part);
    if (index === last.index && inside === last.inside && shown === last.shown) continue;
    last.index = index; last.inside = inside; last.shown = shown;
    s.queue.push(brand(oCreate(IntersectionObserverEntry.prototype), {
      time: now, isVisible: shown, rootBounds: !there ? new DOMRectReadOnly() : root !== null || near ? new DOMRectReadOnly(...base) : null, boundingClientRect: new DOMRectReadOnly(...b), intersectionRect: part !== null ? new DOMRectReadOnly(...part) : new DOMRectReadOnly(), isIntersecting: inside, intersectionRatio: ratio, target: t.self,
    }));
  }
}

class ResizeObserverSize { constructor() { illegal(); } get inlineSize() { return S(this).i; } get blockSize() { return S(this).b; } }
idl(ResizeObserverSize);
class ResizeObserverEntry {
  constructor() { illegal(); }
  get target() { return S(this).target; } get contentRect() { return S(this).rect; } get borderBoxSize() { return S(this).border; } get contentBoxSize() { return S(this).content; } get devicePixelContentBoxSize() { return S(this).device; }
}
idl(ResizeObserverEntry);
/** Sizes of a box: { content: [w, h], border: [w, h], rect: [x, y, w, h] }. */
function sizesOf(t) {
  const none = [0, 0], r = connected(t) ? hRects(t.id) : [];
  if (t.ns === SVG && t.local !== 'svg') { let b = null; try { b = t.self.getBBox?.(); } catch { /* (not drawn) */ } return b ? { content: [b.width, b.height], border: [b.width, b.height], rect: [0, 0, b.width, b.height] } : { content: none, border: none, rect: [0, 0, 0, 0] }; }
  if (r.length === 0 || inLine(t)) return { content: none, border: none, rect: [0, 0, 0, 0] };
  const [, , w, h] = innerBox(t, 'padding'), [pt, , , pl] = insetsOf(t, 'padding');
  return { content: [w, h], border: [r[2], r[3]], rect: [pl, pt, w, h] };
}
/** How deep an element is, shadow trees included. */
const deepOf = (s) => { let n = 0; for (let x = s; x; n++) { const p = hParent(x.id); x = p !== null ? S(wrap(p)) : x.host ? S(x.host) : null; } return n; };
class ResizeObserver {
  constructor(callback) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = { callback: observerArg(callback), self: this, targets: new Map() };
    s.sizes = (depth) => {
      const entries = [];
      let least = Infinity, more = false;
      for (const [t, o] of s.targets) {
        const z = sizesOf(t), [w, h] = o.box === 'border-box' ? z.border : z.content;
        if (w === o.last[0] && h === o.last[1]) continue;
        const deep = deepOf(t);
        if (deep <= depth) { more = true; continue; }
        least = Math.min(least, deep);
        o.last = [w, h];
        const vertical = /^(?:vertical|sideways)/.test(hStyle(t.id, 'writing-mode') ?? ''), size = ([a, b]) => Object.freeze([brand(oCreate(ResizeObserverSize.prototype), vertical ? { i: b, b: a } : { i: a, b })]);
        entries.push(brand(oCreate(ResizeObserverEntry.prototype), { target: t.self, rect: new DOMRectReadOnly(...z.rect), border: size(z.border), content: size(z.content), device: size(z.content.map(Math.round)) }));
      }
      return { entries, least, more };
    };
    brand(this, s);
  }
  observe(target, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), t = elementArg(target), v = dict(options).box, box = v === undefined ? 'content-box' : str(v);
    if (!['content-box', 'border-box', 'device-pixel-content-box'].includes(box)) throw new TypeError(`'${box}' is not a box`);
    s.targets.delete(t);
    s.targets.set(t, { last: [-1, -1], box });
    watchLayout(s);
  }
  unobserve(target) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); s.targets.delete(elementArg(target)); if (s.targets.size === 0) layoutWatchers.delete(s); }
  disconnect() { const s = S(this); s.targets.clear(); layoutWatchers.delete(s); }
}
idl(ResizeObserver);

/** The frames whose windows listen to their size are measured ahead of the next `requestAnimationFrame`. */
function sizesSoon() { if (X.sizesAsked) return; X.sizesAsked = true; beforeFrame(() => { X.sizesAsked = false; for (const s of [...X.sized]) s.seen(); }); }
/** A frame with another size: its window hears of it, if it listens. */
function watchOwnSize() {
  let last = null;
  const size = { seen() { const now = hViewport(); if (last !== null && (now[0] !== last[0] || now[1] !== last[1])) { last = now; resized(); if (ALL) imagesResized(); } last = now; } };
  const begin = () => { if (last !== null) return; last = hViewport(); watchLayout(size); (X.sized ??= new Set()).add(size); S(win).ending.add(() => X.sized.delete(size)); };
  S(win).watchSize = begin;
  S(visualViewport).onListen = () => { if (last === null) begin(); };
  S(win).onListen = () => { if (last === null && S(win).listeners?.some((l) => l.type === 'resize')) begin(); };
}
