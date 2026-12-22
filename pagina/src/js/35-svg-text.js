// The text of SVG seen from scripts (SVG 2, 11): where each letter is. The same simple layout serves `getBBox`.

/** Where the letters of a `<text>` are: one entry for each UTF-16 unit that counts. */
function textLayout(root) {
  const chars = [], elements = [];
  let space = true;
  const widths = new Map();
  const measure = (font, t) => { let m = widths.get(font + t); if (m === undefined) { const r = hCText(0, font, t, 0, 0); if (r) { hCDrop(r[0]); m = [r[1], r[2], r[3]]; } else m = [0, 0, 0]; widths.set(font + t, m); } return m; };
  const walk = (e, keep) => {
    const from = chars.length, px = (p) => parseFloat(hStyle(e.id, p) ?? '') || 0;
    const t = hAttrNs(e.id, XML, 'space');
    if (t !== null) keep = t === 'preserve';
    const ws = hStyle(e.id, 'white-space'), pre = keep || ws === 'pre' || ws === 'pre-wrap' || ws === 'break-spaces', font = fontOf(e.id), me = { e, from, to: from };
    elements.push(me);
    for (const c of hChildren(e.id)) {
      const k = hKind(c);
      if (k === TEXT || k === CDATA) {
        const data = hData(c), letter = px('letter-spacing'), word = px('word-spacing');
        for (let i = 0; i < data.length; i++) {
          let ch = data[i];
          const blank = ch === ' ' || ch === '\n' || ch === '\t' || ch === '\r';
          if (blank) { ch = ' '; if (!pre) { if (space) continue; space = true; } } else space = false;
          const code = data.charCodeAt(i), low = (code >= 0xdc00 && code < 0xe000 && i > 0 && data.charCodeAt(i - 1) >> 10 === 0x36) || (code >= 0x300 && i > 0 && /^\p{M}/u.test(data.slice(i)));
          const whole = code >> 10 === 0x36 && i + 1 < data.length ? data.slice(i, i + 2) : ch, m = low ? [0, ...measure(font, 'x').slice(1)] : measure(font, whole);
          chars.push({ e, node: c, at: i, blank: blank && !pre, low, adv: m[0] + (low ? 0 : letter + (blank ? word : 0)), up: m[1], down: m[2], x: 0, y: 0, turn: 0, gone: false });
        }
      } else if (k === ELEMENT) {
        const [ns, , local] = hName(c);
        if (ns !== SVG || !['tspan', 'textPath', 'a'].includes(local)) continue;
        const x = S(wrap(c));
        if (!svgDisplay(x)) walk(x, keep);
      }
    }
    me.to = chars.length;
  };
  walk(root, false);
  // The space at the end is not there.
  if (chars.length > 0 && chars[chars.length - 1].blank) { chars.pop(); for (const x of elements) { x.to = Math.min(x.to, chars.length); x.from = Math.min(x.from, chars.length); } }
  const n = chars.length, X1 = [], Y1 = [], DX = [], DY = [], R = [];
  for (const { e, from, to } of elements) {
    if (e.local !== 'text' && e.local !== 'tspan') continue;
    const give = (prop, list) => { if (hAttr(e.id, prop) === null && !e.smil?.get(prop)) return; const raws = attrRaw(e, prop); for (let i = 0; i < raws.length && from + i < to; i++) list[from + i] = inPixels(raws[i], e, prop === 'y' || prop === 'dy' ? 'h' : 'w'); };
    give('x', X1); give('y', Y1); give('dx', DX); give('dy', DY);
    if (hAttr(e.id, 'rotate') !== null || e.smil?.get('rotate')) { const raws = attrRaw(e, 'rotate'); if (raws.length > 0) for (let i = from; i < to; i++) R[i] = raws[Math.min(i - from, raws.length - 1)]; }
  }
  // `textLength`: the room that is left goes between the letters, or makes them wider.
  for (let k = elements.length - 1; k >= 0; k--) {
    const { e, from, to } = elements[k];
    if (hAttr(e.id, 'textLength') === null && !e.smil?.get('textLength')) continue;
    const want = lengthAt(e, 'textLength'), list = chars.slice(from, to).filter((c) => !c.low), has = list.reduce((s, c) => s + c.adv + (c.gap ?? 0), 0);
    if (!(want > 0) || list.length === 0) continue;
    if (simpleValue(e, specOf(e, 'lengthAdjust'), true) === 2) { if (has > 0) for (const c of list) c.adv *= want / has; } else if (list.length > 1) { const d = (want - has) / (list.length - 1); list.forEach((c, i) => { if (i < list.length - 1) c.gap = (c.gap ?? 0) + d; }); }
  }
  let x = 0, y = 0, path = null;
  const starts = [];
  for (let i = 0; i < n; i++) {
    const c = chars[i];
    const on = pathAbove(c.e, root);
    if (on !== path) { path = on; if (on !== null) { x = 0; y = 0; starts.push(i); } else if (X1[i] === undefined) starts.push(i); }
    if (X1[i] !== undefined) x = X1[i];
    if (Y1[i] !== undefined) y = Y1[i];
    if (i === 0 || X1[i] !== undefined || Y1[i] !== undefined) starts.push(i);
    x += DX[i] ?? 0; y += DY[i] ?? 0;
    c.x = x; c.y = y; c.turn = R[i] ?? 0; c.path = path;
    x += c.adv + (c.gap ?? 0);
  }
  const list = [...new Set(starts)].sort((a, b) => a - b);
  list.forEach((from, k) => {
    const to = list[k + 1] ?? n;
    if (from >= to) return;
    let a = Infinity, b = -Infinity;
    for (let i = from; i < to; i++) { a = Math.min(a, chars[i].x, chars[i].x + chars[i].adv); b = Math.max(b, chars[i].x, chars[i].x + chars[i].adv); }
    const anchor = paintOf(chars[from].e, 'text-anchor', 'start'), rtl = hStyle(chars[from].e.id, 'direction') === 'rtl' || hAttr(chars[from].e.id, 'direction') === 'rtl', at = chars[from].x;
    const shift = anchor === 'middle' ? at - (a + b) / 2 : (anchor === 'end') !== rtl ? at - b : at - a;
    if (shift !== 0) for (let i = from; i < to; i++) chars[i].x += shift;
  });
  for (const c of chars) if (c.path !== null) onPath(c);
  return { chars, elements };
}
function pathAbove(e, root) { for (let x = e; x !== root;) { if (x.local === 'textPath') return x; const up = hParent(x.id); if (up === null) return null; x = S(wrap(up)); } return null; }
/** The path of a `<textPath>`, with the transform of the element that draws it. */
function pathOfText(e) {
  const own = hAttr(e.id, 'path');
  if (own !== null && pathSteps(own).length > 0) return [own, SAME_MATRIX];
  const t = useTarget(e);
  return t === null ? ['', SAME_MATRIX] : [shapePath(t), transformOf(t), t];
}
function onPath(c) {
  const e = c.path, p = (e.textPath?.version === X.version ? e.textPath : (e.textPath = { version: X.version, path: pathOfText(e) })).path, total = p[0] === '' ? 0 : hTrace(p[0], 0);
  if (!(total > 0)) { c.gone = true; return; }
  const s = attrRaw(e, 'startOffset'), given = p[2] ? +(hAttr(p[2].id, 'pathLength') ?? 0) : 0, start = s.u === '%' ? s.n / 100 * total : inPixels(s, e, 'o') * (given > 0 ? total / given : 1);
  const mid = start + c.x + c.adv / 2, at = hTrace(p[0], 1, Math.max(0, Math.min(total, mid)));
  if (mid < 0 || mid > total || at === null) { c.gone = true; return; }
  const [px, py] = throughFlat(p[1], at[0], at[1]), [qx, qy] = throughFlat(p[1], at[0] + Math.cos(at[2]), at[1] + Math.sin(at[2])), a = Math.atan2(qy - py, qx - px), dy = c.y;
  c.x = px - Math.cos(a) * c.adv / 2 - Math.sin(a) * dy; c.y = py - Math.sin(a) * c.adv / 2 + Math.cos(a) * dy;
  c.turn += a * 180 / Math.PI;
}
/** The letters of an element that holds text. */
function lettersOf(e) {
  let root = e;
  while (root.local !== 'text') { const up = hParent(root.id); if (up === null || hKind(up) !== ELEMENT) return []; root = S(wrap(up)); if (root.ns !== SVG) return []; }
  if (!rendered(e)) return [];
  const l = textLayout(root), me = l.elements.find((x) => x.e === e);
  return me ? l.chars.slice(me.from, me.to) : [];
}
/** The corners of the cell of a letter. */
function cellOf(c, m = SAME_MATRIX) {
  const t = mulMatrix(m, mulMatrix([1, 0, 0, 1, c.x, c.y], turnMatrix(c.turn)));
  return [[0, -c.up], [c.adv, -c.up], [c.adv, c.down], [0, c.down]].map(([x, y]) => throughFlat(t, x, y));
}
function boxAround(points) { const x = points.map((p) => p[0]), y = points.map((p) => p[1]); return [Math.min(...x), Math.min(...y), Math.max(...x), Math.max(...y)]; }
function textBox(e, m) {
  let b = null;
  for (const c of lettersOf(e)) {
    if (c.gone || c.low) continue;
    const x = boxAround(cellOf(c, m));
    b = b === null ? x : [Math.min(b[0], x[0]), Math.min(b[1], x[1]), Math.max(b[2], x[2]), Math.max(b[3], x[3])];
  }
  return b;
}
function svgTextMembers() {
  const letter = (o, i, n) => { if (n < 1) few(1, n); const l = lettersOf(E(o)), k = i >>> 0; if (k >= l.length) fail('IndexSizeError', 'There is no such letter'); return l[k].low && k > 0 ? l[k - 1] : l[k]; };
  return {
    getNumberOfChars() { return lettersOf(E(this)).length; },
    getComputedTextLength() { return Math.fround(lettersOf(E(this)).reduce((s, c) => s + c.adv, 0)); },
    getSubStringLength(charnum, nchars) {
      if (arguments.length < 2) few(2, arguments.length);
      const l = lettersOf(E(this)), from = charnum >>> 0, n = nchars >>> 0;
      if (from >= l.length) fail('IndexSizeError', 'There is no such letter');
      return Math.fround(l.slice(from, Math.min(l.length, from + n)).reduce((s, c) => s + c.adv, 0));
    },
    getStartPositionOfChar(charnum) { const c = letter(this, charnum, arguments.length); return newPoint(c.x, c.y); },
    getEndPositionOfChar(charnum) { const c = letter(this, charnum, arguments.length), a = c.turn * Math.PI / 180; return newPoint(c.x + c.adv * Math.cos(a), c.y + c.adv * Math.sin(a)); },
    getExtentOfChar(charnum) { const b = boxAround(cellOf(letter(this, charnum, arguments.length))); return newRect(b[0], b[1], b[2] - b[0], b[3] - b[1]); },
    getRotationOfChar(charnum) { return Math.fround(letter(this, charnum, arguments.length).turn); },
    getCharNumAtPosition(point = undefined) {
      const [x, y] = pointArg(point), l = lettersOf(E(this));
      for (let i = l.length - 1; i >= 0; i--) {
        const c = l[i];
        if (c.gone || c.low) continue;
        const [u, v] = throughFlat(flipMatrix(mulMatrix([1, 0, 0, 1, c.x, c.y], turnMatrix(c.turn))), x, y);
        if (u >= 0 && (u < c.adv || (u === c.adv && i === l.length - 1)) && v >= -c.up && v <= c.down) return i;
      }
      return -1;
    },
    selectSubString(charnum, nchars) {
      if (arguments.length < 2) few(2, arguments.length);
      const l = lettersOf(E(this)), from = charnum >>> 0, n = nchars >>> 0;
      if (from >= l.length) fail('IndexSizeError', 'There is no such letter');
      const to = Math.min(l.length, from + n), sel = win.getSelection();
      if (sel === null) return;
      if (to <= from) { sel.collapse(wrap(l[from].node), l[from].at); return; }
      sel.setBaseAndExtent(wrap(l[from].node), l[from].at, wrap(l[to - 1].node), l[to - 1].at + 1);
    },
  };
}
