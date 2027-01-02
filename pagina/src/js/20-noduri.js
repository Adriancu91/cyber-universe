// Nodes (DOM Standard, section 4): wrappers, changing the tree, MutationObserver, live lists.

// ---- wrappers: one JavaScript object per node

const wrappers = X.wrappers;
// The collector may take out of it the wrappers of the nodes of closed documents that nobody holds (part 373).
newRealm.groups(wrappers);
// X.version = number of changes made to any tree, X.attrs = how many of them were only of attributes; live lists are
// computed again when the number they depend on moves.

function adoptWrapper(id, o, state) {
  keepWrapper(id, o);
  state.id = id;
  state.self = o;
  state.listeners = null;
  brand(o, state);
  if (state.k === DOCUMENT) tail(o, new Proxy(brand(oCreate(null), state), namedHandler));
  return o;
}
function wrap(id) {
  if (id === null) return null;
  const w = wrappers[id];
  if (w !== undefined) return w;
  // With frames, a node is made in the realm of its document.
  return X.framed ? (X.makers.get(hOwner(id)) ?? X.mainMaker)(id) : makeWrapper(id);
}
function makeWrapper(id) {
  const k = hKind(id);
  const s = { k };
  let proto;
  switch (k) {
    case ELEMENT: { [s.ns, s.prefix, s.local] = hName(id); proto = elementClass(s.ns, s.local).prototype; break; }
    case TEXT: proto = Text.prototype; break;
    case CDATA: proto = CDATASection.prototype; break;
    case PI: proto = ProcessingInstruction.prototype; break;
    case COMMENT: proto = Comment.prototype; break;
    case DOCUMENT: proto = hIsHtml(id) ? Document.prototype : XMLDocument.prototype; initDocument(s, id); break;
    case DOCTYPE: proto = DocumentType.prototype; break;
    case FRAGMENT: proto = DocumentFragment.prototype; break;
    default: return null;
  }
  const o = oCreate(proto);
  if (k === DOCUMENT) oDefine(o, 'location', locationOfDocument);
  return s.ns === HTML && (s.local === 'form' || s.local === 'select') ? askedWrapper(id, o, s, s.local === 'form' ? formHandler : selectHandler) : adoptWrapper(id, o, s);
}
/** A form answers for the names of its fields before anything else, a list for the numbers of its lines. */
function askedWrapper(id, o, s, handler) { const p = new Proxy(brand(o, s), handler); adoptWrapper(id, p, s); return p; }
X.mainMaker ??= makeWrapper;
function keepWrapper(id, o) {
  const n = wrappers.length;
  if (id === n) { wrappers.push(o); return; }
  for (let i = n; i <= id; i++) wrappers.push(undefined);
  wrappers[id] = o;
}
/** The wrapper of an element just made: its name is known. */
function wrapNew(id, ns, prefix, local) {
  if (X.framed || local === 'form' || local === 'select') return wrap(id);
  const o = oCreate((ns === HTML && htmlClasses[local] || elementClass(ns, local)).prototype);
  keepWrapper(id, o);
  return brand(o, { k: ELEMENT, id, self: o, ns, prefix, local, listeners: null });
}
/** A new document that belongs to this realm. */
function newDoc(html) {
  const id = hNewDoc(html);
  if (X.framed) X.makers.set(id, makeWrapper);
  return id;
}
const wrapAll = (ids) => { for (let i = 0; i < ids.length; i++) ids[i] = wrap(ids[i]); return ids; };

/** State of an argument that must be a Node. */
function nodeArg(v) {
  if (branded(v)) { const s = S(v); if (s.k !== undefined) return s; }
  throw new TypeError('The argument is not a Node');
}
const nodeOrNull = (v) => (v === null || v === undefined ? null : nodeArg(v));
/** State of `this` in a Node method. */
function N(o) {
  const s = S(o);
  if (s.k === undefined) throw new TypeError('Illegal invocation');
  return s;
}
const docId = (s) => hOwner(s.id);
const docState = (s) => (s.k === ATTRIBUTE ? S(attrDoc(s)) : S(wrap(hOwner(s.id))));
const isHtmlDoc = (s) => hInHtml(s.id);

/** The root, without going through shadow roots. */
function rootState(s) {
  if (s.id === undefined) return s;
  return S(wrap(hRootOf(s.id)));
}
function shadowRootState(s) {
  let r = rootState(s);
  while (r.host) r = rootState(S(r.host));
  return r;
}
/** Is `root` a shadow-including inclusive ancestor of `s`? */
function includesShadow(root, s) {
  for (;;) {
    if (hContains(root.id, s.id)) return true;
    const r = rootState(s);
    if (!r.host) return false;
    s = S(r.host);
  }
}
const connected = (s) => (X.shadowsUsed || s.k === ATTRIBUTE ? connectedDeep(s) : hKind(hRootOf(s.id)) === DOCUMENT);
const connectedDeep = (s) => s.k !== ATTRIBUTE && shadowRootState(s).k === DOCUMENT;

// ---- names (DOM 1.4)

function validElementName(n) {
  if (n.length === 0) return false;
  if (/^[a-zA-Z]/.test(n)) return !/[\t\n\f\r \0/>]/.test(n);
  return /^[:_\u0080-￿][-.:_a-zA-Z0-9\u0080-￿]*$/.test(n);
}
const validAttrName = (n) => n.length > 0 && !/[\t\n\f\r \0/=>]/.test(n);
const validPrefix = (n) => n.length > 0 && !/[\t\n\f\r \0/>]/.test(n);
const validDoctypeName = (n) => !/[\t\n\f\r \0>]/.test(n);
const lower = (n) => (n !== n.toLowerCase() ? n.replace(/[A-Z]+/g, (c) => c.toLowerCase()) : n);
const upper = (n) => (n !== n.toUpperCase() ? n.replace(/[a-z]+/g, (c) => c.toUpperCase()) : n);

/** "Validate and extract": [namespace, prefix, local name]. */
function extract(ns, q, isElement) {
  let prefix = null, local = q;
  const i = q.indexOf(':');
  if (i >= 0) {
    prefix = q.slice(0, i);
    local = q.slice(i + 1);
    if (!validPrefix(prefix)) fail('InvalidCharacterError', 'Bad prefix');
  }
  if (!(isElement ? validElementName(local) : validAttrName(local))) fail('InvalidCharacterError', 'Bad name');
  if (prefix !== null && ns === null) fail('NamespaceError', 'A prefix needs a namespace');
  if (prefix === 'xml' && ns !== XML) fail('NamespaceError', 'The prefix xml has its own namespace');
  if ((q === 'xmlns' || prefix === 'xmlns') !== (ns === XMLNS)) fail('NamespaceError', 'xmlns has its own namespace');
  return [ns, prefix, local];
}

// ---- live ranges and node iterators that follow changes

const { liveRanges, liveIterators } = X;
function eachLive(list, f) {
  for (let i = 0; i < list.length; i++) { const r = peek(list[i]); if (r) f(r); }
}
/** `f` for the live ranges that begin or end in one of these nodes. */
function rangesIn(ids, f) { for (const r of among(liveRanges, ids)) f(r); }
function trackLive(list, s) {
  if (list.length > X.rangePurge) {
    const before = list.length;
    let j = 0;
    for (const r of list) if (peek(r)) list[j++] = r;
    list.length = j;
    // Every change of the tree goes through them: those that nobody needs any more must not gather.
    // (If the collector finds them all in use, it is not asked again soon.)
    X.rangeAsked = j > before / 2 && !X.rangeAsked;
    if (X.rangeAsked) collectSoon();
    X.rangePurge = X.rangeAsked ? j + 64 : j > before / 2 ? j * 2 : j + 256;
  }
  list.push(weakly(s));
}

// ---- changing the tree

