// Custom elements (HTML 4.13): definitions, the queues of reactions, ElementInternals, form-associated elements.

const customNames = new Map(), customClasses = new Map(), customWaiting = new Map(), construction = X.construction, { faces } = X;
const RESERVED = new Set(['annotation-xml', 'color-profile', 'font-face', 'font-face-src', 'font-face-uri', 'font-face-format', 'font-face-name', 'missing-glyph']);
const validCustomName = (n) => /^[a-z][^\t\n\f\r \0/>A-Z]*$/.test(n) && n.includes('-') && !RESERVED.has(n);
let defining = false;
class CustomElementRegistry {
  constructor() { illegal(); }
  define(name, constructor, options) {
    if (arguments.length < 2) few(2, arguments.length);
    S(this);
    installReactions();
    inScope(defineElement, name, constructor, options);
  }
  get(name) { if (arguments.length < 1) few(1, arguments.length); S(this); return customNames.get(str(name))?.C; }
  getName(C) { if (arguments.length < 1) few(1, arguments.length); S(this); if (typeof C !== 'function') throw new TypeError('Not a constructor'); return customClasses.get(C)?.name ?? null; }
  whenDefined(name) {
    if (arguments.length < 1) few(1, arguments.length);
    const n = str(name);
    if (!validCustomName(n)) return Promise.reject(new DOMException('Bad name', 'SyntaxError'));
    if (customNames.has(n)) return Promise.resolve(customNames.get(n).C);
    if (!customWaiting.has(n)) customWaiting.set(n, Promise.withResolvers());
    return customWaiting.get(n).promise;
  }
  upgrade(root) { if (arguments.length < 1) few(1, arguments.length); S(this); for (const id of customIn(nodeArg(root).id)) upgradeIfDefined(id); }
}
function defineElement(name, constructor, options) {
  const n = str(name);
  if (typeof constructor !== 'function') throw new TypeError('Not a constructor');
  const ext = dict(options).extends, from = ext === undefined ? undefined : str(ext);
  // Asks only whether `new` works: nothing of the class runs.
  try { new (new Proxy(constructor, { construct: () => ({}) }))(); } catch { throw new TypeError('Not a constructor'); }
  if (!validCustomName(n)) fail('SyntaxError', `'${n}' is not a valid custom element name`);
  if (customNames.has(n)) fail('NotSupportedError', 'The name is already used');
  if (customClasses.has(constructor)) fail('NotSupportedError', 'The class is already used');
  let local = n;
  if (from !== undefined) {
    if (validCustomName(from) || elementClass(HTML, from) === HTMLUnknownElement) fail('NotSupportedError', `'${from}' cannot be extended`);
    local = from;
  }
  if (defining) fail('NotSupportedError', 'Another definition is being made');
  defining = true;
  const callbacks = {}, list = (v) => (v === undefined ? [] : Array.from(v, str));
  let observed = [], off = [], face = false;
  try {
    const proto = constructor.prototype;
    if (typeof proto !== 'object' && typeof proto !== 'function' || proto === null) throw new TypeError('The prototype is not an object');
    const take = (k) => { const f = proto[k]; if (f !== undefined && typeof f !== 'function') throw new TypeError(`${k} is not a function`); callbacks[k] = f; };
    ['connectedCallback', 'disconnectedCallback', 'connectedMoveCallback', 'adoptedCallback', 'attributeChangedCallback'].forEach(take);
    if (callbacks.attributeChangedCallback) observed = list(constructor.observedAttributes);
    off = list(constructor.disabledFeatures);
    face = !!constructor.formAssociated;
    if (face) ['formAssociatedCallback', 'formResetCallback', 'formDisabledCallback', 'formStateRestoreCallback'].forEach(take);
  } finally { defining = false; }
  const def = { name: n, local, C: constructor, callbacks, observed, face: face && local === n, noInternals: off.includes('internals'), noShadow: off.includes('shadow') };
  customNames.set(n, def);
  customClasses.set(constructor, def);
  if (!X.customElementsUsed) { X.customElementsUsed = true; if (!X.observing) hWatch(1); }
  if (document) for (const id of customIn(S(document).id)) upgradeIfDefined(id, def);
  const w = customWaiting.get(n);
  if (w) { customWaiting.delete(n); w.resolve(constructor); }
}
idl(CustomElementRegistry);
const definitionFor = (doc, ns, local, is) => {
  if (ns !== HTML || !X.customElementsUsed) return null;
  const v = S(wrap(doc)).view, names = v && S(v).customNames;
  if (!names) return null;
  const own = names.get(local);
  if (own && own.local === local) return own;
  const d = is === null || is === undefined ? null : names.get(is);
  return d && d.local === local ? d : null;
};
/** A new element (state) that is known not to be ready yet. */
function plainElement(doc, ns, prefix, local, is) {
  const s = S(wrapNew(hCreate(doc, ELEMENT, ns ?? '', prefix ?? '', local), ns, prefix, local));
  if (is !== null && is !== undefined) { s.is = is; X.hiddenIs = true; }
  return s;
}
/** Element made by `createElement` (`sync`), the parser's fragments or a clone. */
function createElementIn(doc, ns, prefix, local, is, sync) {
  const def = definitionFor(doc, ns, local, is);
  if (!def) { const s = plainElement(doc, ns, prefix, local, is); if (sync && local === 'script' && ns === HTML) s.forceAsync = true; return s; }
  if (!sync) { const s = plainElement(doc, ns, prefix, local, is); enqueueReaction(s, { upgrade: def }); return s; }
  if (def.name !== local) { const s = plainElement(doc, ns, prefix, local, is); upgrade(s, def); return s; }
  try {
    const el = new def.C();
    if (!branded(el)) throw new TypeError('The constructor did not make an HTML element');
    const s = S(el);
    if (s.k !== ELEMENT || s.ns !== HTML) throw new TypeError('The constructor did not make an HTML element');
    if (hAttrs(s.id).length || hFirst(s.id) !== null || hParent(s.id) !== null || hOwner(s.id) !== doc || s.local !== local) fail('NotSupportedError', 'The new element is not empty');
    if (prefix) S(wrap(s.id)).prefix = prefix;
    return s;
  } catch (x) {
    reportException(x);
    const s = plainElement(doc, ns, prefix, local, null);
    oSetProto(s.self, HTMLUnknownElement.prototype);
    s.failed = true;
    return s;
  }
}
/** `new X()` and `super()` in a custom element's constructor. */
function constructCustom(target) {
  const def = customClasses.get(target);
  if (!def || target === HTMLElement) illegal();
  if (def.local === def.name ? !(isOwnClass(target)) : false) illegal();
  const proto = target.prototype, good = (typeof proto === 'object' && proto !== null) || typeof proto === 'function' ? proto : elementClass(HTML, def.local).prototype;
  const top = construction[construction.length - 1];
  if (top && top.def === def) {
    if (top.used) throw new TypeError('The element was already constructed');
    top.used = true;
    oSetProto(top.s.self, good);
    return top.s.self;
  }
  const id = hCreate(S(document).id, ELEMENT, HTML, '', def.local);
  const s = { k: ELEMENT, ns: HTML, prefix: null, local: def.local, custom: def };
  if (def.local !== def.name) { s.is = def.name; X.hiddenIs = true; }
  const el = adoptWrapper(id, oCreate(good), s);
  markCustom(s);
  return el;
}
/** An autonomous element has to extend HTMLElement itself, not one of its classes. */
function isOwnClass(target) {
  for (let p = oGetProto(target); typeof p === 'function' && p !== null; p = oGetProto(p)) {
    if (p === HTMLElement) return true;
    if (builtinClasses.has(p)) return false;
  }
  return true;
}
const oGetProto = Object.getPrototypeOf;
const builtinClasses = new Set(Object.values(htmlClasses).filter((C) => C !== HTMLElement));
function upgradeIfDefined(id, only) {
  const [ns, , local] = hName(id);
  if (ns !== HTML) return;
  const w = wrappers[id], is = hAttr(id, 'is') ?? (w ? S(w).is ?? null : null);
  const def = definitionFor(hOwner(id), ns, local, is);
  if (!def || (only && def !== only)) return;
  const s = S(wrap(id));
  if (!s.custom && !s.failed) enqueueReaction(s, { upgrade: def });
}
function upgrade(s, def) {
  if (s.custom || s.failed) return;
  s.custom = def;
  const a = hAttrs(s.id), waiting = [];
  for (let i = 0; i < a.length; i += 4) if (def.observed.includes(a[i + 2]) && def.callbacks.attributeChangedCallback) waiting.push({ name: 'attributeChangedCallback', args: [a[i + 2], null, a[i + 3], a[i]] });
  if (connected(s) && def.callbacks.connectedCallback) waiting.push({ name: 'connectedCallback', args: [] });
  (s.reactions ??= []).push(...waiting);
  const step = { s, def, used: false };
  construction.push(step);
  s.constructing = true;
  try {
    if (def.noShadow && s.shadow) fail('NotSupportedError', 'The element has a shadow root');
    const r = new def.C();
    if (r !== s.self) throw new TypeError('The constructor returned another object');
  } catch (x) { s.custom = null; s.failed = true; s.reactions = []; reportException(x); return; } finally { construction.pop(); s.constructing = false; }
  markCustom(s);
  if (def.face) { X.facesDirty = true; watchFace(s); updateFace(s); }
  // Elements upgraded outside a reaction (createElement with `is`) have nobody to run these.
  if (!s.reacting) { const top = X.reactions[X.reactions.length - 1]; if (top) top.push(s); else runReactions([s]); }
}
/** What selectors need to know about a custom element. */
function markCustom(s) {
  const words = ['defined'];
  if (s.custom.face) { const off = !!s.faceOff; words.push(off ? 'disabled' : 'enabled'); if (!off) words.push(s.flags?.length ? 'invalid' : 'valid'); }
  if (s.states) for (const x of s.states) words.push(`state:${encodeURIComponent(x)}`);
  hMarks(s.id, words.join(' '));
}

