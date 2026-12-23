// "View transitions" (CSS View Transitions 1 and 2): a page asks for a smooth passage from one state to another. The changes of the page
// are made as it asks, in the order the standard says; the pictures of before and after are not drawn (the page engine has none), so the
// passage itself lasts only as long as the animations that the page puts on it by itself.

class ViewTransitionTypeSet {
  constructor() { illegal(); }
  get size() { return S(this).set.size; }
  add(value) { if (arguments.length < 1) few(1, arguments.length); S(this).set.add(str(value)); return this; }
  delete(value) { if (arguments.length < 1) few(1, arguments.length); return S(this).set.delete(str(value)); }
  clear() { S(this).set.clear(); }
  has(value) { if (arguments.length < 1) few(1, arguments.length); return S(this).set.has(str(value)); }
  keys() { return S(this).set.values(); } values() { return S(this).set.values(); } entries() { return S(this).set.entries(); }
  forEach(callback, self = undefined) { if (arguments.length < 1) few(1, arguments.length); for (const v of S(this).set) rApply(callback, self, [v, v, this]); }
}
oDefine(ViewTransitionTypeSet.prototype, Symbol.iterator, { value: ViewTransitionTypeSet.prototype.values, writable: true, configurable: true });
idl(ViewTransitionTypeSet);

const promisedBy = (o, k) => { try { return S(o)[k].promise; } catch (x) { return Promise.reject(x); } };
class ViewTransition {
  constructor() { illegal(); }
  get updateCallbackDone() { return promisedBy(this, 'updated'); }
  get ready() { return promisedBy(this, 'ready'); }
  get finished() { return promisedBy(this, 'finished'); }
  get types() { return S(this).types; }
  get transitionRoot() { return S(this).root; }
  skipTransition() { const t = S(this); if (t.phase !== 'done') skipView(t, newError('AbortError', 'The transition was skipped')); }
  waitUntil(promise) { if (arguments.length < 1) few(1, arguments.length); const t = S(this); if (t.phase === 'done') fail('InvalidStateError', 'The transition is over'); t.waits++; const end = () => { t.waits--; }; Promise.resolve(promise).then(end, end); }
}
idl(ViewTransition);
const newError = (name, text) => { try { fail(name, text); } catch (x) { return x; } };
const quietly = (p) => { p.catch(() => {}); };
/** "Skip the view transition": the page is still changed, only nothing is seen of the passage. */
function skipView(t, reason) {
  if (t.phase === 'done') return;
  if (!t.called) addTimer(() => updateView(t), 0, false, []);
  if (t.holder.viewing === t) t.holder.viewing = null;
  t.phase = 'done';
  clearPseudos(t);
  t.ready.reject(reason);
  // The end is when the page has been changed.
  const end = ([bad, x]) => { if (bad) { quietly(t.finished.promise); t.finished.reject(x); } else t.finished.resolve(); };
  if (t.result) end(t.result); else t.after = end;
}
/** "Call the update callback". */
function updateView(t) {
  if (t.called) return;
  t.called = true;
  let done;
  if (t.update === null) done = Promise.resolve(); else { try { done = Promise.resolve(rApply(t.update, undefined, [])); } catch (x) { done = Promise.reject(x); } }
  // (A change that does not end in four seconds is not waited for.)
  const late = addTimer(() => { if (t.phase !== 'done') skipView(t, newError('TimeoutError', 'The page has not changed in four seconds')); }, 4000, false, []);
  done.then(() => {
    timers.delete(late);
    t.updated.resolve(); t.result = [false]; t.after?.(t.result);
    if (t.phase === 'done') return;
    activateView(t);
  }, (x) => {
    timers.delete(late);
    t.updated.reject(x); t.result = [true, x]; t.after?.(t.result);
    if (t.phase === 'done') return;
    quietly(t.ready.promise);
    skipView(t, x);
  });
}
/** The element of a transition on a part of the page can no longer have one: it has left the page or its document, has become
 *  the root, is not shown, or is a plain piece of a line. */
