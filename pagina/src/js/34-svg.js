// SVG seen from scripts (SVG 2, Filter Effects 1, SVG Paths): the classes of its elements, the values of their
// attributes as live objects (`SVGAnimatedLength`, `SVGTransformList` …), boxes, matrices and paths.
// A class is made when a page first needs it: most pages have only a few small pictures.

const XLINK = 'http://www.w3.org/1999/xlink';

// ---- numbers and their text

const SVG_NUMBER = '[+-]?(?:\\d*\\.\\d+|\\d+(?![\\d.]))(?:[eE][+-]?\\d+)?', SVG_SPACE = '[ \\t\\n\\r\\f]', SVG_COMMA = `(?:${SVG_SPACE}+,?${SVG_SPACE}*|,${SVG_SPACE}*)`;
const oneNumber = new RegExp(`^${SVG_SPACE}*(${SVG_NUMBER})${SVG_SPACE}*$`), oneLength = new RegExp(`^${SVG_SPACE}*(${SVG_NUMBER})([a-zA-Z]+|%)?${SVG_SPACE}*$`);
const twoNumbers = new RegExp(`^${SVG_SPACE}*(${SVG_NUMBER})(?:${SVG_COMMA}(${SVG_NUMBER}))?${SVG_SPACE}*$`), numberStep = new RegExp(`${SVG_COMMA}|${SVG_SPACE}*$`, 'y'), numberNext = new RegExp(SVG_NUMBER, 'y');
/** Web IDL `float` */
function float(v) { const n = Math.fround(+v); if (!(n - n === 0)) throw new TypeError('The number is not finite'); return n; }
/** A result as a `float`: never infinite. */
const asFloat = (n) => (n !== n ? 0 : Math.fround(Math.max(-3.4028234663852886e38, Math.min(3.4028234663852886e38, n))));
const uint16 = (v) => { const n = Math.trunc(+v); return n - n === 0 ? ((n % 65536) + 65536) % 65536 : 0; };
const int32 = (v) => +v | 0;
/** The shortest text that gives the same `float`. */
function floatText(n) {
  if (Number.isInteger(n)) return `${n}`;
  for (let p = 1; p < 10; p++) { const t = +n.toPrecision(p); if (Math.fround(t) === n) return `${t}`; }
  return `${n}`;
}
/** Numbers with spaces or a comma between them; null = something else is there. */
function numbersOf(t) {
  const out = [];
  let i = /^[ \t\n\r\f]*/.exec(t)[0].length;
  while (i < t.length) {
    numberNext.lastIndex = i;
    const m = numberNext.exec(t);
    if (m === null) return null;
    out.push(Math.fround(+m[0]));
    i = numberNext.lastIndex;
    if (i >= t.length) break;
    numberStep.lastIndex = i;
    if (numberStep.exec(t) === null) { const c = t[i]; if (c === '-' || c === '+' || c === '.') continue; return null; }
    i = numberStep.lastIndex;
    if (i >= t.length && t.trimEnd().endsWith(',')) return null;
  }
  return out;
}

// ---- the values: how each kind is read, written and kept. `raw` is a plain value, never changed in place.

/** `var()` in an attribute: the attribute is kept as it is written, its number is 0. */
const HOLDS_VAR = /\bvar\(/i;
const LENGTH_UNITS = ['', '', '%', 'em', 'ex', 'px', 'cm', 'mm', 'in', 'pt', 'pc'], PIXELS = { '': 1, px: 1, cm: 96 / 2.54, mm: 9.6 / 2.54, q: 2.4 / 2.54, in: 96, pt: 4 / 3, pc: 16 };
const OTHER_UNITS = new Set(['q', 'rem', 'ch', 'cap', 'ic', 'lh', 'rlh', 'vw', 'vh', 'vmin', 'vmax', 'vi', 'vb', 'svw', 'svh', 'lvw', 'lvh', 'dvw', 'dvh', 'rex', 'rch', 'rcap', 'ric', 'cqw', 'cqh', 'cqi', 'cqb', 'cqmin', 'cqmax']);
function readLength(t) {
  const m = oneLength.exec(t) ?? oneLength.exec(/^[ \t\n\r\f]*calc\(([^()]*)\)[ \t\n\r\f]*$/i.exec(t)?.[1] ?? '');
  if (m === null) return null;
  const u = lower(m[2] ?? '');
  return LENGTH_UNITS.includes(u) || OTHER_UNITS.has(u) ? { n: Math.fround(+m[1]), u } : null;
}
const lengthText = ({ n, u, t }) => (u === 'var' ? t : floatText(n) + (u === 'q' ? 'Q' : u));
const lengthType = (u) => (u === '' ? 1 : Math.max(0, LENGTH_UNITS.indexOf(u)));
const ANGLES = { '': 1, deg: 1, rad: 180 / Math.PI, grad: 0.9, turn: 360 }, ANGLE_UNITS = ['', '', 'deg', 'rad', 'grad'];
function angleOf(t) { const m = oneLength.exec(t); if (m === null) return null; const u = lower(m[2] ?? ''); return Object.hasOwn(ANGLES, u) ? { n: Math.fround(+m[1]), u } : null; }
const angleType = (u) => (u === '' ? 1 : Math.max(0, ANGLE_UNITS.indexOf(u)));

const SAME_MATRIX = [1, 0, 0, 1, 0, 0];
/** First `n`, then `m`. */
const mulMatrix = (m, n) => [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1], m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3], m[0] * n[4] + m[2] * n[5] + m[4], m[1] * n[4] + m[3] * n[5] + m[5]];
function flipMatrix(m) {
  const d = m[0] * m[3] - m[1] * m[2];
  return d === 0 || d - d !== 0 ? null : [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d, (m[2] * m[5] - m[3] * m[4]) / d, (m[1] * m[4] - m[0] * m[5]) / d];
}
const throughFlat = (m, x, y) => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
function turnMatrix(degrees) {
  const q = (degrees / 90) % 4, i = (q + 4) % 4, r = degrees * Math.PI / 180;
  const [s, c] = Number.isInteger(i) ? [[0, 1, 0, -1][i], [1, 0, -1, 0][i]] : [Math.sin(r), Math.cos(r)];
  return [c, s, -s, c, 0, 0];
}
const TRANSFORMS = { matrix: 1, translate: 2, scale: 3, rotate: 4, skewX: 5, skewY: 6 }, TRANSFORM_NAMES = ['', 'matrix', 'translate', 'scale', 'rotate', 'skewX', 'skewY'];
const TRANSFORM_COUNTS = [[], [6], [1, 2], [1, 2], [1, 3], [1], [1]];
/** A transform: its type, its numbers as they are written, its matrix. */
function transformRaw(t, a) {
  let m;
  if (t === 1) m = a;
  else if (t === 2) m = [1, 0, 0, 1, a[0], a[1] ?? 0];
  else if (t === 3) m = [a[0], 0, 0, a[1] ?? a[0], 0, 0];
  else if (t === 4) { m = turnMatrix(a[0]); if (a.length > 1) m = mulMatrix(mulMatrix([1, 0, 0, 1, a[1], a[2]], m), [1, 0, 0, 1, -a[1], -a[2]]); }
  else { const k = Math.tan(a[0] * Math.PI / 180); m = t === 5 ? [1, 0, k, 1, 0, 0] : [1, k, 0, 1, 0, 0]; }
  return { t, a, m };
}
const transformText = ({ t, a }) => `${TRANSFORM_NAMES[t]}(${a.map(floatText).join(' ')})`;
function transformsOf(text) {
  const re = /[ \t\n\r\f]*(?:([a-zA-Z]+)[ \t\n\r\f]*\(([^()]*)\)[ \t\n\r\f]*(,?)|$)/y, out = [];
  let comma = false;
  while (re.lastIndex < text.length) {
    const m = re.exec(text);
    if (m === null) return null;
    if (m[1] === undefined) break;
    const t = Object.hasOwn(TRANSFORMS, m[1]) ? TRANSFORMS[m[1]] : 0, a = t === 0 ? null : numbersOf(m[2]);
    if (a === null || !TRANSFORM_COUNTS[t].includes(a.length)) return null;
    out.push(transformRaw(t, a));
    comma = m[3] === ',';
  }
  return comma ? null : out;
}
const ALIGNS = ['', 'none', 'xMinYMin', 'xMidYMin', 'xMaxYMin', 'xMinYMid', 'xMidYMid', 'xMaxYMid', 'xMinYMax', 'xMidYMax', 'xMaxYMax'];
function aspectOf(t) {
  const p = asciiTrim(t).split(/[ \t\n\r\f]+/), align = ALIGNS.indexOf(p[0]), slice = ['meet', 'slice'].indexOf(p[1] ?? 'meet');
  return align < 1 || slice < 0 || p.length > 2 ? null : [align, slice + 1];
}

/** For each kind of object: `read(text)` → the raw values of a whole attribute (null = not valid), `write(raw)` → text, the class. */
const SVG_KINDS = {
  length: { read: readLength, write: lengthText, name: 'SVGLength' },
  angle: { read: angleOf, write: ({ n, u }) => floatText(n) + u, name: 'SVGAngle' },
  rect: { read: (t) => { const n = numbersOf(t); return n !== null && n.length === 4 && n[2] >= 0 && n[3] >= 0 ? n : null; }, write: (r) => r.map(floatText).join(' '), name: 'SVGRect' },
  aspect: { read: aspectOf, write: ([a, m]) => (a === 1 ? 'none' : `${ALIGNS[a]} ${m === 2 ? 'slice' : 'meet'}`), name: 'SVGPreserveAspectRatio' },
  number: { read: numbersOf, write: floatText, name: 'SVGNumber' },
  point: { read: (t) => { const n = numbersOf(t.replace(/,[ \t\n\r\f]*$/, '')), out = []; if (n === null) return null; for (let i = 0; i + 1 < n.length; i += 2) out.push([n[i], n[i + 1]]); return out; }, write: (p) => `${floatText(p[0])},${floatText(p[1])}`, name: 'SVGPoint' },
  transform: { read: transformsOf, write: transformText, name: 'SVGTransform' },
  matrix: { name: 'SVGMatrix' },
  string: { read: (t) => hTokens(t), write: (t) => t, name: null },
};
const lengthsOf = (t) => { const s = asciiTrim(t); if (s === '') return []; const l = s.split(/[ \t\n\r\f]*,[ \t\n\r\f]*|[ \t\n\r\f]+/).map(readLength); return l.includes(null) ? null : l; };

/** What an attribute says now: with `anim`, what its animations make of it. */
const svgAttr = (e, a) => (a === 'href' ? hAttr(e.id, 'href') ?? hAttrNs(e.id, XLINK, 'href') : hAttr(e.id, a));
const textNow = (h) => (h.anim ? h.e.smil?.get(h.a) : undefined) ?? svgAttr(h.e, h.a);
/** A "holder" ties the objects given to scripts to their attribute: `raws` are its values, `objs` the objects made so far. */
function holder(e, spec, anim) { return { e, a: spec.attr, spec, anim, kind: SVG_KINDS[spec.item], raws: null, objs: [], text: undefined }; }
/** The values follow the attribute ("synchronize"): objects stay at their places, those past the end are let go. */
function refresh(h) {
  const t = textNow(h);
  if (t === h.text && h.raws !== null) return h.raws;
  h.text = t;
  const { spec } = h;
  let raws;
  if (spec.list) raws = t === null ? [] : (spec.item === 'length' ? lengthsOf(t) : h.a === 'systemLanguage' ? t.split(',').map(asciiTrim) : h.kind.read(t)) ?? [];
  else { let r = t === null ? null : h.kind.read(h.a === 'orient' && /^[ \t\n\r\f]*auto/.test(t) ? '0' : t); if (r !== null && spec.positive && r.n < 0) r = null; if (r === null && t !== null && spec.item === 'length' && HOLDS_VAR.test(t)) r = { n: 0, u: 'var', t }; raws = [r ?? spec.initial]; }
  h.raws = raws;
  for (let i = 0; i < h.objs.length; i++) { const o = h.objs[i]; if (o !== undefined) { if (i < raws.length) o.raw = raws[i]; else o.h = null; } }
  if (h.objs.length > raws.length) h.objs.length = raws.length;
  return raws;
}
/** The attribute follows the values. */
function flush(h) {
  const sep = h.a === 'systemLanguage' ? ', ' : ' ', t = h.raws.map(h.kind.write).join(sep);
  h.text = t;
  // (A number that does not count is read again, as if the page had it.)
  if (h.spec.positive && h.raws[0].n < 0) h.raws = null;
  changeAttr(h.e, null, null, h.a, t);
}
const READ_ONLY = () => fail('NoModificationAllowedError', 'The value cannot be changed');
/** An object for scripts; `h` = its holder, null for one that stands alone. */
function valueObject(kind, raw, h = null, more = null) { svgTypes(); const o = oCreate(svgProto[SVG_KINDS[kind].name]); return brand(o, { self: null, value: kind, raw, h, e: null, mode: 'o', ...more }); }
function svgItem(h, i) {
  let s = h.objs[i];
  if (s === undefined) { const o = valueObject(h.spec.item, h.raws[i], h, { e: h.e, mode: h.spec.mode }); s = S(o); s.self = o; h.objs[i] = s; }
  return s.self;
}
/** The state of a value that a script reads, brought up to date. */
function value(o, kind) { const s = S(o); if (s.value !== kind) throw new TypeError('Illegal invocation'); if (s.h !== null) refresh(s.h); return s; }
function canChange(s) { if (s.h?.anim || s.fixed) READ_ONLY(); }
function changeValue(s, raw) {
  canChange(s);
  s.raw = raw;
  if (s.h !== null) { const i = s.h.objs.indexOf(s); if (i >= 0) { s.h.raws = s.h.raws.slice(); s.h.raws[i] = raw; flush(s.h); } }
  else s.changed?.(raw);
}

