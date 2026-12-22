// Ranges (DOM Standard, section 5) and the page's selection.

class AbstractRange {
  constructor() { illegal(); }
  get startContainer() { return R(this).static ? R(this).sn : wrap(R(this).sc); }
  get startOffset() { return R(this).so; }
  get endContainer() { return R(this).static ? R(this).en : wrap(R(this).ec); }
  get endOffset() { return R(this).eo; }
  get collapsed() { const r = R(this); return r.static ? r.sn === r.en && r.so === r.eo : r.sc === r.ec && r.so === r.eo; }
}
idl(AbstractRange);
function R(o) { const s = S(o); if (s.so === undefined) throw new TypeError('Illegal invocation'); return s; }
class StaticRange extends AbstractRange {
  constructor(init) {
    if (arguments.length < 1) few(1, arguments.length);
    const d = dict(init);
    for (const k of ['startContainer', 'startOffset', 'endContainer', 'endOffset']) if (d[k] === undefined) throw new TypeError(`${k} is missing`);
    const a = nodeArg(d.startContainer), b = nodeArg(d.endContainer);
    if ([a, b].some((n) => n.k === DOCTYPE || n.k === ATTRIBUTE)) fail('InvalidNodeTypeError', 'This node cannot hold a range');
    return brand(oCreate(new.target.prototype), { static: true, sn: a.self, so: d.startOffset >>> 0, en: b.self, eo: d.endOffset >>> 0 });
  }
}
idl(StaticRange);

/** Length of a node (DOM 4.2): units of text, or children. */
const nodeLength = (id) => { const k = hKind(id); return k === DOCTYPE ? 0 : k === TEXT || k === CDATA || k === COMMENT || k === PI ? hData(id).length : hChildCount(id); };
const isText = (id) => { const k = hKind(id); return k === TEXT || k === CDATA; };
const isData = (id) => { const k = hKind(id); return k === TEXT || k === CDATA || k === COMMENT || k === PI; };
/** Position of (a, i) against (b, j): -1 before, 0 equal, 1 after. */
function comparePoints(a, i, b, j) {
  if (a === b) return i === j ? 0 : i < j ? -1 : 1;
  if (hOrder(a, b) === 1) return -comparePoints(b, j, a, i);
  if (hContains(a, b)) { let c = b; while (hParent(c) !== a) c = hParent(c); if (hIndex(c) < i) return 1; }
  return -1;
}
/** The same when they may be in different trees: what is in a shadow tree comes before the children of its host. */
function compareDeep(a, i, b, j) {
  if (!X.shadowsUsed || hRootOf(a) === hRootOf(b)) return comparePoints(a, i, b, j);
  const ways = (n, i) => { const l = []; for (;;) { const root = hRootOf(n), { host } = S(wrap(root)); l.push([root, n, i]); if (!host || hKind(root) !== FRAGMENT) return l; n = S(host).id; i = -0.5; } };
  const other = ways(b, j);
  for (const [root, n, k] of ways(a, i)) { const o = other.find((x) => x[0] === root); if (o) return comparePoints(n, k, o[1], o[2]); }
  return -1;
}
function newRange(sc, so, ec, eo, proto = Range.prototype) {
  const s = { sc, so, ec, eo };
  trackLive(liveRanges, s);
  const r = brand(oCreate(proto), s);
  return r;
}
/** A boundary argument: checks the node and the offset. */
function boundary(node, offset) {
  const n = nodeArg(node), i = offset >>> 0;
  if (n.k === DOCTYPE) fail('InvalidNodeTypeError', 'A doctype cannot hold a range');
  if (n.k === ATTRIBUTE) fail('NotSupportedError', 'Ranges inside attributes are not supported');
  if (i > nodeLength(n.id)) fail('IndexSizeError', [ELEMENT, DOCUMENT, FRAGMENT].includes(hKind(n.id)) ? `There is no child at offset ${i}.` : `The offset ${i} is larger than the node's length (${nodeLength(n.id)}).`);
  return [n.id, i];
}
function setStart(r, n, i) {
  const e = X.shadowsUsed ? pickEnds(r) : null;
  if (hRootOf(n) !== hRootOf(r.sc) || comparePoints(n, i, r.ec, r.eo) === 1) { r.ec = n; r.eo = i; }
  r.sc = n; r.so = i;
  if (selectionState.now && S(selectionState.now) === r) rangeChosen(r, [n, i], null, e);
}
function setEnd(r, n, i) {
  const e = X.shadowsUsed ? pickEnds(r) : null;
  if (hRootOf(n) !== hRootOf(r.sc) || comparePoints(n, i, r.sc, r.so) === -1) { r.sc = n; r.so = i; }
  r.ec = n; r.eo = i;
  if (selectionState.now && S(selectionState.now) === r) rangeChosen(r, null, [n, i], e);
}
function parentPoint(node, after) {
  const n = nodeArg(node), p = n.k === ATTRIBUTE ? null : hParent(n.id);
  if (p === null) fail('InvalidNodeTypeError', 'The node has no parent');
  return [p, hIndex(n.id) + after];
}
const commonAncestor = (r) => { let c = r.sc; while (!hContains(c, r.ec)) c = hParent(c); return c; };
/** Is the node wholly inside the range? */
const contained = (r, id) => hRootOf(id) === hRootOf(r.sc) && comparePoints(id, 0, r.sc, r.so) === 1 && comparePoints(id, nodeLength(id), r.ec, r.eo) === -1;
const partly = (r, id) => hContains(id, r.sc) !== hContains(id, r.ec);