// ---- the reactions: they run when the DOM operation that caused them is over (`ce` in 96-reactii.js)

function enqueueReaction(s, r) {
  (s.reactions ??= []).push(r);
  const l = X.reactions, top = l[l.length - 1];
  if (top) { top.push(s); return; }
  // No operation of a script is under way: they run as soon as the current script ends.
  X.backup.push(s);
  if (X.backup.length === 1) microtask(settleReactions);
}
function callReaction(s, name, args) {
  // While its constructor runs, the element is not a custom one yet.
  if (!s.constructing && s.custom?.callbacks[name]) enqueueReaction(s, { name, args });
}
function runReactions(list) {
  // An element may be in the list more than once; the first time empties its queue.
  for (let i = 0; i < list.length; i++) {
    const s = list[i];
    while (s.reactions?.length) {
      const r = s.reactions.shift(), before = s.reacting;
      s.reacting = true;
      try {
        if (r.upgrade) upgrade(s, r.upgrade);
        else { const f = s.custom?.callbacks[r.name]; if (f) { try { rApply(f, s.self, r.args); } catch (x) { reportException(x); } } }
      } finally { s.reacting = before; }
    }
  }
}
/** A function whose reactions run when it ends. */
const withReactions = (f) => (...a) => (X.customElementsUsed ? inScope(f, ...a) : f(...a));
function inScope(f, ...a) {
  const mine = [];
  X.reactions.push(mine);
  try { return f(...a); } finally { endReactions(mine); }
}
/** After one change of the tree made by a function that is not wrapped (taken by a script before the first definition). */
function settleReactions() {
  if (X.reactions.length > 0 || X.backup.length === 0) return;
  const list = X.backup;
  X.backup = [];
  if (X.facesDirty) updateFaces();
  runReactions(list);
}
function endReactions(mine) {
  if (X.facesDirty) updateFaces();
  X.reactions.pop();
  if (mine.length) runReactions(mine);
}
function reactAttribute(s, ns, local, old, value) {
  if (s.custom.observed.includes(local)) callReaction(s, 'attributeChangedCallback', [local, old, value, ns]);
}
function shadowInclusive(id) {
  const out = [];
  for (const x of inclusiveDescendants(id)) {
    out.push(x);
    const w = wrappers[x], r = w && S(w).shadow;
    if (r) for (const c of hChildren(S(r).id)) if (hKind(c) === ELEMENT) out.push(...shadowInclusive(c));
  }
  return out;
}
/** The same, only those that may be custom elements. */
const customIn = (id) => (X.hiddenIs ? shadowInclusive(id) : hCustom(id));
const aboutForms = (id) => { if (faces.size && !X.facesDirty && (hFirst(id) !== null || ['form', 'fieldset', 'legend'].includes(hName(id)[2]) || hAttr(id, 'id') !== null)) X.facesDirty = true; };
function reactConnected(id) {
  aboutForms(id);
  for (const x of customIn(id)) {
    const w = wrappers[x], s = w && S(w);
    if (!s?.custom) { upgradeIfDefined(x); continue; }
    callReaction(s, 'connectedCallback', []);
    if (s.custom.face) watchFace(s);
  }
}
function reactDisconnected(id) {
  aboutForms(id);
  for (const x of customIn(id)) { const w = wrappers[x], s = w && S(w); if (s?.custom) { callReaction(s, 'disconnectedCallback', []); if (s.custom.face) X.facesDirty = true; } }
}
function reactAdopted(id, old, doc) { const w = wrappers[id]; if (w && S(w).custom) callReaction(S(w), 'adoptedCallback', [wrap(old), wrap(doc)]); }
function reactMoved(id) {
  aboutForms(id);
  for (const x of customIn(id)) {
    const w = wrappers[x], s = w && S(w);
    if (!s?.custom || !connected(s)) continue;
    if (s.custom.callbacks.connectedMoveCallback) callReaction(s, 'connectedMoveCallback', []);
    else { callReaction(s, 'disconnectedCallback', []); callReaction(s, 'connectedCallback', []); }
  }
}

