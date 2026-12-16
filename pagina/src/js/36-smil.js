// Animations written in SVG (SVG Animations 2, SMIL 3 timing): <animate>, <set>, <animateTransform>, <animateMotion>.
// Each outermost `<svg>` has a clock. Every timed element goes from one interval to the next, in the order of time; the
// intervals of one can begin or end those of another. Going back in time plays everything again from the start.

const TIMED = new Set(['animate', 'set', 'animateTransform', 'animateMotion']);

// ---- when: the attributes `begin`, `end`, `dur` …

/** "Clock values" in seconds; NaN = it is none. */
function clockOf(t) {
  let m = /^(\d+(?:\.\d+)?)(h|min|s|ms)?$/.exec(t);
  if (m) return +m[1] * { h: 3600, min: 60, s: 1, ms: 0.001 }[m[2] ?? 's'];
  m = /^(?:(\d{2,}):)?([0-5]\d):([0-5]\d(?:\.\d+)?)$/.exec(t);
  return m ? +(m[1] ?? 0) * 3600 + +m[2] * 60 + +m[3] : NaN;
}
const signedClock = (t) => { const m = /^([+-])?[ \t\n\r\f]*(.*)$/s.exec(t), n = clockOf(m[2]); return m[1] === '-' ? -n : n; };
/** One item of `begin` or `end`: { kind, id, event, offset, count }; null = not understood. */
function smilMoment(text) {
  const t = asciiTrim(text);
  if (t === '') return null;
  if (t === 'indefinite') return { kind: 'never' };
  if (/^[+-]?[ \t\n\r\f]*\d/.test(t)) { const n = signedClock(t); return n === n ? { kind: 'offset', offset: n } : null; }
  const after = (rest) => { const r = asciiTrim(rest); if (r === '') return 0; return /^[+-]/.test(r) ? signedClock(r) : NaN; };
  // (`accessKey(…)` and `wallclock(…)`: no browser has them.)
  // [id.]name[(n)][±offset]; "\\" takes the meaning of "." and "-" away.
  let i = 0, part = '', id = null;
  for (; i < t.length; i++) {
    const c = t[i];
    if (c === '\\' && i + 1 < t.length) { part += t[++i]; continue; }
    if (c === '.' && id === null) { id = part; part = ''; continue; }
    if (c === '+' || c === '-' || c === '(' || /[ \t\n\r\f]/.test(c)) break;
    part += c;
  }
  let rest = t.slice(i), count = null;
  const m = /^\((\d+)\)/.exec(rest);
  if (m) { count = +m[1]; rest = rest.slice(m[0].length); }
  const offset = after(rest);
  if (part === '' || id === '' || offset !== offset) return null;
  if (id !== null && (part === 'begin' || part === 'end') && count === null) return { kind: 'sync', id, edge: part, offset };
  if (part === 'repeat') return count === null ? null : { kind: 'repeat', id, count, offset };
  return count === null ? { kind: 'event', id, event: part, offset } : null;
}
const momentsOf = (t) => (t === null ? [] : t.split(';').map(smilMoment).filter((x) => x !== null));

/** The timing of an element, read from its attributes when they change. */
function timingOf(e) {
  // (Nothing on the page changed since the last time.)
  if (e.timingAt === X.version) return e.timing;
  e.timingAt = X.version;
  const a = (n) => { const t = hAttr(e.id, n); return t === null ? null : asciiTrim(t); };
  const key = ['begin', 'end', 'dur', 'repeatCount', 'repeatDur', 'min', 'max', 'restart', 'fill'].map((n) => a(n) ?? '\u0001').join('\u0002');
  if (e.timing?.key === key) return e.timing;
  const clock = (n, or) => { const t = a(n); if (t === null || t === 'indefinite') return t === null ? null : Infinity; const v = clockOf(t); return v === v && (v > 0 || n === 'min') ? v : or; };
  const count = a('repeatCount'), n = count === null ? null : count === 'indefinite' ? Infinity : oneNumber.test(count) && +count > 0 && +count < Infinity ? +count : null, begin = a('begin');
  let min = clock('min', 0) ?? 0, max = clock('max', Infinity) ?? Infinity;
  if (min === Infinity) min = 0;
  if (min > max) { min = 0; max = Infinity; }
  return (e.timing = {
    key, begin: begin === null || begin === '' ? [{ kind: 'offset', offset: 0 }] : momentsOf(begin), end: a('end') === null ? null : momentsOf(a('end')), dur: clock('dur', null) ?? Infinity, count: n, repeatDur: clock('repeatDur', null), min, max,
    restart: ['always', 'whenNotActive', 'never'].includes(a('restart')) ? a('restart') : 'always', freeze: a('fill') === 'freeze',
  });
}
/** (The sum of two moments that are known is known too.) */
const atMost = (n) => Math.min(Number.MAX_VALUE, n);
/** How long an interval lasts, from `begin`, when `end` would stop it (SMIL 3, "active duration"). */
function activeTime(t, begin, end) {
  let d = t.count === null && t.repeatDur === null ? t.dur : Math.min(t.count === null ? Infinity : t.count === Infinity || t.dur === Infinity ? Infinity : atMost(t.count * t.dur), t.repeatDur ?? Infinity);
  if (end < Infinity) d = Math.min(d, Math.max(0, end - begin));
  return Math.max(t.min, Math.min(t.max, d));
}

// ---- the clocks

/** The clock of the outermost `<svg>` around an element; null = it is not in one. */
function clockAround(e) {
  let root = e.local === 'svg' && e.ns === SVG ? e : null;
  for (let x = svgAbove(e); x !== null; x = svgAbove(x)) root = x;
  if (root === null) return null;
  return (root.clock ??= { root, start: null, at: 0, paused: false, timed: new Set(), seeking: false, events: [], timer: null, touched: new Map(), win: null });
}
const timeNow = (c) => (c.paused || c.start === null ? c.at : Math.max(0, (hNow() - c.start) / 1000));
/** The document is loaded: its animations begin. */
function smilBegins(d) { d.animates = true; for (const e of d.timedElements ?? []) { const c = e.clockOf; if (c && c.start === null) startClock(c); } }
function startClock(c) { c.start = hNow() - c.at * 1000; c.seen ??= 0; smilSample(c, timeNow(c)); }

/** An animation element came into the page. */
function smilArrived(e, again = true) {
  if (!connected(e) || !docState(e).view) return;
  const d = docState(e), c = clockAround(e);
  (d.timedElements ??= new Set()).add(e);
  if (c === null) return;
  if (e.clockOf === c && c.timed.has(e) && !again) return;
  if (e.clockOf) smilLeft(e);
  e.clockOf = c;
  X.clocks.add(c); X.animates = true;
  c.timed.add(e);
  resetTimed(e);
  wireEvents(e);
  // What its neighbours did already counts for it too, and what it does for them.
  for (const x of c.timed) if (x !== e && x.interval) tellDependents(x, [e]);
  nextInterval(e);
  if (c.start === null && (d.animates || d.readyState === 'complete')) startClock(c); else if (c.start !== null || c.paused) smilSoon(c);
}
function smilLeft(e) {
  const c = e.clockOf;
  if (!c) return;
  c.timed.delete(e);
  if (c.timed.size === 0) X.clocks.delete(c);
  e.clockOf = null;
  for (const [target, type, f] of e.wired ?? []) removeInner(target, type, f);
  e.wired = []; e.interval = e.lastInterval = null;
  smilSoon(c);
}
/** Something was taken out of the page: the clocks look at what is left. */
function smilRemoved() { for (const c of X.clocks) if (!c.looking) { c.looking = true; const id = addTimer(() => { smilSample(c, timeNow(c)); }, 0, false, []); if (c.timer !== null) timers.delete(c.timer); c.timer = id; } }
/** (Elements that a script took away are found when the clock looks at them.) */
function stillThere(c) { c.looking = false; if (c.lookedAt === X.version) return; c.lookedAt = X.version; for (const e of [...c.timed]) if (!connected(e) || clockAround(e) !== c) { smilLeft(e); if (connected(e)) smilArrived(e); } }
function resetTimed(e) {
  const t = timingOf(e), fixed = (l) => (l ?? []).filter((m) => m.kind === 'offset').map((m) => ({ t: m.offset, from: null }));
  e.begins = fixed(t.begin); e.ends = fixed(t.end);
  e.interval = e.lastInterval = null; e.upTo = -Infinity; e.ran = false; e.turn = -1;
}

