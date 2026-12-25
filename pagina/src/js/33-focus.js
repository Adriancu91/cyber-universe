// Who gets the keys (HTML 6.6). Every document knows its own focused area (`active`: an element, a frame, or nothing = the
// document itself); from the page of the tab in front (`X.focusTab`), down through the frames, it leads to the one that has the
// focus now. As in the other browsers, only the window of that last document "has" the focus: `blur` and `focus` come to windows
// when it goes from one document to another.

/** From a document down to the one inside it that the focus goes to. */
function innerFocus(d) { for (let w; (w = d.active?.frame) && !S(w).dead && connected(d.active); ) d = S(S(w).api.document); return d; }
/** The page of the tab in front. */
const frontDoc = () => { const t = X.focusTab; return S(S(t && !t.gone && t.frame && !S(t.frame).dead ? t.frame : X.tab.frame).api.document); };
const focusedDoc = () => innerFocus(frontDoc());
if (!frame) oDefine(X, 'focused', { get: focusedDoc, configurable: true });
/** `document.hasFocus()`. */
function hasTheFocus(d) {
  if (!d.view || S(d.view).worker || X.away) return false;
  for (let x = focusedDoc(); x && alive_(x); ) { if (x === d) return true; const f = frameOf(x); x = f ? docState(f) : null; }
  return false;
}
const tellFocus = (d, x, type, bubbles, other) => dispatch(x, x.self, makeEvent(FocusEvent, type, { bubbles, composed: true, view: d.view ?? null, relatedTarget: other ? other.self : null }));
const tellWindow = (d, type) => { if (alive_(d)) dispatch(S(d.view), d.view, S(d.view).api.event('FocusEvent', type, { view: d.view, composed: true })); };
/** The page engine is told who gets the keys. */
function showFocus(s) {
  const hosts = [];
  if (s && X.shadowsUsed) for (let r = rootState(s); r.host; r = rootState(S(r.host))) hosts.push(S(r.host).id, true);
  // The ring around it is for who uses the keys, and for what is written in.
  if (s) X.ringOn = X.ring ?? (isEditable(s) || isWhen(s) || (hAttr(s.id, 'contenteditable') !== null) || (X.byKeys ?? true));
  hFocus(s ? s.id : null, s ? X.ringOn : false, ...hosts);
}
/** The focus goes to `s`, or (null) to the document `doc` itself: away from what had it there. `always` = even if it was not there at all (a click). */
/** Is it being rendered (HTML, "focusable area")? Not under `display: none`, a closed dialog or popover, `hidden`, nor under
 * something only a transition keeps on the screen on its way to `display: none` (it is inert: CSS Display 4). */
