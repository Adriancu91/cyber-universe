// Elements (DOM 4.9), attributes, DOMTokenList, shadow roots, the HTML element classes and their reflected attributes.

// ---- Attr: an attribute seen as a node. While it is on an element (`el`), the value lives in the page.

class Attr extends Node {
  get namespaceURI() { return A(this).ns; }
  get prefix() { return A(this).prefix; }
  get localName() { return A(this).local; }
  get name() { return qualified(A(this)); }
  get value() { return attrValue(A(this)); }
  set value(v) { setAttrValue(A(this), str(v)); }
  get ownerElement() { const s = A(this); return s.el ? s.el.self : null; }
  get specified() { A(this); return true; }
}
idl(Attr);
function A(o) { const s = S(o); if (s.k !== ATTRIBUTE) throw new TypeError('Illegal invocation'); return s; }
function newAttr(doc, ns, prefix, local, value) {
  if (X.framed && doc) { const h = homeApi(S(doc)); if (h) return h.newAttr(doc, ns, prefix, local, value); }
  const a = oCreate(Attr.prototype);
  return brand(a, { k: ATTRIBUTE, self: a, ns, prefix, local, value, el: null, doc, listeners: null });
}
const attrDoc = (s) => (s.el ? wrap(hOwner(s.el.id)) : s.doc);
const attrValue = (s) => (s.el ? hAttrNs(s.el.id, s.ns ?? '', s.local) ?? '' : s.value);
function setAttrValue(s, v) { if (s.el) changeAttr(s.el, s.ns, s.prefix, s.local, v); else s.value = v; }
const qualified = (s) => (s.prefix === null ? s.local : `${s.prefix}:${s.local}`);
const sameAttr = (a, b) => a === b;
const attrKey = (ns, local) => `${ns ?? ''}|${local}`;
/** The Attr object of an attribute that the element has. */
function attrNode(el, ns, prefix, local) {
  const map = (el.attrNodes ??= new Map()), key = attrKey(ns, local);
  let a = map.get(key);
  if (!a) {
    a = newAttr(null, ns, prefix, local, '');
    S(a).el = el;
    map.set(key, a);
  }
  return a;
}
function elementAttrs(el) {
  const l = hAttrs(el.id), out = [];
  for (let i = 0; i < l.length; i += 4) out.push(S(attrNode(el, l[i], l[i + 1], l[i + 2])));
  return out;
}
/** The first attribute with this qualified name: [ns, prefix, local, value] or null. */
function findAttr(el, name) {
  if (el.ns === HTML && isHtmlDoc(el)) name = lower(name);
  const l = hAttrs(el.id);
  for (let i = 0; i < l.length; i += 4) {
    if ((l[i + 1] === null ? l[i + 2] : `${l[i + 1]}:${l[i + 2]}`) === name) return [l[i], l[i + 1], l[i + 2], l[i + 3]];
  }
  return null;
}

/** Sets an attribute and does everything that follows from it. */
function changeAttr(el, ns, prefix, local, value) {
  attrDone(el, ns, local, hSetAttr(el.id, ns ?? '', prefix ?? '', local, value), value);
}
function attrDone(el, ns, local, old, value) {
  if (X.observing) queueRecord('attributes', el, { attribute: local, attributeNs: ns, old });
  X.version++; X.attrs++;
  if (ns === null && !X.customElementsUsed) {
    const m = knownAttrs.get(local) ?? attrMatters(local);
    if (m === 0) { if (!X.animates || el.ns !== SVG) return; }
    else if (m === 2) { if (faces.size) X.facesDirty = true; if (local !== 'id' && el.local === 'input' && el.ns === HTML) fieldAttribute(el, local, old, value); if (local === 'disabled' && X.focusCount) focusMayGo(); return; }
    else if (m === 3) { if (X.policed) styleChanged(el, value); if (el.style && !el.styleWriting) el.style.map = null; return; }
  }
  attributeChanged(el, ns, local, old, value);
}
/** Attributes that something else depends on; the others are only kept. */
const MATTERS = { __proto__: null };
for (const k of ['loading', 'slot', 'name', 'selected', 'src', 'srcdoc', 'srcset', 'href', 'rel', 'async', 'open', 'type', 'popover', 'popovertarget', 'commandfor', 'inert', 'nonce', 'blocking', 'media', 'width', 'height', 'data', 'classid', 'checked', 'value', 'multiple', 'min', 'max', 'step', 'alpha', 'colorspace', 'size', 'required', 'pattern', 'readonly', 'tabindex', 'contenteditable', 'hidden', 'autofocus', 'poster', 'as', 'crossorigin', 'imagesrcset', 'imagesizes']) MATTERS[k] = 1;
// (Only for form-associated custom elements; only for `style` objects.)
for (const k of ['disabled', 'form', 'id']) MATTERS[k] = 2;
MATTERS.style = 3;
const knownAttrs = new Map();
function attrMatters(local) {
  const m = MATTERS[local] ?? (local.startsWith('on') ? 1 : 0);
  if (knownAttrs.size < 1000) knownAttrs.set(local, m);
  return m;
}
function dropAttr(el, ns, local) {
  const old = hAttrNs(el.id, ns ?? '', local);
  if (old === null) return;
  if (X.observing) queueRecord('attributes', el, { attribute: local, attributeNs: ns, old });
  const a = el.attrNodes?.get(attrKey(ns, local));
  if (a) { const s = S(a); s.value = old; s.doc = wrap(hOwner(el.id)); s.el = null; el.attrNodes.delete(attrKey(ns, local)); }
  hRemoveAttr(el.id, ns ?? '', local);
  if (ns === null && local === 'is' && el.custom && el.custom.local !== el.custom.name) { el.is = el.custom.name; X.hiddenIs = true; }
  X.version++; X.attrs++;
  attributeChanged(el, ns, local, old, null);
}
/** In a page with a policy, a `style` attribute written as text may not count; what `element.style` writes does. */
function styleChanged(el, value) {
  if (el.styleWriting) { el.styleSeen = value; if (el.attrStopped) { el.attrStopped = false; hForbidStyle(el.id, false); } return; }
  attrStyle(el);
}
function attributeChanged(el, ns, local, old, value) {
  if (X.customElementsUsed && el.custom) { reactAttribute(el, ns, local, old, value); if (X.backup.length) settleReactions(); }
  if (el.ns === SVG && (ns === null || ns === XLINK)) svgAttribute(el, ns, local, value);
  if (ns !== null) return;
  if (el.refs && local.startsWith('aria-')) el.refs.delete(local);
  if (faces.size && (local === 'disabled' || local === 'form' || local === 'id')) X.facesDirty = true;
  // (Those that are not in the page are not looked after all the time.)
  if (X.customElementsUsed && local === 'disabled' && ns === null) { if (isFace(el)) watchFace(el); else if (el.local === 'fieldset' && el.ns === HTML && !connected(el)) for (const x of customIn(el.id)) if (isFaceId(x)) watchFace(S(wrappers[x])); }
  if (local === 'slot' || local === 'name') slotsChanged(el, local);
  if (local.length > 2 && local.startsWith('on')) handlerAttribute(el, local.slice(2), value);
  if (local === 'style') { if (X.policed) styleChanged(el, value); if (el.style && !el.styleWriting) el.style.map = null; }
  if (local === 'nonce') el.nonce = value ?? '';
  if (X.focusCount && (local === 'tabindex' || local === 'contenteditable' || local === 'hidden' || local === 'disabled' || local === 'inert')) focusMayGo();
  if (local === 'autofocus' && value !== null && (el.ns === HTML || el.ns === SVG)) { X.autoSeen = true; if (connected(el)) autoArrived([el.id]); }
  formAttribute(el, local, old, value);
}
const isHandlerName = new Set([...GLOBAL_HANDLERS, ...WINDOW_HANDLERS]);
function handlerAttribute(el, name, value) {
  if (!isHandlerName.has(name)) { if (el.ns === SVG && TIMED.has(el.local) && ['begin', 'end', 'repeat'].includes(name)) setHandler(el, el.self, name, value); return; }
  if (X.policed && value !== null && inlineStops(docState(el), el, 'script attribute', value)) return;
  if ((el.local === 'body' || el.local === 'frameset') && el.ns === HTML && REFLECTED_ON_WINDOW.has(name)) {
    const v = docState(el).view;
    if (v) setHandler(S(v), v, name, value);
    return;
  }
  if (!WINDOW_HANDLERS.includes(name)) setHandler(el, el.self, name, value);
}
/** Attributes written by the parser or by a clone: only the handlers matter. */
function parsedAttributes(el) {
  // (Once: a policy would be told twice.)
  if (X.policed) { if (el.handlersRead) return; el.handlersRead = true; }
  const a = hAttrs(el.id);
  for (let i = 0; i < a.length; i += 4) if (a[i] === null && a[i + 2].startsWith('on')) handlerAttribute(el, a[i + 2].slice(2), a[i + 3]);
}

class NamedNodeMap {
  constructor() { illegal(); }
  get length() { return hAttrs(S(this).el.id).length / 4; }
  item(i) { if (arguments.length < 1) few(1, arguments.length); return elementAttrs(S(this).el)[i >>> 0]?.self ?? null; }
  getNamedItem(name) { if (arguments.length < 1) few(1, arguments.length); const el = S(this).el, a = findAttr(el, str(name)); return a && attrNode(el, a[0], a[1], a[2]); }
  getNamedItemNS(ns, local) { if (arguments.length < 2) few(2, arguments.length); return S(this).el.self.getAttributeNodeNS(ns, local); }
  setNamedItem(attr) { if (arguments.length < 1) few(1, arguments.length); return setAttrNode(S(this).el, attr); }
  setNamedItemNS(attr) { if (arguments.length < 1) few(1, arguments.length); return setAttrNode(S(this).el, attr); }
  removeNamedItem(name) {
    if (arguments.length < 1) few(1, arguments.length);
    const el = S(this).el, a = findAttr(el, str(name));
    if (!a) fail('NotFoundError', 'No such attribute');
    const node = attrNode(el, a[0], a[1], a[2]);
    dropAttr(el, a[0], a[2]);
    return node;
  }
  removeNamedItemNS(ns, local) {
    if (arguments.length < 2) few(2, arguments.length);
    const el = S(this).el, n = nsArg(ns), l = str(local);
    if (hAttrNs(el.id, n ?? '', l) === null) fail('NotFoundError', 'No such attribute');
    const node = el.self.getAttributeNodeNS(n, l);
    dropAttr(el, n, l);
    return node;
  }
}
idl(NamedNodeMap);
oDefine(NamedNodeMap.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const attrMapHandler = listHandler({
  items: (s) => elementAttrs(s.el).map((a) => a.self),
  named: (s, name) => { if (s.el.ns === HTML && isHtmlDoc(s.el) && name !== lower(name)) return undefined; const a = findAttr(s.el, name); return a ? attrNode(s.el, a[0], a[1], a[2]) : undefined; },
  names: (s) => { const html = s.el.ns === HTML && isHtmlDoc(s.el); return [...new Set(elementAttrs(s.el).map(qualified))].filter((n) => !html || n === lower(n)); },
});
function setAttrNode(el, attr) {
  if (!branded(attr) || S(attr).k !== ATTRIBUTE) throw new TypeError('The argument is not an Attr');
  const a = S(attr);
  if (a.el && a.el !== el) fail('InUseAttributeError', 'The attribute is on another element');
  if (a.el === el) return attr;
  const old = hAttrNs(el.id, a.ns ?? '', a.local);
  let before = null;
  if (old !== null) {
    const l = hAttrs(el.id);
    for (let i = 0; i < l.length; i += 4) if (l[i] === a.ns && l[i + 2] === a.local) before = attrNode(el, l[i], l[i + 1], l[i + 2]);
    const b = S(before);
    b.value = old; b.doc = wrap(hOwner(el.id)); b.el = null;
    if (b.prefix !== a.prefix) {
      // The new attribute takes the place of the old one, with its own prefix.
      let from = 0;
      while (l[from] !== a.ns || l[from + 2] !== a.local) from += 4;
      for (let i = from; i < l.length; i += 4) hRemoveAttr(el.id, l[i] ?? '', l[i + 2]);
      for (let i = from; i < l.length; i += 4) hSetAttr(el.id, l[i] ?? '', (i === from ? a.prefix : l[i + 1]) ?? '', l[i + 2], l[i + 3]);
    }
  }
  (el.attrNodes ??= new Map()).set(attrKey(a.ns, a.local), attr);
  const value = a.value;
  a.el = el;
  changeAttr(el, a.ns, a.prefix, a.local, value);
  return before;
}

// ---- DOMTokenList

const tokens = (t) => hTokens(t);
const goodTokens = new Set();
const checkToken = (t) => { if (goodTokens.has(t)) return; badToken(t); if (goodTokens.size < 1000) goodTokens.add(t); };
const badToken = (t) => { if (t === '') fail('SyntaxError', 'Empty token'); if (/[\t\n\f\r ]/.test(t)) fail('InvalidCharacterError', `The token provided ('${t}') contains HTML space characters, which are not valid in tokens.`); };
const tokenSet = (s) => {
  const v = hAttr(s.el.id, s.attr) ?? '';
  if (s.text !== v) { s.text = v; s.items = tokens(v); }
  return s.items;
};
const without = (t, x) => { const i = t.indexOf(x); if (i < 0) return t; const out = t.slice(); out.splice(i, 1); return out; };
function updateTokens(s, list) {
  if (list.length === 0 && hAttr(s.el.id, s.attr) === null) return;
  const t = list.length === 1 ? list[0] : list.join(' ');
  changeAttr(s.el, null, null, s.attr, t);
  s.text = t; s.items = list;
}
class DOMTokenList {
  constructor() { illegal(); }
  get length() { return tokenSet(S(this)).length; }
  item(i) { if (arguments.length < 1) few(1, arguments.length); return tokenSet(S(this))[i >>> 0] ?? null; }
  contains(token) { if (arguments.length < 1) few(1, arguments.length); return tokenSet(S(this)).includes(str(token)); }
  add(...list) {
    const s = S(this);
    if (list.length === 1) { const x = str(list[0]); checkToken(x); const t = tokenSet(s); updateTokens(s, t.includes(x) ? t : t.concat([x])); return; }
    list = list.map(str); list.forEach(checkToken); const t = tokenSet(s).slice(); for (const x of list) if (!t.includes(x)) t.push(x); updateTokens(s, t);
  }
  remove(...list) {
    const s = S(this);
    if (list.length === 1) { const x = str(list[0]); checkToken(x); updateTokens(s, without(tokenSet(s), x)); return; }
    list = list.map(str); list.forEach(checkToken); updateTokens(s, tokenSet(s).filter((x) => !list.includes(x)));
  }
  toggle(token, force = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), x = str(token);
    checkToken(x);
    const t = tokenSet(s);
    if (t.includes(x)) {
      if (force === undefined || !force) { updateTokens(s, without(t, x)); return false; }
      return true;
    }
    if (force === undefined || force) { updateTokens(s, t.concat([x])); return true; }
    return false;
  }
  replace(token, newToken) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this), a = str(token), b = str(newToken);
    if (a === '' || b === '') fail('SyntaxError', 'Empty token');
    checkToken(a); checkToken(b);
    const t = tokenSet(s);
    if (!t.includes(a)) return false;
    const out = [];
    for (const x of t) { const y = x === a ? b : x; if (!out.includes(y)) out.push(y); }
    updateTokens(s, out);
    return true;
  }
  supports(token) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if (!s.supported) throw new TypeError('This list has no supported tokens');
    return s.supported.includes(lower(str(token)));
  }
  get value() { const s = S(this); return hAttr(s.el.id, s.attr) ?? ''; }
  set value(v) { const s = S(this); changeAttr(s.el, null, null, s.attr, str(v)); }
  toString() { return this.value; }
}
for (const key of ['entries', 'forEach', 'keys', 'values']) oDefine(DOMTokenList.prototype, key, { value: Array.prototype[key], writable: true, enumerable: true, configurable: true });
idl(DOMTokenList);
oDefine(DOMTokenList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const tokenHandler = listHandler({ items: tokenSet });
const tokenList = (el, attr, supported) => ((el.tokenLists ??= {})[attr] ??= makeList(DOMTokenList.prototype, tokenHandler, { el, attr, supported, text: null, items: [] }));

// ---- Element

const tagName = (s) => (s.tag ??= qualified(s), s.ns === HTML && isHtmlDoc(s) ? (s.tagUpper ??= upper(s.tag)) : s.tag);
function E(o) { const s = S(o); if (s.k !== ELEMENT) throw new TypeError('Illegal invocation'); return s; }

class Element extends Node {
  get namespaceURI() { return E(this).ns; }
  get prefix() { return E(this).prefix; }
  get localName() { return E(this).local; }
  get tagName() { return tagName(E(this)); }
  get id() { return hAttr(E(this).id, 'id') ?? ''; }
  set id(v) { changeAttr(E(this), null, null, 'id', str(v)); }
  get className() { return hAttr(E(this).id, 'class') ?? ''; }
  set className(v) { changeAttr(E(this), null, null, 'class', str(v)); }
  get classList() { return tokenList(E(this), 'class'); }
  set classList(v) { tokenList(E(this), 'class').value = v; }
  get slot() { return hAttr(E(this).id, 'slot') ?? ''; }
  set slot(v) { changeAttr(E(this), null, null, 'slot', str(v)); }
  hasAttributes() { return hAttrs(E(this).id).length > 0; }
  get attributes() { const s = E(this); return (s.attrMap ??= makeList(NamedNodeMap.prototype, attrMapHandler, { el: s })); }
  getAttributeNames() { const l = hAttrs(E(this).id), out = []; for (let i = 0; i < l.length; i += 4) out.push(l[i + 1] === null ? l[i + 2] : `${l[i + 1]}:${l[i + 2]}`); return out; }
  getAttribute(name) { if (arguments.length < 1) few(1, arguments.length); return hGetAttr(E(this).id, str(name)); }
  getAttributeNS(ns, local) { if (arguments.length < 2) few(2, arguments.length); return hAttrNs(E(this).id, nsArg(ns) ?? '', str(local)); }
  setAttribute(name, value) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = E(this);
    let n = str(name);
    const v = str(value), old = hPutAttr(s.id, n, v);
    if (old !== false) { attrDone(s, null, n, old, v); return; }
    if (!validAttrName(n)) fail('InvalidCharacterError', `'${n}' is not a valid attribute name.`);
    const a = findAttr(s, n);
    if (a) return changeAttr(s, a[0], a[1], a[2], v);
    if (s.ns === HTML && isHtmlDoc(s)) n = lower(n);
    changeAttr(s, null, null, n, v);
  }
  setAttributeNS(ns, name, value) {
    if (arguments.length < 3) few(3, arguments.length);
    const s = E(this), [n, prefix, local] = extract(nsArg(ns), str(name), false);
    changeAttr(s, n, prefix, local, str(value));
  }
  removeAttribute(name) { if (arguments.length < 1) few(1, arguments.length); const s = E(this), a = findAttr(s, str(name)); if (a) dropAttr(s, a[0], a[2]); }
  removeAttributeNS(ns, local) { if (arguments.length < 2) few(2, arguments.length); dropAttr(E(this), nsArg(ns), str(local)); }
  toggleAttribute(name, force = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = E(this), n = str(name);
    if (!validAttrName(n)) fail('InvalidCharacterError', `'${n}' is not a valid attribute name.`);
    const a = findAttr(s, n);
    if (a) { if (force === undefined || !force) { dropAttr(s, a[0], a[2]); return false; } return true; }
    if (force === undefined || force) { changeAttr(s, null, null, s.ns === HTML && isHtmlDoc(s) ? lower(n) : n, ''); return true; }
    return false;
  }
  hasAttribute(name) { if (arguments.length < 1) few(1, arguments.length); return hGetAttr(E(this).id, str(name)) !== null; }
  hasAttributeNS(ns, local) { if (arguments.length < 2) few(2, arguments.length); return hAttrNs(E(this).id, nsArg(ns) ?? '', str(local)) !== null; }
  getAttributeNode(name) { if (arguments.length < 1) few(1, arguments.length); const s = E(this), a = findAttr(s, str(name)); return a && attrNode(s, a[0], a[1], a[2]); }
  getAttributeNodeNS(ns, local) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = E(this), n = nsArg(ns), k = str(local), l = hAttrs(s.id);
    for (let i = 0; i < l.length; i += 4) if (l[i] === n && l[i + 2] === k) return attrNode(s, n, l[i + 1], k);
    return null;
  }
  setAttributeNode(attr) { if (arguments.length < 1) few(1, arguments.length); return setAttrNode(E(this), attr); }
  setAttributeNodeNS(attr) { if (arguments.length < 1) few(1, arguments.length); return setAttrNode(E(this), attr); }
  removeAttributeNode(attr) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = E(this), a = A(attr);
    if (a.el !== s) fail('NotFoundError', 'The attribute is not on this element');
    dropAttr(s, a.ns, a.local);
    return attr;
  }
  attachShadow(init) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = E(this), d = dict(init), mode = str(d.mode), def = registryOf(s)?.names.get(s.is ?? s.local), reg = registryOption(d, docState(s));
    if (def?.noShadow) fail('NotSupportedError', 'The class of this element does not want a shadow root');
    if (mode !== 'open' && mode !== 'closed') throw new TypeError(`Failed to read the 'mode' property from 'ShadowRootInit': The provided value '${str(mode)}' is not a valid enum value of type ShadowRootMode.`);
    if (d.slotAssignment !== undefined && !['manual', 'named'].includes(str(d.slotAssignment))) throw new TypeError('slotAssignment must be "manual" or "named"');
    return attachShadow(s, { mode, delegatesFocus: !!d.delegatesFocus, slotAssignment: d.slotAssignment === undefined ? 'named' : str(d.slotAssignment), clonable: !!d.clonable, serializable: !!d.serializable }, reg);
  }
  get customElementRegistry() { const r = registryOf(E(this)); return r ? registryObject(r) : null; }
  get shadowRoot() { const r = E(this).shadow; return r && S(r).mode === 'open' ? r : null; }
  get assignedSlot() { const slot = assignedSlot(E(this)); return slot && rootState(S(slot)).mode === 'open' ? slot : null; }
  closest(selectors) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = E(this), t = str(selectors);
    if (t.includes(':')) freshFields(s, t);
    const id = hClosest(s.id, t);
    if (id === false) badSelector(t);
    return wrap(id);
  }
  matches(selectors) { if (arguments.length < 1) few(1, arguments.length); const s = E(this), t = str(selectors); if (t.includes(':')) freshFields(s, t); const m = hMatches(s.id, t); if (m === null) badSelector(t); return m; }
  webkitMatchesSelector(selectors) { if (arguments.length < 1) few(1, arguments.length); const s = E(this), t = str(selectors); if (t.includes(':')) freshFields(s, t); const m = hMatches(s.id, t); if (m === null) badSelector(t); return m; }
  getElementsByTagName(name) { if (arguments.length < 1) few(1, arguments.length); return byTagName(E(this), str(name)); }
  getElementsByTagNameNS(ns, local) { if (arguments.length < 2) few(2, arguments.length); return byTagNameNS(E(this), nsArg(ns), str(local)); }
  getElementsByClassName(names) { if (arguments.length < 1) few(1, arguments.length); return byClassName(E(this), str(names)); }
  insertAdjacentElement(where, element) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = E(this), w = str(where);
    if (!branded(element) || S(element).k !== ELEMENT) throw new TypeError('The argument is not an Element');
    return insertAdjacent(s, w, S(element));
  }
  insertAdjacentText(where, data) { if (arguments.length < 2) few(2, arguments.length); const s = E(this), w = str(where); insertAdjacent(s, w, newText(hOwner(s.id), str(data))); }
  insertAdjacentHTML(where, text) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = E(this), w = lower(str(where)), t = str(text);
    let context;
    if (w === 'beforebegin' || w === 'afterend') {
      const p = hParent(s.id);
      if (p === null || hKind(p) === DOCUMENT) fail('NoModificationAllowedError', 'The element has no parent');
      context = hKind(p) === ELEMENT ? S(wrap(p)) : null;
    } else if (w === 'afterbegin' || w === 'beforeend') context = s;
    else fail('SyntaxError', `The value provided ('${w}') is not one of 'beforeBegin', 'afterBegin', 'beforeEnd', or 'afterEnd'.`);
    if (context === null || (context.ns === HTML && context.local === 'html' && isHtmlDoc(context))) context = S(S(wrap(hOwner(s.id))).self.createElement('body'));
    insertAdjacent(s, w, parseFragment(context, t, w === 'afterbegin' || w === 'beforeend' ? s : holderOf(hParent(s.id))));
  }
  get innerHTML() { const s = E(this); return isHtmlDoc(s) ? htmlText(s.id, false) : xmlText(s.id, false); }
  set innerHTML(v) {
    const s = E(this), t = strNullEmpty(v), content = s.ns === HTML && s.local === 'template' ? hContent(s.id) : null;
    X.policyQuiet = content !== null;
    let f;
    try { f = parseFragment(s, t); } finally { X.policyQuiet = false; }
    if (content === null) upgradeAway(f, s);
    replaceAll(f, content === null ? s : S(wrap(content)));
  }
  get outerHTML() { const s = E(this); return isHtmlDoc(s) ? htmlText(s.id, true) : xmlText(s.id, true); }
  set outerHTML(v) {
    const s = E(this), t = strNullEmpty(v), p = hParent(s.id);
    if (p === null) return;
    if (hKind(p) === DOCUMENT) fail('NoModificationAllowedError', 'The root element cannot be replaced like this');
    const context = hKind(p) === ELEMENT ? S(wrap(p)) : S(S(wrap(hOwner(s.id))).self.createElement('body'));
    replaceChild(S(wrap(p)), parseFragment(context, t, holderOf(p)), s);
  }
  getHTML(options = undefined) { return htmlWithShadows(E(this), options); }
  getBoundingClientRect() {
    const r = rectsOf(E(this));
    if (r.length === 0) return new DOMRect(0, 0, 0, 0);
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (let i = 0; i < r.length; i += 4) { x0 = Math.min(x0, r[i]); y0 = Math.min(y0, r[i + 1]); x1 = Math.max(x1, r[i] + r[i + 2]); y1 = Math.max(y1, r[i + 1] + r[i + 3]); }
    return new DOMRect(x0, y0, x1 - x0, y1 - y0);
  }
  get nextElementSibling() { let c = hNext(E(this).id); while (c !== null && hKind(c) !== ELEMENT) c = hNext(c); return wrap(c); }
  get previousElementSibling() { let c = hPrev(E(this).id); while (c !== null && hKind(c) !== ELEMENT) c = hPrev(c); return wrap(c); }
  before(...nodes) { childBefore(E(this), nodes); }
  after(...nodes) { childAfter(E(this), nodes); }
  replaceWith(...nodes) { childReplace(E(this), nodes); }
  remove() { removeNode(E(this)); }
}
mixin([CharacterData], {
  get nextElementSibling() { let c = hNext(C(this).id); while (c !== null && hKind(c) !== ELEMENT) c = hNext(c); return wrap(c); },
  get previousElementSibling() { let c = hPrev(C(this).id); while (c !== null && hKind(c) !== ELEMENT) c = hPrev(c); return wrap(c); },
});
mixin([Element], parentMixin);
idl(Element, { unscopables: [...CHILD_NODE, ...PARENT_NODE, 'slot'] });

