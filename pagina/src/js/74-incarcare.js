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
  sent.push(['Sec-Fetch-Dest', r.dest || 'empty'], ['Sec-Fetch-Mode', r.mode], ['Sec-Fetch-Site', r.doc ? relation(originOf(r.doc), urls) : 'none']);
  if (r.mode === 'navigate' && r.user) sent.push(['Sec-Fetch-User', '?1']);
}
const ACCEPT = { document: 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8', image: 'image/png,image/svg+xml,image/*;q=0.8,*/*;q=0.5', style: 'text/css,*/*;q=0.1' };
const acceptFor = (r) => ACCEPT[r.mode === 'navigate' ? 'document' : r.dest] ?? '*/*';
/** A page brought safely does not bring scripts and frames over plain http (Mixed Content). */
function mixed(r, url) {
  if (r.top || trustworthy(url) || ['image', 'audio', 'video'].includes(r.dest) || !r.doc) return false;
  for (let d = r.inside ?? r.doc; d; d = d.view && S(d.view).frame ? docState(S(d.view).frame) : null) if (originOf(d).startsWith('https:')) return true;
  return false;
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
  return doFetch({ method: 'GET', headers: [], bytes: null, redirect: 'follow', credentials: 'include', inner: true, ...r }, (a) => {
    if (a.error !== undefined) { done(a); return; }
    if (a.feed) gather(a.feed, (bytes, error) => done(error === null ? { ...a, feed: undefined, bytes } : { error }));
    else done({ ...a, bytes: a.bytes ?? new Uint8Array(0) });
  });
}
const CSP_HOST = /^(?:([a-z][a-z0-9+.-]*):\/\/)?(\*|(?:\*\.)?[a-z0-9-]+(?:\.[a-z0-9-]+)*)(?::(\d+|\*))?(\/.*)?$/;
/** Does the source list of a Content-Security-Policy directive allow this origin? */
function sourceAllows(list, self, o) {
  const t = /^([a-z]+):\/\/([^:]*)(?::(\d+))?$/.exec(o);
  return list.some((x) => {
    if (x === "'self'") return o === self;
    if (t === null) return false;
    if (x === '*') return true;
    if (/^[a-z][a-z0-9+.-]*:$/.test(x)) return x === `${t[1]}:` || (x === 'http:' && t[1] === 'https');
    const m = CSP_HOST.exec(x);
    if (!m) return false;
    const scheme = m[1] ?? siteParts(self)?.[1];
    if (scheme !== undefined && scheme !== t[1] && !(scheme === 'http' && t[1] === 'https')) return false;
    if (m[2] !== '*' && (m[2].startsWith('*.') ? !t[2].endsWith(m[2].slice(1)) : m[2] !== t[2])) return false;
    const usual = { http: '80', https: '443' }[t[1]], port = t[3] ?? usual;
    return m[3] === '*' || (m[3] ?? usual) === port || (m[3] === '80' && port === '443');
  });
}
/** The directives of the enforced policies: [{ name: [words] }]. */
const policiesIn = (text) => (text === null ? [] : text.split(',').map((one) => {
  const out = {};
  for (const d of one.split(';')) { const [name, ...words] = d.trim().split(/[\t\n\f\r ]+/); if (name !== '' && !(lower(name) in out)) out[lower(name)] = words.map((w) => (w.startsWith("'") ? lower(w) : w.replace(/^[^/]*(?:\/\/[^/]*)?/, lower))); }
  return out;
}));
/** May this answer be shown inside the pages around it (`frame-ancestors`, else `X-Frame-Options`)? */
function frameAllowed(a, s) {
  const self = originOfUrl(a.url), around = [];
  for (let d = docState(s); d; d = d.view && S(d.view).frame ? docState(S(d.view).frame) : null) around.push(originOf(d));
  const lists = policiesIn(headerOf(a.headers, 'content-security-policy')).map((p) => p['frame-ancestors']).filter(Boolean);
  if (lists.length) return lists.every((l) => around.every((o) => sourceAllows(l.filter((x) => x !== "'none'"), self, o)));
  const x = new Set((headerOf(a.headers, 'x-frame-options') ?? '').split(',').map((v) => lower(v.trim())).filter((v) => v !== ''));
  if (x.size > 1 && (x.has('deny') || x.has('sameorigin') || x.has('allowall'))) return false;
  if (x.has('deny')) return false;
  return !x.has('sameorigin') || around.every((o) => o === self);
}
const credentialsOf = (s, cors) => (cors === null ? 'include' : lower(cors) === 'use-credentials' ? 'include' : 'same-origin');

if (!frame) hOn('bring', (id, kind, url, a, b, el) => {
  const give = (ok, x) => {
    if (!ok) { hGot(id, false); return; }
    const m = typeOf(x.headers);
    hGot(id, true, x.url, m?.essence ?? '', kind === 'module' || /^(application|text)\/json$|\+json$/.test(m?.essence ?? '') ? 'only utf-8' : m?.params.get('charset') ?? '', x.bytes.slice().buffer);
  };
  if (kind === 'frame') {
    const f = X.frames.get(a);
    if (!frameWaits(f)) { give(false); return; }
    const { s } = f;
    f.stop = bringFile({
      cache: f.reload ? 'no-cache' : 'default',
      url, mode: 'navigate', dest: s.tab ? 'document' : s.local, method: f.method, headers: f.type ? [['Content-Type', f.type]] : [], bytes: f.bytes, doc: f.by, top: !!s.tab, inside: s.tab ? undefined : docState(s),
      referrerPolicy: f.policy, user: f.user, origin: originText(f.by),
    }, (x) => {
      // (No content, or a file to keep: the old page stays.)
      if (x.error === undefined && (x.status === 204 || x.status === 205 || /^\s*attachment\b/i.test(headerOf(x.headers, 'content-disposition') ?? ''))) { X.frames.delete(a); if (s.going === f) s.going = null; give(false); return; }
      if (x.error === undefined && !s.tab && !frameAllowed(x, s)) x = { error: 'the page does not let itself be shown in a frame' };
      if (x.error === undefined) f.answer = { headers: x.headers, referrer: x.referrer }; else hLog(`${url}: ${x.error}`);
      give(x.error === undefined, x);
    });
    return;
  }
  const s = el === null || el === undefined ? null : S(wrap(el)), cors = s ? hAttr(s.id, 'crossorigin') : null, policy = s ? lower(hAttr(s.id, 'referrerpolicy') ?? '') : '';
  const r = { url, doc: kind === 'module' ? S(S(a).api.document) : docState(s), referrerPolicy: REFERRER_POLICIES.has(policy) ? policy : '' };
  if (kind === 'module') Object.assign(r, { mode: 'cors', dest: b === 1 ? 'json' : b === 5 ? 'style' : b === 2 ? 'text' : 'script', credentials: cors !== null && lower(cors) === 'use-credentials' ? 'include' : 'same-origin' });
  else Object.assign(r, { mode: cors === null ? 'no-cors' : 'cors', dest: 'script', credentials: credentialsOf(s, cors) });
  r.origin = originText(r.doc);
  bringFile(r, (x) => {
    const type = x.error === undefined ? typeOf(x.headers)?.essence ?? '' : '';
    if (x.error === undefined && (x.status < 200 || x.status > 299)) x = { error: `status ${x.status}` };
    if (x.error === undefined && kind !== 'module' && nosniff(x.headers) && !SCRIPT_TYPES.has(type)) x = { error: `not a script (${type})` };
    if (x.error === undefined && kind === 'module' && type === '') x = { error: 'a module without a type' };
    give(x.error === undefined, x);
  });
});

/** A script that a worker waits for (`importScripts`): { url, text }, or null. */
function scriptNow(url) {
  const d = S(document), urls = [], r = { doc: d, dest: 'script', mode: 'no-cors', method: 'GET' };
  let policy = policyOf(d);
  for (let i = 0; i < 20; i++) {
    const p = hUrlParse(url, null);
    if (p === null || !/^https?:$/.test(p[PROTOCOL]) || mixed(r, url)) return null;
    urls.push(url);
    const sent = [['Accept', '*/*']];
    const ref = contextHeaders(sent, r, { p, urls, origin: originText(d), method: 'GET', cors: false, policy });
    r.referrer = ref ?? '';
    const a = hRequestNow('GET', url.replace(/#.*$/s, ''), sent.map(([k, v]) => `${k}: ${v}`).join('\n'), null, true, cookieSide(r, urls), 'default', partitionOf(d));
    if (a === null) return null;
    const headers = headerList(a[2]), to = REDIRECTS.has(a[0]) ? placeIn(headers) : null;
    if (to !== null) { const n = hUrlParse(to, url); if (n === null) return null; url = n[HREF]; policy = headerPolicy(headerOf(headers, 'referrer-policy')) || policy; continue; }
    const m = typeOf(headers);
    if (a[0] < 200 || a[0] > 299 || !SCRIPT_TYPES.has(m?.essence) || (p[ORIGIN] !== originText(d) && !resourceAllowed(headers, originOf(d), url))) return null;
    return { url, text: new TextDecoder(hEncoding(lower(m.params.get('charset') ?? '')) ?? 'UTF-8').decode(new Uint8Array(a[3])) };
  }
  return null;
}

// ---- images and style sheets

/** The address of an image: `src`, or the best of `srcset` (also of the `<source>` before it in a `<picture>`). */
function imageSource(s) {
  const width = hViewport()[0], pick = (text) => {
    const l = [];
    for (const m of text.matchAll(/([^\s,]\S*[^\s,])(?:\s+([^,]+))?\s*(?:,|$)/g)) { const d = /^([\d.]+)([wx])$/.exec((m[2] ?? '1x').trim().split(/\s+/)[0]); if (d) l.push([m[1], d[2] === 'x' ? +d[1] : +d[1] / width]); }
    l.sort((x, y) => x[1] - y[1]);
    return (l.find((x) => x[1] >= 1) ?? l[l.length - 1])?.[0] ?? null;
  };
  const up = hParent(s.id);
  if (up !== null && hKind(up) === ELEMENT && hName(up)[2] === 'picture') {
    for (const c of elementChildren(up)) {
      if (c === s.id) break;
      const set = hAttr(c, 'srcset'), type = hAttr(c, 'type'), media = hAttr(c, 'media');
      if (hName(c)[2] !== 'source' || set === null || (type !== null && !/^image\/(?:png|jpeg|gif|svg\+xml|webp|bmp|x-icon|avif)$/i.test(type.trim()))) continue;
      if (media !== null && !S(docState(s).view).api.media(media)) continue;
      const u = pick(set);
      if (u !== null) return u;
    }
  }
  const set = hAttr(s.id, 'srcset');
  return (set === null ? null : pick(set)) ?? hAttr(s.id, 'src');
}
/** The `load` event of the page waits for what its elements bring. */
function holdLoad(s) { const d = docState(s); if (d.view && d.readyState !== 'complete') { hHold(d.id); return () => hLetGo(d.id); } return () => {}; }
function loadImage(s) {
  s.image.stop?.();
  const im = s.image, src = imageSource(s), d = docState(s), url = src ? hResolve(src, baseUrl(d)) : null, cors = hAttr(s.id, 'crossorigin');
  im.url = url ?? src ?? '';
  const failed = () => { im.stop = undefined; resourceLoaded(s.id, false, 0, 0); };
  if (url === null) { addTimer(failed, 0, false, []); return; }
  const go = holdLoad(s);
  X.imagesLoading.add(s);
  const end = (x) => {
    if (s.image !== im) { go(); return; }
    im.stop = undefined;
    const size = x.error === undefined && !NULL_BODY.has(x.status) ? hShowImage(s.id, x.url, typeOf(x.headers)?.essence ?? '', x.bytes.slice().buffer) : null;
    resourceLoaded(s.id, size !== null, size?.[0] ?? 0, size?.[1] ?? 0);
    go();
  };
  const policy = lower(hAttr(s.id, 'referrerpolicy') ?? '');
  const stop = bringFile({ url, mode: cors === null ? 'no-cors' : 'cors', dest: 'image', credentials: credentialsOf(s, cors), doc: d, origin: originText(d), referrerPolicy: REFERRER_POLICIES.has(policy) ? policy : '' }, end);
  im.stop = () => { stop(); go(); };
}
const PRELOADS = new Set(['audio', 'document', 'embed', 'fetch', 'font', 'image', 'json', 'object', 'script', 'style', 'text', 'track', 'video', 'worker']);
/** A `<link>` came into the page or changed: its sheet, or the file it asks for early. */
function linkChanged(s) {
  if (!ALL || s.ns !== HTML || !connected(s) || !docState(s).view) return;
  s.linkStop?.();
  s.linkStop = undefined;
  const rel = hTokens(lower(hAttr(s.id, 'rel') ?? '')), href = hAttr(s.id, 'href'), d = docState(s), as = lower(hAttr(s.id, 'as') ?? ''), type = hAttr(s.id, 'type');
  const sheet = rel.includes('stylesheet'), early = !sheet && rel.includes('preload'), later = !sheet && !early && rel.includes('prefetch');
  if ((!sheet && !early && !later) || href === null || href === '') return;
  if (sheet ? (type !== null && type !== '' && lower(type.trim()) !== 'text/css') || hAttr(s.id, 'disabled') !== null : early && !PRELOADS.has(as)) return;
  const url = hResolve(href, baseUrl(d)), cors = hAttr(s.id, 'crossorigin'), policy = lower(hAttr(s.id, 'referrerpolicy') ?? '');
  const tell = (ok) => { s.linkStop = undefined; if (sheet) resourceLoaded(s.id, ok, 0, 0); else dispatch(s, s.self, makeEvent(Event, ok ? 'load' : 'error')); };
  if (url === null) { addTimer(() => tell(false), 0, false, []); return; }
  const go = sheet ? holdLoad(s) : () => {};
  const stop = bringFile({
    url, mode: cors === null && !(early && as === 'font') ? 'no-cors' : 'cors', dest: sheet ? 'style' : as === 'fetch' ? '' : as, credentials: credentialsOf(s, cors), doc: d, origin: originText(d),
    referrerPolicy: REFERRER_POLICIES.has(policy) ? policy : '', headers: later ? [['Sec-Purpose', 'prefetch']] : [],
  }, (x) => {
    let ok = x.error === undefined && x.status >= 200 && x.status <= 299;
    if (ok && sheet) {
      const m = typeOf(x.headers), same = originOfUrl(x.url) === originText(d);
      ok = m?.essence === 'text/css' || (!nosniff(x.headers) && same && hQuirks(d.id) && m === null);
      if (ok) {
        s.sheetText = sheetDecode(x.bytes, m?.params.get('charset'));
        s.foreignSheet = !same && cors === null;
        hSheet(s.id, s.sheetText);
      }
    }
    tell(ok);
    go();
  });
  s.linkStop = () => { stop(); go(); };
}
const sheetDecode = (b, label) => {
  const m = /^@charset "([^"]*)";/.exec(latin1(b.subarray(0, 100)));
  const n = b[0] === 0xef && b[1] === 0xbb && b[2] === 0xbf ? 'UTF-8' : hEncoding(lower(label ?? m?.[1] ?? '')) ?? 'UTF-8';
  return new TextDecoder(n).decode(b);
};
/** The images of nodes just made from text or by copying: they are brought even if they are not in the page. */
function filesIn(id) { for (const x of [...(hKind(id) === ELEMENT && hName(id)[2] === 'img' ? [id] : []), ...hByTags(id, 'img')]) fileArrived(S(wrap(x))); }
/** The parser or a script has put an element with a file of its own into the page. */
function fileArrived(s) { if (s.local === 'link') linkChanged(s); else if (s.local === 'img' && !s.image) imageChanged(s); }
// The headers of the page itself.
if (!frame) {
  const s = S(document);
  const headers = hHeaders() === '' ? [] : headerList(hHeaders());
  s.policy = headerPolicy(headerOf(headers, 'referrer-policy')); s.modified = headerOf(headers, 'last-modified'); s.refresh = headerOf(headers, 'refresh');
  s.keyed = /^\s*\?1\s*(?:;|$)/.test(headerOf(headers, 'origin-agent-cluster') ?? '') && /^https:/.test(s.url);
  for (const p of policiesIn(headerOf(headers, 'content-security-policy'))) if (p.sandbox) s.cspBox = new Set(p.sandbox.filter((x) => s.cspBox === undefined || s.cspBox.has(x)));
  if (s.cspBox) putSandbox(s, s.cspBox);
}
