// Frames of other sites: what they keep stays apart for every page around them (`storeKey`, 80-diverse.js), the browser may
// refuse them their cookies (`Pagina::third_party_cookies`), and they may ask for what is theirs as a site (Storage Access API,
// with its "beyond cookies" part). `d.hasAccess` = the document has its cookies back.

if (!frame?.worker) {
  const far = (d) => cookieSideOf(d) !== 0;
  const granted = (d) => !far(d) || d.hasAccess === true || hFull('thirdparty') !== false;
  const ready = (d) => { if (!alive_(d) || !S(d.view).api) { const E_ = (d.view && !S(d.view).dead ? S(d.view).api.window?.DOMException : null) ?? DOMException; throw new E_('The document is not shown', 'InvalidStateError'); } };
  const noSite = (d) => originOf(d).startsWith('null:');
  /** "Determine if a site has storage access" and the question to the user. */
  async function ask(d) {
    ready(d);
    if (!permits(d, 'storage-access')) fail('NotAllowedError', 'The page around does not let this frame ask');
    if (noSite(d) || !S(d.view).api.secure()) fail('NotAllowedError', 'This document has no site of its own, or did not come safely');
    if (d.sandbox && !d.sandbox.has('allow-storage-access-by-user-activation')) fail('NotAllowedError', 'A sandboxed frame may not ask');
    await turn();
    if (!S(d.view).frame) return;
    // (Around it there may be another site, or not: a page in itself needs no question.)
    if (sameSiteOrigins(originOf(d), originOf(topDocument(d)))) { d.hasAccess = true; return; }
    let state = hFull('permission', originText(d), 'storage-access');
    // (Who has been let in as a provider of accounts does not ask again.)
    if (state === 'prompt' && permits(d, 'identity-credentials-get') && S(win).api.accountTie?.(originText(topDocument(d)), originText(d))) { d.hasAccess = true; return; }
    if (state === 'prompt') {
      if (!userActive()) fail('NotAllowedError', 'Only after the user has pressed something');
      state = await askPermission('storage-access');
    }
    if (state !== 'granted') { usedUp(); fail('NotAllowedError', 'Not allowed'); }
    if (alive_(d)) d.hasAccess = true;
  }
  const KINDS = ['BroadcastChannel', 'SharedWorker', 'all', 'caches', 'cookies', 'createObjectURL', 'estimate', 'getDirectory', 'indexedDB', 'localStorage', 'locks', 'revokeObjectURL', 'sessionStorage'];
  /** What a site keeps when it is itself the page, given to its frame elsewhere. */
  class StorageAccessHandle {
    constructor() { illegal(); }
    get sessionStorage() { return given(this, 'sessionStorage', (s) => (s.session ??= newStorage('session', originOf(S(document))))); }
    get localStorage() { return given(this, 'localStorage', (s) => (s.local ??= newStorage('local', originOf(S(document))))); }
    get indexedDB() { return given(this, 'indexedDB', (s) => (s.base ??= (void win.indexedDB, brand(oCreate(win.IDBFactory.prototype), { key: originOf(S(document)) })))); }
    get locks() { return given(this, 'locks', (s) => (s.locks ??= brand(oCreate(LockManager.prototype), { key: originOf(S(document)) }))); }
    get caches() { return given(this, 'caches', (s) => (s.caches ??= brand(oCreate(CacheStorage.prototype), { key: originOf(S(document)) }))); }
    async getDirectory() { given(this, 'getDirectory', () => null); fail('NotSupportedError', 'There are no files kept for sites here'); }
    async estimate() { return given(this, 'estimate', () => keptHere(originOf(S(document)))); }
    createObjectURL(obj) { if (arguments.length < 1) few(1, 0); return given(this, 'createObjectURL', () => { const u = win.URL.createObjectURL(obj); X.blobParts?.set(u.split('#')[0], ownSite()); return u; }); }
    revokeObjectURL(url) { if (arguments.length < 1) few(1, 0); const u = str(url); given(this, 'revokeObjectURL', () => { if (X.blobParts?.get(u) === ownSite()) { X.blobParts.set(u, partHere()); win.URL.revokeObjectURL(u); } }); }
    BroadcastChannel(name) { if (arguments.length < 1) few(1, 0); return given(this, 'BroadcastChannel', () => { const c = new BroadcastChannel(name); S(c).part = ownSite(); return c; }); }
    SharedWorker(scriptURL, options = undefined) { if (arguments.length < 1) few(1, 0); return given(this, 'SharedWorker', () => { if (options !== null && typeof options === 'object' && options.sameSiteCookies !== undefined && oneOf(options.sameSiteCookies, ['all', 'none'], 'sameSiteCookies') === 'all') fail('SecurityError', 'In a frame of another site a worker gets no such cookies'); S(win).asOwn = true; try { return new SharedWorker(scriptURL, options); } finally { S(win).asOwn = false; } }); }
  }
  const given = (h, kind, f) => { const s = S(h); if (!s.kinds) throw new TypeError('Illegal invocation'); if (!s.kinds.has('all') && !s.kinds.has(kind)) fail('InvalidStateError', `'${kind}' was not asked for`); return f(s); };
  idl(StorageAccessHandle);
  member(Document, {
    hasStorageAccess() { return promised(async () => { const d = D(this); ready(d); const ok = !noSite(d) && S(d.view).api.secure() && (!S(d.view).frame || granted(d)); await turn(); return ok; }); },
    hasUnpartitionedCookieAccess() { return this.hasStorageAccess(); },
    requestStorageAccess(types = undefined) {
      return promised(async () => {
        const d = D(this), o = dict(types), kinds = new Set(types === undefined ? [] : KINDS.filter((k) => o[k]));
        ready(d);
        if (types !== undefined && kinds.size === 0) fail('InvalidStateError', 'Nothing is asked for');
        const had = d.hasAccess;
        await ask(d);
        if (types === undefined) return undefined;
        if (kinds.has('all') || kinds.has('createObjectURL')) S(win).ownBlobs = true;
        if (!kinds.has('all') && !kinds.has('cookies')) d.hasAccess = had;
        return brand(oCreate(StorageAccessHandle.prototype), { kinds });
      });
    },
  });
}