/** "Ensure pre-insert validity" and the same checks of "replace". */
/** `all` = the new node takes the place of every child (replaceChildren). */
function checkInsert(parent, node, child, replacing, all) {
  if (parent.k !== DOCUMENT && parent.k !== FRAGMENT && parent.k !== ELEMENT) fail('HierarchyRequestError', 'This node cannot have children');
  // Host-including inclusive ancestor: a node without children can only be the parent itself.
  if (node.k === ATTRIBUTE || node === parent || hFirst(node.id) !== null || node.host || node.templateHost || node.local === 'template') for (let p = parent; ;) {
    if (hContains(node.id, p.id)) fail('HierarchyRequestError', 'The new child contains the parent');
    const r = rootState(p), host = r.host ?? r.templateHost;
    if (!host) break;
    p = S(host);
  }
  if (child && hParent(child.id) !== parent.id) fail('NotFoundError', 'The reference node is not a child of this node');
  const k = node.k;
  if (k === DOCUMENT || k === ATTRIBUTE) fail('HierarchyRequestError', 'This node cannot be a child');
  if ((k === TEXT || k === CDATA) && parent.k === DOCUMENT) fail('HierarchyRequestError', 'A document cannot contain text');
  if (k === DOCTYPE && parent.k !== DOCUMENT) fail('HierarchyRequestError', 'A doctype belongs to a document');
  if (parent.k !== DOCUMENT) return;
  const kids = all ? [] : hChildren(parent.id), kinds = kids.map(hKind);
  const at = child ? kids.indexOf(child.id) : kids.length;
  const otherElement = kids.some((c, i) => kinds[i] === ELEMENT && !(replacing && c === child.id));
  const doctypeAfter = kinds.some((x, i) => x === DOCTYPE && i > at);
  let elements = 0;
  if (k === FRAGMENT) {
    for (const c of hChildren(node.id)) {
      const x = hKind(c);
      if (x === ELEMENT) elements++;
      if (x === TEXT || x === CDATA) fail('HierarchyRequestError', 'A document cannot contain text');
    }
    if (elements > 1) fail('HierarchyRequestError', 'A document has only one element');
  } else if (k === ELEMENT) elements = 1;
  if (elements === 1 && (otherElement || doctypeAfter || (!replacing && child && child.k === DOCTYPE))) fail('HierarchyRequestError', 'A document has only one element, after the doctype');
  if (k === DOCTYPE) {
    const otherDoctype = kids.some((c, i) => kinds[i] === DOCTYPE && !(replacing && c === child.id));
    const elementBefore = kinds.some((x, i) => x === ELEMENT && i < at);
    if (otherDoctype || elementBefore || (!child && otherElement)) fail('HierarchyRequestError', 'A document has only one doctype, before the element');
  }
}

/** Adopts a node (state) into the document `doc` (node number). */
function adoptInto(node, doc) {
  if (hParent(node.id) !== null) removeNode(node);
  if (node.templateHost && node.keepHost) return;
  if (hOwner(node.id) !== doc) {
    const list = X.customElementsUsed ? customIn(node.id) : null;
    const old = hOwner(node.id);
    // Nodes that no script has seen keep the realm of the document they were made in.
    if (X.framed && X.makers.get(old) !== X.makers.get(doc)) wrapAll(inclusiveDescendants(node.id).concat(textsIn(node.id)));
    const g0 = X.scopedUsed ? globalOf(S(wrap(old))) : null;
    hAdopt(node.id, doc);
    adoptShadows(node.id, doc);
    if (X.scopedUsed) adoptRegistries(node, doc, g0);
    if (list) for (const id of list) reactAdopted(id, old, doc);
    if (ALL && node.k !== TEXT) for (const id of [...(node.local === 'img' ? [node.id] : []), ...hByTags(node.id, 'img')]) if (hAttr(id, 'src') !== null || hAttr(id, 'srcset') !== null || inPicture(S(wrap(id))) !== null) { dropImage(S(wrap(id))); S(wrap(id)).image = undefined; imageChanged(S(wrap(id)), true); }
  }
}
function adoptShadows(id, doc) {
  if (!X.shadowsUsed) return;
  for (const x of inclusiveDescendants(id)) {
    const w = wrappers[x];
    const root = w && S(w).shadow;
    if (root) { hAdopt(S(root).id, doc); adoptShadows(S(root).id, doc); }
  }
}
/** The nodes below `id` that are not elements. */
function textsIn(id) {
  const out = [];
  for (const x of inclusiveDescendants(id)) for (const c of hChildren(x)) if (hKind(c) !== ELEMENT) out.push(c);
  return out;
}
const inclusiveDescendants = (id) => { const l = hElements(id); if (hKind(id) === ELEMENT) l.unshift(id); return l; };

/** May nodes of `s` (itself too, with `self`) go away without telling anyone? Then the page does it in one step. */
const quiet = (s, self) => X.observing === 0 && X.deepPicks.size === 0 && !X.animates && !X.openUsed && !(X.pointedAt.length !== 0 && pointed(s.id)) && !(X.moving.size !== 0 && movesIn(s.id)) && (!X.shadowsUsed || hLight(s.id)) && liveRanges.length === 0 && liveIterators.length === 0 && (!X.customElementsUsed || noCustom(s)) && (!X.mediaUsed || !mediaNear(s)) && !(X.mirrors && nearList(s))
  && (!X.framed || ((!self || !['iframe', 'frame', 'object', 'embed'].includes(s.local)) && hByTags(s.id, 'iframe frame object embed').length === 0));
/** Does something in here have a transition or an animation of a style sheet? */
const movesIn = (id) => [...X.moving].some((r) => r.el.id === id || hContains(id, r.el.id));
/** Is a pointer over something in here? */
const pointed = (id) => X.pointedAt.some((x) => hContains(id, x));
const noCustom = (s) => faces.size === 0 && customIn(s.id).length === 0;
/** A style or a script got other children. */
const oddParent = (s) => { if (s.local === 'style' || s.local === 'script') elementChildrenChanged(s); };

/** "Insert" `node` (state) into `parent` before `before` (node number or null). */
function insertNode(node, parent, before, silent) {
  const isFragment = node.k === FRAGMENT;
  const ids = isFragment ? hChildren(node.id) : [node.id];
  if (ids.length === 0) return;
  if (isFragment) {
    for (const id of ids) removeNode(S(wrap(id)), true);
    if (X.observing) queueTree(node, [], wrapAll(ids.slice()), null, null);
  }
  if (before !== null && liveRanges.length) {
    const i = hIndex(before), n = ids.length;
    rangesIn([parent.id], (r) => {
      if (r.sc === parent.id && r.so > i) r.so += n;
      if (r.ec === parent.id && r.eo > i) r.eo += n;
    });
  }
  const previous = before !== null ? hPrev(before) : hLast(parent.id);
  const doc = hOwner(parent.id);
  for (const id of ids) {
    if (hOwner(id) !== doc || (!isFragment && hParent(id) !== null)) adoptInto(S(wrap(id)), doc);
    hInsert(parent.id, id, before);
  }
  X.version++;
  if (!silent && X.observing) queueTree(parent, wrapAll(ids.slice()), [], wrap(previous), wrap(before));
  inserted(ids, parent);
  if (X.backup.length) settleReactions();
}

const AT_WORK = 'script iframe frame details dialog link style object embed image input video selectedcontent animate set animateTransform animateMotion';
/** What happens after nodes got a new parent: custom elements, scripts. */
function inserted(ids, parent) {
  childrenChanged(parent);
  if (X.choices || parent.local === 'select' || parent.local === 'optgroup') choicesArrived(ids);
  if (X.autoSeen) autoArrived(ids.filter((id) => hKind(id) === ELEMENT));
  if (ALL && (X.mediaUsed || isMedia(parent))) mediaInserted(ids, parent);
  if (!X.customElementsUsed && !X.shadowsUsed && !X.mirrors && ids.length === 1 && hFirst(ids[0]) === null) {
    // One node alone, the usual case: only a script or a frame has something to do.
    const w = wrappers[ids[0]], l = w ? S(w).local : undefined;
    if ((!X.policed || l === undefined) && l !== 'meta' && l !== 'script' && l !== 'iframe' && l !== 'frame' && l !== 'details' && l !== 'dialog' && l !== 'link' && l !== 'object' && l !== 'embed' && l !== 'image' && l !== 'video' && l !== MIRROR && !(l === 'input' && inputType(S(w)) === 'image') && !TIMED.has(l)) return;
  }
  if (!X.customElementsUsed && !ids.some((id) => hKind(id) === ELEMENT)) return;
  if (!connected(parent)) return;
  if (X.policed) policedNodes(ids); else for (const id of ids) if (hKind(id) === ELEMENT && (hName(id)[2] === 'meta' || (hFirst(id) !== null && hByTag(id, 'meta').length > 0))) { policedNodes(ids); break; }
  // Scripts and frames start in tree order, when every node is already in its place ("post-connection steps").
  const todo = [];
  const look = (id) => {
    const name = hName(id)[2];
    if (name === 'script' || name === 'iframe' || name === 'frame' || name === 'details' || name === 'dialog' || name === 'link' || name === 'object' || name === 'embed' || name === 'image' || (ALL && name === 'video' && hAttr(id, 'poster') !== null) || name === 'style' || name === MIRROR || (X.mirrors && name === 'option') || TIMED.has(name) || (ALL && name === 'input' && lower(hAttr(id, 'type') ?? '') === 'image')) todo.push(id);
  };
  for (const id of ids) {
    if (hKind(id) !== ELEMENT) continue;
    if (X.shadowsUsed) shadowInclusive(id).forEach(look);
    else if (hFirst(id) === null) look(id);
    else { look(id); hByTags(id, X.mirrors ? AT_WORK + ' option' : AT_WORK).forEach((x) => { if (hName(x)[2] === 'input' || hName(x)[2] === 'video') look(x); else todo.push(x); }); }
  }
  if (X.mirrors || todo.some((id) => hName(id)[2] === MIRROR)) { X.mirrors = true; mirrorsCame(ids, parent); }
  for (const id of todo) {
    const s = S(wrap(id));
    if (s.local === 'script') runInsertedScript(s);
    else if (s.local === 'details') detailsArrived(s, false);
    else if (s.local === 'dialog') dialogArrived(s);
    else if (s.local === MIRROR || s.local === 'option') mirrorThere(s);
    else if (s.local === 'style') styleLoads(s);
    else if (ALL && (s.local === 'link' || s.local === 'input' || s.local === 'video' || s.local === 'image')) fileArrived(s);
    else if (TIMED.has(s.local)) { if (s.ns === SVG) smilArrived(s); } else if (s.local === 'object' || s.local === 'embed') { if (isPlug(s)) plugChanged(s); }
    else if (connected(s)) createFrame(s);
  }
  if (X.customElementsUsed) for (const id of ids) if (hKind(id) === ELEMENT) reactConnected(id);
}

