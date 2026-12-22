// Makes `src/cldr.txt` (what `src/js/85-intl.js` writes with) from the JSON packages of the Unicode CLDR:
//   npm i cldr-core cldr-dates-full cldr-numbers-full cldr-units-full cldr-misc-full cldr-localenames-full
//   node tools/gen_cldr.mjs <folder with node_modules> > src/cldr.txt
// One line for each language: its tag, a tab, JSON. Data: © Unicode, Inc., Unicode License v3.
import { readFileSync } from 'node:fs';

const at = process.argv[2], LOCALES = ['ro', 'en', 'en-GB', 'de', 'fr', 'es', 'it', 'hu'];
const read = (p) => JSON.parse(readFileSync(`${at}/node_modules/${p}`, 'utf8'));
const main = (pack, l, f) => read(`cldr-${pack}-full/main/${l}/${f}.json`).main[l];
// The units of ECMA-402, with their kinds.
const UNITS = ('acre:area bit:digital byte:digital celsius:temperature centimeter:length day:duration degree:angle fahrenheit:temperature fluid-ounce:volume foot:length gallon:volume gigabit:digital gigabyte:digital gram:mass hectare:area hour:duration inch:length ' +
  'kilobit:digital kilobyte:digital kilogram:mass kilometer:length liter:volume megabit:digital megabyte:digital meter:length microsecond:duration mile:length mile-scandinavian:length milliliter:volume millimeter:length millisecond:duration minute:duration ' +
  'month:duration nanosecond:duration ounce:mass percent:concentr petabyte:digital pound:mass second:duration stone:mass terabit:digital terabyte:digital week:duration yard:length year:duration kilometer-per-hour:speed meter-per-second:speed mile-per-hour:speed').split(' ').map((x) => x.split(':'));
const COUNTS = ['zero', 'one', 'two', 'few', 'many', 'other'];
/** The forms of a pattern by plural: one text when they are all the same. */
const forms = (o, key) => { const f = {}; for (const c of COUNTS) if (o[key + c] !== undefined) f[c] = o[key + c]; const v = Object.values(f); return v.length && v.every((x) => x === v[0]) ? v[0] : f; };
const list = (o, n) => Array.from({ length: n }, (_, i) => o[i + 1]);
const days = (o) => ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'].map((k) => o[k]);
const ZONES = ['Europe_Eastern', 'Europe_Central', 'Europe_Western', 'GMT', 'Moscow', 'America_Eastern', 'America_Central', 'America_Mountain', 'America_Pacific', 'Japan', 'China', 'India', 'Israel', 'Gulf', 'Australia_Eastern'];
const cardinal = read('cldr-core/supplemental/plurals.json').supplemental['plurals-type-cardinal'], ordinal = read('cldr-core/supplemental/ordinals.json').supplemental['plurals-type-ordinal'];
const rules = (o) => Object.fromEntries(Object.entries(o).filter(([k]) => !k.endsWith('other')).map(([k, v]) => [k.replace('pluralRule-count-', ''), v.split('@')[0].trim()]));
const money = read('cldr-core/supplemental/currencyData.json').supplemental.currencyData.fractions;

