// What the user does: mouse, touch, wheel, keyboard (UI Events, Pointer Events, Touch Events). The page engine says
// which element is under the pointer; the order of the events and their default actions are decided here.

class Touch {
  constructor(init) {
    if (arguments.length < 1) few(1, arguments.length);
    const d = dict(init);
    if (d.identifier === undefined || d.target === undefined) throw new TypeError('identifier and target are required');
    const t = CONVERT.target(d.target);
    if (t === null) throw new TypeError('target is not an EventTarget');
    const n = (k, def = 0) => (d[k] === undefined ? def : CONVERT.double(d[k]));
    brand(this, {
      identifier: d.identifier | 0, target: t, clientX: n('clientX'), clientY: n('clientY'), screenX: n('screenX'), screenY: n('screenY'), pageX: n('pageX'), pageY: n('pageY'),
      radiusX: n('radiusX'), radiusY: n('radiusY'), rotationAngle: n('rotationAngle'), force: n('force'), altitudeAngle: n('altitudeAngle'), azimuthAngle: n('azimuthAngle'), touchType: d.touchType === undefined ? 'direct' : oneOf(d.touchType, ['direct', 'stylus'], 'touchType'),
    });
  }
}
for (const k of ['identifier', 'target', 'clientX', 'clientY', 'screenX', 'screenY', 'pageX', 'pageY', 'radiusX', 'radiusY', 'rotationAngle', 'force', 'altitudeAngle', 'azimuthAngle', 'touchType']) {
  oDefine(Touch.prototype, k, { ...oGetDesc({ get [k]() { return S(this)[k]; } }, k), enumerable: true, configurable: true });
}
idl(Touch);
class TouchList {
  constructor() { illegal(); }
  get length() { return S(this).items.length; }
  item(i) { if (arguments.length < 1) few(1, arguments.length); return S(this).items[i >>> 0] ?? null; }
}
idl(TouchList);
oDefine(TouchList.prototype, Symbol.iterator, { value: Array.prototype.values, writable: true, configurable: true });
const touchListHandler = listHandler({ items: (s) => s.items });
CONVERT.touches = (v) => makeList(TouchList.prototype, touchListHandler, { items: Array.from(v ?? []) });
const TouchEvent = eventClass('TouchEvent', UIEvent, [['touches', 'touches', null], ['targetTouches', 'touches', null], ['changedTouches', 'touches', null], ...MODIFIERS], { getModifierState(keyArg) { if (arguments.length < 1) few(1, 0); const k = { Control: 'ctrlKey', Shift: 'shiftKey', Alt: 'altKey', Meta: 'metaKey' }[str(keyArg)], s = S(this); return k !== undefined && !!s[k]; } });
for (const k of ['touches', 'targetTouches', 'changedTouches']) {
  oDefine(TouchEvent.prototype, k, { ...oGetDesc({ get [k]() { const s = S(this); return (s[k] ??= CONVERT.touches([])); } }, k), enumerable: true, configurable: true });
}
if (hasTouch) EVENT_INTERFACES.touchevent = TouchEvent;
// (Sites take a page for one of a phone when these are there: only with a screen that feels fingers.)
if (hasTouch) handlerAccessors(win, ['touchstart', 'touchend', 'touchmove', 'touchcancel']);
else for (const C of [HTMLElement, win.SVGElement, win.MathMLElement, Document]) if (C) for (const k of ['touchstart', 'touchend', 'touchmove', 'touchcancel']) delete C.prototype[`on${k}`];
if (!hasTouch) for (const k of ['touchstart', 'touchend', 'touchmove', 'touchcancel']) for (let o = win; o && o !== Object.prototype; o = Object.getPrototypeOf(o)) if (Object.hasOwn(o, `on${k}`)) delete o[`on${k}`];

// ---- pointers (Pointer Events 3). `X.pointers`: number → { id, kind, primary, x, y, buttons, hold: the element that is to have
// it ("pending pointer capture"), held: the one that has it now, quiet: the page wants no mouse events for this press, over:
// what it is over, by document, downs: where each button went down }. The mouse is number 1, fingers come after it.

