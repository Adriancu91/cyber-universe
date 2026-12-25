// Animations made by scripts (Web Animations Level 1): `element.animate()`, Animation, KeyframeEffect, `document.timeline`.
// The values between the keyframes are computed here; the page engine gets the style of each moment
// (`Pagina::set_animated_style`). Transitions and animations written in CSS: 89-miscari.js.

let animationParts = null;
const animationKit = () => { if (animationParts === null) { animationParts = makeAnimationKit(); (X.animationKits ??= new Set()).add(animationParts); } return animationParts; };
/** The animations of the elements that pass the test: they may be made in any window. */
function animationsOf(test) {
  const kits = X.animationKits;
  if (kits === undefined) return [];
  for (const k of kits) if (S(k.home).dead) kits.delete(k);
  if (kits.size === 1 && animationParts !== null && kits.has(animationParts)) return animationParts.of(test);
  return [...kits].flatMap((k) => k.of(test, true)).sort(animationKit().order).map((a) => a.self);
}
lazy('AnimationTimeline DocumentTimeline ScrollTimeline ViewTimeline AnimationEffect KeyframeEffect Animation AnimationPlaybackEvent', animationKit);
mixin([Element], {
  animate(keyframes, options = undefined) { const s = E(this); if (arguments.length < 1) few(1, arguments.length); const w = docState(s).view; return w && w !== win && !S(w).dead && S(w).api.animate ? S(w).api.animate(s, keyframes, options) : animationKit().animate(s, keyframes, options); },
  getAnimations(options = undefined) { const s = E(this), d = dict(options), only = d.pseudoElement === undefined || d.pseudoElement === null ? null : pseudoAsked(d.pseudoElement); styleMoves(docState(s)); return animationsOf((x, pseudo) => (x === s && pseudo === only) || (!!d.subtree && only === null && animationKit().under(x, s))); },
});
idl(Element);
member(Document, {
  get timeline() { const d = D(this); return (d.timeline ??= animationKit().timelineOf(d)); },
  getAnimations() { const d = D(this); styleMoves(d); return animationsOf((x) => connected(x) && docState(x) === d && rootState(x) === d); },
});
mixin([ShadowRoot], { getAnimations() { const r = S(this); styleMoves(docState(r)); return animationsOf((x) => rootState(x) === r); } });
idl(ShadowRoot);
S(win).api.animate = (s, keyframes, options) => animationKit().animate(s, keyframes, options);
/** The name of a pseudo-element as it is read back; what is none is a SyntaxError. */
function pseudoAsked(v) {
  if (v === null) return null;
  const t = str(v), m = /^::?([a-z-]+)(\(.*\))?$/i.exec(t), n = m === null ? '' : lower(m[1]);
  const plain = /^(?:before|after|first-line|first-letter|marker|backdrop|selection|placeholder|file-selector-button|target-text|spelling-error|grammar-error|checkmark|picker-icon|details-content|cue|cue-region|scroll-marker|scroll-marker-group|column|search-text|view-transition|-webkit-[a-z-]+)$/, named = /^(?:view-transition-(?:group|image-pair|old|new|group-children)|highlight|part|slotted|scroll-button|picker|cue|cue-region)$/;
  if (m === null || (t[1] !== ':' && !/^(?:before|after|first-line|first-letter)$/.test(n)) || !(m[2] === undefined ? plain : named).test(n) || (m[2] !== undefined && asciiTrim(m[2].slice(1, -1)) === '')) fail('SyntaxError', `'${t}' is not a pseudo-element`);
  return `::${n}${m[2] ?? ''}`;
}

// ---- easing (CSS Easing Functions)

