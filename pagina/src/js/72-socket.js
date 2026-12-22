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
    if (!/^wss?:/.test(href)) fail('SyntaxError', `The URL's scheme must be either 'http', 'https', 'ws', or 'wss'. '${href.split(':')[0]}' is not allowed.`);
    if (u[HASH] !== '' || href.endsWith('#')) fail('SyntaxError', `The URL contains a fragment identifier ('${href.slice(href.indexOf('#') + 1)}'). Fragment identifiers are not allowed in WebSocket URLs.`);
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
    hSocketOpen(id, href, list.join(', '), originText(S(document)), cookieSide({ doc: S(document), method: 'GET', socket: true }, [at]));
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
  if (s.stream) { s.stream(kind, a, b, clean); return; }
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

// WebSocketStream and WebSocketError (WHATWG WebSockets, the "WebSocketStream" explainer; in Chromium): the same
// connection, its messages read from a ReadableStream and written to a WritableStream.
lazy('WebSocketStream WebSocketError', () => {
  /** A WebSocketCloseInfo dictionary, checked: [code or undefined, reason]. */
  function closeInfo(v) {
    if (v !== undefined && v !== null && typeof v !== 'object' && typeof v !== 'function') throw new TypeError('The close information is not an object');
    const raw = v?.closeCode, why = v?.reason === undefined ? '' : usv(v.reason);
    let code;
    if (raw !== undefined) {
      const n = +raw;
      if (!Number.isFinite(n) || Math.trunc(n) < 0 || Math.trunc(n) > 65535) throw new TypeError('closeCode is outside the range of an unsigned short');
      code = Math.trunc(n);
      if (code !== 1000 && (code < 3000 || code > 4999)) fail('InvalidAccessError', 'The code is 1000 or between 3000 and 4999');
    }
    if (utf8(why).length > 123) fail('SyntaxError', 'The reason is too long');
    if (code === undefined && why !== '') code = 1000;
    return [code, why];
  }
  class WebSocketError extends DOMException {
    constructor(message = '', init = undefined) {
      const [code, why] = closeInfo(init);
      super(message, 'WebSocketError');
      Object.assign(S(this), { wsError: true, closeCode: code ?? null, reason: why });
    }
    get closeCode() { const s = S(this); if (!s.wsError) throw new TypeError('Illegal invocation'); return s.closeCode; }
    get reason() { const s = S(this); if (!s.wsError) throw new TypeError('Illegal invocation'); return s.reason; }
  }
  idl(WebSocketError);
  /** A WebSocketError that the connection gives, with any code (1006 too). */
  const connectionError = (message, code, why) => { const e = new WebSocketError(message); Object.assign(S(e), { closeCode: code, reason: why }); return e; };
  const isWsError = (v) => branded(v) && S(v).wsError === true;
  const handled = (p) => { p.catch(() => {}); return p; };
  class WebSocketStream {
    constructor(url, options = undefined) {
      if (arguments.length < 1) few(1, arguments.length);
      if (options !== undefined && options !== null && typeof options !== 'object' && typeof options !== 'function') throw new TypeError('The options are not an object');
      let list = [];
      if (options?.protocols !== undefined) {
        const p = options.protocols;
        if ((typeof p !== 'object' && typeof p !== 'function') || p === null || typeof p[Symbol.iterator] !== 'function') throw new TypeError('protocols is not a sequence');
        list = Array.from(p, usv);
      }
      const signal = options?.signal;
      if (signal !== undefined && !(branded(signal) && signal instanceof AbortSignal)) throw new TypeError('signal is not an AbortSignal');
      const u = hUrlParse(usv(url), baseUrl(S(document)));
      if (u === null) fail('SyntaxError', `'${str(url)}' is not a valid address`);
      let href = u[HREF];
      if (u[PROTOCOL] === 'http:' || u[PROTOCOL] === 'https:') href = href.replace(/^http/, 'ws');
      if (!/^wss?:/.test(href)) fail('SyntaxError', `The URL's scheme must be either 'http', 'https', 'ws', or 'wss'. '${href.split(':')[0]}' is not allowed.`);
      if (u[HASH] !== '' || href.endsWith('#')) fail('SyntaxError', 'Fragment identifiers are not allowed in WebSocket URLs.');
      if (list.some((p) => !TOKEN.test(p)) || new Set(list.map(lower)).size !== list.length) fail('SyntaxError', 'Bad protocol names');
      if (X.policed && upgrades(S(document))) href = toHttps(hUrlParse(href, null));
      const me = S(brand(this, {}));
      let openOk, openNo, closedOk, closedNo;
      const opened = handled(new Promise((y, n) => { openOk = y; openNo = n; })), closed = handled(new Promise((y, n) => { closedOk = y; closedNo = n; }));
      Object.assign(me, { url: href, opened, closed, ready: 0, done: false });
      const id = ++X.requestId;
      me.id = id;
      let rc = null, wc = null, readOpen = false, writeOpen = false, closing = null, writes = [];
      const finish = () => { me.done = true; me.ready = 3; X.sockets.delete(id); };
      const sendClose = (code, why) => { if (me.ready >= 2) return; me.ready = 2; hSocketClose(id, code ?? 1005, why); };
      const closeWith = (reason) => { if (isWsError(reason)) sendClose(S(reason).closeCode ?? undefined, S(reason).reason); else sendClose(undefined, ''); };
      me.close = (info) => {
        const [code, why] = closeInfo(info);
        if (me.done || me.ready >= 2) return;
        if (me.ready === 0) {
          me.ready = 2;
          hSocketClose(id, code ?? 1005, why);
          const e = connectionError('The connection was closed before it opened', 1006, '');
          finish();
          openNo(e); closedNo(e);
          return;
        }
        sendClose(code, why);
      };
      const on = (kind, a, b, clean) => {
        if (me.done) return;
        if (kind === 'open') {
          if (me.ready !== 0) return;
          me.ready = 1;
          readOpen = writeOpen = true;
          const readable = new ReadableStream({ start(c) { rc = c; }, cancel(reason) { readOpen = false; closeWith(reason); } }, { highWaterMark: 1 });
          const writable = new WritableStream({
            start(c) { wc = c; },
            write(chunk) {
              let bytes, binary = false;
              if (ArrayBuffer.isView(chunk) || Object.prototype.toString.call(chunk) === '[object ArrayBuffer]' || Object.prototype.toString.call(chunk) === '[object SharedArrayBuffer]') {
                const buffer = ArrayBuffer.isView(chunk) ? chunk.buffer : chunk;
                if (Object.prototype.toString.call(buffer) === '[object SharedArrayBuffer]') throw new TypeError('A view on a shared buffer cannot be sent');
                if (buffer.resizable) throw new TypeError('A resizable buffer cannot be sent');
                bytes = bytesOf(chunk); binary = true;
              } else bytes = utf8(usv(chunk));
              if (me.ready !== 1) fail('InvalidStateError', 'The connection is closed');
              hSocketSend(id, bytes.slice().buffer, binary);
              // (The page engine has taken it all by the next task.)
              return new Promise((y, n) => { const w = { y, n }; writes.push(w); addTimer(() => { writes = writes.filter((x) => x !== w); y(); }, 0, false, []); });
            },
            close() { writeOpen = false; sendClose(undefined, ''); return new Promise((y, n) => { closing = { y, n }; }); },
            abort(reason) { writeOpen = false; closeWith(reason); },
          }, { highWaterMark: 1 });
          openOk({ readable, writable, protocol: a, extensions: '' });
          return;
        }
        if (kind === 'close') {
          const wasOpen = me.ready > 0 && rc !== null;
          finish();
          const pending = writes.splice(0);
          if (clean && pending.length === 0) {
            const stateError = new DOMException('The connection is closed', 'InvalidStateError');
            if (readOpen) { readOpen = false; try { rc.close(); } catch {} }
            closing?.y();
            if (writeOpen && wasOpen) { writeOpen = false; try { wc.error(stateError); } catch {} }
            closedOk({ closeCode: a, reason: b });
            return;
          }
          const e = connectionError(clean ? 'The connection was closed with data not yet sent' : 'The connection was lost', clean ? a : 1006, clean ? b : '');
          // (A write that did not get through errors the writable with its own reason.)
          const unsent = new DOMException('The connection was closed before this was sent', 'InvalidStateError');
          for (const w of pending) w.n(unsent);
          if (readOpen) { readOpen = false; try { rc.error(e); } catch {} }
          if (writeOpen) { writeOpen = false; if (pending.length === 0) try { wc.error(e); } catch {} }
          closing?.n(e);
          openNo(e); closedNo(e);
          return;
        }
        if (me.ready !== 1 || !readOpen) return;
        try { rc.enqueue(kind === 'text' ? a : new Uint8Array(a)); } catch {}
      };
      if (signal !== undefined && signal.aborted) { me.done = true; openNo(signal.reason); closedNo(signal.reason); return; }
      const state = { socket: id, url: href, ready: 0, stream: on, window: win, self: this };
      X.sockets.set(id, state);
      if (signal !== undefined) signal.addEventListener('abort', () => {
        if (me.done || me.ready !== 0) return;
        hSocketClose(id, 1005, '');
        finish();
        openNo(signal.reason); closedNo(signal.reason);
      }, { once: true });
      const at = href.replace(/^ws/, 'http');
      if ((X.policed && policyStops(S(document), { dest: '' }, hUrlParse(href, null), href)) || mixed({ doc: S(document), dest: '' }, at)) { addTimer(() => on('close', 1006, '', false), 0, false, []); return; }
      hSocketOpen(id, href, list.join(', '), originText(S(document)), cookieSide({ doc: S(document), method: 'GET', socket: true }, [at]));
    }
    get url() { return S(this).url; }
    get opened() { return S(this).opened; }
    get closed() { return S(this).closed; }
    close(closeInfo = undefined) { S(this).close(closeInfo); }
  }
  idl(WebSocketStream);
});
