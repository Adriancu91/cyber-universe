// Notices on the screen (Notifications API), those of a page and those kept by a site (`ServiceWorkerRegistration.showNotification`),
// the number on the icon (Badging), what the browser keeps about a user (Credential Management, without the keys of WebAuthn).

/** Asks the user for a permission (`Pagina::ask_permission`); the state when he has answered, or at once when nobody asks. */
function askPermission(name) {
  const state = permissionState(name);
  if (state !== 'prompt' || !userAnswers()) return Promise.resolve(state);
  const p = Promise.withResolvers();
  (S(win).asking ??= []).push({ name, p });
  if (hFull('askPermission', originText(S(document)), name) !== true) { S(win).asking.pop(); p.resolve(state); }
  return p.promise;
}
const userAnswers = () => !S(win).dead && !frame?.worker;
/** The answers have changed (`permissionsChanged`). */
function permissionAnswered() {
  const s = S(win);
  for (const a of (s.asking ?? []).splice(0)) { const now = permissionState(a.name); if (now === 'prompt') s.asking.push(a); else a.p.resolve(now); }
}

// ---- notices. X.notices = those shown: { title …, site, reg (kept by it) or s (the Notification object of a page) }

X.notices ??= [];
/** Only the site of the tab itself, not what it holds of others. */
const aloneHere = () => { for (let w = frame?.worker ? frame.parent ?? win : win; S(w).frame && S(w).frame.k === ELEMENT; w = docState(S(w).frame).view) if (!sameOrigin(S(S(w).api.document), docState(S(w).frame))) return false; return true; };
const mayNotify = () => (!S(win).api.secure() || !aloneHere() || originOf(S(document)).startsWith('null:') ? 'denied' : ((p) => (p === 'prompt' ? 'default' : p))(permissionState('notifications')));
const goodLang = (t) => { if (t === '') return t; try { win.Intl.getCanonicalLocales(t); return t; } catch { return ''; } };
/** "Create a notification with a settings object". */
function noticeOf(title, options) {
  const d = dict(options), text = (k) => (d[k] === undefined ? '' : str(d[k])), url = (v) => (v === undefined ? '' : hResolve(usv(v), baseUrl(S(document))) ?? '');
  const o = { site: originOf(S(document)), title, actions: Object.freeze(Array.from(d.actions ?? [], (a) => { const x = dict(a); for (const k of ['action', 'title']) if (x[k] === undefined) throw new TypeError(`'${k}' is missing`); return Object.freeze({ action: str(x.action), title: str(x.title), ...(x.navigate === undefined ? {} : { navigate: url(x.navigate) }), ...(x.icon === undefined ? {} : { icon: url(x.icon) }) }); })),
    badge: url(d.badge), body: text('body'), data: cloneMessage(d.data === undefined ? null : d.data), dir: d.dir === undefined ? 'auto' : oneOf(d.dir, ['auto', 'ltr', 'rtl'], 'dir'), icon: url(d.icon), image: url(d.image), lang: goodLang(text('lang')), navigate: url(d.navigate),
    renotify: !!d.renotify, requireInteraction: !!d.requireInteraction, silent: d.silent === undefined || d.silent === null ? null : !!d.silent, tag: text('tag'), timestamp: d.timestamp === undefined ? Math.floor(Date.now()) : Math.trunc(+d.timestamp) || 0 };
  if (o.silent === true && d.vibrate !== undefined) throw new TypeError('silent and vibrate together');
  if (o.renotify && o.tag === '') throw new TypeError('renotify needs a tag');
  return o;
}
/** Shows it; the older one of the same site with the same tag goes. false = it cannot be shown. */
function showNotice(n) {
  const old = n.tag === '' ? undefined : X.notices.find((x) => x.site === n.site && x.tag === n.tag);
  if (hFull('notify', originText(S(document)), n.title, n.body, n.icon, n.tag) !== true) return false;
  if (old) { X.notices.splice(X.notices.indexOf(old), 1); if (old.s) S(old.w).api.noticeSays(old, 'close'); }
  X.notices.push(n);
  return true;
}
function closeNotice(n, byUser_ = false) {
  const i = X.notices.indexOf(n);
  if (i < 0) return;
  X.notices.splice(i, 1);
  if (!byUser_) hFull('unnotify', n.origin ?? n.site, n.title, n.tag);
  if (n.s) S(n.w).api.noticeSays(n, 'close'); else tellKeeper(n, 'notificationclose', '');
}
const tellKeeper = (n, type, action) => { const sw = n.reg.active; if (sw) X.services.event(sw, type, { notice: n, action }, () => {}); };
S(win).api.noticeSays = (n, type) => addTimer(() => { if (!S(win).dead) dispatch(n.s, n.s.self, makeEvent(Event, type, type === 'click' ? { cancelable: true } : undefined)); }, 0, false, []);
if (!frame) {
  /** The user has pressed (or closed) a notice: the page that showed it hears it, or the program of the site. */
  hOn('notice', (origin, title, tag, what, action) => {
    const n = X.notices.findLast((x) => x.site === origin && x.tag === tag && (tag !== '' || x.title === title));
    if (!n) return false;
    if (what === 'close') { closeNotice(n, true); return true; }
    X.pressedAt = hNow(); X.everByUser = true; X.noticePressed = hNow();
    if (n.s) { S(n.w).api.focus(); S(n.w).api.noticeSays(n, 'click'); return true; }
    const url = n.actions.find((a) => a.action === action)?.navigate ?? n.navigate;
    if (url !== '') { hNavigate(url, 'GET', null, '', false, true, true, null, '', 0, false); closeNotice(n); return true; }
    tellKeeper(n, 'notificationclick', action);
    return true;
  });
}
const NOTICE_PARTS = ['title', 'dir', 'lang', 'body', 'navigate', 'tag', 'image', 'icon', 'badge', 'timestamp', 'renotify', 'silent', 'requireInteraction', 'actions'];
let makingNotice = null;
lazy('Notification', () => {
  class Notification extends EventTarget {
    constructor(title, options = undefined) {
      if (makingNotice === null && frame?.worker === 'service') throw new TypeError('Use registration.showNotification()');
      if (makingNotice === null && arguments.length < 1) few(1, arguments.length);
      super();
      const s = S(this);
      s.self = this;
      if (makingNotice !== null) { s.n = makingNotice; return; }
      const n = (s.n = noticeOf(str(title), options));
      if (n.actions.length) n.actions = Object.freeze([]);
      n.s = s; n.w = win;
      const shown = mayNotify() === 'granted' && showNotice(n);
      addTimer(() => dispatch(s, this, makeEvent(Event, shown ? 'show' : 'error')), 0, false, []);
    }
    static get permission() { return mayNotify(); }
    static get maxActions() { return 2; }
    get data() { const s = S(this); if (!('data' in s)) s.data = receiveMessage(s.n.data).data; return s.data; }
    close() { const { n } = S(this); closeNotice(n); }
  }
  for (const k of NOTICE_PARTS) oDefine(Notification.prototype, k, { ...oGetDesc({ get [k]() { return S(this).n[k]; } }, k), enumerable: true, configurable: true });
  if (!frame?.worker) newRealm.mix(Notification, {
    requestPermission(deprecatedCallback = undefined) {
      const say = (p) => { const now = p === 'prompt' ? 'default' : p; if (typeof deprecatedCallback === 'function') deprecatedCallback(now); return now; };
      return new Promise((ok) => { if (mayNotify() !== 'default') addTimer(() => ok(say(mayNotify())), 0, false, []); else askPermission('notifications').then((p) => addTimer(() => ok(say(p)), 0, false, [])); });
    },
  });
  handlerAccessors(Notification.prototype, ['click', 'show', 'error', 'close']);
  idl(Notification);
});
const noticeObject = (n) => { makingNotice = n; try { return new win.Notification(); } finally { makingNotice = null; } };
if (win.ServiceWorkerRegistration && S(win).api.secure()) member(win.ServiceWorkerRegistration, {
  async showNotification(title, options = undefined) {
    const { reg } = S(this);
    if (arguments.length < 1) few(1, 0);
    const n = noticeOf(str(title), options);
    if (!reg.active) throw new TypeError('There is no active worker');
    if (mayNotify() !== 'granted') throw new TypeError('The user has not allowed it');
    n.reg = reg;
    await turn();
    if (!showNotice(n)) throw new TypeError('It cannot be shown');
  },
  async getNotifications(filter = undefined) {
    const { reg } = S(this), d = dict(filter), tag = d.tag === undefined ? '' : str(d.tag);
    await turn();
    return X.notices.filter((n) => n.reg === reg && !reg.gone && (tag === '' || n.tag === tag)).map(noticeObject);
  },
});
if (frame?.worker === 'service') {
  const NotificationEvent = eventClass('NotificationEvent', win.ExtendableEvent, [['notification', 'any', undefined], ['action', 'str', '']], {}, { required: ['notification'] });
  eventSpecs.get(NotificationEvent).convert.notification = (v) => { if (!(v instanceof win.Notification)) throw new TypeError('not a Notification'); return v; };
  S(win).api.noticeEvent = (type, { notice, action }) => makeEvent(NotificationEvent, type, { notification: noticeObject(notice), action });
}