// ---- listeners of our own (`begin="button.click"`)

function wireEvents(e) {
  for (const [target, type, f] of e.wired ?? []) removeInner(target, type, f);
  e.wired = [];
  const t = timingOf(e), wire = (m, list) => {
    if (m.kind !== 'event') return;
    const target = m.id === null ? smilTarget(e)?.self : elementById(e, m.id)?.self, type = { begin: 'beginEvent', end: 'endEvent' }[m.event] ?? m.event;
    if (!target) return;
    const f = () => addMoment(e, list, m.offset);
    addInner(target, type, f); e.wired.push([target, type, f]);
  };
  for (const m of t.begin) wire(m, 'begins');
  for (const m of t.end ?? []) wire(m, 'ends');
}
const addInner = (target, type, f) => rApply(EventTarget.prototype.addEventListener, target, [type, f]), removeInner = (target, type, f) => rApply(EventTarget.prototype.removeEventListener, target, [type, f]);
/** An event or a script gave a moment, `offset` from now. */
function addMoment(e, list, offset) {
  const c = e.clockOf;
  if (!c) return;
  const now = timeNow(c);
  playUntil(c, now, true);
  if (list === 'ends' && !e.interval?.begun) return;
  e[list].push({ t: now + offset, from: null, given: now });
  momentsChanged(e, now);
  smilSample(c, now);
}

// ---- from interval to interval

const sortMoments = (l) => l.sort((a, b) => a.t - b.t);
/** When the interval that begins at `b` ends; null = it cannot be. */
function endFor(e, b) {
  const t = timingOf(e);
  let end = Infinity;
  if (t.end !== null && (t.end.length > 0 || e.ends.length > 0)) {
    const later = e.ends.filter((x) => x.t > b || (x.t === b && e.lastInterval?.e !== b));
    if (later.length > 0) end = later.reduce((m, x) => Math.min(m, x.t), Infinity);
    // Every end is in the past, and nothing can bring another.
    else if (e.ends.length > 0 && t.end.every((m) => m.kind === 'offset')) return null;
  } else if (e.ends.length > 0) for (const x of e.ends) if (x.t >= b && x.t < end) end = x.t;
  const d = activeTime(t, b, end);
  return d === Infinity ? d : atMost(b + d);
}
function nextInterval(e) {
  const t = timingOf(e);
  e.interval = null;
  if (t.restart === 'never' && e.ran) return;
  sortMoments(e.begins);
  let after = e.upTo;
  for (let guard = 0; guard < 1000; guard++) {
    const last = e.lastInterval, x = e.begins.find((m) => m.t > after || (m.t === after && !(last && last.b === last.e && last.b === m.t)));
    if (x === undefined) return;
    const end = endFor(e, x.t);
    if (end === null) return;
    // The first interval has to be seen at least in part.
    if (last === null && end <= 0 && !(end === 0 && x.t === 0)) { after = end > after ? end : x.t + 1e-9; continue; }
    if (last !== null && end === x.t && x.t === after && x.t === last.e && last.b === x.t) { after = x.t + 1e-9; continue; }
    e.interval = { b: x.t, e: end, begun: false };
    tellDependents(e);
    return;
  }
}
/** The moments of an element changed: its interval may be another one now. */
function momentsChanged(e) {
  const i = e.interval;
  if (i?.begun) {
    const end = endFor(e, i.b) ?? i.b;
    if (end !== i.e) { i.e = end; tellDependents(e); }
    return;
  }
  const old = i ? [i.b, i.e] : null;
  if (i) e.interval = null;
  const t = timingOf(e);
  if (t.restart === 'never' && e.ran) return;
  nextInterval(e);
  if (old && !e.interval) tellDependents(e);
}
let telling = 0;
/** The elements whose `begin` or `end` names this one. */
function tellDependents(e, only = e.clockOf ? [...e.clockOf.timed] : []) {
  const name = hAttr(e.id, 'id');
  if (!name || telling > 40) return;
  telling++;
  try {
    for (const x of only) {
      const t = timingOf(x);
      let changed = false;
      for (const [list, moments] of [['begins', t.begin], ['ends', t.end ?? []]]) {
        moments.forEach((m, k) => {
          if (m.kind !== 'sync' || m.id !== name) return;
          const i = e.interval, at = i === null ? Infinity : m.edge === 'begin' ? i.b : i.e;
          const here = x[list].find((y) => y.from === e && y.item === k && (i === null ? !y.settled : y.interval === i || !y.settled));
          if (at === Infinity) { if (here && here.interval === i) { x[list].splice(x[list].indexOf(here), 1); changed = true; } return; }
          const when = atMost(at + m.offset);
          if (here) { here.interval = i; if (here.t !== when) { here.t = when; changed = true; } } else { x[list].push({ t: when, from: e, item: k, interval: i, settled: false }); changed = true; }
        });
      }
      if (changed && x !== e) momentsChanged(x); else if (changed) x.again = true;
    }
  } finally { telling--; }
}
/** An interval is over: what it gave to the others stays. */
function settle(e) { for (const x of e.clockOf?.timed ?? []) for (const l of [x.begins, x.ends]) for (const y of l) if (y.from === e && y.interval === e.interval) y.settled = true; }

