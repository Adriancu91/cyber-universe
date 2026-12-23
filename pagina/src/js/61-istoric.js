// The joint history of a tab (HTML 7.4.1.1 "session history"): the pages that its window and all its frames have shown,
// in one row of steps. Every holder of a window (a frame, a tab) keeps its own entries, each from some step on:
// { step, url, state, doc: the number of its document, text: a page given as text, type, nested: the entries of the
// frames that a page had when it was left }. What lies before and after the page itself is the page engine's.

const newEntry = (step, url, doc, more = {}) => ({ step, url, state: null, doc, nested: null, ...more });
/** The tab of a holder. */
const tabOfHolder = (s) => (s.tab !== undefined ? s : tabOf(docState(s).view));
const heldFrames = (s) => childFrames(S(S(s.frame).api.document));
function eachHolder(s, f) { f(s); if (s.frame && !S(s.frame).dead) for (const c of heldFrames(s)) eachHolder(c, f); }
/** All the steps of a tab, in order. */
function stepsOf(t) {
  const out = new Set(), take = (list) => { for (const e of list) { out.add(e.step); for (const l of e.nested ?? []) take(l); } };
  eachHolder(t, (s) => take(s.hist));
  return [...out].sort((a, b) => a - b);
}
/** The entry that a holder shows at a step. */
const entryAtStep = (hist, step) => { let e = null; for (const x of hist) if (x.step <= step) e = x; return e; };
/** Forgets what lies after the step of now. */
function cutForward(t) {
  const cut = (list) => list.filter((e) => e.step <= t.at).map((e) => { if (e.nested) e.nested = e.nested.map(cut); return e; });
  eachHolder(t, (s) => { s.hist = cut(s.hist); });
  if (X.navUsed) eachHolder(t, (s) => { const { nav } = S(s.frame); if (nav) addTimer(() => nav.prune(), 0, false, []); });
  if (t.kept?.size) dropUnreachable(t);
}
/** A holder shows something new: a step of its own, or in the place of its entry of now. */
function record(s, replace, url, doc, more) {
  const t = tabOfHolder(s), aim = t.was !== undefined && !replace ? t.at : undefined;
  // (While a page of the history is on its way, the new entry comes after the one that is seen; what lies after it is forgotten.)
  if (aim !== undefined) { if (aim > t.was) { eachHolder(t, (x) => { if (x.going?.entry && !x.going.reload) dropGoing(x); }); forgetTravel(t); } else t.at = t.was; }
  if (!replace) { cutForward(t); t.at++; }
  const e = newEntry(replace ? s.entry.step : t.at, url, doc, more); if (replace) e.key = s.entry.key; if (s.entry.doc === doc) e.restoration = s.entry.restoration; const i = replace ? s.hist.indexOf(s.entry) : -1;
  if (i >= 0) s.hist[i] = e; else s.hist.push(e);
  s.entry = e;
  if (aim !== undefined && t.was !== undefined) { t.was = t.at; t.at = aim; }
  if (t.tab) return e;
  // The page engine's buttons count the steps of the frames too.
  if (!replace) hHistoryChanged(0, S(S(t.frame).api.document).url); else if (s === t) hHistoryChanged(1, url);
  return e;
}
/** The step that is `d` steps away from step `from`; undefined = there is none in this tab (here). */
const stepFrom = (t, from, d) => { const steps = stepsOf(t); return steps[steps.findLastIndex((x) => x <= from) + d]; };
/** Back, Forward; false = there is nothing there in this tab (here). */
function moveBy(t, d) {
  const step = d === 0 ? undefined : stepFrom(t, t.at, d);
  if (step === undefined) return false;
  moveTo(t, step);
  return true;
}
/** The pages that were on their way because of the history do not come any more: the step of now is again the one that is seen. */
function forgetTravel(t) {
  if (t.was === undefined) return;
  let any = false;
  eachHolder(t, (s) => { if (s.going?.entry && !s.going.reload) any = true; });
  if (any) return;
  const steps = stepsOf(t), d = steps.indexOf(t.was) - steps.indexOf(t.at);
  t.at = t.was;
  t.was = undefined;
  if (!t.tab && d !== 0) hHistoryChanged(2, S(S(t.frame).api.document).url, d);
}
/** What a holder was waiting for is not wanted any more. */
function dropGoing(s) { if (s.going) { X.frames.delete(s.going.id); s.going.stop?.(); s.going = null; } }
/** Would that step bring pages into the frames, while the page around them stays? */
function bringsPages(t, step) {
  const other = (s) => { const e = entryAtStep(s.hist, step); return e !== null && e.doc !== S(S(s.frame).api.document).id; };
  let any = false;
  if (!other(t)) eachHolder(t, (s) => { if (other(s)) any = true; });
  return any;
}
/** The tab goes to a step of its history. */
function moveTo(t, step) {
  settleTravel(t);
  // The pages that use `navigation` hear of it first; only the first of them can stop it.
  const turns = new Map(), before = [];
  let stopped = false;
  if (X.navUsed) eachHolder(t, (s) => {
    const w = s.frame, { nav } = S(w), e = entryAtStep(s.hist, step);
    if (stopped || !nav || e === null || e === s.entry) return;
    const r = nav.begin({ type: 'traverse', entry: e, url: e.url, same: e.doc === S(S(w).api.document).id, stop: s === t && (e.doc === S(S(w).api.document).id || (userActive() && X.pressedIn === w)) });
    if (r.how === 'stop') { stopped = true; return; }
    if (r.t) { r.t.place = S(w).api.placeNow(); turns.set(s, r.t); if (r.before) before.push([nav, r]); }
  });
  if (stopped) return;
  const go = () => {
  const steps = stepsOf(t), d = steps.indexOf(step) - steps.findLastIndex((x) => x <= t.at);
  const was = t.was ?? t.at;
  t.was = undefined;
  t.at = step;
  const visit = (s) => {
    const e = entryAtStep(s.hist, step), w = s.frame;
    // (Back and then Forward, before the first page has come: nothing has to come.)
    if (e === s.entry && s.going?.entry && !s.going.reload) dropGoing(s);
    if (e !== null && e !== s.entry) {
      // A page that was on its way here is not wanted any more.
      dropGoing(s);
      if (e.doc !== S(S(w).api.document).id) { goEntry(s, e); return; }
      const before = s.entry;
      s.entry = e;
      S(w).api.moved(e, before, turns.get(s));
      if (!S(w).dead) turns.get(s)?.after();
    }
    if (!S(w).dead) for (const c of heldFrames(s)) visit(c);
  };
  visit(t);
  if (!t.tab && d !== 0) hHistoryChanged(2, S(S(t.frame).api.document).url, d);
  // (Until the pages come, the step that is seen is still the one of before.)
  if (t.at === step) { t.was = was; settleTravel(t); }
  };
  if (before.length) { const [[nav, r]] = before; nav.whenAll(r.before, () => { if (!r.t.over) go(); }, (x) => { if (!r.t.over) nav.giveUp(x); }); return; }
  go();
}
/** Has everything come that the history had asked for? */
function settleTravel(t) {
  if (t.was === undefined) return;
  let any = false;
  eachHolder(t, (s) => { if (s.going?.entry && !s.going.reload) any = true; });
  if (!any) t.was = undefined;
}
/** Shows again a page that was left. */
function goEntry(s, e) {
  const kept = s.kept?.get(e.doc);
  if (kept) { showKept(s, e, kept); return; }
  if (s.frame && e.text === undefined && e.url.split(/[?#]/)[0] === 'about:blank') { queueFrame(s, e.url, '', 'text/html', { by: holderDoc(s), entry: e }); return; }
  queueFrame(s, e.url, e.text ?? null, e.type ?? null, { by: e.by ?? holderDoc(s), entry: e });
}
/** Before a page is left for another one: what its frames had stays with its entry. */
function keepNested(s) { if (s.entry && s.entry.doc === S(S(s.frame).api.document).id) s.entry.nested = heldFrames(s).map((c) => c.hist); }
/** The first entries of a frame that came into the page: those it had when the page was left, or an empty page. */
function startHistory(s) {
  const d = docState(s), up = tabHolder(d.view), t = tabOf(d.view), old = d.restored ? up.entry?.nested?.[d.framesMade ?? 0] : undefined;
  d.framesMade = (d.framesMade ?? 0) + 1;
  const doc = S(S(s.frame).api.document).id;
  if (old && old.length) {
    s.hist = old;
    s.entry = entryAtStep(old, t.at) ?? old[0];
    return s.entry;
  }
  s.hist = [(s.entry = newEntry(up.entry?.step ?? t.at, 'about:blank', doc))];
  return null;
}

// ---- pages kept alive ("back / forward cache", HTML 7.4.2.3): a page that was left stops, with its frames and workers:
// its timers stand still (`t.left` = what was left of them), what comes for it from the network waits in `frozen.held`. Going
// back shows it again as it was. Each tab keeps its last pages: `kept`, number of the document → { w, entry }.

const MAX_KEPT = 4;
/** A window with everything that stops together with it. */
function eachInside(w, f) { f(w); for (const x of S(w).workers ?? []) if (x.w && !S(x.w).dead) f(x.w); for (const c of childFrames(S(S(w).api.document))) eachInside(c.frame, f); }
/** Can the page of a tab stay alive? Not while another window can reach it, or while something outside goes on talking to it. */
function mayKeep(t) {
  const d = S(S(t.frame).api.document);
  if (!d.whole || d.failed || d.noStore || (d.feed && !d.feed.over) || t.opener || [X.tab, ...X.tabs].some((x) => x !== t && x.group === t.group)) return false;
  let good = true;
  eachInside(t.frame, (w) => { const s = S(w); if (s.talks > 0 || s.dead || (!s.worker && S(s.api.document).readyState !== 'complete')) good = false; });
  for (const x of X.sockets.values()) if (x.ready !== 3 && topOf(x.window) === t.frame) good = false;
  return good;
}
function freezeWindow(top) {
  eachInside(top, (w) => { const s = S(w); if (!s.worker && !s.dead) dispatch(S(s.api.document), s.api.document, s.api.event('Event', 'freeze', {})); });
  eachInside(top, (w) => { S(w).frozen = { held: [], top }; });
  const now = hNow();
  for (const t of timers.values()) if (S(t.win).frozen?.top === top) { t.left = Math.max(0, t.at - now); t.at = Infinity; }
  X.windows = X.windows.filter((w) => !S(w).frozen);
}
function thawWindow(top) {
  const now = hNow(), held = [];
  eachInside(top, (w) => { const s = S(w); held.push(...s.frozen?.held ?? []); s.frozen = undefined; if (!s.worker) X.windows.push(w); });
  for (const t of timers.values()) if (t.left !== undefined && !S(t.win).frozen) { t.at = now + t.left; t.left = undefined; planTimer(t.at, t); }
  // In the order in which they came.
  held.sort((a, b) => a[0] - b[0]);
  for (const [, f] of held) f();
}
/** Something for a page that is stopped: it waits. `view` = its window. */
function heldFor(view, f) {
  const z = view ? S(view).frozen : undefined;
  if (z === undefined) return false;
  z.held.push([(X.heldCount = (X.heldCount ?? 0) + 1), f]);
  return true;
}
/** The page of a tab is left, but stays. */
function keepPage(t) {
  const w = t.frame, list = (t.kept ??= new Map());
  list.set(S(S(w).api.document).id, { w, entry: t.entry, stands: t.stands, group: t.group, name: t.targetName });
  freezeWindow(w);
  while (list.size > MAX_KEPT) dropKept(t, list.keys().next().value);
}
function dropKept(t, doc) {
  const k = t.kept?.get(doc);
  if (!k) return;
  t.kept.delete(doc);
  eachInside(k.w, (w) => { S(w).frozen = undefined; });
  killWindow(k.w);
}
/** Nobody can come back any more to the pages whose entries are gone. */
function dropUnreachable(t) { for (const doc of [...t.kept?.keys() ?? []]) if (!t.hist.some((e) => e.doc === doc)) dropKept(t, doc); }
/** A page that must not go on as it was (a message came for it): it is read again when its turn comes. */
function evict(w) { const { top } = S(w).frozen; for (const t of [X.tab, ...X.tabs]) for (const [doc, k] of t.kept ?? []) if (k.w === top) { dropKept(t, doc); return true; } return false; }
function showKept(t, e, k) {
  if (t.leaving) return;
  if (t.going) { X.frames.delete(t.going.id); t.going.stop?.(); t.going = null; }
  const old = t.frame;
  t.leaving = true;
  let stays = false;
  // (Where the page that is left goes, for `pageswap`: back or forward to a page of the same site, kept as it was.)
  const leaves = S(S(old).api.document), back = S(S(k.w).api.document);
  leaves.goesTo = originOf(back) === originOf(leaves) && !originOf(back).startsWith('null:') ? { url: e.url, entry: e, type: 'traverse' } : null;
  try { askLeave(old); stays = mayKeep(t); unloadWindow(old, stays); } finally { t.leaving = false; }
  const carried = leaves.goesTo?.params ?? null;
  leaves.goesTo = null;
  if (t.gone) return;
  if (carried) back.inbound = carried;
  // (The entry has changed already: this one belongs to the page that is left.)
  if (stays) { const was = t.hist.findLast((x) => x.doc === S(S(old).api.document).id) ?? t.entry, now = t.entry; t.entry = was; keepPage(t); t.entry = now; } else { keepNested(t); killWindow(old); }
  // (It was in another group of windows.)
  if (k.stands !== t.stands) { partTab(t, old, stays); t.stands = k.stands; t.group = k.group; t.targetName = k.name; }
  t.kept.delete(S(S(k.w).api.document).id);
  t.entry = e;
  for (const x of t.hist) if (x.doc === e.doc) x.nested = null;
  holdWindow(t, k.w);
  hTabShows(t.tab, S(S(k.w).api.document).id);
  if (e !== k.entry) S(k.w).api.moved(e, k.entry);
  comeBack(k.w);
}
function comeBack(w) {
  const all = [];
  eachInside(w, (x) => { if (!S(x).worker) all.push(x); });
  for (const x of all) S(x).unloaded = S(x).gone = false;
  thawWindow(w);
  for (const x of all.reverse()) {
    const s = S(x), d = s.api.document;
    if (!s.dead) dispatch(S(d), d, s.api.event('Event', 'resume', {}));
    if (!s.dead) dispatch(S(d), d, s.api.event('Event', 'visibilitychange', { bubbles: true }));
    if (!s.dead) dispatch(s, x, s.api.event('PageTransitionEvent', 'pageshow', { bubbles: true, cancelable: true, persisted: true }), d);
    if (!s.dead && (S(d).inbound || s.listeners?.some((l) => l.type === 'pagereveal'))) { S(d).revealed = false; s.api.revealed(); }
  }
}
