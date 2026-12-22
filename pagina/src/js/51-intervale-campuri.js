// Ranges on the text of a field: `input.createValueRange()`, `textarea.createValueRange()` and `OpaqueRange`
// (a proposal of Chromium, tested by WPT `dom/ranges/tentative`). Such a range lives in the value of the field, not in
// the tree: it moves with the edits like a DOM range moves with "replace data", and says where its letters are seen.

/** The class, made the first time it is needed. */
let OPAQUE = null;
/** A range state: { opaque: true, el (field state, null = disconnected), so, eo, seen (the value it last knew), doc, type }. */
const isOpaque = (o) => { try { return S(o).opaque === true; } catch { return false; } };
function O(o) { let s; try { s = S(o); } catch { s = null; } if (!s || s.opaque !== true) throw new TypeError('Illegal invocation'); return opaqueLive(s); }
/** The range forgets its field: both ends at 0. */
function opaqueCut(r) {
  const e = r.el;
  if (e === null) return;
  r.el = null; r.so = r.eo = 0; r.seen = '';
  if (e.opaque) { e.opaque.delete(r); if (e.opaque.size === 0) { e.opaque = undefined; X.opaqueFields?.delete(e); } }
}
/** "Replace data" (DOM 4.10) on the ends of a range: `count` units from `at` became `len` units. */
function opaqueReplace(r, at, count, len) {
  const move = (i) => (i > at + count ? i + len - count : i > at ? at : i);
  r.so = move(r.so); r.eo = move(r.eo);
}
/** Checks a range before it is read: its field must still be in the same document, of a kind that has such ranges. */
function opaqueLive(r) {
  const e = r.el;
  if (e === null) return r;
  if ((r.wasIn && !connected(e)) || hOwner(e.id) !== r.doc || !selects(e) || (e.local === 'input' && inputType(e) !== r.type)) { opaqueCut(r); return r; }
  const v = e.self.value;
  // (A change that did not say how it changed the text: the whole text was replaced.)
  if (v !== r.seen) { opaqueReplace(r, 0, r.seen.length, v.length); r.seen = v; }
  return r;
}
/** A field's text changed: `count` units from `at` became `len` units (`at` = null: all of it was replaced). */
function fieldEdited(s, at = null, count = 0, len = 0) {
  if (!s.opaque) return;
  const v = s.self.value;
  for (const r of [...s.opaque]) {
    if (at === null) { opaqueReplace(r, 0, r.seen.length, v.length); r.seen = v; continue; }
    if (r.seen.length !== v.length - len + count) opaqueReplace(r, 0, r.seen.length, v.length);
    else opaqueReplace(r, at, count, len);
    r.seen = v;
  }
}
/** The same when only the old text is known, and what was selected (`a`..`b`) when it changed. */
function fieldChanged(s, old, a, b) {
  const v = s.self.value, most = Math.min(old.length, v.length);
  let p = 0;
  while (p < most && p < a && old[p] === v[p]) p++;
  let q = 0;
  while (q < most - p && q < old.length - b && old[old.length - 1 - q] === v[v.length - 1 - q]) q++;
  fieldEdited(s, p, old.length - q - p, v.length - q - p);
}
/** A node left the tree (or its kind of field changed): the ranges of the fields in it are disconnected. */
function fieldsGone(id) {
  for (const e of [...X.opaqueFields]) if (e.id === id || hContains(id, e.id)) for (const r of [...e.opaque]) opaqueCut(r);
}
function fieldTypeChanged(s) { if (s.opaque) for (const r of [...s.opaque]) opaqueCut(r); }

// ---- where the letters are

