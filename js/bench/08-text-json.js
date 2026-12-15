// Regular expressions and JSON, as in a page that receives data and fills templates.
(function () {
  const rows = [];
  for (let i = 0; i < 2500; i++) rows.push({ id: i, title: 'Titlul nr. ' + i, price: i * 1.25, ok: i % 2 === 0, tags: ['a' + i % 7, 'b'], inner: { x: i, y: null } });
  const txt = JSON.stringify(rows);
  const back = JSON.parse(txt);
  if (back.length !== 2500 || back[7].inner.x !== 7 || JSON.stringify(back) !== txt) throw new Error('json');
  const tpl = '<a href="/p/{{id}}">{{title}} - {{price}}</a>';
  let html = '';
  for (const r of back) html += tpl.replace(/\{\{(\w+)\}\}/g, (_, k) => String(r[k]));
  const re = /<a href="\/p\/(\d+)">([^<]*)<\/a>/g;
  let m, n = 0;
  while ((m = re.exec(html)) !== null) n += +m[1];
  if (n !== 3123750) throw new Error('re ' + n);
  const mails = 'ana@x.ro, ion.pop@y.com; nu-e-mail, z_1@site.org '.repeat(150).match(/[\w.]+@[\w]+\.\w+/g);
  if (mails.length !== 450) throw new Error('mail');
})();
