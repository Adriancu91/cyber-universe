// WebVTT (W3C): the files with subtitles, the cues as scripts see them, their text as nodes. Used by 87-media.js.

let makingCue = false;
class TextTrackCue extends EventTarget {
  constructor() { if (!makingCue) illegal(); super(); Object.assign(S(this), { cue: true, self: this, track: null, name: '', start: 0, end: 0, pauses: false, active: false, turn: 0 }); }
  get track() { return CU(this).track; }
  get id() { return CU(this).name; } set id(v) { CU(this).name = str(v); }
  get startTime() { return CU(this).start; } set startTime(v) { const s = CU(this); s.start = plainNumber(v); cueMoved(s); }
  get endTime() { return CU(this).end; } set endTime(v) { const s = CU(this); s.end = cueEnd(v); cueMoved(s); }
  get pauseOnExit() { return CU(this).pauses; } set pauseOnExit(v) { CU(this).pauses = !!v; }
}
handlerAccessors(TextTrackCue.prototype, ['enter', 'exit']);
idl(TextTrackCue);
const cueEnd = (v) => { const n = +v; if (n !== n || n === -Infinity) throw new TypeError('The end is a number or Infinity'); return n; };
function cueMoved(s) { if (s.track) { const t = S(s.track); t.cues.sort(cueBefore); cuesMoved(t); } }
const part100 = (v) => { const n = plainNumber(v); if (n < 0 || n > 100) fail('IndexSizeError', 'It is between 0 and 100'); return n; };
/** A number, or "auto". */
const orAuto = (v) => { if (typeof v === 'number') return plainNumber(v); const t = str(v); if (t === 'auto') return t; if (typeof v === 'string') throw new TypeError(`'${t}' is neither a number nor auto`); return plainNumber(v); };
/** Members that take only some words; others are passed over. */
const words = (key, list) => ({ get [key]() { return S(this)[key]; }, set [key](v) { const s = S(this), t = str(v); if (list.includes(t)) s[key] = t; } });
class VTTCue extends TextTrackCue {
  constructor(startTime, endTime, text) {
    if (arguments.length < 3) few(3, arguments.length);
    const start = plainNumber(startTime), end = cueEnd(endTime), t = str(text);
    makingCue = true;
    try { super(); } finally { makingCue = false; }
    Object.assign(S(this), { start, end, text: t, region: null, vertical: '', snaps: true, line: 'auto', lineAlign: 'start', position: 'auto', positionAlign: 'auto', size: 100, align: 'center' });
  }
  get region() { return CU(this).region; } set region(v) { if (v === undefined) v = null; if (v !== null && (typeof v !== 'object' || !branded(v) || !S(v).vttRegion)) throw new TypeError('not a VTTRegion'); CU(this).region = v; }
  get snapToLines() { return CU(this).snaps; } set snapToLines(v) { CU(this).snaps = !!v; }
  get line() { return CU(this).line; } set line(v) { CU(this).line = orAuto(v); }
  get position() { return CU(this).position; } set position(v) { const n = orAuto(v); CU(this).position = n === 'auto' ? n : part100(n); }
  get size() { return CU(this).size; } set size(v) { CU(this).size = part100(v); }
  get text() { return CU(this).text; } set text(v) { CU(this).text = str(v); }
  getCueAsHTML() { return cueNodes(CU(this).text); }
}
mixin([VTTCue], words('vertical', ['', 'rl', 'lr'])); mixin([VTTCue], words('lineAlign', ['start', 'center', 'end']));
mixin([VTTCue], words('positionAlign', ['line-left', 'center', 'line-right', 'auto'])); mixin([VTTCue], words('align', ['start', 'center', 'end', 'left', 'right']));
idl(VTTCue);
const R_ = (o) => { const s = S(o); if (!s.vttRegion) throw new TypeError('Illegal invocation'); return s; };
class VTTRegion {
  constructor() { brand(this, { vttRegion: true, name: '', width: 100, lines: 3, ax: 0, ay: 100, vx: 0, vy: 100, scroll: '' }); }
  get id() { return R_(this).name; } set id(v) { R_(this).name = str(v); }
  get width() { return R_(this).width; } set width(v) { R_(this).width = part100(v); }
  get lines() { return R_(this).lines; } set lines(v) { R_(this).lines = v >>> 0; }
  get regionAnchorX() { return R_(this).ax; } set regionAnchorX(v) { R_(this).ax = part100(v); } get regionAnchorY() { return R_(this).ay; } set regionAnchorY(v) { R_(this).ay = part100(v); }
  get viewportAnchorX() { return R_(this).vx; } set viewportAnchorX(v) { R_(this).vx = part100(v); } get viewportAnchorY() { return R_(this).vy; } set viewportAnchorY(v) { R_(this).vy = part100(v); }
}
mixin([VTTRegion], words('scroll', ['', 'up']));
idl(VTTRegion);