function shownNow(s) {
  if (hiddenNow(s)) return false;
  for (let x = s; x; x = shownParent(x)) if (x.k === ELEMENT && ((hStyle(x.id, 'display') === 'none' && !(x === s && s.local === 'area')) || x.motions?.get('')?.running.get('display')?.css?.end === 'none')) return false;
  return true;
}
function focusElement(s, doc = docState(s), always = false) {
  // A label that cannot have the focus gives it to its field.
  if (s && s.local === 'label' && s.ns === HTML && !s.focusHere && !canFocus(s)) { const c = s.self.control; if (c === null) return; s = S(c); }
  if (s && s.shadow && S(s.shadow).delegatesFocus) {
    const a = doc.active;
    if (a && includesShadow(S(s.shadow), a)) return;
    s = focusInside(s);
    if (s === null) return;
  }
  const here = s?.focusHere;
  if (here) s.focusHere = false;
  const able = () => connected(s) && (here || (canFocus(s) && shownNow(s)));
  if (s && (!able() || maybeInert(s))) return;
  if (X.picking && X.picking !== s) pickerGone();
  if (!doc.view) return;
  const from = innerFocus(topDocument(doc));
  if (s === null && !always && from !== doc && !(doc.active?.frame && !S(doc.active.frame).dead)) { doc.active = null; return; }
  // A frame: the page in it has the focus, and goes on where it was.
  const inside = s?.frame && !S(s.frame).dead ? innerFocus(S(S(s.frame).api.document)) : null;
  if (inside !== null) { if (from !== inside && focusGoes(from, inside, inside.active ?? null, () => true) && doc.active === s) { s.toldFocus = true; tellFocus(doc, s, 'focus', false); tellFocus(doc, s, 'focusin', true); } return; }
  if (from !== doc) { focusGoes(from, doc, s, able); return; }
  const old = doc.active ?? null;
  if (old === s) return;
  if (X.spaceOn && X.spaceOn === old) { X.spaceOn = undefined; hFull('pressed'); }
  const turn = ++X.focusCount;
  if (old) {
    commitChange(old);
    // While `blur` is told nothing has the focus; a listener may give it to something else.
    doc.active = null;
    hFocus(null, false);
    if (connected(old)) { tellFocus(doc, old, 'blur', false, s); tellFocus(doc, old, 'focusout', true, X.focusCount === turn ? s : null); }
    if (X.focusCount !== turn || doc.active !== null || (s && !able())) return;
  }
  doc.active = s;
  doc.lastAt = undefined;
  if (s && isTextField(s)) S(doc.self.getSelection()).field = s;
  if (s) groupFocused(s);
  showFocus(s);
  if (s && s.ns === HTML && doc.active === s && hAttr(s.id, 'contenteditable') !== null) caretInside(s, doc);
  if (s && isWhen(s)) whenEntered(s, false);
  if (s && doc.active === s) { tellFocus(doc, s, 'focus', false, old); tellFocus(doc, s, 'focusin', true, old); if (doc.active === s && isTextField(s)) fieldMoved(s); }
}
/** From one document of a tab to another one: `to` gets it, and in it `next` (null = the document itself). */
function focusGoes(from, to, next, able) {
  const old = from.active ?? null, around = [];
  for (let f = frameOf(to); f; f = frameOf(docState(f))) around.push(f);
  const kept = new Set([to, ...around.map(docState)]), turn = ++X.focusCount;
  if (old) commitChange(old);
  if (X.spaceOn && X.spaceOn === old) { X.spaceOn = undefined; hFull('pressed'); }
  from.active = null;
  hFocus(null, false);
  if (old && connected(old)) { tellFocus(from, old, 'blur', false); tellFocus(from, old, 'focusout', true); }
  if (X.focusCount !== turn) return false;
  // In the documents that it leaves nothing has it any more.
  const left = [];
  for (let d = from; d && !kept.has(d); ) { d.active = null; const f = frameOf(d); if (f && f.k === ELEMENT) left.push(f); d = f ? docState(f) : null; }
  for (const f of around) docState(f).active = f;
  to.active = null;
  tellWindow(from, 'blur');
  // (A frame where the user has pressed was not told that it has the focus.)
  for (const f of left) if (f.toldFocus && connected(f) && docState(f).active !== f) { f.toldFocus = false; tellFocus(docState(f), f, 'blur', false); tellFocus(docState(f), f, 'focusout', true); }
  if (X.focusCount !== turn || !alive_(to)) return false;
  const s = next !== null && connected(next) && able() ? next : null;
  to.active = s; to.lastAt = undefined;
  if (s) groupFocused(s);
  showFocus(s);
  tellWindow(to, 'focus');
  if (s && s.ns === HTML && to.active === s && hAttr(s.id, 'contenteditable') !== null) caretInside(s, to);
  if (s && to.active === s && X.focusCount === turn) { tellFocus(to, s, 'focus', false); tellFocus(to, s, 'focusin', true); }
  return true;
}
/** `window.focus()`, called by the window `by`. */
function focusWindow(w, by) {
  const d = S(S(w).api.document);
  if (!alive_(d) || (X.framed && !mayFocus(by))) return;
  const tab = tabOf(w);
  // (A page in the back cannot bring itself to the front.)
  if (tab !== (X.focusTab ?? X.tab)) { if (!branded(by) || tabOf(by) !== (X.focusTab ?? X.tab)) return; switchTab(tab); }
  // (Not to the frames in it.)
  const from = innerFocus(topDocument(d));
  if (from !== d) focusGoes(from, d, d.active && !(d.active.frame && !S(d.active.frame).dead) ? d.active : null, () => true);
}
/** Another tab comes to the front; each remembers what had the focus in it. */
function switchTab(t) {
  const from = focusedDoc(), a = from.active;
  if (t === (X.focusTab ?? X.tab)) return;
  if (a && connected(a)) commitChange(a);
  X.focusTab = t;
  X.focusCount++;
  hFocus(null, false);
  if (a && connected(a)) { tellFocus(from, a, 'blur', false); tellFocus(from, a, 'focusout', true); }
  tellWindow(from, 'blur');
  if (X.focusTab === t) tabFront();
}
/** The window of the browser has the keys, or (`false`) something else has them: another program, the line of addresses. What had the focus in the page keeps its place. */
function windowHas(on) {
  if (on === !X.away) return;
  if (on) { X.away = false; tabFront(); return; }
  const from = focusedDoc(), a = from.active;
  X.keysDown.clear();
  for (const k of ['ctrlKey', 'shiftKey', 'altKey', 'metaKey']) held[k] = false;
  if (a && connected(a)) commitChange(a);
  X.away = true;
  hFocus(null, false);
  if (a && connected(a)) { tellFocus(from, a, 'blur', false); tellFocus(from, a, 'focusout', true); }
  tellWindow(from, 'blur');
}
/** Tab has come back into the page from what is around it: to the first (or, `back`, the last) thing that can have the focus. */
function comeIn(back) {
  const d = frontDoc();
  X.away = false;
  for (let x = focusedDoc(); x !== d; ) { x.active = null; const f = frameOf(x); if (!f) break; x = docState(f); }
  d.active = null; d.lastAt = undefined;
  tellWindow(d, 'focus');
  if (focusedDoc() === d && !d.active) moveFocus(back ? -1 : 1, true);
}
/** The tab in front was closed: `t` is there now. */
function tabLeft(t) { X.focusTab = t && !t.gone ? t : null; X.focusCount++; tabFront(); }
function tabFront() {
  const to = focusedDoc(), s = to.active && connected(to.active) ? to.active : null;
  showFocus(s);
  tellWindow(to, 'focus');
  if (s && focusedDoc() === to && to.active === s) { tellFocus(to, s, 'focus', false); tellFocus(to, s, 'focusin', true); }
}

