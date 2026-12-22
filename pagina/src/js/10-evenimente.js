// (The time origin of the page: before everything else.)
/** When the page began, for `performance.now()` (89-timpi.js may put it earlier). */
let startTime = hNow();
// Events (DOM Standard, section 2), AbortController (section 3), event handler attributes (HTML 8.1.8).

const NONE = 0, CAPTURING_PHASE = 1, AT_TARGET = 2, BUBBLING_PHASE = 3;
let trustedEvent = false;

/** The state every event starts with; a new one is a copy of it, with the members of its class. */
const EVENT_STATE = {
  type: '', time: 0, trusted: false, target: null, current: null, phase: NONE, bubbles: false, cancelable: false, composed: false, stop: false, stopNow: false, canceled: false,
  passive: false, initialized: true, dispatching: false, path: [], plain: false, touch: null,
};
/** What a class of events adds: its starting state, its members in order, how each one is converted. */
const eventSpec = { state: EVENT_STATE, keys: [], convert: { __proto__: null, bubbles: (v) => !!v, cancelable: (v) => !!v, composed: (v) => !!v }, trustMark: {}, proto: null };
/** The whole constructor of every event class; `target` = new.target. */
function buildEvent(spec, target, type, init) {
  const t = `${type}`;
  const s = { ...spec.state };
  s.type = t;
  s.time = performanceNow();
  if (trustedEvent) {
    // Made by the bridge: `init` holds only what differs.
    s.trusted = true;
    const { convert } = spec;
    for (const k in init) { const v = init[k], f = convert[k]; if (v !== undefined && f !== undefined) s[k] = f(v); }
  } else if (init !== undefined && init !== null) {
    const d = dict(init), { keys, convert } = spec;
    if (d.bubbles) s.bubbles = true;
    if (d.cancelable) s.cancelable = true;
    if (d.composed) s.composed = true;
    for (let i = 0; i < keys.length; i++) { const k = keys[i], v = d[k]; if (v !== undefined) s[k] = convert[k](v); }
  }
  if (spec.needs !== undefined && s[spec.needs] === undefined) throw new TypeError(`The event needs '${spec.needs}'`);
  if (spec.after !== undefined && !trustedEvent) spec.after(s, init ?? {});
  const p = target.prototype;
  const e = oCreate((typeof p === 'object' && p !== null) || typeof p === 'function' ? p : spec.proto);
  newRealm.mix(e, eventSpec.trustMark);
  return brand(e, s);
}
class Event {
  constructor(type, init = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    return buildEvent(eventSpec, new.target, type, init);
  }
  get type() { return S(this).type; }
  get target() { return seenAs(S(this).target); }
  get srcElement() { return seenAs(S(this).target); }
  get currentTarget() { return seenAs(S(this).current); }
  composedPath() {
    const s = S(this), out = [];
    const { path, current } = s;
    if (path.length === 0) return out;
    if (s.plain) return path.map((x) => (typeof x === 'number' ? wrap(x) : seenAs(x)));
    out.push(current);
    let ci = 0, hidden = 0;
    for (let i = path.length - 1; i >= 0; i--) {
      if (path[i].rootOfClosed) hidden++;
      if (path[i].target === current) { ci = i; break; }
      if (path[i].slotInClosed) hidden--;
    }
    let level = hidden, max = hidden;
    for (let i = ci - 1; i >= 0; i--) {
      if (path[i].rootOfClosed) level++;
      if (level <= max) out.unshift(path[i].target);
      if (path[i].slotInClosed) { level--; if (level < max) max = level; }
    }
    level = hidden; max = hidden;
    for (let i = ci + 1; i < path.length; i++) {
      if (path[i].slotInClosed) level++;
      if (level <= max) out.push(path[i].target);
      if (path[i].rootOfClosed) { level--; if (level < max) max = level; }
    }
    return out.map(seenAs);
  }
  get eventPhase() { return S(this).phase; }
  stopPropagation() { S(this).stop = true; }
  get cancelBubble() { return S(this).stop; }
  set cancelBubble(v) { if (v) S(this).stop = true; }
  stopImmediatePropagation() { const s = S(this); s.stop = true; s.stopNow = true; }
  get bubbles() { return S(this).bubbles; }
  get cancelable() { return S(this).cancelable; }
  get returnValue() { return !S(this).canceled; }
  set returnValue(v) { if (!v) setCanceled(S(this)); }
  preventDefault() { setCanceled(S(this)); }
  get defaultPrevented() { return S(this).canceled; }
  get composed() { return S(this).composed; }
  get timeStamp() { return S(this).time; }
  initEvent(type, bubbles = false, cancelable = false) { if (arguments.length < 1) few(1, arguments.length); initEvent(S(this), type, bubbles, cancelable); }
}
oDefine(eventSpec.trustMark, 'isTrusted', { get: oGetDesc({ get isTrusted() { return S(this).trusted; } }, 'isTrusted').get, enumerable: true });
eventSpec.proto = Event.prototype;
const eventSpecs = new Map([[Event, eventSpec]]);
idl(Event, { constants: { NONE, CAPTURING_PHASE, AT_TARGET, BUBBLING_PHASE } });

function setCanceled(s) { if (s.cancelable && !s.passive) s.canceled = true; }
function initEvent(s, type, bubbles, cancelable) {
  const t = str(type);
  if (s.dispatching) return false;
  s.initialized = true; s.stop = false; s.stopNow = false; s.canceled = false; s.trusted = false; s.target = null;
  s.type = t; s.bubbles = !!bubbles; s.cancelable = !!cancelable;
  return true;
}
/** An event made by the browser itself. */
function makeEvent(C, type, init) {
  trustedEvent = true;
  try { return new C(type, init); } finally { trustedEvent = false; }
}

