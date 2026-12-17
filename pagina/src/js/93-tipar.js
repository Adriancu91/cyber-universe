// URLPattern (WHATWG URL Pattern): addresses described by a pattern ("/carti/:id"), as the routers of sites use them.

lazy('URLPattern', () => {

const PARTS = ['protocol', 'username', 'password', 'hostname', 'port', 'pathname', 'search', 'hash'], SPECIAL = ['http', 'https', 'ws', 'wss', 'ftp', 'file'], PORTS = { http: '80', https: '443', ws: '80', wss: '443', ftp: '21' };
const wrong = (m) => { throw new TypeError(m); };
const nameStart = /[$_\p{ID_Start}]/u, nameMore = /[$_\u200c\u200d\p{ID_Continue}]/u;

/** "Tokenize": [type, place, text]. With `loose` a mistake is a token too. */
function tokens(input, loose) {
  const out = [], cps = [...input], at = [0];
  for (const c of cps) at.push(at[at.length - 1] + c.length);
  const add = (type, i, next, from = i, to = next) => { out.push([type, at[i], cps.slice(from, to).join('')]); return next; };
  const bad = (i, next, from) => (loose ? add('invalid', i, next, from ?? i, next) : wrong(`The pattern '${input}' is not well formed`));
  for (let i = 0; i < cps.length;) {
    const c = cps[i];
    if (c === '*') i = add('asterisk', i, i + 1);
    else if (c === '+' || c === '?') i = add('modifier', i, i + 1);
    else if (c === '\\') i = i === cps.length - 1 ? bad(i, i + 1) : add('escaped', i, i + 2, i + 1);
    else if (c === '{') i = add('open', i, i + 1);
    else if (c === '}') i = add('close', i, i + 1);
    else if (c === ':') {
      let j = i + 1;
      while (j < cps.length && (j === i + 1 ? nameStart : nameMore).test(cps[j])) j++;
      i = j === i + 1 ? bad(i, i + 1) : add('name', i, j, i + 1);
    } else if (c === '(') {
      let depth = 1, j = i + 1, good = true;
      while (j < cps.length) {
        const x = cps[j];
        if (x.codePointAt(0) > 127 || (j === i + 1 && x === '?')) { good = false; break; }
        if (x === '\\') { if (j === cps.length - 1 || cps[j + 1].codePointAt(0) > 127) { good = false; break; } j += 2; continue; }
        if (x === ')') { if (--depth === 0) { j++; break; } } else if (x === '(') { depth++; if (j === cps.length - 1 || cps[j + 1] !== '?') { good = false; break; } }
        j++;
      }
      i = !good || depth > 0 || j === i + 2 ? bad(i, i + 1) : add('regexp', i, j, i + 1, j - 1);
    } else i = add('char', i, i + 1);
  }
  out.push(['end', input.length, '']);
  return out;
}

const escapeRegexp = (t) => t.replace(/[.+*?^${}()[\]|/\\]/g, '\\$&'), escapePattern = (t) => t.replace(/[+*?:{}()\\]/g, '\\$&');
const PLAIN = { between: '', prefix: '' }, HOST = { between: '.', prefix: '' }, PATH = { between: '/', prefix: '/' };
const segment = (o) => `[^${escapeRegexp(o.between)}]+?`;

/** "Parse a pattern string": the parts { type, value, modifier, name, prefix, suffix }. */
function parse(input, o, encode) {
  const list = tokens(input, false), parts = [];
  let i = 0, waiting = '', number = 0;
  const take = (type) => (list[i][0] === type ? list[i++] : null), flush = () => { if (waiting !== '') { const value = encode(waiting); waiting = ''; parts.push({ type: 'fixed', value, modifier: '' }); } };
  const wild = (name) => take('regexp') ?? (name === null ? take('asterisk') : null), modifier = () => (take('modifier') ?? take('asterisk'))?.[2] ?? '';
  const plain = () => { let t = ''; for (;;) { const x = take('char') ?? take('escaped'); if (x === null) return t; t += x[2]; } };
  const add = (prefix, name, re, suffix, mod) => {
    if (name === null && re === null && mod === '') { waiting += prefix; return; }
    flush();
    if (name === null && re === null) { if (prefix !== '') parts.push({ type: 'fixed', value: encode(prefix), modifier: mod }); return; }
    let value = re === null ? segment(o) : re[0] === 'asterisk' ? '.*' : re[2], type = 'regexp';
    if (value === segment(o)) { type = 'segment'; value = ''; } else if (value === '.*') { type = 'full'; value = ''; }
    const n = name !== null ? name[2] : `${number++}`;
    if (parts.some((p) => p.name === n)) wrong(`The name '${n}' comes twice`);
    parts.push({ type, value, modifier: mod, name: n, prefix: encode(prefix), suffix: encode(suffix) });
  };
  while (i < list.length) {
    const c = take('char'), name = take('name'), re = wild(name);
    if (name !== null || re !== null) {
      let prefix = c?.[2] ?? '';
      if (prefix !== '' && prefix !== o.prefix) { waiting += prefix; prefix = ''; }
      flush();
      add(prefix, name, re, '', modifier());
      continue;
    }
    const fixed = c ?? take('escaped');
    if (fixed !== null) { waiting += fixed[2]; continue; }
    if (take('open') !== null) {
      const prefix = plain(), n = take('name'), r = wild(n), suffix = plain();
      if (take('close') === null) wrong(`The pattern '${input}' is not well formed`);
      add(prefix, n, r, suffix, modifier());
      continue;
    }
    flush();
    if (take('end') === null) wrong(`The pattern '${input}' is not well formed`);
  }
  return parts;
}
function regexpOf(parts, o) {
  let t = '^';
  for (const p of parts) {
    if (p.type === 'fixed') { t += p.modifier === '' ? escapeRegexp(p.value) : `(?:${escapeRegexp(p.value)})${p.modifier}`; continue; }
    const re = p.type === 'segment' ? segment(o) : p.type === 'full' ? '.*' : p.value, once = p.modifier === '' || p.modifier === '?', a = escapeRegexp(p.prefix), b = escapeRegexp(p.suffix);
    if (a === '' && b === '') t += once ? `(${re})${p.modifier}` : `((?:${re})${p.modifier})`;
    else if (once) t += `(?:${a}(${re})${b})${p.modifier}`;
    else t += `(?:${a}((?:${re})(?:${b}${a}(?:${re}))*)${b})${p.modifier === '*' ? '?' : ''}`;
  }
  return `${t}$`;
}
/** The pattern written again, in its simplest form. */
function textOfParts(parts, o) {
  let t = '';
  parts.forEach((p, i) => {
    const prev = parts[i - 1] ?? null, next = parts[i + 1] ?? null;
    if (p.type === 'fixed') { t += p.modifier === '' ? escapePattern(p.value) : `{${escapePattern(p.value)}}${p.modifier}`; return; }
    const own = !/^[0-9]/.test(p.name);
    let group = p.suffix !== '' || (p.prefix !== '' && p.prefix !== o.prefix);
    if (!group && own && p.type === 'segment' && p.modifier === '' && next !== null && (next.prefix ?? '') === '' && (next.suffix ?? '') === '') group = next.type === 'fixed' ? nameMore.test([...next.value][0] ?? '') : /^[0-9]/.test(next.name);
    if (!group && p.prefix === '' && prev !== null && prev.type === 'fixed' && o.prefix !== '' && [...prev.value].at(-1) === o.prefix) group = true;
    if (group) t += '{';
    t += escapePattern(p.prefix);
    if (own) t += `:${p.name}`;
    if (p.type === 'regexp') t += `(${p.value})`;
    else if (p.type === 'segment') { if (!own) t += `(${segment(o)})`; } else t += !own && (prev === null || prev.type === 'fixed' || prev.modifier !== '' || group || p.prefix !== '') ? '*' : '(.*)';
    if (p.type === 'segment' && own && p.suffix !== '' && nameMore.test([...p.suffix][0])) t += '\\';
    t += escapePattern(p.suffix);
    if (group) t += '}';
    t += p.modifier;
  });
  return t;
}
function compile(input, encode, o, ignoreCase = false) {
  const parts = parse(input, o, encode);
  let re;
  try { re = new RegExp(regexpOf(parts, o), ignoreCase ? 'vi' : 'v'); } catch { wrong(`'${input}' has an expression that is not valid`); }
  return { re, names: parts.filter((p) => p.type !== 'fixed').map((p) => p.name), text: textOfParts(parts, o), parts, o, encode, own: parts.some((p) => p.type === 'regexp') };
}
const special = (c) => SPECIAL.some((s) => c.re.test(s));

// ---- each part as the parser of addresses writes it

const DUMMY = 'http://dummy.test/', set = (i, v) => hUrlSet(DUMMY, i, v);
const CANON = {
  protocol(v) { if (v === '') return v; const p = hUrlParse(`${v}://dummy.test`, null); return p === null ? wrong(`'${v}' is not a protocol`) : p[PROTOCOL].slice(0, -1); },
  username: (v) => (v === '' ? v : set(USERNAME, v)[USERNAME]),
  password: (v) => (v === '' ? v : set(PASSWORD, v)[PASSWORD]),
  hostname(v) {
    // (The parser of addresses stops where the name ends.)
    v = v.split(/[/?#\\]/)[0];
    if (v === '') return v;
    const h = /[\s%:<>@^|\u0000-\u001f]/.test(v.replace(/[\t\n\r]/g, '').replace(/^\[.*\]$/, '')) && !/%[0-9a-f]{2}/i.test(v) ? 'dummy.test' : set(HOSTNAME, v)[HOSTNAME];
    return h === 'dummy.test' && lower(v) !== h ? wrong(`'${v}' is not the name of a site`) : h;
  },
  six: (v) => (/^[0-9a-f[\]:]*$/i.test(v) ? lower(v) : wrong(`'${v}' is not an IPv6 address`)),
  port(v, protocol = '') {
    if (v === '') return v;
    const m = /^\d+/.exec(v.replace(/[\t\n\r]/g, ''));
    if (m === null || +m[0] > 65535) wrong(`'${v}' is not a port`);
    const n = `${+m[0]}`;
    return PORTS[protocol] === n ? '' : n;
  },
  pathname(v) { if (v === '') return v; const lead = v[0] === '/', p = set(PATHNAME, lead ? v : `/-${v}`)[PATHNAME]; return lead ? p : p.slice(2); },
  opaque(v) { if (v === '') return v; const p = hUrlParse(`data:${v.replace(/#/g, '%23').replace(/\?/g, '%3F')}`, null); return p === null ? wrong('not a path') : p[PATHNAME].replace(/%3F/g, '?').replace(/%23/g, '#'); },
  search: (v) => (v === '' ? v : set(SEARCH, v)[SEARCH].slice(1)),
  hash: (v) => (v === '' ? v : set(HASH, v)[HASH].slice(1)),
};

/** "Parse a constructor string": a whole address as a pattern, cut into its parts. */
function cut(input) {
  const list = tokens(input, true), out = {};
  let state = 'init', i = 0, start = 0, step = 1, depth = 0, six = 0, web = false;
  const is = (k, c) => { const t = list[k] ?? list[list.length - 1]; return t[2] === c && ['char', 'escaped', 'invalid'].includes(t[0]); }, text = () => input.slice(list[start][1], list[i][1]);
  const change = (to, skip) => {
    if (!['init', 'authority', 'done'].includes(state)) out[state] = text();
    if (state !== 'init' && to !== 'done') {
      const before = (l) => l.includes(state), after = (l) => l.includes(to), head = ['protocol', 'authority', 'username', 'password'];
      if (before(head) && after(['port', 'pathname', 'search', 'hash'])) out.hostname ??= '';
      if (before([...head, 'hostname', 'port']) && after(['search', 'hash'])) out.pathname ??= web ? '/' : '';
      if (before([...head, 'hostname', 'port', 'pathname']) && to === 'hash') out.search ??= '';
    }
    state = to; i += skip; start = i; step = 0;
  };
  const back = (to) => { i = start; step = 0; state = to; };
  const asks = () => is(i, '?') || (list[i][2] === '?' && (i === 0 || !['name', 'regexp', 'close', 'asterisk'].includes(list[i - 1][0])));
  for (; i < list.length; i += step) {
    step = 1;
    const [type] = list[i];
    if (type === 'end') {
      if (state === 'init') { i = start; step = 0; if (is(i, '#')) change('hash', 1); else if (asks()) change('search', 1); else change('pathname', 0); continue; }
      if (state === 'authority') { back('hostname'); continue; }
      change('done', 0);
      break;
    }
    if (type === 'open') { depth++; continue; }
    if (depth > 0) { if (type === 'close') depth--; else continue; }
    switch (state) {
      case 'init': if (is(i, ':')) back('protocol'); break;
      case 'protocol':
        if (is(i, ':')) { web = special(compile(text(), CANON.protocol, PLAIN)); if (is(i + 1, '/') && is(i + 2, '/')) change('authority', 3); else change(web ? 'authority' : 'pathname', 1); }
        break;
      case 'authority': if (is(i, '@')) back('username'); else if (is(i, '/') || asks() || is(i, '#')) back('hostname'); break;
      case 'username': if (is(i, ':')) change('password', 1); else if (is(i, '@')) change('hostname', 1); break;
      case 'password': if (is(i, '@')) change('hostname', 1); break;
      case 'hostname':
        if (is(i, '[')) six++; else if (is(i, ']')) six--; else if (is(i, ':') && six === 0) change('port', 1); else if (is(i, '/')) change('pathname', 0); else if (asks()) change('search', 1); else if (is(i, '#')) change('hash', 1);
        break;
      case 'port': if (is(i, '/')) change('pathname', 0); else if (asks()) change('search', 1); else if (is(i, '#')) change('hash', 1); break;
      case 'pathname': if (asks()) change('search', 1); else if (is(i, '#')) change('hash', 1); break;
      case 'search': if (is(i, '#')) change('hash', 1); break;
    }
  }
  if (out.hostname !== undefined) out.port ??= '';
  return out;
}

const initArg = (v) => { const d = dict(v), out = {}; for (const k of ['baseURL', ...PARTS.toSorted()]) if (d[k] !== undefined) out[k] = usv(d[k]); return out; };
/** "Process a URLPatternInit"; `pattern` = for a pattern, else for an address. */
function complete(init, pattern, out) {
  let base = null;
  const keep = (t) => (pattern ? escapePattern(t) : t), no = (...l) => l.every((k) => init[k] === undefined);
  if (init.baseURL !== undefined) {
    base = hUrlParse(init.baseURL, null) ?? wrong(`'${init.baseURL}' is not a valid address`);
    if (no('protocol')) out.protocol = keep(base[PROTOCOL].slice(0, -1));
    if (!pattern && no('protocol', 'hostname', 'port', 'username')) { out.username = base[USERNAME]; if (no('password')) out.password = base[PASSWORD]; }
    if (no('protocol', 'hostname')) out.hostname = keep(base[HOSTNAME]);
    if (no('protocol', 'hostname', 'port')) out.port = base[PORT];
    if (no('protocol', 'hostname', 'port', 'pathname')) out.pathname = keep(base[PATHNAME]);
    if (no('protocol', 'hostname', 'port', 'pathname', 'search')) out.search = keep(base[SEARCH].slice(1));
    if (no('protocol', 'hostname', 'port', 'pathname', 'search', 'hash')) out.hash = keep(base[HASH].slice(1));
  }
  const put = (k, v, f) => { out[k] = pattern ? v : f(v); };
  if (init.protocol !== undefined) put('protocol', init.protocol.replace(/:$/, ''), CANON.protocol);
  for (const k of ['username', 'password', 'hostname']) if (init[k] !== undefined) put(k, init[k], CANON[k]);
  const protocol = out.protocol ?? '', web = protocol === '' || SPECIAL.includes(protocol);
  if (init.port !== undefined) put('port', init.port, (v) => CANON.port(v, protocol));
  if (init.pathname !== undefined) {
    let p = init.pathname;
    const absolute = p !== '' && (p[0] === '/' || (pattern && /^(?:\\\/|\{\/)/.test(p)));
    if (base !== null && base[PATHNAME].startsWith('/') && !absolute) { const b = keep(base[PATHNAME]), at = b.lastIndexOf('/'); if (at >= 0) p = b.slice(0, at + 1) + p; }
    put('pathname', p, web ? CANON.pathname : CANON.opaque);
  }
  if (init.search !== undefined) put('search', init.search.replace(/^\?/, ''), CANON.search);
  if (init.hash !== undefined) put('hash', init.hash.replace(/^#/, ''), CANON.hash);
  return out;
}
const isInit = (v) => v === undefined || v === null || typeof v === 'object' || typeof v === 'function';

class URLPattern {
  constructor(input = undefined, baseURL = undefined, options = undefined) {
    let init;
    if (arguments.length >= 2 && isInit(baseURL) && arguments.length < 3) { options = baseURL; baseURL = undefined; }
    const ignoreCase = !!dict(options).ignoreCase;
    if (isInit(input)) { if (baseURL !== undefined) wrong('An address to begin from goes only with a text'); init = initArg(input); } else {
      const base = baseURL === undefined ? undefined : usv(baseURL);
      init = cut(usv(input));
      if (base === undefined && init.protocol === undefined) wrong('The pattern has no protocol, and there is no address to begin from');
      if (base !== undefined) init.baseURL = base;
    }
    const p = complete(init, true, {}), s = {};
    for (const k of PARTS) p[k] ??= '*';
    if (PORTS[p.protocol] !== undefined && p.port === PORTS[p.protocol]) p.port = '';
    s.protocol = compile(p.protocol, CANON.protocol, PLAIN);
    s.username = compile(p.username, CANON.username, PLAIN); s.password = compile(p.password, CANON.password, PLAIN);
    s.hostname = compile(p.hostname, /^(?:\[|\{\[|\\\[)/.test(p.hostname) && p.hostname.length > 1 ? CANON.six : CANON.hostname, HOST);
    s.port = compile(p.port, (v) => CANON.port(v), PLAIN);
    s.pathname = special(s.protocol) ? compile(p.pathname, CANON.pathname, PATH, ignoreCase) : compile(p.pathname, CANON.opaque, PLAIN, ignoreCase);
    s.search = compile(p.search, CANON.search, PLAIN, ignoreCase); s.hash = compile(p.hash, CANON.hash, PLAIN, ignoreCase);
    brand(this, { urlPattern: s });
  }
  test(input = undefined, baseURL = undefined) { return match(S(this).urlPattern, input, baseURL) !== null; }
  exec(input = undefined, baseURL = undefined) { return match(S(this).urlPattern, input, baseURL); }
  generate(component, groups) {
    if (arguments.length < 2) few(2, arguments.length);
    const k = oneOf(component, PARTS, 'component'), c = S(this).urlPattern[k], g = dict(groups);
    let t = '';
    for (const p of c.parts) {
      if (p.modifier !== '' || p.type === 'regexp' || p.type === 'full') wrong('This pattern does not say one address');
      if (p.type === 'fixed') { t += p.value; continue; }
      if (g[p.name] === undefined) wrong(`'${p.name}' is missing`);
      const v = c.encode(usv(g[p.name]));
      if (!new RegExp(`^${segment(c.o)}$`, 'v').test(v)) wrong(`'${v}' does not fit '${p.name}'`);
      t += p.prefix + v + p.suffix;
    }
    return t;
  }
  get hasRegExpGroups() { const p = S(this).urlPattern; return PARTS.some((k) => p[k].own); }
}
for (const k of PARTS) oDefine(URLPattern.prototype, k, { ...oGetDesc({ get [k]() { return S(this).urlPattern[k].text; } }, k), enumerable: true, configurable: true });
idl(URLPattern);
function match(s, input, baseURL) {
  const inputs = [], at = Object.fromEntries(PARTS.map((k) => [k, '']));
  if (isInit(input)) {
    if (baseURL !== undefined) wrong('An address to begin from goes only with a text');
    const init = initArg(input);
    inputs.push(init);
    try { complete(init, false, at); } catch { return null; }
  } else {
    const t = usv(input), base = baseURL === undefined ? null : usv(baseURL);
    inputs.push(t);
    if (base !== null) { if (hUrlParse(base, null) === null) return null; inputs.push(base); }
    const u = hUrlParse(t, base);
    if (u === null) return null;
    Object.assign(at, { protocol: u[PROTOCOL].slice(0, -1), username: u[USERNAME], password: u[PASSWORD], hostname: u[HOSTNAME], port: u[PORT], pathname: u[PATHNAME], search: u[SEARCH].slice(1), hash: u[HASH].slice(1) });
  }
  const out = { inputs };
  for (const k of PARTS) {
    const m = s[k].re.exec(at[k]);
    if (m === null) return null;
    const groups = {};
    s[k].names.forEach((n, i) => oDefine(groups, n, { value: m[i + 1], writable: true, enumerable: true, configurable: true }));
    out[k] = { input: at[k], groups };
  }
  return out;
}

});