// ---- form-associated custom elements

const isFace = (s) => !!s.custom?.face && !s.constructing;
const isFaceId = (id) => X.customElementsUsed && wrappers[id] !== undefined && isFace(S(wrappers[id]));
/** Disabled by its attribute or by a fieldset around it (not in its first legend). */
function faceDisabled(s) {
  if (hAttr(s.id, 'disabled') !== null) return true;
  for (let c = s.id, p = hParent(c); p !== null && hKind(p) === ELEMENT; c = p, p = hParent(p)) {
    const n = hName(p);
    if (n[0] === HTML && n[2] === 'fieldset' && hAttr(p, 'disabled') !== null && hElements(p).find((x) => hParent(x) === p && hName(x)[2] === 'legend') !== c) return true;
  }
  return false;
}
function watchFace(s) { faces.add(s); X.facesDirty = true; }
function updateFace(s) {
  const f = formOf(s), off = faceDisabled(s);
  if (f !== (s.faceForm ?? null)) { s.faceForm = f; callReaction(s, 'formAssociatedCallback', [f]); }
  if (off !== !!s.faceOff) { s.faceOff = off; callReaction(s, 'formDisabledCallback', [off]); markCustom(s); }
}
function updateFaces() {
  X.facesDirty = false;
  for (const s of [...faces]) { if (!isFace(s)) continue; updateFace(s); if (!connected(s) && !s.faceForm) faces.delete(s); }
}
/** What the element adds to the data of its form. */
function faceEntries(s) {
  const v = s.formValue ?? null, name = hAttr(s.id, 'name') ?? '';
  if (v === null) return [];
  if (Array.isArray(v)) return v;
  return name === '' ? [] : [[usv(name), typeof v === 'string' ? v : entryValue(v)]];
}