const scopeGone = (t) => t.holder !== t.d && (!connected(t.holder) || docState(t.holder) !== t.d || t.holder.self === t.d.self.documentElement || hRects(t.holder.id).length === 0 || inLine(t.holder) || NO_CONTAINMENT.test(hStyle(t.holder.id, 'display') ?? ''));
/** Boxes where layout containment does nothing (CSS Containment 2): internal table boxes other than cells, internal ruby boxes. */
const NO_CONTAINMENT = /^(?:table-(?:row|row-group|header-group|footer-group|column|column-group)|ruby-base|ruby-text|ruby-base-container|ruby-text-container)$/;
function activateView(t) {
  if (t.phase === 'done') return;
  if (scopeGone(t)) { skipView(t, newError('InvalidStateError', 'The element cannot have a transition')); return; }
  if (visibilityOf(t.d) === 'hidden') { skipView(t, newError('InvalidStateError', 'The page is not seen')); return; }
  // (The window of the next page has another size than that of the page left: CSS View Transitions 1, "activate view transition".)
  if (t.size) { const v = viewOfState(t.d); if (v[0] !== t.size[0] || v[1] !== t.size[1]) { skipView(t, newError('InvalidStateError', 'The window has another size')); return; } }
  t.now = captureNames(t);
  if (t.now === null) { skipView(t, newError('InvalidStateError', 'Two elements have the same view-transition-name')); return; }
  setupPseudos(t);
  t.phase = 'animating';
  t.ready.resolve();
  const look = () => {
    if (t.phase === 'done') return;
    if (S(win).dead) return;
    // (A page not seen any more, or a new element not drawn any more: the transition is skipped.)
    if (visibilityOf(t.d) === 'hidden') { skipView(t, newError('InvalidStateError', 'The page is not seen')); return; }
    if ([...(t.now?.values() ?? [])].some((c) => undrawn(c.id))) { skipView(t, newError('InvalidStateError', 'An element of the transition is not drawn')); return; }
    const busy = t.waits > 0 || t.d.self.getAnimations().some((a) => (a.playState === 'running' || a.playState === 'paused' || a.pending) && /^::view-transition/.test(a.effect?.pseudoElement ?? ''));
    if (busy) { t.ending = false; addTimer(() => beforeFrame(look), 0, false, []); return; }
    // (The pseudo-elements are still drawn in the frame where their animations end; they go in the next one.)
    if (!t.ending) { t.ending = true; addTimer(() => beforeFrame(look), 0, false, []); return; }
    t.phase = 'done';
    if (t.holder.viewing === t) t.holder.viewing = null;
    clearPseudos(t);
    t.finished.resolve();
  };
  addTimer(() => beforeFrame(look), 0, false, []);
}
// ---- the named elements and the pseudo-elements of a transition (CSS View Transitions 1, 7.3 "capture the old state",
// "capture the new state", "setup transition pseudo-elements", "update pseudo-element styles")

