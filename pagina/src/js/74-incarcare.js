// Files brought for the page itself (scripts, modules, frames, tabs, workers, images, style sheets) and what every request
// says about where it comes from: Referer, Origin, Sec-Fetch-* (Fetch Metadata), whose cookies may go (SameSite).
// Used when the page engine lets everything go through `Pagina::request` (`requests_all`).

const ALL = (X.all ??= hAll());

// ---- sites (HTML 7.1.1, "schemelessly same site" is never enough here)

const siteParts = (o) => /^([a-z]+):\/\/(\[[^\]]*\]|[^:/]*)/.exec(o);
/** Two origins ("https://a.ro:1") of the same site. */
function sameSiteOrigins(a, b) {
  if (a === b) return true;
  const x = siteParts(a), y = siteParts(b);
  return x !== null && y !== null && x[1] === y[1] && hSite(x[2]) === hSite(y[2]);
}
/** "Sec-Fetch-Site": how the asking origin stands to all the addresses of a request, redirects included. */
function relation(o, urls) {
  let out = 'same-origin';
  for (const u of urls) {
    const t = originOfUrl(u);
    if (t === o) continue;
    if (!sameSiteOrigins(o, t)) return 'cross-site';
    out = 'same-site';
  }
  return out;
}
/** Whose cookies go (cookies.rs, `From`): 0 = those of the same site, 1 = a link followed from another site, 3 = a form sent by one, 2 = any other request of another site. */
function cookieSide(r, urls) {
  if (r.side !== undefined) return r.side;
  const far = (o) => !o.startsWith('file:') && urls.some((u) => !sameSiteOrigins(o, originOfUrl(u))), d = r.doc;
  if (d === null) return 0;
  if (r.top) return !far(originOf(d)) ? 0 : r.method === 'GET' || r.method === 'HEAD' ? 1 : 3;
  if (far(originOf(d))) return 2;
  // All the pages around count too.
  for (let w = (r.inside ?? d).view; w; ) {
    if (far(originOf(S(S(w).api.document)))) return 2;
    const f = S(w).frame;
    w = f ? docState(f).view : null;
  }
  return 0;
}
/** Whose answers the browser may remember for a document: the site of the whole page, and that of the frame. */
function partitionOf(d) {
  if (!d || !X.framed || !d.view) return d ? siteText(originOf(d)) : '';
  return `${siteText(originOf(S(S(topOf(d.view)).api.document)))} ${siteText(originOf(d))}`.replace(/^(\S+) \1$/, '$1');
}
const siteText = (o) => { const p = siteParts(o); return p === null ? o : `${p[1]}://${hSite(p[2])}`; };
/** The same for `document.cookie`. */
const cookieSideOf = (d) => (X.framed ? cookieSide({ doc: d, method: 'GET' }, [d.url]) : 0);

// ---- referrer (Referrer Policy)

