// A table of 1,000 rows as a small framework keeps it: made from descriptions, changed, two rows swapped, rows removed.
const h = (tag, props, ...kids) => ({ tag, props, kids });
const make = (v) => {
  if (typeof v === 'string') return document.createTextNode(v);
  const e = document.createElement(v.tag);
  for (const k in v.props) if (k.startsWith('on')) e.addEventListener(k.slice(2), v.props[k]); else e.setAttribute(k, v.props[k]);
  for (const c of v.kids) e.appendChild(make(c));
  return e;
};
const patch = (dom, a, b) => {
  if (typeof b === 'string') { if (a !== b) dom.nodeValue = b; return; }
  for (const k in b.props) if (!k.startsWith('on') && a.props[k] !== b.props[k]) dom.setAttribute(k, b.props[k]);
  let c = dom.firstChild;
  for (let i = 0; i < b.kids.length; i++) { patch(c, a.kids[i], b.kids[i]); c = c.nextSibling; }
};
const click = () => {};
const row = (i, t) => h('tr', { class: t % 3 ? 'a' : 'b' }, h('td', {}, String(i)), h('td', {}, h('a', { href: '#', onclick: click }, `rand ${i} ${i % 10 === 0 ? t : 0}`)));
const body = document.body.appendChild(document.createElement('table')).appendChild(document.createElement('tbody'));
let rows = [];
for (let i = 0; i < 1000; i++) { rows.push(row(i, 0)); body.appendChild(make(rows[i])); }
for (let t = 1; t < 8; t++) {
  const next = rows.map((_, i) => row(i, t));
  let c = body.firstChild;
  for (let i = 0; i < next.length; i++) { patch(c, rows[i], next[i]); c = c.nextSibling; }
  rows = next;
}
const second = body.childNodes[1], last = body.childNodes[998];
for (let i = 0; i < 200; i++) { body.insertBefore(last, second); body.insertBefore(second, last); }
while (body.firstChild) body.removeChild(body.firstChild);
check(body.childNodes.length === 0);