/** Something left the page: the transitions and animations in it stop. */
const motionGone = () => { for (const w of X.windows) S(w).api.motionGone?.(); };
/** What had the focus went away: nothing has it now. */
function focusGone() { const d = focusedDoc(), a = d.active; if (a && !connected(a)) { d.active = null; hFocus(null, false); if (X.lostAt?.[0] === d) d.lastAt = X.lostAt[1]; } X.lostAt = undefined; }
/** What has the focus is about to be put elsewhere in the page: it leaves the page for a moment, so it loses the focus. */
function focusMoved(node) { const d = focusedDoc(), a = d.active; if (a && includesShadow(node, a)) { d.active = null; hFocus(null, false); } }
/** "Remove" a node (state) from its parent. */
function removeNode(node, silent) {
  // (A wheel transaction ends when its target leaves its place.)
  if (X.wheelTx && hContains(node.id, S(X.wheelTx.target).id)) X.wheelTx = null;
  // (When the keys are used again, they go on from where the one that had the focus was.)
  if (X.focusCount && node.k === ELEMENT) {
    const d = focusedDoc(), a = d.active;
    if (a && a.k === ELEMENT && includesShadow(node, a)) { const p = hPrev(node.id); X.lostAt = [d, S(wrap(p === null ? hParent(node.id) : hNodesIn(p).at(-1) ?? p))]; }
  }
  const { id } = node;
  if (X.opaqueFields?.size && connected(node)) fieldsGone(id);
  if (quiet(node, true)) {
    const p = hRemove(id);
    if (p === null) return;
    X.version++;
    const w = wrappers[p];
    if (w !== undefined) { const s = S(w); if (s.local === 'style') s.sheet = null; }
    if (X.focusCount) focusGone();
    return;
  }
  const parent = hParent(id);
  if (parent === null) return;
  for (const f of X.deepPicks) f(node, parent, hIndex(id));
  if (liveRanges.length) {
    const i = hIndex(id), below = hNodesIn(id);
    below.push(parent);
    rangesIn(below, (r) => {
      if (hContains(id, r.sc)) { r.sc = parent; r.so = i; } else if (r.sc === parent && r.so > i) r.so--;
      if (hContains(id, r.ec)) { r.ec = parent; r.eo = i; } else if (r.ec === parent && r.eo > i) r.eo--;
    });
  }
  if (liveIterators.length) eachLive(liveIterators, (it) => iteratorRemoving(it, id));
  const previous = hPrev(id), next = hNext(id);
  const wasConnected = X.customElementsUsed && connected(node);
  hRemove(id);
  X.version++;
  if (X.observing) {
    stillWatched(node, parent);
    if (!silent) queueTree(S(wrap(parent)), [], [node.self], wrap(previous), wrap(next));
  }
  if (X.shadowsUsed && node.k === ELEMENT && rootState(S(wrap(parent))).host) slotsRemoved(node);
  if (X.mirrors) linesLeft(node, parent);
  if (X.focusCount) focusGone();
  if (X.moving.size) motionGone();
  if (X.framed) framesRemoved(id);
  if (X.mediaUsed) mediaRemoved(id, S(wrap(parent)), next);
  if (X.openUsed) openRemoved(id, hOwner(parent));
  if (X.pointedAt.length !== 0 && pointed(id)) X.pointedGone();
  if (wasConnected) { reactDisconnected(id); if (X.backup.length) settleReactions(); }
  childrenChanged(S(wrap(parent)), true);
}

/** Transient observers: what was removed from `parent` (number) is still watched until the next delivery. */
function stillWatched(node, parent) {
  for (let p = S(wrap(parent)); p; p = hParent(p.id) === null ? null : S(wrap(hParent(p.id)))) {
    if (p.observers) for (const r of p.observers) if (r.options.subtree) { addRegistered(node, { observer: r.observer, options: r.options, source: r.source ?? r }); r.observer.following = true; pending.add(r.observer); queueNotify(); }
  }
}

function preInsert(node, parent, child) {
  if (X.focusCount && node.k === ELEMENT && hParent(node.id) !== null) focusMoved(node);
  if ((!X.shadowsUsed || (hLight(parent.id) && (hParent(node.id) === null || hLight(node.id)))) && (child === null || liveRanges.length === 0) && !((X.openUsed || (X.pointedAt.length !== 0 && pointed(node.id)) || (X.moving.size !== 0 && movesIn(node.id))) && hParent(node.id) !== null) && !(X.mirrors && (nearList(parent) || nearList(node)))) {
    const custom = X.customElementsUsed, free = !X.framed && X.observing === 0 && liveRanges.length === 0 && liveIterators.length === 0;
    const done = hPlace(parent.id, node.id, child === null ? null : child.id, free && (!custom || noCustom(node)), custom);
    if (done !== 0) {
      X.version++;
      if (X.observing) queueTree(parent, [node.self], [], wrap(hPrev(node.id)), child === null ? null : child.self);
      if (custom && node.k === ELEMENT) aboutForms(node.id);
      if (done === 2 || (custom && (node.is ?? null) !== null)) { inserted([node.id], parent); if (X.backup.length) settleReactions(); } else { oddParent(parent); if (X.choices || parent.local === 'select' || parent.local === 'optgroup') choicesArrived([node.id]); if (X.autoSeen && node.k === ELEMENT) autoArrived([node.id]); if (ALL && isMedia(parent)) mediaInserted([node.id], parent); }
      return node.self;
    }
  }
  checkInsert(parent, node, child, false);
  let before = child ? child.id : null;
  if (before === node.id) before = hNext(node.id);
  // The old parent first, so that its record comes before the new one's.
  if (node.k !== FRAGMENT) adoptInto(node, hOwner(parent.id));
  insertNode(node, parent, before);
  return node.self;
}

function replaceChild(parent, node, child) {
  checkInsert(parent, node, child, true);
  let next = hNext(child.id);
  if (next === node.id) next = hNext(node.id);
  const previous = hPrev(child.id);
  if (node.k !== FRAGMENT) adoptInto(node, hOwner(parent.id));
  const removed = hParent(child.id) !== null ? [child.self] : [];
  if (removed.length) removeNode(child, true);
  const added = node.k === FRAGMENT ? wrapAll(hChildren(node.id)) : [node.self];
  insertNode(node, parent, next, true);
  if (X.observing) queueTree(parent, added, removed, wrap(previous === node.id ? hPrev(node.id) : previous), wrap(next));
  return child.self;
}

