// Windows kept apart ("browsing context group switches", HTML 7.1.3): a site says with `Cross-Origin-Opener-Policy`
// that its page shares no window with pages that do not say the same. The tab then begins anew: who has opened it holds
// a closed window, it has no opener and no name. (`Cross-Origin-Embedder-Policy`: at the end of this file.)
// A document keeps { v: the policy, r: the one that is only tried out, to / rto: the names of the places for reports }.

const NO_COOP = Object.freeze({ v: 'unsafe-none', r: 'unsafe-none', to: null, rto: null });
/** Reads a header as an Item; null = there is none, or it is not one. */
const sfOne = (headers, name) => { const t = headerOf(headers, name); return t === null ? null : sfDictionary(t, true); };
const EMBEDDERS = new Set(['require-corp', 'credentialless']);
/** Does the header ask for resources to be let in one by one? */
const embeds = (headers, name) => EMBEDDERS.has(sfOne(headers, name)?.v?.token);
/** "Obtain an opener policy"; `url` = where the answer came from. */
function openerPolicy(headers, url) {
  const a = sfOne(headers, 'cross-origin-opener-policy'), b = sfOne(headers, 'cross-origin-opener-policy-report-only');
  if ((a === null && b === null) || !trustworthy(url)) return NO_COOP;
  const out = { ...NO_COOP }, place = (x) => { const t = x.p?.find(([k]) => k === 'report-to')?.[1]; return typeof t === 'string' ? t : null; };
  const value = (x, coep) => { const t = x.v?.token; return t === 'same-origin' ? (coep() ? 'same-origin-plus-coep' : t) : t === 'same-origin-allow-popups' || t === 'noopener-allow-popups' ? t : 'unsafe-none'; };
  const safe = () => embeds(headers, 'cross-origin-embedder-policy');
  if (a !== null) { out.v = value(a, safe); out.to = place(a); }
  if (b !== null) { out.r = value(b, () => safe() || embeds(headers, 'cross-origin-embedder-policy-report-only')); out.rto = place(b); }
  return out;
}
/** The policy that a page without an address of its own takes from document `d`. */
function openerPolicyFrom(d) {
  if (!d?.view || S(d.view).dead) return d?.coop ?? NO_COOP;
  const top = S(S(topOf(d.view)).api.document);
  return sameOrigin(d, top) ? top.coop ?? NO_COOP : NO_COOP;
}
/** "Check if COOP values require a browsing context group switch". `fresh` = the window has shown nothing yet. */
function partsWays(fresh, to, from, now, was) {
  if (fresh) {
    if (now === 'noopener-allow-popups') return true;
    if (now === 'unsafe-none' && (was === 'same-origin-allow-popups' || was === 'noopener-allow-popups')) return false;
  }
  if (now === 'unsafe-none' || was === 'unsafe-none') return now !== was;
  return now !== was || to !== from;
}
/** A navigation of tab `t` begins, sent by document `by`: what its answers are held against. */
function partingOf(t, by) {
  const d = S(S(t.frame).api.document);
  // (A window that has shown nothing yet speaks for the page that has opened it.)
  return { cut: false, tried: false, url: S(t.frame).initial && !d.begun && d.url === 'about:blank' ? t.from.url : d.url, origin: originOf(d), coop: d.coop ?? NO_COOP, places: d.endpoints, source: sameOrigin(d, by) };
}
/** "Enforce a response's opener policy": one more page on the way. */
function partAt(t, f, url, origin, coop, places, referrer) {
  const was = f.parting, d = S(S(t.frame).api.document), fresh = S(t.frame).initial && !d.begun, crowd = [X.tab, ...X.tabs].some((x) => x !== t && x.group === t.group);
  const now = f.parting = { ...was, url, origin, coop, places, source: true };
  if (fresh) t.firstUrl ??= url;
  const tell = (trying) => {
    if (!crowd) return;
    const near = origin === was.origin, body = (c, more) => ({ disposition: trying ? 'reporting' : 'enforce', effectivePolicy: trying ? c.r : c.v, ...more });
    coopReport(url, places, trying ? coop.rto : coop.to, body(coop, { previousResponseURL: near ? reportUrl(was.url) : '', referrer: referrer ?? '', type: 'navigation-to-response' }), d);
    coopReport(was.url, was.places, trying ? was.coop.rto : was.coop.to, body(was.coop, { nextResponseURL: near || was.source ? reportUrl(url) : '', type: 'navigation-from-response' }), d);
  };
  if (partsWays(fresh, origin, was.origin, coop.v, was.coop.v)) { now.cut = true; tell(false); }
  const { r } = coop, old = was.coop;
  if (partsWays(fresh, origin, was.origin, r, old.r) && (partsWays(fresh, origin, was.origin, coop.v, old.r) || partsWays(fresh, origin, was.origin, r, old.v))) { now.tried = true; tell(true); }
}
/** An answer of the network for a tab; gives back why it cannot be shown, or null. */
function partAtAnswer(t, f, a, url, referrer) {
  const coop = openerPolicy(a.headers, url), boxed = f.box !== null || policiesFrom(a.headers, url).some((p) => p.dirs.sandbox && !p.report);
  const open = !boxed || ((f.box === null || f.box.has('allow-same-origin')) && policiesFrom(a.headers, url).every((p) => !p.dirs.sandbox || p.report || p.dirs.sandbox.map(lower).includes('allow-same-origin')));
  partAt(t, f, url, open ? originOfUrl(url) : `null:${f.id}`, coop, endpointsIn(a.headers, url), referrer);
  // (Its own policy may put it in a sandbox: then it is alone anyway.)
  return f.box !== null && coop.v !== 'unsafe-none' ? 'a page that wants a window of its own cannot be shown in a sandbox' : null;
}
/** A report of the kind `coop` leaves for the place called `name`. */
function coopReport(url, places, name, body, d) {
  const to = name === null ? undefined : places?.get(name);
  if (to !== undefined) queueReport(to, { age: 0, body, type: 'coop', url: reportUrl(url), user_agent: 'Mozilla/5.0 (CyberUniverse; x86_64) CyberWeb/1.0' }, d);
}
/** The tab has a new window, which nobody else can reach; `old` = the one before, `kept` = it stays for Back. */
function partTab(t, old, kept) {
  for (const x of [X.tab, ...X.tabs]) if (x.opener === t) x.opener = null;
  // Who still holds the old window holds a closed one.
  if (!kept) S(old).tab = { tab: t.tab, gone: true, closing: true, frame: old, going: null, opener: null, group: t.group, targetName: '', size: t.size, hist: [], at: 0 };
  t.opener = null;
  t.targetName = '';
  t.stands = undefined;
  t.apart = undefined;
  t.group = X.groups = (X.groups ?? 0) - 1;
}

