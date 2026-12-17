// Trusted Types (W3C): a site may ask that HTML, programs and the addresses of programs reach the page only through its
// own functions (`trustedTypes.createPolicy`), so that a text from outside never becomes code by mistake. The CSP
// directives are `require-trusted-types-for` and `trusted-types` (62-politica.js). The places that take such texts are
// wrapped (`installTrust`) only when a document asks for it: other pages pay nothing.

const trustedClass = (name) => {
  const C = { [name]: class { constructor() { illegal(); } toString() { return trustedText(this, name); } toJSON() { return trustedText(this, name); } } }[name];
  oDefine(C.prototype.toString, 'name', { value: 'toString', configurable: true });
  return idl(C);
};
const trustedText = (o, name) => { const s = S(o); if (s.trusted !== name) throw new TypeError('Illegal invocation'); return s.data; };
const TRUSTED = { TrustedHTML: trustedClass('TrustedHTML'), TrustedScript: trustedClass('TrustedScript'), TrustedScriptURL: trustedClass('TrustedScriptURL') };
const makeTrusted = (name, data) => brand(oCreate(TRUSTED[name].prototype), { trusted: name, data });
const MAKES = { TrustedHTML: 'createHTML', TrustedScript: 'createScript', TrustedScriptURL: 'createScriptURL' };

class TrustedTypePolicy { constructor() { illegal(); } get name() { return S(this).name; } }
for (const type in MAKES) {
  const k = MAKES[type];
  oDefine(TrustedTypePolicy.prototype, k, { value: { [k](input, ...more) { if (arguments.length < 1) few(1, arguments.length); const t = str(input), v = policyValue(S(this), type, t, more, true); return makeTrusted(type, v === null || v === undefined ? '' : v); } }[k], writable: true, configurable: true });
}
idl(TrustedTypePolicy);
/** "Get Trusted Type policy value"; null = the function gave nothing (or is not there). */
function policyValue(s, type, input, more, must) {
  const f = s.options[MAKES[type]];
  if (f === undefined) { if (must) throw new TypeError(`The policy '${s.name}' has no ${MAKES[type]}`); return null; }
  const v = rApply(f, undefined, [input, ...more]);
  return v === null || v === undefined ? null : type === 'TrustedScriptURL' ? usv(v) : str(v);
}

/** The places in elements: [interface, namespace, tag, attribute (null, or the namespace of it), type, name of the place]. */
const XLINK_NS = 'http://www.w3.org/1999/xlink';
const handlerAttr = (ns, local, n) => (n.startsWith('on') && (isHandlerName.has(n.slice(2)) || n === 'onfullscreenchange' || n === 'onfullscreenerror') ? ns === HTML || ns === SVG || ns === MATHML : ns === SVG && TIMED.has(local) && ['onbegin', 'onend', 'onrepeat'].includes(n));
/** The beginning of a text, as reports show it. */
const clipped = (t) => t.slice(0, /[\ud800-\udbff]/.test(t[39] ?? '') ? 41 : 40);
/** "Get Trusted Type data for attribute": [type, name of the place], or null. */
function attrPlace(ns, local, attr, attrNs) {
  if (attrNs === null && handlerAttr(ns, local, attr)) return ['TrustedScript', `Element ${attr}`];
  if (ns === HTML) {
    if (attrNs !== null) return null;
    if (local === 'iframe' && attr === 'srcdoc') return ['TrustedHTML', 'HTMLIFrameElement srcdoc'];
    if (local === 'script' && attr === 'src') return ['TrustedScriptURL', 'HTMLScriptElement src'];
  } else if (ns === SVG && local === 'script' && attr === 'href' && (attrNs === null || attrNs === XLINK_NS)) return ['TrustedScriptURL', 'SVGScriptElement href'];
  return null;
}

