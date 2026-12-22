// What the user himself gives to a page: files (chosen from his own list or dropped from outside), the answer to a question
// (`alert`, `confirm`, `prompt`), a line of a list, a date, a colour; and the page on paper (`print`). The page engine shows
// the lists and the questions (`Pagina::open_picker`, `Pagina::ask_user`, `Pagina::print`) and brings what came of them.

// ---- files. From the page engine: name, path in the folder given ("" = none), type, when it was changed, bytes, for each

function givenFiles(l) {
  const out = [];
  for (let i = 0; i + 4 < l.length; i += 5) {
    const f = new File([], l[i], { type: l[i + 2], lastModified: l[i + 3] });
    S(f).bytes = new Uint8Array(l[i + 4]);
    if (l[i + 1] !== '') S(f).path = l[i + 1];
    out.push(f);
  }
  return out;
}
const fileList = (items) => makeList(FileList.prototype, fileListHandler, { items });
const isFileField = (s) => s.k === ELEMENT && s.ns === HTML && s.local === 'input' && inputType(s) === 'file';
/** The user has chosen files for a field (`null` = he has changed his mind). */
function filesChosen(s, files) {
  if (!isFileField(s) || isDisabled(s) || !docState(s).view) return;
  if (files === null) { dispatch(s, s.self, inputEvent(Event, 'cancel', { bubbles: true })); return; }
  const many = hAttr(s.id, 'multiple') !== null || hAttr(s.id, 'webkitdirectory') !== null;
  s.files = S(docState(s).view).api.fileList(many ? files : files.slice(0, 1));
  s.used = true;
  showField(s); fieldMoved(s);
  tellChange(s);
}
/** A dropped folder comes as one thing: `tree` = the files in it. */
function droppedItems(files) {
  const out = [], folders = new Map();
  for (const f of files) {
    const path = S(f).path, i = path === undefined ? -1 : path.indexOf('/');
    if (i <= 0) { out.push({ kind: 'file', type: lower(S(f).type), data: f }); continue; }
    const name = path.slice(0, i);
    if (!folders.has(name)) { const e = { kind: 'file', type: '', data: new File([], name), tree: [] }; folders.set(name, e); out.push(e); }
    folders.get(name).tree.push(f);
  }
  return out;
}
/** Something from outside the page is over it: `types` = what it is. True = the page would take it. */
function dragFromOutside(node, x, y, types) {
  if (X.drag && !X.drag.outside) return false;
  X.drag ??= { s: null, outside: true, text: false, list: [], allowed: 'all', target: null, effect: 'none', x, y };
  X.drag.list = types.map((type) => ({ kind: 'file', type: lower(type), data: null }));
  stepDrag(node, x, y);
  return !!X.drag && X.drag.effect !== 'none';
}
function dropFromOutside(node, x, y, make) {
  if (!dragFromOutside(node, x, y, X.drag?.outside ? X.drag.list.map((e) => e.type) : [''])) { endDrag(null, true); return false; }
  const g = X.drag;
  g.list = S(windowOf(S(g.target)) ?? win).api.droppedItems(make);
  userPressed(windowOf(S(g.target)) ?? win);
  endDrag(node);
  return g.effect !== 'none';
}

// ---- the lists, calendars and boards of the page engine