function replaceAll(node, parent) {
  if ((node === null || node.k === FRAGMENT) && parent.k !== DOCUMENT && quiet(parent, false) && (node === null || !X.customElementsUsed || customIn(node.id).length === 0)) {
    // (Nothing to run inside: the parser's scripts never do, and there are no frames.)
    const odd = node !== null && (hByTags(node.id, ALL ? 'script iframe frame link meta object embed audio video source track selectedcontent' : 'script iframe frame meta selectedcontent').length !== 0 || (X.policed && hUnderPolicy(node.id).length !== 0));
    if (!odd && hPour(node === null ? null : node.id, parent.id)) { X.version++; oddParent(parent); if (X.autoSeen && node !== null) autoArrived([parent.id]); return; }
  }
  const removed = hChildren(parent.id);
  const added = node === null ? [] : node.k === FRAGMENT ? wrapAll(hChildren(node.id)) : [node.self];
  for (const id of removed) removeNode(S(wrap(id)), true);
  if (node) insertNode(node, parent, null, true);
  if (X.observing && (added.length || removed.length)) queueTree(parent, added, wrapAll(removed), null, null);
}
function newText(doc, data) {
  const id = hCreate(doc, TEXT, data);
  if (X.framed) return S(wrap(id));
  const o = oCreate(Text.prototype), s = { k: TEXT, id, self: o, listeners: null };
  keepWrapper(id, o);
  brand(o, s);
  return s;
}
function setTextContent(s, v) {
  if (s.k !== DOCUMENT && quiet(s, false)) { hSetText(s.id, v); X.version++; oddParent(s); return; }
  replaceAll(v === '' ? null : newText(hOwner(s.id), v), s);
}

/** "Convert nodes into a node": strings become text; several nodes become a fragment. */
function nodesArg(args, doc) {
  if (args.length === 1) { const a = args[0]; return branded(a) && S(a).k !== undefined ? S(a) : newText(doc, str(a)); }
  const list = [];
  for (let i = 0; i < args.length; i++) list.push(branded(args[i]) && S(args[i]).k !== undefined ? S(args[i]) : str(args[i]));
  for (let i = 0; i < list.length; i++) if (typeof list[i] === 'string') list[i] = newText(doc, list[i]);
  if (list.length === 1) return list[0];
  const f = S(wrap(hCreate(doc, FRAGMENT)));
  for (const n of list) preInsert(n, f, null);
  return f;
}

// ---- MutationObserver

const { pending } = X;

class MutationRecord {
  constructor() { illegal(); }
  get type() { return S(this).type; }
  get target() { return S(this).target; }
  // (The lists are made when a script asks for them; the records of one change share them.)
  get addedNodes() { const l = S(this).lists; return (l.addedList ??= staticList(l.added)); }
  get removedNodes() { const l = S(this).lists; return (l.removedList ??= staticList(l.removed)); }
  get previousSibling() { return S(this).previous; }
  get nextSibling() { return S(this).next; }
  get attributeName() { return S(this).attribute; }
  get attributeNamespace() { return S(this).attributeNs; }
  get oldValue() { return S(this).old; }
}
idl(MutationRecord);

class MutationObserver {
  constructor(callback) {
    if (arguments.length < 1) few(1, arguments.length);
    if (typeof callback !== 'function') throw new TypeError('The callback is not a function');
    brand(this, { callback, nodes: new Set(), records: [], self: this, order: X.serial++ });
  }
  observe(target, options) {
    if (arguments.length < 1) few(1, arguments.length);
    const m = S(this), t = nodeArg(target), d = dict(options);
    const o = {
      childList: !!d.childList, subtree: !!d.subtree, attributes: d.attributes === undefined ? undefined : !!d.attributes,
      characterData: d.characterData === undefined ? undefined : !!d.characterData, attributeOldValue: d.attributeOldValue === undefined ? undefined : !!d.attributeOldValue,
      characterDataOldValue: d.characterDataOldValue === undefined ? undefined : !!d.characterDataOldValue,
      attributeFilter: d.attributeFilter === undefined ? undefined : Array.from(d.attributeFilter, str),
    };
    if ((o.attributeOldValue !== undefined || o.attributeFilter) && o.attributes === undefined) o.attributes = true;
    if (o.characterDataOldValue !== undefined && o.characterData === undefined) o.characterData = true;
    if (!o.childList && !o.attributes && !o.characterData) throw new TypeError('Nothing to observe');
    if (o.attributeOldValue && !o.attributes || o.attributeFilter && !o.attributes || o.characterDataOldValue && !o.characterData) throw new TypeError('The options do not agree');
    const old = t.observers?.find((r) => r.observer === m && !r.source);
    if (old) {
      for (const n of m.nodes) n.observers = n.observers.filter((r) => r.source !== old);
      old.options = o;
      return;
    }
    addRegistered(t, { observer: m, options: o, source: null });
    if (X.observing++ === 0) hWatch(2);
  }
  disconnect() {
    const m = S(this);
    for (const n of m.nodes) {
      n.observers = n.observers.filter((r) => { if (r.observer === m && !r.source) X.observing--; return r.observer !== m; });
    }
    m.nodes = new Set();
    m.records = [];
  }
  takeRecords() { const m = S(this), r = m.records; m.records = []; return r; }
}
idl(MutationObserver);
oPut(win, 'WebKitMutationObserver', MutationObserver, true, undefined, true);

function addRegistered(node, r) {
  (node.observers ??= []).push(r);
  r.observer.nodes.add(node);
}
function queueTree(target, added, removed, previous, next) {
  if (added.length === 0 && removed.length === 0) return;
  queueRecord('childList', target, { added, removed, previous, next });
}
function queueRecord(type, target, info) {
  // Observers that want it, and for each one the old value or null.
  let interested = null;
  for (let { id } = target; id !== null; id = hParent(id)) {
    const w = wrappers[id];
    if (w === undefined) continue;
    const list = S(w).observers;
    if (list === undefined || list.length === 0) continue;
    for (let i = 0; i < list.length; i++) {
      const { observer, options: o } = list[i];
      if (id !== target.id && !o.subtree) continue;
      if (type === 'attributes' && (!o.attributes || (o.attributeFilter && (info.attributeNs !== null || !o.attributeFilter.includes(info.attribute))))) continue;
      if (type === 'characterData' && !o.characterData) continue;
      if (type === 'childList' && !o.childList) continue;
      const wantsOld = (type === 'attributes' && o.attributeOldValue) || (type === 'characterData' && o.characterDataOldValue);
      interested ??= new Map();
      if (wantsOld) interested.set(observer, info.old); else if (!interested.has(observer)) interested.set(observer, null);
    }
  }
  if (interested === null) return;
  const lists = { added: info.added ?? [], removed: info.removed ?? [], addedList: undefined, removedList: undefined };
  for (const [observer, old] of interested) {
    observer.records.push(brand(oCreate(MutationRecord.prototype), {
      type, target: target.self, lists, previous: info.previous ?? null, next: info.next ?? null, attribute: info.attribute ?? null,
      attributeNs: info.attributeNs ?? null, old,
    }));
    pending.add(observer);
  }
  queueNotify();
}
const queueNotify = () => { if (!X.notifyQueued) { X.notifyQueued = true; microtask(notifyObservers); } };
function notifyObservers() {
  X.notifyQueued = false;
  const list = [...pending];
  pending.clear();
  const slots = X.signalSlots;
  X.signalSlots = [];
  for (const m of list.sort((a, b) => (a.order ?? 0) - (b.order ?? 0))) {
    const records = m.records;
    m.records = [];
    // What only followed removed nodes until now ends here.
    if (m.following) {
      m.following = false;
      for (const n of m.nodes) {
        if (n.observers.some((r) => r.source && r.observer === m)) n.observers = n.observers.filter((r) => !(r.source && r.observer === m));
        if (!n.observers.some((r) => r.observer === m)) m.nodes.delete(n);
      }
    }
    if (records.length) try { rApply(m.callback, m.self, [records, m.self]); } catch (x) { reportException(x, homeOf(m.callback)); }
  }
  for (const s of slots) dispatch(s, s.self, makeEvent(Event, 'slotchange', { bubbles: true }));
}
const resolved = Promise.resolve(), then = Promise.prototype.then;
const microtask = (f) => { rApply(then, resolved, [f]); };

// ---- NodeList, HTMLCollection

class NodeList {
  constructor() { illegal(); }
  get length() { return listSize(S(this)); }
  item(i) { if (arguments.length < 1) few(1, arguments.length); return listAt(S(this), i >>> 0) ?? null; }
}
for (const key of ['entries', 'forEach', 'keys', 'values']) oPut(NodeList.prototype, key, Array.prototype[key], true, true, true);
idl(NodeList);
oPut(NodeList.prototype, Symbol.iterator, Array.prototype.values, true, undefined, true);
class RadioNodeList extends NodeList {
  get value() { for (const x of listItems(S(this))) if (S(x).local === 'input' && x.type === 'radio' && x.checked) return x.getAttribute('value') ?? 'on'; return ''; }
  set value(v) { for (const x of listItems(S(this))) if (S(x).local === 'input' && x.type === 'radio' && x.value === str(v)) { x.checked = true; return; } }
}
idl(RadioNodeList);

