// What the fields of a form hold (HTML 4.10.5: "value sanitization algorithm", the number and the date behind a text, steps, limits),
// the selection inside a text field (4.10.19), names on a form (4.10.3).

// ---- the number behind a text, for each type that has one

const fdiv = (a, b) => Math.floor(a / b), mod = (a, b) => ((a % b) + b) % b;
/** Days from 1 January 1970 to a day of the Gregorian calendar (the years counted from March), and back. */
function dayNumber(y, m, d) {
  const a = m <= 2 ? y - 1 : y, era = fdiv(a, 400), yoe = a - era * 400, doy = fdiv(153 * (m + (m > 2 ? -3 : 9)) + 2, 5) + d - 1;
  return era * 146097 + yoe * 365 + fdiv(yoe, 4) - fdiv(yoe, 100) + doy - 719468;
}
function dayParts(n) {
  const z = n + 719468, era = fdiv(z, 146097), doe = z - era * 146097;
  const yoe = fdiv(doe - fdiv(doe, 1460) + fdiv(doe, 36524) - fdiv(doe, 146096), 365), doy = doe - (365 * yoe + fdiv(yoe, 4) - fdiv(yoe, 100)), mp = fdiv(5 * doy + 2, 153);
  const m = mp < 10 ? mp + 3 : mp - 9;
  return [yoe + era * 400 + (m <= 2 ? 1 : 0), m, doy - fdiv(153 * mp + 2, 5) + 1];
}
const DAY_MS = 86400000, WEEK_MS = 7 * DAY_MS;
const daysIn = (y, m) => (m === 2 ? (y % 4 === 0 && (y % 100 !== 0 || y % 400 === 0) ? 29 : 28) : [4, 6, 9, 11].includes(m) ? 30 : 31);
/** Monday of the first week of a year, as a day number (the week that has 4 January). */
const firstMonday = (y) => { const n = dayNumber(y, 1, 4); return n - mod(n + 3, 7); };
const pad = (n, size = 2) => `${n}`.padStart(size, '0');
const FLOAT = /^-?(?:\d+(?:\.\d+)?|\.\d+)(?:[eE][-+]?\d+)?$/;
function dateNumber(t) {
  const m = /^(\d{4,})-(\d\d)-(\d\d)$/.exec(t);
  if (!m) return NaN;
  const y = +m[1], mo = +m[2], d = +m[3];
  return y < 1 || mo < 1 || mo > 12 || d < 1 || d > daysIn(y, mo) ? NaN : dayNumber(y, mo, d) * DAY_MS;
}
function timeNumber(t) {
  const m = /^(\d\d):(\d\d)(?::(\d\d)(?:\.(\d{1,3}))?)?$/.exec(t);
  return !m || +m[1] > 23 || +m[2] > 59 || +(m[3] ?? 0) > 59 ? NaN : (+m[1] * 3600 + +m[2] * 60 + +(m[3] ?? 0)) * 1000 + +(m[4] ?? '0').padEnd(3, '0');
}
function timeText(ms) {
  const s = fdiv(ms, 1000), f = mod(ms, 1000), sec = s % 60;
  return `${pad(fdiv(s, 3600))}:${pad(fdiv(s, 60) % 60)}${sec || f ? `:${pad(sec)}${f ? `.${pad(f, 3).replace(/0+$/, '')}` : ''}` : ''}`;
}
const dayText = (n) => { const [y, m, d] = dayParts(n); return y < 1 ? '' : `${pad(y, 4)}-${pad(m)}-${pad(d)}`; };
/** For each type: text → number (NaN = not valid), number → text, the size of "1" in `step`, the usual step, where steps start. */
const NUMERIC = {
  __proto__: null,
  number: { read: (t) => (FLOAT.test(t) && Number.isFinite(+t) ? +t : NaN), write: (n) => `${n}`, scale: 1, step: 1, base: 0 },
  date: { read: dateNumber, write: (n) => dayText(fdiv(n, DAY_MS)), scale: DAY_MS, step: 1, base: 0, date: true },
  month: {
    read(t) { const m = /^(\d{4,})-(\d\d)$/.exec(t); return !m || +m[1] < 1 || +m[2] < 1 || +m[2] > 12 ? NaN : (+m[1] - 1970) * 12 + +m[2] - 1; },
    write(n) { const y = 1970 + fdiv(n, 12); return y < 1 ? '' : `${pad(y, 4)}-${pad(mod(Math.floor(n), 12) + 1)}`; }, scale: 1, step: 1, base: 0, date: true,
  },
  week: {
    read(t) { const m = /^(\d{4,})-W(\d\d)$/.exec(t); if (!m || +m[1] < 1 || +m[2] < 1) return NaN; const a = firstMonday(+m[1]); return +m[2] > (firstMonday(+m[1] + 1) - a) / 7 ? NaN : (a + (+m[2] - 1) * 7) * DAY_MS; },
    write(n) { const d = fdiv(n, DAY_MS), y = dayParts(d - mod(d + 3, 7) + 3)[0]; return y < 1 ? '' : `${pad(y, 4)}-W${pad(fdiv(d - firstMonday(y), 7) + 1)}`; },
    scale: WEEK_MS, step: 1, base: -259200000, date: true,
  },
  time: { read: timeNumber, write: (n) => timeText(mod(Math.floor(n), DAY_MS)), scale: 1000, step: 60, base: 0, date: true },
  'datetime-local': {
    read(t) { const m = /^([^T ]+)[T ](.+)$/.exec(t); return m ? dateNumber(m[1]) + timeNumber(m[2]) : NaN; },
    write(n) { const d = dayText(fdiv(n, DAY_MS)); return d && `${d}T${timeText(mod(Math.floor(n), DAY_MS))}`; }, scale: 1000, step: 60, base: 0,
  },
};
NUMERIC.range = NUMERIC.number;
const numericOf = (s) => (s.ns === HTML && s.local === 'input' ? NUMERIC[inputType(s)] : undefined);
/** What an attribute of limits says: a number, or null. */
const limitOf = (s, k, name) => { const t = hAttr(s.id, name), n = t === null ? NaN : k.read(t); return Number.isNaN(n) ? null : n; };
const lowest = (s, k) => limitOf(s, k, 'min') ?? (inputType(s) === 'range' ? 0 : null);
const highest = (s, k) => limitOf(s, k, 'max') ?? (inputType(s) === 'range' ? 100 : null);
/** The "allowed value step", null for `any`. */
function stepOf(s, k) {
  const t = hAttr(s.id, 'step');
  if (t !== null && lower(t) === 'any') return null;
  const n = realNumber(t);
  return (n !== null && n > 0 ? n : k.step) * k.scale;
}
const stepBase = (s, k) => limitOf(s, k, 'min') ?? limitOf(s, k, 'value') ?? k.base;
const onStep = (n, base, step) => { const x = (n - base) / step; return Math.abs(x - Math.round(x)) <= Math.min(1e-9 * Math.max(1, Math.abs(x)), 0.01); };
/** Sums of decimal numbers without what the binary ones add at their end. */
function tidy(n, ...parts) {
  const places = (x) => { const m = /^[^.e]*(?:\.(\d+))?(?:e([-+]\d+))?$/.exec(`${x}`); return m ? Math.max(0, (m[1]?.length ?? 0) - +(m[2] ?? 0)) : 0; };
  const p = Math.max(...parts.map(places));
  return p <= 20 && Math.abs(n) < 1e21 ? +n.toFixed(p) + 0 : n;
}
function rangeValue(s, t) {
  const k = NUMERIC.range, low = lowest(s, k), high = highest(s, k), step = stepOf(s, k), base = stepBase(s, k);
  let n = k.read(t);
  const wrong = Number.isNaN(n);
  if (wrong) n = high < low ? low : low + (high - low) / 2;
  const was = n;
  n = high < low ? low : between(n, low, high);
  if (step !== null && !onStep(n, base, step)) {
    let x = tidy(base + Math.floor((n - base) / step + 0.5) * step, base, step);
    if (x > high) x = tidy(x - step, base, step, x);
    if (x < low) x = tidy(x + step, base, step, x);
    if (x >= low && x <= high) n = x;
  }
  return wrong || n !== was ? `${n}` : t;
}
/** HTML "value sanitization algorithm". */
function sanitize(s, t, type = inputType(s)) {
  switch (type) {
    case 'text': case 'search': case 'tel': case 'password': return t.replace(/[\r\n]/g, '');
    case 'url': return t.replace(/[\r\n]/g, '').replace(/^[\t\f ]+|[\t\f ]+$/g, '');
    case 'email': {
      const clean = (x) => asciiMail(x.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, ''));
      return hAttr(s.id, 'multiple') !== null ? t.split(',').map(clean).join(',') : clean(t.replace(/[\r\n]/g, ''));
    }
    case 'number': case 'date': case 'month': case 'week': case 'time': return Number.isNaN(NUMERIC[type].read(t)) ? '' : t;
    case 'datetime-local': { const n = NUMERIC[type].read(t); return Number.isNaN(n) ? '' : NUMERIC[type].write(n); }
    case 'range': return rangeValue(s, t);
    case 'color': return fieldColor(s, t);
    default: return t;
  }
}
/** The color of a color field: `#rrggbb`, or the `color()` form when the field asks for transparency or the wide space. */
function fieldColor(s, t) {
  const alpha = hAttr(s.id, 'alpha') !== null, wide = lower(hAttr(s.id, 'colorspace') ?? '') === 'display-p3';
  const c = /^[\t\n\f\r ]*$/.test(t) ? [0, 0, 0, 1] : hCColor(t, 0, 0, 0, 1) ?? [0, 0, 0, 1];
  let [r, g, b] = c;
  const own = wide && /^[\t\n\f\r ]*color\(\s*display-p3\s+(\S+)\s+(\S+)\s+([^\s/)]+)\s*(?:\/\s*[^)]+)?\)\s*$/i.exec(t);
  const a = alpha ? c[3] : 1;
  if (!wide) {
    const byte = (x) => Math.round(between(x, 0, 1) * 255);
    if (!alpha) return `#${[r, g, b].map((x) => pad(byte(x).toString(16))).join('')}`;
    const list = [r, g, b].map((x) => +between(x, 0, 1).toFixed(6)).join(' ');
    return a >= 1 ? `color(srgb ${list})` : `color(srgb ${list} / ${+a.toFixed(6)})`;
  }
  // sRGB → display-p3 (CSS Color 4: to linear light, from one set of primaries to the other, back).
  const flat = (x) => (Math.abs(x) <= 0.04045 ? x / 12.92 : Math.sign(x) * ((Math.abs(x) + 0.055) / 1.055) ** 2.4), bent = (x) => (Math.abs(x) <= 0.0031308 ? x * 12.92 : Math.sign(x) * (1.055 * Math.abs(x) ** (1 / 2.4) - 0.055));
  const [x, y, z] = [r, g, b].map(flat);
  [r, g, b] = [0.8224619687 * x + 0.1775380313 * y, 0.0331941989 * x + 0.9668058011 * y, 0.0170826307 * x + 0.0723974407 * y + 0.9105199286 * z].map(bent);
  // Already in that space: nothing to change, not even what is outside it.
  if (own) [r, g, b] = own.slice(1, 4).map((x) => (lower(x) === 'none' ? 0 : x.endsWith('%') ? parseFloat(x) / 100 : parseFloat(x) || 0));
  const list = [r, g, b].map((v) => `${+v.toFixed(6) + 0}`).join(' ');
  return a >= 1 ? `color(display-p3 ${list})` : `color(display-p3 ${list} / ${+a.toFixed(6)})`;
}

