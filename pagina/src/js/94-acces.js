// Access keys instead of passwords ("passkeys": Web Authentication, level 3). The site gets a public key when the user makes an account;
// later it sends a question, and only who has the private key can sign the answer. The keys are kept by the page engine
// (`Pagina::passkeys`, `ask_passkey`, `keep_passkey`); without it, pages do not see any of this. Here: the rules of the
// page's side ("client") and of the thing that holds the keys ("authenticator"). `X.authenticators` = only for tests.

if (passkeyKit !== null && hFull('passkeys') === true) {
  const { Credential, CR } = passkeyKit, ES256 = -7, WAIT = 300000;
  const url64 = (b) => (b instanceof Uint8Array ? b : new Uint8Array(b)).toBase64({ alphabet: 'base64url', omitPadding: true });
  /** null = it is not well written. */
  const from64 = (t) => { if (!/^[A-Za-z0-9_-]*$/.test(t)) return null; try { return Uint8Array.fromBase64(t, { alphabet: 'base64url' }); } catch { return null; } };
  const whole = (b) => b.slice().buffer, sum = (...l) => new Uint8Array(hHash(256, whole(concat(l)))), random = (n) => new Uint8Array(hRandom(n)), equal = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
  const hmac = (key, data) => new Uint8Array(hCrypto('hmac', 256, whole(key), whole(data)));

  // ---- what pages give (the members of each dictionary in the order of their names, as Web IDL reads them)

  const must = (d, k) => { if (d[k] === undefined) throw new TypeError(`'${k}' is missing`); return d[k]; };
  const bytesArg = (v) => { const b = v !== null && typeof v === 'object' ? (ArrayBuffer.isView(v) ? v.buffer : v) : null; if (Object.prototype.toString.call(b) !== '[object ArrayBuffer]') throw new TypeError('not an ArrayBuffer or a view of one'); return new Uint8Array(bytesOf(v)); };
  const named = (d) => ({ id: d.id === undefined ? undefined : usv(d.id), name: str(must(d, 'name')) });
  const described = (v) => { const d = dict(v); return { id: bytesArg(must(d, 'id')), transports: d.transports === undefined ? [] : seqArg(d.transports, str), type: str(must(d, 'type')) }; };
  const ENC = (bad) => (t) => { const b = from64(str(t)); if (b === null) bad(); return b; };
  /** The two halves of a question for `prf`. */
  const halves = (v, read) => { const d = dict(v); return { first: read(must(d, 'first')), second: d.second === undefined ? undefined : read(d.second) }; };
  function extensionsArg(v, read = bytesArg) {
    const d = dict(v), o = {}, flag = (k) => { if (d[k] !== undefined) o[k] = !!d[k]; };
    if (d.appid !== undefined) o.appid = str(d.appid);
    if (d.appidExclude !== undefined) o.appidExclude = str(d.appidExclude);
    flag('credProps');
    if (d.credBlob !== undefined) o.credBlob = read(d.credBlob);
    if (d.credentialProtectionPolicy !== undefined) o.credentialProtectionPolicy = str(d.credentialProtectionPolicy);
    flag('enforceCredentialProtectionPolicy'); flag('getCredBlob'); flag('hmacCreateSecret');
    if (d.largeBlob !== undefined) { const l = dict(d.largeBlob); o.largeBlob = { ...(l.read === undefined ? {} : { read: !!l.read }), ...(l.support === undefined ? {} : { support: str(l.support) }), ...(l.write === undefined ? {} : { write: read(l.write) }) }; }
    flag('minPinLength');
    if (d.remoteDesktopClientOverride !== undefined) { const r = dict(d.remoteDesktopClientOverride); o.remote = { origin: str(must(r, 'origin')), same: !!must(r, 'sameOriginWithAncestors') }; }
    if (d.payment !== undefined) o.payment = { isPayment: !!dict(d.payment).isPayment };
    if (d.prf !== undefined) {
      const p = dict(d.prf);
      o.prf = {};
      if (p.eval !== undefined) o.prf.eval = halves(p.eval, read);
      if (p.evalByCredential !== undefined) { o.prf.evalByCredential = {}; for (const k of Object.keys(dict(p.evalByCredential))) o.prf.evalByCredential[k] = halves(p.evalByCredential[k], read); }
    }
    return o;
  }
  const timeArg = (v) => (v === undefined ? undefined : v >>> 0);
  function creationArg(v) {
    const d = dict(v), out = { attestation: d.attestation === undefined ? 'none' : str(d.attestation) }, sel = dict(d.authenticatorSelection);
    out.selection = { attachment: sel.authenticatorAttachment === undefined ? undefined : str(sel.authenticatorAttachment), must: !!sel.requireResidentKey, resident: sel.residentKey === undefined ? undefined : str(sel.residentKey), verify: sel.userVerification === undefined ? 'preferred' : str(sel.userVerification) };
    out.challenge = bytesArg(must(d, 'challenge'));
    out.exclude = d.excludeCredentials === undefined ? [] : seqArg(d.excludeCredentials, described);
    out.extensions = extensionsArg(d.extensions);
    if (d.hints !== undefined) seqArg(d.hints, str);
    out.params = seqArg(must(d, 'pubKeyCredParams'), (x) => { const p = dict(x); return { alg: must(p, 'alg') | 0, type: str(must(p, 'type')) }; });
    out.rp = named(dict(must(d, 'rp')));
    out.timeout = timeArg(d.timeout);
    const u = dict(must(d, 'user')), displayName = str(must(u, 'displayName'));
    out.user = { displayName, id: bytesArg(must(u, 'id')), name: str(must(u, 'name')) };
    return out;
  }
  function requestArg(v) {
    const d = dict(v), out = { allow: d.allowCredentials === undefined ? [] : seqArg(d.allowCredentials, described), challenge: bytesArg(must(d, 'challenge')), extensions: extensionsArg(d.extensions) };
    if (d.hints !== undefined) seqArg(d.hints, str);
    out.rpId = d.rpId === undefined ? undefined : usv(d.rpId);
    out.timeout = timeArg(d.timeout);
    out.verify = d.userVerification === undefined ? 'preferred' : str(d.userVerification);
    return out;
  }

  // ---- whose page asks

  /** The name under which the site keeps the key: its own, or a longer part of it that one owner can have. */
  function siteFor(id) {
    const p = hUrlParse(originOf(S(document)), null), host = p?.[HOSTNAME] ?? '';
    if (host === '' || /^[\d.]+$|^\[/.test(host)) fail('SecurityError', 'This page has no site name');
    if (id === undefined || id === host) return host;
    const good = hUrlParse(`http://${id}/`, null)?.[HOST] === id && !id.includes(':');
    if (!good || !host.endsWith(`.${id}`) || hSite(`x.${id}`) === `x.${id}`) fail('SecurityError', `'${id}' is not a part of this site's name`);
    return id;
  }
  /** Is the page in a frame of another site? Then only with the leave of those around it. */
  function farAway() { const d = S(document); for (let w = win; S(w).frame; w = docState(S(w).frame).view) if (!sameOrigin(d, docState(S(w).frame))) return true; return false; }
  function mayAskKeys(feature) {
    const d = S(document), far = farAway();
    if (originOf(d).startsWith('null:')) fail('NotAllowedError', 'This page has no site of its own');
    if (!permits(d, feature)) fail('NotAllowedError', 'This page may not ask for access keys');
    return far;
  }
  const clientData = (type, challenge, far) => utf8(`{"type":"${type}","challenge":"${url64(challenge)}","origin":${JSON.stringify(originText(S(document)))},"crossOrigin":${far}${far ? `,"topOrigin":${JSON.stringify(originText(topDocument(S(document))))}` : ''}}`);

  // ---- the thing that holds the keys. { internal, resident, verifies, verified, present, u2f, old (its first form), has: the extensions, keys }

  /** CBOR (RFC 8949), of what is needed here: whole numbers, bytes, text, true and false, maps ([key, value] …, already in order). */
  function cbor(v) {
    const head = (kind, n) => (n < 24 ? Uint8Array.of(kind << 5 | n) : n < 256 ? Uint8Array.of(kind << 5 | 24, n) : n < 65536 ? Uint8Array.of(kind << 5 | 25, n >> 8, n & 255) : Uint8Array.of(kind << 5 | 26, n >>> 24, n >> 16 & 255, n >> 8 & 255, n & 255));
    if (typeof v === 'boolean') return Uint8Array.of(v ? 0xf5 : 0xf4);
    if (typeof v === 'number') return v < 0 ? head(1, -1 - v) : head(0, v);
    if (typeof v === 'string') { const b = utf8(v); return concat([head(3, b.length), b]); }
    if (v instanceof Uint8Array) return concat([head(2, v.length), v]);
    return concat([head(5, v.length), ...v.flatMap(([k, x]) => [cbor(k), cbor(x)])]);
  }
  /** The two numbers of a signature, in the form that sites expect (DER). */
  function der(raw) {
    const one = (b) => { let i = 0; while (i < b.length - 1 && b[i] === 0) i++; const n = b.slice(i); return n[0] > 127 ? concat([Uint8Array.of(2, n.length + 1, 0), n]) : concat([Uint8Array.of(2, n.length), n]); };
    const l = concat([one(raw.slice(0, 32)), one(raw.slice(32))]);
    return concat([Uint8Array.of(0x30, l.length), l]);
  }
  const SPKI = Uint8Array.of(0x30, 0x59, 0x30, 0x13, 6, 7, 42, 134, 72, 206, 61, 2, 1, 6, 8, 42, 134, 72, 206, 61, 3, 1, 7, 3, 0x42, 0);
  const publicOf = (key) => new Uint8Array(hCrypto('ecPublic', 256, whole(key)));
  /** "Authenticator data". `made` = the new key; `more` = what its extensions say, pairs. */
  function authData(site, k, verified, made, more) {
    const flags = 1 | (verified ? 4 : 0) | (made ? 0x40 : 0) | (more.length ? 0x80 : 0), n = k.count;
    const parts = [sum(utf8(site)), Uint8Array.of(flags, n >>> 24, n >> 16 & 255, n >> 8 & 255, n & 255)];
    if (made) { const q = publicOf(k.key); parts.push(new Uint8Array(16), Uint8Array.of(k.id.length >> 8, k.id.length & 255), k.id, cbor([[1, 2], [3, ES256], [-1, 1], [-2, q.slice(1, 33)], [-3, q.slice(33)]])); }
    if (more.length) parts.push(cbor(more.sort((a, b) => a[0].length - b[0].length || (a[0] < b[0] ? -1 : 1))));
    return concat(parts);
  }
  /** What `prf` gives for a question: always the same for a key, and unlike anything else. */
  const secretFor = (k, q) => { const one = (x) => whole(hmac(k.secret, sum(utf8('WebAuthn PRF'), Uint8Array.of(0), x))), out = { first: one(q.first) }; if (q.second !== undefined) out.second = one(q.second); return out; };

  const asText = (k) => JSON.stringify({ ...k, id: url64(k.id), user: { ...k.user, id: url64(k.user.id) }, key: url64(k.key), secret: url64(k.secret), blob: url64(k.blob), large: k.large ? url64(k.large) : null });
  const asKey = (t) => { const k = JSON.parse(t); return { ...k, id: from64(k.id), user: { ...k.user, id: from64(k.user.id) }, key: from64(k.key), secret: from64(k.secret), blob: from64(k.blob), large: k.large === null ? null : from64(k.large) }; };
  /** The browser's own: the page engine keeps its keys and asks the user. */
  const mine = {
    internal: true, transport: 'internal', resident: true, verifies: true, verified: true, present: true, has: new Set(['prf', 'credBlob', 'largeBlob']),
    get keys() { return (hFull('passkeyList') ?? []).flatMap((t) => { try { return [asKey(t)]; } catch { return []; } }); },
    keep(k) { hFull('passkeyKeep', url64(k.id), asText(k)); },
    drop(k) { hFull('passkeyKeep', url64(k.id), null); },
    /** Which of these? null = the user does not want; else [which, has he shown that it is him]. */
    ask: (make, site, names) => hFull('passkeyAsk', make, site, ...names),
  };
  const holders = () => (X.authenticators?.size ? [...X.authenticators.values()] : [mine]);
  const holdable = (a, attachment) => attachment === undefined || (attachment !== 'platform' && attachment !== 'cross-platform') || (attachment === 'platform') === a.internal;

  /** Waits for nobody: the user did not answer, or there is nothing to answer with. */
  const nobody = (timeout) => new Promise((go, no) => { addTimer(() => no(new DOMException('The time is over, or the user does not want it', 'NotAllowedError')), Math.min(timeout ?? WAIT, WAIT), false, []); });
  /** (A key that the user holds in his hand says at once that it cannot.) */
  const answered = () => holders().some((a) => a !== mine && a.present);
  const soon = () => new Promise((go) => { addTimer(go, 0, false, []); });

  async function make(o, signal, conditional, far) {
    const site = siteFor(o.rp.id), { extensions: x, selection: sel } = o;
    const algs = o.params.length === 0 ? [ES256] : o.params.filter((p) => p.type === 'public-key').map((p) => p.alg);
    if (x.remote) fail('NotAllowedError', 'Only for programs that show another computer');
    if (algs.length === 0) fail('NotSupportedError', 'No kind of key that we know');
    if (x.appid !== undefined || x.prf?.evalByCredential || x.largeBlob?.read !== undefined || x.largeBlob?.write !== undefined || x.getCredBlob) fail('NotSupportedError', 'This is only for the use of a key');
    const client = clientData('webauthn.create', o.challenge, far), resident = sel.resident === 'required' || sel.resident === 'preferred' || sel.resident === 'discouraged' ? sel.resident : sel.must ? 'required' : 'discouraged';
    await soon();
    if (signal?.aborted) throw signal.reason;
    for (const a of holders()) {
      if (!a.present || !holdable(a, sel.attachment) || (resident === 'required' && !a.resident) || (sel.verify === 'required' && !(a.verifies && a.verified)) || !algs.includes(ES256) || (x.largeBlob?.support === 'required' && !a.has.has('largeBlob')) || (a.ask && conditional)) continue;
      const there = a.keys.some((k) => k.site === site && o.exclude.some((e) => e.type === 'public-key' && equal(e.id, k.id)));
      let verified = a.verifies && a.verified && sel.verify !== 'discouraged';
      if (a.ask) {
        const r = a.ask(true, site, [o.user.name, o.user.displayName]);
        if (r === null || (sel.verify === 'required' && !r[1])) return nobody(0);
        verified = r[1];
      }
      if (there) fail('InvalidStateError', 'There is a key for this account already');
      const keeps = resident !== 'discouraged' && a.resident, key = new Uint8Array(hCrypto('ecNew', 256));
      const k = { id: random(32), site, user: { id: o.user.id, name: o.user.name, displayName: o.user.displayName }, resident: keeps || !!a.ask, key, count: a.ask ? 0 : 1, secret: random(32), blob: x.credBlob && x.credBlob.length <= 32 && a.has.has('credBlob') ? x.credBlob : new Uint8Array(0), large: null };
      const more = [], said = {};
      if (x.credProps) said.credProps = a.old && a.resident && !keeps ? {} : { rk: k.resident };
      if (x.credBlob !== undefined) { said.credBlob = x.credBlob.length <= 32 && a.has.has('credBlob'); if (a.has.has('credBlob')) more.push(['credBlob', said.credBlob]); }
      if (x.minPinLength && a.has.has('minPinLength')) more.push(['minPinLength', 4]);
      if (x.hmacCreateSecret && a.has.has('prf')) { said.hmacCreateSecret = true; more.push(['hmac-secret', true]); }
      if (x.prf !== undefined) { const on = a.has.has('prf'); said.prf = { enabled: on }; if (on && x.prf.eval) said.prf.results = secretFor(k, x.prf.eval); if (on && !x.hmacCreateSecret) more.push(['hmac-secret', true]); }
      if (x.largeBlob !== undefined) said.largeBlob = { supported: a.has.has('largeBlob') };
      a.keep(k);
      const data = authData(site, k, verified, true, more);
      return credential(k, a, said, brand(oCreate(AuthenticatorAttestationResponse.prototype), { client, data, object: cbor([['fmt', 'none'], ['attStmt', []], ['authData', data]]), key: concat([SPKI, publicOf(key)]), ways: a.transport ? [a.transport] : [] }));
    }
    return nobody(conditional ? WAIT : answered() ? 0 : o.timeout);
  }
  async function use(o, signal, mediation, immediate, far) {
    const site = siteFor(o.rpId), { extensions: x } = o, by = x.prf?.evalByCredential;
    if (x.credProps || x.largeBlob?.support !== undefined || (x.largeBlob?.read && x.largeBlob?.write) || (x.largeBlob?.write && o.allow.length !== 1) || (by && Object.keys(by).length && o.allow.length === 0)) fail('NotSupportedError', 'This does not go with the use of a key');
    if (x.remote) fail('NotAllowedError', 'Only for programs that show another computer');
    if (x.payment?.isPayment) fail('NotAllowedError', 'Payments are only for new keys');
    if (by) for (const k of Object.keys(by)) { const id = from64(k); if (id === null || id.length === 0 || !o.allow.some((c) => equal(c.id, id))) fail('SyntaxError', `'${k}' is not one of the keys`); }
    const client = clientData('webauthn.get', o.challenge, far), allow = o.allow.filter((c) => c.type === 'public-key');
    await soon();
    if (signal?.aborted) throw signal.reason;
    // (It waits until the user takes a key from the list under a field: there is no such list here yet.)
    if (mediation === 'conditional') return new Promise(() => {});
    for (const a of o.allow.length && !allow.length ? [] : holders()) {
      if (!a.present || (o.verify === 'required' && !(a.verifies && a.verified))) continue;
      const list = a.keys.filter((k) => k.site === site && (allow.length ? allow.some((c) => equal(c.id, k.id)) : k.resident)).reverse();
      if (list.length === 0) continue;
      let k = list[0], verified = a.verifies && a.verified && o.verify !== 'discouraged';
      if (a.ask) {
        const r = a.ask(false, site, list.flatMap((z) => [z.user.name, z.user.displayName]));
        if (r === null || !list[r[0]] || (o.verify === 'required' && !r[1])) return nobody(0);
        k = list[r[0]]; verified = r[1];
      }
      const said = {}, more = [], ask = by?.[url64(k.id)] ?? x.prf?.eval;
      if (x.appid !== undefined) said.appid = false;
      if (x.getCredBlob && a.has.has('credBlob')) { said.getCredBlob = whole(k.blob); more.push(['credBlob', k.blob]); }
      if (x.prf !== undefined) said.prf = ask && a.has.has('prf') ? { results: secretFor(k, ask) } : {};
      if (x.largeBlob !== undefined) {
        said.largeBlob = {};
        if (x.largeBlob.read && a.has.has('largeBlob') && k.large) said.largeBlob.blob = whole(k.large);
        if (x.largeBlob.write !== undefined) { const on = a.has.has('largeBlob') && k.resident && x.largeBlob.write.length <= 4096; if (on) k.large = x.largeBlob.write; said.largeBlob.written = on; }
      }
      k.count++;
      a.keep(k);
      const data = authData(site, k, verified, false, more), mark = hCrypto('ecdsa', 256, 256, whole(k.key), whole(concat([data, sum(client)])));
      if (mark === null) fail('UnknownError', 'The key cannot be used');
      return credential(k, a, said, brand(oCreate(AuthenticatorAssertionResponse.prototype), { client, data, mark: der(new Uint8Array(mark)), user: k.resident ? k.user.id : null }));
    }
    // (The site may not find out, without the user, whether he has a key here: he is told, and says when it is over.)
    if (holders()[0] === mine && !immediate) mine.ask(false, site, []);
    return nobody(immediate || answered() ? 0 : o.timeout);
  }

  // ---- what pages get

  const credential = (k, a, said, response) => brand(oCreate(PublicKeyCredential.prototype), { kind: 'public-key', id: url64(k.id), raw: whole(k.id), attachment: a.internal ? 'platform' : 'cross-platform', said, response });
  const PK = (o) => { const s = CR(o); if (s.kind !== 'public-key') throw new TypeError('Illegal invocation'); return s; };
  const ownBytes = (s, k) => ((s.shown ??= {})[k] ??= whole(s[k]));
  const forJson = (v) => (Object.prototype.toString.call(v) === '[object ArrayBuffer]' ? url64(v) : v !== null && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, forJson(x)])) : v);
  class AuthenticatorResponse { constructor() { illegal(); } get clientDataJSON() { return ownBytes(S(this), 'client'); } }
  class AuthenticatorAttestationResponse extends AuthenticatorResponse {
    constructor() { illegal(); }
    get attestationObject() { return ownBytes(S(this), 'object'); }
    getTransports() { return S(this).ways.slice(); }
    getAuthenticatorData() { return whole(S(this).data); }
    getPublicKey() { return whole(S(this).key); }
    getPublicKeyAlgorithm() { S(this); return ES256; }
  }
  class AuthenticatorAssertionResponse extends AuthenticatorResponse {
    constructor() { illegal(); }
    get authenticatorData() { return ownBytes(S(this), 'data'); }
    get signature() { return ownBytes(S(this), 'mark'); }
    get userHandle() { const s = S(this); return s.user === null ? null : ownBytes(s, 'user'); }
  }
  const told = (rp) => { const d = dict(rp), site = usv(must(d, 'rpId')); return [d, site]; };
  const idArg = (t) => { const b = from64(str(t)); if (b === null) throw new TypeError('not written in base64url'); return b; };
  const parsed = (v) => ENC(() => fail('EncodingError', 'not written in base64url'))(v);
  /** The options as a server writes them (JSON) → as `create` and `get` want them. */
  const list = (l) => seqArg(l, (x) => { const c = dict(x), out = { type: str(must(c, 'type')), id: whole(parsed(must(c, 'id'))) }; if (c.transports !== undefined) out.transports = seqArg(c.transports, str); return out; });
  function common(d, out) {
    if (d.timeout !== undefined) out.timeout = d.timeout >>> 0;
    out.hints = d.hints === undefined ? [] : seqArg(d.hints, str);
    if (d.extensions !== undefined) { const buffers = (v) => (v instanceof Uint8Array ? whole(v) : v !== null && typeof v === 'object' ? Object.fromEntries(Object.entries(v).filter(([, x]) => x !== undefined).map(([k, x]) => [k, buffers(x)])) : v); out.extensions = buffers(extensionsArg(d.extensions, parsed)); }
    return out;
  }
  class PublicKeyCredential extends Credential {
    constructor() { illegal(); }
    get rawId() { return PK(this).raw; }
    get response() { return PK(this).response; }
    get authenticatorAttachment() { return PK(this).attachment; }
    getClientExtensionResults() { const copy = (v) => (v !== null && typeof v === 'object' && Object.prototype.toString.call(v) !== '[object ArrayBuffer]' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, copy(x)])) : v); return copy(PK(this).said); }
    toJSON() {
      const s = PK(this), r = S(s.response), response = r.object
        ? { attestationObject: url64(r.object), authenticatorData: url64(r.data), clientDataJSON: url64(r.client), publicKey: url64(r.key), publicKeyAlgorithm: ES256, transports: r.ways.slice() }
        : { authenticatorData: url64(r.data), clientDataJSON: url64(r.client), signature: url64(r.mark), ...(r.user === null ? {} : { userHandle: url64(r.user) }) };
      return { id: s.id, rawId: s.id, response, authenticatorAttachment: s.attachment, clientExtensionResults: forJson(s.said), type: 'public-key' };
    }
    static getClientCapabilities() {
      return promised(async () => {
        const test = holders()[0] !== mine, uv = holders().some((a) => a.internal && a.verifies);
        const o = { conditionalCreate: test, conditionalGet: test, hybridTransport: false, immediateGet: true, passkeyPlatformAuthenticator: uv, relatedOrigins: false, signalAllAcceptedCredentials: true, signalCurrentUserDetails: true, signalUnknownCredential: true, userVerifyingPlatformAuthenticator: uv };
        for (const k of ['appid', 'credBlob', 'credProps', 'getCredBlob', 'hmacCreateSecret', 'largeBlob', 'minPinLength', 'prf']) o[`extension:${k}`] = true;
        return Object.fromEntries(Object.entries(o).sort(([a], [b]) => (a < b ? -1 : 1)));
      });
    }
    // (With our own keys there is no list under the fields yet: pages that hear "no" show their button.)
    static isConditionalMediationAvailable() { return promised(async () => holders().some((a) => a !== mine && a.internal && a.resident && a.verifies)); }
    static isUserVerifyingPlatformAuthenticatorAvailable() { return promised(async () => holders().some((a) => a.internal && a.verifies)); }
    static parseCreationOptionsFromJSON(options) {
      if (arguments.length < 1) few(1, 0);
      const d = dict(options), u = dict(must(d, 'user')), rp = dict(must(d, 'rp')), out = { rp: { ...(rp.id === undefined ? {} : { id: usv(rp.id) }), name: str(must(rp, 'name')) } };
      out.user = { id: whole(parsed(must(u, 'id'))), name: str(must(u, 'name')), displayName: str(must(u, 'displayName')) };
      out.challenge = whole(parsed(must(d, 'challenge')));
      out.pubKeyCredParams = seqArg(must(d, 'pubKeyCredParams'), (x) => { const p = dict(x); return { type: str(must(p, 'type')), alg: must(p, 'alg') | 0 }; });
      if (d.excludeCredentials !== undefined) out.excludeCredentials = list(d.excludeCredentials);
      if (d.authenticatorSelection !== undefined) out.authenticatorSelection = { ...dict(d.authenticatorSelection) };
      out.attestation = d.attestation === undefined ? 'none' : str(d.attestation);
      return common(d, out);
    }
    static parseRequestOptionsFromJSON(options) {
      if (arguments.length < 1) few(1, 0);
      const d = dict(options), out = { challenge: whole(parsed(must(d, 'challenge'))) };
      if (d.rpId !== undefined) out.rpId = usv(d.rpId);
      if (d.allowCredentials !== undefined) out.allowCredentials = list(d.allowCredentials);
      out.userVerification = d.userVerification === undefined ? 'preferred' : str(d.userVerification);
      return common(d, out);
    }
    // The site says what has changed on its side, so that old keys are not offered any more.
    static signalUnknownCredential(options) { const n = arguments.length; return promised(async () => { if (n < 1) few(1, 0); const [d, site] = told(options), id = idArg(must(d, 'credentialId')); siteFor(site); for (const a of holders()) for (const k of a.keys) if (k.site === site && equal(k.id, id)) a.drop(k); }); }
    static signalAllAcceptedCredentials(options) {
      const n = arguments.length;
      return promised(async () => {
        if (n < 1) few(1, 0);
        const [d, site] = told(options), all = seqArg(must(d, 'allAcceptedCredentialIds'), idArg), user = idArg(must(d, 'userId'));
        siteFor(site);
        for (const a of holders()) for (const k of a.keys) if (k.site === site && k.resident && equal(k.user.id, user) && !all.some((id) => equal(id, k.id))) a.drop(k);
      });
    }
    static signalCurrentUserDetails(options) {
      const n = arguments.length;
      return promised(async () => {
        if (n < 1) few(1, 0);
        const [d, site] = told(options), displayName = str(must(d, 'displayName')), name = str(must(d, 'name')), user = idArg(must(d, 'userId'));
        siteFor(site);
        for (const a of holders()) for (const k of a.keys) if (k.site === site && k.resident && equal(k.user.id, user)) { k.user = { ...k.user, name, displayName }; a.keep(k); }
      });
    }
  }
  for (const C of [AuthenticatorResponse, AuthenticatorAttestationResponse, AuthenticatorAssertionResponse, PublicKeyCredential]) idl(C);

  // ---- `navigator.credentials` calls these

  passkeyKit.create = (d) => {
    const o = creationArg(d.publicKey), far = mayAskKeys('publickey-credentials-create');
    if (far) { if (!activeIn(win)) fail('NotAllowedError', 'In a frame of another site, only after the user has pressed something'); usedUp(); }
    if (o.user.id.length > 64) throw new TypeError('The id of the user is too long');
    return make(o, d.signal, d.mediation === 'conditional', far);
  };
  passkeyKit.get = (d) => {
    const o = requestArg(d.publicKey), far = mayAskKeys('publickey-credentials-get'), immediate = d.uiMode !== undefined && str(d.uiMode) === 'immediate';
    if (immediate && d.mediation === 'conditional') fail('NotSupportedError', 'Either at once, or when the user wants');
    if (immediate) { if (o.allow.length || !userActive()) fail('NotAllowedError', 'Only for the keys that are here, after the user has pressed something'); usedUp(); }
    return use(o, d.signal, d.mediation, immediate, far);
  };

  // ---- only for our test runner (WebAuthn 12, "User Agent Automation"): things that hold keys, made by a test

  if (!X.testKeys) {
    let last = 0;
    const at = (id) => X.authenticators?.get(id) ?? fail('NotFoundError', 'There is no such authenticator');
    X.testKeys = {
      add(o) {
        const id = `a${++last}`, kept = [], u2f = o.protocol === 'ctap1/u2f';
        (X.authenticators ??= new Map()).set(id, { id, internal: o.transport === 'internal', transport: o.transport, resident: !!o.hasResidentKey && !u2f, verifies: !!o.hasUserVerification && !u2f, verified: !!o.isUserVerified, present: o.isUserConsenting !== false, old: o.protocol === 'ctap2', has: new Set(o.extensions ?? []), keys: kept, keep(k) { if (!kept.includes(k)) kept.push(k); }, drop(k) { const i = kept.indexOf(k); if (i >= 0) kept.splice(i, 1); } });
        return id;
      },
      /** (The private key comes as PKCS #8: for this curve its number stands after a fixed beginning.) */
      put(id, c) {
        const raw = from64(c.privateKey.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')), b = (t) => from64((t ?? '').replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')) ?? new Uint8Array(0);
        at(id).keep({ id: b(c.credentialId), site: c.rpId, user: { id: b(c.userHandle), name: c.userName ?? '', displayName: c.userDisplayName ?? '' }, resident: !!c.isResidentCredential, key: raw.slice(36, 68), count: c.signCount, secret: random(32), blob: new Uint8Array(0), large: c.largeBlob ? b(c.largeBlob) : null });
      },
      remove(id) { at(id); X.authenticators.delete(id); },
      list: (id) => at(id).keys.map((k) => ({ credentialId: url64(k.id), isResidentCredential: k.resident, rpId: k.site, userHandle: url64(k.user.id), userName: k.user.name, userDisplayName: k.user.displayName, signCount: k.count, privateKey: '', largeBlob: k.large ? url64(k.large) : undefined })),
      drop(id, key) { const a = at(id), k = a.keys.find((x) => url64(x.id) === key); if (k) a.drop(k); },
      clear(id) { at(id).keys.length = 0; },
      verified(id, on) { at(id).verified = on; },
    };
  }
}