// ---- what a policy that is only tried out would break: the uses of windows that would then be out of reach. Nobody looks
// until some page here has such a policy (`X.watching`).

/** The tab stays in its group, but would not if the policy counted ("virtual browsing context group ID"). */
function wouldPart(t) {
  t.apart = X.groups = (X.groups ?? 0) - 1;
  if (X.watching) return;
  X.watching = true;
  for (const w of X.windows) if (S(w).outer) newRealm.watch(S(w).outer, watcher);
}
const groupAsTried = (t) => t.apart ?? t.group;
const watcher = {
  __proto__: null,
  get(w, k, r) { touched(w, k); return rGet(w, k, r); },
  // (On the window itself: its stand-in, used from here, would show the side that other sites see.)
  set(w, k, v) { if (k === 'location') touched(w, k); return rSet(w, k, v); },
};
/** What pages of other sites may use of a window. */
const OPEN_NAMES = new Set(['postMessage', 'close', 'focus', 'blur', 'closed', 'location', 'length', 'window', 'self', 'frames', 'opener', 'parent', 'top']);
/** "Check if an access between two browsing contexts should be reported": a script has used `k` of window `w`. */
function touched(w, k) {
  const from = caller();
  if (typeof k !== 'string' || from === undefined || S(w).dead || S(from).dead || S(from).worker || S(w).worker) return;
  const a = tabOf(from), b = tabOf(w);
  if (!a || !b || a === b || groupAsTried(a) === groupAsTried(b)) return;
  const da = S(S(topOf(from)).api.document), db = S(S(topOf(w)).api.document);
  if ((da.coop ?? NO_COOP).r === 'unsafe-none' && (db.coop ?? NO_COOP).r === 'unsafe-none') return;
  let name = k;
  if (!OPEN_NAMES.has(k)) {
    const l = childFrames(S(S(w).api.document));
    if (/^\d+$/.test(k)) { if (!l[k]) return; name = 'indexed'; } else { if (!l.some((x) => holderName(x) === k) && !(sameOrigin(S(S(from).api.document), S(S(w).api.document)) && S(w).api.named(k))) return; name = 'named'; }
  }
  // (Nothing is said about what frames of other sites do.)
  const alike = (x, top) => { for (let y = x; ; y = docState(S(y).frame).view) { if (!sameOrigin(S(S(y).api.document), top)) return false; if (!S(y).frame) return true; } };
  if (!alike(from, da) || !alike(w, db)) return;
  const under = (x, h) => { for (let y = x; ; y = docState(S(y).frame).view) { if (tabHolder(y) === h) return true; if (!S(y).frame) return false; } };
  const rel = b.opener && under(from, b.opener) ? 'opener' : a.opener && under(w, a.opener) ? 'openee' : 'other';
  // (The same use is told once.)
  const all = (da.touches ??= new WeakMap()), key = `${name} ${rel}`;
  let told = all.get(db);
  if (!told) all.set(db, (told = new Set()));
  if (told.has(key)) return;
  told.add(key);
  const address = (me, d) => (sameOrigin(me, d) ? reportUrl(d.url) : '');
  const inner = S(S(from).api.document), target = S(S(w).api.document), first = (me, t) => (originOf(me) === t.maker && t.firstUrl ? reportUrl(t.firstUrl) : '');
  const say = (d, type, more) => ({ disposition: 'reporting', effectivePolicy: d.coop.r, property: name, type, ...more });
  if (da.coop && da.coop.r !== 'unsafe-none') {
    const [, line, column, file] = /^(\d+) (\d+) (.*)$/s.exec(newRealm.where(undefined, true) ?? '') ?? [], at = file ? { sourceFile: reportUrl(file), lineNumber: +line, columnNumber: +column } : {};
    const body = rel === 'opener' ? say(da, 'access-from-coop-page-to-openee', { openeeURL: address(da, target), initialPopupURL: first(da, b), ...at })
      : rel === 'openee' ? say(da, 'access-from-coop-page-to-opener', { openerURL: address(da, target), referrer: da.referrer ?? '', ...at }) : say(da, 'access-from-coop-page-to-other', { otherDocumentURL: address(da, target), ...at });
    S(da.view).api.reportOf('coop-access-violation', body, undefined);
    coopReport(da.url, da.endpoints, da.coop.rto, body, da);
  }
  if (db.coop && db.coop.r !== 'unsafe-none') {
    const body = rel === 'opener' ? say(db, 'access-to-coop-page-from-opener', { openerURL: address(db, inner), referrer: db.referrer ?? '' })
      : rel === 'openee' ? say(db, 'access-to-coop-page-from-openee', { openeeURL: address(db, inner), initialPopupURL: first(db, a) }) : say(db, 'access-to-coop-page-from-other', { otherDocumentURL: address(db, inner) });
    coopReport(db.url, db.endpoints, db.coop.rto, body, db);
  }
}

