// HTML that is cleaned while it is read (HTML Standard, "dynamic markup insertion"): `Sanitizer`, `setHTML` and the other ways
// to put HTML in a place (`appendHTML`, `beforeHTML`, `replaceWithHTML` …), all at once or as it comes (`streamHTML` …), and
// what Trusted Types say about their options. The cleaning itself is in curat.rs, inside our own HTML parser.

// ---- the configuration: lists by key (namespace and name); null = there is no such list

const cleanKey = (x) => `${x.namespace ?? ''}\n${x.name}`;
const cleanName = (o, ns) => {
  if ((typeof o !== 'object' && typeof o !== 'function') || o === null) return { name: str(o), namespace: ns };
  const n = o.namespace, { name } = o;
  if (name === undefined) throw new TypeError('A name is missing');
  return { name: str(name), namespace: n === undefined ? ns : n === null || str(n) === '' ? null : str(n) };
};
const isDataName = (a) => a.namespace === null && a.name.startsWith('data-');
const seqArg = (v, f) => { if ((typeof v !== 'object' && typeof v !== 'function') || v === null || v[Symbol.iterator] === undefined) throw new TypeError('not a list'); return Array.from(v, f); };
/** A list as a Map; a name that comes twice makes the configuration wrong (`bad`). */
function cleanList(v, f, bad) {
  const m = new Map();
  for (const x of seqArg(v, f)) { const k = cleanKey(x); if (m.has(k)) bad(); m.set(k, x); }
  return m;
}
const attrName = (a) => cleanName(a, null), elementName = (e) => cleanName(e, HTML);
const targetName = (p) => { if ((typeof p !== 'object' && typeof p !== 'function') || p === null) return { name: str(p), namespace: null }; const t = p.target; if (t === undefined) throw new TypeError('The target is missing'); return { name: str(t), namespace: null }; };
function elementRule(e, bad) {
  const r = elementName(e);
  r.attributes = r.removeAttributes = null;
  if (typeof e === 'object' && e !== null) {
    const { attributes, removeAttributes } = e;
    if (attributes !== undefined) r.attributes = cleanList(attributes, attrName, bad);
    if (removeAttributes !== undefined) r.removeAttributes = cleanList(removeAttributes, attrName, bad);
  }
  if (r.attributes === null && r.removeAttributes === null) r.removeAttributes = new Map();
  return r;
}
const KEEP_WHOLE = new Set([`${HTML}\nhtml`, `${SVG}\nsvg`, `${MATHML}\nmath`]);
const CLEAN_LISTS = { elements: null, removeElements: elementName, replaceWithChildrenElements: elementName, processingInstructions: targetName, removeProcessingInstructions: targetName, attributes: attrName, removeAttributes: attrName };
const CLEAN_KEYS = [...Object.keys(CLEAN_LISTS), 'comments', 'dataAttributes', 'javascriptURLs'];
/** "Canonicalize the configuration", then "is it valid": the rules of a Sanitizer. `all` = what is not said is allowed. */
function cleanConfig(d, all) {
  const c = {}, bad = () => { throw new TypeError('The configuration of the Sanitizer contradicts itself'); };
  for (const k in CLEAN_LISTS) { const v = d[k]; c[k] = v === undefined ? null : cleanList(v, CLEAN_LISTS[k] ?? ((e) => elementRule(e, bad)), bad); }
  for (const k of ['comments', 'dataAttributes', 'javascriptURLs']) { const v = d[k]; c[k] = v === undefined ? undefined : !!v; }
  for (const [a, b] of [['elements', 'removeElements'], ['processingInstructions', 'removeProcessingInstructions'], ['attributes', 'removeAttributes']]) { if (c[a] && c[b]) bad(); if (!c[a]) c[b] ??= new Map(); }
  c.comments ??= all; c.javascriptURLs ??= all;
  if (!all && d.processingInstructions === undefined && d.removeProcessingInstructions === undefined) { c.processingInstructions = new Map(); c.removeProcessingInstructions = null; }
  if (c.attributes) c.dataAttributes ??= all; else if (c.dataAttributes !== undefined) bad();
  const meet = (a, b) => a !== null && b !== null && [...a.keys()].some((k) => b.has(k));
  const named = (l) => c.dataAttributes && l !== null && [...l.values()].some(isDataName);
  if (meet(c.replaceWithChildrenElements, c.elements ?? c.removeElements) || (c.replaceWithChildrenElements && [...c.replaceWithChildrenElements.keys()].some((k) => KEEP_WHOLE.has(k)))) bad();
  if (named(c.attributes)) bad();
  for (const e of c.elements?.values() ?? []) {
    if (c.attributes) { if (meet(c.attributes, e.attributes) || named(e.attributes) || (e.removeAttributes && [...e.removeAttributes.keys()].some((k) => !c.attributes.has(k)))) bad(); }
    else if ((e.attributes && e.removeAttributes) || meet(c.removeAttributes, e.attributes) || meet(c.removeAttributes, e.removeAttributes)) bad();
  }
  return c;
}
const copyRule = (e) => ({ ...e, attributes: e.attributes && new Map(e.attributes), removeAttributes: e.removeAttributes && new Map(e.removeAttributes) });
function copyConfig(c) {
  const n = { ...c, rules: 0 };
  for (const k in CLEAN_LISTS) if (c[k]) n[k] = k === 'elements' ? new Map([...c[k]].map(([x, e]) => [x, copyRule(e)])) : new Map(c[k]);
  return n;
}
// "Built-in safe default configuration"
const CLEAN_DEFAULT = {
  [MATHML]: 'a:href,hreflang,type math merror mfrac mi mmultiscripts mn mo:fence,form,largeop,lspace,maxsize,minsize,movablelimits,rspace,separator,stretchy,symmetric mover:accent mpadded:depth,height,lspace,voffset,width mphantom mprescripts mroot mrow ms mspace:depth,height,width msqrt mstyle msub msubsup msup mtable mtd:columnspan,rowspan mtext mtr munder:accentunder munderover:accent,accentunder semantics',
  [HTML]: 'a:href,hreflang,type abbr address article aside b bdi bdo blockquote:cite body br caption cite code col:span colgroup:span data:value dd del:cite,datetime dfn div dl dt em figcaption figure footer h1 h2 h3 h4 h5 h6 head header hgroup hr html i ins:cite,datetime kbd li:value main mark menu nav ol:reversed,start,type p pre q rp rt ruby s samp search section small span strong sub sup table tbody td:colspan,headers,rowspan tfoot th:abbr,colspan,headers,rowspan,scope thead time:datetime title tr u ul var wbr',
  [SVG]: 'a:href,hreflang,type circle:cx,cy,pathLength,r defs desc ellipse:cx,cy,pathLength,rx,ry foreignObject:height,width,x,y g line:pathLength,x1,x2,y1,y2 marker:markerHeight,markerUnits,markerWidth,orient,preserveAspectRatio,refX,refY,viewBox metadata path:d,pathLength polygon:pathLength,points polyline:pathLength,points rect:height,pathLength,rx,ry,width,x,y svg:height,preserveAspectRatio,viewBox,width,x,y text:dx,dy,lengthAdjust,rotate,textLength,x,y textPath:lengthAdjust,method,path,side,spacing,startOffset,textLength title tspan:dx,dy,lengthAdjust,rotate,textLength,x,y',
};
const CLEAN_ATTRIBUTES = 'alignment-baseline baseline-shift clip-path clip-rule color color-interpolation cursor dir direction display displaystyle dominant-baseline fill fill-opacity fill-rule font-family font-size font-size-adjust font-stretch font-style font-variant font-weight lang letter-spacing marker-end marker-mid marker-start mathbackground mathcolor mathsize opacity paint-order pointer-events scriptlevel shape-rendering stop-color stop-opacity stroke stroke-dasharray stroke-dashoffset stroke-linecap stroke-linejoin stroke-miterlimit stroke-opacity stroke-width text-anchor text-decoration text-overflow text-rendering title transform transform-origin unicode-bidi vector-effect visibility white-space word-spacing writing-mode';
let cleanDefault = null;
const defaultConfig = () => (cleanDefault ??= cleanConfig({
  elements: Object.keys(CLEAN_DEFAULT).flatMap((namespace) => CLEAN_DEFAULT[namespace].split(' ').map((e) => { const [name, l] = e.split(':'); return { name, namespace, attributes: l ? l.split(',') : [] }; })),
  attributes: CLEAN_ATTRIBUTES.split(' '), processingInstructions: [], comments: false, dataAttributes: false, javascriptURLs: false,
}, false));

