// XPath 1.0 (W3C) and `document.evaluate` (DOM Standard, section 8). Values: arrays of nodes, numbers, texts, booleans.

const XP_TOKEN = /\s*(?:(\/\/|\.\.|::|!=|<=|>=|[()[\].@,/|+\-=<>*$])|(\d+(?:\.\d*)?|\.\d+)|"([^"]*)"|'([^']*)'|([\p{L}_][\p{L}\p{N}\p{M}._-]*(?::(?!:)(?:\*|[\p{L}_][\p{L}\p{N}\p{M}._-]*))?))/uy;
function xpTokens(t) {
  const out = [];
  XP_TOKEN.lastIndex = 0;
  while (/\S/.test(t.slice(XP_TOKEN.lastIndex))) {
    const at = XP_TOKEN.lastIndex, m = XP_TOKEN.exec(t);
    if (!m) { XP_TOKEN.lastIndex = at; fail('SyntaxError', `The string '${t}' is not a valid XPath expression.`); }
    const last = out[out.length - 1];
    // After a value, '*' and the names and / or / div / mod are operators (3.7).
    const value = last && !(last.op && !['.', '..', ')', ']'].includes(last.op)) && !last.operator;
    if (m[1] !== undefined) out.push(m[1] === '*' ? { op: '*', operator: value } : { op: m[1] });
    else if (m[2] !== undefined) out.push({ num: +m[2] });
    else if (m[3] !== undefined || m[4] !== undefined) out.push({ text: m[3] ?? m[4] });
    else out.push(value && ['and', 'or', 'div', 'mod'].includes(m[5]) ? { op: m[5], operator: true } : { name: m[5] });
  }
  return out;
}
const xpParent = (n) => { const s = S(n); return s.k === ATTRIBUTE ? (s.el ? s.el.self : null) : wrap(hParent(s.id)); };
const xpKids = (n) => { const s = S(n); return s.k === ATTRIBUTE ? [] : wrapAll(hChildren(s.id)).filter((c) => S(c).k !== DOCTYPE); };
const xpBelow = (n) => xpKids(n).flatMap((c) => [c, ...xpBelow(c)]);
const xpText = (n) => { const s = S(n); return s.k === DOCUMENT ? hText(s.id) : n.textContent ?? ''; };
const AXES = {
  child: xpKids, descendant: xpBelow, 'descendant-or-self': (n) => [n, ...xpBelow(n)], self: (n) => [n], parent: (n) => { const p = xpParent(n); return p ? [p] : []; },
  ancestor: (n) => { const out = []; for (let p = xpParent(n); p; p = xpParent(p)) out.push(p); return out; }, 'ancestor-or-self': (n) => [n, ...AXES.ancestor(n)],
  'following-sibling': (n) => { const out = []; if (S(n).k !== ATTRIBUTE) for (let c = hNext(S(n).id); c !== null; c = hNext(c)) out.push(wrap(c)); return out; },
  'preceding-sibling': (n) => { const out = []; if (S(n).k !== ATTRIBUTE) for (let c = hPrev(S(n).id); c !== null; c = hPrev(c)) out.push(wrap(c)); return out; },
  following: (n) => { const from = S(n).k === ATTRIBUTE ? xpParent(n) : n; return [...(from === n ? [] : xpBelow(from)), ...AXES['ancestor-or-self'](from).flatMap((a) => AXES['following-sibling'](a).flatMap((x) => [x, ...xpBelow(x)]))]; },
  preceding: (n) => { const from = S(n).k === ATTRIBUTE ? xpParent(n) : n; return AXES['ancestor-or-self'](from).flatMap((a) => AXES['preceding-sibling'](a).flatMap((x) => [x, ...xpBelow(x)].reverse())); },
  attribute: (n) => (S(n).k === ELEMENT ? elementAttrs(S(n)).filter((a) => a.ns !== XMLNS).map((a) => a.self) : []), namespace: () => [],
};
const toNumber = (v) => (typeof v === 'number' ? v : typeof v === 'boolean' ? +v : (() => { const t = toText(v).trim(); return /^-?(\d+(\.\d*)?|\.\d+)$/.test(t) ? +t : NaN; })());
const toText = (v) => (typeof v === 'string' ? v : Array.isArray(v) ? (v.length ? xpText(treeOrder(v)[0]) : '') : typeof v === 'number' ? (Object.is(v, -0) ? '0' : Number.isFinite(v) && Math.abs(v) >= 1e21 ? BigInt(v).toString() : Number.isFinite(v) && v !== 0 && Math.abs(v) < 1e-6 ? v.toFixed(20).replace(/0+$/, '') : `${v}`) : `${v}`);
const toBool = (v) => (Array.isArray(v) ? v.length > 0 : typeof v === 'number' ? v !== 0 && !Number.isNaN(v) : typeof v === 'string' ? v !== '' : v);
function treeOrder(l) {
  const u = [...new Set(l)];
  if (u.length < 2) return u;
  return u.sort((a, b) => { const p = b.compareDocumentPosition(a); return p & 2 ? -1 : p & 4 ? 1 : 0; });
}
const nodesOf = (v) => { if (!Array.isArray(v)) fail('SyntaxError', 'A set of nodes is expected'); return v; };
const XP_FUNCTIONS = {
  last: [0, 0, (c) => c.size], position: [0, 0, (c) => c.pos], count: [1, 1, (c, v) => nodesOf(v).length], id: [1, 1, (c, v) => { const d = S(docState(S(c.node)).self), ids = (Array.isArray(v) ? v.map(xpText).join(' ') : toText(v)).split(/\s+/); return treeOrder(ids.map((i) => (i ? firstById(d, i) : null)).filter(Boolean)); }],
  'local-name': [0, 1, (c, v = [c.node]) => { const n = treeOrder(nodesOf(v))[0]; return n ? n.localName ?? (S(n).k === PI ? n.target : '') : ''; }], 'namespace-uri': [0, 1, (c, v = [c.node]) => treeOrder(nodesOf(v))[0]?.namespaceURI ?? ''],
  name: [0, 1, (c, v = [c.node]) => { const n = treeOrder(nodesOf(v))[0]; return n ? (S(n).k === ELEMENT || S(n).k === ATTRIBUTE ? qualified(S(n)) : S(n).k === PI ? n.target : '') : ''; }],
  string: [0, 1, (c, v = [c.node]) => toText(v)], concat: [2, Infinity, (c, ...a) => a.map(toText).join('')], 'starts-with': [2, 2, (c, a, b) => toText(a).startsWith(toText(b))], contains: [2, 2, (c, a, b) => toText(a).includes(toText(b))],
  'substring-before': [2, 2, (c, a, b) => { const t = toText(a), i = t.indexOf(toText(b)); return i < 0 ? '' : t.slice(0, i); }], 'substring-after': [2, 2, (c, a, b) => { const t = toText(a), x = toText(b), i = t.indexOf(x); return i < 0 ? '' : t.slice(i + x.length); }],
  substring: [2, 3, (c, a, b, n) => { const from = xpRound(toNumber(b)), to = n === undefined ? Infinity : from + xpRound(toNumber(n)); return [...toText(a)].filter((_, i) => i + 1 >= from && i + 1 < to).join(''); }], 'string-length': [0, 1, (c, v = [c.node]) => [...toText(v)].length],
  'normalize-space': [0, 1, (c, v = [c.node]) => toText(v).replace(/[ \t\r\n]+/g, ' ').replace(/^ | $/g, '')], translate: [3, 3, (c, a, b, d) => { const from = [...toText(b)], to = [...toText(d)]; return [...toText(a)].map((x) => { const i = from.indexOf(x); return i < 0 ? x : to[i] ?? ''; }).join(''); }],
  boolean: [1, 1, (c, v) => toBool(v)], not: [1, 1, (c, v) => !toBool(v)], true: [0, 0, () => true], false: [0, 0, () => false],
  lang: [1, 1, (c, v) => { const want = lower(toText(v)); for (let n = c.node; n; n = xpParent(n)) { const l = S(n).k === ELEMENT ? hAttrNs(S(n).id, XML, 'lang') ?? (S(n).ns === HTML ? hAttr(S(n).id, 'lang') : null) : null; if (l !== null) { const t = lower(l); return t === want || t.startsWith(`${want}-`); } } return false; }],
  number: [0, 1, (c, v = [c.node]) => toNumber(v)], sum: [1, 1, (c, v) => nodesOf(v).reduce((a, n) => a + toNumber(xpText(n)), 0)], floor: [1, 1, (c, v) => Math.floor(toNumber(v))], ceiling: [1, 1, (c, v) => Math.ceil(toNumber(v))], round: [1, 1, (c, v) => xpRound(toNumber(v))],
};
const xpRound = (n) => (Number.isFinite(n) ? Math.floor(n + 0.5) : n);
function xpCompare(op, a, b) {
  const test = { '=': (x, y) => x === y, '!=': (x, y) => x !== y, '<': (x, y) => x < y, '<=': (x, y) => x <= y, '>': (x, y) => x > y, '>=': (x, y) => x >= y }[op], equality = op === '=' || op === '!=';
  if (Array.isArray(a) && Array.isArray(b)) { const l = a.map(xpText), r = b.map(xpText); return l.some((x) => r.some((y) => (equality ? test(x, y) : test(toNumber(x), toNumber(y))))); }
  if (Array.isArray(a) || Array.isArray(b)) {
    const set = Array.isArray(a) ? a : b, other = Array.isArray(a) ? b : a, go = (x, y) => (Array.isArray(a) ? test(x, y) : test(y, x));
    if (typeof other === 'boolean') return equality ? test(toBool(set), other) : go(+toBool(set), +other);
    return set.some((n) => (typeof other === 'number' || !equality ? go(toNumber(xpText(n)), toNumber(other)) : go(xpText(n), other)));
  }
  if (!equality) return test(toNumber(a), toNumber(b));
  if (typeof a === 'boolean' || typeof b === 'boolean') return test(toBool(a), toBool(b));
  return typeof a === 'number' || typeof b === 'number' ? test(toNumber(a), toNumber(b)) : test(a, b);
}
/** Turns an expression into a function of { node, pos, size }. */
function xpCompile(text, resolve) {
  const t = xpTokens(text);
  let i = 0, depth = 0;
  const wrong = () => fail('SyntaxError', `The string '${text}' is not a valid XPath expression.`);
  const is = (op) => t[i]?.op === op && !t[i].name, eat = (op) => (is(op) ? (i++, true) : false), must = (op) => { if (!eat(op)) wrong(); };
  const binary = (next, ops, make) => () => { let a = next(); while (t[i] && ops.includes(t[i].op) && (t[i].op !== '*' || t[i].operator)) { const op = t[i++].op; a = make(op, a, next()); } return a; };
  const ns = (prefix) => { const u = resolve(prefix); if (u === null || u === undefined || u === '') fail('NamespaceError', `Unknown prefix '${prefix}'`); return u; };
  function nodeTest(axis) {
    const principal = axis === 'attribute' ? ATTRIBUTE : ELEMENT;
    if (eat('*')) return (n) => S(n).k === principal;
    const name = t[i]?.name;
    if (name === undefined) wrong();
    i++;
    if (is('(')) {
      const kind = { text: [TEXT, CDATA], comment: [COMMENT], 'processing-instruction': [PI], node: null }[name];
      if (kind === undefined) wrong();
      i++;
      const target = name === 'processing-instruction' && t[i]?.text !== undefined ? t[i++].text : null;
      must(')');
      return (n) => kind === null || (kind.includes(S(n).k) && (target === null || n.target === target));
    }
    const c = name.indexOf(':');
    if (c >= 0) { const u = ns(name.slice(0, c)), l = name.slice(c + 1); return (n) => { const s = S(n); return s.k === principal && s.ns === u && (l === '*' || s.local === l); }; }
    // In an HTML document, a plain name means an HTML element, in any case.
    return (n) => { const s = S(n); if (s.k !== principal) return false; return s.k === ELEMENT && s.ns === HTML && isHtmlDoc(s) ? s.local === lower(name) : s.ns === null && (s.local === name || (s.k === ATTRIBUTE && s.el && s.el.ns === HTML && isHtmlDoc(s.el) && s.local === lower(name))); };
  }
  function predicates() { const out = []; while (eat('[')) { out.push(expression()); must(']'); } return out; }
  const filterBy = (list, tests, c) => { for (const p of tests) { const size = list.length; list = list.filter((node, k) => { const v = p({ ...c, node, pos: k + 1, size }); return typeof v === 'number' ? v === k + 1 : toBool(v); }); } return list; };
  function step() {
    if (eat('.')) return (c, nodes) => nodes;
    if (eat('..')) return (c, nodes) => nodes.flatMap(AXES.parent);
    let axis = 'child';
    if (eat('@')) axis = 'attribute'; else if (t[i]?.name !== undefined && t[i + 1]?.op === '::') { axis = t[i].name; if (!AXES[axis]) wrong(); i += 2; }
    const test = nodeTest(axis), p = predicates();
    return (c, nodes) => nodes.flatMap((n) => filterBy(AXES[axis](n).filter(test), p, c));
  }
  const steps = (first) => { const out = first; for (;;) { if (eat('//')) out.push((c, nodes) => nodes.flatMap(AXES['descendant-or-self'])); else if (!eat('/')) return out; out.push(step()); } };
  const startsStep = () => t[i] && (t[i].name !== undefined || ['.', '..', '@'].includes(t[i].op) || (t[i].op === '*' && !t[i].operator));
  const walk = (list, from) => (c) => { let nodes = from(c); for (const s of list) nodes = treeOrder(s(c, nodes)); return nodes; };
  const root = (c) => { const s = S(c.node); return [s.k === ATTRIBUTE ? (s.el ? rootState(s.el).self : c.node) : rootState(s).self]; };
  function path() {
    const n = t[i];
    if (!n) wrong();
    let value = null;
    if (n.num !== undefined) { i++; value = () => n.num; } else if (n.text !== undefined) { i++; value = () => n.text; } else if (eat('(')) { value = expression(); must(')'); } else if (n.op === '$') wrong();
    else if (n.name !== undefined && t[i + 1]?.op === '(' && !['text', 'comment', 'processing-instruction', 'node'].includes(n.name)) {
      const f = Object.hasOwn(XP_FUNCTIONS, n.name) ? XP_FUNCTIONS[n.name] : wrong();
      i += 2;
      const args = [];
      if (!eat(')')) { do args.push(expression()); while (eat(',')); must(')'); }
      if (args.length < f[0] || args.length > f[1]) wrong();
      value = (c) => f[2](c, ...args.map((a) => a(c)));
    }
    if (value) {
      const p = predicates(), v = p.length ? (c) => filterBy(treeOrder(nodesOf(value(c))), p, c) : value;
      if (is('/') || is('//')) return walk(steps([]), (c) => nodesOf(v(c)));
      return v;
    }
    if (is('//')) return walk(steps([]), root);
    if (eat('/')) return startsStep() ? walk(steps([step()]), root) : root;
    return walk(steps([step()]), (c) => [c.node]);
  }
  const union = binary(path, ['|'], (_, a, b) => (c) => treeOrder([...nodesOf(a(c)), ...nodesOf(b(c))]));
  const unary = () => { let minus = 0; while (eat('-')) minus++; const v = union(); return minus ? (c) => (minus % 2 ? -toNumber(v(c)) : toNumber(v(c))) : v; };
  const math = (op, a, b) => (c) => { const x = toNumber(a(c)), y = toNumber(b(c)); return op === '+' ? x + y : op === '-' ? x - y : op === '*' ? x * y : op === 'div' ? x / y : x % y; };
  const compare = (op, a, b) => (c) => xpCompare(op, a(c), b(c));
  const or = binary(binary(binary(binary(binary(binary(unary, ['*', 'div', 'mod'], math), ['+', '-'], math), ['<', '<=', '>', '>='], compare), ['=', '!='], compare), ['and'], (_, a, b) => (c) => toBool(a(c)) && toBool(b(c))), ['or'], (_, a, b) => (c) => toBool(a(c)) || toBool(b(c)));
  function expression() { if (++depth > 100) wrong(); const e = or(); depth--; return e; }
  const e = expression();
  if (i < t.length) wrong();
  return e;
}

