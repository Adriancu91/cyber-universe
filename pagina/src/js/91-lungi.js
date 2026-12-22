// What keeps the user waiting, as sites measure it: long animation frames (`long-animation-frame`: which script, called by whom, for how
// long) and long tasks (`longtask`). The time is taken wherever the browser calls a script of the page: `hWork(0)` before, `left` after.
// Only what takes long costs more than that.

const LONG = 50, SHOWN = 5;
/** The invokers that belong to the drawing of a frame. */
const DRAWS = new Set(['FrameRequestCallback', 'ResizeObserverCallback']);

/** Calls a function of the page from a task of the browser: its errors are reported, its promise jobs run. `kind` = its name for sites. */
function callPage(f, self, args, kind) {
  const at = X.depth === 0 ? hWork(0) : 0;
  X.depth++;
  try { rApply(f, self, args); } catch (x) { reportException(x, homeOf(f)); }
  cleanUp();
  if (at !== 0) left(at, 'user-callback', kind, f, win);
}
/** A script that the browser has called is over, its promise jobs too. `who` = the name of who called it, or the target of an event of
 *  the type `what`; `f` = the function, or the address of a file; `w` = the window it was called for. */
function left(at, type, who, f, w, what) {
  const now = hWork(1), l = X.slow;
  l.count++;
  if (now - at < SHOWN) return;
  const [, style, layout, pause] = hWork(2);
  l.scripts.push({ at, now, type, who: typeof who === 'string' ? who : `${invokerName(who)}.on${what}`, f, w, style, layout, pause, n: l.count, draws: X.early !== undefined || DRAWS.has(who) });
}
/** The target of an event, by name: `IMG#logo`, `IMG[src="a.png"]`, `Window`. */
function invokerName(x) {
  const s = branded(x) ? S(x) : null;
  if (s?.k === ELEMENT) {
    const id = hAttr(s.id, 'id'), src = hAttr(s.id, 'src'), tag = s.ns === HTML ? upper(s.local) : s.local;
    return id ? `${tag}#${id}` : src ? `${tag}[src="${src}"]` : tag;
  }
  for (let p = x; p !== null && p !== undefined; p = Object.getPrototypeOf(p)) { const d = oGetDesc(p, Symbol.toStringTag); if (typeof d?.value === 'string') return d.value; }
  return s?.api !== undefined ? 'Window' : 'EventTarget';
}
/** The browser settles a promise that the page may wait for: `name` = by which function, `from` = an error made where the page called it. */
function settling(name, good, from) { if (X.depth === 0) X.slow.settled = { name, good, from, w: win, at: hNow() }; }
/** The user has done something, and a script hears of it. */
function sawInput(e) { const { inputs } = X.slow; if (inputs.push([hNow(), e.time]) > 50) inputs.shift(); }

/** The window above this one, or null; the highest one that the scripts of this window can reach ("nearest same-origin root"). */
const windowAbove = (w) => { const s = S(w); return s.frame ? docState(s.frame).view ?? s.parent : null; };
const canReach = (a, b) => a === b || reaches(S(S(a).api.document), S(S(b).api.document));
function slowRoot(w) { let best = w; for (let p = windowAbove(w); p; p = windowAbove(p)) if (canReach(p, w)) best = p; return best; }
const isAbove = (a, b) => { for (let p = windowAbove(b); p; p = windowAbove(p)) if (p === a) return true; return false; };