// ---- lengths in pixels

/** The size of the viewport that percentages of `e` are parts of. */
function viewportOf(e) {
  const v = svgAbove(e);
  if (v === null) {
    if (e.local === 'svg') { const up = hParent(e.id), r = up === null ? [] : hRects(up); if (r.length > 0) return [r[2], r[3]]; }
    return hViewport().slice(0, 2);
  }
  const b = viewBoxOf(v);
  return b !== null ? [b[2], b[3]] : svgSize(v);
}
const svgAbove = (e) => { for (let n = hParent(e.id); n !== null; n = hParent(n)) { const [ns, , local] = hName(n) ?? []; if (ns !== SVG) return null; if (local === 'svg') return S(wrap(n)); if (local === 'foreignObject') return null; } return null; };
/** The raw value of an attribute, animations included. */
function attrRaw(e, prop) {
  const h = (e.svgRead ??= oCreate(null))[prop] ??= holder(e, specOf(e, prop), true);
  return h.spec.list ? refresh(h) : refresh(h)[0];
}
const lengthAt = (e, prop) => inPixels(attrRaw(e, prop), e, specOf(e, prop).mode);
/** A length of the shape itself, which the style sheets may say too (SVG 2, 7); null = nobody says it. */
function saidLength(e, prop) {
  const css = SHAPE_STYLE_OF.has(e.local) && !(e.local === 'svg' || e.local === 'use') ? hStyle(e.id, prop) : null, l = css && css !== 'auto' ? readLength(css) : null;
  if (l !== null && !(l.n < 0 && SIZE_OF_SHAPE.has(prop))) return l;
  const t = e.smil?.get(prop) ?? hAttr(e.id, prop), r = t === null ? null : readLength(t);
  return r === null || (r.n < 0 && SIZE_OF_SHAPE.has(prop)) ? null : r;
}
const SIZE_OF_SHAPE = new Set(['r', 'rx', 'ry', 'width', 'height']);
const placedAt = (e, prop) => { const l = saidLength(e, prop); return l === null ? 0 : inPixels(l, e, specOf(e, prop).mode); };
function viewBoxOf(e) { const t = e.smil?.get('viewBox') ?? hAttr(e.id, 'viewBox'); return t === null ? null : SVG_KINDS.rect.read(t); }
/** How large the viewport is that an `<svg>` makes. */
function svgSize(e) {
  const outer = svgAbove(e) === null, out = [];
  for (const p of ['width', 'height']) {
    const css = outer ? /^([\d.]+)px$/.exec(hStyle(e.id, p) ?? '') : null, given = hAttr(e.id, p) !== null && readLength(hAttr(e.id, p)) !== null;
    if (css) { out.push(+css[1]); continue; }
    if (outer && (!given || attrRaw(e, p).u === '%')) { const r = hRects(e.id); if (r.length > 0) { out.push(r[p === 'width' ? 2 : 3]); continue; } }
    out.push(lengthAt(e, p));
  }
  return out;
}
const fontSizeOf = (id) => { const t = id === null ? null : hStyle(id, 'font-size'), n = /^([\d.]+)px$/.exec(t ?? ''); return n ? +n[1] : 16; };
const fontOf = (id) => { const v = (p, or) => { const x = hStyle(id, p); return x === null || x === '' ? or : x; }; return `${v('font-style', 'normal')} ${v('font-weight', '400')} ${fontSizeOf(id)}px ${v('font-family', 'sans-serif')}`; };
/** A letter of the font of an element, measured: [width, height above the line]. */
function letterOf(id, t) { const r = hCText(0, fontOf(id), t, 0, 0); if (!r) return [0, 0]; hCDrop(r[0]); return [r[1], -r[5]]; }
function unitInPixels(u, e, mode) {
  if (u === 'var') return 1;
  if (Object.hasOwn(PIXELS, u)) return PIXELS[u];
  if (u === '%') { if (e === null) return 1; const [w, h] = viewportOf(e); return (mode === 'w' ? w : mode === 'h' ? h : Math.sqrt((w * w + h * h) / 2)) / 100; }
  // (The containers around the element, else the window: CSS Conditional 5, 7.6.)
  if (/^cq/.test(u)) { const t = e !== null && connected(e) ? hInPx(e.id, `100${u}`, false) : null, n = parseFloat(t ?? ''); if (n - n === 0 && /px$/.test(t)) return n / 100; const [w, h] = hViewport(); return (u === 'cqw' || u === 'cqi' ? w : u === 'cqh' || u === 'cqb' ? h : u === 'cqmin' ? Math.min(w, h) : Math.max(w, h)) / 100; }
  if (/^[sld]?v/.test(u)) { const [w, h] = hViewport(), k = u.replace(/^[sld](?=v)/, ''); return (k === 'vw' || k === 'vi' ? w : k === 'vh' || k === 'vb' ? h : k === 'vmin' ? Math.min(w, h) : Math.max(w, h)) / 100; }
  const root = u[0] === 'r' && u.length > 2, on = e !== null && connected(e) && !root ? e.self : (e === null ? document : docState(e).self).documentElement;
  if (on === null) return 16 * (/ex$|ch$/.test(u) ? 0.5 : 1);
  const id = S(on).id, size = fontSizeOf(id);
  switch (root ? u.slice(1) : u) {
    case 'ex': return letterOf(id, 'x')[1] || size / 2;
    case 'ch': return letterOf(id, '0')[0] || size / 2;
    case 'cap': return letterOf(id, 'H')[1] || size * 0.7;
    case 'ic': return letterOf(id, '\u6c34')[0] || size;
    case 'lh': { const l = hStyle(id, 'line-height'), n = parseFloat(l ?? ''); if (n - n === 0) return /px$/.test(l) ? n : n * size; const r = hCText(0, fontOf(id), 'x', 0, 0); if (!r) return size * 1.2; hCDrop(r[0]); return r[2] + r[3]; }
    default: return size;
  }
}
const inPixels = ({ n, u }, e, mode) => n * unitInPixels(u, e, mode);

// ---- the classes

const SVG_WORDS = {
  units: 'userSpaceOnUse objectBoundingBox', spread: 'pad reflect repeat', adjust: 'spacing spacingAndGlyphs', method: 'align stretch', spacing: 'auto exact', side: 'left right', marker: 'userSpaceOnUse strokeWidth',
  orient: 'auto angle auto-start-reverse', blend: 'normal multiply screen darken lighten overlay color-dodge color-burn hard-light soft-light difference exclusion hue saturation color luminosity',
  colors: 'matrix saturate hueRotate luminanceToAlpha', composite: 'over in out atop xor arithmetic lighter', edge: 'duplicate wrap none', channel: 'R G B A', morph: 'erode dilate', turbulence: 'fractalNoise turbulence', stitch: 'stitch noStitch',
  transfer: 'identity table discrete linear gamma',
};
for (const k in SVG_WORDS) SVG_WORDS[k] = SVG_WORDS[k].split(' ');
/** A property: name = kind / first value @ attribute. Kinds: Lw Lh Lo a length (of the width, the height, the diagonal; + = never
 * negative), N number, I integer (0, 1 = the first or second of a pair), E… one of some words, B boolean, S string, T transforms,
 * A angle, R rectangle, P preserveAspectRatio; after "*", lists: n numbers, w h lengths. */