/** Plays everything that happens up to the time `t`. */
function playUntil(c, t, live) {
  // (Elements that begin each other again and again, all in the same moment, do not go on for ever.)
  let moment = -1, same = 0;
  for (let guard = 0; guard < 4000; guard++) {
    let first = null, when = Infinity, what = '';
    for (const e of c.timed) {
      const i = e.interval;
      if (i === null) continue;
      if (!i.begun) { if (i.b < when || (i.b === when && what === 'restart')) { first = e; when = i.b; what = 'begin'; } continue; }
      if (i.e < when || (i.e === when && what === 'begin')) { first = e; when = i.e; what = 'end'; }
      if (timingOf(e).restart === 'always') { const n = nextBegin(e, i.b); if (n < when) { first = e; when = n; what = 'restart'; } }
      for (const n = nextTurn(e, i); n.at < when; ) { first = e; when = n.at; what = 'repeat'; break; }
    }
    if (first === null || when > t) return;
    if (when !== moment) { moment = when; same = 0; } else if (++same > 100 + 4 * c.timed.size) return;
    const e = first, i = e.interval;
    if (what === 'begin') { i.begun = true; e.ran = true; e.turn = 0; c.events.push([e, 'beginEvent', 0, i]); } else if (what === 'repeat') { e.turn++; c.events.push([e, 'repeatEvent', e.turn, i]); tellRepeat(e, i, e.turn); } else {
      if (what === 'restart') { i.e = when; tellDependents(e); }
      c.events.push([e, 'endEvent', 0, i]);
      settle(e);
      e.lastInterval = i; e.upTo = i.e; e.interval = null; e.lastTurn = e.turn;
      // (What is over is not needed any more.)
      if (live && e.begins.length > 40) e.begins = e.begins.filter((m) => m.t >= i.b || m.from === null && m.given === undefined);
      if (live && e.ends.length > 40) e.ends = e.ends.filter((m) => m.t >= i.b);
      nextInterval(e);
    }
    if (e.again) { e.again = false; if (!e.interval) nextInterval(e); else momentsChanged(e); }
  }
}
const nextBegin = (e, b) => { let n = Infinity; for (const m of e.begins) if (m.t > b && m.t < n) n = m.t; return n; };
/** The next time when the simple duration begins again. */
function nextTurn(e, i) { const d = timingOf(e).dur; if (d === Infinity || !(d > 0)) return { at: Infinity }; const at = i.b + d * (e.turn + 1); return { at: at < i.e ? at : Infinity }; }
function tellRepeat(e, i, n) {
  const name = hAttr(e.id, 'id');
  for (const x of e.clockOf.timed) {
    const t = timingOf(x), d = timingOf(e).dur;
    let changed = false;
    for (const [list, moments] of [['begins', t.begin], ['ends', t.end ?? []]]) for (const m of moments) if (m.kind === 'repeat' && n > 0 && m.count === n && (m.id === null ? smilTarget(x) === e : m.id === name)) { x[list].push({ t: i.b + n * d + m.offset, from: null }); changed = true; }
    if (changed) momentsChanged(x);
  }
}
/** Goes to another time (`setCurrentTime`). */
function seekClock(c, t) {
  const was = new Map([...c.timed].map((e) => [e, e.interval?.begun ? [e.interval.b, e.turn] : null])), back = t < c.seen;
  c.events = [];
  if (back) {
    for (const e of c.timed) {
      const given = (l) => l.filter((m) => m.given !== undefined && m.given <= t), b = given(e.begins), n = given(e.ends);
      resetTimed(e);
      e.begins.push(...b); e.ends.push(...n);
    }
    for (const e of c.timed) nextInterval(e);
  }
  playUntil(c, t, false);
  c.events = [];
  // Only the difference between before and after is told.
  for (const e of c.timed) {
    const i = e.interval?.begun ? e.interval : null, old = was.get(e);
    if (old && !i) c.events.push([e, 'endEvent', 0]);
    else if (!old && i) c.events.push([e, 'beginEvent', 0]);
    else if (old && i && old[0] !== i.b) c.events.push([e, 'endEvent', 0], [e, 'beginEvent', 0]);
  }
}

// ---- what is seen

function smilSample(c, t, seek = false) {
  stillThere(c);
  if (seek) seekClock(c, t); else playUntil(c, t, true);
  c.seen = t;
  if (c.events.length > 0) {
    const l = c.events.filter(([e, type], i, all) => type !== 'repeatEvent' || all[i + 1]?.[0] !== e || all[i + 1][1] !== type);
    c.events = [];
    addTimer(() => { for (const [e, type, detail] of l) if (testsPass(e)) tellTime(e, type, detail); }, 0, false, []); }
  const layers = new Map();
  for (const e of c.timed) {
    const i = e.interval?.begun ? e.interval : null, last = e.lastInterval;
    if ((!i && !(last && timingOf(e).freeze)) || !testsPass(e)) continue;
    const target = smilTarget(e);
    if (target === null) continue;
    const k = i ?? last, d = timingOf(e).dur, local = (i ? t : last.e) - k.b;
    let turn = d === Infinity ? 0 : Math.floor(local / d + 1e-9), p = d === Infinity ? 0 : local / d - turn;
    if (!i && d !== Infinity && turn > 0 && p < 1e-9) { turn--; p = 1; }
    const what = e.local === 'animateMotion' ? ' motion' : hAttr(e.id, 'attributeName');
    if (what === null) continue;
    if (!layers.has(target)) layers.set(target, new Map());
    const m = layers.get(target), name = what === 'xlink:href' ? 'href' : what;
    if (!m.has(name)) m.set(name, []);
    m.get(name).push({ e, b: k.b, p: Math.max(0, Math.min(1, p)), turn });
  }
  const touched = new Map();
  for (const [target, names] of layers) {
    const out = new Map();
    for (const [name, list] of names) {
      // Those that began later are on top.
      list.sort((x, y) => x.b - y.b || (hOrder(x.e.id, y.e.id) ?? 0));
      const v = name === ' motion' ? motionOf(target, list) : valueOfAll(target, name, list);
      if (v !== null) out.set(name, v);
    }
    touched.set(target, out);
  }
  for (const target of new Set([...c.touched.keys(), ...touched.keys()])) showSmil(target, touched.get(target) ?? null);
  c.touched = touched;
  smilSoon(c);
}
/** Gives the values to those who ask (`animVal`, `getComputedStyle`, boxes) and to the page engine. */
function showSmil(target, values) {
  let attrs = null, css = null;
  const before = target.smil ?? null;
  for (const [name, v] of values ?? []) { if (name === ' motion') continue; if (isCssName(target, name)) (css ??= new Map()).set(name, v); else (attrs ??= new Map()).set(name, v); }
  const motion = values?.get(' motion');
  target.motion = motion && motion !== null ? motion : undefined;
  target.smil = attrs ?? undefined;
  if (css) { for (const [k, v] of css) if (SMIL_BOTH.has(k)) (target.smil ??= new Map()).set(k, v); }
  if (target.motion || target.hadMotion) { const t = target.motion ? `matrix(${target.motion.join(' ')}) ${attrs?.get('transform') ?? hAttr(target.id, 'transform') ?? ''}`.trimEnd() : attrs?.get('transform') ?? null; target.hadMotion = !!target.motion; if (target.shownMotion !== t) { target.shownMotion = t; hAnimatedAttr(target.id, 'transform', t); } }
  for (const [k, v] of attrs ?? []) if (before?.get(k) !== v && !(k === 'transform' && target.motion)) hAnimatedAttr(target.id, k, v);
  for (const k of before?.keys() ?? []) if (!target.smil?.has(k) && !(k === 'transform' && target.motion)) hAnimatedAttr(target.id, k, null);
  const text = css === null ? '' : [...css].map(([k, v]) => `${k}: ${v}`).join('; ');
  if ((target.smilText ?? '') !== text) { target.smilText = text; target.smilCss = css ?? undefined; if (animationParts !== null && target.animated) animationParts.show(target); else hAnimated(target.id, text); }
}
/** (Properties that our own boxes and lengths read as attributes.) */
const SMIL_BOTH = new Set(['stroke-width', 'display', 'visibility']);
function tellTime(e, type, detail) {
  const ev = makeEvent(win.TimeEvent, type, {});
  S(ev).detail = detail; S(ev).view = docState(e).view ?? null;
  dispatch(e, e.self, ev);
}
/** The next sample: at the next frame while something moves, else when something begins. */
function smilSoon(c) {
  if (c.timer !== null) { timers.delete(c.timer); c.timer = null; }
  if (c.paused || c.start === null || S(win).dead) return;
  let next = Infinity, moving = false;
  for (const e of c.timed) {
    const i = e.interval;
    if (i === null) continue;
    if (!i.begun) next = Math.min(next, i.b);
    else { next = Math.min(next, i.e, nextBegin(e, i.b)); if (e.local !== 'set' && timingOf(e).dur !== Infinity) moving = true; }
  }
  if (!moving && next === Infinity) return;
  const now = hNow(), frameAt = (Math.floor(now / 16) + 1) * 16, at = moving ? frameAt : Math.max(frameAt, Math.ceil((c.start + next * 1000) / 16) * 16);
  if (!(at - now < 2 ** 31)) return;
  const id = addTimer(() => { c.timer = null; smilSample(c, timeNow(c)); }, at - now, false, []), x = timers.get(id);
  if (!x) return;
  c.timer = id;
  x.at = Math.round(x.at); x.frame = true; planTimer(x.at, x);
}
/** The element that an animation changes. */
function smilTarget(e) { if (e.targetAt !== X.version) { e.targetAt = X.version; e.targetNow = findSmilTarget(e); } return e.targetNow; }
function findSmilTarget(e) {
  const h = svgAttr(e, 'href');
  if (h !== null) return h.startsWith('#') ? ((t) => (t !== null && t.ns === SVG ? t : null))(elementById(e, h.slice(1))) : null;
  const up = hParent(e.id), p = up === null || hKind(up) !== ELEMENT ? null : S(wrap(up));
  return p !== null && p.ns === SVG ? p : null;
}
/** `requiredExtensions`, `systemLanguage`, its own and of what is around it */
function testsPass(e) { if (e.testsAt !== X.version) { e.testsAt = X.version; e.testsNow = allTestsPass(e); } return e.testsNow; }
function allTestsPass(e) {
  for (let x = e; ;) { if (!testPasses(x)) return false; const up = hParent(x.id); if (up === null || hKind(up) !== ELEMENT) return true; x = S(wrap(up)); if (x.ns !== SVG) return true; }
}
function testPasses(e) {
  const need = hAttr(e.id, 'requiredExtensions'), lang = hAttr(e.id, 'systemLanguage');
  if (need !== null && asciiTrim(need) !== '') return false;
  if (lang === null) return true;
  const mine = win.navigator.languages.map(lower);
  return lang.split(',').map((x) => lower(asciiTrim(x))).some((x) => x !== '' && mine.some((m) => m === x || m.startsWith(`${x}-`) || x.startsWith(`${m}-`)));
}
/** An attribute of a timed element changed. */
function smilChanged(e, local) {
  const c = e.clockOf;
  if (!c) return;
  if (['begin', 'end', 'dur', 'repeatCount', 'repeatDur', 'min', 'max', 'restart', 'fill'].includes(local)) {
    const now = timeNow(c);
    if (local === 'begin' || local === 'end') {
      const t = timingOf(e), list = local === 'begin' ? 'begins' : 'ends';
      e[list] = [...e[list].filter((m) => m.given !== undefined), ...((local === 'begin' ? t.begin : t.end) ?? []).filter((m) => m.kind === 'offset').map((m) => ({ t: m.offset, from: null }))];
      wireEvents(e);
      for (const x of c.timed) if (x.interval) tellDependents(x, [e]);
      const i = e.interval;
      // What begins from now on; what has begun goes on until its new end.
      if (local === 'begin' && i?.begun && !e[list].some((m) => m.t === i.b) && e[list].some((m) => m.t > now)) { c.events.push([e, 'endEvent', 0]); settle(e); e.lastInterval = { ...i, e: now }; e.upTo = now; nextInterval(e); } else if (local === 'begin' && !i) { if (e.lastInterval === null || e[list].some((m) => m.t >= e.upTo)) nextInterval(e); } else momentsChanged(e);
    } else momentsChanged(e);
  }
  if (local === 'href' || local === 'id') wireEvents(e);
  smilSample(c, timeNow(c));
}

