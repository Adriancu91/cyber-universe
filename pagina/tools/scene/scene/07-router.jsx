// TanStack Router, wouter and SWR: pages changed without loading, data asked before a page is shown.
import { createRoot } from 'react-dom/client'; import { useState } from 'react';
import { createRouter, createRootRoute, createRoute, RouterProvider, Link, Outlet, useNavigate, useBlocker, notFound, redirect } from '@tanstack/react-router';
import { Route, Switch, Link as WLink, useLocation, Router as WRouter } from 'wouter'; import { useHashLocation } from 'wouter/use-hash-location'; import useSWR, { SWRConfig, mutate } from 'swr';
import { log, click, type, tree, wait, until, root, text, box } from 'proba';
const base = createRootRoute({ component: () => <><nav><Link to="/" activeOptions={{ exact: true }}>acasă</Link><Link to="/p/$id" params={{ id: 'ș 1' }} search={{ f: ['a', 1] }} hash="jos">produs</Link><Link to="/vechi">vechi</Link><Link to="/gresit">greșit</Link></nav><Outlet /></>, notFoundComponent: () => <p>nu există</p> });
const home = createRoute({ getParentRoute: () => base, path: '/', component: () => <h1>Acasă</h1> });
const prod = createRoute({ getParentRoute: () => base, path: '/p/$id', validateSearch: (s) => ({ f: s.f, pag: Number(s.pag ?? 1) }), loaderDeps: ({ search }) => ({ pag: search.pag }), loader: async ({ params, deps, abortController }) => { await wait(20); log('încarc', params.id, deps.pag, abortController.signal.aborted); return { t: `T${params.id}` }; }, head: () => ({ meta: [{ title: 'Produs' }] }), pendingComponent: () => <p>…</p>,
  component: function P() { const d = prod.useLoaderData(), s = prod.useSearch(), go = useNavigate(); return <><h1>{d.t} {JSON.stringify(s)}</h1><button id="mai" onClick={() => go({ to: '.', search: (o) => ({ ...o, pag: o.pag + 1 }) })}>mai departe</button></>; } });
const old = createRoute({ getParentRoute: () => base, path: '/vechi', beforeLoad: () => { throw redirect({ to: '/' }); } }), bad = createRoute({ getParentRoute: () => base, path: '/gresit', loader: () => { throw new Error('stricat'); }, errorComponent: ({ error, reset }) => <p>eroare: {error.message}</p> });
const Swr = () => { const { data, error, isLoading } = useSWR('/produse.json', (u) => fetch(u).then((r) => r.json()), { dedupingInterval: 0 }), b = useSWR('/nu.json', async (u) => { const r = await fetch(u); if (!r.ok) throw r.status; }, { shouldRetryOnError: false }); return <p id="swr">{isLoading ? 'încarc' : data.produse.length} {String(b.error)}</p>; };
const W = () => { const [l, go] = useLocation(); return <div id="w"><WLink href="/a/5">a</WLink><Switch><Route path="/a/:id">{(p) => <b>A{p.id}</b>}</Route><Route path="/b/*?">{(p) => <b>B{p['*']}</b>}</Route><Route>altceva</Route></Switch><button onClick={() => go('/b/x/y')}>{l}</button></div>; };
export default async () => { const start = history.length;
  const router = createRouter({ routeTree: base.addChildren([home, prod, old, bad]), defaultPendingMinMs: 0 }); router.subscribe('onResolved', (e) => log('ajuns', e.toLocation.href));
  createRoot(root).render(<RouterProvider router={router} />); await until(() => root.querySelector('h1')); log(tree(root));
  await click('nav a:nth-child(2)'); await until(() => /T/.test(text('h1'))); log(text('h1'), location.href, history.length - start); await click('#mai'); await until(() => /"pag":2/.test(text('h1'))); log(location.search, tree('nav'));
  await click('nav a:nth-child(3)'); await until(() => text('h1') === 'Acasă'); log(location.pathname); await click('nav a:nth-child(4)'); await until(() => /stricat/.test(text(root))); log(text(root));
  history.back(); await wait(150); history.back(); await until(() => /T/.test(text('h1'))); log(location.href, text('h1')); await router.navigate({ to: '/nicaieri' }).catch((e) => log(e.message)); await wait(100); log(text(root));
  const b = box('<div></div>'); createRoot(b).render(<><WRouter hook={useHashLocation}><W /></WRouter><SWRConfig value={{ provider: () => new Map() }}><Swr /></SWRConfig></>);
  await until(() => /3 404/.test(text('#swr'))); log(text('#swr'), text('#w')); await click('#w a'); log(text('#w'), location.hash); await click('#w button'); log(text('#w'), location.hash); history.back(); await wait(120); log(text('#w'));
};