class CustomStateSet {
  constructor() { illegal(); }
  get size() { return S(this).set.size; }
  add(v) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); s.set.add(str(v)); tellStates(s); return this; }
  delete(v) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), r = s.set.delete(str(v)); tellStates(s); return r; }
  clear() { const s = S(this); s.set.clear(); tellStates(s); }
  has(v) { if (arguments.length < 1) few(1, arguments.length); return S(this).set.has(str(v)); }
  keys() { return S(this).set.values(); } values() { return S(this).set.values(); } entries() { return S(this).set.entries(); }
  forEach(f, self = undefined) { if (arguments.length < 1) few(1, arguments.length); for (const v of S(this).set) rApply(f, self, [v, v, this]); }
}
oDefine(CustomStateSet.prototype, Symbol.iterator, { value: CustomStateSet.prototype.values, writable: true, configurable: true });
idl(CustomStateSet);
const tellStates = (s) => { if (s.el.custom) markCustom(s.el); };

/** The state of the element behind an ElementInternals; `form` = only for form-associated elements. */
const insideOf = (o, form = true) => { const s = S(o).el; if (form && !s.custom?.face) fail('NotSupportedError', 'The element is not form-associated'); return s; };
class ElementInternals {
  constructor() { illegal(); }
  get shadowRoot() { const s = insideOf(this, false), r = s.shadow; return r && S(r).forInternals !== false ? r : null; }
  get form() { return formOf(insideOf(this)); }
  get states() { const s = insideOf(this, false); if (!s.stateSet) { s.states = new Set(); s.stateSet = brand(oCreate(CustomStateSet.prototype), { set: s.states, el: s }); } return s.stateSet; }
  setFormValue(value, state = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = insideOf(this);
    if (value === null || value === undefined) s.formValue = null;
    else if (branded(value) && S(value).form && S(value).list) s.formValue = S(value).list.map((x) => x.slice());
    else s.formValue = branded(value) && S(value).blob && S(value).name !== undefined ? value : usv(value);
  }
  setValidity(flags = {}, message = undefined, anchor = undefined) {
    const s = insideOf(this), d = dict(flags), on = FLAGS.filter((f) => !!d[f]), text = message === undefined ? '' : str(message);
    if (on.length && text === '') throw new TypeError('A message is needed');
    if (anchor !== undefined) {
      if (!branded(anchor) || S(anchor).k !== ELEMENT || S(anchor).ns !== HTML) throw new TypeError('not an HTMLElement');
      if (anchor === s.self || !shadowInclusive(s.id).includes(S(anchor).id)) fail('NotFoundError', 'The element is not inside this one');
    }
    s.flags = on; s.flagsText = on.length ? text.replace(/\r\n?/g, '\n') : '';
    markCustom(s);
  }
  get willValidate() { return willValidate(insideOf(this)); }
  get validity() { const s = insideOf(this); return (s.validity ??= brand(oCreate(ValidityState.prototype), { el: s })); }
  get validationMessage() { return insideOf(this).flagsText ?? ''; }
  checkValidity() { return checkField(insideOf(this)); }
  reportValidity() { const s = insideOf(this), ok = checkField(s); if (!ok) focusElement(s); return ok; }
  get labels() { const s = insideOf(this); return (s.labels ??= liveList(() => hByTag(hOwner(s.id), 'label').filter((l) => wrap(l).control === s.self))); }
}
idl(ElementInternals);
let ariaInside = false;
function attachInternals(s) {
  if (s.is !== undefined && s.is !== null) fail('NotSupportedError', 'Not for customized built-in elements');
  const def = customNames.get(s.local);
  if (!def) fail('NotSupportedError', 'Only for custom elements');
  if (def.noInternals) fail('NotSupportedError', 'The class does not want it');
  if (s.internals) fail('NotSupportedError', 'It was already attached');
  if (!s.custom) fail('NotSupportedError', 'The element is not a custom element yet');
  if (!ariaInside) {
    // The same names are the defaults of a custom element, without attributes.
    ariaInside = true;
    for (const [p] of ARIA) newRealm.mix(ElementInternals.prototype, { get [p]() { return S(this).aria[p] ?? null; }, set [p](v) { S(this).aria[p] = strOrNull(v); } });
  }
  return (s.internals = brand(oCreate(ElementInternals.prototype), { el: s, aria: {} }));
}
