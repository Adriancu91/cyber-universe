// A page-like program: a virtual tree, its diff, rendering to HTML, events, generators, promises.
const h = (tag, props, ...kids) => ({ tag, props: props || {}, kids: kids.flat() });
const esc = s => String(s).replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]);
function render(n) {
  if (typeof n === 'string' || typeof n === 'number') return esc(n);
  let a = '';
  for (const k of Object.keys(n.props)) a += ` ${k}="${n.props[k]}"`;
  return `<${n.tag}${a}>${n.kids.map(render).join('')}</${n.tag}>`;
}
function diff(a, b, out, path) {
  if (typeof a !== typeof b || a.tag !== b.tag) { out.push({ op: 'replace', path }); return; }
  if (typeof a !== 'object') { if (a !== b) out.push({ op: 'text', path }); return; }
  for (const k in b.props) if (a.props[k] !== b.props[k]) out.push({ op: 'attr', path, k });
  const n = Math.max(a.kids.length, b.kids.length);
  for (let i = 0; i < n; i++) { if (i >= a.kids.length) out.push({ op: 'add', path }); else if (i >= b.kids.length) out.push({ op: 'del', path }); else diff(a.kids[i], b.kids[i], out, path + '/' + i); }
}
class Bus { constructor() { this.l = {}; } on(t, f) { (this.l[t] ||= []).push(f); } emit(t, e) { for (const f of this.l[t] || []) f(e); } }
function* range(n) { for (let i = 0; i < n; i++) yield i; }
const view = st => h('ul', { class: 'list' }, [...range(st.n)].map(i => h('li', { id: 'r' + i, class: i === st.sel ? 'on' : '' }, h('b', null, 'Rând ' + i), ' ', i % 7, i === st.sel ? '<ales>' : '')));
(function () {
  const bus = new Bus(); let st = { n: 120, sel: 0 }, tree = view(st), ops = 0, bytes = 0;
  bus.on('select', e => { st = { ...st, sel: e.i }; const t = view(st), out = []; diff(tree, t, out, ''); ops += out.length; tree = t; bytes += render(t).length; });
  for (let i = 1; i < 25; i++) bus.emit('select', { i });
  if (ops !== 96 || bytes < 100000) throw new Error('ops ' + ops + ' ' + bytes);
})();
var done = 0;
(async function () { for (let i = 0; i < 4000; i++) done += await i % 2; })();