/** true = it is shown. What the user does with it: `chosen`, `filesChosen`. */
function showPicker_(s, type) {
  if (type === 'select' && isBaseList(s)) { openList(s); return true; }
  const at = (k) => hAttr(s.id, k);
  if (type === 'file') return hFull('picker', s.id, type, at('multiple') !== null, at('webkitdirectory') !== null, at('accept') ?? '', at('capture') ?? '');
  const shown = hFull('picker', s.id, type, at('multiple') !== null, false, '', '');
  if (shown === true && connected(s)) { pickerGone(); X.picking = s; tellOpen(s); }
  return shown;
}
/** The list, the calendar or the board of the page engine is closed (or the user does something else already): `:open`. */
function pickerGone() { const s = X.picking; if (s) { X.picking = null; tellOpen(s); } }
/** A press on a closed list opens it. */
function pressList(t, mouse = false) {
  const of = mouse ? listButton(t) : null, s = of?.listing || (of && isBaseList(of)) ? of : S(t);
  if (s.listing) { if (s === of) closeList(s, true); return; }
  if (s.k === ELEMENT && s.ns === HTML && s.local === 'select' && !isDisabled(s) && displaySize(s) < 2) showPicker_(s, 'select');
}
/** The user has chosen this value (text) in a calendar, on a colour board …; `done` = he has finished. */
function valueChosen(s, value, done) {
  if (s.local !== 'input' || isDisabled(s) || (hAttr(s.id, 'readonly') !== null && READONLY.has(inputType(s)))) return;
  const was = fieldValue(s);
  setFieldValue(s, value);
  if (fieldValue(s) !== was) { s.typed = true; s.pickedFrom ??= was; dispatch(s, s.self, inputEvent(Event, 'input', { bubbles: true, composed: true })); }
  if (!done || s.pickedFrom === undefined) return;
  const from = s.pickedFrom;
  if (X.picking === s) pickerGone();
  s.pickedFrom = undefined; s.used = true;
  if (from !== fieldValue(s)) dispatch(s, s.self, inputEvent(Event, 'change', { bubbles: true }));
}
/** The user has chosen these lines of a list. */
function linesChosen(s, ids) {
  if (X.picking === s && hAttr(s.id, 'multiple') === null) pickerGone();
  if (s.local !== 'select' || isDisabled(s)) return;
  const all = optionsOf(s), good = ids.filter((id) => all.includes(id) && !optionOff(id));
  if (hAttr(s.id, 'multiple') === null) { if (good.length) chooseOption(s, good[0], false); return; }
  const was = selectedIds(s).join();
  for (const id of all) { if (optionOff(id)) continue; const o = S(wrap(id)); o.selected = good.includes(id); o.dirtySelected = true; }
  X.choices = true;
  showField(s);
  showChosen(s);
  if (selectedIds(s).join() !== was) tellChange(s);
}

// ---- questions (HTML 8.9.1 "Simple dialogs") and printing (8.9.2)

/** May this page put something in front of everything? Not while it is being left, and not from a frame of another site. */
function mayAsk() {
  const d = S(document);
  if (S(win).dead || !d.view || X.leaves || !allows(d, 'allow-modals')) return false;
  return S(win).worker === null && originOf(d) === originOf(topDocument(d));
}
const oneKind = (t) => t.replace(/\r\n?/g, '\n');
function askUser(kind, text, value = '') {
  if (!mayAsk()) return null;
  if (X.input) X.input.shown ??= hNow();
  // (What was pressed is let go over there: the page does not hear it.)
  const a = hFull('ask', kind, originText(S(document)), oneKind(text), value);
  return typeof a === 'string' ? a : null;
}
function printPage() {
  const d = S(document);
  if (S(win).dead || X.leaves || !allows(d, 'allow-modals')) return;
  if (d.readyState !== 'complete') { d.printLater = true; return; }
  d.printLater = false;
  aroundPrint(() => hFull('print', d.id));
}
/** The events around a printing, in this page and in its frames; meanwhile `matchMedia('print')` is true. */
function aroundPrint(f) { paper(true); try { f(); } finally { paper(false); } }
function paper(on) {
  const all = [], go = (w) => { all.push(w); for (const x of childFrames(S(S(w).api.document))) go(x.frame); };
  go(win);
  if (on) for (const w of all) if (!S(w).dead) S(w).api.fire('beforeprint');
  X.onPaper = on;
  for (const w of all) if (!S(w).dead) S(w).api.mediaChanged();
  if (!on) for (const w of all) if (!S(w).dead) S(w).api.fire('afterprint');
}
Object.assign(S(win).api, { fileList, droppedItems: (make) => droppedItems(givenFiles(make)), filesGiven: (s, l) => filesChosen(s, l === null ? null : givenFiles(l)), fire: (type) => fireOn(win, type), mediaChanged, printNow: printPage });
if (!frame) {
  const given = (f) => (node, ...a) => { if (node === null) return undefined; const s = S(wrap(node)), w = docState(s).view; return w && !S(w).dead ? f(s, S(w).api, ...a) : undefined; };
  hOn('files', byUser(given((s, api, l) => api.filesGiven(s, l))));
  hOn('value', byUser(given((s, api, value, done) => valueChosen(s, value, done))));
  hOn('unpicked', pickerGone);
  hOn('lines', byUser(given((s, api, l) => linesChosen(s, l))));
  hOn('dragOver', (node, x, y, types) => dragFromOutside(wrap(node), x, y, types));
  hOn('dragOut', () => { if (X.drag?.outside) endDrag(null, true); });
  hOn('dropFiles', byUser((node, x, y, l) => dropFromOutside(wrap(node), x, y, l)));
  hOn('paper', (on) => paper(on));
}
