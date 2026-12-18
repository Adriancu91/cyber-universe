// Is a file what the page, the site or its maker says it is? Subresource Integrity (W3C), `Integrity-Policy`,
// `Unencoded-Digest` (RFC 9530 and its draft for unencoded content), signed files (WICG Signature-based Integrity, over
// HTTP Message Signatures, RFC 9421, with Ed25519). Headers are read as Structured Fields (RFC 9651).

// ---- Structured Fields: an item is { v, p }, an inner list { list, p }; `p` = its parameters [[name, value] …];
// values: number, { dec }, string, { token }, { bytes }, boolean, { date }.

const SF_KEY = /[a-z*][a-z0-9_.*-]*/y, SF_NUMBER = /-?\d{1,15}(?:\.\d{1,3})?/y, SF_STRING = /"((?:[\x20\x21\x23-\x5b\x5d-\x7e]|\\["\\])*)"/y, SF_TOKEN = /[A-Za-z*][!#$%&'*+.^_`|~0-9A-Za-z:/-]*/y, SF_BYTES = /:([A-Za-z0-9+/=]*):/y;
/** Reads a header as a Dictionary: name → item (`one`: as a single Item); null = it is not one. */
function sfDictionary(text, one = false) {
  let i = 0;
  const bad = () => { throw null; };
  const take = (re) => { re.lastIndex = i; const m = re.exec(text); if (m !== null) i = re.lastIndex; return m; };
  const spaces = (tabs = false) => { while (text[i] === ' ' || (tabs && text[i] === '\t')) i++; };
  const key = () => (take(SF_KEY) ?? bad())[0];
  const bare = () => {
    const c = text[i];
    if (c === '"') return (take(SF_STRING) ?? bad())[1].replace(/\\(.)/g, '$1');
    if (c === ':') { const m = take(SF_BYTES) ?? bad(); try { return { bytes: Uint8Array.fromBase64(m[1]) }; } catch { return bad(); } }
    if (c === '?') { const b = text[i + 1]; if (b !== '0' && b !== '1') bad(); i += 2; return b === '1'; }
    if (c === '@') { i++; const m = take(SF_NUMBER) ?? bad(); if (m[0].includes('.')) bad(); return { date: +m[0] }; }
    if (c === '-' || (c >= '0' && c <= '9')) { const m = take(SF_NUMBER) ?? bad(); if (/^\d/.test(text[i] ?? '') || text[i] === '.') bad(); if (!m[0].includes('.')) return +m[0]; if (m[0].replace('-', '').indexOf('.') > 12) bad(); return { dec: +m[0] }; }
    return { token: (take(SF_TOKEN) ?? bad())[0] };
  };
  const params = () => { const p = new Map(); while (text[i] === ';') { i++; spaces(); const k = key(); let v = true; if (text[i] === '=') { i++; v = bare(); } p.delete(k); p.set(k, v); } return [...p]; };
  const item = () => {
    if (text[i] !== '(') return { v: bare(), p: params() };
    i++;
    const list = [];
    for (;;) {
      spaces();
      if (i >= text.length) bad();
      if (text[i] === ')') { i++; return { list, p: params() }; }
      list.push({ v: bare(), p: params() });
      if (text[i] !== ' ' && text[i] !== ')') bad();
    }
  };
  const out = new Map();
  try {
    spaces();
    if (one) { const x = item(); spaces(); return i < text.length || x.list ? null : x; }
    while (i < text.length) {
      const k = key();
      let x;
      if (text[i] === '=') { i++; x = item(); } else x = { v: true, p: params() };
      out.delete(k);
      out.set(k, x);
      spaces(true);
      if (i >= text.length) break;
      if (text[i++] !== ',') bad();
      spaces(true);
      if (i >= text.length) bad();
    }
    return out;
  } catch (e) { if (e === null) return null; throw e; }
}
const sfBare = (v) => (typeof v === 'string' ? `"${v.replace(/["\\]/g, '\\$&')}"` : typeof v === 'number' ? `${v}` : typeof v === 'boolean' ? (v ? '?1' : '?0') : v.token ?? (v.bytes ? `:${v.bytes.toBase64()}:` : v.date !== undefined ? `@${v.date}` : /\./.test(`${v.dec}`) ? `${v.dec}` : `${v.dec}.0`));
const sfParams = (p) => p.map(([k, v]) => (v === true ? `;${k}` : `;${k}=${sfBare(v)}`)).join('');
const sfItem = (x) => (x.list ? `(${x.list.map(sfItem).join(' ')})` : sfBare(x.v)) + sfParams(x.p);
const sfText = (d) => [...d].map(([k, x]) => (x.v === true ? `${k}${sfParams(x.p)}` : `${k}=${sfItem(x)}`)).join(', ');

