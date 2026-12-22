// Writes down every event of a page (the same file here and in Chromium), and does the steps of one gesture from `gesturi.js`.
const I = globalThis.__intrare, lines = [];
const log = globalThis.log = (...a) => { lines.push(`    ${a.map((x) => (x === undefined ? '∅' : String(x))).join(' ')}`); };
const TYPES = ['click', 'auxclick', 'dblclick', 'contextmenu', 'mousedown', 'mouseup', 'mousemove', 'mouseover', 'mouseout', 'pointerdown', 'pointerup', 'pointermove', 'pointerover', 'pointerout',
  'pointercancel', 'gotpointercapture', 'lostpointercapture', 'wheel', 'mousewheel', 'keydown', 'keypress', 'keyup', 'beforeinput', 'input', 'textInput', 'change', 'invalid', 'submit', 'reset', 'formdata', 'focus', 'blur', 'focusin', 'focusout', 'cut', 'copy', 'paste',
  'dragstart', 'drag', 'dragenter', 'dragover', 'dragleave', 'drop', 'dragend', 'toggle', 'beforetoggle', 'cancel', 'close', 'search', 'selectstart', 'compositionstart', 'compositionend', 'command', 'hashchange', 'popstate'];
// (Chromium sends these only where somebody listens on the element itself, not for a listener of the window. `DOMActivate`, an old event that nobody uses, is left out.)
const EDGE = ['mouseenter', 'mouseleave', 'pointerenter', 'pointerleave'];
// (These come when the browser has time: only that they came is compared.)
const LATER = ['selectionchange', 'select', 'scroll', 'scrollend'];
const name = (x) => { if (x === null || x === undefined) return String(x); if (x.window === x) return 'window'; if (x.nodeType === 9) return 'document'; if (x.nodeType === 3) return `"${x.data}"`; return x.id ? `#${x.id}` : x.nodeName?.toLowerCase() ?? String(x); };
const mods = (e) => ['ctrl', 'shift', 'alt', 'meta'].filter((k) => e[`${k}Key`]).join('+');
let later = {}, canceled = false;
const p0 = (e) => e.target?.window === e.target;
const what = (e, C) => {
  const o = [];
  if (e instanceof C.KeyboardEvent) o.push(JSON.stringify(e.key), e.code, e.keyCode, e.which, e.charCode, `loc${e.location}`, e.repeat ? 'repetat' : '', mods(e));
  else if (e instanceof C.MouseEvent) {
    o.push(`b${e.button}/${e.buttons}`, `d${e.detail}`, `${Math.round(e.clientX)},${Math.round(e.clientY)}`, `w${e.which}`, mods(e)); if (e.relatedTarget) o.push(`rel=${name(e.relatedTarget)}`);
    if (e instanceof C.PointerEvent) o.push(e.pointerType || '-', e.isPrimary ? 'P' : '-', `p${e.pressure}`, `${e.width}x${e.height}`, e.pointerId > 0 ? '' : `id${e.pointerId}`);
    if (e instanceof C.WheelEvent) o.push(e.deltaX, e.deltaY, e.deltaMode);
    // (Of a drag the buttons are not compared, nor the order of the kinds: Chromium takes them from the system.)
    if (e instanceof C.DragEvent) { o.splice(0, o.length, `${Math.round(e.clientX)},${Math.round(e.clientY)}`, e.dataTransfer?.effectAllowed.replace('uninitialized', 'all'), e.dataTransfer?.dropEffect, [...e.dataTransfer?.types ?? []].sort().join('|')); if (e.relatedTarget) o.push(`rel=${name(e.relatedTarget)}`); }
    if (e.type === 'pointercancel' || canceled) { canceled = /^pointer/.test(e.type); if (canceled) o.splice(2, 1); }
  } else if (e instanceof C.InputEvent) o.push(e.inputType, JSON.stringify(e.data), e.isComposing ? 'comp' : '', e.dataTransfer ? `dt=${[...e.dataTransfer.types].join('|')}` : '', e.type === 'beforeinput' ? `r${e.getTargetRanges().map((r) => `${name(r.startContainer)}:${r.startOffset}-${name(r.endContainer)}:${r.endOffset}`)}` : '');
  else if (e instanceof C.FocusEvent) o.push(`rel=${name(e.relatedTarget)}`);
  else if (e.type === 'submit') o.push(`cu=${name(e.submitter)}`);
  else if (/toggle/.test(e.type)) o.push(e.oldState, e.newState);
  // (For the window itself Chromium makes these two simpler than the standard says.)
  if (p0(e) && /^(focus|blur)$/.test(e.type)) return 'fereastra';
  return `${e.constructor.name} ${e.bubbles ? 'B' : '-'}${e.cancelable ? 'C' : '-'}${e.composed ? 'S' : '-'}${e.defaultPrevented ? '!' : ''}${e.isTrusted ? '' : ' FALS'} ${o.filter((x) => x !== '' && x !== undefined).join(' ')}`;
};
const said = new Set();
globalThis.watch = (w, pre = '') => {
  for (const t of TYPES) w.addEventListener(t, (e) => {
    const p = e.composedPath()[0], l = `    ${pre}${e.type} ${name(p)}${p !== e.target ? `(${name(e.target)})` : ''} ${what(e, w)}`;
    // (While something is dragged the same is said again and again.)
    if (/^drag(over)?$/.test(t)) { if (said.has(l)) return; said.add(l); } else if (t === 'dragstart') said.clear();
    lines.push(l);
  }, true);
  for (const x of w.document.querySelectorAll('*')) for (const t of EDGE) x.addEventListener(t, (e) => { if (e.target === x) lines.push(`    ${pre}${t} ${name(x)} ${what(e, w)}`); });
  for (const t of LATER) w.addEventListener(t, (e) => { later[`${pre}${t} ${name(e.target)}`] = 1; }, true);
};
const state = () => {
  const out = [], a = document.activeElement; let d = a; while (d?.shadowRoot?.activeElement) d = d.shadowRoot.activeElement;
  out.push(`activ=${name(a)}${d !== a ? `>${name(d)}` : ''}`);
  const all = [...document.querySelectorAll('input,textarea,select,details,dialog,[popover]')]; if (d && d !== a) all.push(d);
  for (const x of all) {
    const s = [];
    if (x.value !== undefined) s.push(JSON.stringify(x.value)); if (x.checked) s.push('bifat'); if (x.open) s.push('deschis');
    // ("none" and "forward" are the same for the standard: a browser may know only one of them.)
    try { if (x.selectionStart != null) s.push(`${x.selectionStart}-${x.selectionEnd}${x.selectionDirection === 'backward' ? 'b' : ''}`); } catch { /* not a field of text */ }
    if (x.multiple) s.push([...x.selectedOptions].map((y) => y.text).join('|')); if (x.popover != null) s.push(x.matches(':popover-open') ? 'deschis' : 'inchis');
    out.push(`${name(x)}=${s.join(' ')}`);
  }
  const c = document.querySelector('[contenteditable]'), q = getSelection();
  if (c) out.push(`${c.innerHTML}`, `sel=${name(q.anchorNode)}:${q.anchorOffset}-${name(q.focusNode)}:${q.focusOffset}`);
  else if (!/^(INPUT|TEXTAREA)$/.test(a?.nodeName)) out.push(`sel=${JSON.stringify(q.toString())}`);
  if (location.hash) out.push(location.hash);
  return out.join('  ');
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const SHIFTED = { Digit1: '!', Digit2: '@', Digit3: '#', Digit4: '$', Digit5: '%', Digit6: '^', Digit7: '&', Digit8: '*', Digit9: '(', Digit0: ')', Minus: '_', Equal: '+', BracketLeft: '{', BracketRight: '}', Backslash: '|', Semicolon: ':', Quote: '"', Backquote: '~', Comma: '<', Period: '>', Slash: '?' };
const PLAIN = { Minus: '-', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';', Quote: "'", Backquote: '`', Comma: ',', Period: '.', Slash: '/', Space: ' ', NumpadAdd: '+', NumpadSubtract: '-', NumpadEnter: 'Enter' };
let shift = false;
const keyOf = (c) => { if (/^Key/.test(c)) return shift ? c[3] : c[3].toLowerCase(); if (/^(Shift|Control|Alt|Meta)(Left|Right)$/.test(c)) return c.replace(/(Left|Right)$/, ''); if (shift && SHIFTED[c]) return SHIFTED[c]; if (/^Digit/.test(c)) return c[5]; if (c === 'Numpad5') return '5'; return PLAIN[c] ?? c; };
const key = async (t, c) => { if (I) { await 0; if (/^Shift/.test(c)) shift = t === 'down'; I.key(t, keyOf(c), c); } else await globalThis.__key(t, c); };
const el = (x) => document.querySelector(x);
const under = (x, y) => {
  // (In a frame of the page too.)
  const f = document.elementFromPoint(x, y); if (f?.contentDocument) { const b = f.getBoundingClientRect(), i = f.contentDocument.elementFromPoint(x - b.left, y - b.top); if (i) return i; }
  let h = document.elementFromPoint(x, y), r; while ((r = h?.shadowRoot)) { const i = r.elementFromPoint(x, y); if (!i || i === h) break; h = i; } return h ?? document.documentElement; };
const mid = (e, dx = 0, dy = 0) => { const b = e.getBoundingClientRect(); return [b.left + b.width / 2 + dx, b.top + b.height / 2 + dy]; };
const at = {};
const mouse = async (t, x, y, b = 0, hit) => { if (I) { await 0; const h = hit ?? under(x, y); if (t !== 'stay') Object.assign(at, { x, y, hit: h }); I.mouse(t, h, x, y, b); } else await globalThis.__mouse(t, x, y, b); };
/** What is there, or the element itself where our small tree of boxes (`src/asezare.rs`) does not know its place (SVG, what is in a button). */
const over = (e, p) => { const h = under(...p); for (let n = h; n; n = n.parentNode ?? n.host) if (n === e) return h; return e.isConnected && h.contains(e) ? e : h; };
const again = (s, p) => (el(s) ? over(el(s), p) : undefined);
let lastClick = '';
const STEPS = {
  click: async (s, b = 0, dx = 0, dy = 0) => {
    const p = mid(el(s), dx, dy), h = over(el(s), p);
    // (Two clicks in the same place are not one click made twice.)
    if (`${p}` === lastClick) await wait(600); lastClick = `${p}`;
    await mouse('move', ...p, 0, h); await mouse('down', ...p, b, again(s, p)); await mouse('up', ...p, b, again(s, p));
  },
  dblclick: async (s) => { const p = mid(el(s)); await mouse('move', ...p); for (let i = 0; i < 2; i++) { await mouse('down', ...p); await mouse('up', ...p); } },
  triple: async (s) => { const p = mid(el(s), -80); await mouse('move', ...p); for (let i = 0; i < 3; i++) { await mouse('down', ...p); await mouse('up', ...p); } },
  clickin: async (f, s) => { const c = el(f), i = c.contentDocument.querySelector(s), a = c.getBoundingClientRect(), p = mid(i); p[0] += a.left; p[1] += a.top; await mouse('move', ...p, 0, i); await mouse('down', ...p, 0, i); await mouse('up', ...p, 0, i); },
  move: async (s, dx = 0, dy = 0) => { await mouse('move', ...mid(el(s), dx, dy)); },
  down: async (s) => { await mouse('down', ...mid(el(s))); },
  up: async (s) => { await mouse('up', ...mid(el(s))); },
  drag: async (s, to) => { const p = mid(el(s)), q = mid(el(to)); await mouse('move', ...p); await mouse('down', ...p); await wait(30); for (const k of [0.5, 0.5, 1, 1]) { await mouse('move', p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k); await wait(60); } await mouse('up', ...q); },
  wheel: async (s, dy) => { const p = mid(el(s)); await mouse('move', ...p); if (I) { if (I.wheel(under(...p), ...p, 0, dy)) el(s).scrollTop += dy; } else await globalThis.__wheel(0, dy); await wait(200); },
  focus: async (s) => { el(s).focus(); },
  key: async (c) => { await key('down', c); await wait(10); await key('up', c); },
  kdown: async (c) => key('down', c), kup: async (c) => key('up', c),
  chord: async (m, c) => { await key('down', m); await key('down', c); await wait(10); await key('up', c); await key('up', m); },
};
addEventListener('load', async () => {
  const { steps, script } = globalThis.GESTURI[globalThis.GEST];
  watch(globalThis); script?.(); await wait(50);
  addEventListener('error', (e) => log('EROARE', e.message));
  for (const [k, ...a] of steps) {
    lines.push(`> ${k} ${a.join(' ')}`); later = {};
    try { await STEPS[k](...a); } catch (e) { log('OPRIT', e.message); }
    // (The browser looks again at what is under a mouse that stands still: here the page engine does it.)
    if (I && at.x !== undefined) { const h = under(at.x, at.y); if (h !== at.hit && !(at.hit?.isConnected && h.contains(at.hit) && document.elementFromPoint(at.x, at.y)?.localName === 'svg')) { await mouse('stay', at.x, at.y, 0, h); at.hit = h; } }
    await wait(80); for (const l of Object.keys(later).sort()) lines.push(`    ~${l}`);
    lines.push(`    = ${state()}`);
  }
  for (const l of lines.join('\n').split('\n')) console.log(`##${l}`); console.log('##GATA');
});
