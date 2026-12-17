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
      if (open >= 0 && depth === 0) { out.push([t.slice(start, open).trim(), t.slice(open + 1, i).trim()]); open = -1; start = i + 1; } else if (open < 0) start = i + 1;
    } else if (c === ';' && depth === 0) { const h = t.slice(start, i).trim(); if (h) out.push([h, null]); start = i + 1; }
    i++;
  }
  // An open block ends with the text.
  if (open >= 0) out.push([t.slice(start, open).trim(), t.slice(open + 1).trim()]); else if (t.slice(start).trim()) out.push([t.slice(start).trim(), null]);
  return out;
}
const RULE_TYPES = { charset: 2, import: 3, media: 4, 'font-face': 5, page: 6, keyframes: 7, '-webkit-keyframes': 7, namespace: 10, supports: 12, container: 0, layer: 0, property: 0, scope: 0, 'starting-style': 0, 'counter-style': 11, 'font-feature-values': 14 };
const GROUPS = new Set(['media', 'supports', 'container', 'layer', 'scope', 'starting-style']);

class CSSRule {
  constructor() { illegal(); }
  get type() { return S(this).type; }
  get cssText() { return ruleText(S(this)); }
  set cssText(v) { S(this); }
  get parentRule() { return S(this).parent; }
  get parentStyleSheet() { return S(this).sheet?.self ?? null; }
}
idl(CSSRule, { constants: { STYLE_RULE: 1, CHARSET_RULE: 2, IMPORT_RULE: 3, MEDIA_RULE: 4, FONT_FACE_RULE: 5, PAGE_RULE: 6, KEYFRAMES_RULE: 7, KEYFRAME_RULE: 8, MARGIN_RULE: 9, NAMESPACE_RULE: 10, COUNTER_STYLE_RULE: 11, SUPPORTS_RULE: 12 } });
class CSSGroupingRule extends CSSRule {
  get cssRules() { return ruleList(S(this)); }
  insertRule(text, index = 0) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); return insertRule(s, str(text), index >>> 0, s.sheet, this); }
  deleteRule(index) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); deleteRule(s, index >>> 0, s.sheet); }
}
idl(CSSGroupingRule);
class CSSStyleRule extends CSSGroupingRule {
  get selectorText() { return S(this).head; }
  set selectorText(v) { const s = S(this), t = str(v).trim(); if (t !== '') { s.head = t; sheetChanged(s.sheet); } }
  get style() { const s = S(this); return (s.styleSelf ??= styleObject(s.decl)); }
  set style(v) { this.style.cssText = v; }
}
idl(CSSStyleRule);
class CSSConditionRule extends CSSGroupingRule { get conditionText() { return S(this).head.replace(/^@[\w-]+\s*/, ''); } }
idl(CSSConditionRule);
const condition = (name, extra = {}) => { const C = { [name]: class extends CSSConditionRule {} }[name]; mixin([C], extra); return idl(C, { name }); };
const ruleClasses = {
  media: condition('CSSMediaRule', { get media() { return mediaList(S(this).head.replace(/^@[\w-]+\s*/, '')); } }), supports: condition('CSSSupportsRule'), container: condition('CSSContainerRule'), layer: condition('CSSLayerBlockRule'), scope: condition('CSSScopeRule'), 'starting-style': condition('CSSStartingStyleRule'),
};
class CSSKeyframeRule extends CSSRule { get keyText() { return S(this).head; } set keyText(v) { const s = S(this); s.head = str(v); sheetChanged(s.sheet); } get style() { const s = S(this); return (s.styleSelf ??= styleObject(s.decl)); } }
idl(CSSKeyframeRule);
class CSSKeyframesRule extends CSSRule {
  get name() { return S(this).head.replace(/^@[\w-]+\s*/, '').replace(/^["']|["']$/g, ''); }
  set name(v) { const s = S(this); s.head = `@keyframes ${str(v)}`; sheetChanged(s.sheet); }
  get cssRules() { return ruleList(S(this)); }
  get length() { return S(this).rules.length; }
  appendRule(t) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), [r] = cutRules(str(t)); if (r) { s.rules.push(makeRule(r, s.sheet, this, true)); sheetChanged(s.sheet); } }
  findRule(k) { if (arguments.length < 1) few(1, arguments.length); return S(this).rules.map((r) => r.self).find((r) => r.keyText === str(k)) ?? null; }
  deleteRule(k) { if (arguments.length < 1) few(1, arguments.length); const s = S(this), i = s.rules.findLastIndex((r) => r.head === str(k)); if (i >= 0) { s.rules.splice(i, 1); sheetChanged(s.sheet); } }
}
idl(CSSKeyframesRule);
class CSSFontFaceRule extends CSSRule { get style() { const s = S(this); return (s.styleSelf ??= styleObject(s.decl)); } }
idl(CSSFontFaceRule);
class CSSImportRule extends CSSRule { get href() { return /["']([^"']*)["']|url\(([^)"']*)\)/.exec(S(this).head)?.slice(1).find(Boolean) ?? ''; } get media() { return mediaList(''); } get styleSheet() { return null; } }
idl(CSSImportRule);
class CSSRuleList { constructor() { illegal(); } get length() { return S(this).of.rules.length; } item(i) { if (arguments.length < 1) few(1, arguments.length); return S(this).of.rules[i >>> 0]?.self ?? null; } }
idl(CSSRuleList);
oDefine(CSSRuleList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const ruleListHandler = listHandler({ items: (s) => s.of.rules.map((r) => r.self) });
const ruleList = (s) => (s.listSelf ??= makeList(CSSRuleList.prototype, ruleListHandler, { of: s }));

/** A rule's state from its two parts. */
function makeRule([head, body], sheet, parent, keyframe = false) {
  const at = /^@([\w-]+)/.exec(head)?.[1].toLowerCase(), s = { head: head.replace(/\s+/g, ' '), type: 1, sheet, parent, rules: [], decl: null, raw: null };
  const declarations = (t) => ({ el: null, text: t, map: null, changed: () => sheetChanged(s.sheet) });
  let C = CSSStyleRule;
  if (at !== undefined) {
    s.type = RULE_TYPES[at] ?? 0;
    if (GROUPS.has(at) && body !== null) C = ruleClasses[at]; else if (s.type === 7) C = CSSKeyframesRule; else if (at === 'font-face') { C = CSSFontFaceRule; s.decl = declarations(body ?? ''); } else if (at === 'import') C = CSSImportRule; else { C = CSSRule; s.raw = body; }
  } else if (keyframe) { C = CSSKeyframeRule; s.type = 8; s.decl = declarations(body ?? ''); }
  const o = s.self = brand(oCreate(C.prototype), s);
  if (body !== null && (s.type === 7 || (at !== undefined && GROUPS.has(at)))) s.rules = cutRules(body).filter((r) => r[1] !== null || r[0].startsWith('@')).map((r) => makeRule(r, sheet, o, s.type === 7));
  else if (C === CSSStyleRule) {
    // Nested rules come after the declarations.
    const parts = cutRules(body ?? '');
    s.decl = declarations(parts.filter((p) => p[1] === null && !p[0].startsWith('@')).map((p) => p[0]).join('; '));
    s.rules = parts.filter((p) => p[1] !== null).map((r) => makeRule(r, sheet, o));
  }
  return s;
}
function ruleText(s) {
  const inner = () => s.rules.map(ruleText);
  if (s.type === 1) { const d = styleText(s.decl), n = inner(); return n.length ? `${s.head} {\n${d ? `  ${d}\n` : ''}${n.map((x) => `  ${x}`).join('\n')}\n}` : `${s.head} { ${d}${d ? ' ' : ''}}`; }
  if (s.decl) { const d = styleText(s.decl); return `${s.head} { ${d}${d ? ' ' : ''}}`; }
  if (s.self instanceof CSSGroupingRule || s.type === 7) return `${s.head} {\n${inner().map((x) => `  ${x}\n`).join('')}}`;
  return s.raw === null ? `${s.head};` : `${s.head} { ${s.raw} }`;
}
function insertRule(s, text, index, sheet, parent) {
  if (index > s.rules.length) fail('IndexSizeError', 'The place is past the end');
  const l = cutRules(text), r = l[0];
  if (l.length !== 1 || (r[1] === null && !r[0].startsWith('@')) || (!r[0].startsWith('@') && (r[0] === '' || /[{};]/.test(r[0])))) fail('SyntaxError', `'${text}' is not a rule`);
  if (!r[0].startsWith('@') && !r[0].includes('&') && s.type !== 1 && hQuery(S(document).id, r[0], true) === null) fail('SyntaxError', `'${r[0]}' is not a valid selector`);
  if (/^@import/i.test(r[0]) && (parent || sheet?.made)) fail(sheet?.made ? 'SyntaxError' : 'HierarchyRequestError', '@import is not allowed here');
  s.rules.splice(index, 0, makeRule(r, sheet, parent));
  sheetChanged(sheet);
  return index;
}
function deleteRule(s, index, sheet) {
  if (index >= s.rules.length) fail('IndexSizeError', 'No such rule');
  const [r] = s.rules.splice(index, 1);
  r.sheet = null; r.parent = null;
  sheetChanged(sheet);
}

class MediaList {
  constructor() { illegal(); }
  get mediaText() { return S(this).list.join(', '); } set mediaText(v) { S(this).list = splitMedia(strNullEmpty(v)); }
  get length() { return S(this).list.length; } item(i) { return S(this).list[i >>> 0] ?? null; }
  appendMedium(m) { const s = S(this), t = str(m).trim(); s.list = s.list.filter((x) => x !== t); s.list.push(t); } deleteMedium(m) { const s = S(this), n = s.list.length; s.list = s.list.filter((x) => x !== str(m).trim()); if (s.list.length === n) fail('NotFoundError'); }
  toString() { return this.mediaText; }
}
idl(MediaList);
const splitMedia = (t) => t.split(',').map((x) => lower(x.trim())).filter(Boolean);
const mediaList = (t) => brand(oCreate(MediaList.prototype), { list: splitMedia(t) });

class StyleSheet {
  constructor() { illegal(); }
  get type() { S(this); return 'text/css'; } get href() { return S(this).href; } get ownerNode() { const o = S(this).owner; return o && o.sheet === this ? o.self : null; } get parentStyleSheet() { S(this); return null; }
  get title() { const o = S(this).owner; return (o && hAttr(o.id, 'title')) || null; } get media() { const s = S(this); return (s.media ??= mediaList((s.owner && hAttr(s.owner.id, 'media')) ?? '')); }
  get disabled() { return S(this).disabled; } set disabled(v) { const s = S(this); if (s.disabled !== !!v) { s.disabled = !!v; sheetChanged(s); } }
}
idl(StyleSheet);
class CSSStyleSheet extends StyleSheet {
  constructor(options = undefined) {
    const d = dict(options), o = oCreate(new.target.prototype), s = { owner: null, href: null, disabled: !!d.disabled, rules: [], made: S(document), users: new Set(), self: o, media: typeof d.media === 'string' ? mediaList(d.media) : d.media };
    return brand(o, s);
  }
  get cssRules() { return ruleList(readable(S(this))); }
  get rules() { return ruleList(readable(S(this))); }
  get ownerRule() { S(this); return null; }
  insertRule(text, index = 0) { if (arguments.length < 1) few(1, arguments.length); const s = readable(S(this)); return insertRule(s, str(text), index >>> 0, s, null); }
  deleteRule(index) { if (arguments.length < 1) few(1, arguments.length); const s = readable(S(this)); deleteRule(s, index >>> 0, s); }
  addRule(selector = 'undefined', style = 'undefined', index = undefined) { const s = readable(S(this)); insertRule(s, `${str(selector)} { ${str(style)} }`, index === undefined ? s.rules.length : index >>> 0, s, null); return -1; }
  removeRule(index = 0) { const s = readable(S(this)); deleteRule(s, index >>> 0, s); }
  replaceSync(text) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); if (!s.made) fail('NotAllowedError', 'Only for sheets made by scripts'); s.rules = cutRules(str(text)).filter((r) => !/^@import/i.test(r[0])).map((r) => makeRule(r, s, null)); sheetChanged(s); }
  async replace(text) { this.replaceSync(text); return this; }
}
idl(CSSStyleSheet);
const readable = (s) => { if (s.foreign) fail('SecurityError', 'The sheet belongs to another site'); return s; };
/** Tells the page engine what a sheet is now. */
function sheetChanged(s) {
  if (!s) return;
  const text = () => (s.disabled ? '' : s.rules.map(ruleText).join('\n'));
  if (s.owner) hSheet(s.owner.id, text()); else for (const root of s.users) adoptedChanged(root);
}
function adoptedChanged(root) { hSheet(root.id, root.adopted.map((x) => S(x)).filter((s) => !s.disabled).map((s) => s.rules.map(ruleText).join('\n')).join('\n')); }

/** The sheet of a `<style>` or `<link rel=stylesheet>`, or null. */
function sheetOf(s) {
  if (!connected(s) || (!docState(s).view && s.local !== 'style') || s.styleStopped) return null;
  if (s.sheet) return s.sheet;
  if (s.local === 'style' ? !['', 'text/css'].includes(lower(hAttr(s.id, 'type') ?? '')) : !s.loaded) return null;
  const o = oCreate(CSSStyleSheet.prototype), st = { owner: s, href: s.local === 'link' ? s.self.href : null, disabled: false, rules: [], made: null, users: new Set(), self: o };
  const text = s.local === 'style' ? childText(s) : s.sheetText ?? hSheetText(s.id);
  if (s.local === 'link') st.foreign = s.foreignSheet ?? originOfUrl(st.href) !== originText(docState(s));
  st.rules = cutRules(text ?? '').filter((r) => r[1] !== null || r[0].startsWith('@')).map((r) => makeRule(r, st, null));
  return (s.sheet = brand(o, st));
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
    get disabled() { const s = E(this), x = sheetOf(s); return x ? x.disabled : s.local === 'link' && hAttr(s.id, 'disabled') !== null; },
    set disabled(v) { const s = E(this), x = sheetOf(s); if (s.local === 'link') { if (v) changeAttr(s, null, null, 'disabled', ''); else dropAttr(s, null, 'disabled'); } if (x) x.disabled = v; },
  });
  idl(X, { name: X.name });
}

// ---- images and sheets loaded by the page engine

/** An image got another address: the page engine loads it, also when it is not in the page (`new Image()`). */
function imageChanged(s) {
  let src = hAttr(s.id, 'src');
  const set = hAttr(s.id, 'srcset'), before = s.image;
  if (ALL) {
    before?.stop?.();
    // In a document that nobody looks at (the content of a template) nothing is brought.
    if (!docState(s).view) return;
    if (src === null && set === null) src = imageSource(s);
    if (src === null && set === null && s.image === undefined && hParent(s.id) === null) return;
    s.image = { done: src === null && set === null, w: 0, h: 0, waiting: before?.waiting ?? [] };
    if (!s.image.done) loadImage(s);
    return;
  }
  s.image = { done: src === null && set === null, w: 0, h: 0, waiting: [] };
  const url = src ? docResolve(src, docState(s)) : null;
  s.image.url = url ?? '';
  if (url !== null || set) { X.imagesLoading.add(s); hImage(s.id, url ?? ''); } else if (src !== null) { s.image.done = true; addTimer(() => dispatch(s, s.self, makeEvent(Event, 'error')), 0, false, []); }
}
/** bridge.rs: the image or the sheet of an element has arrived, or could not be loaded. */
function resourceLoaded(id, ok, w, h) {
  const s = S(wrap(id));
  X.imagesLoading.delete(s);
  X.brought = (X.brought ?? 0) + 1;
  if (s.local === 'img' || s.local === 'image') {
    const im = (s.image ??= { waiting: [], url: s.self.src });
    Object.assign(im, { done: true, broken: !ok, w: ok ? w : 0, h: ok ? h : 0 });
    for (const p of (im.waiting ??= []).splice(0)) ok ? p.resolve() : p.reject(new DOMException('The image cannot be decoded', 'EncodingError'));
  } else if (s.local === 'link') { s.loaded = ok; s.sheet = null; }
  dispatch(s, s.self, makeEvent(Event, ok ? 'load' : 'error'));
}
mixin([win.HTMLImageElement], {
  get naturalWidth() { return E(this).image?.w ?? 0; },
  get naturalHeight() { return E(this).image?.h ?? 0; },
  get complete() { const s = E(this); return s.image ? s.image.done : hAttr(s.id, 'src') === null && hAttr(s.id, 'srcset') === null; },
  get currentSrc() { return E(this).image?.url ?? this.src; },
  decode() { const s = E(this), p = Promise.withResolvers(); if (!s.image && hAttr(s.id, 'src') === null) p.reject(new DOMException('No image', 'EncodingError')); else if (s.image?.done) s.image.w ? p.resolve() : p.reject(new DOMException('The image cannot be decoded', 'EncodingError')); else (s.image ??= { done: false, w: 0, h: 0, waiting: [], url: this.src }).waiting.push(p); return p.promise; },
});
idl(win.HTMLImageElement, { name: 'HTMLImageElement' });
/** The object of a style sheet imported as a module (`with { type: 'css' }`). */
S(win).api.sheetOf = (text, url) => {
  const s = new CSSStyleSheet();
  // The addresses in it are relative to its own.
  s.replaceSync(text.replace(/(\burl\(\s*)(?:"([^"\n]*)"|'([^'\n]*)'|([^"'()\s]+))(\s*\))/gi, (all, a, x, y, z, b) => { const u = x ?? y ?? z, full = u === '' || u.startsWith('#') ? null : hResolve(u, url); return full === null ? all : `${a}"${full}"${b}`; }));
  return s;
};