// ---- what the page expects

const SUMS = { sha256: 256, sha384: 384, sha512: 512 };
/** The hashes and the keys of an `integrity` attribute: { sums: [[bits, base64]], keys: [base64] }, or null when there is nothing that we know. */
function expectedOf(text) {
  if (!text) return null;
  const sums = [], keys = [];
  for (const t of text.split(/[\t\n\f\r ]+/)) {
    const m = /^([a-z0-9]+)-([A-Za-z0-9+/_-]+={0,2})(?:\?[\x21-\x7e]*)?$/i.exec(t), name = m === null ? '' : lower(m[1]);
    if (SUMS[name] !== undefined) sums.push([SUMS[name], plainBase64(m[2])]);
    else if (name === 'ed25519' && plainBase64(m[2]).length === 43) keys.push(plainBase64(m[2]));
  }
  return sums.length || keys.length ? { sums, keys } : null;
}
const buffer = (b) => (b.byteLength === b.buffer.byteLength ? b.buffer : b.slice().buffer);
const signed = (key, data, mark) => hCrypto('edFits', buffer(key), buffer(data), buffer(mark)) === true;
const sumBytes = (bits, bytes) => new Uint8Array(hHash(bits, buffer(bytes)));
/** Does the content have one of the strongest hashes given? */
function checkIntegrity(text, bytes) {
  const x = expectedOf(text);
  if (x === null || x.sums.length === 0) return true;
  if (bytes === null) return false;
  const best = Math.max(...x.sums.map((s) => s[0])), sum = plainBase64(sumBytes(best, bytes).toBase64());
  return x.sums.some((s) => s[0] === best && s[1] === sum);
}
/** The same for an answer that did not come straight from the network, or that was asked for by somebody else. */
function fitsWants(wants, a, later = false) {
  const x = expectedOf(wants);
  return x === null || (a.type !== 'opaque' && (x.keys.length === 0 || x.keys.some((k) => a.signers?.includes(k))) && (later || checkIntegrity(wants, a.bytes)));
}
/** `Accept-Signature`: the keys that the page expects the file to be signed with. */
function askSignatures(sent, wants) {
  const x = expectedOf(wants);
  if (x === null || x.keys.length === 0) return;
  sent.push(['Accept-Signature', [...new Set(x.keys)].map((k, i) => `sig${i}=("unencoded-digest";sf);keyid="${k}=";tag="ed25519-integrity"`).join(', ')]);
}

// ---- what the server says