const NAMED_EASINGS = { linear: [0, 0, 1, 1], ease: [0.25, 0.1, 0.25, 1], 'ease-in': [0.42, 0, 1, 1], 'ease-out': [0, 0, 0.58, 1], 'ease-in-out': [0.42, 0, 0.58, 1] };
const NUMBER = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;
/** → { text, at(progress, before) }; a TypeError = it is none. */
function parseEasing(v) {
  const t = lower(asciiTrim(v.replace(/\/\*.*?\*\//gs, " ").replace(/\\([0-9a-f]{1,6})\s?/gi, (_, h) => String.fromCodePoint(Math.min(0x10ffff, parseInt(h, 16)))))), bad = () => { throw new TypeError(`'${v}' is not a valid value for easing`); };
  if (t === 'linear') return { text: t, at: (p) => p };
  if (Object.hasOwn(NAMED_EASINGS, t)) return { text: t, at: bezier(...NAMED_EASINGS[t]) };
  if (t === 'step-start') return { text: 'steps(1, start)', at: steps(1, 'start') };
  if (t === 'step-end') return { text: 'steps(1)', at: steps(1, 'end') };
  const m = /^([a-z-]+)\(([^()]*)\)$/.exec(t), a = m ? m[2].split(',').map(asciiTrim) : bad();
  if (m[1] === 'cubic-bezier') {
    if (a.length !== 4 || !a.every((x) => NUMBER.test(x))) bad();
    const n = a.map(Number);
    if (n[0] < 0 || n[0] > 1 || n[2] < 0 || n[2] > 1) bad();
    const e = EXACT_EASINGS.get(`cubic-bezier(${n.join(',')})`), exact = e !== undefined && e.every((x, i) => +cssNumber(`${x}`) === n[i]) ? e : n;
    return { text: `cubic-bezier(${n.join(', ')})`, at: bezier(...exact) };
  }
  if (m[1] === 'steps') {
    if (a.length < 1 || a.length > 2 || !/^\+?\d+$/.test(a[0])) bad();
    const n = +a[0], how = a[1] ?? 'end';
    if (!['start', 'end', 'jump-start', 'jump-end', 'jump-none', 'jump-both'].includes(how) || n < (how === 'jump-none' ? 2 : 1)) bad();
    return { text: how === 'end' || how === 'jump-end' ? `steps(${n})` : `steps(${n}, ${how})`, at: steps(n, how) };
  }
  if (m[1] === 'linear') {
    const l = [];
    for (const x of a) {
      const p = x.split(/\s+/), n = p.filter((y) => NUMBER.test(y)), at = p.filter((y) => /%$/.test(y) && NUMBER.test(y.slice(0, -1))).map((y) => parseFloat(y) / 100);
      if (n.length !== 1 || n.length + at.length !== p.length || at.length > 2) bad();
      if (at.length === 0) l.push([+n[0], null]); else for (const q of at) l.push([+n[0], q]);
    }
    if (l.length < 2) bad();
    l[0][1] ??= 0; l[l.length - 1][1] ??= 1;
    let most = -Infinity;
    for (const x of l) if (x[1] !== null) x[1] = most = Math.max(most, x[1]);
    for (let i = 1; i < l.length; i++) if (l[i][1] === null) { let j = i; while (l[j][1] === null) j++; const from = l[i - 1][1], n = j - i + 1; for (let k = i; k < j; k++) l[k][1] = from + (l[j][1] - from) * (k - i + 1) / n; }
    return { text: `linear(${l.map(([v, q]) => `${v} ${+(q * 100).toFixed(6)}%`).join(', ')})`, at: (p) => {
      let i = l.findLastIndex((x) => x[1] <= p);
      i = Math.max(0, Math.min(l.length - 2, i));
      const [a1, b1] = l[i], [a2, b2] = l[i + 1];
      return b1 === b2 ? a2 : a1 + (a2 - a1) * (p - b1) / (b2 - b1);
    } };
  }
  return bad();
}
function bezier(x1, y1, x2, y2) {
  const f = (a, b, t) => ((1 - 3 * b + 3 * a) * t + (3 * b - 6 * a)) * t * t + 3 * a * t, slope = (a, b, t) => 3 * (1 - 3 * b + 3 * a) * t * t + 2 * (3 * b - 6 * a) * t + 3 * a;
  return (p) => {
    if (p <= 0) return p < 0 ? p * (x1 > 0 ? y1 / x1 : y1 === 0 && x2 > 0 ? y2 / x2 : 0) : 0;
    if (p >= 1) return p > 1 ? 1 + (p - 1) * (x2 < 1 ? (1 - y2) / (1 - x2) : y2 === 1 && x1 < 1 ? (1 - y1) / (1 - x1) : 0) : 1;
    let t = p, low = 0, high = 1;
    for (let i = 0; i < 60; i++) {
      const d = f(x1, x2, t) - p;
      if (Math.abs(d) < 1e-12) break;
      if (d > 0) high = t; else low = t;
      const k = slope(x1, x2, t), n = t - d / k;
      t = k > 1e-9 && n > low && n < high ? n : (low + high) / 2;
    }
    return f(y1, y2, t);
  };
}
function steps(n, how) {
  const first = how === 'start' || how === 'jump-start' || how === 'jump-both', jumps = how === 'jump-none' ? n - 1 : how === 'jump-both' ? n + 1 : n;
  return (p, before) => {
    let k = Math.floor(p * n) + (first ? 1 : 0);
    if (before && Number.isInteger(p * n)) k--;
    if (p >= 0 && k < 0) k = 0;
    if (p <= 1 && k > jumps) k = jumps;
    return k / jumps;
  };
}

function makeAnimationKit() {
// ---- values between two others

/** First values that no shorthand needs to know. */
const FIRST = { opacity: '1', 'font-weight': '400', 'font-size': '16px', 'border-spacing': '0px', visibility: 'visible', 'z-index': 'auto', order: '0', display: 'inline', 'background-color': 'rgba(0, 0, 0, 0)', color: 'rgb(0, 0, 0)', 'vertical-align': 'baseline', 'text-shadow': 'none', 'box-shadow': 'none', filter: 'none', transform: 'none' };

const LENGTHS = { px: 1, in: 96, cm: 96 / 2.54, mm: 9.6 / 2.54, q: 2.4 / 2.54, pt: 4 / 3, pc: 16 };
/** A length with a part of the box (`calc(50% - 20px)`) → [px, %, plain number]; null = something else. */
function linearOf(t) {
  let i = 0;
  const space = () => { while (t[i] === ' ') i++; };
  const one = () => {
    space();
    const f = /^(?:calc)?\(/i.exec(t.slice(i));
    if (f) { i += f[0].length; const v = sum(); space(); return t[i++] === ')' ? v : null; }
    const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(%|[a-z]+)?/i.exec(t.slice(i));
    if (!m) return null;
    i += m[0].length;
    const n = +m[1], u = lower(m[2] ?? '');
    return u === '' ? [0, 0, n] : u === '%' ? [0, n, 0] : Object.hasOwn(LENGTHS, u) ? [n * LENGTHS[u], 0, 0] : null;
  };
  const plain = (v) => v[0] === 0 && v[1] === 0;
  const product = () => { let v = one(); for (;;) { space(); const o = t[i]; if (v === null || (o !== '*' && o !== '/')) return v; i++; const w = one(); if (w === null) return null; const [a, b] = plain(w) ? [v, w[2]] : [w, v[2]]; if (!plain(w) && (o === '/' || !plain(v))) return null; v = a.map((x) => (o === '*' ? x * b : x / b)); } };
  const sum = () => { let v = product(); for (;;) { space(); const o = t[i]; if (v === null || (o !== '+' && o !== '-')) return v; i++; const w = product(); if (w === null) return null; v = v.map((x, j) => (o === '+' ? x + w[j] : x - w[j])); } };
  const v = one();
  space();
  return v === null || i < t.length || v.some((x) => x - x !== 0) || (v[2] !== 0 && !plain(v)) ? null : v;
}
const linearText = ([px, pct, n]) => (n !== 0 ? short(n) : pct === 0 ? `${short(px)}px` : px === 0 ? `${short(pct)}%` : `calc(${short(pct)}% ${px < 0 ? '-' : '+'} ${short(Math.abs(px))}px)`);
/** The sums in a value that can be worked out. */
function worked(v) {
  let out = '', i = 0;
  for (;;) {
    const j = v.slice(i).search(/\bcalc\(/i);
    if (j < 0) return out + v.slice(i);
    let d = 0, k = i + j + 4;
    for (; k < v.length; k++) if (v[k] === '(') d++; else if (v[k] === ')' && --d === 0) break;
    const c = v.slice(i + j, k + 1), l = linearOf(c);
    // (A whole value that is not a plain sum, `calc(sign(320px - 20px) * 180%)`, is worked out when it comes to one number.)
    const m = l === null && c === asciiTrim(v) ? mathText(c, true) : null;
    out += v.slice(i, i + j) + (l !== null ? linearText(l) : m !== null && !m.includes('(') ? m : c);
    i = k + 1;
  }
}
/** A value as its numbers and what stands between them: [texts, numbers with units]; colours become their numbers. */
function partsOf(t) {
  const texts = [], numbers = [], re = /url\((?:"[^"]*"|'[^']*'|[^()"']*)\)|#[0-9a-f]{3,8}\b|\bcalc\((?:[^()]|\([^()]*\))*\)|[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?(%|[a-z]+)?|[a-z-]+\(?|[^]/gi;
  let text = '';
  for (let m; (m = re.exec(t)) !== null;) {
    let x = m[0];
    const first = x.charCodeAt(0);
    if ((first === 117 || first === 85) && /^url\(/i.test(x)) { text += x; continue; }
    // A colour function with all that is in it, brackets in brackets too.
    if (x.endsWith('(') && COLOR_FUNCTIONS.has(lower(x.slice(0, -1)))) {
      let d = 1, j = re.lastIndex;
      for (; j < t.length && d > 0; j++) if (t[j] === '(') d++; else if (t[j] === ')') d--;
      x = t.slice(m.index, j);
      re.lastIndex = j;
    }
    const color = first === 35 || (x.endsWith(')') && COLOR_FUNCTIONS.has(lower(x.slice(0, x.indexOf('('))))) || (/^[a-z]+$/i.test(x) && x !== 'none') ? colorOf(x) : null;
    const sum = color === null && x.length > 5 && /^calc\(/i.test(x) ? linearOf(x) : null;
    if (sum !== null) { texts.push(text); numbers.push({ sum }); text = ''; }
    else if (color !== null) { texts.push(text); numbers.push(color); text = ''; }
    else if (/^[+-]?[\d.]/.test(x)) { texts.push(text); let n = parseFloat(x), u = lower(m[1] ?? ''); if (Object.hasOwn(LENGTHS, u)) { n *= LENGTHS[u]; u = 'px'; } numbers.push({ n, u }); text = ''; }
    else text += x;
  }
  texts.push(text);
  return [texts, numbers];
}
const COLOR_FUNCTIONS = new Set(['rgb', 'rgba', 'hsl', 'hsla', 'hwb', 'lab', 'lch', 'oklab', 'oklch', 'color', 'color-mix', 'light-dark', 'contrast-color', 'alpha']);
/** What `currentcolor` is in the values mixed now. */
const BLACK = [0, 0, 0, 1];
let current = BLACK;
/** The colour of an element (of its parent for `color` itself), for `currentcolor`. */
function currentOf(el, prop) {
  let x = el;
  if (prop === 'color') { const p = hParent(el.id); x = p === null || hKind(p) !== ELEMENT ? null : S(wrap(p)); }
  return (x === null ? null : hCColor(styleOf(x, 'color') || '#000', 0, 0, 0, 1)?.slice(0, 4)) ?? [0, 0, 0, 1];
}
/** A colour: sRGB (`color`) and Oklab (`lab`); `old` = written in one of the old ways, mixed in sRGB (CSS Color 4, 12.1). */
function colorOf(x) {
  const c = hCColor(x, current[0], current[1], current[2], current[3]);
  if (c === null) return null;
  const k = hCColor(x, current[0], current[1], current[2], current[3], true);
  return { color: c.slice(0, 4), lab: k === null ? null : k.slice(0, 4), old: k === null || k[4] === true };
}
const short = (n) => `${+n.toFixed(6)}`;
// (The channels come as f32 and the progress through an easing: a hair below a half still goes up.)
function colorText([r, g, b, a]) { const c = [r, g, b].map((v) => Math.min(255, Math.round(Math.max(0, Math.min(1, v)) * 255 + 1e-3))); return a >= 1 ? `rgb(${c.join(', ')})` : `rgba(${c.join(', ')}, ${+Math.max(0, a).toFixed(3)})`; }
const labText = ([l, a, b, al]) => `oklab(${short(Math.max(0, Math.min(1, l)))} ${short(a)} ${short(b)}${al >= 1 ? '' : ` / ${short(Math.max(0, al))}`})`;
/** Two colours mixed with premultiplied alpha: in sRGB when both are written the old way, else in Oklab. */
function colorBetween(p, q, k, add) {
  const old = p.old && q.old, x = old || p.lab === null ? p.color : p.lab, y = old || q.lab === null ? q.color : q.lab;
  const al = add ? Math.min(1, x[3] + y[3]) : Math.max(0, Math.min(1, x[3] + (y[3] - x[3]) * k));
  const v = [0, 1, 2].map((j) => (al <= 0 ? 0 : (add ? x[j] * x[3] + y[j] * y[3] : x[j] * x[3] * (1 - k) + y[j] * y[3] * k) / al));
  return old || p.lab === null || q.lab === null ? colorText(v.concat(al)) : labText(v.concat(al));
}
/** `k` = where between `a` and `b`; with `add`, `b` comes on top of `a`. null = there is nothing between them. */
function between(a, b, k, add = false) {
  const [x, n] = partsOf(a), [y, m] = partsOf(b);
  if (n.length !== m.length || x.some((t, i) => t.replace(/\s+/g, ' ') !== y[i].replace(/\s+/g, ' '))) return null;
  if (n.length === 0) return null;
  let out = y[0];
  for (let i = 0; i < n.length; i++) {
    const p = n[i], q = m[i];
    if (p.color && q.color) out += colorBetween(p, q, k, add);
    else if (p.color || q.color) return null;
    else if (p.sum || q.sum || (p.u !== q.u && /^(?:px|%)$/.test(p.u) && /^(?:px|%)$/.test(q.u))) {
      const l = (z) => z.sum ?? (z.u === 'px' ? [z.n, 0, 0] : z.u === '%' ? [0, z.n, 0] : z.u === '' && z.n === 0 ? [0, 0, 0] : null), c = l(p), d = l(q);
      if (c === null || d === null) return null;
      const v = c.map((z, j) => (add ? z + d[j] : z + (d[j] - z) * k));
      // (A length moving to a percentage keeps both parts: at the start it is `calc(0% + 40px)`, CSS Values 4, 10.)
      out += !add && v[2] === 0 && v[1] === 0 && v[0] !== 0 && (c[1] !== 0 || d[1] !== 0) ? `calc(0% + ${short(v[0])}px)` : linearText(v);
    } else {
      let { u } = q, from = p.n, to = q.n;
      if (p.u !== u) { if (p.n === 0 && p.u === '') from = 0; else if (q.n === 0 && u === '') u = p.u; else return null; }
      out += short(add ? from + to : from + (to - from) * k) + u;
    }
    out += y[i + 1];
  }
  return out;
}
const functionsOf = (t) => (lower(t) === 'none' ? [] : [...t.matchAll(/([a-z0-9]+)\(([^()]*(?:\([^()]*\)[^()]*)*)\)/gi)].map((m) => [lower(m[1]), m[2].split(',').map(asciiTrim)]));
const SAME_FUNCTION = { scale: '1', scalex: '1', scaley: '1', scalez: '1', scale3d: '1' }, TRANSFORM_CASE = { translatex: 'translateX', translatey: 'translateY', translatez: 'translateZ', scalex: 'scaleX', scaley: 'scaleY', scalez: 'scaleZ', rotatex: 'rotateX', rotatey: 'rotateY', rotatez: 'rotateZ', skewx: 'skewX', skewy: 'skewY' };
/** The function of the same kind that changes nothing. */
const sameFunction = ([name, args]) => [name, name === 'perspective' ? ['none'] : name === 'matrix' ? ['1', '0', '0', '1', '0', '0'] : name === 'matrix3d' ? UNIT().map(String) : args.map((v) => SAME_FUNCTION[name] ?? (/^calc\(/i.test(v) ? '0px' : v.replace(/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?/i, '0')))];
/** Two lists of transforms: function by function while they are alike, the rest by their matrices (CSS Transforms 2, 11). */
function transformBetween(a, b, k) {
  const x = functionsOf(a), y = functionsOf(b), out = [];
  const nothing = sameFunction;
  const rest = (l, from) => l.slice(from).map(functionText).join(' ') || 'none';
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const p = x[i] ?? nothing(y[i]), q = y[i] ?? nothing(x[i]), mat = /^matrix/.test(p[0]) + /^matrix/.test(q[0]);
    // (Two matrices are alike: they move between them as matrices, and the list goes on.)
    const v = mat === 2 ? matrixBetween(functionText(p), functionText(q), k) : mat === 1 ? null : functionBetween(p, q, k);
    if (v === null) { const m = matrixBetween(rest(x, i), rest(y, i), k); if (m === null) return null; out.push(m); break; }
    out.push(v);
  }
  return out.length === 0 ? 'none' : out.join(' ');
}
const functionText = ([n, g]) => `${TRANSFORM_CASE[n] ?? n}(${g.join(', ')})`;
/** The shapes with fewer arguments said with more: first in the plane, then in space. */
const wideFunction = ([n, g]) => (n === 'translatex' ? ['translate', [g[0], '0px']] : n === 'translatey' ? ['translate', ['0px', g[0]]] : n === 'translate' && g.length === 1 ? ['translate', [g[0], '0px']] : n === 'scalex' ? ['scale', [g[0], '1']] : n === 'scaley' ? ['scale', ['1', g[0]]] : n === 'scale' && g.length === 1 ? ['scale', [g[0], g[0]]] : n === 'skew' && g.length === 1 ? ['skew', [g[0], '0deg']] : [n, g]);
function deepFunction(f) {
  const [n, g] = wideFunction(f);
  return n === 'translate' ? ['translate3d', [g[0], g[1], '0px']] : n === 'translatez' ? ['translate3d', ['0px', '0px', g[0]]] : n === 'scale' ? ['scale3d', [g[0], g[1], '1']] : n === 'scalez' ? ['scale3d', ['1', '1', g[0]]]
    : n === 'rotate' || n === 'rotatez' ? ['rotate3d', ['0', '0', '1', g[0]]] : n === 'rotatex' ? ['rotate3d', ['1', '0', '0', g[0]]] : n === 'rotatey' ? ['rotate3d', ['0', '1', '0', g[0]]] : [n, g];
}
/** Two functions of a list; null = they have nothing in common. */
function functionBetween(p, q, k) {
  const alike = () => p[0] === q[0] && p[1].length === q[1].length;
  if (!alike()) { p = wideFunction(p); q = wideFunction(q); }
  if (!alike()) { p = deepFunction(p); q = deepFunction(q); }
  if (!alike()) return null;
  if (p[0] === 'perspective') {
    // (By how much it bends: one over the distance, which is at least 1px; `none` bends nothing.)
    const bend = (t) => { if (lower(t) === 'none') return 0; const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)px$/i.exec(t); return m === null ? null : 1 / Math.max(1, +m[1]); };
    const u = bend(p[1][0]), w = bend(q[1][0]);
    if (u === null || w === null || !Number.isFinite(u) || !Number.isFinite(w)) return null;
    const v = u + (w - u) * k;
    return `perspective(${v <= 0 ? 'none' : `${short(1 / v)}px`})`;
  }
  if (p[0] === 'rotate3d') {
    const turn = (g) => { const n = g.slice(0, 3).map(Number), a = turnOf(g[3]); return n.some(Number.isNaN) || !a ? undefined : { axis: n, angle: a.angle }; };
    const t = turnMix(turn(p[1]), turn(q[1]), k);
    return t === null ? null : `rotate3d(${t.axis.map(six).join(', ')}, ${six(t.angle)}deg)`;
  }
  const l = [];
  for (let j = 0; j < p[1].length; j++) { const v = between(p[1][j], q[1][j], k); if (v === null) return null; l.push(v); }
  // (What changes nothing at the end is not said.)
  if ((p[0] === 'translate' && l[1] === '0px') || (p[0] === 'scale' && l[0] === l[1])) l.pop();
  return functionText([p[0], l]);
}
/** The element whose values are mixed now: percentages are of its box. */
let mixing = null;
const SPACE_ALWAYS = true;
// (Matrices of space as 16 numbers, column after column: [i * 4 + j] is m(i+1)(j+1) of DOMMatrix.)
const UNIT = () => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
/** `a` after `b` (a.multiply(b) of DOMMatrix). */
function times(a, b) { const o = []; for (let i = 0; i < 4; i++) for (let j = 0; j < 4; j++) { let v = 0; for (let n = 0; n < 4; n++) v += a[n * 4 + j] * b[i * 4 + n]; o.push(v); } return o; }
const det3 = (a, b, c, d, e, f, g, h, i) => a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
function minor(m, r, c) { const l = []; for (let i = 0; i < 4; i++) if (i !== r) for (let j = 0; j < 4; j++) if (j !== c) l.push(m[i * 4 + j]); return det3(...l); }
const det4 = (m) => [0, 1, 2, 3].reduce((s, c) => s + (c % 2 ? -1 : 1) * m[c] * minor(m, 0, c), 0);
function inverse4(m) { const d = det4(m); if (d === 0) return null; const o = []; for (let r = 0; r < 4; r++) for (let c = 0; c < 4; c++) o.push(((r + c) % 2 ? -1 : 1) * minor(m, c, r) / d); return o; }
/** CSS Transforms 2, 13.1.1: a matrix of space cut into its bending, move, sizes, leanings and turn (a quaternion). */
function cutSpace(src) {
  if (src[15] === 0) return null;
  const m = src.map((v) => v / src[15]), bent = [...m];
  bent[3] = 0; bent[7] = 0; bent[11] = 0; bent[15] = 1;
  if (det4(bent) === 0) return null;
  let perspective = [0, 0, 0, 1];
  if (m[3] !== 0 || m[7] !== 0 || m[11] !== 0) { const r = [m[3], m[7], m[11], m[15]], t = inverse4(bent); perspective = [0, 1, 2, 3].map((j) => t[j * 4] * r[0] + t[j * 4 + 1] * r[1] + t[j * 4 + 2] * r[2] + t[j * 4 + 3] * r[3]); }
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], size = (a) => Math.hypot(a[0], a[1], a[2]), mix = (a, b, s, t) => a.map((v, i) => v * s + b[i] * t);
  const row = [0, 1, 2].map((i) => [m[i * 4], m[i * 4 + 1], m[i * 4 + 2]]), scale = [0, 0, 0], skew = [0, 0, 0];
  scale[0] = size(row[0]);
  if (scale[0] === 0) return null;
  row[0] = row[0].map((v) => v / scale[0]);
  skew[0] = dot(row[0], row[1]); row[1] = mix(row[1], row[0], 1, -skew[0]);
  scale[1] = size(row[1]);
  if (scale[1] === 0) return null;
  row[1] = row[1].map((v) => v / scale[1]); skew[0] /= scale[1];
  skew[1] = dot(row[0], row[2]); row[2] = mix(row[2], row[0], 1, -skew[1]);
  skew[2] = dot(row[1], row[2]); row[2] = mix(row[2], row[1], 1, -skew[2]);
  scale[2] = size(row[2]);
  if (scale[2] === 0) return null;
  row[2] = row[2].map((v) => v / scale[2]); skew[1] /= scale[2]; skew[2] /= scale[2];
  const [r1, r2] = [row[1], row[2]], across = [r1[1] * r2[2] - r1[2] * r2[1], r1[2] * r2[0] - r1[0] * r2[2], r1[0] * r2[1] - r1[1] * r2[0]];
  if (dot(row[0], across) < 0) for (let i = 0; i < 3; i++) { scale[i] = -scale[i]; row[i] = row[i].map((v) => -v); }
  const q = [1 + row[0][0] - row[1][1] - row[2][2], 1 - row[0][0] + row[1][1] - row[2][2], 1 - row[0][0] - row[1][1] + row[2][2], 1 + row[0][0] + row[1][1] + row[2][2]].map((v) => 0.5 * Math.sqrt(Math.max(v, 0)));
  if (row[2][1] > row[1][2]) q[0] = -q[0];
  if (row[0][2] > row[2][0]) q[1] = -q[1];
  if (row[1][0] > row[0][1]) q[2] = -q[2];
  return { perspective, translate: [m[12], m[13], m[14]], scale, skew, q };
}
/** CSS Transforms 2, 13.1.3: the parts put back together. */
function joinSpace(d) {
  let m = UNIT();
  for (let i = 0; i < 4; i++) m[i * 4 + 3] = d.perspective[i];
  for (let i = 0; i < 4; i++) for (let j = 0; j < 3; j++) m[12 + i] += d.translate[j] * m[j * 4 + i];
  const [x, y, z, w] = d.q, r = UNIT();
  [[1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w)], [2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w)], [2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)]].forEach((l, i) => l.forEach((v, j) => { r[i * 4 + j] = v; }));
  m = times(m, r);
  for (const [n, at] of [[2, 9], [1, 8], [0, 4]]) if (d.skew[n]) { const t = UNIT(); t[at] = d.skew[n]; m = times(m, t); }
  for (let i = 0; i < 3; i++) for (let j = 0; j < 4; j++) m[i * 4 + j] *= d.scale[i];
  return m;
}
/** Two matrices of space, part by part; the turn along the sphere of quaternions. null = one cannot be cut. */
function spaceBetween(a, b, k) {
  const p = cutSpace(a), q = cutSpace(b), w = (u, v) => u + (v - u) * k;
  if (p === null || q === null) return null;
  const dot = Math.max(-1, Math.min(1, p.q.reduce((s, c, i) => s + c * q.q[i], 0)));
  let turn = p.q;
  if (Math.abs(dot) < 1 - 1e-12) { const theta = Math.acos(dot), f = Math.sin(k * theta) / Math.sqrt(1 - dot * dot), g = Math.cos(k * theta) - dot * f; turn = p.q.map((c, i) => c * g + q.q[i] * f); }
  const m = joinSpace({ perspective: p.perspective.map((v, i) => w(v, q.perspective[i])), translate: p.translate.map((v, i) => w(v, q.translate[i])), scale: p.scale.map((v, i) => w(v, q.scale[i])), skew: p.skew.map((v, i) => w(v, q.skew[i])), q: turn });
  return `matrix3d(${m.map((v) => `${+v.toPrecision(15) + 0}`).join(', ')})`;
}
/** CSS Transforms 1, 12.2: a flat matrix is cut into how far it moves, scales, turns and leans. */
function matrixBetween(a, b, k) {
  let m, n;
  if (mixing !== null) { a = flatTransform(mixing, a); b = flatTransform(mixing, b); }
  try { m = new win.DOMMatrix(a); n = new win.DOMMatrix(b); } catch { return null; }
  // (Flat ones are cut as matrices of space too, so that their leaning moves: as browsers do.)
  if (!m.is2D || !n.is2D || SPACE_ALWAYS) { const v = spaceBetween(Array.from(m.toFloat64Array()), Array.from(n.toFloat64Array()), k); if (v === null || !m.is2D || !n.is2D) return v; const l = v.slice(9, -1).split(', '); return `matrix(${[0, 1, 4, 5, 12, 13].map((i) => l[i]).join(', ')})`; }
  const cut = (x) => {
    let [a1, b1, c1, d1] = [x.a, x.b, x.c, x.d];
    const det = a1 * d1 - b1 * c1;
    if (det === 0) return null;
    let sx = Math.hypot(a1, b1), sy = Math.hypot(c1, d1);
    if (det < 0) { if (a1 < d1) sx = -sx; else sy = -sy; }
    a1 /= sx; b1 /= sx; c1 /= sy; d1 /= sy;
    const angle = Math.atan2(b1, a1), s = Math.sin(-angle), c = Math.cos(-angle);
    return { e: x.e, f: x.f, sx, sy, angle: angle * 180 / Math.PI, m: [a1 * c - b1 * s, a1 * s + b1 * c, c1 * c - d1 * s, c1 * s + d1 * c] };
  };
  const p = cut(m), q = cut(n), w = (u, v) => u + (v - u) * k;
  if (p === null || q === null) return null;
  if ((p.sx < 0 && q.sy < 0) || (p.sy < 0 && q.sx < 0)) { p.sx = -p.sx; p.sy = -p.sy; p.angle += p.angle < 0 ? 180 : -180; }
  p.angle ||= 360; q.angle ||= 360;
  if (Math.abs(p.angle - q.angle) > 180) { if (p.angle > q.angle) p.angle -= 360; else q.angle -= 360; }
  const r = w(p.angle, q.angle) * Math.PI / 180, l = p.m.map((v, i) => w(v, q.m[i])), s = Math.sin(r), c = Math.cos(r), sx = w(p.sx, q.sx), sy = w(p.sy, q.sy);
  return `matrix(${[(l[0] * c - l[1] * s) * sx, (l[0] * s + l[1] * c) * sx, (l[2] * c - l[3] * s) * sy, (l[2] * s + l[3] * c) * sy, w(p.e, q.e), w(p.f, q.f)].map(short).join(', ')})`;
}
// ---- the transforms of their own: `translate`, `scale`, `rotate` (CSS Transforms 2, 8 and 9)

/** `translate` as three lengths; `none` is no move. */
function movesOf(t) {
  const w = asciiTrim(t);
  if (w === '' || lower(w) === 'none') return ['0px', '0px', '0px'];
  const l = cssList(w, ' ');
  return l.length < 1 || l.length > 3 ? null : [l[0], l[1] ?? '0px', l[2] ?? '0px'];
}
/** The last ones that are nothing are not said. */
function movesText(l) {
  const zero = (v) => v === '0px' || v === '0', out = [...l];
  if (zero(out[2])) { out.pop(); if (zero(out[1])) out.pop(); }
  return out.join(' ');
}
/** `scale` as three numbers; `none` is 1 1 1. */
function sizesOf(t) {
  const w = asciiTrim(t);
  if (w === '' || lower(w) === 'none') return [1, 1, 1];
  const l = cssList(w, ' ').map((v) => (/%$/.test(v) ? parseFloat(v) / 100 : NUMBER.test(v) ? +v : NaN));
  if (l.length < 1 || l.length > 3 || l.some((n) => Number.isNaN(n))) return null;
  return [l[0], l[1] ?? l[0], l[2] ?? 1];
}
function sizesText(l) {
  const [x, y, z] = l.map(short);
  return z !== '1' ? `${x} ${y} ${z}` : x === y ? x : `${x} ${y}`;
}
const ANGLES = { deg: 1, rad: 180 / Math.PI, grad: 0.9, turn: 360 };
/** `rotate` as an axis and an angle in degrees; null for `none`. */
function turnOf(t) {
  const w = lower(asciiTrim(t));
  if (w === '' || w === 'none') return null;
  let axis = [0, 0, 1], angle = null;
  const nums = [];
  for (const v of cssList(w, ' ')) {
    const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(deg|rad|grad|turn)$/.exec(v);
    if (m !== null) angle = +m[1] * ANGLES[m[2]];
    else if (v === 'x') axis = [1, 0, 0];
    else if (v === 'y') axis = [0, 1, 0];
    else if (v === 'z') axis = [0, 0, 1];
    else if (NUMBER.test(v)) nums.push(+v);
    else if (v === '0') angle = 0;
    else return undefined;
  }
  if (nums.length === 3) axis = nums;
  else if (nums.length !== 0) return undefined;
  return angle === null ? undefined : { axis, angle };
}
const unit = (v) => { const n = Math.hypot(v[0], v[1], v[2]); return n === 0 ? [0, 0, 1] : v.map((x) => x / n); };
/** (Six figures, as a browser writes a computed value back.) */
const six = (n) => `${Math.abs(n) < 1e-9 ? 0 : +n.toPrecision(6)}`;
function turnText({ axis, angle }) {
  const a = axis.map(six);
  return a[0] === '0' && a[1] === '0' && a[2] === '1' ? `${six(angle)}deg` : `${a.join(' ')} ${six(angle)}deg`;
}
/** A turn as a quaternion (x, y, z, w). */
function quaternionOf({ axis, angle }) {
  const [x, y, z] = unit(axis), h = angle * Math.PI / 360, s = Math.sin(h);
  return [x * s, y * s, z * s, Math.cos(h)];
}
function turnOfQuaternion(q) {
  const n = Math.hypot(q[0], q[1], q[2]);
  if (n < 1e-12) return { axis: [0, 0, 1], angle: 0 };
  return { axis: [q[0] / n, q[1] / n, q[2] / n], angle: 2 * Math.atan2(n, q[3]) * 180 / Math.PI };
}
/** Two turns: about the same axis by their angles, else along the sphere of quaternions (CSS Transforms 2, 13.1.3). */
function turnBetween(a, b, k) {
  const p = turnOf(a), q = turnOf(b);
  if (p === undefined || q === undefined) return null;
  if (p === null && q === null) return 'none';
  const t = turnMix(p ?? { axis: q.axis, angle: 0 }, q ?? { axis: p.axis, angle: 0 }, k);
  return t === null ? null : turnText(t);
}
function turnMix(p, q, k) {
  if (!p || !q) return null;
  if (p.angle === 0) p = { axis: q.axis, angle: 0 };
  if (q.angle === 0) q = { axis: p.axis, angle: 0 };
  const u = unit(p.axis), v = unit(q.axis);
  if (u.every((x, i) => Math.abs(x - v[i]) < 1e-9)) return { axis: v, angle: p.angle + (q.angle - p.angle) * k };
  let x = quaternionOf(p);
  const y = quaternionOf(q);
  // (The shorter way round: q and -q are the same turn; a whole turn about another axis is no turn.)
  if (x.reduce((s, c, i) => s + c * y[i], 0) < 0) x = x.map((c) => -c);
  const dot = Math.max(-1, Math.min(1, x.reduce((s, c, i) => s + c * y[i], 0))), theta = Math.acos(dot);
  if (Math.abs(1 - dot * dot) < 1e-12) return turnOfQuaternion(k < 0.5 ? x : y);
  const w = Math.sin(k * theta) / Math.sqrt(1 - dot * dot), c = Math.cos(k * theta) - dot * w;
  return turnOfQuaternion(x.map((e, i) => e * c + y[i] * w));
}
/** One turn after another: the angles added about the same axis, else the quaternions multiplied. */
function turnOnTop(under, v, how = 'add') {
  const p = turnOf(under), q = turnOf(v);
  if (p === undefined || q === undefined) return null;
  if (p === null) return q === null ? 'none' : turnText({ axis: unit(q.axis), angle: q.angle });
  if (q === null) return turnText({ axis: unit(p.axis), angle: p.angle });
  return turnText(turnAdd(p, q));
}
function turnAdd(p, q) {
  if (p.angle === 0) p = { axis: q.axis, angle: 0 };
  if (q.angle === 0) q = { axis: p.axis, angle: 0 };
  const u = unit(p.axis), w = unit(q.axis);
  if (u.every((x, i) => Math.abs(x - w[i]) < 1e-9)) return { axis: w, angle: p.angle + q.angle };
  return turnOfQuaternion(quaternionTimes(quaternionOf(p), quaternionOf(q)));
}
/** The turn `b`, then `a` (as `a` then `b` in a list of transforms). */
const quaternionTimes = ([x1, y1, z1, w1], [x2, y2, z2, w2]) => [w1 * x2 + x1 * w2 + y1 * z2 - z1 * y2, w1 * y2 - x1 * z2 + y1 * w2 + z1 * x2, w1 * z2 + x1 * y2 - y1 * x2 + z1 * w2, w1 * w2 - x1 * x2 - y1 * y2 - z1 * z2];
/** `translate`, `scale`, `rotate` between `a` and `b`; with `add`, `b` on top of `a`. */
function ownTransformBetween(prop, a, b, k, add = false, how = 'add') {
  if (prop === 'rotate') return add ? turnOnTop(a, b, how) : turnBetween(a, b, k);
  if (prop === 'scale') {
    const x = sizesOf(a), y = sizesOf(b);
    if (x === null || y === null) return null;
    if (lower(asciiTrim(a)) === 'none' && lower(asciiTrim(b)) === 'none') return 'none';
    return sizesText(x.map((n, i) => (!add ? n + (y[i] - n) * k : how === 'accumulate' ? n + y[i] - 1 : n * y[i])));
  }
  const x = movesOf(a), y = movesOf(b);
  if (x === null || y === null) return null;
  if (lower(asciiTrim(a)) === 'none' && lower(asciiTrim(b)) === 'none') return 'none';
  // (Nothing moved between a length and a percentage is said as a percentage.)
  const l = x.map((v, i) => { const r = between(v, y[i], k, add); return r === '0px' && (/%/.test(v) || /%/.test(y[i])) ? '0%' : r; });
  return l.includes(null) ? null : movesText(l);
}
/** A value that only jumps from one to the other: in the middle, but what is shown or not is shown all the way. */
function jump(prop, a, b, k) {
  if ((prop === 'display' && (a === 'none') !== (b === 'none')) || (prop === 'content-visibility' && (a === 'hidden') !== (b === 'hidden'))) { const off = prop === 'display' ? 'none' : 'hidden'; return k <= 0 ? a : k >= 1 ? b : a === off ? b : a; }
  return k < 0.5 ? a : b;
}
const FILTER_FIRST = { brightness: '1', contrast: '1', opacity: '1', saturate: '1', 'hue-rotate': '0deg', blur: '0px', grayscale: '0', invert: '0', sepia: '0' };
/** The functions of a `filter`, with what is in them: `drop-shadow(rgb(0, 0, 0) 1px 2px)` whole. */
function filtersOf(t) {
  const out = [];
  if (lower(t) === 'none') return out;
  for (const m of t.matchAll(/([a-z-]+)\(((?:[^()]|\([^()]*\))*)\)/gi)) out.push([lower(m[1]), asciiTrim(m[2]) || (FILTER_FIRST[lower(m[1])] ?? '')]);
  return out;
}
function filterBetween(a, b, k) {
  const x = filtersOf(a), y = filtersOf(b), out = [];
  const nothing = (f) => [f[0], f[0] === 'drop-shadow' ? 'rgba(0, 0, 0, 0) 0px 0px 0px' : FILTER_FIRST[f[0]]];
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const p = x[i] ?? nothing(y[i]), q = y[i] ?? nothing(x[i]);
    if (p[0] !== q[0]) return null;
    let v;
    if (p[0] === 'drop-shadow') v = shadowBetween(p[1], q[1], k);
    else { const [m, n] = [p[1], q[1]].map((z) => (/%$/.test(z) ? short(parseFloat(z) / 100) : z)); v = between(m, n, k); if (v !== null && p[0] !== 'hue-rotate') { const n_ = parseFloat(v); if (n_ < 0) v = v.replace(/^-[\d.e-]+/, '0'); if (/^(?:grayscale|invert|opacity|sepia)$/.test(p[0]) && n_ > 1) v = '1'; } }
    if (v === null || v === undefined) return null;
    out.push(`${p[0]}(${v})`);
  }
  return out.length === 0 ? 'none' : out.join(' ');
}
/** The shadows of a list: { color, l: [x, y, blur, spread], inset }. */
function shadowsOf(t) {
  const out = [];
  if (lower(t) === 'none') return out;
  for (const one of t.split(/,(?![^()]*\))/)) {
    const s = { color: null, l: [], inset: false };
    for (const w of asciiTrim(one).split(/\s+(?![^()]*\))/)) {
      if (lower(w) === 'inset') s.inset = true;
      else if (/^[+-]?[\d.]/.test(w) || /^calc/i.test(w)) { const l = linearOf(w); if (l === null || l[1] !== 0) return null; s.l.push(l[0]); }
      else { const c = hCColor(w, current[0], current[1], current[2], current[3]); if (c === null) return null; s.color = c.slice(0, 4); }
    }
    if (s.l.length < 2) return null;
    out.push(s);
  }
  return out;
}
const shadowText = (s, n) => `${colorText(s.color ?? [0, 0, 0, 1])} ${Array.from({ length: n }, (_, i) => `${short(i === 2 ? Math.max(0, s.l[i] ?? 0) : s.l[i] ?? 0)}px`).join(' ')}${s.inset ? ' inset' : ''}`;
/** `add` = one by one on top of the others. */
function shadowBetween(a, b, k, n = 3, add = false) {
  const x = shadowsOf(a), y = shadowsOf(b), out = [];
  if (x === null || y === null) return null;
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const nothing = (s) => ({ color: [0, 0, 0, 0], l: [0, 0, 0, 0], inset: s.inset }), p = x[i] ?? nothing(y[i]), q = y[i] ?? nothing(x[i]);
    if (p.inset !== q.inset) return null;
    const c = p.color ?? [0, 0, 0, 1], d = q.color ?? [0, 0, 0, 1], al = add ? Math.min(1, c[3] + d[3]) : Math.max(0, Math.min(1, c[3] + (d[3] - c[3]) * k));
    out.push(shadowText({ inset: p.inset, l: [0, 1, 2, 3].map((j) => { const u = p.l[j] ?? 0, v = q.l[j] ?? 0; return add ? u + v : u + (v - u) * k; }), color: [0, 1, 2].map((j) => (al <= 0 ? 0 : (add ? c[j] * c[3] + d[j] * d[3] : c[j] * c[3] * (1 - k) + d[j] * d[3] * k) / al)).concat(al) }, n));
  }
  return out.length === 0 ? 'none' : out.join(', ');
}
/** (A shape or a ray is said as in the style, also the value under the animation: a ray without its usual size.) */
const asStyled = (prop, t) => ((prop === 'offset-path' || prop === 'clip-path' || prop === 'shape-outside') && typeof t === 'string' && t.includes('(') ? longhandValue(prop, t) || t : t);
const mixValues = (prop, a, b, k) => { a = asStyled(prop, a); b = asStyled(prop, b); const v = smooth(prop, a, b, k); return v === null || v === undefined ? jump(prop, a, b, k) : k < 0 || k > 1 ? held(prop, notLess(prop, v)) : v; };
/** What the property allows, after a mix or a sum that went past its ends (CSS Fonts 4: a weight from 1 to 1000, a width
 * and an adjustment of the size not below zero). */
