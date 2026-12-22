// A page that comes in pieces, the way Next.js sends it: what is late arrives at the end and small scripts put it in its place.
import { renderToReadableStream } from 'react-dom/server.browser';
import { hydrateRoot } from 'react-dom/client';
import { Suspense, use, useState, useEffect } from 'react';
import { log, click, tree, wait, until, root, box } from 'proba';
const kept = new Map();
const bring = (k, ms) => { if (!kept.has(k)) kept.set(k, new Promise((r) => setTimeout(() => r(`date ${k}`), ms))); return kept.get(k); };
const Part = ({ k, ms }) => { const t = use(bring(k, ms)), [n, set] = useState(0); useEffect(() => log('trezit', k), []); return <button id={k} onClick={() => set(n + 1)}>{t}: {n}</button>; };
const App = () => <html lang="ro"><head><title>Flux</title><meta name="description" content="ș ț ă" /></head><body><main><h1>Titlu</h1>
  <Suspense fallback={<p id="f1">aștept 1</p>}><Part k="unu" ms={60} /><Suspense fallback={<p id="f2">aștept 2</p>}><Part k="doi" ms={160} /></Suspense></Suspense>
  <table><tbody><Suspense fallback={<tr><td>rând…</td></tr>}><Row /></Suspense></tbody></table></main></body></html>;
const Row = () => <tr><td>{use(bring('rand', 100))}</td></tr>;
export default async () => {
  const frame = box('<iframe></iframe>'), d = frame.contentDocument;
  const stream = await renderToReadableStream(<App />, { onError: (e) => log('eroare', e.message) });
  const reader = stream.pipeThrough(new TextDecoderStream()).getReader();
  d.open(); let all = 0;
  for (let first = true; ; first = false) { const { done, value } = await reader.read(); if (done) break; all += value.length > 0; d.write(value); if (first) log(d.querySelector('main')?.textContent); }
  d.close(); log('bucăți', all > 1);
  await until(() => d.querySelector('#doi') && !d.querySelector('#f2')); await wait(400);
  log(tree(d.body, { skip: (n) => n.hidden }));
  hydrateRoot(d, <App />, { onRecoverableError: (e) => log('reparat', e.message.slice(0, 90)) });
  await wait(250);
  d.querySelector('#unu').click(); d.querySelector('#doi').click(); await wait(80);
  log(tree(d.documentElement, { skip: (n) => n.hidden }));
};
