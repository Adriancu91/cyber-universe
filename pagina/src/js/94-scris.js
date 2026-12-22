// Writing straight into the page: `contenteditable` and `designMode` (HTML 6.8), InputEvent (Input Events 2), `execCommand`
// (the "execCommand" draft, in its simple parts), copy / cut / paste by key and by command, selecting text with the mouse.

// ---- where one can write

const editWord = (id) => { const v = hAttr(id, 'contenteditable'); if (v === null) return null; const t = lower(v); return t === '' || t === 'true' ? 'true' : t === 'false' ? 'false' : t === 'plaintext-only' ? t : null; };
/** The editing host around a node (state): the outermost element that is written in together with it, or null. */
function editHost(id) {
  const host = hostAround(id);
  if (host === null) return null;
  const at = hKind(id) === ELEMENT ? id : hParent(id);
  return at !== null && hKind(at) === ELEMENT && maybeInert(S(wrap(at))) ? null : host;
}
function hostAround(id) {
  let host = null;
  for (let n = id; n !== null; n = hParent(n)) {
    if (hKind(n) !== ELEMENT) continue;
    const w = hName(n)[0] === HTML ? editWord(n) : null;
    if (w === 'false') return host === null ? null : S(wrap(host));
    if (w !== null) host = n;
    else if (host !== null) return S(wrap(host));
  }
  if (host !== null) return S(wrap(host));
  const d = S(wrap(hOwner(id)));
  return d.design === 'on' && hContains(d.id, id) ? S(d.self.body ?? d.self.documentElement) : null;
}
const onlyPlain = (host) => editWord(host.id) === 'plaintext-only';
/** What is written in now: { host, range (state), sel }, or null. */
function editing(d) {
  const sel = d.view ? d.self.getSelection() : null, r = sel && S(sel).range;
  if (!r) return null;
  const range = R(r), host = editHost(range.sc);
  if (!host || (range.ec !== range.sc && editHost(range.ec) !== host)) return null;
  const e = { host, range, sel: S(sel), d };
  // Between two blocks nothing is written: the caret belongs to the end of the one before it.
  if (range.sc === range.ec && range.so === range.eo && !isText(range.sc)) {
    const l = hChildren(range.sc), a = l[range.so - 1], b = l[range.so], at = a !== undefined && isBlock(a) ? a : b !== undefined && isBlock(b) && (a === undefined || isLayout(a)) ? b : null;
    if (at !== null && nameOf(at) !== 'hr') { const back = at === a, x = endLeaf(at, back); if (x === null) caretTo(e, at, 0); else if (isText(x)) caretTo(e, x, back ? hData(x).length : 0); else caretTo(e, hParent(x), indexOf_(x) + (back && nameOf(x) !== 'br' ? 1 : 0)); }
  }
  return e;
}
const caretTo = (e, n, i) => { e.sel.range = newRange(n, i, n, i); e.sel.backward = false; e.range = R(e.sel.range); };

/** A place to write got the focus: the caret goes there, if it is not there already. */
function caretInside(s, d) {
  const host = editHost(s.id), sel = d.view && S(d.self.getSelection());
  if (host !== s || !sel || (sel.range && editHost(R(sel.range).sc) === host)) return;
  const l = endLeaf(s.id, false), at = l === null ? [s.id, 0] : isText(l) ? [l, 0] : [hParent(l), indexOf_(l)];
  sel.range = newRange(at[0], at[1], at[0], at[1]); sel.backward = false;
}

// ---- beforeinput, input

const frozenRange = (r) => new StaticRange({ startContainer: wrap(r.sc), startOffset: r.so, endContainer: wrap(r.ec), endOffset: r.eo });
/** The same range with its ends in the texts next to them, where there are any. */
function inLetters(r) {
  const at = (n, i, back) => { if (isText(n)) return [n, i]; const c = hChildren(n)[back ? i - 1 : i]; return c !== undefined && isText(c) ? [c, back ? hData(c).length : 0] : [n, i]; };
  const alone = r.sc === r.ec && r.so === r.eo, end = at(r.ec, r.eo, true), start = alone ? end : at(r.sc, r.so, false);
  return { sc: start[0], so: start[1], ec: end[0], eo: end[1] };
}
/** `textInput`, the older form of `beforeinput`: the text editors of many sites go by it. false = the page did not want it. */
const tellText = (s, text) => dispatch(s, s.self, inputEvent(TextEvent, 'textInput', { bubbles: true, cancelable: true, composed: true, view: inputView, data: text }));
/** Runs `change` between `beforeinput` and `input`; false = the page did not want it. */
function edited(e, inputType, data, change, { transfer = null, quiet = false, range = e.range, cancelable = true, written = data } = {}) {
  const tell = (type, can) => {
    const ev = inputEvent(InputEvent, type, { bubbles: true, cancelable: can, composed: true, inputType, data, dataTransfer: transfer });
    if (can && range) S(ev).ranges = [frozenRange(inputType.startsWith('delete') ? range : inLetters(range))];
    const ok = dispatch(e.host, e.host.self, ev);
    S(ev).ranges = null;
    return ok;
  };
  if (!quiet && !tell('beforeinput', cancelable)) return false;
  const text = inputType === 'insertText' ? data : inputType === 'insertFromPaste' ? written : inputType === 'insertLineBreak' || inputType === 'insertParagraph' ? '\n' : null;
  if (!quiet && text && !tellText(e.host, text)) return false;
  if (!connected(e.host)) return false;
  const now = editing(e.d);
  if (!now || now.host !== e.host) return false;
  Object.assign(e, now);
  remember(e, inputType === 'insertText' && data !== ' ' ? inputType : '');
  change(e);
  if (e.host.undo) e.host.undo.now = e.host.self.innerHTML;
  // (Ctrl+B with nothing selected says only how the next letters will look.)
  if (!(inputType.startsWith('format') && e.range.sc === e.range.ec && e.range.so === e.range.eo)) tell('input', false);
  return true;
}

// ---- the tree being written

const BLOCK_NAMES = new Set(('address article aside blockquote body center dd details dialog dir div dl dt fieldset figcaption figure footer form h1 h2 h3 h4 h5 h6 header hgroup hr html '
  + 'li main menu nav ol p pre section summary table tbody td tfoot th thead tr ul').split(' '));
