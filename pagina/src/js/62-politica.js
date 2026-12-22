// Content Security Policy, level 3 (W3C): what a site lets its own pages load and run. A document (or a worker) keeps
// its policies in `csp`: [{ dirs: { name: [words] }, report: only says what it would stop, self: the origin of 'self',
// text, header: it came as a header }]; undefined = none. `X.policed` = some document here has had one.

/** What a directive falls back on when it is missing ("get fetch directive fallback list"). */
const FALLBACKS = {
  'script-src-elem': ['script-src-elem', 'script-src', 'default-src'], 'script-src-attr': ['script-src-attr', 'script-src', 'default-src'], 'style-src-elem': ['style-src-elem', 'style-src', 'default-src'], 'style-src-attr': ['style-src-attr', 'style-src', 'default-src'],
  'worker-src': ['worker-src', 'child-src', 'script-src', 'default-src'], 'frame-src': ['frame-src', 'child-src', 'default-src'], 'base-uri': ['base-uri'], 'form-action': ['form-action'],
};
for (const k of ['connect-src', 'manifest-src', 'object-src', 'media-src', 'font-src', 'img-src']) FALLBACKS[k] = [k, 'default-src'];
/** "Get the effective directive for request", by destination. */
const DIRECTIVES = {
  '': 'connect-src', json: 'connect-src', text: 'connect-src', manifest: 'manifest-src', object: 'object-src', embed: 'object-src', iframe: 'frame-src', frame: 'frame-src', audio: 'media-src', track: 'media-src', video: 'media-src', font: 'font-src', image: 'img-src', style: 'style-src-elem',
  script: 'script-src-elem', xslt: 'script-src-elem', audioworklet: 'script-src-elem', paintworklet: 'script-src-elem', worker: 'worker-src', sharedworker: 'worker-src', serviceworker: 'worker-src',
};
/** "Parse a serialized CSP list". `self` = the address it came from. */
function parsePolicies(text, report, self, header = true) {
  const out = [];
  for (const one of (text ?? '').split(',')) {
    const dirs = { __proto__: null };
    let any = false;
    for (const part of one.split(';')) {
      const t = asciiTrim(part);
      if (t === '' || /[^\t\n\f\r -~]/.test(t)) continue;
      const [name, ...words] = t.split(/[\t\n\f\r ]+/), n = lower(name);
      if (n in dirs || (!header && (n === 'report-uri' || n === 'frame-ancestors' || n === 'sandbox'))) continue;
      dirs[n] = words;
      any = true;
    }
    if (any) out.push({ dirs, report, self: hUrlParse(self, null) ?? [], text: asciiTrim(one), header });
  }
  return out;
}
/** All the policies in the headers of an answer. */
const policiesFrom = (headers, url) => [...parsePolicies(headerOf(headers, 'content-security-policy'), false, url), ...parsePolicies(headerOf(headers, 'content-security-policy-report-only'), true, url)];
/** The places named by `Reporting-Endpoints`, and by the older `Report-To` (a list of JSON objects): name → address. */
function endpointsIn(headers, url) {
  const out = new Map(), t = headerOf(headers, 'reporting-endpoints'), old = headerOf(headers, 'report-to');
  if (old !== null && old.length < 20000) {
    let groups = [];
    try { groups = JSON.parse(`[${old}]`); } catch { /* not a list of objects */ }
    for (const g of groups) {
      const u = typeof g?.endpoints?.[0]?.url === 'string' && g.max_age > 0 ? hResolve(g.endpoints[0].url, url) : null;
      if (u !== null && trustworthy(u)) out.set(typeof g.group === 'string' ? g.group : 'default', u);
    }
  }
  for (const m of (t ?? '').matchAll(/(?:^|,)[\t ]*([a-z*][a-z0-9_.*-]*)="((?:[^"\\]|\\.)*)"[^,]*/g)) { const u = hResolve(m[2].replace(/\\(.)/g, '$1'), url); if (u !== null && trustworthy(u)) out.set(m[1], u); }
  return out;
}
/** Gives a document (state) its policies. */
function setPolicies(d, list) {
  d.csp = list && list.length ? list : undefined;
  if (d.csp === undefined) return;
  if (!X.policed) { X.policed = true; hPoliced(); }
  const w = d.view;
  if (w && !S(w).dead) newRealm.guard(w, S(w).api.mayCompile);
  if (wantsTrust(d)) trustWanted();
}
/** A copy, for a page without an address of its own ("clone a policy container"). */
const copyPolicies = (d) => (d?.csp ? d.csp.slice() : undefined);
/** `<meta http-equiv="Content-Security-Policy">` has come into the page. */
function metaPolicy(s) {
  const d = docState(s);
  // (A `<meta http-equiv=refresh>` that comes after the page has been loaded.)
  if (d.planned && d.view && s.ns === HTML && !s.plans && connected(s) && lower(hAttr(s.id, 'http-equiv') ?? '') === 'refresh') { s.plans = true; planText(d, hAttr(s.id, 'content') ?? ''); }
  if (s.ns !== HTML || s.policy || !d.view || lower(asciiTrim(hAttr(s.id, 'http-equiv') ?? '')) !== 'content-security-policy') return;
  const up = hParent(s.id), text = hAttr(s.id, 'content') ?? '';
  if (up === null || hName(up)[2] !== 'head' || !connected(s) || text === '') return;
  s.policy = true;
  const own = d.url.startsWith('about:') ? d.fallbackBase ?? d.url : d.url;
  setPolicies(d, [...(d.csp ?? []), ...parsePolicies(text, false, own, false)]);
}

