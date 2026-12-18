// Does the user really see it? (Intersection Observer 2, "compute the visibility of a target".) Nothing may lie over the
// element, nothing may make it paler or bend it. Frames that take money or sign people in ask this before they believe a
// click. When in doubt, the answer is no.

const styleOf = (s, name) => hStyle(s.id, name) ?? '';
const plainly = (v, ...none) => v === '' || none.includes(v);
/** [a, b, c, d, e, f] of a `transform`; null = something that cannot be said with six numbers. */
function flatMatrix(text) {
  let m = [1, 0, 0, 1, 0, 0];
  for (const [, name, inside] of text.matchAll(/([a-z0-9]+)\(([^()]*(?:\([^()]*\)[^()]*)*)\)/gi)) {
    const raw = inside.split(',').map((x) => x.trim()), v = raw.map((x) => { const u = /^([+-]?[\d.]+(?:e[+-]?\d+)?)(deg|rad|turn|grad)?/i.exec(x); return u === null ? NaN : +u[1] * ({ rad: 180 / Math.PI, turn: 360, grad: 0.9 }[lower(u[2] ?? '')] ?? 1); }), rad = (x) => (x * Math.PI) / 180;
    let k;
    switch (lower(name)) {
      case 'matrix': k = v; break;
      case 'matrix3d': if (v[2] || v[3] || v[6] || v[7] || v[8] || v[9] || v[10] !== 1 || v[11] || v[15] !== 1) return null; k = [v[0], v[1], v[4], v[5], v[12], v[13]]; break;
      case 'translate': case 'translatex': case 'translatey': case 'translate3d': case 'translatez': continue;
      case 'scale': k = [v[0], 0, 0, v[1] ?? v[0], 0, 0]; break;
      case 'scalex': k = [v[0], 0, 0, 1, 0, 0]; break;
      case 'scaley': k = [1, 0, 0, v[0], 0, 0]; break;
      case 'scale3d': k = [v[0], 0, 0, v[1], 0, 0]; break;
      case 'rotate': case 'rotatez': { const c = Math.cos(rad(v[0])), n = Math.sin(rad(v[0])); k = [c, n, -n, c, 0, 0]; break; }
      case 'skew': k = [1, Math.tan(rad(v[1] ?? 0)), Math.tan(rad(v[0])), 1, 0, 0]; break;
      case 'skewx': k = [1, 0, Math.tan(rad(v[0])), 1, 0, 0]; break;
      case 'skewy': k = [1, Math.tan(rad(v[0])), 0, 1, 0, 0]; break;
      default: if (v[v.length - 1] !== 0) return null; continue;
    }
    m = [m[0] * k[0] + m[2] * k[1], m[1] * k[0] + m[3] * k[1], m[0] * k[2] + m[2] * k[3], m[1] * k[2] + m[3] * k[3], 0, 0];
    if (m.some(Number.isNaN)) return null;
  }
  return m;
}
/** Only moved, or made larger without changing its shape. */
function keepsShape(s) {
  const t = styleOf(s, 'transform');
  if (!plainly(styleOf(s, 'rotate'), 'none', '0deg') || !plainly(styleOf(s, 'scale'), 'none', '1')) return false;
  if (plainly(t, 'none')) return true;
  const m = flatMatrix(t), near = (a, b) => Math.abs(a - b) < 1e-6;
  return m !== null && near(m[1], 0) && near(m[2], 0) && near(m[0], m[3]) && m[0] > 1 - 1e-6;
}
/** Is it painted as it is: whole, with its own colours? */
const asItIs = (s) => plainly(styleOf(s, 'opacity'), '1') && plainly(styleOf(s, 'filter'), 'none') && plainly(styleOf(s, 'mix-blend-mode'), 'normal') && keepsShape(s);

// ---- how far paint goes beyond a box: [top, right, bottom, left]