const isBlock = (id) => hKind(id) === ELEMENT && hName(id)[0] === HTML && BLOCK_NAMES.has(hName(id)[2]);
const CELLS = new Set(['td', 'th', 'caption']);
const blockAround = (host, id) => { for (let n = id; n !== null; n = hParent(n)) if (n === host.id || isBlock(n)) return n; return host.id; };
/** The same by how it is shown: what is put in a row or in a table of boxes is a block too, whatever its name. */
const shownBlock = (host, id) => { for (let n = id; n !== null; n = hParent(n)) { if (n === host.id) return n; if (hKind(n) !== ELEMENT) continue; const up = hParent(n); if (/^(?:block|flex|grid|table|list-item|flow-root|table-c)/.test(displayOf(n)) || (up !== null && hKind(up) === ELEMENT && /^(?:inline-)?(?:flex|grid)$/.test(displayOf(up)))) return n; } return host.id; };
const around = (e, id) => (e.seen ? shownBlock : blockAround)(e.host, id);
const nameOf = (id) => (hKind(id) === ELEMENT ? hName(id)[2] : '');
const indexOf_ = (id) => { let i = 0; for (let n = hPrev(id); n !== null; n = hPrev(n)) i++; return i; };
const newTag = (e, name) => S(htmlElementLike(e.host.self, name));
const placeBefore = (parent, id, before) => wrap(parent).insertBefore(wrap(id), before === null ? null : wrap(before));
const takeAway = (id) => removeNode(S(wrap(id)));
const VOID_ONES = new Set(['br', 'img', 'hr', 'input', 'video', 'audio', 'canvas', 'iframe', 'embed', 'object', 'select', 'textarea', 'button']);
const keepsSpaces = (id) => { const p = hKind(id) === ELEMENT ? id : hParent(id); return p !== null && /^(?:pre|break-spaces)/.test(hStyle(p, 'white-space') ?? ''); };
/** Text that only lays out the source, between blocks. */
const isLayout = (id) => isText(id) && /^[\t\n\r ]*$/.test(hData(id)) && !keepsSpaces(id) && (hPrev(id) === null || isBlock(hPrev(id)) || hNext(id) === null || isBlock(hNext(id)));
/** Is there something in here that the user sees? */
function hasContent(id) {
  if (isText(id)) return hData(id) !== '' && !isLayout(id);
  if (hKind(id) !== ELEMENT) return false;
  if (VOID_ONES.has(nameOf(id)) || isIsland(id)) return true;
  return hChildren(id).some(hasContent);
}
/** An empty block keeps a <br>, so that it has a line. */
function keepOpen(e, block) { if (!hasContent(block) && !['ul', 'ol', 'table', 'tr', 'tbody'].includes(nameOf(block))) { for (const c of hChildren(block)) if (isText(c)) takeAway(c); const br = newTag(e, 'br'); let in_ = block; while (hFirst(in_) !== null && hKind(hFirst(in_)) === ELEMENT && !VOID_ONES.has(nameOf(hFirst(in_)))) in_ = hFirst(in_); placeBefore(in_, br.id, null); return in_; } return null; }
/** The next (or the one before) text or single thing in the host, in the order of the page. */
function leafFrom(host, id, index, back) {
  let n = id;
  if (hKind(id) === ELEMENT) { const l = hChildren(id), c = back ? l[index - 1] : l[index]; if (c !== undefined) n = c; else n = null; if (n !== null) return endLeaf(n, back) ?? leafAfter(host, n, back); return leafAfter(host, id, back); }
  return leafAfter(host, n, back);
}
/** A piece in what is written that cannot be written in itself (the name of somebody, in many editors): it is one thing, like a letter. */
const isIsland = (id) => hAttr(id, 'contenteditable') !== null && editWord(id) === 'false' && hParent(id) !== null && editHost(hParent(id)) !== null;
const isLeaf = (id) => (isText(id) ? hData(id) !== '' && !isLayout(id) : hKind(id) === ELEMENT && (VOID_ONES.has(nameOf(id)) || isIsland(id)));
function endLeaf(id, back) { if (isLeaf(id)) return id; const l = hChildren(id); if (back) l.reverse(); for (const c of l) { const x = endLeaf(c, back); if (x !== null) return x; } return null; }
function leafAfter(host, id, back) {
  for (let n = id; n !== null && n !== host.id; n = hParent(n)) for (let x = back ? hPrev(n) : hNext(n); x !== null; x = back ? hPrev(x) : hNext(x)) { const l = endLeaf(x, back); if (l !== null) return l; }
  return null;
}
const dataOf = (id) => S(wrap(id)).self;
/** Takes out what is selected; blocks that were only cut at their ends become one. */
function cutRange(e) {
  const r = e.range;
  if (r.sc === r.ec && r.so === r.eo) return;
  const a = blockAround(e.host, r.sc), b = blockAround(e.host, r.ec), start = [r.sc, r.so], end = r.ec;
  deleteContents(r);
  const [n, i] = hContains(e.host.id, start[0]) ? start : [r.sc, r.so];
  if (a !== b && hContains(e.host.id, b) && hContains(e.host.id, a) && a !== e.host.id && b !== e.host.id && !hContains(b, a) && !CELLS.has(nameOf(a)) && !CELLS.has(nameOf(b))) joinBlocks(e, a, b, n, i);
  else {
    caretTo(e, n, Math.min(i, nodeLength(n))); cleanPoint(e);
    // What the cut has emptied at its other end goes too, and a space left at the end of a line is still seen.
    for (let x = isText(end) ? hParent(end) : end; x !== null && x !== e.host.id && hContains(e.host.id, x) && !isBlock(x) && !hasContent(x) && !VOID_ONES.has(nameOf(x)) && !hContains(x, e.range.sc);) { const up = hParent(x); takeAway(x); x = up; }
    let { sc: l, so: k } = e.range;
    if (!isText(l) && k > 0 && isText(hChildren(l)[k - 1])) { l = hChildren(l)[k - 1]; k = hData(l).length; }
    if (isText(l) && k > 0 && k === hData(l).length && hData(l)[k - 1] === ' ' && !keepsSpaces(l) && leafAfterInBlock(e, l) === null) { dataOf(l).replaceData(k - 1, 1, '\u00a0'); caretTo(e, l, k); }
  }
}
/** The caret does not stay in an empty text. */
function cleanPoint(e) {
  const { sc: n, so: i } = e.range;
  if (!isText(n)) { const c = hChildren(n)[i - 1]; if (c !== undefined && isText(c) && hData(c) !== '') caretTo(e, c, hData(c).length); } else if (hData(n) === '' && n !== e.host.id) { const p = hParent(n), at = indexOf_(n); takeAway(n); caretTo(e, p, at); }
  let p = e.range.sc;
  if (isText(p)) p = hParent(p);
  // Elements that only gave a look to the text go with it.
  while (p !== e.host.id && !isBlock(p) && !hasContent(p) && hParent(p) !== null && !VOID_ONES.has(nameOf(p))) { const up = hParent(p), at = indexOf_(p); takeAway(p); caretTo(e, up, at); p = up; }
  const block = blockAround(e.host, e.range.sc), at = keepOpen(e, block);
  if (at !== null) caretTo(e, at, 0);
}
function joinBlocks(e, into, from, n, i) {
  const last = hLast(into);
  if (last !== null && nameOf(last) === 'br') { if (!isText(n) && n === into && i >= hChildCount(into)) i--; takeAway(last); }
  for (const c of hChildren(from)) if (!(nameOf(c) === 'br' && hChildCount(from) === 1)) placeBefore(into, c, null);
  for (const c of hChildren(from)) if (nameOf(c) === 'br') takeAway(c);
  for (let x = from; x !== null && x !== e.host.id && !hasContent(x) && !hContains(x, into);) { const up = hParent(x); takeAway(x); x = up; }
  caretTo(e, n, Math.min(i, nodeLength(n)));
  cleanPoint(e);
}
function putText(e, text) {
  cutRange(e);
  let { sc: n, so: i } = e.range;
  if (!isText(n)) {
    const l = hChildren(n), before = l[i - 1], after = l[i];
    if (before !== undefined && isText(before)) { n = before; i = hData(before).length; } else if (after !== undefined && isText(after)) { n = after; i = 0; } else {
      const t = document.createTextNode('');
      wrap(hOwner(e.host.id)).adoptNode(t);
      placeBefore(n, S(t).id, after ?? null);
      // The line that kept the block open is not needed now.
      if (after !== undefined && nameOf(after) === 'br' && leafAfterInBlock(e, after) === null) takeAway(after);
      n = S(t).id; i = 0;
    }
  }
  const el = dataOf(n);
  let t = text;
  if (!keepsSpaces(n)) {
    const old = hData(n), before = old.slice(0, i), after = old.slice(i);
    if (t.startsWith(' ') && (before === '' || /[ \u00a0]$/.test(before) && !/\u00a0$/.test(before) || after === '')) t = `\u00a0${t.slice(1)}`;
    if (!/^[ \u00a0]/.test(t) && /[^ \u00a0]\u00a0$/.test(before)) el.replaceData(i - 1, 1, ' ');
  }
  el.replaceData(i, 0, t);
  caretTo(e, n, i + t.length);
  if (e.d.typing) { const list = e.d.typing; e.d.typing = null; for (const [tag, on] of list) { e.sel.range = newRange(n, i, n, i + t.length); e.range = R(e.sel.range); dress(e, tag, on); } const r = e.range; caretTo(e, r.ec, r.eo); }
}
const leafAfterInBlock = (e, id) => { const l = leafAfter(e.host, id, false); return l !== null && blockAround(e.host, l) === blockAround(e.host, id) ? l : null; };
function putLine(e) {
  cutRange(e);
  let { sc: n, so: i } = e.range;
  if (isText(n)) {
    if (keepsSpaces(n)) { const el = dataOf(n), end = i === hData(n).length && leafAfterInBlock(e, n) === null && !hData(n).endsWith('\n'); el.replaceData(i, 0, end ? '\n\n' : '\n'); caretTo(e, n, i + 1); return; }
    if (i === 0) { i = indexOf_(n); n = hParent(n); } else { if (i < hData(n).length) dataOf(n).splitText(i); i = indexOf_(n) + 1; n = hParent(n); }
  }
  const br = newTag(e, 'br'), after = hChildren(n)[i] ?? null;
  placeBefore(n, br.id, after);
  if (leafAfterInBlock(e, br.id) === null) placeBefore(n, newTag(e, 'br').id, hNext(br.id));
  caretTo(e, n, i + 1);
}
const SEPARATORS = new Set(['div', 'p']);
/** The line around the caret that no block holds gets one of its own. */
function holdLine(e, tag) {
  let { sc: n, so: i } = e.range;
  const block = blockAround(e.host, n);
  if (block !== e.host.id && !(CELLS.has(nameOf(block)))) return block;
  let top = n;
  if (n === block) top = hChildren(n)[i] ?? hLast(n); else while (hParent(top) !== block) top = hParent(top);
  const box = newTag(e, tag);
  if (top === null) { placeBefore(block, box.id, null); keepOpen(e, box.id); caretTo(e, box.id, 0); return box.id; }
  let a = top, b = top;
  if (isBlock(top)) { placeBefore(block, box.id, n === block && i < hChildCount(block) ? top : null); keepOpen(e, box.id); caretTo(e, box.id, 0); return box.id; }
  while (hPrev(a) !== null && !isBlock(hPrev(a)) && nameOf(hPrev(a)) !== 'br') a = hPrev(a);
  while (nameOf(b) !== 'br' && hNext(b) !== null && !isBlock(hNext(b))) b = hNext(b);
  const before = indexOf_(a), point = n === block ? [box.id, i - before] : [n, i];
  placeBefore(block, box.id, a);
  for (let x = a; x !== null;) { const next = x === b ? null : hNext(x); placeBefore(box.id, x, null); x = next; }
  caretTo(e, ...point);
  return box.id;
}
function putParagraph(e) {
  cutRange(e);
  const sep = e.d.separator ?? 'div';
  let block = holdLine(e, sep);
  // A list is left from an empty line.
  if (nameOf(block) === 'li' && !hasContent_(block)) { const list = hParent(block), up = hParent(list), last = hNext(block) === null; if (last && ['ul', 'ol'].includes(nameOf(list))) { const box = newTag(e, nameOf(up) === 'li' ? 'li' : sep); placeBefore(nameOf(up) === 'li' ? hParent(up) : up, box.id, hNext(nameOf(up) === 'li' ? up : list)); takeAway(block); if (!hasContent(list)) takeAway(list); keepOpen(e, box.id); caretTo(e, box.id, 0); return; } }
  const inLi = hParent(block);
  if (nameOf(inLi) === 'li' && SEPARATORS.has(nameOf(block)) && hChildCount(inLi) === 1) block = inLi;
  const { sc: n, so: i } = e.range, rest = newRange(n, i, block, hChildCount(block)), tail = takeContents(R(rest), true);
  const name = nameOf(block), atEnd = !hChildren(tail.id).some(hasContent), fresh = atEnd && (/^h[1-6]$/.test(name) || name === 'dt') ? newTag(e, name === 'dt' ? 'dd' : sep) : S(wrap(block).cloneNode(false));
  dropAttr(fresh, null, 'id');
  for (const c of hChildren(tail.id)) placeBefore(fresh.id, c, null);
  placeBefore(hParent(block), fresh.id, hNext(block));
  keepOpen(e, block);
  let at = keepOpen(e, fresh.id), i0 = 0;
  if (at === null) { at = fresh.id; const l = endLeaf(at, false); if (l !== null && isText(l)) at = l; else if (l !== null) { at = hParent(l); i0 = indexOf_(l); } }
  caretTo(e, at, i0);
}
const hasContent_ = (id) => hChildren(id).some((c) => (nameOf(c) === 'br' ? false : hasContent(c)));
const letters = (t, i, back) => { const c = back ? t.codePointAt(i - 2) : t.codePointAt(i); return c !== undefined && c > 0xffff ? 2 : 1; };
/** What Backspace (or Delete) takes when nothing is selected: a range, or null. */
function nextBit(e, back, word) {
  const { sc: n, so: i } = e.range;
  if (isText(n)) {
    const t = hData(n);
    if (back ? i > 0 : i < t.length) {
      if (word) return wordBit(e, back, n, i);
      const k = letters(t, i, back);
      return back ? newRange(n, Math.max(0, i - k), n, i) : newRange(n, i, n, Math.min(t.length, i + k));
    }
  }
  const l = leafFrom(e.host, n, i, back);
  if (l === null) return null;
  const here = around(e, n), there = around(e, l);
  if (here !== there) {
    const end = isText(l) ? [l, back ? hData(l).length : 0] : [hParent(l), indexOf_(l) + (back ? 1 : 0)];
    return back ? newRange(end[0], end[1], n, i) : newRange(n, i, end[0], end[1]);
  }
  if (isText(l) && word) return wordBit(e, back, l, back ? hData(l).length : 0);
  if (isText(l)) { const t = hData(l), k = letters(t, back ? t.length : 0, back); return back ? newRange(l, t.length - k, l, t.length) : newRange(l, 0, l, k); }
  const p = hParent(l), at = indexOf_(l);
  // (The line that keeps a block open, at its end, is nothing.)
  if (!back && nameOf(l) === 'br' && leafAfterInBlock(e, l) === null) { const next = leafAfter(e.host, l, false); if (next === null) return null; return newRange(n, i, isText(next) ? next : hParent(next), isText(next) ? 0 : indexOf_(next)); }
  return newRange(p, at, p, at + 1);
}
const WORDS = (() => {
  const one = String.raw`(?:(?:[\p{L}\p{N}\p{M}_]|(?<=\p{L})['\u2019](?=\p{L})|(?<=\p{N})[.,](?=\p{N}))+|(?:(?!(?<=\p{L})['\u2019](?=\p{L})|(?<=\p{N})[.,](?=\p{N}))[^\p{L}\p{N}\p{M}_\s])+)`, r = (t) => new RegExp(t, 'u');
  return { on: r(String.raw`^\s*${one}|^\s+`), back: r(String.raw`${one}\s*$|\s+$`), pre: r(String.raw`^[^\S\n]*(?:\n|${one})|^[^\S\n]+`), preBack: r(String.raw`(?<=\n|^)[^\S\n]+$|${one}[^\S\n]*$|\n$|\s+$`) };
})();
/** The word before (or after) a place in a text, also when it is written in several pieces (`wo<b>rld</b>`). */
function wordBit(e, back, n, i) {
  const block = around(e, n), t = hData(n), list = [[n, back ? t.slice(0, i) : t.slice(i)]];
  let all = list[0][1];
  // (Letters and digits are a word, also with `'` between letters and `.` or `,` between digits; what stands between words, one after another, is a step of its own.)
  const pre = /^(?:pre|break)/.test(whiteSpace(hParent(n))), rule = pre ? (back ? WORDS.preBack : WORDS.pre) : back ? WORDS.back : WORDS.on;
  const find = () => rule.exec(all)?.[0].length ?? 1;
  // (As long as it reaches the end of what is known, more is looked at.)
  for (let l = n; find() >= all.length; ) {
    l = leafAfter(e.host, l, back);
    if (l === null || !isText(l) || around(e, l) !== block) break;
    list.push([l, hData(l)]); all = back ? hData(l) + all : all + hData(l);
  }
  let k = find(), at = [n, i];
  for (const [l, x] of list) { const part = k < x.length ? k : x.length; at = [l, back ? x.length - part : (l === n ? i : 0) + part]; k -= part; if (k <= 0) break; }
  return back ? newRange(at[0], at[1], n, i) : newRange(n, i, at[0], at[1]);
}
function cutBit(e, r) { e.sel.range = r; e.range = R(r); cutRange(e); }
function eraseNow(e, back, word = false) {
  const { range: r } = e;
  const bit = r.sc === r.ec && r.so === r.eo ? nextBit(e, back, word) : null;
  if (r.sc === r.ec && r.so === r.eo) { if (bit === null) return leaveBlock(e, back); cutBit(e, bit); } else cutRange(e);
}
/** At the very start: the block becomes a plain line. */
function leaveBlock(e, back) {
  if (!back) return;
  const b = blockAround(e.host, e.range.sc);
  if (nameOf(b) === 'li') listOff(e, [b]);
}

