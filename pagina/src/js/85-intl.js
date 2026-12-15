// Intl (ECMA-402) for Romanian and English; other languages fall back to Romanian. The names and patterns are
// written by us after common usage; calendars other than the Gregorian one are not here.

// A block of its own: many of its names are used elsewhere too.
{
const { Temporal } = win;
const DEFAULT_LOCALE = 'ro-RO', NB = ' ';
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
const spoken = (t) => ['ro', 'en', 'mo'].includes(t.split('-')[0]);
const bare = (t) => t.replace(/-[a-z0-9]-.*$/, '');
const pickLocale = (v) => bare(localeList(v).find(spoken) ?? DEFAULT_LOCALE);
const isEn = (l) => l.startsWith('en');
const isUs = (l) => l === 'en' || l === 'en-US';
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

// ---- numbers

const CURRENCY_DIGITS = { JPY: 0, KRW: 0, CLP: 0, VND: 0, ISK: 0, HUF: 2, KWD: 3, BHD: 3, TND: 3, JOD: 3, OMR: 3, IQD: 0 };
const SYMBOLS = { USD: '$', EUR: '€', GBP: '£', JPY: '¥', INR: '₹', KRW: '₩', ILS: '₪', BRL: 'R$', CAD: 'CA$', AUD: 'A$', MXN: 'MX$', CNY: 'CN¥', VND: '₫', NZD: 'NZ$' };
const CURRENCY_NAMES = {
  ro: { RON: ['leu românesc', 'lei românești'], EUR: ['euro', 'euro'], USD: ['dolar american', 'dolari americani'], GBP: ['liră sterlină', 'lire sterline'], CHF: ['franc elvețian', 'franci elvețieni'], MDL: ['leu moldovenesc', 'lei moldovenești'] },
  en: { RON: ['Romanian leu', 'Romanian lei'], EUR: ['euro', 'euros'], USD: ['US dollar', 'US dollars'], GBP: ['British pound', 'British pounds'], CHF: ['Swiss franc', 'Swiss francs'], MDL: ['Moldovan leu', 'Moldovan lei'] },
};
const UNITS = {
  kilometer: ['km', 'kilometru', 'kilometri', 'kilometer'], meter: ['m', 'metru', 'metri', 'meter'], centimeter: ['cm', 'centimetru', 'centimetri', 'centimeter'], millimeter: ['mm', 'milimetru', 'milimetri', 'millimeter'],
  kilogram: ['kg', 'kilogram', 'kilograme', 'kilogram'], gram: ['g', 'gram', 'grame', 'gram'], liter: ['l', 'litru', 'litri', 'liter'], celsius: ['°C', 'grad Celsius', 'grade Celsius', 'degree Celsius'],
  second: ['s', 'secundă', 'secunde', 'second'], minute: ['min.', 'minut', 'minute', 'minute'], hour: ['h', 'oră', 'ore', 'hour'], day: ['zile', 'zi', 'zile', 'day'], week: ['săpt.', 'săptămână', 'săptămâni', 'week'],
  month: ['luni', 'lună', 'luni', 'month'], year: ['ani', 'an', 'ani', 'year'], byte: ['byte', 'byte', 'byți', 'byte'], kilobyte: ['kB', 'kilobyte', 'kilobyți', 'kilobyte'], megabyte: ['MB', 'megabyte', 'megabyți', 'megabyte'],
  gigabyte: ['GB', 'gigabyte', 'gigabyți', 'gigabyte'], percent: ['%', 'la sută', 'la sută', 'percent'],
};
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
class NumberFormat {
  constructor(locales = undefined, options = undefined) {
    const locale = pickLocale(locales), o = optionsArg(options), s = { number: true, locale };
    s.style = opt(o, 'style', ['decimal', 'percent', 'currency', 'unit'], 'decimal');
    const cur = opt(o, 'currency', null, undefined), unit = opt(o, 'unit', null, undefined);
    if (cur !== undefined && !/^[a-z]{3}$/i.test(cur)) throw new RangeError(`Invalid currency code : ${cur}`);
    if (s.style === 'currency' && cur === undefined) throw new TypeError('Currency code is required with currency style.');
    if (s.style === 'unit' && unit === undefined) throw new TypeError('Required option "unit" must not be undefined');
    if (unit !== undefined && !unit.split('-per-').every((u) => UNITS[u])) throw new RangeError(`Invalid unit argument for Intl.NumberFormat() '${unit}'`);
    if (s.style === 'currency') { s.currency = upper(cur); s.currencyDisplay = opt(o, 'currencyDisplay', ['code', 'symbol', 'narrowSymbol', 'name'], 'symbol'); s.currencySign = opt(o, 'currencySign', ['standard', 'accounting'], 'standard'); }
    if (s.style === 'unit') { s.unit = unit; s.unitDisplay = opt(o, 'unitDisplay', ['short', 'narrow', 'long'], 'short'); }
    s.notation = opt(o, 'notation', ['standard', 'scientific', 'engineering', 'compact'], 'standard');
    s.compactDisplay = opt(o, 'compactDisplay', ['short', 'long'], 'short');
    const cd = s.style === 'currency' && s.notation === 'standard' ? CURRENCY_DIGITS[s.currency] ?? 2 : 0;
    s.minInt = digits(o, 'minimumIntegerDigits', 1, 21, 1);
    const minF = digits(o, 'minimumFractionDigits', 0, 100, undefined), maxF = digits(o, 'maximumFractionDigits', 0, 100, undefined);
    const minS = digits(o, 'minimumSignificantDigits', 1, 21, undefined), maxS = digits(o, 'maximumSignificantDigits', 1, 21, undefined);
    if (minS !== undefined || maxS !== undefined) { s.minS = minS ?? 1; s.maxS = maxS ?? 21; if (s.minS > s.maxS) throw new RangeError('maximumSignificantDigits value is out of range.'); }
    const dMax = s.style === 'currency' ? cd : s.style === 'percent' ? 0 : s.notation === 'compact' ? 0 : 3;
    s.minF = minF ?? Math.min(cd, maxF ?? cd); s.maxF = maxF ?? Math.max(dMax, s.minF);
    if (s.minF > s.maxF) throw new RangeError('maximumFractionDigits value is out of range.');
    s.compactRound = s.notation === 'compact' && minF === undefined && maxF === undefined && s.minS === undefined;
    const g = o.useGrouping;
    s.grouping = g === undefined ? (s.notation === 'compact' ? 'min2' : 'auto') : g === false || g === 'false' ? false : str(g) === 'min2' ? 'min2' : 'always';
    s.signDisplay = opt(o, 'signDisplay', ['auto', 'never', 'always', 'exceptZero', 'negative'], 'auto');
    s.trailing = opt(o, 'trailingZeroDisplay', ['auto', 'stripIfInteger'], 'auto');
    const self = new.target ? this : oCreate(NumberFormat.prototype);
    return brand(self, s);
  }
  get format() { const s = S(this); return bound(s, (n) => numberParts(s, n).map((p) => p.value).join('')); }
  formatToParts(n) { return numberParts(S(this), n); }
  formatRange(a, b) { const s = S(this), x = numberParts(s, a).map((p) => p.value).join(''), y = numberParts(s, b).map((p) => p.value).join(''); return x === y ? `~${x}` : isEn(s.locale) ? `${x}–${y}` : `${x} - ${y}`; }
  resolvedOptions() {
    const s = S(this), r = { locale: s.locale, numberingSystem: 'latn', style: s.style };
    for (const k of ['currency', 'currencyDisplay', 'currencySign', 'unit', 'unitDisplay']) if (s[k] !== undefined) r[k] = s[k];
    r.minimumIntegerDigits = s.minInt;
    if (s.minS !== undefined) { r.minimumSignificantDigits = s.minS; r.maximumSignificantDigits = s.maxS; } else { r.minimumFractionDigits = s.minF; r.maximumFractionDigits = s.maxF; }
    r.useGrouping = s.grouping; r.notation = s.notation;
    if (s.notation === 'compact') r.compactDisplay = s.compactDisplay;
    r.signDisplay = s.signDisplay; r.roundingIncrement = 1; r.roundingMode = 'halfExpand'; r.roundingPriority = 'auto'; r.trailingZeroDisplay = s.trailing;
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
function numberParts(s, v) {
  const ro = !isEn(s.locale), out = [], add = (type, value) => out.push({ type, value });
  const big = typeof v === 'bigint';
  let n = big ? v : typeof v === 'string' && /^\s*-?\d{16,}\s*$/.test(v) ? win.BigInt(v) : Number(v);
  const isBig = typeof n === 'bigint', negative = isBig ? n < 0 : n < 0 || Object.is(n, -0);
  let x = isBig ? (negative ? -n : n) : Math.abs(n), suffix = '', exponent = null;
  if (s.style === 'percent') x = isBig ? x * win.BigInt(100) : +`${x}e2` || x * 100;
  if (Number.isNaN(x)) add('nan', 'NaN'); else if (x === Infinity) add('infinity', '∞');
  else {
    if (s.notation === 'compact') {
      const val = Number(x);
      let k = val === 0 ? 0 : Math.min(4, Math.max(0, Math.floor(Math.log10(val) / 3 + 1e-12)));
      let t = digitText(s, val / 1000 ** k);
      if (k < 4 && +t[0] >= 1000) t = digitText(s, val / 1000 ** ++k);
      const one = t[0] === '1' && t[1] === '', of = !one && ro && t[1] === '' && +t[0] >= 20 && (+t[0] % 100 === 0 || +t[0] % 100 >= 20) ? 'de ' : '';
      if (k > 0) suffix = s.compactDisplay === 'short' ? (ro ? ['K', 'mil.', 'mld.', 'tril.'] : ['K', 'M', 'B', 'T'])[k - 1] : ro ? of + [one ? 'mie' : 'mii', one ? 'milion' : 'milioane', one ? 'miliard' : 'miliarde', one ? 'trilion' : 'trilioane'][k - 1] : ['thousand', 'million', 'billion', 'trillion'][k - 1];
      pushDigits(s, add, t, ro);
    } else if (s.notation !== 'standard') {
      const val = Number(x);
      let e = val === 0 ? 0 : Math.floor(Math.log10(val) + 1e-12);
      if (s.notation === 'engineering') e = Math.floor(e / 3) * 3;
      pushDigits(s, add, digitText(s, +`${val}e${-e}` || val / 10 ** e), ro);
      exponent = e;
    } else pushDigits(s, add, isBig ? [`${x}`.padStart(s.minInt, '0'), '0'.repeat(s.minF)] : digitText(s, x), ro);
  }
  const zero = out.every((p) => !/[1-9]/.test(p.value)) && x !== Infinity;
  if (suffix) { if (ro || s.compactDisplay === 'long') add('literal', ro ? NB : ' '); add('compact', suffix); }
  if (exponent !== null) { add('exponentSeparator', 'E'); if (exponent < 0) add('exponentMinusSign', '-'); add('exponentInteger', `${Math.abs(exponent)}`); }
  let sign = '';
  switch (s.signDisplay) {
    case 'auto': if (negative) sign = '-'; break;
    case 'always': sign = negative ? '-' : '+'; break;
    case 'exceptZero': if (!zero) sign = negative ? '-' : '+'; break;
    case 'negative': if (negative && !zero) sign = '-'; break;
  }
  const front = [], plural = () => pluralOf(s.locale, Number(x), out);
  if (s.style === 'currency') {
    const c = s.currency;
    if (s.currencyDisplay === 'name') { const names = CURRENCY_NAMES[ro ? 'ro' : 'en'][c], p = plural(); out.push({ type: 'literal', value: ro && p === 'other' ? ' de ' : ' ' }, { type: 'currency', value: names ? names[p === 'one' ? 0 : 1] : c }); } else {
      const sym = s.currencyDisplay === 'code' ? c : s.currencyDisplay === 'narrowSymbol' ? { RON: 'lei', CAD: '$', AUD: '$', MXN: '$', NZD: '$', CNY: '¥' }[c] ?? SYMBOLS[c] ?? c : ro ? (c === 'USD' ? 'USD' : c === 'EUR' ? 'EUR' : c === 'GBP' ? 'GBP' : c) : SYMBOLS[c] ?? c;
      if (ro) out.push({ type: 'literal', value: NB }, { type: 'currency', value: s.currencyDisplay === 'symbol' && c === 'RON' ? 'RON' : sym });
      else { front.push({ type: 'currency', value: sym }); if (/[A-Za-z]$/.test(sym)) front.push({ type: 'literal', value: NB }); }
    }
  } else if (s.style === 'percent') { if (ro) out.push({ type: 'literal', value: NB }); out.push({ type: 'percentSign', value: '%' }); } else if (s.style === 'unit') {
    const [a, per] = s.unit.split('-per-'), u = UNITS[a], p = plural();
    const name = (w) => (s.unitDisplay === 'long' ? (ro ? w[p === 'one' ? 1 : 2] : w[3] + (p === 'one' ? '' : 's')) : ro ? w[0] : { day: p === 'one' ? 'day' : 'days', week: p === 'one' ? 'wk' : 'wks', month: p === 'one' ? 'mth' : 'mths', year: p === 'one' ? 'yr' : 'yrs', hour: 'hr', minute: 'min', second: 'sec', liter: 'L' }[w[3]] ?? w[0]);
    const tight = !ro && ['°C', '%'].includes(name(u));
    if (!tight) out.push({ type: 'literal', value: ro && s.unitDisplay === 'long' && p === 'other' ? ' de ' : ' ' });
    out.push({ type: 'unit', value: name(u) + (per ? (s.unitDisplay === 'long' ? `${ro ? ' pe ' : ' per '}${UNITS[per][ro ? 1 : 3]}` : `/${UNITS[per][0].replace('.', '')}`) : '') });
  }
  const accounting = s.currencySign === 'accounting' && sign === '-';
  const head = sign === '' ? [] : accounting ? [{ type: 'literal', value: '(' }] : [{ type: sign === '-' ? 'minusSign' : 'plusSign', value: sign }];
  return [...head, ...front, ...out, ...(accounting ? [{ type: 'literal', value: ')' }] : [])];
}
function pushDigits(s, add, [w, f], ro) {
  const group = ro ? '.' : ',';
  if (s.grouping && w.length > 3 && !(s.grouping === 'min2' && w.length < 5)) { const first = w.length % 3 || 3; add('integer', w.slice(0, first)); for (let i = first; i < w.length; i += 3) { add('group', group); add('integer', w.slice(i, i + 3)); } } else add('integer', w);
  if (f !== '') { add('decimal', ro ? ',' : '.'); add('fraction', f); }
}

// ---- plurals

function pluralOf(locale, n, parts, ordinal = false) {
  const v = parts ? parts.filter((p) => p.type === 'fraction').join('').length : 0, i = Math.floor(Math.abs(n)), whole = Number.isInteger(n) && v === 0;
  if (isEn(locale)) {
    if (!ordinal) return i === 1 && whole ? 'one' : 'other';
    const a = i % 10, b = i % 100;
    return a === 1 && b !== 11 ? 'one' : a === 2 && b !== 12 ? 'two' : a === 3 && b !== 13 ? 'few' : 'other';
  }
  if (ordinal) return n === 1 ? 'one' : 'other';
  if (i === 1 && whole) return 'one';
  return !whole || n === 0 || (i % 100 >= 1 && i % 100 <= 19) ? 'few' : 'other';
}
class PluralRules {
  constructor(locales = undefined, options = undefined) {
    if (!new.target) throw new TypeError("Constructor Intl.PluralRules requires 'new'");
    const o = optionsArg(options), locale = pickLocale(locales), type = opt(o, 'type', ['cardinal', 'ordinal'], 'cardinal');
    brand(this, { locale, type, f: S(new NumberFormat(locale, { ...o, style: 'decimal' })) });
  }
  select(n) { const s = S(this), x = Number(n); return Number.isFinite(x) ? pluralOf(s.locale, x, numberParts(s.f, x), s.type === 'ordinal') : 'other'; }
  selectRange(a, b) { return this.select(b); }
  resolvedOptions() { const s = S(this); return { locale: s.locale, type: s.type, minimumIntegerDigits: s.f.minInt, minimumFractionDigits: s.f.minF, maximumFractionDigits: s.f.maxF, pluralCategories: isEn(s.locale) ? (s.type === 'ordinal' ? ['few', 'one', 'two', 'other'] : ['one', 'other']) : s.type === 'ordinal' ? ['one', 'other'] : ['few', 'one', 'other'] }; }
}
service(PluralRules, 'PluralRules');

// ---- dates

const MONTHS = { ro: 'ianuarie februarie martie aprilie mai iunie iulie august septembrie octombrie noiembrie decembrie'.split(' '), en: 'January February March April May June July August September October November December'.split(' ') };
const MONTHS_SHORT = { ro: 'ian. feb. mar. apr. mai iun. iul. aug. sept. oct. nov. dec.'.split(' '), en: 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ') };
const DAYS = { ro: 'luni marți miercuri joi vineri sâmbătă duminică'.split(' '), en: 'Monday Tuesday Wednesday Thursday Friday Saturday Sunday'.split(' ') };
const DAYS_SHORT = { ro: 'lun. mar. mie. joi vin. sâm. dum.'.split(' '), en: 'Mon Tue Wed Thu Fri Sat Sun'.split(' ') };
const DATE_KEYS = ['weekday', 'era', 'year', 'month', 'day'], TIME_KEYS = ['dayPeriod', 'hour', 'minute', 'second', 'fractionalSecondDigits'];
const STYLES = ['full', 'long', 'medium', 'short'], NUMERIC = ['2-digit', 'numeric'], TEXT = ['narrow', 'short', 'long'];
/** `need` and `defaults` = "date", "time", "any" / "all", as in ToDateTimeOptions. */
function dateFormat(target, locales, options, need, defaults) {
  const locale = pickLocale(locales), o = optionsArg(options), s = { date: true, locale };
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
  s.hourCycle ??= isUs(locale) ? 'h12' : 'h23';
  return brand(target, s);
}
function zoneName(t) {
  try { const z = Temporal.Instant.fromEpochMilliseconds(0).toZonedDateTimeISO(t).timeZoneId; return z === 'utc' || /^(etc\/)?(utc|gmt)$/i.test(z) ? 'UTC' : z; } catch { throw new RangeError(`Invalid time zone specified: ${t}`); }
}
const two = (n) => `${n}`.padStart(2, '0');
function zoneText(s, z, kind) {
  const m = Math.round(z.offsetNanoseconds / 6e10), a = Math.abs(m), long = kind === 'longOffset' || kind === 'long', sign = m < 0 ? (isEn(s.locale) ? '-' : '-') : '+';
  if (s.timeZone === 'UTC' && (kind === 'short' || kind === 'long')) return kind === 'long' ? (isEn(s.locale) ? 'Coordinated Universal Time' : 'Timpul universal coordonat') : 'UTC';
  if (!isEn(s.locale) && /^Europe\/(Bucharest|Chisinau|Athens|Sofia|Kiev|Kyiv|Helsinki)$/.test(s.timeZone) && (kind === 'short' || kind === 'long')) return kind === 'short' ? (m === 180 ? 'EEST' : 'EET') : m === 180 ? 'Ora de vară a Europei de Est' : 'Ora standard a Europei de Est';
  if (m === 0) return 'GMT';
  return `GMT${sign}${long ? two(Math.floor(a / 60)) : Math.floor(a / 60)}${long || a % 60 ? `:${two(a % 60)}` : ''}`;
}
function dateParts(s, v) {
  let z;
  const t = v === undefined ? Math.floor(hNow()) : branded(v) ? NaN : v;
  const plain = v !== undefined && typeof v === 'object' && v !== null ? Object.prototype.toString.call(v) : '';
  if (plain.startsWith('[object Temporal.')) z = temporalFields(v, plain, s); else {
    const ms = typeof t === 'object' && t !== null ? +t : Number(t);
    if (!(Math.abs(ms) <= 8.64e15)) throw new RangeError('Invalid time value');
    z = Temporal.Instant.fromEpochMilliseconds(Math.trunc(ms)).toZonedDateTimeISO(s.timeZone);
  }
  const l = isEn(s.locale) ? 'en' : 'ro', us = isUs(s.locale), out = [], lit = (value) => { const p = out[out.length - 1]; if (p && p.type === 'literal') p.value += value; else if (value) out.push({ type: 'literal', value }); };
  const add = (type, value) => out.push({ type, value: `${value}` });
  let f = s;
  if (s.dateStyle || s.timeStyle) {
    const d = s.dateStyle, t2 = s.timeStyle;
    f = { ...s, ...(d && { year: d === 'short' && us ? '2-digit' : 'numeric', month: d === 'short' ? (us ? 'numeric' : '2-digit') : d === 'medium' ? 'short' : 'long', day: d === 'short' && !us ? '2-digit' : 'numeric', weekday: d === 'full' ? 'long' : undefined }),
      ...(t2 && { hour: 'numeric', minute: '2-digit', second: t2 === 'short' ? undefined : '2-digit', timeZoneName: t2 === 'full' ? 'long' : t2 === 'long' ? 'short' : undefined }) };
  }
  const year = () => add('year', f.year === '2-digit' ? two(Math.abs(z.year) % 100) : z.year), hasDate = f.weekday || f.year || f.month || f.day, textual = TEXT.includes(f.month);
  // Numbers alone are written with two digits in Romanian ("05.01.2026").
  const pad = !us && !textual && f.month && (f.day || f.year);
  const day = () => add('day', f.day === '2-digit' || pad ? two(z.day) : z.day);
  const month = () => add('month', f.month === 'long' ? MONTHS[l][z.month - 1] : f.month === 'short' ? MONTHS_SHORT[l][z.month - 1] : f.month === 'narrow' ? upper(MONTHS[l][z.month - 1][0]) : f.month === '2-digit' || pad ? two(z.month) : z.month);
  if (f.weekday) { const i = z.dayOfWeek - 1; add('weekday', f.weekday === 'long' ? DAYS[l][i] : f.weekday === 'short' ? DAYS_SHORT[l][i] : upper(DAYS[l][i][0])); if (f.month || f.day || f.year) lit(l === 'en' && !f.month && f.day ? ' ' : ', '); }
  const seq = [];
  if (us) { if (f.month) seq.push(month); if (f.day) seq.push(day); if (f.year) seq.push(year); } else { if (f.day) seq.push(day); if (f.month) seq.push(month); if (f.year) seq.push(year); }
  seq.forEach((w, i) => { if (i) lit(textual ? (us && w === year && f.day ? ', ' : ' ') : us ? '/' : l === 'en' ? '/' : '.'); w(); });
  if (f.era) { lit(' '); add('era', z.year > 0 ? (l === 'en' ? 'AD' : 'd.Hr.') : l === 'en' ? 'BC' : 'î.Hr.'); }
  const hasTime = f.hour || f.minute || f.second || f.fractionalSecondDigits;
  if (hasDate && hasTime) lit(s.dateStyle === 'full' || s.dateStyle === 'long' ? (l === 'en' ? ' at ' : ' la ') : ', ');
  if (hasTime) {
    const h12 = f.hourCycle === 'h12' || f.hourCycle === 'h11', several = (f.hour && f.minute) || (f.minute && f.second);
    let first = true;
    const sep = () => { if (!first) lit(':'); first = false; };
    if (f.hour) { sep(); const h = h12 ? (f.hourCycle === 'h12' ? z.hour % 12 || 12 : z.hour % 12) : z.hour; add('hour', f.hour === '2-digit' || !h12 ? two(h) : h); }
    if (f.minute) { sep(); add('minute', several || f.minute === '2-digit' ? two(z.minute) : z.minute); }
    if (f.second) { sep(); add('second', several || f.second === '2-digit' ? two(z.second) : z.second); }
    if (f.fractionalSecondDigits) { if (f.second) lit(l === 'en' ? '.' : ','); add('fractionalSecond', `${z.millisecond}`.padStart(3, '0').slice(0, f.fractionalSecondDigits)); }
    if (f.hour && h12) { lit(' '); add('dayPeriod', l === 'en' ? (z.hour < 12 ? 'AM' : 'PM') : z.hour < 12 ? 'a.m.' : 'p.m.'); }
  }
  if (f.timeZoneName && z.offsetNanoseconds !== undefined) { if (out.length) lit(hasTime ? ' ' : ', '); add('timeZoneName', zoneText(s, z, f.timeZoneName)); }
  return out;
}
function temporalFields(v, tag, s) {
  if (tag === '[object Temporal.Instant]') return v.toZonedDateTimeISO(s.timeZone);
  if (tag === '[object Temporal.ZonedDateTime]') throw new TypeError('Use toLocaleString for a ZonedDateTime');
  const d = { year: 1970, month: 1, day: 1, hour: 0, minute: 0, second: 0, millisecond: 0 };
  for (const k in d) if (v[k] !== undefined) d[k] = v[k];
  d.dayOfWeek = new Temporal.PlainDate(d.year, d.month, d.day).dayOfWeek;
  return d;
}
const join = (parts) => parts.map((p) => p.value).join('');
class DateTimeFormat {
  constructor(locales = undefined, options = undefined) { return dateFormat(new.target ? this : oCreate(DateTimeFormat.prototype), locales, options, 'any', 'date'); }
  get format() { const s = S(this); return bound(s, (d) => join(dateParts(s, d))); }
  formatToParts(d) { return dateParts(S(this), d); }
  formatRange(a, b) { if (arguments.length < 2) few(2, arguments.length); const s = S(this), x = join(dateParts(s, a)), y = join(dateParts(s, b)); return x === y ? x : `${x} – ${y}`; }
  formatRangeToParts(a, b) { if (arguments.length < 2) few(2, arguments.length); const s = S(this), m = (l, source) => l.map((p) => ({ ...p, source })); return [...m(dateParts(s, a), 'startRange'), { type: 'literal', value: ' – ', source: 'shared' }, ...m(dateParts(s, b), 'endRange')]; }
  resolvedOptions() {
    const s = S(this), r = { locale: s.locale, calendar: 'gregory', numberingSystem: 'latn', timeZone: s.timeZone };
    if (s.hour || s.timeStyle) { r.hourCycle = s.hourCycle; r.hour12 = s.hourCycle === 'h12' || s.hourCycle === 'h11'; }
    for (const k of [...DATE_KEYS, ...TIME_KEYS, 'timeZoneName', 'dateStyle', 'timeStyle']) if (s[k] !== undefined) r[k] = s[k];
    return r;
  }
}
service(DateTimeFormat, 'DateTimeFormat');

const TIME_UNITS = {
  ro: { second: ['secundă', 'secunde'], minute: ['minut', 'minute'], hour: ['oră', 'ore'], day: ['zi', 'zile'], week: ['săptămână', 'săptămâni'], month: ['lună', 'luni'], quarter: ['trimestru', 'trimestre'], year: ['an', 'ani'] },
  en: { second: ['second', 'seconds'], minute: ['minute', 'minutes'], hour: ['hour', 'hours'], day: ['day', 'days'], week: ['week', 'weeks'], month: ['month', 'months'], quarter: ['quarter', 'quarters'], year: ['year', 'years'] },
};
const NEAR = {
  ro: { second: { 0: 'acum' }, minute: { 0: 'minutul acesta' }, hour: { 0: 'ora aceasta' }, day: { '-2': 'alaltăieri', '-1': 'ieri', 0: 'azi', 1: 'mâine', 2: 'poimâine' }, week: { '-1': 'săptămâna trecută', 0: 'săptămâna aceasta', 1: 'săptămâna viitoare' }, month: { '-1': 'luna trecută', 0: 'luna aceasta', 1: 'luna viitoare' }, quarter: { '-1': 'trimestrul trecut', 0: 'trimestrul acesta', 1: 'trimestrul viitor' }, year: { '-1': 'anul trecut', 0: 'anul acesta', 1: 'anul viitor' } },
  en: { second: { 0: 'now' }, minute: { 0: 'this minute' }, hour: { 0: 'this hour' }, day: { '-1': 'yesterday', 0: 'today', 1: 'tomorrow' }, week: { '-1': 'last week', 0: 'this week', 1: 'next week' }, month: { '-1': 'last month', 0: 'this month', 1: 'next month' }, quarter: { '-1': 'last quarter', 0: 'this quarter', 1: 'next quarter' }, year: { '-1': 'last year', 0: 'this year', 1: 'next year' } },
};
class RelativeTimeFormat {
  constructor(locales = undefined, options = undefined) {
    if (!new.target) throw new TypeError("Constructor Intl.RelativeTimeFormat requires 'new'");
    const o = optionsArg(options), locale = pickLocale(locales);
    brand(this, { locale, style: opt(o, 'style', ['long', 'short', 'narrow'], 'long'), numeric: opt(o, 'numeric', ['always', 'auto'], 'always'), f: S(new NumberFormat(locale)) });
  }
  format(value, unit) { return join(this.formatToParts(value, unit)); }
  formatToParts(value, unit) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this), l = isEn(s.locale) ? 'en' : 'ro', n = Number(value), u = str(unit).replace(/s$/, '');
    if (!TIME_UNITS.en[u]) throw new RangeError(`Invalid unit argument for format() '${str(unit)}'`);
    if (!Number.isFinite(n)) throw new RangeError('Invalid number');
    const near = NEAR[l][u][Object.is(n, -0) ? 0 : n];
    if (s.numeric === 'auto' && near !== undefined) return [{ type: 'literal', value: near }];
    const past = n < 0 || Object.is(n, -0), digitsOf = numberParts(s.f, Math.abs(n)), p = pluralOf(s.locale, Math.abs(n), digitsOf), name = TIME_UNITS[l][u][p === 'one' ? 0 : 1];
    const before = l === 'ro' ? (past ? 'acum ' : 'peste ') : past ? '' : 'in ', after = l === 'ro' ? `${p === 'other' ? ' de ' : ' '}${name}` : ` ${name}${past ? ' ago' : ''}`;
    return [...(before ? [{ type: 'literal', value: before }] : []), ...digitsOf.map((d) => ({ ...d, unit: u })), { type: 'literal', value: after }];
  }
  resolvedOptions() { const s = S(this); return { locale: s.locale, style: s.style, numeric: s.numeric, numberingSystem: 'latn' }; }
}
service(RelativeTimeFormat, 'RelativeTimeFormat');

// ---- lists, sorting, words

class ListFormat {
  constructor(locales = undefined, options = undefined) {
    if (!new.target) throw new TypeError("Constructor Intl.ListFormat requires 'new'");
    const o = optionsArg(options);
    brand(this, { locale: pickLocale(locales), type: opt(o, 'type', ['conjunction', 'disjunction', 'unit'], 'conjunction'), style: opt(o, 'style', ['long', 'short', 'narrow'], 'long') });
  }
  format(list) { return join(this.formatToParts(list)); }
  formatToParts(list) {
    const s = S(this), l = list === undefined ? [] : Array.from(list, (x) => { if (typeof x !== 'string') throw new TypeError('The list has something that is not text'); return x; }), en = isEn(s.locale), out = [];
    const word = s.type === 'unit' ? '' : s.type === 'conjunction' ? (en ? 'and' : 'și') : en ? 'or' : 'sau';
    l.forEach((value, i) => { if (i) out.push({ type: 'literal', value: i < l.length - 1 || !word ? ', ' : `${en && l.length > 2 ? ',' : ''} ${word} ` }); out.push({ type: 'element', value }); });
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
  const x = sortKey(a, !isEn(s.locale), s.numeric), y = sortKey(b, !isEn(s.locale), s.numeric);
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
  word: /[\p{L}\p{N}\p{M}_]+(?:['’.][\p{L}\p{N}]+)*|\s+|[^\p{L}\p{N}\p{M}_\s]/gu, sentence: /[^.!?…]*[.!?…]+["”’)\]]*\s*|[^.!?…]+$/gu,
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

const REGIONS = { ro: { RO: 'România', MD: 'Republica Moldova', US: 'Statele Unite', GB: 'Regatul Unit', DE: 'Germania', FR: 'Franța', IT: 'Italia', ES: 'Spania', HU: 'Ungaria', BG: 'Bulgaria', UA: 'Ucraina' }, en: { RO: 'Romania', MD: 'Moldova', US: 'United States', GB: 'United Kingdom', DE: 'Germany', FR: 'France', IT: 'Italy', ES: 'Spain', HU: 'Hungary', BG: 'Bulgaria', UA: 'Ukraine' } };
const LANGUAGES = { ro: { ro: 'română', en: 'engleză', de: 'germană', fr: 'franceză', it: 'italiană', es: 'spaniolă', hu: 'maghiară', ru: 'rusă', uk: 'ucraineană' }, en: { ro: 'Romanian', en: 'English', de: 'German', fr: 'French', it: 'Italian', es: 'Spanish', hu: 'Hungarian', ru: 'Russian', uk: 'Ukrainian' } };
class DisplayNames {
  constructor(locales, options) {
    if (arguments.length < 2) few(2, arguments.length);
    const o = optionsArg(options), type = opt(o, 'type', ['language', 'region', 'script', 'currency', 'calendar', 'dateTimeField'], undefined);
    if (type === undefined) throw new TypeError('Required option "type" must not be undefined');
    brand(this, { locale: pickLocale(locales), type, fallback: opt(o, 'fallback', ['code', 'none'], 'code'), style: opt(o, 'style', ['long', 'short', 'narrow'], 'long') });
  }
  of(code) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), l = isEn(s.locale) ? 'en' : 'ro', c = str(code);
    const name = s.type === 'region' ? REGIONS[l][upper(c)] : s.type === 'language' ? LANGUAGES[l][lower(c.split('-')[0])] : s.type === 'currency' ? CURRENCY_NAMES[l][upper(c)]?.[0] : undefined;
    return name ?? (s.fallback === 'code' ? c : undefined);
  }
  resolvedOptions() { const s = S(this); return { locale: s.locale, style: s.style, type: s.type, fallback: s.fallback }; }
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
  const Intl = {}, classes = { NumberFormat, DateTimeFormat, PluralRules, RelativeTimeFormat, ListFormat, Collator, Segmenter, DisplayNames, Locale };
  // NumberFormat, DateTimeFormat and Collator can also be called without `new`.
  for (const k in classes) {
    const C = classes[k], callable = ['NumberFormat', 'DateTimeFormat', 'Collator'].includes(k);
    const V = callable ? new Proxy(function () {}, { apply: (_, self, a) => new C(...a), construct: (_, a, t) => rConstruct(C, a, t === V ? C : t), get: (t, p) => C[p], has: (t, p) => p in C, getPrototypeOf: () => Function.prototype, getOwnPropertyDescriptor: (t, p) => { const d = p === 'prototype' ? oGetDesc(t, p) : oGetDesc(C, p); return p === 'prototype' ? { ...d, value: undefined } : d && { ...d, configurable: true }; } }) : C;
    if (callable) oDefine(C.prototype, 'constructor', { value: V, writable: true, configurable: true });
    oDefine(Intl, k, { value: V, writable: true, configurable: true });
  }
  const plain = {
    getCanonicalLocales: (l) => localeList(l),
    supportedValuesOf(k) { const l = { calendar: ['gregory', 'iso8601'], collation: ['default'], currency: Object.keys(CURRENCY_NAMES.ro).sort(), numberingSystem: ['latn'], timeZone: ['Europe/Bucharest', 'Europe/Chisinau', 'UTC'], unit: Object.keys(UNITS).sort() }[str(k)]; if (!l) throw new RangeError(`Invalid key : ${str(k)}`); return l; },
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