const NO_INK = [0, 0, 0, 0];
const inkMax = (a, b) => a.map((x, i) => Math.max(x, b[i]));
/** Splits at the commas outside parentheses. */
const partsAtCommas = (t) => t.split(/,(?![^()]*\))/);
function shadowInk(text, box) {
  if (plainly(text, 'none')) return NO_INK;
  let out = NO_INK;
  for (const l of partsAtCommas(text)) {
    if (/\binset\b/.test(l)) continue;
    const [x = 0, y = 0, blur = 0, spread = 0] = [...l.matchAll(/([+-]?[\d.]+)(?:px)?(?![\w%.])(?![^()]*\))/g)].map((m) => +m[1]), r = blur + (box ? spread : 0);
    out = inkMax(out, [r - y, r + x, r + y, r - x]);
  }
  return out;
}
/** Effects that move or spread what is painted; a filter of the page's own (`url(#…)`) is measured by its parts. */
function filterInk(s, size) {
  const text = styleOf(s, 'filter');
  if (plainly(text, 'none')) return NO_INK;
  let out = NO_INK;
  const add = (i) => { out = out.map((x, k) => x + Math.max(0, i[k])); };
  for (const [, name, inside] of text.matchAll(/([a-z-]+)\(((?:[^()]|\([^()]*\))*)\)/gi)) {
    if (name === 'blur') { const r = 3 * (parseFloat(inside) || 0); add([r, r, r, r]); } else if (name === 'drop-shadow') { const i = shadowInk(inside, false); add(i.map((x) => x)); } else if (name === 'url') {
      const m = /#([^"')]+)/.exec(inside), e = m && firstById(docState(s), m[1]);
      if (!e) continue;
      for (const id of hChildren(S(e).id)) {
        if (hKind(id) !== ELEMENT) continue;
        const n = (k) => parseFloat(hAttr(id, k) ?? '0') || 0, part = hName(id)[2], share = hAttr(S(e).id, 'primitiveUnits') === 'objectBoundingBox', [w, h] = share ? size : [1, 1], dx = n('dx') * w, dy = n('dy') * h;
        const [bx, by = bx] = (hAttr(id, 'stdDeviation') ?? '0').split(/[\s,]+/).map((x) => 3 * (parseFloat(x) || 0));
        if (part === 'feOffset') add([-dy, dx, dy, -dx]); else if (part === 'feGaussianBlur') add([by, bx, by, bx]); else if (part === 'feDropShadow') add([by - dy, bx + dx, by + dy, bx - dx]);
        else if (part === 'feMorphology' && hAttr(id, 'operator') === 'dilate') { const r = parseFloat(hAttr(id, 'radius') ?? '0') || 0; add([r, r, r, r]); } else if (part === 'feFlood' || part === 'feTurbulence' || part === 'feImage') add([size[1] / 10, size[0] / 10, size[1] / 10, size[0] / 10]);
      }
    }
  }
  return out;
}
function borderInk(s) {
  let out = inkMax(shadowInk(styleOf(s, 'box-shadow'), true), NO_INK);
  if (!plainly(styleOf(s, 'outline-style'), 'none')) { const w = (parseFloat(styleOf(s, 'outline-width')) || 0) + (parseFloat(styleOf(s, 'outline-offset')) || 0); out = inkMax(out, [w, w, w, w]); }
  if (!plainly(styleOf(s, 'text-shadow'), 'none')) out = inkMax(out, shadowInk(styleOf(s, 'text-shadow'), false));
  return out;
}

// ---- what is painted after what (CSS 2, appendix E)

/** Its numbers among the layers around it: does it make a layer of its own (`own`), does that hold its descendants (`holds`)? */
function layerOf(s) {
  const z = styleOf(s, 'z-index'), position = styleOf(s, 'position'), placed = !plainly(position, 'static'), n = plainly(z, 'auto') ? null : parseInt(z, 10) || 0, up = shownParent(s);
  if (docState(s).topLayer?.includes(s)) return { own: true, holds: true, z: Infinity };
  const item = n !== null && up?.k === ELEMENT && /flex|grid/.test(styleOf(up, 'display'));
  const holds = ((placed || item) && n !== null) || position === 'fixed' || position === 'sticky' || !plainly(styleOf(s, 'opacity'), '1') || !plainly(styleOf(s, 'transform'), 'none') || !plainly(styleOf(s, 'filter'), 'none')
    || !plainly(styleOf(s, 'will-change'), 'auto') || styleOf(s, 'isolation') === 'isolate' || !plainly(styleOf(s, 'mix-blend-mode'), 'normal') || !plainly(styleOf(s, 'clip-path'), 'none') || /paint|layout|strict|content/.test(styleOf(s, 'contain'));
  return { own: holds || placed, holds, z: (placed || item) && n !== null ? n : 0 };
}
/** The layers that an element is in, from the page inwards: [{ s, z }]; `flow` = how it lies in the last of them (0 = it is that layer). */
function layersAround(s) {
  const list = [], root = rootState_(docState(s));
  let flow = 0, inLayer = false, position;
  for (let n = s; n && n.k === ELEMENT; n = shownParent(n)) {
    if (n === root) break;
    const l = layerOf(n);
    // (A placed element without a number lies among the layers around, but the layers inside it do not lie in it.)
    if (l.own && (!inLayer || l.holds)) { list.unshift({ s: n, z: l.z }); inLayer = true; }
    if (!inLayer) { const d = styleOf(n, 'display'); flow = Math.max(flow, !plainly(styleOf(n, 'float'), 'none') ? 2 : d.startsWith('inline') || n.ns === SVG ? 3 : 1); }
    position = n;
  }
  return { list, flow, position };
}
/** The words of a block are painted with what lies in lines. */
const texts = (s, flow) => (flow === 1 && hChildren(s.id).some((c) => hKind(c) === TEXT && /[^ \t\n\r\f]/.test(hData(c))) ? 3 : flow);
/** Is `a` painted after `b`? */
function paintedAfter(a, b) {
  const later = (x, y) => (hOrder(y.id, x.id) & 4) !== 0, x = layersAround(a), y = layersAround(b);
  for (let i = 0; ; i++) {
    const p = x.list[i], q = y.list[i];
    if (p && q) { if (p.s === q.s) continue; return p.z !== q.z ? p.z > q.z : later(p.s, q.s); }
    if (p) return p.z >= 0;
    if (q) return q.z < 0;
    const f = texts(a, x.flow), g = y.flow;
    return f !== g ? f > g : later(a, b);
  }
}