// ---- what is selected, line by line

function blocksIn(e) {
  const { range: r } = e, out = [];
  const add = (id) => { if (!out.includes(id)) out.push(id); };
  if (r.sc === r.ec && r.so === r.eo) { add(holdLine(e, e.d.separator ?? 'div')); return out; }
  for (const id of chosenTexts(e, false)) {
    let b = blockAround(e.host, id);
    if (b === e.host.id) { const keep = newRange(r.sc, r.so, r.ec, r.eo); const x = { ...e, range: R(newRange(id, 0, id, 0)), sel: { range: null } }; b = holdLine(x, e.d.separator ?? 'div'); e.sel.range = keep; e.range = R(keep); }
    add(b);
  }
  return out;
}
/** The texts that are selected; with `split`, cut so that they are selected whole. */
function chosenTexts(e, split) {
  const r = e.range, out = [];
  if (split && isText(r.ec) && r.eo < hData(r.ec).length && r.eo > 0) dataOf(r.ec).splitText(r.eo);
  if (split && isText(r.sc) && r.so > 0 && r.so < hData(r.sc).length) { const same = r.sc === r.ec, end = r.eo, t = dataOf(r.sc).splitText(r.so); if (same) { e.sel.range = newRange(S(t).id, 0, S(t).id, end - hData(r.sc).length < 0 ? hData(S(t).id).length : Math.min(hData(S(t).id).length, hData(S(t).id).length)); } else e.sel.range = newRange(S(t).id, 0, e.range.ec, e.range.eo); e.range = R(e.sel.range); }
  const q = e.range;
  for (const id of hElementsAndTexts(e.host.id)) {
    if (!isText(id) || hData(id) === '' || isLayout(id)) continue;
    if (comparePoints(id, hData(id).length, q.sc, q.so) === 1 && comparePoints(id, 0, q.ec, q.eo) === -1) out.push(id);
  }
  return out;
}
function hElementsAndTexts(top) { const out = [], go = (id) => { for (const c of hChildren(id)) { out.push(c); if (hKind(c) === ELEMENT) go(c); } }; go(top); return out; }

// ---- looks: bold, color …