for (const l of LOCALES) {
  const n = main('numbers', l, 'numbers').numbers, sy = n['symbols-numberSystem-latn'], cu = n['currencyFormats-numberSystem-latn'], de = n['decimalFormats-numberSystem-latn'], cur = main('numbers', l, 'currencies').numbers.currencies;
  const g = main('dates', l, 'ca-gregorian').dates.calendars.gregorian, dt = g.dateTimeFormats, fields = main('dates', l, 'dateFields').dates.fields, tz = main('dates', l, 'timeZoneNames').dates.timeZoneNames, un = main('units', l, 'units').units, lp = main('misc', l, 'listPatterns').listPatterns;
  const compact = (o) => Array.from({ length: 12 }, (_, i) => forms(o, `1${'0'.repeat(i + 3)}-count-`));
  const names = (o) => ({ w: o.wide, a: o.abbreviated, n: o.narrow }), three = (f) => ['wide', 'abbreviated', 'narrow'].map(f);
  const data = {
    n: { s: [sy.decimal, sy.group, sy.percentSign, sy.minusSign, sy.plusSign, sy.exponential, sy.infinity, sy.nan], g: +n.minimumGroupingDigits, d: de.standard, p: n['percentFormats-numberSystem-latn'].standard, c: cu.standard, a: cu.accounting, cs: cu['standard-alphaNextToNumber'], as: cu['accounting-alphaNextToNumber'],
      k: compact(de.short.decimalFormat), K: compact(de.long.decimalFormat), ck: compact(cu.short.standard), u: forms(cu, 'unitPattern-count-'), r: n['miscPatterns-numberSystem-latn'].range, ap: n['miscPatterns-numberSystem-latn'].approximately },
    c: Object.fromEntries(Object.entries(cur).filter(([k]) => /^[A-Z]{3}$/.test(k)).map(([k, v]) => [k, [v.displayName, forms(v, 'displayName-count-'), v.symbol === k ? 0 : v.symbol ?? 0, v['symbol-alt-narrow'] ?? 0]])),
    u: Object.fromEntries(UNITS.map(([u, kind]) => [u, ['long', 'short', 'narrow'].map((w) => { const o = un[w][`${kind}-${u}`]; return [forms(o, 'unitPattern-count-'), o.perUnitPattern ?? 0]; })])),
    per: ['long', 'short', 'narrow'].map((w) => un[w].per.compoundUnitPattern),
    m: three((w) => list(g.months.format[w], 12)), M: three((w) => list(g.months['stand-alone'][w], 12)), w: three((w) => days(g.days.format[w])), W: three((w) => days(g.days['stand-alone'][w])),
    p: three((w) => g.dayPeriods.format[w]), e: [[g.eras.eraNames[0], g.eras.eraNames[1]], [g.eras.eraAbbr[0], g.eras.eraAbbr[1]], [g.eras.eraNarrow[0], g.eras.eraNarrow[1]]],
    df: ['full', 'long', 'medium', 'short'].map((k) => g.dateFormats[k]?._value ?? g.dateFormats[k]), tf: ['full', 'long', 'medium', 'short'].map((k) => g.timeFormats[k]?._value ?? g.timeFormats[k]), dt: ['full', 'long', 'medium', 'short'].map((k) => dt[k]), at: ['full', 'long', 'medium', 'short'].map((k) => g['dateTimeFormats-atTime'].standard[k]),
    f: Object.fromEntries(Object.entries(dt.availableFormats).filter(([k]) => !/count|alt|[wWQ]/.test(k))), i: Object.fromEntries(Object.entries(dt.intervalFormats).map(([k, v]) => [k, typeof v === 'string' ? v : Object.fromEntries(Object.entries(v).filter(([x]) => !x.includes('alt')))])), ai: dt.appendItems,
    z: { h: tz.hourFormat, g: tz.gmtFormat, o: tz.gmtZeroFormat, r: tz.regionFormat, u: [tz.zone.Etc.UTC.long.standard, tz.zone.Etc.UTC.short?.standard ?? 'UTC'], m: Object.fromEntries(ZONES.filter((z) => tz.metazone[z]).map((z) => [z, [tz.metazone[z].long, tz.metazone[z].short ?? 0]])) },
    r: Object.fromEntries(['second', 'minute', 'hour', 'day', 'week', 'month', 'quarter', 'year'].map((u) => [u, ['', '-short', '-narrow'].map((w) => { const o = fields[u + w], near = {}; for (const k in o) if (k.startsWith('relative-type-')) near[k.slice(14)] = o[k]; return [near, forms(o['relativeTime-type-past'], 'relativeTimePattern-count-'), forms(o['relativeTime-type-future'], 'relativeTimePattern-count-')]; })])),
    fn: Object.fromEntries(Object.entries({ era: 'era', year: 'year', quarter: 'quarter', month: 'month', weekOfYear: 'week', weekday: 'weekday', day: 'day', dayPeriod: 'dayperiod', hour: 'hour', minute: 'minute', second: 'second', timeZoneName: 'zone' }).map(([k, f]) => [k, ['', '-short', '-narrow'].map((w) => fields[f + w]?.displayName)])),
    l: ['standard', 'or', 'unit'].map((t) => ['', '-short', '-narrow'].map((w) => { const o = lp[`listPattern-type-${t}${w}`]; return [o['2'], o.start, o.middle, o.end]; })),
    R: main('localenames', l, 'territories').localeDisplayNames.territories, L: main('localenames', l, 'languages').localeDisplayNames.languages, S: main('localenames', l, 'scripts').localeDisplayNames.scripts, lp: main('localenames', l, 'localeDisplayNames').localeDisplayNames.localeDisplayPattern,
    q: [rules(cardinal[l.split('-')[0]]), rules(ordinal[l.split('-')[0]])],
  };
  data.S = Object.fromEntries(Object.entries(data.S).filter(([k]) => /^(?:Arab|Cyrl|Latn|Grek|Hans|Hant|Hebr|Jpan|Kore|Thai|Deva|Armn|Geor)(?:$|-)/.test(k)));
  data.L = Object.fromEntries(Object.entries(data.L).filter(([k]) => !/menu/.test(k)));
  if (l === 'ro') data.fr = Object.fromEntries(Object.entries(money).map(([k, v]) => [k, +v._digits]));
  process.stdout.write(`${l}\t${JSON.stringify(data)}\n`);
}