// ---- reading a file (6.1)

const VTT_TIME = /^(?:(\d+):)?([0-5]\d):([0-5]\d)\.(\d{3})/;
const vttMoment = (m) => (+(m[1] ?? 0) * 3600) + +m[2] * 60 + +m[3] + +m[4] / 1000;
const vttPart = (t) => { if (!/^\d+(?:\.\d+)?%$/.test(t)) return null; const n = parseFloat(t); return n <= 100 ? n : null; };
/** {cues, regions}; null = not a WebVTT file. */
function readVtt(text) {
  const t = text.replace(/\0/g, '\uFFFD').replace(/\r\n?/g, '\n');
  if (!/^WEBVTT(?:[ \t\n]|$)/.test(t)) return null;
  const cues = [], regions = [];
  let at = t.indexOf('\n');
  if (at < 0) return { cues, regions };
  at++;
  let seenCue = false;
  const block = (head) => {
    let n = 0, before = at, buffer = '', arrow = false, cue = null, region = null, style = false;
    for (;;) {
      let end = t.indexOf('\n', at);
      const last = end < 0;
      if (last) end = t.length;
      const line = t.slice(at, end);
      n++;
      at = last ? end : end + 1;
      if (line.includes('-->')) {
        if (head || !(n === 1 || (n === 2 && !arrow))) { at = before; break; }
        arrow = true;
        before = at;
        cue = vttTimes(line, buffer, regions);
        if (cue) { buffer = ''; seenCue = true; }
      } else if (line === '') break;
      else {
        if (!head && n === 2 && !seenCue) {
          if (/^STYLE\s*$/.test(buffer)) { style = true; buffer = ''; } else if (/^REGION\s*$/.test(buffer)) { region = new VTTRegion(); buffer = ''; }
        }
        if (buffer !== '') buffer += '\n';
        buffer += line;
        before = at;
      }
      if (last) break;
    }
    if (cue) { S(cue).text = buffer; cues.push(cue); } else if (region) {
      vttRegion(S(region), buffer);
      const i = regions.findIndex((x) => x.id === region.id);
      if (i >= 0) regions.splice(i, 1);
      regions.push(region);
    }
  };
  if (t[at] !== '\n') block(true); else at++;
  while (at < t.length) { while (t[at] === '\n') at++; if (at < t.length) block(false); }
  return { cues, regions };
}
/** "00:01.000 --> 00:02.000 line:0": a cue, or null. */
function vttTimes(line, name, regions) {
  let t = line.replace(/^[ \t\f]+/, '');
  const a = VTT_TIME.exec(t);
  if (!a) return null;
  t = t.slice(a[0].length).replace(/^[ \t\f]+/, '');
  if (!t.startsWith('-->')) return null;
  t = t.slice(3).replace(/^[ \t\f]+/, '');
  const b = VTT_TIME.exec(t);
  if (!b) return null;
  const c = new VTTCue(vttMoment(a), vttMoment(b), ''), s = S(c);
  s.name = name;
  for (const w of t.slice(b[0].length).split(/[ \t\f]+/)) {
    const i = w.indexOf(':');
    if (i < 1 || i === w.length - 1) continue;
    const key = w.slice(0, i), v = w.slice(i + 1), comma = v.indexOf(','), [first, second] = comma < 0 ? [v, null] : [v.slice(0, comma), v.slice(comma + 1)];
    if (key === 'region') s.region = regions.findLast((r) => r.id === v) ?? null;
    else if (key === 'vertical') { if (v === 'rl' || v === 'lr') s.vertical = v; } else if (key === 'line') {
      const part = first.endsWith('%') ? vttPart(first) : /^-?\d+(?:\.\d+)?$/.test(first) ? parseFloat(first) + 0 : null;
      if (part === null || (second !== null && !['start', 'center', 'end'].includes(second))) continue;
      if (second !== null) s.lineAlign = second;
      s.line = part;
      s.snaps = !first.endsWith('%');
    } else if (key === 'position') {
      const part = vttPart(first);
      if (part === null || (second !== null && !['line-left', 'center', 'line-right'].includes(second))) continue;
      if (second !== null) s.positionAlign = second;
      s.position = part;
    } else if (key === 'size') s.size = vttPart(v) ?? s.size;
    else if (key === 'align' && ['start', 'center', 'end', 'left', 'right'].includes(v)) s.align = v;
  }
  if (s.line !== 'auto' || s.size !== 100 || s.vertical !== '') s.region = null;
  return c;
}
function vttRegion(s, text) {
  for (const w of text.split(/[ \t\f\n]+/)) {
    const i = w.indexOf(':');
    if (i < 1 || i === w.length - 1) continue;
    const key = w.slice(0, i), v = w.slice(i + 1), pair = v.split(',').map(vttPart);
    if (key === 'id') s.name = v;
    else if (key === 'width') s.width = vttPart(v) ?? s.width;
    else if (key === 'lines') { if (/^\d+$/.test(v)) s.lines = +v >>> 0; } else if (key === 'regionanchor') { if (pair.length === 2 && !pair.includes(null)) [s.ax, s.ay] = pair; } else if (key === 'viewportanchor') { if (pair.length === 2 && !pair.includes(null)) [s.vx, s.vy] = pair; } else if (key === 'scroll' && v === 'up') s.scroll = 'up';
  }
}