const fieldWidths = new Map();
/** The width of one letter (a code point) in a font; letters are measured once. */
function letterWidth(font, ch) {
  const k = font + '\u0000' + ch;
  let w = fieldWidths.get(k);
  if (w === undefined) {
    const r = hCText(0, font, ch, 0, 0);
    if (r) { hCDrop(r[0]); w = r[1]; } else w = 0;
    if (fieldWidths.size > 4000) fieldWidths.clear();
    fieldWidths.set(k, w);
  }
  return w;
}
/** The lines of a field: [from, to, x of each unit from `from` to `to` (one more than the units), hard end], in the box. */
function fieldLines(e, text, width, font) {
  const ws = hStyle(e.id, 'white-space') ?? '', wraps = e.local === 'textarea' && ws !== 'pre' && ws !== 'nowrap' && width > 0;
  const lines = [];
  let start = 0;
  for (const hard of text.split('\n')) {
    const end = start + hard.length;
    // x of every unit; the second unit of a pair has the x after the whole letter.
    const xs = [0];
    for (let i = start; i < end; i++) {
      const c = text.charCodeAt(i), pair = c >= 0xd800 && c < 0xdc00 && i + 1 < end;
      const w = letterWidth(font, pair ? text.slice(i, i + 2) : text[i]);
      if (pair) { xs.push(xs.at(-1) + w); i++; }
      xs.push(xs.at(-1) + w);
    }
    let from = start;
    if (wraps) {
      // Breaks after spaces; a word wider than the box breaks between letters.
      while (xs[end - start] - xs[from - start] > width + 0.01) {
        let cut = -1;
        for (let i = from + 1; i < end; i++) {
          if (xs[i - start] - xs[from - start] > width + 0.01) break;
          if (text[i - 1] === ' ' && text[i] !== ' ') cut = i;
        }
        if (cut < 0) { cut = from + 1; while (cut < end && xs[cut + 1 - start] - xs[from - start] <= width + 0.01) cut++; }
        const c = text.charCodeAt(cut);
        if (c >= 0xdc00 && c < 0xe000 && cut > from + 1) cut--;
        lines.push([from, cut, xs.slice(from - start, cut - start + 1).map((x) => x - xs[from - start]), false]);
        from = cut;
      }
    }
    lines.push([from, end, xs.slice(from - start).map((x) => x - xs[from - start]), true]);
    start = end + 1;
  }
  return lines;
}
/** The boxes of a range on a field: [[x, y, w, h] …]; for a collapsed one, the caret (0 wide). null = it is not seen. */
function opaqueBoxes(r) {
  const e = r.el;
  if (e === null) return null;
  const b = rectsOf(e);
  if (b.length === 0 || (hStyle(e.id, 'display') ?? '') === 'none') return null;
  const [x0, y0, w0, h0] = b, pad = insetsOf(e, 'padding'), line = insetsOf(e, 'border', '-width');
  const left = x0 + line[3] + pad[3], top = y0 + line[0] + pad[0];
  const width = Math.max(0, w0 - line[1] - line[3] - pad[1] - pad[3]), height = Math.max(0, h0 - line[0] - line[2] - pad[0] - pad[2]);
  const size = fontSizeOf(e.id), lh = hStyle(e.id, 'line-height') ?? '', n = /^([\d.]+)px$/.exec(lh);
  const lineHeight = n ? +n[1] : /^[\d.]+$/.test(lh) ? +lh * size : Math.round(size * 1.2);
  const font = `${hStyle(e.id, 'font-style') || 'normal'} ${hStyle(e.id, 'font-weight') || '400'} ${size}px ${hStyle(e.id, 'font-family') || 'monospace'}`;
  let text = e.self.value;
  if (e.local === 'input' && inputType(e) === 'password') text = '\u2022'.repeat(text.length);
  const lines = fieldLines(e, text, width, font);
  const sx = e.self.scrollLeft || 0, sy = e.self.scrollTop || 0;
  const lineTop = (i) => (e.local === 'input' ? top + Math.max(0, (height - lineHeight) / 2) : top + i * lineHeight) - sy;
  const xAt = (l, i) => left + l[2][Math.min(Math.max(i - l[0], 0), l[2].length - 1)] - sx;
  // (A unit in the middle of a pair counts as the whole letter.)
  const whole = (i, up) => { const c = text.charCodeAt(i); return c >= 0xdc00 && c < 0xe000 && i > 0 ? (up ? i + 1 : i - 1) : i; };
  const a = whole(r.so, false), z = whole(r.eo, true);
  if (a === z) {
    let k = lines.findIndex((l) => a >= l[0] && (a < l[1] || (a === l[1] && l[3])));
    if (k < 0) k = lines.length - 1;
    return [[xAt(lines[k], a), lineTop(k), 0, lineHeight]];
  }
  const out = [];
  lines.forEach((l, k) => {
    const from = Math.max(a, l[0]), to = Math.min(z, l[1]);
    if (from > to || (from === to && !(l[3] && to < z && from >= a))) return;
    const x1 = xAt(l, from), x2 = xAt(l, to);
    // (A selected end of a line is as wide as a space.)
    const w = x2 - x1 || (to < z ? letterWidth(font, ' ') : 0);
    if (w > 0) out.push([x1, lineTop(k), w, lineHeight]);
  });
  return out;
}

lazy('OpaqueRange', () => {
  class OpaqueRange extends AbstractRange {
    get startContainer() { O(this); return undefined; }
    get endContainer() { O(this); return undefined; }
    get startOffset() { return O(this).so; }
    get endOffset() { return O(this).eo; }
    get collapsed() { const r = O(this); return r.so === r.eo; }
    getClientRects() {
      const r = O(this), l = r.so === r.eo ? null : opaqueBoxes(r);
      return rectList((l ?? []).map((x) => new DOMRect(...x)));
    }
    getBoundingClientRect() {
      const l = opaqueBoxes(O(this));
      if (!l || l.length === 0) return new DOMRect(0, 0, 0, 0);
      let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
      for (const [x, y, w, h] of l) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x + w); y1 = Math.max(y1, y + h); }
      return new DOMRect(x0, y0, x1 - x0, y1 - y0);
    }
    disconnect() { opaqueCut(O(this)); }
  }
  OPAQUE = OpaqueRange;
  idl(OpaqueRange);
});
const valueRange = {
  createValueRange(start, end) {
    const s = E(this);
    if (arguments.length < 2) few(2, arguments.length);
    const a = start >>> 0, b = end >>> 0;
    if (!selects(s)) fail('NotSupportedError', 'This kind of field has no ranges on its text');
    const v = s.self.value;
    if (a > v.length || b > v.length) fail('IndexSizeError', `The offset is larger than the length of the text (${v.length})`);
    if (OPAQUE === null) void win.OpaqueRange;
    const r = { opaque: true, el: s, so: a, eo: Math.max(a, b), seen: v, doc: hOwner(s.id), type: s.local === 'input' ? inputType(s) : '' };
    r.wasIn = connected(s);
    (s.opaque ??= new Set()).add(r); (X.opaqueFields ??= new Set()).add(s);
    return brand(oCreate(OPAQUE.prototype), r);
  },
};
member(G.HTMLInputElement, valueRange);
member(G.HTMLTextAreaElement, valueRange);
