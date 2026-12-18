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
  if (!d.view || S(d.view).worker) return false;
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
  if (s) X.ringOn = X.ring ?? (isEditable(s) || (hAttr(s.id, 'contenteditable') !== null) || (X.byKeys ?? true));
  hFocus(s ? s.id : null, s ? X.ringOn : false, ...hosts);
}
/** The focus goes to `s`, or (null) to the document `doc` itself: away from what had it there. `always` = even if it was not there at all (a click). */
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
  const able = () => connected(s) && (here || canFocus(s));
  if (s && (!able() || maybeInert(s))) return;
  if (!doc.view) return;
  const from = innerFocus(topDocument(doc));
  if (s === null && !always && from !== doc && !(doc.active?.frame && !S(doc.active.frame).dead)) { doc.active = null; return; }
  // A frame: the page in it has the focus, and goes on where it was.
  const inside = s?.frame && !S(s.frame).dead ? innerFocus(S(S(s.frame).api.document)) : null;
  if (inside !== null) { if (from !== inside && focusGoes(from, inside, inside.active ?? null, () => true) && doc.active === s) { tellFocus(doc, s, 'focus', false); tellFocus(doc, s, 'focusin', true); } return; }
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
    if (connected(old)) { tellFocus(doc, old, 'blur', false, s); tellFocus(doc, old, 'focusout', true, s); }
    if (X.focusCount !== turn || doc.active !== null || (s && !able())) return;
  }
  doc.active = s;
  doc.lastAt = undefined;
  showFocus(s);
  if (s && s.ns === HTML && doc.active === s && hAttr(s.id, 'contenteditable') !== null) caretInside(s, doc);
  if (s && doc.active === s) { tellFocus(doc, s, 'focus', false, old); tellFocus(doc, s, 'focusin', true, old); }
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
  for (const f of left) if (connected(f) && docState(f).active !== f) { tellFocus(docState(f), f, 'blur', false); tellFocus(docState(f), f, 'focusout', true); }
  if (X.focusCount !== turn || !alive_(to)) return false;
  const s = next !== null && connected(next) && able() ? next : null;
  to.active = s; to.lastAt = undefined;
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
const pickable = (id) => { const p = hParent(id); return p === null || hKind(p) !== ELEMENT || (!maybeInert(S(wrap(p))) && hStyle(p, 'user-select') !== 'none'); };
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
