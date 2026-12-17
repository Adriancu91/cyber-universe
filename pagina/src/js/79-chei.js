// crypto.subtle (Web Cryptography Level 2): keys, encryption, signatures. The numbers are worked out in src/cripto;
// here are the rules: the algorithms by name, the forms of the keys (raw, DER, JWK), who may use a key for what.

if (win.isSecureContext) lazy('CryptoKey SubtleCrypto', () => {

const no = (m) => fail('NotSupportedError', m), badData = (m = 'The key is not well formed') => fail('DataError', m), wrong = (m) => fail('InvalidAccessError', m), broken = (m = 'It cannot be done') => fail('OperationError', m), badUse = () => fail('SyntaxError', 'These usages do not fit the key');
const USES = ['encrypt', 'decrypt', 'sign', 'verify', 'deriveKey', 'deriveBits', 'wrapKey', 'unwrapKey', 'encapsulateKey', 'encapsulateBits', 'decapsulateKey', 'decapsulateBits'];
const within = (max, min = 0) => (v) => { const n = Math.trunc(+v); if (!Number.isFinite(n) || n < min || n > max) throw new TypeError('The number is out of range'); return n + 0; };
const octet = within(255), short = within(65535), long = within(4294967295);
/** Is it a BufferSource? */
const source = (v) => {
  const b = v !== null && typeof v === 'object' ? (ArrayBuffer.isView(v) ? v.buffer : v) : null;
  if (Object.prototype.toString.call(b) !== '[object ArrayBuffer]') throw new TypeError('not an ArrayBuffer or a view of one');
};
/** A copy of the bytes of a BufferSource. */
const buf = (v) => { source(v); return bytesOf(v); };
const bigInteger = (v) => { if (!ArrayBuffer.isView(v) || v[Symbol.toStringTag] !== 'Uint8Array') throw new TypeError('not a Uint8Array'); return buf(v); };
const keyArg = (v) => { if (!branded(v) || !S(v).cryptoKey) throw new TypeError('not a CryptoKey'); return v; };
const hashArg = (v) => (typeof v === 'object' && v !== null ? normal(v, 'digest') : normal(str(v), 'digest'));

// ---- the algorithms and what each one takes (the members of a dictionary in their alphabetical order)

const iv = { iv: [buf] }, aes = { length: [short] }, hashed = { hash: [hashArg] }, curve = { namedCurve: [str] }, hmacKey = { hash: [hashArg], length: [long, 0] }, none = {};
const rsaNew = { modulusLength: [long], publicExponent: [bigInteger], hash: [hashArg] };
const gcm = { additionalData: [buf, 0], iv: [buf], tagLength: [octet, 0] }, ctr = { counter: [buf], length: [octet] }, other = { public: [keyArg] };
const KINDS = {
  'AES-CBC': { encrypt: iv, decrypt: iv, generateKey: aes, importKey: none, exportKey: none, size: aes },
  'AES-CTR': { encrypt: ctr, decrypt: ctr, generateKey: aes, importKey: none, exportKey: none, size: aes },
  'AES-GCM': { encrypt: gcm, decrypt: gcm, generateKey: aes, importKey: none, exportKey: none, size: aes },
  'AES-KW': { wrapKey: none, unwrapKey: none, generateKey: aes, importKey: none, exportKey: none, size: aes },
  'RSASSA-PKCS1-v1_5': { sign: none, verify: none, generateKey: rsaNew, importKey: hashed, exportKey: none },
  'RSA-PSS': { sign: { saltLength: [long] }, verify: { saltLength: [long] }, generateKey: rsaNew, importKey: hashed, exportKey: none },
  'RSA-OAEP': { encrypt: { label: [buf, 0] }, decrypt: { label: [buf, 0] }, generateKey: rsaNew, importKey: hashed, exportKey: none },
  ECDSA: { sign: hashed, verify: hashed, generateKey: curve, importKey: curve, exportKey: none },
  ECDH: { deriveBits: other, generateKey: curve, importKey: curve, exportKey: none },
  Ed25519: { sign: none, verify: none, generateKey: none, importKey: none, exportKey: none },
  X25519: { deriveBits: other, generateKey: none, importKey: none, exportKey: none },
  HMAC: { sign: none, verify: none, generateKey: hmacKey, importKey: hmacKey, exportKey: none, size: hmacKey },
  HKDF: { deriveBits: { hash: [hashArg], info: [buf], salt: [buf] }, importKey: none, size: none },
  PBKDF2: { deriveBits: { hash: [hashArg], iterations: [long], salt: [buf] }, importKey: none, size: none },
  'SHA-1': { digest: none }, 'SHA-256': { digest: none }, 'SHA-384': { digest: none }, 'SHA-512': { digest: none },
};
const NAMES = new Map(Object.keys(KINDS).map((k) => [lower(k), k]));
const asciiLower = (t) => t.replace(/[A-Z]/g, (c) => c.toLowerCase());
/** "Normalize an algorithm". */
function normal(alg, op) {
  const o = typeof alg === 'object' && alg !== null ? alg : typeof alg === 'function' ? alg : { name: str(alg) };
  const given = o.name;
  if (given === undefined) throw new TypeError('The algorithm has no name');
  const name = NAMES.get(asciiLower(str(given))), what = name && KINDS[name][op];
  if (!what) no(`'${str(given)}' cannot do this`);
  const out = { name };
  for (const k in what) {
    const [read, must = 1] = what[k], v = o[k];
    if (v !== undefined) out[k] = read(v); else if (must) throw new TypeError(`'${k}' is missing`);
  }
  return out;
}
const bitsOf = (a) => ({ 'SHA-1': 160, 'SHA-256': 256, 'SHA-384': 384, 'SHA-512': 512 })[a.name];
const blockOf = (a) => (bitsOf(a) > 256 ? 1024 : 512);
/** Asks src/cripto; null = it cannot be done. Bytes come back as a Uint8Array. */
const ask = (name, ...a) => { const v = hCrypto(name, ...a.map((x) => (typeof x === 'number' ? x : x.buffer.byteLength === x.length ? x.buffer : x.slice().buffer))); return v === null || typeof v === 'boolean' ? v : Array.isArray(v) ? v.map((x) => new Uint8Array(x)) : new Uint8Array(v); };
const must = (v, f = broken) => (v === null ? f() : v);
const join = (...l) => { const out = new Uint8Array(l.reduce((n, b) => n + b.length, 0)); let i = 0; for (const b of l) { out.set(b, i); i += b.length; } return out; };
const random = (n) => new Uint8Array(hRandom(n));
const trim = (b) => { let i = 0; while (i < b.length - 1 && b[i] === 0) i++; return b.subarray(i); };
const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
const EMPTY = new Uint8Array(0);

// ---- CryptoKey

class CryptoKey {
  constructor() { illegal(); }
  get type() { return S(this).type; }
  get extractable() { return S(this).extractable; }
  get algorithm() { const s = S(this); if (s.shown) return s.shown; const a = { ...s.algorithm }; if (a.hash) a.hash = { ...a.hash }; if (a.publicExponent) a.publicExponent = a.publicExponent.slice(); return (s.shown = a); }
  get usages() { const s = S(this); return (s.listed ??= [...s.usages]); }
}
idl(CryptoKey);
const makeKey = (type, algorithm, extractable, usages, data) => brand(oCreate(CryptoKey.prototype), { cryptoKey: true, type, algorithm, extractable, usages: USES.filter((u) => usages.includes(u)), data });
const only = (usages, ...good) => { if (usages.some((u) => !good.includes(u))) badUse(); };
/** The last look at a key just made. */
const done = (k) => { const s = S(k); if (s.type !== 'public' && s.usages.length === 0) badUse(); return k; };

// ---- DER (X.690): only what keys are made of

function der(tag, ...parts) {
  const b = join(...parts), n = b.length;
  return join(Uint8Array.from(n < 128 ? [tag, n] : n < 256 ? [tag, 0x81, n] : [tag, 0x82, n >> 8, n & 255]), b);
}
const derInt = (b) => { const t = trim(b); return der(2, t[0] & 128 ? Uint8Array.of(0) : EMPTY, t); };
/** Reads the things in `b` one after another: [tag, inside]; all of it has to be used. */
function undo(b) {
  const out = [];
  for (let i = 0; i < b.length;) {
    if (i + 2 > b.length) badData();
    const tag = b[i++];
    let n = b[i++];
    if (n > 127) {
      let k = n - 128;
      if (k === 0 || k > 4 || i + k > b.length) badData();
      for (n = 0; k > 0; k--) n = n * 256 + b[i++];
      if (n < 128 || (n < 256 ? b[i - 2] !== 0x81 : n < 65536 && b[i - 3] !== 0x82)) badData();
    }
    if (i + n > b.length) badData();
    out.push([tag, b.subarray(i, i + n)]);
    i += n;
  }
  return out;
}
/** One thing with this tag, nothing after it. */
const one = (b, tag) => { const l = undo(b); if (l.length !== 1 || l[0][0] !== tag) badData(); return l[0][1]; };
const int = ([tag, b]) => { if (tag !== 2 || b.length === 0 || b[0] & 128 || (b.length > 1 && b[0] === 0 && !(b[1] & 128))) badData(); return trim(b); };
const RSA_ID = Uint8Array.of(6, 9, 42, 134, 72, 134, 247, 13, 1, 1, 1), EC_ID = Uint8Array.of(6, 7, 42, 134, 72, 206, 61, 2, 1);
const CURVES = { 'P-256': [256, Uint8Array.of(6, 8, 42, 134, 72, 206, 61, 3, 1, 7)], 'P-384': [384, Uint8Array.of(6, 5, 43, 129, 4, 0, 34)], 'P-521': [521, Uint8Array.of(6, 5, 43, 129, 4, 0, 35)] };
const OKP = { Ed25519: Uint8Array.of(6, 3, 43, 101, 112), X25519: Uint8Array.of(6, 3, 43, 101, 110) };
const spki = (id, key) => der(0x30, der(0x30, id), der(3, Uint8Array.of(0), key));
const pkcs8 = (id, key) => der(0x30, Uint8Array.of(2, 1, 0), der(0x30, id), der(4, key));
/** The name of the algorithm (with its parameters) and the key inside. */
function unspki(b) {
  const l = undo(one(b, 0x30));
  if (l.length !== 2 || l[0][0] !== 0x30 || l[1][0] !== 3 || l[1][1][0] !== 0) badData();
  return [l[0][1], l[1][1].subarray(1)];
}
function unpkcs8(b) {
  const l = undo(one(b, 0x30));
  if (l.length < 3 || l[0][0] !== 2 || l[0][1].length !== 1 || l[0][1][0] > 1 || l[1][0] !== 0x30 || l[2][0] !== 4 || l.slice(3).some(([t]) => t !== 0xa0 && t !== 0x81 && t !== 0xa1)) badData();
  return [l[1][1], l[2][1]];
}

// ---- JWK (RFC 7517, RFC 7518)

const to64 = (b) => b.toBase64({ alphabet: 'base64url', omitPadding: true });
const from64 = (t) => { if (t === undefined || !/^[\w-]*$/.test(t)) badData(); try { return Uint8Array.fromBase64(t, { alphabet: 'base64url' }); } catch { return badData(); } };
const sequence = (v) => { if (v === null || typeof v !== 'object' || typeof v[Symbol.iterator] !== 'function') throw new TypeError('not a sequence'); return [...v]; };
function jwkArg(v) {
  if (v === null || (typeof v !== 'object' && typeof v !== 'function') || ArrayBuffer.isView(v) || /^\[object (Shared)?ArrayBuffer\]$/.test(Object.prototype.toString.call(v))) throw new TypeError('A JSON Web Key is expected');
  const out = {};
  for (const k of ['alg', 'crv', 'd', 'dp', 'dq', 'e', 'ext', 'k', 'key_ops', 'kty', 'n', 'oth', 'p', 'q', 'qi', 'use', 'x', 'y']) {
    const x = v[k];
    if (x !== undefined) out[k] = k === 'ext' ? !!x : k === 'key_ops' ? sequence(x).map(str) : k === 'oth' ? sequence(x) : str(x);
  }
  return out;
}
/** What every JWK has to say: its kind, what it is for, whether it may come out again. */
function checkJwk(j, kty, use, extractable, usages) {
  if (j.kty !== kty) badData(`The kind of the key is not '${kty}'`);
  if (usages.length && j.use !== undefined && j.use !== use) badData('The key is for something else');
  if (j.key_ops) {
    if (new Set(j.key_ops).size !== j.key_ops.length || usages.some((u) => !j.key_ops.includes(u))) badData('The key is not for this');
  }
  if (j.ext === false && extractable) badData('The key may not come out');
}
const inJwk = (s, j) => ({ ...j, key_ops: [...s.usages], ext: s.extractable });

// ---- each family of keys: make, read, write

const bitsOfNumber = (b) => { const t = trim(b); return t.length * 8 - Math.clz32(t[0]) + 24; };
const secretKey = (name) => ({
  uses: name === 'HMAC' ? ['sign', 'verify'] : name === 'AES-KW' ? ['wrapKey', 'unwrapKey'] : ['encrypt', 'decrypt', 'wrapKey', 'unwrapKey'],
  alg: (a, n) => (name === 'HMAC' ? { name, hash: { name: a.hash.name }, length: n } : { name, length: n }),
  label: (k) => (name === 'HMAC' ? `HS${k.algorithm.hash.name.slice(4)}` : `A${k.algorithm.length}${name.slice(4)}`),
  make(a, extractable, usages) {
    only(usages, ...this.uses);
    let n = a.length;
    if (name === 'HMAC') { n ??= blockOf(a.hash); if (n === 0) broken('The length is 0'); } else if (![128, 192, 256].includes(n)) broken('A key has 128, 192 or 256 bits');
    const b = random(Math.ceil(n / 8));
    if (n % 8) b[b.length - 1] &= 255 << (8 - n % 8);
    return done(makeKey('secret', this.alg(a, n), extractable, usages, b));
  },
  read(format, data, a, extractable, usages) {
    only(usages, ...this.uses);
    let b;
    if (format === 'raw') b = data;
    else if (format === 'jwk') { if (data.kty !== 'oct') badData(); b = from64(data.k); } else no('Not a form for this key');
    let n = b.length * 8;
    if (name !== 'HMAC') { if (![128, 192, 256].includes(n)) badData('A key has 128, 192 or 256 bits'); } else {
      if (n === 0) badData('The key is empty');
      if (a.length !== undefined) { if (a.length > n || a.length <= n - 8) badData('The length is not that of the key'); n = a.length; if (n % 8) { b = b.slice(); b[b.length - 1] &= 255 << (8 - n % 8); } }
    }
    const k = makeKey('secret', this.alg(a, n), extractable, usages, b);
    if (format === 'jwk') { if (data.alg !== undefined && data.alg !== this.label(S(k))) badData('The key is for another algorithm'); checkJwk(data, 'oct', name === 'HMAC' ? 'sig' : 'enc', extractable, usages); }
    return k;
  },
  write(format, s) {
    if (format === 'raw') return s.data;
    if (format !== 'jwk') no('Not a form for this key');
    return inJwk(s, { kty: 'oct', k: to64(s.data), alg: this.label(s) });
  },
});
const RSA_PARTS = ['n', 'e', 'd', 'p', 'q', 'dp', 'dq', 'qi'];
const rsaKey = (name) => ({
  open: name === 'RSA-OAEP' ? ['encrypt', 'wrapKey'] : ['verify'],
  hidden: name === 'RSA-OAEP' ? ['decrypt', 'unwrapKey'] : ['sign'],
  label: (hash) => { const n = hash.name.slice(4); return name === 'RSA-OAEP' ? (n === '1' ? 'RSA-OAEP' : `RSA-OAEP-${n}`) : `${name === 'RSA-PSS' ? 'PS' : 'RS'}${n}`; },
  key(type, a, extractable, usages, data) { return makeKey(type, { name, modulusLength: bitsOfNumber(data.n), publicExponent: data.e, hash: { name: a.hash.name } }, extractable, usages, data); },
  make(a, extractable, usages) {
    only(usages, ...this.open, ...this.hidden);
    const e = trim(a.publicExponent);
    const l = must(ask('rsaNew', a.modulusLength, e)), data = { e };
    ['n', 'd', 'p', 'q', 'dp', 'dq', 'qi'].forEach((k, i) => { data[k] = trim(l[i]); });
    const publicKey = this.key('public', a, true, usages.filter((u) => this.open.includes(u)), { n: data.n, e });
    return { publicKey, privateKey: done(this.key('private', a, extractable, usages.filter((u) => this.hidden.includes(u)), data)) };
  },
  read(format, data, a, extractable, usages) {
    const sure = (d) => { if (d.n.length * 8 < 256 || !(d.n[d.n.length - 1] & 1) || !(d.e[d.e.length - 1] & 1)) badData('Not an RSA key'); return d; };
    const sameName = (id) => { if (!same(id, join(RSA_ID, Uint8Array.of(5, 0)))) badData('Not an RSA key'); };
    if (format === 'spki') {
      only(usages, ...this.open);
      const [id, b] = unspki(data);
      sameName(id);
      const l = undo(one(b, 0x30));
      if (l.length !== 2) badData();
      return this.key('public', a, extractable, usages, sure({ n: int(l[0]), e: int(l[1]) }));
    }
    if (format === 'pkcs8') {
      only(usages, ...this.hidden);
      const [id, b] = unpkcs8(data);
      sameName(id);
      const l = undo(one(b, 0x30)).map(int);
      if (l.length !== 9 || l[0].length !== 1 || l[0][0] !== 0) badData();
      return this.key('private', a, extractable, usages, sure(Object.fromEntries(RSA_PARTS.map((k, i) => [k, l[i + 1]]))));
    }
    if (format !== 'jwk') no('Not a form for this key');
    const hidden = data.d !== undefined;
    only(usages, ...(hidden ? this.hidden : this.open));
    checkJwk(data, 'RSA', name === 'RSA-OAEP' ? 'enc' : 'sig', extractable, usages);
    if (data.alg !== undefined && data.alg !== this.label(a.hash)) badData('The key is for another algorithm');
    const some = ['p', 'q', 'dp', 'dq', 'qi'].filter((k) => data[k] !== undefined).length;
    if (data.oth !== undefined) no('Keys with more than two primes');
    if (hidden && some !== 5 && some !== 0) badData('A part of the key is missing');
    const d = {};
    for (const k of hidden ? (some ? RSA_PARTS : ['n', 'e', 'd']) : ['n', 'e']) { const b = from64(data[k]); if (b.length === 0) badData(); d[k] = trim(b); }
    return this.key(hidden ? 'private' : 'public', a, extractable, usages, sure(d));
  },
  write(format, s) {
    const d = s.data, id = join(RSA_ID, Uint8Array.of(5, 0));
    if (format === 'spki') { if (s.type !== 'public') wrong('Not a public key'); return spki(id, der(0x30, derInt(d.n), derInt(d.e))); }
    if (format === 'pkcs8') { if (s.type !== 'private') wrong('Not a private key'); if (!d.p) no('The key came without its primes'); return pkcs8(id, der(0x30, Uint8Array.of(2, 1, 0), ...RSA_PARTS.map((k) => derInt(d[k])))); }
    if (format !== 'jwk') no('Not a form for this key');
    const j = { kty: 'RSA', alg: this.label(s.algorithm.hash) };
    for (const k of RSA_PARTS) if (d[k]) j[k] = to64(d[k]);
    return inJwk(s, j);
  },
});
const ecKey = (name) => ({
  open: name === 'ECDSA' ? ['verify'] : [],
  hidden: name === 'ECDSA' ? ['sign'] : ['deriveKey', 'deriveBits'],
  key: (type, a, extractable, usages, data) => makeKey(type, { name, namedCurve: a.namedCurve }, extractable, usages, data),
  make(a, extractable, usages) {
    only(usages, ...this.open, ...this.hidden);
    const [n] = CURVES[a.namedCurve] ?? no('Not a curve we know'), d = must(ask('ecNew', n)), q = must(ask('ecPublic', n, d));
    return { publicKey: this.key('public', a, true, usages.filter((u) => this.open.includes(u)), { q }), privateKey: done(this.key('private', a, extractable, usages.filter((u) => this.hidden.includes(u)), { d, q })) };
  },
  read(format, data, a, extractable, usages) {
    const known = () => CURVES[a.namedCurve] ?? no('Not a curve we know');
    const point = (b) => must(ask('ecCheck', known()[0], b), () => badData('Not a point of the curve'));
    const pair = (d, given) => {
      const [n] = known(), q = d.length === Math.ceil(n / 8) ? ask('ecPublic', n, d) : null;
      if (q === null || (given && !same(given, q))) badData('The key does not fit its curve');
      return { d, q };
    };
    const ids = (id) => { const [, c] = known(); if (!same(id, join(EC_ID, c))) badData('A key of another kind'); };
    if (format === 'raw') { only(usages, ...this.open); return this.key('public', a, extractable, usages, { q: point(data) }); }
    if (format === 'spki') {
      only(usages, ...this.open);
      const [id, b] = unspki(data);
      ids(id);
      return this.key('public', a, extractable, usages, { q: point(b) });
    }
    if (format === 'pkcs8') {
      only(usages, ...this.hidden);
      const [id, b] = unpkcs8(data);
      ids(id);
      const l = undo(one(b, 0x30)), rest = new Map(l.slice(2));
      if (l.length < 2 || l[0][0] !== 2 || l[0][1].length !== 1 || l[0][1][0] !== 1 || l[1][0] !== 4 || rest.size !== l.length - 2 || [...rest.keys()].some((t) => t !== 0xa0 && t !== 0xa1)) badData();
      if (rest.has(0xa0) && !same(rest.get(0xa0), known()[1])) badData('A key of another curve');
      let given = null;
      if (rest.has(0xa1)) { const q = one(rest.get(0xa1), 3); if (q[0] !== 0) badData(); given = point(q.subarray(1)); }
      return this.key('private', a, extractable, usages, pair(l[1][1].slice(), given));
    }
    if (format !== 'jwk') no('Not a form for this key');
    const hidden = data.d !== undefined;
    only(usages, ...(hidden ? this.hidden : this.open));
    checkJwk(data, 'EC', name === 'ECDSA' ? 'sig' : 'enc', extractable, usages);
    if (data.crv !== a.namedCurve) badData('A key of another curve');
    const [n] = known(), size = Math.ceil(n / 8);
    if (name === 'ECDSA' && data.alg !== undefined && data.alg !== { 'P-256': 'ES256', 'P-384': 'ES384', 'P-521': 'ES512' }[a.namedCurve]) badData('The key is for another algorithm');
    const x = from64(data.x), y = from64(data.y);
    if (x.length !== size || y.length !== size) badData();
    const q = point(join(Uint8Array.of(4), x, y));
    return hidden ? this.key('private', a, extractable, usages, pair(from64(data.d), q)) : this.key('public', a, extractable, usages, { q });
  },
  write(format, s) {
    const { d, q } = s.data, [n, c] = CURVES[s.algorithm.namedCurve], id = join(EC_ID, c), size = Math.ceil(n / 8);
    if (format === 'raw' || format === 'spki') { if (s.type !== 'public') wrong('Not a public key'); return format === 'raw' ? q : spki(id, q); }
    if (format === 'pkcs8') { if (s.type !== 'private') wrong('Not a private key'); return pkcs8(id, der(0x30, Uint8Array.of(2, 1, 1), der(4, d), der(0xa1, der(3, Uint8Array.of(0), q)))); }
    if (format !== 'jwk') no('Not a form for this key');
    const j = { kty: 'EC', crv: s.algorithm.namedCurve, x: to64(q.subarray(1, 1 + size)), y: to64(q.subarray(1 + size)) };
    if (d) j.d = to64(d);
    return inJwk(s, j);
  },
});
const X_BASE = Uint8Array.from({ length: 32 }, (_, i) => (i === 0 ? 9 : 0));
const okpKey = (name) => ({
  open: name === 'Ed25519' ? ['verify'] : [],
  hidden: name === 'Ed25519' ? ['sign'] : ['deriveKey', 'deriveBits'],
  of: (d) => must(name === 'Ed25519' ? ask('edPublic', d) : ask('x25519', d, X_BASE)),
  key: (type, extractable, usages, data) => makeKey(type, { name }, extractable, usages, data),
  make(a, extractable, usages) {
    only(usages, ...this.open, ...this.hidden);
    const d = random(32), q = this.of(d);
    return { publicKey: this.key('public', true, usages.filter((u) => this.open.includes(u)), { q }), privateKey: done(this.key('private', extractable, usages.filter((u) => this.hidden.includes(u)), { d, q })) };
  },
  read(format, data, a, extractable, usages) {
    const size = (b) => (b.length === 32 ? b : badData('A key has 32 bytes'));
    if (format === 'raw') { only(usages, ...this.open); return this.key('public', extractable, usages, { q: size(data) }); }
    if (format === 'spki' || format === 'pkcs8') {
      only(usages, ...(format === 'spki' ? this.open : this.hidden));
      const [id, b] = format === 'spki' ? unspki(data) : unpkcs8(data);
      if (!same(id, OKP[name])) badData('A key of another kind');
      if (format === 'spki') return this.key('public', extractable, usages, { q: size(b).slice() });
      const d = size(one(b, 4)).slice();
      return this.key('private', extractable, usages, { d, q: this.of(d) });
    }
    if (format !== 'jwk') no('Not a form for this key');
    const hidden = data.d !== undefined;
    only(usages, ...(hidden ? this.hidden : this.open));
    if (data.kty === 'OKP' && data.crv !== name) badData('A key of another curve');
    checkJwk(data, 'OKP', name === 'Ed25519' ? 'sig' : 'enc', extractable, usages);
    if (name === 'Ed25519' && data.alg !== undefined && data.alg !== 'Ed25519' && data.alg !== 'EdDSA') badData('The key is for another algorithm');
    const q = size(from64(data.x));
    if (!hidden) return this.key('public', extractable, usages, { q });
    const d = size(from64(data.d));
    if (!same(this.of(d), q)) badData('The two parts do not fit');
    return this.key('private', extractable, usages, { d, q });
  },
  write(format, s) {
    const { d, q } = s.data, id = OKP[name];
    if (format === 'raw' || format === 'spki') { if (s.type !== 'public') wrong('Not a public key'); return format === 'raw' ? q : spki(id, q); }
    if (format === 'pkcs8') { if (s.type !== 'private') wrong('Not a private key'); return pkcs8(id, der(4, d)); }
    if (format !== 'jwk') no('Not a form for this key');
    const j = { kty: 'OKP', crv: name, x: to64(q) };
    if (name === 'Ed25519') j.alg = name;
    if (d) j.d = to64(d);
    return inJwk(s, j);
  },
});
const kdfKey = (name) => ({
  read(format, data, a, extractable, usages) {
    if (format !== 'raw') no('Not a form for this key');
    only(usages, 'deriveKey', 'deriveBits');
    if (extractable) badUse();
    return makeKey('secret', { name }, false, usages, data);
  },
});
const FAMILY = {};
for (const k of ['AES-CBC', 'AES-CTR', 'AES-GCM', 'AES-KW', 'HMAC']) FAMILY[k] = secretKey(k);
for (const k of ['RSASSA-PKCS1-v1_5', 'RSA-PSS', 'RSA-OAEP']) FAMILY[k] = rsaKey(k);
for (const k of ['ECDSA', 'ECDH']) FAMILY[k] = ecKey(k);
for (const k of ['Ed25519', 'X25519']) FAMILY[k] = okpKey(k);
for (const k of ['HKDF', 'PBKDF2']) FAMILY[k] = kdfKey(k);

// ---- what keys do

const side = (s, type) => { if (s.type !== type) wrong(`A ${type} key is needed`); };
const rsaParts = (s) => RSA_PARTS.map((k) => s.data[k] ?? EMPTY);
function cipher(a, s, data, open) {
  if (a.name === 'RSA-OAEP') {
    side(s, open ? 'private' : 'public');
    const h = bitsOf(s.algorithm.hash), label = a.label ?? EMPTY;
    return must(open ? ask('oaepOpen', h, ...rsaParts(s), data, label) : ask('oaep', h, s.data.n, s.data.e, data, label));
  }
  if (a.name === 'AES-CBC') { if (a.iv.length !== 16) broken('The iv has 16 bytes'); return must(ask(open ? 'aesCbcOpen' : 'aesCbc', s.data, a.iv, data)); }
  if (a.name === 'AES-CTR') { if (a.counter.length !== 16 || a.length === 0 || a.length > 128) broken('The counter has 16 bytes, of which 1 to 128 bits count'); return must(ask('aesCtr', a.length, s.data, a.counter, data)); }
  const tag = a.tagLength ?? 128;
  if (![32, 64, 96, 104, 112, 120, 128].includes(tag)) broken('Not a length of a mark');
  if (a.iv.length === 0 || (open && data.length < tag / 8)) broken();
  return must(ask(open ? 'gcmOpen' : 'gcm', tag / 8, s.data, a.iv, data, a.additionalData ?? EMPTY));
}
function sign(a, s, data) {
  if (s.type !== 'secret') side(s, 'private');
  switch (a.name) {
    case 'HMAC': return ask('hmac', bitsOf(s.algorithm.hash), s.data, data);
    case 'ECDSA': return must(ask('ecdsa', bitsOf(a.hash), CURVES[s.algorithm.namedCurve][0], s.data.d, data));
    case 'Ed25519': return must(ask('ed', s.data.d, data));
    case 'RSA-PSS': return must(ask('pss', bitsOf(s.algorithm.hash), a.saltLength, ...rsaParts(s), data));
    default: return must(ask('pkcs1', bitsOf(s.algorithm.hash), ...rsaParts(s), data));
  }
}
function verify(a, s, mark, data) {
  if (s.type !== 'secret') side(s, 'public');
  switch (a.name) {
    case 'HMAC': return ask('same', mark, sign(a, s, data));
    case 'ECDSA': return ask('ecdsaFits', bitsOf(a.hash), CURVES[s.algorithm.namedCurve][0], s.data.q, data, mark);
    case 'Ed25519': return ask('edFits', s.data.q, data, mark);
    case 'RSA-PSS': return ask('pssFits', bitsOf(s.algorithm.hash), a.saltLength, s.data.n, s.data.e, data, mark);
    default: return ask('pkcs1Fits', bitsOf(s.algorithm.hash), s.data.n, s.data.e, data, mark);
  }
}
function derive(a, s, length) {
  if (a.name === 'HKDF' || a.name === 'PBKDF2') {
    if (length === null || length % 8) broken('The length has to be whole bytes');
    if (a.name === 'PBKDF2' && a.iterations === 0) broken('At least one round');
    if (length === 0) return EMPTY;
    return must(a.name === 'HKDF' ? ask('hkdf', bitsOf(a.hash), length / 8, s.data, a.salt, a.info) : ask('pbkdf2', bitsOf(a.hash), a.iterations, length / 8, s.data, a.salt));
  }
  side(s, 'private');
  const o = S(a.public);
  side(o, 'public');
  if (o.algorithm.name !== s.algorithm.name || o.algorithm.namedCurve !== s.algorithm.namedCurve) wrong('Keys of different kinds');
  const b = must(a.name === 'ECDH' ? ask('ecShared', CURVES[s.algorithm.namedCurve][0], s.data.d, o.data.q) : ask('x25519', s.data.d, o.data.q));
  if (a.name === 'X25519' && b.every((x) => x === 0)) broken('The other key is not good');
  if (length === null) return b;
  if (length > b.length * 8) broken('So many bits are not there');
  const out = b.slice(0, Math.ceil(length / 8));
  if (length % 8) out[out.length - 1] &= 255 << (8 - length % 8);
  return out;
}
function sizeOf(a) {
  if (a.name === 'HKDF' || a.name === 'PBKDF2') return null;
  if (a.name === 'HMAC') { if (a.length === 0) throw new TypeError('The length is 0'); return a.length ?? blockOf(a.hash); }
  if (![128, 192, 256].includes(a.length)) broken('A key has 128, 192 or 256 bits');
  return a.length;
}
const FORMATS = ['raw', 'spki', 'pkcs8', 'jwk', 'raw-public', 'raw-private', 'raw-seed', 'raw-secret'];
const formatArg = (v) => { const t = str(v); if (!FORMATS.includes(t)) throw new TypeError(`'${t}' is not a form of a key`); return t; };
const usesArg = (v) => sequence(v).map((u) => { const t = str(u); if (!USES.includes(t)) throw new TypeError(`'${t}' is not a usage`); return t; });
/** The newer names of "raw" say which half they are. */
const plainFormat = (f, name) => (f === 'raw-public' && /^(EC|Ed|X)/.test(name) ? 'raw' : f === 'raw-secret' && /^(AES|HMAC|HKDF|PBKDF2)/.test(name) ? 'raw' : f);
const mayDo = (key, a, use) => { const s = S(key); if (s.algorithm.name !== a.name) wrong('The key is for another algorithm'); if (!s.usages.includes(use)) wrong(`The key is not for '${use}'`); return s; };
/** The end of every operation comes after the script that asked. */
const out = (b) => (b instanceof Uint8Array ? (b.buffer.byteLength === b.length ? b.buffer : b.slice().buffer) : b);
const importData = (format, data, a, extractable, usages) => done(FAMILY[a.name].read(plainFormat(format, a.name), data, a, extractable, usages));
function exportData(format, s) {
  const f = FAMILY[s.algorithm.name];
  if (!f.write) no('Such a key cannot come out');
  if (!s.extractable) wrong('The key may not come out');
  return f.write(plainFormat(format, s.algorithm.name), s);
}
const wrapName = (alg, op, plain) => { try { return [normal(alg, op), op]; } catch (e) { if (!(e instanceof DOMException)) throw e; return [normal(alg, plain), plain]; } };

class SubtleCrypto {
  constructor() { illegal(); }
  async encrypt(algorithm, key, data) { if (arguments.length < 3) few(3, arguments.length); S(this); keyArg(key); source(data); const a = normal(algorithm, 'encrypt'), b = buf(data); await null; return out(cipher(a, mayDo(key, a, 'encrypt'), b, false)); }
  async decrypt(algorithm, key, data) { if (arguments.length < 3) few(3, arguments.length); S(this); keyArg(key); source(data); const a = normal(algorithm, 'decrypt'), b = buf(data); await null; return out(cipher(a, mayDo(key, a, 'decrypt'), b, true)); }
  async sign(algorithm, key, data) { if (arguments.length < 3) few(3, arguments.length); S(this); keyArg(key); source(data); const a = normal(algorithm, 'sign'), b = buf(data); await null; return out(sign(a, mayDo(key, a, 'sign'), b)); }
  async verify(algorithm, key, signature, data) { if (arguments.length < 4) few(4, arguments.length); S(this); keyArg(key); source(signature); source(data); const a = normal(algorithm, 'verify'), m = buf(signature), b = buf(data); await null; return verify(a, mayDo(key, a, 'verify'), m, b); }
  async digest(algorithm, data) { if (arguments.length < 2) few(2, arguments.length); S(this); source(data); const a = normal(algorithm, 'digest'), b = buf(data); await null; return hHash(bitsOf(a), b.buffer); }
  async generateKey(algorithm, extractable, keyUsages) {
    if (arguments.length < 3) few(3, arguments.length);
    S(this);
    const e = !!extractable, u = usesArg(keyUsages), a = normal(algorithm, 'generateKey');
    await null;
    return FAMILY[a.name].make(a, e, u);
  }
  async deriveKey(algorithm, baseKey, derivedKeyType, extractable, keyUsages) {
    if (arguments.length < 5) few(5, arguments.length);
    S(this); keyArg(baseKey);
    const e = !!extractable, u = usesArg(keyUsages), a = normal(algorithm, 'deriveBits'), to = normal(derivedKeyType, 'importKey'), size = normal(derivedKeyType, 'size');
    await null;
    const s = mayDo(baseKey, a, 'deriveKey');
    return importData('raw', derive(a, s, sizeOf(size)), to, e, u);
  }
  async deriveBits(algorithm, baseKey, length = null) {
    if (arguments.length < 2) few(2, arguments.length);
    S(this); keyArg(baseKey);
    const n = length === null ? null : long(length), a = normal(algorithm, 'deriveBits');
    await null;
    return out(derive(a, mayDo(baseKey, a, 'deriveBits'), n));
  }
  async importKey(format, keyData, algorithm, extractable, keyUsages) {
    if (arguments.length < 5) few(5, arguments.length);
    S(this);
    const f = formatArg(format), e = !!extractable;
    if (keyData === null || typeof keyData !== 'object') throw new TypeError('not the data of a key');
    const raw = /^\[object (Shared)?ArrayBuffer\]$/.test(Object.prototype.toString.call(ArrayBuffer.isView(keyData) ? keyData.buffer : keyData));
    const j = raw ? source(keyData) : jwkArg(keyData), u = usesArg(keyUsages), a = normal(algorithm, 'importKey'), given = raw ? buf(keyData) : j;
    if (raw === (f === 'jwk')) throw new TypeError(raw ? 'A JSON Web Key is expected' : 'Bytes are expected');
    await null;
    return importData(f, given, a, e, u);
  }
  async exportKey(format, key) { if (arguments.length < 2) few(2, arguments.length); S(this); const f = formatArg(format); keyArg(key); await null; return out(copyOut(exportData(f, S(key)))); }
  async wrapKey(format, key, wrappingKey, wrapAlgorithm) {
    if (arguments.length < 4) few(4, arguments.length);
    S(this);
    const f = formatArg(format); keyArg(key); keyArg(wrappingKey);
    const [a, op] = wrapName(wrapAlgorithm, 'wrapKey', 'encrypt');
    await null;
    const w = mayDo(wrappingKey, a, 'wrapKey'), d = exportData(f, S(key)), b = d instanceof Uint8Array ? d : utf8(JSON.stringify(d));
    return out(op === 'wrapKey' ? must(ask('aesWrap', w.data, b)) : cipher(a, w, b, false));
  }
  async unwrapKey(format, wrappedKey, unwrappingKey, unwrapAlgorithm, unwrappedKeyAlgorithm, extractable, keyUsages) {
    if (arguments.length < 7) few(7, arguments.length);
    S(this);
    const f = formatArg(format); source(wrappedKey);
    keyArg(unwrappingKey);
    const e = !!extractable, u = usesArg(keyUsages), [a, op] = wrapName(unwrapAlgorithm, 'unwrapKey', 'decrypt'), to = normal(unwrappedKeyAlgorithm, 'importKey'), b = buf(wrappedKey);
    await null;
    const w = mayDo(unwrappingKey, a, 'unwrapKey'), d = op === 'unwrapKey' ? must(ask('aesUnwrap', w.data, b)) : cipher(a, w, b, true);
    if (f !== 'jwk') return importData(f, d, to, e, u);
    let j;
    try { j = jwkArg(JSON.parse(utf8Text(d))); } catch { badData('Not a JSON Web Key'); }
    if (j.kty === undefined) badData('Not a JSON Web Key');
    return importData(f, j, to, e, u);
  }
}
const copyOut = (v) => (v instanceof Uint8Array ? v.slice() : v);
idl(SubtleCrypto);

});