/** The nodes of a list; a live one keeps them until the tree changes. */
/** The node numbers of a live list. `s.tree` = attributes do not matter for it. */
function listIds(s) {
  const now = s.tree ? X.version - X.attrs : X.version;
  if (s.version !== now) { s.version = now; s.ids = s.compute(); s.items = null; }
  return s.ids;
}
/** All its nodes; `listAt` and `listSize` make no wrappers for the others. */
function listItems(s) { if (s.compute) { const ids = listIds(s); s.items ??= wrapAll(ids.slice()); } return s.items; }
function listAt(s, i) { if (!s.compute) return s.items[i]; const ids = listIds(s); return i < ids.length ? wrap(ids[i]) : undefined; }
const listSize = (s) => (s.compute ? listIds(s) : s.items).length;
const nodeListHandler = listHandler({ items: listItems, at: listAt, size: listSize });
newRealm.lists(nodeListHandler, X, wrappers); newRealm.lists(oGetDesc(NodeList.prototype, 'length').get);
const staticList = (items) => makeList(NodeList.prototype, nodeListHandler, { items });
const liveList = (compute, tree = false) => makeList(NodeList.prototype, nodeListHandler, { items: null, ids: [], compute, version: -1, tree });

class HTMLCollection {
  constructor() { illegal(); }
  get length() { return listSize(S(this)); }
  item(i) { if (arguments.length < 1) few(1, arguments.length); return listAt(S(this), i >>> 0) ?? null; }
  namedItem(name) { if (arguments.length < 1) few(1, arguments.length); return namedInCollection(S(this), str(name)) ?? null; }
}
idl(HTMLCollection);
oPut(HTMLCollection.prototype, Symbol.iterator, Array.prototype.values, true, undefined, true);
function namedInCollection(s, name) {
  if (name === '') return undefined;
  for (const x of listItems(s)) {
    const e = S(x);
    if (hAttr(e.id, 'id') === name || (e.ns === HTML && hAttr(e.id, 'name') === name)) return x;
  }
  return undefined;
}
const collectionHandler = listHandler({
  items: listItems, at: listAt, size: listSize, named: namedInCollection,
  names(s) {
    const out = [];
    for (const x of listItems(s)) {
      const e = S(x), id = hAttr(e.id, 'id'), name = e.ns === HTML ? hAttr(e.id, 'name') : null;
      if (id && !out.includes(id)) out.push(id);
      if (name && !out.includes(name)) out.push(name);
    }
    return out;
  },
});
newRealm.lists(collectionHandler, X, wrappers); newRealm.lists(oGetDesc(HTMLCollection.prototype, 'length').get);
const collection = (compute, proto = HTMLCollection.prototype, tree = false) => makeList(proto, collectionHandler, { items: null, ids: [], compute, version: -1, tree });
const elementChildren = (id) => hKids(id);

// ---- Node

class Node extends EventTarget {
  constructor() { illegal(); }
  get nodeType() { return N(this).k; }
  get nodeName() {
    const s = N(this);
    switch (s.k) {
      case ELEMENT: return tagName(s);
      case ATTRIBUTE: return qualified(s);
      case TEXT: return '#text';
      case CDATA: return '#cdata-section';
      case PI: case DOCTYPE: return hName(s.id)[2];
      case COMMENT: return '#comment';
      case DOCUMENT: return '#document';
      default: return '#document-fragment';
    }
  }
  get baseURI() { return baseUrl(docState(N(this))); }
  get isConnected() { return connected(N(this)); }
  get ownerDocument() { const s = N(this); return s.k === DOCUMENT ? null : s.k === ATTRIBUTE ? attrDoc(s) : wrap(hOwner(s.id)); }
  getRootNode(options) {
    const s = N(this), d = dict(options);
    if (s.k === ATTRIBUTE) return this;
    return (d.composed ? shadowRootState(s) : rootState(s)).self;
  }
  get parentNode() { const { id } = S(this); return id === undefined ? (N(this), null) : wrap(hParent(id)); }
  get parentElement() {
    const s = N(this), p = s.k === ATTRIBUTE ? null : hParent(s.id);
    return p !== null && hKind(p) === ELEMENT ? wrap(p) : null;
  }
  hasChildNodes() { const s = N(this); return s.k !== ATTRIBUTE && hFirst(s.id) !== null; }
  get childNodes() { const s = N(this); return (s.childList ??= liveList(() => (s.k === ATTRIBUTE ? [] : hChildren(s.id)), true)); }
  get firstChild() { const { id } = S(this); return id === undefined ? (N(this), null) : wrap(hFirst(id)); }
  get lastChild() { const s = N(this); return s.k === ATTRIBUTE ? null : wrap(hLast(s.id)); }
  get previousSibling() { const s = N(this); return s.k === ATTRIBUTE ? null : wrap(hPrev(s.id)); }
  get nextSibling() { const { id } = S(this); return id === undefined ? (N(this), null) : wrap(hNext(id)); }
  get nodeValue() {
    const s = N(this);
    if (s.k === ATTRIBUTE) return attrValue(s);
    return s.k === TEXT || s.k === CDATA || s.k === COMMENT || s.k === PI ? hData(s.id) : null;
  }
  set nodeValue(v) {
    const s = N(this), t = v === null ? '' : str(v);
    if (s.k === ATTRIBUTE) setAttrValue(s, t);
    else if (s.k === TEXT || s.k === CDATA || s.k === COMMENT || s.k === PI) setCharData(s, t);
  }
  get textContent() {
    const s = N(this);
    if (s.k === FRAGMENT || s.k === ELEMENT) return hText(s.id);
    return this.nodeValue;
  }
  set textContent(v) {
    const s = N(this), t = v === null || v === undefined ? '' : str(v);
    if (s.k === FRAGMENT || s.k === ELEMENT) setTextContent(s, t);
    else if (s.k !== DOCUMENT && s.k !== DOCTYPE) this.nodeValue = t;
  }
  normalize() {
    const s = N(this);
    if (s.k === ATTRIBUTE) return;
    const texts = [];
    const walk = (id) => { for (const c of hChildren(id)) { const k = hKind(c); if (k === TEXT) texts.push(c); else if (k === ELEMENT) walk(c); } };
    walk(s.id);
    for (const id of texts) {
      if (hParent(id) === null) continue;
      const t = S(wrap(id));
      let data = hData(id);
      if (data === '') { removeNode(t); continue; }
      const run = [];
      for (let n = hNext(id); n !== null && hKind(n) === TEXT; n = hNext(n)) run.push(n);
      if (run.length === 0) continue;
      let length = data.length;
      replaceData(t, length, 0, run.map(hData).join(''));
      for (const n of run) {
        const parent = hParent(n), i = hIndex(n), from = length;
        rangesIn([n, parent], (r) => {
          if (r.sc === n) { r.sc = id; r.so += from; } else if (r.sc === parent && r.so === i) { r.sc = id; r.so = from; }
          if (r.ec === n) { r.ec = id; r.eo += from; } else if (r.ec === parent && r.eo === i) { r.ec = id; r.eo = from; }
        });
        length += hData(n).length;
      }
      for (const n of run) removeNode(S(wrap(n)));
    }
  }
  cloneNode(deep = false) {
    const s = N(this);
    if (s.host) fail('NotSupportedError', 'A shadow root cannot be cloned');
    return cloneNode(s, null, !!deep).self;
  }
  isEqualNode(other) { if (arguments.length < 1) few(1, arguments.length); const s = N(this), o = nodeOrNull(other); return o !== null && equalNodes(s, o); }
  isSameNode(other) { if (arguments.length < 1) few(1, arguments.length); const s = N(this), o = nodeOrNull(other); return s === o; }
  compareDocumentPosition(other) {
    if (arguments.length < 1) few(1, arguments.length);
    let a = nodeArg(other), b = N(this);
    if (a === b) return 0;
    let attr1 = null, attr2 = null;
    if (a.k === ATTRIBUTE) { attr1 = a; a = a.el; }
    if (b.k === ATTRIBUTE) {
      attr2 = b; b = b.el;
      if (attr1 && a && a === b) {
        for (const x of elementAttrs(b)) {
          if (sameAttr(x, attr1)) return 32 + 2;
          if (sameAttr(x, attr2)) return 32 + 4;
        }
      }
    }
    const order = a && b ? (a === b ? 0 : hOrder(a.id, b.id)) : null;
    if (order === null) return 1 + 32 + (nodeSerial(attr1 ?? a) < nodeSerial(attr2 ?? b) ? 2 : 4);
    if ((a !== b && hContains(a.id, b.id) && !attr1) || (a === b && attr2)) return 8 + 2;
    if ((a !== b && hContains(b.id, a.id) && !attr2) || (a === b && attr1)) return 16 + 4;
    return order < 0 ? 2 : 4;
  }
  contains(other) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = N(this), o = nodeOrNull(other);
    if (o === null) return false;
    if (s.k === ATTRIBUTE || o.k === ATTRIBUTE) return s === o;
    return hContains(s.id, o.id);
  }
  lookupPrefix(ns) {
    if (arguments.length < 1) few(1, arguments.length);
    const n = nsArg(ns), e = namespaceElement(N(this));
    if (n === null || e === null) return null;
    for (let id = e.id; id !== null && hKind(id) === ELEMENT; id = hParent(id)) {
      const [ens, prefix] = hName(id);
      if (ens === n && prefix !== null) return prefix;
      const a = hAttrs(id);
      for (let i = 0; i < a.length; i += 4) if (a[i + 1] === 'xmlns' && a[i + 3] === n) return a[i + 2];
    }
    return null;
  }
  lookupNamespaceURI(prefix) { if (arguments.length < 1) few(1, arguments.length); return locateNamespace(N(this), nsArg(prefix)); }
  isDefaultNamespace(ns) { if (arguments.length < 1) few(1, arguments.length); return locateNamespace(N(this), null) === nsArg(ns); }
  insertBefore(node, child) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = N(this), n = nodeArg(node), c = nodeOrNull(child);
    return preInsert(n, s, c);
  }
  appendChild(node) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if (s.k === undefined) throw new TypeError('Illegal invocation');
    return preInsert(nodeArg(node), s, null);
  }
  replaceChild(node, child) { if (arguments.length < 2) few(2, arguments.length); const s = N(this), n = nodeArg(node), c = nodeArg(child); return replaceChild(s, n, c); }
  removeChild(child) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = N(this), c = nodeArg(child);
    if (c.k === ATTRIBUTE || s.k === ATTRIBUTE || hParent(c.id) !== s.id) fail('NotFoundError', 'Not a child of this node');
    removeNode(c);
    return child;
  }
}
idl(Node, {
  constants: {
    ELEMENT_NODE: 1, ATTRIBUTE_NODE: 2, TEXT_NODE: 3, CDATA_SECTION_NODE: 4, ENTITY_REFERENCE_NODE: 5, ENTITY_NODE: 6, PROCESSING_INSTRUCTION_NODE: 7,
    COMMENT_NODE: 8, DOCUMENT_NODE: 9, DOCUMENT_TYPE_NODE: 10, DOCUMENT_FRAGMENT_NODE: 11, NOTATION_NODE: 12, DOCUMENT_POSITION_DISCONNECTED: 1,
    DOCUMENT_POSITION_PRECEDING: 2, DOCUMENT_POSITION_FOLLOWING: 4, DOCUMENT_POSITION_CONTAINS: 8, DOCUMENT_POSITION_CONTAINED_BY: 16,
    DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC: 32,
  },
});

