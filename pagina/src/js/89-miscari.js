// Transitions and animations written in style sheets (CSS Transitions 1 and 2, CSS Animations 1 and 2): they are animations
// like those of 89-animatii.js, started, turned and stopped by the changes of the style. The page engine only says which
// elements have another style (`Pagina::css_motion`); one that runs them itself tells their events (`Page::css_motion`).

let motionParts = null, movesNow = false;
const motionKit = () => (motionParts ??= makeMotionKit());
lazy('CSSTransition CSSAnimation', motionKit);
S(win).api.styleMoves = () => {
  if (X.motionless || movesNow || S(win).dead) return;
  const d = S(document), l = hMotion(d.id);
  if (l === null) { X.motionless = true; return; }
  if (l === false || (l.length === 0 && motionParts === null)) return;
  movesNow = true;
  try { motionKit().update(d, l); } finally { movesNow = false; }
};
/** `kind` = `transitionend`, `animationstart` …; `name` = the property or the animation. */
S(win).api.tellMotion = (s, kind, name, elapsed, pseudo, animation = null) => {
  const transition = kind.startsWith('transition');
  const e = makeEvent(transition ? win.TransitionEvent : win.AnimationEvent, kind, { bubbles: true, cancelable: kind === 'transitionend', [transition ? 'propertyName' : 'animationName']: name, elapsedTime: elapsed, pseudoElement: pseudo });
  if (animation !== null) S(e).animation = animation;
  dispatch(s, s.self, e);
};
if (!frame) {
  hOn('cssMotion', (el, kind, name, elapsed, pseudo) => { const s = S(wrap(el)), w = docState(s).view; if (w && !S(w).dead && /^(?:transition(?:run|start|end|cancel)|animation(?:start|iteration|end|cancel))$/.test(kind)) S(w).api.tellMotion(s, kind, name, elapsed, pseudo); });
  // Just before a frame is drawn.
  hOn('settle', () => { if (X.focusCount) focusUnshown(); if (!X.motionless) for (const w of [...X.windows]) if (!S(w).dead) S(w).api.styleMoves?.(); });
}