/** Event classes that only add read-only members: [name, type of value, default]. */
const CONVERT = {
  pointers: (v) => Array.from(v, (e) => { if (!branded(e) || S(e).pointerId === undefined) throw new TypeError('not a PointerEvent'); return e; }),
  any: (v) => v, bool: (v) => !!v, str, double: (v) => { const n = +v; if (!Number.isFinite(n)) throw new TypeError('The value is not finite'); return n; },
  long: (v) => v | 0, ulong: (v) => v >>> 0, ushort: (v) => (v >>> 0) & 0xffff, short: (v) => (v << 16) >> 16,
  target: (v) => { if (v === null || v === undefined) return null; if (!branded(v) || !('listeners' in S(v))) throw new TypeError('not an EventTarget'); return v; },
  window: (v) => { if (v === null || v === undefined) return null; if (!branded(v) || !S(v).api) throw new TypeError('not a Window'); return v; },
  element: (v) => { if (v === null || v === undefined) return null; if (!branded(v) || S(v).k !== ELEMENT) throw new TypeError('not an Element'); return v; },
  disposition: (v) => { const t = str(v); if (t !== 'enforce' && t !== 'report') throw new TypeError(`'${t}' is not a disposition`); return t; },
  strOrNull, usv: (v) => usv(v), targets: (v) => Array.from(v ?? []), ports: (v) => { if (v === null) throw new TypeError('not a list'); return Object.freeze(Array.from(v)); },
};
function eventClass(name, Parent, members, extra = {}, options = {}) {
  const from = eventSpecs.get(Parent), spec = { state: { ...from.state }, keys: from.keys.concat(members.map((m) => m[0])), convert: { __proto__: null, ...from.convert }, proto: null };
  for (const [key, conv, def] of members) { spec.state[key] = def; spec.convert[key] = CONVERT[conv]; }
  const C = { [name]: class extends Parent {
    constructor(type, init = undefined) {
      if (spec.closed && !trustedEvent) illegal();
      if (arguments.length < 1) few(1, arguments.length);
      if (spec.required !== undefined && !trustedEvent) { if (arguments.length < 2) few(2, arguments.length); const d = dict(init); for (const k of spec.required) if (d[k] === undefined) throw new TypeError(`'${k}' is missing`); }
      return buildEvent(spec, new.target, type, init);
    }
  } }[name];
  spec.proto = C.prototype;
  spec.required = options.required;
  if (options.required) oDefine(C, 'length', { value: 2, configurable: true });
  // (No constructor for scripts: only `createEvent` makes them.)
  if (options.closed) { spec.closed = true; oDefine(C, 'length', { value: 0, configurable: true }); }
  // (Read from the dictionary, but with no property of their own.)
  for (const [key, conv] of options.quiet ?? []) { spec.keys.push(key); spec.convert[key] = CONVERT[conv]; }
  eventSpecs.set(C, spec);
  for (const [key] of members) {
    oDefine(C.prototype, key, { ...oGetDesc(key === 'view' ? { get view() { return seenAs(S(this).view); } } : { get [key]() { return S(this)[key]; } }, key), enumerable: true, configurable: true });
  }
  for (const key of rOwnKeys(extra)) oDefine(C.prototype, key, { ...oGetDesc(extra, key), enumerable: true });
  return idl(C, { name, ...options });
}

const CustomEvent = eventClass('CustomEvent', Event, [['detail', 'any', null]], {
  initCustomEvent(type, bubbles = false, cancelable = false, detail = null) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if (initEvent(s, type, bubbles, cancelable)) s.detail = detail;
  },
});
const ErrorEvent = eventClass('ErrorEvent', Event, [['message', 'str', ''], ['filename', 'str', ''], ['lineno', 'ulong', 0], ['colno', 'ulong', 0], ['error', 'any', undefined]]);
const UIEvent = eventClass('UIEvent', Event, [['view', 'window', null], ['detail', 'long', 0], ['which', 'ulong', 0]], {
  initUIEvent(type, bubbles = false, cancelable = false, view = null, detail = 0) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), v = CONVERT.window(view);
    if (initEvent(s, type, bubbles, cancelable)) { s.view = v; s.detail = detail | 0; }
  },
});
/** `which`: the key, or the button (1, 2, 3); for what the mouse only passes over, the button that is held. Many libraries go by it. */
oDefine(UIEvent.prototype, 'which', { ...oGetDesc({ get which() {
  const s = S(this);
  if (s.which || s.button === undefined) return s.which;
  // (A pointer says the button that has changed, -1 = none.)
  return s.trusted && !PRESSES.has(s.type) && s.pointerId === undefined ? (s.buttons & 1 ? 1 : s.buttons & 4 ? 2 : s.buttons & 2 ? 3 : 0) : s.button + 1;
} }, 'which'), enumerable: true, configurable: true });
const PRESSES = new Set(['mousedown', 'mouseup', 'click', 'dblclick', 'auxclick', 'contextmenu', 'pointerdown', 'pointerup']);
const MODIFIERS = [['ctrlKey', 'bool', false], ['shiftKey', 'bool', false], ['altKey', 'bool', false], ['metaKey', 'bool', false]];
const EXTRA_MODIFIERS = new Map([['AltGraph', 'modifierAltGraph'], ['CapsLock', 'modifierCapsLock'], ['Fn', 'modifierFn'], ['FnLock', 'modifierFnLock'], ['Hyper', 'modifierHyper'],
  ['NumLock', 'modifierNumLock'], ['ScrollLock', 'modifierScrollLock'], ['Super', 'modifierSuper'], ['Symbol', 'modifierSymbol'], ['SymbolLock', 'modifierSymbolLock']]);
