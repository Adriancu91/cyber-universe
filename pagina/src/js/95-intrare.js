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
      radiusX: n('radiusX'), radiusY: n('radiusY'), rotationAngle: n('rotationAngle'), force: n('force'),
    });
  }
}
for (const k of ['identifier', 'target', 'clientX', 'clientY', 'screenX', 'screenY', 'pageX', 'pageY', 'radiusX', 'radiusY', 'rotationAngle', 'force']) {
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
const TouchEvent = eventClass('TouchEvent', UIEvent, [['touches', 'touches', null], ['targetTouches', 'touches', null], ['changedTouches', 'touches', null], ...MODIFIERS]);
for (const k of ['touches', 'targetTouches', 'changedTouches']) {
  oDefine(TouchEvent.prototype, k, { ...oGetDesc({ get [k]() { const s = S(this); return (s[k] ??= CONVERT.touches([])); } }, k), enumerable: true, configurable: true });
}
EVENT_INTERFACES.touchevent = TouchEvent;
handlerAccessors(win, ['touchstart', 'touchend', 'touchmove', 'touchcancel']);

const pointer = { over: null, x: 0, y: 0, down: new Map(), buttons: 0, clicks: 0, clickTime: 0, clickTarget: null, mods: {} };
const alive = (t) => (t !== null && connected(S(t)) ? t : null);
/** Something always gets the event: the element under the pointer, or the root. */
const inputTarget = (t) => { let n = t ?? document.documentElement ?? document; while (S(n).k === ELEMENT && maybeInert(S(n)) && hParent(S(n).id) !== null) n = eventParentNode(n); inputView = windowOf(S(n)) ?? win; return n; };
let inputView = win;
/** Events are made in the realm of the window that gets them. */
const inputEvent = (C, type, init) => (inputView === win ? makeEvent(C, type, init) : S(inputView).api.event(C.name, type, init));
const ancestors = (t) => { const out = []; for (let n = t; n !== null; n = eventParentNode(n)) out.push(n); return out; };
function eventParentNode(n) { const s = S(n); if (s.host) return s.host; const slot = assignedSlot(s); return slot ?? wrap(hParent(s.id)); }

function mouseInit(x, y, extra) {
  return { bubbles: true, cancelable: true, composed: true, view: inputView, clientX: x, clientY: y, screenX: x, screenY: y, buttons: pointer.buttons, ...pointer.mods, ...extra };
}
/** A pointer event, then the mouse event that goes with it. Returns false when one of them was canceled. */
function mousePair(target, type, init, kind = 'mouse') {
  const s = S(target), p = inputEvent(PointerEvent, `pointer${type}`, { ...init, pointerId: 1, pointerType: kind, isPrimary: true, pressure: pointer.buttons ? 0.5 : 0 });
  if ((type === 'down' || type === 'up') && s.id !== undefined) lightDismiss(type, s);
  const a = dispatch(s, target, p);
  return dispatch(s, target, inputEvent(MouseEvent, `mouse${type}`, init)) && a;
}
function mouseOver(target, x, y) {
  const old = alive(pointer.over);
  pointer.over = target;
  if (old === target) return;
  const from = old ? ancestors(old) : [], to = target ? ancestors(target) : [];
  const single = { bubbles: false, cancelable: false };
  if (old) {
    mousePair(old, 'out', mouseInit(x, y, { relatedTarget: target }));
    for (const n of from) if (!to.includes(n) && S(n).k === ELEMENT) mousePair(n, 'leave', mouseInit(x, y, { relatedTarget: target, ...single }));
  }
  if (target) {
    mousePair(target, 'over', mouseInit(x, y, { relatedTarget: old }));
    for (const n of to.reverse()) if (!from.includes(n) && S(n).k === ELEMENT) mousePair(n, 'enter', mouseInit(x, y, { relatedTarget: old, ...single }));
  }
}
function inputMouse(type, node, x, y, button) {
  const target = inputTarget(node);
  if (type === 'move') {
    const init = { movementX: x - pointer.x, movementY: y - pointer.y };
    pointer.x = x; pointer.y = y;
    mouseOver(target, x, y);
    if (alive(target)) mousePair(target, 'move', mouseInit(x, y, init));
    return true;
  }
  if (pointer.over !== target) mouseOver(target, x, y);
  const bit = [1, 4, 2, 8, 16][button] ?? 0;
  if (type === 'down') {
    userPressed(inputView);
    pointer.buttons |= bit;
    const now = hNow();
    if (pointer.clickTarget === target && now - pointer.clickTime < 500) pointer.clicks++; else pointer.clicks = 1;
    pointer.clickTime = now; pointer.clickTarget = target;
    pointer.down.set(button, target);
    if (mousePair(target, 'down', mouseInit(x, y, { button, detail: pointer.clicks })) && button === 0) focusFrom(target);
    return true;
  }
  pointer.buttons &= ~bit;
  mousePair(target, 'up', mouseInit(x, y, { button, detail: pointer.clicks }));
  const start = pointer.down.get(button) ?? null;
  pointer.down.delete(button);
  if (start === null || !alive(start) || !alive(target)) return true;
  // A click belongs to the nearest common ancestor of the press and of the release.
  const path = ancestors(start), common = ancestors(target).find((n) => path.includes(n));
  if (common) userClick(common, x, y, button);
  return true;
}
function userClick(target, x, y, button, kind = 'mouse') {
  const s = S(target), init = mouseInit(x, y, { button, detail: pointer.clicks, pointerId: 1, pointerType: kind });
  if (button === 0) {
    const e = inputEvent(PointerEvent, 'click', init);
    S(e).labelTarget = target;
    if (!isDisabled(s)) dispatch(s, target, e);
    if (pointer.clicks % 2 === 0) dispatch(s, target, inputEvent(MouseEvent, 'dblclick', init));
  } else {
    dispatch(s, target, inputEvent(PointerEvent, 'auxclick', init));
    if (button === 2) dispatch(s, target, inputEvent(PointerEvent, 'contextmenu', init));
  }
}
/** A press moves the focus to the nearest element that can have it. */
function focusFrom(target) {
  for (let n = target; n !== null; n = eventParentNode(n)) {
    const s = S(n);
    // (A host that hands the focus on does it for a press anywhere on it; a slot has no place of its own.)
    if (s.shadow && S(s.shadow).delegatesFocus) { const a = docState(s).active; if ((a && connected(a) && includesShadow(S(s.shadow), a)) || focusInside(s) !== null) { focusElement(s); return; } continue; }
    if (s.local === 'slot' && s.ns === HTML && /^(?:|contents|inline)$/.test(hStyle(s.id, 'display') ?? '')) continue;
    if (s.k === ELEMENT && (focusable(s) || hAttr(s.id, 'tabindex') !== null || hAttr(s.id, 'contenteditable') !== null)) { focusElement(s); return; }
    if (s.k === ELEMENT && s.local === 'label' && s.ns === HTML) return;
  }
  focusElement(null, docState(S(target)));
}

/** Can a listener on the event's way stop it? (Touch Events, "cancelability": only non-passive ones count.) */
function stoppable(target, type) {
  const s = [...ancestors(target), inputView];
  return s.some((n) => S(n).listeners?.some((l) => l.type === type && !l.passive));
}
const touches = new Map();
function inputTouch(type, node, x, y, id) {
  if (type === 'end') userPressed(inputView);
  if (type === 'start') touches.set(id, { target: inputTarget(node), moved: false, stopped: false, x, y });
  const t = touches.get(id);
  if (!t) return false;
  const one = (k, v) => new Touch({ identifier: k, target: v.target, clientX: v.x, clientY: v.y, pageX: v.x, pageY: v.y, screenX: v.x, screenY: v.y });
  if (type === 'move' && Math.abs(x - t.x) + Math.abs(y - t.y) > 8) t.moved = true;
  t.x = x; t.y = y;
  const changed = one(id, t), gone = type === 'end' || type === 'cancel';
  if (gone) touches.delete(id);
  const all = [...touches].map(([k, v]) => (v === t ? changed : one(k, v))), name = `touch${type}`, s = S(t.target);
  const cancelable = type !== 'cancel' && stoppable(t.target, name);
  const base = mouseInit(x, y, { pointerId: id + 2, pointerType: 'touch', isPrimary: touches.size <= 1, cancelable: type !== 'cancel' });
  if (type === 'start' || (type === 'end' && !t.moved)) { if (alive(t.target)) lightDismiss(type === 'start' ? 'down' : 'up', s); }
  if (alive(t.target)) dispatch(s, t.target, inputEvent(PointerEvent, { start: 'pointerdown', move: 'pointermove', end: 'pointerup', cancel: 'pointercancel' }[type], base));
  const e = inputEvent(TouchEvent, name, { bubbles: true, cancelable, composed: true, view: inputView, ...pointer.mods, touches: all, targetTouches: all.filter((a) => a.target === t.target), changedTouches: [changed] });
  if (!dispatch(s, t.target, e)) t.stopped = true;
  if (type === 'end' && !t.moved && !t.stopped && alive(t.target)) {
    // A tap is also a click.
    pointer.clicks = 1;
    for (const k of ['move', 'down', 'up']) dispatch(s, t.target, inputEvent(MouseEvent, `mouse${k}`, mouseInit(x, y, { detail: k === 'move' ? 0 : 1 }))) && k === 'down' && focusFrom(t.target);
    if (alive(t.target)) userClick(t.target, x, y, 0, 'touch');
  }
  return !t.stopped;
}
/** Returns true when the page engine should scroll. */
function inputWheel(node, x, y, deltaX, deltaY) {
  const target = inputTarget(node), cancelable = stoppable(target, 'wheel') || stoppable(target, 'mousewheel');
  return dispatch(S(target), target, inputEvent(win.WheelEvent, 'wheel', mouseInit(x, y, { deltaX, deltaY, cancelable })));
}

const KEY_CODES = { Backspace: 8, Tab: 9, Enter: 13, Shift: 16, Control: 17, Alt: 18, Escape: 27, ' ': 32, PageUp: 33, PageDown: 34, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Delete: 46, Meta: 91 };
const keyCodeOf = (key) => KEY_CODES[key] ?? (key.length === 1 ? upper(key).charCodeAt(0) : 0);
const MODIFIER_KEYS = { Shift: 'shiftKey', Control: 'ctrlKey', Alt: 'altKey', Meta: 'metaKey' };
function inputKey(type, key, code) {
  if (type === 'down' && key !== 'Escape') userPressed((X.focused && X.focused.view) || win);
  if (MODIFIER_KEYS[key]) pointer.mods[MODIFIER_KEYS[key]] = type === 'down';
  const d = X.focused && X.focused.view ? X.focused : S(document), doc = d.self;
  const target = () => inputTarget(d.active?.self ?? doc.body ?? doc.documentElement ?? doc);
  const fire = (name, extra = {}) => { const t = target(), n = keyCodeOf(key); return dispatch(S(t), t, inputEvent(KeyboardEvent, name, { bubbles: true, cancelable: true, composed: true, view: inputView, key, code, keyCode: n, which: n, ...pointer.mods, ...extra })); };
  if (type === 'up') {
    const t = target(), go = fire('keyup');
    if (go && key === ' ' && ['button', 'input', 'summary'].includes(S(t).local) && !isEditable(S(t))) clickElement(S(t));
    return go;
  }
  if (!fire('keydown')) return false;
  const typed = key.length === 1 || key === 'Enter';
  if (pointer.mods.ctrlKey || pointer.mods.metaKey || pointer.mods.altKey) return true;
  if (typed) { const c = key === 'Enter' ? 13 : key.codePointAt(0); if (!fire('keypress', { charCode: c, keyCode: c, which: c })) return false; }
  const t = target();
  // (Behind an open dialog nothing has the focus: the key still closes it.)
  if (key === 'Escape') { closeTop(d); return true; }
  if (!branded(t) || S(t).k !== ELEMENT) return true;
  keyDefault(S(t), t, key);
  return true;
}
const TEXT_TYPES = new Set(['text', 'search', 'tel', 'url', 'email', 'password', 'number']);
const isEditable = (s) => s.ns === HTML && (s.local === 'textarea' || (s.local === 'input' && TEXT_TYPES.has(inputType(s)))) && !isDisabled(s) && hAttr(s.id, 'readonly') === null;
function keyDefault(s, self, key) {
  if (key === 'Escape') { closeTop(docState(s)); return; }
  if (key === 'Tab') { moveFocus(pointer.mods.shiftKey ? -1 : 1); return; }
  if (key === 'Enter' && s.ns === HTML) {
    if (['button', 'a', 'summary'].includes(s.local)) { clickElement(s); return; }
    if (s.local === 'input') {
      commitChange(s);
      const f = formOf(s);
      if (!f) return;
      const button = formControls(S(f)).map(wrap).find((c) => c.type === 'submit' || c.type === 'image');
      if (button) clickElement(S(button)); else submitForm(S(f), null, true);
      return;
    }
  }
  if (!isEditable(s)) return;
  const value = self.value, [a, b] = s.selection ?? [value.length, value.length];
  let next, at, kind, data = null;
  if (key.length === 1 || key === 'Enter') { data = key === 'Enter' ? null : key; kind = key === 'Enter' ? 'insertLineBreak' : 'insertText'; next = value.slice(0, a) + (data ?? '\n') + value.slice(b); at = a + 1; }
  else if (key === 'Backspace') { if (a === b && a === 0) return; const from = a === b ? a - 1 : a; kind = 'deleteContentBackward'; next = value.slice(0, from) + value.slice(b); at = from; }
  else if (key === 'Delete') { if (a === b && b === value.length) return; kind = 'deleteContentForward'; next = value.slice(0, a) + value.slice(a === b ? b + 1 : b); at = a; }
  else if (key === 'ArrowLeft' || key === 'ArrowRight' || key === 'Home' || key === 'End') {
    const to = { ArrowLeft: Math.max(0, a - 1), ArrowRight: Math.min(value.length, b + 1), Home: 0, End: value.length }[key];
    s.selection = [to, to]; return;
  } else return;
  const max = parseInt(hAttr(s.id, 'maxlength'), 10);
  if (data !== null && max >= 0 && next.length > max) return;
  if (!dispatch(s, self, inputEvent(InputEvent, 'beforeinput', { bubbles: true, cancelable: true, composed: true, inputType: kind, data }))) return;
  if (s.typedFrom === undefined) s.typedFrom = value;
  s.value = next; s.typed = true; s.selection = [at, at]; showField(s);
  dispatch(s, self, inputEvent(InputEvent, 'input', { bubbles: true, composed: true, inputType: kind, data }));
}
/** `change` comes once, when the user leaves the field. */
function commitChange(s) {
  if (s.typedFrom === undefined) return;
  const from = s.typedFrom;
  s.typedFrom = undefined;
  if (from !== s.self.value) dispatch(s, s.self, inputEvent(Event, 'change', { bubbles: true }));
}
/** "Sequential focus navigation": what Tab goes through in one scope (a document, a shadow tree, what a slot shows). */
function focusOrder(ids, at) {
  const items = [];
  const look = (id) => {
    if (hKind(id) !== ELEMENT) return;
    if (hAttr(id, 'inert') !== null || hidden(S(wrap(id)))) return;
    const s = S(wrap(id)), t = parseInt(hAttr(id, 'tabindex'), 10), shadow = s.shadow ? S(s.shadow) : null;
    // Where the focus is now always counts, as the place to go on from.
    if (t < 0 && at) { if (at === s) items.push([Infinity, [s], null]); else if (shadow && includesShadow(shadow, at)) { items.push([Infinity, [at], null]); return; } }
    const slot = s.local === 'slot' && s.ns === HTML && X.shadowsUsed && rootState(s).host;
    if (shadow) { if (!(t < 0)) items.push([t > 0 ? t : Infinity, (Number.isNaN(t) && !focusable(s)) || shadow.delegatesFocus ? [] : [s], () => focusOrder(hChildren(shadow.id), at)]); return; }
    if (slot) {
      const shown = slotNodes(s).map((n) => S(n).id);
      if (!(t < 0)) items.push([t > 0 ? t : Infinity, [], () => focusOrder(shown.length ? shown : hChildren(id), at)]);
      return;
    }
    if (t >= 0 || (Number.isNaN(t) && focusable(s))) items.push([t > 0 ? t : Infinity, [s], null]);
    for (const c of hChildren(id)) look(c);
  };
  ids.forEach(look);
  items.sort((a, b) => (a[0] === b[0] ? 0 : a[0] - b[0]));
  return items.flatMap(([, own, inside]) => (inside ? own.concat(inside()) : own));
}
/** Closed popovers and dialogs are not shown. */
const hidden = (s) => s.ns === HTML && ((popoverType(s) !== null && !s.pop && !(s.local === 'dialog' && hAttr(s.id, 'open') !== null)) || (s.local === 'dialog' && hAttr(s.id, 'open') === null && !s.pop));
function moveFocus(step) {
  const doc = X.focused ?? S(document), modal = doc.topLayer?.findLast((x) => x.modal), list = focusOrder(modal ? [modal.id] : hChildren(doc.id), doc.active);
  if (list.length === 0) return;
  const i = list.indexOf((X.focused ?? S(document)).active);
  focusElement(list[i < 0 ? (step > 0 ? 0 : list.length - 1) : (i + step + list.length) % list.length]);
}

const userPressed = (w) => { X.pressedAt = hNow(); X.pressedIn = w; X.everByUser = true; };
/** What the page does now comes from the user. */
const byUser = (f) => (...a) => { X.byUser = X.everByUser = true; try { return f(...a); } finally { X.byUser = false; } };
if (!frame) {
  hOn('mouse', byUser((type, node, x, y, button) => inputMouse(type, wrap(node), x, y, button)));
  hOn('touch', byUser((type, node, x, y, id) => inputTouch(type, wrap(node), x, y, id)));
  hOn('wheel', (node, x, y, dx, dy) => inputWheel(wrap(node), x, y, dx, dy));
  hOn('key', byUser(inputKey));
  // Only for our test runner: the same input, asked for by a test page.
  hOn('testInput', () => { X.testInput = { mouse: inputMouse, touch: inputTouch, wheel: inputWheel, key: inputKey }; oDefine(win, '__intrare', { value: X.testInput }); });
}
if (frame && !frame.worker && X.testInput) {
  oDefine(win, '__intrare', { value: X.testInput });
}
