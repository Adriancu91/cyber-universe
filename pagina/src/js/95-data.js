// Dates and hours written with the keys (`<input type=date>`, `time`, `datetime-local`, `month`, `week`): a field in parts (day, month,
// year, hour …), in the order of the user's language. Digits fill a part and go on to the next, the arrows change it or go to another, Tab too.
// `s.when` = { parts: [{ kind, n (null = empty), typed: the digits of now }], at: the part with the focus (parts.length = the little calendar), of: the value they were read from }.

const WHEN_TYPES = { date: ['day', 'month', 'year'], month: ['month', 'year'], week: ['week', 'year'], time: ['hour', 'minute'], 'datetime-local': ['day', 'month', 'year', 'hour', 'minute'] };
const isWhen = (s) => s.k === ELEMENT && s.ns === HTML && s.local === 'input' && WHEN_TYPES[inputType(s)] !== undefined && !isDisabled(s);
const PART_ENDS = { day: [1, 31], month: [1, 12], year: [1, 275760], hour: [0, 23], minute: [0, 59], second: [0, 59], week: [1, 53], dayPeriod: [0, 1] };
/** How the language writes it: [kind of a part, or the signs between two]. */
function whenForm(s, seconds) {
  const type = inputType(s), lang = win.navigator.language, key = `${type} ${seconds} ${lang}`;
  X.whenForms ??= new Map();
  let f = X.whenForms.get(key);
  if (f !== undefined) return f;
  const two = '2-digit', day = { day: two, month: two, year: 'numeric' }, hour = { hour: two, minute: two, ...(seconds ? { second: two } : {}) };
  const o = { date: day, month: { month: two, year: 'numeric' }, time: hour, 'datetime-local': { ...day, ...hour } }[type];
  f = o === undefined ? [['week'], null, ' / ', ['year']].filter((x) => x !== null) : new win.Intl.DateTimeFormat(lang, { ...o, timeZone: 'UTC' }).formatToParts(new win.Date(Date.UTC(2026, 11, 14, 9, 30))).map((p) => (PART_ENDS[p.type] !== undefined ? [p.type] : p.value));
  X.whenForms.set(key, f);
  return f;
}
const WHEN_EMPTY = { ro: { day: 'zz', month: 'll', year: 'aaaa', week: 'ss' }, en: { day: 'dd', month: 'mm', year: 'yyyy', week: 'ww' } };
/** The parts as they are now (read again if a script has written another value). */
function whenOf(s) {
  const v = fieldValue(s), w = s.when;
  if (w !== undefined && w.of === v && w.type === inputType(s)) return w;
  const m = /^(?:(\d{4,})-(?:(\d\d)(?:-(\d\d))?|W(\d\d)))?T?(?:(\d\d):(\d\d)(?::(\d\d)(\.\d+)?)?)?$/.exec(v) ?? [], step = +hAttr(s.id, 'step'), seconds = m[7] !== undefined || (step > 0 && step % 60 !== 0);
  const form = whenForm(s, seconds), half = form.some((p) => p[0] === 'dayPeriod' && typeof p !== 'string');
  const now = { year: m[1], month: m[2], day: m[3], week: m[4], hour: m[5], minute: m[6], second: m[7] }, h = m[5] === undefined ? null : +m[5];
  const parts = form.filter((p) => typeof p !== 'string').map(([kind]) => ({ kind, n: kind === 'dayPeriod' ? (h === null ? null : h < 12 ? 0 : 1) : now[kind] === undefined ? null : half && kind === 'hour' ? h % 12 || 12 : +now[kind], typed: '' }));
  return (s.when = { type: inputType(s), parts, half, form, at: w === undefined ? 0 : Math.min(w.at, parts.length), of: v, rest: m[8] ?? '' });
}
/** What is written in the parts, as a value of the field ('' = not all there, or no such day). */
function whenValue(w, s) {
  const p = Object.fromEntries(w.parts.map((x) => [x.kind, x.n])), two = (n) => `${n}`.padStart(2, '0');
  if (w.parts.some((x) => x.n === null || x.n < ends(w, x.kind)[0])) return '';
  const hour = w.half ? (p.hour % 12) + p.dayPeriod * 12 : p.hour, year = `${p.year}`.padStart(4, '0');
  const day = p.week !== undefined ? `${year}-W${two(p.week)}` : p.year === undefined ? '' : `${year}-${two(p.month)}${p.day === undefined ? '' : `-${two(p.day)}`}`;
  const time = p.hour === undefined ? '' : `${two(hour)}:${two(p.minute)}${p.second === undefined ? '' : `:${two(p.second)}${w.rest}`}`;
  return sanitize(s, day !== '' && time !== '' ? `${day}T${time}` : day + time);
}
const ends = (w, kind) => (w.half && kind === 'hour' ? [1, 12] : PART_ENDS[kind]);
/** The parts have changed: the value follows, with its events. */
function whenWritten(s, w) {
  const was = fieldValue(s), v = whenValue(w, s);
  s.value = v; s.raw = undefined; s.typed = true; if (v !== '' || was !== '') s.used = true; s.badInput = v === '' && w.parts.some((p) => p.n !== null);
  w.of = v;
  showField(s);
  if (v !== was) { inputView = docState(s).view ?? win; tellChange(s); }
}
function whenGoes(s, w, i) {
  if (w.at < w.parts.length) w.parts[w.at].typed = '';
  w.at = i;
  if (s.when === w && i < w.parts.length) selectionMoved();
}
/** The stops of Tab: the parts, then the little calendar (not where nothing may be changed). */
const whenStops = (s, w) => w.parts.length + (hAttr(s.id, 'readonly') === null ? 1 : 0);
/** Tab in such a field: true = the focus stays in it, on another part. */
function whenTab(s, step) {
  if (!isWhen(s)) return false;
  const w = whenOf(s), i = w.at + step;
  if (i < 0 || i >= whenStops(s, w)) return false;
  whenGoes(s, w, i);
  return true;
}
/** The focus has come into it (from its end, with Shift+Tab). */
function whenEntered(s, back) { const w = whenOf(s); whenGoes(s, w, back ? whenStops(s, w) - 1 : 0); }
/** A key in such a field. True = it was for that. */
function whenKey(s, key) {
  if (!isWhen(s)) return false;
  const w = whenOf(s), p = w.parts[w.at], type = inputType(s), fixed = hAttr(s.id, 'readonly') !== null;
  if (key === 'F4' || (held.altKey && key === 'ArrowDown') || (p === undefined && (key === ' ' || key === 'Enter'))) { if (!fixed) showPicker_(s, type); return true; }
  if (key === 'ArrowLeft' || key === 'ArrowRight') { const i = w.at + (key === 'ArrowLeft' ? -1 : 1); if (i >= 0 && i < w.parts.length) whenGoes(s, w, i); return true; }
  if (p === undefined) return key.length === 1 || key.startsWith('Arrow');
  const [low, high] = ends(w, p.kind);
  if (key === 'ArrowUp' || key === 'ArrowDown') {
    if (fixed) return true;
    const up = key === 'ArrowUp', by = p.kind === 'minute' && +hAttr(s.id, 'step') % 60 === 0 && +hAttr(s.id, 'step') < 3600 ? +hAttr(s.id, 'step') / 60 || 1 : 1;
    if (p.n === null) p.n = p.kind === 'year' ? new Date(hNow()).getFullYear() : up ? low : by > 1 ? 60 - by : high;
    else { p.n = by > 1 ? (up ? Math.floor(p.n / by) + 1 : Math.ceil(p.n / by) - 1) * by : p.n + (up ? 1 : -1); if (p.n > high) p.n = low; else if (p.n < low) p.n = by > 1 ? 60 - by : high; }
    p.typed = '';
    whenWritten(s, w);
    return true;
  }
  if (key === 'Backspace' || key === 'Delete') { if (!fixed && p.n !== null) { p.n = null; p.typed = ''; whenWritten(s, w); } return true; }
  if (p.kind === 'dayPeriod' && /^[ap]$/i.test(key)) { if (!fixed) { p.n = lower(key) === 'a' ? 0 : 1; whenWritten(s, w); } return true; }
  if (key.length !== 1) return false;
  if (!/^\d$/.test(key)) { if (/^[./:,\- ]$/.test(key) && p.typed !== '' && w.at + 1 < w.parts.length) whenGoes(s, w, w.at + 1); return true; }
  if (fixed || p.kind === 'dayPeriod') return true;
  const most = p.kind === 'year' ? 6 : 2;
  let t = p.typed.length >= most ? key : p.typed + key;
  if (+t > high) t = key;
  p.typed = t; p.n = +t;
  whenWritten(s, w);
  // (Nothing more fits: on to the next. A year may have more than four digits.)
  if (s.when === w && p.kind !== 'year' && (t.length === most || +t * 10 > high) && w.at + 1 < w.parts.length) whenGoes(s, w, w.at + 1);
  return true;
}
/** As it is to be shown: the text, and the place in it of the part that the keys write in (both ends 0 = none). */
function whenShown(s) {
  const w = whenOf(s), names = WHEN_EMPTY[lower(win.navigator.language).split('-')[0]] ?? WHEN_EMPTY.en, on = docState(s).active === s ? w.at : -1;
  let text = '', a = 0, b = 0, i = 0;
  for (const f of w.form) {
    if (typeof f === 'string') { text += f; continue; }
    const p = w.parts[i], from = text.length;
    text += p.kind === 'dayPeriod' ? (p.n === null ? '--' : p.n ? 'PM' : 'AM') : p.n === null ? names[p.kind] ?? '--' : `${p.n}`.padStart(p.kind === 'year' ? 4 : 2, '0');
    if (i++ === on) { a = from; b = text.length; }
  }
  return [text, a, b];
}
/** The mouse has pressed on this place: the part there. */
function whenPressed(s, x, y) {
  const w = whenOf(s), i = letterAt(s, x, y);
  let at = 0, end = 0, k = 0;
  for (const f of w.form) { if (typeof f === 'string') { end += f.length; continue; } const p = w.parts[k]; end += p.kind === 'year' ? 4 : 2; at = k; if (i <= end) break; k++; }
  whenGoes(s, w, at);
}
if (!frame) hOn('whenShown', (node) => { const s = S(wrap(node)); return isWhen(s) ? whenShown(s).join('\n') : ''; });
