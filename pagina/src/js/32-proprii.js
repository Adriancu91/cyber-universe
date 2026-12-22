// Custom elements (HTML 4.13): definitions, the queues of reactions, ElementInternals, form-associated elements.

const construction = X.construction, { faces } = X;
/** The insides of a registry: names and classes → definitions, promises of `whenDefined`, documents with elements of it (only of a
 *  scoped one: the one of the window is for everything there). */
const registryState = (scoped) => ({ registry: true, scoped, names: new Map(), classes: new Map(), waiting: new Map(), docs: scoped ? new Set() : null, defining: false, win });
/** The registry of this window. */
const globalRegistry = registryState(false);
const RESERVED = new Set(['annotation-xml', 'color-profile', 'font-face', 'font-face-src', 'font-face-uri', 'font-face-format', 'font-face-name', 'missing-glyph']);
const validCustomName = (n) => /^[a-z][^\t\n\f\r \0/>A-Z]*$/.test(n) && n.includes('-') && !RESERVED.has(n);
class CustomElementRegistry {
  constructor() { const r = registryState(true); r.self = this; brand(this, r); }
  define(name, constructor, options) {
    if (arguments.length < 2) few(2, arguments.length);
    const r = registryIn(this);
    installReactions();
    inScope(defineElement, r, name, constructor, options);
  }
  get(name) { if (arguments.length < 1) few(1, arguments.length); return registryIn(this).names.get(str(name))?.C; }
  getName(C) { if (arguments.length < 1) few(1, arguments.length); const r = registryIn(this); if (typeof C !== 'function') throw new TypeError('Not a constructor'); return r.classes.get(C)?.name ?? null; }
  whenDefined(name) {
    if (arguments.length < 1) few(1, arguments.length);
    const r = registryIn(this), n = str(name);
    if (!validCustomName(n)) return Promise.reject(new DOMException(`Failed to execute 'whenDefined' on 'CustomElementRegistry': "${n}" is not a valid custom element name`, 'SyntaxError'));
    if (r.names.has(n)) return Promise.resolve(r.names.get(n).C);
    if (!r.waiting.has(n)) r.waiting.set(n, Promise.withResolvers());
    return r.waiting.get(n).promise;
  }
  upgrade(root) { if (arguments.length < 1) few(1, arguments.length); const r = registryIn(this), s = nodeArg(root); inScope(() => { for (const id of customIn(s.id)) if (registryOf(S(wrap(id))) === r) upgradeIfDefined(id); }); }
  /** Gives this registry to the nodes below `root` that have none. */
  initialize(root) {
    if (arguments.length < 1) few(1, arguments.length);
    const r = registryIn(this), s = nodeArg(root);
    if (!r.scoped && (s.k === DOCUMENT || globalOf(docState(s)) !== r)) fail('NotSupportedError', 'The registry of a window is only for its own document');
    useScoped();
    if (s.k === DOCUMENT || s.host) { if (registryOf(s) === null) giveRegistry(s, r); }
    if (s.k === ELEMENT && registryOf(s) === null) giveRegistry(s, r);
    for (const id of hElements(s.id)) { const e = S(wrap(id)); if (registryOf(e) === null) giveRegistry(e, r); }
    inScope(() => { for (const id of customIn(s.id)) upgradeIfDefined(id); });
  }
}
/** The state of a registry. */
const registryIn = (o) => { const s = S(o); if (!s.registry) illegal(); return s; };
/** The registry of the window that shows a document (state), or null. */
const globalOf = (d) => { const v = d.view; return v ? S(v).registry : d.oldRegistry ?? null; };
/**
 * The registry of a document, shadow root or element (states), or null. Kept in `s.reg` only when it is not the one that all of the
 * document use; `s.regKept` = no registry on purpose, also in other documents (`customelementregistry` in the page).
 */
