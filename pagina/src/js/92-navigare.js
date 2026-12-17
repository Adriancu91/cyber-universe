// The Navigation API (HTML 7.2.6): `navigation`, its entries, the `navigate` event with `intercept()`. All of it is made
// when a script first asks for one of its names; until then the places that go somewhere (`goingTo`, `entered`) find
// nothing in `S(win).nav` and go on as always.

lazy('Navigation NavigationHistoryEntry NavigationDestination NavigationTransition NavigationActivation NavigationPrecommitController NavigateEvent NavigationCurrentEntryChangeEvent navigation', () => {

const nav = { listeners: null, self: null, /* Entry of the history → its object: */ objs: new Map(), /* The event at work, with what it waits for: */ ongoing: null, /* What `navigate()` and `reload()` have asked: */ upcoming: null, /* The same for `traverseTo`, by key: */ travel: new Map(), transition: null };
const stored = (v) => structuredClone(v, true), idOf = (e) => (e.id ??= uuid()), keyOf = (e) => (e.key ??= uuid());
const alive = () => !S(win).dead && !S(win).unloaded && tabHolder(win)?.frame === win;
/** "Has entries and events disabled". */
const disabled = () => !alive() || !!S(win).initial || originOf(S(document)).startsWith('null:');
const originOfEntry = (e) => (e.doc === S(document).id ? originText(S(document)) : e.origin ?? originOfUrl(e.url));
/** The entries that this page may know: those around the one of now, of the same site. */
function entriesNow() {
  if (disabled()) return [];
  const { hist, entry } = tabHolder(win), at = hist.indexOf(entry), mine = originText(S(document));
  if (at < 0) return [];
  let a = at, b = at;
  while (a > 0 && originOfEntry(hist[a - 1]) === mine) a--;
  while (b < hist.length - 1 && originOfEntry(hist[b + 1]) === mine) b++;
  return hist.slice(a, b + 1);
}
const objOf = (e) => { let o = nav.objs.get(e); if (!o) { idOf(e); keyOf(e); o = brand(oCreate(NavigationHistoryEntry.prototype), { listeners: null, self: null, e, gone: false }); S(o).self = o; nav.objs.set(e, o); } return o; };
const current = () => (disabled() ? null : objOf(tabHolder(win).entry));
const deferred = () => { const p = Promise.withResolvers(); p.promise.catch(() => {}); return p; };
const newMethod = (info, state) => ({ info, state, committed: Promise.withResolvers(), finished: deferred(), entry: null });
const resultOf = (m) => ({ committed: m.committed.promise, finished: m.finished.promise });
const early = (error) => { const p = Promise.reject(error), q = Promise.reject(error); q.catch(() => {}); return { committed: p, finished: q }; };
const wrongState = (m) => early(new DOMException(m, 'InvalidStateError'));
const aborted = () => new DOMException('The navigation was given up', 'AbortError');

class NavigationHistoryEntry extends EventTarget {
  constructor() { illegal(); }
  get url() { const { e } = S(this); if (!alive()) return ''; if (e.doc !== S(document).id && /^(?:no-referrer|origin)$/.test(e.policy ?? '')) return null; return e.url; }
  get key() { const { e } = S(this); return alive() ? keyOf(e) : ''; }
  get id() { const { e } = S(this); return alive() ? idOf(e) : ''; }
  get index() { const s = S(this); return !alive() || s.gone ? -1 : entriesNow().indexOf(s.e); }
  get sameDocument() { const { e } = S(this); return alive() && e.doc === S(document).id; }
  getState() { const { e } = S(this); return !alive() || e.navState === undefined ? undefined : structuredClone(e.navState); }
}
handlerAccessors(NavigationHistoryEntry.prototype, ['dispose']);
idl(NavigationHistoryEntry);

class NavigationDestination {
  constructor() { illegal(); }
  get url() { return S(this).url; } get key() { const { e } = S(this); return e && alive() ? keyOf(e) : ''; } get id() { const { e } = S(this); return e && alive() ? idOf(e) : ''; }
  get index() { const { e } = S(this); return e && alive() ? entriesNow().indexOf(e) : -1; } get sameDocument() { return S(this).same; }
  getState() { const s = S(this), v = s.e ? s.e.navState : s.state; return v === undefined ? undefined : structuredClone(v); }
}
idl(NavigationDestination);
class NavigationTransition {
  constructor() { illegal(); }
  get navigationType() { return S(this).type; } get from() { return S(this).from; } get to() { return S(this).to; }
  get committed() { return S(this).committed.promise; } get finished() { return S(this).finished.promise; }
}
idl(NavigationTransition);
class NavigationActivation { constructor() { illegal(); } get from() { return S(this).from; } get entry() { return S(this).entry; } get navigationType() { return S(this).type; } }
idl(NavigationActivation);

// ---- events

const TYPES = ['push', 'replace', 'reload', 'traverse'];
Object.assign(CONVERT, {
  navigationType: (v) => oneOf(v, TYPES, 'navigationType'), navigationTypeOrNull: (v) => (v === null ? null : oneOf(v, TYPES, 'navigationType')),
  destination: (v) => { if (!branded(v) || !(v instanceof NavigationDestination)) throw new TypeError('not a NavigationDestination'); return v; },
  navigationEntry: (v) => { if (!branded(v) || S(v).e === undefined || S(v).gone === undefined) throw new TypeError('not a NavigationHistoryEntry'); return v; },
  abortSignal: (v) => { if (!branded(v) || !S(v).algorithms) throw new TypeError('not an AbortSignal'); return v; },
  formDataOrNull: (v) => { if (v === null) return null; if (!branded(v) || !S(v).form || !S(v).list) throw new TypeError('not a FormData'); return v; },
  elementOrNull: (v) => { if (v === null) return null; if (!branded(v) || S(v).k !== ELEMENT) throw new TypeError('not an Element'); return v; },
});
const eventState = (o) => { const e = S(o); if (!e.trusted && !e.isTrusted && !o.isTrusted) fail('SecurityError', 'The event was made by a script'); if (!alive()) fail('InvalidStateError', 'The page is gone'); if (e.canceled || o.defaultPrevented) fail('InvalidStateError', 'The event was cancelled'); return e; };
const NavigateEvent = eventClass('NavigateEvent', Event, [['navigationType', 'navigationType', 'push'], ['destination', 'destination', null], ['canIntercept', 'bool', false], ['userInitiated', 'bool', false], ['hashChange', 'bool', false], ['signal', 'abortSignal', null],
  ['formData', 'formDataOrNull', null], ['downloadRequest', 'strOrNull', null], ['info', 'any', undefined], ['hasUAVisualTransition', 'bool', false], ['sourceElement', 'elementOrNull', null]], {
  intercept(options = undefined) {
    const e = eventState(this), t = e.turn, d = dict(options), { focusReset, handler, precommitHandler, scroll } = d;
    if (focusReset !== undefined) oneOf(focusReset, ['after-transition', 'manual'], 'focusReset');
    for (const f of [handler, precommitHandler]) if (f !== undefined && typeof f !== 'function') throw new TypeError('not a function');
    if (scroll !== undefined) oneOf(scroll, ['after-transition', 'manual'], 'scroll');
    if (!e.canIntercept) fail('SecurityError', 'This navigation cannot be taken over');
    if (!e.dispatching) fail('InvalidStateError', 'The event is over');
    if (precommitHandler !== undefined) { if (!this.cancelable) fail('InvalidStateError', 'This navigation cannot wait'); t.pre.push(precommitHandler); }
    t.state = 'intercepted';
    if (handler !== undefined) t.handlers.push(handler);
    if (focusReset !== undefined) t.focus = `${focusReset}`;
    if (scroll !== undefined) t.scroll = `${scroll}`;
  },
  scroll() { const t = eventState(this).turn; if (t.state !== 'committed') fail('InvalidStateError', 'Not now'); scrollNow(t); },
}, { required: ['destination', 'signal'] });
eventClass('NavigationCurrentEntryChangeEvent', Event, [['navigationType', 'navigationTypeOrNull', null], ['from', 'navigationEntry', null]], {}, { required: ['from'] });
nav.NavigateEvent = NavigateEvent;
nav.NavigationCurrentEntryChangeEvent = win.NavigationCurrentEntryChangeEvent;

/** The end of a navigation that stayed in the page: what has to be in view, who has the focus. */
function scrollNow(t) {
  t.state = 'scrolled';
  const d = S(document);
  if (t.type === 'traverse') { backToPlace(tabHolder(win).entry.place); return; }
  if (d.url.includes('#')) showTarget(d); else { findTarget(d); if (laidOut()) scrollBox(pageKey(), 0, 0); }
}
function endTurn(t, good) {
  if (t.state === 'none' || t.state === 'finished') return;
  if (t.state !== 'intercepted') {
    if (t.focus !== 'manual' && X.focusCount === t.focusCount) resetFocus();
    if (good && t.scroll !== 'manual' && t.state === 'committed') scrollNow(t);
  }
  t.state = 'finished';
}
function resetFocus() {
  const d = S(document), to = (X.autoSeen ? hElements(d.id).map((id) => hAttr(id, 'autofocus') !== null && S(wrap(id))).find((s) => s && s.ns === HTML && canFocus(s)) : null) ?? null;
  if (to) to.self.focus(); else if (d.active) d.self.activeElement?.blur?.();
  d.lastAt = undefined;
}
const tellNav = (type) => dispatch(nav, nav.self, makeEvent(Event, type));
/** Everything in the list has ended well → `good()`; the first that has not → `bad(reason)`. One turn of promises later. */
function whenAll(list, good, bad) {
  let left = list.length, over = false;
  if (left === 0) { Promise.resolve().then(good); return; }
  for (const p of list) p.then(() => { if (--left === 0) good(); }, (x) => { if (!over) { over = true; bad(x); } });
}
const runHandler = (f, ...a) => { try { return Promise.resolve(rApply(f, undefined, a)); } catch (x) { return Promise.reject(x); } };

/** "Abort the ongoing navigation" (or: one of its functions failed), with the reason. */
function giveUp(...why) {
  const reason = why.length ? why[0] : aborted();
  const t = nav.ongoing;
  if (t === null) return;
  nav.ongoing = null;
  const e = S(t.event);
  if (e.dispatching) t.event.preventDefault();
  t.over = true;
  if (t.state !== 'none') endTurn(t, false);
  if (!S(t.signal).aborted) signalAbort(S(t.signal), t.signal, reason);
  const [, line, column, file] = /^(\d+) (\d+) (.*)$/s.exec(newRealm.where(reason) ?? '') ?? [null, 0, 0, S(document).url];
  if (alive()) dispatch(nav, nav.self, makeEvent(ErrorEvent, 'navigateerror', { error: reason, message: errorText(reason), filename: file, lineno: +line, colno: +column }));
  const m = t.method, tr = nav.transition;
  if (nav.upcoming === m) nav.upcoming = null;
  if (m) { if (m.entry === null) { m.committed.promise.catch(() => {}); m.committed.reject(reason); } m.finished.reject(reason); }
  if (tr && S(tr) === t.transition) { nav.transition = null; S(tr).committed.reject(reason); S(tr).finished.reject(reason); }
}

/** The history of this page has a new entry of now; `from` = the object of the one before. */
function entered(type, from) {
  if (disabled()) return;
  const t = nav.ongoing, m = t?.method ?? null, e = tabHolder(win).entry, o = objOf(e);
  for (const [k, x] of nav.objs) if (!tabHolder(win).hist.includes(k)) { S(x).gone = true; nav.objs.delete(k); (nav.lost ??= []).push(x); }
  if (m && m.entry === null) { m.entry = o; if (m.state !== undefined) e.navState = m.state.v; m.committed.resolve(o); }
  if (t?.transition) t.transition.committed.resolve();
  dispatch(nav, nav.self, makeEvent(nav.NavigationCurrentEntryChangeEvent, 'currententrychange', { navigationType: type, from }));
  endLost();
}
/** Entries that are gone for ever hear it. */
function endLost() { const l = nav.lost ?? []; nav.lost = undefined; for (const x of l) if (alive()) dispatch(S(x), x, makeEvent(Event, 'dispose')); }
function prune() {
  if (!alive()) return;
  const { hist } = tabHolder(win);
  for (const [k, x] of nav.objs) if (!hist.includes(k)) { S(x).gone = true; nav.objs.delete(k); (nav.lost ??= []).push(x); }
  endLost();
}

/** "Fire a navigate event". `o`: { type, url, same, state, user, source, form, download, classic: { state } of history.pushState,
 *  entry: where a traversal goes, stop: can it be cancelled, commit() }. The answer: 'go' (nobody minds), 'stop', 'taken' (a script has
 *  taken it over: what had to be done is done, or will be after its functions). With `wait`, `after()` is left for later. */
function begin(o) {
  const traverse = o.type === 'traverse';
  let m = null;
  if (traverse) { m = nav.travel.get(keyOf(o.entry)) ?? null; nav.travel.delete(keyOf(o.entry)); } else { m = nav.upcoming; nav.upcoming = null; }
  if (disabled()) return { how: 'go' };
  for (let i = 0; nav.ongoing && i < 100; i++) giveUp();
  if (!alive()) return { how: 'stop' };
  const d = S(document), to = brand(oCreate(NavigationDestination.prototype), { url: o.url, e: traverse ? o.entry : null, state: m?.state !== undefined ? m.state.v : o.state, same: !!o.same });
  const canIntercept = (o.same || !traverse) && mayRewrite(d, o.url) !== null, signal = newSignal(), cancelable = !traverse || !!o.stop;
  const t = { type: o.type, to, signal, method: m, state: 'none', handlers: [], pre: [], focus: undefined, scroll: undefined, over: false, focusCount: X.focusCount, classic: o.classic, commit: o.commit, transition: null };
  const e = makeEvent(nav.NavigateEvent, 'navigate', { cancelable, navigationType: o.type, destination: to, canIntercept, userInitiated: !!o.user, signal, formData: o.form ?? null, downloadRequest: o.download ?? null, info: m?.info, sourceElement: o.source ?? null,
    hashChange: !o.classic && !!o.same && o.url !== d.url && o.url.split('#')[0] === d.url.split('#')[0] });
  S(e).turn = t;
  t.event = e;
  nav.ongoing = t;
  const fine = dispatch(nav, nav.self, e);
  if (!alive()) { giveUp(); return { how: 'stop' }; }
  if (!fine || t.over || nav.ongoing !== t) { if (nav.ongoing === t) giveUp(); return { how: 'stop' }; }
  if (t.state === 'none' && !o.same) { return { how: 'go' }; }
  if (t.state !== 'none') {
    const tr = brand(oCreate(NavigationTransition.prototype), (t.transition = { type: o.type, from: current(), to, committed: deferred(), finished: deferred() }));
    nav.transition = tr;
  }
  t.after = () => {
    if (t.state === 'intercepted') t.state = 'committed';
    const good = () => {
      if (t.over || !alive() || nav.ongoing !== t) return;
      nav.ongoing = null;
      endTurn(t, true);
      tellNav('navigatesuccess');
      m?.finished.resolve(m.entry ?? current());
      const tr = nav.transition;
      if (tr && S(tr) === t.transition) { nav.transition = null; t.transition.finished.resolve(); }
    };
    whenAll(t.handlers.map((f) => runHandler(f)), good, (x) => { if (!t.over && alive() && nav.ongoing === t) giveUp(x); });
  };
  if (t.state === 'none') return { how: 'go', t };
  if (t.pre.length === 0) return { how: 'taken', t };
  const controller = brand(oCreate(NavigationPrecommitController.prototype), { t });
  const before = t.pre.map((f) => runHandler(f, controller));
  return { how: 'taken', t, before };
}
class NavigationPrecommitController {
  constructor() { illegal(); }
  redirect(url, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const { t } = S(this), u = usv(url), d = dict(options), h = d.history === undefined ? 'auto' : oneOf(d.history, ['auto', 'push', 'replace'], 'history');
    if (t.state !== 'intercepted' || t.over) fail('InvalidStateError', 'The navigation is past that');
    if (t.type !== 'push' && t.type !== 'replace') fail('InvalidStateError', 'Only a new page can be changed for another');
    const p = docResolve(u, S(document));
    if (p === null) fail('SyntaxError', `'${u}' is not a valid address`);
    if (mayRewrite(S(document), p) === null) fail('SecurityError', 'The address belongs to another site');
    const e = S(t.event);
    if (h !== 'auto') { t.type = e.navigationType = h; if (t.transition) t.transition.type = h; }
    if (d.state !== undefined) { const v = stored(d.state); S(t.to).state = v; if (t.method) t.method.state = { v }; else t.newState = { v }; }
    if (d.info !== undefined) e.info = d.info;
    S(t.to).url = p;
  }
  addHandler(handler) { if (arguments.length < 1) few(1, arguments.length); if (typeof handler !== 'function') throw new TypeError('not a function'); const { t } = S(this); if (t.state !== 'intercepted' || t.over) fail('InvalidStateError', 'The navigation is past that'); t.handlers.push(handler); }
}
idl(NavigationPrecommitController);

/** For the places that go somewhere: true = go on as always. */
function goingTo(o) {
  const r = begin(o);
  if (r.how === 'stop') return false;
  if (r.how === 'go') { if (r.t) r.t.after(); return true; }
  const { t } = r, act = () => {
    if (t.over || !alive()) return;
    const h = tabHolder(win);
    if (h.going) { X.frames.delete(h.going.id); h.going.stop?.(); h.going = null; }
    if (t.type === 'reload') entered('reload', current()); else {
      const url = S(t.to).url, replace = t.type === 'replace';
      writeEntry(o.classic ? o.classic.state : null, url, replace, t.newState ?? (o.classic || t.method ? undefined : { v: S(t.to).state }));
    }
    if (!t.over && alive()) t.after();
  };
  if (r.before) whenAll(r.before, act, (x) => { if (!t.over && alive() && nav.ongoing === t) giveUp(x); }); else act();
  return false;
}
/** "URL and history update steps". */
function writeEntry(state, url, replace, navState) {
  const d = S(document), h = tabHolder(win), from = objOf(h.entry), old = h.entry;
  S(history).state = state;
  d.url = url;
  old.place = placeNow();
  const e = record(h, replace || !!S(win).initial, url, d.id, { state, nested: null, navState: navState ? navState.v : replace ? old.navState : undefined });
  if (replace) e.key = keyOf(old);
  entered(replace ? 'replace' : 'push', from);
}

// ---- navigation

class Navigation extends EventTarget {
  constructor() { illegal(); }
  entries() { S(this); return entriesNow().map(objOf); }
  get currentEntry() { S(this); return current(); }
  get transition() { S(this); return nav.transition; }
  get activation() {
    const s = S(this), a = S(document).activation;
    if (s.activation) return s.activation;
    if (!a || disabled()) return null;
    const same = a.from && originOfEntry(a.from) === originText(S(document)), entry = objOf(a.entry);
    if (!tabHolder(win).hist.includes(a.entry)) S(entry).gone = true;
    return (s.activation = brand(oCreate(NavigationActivation.prototype), { from: same ? objOf(a.from) : null, entry, type: a.type }));
  }
  get canGoBack() { S(this); return !disabled() && entriesNow().indexOf(tabHolder(win).entry) > 0; }
  get canGoForward() { S(this); const l = entriesNow(); return !disabled() && l.indexOf(tabHolder(win).entry) < l.length - 1; }
  updateCurrentEntry(options) {
    if (arguments.length < 1) few(1, arguments.length);
    S(this);
    const d = dict(options);
    if (!('state' in d)) throw new TypeError("'state' is missing");
    const o = current();
    if (o === null) fail('InvalidStateError', 'There is no entry');
    S(o).e.navState = stored(d.state);
    dispatch(nav, nav.self, makeEvent(nav.NavigationCurrentEntryChangeEvent, 'currententrychange', { navigationType: null, from: o }));
  }
  navigate(url, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    S(this);
    const t = usv(url), d = dict(options), h = d.history === undefined ? 'auto' : oneOf(d.history, ['auto', 'push', 'replace'], 'history'), u = docResolve(t, S(document));
    if (u === null) return early(new DOMException(`'${t}' is not a valid address`, 'SyntaxError'));
    if (u.startsWith('javascript:') || (h === 'push' && S(win).initial)) return early(new DOMException('This navigation cannot be done so', 'NotSupportedError'));
    let state;
    try { state = stored(d.state); } catch (x) { return early(x); }
    if (!alive() || tabHolder(win).leaving) return wrongState('The page is gone');
    const m = (nav.upcoming = newMethod(d.info, { v: state }));
    navigate(u, h === 'replace' || (h === 'auto' && (u === S(document).url || S(document).whole !== true)), { api: true, push: h === 'push' });
    return settle(m);
  }
  reload(options = undefined) {
    S(this);
    const d = dict(options);
    let state;
    try { state = d.state === undefined ? undefined : { v: stored(d.state) }; } catch (x) { return early(x); }
    if (!alive() || tabHolder(win).leaving) return wrongState('The page is gone');
    if (state === undefined) state = disabled() ? undefined : { v: tabHolder(win).entry.navState };
    const m = (nav.upcoming = newMethod(d.info, state));
    reloadPage(state);
    return settle(m);
  }
  traverseTo(key, options = undefined) { if (arguments.length < 1) few(1, arguments.length); S(this); return travel(str(key), dict(options).info); }
  back(options = undefined) { S(this); const { info } = dict(options); if (!this.canGoBack) return wrongState('There is nothing before'); const l = entriesNow(); return travel(keyOf(l[l.indexOf(tabHolder(win).entry) - 1]), info); }
  forward(options = undefined) { S(this); const { info } = dict(options); if (!this.canGoForward) return wrongState('There is nothing after'); const l = entriesNow(); return travel(keyOf(l[l.indexOf(tabHolder(win).entry) + 1]), info); }
}
/** A navigation that never came to its event (stopped before). */
function settle(m) {
  if (nav.upcoming === m) { nav.upcoming = null; if (!disabled()) return early(aborted()); }
  if (!m.known) { m.known = true; m.result = resultOf(m); }
  return m.result;
}
function travel(key, info) {
  if (!alive() || tabHolder(win).leaving) return wrongState('The page is gone');
  const to = entriesNow().find((e) => keyOf(e) === key);
  if (to === undefined) return wrongState('There is no such entry');
  if (to === tabHolder(win).entry) { const o = objOf(to); return { committed: Promise.resolve(o), finished: Promise.resolve(o) }; }
  const old = nav.travel.get(key);
  if (old) return resultOf(old);
  const m = newMethod(info, undefined);
  m.result = resultOf(m);
  nav.travel.set(key, m);
  const lost = (name, text) => { if (nav.travel.get(key) === m) nav.travel.delete(key); const x = new DOMException(text, name); m.committed.reject(x); m.finished.reject(x); };
  addTimer(() => {
    if (!alive()) return;
    const t = tabOf(win), steps = stepsOf(t), { hist } = tabHolder(win), e = hist.find((x) => keyOf(x) === key);
    if (e === undefined) { lost('InvalidStateError', 'The entry is gone'); return; }
    if (e === tabHolder(win).entry) { nav.travel.delete(key); const o = objOf(e); m.committed.resolve(o); m.finished.resolve(o); return; }
    // (The nearest of the steps that show it.)
    const all = steps.filter((x) => entryAtStep(hist, x) === e), step = all[0] > t.at ? all[0] : all[all.length - 1], { sandbox } = S(document);
    if (sandbox && !sandbox.has('allow-top-navigation')) {
      let out = false;
      eachHolder(t, (s) => { const x = entryAtStep(s.hist, step); if (x !== null && x !== s.entry) { let w = s.frame; while (w !== win && S(w).frame) w = docState(S(w).frame).view; if (w !== win) out = true; } });
      if (out) { lost('SecurityError', 'This frame may not take the page around it somewhere else'); return; }
    }
    moveBy(t, steps.indexOf(step) - steps.findLastIndex((x) => x <= t.at));
    if (alive() && nav.travel.get(key) === m && tabHolder(win).going === null && tabHolder(win).entry !== e) lost('AbortError', 'The navigation was stopped');
  }, 0, false, []);
  return m.result;
}
handlerAccessors(Navigation.prototype, ['navigate', 'navigatesuccess', 'navigateerror', 'currententrychange']);
idl(Navigation);
nav.self = brand(oCreate(Navigation.prototype), nav);
oDefine(win, 'navigation', { ...oGetDesc({ get navigation() { return nav.self; }, set navigation(v) { oDefine(win, 'navigation', { value: v, writable: true, enumerable: true, configurable: true }); } }, 'navigation'), enumerable: true, configurable: true });
Object.assign(nav, { begin, goingTo, entered, prune, giveUp, whenAll, objOf });
S(win).nav = nav;
S(win).ending.add(() => giveUp());
X.navUsed = true;

});

