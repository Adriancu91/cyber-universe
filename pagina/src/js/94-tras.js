// Dragging something with the mouse (HTML 6.11.5 "Drag-and-drop processing model"), and the small attributes of editing.

/** X.drag = { source, list, allowed, target, effect, x, y } while something is dragged; `X.mayDrag` = what the press may start. */
function dragSource(t, d, x, y) {
  const range = d.view ? S(d.self.getSelection()).range : null;
  if (range && !range.collapsed) {
    const r = R(range), inside = (id) => comparePoints(id, 0, r.ec, r.eo) === -1 && comparePoints(id, nodeLength(id), r.sc, r.so) === 1;
    if (inside(S(t).id)) { const n = isText(r.sc) ? hParent(r.sc) : r.sc; if (hKind(n) === ELEMENT) return { s: S(wrap(n)), text: true }; }
  }
  const f = d.active;
  if (f && f.self === t && isEditable(f) && pressedInside(f, x, y)) return { s: f, text: true };
  for (let x = t; x !== null; x = eventParentNode(x)) {
    const s = S(x);
    // What one writes or chooses in is not dragged, whatever is asked.
    if (s.k === ELEMENT && s.ns === HTML && (['textarea', 'select'].includes(s.local) || (s.local === 'input' && !['button', 'submit', 'reset', 'image'].includes(inputType(s))) || (editHost(s.id) !== null && s.local !== 'a' && s.local !== 'img'))) return null;
    if (s.k === ELEMENT && draggableNow(s)) return { s, text: false };
  }
  return null;
}
function draggableNow(s) {
  const v = s.ns === HTML ? lower(hAttr(s.id, 'draggable') ?? '') : '';
  if (v === 'true' || v === 'false') return v === 'true';
  return s.ns === HTML && ((s.local === 'a' && hAttr(s.id, 'href') !== null) || s.local === 'img');
}
/** A press that may become a drag. */
function pressForDrag(t, x, y) { const from = dragSource(t, docState(S(t)), x, y); X.mayDrag = from ? { ...from, x, y, t } : null; return from !== null; }
function dragEvent(type, target, g, mode, extra = {}) {
  inputView = windowOf(S(target)) ?? win;
  const dt = S(inputView).api.transfer(mode, g.list, g.allowed), s = S(dt);
  s.drop = type === 'dragover' || type === 'dragenter' ? { link: 'link', linkMove: 'link', move: 'move', none: 'none', uninitialized: g.text ? 'move' : 'copy' }[g.allowed] ?? 'copy' : type === 'drop' || type === 'dragend' ? g.effect : 'none';
  const go = dispatch(S(target), target, inputEvent(win.DragEvent, type, mouseInit(g.x, g.y, { dataTransfer: dt, cancelable: type !== 'dragleave' && type !== 'dragend', buttons: type === 'drop' || type === 'dragend' ? 0 : 1, ...extra })));
  if (type === 'dragstart') g.allowed = s.allowed;
  g.drop = s.drop; s.mode = 'off';
  return go;
}
function startDrag() {
  const m = X.mayDrag, s = m.s, g = { s, text: m.text, list: [], allowed: 'uninitialized', target: null, effect: 'none', x: m.x, y: m.y };
  X.mayDrag = null;
  if (!connected(s)) return;
  if (m.text) g.list.push(...pickedParts(docState(s)));
  else if (s.local === 'a' || s.local === 'img') { const u = s.local === 'a' ? s.self.href : s.self.currentSrc || s.self.src; if (u) { g.list.push(textEntry('text/uri-list', u), textEntry('text/html', s.self.outerHTML), textEntry('text/plain', u)); } }
  if (!dragEvent('dragstart', s.self, g, 'rw')) return;
  X.drag = g;
  // From here on the mouse belongs to the drag: the pointer is let go.
  picking.from = null;
  const t = mouse.held ?? [...mouse.over.values()].at(-1)?.at ?? s.self;
  mouse.buttons = 0;
  sendPointer(mouse, 'pointercancel', connected(S(t)) ? t : s.self, { button: 0, cancelable: false });
  mouse.hold = null; if (mouse.held) settleCapture(mouse, null); else crossTo(mouse, null, (type, n, extra) => sendPointer(mouse, `pointer${type}`, n, { button: 0, ...extra }));
  hFull('pressed');
  mouse.quiet = false; mouse.downs.clear();
}
const OPERATIONS = { __proto__: null, none: [], copy: ['copy'], copyLink: ['copy', 'link'], copyMove: ['copy', 'move'], link: ['link'], linkMove: ['link', 'move'], move: ['move'], all: ['copy', 'link', 'move'], uninitialized: ['copy', 'link', 'move'] };
const holdsText = (g) => g.list.some((i) => i.kind === 'string' && i.type === 'text/plain');
const takesText = (t, g) => { const s = S(t); return holdsText(g) && (isEditable(s) || (s.k === ELEMENT && editHost(s.id) !== null)); };
/** One step: `node` = what is under the mouse now. */
function stepDrag(node, x, y) {
  const g = X.drag;
  g.x = x; g.y = y;
  if (g.s && connected(g.s) && !dragEvent('drag', g.s.self, g, 'hidden')) { endDrag(null, true); return; }
  if (!X.drag) return;
  const to = node === null ? null : inputTarget(node);
  if (to !== g.target) {
    const old = g.target;
    g.target = to;
    if (to) dragEvent('dragenter', to, g, 'hidden', { relatedTarget: old });
    if (old && connected(S(old))) dragEvent('dragleave', old, g, 'hidden', { relatedTarget: to });
  }
  if (!X.drag || !to || !connected(S(to))) { g.effect = 'none'; return; }
  if (!dragEvent('dragover', to, g, 'hidden')) g.effect = OPERATIONS[g.allowed].includes(g.drop) ? g.drop : 'none';
  else g.effect = g.outside ? (isFileField(S(to)) && !isDisabled(S(to)) ? 'copy' : 'none') : takesText(to, g) ? (g.text && OPERATIONS[g.allowed].includes('move') && !held.ctrlKey ? 'move' : 'copy') : 'none';
}
function endDrag(node, stop = false) {
  const g = X.drag;
  if (!g) return;
  const t = g.target;
  X.drag = null;
  if (t && connected(S(t))) {
    if (stop || g.effect === 'none') { dragEvent('dragleave', t, g, 'hidden'); g.effect = 'none'; } else if (dragEvent('drop', t, g, 'ro')) {
      if (g.outside) { if (isFileField(S(t))) filesChosen(S(t), g.list.flatMap((e) => e.tree ?? [e.data])); else g.effect = 'none'; } else if (takesText(t, g)) dropText(t, g); else g.effect = 'none';
    } else g.effect = OPERATIONS[g.allowed].includes(g.drop) ? g.drop : g.effect;
  } else g.effect = 'none';
  if (g.s && (connected(g.s) || g.s.k === ELEMENT)) dragEvent('dragend', g.s.self, g, 'hidden');
}
/** Text let go over a field, or over a part of the page that is written in. */
function dropText(t, g) {
  const s = S(t), d = docState(s);
  if (g.text && g.effect === 'move') { const e = editing(docState(g.s)), f = fieldOf(docState(g.s)); if (f) changeField(f, 'deleteByDrag', '', null); else if (e) edited(e, 'deleteByDrag', null, cutRange); }
  if (isEditable(s)) { focusElement(s); const n = s.self.value.length; s.selection = [n, n, 'none']; } else {
    const host = editHost(s.id), [dx, dy] = frameOf(d) ? frameShift(d) : [0, 0], c = caretAt(d, g.x - dx, g.y - dy), sel = S(d.self.getSelection());
    if (!host) return;
    focusElement(host);
    const [n, i] = c && hContains(host.id, c[0]) ? c : [host.id, hChildCount(host.id)];
    sel.range = newRange(n, i, n, i);
  }
  pasteInto(d, g.list.slice(), 'insertFromDrop');
}
/** The mouse while something may be, or is, dragged. True = the event was for the drag. */
function dragMouse(type, node, x, y, button) {
  if (X.drag) {
    if (type === 'move' || type === 'stay') stepDrag(node, x, y); else if (type === 'up' && button === 0) { mouse.x = x; mouse.y = y; stepDrag(node, x, y); endDrag(node); } else if (type === 'leave') stepDrag(null, x, y);
    if (type === 'move') { mouse.x = x; mouse.y = y; }
    return true;
  }
  const m = X.mayDrag;
  if (!m) return false;
  if (type === 'up' || type === 'leave') {
    X.mayDrag = null;
    // Only a press on what was selected: the selection goes.
    if (m.text && type === 'up' && connected(S(m.t))) { pickText('down', m.t, x, y, 1); pickText('up'); }
    return false;
  }
  if (type !== 'move' || Math.abs(x - m.x) + Math.abs(y - m.y) < 3 || mouse.held || X.lock) return false;
  // (The page still hears of the move that makes it a drag.)
  X.mayDrag = null;
  inputMouse('move', node, x, y, 0);
  if (mouse.held || !connected(m.s)) return true;
  X.mayDrag = m;
  startDrag();
  if (X.drag) stepDrag(node, x, y);
  return true;
}