const LOOKS = {
  __proto__: null,
  bold: { tag: 'b', same: ['b', 'strong'], css: 'font-weight', on: 'bold', has: (v) => v === 'bold' || parseInt(v, 10) >= 600 },
  italic: { tag: 'i', same: ['i', 'em'], css: 'font-style', on: 'italic', has: (v) => v === 'italic' || v === 'oblique' },
  underline: { tag: 'u', same: ['u', 'ins'], css: 'text-decoration', on: 'underline' },
  strikethrough: { tag: 'strike', same: ['s', 'strike', 'del'], css: 'text-decoration', on: 'line-through' },
  subscript: { tag: 'sub', same: ['sub'], not: 'superscript' }, superscript: { tag: 'sup', same: ['sup'], not: 'subscript' },
};
const VALUES = { __proto__: null, forecolor: ['color', 'color'], backcolor: [null, 'background-color'], hilitecolor: [null, 'background-color'], fontname: ['face', 'font-family'], fontsize: ['size', 'font-size'] };
const SIZES = ['', 'x-small', 'small', 'medium', 'large', 'x-large', 'xx-large', 'xxx-large'];
const looksAt = (e, id, look) => { for (let n = id; n !== null && n !== hParent(e.host.id); n = hParent(n)) if (hKind(n) === ELEMENT) { if (look.same.includes(nameOf(n))) return n; const v = look.css && hAttr(n, 'style') !== null ? wrap(n).style.getPropertyValue(look.css) : ''; if (v && (look.has ? look.has(v) : v.includes(look.on))) return n; if (v && look.has && isBlock(n) === false) return null; } return null; };
/** Puts a look on one text, or takes it off it. */
function dressText(e, id, look, on) {
  const has = looksAt(e, id, look);
  if (on) { if (has === null) wrapIn(id, newTag(e, look.tag)); return; }
  for (let at = has; at !== null; at = looksAt(e, id, look)) {
    if (at === e.host.id || hContains(id, at)) return;
    undress(e, id, at, look);
  }
}
const wrapIn = (id, box) => { placeBefore(hParent(id), box.id, id); placeBefore(box.id, id, null); return box; };
/** Splits `at` around the text, so that the piece with it can lose the look. */
function undress(e, id, at, look) {
  let top = id;
  while (hParent(top) !== at) top = hParent(top);
  const el = wrap(at), parent = hParent(at), before = hChildren(at).filter((c) => hNext(c) !== null && before_(c, top)), after = [];
  for (let x = hNext(top); x !== null; x = hNext(x)) after.push(x);
  if (before.length) { const b = S(el.cloneNode(false)); placeBefore(parent, b.id, at); for (const c of before) placeBefore(b.id, c, null); }
  if (after.length) { const a = S(el.cloneNode(false)); placeBefore(parent, a.id, hNext(at)); for (const c of after) placeBefore(a.id, c, null); }
  if (look.same.includes(nameOf(at))) { for (const c of hChildren(at)) placeBefore(parent, c, at); takeAway(at); } else { el.style.removeProperty(look.css); if (nameOf(at) === 'span' && (hAttr(at, 'style') ?? '') === '') { for (const c of hChildren(at)) placeBefore(parent, c, at); takeAway(at); } }
}
const before_ = (a, b) => { for (let x = hPrev(b); x !== null; x = hPrev(x)) if (x === a) return true; return false; };
function dress(e, name, on) {
  const look = LOOKS[name], list = chosenTexts(e, true);
  if (on && look.not) for (const id of list) dressText(e, id, LOOKS[look.not], false);
  for (const id of list) dressText(e, id, look, on);
  if (list.length) selectTexts(e, list);
}
function selectTexts(e, list) { const last = list[list.length - 1]; e.sel.range = newRange(list[0], 0, last, hData(last).length); e.range = R(e.sel.range); }
function lookState(e, name) {
  const look = LOOKS[name], r = e.range, pending = e.d.typing?.get(name);
  if (pending !== undefined) return pending;
  if (r.sc === r.ec && r.so === r.eo) return looksAt(e, r.sc, look) !== null;
  const l = chosenTexts(e, false);
  return l.length > 0 && l.every((id) => looksAt(e, id, look) !== null);
}

// ---- lists

function listOff(e, blocks) {
  for (const li of blocks) {
    const list = hParent(li), up = hParent(list), el = wrap(list);
    const after = [];
    for (let x = hNext(li); x !== null; x = hNext(x)) after.push(x);
    if (after.length) { const rest = S(el.cloneNode(false)); placeBefore(up, rest.id, hNext(list)); for (const c of after) placeBefore(rest.id, c, null); }
    if (['ul', 'ol'].includes(nameOf(up))) placeBefore(up, li, hNext(list));
    else { const box = newTag(e, e.d.separator ?? 'div'), keep = e.sel.range, p = R(keep), point = [p.sc === li ? box.id : p.sc, p.so, p.ec === li ? box.id : p.ec, p.eo]; placeBefore(up, box.id, hNext(list)); for (const c of hChildren(li)) placeBefore(box.id, c, null); takeAway(li); e.sel.range = newRange(...point); e.range = R(e.sel.range); }
    if (!hChildren(list).some((c) => nameOf(c) === 'li')) takeAway(list);
  }
}
function makeList_(e, tag) {
  const keep = () => { const p = e.range; return [p.sc, p.so, p.ec, p.eo]; };
  const blocks = blocksIn(e), lis = blocks.map((b) => { for (let n = b; n !== null && n !== e.host.id; n = hParent(n)) if (nameOf(n) === 'li') return n; return null; });
  if (lis.every((l) => l !== null && nameOf(hParent(l)) === tag)) { listOff(e, [...new Set(lis)]); return; }
  let list = null;
  for (const [i, b] of blocks.entries()) {
    const li = lis[i], point = keep();
    if (li !== null) { const old = hParent(li); if (nameOf(old) !== tag) { const n = newTag(e, tag); placeBefore(hParent(old), n.id, old); for (const c of hChildren(old)) placeBefore(n.id, c, null); takeAway(old); e.sel.range = newRange(...point); e.range = R(e.sel.range); } continue; }
    if (list === null || hNext(list.id) !== b) { const prev = hPrev(b); if (prev !== null && nameOf(prev) === tag) list = S(wrap(prev)); else { list = newTag(e, tag); placeBefore(hParent(b), list.id, b); } }
    const item = newTag(e, 'li');
    placeBefore(list.id, item.id, null);
    if (SEPARATORS.has(nameOf(b))) { for (const c of hChildren(b)) placeBefore(item.id, c, null); takeAway(b); } else placeBefore(item.id, b, null);
    e.sel.range = newRange(point[0] === b ? item.id : point[0], point[1], point[2] === b ? item.id : point[2], point[3]); e.range = R(e.sel.range);
  }
}

// ---- undo: the content of the host before each change

function remember(e, kind = '') {
  const h = (e.host.undo ??= { back: [], forward: [] }), t = e.host.self.innerHTML;
  // (Letters written one after another are taken back together.)
  const now = hNow(), goesOn = kind === 'insertText' && h.kind === kind && now - h.at < 2000 && h.now === t;
  h.kind = kind; h.at = now;
  if (goesOn) { h.forward.length = 0; return; }
  if (h.back[h.back.length - 1] !== t) { h.back.push(t); if (h.back.length > 100) h.back.shift(); }
  h.forward.length = 0;
}
function travel(e, from, to) {
  const h = e.host.undo, t = h?.[from].pop();
  if (t === undefined) return false;
  h[to].push(e.host.self.innerHTML);
  e.host.self.innerHTML = t;
  const l = endLeaf(e.host.id, true);
  if (l !== null && isText(l)) caretTo(e, l, hData(l).length); else caretTo(e, e.host.id, hChildCount(e.host.id));
  return true;
}

// ---- execCommand

