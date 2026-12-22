// What every scene gets: the same clock, the same chance, the same mouse and keys, here and in Chromium.
const I = globalThis.__intrare;
let seed = 12345;
Math.random = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
const at = Date.UTC(2026, 11, 14, 9, 30, 0), from = performance.now(), OldDate = Date;
globalThis.Date = class Date extends OldDate {
  constructor(...a) { if (a.length) super(...a); else super(OldDate.now()); }
  static now() { return OldDate.now(); }
};
OldDate.now = () => at + Math.round(performance.now() - from);
const lines = [];
const show = (x) => (typeof x === 'string' ? x : x instanceof Error ? `${x.name}: ${x.message}` : JSON.stringify(x, (k, v) => (typeof v === 'function' ? 'ƒ' : v === undefined ? '∅' : typeof v === 'bigint' ? `${v}n` : v)));
export const log = (...a) => { lines.push(a.map(show).join(' ')); };
addEventListener('error', (e) => { log('EROARE', e.message?.split('\n')[0]); });
addEventListener('unhandledrejection', (e) => { log('PROMISIUNE', e.reason instanceof Error ? e.reason : String(e.reason)); });
for (const k of ['error', 'warn']) { const was = console[k]; console[k] = (...a) => { was.apply(console, a); log(k, ...a.slice(0, 2).map((x) => show(x).split('\n')[0].slice(0, 160))); }; }
export const wait = (ms = 60) => new Promise((r) => setTimeout(r, ms));
export const frame = () => new Promise((r) => requestAnimationFrame(() => r()));
export async function until(f, what = '', ms = 8000) {
  const end = performance.now() + ms * (I ? 4 : 1);
  for (;;) { let v; try { v = f(); } catch { v = false; } if (v) { await wait(30); return v; } if (performance.now() > end) { log('NU A VENIT', what || String(f).slice(0, 80)); return null; } await wait(15); }
}
const el = (x) => { const e = typeof x === 'string' ? document.querySelector(x) : x; if (!e) throw new Error(`lipsește ${x}`); return e; };
/** What is under the mouse, inside shadow trees too. */
const under = (x, y) => { let h = document.elementFromPoint(x, y); for (let r; (r = h?.shadowRoot); ) { const i = r.elementFromPoint(x, y); if (!i || i === h) break; h = i; } return h; };
const inside = (e, h) => { for (let n = h; n; n = n.parentNode ?? n.host) if (n === e) return true; return false; };
const middle = (e, dx = 0, dy = 0) => {
  e.scrollIntoView({ block: 'nearest', behavior: 'instant' });
  const b = e.getBoundingClientRect(), x = b.left + b.width / 2 + dx, y = b.top + b.height / 2 + dy, hit = under(x, y);
  return { x, y, hit: hit && (inside(e, hit) || b.width * b.height === 0) ? hit : e };
};
async function mouse(type, e, dx, dy) {
  const p = middle(e, dx, dy);
  if (I) { await 0; I.mouse(type, dx || dy ? under(p.x, p.y) ?? p.hit : p.hit, p.x, p.y, 0); } else await globalThis.__mouse(type, p.x, p.y);
}
export async function hover(x) { await mouse('move', el(x)); await wait(); }
export async function click(x) { const e = el(x); await mouse('move', e); await mouse('down', e); await mouse('up', e); await wait(); }
export async function drag(x, dx, dy = 0, steps = 5) {
  const e = el(x), p = middle(e);
  const go = async (type, X, Y) => { if (I) { await 0; I.mouse(type, under(X, Y) ?? e, X, Y, 0); } else await globalThis.__mouse(type, X, Y); };
  await go('move', p.x, p.y); await go('down', p.x, p.y);
  for (let i = 1; i <= steps; i++) { await go('move', p.x + (dx * i) / steps, p.y + (dy * i) / steps); await frame(); }
  await go('up', p.x + dx, p.y + dy); await wait();
}
const code = (k) => (k.length === 1 ? (/[a-z]/i.test(k) ? `Key${k.toUpperCase()}` : /\d/.test(k) ? `Digit${k}` : k === ' ' ? 'Space' : '') : k);
export async function key(...ks) {
  for (const k of ks) { if (I) { await 0; I.key('down', k, code(k)); I.key('up', k, code(k)); } else await globalThis.__key(k); await frame(); }
  await wait();
}
export async function type(x, text) { const e = el(x); if (document.activeElement !== e) await click(e); await key(...text); }
// The tree, written the same way by both: attributes in order, lengths without their numbers (letters have other widths here).
const len = (s) => s.replace(/-?\d*\.?\d+(e-?\d+)?(px|%|s|ms|deg|rem|em)?/g, (_, e, u) => `#${u ?? ''}`);
export function tree(x = document.body, { numbers = false, skip } = {}) {
  const out = [];
  const go = (n, d) => {
    if (n.nodeType === 3) { const t = n.data.replace(/\s+/g, ' ').trim(); if (t) out.push(`${'  '.repeat(d)}"${t}"`); return; }
    if (n.nodeType !== 1 || /^(script|style|link)$/i.test(n.localName) || skip?.(n)) return;
    const a = [...n.attributes].map((q) => [q.name, /^(style|d|transform|x|y|x1|y1|x2|y2|cx|cy|r|width|height|points|viewbox|data-popper.*)$/i.test(q.name) && !numbers ? len(q.value) : q.value]).sort((p, q) => (p[0] < q[0] ? -1 : 1));
    const v = /^(input|textarea|select)$/.test(n.localName) ? ` ⟨${n.value}${n.checked ? ' bifat' : ''}⟩` : '';
    out.push(`${'  '.repeat(d)}<${n.localName}${a.map(([k, q]) => ` ${k}=${JSON.stringify(q)}`).join('')}>${v}`);
    if (n.shadowRoot) { out.push(`${'  '.repeat(d + 1)}#umbra`); for (const c of n.shadowRoot.childNodes) go(c, d + 2); }
    for (const c of n.childNodes) go(c, d + 1);
  };
  go(el(x), 0);
  return out.join('\n');
}
export const text = (x) => el(x).textContent.replace(/\s+/g, ' ').trim();
export const root = document.getElementById('root');
export const box = (html) => { root.insertAdjacentHTML('beforeend', html); return root.lastElementChild; };
export async function run(scene) {
  const end = () => { if (end.done) return; end.done = true; for (const l of lines.join('\n').split('\n')) console.log(`##${l}`); console.log('##GATA'); };
  setTimeout(() => { if (!end.done) log('BLOCAT'); end(); }, I ? 150000 : 30000);
  try { await scene(); } catch (e) { log('OPRIT', e, String(e?.stack ?? '').split('\n').slice(0, I ? 6 : 0).join(' | ')); }
  end();
}
