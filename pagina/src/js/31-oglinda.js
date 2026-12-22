// `<selectedcontent>` (HTML 4.10.16, "the selectedcontent element"): in the button of a list, a copy of what the chosen option holds.
// The copy is made at fixed moments (another option is chosen, one comes or goes), not at every change inside the option.

const MIRROR = 'selectedcontent';
/** The list that the options put under the node `id` belong to ("nearest ancestor select"); null = none. */
function lineList(id) {
  let groups = 0;
  for (let p = id; p !== null && hKind(p) === ELEMENT; p = hParent(p)) {
    const [ns, , n] = hName(p);
    if (ns === HTML && n === 'select') return S(wrap(p));
    if (NOT_BELOW.has(n) || (n === 'optgroup' && ++groups > 1)) return null;
  }
  return null;
}
/** The list that a `<selectedcontent>` speaks for; null = it has none, or it is "disabled". */
function mirrorList(s) {
  let list = null;
  for (let p = hParent(s.id); p !== null && hKind(p) === ELEMENT; p = hParent(p)) {
    const [ns, , n] = hName(p);
    if (ns !== HTML) continue;
    if (n === 'select') { if (list !== null) return null; list = p; } else if (n === 'option' || n === MIRROR) return null;
  }
  return list === null ? null : S(wrap(list));
}
const isMirror = (s) => s.local === MIRROR && s.ns === HTML;
const withMirrors = (p) => X.mirrors || (hByTag(p.id, MIRROR).length !== 0 && (X.mirrors = true));
const mirrorsOf = (p) => hByTag(p.id, MIRROR).map((id) => S(wrap(id))).filter((m) => isMirror(m) && mirrorList(m) === p);
const isMany = (p) => hAttr(p.id, 'multiple') !== null;
/** Is something near a list? Then what changes here has to be looked at. */
const nearList = (s) => s.k === ELEMENT && (hByTags(s.id, 'select').length !== 0 || S(s.self).self.closest?.('select') !== null);

