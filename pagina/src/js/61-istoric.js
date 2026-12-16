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
}
/** A holder shows something new: a step of its own, or in the place of its entry of now. */
function record(s, replace, url, doc, more) {
  const t = tabOfHolder(s);
  if (!replace) { cutForward(t); t.at++; }
  const e = newEntry(replace ? s.entry.step : t.at, url, doc, more), i = replace ? s.hist.indexOf(s.entry) : -1;
  if (i >= 0) s.hist[i] = e; else s.hist.push(e);
  s.entry = e;
  if (t.tab) return e;
  // The page engine's buttons count the steps of the frames too.
  if (!replace) hHistoryChanged(0, S(S(t.frame).api.document).url); else if (s === t) hHistoryChanged(1, url);
  return e;
}
/** Back, Forward; false = there is nothing there in this tab (here). */
function moveBy(t, d) {
  const steps = stepsOf(t), i = steps.findLastIndex((x) => x <= t.at), step = steps[i + d];
  if (step === undefined || d === 0) return false;
  t.at = step;
  const visit = (s) => {
    const e = entryAtStep(s.hist, step), w = s.frame;
    if (e !== null && e !== s.entry) {
      if (e.doc !== S(S(w).api.document).id) { goEntry(s, e); return; }
      const before = s.entry;
      s.entry = e;
      S(w).api.moved(e, before);
    }
    if (!S(w).dead) for (const c of heldFrames(s)) visit(c);
  };
  visit(t);
  if (!t.tab) hHistoryChanged(2, S(S(t.frame).api.document).url, d);
  return true;
}
/** Shows again a page that was left. */
function goEntry(s, e) {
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