function held(prop, v) {
  if (typeof v !== 'string') return v;
  if (prop === 'font-weight' && NUMBER.test(v)) return short(Math.max(1, Math.min(1000, +v)));
  if ((prop === 'font-stretch' || prop === 'font-width') && /^-[\d.]+(?:e[+-]?\d+)?%$/i.test(v)) return '0%';
  if (prop === 'font-size-adjust') return v.replace(/(^|\s)-[\d.]+(?:e[+-]?\d+)?$/i, '$10');
  return v;
}
/** A custom property that a script has described moves like a property of its kind. */
const LIKE = { length: 'left', percentage: 'left', 'length-percentage': 'left', color: 'color', integer: 'z-index', 'transform-function': 'transform', 'transform-list': 'transform' };
const described = (prop) => describedOf(prop)?.kinds ?? null;
function ownBetween(prop, a, b, k, how = undefined) {
  const kinds = described(prop);
  if (kinds === null) return null;
  for (const t of kinds) {
    if (t.kind === undefined || t.kind === 'image' || t.kind === 'url' || t.kind === 'custom-ident' || t.kind === 'string' || (ofKind([t], a) === null) || (ofKind([t], b) === null)) continue;
    const like = LIKE[t.kind], one = (x, y) => (how !== undefined ? (like ? onTop(like, x, y, how) : between(x, y, 0, true)) : like ? (x === y ? x : smooth(like, x, y, k)) : between(x, y, k));
    if (t.many === '' || t.kind === 'transform-list') return one(a, b);
    const cutAt = t.many === '#' ? ',' : ' ', [x, y] = [a, b].map((v) => cssList(v, cutAt));
    if (x.length !== y.length) return null;
    const out = x.map((v, i) => one(v, y[i]));
    return out.includes(null) ? null : out.join(t.many === '#' ? ', ' : ' ');
  }
  return null;
}
/** Cuts at `c` outside of brackets. */
function cssList(v, c) {
  const out = [];
  let d = 0, from = 0;
  for (let i = 0; i < v.length; i++) { if (v[i] === '(') d++; else if (v[i] === ')') d--; else if (v[i] === c && d === 0) { out.push(v.slice(from, i)); from = i + 1; } }
  out.push(v.slice(from));
  return out.map((x) => x.trim()).filter((x) => x !== '');
}
/** Two paths with the same commands; a flag of an arc is one when there is something of it. */
function pathBetween(a, b, k) {
  if (!a.startsWith('path(') || !b.startsWith('path(')) return null;
  const [x, y] = [a, b].map((t) => absolutePath(pathSteps(unquoted(t.slice(5, -1).trim()))));
  if (x.length !== y.length || x.length === 0 || x.some((s, i) => s.type !== y[i].type)) return null;
  return `path("${pathText(x.map((s, i) => ({ type: s.type, values: s.values.map((v, j) => { const n = v + (y[i].values[j] - v) * k; return s.type === 'A' && (j === 3 || j === 4) ? (n > 0 ? 1 : 0) : n; }) })))}")`;
}
/** null = there is nothing between them. */
/** The four sides of `border-image-*` and `mask-border-*`, each one a number, a length or a percentage. */
const BOX_NUMBERS = /^(?:border-image|mask-border)-(?:outset|slice|width)$/;
/** Four sides said as few as they can be (CSSOM, the shorthands of four): `0 0 0 0` is `0`; `fill` stays at the end. */
function boxShort(v) {
  const l = asciiTrim(v).split(/\s+(?![^()]*\))/), fill = l.filter((t) => lower(t) === 'fill'), n = l.filter((t) => lower(t) !== 'fill');
  if (n.length === 0 || n.length > 4) return v;
  const [a, b = a, c = a, d = b] = n, out = [a, b, c, d];
  if (d === b) { out.pop(); if (c === a) { out.pop(); if (b === a) out.pop(); } }
  return [...out, ...fill].join(' ');
}
/** The four sides said all four (and `fill` at the end); the value itself if it is not such. */
function boxFour(v) {
  const l = asciiTrim(v).split(/\s+(?![^()]*\))/), fill = l.filter((t) => lower(t) === 'fill'), n = l.filter((t) => lower(t) !== 'fill');
  if (n.length === 0 || n.length > 4) return v;
  const [a, b = a, c = a, d = b] = n;
  return [a, b, c, d, ...fill].join(' ');
}
/** The layers of a value of many layers (CSS Backgrounds 3, „repeatable list”): when there are not as many on both sides,
 * each list is said again until both have the least common multiple. */
const LAYERED = /^(?:background-position(?:-[xy])?|mask-position(?:-[xy])?|background-size|mask-size)$/;
function layersBetween(prop, a, b, k) {
  const x = cssList(a, ','), y = cssList(b, ',');
  if (x.length === y.length || x.length === 0 || y.length === 0 || x.length * y.length > 1024) return undefined;
  const gcd = (p, q) => (q === 0 ? p : gcd(q, p % q)), n = (x.length * y.length) / gcd(x.length, y.length), out = [];
  for (let i = 0; i < n; i++) { const v = smooth(prop, asciiTrim(x[i % x.length]), asciiTrim(y[i % y.length]), k); if (v === null || v === undefined) return null; out.push(v); }
  return out.join(', ');
}
/** CSS Gaps 1: the lists of the rules in gaps. Repeats with a number are said out; without `repeat(auto, …)` the two
 * lists are said again to their least common multiple (a „repeatable list”); with one on both sides, the items before it
 * and after it must be as many, and the insides of the two auto repeats go to their least common multiple. */
