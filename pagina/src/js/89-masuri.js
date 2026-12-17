// What the user waits for, as sites measure it: when something is first seen (Paint Timing), when the largest thing is
// (Largest Contentful Paint), how long the page needs to answer a press (Event Timing).

// ---- Event Timing: `event`, `first-input`, `performance.eventCounts`, `interactionCount`

/** The state of this window: the number of the last interaction, what each pointer and key is doing, entries that wait for a frame. */
const io = { id: 100 + (new Uint8Array(hRandom(1))[0] << 4), count: 0, pointers: new Map(), keys: new Map(), key: 0, wait: [], log: [], first: false, timer: 0 };
const countsOfEvents = new Map([...TIMED_EVENTS].map((k) => [k, 0]));
const interaction = () => { io.count++; return (io.id += 7); };
/** An event that comes from the user is dispatched, and the time is taken (10-evenimente.js, `dispatch`). */
function timedDispatch(s, target, event, override) {
  const e = S(event), { input } = X, w = windowOf(s) ?? win, { api } = S(w), near = e.relatedTarget ?? null, d = api.document;
  // Whom the document sees as the target: the host of a shadow tree; nobody, when the event has not left that tree.
  const seen = !X.shadowsUsed ? target : near !== null && retarget(near, d) === retarget(target, d) ? null : retarget(target, d);
  e.timed = true;
  e.time = Math.min(e.time, api.moment(input.at));
  input.shown = undefined;
  const from = hNow(), good = dispatch(s, target, event, override);
  api.eventDone({ name: e.type, at: input.at, from, to: hNow(), shown: input.shown, cancelable: e.cancelable, target: seen, pointer: e.pointerId, key: e.code || e.key, passedOn: e.passedOn });
  return good;
}
/** `x`: one event that everybody has heard. `x.id` = its interaction (0 = none); `x.held` = not told yet, its end is not known. */
function eventDone(x) {
  countsOfEvents.set(x.name, countsOfEvents.get(x.name) + 1);
  x.id = 0; x.held = false;
  const p = io.pointers.get(x.pointer);
  switch (x.name) {
    case 'pointerdown':
      if (p?.down) { p.down.id = interaction(); p.down.held = false; }
      io.pointers.set(x.pointer, { down: x, id: 0 });
      x.held = true;
      break;
    case 'pointerup': if (p?.down) { x.id = p.id = p.down.id = interaction(); p.down.held = false; p.down = null; } break;
    case 'pointercancel': if (p?.down) p.down.held = false; io.pointers.delete(x.pointer); break;
    // (A label hands its click on: that is not another press.)
    case 'click': if (!x.passedOn) x.id = x.pointer === -1 ? io.key : p?.id ?? 0; break;
    case 'keydown': x.id = io.key = interaction(); io.keys.set(x.key, x.id); break;
    case 'keypress': x.id = io.key; break;
    case 'keyup': x.id = io.keys.get(x.key) ?? 0; io.keys.delete(x.key); break;
  }
  io.wait.push(x);
  if (io.timer !== 0 && timers.has(io.timer)) return;
  // The end is when the next frame is drawn: after the callbacks of `requestAnimationFrame`.
  const now = hNow(), at = Math.round((Math.floor(now / 16) + 1) * 16) + 0.75, t = timers.get((io.timer = addTimer(eventsShown, at - now, false, [])));
  if (t) { t.at = at; planTimer(at, t); }
}
function eventsShown() {
  const now = hNow(), ready = [];
  io.timer = 0;
  for (const x of io.wait) x.time ??= Math.max(0, Math.round(((x.shown ?? now) - x.at) / 8) * 8);
  io.wait = io.wait.filter((x) => x.held || (ready.push(x), false));
  for (const x of ready) {
    const entry = (type) => brand(oCreate(PerformanceEventTiming.prototype), { name: x.name, type, start: performanceNow(x.at), time: x.time, from: performanceNow(x.from), to: performanceNow(x.to), cancelable: x.cancelable, node: x.target === null ? null : new WeakRef(x.target), id: x.id, selector: x.target === null ? '' : pathOf(x.target) });
    if (!io.first && x.id > 0) { io.first = true; putEntry(entry('first-input')); }
    if (x.time < 16) continue;
    const hear = [...observers].filter((w) => w.types.has('event') && x.time >= (w.least ?? 104));
    if (x.time < 104 && hear.length === 0) continue;
    const e = entry('event');
    if (x.time >= 104) { if (io.log.length < 150) io.log.push(e); else dropped.event = (dropped.event ?? 0) + 1; }
    for (const w of hear) give(w, [e]);
  }
}
/** An element as a selector: what is left of it when it is gone. */
function pathOf(n) {
  const out = [];
  for (let s = branded(n) ? S(n) : null; s && s.k === ELEMENT; ) {
    const id = hAttr(s.id, 'id'), up = hParent(s.id), tag = win.CSS.escape(s.ns === HTML ? upper(s.local) : s.local);
    out.unshift(id ? `${tag}#${win.CSS.escape(id)}` : up === null || hKind(up) !== ELEMENT || ['body', 'html'].includes(s.local) ? tag : `${tag}:nth-child(${hChildren(up).filter((c) => hKind(c) === ELEMENT).indexOf(s.id) + 1})`);
    if (s.local === 'body' || up === null || hKind(up) !== ELEMENT) break;
    s = S(wrap(up));
  }
  return out.join(' > ');
}
/** An entry names its element only while the page shows it. */
const shownNode = (ref) => { const n = ref?.deref?.() ?? null; return n !== null && (!branded(n) || S(n).id === undefined || (connected(S(n)) && docState(S(n)) === S(document) && alive_(S(document)) && !rootState(S(n)).host)) && !S(win).dead ? n : null; };
class PerformanceEventTiming extends PerformanceEntry {
  constructor() { illegal(); }
  get processingStart() { return S(this).from; }
  get processingEnd() { return S(this).to; }
  get cancelable() { return S(this).cancelable; }
  get target() { return shownNode(S(this).node); }
  get targetSelector() { return S(this).selector; }
  get interactionId() { return S(this).id; }
  toJSON() { const s = S(this); return { name: s.name, entryType: s.type, startTime: s.start, duration: s.time, processingStart: s.from, processingEnd: s.to, cancelable: s.cancelable, interactionId: s.id, targetSelector: s.selector }; }
}
class EventCounts {
  constructor() { illegal(); }
  get size() { S(this); return countsOfEvents.size; }
  get(key) { S(this); return countsOfEvents.get(str(key)); }
  has(key) { S(this); return countsOfEvents.has(str(key)); }
  entries() { S(this); return countsOfEvents.entries(); }
  keys() { S(this); return countsOfEvents.keys(); }
  values() { S(this); return countsOfEvents.values(); }
  forEach(callback, thisArg = undefined) { S(this); if (arguments.length < 1) few(1, arguments.length); if (typeof callback !== 'function') throw new TypeError('not a function'); for (const [k, v] of countsOfEvents) rApply(callback, thisArg, [v, k, this]); }
}
oDefine(EventCounts.prototype, Symbol.iterator, { value: EventCounts.prototype.entries, writable: true, configurable: true });