/** Any consistent order between unrelated trees. */
const nodeSerial = (s) => (s === null ? -1 : s.id !== undefined ? hRootOf(s.id) : (s.serial ??= 1e9 + X.serial++));

function namespaceElement(s) {
  switch (s.k) {
    case ELEMENT: return s;
    case DOCUMENT: { const e = elementChildren(s.id)[0]; return e === undefined ? null : S(wrap(e)); }
    case DOCTYPE: case FRAGMENT: return null;
    case ATTRIBUTE: return s.el;
    default: { const p = hParent(s.id); return p !== null && hKind(p) === ELEMENT ? S(wrap(p)) : null; }
  }
}
function locateNamespace(s, prefix) {
  const e = namespaceElement(s);
  if (e === null) return null;
  if (prefix === 'xml') return XML;
  if (prefix === 'xmlns') return XMLNS;
  for (let id = e.id; id !== null && hKind(id) === ELEMENT; id = hParent(id)) {
    const [ns, p] = hName(id);
    if (ns !== null && p === prefix) return ns;
    const a = hAttrs(id);
    for (let i = 0; i < a.length; i += 4) {
      if (a[i] !== XMLNS) continue;
      if ((a[i + 1] === 'xmlns' && a[i + 2] === prefix) || (a[i + 1] === null && a[i + 2] === 'xmlns' && prefix === null)) return a[i + 3] === '' ? null : a[i + 3];
    }
  }
  return null;
}

/** "Clone a node" into the document `doc` (node number or null for its own). */
function cloneNode(s, doc, deep, fallback = null) {
  const d = doc ?? (s.k === ATTRIBUTE ? null : hOwner(s.id));
  if (deep && s.k !== ATTRIBUTE && s.k !== DOCUMENT && !X.shadowsUsed && !X.hiddenIs && !X.scopedUsed && (!X.customElementsUsed || customIn(s.id).length === 0)) {
    // The page copies the whole tree; only a few kinds of elements need more than that.
    const n = hSize(s.id);
    charge(n * 20);
    if (n < 100000) {
      const l = hClone(s.id, d);
      for (let i = 1; i < l.length; i += 2) {
        const c = S(wrap(l[i + 1])), from = wrappers[l[i]];
        parsedAttributes(c);
        if (from !== undefined) cloneFormState(S(from), c);
        if (CHECKED_FIELDS.has(c.local) && c.ns === HTML) fieldMade(c);
      }
      X.version++;
      if (ALL) filesIn(l[0]);
      return S(wrap(l[0]));
    }
  }
  if (s.k === ATTRIBUTE) return S(newAttr(doc === null ? attrDoc(s) : wrap(doc), s.ns, s.prefix, s.local, attrValue(s)));
  let copy;
  if (s.k === DOCUMENT) {
    const html = hIsHtml(s.id), id = newDoc(html);
    copy = { k: DOCUMENT };
    initDocument(copy, id);
    Object.assign(copy, { contentType: s.contentType, url: s.url, fallbackBase: s.fallbackBase, copiedBase: baseUrl(s), charset: s.charset, mode: s.mode, originOf: s.originOf ?? s });
    adoptWrapper(id, oCreate(html ? Document.prototype : XMLDocument.prototype), copy);
    if (Object.getPrototypeOf(s.self) === Document.prototype) oSetProto(copy.self, Document.prototype);
    if (s.reg !== undefined) giveRegistry(copy, s.reg);
  } else { copy = cloneSingle(s, d, fallback); if (ALL && copy.local === 'img') fileArrived(copy); }
  // Below an element without a registry on purpose nothing gets one.
  if (s.regKept && s.reg === null) fallback = null;
  if (deep) {
    const into = s.k === DOCUMENT ? copy.id : d;
    for (const c of hChildren(s.id)) {
      if (X.copying && notCopied(c)) continue;
      const x = cloneNode(S(wrap(c)), into, true, fallback);
      hInsert(copy.id, x.id, null);
    }
    if (s.k === ELEMENT && s.local === 'template' && s.ns === HTML) {
      const from = hContent(s.id), to = hContent(copy.id);
      if (from !== null && to !== null) for (const c of hChildren(from)) hInsert(to, cloneNode(S(wrap(c)), hOwner(to), true, fallback).id, null);
    }
    X.version++;
  }
  if (s.shadow && S(s.shadow).clonable) {
    const r = S(s.shadow);
    const nr = attachShadow(copy, { mode: r.mode, clonable: true, serializable: r.serializable, delegatesFocus: r.delegatesFocus, slotAssignment: r.slotAssignment }, X.scopedUsed ? cloneRegistry(r, S(wrap(d)), fallback) : undefined, r.regKept);
    if (r.regKept && r.reg === null) fallback = null;
    if (r.named !== undefined) declaredSheets(S(nr), r.named, S(wrap(d)));
    for (const c of hChildren(r.id)) if (!X.copying || !notCopied(c)) hInsert(S(nr).id, cloneNode(S(wrap(c)), d, true, fallback).id, null);
  }
  return copy;
}
function cloneSingle(s, d, fallback) {
  switch (s.k) {
    case ELEMENT: {
      const e = createElementIn(d, s.ns, s.prefix, s.local, s.is ?? hAttr(s.id, 'is'), false, X.scopedUsed ? cloneRegistry(s, S(wrap(d)), fallback) : undefined);
      if (s.regKept && e.reg === null) e.regKept = true;
      const a = hAttrs(s.id);
      for (let i = 0; i < a.length; i += 4) hSetAttr(e.id, a[i] ?? '', a[i + 1] ?? '', a[i + 2], a[i + 3]);
      if (a.length) parsedAttributes(e);
      cloneFormState(s, e);
      return e;
    }
    case DOCTYPE: { const [p, y] = hIds(s.id); return S(wrap(hCreate(d, DOCTYPE, hName(s.id)[2], p, y))); }
    case PI: return S(wrap(hCreate(d, PI, hName(s.id)[2], hData(s.id))));
    case FRAGMENT: return S(wrap(hCreate(d, FRAGMENT)));
    default: return S(wrap(hCreate(d, s.k, hData(s.id))));
  }
}