const newPointer = (id, kind, primary) => ({ id, kind, primary, x: 0, y: 0, buttons: 0, hold: null, held: null, quiet: false, over: new Map(), doc: null, downs: new Map() });
X.pointers ??= new Map([[1, newPointer(1, 'mouse', true)]]);
const mouse = X.pointers.get(1);
/** The mouse for the old events: what it is over is kept apart, because a listener may move things between the two. */
const oldMouse = { over: new Map() };
const clicked = { count: 0, time: 0, target: null, x: 0, y: 0 }, held = { ctrlKey: false, shiftKey: false, altKey: false, metaKey: false };
const alive = (t) => (t !== null && connected(S(t)) ? t : null);
/** Something always gets the event: the element under the pointer, or the root. */
const inputTarget = (t, keys = false) => { let n = t ?? document.documentElement ?? document; n = inertFrame(docState(S(n)))?.self ?? n; while (S(n).k === ELEMENT && maybeInert(S(n)) && hParent(S(n).id) !== null) n = eventParentNode(n); if (!keys) n = overPage(n); inputView = windowOf(S(n)) ?? win; return n; };
/** While a modal dialog is open the page behind it gets nothing: a press there is one on what lies around the dialog (`::backdrop`), which is its own. */
const overPage = (n) => { const s = S(n), m = X.openUsed && (s.k !== ELEMENT || maybeInert(s)) ? docState(s).topLayer?.findLast((x) => x.modal) : undefined; return m && connected(m) && !includesShadow(m, s) && hPseudoStyle(m.id, '::backdrop', 'display') !== 'none' ? m.self : n; };
let inputView = win;
/** Events are made in the realm of the window that gets them. */
const inputEvent = (C, type, init) => (inputView === win ? makeEvent(C, type, init) : S(inputView).api.event(C.name, type, init));
const ancestors = (t) => { const out = []; for (let n = t; n !== null; n = eventParentNode(n)) out.push(n); return out; };
function eventParentNode(n) { const s = S(n); if (s.host) return s.host; const slot = assignedSlot(s); return slot ?? wrap(hParent(s.id)); }
/** The first of these that is still in the page where it was. */
const stillShown = (path) => path.find((n) => connected(S(n)) && S(n).k === ELEMENT) ?? null;

/** Where the page of the document `d` (a frame) begins in the window. */
function frameShift(d) {
  let x = 0, y = 0;
  for (let f = frameOf(d); f; f = frameOf(docState(f))) { const r = hRects(f.id); x += (r[0] ?? 0) + f.self.clientLeft; y += (r[1] ?? 0) + f.self.clientTop; }
  return [x, y];
}
function mouseInit(x, y, extra) {
  const d = S(S(inputView).api.document);
  let cx = x, cy = y;
  if (frameOf(d)) { const [a, b] = frameShift(d); cx -= a; cy -= b; }
  return { bubbles: true, cancelable: true, composed: true, view: inputView, clientX: cx, clientY: cy, screenX: x, screenY: y, buttons: mouse.buttons, ...held, ...extra };
}
/** Sends one event to `target`, in its window. False = canceled. */
function sendInput(C, type, target, x, y, extra) { inputView = windowOf(S(target)) ?? win; return dispatch(S(target), target, inputEvent(C, type, mouseInit(x, y, extra))); }
const sendPointer = (p, type, target, extra) => {
  const e = { buttons: p.buttons, button: -1, pointerId: p.id, pointerType: p.kind, isPrimary: p.primary, pressure: p.buttons ? 0.5 : 0, ...extra };
  // A caught mouse stays where it was.
  const l = p.id === 1 ? X.lock : null;
  return sendInput(PointerEvent, type, target, l ? l.x : p.x, l ? l.y : p.y, e);
};

/** The pointer (or the old mouse) is over `target` now (null = over nothing): "out", "leave", "over", "enter", in each document on the
 *  way. `o` = { over: document → { at, in: the elements entered } }; `send(type, node, extra)`. */
function crossTo(o, target, send) {
  const now = new Map(), edge = { bubbles: false, cancelable: false, composed: false };
  for (let n = target; n !== null; ) { const d = docState(S(n)); now.set(d, n); n = frameOf(d)?.self ?? null; }
  const step = (d, to) => {
    const was = o.over.get(d) ?? { at: null, in: [] };
    if (was.at === to && to !== null) return;
    const from = was.at !== null && connected(S(was.at)) && docState(S(was.at)) === d ? was.at : null, path = to === null ? [] : ancestors(to).filter((n) => S(n).k === ELEMENT);
    const left = was.in.filter((n) => !path.includes(n)), came = path.filter((n) => !was.in.includes(n)).reverse();
    if (to === null) o.over.delete(d); else o.over.set(d, { at: to, in: path });
    watchPointers();
    const there = (n) => connected(S(n)) && docState(S(n)) === d && alive_(d);
    if (from !== null) send('out', from, { relatedTarget: to });
    for (const n of left) if (there(n)) send('leave', n, { relatedTarget: to, ...edge });
    if (to === null) return;
    if (there(to)) send('over', to, { relatedTarget: from });
    for (const n of came) if (there(n)) send('enter', n, { relatedTarget: from, ...edge });
  };
  for (const d of [...o.over.keys()].reverse()) if (!now.has(d)) step(d, null);
  for (const d of [...now.keys()].reverse()) step(d, now.get(d));
  watchPointers();
}
/** The nodes that pointers know of, for those who take nodes out of the page (`pointedGone`). */
function watchPointers() {
  const ids = new Set();
  for (const o of [...X.pointers.values(), oldMouse]) { for (const v of o.over.values()) if (v.at !== null) ids.add(S(v.at).id); if (o.hold) ids.add(S(o.hold).id); if (o.held) ids.add(S(o.held).id); }
  X.pointedAt = [...ids];
  // (For `:hover`.)
  const over = [...mouse.over.values()].flatMap((v) => v.in.map((n) => S(n).id)), key = over.join();
  if (key !== X.hovered) { X.hovered = key; hFull('over', ...over); }
}
/** Nodes have left the page: a pointer is over nothing until it is looked for again (what it had entered around them stays entered). */
X.pointedGone = () => {
  for (const o of [...X.pointers.values(), oldMouse]) {
    for (const [d, v] of o.over) if (v.at !== null && (!connected(S(v.at)) || docState(S(v.at)) !== d)) { v.at = null; v.in = v.in.filter((n) => connected(S(n)) && docState(S(n)) === d); }
    if (o.hold && !connected(S(o.hold))) o.hold = null;
    if (o.held && !connected(S(o.held))) addTimer(() => settleCapture(o), 0, false, []);
  }
  watchPointers();
};
/** "Process pending pointer capture". `hit` = what is under the pointer (undefined = not known now). */
function settleCapture(p, hit = undefined) {
  const cross = (n) => crossTo(p, n, (type, t, extra) => sendPointer(p, `pointer${type}`, t, p.kind === 'mouse' ? extra : { button: 0, ...extra }));
  if (p.hold && (!connected(S(p.hold)) || X.lock)) p.hold = null;
  const old = p.held, quiet = { button: p.kind === 'mouse' ? -1 : 0, cancelable: false };
  if (old !== p.hold) {
    p.held = null;
    if (old) { const s = S(old), t = connected(s) ? old : p.doc && alive_(p.doc) ? p.doc.self : null; if (t) sendPointer(p, 'lostpointercapture', t, quiet); }
    // (What the listeners of the next event ask for counts from the event after it.)
    const to = p.hold;
    if (to && connected(S(to))) { if (p.kind === 'mouse') cross(to); p.held = to; sendPointer(p, 'gotpointercapture', to, quiet); }
  }
  watchPointers();
  if (hit === undefined) return p.held;
  const t = p.held ?? hit;
  cross(t);
  // (The listeners may have taken it away.)
  return t === null || connected(S(t)) ? t : null;
}
const heardOn = (target, type) => [...ancestors(target), inputView].some((n) => S(n).listeners?.some((l) => l.type === type));