/** The element whose pseudo-elements these are: the root element, or the element of a transition on a part of the page. */
const scopeOf = (t) => (t.holder === t.d ? t.d.self.documentElement && E(t.d.self.documentElement) : t.holder);
const GROUP_STYLES = ['writing-mode', 'direction', 'text-orientation', 'mix-blend-mode', 'backdrop-filter', 'color-scheme'];
const GROUP_FIRST = { 'writing-mode': 'horizontal-tb', direction: 'ltr', 'text-orientation': 'mixed', 'mix-blend-mode': 'normal', 'backdrop-filter': 'none', 'color-scheme': 'normal' };
/** Name → what is kept of its element; null = two elements have the same name. */
function captureNames(t) {
  const scope = scopeOf(t), out = new Map();
  if (!scope) return out;
  const [lx, ly] = t.holder === t.d ? [0, 0] : (() => { const r = hRects(scope.id); return r.length ? [r[0], r[1]] : [0, 0]; })();
  // (In tree order; an element with its own `view-transition-scope` keeps itself and what is in it to itself.)
  const ids = [], walk = (id) => {
    if (id !== scope.id && !/^(?:none|)$/.test(hStyle(id, 'view-transition-scope') ?? '')) return;
    ids.push(id);
    const sr = t.shadows === null ? undefined : S(wrap(id)).shadow;
    if (sr && t.shadows.has(sr)) for (let c = hFirst(S(sr).id); c !== null; c = hNext(c)) if (hKind(c) === ELEMENT) walk(c);
    for (let c = hFirst(id); c !== null; c = hNext(c)) if (hKind(c) === ELEMENT) walk(c);
  };
  walk(scope.id);
  for (const id of ids) {
    const r = hRects(id);
    if (r.length === 0) continue;
    let name = hStyle(id, 'view-transition-name') ?? 'none';
    if (name === 'none' || name === '') continue;
    if (name === 'auto' || name === 'match-element') name = `-ua-${name}-${id}`;
    if (out.has(name)) return null;
    // (An element is in one transition only: CSS View Transitions 2, scoped transitions.)
    for (const o of t.d.transitions ?? []) if (o !== t && o.phase !== 'done' && [...(o.now ?? o.old ?? new Map()).values()].some((c) => c.id === id)) return null;
    const look = {};
    for (const k of GROUP_STYLES) look[k] = hStyle(id, k) || GROUP_FIRST[k];
    const classes = (hStyle(id, 'view-transition-class') ?? 'none').split(/\s+/).filter((c) => c && c !== 'none');
    out.set(name, { id, x: r[0] - lx, y: r[1] - ly, w: r[2], h: r[3], look, classes });
  }
  return out;
}
/** Not drawn: no box, or under an element whose content is skipped. */
const undrawn = (id) => { if (hRects(id).length === 0) return true; for (let x = hParent(id); x !== null && hKind(x) === ELEMENT; x = hParent(x)) if (hStyle(x, 'content-visibility') === 'hidden') return true; return false; };
const px = (n) => `${+(+n).toFixed(6)}px`;
const at2 = (c) => `matrix(1, 0, 0, 1, ${+(+c.x).toFixed(6)}, ${+(+c.y).toFixed(6)})`;
/** The keyframes of the browser that never change. */
const UA_FRAMES = '@keyframes -ua-view-transition-fade-out { to { opacity: 0; } } @keyframes -ua-view-transition-fade-in { from { opacity: 0; } } @keyframes -ua-mix-blend-mode-plus-lighter { from { mix-blend-mode: plus-lighter } to { mix-blend-mode: plus-lighter } }';
function setupPseudos(t) {
  const scope = scopeOf(t);
  if (!scope) return;
  const names = [...new Set([...(t.old?.keys() ?? []), ...t.now.keys()])];
  let css = '', frames = UA_FRAMES, lines = '';
  for (const n of names) {
    const o = t.old?.get(n), c = t.now.get(n), e = CSS.escape(n), last = c ?? o;
    lines += `${e}\t${last.classes.join(' ')}\t${o ? 1 : 0}\t${c ? 1 : 0}\n`;
    css += `:root::view-transition-group(${e}) { width: ${px(last.w)}; height: ${px(last.h)}; transform: ${at2(last)}; ${GROUP_STYLES.map((k) => `${k}: ${last.look[k]};`).join(' ')} }\n`;
    if (o && c) {
      frames += ` @keyframes -ua-view-transition-group-anim-${e} { from { transform: ${at2(o)}; width: ${px(o.w)}; height: ${px(o.h)}; backdrop-filter: ${o.look['backdrop-filter']}; } }`;
      css += `:root::view-transition-group(${e}) { animation-name: -ua-view-transition-group-anim-${e}; }\n:root::view-transition-image-pair(${e}) { isolation: isolate; }\n`;
      css += `:root::view-transition-old(${e}) { animation-name: -ua-view-transition-fade-out, -ua-mix-blend-mode-plus-lighter; }\n:root::view-transition-new(${e}) { animation-name: -ua-view-transition-fade-in, -ua-mix-blend-mode-plus-lighter; }\n`;
    } else if (c) css += `:root::view-transition-new(${e}) { animation-name: -ua-view-transition-fade-in; }\n`;
    else css += `:root::view-transition-old(${e}) { animation-name: -ua-view-transition-fade-out; }\n`;
  }
  const sheet = new win.CSSStyleSheet();
  try { sheet.replaceSync(frames); } catch {}
  const kept = new Map();
  for (const x of rulesIn(S(sheet))) if (x.type === 7) kept.set(x.name, x);
  t.d.uaFrames = kept;
  // (The order of the pseudo-elements, for `getAnimations()`.)
  let i = 0;
  scope.transitionOrder = new Map([['::view-transition', i++]]);
  for (const n of names) for (const k of ['group', 'image-pair', 'old', 'new']) scope.transitionOrder.set(`::view-transition-${k}(${CSS.escape(n)})`, i++);
  t.shown = scope;
  hViewTransition(scope.id, lines === '' ? '\n' : lines, css);
  styleMoves(t.d);
}
function clearPseudos(t) {
  t.d.transitions?.delete(t);
  if (!t.shown) return;
  hViewTransition(t.shown.id, '', '');
  t.shown = null;
  styleMoves(t.d);
}
// ---- hit testing while a transition is seen (CSS View Transitions 1, 3.2: the pseudo-elements are hit as the element they
// belong to; the elements of the transition are drawn only as pictures, so they are not hit)