const GAP_MIX = /^(?:column|row)-rule-(?:width|color)$/;
function gapTree(t) {
  const items = gapItems(t);
  if (items === null) return null;
  const out = { lead: [], auto: null, trail: [] };
  for (const item of items) {
    const r = gapRepeat(item);
    if (r === undefined) return null;
    const side = out.auto === null ? out.lead : out.trail;
    if (r === null) { if (item.length !== 1) return null; side.push(item[0]); continue; }
    const l = r[1].map((x) => (x.length === 1 ? x[0] : null));
    if (l.includes(null)) return null;
    if (r[0] === 'auto') { if (out.auto !== null) return null; out.auto = l; continue; }
    const n = +r[0];
    if (!(n >= 1) || n * l.length > 1024) return null;
    for (let i = 0; i < n; i++) side.push(...l);
  }
  return out;
}
/** Each item of a list of the rules in gaps through `f`, repeats kept; null = it is not such a list. */
function gapMap(t, f) {
  const items = gapItems(t);
  if (items === null) return null;
  const out = [];
  for (const item of items) {
    const r = gapRepeat(item);
    if (r === undefined || (r === null && item.length !== 1)) return null;
    if (r === null) { out.push(f(item[0])); continue; }
    if (r[1].some((x) => x.length !== 1)) return null;
    out.push(`repeat(${r[0]}, ${r[1].map((x) => f(x[0])).join(', ')})`);
  }
  return out.join(', ');
}
const gapGcd = (p, q) => (q === 0 ? p : gapGcd(q, p % q));
/** Two lists item by item to their least common multiple; null = one of them does not go. */
function gapPairs(x, y, one) {
  if (x.length === 0 || y.length === 0) return x.length === y.length ? [] : null;
  const n = (x.length * y.length) / gapGcd(x.length, y.length), out = [];
  if (n > 4096) return null;
  for (let i = 0; i < n; i++) { const v = one(x[i % x.length], y[i % y.length]); if (v === null || v === undefined) return null; out.push(v); }
  return out;
}
/** A width of a rule snapped as a border is (CSS Backgrounds 4): under one pixel it is one, above it whole pixels. */
const snapped = (v) => { const m = /^(-?[\d.]+(?:e[+-]?\d+)?)px$/i.exec(v); if (m === null) return v; const n = +m[1]; return `${n <= 0 ? 0 : n < 1 ? 1 : Math.floor(n + 1e-9)}px`; };
/** undefined = two single values (the usual way); null = they do not go together. */
function gapMix(prop, a, b, one) {
  const single = (t) => !/,|repeat\(/i.test(t.replace(/\([^()]*\)/g, ''));
  const plain = single(a) && single(b) && !/^repeat\(/i.test(a) && !/^repeat\(/i.test(b);
  if (plain && prop !== 'row-rule-width') return undefined;
  const x = gapTree(a), y = gapTree(b);
  if (x === null || y === null) return null;
  const width = prop.endsWith('width'), item = (p, q) => { const v = one(p, q); return v === null || v === undefined ? null : width ? snapped(v) : v; };
  if ((x.auto === null) !== (y.auto === null)) return null;
  if (x.auto === null) { const l = gapPairs(x.lead, y.lead, item); return l === null ? null : l.join(', '); }
  if (x.lead.length !== y.lead.length || x.trail.length !== y.trail.length) return null;
  const lead = gapPairs(x.lead, y.lead, item), inner = gapPairs(x.auto, y.auto, item), trail = gapPairs(x.trail, y.trail, item);
  return lead === null || inner === null || trail === null ? null : [...lead, `repeat(auto, ${inner.join(', ')})`, ...trail].join(', ');
}
function smooth(prop, a, b, k) {
  if (a === b) return b;
  if (GAP_MIX.test(prop)) { const v = gapMix(prop, a, b, (p, q) => (p === q ? p : between(p, q, k))); if (v !== undefined) return v; }
  if (LAYERED.test(prop)) { const v = layersBetween(prop, a, b, k); if (v !== undefined) return v; }
  // (Images do not move by their numbers: a gradient goes to another one at once, CSS Images 3, 2.)
  if (/^(?:background-image|border-image-source|mask-border-source|mask-image|list-style-image)$/.test(prop)) return null;
  if ((prop === 'transform-origin' || prop === 'perspective-origin') && a.split(/\s+(?![^()]*\))/).length !== b.split(/\s+(?![^()]*\))/).length) { const z = (t) => (t.split(/\s+(?![^()]*\))/).length === 2 ? `${t} 0px` : t); a = z(a); b = z(b); }
  if (BOX_NUMBERS.test(prop) && (boxFour(a) !== a || boxFour(b) !== b)) { a = boxFour(a); b = boxFour(b); if (/fill/i.test(a) !== /fill/i.test(b)) return null; }
  // (A corner and `border-spacing` have two lengths; one said is both, and a corner with the same two says one.)
  if (prop === 'border-spacing' || /^border-(?:top|bottom|start|end)-(?:left|right|start|end)-radius$/.test(prop)) {
    const two = (t) => { const l = asciiTrim(t).split(/\s+(?![^()]*\))/); return l.length === 1 ? `${l[0]} ${l[0]}` : t; }, x = two(a), y = two(b);
    if (x !== a || y !== b || prop !== 'border-spacing') { const v = smooth(prop === 'border-spacing' ? prop : 'border-radius-pair', x, y, k); if (v === null) return null; const l = v.split(/\s+(?![^()]*\))/); return prop !== 'border-spacing' && l.length === 2 && l[0] === l[1] ? l[0] : v; }
  }
  if (prop === 'transform') { const v = transformBetween(a, b, k); if (v !== null) return v; }
  else if (prop === 'translate' || prop === 'scale' || prop === 'rotate') return ownTransformBetween(prop, a, b, k);
  else if (prop === 'd') return pathBetween(a, b, k);
  else if (prop.startsWith('--')) return ownBetween(prop, a, b, k);
  else if (prop === 'filter' || prop === 'backdrop-filter') return filterBetween(a, b, k);
  else if (prop === 'box-shadow' || prop === 'text-shadow') return shadowBetween(a, b, k, prop === 'box-shadow' ? 4 : 3);
  else if (prop === 'vertical-align' && (lower(a) === 'baseline' || lower(b) === 'baseline')) return smooth(prop, lower(a) === 'baseline' ? '0px' : a, lower(b) === 'baseline' ? '0px' : b, k);
  else if (prop === 'font-style') {
    // (CSS Fonts 4: `normal` moves as `oblique 0deg`, `oblique` alone is 14deg; `italic` only jumps.)
    const angle = (t) => { const w = lower(asciiTrim(t)); if (w === 'normal') return 0; const m = /^oblique(?:\s+([+-]?(?:\d+\.?\d*|\.\d+))deg)?$/.exec(w); return m === null ? null : m[1] === undefined ? 14 : +m[1]; };
    const x = angle(a), y = angle(b);
    if (x !== null && y !== null) { const v = Math.max(-90, Math.min(90, x + (y - x) * k)); return k === 0 ? a : k === 1 ? b : v === 0 ? 'normal' : `oblique ${short(v)}deg`; }
  }
  // (CSS Fonts 4, 9.1: between two palettes, a mix of them.)
  else if (prop === 'font-palette') return k <= 0 ? a : k >= 1 ? b : paletteMix(`palette-mix(in oklab, ${a}, ${b} ${short(k * 100)}%)`) ?? (k < 0.5 ? a : b);
  else if (prop === 'visibility') { if ((a === 'visible') !== (b === 'visible')) return k <= 0 ? a : k >= 1 ? b : 'visible'; }
  else if (!prop.startsWith('--') && !/^(?:font-family|content|display|position|z-index|order|counter-(?:increment|reset|set))$/.test(prop)) {
    let v = between(a, b, k);
    if (v !== null) {
      if (prop === 'opacity') v = short(Math.max(0, Math.min(1, /%$/.test(v) ? parseFloat(v) / 100 : +v)));
      else if (/^(?:width|height|min-|max-|padding|border.*(?:width|radius|pair)|border-spacing|font-size|line-height|border-image-(?:outset|slice)|mask-border-(?:outset|slice|width))/.test(prop)) v = v.replace(/(^|\s)-[\d.]+(?:e-?\d+)?(px|%|)/g, '$10$2');
      if (BOX_NUMBERS.test(prop)) v = boxShort(v);
      return v;
    }
  } else if (prop === 'z-index' || prop === 'order') { if (NUMBER.test(a) && NUMBER.test(b)) return `${Math.floor(+a + (+b - +a) * k + 0.5 + 1e-7)}`; }
  return null;
}
/** CSS Transforms 2, 16: `v` accumulated on `under`, function by function while they are alike (the shorter list is
 * made long with functions that change nothing), the rest by their matrices. null = it cannot be done. */
function transformOnTop(under, v) {
  const x = functionsOf(under), y = functionsOf(v), out = [];
  const nothing = sameFunction;
  const rest = (l, from) => l.slice(from).map(functionText).join(' ') || 'none';
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const p = x[i] ?? nothing(y[i]), q = y[i] ?? nothing(x[i]), f = /^matrix/.test(p[0]) || /^matrix/.test(q[0]) ? null : functionOnTop(p, q);
    if (f === null) { const m = matrixOnTop(rest(x, i), rest(y, i)); if (m === null) return null; out.push(m); break; }
    out.push(f);
  }
  return out.join(' ');
}
function functionOnTop(p, q) {
  const alike = () => p[0] === q[0] && p[1].length === q[1].length;
  if (!alike()) { p = wideFunction(p); q = wideFunction(q); }
  if (!alike()) { p = deepFunction(p); q = deepFunction(q); }
  if (!alike()) return null;
  if (p[0] === 'perspective') {
    const bend = (t) => { if (lower(t) === 'none') return 0; const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)px$/i.exec(t); return m === null || +m[1] <= 0 ? null : 1 / +m[1]; };
    const u = bend(p[1][0]), w = bend(q[1][0]);
    return u === null || w === null ? null : `perspective(${u + w <= 0 ? 'none' : `${short(1 / (u + w))}px`})`;
  }
  if (p[0] === 'rotate3d') {
    const turn = (g) => { const n = g.slice(0, 3).map(Number), a = turnOf(g[3]); return n.some(Number.isNaN) || !a ? null : { axis: n, angle: a.angle }; };
    const a = turn(p[1]), b = turn(q[1]);
    if (a === null || b === null) return null;
    const t = turnAdd(a, b);
    return `rotate3d(${t.axis.map(six).join(', ')}, ${six(t.angle)}deg)`;
  }
  const sized = /^scale/.test(p[0]), l = [];
  for (let j = 0; j < p[1].length; j++) { const v = between(p[1][j], q[1][j], 0, true); if (v === null) return null; l.push(sized ? `${+v - 1}` : v); }
  return functionText([p[0], l]);
}
/** Two matrices accumulated by their parts: moves, leanings and bending added, sizes as a + b - 1, the turns one after the other. */
function matrixOnTop(a, b) {
  let m, n;
  if (mixing !== null) { a = flatTransform(mixing, a); b = flatTransform(mixing, b); }
  try { m = new win.DOMMatrix(a); n = new win.DOMMatrix(b); } catch { return null; }
  const p = cutSpace(Array.from(m.toFloat64Array())), q = cutSpace(Array.from(n.toFloat64Array()));
  if (p === null || q === null) return null;
  const add = (u, v) => u.map((c, i) => c + v[i]);
  const r = joinSpace({ perspective: [...add(p.perspective, q.perspective).slice(0, 3), p.perspective[3] + q.perspective[3] - 1], translate: add(p.translate, q.translate), scale: p.scale.map((c, i) => c + q.scale[i] - 1), skew: add(p.skew, q.skew), q: quaternionTimes(p.q, q.q) });
  const t = (v) => `${+v.toPrecision(15) + 0}`;
  return m.is2D && n.is2D ? `matrix(${[0, 1, 4, 5, 12, 13].map((i) => t(r[i])).join(', ')})` : `matrix3d(${r.map(t).join(', ')})`;
}
function onTop(prop, under, v, how = 'add') {
  if (GAP_MIX.test(prop) && under !== '') { const x = gapMix(prop, under, v, (p, q) => between(p, q, 0, true)); if (x !== undefined) return x ?? v; }
  if (prop.startsWith('--')) return under === '' ? v : ownBetween(prop, under, v, 0, how) ?? v;
  if (/^(?:box|text)-shadow$/.test(prop)) { const n = prop === 'box-shadow' ? 4 : 3, x = how === 'accumulate' ? shadowBetween(under, v, 1, n, true) : null, l = x === null ? [...(shadowsOf(under || 'none') ?? []), ...(shadowsOf(v) ?? [])] : []; return x ?? (l.length === 0 ? 'none' : l.map((s) => shadowText(s, n)).join(', ')); }
  if (prop === 'vertical-align') { if (lower(under) === 'baseline' || under === '') under = '0px'; if (lower(v) === 'baseline') v = '0px'; }
  if ((prop === 'transform-origin' || prop === 'perspective-origin') && under !== '') { const n = (t) => t.split(/\s+(?![^()]*\))/).length, z = (t) => (n(t) === 2 ? `${t} 0px` : t); if (n(under) !== n(v)) { under = z(under); v = z(v); } }
  if (BOX_NUMBERS.test(prop) && under !== '') { const x = boxFour(under), y = boxFour(v); if (/fill/i.test(x) !== /fill/i.test(y)) return v; const t = between(x.replace(/\s*fill/i, ''), y.replace(/\s*fill/i, ''), 0, true); return t === null ? v : boxShort(t + (/fill/i.test(y) ? ' fill' : '')); }
  // (What cannot be cut into its parts is not accumulated: the value stays as it is.)
  if (prop === 'transform' && how === 'accumulate' && under !== '' && under !== 'none' && v !== 'none') return transformOnTop(under, v) ?? v;
  if (/^(?:filter|backdrop-filter)$/.test(prop) && how === 'accumulate' && under !== '' && under !== 'none' && v !== 'none') {
    const x = functionsOf(under), y = functionsOf(v);
    if (x.length === y.length && x.every((f, i) => f[0] === y[i][0] && f[1].length === y[i][1].length) && !/matrix/.test(under)) {
      const one = /^(?:scale|brightness|contrast|opacity|saturate)/;
      const l = x.map((f, i) => { const g = y[i], args = f[1].map((a, j) => { const b = g[1][j], s = between(a, b, 0, true); return s !== null && one.test(f[0]) ? `${+s - 1}` : s; }); return args.includes(null) ? null : `${TRANSFORM_CASE[f[0]] ?? f[0]}(${args.join(', ')})`; });
      if (!l.includes(null)) return l.join(' ');
    }
  }
  if (prop === 'translate' || prop === 'scale' || prop === 'rotate') return under === '' ? v : ownTransformBetween(prop, under, v, 0, true, how) ?? v;
  if (prop === 'transform' || prop === 'filter' || prop === 'backdrop-filter') return under === 'none' || under === '' ? v : v === 'none' ? under : `${under} ${v}`;
  return under === '' ? v : held(prop, between(under, v, 0, true) ?? v);
}

// ---- timelines