// ---- values

/** Is the attribute a property of CSS on this element? */
const isCssName = (target, name) => smilSpec(target, name) === null && (CSS_ANIMATED.has(name) || name.startsWith('--'));
const CSS_ANIMATED = new Set(('alignment-baseline baseline-shift clip clip-path clip-rule color color-interpolation color-interpolation-filters cursor direction display dominant-baseline fill fill-opacity fill-rule filter flood-color flood-opacity font ' +
  'font-family font-size font-size-adjust font-stretch font-style font-variant font-weight image-rendering letter-spacing lighting-color marker marker-end marker-mid marker-start mask mask-type opacity overflow paint-order pointer-events ' +
  'shape-rendering stop-color stop-opacity stroke stroke-dasharray stroke-dashoffset stroke-linecap stroke-linejoin stroke-miterlimit stroke-opacity stroke-width text-anchor text-decoration text-rendering unicode-bidi vector-effect ' +
  'visibility white-space word-spacing writing-mode').split(' '));
for (const k of CSS_ANIMATED) KNOWN_CSS.add(k);
for (const k of ['d', 'x', 'y', 'cx', 'cy', 'r', 'rx', 'ry']) KNOWN_CSS.add(k);
/** Properties of the shape of an SVG element, for `getComputedStyle`, when the style sheets do not know them. */
function shapeStyle(e, k) {
  if (k === 'd') { if (e.local !== 'path') return null; const s = pathSteps(e.smil?.get('d') ?? hAttr(e.id, 'd') ?? ''); return s.length === 0 ? 'none' : `path("${pathText(s)}")`; }
  if (!SHAPE_STYLE.has(k) || !SHAPE_STYLE_OF.has(e.local)) return null;
  const spec = smilSpec(e, k);
  if (spec === null || (spec.kind !== 'L')) return null;
  const t = e.smil?.get(k) ?? hAttr(e.id, k), l = t === null ? null : readLength(t);
  if (l === null || (spec.positive && l.n < 0)) return k === 'rx' || k === 'ry' || k === 'width' || k === 'height' ? 'auto' : '0px';
  return l.u === '%' ? `${floatText(l.n)}%` : `${floatText(Math.fround(inPixels(l, e, spec.mode)))}px`;
}
const SHAPE_STYLE = new Set(['x', 'y', 'cx', 'cy', 'r', 'rx', 'ry', 'width', 'height']), SHAPE_STYLE_OF = new Set(['svg', 'rect', 'circle', 'ellipse', 'image', 'foreignObject', 'use']);
/** What an attribute holds, by its name in the page; null = we do not know it. */
function smilSpec(target, name) {
  const known = (X.smilSpecs ??= new Map()), key = `${target.local} ${name}`;
  let s = known.get(key);
  if (s !== undefined) return s;
  s = null;
  if (name === 'points' && (target.local === 'polyline' || target.local === 'polygon')) s = POINTS;
  else if (name === 'class') s = CLASS_NAME;
  else if (name === 'd' && target.local === 'path') s = { prop: 'd', attr: 'd', kind: 'D' };
  else if (name === 'path' && target.local === 'textPath') s = { prop: 'path', attr: 'path', kind: 'D' };
  else {
    const { classes, tags } = svgPlan();
    for (let c = classes.get(tags[target.local]); c && s === null; c = classes.get(c.parent)) s = c.props.find((p) => p.attr === name) ?? null;
  }
  known.set(key, s);
  return s;
}
const cssOf = (target, name) => { const v = hStyle(target.id, name) || hAttr(target.id, name); return v ? v : ''; };
/** A way to count with the values of an attribute: `read(text)` → numbers and what else is in it (null = it cannot be mixed),
 * `write(numbers, like)` → text. */