// ---- matching (CSP 6.7.2)

const HOST_SOURCE = /^(?:([a-z][a-z0-9+.-]*):\/\/)?(\*|(?:\*\.)?[a-z0-9_-]+(?:\.[a-z0-9_-]+)*\.?)(?::(\d+|\*))?(\/[^?#]*)?$/i;
const SCHEME_SOURCE = /^[a-z][a-z0-9+.-]*:$/i;
const USUAL_PORT = { 'http:': '80', 'https:': '443', 'ws:': '80', 'wss:': '443' };
const schemeFits = (a, b) => a === b || (a === 'http:' && b === 'https:') || (a === 'ws:' && (b === 'wss:' || b === 'http:' || b === 'https:')) || (a === 'wss:' && b === 'https:');
function hostFits(pattern, host) {
  pattern = lower(pattern);
  if (pattern === '*') return true;
  if (pattern.startsWith('*.')) return host.endsWith(pattern.slice(1));
  return pattern === host && (host === '127.0.0.1' || !/^\d+(?:\.\d+){3}$/.test(host));
}
function portFits(port, p) {
  if (port === '*') return true;
  const usual = USUAL_PORT[p[PROTOCOL]], have = p[PORT] === '' ? usual : p[PORT];
  return port === undefined ? have === usual : +port === +have || (port === '80' && have === '443' && p[PROTOCOL] === 'https:');
}
function pathFits(a, b) {
  if (a === '') return true;
  const exact = !a.endsWith('/'), x = a.split('/'), y = b.split('/');
  if (x.length > y.length || (exact && x.length !== y.length)) return false;
  if (!exact) x.pop();
  return x.every((part, i) => hPercentDecode(part) === hPercentDecode(y[i]));
}
const keyword = (list, word) => list.some((x) => lower(x) === word);
/** "Does url match source list?" `p` = the parts of the address; after a redirect the path does not count. */
function urlFits(list, p, self, hops = 0) {
  const scheme = p[PROTOCOL], web = scheme === 'http:' || scheme === 'https:', mine = self[PROTOCOL];
  return list.some((x) => {
    if (x === '*') return web || scheme === 'ws:' || scheme === 'wss:' || scheme === mine;
    if (SCHEME_SOURCE.test(x)) return schemeFits(lower(x), scheme);
    if (x[0] === "'") {
      if (lower(x) !== "'self'" || self.length === 0 || scheme === 'blob:') return false;
      if (p[ORIGIN] === self[ORIGIN]) return p[ORIGIN] !== 'null';
      return p[HOSTNAME] !== '' && p[HOSTNAME] === self[HOSTNAME] && (p[PORT] === self[PORT]) && (scheme === 'https:' || scheme === 'wss:' || (mine === 'http:' && scheme === 'ws:'));
    }
    const m = HOST_SOURCE.exec(x);
    if (m === null || p[HOSTNAME] === '') return false;
    if (m[1] !== undefined ? !schemeFits(`${lower(m[1])}:`, scheme) : mine !== undefined && !schemeFits(mine, scheme)) return false;
    return hostFits(m[2], p[HOSTNAME]) && portFits(m[3], p) && (hops > 0 || pathFits(m[4] ?? '', p[PATHNAME]));
  });
}
const NONCE_SOURCE = /^'nonce-([A-Za-z0-9+/_-]+={0,2})'$/i, HASH_SOURCE = /^'(sha256|sha384|sha512|ed25519)-([A-Za-z0-9+/_-]+={0,2})'$/i;
const nonceFits = (list, nonce) => { const n = asciiTrim(nonce ?? ''); return n !== '' && list.some((x) => NONCE_SOURCE.exec(x)?.[1] === n); };
const plainBase64 = (t) => t.replace(/-/g, '+').replace(/_/g, '/').replace(/=+$/, '');
/** The directive of policy `p` that answers for `name`: [its name, its words], or null. */
function directiveFor(p, name) { for (const k of FALLBACKS[name]) if (p.dirs[k] !== undefined) return [k, p.dirs[k]]; return null; }

/** May request `r` go to the address `p`? `r`: { dest, nonce, integrity, byParser }. */
function requestFits(dir, list, name, r, p, self, hops) {
  const script = dir !== 'worker-src' && dir !== 'child-src' && (name === 'script-src-elem' || name === 'worker-src');
  if ((script || name === 'style-src-elem') && nonceFits(list, r.nonce)) return true;
  if (script) {
    const hashes = list.map((x) => HASH_SOURCE.exec(x)).filter(Boolean);
    if (hashes.length && r.integrity) {
      const wants = r.integrity.split(/[\t\n\f\r ]+/).map((t) => /^(sha256|sha384|sha512|ed25519)-([A-Za-z0-9+/_-]+={0,2})(?:\?.*)?$/i.exec(t)).filter(Boolean);
      if (wants.length && wants.every((w) => hashes.some((h) => lower(h[1]) === lower(w[1]) && plainBase64(h[2]) === plainBase64(w[2])))) return true;
    }
    if (keyword(list, "'strict-dynamic'")) return !r.byParser;
  }
  return urlFits(list, p, self, hops);
}
/** "Should request be blocked by Content Security Policy?" Tells about every policy broken (`only` = just those that only report, or just the others). `first` = the address asked for, before redirects. */
function policyStops(d, r, p, first, hops = 0, only = undefined) {
  if (!d || d.csp === undefined) return false;
  const name = DIRECTIVES[r.dest ?? ''];
  if (name === undefined) return false;
  let stop = false;
  for (const x of d.csp) {
    if ((only !== undefined && only !== x.report) || (r.early && earlyFits(x, p, hops))) continue;
    const dir = r.early ? ['default-src', x.dirs['default-src'] ?? []] : directiveFor(x, name);
    if (dir === null || (!r.early && requestFits(dir[0], dir[1], name, r, p, x.self, hops))) continue;
    violated(d, x, r.early ? 'default-src' : name, dir[1], first, null, '', undefined, r.at);
    if (!x.report) stop = true;
  }
  return stop;
}
/** A file fetched before its use is known: some directive has to allow it. */
function earlyFits(x, p, hops) {
  const all = Object.keys(x.dirs).filter((k) => k.endsWith('-src') || k.endsWith('-src-elem'));
  return x.dirs['default-src'] === undefined || all.some((k) => urlFits(x.dirs[k], p, x.self, hops));
}

// ---- code and styles written in the page (CSP 4.2.3)

const INLINE = { script: 'script-src-elem', 'script attribute': 'script-src-attr', navigation: 'script-src-elem', style: 'style-src-elem', 'style attribute': 'style-src-attr' };
/** The nonce of an element (HTML 2.5.8): scripts can write it; in a page with a policy its attribute does not show it. */
const nonceOf = (s) => s.nonce ?? hAttr(s.id, 'nonce') ?? '';
/** "Is element nonceable?": its tag may have swallowed another one. */
function nonceable(s) {
  if (s.local !== 'script') return true;
  if (s.byParser && hDoubled(s.id)) return false;
  const a = hAttrs(s.id);
  for (let i = 0; i < a.length; i += 4) if (/<(?:script|style|link)/i.test(a[i + 2]) || /<(?:script|style|link)/i.test(a[i + 3])) return false;
  return true;
}
const sumOf = (text, bits) => plainBase64(new Uint8Array(hHash(+bits, utf8(usv(text)).slice().buffer)).toBase64());
function inlineFits(list, el, type, source, sums) {
  const script = type !== 'style' && type !== 'style attribute', hashes = list.map((x) => HASH_SOURCE.exec(x)).filter(Boolean);
  const all = keyword(list, "'unsafe-inline'") && hashes.length === 0 && !list.some((x) => NONCE_SOURCE.test(x)) && !(script && keyword(list, "'strict-dynamic'"));
  if (all || (type === 'script' && el && !el.byParser && keyword(list, "'strict-dynamic'"))) return true;
  if (type === 'script' || type === 'style') { const n = el ? nonceOf(el) : ''; if (n !== '' && nonceable(el) && nonceFits(list, n)) return true; } else if (!keyword(list, "'unsafe-hashes'")) return false;
  return hashes.some((h) => { const k = lower(h[1]); return k !== 'ed25519' && (sums[k] ??= sumOf(source, k.slice(3))) === plainBase64(h[2]); });
}
/** "Should element's inline behavior be blocked?" `el` = an element (state) or null. */
function inlineStops(d, el, type, source) {
  // A document that nobody sees (DOMParser, the content of a template) obeys the page that made it, without a word.
  if ((!d.view || X.policyQuiet) && S(document).csp !== undefined) return S(document).csp.some((x) => { const dir = x.report ? null : directiveFor(x, INLINE[type]); return dir !== null && !inlineFits(dir[1], el, type, source, {}); });
  if (d.csp === undefined) return false;
  const sums = {}, name = INLINE[type];
  let stop = false;
  for (const x of d.csp) {
    const dir = directiveFor(x, name);
    if (dir === null || inlineFits(dir[1], el, type, source, sums)) continue;
    violated(d, x, name, dir[1], 'inline', el, source);
    if (!x.report) stop = true;
  }
  return stop;
}
/** "Ensure CSP does not block string compilation", for this window (or worker); `wasm` = a module of WebAssembly. */
function compileStops(source, wasm = false) {
  const d = S(document);
  if (d.csp === undefined) return false;
  let stop = false;
  for (const x of d.csp) {
    const list = x.dirs['script-src'] ?? x.dirs['default-src'];
    if (list === undefined) continue;
    if ((wasm && keyword(list, "'wasm-unsafe-eval'")) || (!wasm && keyword(list, "'trusted-types-eval'") && wantsTrust(d, false))) continue;
    const hashes = wasm ? [] : list.map((y) => /^'eval-sha(256|384|512)-([A-Za-z0-9+/_-]+={0,2})'$/i.exec(y)).filter(Boolean);
    if (hashes.length ? hashes.some((h) => sumOf(source, h[1]) === plainBase64(h[2])) : keyword(list, "'unsafe-eval'")) continue;
    violated(d, x, 'script-src', list, wasm ? 'wasm-eval' : 'eval', null, wasm ? '' : source);
    if (!x.report) stop = true;
  }
  return stop;
}
/** The engine asks before `eval` and `new Function` (not for the prelude's own work: `X.compiling`). */
function mayCompile(source, kind = 'eval', body = undefined, ...given) {
  if (kind === 'wasm') { if (compileStops('', true)) throw new WebAssembly.CompileError('The policy of this page does not let a module of WebAssembly run (wasm-unsafe-eval)'); return; }
  if (kind === 'code') return isTrusted(source, 'TrustedScript') ? S(source).data : undefined;
  if (X.compiling) return;
  if (X.trusting) compileTrust(source, kind, body, given);
  if (compileStops(source)) throw new EvalError('The policy of this page does not let a text become a program (unsafe-eval)');
}

/** May the page go to `u`: for `javascript:` addresses, and for forms (`form`). `d` = the document that asks; `el` = the frame. */
function goingStops(d, u, form = false, el = null, hops = 0, first = u) {
  if (!d || d.csp === undefined) return false;
  let stop = false;
  if (form) {
    const p = hUrlParse(u, null);
    for (const x of d.csp) {
      const list = x.dirs['form-action'];
      if (list === undefined || p === null || urlFits(list, p, x.self, hops)) continue;
      violated(d, x, 'form-action', list, first);
      if (!x.report) stop = true;
    }
  }
  return stop || (u.startsWith('javascript:') && inlineStops(d, el, 'navigation', u));
}
/** "Is base allowed for document?" Told once for every address. */
function baseStops(d, u) {
  if (d.csp === undefined) return false;
  const key = `${d.csp.length} ${u}`;
  if (d.baseSeen?.[0] === key) return d.baseSeen[1];
  const p = hUrlParse(u, null);
  let stop = false;
  for (const x of d.csp) {
    const list = x.dirs['base-uri'];
    if (list === undefined || p === null || urlFits(list, p, x.self)) continue;
    violated(d, x, 'base-uri', list, u);
    if (!x.report) stop = true;
  }
  d.baseSeen = [key, stop];
  return stop;
}

// ---- from http to https (Upgrade Insecure Requests; Mixed Content, level 2)

/** The document around this one: the page of a frame, or what made a worker. */
const docAbove = (d) => { const w = d.view; return !w ? null : S(w).frame ? docState(S(w).frame) : S(w).worker ? S(S(S(w).parent).api.document) : null; };
/** Do the policies of a document, or of the pages around it, want its addresses on https? */
function upgrades(d) {
  for (let i = 0; d && i < 50; i++) {
    if (d.csp?.some((x) => !x.report && x.dirs['upgrade-insecure-requests'] !== undefined)) return true;
    d = docAbove(d);
  }
  return false;
}
const toHttps = (p) => hUrlParse(p[HREF].replace(/^http:/, 'https:').replace(/^ws:/, 'wss:'), null)[HREF];
/** The address that a request of document `d` really goes to. */
function upgraded(d, r, p) {
  const url = p[HREF];
  if (!/^(?:http|ws):$/.test(p[PROTOCOL]) || !d) return url;
  if (X.policed && upgrades(d)) return toHttps(p);
  // A page brought safely asks so for its pictures, films and sounds too (those of `srcset` are stopped).
  return ['image', 'audio', 'video'].includes(r.dest) && !r.imageSet && !trustworthy(url) && !/^(?:\d+\.){3}\d+$|^\[/.test(p[HOSTNAME]) && safePage(r.inside ?? d) ? toHttps(p) : url;
}
/** Is the page, or one around it, brought over https? */
function safePage(d) { for (; d; d = docAbove(d)) if (originOf(d).startsWith('https:') || (originOf(d).startsWith('null:') && d.url.startsWith('https:'))) return true; return false; }

// ---- elements

/** New nodes in the page: nonces are hidden, the styles written in them are looked at. `one` = an element (state). */
function policedElement(s) {
  const d = docState(s);
  if (s.local === 'meta') { metaPolicy(s); return; }
  if (d.csp === undefined) return;
  parsedAttributes(s);
  if (s.local === 'base') { baseUrl(d); return; }
  if (s.local === 'style') styleArrived(s);
  if (!ALL && MEDIA.has(s.local)) mediaArrived(s);
  if (s.styleSeen !== hAttr(s.id, 'style')) attrStyle(s);
  hideNonce(s);
}
const MEDIA = new Set(['video', 'audio', 'source', 'track']);
/** Films and sounds are the page engine's, but not those that the policy forbids. */
function mediaArrived(s) {
  const d = docState(s), src = hAttr(s.id, 'src'), up = s.local === 'source' || s.local === 'track' ? hParent(s.id) : s.id, of = up === null ? '' : hName(up)[2];
  if (s.ns !== HTML || src === null || src === '' || (of !== 'video' && of !== 'audio') || s.mediaSeen === src || !connected(s) || !d.view) return;
  s.mediaSeen = src;
  const u = docResolve(src, d);
  if (u !== null && policyStops(d, { dest: s.local === 'track' ? 'track' : of }, hUrlParse(u, null), u)) addTimer(() => dispatch(s, s.self, makeEvent(Event, 'error')), 0, false, []);
}
function policedNodes(ids) {
  const look = (id) => { for (const x of hUnderPolicy(id)) policedElement(S(wrap(x))); };
  for (const id of ids) {
    if (hKind(id) !== ELEMENT) continue;
    look(id);
    if (X.shadowsUsed) for (const x of shadowInclusive(id)) { const r = wrappers[x] && S(wrappers[x]).shadow; if (r) look(S(r).id); }
  }
}
/** The nonce stays known, but style sheets and scripts of others cannot read it from the attribute. */
function hideNonce(s) {
  const v = hAttr(s.id, 'nonce');
  if (v === null || v === '' || (s.ns !== HTML && s.ns !== SVG && s.ns !== MATHML) || !docState(s).csp?.some((x) => x.header)) return;
  s.nonce ??= v;
  const keep = s.nonce;
  changeAttr(s, null, null, 'nonce', '');
  s.nonce = keep;
}
/** A `<style>` came into the page or has other rules: may they count? */
function styleArrived(s) {
  const d = docState(s);
  if ((s.ns !== HTML && s.ns !== SVG) || !connected(s)) return;
  const stop = d.csp !== undefined && d.view && ['', 'text/css'].includes(lower(hAttr(s.id, 'type') ?? '')) && childText(s) !== '' && inlineStops(d, s, 'style', childText(s));
  if (!!s.styleStopped !== !!stop) { s.styleStopped = stop; s.sheet = null; hForbidStyle(s.id, !!stop); }
  if (stop) addTimer(() => dispatch(s, s.self, makeEvent(Event, 'error')), 0, false, []);
}
/** A `style` attribute was written as text (not through `element.style`). */
function attrStyle(s) {
  const d = docState(s), v = hAttr(s.id, 'style');
  s.styleSeen = v;
  const stop = v !== null && inlineStops(d, s, 'style attribute', v);
  if (!!s.attrStopped === stop) return;
  s.attrStopped = stop;
  if (s.style) s.style.map = null;
  if (s.local !== 'style') hForbidStyle(s.id, stop);
}

/** What the page engine loads by itself for an element: pictures and fonts named in sheets, imported sheets. */
if (!frame) hOn('mayLoad', (id, what, url) => { const u = hUrlParse(url, null); return !X.policed || u === null || !policyStops(docState(S(wrap(id))), { dest: what }, u, url); });

// ---- telling about it (CSP 5)

const SecurityPolicyViolationEvent = eventClass('SecurityPolicyViolationEvent', Event, [['documentURI', 'str', ''], ['referrer', 'str', ''], ['blockedURI', 'str', ''], ['violatedDirective', 'str', ''], ['effectiveDirective', 'str', ''], ['originalPolicy', 'str', ''], ['sourceFile', 'str', ''], ['sample', 'str', ''],
  ['disposition', 'disposition', 'enforce'], ['statusCode', 'ushort', 0], ['lineNumber', 'ulong', 0], ['columnNumber', 'ulong', 0]]);
/** "Strip URL for use in reports". */
function reportUrl(u) {
  const p = hUrlParse(u, null);
  if (p === null) return u;
  if (p[PROTOCOL] !== 'http:' && p[PROTOCOL] !== 'https:' && p[PROTOCOL] !== 'ws:' && p[PROTOCOL] !== 'wss:') return p[PROTOCOL].slice(0, -1);
  return p[HREF].replace(/^ws/, 'http').replace(/#.*$/s, '').replace(/^([a-z]+:\/\/)[^/@]*@/, '$1');
}
/** The address of the script at fault, as a violation shows it: a scheme alone when it is not a web address, '' when it is no address. */
function sourceUrl(u) {
  const p = hUrlParse(u, null);
  if (p === null) return '';
  if (!/^(https?|wss?):$/.test(p[PROTOCOL])) return p[PROTOCOL].slice(0, -1);
  return p[HREF].replace(/[?#].*$/s, '').replace(/^([a-z]+:\/\/)[^/@]*@/, '$1');
}
/** Policy `x` of document `d` was broken. `what` = 'inline', 'eval' or an address. */
function violated(d, x, name, list, what, el = null, source = '', shown = undefined, asked = undefined) {
  const at = asked ?? newRealm.where(undefined, true) ?? (what === 'inline' && el && el.local === 'script' && el.byParser && name === 'script-src-elem' ? `${hScriptLine(el.id)} ${d.url}` : undefined), [, line, column, file] = /^(\d+) (\d+) (.*)$/s.exec(at ?? '') ?? [null, 0, 0, ''];
  const v = {
    documentURI: reportUrl(d.url), referrer: d.referrer ?? (d.id === 0 ? hReferrer() : ''), blockedURI: what === 'inline' || what === 'eval' || what.startsWith('trusted-types-') ? what : /^https?:\/\/[^/?#]*$/i.test(what) ? what : reportUrl(what), violatedDirective: name, effectiveDirective: name, originalPolicy: x.text,
    sourceFile: file === '' ? '' : sourceUrl(file), sample: shown ?? (keyword(list, "'report-sample'") ? [...source.slice(0, 80)].slice(0, 40).join('') : ''), disposition: x.report ? 'report' : 'enforce', statusCode: d.status ?? (/^https?:/.test(d.url) ? 200 : 0), lineNumber: +line, columnNumber: +column,
  };
  hLog(`CSP${x.report ? ' (report only)' : ''}: ${name}: ${v.blockedURI}`);
  const w = d.view;
  if (w && !S(w).dead) S(w).api.violation(v, x, el);
}
/** The same, in the window (or worker) it belongs to: the event, then the reports. */
function tellViolation(v, x, el) {
  const d = S(document);
  addTimer(() => {
    const e = makeEvent(SecurityPolicyViolationEvent, 'securitypolicyviolation', { ...v, bubbles: true, composed: true });
    if (S(win).worker) dispatch(S(win), win, e); else if (el && connected(el) && docState(el) === S(document)) dispatch(el, el.self, e); else dispatch(S(document), document, e);
  }, 0, false, []);
  const group = x.dirs['report-to']?.[0], body = {
    blockedURL: v.blockedURI, columnNumber: v.sourceFile === '' ? null : v.columnNumber, disposition: v.disposition, documentURL: v.documentURI, effectiveDirective: v.effectiveDirective, lineNumber: v.sourceFile === '' ? null : v.lineNumber,
    originalPolicy: v.originalPolicy, referrer: v.referrer, sample: v.sample, sourceFile: v.sourceFile === '' ? null : v.sourceFile, statusCode: v.statusCode,
  };
  newReport('csp-violation', body, group === undefined ? undefined : d.endpoints?.get(group));
  if (group !== undefined) return;
  const old = { 'document-uri': v.documentURI, referrer: v.referrer, 'violated-directive': v.violatedDirective, 'effective-directive': v.effectiveDirective, 'original-policy': v.originalPolicy, disposition: v.disposition, 'blocked-uri': v.blockedURI };
  if (v.sourceFile !== '') Object.assign(old, { 'line-number': v.lineNumber, 'column-number': v.columnNumber, 'source-file': v.sourceFile });
  Object.assign(old, { 'status-code': v.statusCode, 'script-sample': v.sample });
  // (What was told once in all its details is not sent again.)
  const key = JSON.stringify(old), sent = (d.reportsSent ??= new Set());
  if (x.dirs['report-uri'] !== undefined) { if (sent.has(key)) return; if (sent.size < 1000) sent.add(key); }
  for (const t of x.dirs['report-uri'] ?? []) {
    const u = hResolve(t, x.self[HREF] ?? d.url);
    if (u !== null) sendReport(d, u, 'application/csp-report', { 'csp-report': old }, 'no-cors');
  }
}
/** A report leaves in a task of its own (`now`: the page goes away), and nobody waits for the answer. */
function sendReport(d, url, type, what, mode, now = false) {
  const go = () => doFetch({ method: 'POST', url, headers: [['Content-Type', type]], bytes: utf8(JSON.stringify(what)), mode, credentials: 'same-origin', redirect: 'follow', origin: originText(d), dest: 'report', doc: d, inner: true, simple: mode === 'no-cors', keepalive: now }, (a) => a.feed?.drop());
  if (now) go(); else addTimer(go, 0, false, []);
}

// ---- Reporting API: what pages hear about themselves

// (A report is a plain object, { body, type, url }: it can be copied and sent in messages.)
/** The body of a report as an object of this window, its parts in the order of their names. */
const plainBody = (b) => { const o = {}; for (const k of Object.keys(b).sort()) o[k] = b[k]; return o; };
const reporting = { observers: [], kept: [], leaving: new Map() };
class ReportingObserver {
  constructor(callback, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    if (typeof callback !== 'function') throw new TypeError('not a function');
    const o = dict(options);
    brand(this, { self: this, callback, types: o.types === undefined ? null : Array.from(o.types, str), buffered: !!o.buffered, queue: [] });
  }
  observe() {
    const s = S(this);
    if (!reporting.observers.includes(s)) reporting.observers.push(s);
    if (!s.buffered) return;
    s.buffered = false;
    for (const r of reporting.kept) offerReport(s, r);
  }
  disconnect() { const s = S(this); reporting.observers = reporting.observers.filter((x) => x !== s); }
  takeRecords() { return S(this).queue.splice(0); }
}
idl(ReportingObserver);
function offerReport(s, r) {
  if (s.types && s.types.length && !s.types.includes(r.type)) return;
  s.queue.push(r);
  if (s.queue.length > 1) return;
  addTimer(() => { const l = s.queue.splice(0); if (l.length) try { rApply(s.callback, s.self, [l, s.self]); } catch (e) { reportException(e); } }, 0, false, []);
}
/** "Generate and queue a report"; `to` = where it is sent (undefined = only the observers hear of it). */
function newReport(type, body, to, again = false) {
  const d = S(document), url = askedUrl(d.url), r = { body: plainBody(body), type, url };
  if (!again) {
    reporting.kept.push(r);
    // (The last hundred of each kind.)
    if (reporting.kept.length > 100) { const alike = reporting.kept.filter((x) => x.type === type); if (alike.length > 100) reporting.kept.splice(reporting.kept.indexOf(alike[0]), 1); }
    for (const s of reporting.observers) offerReport(s, r);
  }
  if (to !== undefined) queueReport(to, { body: r.body, type, url, user_agent: 'Mozilla/5.0 (CyberUniverse; x86_64) CyberWeb/1.0' }, d);
}
function queueReport(to, what, d) {
  const was = hNow();
  let l = reporting.leaving.get(to);
  if (!l) {
    reporting.leaving.set(to, (l = []));
    // (Those that come together go together.)
    l.go = (now) => { if (reporting.leaving.get(to) === l) { reporting.leaving.delete(to); sendReport(d, to, 'application/reports+json', l.map(([x, t]) => ({ ...x, age: Math.max(0, Math.round(hNow() - t)) })), 'cors', now); } };
    addTimer(() => l.go(false), 50, false, []);
  }
  l.push([what, was]);
}
/** The page goes away: what it still had to tell leaves now. */
function reportsLeave() { for (const l of [...reporting.leaving.values()]) l.go(true); }
/** Something old was used: the page hears that it will not be there for ever. */
function deprecated(id, message) {
  const [, line, column, file] = /^(\d+) (\d+) (.*)$/s.exec(newRealm.where(undefined, true) ?? '') ?? [];
  newReport('deprecation', { id, message, anticipatedRemoval: null, sourceFile: file ? askedUrl(file) : null, lineNumber: file ? +line : null, columnNumber: file ? +column : null }, S(document).endpoints?.get('default'));
}