const take = (l, k) => l !== null && l.delete(k);
const lessOf = (l, other) => { if (l && other) for (const k of [...l.keys()]) if (other.has(k)) l.delete(k); };
const sameKeys = (a, b) => (a === null || b === null ? a === b : a.size === b.size && [...a.keys()].every((k) => b.has(k)));
/** The changes of a configuration; each answers if something has changed. */
const CLEAN_CHANGES = {
  removeElement(c, e) {
    const k = cleanKey(e), changed = take(c.replaceWithChildrenElements, k);
    if (c.elements) return c.elements.delete(k) || changed;
    if (c.removeElements.has(k)) return changed;
    c.removeElements.set(k, e);
    return true;
  },
  replaceElementWithChildren(c, e) {
    const k = cleanKey(e);
    if (KEEP_WHOLE.has(k) || c.replaceWithChildrenElements?.has(k)) return false;
    take(c.removeElements, k); take(c.elements, k);
    (c.replaceWithChildrenElements ??= new Map()).set(k, e);
    return true;
  },
  allowElement(c, e) {
    const k = cleanKey(e);
    if (!c.elements) {
      if (e.attributes || e.removeAttributes?.size) return false;
      const changed = take(c.replaceWithChildrenElements, k);
      return c.removeElements.delete(k) || changed;
    }
    const changed = take(c.replaceWithChildrenElements, k);
    if (c.attributes) {
      lessOf(e.attributes, c.attributes);
      if (c.dataAttributes && e.attributes) for (const [x, a] of [...e.attributes]) if (isDataName(a)) e.attributes.delete(x);
      if (e.removeAttributes) for (const x of [...e.removeAttributes.keys()]) if (!c.attributes.has(x)) e.removeAttributes.delete(x);
    } else {
      if (e.attributes) { lessOf(e.attributes, e.removeAttributes); e.removeAttributes = null; lessOf(e.attributes, c.removeAttributes); }
      lessOf(e.removeAttributes, c.removeAttributes);
    }
    const now = c.elements.get(k);
    if (now && sameKeys(now.attributes, e.attributes) && sameKeys(now.removeAttributes, e.removeAttributes)) return changed;
    c.elements.set(k, e);
    return true;
  },
  allowAttribute(c, a) {
    const k = cleanKey(a);
    if (!c.attributes) return c.removeAttributes.delete(k);
    if ((c.dataAttributes && isDataName(a)) || c.attributes.has(k)) return false;
    for (const e of c.elements?.values() ?? []) take(e.attributes, k);
    c.attributes.set(k, a);
    return true;
  },
  removeAttribute(c, a) {
    const k = cleanKey(a);
    if (!c.attributes && c.removeAttributes.has(k)) return false;
    let changed = c.attributes ? c.attributes.delete(k) : true;
    for (const e of c.elements?.values() ?? []) { if (take(e.attributes, k)) changed = true; take(e.removeAttributes, k); }
    if (!c.attributes) c.removeAttributes.set(k, a);
    return changed;
  },
  allowProcessingInstruction(c, p) { const k = cleanKey(p); if (!c.processingInstructions) return c.removeProcessingInstructions.delete(k); if (c.processingInstructions.has(k)) return false; c.processingInstructions.set(k, p); return true; },
  removeProcessingInstruction(c, p) { const k = cleanKey(p); if (c.processingInstructions) return c.processingInstructions.delete(k); if (c.removeProcessingInstructions.has(k)) return false; c.removeProcessingInstructions.set(k, p); return true; },
  setComments(c, v) { if (c.comments === v) return false; c.comments = v; return true; },
  setJavascriptURLs(c, v) { if (c.javascriptURLs === v) return false; c.javascriptURLs = v; return true; },
  setDataAttributes(c, v) {
    if (!c.attributes || c.dataAttributes === v) return false;
    if (v) for (const l of [c.attributes, ...[...(c.elements?.values() ?? [])].map((e) => e.attributes)]) if (l) for (const [k, a] of [...l]) if (isDataName(a)) l.delete(k);
    c.dataAttributes = v;
    return true;
  },
  /** What could run a script goes ("built-in safe baseline configuration", and every `on…` attribute). */
  removeUnsafe(c) {
    let changed = false;
    for (const [namespace, names] of [[HTML, 'base embed frame iframe object script'], [SVG, 'script use']]) for (const name of names.split(' ')) if (CLEAN_CHANGES.removeElement(c, { name, namespace })) changed = true;
    for (const n of [...isHandlerName, 'fullscreenchange', 'fullscreenerror', 'begin', 'end', 'repeat']) if (CLEAN_CHANGES.removeAttribute(c, { name: `on${n}`, namespace: null })) changed = true;
    return CLEAN_CHANGES.setJavascriptURLs(c, false) || changed;
  },
};
const sortedNames = (l) => [...l.values()].sort((a, b) => ((a.namespace ?? '') !== (b.namespace ?? '') ? ((a.namespace ?? '') < (b.namespace ?? '') ? -1 : 1) : a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
const shownNames = (l) => sortedNames(l).map(({ name, namespace }) => ({ name, namespace }));
/** The configuration as scripts see it. */
function shownConfig(c) {
  const d = {};
  if (c.elements) d.elements = sortedNames(c.elements).map((e) => { const o = { name: e.name, namespace: e.namespace }; if (e.attributes) o.attributes = shownNames(e.attributes); if (e.removeAttributes) o.removeAttributes = shownNames(e.removeAttributes); return o; });
  for (const k of ['removeElements', 'replaceWithChildrenElements', 'attributes', 'removeAttributes']) if (c[k]) d[k] = shownNames(c[k]);
  for (const k of ['processingInstructions', 'removeProcessingInstructions']) if (c[k]) d[k] = sortedNames(c[k]).map(({ name }) => ({ target: name }));
  d.comments = c.comments;
  if (c.dataAttributes !== undefined) d.dataAttributes = c.dataAttributes;
  d.javascriptURLs = c.javascriptURLs;
  return d;
}
/** The number under which the parser knows these rules (it keeps the last ones used). */
function rulesOf(c) {
  if (c === null) return 0;
  if (c.rules && hCleanRules(c.rules)) return c.rules;
  const words = [`${c.comments ? 'c' : ''}${c.dataAttributes ? 'd' : ''}${c.javascriptURLs ? 'j' : ''}`];
  const add = (l) => { if (l === null) { words.push('-'); return; } words.push(`${l.size}`); for (const x of l.values()) words.push(x.namespace ?? '', x.name); };
  if (c.elements) { words.push(`${c.elements.size}`); for (const e of c.elements.values()) { words.push(e.namespace ?? '', e.name); add(e.attributes); add(e.removeAttributes); } } else words.push('-');
  for (const l of [c.removeElements, c.replaceWithChildrenElements, c.attributes, c.removeAttributes, c.processingInstructions, c.removeProcessingInstructions]) add(l);
  return (c.rules = hCleanRules(words.map((w) => w.replaceAll('\0', '\ufffd')).join('\0')));
}

const isSanitizer = (v) => branded(v) && S(v).clean !== undefined;
class Sanitizer {
  constructor(configuration = 'default') {
    const v = configuration;
    if (typeof v === 'string' || (typeof v !== 'object' && typeof v !== 'function')) { if (str(v) !== 'default') throw new TypeError(`'${str(v)}' is not a configuration`); brand(this, { clean: copyConfig(defaultConfig()) }); } else brand(this, { clean: cleanConfig(dict(v), true) });
  }
  get() { return shownConfig(cleanOf(this)); }
}
const cleanOf = (o) => { const c = S(o).clean; if (c === undefined) throw new TypeError('Illegal invocation'); return c; };
for (const [k, read] of Object.entries({
  allowElement: (e) => elementRule(e, () => {}), removeElement: elementName, replaceElementWithChildren: elementName, allowProcessingInstruction: targetName, removeProcessingInstruction: targetName,
  allowAttribute: attrName, removeAttribute: attrName, setComments: (v) => !!v, setDataAttributes: (v) => !!v, setJavascriptURLs: (v) => !!v, removeUnsafe: null,
})) {
  const f = read === null ? { [k]() { const c = cleanOf(this); c.rules = 0; return CLEAN_CHANGES[k](c); } }[k] : { [k](value) { const c = cleanOf(this); if (arguments.length < 1) few(1, arguments.length); const v = read(value); c.rules = 0; return CLEAN_CHANGES[k](c, v); } }[k];
  oDefine(Sanitizer.prototype, k, { value: f, writable: true, configurable: true });
}
idl(Sanitizer);

// ---- the options of these functions

/** { c: the rules, or null; runScripts; empty: nothing was asked }, from a `SetHTMLOptions` / `SetHTMLUnsafeOptions`. A wrong configuration shows
 *  only when `c` is read. */
function cleanOptions(options, safe, scripts = !safe) {
  const d = dict(options), runScripts = scripts && !!d.runScripts, v = d.sanitizer;
  let read = () => null, empty = true;
  if (v !== undefined) {
    empty = false;
    if (isSanitizer(v)) read = () => S(v).clean;
    else if (typeof v !== 'object' && typeof v !== 'function') { if (str(v) !== 'default') throw new TypeError(`'${str(v)}' is not a configuration`); read = defaultConfig; } else {
      const x = {};
      for (const k of CLEAN_KEYS) { const w = dict(v)[k]; if (w !== undefined) { x[k] = w; } }
      empty = oKeys(x).length === 0;
      read = () => cleanConfig(x, !safe);
    }
  }
  let c;
  return { get c() { return c !== undefined ? c : (c = !safe ? read() : v === undefined ? (cleanSafe ??= safeConfig(defaultConfig())) : safeConfig(read())); }, runScripts, empty };
}
const oKeys = Object.keys;
let cleanSafe = null;
const safeConfig = (c) => { c = copyConfig(c); CLEAN_CHANGES.removeUnsafe(c); return c; };

class TrustedHTMLParserOptions { constructor() { illegal(); } }
idl(TrustedHTMLParserOptions);
const isParserOptions = (v) => branded(v) && S(v).parserOptions !== undefined;
/** What `createParserOptions` of the policy `s` makes of these options; null = it has none. */
function policyOptions(s, o, more, must) {
  const f = s.options.createParserOptions;
  if (f === undefined) return null;
  const given = { runScripts: o.runScripts };
  if (o.c !== null) given.sanitizer = brand(oCreate(Sanitizer.prototype), { clean: copyConfig(o.c) });
  const v = rApply(f, undefined, [given, ...more]);
  if (!must && (v === null || v === undefined)) return undefined;
  if ((typeof v !== 'object' && typeof v !== 'function') || v === null) throw new TypeError(`createParserOptions of the policy '${s.name}' gave no options`);
  const made = cleanOptions(v, false);
  return { ...made, c: made.c && copyConfig(made.c) };
}
oDefine(TrustedTypePolicy.prototype, 'createParserOptions', { value: { createParserOptions(options = {}, ...more) {
  const s = S(this), o = cleanOptions(options, false);
  if (s.options.createParserOptions === undefined) throw new TypeError(`The policy '${s.name}' has no createParserOptions`);
  return brand(oCreate(TrustedHTMLParserOptions.prototype), { parserOptions: policyOptions(s, o, more, true) });
} }.createParserOptions, writable: true, configurable: true, enumerable: true });
oDefine(TrustedTypePolicy.prototype.createParserOptions, 'length', { value: 0, configurable: true });

const optionsByDefault = (o, place) => { const p = S(trustedTypes).main; return p ? policyOptions(S(p), o, ['TrustedHTMLParserOptions', place], false) : null; };
/** "Get trusted type compliant input": the text (`html` = undefined: it comes later) and the options that may go to this place. `kind` = what the caller
 *  can say: `scripts` (it has `runScripts`), `runs` (its scripts run if nobody says otherwise), `xml` (the text is XML). */
function compliantInput(html, options, place, d, { scripts = true, runs = false, xml = false, stream = false } = {}) {
  const text = () => (stream ? '' : isTrusted(html, 'TrustedHTML') ? S(html).data : str(html));
  if (isParserOptions(options)) return { ...S(options).parserOptions, trusted: true, text: text() };
  const o = cleanOptions(options, false, scripts);
  if (runs) o.runScripts = true;
  if (d.view === undefined || d.view === null || S(d.view).dead) d = S(document);
  if (!wantsTrust(d)) { o.text = text(); return o; }
  if (!xml) {
    const made = S(d.view ?? win).api.optionsByDefault(o, place);
    if (made) { if (!scripts && !runs && place === 'Document parseHTMLUnsafe') made.runScripts = false; return { ...made, trusted: true, text: text() }; }
    if ((stream || made === undefined || !o.empty || (o.runScripts && !runs)) && mismatchStops(d, place, '')) throw new TypeError(`${place}: this page (CSP) takes only TrustedHTMLParserOptions here`);
  }
  o.text = stream ? '' : compliant('TrustedHTML', html, place, d);
  return o;
}

// ---- the places

/** An element in a fragment that goes to `target` becomes a custom one, with the names known there. */
function upgradeHere(id, target) {
  const s = S(wrap(id));
  if (s.ns !== HTML || s.custom || s.failed || scriptless(target)) return;
  const def = definitionFor(registryOf(s) ?? registryOf(target), s.ns, s.local, hAttr(id, 'is'));
  if (def) enqueueReaction(s, { upgrade: def });
}

const isScriptState = (s) => s.k === ELEMENT && s.local === 'script' && (s.ns === HTML || s.ns === SVG);
const isRootElement = (s) => s.k === ELEMENT && s.ns === HTML && s.local === 'html';
/** No script runs in the document of `s`: what is in `<noscript>` counts. */
const scriptless = (s) => { const d = docState(s); return d.view === null || d.view === undefined || !allows(d, 'allow-scripts'); };
/** Reads HTML by these options for a place in `context` (element); the result is a fragment (state). `target` = where it will be. */
function cleanFragment(context, target, o, declare = true) {
  if (!X.autoSeen && o.text.includes('autofocus')) X.autoSeen = true;
  charge(o.text.length >> 4);
  const [f, plain, dead] = hCleanParse(context.id, o.text, rulesOf(o.c), scriptless(target));
  X.version++;
  const s = parsedFragment(f, target, o.text, o.runScripts);
  for (const id of plain) S(wrap(id)).plain = true;
  for (const id of dead) S(wrap(id)).started = true;
  if (declare) declareAll(f);
  return s;
}
/** Where the text goes: [the context element, the parent (states), the child before which it goes (state, or null)]; null = nowhere. */
function htmlPlace(s, where, stream) {
  if (where === 'set' || where === 'append' || where === 'prepend') {
    const context = s.host ? S(s.host) : s, target = s.k === ELEMENT && s.ns === HTML && s.local === 'template' ? S(wrap(hContent(s.id))) : s;
    if (where !== 'set' && isRootElement(s)) fail('HierarchyRequestError', 'The root element has only a head and a body');
    const first = where === 'prepend' ? hFirst(target.id) : null;
    return [context, target, first === null ? null : S(wrap(first))];
  }
  const p = hParent(s.id);
  if (p === null) { if (stream) fail('HierarchyRequestError', 'The node has no parent'); return null; }
  const parent = S(wrap(p)), host = parent.host ? S(parent.host) : parent.k === FRAGMENT ? hHostOf(p) : null;
  const context = parent.k === ELEMENT ? parent : host === null ? null : typeof host === 'number' ? S(wrap(host)) : host;
  if (context === null || isRootElement(parent) || (parent.k === ELEMENT && parent.ns === HTML && parent.local === 'template')) fail('HierarchyRequestError', 'HTML cannot be put there');
  const next = where === 'before' ? s : hNext(s.id);
  return [context, parent, next === null ? null : typeof next === 'number' ? S(wrap(next)) : next];
}
function placeHtml(s, where, html, options, safe, place) {
  const text = safe ? str(html) : null, o = safe ? cleanOptions(options, true) : compliantInput(html, options, place, docState(s));
  if (safe) o.text = text;
  const at = htmlPlace(s, where, false);
  if (at === null || (safe && isScriptState(at[0]))) return;
  const [context, target, before] = at;
  const f = cleanFragment(context, target, o);
  // (Elements of the page's own kinds are made here, whether the place is in the page or not.)
  if (X.customElementsUsed) for (const id of customIn(f.id)) upgradeHere(id, target);
  if (where === 'set') replaceAll(f, target);
  else if (where === 'replaceWith') replaceChild(target, f, s);
  else preInsert(f, target, before);
}
const capital = (t) => t === '' ? '' : t[0].toUpperCase() + t.slice(1);

// ---- HTML that comes in pieces

/** A stream whose text goes straight into the page. */
function streamHtml(s, where, options, safe, place) {
  const given = safe ? null : compliantInput(undefined, options, place, docState(s), { stream: true });
  const [context, target, before] = htmlPlace(s, where, true);
  if (isScriptState(context)) fail('NotSupportedError', 'Scripts cannot be written like this');
  const o = given ?? cleanOptions(options, true), rules = rulesOf(o.c);
  if (where === 'set') replaceAll(null, target);
  else if (where === 'replaceWith') removeNode(s);
  const id = hCleanOpen(context.id, target.id, before === null ? null : before.id, rules, scriptless(target));
  const st = { id, target, doc: docState(target), run: o.runScripts, busy: false, text: '', ending: false, over: null, half: null, waits: null, later: [], stopped: false };
  const out = oCreate(WritableStream.prototype);
  newWritable(out, {
    write: (chunk) => { let t; try { t = str(chunk); } catch (x) { st.stopped = true; if (!st.busy) stopHtml(st); throw x; } st.text += t; moreHtml(st); if (st.late !== undefined) throw st.late; },
    close: () => { st.ending = true; st.over = deferred(); moreHtml(st); return st.over.promise; },
    abort: () => { st.stopped = true; if (!st.busy) stopHtml(st); },
    mark: 1, size: undefined,
  });
  return out;
}
/** The parser of the stream stops here; what is open ends. */
function stopHtml(st) {
  hCleanDrop(st.id);
  if (st.waits !== null) { X.streamed.delete(st.waits); st.waits.cancelled = true; st.waits = null; }
  halfOf(st, null);
  st.later.length = 0;
}
/** The element whose text has not ended yet: a script does not run, a style does not count. */
function halfOf(st, id) {
  const was = st.half;
  st.half = id === null ? null : S(wrap(id));
  if (st.half !== null) st.half.half = true;
  if (was !== null && was !== st.half) { was.half = false; if (was.local === 'style') elementChildrenChanged(was); }
}
/** Reads what has come, until it ends or a script has to come first. */
function moreHtml(st) {
  if (st.busy || st.waits !== null || st.stopped) return;
  st.busy = true;
  const mine = [];
  X.reactions.push(mine);
  try {
    for (;;) {
      const { text, ending } = st;
      st.text = '';
      if (!X.autoSeen && text.includes('autofocus')) X.autoSeen = true;
      charge(text.length >> 4);
      const r = hCleanMore(st.id, text, ending);
      if (r === null) break;
      const [stop, lost, half, plain, dead, ids] = r;
      X.version++;
      halfOf(st, half);
      for (const id of plain) S(wrap(id)).plain = true;
      for (const id of dead) S(wrap(id)).started = true;
      if (!st.run) for (const id of ids) if (hKind(id) === ELEMENT && hName(id)[2] === 'script') S(wrap(id)).started = true;
      const places = new Set();
      for (let i = 6; i < r.length; i += 2) { if (X.observing) queueRecord('characterData', S(wrap(r[i])), { old: r[i + 1] }); places.add(hParent(r[i])); }
      for (const id of ids) places.add(hParent(id));
      parsed(ids, ending && stop === null);
      for (const p of places) if (p !== null && p !== stop) childrenChanged(S(wrap(p)));
      if (lost) { stopHtml(st); st.stopped = true; fail('HierarchyRequestError', 'The place where the HTML goes is no longer there'); }
      if (stop !== null && contentPatch(S(wrap(stop)))) { if (st.stopped) break; continue; }
      if (stop === null) { if (st.text === '' && st.ending === ending) break; continue; }
      if (st.run) {
        const x = S(wrap(stop));
        // (The callbacks of the elements before it run first.)
        runReactions(mine); mine.length = 0;
        if (streamedScript(st, x) || st.stopped) break;
      }
    }
  } finally {
    st.busy = false;
    endReactions(mine);
    if (st.stopped) stopHtml(st);
  }
  if (st.ending && st.waits === null) {
    st.over?.resolve(undefined);
    // The scripts that wait for the end (`defer`, modules).
    for (const x of st.later.splice(0)) addTimer(() => { x.forceAsync = false; prepareAndRun(x); }, 0, false, []);
  }
}
const prepareAndRun = (x) => { if (prepareScript(x, false) === 'now') startScript(x, false); };
/** A script of the stream has ended. true = the parser waits for it. */
function streamedScript(st, x) {
  if (X.trusting) x.trustedText = childText(x);
  if (docState(x) !== st.doc) { x.started = true; return false; }
  if (x.started) return false;
  const type = lower(hAttr(x.id, 'type') ?? ''), module = type === 'module';
  if (connected(x) && hAttr(x.id, 'async') === null && (module || (scriptSource(x) !== null && hAttr(x.id, 'defer') !== null))) { st.later.push(x); return false; }
  const how = prepareScript(x, true, true);
  if (how === 'now') startScript(x, false);
  if (how !== 'block') return false;
  st.waits = x;
  (X.streamed ??= new Map()).set(x, st);
  return true;
}
/** The script that a stream was waiting for has run, or will not. */
function streamGoesOn(x) {
  const st = X.streamed?.get(x);
  if (st === undefined) return;
  X.streamed.delete(x);
  st.waits = null;
  try { moreHtml(st); } catch (e) { if (st.over) st.over.reject(e); else st.late = e; }
}

// ---- the functions

const CLEAN_PLACES = [['Element', [Element], ['set', 'append', 'prepend']], ['ShadowRoot', [ShadowRoot], ['set', 'append', 'prepend']], ['Node', [Element, CharacterData], ['before', 'after', 'replaceWith']]];
const CLEAN_NAMES = [];
for (const [name, classes, places] of CLEAN_PLACES) {
  for (const where of places) for (const safe of [true, false]) {
    const end = safe ? '' : 'Unsafe', k = `${where}HTML${end}`, stream = `stream${where === 'set' ? '' : capital(where)}HTML${end}`;
    CLEAN_NAMES.push(k, stream);
    const receiver = name === 'ShadowRoot' ? (o) => { const s = N(o); if (!s.host) throw new TypeError('Illegal invocation'); return s; } : name === 'Element' ? E : N;
    const put = { [k](html, options = {}) { const s = receiver(this); if (arguments.length < 1) few(1, arguments.length); placeHtml(s, where, html, options, safe, `${name} ${k}`); } }[k];
    const flow = { [stream](options = {}) { return streamHtml(receiver(this), where, options, safe, `${name} ${stream}`); } }[stream];
    for (const C of classes) for (const [n, f] of [[k, put], [stream, flow]]) oDefine(C.prototype, n, { value: f, writable: true, enumerable: true, configurable: true });
  }
}
for (const safe of [true, false]) {
  const k = `parseHTML${safe ? '' : 'Unsafe'}`;
  oDefine(Document, k, { value: { [k](html, options = {}) {
    if (arguments.length < 1) few(1, arguments.length);
    const o = safe ? cleanOptions(options, true) : compliantInput(html, options, 'Document parseHTMLUnsafe', S(document), { scripts: false });
    if (safe) o.text = str(html);
    charge(o.text.length >> 4);
    const s = S(wrap(newDoc(true)));
    hCleanPage(s.id, o.text, rulesOf(o.c));
    s.url = 'about:blank';
    X.version++;
    markParsed(s.id, true);
    declareAll(s.id);
    return s.self;
  } }[k], writable: true, enumerable: true, configurable: true });
}
