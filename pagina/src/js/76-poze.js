// Images (HTML 4.8.3, 4.8.4): which file of `srcset` is taken, when it is brought (`loading=lazy` waits until it is near
// what is seen), what scripts learn about it. s.image = { done, broken, w, h, url, density, waiting, … } is the request
// of now; with a page engine that brings images itself only `imageChanged` and `resourceLoaded` count.

// ---- the choice of the file

/** Cuts at the commas outside brackets. */
function commaParts(t) { const out = []; let d = 0, start = 0; for (let i = 0; i < t.length; i++) { const c = t[i]; if (c === '(') d++; else if (c === ')') d = Math.max(0, d - 1); else if (c === ',' && d === 0) { out.push(t.slice(start, i)); start = i + 1; } } out.push(t.slice(start)); return out; }
/** The width that `sizes` gives, in px. */
function sizeFromList(sizes, view) {
  const em = () => parseFloat(hStyle(S(document.documentElement ?? document).id, 'font-size') ?? '16') || 16;
  const length = (t) => {
    const m = /^([+-]?\d*\.?\d+(?:e[+-]?\d+)?)([a-z]*)$/i.exec(t);
    if (m !== null) {
      const n = +m[1], k = { px: 1, vw: view[0] / 100, vh: view[1] / 100, vmin: Math.min(...view) / 100, vmax: Math.max(...view) / 100, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6, in: 96, pt: 96 / 72, pc: 16 }[lower(m[2])];
      return k !== undefined ? n * k : /^r?em$/i.test(m[2]) ? n * em() : /^(?:ex|ch|rex|rch)$/i.test(m[2]) ? n * em() / 2 : n === 0 && m[2] === '' ? 0 : null;
    }
    const c = /^(?:-webkit-)?(calc|min|max|clamp)\((.*)\)$/is.exec(t);
    if (c === null) return null;
    if (lower(c[1]) !== 'calc') { const l = commaParts(c[2]).map((x) => length(x.trim()) ?? length(`calc(${x})`)); if (l.includes(null)) return null; return lower(c[1]) === 'min' ? Math.min(...l) : lower(c[1]) === 'max' ? Math.max(...l) : Math.max(l[0], Math.min(l[1], l[2])); }
    // A sum of products.
    const parts = cssParts(c[2].replace(/([*/])/g, ' $1 ').replace(/([+-]?\()/g, ' $1'));
    if (parts === null) return null;
    let sum = 0, sign = 1, now = null, op = '*';
    for (const p of parts) {
      if (p === '+' || p === '-') { if (now === null) return null; sum += sign * now; now = null; op = '*'; sign = p === '-' ? -1 : 1; continue; }
      if (p === '*' || p === '/') { op = p; continue; }
      const x = p[0] === '(' ? length(`calc${p}`) : /^[+-]?\d*\.?\d+$/.test(p) ? +p : /^-/.test(p) ? (length(p.slice(1)) === null ? null : -length(p.slice(1))) : length(p);
      if (x === null) return null;
      now = now === null ? x : op === '*' ? now * x : now / x;
    }
    return now === null ? null : sum + sign * now;
  };
  for (const part of commaParts(sizes ?? '')) {
    const t = part.replace(/\/\*.*?(?:\*\/|$)/gs, ' ').trim(), l = cssParts(t);
    if (l === null || l.length === 0) continue;
    const w = length(l.at(-1));
    if (w === null || w < 0) continue;
    const rule = t.slice(0, t.lastIndexOf(l.at(-1))).trim();
    if (rule === '' || (mediaText(rule) !== 'not all' && win.matchMedia(rule).matches)) return w;
  }
  return view[0];
}
/** "Parse a srcset attribute": [address, density or null, width or null] … */
function srcsetList(t) {
  const out = [];
  let i = 0;
  const space = (c) => c === ' ' || c === '\t' || c === '\n' || c === '\f' || c === '\r';
  for (;;) {
    while (i < t.length && (space(t[i]) || t[i] === ',')) i++;
    if (i >= t.length) return out;
    const a = i;
    while (i < t.length && !space(t[i])) i++;
    let url = t.slice(a, i);
    const words = [];
    if (url.endsWith(',')) url = url.replace(/,+$/, ''); else {
      let word = '', depth = 0;
      for (; i < t.length; i++) { const c = t[i]; if (depth === 0 && c === ',') { i++; break; } if (c === '(') depth++; else if (c === ')' && depth) depth--; if (depth === 0 && space(c)) { if (word) words.push(word); word = ''; } else word += c; }
      if (word) words.push(word);
    }
    let x = null, w = null, h = null, bad = false;
    for (const d of words) {
      const m = /^(-?(?:\d+|\d*\.\d+)(?:[eE][+-]?\d+)?)([wxh])$/.exec(d);
      if (m === null) { bad = true; break; }
      if (m[2] === 'x') { if (x !== null || w !== null || h !== null || +m[1] < 0) bad = true; x = +m[1]; } else if (!/^\d+$/.test(m[1]) || +m[1] === 0) bad = true; else if (m[2] === 'w') { if (x !== null || w !== null) bad = true; w = +m[1]; } else { if (x !== null || h !== null) bad = true; h = +m[1]; }
    }
    if (!bad && !(h !== null && w === null)) out.push([url, x, w]);
  }
}
/** The best of a `srcset` (and `src`) for this screen: [address, density], or null. */
function bestImage(set, sizes, src = null, img = null) {
  const l = srcsetList(set), view = hViewport();
  if (src && !l.some((x) => x[2] !== null || (x[1] ?? 1) === 1)) l.push([src, 1, null]);
  const width = l.some((x) => x[2] !== null) ? (img !== null && /^\s*auto\s*(?:,|$)/i.test(sizes ?? '') && lower(hAttr(img.id, 'loading') ?? '') === 'lazy' ? Math.round(hRects(img.id)[2] ?? 0) || sizeFromList(sizes.replace(/^\s*auto\s*,?/i, ''), view) : sizeFromList(sizes, view)) : 0, list = [];
  for (const [url, x, w] of l) { const d = w !== null ? w / width : x ?? 1; if (!list.some((y) => y[1] === d)) list.push([url, d]); }
  list.sort((a, b) => a[1] - b[1]);
  const screen = win.devicePixelRatio ?? 1;
  return list.find((x) => x[1] >= screen) ?? list.at(-1) ?? null;
}
const pickImage = (text, sizes = null) => bestImage(text, sizes)?.[0] ?? null;
const inPicture = (s) => { const up = hParent(s.id); return up !== null && hKind(up) === ELEMENT && hName(up)[2] === 'picture' ? up : null; };
/** The file of an image: `src`, or the best of `srcset` (also of the `<source>` before it in a `<picture>`): [address, density] or null. */
function imageChoice(s) {
  const up = inPicture(s);
  if (up !== null) for (const c of elementChildren(up)) {
    if (c === s.id) break;
    const set = hAttr(c, 'srcset'), type = hAttr(c, 'type'), media = hAttr(c, 'media');
    if (hName(c)[2] !== 'source' || set === null || (type !== null && type.trim() !== '' && !IMAGE_TYPE.test(parseMime(type)?.essence ?? ''))) continue;
    if (media !== null && asciiTrim(media) !== '' && !S(docState(s).view ?? win).api.media(media)) continue;
    const u = bestImage(set, hAttr(c, 'sizes'), null, s);
    if (u !== null) return u;
  }
  const set = hAttr(s.id, 'srcset'), src = hAttr(s.id, 'src');
  return set !== null ? bestImage(set, hAttr(s.id, 'sizes'), src, s) : src ? [src, 1] : null;
}
const imageSource = (s) => imageChoice(s)?.[0] ?? null;

// ---- bringing it

/** Images that may have to change with the size of the window. */
X.adaptive ??= new Set();
const notDecoded = () => new DOMException('The source image cannot be decoded.', 'EncodingError');
const imageKey = (s, url) => { const cors = hAttr(s.id, 'crossorigin'); return `${cors === null ? '' : lower(cors) === 'use-credentials' ? 'c' : 'a'} ${cors === null ? '' : originText(docState(s))} ${url}`; };
/** The images a document has brought ("list of available images"): they come again at once. */
function rememberImage(d, key, x) {
  const l = (d.images_ ??= new Map());
  l.delete(key); l.set(key, x);
  let size = 0;
  for (const v of l.values()) size += v.bytes.byteLength;
  for (const [k, v] of l) { if (size <= 1 << 25 && l.size <= 200) break; size -= v.bytes.byteLength; l.delete(k); }
}
const isLazy = (s) => lower(hAttr(s.id, 'loading') ?? '') === 'lazy' && allows(docState(s), 'allow-scripts') && hRects(S(docState(s).self.documentElement ?? document).id).length > 0;
/** An image got another address (or something else that counts): also when it is not in the page (`new Image()`). */
function imageChanged(s, again = false) {
  const src = hAttr(s.id, 'src'), set = hAttr(s.id, 'srcset'), before = s.image;
  if (!ALL) {
    s.image = { done: src === null && set === null, w: 0, h: 0, waiting: [] };
    const url = src ? docResolve(src, docState(s)) : null;
    s.image.url = url ?? '';
    if (url !== null || set) { X.imagesLoading.add(s); hImage(s.id, url ?? ''); } else if (src !== null) { s.image.done = true; addTimer(() => dispatch(s, s.self, makeEvent(Event, 'error')), 0, false, []); }
    return;
  }
  const d = docState(s);
  // In a document that nobody looks at (the content of a template) nothing is brought.
  if (!d.view || S(d.view).dead) return;
  if (src === null && set === null && before === undefined && inPicture(s) === null) return;
  dropImage(s);
  // Without any address nothing is shown any more.
  const bare = src === null && set === null && inPicture(s) === null;
  const im = (s.image = { at: X.policed ? newRealm.where(undefined, true) : undefined, done: false, broken: false, w: 0, h: 0, url: bare ? '' : before?.url ?? '', density: 1, waiting: [], old: bare ? undefined : before && before.done && !before.broken ? before : before?.old });
  if (set !== null || inPicture(s) !== null) { X.adaptive.add(s); S(d.view).watchSize?.(); } else X.adaptive.delete(s);
  // What is known is there at once.
  if (src && set === null && inPicture(s) === null && !again) {
    const url = docResolve(src, d), known = url === null ? undefined : d.images_?.get(imageKey(s, url));
    if (known !== undefined) { im.url = url; im.ready = known; im.done = true; im.w = known.w; im.h = known.h; im.old = undefined; }
  }
  const go = holdLoad(s);
  im.stop = go;
  // (Everything that a script changes now counts together.)
  microtask(() => { if (s.image === im) loadImage(s, im, go); else go(); });
}
/** The request of before is not wanted any more. */
function dropImage(s) {
  const im = s.image;
  if (!im) return;
  im.stop?.(); im.stop = undefined;
  im.unwatch?.();
  for (const p of (im.waiting ?? []).splice(0)) p.reject(notDecoded());
}
function showImage(s, im, x) {
  hImageDensity(s.id, im.density || 1);
  const size = x.error === undefined && !NULL_BODY.has(x.status) ? hShowImage(s.id, x.url, typeOf(x.headers)?.essence ?? '', x.bytes.slice().buffer) : null;
  im.at = performanceNow();
  im.foreign = x.type === 'opaque' || x.type === 'opaqueredirect';
  return size;
}
function loadImage(s, im, go) {
  const d = docState(s), choice = imageChoice(s);
  if (im.ready !== undefined) { const x = im.ready; addTimer(() => { go(); if (s.image !== im) return; im.stop = undefined; showImage(s, im, x); resourceLoaded(s.id, true, x.w, x.h); }, 0, false, []); return; }
  if (choice === null) {
    // Nothing to bring: an error, when something was asked for.
    const src = hAttr(s.id, 'src'), asked = src !== null || ((hAttr(s.id, 'srcset') ?? '') !== '' || (inPicture(s) !== null && hAttr(s.id, 'srcset') === null && elementChildren(inPicture(s)).some((c) => hName(c)[2] === 'source')));
    im.url = src ?? ''; im.old = undefined; im.done = !asked; im.broken = true;
    if (!asked) { go(); im.stop = undefined; return; }
    addTimer(() => { go(); if (s.image !== im) return; im.stop = undefined; if (src !== null) resourceLoaded(s.id, false, 0, 0); else { im.done = true; for (const p of im.waiting.splice(0)) p.reject(notDecoded()); } }, 0, false, []);
    return;
  }
  const url = docResolve(choice[0], d);
  im.density = choice[1];
  im.next = url ?? choice[0];
  if (url === null) { im.url = choice[0]; im.old = undefined; addTimer(() => { go(); if (s.image === im) { im.stop = undefined; resourceLoaded(s.id, false, 0, 0); } }, 0, false, []); return; }
  if (isLazy(s) && !d.images_?.has(imageKey(s, url))) {
    go(); im.stop = undefined; im.lazy = true;
    im.base = url;
    watchLazy(s, im, () => bringImage(s, im, url, choice[0], () => {}));
    return;
  }
  X.imagesLoading.add(s);
  bringImage(s, im, url, choice[0], go);
}
function bringImage(s, im, url, text, go) {
  const d = docState(s), cors = hAttr(s.id, 'crossorigin'), policy = lower(hAttr(s.id, 'referrerpolicy') ?? ''), key = imageKey(s, url);
  im.lazy = false;
  X.imagesLoading.add(s);
  if (im.old === undefined) im.url = url;
  const known = d.images_?.get(key);
  if (known !== undefined) { im.ready = known; loadImage(s, im, go); im.url = url; return; }
  const end = (x) => {
    if (s.image !== im) { go(); return; }
    im.stop = undefined; im.url = url; im.old = undefined;
    const size = showImage(s, im, x);
    // (One that follows the size of the window is shown again without being asked for again.)
    im.file = size !== null && x.bytes.byteLength < 1 << 22 && X.adaptive.has(s) ? x : undefined;
    if (size !== null && x.bytes.byteLength < 1 << 22 && !/\bno-store\b/i.test(headerOf(x.headers, 'cache-control') ?? '')) rememberImage(d, key, { ...x, w: size[0], h: size[1] });
    resourceLoaded(s.id, size !== null, size?.[0] ?? 0, size?.[1] ?? 0);
    go();
  };
  const stop = bringFile({ url, dangling: dangles(text), imageSet: text !== hAttr(s.id, 'src') || hAttr(s.id, 'srcset') !== null || inPicture(s) !== null, mode: cors === null ? 'no-cors' : 'cors', dest: 'image', credentials: credentialsOf(s, cors), doc: d, origin: originText(d), referrerPolicy: REFERRER_POLICIES.has(policy) ? policy : '', by: 'img', at: im.at }, end);
  im.stop = () => { stop(); go(); };
}
/** Waits until the image is near what is seen. */
function watchLazy(s, im, then) {
  const w = docState(s).view, view = S(w).api.lazyWatch(), far = s.self;
  im.unwatch = () => { im.unwatch = undefined; view.drop(far); };
  view.add(far, () => { if (s.image !== im || !im.lazy) { view.drop(far); return; } im.unwatch(); then(); });
  // A page engine may not say where an image without a size is: it must not wait for ever, unless it is really not shown.
  addTimer(() => {
    if (s.image !== im || !im.lazy || !im.unwatch || !connected(s) || hRects(s.id).length > 0) return;
    for (let id = s.id; id !== null; id = hParent(id)) if (hKind(id) === ELEMENT && hStyle(id, 'display') === 'none') return;
    im.unwatch(); then();
  }, 500, false, []);
}
S(win).api.lazyWatch = () => {
  const s = S(win);
  if (s.lazy) return s.lazy;
  const told = new Map(), o = new win.IntersectionObserver((l) => { for (const e of l) if (S(e).isIntersecting ?? e.isIntersecting) told.get(e.target)?.(); }, { rootMargin: '1250px', scrollMargin: '1250px' });
  return (s.lazy = { add(el, f) { told.set(el, f); o.observe(el); }, drop(el) { told.delete(el); o.unobserve(el); } });
};
/** `loading` is not `lazy` any more. */
function notLazy(s) { const im = s.image; if (im?.lazy && !isLazy(s)) { im.unwatch?.(); bringImage(s, im, im.base, '', () => {}); } }
/** An attribute of an `<img>` (or of a `<source>` before it) that may change what is brought. */
function imageAttribute(el, local, old, value) {
  if (el.local === 'source') {
    const up = hParent(el.id);
    if (!ALL || !['srcset', 'sizes', 'media', 'type'].includes(local) || old === value || up === null || hKind(up) !== ELEMENT || hName(up)[2] !== 'picture') return;
    picturesChanged(up, el.id);
    return;
  }
  if (local === 'src' || local === 'srcset') { imageChanged(el); return; }
  if (!ALL) return;
  if (local === 'loading') { if (lower(value ?? '') !== 'lazy') notLazy(el); return; }
  if (old === value || !el.image) return;
  if (local === 'sizes') { imageChanged(el); return; }
  const kind = (v) => (v === null ? null : lower(v) === 'use-credentials' ? 'c' : 'a');
  if (local === 'crossorigin' ? kind(old) !== kind(value) : local === 'referrerpolicy' && policyKind(old) !== policyKind(value)) { if (el.image.lazy) return; imageChanged(el, true); }
}
const policyKind = (v) => { const p = lower(v ?? ''); return REFERRER_POLICIES.has(p) ? p : ''; };
/** The images of a `<picture>` look again at what they take; `after` = only those after this child. */
function picturesChanged(up, after = null) { let on = after === null; for (const c of elementChildren(up)) { if (c === after) on = true; else if (on && hName(c)[2] === 'img') imageChanged(S(wrap(c))); } }
/** An `<img>` came into a place or left it: a `<picture>` around it counts. */
function imageMoved(s) { if (s.image || hAttr(s.id, 'src') !== null || hAttr(s.id, 'srcset') !== null || inPicture(s) !== null) imageChanged(s); }
/** The window has another size: some images may have a better file. */
function imagesResized() {
  for (const s of [...X.adaptive]) {
    const im = s.image, d = docState(s);
    if (!im || !d.view || S(d.view).dead) { X.adaptive.delete(s); continue; }
    if (d.view !== win || im.stop !== undefined || im.lazy) continue;
    const c = imageChoice(s), url = c && docResolve(c[0], d);
    if (!c || url === null || (url === (im.next ?? im.url) && c[1] === im.density)) continue;
    // (The same file, shown at another size: it is here already.)
    const here = url === im.url && url === (im.next ?? url) && im.done && !im.broken ? im.file ?? d.images_?.get(imageKey(s, url)) : undefined;
    if (here !== undefined) { im.density = c[1]; showImage(s, im, here); X.brought = (X.brought ?? 0) + 1; continue; }
    const next = { done: im.done, broken: im.broken, w: im.w, h: im.h, url: im.url, density: im.density, waiting: [], next: url };
    const cors = hAttr(s.id, 'crossorigin'), policy = lower(hAttr(s.id, 'referrerpolicy') ?? '');
    im.next = url;
    const stop = bringFile({ url, imageSet: true, mode: cors === null ? 'no-cors' : 'cors', dest: 'image', credentials: credentialsOf(s, cors), doc: d, origin: originText(d), referrerPolicy: REFERRER_POLICIES.has(policy) ? policy : '', by: 'img' }, (x) => {
      if (s.image !== im) return;
      im.turning = undefined;
      const size = showImage(s, next, x);
      if (size === null) return;
      Object.assign(im, { done: true, broken: false, w: size[0], h: size[1], url, density: c[1], file: x.bytes.byteLength < 1 << 22 ? x : undefined });
      dispatch(s, s.self, makeEvent(Event, 'load'));
    });
    im.turning?.(); im.turning = stop;
  }
}
if (ALL) { (X.resized ??= []).push(imagesResized); S(win).ending.add(() => { X.resized = X.resized.filter((f) => f !== imagesResized); }); }
/** bridge.rs: the image or the sheet of an element has arrived, or could not be loaded. */
function resourceLoaded(id, ok, w, h) {
  const s = S(wrap(id));
  X.imagesLoading.delete(s);
  X.brought = (X.brought ?? 0) + 1;
  if (s.local === 'img' || s.local === 'image') {
    const im = (s.image ??= { waiting: [], url: s.self.src });
    Object.assign(im, { done: true, broken: !ok, w: ok ? w : 0, h: ok ? h : 0 });
    for (const p of (im.waiting ??= []).splice(0)) ok ? p.resolve() : p.reject(notDecoded());
  } else if (s.local === 'link') { s.loaded = ok; s.sheet = null; }
  dispatch(s, s.self, makeEvent(Event, ok ? 'load' : 'error'));
}
const natural = (s, k) => { const im = s.image, x = im?.done || !im?.old ? im : im.old; return x?.[k] ? Math.round(x[k] / (x.density || 1)) : 0; };
mixin([win.HTMLImageElement], {
  get naturalWidth() { return natural(E(this), 'w'); },
  get naturalHeight() { return natural(E(this), 'h'); },
  get complete() { const s = E(this), src = hAttr(s.id, 'src'); return hAttr(s.id, 'srcset') === null && (src === '' || (src === null && inPicture(s) === null)) ? true : s.image ? s.image.done : src === null && hAttr(s.id, 'srcset') === null; },
  get currentSrc() { return E(this).image?.url ?? (ALL ? '' : this.src); },
  decode() { return imageDecoded(E(this)); },
});
function imageDecoded(s) {
    const p = Promise.withResolvers(), no = () => p.reject(notDecoded()), then = s.image;
    // (What the script has changed until now counts.)
    microtask(() => {
      const im = s.image, d = docState(s);
      if (!d.view || S(d.view).dead || (then !== undefined && im !== then)) no();
      else if (im === undefined) { if (ALL || hAttr(s.id, 'src') === null) no(); else (s.image = { done: false, w: 0, h: 0, waiting: [], url: s.self.src }).waiting.push(p); } else if (im.done) { if (im.broken || !im.w) no(); else p.resolve(); } else im.waiting.push(p);
    });
    return p.promise;
}
idl(win.HTMLImageElement, { name: 'HTMLImageElement' });
