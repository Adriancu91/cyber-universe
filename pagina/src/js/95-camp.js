// A text field under the hands of the user: the mouse puts the caret between two letters and selects, the keys move by words and
// lines, Ctrl+Z takes back. Links opened behind (Ctrl, the middle button). What the page engine asks: was the key used, what is selected.

const isTextField = (s) => s.k === ELEMENT && s.ns === HTML && (s.local === 'textarea' || (s.local === 'input' && TEXT_TYPES.has(inputType(s)))) && !isDisabled(s);
const fieldText = (s) => { if (isWhen(s)) return whenShown(s)[0]; const t = s.raw ?? s.self.value; return s.local === 'input' && inputType(s) === 'password' ? '\u2022'.repeat(t.length) : t; };
const fieldFont = (id) => { const v = (p, or) => { const x = hStyle(id, p); return x === null || x === '' ? or : x; }; return `${v('font-style', 'normal')} ${v('font-weight', '400')} ${v('font-size', '16px')} ${v('font-family', 'sans-serif')}`; };
/** Before which letter is this place of the window? The page engine knows (`Pagina::field_hit`); else it is measured. */
function letterAt(s, x, y) {
  const d = docState(s), [dx, dy] = frameOf(d) ? frameShift(d) : [0, 0], t = fieldText(s), told = hFull('letter', s.id, x - dx, y - dy);
  if (typeof told === 'number') return Math.max(0, Math.min(t.length, told));
  const [bx, by, w] = innerBox(s, 'padding'), [sx, sy] = hScroll(s.id) ?? [0, 0], font = fieldFont(s.id), wide = (a) => { if (a === '') return 0; const r = hCText(0, font, a, 0, 0); if (!r) return 0; hCDrop(r[0]); return r[1]; };
  let from = 0, line = t;
  if (s.local === 'textarea') {
    const high = parseFloat(hStyle(s.id, 'line-height')) || (parseFloat(hStyle(s.id, 'font-size')) || 16) * 1.2, all = t.split('\n'), n = Math.max(0, Math.min(all.length - 1, Math.floor((y - dy - by + sy) / high)));
    for (let i = 0; i < n; i++) from += all[i].length + 1;
    line = all[n];
  }
  const side = hStyle(s.id, 'text-align'), spare = side === 'right' || side === 'end' || side === 'center' ? Math.max(0, w - wide(line)) : 0;
  const at = x - dx - bx + sx - (side === 'center' ? spare / 2 : spare);
  if (at <= 0) return from;
  // (The first place that lies further right, then the nearer of the two.)
  let low = 0, high = line.length;
  while (low < high) { const m = (low + high) >> 1; if (wide(line.slice(0, m)) < at) low = m + 1; else high = m; }
  if (low > 0 && at - wide(line.slice(0, low - 1)) < wide(line.slice(0, low)) - at) low--;
  return from + wholeLetters(line.slice(0, low)).length;
}
const inWord = (c) => c !== undefined && /[\p{L}\p{N}\p{M}_]/u.test(c);
function wordAround(t, i) {
  if (!inWord(t[i]) && !inWord(t[i - 1])) return [Math.min(i, t.length), Math.min(i + 1, t.length)];
  let a = i, b = i;
  while (a > 0 && inWord(t[a - 1])) a--;
  while (b < t.length && inWord(t[b])) b++;
  return [a, b];
}
const pickSpan = (s, fixed, to) => setSelection(s, Math.min(fixed, to), Math.max(fixed, to), to < fixed ? 'backward' : fixed === to ? 'none' : 'forward', true);
/** The mouse over a field (`pickText`). True = it was for it. */
function pickField(kind, target, x, y, count) {
  if (kind === 'up') {
    const was = picking.field !== undefined, slid = picking.slide;
    picking.field = undefined; picking.slide = undefined;
    if (slid !== undefined) valueChosen(slid, fieldValue(slid), true);
    return was || slid !== undefined;
  }
  if (kind === 'move' && picking.slide !== undefined) { if (connected(picking.slide)) valueChosen(picking.slide, slideTo(picking.slide, x, y), false); return true; }
  if (kind === 'move') {
    const f = picking.field;
    if (f === undefined) return false;
    if (connected(f.s)) pickSpan(f.s, f.fixed, letterAt(f.s, x, y));
    return true;
  }
  picking.field = undefined;
  const s = S(target);
  if (s.k === ELEMENT && s.ns === HTML && s.local === 'input' && inputType(s) === 'range' && !isDisabled(s)) { picking.slide = s; valueChosen(s, slideTo(s, x, y), false); return true; }
  if (isWhen(s)) { whenPressed(s, x, y); return true; }
  if (!isTextField(s)) return false;
  const i = letterAt(s, x, y), t = fieldText(s);
  if (count === 2) { const [a, b] = wordAround(t, i); setSelection(s, a, b, 'forward'); return true; }
  if (count >= 3) { setSelection(s, t.lastIndexOf('\n', i - 1) + 1, t.indexOf('\n', i) < 0 ? t.length : t.indexOf('\n', i), 'forward'); return true; }
  let fixed = i;
  if (held.shiftKey) { const [a, b, dir] = selectionOf(s); fixed = dir === 'backward' ? b : a; }
  pickSpan(s, fixed, i);
  picking.field = { s, fixed };
  return true;
}
/** Is this place in what is selected in the field (so that a press may drag it)? */
const pressedInside = (s, x, y) => { const [a, b] = selectionOf(s); if (a === b) return false; const i = letterAt(s, x, y); return i >= a && i <= b; };

