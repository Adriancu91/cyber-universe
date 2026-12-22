// What opens over the page: popovers (HTML 6.12), dialogs (4.11.4), the buttons that command them (`popovertarget`, `commandfor`),
// the "top layer" (Fullscreen 2), the `inert` attribute.

/** The top layer of the document of `s`: elements shown over everything else, the last one on top. The page engine is told. */
function topLayer(s, add) {
  // (The page engine knows an open list by `:open`.)
  if (s.listing) { if (add) X.openUsed = true; else if (s.unwatch) { s.unwatch(); s.unwatch = null; } return; }
  const d = docState(s), l = (d.topLayer ??= []), i = l.indexOf(s);
  if (i >= 0) l.splice(i, 1);
  if (add) { X.openUsed = true; l.push(s); } else if (s.unwatch) { s.unwatch(); s.unwatch = null; }
  hTopLayer(d.id, ...l.map((x) => x.id));
}
/** What selectors ask about an element that may be open (`:popover-open`, `:modal`). */
function tellOpen(s) { if (s.custom) markCustom(s); else { s.validWords = [...openWords(s), ...(X.validTold ? validWords(s) : [])].join(' '); hMarks(s.id, s.validWords); } }
const openWords = (s) => { const out = []; if (s.pop) out.push(s.listing ? 'open' : 'popover-open'); else if (X.picking && X.picking === s) out.push('open'); if (s.modal || s.full) out.push('modal'); if (s.full || s.fullHost) out.push('fullscreen'); if (s.pip) out.push('picture-in-picture'); if (s.indeterminate) out.push('indeterminate'); if (s.slots) out.push('has-slotted');
  if (isMedia(s)) { const m = s.media; out.push(m && !m.paused ? 'playing' : 'paused'); if (m?.seeking) out.push('seeking'); if (m ? silent(m) : hAttr(s.id, 'muted') !== null) out.push('muted'); }
  return out; };
/** The parent in the tree as it is shown: slots and shadow hosts count. */
const shownParent = (s) => { if (s.host) return S(s.host); const slot = X.shadowsUsed ? assignedSlot(s) : null; if (slot) return S(slot); const p = hParent(s.id); return p === null ? null : S(wrap(p)); };
/** Is `x` shown inside `s` (slots count)? */
const shownInside = (s, x) => { for (let n = x; n; n = shownParent(n)) if (n === s) return true; return false; };
const alive_ = (d) => d.view !== null && d.view !== undefined && !S(d.view).dead;

// ---- attributes that name an element (HTML 2.6.1, "reflecting … element")

/** The element that the attribute `attr` of `s` names, or null. */
function elementRef(s, attr) {
  const given = s.refs?.get(attr);
  if (given !== undefined) {
    // Set by a script: it counts as long as it can be reached from here without looking into shadow trees.
    const g = S(given), root = rootState(g);
    for (let r = rootState(s); ; r = rootState(S(r.host))) { if (r === root) return given; if (!r.host) return null; }
  }
  const id = hAttr(s.id, attr);
  return id ? firstById(rootState(s), id) : null;
}
function setElementRef(s, attr, v) {
  if (v === null || v === undefined) { s.refs?.delete(attr); dropAttr(s, null, attr); return; }
  if (!branded(v) || S(v).k !== ELEMENT) throw new TypeError('not an Element');
  changeAttr(s, null, null, attr, '');
  (s.refs ??= new Map()).set(attr, v);
}

// ---- the `toggle` event: one for several changes

function queueToggle(s, before, now, source, own = 'toggling') {
  if (s[own]) { before = s[own].before; timers.delete(s[own].timer); }
  s[own] = { before, timer: addTimer(() => { s[own] = null; dispatch(s, s.self, makeEvent(win.ToggleEvent, 'toggle', { composed: !!source, oldState: before, newState: now, source })); }, 0, false, []) };
}
/** False = the page does not want it. */
const beforeToggle = (s, before, now, source) => s.listing || dispatch(s, s.self, makeEvent(win.ToggleEvent, 'beforetoggle', { cancelable: now === 'open', composed: !!source, oldState: before, newState: now, source }));

// ---- popovers. `s.pop` = { mode, invoker, focus } while it is shown

