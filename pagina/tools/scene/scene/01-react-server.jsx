// A page written by the server that wakes up (React 19): hydration, forms with actions, optimistic lists.
import { renderToString } from 'react-dom/server';
import { hydrateRoot } from 'react-dom/client';
import { flushSync, useFormStatus } from 'react-dom';
import { Suspense, lazy, use, useActionState, useDeferredValue, useEffect, useId, useLayoutEffect, useOptimistic, useRef, useState, useSyncExternalStore, useTransition, createContext, memo } from 'react';
import { log, click, type, tree, wait, until, root, text } from 'proba';
const Ctx = createContext('fără');
const Send = () => { const { pending, data } = useFormStatus(); return <button disabled={pending}>{pending ? `Trimit ${data.get('mesaj')}` : 'Trimite'}</button>; };
const online = { get: () => true, sub: () => () => {} };
const Heavy = memo(({ q }) => <ul>{['ana', 'ion', 'ioana', 'dan'].filter((x) => x.includes(q)).map((x) => <li key={x}>{x}</li>)}</ul>);
let later;
const promise = new Promise((r) => { later = r; });
const Late = () => <em>venit: {use(promise)}</em>;
const Piece = lazy(() => Promise.resolve({ default: () => <section>bucata</section> }));
function App({ awake }) {
  const id = useId(), [q, setQ] = useState(''), dq = useDeferredValue(q), [pend, start] = useTransition(), [tab, setTab] = useState('a'), box = useRef(null);
  const on = useSyncExternalStore(online.sub, online.get, () => false);
  const [list, send] = useActionState(async (was, form) => { await wait(80); return [...was, form.get('mesaj')]; }, ['primul']);
  const [seen, add] = useOptimistic(list, (l, m) => [...l, `${m} (se trimite)`]);
  useLayoutEffect(() => { log('layout', box.current.id, box.current.children.length); return () => log('layout gata'); }, [tab]);
  useEffect(() => { log('efect', tab); return () => log('efect gata', tab); }, [tab]);
  return <Ctx value="dat"><title>{`Mesaje ${list.length}`}</title>
    <div ref={box} id={id} className={on ? 'on' : 'off'} style={{ '--x': 1, marginTop: 4, opacity: 0.5 }} suppressHydrationWarning>
      <label htmlFor={`${id}q`}>Caută</label><input id={`${id}q`} value={q} onChange={(e) => setQ(e.target.value)} />
      <Heavy q={dq} />
      <form action={async (f) => { add(f.get('mesaj')); await send(f); }}><input name="mesaj" defaultValue="" /><Send /></form>
      <ol>{seen.map((m, i) => <li key={i}>{m}</li>)}</ol>
      {['a', 'b', 'c'].map((t) => <button key={t} className="tab" aria-pressed={t === tab} onClick={() => start(() => setTab(t))}>{t}</button>)}<i>{String(pend)}</i>
      {tab === 'b' && <Suspense fallback={<p>aștept…</p>}><Late /></Suspense>}
      {tab === 'c' && <Suspense fallback={<p>aștept…</p>}><Piece /></Suspense>}
      <svg viewBox="0 0 10 10"><path d="M0 0L10 10" strokeWidth={2} /></svg>
      {awake && <noscript>nu</noscript>}
    </div></Ctx>;
}
export default async () => {
  root.innerHTML = renderToString(<App />);
  log(tree(root));
  const kept = root.querySelector('input');
  hydrateRoot(root, <App />, { onRecoverableError: (e) => log('reparat', e.message.slice(0, 80)) });
  await wait(150);
  log('același nod', kept === root.querySelector('input'), document.title, root.querySelector('div').className);
  await type('input', 'io'); log(text('ul'));
  await type('[name=mesaj]', 'salut'); await click('form button'); log(text('ol'), '|', text('form')); await until(() => !text('ol').includes('se trimite')); log(text('ol'), document.title, '|', root.querySelector('[name=mesaj]').value);
  const tabs = root.querySelectorAll('.tab');
  await click(tabs[1]); log(text('#root i')); later('acum'); await until(() => root.querySelector('em')); log(text('em'));
  await click(tabs[2]); await until(() => root.querySelector('section'));
  log(tree(root));
};
