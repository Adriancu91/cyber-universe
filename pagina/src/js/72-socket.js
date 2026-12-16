// WebSocket (WHATWG WebSockets): the connection belongs to the page engine, the rules of the object are here.

/** [Clamp] unsigned short */
function clampCode(v) { let n = +v; if (Number.isNaN(n)) return 0; n = Math.min(Math.max(n, 0), 65535); const f = Math.floor(n); return n - f > 0.5 || (n - f === 0.5 && f % 2 === 1) ? f + 1 : f; }
class WebSocket extends EventTarget {
  constructor(url, protocols = []) {
    if (arguments.length < 1) few(1, arguments.length);
    super();
    const u = hUrlParse(usv(url), baseUrl(S(document)));
    if (u === null) fail('SyntaxError', `'${str(url)}' is not a valid address`);
    let href = u[HREF];
    if (u[PROTOCOL] === 'http:' || u[PROTOCOL] === 'https:') href = href.replace(/^http/, 'ws');
    if (!/^wss?:/.test(href)) fail('SyntaxError', 'The address has to begin with ws: or wss:');
    if (u[HASH] !== '' || href.endsWith('#')) fail('SyntaxError', 'The address cannot have a fragment');
    if (typeof protocols === 'object' && protocols !== null && protocols[Symbol.iterator] === undefined) protocols = protocols.protocols ?? [];
    const list = typeof protocols === 'string' ? [protocols] : Array.from(protocols, str);
    if (list.some((p) => !TOKEN.test(p)) || new Set(list.map(lower)).size !== list.length) fail('SyntaxError', 'Bad protocol names');
    if (X.policed && upgrades(S(document))) href = toHttps(hUrlParse(href, null));
    const s = S(this), id = ++X.requestId;
    Object.assign(s, { socket: id, url: href, ready: 0, protocol: '', binary: 'blob', buffered: 0, self: this, window: win });
    X.sockets.set(id, s);
    const at = href.replace(/^ws/, 'http');
    if (X.policed && policyStops(S(document), { dest: '' }, hUrlParse(href, null), href)) { addTimer(() => socketEvent(id, 'close', 1006, '', false), 0, false, []); return; }
    if (mixed({ doc: S(document), dest: '' }, at)) { hLog(`${href}: a page brought safely does not use plain ws`); addTimer(() => socketEvent(id, 'close', 1006, '', false), 0, false, []); return; }
    hSocketOpen(id, href, list.join(', '), originText(S(document)), cookieSide({ doc: S(document), method: 'GET' }, [at]));
  }
  get url() { return S(this).url; }
  get readyState() { return S(this).ready; }
  get bufferedAmount() { return S(this).buffered; }
  get extensions() { S(this); return ''; }
  get protocol() { return S(this).protocol; }
  get binaryType() { return S(this).binary; }
  set binaryType(v) { const s = S(this), t = str(v); if (t === 'blob' || t === 'arraybuffer') s.binary = t; }
  send(data) {
    if (arguments.length < 1) few(1, arguments.length);
    const s = S(this);
    if (s.ready === 0) fail('InvalidStateError', 'The connection is not open yet');
    const b = branded(data) && S(data).blob ? S(data).bytes : bytesOf(data), bytes = b ?? utf8(usv(data));
    s.buffered += bytes.length;
    if (s.ready !== 1) return;
    // (The page engine has taken it all by the next task.)
    addTimer(() => { s.buffered -= bytes.length; }, 0, false, []);
    hSocketSend(s.socket, bytes.slice().buffer, b !== null);
  }
  close(code = undefined, reason = undefined) {
    const s = S(this), n = code === undefined ? undefined : clampCode(code), why = reason === undefined ? '' : usv(reason);
    if (n !== undefined && n !== 1000 && (n < 3000 || n > 4999)) fail('InvalidAccessError', 'The code is 1000 or between 3000 and 4999');
    if (utf8(why).length > 123) fail('SyntaxError', 'The reason is too long');
    if (s.ready >= 2) return;
    const opening = s.ready === 0;
    s.ready = 2;
    hSocketClose(s.socket, n ?? 1005, why);
    if (opening) addTimer(() => socketEvent(s.socket, 'close', 1006, '', false), 0, false, []);
  }
}
idl(WebSocket, { constants: { CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3 } });
handlerAccessors(WebSocket.prototype, ['open', 'message', 'error', 'close']);
/** bridge.rs: "open" (protocol), "text" / "bytes" (data), "close" (code, reason, clean). */
function socketEvent(id, kind, a, b, clean) {
  const s = X.sockets.get(id);
  if (!s || S(s.window).dead) { X.sockets.delete(id); return; }
  const make = S(s.window).api.event;
  if (kind === 'open') { if (s.ready !== 0) return; s.ready = 1; s.protocol = a; dispatch(s, s.self, make('Event', 'open')); return; }
  if (kind === 'close') {
    const failed = !clean;
    s.ready = 3;
    X.sockets.delete(id);
    if (failed) dispatch(s, s.self, make('Event', 'error'));
    dispatch(s, s.self, make('CloseEvent', 'close', { code: a, reason: b, wasClean: !!clean }));
    return;
  }
  if (s.ready !== 1) return;
  const data = kind === 'text' ? a : s.binary === 'arraybuffer' ? a : new Blob([a]);
  dispatch(s, s.self, make('MessageEvent', 'message', { data, origin: hUrlParse(s.url, null)[ORIGIN] }));
}
