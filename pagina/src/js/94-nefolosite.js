// Memory: nodes that are in no page and that no script can reach any more go away, with their wrappers; so do the
// realms of frames and workers that were closed (`killWindow`). Looked for between tasks, when enough nodes were made or taken out.

function dropUnused() {
  if (X.loading || X.depth > 0) return 0;
  const live = X.windows.filter((w) => !S(w).dead).map((w) => S(S(w).api.document));
  // While a document is being read, its parser knows nodes that we do not see.
  if (live.some((d) => d.readyState === 'loading')) return 0;
  const [ids, groups] = hLooseNodes(...live.map((d) => d.id));
  if (ids.length === 0) return 0;
  const count = groups[groups.length - 1] + 1, known = [], of = [];
  for (let i = 0; i < ids.length; i++) if (wrappers[ids[i]] !== undefined) { known.push(ids[i]); of.push(groups[i]); }
  const dead = newRealm.unused(wrappers, known, of);
  if (dead === undefined) { hDropNodes(); return 0; }
  const gone = new Set(dead);
  // Groups after the last one with a wrapper have none.
  for (let k = of.length ? of[of.length - 1] + 1 : 0; k < count; k++) gone.add(k);
  // A range knows its nodes only by number.
  if (liveRanges.length) {
    const at = new Map();
    for (let i = 0; i < ids.length; i++) at.set(ids[i], groups[i]);
    eachLive(liveRanges, (r) => { gone.delete(at.get(r.sc)); gone.delete(at.get(r.ec)); });
  }
  for (let i = 0; i < ids.length; i++) if (gone.has(groups[i])) { wrappers[ids[i]] = undefined; X.makers.delete(ids[i]); }
  const dropped = hDropNodes(...gone);
  if (dropped) X.version++;
  return dropped;
}