const SVG_BOX = 'x=Lw y=Lh width=Lw+ height=Lh+', SVG_FILTER = 'x=Lw/0% y=Lh/0% width=Lw+/100% height=Lh+/100% result=S', SVG_FIT = 'viewBox=R preserveAspectRatio=P', SVG_HREF = 'href=S';
const SVG_CLASSES = `
Graphics>::transform=T:
Geometry>Graphics::pathLength=N:
SVG>Graphics:svg:x=Lw y=Lh width=Lw+/100% height=Lh+/100% ${SVG_FIT}:
G>Graphics:g::
Defs>Graphics:defs::
Desc>:desc::
Metadata>:metadata::
Title>:title::
Symbol>Graphics:symbol:${SVG_FIT}:
Use>Graphics:use:${SVG_BOX} ${SVG_HREF}:
Switch>Graphics:switch::
Style>:style::
Script>:script:${SVG_HREF}:
View>:view:${SVG_FIT}:
Path>Geometry:path::
Rect>Geometry:rect:${SVG_BOX} rx=Lw+ ry=Lh+:
Circle>Geometry:circle:cx=Lw cy=Lh r=Lo+:
Ellipse>Geometry:ellipse:cx=Lw cy=Lh rx=Lw+ ry=Lh+:
Line>Geometry:line:x1=Lw y1=Lh x2=Lw y2=Lh:
Polyline>Geometry:polyline::
Polygon>Geometry:polygon::
TextContent>Graphics::textLength=Lw+ lengthAdjust=Eadjust/1:LENGTHADJUST_ UNKNOWN SPACING SPACINGANDGLYPHS
TextPositioning>TextContent::x=*w y=*h dx=*w dy=*h rotate=*n:
Text>TextPositioning:text::
TSpan>TextPositioning:tspan::
TextPath>TextContent:textPath:startOffset=Lo method=Emethod/1 spacing=Espacing/2 side=Eside/1 ${SVG_HREF}:TEXTPATH_METHODTYPE_ UNKNOWN ALIGN STRETCH,TEXTPATH_SPACINGTYPE_ UNKNOWN AUTO EXACT,TEXTPATH_SIDETYPE_ UNKNOWN LEFT RIGHT
Image>Graphics:image:${SVG_BOX} preserveAspectRatio=P ${SVG_HREF}:
ForeignObject>Graphics:foreignObject:${SVG_BOX}:
Marker>:marker:refX=Lw refY=Lh markerUnits=Emarker/2 markerWidth=Lw+/3 markerHeight=Lh+/3 orientType=Eorient/2@orient orientAngle=A@orient ${SVG_FIT}:SVG_MARKERUNITS_ UNKNOWN USERSPACEONUSE STROKEWIDTH,SVG_MARKER_ORIENT_ UNKNOWN AUTO ANGLE AUTO_START_REVERSE
Gradient>::gradientUnits=Eunits/2 gradientTransform=T spreadMethod=Espread/1 ${SVG_HREF}:SVG_SPREADMETHOD_ UNKNOWN PAD REFLECT REPEAT
LinearGradient>Gradient:linearGradient:x1=Lw/0% y1=Lh/0% x2=Lw/100% y2=Lh/0%:
RadialGradient>Gradient:radialGradient:cx=Lw/50% cy=Lh/50% r=Lo+/50% fx=Lw/50% fy=Lh/50% fr=Lo+/0%:
Stop>:stop:offset=N:
Pattern>:pattern:patternUnits=Eunits/2 patternContentUnits=Eunits/1 patternTransform=T ${SVG_BOX} ${SVG_FIT} ${SVG_HREF}:
ClipPath>:clipPath:clipPathUnits=Eunits/1 transform=T:
Mask>:mask:maskUnits=Eunits/2 maskContentUnits=Eunits/1 x=Lw/-10% y=Lh/-10% width=Lw+/120% height=Lh+/120%:
A>Graphics:a:target=S ${SVG_HREF}:
Filter>:filter:filterUnits=Eunits/2 primitiveUnits=Eunits/1 x=Lw/-10% y=Lh/-10% width=Lw+/120% height=Lh+/120%:
FEBlend>:feBlend:in1=S@in in2=S mode=Eblend/1 ${SVG_FILTER}:SVG_FEBLEND_MODE_ UNKNOWN NORMAL MULTIPLY SCREEN DARKEN LIGHTEN OVERLAY COLOR_DODGE COLOR_BURN HARD_LIGHT SOFT_LIGHT DIFFERENCE EXCLUSION HUE SATURATION COLOR LUMINOSITY
FEColorMatrix>:feColorMatrix:in1=S@in type=Ecolors/1 values=*n ${SVG_FILTER}:SVG_FECOLORMATRIX_TYPE_ UNKNOWN MATRIX SATURATE HUEROTATE LUMINANCETOALPHA
FEComponentTransfer>:feComponentTransfer:in1=S@in ${SVG_FILTER}:
ComponentTransferFunction>::type=Etransfer/1 tableValues=*n slope=N/1 intercept=N amplitude=N/1 exponent=N/1 offset=N:SVG_FECOMPONENTTRANSFER_TYPE_ UNKNOWN IDENTITY TABLE DISCRETE LINEAR GAMMA
FEFuncR>ComponentTransferFunction:feFuncR::
FEFuncG>ComponentTransferFunction:feFuncG::
FEFuncB>ComponentTransferFunction:feFuncB::
FEFuncA>ComponentTransferFunction:feFuncA::
FEComposite>:feComposite:in1=S@in in2=S operator=Ecomposite/1 k1=N k2=N k3=N k4=N ${SVG_FILTER}:SVG_FECOMPOSITE_OPERATOR_ UNKNOWN OVER IN OUT ATOP XOR ARITHMETIC LIGHTER
FEConvolveMatrix>:feConvolveMatrix:in1=S@in orderX=I0/3@order orderY=I1/3@order kernelMatrix=*n divisor=N/1 bias=N targetX=I targetY=I edgeMode=Eedge/1 kernelUnitLengthX=N0@kernelUnitLength kernelUnitLengthY=N1@kernelUnitLength preserveAlpha=B ${SVG_FILTER}:SVG_EDGEMODE_ UNKNOWN DUPLICATE WRAP NONE
FEDiffuseLighting>:feDiffuseLighting:in1=S@in surfaceScale=N/1 diffuseConstant=N/1 kernelUnitLengthX=N0@kernelUnitLength kernelUnitLengthY=N1@kernelUnitLength ${SVG_FILTER}:
FEDistantLight>:feDistantLight:azimuth=N elevation=N:
FEPointLight>:fePointLight:x=N y=N z=N:
FESpotLight>:feSpotLight:x=N y=N z=N pointsAtX=N pointsAtY=N pointsAtZ=N specularExponent=N/1 limitingConeAngle=N:
FEDisplacementMap>:feDisplacementMap:in1=S@in in2=S scale=N xChannelSelector=Echannel/4 yChannelSelector=Echannel/4 ${SVG_FILTER}:SVG_CHANNEL_ UNKNOWN R G B A
FEDropShadow>:feDropShadow:in1=S@in dx=N/2 dy=N/2 stdDeviationX=N0/2@stdDeviation stdDeviationY=N1/2@stdDeviation ${SVG_FILTER}:
FEFlood>:feFlood:${SVG_FILTER}:
FEGaussianBlur>:feGaussianBlur:in1=S@in stdDeviationX=N0@stdDeviation stdDeviationY=N1@stdDeviation edgeMode=Eedge/3 ${SVG_FILTER}:SVG_EDGEMODE_ UNKNOWN DUPLICATE WRAP NONE
FEImage>:feImage:preserveAspectRatio=P crossOrigin=S ${SVG_FILTER} ${SVG_HREF}:
FEMerge>:feMerge:${SVG_FILTER}:
FEMergeNode>:feMergeNode:in1=S@in:
FEMorphology>:feMorphology:in1=S@in operator=Emorph/1 radiusX=N0@radius radiusY=N1@radius ${SVG_FILTER}:SVG_MORPHOLOGY_OPERATOR_ UNKNOWN ERODE DILATE
FEOffset>:feOffset:in1=S@in dx=N dy=N ${SVG_FILTER}:
FESpecularLighting>:feSpecularLighting:in1=S@in surfaceScale=N/1 specularConstant=N/1 specularExponent=N/1 kernelUnitLengthX=N0@kernelUnitLength kernelUnitLengthY=N1@kernelUnitLength ${SVG_FILTER}:
FETile>:feTile:in1=S@in ${SVG_FILTER}:
FETurbulence>:feTurbulence:baseFrequencyX=N0@baseFrequency baseFrequencyY=N1@baseFrequency numOctaves=I/1 seed=N stitchTiles=Estitch/2 type=Eturbulence/2 ${SVG_FILTER}:SVG_TURBULENCE_TYPE_ UNKNOWN FRACTALNOISE TURBULENCE,SVG_STITCHTYPE_ UNKNOWN STITCH NOSTITCH
Animation>:::
Animate>Animation:animate::
Set>Animation:set::
AnimateMotion>Animation:animateMotion::
AnimateTransform>Animation:animateTransform::
MPath>:mpath:${SVG_HREF}:`;
/** Read once for all windows: class → its parent, tags, properties, constants; tag → class. */
function svgPlan() {
  if (X.svgPlan) return X.svgPlan;
  const classes = new Map(), tags = oCreate(null);
  for (const line of SVG_CLASSES.split('\n')) {
    if (line === '') continue;
    const [, short, parent, tag, props, constants] = /^(\w+)>(\w*):([^:]*):([^:]*):(.*)$/.exec(line), name = `SVG${short}Element`;
    const list = props === '' ? [] : props.split(' ').map(propSpec);
    classes.set(name, { name, parent: parent === '' ? null : `SVG${parent}Element`, props: list, constants });
    if (tag !== '') tags[tag] = name;
  }
  return (X.svgPlan = { classes, tags });
}
const ITEMS = { L: 'length', A: 'angle', R: 'rect', P: 'aspect', T: 'transform', '*n': 'number', '*w': 'length', '*h': 'length' };
function propSpec(text) {
  const [, prop, how, initial, attr] = /^(\w+)=([^/@]+)(?:\/([^@]+))?(?:@(.+))?$/.exec(text), kind = how[0] === '*' ? how : how[0];
  const spec = { prop, attr: attr ?? prop, kind, item: ITEMS[kind] ?? null, list: kind[0] === '*' || kind === 'T', mode: kind[0] === '*' ? kind[1] : how[1], positive: how.endsWith('+'), part: +(how[1] ?? 0), words: kind === 'E' ? SVG_WORDS[how.slice(1)] : null, initial: null };
  if (kind === 'L') spec.initial = readLength(initial ?? '0');
  else if (kind === 'A') spec.initial = { n: 0, u: '' };
  else if (kind === 'R') spec.initial = [0, 0, 0, 0];
  else if (kind === 'P') spec.initial = [6, 1];
  else if (kind === 'S') spec.initial = '';
  else if (kind === 'B') spec.initial = false;
  else spec.initial = +(initial ?? 0);
  return spec;
}
const POINTS = { prop: 'points', attr: 'points', item: 'point', list: true, mode: 'o' }, TESTS = [{ prop: 'requiredExtensions', attr: 'requiredExtensions', item: 'string', list: true }, { prop: 'systemLanguage', attr: 'systemLanguage', item: 'string', list: true }];
function specOf(e, prop) {
  if (prop === 'points') return POINTS;
  const { classes, tags } = svgPlan();
  for (let c = classes.get(tags[e.local]); c; c = classes.get(c.parent)) { const p = c.props.find((x) => x.prop === prop); if (p) return p; }
  return null;
}

/** An `SVGAnimated…` object of an element, always the same one. */
function animatedObject(e, spec) {
  const all = (e.svgValues ??= oCreate(null));
  return (all[spec.prop] ??= (() => {
    svgTypes();
    const name = { L: 'Length', A: 'Angle', R: 'Rect', P: 'PreserveAspectRatio', T: 'TransformList', '*n': 'NumberList', '*w': 'LengthList', '*h': 'LengthList', N: 'Number', I: 'Integer', E: 'Enumeration', B: 'Boolean', S: 'String' }[spec.kind];
    return brand(oCreate(svgProto[`SVGAnimated${name}`]), { animated: name, e, spec, base: spec.item ? holder(e, spec, false) : null, anim: spec.item ? holder(e, spec, true) : null, lists: [null, null] });
  })());
}
const listObject = (h) => { svgTypes(); return makeList(svgProto[{ number: 'SVGNumberList', length: 'SVGLengthList', point: 'SVGPointList', transform: 'SVGTransformList', string: 'SVGStringList' }[h.spec.item]], svgListHandler, { holder: h }); };
/** The value of a simple property: a number, a word's number, a text. */
function simpleValue(e, spec, anim) {
  const t = (anim ? e.smil?.get(spec.attr) : undefined) ?? svgAttr(e, spec.attr);
  if (spec.kind === 'S') return t ?? '';
  if (t === null) return spec.initial;
  if (spec.kind === 'B') return asciiTrim(t) === 'true';
  if (spec.attr === 'orient') { const a = asciiTrim(t); return a === 'auto' ? 1 : a === 'auto-start-reverse' ? 3 : 2; }
  if (spec.kind === 'E') { const i = spec.words.indexOf(asciiTrim(t)); return i < 0 ? spec.initial : i + 1; }
  if (spec.prop === 'offset' && e.local === 'stop') { const m = oneLength.exec(t); return m === null || (m[2] ?? '%') !== '%' ? spec.initial : Math.fround(m[2] ? +m[1] / 100 : +m[1]); }
  const m = (spec.attr === spec.prop ? oneNumber : twoNumbers).exec(t);
  if (m === null) return spec.initial;
  const n = +(spec.part === 1 ? m[2] ?? m[1] : m[1]);
  return spec.kind === 'I' ? (Number.isInteger(n) ? n | 0 : spec.initial) : Math.fround(n);
}
function setSimple(e, spec, v) {
  let t;
  switch (spec.kind) {
    case 'S': t = str(v); if (spec.attr === 'href' && hAttr(e.id, 'href') === null && hAttrNs(e.id, XLINK, 'href') !== null) { changeAttr(e, XLINK, 'xlink', 'href', t); return; } break;
    case 'B': t = v ? 'true' : 'false'; break;
    case 'E': { const n = uint16(v); if (n < 1 || n > spec.words.length) throw new TypeError(`${n} is not one of the values`); t = spec.attr === 'orient' && n === 2 ? '0' : spec.words[n - 1]; break; }
    default: {
      const n = spec.kind === 'I' ? int32(v) : float(v);
      if (spec.attr === spec.prop) t = floatText(n);
      else { const other = simpleValue(e, { ...spec, part: 1 - spec.part }, false); t = (spec.part === 0 ? [n, other] : [other, n]).map(floatText).join(', '); }
    }
  }
  changeAttr(e, null, null, spec.attr, t);
}

const svgProto = oCreate(null);
let svgTypesMade = false;
const svgBuilt = oCreate(null), svgAfter = oCreate(null);
/** Runs `fn(C)` once the class named `name` is made: at once if it is, otherwise when a script first needs it. */
function svgLater(name, fn) { const C = svgBuilt[name]; if (C !== undefined) fn(C); else (svgAfter[name] ??= []).push(fn); }
/** The class of an SVG element by its name; with `name` = `SVGElement`, the base of all. */
function svgClass(name) {
  if (name === 'SVGElement') return SVGElement;
  const done = svgBuilt[name];
  if (done !== undefined) return done;
  const plan = svgPlan().classes.get(name), Parent = plan.parent === null ? SVGElement : svgClass(plan.parent);
  const C = { [name]: class extends Parent {} }[name];
  svgBuilt[name] = C;
  for (const spec of plan.props) newRealm.mix(C.prototype, { get [spec.prop]() { return animatedObject(E(this), spec); } });
  if (Object.hasOwn(SVG_MEMBERS, name)) newRealm.mix(C.prototype, SVG_MEMBERS[name]());
  svgReflect[name]?.(C);
  const constants = {};
  if (plan.constants !== '') for (const group of plan.constants.split(',')) { const [prefix, ...words] = group.split(' '); words.forEach((w, i) => { constants[prefix + w] = i; }); }
  idl(C, { name, constants: plan.constants === '' ? undefined : constants });
  for (const fn of svgAfter[name] ?? []) fn(C);
  return C;
}
const svgElementClass = (local) => { const name = svgPlan().tags[local]; return name === undefined ? SVGElement : svgClass(name); };
// (Only the names: the plan itself is read when the first SVG element or class is asked for.)
for (const line of SVG_CLASSES.split('\n')) { const end = line.indexOf('>'); if (end > 0) { const name = `SVG${line.slice(0, end)}Element`; lazy(name, () => svgClass(name)); } }
lazy('SVGNumber SVGLength SVGAngle SVGRect SVGPoint SVGMatrix SVGTransform SVGPreserveAspectRatio SVGNumberList SVGLengthList SVGPointList SVGTransformList SVGStringList SVGUnitTypes SVGAnimatedBoolean SVGAnimatedEnumeration SVGAnimatedInteger SVGAnimatedNumber SVGAnimatedString SVGAnimatedLength SVGAnimatedAngle SVGAnimatedRect SVGAnimatedPreserveAspectRatio SVGAnimatedNumberList SVGAnimatedLengthList SVGAnimatedTransformList', () => svgTypes());

