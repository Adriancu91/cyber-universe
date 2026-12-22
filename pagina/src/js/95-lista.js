// A list that the page itself draws: `select, ::picker(select) { appearance: base-select }` (HTML 4.10.7 and 15.5.16). Its lines
// are the real `<option>` elements, shown in a box over the page. Here: when it opens and closes, who has the keys, how a line is
// picked. The box lives like a popover of the kind `auto` (33-ferestre.js), but the page hears no `toggle` of it.

/** Is this list drawn by the page? (The page engine has to know `::picker(select)`.) */
function isBaseList(s) {
  if (s.k !== ELEMENT || s.ns !== HTML || s.local !== 'select' || isMany(s) || displaySize(s) !== 1) return false;
  return hStyle(s.id, 'appearance') === 'base-select' && hPseudoStyle(s.id, '::picker(select)', 'appearance') === 'base-select';
}
/** The lines that can have the focus now. */
const linesShown = (s) => optionsOf(s).map((id) => S(wrap(id))).filter((o) => !isOptionOff(o) && hRects(o.id).length !== 0 && !maybeInert(o));
const isOptionOff = (o) => optionOff(o.id);
/** The open list that this option is a line of. */
const openListOf = (s) => { if (s.local !== 'option' || s.ns !== HTML) return null; const p = selectOf(s); return p?.listing ? p : null; };
function openList(s) {
  if (s.listing || s.pop || isDisabled(s) || maybeInert(s) || !connected(s)) return;
  s.listing = true;
  showPopover(s, false, null);
  if (!s.pop) s.listing = false;
}
const closeList = (s, refocus) => { if (s.listing) hidePopover(s, refocus, true); };
/** The focus goes to the line that is chosen, else to the first one (or to what asks for it with `autofocus`). */
function focusLine(s) {
  const own = hQuery(s.id, '[autofocus]', false)?.map((id) => S(wrap(id))).find((x) => canFocus(x));
  const all = linesShown(s), id = selectedIds(s)[0];
  const to = own ?? all.find((o) => o.id === id) ?? all[0];
  if (to) { focusElement(to); to.self.scrollIntoView({ block: 'nearest', inline: 'nearest' }); }
}
function pickOption(s, o) {
  if (isDisabled(s) || optionOff(o.id)) return;
  closeList(s, true);
  if (connected(o) && selectOf(o) === s) chooseOption(s, o.id, false);
}
/** The list whose button (its first child, when that is a `<button>`, or all that is seen of it) is at `t`. */
function listButton(t) {
  for (let x = S(t), below = null; x && x.k === ELEMENT; below = x, x = shownParent(x)) {
    if (x.local === 'select' && x.ns === HTML) return below === null || (below.local === 'button' && hPrevElement(below) === null) ? x : null;
  }
  return null;
}
/** The button of a list is only its look: the list has the focus and the presses. */
const isListButton = (s) => { const p = hParent(s.id); return p !== null && hKind(p) === ELEMENT && hName(p)[2] === 'select' && s.ns === HTML && hPrevElement(s) === null; };
const hPrevElement = (s) => { let p = hPrev(s.id); while (p !== null && hKind(p) !== ELEMENT) p = hPrev(p); return p; };
/** The button of the mouse was let go over `t`: a line of an open list is picked. */
function releasedOn(t) {
  for (let x = S(t); x && x.k === ELEMENT; x = shownParent(x)) {
    const s = openListOf(x);
    if (s) { pickOption(s, x); return; }
    if (x.local === 'select') return;
  }
}
/** The keys of such a list; true = something was done. */
function listKey(s, key) {
  const arrow = key.startsWith('Arrow');
  if (s.local === 'select' && s.ns === HTML && !s.listing) {
    if (!(arrow || key === ' ' || key === 'Enter' || key === 'F4') || isDisabled(s) || !isBaseList(s)) return false;
    openList(s);
    return true;
  }
  const p = s.listing ? s : openListOf(s);
  if (!p) return false;
  if (key === 'Tab') { closeList(p, true); return false; }
  if (key === 'Enter' || key === ' ') { if (p !== s) pickOption(p, s); return true; }
  const all = linesShown(p), at = all.indexOf(s), last = all.length - 1;
  if (last < 0) return arrow || SLIDES.has(key);
  const way = hStyle(p.id, 'writing-mode') ?? '', turned = /^(?:vertical|sideways)/.test(way), back = /-rl$/.test(way);
  const down = turned ? (back ? 'ArrowLeft' : 'ArrowRight') : 'ArrowDown', up = turned ? (back ? 'ArrowRight' : 'ArrowLeft') : 'ArrowUp';
  let to;
  if (key === down || key === 'ArrowDown') to = Math.min(last, at + 1); else if (key === up || key === 'ArrowUp') to = Math.max(0, at - 1);
  else if (key === 'Home') to = 0; else if (key === 'End') to = last;
  else if (key === 'PageDown') to = Math.min(last, Math.max(0, at) + linesSeen(p, all)); else if (key === 'PageUp') to = Math.max(0, at - linesSeen(p, all));
  else if (key.length === 1 && !held.ctrlKey && !held.metaKey && !held.altKey) to = lineTyped(p, all, at, key);
  else return arrow;
  if (to >= 0 && to !== at) { focusElement(all[to]); all[to].self.scrollIntoView({ block: 'nearest', inline: 'nearest' }); }
  return true;
}
/** How many lines a page of the open list has. */
function linesSeen(p, all) { const h = hRects(all[0].id)[3] || 1; return Math.max(1, Math.min(10, Math.floor((hPageView()?.[1] ?? 600) / h) - 1)); }
/** Letters typed one after another, quickly, are the beginning of a line. */
function lineTyped(p, all, at, key) {
  const now = hNow(), t = p.lineText, more = t && now - t.at < 1000 ? t.text + lower(key) : lower(key);
  p.lineText = { text: more, at: now };
  const same = [...more].every((c) => c === more[0]), word = same ? more[0] : more, from = same || more.length === 1 ? at + 1 : Math.max(0, at);
  for (let i = 0; i < all.length; i++) { const k = (from + i) % all.length; if (lower(all[k].self.label).startsWith(word)) return k; }
  return -1;
}
/** It may have stopped being such a list. */
function listChanged(s) { if (s.listing && (isMany(s) || displaySize(s) !== 1 || isDisabled(s))) closeList(s, false); }