const QUIET_MODIFIERS = [...EXTRA_MODIFIERS.values()].map((k) => [k, 'bool']);
const modifierState = {
  getModifierState(key) {
    if (arguments.length < 1) few(1, arguments.length);
    const k = str(key), s = S(this);
    const own = { Control: 'ctrlKey', Shift: 'shiftKey', Alt: 'altKey', Meta: 'metaKey' }[k];
    return own ? s[own] : s[EXTRA_MODIFIERS.get(k)] === true;
  },
};
/** `offsetX` / `offsetY`: from the inner edge of the box of what got the event (CSSOM View 10). */
function insideTarget(e, i) {
  const s = S(e), t = s.target, v = i === 0 ? s.clientX : s.clientY;
  if (!t || S(t).k !== ELEMENT) return i === 0 ? e.pageX : e.pageY;
  // (A click without a pointer is nowhere.)
  if (s.pointerId === -1) return 0;
  const r = hRects(S(t).id);
  return r.length === 0 ? (i === 0 ? e.pageX : e.pageY) : v - r[i] - (S(t).ns === HTML ? (i === 0 ? t.clientLeft : t.clientTop) : 0);
}
const MouseEvent = eventClass('MouseEvent', UIEvent, [
  ['screenX', 'double', 0], ['screenY', 'double', 0], ['clientX', 'double', 0], ['clientY', 'double', 0], ...MODIFIERS, ['button', 'short', 0],
  ['buttons', 'ushort', 0], ['relatedTarget', 'target', null], ['movementX', 'double', 0], ['movementY', 'double', 0],
], {
  ...modifierState,
  get x() { return S(this).clientX; }, get y() { return S(this).clientY; },
  get pageX() { return S(this).clientX + hScroll(pageKey())[0]; }, get pageY() { return S(this).clientY + hScroll(pageKey())[1]; },
  get offsetX() { return insideTarget(this, 0); }, get offsetY() { return insideTarget(this, 1); }, get layerX() { return this.pageX; }, get layerY() { return this.pageY; },
  initMouseEvent(type, bubbles = false, cancelable = false, view = null, detail = 0, screenX = 0, screenY = 0, clientX = 0, clientY = 0, ctrlKey = false,
    altKey = false, shiftKey = false, metaKey = false, button = 0, relatedTarget = null) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    const more = { view: CONVERT.window(view), detail: detail | 0, screenX: screenX | 0, screenY: screenY | 0, clientX: clientX | 0, clientY: clientY | 0,
      ctrlKey: !!ctrlKey, altKey: !!altKey, shiftKey: !!shiftKey, metaKey: !!metaKey, button: button | 0, relatedTarget: CONVERT.target(relatedTarget) };
    if (initEvent(s, type, bubbles, cancelable)) Object.assign(s, more);
  },
}, { quiet: QUIET_MODIFIERS });
oDefine(MouseEvent.prototype, 'initMouseEvent', { enumerable: true });
const PointerEvent = eventClass('PointerEvent', MouseEvent, [
  ['pointerId', 'long', 0], ['width', 'double', 1], ['height', 'double', 1], ['pressure', 'double', 0], ['tangentialPressure', 'double', 0],
  ['tiltX', 'long', 0], ['tiltY', 'long', 0], ['twist', 'long', 0], ['altitudeAngle', 'double', Math.PI / 2], ['azimuthAngle', 'double', 0],
  ['pointerType', 'str', ''], ['isPrimary', 'bool', false], ['persistentDeviceId', 'long', 0], ['coalescedEvents', 'pointers', null], ['predictedEvents', 'pointers', null],
], {
  getCoalescedEvents() {
    const s = S(this);
    if (s.coalescedEvents) return s.coalescedEvents.slice();
    // (The page engine gives every movement by itself: each event is made of one.)
    if (!s.trusted || (s.type !== 'pointermove' && s.type !== 'pointerrawupdate')) return [];
    const one = makeEvent(PointerEvent, s.type, { ...s, bubbles: false, cancelable: false, coalescedEvents: undefined, predictedEvents: undefined, view: s.view, relatedTarget: null });
    S(one).target = s.target; S(one).coalescedEvents = [];
    return (s.coalescedEvents = [one]).slice();
  },
  getPredictedEvents() { const s = S(this); return s.predictedEvents?.slice() ?? []; },
});
delete PointerEvent.prototype.coalescedEvents;
delete PointerEvent.prototype.predictedEvents;
/** The two ways to say how a pen is held: who gives one gets the other too (Pointer Events 3, 11.4). */
eventSpecs.get(PointerEvent).after = (s, init) => {
  const tilt = init.tiltX !== undefined || init.tiltY !== undefined, angles = init.azimuthAngle !== undefined || init.altitudeAngle !== undefined, half = Math.PI / 2;
  if (tilt === angles) return;
  if (tilt) {
    const x = s.tiltX * Math.PI / 180, y = s.tiltY * Math.PI / 180, flat = Math.abs(s.tiltX) === 90 || Math.abs(s.tiltY) === 90;
    if (s.tiltX === 0) s.azimuthAngle = s.tiltY > 0 ? half : s.tiltY < 0 ? 3 * half : 0;
    else if (s.tiltY === 0) s.azimuthAngle = s.tiltX < 0 ? Math.PI : 0;
    else if (flat) s.azimuthAngle = 0;
    else { const a = Math.atan2(Math.tan(y), Math.tan(x)); s.azimuthAngle = a < 0 ? a + 2 * Math.PI : a; }
    s.altitudeAngle = flat ? 0 : s.tiltX === 0 ? half - Math.abs(y) : s.tiltY === 0 ? half - Math.abs(x) : Math.atan(1 / Math.sqrt(Math.tan(x) ** 2 + Math.tan(y) ** 2));
    return;
  }
  const a = s.azimuthAngle, h = s.altitudeAngle, deg = (v) => Math.round(v * 180 / Math.PI) + 0;
  if (h === 0) { const c = Math.cos(a), n = Math.sin(a), side = (v) => (Math.abs(v) < 1e-9 ? 0 : v > 0 ? 90 : -90); s.tiltX = side(c); s.tiltY = side(n); } else { s.tiltX = deg(Math.atan(Math.cos(a) / Math.tan(h))); s.tiltY = deg(Math.atan(Math.sin(a) / Math.tan(h))); }
};
/** Pointer capture (Pointer Events 3, 10). */
const pointerOf = (id) => X.pointers.get(id) ?? fail('NotFoundError', 'There is no such pointer');
eventClass('WheelEvent', MouseEvent, [['deltaX', 'double', 0], ['deltaY', 'double', 0], ['deltaZ', 'double', 0], ['deltaMode', 'ulong', 0]], {},
  { constants: { DOM_DELTA_PIXEL: 0, DOM_DELTA_LINE: 1, DOM_DELTA_PAGE: 2 } });