const svgHolders = (s) => refresh(s.holder);
const svgListHandler = listHandler({
  at: (s, i) => { const raws = svgHolders(s); return i >= raws.length ? undefined : s.holder.spec.item === 'string' ? raws[i] : svgItem(s.holder, i); },
  items: (s) => svgHolders(s).map((r, i) => (s.holder.spec.item === 'string' ? r : svgItem(s.holder, i))), size: (s) => svgHolders(s).length,
});
{
  const { set, defineProperty } = svgListHandler, place = (k) => (typeof k === 'string' && /^(?:0|[1-9]\d*)$/.test(k) ? +k : -1);
  svgListHandler.set = (t, k, v, r) => { const i = place(k); if (i < 0) return set(t, k, v, r); const s = S(t), n = svgHolders(s).length; if (i === n) putItem(s, n, v, 0); else putItem(s, i, v, 1); return true; };
  svgListHandler.defineProperty = (t, k, d) => { const i = place(k); if (i < 0) return defineProperty(t, k, d); putItem(S(t), i, d.value, 1); return true; };
}
/** Puts a value in a list in the place of `drop` others; gives back what is there now. */
function putItem(s, i, v, drop) {
  const h = s.holder, { item } = h.spec;
  if (item === 'string') v = str(v);
  else if (v === null || typeof v !== 'object' || !branded(v) || S(v).value !== item) throw new TypeError(`The value is not an ${SVG_KINDS[item].name}`);
  if (h.anim) READ_ONLY();
  const raws = refresh(h);
  if (i > raws.length || (drop > 0 && i >= raws.length)) fail('IndexSizeError', 'There is no such place in the list');
  let o = v, raw = v;
  if (item !== 'string') {
    let x = S(v);
    // A value that is already somewhere is copied.
    if (x.h !== null || x.fixed || x.of || x.changed) { o = valueObject(item, value(v, item).raw); x = S(o); }
    x.h = h; x.e = h.e; x.mode = h.spec.mode; x.self = o; raw = x.raw;
    // (The places of the others, also of those that nobody has asked for yet.)
    for (let k = h.objs.length; k < raws.length; k++) h.objs[k] = undefined;
    for (const old of h.objs.splice(i, drop, x)) if (old) old.h = null;
  }
  h.raws = raws.slice();
  h.raws.splice(i, drop, raw);
  flush(h);
  return o;
}
function clearList(s) {
  const h = s.holder;
  if (h.anim) READ_ONLY();
  refresh(h);
  for (const o of h.objs) if (o) o.h = null;
  h.objs = []; h.raws = [];
  if (h.text !== null) flush(h);
}