/** The old events go to what is left of where the pointer event went. */
function oldTarget(path, hit) { const t = stillShown(path) ?? hit; if (!X.lock) crossTo(oldMouse, t, (type, n, extra) => sendInput(MouseEvent, `mouse${type}`, n, mouse.x, mouse.y, extra)); return t && connected(S(t)) ? t : null; }
const BUTTONS = [1, 4, 2, 8, 16];
function inputMouse(type, node, x, y, button) {
  if ((X.drag || X.mayDrag) && dragMouse(type, node, x, y, button)) return true;
  const p = mouse, lock = X.lock, dx = x - p.x, dy = y - p.y;
  let hit = node === null && type === 'leave' ? null : inputTarget(lock ? lock.s.self : node);
  if (!lock || type === 'move') { p.x = x; p.y = y; }
  if (type === 'leave') { settleCapture(p, null); if (!p.held) crossTo(oldMouse, null, (t, n, extra) => sendInput(MouseEvent, `mouse${t}`, n, x, y, extra)); return true; }
  const find = () => (lock ? hit : settleCapture(p, hit));
  let target = find(), path = target === null ? [] : ancestors(target);
  const bit = BUTTONS[button] ?? 0, move = { movementX: dx, movementY: dy };
  if (type === 'stay') { oldTarget(path, hit); return true; }
  if (type === 'move') {
    // (Only for pages brought safely.)
    if (target && heardOn(target, 'pointerrawupdate') && S(inputView).api.secure()) { sendPointer(p, 'pointerrawupdate', target, { ...move, cancelable: false }); if (!alive(hit)) hit = stillShown(path); target = find(); path = target === null ? [] : ancestors(target); }
    if (target) sendPointer(p, 'pointermove', target, move);
    // (What `mouseover` has taken out of the page leaves the move to what was around it.)
    const t = oldTarget(path, hit) ?? (path.length ? stillShown(path) : null);
    if (t && !p.quiet) sendInput(MouseEvent, 'mousemove', t, lock ? lock.x : x, lock ? lock.y : y, move);
    if (p.buttons & 1) pickText('move', t, x, y, 1);
    return true;
  }
  const at = lock ?? p;
  if (type === 'down') {
    X.byKeys = false;
    userPressed(inputView);
    const first = p.buttons === 0;
    p.buttons |= bit;
    if (target) {
      p.doc = docState(S(target));
      if (first) lightDismiss('down', S(target), p);
      // Another button while one is down is not another press of the pointer.
      if (first) p.quiet = !sendPointer(p, 'pointerdown', target, { button }); else sendPointer(p, 'pointermove', target, { button });
    }
    const t = oldTarget(path, hit), now = hNow();
    if (!t) return true;
    if (clicked.target === t && now - clicked.time < 500 && Math.abs(x - clicked.x) < 5 && Math.abs(y - clicked.y) < 5) clicked.count++; else clicked.count = 1;
    clicked.x = x; clicked.y = y;
    clicked.time = now; clicked.target = t;
    p.downs.set(button, ancestors(t));
    // (What a label is for looks pressed with it.)
    hFull('pressed', ...p.downs.get(button).filter((n) => S(n).k === ELEMENT).flatMap((n) => { const c = S(n).local === 'label' && S(n).ns === HTML ? n.control : null; return c ? [S(n).id, S(c).id] : [S(n).id]; }));
    const go = p.quiet || sendInput(MouseEvent, 'mousedown', t, at.x, at.y, { button, detail: clicked.count });
    if (!p.quiet && go && button === 0) { const field = isTextField(S(t)) && docState(S(t)).active !== S(t) ? S(t) : null, was = field?.picks; focusFrom(connected(S(t)) ? t : stillShown(p.downs.get(button)) ?? t); if (connected(S(t))) { pickLine(t, at.y); pressList(t); if ((field === null || field.picks === was) && !pressForDrag(t, at.x, at.y)) pickText('down', t, at.x, at.y, clicked.count); } }
    return go;
  }
  p.buttons &= ~bit;
  const last = p.buttons === 0, quiet = p.quiet;
  if (last) hFull('pressed');
  if (button === 0) pickText('up');
  if (target) {
    if (last) lightDismiss('up', S(target), p);
    sendPointer(p, last ? 'pointerup' : 'pointermove', target, { button });
  }
  const t = oldTarget(path, hit), kept = p.held;
  if (t && !quiet) sendInput(MouseEvent, 'mouseup', t, at.x, at.y, { button, detail: clicked.count });
  if (last) { p.quiet = false; p.hold = null; if (kept) settleCapture(p); }
  const start = p.downs.get(button);
  p.downs.delete(button);
  if (start === undefined || t === null) { if (last && kept) settleCapture(p, alive(hit)); return true; }
  // A click belongs to what had the pointer, or to the nearest element around both the press and the release.
  const end = ancestors(t), common = kept && connected(S(kept)) ? kept : end.find((n) => start.includes(n));
  const go = !common || !connected(S(common)) || userClick(common, at.x, at.y, button, p) !== false;
  if (last && kept) settleCapture(p, alive(hit));
  return go;
}
function userClick(target, x, y, button, p) {
  const as = { button, detail: clicked.count, pointerId: p.id, pointerType: p.kind };
  inputView = windowOf(S(target)) ?? win;
  const s = S(target);
  if (button === 0) {
    const e = inputEvent(PointerEvent, 'click', mouseInit(x, y, as));
    S(e).labelTarget = target;
    if (!isDisabled(s)) dispatch(s, target, e);
    if (clicked.count % 2 === 0 && connected(s)) sendInput(MouseEvent, 'dblclick', target, x, y, as);
  } else {
    if (sendInput(PointerEvent, 'auxclick', target, x, y, as) && button === 1 && connected(s)) middleClick(target);
    if (button === 2) return sendInput(PointerEvent, 'contextmenu', target, x, y, { ...as, detail: 0 });
  }
}
/** A press moves the focus to the nearest element that can have it. */
function focusFrom(target) {
  const tab = tabOf(windowOf(S(target)) ?? win);
  if (tab !== (X.focusTab ?? X.tab)) switchTab(tab);
  for (let n = target; n !== null; n = eventParentNode(n)) {
    const s = S(n);
    // (A host that hands the focus on does it for a press anywhere on it; a slot has no place of its own.)
    if (s.shadow && S(s.shadow).delegatesFocus) { const a = docState(s).active; if ((a && connected(a) && includesShadow(S(s.shadow), a)) || focusInside(s) !== null) { focusElement(s); return; } continue; }
    if (s.local === 'slot' && s.ns === HTML && /^(?:|contents|inline)$/.test(hStyle(s.id, 'display') ?? '')) continue;
    if (s.k === ELEMENT && canFocus(s)) { focusElement(s); return; }
    if (s.k === ELEMENT && s.local === 'label' && s.ns === HTML) return;
  }
  const d = docState(S(target));
  focusElement(null, d, true);
  // Tab goes on from where the press was.
  if (d.active == null && S(target).k === ELEMENT && target !== d.self.body && target !== d.self.documentElement) d.lastAt = S(target);
}