// ---- text as the user sees it: what is selected, `window.find`

/** May this text be selected or found? */
const pickable = (id) => { const p = hParent(id); return p === null || hKind(p) !== ELEMENT || (!maybeInert(S(wrap(p))) && !noPicking(p)); };
/** The text between two places, as it is shown. */
function shownText(r) {
  let top = r.sc;
  while (top !== null && (hKind(top) !== ELEMENT || !(top === r.ec || hContains(top, r.ec)))) top = hParent(top);
  if (top === null) { const e = S(wrap(hKind(r.sc) === DOCUMENT ? r.sc : hOwner(r.sc))).self.documentElement; if (e === null) return null; top = S(e).id; }
  for (let x = top; x !== null && hKind(x) === ELEMENT; x = hParent(x)) if (displayOf(x) === 'none') return null;
  return seenText(S(wrap(top)), {
    el(id) { const p = hParent(id), i = hIndex(id); return comparePoints(p, i, r.ec, r.eo) === -1 && comparePoints(p, i + 1, r.sc, r.so) === 1; },
    text(id) {
      const end = hData(id).length, a = id === r.sc ? r.so : comparePoints(id, end, r.sc, r.so) === 1 ? 0 : end, b = id === r.ec ? r.eo : comparePoints(id, 0, r.ec, r.eo) === -1 ? end : 0;
      return a < b && pickable(id) ? [a, b] : null;
    },
  });
}
/** What is selected, as text: in no standard, so as the other browsers do it (seen on pages of ours, `tools/scene/liste/text.html`). Unlike
 *  `innerText`, a line ends where a block ends, and one more after a paragraph; what floats is no line of its own. */
