// What errors say, here and in Chromium: PAGINA=… PLAYWRIGHT=… OUT=<folder> node erori.mjs. With another list of the kind "name<tab>answer": node erori.mjs text.html
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
const here = import.meta.dirname, out = process.env.OUT ?? '/tmp/erori', list = process.argv[2] ?? 'erori.html', file = `${here}/liste/${list}`; fs.mkdirSync(out, { recursive: true });
const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT ?? 'playwright');
const table = (l) => new Map(l.filter((x) => x.startsWith('##') && x !== '##GATA').map((x) => x.slice(2).split('\t')));
if (process.env.REF || !fs.existsSync(`${out}/${list}.chromium`)) {
  const b = await chromium.launch(), p = await b.newPage(), l = []; let done; const end = new Promise((r) => { done = r; setTimeout(r, 60000); });
  p.on('console', (m) => { l.push(m.text()); if (m.text() === '##GATA') done(); });
  await p.route('http://localhost:7777/**', (r) => r.fulfill({ body: fs.readFileSync(file), contentType: 'text/html' })); await p.goto('http://localhost:7777/', { waitUntil: 'commit' }); await end; await b.close();
  fs.writeFileSync(`${out}/${list}.chromium`, l.join('\n'));
}
const ours = await new Promise((r) => { const p = spawn(process.env.PAGINA, [file], { env: { ...process.env, URL: 'http://localhost:7777/', ...(list === 'erori.html' ? {} : { INTRARE: '1' }) } }); let o = ''; const stop = setTimeout(() => p.kill(), 60000); p.stdout.on('data', (d) => { o += d; if (o.includes('##GATA')) p.kill(); }); p.on('close', () => { clearTimeout(stop); r(o); }); });
fs.writeFileSync(`${out}/${list}.noi`, ours);
const a = table(fs.readFileSync(`${out}/${list}.chromium`, 'utf8').split('\n')), b = table(ours.split('\n')); let same = 0, kind = 0;
for (const [n, x] of a) { const y = b.get(n) ?? '—', k = (s) => s.split(':')[0]; if (x === y) same++; else console.log(`${n}\n    Chromium: ${x}\n    noi:      ${y}`); if (k(x) === k(y)) kind++; }
console.log(list === 'erori.html' ? `ERORI ${same} / ${a.size} la fel; același fel de eroare: ${kind} / ${a.size}` : `${list}: ${same} / ${a.size} la fel`);
process.exit(0);