/** Can a listener on the event's way stop it? (Touch Events, "cancelability": only non-passive ones count.) */
function stoppable(target, type) {
  const s = [...ancestors(target), inputView];
  return s.some((n) => S(n).listeners?.some((l) => l.type === type && !l.passive));
}
const touches = new Map();
function inputTouch(type, node, x, y, id) {
  if (type === 'end') userPressed(inputView);
  if (type === 'start') {
    const p = newPointer(id + 2, 'touch', touches.size === 0);
    X.pointers.set(p.id, p);
    touches.set(id, { p, target: inputTarget(node), hit: null, moved: false, stopped: false, over: false, x, y });
  }
  const t = touches.get(id);
  if (!t) return false;
  const { p } = t, one = (k, v) => { const [a, b] = frameShift(docState(S(v.target))); return new Touch({ identifier: k, target: v.target, clientX: v.x - a, clientY: v.y - b, pageX: v.x - a, pageY: v.y - b, screenX: v.x, screenY: v.y }); };
  const hit = node !== null ? inputTarget(node) : t.hit;
  t.hit = hit;
  if (type === 'move' && Math.abs(x - t.x) + Math.abs(y - t.y) > 8) t.moved = true;
  if (type !== 'cancel' && type !== 'scroll') { t.x = p.x = x; t.y = p.y = y; }
  const s = S(t.target), gone = type === 'end' || type === 'cancel';
  // The page is told once that this finger scrolls now: the pointer is over, the touch events go on.
  const finish = (name, button) => {
    if (t.over) return;
    t.over = true;
    const to = settleCapture(p, alive(p.held ?? hit));
    p.buttons = 0;
    if (to) { if (name === 'up' && !t.moved) lightDismiss('up', S(to), p); sendPointer(p, `pointer${name}`, to, { button, cancelable: name === 'up' }); }
    p.hold = null;
    settleCapture(p, null);
    X.pointers.delete(p.id);
  };
  if (type === 'scroll') { finish('cancel', 0); return true; }
  if (type === 'start') {
    p.buttons = 1;
    const to = settleCapture(p, hit);
    if (to) { p.doc = docState(S(to)); p.hold = to; lightDismiss('down', S(to), p); p.quiet = !sendPointer(p, 'pointerdown', to, { button: 0 }); }
  } else if (type === 'move') { if (!t.over) { const to = settleCapture(p, alive(hit)); if (to) sendPointer(p, 'pointermove', to, {}); } } else finish(type === 'end' ? 'up' : 'cancel', 0);
  const changed = one(id, t);
  if (gone) touches.delete(id);
  inputView = windowOf(s) ?? win;
  const all = [...touches].map(([k, v]) => (v === t ? changed : one(k, v))), name = `touch${type}`;
  const cancelable = type !== 'cancel' && !(type === 'move' && t.over) && stoppable(t.target, name);
  const e = inputEvent(TouchEvent, name, { bubbles: true, cancelable, composed: true, view: inputView, ...held, touches: all, targetTouches: all.filter((a) => a.target === t.target), changedTouches: [changed] });
  if (!dispatch(s, t.target, e)) t.stopped = true;
  if (type === 'end' && !t.moved && !t.stopped && hit !== null && alive(hit)) {
    // A tap is also a click; the mouse is there for a moment.
    const path = ancestors(hit), [mx, my] = [mouse.x, mouse.y];
    mouse.x = x; mouse.y = y;
    clicked.count = 1; clicked.target = null;
    if (!p.quiet) {
      const m = oldTarget(path, hit);
      if (m) { sendInput(MouseEvent, 'mousemove', m, x, y, {}); if (sendInput(MouseEvent, 'mousedown', m, x, y, { detail: 1, buttons: 1 }) && alive(m)) focusFrom(m); if (alive(m)) sendInput(MouseEvent, 'mouseup', m, x, y, { detail: 1 }); }
    } else focusFrom(hit);
    const c = stillShown(path);
    if (c) userClick(c, x, y, 0, p);
    [mouse.x, mouse.y] = [mx, my];
  }
  return !t.stopped;
}
/** Returns true when the page engine should scroll. */
function inputWheel(node, x, y, deltaX, deltaY) {
  if (X.lock) { node = X.lock.s.self; ({ x, y } = X.lock); }
  const target = inputTarget(node), cancelable = stoppable(target, 'wheel') || stoppable(target, 'mousewheel');
  return dispatch(S(target), target, inputEvent(win.WheelEvent, 'wheel', mouseInit(x, y, { deltaX, deltaY, cancelable })));
}