const popoverType = (s) => { if (s.listing) return 'auto'; const v = s.ns === HTML ? hAttr(s.id, 'popover') : null; if (v === null) return null; const t = lower(v); return t === '' || t === 'auto' ? 'auto' : t === 'hint' ? 'hint' : 'manual'; };
/** The popovers that close by themselves, in the order in which they were opened. */
const openPopovers = (d, mode) => (mode === 'hint' ? d.hintPopovers ??= [] : d.autoPopovers ??= []);
/** "Check popover validity". */
function popoverReady(s, shown, loud, doc = null, anywhere = false) {
  const no = (name, text) => { if (loud) fail(name, text); return false; };
  if (popoverType(s) === null) return no('NotSupportedError', 'The element is not a popover');
  if (!!s.pop !== shown) return false;
  const d = docState(s);
  if (!anywhere && (!connected(s) || (!shown && !alive_(d)) || (doc !== null && d !== doc) || s.modal)) return no('InvalidStateError', 'The popover cannot change now');
  return true;
}
function showPopover(s, loud, source) {
  if (!popoverReady(s, false, loud)) return;
  const d = docState(s), nested = !!s.popBusy;
  s.popBusy = true;
  try {
    if (!beforeToggle(s, 'closed', 'open', source)) return;
    if (!popoverReady(s, false, loud, d)) return;
    const type = popoverType(s);
    let restore = false, under = null;
    if (type !== 'manual') {
      if (d.popClosing) { if (loud) fail('InvalidStateError', 'Other popovers are closing'); return; }
      const events = !nested, hints = openPopovers(d, 'hint'), autos = openPopovers(d, 'auto'), hint = popoverAncestor(s, hints, source);
      let into = type;
      under = popoverAncestor(s, autos, source);
      // An `auto` opened from inside a hint lives among the hints.
      if (hint) { closeAbove(hints, hint, false, events); into = 'hint'; under = null; } else {
        closePopovers(hints, false, events);
        if (type === 'auto') { if (under) closeAbove(autos, under, false, events); else closePopovers(autos, false, events); }
      }
      if (popoverType(s) !== type) { if (loud) fail('InvalidStateError', 'The type of the popover has changed'); return; }
      if (!popoverReady(s, false, loud, d)) return;
      restore = openPopovers(d, 'auto').length + openPopovers(d, 'hint').length === 0;
      openPopovers(d, into).push(s);
      s.popList = into;
    }
    const before = d.active ?? null;
    s.openedAt = ++opened_;
    s.pop = { mode: type, under, focus: null, source: source ?? null };
    topLayer(s, true);
    if (type !== 'manual' && docState(s).view) s.unwatch = S(docState(s).view).api.watchElement(s, false, () => hidePopover(s, true, true), () => !!s.pop);
    tellOpen(s);
    if (s.listing) { focusLine(s); if (s.pop) s.pop.focus = s; return; }
    focusInto(s);
    if (restore && s.pop && popoverType(s) !== null) s.pop.focus = before;
    queueToggle(s, 'closed', 'open', source);
  } finally { if (!nested) s.popBusy = false; }
}
function hidePopover(s, refocus, events, loud = false, anywhere = false, source = null) {
  if (!popoverReady(s, true, loud, null, anywhere)) return;
  const d = s.popDoc ?? docState(s), nested = !!s.popBusy;
  s.popBusy = true;
  if (nested) events = false;
  try {
    const own = s.pop, list = own.mode === 'manual' ? null : openPopovers(d, s.popList);
    if (list) { closeInside(s, refocus, events); if (!popoverReady(s, true, loud, null, anywhere)) return; }
    if (events) {
      const last = list !== null && list[list.length - 1] === s;
      if (list) d.popClosing = (d.popClosing ?? 0) + 1;
      try { beforeToggle(s, 'open', 'closed', source); } finally { if (list) d.popClosing--; }
      if (last && s.pop && list[list.length - 1] !== s) closeInside(s, refocus, false);
      if (!popoverReady(s, true, loud, null, anywhere)) return;
    }
    if (list) { const i = list.indexOf(s); if (i >= 0) list.splice(i, 1); }
    s.pop = null;
    topLayer(s, false);
    const list_ = s.listing;
    s.listing = false;
    tellOpen(s);
    if (events && !list_) queueToggle(s, 'open', 'closed', source);
    if (own.focus && refocus) { const a = d.active; if (a && shownInside(s, a)) focusElement(own.focus); }
  } finally { if (!nested) s.popBusy = false; }
}
function closePopovers(list, refocus, events) { for (let n = list.length; n > 0 && list.length > 0; n--) hidePopover(list[list.length - 1], refocus, events); }
/** Closes what was opened in `list` after `s`. */
function closeAbove(list, s, refocus, events) {
  for (let round = 0; round < 100; round++) {
    const i = list.indexOf(s);
    if (i < 0 || i === list.length - 1) return;
    const next = list[i + 1];
    for (let n = list.length; next.pop && n > 0 && list.length > 0; n--) hidePopover(list[list.length - 1], refocus, events);
    // Opened again meanwhile by a listener: the next round is without events.
    events = false;
  }
}
/** Closes the popovers that live inside `s`. The hints are a list of their own; the first one may stand on an `auto`. */
function closeInside(s, refocus, events) {
  const d = s.popDoc ?? docState(s), hints = openPopovers(d, 'hint'), autos = openPopovers(d, 'auto');
  if (hints.includes(s)) { closeAbove(hints, s, refocus, events); return; }
  const under = hints[0]?.pop?.under;
  if (under && autos.indexOf(under) >= autos.indexOf(s)) closePopovers(hints, refocus, events);
  closeAbove(autos, s, refocus, events);
}
/** Closes every popover, except `end` (a popover that stays) and those it stands on. `end` may be a document (state): all. */
function dismissUntil(end, refocus, events) {
  const d = end.k === DOCUMENT ? end : docState(end), hints = openPopovers(d, 'hint'), autos = openPopovers(d, 'auto');
  let auto = end.k === DOCUMENT ? null : end;
  if (hints.includes(end)) { closeAbove(hints, end, refocus, events); auto = hints[0]?.pop?.under ?? null; } else closePopovers(hints, refocus, events);
  if (auto) closeAbove(autos, auto, refocus, events); else closePopovers(autos, refocus, events);
}
/** The open popover of `list` that `s` is (or will be) inside of, by the tree or by the button that opens it. */
function popoverAncestor(s, list, source) {
  let best = -1;
  const look = (from) => {
    for (let c = from; c; c = shownParent(c)) {
      c = nearestPopover(c);
      if (!c) return;
      const i = list.indexOf(c);
      if (i >= 0) { best = Math.max(best, i); return; }
    }
  };
  look(shownParent(s));
  if (source) look(S(source));
  return best < 0 ? null : list[best];
}
/** The nearest open popover around (or at) `s` that closes by itself. */
function nearestPopover(s) { for (let x = s; x; x = shownParent(x)) if (x.pop && x.pop.mode !== 'manual') return x; return null; }
/** The popover that a press on `s` belongs to: around it, or the one of the button around it. */
function pressedPopover(s) {
  const d = docState(s), all = [...openPopovers(d, 'auto'), ...openPopovers(d, 'hint')];
  let of = null;
  for (let x = s; x && !of; x = shownParent(x)) {
    if (x.k !== ELEMENT) continue;
    const t = commandTarget(x) ?? popoverTarget(x);
    if (t && S(t).pop && S(t).pop.mode !== 'manual') of = S(t);
  }
  const around = nearestPopover(s);
  return all[Math.max(all.indexOf(around), all.indexOf(of))] ?? null;
}
/** A press and a release outside close what closes by itself ("light dismiss"). `s` = the element pressed (state). */
function lightDismiss(type, s, p) {
  const d = docState(s);
  if (type === 'down') {
    d.pressedDialog = pressedDialog(s, p);
    if (openPopovers(d, 'auto').length + openPopovers(d, 'hint').length > 0) d.pressedPopover = pressedPopover(s); else d.pressedPopover = undefined;
    return;
  }
  if (d.pressedPopover !== undefined) {
    const p = pressedPopover(s), same = p === d.pressedPopover;
    d.pressedPopover = undefined;
    if (same) dismissUntil(p ?? d, false, true);
  }
  const top = openDialogs(d).at(-1), was = d.pressedDialog;
  d.pressedDialog = undefined;
  if (top && was !== undefined && closedBy(top) === 'any' && was !== top && pressedDialog(s, p) !== top) requestClose(top, undefined, null);
}