class Range extends AbstractRange {
  constructor() { const d = S(document).id; return newRange(d, 0, d, 0, new.target.prototype); }
  get commonAncestorContainer() { return wrap(commonAncestor(R(this))); }
  setStart(node, offset) { if (arguments.length < 2) few(2, arguments.length); const r = R(this), [n, i] = boundary(node, offset); setStart(r, n, i); }
  setEnd(node, offset) { if (arguments.length < 2) few(2, arguments.length); const r = R(this), [n, i] = boundary(node, offset); setEnd(r, n, i); }
  setStartBefore(node) { if (arguments.length < 1) few(1, arguments.length); const r = R(this), [n, i] = parentPoint(node, 0); setStart(r, n, i); }
  setStartAfter(node) { if (arguments.length < 1) few(1, arguments.length); const r = R(this), [n, i] = parentPoint(node, 1); setStart(r, n, i); }
  setEndBefore(node) { if (arguments.length < 1) few(1, arguments.length); const r = R(this), [n, i] = parentPoint(node, 0); setEnd(r, n, i); }
  setEndAfter(node) { if (arguments.length < 1) few(1, arguments.length); const r = R(this), [n, i] = parentPoint(node, 1); setEnd(r, n, i); }
  collapse(toStart = false) { const r = R(this); if (toStart) { r.ec = r.sc; r.eo = r.so; } else { r.sc = r.ec; r.so = r.eo; } rangeReset(r); }
  selectNode(node) { if (arguments.length < 1) few(1, arguments.length); const r = R(this), [p, i] = parentPoint(node, 0); r.sc = p; r.so = i; r.ec = p; r.eo = i + 1; rangeReset(r); }
  selectNodeContents(node) {
    if (arguments.length < 1) few(1, arguments.length);
    const r = R(this), n = nodeArg(node);
    if (n.k === DOCTYPE) fail('InvalidNodeTypeError', 'A doctype cannot hold a range');
    if (n.k === ATTRIBUTE) fail('NotSupportedError');
    r.sc = r.ec = n.id; r.so = 0; r.eo = nodeLength(n.id);
    rangeReset(r);
  }
  compareBoundaryPoints(how, source) {
    if (arguments.length < 2) few(2, arguments.length);
    const r = R(this), h = how & 0xffff, o = R(source);
    if (h > 3) fail('NotSupportedError', 'Unknown comparison');
    if (hRootOf(r.sc) !== hRootOf(o.sc)) fail('WrongDocumentError', 'The ranges are in different trees');
    const a = h === 0 || h === 3 ? [r.sc, r.so] : [r.ec, r.eo], b = h === 0 || h === 1 ? [o.sc, o.so] : [o.ec, o.eo];
    return comparePoints(a[0], a[1], b[0], b[1]);
  }
  deleteContents() { deleteContents(R(this)); }
  extractContents() { return takeContents(R(this), true).self; }
  cloneContents() { return takeContents(R(this), false).self; }
  insertNode(node) { if (arguments.length < 1) few(1, arguments.length); insertIntoRange(R(this), nodeArg(node)); }
  surroundContents(parent) {
    if (arguments.length < 1) few(1, arguments.length);
    const r = R(this), p = nodeArg(parent);
    for (const end of [r.sc, r.ec]) for (let n = end; n !== null; n = hParent(n)) if (!isText(n) && partly(r, n)) fail('InvalidStateError', 'The range cuts a node in two');
    if (p.k === DOCUMENT || p.k === DOCTYPE || p.k === FRAGMENT || p.k === ATTRIBUTE) fail('InvalidNodeTypeError', 'This node cannot surround anything');
    const f = takeContents(r, true);
    if (hFirst(p.id) !== null) replaceAll(null, p);
    insertIntoRange(r, p);
    preInsert(f, p, null);
    this.selectNode(parent);
  }
  cloneRange() { const r = R(this); return newRange(r.sc, r.so, r.ec, r.eo); }
  detach() { R(this); }
  isPointInRange(node, offset) {
    if (arguments.length < 2) few(2, arguments.length);
    const r = R(this), n = nodeArg(node), i = offset >>> 0;
    if (n.k === ATTRIBUTE || hRootOf(n.id) !== hRootOf(r.sc)) return false;
    boundary(node, i);
    return comparePoints(n.id, i, r.sc, r.so) !== -1 && comparePoints(n.id, i, r.ec, r.eo) !== 1;
  }
  comparePoint(node, offset) {
    if (arguments.length < 2) few(2, arguments.length);
    const r = R(this), n = nodeArg(node), i = offset >>> 0;
    if (n.k === ATTRIBUTE || hRootOf(n.id) !== hRootOf(r.sc)) fail('WrongDocumentError', 'The node is in another tree');
    boundary(node, i);
    return comparePoints(n.id, i, r.sc, r.so) === -1 ? -1 : comparePoints(n.id, i, r.ec, r.eo) === 1 ? 1 : 0;
  }
  intersectsNode(node) {
    if (arguments.length < 1) few(1, arguments.length);
    const r = R(this), n = nodeArg(node);
    if (n.k === ATTRIBUTE || hRootOf(n.id) !== hRootOf(r.sc)) return false;
    const p = hParent(n.id);
    if (p === null) return true;
    const i = hIndex(n.id);
    return comparePoints(p, i, r.ec, r.eo) === -1 && comparePoints(p, i + 1, r.sc, r.so) === 1;
  }
  toString() {
    const r = R(this);
    if (r.sc === r.ec && isText(r.sc)) return hData(r.sc).slice(r.so, r.eo);
    let out = isText(r.sc) ? hData(r.sc).slice(r.so) : '';
    const root = commonAncestor(r);
    for (let n = r.sc; n !== null; n = nextNode(n, root)) { if (isText(n) && contained(r, n)) out += hData(n); if (n === r.ec && n !== root && hFirst(n) === null) break; }
    if (isText(r.ec)) out += hData(r.ec).slice(0, r.eo);
    return out;
  }
  createContextualFragment(text) {
    if (arguments.length < 1) few(1, arguments.length);
    const r = R(this), t = str(text);
    let e = r.sc;
    if (hKind(e) !== ELEMENT) e = isData(e) ? hParent(e) : null;
    if (e !== null && hKind(e) !== ELEMENT) e = null;
    const n = e === null ? null : hName(e);
    if (e === null || (n[0] === HTML && n[2] === 'html' && hIsHtml(hOwner(e)))) e = hCreate(hOwner(r.sc), ELEMENT, HTML, '', 'body');
    if (isHtmlDoc(S(wrap(e)))) {
      const place = S(wrap(e)), f = cleanFragment(place, place, { c: givenOptions?.c ?? null, text: t, runScripts: givenOptions?.runScripts ?? true }, false);
      if (X.customElementsUsed) inScope(() => { for (const id of customIn(f.id)) upgradeHere(id, place); });
      return f.self;
    }
    const f = parseFragment(S(wrap(e)), t);
    for (const id of hElements(f.id)) if (hName(id)[2] === 'script') { const x = S(wrap(id)); x.started = false; x.forceAsync = true; if (X.trusting) x.trustedText = childText(x); }
    return f.self;
  }
}
idl(Range, { constants: { START_TO_START: 0, START_TO_END: 1, END_TO_END: 2, END_TO_START: 3 } });