// ---- the network comes and goes

if (!frame) hOn('online', (on) => {
  if (!!X.offline === !on) return;
  X.offline = !on;
  const tell = (w) => { if (!S(w).dead) dispatch(S(w), w, S(w).api.event('Event', on ? 'online' : 'offline', {})); for (const s of S(w).workers ?? []) if (s.w) tell(s.w); };
  for (const w of [...X.windows]) tell(w);
});
if (!frame?.worker) member(Document, { get wasDiscarded() { D(this); return false; } });

// ---- the number on the icon of the site

if (S(win).api.secure()) {
  const badge = async (n) => {
    const d = S(document);
    if (S(win).dead) fail('InvalidStateError', 'The page is gone');
    if (!frame?.worker && !sameOrigin(d, topDocument(d))) fail('SecurityError', 'Only the site of the page itself');
    hFull('badge', originText(d), n);
  };
  member(Navigator, {
    setAppBadge(contents = undefined) {
      return promised(() => {
        S(this);
        let n = -1;
        if (contents !== undefined) { n = Math.trunc(+contents); if (!Number.isFinite(+contents) || n < 0 || n > Number.MAX_SAFE_INTEGER) throw new TypeError('Not a number for a badge'); }
        return badge(n);
      });
    },
    clearAppBadge() { return promised(() => { S(this); return badge(0); }); },
  });
}
member(Navigator, { get globalPrivacyControl() { S(this); return hFull('privacy') === true; } });