eventClass('DragEvent', MouseEvent, [['dataTransfer', 'any', null]]);
const FocusEvent = eventClass('FocusEvent', UIEvent, [['relatedTarget', 'target', null]]);
const KeyboardEvent = eventClass('KeyboardEvent', UIEvent, [
  ['key', 'str', ''], ['code', 'str', ''], ['location', 'ulong', 0], ...MODIFIERS, ['repeat', 'bool', false], ['isComposing', 'bool', false],
  ['charCode', 'ulong', 0], ['keyCode', 'ulong', 0],
], {
  ...modifierState,
  initKeyboardEvent(type, bubbles = false, cancelable = false, view = null, key = '', location = 0, ctrlKey = false, altKey = false, shiftKey = false, metaKey = false) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    const more = { view: CONVERT.window(view), key: str(key), location: location >>> 0, ctrlKey: !!ctrlKey, altKey: !!altKey, shiftKey: !!shiftKey, metaKey: !!metaKey };
    if (initEvent(s, type, bubbles, cancelable)) Object.assign(s, more);
  },
}, { constants: { DOM_KEY_LOCATION_STANDARD: 0, DOM_KEY_LOCATION_LEFT: 1, DOM_KEY_LOCATION_RIGHT: 2, DOM_KEY_LOCATION_NUMPAD: 3 }, quiet: QUIET_MODIFIERS });
const InputEvent = eventClass('InputEvent', UIEvent, [['data', 'strOrNull', null], ['isComposing', 'bool', false], ['inputType', 'str', ''], ['dataTransfer', 'any', null]],
  { getTargetRanges() {
    const s = S(this);
    // (Outside a shadow tree nobody hears what is in it.)
    return (s.ranges ?? (s.targetRanges ?? []).map((r) => { const a = S(r), was = S(r.given); return a.sc === S(was.sn).id && a.ec === S(was.en).id && a.so === was.so && a.eo === was.eo ? r.given : frozenRange(a); })).filter((r) => { const { sn } = S(r); return s.current === null || !X.shadowsUsed || retarget(sn, s.current) === sn; });
  } });
{
  // (`targetRanges` is only for the constructor: it has no property of its own.)
  const spec = eventSpecs.get(InputEvent);
  spec.keys.push('targetRanges');
  spec.state.ranges = null;
  spec.convert.targetRanges = (v) => { const l = [...v]; for (const r of l) if (!(r instanceof StaticRange)) throw new TypeError('not a StaticRange');
    // (They follow the page, as ranges do.)
    return l.map((x) => { const r = S(x), a = S(r.sn).id, b = S(r.en).id; if (r.so > nodeLength(a) || r.eo > nodeLength(b)) fail('IndexSizeError', 'The range is outside its node'); const live = newRange(a, r.so, b, r.eo); live.given = x; return live; });
  };
}
const CompositionEvent = eventClass('CompositionEvent', UIEvent, [['data', 'str', '']], {
  initCompositionEvent(type, bubbles = false, cancelable = false, view = null, data = '') {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), v = CONVERT.window(view), d = str(data);
    if (initEvent(s, type, bubbles, cancelable)) { s.view = v; s.data = d; }
  },
});
const TextEvent = eventClass('TextEvent', UIEvent, [['data', 'str', '']], {
  initTextEvent(type, bubbles = false, cancelable = false, view = null, data = 'undefined') {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this), v = CONVERT.window(view), d = str(data);
    if (initEvent(s, type, bubbles, cancelable)) { s.view = v; s.data = d; }
  },
}, { closed: true });
const MessageEvent = eventClass('MessageEvent', Event, [['data', 'any', null], ['origin', 'str', ''], ['lastEventId', 'str', ''], ['source', 'any', null], ['ports', 'ports', Object.freeze([])]], {
  initMessageEvent(type, bubbles = false, cancelable = false, data = null, origin = '', lastEventId = '', source = null, ports = []) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if (initEvent(s, type, bubbles, cancelable)) Object.assign(s, { data, origin: str(origin), lastEventId: str(lastEventId), source, ports: Object.freeze(Array.from(ports)) });
  },
});
const HashChangeEvent = eventClass('HashChangeEvent', Event, [['oldURL', 'str', ''], ['newURL', 'str', '']]);
const StorageEvent = eventClass('StorageEvent', Event, [['key', 'strOrNull', null], ['oldValue', 'strOrNull', null], ['newValue', 'strOrNull', null], ['url', 'usv', ''], ['storageArea', 'any', null]], {
  initStorageEvent(type, bubbles = false, cancelable = false, key = null, oldValue = null, newValue = null, url = '', storageArea = null) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if (initEvent(s, type, bubbles, cancelable)) Object.assign(s, { key: strOrNull(key), oldValue: strOrNull(oldValue), newValue: strOrNull(newValue), url: usv(url), storageArea });
  },
});
eventClass('PopStateEvent', Event, [['state', 'any', null], ['hasUAVisualTransition', 'bool', false]]);
eventClass('PageTransitionEvent', Event, [['persisted', 'bool', false]]);
eventClass('ProgressEvent', Event, [['lengthComputable', 'bool', false], ['loaded', 'double', 0], ['total', 'double', 0]]);
eventSpecs.get(eventClass('PromiseRejectionEvent', Event, [['promise', 'any', undefined], ['reason', 'any', undefined]])).needs = 'promise';
eventSpecs.get(eventClass('SubmitEvent', Event, [['submitter', 'any', null]])).convert.submitter = (v) => { if (v !== null && !(branded(v) && S(v).k === ELEMENT && S(v).ns === HTML)) throw new TypeError('not an HTMLElement'); return v; };
eventClass('CloseEvent', Event, [['wasClean', 'bool', false], ['code', 'ushort', 0], ['reason', 'str', '']]);
eventClass('AnimationEvent', Event, [['animationName', 'str', ''], ['elapsedTime', 'double', 0], ['pseudoElement', 'str', ''], ['animation', 'any', null]]);
eventClass('TransitionEvent', Event, [['propertyName', 'str', ''], ['elapsedTime', 'double', 0], ['pseudoElement', 'str', ''], ['animation', 'any', null]]);
{
  const spec = eventSpecs.get(eventClass('FormDataEvent', Event, [['formData', 'any', undefined]]));
  spec.needs = 'formData';
  spec.convert.formData = (v) => { if (!(v instanceof FormData)) throw new TypeError('not a FormData'); return v; };
}
eventClass('ToggleEvent', Event, [['oldState', 'str', ''], ['newState', 'str', ''], ['source', 'element', null]]);
const BeforeUnloadEvent = eventClass('BeforeUnloadEvent', Event, []);
oDefine(BeforeUnloadEvent.prototype, 'returnValue', {
  get() { return S(this).answer ?? ''; }, set(v) { S(this).answer = str(v); }, enumerable: true, configurable: true,
});
// (How the machine is held: nothing here can feel it, so the events never come by themselves.)
const threeOf = (kind, keys) => {
  const C = { [kind]: class { constructor() { illegal(); } } }[kind];
  for (const k of keys) oDefine(C.prototype, k, { ...oGetDesc({ get [k]() { return S(this)[k]; } }, k), enumerable: true, configurable: true });
  idl(C);
  return (v) => { if (v === null || v === undefined) return null; if (typeof v !== 'object') throw new TypeError('not an object'); const s = {}; for (const k of keys) s[k] = v[k] === undefined || v[k] === null ? null : CONVERT.double(v[k]); return brand(oCreate(C.prototype), s); };
};
CONVERT.acceleration = threeOf('DeviceMotionEventAcceleration', ['x', 'y', 'z']);
CONVERT.rotation = threeOf('DeviceMotionEventRotationRate', ['alpha', 'beta', 'gamma']);
CONVERT.doubleOrNull = (v) => (v === null ? null : CONVERT.double(v));
const DeviceMotionEvent = eventClass('DeviceMotionEvent', Event, [['acceleration', 'acceleration', null], ['accelerationIncludingGravity', 'acceleration', null], ['rotationRate', 'rotation', null], ['interval', 'double', 0]]);
const DeviceOrientationEvent = eventClass('DeviceOrientationEvent', Event, [['alpha', 'doubleOrNull', null], ['beta', 'doubleOrNull', null], ['gamma', 'doubleOrNull', null], ['absolute', 'bool', false]]);

/** document.createEvent: the old names (DOM 4.5). */
const EVENT_INTERFACES = {
  beforeunloadevent: BeforeUnloadEvent, compositionevent: CompositionEvent, customevent: CustomEvent, devicemotionevent: DeviceMotionEvent,
  deviceorientationevent: DeviceOrientationEvent, dragevent: win.DragEvent, event: Event, events: Event, focusevent: FocusEvent,
  hashchangeevent: HashChangeEvent, htmlevents: Event, keyboardevent: KeyboardEvent, messageevent: MessageEvent, mouseevent: MouseEvent, mouseevents: MouseEvent,
  storageevent: StorageEvent, svgevents: Event, textevent: TextEvent, uievent: UIEvent, uievents: UIEvent,
};