// ---- dialogs

/** Counts what opens: the Esc key closes the last one. */
let opened_ = 0;
const openDialogs = (d) => (d.dialogs ??= []).filter((x) => hAttr(x.id, 'open') !== null && connected(x));
/** The dialog that a press at `p` on `s` is in; around a modal one, on its `::backdrop`, is outside of it. */
function pressedDialog(s, p) {
  if (s.modal) { const r = hRects(s.id); if (r.length > 0 && (p.x < r[0] || p.y < r[1] || p.x >= r[0] + r[2] || p.y >= r[1] + r[3])) return null; }
  for (let x = s; x; x = shownParent(x)) if (x.local === 'dialog' && x.ns === HTML && hAttr(x.id, 'open') !== null) return x;
  return null;
}
/** The computed `closedby`: "any", "closerequest" or "none". */
const closedBy = (s) => { const v = lower(hAttr(s.id, 'closedby') ?? ''); return ['any', 'closerequest', 'none'].includes(v) ? v : s.modal ? 'closerequest' : 'none'; };
function openDialog(s, modal, source) {
  const open = hAttr(s.id, 'open') !== null, d = docState(s);
  if (open && !!s.modal === modal) return;
  if (open) fail('InvalidStateError', 'The dialog is already open');
  if (modal) {
    if (!alive_(d)) fail('InvalidStateError', 'The document is not shown');
    if (!connected(s)) fail('InvalidStateError', 'The dialog is not in the page');
    if (s.pop) fail('InvalidStateError', 'The dialog is open as a popover');
  }
  if (!beforeToggle(s, 'closed', 'open', source)) return;
  if (hAttr(s.id, 'open') !== null || (modal && (!connected(s) || s.pop))) return;
  queueToggle(s, 'closed', 'open', source, 'dialogToggling');
  s.byMethod = true;
  changeAttr(s, null, null, 'open', '');
  s.byMethod = false;
  X.openUsed = true;
  (docState(s).dialogs ??= []).push(s);
  s.openedAt = ++opened_;
  if (modal) { s.modal = true; topLayer(s, true); tellOpen(s); if (docState(s).view) s.unwatch = S(docState(s).view).api.watchElement(s, true, () => closeDialog(s, undefined, null), () => s.modal && closedBy(s) !== 'none'); }
  s.focusBefore = d.active ?? null;
  const auto = popoverAncestor(s, openPopovers(d, 'auto'), source), hint = popoverAncestor(s, openPopovers(d, 'hint'), source);
  dismissUntil(hint ?? auto ?? d, false, true);
  focusInto(s);
}
function closeDialog(s, result, source) {
  if (hAttr(s.id, 'open') === null) return;
  beforeToggle(s, 'open', 'closed', source);
  if (hAttr(s.id, 'open') === null) return;
  // (`close` is of what the user does, which goes before: the others do it like this too.)
  addTimer(() => dispatch(s, s.self, makeEvent(Event, 'close')), 0, false, []);
  queueToggle(s, 'open', 'closed', source, 'dialogToggling');
  s.byMethod = true;
  dropAttr(s, null, 'open');
  s.byMethod = false;
  const modal = s.modal, d = docState(s);
  dialogGone(s);
  if (result !== undefined && result !== null) s.returnValue = result;
  const back = s.focusBefore;
  s.focusBefore = null;
  const a = d.active, inside = a && shownInside(s, a);
  if (back && connected(back)) { if (modal || inside) focusElement(back, d); } else if (inside) focusElement(null, d);
}
/** A dialog that is open because of its attribute: it may close by itself too (`closedby`). */
function dialogArrived(s) { if (s.ns !== HTML || hAttr(s.id, 'open') === null || !connected(s)) return; const l = (docState(s).dialogs ??= []); if (l.includes(s)) return; X.openUsed = true; s.openedAt = ++opened_; l.push(s); }
/** It is not open any more, however that came. */
function dialogGone(s) {
  const l = docState(s).dialogs, i = l ? l.indexOf(s) : -1;
  if (i >= 0) l.splice(i, 1);
  if (s.modal) { s.modal = false; topLayer(s, false); tellOpen(s); }
}
/** The Esc key, `requestClose()`, a click outside: the page may say no. */
function requestClose(s, result, source) {
  if (hAttr(s.id, 'open') === null || s.asking || !connected(s) || !alive_(docState(s))) return;
  s.asking = true;
  try { if (dispatch(s, s.self, makeEvent(Event, 'cancel', { cancelable: true })) && hAttr(s.id, 'open') !== null) closeDialog(s, result, source); } finally { s.asking = false; }
}
/** The Esc key closes what was opened last; false = there is nothing to close. */
function closeTop(d) {
  if (d.view && S(d.view).closers && S(d.view).api.closeByKey()) return true;
  let top = null;
  for (const x of [...(d.topLayer ?? []).filter((x) => x.pop && x.pop.mode !== 'manual'), ...openDialogs(d)]) if (top === null || (x.openedAt ?? 0) >= (top.openedAt ?? 0)) top = x;
  // (A dialog that does not close so does not let those under it close either.)
  if (!top || (!top.pop && closedBy(top) === 'none')) return false;
  if (top.pop) hidePopover(top, true, true); else requestClose(top, undefined, null);
  return true;
}
/** The focusing steps of popovers and dialogs. */
function focusInto(s) {
  const d = docState(s), dialog = s.local === 'dialog';
  if (!connected(s)) return;
  if (maybeInert(s)) { if (d.active && maybeInert(d.active)) focusElement(null, d); return; }
  let to = null;
  if (hAttr(s.id, 'autofocus') !== null) to = s; else {
    const look = (id, all) => {
      for (const c of hChildren(id)) {
        if (hKind(c) !== ELEMENT) continue;
        const x = S(wrap(c));
        // What is inside a closed window, or inert, is not there.
        if (hAttr(c, 'inert') !== null || (popoverType(x) !== null && !x.pop) || (x.local === 'dialog' && x.ns === HTML && hAttr(c, 'open') === null)) continue;
        if ((all || hAttr(c, 'autofocus') !== null) && canFocus(x) && !(parseInt(hAttr(c, 'tabindex'), 10) < 0 && all && hAttr(c, 'autofocus') === null)) return x;
        const r = (x.shadow ? look(S(x.shadow).id, all) : null) ?? look(c, all);
        if (r) return r;
      }
      return null;
    };
    to = look(s.id, false) ?? (s.shadow ? look(S(s.shadow).id, false) : null);
    if (to === null && dialog) to = look(s.id, true) ?? s;
  }
  if (to === null) return;
  if (to === s) s.focusHere = true;
  focusElement(to);
  if (dialog && d.active !== to) focusElement(null, d);
  d.autofocused = true;
}

