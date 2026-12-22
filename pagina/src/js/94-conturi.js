// "Continue with …" done by the browser itself (Federated Credential Management, Login Status API): the page names who can say who the
// user is, the browser asks them which accounts he has with them, he chooses one in a window of the browser, the page gets the proof.
// Until then neither side hears of the other. The window is the page engine's (`Pagina::accounts`, `ask_account`); without it pages
// see nothing of this. `X.account` = the request of now: { w, d, mode, mediation, list, shown: the kind of window, over }.

if (passkeyKit !== null && hFull('accounts') === true) {
  const { Credential, CR } = passkeyKit, DAY = 86400000;

  // ---- what is kept: `in <origin>` = is the user logged in there ("yes", "no"); `with <page> <provider>` = accounts given to the page;
  // `quiet <page>` = no choice without the user; `rest <page>` = until when the page may not ask by itself

  const book = () => { if (!X.accountBook) { X.accountBook = new Map(); const l = hStored(true, 'fedcm:'); for (let i = 0; i + 1 < l.length; i += 2) X.accountBook.set(l[i], l[i + 1]); } return X.accountBook; };
  const write = (k, v) => { if (v === null) book().delete(k); else book().set(k, v); hStore(true, 'fedcm:', k, v); };
  const given = (site, provider) => JSON.parse(book().get(`with ${site} ${provider}`) ?? '[]');
  const give = (site, provider, list) => write(`with ${site} ${provider}`, list.length === 0 ? null : JSON.stringify(list));
  const hostName = (o) => hUrlParse(o, null)?.[HOST] ?? o;

  // ---- asking a provider; the page sees nothing of it, nor do its service workers

  const policyLets = (d, p) => !(X.policed && policyStops(d, { dest: '' }, p, p[HREF]));
  /** The answer as { status, value (undefined = not JSON) }; null = none came. */
  const bring = (req, r) => new Promise((go) => {
    const end = (a, bytes) => {
      const type = typeOf(a.headers)?.essence ?? '';
      let value;
      if (type === 'application/json' || type === 'text/json' || type.endsWith('+json')) try { value = JSON.parse(utf8Text(bytes ?? new Uint8Array(0))); } catch { /* not JSON */ }
      go({ status: a.status, value: value !== null && typeof value === 'object' ? value : undefined, headers: a.headers });
    };
    const stop = doFetch({
      doc: null, method: 'GET', bytes: null, mode: 'no-cors', credentials: 'omit', redirect: 'error', referrer: '', referrerPolicy: 'no-referrer', dest: 'webidentity', origin: 'null', side: 2, own: true, inner: true, cache: 'no-cache',
      ...r, headers: [['Accept', 'application/json'], ...r.headers ?? []],
    }, (a) => { if (a.error !== undefined) go(null); else if (a.feed) gather(a.feed, (b, error) => (error === null ? end(a, b) : go(null))); else end(a, a.bytes); });
    req?.stops.push(stop);
  });
  const good = (a) => (a !== null && a.status >= 200 && a.status <= 299 ? a.value ?? null : null);
  const text = (v) => (typeof v === 'string' ? v : undefined), texts = (v) => (Array.isArray(v) ? v.filter((x) => typeof x === 'string') : undefined);
  /** What a provider says about itself, checked against the list at the root of its site; null = it cannot be used. */
  async function configOf(req, d, url, needs) {
    const p = hUrlParse(url, null), rootUrl = `${p[PROTOCOL]}//${p[HOSTNAME] === 'localhost' ? p[HOST] : hSite(p[HOSTNAME])}/.well-known/web-identity`;
    if (!policyLets(d, p)) return null;
    const [root, c] = (await Promise.all([bring(req, { url: rootUrl }), bring(req, { url })])).map(good);
    const near = sameSiteOrigins(p[ORIGIN], originOf(d));
    if (c === null || (root === null && !near)) return null;
    const at = (v) => { const u = text(v) ? hUrlParse(v, url) : null; return u === null || u[ORIGIN] !== p[ORIGIN] ? undefined : u[HREF]; };
    const o = { url: p[HREF], origin: p[ORIGIN], accounts: at(c.accounts_endpoint), proof: at(c.id_assertion_endpoint), login: at(c.login_url), leave: at(c.disconnect_endpoint), about: at(c.client_metadata_endpoint), label: text(c.account_label), more: !!(c.modes?.active?.supports_use_other_account ?? c.supports_use_other_account), brand: { name: text(c.branding?.name) } };
    for (const k of needs) if (o[k] === undefined) return null;
    const same = (v, w) => (hUrlParse(text(v) ?? '', rootUrl)?.[HREF]) === w;
    if (text(root?.accounts_endpoint) && text(root.login_url)) return same(root.accounts_endpoint, o.accounts) && same(root.login_url, o.login) ? o : null;
    const l = texts(root?.provider_urls);
    // (The site's own accounts need no list, only something that says that they are meant for others' eyes too.)
    if (near && (l !== undefined || o.about === undefined)) return o;
    return l?.length === 1 && same(l[0], p[HREF]) ? o : null;
  }
  /** The accounts that the user has there: [] = none, null = something went wrong. */
  async function accountsOf(req, c) {
    const v = good(await bring(req, { url: c.accounts, credentials: 'include' }));
    if (v === null || !Array.isArray(v.accounts)) return null;
    const out = [];
    for (const a of v.accounts) {
      const id = text(a?.id), name = text(a.name), email = text(a.email), tel = text(a.tel), user = text(a.username);
      if (!id || ![name, email, tel, user].some((x) => x)) return null;
      out.push({ id, name: name || user || email || tel, email: email || tel || user || '', given: text(a.given_name) ?? '', full: name ?? '', mail: email ?? '', picture: text(a.picture) ?? '', clients: texts(a.approved_clients), logins: texts(a.login_hints) ?? [], domains: texts(a.domain_hints) ?? [], labels: texts(a.label_hints) ?? [] });
    }
    return out;
  }
  const fits = (a, p, c) => (p.loginHint === undefined || a.logins.includes(p.loginHint)) && (p.domainHint === undefined || (p.domainHint === 'any' ? a.domains.length > 0 : a.domains.includes(p.domainHint))) && (c.label === undefined || a.labels.includes(c.label));

  // ---- one request

  const site = (d) => originText(d), network = (m) => new DOMException(m, 'NetworkError');
  function finish(req, ok, value, quickly = true) {
    if (req.over) return;
    req.over = true;
    if (X.account === req) X.account = null;
    for (const f of req.stops.splice(0)) f?.();
    if (req.tab && !req.tab.gone) closeTab(req.tab);
    if (req.shown !== null) { req.shown = null; hFull('askAccount', ''); }
    // (A page that is refused at once would learn that nobody was asked.)
    const wait = quickly || ok || req.mode === 'active' || X.accountDelay === false ? 0 : 60000 + 60000 * Math.random();
    addTimer(() => { if (ok) req.done.resolve(value); else req.done.reject(value); }, wait, false, []);
  }
  const no = (req, why) => finish(req, false, network(why), false);
  /** Shows a window of the browser; the answer comes to `accountSaid`. */
  function show(req, kind, ...said) {
    req.shown = kind;
    hFull('askAccount', kind, hostName(site(req.d)), req.d === topDocument(req.d) ? '' : hostName(site(topDocument(req.d))), req.context, ...said);
  }
  /** The user enters at the provider, in a window of its own. */
  function enter(req, url, then) {
    if (req.tab && !req.tab.gone) closeTab(req.tab);
    X.pressedAt = hNow();
    const w = newTab(win, '', false);
    if (w === null) { no(req, 'No window can be opened'); return; }
    const t = req.tab = tabOf(w);
    t.accounts = { req, then: () => { t.accounts = null; if (!t.gone && !t.closing) closeTab(t); if (!req.over) then(); } };
    S(w).ending.add(() => addTimer(() => { if (t.gone) t.accounts?.then(); }, 0, false, []));
    S(w).api.navigate(url, true, { by: req.d, policy: 'no-referrer', user: true });
  }
  const loggedIn = (p) => book().get(`in ${p.origin}`);
  /** Brings what one provider of the request has: `p.accounts`, or `p.out` = the user is not logged in there. */
  async function look(req, p) {
    p.accounts = []; p.out = false;
    p.config ??= await configOf(req, req.d, p.url, ['accounts', 'proof', 'login']);
    if (p.config === null) return;
    const knew = loggedIn(p);
    if (knew === 'no') { p.out = req.mode === 'active'; return; }
    const l = await accountsOf(req, p.config);
    if (req.over) return;
    if (l === null || l.length === 0) { write(`in ${p.origin}`, 'no'); p.out = knew === 'yes' || req.mode === 'active'; return; }
    write(`in ${p.origin}`, 'yes');
    const known = given(site(req.d), p.origin);
    for (const a of l) { a.p = p; a.old = a.clients !== undefined ? a.clients.includes(p.clientId) : known.includes(a.id); a.returning = known.includes(a.id) && (a.clients === undefined || a.old); a.new = p.before !== undefined && !p.before.includes(a.id); }
    p.accounts = l.filter((a) => fits(a, p, p.config));
    // (Others than those asked for: he can enter with another one.)
    if (p.accounts.length === 0) p.out = true;
    p.accounts.sort((a, b) => b.new - a.new || b.returning - a.returning);
    if (p.config.about && p.accounts.some((a) => !a.old)) {
      const u = new URL(p.config.about), top = topDocument(req.d);
      u.searchParams.set('client_id', p.clientId);
      if (!sameSiteOrigins(originOf(top), originOf(req.d))) u.searchParams.set('top_frame_origin', originText(top));
      const m = good(await bring(req, { url: u.href, headers: [['Origin', site(req.d)]] }));
      const link = (v) => { const x = text(v) ? hUrlParse(v, p.config.about) : null; return x !== null && /^https?:$/.test(x[PROTOCOL]) ? x[HREF] : ''; };
      p.about = { privacy: link(m?.privacy_policy_url), terms: link(m?.terms_of_service_url) };
    }
  }
  async function choose(req) {
    await Promise.all(req.providers.map((p) => look(req, p)));
    if (req.over) return;
    const list = req.list = req.providers.flatMap((p) => p.accounts).sort((a, b) => b.new - a.new), back = list.filter((a) => a.returning);
    if (req.mediation !== 'required' && req.mode !== 'active' && back.length === 1 && !book().has(`quiet ${site(req.d)}`) && !req.entered) { prove(req, back[0], true); return; }
    if (req.mediation === 'silent') { no(req, 'Not without asking the user'); return; }
    const out = req.providers.filter((p) => p.out);
    if (list.length > 0) { show(req, 'choose', ...list.flatMap((a) => [a.name, a.email, a.picture, a.p.config.brand.name ?? hostName(a.p.origin), a.p.about?.privacy ?? '', a.p.about?.terms ?? ''])); return; }
    if (out.length === 0 || req.entered === 2) { no(req, 'There is no account to continue with'); return; }
    req.enterAt = out[0];
    if (req.mode === 'active') logIn(req, out[0]); else show(req, 'enter', out[0].config.brand.name ?? hostName(out[0].origin));
  }
  function logIn(req, p) {
    p.before = p.accounts.map((a) => a.id);
    const was = loggedIn(p);
    if (was !== 'no') write(`in ${p.origin}`, 'no');
    const u = new URL(p.config.login);
    for (const [k, v] of [['login_hint', p.loginHint], ['domain_hint', p.domainHint]]) if (v !== undefined) u.searchParams.set(k, v);
    enter(req, u.href, () => {
      if (loggedIn(p) !== 'yes') { if (was === 'yes' && p.before.length > 0) write(`in ${p.origin}`, 'yes'); no(req, 'The user has not logged in'); return; }
      req.entered = 2;
      choose(req);
    });
  }
  const NAMES = ['name', 'email', 'picture'];
  /** The provider gives the proof for the page ("token"). */
  async function prove(req, a, alone) {
    const { p } = a, { config } = p, o = site(req.d), b = new URLSearchParams(), asked = p.fields === undefined || NAMES.every((x) => p.fields.includes(x)), told = !a.old && asked;
    if (alone) show(req, 'again', a.name, a.email, a.picture, config.brand.name ?? hostName(p.origin)); else { req.shown = null; hFull('askAccount', ''); }
    b.set('client_id', p.clientId);
    if (p.nonce) b.set('nonce', p.nonce);
    b.set('account_id', a.id);
    b.set('disclosure_text_shown', `${told}`);
    b.set('is_auto_selected', `${alone}`);
    b.set('mode', req.mode);
    { const l = p.fields ?? NAMES; if (l.length > 0) b.set('fields', l.join(',')); }
    if (told) b.set('disclosure_shown_for', NAMES.join(','));
    if (p.params !== undefined) b.set('params', p.params);
    const r = await bring(req, { url: config.proof, method: 'POST', mode: 'cors', credentials: 'include', origin: o, headers: [['Content-Type', 'application/x-www-form-urlencoded']], bytes: utf8(b.toString()) });
    if (req.over) return;
    const v = r?.value, where = (x) => { const u = text(x) ? hUrlParse(x, config.proof) : null; return u !== null && sameSiteOrigins(u[ORIGIN], p.origin) ? u[HREF] : ''; };
    if (r === null || v === undefined || v.error !== undefined || r.status < 200 || r.status > 299 || !letsIn(r.headers, o, true)) {
      const e = v?.error ?? {};
      req.error = { error: text(e.error) ?? text(e.code) ?? '', url: where(e.url) };
      if (req.mediation === 'silent') { failed(req); return; }
      show(req, 'failed', config.brand.name ?? hostName(p.origin), req.error.error, req.error.url);
      return;
    }
    const done = (token, id = a.id) => {
      give(o, p.origin, [...new Set([...given(o, p.origin), id])]);
      if (book().has(`quiet ${o}`)) write(`quiet ${o}`, null);
      if (book().has(`rest ${o}`)) write(`rest ${o}`, null);
      finish(req, true, () => brand(oCreate(IdentityCredential.prototype), { kind: 'identity', id: '', token, alone, config: p.said }));
    };
    if ('token' in v) { done(v.token); return; }
    const on = text(v.continue_on) ? hUrlParse(v.continue_on, config.proof) : null;
    // (The provider still has something to ask the user, in a window of its own: `IdentityProvider.resolve` ends it.)
    if (on === null || on[ORIGIN] !== p.origin || req.mediation === 'silent') { no(req, 'The provider has given no proof'); return; }
    if (req.shown !== null) { req.shown = null; hFull('askAccount', ''); }
    req.resolve = { origin: p.origin, done };
    enter(req, on[HREF], () => no(req, 'The user has closed the window'));
  }
  const failed = (req) => finish(req, false, () => new IdentityCredentialError('The provider has refused', req.error));
  /** What the user has answered: 'cancel'; 'account', which; 'enter'; 'more' (about an error). */
  function accountSaid(what, i = 0) {
    const req = X.account;
    if (!req || req.shown === null) return false;
    const { shown } = req;
    if (shown === 'failed') { const { url } = req.error; failed(req); if (what === 'more' && url !== '') { X.pressedAt = hNow(); const w = newTab(win, '', false); if (w !== null) S(w).api.navigate(url, true, { by: req.d, policy: 'no-referrer', user: true }); } return true; }
    if (what === 'account' && shown === 'choose' && req.list[i]) { prove(req, req.list[i], false); return true; }
    if (what === 'enter' && (shown === 'enter' || shown === 'choose')) { const p = shown === 'enter' ? req.enterAt : req.list[i]?.p; req.shown = null; hFull('askAccount', ''); logIn(req, p); return true; }
    if (what !== 'cancel') return false;
    // (Who says no is left alone for a while.)
    if (req.mode !== 'active' && shown === 'choose') write(`rest ${site(req.d)}`, `${hNow() + DAY / 12}`);
    finish(req, false, network('The user has said no'));
    return true;
  }
  S(win).api.accountSaid = accountSaid;
  if (!frame) hOn('account', (what, i) => { const w = X.account?.w; return w && !S(w).dead ? S(w).api.accountSaid(what, i) : false; });

  // ---- what pages have

  class IdentityCredential extends Credential {
    constructor() { illegal(); }
    get token() { return mine(this).token; } get isAutoSelected() { return mine(this).alone; } get configURL() { return mine(this).config; }
    static disconnect(options) { return promised(() => { if (arguments.length < 1) few(1, 0); return leave(dict(options)); }); }
  }
  const mine = (o) => { const s = CR(o); if (s.kind !== 'identity') throw new TypeError('Illegal invocation'); return s; };
  class IdentityCredentialError extends DOMException {
    constructor(message = '', options = undefined) { super(message, 'IdentityCredentialError'); const d = dict(options); S(this).said = d.error === undefined ? '' : str(d.error); S(this).at = d.url === undefined ? '' : usv(d.url); }
    get error() { return S(this).said; } get url() { return S(this).at; }
  }
  const must = (d, k) => { if (d[k] === undefined) throw new TypeError(`'${k}' is missing`); return usv(d[k]); };
  const allowed = (d) => { if (!permits(d, 'identity-credentials-get')) fail('NotAllowedError', 'The page around does not let this frame ask who the user is'); };
  const configUrl = (t) => { const p = hUrlParse(t, null); if (p === null || !/^https?:$/.test(p[PROTOCOL]) || !trustworthy(p[HREF])) fail('InvalidStateError', 'The address of the provider is not good'); return p; };
  function providerArg(v) {
    const d = dict(v), clientId = must(d, 'clientId'), said = must(d, 'configURL'), word = (k) => (d[k] === undefined ? undefined : str(d[k]));
    const p = { clientId, said, domainHint: word('domainHint'), fields: d.fields === undefined ? undefined : seqArg(d.fields, usv), loginHint: word('loginHint'), nonce: word('nonce') };
    const { params } = d;
    if (params !== undefined && params !== null) p.params = JSON.stringify(params);
    return p;
  }
  passkeyKit.identity = (d_) => {
    const o = d_.identity, d = S(document);
    const context = o.context === undefined ? 'signin' : oneOf(o.context, ['signin', 'signup', 'use', 'continue'], 'context'), mode = o.mode === undefined ? 'passive' : oneOf(o.mode, ['active', 'passive'], 'mode');
    if (o.providers === undefined) throw new TypeError("'providers' is missing");
    const providers = seqArg(o.providers, providerArg), mediation = d_.mediation ?? 'optional';
    if (providers.length === 0 || providers.length > 10) throw new TypeError('One to ten providers are asked for');
    if (mediation === 'conditional') throw new TypeError('Not with this mediation');
    allowed(d);
    if (originOf(d).startsWith('null:')) throw network('This page has no site of its own');
    if (mode === 'active' && mediation === 'silent') fail('NotSupportedError', 'A button does not ask silently');
    if (mediation === 'silent' && book().has(`quiet ${site(d)}`)) throw network('Not without asking the user');
    if (mode === 'active' && !userActive()) throw network('Only after the user has pressed something');
    for (const p of providers) {
      // ("any" = those that the user has registered: there are none.)
      if (p.said === 'any') throw network('There are no registered providers');
      const u = configUrl(p.said);
      p.url = u[HREF]; p.origin = u[ORIGIN];
      if (p.clientId === '') fail('InvalidStateError', 'clientId is empty');
    }
    const now = X.account;
    if (now && !S(now.w).dead) {
      if (mode !== 'active' || now.mode === 'active') fail('NotAllowedError', 'Another request waits for the user');
      S(now.w).api.accountOver('A button was pressed');
    }
    const rest = +(book().get(`rest ${site(d)}`) ?? 0), req = { w: win, d, mode, mediation, context, providers, shown: null, over: false, stops: [], list: [], tab: null, done: Promise.withResolvers() };
    X.account = req;
    S(win).ending.add(() => finish(req, false, network('The page is gone')));
    if (d_.signal !== undefined) addAbort(S(d_.signal), () => finish(req, false, d_.signal.reason));
    if (mode !== 'active' && rest > hNow()) no(req, 'The user has said no, not long ago'); else choose(req);
    // (Objects of the answer are made when it is given.)
    return req.done.promise.then((f) => f(), (e) => { throw typeof e === 'function' ? e() : e; });
  };
  S(win).api.accountOver = (why) => finish(X.account, false, network(why));
  passkeyKit.quiet = () => { const o = site(S(document)); if (o !== 'null') write(`quiet ${o}`, '1'); };
  /** `IdentityCredential.disconnect`: the page gives an account back. */
  async function leave(o) {
    const hint = must(o, 'accountHint'), clientId = must(o, 'clientId'), p = configUrl(must(o, 'configURL')), d = S(document), me = site(d);
    allowed(d);
    if (S(win).leaving) throw network('Another account is being given back');
    S(win).leaving = true;
    try {
      const have = given(me, p[ORIGIN]);
      if (have.length === 0) { await turn(); throw network('There is no account to give back'); }
      const c = await configOf(null, d, p[HREF], ['leave']);
      if (c === null) throw network('The provider cannot be asked');
      const b = new URLSearchParams({ client_id: clientId, account_hint: hint }), a = await bring(null, { url: c.leave, method: 'POST', mode: 'cors', credentials: 'include', origin: me, headers: [['Content-Type', 'application/x-www-form-urlencoded']], bytes: utf8(b.toString()) });
      const id = text(good(a)?.account_id), left = have.filter((x) => x !== id);
      give(me, p[ORIGIN], id === undefined || left.length === have.length ? [] : left);
      if (id === undefined) throw network('The provider has not answered well');
    } finally { S(win).leaving = false; }
  }
  /** The window that a provider was given for this request, if this is it. */
  const ownWindow = () => { const t = tabOf(win); return topOf(win) === win ? t?.accounts ?? null : null; };
  class IdentityProvider {
    constructor() { illegal(); }
    static close() { ownWindow()?.then(); }
    static resolve(token, options = undefined) {
      return promised(() => {
        if (arguments.length < 1) few(1, 0);
        const d = dict(options), id = d.accountId === undefined ? undefined : usv(d.accountId), copy = token === undefined ? undefined : JSON.stringify(token), a = S(win).dead ? null : ownWindow(), r = a?.req.resolve;
        if (!r || a.req.over || r.origin !== originOf(S(document))) fail('NotAllowedError', 'Nobody waits for this window');
        r.done(copy === undefined ? undefined : JSON.parse(copy), id);
      });
    }
    static getUserInfo(config) {
      return promised(async () => {
        if (arguments.length < 1) few(1, 0);
        const o = dict(config), clientId = must(o, 'clientId'), p = configUrl(must(o, 'configURL')), d = S(document);
        if (!S(win).frame || originOf(d) !== p[ORIGIN]) fail('InvalidStateError', 'Only for a frame of the provider');
        if (!permits(d, 'identity-credentials-get')) fail('NotAllowedError', 'The page around does not allow it');
        const page = originText(topDocument(d));
        if (book().get(`in ${p[ORIGIN]}`) === 'no' || given(page, p[ORIGIN]).length === 0) throw network('There is nothing to say about the user');
        const c = await configOf(null, d, p[HREF], ['accounts', 'login']), l = c === null ? null : await accountsOf(null, c), known = given(page, p[ORIGIN]), back = (a) => known.includes(a.id) && (a.clients === undefined || a.clients.includes(clientId));
        if (l === null || !l.some(back)) throw network('There is nothing to say about the user');
        return l.sort((a, b) => back(b) - back(a)).map((a) => ({ email: a.mail, name: a.full, givenName: a.given, picture: a.picture }));
      });
    }
  }
  idl(IdentityCredential); idl(IdentityCredentialError); idl(IdentityProvider);

  // ---- Login Status: a site says by itself whether the user is logged in (a header, or a call)

  const around = (d, o) => { for (let w = d.view; w; w = S(w).frame ? docState(S(w).frame).view : null) if (!sameSiteOrigins(originOf(S(S(w).api.document)), o)) return false; return true; };
  class NavigatorLogin {
    constructor() { illegal(); }
    setStatus(status, options = undefined) {
      return promised(async () => {
        if (arguments.length < 1) few(1, 0);
        S(this);
        const v = oneOf(status, ['logged-in', 'logged-out'], 'LoginStatus'), o = dict(options), d = S(document);
        if (o.accounts !== undefined) seqArg(o.accounts, (a) => { const x = dict(a); must(x, 'email'); must(x, 'id'); must(x, 'name'); });
        if (originOf(d).startsWith('null:') || !around(d, originOf(d))) fail('SecurityError', 'Only for a page of the site itself');
        write(`in ${originOf(d)}`, v === 'logged-in' ? 'yes' : 'no');
      });
    }
  }
  idl(NavigatorLogin);
  const login = brand(oCreate(NavigatorLogin.prototype), {});
  member(Navigator, { get login() { S(this); return login; } });
  /** Has the page `page` an account of a provider of the same site as `me`, given by the user? */
  S(win).api.accountTie = (page, me) => !book().has(`quiet ${page}`) && [...book().keys()].some((k) => k.startsWith(`with ${page} `) && sameSiteOrigins(k.slice(6 + page.length), me));
  S(win).api.loginSaid = (headers, url, r) => {
    const m = /^(logged-in|logged-out)\s*(?:;|$)/.exec(trimValue(headerOf(headers, 'set-login') ?? '')), o = originOfUrl(url);
    if (m === null || !trustworthy(url) || r?.own) return;
    if (r && !r.top && !(r.doc?.view && around(r.inside ?? r.doc, o))) return;
    write(`in ${o}`, m[1] === 'logged-in' ? 'yes' : 'no');
  };
}
/** `Set-Login` of an answer to the request `r` (null = the page itself). */
function heardLogin(headers, url, r) { if (headers !== null && headerOf(headers, 'set-login') !== null) S(X.windows[0]).api.loginSaid?.(headers, url, r); }