// ---- EventTarget

class EventTarget {
  constructor() { brand(this, { listeners: null }); }
  addEventListener(type, callback, options = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    addListener(S(this ?? win), this ?? win, str(type), callback, options);
  }
  removeEventListener(type, callback, options = undefined) {
    if (arguments.length < 2) few(2, arguments.length);
    const s = S(this ?? win), t = str(type), cb = listenerArg(callback);
    const capture = typeof options === 'object' && options !== null || typeof options === 'function' ? !!options.capture : !!options;
    const list = s.listeners;
    if (!list) return;
    for (let i = 0; i < list.length; i++) {
      const l = list[i];
      if (l.type === t && l.callback === cb && l.capture === capture) { l.removed = true; list.splice(i, 1); return; }
    }
  }
  dispatchEvent(event) {
    if (arguments.length < 1) few(1, arguments.length);
    const self = this ?? win, s = S(self);
    if (!branded(event) || S(event).phase === undefined) throw new TypeError('not an Event');
    const e = S(event);
    if (e.dispatching || !e.initialized) fail('InvalidStateError', 'The event is already being dispatched');
    e.trusted = false;
    return dispatch(s, self, event);
  }
}
idl(EventTarget);

function listenerArg(v) {
  if (v === null || v === undefined) return null;
  if (typeof v !== 'object' && typeof v !== 'function') throw new TypeError('The listener is not an object');
  return v;
}
function addListener(s, self, type, callback, options) {
  const cb = listenerArg(callback);
  let capture = false, once = false, passive = null, signal = null;
  if (typeof options === 'object' && options !== null || typeof options === 'function') {
    capture = !!options.capture;
    once = !!options.once;
    if (options.passive !== undefined) passive = !!options.passive;
    signal = options.signal;
    if (signal !== undefined) {
      if (!branded(signal) || S(signal).aborted === undefined) throw new TypeError('signal is not an AbortSignal');
    } else signal = null;
  } else capture = !!options;
  if (signal && S(signal).aborted) return;
  if (cb === null) return;
  if (passive === null) {
    passive = (type === 'touchstart' || type === 'touchmove' || type === 'wheel' || type === 'mousewheel')
      && (s.api !== undefined || (s.id !== undefined && s === rootTarget(s, self)));
  }
  const list = (s.listeners ??= []);
  for (let i = 0; i < list.length; i++) { const l = list[i]; if (l.type === type && l.callback === cb && l.capture === capture) return; }
  const l = { type, callback: cb, capture, once, passive, removed: false, handler: null };
  list.push(l);
  s.onListen?.();
  X.added++;
  if (signal) addAbort(S(signal), () => removeListener(s, l));
}
const rootTarget = (s, self) => { const d = docState(s).self; return self === d || self === d.documentElement || self === d.body ? s : null; };
function removeListener(s, l) {
  l.removed = true;
  const i = s.listeners ? s.listeners.indexOf(l) : -1;
  if (i >= 0) s.listeners.splice(i, 1);
}

/** The parent of a target on the event's way up (DOM "get the parent"). */
function eventParent(s, e) {
  if (s.k === undefined) return s.eventParent ?? null;
  if (s.k === DOCUMENT) return e.type === 'load' ? null : s.view;
  if (e.upto !== undefined && s.id !== undefined && hParent(s.id) === e.upto) return null;
  if (s.host) return e.composed || rootState(S(e.path[0].target)) !== s ? s.host : null;
  const slot = assignedSlot(s);
  if (slot) return slot;
  return wrap(hParent(s.id));
}

/** DOM "retarget": `a` as seen from `b`. */
function retarget(a, b) {
  if (!X.shadowsUsed) return a;
  for (;;) {
    if (a === null || !branded(a) || S(a).id === undefined) return a;
    const root = rootState(S(a));
    if (!root.host || (b !== null && branded(b) && S(b).id !== undefined && includesShadow(root, S(b)))) return a;
    a = root.host;
  }
}

/** The state of a step of a plain path (a node number or a target), or null for a node no script has seen. */
function stepState(x) {
  if (typeof x !== 'number') return S(x);
  const w = wrappers[x];
  return w === undefined ? null : S(w);
}
/** "dispatch" while no page has a shadow root: every target sees the same event, and the path is the ancestors. */
function dispatchPlain(s, target, event, e, targetOverride) {
  e.dispatching = true;
  e.plain = true;
  const { type } = e;
  let path, doc = null;
  if (s.id !== undefined) {
    path = hUp(s.id);
    // (A press on a disabled control: it goes no further than what is inside the control.)
    if (e.upto !== undefined && e.upto !== null) path.length = Math.max(1, path.indexOf(e.upto));
    const last = stepState(path[path.length - 1]);
    if (last !== null && last.k === DOCUMENT) { doc = last; if (type !== 'load' && last.view) path.push(last.view); }
  } else {
    path = [target];
    for (let p = eventParent(s, e); p !== null; p = eventParent(S(p), e)) path.push(p);
  }
  e.path = path;
  e.target = targetOverride ?? target;
  const n = path.length;
  let activation = null, undo = null;
  if (type === 'click' && e.clientX !== undefined && s.id !== undefined) {
    let at = hActive(s.id);
    // (A label without a control does nothing.)
    while (at !== null && !hasActivation(S(wrap(at)))) at = hParent(at) === null ? null : hActive(hParent(at));
    if (at !== null && (at === s.id || e.bubbles)) activation = S(wrap(at));
    if (activation !== null) undo = preActivation(activation, activation.self);
  }
  const legacy = e.trusted ? LEGACY_TYPES[type] : undefined;
  // The steps where something is waiting for this event (4 × step, + 1 on the way down, + 2 on the way up); looked for again only if a
  // listener was added meanwhile.
  const busy = waiting(wrappers, path, 'listeners', type, legacy);
  if (busy.length !== 0) {
    const before = X.added, w = s.id === undefined ? undefined : doc !== null ? doc.view : windowOf(s);
    let i = n;
    for (let j = busy.length - 1; j >= 0 && !e.stop && X.added === before; j--) { const b = busy[j]; i = b >> 2; if (b & 1) plainStep(e, event, path, i, true, type, legacy, w); }
    if (X.added !== before) while (--i >= 0 && !e.stop) plainStep(e, event, path, i, true, type, legacy, w);
    const end = e.bubbles ? n : 1;
    i = -1;
    for (let j = 0; j < busy.length && !e.stop && X.added === before; j++) { const b = busy[j]; if (b >> 2 >= end) break; i = b >> 2; if (b & 2) plainStep(e, event, path, i, false, type, legacy, w); }
    if (X.added !== before) while (++i < end && !e.stop) plainStep(e, event, path, i, false, type, legacy, w);
  }
  e.phase = NONE; e.current = null; e.path = EVENT_STATE.path;
  e.dispatching = false; e.plain = false; e.stop = false; e.stopNow = false;
  if (activation !== null) {
    if (!e.canceled) runActivation(activation, activation.self, event, undo);
    else if (undo) undo();
  }
  return !e.canceled;
}
function plainStep(e, event, path, i, capture, type, legacy, w) {
  const x = path[i], self = typeof x === 'number' ? wrappers[x] : x;
  if (self === undefined) return;
  const st = S(self), list = st.listeners;
  if (!list || list.length === 0) return;
  if (list.length === 1 && legacy === undefined) { const l = list[0]; if (l.type !== type || l.capture !== capture) return; }
  e.phase = i === 0 ? AT_TARGET : capture ? CAPTURING_PHASE : BUBBLING_PHASE;
  e.current = self;
  const snapshot = list.length === 1 ? list : list.slice();
  if (innerInvoke(e, event, snapshot, st, false, capture, w)) return;
  if (legacy !== undefined) { e.type = legacy; innerInvoke(e, event, snapshot, st, false, capture, w); e.type = type; }
}

