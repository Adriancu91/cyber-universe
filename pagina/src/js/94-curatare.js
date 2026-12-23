// What a site may say about itself to the whole browser, and what it hears of the window it is in: `Clear-Site-Data` (the user
// has left his account: all that was kept is to go), page visibility (HTML 6.2) with `visibility-state` entries.

/** `Clear-Site-Data` in an answer from `url`; `part` = for which pages its answers are remembered (`partitionOf`). */
function clearSite(text, url, part) {
  if (text === null || !trustworthy(url)) return;
  const what = new Set([...text.matchAll(/"([^"]*)"/g)].map((m) => m[1])), has = (k) => what.has(k) || what.has('*'), origin = originOfUrl(url);
  const tabs = [X.tab, ...X.tabs], windows = () => X.windows.filter((w) => !S(w).dead && originOf(S(S(w).api.document)) === origin);
  if (has('cookies') || has('cache')) hClearSite(url, has('cookies'), has('cache'), part);
  if (has('cookies')) for (const w of X.windows) if (!S(w).dead) S(w).api.cookiesMoved?.();
  if (has('cache')) for (const t of tabs) for (const [doc, k] of [...t.kept ?? []]) if (originOf(S(S(k.w).api.document)) === origin) dropKept(t, doc);
  if (has('storage')) clearStorage(origin, tabs, windows());
  if (has('executionContexts')) for (const w of windows()) S(w).api.later(() => { if (!S(w).dead) S(w).api.reload(); });
}
function clearStorage(origin, tabs, windows) {
  const mine = (key) => key === origin || key.startsWith(`${origin}^`);
  for (const a of X.storage.values()) if (mine(a.origin)) { a.map.clear(); a.size = 0; if (a.kept && a.origin !== origin) hStore(a.kind === 'local', a.origin, null, null); }
  for (const t of tabs) for (const k of [...t.session?.keys() ?? []]) if (mine(k)) t.session.delete(k);
  hStore(true, origin, null, null);
  hStore(false, origin, null, null);
  // Databases: those who have one open keep an empty shell of it.
  for (const at of X.sites?.values() ?? []) {
    if (!mine(at.origin)) continue;
    if (at.origin !== origin) for (const k of ['m/', 'r/']) hDropDatabase(at.origin, k);
    for (const db of at.list.values()) { db.at = { ...at, kept: false, list: new Map() }; for (const c of db.open) c.closing = true; }
    at.list.clear();
  }
  for (const k of ['m/', 'r/', 'c/']) hDropDatabase(origin, k);
  for (const [k, caches] of [...X.caches ?? []]) if (mine(k)) { for (const c of caches.list.values()) c.gone = true; X.caches.delete(k); if (k !== origin) hDropDatabase(k, 'c/'); }
  if (X.services) {
    for (const w of windows) { const c = S(w).client; if (c?.sw) { X.services.left(c); S(w).api.controllerChanged?.(); } }
    for (const r of [...X.services.regs.values()]) if (originOfUrl(r.scope) === origin) X.services.unregister(r, () => {});
  }
}
S(win).api.reload = () => reloadPage();

// ---- is the page seen?

/** Is the tab of this window behind others, or the window small? (`Page::visible`) */
const outOfSight = (w) => S(w).dead || !!S(w).gone || !!tabOf(w)?.hidden;
const visibilityOf = (d) => (!d.view || outOfSight(d.view) ? 'hidden' : 'visible');
class VisibilityStateEntry extends PerformanceEntry { constructor() { illegal(); } }
if (!frame?.worker) idl(VisibilityStateEntry);
const seenEntry = (at) => brand(oCreate(VisibilityStateEntry.prototype), { name: visibilityOf(S(document)), type: 'visibility-state', start: at, time: 0 });
if (!frame?.worker) entryList.push(seenEntry(0));
/** The tab of this window is seen again, or not any more: the page hears of it, and its frames. */
S(win).api.sightChanged = () => {
  putEntry(seenEntry(performanceNow()));
  dispatch(S(document), document, makeEvent(Event, 'visibilitychange', { bubbles: true }));
};
/** What is drawn only for the eye waits until somebody sees it. */
const unseenFrame = (t) => { if (outOfSight(win)) t.at = Infinity; };
if (!frame) hOn('visible', (tab, on) => {
  // (u32::MAX = the tab in front.)
  const t = tab === 4294967295 ? X.focusTab ?? X.tab : [X.tab, ...X.tabs].find((x) => x.tab === tab);
  if (!t || !t.frame || S(t.frame).dead || !!t.hidden === !on) return;
  t.hidden = !on;
  if (!on) X.slow.hidden();
  const mine = X.windows.filter((w) => !S(w).dead && tabOf(w) === t), all = new Set(mine), next = (Math.floor(hNow() / 16) + 1) * 16;
  for (const x of timers.values()) if (x.frame && all.has(x.win)) { x.at = on ? next : Infinity; if (on) planTimer(next, x); }
  // (A page hidden before it is shown loses the passage from the page before: CSS View Transitions 2.)
  if (!on) for (const w of mine) if (!S(w).dead) { const d = S(S(w).api.document); if (d.revealed !== true) d.inbound = null; }
  for (const w of mine) if (!S(w).dead) S(w).api.sightChanged();
});