function equalNodes(a, b) {
  if (a === b) return true;
  if (a.k !== b.k) return false;
  if (a.k === ATTRIBUTE) return a.ns === b.ns && a.local === b.local && attrValue(a) === attrValue(b);
  return equalIds(a.id, b.id);
}
function equalIds(a, b) {
  const k = hKind(a);
  if (k !== hKind(b)) return false;
  if (k === ELEMENT) {
    const x = hName(a), y = hName(b);
    if (x[0] !== y[0] || x[1] !== y[1] || x[2] !== y[2]) return false;
    const p = hAttrs(a), q = hAttrs(b);
    if (p.length !== q.length) return false;
    for (let i = 0; i < p.length; i += 4) if (hAttrNs(b, p[i] ?? '', p[i + 2]) !== p[i + 3]) return false;
  } else if (k === DOCTYPE) {
    const x = hIds(a), y = hIds(b);
    return hName(a)[2] === hName(b)[2] && x[0] === y[0] && x[1] === y[1];
  } else if (k !== DOCUMENT && k !== FRAGMENT) {
    return hData(a) === hData(b) && (k !== PI || hName(a)[2] === hName(b)[2]);
  }
  const x = hChildren(a), y = hChildren(b);
  if (x.length !== y.length) return false;
  for (let i = 0; i < x.length; i++) if (!equalIds(x[i], y[i])) return false;
  return true;
}

// ---- CharacterData, Text, CDATASection, Comment, ProcessingInstruction

/** "Replace data"; offsets count UTF-16 units. */
function replaceData(s, offset, count, data) {
  if (offset === 0 && count === Infinity && X.observing === 0 && !X.shadowsUsed && liveRanges.length === 0) {
    hSetData(s.id, data);
    const p = s.k === TEXT ? hParent(s.id) : null, w = p === null ? undefined : wrappers[p];
    if (w !== undefined) oddParent(S(w));
    return;
  }
  const old = hData(s.id), length = old.length;
  if (offset > length) fail('IndexSizeError', `The offset ${offset} is larger than the node's length (${length}).`);
  if (offset + count > length) count = length - offset;
  if (X.observing) queueRecord('characterData', s, { old });
  hSetData(s.id, old.slice(0, offset) + data + old.slice(offset + count));
  if (liveRanges.length) {
    const id = s.id, n = data.length;
    rangesIn([id], (r) => {
      if (r.sc === id && r.so > offset) r.so = r.so <= offset + count ? offset : r.so + n - count;
      if (r.ec === id && r.eo > offset) r.eo = r.eo <= offset + count ? offset : r.eo + n - count;
    });
  }
  const p = hParent(s.id);
  if (p !== null && (s.k === TEXT || s.k === CDATA)) childrenChanged(S(wrap(p)));
}
const setCharData = (s, v) => replaceData(s, 0, Infinity, v);
function C(o) {
  const s = N(o);
  if (s.k !== TEXT && s.k !== CDATA && s.k !== COMMENT && s.k !== PI) throw new TypeError('Illegal invocation');
  return s;
}

class CharacterData extends Node {
  get data() { return hData(C(this).id); }
  set data(v) { setCharData(C(this), strNullEmpty(v)); }
  get length() { return hData(C(this).id).length; }
  substringData(offset, count) {
    if (arguments.length < 2) few(2, arguments.length);
    const d = hData(C(this).id), o = offset >>> 0, n = count >>> 0;
    if (o > d.length) fail('IndexSizeError', 'The offset is past the end');
    return d.slice(o, o + n);
  }
  appendData(data) { if (arguments.length < 1) few(1, arguments.length); const s = C(this); replaceData(s, hData(s.id).length, 0, str(data)); }
  insertData(offset, data) { if (arguments.length < 2) few(2, arguments.length); replaceData(C(this), offset >>> 0, 0, str(data)); }
  deleteData(offset, count) { if (arguments.length < 2) few(2, arguments.length); replaceData(C(this), offset >>> 0, count >>> 0, ''); }
  replaceData(offset, count, data) { if (arguments.length < 3) few(3, arguments.length); replaceData(C(this), offset >>> 0, count >>> 0, str(data)); }
}
class Text extends CharacterData {
  constructor(data = '') { return newCharacter(new.target, TEXT, str(data)); }
  splitText(offset) { if (arguments.length < 1) few(1, arguments.length); return splitText(C(this), offset >>> 0).self; }
  get wholeText() {
    const s = C(this), isText = (id) => id !== null && (hKind(id) === TEXT || hKind(id) === CDATA);
    let first = s.id, out = '';
    while (isText(hPrev(first))) first = hPrev(first);
    for (let id = first; isText(id); id = hNext(id)) out += hData(id);
    return out;
  }
  get assignedSlot() { const slot = assignedSlot(N(this)); return slot && S(rootState(S(slot)).self).mode === 'open' ? slot : null; }
}
class Comment extends CharacterData {
  constructor(data = '') { return newCharacter(new.target, COMMENT, str(data)); }
}
function newCharacter(target, k, data) {
  const id = hCreate(S(document).id, k, data);
  return adoptWrapper(id, oCreate(target.prototype), { k });
}
function splitText(s, offset) {
  const d = hData(s.id);
  if (offset > d.length) fail('IndexSizeError', 'The offset is past the end');
  const count = d.length - offset;
  const added = S(wrap(hCreate(hOwner(s.id), s.k, d.slice(offset))));
  const parent = hParent(s.id);
  if (parent !== null) {
    insertNode(added, S(wrap(parent)), hNext(s.id));
    const i = hIndex(s.id) + 1;
    rangesIn([s.id, parent], (r) => {
      if (r.sc === s.id && r.so > offset) { r.sc = added.id; r.so -= offset; } else if (r.sc === parent && r.so === i) r.so++;
      if (r.ec === s.id && r.eo > offset) { r.ec = added.id; r.eo -= offset; } else if (r.ec === parent && r.eo === i) r.eo++;
    });
  }
  replaceData(s, offset, count, '');
  return added;
}
class CDATASection extends Text { constructor() { illegal(); } }
class ProcessingInstruction extends CharacterData {
  get target() { return hName(N(this).id)[2]; }
  get sheet() { N(this); return null; }
  hasAttributes() { return instructionAttrs(PIs(this)).size > 0; }
  getAttributeNames() { return [...instructionAttrs(PIs(this)).keys()]; }
  getAttribute(name) { const s = PIs(this); if (arguments.length < 1) few(1, arguments.length); return instructionAttrs(s).get(str(name)) ?? null; }
  setAttribute(name, value) {
    const s = PIs(this);
    if (arguments.length < 2) few(2, arguments.length);
    const n = instructionName(name), v = str(value);
    if (/[^\t\n\r\x20-\ud7ff\ue000-\ufffd\u{10000}-\u{10ffff}]/u.test(v)) fail('InvalidCharacterError', 'The value has characters that XML does not allow');
    writeInstruction(s, instructionAttrs(s).set(n, v));
  }
  removeAttribute(name) { const s = PIs(this); if (arguments.length < 1) few(1, arguments.length); const m = instructionAttrs(s); if (m.delete(str(name))) writeInstruction(s, m); }
  toggleAttribute(name, force = undefined) {
    const s = PIs(this);
    if (arguments.length < 1) few(1, arguments.length);
    const n = instructionName(name), m = instructionAttrs(s);
    if (m.has(n)) { if (force !== undefined && force) return true; m.delete(n); writeInstruction(s, m); return false; }
    if (force !== undefined && !force) return false;
    writeInstruction(s, m.set(n, ''));
    return true;
  }
  hasAttribute(name) { const s = PIs(this); if (arguments.length < 1) few(1, arguments.length); return instructionAttrs(s).has(str(name)); }
}
/** The attributes of a processing instruction are written in its data: read there each time, written back when a script changes one. */
function PIs(o) { const s = N(o); if (s.k !== PI) throw new TypeError('Illegal invocation'); return s; }
function instructionAttrs(s) { const l = hPseudoAttrs(hData(s.id)), m = new Map(); for (let i = 0; i < l.length; i += 2) m.set(l[i], l[i + 1]); return m; }
function instructionName(name) { const n = str(name); if (!hValidName(n) || !n.isWellFormed()) fail('InvalidCharacterError', `'${n}' is not a valid attribute name`); return n; }
const PI_ESCAPES = { '&': '&amp;', '"': '&quot;', '<': '&lt;', '>': '&gt;' };
const writeInstruction = (s, m) => setCharData(s, [...m].map(([n, v]) => `${n}="${v.replace(/[&"<>]/g, (c) => PI_ESCAPES[c])}"`).join(' '));