/** DOM "dispatch": false when the event was canceled. */
/** The events whose time is taken when they come from the user (Event Timing). */
const TIMED_EVENTS = new Set(['auxclick', 'click', 'contextmenu', 'dblclick', 'mousedown', 'mouseenter', 'mouseleave', 'mouseout', 'mouseover', 'mouseup', 'pointerover', 'pointerenter', 'pointerdown', 'pointerup', 'pointercancel', 'pointerout', 'pointerleave', 'gotpointercapture', 'lostpointercapture',
  'touchstart', 'touchend', 'touchcancel', 'keydown', 'keypress', 'keyup', 'beforeinput', 'input', 'compositionstart', 'compositionupdate', 'compositionend', 'dragstart', 'dragend', 'dragenter', 'dragleave', 'dragover', 'drop']);
/** An event made by the browser for a page in a frame is one of that page (`e instanceof MouseEvent`), whoever has made it. */
function eventAtHome(s, event, e) {
  e.homed = true;
  const w = windowOf(s);
  if (!w || S(w).dead || !S(w).api.eventProto) return;
  const p = S(w).api.eventProto(event[Symbol.toStringTag]);
  if (p !== undefined && oGetProto(event) !== p) oSetProto(event, p);
}
let eventProtos = null;
const eventProto = (name) => { if (!eventProtos?.has(name)) eventProtos = new Map([...eventSpecs.keys()].map((C) => [C.name, C.prototype])); return eventProtos.get(name); };
function dispatch(s, target, event, targetOverride) {
  const e = S(event), shadows = X.shadowsUsed;
  if (X.framed && e.trusted && !e.homed) eventAtHome(s, event, e);
  if (X.input !== null && e.trusted && !e.timed && TIMED_EVENTS.has(e.type)) return timedDispatch(s, target, event, targetOverride);
  if (s.host === undefined && (!shadows || ((s.id === undefined || hLight(s.id)) && (e.relatedTarget ?? null) === null))) return dispatchPlain(s, target, event, e, targetOverride);
  e.dispatching = true;
  let activation = null, clear = false;
  const related = retarget(e.relatedTarget ?? null, target);
  const original = e.relatedTarget;
  if (target !== related || target === (e.relatedTarget ?? null)) {
    e.path = [];
    const isClick = e.type === 'click' && e.clientX !== undefined;
    const push = (t, shadowTarget, rel, slotInClosed) => {
      const st = S(t), closedRoot = !!st.host && st.mode === 'closed';
      const inShadow = shadows && st.id !== undefined && !!rootState(st).host;
      e.path.push({ target: t, state: st, shadowTarget, related: rel, rootOfClosed: closedRoot, slotInClosed, inShadow });
    };
    push(target, targetOverride ?? target, related, false);
    if (isClick && hasActivation(s)) activation = target;
    let slottable = s.id !== undefined && assignedSlot(s) ? target : null;
    let slotInClosed = false;
    let parent = eventParent(s, e);
    let shadowTarget = target;
    while (parent !== null) {
      const ps = S(parent);
      if (slottable !== null) {
        slottable = null;
        const r = rootState(ps);
        if (r.host && r.mode === 'closed') slotInClosed = true;
      }
      if (ps.id !== undefined && assignedSlot(ps)) slottable = parent;
      const rel = retarget(e.relatedTarget ?? original ?? null, parent);
      const root = shadows && shadowTarget !== null && branded(shadowTarget) && S(shadowTarget).id !== undefined ? rootState(S(shadowTarget)) : null;
      if (!shadows || ps.api !== undefined || (ps.id !== undefined && root && includesShadow(root, ps))) {
        if (isClick && e.bubbles && activation === null && hasActivation(ps)) activation = parent;
        push(parent, null, rel, slotInClosed);
      } else if (parent === rel || (e.near !== undefined && parent === retarget(e.near, parent))) {
        parent = null;
      } else {
        shadowTarget = parent;
        if (isClick && activation === null && hasActivation(ps)) activation = parent;
        push(parent, parent, rel, slotInClosed);
      }
      if (parent !== null) parent = eventParent(ps, e);
      slotInClosed = false;
    }
    if (shadows) for (let i = e.path.length - 1; i >= 0; i--) {
      if (e.path[i].shadowTarget !== null) {
        const t = e.path[i].shadowTarget, r = e.path[i].related;
        const inShadow = (x) => x !== null && branded(x) && S(x).id !== undefined && !!rootState(S(x)).host;
        clear = inShadow(t) || inShadow(r);
        break;
      }
    }
    const undo = activation !== null ? preActivation(S(activation), activation) : null;
    for (let i = e.path.length - 1; i >= 0; i--) {
      e.phase = e.path[i].shadowTarget !== null ? AT_TARGET : CAPTURING_PHASE;
      invoke(e, event, i, true);
    }
    let seen = original;
    for (let i = 0; i < e.path.length; i++) {
      if (e.path[i].shadowTarget !== null) e.phase = AT_TARGET;
      else { if (!e.bubbles) continue; e.phase = BUBBLING_PHASE; }
      invoke(e, event, i, false);
      seen = e.path[i]?.related ?? null;
    }
    e.phase = NONE; e.current = null; e.path = [];
    e.dispatching = false; e.stop = false; e.stopNow = false;
    if (original !== undefined) e.relatedTarget = seen;
    if (clear) { e.target = null; if (original !== undefined) e.relatedTarget = null; }
    if (activation !== null) {
      if (!e.canceled) runActivation(S(activation), activation, event, undo);
      else if (undo) undo();
    }
    return !e.canceled;
  }
  e.phase = NONE; e.current = null; e.path = []; e.dispatching = false; e.stop = false; e.stopNow = false;
  return !e.canceled;
}