const KEY_CODES = { Backspace: 8, Tab: 9, Enter: 13, Shift: 16, Control: 17, Alt: 18, Escape: 27, ' ': 32, PageUp: 33, PageDown: 34, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Delete: 46, Meta: 91 };
/** Is the key a sign (also one of two units, as an emoji)? */
const oneSign = (key) => key.length === 1 || (key.length === 2 && key.codePointAt(0) > 0xffff);
const keyCodeOf = (key) => KEY_CODES[key] ?? (key.length === 1 ? upper(key).charCodeAt(0) : 0);
const MODIFIER_KEYS = { Shift: 'shiftKey', Control: 'ctrlKey', Alt: 'altKey', Meta: 'metaKey' };
/** The Escape key gives the user the screen and the mouse back; true = the page does not hear of it. With `keyboardLock` the page gets it, unless it is held down. */
function escapeOut(type) {
  const d = X.focused?.view && !S(X.focused.view).dead ? X.focused : S(document), top = topDocument(d), full = fullElement(top) !== null;
  if (type === 'up') { X.escapeAt = undefined; const was = X.escaped; X.escaped = false; return !!was; }
  if (full && escapeKept(top)) { X.escapeAt ??= hNow(); if (hNow() - X.escapeAt < 1500) return false; }
  X.escapeAt = undefined;
  const free = freeMouse();
  return (X.escaped = (full && leaveAllFull(top)) || free);
}
function inputKey(type, key, code) {
  if (key === 'Escape' && X.drag) { endDrag(null, true); return true; }
  if (key === 'Escape' && X.openUsed && escapeOut(type)) return true;
  if (type === 'down' && !MODIFIER_KEYS[key]) X.byKeys = true;
  if (type === 'down' && key !== 'Escape') userPressed((X.focused && X.focused.view) || win);
  if (MODIFIER_KEYS[key]) held[MODIFIER_KEYS[key]] = type === 'down';
  const d = X.focused && X.focused.view ? X.focused : S(document), doc = d.self;
  const target = () => inputTarget(d.active?.self ?? doc.body ?? doc.documentElement ?? doc, true);
  const fire = (name, extra = {}) => { const t = target(), n = keyCodeOf(key); return dispatch(S(t), t, inputEvent(KeyboardEvent, name, { bubbles: true, cancelable: true, composed: true, view: inputView, key, code, keyCode: n, which: n, ...held, ...extra })); };
  if (type === 'up') {
    const t = target(), go = fire('keyup');
    const pressed = X.spaceOn; X.spaceOn = undefined;
    if (pressed) hFull('pressed');
    if (go && key === ' ' && pressed === S(t) && ['button', 'input', 'summary'].includes(S(t).local) && !isEditable(S(t))) clickElement(S(t), null);
    return go;
  }
  const first = d.active;
  if (!fire('keydown')) return false;
  const typed = oneSign(key) || key === 'Enter';
  if (held.ctrlKey || held.metaKey) { if (shortcut(d, key)) return true; } 
  if (held.altKey && !held.ctrlKey && !held.metaKey && key.length === 1) { const s = withAccessKey(d, d.id, lower(key)); if (s !== null) { accessPressed(s); return true; } }
  if ((held.ctrlKey || held.metaKey || held.altKey) && !['Backspace', 'Delete', 'ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(key)) return true;
  if (typed) { const c = key === 'Enter' ? 13 : key.codePointAt(0); if (!fire('keypress', { charCode: c, keyCode: c, which: c })) return false; }
  const t = target();
  // (Behind an open dialog nothing has the focus: the key still closes it.)
  if (key === 'Escape') { closeTop(d); return true; }
  if (key !== 'Tab' && editKey(d, key)) return true;
  if (!branded(t) || S(t).k !== ELEMENT) return true;
  // (The page has moved the focus meanwhile: what has it now was not pressed.)
  if ((key === ' ' || key === 'Enter') && d.active !== first && !isEditable(S(t))) return true;
  if (key === ' ' && ['button', 'input', 'summary'].includes(S(t).local) && S(t).ns === HTML && !isEditable(S(t))) { X.spaceOn = S(t); if (!isDisabled(S(t))) { hFull('pressed', S(t).id); } }
  keyDefault(S(t), t, key);
  return true;
}
/** The element that Alt with this key brings ("The accesskey attribute", HTML 6.7), also in shadow trees. */
function withAccessKey(d, root, key) {
  const mine = (hQuery(root, '[accesskey]', false) ?? []).map((id) => S(wrap(id))).find((s) => s.ns === HTML && accessKeyOf(s) === key && !maybeInert(s) && !isDisabled(s));
  if (mine !== undefined) return mine;
  if (X.shadowsUsed) for (const id of hQuery(root, '*', false) ?? []) { const { shadow } = S(wrap(id)), s = shadow ? withAccessKey(d, S(shadow).id, key) : null; if (s !== null) return s; }
  return null;
}
function accessPressed(s) {
  if (s.local === 'option') { const l = selectOf(s); if (l && !isDisabled(l)) chooseOption(l, s.id, hAttr(l.id, 'multiple') !== null); return; }
  if (canFocus(s)) focusElement(s, docState(s), true);
  clickElement(s, null);
}
const TEXT_TYPES = new Set(['text', 'search', 'tel', 'url', 'email', 'password', 'number']);
const PRESSED_TYPES = new Set(['button', 'submit', 'reset', 'image', 'file', 'color']);
const isEditable = (s) => s.ns === HTML && (s.local === 'textarea' || (s.local === 'input' && TEXT_TYPES.has(inputType(s)))) && !isDisabled(s) && hAttr(s.id, 'readonly') === null;
function keyDefault(s, self, key) {
  if (key === 'Escape') { closeTop(docState(s)); return; }
  // (What the mouse still holds is not `:active` any more.)
  if (key === 'Tab') { hFull('pressed'); moveFocus(held.shiftKey ? -1 : 1); return; }
  if (key === 'Enter' && s.ns === HTML) {
    if (['button', 'a', 'summary'].includes(s.local) || (s.local === 'input' && PRESSED_TYPES.has(inputType(s)))) { clickElement(s, null); return; }
    if (s.local === 'input') {
      commitChange(s);
      const f = formOf(s);
      if (!f) return;
      const button = formControls(S(f)).map(wrap).find((c) => c.type === 'submit' || c.type === 'image');
      if (button) clickElement(S(button), null); else submitForm(S(f), null, true);
      return;
    }
  }
  const arrow = key.startsWith('Arrow');
  if (s.local === 'select' && s.ns === HTML && (key === ' ' || key === 'F4' || (held.altKey && arrow))) { pressList(self); return; }
  if ((arrow || SLIDES.has(key)) && arrowKey(s, key)) return;
  if ((arrow || key === 'Home' || key === 'End') && s.ns === HTML && (s.local === 'textarea' || (s.local === 'input' && TEXT_TYPES.has(inputType(s)))) && !isDisabled(s)) { caretGoes(s, key); return; }
  if (s.local === 'select' && s.ns === HTML && key.length === 1 && key !== ' ' && !isDisabled(s)) { typeLine(s, key); return; }
  if (!isEditable(s)) return;
  const number = s.local === 'input' && inputType(s) === 'number', value = s.raw ?? self.value;
  const [a, b] = s.selection ?? [value.length, value.length];
  let next, at, kind, data = null;
  if (oneSign(key) || key === 'Enter') { data = key === 'Enter' ? null : key; kind = key === 'Enter' ? 'insertLineBreak' : 'insertText'; next = value.slice(0, a) + (data ?? '\n') + value.slice(b); at = a + (data ?? '\n').length; }
  else if (key === 'Backspace') { if (a === b && a === 0) return; const word = a === b && (held.ctrlKey || held.altKey), from = a !== b ? a : word ? a - (/(?:[^\s]+\s*|\s+)$/.exec(value.slice(0, a))?.[0].length ?? 1) : a - letters(value, a, true); kind = word ? 'deleteWordBackward' : 'deleteContentBackward'; next = value.slice(0, from) + value.slice(b); at = from; }
  else if (key === 'Delete') { if (a === b && b === value.length) return; const word = a === b && (held.ctrlKey || held.altKey), to = a !== b ? b : word ? b + (/^(?:\s*[^\s]+|\s+)/.exec(value.slice(b))?.[0].length ?? 1) : b + letters(value, b, false); kind = word ? 'deleteWordForward' : 'deleteContentForward'; next = value.slice(0, a) + value.slice(to); at = a; }
  else return;
  const max = number ? -1 : parseInt(hAttr(s.id, 'maxlength'), 10);
  // What cannot be a part of a number is not taken.
  if (number && data !== null && !/^[-+]?\d*\.?\d*(?:[eE][-+]?\d*)?$/.test(next)) return;
  if (data !== null && max >= 0 && next.length > max) return;
  if (!dispatch(s, self, inputEvent(InputEvent, 'beforeinput', { bubbles: true, cancelable: true, composed: true, inputType: kind, data }))) return;
  if (kind.startsWith('insert') && !tellText(s, data ?? '\n')) return;
  if (s.typedFrom === undefined) s.typedFrom = value;
  keepPast(s, kind, data);
  if (s.local === 'input') { s.value = sanitize(s, next); s.raw = s.value === next ? undefined : next; if (number) { if (s.value === '' && /^-?\d+\.$/.test(next)) s.value = next.slice(0, -1); s.badInput = next !== '' && s.value === ''; } } else s.value = next;
  s.typed = true; s.selection = [at, at]; keptPast(s); showField(s); fieldMoved(s);
  dispatch(s, self, inputEvent(InputEvent, 'input', { bubbles: true, composed: true, inputType: kind, data }));
}
/** `change` comes once, when the user leaves the field. */
function commitChange(s) {
  if (s.typedFrom === undefined) return;
  const from = s.typedFrom;
  s.typedFrom = undefined; s.used = true;
  if (from !== s.self.value) dispatch(s, s.self, inputEvent(Event, 'change', { bubbles: true }));
}
/** "Sequential focus navigation": what Tab goes through in one scope (a document, a shadow tree, what a slot shows). */
function focusOrder(ids, at, top = null) {
  const items = [];
  const look = (id) => {
    if (hKind(id) !== ELEMENT) return;
    if (hAttr(id, 'inert') !== null || hidden(S(wrap(id)))) return;
    const s = S(wrap(id));
    // An open popover comes right after what has opened it, wherever it is written.
    const by = s.pop?.source ? S(s.pop.source) : null;
    if (by !== null && s !== top && !maybeInert(by) && connected(by) && docState(by) === docState(s) && !includesShadow(s, by)) return;
    const opened = X.openUsed ? openedBy(s) : null, below = opened ? () => focusOrder([opened.id], at, opened) : null;
    const t = parseInt(hAttr(id, 'tabindex'), 10), shadow = s.shadow ? S(s.shadow) : null;
    // Where the focus is now always counts, as the place to go on from.
    if (t < 0 && at) { if (at === s) items.push([Infinity, [s], null]); else if (shadow && includesShadow(shadow, at)) { items.push([Infinity, [at], null]); return; } }
    const slot = s.local === 'slot' && s.ns === HTML && X.shadowsUsed && rootState(s).host;
    if (shadow) { if (!(t < 0)) items.push([t > 0 ? t : Infinity, (Number.isNaN(t) && !focusable(s)) || shadow.delegatesFocus ? [] : [s], () => [...(below?.() ?? []), ...focusOrder(hChildren(shadow.id), at)]]); return; }
    if (slot) {
      const shown = slotNodes(s).map((n) => S(n).id);
      if (!(t < 0)) items.push([t > 0 ? t : Infinity, [], () => focusOrder(shown.length ? shown : hChildren(id), at)]);
      return;
    }
    if (s !== at && s.local === 'input' && s.ns === HTML && inputType(s) === 'radio' && !isDisabled(s) && !radioStop(s)) return;
    if (t >= 0 ? !isDisabled(s) : Number.isNaN(t) && canFocus(s)) items.push([t > 0 ? t : Infinity, [s], below]);
    for (const c of hChildren(id)) look(c);
  };
  ids.forEach(look);
  items.sort((a, b) => (a[0] === b[0] ? 0 : a[0] - b[0]));
  return items.flatMap(([, own, inside]) => (inside ? own.concat(inside()) : own));
}
/** The open popover that `s` has opened. */
const openedBy = (s) => docState(s).topLayer?.find((x) => x.pop?.source === s.self && !includesShadow(x, s)) ?? null;
/** Closed popovers and dialogs are not shown. */
const hidden = (s) => s.ns === HTML && ((popoverType(s) !== null && !s.pop && !(s.local === 'dialog' && hAttr(s.id, 'open') !== null)) || (s.local === 'dialog' && hAttr(s.id, 'open') === null && !s.pop));
function moveFocus(step) {
  let d = focusedDoc(), from = d.active, after = !d.active && d.lastAt && connected(d.lastAt) ? d.lastAt : null;
  // (Through the frames: into the ones on the way, out of one at its end.)
  for (let hops = 0; hops < 100; hops++) {
    const modal = d.topLayer?.findLast((x) => x.modal), list = focusOrder(modal ? [modal.id] : hChildren(d.id), from);
    let i;
    if (from && !list.includes(from)) after = from;
    // What had the focus cannot have it now: on from where it was.
    if (after) { const k = list.findIndex((x) => hOrder(after.id, x.id) === -1); i = step > 0 ? (k < 0 ? list.length : k) : (k < 0 ? list.length : k) - 1; } else { i = from ? list.indexOf(from) : -1; i = i < 0 ? (step > 0 ? 0 : list.length - 1) : i + step; }
    from = after = null;
    const to = list[i];
    if (to === undefined) {
      const f = frameOf(d);
      if (f && f.k === ELEMENT) { d = docState(f); from = f; continue; }
      if (list.length === 0 || hops > 50) return;
      // At the end of the page: from its other end again.
      hops = Math.max(hops, 50);
      const first = step > 0 ? list[0] : list[list.length - 1];
      if (!(first.frame && !S(first.frame).dead)) { focusElement(first); return; }
      d = S(S(first.frame).api.document);
      continue;
    }
    if (to.frame && !S(to.frame).dead) {
      const inner = S(S(to.frame).api.document);
      if (focusOrder(hChildren(inner.id), null).length > 0) { d = inner; continue; }
    }
    focusElement(to);
    return;
  }
}

const userPressed = (w) => { S(w).pressed = true; X.pressedAt = hNow(); X.pressedIn = w; X.everByUser = true; X.presses = (X.presses ?? 0) + 1; for (const x of X.windows) if (S(x).closers && !S(x).dead && topOf(x) === topOf(w)) S(x).api.closersPressed(); };
/** What the page does now comes from the user. */
const byUser = (f) => (...a) => { X.byUser = X.everByUser = true; try { return f(...a); } finally { X.byUser = false; } };
/** The page is told of it now: from here on counts how long it needs. */
const timed = (f) => (...a) => { const was = X.input; X.input = { at: hNow(), shown: undefined }; try { return f(...a); } finally { X.input = was; } };
if (!frame) {
  hOn('mouse', byUser(timed((type, node, x, y, button) => inputMouse(type, wrap(node), x, y, button))));
  hOn('touch', byUser(timed((type, node, x, y, id) => inputTouch(type, wrap(node), x, y, id))));
  hOn('wheel', (node, x, y, dx, dy) => inputWheel(wrap(node), x, y, dx, dy));
  hOn('key', byUser(timed((type, key, code) => { const taken = type === 'down' && keyTaken(key); return inputKey(type, key, code) !== false && !taken; })));
  hOn('mouseBy', byUser((dx, dy) => { if (X.lock) inputMouse('move', null, mouse.x + dx, mouse.y + dy, 0); }));
  hOn('giveBack', (what) => { if (what === 'mouse') freeMouse(); else { const d = S(document); for (const x of [d, ...X.tabs.filter((t) => t.frame && !S(t.frame).dead).map((t) => S(S(t.frame).api.document))]) if (alive_(x)) leaveAllFull(x); } });
  // Only for our test runner: the same input, asked for by a test page.
  // (What is inside a frame is under the pointer, not the frame.)
  const under = (f) => (type, node, ...a) => { for (let s; node && branded(node) && (s = S(node)).frame && !s.tab && !s.api && !S(s.frame).dead; ) { const d = S(s.frame).api.document; node = d.body ?? d.documentElement ?? d; } return f(type, node, ...a); };
  hOn('testInput', () => { X.testInput = { mouse: timed(under(inputMouse)), touch: timed(under(inputTouch)), wheel: inputWheel, files: (el, list) => filesChosen(S(el), list), key: timed((...a) => { const t = tabOf(caller() ?? win); if (t && t !== (X.focusTab ?? X.tab)) switchTab(t); return inputKey(...a); }) }; oDefine(win, '__intrare', { value: X.testInput }); });
}
if (frame && !frame.worker && X.testInput) {
  oDefine(win, '__intrare', { value: X.testInput });
}