/** Each command: { type = inputType, run(e, value), state(e), value(e), any = works without a place to write, data = its value goes to the event }. */
const EDITS = {
  __proto__: null,
  inserttext: { type: 'insertText', data: true, run: (e, v) => { if (v === '') return false; for (const [i, l] of v.split('\n').entries()) { if (i) if (onlyPlain(e.host)) putLine(e); else putParagraph(e); if (l !== '' || !i) putText(e, l); } } },
  inserthtml: { type: 'insertHTML', run(e, v) { if (onlyPlain(e.host)) return false; putHtml(e, v); } },
  insertparagraph: { type: 'insertParagraph', run: putParagraph }, insertlinebreak: { type: 'insertLineBreak', run: putLine },
  delete: { type: 'deleteContentBackward', run: (e) => eraseNow(e, true) }, forwarddelete: { type: 'deleteContentForward', run: (e) => eraseNow(e, false) },
  formatblock: { type: 'formatBlock', run(e, v) { const t = lower(v.replace(/^<|>$/g, '')); if (!/^(?:address|article|aside|blockquote|dd|div|dl|dt|footer|h[1-6]|header|hgroup|main|nav|p|pre|section)$/.test(t)) return false; for (const b of blocksIn(e)) renameBlock(e, b, t); }, value: (e) => { const t = nameOf(blockAround(e.host, e.range.sc)); return e.range.sc === e.host.id || blockAround(e.host, e.range.sc) === e.host.id ? '' : t; } },
  insertorderedlist: { type: 'insertOrderedList', run: (e) => makeList_(e, 'ol'), state: (e) => inList(e, 'ol') }, insertunorderedlist: { type: 'insertUnorderedList', run: (e) => makeList_(e, 'ul'), state: (e) => inList(e, 'ul') },
  inserthorizontalrule: { type: 'insertHorizontalRule', run(e) { cutRange(e); putNode(e, newTag(e, 'hr')); } },
  insertimage: { type: 'insertImage', run(e, v) { if (v === '') return false; cutRange(e); const i = newTag(e, 'img'); changeAttr(i, null, null, 'src', v); putNode(e, i); } },
  createlink: { type: 'insertLink', run(e, v) { if (v === '') return false; for (const id of chosenTexts(e, true)) { let a = id; while (a !== e.host.id && nameOf(a) !== 'a') a = hParent(a); const l = a === e.host.id ? wrapIn(id, newTag(e, 'a')) : S(wrap(a)); changeAttr(l, null, null, 'href', v); } } },
  unlink: { type: '', run(e) { const l = new Set(); for (const id of [...chosenTexts(e, false), e.range.sc]) for (let a = id; a !== e.host.id && a !== null; a = hParent(a)) if (nameOf(a) === 'a') l.add(a); for (const a of l) { for (const c of hChildren(a)) placeBefore(hParent(a), c, a); takeAway(a); } } },
  indent: { type: 'formatIndent', run(e) { for (const b of blocksIn(e)) wrapIn(b, newTag(e, 'blockquote')); } },
  outdent: { type: 'formatOutdent', run(e) { for (const b of blocksIn(e)) { const p = hParent(b); if (nameOf(b) === 'li') listOff(e, [b]); else if (nameOf(p) === 'blockquote' && p !== e.host.id) { for (const c of hChildren(p)) placeBefore(hParent(p), c, p); takeAway(p); } } } },
  removeformat: { type: 'formatRemove', run(e) { const l = chosenTexts(e, true); for (const id of l) { for (const k in LOOKS) dressText(e, id, LOOKS[k], false); for (let p = hParent(id); p !== e.host.id && ['font', 'span', 'big', 'small', 'tt', 'code', 'mark'].includes(nameOf(p)); p = hParent(id)) undress(e, id, p, { same: [nameOf(p)] }); } if (l.length) selectTexts(e, l); } },
  selectall: { any: true, quiet: true, run(e, v, d) { const host = e?.host ?? S(d.self.body ?? d.self.documentElement); S(d.self.getSelection()).range = newRange(host.id, 0, host.id, hChildCount(host.id)); } },
  undo: { type: 'historyUndo', history: true, run: (e) => travel(e, 'back', 'forward'), can: (e) => !!e.host.undo?.back.length }, redo: { type: 'historyRedo', history: true, run: (e) => travel(e, 'forward', 'back'), can: (e) => !!e.host.undo?.forward.length },
  stylewithcss: { any: true, quiet: true, run(e, v, d) { d.withCss = lower(v) !== 'false'; }, state: (e, d) => !!d.withCss }, usecss: { any: true, quiet: true, run(e, v, d) { d.withCss = lower(v) === 'false'; } },
  defaultparagraphseparator: { any: true, quiet: true, run(e, v, d) { const t = lower(v); if (!SEPARATORS.has(t)) return false; d.separator = t; }, value: (e, d) => d.separator ?? 'div' },
  copy: { any: true, clip: 'copy' }, cut: { any: true, clip: 'cut' }, paste: { any: true, clip: 'paste' },
};
for (const k in LOOKS) {
  EDITS[k] = {
    type: `format${upper(k[0])}${k === 'strikethrough' ? 'trikeThrough' : k.slice(1)}`, state: (e) => lookState(e, k),
    run(e) { const on = !lookState(e, k), r = e.range; if (r.sc === r.ec && r.so === r.eo) { (e.d.typing ??= new Map()).set(k, on); return; } dress(e, k, on); },
  };
}
for (const k in VALUES) {
  const [attr, css] = VALUES[k];
  EDITS[k] = {
    type: { forecolor: 'formatFontColor', backcolor: 'formatBackColor', hilitecolor: 'formatBackColor', fontname: 'formatFontName', fontsize: '' }[k],
    run(e, v) {
      if (v === '') return false;
      const l = chosenTexts(e, true);
      for (const id of l) {
        const p = hParent(id), alone = hChildCount(p) === 1 && p !== e.host.id;
        if (attr && !e.d.withCss) { const f = alone && nameOf(p) === 'font' ? S(wrap(p)) : wrapIn(id, newTag(e, 'font')); changeAttr(f, null, null, attr, k === 'forecolor' ? hexColor(v) : v); } else (alone && nameOf(p) === 'span' ? wrap(p) : wrapIn(id, newTag(e, 'span')).self).style.setProperty(css, k === 'fontsize' ? SIZES[parseInt(v, 10)] ?? v : v);
      }
      if (l.length) selectTexts(e, l);
    },
    value(e) { const n = e.range.sc, p = isText(n) ? hParent(n) : n; return hStyle(p, css) ?? ''; },
  };
}
for (const [k, v] of [['left', 'left'], ['center', 'center'], ['right', 'right'], ['full', 'justify']]) EDITS[`justify${k}`] = { type: `formatJustify${upper(k[0])}${k.slice(1)}`, run(e) { for (const b of blocksIn(e)) wrap(b).style.textAlign = v; }, state: (e) => (hStyle(blockAround(e.host, e.range.sc), 'text-align') ?? '') === v };
const hexColor = (t) => { const c = hCColor(t, 0, 0, 0, 1); return c ? `#${c.slice(0, 3).map((x) => pad(Math.round(between(x, 0, 1) * 255).toString(16))).join('')}` : t; };
/** The colour of a command as its event says it. */
function colorSaid(t) {
  const l = lower(t);
  if (/^(?:inherit|initial|unset|revert|reset|currentcolor)$/.test(l)) return l;
  const c = hCColor(l, 0, 0, 0, 1)?.at(-1);
  return c === undefined ? t : c[0] === '#' ? `rgb(${[1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16)).join(', ')})` : c;
}
const inList = (e, tag) => { for (let n = e.range.sc; n !== null && n !== e.host.id; n = hParent(n)) if (nameOf(n) === tag) return true; return false; };
function renameBlock(e, b, tag) {
  if (nameOf(b) === tag || b === e.host.id) return;
  const r = e.range, n = newTag(e, tag), point = [r.sc === b ? n.id : r.sc, r.so, r.ec === b ? n.id : r.ec, r.eo];
  placeBefore(hParent(b), n.id, b);
  if (['li', 'td', 'th', 'dd'].includes(nameOf(b))) { placeBefore(b, n.id, null); for (const c of hChildren(b)) if (c !== n.id) placeBefore(n.id, c, null); } else { for (const c of hChildren(b)) placeBefore(n.id, c, null); takeAway(b); }
  e.sel.range = newRange(...point); e.range = R(e.sel.range);
}
/** Puts a node at the caret, the caret after it. */
function putNode(e, s) {
  insertIntoRange(e.range, s);
  const p = hParent(s.id);
  if (p === null) return;
  const next = hNext(s.id);
  if (next !== null && isText(next) && hData(next) === '') takeAway(next);
  if (hPrev(s.id) !== null && isText(hPrev(s.id)) && hData(hPrev(s.id)) === '') takeAway(hPrev(s.id));
  caretTo(e, p, indexOf_(s.id) + 1);
}
function putHtml(e, html) {
  cutRange(e);
  const f = S(R(e.sel.range) && e.sel.range.createContextualFragment(html)), list = hChildren(f.id);
  if (list.length === 0) return;
  const here = blockAround(e.host, e.range.sc), empty = here !== e.host.id && !hasContent_(here);
  if (list.some(isBlock) && here !== e.host.id && !CELLS.has(nameOf(here)) && nameOf(here) !== 'li') {
    // Blocks do not go inside a paragraph: it is cut there.
    if (!empty) putParagraph(e);
    const at = blockAround(e.host, e.range.sc), up = hParent(at);
    for (const c of list) placeBefore(up, c, at);
    if (!hasContent_(at)) takeAway(at);
  } else { for (const c of hChildren(here)) if (nameOf(c) === 'br' && !hasContent_(here) && hChildCount(here) === 1) { takeAway(c); caretTo(e, here, 0); } insertIntoRange(e.range, f); }
  const last = list[list.length - 1];
  if (isText(last)) caretTo(e, last, hData(last).length); else { const l = endLeaf(last, true); if (isBlock(last) && l !== null && isText(l)) caretTo(e, l, hData(l).length); else caretTo(e, hParent(last), indexOf_(last) + 1); }
}
const fieldOf = (d) => { const a = d.active; return a && connected(a) && isEditable(a) ? a : null; };
/** Commands also work in text fields, for what makes sense there. */
function fieldCommand(d, s, name, v) {
  const self = s.self, old = self.value, [a, b] = selectionOf(s);
  const put = (text, type, from = a, to = b, data = text) => {
    keepPast(s, type, data);
    s.value = s.local === 'input' ? sanitize(s, old.slice(0, from) + text + old.slice(to)) : old.slice(0, from) + text + old.slice(to);
    fieldEdited(s, from, to - from, text.length);
    s.typed = true; s.selection = [from + text.length, from + text.length, 'none']; keptPast(s); showField(s);
    dispatch(s, self, inputEvent(InputEvent, 'input', { bubbles: true, composed: true, inputType: type, data }));
    return true;
  };
  switch (name) {
    case 'inserttext': return v !== '' && put(v, 'insertText');
    case 'delete': return a !== b ? put('', 'deleteContentBackward', a, b, null) : a > 0 && put('', 'deleteContentBackward', a - letters(old, a, true), b, null);
    case 'forwarddelete': return a !== b ? put('', 'deleteContentForward', a, b, null) : b < old.length && put('', 'deleteContentForward', a, b + letters(old, b, false), null);
    case 'selectall': setSelection(s, 0, Infinity, 'none'); return true;
    case 'undo': case 'redo': return travelField(s, name === 'redo');
    default: return null;
  }
}
function command(d, name, value) {
  const c = EDITS[name];
  if (c === undefined || !d.view) return false;
  if (c.clip) return clipCommand(d, c.clip);
  inputView = d.view;
  const field = fieldOf(d);
  if (field) { const done = fieldCommand(d, field, name, value); if (done !== null) return done; }
  const e = editing(d);
  if (c.quiet) return c.run(e, value, d) !== false;
  if (!e) return false;
  if (onlyPlain(e.host) && !['inserttext', 'insertparagraph', 'insertlinebreak', 'delete', 'forwarddelete', 'undo', 'redo', 'inserthtml'].includes(name)) return false;
  if (c.can && !c.can(e)) return false;
  if (d.commanding) return false;
  d.commanding = true;
  try {
    if (!c.history) remember(e);
    if (c.run(e, value, d) === false) return false;
    // (A command gives only `input`: the page itself asked for it.)
    dispatch(e.host, e.host.self, inputEvent(InputEvent, 'input', { bubbles: true, composed: true, inputType: c.type ?? '', data: c.data ? value : c.type === 'formatFontColor' || c.type === 'formatBackColor' ? colorSaid(value) : c.type === 'insertLink' || c.type === 'formatFontName' ? value : null }));
    return true;
  } finally { d.commanding = false; }
}
member(Document, {
  execCommand(name, ui = false, value = '') { const d = D(this); if (arguments.length < 1) few(1, arguments.length); const n = lower(str(name)), v = str(value); htmlOnly(d); return command(d, n, v); },
  queryCommandEnabled(name) { const d = D(this); if (arguments.length < 1) few(1, arguments.length); const n = lower(str(name)), c = EDITS[n]; htmlOnly(d); if (!c) return false; if (c.clip) return c.clip === 'paste' ? false : d.view ? !d.self.getSelection().isCollapsed || (fieldOf(d) !== null && selectionOf(fieldOf(d))[0] !== selectionOf(fieldOf(d))[1]) : false; const e = editing(d); return c.any ? true : e !== null && (!c.can || c.can(e)); },
  queryCommandIndeterm(name) { const d = D(this); if (arguments.length < 1) few(1, arguments.length); const n = lower(str(name)); htmlOnly(d); const e = LOOKS[n] && editing(d); if (!e) return false; const l = chosenTexts(e, false).map((id) => looksAt(e, id, LOOKS[n]) !== null); return l.includes(true) && l.includes(false); },
  queryCommandState(name) { const d = D(this); if (arguments.length < 1) few(1, arguments.length); const c = EDITS[lower(str(name))], e = editing(d); htmlOnly(d); return !!(c?.state && (e || c.any) && c.state(e, d)); },
  queryCommandSupported(name) { const d = D(this); if (arguments.length < 1) few(1, arguments.length); const n = lower(str(name)); htmlOnly(d); return EDITS[n] !== undefined; },
  queryCommandValue(name) { const d = D(this); if (arguments.length < 1) few(1, arguments.length); const c = EDITS[lower(str(name))], e = editing(d); htmlOnly(d); return c?.value && (e || c.any) ? c.value(e, d) : ''; },
});
const htmlOnly = (d) => { if (!hIsHtml(d.id)) fail('InvalidStateError', 'Only for HTML documents'); };