/** HTML 6.6.7, the `autofocus` attribute: those who want it wait in the order in which they came; before the next frame is drawn the first
 *  that can have the focus gets it, unless something has it already. Once for a page. */
function firstFocus(d) { autoArrived([d.id]); }
function autoArrived(ids) {
  for (const top of ids) {
    const d = S(wrap(hOwner(top)));
    if (!d.view || S(d.view).dead) continue;
    const t = topDocument(d);
    if (t.autofocused) continue;
    const list = hKind(top) === ELEMENT && hAttr(top, 'autofocus') !== null ? [top] : [];
    if (hFirst(top) !== null) list.push(...hQuery(top, '[autofocus]', false));
    if (list.length === 0 || !autoAllowed(d, t)) continue;
    t.auto ??= [];
    for (const id of list) { const s = S(wrap(id)), i = t.auto.indexOf(s); if ((s.ns !== HTML && s.ns !== SVG && s.ns !== MATHML) || (s.ns === SVG && svgHidden(s)) || (i >= 0 && hKind(top) !== ELEMENT)) continue; if (i >= 0) t.auto.splice(i, 1); t.auto.push(s); }
    if (!t.autoPlanned) { t.autoPlanned = true; S(t.view).api.beforeFrame(() => { t.autoPlanned = false; flushAuto(t); }); }
  }
}
/** Only pages of the same site as the one of the tab, all the way up. */
function autoAllowed(d, t) { for (let x = d; x !== t;) { if (originOf(x) !== originOf(t)) return false; const f = frameOf(x); if (!f) return false; x = docState(f); } return true; }
function flushAuto(t) {
  if (t.autofocused || !t.view || S(t.view).dead) return;
  if (t.active) { t.autofocused = true; t.auto = []; return; }
  while (t.auto.length) {
    const s = t.auto[0], d = docState(s);
    if (!connected(s) || !d.view || S(d.view).dead) { t.auto.shift(); continue; }
    if (renderBlocked(d)) { t.autoPlanned = true; S(t.view).api.beforeFrame(() => { t.autoPlanned = false; flushAuto(t); }); return; }
    t.auto.shift();
    if (topDocument(d) !== t || d.hadTarget || findTarget(d) !== null || (X.framed && !mayFocus(d.view))) continue;
    if ((s.shadow && S(s.shadow).delegatesFocus ? focusInside(s) === null : !canFocus(s)) || hiddenNow(s) || maybeInert(s)) continue;
    t.autofocused = true; t.auto = [];
    focusElement(s);
    return;
  }
}
/** Something that had the focus may have lost the right to it: looked at after the next frame, without `blur` (HTML "focus fixup"). */
function focusMayGo() {
  if (X.fixing) return;
  X.fixing = true;
  beforeFrame(() => addTimer(() => {
    X.fixing = false;
    const d = X.focused, a = d?.active;
    if (!a || !connected(a) || (a.focusHere !== true && canFocus(a) && !hiddenNow(a) && !maybeInert(a))) return;
    d.active = null; d.lastAt = a;
    hFocus(null, false);
  }, 4, false, []));
}
/** Before the page is drawn: what a style has taken off the screen does not keep the keys (HTML, "focus fixup"). */
function focusUnshown() {
  const d = X.focused, a = d?.active;
  if (!a || a.k !== ELEMENT || X.shownAt === X.version || !connected(a) || a.focusHere === true) return;
  X.shownAt = X.version;
  for (let x = a.id; x !== null && hKind(x) === ELEMENT; x = hParent(x)) if (hStyle(x, 'display') === 'none' && !(x === a.id && a.local === 'area')) { d.active = null; d.lastAt = a; hFocus(null, false); return; }
}
/** Not shown because of a closed dialog or popover, or of `hidden`. */
function hiddenNow(s) {
  for (let x = s; x; x = shownParent(x)) if (x.k === ELEMENT && x.ns === HTML && (hAttr(x.id, 'hidden') !== null || (popoverType(x) !== null && !x.pop) || (x.local === 'dialog' && hAttr(x.id, 'open') === null))) return true;
  return false;
}

