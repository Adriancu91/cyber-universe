// What the user has written and chosen in the fields of a page that could not be kept alive: it comes back with the page when
// he goes Back or Forward (HTML 7.4.6.2, "restore persisted state"). Passwords are not kept, nor fields with `autocomplete=off`.

const KEPT_FIELDS = 'input select textarea';
const keptKind = (s) => (s.ns !== HTML ? '' : s.local === 'input' ? inputType(s) : s.local);
function fieldKept(s) {
  const kind = keptKind(s), off = (x) => lower(hAttr(x.id, 'autocomplete') ?? '') === 'off';
  if (kind === '' || ['password', 'file', 'submit', 'reset', 'button', 'image'].includes(kind) || off(s)) return false;
  const f = formOf(s);
  return f === null || !off(S(f));
}
const fieldPlace = (s) => `${keptKind(s)} ${hAttr(s.id, 'name') ?? ''}`;
/** The fields of a document that are not as the page has written them: [[which one, its kind and name, what it holds] …]. */
function fieldsNow(d) {
  const out = [];
  for (const [i, id] of hByTags(d.id, KEPT_FIELDS).entries()) {
    const w = X.wrappers[id];
    if (w === undefined) continue;
    const s = S(w);
    let v = null;
    if (s.local === 'select') { const all = optionsOf(s); if (all.some((o) => X.wrappers[o] !== undefined && S(X.wrappers[o]).dirtySelected)) { const on = selectedIds(s); v = all.map((o) => [wrap(o).value, on.includes(o)]); } } else if (s.value !== undefined || s.dirtyChecked) v = [s.value, s.dirtyChecked ? s.checked : undefined];
    if (v !== null && fieldKept(s)) out.push([i, fieldPlace(s), v]);
  }
  return out;
}
function keepFields(w) {
  const { entry } = tabHolder(w) ?? {}, d = S(S(w).api.document);
  if (entry && entry.doc === d.id && !d.noStore) entry.fields = fieldsNow(d);
}
/** Called when the whole page has been read, before its scripts hear of it. */
function bringFields(d) {
  const { entry } = tabHolder(d.view) ?? {}, list = d.fieldsBack ?? (d.restored ? entry?.fields : undefined);
  d.fieldsBack = undefined;
  if (!Array.isArray(list)) return;
  if (entry) entry.fields = undefined;
  const all = hByTags(d.id, KEPT_FIELDS);
  for (const [i, place, v] of list) {
    const s = all[i] === undefined ? null : S(wrap(all[i]));
    // (The page may have other fields now.)
    if (s === null || !connected(s) || fieldPlace(s) !== place || !fieldKept(s)) continue;
    if (s.local === 'select') {
      const options = optionsOf(s);
      if (options.length !== v.length || options.some((o, k) => wrap(o).value !== v[k][0])) continue;
      for (const [k, o] of options.entries()) { const x = S(wrap(o)); x.selected = v[k][1]; x.dirtySelected = true; }
      X.choices = true; s.noneSelected = v.some((x) => x[1]) ? undefined : options.join();
      showField(s); showChosen(s);
      continue;
    }
    if (v[1] !== undefined) setChecked(s, v[1]);
    if (v[0] !== undefined) { s.value = s.local === 'input' ? sanitize(s, v[0]) : v[0]; s.raw = undefined; }
    showField(s);
  }
}