/** The part after `@` is written the way the network knows it. */
function asciiMail(t) {
  const i = t.lastIndexOf('@'), host = t.slice(i + 1);
  if (i < 0 || !/[^\x00-\x7f]/.test(host) || /[\s/?#:@\\[\]%]/.test(host)) return t;
  const u = hUrlParse(`https://${host}/`, null);
  return u === null ? t : `${t.slice(0, i + 1)}${u[HREF].slice(8, -1)}`;
}
/** Where `readonly` means something. */
const READONLY = new Set(['text', 'search', 'url', 'tel', 'email', 'password', 'date', 'month', 'week', 'time', 'datetime-local', 'number']);

// ---- the value of an <input>

const MODES = { __proto__: null, hidden: 'default', submit: 'default', image: 'default', reset: 'default', button: 'default', checkbox: 'on', radio: 'on', file: 'file' };
const modeOf = (type) => MODES[type] ?? 'value';
/** The value of a field whose value is its own (not the one of the attribute). */
const fieldValue = (s) => s.value ?? sanitize(s, hAttr(s.id, 'value') ?? '');
function setFieldValue(s, t) {
  const old = fieldValue(s), v = sanitize(s, t);
  s.value = v; s.typed = false; s.raw = undefined; s.badInput = false;
  if (v !== old) fieldEdited(s);
  if (v !== old) { s.selection = [v.length, v.length, 'none']; fieldMoved(s); }
  showField(s);
}
const notHere = (what) => fail('InvalidStateError', what === 'selection' ? "This kind of field does not support selection." : `This field has no ${what}`);
member(G.HTMLInputElement, {
  get value() {
    const s = E(this), type = inputType(s);
    switch (modeOf(type)) {
      case 'default': return hAttr(s.id, 'value') ?? '';
      case 'on': return hAttr(s.id, 'value') ?? 'on';
      case 'file': { const f = s.files ? S(s.files).items[0] : undefined; return f ? `C:\\fakepath\\${S(f).name}` : ''; }
      default: return fieldValue(s);
    }
  },
  set value(v) {
    const s = E(this), x = strNullEmpty(v);
    switch (modeOf(inputType(s))) {
      case 'default': case 'on': changeAttr(s, null, null, 'value', x); return;
      case 'file': if (x !== '') fail('InvalidStateError', 'The file name cannot be set'); if (s.files) s.files = undefined; return;
      default: setFieldValue(s, x);
    }
  },
  get valueAsNumber() { const k = numericOf(E(this)); return k ? k.read(fieldValue(E(this))) : NaN; },
  set valueAsNumber(v) {
    const n = +v, s = E(this), k = numericOf(s);
    if (n === Infinity || n === -Infinity) throw new TypeError('not a finite number');
    if (!k) notHere('number');
    setFieldValue(s, Number.isNaN(n) || (k.scale > 1 && inputType(s) !== 'time' && Math.abs(n) > 8.64e15) ? '' : k.write(n));
  },
  get valueAsDate() {
    const s = E(this), k = numericOf(s);
    if (!k?.date) return null;
    const n = k.read(fieldValue(s));
    return Number.isNaN(n) ? null : new Date(inputType(s) === 'month' ? dayNumber(1970 + fdiv(n, 12), mod(n, 12) + 1, 1) * DAY_MS : n);
  },
  set valueAsDate(v) {
    const s = E(this), k = numericOf(s);
    let n = NaN;
    if (v !== null && v !== undefined) { try { n = rApply(dateTime, v, []); } catch { throw new TypeError('not a Date'); } }
    if (!k?.date) notHere('date');
    if (!Number.isNaN(n) && inputType(s) === 'month') { const [y, m] = dayParts(fdiv(n, DAY_MS)); n = (y - 1970) * 12 + m - 1; }
    setFieldValue(s, Number.isNaN(n) ? '' : k.write(n));
  },
  stepUp(n = 1) { stepField(E(this), n | 0, 1); },
  stepDown(n = 1) { stepField(E(this), n | 0, -1); },
  get indeterminate() { return !!E(this).indeterminate; }, set indeterminate(v) { const s = E(this); s.indeterminate = !!v; showField(s); if (inputType(s) === 'checkbox') tellOpen(s); },
  get colorSpace() { return lower(hAttr(E(this).id, 'colorspace') ?? '') === 'display-p3' ? 'display-p3' : 'limited-srgb'; }, set colorSpace(v) { changeAttr(E(this), null, null, 'colorspace', str(v)); },
  get alpha() { return hAttr(E(this).id, 'alpha') !== null; }, set alpha(v) { const s = E(this); if (v) changeAttr(s, null, null, 'alpha', ''); else dropAttr(s, null, 'alpha'); },
  showPicker() { openPicker(E(this)); },
});
const dateTime = Date.prototype.getTime;
member(G.HTMLSelectElement, { showPicker() { openPicker(E(this)); } });
oDefine(G.HTMLSelectElement.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
oDefine(G.HTMLFormElement.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const PICKED = new Set(['color', 'date', 'datetime-local', 'month', 'time', 'week', 'file']);
/** The page engine opens its own list, calendar or color board; a page may ask only after the user did something. */
function openPicker(s) {
  if (!['input', 'select'].includes(s.local)) return;
  if (isDisabled(s) || (s.local === 'input' && hAttr(s.id, 'readonly') !== null && READONLY.has(inputType(s)))) notHere('picker now');
  const type = s.local === 'select' ? 'select' : inputType(s);
  if (type !== 'file' && type !== 'color' && originOf(docState(s)) !== originOf(topDocument(docState(s)))) fail('SecurityError', 'Not in a frame of another site');
  if (!userActive()) fail('NotAllowedError', 'The user did not ask for it');
  if (type === 'select' && !hShown(s)) fail('NotSupportedError', 'The list is not on the page');
  usedUp();
  showPicker_(s, type);
}
const hShown = (s) => connected(s) && hRects(s.id).length !== 0;
/** `stepUp` (`dir` 1) and `stepDown` (-1), HTML 4.10.5.4. */
function stepField(s, times, dir) {
  const k = numericOf(s), step = k ? stepOf(s, k) : null;
  if (step === null) notHere('steps');
  const low = lowest(s, k), high = highest(s, k), base = stepBase(s, k), snap = (n, up) => tidy(base + (up ? Math.ceil((n - base) / step - 1e-9) : Math.floor((n - base) / step + 1e-9)) * step, base, step);
  if (low !== null && high !== null && (low > high || snap(low, true) > high)) return;
  const read = k.read(fieldValue(s)), from = Number.isNaN(read) ? 0 : read;
  let n = onStep(from, base, step) ? tidy(from + dir * times * step, from, step) : snap(from, dir > 0);
  if (low !== null && n < low) n = snap(low, true);
  if (high !== null && n > high) n = snap(high, false);
  if (!Number.isNaN(read) && (dir < 0 ? n > from : n < from)) return;
  setFieldValue(s, k.write(n));
}
/** The "type change" steps of 4.10.5, after the attribute moved from `old`. */
function typeChanged(s, old) {
  const was = lower(old ?? ''), before = INPUT_TYPES.has(was) ? was : 'text', type = inputType(s);
  if (before === type) return;
  fieldTypeChanged(s);
  const from = modeOf(before), to = modeOf(type);
  if (from === 'value' && (to === 'default' || to === 'on')) {
    const v = s.value ?? sanitize(s, hAttr(s.id, 'value') ?? '', before);
    s.value = undefined;
    if (v !== '' && v !== hAttr(s.id, 'value')) changeAttr(s, null, null, 'value', v);
  } else if (from !== 'value' && to === 'value') s.value = undefined;
  else if (from !== 'file' && to === 'file') { s.value = undefined; s.files = undefined; }
  if (s.value !== undefined) s.value = sanitize(s, s.value);
  if (!SELECTABLE.has(before) && SELECTABLE.has(type)) s.selection = [0, 0, 'none'];
  if (type === 'radio' && marked(s)) onlyRadio(s);
  showField(s);
}
/** An attribute of a field changed: what it holds may no longer be allowed. */
function fieldAttribute(s, local, old, value) {
  if (s.local === 'input') {
    switch (local) {
      case 'type': typeChanged(s, old); if (X.focusCount && X.ringOn === false && docState(s).active === s && connected(s)) showFocus(s); break;
      case 'multiple': case 'min': case 'max': case 'step': case 'alpha': case 'colorspace': if (s.value !== undefined) { s.value = sanitize(s, s.value); showField(s); } break;
      case 'checked': if (!s.dirtyChecked) { s.checked = undefined; if (value !== null && inputType(s) === 'radio') onlyRadio(s); } break;
      case 'name': case 'form': if (inputType(s) === 'radio' && marked(s)) onlyRadio(s); break;
      case 'value': if (s.value === undefined && s.selection) { const n = fieldValue(s).length; s.selection = [Math.min(s.selection[0], n), Math.min(s.selection[1], n), s.selection[2]]; } break;
      default:
    }
  }
}
/** The other buttons of the group let go. */
function onlyRadio(s) { for (const o of radioGroup(s)) if (o !== s && marked(o)) { o.checked = false; showField(o); } }
const marked = (s) => s.checked ?? hAttr(s.id, 'checked') !== null;

// ---- what is wrong with a field

/** Range, step, and text that is no number. */
function numberProblems(s, out) {
  const k = numericOf(s);
  if (s.badInput) out.push('badInput');
  if (!k) return;
  const n = k.read(fieldValue(s));
  if (Number.isNaN(n)) return;
  const low = lowest(s, k), high = highest(s, k), step = stepOf(s, k);
  if (inputType(s) === 'time' && low !== null && high !== null && high < low) { if (n > high && n < low) out.push('rangeUnderflow', 'rangeOverflow'); } else {
    if (low !== null && n < low) out.push('rangeUnderflow');
    if (high !== null && n > high) out.push('rangeOverflow');
  }
  if (step !== null && !onStep(n, stepBase(s, k), step)) out.push('stepMismatch');
}
const limited = (s, k) => lowest(s, k) !== null || highest(s, k) !== null;
/** The words of `:valid`, `:in-range` … for a field, a form or a fieldset. */
function validWords(s) {
  if (s.ns !== HTML) return [];
  const out = [];
  if (s.local === 'form' || s.local === 'fieldset') {
    const list = s.local === 'form' ? formControls(s, true) : hElements(s.id).filter((id) => hName(id)[0] === HTML && (LISTED.has(hName(id)[2]) || isFaceId(id)));
    out.push(list.some((id) => { const c = S(wrap(id)); return willValidate(c) && problems(c).length; }) ? 'invalid' : 'valid');
  } else if (CHECKED_FIELDS.has(s.local) && willValidate(s)) {
    const p = problems(s), k = numericOf(s);
    out.push(p.length ? 'invalid' : 'valid');
    if (s.used) out.push(p.length ? 'user-invalid' : 'user-valid');
    if (k && limited(s, k)) out.push(p.includes('rangeUnderflow') || p.includes('rangeOverflow') ? 'out-of-range' : 'in-range');
  }
  return out;
}
const CHECKED_FIELDS = new Set(['input', 'button', 'select', 'textarea', 'output', 'object']);
const writeValid = (s) => { const words = [...openWords(s), ...validWords(s)].join(' '); if (words !== (s.validWords ?? '')) { s.validWords = words; hMarks(s.id, words); } };
/** A field made by a script: the page engine hears of it from now on. */
function fieldMade(s) { X.validTold = true; writeValid(s); }
/** Before a selector that asks about them: the marks of every field in the tree are written again. */
function freshFields(root, selectors) {
  if (/:(?:playing|paused|seeking|muted)/.test(selectors)) for (const id of hByTags(rootState(root).id, 'video audio')) { const s = S(wrap(id)); if (s.ns === HTML) tellOpen(s); }
  if (selectors.includes('has-slotted')) for (const id of hByTags(rootState(root).id, 'slot')) { const s = S(wrap(id)); if (s.ns === HTML) tellSlot(s); }
  if (!selectors.includes('valid') && !selectors.includes('-range')) return;
  for (const id of hByTags(rootState(root).id, 'form fieldset input button select textarea')) { const s = S(wrap(id)); if (s.ns === HTML) writeValid(s); }
}
/** The page engine paints `:invalid` by these marks: from the end of the parsing on they follow every change of a field. */
function tellValid(s) {
  if (s.ns !== HTML) return;
  if (s.local === 'option') { s = selectOf(s); if (!s) return; }
  writeValid(s);
  tellAround(s);
}
/** The form and the fieldsets around a field that has changed. */
function tellAround(s) {
  const f = formOf(s);
  if (f) writeValid(S(f));
  for (let p = hParent(s.id); p !== null; p = hParent(p)) if (hKind(p) === ELEMENT && hName(p)[2] === 'fieldset') writeValid(S(wrap(p)));
}

// ---- the selection inside a text field

const SELECTABLE = new Set(['text', 'search', 'url', 'tel', 'password']);
const selects = (s) => s.local === 'textarea' || SELECTABLE.has(inputType(s));
/** (When the text that a `<textarea>` has until somebody writes in it changes, the place where one writes goes to its beginning.) */
const selectionOf = (s) => { const v = s.self.value, n = v.length; if (s.value === undefined && s.selection && s.local === 'textarea') { if (s.selection.of === undefined) s.selection.of = v; else if (s.selection.of !== v) s.selection = [0, 0, 'none']; } const [a, b, d] = s.selection ?? [0, 0, 'none']; return [Math.min(a, n), Math.min(b, n), d ?? 'none']; };
/** The selection in a field moved: `selectionchange` on the field, once for several changes. */
function fieldMoved(s) {
  if (s.moveTold || !connected(s) || !isTextField(s)) return;
  s.moveTold = true;
  addTimer(() => { s.moveTold = false; if (connected(s)) dispatch(s, s.self, makeEvent(Event, 'selectionchange', { bubbles: true })); if (connected(s) && rootState(s).host) { const d = docState(s); dispatch(d, d.self, makeEvent(Event, 'selectionchange', {})); } }, 0, false, []);
}
/** `quiet` = the user has moved only the place where he writes: nothing is selected, so there is no `select`. */
function setSelection(s, a, b, dir, quiet = false) {
  s.picks = (s.picks ?? 0) + 1;
  const n = s.self.value.length, end = Math.min(b, n), start = Math.min(a, end), d = dir === 'forward' || dir === 'backward' ? dir : 'none', old = selectionOf(s);
  s.selection = [start, end, d];
  s.selection.of = s.self.value;
  if (old[0] === start && old[1] === end && old[2] === d) return;
  fieldMoved(s);
  if (s.selectTold || (quiet && start === end)) return;
  s.selectTold = true;
  addTimer(() => { s.selectTold = false; dispatch(s, s.self, makeEvent(Event, 'select', { bubbles: true })); }, 0, false, []);
}
const END_MODES = ['select', 'start', 'end', 'preserve'];
const textSelection = {
  get selectionStart() { const s = E(this); return selects(s) ? selectionOf(s)[0] : null; },
  set selectionStart(v) { const s = E(this); if (!selects(s)) notHere('selection'); const [, b, d] = selectionOf(s), a = v >>> 0; setSelection(s, a, Math.max(a, b), d); },
  get selectionEnd() { const s = E(this); return selects(s) ? selectionOf(s)[1] : null; },
  set selectionEnd(v) { const s = E(this); if (!selects(s)) notHere('selection'); const [a, , d] = selectionOf(s); setSelection(s, a, v >>> 0, d); },
  get selectionDirection() { const s = E(this); return selects(s) ? selectionOf(s)[2] : null; },
  set selectionDirection(v) { const s = E(this), d = str(v); if (!selects(s)) notHere('selection'); const [a, b] = selectionOf(s); setSelection(s, a, b, d); },
  setSelectionRange(start, end, direction = undefined) {
    const s = E(this);
    if (arguments.length < 2) few(2, arguments.length);
    const a = start >>> 0, b = end >>> 0, d = direction === undefined ? 'none' : str(direction);
    if (!selects(s)) notHere('selection');
    setSelection(s, a, b, d);
  },
  select() { const s = E(this); if (selects(s) || (s.local === 'input' && TEXT_TYPES.has(inputType(s)))) { setSelection(s, 0, Infinity, 'none'); if (docState(s).active !== s && (!X.framed || mayFocus(caller()))) focusElement(s); } },
  setRangeText(text, from = undefined, to = undefined, mode = 'preserve') {
    const s = E(this), n = arguments.length;
    if (n < 1) few(1, n);
    if (n === 2) few(3, n);
    const x = str(text);
    let a = from >>> 0, b = to >>> 0;
    mode = str(mode);
    if (!END_MODES.includes(mode)) throw new TypeError(`${mode} is not a way to select`);
    if (!selects(s)) notHere('selection');
    const v = s.self.value, old = selectionOf(s);
    if (n === 1) [a, b] = old; else if (a > b) fail('IndexSizeError', 'The start is after the end');
    a = Math.min(a, v.length); b = Math.min(b, v.length);
    s.value = v.slice(0, a) + x + v.slice(b); s.typed = false;
    fieldEdited(s, a, b - a, x.length);
    const end = a + x.length;
    let [start, stop] = [end, end];
    if (mode === 'select') start = a; else if (mode === 'start') start = stop = a;
    else if (mode === 'preserve') {
      const more = x.length - (b - a);
      start = old[0] > b ? old[0] + more : old[0] > a ? a : old[0];
      stop = old[1] > b ? old[1] + more : old[1] > a ? end : old[1];
    }
    showField(s);
    s.selection = old;
    setSelection(s, start, stop, 'none');
  },
};
member(G.HTMLInputElement, textSelection);
member(G.HTMLTextAreaElement, textSelection);
member(G.HTMLTextAreaElement, {
  set value(v) {
    const s = E(this), old = this.value;
    s.value = strNullEmpty(v).replace(/\r\n?/g, '\n'); s.typed = false;
    if (s.value !== old) fieldEdited(s);
    if (s.value !== old) { s.selection = [s.value.length, s.value.length, 'none']; fieldMoved(s); }
    showField(s);
  },
  get value() { const s = E(this); return (s.value ?? childText(s)).replace(/\r\n?/g, '\n'); },
});

// ---- small ones

member(G.HTMLOutputElement, {
  get value() { return hText(E(this).id); }, set value(v) { const s = E(this), t = str(v); s.defaultText ??= hText(s.id); setTextContent(s, t); },
  get defaultValue() { const s = E(this); return s.defaultText ?? hText(s.id); },
  set defaultValue(v) { const s = E(this), t = str(v); if (s.defaultText === undefined) setTextContent(s, t); else s.defaultText = t; },
});
{
  const get = oGetDesc(G.HTMLOutputElement.prototype, 'htmlFor').get;
  oDefine(G.HTMLOutputElement.prototype, 'htmlFor', { get, set(v) { changeAttr(E(this), null, null, 'for', str(v)); }, enumerable: true, configurable: true });
}
member(G.HTMLProgressElement, { get position() { return hAttr(E(this).id, 'value') === null ? -1 : this.value / this.max; } });
member(G.HTMLLegendElement, { get form() { const p = hParent(E(this).id), s = p === null || hKind(p) !== ELEMENT ? null : S(wrap(p)); return s && s.ns === HTML && s.local === 'fieldset' ? formOf(s) : null; } });

// ---- names and numbers on a form: `form.email`, `form[0]`

const formListed = (s) => formControls(s, false);
/** The pictures of a form count only by name, when no field has it. */
const formPictures = (s) => hByTag(rootState(s).id, 'img').filter((id) => formOf(S(wrap(id))) === s.self);
const namesIt = (id, name) => hAttr(id, 'id') === name || hAttr(id, 'name') === name;
function formNamed(s, name) {
  if (name === '' || s.noNames === X.version) return undefined;
  const map = (s.namesAt === X.version ? s.names : undefined) ?? (s.namesAt = X.version, s.names = new Map());
  if (map.has(name)) return map.get(name);
  let list = formListed(s).filter((id) => namesIt(id, name)), out;
  if (list.length === 0) list = formPictures(s).filter((id) => namesIt(id, name));
  if (list.length === 0) {
    const past = s.pastNames?.get(name);
    if (past && formOf(S(past)) === s.self) out = past; else if (past) s.pastNames.delete(name);
  } else if (list.length === 1) (s.pastNames ??= new Map()).set(name, out = wrap(list[0]));
  else out = makeList(RadioNodeList.prototype, nodeListHandler, { items: null, ids: [], compute: () => { const l = formListed(s).filter((id) => namesIt(id, name)); return l.length ? l : formPictures(s).filter((id) => namesIt(id, name)); }, version: -1, tree: false });
  map.set(name, out);
  return out;
}
function formNames(s) {
  const out = new Set();
  for (const id of [...formListed(s), ...formPictures(s)]) for (const a of ['id', 'name']) { const n = hAttr(id, a); if (n) out.add(n); }
  if (s.pastNames) for (const [n, el] of s.pastNames) if (formOf(S(el)) === s.self) out.add(n);
  return [...out];
}
const indexKey = (k) => { if (typeof k !== 'string') return -1; const c = k.charCodeAt(0); if (!(c >= 48 && c <= 57)) return -1; const n = k >>> 0; return n !== 4294967295 && `${n}` === k ? n : -1; };
/** What the form itself answers for a key, as a property; undefined = look at the object. */
function formProperty(t, k) {
  if (typeof k !== 'string') return undefined;
  const s = S(t), i = indexKey(k);
  if (i >= 0) { const id = formListed(s)[i]; return id === undefined ? undefined : { value: wrap(id), writable: false, enumerable: true, configurable: true }; }
  // (What a script has put on the form itself stays in front.)
  const v = oGetDesc(t, k) === undefined ? formNamed(s, k) : undefined;
  return v === undefined ? undefined : { value: v, writable: false, enumerable: false, configurable: true };
}
const { defineProperty: rDefine, deleteProperty: rDelete } = Reflect;
const formHandler = {
  get(t, k, r) { const p = formProperty(t, k); return p ? p.value : rGet(t, k, r); },
  has: (t, k) => formProperty(t, k) !== undefined || k in t,
  getOwnPropertyDescriptor: (t, k) => formProperty(t, k) ?? oGetDesc(t, k),
  ownKeys(t) { const s = S(t); return [...new Set([...formListed(s).map((_, i) => `${i}`), ...formNames(s), ...rOwnKeys(t)])]; },
  set(t, k, v, r) { if (indexKey(k) >= 0 || formProperty(t, k)) return false; return rSet(t, k, v, r === S(t).self ? t : r); },
  defineProperty(t, k, d) { return indexKey(k) >= 0 || formProperty(t, k) ? false : rDefine(t, k, d); },
  deleteProperty(t, k) { return formProperty(t, k) ? false : rDelete(t, k); },
  preventExtensions: () => false,
};

// ---- lists

/** Of a list where one line can be chosen, the last one chosen stays. */
function onlyOption(o) {
  const p = selectOf(o);
  if (p && hAttr(p.id, 'multiple') === null) for (const id of optionsOf(p)) if (id !== o.id) { const x = S(wrap(id)); if (isSelected(x)) x.selected = false; }
}
/** Radio buttons and options came into a tree: one that is chosen takes the place of the one chosen there. */
function choicesArrived(ids) {
  const list = [];
  for (const top of ids) {
    if (hKind(top) !== ELEMENT) continue;
    for (const id of [top, ...(hFirst(top) === null ? [] : hByTags(top, 'input option'))]) {
      const [ns, , local] = hName(id);
      if (ns !== HTML || (local !== 'input' && local !== 'option')) continue;
      const s = S(wrap(id));
      if (local === 'option' ? isSelected(s) : inputType(s) === 'radio' && marked(s)) list.push(s);
    }
  }
  // What was chosen before it came; the last one wins.
  for (const s of list) {
    if (s.local === 'option') { s.selected = true; onlyOption(s); const p = selectOf(s); if (p) { p.noneSelected = undefined; showField(p); } } else if (connected(s) || rootState(s).k !== ELEMENT || formOf(s) !== null) { s.checked = true; onlyRadio(s); }
  }
}
/** The text of an option, without what scripts and pictures in it say. */
function optionText(id) {
  let out = '';
  for (const c of hChildren(id)) {
    const k = hKind(c);
    if (k === TEXT || k === CDATA) out += hData(c);
    else if (k === ELEMENT) { const [ns, , n] = hName(c); if (!((n === 'script' && (ns === HTML || ns === SVG)) || (n === 'img' && ns === HTML))) out += optionText(c); }
  }
  return out;
}
/** `options[i] = option`, `options[i] = null`. */
function putOption(select, i, v) {
  const s = S(select), all = optionsOf(s);
  if (v === null || v === undefined) { if (all[i] !== undefined) wrap(all[i]).remove(); return; }
  if (!branded(v) || S(v).local !== 'option') throw new TypeError('not an <option>');
  if (i < all.length) { const old = wrap(all[i]); if (old !== v) old.parentNode.replaceChild(v, old); return; }
  for (let n = all.length; n < i && i < 100000; n++) select.appendChild(htmlElementLike(select, 'option'));
  select.appendChild(v);
}
const optionsHandler = {
  ...collectionHandler,
  set(t, k, v, r) { const i = indexKey(k); if (i >= 0) { putOption(S(t).select, i, v); return true; } return collectionHandler.set(t, k, v, r); },
  defineProperty(t, k, d) { const i = indexKey(k); if (i >= 0) { if (!('value' in d)) return false; putOption(S(t).select, i, d.value); return true; } return collectionHandler.defineProperty(t, k, d); },
};
/** `form.elements.namedItem`: one field, or a list of them. */
function fieldsNamed(c, name) {
  if (name === '') return undefined;
  const list = listIds(c).filter((id) => namesIt(id, name));
  if (list.length < 2) return list.length ? wrap(list[0]) : undefined;
  return makeList(RadioNodeList.prototype, nodeListHandler, { items: null, ids: [], compute: () => listIds(c).filter((id) => namesIt(id, name)), version: -1, tree: false });
}
const controlsHandler = listHandler({ items: listItems, at: listAt, size: listSize, named: fieldsNamed, names(s) { const out = new Set(); for (const id of listIds(s)) for (const a of ['id', 'name']) { const n = hAttr(id, a); if (n) out.add(n); } return [...out]; } });
/** The same, for a whole `<select>`: `select[0]`. */
const selectHandler = {
  get(t, k, r) { const i = indexKey(k); return i < 0 ? rGet(t, k, r) : wrap(optionsOf(S(t))[i] ?? null) ?? undefined; },
  has(t, k) { const i = indexKey(k); return i < 0 ? k in t : i < optionsOf(S(t)).length; },
  getOwnPropertyDescriptor(t, k) { const i = indexKey(k); if (i < 0) return oGetDesc(t, k); const id = optionsOf(S(t))[i]; return id === undefined ? undefined : { value: wrap(id), writable: true, enumerable: true, configurable: true }; },
  ownKeys: (t) => [...optionsOf(S(t)).map((_, i) => `${i}`), ...rOwnKeys(t)],
  set(t, k, v, r) { const i = indexKey(k); if (i >= 0) { putOption(S(t).self, i, v); return true; } return rSet(t, k, v, r === S(t).self ? t : r); },
  defineProperty(t, k, d) { const i = indexKey(k); if (i >= 0) { if (!('value' in d)) return false; putOption(S(t).self, i, d.value); return true; } return rDefine(t, k, d); },
  deleteProperty(t, k) { const i = indexKey(k); return i >= 0 ? optionsOf(S(t))[i] === undefined : rDelete(t, k); },
  preventExtensions: () => false,
};

// ---- `autocomplete` (4.10.18.7.2): what the user keeps for this field

const FILLS = new Map();
for (const [group, names] of [
  ['off', 'off'], ['on', 'on'],
  ['normal', 'name honorific-prefix given-name additional-name family-name honorific-suffix nickname username new-password current-password one-time-code organization-title organization street-address address-line1 address-line2 address-line3 address-level4 address-level3 address-level2 address-level1 country country-name postal-code cc-name cc-given-name cc-additional-name cc-family-name cc-number cc-exp cc-exp-month cc-exp-year cc-csc cc-type transaction-currency transaction-amount language bday bday-day bday-month bday-year sex url photo'],
  ['contact', 'tel tel-country-code tel-national tel-area-code tel-local tel-local-prefix tel-local-suffix tel-extension email impp'],
]) for (const n of names.split(' ')) FILLS.set(n, group);
function fillHints(s) {
  const list = (hAttr(s.id, 'autocomplete') ?? '').split(/[\t\n\f\r ]+/).filter(Boolean).map(lower);
  if (list.length === 0) return '';
  const out = [];
  let i = list.length - 1;
  if (list[i] === 'webauthn') { out.unshift(list[i--]); if (i < 0) return 'webauthn'; }
  const group = FILLS.get(list[i]);
  if (group === undefined) return '';
  if (group === 'off' || group === 'on') return list.length > 1 || (s.local === 'input' && inputType(s) === 'hidden') ? '' : list[0];
  out.unshift(list[i--]);
  if (i >= 0 && group === 'contact' && ['home', 'work', 'mobile', 'fax', 'pager'].includes(list[i])) out.unshift(list[i--]);
  if (i >= 0 && (list[i] === 'shipping' || list[i] === 'billing')) out.unshift(list[i--]);
  if (i >= 0 && list[i].startsWith('section-')) out.unshift(list[i--]);
  return i >= 0 ? '' : out.join(' ');
}
for (const X of [G.HTMLInputElement, G.HTMLSelectElement, G.HTMLTextAreaElement]) member(X, { get autocomplete() { return fillHints(E(this)); }, set autocomplete(v) { changeAttr(E(this), null, null, 'autocomplete', str(v)); } });

// ---- keys in a field that holds no text

/** Where Tab stops in a group of radio buttons: at the chosen one, else at the first. */
function radioStop(s) { const g = radioGroup(s).filter((o) => !isDisabled(o)); return (g.find(isChecked) ?? g[0] ?? s) === s; }
const tellChange = (s) => { dispatch(s, s.self, inputEvent(Event, 'input', { bubbles: true, composed: true })); dispatch(s, s.self, inputEvent(Event, 'change', { bubbles: true })); };
/** The user points at a line of a list that shows several. With Ctrl one more is chosen (or let go). */
function pickLine(t, y) {
  const s = S(t).local === 'option' ? selectOf(S(t)) : S(t);
  if (!s || s.ns !== HTML || s.local !== 'select' || isDisabled(s) || displaySize(s) < 2) return;
  const all = optionsOf(s), many = hAttr(s.id, 'multiple') !== null, box = innerBox(s, 'padding');
  const i = S(t).local === 'option' ? all.indexOf(S(t).id) : box ? Math.floor((y - box[1] + (hScroll(s.id)?.[1] ?? 0)) / (box[3] / displaySize(s))) : -1;
  if (all[i] !== undefined) chooseOption(s, all[i], many && held.ctrlKey);
}
/** The user chooses an option; `flip` = only this one changes, the others stay. */
function chooseOption(s, id, flip) {
  if (optionOff(id)) return;
  const all = optionsOf(s), o = S(wrap(id)), was = selectedIds(s).join(), on = flip ? !isSelected(o) : true;
  if (!flip) for (const x of all) S(wrap(x)).selected = false;
  o.selected = on; o.dirtySelected = true; s.noneSelected = undefined; X.choices = true;
  showField(s);
  if (!flip || s.lineFrom === undefined) s.lineFrom = id;
  s.lineEnd = id;
  showChosen(s);
  if (selectedIds(s).join() !== was) tellChange(s);
}
/** A letter goes to the next option that starts with it. */
function typeLine(s, key) {
  const all = optionsOf(s), from = s.self.selectedIndex, k = lower(key);
  for (let n = 1; n <= all.length; n++) {
    const i = (from + n) % all.length;
    if (optionOff(all[i]) || !lower(wrap(all[i]).label).startsWith(k)) continue;
    const moved = i !== from;
    s.self.selectedIndex = i;
    if (moved) tellChange(s);
    return;
  }
}
/** True = the arrow did something here. */
function arrowKey(s, key) {
  const up = key === 'ArrowUp' || key === 'ArrowRight', vertical = key === 'ArrowUp' || key === 'ArrowDown';
  if (s.ns !== HTML || isDisabled(s)) return false;
  if (s.local === 'select') {
    const many = hAttr(s.id, 'multiple') !== null;
    if (!vertical && (many || displaySize(s) > 1) && !SLIDES.has(key)) return false;
    const all = optionsOf(s), good = all.map((id, i) => i).filter((i) => !optionOff(all[i])), was = selectedIds(s).join(), end = s.lineEnd !== undefined && all.includes(s.lineEnd) ? all.indexOf(s.lineEnd) : s.self.selectedIndex;
    if (good.length === 0) return true;
    const next = key === 'Home' ? good[0] : key === 'End' ? good[good.length - 1] : key === 'PageUp' ? good.findLast((i) => i <= end - 10) ?? good[0] : key === 'PageDown' ? good.find((i) => i >= end + 10) ?? good[good.length - 1]
      : (up || key === 'ArrowLeft') && key !== 'ArrowRight' ? good.findLast((i) => i < end) : good.find((i) => i > end);
    if (next === undefined) return true;
    if (!many) { s.self.selectedIndex = next; s.lineFrom = s.lineEnd = undefined; if (selectedIds(s).join() !== was) tellChange(s); return true; }
    // With Shift all the lines from where the choosing has begun; with Ctrl only the place moves.
    if (held.ctrlKey) { s.lineEnd = all[next]; return true; }
    const from = held.shiftKey ? Math.max(0, all.indexOf(s.lineFrom ?? all[Math.max(0, end)])) : next;
    for (const [i, id] of all.entries()) { const o = S(wrap(id)); if (!optionOff(id)) { o.selected = i >= Math.min(from, next) && i <= Math.max(from, next); o.dirtySelected = true; } }
    s.lineFrom = all[from]; s.lineEnd = all[next]; X.choices = true; showField(s); showChosen(s);
    if (selectedIds(s).join() !== was) tellChange(s);
    return true;
  }
  if (s.local !== 'input') return false;
  const type = inputType(s);
  if (SLIDES.has(key)) {
    if (type !== 'range') return false;
    const k = numericOf(s), low = lowest(s, k), high = Math.max(low, highest(s, k)), old = s.self.value, at = k.read(old), n = key === 'Home' ? low : key === 'End' ? high : at + (key === 'PageUp' ? 1 : -1) * (high - low) / 10;
    setFieldValue(s, k.write(Math.min(high, Math.max(low, n))));
    if (s.self.value !== old) tellChange(s);
    return true;
  }
  if (type === 'radio') {
    const g = radioGroup(s).filter((o) => !isDisabled(o)), i = g.indexOf(s), o = g[(i + (key === 'ArrowUp' || key === 'ArrowLeft' ? -1 : 1) + g.length) % g.length];
    if (o && o !== s) { focusElement(o); o.self.scrollIntoView({ block: 'nearest', inline: 'nearest' }); clickElement(o, null); }
    return true;
  }
  if ((type !== 'range' && !(type === 'number' && vertical)) || hAttr(s.id, 'readonly') !== null) return false;
  const old = s.self.value;
  if (type === 'number' && old !== '') { const k = numericOf(s), n = k.read(old), end = up ? highest(s, k) : lowest(s, k); if (end !== null && end !== undefined && (up ? n >= end : n <= end)) return true; }
  const go = () => { if (stepOf(s, numericOf(s)) === null) setFieldValue(s, `${numericOf(s).read(old) + (up ? 1 : -1)}`); else stepField(s, 1, up ? 1 : -1); };
  if (type === 'number') {
    // (The page hears first what it will be, as if it had been typed: many pages let through only digits.)
    const was = [s.value, s.raw, s.typed, s.badInput, s.selection];
    go();
    const next = s.self.value;
    [s.value, s.raw, s.typed, s.badInput, s.selection] = was;
    showField(s);
    if (next === old || !dispatch(s, s.self, inputEvent(InputEvent, 'beforeinput', { bubbles: true, cancelable: true, composed: true, inputType: 'insertText', data: next })) || !connected(s) || !docState(s).view || s.self.value !== old) return true;
  }
  go();
  if (s.self.value !== old) tellChange(s);
  return true;
}
/** `wrap=hard`: the text is sent with the line ends the user sees. */
function wrappedText(s) {
  const t = s.self.value;
  if (lower(hAttr(s.id, 'wrap') ?? '') !== 'hard') return t;
  const n = upTo(hAttr(s.id, 'cols'), 1, 20);
  return t.split('\n').map((l) => { const a = Array.from(l), out = []; for (let i = 0; i < a.length || i === 0; i += n) out.push(a.slice(i, i + n).join('')); return out.join('\n'); }).join('\n');
}