const LEGACY_TYPES = { animationend: 'webkitAnimationEnd', animationiteration: 'webkitAnimationIteration', animationstart: 'webkitAnimationStart', transitionend: 'webkitTransitionEnd', wheel: 'mousewheel' };

function invoke(e, event, i, capture) {
  const step = e.path[i];
  for (let j = i; j >= 0; j--) if (e.path[j].shadowTarget !== null) { e.target = e.path[j].shadowTarget; break; }
  if (e.relatedTarget !== undefined) e.relatedTarget = step.related;
  if (e.stop) return;
  e.current = step.target;
  const list = step.state.listeners;
  if (!list || list.length === 0) return;
  const snapshot = list.slice();
  if (!innerInvoke(e, event, snapshot, step.state, step.inShadow, capture) && e.trusted && LEGACY_TYPES[e.type]) {
    const t = e.type;
    e.type = LEGACY_TYPES[t];
    innerInvoke(e, event, snapshot, step.state, step.inShadow, capture);
    e.type = t;
  }
}
/** The window a target belongs to (undefined = none any more). */
const windowOf = (s) => (s.k !== undefined ? docState(s).view : s.api !== undefined ? s.self : win);
/** "Clean up after running script": the promise jobs run as soon as no script of the page is at work. */
const cleanUp = () => { if (--X.depth === 0 && checkpoint()) endFresh(); };
/** The end of a script and of its promise jobs: transactions made meanwhile (Indexed DB) are not active any more. */
const endFresh = () => { const l = X.freshTxs; if (l) { X.freshTxs = null; for (const f of l) f(); } };
/** The window of a function's own realm: errors in it are reported there. */
const homeOf = (f, other = win) => { if (typeof f !== 'function') return other; const w = newRealm.home(f); return branded(w) && S(w).api !== undefined ? w : other; };
/** The same for a listener that is an object (`{ handleEvent }`): the realm of its `Object.prototype`. */
function objectHome(o, other = win) {
  if (typeof o === 'function') return homeOf(o, other);
  try {
    let p = o;
    for (let i = 0; i < 64 && p !== null && (typeof p === 'object' || typeof p === 'function'); i++) {
      const up = Reflect.getPrototypeOf(p);
      if (up === null) { const c = Reflect.getOwnPropertyDescriptor(p, 'constructor')?.value; return typeof c === 'function' && p !== o ? homeOf(c, other) : other; }
      p = up;
    }
  } catch { /* (a revoked proxy) */ }
  return other;
}
/** `w` = the window of the target, when it is known. */
function innerInvoke(e, event, list, state, inShadow, capture, w = windowOf(state)) {
  let found = false;
  const ws = w ? S(w) : null, before = ws?.event, { running } = X, top = X.depth === 0;
  // Scripts of a page that is gone do not run (DOM, "inner invoke": the target's document is not fully active), also once
  // a listener has taken the page away.
  const gone = () => (ws !== null && ws.dead) || (state.k !== undefined && !!docState(state).gone);
  if (gone()) return found;
  const { type } = e;
  for (let i = 0, n = list.length; i < n; i++) {
    const l = list[i];
    if (l.type !== type || l.capture !== capture || l.removed) continue;
    if (i > 0 && gone()) return found;
    found = true;
    if (l.once) removeListener(state, l);
    // (`window.event` is that of the realm of the listener's callback: DOM, "inner invoke".)
    const fn = l.handler ? state.handlers?.[l.name]?.value : l.callback, gw = ws && fn !== null && (typeof fn === 'function' || typeof fn === 'object') ? objectHome(fn, w) : w, gs = ws ? S(gw) : null, was = gs?.event;
    if (ws) { X.running = w; gs.event = inShadow ? undefined : event; }
    if (l.passive) e.passive = true;
    const at = top ? hWork(0) : 0, { callback } = l;
    if (at !== 0 && X.input !== null && e.view !== undefined) sawInput(e);
    X.depth++;
    try {
      // (That of an `on…` handler is an object.)
      if (typeof callback === 'function') rApply(callback, X.framed ? seenAs(e.current) : e.current, [event]);
      else if (l.handler) l.handler(event, e);
      else {
        const f = l.callback.handleEvent;
        // (The error is one of the listener's realm.)
        if (typeof f !== 'function') throw S(objectHome(l.callback, w ?? win)).api?.typeError?.('handleEvent is not a function') ?? new TypeError('handleEvent is not a function');
        rApply(f, l.callback, [event]);
      }
    } catch (x) { X.listenerThrew = true; reportException(x, objectHome(l.handler ? state.handlers?.[l.name]?.value : l.callback, w ?? win)); }
    if (top) cleanUp(); else X.depth--;
    if (at !== 0) left(at, 'event-listener', e.current, l.handler ? state.handlers?.[l.name]?.value : typeof l.callback === 'function' ? l.callback : l.callback.handleEvent, w ?? win, e.type);
    if (l.passive) e.passive = false;
    if (ws) { gs.event = was; X.running = running; }
    if (e.stopNow) return found;
  }
  return found;
}

// ---- event handler attributes: onclick = f and onclick="…"

const GLOBAL_HANDLERS = ('abort auxclick beforeinput beforematch beforetoggle blur cancel canplay canplaythrough change click close contextlost contextmenu contextrestored ' +
  'copy cuechange cut dblclick drag dragend dragenter dragleave dragover dragstart drop durationchange emptied ended error focus formdata input invalid keydown keypress ' +
  'keyup load loadeddata loadedmetadata loadstart mousedown mouseenter mouseleave mousemove mouseout mouseover mouseup paste pause play playing progress ratechange reset ' +
  'resize scroll scrollend securitypolicyviolation seeked seeking select selectstart selectionchange slotchange stalled submit suspend timeupdate toggle volumechange waiting ' +
  'webkitanimationend webkitanimationiteration webkitanimationstart webkittransitionend wheel animationstart animationiteration animationend animationcancel transitionrun ' +
  'transitionstart transitionend transitioncancel pointerover pointerenter pointerdown pointermove pointerup pointercancel pointerout pointerleave gotpointercapture ' +
  'lostpointercapture touchstart touchend touchmove touchcancel command').split(' ');
const WINDOW_HANDLERS = ('afterprint beforeprint beforeunload hashchange languagechange message messageerror move offline online pagehide pagereveal pageshow pageswap popstate rejectionhandled storage ' +
  'unhandledrejection unload').split(' ');