// ---- the text of a cue (6.4, 6.5)

const vttText = (t) => t.replace(/&(?:#[0-9]+|#[xX][0-9a-fA-F]+|[a-zA-Z][a-zA-Z0-9]*);?/g, (x) => { const d = (S(win).vttInert ??= document.implementation.createHTMLDocument('')).body; d.innerHTML = x; return d.textContent; });
const VTT_TAGS = { c: 'span', i: 'i', b: 'b', u: 'u', ruby: 'ruby', rt: 'rt', v: 'span', lang: 'span' };
function cueNodes(text) {
  const out = document.createDocumentFragment(), open = [{ name: '', node: out }];
  const top = () => open[open.length - 1];
  for (const [, tag, plain] of text.matchAll(/<([^>]*)(?:>|$)|([^<]+)/g)) {
    if (plain !== undefined) { top().node.append(vttText(plain)); continue; }
    if (tag[0] === '/') {
      const name = tag.slice(1);
      if (open.length > 1 && name === top().name) open.pop(); else if (name === 'ruby' && top().name === 'rt') open.splice(-2);
      continue;
    }
    if (/^[0-9]/.test(tag)) {
      const m = VTT_TIME.exec(tag);
      if (m && m[0] === tag) { const p = (n, w) => `${n}`.padStart(w, '0'); top().node.append(document.createProcessingInstruction('timestamp', `${p(+(m[1] ?? 0), 2)}:${m[2]}:${m[3]}.${m[4]}`)); }
      continue;
    }
    const [, head, note] = /^([^ \t\n\f]*)([^]*)$/.exec(tag), [name, ...classes] = head.split('.');
    if (!Object.hasOwn(VTT_TAGS, name) || (name === 'rt' && top().name !== 'ruby')) continue;
    const e = document.createElement(VTT_TAGS[name]), list = classes.filter((x) => x !== ''), said = vttText(note).replace(/[ \t\n\f\r]+/g, ' ').replace(/^ | $/g, '');
    if (name === 'v') e.setAttribute('title', said); else if (name === 'lang') e.setAttribute('lang', said);
    if (list.length) e.setAttribute('class', list.join(' '));
    top().node.append(e);
    open.push({ name, node: e });
  }
  if (text === '') out.append(document.createTextNode(''));
  return out;
}
