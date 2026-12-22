// GeometryUtils (CSSOM View, "The GeometryUtils Interface"): the boxes of a node as quads with their real corners (also
// when they are turned), and points, rectangles and quads carried from the box of one node into that of another.
// Every node gets a "place": the flat matrix from its own border box to the window of the top page, and its edges.

const BOX_TYPES = ['margin', 'border', 'padding', 'content'];
function boxTypeOf(v, or) {
  if (v === undefined) return or;
  const t = str(v);
  if (!BOX_TYPES.includes(t)) throw new TypeError(`The provided value '${t}' is not a valid enum value of type CSSBoxType.`);
  return t;
}
/** (DOMQuad and DOMPoint come with the canvas, when they are first asked for.) */
const geometryKit = () => (geometryKit.k ??= { Quad: win.DOMQuad, Point: win.DOMPoint });
/** The state of a GeometryNode (Text, Element, CSSPseudoElement, Document); else a TypeError. */
function geometryNode(v, what) {
  let s = null;
  try { s = v !== null && typeof v === 'object' ? S(v) : null; } catch { s = null; }
  if (s === null || !(s.k === DOCUMENT || s.k === ELEMENT || s.k === TEXT || s.k === CDATA || s.pseudoOf)) throw new TypeError(`Failed to execute '${what}': parameter is not of type '(Text or Element or CSSPseudoElement or Document)'.`);
  return s;
}
const invertFlat = (m) => {
  const det = m[0] * m[3] - m[1] * m[2];
  if (!det) return null;
  return [m[3] / det, -m[1] / det, -m[2] / det, m[0] / det, (m[2] * m[5] - m[3] * m[4]) / det, (m[1] * m[4] - m[0] * m[5]) / det];
};
/** Where the window of a document is in that of the top page: through the frames that hold it (as far as it may look). */
function liftOf(d) {
  let x = 0, y = 0, doc = d.self;
  for (let i = 0; i < 64; i++) {
    let fe = null;
    try { fe = doc.defaultView?.frameElement ?? null; } catch { fe = null; }
    if (fe === null) break;
    const r = fe.getBoundingClientRect(), cs = fe.ownerDocument.defaultView?.getComputedStyle(fe);
    x += r.left + fe.clientLeft + (parseFloat(cs?.paddingLeft) || 0);
    y += r.top + fe.clientTop + (parseFloat(cs?.paddingTop) || 0);
    doc = fe.ownerDocument;
  }
  return [x, y];
}
const ZERO_EDGES = [[0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]];
/** [margins, borders, paddings], each [top, right, bottom, left]. */
const edgesOf = (s) => [insetsOf(s, 'margin'), insetsOf(s, 'border', '-width'), insetsOf(s, 'padding')];
/** [x, y, w, h] of a box, counted from the border box, for a border box w × h. */
function boxIn(box, [m, b, p], w, h) {
  if (box === 'margin') return [-m[3], -m[0], w + m[1] + m[3], h + m[0] + m[2]];
  if (box === 'padding') return [b[3], b[0], Math.max(0, w - b[1] - b[3]), Math.max(0, h - b[0] - b[2])];
  if (box === 'content') return [b[3] + p[3], b[0] + p[0], Math.max(0, w - b[1] - b[3] - p[1] - p[3]), Math.max(0, h - b[0] - b[2] - p[0] - p[2])];
  return [0, 0, w, h];
}
/**
 * The place of a node: `m` = its border box → the top window; `edges`; `size` = [w, h] of its border box; `pieces` = the
 * border boxes of its fragments, in the top window (several for a piece of text or an inline element). null = no box.
 */