// ---- copy, cut, paste

/** The text and the HTML of what is selected. */
function pickedParts(d) {
  const field = d.active && connected(d.active) && (d.active.local === 'textarea' || (d.active.local === 'input' && TEXT_TYPES.has(inputType(d.active)))) ? d.active : fieldPicked(d);
  if (field) { const [a, b] = selectionOf(field); return a === b || inputType(field) === 'password' ? [] : [textEntry('text/plain', field.self.value.slice(a, b))]; }
  const sel = d.self.getSelection();
  if (sel.isCollapsed) return [];
  const box = d.self.createElement('div'), r = sel.getRangeAt(0);
  let part = r.cloneContents();
  // What cannot be selected (`user-select: none`: the numbers of the lines, beside code) is not copied either.
  const q = R(r), top = commonAncestor(q), touched = isText(top) ? [] : hElementsAndTexts(top).filter((id) => comparePoints(hParent(id), hIndex(id), q.ec, q.eo) === -1 && comparePoints(hParent(id), hIndex(id) + 1, q.sc, q.so) === 1), copies = hElementsAndTexts(S(part).id);
  if (touched.length === copies.length) for (let i = 0; i < touched.length; i++) if (hName(touched[i])[2] === hName(copies[i])[2] && noPicking(isText(touched[i]) ? hParent(touched[i]) : touched[i]) && (isText(touched[i]) || !hElementsAndTexts(touched[i]).some((x) => isText(x) && !noPicking(hParent(x)))) && hParent(copies[i]) !== null) takeAway(copies[i]);
  // The look around the piece goes with it.
  for (let n = commonAncestor(R(r)); n !== null && !isBlock(n); n = hParent(n)) if (hKind(n) === ELEMENT && hName(n)[0] === HTML) { const c = wrap(n).cloneNode(false); c.append(part); part = c; }
  box.append(part);
  return [textEntry('text/plain', chosenText(q) ?? rangeText(q)), textEntry('text/html', box.innerHTML)];
}
/** The text of a range as it is seen: spaces as one, blocks and <br> on lines of their own. */
function rangeText(r) {
  let out = '', lines = 0, gap = false;
  const put = (t) => { if (t === '') return; if (out !== '' && lines) out += '\n'.repeat(lines); else if (gap && out !== '' && !/\s$/.test(out)) out += ' '; lines = 0; gap = false; out += t; };
  const go = (id) => {
    if (comparePoints(id, nodeLength(id), r.sc, r.so) === -1 || comparePoints(id, 0, r.ec, r.eo) === 1) return;
    if (isText(id)) {
      let t = hData(id).slice(id === r.sc ? r.so : 0, id === r.ec ? r.eo : undefined);
      if (keepsSpaces(id)) { put(t.replace(/\r\n?/g, '\n')); return; }
      t = t.replace(/[\t\n\r ]+/g, ' ');
      if (t === ' ') { gap = true; return; }
      if (t.startsWith(' ')) { gap = true; t = t.slice(1); }
      const tail = t.endsWith(' ');
      put(tail ? t.slice(0, -1) : t);
      if (tail) gap = true;
      return;
    }
    if (hKind(id) !== ELEMENT) return;
    const n = nameOf(id);
    if (['script', 'style', 'template', 'noscript'].includes(n) || hStyle(id, 'display') === 'none') return;
    if (n === 'br') { if (out !== '') { out += '\n'.repeat(lines); lines = 0; out += '\n'; } else out = '\n'; gap = false; return; }
    const block = isBlock(id), far = n === 'p' ? 2 : 1;
    if (block) lines = Math.max(lines, n === 'td' || n === 'th' ? 0 : far);
    if ((n === 'td' || n === 'th') && hPrev(id) !== null && out !== '' && !lines) out += '\t';
    for (const c of hChildren(id)) go(c);
    if (block) { lines = Math.max(lines, n === 'td' || n === 'th' ? 0 : far); gap = false; }
  };
  const top = commonAncestor(r);
  if (isText(top)) go(top); else for (const c of hChildren(top)) go(c);
  return out;
}
/** Where the event of the clipboard goes: to the field, else to where the selection is. */
function clipTarget(d) {
  const a = d.active;
  if (a && connected(a)) return a;
  const n = d.self.getSelection()?.focusNode;
  for (let x = n ? S(n).id : null; x !== null; x = hParent(x)) if (hKind(x) === ELEMENT) return S(wrap(x));
  return S(d.self.body ?? d.self.documentElement ?? d.self);
}
/** `copy`, `cut` or `paste`, with its event. Returns whether something was done. */
function clipAction(d, kind, plainOnly = false) {
  inputView = d.view;
  const t = clipTarget(d);
  // What is hidden does not leave the field.
  if (kind !== 'paste' && t.local === 'input' && t.ns === HTML && inputType(t) === 'password') return false;
  const dt = S(d.view).api.transfer(kind === 'paste' ? 'ro' : 'rw', kind === 'paste' ? transferOfClip().filter((i) => !plainOnly || i.type === 'text/plain') : []), s = S(dt);
  const go = dispatch(t, t.self, inputEvent(win.ClipboardEvent, kind, { bubbles: true, cancelable: true, composed: true, clipboardData: dt }));
  const list = clipOfTransfer(s);
  if (kind === 'paste') { if (go) pasteInto(d, s.list.slice()); s.mode = 'off'; return true; }
  s.mode = 'off';
  if (!go) { putClip(list); return true; }
  const parts = pickedParts(d);
  if (parts.length === 0) return false;
  putClip(clipOfTransfer({ list: parts }));
  if (kind === 'cut') {
    const f = fieldOf(d);
    if (f) changeField(f, 'deleteByCut', '', null); else { const e = editing(d); if (e) edited(e, 'deleteByCut', null, (x) => cutRange(x)); }
  }
  return true;
}
function clipCommand(d, kind) {
  if (kind === 'paste') { if (permissionState('clipboard-read') !== 'granted') return false; } else if (!userActive() && permissionState('clipboard-write') !== 'granted') return false;
  if (d.clipping) return false;
  d.clipping = true;
  try { return clipAction(d, kind); } finally { d.clipping = false; }
}
/** Without half of a letter at the end. */
const wholeLetters = (x) => x.replace(/[\ud800-\udbff]$/, '');
/** Writes over what is selected in a field, with both events. */
function changeField(s, type, text, data, transfer = null) {
  const [a, b] = selectionOf(s), old = s.self.value, max = parseInt(hAttr(s.id, 'maxlength'), 10);
  let x = s.local === 'input' ? text.replace(/[\r\n]+/g, ' ') : text.replace(/\r\n?/g, '\n');
  if (max >= 0 && inputType(s) !== 'number') x = wholeLetters(x.slice(0, Math.max(0, max - (old.length - (b - a)))));
  if (!dispatch(s, s.self, inputEvent(InputEvent, 'beforeinput', { bubbles: true, cancelable: true, composed: true, inputType: type, data, dataTransfer: transfer }))) return;
  if (type === 'insertFromPaste' && x !== '' && !tellText(s, x)) return;
  if (s.typedFrom === undefined) s.typedFrom = old;
  keepPast(s, type, data);
  s.value = s.local === 'input' ? sanitize(s, old.slice(0, a) + x + old.slice(b)) : old.slice(0, a) + x + old.slice(b);
  fieldEdited(s, a, b - a, x.length);
  s.typed = true; s.selection = [a + x.length, a + x.length, 'none']; keptPast(s); showField(s); fieldMoved(s);
  dispatch(s, s.self, inputEvent(InputEvent, 'input', { bubbles: true, composed: true, inputType: type, data, dataTransfer: transfer }));
}
function pasteInto(d, list, type = 'insertFromPaste') {
  const text = list.find((i) => i.type === 'text/plain')?.data ?? '', html = list.find((i) => i.type === 'text/html')?.data, f = fieldOf(d);
  if (f) { if (text !== '') changeField(f, type, text, text); return; }
  const e = editing(d);
  if (!e || (text === '' && html === undefined)) return;
  const flat = onlyPlain(e.host), transfer = S(d.view).api.transfer('ro', list.filter((i) => i.kind === 'string'));
  edited(e, type, flat ? text : null, (x) => {
    if (!flat && html !== undefined) putHtml(x, harmlessHtml(html).body.innerHTML);
    else { cutRange(x); for (const [i, l] of text.replace(/\r\n?/g, '\n').split('\n').entries()) { if (i) if (flat) putLine(x); else putParagraph(x); if (l !== '') putText(x, l); } }
  }, { transfer: flat ? null : transfer, written: text });
}