/** The element behind a navigation, if the page that is left may know it. */
const sourceFor = (how, d) => (how?.source && reaches(docState(S(how.source)), d) && !originOf(docState(S(how.source))).startsWith('null:') ? how.source : null);
/** The fields of a form that is sent, as the event shows them. */
function fieldsFor(how) { if (!how?.fields) return null; const f = new FormData(); for (const [k, v] of how.fields) f.append(k, v); return f; }
/** Where the page is scrolled to now, to be found again at Back. */
const placeNow = () => (S(win).dead ? null : hScroll(pageKey()));
function backToPlace(p) { if (p && laidOut() && S(history).restoration !== 'manual') scrollBox(pageKey(), p[0], p[1]); }
/** The address, if the page may take it without being loaded again ("can have its URL rewritten"), else null. */
function mayRewrite(doc, u) {
  const p = hUrlParse(u, null), q = hUrlParse(doc.url, null);
  if (p === null || q === null || [PROTOCOL, USERNAME, PASSWORD, HOST].some((i) => p[i] !== q[i])) return null;
  if (!/^(https?|file):$/.test(p[PROTOCOL]) && p[HREF].split('#')[0] !== q[HREF].split('#')[0]) return null;
  return p[PROTOCOL] === 'file:' && p[PATHNAME] !== q[PATHNAME] ? null : p[HREF];
}
/** The page is loaded again; `state` = { v }: the new state of its entry (`navigation.reload`). */
function reloadPage(state = undefined) {
  if (S(win).dead) return;
  const f = tabHolder(win), { url } = S(document), { nav } = S(win);
  if (nav && !nav.goingTo({ type: 'reload', url, state: f.entry.navState, user: false })) return;
  if (state) f.entry.navState = state.v;
  if (f !== X.tab) goFrame(f, url, false, { by: S(document), reload: true, told: true }); else hNavigate(url.split('#')[0], 'GET', null, '', true, false, userActive(), null);
}