const htmlText = (id, outer) => (X.scopedUsed ? markedText(id, outer, () => hHtml(id, outer)) : hHtml(id, outer));
const xmlText = (id, outer) => { const t = X.scopedUsed ? markedText(id, outer, () => hXml(id, outer)) : hXml(id, outer); if (t === null) fail('InvalidStateError', 'The tree is too deep'); return t; };
/** `place` = where the new nodes will be, when that is not `context` (states): it says which registry they have. */
function parseFragment(context, text, place = context) {
  if (givenOptions !== null && isHtmlDoc(context)) { const { c, runScripts } = givenOptions; return cleanFragment(context, place, { c, runScripts, text }, false); }
  if (!X.autoSeen && text.includes('autofocus')) X.autoSeen = true;
  const f = isHtmlDoc(context) ? hParseFragment(context.id, text) : parseXmlFragment(context, text);
  X.version++;
  if (text.includes('<input') || text.includes('<select') || text.includes('<textarea')) for (const id of hByTags(f, 'form fieldset input button select textarea')) { const s = S(wrap(id)); if (s.ns === HTML) fieldMade(s); }
  return parsedFragment(f, place, text, false);
}
/** Elements of the page's own kinds are made at once also when the place (state) is not in the page: nothing else would tell them. */
function upgradeAway(f, place) { if (X.customElementsUsed && !connected(place)) for (const id of customIn(f.id)) upgradeHere(id, place); }
/** The end of it, whoever the parser was. */
function parsedFragment(f, place, text, runScripts) {
  markParsed(f, !runScripts);
  if (runScripts) for (const id of hByTag(f, 'script', null, true)) { const x = S(wrap(id)); x.forceAsync = true; if (X.trusting) x.trustedText = childText(x); }
  if (ALL) filesIn(f);
  const marks = text.includes('customelementregistry');
  if (X.scopedUsed || marks) parsedRegistries(S(wrap(f)), place, marks);
  return S(wrap(f));
}
/** Whose registry the children of the node `p` (number) take: its own, or that of the document. */
const holderOf = (p) => { const s = S(wrap(p)); return s.k === ELEMENT || s.host ? s : docState(s); };
function parseXmlFragment(context, text) {
  const tmp = hNewDoc(false);
  let decl = '';
  const seen = new Set();
  for (let id = context.id; id !== null && hKind(id) === ELEMENT; id = hParent(id)) {
    const [ns, prefix] = hName(id);
    const add = (p, v) => { if (!seen.has(p)) { seen.add(p); decl += ` xmlns${p ? ':' + p : ''}="${(v ?? '').replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;')}"`; } };
    if (prefix !== 'xml') add(prefix ?? '', ns);
    const a = hAttrs(id);
    for (let i = 0; i < a.length; i += 4) if (a[i] === XMLNS) add(a[i + 1] === null ? '' : a[i + 2], a[i + 3]);
  }
  const error = hParseDoc(tmp, `<r${decl}>${text}</r>`);
  if (error !== null) fail('SyntaxError', error);
  const f = hCreate(hOwner(context.id), FRAGMENT);
  for (const c of hChildren(hFirst(tmp))) { hRemove(c); hAdopt(c, hOwner(context.id)); hInsert(f, c, null); }
  return f;
}
/** Scripts made by the fragment parser never run. */
function markParsed(f, dead) {
  for (const id of hWithHandlers(f)) parsedAttributes(S(wrap(id)));
  if (dead) for (const id of hByTag(f, 'script', null, true)) S(wrap(id)).started = true;
}
function insertAdjacent(s, where, node) {
  const id = s.id, p = hParent(id);
  switch (lower(where)) {
    case 'beforebegin': return p === null ? null : preInsert(node, S(wrap(p)), s);
    case 'afterbegin': { const f = hFirst(id); return preInsert(node, s, f === null ? null : S(wrap(f))); }
    case 'beforeend': return preInsert(node, s, null);
    case 'afterend': { if (p === null) return null; const n = hNext(id); return preInsert(node, S(wrap(p)), n === null ? null : S(wrap(n))); }
    default: return fail('SyntaxError', `The value provided ('${where}') is not one of 'beforeBegin', 'afterBegin', 'beforeEnd', or 'afterEnd'.`);
  }
}
/** The same arguments give the same live collection. */
function cached(s, key, make) { return ((s.collections ??= new Map()).get(key)) ?? (s.collections.set(key, make()), s.collections.get(key)); }
const byTagName = (s, name) => { const html = isHtmlDoc(s); return cached(s, `t${html}${name}`, () => collection(() => hByTag(s.id, name, null, false, html), undefined, true)); };
const byTagNameNS = (s, ns, local) => cached(s, `n${ns ?? ''} ${local}`, () => collection(() => hByTag(s.id, local, ns === '*' ? null : ns ?? '', true), undefined, true));
const byClassName = (s, names) => cached(s, `c${names}`, () => collection(() => hByClass(s.id, names)));

// ---- shadow roots and slots

const SHADOW_HOSTS = new Set(['article', 'aside', 'blockquote', 'body', 'div', 'footer', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'main', 'nav', 'p', 'section', 'span']);
/** A picture with a map (`usemap`): the part of the map at this place of the window of its document (HTML 4.8.14.2), else the picture. */
function areaAt(id, x, y) {
  const n = hName(id);
  if (n[2] !== 'img' || n[0] !== HTML) return id;
  const use = hAttr(id, 'usemap'), name = use === null || !use.includes('#') ? '' : use.slice(use.indexOf('#') + 1);
  if (name === '') return id;
  const map = hByTag(rootState(S(wrap(id))).id, 'map', HTML, true).find((m) => hAttr(m, 'name') === name || hAttr(m, 'id') === name), box = hRects(id);
  if (map === undefined || box.length === 0) return id;
  const side = (k) => (parseFloat(hStyle(id, `border-${k}-width`)) || 0) + (parseFloat(hStyle(id, `padding-${k}`)) || 0), px = x - box[0] - side('left'), py = y - box[1] - side('top');
  for (const a of hByTag(map, 'area', HTML, true)) {
    const c = (hAttr(a, 'coords') ?? '').split(/[\t\n\f\r ,;]+/).filter((t) => t !== '').map((t) => parseFloat(t) || 0), shape = lower(hAttr(a, 'shape') ?? '');
    if (shape === 'default') return a;
    if (shape === 'circle' || shape === 'circ') { if (c.length >= 3 && c[2] > 0 && (px - c[0]) ** 2 + (py - c[1]) ** 2 <= c[2] ** 2) return a; continue; }
    if (shape === 'poly' || shape === 'polygon') {
      let inside = false;
      for (let i = 0, j = (c.length >> 1) - 1; c.length >= 6 && i < c.length >> 1; j = i++) { const [x1, y1, x2, y2] = [c[2 * i], c[2 * i + 1], c[2 * j], c[2 * j + 1]]; if (y1 > py !== y2 > py && px < (x2 - x1) * (py - y1) / (y2 - y1) + x1) inside = !inside; }
      if (inside) return a;
      continue;
    }
    if (c.length >= 4 && px >= Math.min(c[0], c[2]) && px < Math.max(c[0], c[2]) && py >= Math.min(c[1], c[3]) && py < Math.max(c[1], c[3])) return a;
  }
  return id;
}
/** The elements at a point, as the tree of `root` sees them: those inside other shadow trees are shown by their hosts. */
/** (94-priviri.js) What the pseudo-elements of a view transition cover: { only: [elements] } or { skip: ids not hit }. */
let transitionHits = null;
function hitsFrom(root, x, y) {
  x = finite(x); y = finite(y);
  const out = [], [w, h] = viewOfState(root);
  if (x < 0 || y < 0 || x > w || y > h) return out;
  const over = transitionHits?.(docState(root), x, y) ?? null;
  if (over?.only) return over.only;
  for (const id of drawnHits(hHitIn(docState(root).id, x, y), x, y)) {
    if (over?.skip.has(id)) continue; const w = wrap(areaAt(id, x, y)), n = X.shadowsUsed ? retarget(w, root.self) : w; if (n !== null && branded(n) && S(n).k === ELEMENT && !out.includes(n) && !maybeInert(S(n))) out.push(n); }
  return out;
}
class ShadowRoot extends DocumentFragment {
  constructor() { illegal(); }
  get mode() { return S(this).mode; }
  get host() { return S(this).host; }
  get delegatesFocus() { return S(this).delegatesFocus; }
  get slotAssignment() { return S(this).slotAssignment; }
  get clonable() { return S(this).clonable; }
  get serializable() { return S(this).serializable; }
  get customElementRegistry() { const r = registryOf(S(this)); return r ? registryObject(r) : null; }
  get innerHTML() { return htmlText(N(this).id, false); }
  set innerHTML(v) { const s = N(this), f = parseFragment(S(s.host), strNullEmpty(v), s); upgradeAway(f, s); replaceAll(f, s); }
  get activeElement() {
    const s = N(this), a = docState(s).active;
    if (!a || !connected(a)) return null;
    const x = retarget(a.self, this);
    return S(x).id !== undefined && rootState(S(x)) === s ? x : null;
  }
  elementFromPoint(x, y) { if (arguments.length < 2) few(2, arguments.length); return hitsFrom(N(this), x, y)[0] ?? null; }
  elementsFromPoint(x, y) { if (arguments.length < 2) few(2, arguments.length); return hitsFrom(N(this), x, y); }
  getHTML(options = undefined) { return htmlWithShadows(N(this), options); }
}
handlerAccessors(ShadowRoot.prototype, ['slotchange']);
idl(ShadowRoot);
function attachShadow(s, init, reg = registryOf(docState(s)), kept = false) {
  if (s.ns !== HTML || !(SHADOW_HOSTS.has(s.local) || validCustomName(s.local))) fail('NotSupportedError', 'This element cannot have a shadow root');
  if (s.shadow) {
    // A root written in the page is given, once, to the script that asks for one of the same kind.
    const r = S(s.shadow);
    if (!r.declarative || r.mode !== init.mode) fail('NotSupportedError', 'The element already has a shadow root');
    r.declarative = false;
    replaceAll(null, r);
    return s.shadow;
  }
  const id = hShadow(s.id);
  if (id === null) fail('NotSupportedError', 'Shadow roots are not available');
  X.shadowsUsed = true;
  const r = oCreate(ShadowRoot.prototype);
  adoptWrapper(id, r, { k: FRAGMENT, host: s.self, ...init });
  if (reg !== globalOf(docState(s)) || (kept && reg === null)) giveRegistry(S(r), reg, kept && reg === null);
  s.shadow = r;
  return r;
}
// Shadow roots written in HTML: `<template shadowrootmode="open">`.

/** Moves all children of the node `from` to the end of `to` (state). */
function moveInto(from, to) {
  const ids = hChildren(from);
  if (ids.length === 0) return;
  const doc = hOwner(to.id);
  // (The parser has made them: `'strict-dynamic'` does not trust them.)
  for (const id of hByTag(from, 'script')) S(wrap(id)).parserPut = true;
  for (const id of ids) { hRemove(id); if (hOwner(id) !== doc) hAdopt(id, doc); hInsert(to.id, id, null); }
  if (X.scopedUsed && to.host) for (const id of ids) if (hKind(id) === ELEMENT) parsedSubtree(S(wrap(id)), registryOf(to));
  X.version++;
  inserted(ids, to);
}
/** Registries of the elements in `s` (state), read from the page for a place whose registry is `above`. */
function parsedSubtree(s, above) {
  if (s.reg === undefined || s.reg === null && !s.regKept) { s.reg = undefined; parsedRegistry(s, above); }
  const r = registryOf(s);
  for (const c of hChildren(s.id)) if (hKind(c) === ELEMENT) parsedSubtree(S(wrap(c)), r);
}
/** The template `id` becomes the shadow root of its parent; false = it stays a template. */
function declareShadow(id, filled = false) {
  if (wrappers[id] !== undefined && S(wrappers[id]).plain) return false;
  const p = hParent(id), mode = lower(hAttr(id, 'shadowrootmode') ?? '');
  if ((mode !== 'open' && mode !== 'closed') || p === null || hKind(p) !== ELEMENT) return false;
  const host = S(wrap(p)), def = X.customElementsUsed ? registryOf(host)?.names.get(host.is ?? host.local) : undefined;
  if (host.ns !== HTML || host.shadow || def?.noShadow || !(SHADOW_HOSTS.has(host.local) || validCustomName(host.local))) return false;
  const slots = lower(hAttr(id, 'shadowrootslotassignment') ?? 'named');
  const has = (k) => hAttr(id, k) !== null, content = hContent(id);
  const root = S(attachShadow(host, { mode, delegatesFocus: has('shadowrootdelegatesfocus'), slotAssignment: slots === 'manual' ? slots : 'named', clonable: has('shadowrootclonable'), serializable: has('shadowrootserializable') }, has('shadowrootcustomelementregistry') ? (useScoped(), null) : undefined, true));
  root.declarative = true;
  root.forInternals = true;
  const named = hAttr(id, 'shadowrootadoptedstylesheets');
  if (named !== null) declaredSheets(root, named, docState(host));
  hRemove(id);
  // (html.rs, `patch_for`: where the marks of `<template for>` are now.)
  hSetAttr(id, '', '', 'patch-root', `${root.id}`);
  if (content !== null) { moveInto(content, root); if (!filled) X.declared.push([content, root]); }
  return true;
}
/** `shadowrootadoptedstylesheets`: the root (state) takes the sheets named in `text`, as the document `d` (state) sees them. */
function declaredSheets(root, text, d) {
  root.named = text;
  if (!d.view || S(d.view).dead) return;
  const l = S(d.view).api.declaredSheets(root, text, baseUrl(d));
  if (l.length === 0) return;
  (root.adopted ??= []).push(...l);
  useSheets(root);
}
const namedAttr = (t) => (t.named === undefined ? '' : ` shadowrootadoptedstylesheets="${t.named.replace(/&/g, '&amp;').replace(/\u00a0/g, '&nbsp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;')}"`);
/** All of them in a tree that is complete. */
function declareAll(id) {
  for (const t of hByTag(id, 'template', HTML, true)) {
    if (hAttr(t, 'shadowrootmode') !== null) { const p = hParent(t); if (declareShadow(t, true)) { declareAll(S(S(wrap(p)).shadow).id); continue; } }
    const c = hContent(t);
    if (c !== null) declareAll(c);
  }
}
/** Does a shadow root have to say that its registry is not that of the document? */
const otherRegistry = (r) => { const mine = registryOf(r); return mine === null ? registryOf(docState(r)) !== null : mine.scoped; };
/** getHTML: with the shadow roots asked for. */
function htmlWithShadows(s, options) {
  const d = dict(options), all = !!d.serializableShadowRoots, given = d.shadowRoots === undefined ? [] : Array.from(d.shadowRoots), list = [];
  for (const r of given) if (!branded(r) || !S(r).host) throw new TypeError('not a ShadowRoot');
  const look = (id) => {
    for (const x of inclusiveDescendants(id)) {
      const w = wrappers[x], r = w && S(w).shadow;
      if (!r) continue;
      const t = S(r);
      if (!(all && t.serializable) && !given.includes(r)) continue;
      list.push(x, t.id, `<template shadowrootmode="${t.mode}"${t.delegatesFocus ? ' shadowrootdelegatesfocus=""' : ''}${t.serializable ? ' shadowrootserializable=""' : ''}${t.slotAssignment === 'manual' ? ' shadowrootslotassignment="manual"' : ''}${t.clonable ? ' shadowrootclonable=""' : ''}${X.scopedUsed && otherRegistry(t) ? ' shadowrootcustomelementregistry=""' : ''}${namedAttr(t)}>`);
      look(t.id);
    }
  };
  if (X.shadowsUsed && (all || given.length)) look(s.id);
  return markedText(s.id, false, () => hHtmlShadow(s.id, false, ...list));
}

/** The slot a node is shown in, or null (named assignment). */
function assignedSlot(s) {
  if (!X.shadowsUsed || s.id === undefined || (s.k !== ELEMENT && s.k !== TEXT)) return null;
  const p = hParent(s.id);
  if (p === null || hKind(p) !== ELEMENT) return null;
  const root = S(wrap(p)).shadow;
  if (!root) return null;
  if (S(root).slotAssignment === 'manual') return s.manualSlot && rootState(S(s.manualSlot)).self === root ? s.manualSlot : null;
  const name = s.k === ELEMENT ? hAttr(s.id, 'slot') ?? '' : '';
  for (const id of hByTag(S(root).id, 'slot')) if ((hAttr(id, 'name') ?? '') === name) return wrap(id);
  return null;
}
/** `:has-slotted`: something of the page is shown in this slot. */
function tellSlot(s) { const now = flatSlotted(s).length > 0; if (now !== !!s.slots) { s.slots = now; tellOpen(s); } }
/** What is shown in a slot, without what stands in it for when nothing is. */
const flatSlotted = (s) => slotNodes(s).flatMap((n) => (S(n).local === 'slot' && S(n).ns === HTML && rootState(S(n)).host ? flatSlotNodes(S(n)) : [n]));
function slotNodes(slot) {
  const root = rootState(slot);
  if (!root.host) return [];
  const host = S(root.host);
  if (root.slotAssignment === 'manual') return (slot.manual ?? []).filter((n) => hParent(S(n).id) === host.id);
  return hChildren(host.id).filter((c) => { const k = hKind(c); return k === ELEMENT || k === TEXT; }).map(wrap).filter((n) => assignedSlot(S(n)) === slot.self);
}
/** "Find flattened slottables": what is shown in the end, when slots are in slots and some have only their own content. */
function flatSlotNodes(slot, depth = 0) {
  if (!rootState(slot).host || depth > 500) return [];
  let l = slotNodes(slot);
  if (l.length === 0) l = wrapAll(hChildren(slot.id).filter((c) => { const k = hKind(c); return k === ELEMENT || k === TEXT; }));
  return l.flatMap((n) => { const s = S(n); return s.k === ELEMENT && s.local === 'slot' && s.ns === HTML && rootState(s).host ? flatSlotNodes(s, depth + 1) : [n]; });
}
function signalSlot(slot) {
  if (X.signalSlots.includes(slot)) return;
  X.signalSlots.push(slot);
  if (!X.notifyQueued) { X.notifyQueued = true; microtask(notifyObservers); }
}
/** Looks for slots whose nodes are not the same as before. */
function checkSlots(root) {
  for (const id of hByTag(root.id, 'slot')) {
    const slot = S(wrap(id)), now = slotNodes(slot).map((n) => S(n).id).join();
    if ((slot.shown ?? '') !== now) { slot.shown = now; tellSlot(slot); signalSlot(slot); }
  }
}
function childrenChanged(parent, removed) {
  if (X.animates) smilRemoved();
  if (parent.local === 'picture' && ALL && parent.k === ELEMENT) picturesChanged(parent.id);
  if (parent.k === ELEMENT && (!removed || parent.local === 'style')) elementChildrenChanged(parent);
  if (!X.shadowsUsed) return;
  if (parent.shadow) checkSlots(S(parent.shadow));
  const r = rootState(parent);
  if (!r.host) return;
  checkSlots(r);
  // The content of its own that a slot shows when nobody gives it any.
  if (parent.local === 'slot' && parent.ns === HTML && slotNodes(parent).length === 0) signalSlot(parent);
}
/** Slots that went away with a piece of a shadow tree have lost their nodes. */
function slotsRemoved(node) { for (const id of [...(node.local === 'slot' ? [node.id] : []), ...hByTag(node.id, 'slot')]) { const s = S(wrap(id)); if ((s.shown ?? '') !== '') { s.shown = ''; signalSlot(s); } } }
function slotsChanged(el, attr) {
  if (!X.shadowsUsed) return;
  if (attr === 'slot') { const p = hParent(el.id), root = p !== null && S(wrap(p)).shadow; if (root) checkSlots(S(root)); } else if (el.local === 'slot') { const r = rootState(el); if (r.host) checkSlots(r); }
}