if (!frame) {
  const slow = X.slow, open = new Map();
  /** Does a callback of `requestAnimationFrame` wait there? `due` = only one whose time has come. */
  const framesWait = (root, due = Infinity) => { for (const t of timers.values()) if (t.frame && t.at < due && !S(t.win).dead && slowRoot(t.win) === root) return t; return null; };
  /** When the drawing of this frame began (short callbacks tell nobody), or null. */
  const begun = (st) => st.render ?? (X.frameNow > st.at ? X.frameNow : null);
  /** Is this frame still to come: its callbacks have not run, or not all of them? */
  const goesOn = (root, st, now) => framesWait(root, begun(st) === null ? Infinity : now) !== null;
  /** The next look at the frames that are not over. */
  const closeSoon = () => {
    if (slow.timer && timers.has(slow.timer)) return;
    const now = hNow(), at = Math.round((Math.floor(now / 16) + 1) * 16) + 0.9, t = timers.get((slow.timer = addTimer(closeFrames, at - now, false, [])));
    if (t) { t.at = at; planTimer(at, t); }
  };
  /** A task with a long script in it is over. */
  hOn('taskEnds', (task, now, changed) => {
    const scripts = slow.scripts, roots = new Map();
    slow.scripts = [];
    for (const x of scripts) { const root = S(x.w).dead ? x.w : slowRoot(x.w), l = roots.get(root); if (l) l.push(x); else roots.set(root, [x]); }
    if (roots.size === 0) return;
    for (const [root, list] of roots) {
      const { w, draws } = list[0], waits = draws ? null : framesWait(root), took = now - task;
      if (S(w).dead || outOfSight(w)) continue;
      if (!draws && !changed && waits === null) {
        // Nothing has to be drawn: only the window that was at work hears of it.
        if (took >= LONG) tellFrame(w, { start: task, end: now, render: 0, look: 0, tasks: [took], scripts: list, count: slow.count - list[0].n + 1, style: 0, layout: 0, paint: now, shown: null });
      } else {
        let st = open.get(root);
        if (!st) open.set(root, (st = { w, since: null, render: null, last: 0, tasks: [], scripts: [], from: Infinity, at: now }));
        st.from = Math.min(st.from, list[0].n - 1, draws ? slow.asked : waits?.count ?? Infinity);
        st.scripts.push(...list);
        if (draws) { if (st.render === null) { st.render = Math.min(task, X.frameNow ?? task, slow.look || task); st.w = w; } st.last = now; } else { st.since ??= task; st.tasks.push(took); st.at = now; }
        st.changed ||= changed;
        closeSoon();
      }
      if (!draws && took >= LONG) tellTask(w, task, now);
    }
  });
  /** Promise jobs that no script has started took long. */
  hOn('jobsRan', (at, style, layout, pause) => {
    const now = hNow(), p = slow.settled !== null && at - slow.settled.at < SHOWN ? slow.settled : null, w = p?.w ?? X.running;
    slow.settled = null;
    if (S(w).dead) return;
    slow.count++;
    hWork(2);
    slow.scripts.push({ at, now, type: p === null || p.good ? 'resolve-promise' : 'reject-promise', who: p === null ? 'Promise.then' : `${p.name}.${p.good ? 'then' : 'catch'}`, f: p?.from, w, style, layout, pause, n: slow.count, draws: false });
  });
  /** A module brought by `import()` has run. */
  hOn('moduleRan', (at, url, w) => { if (branded(w) && S(w).api && !S(w).worker) left(at, 'module-script', shortAddress(url), url, w); });
  /** The page engine has shown the page. */
  slow.shown = () => {
    const now = hNow(), [style, layout] = hWork(4);
    for (const [root, st] of open) if (!goesOn(root, st, now)) close(root, st, now, { style, layout, paint: now });
  };
  /** No picture has come: nothing that shows has changed. */
  function closeFrames() {
    slow.timer = 0;
    const now = hNow();
    let left_ = false;
    for (const [root, st] of open) {
      if (S(root).dead || outOfSight(root)) { open.delete(root); continue; }
      // (The picture may still come.)
      if (goesOn(root, st, now) || (st.changed && (st.tries = (st.tries ?? 0) + 1) < 6)) { left_ = true; continue; }
      const [style, layout] = hWork(4);
      close(root, st, st.last || now, { style, layout, paint: st.last || now });
    }
    if (left_) closeSoon();
  }
  function close(root, st, end, more) {
    open.delete(root);
    const render = begun(st) ?? (slow.look > st.at ? slow.look : end), start = st.since ?? st.render;
    if (S(root).dead || outOfSight(root)) return;
    if (end - start >= LONG) for (const w of new Set([root, ...st.scripts.map((x) => x.w)])) if (!S(w).dead) tellFrame(w, { start, end, render, look: slow.look >= render ? slow.look : Math.max(render, st.last), tasks: st.tasks, scripts: st.scripts, count: Math.max(st.scripts.length, slow.count - Math.min(st.from, slow.count)), ...more, shown: hNow() });
    if (st.render !== null && end - st.render >= LONG) tellTask(st.w, st.render, end);
  }
  function tellFrame(w, d) { const u = slow.inputs.find((x) => x[0] >= d.start - 0.01); S(w).api.slowFrame({ ...d, input: u?.[1] ?? 0 }); }
  /** All the windows of the tab hear of a long task, each as far as it may know whose it was. */
  function tellTask(by, at, now) { const top = topOf(by); for (const w of [...X.windows]) if (!S(w).dead && topOf(w) === top) S(w).api.slowTask(by, at, now); }
  slow.hidden = () => open.clear();
}
const shortAddress = (url) => (/^data:/i.test(url) ? 'data:' : url);

