// Style sheets as scripts see them (CSSOM), and the events of images and sheets that the page engine loads.
// What the rules mean belongs to the page engine: after a change made here it gets the whole text of the sheet.

/** Cuts a sheet into its top-level rules: [head, body or null]. */
function cutRules(t) {
  const out = [];
  let i = 0, start = 0, depth = 0, open = -1;
  const skip = (q) => { i++; while (i < t.length && t[i] !== q) i += t[i] === '\\' ? 2 : 1; i++; };
  while (i < t.length) {
    const c = t[i];
    if (c === '/' && t[i + 1] === '*') { const e = t.indexOf('*/', i + 2), end = e < 0 ? t.length : e + 2; if (t.slice(start, i).trim() === '' && depth === 0) start = end; i = end; continue; }
    if (c === '"' || c === "'") { skip(c); continue; }
    if (c === '\\') { i += 2; continue; }
    if (c === '(' || c === '[') depth++;
    else if (c === ')' || c === ']') depth = Math.max(0, depth - 1);
    else if (c === '{') { if (open < 0 && depth === 0) open = i; depth++; } else if (c === '}') {
      depth = Math.max(0, depth - 1);
      // (A `}` that closes nothing starts the text again; one inside brackets of a prelude, `@supports ({})`, does not.)
      if (open >= 0 && depth === 0) { out.push([t.slice(start, open).trim(), t.slice(open + 1, i).trim()]); open = -1; start = i + 1; } else if (open < 0 && depth === 0) start = i + 1;
    } else if (c === ';' && depth === 0) { const h = t.slice(start, i).trim(); if (h) out.push([h, null]); start = i + 1; }
    i++;
  }
  // An open block ends with the text.
  if (open >= 0) out.push([t.slice(start, open).trim(), t.slice(open + 1).trim()]); else if (t.slice(start).trim()) out.push([t.slice(start).trim(), null]);
  return out;
}
const RULE_TYPES = { charset: 2, import: 3, media: 4, 'font-face': 5, page: 6, keyframes: 7, namespace: 10, 'counter-style': 11, supports: 12, 'font-feature-values': 14 };
/** A name of a cascade layer: identifiers joined by `.`, no spaces (CSS Cascade 5, 6.4.2). */
const LAYER_WORD = /^(?:--|-?(?:[a-zA-Z_\u0080-\uffff]|\\[\s\S]))(?:[\w\u0080-\uffff-]|\\[\s\S])*$/;
const layerNameOk = (t) => t.split('.').every((w) => w !== '--' && LAYER_WORD.test(w) && !WIDE.has(lower(w)) && lower(w) !== 'default');
const GROUPS = new Set(['media', 'supports', 'container', 'layer', 'scope', 'starting-style']);
const headRest = (s) => s.head.replace(/^@[\w-]+\s*/, '');
/** Walks rules with the cascade layer each one is in (CSS Cascade 5, 6.4): `visit(rule, layer)` for each rule that is not
 *  `@import`, `@layer` or a group that `deeper(rule)` lets in; `layer` = its full name, '' = none. Gives the strength of a
 *  layer: the order in which layers first appear, the sub-layers of a layer before what it says itself, none = the strongest. */
function inLayers(sheets, visit, deeper) {
  const kids = new Map([['', []]]); let anon = 0;
  const add = (full) => { if (full === '' || kids.has(full)) return; const i = full.lastIndexOf('.'), up = i < 0 ? '' : full.slice(0, i); add(up); kids.get(up).push(full); kids.set(full, []); };
  const sub = (layer, name) => { const full = (layer ? `${layer}.` : '') + (name === '' ? `\u0000${anon++}` : name); add(full); return full; };
  const walk = (rules, layer) => {
    for (const x of rules) {
      if (x.type === 3) { const c = x.self.styleSheet; if (c && !S(c).foreign && deeper(x)) walk(rulesIn(S(c)), x.layer === null || x.layer === undefined ? layer : sub(layer, x.layer)); }
      else if (/^@layer\b/i.test(x.head ?? '')) { if (x.statement) { for (const n of headRest(x).split(',')) sub(layer, n.trim()); } else walk(x.rules, sub(layer, headRest(x).trim())); }
      else if (GROUPS.has(/^@([\w-]+)/.exec(x.head ?? '')?.[1].toLowerCase())) { if (deeper(x)) walk(x.rules, layer); }
      else visit(x, layer);
    }
  };
  for (const s of sheets) walk(s.rules, '');
  const rank = new Map(); let n = 0;
  const order = (full) => { for (const k of kids.get(full)) order(k); if (full !== '') rank.set(full, n++); };
  order('');
  return (layer) => (layer === '' ? Infinity : rank.get(layer) ?? Infinity);
}
/** The prelude of `@supports`, with each `at-rule(@name)` written as a name is (its escapes worked out, then those it needs). */
const supportsHead = (t) => t.replace(/\bat-rule\(\s*@((?:[\w\u0080-\uffff-]|\\[0-9a-f]{1,6}\s?|\\[^\n0-9a-f])+)\s*\)/gi, (_, n) => `at-rule(@${win.CSS.escape(n.replace(/\\([0-9a-f]{1,6})\s?|\\(.)/gi, (_, h, c) => (h ? String.fromCodePoint(Math.min(0x10ffff, parseInt(h, 16) || 0xfffd)) : c)))})`);