/** Is it behind a modal dialog, or inside something `inert`? Then it gets no focus and no clicks. */
function isInert(s) {
  const d = docState(s), modal = d.topLayer?.length ? d.topLayer.findLast((x) => x.modal) : undefined;
  let inside = modal === undefined;
  for (let x = s; x; x = shownParent(x)) {
    // A popover opened over a modal dialog works.
    if (!inside && x.pop && d.topLayer.indexOf(x) > d.topLayer.indexOf(modal)) inside = true;
    if (x.k === ELEMENT && x.ns === HTML && hAttr(x.id, 'inert') !== null) return true;
    if (x === modal) return false;
  }
  return !inside;
}
/** Is there anything `inert` at all? (Looked for once after every change, until something is found.) */
function inertThere() {
  if (X.inertUsed) return true;
  if (X.inertSeen === X.version) return false;
  X.inertSeen = X.version;
  return (X.inertUsed = X.windows.some((w) => !S(w).dead && hQuery(S(S(w).api.document).id, '[inert]', false).length > 0));
}
const maybeInert = (s) => (docState(s).topLayer?.length > 0 || inertThere()) && isInert(s);
/** The frame whose page cannot be reached with the mouse, because it is inert itself: of those around `d` the one outermost; or null. */
function inertFrame(d) { let out = null; for (let f = X.framed ? frameOf(d) : null; f && f.k === ELEMENT; f = frameOf(docState(f))) if (maybeInert(f)) out = f; return out; }