function svgTypes() {
  if (svgTypesMade) return;
  svgTypesMade = true;
  const put = (C, constants) => { svgProto[C.name] = C.prototype; idl(C, { constants }); };
  const codes = (prefix, words, from = 0) => { const o = {}; words.split(' ').forEach((w, i) => { o[prefix + w] = i + from; }); return o; };
  class SVGNumber { constructor() { illegal(); } get value() { return value(this, 'number').raw; } set value(v) { const s = value(this, 'number'), n = float(v); changeValue(s, n); } }
  put(SVGNumber);
  class SVGLength {
    constructor() { illegal(); }
    get unitType() { return lengthType(value(this, 'length').raw.u); }
    get value() { const s = value(this, 'length'); return asFloat(inPixels(s.raw, s.e, s.mode)); }
    set value(v) { const s = value(this, 'length'), n = float(v), { u } = s.raw; canChange(s); const k = u === 'var' || /^cq/.test(u) ? 0 : unitInPixels(u, s.e, s.mode); if (k === 0) { changeValue(s, { n, u: '' }); return; } changeValue(s, { n: asFloat(n / k), u }); }
    get valueInSpecifiedUnits() { return value(this, 'length').raw.n; }
    set valueInSpecifiedUnits(v) { const s = value(this, 'length'), n = float(v); changeValue(s, { n, u: s.raw.u }); }
    get valueAsString() { return lengthText(value(this, 'length').raw); }
    set valueAsString(v) { const s = value(this, 'length'), t = str(v); canChange(s); const r = readLength(t); if (r === null) fail('SyntaxError', `'${t}' is not a length`); changeValue(s, r); }
    newValueSpecifiedUnits(unitType, v) {
      if (arguments.length < 2) few(2, arguments.length);
      const s = value(this, 'length'), t = uint16(unitType), n = float(v);
      canChange(s);
      if (t < 1 || t > 10) fail('NotSupportedError', 'There is no such unit');
      changeValue(s, { n, u: LENGTH_UNITS[t] });
    }
    convertToSpecifiedUnits(unitType) {
      if (arguments.length < 1) few(1, arguments.length);
      const s = value(this, 'length'), t = uint16(unitType);
      canChange(s);
      if (t < 1 || t > 10) fail('NotSupportedError', 'There is no such unit');
      const u = LENGTH_UNITS[t], from = unitInPixels(s.raw.u, s.e, s.mode), to = unitInPixels(u, s.e, s.mode);
      if (to === 0) fail('NotSupportedError', 'The length cannot be said in this unit');
      changeValue(s, { n: asFloat(s.raw.n * from / to), u });
    }
  }
  put(SVGLength, codes('SVG_LENGTHTYPE_', 'UNKNOWN NUMBER PERCENTAGE EMS EXS PX CM MM IN PT PC'));
  class SVGAngle {
    constructor() { illegal(); }
    get unitType() { return angleType(value(this, 'angle').raw.u); }
    get value() { const { n, u } = value(this, 'angle').raw; return asFloat(n * ANGLES[u]); }
    set value(v) { const s = value(this, 'angle'), n = float(v), { u } = s.raw; changeValue(s, { n: asFloat(n / ANGLES[u]), u }); }
    get valueInSpecifiedUnits() { return value(this, 'angle').raw.n; }
    set valueInSpecifiedUnits(v) { const s = value(this, 'angle'), n = float(v); changeValue(s, { n, u: s.raw.u }); }
    get valueAsString() { const { n, u } = value(this, 'angle').raw; return floatText(n) + u; }
    set valueAsString(v) { const s = value(this, 'angle'), t = str(v); canChange(s); const r = angleOf(t); if (r === null) fail('SyntaxError', `'${t}' is not an angle`); changeValue(s, r); }
    newValueSpecifiedUnits(unitType, v) {
      if (arguments.length < 2) few(2, arguments.length);
      const s = value(this, 'angle'), t = uint16(unitType), n = float(v);
      canChange(s);
      if (t < 1 || t > 4) fail('NotSupportedError', 'There is no such unit');
      changeValue(s, { n, u: ANGLE_UNITS[t] });
    }
    convertToSpecifiedUnits(unitType) {
      if (arguments.length < 1) few(1, arguments.length);
      const s = value(this, 'angle'), t = uint16(unitType);
      canChange(s);
      if (t < 1 || t > 4) fail('NotSupportedError', 'There is no such unit');
      const u = ANGLE_UNITS[t];
      changeValue(s, { n: asFloat(s.raw.n * ANGLES[s.raw.u] / ANGLES[u]), u });
    }
  }
  put(SVGAngle, codes('SVG_ANGLETYPE_', 'UNKNOWN UNSPECIFIED DEG RAD GRAD'));
  /** Properties that are numbers of `raw`, an array. */
  const parts = (C, kind, names, conv = float) => { names.split(' ').forEach((n, i) => newRealm.mix(C.prototype, { get [n]() { return value(this, kind).raw[i]; }, set [n](v) { const s = value(this, kind), x = conv(v, i), r = s.raw.slice(); r[i] = x; changeValue(s, r); } })); };
  class SVGRect { constructor() { illegal(); } }
  parts(SVGRect, 'rect', 'x y width height');
  put(SVGRect);
  class SVGPoint { constructor() { illegal(); } matrixTransform(m = undefined) { const s = value(this, 'point'); return valueObject('point', throughFlat(flatMatrix(m), ...s.raw).map(Math.fround)); } }
  parts(SVGPoint, 'point', 'x y');
  put(SVGPoint);
  class SVGPreserveAspectRatio { constructor() { illegal(); } }
  parts(SVGPreserveAspectRatio, 'aspect', 'align meetOrSlice', (v, i) => { const n = uint16(v); if (n < 1 || n > (i === 0 ? 10 : 2)) throw new TypeError('There is no such value'); return n; });
  put(SVGPreserveAspectRatio, { ...codes('SVG_PRESERVEASPECTRATIO_', 'UNKNOWN NONE XMINYMIN XMIDYMIN XMAXYMIN XMINYMID XMIDYMID XMAXYMID XMINYMAX XMIDYMAX XMAXYMAX'), ...codes('SVG_MEETORSLICE_', 'UNKNOWN MEET SLICE') });
  class SVGMatrix {
    constructor() { illegal(); }
    multiply(m = undefined) { const s = matrixState(this); return newMatrix(mulMatrix(s.raw, flatMatrix(m))); }
    inverse() { const m = flipMatrix(matrixState(this).raw); if (m === null) fail('InvalidStateError', 'The matrix cannot be turned back'); return newMatrix(m); }
    translate(x, y) { if (arguments.length < 2) few(2, arguments.length); return newMatrix(mulMatrix(matrixState(this).raw, [1, 0, 0, 1, float(x), float(y)])); }
    scale(k) { if (arguments.length < 1) few(1, arguments.length); k = float(k); return newMatrix(mulMatrix(matrixState(this).raw, [k, 0, 0, k, 0, 0])); }
    scaleNonUniform(x, y) { if (arguments.length < 2) few(2, arguments.length); return newMatrix(mulMatrix(matrixState(this).raw, [float(x), 0, 0, float(y), 0, 0])); }
    rotate(a) { if (arguments.length < 1) few(1, arguments.length); return newMatrix(mulMatrix(matrixState(this).raw, turnMatrix(float(a)))); }
    rotateFromVector(x, y) { if (arguments.length < 2) few(2, arguments.length); x = float(x); y = float(y); if (x === 0 || y === 0) fail('InvalidAccessError', 'The numbers cannot be 0'); return newMatrix(mulMatrix(matrixState(this).raw, turnMatrix(Math.atan2(y, x) * 180 / Math.PI))); }
    flipX() { return newMatrix(mulMatrix(matrixState(this).raw, [-1, 0, 0, 1, 0, 0])); }
    flipY() { return newMatrix(mulMatrix(matrixState(this).raw, [1, 0, 0, -1, 0, 0])); }
    skewX(a) { if (arguments.length < 1) few(1, arguments.length); return newMatrix(mulMatrix(matrixState(this).raw, [1, 0, Math.tan(float(a) * Math.PI / 180), 1, 0, 0])); }
    skewY(a) { if (arguments.length < 1) few(1, arguments.length); return newMatrix(mulMatrix(matrixState(this).raw, [1, Math.tan(float(a) * Math.PI / 180), 0, 1, 0, 0])); }
  }
  'a b c d e f'.split(' ').forEach((n, i) => newRealm.mix(SVGMatrix.prototype, { get [n]() { return matrixState(this).raw[i]; }, set [n](v) { const s = matrixState(this), x = +v, m = s.raw.slice(); if (x - x !== 0) throw new TypeError('The number is not finite'); m[i] = x; if (s.of) changeValue(s.of, transformRaw(1, m)); else s.raw = m; } }));
  put(SVGMatrix);
  class SVGTransform {
    constructor() { illegal(); }
    get type() { return value(this, 'transform').raw.t; }
    get matrix() { const s = value(this, 'transform'); if (!s.matrixObject) s.matrixObject = valueObject('matrix', s.raw.m, null, { of: s }); return s.matrixObject; }
    get angle() { const { t, a } = value(this, 'transform').raw; return t >= 4 ? a[0] : 0; }
    setMatrix(m = undefined) { const s = value(this, 'transform'), n = flatMatrix(m); changeValue(s, transformRaw(1, n)); }
    setTranslate(x, y) { if (arguments.length < 2) few(2, arguments.length); changeValue(value(this, 'transform'), transformRaw(2, [float(x), float(y)])); }
    setScale(x, y) { if (arguments.length < 2) few(2, arguments.length); changeValue(value(this, 'transform'), transformRaw(3, [float(x), float(y)])); }
    setRotate(a, x, y) { if (arguments.length < 3) few(3, arguments.length); a = float(a); x = float(x); y = float(y); changeValue(value(this, 'transform'), transformRaw(4, x === 0 && y === 0 ? [a] : [a, x, y])); }
    setSkewX(a) { if (arguments.length < 1) few(1, arguments.length); changeValue(value(this, 'transform'), transformRaw(5, [float(a)])); }
    setSkewY(a) { if (arguments.length < 1) few(1, arguments.length); changeValue(value(this, 'transform'), transformRaw(6, [float(a)])); }
  }
  put(SVGTransform, codes('SVG_TRANSFORM_', 'UNKNOWN MATRIX TRANSLATE SCALE ROTATE SKEWX SKEWY'));
  const L = (o, item) => { const s = S(o); if (s.holder?.spec.item !== item) throw new TypeError('Illegal invocation'); return s; };
  for (const [name, item] of [['SVGNumberList', 'number'], ['SVGLengthList', 'length'], ['SVGPointList', 'point'], ['SVGTransformList', 'transform'], ['SVGStringList', 'string']]) {
    const C = { [name]: class { constructor() { illegal(); } } }[name];
    newRealm.mix(C.prototype, {
      get length() { return svgHolders(L(this, item)).length; },
      get numberOfItems() { return svgHolders(L(this, item)).length; },
      clear() { clearList(L(this, item)); },
      initialize(newItem) { if (arguments.length < 1) few(1, arguments.length); const s = L(this, item); checkItem(s, newItem); clearList(s); return putItem(s, 0, newItem, 0); },
      getItem(index) { if (arguments.length < 1) few(1, arguments.length); const s = L(this, item), i = index >>> 0, raws = svgHolders(s); if (i >= raws.length) fail('IndexSizeError', 'There is no such place in the list'); return item === 'string' ? raws[i] : svgItem(s.holder, i); },
      insertItemBefore(newItem, index) { if (arguments.length < 2) few(2, arguments.length); const s = L(this, item), i = index >>> 0; return putItem(s, Math.min(i, svgHolders(s).length), newItem, 0); },
      replaceItem(newItem, index) { if (arguments.length < 2) few(2, arguments.length); return putItem(L(this, item), index >>> 0, newItem, 1); },
      removeItem(index) {
        if (arguments.length < 1) few(1, arguments.length);
        const s = L(this, item), h = s.holder, i = index >>> 0;
        if (h.anim) READ_ONLY();
        const raws = refresh(h);
        if (i >= raws.length) fail('IndexSizeError', 'There is no such place in the list');
        const out = item === 'string' ? raws[i] : svgItem(h, i);
        if (item !== 'string') S(out).h = null;
        h.objs.splice(i, 1); h.raws = raws.slice(); h.raws.splice(i, 1);
        flush(h);
        return out;
      },
      appendItem(newItem) { if (arguments.length < 1) few(1, arguments.length); const s = L(this, item); return putItem(s, svgHolders(s).length, newItem, 0); },
    });
    if (item === 'transform') newRealm.mix(C.prototype, {
      createSVGTransformFromMatrix(m = undefined) { S(this); return valueObject('transform', transformRaw(1, flatMatrix(m))); },
      consolidate() { const s = L(this, item), h = s.holder; if (h.anim) READ_ONLY(); const raws = refresh(h); if (raws.length === 0) return null; const t = valueObject('transform', transformRaw(1, raws.reduce((m, r) => mulMatrix(m, r.m), SAME_MATRIX))); clearList(s); return putItem(s, 0, t, 0); },
    });
    put(C);
    oDefine(C.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
  }
  const checkItem = (s, v) => { const { item } = s.holder.spec; if (item !== 'string' && (v === null || typeof v !== 'object' || !branded(v) || S(v).value !== item)) throw new TypeError(`The value is not an ${SVG_KINDS[item].name}`); };
  const An = (o, name) => { const s = S(o); if (s.animated !== name) throw new TypeError('Illegal invocation'); return s; };
  for (const name of ['Boolean', 'Enumeration', 'Integer', 'Number', 'String']) {
    const C = { [`SVGAnimated${name}`]: class { constructor() { illegal(); } } }[`SVGAnimated${name}`];
    newRealm.mix(C.prototype, { get baseVal() { const s = An(this, name); return simpleValue(s.e, s.spec, false); }, set baseVal(v) { const s = An(this, name); setSimple(s.e, s.spec, v); }, get animVal() { const s = An(this, name); return simpleValue(s.e, s.spec, true); } });
    put(C);
  }
  for (const name of ['Length', 'Angle', 'Rect', 'PreserveAspectRatio']) {
    const C = { [`SVGAnimated${name}`]: class { constructor() { illegal(); } } }[`SVGAnimated${name}`];
    const give = (h) => { refresh(h); return svgItem(h, 0); };
    newRealm.mix(C.prototype, { get baseVal() { return give(An(this, name).base); }, get animVal() { return give(An(this, name).anim); } });
    put(C);
  }
  for (const name of ['NumberList', 'LengthList', 'TransformList']) {
    const C = { [`SVGAnimated${name}`]: class { constructor() { illegal(); } } }[`SVGAnimated${name}`];
    newRealm.mix(C.prototype, { get baseVal() { const s = An(this, name); return (s.lists[0] ??= listObject(s.base)); }, get animVal() { const s = An(this, name); return (s.lists[1] ??= listObject(s.anim)); } });
    put(C);
  }
  class SVGUnitTypes { constructor() { illegal(); } }
  put(SVGUnitTypes, codes('SVG_UNIT_TYPE_', 'UNKNOWN USERSPACEONUSE OBJECTBOUNDINGBOX'));
}
/** (The matrix of a transform follows it.) */
function matrixState(o) { const s = S(o); if (s.value !== 'matrix') throw new TypeError('Illegal invocation'); if (s.of) { if (s.of.h !== null) refresh(s.of.h); s.raw = s.of.raw.m; } return s; }
const newMatrix = (m) => valueObject('matrix', m);
/** DOMMatrix2DInit → six numbers */
function flatMatrix(v) {
  if (v !== null && typeof v === 'object' && branded(v) && S(v).value === 'matrix') return matrixState(v).raw.slice();
  const d = dict(v), out = SAME_MATRIX.slice();
  [['a', 'm11'], ['b', 'm12'], ['c', 'm21'], ['d', 'm22'], ['e', 'm41'], ['f', 'm42']].forEach(([short, long], i) => {
    const x = d[short], y = d[long];
    if (x !== undefined && y !== undefined && +x !== +y && !(+x !== +x && +y !== +y)) throw new TypeError(`${short} and ${long} are not the same`);
    const n = y ?? x;
    if (n !== undefined) out[i] = +n;
  });
  return out;
}

// ---- the shape of an element

const n4 = (n) => `${+n}`;
/** The path that a shape draws, in its own units; '' = nothing. */
function shapePath(e) {
  const L = (p) => (e.local === 'line' ? lengthAt : placedAt)(e, p), given = (p) => saidLength(e, p) !== null;
  switch (e.local) {
    case 'path': return e.smil?.get('d') ?? cssPath(e) ?? hAttr(e.id, 'd') ?? '';
    case 'line': return `M${n4(L('x1'))} ${n4(L('y1'))}L${n4(L('x2'))} ${n4(L('y2'))}`;
    case 'polyline': case 'polygon': { const p = attrRaw(e, 'points'); return p.length === 0 ? '' : `M${p.map(([x, y]) => `${x} ${y}`).join('L')}${e.local === 'polygon' ? 'Z' : ''}`; }
    case 'circle': { const r = L('r'), x = L('cx'), y = L('cy'); return r > 0 ? `M${n4(x + r)} ${n4(y)}A${r} ${r} 0 0 1 ${n4(x)} ${n4(y + r)}A${r} ${r} 0 0 1 ${n4(x - r)} ${n4(y)}A${r} ${r} 0 0 1 ${n4(x)} ${n4(y - r)}A${r} ${r} 0 0 1 ${n4(x + r)} ${n4(y)}Z` : ''; }
    case 'ellipse': { let rx = L('rx'), ry = L('ry'); const x = L('cx'), y = L('cy'); if (!given('rx')) rx = ry; else if (!given('ry')) ry = rx; return rx > 0 && ry > 0 ? `M${n4(x + rx)} ${n4(y)}A${rx} ${ry} 0 0 1 ${n4(x)} ${n4(y + ry)}A${rx} ${ry} 0 0 1 ${n4(x - rx)} ${n4(y)}A${rx} ${ry} 0 0 1 ${n4(x)} ${n4(y - ry)}A${rx} ${ry} 0 0 1 ${n4(x + rx)} ${n4(y)}Z` : ''; }
    case 'rect': {
      const x = L('x'), y = L('y'), w = L('width'), h = L('height');
      if (!(w > 0 && h > 0)) return '';
      let rx = L('rx'), ry = L('ry');
      if (!given('rx')) rx = ry; else if (!given('ry')) ry = rx;
      rx = Math.min(rx, w / 2); ry = Math.min(ry, h / 2);
      if (!(rx > 0 && ry > 0)) return `M${n4(x)} ${n4(y)}H${n4(x + w)}V${n4(y + h)}H${n4(x)}Z`;
      const a = `A${rx} ${ry} 0 0 1 `;
      return `M${n4(x + rx)} ${n4(y)}H${n4(x + w - rx)}${a}${n4(x + w)} ${n4(y + ry)}V${n4(y + h - ry)}${a}${n4(x + w - rx)} ${n4(y + h)}H${n4(x + rx)}${a}${n4(x)} ${n4(y + h - ry)}V${n4(y + ry)}${a}${n4(x + rx)} ${n4(y)}Z`;
    }
    default: return '';
  }
}
const cssPath = (e) => /^path\((?:[a-z]+\s*,\s*)?(["'])(.*)\1\)$/s.exec(hStyle(e.id, 'd') ?? '')?.[2] ?? null;
const svgDisplay = (e) => (hAttr(e.id, 'display') ?? '').trim() === 'none' || hStyle(e.id, 'display') === 'none' || ((hAttr(e.id, 'systemLanguage') ?? hAttr(e.id, 'requiredExtensions')) !== null && !testPasses(e));
/** The box of an element in its own units, seen through `m`: [left, top, right, bottom]; null = there is none. `how` = what of it
 * counts (SVGBoundingBoxOptions). */
const FILL_BOX = { fill: true, stroke: false, markers: false, clipped: false };
function svgBoxOf(e, m = SAME_MATRIX, how = FILL_BOX, depth = 0) {
  if (depth > 200 || (depth === 0 && svgDisplay(e) && connected(e))) return null;
  let b = null;
  switch (e.local) {
    case 'path': case 'line': case 'polyline': case 'polygon': case 'rect': case 'circle': case 'ellipse': {
      const d = shapePath(e);
      if (d === '') break;
      if (how.fill) b = hTrace(d, 2, ...m);
      if (how.stroke && paintOf(e, 'stroke', 'none') !== 'none') b = boxUnion(b, hTrace(d, 5, ...strokeOf(e), ...m));
      if (how.markers) b = markersBox(e, m, how, depth, b);
      break;
    }
    case 'image': case 'foreignObject': { if (!how.fill) break; const x = placedAt(e, 'x'), y = placedAt(e, 'y'), [w, h] = e.local === 'image' ? imageSize(e) : [placedAt(e, 'width'), placedAt(e, 'height')]; if (w > 0 && h > 0) b = hTrace(`M${n4(x)} ${n4(y)}h${n4(w)}v${n4(h)}h${n4(-w)}Z`, 2, ...m); break; }
    case 'text': case 'tspan': case 'textPath': b = textBox(e, m); if (b !== null && how.stroke && paintOf(e, 'stroke', 'none') !== 'none') { const w = widthOfStroke(e) / 2; b = [b[0] - w, b[1] - w, b[2] + w, b[3] + w]; } break;
    case 'use': {
      const t = useTarget(e);
      if (t === null) break;
      const at = mulMatrix(m, [1, 0, 0, 1, lengthAt(e, 'x'), lengthAt(e, 'y')]), size = (p, i) => (hAttr(e.id, p) === null ? viewportOf(e)[i] : lengthAt(e, p));
      b = throughUse(e, t, () => t.local === 'symbol' || t.local === 'svg' ? boxInside(t, mulMatrix(at, viewBoxMatrix(t, [size('width', 0), size('height', 1)])), how, depth + 1) : svgBoxOf(t, mulMatrix(at, transformOf(t)), how, depth + 1));
      break;
    }
    default: if (depth === 0 && !DRAWN.has(e.local)) return null; b = boxInside(e, m, how, depth);
  }
  if (how.clipped && b !== null) b = clippedBox(e, m, b, depth);
  return b;
}
const boxUnion = (a, b) => (a === null ? b : b === null ? a : [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])]);
/** One side of an `<image>`: `width: auto` in a style sheet lets the file say it. */
function imageSide(e, p) { const own = hAttr(e.id, 'style') !== null || e.style ? styleMap(S(e.self.style)).get(p)?.[0] : undefined; if (own && lower(own) === 'auto') return null; const l = saidLength(e, p); return l === null ? null : inPixels(l, e, specOf(e, p).mode); }
/** How an `<image>` is when its size is not said: as its file. */
function imageSize(e) {
  const given = ['width', 'height'].map((p) => imageSide(e, p)), own = e.image ? [e.image.w, e.image.h] : [0, 0];
  if (given[0] === null && given[1] === null) return own;
  if (given[0] === null) return [own[1] > 0 ? own[0] * given[1] / own[1] : 0, given[1]];
  return [given[0], given[1] ?? (own[0] > 0 ? own[1] * given[0] / own[0] : 0)];
}
const DRAWN = new Set(['path', 'line', 'polyline', 'polygon', 'rect', 'image', 'foreignObject', 'circle', 'ellipse', 'text', 'use', 'g', 'a', 'svg', 'switch', 'tspan', 'textPath']);
function boxInside(e, m, how, depth) {
  let b = null;
  for (const id of hChildren(e.id)) {
    const [ns, , local] = hName(id) ?? [];
    if (ns !== SVG || !DRAWN.has(local)) continue;
    const c = S(wrap(id));
    if (svgDisplay(c) && !(e.local === 'switch' && !testPasses(c))) { if (e.local === 'switch') break; continue; }
    if (e.local === 'switch' && !testPasses(c)) continue;
    let n = mulMatrix(m, transformOf(c));
    if (local === 'svg') { const s = svgSize(c); if (!(s[0] > 0 && s[1] > 0)) continue; n = mulMatrix(mulMatrix(n, [1, 0, 0, 1, lengthAt(c, 'x'), lengthAt(c, 'y')]), viewBoxMatrix(c, s)); }
    b = boxUnion(b, svgBoxOf(c, n, how, depth + 1));
    if (e.local === 'switch') break;
  }
  return b;
}
const widthOfStroke = (e) => { const l = readLength(paintOf(e, 'stroke-width', '1')); return l === null ? 1 : inPixels(l, e, 'o'); };
/** Width, ends, corners, sharpest corner, where the dashes begin, how many they are, the dashes. */
function strokeOf(e) {
  const px = (n, or) => { const l = readLength(paintOf(e, n, or)); return l === null ? 0 : inPixels(l, e, 'o'); }, dash = paintOf(e, 'stroke-dasharray', 'none');
  let list = dash === 'none' ? [] : (lengthsOf(dash) ?? []).map((l) => inPixels(l, e, 'o')), offset = px('stroke-dashoffset', '0');
  if (list.length % 2) list = [...list, ...list];
  const said = simpleValue(e, { attr: 'pathLength', prop: 'pathLength', kind: 'N', initial: 0 }, true), k = said > 0 && list.length > 0 ? hTrace(shapePath(e), 0) / said : 1;
  if (k !== 1) { list = list.map((x) => x * k); offset *= k; }
  return [widthOfStroke(e), Math.max(0, ['butt', 'round', 'square'].indexOf(paintOf(e, 'stroke-linecap', 'butt'))), Math.max(0, ['miter', 'round', 'bevel'].indexOf(paintOf(e, 'stroke-linejoin', 'miter'))), +paintOf(e, 'stroke-miterlimit', '4') || 4, offset, list.length, ...list];
}
const urlTarget = (e, v) => { const m = /^url\(\s*["']?#([^"')]*)["']?\s*\)/.exec(v ?? ''); return m === null ? null : elementById(e, m[1]); };
/** (Names are case-sensitive: not through `paintOf`.) */
const urlOf = (e, p) => { const own = hStyle(e.id, p); return own && own !== 'none' ? own : hAttr(e.id, p); };
function clippedBox(e, m, b, depth) {
  const c = urlTarget(e, urlOf(e, 'clip-path'));
  if (c === null || c.local !== 'clipPath' || depth > 20) return b;
  let n = m;
  if (simpleValue(c, specOf(c, 'clipPathUnits'), true) === 2) { const f = svgBoxOf(e); if (f === null) return null; n = mulMatrix(m, [f[2] - f[0], 0, 0, f[3] - f[1], f[0], f[1]]); }
  let inside = boxInside(c, mulMatrix(n, transformOf(c)), { ...FILL_BOX, clipped: true }, depth + 1);
  if (inside !== null) inside = clippedBox(c, m, inside, depth + 1);
  if (inside === null) return null;
  const out = [Math.max(b[0], inside[0]), Math.max(b[1], inside[1]), Math.min(b[2], inside[2]), Math.min(b[3], inside[3])];
  return out[0] < out[2] && out[1] < out[3] ? out : null;
}
/** The marks at the corners of a line. */
function markersBox(e, m, how, depth, b) {
  if (!['path', 'line', 'polyline', 'polygon'].includes(e.local) || depth > 20) return b;
  const all = ['marker-start', 'marker-mid', 'marker-end'].map((p) => { for (let x = e; x !== null && x.ns === SVG;) { const v = urlOf(x, p) ?? urlOf(x, 'marker'); if (v) return urlTarget(e, v); const up = hParent(x.id); x = up === null || hKind(up) !== ELEMENT ? null : S(wrap(up)); } return null; });
  if (all.every((x) => x === null)) return b;
  const steps = plainSteps(pathSteps(shapePath(e))), at = [];
  let begin = [0, 0];
  for (const { type, values } of steps) { const p = type === 'Z' ? begin : values.slice(-2), before = at[at.length - 1]; if (type === 'M') begin = p; let into = null; if (type === 'C') into = [p[0] - values[2], p[1] - values[3]]; else if (type !== 'M' && before) into = [p[0] - before.p[0], p[1] - before.p[1]]; if (before && type !== 'M') before.out = type === 'C' ? [values[0] - before.p[0], values[1] - before.p[1]] : [p[0] - before.p[0], p[1] - before.p[1]]; at.push({ p, into, out: null }); }
  at.forEach(({ p, into, out }, i) => {
    const k = all[i === 0 ? 0 : i === at.length - 1 ? 2 : 1];
    if (k === null || k.local !== 'marker') return;
    const way = simpleValue(k, specOf(k, 'orientType'), true), angle = (v) => Math.atan2(v[1], v[0]) * 180 / Math.PI, turn = way === 2 ? ((r) => r.n * ANGLES[r.u])(attrRaw(k, 'orientAngle')) : into === null ? angle(out ?? [1, 0]) : out === null ? angle(into) : (angle(into) + angle(out)) / 2;
    const w = simpleValue(k, specOf(k, 'markerUnits'), true) === 2 ? widthOfStroke(e) : 1, size = [lengthAt(k, 'markerWidth'), lengthAt(k, 'markerHeight')], box = viewBoxMatrix(k, size);
    let n = mulMatrix(mulMatrix(mulMatrix(m, [1, 0, 0, 1, ...p]), turnMatrix(way === 3 && i === 0 ? turn + 180 : turn)), [w, 0, 0, w, 0, 0]);
    const ref = throughFlat(box, lengthAt(k, 'refX'), lengthAt(k, 'refY'));
    n = mulMatrix(mulMatrix(n, [1, 0, 0, 1, -ref[0], -ref[1]]), box);
    b = boxUnion(b, boxInside(k, n, how, depth + 1));
  });
  return b;
}
function useTarget(e) {
  const h = svgAttr(e, 'href'), i = h === null ? -1 : h.indexOf('#');
  if (i < 0 || (i > 0 && hResolve(h.slice(0, i), docState(e).url) !== hResolve('', docState(e).url))) return null;
  const t = elementById(e, h.slice(i + 1));
  return t === null || t === e || t.ns !== SVG || hContains(t.id, e.id) ? null : t;
}
const elementById = (e, id) => { let n = null; try { n = hFirstByAttr(hRootOf(e.id), 'id', id); } catch { n = null; } return n === null || n === undefined ? null : S(wrap(n)); };
function transformOf(e) {
  const t = e.smil?.get('transform') ?? hAttr(e.id, 'transform');
  const own = e.style ? styleMap(e.style).get('transform')?.[0] : undefined, css = own ?? (t === null ? hStyle(e.id, 'transform') : null);
  let m = SAME_MATRIX;
  const moved = e.animated?.(e, 'transform').get('transform');
  if (moved && moved !== 'none') { try { const x = new win.DOMMatrix(matrixText(e, moved)); m = aroundOrigin(e, [x.a, x.b, x.c, x.d, x.e, x.f]); } catch { m = SAME_MATRIX; } }
  else if (css && css !== 'none') { try { const x = new win.DOMMatrix(css); m = aroundOrigin(e, [x.a, x.b, x.c, x.d, x.e, x.f]); } catch { m = SAME_MATRIX; } }
  else if (t !== null) m = (transformsOf(t) ?? []).reduce((a, r) => mulMatrix(a, r.m), m);
  const scale = hStyle(e.id, 'scale'), turn = hStyle(e.id, 'rotate'), go = hStyle(e.id, 'translate');
  if (scale && scale !== 'none') { const s = scale.split(/\s+/).map((v) => parseFloat(v) / (v.endsWith('%') ? 100 : 1)); m = mulMatrix(aroundOrigin(e, [s[0], 0, 0, s[1] ?? s[0], 0, 0]), m); }
  if (turn && turn !== 'none') { const k = sixOf(`rotate(${turn})`); if (k !== null) m = mulMatrix(aroundOrigin(e, k), m); }
  if (go && go !== 'none') { const p = go.split(/\s+/).map(parseFloat); if (p.every(Number.isFinite)) m = mulMatrix([1, 0, 0, 1, p[0], p[1] ?? 0], m); }
  return e.motion ? mulMatrix(e.motion, m) : m;
}
/** `transform-origin`: for a shape the corner of the drawing, unless it is said otherwise (its own middle, with `transform-box: fill-box`). */
function aroundOrigin(e, m) {
  const o = hStyle(e.id, 'transform-origin'), box = hStyle(e.id, 'transform-box'), own = box === 'fill-box' || box === 'content-box' || box === 'stroke-box' || box === 'border-box';
  if (!o || (!own && (/%|[a-z]{4}/.test(o) || /^0(?:px)? 0(?:px)?(?: 0(?:px)?)?$/.test(o)))) return m;
  const b = own ? svgBoxOf(e, SAME_MATRIX, FILL_BOX, 1) : [0, 0, 0, 0];
  if (b === null) return m;
  const at = [...o.split(/\s+/), 'center'].slice(0, 2).map((v, i) => { const size = b[i + 2] - b[i]; return b[i] + (v === 'center' ? size / 2 : v === 'right' || v === 'bottom' ? size : v === 'left' || v === 'top' ? 0 : v.endsWith('%') ? parseFloat(v) / 100 * size : parseFloat(v)); });
  return at.length === 2 && at.every(Number.isFinite) ? mulMatrix(mulMatrix([1, 0, 0, 1, ...at], m), [1, 0, 0, 1, -at[0], -at[1]]) : m;
}
/** SVG 2, 8.2: the matrix from the units of the `viewBox` to those outside. */
function viewBoxMatrix(e, [w, h]) {
  const b = viewBoxOf(e);
  if (b === null || !(b[2] > 0 && b[3] > 0)) return SAME_MATRIX;
  const t = e.smil?.get('preserveAspectRatio') ?? hAttr(e.id, 'preserveAspectRatio'), [align, slice] = (t === null ? null : aspectOf(t)) ?? [6, 1];
  let sx = w / b[2], sy = h / b[3];
  if (align !== 1) sx = sy = slice === 2 ? Math.max(sx, sy) : Math.min(sx, sy);
  let x = -b[0] * sx, y = -b[1] * sy;
  if (align !== 1) { x += (w - b[2] * sx) * ((align - 2) % 3) / 2; y += (h - b[3] * sy) * Math.floor((align - 2) / 3) / 2; }
  return [sx, 0, 0, sy, x, y];
}
/** The matrix of an element up to its viewport, with the `viewBox` (`screen` = up to the window). */
function ctmOf(e, screen) {
  let m = SAME_MATRIX;
  for (let x = e; ;) {
    const above = svgAbove(x) !== null;
    if (x.local === 'svg') {
      const s = svgSize(x);
      m = mulMatrix(viewBoxMatrix(x, s), m);
      if (above) m = mulMatrix([1, 0, 0, 1, lengthAt(x, 'x'), lengthAt(x, 'y')], m);
      if (!above) { if (screen) m = mulMatrix(outerPlace(x), m); return m; }
      m = mulMatrix(transformOf(x), m);
      if (!screen) return m;
    } else m = mulMatrix(transformOf(x), m);
    const up = hParent(x.id);
    if (up === null) return m;
    const [ns] = hName(up) ?? [];
    if (ns !== SVG) return m;
    x = S(wrap(up));
    if (x.local === 'svg' && !screen) { m = mulMatrix(viewBoxMatrix(x, svgSize(x)), m); return m; }
  }
}
/** Where the inside of the outermost `<svg>` is in the window: its box is bent by its own transform and by those around it. */
function outerPlace(e) {
  const r = hRects(e.id), px = (p) => parseFloat(hStyle(e.id, p) ?? '') || 0;
  if (r.length === 0) return SAME_MATRIX;
  const left = px('padding-left') + px('border-left-width'), top = px('padding-top') + px('border-top-width'), bent = bentBy(e);
  if (bent === null) return [1, 0, 0, 1, r[0] + left, r[1] + top];
  // The rectangle that we are told is around the bent box: its corner says where the box is.
  const [w, h] = svgSize(e), W = w + left + px('padding-right') + px('border-right-width'), H = h + top + px('padding-bottom') + px('border-bottom-width');
  const corners = [[0, 0], [W, 0], [0, H], [W, H]].map((p) => throughFlat(bent, ...p)), x = Math.min(...corners.map((p) => p[0])), y = Math.min(...corners.map((p) => p[1]));
  const m = mulMatrix(bent, [1, 0, 0, 1, left, top]);
  return [m[0], m[1], m[2], m[3], m[4] + r[0] - x, m[5] + r[1] - y];
}
/** The turns and sizes (without the moves) of everything around an outermost `<svg>`, and its own; null = there are none. */
function bentBy(e) {
  let all = null;
  for (let x = e; x !== null && (x.k === ELEMENT || x.host); x = shownParent(x)) {
    if (x.k !== ELEMENT) continue;
    const t = hStyle(x.id, 'transform'), scale = hStyle(x.id, 'scale'), turn = hStyle(x.id, 'rotate');
    const svgSelf = x === e && e.ns === SVG;
    if ((!t || t === 'none') && (!scale || scale === 'none') && (!turn || turn === 'none') && !(svgSelf && hAttr(e.id, 'transform') !== null)) continue;
    const m = svgSelf && (!t || t === 'none') ? transformOf(e) : (t && t !== 'none' ? sixOf(t) : SAME_MATRIX);
    if (m === null) continue;
    let own = [m[0], m[1], m[2], m[3], 0, 0];
    if (scale && scale !== 'none') { const s = scale.split(/\s+/).map((v) => parseFloat(v) / (v.endsWith('%') ? 100 : 1)); own = mulMatrix([s[0], 0, 0, s[1] ?? s[0], 0, 0], own); }
    if (turn && turn !== 'none') { const k = sixOf(`rotate(${turn})`); if (k !== null) own = mulMatrix(k, own); }
    if (own.every((v, i) => Math.abs(v - SAME_MATRIX[i]) < 1e-12)) continue;
    all = all === null ? own : mulMatrix(own, all);
  }
  return all;
}
/** Is an SVG element somewhere where nothing is drawn? */
const svgHidden = (e) => { for (let x = e; x !== null && x.ns === SVG;) { if (NEVER_DRAWN.has(x.local) || svgDisplay(x)) return true; const up = hParent(x.id); x = up === null || hKind(up) !== ELEMENT ? null : S(wrap(up)); } return false; };
const NEVER_DRAWN = new Set(['defs', 'symbol', 'clipPath', 'mask', 'marker', 'pattern', 'linearGradient', 'radialGradient', 'filter', 'metadata', 'title', 'desc', 'script', 'style']);
/** An attribute of an SVG element changed: what has to follow. */
function svgAttribute(e, ns, local, value) {
  X.drawnAt = (X.drawnAt ?? 0) + 1;
  if (e.clockOf) smilChanged(e, local); else if (TIMED.has(e.local) && connected(e)) smilArrived(e, false);
  if (TIMED.has(e.local) && ['onbegin', 'onend', 'onrepeat'].includes(local)) setHandler(e, e.self, local.slice(2), value);
  if (e.smil || e.smilCss || e.motion) { const c = clockAround(e); if (c) smilSample(c, timeNow(c)); }
  if (e.local === 'image' && ALL && (local === 'href' || (local === 'crossorigin' && svgAttr(e, 'href') !== null))) pictureSoon(e);
  if (e.local === 'script' && (local === 'href' || local === 'type') && value !== null && connected(e)) runInsertedScript(e);
  if (e.local === 'style' && (local === 'type' || local === 'media') && ns === null) { e.sheet = null; }
}
function rendered(e) {
  if (!connected(e)) return false;
  for (let x = e; x !== null && x.k === ELEMENT;) { if (svgDisplay(x)) return false; const up = hParent(x.id); x = up === null ? null : S(wrap(up)); }
  return true;
}
/** Which `<use>` (and which ones around it) draws the shapes that are looked at now. */
let drawnBy = null;
function throughUse(use, what, f) { const was = drawnBy; drawnBy = { use, what, around: was }; try { return f(); } finally { drawnBy = was; } }
function saysItself(e, name) {
  const own = e.style || hAttr(e.id, 'style') !== null ? styleMap(S(e.self.style)).get(name)?.[0] : undefined;
  if (own !== undefined) return lower(own) !== 'inherit';
  const t = hAttr(e.id, name);
  if (t !== null) return lower(asciiTrim(t)) !== 'inherit';
  const up = hParent(e.id);
  return up !== null && hKind(up) === ELEMENT && (hStyle(e.id, name) ?? '') !== (hStyle(up, name) ?? '');
}
/** A property of the drawing: the style sheets first, then the attribute, then what is above. */
function paintOf(e, name, or) {
  let by = drawnBy;
  for (let x = e; x !== null && x.k === ELEMENT && x.ns === SVG;) {
    // (Drawn by a `<use>`: what it does not say itself comes from there, not from where it is written.)
    if (by !== null && !saysItself(x, name)) { if (x === by.what) { x = by.use; by = by.around; } else { const up = hParent(x.id); x = up === null ? null : S(wrap(up)); } continue; }
    const v = hStyle(x.id, name) || hAttr(x.id, name);
    if (v && v !== 'inherit') return lower(asciiTrim(v));
    const up = hParent(x.id);
    x = up === null ? null : S(wrap(up));
  }
  return or;
}
const pointArg = (p) => { const d = dict(p), n = (v) => (v === undefined ? 0 : +v); return [n(d.x), n(d.y)]; };
const newPoint = (x, y) => valueObject('point', [Math.fround(x), Math.fround(y)]), newRect = (x, y, w, h) => valueObject('rect', [x, y, w, h].map(Math.fround));

// ---- paths

const PATH_COUNTS = { M: 2, L: 2, H: 1, V: 1, C: 6, S: 4, Q: 4, T: 2, A: 7, Z: 0 };
/** The steps of a path as they are written, up to the first mistake. */
function pathSteps(d) {
  const out = [], wsp = /[ \t\n\r\f]*/y, num = new RegExp(SVG_NUMBER, 'y');
  let i = 0, command = '';
  const skip = (comma) => { wsp.lastIndex = i; wsp.exec(d); i = wsp.lastIndex; if (comma && d[i] === ',') { i++; wsp.lastIndex = i; wsp.exec(d); i = wsp.lastIndex; return true; } return false; };
  for (;;) {
    const comma = skip(command !== '' && command !== 'Z' && command !== 'z');
    if (i >= d.length) { out.whole = true; return out; }
    const c = d[i];
    if (/[a-zA-Z]/.test(c)) { if (comma || !Object.hasOwn(PATH_COUNTS, c.toUpperCase())) return out; command = c; i++; skip(false); } else if (command === '' || command === 'Z' || command === 'z') return out;
    if (out.length === 0 && command !== 'M' && command !== 'm') return out;
    const n = PATH_COUNTS[command.toUpperCase()], values = [];
    for (let k = 0; k < n; k++) {
      if (k > 0) skip(true);
      if (n === 7 && (k === 3 || k === 4)) { if (d[i] !== '0' && d[i] !== '1') return out; values.push(+d[i++]); continue; }
      num.lastIndex = i;
      const m = num.exec(d);
      if (m === null) return out;
      values.push(Math.fround(+m[0]));
      i = num.lastIndex;
    }
    out.push({ type: command === 'z' ? 'Z' : command, values });
    if (command === 'M') command = 'L'; else if (command === 'm') command = 'l';
  }
}
/** The same steps, each from the corner of the page (SVG 2, 9.3.2: the computed value of `d`). */
function absolutePath(steps) {
  let x = 0, y = 0, bx = 0, by = 0;
  return steps.map(({ type, values }) => {
    const T = type.toUpperCase(), far = type !== T, v = far ? values.map((n, i) => (T === 'H' ? n + x : T === 'V' ? n + y : T === 'A' ? (i === 5 ? n + x : i === 6 ? n + y : n) : n + (i % 2 ? y : x))) : values;
    if (T === 'Z') { x = bx; y = by; } else if (T === 'H') x = v[0]; else if (T === 'V') y = v[0]; else { x = v.at(-2); y = v.at(-1); }
    if (T === 'M') { bx = x; by = y; }
    return { type: T, values: v };
  });
}
const pathText = (steps) => steps.map(({ type, values }) => [type, ...values.map(floatText)].join(' ')).join(' ');
/** The same with M, L, C and Z only, from the corner of the page. */
function plainSteps(steps) {
  const out = [];
  let x = 0, y = 0, bx = 0, by = 0, hx = 0, hy = 0, last = '';
  for (const { type, values: v } of steps) {
    const T = type.toUpperCase(), ox = type === T ? 0 : x, oy = type === T ? 0 : y;
    const cubic = (a, b, c, d, e, f) => { out.push({ type: 'C', values: [a, b, c, d, e, f] }); hx = c; hy = d; x = e; y = f; };
    const quad = (a, b, e, f) => { const sx = x, sy = y; out.push({ type: 'C', values: [sx + 2 / 3 * (a - sx), sy + 2 / 3 * (b - sy), e + 2 / 3 * (a - e), f + 2 / 3 * (b - f), e, f] }); hx = a; hy = b; x = e; y = f; };
    switch (T) {
      case 'M': x = bx = v[0] + ox; y = by = v[1] + oy; out.push({ type: 'M', values: [x, y] }); break;
      case 'L': x = v[0] + ox; y = v[1] + oy; out.push({ type: 'L', values: [x, y] }); break;
      case 'H': x = v[0] + ox; out.push({ type: 'L', values: [x, y] }); break;
      case 'V': y = v[0] + oy; out.push({ type: 'L', values: [x, y] }); break;
      case 'C': cubic(v[0] + ox, v[1] + oy, v[2] + ox, v[3] + oy, v[4] + ox, v[5] + oy); break;
      case 'S': { const m = last === 'C' || last === 'S'; cubic(m ? 2 * x - hx : x, m ? 2 * y - hy : y, v[0] + ox, v[1] + oy, v[2] + ox, v[3] + oy); break; }
      case 'Q': quad(v[0] + ox, v[1] + oy, v[2] + ox, v[3] + oy); break;
      case 'T': { const m = last === 'Q' || last === 'T'; quad(m ? 2 * x - hx : x, m ? 2 * y - hy : y, v[0] + ox, v[1] + oy); break; }
      case 'A': arcSteps(x, y, v, v[5] + ox, v[6] + oy, out); x = v[5] + ox; y = v[6] + oy; break;
      default: out.push({ type: 'Z', values: [] }); x = bx; y = by;
    }
    last = T;
  }
  return out;
}
/** SVG 2, B.2.4 and quarter arcs at most. */
function arcSteps(x1, y1, [r1, r2, turn, large, sweep], x2, y2, out) {
  let rx = Math.abs(r1), ry = Math.abs(r2);
  if (x1 === x2 && y1 === y2) return;
  if (rx === 0 || ry === 0) { out.push({ type: 'L', values: [x2, y2] }); return; }
  const a = turn * Math.PI / 180, s = Math.sin(a), c = Math.cos(a), hx = (x1 - x2) / 2, hy = (y1 - y2) / 2, x = c * hx + s * hy, y = c * hy - s * hx, grow = Math.sqrt(Math.max(1, (x / rx) ** 2 + (y / ry) ** 2));
  rx *= grow; ry *= grow;
  const p = (rx * y) ** 2 + (ry * x) ** 2, f = Math.sqrt(Math.max(0, ((rx * ry) ** 2 - p) / p)) * (!!large === !!sweep ? -1 : 1), cx = f * rx * y / ry, cy = -f * ry * x / rx;
  const from = Math.atan2((y - cy) / ry, (x - cx) / rx);
  let way = Math.atan2((-y - cy) / ry, (-x - cx) / rx) - from;
  if (sweep && way < 0) way += 2 * Math.PI; else if (!sweep && way > 0) way -= 2 * Math.PI;
  const n = Math.max(1, Math.ceil(Math.abs(way) / (Math.PI / 2) - 1e-9)), t = way / n, k = 4 / 3 * Math.tan(t / 4), mx = (x1 + x2) / 2, my = (y1 + y2) / 2;
  const at = (u, v) => [c * (cx + rx * u) - s * (cy + ry * v) + mx, s * (cx + rx * u) + c * (cy + ry * v) + my];
  for (let i = 0; i < n; i++) {
    const p1 = from + t * i, p2 = p1 + t, [c1, s1, c2, s2] = [Math.cos(p1), Math.sin(p1), Math.cos(p2), Math.sin(p2)];
    out.push({ type: 'C', values: [...at(c1 - k * s1, s1 + k * c1), ...at(c2 + k * s2, s2 - k * c2), ...(i === n - 1 ? [x2, y2] : at(c2, s2))] });
  }
}
/** "SVGPathSegment": an object without a class of its own name. */
const givenStep = ({ type, values }) => { const o = {}; o.type = type; o.values = values.slice(); return o; };

// ---- members of the classes

const shapeLength = (e) => hTrace(shapePath(e), 0);
const svgReflect = {
  SVGGraphicsElement: (C) => newRealm.mix(C.prototype, svgTests()), SVGAnimationElement: (C) => { newRealm.mix(C.prototype, svgTests()); handlerAccessors(C.prototype, ['begin', 'end', 'repeat']); },
  SVGSVGElement: (C) => newRealm.mix(C.prototype, clockMembers()),
  SVGStyleElement: (C) => { reflect(C, 'type media title disabled?'); mixin([C], { get sheet() { return sheetOf(E(this)); } }); },
  SVGScriptElement: (C) => reflect(C, 'type async? defer? crossOrigin! referrerPolicy!'),
  SVGImageElement: (C) => reflect(C, 'crossOrigin! referrerPolicy! fetchPriority! decoding!'),
  SVGAElement: (C) => { reflect(C, 'download ping rel hreflang type referrerPolicy!'); hyperlinkParts(C, (s) => svgAttr(s, 'href'), (s, v) => setSimple(s, { kind: 'S', attr: 'href' }, v)); },
};
const SVG_MEMBERS = {
  SVGAnimationElement: () => animationMembers(),
  SVGGraphicsElement: () => ({
    getBBox(options = undefined) {
      const e = E(this), o = dict(options), how = { fill: o.fill === undefined || !!o.fill, stroke: !!o.stroke, markers: !!o.markers, clipped: !!o.clipped }, b = svgBoxOf(e, SAME_MATRIX, how);
      return b === null ? newRect(0, 0, 0, 0) : newRect(b[0], b[1], Math.fround(b[2]) - Math.fround(b[0]), Math.fround(b[3]) - Math.fround(b[1]));
    },
    getCTM() { const e = E(this); return !connected(e) || rendered(e) ? newMatrix(ctmOf(e, false)) : null; },
    getScreenCTM() { const e = E(this); return !connected(e) || rendered(e) ? newMatrix(ctmOf(e, true)) : null; },
  }),
  SVGGeometryElement: () => ({
    isPointInFill(point = undefined) { const e = E(this), [x, y] = pointArg(point); return hTrace(shapePath(e), 3, x, y, paintOf(e, 'fill-rule', 'nonzero') === 'evenodd'); },
    isPointInStroke(point = undefined) { const e = E(this), p = pointArg(point); return strokeHas(e, shapePath(e), p, paintOf(e, 'vector-effect', 'none') === 'non-scaling-stroke' && rendered(e) ? ctmOf(e, true) : null); },
    getTotalLength() { const e = E(this), d = shapePath(e); if (d === '' && e.local !== 'path' && !rendered(e)) fail('InvalidStateError', 'The shape is not drawn'); return Math.fround(hTrace(d, 0)); },
    getPointAtLength(distance) { if (arguments.length < 1) few(1, arguments.length); const e = E(this), n = float(distance), p = hTrace(shapePath(e), 1, n); if (p === null) fail('InvalidStateError', 'The path is empty'); return newPoint(p[0], p[1]); },
  }),
  SVGPathElement: () => ({
    getPathData(settings = undefined) { const e = E(this), o = dict(settings), steps = pathSteps(hAttr(e.id, 'd') ?? ''); return (o.normalize ? plainSteps(steps) : steps).map(givenStep); },
    setPathData(pathData) {
      if (arguments.length < 1) few(1, arguments.length);
      const e = E(this), good = [];
      if (pathData === null || typeof pathData !== 'object' || typeof pathData[Symbol.iterator] !== 'function') throw new TypeError('The path is not a list of segments');
      const steps = Array.from(pathData, (x) => { if (x === null || typeof x !== 'object') throw new TypeError('A segment is not an object'); const { type, values } = x; if (type === undefined || values === undefined) throw new TypeError('A segment needs a type and values'); return { type: str(type), values: Array.from(values, (v) => Math.fround(+v)) }; });
      for (const s of steps) {
        const T = s.type === 'z' ? 'Z' : s.type, n = Object.hasOwn(PATH_COUNTS, T.toUpperCase()) ? PATH_COUNTS[T.toUpperCase()] : -1;
        if (s.values.length !== n || !s.values.every(Number.isFinite) || (n === 7 && (![0, 1].includes(s.values[3]) || ![0, 1].includes(s.values[4])))) break;
        if (good.length === 0 && T !== 'M' && T !== 'm') break;
        good.push({ type: T, values: s.values });
      }
      if (good.length === 0) dropAttr(e, null, 'd'); else changeAttr(e, null, null, 'd', pathText(good));
    },
    getPathSegmentAtLength(distance) {
      if (arguments.length < 1) few(1, arguments.length);
      const e = E(this), n = float(distance), steps = pathSteps(e.smil?.has('d') ? hAttr(e.id, 'd') ?? '' : shapePath(e));
      if (steps.length === 0) return null;
      let low = 0, high = steps.length - 1;
      const want = Math.max(0, Math.min(n, shapeLength(e)));
      while (low < high) { const mid = (low + high) >> 1; if (hTrace(pathText(steps.slice(0, mid + 1)), 0) >= want) high = mid; else low = mid + 1; }
      return givenStep(steps[low]);
    },
  }),
  SVGPolylineElement: () => svgPoints(), SVGPolygonElement: () => svgPoints(),
  SVGMarkerElement: () => ({
    get orient() { return hAttr(E(this).id, 'orient') ?? ''; }, set orient(v) { changeAttr(E(this), null, null, 'orient', str(v)); },
    setOrientToAuto() { changeAttr(E(this), null, null, 'orient', 'auto'); },
    setOrientToAngle(angle) { if (arguments.length < 1) few(1, arguments.length); const e = E(this), s = value(angle, 'angle'); changeAttr(e, null, null, 'orient', SVG_KINDS.angle.write(s.raw)); },
  }),
  SVGFEGaussianBlurElement: () => svgDeviation(), SVGFEDropShadowElement: () => svgDeviation(),
  SVGTextContentElement: () => svgTextMembers(),
  SVGSVGElement: () => ({
    get currentScale() { const e = E(this); return svgAbove(e) === null ? e.zoom ?? 1 : 1; }, set currentScale(v) { const e = E(this), n = float(v); if (svgAbove(e) === null) e.zoom = n; },
    get currentTranslate() { const e = E(this); e.pan ??= valueObject('point', [0, 0], null, { changed: () => {} }); S(e.pan).fixed = svgAbove(e) !== null; return e.pan; },
    getIntersectionList(rect, referenceElement) { if (arguments.length < 2) few(2, arguments.length); return staticList(shapesIn(E(this), value(rect, 'rect').raw, referenceElement, false)); },
    getEnclosureList(rect, referenceElement) { if (arguments.length < 2) few(2, arguments.length); return staticList(shapesIn(E(this), value(rect, 'rect').raw, referenceElement, true)); },
    checkIntersection(element, rect) { if (arguments.length < 2) few(2, arguments.length); return boxTouches(E(element), value(rect, 'rect').raw, false, E(this)); },
    checkEnclosure(element, rect) { if (arguments.length < 2) few(2, arguments.length); return boxTouches(E(element), value(rect, 'rect').raw, true, E(this)); },
    deselectAll() { E(this); win.getSelection()?.removeAllRanges(); },
    createSVGNumber() { E(this); return valueObject('number', 0); }, createSVGLength() { E(this); return valueObject('length', { n: 0, u: '' }, null, {}); }, createSVGAngle() { E(this); return valueObject('angle', { n: 0, u: '' }); },
    createSVGPoint() { E(this); return newPoint(0, 0); }, createSVGMatrix() { E(this); return newMatrix(SAME_MATRIX); }, createSVGRect() { E(this); return newRect(0, 0, 0, 0); }, createSVGTransform() { E(this); return valueObject('transform', transformRaw(1, SAME_MATRIX)); },
    createSVGTransformFromMatrix(matrix = undefined) { E(this); return valueObject('transform', transformRaw(1, flatMatrix(matrix))); },
    getElementById(elementId) { if (arguments.length < 1) few(1, arguments.length); const e = E(this), t = str(elementId); return t === '' ? null : wrap(hQuery(e.id, `#${win.CSS.escape(t)}`, false)); },
    suspendRedraw(maxWaitMilliseconds) { if (arguments.length < 1) few(1, arguments.length); E(this); return 1; }, unsuspendRedraw(suspendHandleID) { if (arguments.length < 1) few(1, arguments.length); E(this); }, unsuspendRedrawAll() { E(this); }, forceRedraw() { E(this); },
  }),
};
const svgPoints = () => ({ get points() { const e = E(this); return (e.svgPoints ??= listObject(holder(e, POINTS, false))); }, get animatedPoints() { const e = E(this); return (e.svgMoving ??= listObject(holder(e, POINTS, true))); } });
const svgTests = () => ({ get requiredExtensions() { const e = E(this); return (e.svgNeeds ??= listObject(holder(e, TESTS[0], false))); }, get systemLanguage() { const e = E(this); return (e.svgLanguages ??= listObject(holder(e, TESTS[1], false))); } });
const svgDeviation = () => ({ setStdDeviation(x, y) { if (arguments.length < 2) few(2, arguments.length); const e = E(this); changeAttr(e, null, null, 'stdDeviation', `${floatText(float(x))}, ${floatText(float(y))}`); } });

/** Does what a shape draws (in the units of `svg`) meet the rectangle, or lie in it? Of a group: each shape in it. */
function boxTouches(e, rect, inside, svg) {
  if (!DRAWN.has(e.local) || !rendered(e)) return false;
  if (e.local === 'g' || e.local === 'a' || e.local === 'svg' || e.local === 'switch') { const all = hChildren(e.id).filter((id) => hKind(id) === ELEMENT && DRAWN.has(hName(id)[2])).map((id) => S(wrap(id))).filter((x) => !svgDisplay(x)); return all.length > 0 && all.every((x) => boxTouches(x, rect, inside, svg)); }
  const [x, y, w, h] = rect, up = flipMatrix(ctmOf(svg, true)), m = up === null ? SAME_MATRIX : mulMatrix(up, ctmOf(e, true)), b = svgBoxOf(e, m, { ...FILL_BOX, clipped: true });
  if (b === null || b[0] === b[2] && b[1] === b[3]) return false;
  if (inside) return b[0] >= x && b[1] >= y && b[2] <= x + w && b[3] <= y + h;
  return b[0] < x + w && b[2] > x && b[1] < y + h && b[3] > y && (!SHAPED.has(e.local) || shapeMeets(e, m, rect));
}
/** The lines of the path are cut short (curves in 16 pieces): does one of them, or what they go around, meet the rectangle? */
function shapeMeets(e, m, [x, y, w, h]) {
  const [fill, line] = [paintOf(e, 'fill', 'black') !== 'none', paintOf(e, 'stroke', 'none') !== 'none'], d = shapePath(e), more = line ? widthOfStroke(e) / 2 * Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])) : 0;
  if (!fill && !line) return false;
  const back = flipMatrix(m);
  if (fill && back !== null && fillHas(d, throughFlat(back, x + w / 2, y + h / 2), paintOf(e, 'fill-rule', 'nonzero'))) return true;
  const cuts = ([ax, ay], [bx, by]) => {
    let t0 = 0, t1 = 1;
    for (const [p, q] of [[ax - bx, ax - (x - more)], [bx - ax, x + w + more - ax], [ay - by, ay - (y - more)], [by - ay, y + h + more - ay]]) {
      if (p === 0) { if (q < 0) return false; continue; }
      const t = q / p;
      if (p < 0) t0 = Math.max(t0, t); else t1 = Math.min(t1, t);
    }
    return t0 <= t1;
  };
  let at = [0, 0], begin = at;
  for (const { type, values: v } of plainSteps(pathSteps(d))) {
    const from = at;
    if (type === 'M') { at = begin = throughFlat(m, ...v); continue; }
    if (type === 'C') {
      const [a, b, c] = [0, 2, 4].map((i) => throughFlat(m, v[i], v[i + 1]));
      for (let i = 1; i <= 16; i++) { const t = i / 16, u = 1 - t, p = [0, 1].map((k) => u * u * u * from[k] + 3 * u * u * t * a[k] + 3 * u * t * t * b[k] + t * t * t * c[k]); if (cuts(at, p)) return true; at = p; }
      continue;
    }
    at = type === 'Z' ? begin : throughFlat(m, ...v);
    if (cuts(from, at)) return true;
  }
  return false;
}
const SHAPES = new Set(['path', 'line', 'polyline', 'polygon', 'rect', 'image', 'circle', 'ellipse', 'text', 'use']);
function shapesIn(svg, rect, reference, inside) {
  const under = reference === null || reference === undefined ? null : E(reference), out = [];
  const walk = (id) => {
    for (const c of hChildren(id)) {
      const [ns, , local] = hName(c) ?? [];
      if (ns !== SVG) continue;
      const e = S(wrap(c));
      if (!SHAPES.has(local)) { if (DRAWN.has(local)) walk(c); continue; }
      if ((under === null || (under !== e && hContains(under.id, e.id))) && paintOf(e, 'pointer-events', 'auto') !== 'none' && boxTouches(e, rect, inside, svg)) out.push(e.self);
    }
  };
  walk(svg.id);
  return out;
}