// ---- Largest Contentful Paint

/** `seen`: the blocks of text and the pictures that have been looked at (each counts once); `key`: how the page was at the last look;
 *  `spent`: how long all the looks have taken. */
const largest = { seen: new Set(), best: 0, key: '', spent: 0, log: [] };
class LargestContentfulPaint extends PerformanceEntry {
  constructor() { illegal(); }
  get renderTime() { return S(this).render; }
  get loadTime() { return S(this).load; }
  get size() { return S(this).size; }
  get id() { return S(this).id; }
  get url() { return S(this).url; }
  get element() { return shownNode(S(this).node); }
  get paintTime() { return S(this).render; }
  get presentationTime() { S(this); return null; }
  toJSON() { const s = S(this); return { name: s.name, entryType: s.type, startTime: s.start, duration: 0, renderTime: s.render, loadTime: s.load, size: s.size, id: s.id, url: s.url, paintTime: s.render, presentationTime: null }; }
}
const ENOUGH = 250;
const hasPainted = (name) => entryList.some((e) => S(e).type === 'paint' && S(e).name === name);
const anyPicture = (v) => v !== null && /\burl\(|\bimage-set\(/i.test(v);
/** The page engine has drawn a frame of this window; `content` = with more than colours, as far as it knows. */
function frameDrawn(content) {
  const d = S(document), root = document.documentElement;
  if (S(win).dead || root === null) return;
  const first = !hasPainted('first-contentful-paint'), over = S(win).pressed || (X.userScrolled && win === X.windows[0]) || largest.spent > ENOUGH;
  if (!first && over) return;
  const at = performanceNow();
  if (!content) { paintEntry('first-paint', at); return; }
  const key = `${X.version} ${X.brought ?? 0}`;
  if (key === largest.key) return;
  largest.key = key;
  // (Nothing to see after so much looking: whoever waits for it waits no longer.)
  if (first && largest.spent > 4 * ENOUGH) { paintEntry('first-paint', at); paintEntry('first-contentful-paint', at); return; }
  const now = hNow();
  // (A page engine that does not say where things are knows better by itself.)
  if (hRects(S(root).id).length === 0) { if (first) { paintEntry('first-paint', at); paintEntry('first-contentful-paint', at); } return; }
  const [width, height] = S(win).api.viewSize(), clear = new Map();
  /** Does it show at all (it or what is around it may be transparent)? */
  const shows = (id) => {
    if (id === null || hKind(id) !== ELEMENT) return true;
    let v = clear.get(id);
    if (v === undefined) clear.set(id, (v = hStyle(id, 'opacity') !== '0' && shows(hParent(id))));
    return v;
  };
  const visible = (id) => !/^(?:hidden|collapse)$/.test(hStyle(id, 'visibility') ?? '') && shows(id);
  /** The part of these rectangles (x, y, width, height, …) that is in the window: [left, top, right, bottom], or null. */
  const inView = (r) => {
    let b = null;
    for (let i = 0; i < r.length; i += 4) {
      const l = Math.max(0, r[i]), t = Math.max(0, r[i + 1]), x = Math.min(width, r[i] + r[i + 2]), y = Math.min(height, r[i + 1] + r[i + 3]);
      if (x <= l || y <= t) continue;
      b = b === null ? [l, t, x, y] : [Math.min(b[0], l), Math.min(b[1], t), Math.max(b[2], x), Math.max(b[3], y)];
    }
    return b;
  };
  const list = hPaintable(d.id, false), blocks = new Map(), pictures = [];
  let content_ = false;
  for (let i = 0; i < list.length; i += 2) {
    const id = list[i], kind = list[i + 1];
    if (kind === 1) {
      let box = hParent(id);
      while (box !== null && hKind(box) === ELEMENT && /^(?:inline|contents)$/.test(hStyle(box, 'display') ?? '')) box = hParent(box);
      if (box === null || (!first && largest.seen.has(box)) || !visible(hParent(id))) continue;
      const b = inView(hTextRects(id, 0, hData(id).length));
      if (b === null) continue;
      content_ = true;
      if (over) break;
      if (largest.seen.has(box) || unseenText(hParent(id))) continue;
      const u = blocks.get(box);
      blocks.set(box, u === undefined ? b : [Math.min(u[0], b[0]), Math.min(u[1], b[1]), Math.max(u[2], b[2]), Math.max(u[3], b[3])]);
      continue;
    }
    const s = S(wrap(id));
    if (kind === 8) { if (first && !content_ && (s.self.value ?? '') !== '' && visible(id) && inView(hRects(id)) !== null) content_ = true; continue; }
    const im = s.image ?? s.poster;
    if (kind === 2 || kind === 3 ? !im?.done || im.broken || !im.w : kind === 4 ? !drawsOn(s) : false) continue;
    const r = hRects(id), b = visible(id) ? inView(r) : null;
    if (b === null) continue;
    content_ = true;
    if (over) break;
    if ((kind === 2 || kind === 3) && !largest.seen.has(`${id} ${im.url}`)) pictures.push([id, im, b, r]);
  }
  if (first) {
    let colours = content_;
    if (!content_) {
      const more = hPaintable(d.id, true);
      for (let i = 0; i < more.length && !content_; i += 2) if (visible(more[i]) && (more[i] === S(root).id || hParent(more[i]) === S(root).id || inView(hRects(more[i])) !== null)) { colours = true; if (more[i + 1] === 6) content_ = true; }
    }
    if (colours) paintEntry('first-paint', at);
    if (content_) paintEntry('first-contentful-paint', at);
  }
  if (!over) {
    let best = null;
    const offer = (size, o) => { if (size > largest.best && (best === null || size > best.size)) best = { size, ...o }; };
    for (const [id, b] of blocks) { largest.seen.add(id); offer((b[2] - b[0]) * (b[3] - b[1]), { id, url: '', load: 0 }); }
    for (const [id, im, b, r] of pictures) {
      largest.seen.add(`${id} ${im.url}`);
      const all = r[2] * r[3], area = (b[2] - b[0]) * (b[3] - b[1]);
      // (The background of everything is not what the user waits for.)
      if (area >= width * height) continue;
      // A picture drawn larger than it is counts by its own size.
      offer(all > im.w * im.h ? Math.round(((area * im.w * im.h) / all) * 1000) / 1000 : area, { id, url: im.url, load: im.at ?? 0 });
    }
    if (best !== null) {
      largest.best = best.size;
      const e = brand(oCreate(LargestContentfulPaint.prototype), { name: '', type: 'largest-contentful-paint', start: at, time: 0, render: at, load: best.load, size: best.size, id: hAttr(best.id, 'id') ?? '', url: best.url, node: new WeakRef(wrap(best.id)) });
      if (largest.log.length < 150) largest.log.push(e);
      tellObservers(e);
    }
  }
  largest.spent += hNow() - now;
}
/** Letters without a colour are not seen, unless something else draws them. */
const unseenText = (id) => /^(?:transparent|rgba\(.*,\s*0(?:\.0+)?\))$/.test(hStyle(id, 'color') ?? '') && /^(?:none)?$/.test(hStyle(id, 'text-shadow') ?? '') && /^(?:0px.*)?$/.test(hStyle(id, '-webkit-text-stroke') ?? hStyle(id, '-webkit-text-stroke-width') ?? '');
const drawsOn = (s) => !!s.context || !!s.givenAway;
if (!frame?.worker) {
  idl(PerformanceEventTiming);
  idl(EventCounts);
  idl(LargestContentfulPaint);
  const eventCounts = brand(oCreate(EventCounts.prototype), {});
  member(Performance, { get eventCounts() { S(this); return eventCounts; }, get interactionCount() { S(this); return io.count; } });
}