function geoPlaceOf(s) {
  if (s.pseudoOf) return pseudoPlace(s);
  if (s.k === DOCUMENT) {
    if (!s.self.defaultView) return null;
    const [x, y] = liftOf(s), root = s.self.documentElement, view = hViewport();
    const w = root ? root.clientWidth : view[0], h = root ? root.clientHeight : view[1];
    return { m: [1, 0, 0, 1, x, y], edges: ZERO_EDGES, size: [w, h], pieces: [[x, y, w, h]], flat: true };
  }
  if (!connected(s)) return null;
  const d = docState(s);
  if (!d.self.defaultView) return null;
  const [lx, ly] = liftOf(d);
  if (s.k !== ELEMENT) {
    const n = hData(s.id).length, r = lettersRects(s.id, 0, n);
    if (r.length === 0) return null;
    const up = hParent(s.id), around = up !== null && hKind(up) === ELEMENT ? geoPlaceOf(S(wrap(up))) : null;
    const pieces = [];
    for (let i = 0; i < r.length; i += 4) pieces.push([r[i] + lx, r[i + 1] + ly, r[i + 2], r[i + 3]]);
    return { m: around?.m ?? [1, 0, 0, 1, pieces[0][0], pieces[0][1]], edges: ZERO_EDGES, size: pieces[0].slice(2), pieces, flat: true };
  }
  const r = rectsOf(s);
  if (r.length === 0) return null;
  const edges = s.ns === HTML || s.ns === MATHML || s.local === 'svg' ? edgesOf(s) : ZERO_EDGES;
  if (inLine(s) && r.length > 4) {
    const pieces = [];
    for (let i = 0; i < r.length; i += 4) pieces.push([r[i] + lx, r[i + 1] + ly, r[i + 2], r[i + 3]]);
    return { m: [1, 0, 0, 1, pieces[0][0], pieces[0][1]], edges, size: pieces[0].slice(2), pieces, flat: true };
  }
  const [bx, by, bw, bh] = boxOf(s);
  const bent = (s.ns === SVG && s.local !== 'svg') || inLine(s) ? null : bentBy(s);
  if (bent === null) return { m: [1, 0, 0, 1, bx + lx, by + ly], edges, size: [bw, bh], pieces: [[bx + lx, by + ly, bw, bh]] };
  // The box before it is turned: its size from the style; else from the rectangle around the turned box.
  const [a, b, c, e] = bent, number = (k) => parseFloat(hStyle(s.id, k) ?? ''), [, bo, pa] = edges;
  let w = number('width'), h = number('height');
  if (Number.isFinite(w) && Number.isFinite(h) && s.local !== 'svg') {
    if ((hStyle(s.id, 'box-sizing') ?? '') !== 'border-box') { w += bo[1] + bo[3] + pa[1] + pa[3]; h += bo[0] + bo[2] + pa[0] + pa[2]; }
  } else {
    const A = Math.abs(a), B = Math.abs(b), C = Math.abs(c), E = Math.abs(e), det = A * E - C * B;
    if (Math.abs(det) > 1e-9) { w = (bw * E - C * bh) / det; h = (A * bh - B * bw) / det; } else { w = bw; h = bh; }
  }
  const corners = [[0, 0], [w, 0], [0, h], [w, h]].map(([x, y]) => [a * x + c * y, b * x + e * y]);
  const x0 = Math.min(...corners.map((p) => p[0])), y0 = Math.min(...corners.map((p) => p[1]));
  const m = [a, b, c, e, bx - x0 + lx, by - y0 + ly];
  return { m, edges, size: [w, h], pieces: [[0, 0, w, h]], bent: true };
}
/** The quads of a node's boxes, in the top window. */
function quadsOf(s, p, box) {
  if (p.bent) { const [x, y, w, h] = boxIn(box, p.edges, ...p.size); return [[[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(([u, v]) => throughFlat(p.m, u, v))]; }
  const [m, b, pa] = p.edges, last = p.pieces.length - 1;
  return p.pieces.map(([x, y, w, h], i) => {
    let l = 0, t = 0, r = 0, bt = 0;
    if (s.k === ELEMENT || s.pseudoOf) {
      const first = i === 0, end = i === last;
      if (box === 'margin') { l = first ? -m[3] : 0; t = -m[0]; r = end ? m[1] : 0; bt = m[2]; }
      else if (box === 'padding' || box === 'content') {
        l = first ? b[3] : 0; t = b[0]; r = end ? -b[1] : 0; bt = -b[2];
        if (box === 'content') { l += first ? pa[3] : 0; t += pa[0]; r -= end ? pa[1] : 0; bt -= pa[2]; }
      }
    }
    const x0 = x + l, y0 = y + t, x1 = x + w + r, y1 = y + h + bt;
    return [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
  });
}
const needPlace = (s) => { const p = geoPlaceOf(s); if (p === null) fail('NotFoundError', 'The node has no box.'); return p; };
const geoPoint = (x, y) => new (geometryKit().Point)(x, y, 0, 1);
/** A point of `from` (counted from its `fromBox`) → counted from `toBox` of `to`. */
function carryPoint(to, pt, from, pf, [x, y], fromBox, toBox) {
  const o = pf.flat && from.k !== ELEMENT && !from.pseudoOf ? [0, 0] : boxIn(fromBox, pf.edges, ...pf.size);
  const v = throughFlat(pf.m, x + o[0], y + o[1]), back = invertFlat(pt.m);
  const u = back === null ? [NaN, NaN] : throughFlat(back, ...v);
  const q = pt.flat && to.k !== ELEMENT && !to.pseudoOf ? [0, 0] : boxIn(toBox, pt.edges, ...pt.size);
  return [u[0] - q[0], u[1] - q[1]];
}
const pointOf = (v) => { const d = dict(v); return [d.x === undefined ? 0 : +d.x, d.y === undefined ? 0 : +d.y]; };
function convertOptions(o) { const d = dict(o); return [boxTypeOf(d.fromBox, 'border'), boxTypeOf(d.toBox, 'border')]; }
const geometryUtils = {
  getBoxQuads(options = undefined) {
    const s = geometryNode(this, 'getBoxQuads'), d = dict(options), box = boxTypeOf(d.box, 'border');
    const rel = d.relativeTo === undefined ? null : geometryNode(d.relativeTo, 'getBoxQuads');
    const p = geoPlaceOf(s);
    if (p === null) return [];
    const pr = rel === null ? null : needPlace(rel), back = pr === null ? null : invertFlat(pr.m);
    // (Relative to a document: its window; to a box: its border box.)
    const { Quad } = geometryKit();
    return quadsOf(s, p, s.k === ELEMENT || s.pseudoOf ? box : 'border').map((q) => {
      const l = q.map(([x, y]) => {
        if (pr === null) { const [lx, ly] = liftOf(s.k === DOCUMENT ? s : s.pseudoOf ? docState(S(s.pseudoOf)) : docState(s)); return [x - lx, y - ly]; }
        return back === null ? [NaN, NaN] : throughFlat(back, x, y);
      });
      return new Quad(...l.map(([x, y]) => geoPoint(x, y)));
    });
  },
  convertPointFromNode(point, from, options = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = geometryNode(this, 'convertPointFromNode'), f = geometryNode(from, 'convertPointFromNode'), [fb, tb] = convertOptions(options);
    const pt = needPlace(s), pf = needPlace(f), [x, y] = carryPoint(s, pt, f, pf, pointOf(point), fb, tb);
    return geoPoint(x, y);
  },
  convertQuadFromNode(quad, from, options = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = geometryNode(this, 'convertQuadFromNode'), f = geometryNode(from, 'convertQuadFromNode'), [fb, tb] = convertOptions(options);
    const q = geometryKit().Quad.fromQuad(quad), pt = needPlace(s), pf = needPlace(f);
    return new (geometryKit().Quad)(...[q.p1, q.p2, q.p3, q.p4].map((p) => geoPoint(...carryPoint(s, pt, f, pf, [p.x, p.y], fb, tb))));
  },
  convertRectFromNode(rect, from, options = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    const r = dict(rect);
    return geometryUtils.convertQuadFromNode.call(this, geometryKit().Quad.fromRect({ x: r.x, y: r.y, width: r.width, height: r.height }), from, options);
  },
};
for (const C of [Text, Element, Document]) member(C, geometryUtils);

// ---- pseudo-elements as objects (CSS Pseudo-Elements 4, "CSSPseudoElement"): `element.pseudo('::before')`

/** Tree-abiding pseudo-elements that are not element-backed; with an argument: the words it may have. */
const TREE_ABIDING = new Set(['before', 'after', 'marker', 'backdrop', 'column', 'scroll-marker', 'scroll-marker-group', 'checkmark', 'picker-icon', 'view-transition']);
const SCROLL_BUTTONS = ['up', 'down', 'left', 'right', 'block-start', 'block-end', 'inline-start', 'inline-end'];
const NAMED_TRANSITIONS = new Set(['view-transition-group', 'view-transition-image-pair', 'view-transition-old', 'view-transition-new']);
/** "::before" → [name, argument or null, text as it is written back]; null = not one that `pseudo()` gives. */
function pseudoType(v) {
  const t = asciiTrim(str(v)), m = /^::([a-zA-Z][a-zA-Z0-9-]*)(?:\(\s*((?:[^()\\]|\\.)*?)\s*\))?$/.exec(t);
  if (m === null) return null;
  const name = lower(m[1]), arg = m[2];
  if (arg === undefined) return TREE_ABIDING.has(name) ? [name, null, `::${name}`] : null;
  if (name === 'scroll-button') { const w = lower(arg); return SCROLL_BUTTONS.includes(w) ? [name, w, `::${name}(${w})`] : null; }
  if (NAMED_TRANSITIONS.has(name) && /^(?:\*|(?:-?(?:[a-zA-Z_\u0080-\uffff]|\\[0-9a-fA-F]{1,6}\s?|\\[^])(?:[\w\u0080-\uffff-]|\\[0-9a-fA-F]{1,6}\s?|\\[^])*))$/.test(arg)) {
    const n = arg === '*' ? '*' : CSS.escape(identValue(arg));
    return [name, n, `::${name}(${n})`];
  }
  return null;
}
/** The value of an identifier with its escapes (`\\31 23` → "123"). */
const identValue = (t) => t.replace(/\\(?:([0-9a-fA-F]{1,6})\s?|([^]))/g, (_, h, c) => (h ? String.fromCodePoint(Math.min(0x10ffff, parseInt(h, 16)) || 0xfffd) : c));
/** Which ones may stand under which (sub-pseudo-elements). */
const UNDER = { before: ['marker'], after: ['marker'], column: ['scroll-marker'] };
/** The pseudo-elements of a view transition stand in a tree of their own: one level under the other, with the same name. */
const TRANSITION_LEVEL = { 'view-transition': 0, 'view-transition-group': 1, 'view-transition-image-pair': 2, 'view-transition-old': 3, 'view-transition-new': 3 };
const TRANSITION_NAMES = ['view-transition', 'view-transition-group', 'view-transition-image-pair'];
/** The one object for that pseudo-element of an element (`chain` = how it is written, from the element). */
function pseudoObject(el, chain, name, text, parent) {
  const all = (E(el).pseudos ??= new Map());
  let p = all.get(chain);
  if (!p) {
    p = oCreate(CSSPseudoElement.prototype);
    brand(p, { pseudoOf: el, parent, name, text, chain, arg: null });
    all.set(chain, p);
  }
  return p;
}
function transitionPseudo(el, name, arg) {
  const level = TRANSITION_LEVEL[name];
  if (level === 0) return pseudoObject(el, '::view-transition', name, '::view-transition', el);
  const up = transitionPseudo(el, TRANSITION_NAMES[level - 1], arg), text = `::${name}(${arg})`, p = pseudoObject(el, text, name, text, up);
  S(p).arg = arg;
  return p;
}
function pseudoOf(owner, ownerState, type) {
  const t = pseudoType(type);
  if (t === null) return null;
  const [name, arg, text] = t, el = ownerState.pseudoOf ?? owner;
  if (name in TRANSITION_LEVEL) {
    if (!ownerState.pseudoOf) return transitionPseudo(el, name, arg);
    const at = TRANSITION_LEVEL[ownerState.name];
    if (at === undefined || TRANSITION_LEVEL[name] !== at + 1 || (at > 0 && ownerState.arg !== arg)) return null;
    return transitionPseudo(el, name, arg);
  }
  if (ownerState.pseudoOf && !(UNDER[ownerState.name] ?? []).includes(name)) return null;
  return pseudoObject(el, (ownerState.chain ?? '') + text, name, text, owner);
}
class CSSPseudoElement {
  constructor() { illegal(); }
  get type() { const s = S(this); return `::${s.name}`; }
  get element() { return S(this).pseudoOf; }
  get parent() { return S(this).parent; }
  get selectorText() { return S(this).text; }
  pseudo(type) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); if (!s.pseudoOf) throw new TypeError('Illegal invocation'); return pseudoOf(this, s, type); }
}
idl(CSSPseudoElement);
mixin([CSSPseudoElement], geometryUtils);
member(Element, { pseudo(type) { if (arguments.length < 1) few(1, arguments.length); return pseudoOf(this, E(this), type); } });
/** Its boxes come from the page engine (`Pagina::pseudo_rects`). */
function pseudoPlace(s) {
  const e = E(s.pseudoOf);
  if (!connected(e)) return null;
  const r = hPseudoRects(e.id, s.chain);
  if (r.length === 0) return null;
  const [lx, ly] = liftOf(docState(e)), pieces = [];
  for (let i = 0; i < r.length; i += 4) pieces.push([r[i] + lx, r[i + 1] + ly, r[i + 2], r[i + 3]]);
  const pick = (k) => parseFloat(hPseudoStyle(e.id, s.chain, k) ?? '') || 0;
  const four = (what, tail = '') => SIDES.map((x) => pick(`${what}-${x}${tail}`));
  return { m: [1, 0, 0, 1, pieces[0][0], pieces[0][1]], edges: [four('margin'), four('border', '-width'), four('padding')], size: pieces[0].slice(2), pieces, flat: true };
}
// `event.pseudoTarget`: the pseudo-element that was hit, when the page engine says so; else null.
oDefine(UIEvent.prototype, 'pseudoTarget', { ...oGetDesc({ get pseudoTarget() { return S(this).pseudoTarget ?? null; } }, 'pseudoTarget'), enumerable: true, configurable: true });

// ---- where the layout put a box, without the moves of any `transform` (`offsetTop`, `offsetLeft`, `img.x`, `img.y`)

const noBend = (v) => !v || v === 'none';
const hasBend = (s) => !noBend(hStyle(s.id, 'transform')) || !noBend(hStyle(s.id, 'translate')) || !noBend(hStyle(s.id, 'rotate')) || !noBend(hStyle(s.id, 'scale'));
const bendLength = (v, of) => (v.endsWith('%') ? (parseFloat(v) * of) / 100 : parseFloat(v) || 0);
/** The flat matrix of the own `translate`, `rotate`, `scale` and `transform` of a box w × h, around its origin, from its corner. */
function ownBend(s, w, h) {
  const t = hStyle(s.id, 'transform'), tr = hStyle(s.id, 'translate'), sc = hStyle(s.id, 'scale'), ro = hStyle(s.id, 'rotate');
  let m = SAME_MATRIX;
  if (!noBend(tr)) { const [u, v = '0px'] = tr.trim().split(/\s+/); m = mulMatrix(m, [1, 0, 0, 1, bendLength(u, w), bendLength(v, h)]); }
  if (!noBend(ro)) { const k = sixOf(`rotate(${ro})`); if (k !== null) m = mulMatrix(m, k); }
  if (!noBend(sc)) { const q = sc.trim().split(/\s+/).map((v) => parseFloat(v) / (v.endsWith('%') ? 100 : 1)); m = mulMatrix(m, [q[0], 0, 0, q[1] ?? q[0], 0, 0]); }
  if (!noBend(t)) {
    for (const [, f, inner] of t.matchAll(/([a-zA-Z0-9]+)\(([^()]*)\)/g)) {
      const k = lower(f), v = inner.split(',').map((x) => x.trim());
      if (k === 'translate' || k === 'translate3d') m = mulMatrix(m, [1, 0, 0, 1, bendLength(v[0], w), bendLength(v[1] ?? '0px', h)]);
      else if (k === 'translatex') m = mulMatrix(m, [1, 0, 0, 1, bendLength(v[0], w), 0]);
      else if (k === 'translatey') m = mulMatrix(m, [1, 0, 0, 1, 0, bendLength(v[0], h)]);
      else if (k === 'matrix' && v.length === 6) m = mulMatrix(m, v.map(Number));
      else { const n = sixOf(`${f}(${inner})`); if (n !== null) m = mulMatrix(m, n); }
    }
  }
  const o = (hStyle(s.id, 'transform-origin') ?? '').trim().split(/\s+/), ox = o[0] ? bendLength(o[0], w) : w / 2, oy = o[1] ? bendLength(o[1], h) : h / 2;
  return mulMatrix(mulMatrix([1, 0, 0, 1, ox, oy], m), [1, 0, 0, 1, -ox, -oy]);
}
/** [x, y] of the border corner of a box in the top window, as if no `transform` moved it or the boxes around it; null = no box. */
function layoutOrigin(s, depth = 0) {
  const p = geoPlaceOf(s);
  if (p === null || depth > 64) return null;
  let around = null;
  for (let x = shownParent(s); x !== null && (x.k === ELEMENT || x.host); x = shownParent(x)) if (x.k === ELEMENT && x.ns === HTML && hasBend(x)) { around = x; break; }
  const own = s.ns === HTML && hasBend(s) ? ownBend(s, ...p.size) : null, at = [p.m[4], p.m[5]];
  if (around === null && own === null) return at;
  let local = at, base = [0, 0];
  if (around !== null) {
    const pa = geoPlaceOf(around), back = pa === null ? null : invertFlat(pa.m), b = back === null ? null : layoutOrigin(around, depth + 1);
    if (b !== null) { local = throughFlat(back, ...at); base = b; }
  }
  return [base[0] + local[0] - (own?.[4] ?? 0), base[1] + local[1] - (own?.[5] ?? 0)];
}
/** The same in the window of its own document; null = no box or nothing moves it (then its rectangle says it). */
function laidAt(s) {
  if (!connected(s) || s.k !== ELEMENT) return null;
  let moved = s.ns === HTML && hasBend(s);
  for (let x = shownParent(s); !moved && x !== null && (x.k === ELEMENT || x.host); x = shownParent(x)) if (x.k === ELEMENT && x.ns === HTML && hasBend(x)) moved = true;
  if (!moved) return null;
  const o = layoutOrigin(s);
  if (o === null) return null;
  const [lx, ly] = liftOf(docState(s));
  return [o[0] - lx, o[1] - ly];
}