class TrustedTypePolicyFactory {
  constructor() { illegal(); }
  createPolicy(policyName, policyOptions = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), name = str(policyName), d = dict(policyOptions), options = {};
    for (const k of ['createHTML', 'createScript', 'createScriptURL', 'createParserOptions']) { const f = d[k]; if (f === undefined) continue; if (typeof f !== 'function') throw new TypeError(`'${k}' is not a function`); options[k] = f; }
    if (policyCreationStops(S(document), name, s.names)) throw new TypeError(`The policy of this page (CSP) does not allow the name '${name}'`);
    if (name === 'default' && s.main) throw new TypeError('There is already a default policy');
    const p = brand(oCreate(TrustedTypePolicy.prototype), { name, options });
    if (name === 'default') s.main = p;
    s.names.add(name);
    if (!s.guarded && !S(win).dead) { s.guarded = true; newRealm.guard(win, mayCompile); }
    return p;
  }
  isHTML(value) { if (arguments.length < 1) few(1, arguments.length); S(this); return isTrusted(value, 'TrustedHTML'); }
  isScript(value) { if (arguments.length < 1) few(1, arguments.length); S(this); return isTrusted(value, 'TrustedScript'); }
  isScriptURL(value) { if (arguments.length < 1) few(1, arguments.length); S(this); return isTrusted(value, 'TrustedScriptURL'); }
  get emptyHTML() { return (S(this).noHtml ??= makeTrusted('TrustedHTML', '')); }
  get emptyScript() { return (S(this).noScript ??= makeTrusted('TrustedScript', '')); }
  getAttributeType(tagName, attribute, elementNs = '', attrNs = '') {
    if (arguments.length < 2) few(2, arguments.length);
    S(this);
    const tag = lower(str(tagName)), a = lower(str(attribute)), ns = strOrNull(elementNs) || HTML, an = strOrNull(attrNs) || null;
    return attrPlace(ns, tag, a, an)?.[0] ?? null;
  }
  getPropertyType(tagName, property, elementNs = '') {
    if (arguments.length < 2) few(2, arguments.length);
    S(this);
    const tag = lower(str(tagName)), p = str(property), ns = strOrNull(elementNs) || HTML;
    if (p === 'innerHTML' || p === 'outerHTML') return 'TrustedHTML';
    if (ns !== HTML) return null;
    if (tag === 'iframe' && p === 'srcdoc') return 'TrustedHTML';
    return tag !== 'script' ? null : p === 'src' ? 'TrustedScriptURL' : ['text', 'innerText', 'textContent'].includes(p) ? 'TrustedScript' : null;
  }
  get defaultPolicy() { return S(this).main ?? null; }
}
idl(TrustedTypePolicyFactory);
/** What the default policy says about the HTML being read now (`installTrust`). */
let givenOptions = null;
const isTrusted = (v, type) => branded(v) && S(v).trusted === type;
const trustedTypes = brand(oCreate(TrustedTypePolicyFactory.prototype), { names: new Set(), main: null });
oDefine(win, 'trustedTypes', { ...oGetDesc({ get trustedTypes() { return trustedTypes; } }, 'trustedTypes'), enumerable: true });

// ---- what the policies of a document say