// ---- the answer

const meet = (a, b) => { const c = cutRect(a, b); return c !== null && c[2] > 0.01 && c[3] > 0.01; };
/** Does anything of its page lie over `rect` of `s`? */
function coveredIn(s, rect) {
  const d = docState(s), around = new Set(), FAR = [-1e7, -1e7, 2e7, 2e7];
  for (let n = s; n; n = shownParent(n)) around.add(n.id);
  const wide = [rect[0] - 300, rect[1] - 300, rect[2] + 600, rect[3] + 600], all = hElements(d.id);
  for (const id of all) {
    if (around.has(id)) continue;
    const r = hName(id)[0] === SVG ? rectsOf(S(wrap(id))) : hRects(id);
    let close = false;
    for (let i = 0; i < r.length && !close; i += 4) close = meet([r[i], r[i + 1], Math.max(r[i + 2], 0.02), Math.max(r[i + 3], 0.02)], wide);
    if (!close) continue;
    const e = S(wrap(id));
    let inside = false, seen = true;
    for (let n = e; n; n = shownParent(n)) { if (n === s) { inside = true; break; } if (n.k === ELEMENT && styleOf(n, 'opacity') === '0') seen = false; }
    if (inside || !seen || !plainly(styleOf(e, 'visibility'), 'visible')) continue;
    const size = [r[2], r[3]], ink = borderInk(e), spread = [0, 0, 0, 0];
    // (An effect of something around spreads all that is in it, if that does not hold our element too.)
    for (let n = e; n && !around.has(n.id); n = shownParent(n)) if (n.k === ELEMENT) filterInk(n, n === e ? size : boxOf(n).slice(2)).forEach((v, i) => { spread[i] += v; });
    let over = false;
    for (let i = 0; i < r.length && !over; i += 4) {
      const [t, g, b, l] = ink.map((v, k) => Math.max(0, v) + spread[k]);
      const own = [r[i] - l, r[i + 1] - t, r[i + 2] + l + g, r[i + 3] + t + b];
      if (!meet(own, rect)) continue;
      const part = seenPart(e, d, FAR, [[0, 'px'], [0, 'px'], [0, 'px'], [0, 'px']], own);
      over = part !== null && meet(part[0], rect);
    }
    if (over && paintedAfter(e, s)) return true;
  }
  return false;
}
/** `part` = what is seen of it, in the coordinates of its window. */
function reallySeen(t, part) {
  let s = t, rect = part;
  for (let depth = 0; depth <= MAX_FRAME_DEPTH; depth++) {
    for (let n = s; n; n = shownParent(n)) if (n.k === ELEMENT && !asItIs(n)) return false;
    if (coveredIn(s, rect)) return false;
    const f = frameOf(docState(s));
    if (!f) return true;
    const [x, y, w, h] = innerBox(f, 'padding');
    rect = cutRect([rect[0] + x, rect[1] + y, rect[2], rect[3]], [x, y, w, h]);
    if (rect === null) return false;
    s = f;
  }
  return false;
}