function registryOf(s) {
  if (s.reg !== undefined) return s.reg;
  return globalOf(s.k === DOCUMENT ? s : docState(s));
}
/** Sets the registry (state or null) of a node (state). */
function giveRegistry(s, r, kept = false) {
  s.reg = !kept && s.k !== DOCUMENT && r === globalOf(docState(s)) ? undefined : r;
  s.regKept = kept;
  if (r?.scoped && (s.k === DOCUMENT || connected(s))) r.docs.add(s.k === DOCUMENT ? s : docState(s));
}
/** From now on nodes may have registries of their own; the parser tells about every node it makes. */
function useScoped() { if (!X.scopedUsed) { X.scopedUsed = X.customElementsUsed = X.hiddenIs = true; hWatch(3); } }
/** `customElementRegistry` in the options of `createElement`, `attachShadow`, `importNode`: undefined = not given. */
function registryOption(options, d) {
  const v = typeof options === 'object' && options !== null ? options.customElementRegistry : undefined;
  if (v === undefined) return undefined;
  if (v === null) { useScoped(); return null; }
  if (!branded(v) || !S(v).registry) throw new TypeError('not a CustomElementRegistry');
  const r = S(v);
  if (!r.scoped && registryOf(d) !== r) fail('NotSupportedError', 'The registry of another window');
  if (r.scoped) useScoped();
  return r;
}
/** New nodes of a parser, all below `f`, meant for the inside of `context` (states). `marks` = the text may have `customelementregistry`. */
function parsedRegistries(f, context, marks) {
  const r = registryOf(context), own = globalOf(docState(f));
  if (r === own && !marks) return;
  if (marks) useScoped();
  for (const id of hElements(f.id)) {
    const p = hParent(id), above = p === f.id ? r : registryOf(S(wrap(p)));
    parsedRegistry(S(wrap(id)), above);
  }
}
function parsedRegistry(s, above) {
  if (s.ns === HTML && hAttr(s.id, 'customelementregistry') !== null) giveRegistry(s, null, true);
  else if (above !== globalOf(docState(s))) { giveRegistry(s, above); if (above?.scoped) upgradeIfDefined(s.id); }
}
/** DOM "adopt": what has the registry of the old window (`g0`, or null) gets that of the new one; an element without one, what
 *  its parent has now. */