// ---- `Cross-Origin-Embedder-Policy` (HTML 7.1.4): nothing of other sites comes into the page unasked. A document (or a worker)
// keeps in `coep` { v: the policy, r: the one that is only tried out, to / rto: the names of the places for reports };
// undefined = none, which is nearly always.

/** "Obtain an embedder policy"; `url` = where the answer came from. */
function embedderPolicy(headers, url) {
  const a = sfOne(headers, 'cross-origin-embedder-policy'), b = sfOne(headers, 'cross-origin-embedder-policy-report-only');
  if ((a === null && b === null) || !trustworthy(url)) return undefined;
  const value = (x) => (EMBEDDERS.has(x?.v?.token) ? x.v.token : 'unsafe-none'), place = (x) => { const t = x?.p?.find(([k]) => k === 'report-to')?.[1]; return typeof t === 'string' ? t : null; };
  const out = { v: value(a), r: value(b), to: place(a), rto: place(b) };
  return out.v === 'unsafe-none' && out.r === 'unsafe-none' ? undefined : out;
}
/** "Serialize a response URL for reporting". */
const askedUrl = (u) => u.replace(/#.*$/s, '').replace(/^([a-z]+:\/\/)[^/@?]*@/, '$1');
function embedderReport(d, trying, body) {
  const name = trying ? d.coep.rto : d.coep.to;
  if (d.view && !S(d.view).dead) S(d.view).api.reportOf('coep', { ...body, disposition: trying ? 'reporting' : 'enforce' }, name === null ? undefined : d.endpoints?.get(name));
}
/** "Cross-origin resource policy internal check": does `policy` of the page keep this answer out? `cred` = it was asked for with cookies. */
function keptOut(policy, headers, o, url, nav, cred) {
  if (nav && policy === 'unsafe-none') return false;
  let v = headerOf(headers, 'cross-origin-resource-policy');
  if (v !== 'same-origin' && v !== 'same-site' && v !== 'cross-origin') v = policy === 'require-corp' || (policy === 'credentialless' && (cred || nav)) ? 'same-origin' : null;
  return v !== null && !resourceFits(v, o, url);
}
/** "Cross-origin resource policy check" of an answer of another site for document `d`, with its reports. `first` = the address that was asked for. */
function mayUse(d, o, headers, url, { first = url, dest = '', nav = false, cred = true } = {}) {
  const p = d?.coep;
  if (p === undefined) return nav || resourceAllowed(headers, o, url);
  const tell = (trying) => embedderReport(d, trying, { type: 'corp', blockedURL: askedUrl(first), destination: dest });
  if (keptOut('unsafe-none', headers, o, url, nav, cred)) return false;
  if (p.r !== 'unsafe-none' && keptOut(p.r, headers, o, url, nav, cred)) tell(true);
  if (!keptOut(p.v, headers, o, url, nav, cred)) return true;
  tell(false);
  return false;
}
/** May a page with policy `theirs` be shown in (or a worker run for) document `d`? `what` = 'navigation' or 'worker initialization'. */
function embedsWell(d, theirs, url, what) {
  const p = d?.coep;
  if (p === undefined || (theirs !== undefined && theirs.v !== 'unsafe-none')) return true;
  const tell = (trying) => embedderReport(d, trying, { type: what, blockedURL: askedUrl(url) });
  if (p.r !== 'unsafe-none') tell(true);
  if (p.v === 'unsafe-none') return true;
  tell(false);
  return false;
}
/** "Cross-Origin-Embedder-Policy allows credentials": `credentialless` sends no cookies with what other sites give without being asked. */
const cookiesGo = (d, same) => same || d?.coep?.v !== 'credentialless';
/** The policies that an address made here (`blob:`) takes with it. */
const policyBox = (d) => ({ csp: copyPolicies(d), coep: d.coep });
