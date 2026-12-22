// The gestures of `gesturi.js`, here and in Chromium, compared line by line:
//   PAGINA=<target>/release/examples/pagina OUT=<folder outside the hub> node ruleaza.mjs [names]     (`REF=1` asks Chromium again, `ARATA=1` shows every different line)
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import vm from 'node:vm';
const here = import.meta.dirname, out = process.env.OUT ?? '/tmp/gesturi'; fs.mkdirSync(out, { recursive: true });
const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT ?? 'playwright');
const gest = fs.readFileSync(`${here}/${process.env.LISTA ?? 'gesturi.js'}`, 'utf8'), urma = fs.readFileSync(`${here}/urma.js`, 'utf8');
const box = {}; box.globalThis = box; vm.runInNewContext(gest, box);
const all = Object.keys(box.GESTURI), names = process.argv.length > 2 ? all.filter((n) => process.argv.slice(2).includes(n)) : all;
const page = (n) => `<!DOCTYPE html><html lang=ro><head><meta charset=utf-8><title>${n}</title></head><body style="margin:20px">${box.GESTURI[n].html}<script>globalThis.GEST=${JSON.stringify(n)};${gest}</script><script type=module>${urma}</script></body></html>`;
async function reference(b, n) {
  const c = await b.newContext({ viewport: { width: 1024, height: 768 }, locale: 'ro-RO', timezoneId: 'UTC' }), p = await c.newPage(), lines = [];
  let done; const end = new Promise((r) => { done = r; setTimeout(r, 30000); });
  p.on('console', (m) => { const t = m.text(); if (t === '##GATA') done(); else if (t.startsWith('##')) lines.push(t.slice(2)); });
  const B = ['left', 'middle', 'right'];
  await p.exposeFunction('__mouse', async (t, x, y, k) => { if (t === 'move') await p.mouse.move(x, y); else { const n = t === 'down' ? clicks(x, y) : clicks.n; await p.mouse[t]({ button: B[k], clickCount: n }); } });
  const clicks = (x, y) => { const now = Date.now(); clicks.n = clicks.at === `${x},${y}` && now - clicks.when < 400 && clicks.n < 3 ? clicks.n + 1 : 1; clicks.at = `${x},${y}`; clicks.when = now; return clicks.n; };
  await p.exposeFunction('__key', (t, k) => p.keyboard[t](k)); await p.exposeFunction('__wheel', (x, y) => p.mouse.wheel(x, y));
  await p.route('http://exemplu.test/**', (r) => r.fulfill({ body: page(n), contentType: 'text/html' }));
  await p.goto('http://exemplu.test/', { waitUntil: 'commit' }); await end; await c.close();
  return lines.join('\n');
}
const ours = (n) => new Promise((r) => {
  fs.writeFileSync(`${out}/${n}.html`, page(n));
  const p = spawn(process.env.PAGINA, [`${out}/${n}.html`], { env: { ...process.env, INTRARE: '1', URL: 'http://exemplu.test/' } });
  let o = ''; p.stdout.on('data', (d) => { o += d; if (o.includes('##GATA')) p.kill(); }); const stop = setTimeout(() => p.kill(), 30000);
  p.on('close', () => { clearTimeout(stop); fs.writeFileSync(`${out}/${n}.tot`, o); r(o.split('\n').filter((l) => l.startsWith('##') && l !== '##GATA').map((l) => l.slice(2)).join('\n')); });
});
let browser, good = 0, rows = 0, same = 0; const todo = [...names], report = {};
async function one() {
  for (let n; (n = todo.shift());) {
    const ref = `${out}/${n}.chromium`;
    if (process.env.REF || !fs.existsSync(ref)) { browser ??= chromium.launch({ args: ['--lang=ro-RO'], env: { ...process.env, LANGUAGE: 'ro', LANG: 'ro_RO.UTF-8' } }); fs.writeFileSync(ref, await reference(await browser, n)); }
    const want = fs.readFileSync(ref, 'utf8'), got = await ours(n); fs.writeFileSync(`${out}/${n}.noi`, got);
    const a = want.split('\n'), b = got.split('\n'), i = a.findIndex((l, k) => l !== b[k]), left = new Map(); for (const l of b) left.set(l, (left.get(l) ?? 0) + 1);
    rows += a.length; for (const l of a) if (left.get(l) > 0) { left.set(l, left.get(l) - 1); same++; }
    if (want === got && a.length > 1) good++;
    report[n] = want === got ? `la fel  ${n} (${a.length})` : `ALTFEL  ${n} (${a.length}), rândul ${i + 1}\n    Chromium: ${a[i]}\n    noi:      ${b[i < 0 ? a.length : i]}`;
  }
}
await Promise.all([one(), one()]);
for (const n of names) console.log(report[n]);
console.log(`GESTURI ${good} / ${names.length}; rânduri ${same} / ${rows}`);
await (await browser)?.close(); process.exit(0);
