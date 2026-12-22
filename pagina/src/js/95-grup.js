// `focusgroup` (Open UI "focusgroup", as the tests of WPT have it): the arrows go through the buttons of a bar, the tabs, the lines
// of a menu, the cells of a table; Tab sees the whole group as one stop. Elements inside are found again at every key: the page changes.

/** What a behaviour does when nothing else is said: along the line, across it, around the ends. */
const GROUP_KINDS = { toolbar: [true, false, false], tablist: [true, false, true], radiogroup: [true, true, true], listbox: [false, true, false], menu: [false, true, true], menubar: [true, false, true], feed: [false, true, false], grid: [true, true, false] };
const GROUP_WORDS = ['toolbar', 'tablist', 'radiogroup', 'listbox', 'menu', 'menubar', 'feed', 'grid', 'wrap', 'nowrap', 'inline', 'block', 'nomemory', 'none', 'itemcontrols', 'noitemcontrols', 'manual', 'rowwrap', 'colwrap', 'flow', 'rowflow', 'colflow'];
const groupBooks = new Map();
/** What the attribute of an element says: null = nothing (that counts), `none` = it and what is in it are left out. */
function groupSaid(s) {
  const t = s.k === ELEMENT ? hAttr(s.id, 'focusgroup') : null;
  if (t === null) return null;
  let g = groupBooks.get(t);
  if (g !== undefined) return g;
  const w = hTokens(lower(t)), has = (x) => w.includes(x), kind = w.find((x) => Object.hasOwn(GROUP_KINDS, x));
  if (has('none')) g = { none: true };
  else if (kind === undefined) g = null;
  else {
    const [line, across, round] = GROUP_KINDS[kind], axes = has('inline') || has('block');
    g = { none: false, kind, inline: axes ? has('inline') : line, block: axes ? has('block') : across, wrap: has('nowrap') ? false : has('wrap') || round, memory: !has('nomemory'), row: '', column: '' };
    if (kind === 'grid') {
      // (Around the ends of a row, or on to the next one; both asked for at once is neither.)
      const way = (one) => { const a = has('wrap') || has(`${one}wrap`), b = has('flow') || has(`${one}flow`); return has('nowrap') ? '' : a && b ? '' : a ? 'wrap' : b ? 'flow' : ''; };
      g.inline = g.block = true; g.row = way('row'); g.column = way('col');
    }
  }
  if (groupBooks.size > 200) groupBooks.clear();
  groupBooks.set(t, g);
  return g;
}
/** Are there any in the page? (Looked for once after every change, until one is found.) */
function groupsThere() {
  if (X.groupsUsed) return true;
  if (X.groupsSeen === X.version) return false;
  X.groupsSeen = X.version;
  const look = (id) => hQuery(id, '[focusgroup]', false).length > 0 || (X.shadowsUsed && hQuery(id, '*', false).some((x) => { const { shadow } = S(wrap(x)); return shadow && look(S(shadow).id); }));
  return (X.groupsUsed = X.windows.some((w) => !S(w).dead && look(S(S(w).api.document).id)));
}
const onTop = (s) => s.pop !== undefined && s.pop !== null && s.pop !== false || (docState(s).topLayer?.includes(s) ?? false);
/** A grid needs a table to go through. */
const isGroup = (s) => { const g = groupSaid(s); return g !== null && !g.none && (g.kind !== 'grid' || s.local === 'table' || /^(?:inline-)?table$/.test(hStyle(s.id, 'display') ?? '')); };
/** The group that an element is an item of, or null. */
function groupOf(s) {
  if (groupSaid(s)?.none || onTop(s)) return null;
  for (let x = shownParent(s); x !== null; x = shownParent(x)) {
    if (x.k !== ELEMENT) continue;
    if (groupSaid(x)?.none) return null;
    if (isGroup(x)) return x;
    if (onTop(x)) return null;
  }
  return null;
}
/** The children as they are read: `reading-flow` follows what is seen of a row of boxes, `reading-order` what the author says. */
function readingOrder(id, ids) {
  const flow = hStyle(id, 'reading-flow');
  if (!flow || flow === 'normal' || ids.length < 2) return ids;
  const number = (x, p) => (hKind(x) === ELEMENT ? parseInt(hStyle(x, p) ?? '0', 10) || 0 : 0), way = hStyle(id, 'flex-direction') ?? 'row';
  const list = ids.map((x, i) => ({ x, i, said: number(x, 'reading-order'), order: /^(?:flex|grid)/.test(flow) ? number(x, 'order') : 0, at: 0, up: 0 }));
  // (What is seen: in a row the other way round the last one comes first.)
  if (flow === 'flex-visual' && way.endsWith('-reverse')) for (const a of list) { a.order = -a.order; a.i = -a.i; }
  if (flow === 'grid-rows' || flow === 'grid-columns') for (const a of list) { const r = hKind(a.x) === ELEMENT ? hRects(a.x) : []; a.order = 0; a.up = r[flow === 'grid-rows' ? 1 : 0] ?? 0; a.at = r[flow === 'grid-rows' ? 0 : 1] ?? 0; }
  list.sort((a, b) => a.said - b.said || a.order - b.order || a.up - b.up || a.at - b.at || a.i - b.i);
  return list.map((a) => a.x);
}
const shownChildren = (s) => (s.shadow ? hChildren(S(s.shadow).id) : s.local === 'slot' && s.ns === HTML && X.shadowsUsed && rootState(s).host ? ((l) => (l.length ? l.map((n) => S(n).id) : hChildren(s.id)))(slotNodes(s)) : hChildren(s.id));
/** Can the arrows stop here? */
function groupStop(s) {
  if (parseInt(hAttr(s.id, 'tabindex') ?? '', 10) < 0 || isDisabled(s) || (s.local === 'input' && s.ns === HTML && inputType(s) === 'radio' && !radioStop(s))) return false;
  return s.shadow && S(s.shadow).delegatesFocus ? focusInside(s) !== null : canFocus(s);
}
/** The items inside `top`, in the order in which they are read; `at` (where the focus is) counts too. */
function groupItems(top, at) {
  const out = [];
  const look = (id) => {
    if (hKind(id) !== ELEMENT) return;
    const s = S(wrap(id));
    if (groupSaid(s)?.none || onTop(s) || hidden(s) || hAttr(id, 'inert') !== null || hStyle(id, 'display') === 'none') return;
    if (s === at || groupStop(s)) out.push(s);
    if (!isGroup(s) && !(s.shadow && S(s.shadow).delegatesFocus)) for (const c of readingOrder(id, shownChildren(s))) look(c);
  };
  for (const c of readingOrder(top.id, shownChildren(top))) look(c);
  return out;
}
/** Does the element do something itself with the arrows (along the line, across it)? */
function usesArrows(s, across) {
  if (s.ns === HTML) {
    if (s.local === 'textarea' || s.local === 'select' || s.local === 'iframe' || s.local === 'object' || s.local === 'embed') return true;
    if (s.local === 'input') { const t = inputType(s); return TEXT_TYPES.has(t) || t === 'range' || t === 'radio' || isWhen(s); }
    if ((s.local === 'video' || s.local === 'audio') && hAttr(s.id, 'controls') !== null) return true;
    if (editWord(s.id) !== null && editWord(s.id) !== 'false') return true;
    const upright = /^(?:vertical|sideways)/.test(hStyle(s.id, 'writing-mode') ?? ''), y = across !== upright;
    if (scrollsInside(s) && /auto|scroll/.test(hStyle(s.id, y ? 'overflow-y' : 'overflow-x') ?? '')) return y ? s.self.scrollHeight > s.self.clientHeight : s.self.scrollWidth > s.self.clientWidth;
  }
  return false;
}
/** An arrow, Home or End, with the focus on an item of a group. `false` = it was nothing for a group. */
function groupKey(s, key) {
  if (held.ctrlKey || held.altKey || held.metaKey || held.shiftKey || !(key.startsWith('Arrow') || key === 'Home' || key === 'End') || !groupsThere()) return false;
  const top = groupOf(s);
  if (top === null) return false;
  const g = groupSaid(top), mode = hStyle(s.id, 'writing-mode') ?? '', upright = /^(?:vertical|sideways)/.test(mode), rtl = hStyle(s.id, 'direction') === 'rtl';
  let across = false, step = 1;
  if (key.startsWith('Arrow')) {
    const side = key === 'ArrowLeft' || key === 'ArrowRight', on = key === 'ArrowRight' || key === 'ArrowDown';
    across = side === upright;
    step = across ? (upright ? on === (mode === 'vertical-lr') : on) ? 1 : -1 : on !== rtl ? 1 : -1;
    if (!(across ? g.block : g.inline) || usesArrows(s, across)) return false;
  } else if ((g.inline && usesArrows(s, false)) || (g.block && usesArrows(s, true))) return false;
  const to = g.kind === 'grid' ? gridStep(top, g, s, key, across, step) : groupStep(top, g, s, key, step);
  if (to === null || to === undefined || to === s) return false;
  X.byKeys = true;
  focusElement(to);
  return true;
}
function groupStep(top, g, s, key, step) {
  const all = groupItems(top, s), stops = (x) => x !== s && groupStop(x);
  if (key === 'Home') return all.find(groupStop);
  if (key === 'End') return all.findLast(groupStop);
  const i = all.indexOf(s);
  for (let k = 1; k < all.length; k++) {
    const j = i + step * k;
    if ((j < 0 || j >= all.length) && !g.wrap) return null;
    const x = all[(j + all.length * k) % all.length];
    if (stops(x)) return x;
  }
  return null;
}
/** The cells of a table, each at all the places that it covers. */
function gridCells(top) {
  const rows = [], kind = (id) => hStyle(id, 'display') ?? '', is = (id, name, shown) => { const n = hName(id); return kind(id) === shown || (n[0] === HTML && name.test(n[2])); };
  const row = (id) => {
    const r = rows.length;
    rows[r] ??= [];
    for (const c of hChildren(id)) if (hKind(c) === ELEMENT && is(c, /^t[dh]$/, 'table-cell')) rows[r].push(c);
  };
  const look = (id) => { for (const c of hChildren(id)) if (hKind(c) === ELEMENT) { if (is(c, /^tr$/, 'table-row')) row(c); else if (is(c, /^t(?:head|body|foot)$/, '') || /^table-(?:row-group|header-group|footer-group)$/.test(kind(c))) look(c); } };
  look(top.id);
  const grid = rows.map(() => []);
  rows.forEach((cells, r) => {
    let c = 0;
    for (const id of cells) {
      while (grid[r][c] !== undefined) c++;
      const span = (a) => Math.max(1, Math.min(1000, parseInt(hAttr(id, a) ?? '1', 10) || 1)), cell = { id, r, c, w: span('colspan'), h: span('rowspan') };
      for (let y = r; y < Math.min(rows.length, r + cell.h); y++) for (let x = c; x < c + cell.w; x++) grid[y][x] ??= cell;
    }
  });
  return grid;
}
function gridStep(top, g, s, key, across, step) {
  const grid = gridCells(top), wide = Math.max(0, ...grid.map((r) => r.length)), tall = grid.length;
  const item = (cell) => { if (cell === undefined) return null; if (cell.item !== undefined) return cell.item; const x = S(wrap(cell.id)); return (cell.item = groupSaid(x)?.none ? null : groupStop(x) ? x : groupItems(x, null)[0] ?? null); };
  const here = grid.flat().find((c) => c !== undefined && (c.id === s.id || hContains(c.id, s.id)));
  if (here === undefined) return null;
  if (key === 'Home' || key === 'End') { const l = grid[here.r].map(item).filter((x) => x !== null); return key === 'Home' ? l[0] : l.at(-1); }
  const [lines, long, how] = across ? [wide, tall, g.column] : [tall, wide, g.row], at = (line, i) => (across ? grid[i]?.[line] : grid[line]?.[i]);
  let line = across ? here.c : here.r, i = across ? (step > 0 ? here.r + here.h : here.r - 1) : step > 0 ? here.c + here.w : here.c - 1;
  for (let n = 0; n <= lines * long + long; n++) {
    if (i < 0 || i >= long) {
      if (how === '') return null;
      if (how === 'flow') line = (line + step + lines) % lines;
      i = step > 0 ? 0 : long - 1;
    }
    const cell = at(line, i), x = cell === here ? null : item(cell);
    if (x !== null && x !== s) return x;
    if (cell === here && how === 'wrap') return null;
    i += step;
  }
  return null;
}
/** Which stops of Tab are there with the groups (`list` = without them; `from` = where the focus is): the others are left out. */
function groupedStops(list, from) {
  if (!groupsThere()) return null;
  const parts = [], part = new Map(), last = new Map();
  /** An open popover that an item of the group has opened does not cut the group in two. */
  const within = (s, top) => { for (let x = s; x !== null; x = shownParent(x)) if (onTop(x)) return x.pop?.source !== undefined && x.pop?.source !== null && groupOf(S(x.pop.source)) === top; return false; };
  for (const s of list) {
    const top = groupOf(s);
    for (const [t, p] of last) if (t !== top && !within(s, t)) last.delete(t);
    if (top === null) continue;
    // (What needs the arrows itself is left with Tab: to what is next to it.)
    const alone = s === from && ['inline', 'block'].some((a) => groupSaid(top)[a] && usesArrows(s, a === 'block'));
    let p = alone ? undefined : last.get(top);
    if (p === undefined) { p = { top, list: [], entry: null, near: 0 }; parts.push(p); if (alone) { p.alone = true; const before = last.get(top); if (before) before.near = -1; last.set(top, (p.next = { top, list: [], entry: null, near: 1 })); parts.push(p.next); } else last.set(top, p); }
    p.list.push(s); part.set(s, p);
  }
  if (part.size === 0) return null;
  const radio = from && from.local === 'input' && inputType(from) === 'radio' ? radioGroup(from) : null;
  for (const p of parts) {
    const good = p.list.filter((x) => x === from ? groupStop(x) : !(radio !== null && radio.includes(x))), { memory } = groupSaid(p.top), was = p.top.groupLast;
    p.entry = p.alone ? from : p.near !== 0 && good.length > 0 ? (p.near > 0 ? good[0] : good.at(-1)) : (memory && was && good.includes(was) ? was : undefined) ?? good.find((x) => hAttr(x.id, 'focusgroupstart') !== null) ?? good[0] ?? null;
  }
  const mine = from ? part.get(from) : undefined;
  return (s) => { const p = part.get(s); return p === undefined || (p !== mine && p.entry === s); };
}
/** A group remembers where the focus was in it. */
function groupFocused(s) { if (!groupsThere()) return; const top = groupOf(s); if (top !== null) top.groupLast = s; }
/** The role that a group gives to itself or to its items, if they have none of their own (`r`); `role` says those of others. */
const GROUP_ITEMS = { tablist: 'tab', radiogroup: 'radio', listbox: 'option', menu: 'menuitem', menubar: 'menuitem', feed: 'article' };
function groupRole(s, r, role) {
  if (!groupsThere() || (r !== 'generic' && r !== 'button')) return r;
  const own = groupSaid(s);
  if (r === 'generic' && own !== null && !own.none && own.kind !== 'grid') return own.kind;
  if (!canFocus(s)) return r;
  const top = groupOf(s), kind = top === null ? null : groupSaid(top).kind, as = GROUP_ITEMS[kind];
  return as === undefined || (kind === 'feed' && r !== 'generic') || role(top) !== kind ? r : as;
}
for (const name of ['HTMLElement', 'SVGElement', 'MathMLElement']) if (win[name]) member(win[name], {
  get focusGroup() { return tokenList(E(this), 'focusgroup', GROUP_WORDS); }, set focusGroup(v) { this.focusGroup.value = v; },
  get focusGroupStart() { return hAttr(E(this).id, 'focusgroupstart') !== null; }, set focusGroupStart(v) { if (v) changeAttr(E(this), null, null, 'focusgroupstart', ''); else dropAttr(E(this), null, 'focusgroupstart'); },
});