/** The digests of `Unencoded-Digest` that we can check: [[bits, bytes] …]. */
function digestsOf(headers) {
  const t = headerOf(headers, 'unencoded-digest'), out = [];
  // (A name said twice counts once for Structured Fields; a server that says two different ones is wrong, so all are looked at.)
  for (const m of (t ?? '').matchAll(/(?:^|,)[\t ]*sha-(256|512)=:([A-Za-z0-9+/]+={0,2}):/g)) out.push([+m[1], plainBase64(m[2])]);
  return out;
}
const digestsFit = (list, bytes) => { const sums = {}; return list.every(([bits, sum]) => (sums[bits] ??= plainBase64(sumBytes(bits, bytes).toBase64())) === sum); };
/** One line of the signature base (RFC 9421, 2.5), without its name; undefined = it cannot be made. */
function signedPart(c, a, url, method, headers) {
  const p = hUrlParse(url, null), names = c.p.map((x) => x[0]).join();
  if (c.v[0] !== '@') {
    const t = headerOf(headers, c.v);
    if (t === null) return undefined;
    if (names === '') return t.replace(/\s*\n\s*/g, ' ').trim();
    const d = sfDictionary(t);
    return d === null ? undefined : sfText(d);
  }
  switch (c.v) {
    case '@status': return `${a.status}`;
    case '@method': return method;
    case '@authority': return lower(p[HOST]);
    case '@scheme': return p[PROTOCOL].slice(0, -1);
    case '@path': return p[PATHNAME] === '' ? '/' : p[PATHNAME];
    case '@query': return p[SEARCH] === '' ? '?' : p[SEARCH];
    case '@target-uri': return p[HREF].replace(/#.*$/s, '');
  }
  return undefined;
}
const OF_REQUEST = new Set(['@method', '@authority', '@scheme', '@path', '@query', '@target-uri']);
const clockNow = Date.now;
/** The signatures of an answer (the profile of Signature-based Integrity; the others are not for us): the keys of those that
 *  are good, or null when one is not. */
function signersOf(a, url, method) {
  const given = headerOf(a.headers, 'signature-input'), marks = headerOf(a.headers, 'signature');
  if (given === null || marks === null) return [];
  const about = sfDictionary(given), all = sfDictionary(marks), keys = [];
  if (about === null || all === null) return [];
  for (const [name, x] of about) {
    const mark = all.get(name)?.v?.bytes, p = new Map(x.p), key = p.get('keyid');
    if (!x.list || mark?.length !== 64 || p.get('tag') !== 'ed25519-integrity' || p.has('alg') || typeof key !== 'string') continue;
    let k;
    try { k = Uint8Array.fromBase64(key); } catch { continue; }
    const known = (c) => { const n = c.p.map((y) => y[0]).join(); return typeof c.v === 'string' && c.p.every((y) => y[1] === true) && (c.v === '@status' ? n === '' : c.v[0] === '@' ? n === 'req' && OF_REQUEST.has(c.v) : /^[a-z0-9!#$%&'*+.^_`|~-]+$/.test(c.v) && (n === '' || (n === 'sf' && c.v === 'unencoded-digest'))); };
    if (k.length !== 32 || !x.list.every(known) || !x.list.some((c) => c.v === 'unencoded-digest' && c.p.length === 1) || new Set(x.list.map(sfItem)).size !== x.list.length) continue;
    const when = clockNow() / 1000;
    if ([p.get('created'), p.get('expires')].some((t) => t !== undefined && typeof t !== 'number')) continue;
    if (p.get('expires') < when || p.get('created') > when + 60) return null;
    const lines = [];
    for (const c of x.list) { const v = signedPart(c, a, url, method, a.headers); if (v === undefined) return null; lines.push(`${sfItem(c)}: ${v}`); }
    lines.push(`"@signature-params": ${sfItem(x)}`);
    if (!signed(k, utf8(lines.join('\n')), mark)) return null;
    keys.push(plainBase64(key));
  }
  return keys;
}
/**
 * The answer of the network `a` (its headers whole, for request `r` at `url`): is it what everybody says? `go(a)` with all its
 * bytes when they had to be looked at, `bad(why)` otherwise. `type` = "opaque" and the others.
 */
function checkAnswer(a, r, url, method, type, go, bad) {
  const h = a.headers, wants = r.wants ? expectedOf(r.wants) : null;
  const says = h.some((x) => { const n = lower(x[0]); return n === 'unencoded-digest' || n === 'signature-input'; });
  if (wants === null && !says) { go(a); return; }
  if (wants !== null && type === 'opaque') { bad('the page wants to check a file of another site, but does not ask for it with CORS (integrity)'); return; }
  const keys = says ? signersOf(a, url, method) : [];
  if (keys === null) { bad('a signature of the file is not good'); return; }
  if (wants !== null && wants.keys.length && !wants.keys.some((k) => keys.includes(k))) { bad('the file is not signed by whom it should be (integrity)'); return; }
  const digests = says && method !== 'HEAD' && !NULL_BODY.has(a.status) && a.status !== 206 ? digestsOf(h) : [], sums = wants !== null && wants.sums.length && !r.module ? r.wants : '';
  a.signers = keys;
  if (digests.length === 0 && sums === '') { go(a); return; }
  const look = (bytes) => {
    if (!digestsFit(digests, bytes)) bad('the content is not the one its server announced (Unencoded-Digest)');
    else if (sums !== '' && !checkIntegrity(sums, bytes)) bad('the content is not the expected one (integrity)');
    else go({ ...a, feed: undefined, bytes });
  };
  if (a.feed) gather(a.feed, (bytes, error) => { if (error === null) look(bytes); else bad(error); }); else look(a.bytes ?? new Uint8Array(0));
}

// ---- `Integrity-Policy`: a site that lets no script (or style sheet) run without a check

/** The rules in the headers of an answer: [{ stops: destinations, to: endpoints, report }], or undefined. */
function sumRulesIn(headers) {
  let out;
  for (const [name, report] of [['integrity-policy', false], ['integrity-policy-report-only', true]]) {
    const t = headerOf(headers, name), d = t === null ? null : sfDictionary(t);
    if (d === null) continue;
    const words = (k) => (d.get(k)?.list ?? []).map((x) => x.v.token), stops = words('blocked-destinations').filter((x) => x === 'script' || x === 'style');
    if (stops.length === 0 || (d.has('sources') && !words('sources').includes('inline'))) continue;
    (out ??= []).push({ stops, to: words('endpoints').filter((x) => x !== undefined), report });
  }
  return out;
}
/** "Should request be blocked by integrity policy?" `quiet` = it only asks early; nobody is told. */
function sumRulesStop(d, r, url, quiet) {
  if (r.forWorker || !/^https?:/.test(url)) return false;
  if ((r.mode === 'cors' || r.mode === 'same-origin') && expectedOf(r.wants) !== null) return false;
  let stop = false;
  for (const x of d.sumRules) {
    if (!x.stops.includes(r.dest)) continue;
    if (!x.report) stop = true;
    if (quiet || !d.view || S(d.view).dead) continue;
    hLog(`Integrity-Policy${x.report ? ' (report only)' : ''}: ${url}`);
    const body = { documentURL: reportUrl(d.url), blockedURL: reportUrl(url), destination: r.dest, reportOnly: x.report }, to = x.to.map((n) => d.endpoints?.get(n)).filter((u) => u !== undefined);
    S(d.view).api.reportOf('integrity-violation', body, to[0]);
    for (const u of to.slice(1)) S(d.view).api.reportOf('integrity-violation', body, u, true);
  }
  return stop;
}
/** A script written in the page that carries signatures (`signature`) runs only if one of them fits a key in `integrity`. */
function inlineUnsigned(s, text) {
  const marks = (hAttr(s.id, 'signature') ?? '').split(/[\t\n\f\r ]+/).map((t) => /^ed25519-([A-Za-z0-9+/_-]{86})(?:==)?$/.exec(t)).filter(Boolean).map((m) => Uint8Array.fromBase64(plainBase64(m[1])));
  if (marks.length === 0) return false;
  const data = utf8(text), keys = expectedOf(hAttr(s.id, 'integrity'))?.keys ?? [];
  return !keys.some((k) => marks.some((m) => signed(Uint8Array.fromBase64(k), data, m)));
}
