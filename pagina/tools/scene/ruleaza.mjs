// The scenes with real libraries, here and in Chromium. From a folder of its own, outside the hub, with the packages installed there
// (npm i --ignore-scripts --legacy-peer-deps $(cat pachete.txt); then rm -rf node_modules/jstree/node_modules):
//   PAGINA=<target>/release/examples/pagina PLAYWRIGHT=<its folder> node <here>/ruleaza.mjs [names]
// Only what the scenes write is compared; nothing from the packages stays in the hub. What each wrote: rezultate/<name>.chromium and .noi; `REF=1` asks Chromium again.
import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
const here = import.meta.dirname, out = path.resolve('rezultate'), req = createRequire(path.resolve('x.js'));
const esbuild = req('esbuild'), { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT ?? 'playwright');
fs.mkdirSync(out, { recursive: true });
const all = fs.readdirSync(`${here}/scene`).filter((f) => /\.[jt]sx?$/.test(f)).map((f) => f.replace(/\..*/, ''));
const names = process.argv.length > 2 ? all.filter((n) => process.argv.slice(2).some((x) => n.includes(x))) : all;
const file = (n) => ['js', 'jsx', 'ts', 'tsx'].map((e) => `${here}/scene/${n}.${e}`).find(fs.existsSync);
async function build(n) {
  const r = await esbuild.build({
    stdin: { contents: `import { run } from 'proba'; import scene from ${JSON.stringify(file(n))}; run(scene);`, resolveDir: process.cwd(), loader: 'js' },
    bundle: true, write: false, outdir: out, format: 'iife', target: 'es2022', jsx: 'automatic', minify: true, legalComments: 'none', charset: 'utf8', logLevel: 'silent', nodePaths: [path.resolve('node_modules')],
    define: { 'process.env.NODE_ENV': '"production"', global: 'globalThis' }, alias: { proba: `${here}/proba.js` }, conditions: ['browser', 'style'],
    loader: { '.ttf': 'dataurl', '.woff': 'dataurl', '.woff2': 'dataurl', '.eot': 'dataurl', '.svg': 'dataurl', '.png': 'dataurl', '.gif': 'dataurl' }, tsconfigRaw: { compilerOptions: { experimentalDecorators: true, useDefineForClassFields: false } },
  });
  const js = r.outputFiles.find((f) => f.path.endsWith('.js')).text.replaceAll('</script', '<\\/script').replaceAll('<!--', '<\\!--'), css = r.outputFiles.find((f) => f.path.endsWith('.css'))?.text ?? '';
  const html = `<!DOCTYPE html><html lang="ro"><head><meta charset="utf-8"><title>${n}</title><style>${css}</style></head><body><div id="root"></div><script>${js}</script></body></html>`, old = fs.existsSync(`${out}/${n}.html`) ? fs.readFileSync(`${out}/${n}.html`, 'utf8') : '';
  if (html !== old) { fs.writeFileSync(`${out}/${n}.html`, html); fs.rmSync(`${out}/${n}.chromium`, { force: true }); }
}
const answers = `${here}/raspunsuri`, types = { json: 'application/json', html: 'text/html' };
async function reference(browser, n) {
  const page = await browser.newPage({ viewport: { width: 1024, height: 768 }, locale: 'ro-RO', timezoneId: 'UTC', userAgent: `Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${browser.version().split('.')[0]}.0.0.0 Safari/537.36` }), lines = [];
  let done; const end = new Promise((r) => { done = r; setTimeout(r, 60000); });
  page.on('console', (m) => { const t = m.text(); if (t === '##GATA') done(); else if (t.startsWith('##')) lines.push(t.slice(2)); });
  await page.route('http://exemplu.test/**', (r) => {
    const u = new URL(r.request().url()), f = u.pathname === '/' ? `${out}/${n}.html` : answers + u.pathname;
    return fs.existsSync(f) && fs.statSync(f).isFile() ? r.fulfill({ body: fs.readFileSync(f), contentType: types[f.split('.').pop()] ?? 'text/plain' }) : r.fulfill({ status: 404, body: 'nu e' });
  });
  await page.exposeFunction('__mouse', async (t, x, y) => { await page.mouse.move(x, y); if (t === 'down') await page.mouse.down(); if (t === 'up') await page.mouse.up(); });
  await page.exposeFunction('__key', (k) => page.keyboard.press(k === ' ' ? 'Space' : k));
  await page.goto('http://exemplu.test/', { waitUntil: 'commit' }); await end; await page.close();
  return lines.join('\n');
}
const ours = (n) => new Promise((r) => {
  const t = Date.now(), p = spawn(process.env.PAGINA, [`${out}/${n}.html`], { env: { ...process.env, INTRARE: '1', URL: 'http://exemplu.test/', RASPUNSURI: answers } });
  let o = '', e = ''; p.stdout.on('data', (d) => { o += d; if (o.includes('##GATA')) p.kill(); }); p.stderr.on('data', (d) => { e += d; });
  const stop = setTimeout(() => p.kill(), 180000);
  p.on('close', () => { clearTimeout(stop); fs.writeFileSync(`${out}/${n}.tot`, o + e); r([o.split('\n').filter((l) => l.startsWith('##') && l !== '##GATA').map((l) => l.slice(2)).join('\n'), Date.now() - t]); });
});
let browser, good = 0; const todo = [...names];
async function one() {
  for (let n; (n = todo.shift());) {
    try { await build(n); } catch (e) { console.log(`${n}: nu se construiește: ${e.message.slice(0, 600)}`); continue; }
    const ref = `${out}/${n}.chromium`;
    if (process.env.REF || !fs.existsSync(ref)) { browser ??= chromium.launch({ args: ['--disable-blink-features=AutomationControlled'] }); fs.writeFileSync(ref, await reference(await browser, n)); }
    if (process.env.NOI === '0') { console.log(`${n}: ${fs.readFileSync(ref, 'utf8').split('\n').length} rânduri`); continue; }
    const [got, ms] = await ours(n), want = fs.readFileSync(ref, 'utf8'); fs.writeFileSync(`${out}/${n}.noi`, got);
    const a = want.split('\n'), b = got.split('\n'), i = a.findIndex((l, k) => l !== b[k]), same = got === want;
    if (same) good++;
    console.log(`${same ? 'la fel ' : 'ALTFEL '} ${n} (${a.length} rânduri, ${ms} ms)${same ? '' : `\n    rândul ${i + 1}\n    Chromium: ${a[i]?.slice(0, 260)}\n    noi:      ${b[i]?.slice(0, 260)}`}`);
  }
}
await Promise.all([one(), one()]);
console.log(`SCENE ${good} / ${names.length}`);
await (await browser)?.close(); process.exit(0);