// ---- style="…" (what scripts see of it; the meaning of the values belongs to the page engine)

const cssNames = new Map();
function cssName(k) {
  let n = cssNames.get(k);
  if (n === undefined) { n = makeCssName(k); if (cssNames.size < 1000) cssNames.set(k, n); }
  return n;
}
const makeCssName = (k) => (k.startsWith('--') ? k : cssNameOf(k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`).replace(/^(webkit|moz|ms)-/, '-$1-').replace(/^css-float$/, 'float')));
/** The declarations of a style. `s.descriptors`: those of `@font-face` and the like. */
const styleMap = (s) => (s.map ??= readDeclarations((s.el ? (s.el.attrStopped ? '' : hAttr(s.el.id, 'style')) : s.text) ?? '', s.descriptors));
const styleText = (s) => declarationText(styleMap(s));
function writeStyle(s) {
  const t = styleText(s);
  if (!s.el) { s.text = t; s.changed?.(); return; }
  s.el.styleWriting = true;
  try { changeAttr(s.el, null, null, 'style', t); } finally { s.el.styleWriting = false; }
}
class CSSStyleDeclaration {
  constructor() { illegal(); }
  get cssText() { const s = S(this); return s.computed ? '' : styleText(s); }
  set cssText(v) {
    const s = S(this);
    if (s.computed) fail('NoModificationAllowedError');
    const t = str(v);
    s.map = readDeclarations(t, s.descriptors);
    if (s.el?.attrStopped) { s.el.styleWriting = true; try { styleChanged(s.el, t); } finally { s.el.styleWriting = false; } }
    writeStyle(s);
  }
  get length() { const s = S(this); return s.computed ? computedNames(s).length : styleMap(s).size; }
  item(i) { if (arguments.length < 1) few(1, arguments.length); return styleNames(S(this))[i >>> 0] ?? ''; }
  getPropertyValue(name) { if (arguments.length < 1) few(1, arguments.length); return styleValue(S(this), cssNameOf(str(name))); }
  getPropertyPriority(name) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), k = cssNameOf(str(name)); if (s.computed) return ''; const m = styleMap(s), l = m.has(k) ? [m.get(k)] : (SHORTHANDS.get(k)?.parts ?? [k]).map((p) => m.get(p)); return l.every((e) => e?.[1]) ? 'important' : ''; }
  setProperty(name, value, priority = '') {
    if (arguments.length < 2) few(2, arguments.length);
    setStyle(S(this), cssNameOf(str(name)), strNullEmpty(value), lower(strNullEmpty(priority)));
  }
  removeProperty(name) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), k = cssNameOf(str(name)), old = styleValue(s, k); if (s.computed) fail('NoModificationAllowedError'); if (undeclare(styleMap(s), k)) writeStyle(s); return old; }
  get parentRule() { return S(this).rule ?? null; }
}
const styleNames = (s) => (s.computed ? computedNames(s) : [...styleMap(s).keys()]);
/** The names of a computed style: our longhands, then the properties that the page made up. */
const computedNames = (s) => (s.pseudo !== '' && connected(s.computed) ? computedNamesList() : []);
function setStyle(s, k, value, p) {
  if (s.computed) fail('NoModificationAllowedError');
  let v = value.trim();
  if (v === '' && value !== '' && k.startsWith('--')) v = ' ';
  if (v === '') { if (undeclare(styleMap(s), k)) writeStyle(s); return; }
  if (p !== '' && p !== 'important') return;
  if (s.descriptors === 'font-face' && FACE_DESCRIPTORS.has(k)) { const x = faceValue(k, v); if (x !== null) { styleMap(s).set(k, [x, false]); writeStyle(s); } return; }
  if (s.descriptors && !KNOWN_CSS.has(k) && DESCRIPTORS.has(k)) { const x = anyValue(k, v); if (x !== null) { styleMap(s).set(k, [x, false]); writeStyle(s); } return; }
  if (declare(styleMap(s), k, v, p === 'important')) writeStyle(s);
}
const styleValue = (s, k) => { if (!s.computed) return declaredValue(styleMap(s), k); styleMoves(docState(s.computed)); if (s.pseudo !== null) return pseudoValue(s, k); const v = computedValue(s.computed, k); return k === 'transform' && typeof v === 'string' && v !== '' && v !== 'none' ? matrixText(s.computed, v) : v; };
/** Transitions and animations of the style sheets begin when a style is looked at (89-miscari.js). */
const styleMoves = (d) => { if (!X.motionless && d.view) S(d.view).api.styleMoves?.(); };
/** A pseudo-element as it is asked for: `::before`, null = that of the element itself, '' = there is no such thing. */
function pseudoName(t) {
  if (t === null || t === undefined) return null;
  const p = str(t).trim();
  if (!p.startsWith(':')) return null;
  const m = /^::?(before|after|first-line|first-letter)$/i.exec(p);
  if (m !== null) return `::${lower(m[1])}`;
  // (The name of a view transition is said as it is written.)
  const n = /^::(view-transition-(?:group|image-pair|old|new))\(\s*(\*|(?:-?-?(?:[a-zA-Z_]|\\.)(?:[\w-]|\\.)*))\s*\)$/i.exec(p);
  if (n !== null) return `::${lower(n[1])}(${n[2]})`;
  return /^::(?:marker|backdrop|selection|placeholder|file-selector-button|target-text|spelling-error|grammar-error|checkmark|picker-icon|details-content|cue|scroll-marker(?:-group)?|-webkit-[a-z-]+|search-text|view-transition|picker\(\s*select\s*\)|highlight\(\s*-?-?[a-z_][\w-]*\s*\)|view-transition-(?:group|image-pair|old|new)\(\s*(?:\*|-?-?[a-z_][\w-]*)\s*\))$/i.test(p) ? lower(p).replace(/\s+/g, '') : '';
}
/** The value for a pseudo-element; the page engine says it, or there is none. */
function pseudoValue(s, k) {
  if (s.pseudo === '') return '';
  const moved = s.computed.pseudoMoves?.(s.computed, k, s.pseudo).get(k);
  if (moved !== undefined) return k === 'transform' && moved !== 'none' ? matrixText(s.computed, moved) : moved;
  const ask = (p) => hPseudoStyle(s.computed.id, s.pseudo, p), v = ask(k);
  // (A number counted in the tree comes as a sum to work out.)
  if (v !== null && v.includes('(') && !k.startsWith('--') && HAS_MATH.test(v) && /\bcalc\(\s*[\d.]+[a-z%]*(?:\s*[*/+-]\s*[\d.]+[a-z%]*)*\s*\)/i.test(v)) return mathInside(v, true, SHORTHANDS.has(k) ? '' : k) ?? v;
  if (v !== null) return v;
  const x = SHORTHANDS.get(k);
  // (Those of a view transition always are: what the page engine does not know has its first value.)
  const vt = s.pseudo.startsWith('::view-transition');
  if (x === undefined && vt) return startValue(s.computed, k);
  if (x === undefined) return k === 'content' && /^::(?:before|after)$/.test(s.pseudo) ? 'none' : '';
  const l = x.parts.map((p) => ask(p) ?? (vt ? startValue(s.computed, p) : ''));
  return l.includes('') ? '' : x.write(l);
}
/** (What the page engine leaves as a calculation is worked out here.) */
const WIDTH_NAMES = { '50%': 'ultra-condensed', '62.5%': 'extra-condensed', '75%': 'condensed', '87.5%': 'semi-condensed', '100%': 'normal', '112.5%': 'semi-expanded', '125%': 'expanded', '150%': 'extra-expanded', '200%': 'ultra-expanded' };
function computedValue(el, k) {
  let v = computedText(el, k);
  // (While an element has a transition of its own, it keeps its names to itself: CSS View Transitions 2.)
  if (k === 'view-transition-scope' && el.viewing && el.viewing.phase !== 'done' && (v === 'none' || v === '')) return 'all';
  if (typeof v === 'string' && v !== '') {
    if (k === 'line-height' && /^[\d.]+$/.test(v)) v = `${+(+v * (parseFloat(styleAsNow(el, 'font-size')) || 16)).toPrecision(6)}px`;
    else if (/^stroke-(?:dash|width)/.test(k) && /\d(?![\w.%])/.test(v) && !v.includes('(')) v = v.replace(/(^|[\s,])([+-]?[\d.]+)(?=$|[\s,])/g, '$1$2px');
    else if (k === 'paint-order' && v !== 'normal') v = longhandValue(k, v) ?? 'normal';
    // (CSSOM, "resolved value": the origins in pixels of the box, also while they move.)
    else if (k === 'transform-origin' || k === 'perspective-origin') { const [w, h] = unbentSize(el); v = originPx(v, w, h) ?? v; }
    else if ((IMAGE_PROPS.has(k) || k === 'content') && /image-set\(/i.test(v)) v = addressesComputed(el, imageSetsComputed(el, v));
    else if (IMAGE_PROPS.has(k) && /gradient\(/i.test(v)) v = imagesComputed(el, v);
    else if ((k === 'box-shadow' || k === 'text-shadow') && v !== 'none') v = shadowComputed(el, v, k === 'box-shadow') ?? v;
    else if (k === 'background-clip') v = longhandValue(k, v) ?? v;
    // (CSS Borders 4: the parts of a shadow as computed: lengths in pixels, an offset of two equal lengths said once, colours in `rgb()`.)
    else if (/^box-shadow-(?:offset|blur|spread|color)$/.test(k)) v = shadowPartComputed(el, k, v) ?? v;
    else if (POSITION_PROPS.has(k)) v = placesComputed(k, v) ?? v;
    // (A shape that cannot be read is no declaration: what is left is the first value, as when nothing else is said.)
    // (The shapes of the border as computed; two that are the same are one.)
    else if (k === 'border-shape' && v.includes('(')) { const l = borderShapeParts(v); if (l !== null) { for (const g of l) g.shape = shapeComputed(g.shape, 'clip-path') ?? g.shape; if (l.length === 2 && l[0].shape === l[1].shape && l[0].box === l[1].box) l.pop(); v = borderShapeText(l); } }
    else if ((k === 'clip-path' || k === 'shape-outside' || k === 'offset-path') && v.includes('(') && !v.includes('url(')) { const c = shapedValue(k, v); v = c === null ? 'none' : shapeComputed(c !== undefined && /^shape\(/i.test(c) ? c : v, k) ?? v; }
    else if (CORNER_SHAPE.test(k)) v = cornerShapeComputed(v);
    // (A border is never narrower than nothing, also when a sum says so.)
    else if (/^border-(?:top|right|bottom|left|block-start|block-end|inline-start|inline-end)-width$/.test(k)) { if (/^-[\d.]+(?:e[+-]?\d+)?px$/.test(v) || /^(?:none|hidden)$/i.test(styleAsNow(el, `${k.slice(0, -6)}-style`) || 'none')) v = '0px'; }
    else if (k === 'offset-rotate') { const l = lower(v).trim().split(/\s+/); if (l[0] === 'reverse' && (l.length === 1 || /^-?[\d.]+(?:e[+-]?\d+)?deg$/.test(l[1]))) v = `auto ${+((l.length === 1 ? 0 : parseFloat(l[1])) + 180).toFixed(6)}deg`; }
    else if (k === 'd' && v.startsWith('path(')) { const s = absolutePath(pathSteps(unquoted(v.slice(5, -1).trim()))); v = s.length === 0 ? 'none' : `path("${pathText(s)}")`; }
    // (An address as it was written: the page engine may leave it so.)
    else if (v.includes('url(') && !k.startsWith('--')) v = addressesComputed(el, v);
  }
 if (k.endsWith('opacity') && typeof v === 'string' && /^[+-]?[\d.]+%?$/.test(v)) return numText(inGrammar(k, grammarOf(k)?.words, readNumber(v))); if (typeof v === 'string' && v.includes('(') && !k.startsWith('--') && HAS_MATH.test(v)) { v = mathInside(v, true, SHORTHANDS.has(k) ? '' : k) ?? v; if (k.startsWith('animation-range')) v = computedMotion(k, v); if (k === 'font-weight' && /^[+-]?[\d.]+(?:e[+-]?\d+)?$/i.test(v)) v = `${+Math.min(1000, Math.max(1, +v)).toPrecision(6)}`; if (k === 'font-palette' && /^palette-mix\(/i.test(v)) v = paletteMix(v) ?? v; if (k === 'font-style') v = obliqueHeld(v); if (k === 'font-feature-settings' || k === 'font-variation-settings') v = tagsInOrder(k, v); } return v; }
/** `oblique` with its angle between -90deg and 90deg, `oblique 0deg` = `normal` (CSS Fonts 4, 2.4), after a sum is worked out. */
const obliqueHeld = (v) => { const m = /^oblique\s+([+-]?[\d.]+(?:e[+-]?\d+)?)deg$/i.exec(v); if (m === null) return v; const d = Math.max(-90, Math.min(90, +m[1])); return d === 0 ? 'normal' : `oblique ${+d.toFixed(6)}deg`; };
/** The tags of `font-feature-settings` / `font-variation-settings` as computed: once each (the last), in order, `1` not said. */
function tagsInOrder(k, v) {
  const l = layersOf(cssParts(v) ?? []);
  if (l === null || l.some((x) => x.length > 2 || !/^["']/.test(x[0]))) return v;
  const m = new Map();
  for (const [t, n] of l) { const tag = unquoted(t); m.delete(tag); m.set(tag, n === undefined || (n === '1' && k === 'font-feature-settings') ? '' : ` ${n}`); }
  return [...m].sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)).map(([t, n]) => `${cssString(t)}${n}`).join(', ');
}
const styleAsNow = (el, k) => el.animated?.(el, k).get(k) ?? hStyle(el.id, k) ?? '';
const SIZED_NOW = new Set(['width', 'height', 'line-height']);
/** (94-toate.js) */
let computedOwn = (el, k, said) => said;
/** How a custom property is registered (CSS Properties and Values API): undefined = it is not. */
let describedOf = (k) => S(document).described?.get(k);
function computedText(el, k) {
  // (What the element says itself only if the page engine knows nothing of it; `unset` or `inherit` with nothing above is nothing.)
  if (k.startsWith('--')) return computedOwn(el, k, treeCounted(el, el.animated?.(el, k).get(k)) ?? hStyle(el.id, k) ?? (el.style ? [styleMap(el.style).get(k)?.[0]].find((v) => v !== undefined && !WIDE.has(lower(asciiTrim(v)))) : undefined)) ?? '';
  let moved = treeCounted(el, el.animated?.(el, k).get(k));
  // (What a script reads of a size is how large it is, of a line how high.)
  if (moved !== undefined && moved.includes('%') && /^(?:margin|padding)-/.test(k)) { const p = hParent(el.id), w = p === null ? NaN : parseFloat(hStyle(p, 'width') ?? ''); if (w - w === 0) { const t = moved.replace(/([+-]?[\d.]+)%/g, (_, n) => `${+n * w / 100}px`); moved = t.includes('(') ? mathInside(t, true, k) ?? moved : t; } }
  else if (moved !== undefined && SIZED_NOW.has(k) && !/^[\d.]+px$/.test(moved)) { const now = hStyle(el.id, k); if (/^-?[\d.]+px$/.test(now ?? '')) moved = now; }
  // (`animation` and `transition` are put together from their longhands, as they are resolved.)
  // (A shorthand with a longhand that moves now is put together from its longhands, as they are now.)
  const short = moved === undefined && el.animated !== undefined && SHORTHANDS.get(k)?.parts.some((p) => el.animated(el, p).has(p));
  const v = k === 'animation' || k === 'transition' || k === 'font' || short ? null : moved ?? el.smilCss?.get(k) ?? (el.smil?.has(k) ? shapeStyle(el, k) : null) ?? hStyle(el.id, k) ?? (el.ns === SVG ? shapeStyle(el, k) : null);
  if (/^(?:transition|animation)-/.test(k)) return motionStyle(el, k, v);
  if (el.ns === SVG && (k === 'width' || k === 'height') && DRAWN_SIZE.has(el.local) && v !== null && v !== undefined && !/^[\d.]+px$/.test(v) && rendered(el) && !svgHidden(el)) return drawnSize(el, k, v);
  if (el.ns === SVG && k === 'transform' && (v === null || v === undefined || v === 'none')) { const t = hAttr(el.id, TRANSFORM_ATTR[el.local] ?? 'transform'), l = t === null || (el.style && styleMap(el.style).has('transform')) ? null : transformsOf(t); if (l !== null && l.length > 0) return `matrix(${l.reduce((a, r) => mulMatrix(a, r.m), SAME_MATRIX).map((n) => `${+n.toPrecision(6) + 0}`).join(', ')})`; }
  if (el.ns === SVG && (k === 'width' || k === 'height') && (v === null || v === undefined || (el.local === 'svg' && svgAbove(el) !== null && !(el.style && styleMap(el.style).has(k)))) && !DRAWN_SIZE.has(el.local)) return 'auto';
  if (v !== null && v !== undefined) return k === 'transform' && el.animated !== undefined && v !== 'none' ? matrixText(el, v) : v;
  // A shorthand is put together from its longhands.
  const s = SHORTHANDS.get(k);
  // (What the element itself says, if the page engine does not know the property.)
  if (s === undefined) { const own = el.style ? styleMap(el.style).get(k)?.[0] : undefined; return own && !WIDE.has(lower(own)) && !HAS_VAR.test(own) ? own : startValue(el, k); }
  // (`font` from the longhands as computed; a width that has a name is said by it: CSS Fonts 4, 2.8.)
  if (k === 'font') return s.write(s.parts.map((p) => { const x = computedValue(el, p); return p === 'font-stretch' ? WIDTH_NAMES[x] ?? x : p === 'font-weight' && x === '400' ? 'normal' : x; }));
  const l = s.parts.map((p) => (/^(?:transition|animation)$/.test(k) ? motionStyle(el, p, hStyle(el.id, p)) : el.animated?.(el, p).get(p) ?? hStyle(el.id, p) ?? (startValue(el, p) || INITIAL.get(p)) ?? '')).map((x, i) => (x.includes('(') && HAS_MATH.test(x) ? mathInside(x, true, s.parts[i]) ?? x : x));
  // (The gradients of images are as computed.)
  s.parts.forEach((p, i) => { if (IMAGE_PROPS.has(p) && /gradient\(/i.test(l[i])) l[i] = imagesComputed(el, l[i]); });
  // (The shapes of the corners are each a `superellipse()`.)
  if (k.startsWith('corner')) s.parts.forEach((p, i) => { if (CORNER_SHAPE.test(p)) l[i] = cornerShapeComputed(l[i]); });
  if (k === 'text-decoration') { const i = s.parts.indexOf('text-decoration-color'); if (i >= 0 && l[i] === hStyle(el.id, 'color')) l[i] = 'currentcolor'; }
  return l.includes('') ? '' : s.write(l);
}
/** A longhand of transitions and animations as `getComputedStyle` gives it: container units worked out, and `auto` as a
 * duration said `0s` while the animation goes with the time of the page (CSS Animations 2, the resolved value). */
function motionStyle(el, k, v) {
  const timed = /-(?:duration|delay|iteration-count)$/.test(k);
  if (timed && typeof v === 'string' && /\dcq(?:w|h|i|b|min|max)\b/i.test(v)) v = containerUnits(el, v);
  // (A number counted in the tree comes in already; `jump-none` still takes at least 2.)
  if (/-timing-function$/.test(k) && typeof v === 'string' && /steps\(/i.test(v) && /jump-none/i.test(v) && !/\(.*\(/.test(v)) v = workedSteps(el, v);
  let t = computedMotion(k, v);
  if (timed && t.includes('(') && HAS_MATH.test(t)) t = mathInside(t, true, k) ?? t;
  if (/-timing-function$/.test(k)) { if (/steps\(/i.test(t) && /\(.*\(/.test(t)) t = workedSteps(el, t); t = easingsWorked(t); }
  if (k === 'animation-duration' && /\bauto\b/.test(t) && motionStyle(el, 'animation-timeline', hStyle(el.id, 'animation-timeline')) === 'auto') t = t.split(/\s*,\s*/).map((x) => (x === 'auto' ? '0s' : x)).join(', ');
  return t;
}
/** `sibling-index()` and `sibling-count()` in `t` said as the numbers they are for the element (CSS Values 5, "tree counting"). */
function treeCounted(el, t) {
  if (typeof t !== 'string' || !/sibling-(?:index|count)\(/i.test(t)) return t;
  const count = (back) => { let n = 1; for (let c = back ? hPrev(el.id) : hNext(el.id); c !== null; c = back ? hPrev(c) : hNext(c)) if (hKind(c) === ELEMENT) n++; return n; };
  const i = count(true);
  return t.replace(/(?<![\w-])sibling-index\(\s*\)/gi, `${i}`).replace(/(?<![\w-])sibling-count\(\s*\)/gi, () => `${i + count(false) - 1}`);
}
/** `steps()` with a sum for its number: worked out for the element, rounded, and at least 1 (2 for `jump-none`). */
function workedSteps(el, t) {
  t = treeCounted(el, t);
  const v = mathInside(t, true, '') ?? t;
  return v.replace(/steps\(\s*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)\s*(?:,\s*([a-z-]+)\s*)?\)/gi, (all, n, how) => {
    const c = Math.max(how !== undefined && lower(how) === 'jump-none' ? 2 : 1, Math.round(+n));
    try { return parseEasing(`steps(${c}${how === undefined ? '' : `, ${how}`})`).text; } catch { return all; }
  });
}
/** Lengths in container units (`2cqw`) as pixels: of the nearest container that has that side, else of the small viewport. */
function containerUnits(el, v) {
  const box = (both) => {
    for (let p = hParent(el.id); p !== null && hKind(p) === ELEMENT; p = hParent(p)) {
      const c = lower(hStyle(p, 'container-type') ?? '');
      if (c.split(/\s+/).includes('size') || (!both && c.split(/\s+/).includes('inline-size'))) return [parseFloat(hStyle(p, 'width') ?? '') || 0, parseFloat(hStyle(p, 'height') ?? '') || 0];
    }
    return hViewport();
  };
  return v.replace(/([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)cq(w|h|i|b|min|max)\b/gi, (_, n, u) => {
    const t = lower(u), [w, h] = box(t !== 'w' && t !== 'i'), s = t === 'w' || t === 'i' ? w : t === 'h' || t === 'b' ? h : t === 'min' ? Math.min(w, h) : Math.max(w, h);
    return `${+(n * s / 100).toPrecision(6)}px`;
  });
}
const DRAWN_SIZE = new Set(['rect', 'image', 'foreignObject']), TRANSFORM_ATTR = { pattern: 'patternTransform', linearGradient: 'gradientTransform', radialGradient: 'gradientTransform' };
/** The side of a shape as it is drawn ("resolved value"): `auto` and percentages are worked out. */
function drawnSize(e, k, v) {
  if (v === 'auto') return `${floatText(Math.fround(e.local === 'image' ? imageSize(e)[k === 'width' ? 0 : 1] : 0))}px`;
  const px = v.replace(/([+-]?[\d.]+)%/g, (_, n) => `${+n * viewportOf(e)[k === 'width' ? 0 : 1] / 100}px`);
  return px.includes('(') ? mathInside(px, true, k) ?? v : px;
}
/** `transform` as `getComputedStyle` says it (its resolved value, CSSOM): one matrix; percentages are of the box. */
function matrixText(el, v) {
  v = flatTransform(el, v);
  try {
    const m = new win.DOMMatrix(v);
    // (A matrix whose numbers move only in the plane is said as a flat one; what is left of reckoning is not a move.)
    const no = (v, n = 0) => Math.abs(v - n) < 1e-12, flat = no(m.m13) && no(m.m14) && no(m.m23) && no(m.m24) && no(m.m31) && no(m.m32) && no(m.m33, 1) && no(m.m34) && no(m.m43) && no(m.m44, 1);
    return flat && !m.is2D ? `${new win.DOMMatrix([m.a, m.b, m.c, m.d, m.e, m.f])}` : `${m}`;
  } catch { return v; }
}
/** The same transform with every percentage worked out. */
function flatTransform(el, v) {
  const r = v.includes('%') ? [parseFloat(hStyle(el.id, 'width')) || 0, parseFloat(hStyle(el.id, 'height')) || 0] : null;
  const px = (t, i) => t.replace(/([+-]?[\d.]+)%/g, (_, n) => `${+n * r[i] / 100}px`), plain = r === null ? v : v.replace(/(translate(?:3d|x|y)?)\(([^()]*(?:\([^()]*\)[^()]*)*)\)/gi, (_, f, a) => `${f}(${a.split(',').map((x, i) => px(x, /y$/i.test(f) ? 1 : Math.min(i, 1))).join(',')})`);
  // (A bending nearer than 1px is 1px when it is used: CSS Transforms 2, `perspective()`.)
  return plain.replace(/perspective\(\s*([+-]?[\d.]+(?:e[+-]?\d+)?)px\s*\)/gi, (all, n) => (+n < 1 ? 'perspective(1px)' : all)).replace(/calc\(([+-]?[\d.]+(?:e[+-]?\d+)?)px ([+-]) ([+-]?[\d.]+(?:e[+-]?\d+)?)px\)/gi, (_, a, o, b) => `${o === '+' ? +a + +b : +a - +b}px`);
}
idl(CSSStyleDeclaration);
oDefine(CSSStyleDeclaration.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const styleHandler = {
  get(t, k, r) {
    if (typeof k !== 'string' || k in t) return rGet(t, k, r);
    const n = cssKeys.get(k) ?? cssKey(k);
    return n !== '' ? styleValue(S(t), n) : /^\d+$/.test(k) ? styleNames(S(t))[k] : undefined;
  },
  set(t, k, v, r) {
    const n = typeof k === 'string' ? cssKeys.get(k) ?? cssKey(k) : '';
    if (n === '' || k in t) return rSet(t, k, v, r);
    setStyle(S(t), n, strNullEmpty(v), '');
    return true;
  },
  has(t, k) { return k in t || (typeof k === 'string' && (/^\d+$/.test(k) ? +k < styleNames(S(t)).length : (cssKeys.get(k) ?? cssKey(k)) !== '')); },
  ownKeys(t) { X.styleNames?.(); return [...styleNames(S(t)).map((_, i) => `${i}`), ...rOwnKeys(t)]; },
  // (Who asks what a name is goes on to the class, where the names are attributes: made now, as for `ownKeys`.)
  getOwnPropertyDescriptor(t, k) { if (X.styleNames && typeof k === 'string' && !(k in t)) X.styleNames(); const n = typeof k === 'string' && /^\d+$/.test(k) ? styleNames(S(t))[k] : undefined; return n === undefined ? oGetDesc(t, k) : { value: n, writable: false, enumerable: true, configurable: true }; },
};
const cssKeys = new Map();
/** The property that a script names so (`marginTop`, `margin-top`, `webkitTransform`), '' = none. */
function cssKey(k) {
  let n = cssName(k);
  if (k.startsWith('--') || !/^[a-zA-Z-][\w-]*$/.test(k) || /^[A-Z](?!ebkit|oz)/.test(k) || (k.includes('-') && /[A-Z]/.test(k)) || !(KNOWN_CSS.has(n) || DESCRIPTORS.has(n))) n = '';
  if (cssKeys.size < 2000) cssKeys.set(k, n);
  return n;
}
function styleObject(state) {
  const t = brand(oCreate((state.C ?? CSSStyleDeclaration).prototype), state);
  return brand(new Proxy(t, styleHandler), state);
}

// ---- HTMLElement and its classes

const dataKey = (attr) => attr.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase());
const dataNames = new Map();
/** The attribute of a dataset name; '' = not a possible name. */
function dataAttr(k) {
  let n = dataNames.get(k);
  if (n === undefined) {
    n = /-[a-z]/.test(k) ? '' : `data-${k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`;
    if (dataNames.size < 1000) dataNames.set(k, n);
  }
  return n;
}
const setData = (s, k, v) => { const n = dataAttr(k), t = str(v); if (n === '') fail('SyntaxError', 'Bad data name'); if (!knownAttrs.has(n) && !validAttrName(n)) fail('InvalidCharacterError', 'Bad data name'); changeAttr(s.el, null, null, n, t); };
const datasetHandler = listHandler({
  items: () => [],
  named: (s, k) => hAttr(s.el.id, dataAttr(k)) ?? undefined,
  names: (s) => { const a = hAttrs(s.el.id), out = []; for (let i = 0; i < a.length; i += 4) if (a[i] === null && a[i + 2].startsWith('data-') && !/[A-Z]/.test(a[i + 2])) out.push(dataKey(a[i + 2])); return out; },
  setNamed: setData,
  deleteNamed: (s, k) => dropAttr(s.el, null, dataAttr(k)),
});
// Names made of digits are ordinary names here.
// (What the element says comes before what every object has: "LegacyOverrideBuiltIns".)
datasetHandler.get = (t, k, r) => { if (typeof k === 'string') { const a = dataAttr(k), v = a === '' ? null : hAttr(S(t).el.id, a); if (v !== null) return v; } return rGet(t, k, r); };
datasetHandler.getOwnPropertyDescriptor = (t, k) => { const a = typeof k === 'string' ? dataAttr(k) : '', v = a === '' ? null : hAttr(S(t).el.id, a); return v === null ? oGetDesc(t, k) : { value: v, writable: true, enumerable: true, configurable: true }; };
datasetHandler.set = (t, k, v, r) => { if (typeof k !== 'string') return Reflect.set(t, k, v, r); setData(S(t), k, v); return true; };
datasetHandler.defineProperty = (t, k, d) => { if (typeof k !== 'string') return Reflect.defineProperty(t, k, d); setData(S(t), k, d.value); return true; };
class DOMStringMap { constructor() { illegal(); } }
idl(DOMStringMap);

/** The object of a registry (state). */
const registryObject = (r) => r.self ?? S(r.win).api.registry();
/** Members shared by HTML, SVG and MathML elements. */
const commonElement = {
  get dataset() { const s = E(this); return (s.dataset ??= makeList(DOMStringMap.prototype, datasetHandler, { el: s })); },
  get style() { const s = E(this); if (!s.style) { s.style = { el: s, map: null }; s.styleSelf = styleObject(s.style); } return s.styleSelf; },
  set style(v) { E(this); this.style.cssText = v; },
  get nonce() { return nonceOf(E(this)); },
  set nonce(v) { E(this).nonce = str(v); },
  get autofocus() { return hAttr(E(this).id, 'autofocus') !== null; },
  set autofocus(v) { v ? changeAttr(E(this), null, null, 'autofocus', '') : dropAttr(E(this), null, 'autofocus'); },
  get tabIndex() { const s = E(this), v = tabPlace(s); return v ?? (TABBED.has(s.local) || (s.local === 'summary' && s.ns === HTML && mainSummary(s)) ? 0 : -1); },
  set tabIndex(v) { changeAttr(E(this), null, null, 'tabindex', `${v | 0}`); },
  focus(options = undefined) {
    const s = E(this), o = options === undefined || options === null ? {} : options, stay = !!o.preventScroll, seen = o.focusVisible;
    if (X.framed && !mayFocus(caller())) return;
    X.ring = seen === undefined ? undefined : !!seen;
    try { focusElement(s); } finally { X.ring = undefined; }
    // (What is not seen whole comes to the middle.)
    if (!stay && docState(s).active === s) { const r = hRects(s.id), [w, h] = viewOfState(s), out = r.length > 0 && (r[0] < 0 || r[1] < 0 || r[0] + r[2] > w || r[1] + r[3] > h); s.self.scrollIntoView({ block: out ? 'center' : 'nearest', inline: out ? 'center' : 'nearest' }); }
  },
  blur() { const s = E(this), a = docState(s).active; if (a && (a === s || (s.shadow && S(s.shadow).delegatesFocus && includesShadow(S(s.shadow), a)))) focusElement(null, docState(s)); },
};

// ---- the text as it is seen (HTML 3.2.7, `innerText`)

/** A fragment with the lines of a text, `<br>` between them. */
function brokenText(s, text) {
  const doc = hOwner(s.id), f = S(wrap(hCreate(doc, FRAGMENT)));
  text.split(/\r\n|\n|\r/).forEach((t, i) => { if (i) hInsert(f.id, hCreate(doc, ELEMENT, HTML, '', 'br'), null); if (t) hInsert(f.id, hCreate(doc, TEXT, t), null); });
  return f;
}
const BLOCKS = new Set(['address', 'article', 'aside', 'blockquote', 'body', 'center', 'dd', 'details', 'dialog', 'dir', 'div', 'dl', 'dt', 'fieldset', 'figcaption', 'figure', 'footer', 'form', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'hgroup', 'hr', 'html', 'legend', 'listing', 'main',
  'menu', 'nav', 'ol', 'optgroup', 'option', 'p', 'plaintext', 'pre', 'search', 'section', 'summary', 'ul', 'xmp']);
const UNSEEN = new Set(['area', 'base', 'datalist', 'head', 'link', 'meta', 'noembed', 'noframes', 'param', 'rp', 'script', 'style', 'template', 'title']);
const TABLE_DISPLAY = { table: 'table', caption: 'table-caption', tr: 'table-row', td: 'table-cell', th: 'table-cell', thead: 'table-header-group', tbody: 'table-row-group', tfoot: 'table-footer-group', col: 'table-column', colgroup: 'table-column-group', li: 'list-item' };
/** What is shown in place of their content. */
const REPLACED = new Set(['audio', 'canvas', 'embed', 'iframe', 'img', 'input', 'meter', 'object', 'progress', 'textarea', 'video']);
function displayOf(id) {
  const v = hStyle(id, 'display');
  if (v) return v;
  const [ns, , n] = hName(id);
  return ns !== HTML ? 'inline' : UNSEEN.has(n) || hAttr(id, 'hidden') !== null ? 'none' : TABLE_DISPLAY[n] ?? (BLOCKS.has(n) ? 'block' : 'inline');
}
/** `only` = a part of it: { el(id): is something of this element in it?, text(id): from where to where of this text, or null }. */
function seenText(s, only = null) {
  // Without a place on the screen: all its text.
  if (only === null) {
    if (!connected(s)) return hText(s.id);
    for (let x = s.id; x !== null && hKind(x) === ELEMENT; x = hParent(x)) {
      if (displayOf(x) === 'none') return hText(s.id);
      // (In a closed `<details>` everything but its title is there, and not shown.)
      const up = hParent(x);
      if (up !== null && hName(up)[2] === 'details' && hName(up)[0] === HTML && hAttr(up, 'open') === null && elementChildren(up).find((c) => hName(c)[2] === 'summary') !== x) return '';
    }
    if (s.local === 'details' && s.ns === HTML && hAttr(s.id, 'open') === null) { const first = elementChildren(s.id).find((c) => hName(c)[2] === 'summary'); return first === undefined ? '' : seenText(S(wrap(first))); }
  }
  // Pieces of text, and numbers: that many line ends are needed there.
  const out = [];
  let space = false, start = true;
  const put = (t) => { if (t !== '') out.push(t); };
  const line = (n) => { space = false; start = true; if (n > 0) out.push(n); };
  const text = (id, ws, change) => {
    let t = hData(id);
    if (only !== null) { const c = only.text(id); if (c === null) return; t = t.slice(c[0], c[1]); }
    if (change === 'uppercase') t = t.toUpperCase(); else if (change === 'lowercase') t = t.toLowerCase(); else if (change === 'capitalize') t = t.replace(/(^|[^\p{L}\p{N}'’])(\p{L})/gu, (m, a, b) => a + b.toUpperCase());
    if (ws === 'pre' || ws === 'pre-wrap' || ws === 'break-spaces') { if (t === '') return; if (space && !start) put(' '); space = false; put(t); start = t.endsWith('\n'); return; }
    const keep = ws === 'pre-line';
    for (const p of t.split(keep ? /([ \t\r\f]*\n[ \t\r\f]*|[ \t\r\f]+)/ : /([ \t\n\r\f]+)/)) {
      if (p === '') continue;
      if (keep && p.includes('\n')) { space = false; put('\n'); start = true; } else if (/^[ \t\n\r\f]/.test(p)) space = !start; else { if (space) put(' '); space = false; start = false; put(p); }
    }
  };
  const inside = (id, seen, ws, change, flex) => {
    for (const c of hChildren(id)) {
      const kind = hKind(c);
      if (kind === TEXT || kind === CDATA) { if (seen) text(c, ws, change); continue; }
      if (kind === ELEMENT) walk(c, flex);
    }
  };
  const walk = (id, item) => {
    const display = displayOf(id), [ns, , n] = hName(id), html = ns === HTML;
    if (display === 'none' || (only !== null && !only.el(id))) return;
    const seen = !/^(?:hidden|collapse)$/.test(hStyle(id, 'visibility') ?? '');
    if (ns === SVG && ['defs', 'stop', 'linearGradient', 'radialGradient', 'clipPath', 'mask', 'marker', 'pattern', 'symbol', 'metadata', 'title', 'desc'].includes(n)) return;
    if (html && n === 'noscript') return;
    if (html && n === 'br') { if (seen) { space = false; put('\n'); start = true; } return; }
    const ws = whiteSpace(id), change = hStyle(id, 'text-transform') ?? '', flex = /^(?:inline-)?(?:flex|grid)$/.test(display), hole = html && REPLACED.has(n);
    if (display === 'contents') { inside(id, seen, ws, change, item); return; }
    const cell = display === 'table-cell', row = display === 'table-row', block = item || /^(?:block|flex|grid|table|list-item|flow-root|table-caption)$/.test(display) || hStyle(id, 'float') === 'left' || hStyle(id, 'float') === 'right' || /^(?:absolute|fixed)$/.test(hStyle(id, 'position') ?? '');
    const part = cell || row || /^table-/.test(display), small = /^inline-/.test(display) || (hole && !block);
    const ends = !seen ? 0 : html && n === 'p' ? 2 : block ? 1 : 0;
    if (block || ends === 2) line(ends); else if (cell || row) line(0); else if (small) { if (space && !start) put(' '); space = false; start = !hole; }
    if (html && (n === 'select' || n === 'optgroup')) { for (const o of hChildren(id)) if (hKind(o) === ELEMENT && ['option', 'optgroup'].includes(hName(o)[2])) walk(o, true); } else if (!hole) {
      if (html && n === 'details' && hAttr(id, 'open') === null) { const first = elementChildren(id).find((c) => hName(c)[2] === 'summary'); if (first !== undefined) walk(first, false); }
      else if (!part || cell || display === 'table-caption') inside(id, seen, ws, change, flex); else for (const c of elementChildren(id)) walk(c, false);
    }
    if (block || ends === 2) line(ends); else if (cell) { line(0); if (nextLike(id, 'table-cell')) put('\t'); } else if (row) { line(0); if (lastRow(id)) put('\n'); } else if (small) { space = false; start = false; }
  };
  /** Is there another cell after this one? */
  const nextLike = (id, display) => { for (let x = hNext(id); x !== null; x = hNext(x)) if (hKind(x) === ELEMENT && displayOf(x) === display) return true; return false; };
  /** Is there another row after this one in its table? */
  const lastRow = (id) => {
    if (nextLike(id, 'table-row')) return true;
    const up = hParent(id);
    if (up === null || !/^table-(?:row|header|footer)-group$/.test(displayOf(up))) return false;
    for (let x = hNext(up); x !== null; x = hNext(x)) if (hKind(x) === ELEMENT && (displayOf(x) === 'table-row' || elementChildren(x).some((r) => displayOf(r) === 'table-row'))) return true;
    return false;
  };
  const here = displayOf(s.id), own = hName(s.id);
  if (own[0] === HTML && (REPLACED.has(own[2]) || own[2] === 'noscript')) return '';
  if (own[0] === HTML && (own[2] === 'select' || own[2] === 'optgroup')) { for (const o of hChildren(s.id)) if (hKind(o) === ELEMENT) walk(o, true); } else if (/^table(?:-(?:row|row-group|header-group|footer-group))?$/.test(here)) { for (const c of elementChildren(s.id)) walk(c, false); }
  else inside(s.id, !/^(?:hidden|collapse)$/.test(hStyle(s.id, 'visibility') ?? ''), whiteSpace(s.id), hStyle(s.id, 'text-transform') ?? '', /flex|grid/.test(here));
  while (typeof out[0] === 'number') out.shift();
  while (typeof out[out.length - 1] === 'number') out.pop();
  let t = '', need = 0;
  for (const x of out) { if (typeof x === 'number') { need = Math.max(need, x); continue; } if (need) { t += '\n'.repeat(need); need = 0; } t += x; }
  return t;
}
/** How the spaces of an element are shown; without styles, as its tag says. */
const whiteSpace = (id) => {
  const v = hStyle(id, 'white-space');
  if (v) return v;
  for (let x = id; x !== null && hKind(x) === ELEMENT; x = hParent(x)) { const n = hName(x); if (n[0] === HTML && ['pre', 'listing', 'xmp', 'plaintext', 'textarea'].includes(n[2])) return 'pre'; }
  return 'normal';
};

/** One letter or sign; anything else is no access key. */
const accessKeyOf = (s) => { const t = lower(hAttr(s.id, 'accesskey') ?? '').trim(); return [...t].length === 1 ? t : null; };
class HTMLElement extends Element {
  constructor() { return constructCustom(new.target); }
  get innerText() { return seenText(E(this)); }
  set innerText(v) { const s = E(this); replaceAll(brokenText(s, strNullEmpty(v)), s); }
  /** Is the text to be translated: what the nearest element with `translate` says. */
  get accessKeyLabel() { const k = accessKeyOf(E(this)); return k === null ? '' : `Alt+${upper(k)}`; }
  get headingOffset() { const v = /^[\t\n\f\r ]*\+?(\d+)/.exec(hAttr(E(this).id, 'headingoffset') ?? ''); return v === null ? 0 : Math.min(8, +v[1]); }
  set headingOffset(v) { changeAttr(E(this), null, null, 'headingoffset', `${v >>> 0 > 2147483647 ? 0 : v >>> 0}`); }
  get headingReset() { return hAttr(E(this).id, 'headingreset') !== null; }
  set headingReset(v) { const s = E(this); if (v) changeAttr(s, null, null, 'headingreset', ''); else dropAttr(s, null, 'headingreset'); }
  get translate() { for (let x = E(this).id; x !== null; x = hParent(x)) { const v = hKind(x) === ELEMENT && hName(x)[0] === HTML ? lower(hAttr(x, 'translate') ?? '-') : '-'; if (v === '' || v === 'yes') return true; if (v === 'no') return false; } return true; }
  set translate(v) { changeAttr(E(this), null, null, 'translate', v ? 'yes' : 'no'); }
  get outerText() { return seenText(E(this)); }
  set outerText(v) {
    const s = E(this), up = hParent(s.id), t = strNullEmpty(v);
    if (up === null) fail('NoModificationAllowedError', 'The element has no parent');
    const next = hNext(s.id), prev = hPrev(s.id), f = brokenText(s, t);
    if (hFirst(f.id) === null) hInsert(f.id, hCreate(hOwner(s.id), TEXT, ''), null);
    S(wrap(up)).self.replaceChild(f.self, s.self);
    const join = (id) => { const n = id === null ? null : hNext(id); if (n === null || hKind(id) !== TEXT || hKind(n) !== TEXT) return; wrap(id).appendData(hData(n)); wrap(n).remove(); };
    if (next !== null) join(hPrev(next));
    join(prev);
  }
  get hidden() { const v = hAttr(E(this).id, 'hidden'); return v !== null && lower(v) === 'until-found' ? 'until-found' : v !== null; }
  set hidden(v) { const s = E(this); if (typeof v === 'string' && lower(v) === 'until-found') changeAttr(s, null, null, 'hidden', 'until-found'); else if (v) changeAttr(s, null, null, 'hidden', ''); else dropAttr(s, null, 'hidden'); }
  get contentEditable() { const v = hAttr(E(this).id, 'contenteditable'); return v === null ? 'inherit' : { '': 'true', true: 'true', false: 'false', 'plaintext-only': 'plaintext-only' }[lower(v)] ?? 'inherit'; }
  set contentEditable(v) { const s = E(this), t = lower(str(v)); if (t === 'inherit') dropAttr(s, null, 'contenteditable'); else if (t === 'true' || t === 'false' || t === 'plaintext-only') changeAttr(s, null, null, 'contenteditable', t); else fail('SyntaxError', 'Bad value'); }
  get isContentEditable() { for (let x = this; x instanceof Element; x = x.parentElement) { const v = hAttr(S(x).id, 'contenteditable'); if (v !== null) return lower(v) !== 'false'; } return false; }
  click() { clickElement(E(this)); }
  attachInternals() { return attachInternals(E(this)); }
}
mixin([HTMLElement], commonElement);
if (!frame?.worker) handlerAccessors(HTMLElement.prototype, GLOBAL_HANDLERS, (o, name) => {
  const s = S(o);
  return (s.local === 'body' || s.local === 'frameset') && s.ns === HTML && REFLECTED_ON_WINDOW.has(name) ? docState(s).view : null;
});

/**
 * Reflected attributes (HTML 2.6.1): "name" text, "name?" yes/no, "name#" whole number, "name+" number ≥ 0, "name@" address,
 * "name!" one of a few words (ENUMERATED), "name~" text that null empties, "name*" number ≥ 1, "name^" length (-1 = none), "property=attribute" when they
 * differ; a number at the end is the usual value.
 */
const FORM_TYPES = ['application/x-www-form-urlencoded', 'multipart/form-data', 'text/plain'];
const ENUMERATED = {
  capture: ['', '', ['user', 'environment']],
  dir: ['', '', ['ltr', 'rtl', 'auto']],
  kind: ['subtitles', 'metadata', ['subtitles', 'captions', 'descriptions', 'chapters', 'metadata']],
  scope: ['', '', ['row', 'col', 'rowgroup', 'colgroup']],
  enctype: [FORM_TYPES[0], FORM_TYPES[0], FORM_TYPES], encoding: [FORM_TYPES[0], FORM_TYPES[0], FORM_TYPES], formEnctype: ['', FORM_TYPES[0], FORM_TYPES], formMethod: ['', 'get', ['get', 'post', 'dialog']],
  crossOrigin: [null, 'anonymous', ['anonymous', 'use-credentials']],
  referrerPolicy: ['', '', ['no-referrer', 'no-referrer-when-downgrade', 'same-origin', 'origin', 'strict-origin', 'origin-when-cross-origin', 'strict-origin-when-cross-origin', 'unsafe-url']],
  as: ['', '', ['audio', 'audioworklet', 'document', 'embed', 'fetch', 'font', 'frame', 'iframe', 'image', 'json', 'manifest', 'object', 'paintworklet', 'report', 'script', 'serviceworker', 'sharedworker', 'style', 'text', 'track', 'video', 'webidentity', 'worker', 'xslt']],
  fetchPriority: ['auto', 'auto', ['high', 'low', 'auto']],
  loading: ['eager', 'eager', ['lazy', 'eager']],
  decoding: ['auto', 'auto', ['sync', 'async', 'auto']],
  preload: ['metadata', 'metadata', ['none', 'metadata', 'auto']],
  inputMode: ['', '', ['none', 'text', 'tel', 'url', 'email', 'numeric', 'decimal', 'search']],
  enterKeyHint: ['', '', ['enter', 'done', 'go', 'next', 'previous', 'search', 'send']],
};
const MOST = 2147483647;
/** "Rules for parsing integers"; null = not a number. */
const wholeNumber = (t) => { const m = t === null ? null : /^[\t\n\f\r ]*([+-]?\d+)/.exec(t); return m === null ? null : +m[1] + 0; };
const upTo = (t, least, or) => { const n = wholeNumber(t); return n === null || n < least || n > MOST ? or : n; };
/** "Clamped to the range". */
const clamped = (p, a, low, high, or) => ({ get [p]() { const n = wholeNumber(hAttr(E(this).id, a)); return n === null || n < 0 ? or : Math.min(Math.max(n, low), high); }, set [p](v) { const n = v >>> 0; changeAttr(E(this), null, null, a, `${n > MOST ? or : n}`); } });
/** A number with a point, or null ("rules for parsing floating-point number values"). */
const realNumber = (t) => { const m = t === null ? null : /^[\t\n\f\r ]*([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)/.exec(t), n = m === null ? NaN : +m[1]; return Number.isFinite(n) ? n + 0 : null; };
const reflectors = {
  '': (p, a) => ({ get [p]() { return hAttr(E(this).id, a) ?? ''; }, set [p](v) { changeAttr(E(this), null, null, a, str(v)); } }),
  '?': (p, a) => ({ get [p]() { return hAttr(E(this).id, a) !== null; }, set [p](v) { if (v) changeAttr(E(this), null, null, a, ''); else dropAttr(E(this), null, a); } }),
  '~': (p, a) => ({ get [p]() { return hAttr(E(this).id, a) ?? ''; }, set [p](v) { changeAttr(E(this), null, null, a, strNullEmpty(v)); } }),
  '#': (p, a, or) => ({ get [p]() { const n = wholeNumber(hAttr(E(this).id, a)); return n === null || n < -MOST - 1 || n > MOST ? or : n; }, set [p](v) { changeAttr(E(this), null, null, a, `${v | 0}`); } }),
  '+': (p, a, or) => ({ get [p]() { return upTo(hAttr(E(this).id, a), 0, or); }, set [p](v) { const n = v >>> 0; changeAttr(E(this), null, null, a, `${n > MOST ? or : n}`); } }),
  // At least 1; 0 becomes the usual value ("limited to only positive numbers with fallback").
  '*': (p, a, or) => ({ get [p]() { return upTo(hAttr(E(this).id, a), 1, or); }, set [p](v) { const n = v >>> 0; changeAttr(E(this), null, null, a, `${n > MOST || n === 0 ? or : n}`); } }),
  // A length: -1 without one.
  '^': (p, a) => ({ get [p]() { return upTo(hAttr(E(this).id, a), 0, -1); }, set [p](v) { const n = v | 0; if (n < 0) fail('IndexSizeError', 'A negative length'); changeAttr(E(this), null, null, a, `${n}`); } }),
  '@': (p, a) => ({ get [p]() { const s = E(this), v = hAttr(s.id, a); return v === null ? '' : docResolve(v, docState(s)) ?? v; }, set [p](v) { changeAttr(E(this), null, null, a, str(v)); } }),
  // [what it is without the attribute, what it is with an unknown value, known values]; null can be given only where null can come out.
  '!': (p, a) => {
    const [missing, invalid, known] = ENUMERATED[p];
    return {
      get [p]() { const v = hAttr(E(this).id, a); if (v === null) return missing; const t = lower(v); return known.includes(t) ? t : invalid; },
      set [p](v) { if ((v === null || v === undefined) && missing === null) dropAttr(E(this), null, a); else if (v === null && p === 'referrerPolicy') changeAttr(E(this), null, null, a, ''); else changeAttr(E(this), null, null, a, str(v)); },
    };
  },
};
function reflect(C, spec) {
  // (A worker shows no element: what its elements would reflect is not made there.)
  if (frame?.worker) return;
  // Read once for all realms.
  let list = X.reflected.get(spec);
  if (!list) {
    list = [];
    for (const item of spec.split(' ')) { const m = /^(\w+)(?:=([\w-]+))?([?#+@!~*^]?)(\d+)?$/.exec(item); if (m) list.push([m[3], m[1], m[2] ?? lower(m[1]), +(m[4] ?? 0)]); }
    X.reflected.set(spec, list);
  }
  for (const [kind, prop, attr, or] of list) newRealm.mix(C.prototype, reflectors[kind](prop, attr, or));
}
reflect(HTMLElement, 'htmlCustomElementRegistry=customelementregistry title lang accessKey dir! inert? draggable? spellcheck? enterKeyHint! inputMode! autocapitalize');
idl(HTMLElement);

const htmlClasses = oCreate(null);
/** name: tags: reflected attributes */
const HTML_CLASSES = `
Unknown::
Html:html:version
Head:head:
Title:title:
Base:base:target
Link:link:href@ fetchPriority! crossOrigin! referrerPolicy! rel as! media integrity hreflang type disabled? charset rev target
Meta:meta:name httpEquiv=http-equiv content media scheme
Style:style:media type
Body:body:text~ link~ vLink~ aLink~ bgColor~ background
Heading:h1 h2 h3 h4 h5 h6:align
Paragraph:p:align
HR:hr:align color noShade? size width
Pre:pre listing xmp:width#
Quote:blockquote q:cite@
OList:ol:reversed? type compact? start#1
UList:ul:compact? type
LI:li:value# type
DList:dl:compact?
Div:div:align
Anchor:a:target download ping rel hreflang type referrerPolicy! coords charset name rev shape
Area:area:alt coords shape target download ping rel referrerPolicy! noHref? type hreflang
Data:data:value
Time:time:dateTime
Span:span:
BR:br:clear
Mod:ins del:cite@ dateTime
Picture:picture:
Source:source:src@ type srcset sizes media width+ height+
Image:img:alt src@ srcset sizes crossOrigin! useMap isMap? decoding! loading! fetchPriority! referrerPolicy! name align hspace+ vspace+ longDesc@ border~ lowsrc@
IFrame:iframe:src@ srcdoc name csp allow allowFullscreen? width height loading! referrerPolicy! align scrolling frameBorder longDesc@ marginHeight~ marginWidth~
Embed:embed:src@ type width height align name
Object:object:data@ type name useMap width height align archive code declare? hspace+ standby vspace+ codeBase@ codeType border~
Video:video:width+ height+ poster@ playsInline? loading!
Audio:audio:loading!
Track:track:kind! src@ srclang label default?
Map:map:name
Table:table:align border frame rules summary width bgColor~ cellPadding~ cellSpacing~
TableCaption:caption:align
TableCol:colgroup col:align ch=char chOff=charoff vAlign width
TableSection:tbody thead tfoot:align ch=char chOff=charoff vAlign
TableRow:tr:align ch=char chOff=charoff vAlign bgColor~
TableCell:td th:headers scope! abbr align axis height width ch=char chOff=charoff noWrap? vAlign bgColor~
Form:form:acceptCharset=accept-charset name target rel noValidate? enctype! encoding=enctype!
Label:label:htmlFor=for
Input:input:formEnctype! formMethod! maxLength^ minLength^ accept alt autocomplete defaultChecked=checked? dirName formNoValidate? formTarget max min multiple? name pattern placeholder readOnly? required? src@ step defaultValue=value align useMap disabled? webkitdirectory? capture!
Button:button:formEnctype! formMethod! disabled? formNoValidate? formTarget name value
Select:select:size+0 autocomplete disabled? multiple? name required?
DataList:datalist:
OptGroup:optgroup:disabled? label
SelectedContent:selectedcontent:
Option:option:disabled? defaultSelected=selected?
TextArea:textarea:maxLength^ minLength^ rows*2 cols*20 autocomplete dirName disabled? name placeholder readOnly? required? wrap
Output:output:name
Progress:progress:
Meter:meter:
FieldSet:fieldset:disabled? name
Legend:legend:align
Details:details:name open?
Dialog:dialog:open?
Script:script:src@ fetchPriority! type noModule? async? defer? crossOrigin! integrity referrerPolicy! charset event htmlFor=for
Template:template:shadowRootCustomElementRegistry
Slot:slot:name
Canvas:canvas:
Menu:menu:compact?
Directory:dir:compact?
Font:font:color~ face size
Frame:frame:name scrolling src@ frameBorder longDesc@ noResize? marginHeight~ marginWidth~
FrameSet:frameset:cols rows
Marquee:marquee:behavior bgColor direction height hspace+ loop# scrollAmount+6 scrollDelay+85 trueSpeed? vspace+ width
Param:param:name value type valueType`;
class HTMLMediaElement extends HTMLElement {}
reflect(HTMLMediaElement, 'src@ crossOrigin! preload! autoplay? loop? controls? defaultMuted=muted?');
idl(HTMLMediaElement);
for (const line of HTML_CLASSES.split('\n')) {
  if (!line) continue;
  const [short, tags, attrs] = line.split(':');
  const name = `HTML${short}Element`;
  const Parent = short === 'Video' || short === 'Audio' ? HTMLMediaElement : HTMLElement;
  const X = { [name]: class extends Parent {} }[name];
  if (attrs) reflect(X, attrs);
  idl(X, { name });
  for (const tag of tags.split(' ')) if (tag) htmlClasses[tag] = X;
}
const { HTMLUnknownElement, HTMLTemplateElement, HTMLSlotElement } = win;
for (const tag of ['abbr', 'acronym', 'address', 'article', 'aside', 'b', 'basefont', 'bdi', 'bdo', 'big', 'center', 'cite', 'code', 'dd', 'dfn', 'dt', 'em', 'figcaption', 'figure', 'footer', 'header',
  'hgroup', 'i', 'kbd', 'main', 'mark', 'nav', 'nobr', 'noembed', 'noframes', 'noscript', 'plaintext', 'rb', 'rp', 'rt', 'rtc', 'ruby', 's', 'samp', 'search', 'section', 'small', 'strike', 'strong',
  'sub', 'summary', 'sup', 'tt', 'u', 'var', 'wbr']) htmlClasses[tag] = HTMLElement;

class SVGElement extends Element {
  get className() { return animatedObject(E(this), CLASS_NAME); }
  get ownerSVGElement() { return svgAbove(E(this))?.self ?? null; }
  get viewportElement() { return svgAbove(E(this))?.self ?? null; }
}
const CLASS_NAME = { prop: 'className', attr: 'class', kind: 'S' };
mixin([SVGElement], commonElement);
if (!frame?.worker) handlerAccessors(SVGElement.prototype, GLOBAL_HANDLERS);
idl(SVGElement);
class MathMLElement extends Element {}
mixin([MathMLElement], commonElement);
if (!frame?.worker) handlerAccessors(MathMLElement.prototype, GLOBAL_HANDLERS);
idl(MathMLElement);

function elementClass(ns, local) {
  if (ns === HTML) return htmlClasses[local] ?? (validCustomName(local) ? HTMLElement : HTMLUnknownElement);
  if (ns === SVG) return svgElementClass(local);
  return ns === MATHML ? MathMLElement : Element;
}

// ---- members of single elements

const member = (X, source) => { mixin([X], source); idl(X, { name: X.name }); };
const G = win;
member(HTMLTemplateElement, {
  get content() {
    const s = E(this), c = wrap(hContent(s.id));
    if (c && !S(c).templateHost) {
      S(c).templateHost = this;
      // Contents live in a document of their own, where nothing runs.
      const d = docState(s);
      if (!d.inert) { d.inert = S(wrap(newDoc(hIsHtml(d.id)))); d.inert.inert = d.inert; }
      hAdopt(S(c).id, d.inert.id);
    }
    return c;
  },
});
reflect(HTMLTemplateElement, 'shadowRootDelegatesFocus? shadowRootClonable? shadowRootSerializable? htmlFor=for');
member(HTMLTemplateElement, {
  get shadowRootMode() { const v = lower(hAttr(E(this).id, 'shadowrootmode') ?? ''); return v === 'open' || v === 'closed' ? v : ''; },
  set shadowRootMode(v) { changeAttr(E(this), null, null, 'shadowrootmode', str(v)); },
  get shadowRootAdoptedStyleSheets() { return hAttr(E(this).id, 'shadowrootadoptedstylesheets') ?? ''; },
  set shadowRootAdoptedStyleSheets(v) { changeAttr(E(this), null, null, 'shadowrootadoptedstylesheets', str(v)); },
  get shadowRootSlotAssignment() { return lower(hAttr(E(this).id, 'shadowrootslotassignment') ?? '') === 'manual' ? 'manual' : 'named'; },
  set shadowRootSlotAssignment(v) { changeAttr(E(this), null, null, 'shadowrootslotassignment', str(v)); },
});
member(HTMLSlotElement, {
  assignedNodes(options) { const s = E(this); return dict(options).flatten ? flatSlotNodes(s) : slotNodes(s); },
  assignedElements(options) { return this.assignedNodes(options).filter((n) => S(n).k === ELEMENT); },
  assign(...nodes) {
    const s = E(this), roots = new Set([rootState(s)]), list = [...new Set(nodes)];
    for (const n of list) if (!branded(n) || (S(n).k !== ELEMENT && S(n).k !== TEXT)) throw new TypeError('Only elements and texts can be assigned');
    for (const n of s.manual ?? []) S(n).manualSlot = null;
    for (const n of list) {
      const other = S(n).manualSlot;
      // A node is in one slot at a time.
      if (other && other !== this) { const o = S(other); o.manual = o.manual.filter((x) => x !== n); roots.add(rootState(o)); }
      S(n).manualSlot = this;
    }
    s.manual = list;
    for (const r of roots) if (r.host) checkSlots(r);
  },
});
member(G.HTMLTitleElement, { get text() { return childText(E(this)); }, set text(v) { setTextContent(E(this), str(v)); } });
member(G.HTMLScriptElement, {
  get text() { return childText(E(this)); }, set text(v) { setTextContent(E(this), str(v)); },
  /** Scripts made by scripts are asynchronous until told otherwise ("force async"). */
  get async() { const s = E(this); return !!s.forceAsync || hAttr(s.id, 'async') !== null; }, set async(v) { const s = E(this); s.forceAsync = false; if (v) changeAttr(s, null, null, 'async', ''); else dropAttr(s, null, 'async'); },
});
oDefine(G.HTMLScriptElement, 'supports', { value: function supports(t) { return ['classic', 'module', 'importmap'].includes(str(t)); }, writable: true, enumerable: true, configurable: true });
const childText = (s) => { let t = ''; for (const c of hChildren(s.id)) if (hKind(c) === TEXT || hKind(c) === CDATA) t += hData(c); return t; };
member(G.HTMLBaseElement, { get href() { const s = E(this), v = hAttr(s.id, 'href') ?? ''; const d = docState(s); return hResolve(v, d.fallbackBase ?? d.url) ?? v; }, set href(v) { changeAttr(E(this), null, null, 'href', str(v)); } });
/** "HyperlinkElementUtils": the same parts and setters as the URL class; `get` / `put` = the attribute with the address. */
function hyperlinkParts(X, get, put) {
  const parts = (s) => { const v = get(s); if (v === null) return null; const d = docState(s); return hUrlParse(v, baseUrl(d), d.charset); };
  ['href', 'origin', 'protocol', 'username', 'password', 'host', 'hostname', 'port', 'pathname', 'search', 'hash'].forEach((k, i) => {
    if (i === 0) return;
    const d = oGetDesc({
      get [k]() { const p = parts(E(this)); return p === null ? (i === 2 ? ':' : '') : p[i]; },
      set [k](v) { const s = E(this), t = str(v), p = parts(s); if (p !== null) put(s, hUrlSet(p[0], i, t)[0]); },
    }, k);
    if (i === 1) delete d.set;
    oDefine(X.prototype, k, { ...d, enumerable: true, configurable: true });
  });
  relListOf(X);
}
const relListOf = (X) => member(X, { get relList() { return tokenList(E(this), 'rel', X === G.HTMLLinkElement ? ['stylesheet', 'preload', 'icon', 'modulepreload', 'prefetch', 'preconnect', 'dns-prefetch', 'alternate', 'manifest', 'next', 'expect'] : ['noreferrer', 'noopener', 'opener']); }, set relList(v) { this.relList.value = v; } });
for (const X of [G.HTMLAnchorElement, G.HTMLAreaElement]) {
  reflect(X, 'href@');
  hyperlinkParts(X, (s) => hAttr(s.id, 'href'), (s, v) => changeAttr(s, null, null, 'href', v));
  member(X, { get text() { return hText(E(this).id); }, set text(v) { setTextContent(E(this), str(v)); }, toString() { return this.href; } });
}
relListOf(G.HTMLLinkElement);
for (const C of [G.HTMLLinkElement, G.HTMLScriptElement, G.HTMLStyleElement]) member(C, { get blocking() { return tokenList(E(this), 'blocking', ['render']); }, set blocking(v) { this.blocking.value = v; } });
member(G.HTMLLinkElement, { get sizes() { return tokenList(E(this), 'sizes'); }, set sizes(v) { this.sizes.value = v; } });
member(G.HTMLIFrameElement, { get sandbox() { return tokenList(E(this), 'sandbox', ['allow-scripts', 'allow-same-origin', 'allow-forms', 'allow-popups', 'allow-modals', 'allow-downloads', 'allow-top-navigation', 'allow-top-navigation-by-user-activation', 'allow-popups-to-escape-sandbox', 'allow-storage-access-by-user-activation']); }, set sandbox(v) { this.sandbox.value = v; }, get contentDocument() { return contentDocument(E(this)); }, get contentWindow() { return contentWindow(E(this)); }, getSVGDocument() { return contentDocument(E(this)); } });
member(G.HTMLObjectElement, { get contentDocument() { return contentDocument(E(this)); }, get contentWindow() { return contentWindow(E(this)); }, getSVGDocument() { return contentDocument(E(this)); } });
member(G.HTMLEmbedElement, { getSVGDocument() { return contentDocument(E(this)); } });
member(G.HTMLFrameElement, { get contentDocument() { return contentDocument(E(this)); }, get contentWindow() { return contentWindow(E(this)); } });
/** What an attribute says about a side of an image that is not shown; undefined = nothing. */
const sideSaid = (s, k) => { const n = parseInt(hAttr(s.id, k) ?? '', 10); return n >= 0 ? n + 0 : undefined; };
member(G.HTMLImageElement, {
  get width() { const s = E(this), r = hRects(s.id); return r.length ? Math.round(r[2]) : sideSaid(s, 'width') ?? natural(s, 'w'); }, set width(v) { const n = v >>> 0; changeAttr(E(this), null, null, 'width', `${n > MOST ? 0 : n}`); },
  get height() { const s = E(this), r = hRects(s.id); return r.length ? Math.round(r[3]) : sideSaid(s, 'height') ?? natural(s, 'h'); }, set height(v) { const n = v >>> 0; changeAttr(E(this), null, null, 'height', `${n > MOST ? 0 : n}`); },
});
member(G.HTMLTableElement, {
  get rows() { const s = E(this); return cached(s, 'rows', () => collection(() => tableRows(s))); },
  get tBodies() { const s = E(this); return cached(s, 'tb', () => collection(() => htmlChildren(s, 'tbody'))); },
  get tHead() { return wrap(htmlChildren(E(this), 'thead')[0] ?? null); }, get tFoot() { return wrap(htmlChildren(E(this), 'tfoot')[0] ?? null); }, get caption() { return wrap(htmlChildren(E(this), 'caption')[0] ?? null); },
  createTHead() { return this.tHead ?? insertPart(this, 'thead'); }, createTFoot() { return this.tFoot ?? insertPart(this, 'tfoot'); }, createCaption() { return this.caption ?? insertPart(this, 'caption'); },
  createTBody() { return insertPart(this, 'tbody'); }, deleteTHead() { this.tHead?.remove(); }, deleteTFoot() { this.tFoot?.remove(); }, deleteCaption() { this.caption?.remove(); },
  insertRow(index = -1) {
    const rows = this.rows, n = rows.length, i = index | 0;
    if (i < -1 || i > n) fail('IndexSizeError', 'No such row');
    const row = htmlElementLike(this, 'tr');
    if (n === 0) { const b = this.tBodies[this.tBodies.length - 1] ?? insertPart(this, 'tbody'); b.appendChild(row); } else if (i === -1 || i === n) rows[n - 1].parentNode.appendChild(row); else rows[i].parentNode.insertBefore(row, rows[i]);
    return row;
  },
  deleteRow(index) { if (arguments.length < 1) few(1, arguments.length); deleteFrom(this.rows, index); },
});
const htmlElementLike = (el, name) => wrap(hCreate(hOwner(S(el).id), ELEMENT, HTML, '', name));
const htmlChildren = (s, name) => hChildren(s.id).filter((c) => { if (hKind(c) !== ELEMENT) return false; const n = hName(c); return n[0] === HTML && n[2] === name; });
const tableRows = (s) => {
  const part = (n) => htmlChildren(s, n).flatMap((p) => htmlChildren({ id: p }, 'tr'));
  const body = [];
  for (const c of hChildren(s.id)) { if (hKind(c) !== ELEMENT) continue; const n = hName(c); if (n[0] !== HTML) continue; if (n[2] === 'tr') body.push(c); else if (n[2] === 'tbody') body.push(...htmlChildren({ id: c }, 'tr')); }
  return [...part('thead'), ...body, ...part('tfoot')];
};
function insertPart(table, name) {
  const el = htmlElementLike(table, name);
  let before = null;
  if (name === 'caption') before = table.firstChild;
  else if (name === 'thead') before = [...table.children].find((c) => !['caption', 'colgroup'].includes(c.localName)) ?? null;
  else if (name === 'tbody') { const b = table.tBodies; before = b.length ? b[b.length - 1].nextSibling : null; }
  table.insertBefore(el, before);
  return el;
}
function deleteFrom(list, index) {
  const i = index | 0;
  if (i < -1 || i >= list.length) fail('IndexSizeError', 'No such item');
  const x = i === -1 ? list[list.length - 1] : list[i];
  if (x) x.remove();
}
member(G.HTMLTableSectionElement, {
  get rows() { const s = E(this); return cached(s, 'rows', () => collection(() => htmlChildren(s, 'tr'))); },
  insertRow(index = -1) { const r = this.rows, i = index | 0; if (i < -1 || i > r.length) fail('IndexSizeError'); const row = htmlElementLike(this, 'tr'); this.insertBefore(row, i === -1 ? null : r[i] ?? null); return row; },
  deleteRow(index) { if (arguments.length < 1) few(1, arguments.length); deleteFrom(this.rows, index); },
});
member(G.HTMLTableRowElement, {
  get cells() { const s = E(this); return cached(s, 'cells', () => collection(() => hChildren(s.id).filter((c) => hKind(c) === ELEMENT && hName(c)[0] === HTML && ['td', 'th'].includes(hName(c)[2])))); },
  get rowIndex() { let t = E(this) && this.parentElement; if (t && t.localName !== 'table') t = t.parentElement; return t && t.localName === 'table' ? [...t.rows].indexOf(this) : -1; },
  get sectionRowIndex() { const p = this.parentElement; return p && p.rows ? [...p.rows].indexOf(this) : -1; },
  insertCell(index = -1) { const r = this.cells, i = index | 0; if (i < -1 || i > r.length) fail('IndexSizeError'); const c = htmlElementLike(this, 'td'); this.insertBefore(c, i === -1 ? null : r[i] ?? null); return c; },
  deleteCell(index) { if (arguments.length < 1) few(1, arguments.length); deleteFrom(this.cells, index); },
});
member(G.HTMLTableCellElement, {
  get cellIndex() { const p = E(this) && this.parentElement; return p && p.cells ? [...p.cells].indexOf(this) : -1; },
});
member(G.HTMLTableCellElement, clamped('colSpan', 'colspan', 1, 1000, 1));
member(G.HTMLTableCellElement, clamped('rowSpan', 'rowspan', 0, 65534, 1));
member(G.HTMLTableColElement, clamped('span', 'span', 1, 1000, 1));

// ---- form controls: what a script can read and write (sending a form comes with B2 / B4)

const formOf = (s) => {
  const id = hAttr(s.id, 'form');
  // (An attribute is stronger than the word of the parser, for good.)
  if (id !== null && connected(s)) { hFormOf(s.id, true); const r = rootState(s), f = id === '' ? null : firstById(r, id); return f && S(f).local === 'form' ? f : null; }
  const tied = hFormOf(s.id);
  if (tied !== null) return wrap(tied);
  for (let p = hParent(s.id); p !== null; p = hParent(p)) if (hKind(p) === ELEMENT && hName(p)[0] === HTML && hName(p)[2] === 'form') return wrap(p);
  return null;
};
for (const n of ['Input', 'Button', 'Select', 'TextArea', 'Output', 'FieldSet', 'Object']) {
  member(G[`HTML${n}Element`], {
    get form() { return formOf(E(this)); },
    get willValidate() { return willValidate(E(this)); },
    get validity() { const s = E(this); return (s.validity ??= brand(oCreate(ValidityState.prototype), { el: s })); },
    get validationMessage() { const s = E(this), p = willValidate(s) ? problems(s) : []; return p.length === 0 ? '' : p.includes('customError') ? s.customError : MESSAGES[p[0]]; },
    checkValidity() { return checkField(E(this)); },
    reportValidity() { const s = E(this), ok = checkField(s); if (!ok) focusElement(s); return ok; }, setCustomValidity(m) { const s = E(this); s.customError = str(m).replace(/\r\n?/g, '\n'); if (s.local === 'input' || s.local === 'textarea') showField(s); },
  });
}
for (const n of ['Input', 'Button', 'Select', 'TextArea', 'Output', 'Progress', 'Meter']) {
  member(G[`HTML${n}Element`], { get labels() { const s = E(this); if (s.local === 'input' && inputType(s) === 'hidden') return null; return cached(s, 'labels', () => liveList(() => { const r = rootState(s), l = hByTag(r.id, 'label'); return (r.local === 'label' ? [r.id, ...l] : l).filter((x) => wrap(x).control === this); })); } });
}
const LABELABLE = new Set(['button', 'input', 'meter', 'output', 'progress', 'select', 'textarea']);
member(G.HTMLLabelElement, {
  get control() {
    const s = E(this), f = hAttr(s.id, 'for');
    const ok = (x) => S(x).ns === HTML && ((LABELABLE.has(S(x).local) && !(S(x).local === 'input' && x.type === 'hidden')) || isFace(S(x)));
    if (f === '') return null;
    if (f !== null) { const x = firstById(rootState(s), f); return x && ok(x) ? x : null; }
    for (const id of hElements(s.id)) if (ok(wrap(id))) return wrap(id);
    return null;
  },
  get form() { const c = this.control; return c ? (isFace(S(c)) ? formOf(S(c)) : c.form ?? null) : null; },
});
const INPUT_TYPES = new Set(['hidden', 'text', 'search', 'tel', 'url', 'email', 'password', 'date', 'month', 'week', 'time', 'datetime-local', 'number', 'range', 'color', 'checkbox', 'radio', 'file', 'submit', 'image', 'reset', 'button']);
const inputType = (s) => { const t = lower(hAttr(s.id, 'type') ?? ''); return INPUT_TYPES.has(t) ? t : 'text'; };
member(G.HTMLDataListElement, { get options() { const s = E(this); return cached(s, 'options', () => collection(() => hByTag(s.id, 'option').filter((id) => hName(id)[0] === HTML))); } });
member(G.HTMLInputElement, {
  get type() { return inputType(E(this)); }, set type(v) { changeAttr(E(this), null, null, 'type', str(v)); },
  get checked() { return isChecked(E(this)); }, set checked(v) { setChecked(E(this), !!v); },
  get files() { E(this); return null; }, get list() { const s = E(this), l = hAttr(s.id, 'list'), x = l && firstById(rootState(s), l); return x && S(x).local === 'datalist' ? x : null; },
  get size() { return upTo(hAttr(E(this).id, 'size'), 1, 20); }, set size(v) { const n = v >>> 0; if (n === 0) fail('IndexSizeError', 'The size cannot be 0'); changeAttr(E(this), null, null, 'size', `${n > MOST ? 20 : n}`); },
  get width() { const s = E(this), r = hRects(s.id); return inputType(s) !== 'image' ? 0 : r.length ? Math.round(r[2]) : sideSaid(s, 'width') ?? s.picture?.w ?? 0; }, set width(v) { const n = v >>> 0; changeAttr(E(this), null, null, 'width', `${n > MOST ? 0 : n}`); },
  get height() { const s = E(this), r = hRects(s.id); return inputType(s) !== 'image' ? 0 : r.length ? Math.round(r[3]) : sideSaid(s, 'height') ?? s.picture?.h ?? 0; }, set height(v) { const n = v >>> 0; changeAttr(E(this), null, null, 'height', `${n > MOST ? 0 : n}`); },
});
/** Of several buttons of a group that the text of the page marks, only the last one is. */
function isChecked(s) {
  if (s.checked !== undefined) return s.checked;
  if (hAttr(s.id, 'checked') === null) return false;
  if (inputType(s) !== 'radio') return true;
  // (Out of the page, without a form, nobody is together with anybody yet.)
  if (!connected(s) && rootState(s).k === ELEMENT && formOf(s) === null) return true;
  const g = radioGroup(s);
  return g[g.length - 1] === s || !g.slice(g.indexOf(s) + 1).some((o) => o.checked === undefined && hAttr(o.id, 'checked') !== null) && !g.some((o) => o.checked === true);
}
function setChecked(s, v) {
  s.checked = v; s.dirtyChecked = true; X.choices = true;
  if (v && inputType(s) === 'radio') for (const o of radioGroup(s)) if (o !== s && isChecked(o)) { o.checked = false; showField(o); }
  showField(s);
}
/** Tells the page engine what a field holds, when that is not what its attributes say. */
function showField(s) {
  if (s.picked) S(s.picked).version = -1;
  if (s.local === 'select') { const on = selectedIds(s); for (const id of optionsOf(s)) hField(id, null, on.includes(id), false); return; }
  if (X.validTold) tellValid(s);
  hField(s.id, s.raw ?? s.value ?? null, s.local === 'input' ? s.checked ?? null : s.local === 'option' ? s.selected ?? null : null, !!s.indeterminate);
}
function radioGroup(s) {
  const name = hAttr(s.id, 'name');
  if (!name) return [s];
  const form = formOf(s);
  const g = hByTag(rootState(s).id, 'input').map((id) => S(wrap(id))).filter((o) => inputType(o) === 'radio' && hAttr(o.id, 'name') === name && formOf(o) === form);
  if (!g.includes(s)) g.unshift(s);
  return g;
}
member(G.HTMLTextAreaElement, {
  ...Object.getOwnPropertyDescriptors({}),
  get type() { E(this); return 'textarea'; },
  get defaultValue() { return childText(E(this)); }, set defaultValue(v) { setTextContent(E(this), str(v)); },
  get textLength() { return this.value.length; },
});
member(G.HTMLButtonElement, { get type() { const s = E(this), t = lower(hAttr(s.id, 'type') ?? ''); return t === 'reset' || t === 'button' || t === 'submit' ? t : hAttr(s.id, 'command') !== null || hAttr(s.id, 'commandfor') !== null || hMatches(s.id, 'select > button') ? 'button' : 'submit'; }, set type(v) { changeAttr(E(this), null, null, 'type', str(v)); } });
const NOT_BELOW = new Set(['select', 'hr', 'option', 'datalist', 'selectedcontent']);
/** "List of options": not those inside another option, list or line, nor in a group of a group. */
const optionsOf = (s) => hByTag(s.id, 'option').filter((id) => {
  let groups = 0;
  for (let p = hParent(id); p !== null; p = hParent(p)) {
    if (p === s.id) return true;
    const n = hName(p)[2];
    if (NOT_BELOW.has(n) || (n === 'optgroup' && ++groups > 1)) return false;
  }
  return false;
});
const isSelected = (s) => s.selected ?? hAttr(s.id, 'selected') !== null;
function selectOf(s) {
  let groups = 0;
  for (let p = hParent(s.id); p !== null && hKind(p) === ELEMENT; p = hParent(p)) {
    const [ns, , n] = hName(p);
    if (ns === HTML && n === 'select') return S(wrap(p));
    if (NOT_BELOW.has(n) || (n === 'optgroup' && ++groups > 1)) return null;
  }
  return null;
}
/** How many lines of a list are seen at once. */
const displaySize = (s) => { const n = wholeNumber(hAttr(s.id, 'size')); return n !== null && n > 0 ? n : hAttr(s.id, 'multiple') !== null ? 4 : 1; };
const optionOff = (id) => {
  if (hAttr(id, 'disabled') !== null) return true;
  for (let p = hParent(id); p !== null && hKind(p) === ELEMENT; p = hParent(p)) { const n = hName(p)[2]; if (n === 'optgroup') return hAttr(p, 'disabled') !== null; if (NOT_BELOW.has(n)) return false; }
  return false;
};
function selectedIds(s) {
  const all = optionsOf(s), on = all.filter((id) => isSelected(S(wrap(id))));
  if (hAttr(s.id, 'multiple') !== null) return on;
  if (on.length) return [on[on.length - 1]];
  if (s.noneSelected) { if (s.noneSelected === all.join()) return []; s.noneSelected = undefined; }
  if (displaySize(s) !== 1) return [];
  const first = all.find((id) => !optionOff(id));
  return first === undefined ? [] : [first];
}
class HTMLOptionsCollection extends HTMLCollection {
  get length() { return listSize(S(this)); }
  set length(v) { const l = listItems(S(this)).slice(), n = v >>> 0; if (n > 100000 && n > l.length) return; for (let i = l.length - 1; i >= n; i--) l[i].remove(); for (let i = l.length; i < n; i++) S(this).select.appendChild(htmlElementLike(S(this).select, 'option')); }
  add(o, before = null) { S(this).select.add(o, before); }
  remove(i) { const x = listItems(S(this))[i | 0]; if (x) x.remove(); }
  get selectedIndex() { return S(this).select.selectedIndex; } set selectedIndex(v) { S(this).select.selectedIndex = v; }
}
idl(HTMLOptionsCollection);
member(G.HTMLSelectElement, {
  get type() { return hAttr(E(this).id, 'multiple') !== null ? 'select-multiple' : 'select-one'; },
  get options() { const s = E(this); if (!s.options) { s.options = makeList(HTMLOptionsCollection.prototype, optionsHandler, { items: null, ids: [], compute: () => optionsOf(s), version: -1, tree: false }); S(s.options).select = this; } return s.options; },
  get selectedOptions() { const s = E(this); return (s.picked ??= collection(() => selectedIds(s))); },
  get length() { return optionsOf(E(this)).length; }, set length(v) { this.options.length = v; },
  item(i) { return this.options.item(i); }, namedItem(n) { return this.options.namedItem(n); },
  add(o, before = null) {
    const s = E(this);
    if (arguments.length < 1) few(1, arguments.length);
    if (!branded(o) || !['option', 'optgroup'].includes(S(o).local)) throw new TypeError('not an <option> or <optgroup>');
    let b = before;
    if (b !== null && b !== undefined && !(branded(b) && S(b).k === ELEMENT)) b = wrap(optionsOf(s)[b | 0] ?? null);
    if (hContains(S(o).id, s.id)) fail('HierarchyRequestError');
    if (b && !hContains(s.id, S(b).id)) fail('NotFoundError', 'That is not in the list');
    if (b === o) return;
    (b ? b.parentNode : this).insertBefore(o, b ?? null);
  },
  remove(i) { const s = E(this); if (arguments.length === 0) removeNode(s); else this.options.remove(i); },
  get selectedIndex() { const s = E(this), x = selectedIds(s)[0]; return x === undefined ? -1 : optionsOf(s).indexOf(x); },
  set selectedIndex(v) { const s = E(this), all = optionsOf(s); const i = v | 0; X.choices = true; for (const id of all) S(wrap(id)).selected = false; if (all[i] !== undefined) { const o = S(wrap(all[i])); o.selected = o.dirtySelected = true; } s.noneSelected = all[i] === undefined ? all.join() : undefined; showField(s); showChosen(s); },
  get value() { const x = selectedIds(E(this))[0]; return x === undefined ? '' : wrap(x).value; },
  set value(v) { const t = str(v), all = optionsOf(E(this)); this.selectedIndex = all.findIndex((id) => wrap(id).value === t); },
});
member(G.HTMLOptionElement, {
  get text() { return optionText(E(this).id).replace(/[\t\n\f\r ]+/g, ' ').replace(/^ | $/g, ''); }, set text(v) { setTextContent(E(this), str(v)); },
  get value() { return hAttr(E(this).id, 'value') ?? this.text; }, set value(v) { changeAttr(E(this), null, null, 'value', str(v)); },
  get label() { return hAttr(E(this).id, 'label') ?? this.text; }, set label(v) { changeAttr(E(this), null, null, 'label', str(v)); },
  get selected() { const s = E(this), p = selectOf(s); return p && hAttr(p.id, 'multiple') === null ? selectedIds(p).includes(s.id) : isSelected(s); },
  set selected(v) { const s = E(this), p = selectOf(s); if (v && p && hAttr(p.id, 'multiple') === null) for (const id of optionsOf(p)) S(wrap(id)).selected = false; s.selected = !!v; s.dirtySelected = true; X.choices = true; if (p) p.noneSelected = undefined; showField(p ?? s); chosenAgain(p); },
  get index() { const s = E(this), p = selectOf(s); return p ? optionsOf(p).indexOf(s.id) : 0; },
  get form() { const p = selectOf(E(this)); return p ? formOf(p) : null; },
});
const LISTED = new Set(['button', 'fieldset', 'input', 'object', 'output', 'select', 'textarea']);
const FIELD_NAMES = [...LISTED].join(' ');
const formControls = (s, all) => (X.customElementsUsed ? hElements(rootState(s).id) : hByTags(rootState(s).id, FIELD_NAMES)).filter((id) => { const n = hName(id); return n[0] === HTML && (LISTED.has(n[2]) || isFaceId(id)) && (all || !(n[2] === 'input' && inputType({ id }) === 'image')) && formOf(S(wrap(id))) === s.self; });
class HTMLFormControlsCollection extends HTMLCollection {
  /** Several fields with the name come as a list. */
  namedItem(name) { if (arguments.length < 1) few(1, arguments.length); return fieldsNamed(S(this), str(name)) ?? null; }
}
idl(HTMLFormControlsCollection);
member(G.HTMLFormElement, {
  get elements() { const s = E(this); return cached(s, 'elements', () => makeList(HTMLFormControlsCollection.prototype, controlsHandler, { items: null, ids: [], compute: () => formControls(s), version: -1, tree: false })); },
  get length() { return formControls(E(this)).length; },
  get action() { const s = E(this), v = hAttr(s.id, 'action'); return v ? docResolve(v, docState(s)) ?? v : docState(s).url; }, set action(v) { changeAttr(E(this), null, null, 'action', str(v)); },
  get method() { const t = lower(hAttr(E(this).id, 'method') ?? ''); return t === 'post' || t === 'dialog' ? t : 'get'; }, set method(v) { changeAttr(E(this), null, null, 'method', str(v)); },
  get autocomplete() { return lower(hAttr(E(this).id, 'autocomplete') ?? '') === 'off' ? 'off' : 'on'; }, set autocomplete(v) { changeAttr(E(this), null, null, 'autocomplete', str(v)); },
  checkValidity() { return formControls(E(this)).map((id) => checkField(S(wrap(id)))).every((ok) => ok); },
  reportValidity() { return reportForm(E(this)); },
  submit() { submitForm(E(this), null, false); },
  requestSubmit(submitter = null) { submitForm(E(this), submitter, true); },
  reset() { resetForm(E(this)); },
});
member(G.HTMLFieldSetElement, { get type() { E(this); return 'fieldset'; }, get elements() { const s = E(this); return cached(s, 'elements', () => collection(() => hElements(s.id).filter((id) => hName(id)[0] === HTML && (LISTED.has(hName(id)[2]) || isFaceId(id))))); } });
member(G.HTMLOutputElement, { get type() { E(this); return 'output'; }, get value() { return hText(E(this).id); }, set value(v) { setTextContent(E(this), str(v)); }, get htmlFor() { return tokenList(E(this), 'for'); } });
const setReal = (o, a, v) => { const n = +v; if (!Number.isFinite(n)) throw new TypeError('not a finite number'); changeAttr(E(o), null, null, a, `${n}`); };
const between = (n, low, high) => Math.min(Math.max(n, low), high);
member(G.HTMLProgressElement, {
  get max() { const n = realNumber(hAttr(E(this).id, 'max')); return n !== null && n > 0 ? n : 1; }, set max(v) { if (+v > 0 || !Number.isFinite(+v)) setReal(this, 'max', v); else E(this); },
  get value() { return between(realNumber(hAttr(E(this).id, 'value')) ?? 0, 0, this.max); }, set value(v) { setReal(this, 'value', v); },
});
member(G.HTMLMeterElement, {
  get min() { return realNumber(hAttr(E(this).id, 'min')) ?? 0; }, set min(v) { setReal(this, 'min', v); },
  get max() { return Math.max(realNumber(hAttr(E(this).id, 'max')) ?? 1, this.min); }, set max(v) { setReal(this, 'max', v); },
  get value() { return between(realNumber(hAttr(E(this).id, 'value')) ?? 0, this.min, this.max); }, set value(v) { setReal(this, 'value', v); },
  get low() { const { min, max } = this; return between(realNumber(hAttr(E(this).id, 'low')) ?? min, min, max); }, set low(v) { setReal(this, 'low', v); },
  get high() { const { low, max } = this; return between(realNumber(hAttr(E(this).id, 'high')) ?? max, low, max); }, set high(v) { setReal(this, 'high', v); },
  get optimum() { const { min, max } = this; return between(realNumber(hAttr(E(this).id, 'optimum')) ?? (min + max) / 2, min, max); }, set optimum(v) { setReal(this, 'optimum', v); },
});
for (const X of [G.HTMLInputElement, G.HTMLButtonElement]) member(X, { get formAction() { const s = E(this), d = docState(s), v = hAttr(s.id, 'formaction'); return v ? docResolve(v, d) ?? v : d.url; }, set formAction(v) { changeAttr(E(this), null, null, 'formaction', str(v)); } });
member(G.HTMLCanvasElement, {
  get width() { return upTo(hAttr(E(this).id, 'width'), 0, 300); }, set width(v) { const n = v >>> 0; changeAttr(E(this), null, null, 'width', `${n > MOST ? 300 : n}`); },
  get height() { return upTo(hAttr(E(this).id, 'height'), 0, 150); }, set height(v) { const n = v >>> 0; changeAttr(E(this), null, null, 'height', `${n > MOST ? 150 : n}`); },
});
if (!frame?.worker) handlerAccessors(G.HTMLBodyElement.prototype, WINDOW_HANDLERS, (o) => docState(E(o)).view);
if (!frame?.worker) handlerAccessors(G.HTMLFrameSetElement.prototype, WINDOW_HANDLERS, (o) => docState(E(o)).view);

function cloneFormState(from, to) {
  if (from.nonce) to.nonce = from.nonce;
  // What was allowed (or not) there stays so here.
  if (from.styleSeen !== undefined) { to.styleSeen = from.styleSeen; if (from.attrStopped) { to.attrStopped = true; hForbidStyle(to.id, true); } }
  if (from.local === 'script') to.started = from.started;
  if (from.ns !== HTML) return;
  if (from.local === 'input') { to.checked = from.checked; to.dirtyChecked = from.dirtyChecked; to.value = from.value; to.indeterminate = from.indeterminate; if (from.files) to.files = from.files; showField(to); } else if (from.local === 'textarea') { to.value = from.value; showField(to); }
}
function formAttribute(el, local, old, value) {
  if (local === 'open' && el.local === 'details' && el.ns === HTML && (old === null) !== (value === null)) detailsChanged(el, value !== null);
  if (el.ns !== HTML) return;
  if (el.local === 'input') fieldAttribute(el, local, old, value);
  if (X.validTold && CHECKED_FIELDS.has(el.local)) tellValid(el);
  if (X.policed && el.local === 'base' && local === 'href' && connected(el)) baseUrl(docState(el));
  if (local === 'popover' || local === 'popovertarget' || local === 'commandfor' || local === 'inert' || local === 'open') windowAttribute(el, local, old, value);
  if (local === 'selected' && el.local === 'option' && !el.dirtySelected) { el.selected = value !== null; X.choices = true; if (value !== null) onlyOption(el); const p = selectOf(el); if (p) { p.noneSelected = undefined; showField(p); } }
  if (el.local === 'select' && local === 'multiple' && value === null) { const on = optionsOf(el).filter((id) => isSelected(S(wrap(id)))); for (const id of on.slice(1)) S(wrap(id)).selected = false; }
  if (el.local === 'select' && (local === 'multiple' || local === 'size')) { el.noneSelected = undefined; if (el.picked) S(el.picked).version = -1; }
  if ((local === 'selected' || local === 'disabled') && el.local === 'option' && X.mirrors && (old === null) !== (value === null)) chosenAgain(selectOf(el));
  if (el.listing) listChanged(el);
  if (local === 'disabled' && el.local === 'optgroup' && X.mirrors) chosenAgain(lineList(el.id));
  if (el.local === 'select' && X.mirrors) { if (local === 'size') chosenAgain(el); else if (local === 'multiple' && (old === null) !== (value === null)) { if (value === null) showChosen(el); else showAllLines(el); } }
  if ((local === 'src' || local === 'srcdoc') && (el.local === 'iframe' || el.local === 'frame') && el.frame && !el.inserting && !(local === 'src' && hAttr(el.id, 'srcdoc') !== null)) navigateFrame(el, false);
  if (local === 'loading' && el.nearThen) notWaiting(el);
  if ((local === 'type' || local === (el.local === 'object' ? 'data' : 'src')) && isPlug(el) && connected(el)) plugChanged(el);
  if (el.local === 'img' || el.local === 'source') imageAttribute(el, local, old, value);
  if (ALL && ((el.local === 'video' && local === 'poster') || (el.local === 'input' && local === 'src')) && connected(el)) otherPicture(el);
  if (el.local === 'link' && ['href', 'rel', 'disabled', 'type', 'as', 'crossorigin', 'media', 'imagesrcset', 'imagesizes'].includes(local)) { linkAttribute(el, local, old, value); }
  if (ALL && MEDIA_NAMES.has(el.local)) {
    if (isMedia(el)) { if (local === 'src' && value !== null && el.media?.source == null) mediaLoad(el); } else if (el.local === 'track' && local === 'src') trackSource(el);
  }
  if (el.local === 'style' && (local === 'type' || local === 'media') && old !== value) { if (local === 'media') { if (el.sheet) S(el.sheet).media = undefined; } else { el.sheet = null; if (connected(el)) styleLoads(el); } }
  if (local === 'blocking' && el.local === 'link' && connected(el) && blocksRender(el)) linkBlocks(el);
  if (el.local === 'canvas' && (local === 'width' || local === 'height') && canvasParts) canvasParts.resetDrawing(el);
  if (!ALL && X.policed && local === 'src' && MEDIA.has(el.local)) mediaArrived(el);
  if (local === 'async' && el.local === 'script') el.forceAsync = false;
  if (local === 'src' && el.local === 'script' && value !== null && connected(el)) runInsertedScript(el);
}
/** Not every change asks for the file again (HTML 4.6.7.11): with `media` the same sheet counts or not. */
function linkAttribute(el, local, old, value) {
  if (old === value) return;
  if (el.sheetText !== undefined) {
    if (local === 'media') { if (el.sheet) S(el.sheet).media = undefined; return; }
    if (['as', 'imagesrcset', 'imagesizes'].includes(local)) return;
    const is = (v) => hTokens(lower(v ?? '')).includes('stylesheet'), css = (v) => v === null || v === '' || lower(v.trim()) === 'text/css';
    if (local === 'rel' ? is(old) && is(value) : local === 'type' && css(old) === css(value)) return;
  }
  linkChanged(el);
}
/** HTML 4.11.1: the `toggle` event comes in a task (one for several changes); opening one closes the others with its name. */
function detailsChanged(el, open) {
  queueToggle(el, open ? 'closed' : 'open', open ? 'open' : 'closed', el.togglesFor ?? null);
  if (open) for (const id of sameDetails(el)) dropAttr(S(wrap(id)), null, 'open');
}
/** The other open `<details>` with the name of `el`. */
function sameDetails(el) {
  const name = hAttr(el.id, 'name');
  return name ? Array.from(hByTag(hRootOf(el.id), 'details', HTML, true)).filter((id) => id !== el.id && hAttr(id, 'name') === name && hAttr(id, 'open') !== null) : [];
}
/** An open `<details>` came into the tree: it closes if one with its name is open already. */
function detailsArrived(el, byParser) {
  if (hAttr(el.id, 'open') === null) return;
  if (byParser) queueToggle(el, 'closed', 'open', null);
  if (sameDetails(el).length > 0) dropAttr(el, null, 'open');
}
function elementChildrenChanged(el) {
  if (el.half) return;
  if (el.local === 'style') { el.sheet = null; if (el.sheetSent) { el.sheetSent = false; hSheet(el.id, childText(el)); } if (X.policed) styleArrived(el); styleLoads(el); }
  if (el.local === 'script' && !el.started && connected(el)) runInsertedScript(el);
}
function resetForm(s) {
  if (!dispatch(s, s.self, makeEvent(Event, 'reset', { bubbles: true, cancelable: true }))) return;
  for (const id of formControls(s, true)) { const c = S(wrap(id)); if (isFace(c)) { callReaction(c, 'formResetCallback', []); continue; } if (c.value !== undefined && c.value !== (hAttr(c.id, 'value') ?? '')) fieldMoved(c); c.value = undefined; c.raw = undefined; c.checked = undefined; c.dirtyChecked = false; c.typed = false; c.badInput = false; c.used = false; if (c.files && c.local === 'input') c.files = undefined; if (c.local === 'output') { const t = c.defaultText; c.defaultText = undefined; if (t !== undefined) setTextContent(c, t); continue; } if (c.local === 'select') { c.noneSelected = undefined; for (const id of optionsOf(c)) { const o = S(wrap(id)); o.selected = undefined; o.dirtySelected = false; } } showField(c); if (c.local === 'select') showChosen(c); }
}
/** Tells the page about every wrong field; the first one gets the focus. */
function reportForm(f) {
  const all = formControls(f).map((id) => S(wrap(id)));
  for (const c of all) c.used = true;
  const bad = all.filter((c) => !checkField(c));
  if (bad.length) focusElement(bad[0]);
  return bad.length === 0;
}
/** The encoding in which the answers of a form are written. */
function formCharset(s, d) {
  const asked = hAttr(s.id, 'accept-charset');
  const name = asked === null ? d.charset : lower(asked).split(/[\t\n\f\r ]+/).map((x) => hEncoding(x)).find((x) => x !== null) ?? 'UTF-8';
  return name === 'replacement' || name.startsWith('UTF-16') ? 'UTF-8' : name;
}
/** HTML 4.10.22.3 "form submission algorithm". `events` = with validation and the submit event (a button, requestSubmit). */
/** "Plan to navigate": the form is sent in a moment. Only the last thing that a window was asked for counts; and when a
 *  button sends the form, not what its listeners have sent before. */
function planForm(s, w, go, byButton, url) {
  // (A script runs later anyway.)
  if (url.startsWith('javascript:')) { go(); return; }
  const h = tabHolder(w);
  if (byButton) timers.delete(s.sending);
  timers.delete(h.sending);
  const trusted = X.trustedClick;
  h.sending = s.sending = addTimer(() => {
    h.sending = s.sending = undefined;
    if (S(w).dead) return;
    const was = X.trustedClick;
    X.trustedClick = trusted;
    try { go(); } finally { X.trustedClick = was; }
  }, 0, false, []);
}
function submitForm(s, submitter, events) {
  const d = docState(s);
  if (!connected(s) || !d.view || !allows(d, 'allow-forms')) return;
  const sub = submitter && submitter !== s.self ? S(submitter) : null;
  const own = (name) => (sub ? hAttr(sub.id, `form${name}`) : null) ?? hAttr(s.id, name);
  if (events) {
    if (sub && (sub.k !== ELEMENT || !['submit', 'image'].includes(submitter.type))) throw new TypeError('not a submit button');
    if (sub && formOf(sub) !== s.self) fail('NotFoundError', 'The button belongs to another form');
    if (s.submitting) return;
    s.submitting = true;
    try {
      if (hAttr(s.id, 'novalidate') === null && !(sub && hAttr(sub.id, 'formnovalidate') !== null) && !reportForm(s)) return;
      if (!dispatch(s, s.self, makeEvent(win.SubmitEvent, 'submit', { bubbles: true, cancelable: true, composed: sub !== null, submitter: sub ? submitter : null }))) return;
    } finally { s.submitting = false; }
  }
  if (!connected(s) || !d.view || S(d.view).dead) return;
  // (Submitted again while its entry list is being made, from a `formdata` listener: nothing happens.)
  if (s.building) return;
  const charset = formCharset(s, d), list = formEntries(s, sub ? submitter : null, charset);
  // (Who hears of the list may have taken the form away.)
  if (!connected(s) || !d.view || S(d.view).dead) return;
  const action = own('action'), u = action === null || action === '' ? d.url : docResolve(action, d);
  if (u === null) return;
  let method = u.startsWith('javascript:') && lower(own('method') ?? '') !== 'dialog' ? 'get' : lower(own('method') ?? 'get');
  if (method === 'dialog') { const dialog = s.self.closest('dialog'); if (dialog) dialog.close(sub ? hAttr(sub.id, 'value') ?? undefined : undefined); return; }
  if (X.policed && goingStops(d, u, true)) return;
  const how = { form: true, by: d, policy: linkPolicy(s), user: userActive(), source: sub ? submitter : s.self, replace: d.whole !== true && !userActive() && targetOf(s, own('target')) === '' };
  const target = targetOf(s, own('target')), linked = linkedBy(s, target), text = list.map(([k, v]) => [crlf(k), crlf(typeof v === 'string' ? v : S(v).name)]);
  if (method !== 'post') {
    const to = /^(https?|file|data):/.test(u) ? hUrlSet(u, SEARCH, `?${formText(text, charset)}`)[HREF] : u;
    goTo(d.view, target, to, (w) => planForm(s, w, () => S(w).api.navigate(to, false, how), events, to), { linked, policy: how.policy });
    return;
  }
  const type = lower(own('enctype') ?? '');
  let bytes, mime;
  how.fields = list;
  if (type === 'multipart/form-data') [bytes, mime] = multipart(list, charset);
  else if (type === 'text/plain') { mime = type; bytes = new Uint8Array(hEncodeText(charset, text.map(([k, v]) => `${k}=${v}\r\n`).join(''))); } else { mime = 'application/x-www-form-urlencoded'; bytes = utf8(formText(text, charset)); }
  goTo(d.view, target, u, (w) => planForm(s, w, () => {
    const f = tabHolder(w);
    if (f === X.tab && S(w).nav && !S(w).nav.goingTo({ type: how.replace ? 'replace' : 'push', url: u, user: how.user && !!X.trustedClick, source: sourceFor(how, S(S(w).api.document)), form: fieldsFor(how) })) return;
    if (f === X.tab) hNavigate(u, 'POST', bytes.slice().buffer, mime, false, false, userActive(), null, ...comesFrom(d, how.policy, u, 'POST'));
    else if (ALL) goFrame(f, u, false, { ...how, method: 'POST', bytes, type: mime });
    else exchange({ method: 'POST', url: u, headers: [['Content-Type', mime], ['Accept', 'text/html,*/*']], bytes, cookies: true }, (a) => { if (a.error === undefined) queueFrame(f, u, utf8Text(a.bytes), (headerOf(a.headers, 'content-type') ?? 'text/html').split(';')[0].trim()); });
  }, events, u), { method: 'POST', body: bytes.slice().buffer, type: mime, linked, policy: how.policy });
}

// ---- constraint validation (HTML 4.10.21)

const FLAGS = ['valueMissing', 'typeMismatch', 'patternMismatch', 'tooLong', 'tooShort', 'rangeUnderflow', 'rangeOverflow', 'stepMismatch', 'badInput', 'customError'];
class ValidityState {
  constructor() { illegal(); }
  get valid() { return problems(S(this).el).length === 0; }
}
for (const f of FLAGS) oDefine(ValidityState.prototype, f, { ...oGetDesc({ get [f]() { return problems(S(this).el).includes(f); } }, f), enumerable: true, configurable: true });
idl(ValidityState);
const EMAIL = /^[a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*$/;
/** A `required` list where nothing is chosen, or only its first line that says what to choose. */
function nothingChosen(s) {
  const on = selectedIds(s);
  if (on.length === 0) return true;
  if (hAttr(s.id, 'multiple') !== null || (wholeNumber(hAttr(s.id, 'size')) ?? 1) > 1) return false;
  const first = optionsOf(s)[0];
  if (on[0] !== first || wrap(first).value !== '') return false;
  for (let p = hParent(first); p !== s.id; p = hParent(p)) if (hName(p)[2] === 'optgroup') return false;
  return true;
}
const willValidate = (s) => {
  if (isFace(s)) return !faceDisabled(s) && hAttr(s.id, 'readonly') === null && !hMatches(s.id, 'datalist *');
  if (s.ns !== HTML || !['input', 'button', 'select', 'textarea'].includes(s.local) || hMatches(s.id, ':disabled') || hMatches(s.id, 'datalist *')) return false;
  if (s.local === 'input') return !['hidden', 'reset', 'button'].includes(inputType(s)) && !(hAttr(s.id, 'readonly') !== null);
  return s.local === 'textarea' ? hAttr(s.id, 'readonly') === null : s.local !== 'button' || s.self.type === 'submit';
};
/** What is wrong with the value of a field (names of the ValidityState flags). */
function problems(s) {
  if (isFace(s)) return s.flags ?? [];
  const out = [];
  if (s.customError) out.push('customError');
  if (s.ns !== HTML || !['input', 'select', 'textarea'].includes(s.local)) return out;
  const type = s.local === 'input' ? inputType(s) : s.local, v = s.self.value, required = hAttr(s.id, 'required') !== null;
  const changeable = !hMatches(s.id, ':disabled') && hAttr(s.id, 'readonly') === null;
  if (type === 'radio') { if (!hAttr(s.id, 'name')) return out; const g = radioGroup(s); if (g.some((o) => hAttr(o.id, 'required') !== null) && !g.some(isChecked)) out.push('valueMissing'); return out; }
  if (type === 'checkbox') { if (required && !isChecked(s)) out.push('valueMissing'); return out; }
  if (type === 'select') { if (required && nothingChosen(s)) out.push('valueMissing'); return out; }
  if (required && v === '' && (changeable || type === 'file') && !['hidden', 'range', 'color', 'submit', 'image', 'reset', 'button'].includes(type)) out.push('valueMissing');
  if (v === '') { if (s.badInput) out.push('badInput'); return out; }
  const many = type === 'email' && hAttr(s.id, 'multiple') !== null, list = many ? v.split(',').map((x) => x.trim()) : [v];
  if (type === 'email' && !list.every((x) => EMAIL.test(x))) out.push('typeMismatch');
  if (type === 'url' && hUrlParse(v, null) === null) out.push('typeMismatch');
  const pattern = hAttr(s.id, 'pattern');
  if (pattern !== null && ['text', 'search', 'tel', 'url', 'email', 'password'].includes(type)) {
    let re = null;
    try { new RegExp(pattern, 'v'); re = new RegExp(`^(?:${pattern})$`, 'v'); } catch { /* a wrong pattern is ignored */ }
    if (re && !list.every((x) => re.test(x))) out.push('patternMismatch');
  }
  if (s.value !== undefined && s.typed && (type === 'textarea' || TEXT_TYPES.has(type))) {
    const max = parseInt(hAttr(s.id, 'maxlength'), 10), min = parseInt(hAttr(s.id, 'minlength'), 10);
    if (max >= 0 && v.length > max) out.push('tooLong');
    if (min >= 0 && v.length < min) out.push('tooShort');
  }
  if (type !== 'textarea' && type !== 'select') numberProblems(s, out);
  return out;
}
const MESSAGES = {
  valueMissing: 'Completează acest câmp.', typeMismatch: 'Valoarea nu are forma cerută.', patternMismatch: 'Valoarea nu are forma cerută.', tooLong: 'Textul e prea lung.', tooShort: 'Textul e prea scurt.',
  rangeUnderflow: 'Valoarea e prea mică.', rangeOverflow: 'Valoarea e prea mare.', stepMismatch: 'Valoarea nu e una dintre cele permise.', badInput: 'Scrie un număr.',
};
function checkField(s) {
  if (!willValidate(s) || problems(s).length === 0) return true;
  dispatch(s, s.self, makeEvent(Event, 'invalid', { cancelable: true }));
  return false;
}

// ---- activation: what a click does (DOM "legacy-pre-activation behavior", "activation behavior")

const isDisabled = (s) => (isFace(s) ? faceDisabled(s) : s.ns === HTML && ['button', 'input', 'select', 'textarea'].includes(s.local) && hMatches(s.id, ':disabled'));
function hasActivation(s) {
  if (s.k !== ELEMENT) return false;
  if (s.ns !== HTML) return s.local === 'a' && (s.ns === SVG ? svgAttr(s, 'href') !== null : s.ns === MATHML && hAttr(s.id, 'href') !== null);
  switch (s.local) {
    case 'a': case 'area': return hAttr(s.id, 'href') !== null;
    case 'button': case 'summary': return true;
    case 'input': return inputType(s) !== 'hidden';
    case 'label': return s.self.control !== null;
    default: return false;
  }
}
/** Returns a function that puts the old state back, or null. */
function preActivation(s) {
  if (s.local !== 'input') return null;
  const t = inputType(s);
  if (t === 'checkbox') {
    const checked = s.checked, now = isChecked(s), ind = s.indeterminate;
    s.flipped = true; s.dirtyChecked = true; s.checked = !now; s.indeterminate = false;
    if (ind) tellOpen(s);
    showField(s);
    return () => { s.checked = checked; s.indeterminate = ind; if (ind) tellOpen(s); showField(s); };
  }
  if (t === 'radio') {
    const old = radioGroup(s).map((o) => [o, o.checked]);
    s.flipped = !isChecked(s);
    setChecked(s, true);
    return () => { for (const [o, c] of old) { o.checked = c; showField(o); } };
  }
  return null;
}
/** `X.trustedClick`: the user has clicked, not a script. */
function runActivation(s, self, event) { const was = X.trustedClick; X.trustedClick = S(event).trusted === true; try { return activateNow(s, self, event); } finally { X.trustedClick = was; } }
function activateNow(s, self, event) {
  if (isDisabled(s)) return;
  switch (s.local) {
    case 'input': {
      const t = inputType(s);
      if (t === 'checkbox' || t === 'radio') {
        if (!connected(s) || s.flipped === false) return;
        // (The user has answered: `:user-valid`.)
        if (X.trustedClick) { s.used = true; if (X.validTold) tellValid(s); }
        dispatch(s, self, makeEvent(Event, 'input', { bubbles: true, composed: true }));
        dispatch(s, self, makeEvent(Event, 'change', { bubbles: true }));
      } else {
        const f = formOf(s);
        if (PICKED.has(t) && userActive() && !(READONLY.has(t) && hAttr(s.id, 'readonly') !== null)) { usedUp(); showPicker_(s, t); }
        if (f && (t === 'submit' || t === 'image')) submitForm(S(f), self, true); else if (f && t === 'reset') resetForm(S(f)); else runCommand(s, S(event).target);
      }
      return;
    }
    case 'button': { const f = formOf(s); if (f && self.type === 'submit') submitForm(S(f), self, true); else if (f && self.type === 'reset') resetForm(S(f)); else runCommand(s, S(event).target); return; }
    case 'label': {
      const c = self.control;
      // A click on the control itself, or on something interactive inside the label, is not repeated.
      const t = S(event).labelTarget ?? null;
      if (!c || (t && (t === c || hContains(S(c).id, S(t).id)))) return;
      for (let x = t; x && x !== self; x = x.parentElement) if (interactive(S(x))) return;
      // (The mouse or a finger: what it names gets the focus too, as if it had been pressed itself.)
      if (S(event).trusted && S(event).pointerId > 0 && (canFocus(S(c)) || (S(c).shadow && S(S(c).shadow).delegatesFocus))) { X.byKeys = false; focusElement(S(c)); }
      clickElement(S(c), event);
      return;
    }
    case 'summary': { const d = self.parentElement; if (d && d.localName === 'details' && firstSummary(d) === self) { S(d).togglesFor = null; d.open = !d.open; } return; }
    case 'a': case 'area': { const e = S(event); if (X.trustedClick && (e.ctrlKey || e.metaKey || e.shiftKey) && hAttr(s.id, 'download') === null) linkBehind(self, !!e.shiftKey); else followLink(self); }
  }
}
/** "Interactive content": a click there is for it, not for the label around it. */
function interactive(s) {
  if (s.ns !== HTML) return false;
  switch (s.local) {
    case 'a': return hAttr(s.id, 'href') !== null;
    case 'audio': case 'video': return hAttr(s.id, 'controls') !== null;
    case 'img': return hAttr(s.id, 'usemap') !== null;
    case 'input': return inputType(s) !== 'hidden';
    case 'button': case 'details': case 'embed': case 'iframe': case 'label': case 'select': case 'textarea': return true;
    default: return false;
  }
}
const firstSummary = (d) => { for (const c of hChildren(S(d).id)) if (hKind(c) === ELEMENT) { const x = S(wrap(c)); if (x.local === 'summary' && x.ns === HTML) return x.self; } return null; };
const COPIED = ['clientX', 'clientY', 'screenX', 'screenY', 'ctrlKey', 'shiftKey', 'altKey', 'metaKey', 'button', 'buttons', 'detail', 'pointerId', 'pointerType', 'isPrimary', 'width', 'height', 'pressure'];
/** `from` = the event that has caused it, `null` = the keyboard; nothing = a script. */
function clickElement(s, from) {
  if (isDisabled(s) || s.clicking) return;
  s.clicking = true;
  try {
    const o = from ? S(from) : null, e = makeEvent(PointerEvent, 'click', { bubbles: true, cancelable: true, composed: true, view: docState(s).view, pointerId: -1 });
    if (o && o.trusted) for (const k of COPIED) if (o[k] !== undefined) S(e)[k] = o[k];
    S(e).trusted = from === null || !!(o && o.trusted);
    if (o) S(e).passedOn = true;
    S(e).labelTarget = s.self;
    dispatch(s, s.self, e);
  } finally { s.clicking = false; }
}
const FOCUSABLE = new Set(['button', 'input', 'select', 'textarea', 'iframe', 'summary']), TABBED = new Set(['a', 'area', 'button', 'frame', 'iframe', 'input', 'object', 'select', 'textarea']);
/** The number in `tabindex`, or null. */
const tabPlace = (s) => { const t = hAttr(s.id, 'tabindex'), m = t === null ? null : /^[\t\n\f\r ]*([-+]?\d+)/.exec(t); return m && Math.abs(+m[1]) <= 2147483648 ? m[1] | 0 : null; };
const mainSummary = (s) => { const p = s.self.parentElement; return p !== null && p.localName === 'details' && firstSummary(p) === s.self; };
const focusable = (s) => (s.ns === SVG && s.local === 'a' && svgAttr(s, 'href') !== null) || (s.ns === SVG && s.local === 'svg' && hKind(hParent(s.id) ?? s.id) === DOCUMENT) || (s.ns === MATHML && s.local === 'a' && hAttr(s.id, 'href') !== null) || s.ns === HTML && ((FOCUSABLE.has(s.local) && !isDisabled(s) && !(s.local === 'input' && inputType(s) === 'hidden') && !(s.local === 'summary' && !mainSummary(s))) || ((s.local === 'a' || s.local === 'area') && hAttr(s.id, 'href') !== null) || ((s.local === 'video' || s.local === 'audio') && hAttr(s.id, 'controls') !== null) || (s.local === 'details' && firstSummary(s.self) === null));
/** The first thing inside the shadow tree of `s` that can have the focus (`delegatesFocus`). */
function focusInside(s) {
  let first = null;
  for (const id of hElements(S(s.shadow).id)) {
    const x = S(wrap(id)), able = x.shadow && S(x.shadow).delegatesFocus ? focusInside(x) : canFocus(x) ? x : null;
    if (able === null) continue;
    if (hAttr(id, 'autofocus') !== null) return able;
    first ??= able;
  }
  return first;
}
const canFocus = (s) => (focusable(s) || focusScroller(s) || (s.local === 'option' && openListOf(s) !== null && !optionOff(s.id)) || (tabPlace(s) !== null && !isDisabled(s)) || (s.ns === HTML && hAttr(s.id, 'contenteditable') !== null && editWord(s.id) !== 'false' && editWord(s.id) !== null)) && (s.ns !== SVG || !svgHidden(s)) && !(s.local === 'button' && isListButton(s));

/** The properties whose value is a `<position>` (or a list of them, or one axis of it): as computed, each axis is a
 * `<length-percentage>` (CSS Values 4: `left` 0%, `center` 50%, `right 10px` `calc(100% - 10px)`). */
const POSITION_PROPS = new Set(['background-position', 'background-position-x', 'background-position-y', 'mask-position', 'object-position', 'offset-anchor', 'offset-position']);
/** One axis as computed (`l` = its parts: a word, a length, or both); null = not worked out here. */
function axisPart(l) {
  const at = { left: 0, top: 0, 'x-start': 0, 'y-start': 0, center: 50, right: 100, bottom: 100, 'x-end': 100, 'y-end': 100 }, n = (t) => (t === '0' ? '0px' : t);
  const w = l.length > 0 ? at[lower(l[0])] : undefined;
  if (l.length === 1) return w === undefined ? n(l[0]) : `${w}%`;
  if (l.length !== 2 || w === undefined || w === 50) return null;
  if (w === 0) return n(l[1]);
  const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(%|[a-z]+)?$/i.exec(l[1]);
  if (m === null) return null;
  if (m[2] === '%') return `${+(100 - +m[1]).toFixed(6)}%`;
  if (+m[1] === 0) return '100%';
  return m[2] === undefined ? null : +m[1] < 0 ? `calc(100% + ${-m[1]}${m[2]})` : `calc(100% - ${l[1]})`;
}
/** The value of one of `POSITION_PROPS` as computed; null = not worked out here (left as the page engine says it). */
function placesComputed(k, v) {
  const p = cssParts(v);
  if (p === null || p.length === 0 || (p.length === 1 && /^(?:auto|normal|none)$/i.test(p[0]))) return null;
  const layers = layersOf(p);
  if (layers === null) return null;
  const axis = k.endsWith('-x') || k.endsWith('-y');
  // (A start or an end alone, in a single layer, stays a word, as the other browsers say it.)
  if (axis && layers.length === 1 && layers[0].length === 1 && /^[xy]-(?:start|end)$/i.test(layers[0][0])) return null;
  const out = [];
  for (const g of layers) {
    if (axis) { const a = axisPart(g); if (a === null) return null; out.push(a); continue; }
    const xy = readPosition(g);
    if (xy === null) return null;
    const a = xy.map((t) => axisPart(cssParts(t) ?? []));
    if (a.includes(null)) return null;
    out.push(a.join(' '));
  }
  return out.join(', ');
}
/** A length, a percentage or a sum of both (`calc(1% + 2px)`) as [px, %, written with %]; null = something else. */
function lpSum(t) {
  const one = (x) => { const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(px|%)?$/i.exec(x); return m === null || (m[2] === undefined && +m[1] !== 0) ? null : m[2] === '%' ? [0, +m[1], true] : [+m[1], 0, false]; };
  const s = one(t) ?? (/^calc\(\s*\S+\s*\)$/i.test(t) ? one(t.slice(5, -1).trim()) : null);
  if (s !== null) return s;
  const m = /^calc\(\s*(\S+)\s+([+-])\s+(\S+)\s*\)$/i.exec(t);
  if (m === null) return null;
  const a = one(m[1]), b = one(m[3]), k = m[2] === '-' ? -1 : 1;
  return a === null || b === null ? null : [a[0] + k * b[0], a[1] + k * b[1], a[2] || b[2]];
}
const lpSumSaid = ([px, pct, cent]) => { const n = (x) => +x.toFixed(4) + 0; if (px === 0) return cent ? `${n(pct)}%` : '0px'; if (pct === 0 && !cent) return `${n(px)}px`; return `calc(${n(pct)}% ${px < 0 ? '-' : '+'} ${n(Math.abs(px))}px)`; };
/** A shape of `clip-path`, `shape-outside`, `offset-path` as computed (CSS Shapes 1, 3.1.1): the place in percentages,
 * no radius below 0, `rect()` and `xywh()` as `inset()`. null = left as the page engine says it. */
function shapeComputed(v, k) {
  const p = cssParts(v);
  if (p === null || p.length === 0 || p.length > 2) return null;
  const i = p.findIndex((x) => /^[a-z-]+\(/i.test(x));
  if (i < 0) return null;
  const f = p[i], name = lower(f.slice(0, f.indexOf('('))), inner = cssParts(f.slice(name.length + 1, -1));
  if (inner === null) return null;
  let out = null;
  const roundAt = inner.findIndex((x) => lower(x) === 'round'), round = roundAt < 0 ? '' : ` ${inner.slice(roundAt).join(' ')}`, box = roundAt < 0 ? inner : inner.slice(0, roundAt);
  if (name === 'rect' || name === 'xywh') {
    const l = box.map((x) => (lower(x) === 'auto' ? 'auto' : lpSum(x)));
    if (l.length !== 4 || l.includes(null)) return null;
    const from = (x) => (x === 'auto' ? [0, 0, true] : [-x[0], 100 - x[1], true]), side = (x) => (x === 'auto' ? [0, 0, true] : x);
    const sides = name === 'rect' ? [side(l[0]), from(l[1]), from(l[2]), side(l[3])] : [l[1], [-(l[0][0] + l[2][0]), 100 - l[0][1] - l[2][1], true], [-(l[1][0] + l[3][0]), 100 - l[1][1] - l[3][1], true], l[0]];
    const t = sides.map(lpSumSaid), n = t[3] !== t[1] ? 4 : t[2] !== t[0] ? 3 : t[1] !== t[0] ? 2 : 1;
    out = `inset(${t.slice(0, n).join(' ')}${round})`;
  } else if (name === 'circle' || name === 'ellipse' || name === 'ray') {
    const at = inner.findIndex((x) => lower(x) === 'at');
    const head = (at < 0 ? inner : inner.slice(0, at)).map((x) => { const q = lpSum(x); return q !== null && name !== 'ray' && q[1] === 0 && q[0] < 0 ? '0px' : q !== null && /^calc\(/i.test(x) ? lpSumSaid(q) : x; });
    let place = '';
    if (at >= 0) { const xy = readPosition(inner.slice(at + 1)); if (xy === null) return null; const a = xy.map((t) => axisPart(cssParts(t) ?? [])).map((t) => { const q = t === null ? null : lpSum(t); return q === null ? t : lpSumSaid(q); }); if (a.includes(null)) return null; place = ` at ${a.join(' ')}`; }
    out = `${name}(${head.join(' ')}${place})`.replace('( at', '(at');
  } else if (name === 'shape') {
    out = shapeFnComputed(inner);
    if (out === null) return null;
  } else if (name === 'path' && k === 'shape-outside') {
    // (Each step from the corner of the box, as for `d`.)
    const g = layersOf(inner), last = g?.at(-1);
    if (!last || last.length !== 1 || !/^["']/.test(last[0])) return null;
    const steps = pathSteps(unquoted(last[0]));
    if (steps.length === 0) return null;
    out = `path(${g.length === 2 ? `${g[0].join(' ')}, ` : ''}"${pathText(absolutePath(steps))}")`;
  } else return null;
  return p.length === 2 ? (i === 0 ? `${out} ${p[1]}` : `${out} ${p[0]}`) : out;
}
/** A colour [r, g, b, a] (0 to 1) as `rgb()` or `rgba()`. */
function rgbText([r, g, b, a]) { const x = [r, g, b].map((v) => Math.min(255, Math.round(Math.max(0, Math.min(1, v)) * 255))); return a >= 1 ? `rgb(${x.join(', ')})` : `rgba(${x.join(', ')}, ${+Math.max(0, a).toFixed(3)})`; }
/** Shadows as computed (CSS Backgrounds 3): the colour first, worked out; every length said; `inset` last. */
function shadowPartComputed(el, k, v) {
  const layers = layersOf(cssParts(v) ?? []);
  if (layers === null) return null;
  if (k === 'box-shadow-color') { const said = hCColor(hStyle(el.id, 'color') ?? 'black', 0, 0, 0, 1), cur = said ? said.slice(0, 4) : [0, 0, 0, 1]; return layers.map((l) => { const c = l.length === 1 ? hCColor(l[0], ...cur) : null; return c === null ? l.join(' ') : rgbText(c.slice(0, 4)); }).join(', '); }
  return layers.map((l) => { const w = l.map((p) => (/^[+-]?0*\.?0+$/.test(p) ? '0px' : p)); return k !== 'box-shadow-offset' || w.length < 2 ? w.join(' ') : w[0] === w[1] ? w[0] : l.join(' '); }).join(', ');
}
function shadowComputed(el, v, box) {
  const layers = layersOf(cssParts(v) ?? []);
  if (layers === null) return null;
  const said = hCColor(hStyle(el.id, 'color') ?? 'black', 0, 0, 0, 1), cur = said ? said.slice(0, 4) : [0, 0, 0, 1];
  const out = [];
  for (const l of layers) {
    let color = null, inset = false;
    const sizes = [];
    for (const p of l) {
      if (box && lower(p) === 'inset') { inset = true; continue; }
      const [type, text] = cssPart(p);
      if (type === 'len' || type === 'math' || p === '0') { sizes.push(p === '0' ? '0px' : text); continue; }
      const c = hCColor(p, ...cur);
      if (c === null || color !== null) return null;
      color = /^(?:#[\da-f]+|[a-z]+|(?:rgba?|hsla?|hwb)\(.*\))$/i.test(p) ? rgbText(c) : p;
    }
    const most = box ? 4 : 3;
    if (sizes.length < 2 || sizes.length > most) return null;
    while (sizes.length < most) sizes.push('0px');
    out.push([color ?? rgbText(cur), ...sizes, ...(inset ? ['inset'] : [])].join(' '));
  }
  return out.join(', ');
}
/** The properties that take images (and so gradients). */
const IMAGE_PROPS = new Set(['background-image', 'mask-image', 'mask', 'border-image-source', 'mask-border-source', 'shape-outside', 'list-style-image']);
const GRADIENT_FN = /^(?:repeating-)?(linear|radial|conic)-gradient\(/i;
/** A list of images with their gradients as computed (CSS Images 3 and 4): what is not a gradient stays as it is. */
/** The addresses of a value as computed: quoted, and whole when the page engine leaves them so. */
const addressesComputed = (el, v) => v.replace(/url\(\s*([^"'()\s\\]+)\s*\)/gi, 'url("$1")').replace(/url\("([^"\\]*)"\)/g, (all, u) => { if (u === '' || u[0] === '#' || /^[a-z][a-z\d+.-]*:/i.test(u)) return all; const full = hResolve(u, baseUrl(docState(el))); return full ? `url("${full}")` : all; });
/** Each `image-set()` of a value as computed (also when it came from `var()` or `attr()`): its options written back, the
 * gradients worked out, the resolutions in `dppx`. */
function imageSetsComputed(el, v) {
  const items = layersOf(cssParts(v) ?? []);
  if (items === null) return v;
  const image = (p) => { const [type, text] = cssPart(p); return type === 'url' ? text : type === 'image' ? imageChecked(text) : null; };
  return items.map((it) => it.map((p) => (/^(?:-webkit-)?image-set\(/i.test(p) && p.endsWith(')') ? imageSetChecked(p, image, el) ?? p : GRADIENT_FN.test(p) && p.endsWith(')') ? gradientComputed(el, p) ?? p : p)).join(' ')).join(', ');
}
/** The resolutions of `image-set()` as computed: in `dppx` (CSS Values 4: 96dpi = 2.54dpcm = 1dppx = 1x). */
const imageSetComputed = (el, v) => v.replace(/(\s)([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(x|dppx|dpi|dpcm)(?=[\s,)]|$)/gi, (all, sp, n, u) => {
  const k = { x: 1, dppx: 1, dpi: 1 / 96, dpcm: 2.54 / 96 }[lower(u)];
  return `${sp}${Math.max(0, +(+n * k).toPrecision(6))}dppx`;
});
function imagesComputed(el, v) {
  const items = layersOf(cssParts(v) ?? []);
  if (items === null) return v;
  return items.map((it) => it.map((p) => (GRADIENT_FN.test(p) && p.endsWith(')') ? gradientComputed(el, p) ?? p : p)).join(' ')).join(', ');
}
function gradientComputed(el, f) {
  const m = GRADIENT_FN.exec(f), kind = lower(m[1]), args = layersOf(cssParts(f.slice(m[0].length, -1)) ?? []);
  if (args === null) return null;
  const said = hCColor(hStyle(el.id, 'color') ?? 'black', 0, 0, 0, 1), cur = said ? said.slice(0, 4) : [0, 0, 0, 1];
  const OLD = /^(?:#[\da-f]+|[a-z]+|(?:rgba?|hsla?|hwb)\(.*\))$/i, NOT = /^(?:to|at|from|in|circle|ellipse|closest-side|closest-corner|farthest-side|farthest-corner|left|right|top|bottom|center|x-start|x-end|y-start|y-end|none|shorter|longer|increasing|decreasing|hue)$/i;
  const colorOf_ = (p) => { if (NOT.test(p) || /^[-+.\d]/.test(p)) return null; const c = hCColor(p, ...cur); return c === null ? null : OLD.test(p) ? rgbText(c) : p; };
  const fontPx = () => parseFloat(styleAsNow(el, 'font-size')) || 16;
  const linePx = () => { const h = lower(styleAsNow(el, 'line-height')); return /px$/.test(h) ? parseFloat(h) : /^[\d.]+$/.test(h) ? +h * fontPx() : 1.2 * fontPx(); };
  const deg = (t) => { const x = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(deg|rad|grad|turn)$/i.exec(t); return x === null ? t : `${+(+x[1] * { deg: 1, rad: 180 / Math.PI, grad: 0.9, turn: 360 }[lower(x[2])]).toPrecision(6)}deg`; };
  // (A length as computed: `0` with its unit, em and rem in pixels.)
  const len = (t, positive) => {
    if (t === '0') return '0px';
    let out = t.replace(/([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(r?em|lh)\b/gi, (_, n, u) => `${+(+n * (lower(u) === 'rem' ? 16 : lower(u) === 'lh' ? linePx() : fontPx())).toPrecision(6)}px`);
    if (/^calc\(/i.test(out)) { const q = lpSum(out); if (q !== null) out = lpSumSaid(q); }
    return positive && /^-[\d.]/.test(out) ? '0px' : deg(out);
  };
  // (A position: across, then down, each worked out; the words as percentages.)
  const AXIS = { left: '0%', top: '0%', center: '50%', right: '100%', bottom: '100%' };
  const place = (q) => { const l = q.map((x) => len(x)), t = placeSaid(l); if (t !== null) return t; const xy = readPosition(l); return xy === null ? l.join(' ') : xy.map((x) => AXIS[lower(x)] ?? x).join(' '); };
  let head = null, stops = args;
  if (!args[0].some((p) => colorOf_(p) !== null)) { head = args[0]; stops = args.slice(1); }
  const out = [];
  if (head !== null) {
    const at = head.findIndex((p) => lower(p) === 'at'), into = head.findIndex((p) => lower(p) === 'in');
    const space = into < 0 ? [] : head.slice(into, at > into ? at : undefined);
    const main = head.filter((p, i) => !(into >= 0 && i >= into && (at < into || i < at))), a = main.findIndex((p) => lower(p) === 'at');
    const before = a < 0 ? main : main.slice(0, a), where = a < 0 ? null : place(main.slice(a + 1));
    const words = [];
    if (kind === 'linear') {
      if (before.length && lower(before[0]) === 'to') { const sides = before.slice(1).map(lower); words.push(`to ${[...sides.filter((x) => x === 'left' || x === 'right'), ...sides.filter((x) => x !== 'left' && x !== 'right')].join(' ')}`); } else words.push(...before.map((x) => deg(x)));
    } else if (kind === 'radial') {
      const shape = before.find((p) => /^(?:circle|ellipse)$/i.test(p)), size = before.filter((p) => !/^(?:circle|ellipse)$/i.test(p)), word = size.length === 1 && /^[a-z-]+$/i.test(size[0]) ? lower(size[0]) : null;
      if (word !== null) { if (word !== 'farthest-corner' || (shape && lower(shape) === 'circle')) words.push(...(shape && lower(shape) === 'circle' ? ['circle'] : []), ...(word === 'farthest-corner' ? [] : [word])); } else if (size.length) words.push(...size.map((x) => len(x, true))); else if (shape && lower(shape) === 'circle') words.push('circle');
    } else {
      const from = before.findIndex((p) => lower(p) === 'from');
      if (from >= 0) { const t = deg(before[from + 1] ?? ''); if (!/^[+-]?0(?:\.0*)?deg$/.test(t)) words.push(`from ${t}`); }
    }
    if (where !== null && where !== '50% 50%') words.push(`at ${where}`);
    if (space.length) words.push(space.map(lower).join(' '));
    if (words.length) out.push(words.join(' '));
  }
  // (A colour with two places is two stops.)
  for (const s of stops) { const c = s.map((p) => colorOf_(p)), t = s.map((p, i) => c[i] ?? len(p)), at = c.findIndex((x) => x !== null); if (at >= 0 && t.length === 3) { const rest = t.filter((x, i) => i !== at); out.push(`${t[at]} ${rest[0]}`, `${t[at]} ${rest[1]}`); } else out.push(t.join(' ')); }
  return `${f.slice(0, m[0].length).toLowerCase()}${out.join(', ')})`;
}
/** A position as computed: across, then down, the words as percentages; null = not one. */
function placeSaid(parts) {
  const xy = readPosition(parts);
  if (xy === null) return null;
  const a = xy.map((t) => axisPart(cssParts(t) ?? [])).map((t) => { const q = t === null ? null : lpSum(t); return q === null ? t : lpSumSaid(q); });
  return a.includes(null) ? null : a.join(' ');
}
/** `shape()` as computed (from its written form): the positions after `to` as percentages, the angle of `rotate` in degrees. */
function shapeFnComputed(inner) {
  const g = layersOf(inner);
  if (g === null) return null;
  const head = g[0], fi = head.findIndex((x) => lower(x) === 'from'), start = fi < 0 ? null : placeSaid(head.slice(fi + 1));
  if (start === null) return null;
  const SAID = { left: '0%', top: '0%', 'x-start': '0%', 'y-start': '0%', center: '50%', right: '100%', bottom: '100%', 'x-end': '100%', 'y-end': '100%' };
  const deg = (t) => { const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(deg|rad|grad|turn)$/i.exec(t); return m === null ? t : `${+(+m[1] * { deg: 1, rad: 180 / Math.PI, grad: 0.9, turn: 360 }[lower(m[2])]).toPrecision(6)}deg`; };
  const out = [];
  for (const q of g.slice(1)) {
    const c = lower(q[0]), to = lower(q[1] ?? '') === 'to';
    if (c === 'hline' || c === 'vline') { out.push(to && Object.hasOwn(SAID, lower(q[2] ?? '')) ? `${c} to ${SAID[lower(q[2])]}` : q.join(' ')); continue; }
    if (c === 'close' || q.length < 3) { out.push(q.join(' ')); continue; }
    const stop = q.findIndex((x, i) => i > 1 && /^(?:with|of)$/i.test(x)), endQ = q.slice(2, stop < 0 ? q.length : stop);
    const e = to ? placeSaid(endQ) : endQ.join(' ');
    if (e === null) return null;
    let text = `${c} ${q[1]} ${e}`;
    if (stop >= 0 && lower(q[stop]) === 'with') {
      const cs = q.slice(stop + 1), cut = cs.indexOf('/'), parts = cut < 0 ? [cs] : [cs.slice(0, cut), cs.slice(cut + 1)];
      const t = parts.map((x) => (to && !x.some((y) => lower(y) === 'from') ? placeSaid(x) : x.join(' ')));
      if (t.includes(null)) return null;
      text += ` with ${t.join(' / ')}`;
    } else if (stop >= 0) text += ` ${q.slice(stop).map(deg).join(' ')}`;
    out.push(text);
  }
  return `shape(${fi > 0 ? `${head.slice(0, fi).join(' ')} ` : ''}from ${start}, ${out.join(', ')})`;
}
/** A point of the box (`transform-origin`, `perspective-origin`) as computed: across, then down, words as percentages. null = not such. */
function originComputed(v) {
  const l = lower(asciiTrim(v)).split(/\s+(?![^()]*\))/);
  if (l.length === 4) {
    // (An edge and how far from it, twice: `top 20% left 40%`.)
    const edge = (k, o) => { const m = /^([+-]?(?:\d+\.?\d*|\.\d+))(%|px)$/.exec(o); if (m === null && o !== '0') return null; if (k === 'left' || k === 'top') return o === '0' ? '0px' : o; if (o === '0') return '100%'; return m[2] === '%' ? `${+(100 - +m[1]).toFixed(4)}%` : `calc(100% - ${o})`; };
    const [a, b] = l[0] === 'top' || l[0] === 'bottom' ? [[l[2], l[3]], [l[0], l[1]]] : [[l[0], l[1]], [l[2], l[3]]];
    if (!['left', 'right'].includes(a[0]) || !['top', 'bottom'].includes(b[0])) return null;
    const x = edge(...a), y = edge(...b);
    return x === null || y === null ? null : `${x} ${y}`;
  }
  if (l.length === 0 || l.length > 3 || l[0] === '') return null;
  const up = (t) => t === 'top' || t === 'bottom', side = (t) => t === 'left' || t === 'right';
  const [x, y] = l.length === 1 ? (up(l[0]) ? ['center', l[0]] : [l[0], 'center']) : up(l[0]) || side(l[1]) ? [l[1], l[0]] : [l[0], l[1]];
  const word = (t) => ({ left: '0%', top: '0%', center: '50%', right: '100%', bottom: '100%', 0: '0px' })[t] ?? t;
  if ([x, y].some((t) => /^(?:initial|inherit|unset|revert|revert-layer|revert-rule)$/.test(t))) return null;
  return [word(x), word(y), ...(l.length === 3 ? [word(l[2])] : [])].join(' ');
}
/** The same point in pixels of a box `w` × `h`; the third part only when it is not 0. null = it cannot be worked out. */
function originPx(v, w, h) {
  const c = originComputed(v);
  if (c === null) return null;
  const l = c.split(/\s+(?![^()]*\))/);
  const one = (t, size) => {
    const inner = /^calc\(.*\)$/i.test(t) ? t.slice(5, -1) : t;
    let sum = 0, sign = 1, any = false;
    for (const term of inner.split(/\s+/)) {
      if (term === '+') sign = 1; else if (term === '-') sign = -1;
      else { const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)(%|px)?$/i.exec(term); if (m === null || (m[2] === undefined && +m[1] !== 0)) return null; sum += sign * (m[2] === '%' ? (+m[1] * size) / 100 : +m[1]); sign = 1; any = true; }
    }
    return any ? sum : null;
  };
  const px = (n) => `${+(Math.round(n * 10000) / 10000).toFixed(4) || 0}px`;
  const x = one(l[0], w), y = one(l[1], h), z = l.length === 3 ? one(l[2], 0) : 0;
  return x === null || y === null || z === null ? null : `${px(x)} ${px(y)}${z !== 0 ? ` ${px(z)}` : ''}`;
}

/** `background-position-x` / `-y` as computed: in each layer the words as percentages, `right 10px` as `calc(100% - 10px)`. */
function axisComputed(v) {
  const out = [];
  for (const layer of v.split(',')) {
    const l = lower(asciiTrim(layer)).split(/\s+/), far = { left: 0, top: 0, center: 50, right: 100, bottom: 100 };
    if (l.length === 1) out.push(Object.hasOwn(far, l[0]) ? `${far[l[0]]}%` : l[0]);
    else if (l.length === 2 && Object.hasOwn(far, l[0]) && l[0] !== 'center') {
      const m = /^([+-]?(?:\d+\.?\d*|\.\d+))(%|px)$/.exec(l[1]);
      if (m === null) return null;
      if (far[l[0]] === 0) out.push(l[1]);
      else out.push(m[2] === '%' ? `${+(100 - +m[1]).toFixed(4)}%` : `calc(100% - ${l[1]})`);
    } else return null;
  }
  return out.join(', ');
}