/** Where the range goes after its contents are gone. */
function collapsePoint(r) {
  if (hContains(r.sc, r.ec)) return [r.sc, r.so];
  let n = r.sc;
  while (hParent(n) !== null && !hContains(hParent(n), r.ec)) n = hParent(n);
  return [hParent(n), hIndex(n) + 1];
}
function deleteContents(r) {
  if (r.sc === r.ec && r.so === r.eo) return;
  const { sc, so, ec, eo } = r;
  if (sc === ec && isData(sc)) { replaceData(S(wrap(sc)), so, eo - so, ''); return; }
  const root = commonAncestor(r), doomed = [];
  for (let n = root; n !== null;) {
    if (contained(r, n)) { doomed.push(n); n = following(n, root); } else n = nextNode(n, root);
  }
  const [node, offset] = collapsePoint(r);
  if (isData(sc)) replaceData(S(wrap(sc)), so, nodeLength(sc) - so, '');
  for (const n of doomed) removeNode(S(wrap(n)));
  if (isData(ec)) replaceData(S(wrap(ec)), 0, eo, '');
  r.sc = r.ec = node; r.so = r.eo = offset;
}
/** "Extract" (take = true) or "clone the contents". */
function takeContents(r, take) {
  const f = S(wrap(hCreate(hOwner(r.sc), FRAGMENT)));
  const { sc, so, ec, eo } = r;
  if (sc === ec && so === eo) return f;
  const cut = (id, from, to) => {
    const c = cloneNode(S(wrap(id)), null, false);
    hSetData(c.id, hData(id).slice(from, to));
    preInsert(c, f, null);
    if (take) replaceData(S(wrap(id)), from, to - from, '');
  };
  if (sc === ec && isData(sc)) { cut(sc, so, eo); return f; }
  const root = commonAncestor(r), kids = hChildren(root);
  const first = hContains(sc, ec) ? null : kids.find((c) => partly(r, c)) ?? null;
  const last = hContains(ec, sc) ? null : kids.findLast((c) => partly(r, c)) ?? null;
  const inside = kids.filter((c) => contained(r, c));
  if (inside.some((c) => hKind(c) === DOCTYPE)) fail('HierarchyRequestError', 'A doctype cannot be taken out');
  const point = take ? collapsePoint(r) : null;
  const part = (child, a, i, b, j) => {
    const c = cloneNode(S(wrap(child)), null, false);
    preInsert(c, f, null);
    const sub = { sc: a, so: i, ec: b, eo: j };
    trackLive(liveRanges, sub);
    preInsert(takeContents(sub, take), c, null);
  };
  if (first !== null) { if (isData(first)) cut(sc, so, nodeLength(sc)); else part(first, sc, so, first, nodeLength(first)); }
  for (const c of inside) preInsert(take ? S(wrap(c)) : cloneNode(S(wrap(c)), null, true), f, null);
  if (last !== null) { if (isData(last)) cut(ec, 0, eo); else part(last, last, 0, ec, eo); }
  if (take) { r.sc = r.ec = point[0]; r.so = r.eo = point[1]; }
  return f;
}
function insertIntoRange(r, node) {
  const k = hKind(r.sc);
  if (k === PI || k === COMMENT || ((k === TEXT || k === CDATA) && hParent(r.sc) === null) || node.id === r.sc) fail('HierarchyRequestError', 'A node cannot be inserted here');
  let ref = k === TEXT || k === CDATA ? r.sc : hChildren(r.sc)[r.so] ?? null;
  const parent = S(wrap(ref === null ? r.sc : hParent(ref)));
  checkInsert(parent, node, ref === null ? null : S(wrap(ref)), false);
  if (k === TEXT || k === CDATA) ref = splitText(S(wrap(r.sc)), r.so).id;
  if (ref === node.id) ref = hNext(ref);
  if (node.k !== ATTRIBUTE && hParent(node.id) !== null) removeNode(node);
  let at = ref === null ? nodeLength(parent.id) : hIndex(ref);
  at += node.k === FRAGMENT ? nodeLength(node.id) : 1;
  preInsert(node, parent, ref === null ? null : S(wrap(ref)));
  if (r.sc === r.ec && r.so === r.eo) { r.ec = parent.id; r.eo = at; }
}