/** Where a function is written, as far as the page may know: [its name, address, place in the text, line, column]. */
function writtenAt(f) {
  if (typeof f === 'string') return ['', X.scriptUrls?.get(f) ?? f, 0, 1, 1];
  const p = f === undefined || f === null ? undefined : newRealm.place(f);
  if (p === undefined) return ['', '', -1, -1, -1];
  const [name, url, at, line, column, made, own] = p;
  if (X.muted.has(url)) return ['', made ? '' : X.scriptUrls?.get(url) ?? url, -1, -1, -1];
  return [name, own || (made ? '' : url), at, line, column];
}
class PerformanceScriptTiming extends PerformanceEntry {
  constructor() { illegal(); }
  get invokerType() { return S(this).invokerType; }
  get invoker() { return S(this).invoker; }
  get executionStart() { return S(this).start; }
  get sourceURL() { return S(this).place[1]; }
  get sourceFunctionName() { return S(this).place[0]; }
  get sourceCharPosition() { return S(this).place[2]; }
  get sourceLine() { return S(this).place[3]; }
  get sourceColumn() { return S(this).place[4]; }
  get pauseDuration() { return S(this).pause; }
  get forcedStyleAndLayoutDuration() { return S(this).style + S(this).layout; }
  get forcedStyleDuration() { return S(this).style; }
  get forcedLayoutDuration() { return S(this).layout; }
  get window() { const w = S(this).home.deref(); return w === undefined || S(w).dead ? null : outside(w); }
  get windowAttribution() { return S(this).whose; }
  toJSON() { return jsonOf(this, ['name', 'entryType', 'startTime', 'duration', 'invokerType', 'invoker', 'executionStart', 'sourceURL', 'sourceFunctionName', 'sourceCharPosition', 'sourceLine', 'sourceColumn', 'pauseDuration', 'forcedStyleAndLayoutDuration', 'forcedStyleDuration', 'forcedLayoutDuration', 'windowAttribution']); }
}
const jsonOf = (x, names) => { S(x); const o = {}; for (const k of names) o[k] = x[k]; return o; };
class PerformanceLongAnimationFrameTiming extends PerformanceEntry {
  constructor() { illegal(); }
  get renderStart() { return S(this).render; }
  get styleAndLayoutStart() { return S(this).look; }
  get styleDuration() { return S(this).style; }
  get layoutDuration() { return S(this).layout; }
  get blockingDuration() { return S(this).blocking; }
  get firstUIEventTimestamp() { return S(this).input; }
  get scripts() { return S(this).scripts; }
  get paintTime() { return S(this).paint; }
  get presentationTime() { return S(this).shown; }
  toJSON() { return { ...jsonOf(this, ['name', 'entryType', 'startTime', 'duration', 'renderStart', 'styleAndLayoutStart', 'styleDuration', 'layoutDuration', 'blockingDuration', 'firstUIEventTimestamp', 'paintTime', 'presentationTime']), scripts: Object.freeze(S(this).scripts.map((x) => x.toJSON())) }; }
}
class TaskAttributionTiming extends PerformanceEntry {
  constructor() { illegal(); }
  get containerType() { return S(this).kind; }
  get containerSrc() { return S(this).src; }
  get containerId() { return S(this).id; }
  get containerName() { return S(this).called; }
  toJSON() { return jsonOf(this, ['name', 'entryType', 'startTime', 'duration', 'containerType', 'containerSrc', 'containerId', 'containerName']); }
}
class PerformanceLongTaskTiming extends PerformanceEntry {
  constructor() { illegal(); }
  get attribution() { return S(this).attribution; }
  toJSON() { return { ...jsonOf(this, ['name', 'entryType', 'startTime', 'duration']), attribution: Object.freeze(S(this).attribution.map((x) => x.toJSON())) }; }
}
/** The long frames that are kept, how many; the long tasks kept for whoever asks later. */
const KEPT = 200;
const longTasks = [];
let longFrames = 0;
if (!frame?.worker) {
  // (Each of them has these four as its own.)
  for (const C of [PerformanceScriptTiming, PerformanceLongAnimationFrameTiming, TaskAttributionTiming, PerformanceLongTaskTiming]) member(C, { get startTime() { return S(this).start; }, get duration() { return S(this).time; }, get name() { return S(this).name; }, get entryType() { return S(this).type; } });
  const at = (t) => (t === 0 ? 0 : performanceNow(t));
  S(win).api.slowFrame = (d) => {
    // (A page in a frame hears only of what has run in it.)
    const top = slowRoot(win) === win, scripts = d.scripts.filter((x) => (top ? S(x.w).dead || canReach(x.w, win) : x.w === win || isAbove(win, x.w))).map((x) => {
      const home = typeof x.f === 'function' ? homeOf(x.f, x.w) : x.w, dead = S(home).dead;
      return brand(oCreate(PerformanceScriptTiming.prototype), {
        name: 'script', type: 'script', start: at(x.at), time: x.now - x.at, invokerType: x.type, invoker: x.who, place: writtenAt(x.f), pause: x.pause, style: x.style, layout: x.layout, home: new WeakRef(home),
        whose: dead || topOf(home) !== topOf(win) ? 'other' : home === win ? 'self' : isAbove(win, home) ? 'descendant' : isAbove(home, win) ? 'ancestor' : 'same-page',
      });
    });
    // What the drawing took is added to the longest task before it.
    const draws = d.render === 0 ? 0 : d.end - d.render, most = Math.max(0, ...d.tasks);
    let blocking = Math.max(0, most + draws - LONG), seen = false;
    for (const t of d.tasks) if (t === most && !seen) seen = true; else blocking += Math.max(0, t - LONG);
    const e = brand(oCreate(PerformanceLongAnimationFrameTiming.prototype), {
      name: 'long-animation-frame', type: 'long-animation-frame', start: at(d.start), time: d.end - d.start, render: at(d.render), look: at(d.look), style: d.style, layout: d.layout, blocking, input: d.input, scripts: Object.freeze(scripts), paint: at(d.paint), shown: d.shown === null ? null : at(d.shown),
    });
    // (The end of the frame and the time of its picture are the same moment, in numbers too.)
    S(e).paint = S(e).start + S(e).time;
    if (longFrames < KEPT) { longFrames++; entryList.push(e); } else dropped['long-animation-frame'] = (dropped['long-animation-frame'] ?? 0) + 1;
    tellObservers(e);
  };
  S(win).api.slowTask = (by, from, now) => {
    const near = canReach(by, win), above = isAbove(by, win), below = isAbove(win, by);
    // Whose frame it was: the one in this page that leads there; that of the window itself, when the page around it may be read.
    let w = by;
    if (!near) { if (below) while (windowAbove(w) !== win) w = windowAbove(w); else w = null; }
    const s = w !== null && S(w).frame && (!near || (windowAbove(w) && canReach(windowAbove(w), win))) ? S(w).frame : null, read = (k) => (s === null ? '' : hAttr(s.id, k) ?? '');
    const e = brand(oCreate(PerformanceLongTaskTiming.prototype), {
      name: by === win ? 'self' : near ? (above ? 'same-origin-ancestor' : below ? 'same-origin-descendant' : 'same-origin') : above ? 'cross-origin-ancestor' : below ? 'cross-origin-descendant' : 'cross-origin-unreachable',
      type: 'longtask', start: at(from), time: Math.max(LONG, Math.round(now - from)),
      attribution: Object.freeze([brand(oCreate(TaskAttributionTiming.prototype), { name: 'unknown', type: 'taskattribution', start: 0, time: 0, kind: s === null ? 'window' : s.local, src: read(s?.local === 'object' ? 'data' : 'src'), id: read('id'), called: read('name') })]),
    });
    if (longTasks.length < KEPT) longTasks.push(e); else dropped.longtask = (dropped.longtask ?? 0) + 1;
    tellObservers(e);
  };
}