/** The box of a group, as its style now says (size and place; turns are left out), in the window. */
function groupBox(scope, n, lift) {
  const k = (p) => hPseudoStyle(scope.id, `::view-transition-group(${CSS.escape(n)})`, p);
  const cs = getComputedStyle(scope.self, `::view-transition-group(${CSS.escape(n)})`);
  const m = /matrix\(([^)]*)\)/.exec(cs.transform ?? '')?.[1].split(',').map(Number) ?? [1, 0, 0, 1, 0, 0];
  return { x: lift[0] + (m[4] || 0), y: lift[1] + (m[5] || 0), w: parseFloat(cs.width) || 0, h: parseFloat(cs.height) || 0, events: k('pointer-events') ?? 'auto' };
}
transitionHits = (d, x, y) => {
  const all = [...(d.transitions ?? [])].filter((t) => t.phase !== 'done' && t.shown && (t.phase === 'animating' || t.old !== undefined));
  if (all.length === 0) return null;
  const skip = new Set();
  for (const t of all) {
    const scope = t.shown;
    if (!connected(scope)) continue;
    // (While the page is being changed, everything goes to the root.)
    const lift = t.holder === t.d ? [0, 0] : hRects(scope.id).slice(0, 2);
    if (t.phase !== 'animating') { if (t.holder === t.d) return { only: [scope.self] }; continue; }
    for (const c of t.now?.values() ?? []) for (const id of inclusiveDescendants(c.id)) if (id !== scope.id) skip.add(id);
    const r = t.holder === t.d ? [0, 0, ...viewOfState(d)] : hRects(scope.id);
    const inside = r.length >= 4 && x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3];
    if (!inside) continue;
    if ((hPseudoStyle(scope.id, '::view-transition', 'pointer-events') ?? 'auto') !== 'none') return { only: [scope.self] };
    for (const n of t.now?.keys() ?? []) { const b = groupBox(scope, n, lift); if (b.events !== 'none' && x >= b.x && y >= b.y && x < b.x + b.w && y < b.y + b.h) return { only: [scope.self] }; }
  }
  return { skip };
};