const REFERRER_POLICIES = new Set(['no-referrer', 'no-referrer-when-downgrade', 'same-origin', 'origin', 'strict-origin', 'origin-when-cross-origin', 'strict-origin-when-cross-origin', 'unsafe-url']);
const OLD_POLICIES = { never: 'no-referrer', default: 'strict-origin-when-cross-origin', always: 'unsafe-url', 'origin-when-crossorigin': 'origin-when-cross-origin' };
/** The last policy we know in a `Referrer-Policy` header, or ''. */
const headerPolicy = (text) => (text === null ? '' : lower(text).split(',').map((x) => x.trim()).filter((x) => REFERRER_POLICIES.has(x)).pop() ?? '');
/** The policy of a document: the last good `<meta name=referrer>`, else the header, else that of the page that made it. */
function policyOf(d) {
  for (const id of d.view && !S(d.view).worker ? hByAttr(d.id, 'name', 'referrer', true).reverse() : []) {
    if (hName(id)[2] !== 'meta') continue;
    const v = lower((hAttr(id, 'content') ?? '').trim()), p = OLD_POLICIES[v] ?? v;
    if (REFERRER_POLICIES.has(p)) return p;
  }
  return d.policy ?? '';
}
/** The address a document gives as its referrer: a `srcdoc` one uses that of the page around. */
function referrerUrl(d) {
  for (let i = 0; i < 10 && d.url.startsWith('about:srcdoc') && d.view && S(d.view).frame; i++) d = docState(S(d.view).frame);
  return d.url;
}
/** The referrer for a request of document `d` to the address parts `p`; null = none. */
function referrerText(from, policy, p) {
  const f = from === '' ? null : hUrlParse(from, null);
  if (!f || !/^https?:$/.test(f[PROTOCOL])) return null;
  const short = `${f[ORIGIN]}/`, same = f[ORIGIN] === p[ORIGIN], down = f[PROTOCOL] === 'https:' && !trustworthy(p[HREF]);
  let full = f[HREF].replace(/#.*$/s, '').replace(/^([a-z]+:\/\/)[^/@]*@/, '$1');
  if (full.length > 4096) full = short;
  switch (policy || 'strict-origin-when-cross-origin') {
    case 'no-referrer': return null;
    case 'origin': return short;
    case 'unsafe-url': return full;
    case 'same-origin': return same ? full : null;
    case 'strict-origin': return down ? null : short;
    case 'origin-when-cross-origin': return same ? full : short;
    case 'no-referrer-when-downgrade': return down ? null : full;
    default: return same ? full : down ? null : short;
  }
}
const trustworthy = (u) => /^(?:https|wss|file|data|blob):|^https?:\/\/(?:localhost|127\.0\.0\.1|\[::1\]|[^/:]*\.localhost)(?:[:/]|$)/.test(u);

/** The headers that say where a request comes from. `o` = the origin it has now ('null' after some redirects). */
function contextHeaders(sent, r, { p, urls, origin, method, cors, policy }) {
  const same = p[ORIGIN] === origin;
  if (cors) sent.push(['Origin', origin]);
  else if (method !== 'GET' && method !== 'HEAD') {
    const down = origin.startsWith('https:') && !trustworthy(p[HREF]);
    const hide = policy === 'no-referrer' || (policy === 'same-origin' && !same) || (down && policy !== 'unsafe-url' && policy !== 'origin' && policy !== 'origin-when-cross-origin');
    sent.push(['Origin', hide && r.mode !== 'cors' ? 'null' : origin]);
  }
  const ref = referrerText(r.referrer === undefined || r.referrer === 'about:client' ? (r.doc ? referrerUrl(r.doc) : '') : r.referrer, policy, p);
  if (ref !== null) sent.push(['Referer', ref]);
  fetchMetadata(sent, r, urls);
  return ref;
}
function fetchMetadata(sent, r, urls) {
  const u = urls[urls.length - 1];
  if (!trustworthy(u)) return;
  sent.push(['Sec-Fetch-Dest', r.dest || 'empty'], ['Sec-Fetch-Mode', r.mode], ['Sec-Fetch-Site', r.doc ? relation(originOf(r.doc), urls) : r.side ? 'cross-site' : r.from ? relation(r.from, urls) : 'none']);
  if (r.mode === 'navigate' && r.user) sent.push(['Sec-Fetch-User', '?1']);
}
const ACCEPT = { document: 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8', image: 'image/png,image/svg+xml,image/*;q=0.8,*/*;q=0.5', style: 'text/css,*/*;q=0.1' };
const acceptFor = (r) => ACCEPT[r.mode === 'navigate' ? 'document' : r.dest] ?? '*/*';
/** A page brought safely does not bring scripts and frames over plain http (Mixed Content). */
function mixed(r, url) {
  return !r.top && !trustworthy(url) && !!r.doc && safePage(r.inside ?? r.doc);
}
/** `Cross-Origin-Resource-Policy` of an answer that the page could not read: may it be used at all? */
function resourceAllowed(headers, o, url) {
  const v = headerOf(headers, 'cross-origin-resource-policy');
  if (v === null) return true;
  const t = originOfUrl(url);
  if (v === 'same-origin') return t === o;
  if (v === 'same-site') { const x = siteParts(o), y = siteParts(t); return t === o || (x !== null && y !== null && hSite(x[2]) === hSite(y[2]) && (x[1] === 'https' || y[1] !== 'https')); }
  return true;
}
const nosniff = (headers) => { const v = headerOf(headers, 'x-content-type-options'); return v !== null && lower(trimValue(v.split(',')[0])) === 'nosniff'; };

// ---- bringing a file

/** Brings a whole file: `done` gets { error } or the answer with all its bytes. */
function bringFile(r, done) {
  if (r.wants) { const tell = done; done = (a) => tell(a.error === undefined && a.checked !== r.wants && !fitsWants(r.wants, a, r.module) ? { error: 'the content is not the expected one (integrity)' } : a); }
  return doFetch({ method: 'GET', headers: [], bytes: null, redirect: 'follow', credentials: 'include', inner: true, ...r }, (a) => {
    if (a.error !== undefined) { done(a); return; }
    if (a.feed) gather(a.feed, (bytes, error) => done(error === null ? { ...a, feed: undefined, bytes } : { error }));
    else done({ ...a, bytes: a.bytes ?? new Uint8Array(0) });
  });
}
/** May this answer be shown inside the pages around it (`frame-ancestors`, else `X-Frame-Options`)? */
function frameAllowed(a, s) {
  const self = originOfUrl(a.url), around = [];
  for (let d = docState(s); d; d = d.view && S(d.view).frame ? docState(S(d.view).frame) : null) around.push(originOf(d));
  const here = policiesFrom(a.headers, a.url), ok = (p) => around.every((o) => urlFits(p.dirs['frame-ancestors'], hUrlParse(o, null) ?? [], p.self));
  let any = false, good = true;
  for (const p of here) {
    if (p.dirs['frame-ancestors'] === undefined) continue;
    if (!p.report) any = true;
    if (ok(p)) continue;
    if (!p.report) good = false;
    lateReports(a, p, 'frame-ancestors', s);
  }
  if (any) return good;
  const x = new Set((headerOf(a.headers, 'x-frame-options') ?? '').split(',').map((v) => lower(v.trim())).filter((v) => v !== ''));
  if (x.size > 1 && (x.has('deny') || x.has('sameorigin') || x.has('allowall'))) return false;
  if (x.has('deny')) return false;
  return !x.has('sameorigin') || around.every((o) => o === self);
}
const credentialsOf = (s, cors) => (cors === null ? 'include' : lower(cors) === 'use-credentials' ? 'include' : 'same-origin');

if (!frame) hOn('bring', (id, kind, url, a, b, el, tag) => {
  // (`or` = the encoding when neither the file nor its type say it.)
  const give = (ok, x, or = '') => {
    if (!ok) { hGot(id, false); return; }
    const m = typeOf(x.headers);
    return hGot(id, true, x.url, m?.essence ?? '', kind === 'module' || /^(application|text)\/json$|\+json$/.test(m?.essence ?? '') ? 'only utf-8' : m?.params.get('charset') ?? '', x.bytes.slice().buffer, or);
  };
  if (kind === 'frame') {
    const f = X.frames.get(a);
    if (!frameWaits(f)) { give(false); return; }
    // (What an `<object>` has already brought.)
    if (f.ready) { const x = f.ready; f.answer = { headers: x.headers, referrer: x.referrer, status: x.status, times: x.times }; f.charset = give(true, x); return; }
    const { s } = f;
    let stop = doFetch({
      inner: true, redirect: 'follow', credentials: 'include',
      cache: f.reload ? 'no-cache' : 'default',
      url, mode: 'navigate', dest: s.tab ? 'document' : s.local, method: f.method, headers: f.type ? [['Content-Type', f.type]] : [], bytes: f.bytes, doc: f.by, top: !!s.tab, inside: s.tab ? undefined : docState(s),
      referrerPolicy: f.policy, user: f.user, origin: originText(f.by), form: f.form, reload: f.reload, box: f.box,
    }, (x) => {
      // (No content, or a file to keep: the old page stays.)
      const { feed } = x;
      if (notShown(x)) { X.frames.delete(a); if (s.going === f) s.going = null; feed?.drop(); give(false); return; }
      if (x.error === undefined && !s.tab && !frameAllowed(x, s)) x = { error: 'the page does not let itself be shown in a frame' };
      if (x.error !== undefined) feed?.drop();
      if (x.error === undefined) f.answer = { headers: x.headers, referrer: x.referrer, status: x.status, times: x.times, service: x.service, next: x.times.r.next }; else hLog(`${url}: ${x.error}`);
      const up = s.tab ? null : docState(s), of = x.error === undefined ? typeOf(x.headers)?.essence ?? 'text/html' : '';
      const or = !of.startsWith('text/') || XML_TYPE.test(of) ? '' : up && originOfUrl(x.url) === originOf(up) && !up.charset.startsWith('UTF-16') ? up.charset : 'windows-1252';
      if (x.error !== undefined) { give(false); return; }
      // An HTML page is read as it comes.
      if (feed && of === 'text/html') {
        hGotHead(id, x.url, typeOf(x.headers)?.params.get('charset') ?? '', or);
        f.feed = { id, over: false, drop() { feed.drop(); } };
        stop = () => feed.drop();
        let size = 0;
        feed.read((b) => { size += b.length; hGotBytes(id, b.slice().buffer); }, () => { f.feed.over = true; f.feed.size = size; f.feed.ended?.(size); hGotEnd(id); });
        return;
      }
      const whole = (bytes, error = null) => { if (error !== null) { hLog(`${url}: ${error}`); f.answer = undefined; give(false); } else f.charset = give(true, { ...x, bytes }, or); };
      if (feed) gather(feed, whole); else whole(x.bytes ?? new Uint8Array(0));
    });
    // (Nobody waits for it any more, the `load` event neither.)
    f.stop = () => { stop(); hGot(id, false); };
    return;
  }
  // What a module worker imports is asked for by the page that made it.
  const outer = el === true ? S(a).worker : null;
  let keep = null;
  if (outer !== null) el = null;
  const s = el === null || el === undefined ? null : S(wrap(el)), cors = s ? hAttr(s.id, 'crossorigin') : null, policy = s ? lower(hAttr(s.id, 'referrerpolicy') ?? '') : '';
  const r = { url, doc: outer !== null ? S(S(S(a).parent).api.document) : kind === 'module' ? S(S(a).api.document) : docState(s), referrerPolicy: REFERRER_POLICIES.has(policy) ? policy : '', ...(s ? scriptFacts(s) : X.facts[tag] ?? {}) };
  if (kind === 'module') Object.assign(r, { module: true, wants: (s && url === docResolve(scriptSource(s) ?? '', r.doc) ? r.wants : '') || (outer === null && hExpectedHash(r.doc.view, url)) || '', mode: 'cors', dest: b === 1 ? 'json' : b === 5 ? 'style' : b === 2 ? 'text' : 'script', credentials: cors !== null && lower(cors) === 'use-credentials' ? 'include' : 'same-origin' });
  else Object.assign(r, { mode: cors === null ? 'no-cors' : 'cors', dest: 'script', credentials: credentialsOf(s, cors) });
  r.blocking = s !== null && isBlocking(s, docState(s));
  if (outer !== null) {
    const j = X.modulesOfWorkers?.get(a), d = S(S(a).api.document);
    if (b === 0) r.dest = outer === 'shared' ? 'sharedworker' : 'worker';
    Object.assign(r, { credentials: j?.credentials ?? 'same-origin', referrer: d.url, referrerPolicy: d.policy, forWorker: a });
    // A service worker keeps all that it has imported, and starts again from that.
    const sw = j?.service;
    if (sw) {
      if (sw.scripts.has(url) && url !== sw.url) { const bytes = utf8(sw.scripts.get(url)); addTimer(() => give(true, { url, headers: [['Content-Type', 'text/javascript']], bytes }), 0, false, []); return; }
      r.credentials = 'omit';
      if (b === 0) r.dest = 'serviceworker';
      if (sw.reg.via === 'none') r.cache = 'no-cache';
      keep = (x) => sw.scripts.set(url, utf8Text(x.bytes));
    }
  }
  r.origin = originText(r.doc);
  bringFile(r, (x) => {
    const type = x.error === undefined ? typeOf(x.headers)?.essence ?? '' : '';
    if (x.error === undefined && (x.status < 200 || x.status > 299)) x = { error: `status ${x.status}` };
    if (x.error === undefined && kind !== 'module' && nosniff(x.headers) && !SCRIPT_TYPES.has(type)) x = { error: `not a script (${type})` };
    if (x.error === undefined && kind === 'module' && type === '') x = { error: 'a module without a type' };
    if (keep && x.error === undefined) keep(x);
    give(x.error === undefined, x, kind !== 'module' && s ? hEncoding(lower((hAttr(s.id, 'charset') ?? '').trim())) ?? r.doc.charset : '');
  });
});

/** A page that cannot be shown: there is nothing in it, or it is a file to keep. */
function notShown(x) {
  if (x.error !== undefined) return false;
  if (x.status === 204 || x.status === 205 || /^\s*attachment\b/i.test(headerOf(x.headers, 'content-disposition') ?? '')) return true;
  return /^application\/(?:octet-stream|zip|gzip|x-gzip|x-tar|x-rar-compressed|vnd\.rar|x-7z-compressed|x-msdownload|vnd\.android\.package-archive|x-iso9660-image|vnd\.(?:ms-|openxmlformats).*|msword)$/.test(typeOf(x.headers)?.essence ?? '');
}

// ---- what the first picture of the page waits for (HTML 3.1.4, "render-blocking")

const blocksRender = (s) => { const t = hAttr(s.id, 'blocking'); return t !== null && hTokens(lower(t)).includes('render'); };
/** The first picture waits for `s`, if the page has not come to its `<body>` yet. */
function blockRender(s, d, always, byParser = false) { if (headOnly(d, s, byParser)) { (d.blockers ??= new Set()).add(s); s.alwaysBlocks = always; } }
/** (What the parser tells about may have been read a while ago.) */
const headOnly = (d, s, byParser) => d.view !== null && d.readyState === 'loading' && hIsHtml(d.id) && (d.self.body === null || (byParser && hClosest(s.id, 'head') !== null));
/** For `performance`: does the page wait for the file of `s` to be drawn? */
const isBlocking = (s, d) => !!d.blockers?.has(s) || (blocksRender(s) && hClosest(s.id, 'head') !== null);
function unblockRender(s, d = docState(s)) { if (d.blockers?.size) d.blockers.delete(s); }
/** Does `<link rel=expect>` still wait for its element? Yes until the parser has read all of that. */
function stillExpects(s, d) {
  if (!connected(s) || docState(s) !== d || !blocksRender(s) || !hTokens(lower(hAttr(s.id, 'rel') ?? '')).includes('expect')) return false;
  const media = hAttr(s.id, 'media'), href = hAttr(s.id, 'href'), u = href === null ? null : docResolve(href, d);
  if (u === null || !u.includes('#') || (media !== null && asciiTrim(media) !== '' && !S(d.view).api.media(media))) return false;
  const i = u.indexOf('#');
  if (u.slice(0, i) !== d.url.replace(/#.*$/s, '')) return false;
  const id = u.slice(i + 1), e = firstById(d, id) ?? firstById(d, hPercentDecode(id)) ?? hByAttr(d.id, 'name', id).map(wrap).find((x) => S(x).local === 'a') ?? null;
  if (e === null) return true;
  // An element is open while the last thing that the parser has put is in it.
  for (let n = hLast(d.id); n !== null; n = hLast(n)) if (n === S(e).id) return true;
  return false;
}
/** The parser has read more, or the links have changed. */
function lookAtExpected(d) { if (d.expects?.size) for (const s of d.expects) if (!stillExpects(s, d)) d.expects.delete(s); }
/** May the page be drawn now? (Not longer than ten seconds: a page without its styles is better than none.) */
function renderBlocked(d) {
  if (!d.view || S(d.view).dead || S(d.view).api.now() > 10000 + (d.born ??= S(d.view).api.now())) return false;
  if (d.readyState === 'loading') {
    if (d.self.body === null && hIsHtml(d.id)) return true;
    lookAtExpected(d);
    if (d.expects?.size) return true;
  }
  for (const s of d.blockers ?? []) if (connected(s) && (s.alwaysBlocks || blocksRender(s))) return true;
  return false;
}
if (!frame) hOn('mayPaint', (doc) => !renderBlocked(doc === null ? S(document) : S(wrap(doc))));
/** The page engine has shown the page: `first-paint`, `first-contentful-paint`. */
if (!frame) hOn('painted', (content) => {
  const d = S(document);
  if (!d.view || S(d.view).dead) return;
  for (const w of [...X.windows]) if (!S(w).dead && (w === d.view || S(S(w).api.document).readyState !== 'loading' || S(S(w).api.document).self.body !== null)) S(w).api.painted(content);
});

/** What the policy wants to know of the element that asks for a file. */
const scriptFacts = (s) => ({ wants: s.wanted ?? hAttr(s.id, 'integrity') ?? '', ...(X.policed ? { nonce: nonceOf(s), integrity: hAttr(s.id, 'integrity') ?? '', byParser: !!s.byParser } : {}) });
/** A script or a module at an address that does not go over the network (`data:`, `blob:`). */
if (!frame) hOn('mayBring', (kind, url, a, b, el, tag) => {
  if (!X.policed || kind === 'frame') return true;
  const outer = el === true ? S(a).worker : null, s = el === null || el === undefined || el === true ? null : S(wrap(el)), d = outer !== null ? S(S(S(a).parent).api.document) : kind === 'module' ? S(S(a).api.document) : docState(s);
  return !policyStops(d, { dest: outer !== null && b === 0 ? (outer === 'shared' ? 'sharedworker' : 'worker') : kind !== 'module' ? 'script' : b === 1 ? 'json' : b === 5 ? 'style' : b === 2 ? 'text' : 'script', ...(s ? scriptFacts(s) : X.facts[tag] ?? {}) }, hUrlParse(url, null) ?? [], url);
});
/** What `import()` in a script takes from it ("descendant script fetch options"): a number in `X.facts`, 0 = nothing. */
function scriptTag(s) { const nonce = nonceOf(s), said = lower(hAttr(s.id, 'referrerpolicy') ?? ''), p = REFERRER_POLICIES.has(said) ? { referrerPolicy: said } : null; return nonce === '' && !X.policed && p === null ? 0 : X.facts.push({ nonce, byParser: !!s.byParser, ...p }) - 1; }
if (!frame) hOn('scriptTag', (id) => scriptTag(S(wrap(id))));
/** A page that was not shown: its own policy says where to tell it. */
function lateReports(a, p, name, s) {
  const d = { url: a.url, id: -1, csp: [p], referrer: a.referrer ?? '', status: a.status, view: null, origin: originOfUrl(a.url), fallbackBase: a.url }, above = S(docState(s).view);
  const v = { 'document-uri': reportUrl(a.url), referrer: d.referrer, 'violated-directive': name, 'effective-directive': name, 'original-policy': p.text, disposition: p.report ? 'report' : 'enforce', 'blocked-uri': reportUrl(originText(docState(s))), 'status-code': a.status, 'script-sample': '' };
  const group = p.dirs['report-to']?.[0], to = group === undefined ? undefined : endpointsIn(a.headers, a.url).get(group);
  if (group === undefined) for (const t of p.dirs['report-uri'] ?? []) { const u = hResolve(t, a.url); if (u !== null) above.api.send(d, u, v); }
  if (to !== undefined) sendReport(d, to, 'application/reports+json', [{ age: 0, type: 'csp-violation', url: v['document-uri'], user_agent: 'Mozilla/5.0 (CyberUniverse; x86_64) CyberWeb/1.0', body: { blockedURL: v['blocked-uri'], columnNumber: null, disposition: v.disposition, documentURL: v['document-uri'], effectiveDirective: name, lineNumber: null, originalPolicy: p.text, referrer: d.referrer, sample: '', sourceFile: null, statusCode: a.status } }], 'cors');
}
S(win).api.send = (d, u, v) => sendReport(d, u, 'application/csp-report', { 'csp-report': v }, 'no-cors');

/** A script that a worker waits for (`importScripts`): { url, text }, or null. */
function scriptNow(url, cache = 'default') {
  const d = S(document), urls = [], r = { doc: d, dest: 'script', mode: 'no-cors', method: 'GET' };
  let policy = policyOf(d);
  for (let i = 0; i < 20; i++) {
    let p = hUrlParse(url, null);
    if (p !== null && X.policed && upgrades(d) && p[PROTOCOL] === 'http:') { url = toHttps(p); p = hUrlParse(url, null); }
    if (p === null || !/^https?:$/.test(p[PROTOCOL]) || mixed(r, url) || (X.policed && policyStops(d, r, p, urls[0] ?? url, i))) return null;
    urls.push(url);
    const sent = [['Accept', '*/*']];
    const ref = contextHeaders(sent, r, { p, urls, origin: originText(d), method: 'GET', cors: false, policy });
    r.referrer = ref ?? '';
    const a = hRequestNow('GET', url.replace(/#.*$/s, ''), sent.map(([k, v]) => `${k}: ${v}`).join('\n'), null, true, cookieSide(r, urls), cache, partitionOf(d));
    if (a === null) return null;
    const headers = headerList(a[2]), to = REDIRECTS.has(a[0]) ? placeIn(headers) : null;
    if (to !== null) { const n = hUrlParse(to, url); if (n === null) return null; url = n[HREF]; policy = headerPolicy(headerOf(headers, 'referrer-policy')) || policy; continue; }
    const m = typeOf(headers);
    if (a[0] < 200 || a[0] > 299 || !SCRIPT_TYPES.has(m?.essence) || (p[ORIGIN] !== originText(d) && !resourceAllowed(headers, originOf(d), url))) return null;
    return { url, text: textOf(new Uint8Array(a[3]), hEncoding(lower(m.params.get('charset') ?? '')) ?? 'UTF-8') };
  }
  return null;
}

// ---- images and style sheets

/** The address of an image: `src`, or the best of `srcset` (also of the `<source>` before it in a `<picture>`). */
function imageSource(s) {
  const up = hParent(s.id);
  if (up !== null && hKind(up) === ELEMENT && hName(up)[2] === 'picture') {
    for (const c of elementChildren(up)) {
      if (c === s.id) break;
      const set = hAttr(c, 'srcset'), type = hAttr(c, 'type'), media = hAttr(c, 'media');
      if (hName(c)[2] !== 'source' || set === null || (type !== null && !/^image\/(?:png|jpeg|gif|svg\+xml|webp|bmp|x-icon|avif)$/i.test(type.trim()))) continue;
      if (media !== null && !S(docState(s).view).api.media(media)) continue;
      const u = pickImage(set, hAttr(c, 'sizes'));
      if (u !== null) return u;
    }
  }
  const set = hAttr(s.id, 'srcset');
  return (set === null ? null : pickImage(set, hAttr(s.id, 'sizes'))) ?? hAttr(s.id, 'src');
}
/** The `load` event of the page waits for what its elements bring. */
function holdLoad(s) { const d = docState(s); if (d.view && d.readyState !== 'complete') { hHold(d.id); return () => hLetGo(d.id); } return () => {}; }
function loadImage(s) {
  s.image.stop?.();
  const im = s.image, src = imageSource(s), d = docState(s), url = src ? docResolve(src, d) : null, cors = hAttr(s.id, 'crossorigin');
  im.url = url ?? src ?? '';
  const failed = () => { im.stop = undefined; resourceLoaded(s.id, false, 0, 0); };
  if (url === null) { addTimer(failed, 0, false, []); return; }
  const go = holdLoad(s);
  X.imagesLoading.add(s);
  const end = (x) => {
    if (s.image !== im) { go(); return; }
    im.stop = undefined;
    const size = x.error === undefined && !NULL_BODY.has(x.status) ? hShowImage(s.id, x.url, typeOf(x.headers)?.essence ?? '', x.bytes.slice().buffer) : null;
    im.at = performanceNow();
    im.foreign = x.type === 'opaque' || x.type === 'opaqueredirect';
    resourceLoaded(s.id, size !== null, size?.[0] ?? 0, size?.[1] ?? 0);
    go();
  };
  const policy = lower(hAttr(s.id, 'referrerpolicy') ?? '');
  const stop = bringFile({ url, imageSet: src !== hAttr(s.id, 'src') || hAttr(s.id, 'srcset') !== null || (hParent(s.id) !== null && hName(hParent(s.id))[2] === 'picture'), mode: cors === null ? 'no-cors' : 'cors', dest: 'image', credentials: credentialsOf(s, cors), doc: d, origin: originText(d), referrerPolicy: REFERRER_POLICIES.has(policy) ? policy : '', by: 'img' }, end);
  im.stop = () => { stop(); go(); };
}
const PRELOADS = new Set(['fetch', 'font', 'image', 'script', 'style', 'track']);
const MODULE_KINDS = { '': 'script', script: 'script', audioworklet: 'audioworklet', paintworklet: 'paintworklet', serviceworker: 'serviceworker', sharedworker: 'sharedworker', worker: 'worker', json: 'json', style: 'style', text: 'text' };
const IMAGE_TYPE = /^image\/(?:png|apng|jpeg|gif|svg\+xml|webp|bmp|x-icon|avif)$/;
/** Can a file of this type be used for what it is asked? */
function typeFits(as, type) {
  if (type === null || asciiTrim(type) === '') return true;
  const t = parseMime(type)?.essence;
  if (t === undefined) return false;
  switch (as) {
    case 'image': return IMAGE_TYPE.test(t);
    case 'script': return SCRIPT_TYPES.has(t);
    case 'style': return t === 'text/css';
    case 'font': return /^(?:font\/(?:woff2?|ttf|otf|sfnt|collection)|application\/(?:x-)?font-(?:woff2?|ttf|otf|sfnt|opentype|truetype)|application\/vnd\.ms-opentype)$/.test(t);
    case 'track': return t === 'text/vtt';
    default: return true;
  }
}
/** What a `<link rel=preload>` or `modulepreload` asks for; `a(name)` gives its attributes (also from a `Link` header).
 *  null = nothing; false = something that cannot be ("error"). */
function earlyLink(d, a, base = baseUrl(d), policy = '') {
  const rel = hTokens(lower(a('rel') ?? '')), module = rel.includes('modulepreload');
  if (!module && !rel.includes('preload')) return null;
  const named = lower(a('as') ?? ''), as = ENUMERATED.as[2].includes(named) ? named : '', media = a('media'), cors = a('crossorigin'), own = lower(a('referrerpolicy') ?? '');
  if (media !== null && asciiTrim(media) !== '' && !S(d.view).api.media(media)) return null;
  if (module ? a('href') === null || a('href') === '' : !PRELOADS.has(as) || !typeFits(as, a('type'))) return null;
  if (module && !Object.hasOwn(MODULE_KINDS, as)) return false;
  const set = !module && as === 'image' ? a('imagesrcset') : null, text = (set ? pickImage(set, a('imagesizes')) : null) ?? a('href');
  if (!text) return null;
  const url = hResolve(text, base, d.charset);
  if (url === null) return module ? false : null;
  return {
    ...(X.policed ? { nonce: a('nonce') ?? '', early: false } : {}), integrity: module ? a('integrity') ?? hExpectedHash(d.view, url) : as === 'script' || as === 'style' ? a('integrity') ?? '' : '', url, doc: d, origin: originText(d), referrerPolicy: REFERRER_POLICIES.has(own) ? own : policy, by: 'link',
    ...(module ? { mode: 'cors', dest: MODULE_KINDS[as], credentials: cors !== null && lower(cors) === 'use-credentials' ? 'include' : 'same-origin', module: true }
      : { mode: cors === null ? 'no-cors' : 'cors', dest: as === 'fetch' ? '' : as, credentials: credentialsOf(null, cors) }),
  };
}
/** Did an early file come well? */
function earlyFine(r, x) {
  if (x.error !== undefined || (r.module && (x.status < 200 || x.status > 299))) return false;
  if (r.integrity && r.module && !checkIntegrity(r.integrity, x.bytes ?? new Uint8Array(0))) { r.doc.early.delete(earlyKey(r)); return false; }
  const t = typeOf(x.headers)?.essence ?? '';
  return !r.module || (r.dest === 'json' ? /^(?:application|text)\/json$|\+json$/.test(t) : r.dest === 'style' ? t === 'text/css' : r.dest === 'text' || SCRIPT_TYPES.has(t));
}
/** The files named in a `Link` header. */
function linkHeader(d, text) {
  if (!text || !ALL) return;
  for (const m of text.matchAll(/<([^>]*)>((?:\s*;\s*[^\s=;,]+(?:\s*=\s*(?:"(?:[^"\\]|\\.)*"|[^\s;,"]*))?)*)/g)) {
    const names = new Map([['href', m[1].trim()]]);
    for (const p of m[2].matchAll(/;\s*([^\s=;,]+)(?:\s*=\s*(?:"((?:[^"\\]|\\.)*)"|([^\s;,"]*)))?/g)) { const n = lower(p[1]); if (!names.has(n)) names.set(n, p[2] !== undefined ? p[2].replace(/\\(.)/g, '$1') : p[3] ?? ''); }
    const r = earlyLink(d, (n) => names.get(n) ?? null, d.url);
    if (r) askEarly(r);
  }
}
/** The best address of a `srcset`. */
function pickImage(text, sizes = null) {
  const view = hViewport()[0], l = [];
  let width = view;
  for (const p of (sizes ?? '').split(',')) { const m = /^(.*?)\s*(\d*\.?\d+)(px|vw|em|rem)$/i.exec(p.trim()); if (m && (m[1] === '' || win.matchMedia(m[1]).matches)) { width = lower(m[3]) === 'vw' ? (view * m[2]) / 100 : lower(m[3]) === 'px' ? +m[2] : m[2] * 16; break; } }
  for (const m of text.matchAll(/([^\s,]\S*[^\s,])(?:\s+([^,]+))?\s*(?:,|$)/g)) { const d = /^([\d.]+)([wx])$/.exec((m[2] ?? '1x').trim().split(/\s+/)[0]); if (d && (d[2] === 'x' || +d[1] > 0)) l.push([m[1], d[2] === 'x' ? +d[1] : +d[1] / width]); }
  l.sort((x, y) => x[1] - y[1]);
  return (l.find((x) => x[1] >= 1) ?? l[l.length - 1])?.[0] ?? null;
}
/** The parser waits for a script: what the text after it names is asked for now. `items` = [tag, attribute, value …] (html.rs, `ahead`). */
if (!frame) hOn('ahead', (id, items) => {
  const d = S(wrap(id));
  if (!d.view || S(d.view).dead) return;
  let head = d.self.body === null, base = baseUrl(d), based = hByTag(d.id, 'base', HTML, true).some((b) => hAttr(b, 'href') !== null), policy = '', picture = null;
  const media = (m) => m === null || asciiTrim(m) === '' || S(d.view).api.media(m), policies = [];
  const ask = (r) => {
    let p = hUrlParse(r.url, null);
    if (p === null || !/^https?:$/.test(p[PROTOCOL])) return;
    if (X.policed || policies.length) {
      const u = X.policed && upgrades(d) && p[PROTOCOL] === 'http:' ? toHttps(p) : null;
      if (u !== null) p = hUrlParse(u, null);
      // (Nobody is told: the element itself will be stopped when its turn comes.)
      const name = DIRECTIVES[r.dest];
      for (const x of [...(d.csp ?? []), ...policies]) { const dir = x.report ? null : directiveFor(x, name); if (dir !== null && !requestFits(dir[0], dir[1], name, r, p, x.self, 0)) return; }
    }
    if (!mixed(r, p[HREF])) askEarly(r);
  };
  for (const [tag, ...list] of items) {
    const a = (n) => { for (let i = 0; i < list.length; i += 2) if (list[i] === n) return list[i + 1]; return null; };
    const own = lower(a('referrerpolicy') ?? ''), cors = a('crossorigin');
    const common = { doc: d, origin: originText(d), referrerPolicy: REFERRER_POLICIES.has(own) ? own : policy, nonce: a('nonce') ?? '', integrity: a('integrity') ?? '', byParser: true };
    const image = (text) => { const url = text ? hResolve(text, base, d.charset) : null; if (url !== null) ask({ ...common, url, dest: 'image', mode: cors === null ? 'no-cors' : 'cors', credentials: credentialsOf(null, cors), by: tag === 'svg:image' ? 'image' : tag }); };
    switch (tag) {
      case 'body': head = false; break;
      case 'base': if (!based && a('href') !== null) { const u = hResolve(a('href'), base); based = true; if (u !== null && !/^(?:data|javascript):/.test(u)) base = u; } break;
      case 'meta':
        if (lower(asciiTrim(a('http-equiv') ?? '')) === 'content-security-policy') policies.push(...parsePolicies(a('content') ?? '', false, d.url, false));
        else if (lower(a('name') ?? '') === 'referrer') { const v = lower((a('content') ?? '').trim()), p = OLD_POLICIES[v] ?? v; if (REFERRER_POLICIES.has(p)) policy = p; }
        break;
      case 'script': case 'svg:script': {
        const src = tag === 'script' ? a('src') : a('href') ?? a('xlink:href'), type = a('type'), t = type === null ? (a('language') ? `text/${lower(a('language'))}` : '') : lower(asciiTrim(type)), module = t === 'module';
        if (!src || !allows(d, 'allow-scripts') || (!module && (!JS_TYPES.has(t) || (a('nomodule') !== null && tag === 'script')))) break;
        const url = hResolve(src, base, d.charset);
        if (url !== null) ask({ ...common, url, dest: 'script', by: 'script', blocking: head && (hTokens(lower(a('blocking') ?? '')).includes('render') || (!module && a('async') === null && a('defer') === null)), ...(module ? { mode: 'cors', credentials: cors !== null && lower(cors) === 'use-credentials' ? 'include' : 'same-origin' } : { mode: cors === null ? 'no-cors' : 'cors', credentials: credentialsOf(null, cors) }) });
        break;
      }
      case 'link': {
        const rel = hTokens(lower(a('rel') ?? ''));
        if (rel.includes('stylesheet')) {
          const url = a('href') ? hResolve(a('href'), base, d.charset) : null, type = a('type');
          if (url !== null && !rel.includes('alternate') && a('disabled') === null && media(a('media')) && (!type || lower(type.trim()) === 'text/css')) ask({ ...common, url, dest: 'style', blocking: head, mode: cors === null ? 'no-cors' : 'cors', credentials: credentialsOf(null, cors), by: 'link' });
        } else { const r = earlyLink(d, a, base, policy); if (r) ask(r); }
        break;
      }
      case 'picture': picture = { url: null }; break;
      case '/picture': picture = null; break;
      case 'source': if (picture && picture.url === null && a('srcset') && media(a('media')) && (a('type') === null || IMAGE_TYPE.test(lower(a('type').trim())))) picture.url = pickImage(a('srcset'), a('sizes')); break;
      case 'img':
        if (lower(a('loading') ?? '') !== 'lazy') image(picture?.url ?? (a('srcset') ? pickImage(a('srcset'), a('sizes')) : null) ?? a('src'));
        break;
      case 'video': image(a('poster')); break;
      case 'input': if (lower(a('type') ?? '') === 'image') image(a('src')); break;
      case 'svg:image': image(a('href') ?? a('xlink:href')); break;
    }
  }
});
/** `<link rel=preload>` or `modulepreload`: the same request again (another attribute has changed) does nothing. */
function preloadLink(s, d) {
  const r = earlyLink(d, (n) => hAttr(s.id, n)), tell = (ok) => dispatch(s, s.self, makeEvent(Event, ok ? 'load' : 'error'));
  if (r === null) { s.asked = undefined; return; }
  if (r === false) { s.asked = undefined; addTimer(() => tell(false), 0, false, []); return; }
  const k = earlyKey(r);
  if (s.asked === k) return;
  s.asked = k;
  if (X.policed) r.nonce = nonceOf(s);
  const e = askEarly(r), done = (x) => { if (s.asked === k) tell(earlyFine(r, x)); };
  if (e.x) addTimer(() => done(e.x), 0, false, []); else e.waiting.push(done);
}
/** A picture that is not an `<img>`: the poster of a film, a button, one in an SVG. */
function otherPicture(s) {
  const src = s.local === 'video' ? hAttr(s.id, 'poster') : s.local === 'input' ? (inputType(s) === 'image' ? hAttr(s.id, 'src') : null) : s.ns === SVG ? svgAttr(s, 'href') : null, d = docState(s);
  s.pictureStop?.();
  s.pictureStop = undefined;
  if (!src || !d.view || S(d.view).dead) return;
  const url = docResolve(src, d), cors = hAttr(s.id, 'crossorigin'), tell = (ok) => { if (s.local !== 'video') dispatch(s, s.self, makeEvent(Event, ok ? 'load' : 'error')); };
  if (url === null) { addTimer(() => tell(false), 0, false, []); return; }
  const go = holdLoad(s);
  const stop = bringFile({ url, mode: cors === null ? 'no-cors' : 'cors', dest: 'image', credentials: credentialsOf(s, cors), doc: d, origin: originText(d), by: s.local }, (x) => {
    s.pictureStop = undefined;
    const size = x.error === undefined && !NULL_BODY.has(x.status) ? hShowImage(s.id, x.url, typeOf(x.headers)?.essence ?? '', x.bytes.slice().buffer) : null;
    if (s.local === 'image') s.image = { done: true, broken: size === null, w: size?.[0] ?? 0, h: size?.[1] ?? 0, foreign: x.type === 'opaque', url, at: performanceNow() };
    if (s.local === 'video') { s.poster = { done: true, broken: size === null, w: size?.[0] ?? 0, h: size?.[1] ?? 0, url, at: performanceNow() }; X.brought = (X.brought ?? 0) + 1; }
    tell(size !== null);
    go();
  });
  s.pictureStop = () => { stop(); go(); };
}
/** A `<link>` already in the page got `blocking=render`. */
function linkBlocks(s) {
  const d = docState(s), rel = hTokens(lower(hAttr(s.id, 'rel') ?? ''));
  if (rel.includes('expect')) expectChanged(s, d); else if (s.linkStop && rel.includes('stylesheet')) blockRender(s, d, false);
}
/** Only the links in the head can begin to hold the page. */
function expectChanged(s, d, byParser) { if (headOnly(d, s, byParser) && stillExpects(s, d)) (d.expects ??= new Set()).add(s); else lookAtExpected(d); }
/** A `<link>` came into the page or changed: its sheet, or the file it asks for early. */
function linkChanged(s, byParser = false) {
  if (!ALL || s.ns !== HTML || !connected(s) || !docState(s).view) return;
  s.linkStop?.();
  s.linkStop = undefined;
  const rel = hTokens(lower(hAttr(s.id, 'rel') ?? '')), href = hAttr(s.id, 'href'), d = docState(s), as = lower(hAttr(s.id, 'as') ?? ''), type = hAttr(s.id, 'type');
  if (rel.includes('expect') || d.expects?.has(s)) expectChanged(s, d, byParser);
  const sheet = rel.includes('stylesheet'), early = !sheet && (rel.includes('preload') || rel.includes('modulepreload')), later = !sheet && !early && rel.includes('prefetch');
  if (early) { preloadLink(s, d); return; }
  if (X.policed && rel.includes('icon') && href) { const u = docResolve(href, d); if (u !== null && policyStops(d, { dest: 'image' }, hUrlParse(u, null), u)) addTimer(() => dispatch(s, s.self, makeEvent(Event, 'error')), 0, false, []); return; }
  if ((!sheet && !later) || href === null || href === '') return;
  if (sheet ? (type !== null && type !== '' && lower(type.trim()) !== 'text/css') || hAttr(s.id, 'disabled') !== null : false) return;
  const url = docResolve(href, d), cors = hAttr(s.id, 'crossorigin'), policy = lower(hAttr(s.id, 'referrerpolicy') ?? '');
  const tell = (ok) => { s.linkStop = undefined; if (sheet) resourceLoaded(s.id, ok, 0, 0); else dispatch(s, s.self, makeEvent(Event, ok ? 'load' : 'error')); };
  // (A file for the next page: the use it will have is not known.)
  if (url === null) { addTimer(() => tell(false), 0, false, []); return; }
  const letGo = sheet ? holdLoad(s) : () => {};
  // The scripts after a sheet written in the page wait for it: they may ask how things look.
  const blocks = sheet && byParser && d.readyState === 'loading';
  if (blocks) hSheetWaits(d.id, true);
  if (sheet && (byParser || blocksRender(s)) && !rel.includes('alternate') && (hAttr(s.id, 'media') === null || asciiTrim(hAttr(s.id, 'media')) === '' || S(d.view).api.media(hAttr(s.id, 'media')))) blockRender(s, d, byParser, byParser);
  const go = () => { letGo(); unblockRender(s, d); if (blocks) hSheetWaits(d.id, false); };
  const stop = bringFile({
    ...(X.policed ? { nonce: nonceOf(s), integrity: as === 'script' || rel.includes('modulepreload') ? hAttr(s.id, 'integrity') ?? '' : '', early: later } : {}), wants: hAttr(s.id, 'integrity') ?? '',
    blocking: isBlocking(s, d), url, mode: cors === null ? 'no-cors' : 'cors', dest: sheet ? 'style' : '', by: 'link', credentials: credentialsOf(s, cors), doc: d, origin: originText(d),
    referrerPolicy: REFERRER_POLICIES.has(policy) ? policy : '', headers: later ? [['Sec-Purpose', 'prefetch'], ...(as === 'document' ? [['Accept', ACCEPT.document]] : [])] : [],
  }, (x) => {
    let ok = x.error === undefined && (later || (x.status >= 200 && x.status <= 299));
    if (ok && sheet) {
      const m = typeOf(x.headers), same = originOfUrl(x.url) === originText(d);
      ok = m?.essence === 'text/css' || (!nosniff(x.headers) && same && hQuirks(d.id) && m === null);
      if (ok) {
        s.sheetText = sheetDecode(x.bytes, m?.params.get('charset'), hEncoding(lower((hAttr(s.id, 'charset') ?? '').trim())) ?? d.charset);
        s.foreignSheet = !same && cors === null;
        hSheet(s.id, s.sheetText);
      }
    }
    tell(ok);
    go();
  });
  s.linkStop = () => { stop(); go(); };
}
const sheetDecode = (b, label, or = 'UTF-8') => {
  const m = /^@charset "([^"]*)";/.exec(latin1(b.subarray(0, 100))), said = m && hEncoding(lower(m[1].trim()));
  return textOf(b, (label && hEncoding(lower(label.trim()))) ?? (said?.startsWith('UTF-16') ? 'UTF-8' : said) ?? or);
};
/** The images of nodes just made from text or by copying: they are brought even if they are not in the page. */
function filesIn(id) { for (const x of [...(hKind(id) === ELEMENT && ['img', 'audio', 'video'].includes(hName(id)[2]) ? [id] : []), ...hByTags(id, 'img audio video')]) fileArrived(S(wrap(x))); }
/** The parser or a script has put an element with a file of its own into the page. */
function fileArrived(s, byParser = false) { if (s.local === 'link') linkChanged(s, byParser); else if (s.local === 'img') { if (!s.image) imageChanged(s); } else { if (s.local === 'video' || s.local === 'input' || s.local === 'image') otherPicture(s); if (MEDIA_NAMES.has(s.local)) mediaCame(s); } }
/** The headers of the page itself. */
function pageHeaders() {
  const s = S(document);
  const headers = hHeaders() === '' ? [] : headerList(hHeaders());
  s.charset = hPageEncoding();
  s.noStore = /(?:^|,)\s*no-store\s*(?:,|$)/i.test(headerOf(headers, 'cache-control') ?? '');
  s.policy = headerPolicy(headerOf(headers, 'referrer-policy')); s.modified = headerOf(headers, 'last-modified'); s.refresh = headerOf(headers, 'refresh');
  s.keyed = /^\s*\?1\s*(?:;|$)/.test(headerOf(headers, 'origin-agent-cluster') ?? '') && /^https:/.test(s.url);
  s.endpoints = endpointsIn(headers, s.url);
  s.sumRules = sumRulesIn(headers);
  const list = policiesFrom(headers, s.url);
  s.cspBox = undefined;
  for (const p of list) if (p.dirs.sandbox && !p.report) s.cspBox = boxWith(s.cspBox, p.dirs.sandbox);
  setPolicies(s, list);
  if (s.cspBox) putSandbox(s, s.cspBox);
  givePermissions(null, s, headers);
  s.links = headerOf(headers, 'link'); s.clears = headerOf(headers, 'clear-site-data');
}
if (!frame) {
  pageHeaders();
  // (When everything here is ready.)
  hOn('begin', () => { const d = S(document); linkHeader(d, d.links); clearSite(d.clears, d.url, partitionOf(d)); X.services?.begins(d); });
  /** The page was asked for through the engine that shows it (`Page::open_through`), and is here now: what is said about it counts from now on. */
  hOn('arrived', () => {
    const s = S(document);
    if (!hIsHtml(0)) { oSetProto(document, XMLDocument.prototype); s.contentType = 'application/xhtml+xml'; s.html = undefined; }
    pageHeaders();
    pageBegins(null, startTime, 'navigate');
    if (S(win).client) S(win).client.reserved = false;
  });
}