function adoptRegistries(node, doc, g0) {
  const g = globalOf(S(wrap(doc))), was = (s) => (s.reg === undefined ? g0 : s.reg);
  const walk = (s, above) => {
    const before = was(s);
    if ((s.host || s.k === ELEMENT) && !before?.scoped && !(before === null && s.regKept)) s.reg = before !== null || s.host || above === g ? undefined : null;
    const mine = registryOf(s), next = s.k === FRAGMENT && !s.host ? g : mine !== null && !mine.scoped ? mine : null;
    if (s.shadow) walk(S(s.shadow), g);
    for (const c of hChildren(s.id)) if (hKind(c) === ELEMENT) walk(S(wrap(c)), next);
  };
  walk(node, g);
}
/** The registry of a copy of `s` made for the document `d` (state). */
function cloneRegistry(s, d, fallback) {
  let r = registryOf(s);
  if (r === null && s.regKept) return null;
  r ??= fallback;
  return r !== null && !r.scoped ? globalOf(d) : r;
}
/** Elements whose text says that they have another registry than what is around them. */
function registryMarks(id, outer) {
  const out = [];
  if (!X.scopedUsed) return out;
  const look = (x, above) => {
    const s = S(wrap(x)), r = registryOf(s);
    if (s.ns === HTML && r !== above && (r === null || r.scoped) && hAttr(x, 'customelementregistry') === null) out.push(x);
    inside(x, r);
    if (s.shadow) inside(S(s.shadow).id, registryOf(S(s.shadow)));
  };
  const inside = (x, r) => {
    for (const c of hChildren(x)) if (hKind(c) === ELEMENT) look(c, r);
    const t = hKind(x) === ELEMENT ? hContent(x) : null;
    if (t !== null) inside(t, globalOf(S(wrap(hOwner(t)))));
  };
  const s = S(wrap(id)), around = (n) => registryOf(n.k === ELEMENT || n.k === DOCUMENT || n.host ? n : docState(n));
  if (outer && s.k === ELEMENT) { const p = hParent(id); look(id, around(p === null ? docState(s) : S(wrap(p)))); } else inside(id, around(s));
  return out;
}
/** Runs `f` (which writes a tree as text) with these marks. */
function markedText(id, outer, f) {
  const l = registryMarks(id, outer);
  if (l.length === 0) return f();
  hMarked(...l);
  try { return f(); } finally { hMarked(); }
}
function defineElement(r, name, constructor, options) {
  const n = str(name);
  if (typeof constructor !== 'function') throw new TypeError('Not a constructor');
  const ext = dict(options).extends, from = ext === undefined ? undefined : str(ext);
  // Asks only whether `new` works: nothing of the class runs.
  try { new (new Proxy(constructor, { construct: () => ({}) }))(); } catch { throw new TypeError('Not a constructor'); }
  if (!validCustomName(n)) fail('SyntaxError', `"${n}" is not a valid custom element name`);
  if (r.names.has(n)) fail('NotSupportedError', `the name "${n}" has already been used with this registry`);
  if (r.classes.has(constructor)) fail('NotSupportedError', 'The class is already used');
  let local = n;
  if (from !== undefined) {
    if (r.scoped) fail('NotSupportedError', 'Only the registry of the window can extend built-in elements');
    if (validCustomName(from) || elementClass(HTML, from) === HTMLUnknownElement) fail('NotSupportedError', `'${from}' cannot be extended`);
    local = from;
  }
  if (r.defining) fail('NotSupportedError', 'Another definition is being made');
  r.defining = true;
  const callbacks = {}, list = (v) => { if (v === undefined) return []; if ((typeof v !== 'object' && typeof v !== 'function') || v === null || typeof v[Symbol.iterator] !== 'function') throw new TypeError('Not a sequence'); return Array.from(v, str); };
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
  } finally { r.defining = false; }
  const def = { name: n, local, C: constructor, callbacks, observed, face: face && local === n, noInternals: off.includes('internals'), noShadow: off.includes('shadow'), registry: r };
  r.names.set(n, def);
  r.classes.set(constructor, def);
  if (!X.customElementsUsed) { X.customElementsUsed = true; if (!X.observing) hWatch(X.scopedUsed ? 3 : 1); }
  if (!r.scoped && document) hCustomName(S(document).id, n);
  if (!r.scoped) { if (document) for (const id of customIn(S(document).id)) upgradeIfDefined(id, def); } else for (const d of r.docs) if (d.view === null || !S(d.view).dead) for (const id of customIn(d.id)) upgradeIfDefined(id, def);
  const w = r.waiting.get(n);
  if (w) { r.waiting.delete(n); w.resolve(constructor); }
}
idl(CustomElementRegistry);
/** The definition for an element with these names in the registry `r` (state or null). */
const definitionFor = (r, ns, local, is) => {
  if (ns !== HTML || !X.customElementsUsed || r === null) return null;
  const own = r.names.get(local);
  if (own && own.local === local) return own;
  const d = is === null || is === undefined ? null : r.names.get(is);
  return d && d.local === local ? d : null;
};
/** A new element (state) that is known not to be ready yet. */
function plainElement(doc, ns, prefix, local, is) {
  const s = S(wrapNew(hCreate(doc, ELEMENT, ns ?? '', prefix ?? '', local), ns, prefix, local));
  if (is !== null && is !== undefined) { s.is = is; X.hiddenIs = true; if (s.ns === HTML) hMarks(s.id, 'waits'); }
  if ((local === 'input' || local === 'select' || local === 'textarea') && s.ns === HTML) fieldMade(s);
  return s;
}
/** Element made by `createElement` (`sync`), the parser's fragments or a clone. */
function createElementIn(doc, ns, prefix, local, is, sync, reg) {
  // (Without a definition and without other registries there is nothing to look for.)
  if (!X.customElementsUsed) return createWith(null, null, doc, ns, prefix, local, is, sync);
  if (reg === undefined) reg = registryOf(S(wrap(doc)));
  const def = definitionFor(reg, ns, local, is), s = createWith(def, reg, doc, ns, prefix, local, is, sync);
  if (X.scopedUsed && !(def && sync)) giveRegistry(s, reg);
  return s;
}
function createWith(def, reg, doc, ns, prefix, local, is, sync) {
  if (!def) { const s = plainElement(doc, ns, prefix, local, is); if (sync && local === 'script' && ns === HTML) s.forceAsync = true; return s; }
  if (!sync) { const s = plainElement(doc, ns, prefix, local, is); enqueueReaction(s, { upgrade: def }); return s; }
  if (def.name !== local) { const s = plainElement(doc, ns, prefix, local, is); upgrade(s, def); return s; }
  const before = activeRegistry.get(def.C);
  activeRegistry.set(def.C, reg);
  try {
    const el = new def.C();
    if (!branded(el)) throw new TypeError('The constructor did not make an HTML element');
    const s = S(el);
    if (s.k !== ELEMENT || s.ns !== HTML) throw new TypeError('The constructor did not make an HTML element');
    if (hAttrs(s.id).length || hFirst(s.id) !== null || hParent(s.id) !== null || hOwner(s.id) !== doc || s.local !== local) fail('NotSupportedError', 'The new element is not empty');
    if (prefix) S(wrap(s.id)).prefix = prefix;
    if (X.scopedUsed && registryOf(s) !== reg) giveRegistry(s, reg);
    return s;
  } catch (x) {
    reportException(x, homeOf(def.C));
    const s = plainElement(doc, ns, prefix, local, null);
    oSetProto(s.self, HTMLUnknownElement.prototype);
    s.failed = true;
    if (X.scopedUsed) giveRegistry(s, reg);
    return s;
  } finally { if (before === undefined) activeRegistry.delete(def.C); else activeRegistry.set(def.C, before); }
}
/** The classes whose constructors run now for the DOM, and the registry they run for. */
const activeRegistry = (X.activeRegistry ??= new Map());
/** `new X()` and `super()` in a custom element's constructor. */
function constructCustom(target) {
  const reg = activeRegistry.get(target) ?? globalRegistry, def = reg.classes.get(target);
  if (!def || target === HTMLElement) illegal();
  // An element with a name of its own extends HTMLElement itself, one that extends a built-in element extends its class.
  const base = baseClass(target);
  if (base !== null && base !== (def.local === def.name ? HTMLElement : elementClass(HTML, def.local))) illegal();
  const proto = target.prototype, good = (typeof proto === 'object' && proto !== null) || typeof proto === 'function' ? proto : S(homeOf(target)).api.elementClass(HTML, def.local).prototype;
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
  if (reg.scoped) s.reg = reg;
  markCustom(s);
  return el;
}
/** The class of the browser that a class extends; null = one of another window. */
function baseClass(target) {
  for (let p = oGetProto(target); typeof p === 'function' && p !== null; p = oGetProto(p)) if (p === HTMLElement || builtinClasses.has(p)) return p;
  return null;
}
const oGetProto = Object.getPrototypeOf;
const builtinClasses = new Set(Object.values(htmlClasses).filter((C) => C !== HTMLElement));
/** The parser has stopped at an element that a class is defined for (`x`: made, not in the tree yet, or, the second time, just put there):
 *  "create an element for the token". false = it is none of these. */