/** `holder` = the document, or the element (state) of a transition on a part of the page only ("scoped"). */
function startView(d, root, options, holder = d) {
  let update = null, types = [], shadows = null;
  if (typeof options === 'function') update = options; else if (options !== undefined && options !== null) {
    if (typeof options !== 'object') throw new TypeError('not a function');
    const o = dict(options);
    if (o.update !== undefined && o.update !== null) { if (typeof o.update !== 'function') throw new TypeError('`update` is not a function'); update = o.update; }
    if (o.types !== undefined && o.types !== null) types = Array.from(o.types, str);
    // (The shadow trees whose names take part too: CSS View Transitions 2, proposed.)
    if (o.shadowRoots !== undefined) {
      if (o.shadowRoots === null || (typeof o.shadowRoots !== 'object' && typeof o.shadowRoots !== 'function') || typeof o.shadowRoots[Symbol.iterator] !== 'function') throw new TypeError('`shadowRoots` is not a sequence');
      // (Any shadow root, also of another document: those that are not in this one simply give nothing.)
      const isRoot = (r) => { try { const x = S(r); return x?.k === FRAGMENT && x.host !== undefined && x.host !== null; } catch { return false; } };
      shadows = new Set(Array.from(o.shadowRoots, (r) => { if (!isRoot(r)) throw new TypeError('Not a ShadowRoot'); return r; }));
    }
  }
  const t = { d, holder, root, update, shadows, called: false, phase: 'waiting', waits: 0, updated: Promise.withResolvers(), ready: Promise.withResolvers(), finished: Promise.withResolvers(), types: brand(oCreate(ViewTransitionTypeSet.prototype), { set: new Set(types) }) };
  t.self = brand(oCreate(ViewTransition.prototype), t);
  (d.transitions ??= new Set()).add(t);
  // (A document no longer in its window has nothing to pass between: as in Chromium, an AbortError.)
  if (!alive_(d)) { skipView(t, newError('AbortError', 'The document is not active')); return t.self; }
  if (visibilityOf(d) === 'hidden') { skipView(t, newError('InvalidStateError', 'The page is not seen')); return t.self; }
  // (A part of the page that is not in it, or not shown: nothing to pass from.)
  if (scopeGone(t)) { skipView(t, newError('InvalidStateError', 'The element cannot have a transition')); return t.self; }
  if (holder.viewing) skipView(holder.viewing, newError('AbortError', 'Another transition has begun'));
  holder.viewing = t;
  // (From now on the element of a transition on a part of the page is named "root" by the browser's sheet, unless the page names it.)
  const scope = scopeOf(t);
  if (scope) { t.shown = scope; hViewTransition(scope.id, '-', ''); }
  // (The picture of before is taken when the next frame is drawn; then the page changes.)
  beforeFrame(() => {
    if (t.phase !== 'waiting') return;
    if (scopeGone(t)) { skipView(t, newError('InvalidStateError', 'The element cannot have a transition')); return; }
    t.old = captureNames(t);
    if (t.old === null) { skipView(t, newError('InvalidStateError', 'Two elements have the same view-transition-name')); return; }
    addTimer(() => updateView(t), 0, false, []);
  });
  return t.self;
}
/** The window has another size: the passage ends at once. */
S(win).api.viewResized = () => { const t = S(document).viewing; if (t) skipView(t, newError('InvalidStateError', 'The window has another size')); };
member(Document, {
  startViewTransition(callbackOptions = undefined) { const d = D(this); return startView(d, d.self.documentElement, callbackOptions); },
  get activeViewTransition() { return D(this).viewing?.self ?? null; },
});
member(Element, {
  startViewTransition(callbackOptions = undefined) {
    const s = E(this), d = docState(s);
    // (That of the root of the page is the one of the document.)
    return s.self === d.self.documentElement ? startView(d, s.self, callbackOptions) : startView(d, s.self, callbackOptions, s);
  },
  get activeViewTransition() { const s = E(this), d = docState(s); return (s.self === d.self.documentElement ? d : s).viewing?.self ?? null; },
});
// ---- transitions between documents (CSS View Transitions 2, 3 "cross-document view transitions")

