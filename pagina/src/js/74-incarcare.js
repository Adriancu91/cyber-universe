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
  const side = cookieSide_(r, urls);
  // A browser that keeps cookies from the frames and files of other sites (4 = none go): only who has asked for them (Storage Access API) gets those of its own origin.
  if (side !== 2 || r.own || hFull('thirdparty') !== false) return side;
  if (r.activated || (r.doc?.view && S(r.doc.view).given)) return 2;
  const bare = (o) => (r.socket ? o?.replace(/:\d*$/, '') : o), to = originOfUrl(urls[urls.length - 1]), was = r.mode === 'navigate' ? r.keeps : r.doc?.hasAccess && urls.every((u) => sameSiteOrigins(originOf(r.doc), originOfUrl(u))) ? originOf(r.doc) : undefined;
  return bare(was) === bare(to) ? 2 : 4;
}
function cookieSide_(r, urls) {
  if (r.side !== undefined) return r.side;
  const far = (o) => !o.startsWith('file:') && urls.some((u) => !sameSiteOrigins(o, originOfUrl(u))), d = r.doc;
  if (d === null) return 0;
  if (r.top) return !far(originOf(d)) ? 0 : r.method === 'GET' || r.method === 'HEAD' ? 1 : 3;
  if (far(originOf(d)) || (d.view && S(d.view).worker && (S(d.view).farSite || S(d.view).given))) return 2;
  // All the pages around count too.
  for (let w = (r.inside ?? d).view; w; ) {
    if (far(originOf(S(S(w).api.document)))) return 2;
    const f = S(w).frame;
    w = f ? docState(f).view : null;
  }
  return 0;
}
/** A frame that has asked for its cookies keeps them when it, or a frame of its site, goes to another page of the same origin; that origin. */
function keptAccess(s, by) {
  const was = s.tab || !s.frame || S(s.frame).dead ? null : S(S(s.frame).api.document);
  return was?.hasAccess && sameSiteOrigins(originOf(was), originOf(by)) ? originOf(was) : undefined;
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
function contextHeaders(sent, r, { p, urls, origin, method, cors, policy, cred = false }) {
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
  // Do the cookies of the other site go with it? `inactive` = the user has allowed it, but nobody has asked (Storage Access Headers).
  const access = cred && trustworthy(p[HREF]) ? accessOf(r, method, urls) : null;
  if (access !== null) { sent.push(['Sec-Fetch-Storage-Access', access]); if (access === 'inactive' && headerOf(sent, 'origin') === null) sent.push(['Origin', origin]); }
  return ref;
}
function accessOf(r, method, urls) {
  if (r.top || !r.doc || relation(originOf(r.doc), urls) !== 'cross-site') return null;
  if (cookieSide({ ...r, method }, urls) !== 4) return 'active';
  const u = originOfUrl(urls[urls.length - 1]);
  return hFull('permission', `${u}`, 'storage-access') === 'granted' ? 'inactive' : 'none';
}
function fetchMetadata(sent, r, urls) {
  const u = urls[urls.length - 1];
  if (!trustworthy(u)) return;
  if (hFull('privacy') === true) sent.push(['Sec-GPC', '1']);
  sent.push(['Sec-Fetch-Dest', r.dest || 'empty'], ['Sec-Fetch-Mode', r.mode], ['Sec-Fetch-Site', r.doc ? relation(originOf(r.doc), urls) : r.side ? 'cross-site' : r.from ? relation(r.from, urls) : 'none']);
  if (r.mode === 'navigate' && r.user) sent.push(['Sec-Fetch-User', '?1']);
}
const ACCEPT = { document: 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8', image: 'image/png,image/svg+xml,image/*;q=0.8,*/*;q=0.5', style: 'text/css,*/*;q=0.1', json: 'application/json,*/*;q=0.5', text: 'text/plain,*/*;q=0.5' };
const acceptFor = (r) => ACCEPT[r.mode === 'navigate' ? 'document' : r.dest] ?? '*/*';
/** A page brought safely does not bring scripts and frames over plain http (Mixed Content). */
function mixed(r, url) {
  return !r.top && !trustworthy(url) && !!r.doc && safePage(r.inside ?? r.doc);
}
/** `Cross-Origin-Resource-Policy` of an answer that the page could not read: may it be used at all? */
function resourceAllowed(headers, o, url) {
  const v = headerOf(headers, 'cross-origin-resource-policy');
  return v === null || resourceFits(v, o, url);
}
function resourceFits(v, o, url) {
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
// ---- the policy a page asks of a frame (CSP Embedded Enforcement, W3C draft): `<iframe csp>`, `Sec-Required-CSP`

/** A policy that may be asked of a frame ("serialized-policy" with known kinds of directives, no reports), or null. */
function askablePolicy(t) {
  if (t === null || t.length > 4096 || /[^\t -~]/.test(t) || t.includes(',')) return null;
  let any = false;
  for (const part of t.split(';')) {
    const w = asciiTrim(part);
    if (w === '') continue;
    const name = lower(w.split(/[\t ]+/)[0]);
    if (!/^[a-z0-9-]+$/.test(name) || name === 'report-uri' || name === 'report-to') return null;
    any = true;
  }
  return any ? asciiTrim(t) : null;
}
/** A host-source split: [scheme or '', host, port or '', path or ''], or null. */
function hostSource(w) {
  const m = /^(?:([a-z][a-z0-9+.-]*):\/\/)?(\*|(?:\*\.)?[a-z0-9-]+(?:\.[a-z0-9-]+)*)(?::(\d+|\*))?(\/[^?#]*)?$/i.exec(w);
  return m ? [lower(m[1] ?? ''), lower(m[2]), m[3] ?? '', m[4] ?? ''] : null;
}
const DEFAULT_PORTS = { http: '80', https: '443', ws: '80', wss: '443', ftp: '21' };
const portOf = (port, scheme) => (port === '' ? DEFAULT_PORTS[scheme || 'http'] ?? '' : port);
/** May a thing of scheme `x` be let in by a rule that names scheme `y` ('' = http and https)? */
const schemeIn = (x, y) => y === '' ? x === '' || x === 'http' || x === 'https' : x === y || (y === 'http' && (x === '' || x === 'https')) || (y === 'ws' && x === 'wss');
const hostIn = (x, y) => (y === '*' ? true : y.startsWith('*.') ? x.endsWith(y.slice(1)) : x === y);
const isKeyword = (w) => w.startsWith("'");
const SCHEME_ONLY = /^([a-z][a-z0-9+.-]*):$/;
const unsafeScheme = (s) => s === 'data' || s === 'blob' || s === 'filesystem';
/** Does the expression `w` let in only what the expression `v` lets in too? */
function expressionWithin(w, v) {
  if (w === v) return true;
  if (isKeyword(w) || isKeyword(v)) return false;
  const sw = SCHEME_ONLY.exec(w)?.[1], sv = SCHEME_ONLY.exec(v)?.[1];
  if (v === '*') return w !== '*' && !(sw !== undefined && unsafeScheme(sw));
  if (w === '*') return false;
  if (sv !== undefined) { const s = sw ?? hostSource(w)?.[0]; return s !== undefined && s !== '' && schemeIn(s, sv); }
  if (sw !== undefined) return false;
  const x = hostSource(w), y = hostSource(v);
  if (!x || !y || !schemeIn(x[0], y[0]) || !hostIn(x[1], y[1])) return false;
  if (y[2] !== '*' && (x[2] === '*' || portOf(x[2], x[0]) !== portOf(y[2], y[0] || x[0]))) {
    // (Both the usual ports of their schemes: http://a:80 and https://a:443.)
    if (!(portOf(x[2], x[0]) === DEFAULT_PORTS[x[0] || 'http'] && portOf(y[2], y[0] || x[0]) === DEFAULT_PORTS[y[0] || 'http'])) return false;
  }
  if (y[3] !== '' && y[3] !== '/' && (y[3].endsWith('/') ? !x[3].startsWith(y[3]) : x[3] !== y[3])) return false;
  return true;
}
/** What two expressions both let in, as one expression, or null. */
function bothExpression(a, b) {
  if (a === b) return a;
  if (a === '*') return b === '*' || !(SCHEME_ONLY.test(b) && unsafeScheme(b.slice(0, -1))) ? b : null;
  if (b === '*') return bothExpression(b, a);
  if (expressionWithin(a, b)) return a;
  if (expressionWithin(b, a)) return b;
  const x = hostSource(a), y = hostSource(b);
  if (!x || !y) return null;
  const s = x[0] === y[0] ? x[0] : schemeIn(x[0], y[0]) ? x[0] : schemeIn(y[0], x[0]) ? y[0] : null;
  const h = hostIn(x[1], y[1]) ? x[1] : hostIn(y[1], x[1]) ? y[1] : null;
  const port = x[2] === '*' ? y[2] : y[2] === '*' || x[2] === y[2] ? x[2] : portOf(x[2], x[0]) === portOf(y[2], y[0]) ? x[2] || y[2] : null;
  const path = x[3] === '' || x[3] === '/' ? y[3] : y[3] === '' || y[3] === '/' ? x[3] : x[3].endsWith('/') && y[3].startsWith(x[3]) ? y[3] : y[3].endsWith('/') && x[3].startsWith(y[3]) ? x[3] : x[3] === y[3] ? x[3] : null;
  if (s === null || h === null || port === null || path === null) return null;
  return `${s ? s + '://' : ''}${h}${port ? ':' + port : ''}${path}`;
}
const MARK = /^'(?:nonce|sha256|sha384|sha512)-/;
/** The words of a directive as they count: 'self' as the origin, 'none' as nothing, what has no effect taken out. */
function effectiveWords(words, k, self) {
  let l = words.map((w) => (lower(w) === "'self'" ? self : /^'(?:nonce|sha\d+)-/i.test(w) ? w : lower(w))).filter((w) => w !== "'report-sample'" && w !== null);
  if (l.length === 1 && l[0] === "'none'") return [];
  l = l.filter((w) => w !== "'none'");
  if (l.some((w) => MARK.test(w))) l = l.filter((w) => w !== "'unsafe-inline'");
  const script = k === 'default-src' || k.startsWith('script-src') || k === 'worker-src';
  if (!script) l = l.filter((w) => w !== "'strict-dynamic'");
  else if (l.includes("'strict-dynamic'")) l = l.filter((w) => isKeyword(w) && w !== "'unsafe-inline'" && w !== "'self'");
  return l;
}
/** What two lists both let in. */
function bothLists(a, b) {
  const out = [];
  for (const w of a) {
    if (isKeyword(w)) { if (b.includes(w)) out.push(w); continue; }
    for (const v of b) { if (isKeyword(v)) continue; const c = bothExpression(w, v); if (c !== null && !out.includes(c)) out.push(c); }
  }
  return out;
}
/** Is a list `wa` (effective words) at least as strict as `wb` (effective words)? */
function listWithin(wa, wb) {
  if (wa.length === 0) return true;
  if (wb.length === 0) return false;
  // ('unsafe-inline' does not count next to a nonce or a hash.)
  const marks = (l) => l.some((w) => MARK.test(w)), inline = (l) => l.includes("'unsafe-inline'") && !marks(l);
  if (inline(wa) && !inline(wb)) return false;
  return wa.every((w) => {
    if (w === "'unsafe-inline'") return marks(wa) || inline(wb);
    if (/^'nonce-/.test(w)) return wb.some((v) => /^'nonce-/.test(v));
    if (isKeyword(w)) return wb.includes(w);
    if (w === '*' && wb.includes('http:') && wb.includes('ws:')) return true;
    return wb.some((v) => !isKeyword(v) && expressionWithin(w, v));
  });
}
/** The directives that the comparison knows; others in the policy asked for are not looked at. */
const KNOWN_DIRECTIVES = new Set([...Object.keys(FALLBACKS), 'default-src', 'script-src', 'style-src', 'child-src']);
/** Are the policies `list` (parsed, all kept) together at least as strict as the policy `b` (text), directive by directive? `self` = the
 * origin of the frame's answer. */
function policiesWithin(list, b, self = null) {
  const [pb] = parsePolicies(b, false, '');
  if (!pb) return true;
  return Object.entries(pb.dirs).every(([k, words]) => {
    if (k === 'require-trusted-types-for') return list.some((pa) => (pa.dirs[k] ?? []).some((w) => lower(w) === "'script'"));
    if (k === 'trusted-types') {
      // Names are kept as written; the frame may allow only names that are asked for.
      const names = (l) => l.filter((w) => w !== "'none'"), asked = names(words);
      const given = list.filter((pa) => pa.dirs[k] !== undefined).map((pa) => names(pa.dirs[k]));
      if (given.length === 0) return false;
      const both = given.reduce((a, l) => (a.includes('*') ? l : l.includes('*') ? a : a.filter((w) => l.includes(w))));
      return asked.includes('*') ? !both.includes("'allow-duplicates'") || asked.includes("'allow-duplicates'") : both.every((w) => asked.includes(w));
    }
    if (!KNOWN_DIRECTIVES.has(k)) return true;
    let eff = null;
    for (const pa of list) {
      const f = (FALLBACKS[k] ?? [k]).find((n) => pa.dirs[n] !== undefined);
      if (f === undefined) continue;
      const l = effectiveWords(pa.dirs[f], k, self);
      eff = eff === null ? l : bothLists(eff, l);
    }
    return eff !== null && listWithin(eff, effectiveWords(words, k, self));
  });
}
const policyWithin = (a, b) => policiesWithin(parsePolicies(a, false, ''), b);
/** The answer for a frame that asked for a policy: null = it is not shown; else the answer, with the policy kept by the page in it
 * when the server took it as it is (`Allow-CSP-From`). */
function embeddedAnswer(x, s) {
  const p = s.sentCsp;
  if (!p) return x;
  const from = headerOf(x.headers, 'allow-csp-from'), around = originOf(docState(s));
  const t = from === null ? '' : asciiTrim(from);
  if (t === '*' || (t !== '' && (t === around || originOfUrl(t) === around))) return { ...x, headers: [...x.headers, ['Content-Security-Policy', p]] };
  return policiesWithin(policiesFrom(x.headers, x.url).filter((q) => !q.report), p, originOfUrl(x.url)) ? x : null;
}
/** The policy a frame element asks of what it shows: its own, unless the frame around asks for something stricter. */
function requiredOf(s) {
  if (s.local !== 'iframe' || s.ns !== HTML) return null;
  const own = askablePolicy(hAttr(s.id, 'csp')), d = docState(s), around = d.view ? S(d.view).frame?.sentCsp ?? null : null;
  if (around === null) return own;
  return own !== null && policyWithin(own, around) ? own : around;
}
/** The headers of the request for a frame, with the policy it asks for. */
function requiredHeader(s, headers) {
  const p = s.tab ? null : requiredOf(s);
  s.sentCsp = p;
  return p === null ? headers : [...headers, ['Sec-Required-CSP', p]];
}

/** May this answer be shown inside the pages around it (`frame-ancestors`, what the page around wants, `X-Frame-Options`)? */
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
  if (any && !good) return false;
  if (!embedsWell(docState(s), embedderPolicy(a.headers, a.url), a.times?.url ?? a.url, 'navigation')) return false;
  if (any) return true;
  const x = new Set((headerOf(a.headers, 'x-frame-options') ?? '').split(',').map((v) => lower(v.trim())).filter((v) => v !== ''));
  if (x.size > 1 && (x.has('deny') || x.has('sameorigin') || x.has('allowall'))) return false;
  if (x.has('deny')) return false;
  return !x.has('sameorigin') || around.every((o) => o === self);
}
const credentialsOf = (s, cors) => (cors === null ? 'include' : lower(cors) === 'use-credentials' ? 'include' : 'same-origin');

if (!frame) hOn('importStops', (w) => S(w).worker === 'service');
if (!frame) hOn('bring', (id, kind, url, a, b, el, tag, by) => {
  // (`or` = the encoding when neither the file nor its type say it. Only modules and JSON that is not a classic script are always UTF-8.)
  const give = (ok, x, or = '') => {
    if (!ok) { hGot(id, false); return; }
    const m = typeOf(x.headers);
    return hGot(id, true, x.url, m?.essence ?? '', kind === 'module' || (kind !== 'script' && /^(application|text)\/json$|\+json$/.test(m?.essence ?? '')) ? 'only utf-8' : m?.params.get('charset') ?? '', x.bytes.slice().buffer, or);
  };
  if (kind === 'frame') {
    const f = X.frames.get(a);
    if (!frameWaits(f)) { give(false); return; }
    // (What an `<object>` has already brought.)
    if (f.ready) { const x = f.ready; f.answer = { headers: x.headers, referrer: x.referrer, status: x.status, times: x.times }; f.charset = give(true, x); return; }
    const { s } = f;
    if (s.tab) f.parting = partingOf(s, f.by);
    let stop = doFetch({
      hop: s.tab ? (x, u, ref) => partAtAnswer(s, f, x, u, ref) : undefined,
      inner: true, redirect: 'follow', credentials: 'include',
      cache: f.reload ? 'no-cache' : 'default',
      url, mode: 'navigate', dest: s.tab ? 'document' : s.local, method: f.method, headers: requiredHeader(s, f.type ? [['Content-Type', f.type]] : []), bytes: f.bytes, doc: f.by, top: !!s.tab, inside: s.tab ? undefined : docState(s), keeps: f.keeps = keptAccess(s, f.by),
      referrerPolicy: f.policy, user: f.user, origin: originText(f.by), form: f.form, reload: f.reload, box: f.box,
    }, (x) => {
      // (No content, or a file to keep: the old page stays.)
      let { feed } = x;
      if (notShown(x)) { X.frames.delete(a); if (s.going === f) s.going = null; feed?.drop(); give(false); return; }
      if (x.error === undefined && !s.tab && !frameAllowed(x, s)) x = { error: 'the page does not let itself be shown in a frame' };
      if (x.error === undefined && !s.tab && s.sentCsp) {
        const y = embeddedAnswer(x, s);
        // (Not shown: an empty page of no site, which the page around cannot read.)
        if (y === null) { hLog(`${url}: the frame does not take the policy asked of it (csp)`); feed?.drop(); feed = undefined; x = { ...x, url: 'data:text/html,', headers: [['Content-Type', 'text/html']], feed: undefined, bytes: new Uint8Array(0) }; } else x = y;
      }
      if (x.error !== undefined) feed?.drop();
      if (x.error === undefined) f.answer = { crossed: x.crossed, headers: x.headers, referrer: x.referrer, status: x.status, times: x.times, service: x.service, next: x.times.r.next }; else hLog(`${url}: ${x.error}`);
      const up = s.tab ? null : docState(s), of = x.error === undefined ? typeOf(x.headers)?.essence ?? 'text/html' : '';
      const or = !of.startsWith('text/') || XML_TYPE.test(of) ? '' : up && originOfUrl(x.url) === originOf(up) && !up.charset.startsWith('UTF-16') ? up.charset : of === 'text/html' ? '' : 'windows-1252';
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
  // (For ORB: how to read a script of another site that does not say its encoding.)
  if (s !== null && kind !== 'module') r.hint = hAttr(s.id, 'charset');
  // (Workers have no style sheets.)
  if (b === 5 && outer !== null) { give(false); return; }
  // A module that another one imports: that one asks for it, with the policy with which it came.
  if (typeof by === 'string' && by !== '') { r.referrer = by; const p = X.modulePolicies?.get(by); if (p) r.referrerPolicy = p; }
  if (outer !== null) {
    const j = X.modulesOfWorkers?.get(a), d = S(S(a).api.document);
    if (b === 0) r.dest = outer === 'shared' ? 'sharedworker' : 'worker';
    Object.assign(r, { credentials: S(a).credentials ?? 'same-origin', referrer: d.url, referrerPolicy: d.policy, forWorker: a });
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
  // (An `import()` later in a worker.)
  else if (kind === 'module' && S(a).credentials !== undefined) r.credentials = S(a).credentials;
  // (What a worklet imports is asked for by the page that made it, under its policy.)
  if (kind === 'module' && S(a).worklet) Object.assign(r, { doc: S(S(S(a).parent).api.document), dest: r.dest === 'script' ? 'audioworklet' : r.dest });
  r.origin = originText(r.doc);
  bringFile(r, (x) => {
    const type = x.error === undefined ? typeOf(x.headers)?.essence ?? '' : '';
    if (x.error === undefined && (x.status < 200 || x.status > 299)) x = { error: `status ${x.status}` };
    if (x.error === undefined && kind !== 'module' && nosniff(x.headers) && !SCRIPT_TYPES.has(type)) x = { error: `not a script (${type})` };
    if (x.error === undefined && kind === 'module' && type === '' && b !== 2) x = { error: 'a module without a type' };
    if (keep && x.error === undefined) keep(x);
    if (kind === 'module' && x.error === undefined) { const p = headerPolicy(headerOf(x.headers, 'referrer-policy')) || r.referrerPolicy; if (p) (X.modulePolicies ??= new Map()).set(x.url, p); }
    // (The encoding named by the answer comes before that of the element: HTML, "fetch a classic script".)
    const named = x.error === undefined ? typeOf(x.headers)?.params.get('charset') : undefined;
    give(x.error === undefined, x, kind !== 'module' && s ? (named ? hEncoding(lower(named.trim())) : null) ?? hEncoding(lower((hAttr(s.id, 'charset') ?? '').trim())) ?? r.doc.charset : '');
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
  X.slow.shown();
});

/** What the policy wants to know of the element that asks for a file. */
const scriptFacts = (s) => ({ wants: s.wanted ?? hAttr(s.id, 'integrity') ?? '', ...(X.policed ? { nonce: nonceable(s) ? nonceOf(s) : '', integrity: hAttr(s.id, 'integrity') ?? '', byParser: !!s.byParser } : {}) });
/** A script or a module at an address that does not go over the network (`data:`, `blob:`). */
if (!frame) hOn('mayBring', (kind, url, a, b, el, tag) => {
  if (!X.policed || kind === 'frame') return true;
  const outer = el === true ? S(a).worker : null, s = el === null || el === undefined || el === true ? null : S(wrap(el)), d = outer !== null ? S(S(S(a).parent).api.document) : kind === 'module' ? S(S(a).worklet ? S(S(a).parent).api.document : S(a).api.document) : docState(s);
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
    const a = hRequestNow('GET', url.replace(/#.*$/s, ''), sent.map(([k, v]) => `${k}: ${v}`).join('\n'), null, cookiesGo(d, p[ORIGIN] === originText(d)), cookieSide(r, urls), cache, partitionOf(d));
    if (a === null) return null;
    const headers = headerList(a[2]), to = REDIRECTS.has(a[0]) ? placeIn(headers) : null;
    if (to !== null) { const n = hUrlParse(to, url); if (n === null) return null; url = n[HREF]; policy = headerPolicy(headerOf(headers, 'referrer-policy')) || policy; continue; }
    const m = typeOf(headers);
    if (a[0] < 200 || a[0] > 299 || !SCRIPT_TYPES.has(m?.essence) || (p[ORIGIN] !== originText(d) && !mayUse(d, originOf(d), headers, url, { first: urls[0], dest: 'script' }))) return null;
    return { url, text: textOf(new Uint8Array(a[3]), hEncoding(lower(m.params.get('charset') ?? '')) ?? 'UTF-8') };
  }
  return null;
}

// ---- images and style sheets

/** The `load` event of the page waits for what its elements bring. */
function holdLoad(s) { const d = docState(s); if (d.view && d.readyState !== 'complete') { hHold(d.id); return () => hLetGo(d.id); } return () => {}; }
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
        if (url !== null) ask({ ...common, url, dest: 'script', by: 'script', blocking: head && (hTokens(lower(a('blocking') ?? '')).includes('render') || (!module && a('async') === null && a('defer') === null)), ...(module ? { mode: 'cors', credentials: cors !== null && lower(cors) === 'use-credentials' ? 'include' : 'same-origin' } : { mode: cors === null ? 'no-cors' : 'cors', credentials: credentialsOf(null, cors), hint: a('charset') }) });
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
  const e = askEarly(r), done = (x) => {
    if (s.asked !== k) return;
    const ok = earlyFine(r, x);
    // A CSS module is made now: a declarative shadow root may name it (`shadowrootadoptedstylesheets`).
    if (ok && r.module && r.dest === 'style' && d.view && !S(d.view).dead) S(d.view).api.earlySheet(utf8Text(x.bytes ?? new Uint8Array(0)), r.url);
    tell(ok);
  };
  if (e.x) addTimer(() => done(e.x), 0, false, []); else e.waiting.push(done);
}
/** The address of an `<image>` has changed: it is brought when the script is done with it, even for one that is not in the page. */
function pictureSoon(s) { if (s.pictureWaits) return; s.pictureWaits = true; microtask(() => { if (!s.pictureWaits) return; s.pictureWaits = false; otherPicture(s); }); }
/** A picture that is not an `<img>`: the poster of a film, a button, one in an SVG. */
function otherPicture(s) {
  const src = s.local === 'video' ? hAttr(s.id, 'poster') : s.local === 'input' ? (inputType(s) === 'image' ? hAttr(s.id, 'src') : null) : s.ns === SVG ? svgAttr(s, 'href') : null, d = docState(s);
  s.pictureWaits = false;
  s.pictureStop?.();
  s.pictureStop = undefined;
  if (s.local === 'input') s.picture = undefined;
  if (!src || !d.view || S(d.view).dead) return;
  const url = docResolve(src, d), cors = hAttr(s.id, 'crossorigin'), policy = s.ns === SVG ? lower(hAttr(s.id, 'referrerpolicy') ?? '') : '', tell = (ok) => { if (s.local !== 'video') dispatch(s, s.self, makeEvent(Event, ok ? 'load' : 'error')); };
  if (url === null) { addTimer(() => tell(false), 0, false, []); return; }
  const go = holdLoad(s);
  const stop = bringFile({ url, mode: cors === null ? 'no-cors' : 'cors', dest: 'image', credentials: credentialsOf(s, cors), doc: d, origin: originText(d), by: s.local, ...(REFERRER_POLICIES.has(policy) ? { referrerPolicy: policy } : {}) }, (x) => {
    s.pictureStop = undefined;
    const size = x.error === undefined && !NULL_BODY.has(x.status) ? hShowImage(s.id, x.url, typeOf(x.headers)?.essence ?? '', x.bytes.slice().buffer) : null;
    if (s.local === 'input') s.picture = size === null ? undefined : { w: size[0], h: size[1] };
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
/** Does the `media` of a sheet fit this window? */
const sheetFits = (s, d) => { const m = hAttr(s.id, 'media'); return m === null || asciiTrim(m) === '' || S(d.view).api.media(m); };
/** The sheet of a `<link>` counts no more. */
function sheetGone(s) { if (s.sheetText === undefined && !s.loaded && !s.sheet) return; s.sheetText = undefined; s.imports = undefined; s.loaded = false; s.sheet = null; hSheet(s.id, ''); }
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
  if (!sheet || href === null || href === '' || (type !== null && type !== '' && lower(type.trim()) !== 'text/css')) sheetGone(s);
  if ((!sheet && !later) || href === null || href === '') return;
  if (sheet ? (type !== null && type !== '' && lower(type.trim()) !== 'text/css') || hAttr(s.id, 'disabled') !== null : false) return;
  const url = docResolve(href, d), cors = hAttr(s.id, 'crossorigin'), policy = lower(hAttr(s.id, 'referrerpolicy') ?? '');
  const tell = (ok) => { s.linkStop = undefined; if (sheet) resourceLoaded(s.id, ok, 0, 0); else dispatch(s, s.self, makeEvent(Event, ok ? 'load' : 'error')); };
  // (A file for the next page: the use it will have is not known.)
  if (url === null) { addTimer(() => tell(false), 0, false, []); return; }
  const letGo = sheet ? holdLoad(s) : () => {};
  // The scripts after a sheet written in the page wait for it: they may ask how things look.
  const blocks = sheet && byParser && d.readyState === 'loading' && sheetFits(s, d);
  if (blocks) hSheetWaits(d.id, true);
  if (sheet && (byParser || blocksRender(s)) && !rel.includes('alternate') && (hAttr(s.id, 'media') === null || asciiTrim(hAttr(s.id, 'media')) === '' || S(d.view).api.media(hAttr(s.id, 'media')))) blockRender(s, d, byParser, byParser);
  const go = () => { letGo(); unblockRender(s, d); if (blocks) hSheetWaits(d.id, false); };
  const stop = bringFile({
    ...(X.policed ? { nonce: nonceOf(s), integrity: as === 'script' || rel.includes('modulepreload') ? hAttr(s.id, 'integrity') ?? '' : '', early: later } : {}), wants: hAttr(s.id, 'integrity') ?? '',
    blocking: isBlocking(s, d), url, mode: cors === null ? 'no-cors' : 'cors', dest: sheet ? 'style' : '', by: 'link', credentials: credentialsOf(s, cors), doc: d, origin: originText(d),
    referrerPolicy: REFERRER_POLICIES.has(policy) ? policy : '', headers: later ? [['Sec-Purpose', 'prefetch'], ...(as === 'document' ? [['Accept', ACCEPT.document]] : [])] : [],
  }, (x) => {
    let ok = x.error === undefined && (later || (x.status >= 200 && x.status <= 299));
    if (sheet) {
      const text = ok ? sheetAsText(x, d, hAttr(s.id, 'charset')) : null;
      ok = text !== null;
      // (Until now the old one was there.)
      sheetGone(s);
      if (ok) {
        s.sheetText = text;
        s.sheetBase = x.url;
        s.foreignSheet = originOfUrl(x.url) !== originText(d) && cors === null;
        if (ALL && IMPORTS.test(text)) {
          const stop = bringImports(s, text, x.url, (all) => { s.linkStop = undefined; hSheet(s.id, wholeSheet(text, x.url, s.imports)); tell(all); go(); });
          if (s.linkStop !== undefined) s.linkStop = () => { stop(); go(); };
          return;
        }
        hSheet(s.id, text);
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
function fileArrived(s, byParser = false) { if (s.local === 'link') linkChanged(s, byParser); else if (s.local === 'img') { if (!s.image) imageChanged(s); } else { if (s.local === 'video' || s.local === 'input' || (s.local === 'image' && !s.pictureWaits && !s.pictureStop && !s.image)) otherPicture(s); if (MEDIA_NAMES.has(s.local)) mediaCame(s); } }
/** `Origin-Agent-Cluster: ?1`: this origin wants to be apart from the others of its site (`document.domain` does nothing). The first page of an
 *  origin decides for all of them, as long as the tab lives (with those it has opened). */
function ownCluster(d, w, header, secure) {
  // (A tab opened without a way back to this one decides for itself.)
  const origin = `${(w && S(w) && tabOf(w)?.group) ?? 0} ${originText(d)}`, asked = secure && /^\s*\?1\s*(?:;|$)/.test(header ?? ''), known = (X.clusters ??= new Map());
  if (origin.endsWith(' null')) return false;
  if (!known.has(origin)) known.set(origin, asked);
  return known.get(origin);
}
/** The headers of the page itself. */
function pageHeaders() {
  const s = S(document);
  const headers = hHeaders() === '' ? [] : headerList(hHeaders());
  s.charset = hPageEncoding();
  s.noStore = /(?:^|,)\s*no-store\s*(?:,|$)/i.test(headerOf(headers, 'cache-control') ?? '');
  s.policy = headerPolicy(headerOf(headers, 'referrer-policy')); s.modified = headerOf(headers, 'last-modified'); s.refresh = headerOf(headers, 'refresh');
  s.keyed = ownCluster(s, win, headerOf(headers, 'origin-agent-cluster'), win.isSecureContext);
  s.endpoints = endpointsIn(headers, s.url);
  heardLogin(headers, s.url, null);
  s.sumRules = sumRulesIn(headers);
  s.coop = openerPolicy(headers, s.url); s.coep = embedderPolicy(headers, s.url);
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