function chosenText(r) {
  let top = r.sc;
  while (top !== null && (hKind(top) !== ELEMENT || !(top === r.ec || hContains(top, r.ec)))) top = hParent(top);
  if (top === null) { const e = S(wrap(hKind(r.sc) === DOCUMENT ? r.sc : hOwner(r.sc))).self.documentElement; if (e === null) return null; top = S(e).id; }
  for (let x = top; x !== null && hKind(x) === ELEMENT; x = hParent(x)) {
    if (displayOf(x) === 'none') return null;
    const up = hParent(x);
    if (up !== null && hName(up)[0] === HTML && (hName(up)[2] === 'select' || (hName(up)[2] === 'details' && hAttr(up, 'open') === null && hName(x)[2] !== 'summary'))) return '';
  }
  // (From the beginning of the block: whether a space is seen depends on what stands before it.)
  while (/^(?:inline|contents|ruby)/.test(displayOf(top)) && hParent(top) !== null && hKind(hParent(top)) === ELEMENT) top = hParent(top);
  // `inText`: it begins in a text that is seen, not only between two blocks.
  let out = '', last = '', any = false, inText = false, gap = null, fresh = true, kept = 0, endSeen = false;
  const put = (c) => { out += c; last = c[c.length - 1]; any = true; };
  const letter = (c, inside) => { if (inside) { put(c); kept = out.length; } };
  const breaks = () => { gap = null; fresh = true; };
  const flush = () => { if (gap !== null) letter(' ', gap); gap = null; };
  /** Before something that has a line of its own: nothing is needed at the beginning of a line. */
  const mark = (c) => { if (last !== '\n' && (any || inText)) put(c); };
  const begun = (id) => { const p = hParent(id), i = hIndex(id); return comparePoints(p, i, r.sc, r.so) !== -1 && comparePoints(p, i, r.ec, r.eo) === -1; };
  const text = (id, at) => {
    const raw = hData(id), end = raw.length, after = comparePoints(id, end, r.sc, r.so), before = comparePoints(id, 0, r.ec, r.eo);
    const from = id === r.sc ? r.so : after === 1 ? 0 : end, to = id === r.ec ? r.eo : before === -1 ? end : 0;
    if (id === r.ec) endSeen = true;
    const up = at.change === 'uppercase' ? raw.toUpperCase() : at.change === 'lowercase' ? raw.toLowerCase() : at.change === 'capitalize' ? raw.replace(/(^|[^\p{L}\p{N}'’])(\p{L})/gu, (m, a, b) => a + b.toUpperCase()) : raw, t = up.length === end ? up : raw;
    const shown = at.seen && at.pick && from < to, all = /^(?:pre|pre-wrap|break-spaces)$/.test(at.ws), lines = all || at.ws === 'pre-line';
    const there = at.seen && (id === r.sc || (after === 1 && before === -1)) && (all ? end > 0 : /[^ \t\n\r\f]/.test(raw));
    if (id === r.sc) inText = there || !fresh;
    if (all) { if (end) { flush(); if (shown) letter(t.slice(from, to), true); fresh = t[end - 1] === '\n'; } return; }
    for (const m of t.matchAll(/[ \t\n\r\f]+|[^ \t\n\r\f]+/g)) {
      const i = m.index, z = i + m[0].length;
      if (!/[ \t\n\r\f]/.test(m[0][0])) { flush(); fresh = false; if (shown) { const a = Math.max(i, from), b = Math.min(z, to); if (a < b) letter(t.slice(a, b), true); } continue; }
      if (lines && m[0].includes('\n')) { gap = null; fresh = true; for (let k = i; k < z; k++) if (t[k] === '\n') letter('\n', shown && k >= from && k < to); continue; }
      // (A space is seen only between two things of the same line: when the next one comes.)
      if (!fresh && gap === null) gap = shown && i >= from && i < to;
    }
  };
  const walk = (id) => {
    for (const c of hChildren(id)) {
      // (A space at the end is seen only if something comes after it.)
      if (gap === null && comparePoints(hParent(c), hIndex(c), r.ec, r.eo) !== -1) return;
      const kind = hKind(c);
      if (kind === TEXT || kind === CDATA) text(c, at.at(-1)); else if (kind === ELEMENT) element(c);
    }
  };
  const at = [], enter = (id) => at.push({ ws: whiteSpace(id), change: hStyle(id, 'text-transform') ?? '', seen: !/^(?:hidden|collapse)$/.test(hStyle(id, 'visibility') ?? ''), pick: !noPicking(id) && !maybeInert(S(wrap(id))) });
  const element = (id) => {
    const display = displayOf(id), [ns, , n] = hName(id), html = ns === HTML;
    if (display === 'none' && hContains(id, r.sc)) inText = !fresh;
    if (display === 'none' || hStyle(id, 'content-visibility') === 'hidden' || (html && (n === 'noscript' || (hParent(id) !== null && n !== 'summary' && hName(hParent(id))[2] === 'details' && hAttr(hParent(id), 'open') === null)))) return;
    if (html && n === 'br') { gap = null; if (begun(id) && at.at(-1).seen) { kept = out.length; put('\n'); } fresh = true; return; }
    if (display === 'contents') { enter(id); walk(id); at.pop(); return; }
    const out_ = /^(?:absolute|fixed)$/.test(hStyle(id, 'position') ?? '') || /^(?:left|right)$/.test(hStyle(id, 'float') ?? ''), inRow = /^(?:inline-)?(?:flex|grid)$/.test(displayOf(hParent(id)));
    const cell = display === 'table-cell', row = display === 'table-row', small = /^inline-/.test(display) && !inRow, hole = html && (REPLACED.has(n) || n === 'select');
    const block = !out_ && !cell && (row || (inRow && display !== 'none') || /^(?:block|flex|grid|table|list-item|flow-root|table-caption)$/.test(display) || (ns === SVG && n === 'text'));
    const was = out_ ? [gap, fresh] : null;
    if (small || (hole && !block)) flush();
    if (block || cell || small || out_) breaks();
    if (begun(id)) { if (cell) { if (cellBefore(id)) mark('\t'); } else if (block) mark('\n'); }
    if (hole) { if (begun(id)) { last = ''; any = true; } } else { enter(id); walk(id); at.pop(); }
    const left = id !== r.ec && !hContains(id, r.ec) && comparePoints(hParent(id), hIndex(id), r.ec, r.eo) === -1 && comparePoints(hParent(id), hIndex(id) + 1, r.sc, r.so) === 1;
    if (block && left && any && hFirst(id) !== null) { if (last !== '\n') put('\n'); if (html && n === 'p' && wide(id)) put('\n'); }
    if (block || cell) breaks(); else if (small || hole) { gap = null; fresh = false; }
    if (was !== null) [gap, fresh] = was;
  };
  /** Is the place under a paragraph big enough to look like an empty line? */
  const wide = (id) => { const v = hStyle(id, 'margin-bottom'); return v === null || v === '' || parseFloat(v) * 2 >= (parseFloat(hStyle(id, 'font-size')) || 16); };
  const cellBefore = (id) => {
    for (let x = hPrev(id); x !== null; x = hPrev(x)) if (hKind(x) === ELEMENT && displayOf(x) === 'table-cell') return true;
    for (let up = hParent(id); up !== null && /^table-/.test(displayOf(up)); up = hParent(up)) for (let x = hPrev(up); x !== null; x = hPrev(x)) if (hKind(x) === ELEMENT && /^table-(?:row|header-group|footer-group)/.test(displayOf(x))) return true;
    return false;
  };
  enter(top); walk(top);
  // (An end that is no place in a seen text is after the last letter before it.)
  return endSeen ? out : out.slice(0, kept);
}
/** `window.find`: the next place with this text, which is selected. In every other browser, though in no standard. */
let foundAt = null;
function findText(text, matchCase, back, around) {
  const want = matchCase ? text : lower(text), ids = [], starts = [], d = S(document);
  let all = '';
  const walk = (id) => {
    const kind = hKind(id);
    if (kind === TEXT || kind === CDATA) { if (!pickable(id)) return; ids.push(id); starts.push(all.length); all += matchCase ? hData(id) : lower(hData(id)); return; }
    if (kind !== ELEMENT) { for (const c of hChildren(id)) walk(c); return; }
    const display = displayOf(id), s = S(wrap(id));
    if (display === 'none' || REPLACED.has(s.local) || hiddenNow(s)) return;
    const block = !/^(?:inline|contents)/.test(display);
    if (block) all += '\n';
    const shown = s.shadow ? hChildren(S(s.shadow).id) : s.local === 'slot' && X.shadowsUsed && rootState(s).host ? slotNodes(s).map((n) => S(n).id) : null;
    for (const c of shown === null || (shown.length === 0 && s.local === 'slot') ? hChildren(id) : shown) walk(c);
    if (block) all += '\n';
  };
  if (want === '' || document.documentElement === null) return false;
  walk(d.id);
  all = all.replace(/[\t\n\r\f]/g, (c) => (c === '\n' ? c : ' '));
  const at = (id, i) => { const k = ids.indexOf(id); return k < 0 ? -1 : starts[k] + i; }, r = S(selection).range ? R(S(selection).range) : null;
  let from = r ? at(back ? r.sc : r.ec, back ? r.so : r.eo) : foundAt && !r ? at(foundAt[0], foundAt[1]) + (back ? 0 : text.length) : -1;
  if (from < 0) from = back ? all.length : 0;
  let i = back ? (from - want.length < 0 ? -1 : all.lastIndexOf(want, from - want.length)) : all.indexOf(want, from);
  if (i < 0 && around) i = back ? all.lastIndexOf(want) : all.indexOf(want);
  if (i < 0) return false;
  const place = (n, end) => { let k = starts.length - 1; while (k > 0 && (end ? starts[k] >= n : starts[k] > n)) k--; return [ids[k], n - starts[k]]; };
  const [a, x] = place(i, false), [b, y] = place(i + want.length, true);
  foundAt = [a, x];
  if (shadowRootState(S(wrap(a))).self === document && shadowRootState(S(wrap(b))).self === document) selection.setBaseAndExtent(wrap(a), x, wrap(b), y); else selection.removeAllRanges();
  return true;
}