/** "Resolve @view-transition rule": the types of the last rule that counts (layers and conditions as the cascade has them),
 *  or null = "skip transition". Only the sheets of the document count, not those of shadow trees. */
function viewRuleFor(d) {
  if (visibilityOf(d) === 'hidden') return null;
  const index = new Map(), kids = new Map();
  let anon = 0, order = 0, best = null;
  // (A layer's place among its brothers is that of its first mention.)
  const declare = (above, name) => {
    let full = above;
    for (const part of name === '' ? [`\u0000${anon++}`] : name.split('.').map((x) => x.trim())) {
      const next = full === '' ? part : `${full}.${part}`;
      if (!index.has(next)) { const n = kids.get(full) ?? 0; index.set(next, n); kids.set(full, n + 1); }
      full = next;
    }
    return full;
  };
  const keyOf = (layer) => { const k = []; if (layer !== '') { const parts = layer.split('.'); for (let i = 1; i <= parts.length; i++) k.push(index.get(parts.slice(0, i).join('.')) ?? 0); } k.push(Infinity); return k; };
  const wins = (a, b) => { for (let i = 0; i < Math.min(a.length, b.length); i++) if (a[i] !== b[i]) return a[i] > b[i]; return a.length >= b.length; };
  const media = (t) => !t || S(win).api.media(t);
  const walk = (rules, layer, depth) => {
    if (depth > 64) return;
    for (const r of rules) {
      if (r.vt) { const k = keyOf(layer); order++; if (best === null || wins(k, best.k)) best = { k, vt: r.vt }; continue; }
      if (r.statement) { for (const n of headRest(r).split(',')) declare(layer, n.trim()); continue; }
      const name = /^@([\w-]+)/.exec(r.head ?? '')?.[1];
      if (name === 'layer' && r.rules) walk(r.rules, declare(layer, headRest(r)), depth + 1);
      else if (name === 'media' && r.rules) { if (media(headRest(r))) walk(r.rules, layer, depth + 1); }
      else if (name === 'supports' && r.rules) { if (supportsText(headRest(r)) === true) walk(r.rules, layer, depth + 1); }
      else if (r.type === 3) {
        if (!media(r.mediaText) || (r.supports !== null && supportsText(r.supports) !== true)) continue;
        let child = null;
        try { child = r.self.styleSheet ? S(r.self.styleSheet) : null; } catch { child = null; }
        if (child && !child.disabled) walk(rulesIn(child), r.layer === null ? layer : declare(layer, r.layer), depth + 1);
      }
    }
  };
  try {
    for (const sheet of sheetsOf({ root: d })) {
      const st = S(sheet);
      if (st.disabled || (st.owner && !media(hAttr(st.owner.id, 'media')))) continue;
      walk(rulesIn(st), '', 0);
    }
    for (const sheet of d.adopted ?? []) { const st = S(sheet); if (!st.disabled && media(st.media?.mediaText)) walk(rulesIn(st), '', 0); }
  } catch { return null; }
  if (best === null || best.vt.navigation !== 'auto') return null;
  return best.vt.types ?? [];
}
/** "Setup cross-document view-transition" in the page that is left (null = none). `goes` = where it goes (`goesTo`). */
S(win).api.outboundView = (goes) => {
  const d = S(document);
  if (!goes || goes.type === 'reload' || S(win).dead || S(win).worker) return null;
  // ("Can initiate outbound view transition": the page has been shown, and its rule says so.)
  if (d.revealed !== true && (d.readyState === 'loading' || renderBlocked(d))) return null;
  const types = viewRuleFor(d);
  if (types === null) return null;
  if (d.viewing) skipView(d.viewing, newError('AbortError', 'The page is being left'));
  if (!d.self.documentElement) return null;
  const t = { d, holder: d, root: d.self.documentElement, update: null, shadows: null, called: true, phase: 'waiting', waits: 0, outbound: true, updated: Promise.withResolvers(), ready: Promise.withResolvers(), finished: Promise.withResolvers(), types: brand(oCreate(ViewTransitionTypeSet.prototype), { set: new Set(types) }) };
  t.self = brand(oCreate(ViewTransition.prototype), t);
  (d.transitions ??= new Set()).add(t);
  d.viewing = t;
  t.at = hNow();
  return t;
};
/** After `pageswap`: the old state is taken, for the next page (null = the passage does not happen). The transition of this page is
 *  over then: the page is hidden. */
