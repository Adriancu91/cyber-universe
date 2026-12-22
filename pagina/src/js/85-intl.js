// Intl (ECMA-402). The names and the patterns are those of the Unicode CLDR (`src/cldr.txt`, made by `tools/gen_cldr.mjs`), read when a
// language is first asked for: Romanian, English, German, French, Spanish, Italian, Hungarian. Others fall back to Romanian. Only
// the Gregorian calendar.

// A block of its own: many of its names are used elsewhere too.
{
const { Temporal } = win;
const DEFAULT_LOCALE = 'ro-RO';
const TAG = /^([a-z]{2,3}|[a-z]{5,8})(?:-([a-z]{4}))?(?:-([a-z]{2}|\d{3}))?((?:-(?:[a-z0-9]{5,8}|\d[a-z0-9]{3}))*)((?:-[a-wy-z0-9](?:-[a-z0-9]{2,8})+)*)(-x(?:-[a-z0-9]{1,8})+)?$/i;
function canonical(t) {
  const m = TAG.exec(str(t));
  if (!m) throw new RangeError(`Incorrect locale information provided: ${str(t)}`);
  return lower(m[1]) + (m[2] ? `-${upper(m[2][0])}${lower(m[2].slice(1))}` : '') + (m[3] ? `-${upper(m[3])}` : '') + lower((m[4] ?? '') + (m[5] ?? '') + (m[6] ?? ''));
}
function localeList(v) {
  if (v === undefined) return [];
  if (v === null) throw new TypeError('The locales are null');
  const l = typeof v === 'string' || (branded(v) && S(v).tag) ? [v] : Array.from(Object(v));
  return [...new Set(l.map((x) => { if (typeof x !== 'string' && typeof x !== 'object') throw new TypeError('not a locale'); return canonical(branded(x) && S(x).tag ? S(x).tag : x); }))];
}
const SPOKEN = new Set(['ro', 'mo', 'en', 'de', 'fr', 'es', 'it', 'hu']);
const spoken = (t) => SPOKEN.has(t.split('-')[0]);
const bare = (t) => t.replace(/-[a-z0-9]-.*$/, '');
const pickLocale = (v) => bare(localeList(v).find(spoken) ?? DEFAULT_LOCALE);
/** What CLDR knows of a language; English outside the United States is written as in Great Britain. */
function known(locale) {
  const l = locale.split('-')[0], k = l === 'mo' ? 'ro' : l === 'en' && /-[A-Z]{2}$/.test(locale) && !/-(?:US|PH|PR|GU|AS|VI|UM|MH|MP)$/.test(locale) ? 'en-GB' : l;
  const all = (X.cldr ??= new Map());
  let d = all.get(k);
  if (d === undefined) all.set(k, d = JSON.parse(hFull('cldr', k)));
  return d;
}
function opt(o, k, values, def) {
  const v = o[k];
  if (v === undefined) return def;
  const t = str(v);
  if (values && !values.includes(t)) throw new RangeError(`Value ${t} out of range for option ${k}`);
  return t;
}
function digits(o, k, low, high, def) { const v = o[k]; if (v === undefined) return def; const n = Math.floor(+v); if (!(n >= low && n <= high)) throw new RangeError(`${k} value is out of range`); return n; }
const optionsArg = (o) => { if (o === undefined) return {}; if (o === null) throw new TypeError('The options are null'); return Object(o); };
/** A service class: `supportedLocalesOf` and the tag. */
function service(C, name) {
  oDefine(C, 'supportedLocalesOf', { value: { supportedLocalesOf(l, o) { return localeList(l).filter(spoken); } }.supportedLocalesOf, writable: true, configurable: true });
  oDefine(C.prototype, Symbol.toStringTag, { value: `Intl.${name}`, configurable: true });
  return C;
}
/** `format` and `compare` are functions bound to their object. */
const bound = (s, f) => (s.bound ??= oDefine((...a) => f(...a), 'name', { value: '' }));

const join = (parts) => parts.map((p) => p.value).join('');
/** Parts next to one another that are only words become one. */
const glue = (parts) => { const out = []; for (const p of parts) { const q = out.at(-1); if (p.value === '') continue; if (q && q.type === 'literal' && p.type === 'literal' && q.source === p.source) q.value += p.value; else out.push({ ...p }); } return out; };
/** "{0} și {1}" with parts in its places. */
const fill = (pattern, ...l) => glue(pattern.split(/(\{\d\})/).flatMap((t, i) => (i % 2 ? l[t[1]] ?? [] : [{ type: 'literal', value: t }])));

// ---- plurals: the rules of CLDR are texts ("n % 10 = 2..4 and v = 0")

const ruleCache = new Map();
function ruleHolds(rule, o) {
  let l = ruleCache.get(rule);
  if (l === undefined) {
    ruleCache.set(rule, l = rule.split(' or ').map((a) => a.split(' and ').map((c) => {
      const m = /^([nivwftce])(?: % (\d+))? (!?=) (.+)$/.exec(c.trim());
      return { of: m[1], mod: m[2] ? +m[2] : 0, not: m[3] === '!=', among: m[4].split(',').map((r) => { const [x, y] = r.split('..'); return [+x, +(y ?? x)]; }) };
    })));
  }
  return l.some((a) => a.every((c) => { const v = c.mod ? o[c.of] % c.mod : o[c.of]; return c.among.some(([x, y]) => v >= x && v <= y && (x === y || Number.isInteger(v))) !== c.not; }));
}
/** The plural word for a number as it is written: its whole part, its decimals, its power of ten (compact forms). */
function pluralWord(d, w, f, ordinal = false, e = 0) {
  const short = f.replace(/0+$/, ''), o = { n: +`${w}.${f || '0'}`, i: +w, v: f.length, w: short.length, f: +(f || 0), t: +(short || 0), e, c: e };
  for (const k in d.q[ordinal ? 1 : 0]) if (ruleHolds(d.q[ordinal ? 1 : 0][k], o)) return k;
  return 'other';
}
/** The form of a text for this word: the generator leaves one text where all are the same. */
const formOf = (f, word) => (typeof f === 'string' ? f : f[word] ?? f.other ?? Object.values(f)[0]);

// ---- numbers

const unitKnown = (u) => Object.hasOwn(known('en').u, u);
/** Rounds the shortest decimal text of |x| to `max` decimals, half away from zero: [whole, decimals]. */
function roundText(x, max) {
  let t = `${x}`, e = 0;
  const m = /^([\d.]+)e([+-]\d+)$/.exec(t);
  if (m) { t = m[1]; e = +m[2]; }
  let [w, f = ''] = t.split('.');
  if (e > 0) { f = f.padEnd(e, '0'); w += f.slice(0, e); f = f.slice(e); } else if (e < 0) { w = w.padStart(-e + 1, '0'); f = w.slice(w.length + e) + f; w = w.slice(0, w.length + e); }
  w = w.replace(/^0+(?=\d)/, '');
  if (f.length > max) {
    const up = f[max] >= '5';
    f = f.slice(0, max);
    if (up) {
      const d = (w + f).split('');
      let i = d.length - 1;
      while (i >= 0 && d[i] === '9') d[i--] = '0';
      if (i < 0) d.unshift('1'); else d[i] = String.fromCharCode(d[i].charCodeAt(0) + 1);
      const all = d.join(''), n = all.length - max;
      w = all.slice(0, n); f = all.slice(n);
    }
  }
  return [w, f];
}
const ROUNDING = ['ceil', 'floor', 'expand', 'trunc', 'halfCeil', 'halfFloor', 'halfExpand', 'halfTrunc', 'halfEven'];
class NumberFormat {
  constructor(locales = undefined, options = undefined) {
    const locale = pickLocale(locales), o = optionsArg(options), s = { number: true, locale, d: known(locale) };
    s.style = opt(o, 'style', ['decimal', 'percent', 'currency', 'unit'], 'decimal');
    const cur = opt(o, 'currency', null, undefined), unit = opt(o, 'unit', null, undefined);
    if (cur !== undefined && !/^[a-z]{3}$/i.test(cur)) throw new RangeError(`Invalid currency code : ${cur}`);
    if (s.style === 'currency' && cur === undefined) throw new TypeError('Currency code is required with currency style.');
    if (s.style === 'unit' && unit === undefined) throw new TypeError('Required option "unit" must not be undefined');
    if (unit !== undefined && !(unit.split('-per-').length < 3 && unit.split('-per-').every(unitKnown))) throw new RangeError(`Invalid unit argument for Intl.NumberFormat() '${unit}'`);
    if (s.style === 'currency') { s.currency = upper(cur); s.currencyDisplay = opt(o, 'currencyDisplay', ['code', 'symbol', 'narrowSymbol', 'name'], 'symbol'); s.currencySign = opt(o, 'currencySign', ['standard', 'accounting'], 'standard'); }
    if (s.style === 'unit') { s.unit = unit; s.unitDisplay = opt(o, 'unitDisplay', ['short', 'narrow', 'long'], 'short'); }
    s.notation = opt(o, 'notation', ['standard', 'scientific', 'engineering', 'compact'], 'standard');
    s.compactDisplay = opt(o, 'compactDisplay', ['short', 'long'], 'short');
    const cd = s.style === 'currency' && s.notation === 'standard' ? known('ro').fr[s.currency] ?? 2 : 0;
    s.minInt = digits(o, 'minimumIntegerDigits', 1, 21, 1);
    const minF = digits(o, 'minimumFractionDigits', 0, 100, undefined), maxF = digits(o, 'maximumFractionDigits', 0, 100, undefined);
    const minS = digits(o, 'minimumSignificantDigits', 1, 21, undefined), maxS = digits(o, 'maximumSignificantDigits', 1, 21, undefined);
    if (minS !== undefined || maxS !== undefined) { s.minS = minS ?? 1; s.maxS = maxS ?? 21; if (s.minS > s.maxS) throw new RangeError('maximumSignificantDigits value is out of range.'); }
    const dMax = s.style === 'currency' ? cd : s.style === 'percent' ? 0 : s.notation === 'compact' ? 0 : 3;
    s.minF = minF ?? Math.min(cd, maxF ?? cd); s.maxF = maxF ?? Math.max(dMax, s.minF);
    if (s.minF > s.maxF) throw new RangeError('maximumFractionDigits value is out of range.');
    s.compactRound = s.notation === 'compact' && minF === undefined && maxF === undefined && s.minS === undefined;
    s.roundingMode = opt(o, 'roundingMode', ROUNDING, 'halfExpand');
    const g = o.useGrouping;
    s.grouping = g === undefined ? (s.notation === 'compact' ? 'min2' : 'auto') : g === false || g === 'false' ? false : str(g) === 'min2' ? 'min2' : str(g) === 'auto' ? 'auto' : 'always';
    s.signDisplay = opt(o, 'signDisplay', ['auto', 'never', 'always', 'exceptZero', 'negative'], 'auto');
    s.trailing = opt(o, 'trailingZeroDisplay', ['auto', 'stripIfInteger'], 'auto');
    const self = new.target ? this : oCreate(NumberFormat.prototype);
    return brand(self, s);
  }
  get format() { const s = S(this); return bound(s, (n) => join(numberParts(s, n))); }
  formatToParts(n) { return numberParts(S(this), n); }
  formatRange(a, b) { return join(this.formatRangeToParts(a, b)); }
  formatRangeToParts(a, b) {
    const s = S(this);
    if (a === undefined || b === undefined) throw new TypeError('Two numbers are needed');
    if (Number.isNaN(Number(a)) || Number.isNaN(Number(b))) throw new RangeError('not a number');
    const x = numberParts(s, a), y = numberParts(s, b), as = (l, source) => l.map((p) => ({ ...p, source }));
    if (join(x) === join(y)) return glue([{ type: 'approximatelySign', value: s.d.n.ap.replace('{0}', ''), source: 'shared' }, ...as(x, 'shared')]);
    // (What is the same at the edges is said once: "3–5 km".)
    let before = 0, after = 0;
    const same = (p, q) => p.type === q.type && p.value === q.value && !/^(?:integer|decimal|fraction|group|minusSign|plusSign)$/.test(p.type);
    while (same(x[before] ?? {}, y[before] ?? { type: 0 })) before++;
    while (after < x.length - before && after < y.length - before && same(x[x.length - 1 - after], y[y.length - 1 - after])) after++;
    const numbers = (l) => l.slice(before, l.length - after), spaced = [...numbers(x), ...numbers(y)].some((p) => /^(?:currency|minusSign|plusSign|literal)$/.test(p.type));
    return glue([...as(x.slice(0, before), 'shared'), ...as(numbers(x), 'startRange'), { type: 'literal', value: s.d.n.r.replace(/\{\d\}/g, '').replace(/^\s*(\S+)\s*$/, spaced ? ' $1 ' : s.d.n.r.includes(' ') ? ' $1 ' : '$1'), source: 'shared' }, ...as(numbers(y), 'endRange'), ...as(x.slice(x.length - after), 'shared')]);
  }
  resolvedOptions() {
    const s = S(this), r = { locale: s.locale, numberingSystem: 'latn', style: s.style };
    for (const k of ['currency', 'currencyDisplay', 'currencySign', 'unit', 'unitDisplay']) if (s[k] !== undefined) r[k] = s[k];
    r.minimumIntegerDigits = s.minInt;
    if (s.minS !== undefined) { r.minimumSignificantDigits = s.minS; r.maximumSignificantDigits = s.maxS; } else { r.minimumFractionDigits = s.minF; r.maximumFractionDigits = s.maxF; }
    r.useGrouping = s.grouping; r.notation = s.notation;
    if (s.notation === 'compact') r.compactDisplay = s.compactDisplay;
    r.signDisplay = s.signDisplay; r.roundingIncrement = 1; r.roundingMode = s.roundingMode; r.roundingPriority = 'auto'; r.trailingZeroDisplay = s.trailing;
    return r;
  }
}
service(NumberFormat, 'NumberFormat');
/** [whole, decimals] of |x| under the digit options. */
function digitText(s, x) {
  let w, f;
  if (s.minS !== undefined || (s.compactRound && x < 100)) {
    const min = s.minS ?? 1, max = s.maxS ?? 2;
    const order = x === 0 ? 0 : Math.floor(Math.log10(x) + 1e-12);
    const places = max - 1 - order;
    if (places >= 0) [w, f] = roundText(x, places); else { const p = 10 ** -places; [w] = roundText(x / p, 0); w += '0'.repeat(-places); f = ''; }
    f = f.replace(/0+$/, '');
    const have = (w === '0' ? f.replace(/^0+/, '').length : w.length + f.length);
    if (have < min) f += '0'.repeat(min - have - (w === '0' && f === '' ? 1 : 0));
  } else {
    [w, f] = roundText(x, s.compactRound ? 0 : s.maxF);
    const min = s.compactRound ? 0 : s.minF;
    f = f.replace(/0+$/, '').padEnd(min, '0');
  }
  if (s.trailing === 'stripIfInteger' && /^0*$/.test(f)) f = '';
  return [w.padStart(s.minInt, '0'), f];
}
/** Where a pattern of CLDR has its number, and what stands around it: [before, after] as parts. */
function around(pattern, map) {
  const m = /[#0,.]+(?:E0)?/.exec(pattern), side = (t) => glue([...t.replace(/'([^']*)'/g, '$1')].map((c) => map[c] ?? { type: 'literal', value: c }));
  return [side(pattern.slice(0, m.index)), side(pattern.slice(m.index + m[0].length))];
}
function numberParts(s, v) {
  const { d } = s, [dec, group, pct, minus, plus, exp, infinity, nan] = d.n.s;
  let n = typeof v === 'bigint' ? v : typeof v === 'string' && /^\s*-?\d{16,}\s*$/.test(v) ? win.BigInt(v) : Number(v);
  const isBig = typeof n === 'bigint', negative = isBig ? n < 0 : n < 0 || Object.is(n, -0);
  let x = isBig ? (negative ? -n : n) : Math.abs(n), word = 'other', core = [], zero = false, pack = null;
  if (s.style === 'percent') x = isBig ? x * win.BigInt(100) : +`${x}e2` || x * 100;
  const write = ([w, f]) => {
    const out = [], least = s.grouping === 'always' ? 4 : 3 + Math.max(d.n.g, s.grouping === 'min2' ? 2 : 1);
    if (s.grouping && w.length >= least) { const first = w.length % 3 || 3; out.push({ type: 'integer', value: w.slice(0, first) }); for (let i = first; i < w.length; i += 3) out.push({ type: 'group', value: group }, { type: 'integer', value: w.slice(i, i + 3) }); } else out.push({ type: 'integer', value: w });
    if (f !== '') out.push({ type: 'decimal', value: dec }, { type: 'fraction', value: f });
    zero = !/[1-9]/.test(w + f);
    return out;
  };
  if (Number.isNaN(x)) core = [{ type: 'nan', value: nan }]; else if (x === Infinity) core = [{ type: 'infinity', value: infinity }];
  else if (s.notation === 'compact') {
    const val = Number(x), table = s.style === 'currency' && s.currencyDisplay !== 'name' ? d.n.ck : s.compactDisplay === 'long' ? d.n.K : d.n.k;
    const power = (k) => (k < 3 ? null : table[Math.min(k, 14) - 3]), zeros = (p) => (/0+/.exec(formOf(p, 'other').replace(/'[^']*'/g, '')) ?? ['0'])[0].length;
    let k = val === 0 ? 0 : Math.floor(Math.log10(val) + 1e-12), p, t, shift;
    for (;;) {
      p = power(k); shift = p === null || formOf(p, 'other') === '0' ? 0 : Math.min(k, 14) - zeros(p) + 1;
      t = digitText(s, shift ? val / 10 ** shift : val);
      // (Rounded up to the next power: 999 999 → 1 mil.)
      if (t[0].length > Math.max(1, k - shift + 1) && k < 15 && val >= 1) { k++; continue; }
      break;
    }
    word = pluralWord(d, t[0], t[1], false, shift); core = write(t);
    if (shift) pack = formOf(p, word) ?? formOf(p, 'other');
  } else if (s.notation !== 'standard') {
    const val = Number(x);
    let e = val === 0 ? 0 : Math.floor(Math.log10(val) + 1e-12);
    if (s.notation === 'engineering') e = Math.floor(e / 3) * 3;
    core = [...write(digitText(s, +`${val}e${-e}` || val / 10 ** e)), { type: 'exponentSeparator', value: exp }, ...(e < 0 ? [{ type: 'exponentMinusSign', value: minus }] : []), { type: 'exponentInteger', value: `${Math.abs(e)}` }];
  } else { const t = isBig ? [`${x}`.padStart(s.minInt, '0'), '0'.repeat(s.minF)] : digitText(s, x); word = pluralWord(d, t[0], t[1]); core = write(t); }
  let sign = '';
  switch (s.signDisplay) {
    case 'auto': if (negative) sign = '-'; break;
    case 'always': sign = negative ? '-' : '+'; break;
    case 'exceptZero': if (!zero) sign = negative ? '-' : '+'; break;
    case 'negative': if (negative && !zero) sign = '-'; break;
  }
  const map = { '-': { type: 'minusSign', value: minus }, '+': { type: 'plusSign', value: plus }, '%': { type: 'percentSign', value: pct } };
  let pattern = d.n.d;
  const asUnit = s.style === 'unit' && !(s.unit === 'percent' && s.unitDisplay !== 'long');
  if (s.style === 'percent' || (s.style === 'unit' && !asUnit)) pattern = d.n.p;
  else if (s.style === 'currency' && s.currencyDisplay !== 'name') {
    const c = d.c[s.currency], own = s.currencyDisplay === 'code' ? s.currency : s.currencyDisplay === 'narrowSymbol' ? (c?.[3] || c?.[2] || s.currency) : c?.[2] || s.currency;
    map['\u00a4'] = { type: 'currency', value: own };
    const acc = s.currencySign === 'accounting', letters = pattern === undefined || /\p{L}/u.test((acc ? d.n.a : d.n.c).indexOf('\u00a4') === 0 ? own.at(-1) : own[0]);
    pattern = letters ? (acc ? d.n.as ?? d.n.a : d.n.cs ?? d.n.c) : acc ? d.n.a : d.n.c;
    if (pack !== null) { pattern = letters && pack.startsWith('\u00a4') ? pack.replace('\u00a4', '\u00a4\u00a0') : pack; pack = null; map.compact = true; }
  }
  const [positive, other] = pattern.split(';'), signed = sign === '' ? positive : sign === '-' ? other ?? `-${positive}` : (other ?? `-${positive}`).replace(/^\((.*)\)$/, '-$1').replace('-', '+');
  let [before, after] = around(signed, map);
  if (map.compact) { const mark = (l) => l.flatMap((p) => (p.type !== 'literal' ? [p] : p.value.split(/([^\s\u00a0\u202f]+)/).map((t, i) => ({ type: i % 2 ? 'compact' : 'literal', value: t })))); before = mark(before); after = mark(after); }
  if (pack !== null) { const m = /0+/.exec(pack.replace(/'[^']*'/g, (q) => ' '.repeat(q.length))), words_ = (t) => t.replace(/'([^']*)'/g, '$1').split(/(^\s+|\s+$)/).map((x, i) => ({ type: i % 2 ? 'literal' : 'compact', value: x })); core = [...words_(pack.slice(0, m.index)), ...core, ...words_(pack.slice(m.index + m[0].length))]; }
  let out = glue([...before, ...core, ...after]);
  if (s.style === 'currency' && s.currencyDisplay === 'name') { const c = d.c[s.currency], name = c ? formOf(c[1], word) ?? c[0] : s.currency; out = fill(formOf(d.n.u, word), out, [{ type: 'currency', value: name }]); }
  if (asUnit) {
    const w = { long: 0, short: 1, narrow: 2 }[s.unitDisplay], [a, per] = s.unit.split('-per-'), put = (t, l) => { const m = fill(t, l); return m.map((p) => (p.type !== 'literal' ? [p] : p.value.split(/([^\s\u00a0\u202f](?:.*[^\s\u00a0\u202f])?)/).map((x, i) => ({ type: i % 2 ? 'unit' : 'literal', value: x })))).flat(); };
    const plain = out;
    out = glue(put(formOf(d.u[a][w][0], word), out));
    const speed = d.u[s.unit];
    if (speed) out = glue(put(formOf(speed[w][0], word), plain));
    else if (per) { const p = d.u[per][w][1]; out = glue(put(p || d.per[w].replace('{1}', formOf(d.u[per][w][0], 'one').replace(/\s*\{0\}\s*/, '')), out)); const l = out.filter((x) => x.type === 'unit'); if (l.length === 2) { const i = out.indexOf(l[0]), j = out.indexOf(l[1]); out.splice(i, j - i + 1, { type: 'unit', value: join(out.slice(i, j + 1)) }); } }
  }
  return out;
}
class PluralRules {
  constructor(locales = undefined, options = undefined) {
    if (!new.target) throw new TypeError("Constructor Intl.PluralRules requires 'new'");
    const o = optionsArg(options), locale = pickLocale(locales), type = opt(o, 'type', ['cardinal', 'ordinal'], 'cardinal');
    brand(this, { locale, type, f: S(new NumberFormat(locale, { ...o, style: 'decimal' })) });
  }
  select(n) { const s = S(this), x = Number(n); if (!Number.isFinite(x)) return 'other'; const [w, f] = digitText(s.f, Math.abs(x)); return pluralWord(s.f.d, w, f, s.type === 'ordinal'); }
  selectRange(a, b) { if (a === undefined || b === undefined) throw new TypeError('Two numbers are needed'); if (Number.isNaN(+a) || Number.isNaN(+b)) throw new RangeError('not a number'); return this.select(b); }
  resolvedOptions() { const s = S(this), have = [...Object.keys(s.f.d.q[s.type === 'ordinal' ? 1 : 0]), 'other']; return { locale: s.locale, type: s.type, minimumIntegerDigits: s.f.minInt, minimumFractionDigits: s.f.minF, maximumFractionDigits: s.f.maxF, pluralCategories: ['few', 'many', 'one', 'two', 'zero', 'other'].filter((k) => have.includes(k)) }; }
}
service(PluralRules, 'PluralRules');

// ---- dates

const DATE_KEYS = ['weekday', 'era', 'year', 'month', 'day'], TIME_KEYS = ['dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits'];
const STYLES = ['full', 'long', 'medium', 'short'], NUMERIC = ['2-digit', 'numeric'], TEXT = ['narrow', 'short', 'long'];
function dateFormat(target, locales, options, need, defaults) {
  const locale = pickLocale(locales), o = optionsArg(options), s = { date: true, locale, d: known(locale) };
  const h12 = o.hour12;
  s.hourCycle = opt(o, 'hourCycle', ['h11', 'h12', 'h23', 'h24'], undefined);
  if (h12 !== undefined) s.hourCycle = h12 ? 'h12' : 'h23';
  const tz = o.timeZone;
  s.timeZone = tz === undefined ? Temporal.Now.timeZoneId() : zoneName(str(tz));
  for (const [k, v] of [['weekday', TEXT], ['era', TEXT], ['year', NUMERIC], ['month', [...NUMERIC, ...TEXT]], ['day', NUMERIC], ['dayPeriod', TEXT], ['hour', NUMERIC], ['minute', NUMERIC], ['second', NUMERIC]]) s[k] = opt(o, k, v, undefined);
  s.fractionalSecondDigits = digits(o, 'fractionalSecondDigits', 1, 3, undefined);
  s.timeZoneName = opt(o, 'timeZoneName', ['short', 'long', 'shortOffset', 'longOffset', 'shortGeneric', 'longGeneric'], undefined);
  s.dateStyle = opt(o, 'dateStyle', STYLES, undefined); s.timeStyle = opt(o, 'timeStyle', STYLES, undefined);
  const explicit = [...DATE_KEYS, ...TIME_KEYS, 'timeZoneName'].some((k) => s[k] !== undefined);
  if (s.dateStyle || s.timeStyle) {
    if (explicit) throw new TypeError(`Can't set option when ${s.dateStyle ? 'dateStyle' : 'timeStyle'} is used`);
    if ((need === 'date' && s.timeStyle) || (need === 'time' && s.dateStyle)) throw new TypeError('Invalid option');
  } else {
    const has = (need !== 'time' && DATE_KEYS.some((k) => k !== 'era' && s[k] !== undefined)) || (need !== 'date' && TIME_KEYS.some((k) => s[k] !== undefined));
    if (!has) { if (defaults !== 'time') s.year = s.month = s.day = 'numeric'; if (defaults !== 'date') s.hour = s.minute = s.second = 'numeric'; }
  }
  s.usual = /a/.test(s.d.tf[3]) ? 'h12' : 'h23';
  s.hourCycle ??= s.usual;
  return brand(target, s);
}
function zoneName(t) {
  try { const z = Temporal.Instant.fromEpochMilliseconds(0).toZonedDateTimeISO(t).timeZoneId; return z === 'utc' || /^(etc\/)?(utc|gmt)$/i.test(z) ? 'UTC' : z; } catch { throw new RangeError(`Invalid time zone specified: ${t}`); }
}
const two = (n) => `${n}`.padStart(2, '0');
// ("Metazones": the names that several places share.)
const ZONES = { __proto__: null };
for (const l of ['Europe_Eastern=Europe/Bucharest Europe/Chisinau Europe/Athens Europe/Sofia Europe/Kiev Europe/Kyiv Europe/Helsinki Europe/Riga Europe/Tallinn Europe/Vilnius Europe/Mariehamn Asia/Nicosia Asia/Beirut Africa/Cairo',
  'Europe_Central=Europe/Berlin Europe/Paris Europe/Rome Europe/Madrid Europe/Vienna Europe/Budapest Europe/Warsaw Europe/Prague Europe/Brussels Europe/Amsterdam Europe/Zurich Europe/Belgrade Europe/Zagreb Europe/Ljubljana Europe/Bratislava Europe/Copenhagen Europe/Stockholm Europe/Oslo Europe/Luxembourg Europe/Malta Europe/Tirane Europe/Sarajevo Europe/Skopje Europe/Podgorica Europe/Monaco Europe/Andorra Europe/San_Marino Europe/Vaduz Europe/Vatican',
  'Europe_Western=Europe/Lisbon Atlantic/Canary Atlantic/Madeira', 'GMT=Europe/London Europe/Dublin Atlantic/Reykjavik Africa/Abidjan', 'Moscow=Europe/Moscow Europe/Simferopol', 'America_Eastern=America/New_York America/Toronto America/Detroit', 'America_Central=America/Chicago America/Winnipeg', 'America_Mountain=America/Denver America/Edmonton', 'America_Pacific=America/Los_Angeles America/Vancouver',
  'Japan=Asia/Tokyo', 'China=Asia/Shanghai', 'India=Asia/Kolkata Asia/Calcutta', 'Israel=Asia/Jerusalem', 'Gulf=Asia/Dubai', 'Australia_Eastern=Australia/Sydney Australia/Melbourne']) { const [m, z] = l.split('='); for (const k of z.split(' ')) ZONES[k] = m; }
/** Is it summer time there now? (The offset is bigger than the smaller one of this year.) */
function summer(z) { const at = (m) => z.with({ month: m, day: 1 }).offsetNanoseconds; return z.offsetNanoseconds > Math.min(at(1), at(7)); }
function zoneText(s, z, kind) {
  const { d } = s, m = Math.round(z.offsetNanoseconds / 6e10), a = Math.abs(m), long = /^long/.test(kind);
  if (!/Offset$/.test(kind)) {
    if (s.timeZone === 'UTC') return d.z.u[long ? 0 : 1];
    const meta = d.z.m[ZONES[s.timeZone]], names = meta?.[long ? 0 : 1], k = /Generic$/.test(kind) ? 'generic' : summer(z) ? 'daylight' : 'standard';
    if (names && names[k] !== undefined) return names[k];
  }
  if (m === 0) return d.z.o;
  const [plus, minus] = d.z.h.split(';'), t = (m < 0 ? minus : plus).replace('mm', two(a % 60)), h = Math.floor(a / 60);
  return d.z.g.replace('{0}', long ? t.replace(/HH?/, two(h)) : a % 60 ? t.replace(/HH?/, h) : t.replace(/HH?/, h).replace(/\D?\d\d$/, ''));
}

// (The narrow spaces of CLDR are written as plain ones, as everywhere on the web: many pages cut these texts at their spaces.)
// A pattern is made of letters: "EEEE, d MMMM y". What was asked for becomes such letters too, and the nearest pattern of CLDR is taken (UTS 35,
// "Matching Skeletons"); what it has not is put next to it.

const LETTER = { c: 'E', L: 'M', K: 'h', k: 'H', b: 'B', a: 'a', v: 'z', O: 'z' }, fieldLetter = (c) => LETTER[c] ?? c;
const skeletons = new WeakMap();
function skeletonsOf(d) {
  let l = skeletons.get(d);
  if (l === undefined) {
    l = Object.entries(d.f).map(([k, pattern]) => ({ w: widths(k), pattern }));
    // (The patterns of the styles count too.)
    for (const p of [...d.df, ...d.tf.slice(2)]) { const w = {}; for (const [c, n] of lettersIn(p)) if (c !== 'a') w[fieldLetter(c)] = n; if (!l.some((x) => JSON.stringify(x.w) === JSON.stringify(w))) l.push({ w, pattern: p }); }
    for (const [k, p] of [['G', 'G'], ['s', 's'], ['m', 'm'], ['MMM', 'LLL'], ['MMMM', 'LLLL'], ['S', 'S'], ['z', 'z'], ['B', 'B']]) if (!l.some((x) => JSON.stringify(x.w) === JSON.stringify(widths(k)))) l.push({ w: widths(k), pattern: p });
    skeletons.set(d, l);
  }
  return l;
}
function widths(t) { const w = {}; for (const m of t.matchAll(/([A-Za-z])\1*/g)) w[fieldLetter(m[1])] = m[0].length; return w; }
/** The runs of letters of a pattern outside quotes. */
const lettersIn = (p) => [...p.replace(/'[^']*'/g, '').matchAll(/([A-Za-z])\1*/g)].map((m) => [m[1], m[0].length]);
const textual = (f, n) => (f === 'M' || f === 'E' || f === 'G' ? n > 2 || f !== 'M' : false);
function nearest(d, want) {
  let best = null, least = Infinity;
  for (const x of skeletonsOf(d)) {
    let far = 0;
    for (const f in x.w) if (want[f] === undefined) far += 0x10000;
    for (const f in want) { const n = x.w[f]; if (n === undefined) far += 0x1000; else if (n !== want[f]) far += textual(f, n) !== textual(f, want[f]) ? 0x100 : Math.abs(n - want[f]); }
    if (far < least) { least = far; best = x; }
  }
  return least < 0x10000 ? best : null;
}
function adjusted(x, want, exact) {
  return x.pattern.replace(/'[^']*'|([A-Za-z])\1*/g, (run, c) => {
    if (c === undefined) return run;
    const f = fieldLetter(c), n = want[f];
    if (n === undefined || exact) return run;
    if (f === 'h' || f === 'H') return x.w[f] === n && x.w.m === want.m ? run : c.repeat(n);
    if (f === 'm' || f === 's') return run;
    const l = f === 'E' && n < 3 ? 3 : n;
    if (x.w[f] === l || textual(f, run.length) !== textual(f, l) || (textual(f, run.length) && !textual(f, x.w[f] ?? l))) return run;
    return c.repeat(l);
  });
}
const NAMES = { G: 'Era', y: 'Year', M: 'Month', E: 'Day-Of-Week', d: 'Day', h: 'Hour', H: 'Hour', m: 'Minute', s: 'Second', z: 'Timezone' }, SAID = { G: 'era', y: 'year', M: 'month', E: 'weekday', d: 'day', h: 'hour', H: 'hour', m: 'minute', s: 'second', z: 'timeZoneName' };
function patternFor(d, want) {
  const keys = Object.keys(want);
  if (keys.length === 0) return '';
  const day = keys.filter((f) => 'GyMEd'.includes(f)), time = keys.filter((f) => !'GyMEd'.includes(f));
  const only = (l) => Object.fromEntries(l.map((f) => [f, want[f]])), found = nearest(d, want);
  const fits = (x, w) => Object.keys(w).every((f) => x.w[f] !== undefined), same = (x, w) => Object.keys(w).every((f) => x.w[f] === w[f]);
  if (found && fits(found, want)) return adjusted(found, want, same(found, want));
  if (day.length && time.length) {
    const i = want.M === 4 ? (want.E ? 0 : 1) : want.M === 3 ? 2 : 3;
    return (i < 2 ? d.at : d.dt)[i].replace('{1}', patternFor(d, only(day))).replace('{0}', patternFor(d, only(time)));
  }
  // One thing after another, beginning with the pattern that has the most.
  let left = { ...want }, x = found ?? { w: {}, pattern: '' }, out = adjusted(x, want, Object.keys(x.w).every((f) => x.w[f] === want[f]));
  for (const f in x.w) delete left[f];
  for (const f of 'GyMEdhHmsSz') {
    if (left[f] === undefined) continue;
    const one = nearest(d, { [f]: left[f] }), part = one && fits(one, { [f]: 1 }) ? adjusted(one, { [f]: left[f] }, false) : f.repeat(left[f]);
    if (f === 'S') { out = out.replace(/(s+)/, `$1'${d.n.s[0]}'${part}`); continue; }
    out = out === '' ? part : (d.ai[NAMES[f]] ?? '{0} {1}').replace('{0}', out).replace('{1}', part).replace('{2}', `'${d.fn[SAID[f]][0]}'`);
  }
  return out;
}
/** The letters of what was asked for. */
function wanted(s) {
  const w = {}, size = { narrow: 5, short: 3, long: 4, numeric: 1, '2-digit': 2 }, h12 = s.hourCycle === 'h12' || s.hourCycle === 'h11';
  if (s.era) w.G = size[s.era]; if (s.year) w.y = size[s.year]; if (s.month) w.M = size[s.month]; if (s.weekday) w.E = size[s.weekday]; if (s.day) w.d = size[s.day];
  if (s.hour) w[h12 ? 'h' : 'H'] = size[s.hour]; if (s.minute) w.m = size[s.minute]; if (s.second) w.s = size[s.second]; if (s.fractionalSecondDigits) w.S = s.fractionalSecondDigits;
  if (s.dayPeriod && (h12 || !s.hour)) w.B = size[s.dayPeriod]; if (s.timeZoneName) w.z = 1;
  return w;
}
/** The hours of a pattern by the clock that was asked for. */
function clocked(p, s) {
  const h12 = s.hourCycle === 'h12' || s.hourCycle === 'h11';
  if (h12 === (s.usual === 'h12')) return p;
  return h12 ? p.replace(/H+/, 'h').replace(/(h[^a-zA-Z]*m+(?:[^a-zA-Z]*s+)?)/, '$1\u00a0a') : p.replace(/h+/, 'HH').replace(/[\s\u00a0\u202f]*a/, '');
}
const found_ = new WeakMap();
function patternOf(s) {
  if (s.pattern !== undefined) return s.pattern;
  const { d } = s;
  if (!s.dateStyle && !s.timeStyle) {
    // (Pages make the same format again for every row.)
    const want = wanted(s), key = Object.keys(want).map((k) => k + want[k]).join('');
    let l = found_.get(d);
    if (l === undefined) found_.set(d, l = new Map());
    let p = l.get(key);
    if (p === undefined) l.set(key, p = patternFor(d, want));
    return (s.pattern = p);
  }
  const i = STYLES.indexOf(s.dateStyle), j = STYLES.indexOf(s.timeStyle), time = j < 0 ? '' : clocked(d.tf[j], s);
  return (s.pattern = i < 0 ? time : j < 0 ? d.df[i] : d.at[i].replace('{1}', d.df[i]).replace('{0}', time));
}
/** The moment in the time zone of the format. */
function momentOf(s, v) {
  const t = v === undefined ? Math.floor(hNow()) : branded(v) ? NaN : v;
  const plain = v !== undefined && typeof v === 'object' && v !== null ? Object.prototype.toString.call(v) : '';
  if (plain.startsWith('[object Temporal.')) return temporalFields(v, plain, s);
  const ms = typeof t === 'object' && t !== null ? +t : Number(t);
  if (!(Math.abs(ms) <= 8.64e15)) throw new RangeError('Invalid time value');
  return Temporal.Instant.fromEpochMilliseconds(Math.trunc(ms)).toZonedDateTimeISO(s.timeZone);
}
/** The part of the day, with words ("dimineața"); CLDR names them, the hours are theirs by language. */
function dayPart(d, z, w) {
  const p = d.p[w], h = z.hour, has = (k) => p[k] !== undefined;
  if (z.minute === 0 && h === 12 && has('noon')) return p.noon;
  if (z.minute === 0 && h === 0 && has('midnight')) return p.midnight;
  const early = has('morning1') && d.q && !has('night1') ? 0 : 5;
  const k = h < early ? 'night1' : h < 12 ? 'morning1' : h < 18 ? 'afternoon1' : h < 22 ? 'evening1' : 'night1';
  return p[k] ?? p[h < 12 ? 'am' : 'pm'];
}
function written(s, z, pattern) {
  const { d } = s, out = [], size = (n) => (n === 5 ? 2 : n === 4 ? 0 : 1);
  for (const m of pattern.matchAll(/'([^']*)'|([A-Za-z])\2*|[^A-Za-z']+/g)) {
    const [run, quoted, c] = m, n = run.length;
    if (c === undefined) { out.push({ type: 'literal', value: quoted === undefined ? run.replace(/[\u2009\u202f]/g, ' ') : quoted === '' ? "'" : quoted }); continue; }
    const add = (type, value) => out.push({ type, value: `${value}` }), num = (v) => (n === 2 ? two(v) : v);
    switch (c) {
      case 'G': add('era', d.e[n === 5 ? 2 : n === 4 ? 0 : 1][z.year > 0 ? 1 : 0]); break;
      case 'y': case 'Y': { const y = s.era || z.year > 0 ? (z.year > 0 ? z.year : 1 - z.year) : z.year; add('year', n === 2 ? two(Math.abs(y) % 100) : y); break; }
      case 'M': case 'L': add('month', n > 2 ? (c === 'M' ? d.m : d.M)[size(n)][z.month - 1] : num(z.month)); break;
      case 'd': add('day', num(z.day)); break;
      case 'E': case 'c': add('weekday', (c === 'E' ? d.w : d.W)[size(n)][z.dayOfWeek - 1]); break;
      case 'a': add('dayPeriod', d.p[size(n)][z.hour < 12 ? 'am' : 'pm'].replace(/\u202f/g, ' ')); break;
      case 'B': case 'b': add('dayPeriod', dayPart(d, z, size(s.dayPeriod === 'long' ? 4 : s.dayPeriod === 'narrow' ? 5 : 3))); break;
      case 'h': case 'K': add('hour', num(s.hourCycle === 'h11' ? z.hour % 12 : z.hour % 12 || 12)); break;
      case 'H': case 'k': add('hour', num(s.hourCycle === 'h24' ? z.hour || 24 : z.hour)); break;
      case 'm': add('minute', num(z.minute)); break;
      case 's': add('second', num(z.second)); break;
      case 'S': add('fractionalSecond', `${z.millisecond}`.padStart(3, '0').slice(0, n)); break;
      case 'z': case 'v': case 'O': if (z.offsetNanoseconds !== undefined) add('timeZoneName', zoneText(s, z, s.timeZoneName ?? (n === 4 ? 'long' : 'short'))); break;
      default: break;
    }
  }
  return glue(out);
}
const dateParts = (s, v) => written(s, momentOf(s, v), patternOf(s));
function temporalFields(v, tag, s) {
  if (tag === '[object Temporal.Instant]') return v.toZonedDateTimeISO(s.timeZone);
  if (tag === '[object Temporal.ZonedDateTime]') throw new TypeError('Use toLocaleString for a ZonedDateTime');
  const d = { year: 1970, month: 1, day: 1, hour: 0, minute: 0, second: 0, millisecond: 0 };
  for (const k in d) if (v[k] !== undefined) d[k] = v[k];
  d.dayOfWeek = new Temporal.PlainDate(d.year, d.month, d.day).dayOfWeek;
  return d;
}
/** From … to: what is the same is said once (the interval patterns of CLDR, by the biggest thing that differs). */
function rangeParts(s, a, b) {
  const { d } = s, x = momentOf(s, a), y = momentOf(s, b), as = (l, source) => l.map((p) => ({ ...p, source }));
  const pattern = patternOf(s), plain = written(s, x, pattern), has = new Set(lettersIn(pattern).map(([c]) => fieldLetter(c)));
  const moved = x.year !== y.year || x.month !== y.month || x.day !== y.day, hours = [...has].every((f) => !'GyMEd'.includes(f));
  if (join(plain) === join(written(s, y, pattern)) && !(moved && hours)) return as(plain, 'shared');
  const differs = x.year !== y.year ? 'y' : x.month !== y.month ? 'M' : x.day !== y.day ? 'd' : (x.hour < 12) !== (y.hour < 12) && has.has('h') ? 'a' : x.hour !== y.hour ? (has.has('h') ? 'h' : 'H') : x.minute !== y.minute ? 'm' : 's';
  const w = {}; for (const [c, n] of lettersIn(pattern)) if (c !== 'a') w[fieldLetter(c)] = n;
  const day = 'GyMEd', inDay = day.includes(differs), dates = Object.fromEntries(Object.entries(w).filter(([f]) => day.includes(f))), time = Object.fromEntries(Object.entries(w).filter(([f]) => !day.includes(f)));
  const timed = Object.keys(time).length > 0, dated = Object.keys(dates).length > 0;
  const interval = (want) => {
    let best = null, least = Infinity;
    for (const k in d.i) {
      if (typeof d.i[k] === 'string') continue;
      const v = widths(k);
      let far = 0;
      for (const f of new Set([...Object.keys(v), ...Object.keys(want)])) far += v[f] === undefined || want[f] === undefined ? 1e6 : textual(f, v[f]) !== textual(f, want[f]) ? 1e6 : Math.abs(v[f] - want[f]);
      if (far < least) { least = far; best = { w: v, of: d.i[k] }; }
    }
    if (least >= 1e6) return null;
    const p = best.of[differs] ?? (differs === 'H' || differs === 'h' ? best.of.a : undefined);
    return p === undefined ? null : adjusted({ w: { ...best.w, h: undefined, H: undefined }, pattern: p }, { ...want, h: undefined, H: undefined }, false);
  };
  /** An interval pattern is cut where a letter comes back. */
  const halves = (p) => { const seen = new Set(); for (const m of p.matchAll(/'[^']*'|([A-Za-z])\1*/g)) { if (m[1] === undefined) continue; const f = fieldLetter(m[1]); if (seen.has(f)) return [p.slice(0, m.index), p.slice(m.index)]; seen.add(f); } return [p, '']; };
  const both = (p) => { const [p1, p2] = halves(p), l = written(s, x, p1), last = l.at(-1), tail = last && last.type === 'literal' ? [l.pop()] : []; return [...as(l, 'startRange'), ...as(tail, 'shared'), ...as(written(s, y, p2), 'endRange')]; };
  const between = d.i.intervalFormatFallback.replace(/\{\d\}/g, '').replace(/[\u2009\u202f]/g, ' ');
  const whole = (p) => glue([...as(written(s, x, p), 'startRange'), { type: 'literal', value: between, source: 'shared' }, ...as(written(s, y, p), 'endRange')]);
  if (inDay && !timed) { const p = interval(dates); return glue(p === null ? whole(pattern) : both(p)); }
  if (!inDay && timed) {
    const p = interval(time);
    if (p === null) return whole(pattern);
    if (!dated) return glue(both(p));
    // The day once, then the hours.
    const i = w.M === 4 ? (w.E ? 0 : 1) : w.M === 3 ? 2 : 3, frame = (s.dateStyle ? d.dt[STYLES.indexOf(s.dateStyle)] : d.dt[i]), p1 = s.dateStyle ? d.df[STYLES.indexOf(s.dateStyle)] : patternFor(d, dates);
    return glue(frame.split(/(\{\d\})/).flatMap((t) => (t === '{1}' ? as(written(s, x, p1), 'shared') : t === '{0}' ? both(p) : as(written(s, x, t), 'shared'))));
  }
  // Hours of different days need the days.
  return whole(dated ? pattern : d.dt[3].replace('{1}', patternFor(d, { y: 1, M: 1, d: 1 })).replace('{0}', pattern));
}
class DateTimeFormat {
  constructor(locales = undefined, options = undefined) { return dateFormat(new.target ? this : oCreate(DateTimeFormat.prototype), locales, options, 'any', 'date'); }
  get format() { const s = S(this); return bound(s, (d) => join(dateParts(s, d))); }
  formatToParts(d) { return dateParts(S(this), d); }
  formatRange(a, b) { return join(this.formatRangeToParts(a, b)); }
  formatRangeToParts(a, b) { const s = S(this); if (a === undefined || b === undefined) throw new TypeError('Two dates are needed'); return rangeParts(s, a, b); }
  resolvedOptions() {
    const s = S(this), r = { locale: s.locale, calendar: 'gregory', numberingSystem: 'latn', timeZone: s.timeZone };
    if (s.hour || s.timeStyle) { r.hourCycle = s.hourCycle; r.hour12 = s.hourCycle === 'h12' || s.hourCycle === 'h11'; }
    if (s.dateStyle || s.timeStyle) { for (const k of ['dateStyle', 'timeStyle']) if (s[k] !== undefined) r[k] = s[k]; return r; }
    // (What the pattern really has.)
    const has = Object.fromEntries(lettersIn(patternOf(s)).map(([c, n]) => [fieldLetter(c), n]));
    for (const [k, f] of [['weekday', 'E'], ['era', 'G'], ['year', 'y'], ['month', 'M'], ['day', 'd'], ['dayPeriod', 'B'], ['hour', s.hourCycle === 'h12' || s.hourCycle === 'h11' ? 'h' : 'H'], ['minute', 'm'], ['second', 's']]) if (s[k] !== undefined) r[k] = NUMERIC.includes(s[k]) && has[f] < 3 ? (has[f] === 2 ? '2-digit' : 'numeric') : s[k];
    for (const k of ['fractionalSecondDigits', 'timeZoneName']) if (s[k] !== undefined) r[k] = s[k];
    return r;
  }
}
service(DateTimeFormat, 'DateTimeFormat');

// ---- time gone by, durations

const WIDTH = { long: 0, short: 1, narrow: 2 };
class RelativeTimeFormat {
  constructor(locales = undefined, options = undefined) {
    if (!new.target) throw new TypeError("Constructor Intl.RelativeTimeFormat requires 'new'");
    const o = optionsArg(options), locale = pickLocale(locales);
    brand(this, { locale, style: opt(o, 'style', ['long', 'short', 'narrow'], 'long'), numeric: opt(o, 'numeric', ['always', 'auto'], 'always'), f: S(new NumberFormat(locale)) });
  }
  format(value, unit) { return join(this.formatToParts(value, unit)); }
  formatToParts(value, unit) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this), { d } = s.f, n = Number(value), u = str(unit).replace(/s$/, '');
    if (!Object.hasOwn(d.r, u)) throw new RangeError(`Invalid unit argument for format() '${str(unit)}'`);
    if (!Number.isFinite(n)) throw new RangeError('Invalid number');
    const [near, past, future] = d.r[u][WIDTH[s.style]];
    if (s.numeric === 'auto' && near[Object.is(n, -0) ? 0 : n] !== undefined) return [{ type: 'literal', value: near[Object.is(n, -0) ? 0 : n] }];
    const [w, f] = digitText(s.f, Math.abs(n)), word = pluralWord(d, w, f);
    return fill(formOf(n < 0 || Object.is(n, -0) ? past : future, word), numberParts(s.f, Math.abs(n)).map((p) => ({ ...p, unit: u })));
  }
  resolvedOptions() { const s = S(this); return { locale: s.locale, style: s.style, numeric: s.numeric, numberingSystem: 'latn' }; }
}
service(RelativeTimeFormat, 'RelativeTimeFormat');

const SPANS = ['years', 'months', 'weeks', 'days', 'hours', 'minutes', 'seconds', 'milliseconds', 'microseconds', 'nanoseconds'], CLOCK = ['hours', 'minutes', 'seconds'], SMALL = ['milliseconds', 'microseconds', 'nanoseconds'];
/** A duration: an object like `{ hours: 1 }`, a `Temporal.Duration`, or its text ("PT1H"). */
function spans(v) {
  if (typeof v === 'string') v = Temporal.Duration.from(v);
  if (typeof v !== 'object' || v === null) throw new TypeError('not a duration');
  const r = {};
  let any = false, sign = 0;
  for (const k of SPANS) { const x = v[k]; if (x === undefined) { r[k] = 0; continue; } any = true; const n = Number(x); if (!Number.isInteger(n)) throw new RangeError(`${k} is not a whole number`); if (n !== 0) { if (sign !== 0 && Math.sign(n) !== sign) throw new RangeError('The parts of a duration have one sign'); sign = Math.sign(n); } r[k] = n; }
  if (!any) throw new TypeError('not a duration');
  return [r, sign];
}
class DurationFormat {
  constructor(locales = undefined, options = undefined) {
    if (!new.target) throw new TypeError("Constructor Intl.DurationFormat requires 'new'");
    if (options !== undefined && (typeof options !== 'object' || options === null)) throw new TypeError('The options are not an object');
    const o = optionsArg(options), locale = pickLocale(locales), s = { locale, d: known(locale), style: opt(o, 'style', ['long', 'short', 'narrow', 'digital'], 'short'), of: {} };
    let before = '';
    for (const k of SPANS) {
      const small = SMALL.includes(k), clock = CLOCK.includes(k), own = opt(o, k, clock ? [...TEXT, ...NUMERIC] : small ? [...TEXT, 'numeric'] : TEXT, undefined);
      let style = own, show = 'always';
      if (style === undefined) {
        if (s.style === 'digital') { if (!clock) show = 'auto'; style = clock || small ? 'numeric' : 'short'; } else if (['fractional', 'numeric', '2-digit'].includes(before)) { if (k !== 'minutes' && k !== 'seconds') show = 'auto'; style = 'numeric'; } else { show = 'auto'; style = s.style; }
      }
      if (style === 'numeric' && small) { style = 'fractional'; show = 'auto'; }
      show = opt(o, `${k}Display`, ['auto', 'always'], show);
      if (show === 'always' && style === 'fractional') throw new RangeError(`${k} cannot always be shown`);
      if (before === 'fractional' && style !== 'fractional') throw new RangeError(`${k} has another style than what is before it`);
      if (['numeric', '2-digit'].includes(before)) { if (!['fractional', 'numeric', '2-digit'].includes(style)) throw new RangeError(`${k} has another style than what is before it`); if (k === 'minutes' || k === 'seconds') style = '2-digit'; }
      s.of[k] = { style, show };
      before = style;
    }
    s.fraction = digits(o, 'fractionalDigits', 0, 9, undefined);
    brand(this, s);
  }
  format(duration) { return join(this.formatToParts(duration)); }
  formatToParts(duration) {
    const s = S(this), [r, sign] = spans(duration), groups = [];
    let minus = sign < 0, clock = null;
    for (let i = 0; i < SPANS.length; i++) {
      const k = SPANS[i], { style, show } = s.of[k], unit = k.slice(0, -1);
      if (style === 'fractional') break;
      let value = Math.abs(r[k]), o = {}, last = false;
      // What is smaller than it, as decimals.
      if (i >= 6 && i < 9 && s.of[SPANS[i + 1]].style === 'fractional') {
        const step = 10 ** (9 - 3 * (i - 6)), rest = SPANS.slice(i + 1).reduce((t, x) => t * win.BigInt(1000) + win.BigInt(Math.abs(r[x])), win.BigInt(0)), whole = win.BigInt(value) * win.BigInt(step) + rest, f = `${whole % win.BigInt(step)}`.padStart(9 - 3 * (i - 6), '0');
        value = `${whole / win.BigInt(step)}.${f}`;
        o = { maximumFractionDigits: s.fraction ?? 9, minimumFractionDigits: s.fraction ?? 0, roundingMode: 'trunc' };
        last = true;
      }
      const none = +value === 0, seconds = k === 'minutes' && clock !== null && (s.of.seconds.show === 'always' || ['seconds', ...SMALL].some((x) => r[x] !== 0));
      if (none && show === 'auto' && !seconds) { if (last) break; continue; }
      const numeric = style === 'numeric' || style === '2-digit', f = S(new NumberFormat(s.locale, { ...o, ...(numeric ? { useGrouping: false, minimumIntegerDigits: style === '2-digit' ? 2 : 1 } : { style: 'unit', unit, unitDisplay: style }), signDisplay: minus ? 'auto' : 'never' }));
      const cut = last ? value.replace(/(\.\d*)$/, (t) => t.slice(0, 1 + (s.fraction ?? 9))) : value, l = numberParts(f, minus ? (+cut === 0 ? -0 : -cut) : +cut).map((p) => ({ ...p, unit }));
      minus = false;
      if (numeric && clock !== null) clock.push({ type: 'literal', value: ':' }, ...l); else { groups.push(l); clock = numeric ? l : null; }
      if (last) break;
    }
    const width = s.style === 'digital' ? 1 : WIDTH[s.style];
    return listed(s.d.l[2][width], groups);
  }
  resolvedOptions() { const s = S(this), r = { locale: s.locale, numberingSystem: 'latn', style: s.style }; for (const k of SPANS) { r[k] = s.of[k].style === 'fractional' ? 'numeric' : s.of[k].style; r[`${k}Display`] = s.of[k].show; } if (s.fraction !== undefined) r.fractionalDigits = s.fraction; return r; }
}
service(DurationFormat, 'DurationFormat');

// ---- lists, sorting, words

/** Groups of parts put together by the patterns for two, the first, the middle ones, the last. */
function listed([pair, start, middle, end], l) {
  if (l.length < 2) return l[0] ?? [];
  if (l.length === 2) return fill(pair, l[0], l[1]);
  let out = fill(end, l.at(-2), l.at(-1));
  for (let i = l.length - 3; i >= 0; i--) out = fill(i === 0 ? start : middle, l[i], out);
  return out;
}
class ListFormat {
  constructor(locales = undefined, options = undefined) {
    if (!new.target) throw new TypeError("Constructor Intl.ListFormat requires 'new'");
    const o = optionsArg(options), locale = pickLocale(locales);
    brand(this, { locale, d: known(locale), type: opt(o, 'type', ['conjunction', 'disjunction', 'unit'], 'conjunction'), style: opt(o, 'style', ['long', 'short', 'narrow'], 'long') });
  }
  format(list) { return join(this.formatToParts(list)); }
  formatToParts(list) {
    const s = S(this), l = list === undefined ? [] : Array.from(list, (x) => { if (typeof x !== 'string') throw new TypeError('The list has something that is not text'); return [{ type: 'element', value: x }]; });
    const out = listed(s.d.l[{ conjunction: 0, disjunction: 1, unit: 2 }[s.type]][WIDTH[s.style]], l), at = out.length - 2;
    // (Spanish: "y" before the same sound is "e", "o" is "u".)
    if (s.locale.startsWith('es') && at > 0) out[at].value = /^\s*(?:i|hi(?!e|a))/i.test(out[at + 1].value) ? out[at].value.replace(/ y $/, ' e ') : /^\s*(?:h?o|8|11\b)/i.test(out[at + 1].value) ? out[at].value.replace(/ o $/, ' u ') : out[at].value;
    return out;
  }
  resolvedOptions() { const s = S(this); return { locale: s.locale, type: s.type, style: s.style }; }
}
service(ListFormat, 'ListFormat');

// The Romanian letters with their place right after the plain ones.
const RO_LETTERS = { ă: ['a', 1], â: ['a', 2], î: ['i', 1], ș: ['s', 1], ş: ['s', 1], ț: ['t', 1], ţ: ['t', 1] };
/** [letters, accents, case] of a text: compared in this order. */
function sortKey(t, ro, numeric) {
  const main = [], accents = [], cases = [];
  const text = t.normalize('NFC');
  for (let i = 0; i < text.length; i++) {
    let c = text[i];
    if (numeric && c >= '0' && c <= '9') { let j = i; while (text[j] >= '0' && text[j] <= '9') j++; const n = text.slice(i, j).replace(/^0+(?=\d)/, ''); main.push([2, n.length, n]); accents.push(0); cases.push(0); i = j - 1; continue; }
    const low = c.toLowerCase(), own = ro && RO_LETTERS[low];
    if (own) { main.push([3, own[0], own[1]]); accents.push(0); } else {
      const d = low.normalize('NFD'), b = d[0];
      const group = /\p{L}/u.test(b) ? 3 : b >= '0' && b <= '9' ? 2 : /\s/.test(b) ? 0 : 1;
      main.push(group === 2 ? [2, 1, b] : [group, b, 0]);
      accents.push(d.length > 1 ? d.charCodeAt(1) : 0);
    }
    cases.push(c === low ? 0 : 1);
  }
  return [main, accents, cases];
}
const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
function collate(a, b, s) {
  const x = sortKey(a, /^(?:ro|mo)/.test(s.locale), s.numeric), y = sortKey(b, /^(?:ro|mo)/.test(s.locale), s.numeric);
  const skip = (k) => (s.ignorePunctuation ? k[0].filter((m) => m[0] > 1) : k[0]), p = skip(x), q = skip(y);
  for (let i = 0; i < p.length && i < q.length; i++) for (let j = 0; j < 3; j++) { const c = cmp(p[i][j], q[i][j]); if (c) return c; }
  if (p.length !== q.length) return cmp(p.length, q.length);
  if (s.sensitivity === 'variant' || s.sensitivity === 'accent') for (let i = 0; i < x[1].length; i++) { const c = cmp(x[1][i], y[1][i] ?? 0); if (c) return c; }
  if (s.sensitivity === 'variant' || s.sensitivity === 'case') for (let i = 0; i < x[2].length; i++) { const c = cmp(x[2][i], y[2][i] ?? 0); if (c) return s.caseFirst === 'upper' ? -c : c; }
  return 0;
}
class Collator {
  constructor(locales = undefined, options = undefined) {
    const o = optionsArg(options), s = { locale: pickLocale(locales) };
    s.usage = opt(o, 'usage', ['sort', 'search'], 'sort');
    s.numeric = o.numeric === undefined ? localeList(locales).some((l) => /-u-.*\bkn(-true)?\b/.test(l)) : !!o.numeric;
    s.caseFirst = opt(o, 'caseFirst', ['upper', 'lower', 'false'], 'false');
    s.sensitivity = opt(o, 'sensitivity', ['base', 'accent', 'case', 'variant'], 'variant');
    s.ignorePunctuation = !!o.ignorePunctuation;
    return brand(new.target ? this : oCreate(Collator.prototype), s);
  }
  get compare() { const s = S(this); return bound(s, (a, b) => collate(str(a), str(b), s)); }
  resolvedOptions() { const s = S(this); return { locale: s.locale, usage: s.usage, sensitivity: s.sensitivity, ignorePunctuation: s.ignorePunctuation, collation: 'default', numeric: s.numeric, caseFirst: s.caseFirst }; }
}
service(Collator, 'Collator');

const SEGMENTS = {
  grapheme: /\r\n|\p{RI}\p{RI}|\p{Emoji}(?:\p{EMod}|️⃣?|[\u{e0020}-\u{e007f}]+)?(?:‍\p{Emoji}(?:\p{EMod}|️)?)+|[^\r\n][\p{M}‍️\p{EMod}]*|[\r\n]/gu,
  word: /(?:\p{N}+(?:[.,]\p{N}+)+|[\p{L}\p{N}\p{M}_]+(?:['’.](?=\p{L})[\p{L}\p{N}\p{M}_]+)*)|\s+|[^\p{L}\p{N}\p{M}_\s]/gu, sentence: /[^.!?…]*[.!?…]+["”’)\]]*\s*|[^.!?…]+$/gu,
};
class Segmenter {
  constructor(locales = undefined, options = undefined) { if (!new.target) throw new TypeError("Constructor Intl.Segmenter requires 'new'"); brand(this, { locale: pickLocale(locales), granularity: opt(optionsArg(options), 'granularity', ['grapheme', 'word', 'sentence'], 'grapheme') }); }
  segment(text) {
    const s = S(this), input = str(text), all = [...input.matchAll(SEGMENTS[s.granularity])].map((m) => ({ segment: m[0], index: m.index, input, ...(s.granularity === 'word' && { isWordLike: /[\p{L}\p{N}]/u.test(m[0]) }) }));
    return { containing(i = 0) { const n = Math.trunc(+i) || 0; return all.find((x) => n >= x.index && n < x.index + x.segment.length); }, [Symbol.iterator]: () => all[Symbol.iterator]() };
  }
  resolvedOptions() { const s = S(this); return { locale: s.locale, granularity: s.granularity }; }
}
service(Segmenter, 'Segmenter');

class DisplayNames {
  constructor(locales, options) {
    if (!new.target) throw new TypeError("Constructor Intl.DisplayNames requires 'new'");
    if (arguments.length < 2 || options === undefined) throw new TypeError('The options are needed');
    const o = optionsArg(options), style = opt(o, 'style', ['narrow', 'short', 'long'], 'long'), type = opt(o, 'type', ['language', 'region', 'script', 'currency', 'calendar', 'dateTimeField'], undefined), locale = pickLocale(locales);
    if (type === undefined) throw new TypeError('Required option "type" must not be undefined');
    brand(this, { locale, d: known(locale), type, fallback: opt(o, 'fallback', ['code', 'none'], 'code'), style, dialect: opt(o, 'languageDisplay', ['dialect', 'standard'], 'dialect') });
  }
  of(code) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), { d } = s, c = str(code), bad = () => { throw new RangeError(`Invalid argument to Intl.DisplayNames.prototype.of: ${c}`); };
    const short = (t, k) => (s.style === 'long' ? undefined : t[`${k}-alt-short`]) ?? t[k];
    let k = c, name;
    switch (s.type) {
      case 'region': if (!/^(?:[a-z]{2}|\d{3})$/i.test(c)) bad(); name = short(d.R, (k = upper(c))); break;
      case 'script': if (!/^[a-z]{4}$/i.test(c)) bad(); k = upper(c[0]) + lower(c.slice(1)); name = d.S[`${k}-alt-stand-alone`] ?? d.S[k]; break;
      case 'currency': if (!/^[a-z]{3}$/i.test(c)) bad(); k = upper(c); name = s.style === 'long' ? d.c[k]?.[0] : d.c[k]?.[s.style === 'narrow' ? 3 : 2] || d.c[k]?.[2] || (d.c[k] && k); break;
      case 'dateTimeField': if (!Object.hasOwn(d.fn, c)) bad(); name = d.fn[c][WIDTH[s.style]]; break;
      case 'calendar': if (!/^[a-z0-9]{3,8}(?:-[a-z0-9]{3,8})*$/i.test(c)) bad(); k = lower(c); break;
      default: {
        if (!/^[a-z]{2,3}(?:-|$)|^[a-z]{5,8}(?:-|$)/i.test(c) || /-u-|-x-|-t-/i.test(c)) bad();
        k = canonical(c);
        if (s.dialect === 'dialect' && short(d.L, k) !== undefined) { name = short(d.L, k); break; }
        const [l, ...more] = k.split('-');
        let base = short(d.L, l), rest = more;
        if (s.dialect === 'dialect' && more.length > 1 && short(d.L, `${l}-${more[0]}`) !== undefined) { base = short(d.L, `${l}-${more[0]}`); rest = more.slice(1); }
        if (base === undefined) break;
        const extra = rest.map((x) => (x.length === 4 ? d.S[x] : d.R[x]) ?? x);
        name = extra.length ? d.lp.localePattern.replace('{0}', base).replace('{1}', extra.reduce((a, b) => d.lp.localeSeparator.replace('{0}', a).replace('{1}', b))) : base;
      }
    }
    return name ?? (s.fallback === 'code' ? k : undefined);
  }
  resolvedOptions() { const s = S(this), r = { locale: s.locale, style: s.style, type: s.type, fallback: s.fallback }; if (s.type === 'language') r.languageDisplay = s.dialect; return r; }
}
service(DisplayNames, 'DisplayNames');
class Locale {
  constructor(tag, options = undefined) {
    if (typeof tag !== 'string' && typeof tag !== 'object' || tag === null) throw new TypeError('not a locale');
    const o = optionsArg(options), m = TAG.exec(canonical(branded(tag) && S(tag).tag ? S(tag).tag : tag));
    const language = opt(o, 'language', null, m[1]), script = opt(o, 'script', null, m[2]), region = opt(o, 'region', null, m[3]);
    brand(this, { tag: canonical([language, script, region].filter(Boolean).join('-') + (m[4] ?? '') + (m[5] ?? '')), language, script, region });
  }
  get language() { return S(this).language; } get script() { return S(this).script; } get region() { return S(this).region; }
  get baseName() { return bare(S(this).tag); } get calendar() { return undefined; } get numberingSystem() { return undefined; } get hourCycle() { return undefined; } get collation() { return undefined; } get numeric() { return false; } get caseFirst() { return undefined; }
  maximize() { return this; } minimize() { return this; } toString() { return S(this).tag; }
  getWeekInfo() { const us = S(this).region === 'US'; return { firstDay: us ? 7 : 1, weekend: [6, 7] }; }
}
oDefine(Locale.prototype, Symbol.toStringTag, { value: 'Intl.Locale', configurable: true });

{
  const Intl = {}, classes = { NumberFormat, DateTimeFormat, PluralRules, RelativeTimeFormat, DurationFormat, ListFormat, Collator, Segmenter, DisplayNames, Locale };
  // NumberFormat, DateTimeFormat and Collator can also be called without `new`.
  for (const k in classes) {
    const C = classes[k], callable = ['NumberFormat', 'DateTimeFormat', 'Collator'].includes(k);
    const V = callable ? new Proxy(function () {}, { apply: (_, self, a) => new C(...a), construct: (_, a, t) => rConstruct(C, a, t === V ? C : t), get: (t, p) => C[p], has: (t, p) => p in C, getPrototypeOf: () => Function.prototype, getOwnPropertyDescriptor: (t, p) => { const d = p === 'prototype' ? oGetDesc(t, p) : oGetDesc(C, p); return p === 'prototype' ? { ...d, value: undefined } : d && { ...d, configurable: true }; } }) : C;
    if (callable) oDefine(C.prototype, 'constructor', { value: V, writable: true, configurable: true });
    oDefine(Intl, k, { value: V, writable: true, configurable: true });
  }
  const plain = {
    getCanonicalLocales: (l) => localeList(l),
    supportedValuesOf(k) { const l = { calendar: ['gregory', 'iso8601'], collation: ['default'], currency: Object.keys(known('ro').c).sort(), numberingSystem: ['latn'], timeZone: ['Europe/Bucharest', 'Europe/Chisinau', 'UTC'], unit: Object.keys(known('en').u).filter((u) => !u.includes('-per-')).sort() }[str(k)]; if (!l) throw new RangeError(`Invalid key : ${str(k)}`); return l; },
  };
  for (const k in plain) oDefine(Intl, k, { value: plain[k], writable: true, configurable: true });
  oDefine(Intl, Symbol.toStringTag, { value: 'Intl', configurable: true });
  oDefine(win, 'Intl', { value: Intl, writable: true, configurable: true });

  const method = (o, name, f) => oDefine(o, name, { value: f, writable: true, configurable: true });
  const { valueOf: numberValue } = Number.prototype, { valueOf: bigValue } = win.BigInt.prototype, { getTime } = Date.prototype;
  method(Number.prototype, 'toLocaleString', { toLocaleString(l = undefined, o = undefined) { const n = rApply(numberValue, this, []); return join(numberParts(S(new NumberFormat(l, o)), n)); } }.toLocaleString);
  method(win.BigInt.prototype, 'toLocaleString', { toLocaleString(l = undefined, o = undefined) { const n = rApply(bigValue, this, []); return join(numberParts(S(new NumberFormat(l, o)), n)); } }.toLocaleString);
  const dates = (need, defaults) => function (l, o) { const t = rApply(getTime, this, []); const s = S(dateFormat(oCreate(DateTimeFormat.prototype), l, o, need, defaults)); return Number.isNaN(t) ? 'Invalid Date' : join(dateParts(s, t)); };
  const [all, day, hour] = [dates('any', 'all'), dates('date', 'date'), dates('time', 'time')];
  method(Date.prototype, 'toLocaleString', { toLocaleString(l = undefined, o = undefined) { return rApply(all, this, [l, o]); } }.toLocaleString);
  method(Date.prototype, 'toLocaleDateString', { toLocaleDateString(l = undefined, o = undefined) { return rApply(day, this, [l, o]); } }.toLocaleDateString);
  method(Date.prototype, 'toLocaleTimeString', { toLocaleTimeString(l = undefined, o = undefined) { return rApply(hour, this, [l, o]); } }.toLocaleTimeString);
  method(String.prototype, 'localeCompare', { localeCompare(that, l = undefined, o = undefined) { if (this === null || this === undefined) throw new TypeError('null or undefined'); return collate(str(this), str(that), S(new Collator(l, o))); } }.localeCompare);
}
}
