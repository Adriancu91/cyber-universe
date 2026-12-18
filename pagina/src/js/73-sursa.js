// EventSource (HTML 9.2): news sent by the server over an answer that does not end.

class EventSource extends EventTarget {
  constructor(url, options = undefined) {
    if (arguments.length < 1) few(1, arguments.length);
    const u = hUrlParse(usv(url), baseUrl(S(document))), d = dict(options);
    if (u === null) fail('SyntaxError', `'${str(url)}' is not a valid address`);
    super();
    const s = S(this);
    Object.assign(s, { self: this, url: u[HREF], with: !!d.withCredentials, ready: 0, wait: 3000, lastId: '', stop: () => {}, timer: 0 });
    s.ending = () => closeSource(s);
    // (`window.stop()`: the page hears that it is over.)
    s.stopped = () => { if (s.ready === 2) return; closeSource(s); dispatch(s, this, makeEvent(Event, 'error')); };
    (S(win).sources ??= new Set()).add(s);
    S(win).ending.add(s.ending);
    S(win).talks = (S(win).talks ?? 0) + 1;
    connectSource(s);
  }
  get url() { return S(this).url; }
  get withCredentials() { return S(this).with; }
  get readyState() { return S(this).ready; }
  close() { closeSource(S(this)); }
}
handlerAccessors(EventSource.prototype, ['open', 'message', 'error']);
idl(EventSource, { constants: { CONNECTING: 0, OPEN: 1, CLOSED: 2 } });

function closeSource(s) { if (s.ready === 2) return; S(win).talks--; S(win).ending.delete(s.ending); S(win).sources?.delete(s); s.ready = 2; timers.delete(s.timer); s.stop(); }
/** Errors that would come again however often one tries. */
const LASTING = /^(?:'.*' cannot be loaded|another site|the other site|a bad redirect|a redirect|bad address|unknown blob)/;
function connectSource(s) {
  const headers = [['Accept', 'text/event-stream'], ['Cache-Control', 'no-cache']];
  // The id was read as UTF-8 and goes back the same way.
  if (s.lastId !== '') headers.push(['Last-Event-ID', latin1(utf8(s.lastId))]);
  s.stop = doFetch({ method: 'GET', url: s.url, headers, bytes: null, mode: 'cors', credentials: s.with ? 'include' : 'same-origin', redirect: 'follow', cache: 'no-store', origin: originText(S(document)), simple: true }, (a) => {
    if (s.ready === 2) return;
    if (a.error !== undefined) { if (a.policy || LASTING.test(a.error)) { S(win).ending.delete(s.ending); S(win).talks--; s.ready = 2; dispatch(s, s.self, makeEvent(Event, 'error')); } else reconnect(s); return; }
    const mime = typeOf(a.headers);
    if (a.status !== 200 || mime?.essence !== 'text/event-stream') { a.feed?.drop(); S(win).talks--; s.ready = 2; dispatch(s, s.self, makeEvent(Event, 'error')); return; }
    s.ready = 1;
    dispatch(s, s.self, makeEvent(Event, 'open'));
    const read = sourceReader(s, originOfUrl(a.url));
    if (a.feed) a.feed.read((b) => { if (s.ready !== 2) read(b); }, () => { if (s.ready !== 2) reconnect(s); });
    else { read(a.bytes ?? new Uint8Array(0)); if (s.ready !== 2) reconnect(s); }
  });
}
/** "Reestablish the connection". */
function reconnect(s) {
  s.ready = 0;
  dispatch(s, s.self, makeEvent(Event, 'error'));
  if (s.ready === 0) s.timer = addTimer(() => connectSource(s), s.wait, false, []);
}
/** "Interpreting an event stream": takes the bytes as they come. */
function sourceReader(s, origin) {
  const decoder = new TextDecoder();
  let rest = '', data = [], type = '', id = s.lastId;
  const line = (l) => {
    if (l === '') {
      s.lastId = id;
      const list = data, name = type;
      data = []; type = '';
      if (list.length === 0) return;
      dispatch(s, s.self, messageEvent(name || 'message', { data: list.join('\n'), origin, lastEventId: id }));
      return;
    }
    const i = l.indexOf(':');
    if (i === 0) return;
    const field = i < 0 ? l : l.slice(0, i);
    let value = i < 0 ? '' : l.slice(i + 1);
    if (value.startsWith(' ')) value = value.slice(1);
    if (field === 'data') data.push(value);
    else if (field === 'event') type = value;
    else if (field === 'id') { if (!value.includes('\0')) id = value; } else if (field === 'retry' && /^[0-9]+$/.test(value)) s.wait = +value;
  };
  return (bytes) => {
    rest += decoder.decode(bytes, { stream: true });
    // A CR at the end may be the first half of a CR LF.
    const cut = rest.endsWith('\r') ? rest.length - 1 : rest.length, lines = rest.slice(0, cut).split(/\r\n|\n|\r/);
    rest = lines.pop() + rest.slice(cut);
    for (const l of lines) { if (s.ready === 2) return; line(l); }
  };
}