class XPathResult {
  constructor() { illegal(); }
  get resultType() { return S(this).type; }
  get numberValue() { return single(this, 1); }
  get stringValue() { return single(this, 2); }
  get booleanValue() { return single(this, 3); }
  get singleNodeValue() { const s = S(this); if (s.type !== 8 && s.type !== 9) throw new TypeError('Another type of result'); return s.nodes[0] ?? null; }
  get invalidIteratorState() { const s = S(this); return (s.type === 4 || s.type === 5) && s.version !== X.version; }
  get snapshotLength() { const s = S(this); if (s.type !== 6 && s.type !== 7) throw new TypeError('Another type of result'); return s.nodes.length; }
  iterateNext() { const s = S(this); if (s.type !== 4 && s.type !== 5) throw new TypeError('Another type of result'); if (s.version !== X.version) fail('InvalidStateError', 'The document has changed'); return s.nodes[s.i++] ?? null; }
  snapshotItem(i) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); if (s.type !== 6 && s.type !== 7) throw new TypeError('Another type of result'); return s.nodes[i >>> 0] ?? null; }
}
idl(XPathResult, { constants: { ANY_TYPE: 0, NUMBER_TYPE: 1, STRING_TYPE: 2, BOOLEAN_TYPE: 3, UNORDERED_NODE_ITERATOR_TYPE: 4, ORDERED_NODE_ITERATOR_TYPE: 5, UNORDERED_NODE_SNAPSHOT_TYPE: 6, ORDERED_NODE_SNAPSHOT_TYPE: 7, ANY_UNORDERED_NODE_TYPE: 8, FIRST_ORDERED_NODE_TYPE: 9 } });
const single = (o, type) => { const s = S(o); if (s.type !== type) throw new TypeError('Another type of result'); return s.value; };
class XPathExpression {
  constructor() { illegal(); }
  evaluate(node, type = 0, result = null) {
    if (arguments.length < 1) few(1, arguments.length);
    const n = nodeArg(node), want = type & 0xffff;
    if (![ELEMENT, ATTRIBUTE, TEXT, CDATA, PI, COMMENT, DOCUMENT].includes(n.k)) fail('NotSupportedError', 'XPath does not work from this node');
    const v = S(this).run({ node, pos: 1, size: 1 }), kind = want === 0 ? (Array.isArray(v) ? 4 : typeof v === 'number' ? 1 : typeof v === 'string' ? 2 : 3) : want;
    if (kind > 9) fail('NotSupportedError', 'Unknown type of result');
    const s = { type: kind, version: X.version, i: 0 };
    if (kind === 1) s.value = toNumber(v); else if (kind === 2) s.value = toText(v); else if (kind === 3) s.value = toBool(v); else { if (!Array.isArray(v)) throw new TypeError('The expression does not give nodes'); s.nodes = treeOrder(v); }
    return brand(oCreate(XPathResult.prototype), s);
  }
}
idl(XPathExpression);
const resolverOf = (r) => (p) => { if (r === null || r === undefined) return null; if (typeof r === 'function') return strOrNull(r(p)); if (typeof r.lookupNamespaceURI === 'function') return strOrNull(r.lookupNamespaceURI(p)); throw new TypeError('not a namespace resolver'); };
const xpathMembers = {
  createExpression(expression, resolver = null) { if (arguments.length < 1) few(1, arguments.length); return brand(oCreate(XPathExpression.prototype), { run: xpCompile(str(expression), resolverOf(resolver)) }); },
  createNSResolver(node) { if (arguments.length < 1) few(1, arguments.length); nodeArg(node); return node; },
  evaluate(expression, node, resolver = null, type = 0, result = null) { if (arguments.length < 2) few(2, arguments.length); nodeArg(node); return xpathMembers.createExpression(expression, resolver).evaluate(node, type, result); },
};
class XPathEvaluator { constructor() { brand(this, {}); } }
mixin([Document, XPathEvaluator], xpathMembers);
idl(XPathEvaluator); idl(Document);