// ---- keys

/** Ctrl with a letter. True = something was done. */
function shortcut(d, key) {
  const k = lower(key);
  switch (k) {
    case 'c': case 'x': clipAction(d, k === 'c' ? 'copy' : 'cut'); return true;
    case 'v': clipAction(d, 'paste', held.shiftKey); return true;
    case 'a': {
      inputView = d.view;
      // (Also in a field that is only read, as an address to be copied.)
      const f = d.active && connected(d.active) && isTextField(d.active) ? d.active : null, to = f ?? editing(d)?.host ?? S(d.self.body ?? d.self.documentElement ?? d.self);
      if (f !== null && f.self.value === '') return true;
      if ((f !== null ? selectionOf(f)[0] === selectionOf(f)[1] : d.self.getSelection().isCollapsed) && !dispatch(to, to.self, makeEvent(Event, 'selectstart', { bubbles: true, cancelable: true }))) return true;
      if (f !== null) setSelection(f, 0, Infinity, 'none'); else command(d, 'selectall', '');
      return true;
    }
    case 'b': case 'i': case 'u': { const e = editing(d), n = { b: 'bold', i: 'italic', u: 'underline' }[k]; if (e && !onlyPlain(e.host) && !fieldOf(d)) edited(e, EDITS[n].type, null, (x) => EDITS[n].run(x)); return true; }
    case 'z': case 'y': { const f = fieldOf(d); if (f) { travelField(f, k === 'y' || held.shiftKey); return true; } const e = editing(d), n = k === 'y' || held.shiftKey ? 'redo' : 'undo'; if (e && !fieldOf(d)) { const past = e.host.undo; e.host.undo = undefined; if (edited(e, EDITS[n].type, null, (x) => { x.host.undo = past; travel(x, n === 'undo' ? 'back' : 'forward', n === 'undo' ? 'forward' : 'back'); }) === false) e.host.undo = past; } return true; }
    default: return false;
  }
}
/** A key in a part of the page that is written in. True = it was for that. */
function editKey(d, key) {
  const e = editing(d), at = d.active;
  if (!e || fieldOf(d)) return false;
  // (The focus is on something else, as a button: the key is for that.)
  if (at && connected(at) && !includesShadow(e.host, at) && !includesShadow(at, e.host)) return false;
  inputView = d.view;
  const word = held.ctrlKey || held.altKey, r = e.range, empty = r.sc === r.ec && r.so === r.eo;
  if (oneSign(key)) { edited(e, 'insertText', key, (x) => putText(x, key)); return true; }
  if (key === 'Enter') { if (held.shiftKey || onlyPlain(e.host)) edited(e, 'insertLineBreak', null, putLine); else edited(e, 'insertParagraph', null, putParagraph); return true; }
  if (key === 'Backspace' || key === 'Delete') {
    const back = key === 'Backspace', bit = empty ? nextBit(e, back, word) : null;
    edited(e, `delete${empty && word ? 'Word' : 'Content'}${back ? 'Backward' : 'Forward'}`, null, (x) => { if (bit) { const b = nextBit(x, back, word); if (b) cutBit(x, b); } else eraseNow(x, back); }, { range: bit ? R(bit) : r });
    return true;
  }
  if (key.startsWith('Arrow') || key === 'Home' || key === 'End') {
    const back = key === 'ArrowLeft' || key === 'ArrowUp' || key === 'Home';
    // (What begins to be selected can be refused by the page.)
    const unit = key === 'Home' || key === 'End' ? 'lineboundary' : key === 'ArrowUp' || key === 'ArrowDown' ? 'line' : word ? 'word' : 'character';
    if (held.shiftKey && empty) { const [m, i] = stepPoint(e.host, r.sc, r.so, back, unit), on = S(wrap(hKind(r.sc) === ELEMENT ? r.sc : hParent(r.sc))); if ((m !== r.sc || i !== r.so) && !dispatch(on, on.self, makeEvent(Event, 'selectstart', { bubbles: true, cancelable: true }))) return true; }
    e.sel.self_.modify(held.shiftKey ? 'extend' : 'move', back ? 'backward' : 'forward', unit);
    return true;
  }
  return false;
}
/** The lines that <br> makes in one block: to the end of this one, or (`over`) to the same place in the next. null = the block has only one. */
function lineStep(e, n, i, back, over) {
  const block = blockAround(e.host, n), lines = [[]];
  for (let l = endLeaf(block, false); l !== null && hContains(block, l) && blockAround(e.host, l) === block; l = leafAfter(e.host, l, false)) { if (nameOf(l) === 'br') lines.push([l]); else lines[lines.length - 1].push(l); }
  // (A <br> at the very end only keeps the line open.)
  if (lines.length > 1 && lines[lines.length - 1].length === 1) lines.pop();
  if (lines.length < 2) return null;
  // Where the caret is: the line, and how many letters into it.
  const size = (l) => (isText(l) ? hData(l).length : nameOf(l) === 'br' ? 0 : 1), before = (l) => (isText(l) && l === n ? i : comparePoints(isText(l) ? l : hParent(l), isText(l) ? 0 : indexOf_(l), n, i) === -1 ? size(l) : 0);
  let k = 0;
  for (let j = 1; j < lines.length; j++) if (comparePoints(hParent(lines[j][0]), indexOf_(lines[j][0]), n, i) === -1) k = j;
  const at = lines[k].reduce((a, l) => a + before(l), 0), to = over ? k + (back ? -1 : 1) : k;
  if (to < 0 || to >= lines.length) return null;
  let want = over ? at : back ? 0 : Infinity;
  const line = lines[to];
  for (const l of line) { const w = size(l); if (w === 0) continue; if (want <= w && isText(l)) return [l, want]; if (want < w) return [hParent(l), indexOf_(l)]; want -= w; }
  const l = line[line.length - 1];
  return isText(l) ? [l, hData(l).length] : [hParent(l), indexOf_(l) + 1];
}
/** Moves one end of a point in the page: { n, i } one step further. */
function stepPoint(top, n, i, back, unit) {
  const e = { host: top, range: R(newRange(n, i, n, i)), seen: true };
  if (unit === 'lineboundary' || unit === 'line') { const p = lineStep(e, n, i, back, unit === 'line'); if (p !== null) return p; }
  if (unit.endsWith('boundary')) { const b = unit === 'documentboundary' ? top.id : blockAround(top, n), l = endLeaf(b, !back); return l === null ? [b, back ? 0 : hChildCount(b)] : isText(l) ? [l, back ? 0 : hData(l).length] : [hParent(l), indexOf_(l) + (back ? 0 : 1)]; }
  if (unit === 'line' || unit === 'paragraph') { for (let l = leafFrom(top, n, i, back), b = blockAround(top, n); l !== null; l = leafAfter(top, l, back)) if (blockAround(top, l) !== b) return isText(l) ? [l, Math.min(i, hData(l).length)] : [hParent(l), indexOf_(l)]; return [n, i]; }
  if (unit === 'word') { const r = nextBit(e, back, true), x = r && R(r); return x === null ? [n, i] : back ? [x.sc, x.so] : [x.ec, x.eo]; }
  // Several spaces are shown as one, and none at the ends of a line: the caret does not stop between them.
  const loose = (id) => isText(id) && !/^(?:pre|break)/.test(whiteSpace(hParent(id))), blank = /[ \t\n\r]/, here = around(e, n), was = [n, i];
  const beside = () => { const l = leafAfter(top, n, back); return l !== null && loose(l) && around(e, l) === here ? l : null; };
  if (loose(n)) {
    /** Over the spaces that are next, also in the texts after this one; false = there are only spaces up to the end of the line. */
    const over = () => {
      for (;;) {
        const t = hData(n);
        if (back) { while (i > 0 && blank.test(t[i - 1])) i--; if (i > 0) return true; } else { while (i < t.length && blank.test(t[i])) i++; if (i < t.length) return true; }
        const l = beside();
        if (l === null) { const x = leafAfter(top, n, back); return x !== null && around(e, x) === here; }
        const next = hData(l);
        if (!blank.test(back ? next[next.length - 1] : next[0])) return true;
        n = l; i = back ? next.length : 0;
      }
    };
    const t = hData(n), before = (() => { if (i > 0) return t[i - 1]; const l = leafAfter(top, n, true); return l !== null && loose(l) && around(e, l) === here ? hData(l).at(-1) : ' '; })();
    if (back) { if (blank.test(before) && over() && (n !== was[0] || i !== was[1])) return [n, i]; }
    // (Behind a space the next ones are not seen.)
    else if (over() && !blank.test(before)) [n, i] = was;
    e.range = R(newRange(n, i, n, i));
  }
  const r = nextBit(e, back, false);
  if (r === null) return was;
  const x = R(r), [m, k] = back ? [x.sc, x.so] : [x.ec, x.eo];
  // Into another line: to the first letter that is seen, or behind the last one.
  if (loose(m) && around(e, m) !== here) { const t = hData(m); return [m, back ? t.replace(/[ \t\n\r]+$/, '').length : k === 0 ? /^[ \t\n\r]*/.exec(t)[0].length : k]; }
  // Over the end of a line: into the text that follows, when there is one.
  if (!isText(m)) { const l = hChildren(m)[back ? k : k - 1]; if (l !== undefined && (nameOf(l) === 'br' || isIsland(l))) { const y = leafAfter(top, l, back); if (y !== null && isText(y) && around(e, y) === here) return [y, back ? hData(y).length : 0]; } }
  return [m, k];
}
selectionState.self_ = selection;
member(Selection, {
  modify(alter = '', direction = '', granularity = '') {
    const s = S(this), a = lower(str(alter)), w = lower(str(direction)), g = lower(str(granularity));
    if (!s.range || !['move', 'extend'].includes(a) || !['forward', 'backward', 'left', 'right'].includes(w)) return;
    const back = w === 'backward' || w === 'left', r = s.range;
    if (a === 'move' && !r.collapsed && g === 'character') { this.collapse(back ? r.startContainer : r.endContainer, back ? r.startOffset : r.endOffset); return; }
    const n = S(this.focusNode).id, top = editHost(n) ?? S(document.body ?? document.documentElement), [m, i] = stepPoint(top, n, this.focusOffset, back, g);
    if (a === 'move') this.collapse(wrap(m), i); else this.extend(wrap(m), i);
  },
});