// ---- what slides (`<input type=range>`)

/** The value at this place of the window. The button that is held is as wide as the box is high, at most 16 (as ours are drawn). */
function slideTo(s, x, y) {
  const d = docState(s), [dx, dy] = frameOf(d) ? frameShift(d) : [0, 0], [bx, by, w, h] = innerBox(s, 'padding'), k = numericOf(s), low = lowest(s, k), high = Math.max(low, highest(s, k));
  const turned = /^(?:vertical|sideways)/.test(hStyle(s.id, 'writing-mode') ?? ''), upright = turned || h > w, long = upright ? h : w, thumb = Math.min(16, upright ? w : h), at = turned && hStyle(s.id, 'direction') !== 'rtl' ? y - dy - by : upright ? by + h - (y - dy) : hStyle(s.id, 'direction') === 'rtl' ? bx + w - (x - dx) : x - dx - bx;
  return k.write(low + Math.min(1, Math.max(0, (at - thumb / 2) / Math.max(1, long - thumb))) * (high - low));
}

// ---- the keys that move

function caretGoes(s, key) {
  const t = s.raw ?? s.self.value, n = t.length, [a, b, dir] = selectionOf(s), word = held.ctrlKey || held.altKey, many = s.local === 'textarea';
  const back = key === 'ArrowLeft' || key === 'Home' || key === 'ArrowUp', from = dir === 'backward' ? a : b, start = t.lastIndexOf('\n', from - 1) + 1, stop = t.indexOf('\n', from) < 0 ? n : t.indexOf('\n', from);
  // (A password says nothing of its words.)
  const words = word && !(s.local === 'input' && inputType(s) === 'password');
  let to, goal;
  switch (key) {
    case 'ArrowLeft': to = word ? (words ? from - (/(?:[\p{L}\p{N}\p{M}_]+|[^\p{L}\p{N}\p{M}_\s]+)?\s*$/u.exec(t.slice(0, from))[0].length) : 0) : Math.max(0, from - letters(t, from, true)); break;
    case 'ArrowRight': to = word ? (words ? from + /^(?:[\p{L}\p{N}\p{M}_]+|[^\p{L}\p{N}\p{M}_\s]+)?\s*/u.exec(t.slice(from))[0].length : n) : Math.min(n, from + letters(t, from, false)); break;
    case 'Home': to = word ? 0 : start; break;
    case 'End': to = word ? n : stop; break;
    default: {
      if (!many || word) { to = back ? 0 : n; break; }
      // (Over shorter lines the place in the line is remembered.)
      goal = s.goal?.[0] === from ? s.goal[1] : from - start;
      if (back) to = start === 0 ? 0 : Math.min(t.lastIndexOf('\n', start - 2) + 1 + goal, start - 1);
      else if (stop === n) to = n; else { const end = t.indexOf('\n', stop + 1); to = Math.min(stop + 1 + goal, end < 0 ? n : end); }
    }
  }
  if (held.shiftKey) pickSpan(s, dir === 'backward' ? b : a, to); else if (a !== b && !word && (key === 'ArrowLeft' || key === 'ArrowRight')) setSelection(s, back ? a : b, back ? a : b, 'none', true); else setSelection(s, to, to, 'none', true);
  s.goal = goal === undefined ? undefined : [to, goal];
}