// ---- what is hidden until it is looked for (HTML 6.1 "ancestor revealing algorithm")

const untilFound = (s) => s.ns === HTML && lower(hAttr(s.id, 'hidden') ?? '') === 'until-found';
function reveal(target) {
  const list = [];
  for (let n = target.self, from = null; n !== null; from = n, n = eventParentNode(n)) {
    const s = S(n);
    if (s.k !== ELEMENT || s.ns !== HTML) continue;
    if (untilFound(s)) list.push([s, 'hidden']);
    if (s.local === 'details' && hAttr(s.id, 'open') === null && from !== null && from !== firstSummary(n)) list.push([s, 'open']);
  }
  // (Inside out; a closed `<details>` opens before the same element stops being hidden.)
  list.sort((a, b) => (a[0] === b[0] ? (a[1] === 'open' ? -1 : 1) : 0));
  for (const [s, what] of list) {
    if (!connected(s)) return;
    if (what === 'open') { if (hAttr(s.id, 'open') !== null) return; changeAttr(s, null, null, 'open', ''); continue; }
    if (!untilFound(s)) return;
    dispatch(s, s.self, makeEvent(Event, 'beforematch', { bubbles: true }));
    if (!connected(s) || !untilFound(s)) return;
    dropAttr(s, null, 'hidden');
  }
}
/** The place in the page that the address names may be hidden. */
function revealFor(d) {
  const at = d.url.indexOf('#');
  if (at < 0) return;
  let name = d.url.slice(at + 1);
  if (name === '') return;
  let t = firstById(d, name);
  if (!t) { try { name = decodeURIComponent(name); } catch { return; } t = firstById(d, name) ?? wrap(hByTag(d.id, 'a').find((id) => hAttr(id, 'name') === name) ?? null); }
  if (t) reveal(S(t));
}