// ---- Selection: one range, without anything drawn yet

class Selection {
  constructor() { illegal(); }
  get rangeCount() { return S(this).range ? 1 : 0; }
  get anchorNode() { const s = S(this), r = s.range; return r ? (s.backward ? r.endContainer : r.startContainer) : null; }
  get anchorOffset() { const s = S(this), r = s.range; return r ? (s.backward ? r.endOffset : r.startOffset) : 0; }
  get focusNode() { const s = S(this), r = s.range; return r ? (s.backward ? r.startContainer : r.endContainer) : null; }
  get focusOffset() { const s = S(this), r = s.range; return r ? (s.backward ? r.startOffset : r.endOffset) : 0; }
  get isCollapsed() { const r = S(this).range; return !r || r.collapsed; }
  get type() { const r = S(this).range; return !r ? 'None' : r.collapsed ? 'Caret' : 'Range'; }
  get direction() { const s = S(this); return !s.range || (s.range.collapsed && !s.deep) || s.plain ? 'none' : s.backward ? 'backward' : 'forward'; }
  getRangeAt(i) { if (arguments.length < 1) few(1, arguments.length); const r = S(this).range; if ((i >>> 0) !== 0 || !r) fail('IndexSizeError', `${i >>> 0} is not a valid index.`); return r; }
  addRange(r) { if (arguments.length < 1) few(1, arguments.length); R(r); const s = S(this); if (!s.range && shadowRootState(S(r.startContainer)).self === document) { s.range = r; s.backward = false; followDeep(); hostChosen(); } }
  removeRange(r) { if (arguments.length < 1) few(1, arguments.length); R(r); const s = S(this); if (s.range !== r) fail('NotFoundError', 'Not the selected range'); s.range = null; }
  removeAllRanges() { S(this).range = null; }
  empty() { S(this).range = null; }
  collapse(node, offset = 0) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if (node === null || node === undefined) { s.range = null; return; }
    const [n, i] = boundary(node, offset);
    if (shadowRootState(S(node)).self !== document) return;
    s.range = newRange(n, i, n, i); s.backward = false;
    followDeep(); hostChosen();
  }
  setPosition(node, offset = 0) { if (arguments.length < 1) few(1, arguments.length); this.collapse(node, offset); }
  collapseToStart() { const s = S(this); if (!s.range) fail('InvalidStateError', 'Nothing is selected'); this.collapse(s.range.startContainer, s.range.startOffset); }
  collapseToEnd() { const s = S(this); if (!s.range) fail('InvalidStateError', 'Nothing is selected'); this.collapse(s.range.endContainer, s.range.endOffset); }
  extend(node, offset = 0) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), n = nodeArg(node); if (shadowRootState(n).self !== document) return; if (!s.range) fail('InvalidStateError', 'Nothing is selected'); if (s.deep) { const e = pickEnds(S(s.range)), k = s.backward ? 2 : 0; this.setBaseAndExtent(wrap(e[k]), e[k + 1], node, offset); } else this.setBaseAndExtent(this.anchorNode, this.anchorOffset, node, offset); }
  /** The ends of the selection, as deep as the shadow trees given allow. */
  getComposedRanges(options = undefined) {
    const s = S(this), r = s.deep ?? s.range, roots = [...(options?.shadowRoots ?? [])];
    for (const x of roots) if (!branded(x) || !S(x).host) throw new TypeError('not a ShadowRoot');
    if (!r) return [];
    const q = R(r), out = (id, i, end) => { for (;;) { const root = S(wrap(hRootOf(id))); if (!root.host || roots.some((x) => includesShadow(root, S(x)) || x === root.self)) return [id, i]; const h = S(root.host).id; id = hParent(h); i = hIndex(h) + (end ? 1 : 0); } };
    const [a, i] = out(q.sc, q.so, false), [b, j] = out(q.ec, q.eo, true);
    return [new StaticRange({ startContainer: wrap(a), startOffset: i, endContainer: wrap(b), endOffset: j })];
  }
  setBaseAndExtent(a, i, b, j) {
    if (arguments.length < 4) few(4, arguments.length);
    const s = S(this), [x, p] = boundary(a, i), [y, q] = boundary(b, j);
    if (shadowRootState(S(a)).self !== document || shadowRootState(S(b)).self !== document) return;
    s.backward = compareDeep(x, p, y, q) === 1;
    const l = s.backward ? [y, q, x, p] : [x, p, y, q];
    // (An ordinary range is in one tree: it has only the end.)
    if (hRootOf(x) === hRootOf(y)) s.range = newRange(...l); else { s.range = newRange(l[2], l[3], l[2], l[3]); s.deep = newRange(...l); }
    followDeep(); hostChosen();
  }
  selectAllChildren(node) { if (arguments.length < 1) few(1, arguments.length); const n = nodeArg(node); if (n.k === DOCTYPE) fail('InvalidNodeTypeError'); this.setBaseAndExtent(node, 0, node, hChildCount(n.id)); }
  deleteFromDocument() { const r = S(this).range; if (r) r.deleteContents(); }
  containsNode(node, partial = false) { if (arguments.length < 1) few(1, arguments.length); const r = S(this).range, n = nodeArg(node); if (!r) return false; return partial ? r.intersectsNode(node) : contained(R(r), n.id); }
  toString() { const r = S(this).range, f = fieldPicked(S(document)); if (f) { const [a, b] = selectionOf(f); return f.self.value.slice(a, b); } return r ? chosenText(R(r)) ?? r.toString() : ''; }
}
idl(Selection);
/** The selection of this page; `selectionchange` comes in a task, once for several changes. */
const selectionState = {
  now: null, backward: false, told: false,
  /* The whole of it, when its ends are in different trees; chosen by a double click (without a direction); the field in which it is. */ deep: null, plain: false, field: null,
  get range() { return this.now; },
  set range(r) {
    const a = this.now && S(this.now), b = r && S(r);
    this.now = r;
    this.deep = null; this.plain = false; this.field = null;
    X.deepPicks.delete(followPick);
    if (a === b || (a && b && a.sc === b.sc && a.so === b.so && a.ec === b.ec && a.eo === b.eo)) return;
    selectionMoved();
  },
};
/** The ends of what is selected with this range: [node, place, node, place]. */
function pickEnds(r) { const d = selectionState.deep && selectionState.now && S(selectionState.now) === r ? S(selectionState.deep) : r; return [d.sc, d.so, d.ec, d.eo]; }
/** A script has changed the range that is selected: one of its ends (`was` = where they were), or (null) all of it. */
function rangeChosen(r, start, end, was) {
  const s = selectionState;
  selectionMoved();
  if (hRootOf(r.sc) !== S(document).id && shadowRootState(S(wrap(r.sc))).self !== document) { s.now = null; s.deep = null; followDeep(); return; }
  if (was === null) return;
  const [a, i] = start ?? [was[0], was[1]], [b, j] = end ?? [was[2], was[3]];
  s.deep = hRootOf(a) === hRootOf(b) || compareDeep(a, i, b, j) === 1 ? null : newRange(a, i, b, j);
  followDeep();
}
function rangeReset(r) { const s = selectionState; if (s.now && S(s.now) === r) { s.deep = null; rangeChosen(r, null, null, null); followDeep(); } }
const inShadow_ = (id) => !!rootState(S(wrap(id))).host;
/** What leaves the page takes the shadow trees in it along: the selection does not go with them. */
function followPick(node, parent, at) {
  const s = selectionState, gone = (id) => inShadow_(id) && !hContains(node.id, id) && includesShadow(node, S(wrap(id)));
  const r = s.now && S(s.now);
  if (r && gone(r.sc)) { s.deep ??= newRange(r.sc, r.so, r.ec, r.eo); s.now = null; selectionMoved(); }
  const d = s.deep && S(s.deep);
  if (d) { if (gone(d.sc)) { d.sc = parent; d.so = at; } if (gone(d.ec)) { d.ec = parent; d.eo = at; } }
}
function followDeep() {
  const s = selectionState, r = X.shadowsUsed && s.now ? S(s.now) : null;
  if (s.deep || (r && inShadow_(r.sc))) X.deepPicks.add(followPick); else X.deepPicks.delete(followPick);
}
/** A script has put the selection into something that is written in: that gets the focus too. */
function hostChosen() {
  const s = selectionState, d = S(document);
  if (!s.now || !d.view) return;
  const host = editHost(S(s.now).sc);
  if (host === null || host.k !== ELEMENT || d.active === host || host.self === d.self.body || focusedDoc() !== d) return;
  const { backward, now, deep } = s;
  focusElement(host);
  if (s.now === now) { s.backward = backward; s.deep = deep; }
}
/** The text field in which something is selected: the one with the focus, or the last one, while the focus is on what cannot be written in. */
function fieldPicked(d) {
  const good = (f) => f && connected(f) && (f.local === 'textarea' || f.local === 'input') && f.ns === HTML && selects(f) && selectionOf(f)[0] !== selectionOf(f)[1];
  const a = d.active, s = d.view ? S(d.self.getSelection()) : null;
  if (a && connected(a) && isTextField(a)) return good(a) ? a : null;
  return s && good(s.field) && !(a && editHost(a.id)) ? s.field : null;
}
function selectionMoved() {
  const s = selectionState;
  if (s.told) return;
  s.told = true;
  addTimer(() => { s.told = false; const d = S(document); if (d.view) dispatch(d, document, makeEvent(Event, 'selectionchange', {})); }, 0, false, []);
}
const selection = brand(oCreate(Selection.prototype), selectionState);