function smilKind(target, name, spec) {
  if (spec === null) return null;
  const list = (read, write) => ({ read, write });
  const px = (l, mode) => inPixels(l, target, mode);
  switch (spec.kind ?? 'points') {
    case 'L': return { read: (t) => { const l = readLength(t); return l === null ? null : { n: [px(l, spec.mode)], u: [l.u] }; }, write: (n, u) => lengthText(lengthIn(n[0], u[0], target, spec.mode)) };
    case '*w': case '*h': return { read: (t) => { const l = lengthsOf(t); return l === null ? null : { n: l.map((x) => px(x, spec.mode)), u: l.map((x) => x.u) }; }, write: (n, u) => n.map((x, i) => lengthText(lengthIn(x, u[i] ?? '', target, spec.mode))).join(' ') };
    case 'N': return list((t) => { const n = spec.attr === spec.prop ? [oneNumber.exec(t)] : [twoNumbers.exec(t)]; const m = n[0]; if (m === null) { const q = spec.prop === 'offset' ? oneLength.exec(t) : null; return q && q[2] === '%' ? { n: [+q[1] / 100] } : null; } return { n: spec.attr === spec.prop ? [+m[1]] : [+m[1], +(m[2] ?? m[1])] }; }, (n) => n.map(shortNumber).join(' '));
    case 'I': return list((t) => { const m = twoNumbers.exec(t); return m === null ? null : { n: spec.attr === spec.prop ? [+m[1]] : [+m[1], +(m[2] ?? m[1])] }; }, (n) => n.map((x) => `${Math.round(x)}`).join(' '));
    case '*n': return list((t) => { const n = numbersOf(t); return n === null ? null : { n }; }, (n) => n.map(shortNumber).join(' '));
    case 'R': return list((t) => { const n = numbersOf(t); return n === null || n.length !== 4 ? null : { n }; }, (n) => n.map(shortNumber).join(' '));
    case 'A': return { read: (t) => { const a = angleOf(t); return a === null ? null : { n: [a.n * ANGLES[a.u]], u: [a.u] }; }, write: (n, u) => shortNumber(n[0] / ANGLES[u[0]]) + u[0] };
    case 'E': if (spec.attr === 'orient') return smilKind(target, name, { kind: 'A' }); return null;
    case 'points': return list((t) => { const p = SVG_KINDS.point.read(t); return p === null ? null : { n: p.flat() }; }, (n) => n.map(shortNumber).join(' '));
    case 'D': return { read: (t) => { const all = pathSteps(t), s = plainCommands(all); return s.length === 0 ? null : { n: s.flatMap((x) => x.values), shape: s.map((x) => x.type).join(''), small: all.map((x) => x.type !== 'Z' && x.type !== x.type.toUpperCase()) }; }, write: (n, u, shape, small) => { let i = 0; return [...shape].map((c) => { const k = PATH_COUNTS[c], v = n.slice(i, i + k); i += k; if (c === 'A') { v[0] = Math.abs(v[0]); v[1] = Math.abs(v[1]); v[3] = v[3] >= 0.5 ? 1 : 0; v[4] = v[4] >= 0.5 ? 1 : 0; } return { type: c, values: v }; }).map(fromHere(small)).map(({ type, values }) => [type, ...values.map(shortNumber)].join(' ')).join(' '); } };
    default: return null;
  }
}
/** Says some of the steps again from where the path is ("c" for "C"). */
function fromHere(small) {
  let x = 0, y = 0, bx = 0, by = 0;
  return ({ type: T, values: w }, k) => {
    const ox = x, oy = y;
    if (T === 'Z') { x = bx; y = by; } else if (T === 'H') [x] = w; else if (T === 'V') [y] = w; else { x = w[w.length - 2]; y = w[w.length - 1]; }
    if (T === 'M') { bx = x; by = y; }
    if (!small?.[k]) return { type: T, values: w };
    return { type: lower(T), values: T === 'H' ? [w[0] - ox] : T === 'V' ? [w[0] - oy] : T === 'A' ? [...w.slice(0, 5), w[5] - ox, w[6] - oy] : w.map((n, i) => n - (i % 2 ? oy : ox)) };
  };
}
/** Text for a number between two others: not more digits than a `float` has. */
const shortNumber = (n) => `${+(+n).toPrecision(9)}`;
function lengthIn(pixels, u, target, mode) { const k = unitInPixels(u, target, mode); return k > 0 ? { n: Math.fround(pixels / k), u } : { n: Math.fround(pixels), u: '' }; }
/** The steps of a path from the corner of the page, each with its own letter. */
function plainCommands(steps) {
  let x = 0, y = 0, bx = 0, by = 0;
  return steps.map(({ type, values: v }) => {
    const T = type.toUpperCase();
    let w = v.slice();
    if (type !== T) { if (T === 'H') w[0] += x; else if (T === 'V') w[0] += y; else if (T === 'A') { w[5] += x; w[6] += y; } else w = v.map((n, i) => n + (i % 2 ? y : x)); }
    if (T === 'Z') { x = bx; y = by; } else if (T === 'H') [x] = w; else if (T === 'V') [y] = w; else { x = w[w.length - 2]; y = w[w.length - 1]; }
    if (T === 'M') { bx = x; by = y; }
    return { type: T, values: w };
  });
}
/** `from`, `to`, `by`, `values`, `keyTimes` … of an animation: what stays the same while it runs; null = it is in error. */
function movesOf(e) {
  if (e.movesAt !== X.version) {
    e.movesAt = X.version;
    e.movesNow = readMoves(e);
    if (e.movesNow) { e.movesNow.sum = asciiTrim(hAttr(e.id, 'additive') ?? '') === 'sum'; e.movesNow.again = asciiTrim(hAttr(e.id, 'accumulate') ?? '') === 'sum'; }
  }
  return e.movesNow;
}
function readMoves(e) {
  const a = (n) => hAttr(e.id, n), values = a('values'), from = a('from'), to = a('to'), by = a('by'), isSet = e.local === 'set';
  let list, how;
  if (isSet) { if (to === null) return null; list = [to]; how = 'values'; } else if (values !== null) {
    list = values.split(';').map(asciiTrim);
    if (list.length > 1 && list[list.length - 1] === '') list.pop();
    if (list.length === 1 && list[0] === '') return { list: [''], how: 'values', mode: 'discrete', times: null, splines: null };
    how = 'values';
  } else if (to !== null) { list = from !== null ? [from, to] : [to]; how = from !== null ? 'from-to' : 'to'; } else if (by !== null) { list = from !== null ? [from, by] : [by]; how = from !== null ? 'from-by' : 'by'; } else return null;
  let mode = asciiTrim(a('calcMode') ?? '');
  if (!['discrete', 'linear', 'paced', 'spline'].includes(mode)) mode = e.local === 'animateMotion' ? 'paced' : 'linear';
  if (isSet) mode = 'discrete';
  const count = how === 'values' ? list.length : 2;
  const numbers = (t) => { const l = t.split(';').map(asciiTrim); if (l[l.length - 1] === '') l.pop(); return l.map((x) => (oneNumber.test(x) ? +x : NaN)); };
  let times = null, splines = null;
  const points = e.local === 'animateMotion' && a('keyPoints') !== null ? numbers(a('keyPoints')) : null, n = points ? points.length : count;
  if (a('keyTimes') !== null && mode !== 'paced' && !isSet) {
    times = numbers(a('keyTimes'));
    if (times.length === 0 || times.some((x, i) => !(x >= 0 && x <= 1) || (i > 0 && x < times[i - 1])) || times[0] !== 0 || ((mode !== 'discrete') && times.length > 1 && times[times.length - 1] !== 1)) return null;
    if (times.length !== n) return null;
  }
  if (mode === 'spline') {
    if (a('keySplines') === null) return null;
    const t = a('keySplines').split(';').map(asciiTrim);
    if (t[t.length - 1] === '') t.pop();
    splines = t.map(numbersOf);
    if (splines.some((x) => x === null || x.length !== 4 || x.some((v) => !(v >= 0 && v <= 1)))) return null;
    if (splines.length !== (times ? times.length : n) - 1) return null;
  }
  return { list, how, mode, times, splines, points };
}
/** Which two values, and where between them: [index, part]. */
function smilPlace(m, n, p, lengths = null) {
  if (n === 1) return [0, 0];
  if (m.mode === 'discrete') { if (m.times) { let i = m.times.length - 1; while (i > 0 && m.times[i] > p + 1e-9) i--; return [i, 0]; } return [Math.min(n - 1, Math.floor(p * n + 1e-9)), 0]; }
  if (m.mode === 'paced' && lengths) {
    const total = lengths.reduce((s, x) => s + x, 0);
    if (total > 0) { let d = p * total; for (let i = 0; i < lengths.length; i++) { if (d <= lengths[i] || i === lengths.length - 1) return [i, lengths[i] > 0 ? Math.min(1, d / lengths[i]) : 0]; d -= lengths[i]; } }
    return p >= 1 ? [n - 2, 1] : [0, 0];
  }
  let i, k;
  if (m.times) { i = m.times.length - 2; while (i > 0 && m.times[i] > p) i--; const a = m.times[i], b = m.times[i + 1]; k = b > a ? (p - a) / (b - a) : 1; } else { i = Math.min(n - 2, Math.floor(p * (n - 1))); k = p * (n - 1) - i; }
  k = Math.max(0, Math.min(1, k));
  if (m.splines) k = smilBezier(m.splines[i], k);
  return [i, k];
}
function smilBezier([x1, y1, x2, y2], p) {
  if (p <= 0 || p >= 1) return p <= 0 ? 0 : 1;
  const f = (a, b, t) => ((1 - 3 * b + 3 * a) * t + (3 * b - 6 * a)) * t * t + 3 * a * t;
  let low = 0, high = 1, t = p;
  for (let i = 0; i < 50; i++) { const d = f(x1, x2, t) - p; if (Math.abs(d) < 1e-10) break; if (d > 0) high = t; else low = t; t = (low + high) / 2; }
  return f(y1, y2, t);
}
const distance = (a, b) => Math.hypot(...a.map((x, i) => x - (b[i] ?? 0)));