// ---- taking back. `s.past` = { back, on: [value, selection]…, kind, at, now: the value after the last change made by the user }

function keepPast(s, kind, data) {
  const p = (s.past ??= { back: [], on: [], kind: '', at: 0, now: null }), now = hNow(), v = s.raw ?? s.self.value;
  // A script has written something else: what was before is not ours to give back.
  if (p.now !== null && p.now !== v) p.back.length = 0;
  // (Letters typed one after the other go back together; what a script puts in by a command goes back by itself.)
  const [from, to] = selectionOf(s), word = kind === 'insertText' && data !== ' ' && from === to && typeof data === 'string' && data.length === letters(data, 0, false) ? 'letters' : '';
  if (!(word !== '' && p.kind === word && p.now === v && p.end === from && now - p.at < 2000)) { p.back.push([v, selectionOf(s).slice()]); if (p.back.length > 200) p.back.shift(); }
  p.on.length = 0; p.kind = word; p.at = now;
}
const keptPast = (s) => { if (s.past) { s.past.now = s.raw ?? s.self.value; s.past.end = selectionOf(s)[0]; } };
/** Ctrl+Z, Ctrl+Y in a field. True = something was taken back. */
function travelField(s, again) {
  const p = s.past, v = s.raw ?? s.self.value;
  if (!p || p.now !== v) { s.past = undefined; return false; }
  const from = again ? p.on : p.back;
  if (from.length === 0) return false;
  const type = again ? 'historyRedo' : 'historyUndo';
  if (!dispatch(s, s.self, inputEvent(InputEvent, 'beforeinput', { bubbles: true, cancelable: true, composed: true, inputType: type })) || from.length === 0) return false;
  const [old, sel] = from.pop();
  (again ? p.back : p.on).push([v, selectionOf(s).slice()]);
  if (s.typedFrom === undefined) s.typedFrom = v;
  s.value = s.local === 'input' ? sanitize(s, old) : old; s.raw = undefined; s.typed = true; s.selection = sel;
  p.kind = ''; p.now = s.self.value;
  showField(s); fieldMoved(s);
  dispatch(s, s.self, inputEvent(InputEvent, 'input', { bubbles: true, composed: true, inputType: type }));
  return true;
}

// ---- links opened behind

/** The user wants this link in a tab of its own: with Ctrl, or with the middle button. */
function linkBehind(a, front = false) {
  const s = S(a), d = docState(s), url = s.ns === SVG ? svgAttr(s, 'href') : hAttr(s.id, 'href'), u = url === null || !d.view ? null : docResolve(url, d);
  if (u === null || /^javascript:/i.test(u)) return;
  hNavigate(u, 'GET', null, '', false, true, true, null, ...comesFrom(d, linkPolicy(s), u, 'GET'), !front);
}
function middleClick(target) {
  for (let n = target; n !== null; n = eventParentNode(n)) { const s = S(n); if (s.k === ELEMENT && ['a', 'area'].includes(s.local) && hasActivation(s)) { linkBehind(n); return; } }
}

// ---- what the page engine wants to know