/** A popover or a dialog left the page (with everything around it). */
function openRemoved(id, doc) {
  const d = S(wrap(doc)), gone = (x) => !connected(x) || docState(x) !== d;
  if (X.lock && X.lock.d === d && gone(X.lock.s)) freeMouse();
  for (const x of [...(d.autoPopovers ?? []), ...(d.hintPopovers ?? [])]) if (x.listing && gone(x)) { x.popDoc = d; hidePopover(x, false, false, false, true); x.popDoc = undefined; }
  if (!d.topLayer?.length && !d.dialogs?.length) return;
  fullRemoved(d, gone);
  for (const x of [...(d.topLayer ?? [])]) if (x.pop && gone(x)) { x.popDoc = d; hidePopover(x, false, false, false, true); x.popDoc = undefined; const i = d.topLayer.indexOf(x); if (i >= 0) d.topLayer.splice(i, 1); }
  for (const x of [...(d.dialogs ?? [])]) if (gone(x)) { d.dialogs = d.dialogs.filter((y) => y !== x); if (x.modal) { x.modal = false; const i = d.topLayer.indexOf(x); if (i >= 0) d.topLayer.splice(i, 1); tellOpen(x); } x.focusBefore = null; }
  hTopLayer(d.id, ...(d.topLayer ?? []).map((x) => x.id));
}
/** Attributes that matter here (called from `formAttribute`). */
function windowAttribute(el, local, old, value) {
  if (local === 'popover') {
    const type = (v) => (v === null ? null : ['', 'auto'].includes(lower(v)) ? 'auto' : lower(v) === 'hint' ? 'hint' : 'manual');
    if (el.pop && type(old) !== type(value)) {
      // (It has to count as a popover while it closes.)
      if (value === null) { el.popBusyType = true; forcedHide(el); } else hidePopover(el, true, true);
    }
  } else if (local === 'popovertarget' || local === 'commandfor' ) el.refs?.delete(local);
  else if (local === 'inert') X.inertUsed = true;
  else if (local === 'open' && !el.byMethod && el.local === 'dialog') { if (value === null) dialogGone(el); else dialogArrived(el); }
}
/** The attribute is gone: the popover closes, its events included. */
function forcedHide(s) {
  const d = docState(s), own = s.pop;
  if (own.mode !== 'manual') { closeInside(s, true, true); const l = openPopovers(d, s.popList), i = l.indexOf(s); if (i >= 0) l.splice(i, 1); }
  if (!s.pop) return;
  beforeToggle(s, 'open', 'closed', null);
  if (!s.pop) return;
  s.pop = null;
  topLayer(s, false);
  tellOpen(s);
  queueToggle(s, 'open', 'closed', null);
  if (own.focus) { const a = d.active; if (a && shownInside(s, a)) focusElement(own.focus); }
}