/** The value that all the animations of one attribute make together; null = none of them works. */
function valueOfAll(target, name, list) {
  const spec = smilSpec(target, name), css = isCssName(target, name);
  if (spec === null && !css && hAttr(target.id, name) === null) return null;
  let under = css ? null : svgAttr(target, name), some = false;
  if (!css && spec?.kind === 'T') return transformOfAll(target, name, list, under);
  const base = () => (css ? under ?? cssOf(target, name) : under ?? (spec === null ? '' : firstText(spec)));
  for (const x of list) {
    if (x.e.local === 'animateTransform') continue;
    const m = movesOf(x.e);
    if (m === null) continue;
    const v = css ? cssValue(target, name, x, m, base) : attrValueOf(target, name, spec, x, m, base);
    if (v !== null) { under = v; some = true; }
  }
  return some ? (css && COLORS.test(name) ? roundColor(under) : under) : null;
}
/** How an attribute is when nobody said it. */
function firstText(spec) {
  if (spec.kind === 'L') return lengthText(spec.initial);
  if (spec.kind === 'R') return '0 0 0 0';
  if (spec.kind === 'E') return spec.attr === 'orient' ? '0' : spec.words[spec.initial - 1] ?? '';
  return spec.initial === undefined || spec.initial === null ? '' : `${spec.initial}`;
}
function attrValueOf(target, name, spec, x, m, base) {
  const kind = smilKind(target, name, spec), { p, turn } = x, { sum, again } = m;
  let texts = m.list;
  const plain = () => {
    // Values with nothing between them: one after another.
    if (m.how === 'by' || m.how === 'from-by') return null;
    if (m.how === 'to') return smilPlace({ mode: 'discrete', times: m.mode === 'discrete' ? m.times : null }, 2, p)[0] > 0 || spec?.kind === undefined ? texts[0] : base();
    if (m.mode !== 'discrete' && !m.times) return texts[Math.max(0, Math.ceil(p * texts.length - 1e-9) - 1)];
    const [i, k] = smilPlace(m, texts.length, p);
    return texts[Math.min(texts.length - 1, m.mode !== 'discrete' && m.times && k >= 0.5 ? i + 1 : i)];
  };
  if (spec?.positive) { const bad = (t) => { const l = readLength(t); return l === null || l.n < 0; }; if (m.how !== 'by' && texts.length === 1 && bad(texts[0])) return null; }
  if (kind === null) { const v = plain(); return v === null || (spec?.kind === 'E' && spec.words.indexOf(v) < 0) || (spec?.kind === 'B' && v !== 'true' && v !== 'false') || (spec?.kind === 'P' && aspectOf(v) === null) ? null : v; }
  const values = m.values ?? texts.map(kind.read);
  // (Units that depend on something else are looked at each time.)
  if (values.every((v) => v !== null && (v.u ?? []).every((u) => Object.hasOwn(PIXELS, u) || Object.hasOwn(ANGLES, u)))) m.values = values;
  if (spec.attr === 'orient' && values.includes(null) && texts.every((t, i) => values[i] !== null || /^auto(?:-start-reverse)?$/.test(asciiTrim(t)))) return plain();
  if (values.includes(null)) {
    // (An empty path may be one of the values.)
    if (spec.kind === 'D' && m.how !== 'by' && m.how !== 'from-by') return sum && plain() === '' ? base() : plain();
    return null;
  }
  let l = values;
  const alike = (a, b) => a.n.length === b.n.length && a.shape === b.shape, add = (a, b, k = 1) => ({ ...b, n: b.n.map((v, i) => v * k + (a.n[i] ?? 0)), u: b.u ?? a.u });
  if (m.how === 'to') {
    const b = kind.read(base());
    if (m.mode === 'discrete' || b === null || !alike(b, l[0])) return plain();
    const k = smilPlace(m.mode === 'paced' ? { mode: 'linear' } : m, 2, p), q = k[0] > 0 ? 1 : k[1], s = q < 0.5 ? b : l[0];
    return kind.write(b.n.map((v, i) => v + (l[0].n[i] - v) * q), s.u, s.shape, s.small);
  }
  if (m.how === 'by') l = [{ ...l[0], n: l[0].n.map(() => 0) }, l[0]];
  else if (m.how === 'from-by') { if (!alike(l[0], l[1])) return null; l = [l[0], add(l[0], l[1])]; }
  for (let i = 1; i < l.length; i++) if (!alike(l[0], l[i])) { const v = plain(); return v; }
  const [i, k] = smilPlace(m, l.length, p, m.mode === 'paced' ? l.slice(1).map((v, j) => distance(v.n, l[j].n)) : null);
  const a = l[i], b = l[Math.min(i + 1, l.length - 1)];
  let out = { ...(k > 0.5 ? b : a), small: k > 0 ? b.small : a.small, n: a.n.map((v, j) => v + (b.n[j] - v) * k) };
  if (again && turn > 0) out = add(out, l[l.length - 1], turn);
  if (sum || m.how === 'by') { const b0 = kind.read(base()); if (b0 !== null && alike(b0, out)) out = add(b0, out); else if (b0 !== null || m.how === 'by') { if (m.how === 'by' && spec.kind === 'D') return null; } }
  if (spec.positive) out.n = out.n.map((v) => Math.max(0, v));
  return kind.write(out.n, out.u, out.shape, out.small);
}
const COLORS = /^(?:fill|stroke|color|stop-color|flood-color|lighting-color)$/;
/** A colour with its fractions, and as `getComputedStyle` writes it. */
const smilColor = (v) => hCColor(v, 0, 0, 0, 1)?.slice(0, 4) ?? null, exactColor = (c) => `rgba(${c.slice(0, 3).map((x) => +(x * 255).toFixed(5)).join(', ')}, ${+c[3].toFixed(5)})`;
function roundColor(v) { const c = smilColor(v); if (c === null) return v; const n = c.map((x) => Math.max(0, Math.min(1, x))), b = n.slice(0, 3).map((x) => Math.round(x * 255)).join(', '); return n[3] >= 1 ? `rgb(${b})` : `rgba(${b}, ${+n[3].toFixed(3)})`; }
/** Properties of CSS: counted like those of `element.animate()`; colours without rounding. */
function cssValue(target, name, x, m, base) {
  const { p, turn } = x, { sum, again } = m, colors = COLORS.test(name);
  const said = (t) => {
    const v = asciiTrim(t).replace(/\\(?:([0-9a-f]{1,6})[ \t\n]?|(.))/gi, (_, h, c) => (h ? String.fromCodePoint(Math.min(0x10ffff, parseInt(h, 16)) || 0xfffd) : c)), w = lower(v);
    if (w === 'inherit') { const up = hParent(target.id); return (up !== null && hKind(up) === ELEMENT ? cssOf(S(wrap(up)), name) : '') || ''; }
    if (colors && w === 'currentcolor') return target.smilCss?.get('color') ?? (hStyle(target.id, 'color') || 'rgb(0, 0, 0)');
    return v;
  };
  let l = m.said;
  if (l === undefined) {
    l = m.list.map(said);
    if (l.some((v) => v === '' || /[;{}]/.test(v))) l = null;
    else if (colors && l.some((v) => smilColor(v) === null) && l.some((v) => smilColor(v) === null && !/^(?:none|context-|url\()/i.test(v))) l = null;
    else if (/opacity$/.test(name) && l.some((v) => !/^[+-]?[\d.]+(?:e[+-]?\d+)?%?$/i.test(v))) l = null;
    if (!m.list.some((v) => /inherit|current/i.test(v))) m.said = l;
  }
  if (l === null) return null;
  const paint = colors && l.some((v) => smilColor(v) === null), plain = !colors && l.every((v) => oneNumber.test(v));
  const numbers = colors ? !paint : l.every((v) => /\d/.test(v));
  const mix = colors ? (a, b, k) => { const c = smilColor(a), d = smilColor(b); return c === null || d === null ? (k < 0.5 ? a : b) : exactColor(c.map((v, i) => v + (d[i] - v) * k)); } : (a, b, k) => (plain && oneNumber.test(a) ? shortNumber(+a + (b - a) * k) : animationKit().mix(name, a, b, k));
  const add = colors ? (a, b) => { const c = smilColor(a), d = smilColor(b); return c === null || d === null ? b : exactColor(c.map((v, i) => (i < 3 ? v + d[i] : Math.max(v, d[i])))); } : (a, b) => (!numbers ? b : plain && oneNumber.test(a) ? shortNumber(+a + +b) : animationKit().add(name, a, b));
  const step = { mode: 'discrete', times: m.mode === 'discrete' ? m.times : null };
  if (m.how === 'to') {
    const b = base();
    if (b === '' || !numbers || m.mode === 'discrete') return b === '' || smilPlace(step, 2, p)[0] > 0 ? l[0] : b;
    const k = smilPlace(m.mode === 'paced' ? { mode: 'linear' } : m, 2, p);
    return mix(b, l[0], k[0] > 0 ? 1 : k[1]);
  }
  if (!numbers) { if (m.how === 'by' || m.how === 'from-by') return null; return l[Math.min(l.length - 1, smilPlace(step, l.length, p)[0])]; }
  if (m.how === 'by') { const zero = colors ? 'rgb(0, 0, 0)' : l[0].replace(/[+-]?[\d.]+(?:e[+-]?\d+)?/gi, '0'); l = [zero, l[0]]; }
  else if (m.how === 'from-by') l = [l[0], add(l[0], l[1])];
  const size = (a, b) => (colors ? distance(smilColor(a).slice(0, 3), smilColor(b).slice(0, 3)) : Math.abs(parseFloat(a) - parseFloat(b)) || 0);
  const [i, k] = smilPlace(m, l.length, p, m.mode === 'paced' ? l.slice(1).map((v, j) => size(l[j], v)) : null);
  let v = k === 0 ? l[i] : mix(l[i], l[Math.min(i + 1, l.length - 1)], k);
  if (again && turn > 0) for (let n = 0; n < Math.min(turn, 1000); n++) v = add(v, l[l.length - 1]);
  if (sum || m.how === 'by') { const b = base(); if (b !== '') v = add(b, v); }
  return v;
}

// ---- <animateTransform>, <animateMotion>

function transformOfAll(target, name, list, text) {
  let some = false;
  for (const { e, p, turn } of list) {
    if (e.local !== 'animateTransform' && e.local !== 'set') continue;
    const m = movesOf(e);
    if (m === null || e.local === 'set') continue;
    const type = asciiTrim(hAttr(e.id, 'type') ?? 'translate'), t = Object.hasOwn(TRANSFORMS, type) && type !== 'matrix' ? TRANSFORMS[type] : 0;
    if (t === 0) continue;
    const read = (v) => { const n = numbersOf(v); if (n === null || !TRANSFORM_COUNTS[t].includes(n.length)) return null; return t === 2 ? [n[0], n[1] ?? 0] : t === 3 ? [n[0], n[1] ?? n[0]] : t === 4 ? [n[0], n[1] ?? 0, n[2] ?? 0] : n; };
    let l = (m.values ??= m.list.map(read)), { sum } = m;
    if (l.includes(null)) continue;
    const zero = l[0].map(() => 0);
    if (m.how === 'to') l = [zero, l[0]];
    else if (m.how === 'by') { l = [zero, l[0]]; sum = true; }
    else if (m.how === 'from-by') l = [l[0], l[0].map((v, i) => v + l[1][i])];
    const far = (a, b) => (t === 4 ? Math.abs(a[0] - b[0]) : distance(a, b)), [i, k] = smilPlace(m, l.length, p, m.mode === 'paced' ? l.slice(1).map((v, j) => far(v, l[j])) : null), b = l[Math.min(i + 1, l.length - 1)];
    let n = l[i].map((v, j) => v + (b[j] - v) * k);
    if (m.again && turn > 0) n = n.map((v, j) => v + l[l.length - 1][j] * turn);
    // (Scales that are added are multiplied with what is there: "by" begins from nothing.)
    if (t === 3 && m.how === 'by') n = n.map((v) => v + 1);
    const one = `${TRANSFORM_NAMES[t]}(${n.map(shortNumber).join(' ')})`;
    text = sum ? `${text ?? ''} ${one}`.trimStart() : one;
    some = true;
  }
  return some ? text : null;
}
/** The matrix that <animateMotion> puts before the transform of its target. */
function motionOf(target, list) {
  let out = null;
  for (const { e, p, turn } of list) {
    const path = motionPath(e), moves = path === null ? movesOf(e) : pathMoves(e), points = hAttr(e.id, 'keyPoints');
    if (moves === null) continue;
    let x, y, angle = 0, end, sum = asciiTrim(hAttr(e.id, 'additive') ?? '') === 'sum';
    if (path !== null) {
      const total = hTrace(path, 0), where = pathPlace(e, path, moves, p, points, total);
      if (where === null) continue;
      [x, y, angle] = where; end = hTrace(path, 1, total);
    } else {
      const read = (v) => { const n = numbersOf(v); return n !== null && n.length === 2 ? n : null; };
      let l = moves.list.map(read);
      if (l.includes(null)) continue;
      if (moves.how === 'to') l = [[0, 0], l[0]]; else if (moves.how === 'by') { l = [[0, 0], l[0]]; sum = true; } else if (moves.how === 'from-by') l = [l[0], [l[0][0] + l[1][0], l[0][1] + l[1][1]]];
      const lengths = l.slice(1).map((v, j) => distance(v, l[j])), total = lengths.reduce((s, v) => s + v, 0);
      let i, k;
      if (points !== null) {
        const q = keyPoint(moves, p);
        if (q === null) continue;
        [i, k] = smilPlace({ mode: 'paced' }, l.length, q, lengths);
      } else [i, k] = smilPlace(moves, l.length, p, moves.mode === 'paced' ? lengths : null);
      const b = l[Math.min(i + 1, l.length - 1)];
      x = l[i][0] + (b[0] - l[i][0]) * k; y = l[i][1] + (b[1] - l[i][1]) * k;
      // The way it goes: of the piece it is on, or of the one that brought it there.
      let j = moves.mode === 'discrete' ? Math.max(0, i - 1) : Math.min(i, l.length - 2);
      while (j > 0 && !(lengths[j] > 0)) j--;
      const u = l[Math.max(0, j)], w = l[Math.min(j + 1, l.length - 1)];
      angle = total > 0 ? Math.atan2(w[1] - u[1], w[0] - u[0]) : 0; end = l[l.length - 1];
    }
    if (asciiTrim(hAttr(e.id, 'accumulate') ?? '') === 'sum' && turn > 0) { x += end[0] * turn; y += end[1] * turn; }
    const r = asciiTrim(hAttr(e.id, 'rotate') ?? ''), turned = r === 'auto' ? angle * 180 / Math.PI : r === 'auto-reverse' ? angle * 180 / Math.PI + 180 : oneNumber.test(r) ? +r : 0;
    let t = [1, 0, 0, 1, x, y];
    if (turned !== 0) t = mulMatrix(t, turnMatrix(turned));
    out = sum && out !== null ? mulMatrix(out, t) : t;
  }
  return out;
}
/** The path along which something moves: `<mpath>` first, then `path`; null = none. */
function motionPath(e) {
  for (const c of hChildren(e.id)) {
    const [ns, , local] = hName(c) ?? [];
    if (ns !== SVG || local !== 'mpath') continue;
    const h = svgAttr(S(wrap(c)), 'href'), t = h !== null && h.startsWith('#') ? elementById(e, h.slice(1)) : null;
    return t !== null && SHAPES.has(t.local) ? throughPath(shapePath(t), transformOf(t)) : '';
  }
  return hAttr(e.id, 'path');
}
const throughPath = (d, m) => (m === SAME_MATRIX ? d : pathText(plainSteps(pathSteps(d)).map(({ type, values: v }) => ({ type, values: v.flatMap((_, i) => (i % 2 ? [] : throughFlat(m, v[i], v[i + 1]))) }))));
function pathMoves(e) {
  let mode = asciiTrim(hAttr(e.id, 'calcMode') ?? '');
  if (!['discrete', 'linear', 'paced', 'spline'].includes(mode)) mode = 'paced';
  return movesFrom(e, mode);
}
/** `keyTimes`, `keyPoints`, `keySplines` of something that moves along a path. */
function movesFrom(e, mode) {
  const numbers = (n) => { const t = hAttr(e.id, n); if (t === null) return null; const l = t.split(';').map(asciiTrim); if (l[l.length - 1] === '') l.pop(); return l.map((x) => (oneNumber.test(x) ? +x : NaN)); };
  const points = numbers('keyPoints'), times = mode === 'paced' ? null : numbers('keyTimes');
  if (points !== null && (points.length === 0 || points.some((x) => !(x >= 0 && x <= 1)) || (times !== null && times.length !== points.length))) return null;
  if (times !== null && (times.length === 0 || times[0] !== 0 || times.some((x, i) => !(x >= 0 && x <= 1) || (i > 0 && x < times[i - 1])) || (mode !== 'discrete' && times.length > 1 && times[times.length - 1] !== 1))) return null;
  let splines = null;
  if (mode === 'spline') {
    splines = (hAttr(e.id, 'keySplines') ?? '').split(';').map(asciiTrim).filter((x) => x !== '').map(numbersOf);
    if (splines.length === 0 || splines.some((x) => x === null || x.length !== 4 || x.some((v) => !(v >= 0 && v <= 1)))) return null;
    if (times !== null && splines.length !== times.length - 1) return null;
  }
  return { list: [], how: 'path', mode, times, splines, points };
}
/** How far along, from `keyPoints`; null = they are in error. */
function keyPoint(m, p) {
  const { points } = m;
  if (!points || points.length === 0 || points.some((x) => !(x >= 0 && x <= 1))) return null;
  const [i, k] = smilPlace(m.mode === 'paced' ? { ...m, mode: 'linear', times: m.times } : m, points.length, p);
  return points[i] + (points[Math.min(i + 1, points.length - 1)] - points[i]) * k;
}
function pathPlace(e, path, m, p, points, total) {
  const at = (d) => hTrace(path, 1, d);
  if (pathSteps(path).length === 0) return null;
  if (points !== null) { const q = keyPoint(m, p); return q === null ? null : at(q * total); }
  if (m.mode === 'paced') return at(p * total);
  // Each step of the path takes the same time (or what `keyTimes` says).
  const steps = plainSteps(pathSteps(path)), ends = steps.map((s, i) => (i === 0 ? 0 : hTrace(pathText(steps.slice(0, i + 1)), 0)));
  if (m.times !== null && m.times.length !== ends.length) return null;
  const [i, k] = smilPlace(m, ends.length, p);
  if (m.mode === 'discrete') { let begin = [0, 0], here = begin; for (const s of steps.slice(0, i + 1)) { if (s.type === 'Z') here = begin; else here = s.values.slice(-2); if (s.type === 'M') begin = here; } return [...here, at(ends[i])[2]]; }
  return at(ends[i] + (ends[Math.min(i + 1, ends.length - 1)] - ends[i]) * k);
}

// ---- what scripts can ask

lazy('TimeEvent', () => {
  class TimeEvent extends Event {
    constructor(type, init = undefined) { if (!trustedEvent) illegal(); super(type, init); }
    get view() { return S(this).view ?? null; }
    get detail() { return S(this).detail ?? 0; }
    initTimeEvent(typeArg, viewArg = null, detailArg = 0) { if (arguments.length < 1) few(1, arguments.length); const s = S(this); this.initEvent(typeArg); s.view = viewArg; s.detail = detailArg | 0; }
  }
  idl(TimeEvent);
});
const animationMembers = () => ({
  get targetElement() { return smilTarget(E(this))?.self ?? null; },
  getStartTime() { const e = E(this), i = timedNow(e) ? e.interval : null; if (!i) fail('InvalidStateError', 'The animation has no interval'); return asFloat(i.b); },
  getCurrentTime() { const c = timedNow(E(this)); return c ? Math.fround(timeNow(c)) : 0; },
  getSimpleDuration() { const d = timingOf(E(this)).dur; if (d === Infinity) fail('NotSupportedError', 'The duration is not known'); return Math.fround(d); },
  beginElement() { const e = E(this); if (timedNow(e)) addMoment(e, 'begins', 0); }, beginElementAt(offset) { if (arguments.length < 1) few(1, arguments.length); const e = E(this), n = float(offset); if (timedNow(e)) addMoment(e, 'begins', n); },
  endElement() { const e = E(this); if (timedNow(e)) addMoment(e, 'ends', 0); }, endElementAt(offset) { if (arguments.length < 1) few(1, arguments.length); const e = E(this), n = float(offset); if (timedNow(e)) addMoment(e, 'ends', n); },
});
/** Its clock, brought up to date. */
function timedNow(e) { if (connected(e)) smilArrived(e, false); const c = e.clockOf ?? null; if (c) stillThere(c); return c; }
const clockMembers = () => ({
  pauseAnimations() { const c = clockAround(E(this)); if (c.paused) return; c.at = timeNow(c); c.paused = true; if (c.start === null) c.start = hNow(); c.seen ??= 0; smilSample(c, c.at); },
  unpauseAnimations() { const c = clockAround(E(this)); if (!c.paused) return; c.paused = false; c.start = hNow() - c.at * 1000; smilSample(c, timeNow(c)); },
  animationsPaused() { return clockAround(E(this)).paused; },
  getCurrentTime() { const e = E(this), c = clockAround(e); if (c.start === null && connected(e) && docState(e).animates) c.start = hNow(); return Math.fround(timeNow(c)); },
  setCurrentTime(seconds) {
    if (arguments.length < 1) few(1, arguments.length);
    const c = clockAround(E(this)), t = Math.max(0, float(seconds));
    c.seen ??= 0;
    c.at = t;
    if (c.start !== null) c.start = hNow() - t * 1000;
    if (c.start !== null || c.paused) smilSample(c, t, true);
  },
});