const SLIDES = new Set(['Home', 'End', 'PageUp', 'PageDown']);
const MOVES = new Set(['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End']);
/** Does the page do something with this key by itself (so that the browser does not scroll, nor search …)? */
function keyTaken(key) {
  const d = focusedDoc(), s = d.active, with_ = held.ctrlKey || held.metaKey, writes = s && connected(s) && isEditable(s);
  if (key === 'Tab' && !with_) return true;
  if (writes || (editing(d) !== null && (!s || !connected(s) || includesShadow(editHost(s.id) ?? s, s) && editHost(s.id) !== null))) {
    if (with_) return 'acvxzy'.includes(lower(key)) || (!writes && 'biu'.includes(lower(key))) || MOVES.has(key) || key === 'Backspace' || key === 'Delete';
    return (oneSign(key) && !held.altKey) || MOVES.has(key) || ['Enter', 'Backspace', 'Delete'].includes(key);
  }
  if (with_) return 'ac'.includes(lower(key));
  if (!s || !connected(s) || s.ns !== HTML || isDisabled(s)) return false;
  if (key === 'Enter') return hasActivation(s) || s.local === 'input';
  if (key === ' ') return ['button', 'summary', 'select', 'input'].includes(s.local);
  if (isWhen(s)) return key.length === 1 || key === 'Backspace' || key === 'Delete' || key === 'F4' || key.startsWith('Arrow');
  if (s.local === 'select') return key === 'Home' || key === 'End' || key.length === 1 || key === 'ArrowUp' || key === 'ArrowDown';
  return s.local === 'input' && ((key.startsWith('Arrow') && ['radio', 'range', 'number'].includes(inputType(s))) || (inputType(s) === 'range' && SLIDES.has(key)));
}
/** What is selected: [in a field?, node, place, node, place, from its end?, written in?]; null = nothing. */
function selectedNow() {
  const d = focusedDoc(), s = d.active;
  if (s && connected(s) && isTextField(s)) { const [a, b, dir] = selectionOf(s); return [true, s.id, a, s.id, b, dir === 'backward', isEditable(s)]; }
  const sel = d.view ? S(d.self.getSelection()) : null;
  if (!sel?.range) return null;
  const r = R(sel.range), host = editHost(r.sc) !== null;
  return r.sc === r.ec && r.so === r.eo && !host ? null : [false, r.sc, r.so, r.ec, r.eo, !!sel.backward, host];
}
if (!frame) hOn('selected', () => selectedNow()?.map(Number).join(' ') ?? '');

// ---- the buttons of a film, and those of the keyboard for music

/** What the user does with the controls that the page engine draws, or with the keys for music. */
function filmDoes(s, what, n) {
  if (!isMedia(s)) return false;
  const { self } = s;
  switch (what) {
    case 'play': self.play().catch(() => {}); return true;
    case 'pause': self.pause(); return true;
    case 'seek': if (Number.isFinite(n)) self.currentTime = n; return true;
    case 'volume': self.volume = Math.min(1, Math.max(0, n)); if (n > 0 && self.muted) self.muted = false; return true;
    case 'mute': self.muted = n > 0; return true;
    case 'rate': if (n >= 0.0625 && n <= 16) self.playbackRate = n; return true;
    default: return false;
  }
}
S(win).api.musicKey = (action, n) => {
  const h = S(win.navigator.mediaSession).handlers.get(action);
  if (h !== undefined) { try { h({ action, ...(action === 'seekto' ? { seekTime: n, fastSeek: false } : action.startsWith('seek') ? { seekOffset: n || 10 } : {}) }); } catch (x) { reportException(x, homeOf(h)); } return true; }
  const all = hByTags(S(document).id, MEDIA_PARTS).map((id) => S(wrap(id))).filter((s) => isMedia(s) && s.media && s.media.ready > 0), on = all.find((s) => !s.media.paused) ?? (X.lastFilm && connected(X.lastFilm) && all.includes(X.lastFilm) ? X.lastFilm : all[0]);
  if (on === undefined) return false;
  if (!on.media.paused) X.lastFilm = on;
  const at = on.self.currentTime;
  switch (action) {
    case 'play': case 'pause': return filmDoes(on, action, 0);
    case 'stop': return filmDoes(on, 'pause', 0);
    case 'seekforward': return filmDoes(on, 'seek', at + (n || 10));
    case 'seekbackward': return filmDoes(on, 'seek', Math.max(0, at - (n || 10)));
    case 'seekto': return filmDoes(on, 'seek', n);
    default: return false;
  }
};
if (!frame) {
  hOn('film', byUser((node, what, n) => filmDoes(S(wrap(node)), what, n)));
  // (The page that has something to play; the one in front first.)
  hOn('musicKey', byUser((action, n) => { for (const w of [...X.windows]) if (!S(w).dead && S(w).api.musicKey(action, n)) return true; return false; }));
}

/** Text that comes whole: from a board of emojis, from what was said aloud, from a way of writing with several keys for a sign. */
function textComes(text) {
  const d = focusedDoc(), f = fieldOf(d);
  inputView = d.view;
  if (f) { changeField(f, 'insertText', text, text); return true; }
  const e = editing(d);
  if (!e || text === '') return false;
  return edited(e, 'insertText', text, (x) => { for (const [i, l] of text.split('\n').entries()) { if (i) if (onlyPlain(x.host)) putLine(x); else putParagraph(x); if (l !== '') putText(x, l); } });
}
if (!frame) hOn('text', byUser((t) => textComes(t)));