function makeMotionKit() {
const K = animationKit();
class CSSTransition extends K.Animation { constructor() { illegal(); } get transitionProperty() { return S(this).css.name; } }
idl(CSSTransition);
class CSSAnimation extends K.Animation { constructor() { illegal(); } get animationName() { return S(this).css.name; } }
idl(CSSAnimation);

/** The elements (and pseudo-elements) with something that moves or that waits for its `@keyframes`. */
const recs = { all: new Set(), add(r) { this.all.add(r); X.moving.add(r); }, delete(r) { this.all.delete(r); X.moving.delete(r); } };
let generation = 0;
function recOf(el, pseudo) {
  const m = (el.motions ??= new Map());
  let r = m.get(pseudo);
  // `running`: property → animation; `done`: property → the value at which its last transition ended.
  if (r === undefined) m.set(pseudo, (r = { el, pseudo, d: null, running: new Map(), done: new Map(), anims: [] }));
  r.d = docState(el);
  return r;
}
const commas = (t) => { const out = []; let d = 0, from = 0; for (let i = 0; i <= t.length; i++) { const c = t[i]; if (c === '(') d++; else if (c === ')') d--; else if (i === t.length || (c === ',' && d === 0)) { out.push(asciiTrim(t.slice(from, i))); from = i + 1; } } return out; };
/** The first value of a property: what the page engine does not say. */
const firstOf = (p) => K.FIRST[p] ?? INITIAL.get(p) ?? START_VALUES.get(p) ?? (/^(?:margin|padding|min-|scroll-)/.test(p) ? '0px' : /^(?:top|right|bottom|left|width|height)$/.test(p) ? 'auto' : /^max-|shadow$/.test(p) ? 'none' : '');
const NOW = 0, BEFORE = 1, STARTING = 2, SAID = 3;
const ask = (r, p, when = NOW) => hMotionStyle(r.el.id, r.pseudo, p, when) ?? firstOf(p);
const valued = (r, p, when = NOW) => { const v = ask(r, p, when); return p.startsWith('--') ? asciiTrim(computedOwn(r.el, p, v) ?? '') : K.computedOf(r.el, p, v, () => v); };
/** A time in milliseconds. */
const timeOfText = (t) => { const v = mathOf(t); return v === null || v[1] !== 's' ? 0 : +(v[0] * 1000).toFixed(6); };
const easingOf = (t) => { try { return parseEasing(t); } catch { return parseEasing('ease'); } };
const unescaped = (t) => (t.includes('\\') ? t.replace(/\\(?:([0-9a-f]{1,6})\s?|([^]))/gi, (_, h, c) => (h ? String.fromCodePoint(Math.min(0x10ffff, parseInt(h, 16))) : c)) : t);
const at = (l, i) => l[i % l.length];
const FLOW_SIDES = { 'inline-start': 'left', 'inline-end': 'right', 'block-start': 'top', 'block-end': 'bottom' };
/** The physical name of a property that follows the direction of the text (written from left to right, from top to bottom). */
function physical(p) {
  const q = ALIASES.get(p) ?? p, m = /^(.*-)?(inline|block)-(start|end)(-.*)?$/.exec(q);
  if (m !== null && /^(?:margin|padding|border|inset|scroll-margin|scroll-padding)-$/.test(m[1] ?? '')) return `${m[1] === 'inset-' ? '' : m[1]}${FLOW_SIDES[`${m[2]}-${m[3]}`]}${m[4] ?? ''}`;
  return q.replace(/^(min-|max-)?(inline|block)-size$/, (_, a = '', b) => `${a}${b === 'inline' ? 'width' : 'height'}`);
}
const camel = (p) => (p.startsWith('--') ? p : p === 'float' ? 'cssFloat' : p === 'offset' ? 'cssOffset' : p.replace(/-([a-z])/g, (_, c) => c.toUpperCase()));

// ---- transitions

function transitionsOf(r) {
  const l = (p) => commas(ask(r, p)), names = l('transition-property'), durations = l('transition-duration'), delays = l('transition-delay'), easings = l('transition-timing-function'), ways = l('transition-behavior');
  /** What is written for a property; null = it does not move. */
  return (prop) => {
    for (let i = names.length - 1; i >= 0; i--) {
      const n = names[i].startsWith('--') ? names[i] : lower(names[i]);
      if (n === 'none' && names.length === 1) return null;
      if (n !== prop && !(n === 'all' && (!prop.startsWith('--') || true)) && K.sideOf(r.el, ALIASES.get(n) ?? n) !== prop && !SHORTHANDS.get(n)?.parts.some((p) => p === prop || K.sideOf(r.el, p) === prop)) continue;
      return { duration: Math.max(0, timeOfText(at(durations, i))), delay: timeOfText(at(delays, i)), easing: at(easings, i), discrete: lower(at(ways, i)) === 'allow-discrete' };
    }
    return null;
  };
}
/** Can it go from one value to the other? */
const goes = (prop, a, b, m) => a !== b && K.animatedName(camel(prop)) !== null && (m.discrete ? true : (!prop.startsWith('--') || describedOf(prop) !== undefined) && K.smooth(prop, a, b, 0.5) !== null && !(SIZED_.test(prop) && (!/\d/.test(a) || !/\d/.test(b))));
const SIZED_ = /^(?:width|height|top|right|bottom|left|min-|max-|margin|padding)/;
const LINEAR = parseEasing('linear');
const frameOf = (offset, values) => ({ offset, easing: 'linear', ease: LINEAR, composite: 'auto', values });
function startTransition(r, prop, from, to, m, turned = null) {
  const a = K.makeCss(CSSTransition, {
    frames: [frameOf(0, new Map([[camel(prop), from]])), frameOf(1, new Map([[camel(prop), to]]))],
    timing: { delay: m.delay, endDelay: 0, fill: 'backwards', iterationStart: 0, iterations: 1, duration: m.duration, direction: 'normal', easing: easingOf(m.easing) },
  }, { rank: 0, name: prop, place: generation, own: new Set(), phase: 'idle', iteration: 0, active: 0, due: true, from, end: to, reversingStart: turned === null ? from : turned.start, factor: turned === null ? 1 : turned.factor }, r);
  r.running.set(prop, a);
  r.done.delete(prop);
  recs.add(r);
  K.play(a, true);
}
function stop(a) { K.cancel(a); K.freeCss(a); }
function valueNow(r, a) {
  if (a.css.own.has('keyframes') || a.effect === null) return K.styleFor(r.el, a.css.name, r.pseudo || null).get(a.css.name) ?? a.css.end;
  const { progress } = K.computed(a.effect);
  return progress === null ? a.css.end : K.mix(a.css.name, a.css.from, a.css.end, progress, r.el);
}
/** `currentcolor` before and after: its computed value is the word, which has not changed, though the colour has
 * (CSS Color 4, "resolving `<color>` values"). The host says the word only for now: before, it is taken to be the word
 * when the value was the colour of the element. */
const followsColor = (r, prop, before, fresh) => !fresh && prop !== 'color' && /color$|^(?:fill|stroke)$/.test(prop) && lower(asciiTrim(hMotionStyle(r.el.id, r.pseudo, prop, SAID) ?? '')) === 'currentcolor' && valued(r, 'color', BEFORE) === before;
/** Is the property given by an animation (not by a transition)? Then the changes below it are not seen. */
const covered = (r, prop) => [...K.live].some((a) => a.css?.rank !== 0 && a.effect?.target === r.el && (a.effect.pseudo ?? '') === r.pseudo && K.computed(a.effect).progress !== null && K.byProperty(a.effect).has(prop));
function transitions(r, fresh, changed, hidden) {
  const props = new Set([...r.running.keys(), ...r.done.keys()]);
  for (const p of changed) if (!SHORTHANDS.has(p) && !/^(?:transition|animation)-/.test(p) && (p.startsWith('--') || !K.NOT_ANIMATED.test(p))) props.add(p);
  if (props.size === 0) return;
  const said = transitionsOf(r), still = fresh && ask(r, 'display', STARTING) === 'none';
  for (const prop of [...props].sort()) {
    const m = said(prop);
    let a = r.running.get(prop);
    if (a !== undefined) {
      const state = K.stateOf(a);
      if (a.effect === null || state === 'finished' || state === 'idle') { r.running.delete(prop); if (state !== 'idle') r.done.set(prop, a.css.end); a = undefined; }
    }
    if (m === null) { if (a) { r.running.delete(prop); stop(a); } r.done.delete(prop); continue; }
    const after = valued(r, prop), time = m.duration + m.delay;
    if (a === undefined) {
      const ended = r.done.get(prop);
      if (ended !== undefined && ended !== after) r.done.delete(prop);
      if (still || !changed.has(prop) || time <= 0 || ended === after) continue;
      const before = valued(r, prop, fresh ? STARTING : BEFORE);
      if (goes(prop, before, after, m) && !covered(r, prop) && !followsColor(r, prop, before, fresh)) startTransition(r, prop, before, after, m);
      continue;
    }
    if (a.css.end === after) continue;
    const now = valueNow(r, a);
    if (now === after || time <= 0 || !goes(prop, now, after, m)) { r.running.delete(prop); stop(a); continue; }
    // Back to where it came from: as long as it has been on its way.
    if (a.css.reversingStart === after) {
      const { progress } = K.computed(a.effect), factor = Math.max(0, Math.min(1, Math.abs((progress ?? 0) * a.css.factor + (1 - a.css.factor))));
      stop(a);
      startTransition(r, prop, now, after, { ...m, duration: m.duration * factor, delay: m.delay >= 0 ? m.delay : m.delay * factor }, { start: a.css.end, factor });
    } else { stop(a); startTransition(r, prop, now, after, m); }
  }
  // What is not shown does not move, unless it is just on its way out.
  if (hidden && !r.running.has('display') && !r.kept) { for (const a of r.running.values()) stop(a); r.running.clear(); r.done.clear(); }
}

// ---- animations

/** The `@keyframes` of a tree, by name; made again when its sheets are others. */
function keyframesIn(root) {
  const sheets = [...sheetsOf({ root }), ...(root.adopted ?? [])].map(S).filter((s) => !s.disabled), known = root.keyframes;
  for (const s of sheets) rulesIn(s);
  if (known && known.sheets.length === sheets.length && known.sheets.every((s, i) => s === sheets[i] && known.stamps[i] === s.stamp)) return known.names;
  const names = new Map(), found = [];
  // (Among rules of one name the one in the strongest cascade layer wins, then the later one: CSS Cascade 5, 6.4.3.)
  const shown = sheets.filter((s) => { const m = s.owner ? hAttr(s.owner.id, 'media') : null; return m === null || win.matchMedia(m).matches; });
  const strength = inLayers(shown, (x, layer) => { if (x.type === 7) found.push([x, layer]); }, (x) => x.type === 3 || (x.rules.length > 0 && (!/^@media/i.test(x.head) || win.matchMedia(headRest(x)).matches) && x.self.matches !== false));
  const best = new Map();
  for (const [x, layer] of found) { const k = strength(layer), was = best.get(x.name); if (was === undefined || k >= was) { best.set(x.name, k); names.set(x.name, x); } }
  root.keyframes = { sheets, stamps: sheets.map((s) => s.stamp), names };
  return names;
}
function keyframesFor(el, name) {
  for (let root = rootState(el); root; root = root.host ? rootState(S(root.self.host)) : null) {
    const k = keyframesIn(root).get(name);
    if (k !== undefined) return k;
    if (!root.host) break;
  }
  // (Those of the browser for view transitions, 94-priviri.js.)
  return name.startsWith('-ua-') ? docState(el).uaFrames?.get(name) ?? null : null;
}
/** The keyframes of a rule, in order. */
/** (A keyframe whose easing has a `var()` takes that of the animation, as all the browsers do.) */
function framesOfRule(rule, easing) {
  const out = [];
  for (const x of rule.rules) {
    const map = styleMap(x.decl), said = map.get('animation-timing-function')?.[0], own = said !== undefined && /\bvar\(/i.test(said) ? undefined : said, how = map.get('animation-composition')?.[0], text = own === undefined ? easing : commas(own)[0], ease = easingOf(text), composite = how === undefined || !['replace', 'add', 'accumulate'].includes(lower(how)) ? 'auto' : lower(how);
    for (const t of x.head.split(',')) {
      const sum = /^\s*calc\(/i.test(t) ? mathOf(t.trim()) : null, offset = sum !== null ? (sum[1] === '%' ? sum[0] / 100 : NaN) : parseFloat(t) / 100;
      if (!(offset >= 0 && offset <= 1)) continue;
      let f = out.find((y) => y.offset === offset && y.ease.text === ease.text && y.composite === composite);
      if (f === undefined) out.push((f = { offset, easing: ease.text, ease, composite, values: new Map(), ordered: true }));
      for (const [p, v] of map) {
        // (A logical property stays so: which side it is, the element says when it moves.)
        const name = p.startsWith('--') ? p : ALIASES.get(p) ?? p, k = camel(name);
        if (v[1] || SHORTHANDS.has(p) || K.animatedName(k) === null) continue;
        for (const y of out) if (y.offset === offset) y.values.delete(k);
        f.values.set(k, v[0]);
      }
    }
  }
  return out.sort((a, b) => a.offset - b.offset);
}
/** What `getKeyframes()` says: with the first and the last one, even if the rule has none, and computed values. */
function shownFrames(r, e) {
  if (e.animation?.css?.effect !== e || e.animation.owner !== r || !isShown(r) || ask(r, 'display') === 'none') { e.cssFrames = undefined; return e.self.getKeyframes(); }
  const all = new Set(e.frames.flatMap((f) => [...f.values.keys()])), list = e.frames.map((f) => ({ ...f, values: new Map(f.values) }));
  if (all.size === 0) return [];
  for (const end of [0, 1]) {
    const there = new Set(list.filter((f) => f.offset === end).flatMap((f) => [...f.values.keys()])), missing = [...all].filter((k) => !there.has(k));
    if (missing.length === 0 && list.some((f) => f.offset === end)) continue;
    let f = list.find((x) => x.offset === end && x.ease.text === e.first.text && x.composite === 'auto');
    if (f === undefined) { f = { offset: end, ease: e.first, composite: 'replace', values: new Map() }; if (end === 0) list.unshift(f); else list.push(f); }
    for (const k of missing) { const p = K.animatedName(k); f.values.set(k, (r.pseudo === '' ? computedValue_(r.el, p) : hPseudoStyle(r.el.id, r.pseudo, p)) || firstOf(p)); }
  }
  return list.map((f) => {
    const o = { offset: f.offset, computedOffset: f.offset, easing: f.ease.text, composite: f.composite };
    // (A logical property is said as the physical one it is for the element.)
    for (const [k, v] of f.values) { const p = K.sideOf(r.el, K.animatedName(k)), x = K.computedOf(r.el, p, v, () => ask(r, p)), c = /color$/.test(p) ? hCColor(x, 0, 0, 0, 1) : null; oDefine(o, camel(p), { value: c === null ? x : K.colorText(c), writable: true, enumerable: true, configurable: true }); }
    return o;
  });
}
const computedValue_ = (el, p) => hStyle(el.id, p);
const AXIS = /^(?:block|inline|x|y)$/;
/** `animation-timeline`: undefined = the time of the page, null = none. The same words give the same timeline as long as they mean the same. */
function lineFor(r, text) {
  const t = asciiTrim(text), low = lower(t), kept = (key, make) => { r.lines ??= new Map(); let x = r.lines.get(key); if (x === undefined) r.lines.set(key, (x = make())); return x; };
  if (low === 'auto' || low === '') return undefined;
  if (low === 'none') return null;
  const m = /^(scroll|view)\((.*)\)$/.exec(low);
  if (m !== null) {
    const words = m[2].trim().split(/\s+(?![^()]*\))/).filter((x) => x !== ''), axis = words.find((x) => AXIS.test(x)) ?? 'block', rest = words.filter((x) => !AXIS.test(x));
    if (m[1] === 'view') return kept(low, () => K.cssScroll({ subject: r.el, axis, inset: rest.length ? rest.join(' ') : undefined }));
    const root = docState(r.el).self.scrollingElement;
    return kept(low, () => K.cssScroll(rest[0] === 'self' ? { source: r.el, axis } : rest[0] === 'root' ? { source: root === null ? null : S(root), axis } : { near: r.el, axis }));
  }
  if (!t.startsWith('--')) return null;
  /** Does this element give its name to a timeline? */
  const named = (x) => {
    for (const kind of ['view', 'scroll']) {
      const both = hStyle(x.id, `${kind}-timeline`), names = hStyle(x.id, `${kind}-timeline-name`);
      const l = names && names !== 'none' ? commas(names) : both && both !== 'none' ? commas(both).map((v) => v.split(/\s+/)[0]) : [], i = l.lastIndexOf(t);
      if (i < 0) continue;
      const axes = commas(hStyle(x.id, `${kind}-timeline-axis`) || 'block'), words = both && !(names && names !== 'none') ? commas(both)[i].split(/\s+(?![^()]*\))/).slice(1) : [], axis = words.find((v) => AXIS.test(v)) ?? at(axes, i);
      const inset = kind === 'view' ? words.filter((v) => !AXIS.test(v)).join(' ') || at(commas(hStyle(x.id, 'view-timeline-inset') || 'auto'), i) : undefined;
      return kept(`${kind} ${x.id} ${axis} ${inset}`, () => K.cssScroll(kind === 'view' ? { subject: x, axis, inset } : { source: x, axis }));
    }
    return undefined;
  };
  for (let x = r.el; x !== null && x.k === ELEMENT; x = shownParent(x)) {
    const line = named(x);
    if (line !== undefined) return line;
    const scope = hStyle(x.id, 'timeline-scope');
    if (scope && (scope === 'all' || commas(scope).includes(t))) { for (const id of hElements(x.id)) { const y = named(S(wrap(id))); if (y !== undefined) return y; } return null; }
  }
  return null;
}
/** The two ends of `animation-range`, for the animation at the place `i`. */
function rangeFor(r, i) {
  const whole = hMotionStyle(r.el.id, r.pseudo, 'animation-range', NOW), one = (p) => { const v = hMotionStyle(r.el.id, r.pseudo, p, NOW); return v ? at(commas(v), i) : undefined; };
  let a = one('animation-range-start'), b = one('animation-range-end');
  if (whole && whole !== 'normal') {
    const l = [];
    for (const w of at(commas(whole), i).split(/\s+(?![^()]*\))/)) { const name = /^[a-z-]+$/i.test(w), last = l.at(-1); if (!name && last !== undefined && /^[a-z-]+$/i.test(last) && last !== 'normal') l[l.length - 1] = `${last} ${w}`; else l.push(w); }
    a ??= l[0]; b ??= l[1] ?? (/^[a-z]/i.test(l[0]) && l[0] !== 'normal' ? l[0].split(/\s+/)[0] : 'normal');
  }
  const read = (v, or) => { try { return v === undefined ? undefined : K.rangeIn(v, or); } catch { return undefined; } };
  return [read(a, 0), read(b, 100), `${a} ${b}`];
}
const TIMED = ['duration', 'delay', 'iterations', 'direction', 'fill'];
function animations(r, hidden) {
  // (What gives itself a `display` is shown.)
  const names = commas(ask(r, 'animation-name')).map((n) => unescaped(/^["']/.test(n) ? n.slice(1, -1) : n));
  r.kept = false;
  if (r.anims.length === 0 && names.every((n) => n === 'none')) return;
  if (hidden) {
    r.kept = names.some((n) => n !== 'none' && keyframesFor(r.el, n)?.rules.some((x) => (styleMap(x.decl).get('display')?.[0] ?? 'none') !== 'none'));
    if (!r.kept || r.anims.some((a) => K.stateOf(a) === 'finished')) { const ended = r.anims.filter((a) => K.stateOf(a) === 'finished'); for (const a of r.anims) if (!ended.includes(a)) stop(a); r.anims = ended; r.kept = false; return; }
  }
  const l = (p) => commas(ask(r, p)), durations = l('animation-duration'), delays = l('animation-delay'), counts = l('animation-iteration-count'), ways = l('animation-direction'), fills = l('animation-fill-mode'), states = l('animation-play-state'), easings = l('animation-timing-function'), lines = l('animation-timeline'), tops = l('animation-composition');
  const old = r.anims.slice(), next = [];
  for (let i = names.length - 1; i >= 0; i--) {
    if (names[i] === 'none') continue;
    recs.add(r);
    const rule = keyframesFor(r.el, names[i]), j = old.findLastIndex((a) => a.css.name === names[i]);
    if (rule === null) continue;
    const top = lower(at(tops, i)), v = { duration: Math.max(0, timeOfText(at(durations, i))), delay: timeOfText(at(delays, i)), iterations: lower(at(counts, i)) === 'infinite' ? Infinity : Math.max(0, mathOf(at(counts, i))?.[0] ?? 1), direction: lower(at(ways, i)), fill: lower(at(fills, i)),
      state: lower(at(states, i)), easing: at(easings, i), composite: ['add', 'accumulate'].includes(top) ? top : 'replace', rule, stamp: ruleText(rule), line: lineFor(r, at(lines, i)), range: null };
    if (v.line?.scroll) { v.range = rangeFor(r, i); if (v.duration === 0) v.duration = 'auto'; }
    let a = j < 0 ? null : old.splice(j, 1)[0];
    if (a === null) {
      const first = easingOf(v.easing);
      a = K.makeCss(CSSAnimation, { frames: framesOfRule(rule, v.easing), first, composite: v.composite, timing: { delay: v.delay, endDelay: 0, fill: v.fill, iterationStart: 0, iterations: v.iterations, duration: v.duration, direction: v.direction, easing: LINEAR } },
        { rank: 1, name: names[i], place: i, own: new Set(), phase: 'idle', iteration: 0, active: 0, due: true, v }, r);
      const e = a.effect;
      e.cssFrames = () => shownFrames(r, e);
      a.css.effect = e;
      if (v.line !== undefined) { a.timeline = v.line; if (v.range) [a.rangeStart, a.rangeEnd] = v.range; }
      K.play(a, true);
      if (v.state === 'paused') K.pause(a);
      K.begin(a);
    } else {
      const c = a.css, was = c.v, e = a.effect, mine = e !== null && e === c.effect;
      c.v = v; c.place = i;
      if (v.line !== was.line && !c.own.has('timeline')) { K.otherTimeline(a, v.line === undefined ? S(document.timeline) : v.line); K.begin(a); }
      if (v.range && v.range[2] !== was.range?.[2]) { [a.rangeStart, a.rangeEnd] = v.range; K.otherRange(a); }
      if (mine) {
        const t = { ...e.timing };
        let other = false;
        for (const k of TIMED) if (v[k] !== was[k] && !c.own.has(k)) { t[k] = v[k]; other = true; }
        if (other) { e.timing = t; K.updateFinished(a, false, false); }
        if ((v.easing !== was.easing || v.composite !== was.composite || v.rule !== was.rule || v.stamp !== was.stamp) && !c.own.has('keyframes')) { e.first = easingOf(v.easing); e.composite = v.composite; K.newFrames(e, framesOfRule(rule, v.easing)); K.changed(a); }
      }
      if (v.state !== was.state && !c.own.has('state') && K.stateOf(a) !== 'idle') { if (v.state === 'paused') K.pause(a); else if (was.state === 'paused') K.play(a, false); }
    }
    next.unshift(a);
  }
  for (const a of old) stop(a);
  r.anims = next;
}

// ---- their events

const PHASES = { idle: 0, before: 1, active: 2, after: 3 };
function tell(a, kind, elapsed, time, events) {
  const { el, pseudo } = a.owner ?? a.css.was, w = docState(el).view;
  const last = events.findLast((x) => x.a === a && x.css);
  if (last !== undefined && last.at > time && time !== -Infinity) time = last.at;
  events.push({ a, type: kind, time: elapsed / 1000, at: time, css: (type, t) => { if (w && !S(w).dead) S(w).api.tellMotion(el, type, a.css.name, t, pseudo, a.self); } });
}
/** At each frame: what has happened since the last one. */
function cssEvents(a, events) {
  const c = a.css, e = a.effect, was = c.phase, local = K.nowOf(a);
  c.due = false;
  if (a.owner) c.was = a.owner;
  let phase, active = 0, delay = 0, duration = 0, iteration = 0, whole = 0;
  if (e === null) phase = local === null ? 'idle' : local < 0 ? 'before' : 'after';
  else {
    ({ phase } = K.computed(e));
    const t = K.clockOf(e); ({ delay } = t); duration = K.durationOf(t); whole = K.activeOf(t);
    if (local !== null) active = Math.max(0, Math.min(local - delay, whole));
    const n = duration === 0 ? e.timing.iterations : active / duration;
    iteration = Math.floor(n + e.timing.iterationStart);
    if (duration > 0 && active === whole && n === e.timing.iterations && iteration > 0 && Number.isInteger(n + e.timing.iterationStart)) iteration--;
  }
  if (phase === 'idle' && was === 'idle') return;
  // (One that its element has let go, played again by a script, tells nothing more but its cancel: CSS Transitions 2 and CSS Animations 2, the owning element.)
  const when = (t) => (a.start === null || a.rate === 0 ? -Infinity : a.start + t / a.rate), from = Math.max(0, Math.min(-delay, whole)), to = Math.max(0, Math.min(whole + (e?.timing.endDelay ?? 0), whole)), put = (kind, x, t) => { if (a.owner) tell(a, kind, x, when(t), events); };
  c.phase = phase;
  const last = c.iteration, lived = c.active;
  c.iteration = iteration; c.active = active;
  const p = PHASES[was], q = PHASES[phase];
  if (c.rank === 0) {
    if (q === 0) { if (p !== 3) tell(a, 'transitioncancel', lived, -Infinity, events); return; }
    if (p === 0) put('transitionrun', from, 0);
    if (p < 2 && q >= 2) put('transitionstart', from, delay + from);
    if (p < 3 && q === 3) put('transitionend', to, delay + to);
    if (p === 3 && q < 3) put('transitionstart', to, delay + to);
    if (p >= 2 && q === 1) put('transitionend', 0, delay);
    return;
  }
  if (q === 0) { if (p !== 3) tell(a, 'animationcancel', lived, -Infinity, events); return; }
  if (p < 2 && q >= 2) put('animationstart', from, delay + from);
  if (p === 2 && q === 2 && iteration !== last) { const n = (last > iteration ? iteration + 1 : iteration) - (e?.timing.iterationStart ?? 0); put('animationiteration', n * duration, delay + n * duration); }
  if (p < 3 && q === 3) put('animationend', to, delay + to);
  if (p === 3 && q < 3) put('animationstart', to, delay + to);
  if (p >= 2 && q === 1) put('animationend', 0, delay);
}
/** It is being cancelled (`events` = those that wait for the next frame). */
function cssStopped(a, events) {
  const c = a.css, e = a.effect;
  if (a.owner) c.was = a.owner;
  if (c.phase !== 'idle' && c.phase !== 'after' && K.stateOf(a) !== 'idle') {
    const t = K.nowOf(a), active = t === null || e === null ? c.active : Math.max(0, Math.min(t - e.timing.delay, K.activeOf(e.timing)));
    tell(a, c.rank === 0 ? 'transitioncancel' : 'animationcancel', active, -Infinity, events);
  }
  c.phase = 'idle'; c.iteration = 0; c.active = 0;
}
K.css(cssEvents, cssStopped);

// ---- the change of the style

/** Something has left the page: what moved there stops at once, even if it comes back before the next look. */
S(win).api.motionGone = () => { for (const r of [...recs.all]) if (!connected(r.el)) { stopAll(r); r.gone = true; } };
function stopAll(r) {
  for (const a of [...r.running.values(), ...r.anims]) stop(a);
  r.running.clear(); r.done.clear(); r.anims = [];
}
const isShown = (r) => { if (!connected(r.el) || (r.pseudo !== '' && hStyle(r.el.id, 'display') === 'none')) return false; for (let x = shownParent(r.el); x; x = shownParent(x)) if (x.k === ELEMENT && hStyle(x.id, 'display') === 'none') return false; return true; };
function restyle(r, fresh, changed) {
  const hidden = ask(r, 'display') === 'none';
  animations(r, hidden);
  transitions(r, fresh, changed, hidden);
}
function update(d, l) {
  const seen = new Set();
  generation++;
  for (let i = 0; i < l.length; i += 4) {
    const r = recOf(S(wrap(l[i])), l[i + 1]);
    seen.add(r);
    const fresh = l[i + 2] || !!r.gone;
    r.gone = false;
    if (fresh) stopAll(r);
    restyle(r, fresh, new Set(l[i + 3] === '' ? [] : l[i + 3].split(' ').map((p) => (p.startsWith('--') ? p : K.sideOf(r.el, ALIASES.get(p) ?? p)))));
  }
  for (const r of [...recs.all]) {
    if (!seen.has(r)) { if (docState(r.el) !== d || !isShown(r) || (r.pseudo !== '' && /^(?:|none|normal)$/.test(ask(r, 'content')) && /^::(?:before|after)$/.test(r.pseudo))) { stopAll(r); recs.delete(r); continue; } restyle(r, false, new Set()); }
    if (r.running.size === 0 && r.anims.length === 0 && (r.done.size === 0 || !connected(r.el)) && /^(?:|none)$/.test(ask(r, 'animation-name'))) recs.delete(r);
  }
}
return { update };
}
