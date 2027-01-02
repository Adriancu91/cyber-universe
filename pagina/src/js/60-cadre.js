// Frames (HTML 4.8.5, 7.3): every iframe is a realm of its own, with its own window and document, in the same engine.
// A frame from another site is seen only through a narrow proxy (HTML 7.2.1.3, "cross-origin objects").

const MAX_FRAME_DEPTH = 6;

/** scheme://host:port of a document; "null:…" = an opaque origin, equal only to itself. */
function originOf(d) {
  if (d.origin !== undefined) return d.origin;
  const m = /^(?:blob:)?((?:https?|wss?|ftp):\/\/[^/?#]*)/.exec(d.url);
  if (m) return m[1];
  if (d.originOf) return originOf(d.originOf);
  return d.url.startsWith('file:') ? 'file://' : `null:${d.id}`;
}
/** What the `sandbox` of the frames around a document lets it do (HTML 7.6.2). */
const allows = (d, what) => !d.sandbox || d.sandbox.has(what);
/** The tokens for the next document of a frame; null = no sandbox. */
function sandboxFor(s) {
  const own = s.local === 'iframe' ? hAttr(s.id, 'sandbox') : null, up = docState(s).sandbox ?? null;
  if (own === null) return up;
  const list = lower(own).split(/[\t\n\f\r ]+/);
  return new Set(up ? list.filter((x) => up.has(x)) : list);
}
/** The tokens of one more `sandbox` directive. */
const boxWith = (box, words) => new Set(words.map(lower).filter((x) => box === undefined || box.has(x)));
function putSandbox(d, box) {
  d.sandbox = box;
  if (box && !box.has('allow-same-origin')) d.origin = `null:${d.id}`;
}
const sameOrigin = (a, b) => originOf(a) === originOf(b);
/** "Same origin-domain": two pages of one site that have both set `document.domain` to the same name reach each other too. */
const originDomain = (d) => { const x = domainHolder(d); return x.domain === undefined ? originOf(d) : `${/^[a-z]+:/.exec(originOf(d))?.[0]} ${x.domain}`; };
/** An empty page has the very origin of the page that made it: what one sets, the other has. */
const domainHolder = (d) => { for (let i = 0; d.shares && i < 50; i++) d = d.shares; return d; };
const reaches = (a, b) => originDomain(a) === originDomain(b);
const originText = (d) => { const o = originOf(d); return o.startsWith('null:') || o === 'file://' ? 'null' : o; };

const frameIds = (d) => (X.framed ? [...hByTag(d.id, 'iframe'), ...hByTag(d.id, 'frame'), ...(X.plugged ? hByTags(d.id, 'object embed') : [])] : []);
/** What shows something brought by itself: `<object>` and `<embed>`. */
const isPlug = (s) => (s.local === 'object' || s.local === 'embed') && s.ns === HTML;
/** The frames of a document that have a window (states of their elements). */
const childFrames = (d) => frameIds(d).map((id) => S(wrap(id))).filter((s) => s.frame);
/** The same in the order in which they came into the page: `window[0]`, `window[1]` … */
const numberedFrames = (d) => childFrames(d).sort((a, b) => a.cameAt - b.cameAt);

// ---- what scripts see of a window (HTML 7.2.3 "WindowProxy"). A frame or a tab gets a new window with every page, but
// for scripts it is always the same object: `S(window).outer`, made by the engine, which stands for the window of now
// and shows pages of other sites only its narrow side. The page itself never changes its window, so it needs none.

/** A window as scripts may hold it. */
const outside = (w) => S(w).outer ?? w;
/** The same for anything an event can be about. */
const seenAs = (x) => (X.framed && x !== null && x !== undefined && branded(x) ? S(x).outer ?? x : x);
/** Tells the engine the site of a window; asked again when its document changes. */
function markSite(w) {
  const o = originDomain(S(S(w).api.document));
  let n = X.siteNumbers.get(o);
  if (n === undefined) X.siteNumbers.set(o, (n = X.siteNumbers.size + 1));
  newRealm.site(w, n);
}
/** What holds a window: the element of a frame, or a tab opened by a script ({ tab: its number, from: the document that
 *  opened it, opener, name … }). `s.frame` = its window of now. */
const holderDoc = (s) => (s.tab ? s.from : docState(s));
const holderWaits = (s) => !!s.frame && (s.tab ? !s.gone : connected(s));
/** Puts a new window in its holder. */
function holdWindow(s, w) {
  const state = S(w);
  if (!s.frame) s.cameAt = X.frameCame = (X.frameCame ?? 0) + 1;
  s.frame = w;
  s.stands = newRealm.outer(w, narrowWindow(w), s.stands);
  state.outer = s.stands;
  state.api.standsFor(s.stands);
  if (X.watching) newRealm.watch(s.stands, watcher);
  markSite(w);
  if (!s.tab) hFrameShows(s.id, S(state.api.document).id);
}
/** The name by which `target` finds it. */
const holderName = (s) => s.targetName ?? (s.tab ? '' : hAttr(s.id, 'name') ?? '');
const tabHolder = (w) => S(w).frame ?? S(w).tab;
/** The tab a window is in. */
const tabOf = (w) => S(topOf(w)).tab;
/** The window around all the others. */
function topOf(w) { while (S(w).frame) w = docState(S(w).frame).view ?? S(w).parent; return w; }

function contentWindow(s) { return s.frame && !S(s.frame).dead ? outside(s.frame) : null; }
function contentDocument(s) {
  if (!s.frame || S(s.frame).dead) return null;
  const d = S(s.frame).api.document;
  return reaches(docState(s), S(d)) ? d : null;
}

/** The window `w` as the scripts of document `d` may see it. */
function windowSeenBy(d, w) {
  const s = S(w);
  if (s.outer) return s.outer;
  return w === d.view || reaches(d, S(s.api.document)) ? w : (s.seen ??= narrowWindow(w));
}
/** What pages of other sites see of a window (HTML 7.2.1.3). */
function narrowWindow(w) {
  const s = S(w), running = () => S(S(caller()).api.document), other = (x) => windowSeenBy(running(), x);
  const go = (u, replace) => { if (!mayMove(caller(), w)) fail('SecurityError', 'This frame may not take the page somewhere else'); s.api.navigate(u, replace); };
  const denied = () => fail('SecurityError', 'The frame belongs to another site');
  const place = new Proxy(oCreate(null), {
    get(t, k) { return k === 'replace' ? (replaceIn ??= { replace(u) { if (arguments.length < 1) few(1, arguments.length); go(str(u), true); } }.replace) : k === 'then' || typeof k === 'symbol' ? undefined : denied(); },
    set(t, k, v) { if (k !== 'href') denied(); go(str(v), false); return true; },
    has(t, k) { if (k === 'href' || k === 'replace' || k === 'then') return true; return denied(); },
    ownKeys: () => ['href', 'replace', 'then', Symbol.toStringTag, Symbol.hasInstance, Symbol.isConcatSpreadable],
    getOwnPropertyDescriptor(t, k) {
      if (k === 'then' || OPEN_SYMBOLS.has(k)) return { value: undefined, writable: false, enumerable: false, configurable: true };
      if (k === 'replace') return { value: this.get(t, k), writable: false, enumerable: false, configurable: true };
      if (k === 'href') return { get: undefined, set: (setHrefIn ??= oGetDesc({ set href(v) { go(str(v), false); } }, 'href').set), enumerable: false, configurable: true };
      return denied();
    },
    getPrototypeOf: () => null, setPrototypeOf: (t, p) => p === null, isExtensible: () => true, preventExtensions: () => false, defineProperty: denied, deleteProperty: denied,
  });
  let replaceIn, setHrefIn, setPlace;
  const known = {
    postMessage(message, options = undefined) { if (arguments.length < 1) few(1, arguments.length); return rApply(s.api.post, w, arguments); },
    close() { s.api.close(); }, focus() { focusWindow(w, caller()); }, blur() {}, closed: () => s.api.closed(), location: () => place, length: () => childFrames(S(s.api.document)).length,
    window: () => s.outer ?? seen, self: () => s.outer ?? seen, frames: () => s.outer ?? seen, opener: () => { const o = s.api.opener(); return o === null ? null : other(o); }, parent: () => other(s.frame ? docState(s.frame).view ?? w : w),
    top: () => other(topOf(w)),
  };
  const METHODS = new Set(['postMessage', 'close', 'focus', 'blur']), getters = oCreate(null);
  const seen = new Proxy(oCreate(null), {
    get(t, k) {
      if (X.watching) touched(w, k);
      if (typeof k === 'string' && Object.hasOwn(known, k)) return METHODS.has(k) ? known[k] : known[k]();
      const f = frameAt(k);
      if (f !== undefined) return f;
      if (k === 'then' || OPEN_SYMBOLS.has(k)) return undefined;
      return denied();
    },
    set(t, k, v) { if (k !== 'location') denied(); if (X.watching) touched(w, k); go(str(v), false); return true; },
    has(t, k) { if (k === 'then' || OPEN_SYMBOLS.has(k) || (typeof k === 'string' && Object.hasOwn(known, k)) || frameAt(k) !== undefined) return true; return denied(); },
    getPrototypeOf: () => null, setPrototypeOf: (t, p) => p === null, isExtensible: () => true, preventExtensions: () => false,
    getOwnPropertyDescriptor(t, k) {
      if (typeof k === 'string' && Object.hasOwn(known, k)) {
        if (METHODS.has(k)) return { value: known[k], writable: false, enumerable: false, configurable: true };
        const get = (getters[k] ??= oGetDesc({ get [k]() { return known[k](); } }, k).get);
        return { get, set: k === 'location' ? (setPlace ??= oGetDesc({ set location(v) { go(str(v), false); } }, 'location').set) : undefined, enumerable: false, configurable: true };
      }
      const f = frameAt(k);
      if (f !== undefined) return { value: f, writable: false, enumerable: !(/^\d+$/.test(k)) ? false : true, configurable: true };
      if (k === 'then' || OPEN_SYMBOLS.has(k)) return { value: undefined, writable: false, enumerable: false, configurable: true };
      return denied();
    },
    defineProperty: denied, deleteProperty: denied, ownKeys: () => [...childFrames(S(s.api.document)).map((f, i) => `${i}`), ...Object.keys(known), 'then', Symbol.toStringTag, Symbol.hasInstance, Symbol.isConcatSpreadable],
  });
  /** A frame of it by number or by name. */
  const frameAt = (k) => {
    if (typeof k !== 'string' || k === '') return undefined;
    const l = numberedFrames(S(s.api.document)), f = /^\d+$/.test(k) ? l[k] : l.find((x) => holderName(x) === k && reaches(S(s.api.document), S(S(x.frame).api.document)));
    return f ? other(f.frame) : undefined;
  };
  return seen;
}
const OPEN_SYMBOLS = new Set([Symbol.toStringTag, Symbol.hasInstance, Symbol.isConcatSpreadable]);
/** Was the last press of the user for this window too: in it, in a frame below it, or in a page of its site? */
function activeIn(w) {
  const p = X.pressedIn;
  if (!userActive()) return false;
  if (!p || p === w || S(p).dead) return true;
  for (let x = p; S(x).frame; ) { x = docState(S(x).frame).view; if (x === w) return true; if (!x) break; }
  return topOf(p) === topOf(w) && reaches(S(S(w).api.document), S(S(p).api.document));
}
/** May the scripts of window `from` send window `to` somewhere else (HTML 7.4.2.1 "allowed by sandboxing to navigate")? */
function mayMove(from, to) {
  if (from === to) return true;
  const d = S(S(from).api.document);
  // A frame of another site does not take the whole page away unless the user pressed something in it, or the page has let it (`sandbox`).
  if (S(from).frame && topOf(from) === to && !reaches(d, S(S(to).api.document)) && !activeIn(from) && !d.sandbox?.has('allow-top-navigation')) return false;
  if (!d.sandbox) return true;
  for (let w = to; S(w).frame; ) { w = docState(S(w).frame).view ?? null; if (w === null) return false; if (w === from) return true; }
  if (S(to).frame) return false;
  if (topOf(from) === to) return d.sandbox.has('allow-top-navigation') || (userActive() && d.sandbox.has('allow-top-navigation-by-user-activation'));
  return S(to).tab?.opener === tabHolder(from) || d.sandbox.has('allow-popups-to-escape-sandbox');
}

/** Gives an iframe that entered the page its window, with an empty document. */
function createFrame(s) {
  const d = docState(s);
  if (s.frame || s.ns !== HTML || !d.view || S(d.view).dead) return;
  let depth = 0;
  for (let w = d.view; S(w).frame; w = docState(S(w).frame).view) { if (++depth >= MAX_FRAME_DEPTH) return; }
  manyWindows();
  let w;
  try { w = makeWindow(s, blankDocument(), 'about:blank', 'text/html', false); } catch (x) { if (x instanceof RangeError) return; throw x; }
  putSandbox(S(S(w).api.document), sandboxFor(s));
  if (d.csp) setPolicies(S(S(w).api.document), copyPolicies(d));
  S(S(w).api.document).coep = d.coep;
  if (d.coep) S(S(w).api.document).endpoints = d.endpoints;
  if (!S(S(w).api.document).origin.startsWith('null:')) S(S(w).api.document).shares = d;
  givePermissions(s, S(S(w).api.document), null);
  s.stands = undefined;
  s.targetName = hAttr(s.id, 'name') ?? '';
  holdWindow(s, w);
  S(w).around = originsAround(s);
  S(w).initial = true;
  S(S(w).api.document).planned = true;
  // (The empty page has come from the one that made it.)
  if (/^https?:/.test(referrerUrl(d))) S(S(w).api.document).referrer = referrerText(referrerUrl(d), policyOf(d), hUrlParse(referrerUrl(d), null) ?? []) ?? '';
  refreshFrames(d);
  if (isPlug(s)) { s.hist = [(s.entry = newEntry(tabHolder(d.view).entry?.step ?? tabOf(d.view).at, 'about:blank', S(S(w).api.document).id))]; return; }
  const old = startHistory(s);
  if (old) goEntry(s, old); else navigateFrame(s, true);
}
/** From now on the page is not alone. */
function manyWindows() { if (!X.framed) { X.framed = true; markSite(X.windows[0]); } }
/** The origins of the pages around a frame, the nearest first; `referrerpolicy` can hide them (HTML 7.2.4, `ancestorOrigins`). */
function originsAround(s) {
  const d = docState(s), own = originText(d), policy = s.local === 'iframe' ? lower(hAttr(s.id, 'referrerpolicy') ?? '') : '', above = S(d.view).around ?? [];
  let hide = policy === 'no-referrer' || (policy === 'same-origin' && s.frame && !sameOrigin(d, S(S(s.frame).api.document)));
  return [hide ? 'null' : own, ...above.map((o) => { hide &&= o === own; return hide ? 'null' : o; })];
}
function blankDocument() {
  const id = hNewDoc(true, true), make = (n) => hCreate(id, ELEMENT, HTML, '', n), html = make('html');
  hInsert(html, make('head'), null);
  hInsert(html, make('body'), null);
  hInsert(id, html, null);
  return id;
}
function makeWindow(s, doc, url, contentType, loading, from = holderDoc(s)) {
  const d = holderDoc(s), inherits = url.startsWith('about:');
  return newRealm(gazda, X, { doc, parent: s.tab ? null : d.view, element: s.tab ? null : s, tab: s.tab ? s : null, url, contentType, loading, base: inherits ? baseUrl(from) : undefined, origin: inherits || url.startsWith('blob:null/') ? originOf(from) : url.startsWith('data:') ? `null:${doc}` : undefined });
}
/** window[0], window[1] … */
function refreshFrames(d) {
  const w = d.view;
  if (!w) return;
  const l = numberedFrames(d), n = l.length, s = S(w);
  for (let i = 0; i < n; i++) oDefine(w, `${i}`, { value: contentWindow(l[i]) ?? undefined, writable: false, enumerable: true, configurable: true });
  for (let i = n; i < (s.frameCount ?? 0); i++) delete w[i];
  s.frameCount = n;
}
/** "Process the iframe attributes". */
function navigateFrame(s, first) {
  const srcdoc = s.local === 'iframe' ? hAttr(s.id, 'srcdoc') : null, src = hAttr(s.id, 'src');
  const said = lower(hAttr(s.id, 'referrerpolicy') ?? ''), how = { by: docState(s), replace: first || !loadedWhole(s), user: userActive(), policy: REFERRER_POLICIES.has(said) ? said : '' };
  s.near?.();
  const url = srcdoc !== null ? 'about:srcdoc' : src === null || src === '' ? 'about:blank' : docResolve(src, docState(s)) ?? 'about:blank';
  // A page is not shown again inside itself.
  if (/^https?:/.test(url)) for (let w = docState(s).view; w; w = S(w).frame ? docState(S(w).frame).view : null) if (S(S(w).api.document).url.split('#')[0] === url.split('#')[0]) return;
  const go = () => { if (srcdoc !== null) queueFrame(s, url, srcdoc, 'text/html', how); else goFrame(s, url, first, how); };
  if (s.local !== 'iframe' || !isLazy(s) || (first && url === 'about:blank')) { go(); return; }
  // `loading=lazy`: it is brought when it is near what is seen, and the page does not wait for it.
  how.free = true;
  waitNear(s, go);
}
/** Calls `then` when the frame `s` comes near what is seen; `s.near()` = it does not wait any more. */
function waitNear(s, then) {
  const view = S(docState(s).view).api.lazyWatch(), el = s.self, end = () => { if (s.near !== end) return false; s.near = s.nearThen = undefined; view.drop(el); return true; };
  s.near = end; s.nearThen = then;
  view.add(el, () => { if (end()) then(); });
}
/** `loading` does not say `lazy` any more. */
function notWaiting(s) { const f = s.nearThen; if (f && !isLazy(s)) { s.near(); f(); } }
/** Has the page of a holder ended its loading, events included ("completely loaded")? */
const loadedWhole = (s) => S(S(s.frame).api.document).whole === true;
/** `how` = { by: the document that sends it there, method, bytes, type, policy, user, replace: in the
 *  place of the entry of now, entry: one of the history, reload }. */
function goFrame(s, url, first, how = {}) {
  if (X.handlers) url = handledBy(url);
  if (first && url.split(/[?#]/)[0] === 'about:blank') {
    if (url !== 'about:blank') S(S(s.frame).api.document).url = s.entry.url = url;
    if (s.tab) return;
    dispatch(s, s.self, makeEvent(Event, 'load'));
    return;
  }
  if (url.startsWith('javascript:')) {
    // The script runs in the frame; a text it gives becomes the document.
    const w = s.frame;
    if (!reaches(how.by ?? (s.tab ? S(S(caller()).api.document) : docState(s)), S(S(w).api.document)) || !allows(S(S(w).api.document), 'allow-scripts')) return;
    // (Whatever starts after it takes its place.)
    const inside = S(S(w).api.document);
    if (X.trusting && (url = trustedGoing(how.by ?? inside, url)) === null) return;
    const code = decodeURIComponent(url.slice(11));
    if (X.policed && (goingStops(how.by, url, false, how.by === (s.tab ? null : docState(s)) ? s : null) || (inside !== how.by && !S(w).initial && goingStops(inside, url)))) return;
    const turn = s.going ?? (s.going = { script: true, left: 0 });
    if (turn.script) turn.left++;
    // (The first address of a frame: the page waits for it, and the frame has its `load` even if the script gives no page.)
    const go = first && !how.free ? holdLoad(s) : null;
    addTimer(() => {
      try {
        if (s.going !== turn && turn.script) return;
        if (turn.script && --turn.left === 0) s.going = null;
        if (S(w).dead) return;
        const r = S(w).api.evaluate(code);
        if (typeof r === 'string') queueFrame(s, S(S(w).api.document).url, r, 'text/html', { ...how, replace: true, script: true });
        else if (first && s.frame === w && s.going === null && !s.sending) dispatch(s, s.self, makeEvent(Event, 'load'));
      } finally { go?.(); }
    }, 0, false, []);
    return;
  }
  const shown = S(S(s.frame).api.document).url;
  if (url.includes('#') && !S(S(s.frame).api.document).failed && !how.entry && !how.reload && (how.method ?? 'GET') === 'GET' && url.split('#')[0] === shown.split('#')[0] && !url.startsWith('about:srcdoc')) {
    S(s.frame).api.toFragment(url, (how.replace || url === shown) && !how.push, how);
    // (Another site's page is not told apart from one that was loaded again.)
    if (!s.tab && !reaches(docState(s), S(S(s.frame).api.document))) addTimer(() => dispatch(s, s.self, makeEvent(Event, 'load')), 0, false, []);
    return;
  }
  // (The page that is left hears of it first, if who asks is of its own site.)
  if (!how.told && !how.entry && S(s.frame).nav && !S(s.frame).initial && reaches(how.by ?? S(S(caller()).api.document), S(S(s.frame).api.document))) {
    if (!S(s.frame).nav.goingTo({ type: how.reload ? 'reload' : (how.replace || (url === shown && !how.form)) && !how.push ? 'replace' : 'push', url, user: how.user && !!X.trustedClick, source: sourceFor(how, S(S(s.frame).api.document)), form: fieldsFor(how) })) return;
  }
  // A page given as text is read again from the same text (not one written by a `javascript:` address).
  if (how.reload && s.entry?.text !== undefined && s.entry.url === url && !s.entry.script) { queueFrame(s, url, s.entry.text, s.entry.type, how); return; }
  if (url.startsWith('data:')) {
    // (Nobody may take a whole tab to such an address.)
    if (s.tab) return;
    const x = readData(url);
    if (typeof x === 'string') { hLog(`${url.slice(0, 40)}…: ${x}`); return; }
    const n = hEncoding(lower(x.mime?.params.get('charset') ?? '')) ?? (x.mime ? 'UTF-8' : 'windows-1252');
    queueFrame(s, url, textOf(new Uint8Array(x.data), n), x.mime?.essence ?? 'text/plain', { ...how, charset: n });
    return;
  }
  queueFrame(s, url, null, null, how);
}
/** `text` = null: the page engine has to load the address. */
function queueFrame(s, url, text, contentType, how = {}) {
  // Nothing starts from the last events of a page on its way out.
  if (s.leaving) return;
  // (A frame that waits to be seen is not loaded again; a page that it is sent to takes the place of the one it waits for.)
  if (s.near) { if (how.reload) return; s.near(); }
  // (A form that was about to go there does not any more; `#` and `javascript:void(0)` do not come here.)
  if (s.sending && !how.script) { timers.delete(s.sending); s.sending = undefined; }
  // (The history was asked first, and will take this frame somewhere else.)
  if (!how.entry && !how.script) {
    const { aim } = tabOfHolder(s), e = aim && !S(aim.w).dead ? entryAtStep(s.hist, aim.step) : null;
    if (e !== null && e !== s.entry && e.doc !== S(S(s.frame).api.document).id) return;
  }
  if (text === null && url.startsWith('about:blank')) { text = ''; contentType = 'text/html'; }
  // (Addresses that are not brought over the network do not come by `doFetch`.)
  const stopped = !s.tab && !how.ready && ((X.policed && /^(?:data|blob):/.test(url) && policyStops(docState(s), { dest: s.local }, hUrlParse(url, null) ?? [], url))
    || (docState(s).coep !== undefined && !how.script && /^(?:data:|blob:|about:blank)/.test(url) && !embedsWell(docState(s), url.startsWith('blob:') ? blobAt(url)?.by?.coep : (how.by ?? docState(s)).coep, url, 'navigation')));
  if (stopped) text = '';
  if ((!S(s.frame).initial || S(s.frame).listeners?.some((l) => l.type === 'beforeunload')) && !how.script) { s.leaving = true; try { askLeave(s.frame); } finally { s.leaving = false; } if (!holderWaits(s)) return; }
  // A newer address takes the place of one that has not come yet.
  dropGoing(s);
  if (!how.entry) forgetTravel(tabOfHolder(s));
  const f = { id: ++X.frameId, s, url, text, contentType, around: s.tab ? [] : originsAround(s), box: s.tab ? s.box : sandboxFor(s), by: how.by ?? (s.tab ? S(S(caller()).api.document) : docState(s)), method: how.method ?? 'GET', bytes: how.bytes ?? null, type: how.type, policy: how.policy ?? '', user: how.user ?? false, reload: how.reload ?? false, entry: how.entry ?? (how.reload ? s.entry : null), replace: how.replace ?? false, script: how.script ?? false, form: how.form ?? false, stopped, ready: how.ready, charset: how.charset, began: hNow() };
  if (s.tab && url.startsWith('about:')) s.from = S(S(caller()).api.document);
  s.going = f;
  X.frames.set(f.id, f);
  hFrame(f.id, url, text, s.tab || how.free ? null : docState(s).id);
}
/** bridge.rs asks: is this frame still waiting for what it asked? */
const frameWaits = (f) => f !== undefined && f.s.going === f && holderWaits(f.s);
const XML_TYPE = /^(?:text\/xml|application\/xml|.*\+xml)$/;
/** The text arrived: makes the new document (and window) and returns its number (null = nobody wants it any more). */
function openFrame(token, ok, contentType, url, charset = undefined) {
  const f = X.frames.get(token);
  X.frames.delete(token);
  if (!frameWaits(f)) { f?.feed?.drop(); if (f && f.s.going === f) f.s.going = null; return null; }
  if (f.stopped) ok = false;
  const { s, answer } = f, type = ok ? f.contentType ?? contentType : 'text/html', address = f.text === null && url ? url : f.url;
  let stays = false, carried = null;
  if (!S(s.frame).initial) {
    stays = !!s.tab && !f.replace && !f.reload && !f.script && mayKeep(s);
    if (stays) {} else if (!f.entry && !f.replace) keepNested(s); else if (f.entry && !f.reload) keepNested(s);
    s.leaving = true;
    if (s.entry) s.entry.place = S(s.frame).api.placeNow();
    f.unloads = [hNow()];
    const leaves = S(S(s.frame).api.document), again = address === leaves.url && !f.script && f.method === 'GET' && sameOrigin(f.by, leaves);
    leaves.goesTo = ok && !answer?.crossed && (address.startsWith('about:') ? sameOrigin(f.by, leaves) : originOfUrl(address) === originOf(leaves)) ? { url: address, entry: f.entry, type: f.reload ? 'reload' : f.entry ? 'traverse' : f.replace || again ? 'replace' : 'push' } : null;
    try { unloadWindow(s.frame, stays); } finally { s.leaving = false; }
    carried = leaves.goesTo?.params ?? null;
    f.unloads.push(hNow());
    // (Who waits for this navigation goes on waiting: it has not failed.)
    if (!S(s.frame).dead && S(s.frame).nav) S(s.frame).nav.ongoing = null;
    // (Its last scripts may have taken the frame away.)
    if (!frameWaits(f)) { f.feed?.drop(); return null; }
  }
  s.going = null;
  const old = s.frame, html = !XML_TYPE.test(type), doc = hNewDoc(html);
  // The document that gives its origin to the pages without one.
  const inherits = address.startsWith('about:'), from = address.startsWith('about:srcdoc') ? holderDoc(s) : f.by;
  // The first page takes the window of the empty document, when it comes from the same site.
  const same = inherits || address.startsWith('blob:null/') || /^(?:blob:)?([a-z]+:\/\/[^/?#]*)/.exec(address)?.[1] === originOf(S(S(old).api.document));
  // (The sandbox is the one from when the way here began.)
  let { box } = f;
  const local = /^(?:about|blob|data):/.test(address), old0 = S(S(old).api.document);
  const policies = answer && !local ? policiesFrom(answer.headers, address) : !ok ? [] : f.entry?.policies ?? copyPolicies(f.script ? old0 : address.startsWith('blob:') ? blobAt(address)?.by ?? from : from) ?? [];
  const coep = answer && !local ? embedderPolicy(answer.headers, address) : !ok ? undefined : f.entry && 'coep' in f.entry ? f.entry.coep : (f.script ? old0 : address.startsWith('blob:') ? blobAt(address)?.by ?? (blobAt(address) ? {} : from) : from).coep;
  let cspBox = inherits ? from.cspBox : undefined;
  if (!local) for (const p of policies) if (p.dirs.sandbox && !p.report) cspBox = boxWith(cspBox, p.dirs.sandbox);
  if (cspBox) box = new Set([...cspBox].filter((x) => box === null || box.has(x)));
  const opaque = !ok || (box !== null && !box.has('allow-same-origin'));
  // (A page without an address of its own has the opener policy of the one that has asked for it.)
  const maker = address.startsWith('blob:') ? blobAt(address)?.by : undefined, giver = maker?.view ? maker : from;
  if (s.tab && ok && !answer && !f.script) { f.parting ??= partingOf(s, f.by); partAt(s, f, address, opaque ? `null:${doc}` : originOf(inherits ? from : { url: address, id: doc }), box === null ? openerPolicyFrom(giver) : NO_COOP, giver.endpoints, ''); }
  const coop = ok && f.parting ? f.parting.coop : f.script ? old0.coop : NO_COOP, cut = !!f.parting?.cut;
  if (!cut && S(old).initial && (opaque ? ok && originOf(S(S(old).api.document)).startsWith('null:') : same)) {
    S(S(old).api.document).view = null;
    S(old).api.open(doc, address, type);
    if (inherits) { const d = S(S(old).api.document); d.fallbackBase = baseUrl(from); d.origin = originOf(from); }
    putSandbox(S(S(old).api.document), box);
    markSite(old);
    if (!s.tab) hFrameShows(s.id, doc);
  } else {
    if (stays) keepPage(s); else killWindow(old);
    if (cut) partTab(s, old, stays);
    const w = makeWindow(s, doc, address, type, true, from);
    putSandbox(S(S(w).api.document), box);
    // (What could not be brought is a page of nobody.)
    if (!ok) { S(S(w).api.document).origin = `null:${doc}`; S(S(w).api.document).failed = true; }
    holdWindow(s, w);
  }
  if (ok && !cut && f.parting?.tried) wouldPart(s);
  const d = S(S(s.frame).api.document), first = S(old).initial && !f.entry;
  // (Not for a page of nobody, as one in a sandbox: CSS View Transitions 2, the new page is of the same site.)
  if (carried && ok && !opaque && !cut) d.inbound = carried;
  d.feed = f.feed;
  if (s.tab) d.coop = coop;
  d.maker = inherits ? from : address.startsWith('data:') ? f.by : undefined;
  const oldEntry = S(old).initial ? null : s.entry;
  if (d.maker && d.view) S(d.view).api.onlySecure();
  if (oldEntry) oldEntry.policy = policyOf(old0);
  d.charset = charset ?? f.charset ?? (address.startsWith('about:srcdoc') ? from.charset : 'UTF-8');
  if (f.entry) {
    // Back, Forward or again: the page finds the state it had.
    const e = s.entry = f.entry, before = e.doc;
    // (The entries around it were of the same page: they are of this one now.)
    for (const x of s.hist) if (x.doc === before) x.doc = doc;
    Object.assign(e, { doc, url: address });
    settleTravel(tabOfHolder(s));
    S(s.frame).api.remember(e.state);
    d.restored = !f.reload;
    d.again = f.reload;
  } else record(s, first || f.replace || (address === S(S(old).api.document).url && !f.script && f.method === 'GET' && sameOrigin(f.by, S(S(old).api.document))), address, doc, { text: f.text ?? undefined, type: f.contentType ?? undefined, by: f.by, script: f.script });
  if (answer) { d.referrer = answer.referrer ?? ''; d.policy = headerPolicy(headerOf(answer.headers, 'referrer-policy')); d.modified = headerOf(answer.headers, 'last-modified'); d.refresh = headerOf(answer.headers, 'refresh'); d.keyed = ownCluster(d, s.frame, headerOf(answer.headers, 'origin-agent-cluster'), win.isSecureContext && /^(?:https:|http:\/\/(?:localhost|127\.|\[::1\]))/.test(address)); }
  else { d.keyed = ownCluster(d, s.frame, null, false); d.policy = policyOf(from); d.referrer = referrerText(referrerUrl(f.by), f.policy || policyOf(f.by), hUrlParse(/^https?:/.test(address) ? address : referrerUrl(f.by), null) ?? []) ?? ''; }
  d.cspBox = cspBox;
  // A page of another site does not find the name that this one had given to the window; who comes back finds it again.
  if (!S(old).initial && !sameOrigin(old0, d)) {
    for (const x of s.hist) if (x.origin === oldEntry?.origin && x !== s.entry) x.name = s.targetName;
    if (s.tab && !s.opener) s.targetName = '';
    if (f.entry?.name !== undefined) s.targetName = f.entry.name;
  }
  s.entry.origin = originText(d); s.entry.policy = d.policy;
  if (oldEntry !== null && s.entry !== oldEntry && s.entry.key === oldEntry.key && oldEntry.origin !== s.entry.origin) s.entry.key = undefined;
  d.activation = { entry: s.entry, from: oldEntry === s.entry ? (f.reload ? oldEntry : null) : oldEntry, type: f.reload ? 'reload' : f.entry ? 'traverse' : oldEntry !== null && !s.hist.includes(oldEntry) ? 'replace' : 'push' };
  if (local) { s.entry.policies = policies; s.entry.coep = coep; }
  d.coep = coep && (local || S(s.frame).api.secure()) ? coep : undefined;
  if (answer) { d.status = answer.status; d.endpoints = endpointsIn(answer.headers, address); d.sumRules = sumRulesIn(answer.headers); d.noStore = /(?:^|,)\s*no-store\s*(?:,|$)/i.test(headerOf(answer.headers, 'cache-control') ?? ''); } else { d.endpoints = from.endpoints; d.sumRules = from.sumRules; }
  if (policies.length) setPolicies(d, policies);
  givePermissions(s, d, answer && !local ? answer.headers : null);
  if (f.keeps !== undefined && f.keeps === originOf(d)) d.hasAccess = true;
  if (inherits && d.origin !== undefined && !d.origin.startsWith('null:')) d.shares = from;
  if (s.tab) hTabShows(s.tab, doc);
  S(s.frame).initial = false;
  S(s.frame).around = f.around;
  if (X.services) { const w = s.frame; S(w).client = undefined; S(w).api.controlledBy(answer?.service, inherits || address.startsWith('blob:') ? from.view ?? f.by.view : null); if (answer?.next) S(w).client.id = answer.next; if (answer?.service) softUpdate(answer.service, d); }
  if (answer) linkHeader(d, headerOf(answer.headers, 'link'));
  const { api } = S(s.frame);
  api.begins(answer?.times ?? null, f.began, f.reload ? 'reload' : f.entry ? 'back_forward' : 'navigate');
  // (The page before is spoken of only when it was of the same site.)
  if (f.unloads && !S(old).initial && sameOrigin(old0, d) && (answer?.times?.open ?? true)) { api.time('unloadEventStart', f.unloads[0]); api.time('unloadEventEnd', f.unloads[1]); }
  if (d.feed?.over) api.came(d.feed.size); else if (d.feed) { api.came(0, true); d.feed.ended = (size) => { if (d.view && !S(d.view).dead) S(d.view).api.came(size); }; }
  return doc;
}
function frameLoaded(doc) {
  const w = S(wrap(doc)).view, s = w && S(w).frame;
  // (When it was already on its way to another page before it was whole, the event waits for that one.)
  if (s && s.frame === w && (!s.going || s.going.began >= S(wrap(doc)).ends) && connected(s)) dispatch(s, s.self, makeEvent(Event, 'load'));
}

/** `beforeunload`, here and in the frames inside. (Nobody is asked: only the page itself can keep the user.) */
/** Everybody in the page hears that it is to be left; false = somebody wants the user to be asked. */
function askLeave(w) {
  const s = S(w);
  if (s.dead) return true;
  const e = s.api.event('BeforeUnloadEvent', 'beforeunload', { cancelable: true });
  let free;
  const d = S(s.api.document);
  X.leaves = (X.leaves ?? 0) + 1; d.leaves = (d.leaves ?? 0) + 1;
  try {
    try { free = dispatch(s, w, e) && !S(e).answer; } finally { X.leaves--; }
    if (!s.dead) for (const f of childFrames(S(s.api.document))) if (!askLeave(f.frame)) free = false;
  } finally { d.leaves--; }
  return free;
}
/** HTML 7.4.2.3 "unload a document": the last events, here and then in the frames inside. */
function unloadWindow(w, stays = false) {
  const s = S(w);
  if (s.dead || s.unloaded) return;
  s.unloaded = true;
  const leaving = S(s.api.document);
  leaving.leaves = (leaving.leaves ?? 0) + 1;
  try { unloadSteps(w, s, stays); } finally { leaving.leaves--; }
}
function unloadSteps(w, s, stays) {
  if (!stays && !s.worker) keepFields(w);
  const d = s.api.document, event = (name, type, init, target, ...over) => { if (s.dead) return; X.leaves = (X.leaves ?? 0) + 1; try { dispatch(S(target), target, s.api.event(name, type, init), ...over); } finally { X.leaves--; } };
  // (Told only to who listens: it was drawn for the last time.)
  // (A transition to the next page of the same site, when this one asks for it in its CSS: CSS View Transitions 2.)
  const goes = S(d).goesTo, vt = goes ? s.api.outboundView?.(goes) ?? null : null;
  if (vt || s.listeners?.some((l) => l.type === 'pageswap')) event('PageSwapEvent', 'pageswap', { activation: goes ? s.api.leavesFor(goes) : null, viewTransition: vt?.self ?? null }, w);
  if (vt && goes && !s.dead && vt.phase !== 'done') s.api.framesNow?.();
  if (vt && goes && !s.dead) goes.params = s.api.outboundCapture(vt);
  event('PageTransitionEvent', 'pagehide', { bubbles: true, cancelable: true, persisted: stays }, w, d);
  s.gone = true;
  if (!tabOf(w).hidden) event('Event', 'visibilitychange', { bubbles: true }, d);
  if (!stays && permits(S(d), 'unload')) event('Event', 'unload', {}, w, d);
  // The frames inside hear it after the page around them.
  if (!s.dead) for (const f of childFrames(S(d))) unloadWindow(f.frame, stays);
  s.api.sendLater?.();
}

// ---- tabs opened by scripts (`window.open`); without the page engine's help (`Pagina::open_tab`) they are only asked for

/** Opens a tab with an empty page; null = the page engine does not show such tabs here. `linked` = the two can reach each other. */
function newTab(from, name, linked) {
  const d = S(S(from).api.document), id = X.tabId + 1;
  if (!hOpenTab(id, userActive())) return null;
  X.tabId = id;
  // (One press opens one window.)
  X.pressedAt = -Infinity;
  manyWindows();
  const t = { tab: id, frame: null, going: null, from: d, opener: linked ? tabHolder(from) : null, group: linked ? tabOf(from).group : id, apart: linked ? tabOf(from).apart : undefined, maker: originOf(d), targetName: name, gone: false, closing: false, box: d.sandbox && !d.sandbox.has('allow-popups-to-escape-sandbox') ? d.sandbox : null, session: new Map() };
  // It begins with a copy of what the session has kept.
  if (linked) { const mine = `session${tabOf(from).tab} `; S(from).api.keepSession(); for (const [k, a] of X.storage) if (k.startsWith(mine)) t.session.set(k.slice(mine.length), new Map(a.map)); }
  let w;
  try { w = makeWindow(t, blankDocument(), 'about:blank', 'text/html', false); } catch (x) { hCloseTab(id); if (x instanceof RangeError) return null; throw x; }
  const blank = S(S(w).api.document);
  if (!linked) blank.origin = `null:${blank.id}`; else blank.shares = d;
  putSandbox(blank, t.box);
  if (d.csp) setPolicies(blank, copyPolicies(d));
  blank.coop = linked ? openerPolicyFrom(d) : NO_COOP;
  if (linked) blank.coep = d.coep;
  blank.endpoints = d.endpoints;
  S(w).initial = true;
  S(w).around = [];
  t.at = 0;
  t.hist = [(t.entry = newEntry(0, 'about:blank', blank.id))];
  holdWindow(t, w);
  X.tabs.push(t);
  hTabShows(id, blank.id);
  // (The new one is in front.)
  addTimer(() => { if (!t.gone) switchTab(t); }, 0, false, []);
  return w;
}
/** `window.close()`, or the user has closed it (`now`). */
function closeTab(t, now = false) {
  if (t.closing && !now) return;
  t.closing = true;
  const end = () => {
    if (t.gone) return;
    askLeave(t.frame);
    unloadWindow(t.frame);
    t.gone = true;
    if (t.going) { X.frames.delete(t.going.id); t.going = null; }
    X.tabs = X.tabs.filter((x) => x !== t);
    for (const doc of [...t.kept?.keys() ?? []]) dropKept(t, doc);
    killWindow(t.frame);
    if (X.focusTab === t) tabLeft(t.opener ? tabOfHolder(t.opener) : X.tab);
    t.opener = null;
    for (const k of [...X.storage.keys()]) if (k.startsWith(`session${t.tab} `)) X.storage.delete(k);
    if (!now) hCloseTab(t.tab);
  };
  if (now) end(); else addTimer(end, 0, false, []);
}

/** The images and sheets that a document still waits for are not wanted any more. */
function stopFiles(d) { for (const s of [...X.imagesLoading]) if (docState(s) === d) { X.imagesLoading.delete(s); s.image?.stop?.(); } }
/** A window whose document is gone: no timers, no listeners. */
function killWindow(w) {
  const s = S(w);
  if (s.dead) return;
  if (X.openUsed) { const d = S(s.api.document); if (X.lock?.d === d) { X.lock = null; hFull('mouse', false, false); } if (fullElement(d)) leaveFull(d); }
  s.dead = true;
  for (const f of [...s.ending]) f();
  X.windows = X.windows.filter((x) => x !== w);
  X.channels = X.channels.filter((c) => c.window !== w);
  for (const x of [...X.sockets.values()]) if (x.window === w) { X.sockets.delete(x.socket); if (x.ready !== 3) hSocketClose(x.socket, 1001, ''); }
  newRealm.release(w);
  for (const f of childFrames(S(s.api.document))) { killWindow(f.frame); f.frame = null; }
  for (let i = 0; i < (s.frameCount ?? 0); i++) delete w[i];
  s.frameCount = 0;
  const d = S(s.api.document);
  d.view = null;
  // (Not fully active any more: the listeners of its nodes do not run.)
  d.gone = true;
  d.oldRegistry = s.registry;
  X.makers.delete(d.id);
  d.feed?.drop();
  d.feed = undefined;
  for (const e of d.early?.values() ?? []) if (!e.x) e.stop?.();
  d.early = undefined;
  stopFiles(d);
  hStopDoc(d.id, w);
  for (const x of X.scripts) if (docState(x) === d) X.scripts.delete(x);
  hNowLoose(d.id);
  for (const t of [...timers.values()]) if (t.win === w) timers.delete(t.id);
}
function framesRemoved(id) {
  const parent = S(wrap(hOwner(id)));
  let any = false;
  const name = hKind(id) === ELEMENT ? hName(id)[2] : '';
  for (const x of [...(['iframe', 'frame', 'object', 'embed'].includes(name) ? [id] : []), ...hByTags(id, 'iframe frame object embed')]) {
    const s = S(wrap(x));
    s.plug?.();
    s.plug = undefined;
    s.near?.();
    if (s.frame) {
      const w = s.frame;
      if (!S(w).initial) unloadWindow(w);
      killWindow(w);
      s.frame = null;
      // (A frame put back gets a new window, and a new WindowProxy: the old one would hold the closed realm, part 373.)
      s.stands = undefined;
      any = true;
    }
  }
  if (any) refreshFrames(parent);
}
// ---- `<object>` and `<embed>` (HTML 4.8.6, 4.8.7): a page or a picture brought by the element; there are no plugins

/** The element came into the page, or what it asks for has changed: one look for all the changes of a script. */
function plugChanged(s) {
  if (!ALL || !docState(s).view || s.plugWaits) return;
  s.plugWaits = true;
  const go = holdLoad(s);
  addTimer(() => { s.plugWaits = false; try { updatePlug(s); } finally { go(); } }, 0, false, []);
}
/** Has it nothing to show: in a film, or in an `<object>` that shows something itself? */
function plugHidden(s) {
  for (let p = hParent(s.id); p !== null && hKind(p) === ELEMENT; p = hParent(p)) {
    const n = hName(p)[2];
    if (n === 'video' || n === 'audio' || (n === 'object' && !S(wrap(p)).fallback)) return true;
  }
  return false;
}
function dropPlug(s) {
  const w = s.frame;
  s.image = undefined;
  if (!w) return;
  if (!S(w).initial) unloadWindow(w);
  if (s.going) { X.frames.delete(s.going.id); s.going.stop?.(); s.going = null; }
  killWindow(w);
  s.frame = null;
  s.stands = undefined;
  refreshFrames(docState(s));
}
function updatePlug(s) {
  s.plug?.();
  s.plug = undefined;
  const object = s.local === 'object', d = docState(s), asked = hAttr(s.id, 'type');
  if (!connected(s) || !d.view || S(d.view).dead) return;
  if (plugHidden(s)) { dropPlug(s); return; }
  /** Nothing to show: an `<object>` shows its children in place. */
  const rest = () => { dropPlug(s); if (!object || s.fallback) return; s.fallback = true; for (const x of hByTags(s.id, 'object embed')) plugChanged(S(wrap(x))); };
  const failed = () => { const was = s.fallback; rest(); if (!object && was === undefined) s.fallback = false; dispatch(s, s.self, makeEvent(Event, object ? 'error' : 'load')); };
  const shown = () => { if (s.fallback) { s.fallback = false; for (const x of hByTags(s.id, 'object embed')) plugChanged(S(wrap(x))); } s.fallback = false; };
  const src = hAttr(s.id, object ? 'data' : 'src');
  if (src === null || src === '') {
    if (asked !== null && X.policed) for (const x of d.csp ?? []) { const dir = directiveFor(x, 'object-src'); if (dir !== null && dir[1].every((t) => lower(t) === "'none'")) violated(d, x, 'object-src', dir[1], ''); }
    rest();
    return;
  }
  const url = docResolve(src, d);
  if (url === null || url.startsWith('javascript:')) { failed(); return; }
  const page = (how) => {
    shown();
    s.image = undefined;
    X.plugged = true;
    if (!s.frame) { createFrame(s); s.targetName = hAttr(s.id, 'name') ?? ''; }
    if (!s.frame) return;
    if (how === null) dispatch(s, s.self, makeEvent(Event, 'load')); else queueFrame(s, how.url, null, null, { by: d, replace: true, ready: how });
  };
  if (url.split(/[?#]/)[0] === 'about:blank') { page(null); return; }
  const go = holdLoad(s);
  const stop = bringFile({ url, mode: 'navigate', dest: s.local, doc: d, inside: d, origin: originText(d) }, (x) => {
    s.plug = undefined;
    go();
    if (!connected(s) || S(d.view ?? win).dead) return;
    if (x.error !== undefined || (object && (x.status < 200 || x.status > 299)) || !frameAllowed(x, s)) { failed(); return; }
    const given = typeOf(x.headers)?.essence, type = object ? (given === undefined || given === 'application/octet-stream' ? lower(asked ?? '') || 'application/octet-stream' : given) : lower(asked ?? '') || (given ?? 'application/octet-stream');
    if (type.startsWith('image/') && !XML_TYPE.test(type)) {
      const size = hShowImage(s.id, x.url, type, x.bytes.slice().buffer);
      if (size === null) { failed(); return; }
      dropPlug(s);
      shown();
      s.image = { done: true, w: size[0], h: size[1], waiting: [], url: x.url };
      dispatch(s, s.self, makeEvent(Event, 'load'));
    } else if (type.startsWith('text/') || XML_TYPE.test(type) || /^application\/(?:json|javascript|.*\+json)$/.test(type)) page(x);
    else failed();
  });
  s.plug = () => { stop(); go(); };
}
// ---- structured clone (HTML 2.7)

/** `stored` = for storage, where nothing can be shared. */
function structuredClone(value, stored = false, seen = new Map()) {
  const bad = (w) => fail('DataCloneError', `${w} could not be cloned.`);
  const copy = (v, depth) => {
    if (typeof v === 'symbol') bad(String(v));
    if (typeof v === 'function') bad(Function.prototype.toString.call(v));
    if (typeof v !== 'object' || v === null) return v;
    if (seen.has(v)) return seen.get(v);
    if (depth > 500) bad('A very deep object');
    const keep = (c) => { seen.set(v, c); return c; };
    const tag = Object.prototype.toString.call(v);
    if (branded(v)) {
      const s = S(v);
      if (s.exception) return keep(new DOMException(s.message, s.name));
      if (s.imageData || s.bitmap || s.matrix || s.quad || s.point) { const c = canvasKit().cloneDrawn(s); if (c !== null) return keep(c); }
      if (s.chunk) { if (stored) bad('An encoded chunk'); return keep(chunkKit().cloneChunk(s)); }
      if (s.audioData) { if (stored) bad('An AudioData'); if (s.closed) bad('A closed AudioData'); return keep(audioDataKit().cloneData(s)); }
      if (s.blob) return keep(brand(oCreate(s.name !== undefined ? File.prototype : Blob.prototype), { ...s }));
      if (s.fsHandle && landing && !S(win).api.secure()) bad('A file handle, for a page not brought safely,');
      if (s.fsHandle) return keep(fsKit().cloneHandle(s));
      if (s.cryptoKey && landing && !S(win).api.secure()) bad('A key, for a page not brought safely,');
      if (s.cryptoKey) return keep(brand(oCreate(win.CryptoKey.prototype), { ...s, shown: undefined, listed: undefined }));
      if (s.items && tag === '[object FileList]') return keep(makeList(FileList.prototype, fileListHandler, { items: s.items.map((f) => copy(f, depth + 1)) }));
      if (s.w !== undefined && s.h !== undefined) return keep(new DOMRect(s.x, s.y, s.w, s.h));
      bad(`${tag.slice(8, -1)} object`);
    }
    switch (tag) {
      case '[object Array]': { const c = keep(new Array(v.length)); for (const k of Object.keys(v)) c[k] = copy(v[k], depth + 1); return c; }
      case '[object Date]': return keep(new Date(+v));
      case '[object RegExp]': return keep(new RegExp(v.source, v.flags));
      case '[object Boolean]': case '[object Number]': case '[object String]': case '[object BigInt]': return keep(Object(v.valueOf()));
      case '[object Map]': { const c = keep(new Map()); for (const [k, x] of [...v]) c.set(copy(k, depth + 1), copy(x, depth + 1)); return c; }
      case '[object Set]': { const c = keep(new Set()); for (const x of [...v]) c.add(copy(x, depth + 1)); return c; }
      case '[object ArrayBuffer]': if (v.detached) bad('A buffer that was given away'); { const c = keep(v.resizable ? new ArrayBuffer(v.byteLength, { maxByteLength: v.maxByteLength }) : new ArrayBuffer(v.byteLength)); new Uint8Array(c).set(new Uint8Array(v)); return c; } // (`slice` would make it in the window it comes from.)
      case '[object SharedArrayBuffer]': return bad('Shared memory');
      case '[object WebAssembly.Module]': { const c = stored || farApart ? null : newRealm.wasm(v); return c === null ? bad('A module of WebAssembly') : keep(c); }
      case '[object DataView]': return keep(new win.DataView(copy(v.buffer, depth + 1), v.byteOffset, v.byteLength));
      case '[object Promise]': case '[object WeakMap]': case '[object WeakSet]': case '[object WeakRef]': case '[object Generator]': return bad(tag);
    }
    if (ArrayBuffer.isView(v)) return keep(new win[v[Symbol.toStringTag]](copy(v.buffer, depth + 1), v.byteOffset, v.length));
    if (Error.isError(v)) {
      const name = ['EvalError', 'RangeError', 'ReferenceError', 'SyntaxError', 'TypeError', 'URIError'].includes(v.name) ? v.name : 'Error';
      const m = oGetDesc(v, 'message'), c = keep(m && 'value' in m ? new win[name](str(m.value)) : new win[name]());
      if (Object.hasOwn(v, 'cause')) oPut(c, 'cause', copy(v.cause, depth + 1), true, undefined, true);
      return c;
    }
    if (tag.startsWith('[object WebAssembly.')) bad(tag);
    const c = keep({});
    for (const k of Object.keys(v)) { const x = copy(v[k], depth + 1); if (k in c) oPut(c, k, x, true, true, true); else c[k] = x; }
    return c;
  };
  return copy(value, 0);
}
/** The copy of a message, with what it transfers: { data, ports, moved }. `options` = a list or { transfer }. */
function cloneMessage(value, options) {
  const given = options === undefined || options === null ? undefined : typeof options === 'object' && Symbol.iterator in options ? options : dict(options).transfer;
  if (given !== undefined && (given === null || typeof given !== 'object' || typeof given[Symbol.iterator] !== 'function')) throw new TypeError('The list of transferred values is not a sequence');
  const list = given === undefined ? [] : [...given], ports = [], buffers = [], streams = [], drawn = [], sounds = [];
  for (const x of list) {
    if (x === null || (typeof x !== 'object' && typeof x !== 'function')) throw new TypeError('A transferred value is not an object');
    if (branded(x) && S(x).port && !S(x).away && !S(x).closed && !ports.includes(x)) ports.push(x);
    else if (branded(x) && (S(x).bitmap || S(x).offscreen) && !drawn.includes(x)) { canvasKit().mayGive(S(x)); drawn.push(x); }
    else if (branded(x) && S(x).audioData && !sounds.includes(x)) { if (S(x).closed) fail('DataCloneError', 'A closed AudioData cannot be transferred'); sounds.push(x); }
    else if (Object.prototype.toString.call(x) === '[object ArrayBuffer]' && !x.detached && !buffers.includes(x)) buffers.push(x);
    else if (isStream(x) && !streams.includes(x)) streams.push(x);
    else fail('DataCloneError', 'A value cannot be transferred');
  }
  // The ports stay themselves in the copy; the receiver puts its own in their place.
  const data = structuredClone(value, false, new Map([...ports, ...streams, ...drawn].map((p) => [p, p])));
  for (const p of ports) if (S(p).away) fail('DataCloneError', 'A port was already given away');
  for (const s of streams) checkStream(s);
  for (const b of buffers) b.transfer();
  // (A transferred AudioData is closed here: the copy has its samples.)
  for (const x of sounds) audioDataKit().closeData(S(x));
  return { data, ports: ports.map(sendPort), streams: streams.map(sendStream), drawn: drawn.map((x) => ({ from: x, state: canvasKit().giveAway(S(x)) })) };
}
/** Takes a port from its owner: { from, state }. */
function sendPort(p) {
  const s = S(p), carrier = { port: true, from: p, other: s.other, queue: s.queue, started: false, working: false, away: false, carried: true };
  if (s.other) s.other.other = carrier;
  Object.assign(s, { away: true, other: null, queue: [], started: false });
  return carrier;
}
/** The message as the scripts of this window (or worker) get it. */
let landing = false;
/** Pages that may never touch one another (another site, or an origin that wants to be apart) do not share modules of WebAssembly. */
const clusterOf = (d) => { const o = originOf(d), t = originText(d); return t === 'null' ? o : d.keyed ? `${t} apart` : siteText(t); };
let farApart = false;
function receiveMessage({ data, ports, streams = [], drawn = [] }, foreign = false) {
  farApart = foreign;
  const mine = ports.map(landPort), flows = streams.map((s) => [s.from, landStream(s)]).concat(drawn.map((d) => [d.from, canvasKit().land(d.state)]));
  landing = true;
  try { return { data: structuredClone(data, false, new Map([...ports.map((c, i) => [c.from, mine[i]]), ...flows])), ports: mine }; } catch { return { data: null, ports: [], failed: true }; } finally { landing = farApart = false; }
}
/** A port of this window in the place of one that was sent. */
function landPort(carrier) {
  const p = newPort(), s = S(p);
  s.other = carrier.other; s.queue = carrier.queue;
  if (s.other) s.other.other = s;
  return p;
}
const movePort = (p) => landPort(sendPort(p));
/** A MessageEvent of the browser; `data` may be undefined. */
function messageEvent(type, init) { const e = makeEvent(MessageEvent, type, init); S(e).data = init.data; Object.freeze(S(e).ports); return e; }