class DocumentType extends Node {
  get name() { return hName(N(this).id)[2]; }
  get publicId() { return hIds(N(this).id)[0]; }
  get systemId() { return hIds(N(this).id)[1]; }
}

// ---- mixins

function mixin(classes, source) {
  for (const X of classes) {
    newRealm.mix(X.prototype, source);
  }
}
const CHILD_NODE = ['before', 'after', 'replaceWith', 'remove'];
mixin([CharacterData, DocumentType], {
  before(...nodes) { childBefore(N(this), nodes); },
  after(...nodes) { childAfter(N(this), nodes); },
  replaceWith(...nodes) { childReplace(N(this), nodes); },
  remove() { removeNode(N(this)); },
});
function childBefore(s, nodes) {
  const parent = hParent(s.id);
  if (parent === null) return;
  const inArgs = new Set(nodes.filter((n) => branded(n)).map((n) => S(n).id));
  let prev = hPrev(s.id);
  while (prev !== null && inArgs.has(prev)) prev = hPrev(prev);
  const p = S(wrap(parent)), node = nodesArg(nodes, hOwner(s.id));
  const before = prev === null ? hFirst(parent) : hNext(prev);
  preInsert(node, p, before === null ? null : S(wrap(before)));
}
function childAfter(s, nodes) {
  const parent = hParent(s.id);
  if (parent === null) return;
  const inArgs = new Set(nodes.filter((n) => branded(n)).map((n) => S(n).id));
  let next = hNext(s.id);
  while (next !== null && inArgs.has(next)) next = hNext(next);
  const node = nodesArg(nodes, hOwner(s.id));
  preInsert(node, S(wrap(parent)), next === null ? null : S(wrap(next)));
}
function childReplace(s, nodes) {
  const parent = hParent(s.id);
  if (parent === null) return;
  const inArgs = new Set(nodes.filter((n) => branded(n)).map((n) => S(n).id));
  let next = hNext(s.id);
  while (next !== null && inArgs.has(next)) next = hNext(next);
  const p = S(wrap(parent)), node = nodesArg(nodes, hOwner(s.id));
  if (hParent(s.id) === parent) replaceChild(p, node, s);
  else preInsert(node, p, next === null ? null : S(wrap(next)));
}
idl(CharacterData, { unscopables: CHILD_NODE });
idl(Text); idl(Comment); idl(CDATASection); idl(ProcessingInstruction);
idl(DocumentType, { unscopables: CHILD_NODE });

/** ParentNode: documents, fragments, elements. */
const PARENT_NODE = ['prepend', 'append', 'replaceChildren'];
const parentMixin = {
  get children() { const s = N(this); return (s.kids ??= collection(() => elementChildren(s.id), undefined, true)); },
  get firstElementChild() { let c = hFirst(N(this).id); while (c !== null && hKind(c) !== ELEMENT) c = hNext(c); return wrap(c); },
  get lastElementChild() { let c = hLast(N(this).id); while (c !== null && hKind(c) !== ELEMENT) c = hPrev(c); return wrap(c); },
  get childElementCount() { return elementChildren(N(this).id).length; },
  prepend(...nodes) { const s = N(this), n = nodesArg(nodes, hOwner(s.id)), f = hFirst(s.id); preInsert(n, s, f === null ? null : S(wrap(f))); },
  append(...nodes) { const s = N(this); preInsert(nodesArg(nodes, hOwner(s.id)), s, null); },
  replaceChildren(...nodes) { const s = N(this), n = nodesArg(nodes, hOwner(s.id)); checkInsert(s, n, null, false, true); replaceAll(n, s); },
  moveBefore(node, child) { if (arguments.length < 2) few(2, arguments.length); moveBefore(N(this), nodeArg(node), nodeOrNull(child)); },
  querySelector(selectors) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = N(this), t = str(selectors); if (t.includes(':')) freshFields(s, t); const r = hQuery(s.id, t, true);
    if (r === null) badSelector(selectors);
    return r.length ? wrap(r[0]) : null;
  },
  querySelectorAll(selectors) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = N(this), t = str(selectors); if (t.includes(':')) freshFields(s, t); const r = hQuery(s.id, t, false);
    if (r === null) badSelector(selectors);
    return staticList(wrapAll(r));
  },
};
const badSelector = (t) => fail('SyntaxError', str(t).trim() === '' ? 'The provided selector is empty.' : `'${str(t)}' is not a valid selector.`);

/** "Move": changes the place of a node without removing it (state is kept). */
function moveBefore(parent, node, child) {
  if (parent.k !== DOCUMENT && parent.k !== FRAGMENT && parent.k !== ELEMENT) fail('HierarchyRequestError');
  if (shadowRootState(parent) !== shadowRootState(node)) fail('HierarchyRequestError', 'The node can only move inside its own tree');
  for (let p = parent; ;) {
    if (hContains(node.id, p.id)) fail('HierarchyRequestError', 'The node contains the parent');
    const r = rootState(p);
    if (!r.host) break;
    p = S(r.host);
  }
  if (child && hParent(child.id) !== parent.id) fail('NotFoundError', 'The reference node is not a child of this node');
  if (node.k !== ELEMENT && node.k !== TEXT && node.k !== CDATA && node.k !== COMMENT && node.k !== PI) fail('HierarchyRequestError');
  if ((node.k === TEXT || node.k === CDATA) && parent.k === DOCUMENT) fail('HierarchyRequestError');
  if (parent.k === DOCUMENT && node.k === ELEMENT) checkInsert(parent, node, child, false);
  let before = child ? child.id : null;
  if (before === node.id) before = hNext(node.id);
  const oldParent = hParent(node.id);
  if (oldParent === null) fail('HierarchyRequestError');
  const previous = hPrev(node.id), next = hNext(node.id), i = hIndex(node.id);
  rangesIn([...hNodesIn(node.id), oldParent], (r) => {
    if (hContains(node.id, r.sc)) { r.sc = oldParent; r.so = i; } else if (r.sc === oldParent && r.so > i) r.so--;
    if (hContains(node.id, r.ec)) { r.ec = oldParent; r.eo = i; } else if (r.ec === oldParent && r.eo > i) r.eo--;
  });
  eachLive(liveIterators, (it) => iteratorRemoving(it, node.id));
  const moved = X.mirrors ? linesMoving(node, oldParent, parent.id) : null;
  // The line that a list shows stays chosen wherever it goes.
  if (node.k === ELEMENT) for (const id of [node.id, ...hByTag(node.id, 'option')]) if (hName(id)[2] === 'option') { const o = S(wrap(id)), l = selectOf(o); if (l && selectedIds(l).includes(id)) o.selected = true; }
  hRemove(node.id);
  if (before !== null) {
    const j = hIndex(before);
    rangesIn([parent.id], (r) => { if (r.sc === parent.id && r.so > j) r.so++; if (r.ec === parent.id && r.eo > j) r.eo++; });
  }
  const newPrevious = before !== null ? hPrev(before) : hLast(parent.id);
  hInsert(parent.id, node.id, before);
  X.version++;
  moved?.();
  if (X.customElementsUsed) reactMoved(node.id);
  if (oldParent !== parent.id) childrenChanged(S(wrap(oldParent)), true);
  if (X.shadowsUsed && node.k === ELEMENT && !rootState(parent).host) slotsRemoved(node);
  // (A script that gets text by a move does not run.)
  if (parent.local !== 'script') childrenChanged(parent);
  if (node.k === ELEMENT && (X.choices || parent.local === 'select' || parent.local === 'optgroup')) choicesArrived([node.id]);
  if (X.observing) {
    if (oldParent !== parent.id) stillWatched(node, oldParent);
    queueTree(S(wrap(oldParent)), [], [node.self], wrap(previous), wrap(next));
    queueTree(parent, [node.self], [], wrap(newPrevious), wrap(before));
  }
}

class DocumentFragment extends Node {
  constructor() { return adoptWrapper(hCreate(S(document).id, FRAGMENT), oCreate(new.target.prototype), { k: FRAGMENT }); }
  getElementById(id) { if (arguments.length < 1) few(1, arguments.length); const i = str(id); return i === '' ? null : firstById(N(this), i); }
}
const firstById = (s, id) => wrap(hFirstByAttr(s.id, 'id', id));
mixin([DocumentFragment], parentMixin);
idl(DocumentFragment, { unscopables: PARENT_NODE });