/** "Does sink type require trusted types?" */
const wantsTrust = (d, all = true) => d?.csp !== undefined && d.csp.some((x) => (all || !x.report) && x.dirs['require-trusted-types-for']?.includes("'script'"));
/** "Should sink type mismatch violation be blocked by CSP?" */
function mismatchStops(d, place, source) {
  if (place === 'Function') source = source.replace(/^(?:async )?function\*? anonymous/, '');
  let stop = false;
  for (const x of d.csp) {
    const list = x.dirs['require-trusted-types-for'];
    if (!list?.includes("'script'")) continue;
    violated(d, x, 'require-trusted-types-for', list, 'trusted-types-sink', null, '', `${place}|${clipped(source)}`);
    if (!x.report) stop = true;
  }
  return stop;
}
/** "Should Trusted Type policy creation be blocked by CSP?" */
function policyCreationStops(d, name, names) {
  let stop = false;
  for (const x of d.csp ?? []) {
    const list = x.dirs['trusted-types'];
    if (list === undefined) continue;
    const any = list.filter((w) => lower(w) !== "'none'" || list.length > 1), free = any.some((w) => lower(w) === "'allow-duplicates'");
    if ((any.includes('*') || (any.includes(name) && /^[\w\-#=/@.%]+$/.test(name))) && !(names.has(name) && !free)) continue;
    violated(d, x, 'trusted-types', list, 'trusted-types-policy', null, '', clipped(name));
    if (!x.report) stop = true;
  }
  return stop;
}
/** "Process value with a default policy", in this window; null = nothing came of it. */
const byDefault = (type, text, place) => { const p = S(trustedTypes).main; return p ? policyValue(S(p), type, text, [type, place], false) : null; };
/** "Get Trusted Type compliant string": the text that may go to this place; throws when none may. `d` = the document (state). */
function compliant(type, v, place, d = S(document)) {
  if (isTrusted(v, type)) return S(v).data;
  const t = str(v);
  if (d.view === undefined || d.view === null || S(d.view).dead) d = S(document);
  if (!wantsTrust(d)) return t;
  const w = d.view ?? win, made = S(w).api.byDefault(type, t, place);
  if (made !== null) return made;
  if (mismatchStops(d, place, t)) throw new TypeError(`${place}: this page (CSP) takes only a ${type} here`);
  return t;
}
/** The address of a script to go to: the default policy may change it. null = the page does not go there. */
function trustedGoing(d, u) {
  if (!wantsTrust(d) || !d.view || S(d.view).dead) return u;
  const code = u.slice(11);
  let made;
  try { made = S(d.view).api.byDefault('TrustedScript', code, 'Location href'); } catch { made = null; }
  if (made !== null) { const p = hUrlParse(`javascript:${made}`, null); if (p !== null) return p[HREF]; }
  return mismatchStops(d, 'Location href', code) ? null : u;
}
/** Before `eval` and `new Function`: `body`, `given` = the values that the text was made of. */
function compileTrust(text, kind, body, given) {
  const d = S(document);
  if (!wantsTrust(d)) return;
  // (The texts are read again: an object with a `toString` of its own does not count.)
  const ok = body !== undefined && isTrusted(body, 'TrustedScript') && given.every((g) => isTrusted(g, 'TrustedScript')) && (kind === 'Function' ? text.endsWith(`\n) {\n${S(body).data}\n}`) && text.includes(`(${given.map((g) => S(g).data).join(',')}\n)`) : text === S(body).data);
  if (ok) return;
  let made;
  try { made = compliant('TrustedScript', text, kind, d); } catch { made = null; }
  if (made !== text) throw new EvalError('The policy of this page lets only a TrustedScript become a program');
}

// ---- the places

const docFor = (o) => (branded(o) ? S(o).k === DOCUMENT ? S(o) : S(o).k !== undefined ? (S(o).k === ATTRIBUTE ? S(attrDoc(S(o))) : docState(S(o))) : S(document) : S(document));
let trustReady = false, placesReady = false;
function installTrust() {
  if (trustReady || !placesReady || frame?.worker) return;
  trustReady = true;
  const named = (d, k, f) => { oDefine(f, 'name', { value: d.name, configurable: true }); oDefine(f, 'length', { value: d.length, configurable: true }); return f; };
  /** An attribute of an interface: `look(element)` = [type, place], or null. */
  const setter = (C, k, look, empty = true) => {
    const p = C.prototype, d = oGetDesc(p, k), was = d.set;
    d.set = named(was, k, { set(v) { const l = look(this); rApply(was, this, [l ? compliant(l[0], v === null && empty ? '' : v, l[1], docFor(this)) : v]); } }.set);
    oDefine(p, k, d);
  };
  /** A function, whose argument `i` goes to a place. */
  const method = (o, k, i, type, place) => {
    const d = oGetDesc(o, k), was = d.value;
    d.value = named(was, k, { [k](...a) { if (a.length > i) a[i] = compliant(type, a[i], place, docFor(this)); return rApply(was, this, a); } }[k]);
    oDefine(o, k, d);
  };
  // Places that take HTML: the default policy may give options too (65-curat.js), and the parser reads by them.
  const html = (f, context, v, rest, place, self, runs) => {
    const s = branded(self) ? S(self) : null, d = docFor(self), xml = s !== null && (s.k !== undefined ? !isHtmlDoc(s) : s.sc !== undefined && !hIsHtml(hOwner(s.sc))), o = compliantInput(v, undefined, place, d, { scripts: false, runs, xml });
    if (o.trusted && !xml) givenOptions = o;
    try { return rApply(f, self, rest(o.text)); } finally { givenOptions = null; }
  };
  const htmlSetter = (C, k, place) => {
    const p = C.prototype, d = oGetDesc(p, k), was = d.set;
    d.set = named(was, k, { set(v) { return html(was, null, v === null ? '' : v, (t) => [t], place, this, false); } }.set);
    oDefine(p, k, d);
  };
  const htmlMethod = (o, k, i, place, runs) => {
    const d = oGetDesc(o, k), was = d.value;
    d.value = named(was, k, { [k](...a) { return a.length > i ? html(was, null, a[i], (t) => a.with(i, t), place, this, runs) : rApply(was, this, a); } }[k]);
    oDefine(o, k, d);
  };
  const HTMLS = 'TrustedHTML', isScript = (o) => branded(o) && S(o).k === ELEMENT && S(o).local === 'script' && (S(o).ns === HTML || S(o).ns === SVG);
  htmlSetter(Element, 'innerHTML', 'Element innerHTML');
  htmlSetter(Element, 'outerHTML', 'Element outerHTML');
  htmlMethod(Element.prototype, 'insertAdjacentHTML', 1, 'Element insertAdjacentHTML', false);
  htmlSetter(ShadowRoot, 'innerHTML', 'ShadowRoot innerHTML');
  method(DOMParser.prototype, 'parseFromString', 0, HTMLS, 'DOMParser parseFromString');
  htmlMethod(Range.prototype, 'createContextualFragment', 0, 'Range createContextualFragment', true);
  for (const k of ['write', 'writeln']) {
    const d = oGetDesc(Document.prototype, k), was = d.value;
    // (One text out of all of them; trusted if each of them is.)
    d.value = named(was, k, { [k](...a) { const all = a.every((x) => isTrusted(x, HTMLS)), t = a.map((x) => (isTrusted(x, HTMLS) ? S(x).data : str(x))).join(''); return rApply(was, this, [all ? t : compliant(HTMLS, t, `Document ${k}`, docFor(this))]); } }[k]);
    oDefine(Document.prototype, k, d);
  }
  {
    const d = oGetDesc(Document.prototype, 'execCommand'), was = d.value;
    d.value = named(was, 'execCommand', { execCommand(name, ui = false, value = '') { if (arguments.length < 1) few(1, arguments.length); const n = str(name), v = lower(n) === 'inserthtml' ? compliant(HTMLS, value, 'Document execCommand', docFor(this)) : value; return rApply(was, this, [n, ui, v]); } }.execCommand);
    oDefine(Document.prototype, 'execCommand', d);
  }
  setter(G.HTMLIFrameElement, 'srcdoc', () => [HTMLS, 'HTMLIFrameElement srcdoc'], false);
  // A script: its text and its address. What these setters write is remembered as trusted ("script text").
  const text = (k, place, d) => {
    const was = d.set;
    d.set = named(was, k, { set(v) { if (!isScript(this)) { rApply(was, this, [v]); return; } const s = S(this), t = compliant('TrustedScript', v === null && k !== 'text' ? '' : v, place, docState(s)); s.trustedText = t; rApply(was, this, [t]); } }.set);
    oDefine(G.HTMLScriptElement.prototype, k, d);
  };
  // (Through the setters of Node and HTMLElement the text is as any other.)
  text('text', 'HTMLScriptElement text', oGetDesc(G.HTMLScriptElement.prototype, 'text'));
  text('innerText', 'HTMLScriptElement innerText', oGetDesc(HTMLElement.prototype, 'innerText'));
  text('textContent', 'HTMLScriptElement textContent', oGetDesc(Node.prototype, 'textContent'));
  setter(G.HTMLScriptElement, 'src', () => ['TrustedScriptURL', 'HTMLScriptElement src'], false);
  // Attributes, by name or as objects.
  const before = (el, local, ns, v) => { const l = attrPlace(el.ns, el.local, local, ns); return l === null ? v : compliant(l[0], v, l[1], docState(el)); };
  {
    const p = Element.prototype, d = oGetDesc(p, 'setAttribute'), was = d.value;
    d.value = named(was, 'setAttribute', { setAttribute(name, value) { if (arguments.length < 2) few(2, arguments.length); const s = E(this), n = str(name), k = s.ns === HTML && isHtmlDoc(s) ? lower(n) : n; if (!validAttrName(n)) fail('InvalidCharacterError', `'${n}' is not a valid attribute name`); rApply(was, this, [n, before(s, k, null, value)]); } }.setAttribute);
    oDefine(p, 'setAttribute', d);
    const e = oGetDesc(p, 'setAttributeNS'), old = e.value;
    e.value = named(old, 'setAttributeNS', { setAttributeNS(ns, name, value) { if (arguments.length < 3) few(3, arguments.length); const s = E(this), n = str(name), [x, , local] = extract(nsArg(ns), n, false); rApply(old, this, [x, n, before(s, local, x, value)]); } }.setAttributeNS);
    oDefine(p, 'setAttributeNS', e);
  }
  const node = (C, k) => {
    const d = oGetDesc(C.prototype, k), was = d.value;
    d.value = named(was, k, { [k](attr) {
      const el = branded(this) ? S(this).k === ELEMENT ? S(this) : S(this).el : null;
      if (el && branded(attr) && S(attr).k === ATTRIBUTE) {
        const a = S(attr), v = before(el, a.local, a.ns, attrValue(a));
        if (a.el !== null && a.el !== el) fail('InUseAttributeError', 'The attribute is on another element');
        if (a.el === null) a.value = v;
      }
      return rApply(was, this, arguments);
    } }[k]);
    oDefine(C.prototype, k, d);
  };
  node(Element, 'setAttributeNode'); node(Element, 'setAttributeNodeNS'); node(NamedNodeMap, 'setNamedItem'); node(NamedNodeMap, 'setNamedItemNS');
  const value = (C, k) => {
    const d = oGetDesc(C.prototype, k), was = d.set;
    d.set = named(was, k, { set(v) { const a = branded(this) ? S(this) : null; if (a === null || a.k !== ATTRIBUTE || a.el === null) { rApply(was, this, [v]); return; } const { el } = a, t = before(el, a.local, a.ns, v === null && k !== 'value' ? '' : v); rApply(was, this, [t]); } }.set);
    oDefine(C.prototype, k, d);
  };
  value(Attr, 'value'); value(Node, 'nodeValue'); value(Node, 'textContent');
  const A_ = win.SVGAnimatedString;
  if (A_ && oGetDesc(A_.prototype, 'baseVal')?.set) {
    const d = oGetDesc(A_.prototype, 'baseVal'), was = d.set;
    d.set = named(was, 'baseVal', { set(v) { const el = branded(this) ? S(this).e : null; rApply(was, this, [el && el.ns === SVG && el.local === 'script' ? compliant('TrustedScriptURL', v, 'SVGScriptElement href', docState(el)) : v]); } }.set);
    oDefine(A_.prototype, 'baseVal', d);
  }
}
/** A document of this page wants trusted texts. */
function trustWanted() {
  if (!X.trusting) { X.trusting = true; for (const w of X.windows) if (!S(w).dead) S(w).api.installTrust(); } else installTrust();
}
/** The text of a script that is about to run: what others than the parser and the trusted setters have put in it is looked at; null = it does not run. */
function scriptText(s, d, text) {
  if (!wantsTrust(d) || s.trustedText === text) return text;
  try { return (s.trustedText = compliant('TrustedScript', text, s.ns === SVG ? 'SVGScriptElement text' : 'HTMLScriptElement text', d)); } catch (x) { void x; return null; }
}