// ---- the place in a text under the mouse

class CaretPosition { constructor() { illegal(); } get offsetNode() { return S(this).node; } get offset() { return S(this).offset; } getClientRect() { const s = S(this), n = S(s.node).id; return newRange(n, s.offset, n, s.offset).getBoundingClientRect(); } }
idl(CaretPosition);
/** [text, place] nearest to a point of the window, or null. */
function caretAt(d, x, y) {
  const hit = hitsFrom(d, x, y)[0];
  if (!hit) return null;
  let best = null, far = Infinity;
  for (const id of hElementsAndTexts(S(hit).id)) {
    if (!isText(id) || hData(id) === '') continue;
    const r = hTextRects(id, 0, hData(id).length);
    for (let i = 0; i < r.length; i += 4) { const dx = Math.max(r[i] - x, 0, x - r[i] - r[i + 2]), dy = Math.max(r[i + 1] - y, 0, y - r[i + 1] - r[i + 3]), q = dy * 1000 + dx; if (q < far) { far = q; best = id; } }
  }
  if (best === null) return null;
  const n = hData(best).length;
  let at = 0, near = Infinity;
  for (let i = 0; i < Math.min(n, 4000); i++) { const r = hTextRects(best, i, i + 1); if (!r.length) continue; const dy = Math.max(r[1] - y, 0, y - r[1] - r[3]) * 1000, a = dy + Math.abs(x - r[0]), b = dy + Math.abs(x - r[0] - r[2]); if (a < near) { near = a; at = i; } if (b < near) { near = b; at = i + 1; } }
  return [best, at];
}
member(Document, {
  caretPositionFromPoint(x, y) { const d = D(this); if (arguments.length < 2) few(2, arguments.length); const c = d.view ? caretAt(d, +x, +y) : null; return c ? brand(oCreate(CaretPosition.prototype), { node: wrap(c[0]), offset: c[1] }) : null; },
});
/** The mouse went down, moves or came up over text: what it passes over is selected. */
const picking = { from: null };
const noPicking = (id) => { for (let n = id; n !== null; n = hParent(n)) if (hKind(n) === ELEMENT) { const v = hStyle(n, 'user-select'); if (v === 'none') return editHost(n) === null; if (v && v !== 'auto') return false; } return false; };
function pickText(kind, target, x, y, count) {
  if (pickField(kind, target, x, y, count)) return;
  if (kind === 'down') {
    picking.from = null;
    const s = S(target), d = docState(s);
    if (!d.view || ['input', 'textarea', 'select', 'button'].includes(s.local) || target.closest?.('button') || noPicking(s.id)) return;
    const [dx, dy] = frameOf(d) ? frameShift(d) : [0, 0], c = caretAt(d, x - dx, y - dy), sel = d.self.getSelection(), host = editHost(s.id);
    if (c === null && !dispatch(s, target, makeEvent(Event, 'selectstart', { bubbles: true, cancelable: true }))) return;
    if (c === null) { if (host && editHost(R(S(sel).range ?? newRange(d.id, 0, d.id, 0)).sc) !== host) sel.collapse(host.self, 0); else if (!host && S(sel).range) sel.removeAllRanges(); return; }
    if (!dispatch(s, target, makeEvent(Event, 'selectstart', { bubbles: true, cancelable: true }))) return;
    const t = hData(c[0]);
    if (held.shiftKey && S(sel).range) sel.extend(wrap(c[0]), c[1]);
    else if (count === 2) { let a = c[1], b = c[1]; const part = (k) => /[\p{L}\p{N}_]/u.test(t[k] ?? ''); while (a > 0 && part(a - 1)) a--; while (part(b)) b++; sel.setBaseAndExtent(wrap(c[0]), a, wrap(c[0]), b); S(sel).plain = true; } else if (count === 3) { const b = wrap(blockAround(S(d.self.body ?? d.self.documentElement), c[0])); sel.selectAllChildren(b); S(sel).plain = true; } else sel.collapse(wrap(c[0]), c[1]);
    picking.from = { d, node: sel.anchorNode, offset: sel.anchorOffset, dx, dy };
  } else if (kind === 'move') {
    const f = picking.from;
    // (What has caught the pointer, as a slider of the page, does not select text with it.)
    if (!f || !connected(S(f.node)) || mouse.held) return;
    const c = caretAt(f.d, x - f.dx, y - f.dy), over = hitsFrom(f.d, x - f.dx, y - f.dy)[0];
    // (Over what cannot be selected it stays as it was.)
    if (c && !noPicking(c[0]) && !(over && noPicking(S(over).id))) f.d.self.getSelection().setBaseAndExtent(f.node, Math.min(f.offset, nodeLength(S(f.node).id)), wrap(c[0]), c[1]);
  } else picking.from = null;
}