// ---- buttons that open and close

/** Can this element be such a button now? */
function commander(s, commands) {
  if (s.ns !== HTML || isDisabled(s)) return false;
  if (s.local === 'button') return !formOf(s) || (commands ? lower(hAttr(s.id, 'type') ?? '') === 'button' : s.self.type !== 'submit');
  return !commands && s.local === 'input' && ['button', 'submit', 'image', 'reset'].includes(inputType(s)) && !(formOf(s) && ['submit', 'image'].includes(inputType(s)));
}
/** The popover that a button opens (`popovertarget`), or null. */
function popoverTarget(s) {
  if (s.ns !== HTML || (s.local !== 'button' && s.local !== 'input') || (hAttr(s.id, 'popovertarget') === null) || !commander(s, false)) return null;
  const t = elementRef(s, 'popovertarget');
  return t && popoverType(S(t)) !== null ? t : null;
}
const COMMANDS = ['toggle-popover', 'show-popover', 'hide-popover', 'close', 'request-close', 'show-modal'];
const commandOf = (s) => { const v = hAttr(s.id, 'command') ?? ''; if (v.startsWith('--')) return v; const t = lower(v); return COMMANDS.includes(t) ? t : ''; };
/** The element that a button commands (`commandfor`), or null. */
function commandTarget(s) { return s.ns === HTML && s.local === 'button' && hAttr(s.id, 'commandfor') !== null && commander(s, true) ? elementRef(s, 'commandfor') : null; }
/** The activation behavior of buttons for these attributes; true = there was something to do. `target` = what was clicked. */
function runCommand(s, target) {
  if (s.local === 'button' && hAttr(s.id, 'commandfor') !== null) {
    if (!commander(s, true)) return false;
    const t = commandTarget(s), command = commandOf(s);
    if (!t) return hAttr(s.id, 'popovertarget') === null ? false : runPopoverTarget(s, target);
    const own = command.startsWith('--'), x = S(t), dialog = x.ns === HTML && x.local === 'dialog';
    if (command === '' || x.ns !== HTML) return true;
    if (!own && !command.endsWith('popover') && !dialog) return true;
    const event = makeEvent(win.CommandEvent, 'command', { cancelable: true, composed: true, command, source: s.self });
    // Above the shadow tree that holds both the button and its target nobody hears of it.
    S(event).near = s.self;
    const go = dispatch(x, t, event);
    if (!go || !connected(x) || own) return true;
    const value = hAttr(s.id, 'value') ?? undefined;
    if (command === 'hide-popover' || (command === 'toggle-popover' && x.pop)) { if (popoverReady(x, true, false)) hidePopover(x, true, true, false, false, s.self); } else if (command === 'show-popover' || command === 'toggle-popover') { if (popoverReady(x, false, false)) showPopover(x, false, s.self); } else if (dialog) {
      if (command === 'show-modal') { if (hAttr(x.id, 'open') === null && !x.pop) openDialog(x, true, s.self); } else if (hAttr(x.id, 'open') !== null) { if (command === 'close') closeDialog(x, value, s.self); else requestClose(x, value, s.self); }
    }
    return true;
  }
  return runPopoverTarget(s, target);
}
function runPopoverTarget(s, target) {
  const t = popoverTarget(s);
  if (!t) return false;
  const x = S(t), action = targetAction(s);
  // A click inside a popover that is itself inside the button.
  if (target && target !== s.self && includesShadow(x, S(target)) && includesShadow(s, x)) return true;
  if (x.pop) { if (action !== 'show') hidePopover(x, true, true, false, false, s.self); } else if (action !== 'hide' && popoverReady(x, false, false)) showPopover(x, false, s.self);
  return true;
}
const targetAction = (s) => { const v = lower(hAttr(s.id, 'popovertargetaction') ?? ''); return v === 'show' || v === 'hide' ? v : 'toggle'; };

