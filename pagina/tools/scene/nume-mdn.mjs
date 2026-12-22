// The names that Chrome, Firefox and Safari all have today (the open data of MDN, "browser-compat-data", CC0) and we do not:
//   npm pack @mdn/browser-compat-data, unpacked in a folder of its own; then
//   BCD=<that folder>/package/data.json PAGINA=<target>/release/examples/pagina PLAYWRIGHT=<its folder> OUT=<folder outside the hub> node nume-mdn.mjs
// Only what Chromium shows too on a page brought safely is counted. The list of what is missing: <OUT>/lipsa.txt. `TOT=1`: also what is off until the user allows it.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import { spawnSync } from 'node:child_process';
const dir = process.env.OUT ?? '/tmp/nume'; fs.mkdirSync(dir, { recursive: true });
const { api } = JSON.parse(fs.readFileSync(process.env.BCD));
const has = (c) => ['chrome', 'firefox', 'safari'].every((b) => { let s = c?.support?.[b]; if (!s) return false; for (const x of Array.isArray(s) ? s : [s]) if (x.version_added && x.version_added !== 'preview' && !x.version_removed && !x.flags && !x.partial_implementation && !x.alternative_name && !x.prefix) return true; return false; });
const out = [];
for (const [i, v] of Object.entries(api)) {
  if (!has(v.__compat) ) continue;
  out.push(`I ${i}`);
  for (const [m, w] of Object.entries(v)) { if (m === '__compat' || m === i || !has(w.__compat) || /_(event|permission)$/.test(m) && !/_event$/.test(m)) continue; out.push(`M ${i} ${m} ${w.__compat.status?.deprecated ? 'D' : ''} ${Object.keys(w).filter((k) => k !== '__compat' && has(w[k].__compat)).join(',')}`); }
}
const list = out.map((l) => l.split(' '));
const items = list.map(([k, i, m]) => [k, i, m ?? '']);
const script = `const L=${JSON.stringify(items)};const out=[];
const NAMES={Console:console,CSS:CSS,Window:null};
for(const [k,i,m] of L){let C;try{C=globalThis[i]}catch{} 
 if(k==='I'){if(C===undefined)out.push('I '+i);continue}
 if(C===undefined)continue;
 let ok=false;
 try{ if(/_static$/.test(m))ok=m.slice(0,-7) in C; else if(/_event$/.test(m)){const n='on'+m.slice(0,-6);const p=C.prototype; ok=!!p&&n in p||i==='Window'&&n in window||'skip'} else {const p=C.prototype??C; ok=m in p||(i==='Window'&&m in window)|| (typeof C==='object'&&m in C)|| m==='@@iterator'&&Symbol.iterator in p||m==='@@asyncIterator'&&Symbol.asyncIterator in p;} }catch(e){ok=true}
 if(!ok)out.push('M '+i+' '+m); else if(ok==='skip')out.push('E '+i+' '+m);}
for(const l of out)console.log('##'+l);console.log('##GATA');`;
fs.writeFileSync(`${dir}/v.html`, `<!DOCTYPE html><html><body><script>${script}</script></body></html>`);
const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT ?? 'playwright');
const b = await chromium.launch(), p = await b.newPage(), c = [];
p.on('console', (m) => { if (m.text().startsWith('##')) c.push(m.text().slice(2)); });
await p.route('https://exemplu.test/', (r) => r.fulfill({ body: fs.readFileSync(`${dir}/v.html`), contentType: 'text/html' }));
await p.goto('https://exemplu.test/'); await b.close();
const ours = spawnSync(process.env.PAGINA, [`${dir}/v.html`], { env: { ...process.env, URL: 'https://exemplu.test/' }, maxBuffer: 1e9 }).stdout.toString().split('\n')
  .filter((l) => l.startsWith('##')).map((l) => l.slice(2));
const cs = new Set(c), miss = ours.filter((l) => !cs.has(l) && l !== 'GATA');
// members of an interface that is missing count too
const gone = new Set(miss.filter((l) => l[0] === 'I').map((l) => l.slice(2))), known = items.filter(([k, i, m]) => !cs.has(k === 'I' ? `I ${i}` : `M ${i} ${m}`) && !cs.has(`I ${i}`));
const bad = known.filter(([k, i, m]) => gone.has(i) || miss.includes(k === 'I' ? `I ${i}` : `M ${i} ${m}`));
fs.writeFileSync(`${dir}/lipsa.txt`, bad.map((x) => x.join(' ').trim()).join('\n'));
console.log(`în Chromium: ${known.length}, lipsesc la noi: ${bad.length}, din interfețe lipsă: ${bad.filter((x) => gone.has(x[1])).length}`);