const notCopied = (id) => { if (hKind(id) !== ELEMENT) return false; const [ns, , n] = hName(id); return (n === 'script' && (ns === HTML || ns === SVG)) || (ns === HTML && (n === 'frame' || n === 'iframe' || n === 'embed' || n === 'object')); };
function copyLine(o, into) {
  for (const c of hChildren(o.id)) {
    if (notCopied(c)) continue;
    let x;
    X.copying = true;
    try { x = cloneNode(S(wrap(c)), null, true); } finally { X.copying = false; }
    if (x.k === ELEMENT) for (const id of hByTags(x.id, 'script frame iframe embed object')) if (notCopied(id)) hRemove(id);
    preInsert(x, into, null);
  }
}
/** "Update a select's descendant selectedcontent elements". */
function showChosen(p) {
  if (!withMirrors(p)) return;
  if (isMany(p)) {
    for (const m of mirrorsOf(p)) for (const c of hChildren(m.id)) { const s = S(wrap(c)); if (s.source) { s.selected = isSelected(s.source); showField(s); } }
    return;
  }
  p.mirrorDue = false;
  p.mirrored = selectedIds(p)[0] ?? null;
  for (const m of mirrorsOf(p)) {
    if (mirrorList(m) !== p) continue;
    const id = selectedIds(p)[0];
    if (id === undefined) { replaceAll(null, m); continue; }
    const f = S(wrap(hCreate(hOwner(id), FRAGMENT)));
    copyLine(S(wrap(id)), f);
    if (hOwner(m.id) !== hOwner(f.id)) adoptInto(f, hOwner(m.id));
    replaceAll(f, m);
  }
}
/** "Clone a select's options into its descendant selectedcontent elements" (a list where several can be chosen). */
function showAllLines(p) {
  p.mirrorDue = false;
  if (X.linesDue.has(p)) return;
  for (const m of mirrorsOf(p)) {
    const f = S(wrap(hCreate(hOwner(m.id), FRAGMENT)));
    for (const id of optionsOf(p)) {
      const o = S(wrap(id)), c = cloneNode(o, null, false);
      c.source = o; c.selected = isSelected(o);
      copyLine(o, c);
      preInsert(c, f, null);
    }
    replaceAll(f, m);
  }
}
/** Has the chosen option changed since the last copy? */
const chosenMoved = (p) => (selectedIds(p)[0] ?? null) !== p.mirrored;
/** Something was done that may have changed the choice. */
const chosenAgain = (p) => { if (p && withMirrors(p) && (isMany(p) || chosenMoved(p))) showChosen(p); };
const settleMirror = (p) => { if (p.mirrorDue) { if (isMany(p)) showAllLines(p); else showChosen(p); } };
function queueMirror(p) {
  if (p.mirrorDue || mirrorsOf(p).length === 0) return;
  p.mirrorDue = true;
  microtask(() => withReactions(settleMirror)(p));
}
const linesIn = (id) => [...(hName(id)[2] === 'option' ? [id] : []), ...hByTag(id, 'option').filter((x) => { for (let p = hParent(x); p !== id; p = hParent(p)) if (NOT_BELOW.has(hName(p)[2])) return false; return !NOT_BELOW.has(hName(id)[2]); })];
const mirrorsIn = (id) => [...(hName(id)[2] === MIRROR ? [id] : []), ...hByTag(id, MIRROR)].map((x) => S(wrap(x)));
/** These options came into the list `p`, or left it: does that change what the copies show? */
const linesMatter = (p, lines) => isMany(p) || lines.some((id) => id === p.mirrored || isSelected(S(wrap(id)))) || chosenMoved(p);
function mirrorsCame(ids, parent) {
  const lists = new Set(), p = lineList(parent.id), here = connected(parent);
  for (const id of ids) {
    if (hKind(id) !== ELEMENT) continue;
    const lines = p ? linesIn(id) : [];
    if (lines.length && linesMatter(p, lines)) lists.add(p);
    for (const m of mirrorsIn(id)) { const l = mirrorList(m); if (l) lists.add(l); }
  }
  if (here) for (const l of lists) queueMirror(l);
}
/** The same nodes, one by one, when all are in their places. */
function mirrorThere(s) {
  if (s.ns !== HTML) return;
  const p = s.local === 'option' ? selectOf(s) : mirrorList(s);
  if (p && p.mirrorDue && (s.local !== 'option' || !isMany(p))) settleMirror(p);
}
/** `node` went away from under `parent` (a node number). */
function linesLeft(node, parent) {
  if (node.k !== ELEMENT) return;
  const p = lineList(parent);
  if (!p) return;
  const lines = linesIn(node.id);
  if (lines.length && linesMatter(p, lines)) queueMirror(p);
}
/** The same for a move (`moveBefore`); call it before, then call what it gives back. */
function linesMoving(node, from, to) {
  if (node.k !== ELEMENT) return () => {};
  // (An option chosen only for being the first stays chosen where it goes.)
  const old = lineList(from), first = old && !isMany(old) ? selectedIds(old)[0] : undefined;
  if (first !== undefined && linesIn(node.id).includes(first)) { S(wrap(first)).selected = true; X.choices = true; }
  const were = mirrorsIn(node.id).map((m) => [m, mirrorList(m)]);
  return () => {
    const now = lineList(to), lines = linesIn(node.id);
    if (lines.length) {
      if (old !== now && now) choicesArrived([node.id]);
      if (old !== now) { for (const p of [old, now]) if (p && linesMatter(p, lines)) queueMirror(p); } else if (now && isMany(now)) queueMirror(now);
    }
    for (const [m, l] of were) { const n = mirrorList(m); if (n && n !== l) queueMirror(n); }
  };
}
/** Is the parser still inside this element? (Nothing comes after it yet, nor after what it is in.) */
function stillRead(id) {
  for (let x = id; x !== null && hKind(x) === ELEMENT; x = hParent(x)) if (hNext(x) !== null) return false;
  return true;
}
/** The parser has gone on. The copies are made when an option is whole; where several can be chosen, when the list is. */
function linesParsed(end) {
  for (const s of [...X.linesDue]) {
    if (!end && stillRead(s.id)) continue;
    X.linesDue.delete(s);
    if (s.local === 'select') { showAllLines(s); continue; }
    const p = s.local === 'option' ? selectOf(s) : mirrorList(s);
    if (!p || !connected(p)) continue;
    if (isMany(p)) { if (stillRead(p.id) && !end) X.linesDue.add(p); else showAllLines(p); } else if (isMirror(s) || linesMatter(p, [s.id])) showChosen(p);
  }
}