// ---- what scripts see

eventSpecs.get(eventClass('CommandEvent', Event, [['command', 'str', ''], ['source', 'element', null]]));
for (const C of [win.CommandEvent, win.ToggleEvent]) {
  oDefine(C.prototype, 'source', { get: oGetDesc({ get source() { const s = S(this); return s.source ? retarget(s.source, s.current ?? s.target ?? null) : null; } }, 'source').get, enumerable: true, configurable: true });
}
const sourceArg = (o) => { const v = dict(o).source; if (v === undefined) return null; if (!branded(v) || S(v).k !== ELEMENT || S(v).ns !== HTML) throw new TypeError('`source` is not an HTMLElement'); return v; };
member(HTMLElement, {
  get popover() { return popoverType(E(this)); },
  set popover(v) { const s = E(this); if (v === null || v === undefined) dropAttr(s, null, 'popover'); else changeAttr(s, null, null, 'popover', str(v)); },
  showPopover(options = undefined) { showPopover(E(this), true, sourceArg(options)); },
  hidePopover() { hidePopover(E(this), true, true, true); },
  togglePopover(options = undefined) {
    const s = E(this), given = typeof options === 'object' && options !== null, d = given ? options : {}, force = given ? d.force : options, source = given ? sourceArg(d) : null;
    if (s.pop && (force === undefined || !force)) hidePopover(s, true, true, true);
    else if (!s.pop && (force === undefined || force)) showPopover(s, true, source);
    else popoverReady(s, !!s.pop, true);
    return !!s.pop;
  },
});
for (const C of [G.HTMLButtonElement, G.HTMLInputElement]) member(C, {
  get popoverTargetElement() { return elementRef(E(this), 'popovertarget'); }, set popoverTargetElement(v) { setElementRef(E(this), 'popovertarget', v); },
  get popoverTargetAction() { return targetAction(E(this)); }, set popoverTargetAction(v) { changeAttr(E(this), null, null, 'popovertargetaction', str(v)); },
});
member(G.HTMLButtonElement, {
  get command() { return commandOf(E(this)); }, set command(v) { changeAttr(E(this), null, null, 'command', str(v)); },
  get commandForElement() { return elementRef(E(this), 'commandfor'); }, set commandForElement(v) { setElementRef(E(this), 'commandfor', v); },
});
member(G.HTMLDialogElement, {
  get returnValue() { return E(this).returnValue ?? ''; }, set returnValue(v) { E(this).returnValue = str(v); },
  get closedBy() { return closedBy(E(this)); }, set closedBy(v) { changeAttr(E(this), null, null, 'closedby', str(v)); },
  show() { openDialog(E(this), false, null); },
  showModal() { openDialog(E(this), true, null); },
  close(v = undefined) { closeDialog(E(this), v === undefined ? undefined : str(v), null); },
  requestClose(v = undefined) { requestClose(E(this), v === undefined ? undefined : str(v), null); },
});