// ---- small attributes: what may be written with, and how

const FROM_FORM = new Set(['button', 'fieldset', 'input', 'output', 'select', 'textarea']);
const formFor = (s) => (FROM_FORM.has(s.local) ? formOf(s) : null);
const ownWord = (s, name) => { const v = hAttr(s.id, name); return v === null ? null : lower(v); };
function capitals(s) {
  const word = (x) => { const v = ownWord(x, 'autocapitalize'); return v === null || v === '' ? '' : { off: 'none', none: 'none', on: 'sentences', words: 'words', characters: 'characters' }[v] ?? 'sentences'; };
  const f = word(s) === '' ? formFor(s) : null;
  return f ? word(S(f)) : word(s);
}
function corrects(s) {
  if (s.local === 'input' && ['url', 'email', 'password'].includes(inputType(s))) return false;
  const v = ownWord(s, 'autocorrect'), f = v === null ? formFor(s) : null;
  return (f ? ownWord(S(f), 'autocorrect') : v) !== 'off';
}
function spells(s) {
  for (let x = s; x; x = x.self.parentElement ? S(x.self.parentElement) : null) {
    const v = ownWord(x, 'spellcheck');
    if (v === 'true' || v === '') return true;
    if (v === 'false') return false;
    if (x.ns !== HTML) continue;
    if (x.local === 'textarea' || (x.local === 'input' && ['text', 'search', 'url', 'email', 'tel'].includes(inputType(x)))) return true;
    if (x.local === 'input' && inputType(x) === 'password') return false;
    if (editWord(x.id) === 'true' || editWord(x.id) === 'plaintext-only') return true;
  }
  return true;
}
function suggests(s) { for (let x = s; x; x = x.self.parentElement ? S(x.self.parentElement) : null) { const v = ownWord(x, 'writingsuggestions'); if (v !== null) return v !== 'false'; } return true; }
const putWord = (o, name, v) => changeAttr(E(o), null, null, name, v);
member(HTMLElement, {
  get draggable() { return draggableNow(E(this)); }, set draggable(v) { putWord(this, 'draggable', v ? 'true' : 'false'); },
  get autocapitalize() { return capitals(E(this)); }, set autocapitalize(v) { putWord(this, 'autocapitalize', str(v)); },
  get autocorrect() { return corrects(E(this)); }, set autocorrect(v) { putWord(this, 'autocorrect', v ? 'on' : 'off'); },
  get spellcheck() { return spells(E(this)); }, set spellcheck(v) { putWord(this, 'spellcheck', v ? 'true' : 'false'); },
  get writingSuggestions() { return suggests(E(this)) ? 'true' : 'false'; }, set writingSuggestions(v) { putWord(this, 'writingsuggestions', str(v)); },
});