S(win).api.outboundCapture = (t) => {
  if (!t || t.phase === 'done') return null;
  const d = t.d, names = captureNames(t), size = viewOfState(d);
  const params = names === null ? null : { names, size: [size[0], size[1]], at: t.at ?? hNow() };
  t.updated.resolve(); t.result = [false];
  quietly(t.ready.promise); quietly(t.finished.promise);
  skipView(t, newError(names === null ? 'InvalidStateError' : 'AbortError', names === null ? 'Two elements have the same view-transition-name' : 'The page has been left'));
  return params;
};
/** A frame is drawn now, out of turn: the callbacks of `requestAnimationFrame` asked for until now run (before the page that is left is
 *  taken for a transition to the next one: CSS View Transitions 2, in "update the rendering"). */
S(win).api.framesNow = () => {
  const due = [...timers.values()].filter((t) => t.frame && t.win === win);
  for (const t of due) { t.at = -Infinity; planTimer(-Infinity, t); }
  for (let i = 0; i <= due.length; i++) { const t = nextTimer(); if (t === null || !due.includes(t)) break; runTimer(); }
  // (Those left, held back by the page: at their place again.)
  const next = (Math.floor(hNow() / 16) + 1) * 16;
  for (const t of due) if (timers.get(t.id) === t && t.at === -Infinity) { t.at = next; planTimer(next, t); }
};
/** "Resolve inbound cross-document view-transition", when the page is shown for the first time. */
function inboundView(d) {
  const p = d.inbound;
  d.inbound = null;
  // (A page that has kept the passage waiting too long loses it: four seconds, as in Chromium.)
  if (!p || d.viewing || hNow() - p.at > 4000) return null;
  const types = viewRuleFor(d);
  if (types === null || !d.self.documentElement) return null;
  const t = { d, holder: d, root: d.self.documentElement, update: null, shadows: null, called: true, phase: 'update-callback-called', waits: 0, old: p.names, size: p.size, updated: Promise.withResolvers(), ready: Promise.withResolvers(), finished: Promise.withResolvers(), types: brand(oCreate(ViewTransitionTypeSet.prototype), { set: new Set(types) }) };
  t.self = brand(oCreate(ViewTransition.prototype), t);
  (d.transitions ??= new Set()).add(t);
  d.viewing = t;
  t.updated.resolve(); t.result = [false];
  return t;
}
eventClass('PageRevealEvent', Event, [['viewTransition', 'any', null]]);
eventClass('PageSwapEvent', Event, [['activation', 'any', null], ['viewTransition', 'any', null]]);
/** The page is drawn for the first time (or again, when the user comes back to it): `pagereveal`. */
S(win).api.revealed = () => {
  if (S(win).dead || S(win).worker || S(document).revealed === true) return;
  const d = S(document);
  // (The page is shown when nothing holds its first picture back: HTML, "render-blocking".)
  if (renderBlocked(d)) { if (!d.revealWaits) { d.revealWaits = true; addTimer(() => { d.revealWaits = false; S(win).api.revealed(); }, 16, false, []); } return; }
  d.revealed = true;
  const t = d.inbound ? inboundView(d) : null;
  if (S(win).listeners?.length || win.onpagereveal) dispatch(S(win), win, makeEvent(win.PageRevealEvent, 'pagereveal', { viewTransition: t?.self ?? null }));
  if (t) activateView(t);
};