/** A rule (or a sheet) is not what was written any more. */
function ruleTouched(s, sheet = s.sheet) { for (let p = s; p; p = p.parent ? S(p.parent) : null) p.own = undefined; sheetChanged(sheet); }
class CSSRule {
  constructor() { illegal(); }
  get type() { return S(this).type; }
  get cssText() { return ruleText(S(this)); }
  set cssText(v) { S(this); }
  get parentRule() { return S(this).parent; }
  get parentStyleSheet() { return S(this).sheet?.self ?? null; }
}
idl(CSSRule, { constants: { STYLE_RULE: 1, CHARSET_RULE: 2, IMPORT_RULE: 3, MEDIA_RULE: 4, FONT_FACE_RULE: 5, PAGE_RULE: 6, KEYFRAMES_RULE: 7, KEYFRAME_RULE: 8, MARGIN_RULE: 9, NAMESPACE_RULE: 10, COUNTER_STYLE_RULE: 11, SUPPORTS_RULE: 12, FONT_FEATURE_VALUES_RULE: 14 } });
class CSSGroupingRule extends CSSRule {
  get cssRules() { return ruleList(S(this)); }
  insertRule(text, index = 0) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); return insertRule(s, str(text), index >>> 0, s.sheet, this); }
  deleteRule(index) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); deleteRule(s, index >>> 0, s.sheet); }
}
idl(CSSGroupingRule);
/** The `style` of a rule. */
class CSSStyleProperties extends CSSStyleDeclaration { constructor() { illegal(); } }
idl(CSSStyleProperties);
/** A script goes over the names of all properties (`for (const k in el.style)`): the standard has them as attributes of the class. Made when the first one asks. */
X.styleNames = () => {
  X.styleNames = null;
  const all = {};
  for (const n of KNOWN_CSS) {
    const camel = n.replace(/^-(?=webkit-)/, '').replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    for (const k of n.startsWith('--') || n.startsWith('-moz') || n.startsWith('-epub') || n.startsWith('-ms') || n.startsWith('-o-') || n.startsWith('-khtml') ? [] : n.startsWith('-webkit-') ? [n, camel, `W${camel.slice(1)}`] : [n, camel])
      all[k] ??= { get() { return styleValue(S(this), n); }, set(v) { setStyle(S(this), n, strNullEmpty(v), ''); }, enumerable: true, configurable: true };
  }
  for (const k of Object.keys(all)) if (Object.hasOwn(CSSStyleDeclaration.prototype, k)) delete all[k];
  Object.defineProperties(CSSStyleDeclaration.prototype, all);
};
class CSSFontFaceDescriptors extends CSSStyleDeclaration { constructor() { illegal(); } }
idl(CSSFontFaceDescriptors);
class CSSPageDescriptors extends CSSStyleDeclaration { constructor() { illegal(); } }
idl(CSSPageDescriptors);
const styled = { get style() { const s = S(this); return (s.styleSelf ??= styleObject(s.decl)); }, set style(v) { this.style.cssText = v; } };
class CSSStyleRule extends CSSGroupingRule {
  get selectorText() { return S(this).head; }
  set selectorText(v) { const s = S(this), t = absolute(s.parent, selectorAs(str(v), hasStyleAbove(s), s.sheet)); if (t !== null && t !== s.head) { s.head = t; ruleTouched(s); } }
}
mixin([CSSStyleRule], styled);
idl(CSSStyleRule);
class CSSConditionRule extends CSSGroupingRule { get conditionText() { return headRest(S(this)); } }
idl(CSSConditionRule);
const grouping = (name, extra = {}, Base = CSSGroupingRule) => { const C = { [name]: class extends Base {} }[name]; mixin([C], extra); return idl(C, { name }); };
const containerParts = (s) => { const t = headRest(s), m = /^(?!not\b|and\b|or\b)(-?-?[a-z_\u0080-\uffff][\w\u0080-\uffff-]*)(?:\s+|$)/i.exec(t); return m === null || t[m[0].length - 1] === '(' ? ['', t] : [m[1], t.slice(m[0].length)]; };
const scopeParts = (s) => { const t = headRest(s), m = /^(?:\(((?:[^()]|\((?:[^()]|\([^()]*\))*\))*)\))?\s*(?:to\s*\(((?:[^()]|\((?:[^()]|\([^()]*\))*\))*)\))?$/i.exec(t); return [m?.[1]?.trim() ?? null, m?.[2]?.trim() ?? null]; };
const ruleClasses = {
  media: grouping('CSSMediaRule', { get media() { const s = S(this); return (s.mediaSelf ??= mediaList(headRest(s), () => { s.head = `@media ${s.mediaSelf.mediaText}`; ruleTouched(s); })); }, set media(v) { this.media.mediaText = v; }, get conditionText() { return this.media.mediaText; }, get matches() { return S(win).api.media(this.media.mediaText); } }, CSSConditionRule),
  supports: grouping('CSSSupportsRule', { get matches() { return supportsText(headRest(S(this))) === true; } }, CSSConditionRule),
  container: grouping('CSSContainerRule', {
    get containerName() { const l = S(this).conditions ?? [containerParts(S(this))]; return l.length === 1 ? l[0][0] : ''; },
    get containerQuery() { const l = S(this).conditions ?? [containerParts(S(this))]; return l.length === 1 ? l[0][1] : ''; },
    get conditions() { const s = S(this); return (s.frozen ??= Object.freeze((s.conditions ?? [containerParts(s)]).map(([name, query]) => ({ name, query })))); },
  }, CSSConditionRule),
  layer: grouping('CSSLayerBlockRule', { get name() { return headRest(S(this)); } }),
  scope: grouping('CSSScopeRule', { get start() { return scopeParts(S(this))[0]; }, get end() { return scopeParts(S(this))[1]; } }),
  'starting-style': grouping('CSSStartingStyleRule'),
};
/** `from`, `to` and percentages, or null. */
function keyTexts(t) {
  const l = t.split(',').map((x) => { const k = lower(x.trim()); if (k === 'from') return '0%'; if (k === 'to') return '100%'; const m = /^(?:(entry|exit|cover|contain|entry-crossing|exit-crossing)\s+)?([+-]?(?:\d+\.?\d*|\.\d+))%$/.exec(k);
    // (A sum that gives a percentage, CSS Animations 2: worked out when the animation is made.)
    const c = m === null ? /^(?:(entry|exit|cover|contain|entry-crossing|exit-crossing)\s+)?(calc\(.*\))$/.exec(k) : null;
    if (c !== null) { const x = mathText(c[2]); return x === null || !x.includes('%') ? null : `${c[1] ? `${c[1]} ` : ''}${x}`; }
    return m === null || (m[1] === undefined && (+m[2] < 0 || +m[2] > 100)) ? null : `${m[1] ? `${m[1]} ` : ''}${+m[2]}%`; });
  return l.includes(null) ? null : l.join(', ');
}
class CSSKeyframeRule extends CSSRule { get keyText() { return S(this).head; } set keyText(v) { const s = S(this), t = keyTexts(str(v)); if (t === null) fail('SyntaxError', 'not a place in an animation'); s.head = t; ruleTouched(s); } }
mixin([CSSKeyframeRule], styled);
idl(CSSKeyframeRule);
const keyframesName = (n) => (/^(?:none|default|initial|inherit|unset|revert|revert-layer|revert-rule)$/i.test(n) || !/^-?-?[a-z_\u0080-\uffff][\w\u0080-\uffff-]*$/i.test(n) ? cssString(n) : n);
class CSSKeyframesRule extends CSSRule {
  get name() { return S(this).name; }
  set name(v) { const s = S(this); s.name = str(v); s.head = `@keyframes ${keyframesName(s.name)}`; ruleTouched(s); }
  get cssRules() { return ruleList(S(this)); }
  get length() { return S(this).rules.length; }
  appendRule(t) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), l = cutRules(str(t)), r = l.length === 1 && l[0][1] !== null ? makeRule(l[0], s.sheet, this, 'keyframes') : null; if (r) { s.rules.push(r); ruleTouched(s); } }
  findRule(k) { if (arguments.length < 1) few(1, arguments.length); const t = keyTexts(str(k)); return S(this).rules.findLast((r) => r.head === t)?.self ?? null; }
  deleteRule(k) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), t = keyTexts(str(k)), i = s.rules.findLastIndex((r) => r.head === t); if (i >= 0) { const [r] = s.rules.splice(i, 1); r.sheet = null; r.parent = null; ruleTouched(s); } }
}
idl(CSSKeyframesRule);
oDefine(CSSKeyframesRule.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
class CSSFontFaceRule extends CSSRule {}
mixin([CSSFontFaceRule], styled);
idl(CSSFontFaceRule);
class CSSPageRule extends CSSGroupingRule {
  get selectorText() { return headRest(S(this)); }
  set selectorText(v) { const s = S(this), t = pageSelector(str(v).trim()); if (t !== null) { s.head = `@page ${t}`.trim(); ruleTouched(s); } }
}
mixin([CSSPageRule], styled);
idl(CSSPageRule);
const pageSelector = (t) => (/^(?:-?[a-z_][\w-]*)?(?::(?:first|left|right|blank))*(?:\s*,\s*(?:-?[a-z_][\w-]*)?(?::(?:first|left|right|blank))*)*$/i.test(t) ? t.replace(/:[a-z]+/gi, lower).replace(/\s*,\s*/g, ', ') : null);
class CSSMarginRule extends CSSRule { get name() { return S(this).head.slice(1); } }
mixin([CSSMarginRule], styled);
idl(CSSMarginRule);
class CSSNestedDeclarations extends CSSRule {}
mixin([CSSNestedDeclarations], styled);
idl(CSSNestedDeclarations);
class CSSNamespaceRule extends CSSRule { get namespaceURI() { return S(this).uri; } get prefix() { return S(this).prefix; } }
idl(CSSNamespaceRule);
class CSSLayerStatementRule extends CSSRule { get nameList() { const s = S(this); return (s.names ??= Object.freeze(headRest(s).split(',').map((x) => x.trim()))); } }
idl(CSSLayerStatementRule);
const DESCRIBED = (name, keys) => {
  const C = { [name]: class extends CSSRule { get name() { return headRest(S(this)); } } }[name];
  for (const [k, p] of keys) oDefine(C.prototype, k, { get() { return declaredValue(styleMap(S(this).decl), p); }, set(v) { const s = S(this), m = styleMap(s.decl), x = anyValue(p, str(v)); if (x !== null) { m.set(p, [x, false]); ruleTouched(s); } }, enumerable: true, configurable: true });
  return idl(C, { name });
};
const CSSCounterStyleRule = DESCRIBED('CSSCounterStyleRule', ['system', 'symbols', 'negative', 'prefix', 'suffix', 'range', 'pad', 'fallback', 'speak-as', 'additive-symbols'].map((k) => [k.replace(/-([a-z])/g, (_, c) => upper(c)), k]));
/** The descriptors of `@property` as they count (CSS Properties and Values API 1, 3): a wrong `syntax` is `*`, a wrong `inherits` is true. */
const propertySyntax = (m) => { const v = declaredValue(m, 'syntax') ?? ''; return /^(?:"[^]*"|'[^]*')$/.test(v) && v.length > 1 && kindsIn(unquoted(v)) !== undefined ? unquoted(v) : '*'; };
const propertyInherits = (m) => lower(declaredValue(m, 'inherits') ?? '') !== 'false';
class CSSPropertyRule extends CSSRule {
  get name() { return headRest(S(this)); }
  get syntax() { return propertySyntax(styleMap(S(this).decl)); }
  get inherits() { return propertyInherits(styleMap(S(this).decl)); }
  get initialValue() { return styleMap(S(this).decl).get('initial-value')?.[0] ?? null; }
}
idl(CSSPropertyRule);
class CSSFontPaletteValuesRule extends CSSRule { get name() { return cssUnescape(headRest(S(this))); } get fontFamily() { return declaredValue(styleMap(S(this).decl), 'font-family'); } get basePalette() { return declaredValue(styleMap(S(this).decl), 'base-palette'); } get overrideColors() { return declaredValue(styleMap(S(this).decl), 'override-colors'); } }
idl(CSSFontPaletteValuesRule);
// ---- `@font-feature-values` (CSS Fonts 4, 6.9): names for the numbers of a font's alternate glyphs.
/** [block, attribute, least, most values], in the order they are written back. */
const FEATURE_BLOCKS = [['swash', 'swash', 1, 1], ['stylistic', 'stylistic', 1, 1], ['ornaments', 'ornaments', 1, 1], ['annotation', 'annotation', 1, 1], ['character-variant', 'characterVariant', 1, 2], ['styleset', 'styleset', 1, Infinity], ['historical-forms', 'historicalForms', 1, 1]];
/** One identifier, with its escapes undone, or null (`complex blah`, `123blah`, `"blah"` are not). */
function featureName(t) {
  t = t.trim();
  let i = 0, out = '';
  const start = /^(?:-?(?:[a-zA-Z_\u0080-\uffff]|\\[^\n])|--)/.exec(t);
  if (start === null) return null;
  while (i < t.length) {
    const c = t[i];
    if (c === '\\') { const h = /^\\([0-9a-fA-F]{1,6})[ \t\n]?/.exec(t.slice(i, i + 8)); if (h) { const n = parseInt(h[1], 16); out += n === 0 || n > 0x10ffff || (n >= 0xd800 && n <= 0xdfff) ? '\ufffd' : String.fromCodePoint(n); i += h[0].length; continue; } if (i + 1 >= t.length || t[i + 1] === '\n') return null; out += t[i + 1]; i += 2; continue; }
    if (!/[\w\u0080-\uffff-]/.test(c)) return null;
    out += c; i++;
  }
  return out === '' ? null : out;
}
/** The families before the block: names, not generic ones (CSS Fonts 4, 6.9.1); null = the rule is wrong. */
function featureFamilies(t) {
  const parts = cssParts(t) ?? [], l = parts.length ? layersOf(parts) : null;
  if (l === null || l.some((n) => n.some((x) => { const [k, w] = cssPart(x); return k === 'fn' || (k === 'ident' && (w.startsWith('--') || (n.length === 1 && GENERIC.has(lower(w))))); }))) return null;
  return fontFamily(parts);
}
/** What a rule holds: `font-display` and a map per block, names in the order they first came, the last value of each. */
function featureValuesOf(body) {
  const out = { display: null, maps: Object.fromEntries(FEATURE_BLOCKS.map((b) => [b[1], new Map()])) };
  for (const [h, b] of cutRules(body ?? '')) {
    if (b === null) {
      const c = h.indexOf(':');
      if (c > 0 && lower(h.slice(0, c).trim()) === 'font-display') { const v = lower(h.slice(c + 1).trim()); if (/^(?:auto|block|swap|fallback|optional)$/.test(v)) out.display = v; }
      continue;
    }
    const kind = FEATURE_BLOCKS.find((x) => /^@[\w-]+$/.test(h) && lower(h.slice(1)) === x[0]);
    if (kind === undefined) continue;
    const map = out.maps[kind[1]];
    for (const [d, inner] of cutRules(b)) {
      if (inner !== null) continue;
      let c = -1;
      for (let i = 0; i < d.length && c < 0; i++) if (d[i] === '\\') i++; else if (d[i] === ':') c = i;
      if (c <= 0) continue;
      const name = featureName(d.slice(0, c)), words = d.slice(c + 1).trim().split(/\s+/).filter(Boolean);
      if (name === null || words.length < kind[2] || words.length > kind[3] || !words.every((w) => /^\d+$/.test(w))) continue;
      map.set(name, words.map((w) => +w));
    }
  }
  return out;
}
function featureValuesText(s) {
  const f = s.ffv, parts = f.display === null ? [] : [`font-display: ${f.display};`];
  for (const [block, attr] of FEATURE_BLOCKS) { const m = f.maps[attr]; if (m.size) parts.push(`@${block} { ${[...m].map(([k, v]) => `${CSS.escape(k)}: ${v.join(' ')};`).join(' ')} }`); }
  return `${s.head} { ${parts.join(' ')}${parts.length ? ' ' : ''}}`;
}
class CSSFontFeatureValuesMap {
  constructor() { illegal(); }
  get(key) { if (arguments.length < 1) few(1, arguments.length); const v = S(this).map.get(str(key)); return v === undefined ? undefined : [...v]; }
  has(key) { if (arguments.length < 1) few(1, arguments.length); return S(this).map.has(str(key)); }
  set(key, values) {
    if (arguments.length < 2) few(2, arguments.length);
    const k = str(key), l = typeof values === 'object' && values !== null && typeof values[Symbol.iterator] === 'function' ? Array.from(values, (x) => CONVERT.ulong(x)) : [CONVERT.ulong(values)];
    const map = S(this).map; map.set(k, l); return this;
  }
  delete(key) { if (arguments.length < 1) few(1, arguments.length); return S(this).map.delete(str(key)); }
  clear() { S(this).map.clear(); }
  get size() { return S(this).map.size; }
  entries() { return S(this).map.entries(); }
  keys() { return S(this).map.keys(); }
  values() { return S(this).map.values(); }
  forEach(callback, thisArg = undefined) { if (typeof callback !== 'function') throw new TypeError('not a function'); for (const [k, v] of S(this).map) callback.call(thisArg, v, k, this); }
}
oDefine(CSSFontFeatureValuesMap.prototype, Symbol.iterator, { value: CSSFontFeatureValuesMap.prototype.entries, writable: true, configurable: true });
idl(CSSFontFeatureValuesMap);
class CSSFontFeatureValuesRule extends CSSRule {
  get fontFamily() { return S(this).head.replace(/^@font-feature-values\s*/, ''); }
  set fontFamily(v) { const s = S(this), f = featureFamilies(str(v)); if (f !== null) s.head = `@font-feature-values ${f}`; }
}
for (const [, attr] of FEATURE_BLOCKS) oDefine(CSSFontFeatureValuesRule.prototype, attr, { ...oGetDesc({ get [attr]() { const s = S(this); return ((s.ffvMaps ??= {})[attr] ??= brand(oCreate(CSSFontFeatureValuesMap.prototype), { map: s.ffv.maps[attr] })); } }, attr), enumerable: true, configurable: true });
idl(CSSFontFeatureValuesRule);
// ---- `@view-transition` (CSS View Transitions 2, 3.1): a page opts in to transitions between its documents.
class CSSViewTransitionRule extends CSSRule {
  get navigation() { return S(this).vt.navigation ?? ''; }
  get types() { const s = S(this); return (s.typesSelf ??= Object.freeze([...(s.vt.types ?? [])])); }
}
idl(CSSViewTransitionRule);
const NOT_A_TYPE = /^(?:none|default|initial|inherit|unset|revert|revert-layer|revert-rule)$/i;
/** The `types` descriptor: a list of names (`none` = an empty one), or null when it is wrong. */
function viewTypes(v) {
  const words = [];
  let i = 0;
  while (i < v.length) {
    while (i < v.length && /\s/.test(v[i])) i++;
    if (i >= v.length) break;
    let raw = '', got = '';
    while (i < v.length && !/\s/.test(v[i])) {
      if (v[i] === '\\') {
        const h = /^\\([0-9a-fA-F]{1,6})\s?/.exec(v.slice(i, i + 8));
        if (h) { const n = parseInt(h[1], 16); got += n === 0 || n > 0x10ffff || (n >= 0xd800 && n <= 0xdfff) ? '\ufffd' : String.fromCodePoint(n); raw += h[0]; i += h[0].length; continue; }
        if (i + 1 >= v.length || v[i + 1] === '\n') return null;
        got += v[i + 1]; raw += v.slice(i, i + 2); i += 2; continue;
      }
      got += v[i]; raw += v[i]; i++;
    }
    if (!/^(?:--|-?(?:[a-zA-Z_\u0080-\uffff]|\\))(?:[\w\u0080-\uffff-]|\\[\s\S])*$/.test(raw)) return null;
    words.push(got);
  }
  if (words.length === 1 && /^none$/i.test(words[0])) return [];
  if (words.length === 0 || words.some((w) => NOT_A_TYPE.test(w) || w.startsWith('-ua-'))) return null;
  return words;
}
/** The descriptors of a `@view-transition` rule; what is wrong is left out (a later right one wins). */
function viewRuleOf(body) {
  const out = {};
  for (const [h, b] of cutRules(body)) {
    if (b !== null || h.startsWith('@')) continue;
    const c = h.indexOf(':');
    if (c < 0) continue;
    const k = lower(h.slice(0, c).trim()), v = h.slice(c + 1).trim();
    if (k === 'navigation') { if (/^(?:auto|none)$/i.test(v)) out.navigation = lower(v); } else if (k === 'types') { const t = viewTypes(v); if (t !== null) out.types = t; }
  }
  return out;
}
const viewRuleText = (vt) => { const d = [vt.navigation !== undefined ? `navigation: ${vt.navigation};` : '', vt.types !== undefined ? `types: ${vt.types.length ? vt.types.map((t) => CSS.escape(t)).join(' ') : 'none'};` : ''].filter(Boolean).join(' '); return `@view-transition { ${d}${d ? ' ' : ''}}`; };
class CSSImportRule extends CSSRule {
  get href() { return S(this).url; }
  get media() { const s = S(this); return (s.mediaSelf ??= mediaList(s.mediaText, () => { s.mediaText = s.mediaSelf.mediaText; ruleTouched(s); })); }
  set media(v) { this.media.mediaText = v; }
  get styleSheet() { const s = S(this); return s.supports !== null && supportsText(s.supports) !== true && !supportsValue(...`${s.supports}:`.split(':', 2)) ? null : (s.sheet === null ? s.child?.self ?? null : importedSheet(s).self); }
  get layerName() { return S(this).layer; }
  get supportsText() { return S(this).supports; }
}
idl(CSSImportRule);
/** The sheet that an `@import` brings. Its rules are read when a script asks for them. */
function importedSheet(s) {
  if (s.child) return s.child;
  const o = oCreate(CSSStyleSheet.prototype), doc = s.sheet.owner ? docState(s.sheet.owner) : S(document), url = s.sheet.href ? hResolve(s.url, s.sheet.href) : docResolve(s.url, doc);
  const st = { owner: null, rule: s, href: url, disabled: false, rules: null, made: null, users: new Set(), self: o, above: s.sheet };
  st.foreign = url === null || (!/^(?:data|blob):/.test(url) && originOfUrl(url) !== originText(doc));
  const got = importsOf(s)?.get(url);
  if (got) { st.foreign = got.foreign; st.href = got.url; }
  st.late = () => { const t = got ? got.text : st.foreign ? null : hLoadText(url); return rulesOfText(t ?? '', st); };
  brand(o, st);
  return (s.child = st);
}
class CSSRuleList { constructor() { illegal(); } get length() { return rulesIn(S(this).of).length; } item(i) { if (arguments.length < 1) few(1, arguments.length); return rulesIn(S(this).of)[i >>> 0]?.self ?? null; } }
idl(CSSRuleList);
oDefine(CSSRuleList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const rulesIn = (s) => (s.rules ??= s.late());
const ruleListHandler = listHandler({ items: (s) => rulesIn(s.of).map((r) => r.self), at: (s, i) => rulesIn(s.of)[i]?.self, size: (s) => rulesIn(s.of).length });
const keyframesHandler = { ...listHandler({ items: (s) => s.rules.map((r) => r.self), at: (s, i) => s.rules[i]?.self, size: (s) => s.rules.length }), set(t, k, v, r) { return /^\d+$/.test(String(k)) ? false : rSet(t, k, v); } };
const ruleList = (s) => (s.listSelf ??= makeList(CSSRuleList.prototype, ruleListHandler, { of: s }));

/** A selector as it is written back, or null when it is wrong. `sheet` = whose namespaces count. */
function selectorAs(text, nested = false, sheet = null) {
  const names = (sheet?.building ?? sheet?.rules ?? []).filter((r) => r?.type === 10).flatMap((r) => [r.prefix, r.uri]);
  return hFull('selector', text, nested, false, hIsHtml(S(document).id), ...names);
}
/** The address and the rest of `@import` / `@namespace`: [address, rest] or null. */
function urlHead(t) {
  const m = /^(?:url\(\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|((?:[^\s"'()\\]|\\.)*))\s*\)|"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)')\s*(.*)$/is.exec(t);
  return m === null ? null : [(m[1] ?? m[2] ?? m[3] ?? m[4] ?? m[5]).replace(/\\([^0-9a-f\n])/gi, '$1'), m[6]];
}
/** The prelude of `@scope` written anew (`@scope (.a) to (.b)`), or null when it is wrong (CSS Cascade 6, 2.5.1). */
function scopeHead(t, sheet) {
  let i = 0;
  t = t.trim();
  const paren = () => {
    if (t[i] !== '(') return undefined;
    let d = 0, j = i;
    for (; j < t.length; j++) { if (t[j] === '(') d++; else if (t[j] === ')' && --d === 0) break; }
    if (j >= t.length) return null;
    const inside = t.slice(i + 1, j).trim();
    i = j + 1;
    while (/\s/.test(t[i] ?? '')) i++;
    return inside;
  };
  // (No pseudo-element: a root is an element.)
  const sel = (x) => { if (x === '' || /::/.test(x.replace(/"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'/g, ''))) return null; let v = selectorAs(x, true, sheet); if (v === null) return null; if (/^[>+~]/.test(x) && v.startsWith('& ')) v = v.slice(2); return v; };
  const start = paren();
  if (start === null) return null;
  const parts = ['@scope'];
  if (start !== undefined) { const v = sel(start); if (v === null) return null; parts.push(`(${v})`); }
  if (/^to\b/i.test(t.slice(i))) {
    i += 2;
    while (/\s/.test(t[i] ?? '')) i++;
    const end = paren();
    if (end === undefined || end === null) return null;
    const v = sel(end);
    if (v === null) return null;
    parts.push(`to (${v})`);
  }
  return i < t.length ? null : parts.join(' ');
}
const PAGE_BOXES = /^(?:(?:top|bottom)-(?:left-corner|left|center|right|right-corner)|(?:left|right)-(?:top|middle|bottom))$/;
/** A rule's state from its two parts, or null when it is not a rule here. `place`: '' = a sheet, 'group', 'style', 'keyframes', 'page'. */
function makeRule([head, body], sheet, parent, place = '') {
  head = head.replace(/\/\*.*?\*\//gs, ' ').trim();
  const at = /^@([\w-]+)/.exec(head)?.[1], name = at === undefined ? undefined : lower(at).replace(/^-(?:webkit|moz)-(?=keyframes)/, '');
  const s = { head: '', type: 1, sheet, parent, rules: [], decl: null, raw: null };
  const declarations = (t, more = {}) => ({ el: null, text: t, map: null, get rule() { return s.self; }, changed: () => ruleTouched(s), C: CSSStyleProperties, ...more });
  const rest = at === undefined ? '' : tidyCss(head.slice(at.length + 1));
  const inside = (kind) => { s.rules = cutRules(body).map((r) => (r[1] === null && !r[0].startsWith('@') ? null : makeRule(r, sheet, s.self, kind))).filter(Boolean); };
  const is = (C) => { s.self = C === CSSKeyframesRule ? makeList(C.prototype, keyframesHandler, s) : brand(oCreate(C.prototype), s); };
  if (place === 'keyframes') {
    const k = at === undefined && body !== null ? keyTexts(head) : null;
    if (k === null) return null;
    s.head = k; s.type = 8; s.decl = declarations(body, { descriptors: 'keyframe' }); is(CSSKeyframeRule);
    return s;
  }
  if (name === undefined) {
    const t = body === null ? null : absolute(parent, selectorAs(head, place === 'style', sheet));
    if (t === null || place === 'page') return null;
    s.head = t; is(CSSStyleRule);
    styleBody(s, body, declarations);
    // (What the page engine gets is what was written, while nobody changes it.)
    s.own = `${head} {${body}}`;
    return s;
  }
  s.type = RULE_TYPES[name] ?? 0;
  s.head = `@${name}${rest === '' ? '' : ` ${rest}`}`;
  if (name === 'media') { const t = mediaText(head.slice(at.length + 1)); s.head = `@media ${t}`; }
  // (A wrong prelude drops the rule: CSS Conditional 5, 7.1.)
  // (`conditionText` of `@supports` is the text as written, only `at-rule()` is written anew: CSS Conditional 5, 8.2.)
  if (name === 'supports') s.head = `@supports ${supportsHead(head.slice(at.length + 1).trim())}`;
  if (name === 'container') { const c = hContainerText(head.slice(at.length + 1)); if (c === null || body === null) return null; s.head = `@container ${c[0]}`; s.conditions = c[1]; }
  if (name === 'scope') { const h = scopeHead(rest, sheet); if (h === null) return null; s.head = h; }
  if (GROUPS.has(name) && body !== null) {
    if (name === 'layer' && (/,/.test(rest) || (rest !== '' && !layerNameOk(rest)))) return null;
    // (`@starting-style` has nothing before its block: CSS Transitions 2.)
    if (name === 'starting-style' && rest !== '') return null;
    is(ruleClasses[name]);
    // (`@scope` holds declarations too, as a style rule does: CSS Cascade 6, 2.5.4.)
    if (place === 'style' || name === 'scope') nestedBody(s, body, declarations); else inside('group');
    return s;
  }
  if (name === 'layer') { if (!/^[^\s,]+(?:\s*,\s*[^\s,]+)*$/.test(rest) || !rest.split(',').every((n) => layerNameOk(n.trim()))) return null; s.statement = true; is(CSSLayerStatementRule); return s; }
  if (name === 'import') {
    const p = body === null && place === '' ? urlHead(head.slice(at.length + 1).trim()) : null;
    if (p === null) return null;
    let more = p[1].trim();
    s.url = p[0]; s.layer = null; s.supports = null;
    const m = /^layer(?:\(\s*([\w\u0080-\uffff.-]+)\s*\))?(?=\s|$)/i.exec(more);
    if (m !== null) { if (m[1] !== undefined && !layerNameOk(m[1])) return null; s.layer = m[1] ?? ''; more = more.slice(m[0].length).trim(); }
    // `scope(<start>)`, `scope(<start> to <end>)`, `scope()` (CSS Cascade 6, 2.5); a wrong one makes the whole rule wrong.
    s.scope = null;
    if (/^scope\(/i.test(more)) {
      let d = 0, i = 5;
      for (; i < more.length; i++) if (more[i] === '(') d++; else if (more[i] === ')' && --d === 0) break;
      if (i >= more.length) return null;
      const inside = more.slice(6, i).trim(), h = inside === '' ? '@scope' : scopeHead(inside, sheet);
      if (h === null) return null;
      s.scope = h.slice(6).trim(); more = more.slice(i + 1).trim();
    }
    const c = /^supports\(/i.exec(more);
    if (c !== null) { let d = 0, i = 8; for (; i < more.length; i++) if (more[i] === '(') d++; else if (more[i] === ')' && --d === 0) break; s.supports = tidyCss(more.slice(9, i)); more = more.slice(i + 1).trim(); }
    s.mediaText = mediaText(more);
    is(CSSImportRule);
    return s;
  }
  if (name === 'namespace') {
    const m = /^((?:-?(?:[a-z_\u0080-\uffff]|\\.)(?:[\w\u0080-\uffff-]|\\.)*)\s+|)(.*)$/is.exec(head.slice(at.length + 1).trim()), p = body === null && place === '' && m !== null ? urlHead(m[2]) ?? urlHead(`${m[1]}${m[2]}`) : null;
    if (p === null || p[1] !== '') return null;
    s.prefix = urlHead(m[2]) === null ? '' : m[1].trim().replace(/\\(?=[^0-9a-f])/gi, ''); s.uri = p[0];
    is(CSSNamespaceRule);
    return s;
  }
  if (name === 'keyframes') {
    const n = /^(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|(\S+))$/.exec(rest);
    if (n === null || body === null || (n[3] !== undefined && keyframesName(n[3]) !== n[3])) return null;
    s.name = n[1] ?? n[2] ?? n[3]; if (s.name === '') return null; s.head = `@keyframes ${keyframesName(s.name)}`; is(CSSKeyframesRule); inside('keyframes');
    return s;
  }
  if (name === 'charset' || name === 'invalid') return null;
  if (name === 'font-feature-values') { const f = body === null ? null : featureFamilies(rest); if (f === null) return null; s.head = `@font-feature-values ${f}`; s.ffv = featureValuesOf(body); is(CSSFontFeatureValuesRule); return s; }
  if (name === 'view-transition') { if (body === null || rest !== '' || place === 'keyframes' || place === 'page' || place === 'style') return null; s.vt = viewRuleOf(body); is(CSSViewTransitionRule); return s; }
  if (place === 'page' && PAGE_BOXES.test(name) && body !== null) { s.type = 9; s.decl = declarations(body, { C: CSSStyleDeclaration }); is(CSSMarginRule); return s; }
  const described = { 'font-face': [CSSFontFaceRule, CSSFontFaceDescriptors], page: [CSSPageRule, CSSPageDescriptors], 'counter-style': [CSSCounterStyleRule], property: [CSSPropertyRule], 'font-palette-values': [CSSFontPaletteValuesRule] }[name];
  if (described !== undefined) {
    if (body === null) return null;
    // (One `<dashed-ident>`; `--` is one too.)
    if (name === 'font-palette-values' && !/^--(?:[\w\u0080-\uffff-]|\\.)*$/.test(rest)) return null;
    if (name === 'page') { const t = pageSelector(rest); if (t === null) return null; s.head = `@page${t ? ` ${t}` : ''}`; }
    const parts = cutRules(body);
    is(described[0]);
    s.decl = declarations(name === 'page' ? parts.filter((p) => p[1] === null && !p[0].startsWith('@')).map((p) => p[0]).join('; ') : body, { descriptors: name === 'font-face' ? 'font-face' : name === 'font-palette-values' ? 'palette' : true, C: described[1] ?? CSSStyleDeclaration });
    if (name === 'page') s.rules = parts.filter((p) => p[1] !== null).map((r) => makeRule(r, sheet, s.self, 'page')).filter(Boolean);
    // (`@property`: a custom property's name, and an initial value of its kind that needs nothing else to be worked out.)
    if (name === 'property') {
      if (!/^--(?:[\w\u0080-\uffff-]|\\.)+$/.test(rest)) return null;
      const m = styleMap(s.decl), start = m.get('initial-value')?.[0], kinds = kindsIn(propertySyntax(m));
      if (start !== undefined && (/\b(?:var|attr|env)\(/i.test(start) || (kinds !== null && (/\d(?:r?em|r?ex|r?ch|r?cap|r?ic|r?lh|cq\w+)\b/i.test(start) || ofKind(kinds, start) === null)))) return null;
    }
    return s;
  }
  // A rule that we do not know stays only when it has a block and a name that is one: the page engine may know it.
  if (body === null || !KNOWN_AT_RULES.has(name)) return null;
  s.raw = tidyCss(body); is(CSSRule);
  return s;
}
/** The declarations and the nested rules of a style rule. */
function styleBody(s, body, declarations) {
  const parts = body.includes('{') ? cutRules(body) : null;
  if (parts === null) { s.decl = declarations(body); return; }
  const i = parts.findIndex((p) => p[1] !== null || p[0].startsWith('@'));
  s.decl = declarations(parts.slice(0, i < 0 ? parts.length : i).map((p) => p[0]).join('; '));
  if (i >= 0) nestedRules(s, parts.slice(i), declarations);
}
const nestedBody = (s, body, declarations) => nestedRules(s, cutRules(body), declarations);
/** Declarations that come after a nested rule are a rule of their own. */
function nestedRules(s, parts, declarations) {
  let loose = [];
  const flush = () => { if (loose.length === 0) return; const r = { head: '', type: 0, sheet: s.sheet, parent: s.self, rules: [], decl: null, raw: null, loose: true }; r.decl = { ...declarations(loose.join('; ')), changed: () => ruleTouched(r) }; oDefine(r.decl, 'rule', { get: () => r.self }); r.self = brand(oCreate(CSSNestedDeclarations.prototype), r); if (styleMap(r.decl).size) s.rules.push(r); loose = []; };
  for (const p of parts) {
    if (p[1] === null && !p[0].startsWith('@')) { loose.push(p[0]); continue; }
    flush();
    const r = makeRule(p, s.sheet, s.self, 'style');
    if (r !== null) s.rules.push(r);
  }
  flush();
}
/** The rules in the text of a sheet. `@import` and `@namespace` count only before the others. */
function rulesOfText(text, sheet) {
  const out = [];
  if (sheet) sheet.building = out;
  let stage = 0;
  for (const p of cutRules(text.replace(/<!--|-->/g, ' '))) {
    if (p[1] === null && !p[0].startsWith('@')) continue;
    const r = makeRule(p, sheet, null);
    if (r === null) continue;
    const now = r.type === 3 ? 1 : r.type === 10 ? 2 : r.self instanceof CSSLayerStatementRule ? 0 : 3;
    if (now !== 0 && now < stage) continue;
    if (now === 1 && sheet.made) continue;
    stage = Math.max(stage, now);
    out.push(r);
  }
  if (sheet) sheet.building = undefined;
  return out;
}
/** A rule as text. `whole` = for the page engine: what nobody has changed goes as it was written. */
function ruleText(s, whole = false) {
  const inner = () => s.rules.map((r) => ruleText(r, whole === true));
  if (whole === true && s.own !== undefined && sameRules(s)) return s.own;
  if (s.loose) return styleText(s.decl);
  if (s.type === 1) { const d = styleText(s.decl), n = inner(); return n.length ? `${s.head} {\n${d ? `  ${d}\n` : ''}${n.map((x) => `  ${x}`).join('\n')}\n}` : `${s.head} { ${d}${d ? ' ' : ''}}`; }
  if (s.type === 3) { const t = whole === true ? importedText(s) : null; if (t !== null) return t; }
  if (s.type === 3) return `@import url(${cssString(s.url)})${s.layer === null ? '' : s.layer === '' ? ' layer' : ` layer(${s.layer})`}${s.scope === null || s.scope === undefined ? '' : ` scope(${s.scope})`}${s.supports === null ? '' : ` supports(${s.supports})`}${s.mediaText ? ` ${s.mediaText}` : ''};`;
  if (s.type === 10) return `@namespace ${s.prefix ? `${CSS.escape(s.prefix)} ` : ''}url(${cssString(s.uri)});`;
  if (s.vt) return viewRuleText(s.vt);
  if (s.ffv) return featureValuesText(s);
  // (`@property`: its three descriptors in the order of the standard, the ones left out as they count.)
  if (s.self instanceof CSSPropertyRule) { const m = styleMap(s.decl), v = m.get('initial-value')?.[0]; return `${s.head} { syntax: ${cssString(propertySyntax(m))}; inherits: ${propertyInherits(m)}; ${v === undefined ? '' : `initial-value: ${v}; `}}`; }
  if (s.decl) { const d = [styleText(s.decl), ...inner()].filter(Boolean).join(' '); return `${s.head} { ${d}${d ? ' ' : ''}}`; }
  if (s.self instanceof CSSGroupingRule || s.type === 7) return `${s.head}${s.type === 7 ? ' { ' : ' {'}\n${inner().map((x) => `  ${x}\n`).join('')}}`;
  return s.raw === null ? `${s.head};` : `${s.head} { ${s.raw} }`;
}
/** Are the rules in it those that were read? */
const sameRules = (s) => s.count === undefined || s.count === s.rules.length;
function insertRule(s, text, index, sheet, parent) {
  const l = cutRules(text), r = l[0], kind = parent === null ? '' : s.type === 1 || s.self instanceof CSSStyleRule || hasStyleAbove(s) || /^@scope\b/i.test(s.head ?? '') ? 'style' : s.type === 6 ? 'page' : 'group';
  const bad = () => fail('SyntaxError', `Failed to parse the rule '${text}'.`), rules = rulesIn(s);
  if (kind === 'style' && l.length && l.every((p) => p[1] === null && !p[0].startsWith('@'))) {
    if (index > rules.length) fail('IndexSizeError', `The index provided (${index}) is larger than the maximum index (${rules.length}).`);
    const t = { rules: [], sheet, self: parent };
    nestedRules(t, l, (x) => ({ el: null, text: x, map: null, C: CSSStyleProperties }));
    if (t.rules.length === 0) bad();
    rules.splice(index, 0, t.rules[0]); ruleTouched(s, sheet);
    return index;
  }
  if (l.length !== 1 || (r[1] === null && !r[0].startsWith('@'))) bad();
  const isImport = /^@import\b/i.test(r[0]), isName = /^@namespace\b/i.test(r[0]);
  if (isImport && sheet?.made) fail('SyntaxError', '@import is not allowed here');
  const x = makeRule(r, sheet, parent, isImport || isName ? '' : kind);
  if (x === null) bad();
  if (index > rules.length) fail('IndexSizeError', `The index provided (${index}) is larger than the maximum index (${rules.length}).`);
  if ((isImport || isName) && parent) fail('HierarchyRequestError', `${isImport ? '@import' : '@namespace'} is not allowed here`);
  if (parent === null) {
    const early = (y) => y.type === 3 || y.self instanceof CSSLayerStatementRule, rank = (y) => (y.type === 3 ? 1 : y.type === 10 ? 2 : y.self instanceof CSSLayerStatementRule ? 0 : 3), now = rank(x);
    if (now && (rules.slice(0, index).some((y) => rank(y) > now) || rules.slice(index).some((y) => rank(y) && rank(y) < now && !(now === 3 && false)))) fail('HierarchyRequestError', 'The rule cannot be there');
    if (now === 2 && rules.some((y) => !early(y) && y.type !== 10)) fail('InvalidStateError', 'There are other rules');
  }
  rules.splice(index, 0, x);
  ruleTouched(s, sheet);
  return index;
}
/** A selector of a style rule in a style rule, written whole: `> .a` and `.a` are `& > .a` and `& .a` (CSS Nesting 1, 3.2). Not
 *  when the nearest of them is `@scope`, where they stand for `:scope`. */
function absolute(parent, t) {
  if (t === null) return t;
  for (let p = parent; p; p = S(p).parent) {
    const x = S(p);
    if (x.type === 1) return cutAtCommas(t).map((c) => (/^[>+~]/.test(c) || !c.includes('&') ? `& ${c}` : c)).join(', ');
    if (/^@scope\b/i.test(x.head ?? '')) return t;
  }
  return t;
}
const hasStyleAbove = (s) => { for (let p = s.parent; p; p = S(p).parent) if (S(p).type === 1) return true; return false; };
function deleteRule(s, index, sheet) {
  const rules = rulesIn(s);
  if (index >= rules.length) fail('IndexSizeError', rules.length === 0 ? 'Style sheet is empty (length 0).' : `The index provided (${index}) is larger than the maximum index (${rules.length - 1}).`);
  if (rules[index].type === 10 && rules.some((y) => y.type !== 3 && y.type !== 10)) fail('InvalidStateError', 'There are other rules');
  const [r] = rules.splice(index, 1), leave = (x) => { x.sheet = null; x.rules.forEach(leave); };
  leave(r); r.parent = null;
  ruleTouched(s, sheet);
}

/** A list of media queries as it is written back; one that is wrong = `not all`. */
const splitMedia = (t) => hMediaTexts(t);
const mediaQueryText = (t) => { const l = hMediaTexts(t); return l.length === 1 ? l[0] : 'not all'; };
const mediaText = (t) => hMediaTexts(t).join(', ');
class MediaList {
  constructor() { illegal(); }
  get mediaText() { return S(this).list.join(', '); } set mediaText(v) { const s = S(this); s.list = splitMedia(strNullEmpty(v)); s.changed?.(); }
  get length() { return S(this).list.length; } item(i) { if (arguments.length < 1) few(1, arguments.length); return S(this).list[i >>> 0] ?? null; }
  appendMedium(m) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), l = splitMedia(str(m)), t = l[0]; if (l.length !== 1 || s.list.includes(t)) return; s.list.push(t); s.changed?.(); }
  deleteMedium(m) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), n = s.list.length, t = mediaQueryText(str(m)); s.list = s.list.filter((x) => x !== t); if (s.list.length === n) fail('NotFoundError'); s.changed?.(); }
  toString() { return this.mediaText; }
}
idl(MediaList);
oDefine(MediaList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const mediaListHandler = listHandler({ items: (s) => s.list });
const mediaSetter = { ...mediaListHandler, set(t, k, v, r) { if (k === 'mediaText') { t.mediaText = v; return true; } return mediaListHandler.set(t, k, v, r); } };
const mediaList = (t, changed) => { const s = { list: splitMedia(t), changed }, o = brand(oCreate(MediaList.prototype), s); return brand(new Proxy(o, mediaSetter), s); };

class StyleSheet {
  constructor() { illegal(); }
  get type() { S(this); return 'text/css'; } get href() { return S(this).href; }
  get ownerNode() { const o = S(this).owner; return o && o.sheet === this ? o.self : null; } get parentStyleSheet() { return S(this).above?.self ?? null; }
  get title() { const o = S(this).owner; return (o && hAttr(o.id, 'title')) || null; } get media() { const s = S(this); return s.rule ? s.rule.self.media : (s.media ??= mediaList((s.owner && hAttr(s.owner.id, 'media')) ?? '', () => { if (s.owner) { const k = s.owner.sheet; changeAttr(s.owner, null, null, 'media', s.media.mediaText); s.owner.sheet = k; } else sheetChanged(s); })); } set media(v) { this.media.mediaText = v; }
  get disabled() { return S(this).disabled; } set disabled(v) { const s = S(this); if (s.disabled !== !!v) { s.disabled = !!v; sheetChanged(s); } }
}
idl(StyleSheet);
class CSSStyleSheet extends StyleSheet {
  constructor(options = undefined) {
    const d = dict(options), o = oCreate(new.target.prototype), s = { owner: null, href: null, disabled: !!d.disabled, rules: [], made: S(document), users: new Set(), self: o };
    if (d.media !== undefined) s.media = mediaList(typeof d.media === 'object' && d.media !== null && branded(d.media) ? d.media.mediaText : str(d.media), () => sheetChanged(s));
    return brand(o, s);
  }
  get cssRules() { return ruleList(readable(S(this))); }
  get rules() { return ruleList(readable(S(this))); }
  get ownerRule() { return S(this).rule?.self ?? null; }
  insertRule(text, index = 0) { if (arguments.length < 1) few(1, arguments.length); const s = readable(S(this)); return insertRule(s, str(text), index >>> 0, s, null); }
  deleteRule(index) { if (arguments.length < 1) few(1, arguments.length); const s = readable(S(this)); deleteRule(s, index >>> 0, s); }
  addRule(selector = 'undefined', style = 'undefined', index = undefined) { const s = readable(S(this)); insertRule(s, `${str(selector)} { ${str(style)} }`, index === undefined ? rulesIn(s).length : index >>> 0, s, null); return -1; }
  removeRule(index = 0) { const s = readable(S(this)); deleteRule(s, index >>> 0, s); }
  replaceSync(text) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); if (!s.made) fail('NotAllowedError', 'Only for sheets made by scripts'); const t = str(text); const leave = (r) => { r.sheet = null; r.rules.forEach(leave); }; s.rules.forEach(leave); s.rules = rulesOfText(t, s); sheetChanged(s); }
  async replace(text) { this.replaceSync(text); return this; }
}
idl(CSSStyleSheet);
const readable = (s) => { if (s.foreign) fail('SecurityError', 'The sheet belongs to another site'); return s; };
/** Tells the page engine what a sheet is now. */
function sheetChanged(s) {
  if (!s) return;
  rulesIn(s);
  s.stamp = (s.stamp ?? 0) + 1;
  if (s.above) { sheetChanged(s.above); return; }
  const text = () => (s.disabled ? '' : s.rules.map((r) => ruleText(r, true)).join('\n'));
  if (s.owner) {
    const { owner } = s, missing = ALL && !s.foreign && !owner.importStop && s.rules.some((r) => r.type === 3 && !importsOf(r)?.has(docResolve(r.url, docState(owner)) ?? ''));
    owner.sheetSent = true; hSheet(owner.id, text());
    // (A script has put an `@import` there.)
    if (!ALL && !s.foreign && connected(owner) && s.rules.some((r) => r.type === 3 && !importsOf(r)?.has(docResolve(r.url, docState(owner)) ?? ''))) { importsNow(owner, s.rules.filter((r) => r.type === 3).map((r) => ruleText(r)).join('\n'), s.href ?? baseUrl(docState(owner))); hSheet(owner.id, text()); }
    if (missing && connected(owner)) owner.importStop = bringImports(owner, s.rules.filter((r) => r.type === 3).map((r) => ruleText(r)).join('\n'), s.href ?? baseUrl(docState(owner)), () => { owner.importStop = undefined; if (owner.sheet === s.self) hSheet(owner.id, text()); });
  } else for (const root of s.users) adoptedChanged(root);
}
function adoptedChanged(root) { hSheet(root.id, root.adopted.map((x) => S(x)).filter((s) => !s.disabled).map(sheetAsRules).join('\n')); }
/** A sheet with its media, as rules in another one. */
const sheetAsRules = (s) => { const t = s.rules.map((r) => ruleText(r, true)).join('\n'), m = s.media?.mediaText; return m ? `@media ${m} {\n${t}\n}` : t; };

/** The sheet of a `<style>` or `<link rel=stylesheet>`, or null. */
function sheetOf(s) {
  if (!connected(s) || (!docState(s).view && s.local !== 'style') || s.styleStopped || (s.local === 'link' && hAttr(s.id, 'disabled') !== null)) return null;
  if (s.sheet) return s.sheet;
  if (s.local === 'style' ? !['', 'text/css'].includes(lower(hAttr(s.id, 'type') ?? '')) : !s.loaded) return null;
  const o = oCreate(CSSStyleSheet.prototype), st = { owner: s, href: s.local === 'link' ? s.self.href : null, disabled: false, rules: [], made: null, users: new Set(), self: o };
  const text = s.local === 'style' ? childText(s) : s.sheetText ?? hSheetText(s.id);
  if (s.local === 'link') st.foreign = s.foreignSheet ?? originOfUrl(st.href) !== originText(docState(s));
  brand(o, st);
  st.rules = null; st.late = () => rulesOfText(text ?? '', st);
  return (s.sheet = o);
}
class StyleSheetList { constructor() { illegal(); } get length() { return sheetsOf(S(this)).length; } item(i) { if (arguments.length < 1) few(1, arguments.length); return sheetsOf(S(this))[i >>> 0] ?? null; } }
idl(StyleSheetList);
oDefine(StyleSheetList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const sheetsOf = (s) => hByTags(s.root.id, 'style link').map((id) => S(wrap(id))).filter((x) => x.ns === HTML || x.ns === SVG).map(sheetOf).filter(Boolean);
const sheetListHandler = listHandler({ items: sheetsOf });
const sheetMembers = {
  get styleSheets() { const s = N(this); return (s.sheets ??= makeList(StyleSheetList.prototype, sheetListHandler, { root: s })); },
  get adoptedStyleSheets() {
    const s = N(this);
    s.adopted ??= [];
    // An "observable array": writing to it also reaches the page.
    return (s.adoptedSelf ??= new Proxy(s.adopted, {
      set(t, k, v) { if (/^\d+$/.test(String(k))) adoptable(v); const ok = rSet(t, k, v); useSheets(s); return ok; },
      deleteProperty(t, k) { const ok = Reflect.deleteProperty(t, k); useSheets(s); return ok; },
    }));
  },
  set adoptedStyleSheets(v) { const s = N(this), l = Array.from(v); l.forEach(adoptable); this.adoptedStyleSheets; s.adopted.splice(0, s.adopted.length, ...l); useSheets(s); },
};
const adoptable = (v) => { if (!branded(v) || !S(v).users) throw new TypeError('not a CSSStyleSheet'); if (!S(v).made) fail('NotAllowedError', 'Only sheets made by scripts can be adopted'); };
function useSheets(root) {
  for (const s of root.using ?? []) s.users.delete(root);
  const l = root.adopted.filter((x) => x !== undefined);
  root.using = l.map(S);
  for (const s of root.using) s.users.add(root);
  if (l.length === root.adopted.length) adoptedChanged(root);
}
mixin([Document, ShadowRoot], sheetMembers);
idl(Document); idl(ShadowRoot);
for (const X of [win.HTMLStyleElement, win.HTMLLinkElement]) {
  mixin([X], {
    get sheet() { return E(this).half ? null : sheetOf(E(this)); },
    get disabled() { const s = E(this); return s.local === 'link' ? hAttr(s.id, 'disabled') !== null : sheetOf(s)?.disabled ?? false; },
    set disabled(v) { const s = E(this), x = s.local === 'link' ? null : sheetOf(s); if (s.local === 'link') { if (!v) dropAttr(s, null, 'disabled'); else if (hAttr(s.id, 'disabled') === null) changeAttr(s, null, null, 'disabled', ''); } if (x) x.disabled = v; },
  });
  idl(X, { name: X.name });
}

/** The CSS modules of this window: one sheet for each address. And the empty sheets of declarative shadow roots
 *  that wait for one: address → [[root (state), sheet]]. */
const cssModules = new Map(), cssWaiting = new Map();
/** Sheets made here before the engine has a module for them (`data:`, `modulepreload`): the engine takes them when it makes it. */
const cssEarly = new Map();
/** The object of a style sheet imported as a module (`with { type: 'css' }`). Each module of the engine has its own (a redirect
 *  and its target are two); `early` = made here, not by the engine. */
function cssModule(text, url, early = false) {
  const had = early ? cssModules.get(url) : cssEarly.get(url);
  if (had) { if (!early) cssEarly.delete(url); return had; }
  const s = new CSSStyleSheet();
  // The addresses in it are relative to its own.
  s.replaceSync(wholeUrls(text, url));
  if (early && cssEarly.size < 4096) cssEarly.set(url, s);
  if (!cssModules.has(url) && cssModules.size < 4096) cssModules.set(url, s);
  const w = cssWaiting.get(url);
  if (w) {
    cssWaiting.delete(url);
    // (Only where the empty one still is: a script may have taken it away.)
    for (const [root, empty] of w) if (root.adopted?.includes(empty)) { root.adopted.forEach((x, i) => { if (x === empty) root.adopted[i] = s; }); useSheets(root); }
  }
  return s;
}
S(win).api.sheetOf = (text, url) => cssModule(text, url);
S(win).api.earlySheet = (text, url) => cssModule(text, url, true);
/** `<template shadowrootadoptedstylesheets>`: the sheets named there, by the import map of this window; one that
 *  has not come yet is an empty one, put in its place when it comes. */
S(win).api.declaredSheets = (root, text, base) => {
  const out = [];
  for (const name of hTokens(text)) {
    const url = hModuleUrl(win, name, base);
    if (url === null) continue;
    let s = cssModules.get(url);
    if (!s && url.startsWith('data:')) { const d = readData(url); if (typeof d !== 'string' && d.mime?.essence === 'text/css') s = cssModule(utf8Text(new Uint8Array(d.data)), url, true); }
    if (!s) {
      s = new CSSStyleSheet();
      const w = cssWaiting.get(url);
      // (It is asked for once; whoever imports it later gets the same module.)
      if (!w) { cssWaiting.set(url, [[root, s]]); import(url, { with: { type: 'css' } }).catch(() => {}); } else if (w.length < 1024) w.push([root, s]);
    }
    out.push(s);
  }
  return out;
};

// ---- `@import`: the sheets are brought here, with the rules of all requests, and the page engine gets one whole text

const IMPORTS = /@import\b/i;
/** The statements with which a sheet begins (`@charset`, `@import`, `@layer a;`) and where the rest starts. */
function sheetHead(t) {
  const out = [];
  let i = 0;
  for (;;) {
    while (/\s/.test(t[i] ?? '')) i++;
    if (t.startsWith('/*', i)) { const e = t.indexOf('*/', i + 2); i = e < 0 ? t.length : e + 2; continue; }
    if (t.startsWith('<!--', i)) { i += 4; continue; }
    if (t.startsWith('-->', i)) { i += 3; continue; }
    if (!/^@(?:import|charset|layer)\b/i.test(t.slice(i, i + 12))) return [out, i];
    let j = i, d = 0, q = '';
    for (; j < t.length; j++) {
      const c = t[j];
      if (c === '\\') j++; else if (q) { if (c === q) q = ''; } else if (c === '"' || c === "'") q = c; else if (c === '(') d++; else if (c === ')') d--; else if (c === ';' && d <= 0) break; else if (c === '{' && d <= 0) return [out, i];
    }
    const head = asciiTrim(t.slice(i, j));
    out.push([head, /^@import/i.test(head) ? makeRule([head, null], null, null) : null]);
    i = j + 1;
    if (i >= t.length) return [out, t.length];
  }
}
/** What the `@import`s of the element of this rule have brought: address → { text, url, foreign }. */
function importsOf(s) { let x = s.sheet; while (x?.above) x = x.above; return x?.owner?.imports; }
/** The addresses in a sheet, as whole ones. */
const wholeUrls = (text, url) => text.replace(/(\burl\(\s*)(?:"([^"\n]*)"|'([^'\n]*)'|([^"'()\s]+))(\s*\))/gi, (all, a, x, y, z, b) => { const u = x ?? y ?? z, full = u === '' || u.startsWith('#') ? null : hResolve(u, url); return full === null ? all : `${a}"${full}"${b}`; });
/** A sheet with those it takes in put in their places. */
function wholeSheet(text, base, got, above = []) {
  if (!got || !IMPORTS.test(text)) return text;
  const [head, rest] = sheetHead(text);
  return `${head.map(([t, r]) => (r === null ? (/^@import/i.test(t) ? '' : `${t};`) : inPlace(r, hResolve(r.url, base), got, above))).join('\n')}\n${text.slice(rest)}`;
}
function inPlace(r, url, got, above) {
  const x = url === null || above.includes(url) || above.length > 16 ? undefined : got.get(url);
  // A named layer is in the order even when its sheet did not come, under the same conditions (CSS Cascade 5, 2.4.1).
  if ((!x || x.text === null) && !r.layer) return '';
  let t = !x || x.text === null ? '' : wholeUrls(wholeSheet(x.text.replace(/^\s*@charset[^;]*;/i, ''), x.url, got, [...above, url]), x.url);
  if (r.scope !== null && r.scope !== undefined && t !== '') t = `@scope${r.scope ? ` ${r.scope}` : ''} {\n${t}\n}`;
  // (The layer is in the order only where the conditions hold.)
  if (r.layer !== null) t = `@layer${r.layer ? ` ${r.layer}` : ''} {\n${t}\n}`;
  if (r.mediaText) t = `@media ${r.mediaText} {\n${t}\n}`;
  if (r.supports !== null) t = `@supports ${/^\s*(?:\(|not\b|selector\()/i.test(r.supports) ? r.supports : `(${r.supports})`} {\n${t}\n}`;
  return t;
}
/** The same for a rule of a sheet that scripts have changed; null = it was not brought here. */
function importedText(r) {
  const got = importsOf(r), base = r.sheet?.href ?? (r.sheet?.owner ? baseUrl(docState(r.sheet.owner)) : null);
  return !got || base === null || r.sheet.above ? null : inPlace(r, hResolve(r.url, base), got, []);
}
/** Brings what a sheet of the element `s` takes in, and what those take in; `done(all of them came)`. Gives back how to stop it. */
function bringImports(s, text, base, done) {
  const got = (s.imports ??= new Map()), d = docState(s), stops = new Set();
  let waits = 1, ok = true, over = false;
  const end = () => { if (--waits === 0 && !over) { over = true; done(ok); } };
  const look = (t, from, above) => {
    if (!IMPORTS.test(t)) return;
    for (const [, r] of sheetHead(t)[0]) {
      if (r === null) continue;
      const url = hResolve(r.url, from);
      if (url === null) { ok = false; continue; }
      if (above.includes(url) || above.length > 16 || got.size > 300) continue;
      if (got.has(url)) { if (got.get(url).failed) ok = false; continue; }
      const x = { text: null, url, foreign: true, failed: false };
      got.set(url, x);
      waits++;
      let stop = null;
      stop = bringFile({ url, mode: 'no-cors', dest: 'style', by: 'css', credentials: 'include', doc: d, origin: originText(d), referrer: from }, (a) => {
        stops.delete(stop);
        const t = a.error === undefined && a.status >= 200 && a.status <= 299 ? sheetAsText(a, d, null) : null;
        x.url = a.url ?? url;
        x.foreign = originOfUrl(x.url) !== originText(d);
        if (t === null) { ok = false; x.failed = true; } else { x.text = t; look(t, x.url, [...above, url]); }
        end();
      });
      stops.add(stop);
    }
  };
  look(text, base, [base]);
  end();
  return () => { over = true; for (const f of stops) f?.(); };
}
/** The same when the page engine brings files itself (not `requests_all`): each one is read at once through `Pagina::load`.
 *  Gives whether all of them came. */
function importsNow(s, text, base) {
  const got = (s.imports ??= new Map()), d = docState(s);
  let ok = true;
  const look = (t, from, above) => {
    if (!IMPORTS.test(t)) return;
    for (const [, r] of sheetHead(t)[0]) {
      if (r === null) continue;
      const url = from === null ? null : hResolve(r.url, from);
      if (url === null) { ok = false; continue; }
      if (above.includes(url) || above.length > 16 || got.size > 300) continue;
      if (got.has(url)) { if (got.get(url).failed) ok = false; continue; }
      // (What did not come at all is only missing; what came, but is not CSS, is an error: CSS Cascade 5, 2.1.)
      const f = hLoadScript(url), foreign = !/^(?:data|blob):/.test(url) && originOfUrl(url) !== originText(d), type = f === null ? '' : lower(f[0].split(';')[0].trim());
      const t = f === null || (type !== '' && type !== 'text/css' && (foreign || !hQuirks(d.id))) ? null : f[1], x = { text: t, url, foreign, failed: t === null };
      got.set(url, x);
      if (t === null) { if (f !== null) ok = false; } else look(t, url, [...above, url]);
    }
  };
  look(text, base, [base]);
  return ok;
}
/** The text of a file that should be a sheet; null = it is not one. */
function sheetAsText(x, d, charset) {
  const m = typeOf(x.headers), same = originOfUrl(x.url) === originText(d);
  if (m?.essence !== 'text/css' && (nosniff(x.headers) || !(m === null || (same && hQuirks(d.id))))) return null;
  return sheetDecode(x.bytes, m?.params.get('charset'), hEncoding(lower((charset ?? '').trim())) ?? d.charset);
}

/** A `<style>` that came into the page, or has another text, is "loaded" a moment later. */
function styleLoads(s, byParser = false) {
  s.importStop?.();
  if (ALL && s.ns === HTML && connected(s) && docState(s).view && !s.styleStopped && ['', 'text/css'].includes(lower(hAttr(s.id, 'type') ?? ''))) {
    const text = childText(s), d = docState(s), base = baseUrl(d);
    if (IMPORTS.test(text) && sheetHead(text)[0].some((x) => x[1] !== null)) {
      const letGo = holdLoad(s), blocks = byParser && d.readyState === 'loading' && sheetFits(s, d);
      if (blocks) hSheetWaits(d.id, true);
      let open = true;
      const go = () => { if (!open) return; open = false; s.importStop = undefined; if (blocks) hSheetWaits(d.id, false); letGo(); };
      s.imports = undefined;
      const stop = bringImports(s, text, base, (ok) => {
        if (connected(s) && !s.styleStopped) { if (!s.sheet || !S(s.sheet).rules) { s.sheetSent = true; hSheet(s.id, wholeSheet(text, base, s.imports)); } else sheetChanged(S(s.sheet)); dispatch(s, s.self, makeEvent(Event, ok ? 'load' : 'error')); }
        go();
      });
      if (open) s.importStop = () => { stop(); go(); };
      return;
    }
  }
  if (s.ns !== HTML || !connected(s) || !docState(s).view || !['', 'text/css'].includes(lower(hAttr(s.id, 'type') ?? ''))) return;
  // (The page engine brings files itself: what this sheet imports is read now.)
  if (!ALL && !s.styleStopped) {
    const text = childText(s), base = baseUrl(docState(s));
    s.imports = undefined;
    s.importsOk = true;
    if (IMPORTS.test(text) && sheetHead(text)[0].some((x) => x[1] !== null)) { s.importsOk = importsNow(s, text, base); s.sheetSent = true; hSheet(s.id, wholeSheet(text, base, s.imports)); }
  }
  if (s.styleTask) return;
  s.styleTask = true;
  const go = holdLoad(s);
  addTimer(() => { s.styleTask = false; if (connected(s) && !s.styleStopped) dispatch(s, s.self, makeEvent(Event, s.importsOk === false ? 'error' : 'load')); go(); }, 0, false, []);
}