const HANDLER_EVENT = { begin: 'beginEvent', end: 'endEvent', repeat: 'repeatEvent', webkitanimationend: 'webkitAnimationEnd', webkitanimationiteration: 'webkitAnimationIteration', webkitanimationstart: 'webkitAnimationStart', webkittransitionend: 'webkitTransitionEnd' };
/** Body and frameset share these with the window. */
const REFLECTED_ON_WINDOW = new Set(['blur', 'error', 'focus', 'load', 'resize', 'scroll', ...WINDOW_HANDLERS]);

function setHandler(s, self, name, value) {
  const map = (s.handlers ??= { __proto__: null });
  let h = map[name];
  if (value === null) {
    if (h) { removeListener(s, h.listener); delete map[name]; }
    return;
  }
  if (h) { h.value = value; return; }
  h = map[name] = { value, listener: null };
  // (`onend` of a drawing is its `endEvent`; of a voice it is simply `end`.)
  const type = s.k === undefined && (name === 'begin' || name === 'end' || name === 'repeat') ? name : HANDLER_EVENT[name] ?? name;
  h.listener = { type, name, callback: {}, capture: false, once: false, passive: false, removed: false, handler: (event, e) => {
    const f = handlerValue(s, self, name);
    if (typeof f !== 'function') return;
    let r;
    if (type === 'error' && s.api !== undefined && e.filename !== undefined) {
      r = rApply(f, seenAs(e.current), [e.message, e.filename, e.lineno, e.colno, e.error]);
      if (r === true) e.canceled = e.cancelable;
      return;
    }
    r = rApply(f, seenAs(e.current), [event]);
    if (type === 'beforeunload') { if (r !== null && r !== undefined && event instanceof win.BeforeUnloadEvent) { e.canceled = true; if (!e.answer) e.answer = str(r); } } else if (r === false) setCanceled(e);
  } };
  (s.listeners ??= []).push(h.listener);
  s.onListen?.();
  X.added++;
}
/** The names of their form are seen by the handlers written in these elements. */
const WITH_FORM = new Set(['button', 'fieldset', 'img', 'input', 'object', 'output', 'select', 'textarea']);
function handlerValue(s, self, name) {
  const h = s.handlers?.[name];
  if (!h) return null;
  if (typeof h.value !== 'string') return h.value;
  // The text of an attribute: compiled at the first use.
  try {
    const view = s.k !== undefined ? docState(s).view : self;
    if (!view || !allows(S(S(view).api.document), 'allow-scripts')) return null;
    const params = s.api !== undefined && name === 'error' ? 'event, source, lineno, colno, error' : 'event';
    const isEl = s.k === ELEMENT, owner = isEl && s.ns === HTML && (WITH_FORM.has(s.local) || s.custom?.face) ? formOf(s) : null,
      // (Names that no page uses: what is written in the handler would see them.)
      [doc, own, form] = ['\u10d0d', '\u10d0e', '\u10d0f'], scopes = isEl ? `with (${doc}) ${owner ? `with (${form}) ` : ''}with (${own}) ` : '';
    let make;
    X.compiling = true;
    newRealm.tag(true);
    try { make = new (S(view).api.Function)(...(isEl ? [doc, own, form] : []), `${scopes}return function on${name}(${params}) {\n${h.value}\n};`); } finally { X.compiling = false; newRealm.tag(false); }
    h.value = make(isEl ? wrap(hOwner(s.id)) : undefined, isEl ? wrap(s.id) : undefined, owner ?? undefined);
    return h.value;
  } catch (x) {
    // It keeps its place among the listeners.
    h.value = null;
    reportException(x, windowOf(s) ?? win);
    return null;
  }
}
/** Adds `on…` accessors to a prototype. */
function handlerAccessors(proto, names, forward) {
  for (const name of names) {
    newRealm.mix(proto, {
      get [`on${name}`]() { const self = forward?.(this ?? win, name) ?? this ?? win; return handlerValue(S(self), self, name); },
      set [`on${name}`](v) { const self = forward?.(this ?? win, name) ?? this ?? win; setHandler(S(self), self, name, callbackOrNull(v)); },
    });
  }
}

// ---- AbortController, AbortSignal

let makingSignal = false;
class AbortSignal extends EventTarget {
  constructor() {
    if (!makingSignal) illegal();
    super();
    const s = S(this);
    s.aborted = false; s.reason = undefined; s.algorithms = []; s.sources = []; s.dependents = [];
  }
  static abort(reason) { const x = newSignal(); signalAbort(S(x), x, reason, true); return x; }
  static timeout(ms) {
    if (arguments.length < 1) few(1, arguments.length);
    const n = +ms;
    if (!Number.isFinite(n) || n < 0 || n > Number.MAX_SAFE_INTEGER) throw new TypeError('bad time');
    const x = newSignal();
    addTimer(() => signalAbort(S(x), x, new DOMException('signal timed out', 'TimeoutError')), n, false, []);
    return x;
  }
  static any(signals) {
    if (arguments.length < 1) few(1, arguments.length);
    const list = Array.from(signals);
    for (const x of list) if (!branded(x) || S(x).aborted === undefined) throw new TypeError('not an AbortSignal');
    const out = newSignal(), o = S(out);
    for (const x of list) if (S(x).aborted) { o.aborted = true; o.reason = S(x).reason; return out; }
    o.dependent = true;
    for (const x of list) {
      const sources = S(x).dependent ? S(x).sources : [x];
      for (const src of sources) if (!o.sources.includes(src)) { o.sources.push(src); S(src).dependents.push(out); }
    }
    return out;
  }
  get aborted() { return S(this).aborted; }
  get reason() { return S(this).reason; }
  throwIfAborted() { const s = S(this); if (s.aborted) throw s.reason; }
}
handlerAccessors(AbortSignal.prototype, ['abort']);
idl(AbortSignal);
function newSignal() { makingSignal = true; try { return new AbortSignal(); } finally { makingSignal = false; } }
function addAbort(s, f) { if (!s.aborted) s.algorithms.push(f); }
function dropAbort(s, f) { const i = s.algorithms.indexOf(f); if (i >= 0) s.algorithms.splice(i, 1); }
function signalAbort(s, self, reason, quiet) {
  if (s.aborted) return;
  s.aborted = true;
  s.reason = reason === undefined ? new DOMException('signal is aborted without reason', 'AbortError') : reason;
  const all = [self];
  for (const d of s.dependents) { const ds = S(d); if (!ds.aborted) { ds.aborted = true; ds.reason = s.reason; all.push(d); } }
  if (quiet) return;
  for (const x of all) {
    const xs = S(x), run = xs.algorithms;
    xs.algorithms = [];
    for (const f of run) f();
    dispatch(xs, x, makeEvent(Event, 'abort'));
  }
}
class AbortController {
  constructor() { brand(this, { controls: newSignal() }); }
  get signal() { return S(this).controls; }
  abort(reason) { const x = S(this).controls; signalAbort(S(x), x, reason); }
}
idl(AbortController);