// ---- what the browser keeps about the user: names and passwords; `passkeyKit` = for access keys (94-acces.js)

let passkeyKit = null;

if (!frame?.worker && S(win).api.secure()) {
  class Credential {
    constructor() { illegal(); }
    get id() { return CR(this).id; } get type() { return CR(this).kind; }
    static async isConditionalMediationAvailable() { return false; }
  }
  const CR = (o) => { const s = S(o); if (!s.kind) throw new TypeError('Illegal invocation'); return s; };
  const user = (C) => member(C, { get name() { return CR(this).name; }, get iconURL() { return CR(this).icon; } });
  const part = (d, k) => { if (d[k] === undefined || d[k] === null) throw new TypeError(`'${k}' is missing`); return usv(d[k]); };
  const picture = (d) => { if (d.iconURL === undefined) return ''; const u = docResolve(usv(d.iconURL), S(document)); if (u === null || !/^(?:https|data):/.test(u)) fail('SyntaxError', 'The address of the picture is not good'); return u; };
  /** The fields of a form say what they are in `autocomplete`. */
  const fromForm = (f) => {
    const s = S(f), o = {}, names = new Map(new FormData(f));
    for (const id of formControls(s)) {
      const c = S(wrap(id)), name = hAttr(id, 'name');
      if (!name || !names.has(name)) continue;
      const v = names.get(name);
      for (const t of hTokens(lower(hAttr(id, 'autocomplete') ?? ''))) { if (t === 'new-password' || t === 'current-password') o.password = t === 'new-password' || !o.fresh ? v : o.password, o.fresh ||= t === 'new-password'; else if (t === 'photo') o.iconURL = v; else if (t === 'name' || t === 'nickname') o.name = v; else if (t === 'username' || (t === 'email' && o.id === undefined)) o.id = v; }
      void c;
    }
    return o;
  };
  class PasswordCredential extends Credential {
    constructor(data) {
      if (arguments.length < 1) few(1, 0);
      const form = data !== null && typeof data === 'object' && branded(data) && S(data).local === 'form';
      if (!form && (typeof data !== 'object' || data === null)) throw new TypeError('Not what is kept about a user');
      const d = form ? fromForm(data) : data;
      return brand(oCreate((new.target ?? PasswordCredential).prototype), { kind: 'password', icon: picture(d), id: full(part(d, 'id')), name: d.name === undefined ? '' : usv(d.name), password: full(part(d, 'password')) });
    }
    get password() { return CR(this).password; }
  }
  const full = (t) => { if (t === '') throw new TypeError('It is empty'); return t; };
  class FederatedCredential extends Credential {
    constructor(data) {
      if (arguments.length < 1) few(1, 0);
      if (typeof data !== 'object' || data === null) throw new TypeError('Not what is kept about a user');
      const provider = hUrlParse(part(data, 'provider'), null)?.[ORIGIN];
      if (provider === undefined || provider === 'null') fail('SyntaxError', 'The provider is not a site');
      return brand(oCreate((new.target ?? FederatedCredential).prototype), { kind: 'federated', icon: picture(data), id: full(part(data, 'id')), name: data.name === undefined ? '' : usv(data.name), provider, protocol: data.protocol === undefined ? null : str(data.protocol) });
    }
    get provider() { return CR(this).provider; } get protocol() { return CR(this).protocol; }
  }
  for (const C of [PasswordCredential, FederatedCredential]) { idl(C); user(C); }
  idl(Credential);
  const here = () => { if (S(win).dead || !S(document).view) fail('InvalidStateError', 'The page is gone'); };
  const OTHERS = ['publicKey', 'otp', 'identity', 'digital'];
  /** What both `get` and `create` begin with; the signal may stop them. */
  const start = (options) => {
    here();
    const d = dict(options), { signal } = d;
    if (signal !== undefined && !(branded(signal) && S(signal).algorithms)) throw new TypeError('not an AbortSignal');
    if (d.mediation !== undefined) oneOf(d.mediation, ['silent', 'optional', 'conditional', 'required'], 'mediation');
    for (const k of ['federated', ...OTHERS]) if (d[k] !== undefined && (typeof d[k] !== 'object' || d[k] === null)) throw new TypeError(`'${k}' is not an object`);
    if (d.signal?.aborted) throw d.signal.reason;
    return d;
  };
  const ends = (signal, p) => (signal === undefined ? p : new Promise((ok, no) => { addAbort(S(signal), () => no(signal.reason)); rApply(then, p, [ok, (e) => addTimer(() => no(e), 0, false, [])]); }));
  const own = () => { const d = S(document); if (originOf(d).startsWith('null:')) fail('SecurityError', 'This page has no site of its own'); for (let w = win; S(w).frame; w = docState(S(w).frame).view) if (!sameOrigin(d, docState(S(w).frame))) fail('NotAllowedError', 'Not in a frame of another site'); };
  class CredentialsContainer {
    constructor() { illegal(); }
    get(options = undefined) {
      return promised(() => {
        S(this);
        const d = start(options);
        if (d.identity !== undefined && passkeyKit?.identity && !d.password && ['federated', ...OTHERS].every((k) => k === 'identity' || d[k] === undefined)) return passkeyKit.identity(d);
        return ends(d.signal, (async () => {
          const mine = !!d.password || d.federated !== undefined, others = OTHERS.filter((k) => d[k] !== undefined).length;
          if (others === 1 && !mine && d.publicKey !== undefined && passkeyKit?.get) return passkeyKit.get(d);
          if (others > 0 || !mine) fail('NotSupportedError', 'Nothing of this kind is kept here');
          own();
          const silent = d.mediation === 'silent';
          if (!silent && !userActive() && d.password && d.federated !== undefined) fail('NotAllowedError', 'Only after the user has pressed something');
          await turn();
          const r = d.password ? hFull('password', 'get', originText(S(document)), silent || !userActive() ? 'silent' : '', '', '') : null;
          return r === null || r === undefined ? null : new PasswordCredential({ id: r[0], password: r[1], name: r[2] });
        })());
      });
    }
    store(credential) {
      return promised(() => {
        S(this);
        if (arguments.length < 1) few(1, 0);
        if (!(credential instanceof Credential)) throw new TypeError('not a Credential');
        here();
        own();
        const s = CR(credential);
        if (s.kind === 'public-key' || s.kind === 'identity') fail('NotSupportedError', 'Access keys are not given to be kept');
        return (async () => { await turn(); if (s.kind === 'password') hFull('password', 'keep', originText(S(document)), s.id, s.password, s.name); })();
      });
    }
    create(options = undefined) {
      return promised(() => {
        S(this);
        const d = start(options), passwordOf = (x) => { if (typeof x !== 'object' || x === null) throw new TypeError('Not what is kept about a user'); return x; };
        if (d.password !== undefined) passwordOf(d.password);
        return ends(d.signal, (async () => {
          const kinds = ['password', 'federated', ...OTHERS].filter((k) => d[k] !== undefined);
          if (kinds.length === 1 && kinds[0] === 'publicKey' && passkeyKit?.create) return passkeyKit.create(d);
          if (kinds.length !== 1 || OTHERS.includes(kinds[0])) fail('NotSupportedError', 'Nothing of this kind can be made here');
          own();
          const c = kinds[0] === 'password' ? new PasswordCredential(d.password) : new FederatedCredential(d.federated);
          await turn();
          return c;
        })());
      });
    }
    preventSilentAccess() { return promised(() => { S(this); here(); hFull('password', 'ask', originText(S(document)), '', '', ''); passkeyKit?.quiet?.(); return turn(); }); }
  }
  idl(CredentialsContainer);
  const credentials = brand(oCreate(CredentialsContainer.prototype), {});
  member(Navigator, { get credentials() { S(this); return credentials; } });
  passkeyKit = { Credential, CR };
}