/** The time of the last frame: it stays the same while the scripts of one moment run. */
let lastTime = 0;
function frameTime() {
  if (S(win).dead) return null;
  const now = hNow();
  // (While one script works, however long, it is the same time.)
  if (X.frameTurn === (X.turn ?? 0) && now - X.frameRead < 200 && X.frameOf === win) return lastTime;
  X.frameTurn = X.turn ?? 0; X.frameRead = now; X.frameOf = win;
  const at = X.frameAt !== undefined && (X.inFrame || (now >= X.frameNow && now < X.frameNow + 16)) ? X.frameNow : Math.floor(now / 16) * 16;
  return (lastTime = Math.max(lastTime, at - startTime, 0));
}
class AnimationTimeline { constructor() { illegal(); } get currentTime() { const s = S(this); return told(s, timeOf(s)); } get duration() { return S(this).scroll ? percent(100) : null; } }
idl(AnimationTimeline);
class DocumentTimeline extends AnimationTimeline {
  constructor(options = undefined) { const o = dict(options).originTime, s = { timeline: true, origin: o === undefined ? 0 : +o }; if (!Number.isFinite(s.origin)) throw new TypeError('not a finite number'); const t = brand(oCreate(new.target.prototype), s); s.self = t; return t; }
}
idl(DocumentTimeline);
// (Scroll-driven Animations 1.) The time of such a timeline is how far its box is scrolled: inside this file a number from 0 to 100,
// for scripts a percentage.
const percent = (n) => new win.CSSUnitValue(n, 'percent'), pixels = (n) => new win.CSSUnitValue(n, 'px');
const told = (line, n) => (n === null || n === undefined || !line?.scroll ? n ?? null : percent(n));
const AXES = ['block', 'inline', 'x', 'y'];
class ScrollTimeline extends AnimationTimeline {
  constructor(options = undefined) {
    const d = dict(options), s = { timeline: true, scroll: true, axis: 'block', source: undefined };
    if (d.source !== undefined) { if (d.source !== null && (!branded(d.source) || S(d.source).k !== ELEMENT)) throw new TypeError('The source is not an element'); s.source = d.source === null ? null : S(d.source); } else s.source = document.scrollingElement === null ? null : S(document.scrollingElement);
    if (d.axis !== undefined) s.axis = oneWord(d.axis, AXES);
    const t = brand(oCreate(new.target.prototype), s); s.self = t; return t;
  }
  get source() { return sourceOf(S(this))?.self ?? null; }
  get axis() { return S(this).axis; }
}
idl(ScrollTimeline);
class ViewTimeline extends ScrollTimeline {
  constructor(options = undefined) {
    super({ axis: dict(options).axis, source: null });
    const d = dict(options), s = S(this);
    if (d.subject !== undefined && d.subject !== null && (!branded(d.subject) || S(d.subject).k !== ELEMENT)) throw new TypeError('The subject is not an element');
    s.subject = d.subject === undefined || d.subject === null ? null : S(d.subject);
    s.inset = insetsIn(d.inset);
  }
  get subject() { return S(this).subject?.self ?? null; }
  get startOffset() { const g = partsSeen(S(this)); return g === null ? null : pixels(g.cover[0]); }
  get endOffset() { const g = partsSeen(S(this)); return g === null ? null : pixels(g.cover[1]); }
}
idl(ViewTimeline);
/** How much is left out at the two ends of what is seen: functions of its size; null = `auto`. */
function insetsIn(v) {
  if (v === undefined) return [null, null];
  const one = (x) => {
    if (x === 'auto') return null;
    const n = branded(x) ? S(x) : null;
    if (n?.num === 'unit') { if (n.u === 'percent') return (size) => n.v * size / 100; if (LENGTHS[n.u] !== undefined || n.u === 'px') return () => n.v * (LENGTHS[n.u] ?? 1); if (/^r?em$/.test(n.u)) return () => n.v * 16; }
    const l = linearOf(str(x));
    if (l === null) throw new TypeError('not an inset');
    return (size) => l[0] + l[1] * size / 100;
  };
  const l = typeof v === 'string' ? v.trim().split(/\s+(?![^()]*\))/) : typeof v === 'object' && v !== null && typeof v[Symbol.iterator] === 'function' && !branded(v) ? [...v] : [v];
  if (l.length < 1 || l.length > 2) throw new TypeError('not an inset');
  const a = one(l[0]);
  return [a, l.length === 2 ? one(l[1]) : a];
}
const isRoot = (s) => s === S(docState(s).self.documentElement ?? s) || s.self === docState(s).self.scrollingElement;
/** The box whose scrolling is the time. */
function sourceOf(t) {
  if (t.subject === undefined && t.near === undefined) return t.source;
  const from = t.near ?? t.subject;
  if (from === null || !connected(from)) return null;
  let position = hStyle(from.id, 'position');
  for (let x = shownParent(from); x !== null && x.k === ELEMENT; x = shownParent(x)) {
    const p = hStyle(x.id, 'position');
    if (position === 'fixed') break;
    if (position === 'absolute' && (p ?? 'static') === 'static') continue;
    if (!isRoot(x) && scrollsInside(x)) return x;
    position = p;
  }
  const { scrollingElement } = docState(from).self;
  return scrollingElement === null ? null : S(scrollingElement);
}
/** Along which way: [is it down, does it go the other way round]. */
function wayOf(t, s) {
  const mode = hStyle(s.id, 'writing-mode') ?? '', upright = /^(?:vertical|sideways)/.test(mode), down = t.axis === 'y' || (t.axis === 'block' && !upright) || (t.axis === 'inline' && upright);
  return [down, down ? upright && hStyle(s.id, 'direction') === 'rtl' : upright ? /rl$/.test(mode) : hStyle(s.id, 'direction') === 'rtl'];
}
/** How far the box is scrolled, how far it can be, how much of it is seen; null = it cannot be scrolled. */
function scrollNow(t) {
  const s = sourceOf(t);
  if (s === null || !connected(s) || !docState(s).view) return null;
  if (!isRoot(s) && (hRects(s.id).length === 0 || inLine(s) || !scrollsInside(s))) return null;
  const [down, back] = wayOf(t, s), { self } = s, most = down ? self.scrollHeight - self.clientHeight : self.scrollWidth - self.clientWidth;
  return { s, down, back, at: Math.abs(down ? self.scrollTop : self.scrollLeft), most, seen: down ? self.clientHeight : self.clientWidth };
}
/** For a ViewTimeline: at which places of the scrolling each part of the way through begins and ends. */
/** The box of the subject where the layout put it: the moves of `translate` / `transform: translate()` of it and of the boxes
 * between it and the scroller do not count for a view timeline. */
function unmovedBox(e, scroller) {
  const b = boxOf(e);
  let dx = 0, dy = 0;
  for (let x = e; x !== null && x !== scroller && (x.k === ELEMENT || x.host); x = shownParent(x)) {
    if (x.k !== ELEMENT || x.ns !== HTML) continue;
    const r = rectsOf(x), w = r[2] ?? 0, h = r[3] ?? 0, len = (v, of) => (v.endsWith('%') ? (parseFloat(v) * of) / 100 : parseFloat(v) || 0);
    const tr = hStyle(x.id, 'translate');
    if (tr && tr !== 'none') { const [u, v = '0px'] = tr.trim().split(/\s+/); dx += len(u, w); dy += len(v, h); }
    const t = hStyle(x.id, 'transform');
    if (t && t !== 'none') {
      for (const [, f, inner] of t.matchAll(/([a-zA-Z0-9]+)\(([^()]*)\)/g)) {
        const v = inner.split(',').map((q) => q.trim()), k = lower(f);
        if (k === 'translate' || k === 'translate3d') { dx += len(v[0], w); dy += len(v[1] ?? '0px', h); }
        else if (k === 'translatex') dx += len(v[0], w);
        else if (k === 'translatey') dy += len(v[0], h);
      }
    }
  }
  return [b[0] - dx, b[1] - dy, b[2], b[3]];
}
function partsSeen(t) {
  const g = scrollNow(t);
  if (g === null || !t.subject) return null;
  const b = unmovedBox(t.subject, g.s), root = isRoot(g.s), a = root ? [0, 0] : innerBox(g.s, 'border');
  if (hRects(t.subject.id).length === 0 && b[2] === 0 && b[3] === 0) return null;
  const i = g.down ? 1 : 0, size = b[i + 2], from = g.back ? a[i] + g.seen - (b[i] + size) : b[i] - a[i], at = from + g.at;
  const [x, y] = t.inset, first = x === null ? 0 : x(g.seen), last = y === null ? 0 : y(g.seen), seen = g.seen;
  // `first` is taken from the beginning of what is seen, `last` from its end.
  const enter = at - seen + last, whole = at + size - seen + last, touch = at - first, gone = at + size - first;
  return { ...g, cover: [enter, gone], contain: [Math.min(whole, touch), Math.max(whole, touch)], entry: [enter, Math.min(whole, touch)], exit: [Math.max(whole, touch), gone], 'entry-crossing': [enter, whole], 'exit-crossing': [touch, gone], scroll: [0, g.most] };
}
function scrollTime(t) {
  const g = t.subject === undefined ? scrollNow(t) : partsSeen(t);
  if (g === null || !(g.most > 0)) return null;
  if (t.subject === undefined) return g.at / g.most * 100;
  const [a, b] = g.cover;
  return b > a ? (g.at - a) / (b - a) * 100 : null;
}
/** A place of a range (`cover 20%`) as a time of the timeline. */
function rangeTime(t, r, end) {
  if (r === undefined || r === 'normal') return end ? 100 : 0;
  const g = t.subject === undefined ? scrollNow(t) : partsSeen(t);
  if (g === null) return end ? 100 : 0;
  const whole = t.subject === undefined ? [0, g.most] : g.cover, [a, b] = t.subject === undefined ? whole : g[r.name ?? 'cover'] ?? whole, l = r.at ?? [0, end ? 100 : 0], x = a + l[0] + l[1] * (b - a) / 100;
  return whole[1] > whole[0] ? (x - whole[0]) / (whole[1] - whole[0]) * 100 : end ? 100 : 0;
}
const rangeOf = (a) => [rangeTime(a.timeline, a.rangeStart, false), rangeTime(a.timeline, a.rangeEnd, true)];
/** The timing of an effect as its timeline counts it: along a scrolled box all of it fits in the range. */
function clockOf(e) {
  const t = e.timing, a = e.animation;
  if (!a?.timeline?.scroll) return t;
  const [from, to] = rangeOf(a), room = Math.max(0, to - from);
  if (t.duration === 'auto') return { ...t, delay: 0, endDelay: 0, duration: t.iterations === 0 || t.iterations === Infinity ? 0 : room / t.iterations };
  const total = Math.max(0, t.delay + activeOf(t) + t.endDelay), k = total === 0 || total === Infinity ? 0 : room / total;
  return { ...t, delay: t.delay * k, endDelay: t.endDelay * k, duration: total === Infinity ? 0 : t.duration * k };
}
const timeOf = (s) => { if (s === null || s.still) return null; if (s.scroll) return scrollTime(s); const t = frameTime(); return t === null ? null : t - s.origin; };
const timelineArg = (v) => { if (v === null) return null; if (!branded(v) || !S(v).timeline) throw new TypeError('not an AnimationTimeline'); return S(v); };

// ---- effects

const FILLS = ['none', 'forwards', 'backwards', 'both', 'auto'], DIRECTIONS = ['normal', 'reverse', 'alternate', 'alternate-reverse'], COMPOSITES = ['replace', 'add', 'accumulate'];
const firstTiming = () => ({ delay: 0, endDelay: 0, fill: 'auto', iterationStart: 0, iterations: 1, duration: 'auto', direction: 'normal', easing: parseEasing('linear') });
function readTiming(v, t) {
  const d = dict(v), n = { ...t };
  const bad = (k) => { throw new TypeError(`${k} has a value that it cannot have`); };
  for (const k of ['delay', 'endDelay']) if (d[k] !== undefined) { n[k] = +d[k]; if (!Number.isFinite(n[k])) bad(k); }
  if (d.fill !== undefined) n.fill = oneWord(d.fill, FILLS);
  if (d.iterationStart !== undefined) { n.iterationStart = +d.iterationStart; if (!(n.iterationStart >= 0) || n.iterationStart === Infinity) bad('iterationStart'); }
  if (d.iterations !== undefined) { n.iterations = +d.iterations; if (!(n.iterations >= 0)) bad('iterations'); }
  if (d.duration !== undefined) { if (typeof d.duration === 'string' || (typeof d.duration === 'object' && d.duration !== null)) { if (str(d.duration) !== 'auto') bad('duration'); n.duration = 'auto'; } else { n.duration = +d.duration; if (!(n.duration >= 0)) bad('duration'); } }
  if (d.direction !== undefined) n.direction = oneWord(d.direction, DIRECTIONS);
  if (d.easing !== undefined) n.easing = parseEasing(str(d.easing));
  return n;
}
function oneWord(v, list) { const t = str(v); if (!list.includes(t)) throw new TypeError(`'${t}' is not one of: ${list.join(', ')}`); return t; }
const durationOf = (t) => (t.duration === 'auto' ? 0 : t.duration), activeOf = (t) => (durationOf(t) === 0 || t.iterations === 0 ? 0 : durationOf(t) * t.iterations), endOf = (e) => { if (e === null) return 0; const t = clockOf(e); return Math.max(0, t.delay + activeOf(t) + t.endDelay); };
let committing = null;
/** Where an effect is now: { phase, active, progress, iteration }; null = it does nothing. */
function computed(e) {
  const t = clockOf(e), a = e.animation, local = a === null ? null : nowOf(a), out = { local, phase: 'idle', active: null, progress: null, iteration: null };
  if (local === null) return out;
  // (`commitStyles` after the end takes the last moment.)
  const edge = a === committing, end = endOf(e), active = activeOf(t), from = Math.max(Math.min(t.delay, end), 0), to = Math.max(Math.min(t.delay + active, end), 0), back = a.rate < 0;
  out.phase = local < from || (back && local === from && !edge) ? 'before' : local > to || (!back && local === to && !edge) ? 'after' : 'active';
  const fill = t.fill === 'auto' ? 'none' : t.fill;
  if (out.phase === 'before') { if (fill === 'backwards' || fill === 'both') out.active = Math.max(local - t.delay, 0); }
  else if (out.phase === 'active') out.active = local - t.delay;
  else if (fill === 'forwards' || fill === 'both') out.active = Math.max(Math.min(local - t.delay, active), 0);
  if (out.active === null) return out;
  const duration = durationOf(t), overall = (duration === 0 ? (out.phase === 'before' ? 0 : t.iterations) : out.active / duration) + t.iterationStart;
  let simple = overall === Infinity ? t.iterationStart % 1 : overall % 1;
  if (simple === 0 && (out.phase === 'active' || out.phase === 'after') && out.active === active && t.iterations !== 0) simple = 1;
  out.iteration = out.phase === 'after' && t.iterations === Infinity ? Infinity : simple === 1 ? Math.floor(overall) - 1 : Math.floor(overall);
  let forwards = t.direction === 'normal';
  if (t.direction.startsWith('alternate')) { const d = out.iteration + (t.direction === 'alternate-reverse' ? 1 : 0); forwards = d === Infinity || d % 2 === 0; }
  const directed = forwards ? simple : 1 - simple;
  out.progress = t.easing.at(directed, (forwards && out.phase === 'before') || (!forwards && out.phase === 'after'));
  return out;
}
class AnimationEffect {
  constructor() { illegal(); }
  getTiming() { const t = Eff(this).timing; return { delay: t.delay, direction: t.direction, duration: t.duration, easing: t.easing.text, endDelay: t.endDelay, fill: t.fill, iterationStart: t.iterationStart, iterations: t.iterations }; }
  getComputedTiming() {
    const s = Eff(this), t = clockOf(s), c = computed(s), line = s.animation?.timeline ?? null, n = (x) => told(line, x);
    return { ...this.getTiming(), delay: n(t.delay), endDelay: n(t.endDelay), duration: n(durationOf(t)), fill: t.fill === 'auto' ? 'none' : t.fill, startTime: n(0), activeDuration: n(activeOf(t)), endTime: n(endOf(s)), localTime: n(c.local), progress: c.progress, currentIteration: c.iteration };
  }
  updateTiming(timing = undefined) { const s = Eff(this); s.timing = readTiming(timing, s.timing); if (s.animation?.css) for (const k of Object.keys(dict(timing))) s.animation.css.own.add(k); if (s.animation) updateFinished(s.animation, false, false); }
}
const Eff = (o) => { const s = S(o); if (!s.effect) throw new TypeError('Illegal invocation'); if (s.animation?.owner) styleMoves(s.animation.owner.d); return s; };
idl(AnimationEffect);

const SIDES = ['top', 'right', 'bottom', 'left'], LONG = { margin: SIDES.map((x) => `margin-${x}`), padding: SIDES.map((x) => `padding-${x}`), inset: SIDES, 'border-width': SIDES.map((x) => `border-${x}-width`), 'border-color': SIDES.map((x) => `border-${x}-color`) };
const NOT_ANIMATED = /^(?:animation|transition|(?:will-change|contain|container|container-name|container-type|direction|text-combine-upright|text-orientation|unicode-bidi|writing-mode)$)/, MORE_NAMES = new Set(['border-image-width', 'stroke', 'stroke-width', 'stroke-dashoffset', 'fill', 'fill-opacity', 'backdrop-filter', 'translate', 'scale', 'rotate', 'offset-distance', 'offset-path', 'perspective', 'text-decoration-color', 'caret-color', 'outline-color', 'outline-width', 'outline-offset', 'text-shadow', 'background-position-x', 'background-position-y',
  ...['top', 'right', 'bottom', 'left'].flatMap((x) => [`border-${x}-color`, `border-${x}-width`, `border-${x}-style`]), 'border-top-left-radius', 'border-top-right-radius', 'border-bottom-left-radius', 'border-bottom-right-radius']);