function parserMakes(x) {
  if (!X.customElementsUsed || x.ns !== HTML) return false;
  if (x.parserMade) { x.parserMade = false; docState(x).madeNow = undefined; return true; }
  const doc = docState(x), is = hAttr(x.id, 'is'), def = hParent(x.id) === null && !x.custom && !X.scopedUsed ? definitionFor(globalOf(doc), HTML, x.local, is) : null;
  if (def === null) return x.local !== 'script';
  const a = hAttrs(x.id);
  for (let i = 0; i < a.length; i += 4) hRemoveAttr(x.id, a[i] ?? '', a[i + 2]);
  // (While the parser makes it, nothing may be written into the page.)
  doc.makes = (doc.makes ?? 0) + 1;
  let s = x;
  try {
    if (def.name === x.local) s = createWith(def, def.registry, doc.id, HTML, null, x.local, null, true); else { x.is = is; X.hiddenIs = true; upgrade(x, def); }
    // (Nobody else holds it until it is in the tree.)
    doc.madeNow = s.self;
    if (s !== x) { hMadeCustom(doc.id, x.id, s.id); hNowLoose(x.id); }
    inScope(() => { for (let i = 0; i < a.length; i += 4) changeAttr(s, a[i], a[i + 1], a[i + 2], a[i + 3]); });
  } finally { doc.makes--; }
  s.parserMade = true;
  return true;
}
function upgradeIfDefined(id, only) {
  const [ns, , local] = hName(id);
  if (ns !== HTML) return;
  const w = wrappers[id], is = hAttr(id, 'is') ?? (w ? S(w).is ?? null : null);
  const reg = w && X.scopedUsed ? registryOf(S(w)) : registryOf(S(wrap(hOwner(id)))), def = definitionFor(reg, ns, local, is);
  if (!def || (only && def !== only)) return;
  const s = S(wrap(id));
  if (!s.custom && !s.failed) enqueueReaction(s, { upgrade: def, parser: X.parserMakes });
}
function upgrade(s, def, parser = false) {
  if (s.custom || s.failed) return;
  s.custom = def;
  const a = hAttrs(s.id), waiting = [];
  for (let i = 0; i < a.length; i += 4) if (def.observed.includes(a[i + 2]) && def.callbacks.attributeChangedCallback) waiting.push({ name: 'attributeChangedCallback', args: [a[i + 2], null, a[i + 3], a[i]] });
  if (connected(s) && def.callbacks.connectedCallback) waiting.push({ name: 'connectedCallback', args: [] });
  (s.reactions ??= []).push(...waiting);
  const step = { s, def, used: false };
  construction.push(step);
  s.constructing = true;
  const before = activeRegistry.get(def.C);
  activeRegistry.set(def.C, registryOf(s));
  try {
    if (def.noShadow && s.shadow) fail('NotSupportedError', 'The element has a shadow root');
    // (While the parser makes it, nothing may be written into the page.)
    const d = parser ? docState(s) : null;
    if (d) d.makes = (d.makes ?? 0) + 1;
    let r;
    try { r = new def.C(); } finally { if (d) d.makes--; }
    if (r !== s.self) throw new TypeError('The constructor returned another object');
  } catch (x) { s.custom = null; s.failed = true; s.reactions = []; reportException(x, homeOf(def.C)); return; } finally { construction.pop(); s.constructing = false; if (before === undefined) activeRegistry.delete(def.C); else activeRegistry.set(def.C, before); }
  markCustom(s);
  // (Lists of fields may have looked before it was one.)
  if (def.face) { X.version++; watchFace(s); updateFace(s); }
  // Elements upgraded outside a reaction (createElement with `is`) have nobody to run these.
  if (!s.reacting) { const top = X.reactions[X.reactions.length - 1]; if (top) top.push(s); else runReactions([s]); }
}
/** What selectors need to know about a custom element. */
function markCustom(s) {
  const words = ['defined'];
  if (s.custom.face) { const off = !!s.faceOff; words.push(off ? 'disabled' : 'enabled'); if (!off) words.push(s.flags?.length ? 'invalid' : 'valid'); }
  if (s.states) for (const x of s.states) words.push(`state:${encodeURIComponent(x)}`);
  words.push(...openWords(s));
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
        if (r.upgrade) upgrade(s, r.upgrade, r.parser);
        else { const f = s.custom?.callbacks[r.name]; if (f) { try { rApply(f, s.self, r.args); } catch (x) { reportException(x, homeOf(f)); } } }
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
    if (s?.reg?.scoped) s.reg.docs.add(docState(s));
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
      if (!shadowInclusive(s.id).includes(S(anchor).id)) fail('NotFoundError', 'The element is not inside this one');
    }
    s.flags = on; s.flagsText = on.length ? text.replace(/\r\n?/g, '\n') : '';
    markCustom(s);
    if (X.validTold) tellAround(s);
  }
  get willValidate() { return willValidate(insideOf(this)); }
  get validity() { const s = insideOf(this); return (s.validity ??= brand(oCreate(ValidityState.prototype), { el: s })); }
  get validationMessage() { return insideOf(this).flagsText ?? ''; }
  checkValidity() { return checkField(insideOf(this)); }
  reportValidity() { const s = insideOf(this), ok = checkField(s); if (!ok) focusElement(s); return ok; }
  get labels() { const s = insideOf(this); return (s.labels ??= liveList(() => hByTag(hOwner(s.id), 'label').filter((l) => wrap(l).control === s.self))); }
}
idl(ElementInternals);
function attachInternals(s) {
  if (s.is !== undefined && s.is !== null) fail('NotSupportedError', 'Not for customized built-in elements');
  const def = registryOf(s)?.names.get(s.local);
  if (!def) fail('NotSupportedError', 'Only for custom elements');
  if (def.noInternals) fail('NotSupportedError', 'The class does not want it');
  if (s.internals) fail('NotSupportedError', 'It was already attached');
  if (!s.custom) fail('NotSupportedError', 'The element is not a custom element yet');
  return (s.internals = brand(oCreate(ElementInternals.prototype), { el: s, aria: {} }));
}
/** The same names as of the attributes are the defaults of a custom element, without attributes. */
function ariaInside() {
    for (const [p] of ARIA) newRealm.mix(ElementInternals.prototype, { get [p]() { return S(this).aria[p] ?? null; }, set [p](v) { S(this).aria[p] = strOrNull(v); } });
    for (const [p, attr, many] of ARIA_LINKS) newRealm.mix(ElementInternals.prototype, {
      get [p]() { const s = S(this), l = s.refs?.get(attr); return l === undefined ? null : many ? sameList(s, attr, l) : l; },
      set [p](v) {
        const s = S(this);
        if (v === null || v === undefined) { s.refs?.delete(attr); return; }
        if (!many && (!branded(v) || S(v).k !== ELEMENT)) throw new TypeError('not an Element');
        (s.refs ??= new Map()).set(attr, many ? elementsGiven(v) : v);
      },
    });
}