/** The CSS name of a member of a keyframe; null = it names no property that can be animated. */
function animatedName(k) {
  if (k.startsWith('--')) return k;
  if (k === 'cssOffset') return 'offset';
  if (k === 'cssFloat') return 'float';
  if (k === 'float' || k.includes('-') || ['offset', 'easing', 'composite', 'computedOffset'].includes(k)) return null;
  const n = k.replace(/[A-Z]/g, (c) => `-${lower(c)}`).replace(/^webkit-/, '-webkit-');
  return !NOT_ANIMATED.test(n) && (KNOWN_CSS.has(n) || MORE_NAMES.has(n)) ? n : null;
}
/** (What we can tell is wrong counts as nothing.) */
const fineValue = (prop, v) => /\b(?:var|env|attr)\(/i.test(v) || /^(?:inherit|initial|unset|revert|revert-layer|revert-rule)$/i.test(v) || v !== '' && !/[;{}]/.test(v) && (prop !== 'opacity' || /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?%?$/i.test(v)) && !(/^(?:left|right|top|bottom|width|height|margin|padding)/.test(prop) && /^[a-z]+$/i.test(v) && !/^(?:auto|none|inherit|initial|unset|revert|min-content|max-content|fit-content)$/i.test(v)) && !(/color$/.test(prop) && /^[a-z]+$/i.test(v) && !/^(?:inherit|initial|unset|revert)$/i.test(v) && hCColor(v, 0, 0, 0, 1) === null);
/** A number, or a calculation that gives one. */
const offsetOf = (v) => { if (typeof v !== 'string' || !v.includes('(')) return +v; const x = mathInside(v, true, 'opacity'); return typeof x === 'string' && NUMBER.test(x) ? +x : NaN; };
function readKeyframes(v) {
  const out = [];
  if (v === null || v === undefined) return out;
  if (typeof v !== 'object' && typeof v !== 'function') throw new TypeError('The keyframes are not an object');
  // (What is no value of the property is not there at all.)
  const put = (f, k, x) => { if (k.startsWith('--') || /\b(?:var|env|attr)\(/i.test(x) || cssTaken(k === 'cssFloat' ? 'float' : cssName(k), x) !== null) f.values.set(k, x); };
  const iterate = v[Symbol.iterator];
  if (iterate !== undefined && iterate !== null) {
    if (typeof iterate !== 'function') throw new TypeError('not iterable');
    const it = rApply(iterate, v, []);
    for (let n = it.next(); !n.done; n = it.next()) {
      const d = n.value;
      if (d === undefined || d === null) { out.push({ offset: null, easing: 'linear', composite: 'auto', values: new Map() }); continue; }
      if (typeof d !== 'object' && typeof d !== 'function') throw new TypeError('A keyframe is not an object');
      const { composite, easing, offset } = d, f = { offset: offset === undefined || offset === null ? null : offsetOf(offset), easing: easing === undefined ? 'linear' : str(easing), composite: composite === undefined ? 'auto' : oneWord(composite, [...COMPOSITES, 'auto']), values: new Map() };
      if (f.offset !== null && !Number.isFinite(f.offset)) throw new TypeError('An offset is not a number');
      for (const k of oNames(d).filter((k) => oGetDesc(d, k).enumerable && animatedName(k) !== null).sort((a, b) => (animatedName(a) < animatedName(b) ? -1 : 1))) put(f, k, str(d[k]));
      out.push(f);
    }
  } else {
    const list = (x) => (typeof x === 'object' && x !== null && typeof x[Symbol.iterator] === 'function' ? Array.from(x) : [x]);
    const { composite, easing, offset } = v, byOffset = new Map();
    const offsets = offset === undefined ? [] : list(offset).map((x) => (x === null ? null : offsetOf(x))), easings = (easing === undefined ? [] : list(easing)).map(str), modes = (composite === undefined ? [] : list(composite)).map((x) => oneWord(x, [...COMPOSITES, 'auto']));
    if (offsets.some((x) => x !== null && !Number.isFinite(x))) throw new TypeError('An offset is not a number');
    const frames = [];
    for (const k of oNames(v).filter((k) => oGetDesc(v, k).enumerable && animatedName(k) !== null).sort((a, b) => (animatedName(a) < animatedName(b) ? -1 : 1))) {
      const l = list(v[k]).map(str);
      l.forEach((x, i) => { const at = l.length === 1 ? 1 : i / (l.length - 1); let f = byOffset.get(at); if (!f) { f = { at, values: new Map() }; byOffset.set(at, f); frames.push(f); } put(f, k, x); });
    }
    frames.sort((a, b) => a.at - b.at);
    frames.forEach((f, i) => out.push({ offset: offsets[i] ?? null, easing: easings.length === 0 ? 'linear' : easings[i % easings.length], composite: modes.length === 0 ? 'auto' : modes[i % modes.length], values: f.values }));
    // (Easings that no frame takes have to be good ones too.)
    for (const e of easings.slice(frames.length)) parseEasing(e);
  }
  let last = -Infinity;
  for (const f of out) if (f.offset !== null) { if (f.offset < last) throw new TypeError('The offsets are not in order'); last = f.offset; if (last < 0 || last > 1) throw new TypeError('An offset is not between 0 and 1'); }
  for (const f of out) f.ease = parseEasing(f.easing);
  return out;
}
/** Each keyframe gets its place: [place, keyframe]. */
function placed(frames) {
  const l = frames.map((f) => f.offset);
  if (l.length > 0) { l[l.length - 1] ??= 1; if (l.length > 1) l[0] ??= 0; }
  for (let i = 0; i < l.length; i++) if (l[i] === null) { let j = i; while (l[j] === null) j++; const from = l[i - 1], n = j - i + 1; for (let k = i; k < j; k++) l[k] = from + (l[j] - from) * (k - i + 1) / n; }
  return l;
}
class KeyframeEffect extends AnimationEffect {
  constructor(target, keyframes, options = undefined) {
    if (arguments.length === 0) few(1, 0);
    const s = { effect: true, animation: null, target: null, pseudo: null, composite: 'replace', iterationComposite: 'replace', timing: firstTiming(), frames: [] };
    if (arguments.length === 1 && branded(target) && S(target).frames) { const x = S(target); Object.assign(s, { target: x.target, pseudo: x.pseudo, composite: x.composite, iterationComposite: x.iterationComposite, timing: { ...x.timing }, frames: x.frames }); }
    else {
      if (arguments.length < 2) few(2, arguments.length);
      if (target !== null) { if (!branded(target) || S(target).k !== ELEMENT) throw new TypeError('The target is not an element'); s.target = S(target); }
      if (typeof options === 'number') s.timing = readTiming({ duration: options }, s.timing);
      else if (options !== undefined) { const d = dict(options); s.timing = readTiming(d, s.timing); if (d.composite !== undefined) s.composite = oneWord(d.composite, COMPOSITES); if (d.iterationComposite !== undefined) s.iterationComposite = oneWord(d.iterationComposite, ['replace', 'accumulate']); if (d.pseudoElement !== undefined) s.pseudo = pseudoAsked(d.pseudoElement); }
      s.frames = readKeyframes(keyframes);
    }
    const o = brand(oCreate(new.target.prototype), s);
    s.self = o;
    return o;
  }
  get target() { return S(this).target?.self ?? null; }
  set target(v) { const s = S(this), old = s.target; if (v !== null && (!branded(v) || S(v).k !== ELEMENT)) throw new TypeError('not an element'); s.target = v === null ? null : S(v); if (old) showStyle(old, s.pseudo); if (s.animation) changed(s.animation); }
  get pseudoElement() { return S(this).pseudo; } set pseudoElement(v) { const s = S(this), old = s.pseudo; s.pseudo = pseudoAsked(v); if (s.target && old !== s.pseudo) { showStyle(s.target, old); if (s.animation) changed(s.animation); } }
  get composite() { return S(this).composite; } set composite(v) { const t = str(v); if (COMPOSITES.includes(t)) S(this).composite = t; }
  get iterationComposite() { return S(this).iterationComposite; } set iterationComposite(v) { const t = str(v); if (t === 'replace' || t === 'accumulate') S(this).iterationComposite = t; }
  getKeyframes() {
    const s = Eff(this);
    if (s.cssFrames) return s.cssFrames();
    const { frames } = s, at = placed(frames);
    return frames.map((f, i) => { const o = { offset: f.offset, computedOffset: at[i], easing: f.ease.text, composite: f.composite }; for (const [k, v] of f.values) oDefine(o, k, { value: keptText(k, v), writable: true, enumerable: true, configurable: true }); return o; });
  }
  setKeyframes(keyframes) { const s = S(this); if (arguments.length < 1) few(1, arguments.length); s.frames = readKeyframes(keyframes); s.byProperty = s.logical = undefined; s.cssFrames = undefined; s.first = undefined; if (s.animation?.css) s.animation.css.own.add('keyframes'); if (s.animation) changed(s.animation); }
}
/** A value as it is read back. */
const keptText = (k, v) => { if (typeof v !== 'string' || /\bvar\(/i.test(v)) return v; const x = cssTaken(k === 'cssFloat' ? 'float' : cssName(k), v); return typeof x === 'string' ? x : v; };
/** A time given as a number or as a value with a unit (CSS Typed OM), in milliseconds. */
const timeGiven = (v, line = null) => {
  if (line?.scroll) { if (!branded(v) || S(v).num !== 'unit' || S(v).u !== 'percent') throw new TypeError('This timeline counts in percentages'); return S(v).v; }
  const n = branded(v) ? S(v).num : undefined; if (n === undefined) return finite(v); if (n !== 'unit' || !['number', 'ms', 's'].includes(S(v).u)) throw new TypeError('not a time'); return S(v).u === 's' ? S(v).v * 1000 : S(v).v; };
idl(KeyframeEffect);

/** The logical shorthands of two sides. */
const FLOW_LONG = /^(?:margin|padding|inset|scroll-margin|scroll-padding)-(?:inline|block)$/;
const LOGICAL = /^(margin|padding|inset|border)-(inline|block)-(start|end)(-width|-color|-style)?$|^(inline|block|min-inline|max-inline|min-block|max-block)-size$/;
/** `margin-inline-start` is one of the four sides: which one, the element says. */
function sideOf(el, name) {
  const m = el === null ? null : LOGICAL.exec(name);
  if (m === null) return name;
  const upright = /^(?:vertical|sideways)/.test(hStyle(el.id, 'writing-mode') ?? '');
  if (m[5] !== undefined) { const [, limit, axis] = /^(min-|max-)?(inline|block)$/.exec(m[5]); return `${limit ?? ''}${(axis === 'inline') === upright ? 'height' : 'width'}`; }
  const rtl = hStyle(el.id, 'direction') === 'rtl', first = m[3] === 'start', mode = hStyle(el.id, 'writing-mode') ?? '';
  const side = m[2] === 'inline' ? (upright ? (first !== rtl ? 'top' : 'bottom') : first !== rtl ? 'left' : 'right') : upright ? (first === (mode === 'vertical-lr' || mode === 'sideways-lr') ? 'left' : 'right') : first ? 'top' : 'bottom';
  return m[1] === 'inset' ? side : `${m[1]}-${side}${m[4] ?? ''}`;
}
/** The keyframes of each property: name → [[place, value, easing, composite] …]. */
function byProperty(e) {
  const way = e.target !== null && (e.logical ??= e.frames.some((f) => [...f.values.keys()].some((k) => { const n = animatedName(k) ?? ''; return LOGICAL.test(n) || FLOW_LONG.test(n); }))) ? `${hStyle(e.target.id, 'writing-mode')} ${hStyle(e.target.id, 'direction')}` : '';
  if (e.byProperty && e.way === way) return e.byProperty;
  e.way = way;
  const out = new Map(), at = placed(e.frames);
  e.frames.forEach((f, i) => {
    // (In one keyframe a longhand wins over a shorthand, then a physical property over a logical one (Web Animations 1,
    // "computed keyframes"); in a rule of `@keyframes` the later declaration wins, as in any block.)
    const mine = new Map();
    const take = (n, x, rank) => { if (!fineValue(n, x)) return; const was = mine.get(n); if (was === undefined || f.ordered || rank >= was[0]) { mine.delete(n); mine.set(n, [rank, x]); } };
    for (const [k, v] of f.values) {
      const named = animatedName(k), name = named === null ? null : sideOf(e.target, named);
      if (name === null) continue;
      const own = named === name ? 1 : 0;
      if (LONG[name]) { const p = v.trim().split(/\s+(?![^(]*\))/), [a, b = a, c = a, d = b] = p; [a, b, c, d].forEach((x, j) => take(LONG[name][j], x, own)); }
      else if (FLOW_LONG.test(name)) { const p = v.trim().split(/\s+(?![^(]*\))/), [a, b = a] = p; [a, b].forEach((x, j) => take(sideOf(e.target, `${name}-${j === 0 ? 'start' : 'end'}`), x, 0)); }
      else take(name, asciiTrim(v), 2 + own);
    }
    for (const [n, [, x]] of mine) { let l = out.get(n); if (!l) out.set(n, (l = [])); l.push([at[i], x, f.ease, f.composite === 'auto' ? null : f.composite]); }
  });
  return (e.byProperty = out);
}
const LINE_WIDTH = /^(?:border-(?:top|right|bottom|left|block-start|block-end|inline-start|inline-end)-width|outline-width|column-rule-width|row-rule-width)$/, LINE_WORDS = { thin: '1px', medium: '3px', thick: '5px', hairline: '1px' };
/** The initial value as computed, where the start value of the page engine is it: its words (`auto`, `none`), the lengths of
 * margins, paddings and corners, black for `fill`; not a length or a colour worked out from `auto` (`min-width`, `caret-color`). */
function firstWord(el, prop) {
  if (/^(?:margin|padding)-(?:top|right|bottom|left)$|^border-(?:top|bottom)-(?:left|right)-radius$/.test(prop)) return '0px';
  const v = startValue(el, prop);
  return v !== '' && (/^[a-z-]+$/i.test(v) || prop === 'fill') ? v : undefined;
}
const SIZE_WORDS = { 'xx-small': 9, 'x-small': 10, small: 13, medium: 16, large: 18, 'x-large': 24, 'xx-large': 32, 'xxx-large': 48, larger: 1.2, smaller: 1 / 1.2 };
/** Of a length that cannot be negative. */
const notLess = (prop, v) => { if (!v.startsWith('-')) return v; const w = grammarOf(prop)?.words; return w?.has('len+') && !w.has('len') && /^-[\d.]+(?:e[+-]?\d+)?px$/i.test(v) ? '0px' : v; };
/** A value of a keyframe as a computed one: lengths in px, `inherit` and the like as what they mean for the element. */
function computedOf(el, prop, v, base) {
  let x = computedOne(el, prop, v, base);
  // (A shape or a ray is said as in the style: a ray without its usual size, a path in double quotes.)
  x = asStyled(prop, x);
  // (Both ways of `border-spacing` are said, even when they are the same.)
  if (prop === 'border-spacing' && typeof x === 'string' && /^\S+$/.test(asciiTrim(x)) && /\d/.test(x)) return `${asciiTrim(x)} ${asciiTrim(x)}`;
  return x;
}
const STRETCHED = { 'ultra-condensed': '50%', 'extra-condensed': '62.5%', condensed: '75%', 'semi-condensed': '87.5%', normal: '100%', 'semi-expanded': '112.5%', expanded: '125%', 'extra-expanded': '150%', 'ultra-expanded': '200%' };
function computedOne(el, prop, v, base) {
  if (/\bvar\(/i.test(v)) { v = withVariables(el, v, null); if (v === null) return base(); }
  v = treeCounted(el, v);
  const word = lower(v);
  // (The width of a line: its words are lengths, and what is inherited is the length even where no line is drawn,
  // CSS Backgrounds 3, `border-width`.)
  if (LINE_WIDTH.test(prop)) {
    if (Object.hasOwn(LINE_WORDS, word)) return LINE_WORDS[word];
    if (word === 'initial' || word === 'unset') return '3px';
    if (word === 'inherit') { const p = hParent(el.id), x = p === null || hKind(p) !== ELEMENT ? '3px' : (S(wrap(p)).animated?.(S(wrap(p)), prop).get(prop) ?? hMotionStyle(p, '', prop, 0) ?? '3px'); return Object.hasOwn(LINE_WORDS, lower(x)) ? LINE_WORDS[lower(x)] : x; }
  }
  if (word === 'inherit' || (word === 'unset' && /^(?:color|visibility|cursor|direction|font|letter-spacing|line-height|text-align|text-indent|text-shadow|text-transform|white-space|word-spacing|list-style|border-spacing|border-collapse|fill|stroke|accent-color|caret-color|quotes)/.test(prop))) { const p = hParent(el.id); const x = p === null || hKind(p) !== ELEMENT ? '' : styleOf(S(wrap(p)), prop); if (prop === 'offset-rotate' && /\d\S*\s+(?:auto|reverse)$/.test(x)) { const l = x.split(/\s+/); return `${l[1]} ${l[0]}`; } return /(?:opacity|threshold)$/.test(prop) && NUMBER.test(x) ? short(Math.max(0, Math.min(1, +x))) : x; }
  if (word === 'revert' || word === 'revert-layer' || word === 'revert-rule') return base();
  if (prop === 'transform-origin' || prop === 'perspective-origin') { if (word === 'initial' || word === 'unset') return '50% 50%'; const o = originComputed(v); if (o !== null) v = o; }
  if (/^(?:background|mask)-position-[xy]$/.test(prop) && /[a-z]{3}/i.test(v) && !/\(/.test(v)) { const o = axisComputed(v); if (o !== null) v = o; }
  // (A width is computed as a percentage: CSS Fonts 4, 2.3.)
  if (prop === 'font-stretch' || prop === 'font-width') { const x = STRETCHED[word === 'initial' || word === 'unset' ? 'normal' : word]; if (x !== undefined) return x; }
  if (word === 'initial' || word === 'unset') { const x = FIRST[prop] ?? INITIAL.get(prop) ?? firstWord(el, prop); if (x !== undefined) return x; }
  if (word === 'currentcolor') { if (prop !== 'color') return styleOf(el, 'color'); const p = hParent(el.id); return p === null || hKind(p) !== ELEMENT ? 'rgb(0, 0, 0)' : styleOf(S(wrap(p)), 'color'); }
  // (`ex-height` is the basis when none is said: CSS Fonts 5.)
  if (prop === 'font-size-adjust' && /^ex-height\s/.test(word)) return asciiTrim(v.slice(9));
  if (prop === 'font-size' && Object.hasOwn(SIZE_WORDS, word)) { const p = hParent(el.id), k = SIZE_WORDS[word]; return k > 2 ? `${k}px` : `${short(k * (p === null || hKind(p) !== ELEMENT ? 16 : parseFloat(styleOf(S(wrap(p)), 'font-size')) || 16))}px`; }
  if (GAP_MIX.test(prop) && (/,/.test(v.replace(/\([^()]*\)/g, '')) || /^\s*repeat\(/i.test(v))) { const x = gapMap(v, (t) => computedOne(el, prop, t, base)); if (x !== null) return x; }
  if (/color$|^(?:fill|stroke)$/.test(prop)) { const cur = /currentcolor/i.test(v) ? currentOf(el, prop) : [0, 0, 0, 1], c = hCColor(v, cur[0], cur[1], cur[2], cur[3]); return c === null ? v : c.at(-1)[0] === '#' ? colorText(c) : c.at(-1); }
  if (prop === 'offset-rotate' && /\d\S*\s+(?:auto|reverse)$/.test(word)) { const p = word.split(/\s+/); return `${p[1]} ${p[0]}`; }
  if (prop === 'font-weight') { if (word === 'normal') return '400'; if (word === 'bold') return '700'; if (word === 'bolder' || word === 'lighter') { const p = hParent(el.id), w = p === null || hKind(p) !== ELEMENT ? 400 : +(styleOf(S(wrap(p)), prop) || 400) || 400; return word === 'bolder' ? (w < 350 ? '400' : w < 550 ? '700' : '900') : w < 550 ? '100' : w < 750 ? '400' : '700'; } }
  if (prop.startsWith('--')) return described(prop) === null ? v : computedOwn(el, prop, v);
  // (An address is computed whole, against the document: keyframes of a script have no sheet of their own.)
  if (/\burl\(/i.test(v)) return v.replace(/\burl\(\s*(?:"([^"\n]*)"|'([^'\n]*)'|([^"'()\s]+))\s*\)/gi, (all, x, y, z) => { const u = x ?? y ?? z; if (u === '' || u[0] === '#') return all; const full = /^[a-z][a-z\d+.-]*:/i.test(u) ? u : docResolve(u, docState(el)); return full ? `url("${full}")` : all; });
  // (Container units by the containers around the element now: CSS Conditional 5, 7.6.)
  if (/\dcq(?:[whib]|min|max)\b/i.test(v)) { const t = hInPx(el.id, v, !/^transform/.test(prop)); if (t !== null) v = t; }
  if (!/\d(?:r?em|r?ex|r?ch|r?lh|v[wh]|vmin|vmax)\b/i.test(v)) return /\bcalc\(/i.test(v) ? worked(v) : v;
  const size = (x) => parseFloat(x === null ? '16' : styleOf(x, 'font-size')) || 16;
  // (The font size itself is measured with that of the parent.)
  const own = () => { if (prop !== 'font-size') return size(el); const p = hParent(el.id); return size(p === null || hKind(p) !== ELEMENT ? null : S(wrap(p))); };
  const root = () => size(S(docState(el).self.documentElement)), [w, h] = hViewport();
  return worked(v.replace(/([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(r?em|r?ex|r?ch|r?lh|v[wh]|vmin|vmax)\b/gi, (_, n, u) => {
    const t = lower(u), k = t === 'vw' ? w / 100 : t === 'vh' ? h / 100 : t === 'vmin' ? Math.min(w, h) / 100 : t === 'vmax' ? Math.max(w, h) / 100 : (t[0] === 'r' ? root() : own()) * (t.endsWith('em') ? 1 : t.endsWith('lh') ? 1.2 : 0.5);
    return `${short(n * k)}px`;
  }));
}
const styleOf = (el, prop, pseudo = null) => (pseudo === null ? el.animated?.(el, prop).get(prop) ?? hStyle(el.id, prop) : animatedStyle(el, prop, pseudo).get(prop) ?? hPseudoStyle(el.id, pseudo, prop)) ?? '';
/** `var(--x, …)` as what it means for the element; null = nothing. */
function withVariables(el, v, pseudo, deep = 0) {
  const i = v.search(/\bvar\(/i);
  if (i < 0) return v;
  let d = 0, j = i + 3, comma = -1;
  for (; j < v.length; j++) { if (v[j] === '(') d++; else if (v[j] === ')' && --d === 0) break; else if (v[j] === ',' && d === 1 && comma < 0) comma = j; }
  const name = asciiTrim(v.slice(i + 4, comma < 0 ? j : comma)), x = deep > 12 ? '' : styleOf(el, name, pseudo), full = x !== '' ? withVariables(el, x, pseudo, deep + 1) : comma < 0 ? null : withVariables(el, asciiTrim(v.slice(comma + 1, j)), pseudo, deep + 1);
  return full === null ? null : withVariables(el, v.slice(0, i) + full + v.slice(j + 1), pseudo, deep + 1);
}

/** What an effect makes of the property `prop`, over the value `under()`. */
function valueAt(e, prop, frames, progress, iteration, under) {
  const full = (f) => { if (f[1] === null) return under(); const how = f[3] ?? e.composite, v = notLess(prop, computedOf(e.target, prop, f[1], under)); return how === 'replace' ? v : onTop(prop, under(), v, how); };
  let l = frames;
  if (l[0][0] !== 0) l = [[0, null, e.first ?? parseEasing('linear'), 'replace'], ...l];
  if (l[l.length - 1][0] !== 1) l = [...l, [1, null, parseEasing('linear'), 'replace']];
  // The interval: the last keyframe that is not after the progress; outside of 0 … 1 the first or the last one.
  let i;
  if (progress < 0 && l.filter((f) => f[0] === 0).length > 1) return full(l[0]);
  if (progress >= 1 && l.filter((f) => f[0] === 1).length > 1) return full(l[l.length - 1]);
  i = l.findLastIndex((f) => f[0] <= progress && f[0] < 1);
  if (i < 0) i = l.findLastIndex((f) => f[0] === 0);
  const a = l[i], b = l[i + 1], k = a[2].at((progress - a[0]) / (b[0] - a[0]), false);
  const from = full(a), to = full(b), how = a[3] ?? e.composite;
  // (Colours on top of another one: the sum is not cut at white before they are mixed.)
  if (how !== 'replace' && how === (b[3] ?? e.composite) && a[1] !== null && b[1] !== null && /color$|^(?:fill|stroke)$/.test(prop)) { const x = mixValues(prop, computedOf(e.target, prop, a[1], under), computedOf(e.target, prop, b[1], under), k); return onTop(prop, under(), x, how); }
  mixing = prop === 'transform' ? e.target : null;
  if (/currentcolor/i.test(from + to)) current = currentOf(e.target, prop);
  let v;
  try { v = mixValues(prop, from, to, k); } finally { mixing = null; current = BLACK; }
  if (e.iterationComposite === 'accumulate' && iteration > 0 && iteration < 1e4 && l[l.length - 1][1] !== null) { const last = full(l[l.length - 1]); for (let n = 0; n < iteration; n++) v = prop === 'transform' ? onTop(prop, last, v) : between(last, v, 0, true) ?? v; }
  return v;
}

// ---- animations

/** The animations that may still change something, in the order in which they were made. */
const live = new Set(), events = [];
/** Of 89-miscari.js. */
let cssEvents, cssStopped;
let ticking = false, scrolledNow = false, again = false;
/** (One count for all the windows.) */
const nextNumber = () => (X.animationsMade = (X.animationsMade ?? 0) + 1);
/** "Composite order": transitions, then animations of style sheets, then the others. */
const order = (a, b) => (a.owner === b.owner && a.owner === undefined ? a.number - b.number : (a.owner ? a.css.rank : 2) - (b.owner ? b.css.rank : 2) || (a.owner ? ownerOrder(a, b) : a.number - b.number));
const PSEUDO_ORDER = ['', '::marker', '::before'], pseudoRank = (p) => { const i = PSEUDO_ORDER.indexOf(p); return i >= 0 ? i : p === '::after' ? 9 : 5; };
const ownerOrder = (a, b) => { const x = a.owner, y = b.owner; return (x.el === y.el ? pseudoRank(x.pseudo) - pseudoRank(y.pseudo) || ((x.el.transitionOrder?.get(x.pseudo) ?? -1) - (x.el.transitionOrder?.get(y.pseudo) ?? -1)) || (x.pseudo < y.pseudo ? -1 : x.pseudo > y.pseudo ? 1 : 0) : hOrder(x.el.id, y.el.id) ?? 0) || a.css.place - b.css.place || (a.css.name < b.css.name ? -1 : a.css.name > b.css.name ? 1 : 0); };
const relevant = (a) => { if (a.effect === null || a.replace === 'removed') return false; if (a.timeline?.scroll && stateOf(a) !== 'idle') return true; const c = computed(a.effect); return c.progress !== null || c.phase === 'active' || (c.phase === 'before' && a.rate > 0) || (c.phase === 'after' && a.rate < 0); };
const of = (test, states = false) => { const l = [...live].filter((a) => a.effect?.target && test(a.effect.target, a.effect.pseudo) && relevant(a)).sort(order); return states ? l : l.map((a) => a.self); };
const under = (x, s) => { for (let id = x.id; id !== null; id = hParent(id)) if (id === s.id) return true; return false; };

/** The style that all the animations of an element make together now (`only` = of one property; `upTo` = without those after this one). */
function animatedStyle(el, only = undefined, pseudo = null, upTo = null) {
  const out = new Map(), strong = new Map();
  // (What `!important` gives is over the animations, not over transitions: CSS Cascade 5, 6.1.)
  const important = (prop) => { let v = strong.get(prop); if (v === undefined) strong.set(prop, (v = hImportant(el.id, pseudo ?? '', prop) === true)); return v; };
  for (const a of [...live].filter((a) => a.effect?.target === el && a.effect.pseudo === pseudo && a.replace !== 'removed' && (upTo === null || a === upTo || order(a, upTo) < 0)).sort(order)) {
    const e = a.effect, c = computed(e);
    if (c.progress === null) continue;
    for (const [prop, frames] of byProperty(e)) if ((only === undefined || only === prop) && (a.css?.rank === 0 || !important(prop))) out.set(prop, valueAt(e, prop, frames, c.progress, c.iteration, () => out.get(prop) ?? (pseudo === null ? (prop.startsWith('--') ? computedOwn(el, prop, hStyle(el.id, prop)) : hStyle(el.id, prop) ?? startValue(el, prop)) : hPseudoStyle(el.id, pseudo, prop)) ?? ''));
  }
  return out;
}
/** Tells the page engine how an element looks now. */
function showStyle(el, pseudo = null) {
  if (pseudo !== null) {
    const text = [...animatedStyle(el, undefined, pseudo)].map(([k, v]) => `${k}: ${v}`).join('; '), told = (el.pseudoText ??= new Map());
    el.pseudoMoves = [...live].some((a) => a.effect?.target === el && a.effect.pseudo !== null) ? animatedStyle : undefined;
    if ((told.get(pseudo) ?? '') !== text) { told.set(pseudo, text); hAnimatedPseudo(el.id, pseudo, text); }
    return;
  }
  const m = animatedStyle(el), text = [...new Map([...(el.smilCss ?? []), ...m])].map(([k, v]) => `${k}: ${v}`).join('; ');
  el.animated = m.size > 0 || [...live].some((a) => a.effect?.target === el) ? animatedStyle : undefined;
  if ((el.animatedText ?? '') === text) return;
  el.animatedText = text;
  hAnimated(el.id, text);
}
function changed(a) { live.add(a); again = true; if (a.css) a.css.due = true; if (a.effect?.target) showStyle(a.effect.target, a.effect.pseudo); tickSoon(); }
function nowOf(a) {
  if (a.hold !== null) return a.hold;
  const t = timeOf(a.timeline);
  return t === null || a.start === null ? null : (t - a.start) * a.rate + 0;
}
const rateOf = (a) => a.pendingRate ?? a.rate;
function applyRate(a) { if (a.pendingRate !== null) { a.rate = a.pendingRate; a.pendingRate = null; } }
function stateOf(a) {
  const t = nowOf(a);
  if (t === null && a.start === null && a.pending === null) return 'idle';
  if (a.pending === 'pause' || (a.start === null && a.pending !== 'play')) return 'paused';
  if (t !== null && ((rateOf(a) > 0 && t >= endOf(a.effect)) || (rateOf(a) < 0 && t <= 0))) return 'finished';
  return 'running';
}
/** (A failure that nobody looks at is not told.) */
function newPromise() { const p = Promise.withResolvers(); rApply(promiseThen, p.promise, [undefined, () => {}]); return p; }
function setSilently(a, t) {
  const now = timeOf(a.timeline);
  if (a.hold !== null || a.start === null || now === null || a.rate === 0) a.hold = t; else a.start = now - t / a.rate;
  if (now === null) a.start = null;
  a.before = null;
}
function setNow(a, t) {
  a.align = false;
  if (t === null) { if (nowOf(a) !== null) throw new TypeError('The time cannot be taken away'); return; }
  setSilently(a, t);
  if (a.pending === 'pause') { a.hold = t; applyRate(a); a.start = null; a.pending = null; a.ready.resolve(a.self); }
  updateFinished(a, true, false);
}
function updateFinished(a, seeked, atOnce) {
  const hold = a.hold, now = timeOf(a.timeline), end = endOf(a.effect);
  const free = seeked || hold === null ? nowOf(a) : now === null || a.start === null ? null : (now - a.start) * a.rate;
  if (free !== null && a.start !== null && a.pending === null) {
    if (a.rate > 0 && free >= end) a.hold = seeked ? free : a.before === null ? end : Math.max(a.before, end);
    else if (a.rate < 0 && free <= 0) a.hold = seeked ? free : a.before === null ? 0 : Math.min(a.before, 0);
    else if (a.rate !== 0 && now !== null) { if (seeked && a.hold !== null) a.start = now - a.hold / a.rate; a.hold = null; }
  }
  a.before = nowOf(a);
  const done = stateOf(a) === 'finished';
  if (done && !a.done) {
    if (atOnce) { a.telling = false; tellFinish(a); } else if (!a.telling) { a.telling = true; rApply(promiseThen, Promise.resolve(), [() => { if (a.telling) { a.telling = false; tellFinish(a); } }]); }
  }
  if (!done && a.done) { a.done = false; a.finished = newPromise(); }
  changed(a);
}
function tellFinish(a) {
  if (stateOf(a) !== 'finished') return;
  a.done = true;
  a.finished.resolve(a.self);
  tellEvent(a, 'finish', nowOf(a), a.timeline === null || a.start === null ? -Infinity : a.start + (a.rate === 0 ? 0 : endOf(a.effect) / a.rate));
}
function tellEvent(a, type, time, at) { events.push({ a, type, time, at, told: timeOf(a.timeline) }); tickSoon(); }
function play(a, rewind) {
  // (A CSS animation let go by its element takes its place among the others when it is first played again; played
  // again after a cancel, it keeps it.)
  if (a.css && !a.owner && !a.freeNumber && stateOf(a) === 'idle') { a.number = nextNumber(); a.freeNumber = true; }
  if (a.timeline?.scroll && rewind) {
    // (Its beginning is put where the range begins, when the next frame comes.)
    if (rateOf(a) < 0 && endOf(a.effect) === Infinity) fail('InvalidStateError', 'The animation has no end');
    const was = a.pending !== null;
    a.align = true; a.hold = null; a.start = null; a.before = null;
    if (!was) a.ready = newPromise();
    a.pending = 'play';
    updateFinished(a, false, false);
    return;
  }
  const stopped = a.pending === 'pause', t = nowOf(a), end = endOf(a.effect), rate = rateOf(a);
  let seek = null, same = false;
  if (rate >= 0 && rewind && (t === null || t < 0 || t >= end)) seek = 0;
  else if (rate < 0 && rewind && (t === null || t <= 0 || t > end)) { if (end === Infinity) fail('InvalidStateError', 'The animation has no end'); seek = end; }
  else if (rate === 0 && t === null) seek = 0;
  if (seek !== null) { a.hold = seek + 0; a.start = null; applyRate(a); }
  if (a.hold !== null) a.start = null;
  if (a.pending !== null) { a.pending = null; same = true; }
  if (a.hold === null && seek === null && !stopped && a.pendingRate === null) return;
  if (!same) a.ready = newPromise();
  a.pending = 'play';
  updateFinished(a, false, false);
}
function pause(a) {
  if (a.pending === 'pause' || stateOf(a) === 'paused') return;
  const end = endOf(a.effect);
  let same = false;
  if (nowOf(a) === null && !a.timeline?.scroll) { if (rateOf(a) >= 0) a.hold = 0; else { if (end === Infinity) fail('InvalidStateError', 'The animation has no end'); a.hold = end; } }
  if (a.pending === 'play') { a.pending = null; same = true; }
  if (!same) a.ready = newPromise();
  a.pending = 'pause';
  updateFinished(a, false, false);
}
/** The next frame after `play()` or `pause()`. */
function becomeReady(a, now) {
  const what = a.pending;
  a.pending = null;
  if (what === 'play' && a.align && a.timeline?.scroll && a.hold === null) { applyRate(a); a.start = rangeOf(a)[a.rate >= 0 ? 0 : 1]; a.ready.resolve(a.self); updateFinished(a, false, false); return; }
  if (what === 'pause') { if (a.start !== null && a.hold === null) a.hold = (now - a.start) * a.rate; applyRate(a); a.start = null; }
  else if (a.hold !== null) { applyRate(a); a.start = a.rate === 0 ? now : now - a.hold / a.rate; if (a.rate !== 0) a.hold = null; }
  else if (a.start !== null && a.pendingRate !== null) { const t = (now - a.start) * a.rate; applyRate(a); if (a.rate === 0) a.hold = t; a.start = a.rate === 0 ? now : now - t / a.rate; }
  a.ready.resolve(a.self);
  updateFinished(a, false, false);
}
function dropPending(a) { if (a.pending === null) return; a.pending = null; applyRate(a); a.ready.reject(new DOMException('The animation was stopped', 'AbortError')); a.ready = newPromise(); a.ready.resolve(a.self); }
function cancel(a) {
  if (a.css) cssStopped(a, events);
  if (stateOf(a) !== 'idle') {
    dropPending(a);
    a.finished.reject(new DOMException('The animation was stopped', 'AbortError'));
    a.finished = newPromise(); a.done = false; a.telling = false;
    tellEvent(a, 'cancel', null, timeOf(a.timeline) ?? -Infinity);
  }
  a.hold = null; a.start = null; a.before = null;
  changed(a);
}
/** Before the frame is drawn (and before the callbacks of `requestAnimationFrame`). */
function tickSoon() {
  if (ticking || S(win).dead) return;
  if (events.length === 0 && !scrolledNow && ![...live].some((a) => (a.pending !== null && !(a.timeline?.scroll && a.waits === X.version)) || (a.css && a.css.due) || (a.timeline !== null && !a.timeline.scroll && stateOf(a) === 'running'))) return;
  ticking = true;
  const now = hNow(), id = addTimer(tick, (Math.floor(now / 16) + 1) * 16 - now, false, []), t = timers.get(id);
  if (!t) return;
  t.at = Math.round(t.at); t.frame = true; t.first = true; planTimer(t.at, t);
}
function tick() {
  ticking = true;
  try { tickNow(); } finally { ticking = false; }
  // (What the listeners have changed is looked at once more, even if nothing runs.)
  if (again && [...live].some((a) => !a.timeline?.scroll && stateOf(a) === 'finished')) scrolledNow = true;
  tickSoon();
}
function tickNow() {
  // (Until its end nobody asks for the next one: along a scrolled box there may be none.)
  scrolledNow = false;
  const shown = new Set();
  for (const a of [...live].sort(order)) {
    const now = timeOf(a.timeline);
    if (a.pending !== null && now !== null && !(a.effect?.target && !docState(a.effect.target).view)) becomeReady(a, now); else if (a.pending !== null && now === null && a.timeline?.scroll) a.waits = X.version; else updateFinished(a, false, false);
    if (a.css) cssEvents(a, events);
    if (a.effect?.target) { if (a.effect.pseudo === null) shown.add(a.effect.target); else showStyle(a.effect.target, a.effect.pseudo); }
    // (One that goes backwards through its delay does nothing, but it has still to come to its end.)
    if (a.pending === null && (stateOf(a) === 'idle' || a.effect === null || a.timeline?.scroll ? stateOf(a) === 'idle' : !relevant(a) && stateOf(a) !== 'running')) { live.delete(a); }
  }
  replaceOld();
  again = false;
  for (const el of shown) showStyle(el);
  checkpoint();
  // (At the same time, what was cancelled is told before what begins: an element put elsewhere loses its animation, then gets a new one.)
  const gone = (x) => (x.css && /cancel$/.test(x.type) ? 0 : 1);
  const list = events.splice(0).sort((x, y) => (x.at === y.at ? gone(x) - gone(y) || order(x.a, y.a) : x.at - y.at));
  for (const { a, type, time, css, told } of list) { if (css) { css(type, time); checkpoint(); continue; } const e = makeEvent(AnimationPlaybackEvent, type); Object.assign(S(e), { currentTime: time, timelineTime: told }); dispatch(a, a.self, e); checkpoint(); }
}
/** "Remove replaced animations": a finished one that others, finished too, cover whole is dropped. */
function replaceOld() {
  const done = [...live].filter((a) => a.effect?.target && !a.owner && a.replace === 'active' && stateOf(a) === 'finished' && computed(a.effect).progress !== null).sort(order);
  if (done.length < 2) return;
  for (let i = 0; i < done.length; i++) {
    const a = done[i], { target } = a.effect, over = new Set();
    for (const b of done.slice(i + 1)) if (b.effect.target === target && b.effect.pseudo === a.effect.pseudo) for (const k of byProperty(b.effect).keys()) over.add(k);
    if (![...byProperty(a.effect).keys()].every((k) => over.has(k))) continue;
    a.replace = 'removed';
    live.delete(a);
    tellEvent(a, 'remove', nowOf(a), timeOf(a.timeline));
  }
}
class Animation extends EventTarget {
  constructor(effect = null, timeline = undefined) {
    super();
    const s = S(this);
    Object.assign(s, { animation: true, self: this, number: nextNumber(), effect: null, timeline: timeline === undefined ? S(document.timeline) : timelineArg(timeline), start: null, hold: null, before: null, rate: 1, pendingRate: null, pending: null, ready: newPromise(), finished: newPromise(), done: false, telling: false, label: '', replace: 'active' });
    s.ready.resolve(this);
    if (effect !== null) setEffect(s, effect);
  }
  get id() { return An(this).label; } set id(v) { An(this).label = str(v); }
  get effect() { return An(this).effect?.self ?? null; }
  set effect(v) { const s = An(this), old = s.effect; setEffect(s, v); if (s.css && old && old !== s.effect && s.css.effect === old) { s.css.effect = null; old.cssFrames = undefined; } if (old && old !== s.effect && old.target) showStyle(old.target, old.pseudo); updateFinished(s, false, false); }
  get timeline() { return An(this).timeline?.self ?? null; }
  set timeline(v) { const s = An(this), t = timelineArg(v); if (t === s.timeline) return; if (s.css) s.css.own.add('timeline'); if (t?.scroll || s.timeline?.scroll) { otherTimeline(s, t); return; } const now = nowOf(s); if (s.css && now !== null && s.effect) s.css.active = Math.max(0, Math.min(now - s.effect.timing.delay, activeOf(s.effect.timing))); s.timeline = t; if (s.start !== null) s.hold = null; updateFinished(s, false, false); }
  get startTime() { const s = An(this); return told(s.timeline, s.start); }
  set startTime(v) {
    const s = An(this), t = v === null ? null : timeGiven(v, s.timeline), now = timeOf(s.timeline), was = (applyLater(s), nowOf(s));
    if (now === null && t !== null) s.hold = null;
    byScript(s, false, () => {
      applyRate(s); s.align = false;
      s.start = t;
      if (t !== null) { if (s.rate !== 0) s.hold = null; } else s.hold = was;
      if (s.pending !== null) { s.pending = null; s.ready.resolve(this); }
      updateFinished(s, true, false);
    });
  }
  get currentTime() { const s = An(this); return told(s.timeline, nowOf(s)); } set currentTime(v) { const s = An(this); setNow(s, v === null ? null : timeGiven(v, s.timeline)); }
  get playbackRate() { return An(this).rate; }
  set playbackRate(v) { const s = An(this), r = finite(v); s.pendingRate = null; const t = nowOf(s); s.rate = r; if (t !== null) setNow(s, t); }
  get playState() { return stateOf(An(this)); }
  get pending() { return An(this).pending !== null; }
  get replaceState() { return An(this).replace; }
  get rangeStart() { return rangeTold(An(this).rangeStart); } set rangeStart(v) { const s = An(this); s.rangeStart = rangeIn(v, 0); otherRange(s); }
  get rangeEnd() { return rangeTold(An(this).rangeEnd); } set rangeEnd(v) { const s = An(this); s.rangeEnd = rangeIn(v, 100); otherRange(s); }
  get ready() { return An(this).ready.promise; }
  get finished() { return An(this).finished.promise; }
  get overallProgress() { const s = An(this), t = nowOf(s), end = endOf(s.effect); return s.effect === null || t === null ? null : end === 0 ? (t < 0 ? 0 : 1) : end === Infinity ? 0 : Math.max(0, Math.min(1, t / end)); }
  cancel() { cancel(An(this)); }
  finish() {
    const s = An(this), end = endOf(s.effect), rate = rateOf(s);
    if (rate === 0 || (rate > 0 && end === Infinity)) fail('InvalidStateError', 'The animation has no end');
    applyRate(s);
    const limit = s.rate > 0 ? end : 0, now = timeOf(s.timeline);
    setSilently(s, limit);
    if (s.start === null && now !== null) s.start = now - limit / s.rate;
    if (s.pending !== null && s.start !== null) { if (s.pending === 'pause') s.hold = null; s.pending = null; s.ready.resolve(this); }
    updateFinished(s, true, true);
  }
  play() { const s = An(this); byScript(s, true, () => play(s, true)); }
  pause() { const s = An(this); byScript(s, true, () => pause(s)); }
  updatePlaybackRate(rate) {
    const s = An(this), state = stateOf(s), r = finite(rate);
    if (arguments.length < 1) few(1, arguments.length);
    s.pendingRate = r;
    if (s.pending !== null) return;
    if (state === 'idle' || state === 'paused' || nowOf(s) === null) { applyRate(s); return; }
    if (state === 'finished') { const now = timeOf(s.timeline), t = s.start === null || now === null ? null : (now - s.start) * s.rate; s.start = r === 0 ? now : t === null ? null : now - t / r; applyRate(s); updateFinished(s, false, false); return; }
    play(s, false);
  }
  reverse() {
    const s = An(this), old = s.pendingRate;
    if (timeOf(s.timeline) === null) fail('InvalidStateError', 'The animation has no timeline');
    s.pendingRate = -rateOf(s) + 0;
    try { byScript(s, false, () => play(s, true)); } catch (x) { s.pendingRate = old; throw x; }
  }
  persist() { const s = An(this); if (s.replace === 'removed') { s.replace = 'persisted'; live.add(s); changed(s); } else s.replace = 'persisted'; }
  commitStyles() {
    const s = An(this), t = s.effect?.target;
    if (!t || s.effect.pseudo !== null || t.self.style === undefined) fail('NoModificationAllowedError', 'The animation has no element');
    for (let x = t; x !== null && x.k === ELEMENT; x = shownParent(x)) if (hStyle(x.id, 'display') === 'none') fail('InvalidStateError', 'The element is not shown');
    if (!connected(t)) fail('InvalidStateError', 'The element is not in the page');
    const was = s.replace, had = live.has(s);
    if (was === 'removed') s.replace = 'persisted';
    live.add(s);
    committing = s;
    let m;
    const names = byProperty(s.effect);
    try { m = animatedStyle(t, undefined, null, s); } finally { committing = null; s.replace = was; if (!had) live.delete(s); }
    for (const [k, v] of m) if (names.has(k)) t.self.style.setProperty(k, v);
  }
}
const RANGES = ['cover', 'contain', 'entry', 'exit', 'entry-crossing', 'exit-crossing', 'scroll'];
/** One end of the range of an animation: { name, at: [px, %], said }. */
function rangeIn(v, or) {
  const bad = () => { throw new TypeError('That is no range'); };
  const place = (x) => {
    const n = branded(x) ? S(x) : null;
    if (n !== null && n.num !== undefined) { if (n.num !== 'unit') { const l = linearOf(str(x)); return l ?? bad(); } return n.u === 'percent' ? [0, n.v] : LENGTHS[n.u] !== undefined || n.u === 'px' ? [n.v * (LENGTHS[n.u] ?? 1), 0] : bad(); }
    const t = str(x);
    if (!/^(?:[+-]?(?:\d|\.\d)|calc\()/i.test(t) || /(?:\d)(?:r?em|r?ex|r?ch|r?lh|v[wh]|vmin|vmax)\b/i.test(t)) bad();
    const l = linearOf(t);
    return l === null || (l[0] === 0 && l[1] === 0 && !/(?:px|%)/.test(t) && !/^0/.test(t)) ? bad() : l;
  };
  if (typeof v === 'object' && v !== null && !branded(v)) {
    const { rangeName, offset } = v;
    if (rangeName !== undefined && !RANGES.includes(str(rangeName))) bad();
    if (offset !== undefined && !(branded(offset) && S(offset).num !== undefined)) bad();
    return { name: rangeName === undefined ? null : str(rangeName), at: offset === undefined ? [0, or] : place(offset), said: offset };
  }
  if (branded(v) && S(v).num !== undefined) return { name: null, at: place(v), said: v };
  const t = lower(asciiTrim(str(v)));
  if (t === 'normal') return 'normal';
  const m = /^([a-z-]+)(?:\s+(.+))?$/.exec(t);
  if (m !== null && RANGES.includes(m[1])) return { name: m[1], at: m[2] === undefined ? [0, or] : place(m[2]), said: undefined };
  return { name: null, at: place(t), said: undefined };
}
function rangeTold(r) {
  if (r === undefined || r === 'normal') return 'normal';
  return { rangeName: r.name ?? 'none', offset: r.said ?? (r.at[0] !== 0 && r.at[1] !== 0 ? win.CSS.px(r.at[0]).add(percent(r.at[1])) : r.at[0] !== 0 ? pixels(r.at[0]) : percent(r.at[1])) };
}
function otherRange(s) { if (!s.timeline?.scroll) return; if (s.align && s.start !== null && s.pending === null) s.start = rangeOf(s)[s.rate >= 0 ? 0 : 1]; updateFinished(s, false, false); }
/** To or from a timeline of scrolling: the place in the effect stays where it makes sense. */
function otherTimeline(s, t) {
  const state = stateOf(s), now = nowOf(s), end = endOf(s.effect), part = now === null || end === 0 || end === Infinity ? null : now / end, moves = state === 'running' || state === 'finished';
  s.timeline = t; s.before = null; s.hold = null; s.waits = undefined;
  if (t === null) { s.start = null; updateFinished(s, false, false); return; }
  if (t.scroll) {
    s.start = null;
    if (moves) { s.align = true; if (s.pending === null) s.ready = newPromise(); s.pending = 'play'; } else if (state === 'paused' && part !== null) s.hold = part * endOf(s.effect);
  } else { const to = endOf(s.effect); s.start = null; s.align = false; if (part !== null) { s.hold = part * to; if (moves) { if (s.pending === null) s.ready = newPromise(); s.pending = 'play'; } } }
  updateFinished(s, false, false);
}
const An = (o) => { const s = S(o); if (!s.animation || s.effect === undefined) throw new TypeError('Illegal invocation'); if (s.owner) styleMoves(s.owner.d); return s; };
/** What a script does to an animation of a style sheet: from then on `animation-play-state` says nothing about it (`always`, or if it stands now and did not before). */
function byScript(s, always, f) { if (!s.css) return f(); const was = stateOf(s) === 'paused', r = f(); if (always || (stateOf(s) === 'paused') !== was) s.css.own.add('state'); return r; }
const applyLater = () => {};
function setEffect(s, v) {
  if (v !== null && (!branded(v) || !S(v).effect || S(v).timing === undefined)) throw new TypeError('not an AnimationEffect');
  const e = v === null ? null : S(v);
  if (e === s.effect) return;
  if (s.effect) s.effect.animation = null;
  if (e?.animation) { const other = e.animation; other.effect = null; updateFinished(other, false, false); }
  s.effect = e;
  if (e) e.animation = s;
}
handlerAccessors(Animation.prototype, ['finish', 'cancel', 'remove']);
idl(Animation);
class AnimationPlaybackEvent extends Event {
  constructor(type, init = undefined) { super(type, init); const d = dict(init), n = (v) => (v === undefined || v === null ? null : finite(v)); Object.assign(S(this), { currentTime: n(d.currentTime), timelineTime: n(d.timelineTime) }); }
  get currentTime() { return S(this).currentTime ?? null; } get timelineTime() { return S(this).timelineTime ?? null; }
}
idl(AnimationPlaybackEvent);
function animate(s, keyframes, options) {
  const e = new KeyframeEffect(s.self, keyframes, options), d = typeof options === 'object' && options !== null ? options : {};
  const a = new Animation(e, d.timeline !== undefined || docState(s).view ? d.timeline : docState(s).self.timeline);
  if (d.id !== undefined) a.id = str(d.id);
  if (d.rangeStart !== undefined) S(a).rangeStart = rangeIn(d.rangeStart, 0);
  if (d.rangeEnd !== undefined) S(a).rangeEnd = rangeIn(d.rangeEnd, 100);
  play(S(a), true);
  return a;
}
/** An animation that a style sheet makes. */
function makeCss(C, effect, css, owner) {
  const e = { effect: true, animation: null, target: owner.el, pseudo: owner.pseudo || null, composite: 'replace', iterationComposite: 'replace', timing: firstTiming(), frames: [], ...effect };
  e.self = brand(oCreate(KeyframeEffect.prototype), e);
  const o = oSetProto(new Animation(e.self), C.prototype), a = S(o);
  Object.assign(a, { css, owner });
  return a;
}
/** It belongs to no element any more. */
function freeCss(a) { a.owner = undefined; a.number = nextNumber(); }
/** A timeline that a style sheet asks for: along the box `source`, the nearest one around `near`, or of the way of `subject` through what is seen. */
function cssScroll({ source, near, subject, axis, inset }) {
  const o = subject === undefined ? new ScrollTimeline({ axis, source: source?.self ?? null }) : new ViewTimeline({ subject: subject.self, axis, inset }), s = S(o);
  if (near !== undefined) s.near = near;
  return s;
}
/** One of a style sheet, along a scrolled box: it is seen at once. */
const begin = (a) => { const now = a.timeline?.scroll ? timeOf(a.timeline) : null; if (a.pending !== null && now !== null) becomeReady(a, now); };
return { home: win, begin, clockOf, cssScroll, rangeIn, otherTimeline, otherRange, scrolled: () => { if ([...live].some((a) => a.timeline?.scroll)) { scrolledNow = true; tickSoon(); } }, order, FIRST, css: (a, b) => { cssEvents = a; cssStopped = b; }, byProperty, sideOf, colorText, Animation, makeCss, freeCss, play, pause, cancel, stateOf, nowOf, computed, updateFinished, changed, smooth, computedOf, styleOf, parseEasing, live, tickSoon, animatedName, NOT_ANIMATED, activeOf, durationOf, endOf, styleFor: animatedStyle, newFrames: (e, frames) => { e.frames = frames; e.byProperty = e.logical = undefined; },
  animate, of, under, timelineOf: (d) => { const t = new DocumentTimeline(); if (!d.view) S(t).still = true; return t; }, style: animatedStyle, show: showStyle, mix: (prop, a, b, k, el = null) => { if (el !== null && /currentcolor/i.test(a + b)) current = currentOf(el, prop); try { return mixValues(prop, a, b, k); } finally { current = BLACK; } }, add: onTop };
}
